//! Студент проходит тест: список назначений, страница перед началом,
//! страница теста (JSON и картинка вопроса), сдача, результат.
//! Преподаватель смотрит попытку с ответами и журналом.
//! (01-tz.md, 5.4–5.5; 03-screens-api.md, «Студент и прохождение».)

use std::collections::BTreeMap;
use std::sync::Arc;

use askama::Template;
use axum::Form;
use axum::body::{Body, Bytes};
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Ctx, ctx, render};
use crate::auth::{Auth, Role, User};
use crate::error::{AppError, AppResult};
use crate::question::raster::{self, List, MediaImage, Sheet, Width};
use crate::question::render::{self as qr, TexRender};
use crate::question::{Block, Key, Kind, expr, fmt_num};
use crate::testing::{self, AQ, Answer};
use crate::{AppState, Flash, now_ms};

const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRST";

fn letter(i: usize) -> String {
    (LETTERS.get(i).copied().unwrap_or(b'?') as char).to_string()
}

fn student(u: &User) -> AppResult<()> {
    if u.role == Role::Student { Ok(()) } else { Err(AppError::NotFound) }
}

// ---------------------------------------------------------------------------
// Мои тесты
// ---------------------------------------------------------------------------

pub struct MyRow {
    pub id: i64,
    pub title: String,
    pub subject: String,
    pub opens: Option<i64>,
    pub closes: Option<i64>,
    pub limit_min: Option<i64>,
    pub score: Option<String>,
    pub max: String,
    pub attempts: i64,
    pub pending: bool,
    pub running: Option<i64>,
}

#[derive(Template)]
#[template(path = "my_tests.html")]
struct MyTests {
    c: Ctx,
    open: Vec<MyRow>,
    upcoming: Vec<MyRow>,
    past: Vec<MyRow>,
}

impl MyTests {
    fn when(&self, ms: &i64) -> String {
        crate::text::format_utc(*ms)
    }
}

