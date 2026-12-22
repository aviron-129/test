//! Демо-база гостевого режима: отдельный файл, который при каждом запуске
//! сервера создаётся заново. Рабочая база здесь не участвует.

mod content;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use rusqlite::{Transaction, params};

use crate::auth::Role;
use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::question::{Block, Body, Choice, Key, Kind, Param, Question, Rng, markup};
use crate::testing::{self, AQ, Answer, NewAttempt};
use crate::{AppState, Config, Tex, now_ms};
use content::{A, DEPTS, MEN, Q, WOMEN};

/// Вместо хэша пароля: ни один пароль к нему не подходит.
pub const NO_PASSWORD: &str = "$argon2id$demo";

const MIN: i64 = 60_000;
const DAY: i64 = 24 * 60 * MIN;

/// Создаёт базу в пустой папке `dir` и состояние для гостевой части сайта.
/// Из `base` берутся настройки cookie, эмблема и адрес клиента.
pub async fn open(dir: &Path, base: &Config, tex: Tex) -> AppResult<Arc<AppState>> {
    let db = Db::open(&dir.join("demo.db"), 2)?;
    let media = dir.join("media");
    let m2 = media.clone();
    db.write(move |tx| fill(tx, &m2, now_ms())).await?;
    let cfg = Config { media_dir: Some(media), guest_login: true, demo: true, ..base.clone() };
    Ok(AppState::with_tex(db, cfg, tex))
}

/// Люди: имена не повторяются, у всех ролей общий счётчик.
struct People {
    n: usize,
}

impl People {
    fn add(&mut self, tx: &Transaction<'_>, role: Role, dept: Option<i64>, by: Option<i64>, now: i64) -> AppResult<i64> {
        let i = self.n;
        self.n += 1;
        let (last, first, middle) = if i % 2 == 0 { &MEN } else { &WOMEN };
        // Длины списков взаимно просты, поэтому сочетания не повторяются.
        let k = i / 2;
        let (l, f, m) = (last[k * 5 % last.len()], first[k % first.len()], middle[k * 3 % middle.len()]);
        let login = format!("demo.{}{}", role.as_str(), i + 1);
        tx.execute(
            "INSERT INTO users (login, password_hash, role, department_id, last_name, first_name, middle_name,
                                must_change_password, created_by, created_at, password_changed_at, last_login_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9, ?9, ?10)",
            params![login, NO_PASSWORD, role.as_str(), dept, l, f, m, by, now - 60 * DAY, now - (i as i64 * 7 % 50 + 1) * 3 * 60 * MIN],
        )?;
        let id = tx.last_insert_rowid();
        audit(tx, by, "user_create", Some(id), dept, Some(serde_json::json!({ "role": role.as_str() })), now - 60 * DAY)?;
        Ok(id)
    }
}

fn audit(tx: &Transaction<'_>, actor: Option<i64>, action: &str, target: Option<i64>, dept: Option<i64>, detail: Option<serde_json::Value>, at: i64) -> AppResult<()> {
    tx.execute(
        "INSERT INTO audit_log (actor_id, action, target_user_id, department_id, detail, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![actor, action, target, dept, detail.map(|d| d.to_string()), at],
    )?;
    Ok(())
}

