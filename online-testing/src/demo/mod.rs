//! Вымышленные студенты, группы, вопросы, тесты и попытки для демо.
//!
//! Каждая созданная запись отмечена в `demo_records`, логины начинаются с
//! `demo.`. По отметкам всё удаляется разом. Настоящие учётные записи не
//! меняются: у преподавателя только появляются группы и тесты.

mod catalog;

use std::collections::{BTreeMap, HashSet};

use rusqlite::{Connection, Transaction, params};

use crate::error::{AppError, AppResult};
use crate::question::{Body, Choice, Key, Param, Question, Rng, expr, fmt_num, markup};
use crate::security::random_bytes;
use crate::testing::{self, AQ, Answer, NewAttempt};
use crate::text::{Fio, full_name, login_base};
use crate::web::{audit, unique_login};
use catalog::{Ans, Q, SUBJECTS};

const MIN: i64 = 60_000;
const DAY: i64 = 86_400_000;

/// Что создать: у какого преподавателя сколько студентов в каждой группе.
pub struct Plan {
    seed: u64,
    teachers: Vec<(i64, Vec<usize>)>,
}

impl Plan {
    pub fn students(&self) -> usize {
        self.teachers.iter().flat_map(|t| &t.1).sum()
    }
}

/// Действующие преподаватели кафедры, у которых ещё нет групп.
pub fn plan(c: &Connection, dept: i64, seed: u64) -> AppResult<Plan> {
    let mut rng = Rng::new(seed);
    let ids: Vec<i64> = c
        .prepare_cached(
            "SELECT id FROM users u WHERE department_id = ?1 AND role = 'teacher' AND status = 'active'
               AND NOT EXISTS (SELECT 1 FROM group_teachers gt JOIN groups g ON g.id = gt.group_id
                               WHERE gt.teacher_id = u.id AND g.status = 'active')
             ORDER BY last_name, first_name, id",
        )?
        .query_map([dept], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let teachers = ids
        .into_iter()
        .map(|id| {
            let groups = 1 + below(&mut rng, 2);
            (id, (0..groups).map(|_| 20 + below(&mut rng, 9)).collect())
        })
        .collect();
    Ok(Plan { seed, teachers })
}

pub struct Student {
    pub name: String,
    pub group: String,
    pub login: String,
    pub password: String,
}

/// Сколько вымышленных студентов на кафедре. `None`, если вымышленного нет совсем.
pub fn count(c: &Connection, dept: i64) -> AppResult<Option<i64>> {
    let (all, users): (i64, i64) = c.query_row(
        "SELECT count(*), count(*) FILTER (WHERE kind = 'user') FROM demo_records WHERE department_id = ?1",
        [dept],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok((all > 0).then_some(users))
}

fn below(rng: &mut Rng, n: usize) -> usize {
    (rng.next_u64() % n as u64) as usize
}

fn chance(rng: &mut Rng, p: f64) -> bool {
    rng.f64() < p
}

fn mark(tx: &Transaction<'_>, dept: i64, kind: &str) -> AppResult<i64> {
    let id = tx.last_insert_rowid();
    tx.prepare_cached("INSERT INTO demo_records (kind, id, department_id) VALUES (?1, ?2, ?3)")?
        .execute(params![kind, id, dept])?;
    Ok(id)
}

/// Заполняет кафедру по плану. `secrets` — пароли и их хэши, по одному на студента.
pub fn fill(tx: &Transaction<'_>, actor: i64, dept: i64, plan: &Plan, secrets: Vec<(String, String)>, now: i64) -> AppResult<Vec<Student>> {
    let mut rng = Rng::new(plan.seed.wrapping_add(1));
    let mut secrets = secrets.into_iter();
    let mut names = Names::load(tx, dept)?;
    let mut out = Vec::new();
    // Пока считались пароли, преподаватель мог сам завести группу или кто-то нажал кнопку второй раз.
    let free: HashSet<i64> = self::plan(tx, dept, plan.seed)?.teachers.into_iter().map(|t| t.0).collect();
    let offset: i64 = tx.query_row("SELECT count(*) FROM demo_records WHERE kind = 'test' AND department_id = ?1", [dept], |r| r.get(0))?;
    for (n, (teacher, sizes)) in plan.teachers.iter().filter(|t| free.contains(&t.0)).enumerate() {
        let mut groups = Vec::new();
        for &size in sizes {
            let (gid, gname) = new_group(tx, dept, *teacher, now)?;
            let mut members = Vec::with_capacity(size);
            for _ in 0..size {
                let (password, hash) = secrets.next().ok_or_else(|| AppError::internal("паролей меньше, чем студентов"))?;
                let fio = names.next(&mut rng);
                let login = unique_login(tx, &format!("demo.{}", login_base(&fio, None)))?;
                tx.prepare_cached(
                    "INSERT INTO users (login, password_hash, role, department_id, last_name, first_name, middle_name,
                                        must_change_password, created_by, created_at, password_changed_at)
                     VALUES (?1, ?2, 'student', ?3, ?4, ?5, ?6, 1, ?7, ?8, ?8)",
                )?
                .execute(params![login, hash, dept, fio.last, fio.first, fio.middle, teacher, now])?;
                let id = mark(tx, dept, "user")?;
                tx.prepare_cached("INSERT INTO group_students (group_id, student_id, added_at) VALUES (?1, ?2, ?3)")?
                    .execute([gid, id, now])?;
                members.push(id);
                out.push(Student { name: full_name(&fio.last, &fio.first, fio.middle.as_deref()), group: gname.clone(), login, password });
            }
            groups.push((gid, members));
        }
        let subject = &SUBJECTS[(offset as usize / 2 + n) % SUBJECTS.len()];
        add_tests(tx, &mut rng, dept, *teacher, subject, &groups, now)?;
    }
    if !out.is_empty() {
        audit(tx, Some(actor), "demo_fill", None, Some(dept), Some(serde_json::json!({ "code": dept_code(tx, dept)?, "students": out.len() })))?;
    }
    Ok(out)
}

fn dept_code(c: &Connection, dept: i64) -> AppResult<String> {
    Ok(c.query_row("SELECT code FROM departments WHERE id = ?1", [dept], |r| r.get(0))?)
}

/// ФИО без повторов и без фамилий настоящих людей кафедры.
struct Names {
    used: HashSet<String>,
    last: Vec<&'static str>,
}

impl Names {
    fn load(c: &Connection, dept: i64) -> AppResult<Names> {
        let real: HashSet<String> = c
            .prepare(
                "SELECT last_name FROM users WHERE department_id = ?1
                   AND id NOT IN (SELECT id FROM demo_records WHERE kind = 'user')",
            )?
            .query_map([dept], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let used = c
            .prepare("SELECT last_name, first_name, middle_name FROM users WHERE department_id = ?1")?
            .query_map([dept], |r| {
                Ok(full_name(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?.as_deref()))
            })?
            .collect::<Result<_, _>>()?;
        let mut last: Vec<&str> = catalog::LAST.iter().copied().filter(|l| !real.contains(*l) && !real.contains(&format!("{l}а"))).collect();
        if last.is_empty() {
            last = catalog::LAST.to_vec();
        }
        Ok(Names { used, last })
    }

    fn next(&mut self, rng: &mut Rng) -> Fio {
        loop {
            let last = self.last[below(rng, self.last.len())];
            let middle = catalog::MIDDLE[below(rng, catalog::MIDDLE.len())];
            let fio = if chance(rng, 0.5) {
                Fio { last: last.to_owned(), first: catalog::MALE[below(rng, catalog::MALE.len())].to_owned(), middle: Some(middle.0.to_owned()) }
            } else {
                Fio { last: format!("{last}а"), first: catalog::FEMALE[below(rng, catalog::FEMALE.len())].to_owned(), middle: Some(middle.1.to_owned()) }
            };
            // Сочетаний больше двадцати тысяч, но при полном переборе цикл не должен зависнуть.
            if self.used.insert(full_name(&fio.last, &fio.first, fio.middle.as_deref())) || self.used.len() > 10_000 {
                return fio;
            }
        }
    }
}

fn new_group(tx: &Transaction<'_>, dept: i64, teacher: i64, now: i64) -> AppResult<(i64, String)> {
    let mut n = 0;
    let name = loop {
        let name = format!("АТП-{}-{}з", 22 + n % 4, 1 + n / 4);
        let taken: bool = tx
            .prepare_cached("SELECT EXISTS (SELECT 1 FROM groups WHERE department_id = ?1 AND name = ?2)")?
            .query_row(params![dept, name], |r| r.get(0))?;
        if !taken {
            break name;
        }
        n += 1;
    };
    tx.execute("INSERT INTO groups (name, owner_id, department_id, created_at) VALUES (?1, ?2, ?3, ?4)", params![name, teacher, dept, now])?;
    let id = mark(tx, dept, "group")?;
    tx.execute("INSERT INTO group_teachers (group_id, teacher_id, added_at) VALUES (?1, ?2, ?3)", [id, teacher, now])?;
    Ok((id, name))
}

fn subject_and_topics(tx: &Transaction<'_>, dept: i64, s: &catalog::Subject, now: i64) -> AppResult<(i64, [i64; 2])> {
    // Предмет с таким названием мог завести руководитель: берём его и не отмечаем.
    let added = tx.execute(
        "INSERT INTO subjects (department_id, name_ru, created_at) VALUES (?1, ?2, ?3) ON CONFLICT (department_id, name_ru) DO NOTHING",
        params![dept, s.name, now],
    )?;
    if added == 1 {
        mark(tx, dept, "subject")?;
    }
    let sid: i64 = tx.query_row("SELECT id FROM subjects WHERE department_id = ?1 AND name_ru = ?2", params![dept, s.name], |r| r.get(0))?;
    let mut topics = [0; 2];
    for (t, slot) in s.topics.iter().zip(&mut topics) {
        let added = tx.execute(
            "INSERT INTO topics (subject_id, name, position)
             VALUES (?1, ?2, (SELECT coalesce(max(position) + 1, 0) FROM topics WHERE subject_id = ?1))
             ON CONFLICT (subject_id, name) DO NOTHING",
            params![sid, t.name],
        )?;
        if added == 1 {
            mark(tx, dept, "topic")?;
        }
        *slot = tx.query_row("SELECT id FROM topics WHERE subject_id = ?1 AND name = ?2", params![sid, t.name], |r| r.get(0))?;
    }
    Ok((sid, topics))
}

fn letter_id(i: usize) -> String {
    ((b'a' + i as u8) as char).to_string()
}

/// Вопрос каталога в том виде, в каком его хранит банк.
fn build(q: &Q, shift: usize) -> Result<Question, &'static str> {
    let mut params = BTreeMap::new();
    if let Ans::Number { params: p, .. } = &q.ans {
        for &(name, min, max, step) in *p {
            params.insert(name.to_owned(), Param { min, max, step });
        }
    }
    let names: Vec<String> = params.keys().cloned().collect();
    let blocks = |s: &str| markup::parse(s, &names);
    let choices = |items: &[&str]| -> Result<Vec<Choice>, &'static str> {
        items.iter().enumerate().map(|(i, s)| Ok(Choice { id: letter_id(i), blocks: blocks(s)? })).collect()
    };
    // В банке верный вариант не должен всегда стоять первым.
    let rotated = |mut v: Vec<Choice>| {
        let n = v.len();
        v.rotate_right(shift % n);
        v
    };
    let mut body = Body { stem: blocks(q.stem)?, ..Body::default() };
    let mut partial = false;
    let key = match &q.ans {
        Ans::Single(items) => {
            body.options = rotated(choices(items)?);
            Key::Single { correct: letter_id(0) }
        }
        Ans::Multiple { right, wrong } => {
            body.options = rotated(choices(&[*right, *wrong].concat())?);
            partial = true;
            Key::Multiple { correct: (0..right.len()).map(letter_id).collect() }
        }
        Ans::Number { expr, .. } => Key::Number { expr: (*expr).to_owned(), tol_abs: 0.0, tol_rel: 0.01 },
        Ans::Formula { expr, vars } => Key::Formula { expr: (*expr).to_owned(), vars: vars.iter().map(|v| (*v).to_owned()).collect() },
        Ans::Text(accepted) => Key::ShortText { accepted: accepted.iter().map(|a| (*a).to_owned()).collect() },
        Ans::Matching(pairs) => {
            body.left = pairs.iter().enumerate().map(|(i, p)| Ok(Choice { id: (i + 1).to_string(), blocks: blocks(p.0)? })).collect::<Result<_, &str>>()?;
            body.right = choices(&pairs.iter().map(|p| p.1).collect::<Vec<_>>())?;
            partial = true;
            Key::Matching { pairs: (0..pairs.len()).map(|i| ((i + 1).to_string(), letter_id(i))).collect() }
        }
        Ans::Ordering(items) => {
            body.options = choices(items)?;
            partial = true;
            Key::Ordering { order: (0..items.len()).map(letter_id).collect() }
        }
        Ans::Open { criteria, .. } => Key::Open { criteria: (*criteria).to_owned() },
    };
    let q = Question { body, params, key, points: q.points, partial, allow_photo: false };
    q.validate()?;
    Ok(q)
}