pub async fn my_tests(state: Arc<AppState>, auth: Auth) -> AppResult<Response> {
    student(&auth.user)?;
    let me = auth.user.id;
    let lang = auth.user.lang;
    let now = now_ms();
    let rows: Vec<(MyRow, String)> = state
        .db
        .read(move |c| {
            let mut st = c.prepare_cached(
                "SELECT a.id, t.title, s.name_ru, s.name_uz, s.name_en, a.opens_at, a.closes_at, t.time_limit_sec,
                        r.score, t.max_score, coalesce(r.attempts_count, 0), coalesce(r.has_pending, 0),
                        (SELECT id FROM attempts x WHERE x.assignment_id = a.id AND x.student_id = ?1 AND x.status = 'in_progress'),
                        a.status
                 FROM assignments a
                 JOIN group_students gs ON gs.group_id = a.group_id AND gs.student_id = ?1
                 JOIN tests t ON t.id = a.test_id
                 JOIN subjects s ON s.id = t.subject_id
                 LEFT JOIN assignment_results r ON r.assignment_id = a.id AND r.student_id = ?1
                 WHERE a.status <> 'cancelled'
                 ORDER BY coalesce(a.closes_at, 9e15), a.created_at DESC LIMIT 500",
            )?;
            let v = st
                .query_map([me], |r| {
                    let (ru, uz, en): (String, Option<String>, Option<String>) = (r.get(2)?, r.get(3)?, r.get(4)?);
                    Ok((
                        MyRow {
                            id: r.get(0)?,
                            title: r.get(1)?,
                            subject: pick(lang, &ru, uz.as_deref(), en.as_deref()),
                            opens: r.get(5)?,
                            closes: r.get(6)?,
                            limit_min: r.get::<_, Option<i64>>(7)?.map(|s| s / 60),
                            score: r.get::<_, Option<f64>>(8)?.map(fmt_num),
                            max: fmt_num(r.get(9)?),
                            attempts: r.get(10)?,
                            pending: r.get(11)?,
                            running: r.get(12)?,
                        },
                        r.get::<_, String>(13)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(v)
        })
        .await?;
    let (mut open, mut upcoming, mut past) = (Vec::new(), Vec::new(), Vec::new());
    for (r, status) in rows {
        if status != "active" || r.closes.is_some_and(|c| c <= now) {
            past.push(r);
        } else if r.opens.is_some_and(|o| o > now) {
            upcoming.push(r);
        } else {
            open.push(r);
        }
    }
    render(&MyTests { c: ctx(&state, &auth, "/tests"), open, upcoming, past })
}

fn pick(lang: crate::i18n::Lang, ru: &str, uz: Option<&str>, en: Option<&str>) -> String {
    crate::i18n::pick(lang, ru, uz, en).into_owned()
}

// ---------------------------------------------------------------------------
// Перед началом
// ---------------------------------------------------------------------------

struct Open {
    test: testing::TestRow,
    opens: Option<i64>,
    closes: Option<i64>,
    active: bool,
}

/// Назначение группы студента. Чужое — 404.
fn my_assignment(c: &Connection, me: i64, id: i64) -> AppResult<Open> {
    let (test, opens, closes, status): (i64, Option<i64>, Option<i64>, String) = c
        .query_row(
            "SELECT a.test_id, a.opens_at, a.closes_at, a.status FROM assignments a
             JOIN group_students gs ON gs.group_id = a.group_id AND gs.student_id = ?2
             WHERE a.id = ?1 AND a.status <> 'cancelled'",
            [id, me],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .ok_or(AppError::NotFound)?;
    Ok(Open { test: testing::load_test(c, test)?, opens, closes, active: status == "active" })
}

impl Open {
    fn is_open(&self, now: i64) -> bool {
        self.active && self.test.status == "published" && self.opens.is_none_or(|o| o <= now) && self.closes.is_none_or(|c| c > now)
    }
}

pub struct PastAttempt {
    pub id: i64,
    pub no: i64,
    pub status: String,
    pub score: String,
    pub pending: i64,
    pub finished: Option<i64>,
}

#[derive(Template)]
#[template(path = "take.html")]
struct TakePage {
    c: Ctx,
    id: i64,
    title: String,
    subject: String,
    limit_min: Option<i64>,
    closes: Option<i64>,
    max: String,
    open: bool,
    running: Option<i64>,
    attempts: Vec<PastAttempt>,
    score: Option<String>,
    rule_last: bool,
    mobile_blocked: bool,
}

impl TakePage {
    fn when(&self, ms: &i64) -> String {
        crate::text::format_utc(*ms)
    }
}

fn past_attempts(c: &Connection, assignment: i64, me: i64) -> AppResult<Vec<PastAttempt>> {
    let mut st = c.prepare_cached(
        "SELECT id, attempt_no, status, auto_score + manual_score, pending_manual, finished_at FROM attempts
         WHERE assignment_id = ?1 AND student_id = ?2 ORDER BY attempt_no DESC",
    )?;
    let v = st
        .query_map([assignment, me], |r| {
            Ok(PastAttempt {
                id: r.get(0)?,
                no: r.get(1)?,
                status: r.get(2)?,
                score: fmt_num(r.get(3)?),
                pending: r.get(4)?,
                finished: r.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

pub async fn take_page(State(state): State<Arc<AppState>>, auth: Auth, headers: HeaderMap, Path(id): Path<i64>) -> AppResult<Response> {
    student(&auth.user)?;
    let me = auth.user.id;
    let lang = auth.user.lang;
    let device = testing::device_of(headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or(""));
    let now = now_ms();
    let page = state
        .db
        .read(move |c| {
            let o = my_assignment(c, me, id)?;
            let (ru, uz, en): (String, Option<String>, Option<String>) = c.query_row(
                "SELECT name_ru, name_uz, name_en FROM subjects WHERE id = ?1",
                [o.test.subject_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            let attempts = past_attempts(c, id, me)?;
            let running = attempts.iter().find(|a| a.status == "in_progress").map(|a| a.id);
            let score: Option<f64> =
                c.query_row("SELECT score FROM assignment_results WHERE assignment_id = ?1 AND student_id = ?2", [id, me], |r| r.get(0)).optional()?.flatten();
            Ok((o, pick(lang, &ru, uz.as_deref(), en.as_deref()), attempts, running, score))
        })
        .await?;
    let (o, subject, attempts, running, score) = page;
    render(&TakePage {
        c: ctx(&state, &auth, "/tests"),
        id,
        open: o.is_open(now),
        title: o.test.title.clone(),
        subject,
        limit_min: o.test.time_limit_sec.map(|s| s / 60),
        closes: o.closes,
        max: fmt_num(o.test.max_score),
        running,
        attempts: attempts.into_iter().filter(|a| a.status != "in_progress").collect(),
        score: score.map(fmt_num),
        rule_last: o.test.scoring_rule == "last",
        mobile_blocked: !o.test.allow_mobile && device != "desktop",
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CsrfForm {
    #[serde(rename = "_csrf")]
    csrf: String,
}

pub async fn start(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(f): Form<CsrfForm>,
) -> AppResult<Response> {
    student(&auth.user)?;
    auth.check_csrf(&f.csrf)?;
    let me = auth.user.id;
    let device = testing::device_of(headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or(""));
    let hash = auth.token_hash;
    let guest = auth.user.guest.is_some();
    let seed = u64::from_le_bytes(crate::security::random_bytes::<8>());
    let r = state
        .db
        .write(move |tx| {
            let now = now_ms();
            let o = my_assignment(tx, me, id)?;
            // Незавершённая попытка продолжается, вторая не создаётся.
            if let Some(a) = tx
                .query_row("SELECT id FROM attempts WHERE assignment_id = ?1 AND student_id = ?2 AND status = 'in_progress'", [id, me], |r| r.get(0))
                .optional()?
            {
                return Ok(Ok(a));
            }
            if !o.is_open(now) {
                return Ok(Err("take-err-closed"));
            }
            if !o.test.allow_mobile && device != "desktop" {
                return Ok(Err("take-err-mobile"));
            }
            if guest && crate::guest::too_many_attempts(tx, me)? {
                return Ok(Err("guest-err-attempts"));
            }
            let a = testing::create_attempt(
                tx,
                testing::NewAttempt { assignment_id: id, student_id: me, device, session_hash: &hash, now, seed },
            )?;
            Ok(Ok(a))
        })
        .await?;
    match r {
        Ok(a) => Ok(Redirect::to(&format!("/attempt/{a}")).into_response()),
        Err(key) => {
            state.push_flash(&auth.token_hash, Flash::Error { key });
            Ok(Redirect::to(&format!("/take/{id}")).into_response())
        }
    }
}

// ---------------------------------------------------------------------------
// Попытка: состояние, картинка, ответы, пульс
// ---------------------------------------------------------------------------

pub struct AttemptRow {
    pub id: i64,
    pub assignment_id: i64,
    pub student_id: i64,
    pub attempt_no: i64,
    pub status: String,
    pub deadline_at: Option<i64>,
    pub current_pos: i64,
    pub session_hash: Vec<u8>,
    pub started_at: i64,
    pub total: i64,
}

fn load_attempt(c: &Connection, id: i64) -> AppResult<AttemptRow> {
    c.query_row(
        "SELECT id, assignment_id, student_id, attempt_no, status, deadline_at, current_pos, session_hash, started_at,
                (SELECT count(*) FROM attempt_questions WHERE attempt_id = a.id)
         FROM attempts a WHERE id = ?1",
        [id],
        |r| {
            Ok(AttemptRow {
                id: r.get(0)?,
                assignment_id: r.get(1)?,
                student_id: r.get(2)?,
                attempt_no: r.get(3)?,
                status: r.get(4)?,
                deadline_at: r.get(5)?,
                current_pos: r.get(6)?,
                session_hash: r.get(7)?,
                started_at: r.get(8)?,
                total: r.get(9)?,
            })
        },
    )
    .optional()?
    .ok_or(AppError::NotFound)
}

/// Своя попытка; срок проверяется здесь же. Чужая — 404.
fn own_attempt(tx: &Transaction<'_>, me: &Auth, id: i64, now: i64) -> AppResult<AttemptRow> {
    student(&me.user)?;
    let mut a = load_attempt(tx, id)?;
    if a.student_id != me.user.id {
        return Err(AppError::NotFound);
    }
    if a.status == "in_progress" {
        if a.deadline_at.is_some_and(|d| d <= now) {
            testing::finish_attempt(tx, id, "expired", now)?;
            a.status = "expired".into();
        } else if a.session_hash != me.token_hash {
            // Тот же студент с другого устройства или браузера: пишем, не прерываем (5.5 [Д]).
            let recent: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM attempt_events WHERE attempt_id = ?1 AND kind = 'second_session' AND server_ts > ?2)",
                params![id, now - 60_000],
                |r| r.get(0),
            )?;
            if !recent {
                tx.execute(
                    "INSERT INTO attempt_events (attempt_id, kind, server_ts, position) VALUES (?1, 'second_session', ?2, ?3)",
                    params![id, now, a.current_pos],
                )?;
            }
        }
    }
    Ok(a)
}

/// Что показать сейчас: без текста вопроса, чисел и ключей.
fn state_json(c: &Connection, a: &AttemptRow, now: i64) -> AppResult<Value> {
    let remaining = a.deadline_at.map(|d| (d - now).max(0));
    if a.status != "in_progress" {
        return Ok(json!({ "status": a.status, "result": format!("/attempt/{}/result", a.id) }));
    }
    if a.current_pos >= a.total {
        return Ok(json!({ "status": "in_progress", "done": true, "total": a.total, "remaining_ms": remaining }));
    }
    let aq = testing::attempt_question(c, a.id, a.current_pos)?;
    let kind = aq.q.key.kind();
    let mut v = json!({
        "status": "in_progress",
        "pos": a.current_pos,
        "total": a.total,
        "kind": kind.code(),
        "remaining_ms": remaining,
        "img": format!("/attempt/{}/q/{}.jpg", a.id, a.current_pos),
        "points": fmt_num(aq.max),
    });
    match kind {
        Kind::Single | Kind::Multiple | Kind::Ordering => v["n"] = json!(aq.order.len()),
        Kind::Matching => {
            v["left"] = json!(aq.q.body.left.len());
            v["n"] = json!(aq.order.len());
        }
        Kind::Formula => {
            if let Key::Formula { vars, .. } = &aq.q.key {
                v["vars"] = json!(vars);
            }
        }
        Kind::Open => v["photo"] = json!(aq.q.allow_photo),
        _ => {}
    }
    Ok(v)
}

fn json_resp(status: StatusCode, v: Value) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "no-store")], v.to_string()).into_response()
}

/// JSON-запросы страницы теста несут CSRF в заголовке.
fn check_csrf_header(auth: &Auth, headers: &HeaderMap) -> AppResult<()> {
    auth.check_csrf(headers.get("x-csrf").and_then(|v| v.to_str().ok()).unwrap_or(""))
}

#[derive(Template)]
#[template(path = "attempt.html")]
struct AttemptPage {
    c: Ctx,
    id: i64,
    title: String,
    mark: String,
}

fn mark_text(c: &Connection, a: &AttemptRow) -> AppResult<String> {
    let name: String = c.query_row(
        "SELECT last_name, first_name, middle_name FROM users WHERE id = ?1",
        [a.student_id],
        |r| Ok(crate::text::short_name(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?.as_deref())),
    )?;
    let date = crate::text::format_utc(a.started_at);
    Ok(format!("{name} · №{} · {}", a.id, date.split(' ').next().unwrap_or("")))
}

pub async fn attempt_page(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>) -> AppResult<Response> {
    student(&auth.user)?;
    let auth2 = Auth { user: auth.user.clone(), token_hash: auth.token_hash, csrf: auth.csrf };
    let r = state
        .db
        .write(move |tx| {
            let now = now_ms();
            let a = own_attempt(tx, &auth2, id, now)?;
            if a.status != "in_progress" {
                return Ok(Err(a.id));
            }
            // Страницу открыли снова: перезагрузка или возврат, пишем в журнал.
            let seen: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM attempt_events WHERE attempt_id = ?1 AND kind <> 'start')
                 OR EXISTS (SELECT 1 FROM attempt_answers WHERE attempt_id = ?1)
                 OR (SELECT last_heartbeat_at FROM attempts WHERE id = ?1) > (SELECT started_at FROM attempts WHERE id = ?1)",
                [id],
                |r| r.get(0),
            )?;
            if seen {
                tx.execute(
                    "INSERT INTO attempt_events (attempt_id, kind, server_ts, position) VALUES (?1, 'reload', ?2, ?3)",
                    params![id, now, a.current_pos],
                )?;
            }
            let t = testing::load_test(tx, tx.query_row("SELECT test_id FROM assignments WHERE id = ?1", [a.assignment_id], |r| r.get(0))?)?;
            Ok(Ok((t.title, mark_text(tx, &a)?)))
        })
        .await?;
    match r {
        Ok((title, mark)) => render(&AttemptPage { c: ctx(&state, &auth, "/tests"), id, title, mark }),
        Err(a) => Ok(Redirect::to(&format!("/attempt/{a}/result")).into_response()),
    }
}

fn clone_auth(a: &Auth) -> Auth {
    Auth { user: a.user.clone(), token_hash: a.token_hash, csrf: a.csrf }
}

pub async fn attempt_state(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>) -> AppResult<Response> {
    let a2 = clone_auth(&auth);
    let v = state
        .db
        .write(move |tx| {
            let now = now_ms();
            let a = own_attempt(tx, &a2, id, now)?;
            state_json(tx, &a, now)
        })
        .await?;
    Ok(json_resp(StatusCode::OK, v))
}

#[derive(Deserialize)]
pub struct ImgQuery {
    #[serde(default)]
    w: Option<String>,
}

/// Лист вопроса для картинки: условие и списки в порядке попытки.
fn sheet<'a>(aq: &'a AQ, t: &crate::i18n::Tr) -> Sheet<'a> {
    let find = |v: &'a [crate::question::Choice], id: &str| v.iter().find(|c| c.id == id).map(|c| c.blocks.as_slice()).unwrap_or(&[]);
    let mut lists = Vec::new();
    match aq.q.key.kind() {
        Kind::Single | Kind::Multiple | Kind::Ordering => lists.push(List {
            heading: None,
            items: aq.order.iter().enumerate().map(|(i, id)| (letter(i), find(&aq.q.body.options, id))).collect(),
        }),
        Kind::Matching => {
            lists.push(List {
                heading: Some(t.get("take-left")),
                items: aq.q.body.left.iter().enumerate().map(|(i, c)| (format!("{}", i + 1), c.blocks.as_slice())).collect(),
            });
            lists.push(List {
                heading: Some(t.get("take-right")),
                items: aq.order.iter().enumerate().map(|(i, id)| (letter(i), find(&aq.q.body.right, id))).collect(),
            });
        }
        _ => {}
    }
    Sheet { stem: &aq.q.body.stem, lists }
}

type MediaMeta = BTreeMap<i64, (Vec<u8>, String, u32, u32)>;

/// Метаданные картинок вопроса: читаются в транзакции, файлы потом с диска.
fn media_meta(c: &Connection, ids: &[i64]) -> AppResult<MediaMeta> {
    let mut m = BTreeMap::new();
    for id in ids {
        if let Some(row) = c
            .query_row("SELECT sha256, mime, width, height FROM media WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()?
        {
            m.insert(*id, row);
        }
    }
    Ok(m)
}

fn media_loader(dir: Option<std::path::PathBuf>, rows: MediaMeta) -> impl Fn(i64) -> Option<MediaImage> {
    move |id| {
        let (hash, mime, w, h) = rows.get(&id)?;
        let h32: [u8; 32] = hash.clone().try_into().ok()?;
        let hex = crate::security::hex(&h32);
        let data = std::fs::read(dir.as_ref()?.join(&hex[0..2]).join(&hex[2..4]).join(&hex)).ok()?;
        let mime: &'static str = match mime.as_str() {
            "image/png" => "image/png",
            "image/jpeg" => "image/jpeg",
            _ => "image/webp",
        };
        Some(MediaImage { mime, data, w: *w, h: *h })
    }
}

/// Картинка текущего вопроса (только текущего: прошлые и будущие не отдаются).
pub async fn question_image(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path((id, file)): Path<(i64, String)>,
    Query(q): Query<ImgQuery>,
) -> AppResult<Response> {
    let pos: i64 = file.strip_suffix(".jpg").and_then(|s| s.parse().ok()).ok_or(AppError::NotFound)?;
    let width = Width::parse(q.w.as_deref().unwrap_or("w"));
    let a2 = clone_auth(&auth);
    let (a, aq, mark, meta) = state
        .db
        .write(move |tx| {
            let now = now_ms();
            let a = own_attempt(tx, &a2, id, now)?;
            if a.status != "in_progress" || a.current_pos != pos {
                return Err(AppError::NotFound);
            }
            let aq = testing::attempt_question(tx, id, pos)?;
            let mark = mark_text(tx, &a)?;
            let meta = media_meta(tx, &aq.q.media_ids())?;
            Ok((a, aq, mark, meta))
        })
        .await?;
    // Готовая картинка лежит на диске: повторная загрузка страницы не рисует заново.
    // Гостевые попытки не кэшируются: их удаляют, а посторонние не должны занимать диск.
    let cache = state.cfg.media_dir.as_ref().filter(|_| !state.cfg.demo).map(|d| d.join("attempts").join(a.id.to_string()).join(format!("{pos}-{}.jpg", width.code())));
    if let Some(p) = &cache
        && let Ok(bytes) = tokio::fs::read(p).await
    {
        return Ok(jpeg(bytes));
    }
    let tex = state.tex.clone();
    let t = crate::i18n::Tr::new(auth.user.lang);
    let dir = state.cfg.media_dir.clone();
    let seed = (a.id as u64).wrapping_mul(1_000_003) ^ pos as u64;
    let bytes = tokio::task::spawn_blocking(move || -> AppResult<Vec<u8>> {
        let loader = media_loader(dir, meta);
        let s = sheet(&aq, &t);
        let tex: &dyn TexRender = tex.as_ref();
        raster::render_jpeg(&s, &aq.vals, tex, &loader, width, &raster::Mark { text: &mark, seed }).map_err(AppError::internal)
    })
    .await
    .map_err(|e| AppError::internal(format!("join: {e}")))??;
    if let Some(p) = cache {
        let b2 = bytes.clone();
        let _ = tokio::task::spawn_blocking(move || {
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let tmp = p.with_extension("part");
            std::fs::write(&tmp, &b2).and_then(|_| std::fs::rename(&tmp, &p))
        })
        .await;
    }
    Ok(jpeg(bytes))
}

fn jpeg(bytes: Vec<u8>) -> Response {
    ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "private, no-store")], Body::from(bytes)).into_response()
}

/// Ответ из браузера: номера в показанном порядке, не id.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientAnswer {
    pos: i64,
    #[serde(default)]
    choice: Option<usize>,
    #[serde(default)]
    choices: Option<Vec<usize>>,
    #[serde(default)]
    value: Option<String>,
    /// Для каждого левого элемента номер правого (или null).
    #[serde(default)]
    pairs: Option<Vec<Option<usize>>>,
    #[serde(default)]
    order: Option<Vec<usize>>,
    #[serde(default)]
    photo: Option<i64>,
}

fn to_answer(aq: &AQ, c: &ClientAnswer) -> Result<Answer, &'static str> {
    let id_at = |i: usize| aq.order.get(i).cloned().ok_or("take-err-answer");
    let mut a = Answer { choice: None, choices: None, value: None, pairs: None, order: None, photo: None };
    match aq.q.key.kind() {
        Kind::Single => a.choice = c.choice.map(id_at).transpose()?,
        Kind::Multiple => {
            let mut v: Vec<String> = c.choices.iter().flatten().map(|i| id_at(*i)).collect::<Result<_, _>>()?;
            v.sort();
            v.dedup();
            a.choices = Some(v);
        }
        Kind::Ordering => {
            if let Some(o) = &c.order {
                let v: Vec<String> = o.iter().map(|i| id_at(*i)).collect::<Result<_, _>>()?;
                a.order = Some(v);
            }
        }
        Kind::Matching => {
            let mut m = BTreeMap::new();
            for (li, r) in c.pairs.iter().flatten().enumerate() {
                let left = aq.q.body.left.get(li).ok_or("take-err-answer")?;
                if let Some(r) = r {
                    m.insert(left.id.clone(), id_at(*r)?);
                }
            }
            a.pairs = Some(m);
        }
        Kind::Number | Kind::Formula | Kind::ShortText | Kind::Open => {
            let v = c.value.clone().unwrap_or_default();
            if v.chars().count() > testing::MAX_TEXT {
                return Err("take-err-long");
            }
            a.value = Some(v.trim().to_owned());
            if aq.q.allow_photo {
                a.photo = c.photo;
            }
        }
    }
    Ok(a)
}