fn fill(tx: &Transaction<'_>, media: &Path, now: i64) -> AppResult<()> {
    let mut people = People { n: 0 };
    let mut rng = Rng::new(2026);
    let admin = people.add(tx, Role::Admin, None, None, now)?;
    for (di, d) in DEPTS.iter().enumerate() {
        tx.execute(
            "INSERT INTO departments (code, name_ru, name_uz, name_en, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![d.code, d.name[0], d.name[1], d.name[2], now - 60 * DAY],
        )?;
        let dept = tx.last_insert_rowid();
        audit(tx, Some(admin), "department_create", None, Some(dept), None, now - 60 * DAY)?;
        let head = people.add(tx, Role::Head, Some(dept), Some(admin), now)?;
        if di == 0 {
            people.add(tx, Role::Head, Some(dept), Some(admin), now)?;
        }
        let teachers: Vec<i64> = (0..3).map(|_| people.add(tx, Role::Teacher, Some(dept), Some(head), now)).collect::<AppResult<_>>()?;

        // В первой группе преподают двое: ей назначены все тесты кафедры.
        let mut groups = Vec::new();
        for (gi, (owner, size)) in [(teachers[0], 9), (teachers[1], 7), (teachers[2], 6)].into_iter().enumerate() {
            tx.execute(
                "INSERT INTO groups (name, owner_id, department_id, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![format!("{}-26-{}", d.group, gi + 1), owner, dept, now - 50 * DAY],
            )?;
            let g = tx.last_insert_rowid();
            let staff = if gi == 0 { vec![owner, teachers[1]] } else { vec![owner] };
            for t in staff {
                tx.execute("INSERT INTO group_teachers (group_id, teacher_id, added_at) VALUES (?1, ?2, ?3)", params![g, t, now - 50 * DAY])?;
            }
            let mut students = Vec::new();
            for _ in 0..size {
                let s = people.add(tx, Role::Student, Some(dept), Some(owner), now)?;
                tx.execute("INSERT INTO group_students (group_id, student_id, added_at) VALUES (?1, ?2, ?3)", params![g, s, now - 50 * DAY])?;
                students.push(s);
            }
            groups.push((g, students));
        }

        let image = save_image(tx, media, d.image, teachers[0], now)?;
        let mut subjects = Vec::new();
        let mut topics = Vec::new();
        for (names, themes) in &d.subjects {
            tx.execute(
                "INSERT INTO subjects (department_id, name_ru, name_uz, name_en, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![dept, names[0], names[1], names[2], now - 55 * DAY],
            )?;
            let s = tx.last_insert_rowid();
            subjects.push(s);
            for (i, t) in themes.iter().enumerate() {
                tx.execute("INSERT INTO topics (subject_id, name, position) VALUES (?1, ?2, ?3)", params![s, t, i as i64])?;
                topics.push((s, tx.last_insert_rowid()));
            }
        }
        let mut versions = Vec::new();
        // Примеры развёрнутых ответов для попыток демо-студентов.
        let mut samples: BTreeMap<String, &str> = BTreeMap::new();
        for (i, q) in d.questions.iter().enumerate() {
            let question = build(q, image).map_err(|e| AppError::internal(format!("демо-вопрос «{}»: {e}", q.title)))?;
            if let A::Open(criteria, sample) = &q.a {
                samples.insert((*criteria).to_owned(), sample);
            }
            // Часть вопросов личные, часть отправлена в общий банк кафедры.
            let (owner, scope) = if i % 3 == 2 { (teachers[1], "department") } else { (teachers[0], if i == 7 { "personal" } else { "department" }) };
            let (subject, topic) = topics[q.topic];
            versions.push(insert_question(tx, &question, q.title, owner, dept, subject, topic, scope, now - (40 - i as i64) * DAY)?);
        }

        // Тест со всеми видами вопросов: в нём вопросы обоих предметов кафедры.
        let all: Vec<Item> = versions.iter().zip(d.questions).map(|(v, q)| Item::Question(*v, q.points)).collect();
        let full = insert_test(tx, "Все виды вопросов", teachers[0], dept, subjects[0], Some(40), "best", &all, true, now - 20 * DAY)?;
        let first_topic = d.questions.iter().filter(|q| q.topic == 0).count() as i64;
        let short = insert_test(
            tx,
            "Короткий опрос: случайные вопросы",
            teachers[1],
            dept,
            subjects[0],
            Some(10),
            "last",
            &[Item::Pool(topics[0].1, first_topic.min(3), 1.0), Item::Question(versions[4], 1.0)],
            true,
            now - 15 * DAY,
        )?;
        // Личный вопрос первого преподавателя второму недоступен.
        let exam_items: Vec<Item> = [4, 5, 6, 8, 9].iter().map(|&i| Item::Question(versions[i], d.questions[i].points)).collect();
        let exam = insert_test(tx, "Зачёт", teachers[1], dept, subjects[1], Some(60), "best", &exam_items, true, now - 3 * DAY)?;
        insert_test(tx, "Черновик контрольной", teachers[0], dept, subjects[0], None, "best", &all[..3], false, now - DAY)?;

        let a_full = assign(tx, full, groups[0].0, teachers[0], None, None, now - 19 * DAY)?;
        let a_short = assign(tx, short, groups[0].0, teachers[1], None, None, now - 14 * DAY)?;
        let a_past = assign(tx, short, groups[1].0, teachers[1], Some(now - 14 * DAY), Some(now - 7 * DAY), now - 14 * DAY)?;
        assign(tx, exam, groups[0].0, teachers[1], Some(now + 30 * DAY), Some(now + 31 * DAY), now - 2 * DAY)?;

        // Готовые результаты: от отличника до прерванной попытки.
        let s1 = &groups[0].1;
        let day = |n: i64| now - n * DAY - (di as i64 * 37 + 90) * MIN;
        for (student, assignment, at, skill, how) in [
            (s1[0], a_full, day(18), 1.0, How::Honest),
            (s1[1], a_full, day(18) + 25 * MIN, 0.45, How::Honest),
            (s1[1], a_full, day(16), 0.8, How::Honest),
            (s1[2], a_full, day(17), 0.6, How::Suspicious),
            (s1[3], a_full, day(12), 0.7, How::TimeOut),
            (s1[4], a_full, day(9), 0.25, How::Honest),
            (s1[0], a_short, day(13), 0.9, How::Honest),
            (s1[2], a_short, day(13) + 40 * MIN, 0.5, How::Honest),
            (s1[5], a_short, day(11), 0.75, How::Honest),
            (groups[1].1[0], a_past, day(10), 0.85, How::Honest),
            (groups[1].1[1], a_past, day(9), 0.4, How::Suspicious),
            (groups[1].1[2], a_past, day(8), 0.65, How::Honest),
        ] {
            attempt(tx, assignment, student, at, skill, how, &samples, &mut rng)?;
        }
    }
    Ok(())
}

