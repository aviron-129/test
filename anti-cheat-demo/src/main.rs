//! Минимальный сервер демо-теста с защитой от списывания.
//!
//! Что делает сервер (и чего не может сделать браузер сам):
//! - хранит индивидуальные числа, порядок вопросов и вариантов, правильные ответы;
//! - отдаёт только текущий вопрос, без правильного ответа; вернуться назад нельзя;
//! - ведёт таймер: после дедлайна ответы не принимаются, попытка закрывается;
//! - пишет журнал событий со своим временем и сам отмечает разрывы связи.
//!
//! Всё в памяти процесса: это демо, база не нужна.

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

const MAX_ATTEMPTS: usize = 1000;
const MAX_EVENTS: usize = 2000;
const HEARTBEAT_GAP: Duration = Duration::from_secs(15);
const INDEX_HTML: &str = include_str!("../static/index.html");

// ---------- ГПСЧ без внешних зависимостей (splitmix64) ----------

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed)
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Целое из [lo, hi] включительно.
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }
    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = (self.next() % (i as u64 + 1)) as usize;
            v.swap(i, j);
        }
    }
}

fn entropy() -> u64 {
    static CTR: AtomicU64 = AtomicU64::new(0);
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() as u64;
    let c = CTR.fetch_add(1, Ordering::Relaxed);
    let addr = &c as *const u64 as u64; // немного ASLR-энтропии
    let mut r = Rng::new(t ^ c.rotate_left(32) ^ addr);
    r.next()
}

// ---------- Банк вопросов ----------
// Тексты и отрисовка живут в браузере (static/index.html, объект BANK),
// здесь только генерация чисел и правильные ответы. Они в браузер не уходят.

#[derive(Clone)]
enum Key {
    /// Индекс правильного варианта в исходном порядке банка.
    Single(usize),
    /// Множество правильных вариантов в исходном порядке.
    Multi(Vec<usize>),
    Number { value: f64, tol: f64 },
    /// Открытый ответ: проверяет преподаватель.
    Manual,
}

struct Item {
    qid: &'static str,
    params: Vec<i64>,
    /// opts[позиция на экране] = индекс варианта в банке.
    opts: Vec<usize>,
    key: Key,
    answer: Option<Value>,
}

fn is_prime(n: i64) -> bool {
    n >= 2 && (2..).take_while(|d| d * d <= n).all(|d| n % d != 0)
}

fn make_item(qid: &'static str, rng: &mut Rng) -> Item {
    let (params, n_opts, key) = match qid {
        "odd" => (vec![], 4, Key::Single(2)),
        "energy" => {
            let (m, v) = (rng.range(2, 9), rng.range(2, 12));
            (vec![m, v], 0, Key::Number { value: (m * v * v) as f64 / 2.0, tol: 0.01 })
        }
        "integral" => {
            let (k, a) = (rng.range(1, 3), rng.range(2, 5));
            (vec![k, a], 0, Key::Number { value: (k * a * a * a) as f64 / 3.0, tol: 0.006 })
        }
        "parabola" => {
            let (p, q) = (rng.range(-3, 3), rng.range(-4, 2));
            (vec![p, q], 0, Key::Number { value: p as f64, tol: 0.01 })
        }
        "triangle" => {
            const T: [(i64, i64, i64); 5] = [(3, 4, 5), (6, 8, 10), (5, 12, 13), (8, 15, 17), (9, 12, 15)];
            let (a, b, c) = T[rng.range(0, 4) as usize];
            (vec![a, b], 0, Key::Number { value: c as f64, tol: 0.01 })
        }
        "primes" => {
            // 6 разных чисел, из них ровно 2–4 простых.
            loop {
                let mut nums: Vec<i64> = Vec::new();
                while nums.len() < 6 {
                    let n = rng.range(2, 60);
                    if !nums.contains(&n) {
                        nums.push(n);
                    }
                }
                let correct: Vec<usize> = (0..6).filter(|&i| is_prime(nums[i])).collect();
                if (2..=4).contains(&correct.len()) {
                    break (nums, 6, Key::Multi(correct));
                }
            }
        }
        "explain" => (vec![], 0, Key::Manual),
        _ => unreachable!("неизвестный вопрос {qid}"),
    };
    let mut opts: Vec<usize> = (0..n_opts).collect();
    rng.shuffle(&mut opts);
    Item { qid, params, opts, key, answer: None }
}