pub async fn answer(State(state): State<Arc<AppState>>, auth: Auth, headers: HeaderMap, Path(id): Path<i64>, body: Bytes) -> AppResult<Response> {
    check_csrf_header(&auth, &headers)?;
    let ca: ClientAnswer = serde_json::from_slice(&body).map_err(|_| AppError::BadRequest)?;
    let a2 = clone_auth(&auth);
    let t = crate::i18n::Tr::new(auth.user.lang);
    let (status, v) = state
        .db
        .write(move |tx| {
            let now = now_ms();
            let a = own_attempt(tx, &a2, id, now)?;
            if a.status != "in_progress" {
                return Ok((StatusCode::GONE, state_json(tx, &a, now)?));
            }
            if ca.pos != a.current_pos {
                // Повтор уже принятого ответа (обрыв сети) безопасен; прочее пишется в журнал.
                if ca.pos == a.current_pos - 1 {
                    return Ok((StatusCode::OK, state_json(tx, &a, now)?));
                }
                tx.execute(
                    "INSERT INTO attempt_events (attempt_id, kind, server_ts, position, detail) VALUES (?1, 'stale_answer', ?2, ?3, ?4)",
                    params![id, now, a.current_pos, format!("ответ на вопрос {}", ca.pos + 1)],
                )?;
                return Ok((StatusCode::CONFLICT, json!({ "error": t.get("take-err-stale") })));
            }
            let aq = testing::attempt_question(tx, id, a.current_pos)?;
            let ans = match to_answer(&aq, &ca) {
                Ok(x) => x,
                Err(k) => return Ok((StatusCode::UNPROCESSABLE_ENTITY, json!({ "error": t.get(k) }))),
            };
            if let Some(p) = ans.photo {
                let ok: bool = tx.query_row("SELECT EXISTS (SELECT 1 FROM media WHERE id = ?1 AND uploaded_by = ?2)", [p, a.student_id], |r| r.get(0))?;
                if !ok {
                    return Ok((StatusCode::UNPROCESSABLE_ENTITY, json!({ "error": t.get("take-err-answer") })));
                }
            }
            let score = testing::grade(&aq.q, &aq.vals, &ans, aq.max);
            let grading = if score.is_some() { "auto" } else { "pending_manual" };
            let empty = ans.value.as_deref().is_some_and(str::is_empty) && ans.photo.is_none();
            // Пустой открытый ответ проверять нечего: 0 баллов сразу.
            let (grading, score) = if grading == "pending_manual" && empty { ("auto", Some(0.0)) } else { (grading, score) };
            let json = serde_json::to_string(&ans).map_err(|e| AppError::internal(format!("json: {e}")))?;
            tx.execute(
                "INSERT INTO attempt_answers (attempt_id, position, answer, answered_at, grading, score) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (attempt_id, position) DO UPDATE SET answer = excluded.answer, answered_at = excluded.answered_at,
                   grading = excluded.grading, score = excluded.score",
                params![id, a.current_pos, json, now, grading, score],
            )?;
            tx.execute("UPDATE attempts SET current_pos = current_pos + 1, last_heartbeat_at = ?2, connection_lost = 0 WHERE id = ?1", params![id, now])?;
            let a = load_attempt(tx, id)?;
            Ok((StatusCode::OK, state_json(tx, &a, now)?))
        })
        .await?;
    Ok(json_resp(status, v))
}