fn save_image(tx: &Transaction<'_>, media: &Path, data: &[u8], by: i64, now: i64) -> AppResult<i64> {
    let hash = crate::security::sha256(data);
    let size = imagesize::blob_size(data).map_err(|e| AppError::internal(format!("демо-картинка: {e}")))?;
    let path = crate::web::bank::media_path(media, &hash);
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| std::fs::write(&path, data))
        .map_err(|e| AppError::internal(format!("демо-картинка {}: {e}", path.display())))?;
    tx.execute(
        "INSERT INTO media (sha256, mime, size_bytes, width, height, uploaded_by, created_at) VALUES (?1, 'image/png', ?2, ?3, ?4, ?5, ?6)",
        params![&hash[..], data.len() as i64, size.width as i64, size.height as i64, by, now],
    )?;
    Ok(tx.last_insert_rowid())
}

/// Вопрос из описания: та же разметка и те же проверки, что в редакторе банка.
fn build(q: &Q, image: i64) -> Result<Question, &'static str> {
    let names: Vec<String> = q.params.iter().map(|p| p.0.to_owned()).collect();
    let blocks = |s: &str| -> Result<Vec<Block>, &'static str> { markup::parse(&s.replace("[img:demo]", &format!("[img:{image}]")), &names) };
    let id = |i: usize| ((b'a' + i as u8) as char).to_string();
    let list = |v: &[&str]| -> Result<Vec<Choice>, &'static str> {
        v.iter().enumerate().map(|(i, s)| Ok(Choice { id: id(i), blocks: blocks(s)? })).collect()
    };
    let mut body = Body { stem: blocks(q.stem)?, ..Default::default() };
    let key = match &q.a {
        A::Single(o, right) => {
            body.options = list(o)?;
            Key::Single { correct: id(*right) }
        }
        A::Multiple(o, right) => {
            body.options = list(o)?;
            Key::Multiple { correct: right.iter().map(|i| id(*i)).collect() }
        }
        A::Order(o) => {
            body.options = list(o)?;
            Key::Ordering { order: (0..o.len()).map(id).collect() }
        }
        A::Match(pairs, extra) => {
            body.left = list(&pairs.iter().map(|p| p.0).collect::<Vec<_>>())?;
            body.right = list(&pairs.iter().map(|p| p.1).chain(extra.iter().copied()).collect::<Vec<_>>())?;
            Key::Matching { pairs: (0..pairs.len()).map(|i| (id(i), id(i))).collect() }
        }
        A::Number(expr, tol_rel) => Key::Number { expr: (*expr).to_owned(), tol_abs: 0.0, tol_rel: *tol_rel },
        A::Formula(expr, vars) => Key::Formula { expr: (*expr).to_owned(), vars: vars.iter().map(|v| (*v).to_owned()).collect() },
        A::Text(accepted) => Key::ShortText { accepted: accepted.iter().map(|v| (*v).to_owned()).collect() },
        A::Open(criteria, _) => Key::Open { criteria: (*criteria).to_owned() },
    };
    let question = Question {
        body,
        params: q.params.iter().map(|&(n, min, max, step)| (n.to_owned(), Param { min, max, step })).collect(),
        partial: matches!(key.kind(), Kind::Multiple | Kind::Matching | Kind::Ordering),
        key,
        points: q.points,
        allow_photo: false,
    };
    question.validate()?;
    Ok(question)
}