/// Два теста: первый уже закрыт и почти всеми сдан, второй открыт ещё месяц.
fn add_tests(
    tx: &Transaction<'_>,
    rng: &mut Rng,
    dept: i64,
    teacher: i64,
    subject: &'static catalog::Subject,
    groups: &[(i64, Vec<i64>)],
    now: i64,
) -> AppResult<()> {
    let (sid, topics) = subject_and_topics(tx, dept, subject, now)?;
    for (n, (topic, topic_id)) in subject.topics.iter().zip(topics).enumerate() {
        let mut open_answers = BTreeMap::new();
        let mut versions = Vec::new();
        for (i, src) in topic.questions.iter().enumerate() {
            let q = build(src, i + n + 1).map_err(|e| AppError::internal(format!("демо-вопрос «{}»: {e}", src.title)))?;
            let v = add_question(tx, dept, teacher, sid, topic_id, src.title, &q, now)?;
            if let Ans::Open { answers, .. } = &src.ans {
                open_answers.insert(v, *answers);
            }
            versions.push((v, q.points));
        }
        let max: f64 = versions.iter().map(|v| v.1).sum();
        tx.execute(
            "INSERT INTO tests (author_id, department_id, subject_id, title, time_limit_sec, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 2400, ?5, ?5)",
            params![teacher, dept, sid, topic.name, now],
        )?;
        let test = mark(tx, dept, "test")?;
        for (pos, (v, points)) in versions.iter().enumerate() {
            tx.execute("INSERT INTO test_items (test_id, position, question_version_id, points) VALUES (?1, ?2, ?3, ?4)", params![test, pos as i64, v, points])?;
        }
        tx.execute("UPDATE tests SET status = 'published', published_at = ?2, max_score = ?3 WHERE id = ?1", params![test, now, max])?;

        let (opens, closes, share) = if n == 0 { (now - 21 * DAY, now - 7 * DAY, 0.9) } else { (now - 5 * DAY, now + 30 * DAY, 0.4) };
        let last_start = closes.min(now) - 90 * MIN;
        for (group, members) in groups {
            tx.execute(
                "INSERT INTO assignments (test_id, group_id, opens_at, closes_at, created_by, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![test, group, opens, closes, teacher, now],
            )?;
            let assignment = mark(tx, dept, "assignment")?;
            for &student in members {
                if !chance(rng, share) {
                    continue;
                }
                let skill = 0.35 + rng.f64() * 0.6;
                let mut start = daytime(rng, opens, last_start);
                let tries = if chance(rng, 0.25) { 2 } else { 1 };
                for t in 0..tries {
                    if start > last_start {
                        break;
                    }
                    let skill = (skill + 0.2 * t as f64).min(0.97);
                    start = play(tx, rng, assignment, student, skill, start, &open_answers)? + 30 * MIN;
                }
            }
        }
    }
    Ok(())
}

