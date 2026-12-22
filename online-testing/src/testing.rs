//! Попытки: сборка вопросов, проверка ответов, сдача, итог по назначению
//! (01-tz.md, 5.3–5.4; 02-db-schema.md, «Попытки», «Итоги»).

use std::collections::{BTreeMap, HashSet};

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::question::{Key, Question, Rng, expr, sample_params};

/// Ответ студента в терминах вопроса (id вариантов), как он хранится в базе.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choices: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pairs: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<i64>,
}

pub const MAX_TEXT: usize = 5000;

/// Число из ответа студента: запятая или точка, пробелы между разрядами.
pub fn parse_number(s: &str) -> Option<f64> {
    let t: String = s.chars().filter(|c| !c.is_whitespace() && *c != '\u{a0}').collect::<String>().replace(',', ".").replace('−', "-");
    if t.is_empty() || t.len() > 40 {
        return None;
    }
    t.parse::<f64>().ok().filter(|x| x.is_finite())
}

fn norm_text(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase().replace('ё', "е")
}

/// Балл за ответ. None — проверяет преподаватель.
pub fn grade(q: &Question, vals: &BTreeMap<String, f64>, a: &Answer, max: f64) -> Option<f64> {
    let full = |ok: bool| if ok { max } else { 0.0 };
    Some(match &q.key {
        Key::Single { correct } => full(a.choice.as_ref() == Some(correct)),
        Key::Multiple { correct } => {
            let got: HashSet<&String> = a.choices.iter().flatten().collect();
            let want: HashSet<&String> = correct.iter().collect();
            if got == want {
                max
            } else if q.partial && !want.is_empty() {
                let right = got.intersection(&want).count() as f64;
                let wrong = got.difference(&want).count() as f64;
                (max * (right - wrong) / want.len() as f64).max(0.0)
            } else {
                0.0
            }
        }
        Key::Number { expr: e, tol_abs, tol_rel } => {
            let want = expr::parse(e).ok().and_then(|x| x.eval(vals));
            let got = a.value.as_deref().and_then(parse_number);
            match (got, want) {
                (Some(g), Some(w)) => full(expr::close(g, w, *tol_abs, *tol_rel)),
                _ => 0.0,
            }
        }
        Key::Formula { expr: e, vars } => full(formula_equal(e, a.value.as_deref().unwrap_or(""), vars, vals)),
        Key::ShortText { accepted } => {
            let got = norm_text(a.value.as_deref().unwrap_or(""));
            full(!got.is_empty() && accepted.iter().any(|x| norm_text(x) == got))
        }
        Key::Matching { pairs } => {
            let got = a.pairs.clone().unwrap_or_default();
            let right = pairs.iter().filter(|(l, r)| got.get(l) == Some(r)).count();
            if right == pairs.len() {
                max
            } else if q.partial && !pairs.is_empty() {
                max * right as f64 / pairs.len() as f64
            } else {
                0.0
            }
        }
        Key::Ordering { order } => {
            let got = a.order.clone().unwrap_or_default();
            if &got == order {
                max
            } else if q.partial && !order.is_empty() {
                let right = order.iter().zip(got.iter()).filter(|(x, y)| x == y).count();
                max * right as f64 / order.len() as f64
            } else {
                0.0
            }
        }
        Key::Open { .. } => return None,
    })
}

/// Формулы равны, если совпадают значения в нескольких точках.
pub fn formula_equal(key: &str, got: &str, vars: &[String], params: &BTreeMap<String, f64>) -> bool {
    let (Ok(k), Ok(g)) = (expr::parse(key), expr::parse(got.trim())) else { return false };
    let mut used = Vec::new();
    g.vars(&mut used);
    if used.iter().any(|v| !vars.contains(v) && !params.contains_key(v)) {
        return false;
    }
    let mut rng = Rng::new(0x5EED);
    let mut checked = 0;
    for _ in 0..40 {
        let mut env = params.clone();
        for v in vars {
            env.insert(v.clone(), 0.3 + rng.f64() * 2.4);
        }
        let Some(want) = k.eval(&env).filter(|x| x.is_finite()) else { continue };
        match g.eval(&env) {
            Some(x) if expr::close(x, want, 0.0, 1e-6) => checked += 1,
            _ => return false,
        }
        if checked >= 7 {
            return true;
        }
    }
    checked > 0
}