#[allow(clippy::too_many_arguments)]
fn insert_question(tx: &Transaction<'_>, q: &Question, title: &str, owner: i64, dept: i64, subject: i64, topic: i64, scope: &str, at: i64) -> AppResult<i64> {
    tx.execute(
        "INSERT INTO questions (owner_id, department_id, subject_id, topic_id, scope, title, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![owner, dept, subject, topic, scope, title, at],
    )?;
    let id = tx.last_insert_rowid();
    crate::web::bank::save_version(tx, id, q, owner)?;
    Ok(tx.query_row("SELECT id FROM question_versions WHERE question_id = ?1", [id], |r| r.get(0))?)
}

enum Item {
    Question(i64, f64),
    /// Тема, сколько вопросов, баллы за каждый.
    Pool(i64, i64, f64),
}

#[allow(clippy::too_many_arguments)]
fn insert_test(
    tx: &Transaction<'_>,
    title: &str,
    author: i64,
    dept: i64,
    subject: i64,
    limit_min: Option<i64>,
    rule: &str,
    items: &[Item],
    publish: bool,
    at: i64,
) -> AppResult<i64> {
    tx.execute(
        "INSERT INTO tests (author_id, department_id, subject_id, title, time_limit_sec, scoring_rule, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![author, dept, subject, title, limit_min.map(|m| m * 60), rule, at],
    )?;
    let id = tx.last_insert_rowid();
    for (pos, it) in items.iter().enumerate() {
        let (version, topic, count, points) = match *it {
            Item::Question(v, p) => (Some(v), None, None, p),
            Item::Pool(t, n, p) => (None, Some(t), Some(n), p),
        };
        tx.execute(
            "INSERT INTO test_items (test_id, position, question_version_id, pool_topic_id, pool_count, points) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, pos as i64, version, topic, count, points],
        )?;
    }
    if publish {
        let max = testing::check_publish(tx, &testing::load_test(tx, id)?)?.map_err(|e| AppError::internal(format!("демо-тест «{title}»: {e}")))?;
        tx.execute("UPDATE tests SET status = 'published', published_at = ?2, max_score = ?3 WHERE id = ?1", params![id, at, max])?;
    }
    Ok(id)
}

fn assign(tx: &Transaction<'_>, test: i64, group: i64, by: i64, opens: Option<i64>, closes: Option<i64>, at: i64) -> AppResult<i64> {
    tx.execute(
        "INSERT INTO assignments (test_id, group_id, opens_at, closes_at, created_by, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![test, group, opens, closes, by, at],
    )?;
    Ok(tx.last_insert_rowid())
}

#[derive(Clone, Copy, PartialEq)]
enum How {
    Honest,
    /// Уходил из окна и копировал: попытка помечена.
    Suspicious,
    /// Не успел ответить на последние вопросы.
    TimeOut,
}