/// Случайное время с 9 до 21 часа по Ташкенту, если оно попадает в срок теста.
fn daytime(rng: &mut Rng, from: i64, to: i64) -> i64 {
    let any = from + (rng.f64() * (to - from) as f64) as i64;
    let day = any - any.rem_euclid(DAY) + 4 * 60 * MIN + (rng.f64() * (12 * 60 * MIN) as f64) as i64;
    if (from..=to).contains(&day) { day } else { any }
}

#[allow(clippy::too_many_arguments)]
fn add_question(tx: &Transaction<'_>, dept: i64, teacher: i64, subject: i64, topic: i64, title: &str, q: &Question, now: i64) -> AppResult<i64> {
    tx.execute(
        "INSERT INTO questions (owner_id, department_id, subject_id, topic_id, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![teacher, dept, subject, topic, title, now],
    )?;
    let id = mark(tx, dept, "question")?;
    let j = |e: serde_json::Error| AppError::internal(format!("json: {e}"));
    let params_json = (!q.params.is_empty()).then(|| serde_json::to_string(&q.params)).transpose().map_err(j)?;
    tx.execute(
        "INSERT INTO question_versions (question_id, version_no, kind, body, params, answer_key, default_points, partial_credit, allow_photo, created_by, created_at)
         VALUES (?1, 1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            id,
            q.key.kind().code(),
            serde_json::to_string(&q.body).map_err(j)?,
            params_json,
            serde_json::to_string(&q.key).map_err(j)?,
            q.points,
            q.partial,
            q.allow_photo,
            teacher,
            now
        ],
    )?;
    Ok(tx.last_insert_rowid())
}