#[derive(Deserialize)]
pub struct ClientEvent {
    kind: String,
    #[serde(default)]
    detail: Option<String>,
    #[serde(default)]
    ms: Option<i64>,
    #[serde(default)]
    t: Option<i64>,
}

#[derive(Deserialize)]
pub struct Heartbeat {
    #[serde(default)]
    events: Vec<ClientEvent>,
}

const CLIENT_KINDS: &[&str] = &[
    "fullscreen_exit", "blur", "tab_hidden", "copy", "paste", "cut", "select", "contextmenu", "print", "hotkey",
    "printscreen", "mouse_leave", "devtools", "watermark_tamper", "resize", "drag",
];
const MAX_EVENTS_PER_BEAT: usize = 200;
const MAX_EVENTS: i64 = 5000;

pub async fn heartbeat(State(state): State<Arc<AppState>>, auth: Auth, headers: HeaderMap, Path(id): Path<i64>, body: Bytes) -> AppResult<Response> {
    check_csrf_header(&auth, &headers)?;
    let hb: Heartbeat = serde_json::from_slice(&body).map_err(|_| AppError::BadRequest)?;
    let a2 = clone_auth(&auth);
    let v = state
        .db
        .write(move |tx| {
            let now = now_ms();
            let a = own_attempt(tx, &a2, id, now)?;
            if a.status != "in_progress" {
                return state_json(tx, &a, now);
            }
            let (count, flag_focus, flag_away): (i64, i64, i64) = tx.query_row(
                "SELECT x.events_count, t.flag_focus_losses, t.flag_away_sec FROM attempts x
                 JOIN assignments a ON a.id = x.assignment_id JOIN tests t ON t.id = a.test_id WHERE x.id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            let room = (MAX_EVENTS - count).max(0) as usize;
            let (mut focus, mut away, mut blocked, mut fs, mut n) = (0i64, 0i64, 0i64, 0i64, 0i64);
            for e in hb.events.iter().take(MAX_EVENTS_PER_BEAT.min(room)) {
                let Some(kind) = CLIENT_KINDS.iter().find(|k| **k == e.kind) else { continue };
                let ms = e.ms.filter(|m| (0..86_400_000).contains(m));
                match *kind {
                    "blur" => {
                        focus += 1;
                        away += ms.unwrap_or(0);
                    }
                    "fullscreen_exit" => fs += 1,
                    "copy" | "paste" | "cut" | "select" | "contextmenu" | "print" | "hotkey" | "printscreen" | "drag" => blocked += 1,
                    _ => {}
                }
                let detail: Option<String> = e.detail.as_deref().map(|d| d.chars().take(200).collect());
                tx.execute(
                    "INSERT INTO attempt_events (attempt_id, kind, server_ts, client_ts, duration_ms, position, detail)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![id, kind, now, e.t, ms, a.current_pos, detail],
                )?;
                n += 1;
            }
            tx.execute(
                "UPDATE attempts SET last_heartbeat_at = ?2, connection_lost = 0, events_count = events_count + ?3,
                   focus_losses = focus_losses + ?4, away_ms = away_ms + ?5, blocked_actions = blocked_actions + ?6,
                   fullscreen_exits = fullscreen_exits + ?7,
                   flagged = (focus_losses + ?4 > ?8 OR away_ms + ?5 > ?9 * 1000)
                 WHERE id = ?1",
                params![id, now, n, focus, away, blocked, fs, flag_focus, flag_away],
            )?;
            let remaining = a.deadline_at.map(|d| (d - now).max(0));
            Ok(json!({ "status": "in_progress", "remaining_ms": remaining }))
        })
        .await?;
    Ok(json_resp(StatusCode::OK, v))
}

pub async fn submit(State(state): State<Arc<AppState>>, auth: Auth, headers: HeaderMap, Path(id): Path<i64>) -> AppResult<Response> {
    check_csrf_header(&auth, &headers)?;
    let a2 = clone_auth(&auth);
    state
        .db
        .write(move |tx| {
            let now = now_ms();
            let a = own_attempt(tx, &a2, id, now)?;
            if a.status == "in_progress" {
                testing::finish_attempt(tx, id, "submitted", now)?;
            }
            Ok(())
        })
        .await?;
    Ok(json_resp(StatusCode::OK, json!({ "status": "submitted", "result": format!("/attempt/{id}/result") })))
}

/// Предпросмотр формулы, которую вводит студент: выражение → LaTeX → SVG.
#[derive(Deserialize)]
pub struct TexReq {
    expr: String,
}

pub async fn formula_preview(State(state): State<Arc<AppState>>, auth: Auth, headers: HeaderMap, Path(id): Path<i64>, body: Bytes) -> AppResult<Response> {
    check_csrf_header(&auth, &headers)?;
    student(&auth.user)?;
    let req: TexReq = serde_json::from_slice(&body).map_err(|_| AppError::BadRequest)?;
    let me = auth.user.id;
    let ok = state
        .db
        .read(move |c| Ok(c.query_row("SELECT EXISTS (SELECT 1 FROM attempts WHERE id = ?1 AND student_id = ?2 AND status = 'in_progress')", [id, me], |r| r.get::<_, bool>(0))?))
        .await?;
    if !ok {
        return Err(AppError::NotFound);
    }
    let t = crate::i18n::Tr::new(auth.user.lang);
    let v = match expr::parse(req.expr.trim()) {
        Err(e) => json!({ "error": t.get(e.key) }),
        Ok(e) => {
            let tex_src = e.to_tex();
            let tex = state.tex.clone();
            let svg = tokio::task::spawn_blocking(move || tex.svg(&tex_src, false)).await.map_err(|e| AppError::internal(format!("join: {e}")))?;
            json!({ "svg": svg })
        }
    };
    Ok(json_resp(StatusCode::OK, v))
}

/// Фото решения к развёрнутому ответу (01-tz.md, 5.4).
pub async fn upload_photo(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>, mp: Multipart) -> AppResult<Response> {
    student(&auth.user)?;
    let me = auth.user.id;
    let ok = state
        .db
        .read(move |c| {
            let a = load_attempt(c, id)?;
            if a.student_id != me || a.status != "in_progress" || a.current_pos >= a.total {
                return Ok(false);
            }
            let aq = testing::attempt_question(c, id, a.current_pos)?;
            Ok(aq.q.allow_photo)
        })
        .await?;
    if !ok {
        return Err(AppError::NotFound);
    }
    super::bank::upload_media_any(state, auth, mp).await
}

// ---------------------------------------------------------------------------
// Результат для студента
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "attempt_result.html")]
struct ResultPage {
    c: Ctx,
    assignment: i64,
    title: String,
    no: i64,
    status: String,
    score: String,
    max: String,
    pending: i64,
    answered: i64,
    total: i64,
}