/// Устройство по User-Agent: для журнала и запрета сдачи с телефона.
pub fn device_of(ua: &str) -> &'static str {
    let ua_l = ua.to_ascii_lowercase();
    if ua_l.contains("ipad") || ua_l.contains("tablet") || (ua_l.contains("android") && !ua_l.contains("mobile")) {
        "tablet"
    } else if ua_l.contains("mobi") || ua_l.contains("iphone") || ua_l.contains("android") {
        "phone"
    } else {
        "desktop"
    }
}

pub struct TestRow {
    pub id: i64,
    pub author_id: i64,
    pub department_id: i64,
    pub subject_id: i64,
    pub title: String,
    pub status: String,
    pub time_limit_sec: Option<i64>,
    pub scoring_rule: String,
    pub allow_mobile: bool,
    pub flag_focus_losses: i64,
    pub flag_away_sec: i64,
    pub max_score: f64,
}

pub fn load_test(c: &Connection, id: i64) -> AppResult<TestRow> {
    c.query_row(
        "SELECT id, author_id, department_id, subject_id, title, status, time_limit_sec, scoring_rule,
                allow_mobile, flag_focus_losses, flag_away_sec, max_score FROM tests WHERE id = ?1",
        [id],
        |r| {
            Ok(TestRow {
                id: r.get(0)?,
                author_id: r.get(1)?,
                department_id: r.get(2)?,
                subject_id: r.get(3)?,
                title: r.get(4)?,
                status: r.get(5)?,
                time_limit_sec: r.get(6)?,
                scoring_rule: r.get(7)?,
                allow_mobile: r.get(8)?,
                flag_focus_losses: r.get(9)?,
                flag_away_sec: r.get(10)?,
                max_score: r.get(11)?,
            })
        },
    )
    .optional()?
    .ok_or(AppError::NotFound)
}

pub struct Item {
    pub id: i64,
    pub position: i64,
    pub version_id: Option<i64>,
    pub pool_topic: Option<i64>,
    pub pool_count: Option<i64>,
    pub points: f64,
    pub shuffle: bool,
}