/// Одна сданная попытка. Возвращает время сдачи.
fn play(tx: &Transaction<'_>, rng: &mut Rng, assignment: i64, student: i64, skill: f64, start: i64, open: &BTreeMap<i64, [&'static str; 2]>) -> AppResult<i64> {
    let device = if chance(rng, 0.7) { "desktop" } else { "phone" };
    let id = testing::create_attempt(
        tx,
        NewAttempt { assignment_id: assignment, student_id: student, device, session_hash: &random_bytes::<32>(), now: start, seed: rng.next_u64() },
    )?;
    let versions: Vec<i64> = tx
        .prepare_cached("SELECT question_version_id FROM attempt_questions WHERE attempt_id = ?1 ORDER BY position")?
        .query_map([id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut t = start;
    let (mut focus, mut away) = (0i64, 0i64);
    let restless = chance(rng, 0.15);
    for (pos, v) in versions.iter().enumerate() {
        t += MIN + (rng.f64() * (5 * MIN) as f64) as i64;
        if restless && chance(rng, 0.6) {
            let ms = 2_000 + below(rng, 25_000) as i64;
            tx.prepare_cached("INSERT INTO attempt_events (attempt_id, kind, server_ts, duration_ms, position) VALUES (?1, 'blur', ?2, ?3, ?4)")?
                .execute(params![id, t - 30_000, ms, pos as i64])?;
            focus += 1;
            away += ms;
        }
        let aq = testing::attempt_question(tx, id, pos as i64)?;
        let right = chance(rng, skill);
        let a = match open.get(v) {
            Some(texts) => Answer { value: Some(texts[usize::from(!right)].to_owned()), ..blank() },
            None => reply(&aq, right),
        };
        let score = testing::grade(&aq.q, &aq.vals, &a, aq.max);
        tx.prepare_cached("INSERT INTO attempt_answers (attempt_id, position, answer, answered_at, grading, score) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?
            .execute(params![
                id,
                pos as i64,
                serde_json::to_string(&a).map_err(|e| AppError::internal(format!("json: {e}")))?,
                t,
                if score.is_some() { "auto" } else { "pending_manual" },
                score
            ])?;
    }
    t += 20_000;
    tx.prepare_cached(
        "UPDATE attempts SET current_pos = ?2, last_heartbeat_at = ?3, events_count = ?4, focus_losses = ?4, away_ms = ?5,
           flagged = (SELECT ?4 > t.flag_focus_losses OR ?5 > t.flag_away_sec * 1000 FROM assignments a JOIN tests t ON t.id = a.test_id WHERE a.id = ?6)
         WHERE id = ?1",
    )?
    .execute(params![id, versions.len() as i64, t, focus, away, assignment])?;
    testing::finish_attempt(tx, id, "submitted", t)?;
    Ok(t)
}

fn blank() -> Answer {
    Answer { choice: None, choices: None, value: None, pairs: None, order: None, photo: None }
}

/// Верный или неверный ответ на вопрос с автоматической проверкой.
fn reply(aq: &AQ, right: bool) -> Answer {
    let mut a = blank();
    match &aq.q.key {
        Key::Single { correct } => {
            a.choice = if right { Some(correct.clone()) } else { aq.q.body.options.iter().map(|c| &c.id).find(|id| *id != correct).cloned() };
        }
        Key::Multiple { correct } => {
            let mut v = correct.clone();
            if !right {
                v.truncate(1);
            }
            a.choices = Some(v);
        }
        Key::Number { expr: e, .. } => {
            let x = expr::parse(e).ok().and_then(|x| x.eval(&aq.vals)).unwrap_or(0.0);
            let x = if right { x } else { x * 1.5 + 1.0 };
            a.value = Some(fmt_num((x * 1000.0).round() / 1000.0));
        }
        Key::Formula { expr: e, .. } => a.value = Some(if right { e.clone() } else { format!("2*({e})") }),
        Key::ShortText { accepted } => a.value = Some(if right { accepted[0].clone() } else { "не помню".to_owned() }),
        Key::Matching { pairs } => {
            let mut p = pairs.clone();
            if !right {
                let first = p[0].1.clone();
                p[0].1 = std::mem::replace(&mut p[1].1, first);
            }
            a.pairs = Some(p.into_iter().collect());
        }
        Key::Ordering { order } => {
            let mut o = order.clone();
            if !right {
                o.swap(0, 1);
            }
            a.order = Some(o);
        }
        Key::Open { .. } => a.value = Some(String::new()),
    }
    a
}

pub struct Cleared {
    pub students: usize,
    /// Удалённые попытки: их картинки вопросов лежат на диске отдельно.
    pub attempts: Vec<i64>,
}

/// Удаляет вымышленное на кафедре. Если настоящий человек успел чем-то
/// воспользоваться (студент добавлен в группу, вопрос взят в свой тест),
/// эта запись остаётся и становится обычной.
pub fn clear(tx: &Transaction<'_>, actor: i64, dept: i64) -> AppResult<Cleared> {
    let attempts: Vec<i64> = tx
        .prepare("SELECT id FROM attempts WHERE student_id IN (SELECT id FROM demo_records WHERE kind = 'user' AND department_id = ?1)")?
        .query_map([dept], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let run = |sql: &str| -> AppResult<usize> {
        let sql = sql.replace("$STUDENTS", "(SELECT id FROM demo_records WHERE kind = 'user' AND department_id = ?1)");
        Ok(tx.execute(&sql, [dept])?)
    };
    run("DELETE FROM assignment_results WHERE student_id IN $STUDENTS")?;
    run("DELETE FROM attempts WHERE student_id IN $STUDENTS")?;
    run("DELETE FROM group_students WHERE student_id IN $STUDENTS")?;
    run("DELETE FROM assignments
         WHERE NOT EXISTS (SELECT 1 FROM attempts x WHERE x.assignment_id = assignments.id)
           AND (id IN (SELECT id FROM demo_records WHERE kind = 'assignment' AND department_id = ?1)
             OR (group_id IN (SELECT id FROM demo_records WHERE kind = 'group' AND department_id = ?1)
                 AND NOT EXISTS (SELECT 1 FROM group_students s WHERE s.group_id = assignments.group_id)))")?;
    run("DELETE FROM groups WHERE id IN (SELECT id FROM demo_records WHERE kind = 'group' AND department_id = ?1)
           AND NOT EXISTS (SELECT 1 FROM group_students s WHERE s.group_id = groups.id)
           AND NOT EXISTS (SELECT 1 FROM assignments a WHERE a.group_id = groups.id)")?;
    run("DELETE FROM tests WHERE id IN (SELECT id FROM demo_records WHERE kind = 'test' AND department_id = ?1)
           AND NOT EXISTS (SELECT 1 FROM assignments a WHERE a.test_id = tests.id)")?;
    // Вопрос нужен, пока он стоит в чьём-то тесте, попытке или в теме, из которой тест берёт случайные.
    run("DELETE FROM question_versions WHERE question_id IN (
           SELECT q.id FROM questions q JOIN demo_records d ON d.kind = 'question' AND d.id = q.id AND d.department_id = ?1
           WHERE NOT EXISTS (SELECT 1 FROM question_versions v JOIN test_items i ON i.question_version_id = v.id WHERE v.question_id = q.id)
             AND NOT EXISTS (SELECT 1 FROM question_versions v JOIN attempt_questions x ON x.question_version_id = v.id WHERE v.question_id = q.id)
             AND NOT EXISTS (SELECT 1 FROM test_items i WHERE i.pool_topic_id = q.topic_id))")?;
    run("DELETE FROM questions WHERE id IN (SELECT id FROM demo_records WHERE kind = 'question' AND department_id = ?1)
           AND NOT EXISTS (SELECT 1 FROM question_versions v WHERE v.question_id = questions.id)")?;
    run("DELETE FROM topics WHERE id IN (SELECT id FROM demo_records WHERE kind = 'topic' AND department_id = ?1)
           AND NOT EXISTS (SELECT 1 FROM questions q WHERE q.topic_id = topics.id)
           AND NOT EXISTS (SELECT 1 FROM test_items i WHERE i.pool_topic_id = topics.id)")?;
    run("DELETE FROM subjects WHERE id IN (SELECT id FROM demo_records WHERE kind = 'subject' AND department_id = ?1)
           AND NOT EXISTS (SELECT 1 FROM topics t WHERE t.subject_id = subjects.id)
           AND NOT EXISTS (SELECT 1 FROM questions q WHERE q.subject_id = subjects.id)
           AND NOT EXISTS (SELECT 1 FROM tests t WHERE t.subject_id = subjects.id)")?;
    // Фото к ответу: файл может быть общим с вопросом преподавателя, поэтому он остаётся за преподавателем.
    run("UPDATE media SET uploaded_by = (SELECT created_by FROM users u WHERE u.id = media.uploaded_by) WHERE uploaded_by IN $STUDENTS")?;
    run("DELETE FROM audit_log WHERE actor_id IN $STUDENTS OR target_user_id IN $STUDENTS")?;
    let students = run("DELETE FROM users WHERE id IN $STUDENTS")?;
    run("DELETE FROM demo_records WHERE department_id = ?1")?;
    audit(tx, Some(actor), "demo_clear", None, Some(dept), Some(serde_json::json!({ "code": dept_code(tx, dept)?, "students": students })))?;
    Ok(Cleared { students, attempts })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::question::sample_params;

    /// Каждый вопрос каталога проходит проверку банка, верный ответ даёт полный балл, неверный меньше.
    #[test]
    fn catalog_is_valid_and_gradable() {
        for s in &SUBJECTS {
            let mut kinds = HashSet::new();
            for src in s.topics.iter().flat_map(|t| &t.questions) {
                let q = build(src, 1).unwrap_or_else(|e| panic!("{}: {e}", src.title));
                kinds.insert(q.key.kind().code());
                for seed in 0..50 {
                    let aq = AQ { vals: sample_params(&q.params, seed), order: vec![], max: q.points, q: q.clone() };
                    let score = |right| testing::grade(&aq.q, &aq.vals, &reply(&aq, right), aq.max);
                    if matches!(q.key, Key::Open { .. }) {
                        assert_eq!(score(true), None);
                    } else {
                        assert_eq!(score(true), Some(q.points), "{}", src.title);
                        assert!(score(false).unwrap() < q.points, "{}", src.title);
                    }
                }
            }
            assert_eq!(kinds.len(), 8, "{}: не все виды вопросов", s.name);
        }
    }
}