const QUESTIONS: [&str; 7] = ["odd", "energy", "integral", "parabola", "triangle", "primes", "explain"];

/// Возвращает (баллы или None для ручной проверки, правильный ответ строкой).
fn grade(item: &Item) -> (Option<f64>, String) {
    let ans = item.answer.as_ref();
    let pos_to_orig = |p: &Value| p.as_u64().and_then(|p| item.opts.get(p as usize).copied());
    match &item.key {
        Key::Single(c) => {
            let shown = item.opts.iter().position(|o| o == c).unwrap_or(0);
            let ok = ans.and_then(|a| a.get("choice")).and_then(pos_to_orig) == Some(*c);
            (Some(ok as u8 as f64), format!("вариант {}", letter(shown)))
        }
        Key::Multi(cs) => {
            let mut given: Vec<usize> = ans
                .and_then(|a| a.get("choices"))
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(pos_to_orig).collect())
                .unwrap_or_default();
            given.sort_unstable();
            given.dedup();
            let mut shown: Vec<usize> =
                cs.iter().filter_map(|c| item.opts.iter().position(|o| o == c)).collect();
            shown.sort_unstable();
            let txt = shown.iter().map(|&p| letter(p).to_string()).collect::<Vec<_>>().join(", ");
            (Some((given == *cs) as u8 as f64), format!("варианты {txt}"))
        }
        Key::Number { value, tol } => {
            let ok = ans
                .and_then(|a| a.get("number"))
                .and_then(|v| v.as_f64())
                .is_some_and(|x| (x - value).abs() <= *tol);
            (Some(ok as u8 as f64), fmt_num(*value))
        }
        Key::Manual => (None, "проверяет преподаватель".into()),
    }
}

fn letter(i: usize) -> char {
    ['А', 'Б', 'В', 'Г', 'Д', 'Е', 'Ж', 'З'].get(i).copied().unwrap_or('?')
}

fn fmt_num(x: f64) -> String {
    if x.fract() == 0.0 {
        format!("{}", x as i64)
    } else {
        format!("{:.2}", x)
    }
}

/// Длительность теста: 10 минут, для проверки можно задать TIME_LIMIT_SECS.
fn time_limit() -> Duration {
    static T: std::sync::OnceLock<Duration> = std::sync::OnceLock::new();
    *T.get_or_init(|| {
        let s = std::env::var("TIME_LIMIT_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(600);
        Duration::from_secs(s)
    })
}

// ---------- Попытка ----------

struct Event {
    at_ms: u64,
    kind: String,
    detail: String,
    source: &'static str,
}

struct Attempt {
    name: String,
    started: Instant,
    deadline: Instant,
    items: Vec<Item>,
    current: usize,
    finished: Option<&'static str>,
    last_seen: Instant,
    events: Vec<Event>,
}

impl Attempt {
    fn ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }
    fn log(&mut self, kind: &str, detail: impl Into<String>, source: &'static str) {
        if self.events.len() < MAX_EVENTS {
            let at_ms = self.ms();
            self.events.push(Event { at_ms, kind: kind.into(), detail: detail.into(), source });
        }
    }
    fn remaining_ms(&self) -> u64 {
        self.deadline.saturating_duration_since(Instant::now()).as_millis() as u64
    }
    /// Отмечает разрыв связи и истечение времени. Вызывается в начале каждого запроса.
    fn touch(&mut self) {
        let gap = self.last_seen.elapsed();
        self.last_seen = Instant::now();
        if self.finished.is_none() && gap > HEARTBEAT_GAP {
            self.log("gap", format!("нет связи со страницей {} с", gap.as_secs()), "сервер");
        }
        if self.finished.is_none() && Instant::now() >= self.deadline {
            self.finished = Some("время вышло");
            self.log("timeout", "время вышло, попытка закрыта сервером", "сервер");
        }
    }
}