pub fn load_items(c: &Connection, test_id: i64) -> AppResult<Vec<Item>> {
    let mut st = c.prepare_cached(
        "SELECT id, position, question_version_id, pool_topic_id, pool_count, points, shuffle_options
         FROM test_items WHERE test_id = ?1 ORDER BY position",
    )?;
    let v = st
        .query_map([test_id], |r| {
            Ok(Item {
                id: r.get(0)?,
                position: r.get(1)?,
                version_id: r.get(2)?,
                pool_topic: r.get(3)?,
                pool_count: r.get(4)?,
                points: r.get(5)?,
                shuffle: r.get(6)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

/// Вопросы, из которых тянется «N случайных из темы»: свои и кафедральные
/// активные вопросы темы, текущие версии (01-tz.md, 5.3 [Д]).
pub fn pool_versions(c: &Connection, author: i64, dept: i64, topic: i64, exclude: &[i64]) -> AppResult<Vec<i64>> {
    let mut st = c.prepare_cached(
        "SELECT (SELECT id FROM question_versions WHERE question_id = q.id ORDER BY version_no DESC LIMIT 1), q.id
         FROM questions q
         WHERE q.topic_id = ?1 AND q.status = 'active' AND q.department_id = ?3
           AND (q.owner_id = ?2 OR q.scope = 'department')
         ORDER BY q.id",
    )?;
    let rows: Vec<(i64, i64)> = st.query_map(params![topic, author, dept], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    // Вопрос, который уже стоит в тесте отдельно, из темы не берётся.
    let fixed_q: HashSet<i64> = exclude
        .iter()
        .filter_map(|v| c.query_row("SELECT question_id FROM question_versions WHERE id = ?1", [v], |r| r.get(0)).ok())
        .collect();
    Ok(rows.into_iter().filter(|(_, q)| !fixed_q.contains(q)).map(|(v, _)| v).collect())
}

pub fn load_version(c: &Connection, version_id: i64) -> AppResult<Question> {
    let (body, params, key, points, partial, photo): (String, Option<String>, String, f64, bool, bool) = c.query_row(
        "SELECT body, params, answer_key, default_points, partial_credit, allow_photo FROM question_versions WHERE id = ?1",
        [version_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
    )?;
    let j = |e: serde_json::Error| AppError::internal(format!("json версии {version_id}: {e}"));
    Ok(Question {
        body: serde_json::from_str(&body).map_err(j)?,
        params: params.map(|p| serde_json::from_str(&p)).transpose().map_err(j)?.unwrap_or_default(),
        key: serde_json::from_str(&key).map_err(j)?,
        points,
        partial,
        allow_photo: photo,
    })
}

/// Перестановка вариантов для попытки: какие id в каком порядке показаны.
fn option_order(q: &Question, shuffle: bool, rng: &mut Rng) -> Option<Vec<String>> {
    let mut ids: Vec<String> = match &q.key {
        Key::Single { .. } | Key::Multiple { .. } | Key::Ordering { .. } => q.body.options.iter().map(|c| c.id.clone()).collect(),
        Key::Matching { .. } => q.body.right.iter().map(|c| c.id.clone()).collect(),
        _ => return None,
    };
    // Порядок перемешивается всегда, иначе ответ виден сразу.
    if shuffle || matches!(q.key, Key::Ordering { .. }) {
        rng.shuffle(&mut ids);
        if matches!(q.key, Key::Ordering { .. }) && ids.len() > 1 {
            let right: Vec<String> = q.body.options.iter().map(|c| c.id.clone()).collect();
            if ids == right {
                ids.rotate_left(1);
            }
        }
    }
    Some(ids)
}

/// Публикация: проверка элементов и подсчёт максимума. Ошибка — ключ текста.
pub fn check_publish(c: &Connection, t: &TestRow) -> AppResult<Result<f64, &'static str>> {
    let items = load_items(c, t.id)?;
    if items.is_empty() {
        return Ok(Err("test-err-empty"));
    }
    let fixed: Vec<i64> = items.iter().filter_map(|i| i.version_id).collect();
    let mut max = 0.0;
    let mut used_topics: BTreeMap<i64, i64> = BTreeMap::new();
    for it in &items {
        match (it.version_id, it.pool_topic, it.pool_count) {
            (Some(_), _, _) => max += it.points,
            (None, Some(topic), Some(n)) => {
                *used_topics.entry(topic).or_default() += n;
                max += it.points * n as f64;
            }
            _ => return Err(AppError::internal("test_items без вопроса и темы")),
        }
    }
    for (topic, need) in used_topics {
        if (pool_versions(c, t.author_id, t.department_id, topic, &fixed)?.len() as i64) < need {
            return Ok(Err("test-err-pool"));
        }
    }
    Ok(Ok(max))
}

pub struct NewAttempt<'a> {
    pub assignment_id: i64,
    pub student_id: i64,
    pub device: &'a str,
    pub session_hash: &'a [u8; 32],
    pub now: i64,
    pub seed: u64,
}

/// Новая попытка: вопросы, порядок, числа, срок. Возвращает id.
pub fn create_attempt(tx: &Transaction<'_>, a: NewAttempt<'_>) -> AppResult<i64> {
    let (test_id, closes_at): (i64, Option<i64>) =
        tx.query_row("SELECT test_id, closes_at FROM assignments WHERE id = ?1", [a.assignment_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let t = load_test(tx, test_id)?;
    let items = load_items(tx, test_id)?;
    let mut rng = Rng::new(a.seed);
    let fixed: Vec<i64> = items.iter().filter_map(|i| i.version_id).collect();
    // (версия, балл, перемешивать варианты)
    let mut chosen: Vec<(i64, f64, bool)> = Vec::new();
    let mut taken: HashSet<i64> = HashSet::new();
    for it in &items {
        if let Some(v) = it.version_id {
            chosen.push((v, it.points, it.shuffle));
        } else if let (Some(topic), Some(n)) = (it.pool_topic, it.pool_count) {
            let mut pool: Vec<i64> = pool_versions(tx, t.author_id, t.department_id, topic, &fixed)?
                .into_iter()
                .filter(|v| !taken.contains(v))
                .collect();
            rng.shuffle(&mut pool);
            if (pool.len() as i64) < n {
                return Err(AppError::internal(format!("в теме {topic} не хватает вопросов")));
            }
            for v in pool.into_iter().take(n as usize) {
                taken.insert(v);
                chosen.push((v, it.points, it.shuffle));
            }
        }
    }
    rng.shuffle(&mut chosen);
    let max: f64 = chosen.iter().map(|c| c.1).sum();
    let deadline = match (t.time_limit_sec.map(|s| a.now + s * 1000), closes_at) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, y) => x.or(y),
    };
    let no: i64 = tx.query_row(
        "SELECT coalesce(max(attempt_no), 0) + 1 FROM attempts WHERE assignment_id = ?1 AND student_id = ?2",
        [a.assignment_id, a.student_id],
        |r| r.get(0),
    )?;
    tx.execute(
        "INSERT INTO attempts (assignment_id, student_id, attempt_no, seed, started_at, deadline_at, device,
           last_heartbeat_at, session_hash, max_score)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?5, ?8, ?9)",
        params![a.assignment_id, a.student_id, no, a.seed as i64, a.now, deadline, a.device, &a.session_hash[..], max],
    )?;
    let id = tx.last_insert_rowid();
    for (pos, (v, points, shuffle)) in chosen.iter().enumerate() {
        let q = load_version(tx, *v)?;
        let vals = sample_params(&q.params, rng.next_u64());
        let order = option_order(&q, *shuffle, &mut rng);
        let j = |e: serde_json::Error| AppError::internal(format!("json: {e}"));
        tx.execute(
            "INSERT INTO attempt_questions (attempt_id, position, question_version_id, param_values, option_order, max_points)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                pos as i64,
                v,
                (!vals.is_empty()).then(|| serde_json::to_string(&vals)).transpose().map_err(j)?,
                order.map(|o| serde_json::to_string(&o)).transpose().map_err(j)?,
                points
            ],
        )?;
    }
    tx.execute(
        "INSERT INTO attempt_events (attempt_id, kind, server_ts, detail) VALUES (?1, 'start', ?2, ?3)",
        params![id, a.now, a.device],
    )?;
    Ok(id)
}

/// Вопрос попытки: версия, числа, порядок вариантов, балл.
pub struct AQ {
    pub q: Question,
    pub vals: BTreeMap<String, f64>,
    pub order: Vec<String>,
    pub max: f64,
}

pub fn attempt_question(c: &Connection, attempt: i64, pos: i64) -> AppResult<AQ> {
    let (v, vals, order, max): (i64, Option<String>, Option<String>, f64) = c
        .query_row(
            "SELECT question_version_id, param_values, option_order, max_points FROM attempt_questions
             WHERE attempt_id = ?1 AND position = ?2",
            [attempt, pos],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .ok_or(AppError::NotFound)?;
    let j = |e: serde_json::Error| AppError::internal(format!("json попытки: {e}"));
    Ok(AQ {
        q: load_version(c, v)?,
        vals: vals.map(|s| serde_json::from_str(&s)).transpose().map_err(j)?.unwrap_or_default(),
        order: order.map(|s| serde_json::from_str(&s)).transpose().map_err(j)?.unwrap_or_default(),
        max,
    })
}

/// Сдача или истечение: суммы баллов, статус, итог по назначению.
pub fn finish_attempt(tx: &Transaction<'_>, id: i64, status: &str, now: i64) -> AppResult<()> {
    let (auto, pending): (f64, i64) = tx.query_row(
        "SELECT coalesce(sum(CASE WHEN grading = 'auto' THEN score END), 0),
                count(*) FILTER (WHERE grading = 'pending_manual')
         FROM attempt_answers WHERE attempt_id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let changed = tx.execute(
        "UPDATE attempts SET status = ?2, finished_at = ?3, auto_score = min(?4, max_score), pending_manual = ?5
         WHERE id = ?1 AND status = 'in_progress'",
        params![id, status, now, auto, pending],
    )?;
    if changed == 0 {
        return Ok(());
    }
    tx.execute(
        "INSERT INTO attempt_events (attempt_id, kind, server_ts) VALUES (?1, ?2, ?3)",
        params![id, if status == "expired" { "time_expired" } else { "submit" }, now],
    )?;
    let (assignment, student): (i64, i64) =
        tx.query_row("SELECT assignment_id, student_id FROM attempts WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    recompute_result(tx, assignment, student, now)
}

/// Итог студента по назначению по правилу теста: лучшая или последняя попытка.
pub fn recompute_result(tx: &Transaction<'_>, assignment: i64, student: i64, now: i64) -> AppResult<()> {
    let rule: String = tx.query_row(
        "SELECT t.scoring_rule FROM assignments a JOIN tests t ON t.id = a.test_id WHERE a.id = ?1",
        [assignment],
        |r| r.get(0),
    )?;
    let order = if rule == "last" { "finished_at DESC, id DESC" } else { "auto_score + manual_score DESC, finished_at ASC" };
    let counted: Option<(i64, f64)> = tx
        .query_row(
            &format!(
                "SELECT id, auto_score + manual_score FROM attempts
                 WHERE assignment_id = ?1 AND student_id = ?2 AND status <> 'in_progress' ORDER BY {order} LIMIT 1"
            ),
            [assignment, student],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (count, flagged, pending): (i64, bool, bool) = tx.query_row(
        "SELECT count(*), coalesce(max(flagged), 0), coalesce(max(pending_manual > 0), 0) FROM attempts
         WHERE assignment_id = ?1 AND student_id = ?2 AND status <> 'in_progress'",
        [assignment, student],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    tx.execute(
        "INSERT INTO assignment_results (assignment_id, student_id, counted_attempt_id, score, attempts_count, any_flagged, has_pending, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT (assignment_id, student_id) DO UPDATE SET counted_attempt_id = excluded.counted_attempt_id,
           score = excluded.score, attempts_count = excluded.attempts_count, any_flagged = excluded.any_flagged,
           has_pending = excluded.has_pending, updated_at = excluded.updated_at",
        params![assignment, student, counted.map(|c| c.0), counted.map(|c| c.1), count, flagged, pending, now],
    )?;
    Ok(())
}

/// Фоновая задача: попытки с прошедшим сроком закрываются, разрывы связи пишутся в журнал.
pub fn sweep(tx: &Transaction<'_>, now: i64) -> AppResult<(usize, usize)> {
    let expired: Vec<i64> = tx
        .prepare_cached("SELECT id FROM attempts WHERE status = 'in_progress' AND deadline_at IS NOT NULL AND deadline_at <= ?1 LIMIT 500")?
        .query_map([now], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for id in &expired {
        finish_attempt(tx, *id, "expired", now)?;
    }
    let lost = tx.execute(
        "INSERT INTO attempt_events (attempt_id, kind, server_ts, duration_ms, position)
         SELECT id, 'connection_lost', ?1, ?1 - last_heartbeat_at, current_pos FROM attempts
         WHERE status = 'in_progress' AND connection_lost = 0 AND last_heartbeat_at < ?1 - 15000",
        [now],
    )?;
    tx.execute(
        "UPDATE attempts SET connection_lost = 1 WHERE status = 'in_progress' AND connection_lost = 0 AND last_heartbeat_at < ?1 - 15000",
        [now],
    )?;
    Ok((expired.len(), lost))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::question::{Body, Choice, Kind};

    fn q(key: Key, partial: bool) -> Question {
        let opt = |id: &str| Choice { id: id.into(), blocks: vec![] };
        Question {
            body: Body { options: vec![opt("a"), opt("b"), opt("c"), opt("d")], ..Default::default() },
            params: Default::default(),
            key,
            points: 1.0,
            partial,
            allow_photo: false,
        }
    }
    fn ans() -> Answer {
        Answer { choice: None, choices: None, value: None, pairs: None, order: None, photo: None }
    }

    #[test]
    fn grading_rules() {
        let v = BTreeMap::new();
        let s = q(Key::Single { correct: "b".into() }, false);
        assert_eq!(grade(&s, &v, &Answer { choice: Some("b".into()), ..ans() }, 2.0), Some(2.0));
        assert_eq!(grade(&s, &v, &Answer { choice: Some("a".into()), ..ans() }, 2.0), Some(0.0));
        assert_eq!(grade(&s, &v, &ans(), 2.0), Some(0.0));

        let m = q(Key::Multiple { correct: vec!["a".into(), "c".into()] }, true);
        let pick = |x: &[&str]| Answer { choices: Some(x.iter().map(|s| s.to_string()).collect()), ..ans() };
        assert_eq!(grade(&m, &v, &pick(&["c", "a"]), 2.0), Some(2.0));
        assert_eq!(grade(&m, &v, &pick(&["a"]), 2.0), Some(1.0));
        assert_eq!(grade(&m, &v, &pick(&["a", "b"]), 2.0), Some(0.0));
        assert_eq!(grade(&m, &v, &pick(&["a", "b", "c", "d"]), 2.0), Some(0.0));

        let n = q(Key::Number { expr: "m*9.8".into(), tol_abs: 0.0, tol_rel: 0.01 }, false);
        let vals = BTreeMap::from([("m".to_owned(), 3.0)]);
        let val = |s: &str| Answer { value: Some(s.into()), ..ans() };
        assert_eq!(grade(&n, &vals, &val("29,4"), 1.0), Some(1.0));
        assert_eq!(grade(&n, &vals, &val(" 29.5 "), 1.0), Some(1.0));
        assert_eq!(grade(&n, &vals, &val("30"), 1.0), Some(0.0));
        assert_eq!(grade(&n, &vals, &val("abc"), 1.0), Some(0.0));

        let f = q(Key::Formula { expr: "2*sin(x)*cos(x)".into(), vars: vec!["x".into()] }, false);
        assert_eq!(grade(&f, &v, &val("sin(2x)"), 1.0), Some(1.0));
        assert_eq!(grade(&f, &v, &val("sin(x)"), 1.0), Some(0.0));
        assert_eq!(grade(&f, &v, &val("sin(2y)"), 1.0), Some(0.0));
        assert_eq!(grade(&f, &v, &val("2*"), 1.0), Some(0.0));

        let t = q(Key::ShortText { accepted: vec!["Ташкент".into()] }, false);
        assert_eq!(grade(&t, &v, &val("  ташкент "), 1.0), Some(1.0));
        assert_eq!(grade(&t, &v, &val(""), 1.0), Some(0.0));

        let mt = q(Key::Matching { pairs: vec![("1".into(), "a".into()), ("2".into(), "b".into())] }, true);
        let pairs = |x: &[(&str, &str)]| Answer { pairs: Some(x.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()), ..ans() };
        assert_eq!(grade(&mt, &v, &pairs(&[("1", "a"), ("2", "b")]), 2.0), Some(2.0));
        assert_eq!(grade(&mt, &v, &pairs(&[("1", "a"), ("2", "a")]), 2.0), Some(1.0));

        let o = q(Key::Ordering { order: vec!["a".into(), "b".into(), "c".into()] }, false);
        let ord = |x: &[&str]| Answer { order: Some(x.iter().map(|s| s.to_string()).collect()), ..ans() };
        assert_eq!(grade(&o, &v, &ord(&["a", "b", "c"]), 1.0), Some(1.0));
        assert_eq!(grade(&o, &v, &ord(&["a", "c", "b"]), 1.0), Some(0.0));

        let op = q(Key::Open { criteria: String::new() }, false);
        assert_eq!(grade(&op, &v, &val("доказательство"), 1.0), None);
        let _ = Kind::Open;
    }

    #[test]
    fn devices() {
        assert_eq!(device_of("Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) Mobile/15E148"), "phone");
        assert_eq!(device_of("Mozilla/5.0 (Linux; Android 14; Pixel 8) Chrome/120 Mobile Safari/537.36"), "phone");
        assert_eq!(device_of("Mozilla/5.0 (Linux; Android 13; SM-X200) Chrome/120 Safari/537.36"), "tablet");
        assert_eq!(device_of("Mozilla/5.0 (iPad; CPU OS 17_0 like Mac OS X)"), "tablet");
        assert_eq!(device_of("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/120"), "desktop");
    }

    #[test]
    fn ordering_never_shown_solved() {
        let o = q(Key::Ordering { order: vec!["a".into(), "b".into(), "c".into(), "d".into()] }, false);
        for seed in 0..200 {
            let got = option_order(&o, false, &mut Rng::new(seed)).unwrap();
            assert_ne!(got, ["a", "b", "c", "d"]);
        }
    }
}