pub async fn result(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>) -> AppResult<Response> {
    let a2 = clone_auth(&auth);
    let page = state
        .db
        .write(move |tx| {
            let now = now_ms();
            let a = own_attempt(tx, &a2, id, now)?;
            if a.status == "in_progress" {
                return Ok(None);
            }
            let (score, max, pending): (f64, f64, i64) =
                tx.query_row("SELECT auto_score + manual_score, max_score, pending_manual FROM attempts WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            let answered: i64 = tx.query_row("SELECT count(*) FROM attempt_answers WHERE attempt_id = ?1", [id], |r| r.get(0))?;
            let title: String = tx.query_row(
                "SELECT t.title FROM assignments a JOIN tests t ON t.id = a.test_id WHERE a.id = ?1",
                [a.assignment_id],
                |r| r.get(0),
            )?;
            Ok(Some((a, title, score, max, pending, answered)))
        })
        .await?;
    let Some((a, title, score, max, pending, answered)) = page else {
        return Ok(Redirect::to(&format!("/attempt/{id}")).into_response());
    };
    render(&ResultPage {
        c: ctx(&state, &auth, "/tests"),
        assignment: a.assignment_id,
        title,
        no: a.attempt_no,
        status: a.status,
        score: fmt_num(score),
        max: fmt_num(max),
        pending,
        answered,
        total: a.total,
    })
}

// ---------------------------------------------------------------------------
// Попытка глазами преподавателя
// ---------------------------------------------------------------------------

pub struct ReviewItem {
    pub n: i64,
    pub kind: &'static str,
    pub stem: String,
    pub options: Vec<(String, String, bool)>,
    pub answer: String,
    pub correct: String,
    pub score: String,
    pub max: String,
    pub pending: bool,
}

pub struct EventRow {
    pub at: String,
    pub kind: String,
    pub pos: String,
    pub detail: String,
    pub duration: String,
}

#[derive(Template)]
#[template(path = "attempt_review.html")]
struct ReviewPage {
    c: Ctx,
    assignment: i64,
    student: String,
    no: i64,
    status: String,
    device: String,
    score: String,
    max: String,
    items: Vec<ReviewItem>,
    events: Vec<EventRow>,
    summary: (i64, i64, i64, i64, bool),
}

impl ReviewPage {
    fn kind_label(&self, k: &str) -> String {
        self.c.t.get(&format!("q-kind-{k}"))
    }
    fn event_label(&self, k: &str) -> String {
        self.c.t.get(&format!("ev-{k}"))
    }
}

fn describe_answer(aq: &AQ, ans: &Answer, html: &dyn Fn(&[Block]) -> String) -> String {
    let pos_of = |id: &str| aq.order.iter().position(|x| x == id).map(letter).unwrap_or_else(|| "?".into());
    match aq.q.key.kind() {
        Kind::Single => ans.choice.as_deref().map(pos_of).unwrap_or_default(),
        Kind::Multiple => {
            let mut v: Vec<String> = ans.choices.iter().flatten().map(|c| pos_of(c)).collect();
            v.sort();
            v.join(", ")
        }
        Kind::Ordering => ans.order.iter().flatten().map(|c| pos_of(c)).collect::<Vec<_>>().join(" → "),
        Kind::Matching => aq
            .q
            .body
            .left
            .iter()
            .enumerate()
            .map(|(i, l)| format!("{}–{}", i + 1, ans.pairs.as_ref().and_then(|p| p.get(&l.id)).map(|r| pos_of(r)).unwrap_or_else(|| "·".into())))
            .collect::<Vec<_>>()
            .join(", "),
        _ => {
            let _ = html;
            let mut s = ans.value.clone().unwrap_or_default();
            if let Some(p) = ans.photo {
                s.push_str(&format!(" [фото {p}]"));
            }
            s
        }
    }
}

fn describe_key(aq: &AQ) -> String {
    let pos_of = |id: &str| aq.order.iter().position(|x| x == id).map(letter).unwrap_or_else(|| "?".into());
    match &aq.q.key {
        Key::Single { correct } => pos_of(correct),
        Key::Multiple { correct } => {
            let mut v: Vec<String> = correct.iter().map(|c| pos_of(c)).collect();
            v.sort();
            v.join(", ")
        }
        Key::Ordering { order } => order.iter().map(|c| pos_of(c)).collect::<Vec<_>>().join(" → "),
        Key::Matching { pairs } => pairs
            .iter()
            .map(|(l, r)| format!("{}–{}", aq.q.body.left.iter().position(|x| &x.id == l).map(|i| i + 1).unwrap_or(0), pos_of(r)))
            .collect::<Vec<_>>()
            .join(", "),
        Key::Number { expr: e, .. } => expr::parse(e).ok().and_then(|x| x.eval(&aq.vals)).map(fmt_num).unwrap_or_default(),
        Key::Formula { expr: e, .. } => e.clone(),
        Key::ShortText { accepted } => accepted.join(" · "),
        Key::Open { criteria } => criteria.clone(),
    }
}

pub async fn review(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>) -> AppResult<Response> {
    let me = auth.user.clone();
    let tex = state.tex.clone();
    let page = state
        .db
        .read(move |c| {
            let a = load_attempt(c, id)?;
            super::tests::assignment_scope(c, &me, a.assignment_id)?;
            if crate::guest::is_other_guest(c, me.guest, a.student_id)? {
                return Err(AppError::NotFound);
            }
            let student: String = c.query_row(
                "SELECT last_name, first_name, middle_name FROM users WHERE id = ?1",
                [a.student_id],
                |r| Ok(crate::text::full_name(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?.as_deref())),
            )?;
            let (device, score, max, focus, away, blocked, fs, flagged): (String, f64, f64, i64, i64, i64, i64, bool) = c.query_row(
                "SELECT device, auto_score + manual_score, max_score, focus_losses, away_ms, blocked_actions, fullscreen_exits, flagged FROM attempts WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)),
            )?;
            let mut raw = Vec::new();
            for pos in 0..a.total {
                let aq = testing::attempt_question(c, id, pos)?;
                let ans: Option<(String, String, Option<f64>)> = c
                    .query_row(
                        "SELECT answer, grading, score FROM attempt_answers WHERE attempt_id = ?1 AND position = ?2",
                        [id, pos],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()?;
                raw.push((pos, aq, ans));
            }
            let mut st = c.prepare_cached(
                "SELECT server_ts, kind, position, detail, duration_ms FROM attempt_events WHERE attempt_id = ?1 ORDER BY server_ts, id LIMIT 5000",
            )?;
            let started = a.started_at;
            let events = st
                .query_map([id], |r| {
                    let ts: i64 = r.get(0)?;
                    let s = (ts - started).max(0) / 1000;
                    Ok(EventRow {
                        at: format!("{:02}:{:02}", s / 60, s % 60),
                        kind: r.get(1)?,
                        pos: r.get::<_, Option<i64>>(2)?.map(|p| (p + 1).to_string()).unwrap_or_default(),
                        detail: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                        duration: r.get::<_, Option<i64>>(4)?.map(|d| format!("{:.1} s", d as f64 / 1000.0)).unwrap_or_default(),
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok((a, student, device, score, max, (focus, away / 1000, blocked, fs, flagged), raw, events))
        })
        .await?;
    let (a, student, device, score, max, summary, raw, mut events) = page;
    {
        let t = crate::i18n::Tr::new(auth.user.lang);
        for e in &mut events {
            // Позиция за последним вопросом значит «после ответов»; код устройства переводится.
            if e.pos.parse::<i64>().is_ok_and(|p| p > a.total) {
                e.pos.clear();
            }
            if matches!(e.detail.as_str(), "desktop" | "phone" | "tablet") {
                e.detail = t.get(&format!("dev-{}", e.detail));
            }
        }
    }
    let items = tokio::task::spawn_blocking(move || {
        let tex: &dyn TexRender = tex.as_ref();
        raw.into_iter()
            .map(|(pos, aq, ans)| {
                let html = |b: &[Block]| qr::blocks(b, &aq.vals, tex);
                let find = |v: &[crate::question::Choice], id: &str| v.iter().find(|c| c.id == id).map(|c| html(&c.blocks)).unwrap_or_default();
                let mut options: Vec<(String, String, bool)> = Vec::new();
                match &aq.q.key {
                    Key::Single { .. } | Key::Multiple { .. } | Key::Ordering { .. } => {
                        let correct: Vec<String> = match &aq.q.key {
                            Key::Single { correct } => vec![correct.clone()],
                            Key::Multiple { correct } => correct.clone(),
                            _ => vec![],
                        };
                        for (i, id) in aq.order.iter().enumerate() {
                            options.push((letter(i), find(&aq.q.body.options, id), correct.contains(id)));
                        }
                    }
                    Key::Matching { .. } => {
                        for (i, l) in aq.q.body.left.iter().enumerate() {
                            options.push((format!("{}", i + 1), html(&l.blocks), false));
                        }
                        for (i, id) in aq.order.iter().enumerate() {
                            options.push((letter(i), find(&aq.q.body.right, id), false));
                        }
                    }
                    _ => {}
                }
                let parsed: Option<(Answer, String, Option<f64>)> =
                    ans.and_then(|(j, g, s)| serde_json::from_str::<Answer>(&j).ok().map(|x| (x, g, s)));
                let (answer, score, pending) = match &parsed {
                    Some((x, g, s)) => (describe_answer(&aq, x, &html), s.map(fmt_num).unwrap_or_default(), g == "pending_manual"),
                    None => (String::new(), "0".into(), false),
                };
                ReviewItem {
                    n: pos + 1,
                    kind: aq.q.key.kind().code(),
                    stem: html(&aq.q.body.stem),
                    options,
                    answer,
                    correct: describe_key(&aq),
                    score,
                    max: fmt_num(aq.max),
                    pending,
                }
            })
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|e| AppError::internal(format!("join: {e}")))?;
    render(&ReviewPage {
        c: ctx(&state, &auth, "/tests"),
        assignment: a.assignment_id,
        student,
        no: a.attempt_no,
        status: a.status,
        device,
        score: fmt_num(score),
        max: fmt_num(max),
        items,
        events,
        summary,
    })
}