type Store = Arc<Mutex<HashMap<u64, Attempt>>>;

fn err(status: StatusCode, msg: &str) -> Response {
    (status, Json(json!({ "error": msg }))).into_response()
}

fn current_view(a: &Attempt) -> Value {
    if let Some(reason) = a.finished {
        return json!({ "finished": true, "reason": reason, "remaining_ms": 0 });
    }
    if a.current >= a.items.len() {
        return json!({ "done": true, "total": a.items.len(), "remaining_ms": a.remaining_ms() });
    }
    let it = &a.items[a.current];
    json!({
        "index": a.current,
        "total": a.items.len(),
        "qid": it.qid,
        "params": it.params,
        "opts": it.opts,
        "remaining_ms": a.remaining_ms(),
    })
}

// ---------- Обработчики ----------

#[derive(Deserialize)]
struct StartReq {
    name: String,
}

async fn start(State(st): State<Store>, Json(req): Json<StartReq>) -> Response {
    let name: String = req.name.trim().chars().take(120).collect();
    if name.chars().count() < 3 {
        return err(StatusCode::BAD_REQUEST, "Введите ФИО");
    }
    let seed = entropy();
    let mut rng = Rng::new(seed);
    let mut order = QUESTIONS;
    rng.shuffle(&mut order);
    let items = order.iter().map(|q| make_item(q, &mut rng)).collect();
    let now = Instant::now();
    let mut a = Attempt {
        name,
        started: now,
        deadline: now + time_limit(),
        items,
        current: 0,
        finished: None,
        last_seen: now,
        events: Vec::new(),
    };
    a.log("start", format!("начало попытки: {}", a.name), "сервер");

    let id = entropy() >> 11; // 53 бита: безопасно для чисел JS
    let mut map = st.lock().unwrap();
    if map.len() >= MAX_ATTEMPTS {
        // Демо: выбрасываем самые старые попытки.
        let mut ids: Vec<(u64, Instant)> = map.iter().map(|(k, v)| (*k, v.started)).collect();
        ids.sort_by_key(|x| x.1);
        for (k, _) in ids.into_iter().take(MAX_ATTEMPTS / 10) {
            map.remove(&k);
        }
    }
    let body = json!({ "id": id.to_string(), "total": a.items.len(), "remaining_ms": a.remaining_ms() });
    map.insert(id, a);
    Json(body).into_response()
}

fn parse_id(s: &str) -> Option<u64> {
    s.parse().ok()
}

async fn current(State(st): State<Store>, Path(id): Path<String>) -> Response {
    let mut map = st.lock().unwrap();
    let Some(a) = parse_id(&id).and_then(|id| map.get_mut(&id)) else {
        return err(StatusCode::NOT_FOUND, "Попытка не найдена");
    };
    a.touch();
    Json(current_view(a)).into_response()
}

#[derive(Deserialize)]
struct AnswerReq {
    index: usize,
    answer: Value,
}