/// Готовая попытка демо-студента. `skill` — доля верных ответов.
#[allow(clippy::too_many_arguments)]
fn attempt(tx: &Transaction<'_>, assignment: i64, student: i64, at: i64, skill: f64, how: How, samples: &BTreeMap<String, &str>, rng: &mut Rng) -> AppResult<()> {
    let id = testing::create_attempt(
        tx,
        NewAttempt { assignment_id: assignment, student_id: student, device: if how == How::TimeOut { "phone" } else { "desktop" }, session_hash: &[0; 32], now: at, seed: rng.next_u64() },
    )?;
    let (total, deadline): (i64, i64) = tx.query_row(
        "SELECT (SELECT count(*) FROM attempt_questions WHERE attempt_id = a.id), deadline_at FROM attempts a WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let answered = if how == How::TimeOut { total - 2 } else { total };
    // Ответы равномерно занимают две трети отведённого времени.
    let step = (deadline - at) * 2 / 3 / total;
    let mut t = at;
    for pos in 0..answered {
        t += step;
        let aq = testing::attempt_question(tx, id, pos)?;
        let ans = sample_answer(&aq, rng.f64() < skill, samples);
        let score = testing::grade(&aq.q, &aq.vals, &ans, aq.max);
        let json = serde_json::to_string(&ans).map_err(|e| AppError::internal(format!("json: {e}")))?;
        tx.execute(
            "INSERT INTO attempt_answers (attempt_id, position, answer, answered_at, grading, score) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, pos, json, t, if score.is_some() { "auto" } else { "pending_manual" }, score],
        )?;
        if how == How::Suspicious && pos < 4 {
            for (kind, ms) in [("blur", Some(12_000)), ("copy", None)] {
                tx.execute(
                    "INSERT INTO attempt_events (attempt_id, kind, server_ts, duration_ms, position) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![id, kind, t - 5_000, ms, pos],
                )?;
            }
            tx.execute(
                "UPDATE attempts SET events_count = events_count + 2, focus_losses = focus_losses + 1, away_ms = away_ms + 12000,
                   blocked_actions = blocked_actions + 1, flagged = (focus_losses + 1 > 3 OR away_ms + 12000 > 30000) WHERE id = ?1",
                [id],
            )?;
        }
    }
    tx.execute("UPDATE attempts SET current_pos = ?2, last_heartbeat_at = ?3 WHERE id = ?1", params![id, answered, t])?;
    match how {
        How::TimeOut => testing::finish_attempt(tx, id, "expired", deadline),
        _ => testing::finish_attempt(tx, id, "submitted", t + 20_000),
    }
}

/// Верный или правдоподобно неверный ответ на вопрос попытки.
fn sample_answer(aq: &AQ, right: bool, samples: &BTreeMap<String, &str>) -> Answer {
    let mut a = Answer { choice: None, choices: None, value: None, pairs: None, order: None, photo: None };
    match &aq.q.key {
        Key::Single { correct } => {
            a.choice = if right { Some(correct.clone()) } else { aq.order.iter().find(|o| *o != correct).cloned() };
        }
        Key::Multiple { correct } => a.choices = Some(if right { correct.clone() } else { correct.iter().take(1).cloned().collect() }),
        Key::Number { expr, .. } => {
            let v = crate::question::expr::parse(expr).ok().and_then(|e| e.eval(&aq.vals)).unwrap_or_default();
            a.value = Some(crate::question::fmt_num(if right { v } else { v * 2.0 + 1.0 }));
        }
        Key::Formula { expr, .. } => a.value = Some(if right { expr.clone() } else { format!("({expr})/2") }),
        Key::ShortText { accepted } => a.value = Some(if right { accepted[0].clone() } else { "не помню".into() }),
        Key::Matching { pairs } => {
            let shift = usize::from(!right);
            a.pairs = Some(pairs.iter().enumerate().map(|(i, (l, _))| (l.clone(), pairs[(i + shift) % pairs.len()].1.clone())).collect());
        }
        Key::Ordering { order } => {
            let mut o = order.clone();
            if !right {
                o.swap(0, 1);
            }
            a.order = Some(o);
        }
        Key::Open { criteria } => a.value = Some(if right { samples.get(criteria).copied().unwrap_or_default().to_owned() } else { "Не успел разобрать эту тему.".into() }),
    }
    a
}