async fn answer(State(st): State<Store>, Path(id): Path<String>, Json(req): Json<AnswerReq>) -> Response {
    let mut map = st.lock().unwrap();
    let Some(a) = parse_id(&id).and_then(|id| map.get_mut(&id)) else {
        return err(StatusCode::NOT_FOUND, "Попытка не найдена");
    };
    a.touch();
    if a.finished.is_some() {
        return (StatusCode::GONE, Json(current_view(a))).into_response();
    }
    if req.index != a.current {
        a.log("reject", format!("ответ на вопрос {} отклонён: текущий {}", req.index + 1, a.current + 1), "сервер");
        return err(StatusCode::CONFLICT, "Возврат к прошлым вопросам запрещён");
    }
    // Ответ храним как есть, но ограничиваем размер.
    let raw = req.answer.to_string();
    if raw.len() > 4000 {
        return err(StatusCode::PAYLOAD_TOO_LARGE, "Слишком длинный ответ");
    }
    let n = a.current + 1;
    a.items[a.current].answer = Some(req.answer);
    a.current += 1;
    a.log("answer", format!("принят ответ на вопрос {n}"), "сервер");
    Json(current_view(a)).into_response()
}

#[derive(Deserialize)]
struct ClientEvent {
    kind: String,
    detail: String,
}

#[derive(Deserialize)]
struct EventsReq {
    events: Vec<ClientEvent>,
}

async fn events(State(st): State<Store>, Path(id): Path<String>, Json(req): Json<EventsReq>) -> Response {
    let mut map = st.lock().unwrap();
    let Some(a) = parse_id(&id).and_then(|id| map.get_mut(&id)) else {
        return err(StatusCode::NOT_FOUND, "Попытка не найдена");
    };
    a.touch();
    for e in req.events.into_iter().take(100) {
        let kind: String = e.kind.chars().take(40).collect();
        let detail: String = e.detail.chars().take(200).collect();
        a.log(&kind, detail, "браузер");
    }
    Json(json!({ "remaining_ms": a.remaining_ms(), "finished": a.finished.is_some() })).into_response()
}

async fn finish(State(st): State<Store>, Path(id): Path<String>) -> Response {
    let mut map = st.lock().unwrap();
    let Some(a) = parse_id(&id).and_then(|id| map.get_mut(&id)) else {
        return err(StatusCode::NOT_FOUND, "Попытка не найдена");
    };
    a.touch();
    if a.finished.is_none() {
        a.finished = Some("сдано студентом");
        a.log("finish", "попытка сдана", "сервер");
    }
    let mut score = 0.0;
    let mut max = 0.0;
    let items: Vec<Value> = a
        .items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let (pts, correct) = grade(it);
            if let Some(p) = pts {
                score += p;
                max += 1.0;
            }
            json!({
                "n": i + 1,
                "qid": it.qid,
                "answered": it.answer.is_some(),
                "ok": pts.map(|p| p > 0.0),
                "correct": correct,
            })
        })
        .collect();
    let log: Vec<Value> = a
        .events
        .iter()
        .map(|e| json!({ "at_ms": e.at_ms, "kind": e.kind, "detail": e.detail, "source": e.source }))
        .collect();
    Json(json!({
        "reason": a.finished,
        "score": score,
        "max": max,
        "items": items,
        "log": log,
        "elapsed_s": (a.last_seen - a.started).as_secs(),
    }))
    .into_response()
}

async fn index() -> impl IntoResponse {
    (
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::X_FRAME_OPTIONS, "DENY"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        Html(INDEX_HTML),
    )
}

#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8080);
    let st: Store = Arc::new(Mutex::new(HashMap::new()));

    // Уборка: попытки старше 3 часов удаляются.
    let gc = st.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(600)).await;
            gc.lock().unwrap().retain(|_, a| a.started.elapsed() < Duration::from_secs(3 * 3600));
        }
    });

    let app = Router::new()
        .route("/", get(index))
        .route("/api/ping", get(|| async { "ok" }))
        .route("/api/start", post(start))
        .route("/api/attempt/{id}/current", get(current))
        .route("/api/attempt/{id}/answer", post(answer))
        .route("/api/attempt/{id}/events", post(events))
        .route("/api/attempt/{id}/finish", post(finish))
        .with_state(st);

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    println!("Демо защиты: http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await.expect("порт занят");
    axum::serve(listener, app).await.expect("сервер упал");
}
