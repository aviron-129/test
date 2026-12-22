//! Тесты преподавателя: настройки, вопросы и разделы «N из темы», публикация,
//! назначения группам, список попыток (01-tz.md, 5.3; 03-screens-api.md).

use std::sync::Arc;

use askama::Template;
use axum::Form;
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Deserialize;

use super::{Ctx, ctx, render};
use crate::auth::{Auth, Role, User};
use crate::error::{AppError, AppResult};
use crate::i18n::pick;
use crate::question::fmt_num;
use crate::testing::{self, TestRow};
use crate::{AppState, Flash, now_ms};

fn staff(u: &User) -> AppResult<i64> {
    match (u.role, u.department_id) {
        (Role::Teacher | Role::Head, Some(d)) => Ok(d),
        _ => Err(AppError::NotFound),
    }
}

/// Тест ведёт его автор. Остальным он «не существует» [Д].
fn own_test(c: &Connection, me: &User, id: i64) -> AppResult<TestRow> {
    staff(me)?;
    let t = testing::load_test(c, id)?;
    if t.author_id != me.id {
        return Err(AppError::NotFound);
    }
    Ok(t)
}

fn flash_to(state: &AppState, auth: &Auth, r: Result<&'static str, &'static str>, to: String) -> Response {
    match r {
        Ok(key) => state.push_flash(&auth.token_hash, Flash::Notice { key, arg: None }),
        Err(key) => state.push_flash(&auth.token_hash, Flash::Error { key }),
    }
    Redirect::to(&to).into_response()
}

fn subject_name(c: &Connection, id: i64, lang: crate::i18n::Lang) -> AppResult<String> {
    let (ru, uz, en): (String, Option<String>, Option<String>) =
        c.query_row("SELECT name_ru, name_uz, name_en FROM subjects WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    Ok(pick(lang, &ru, uz.as_deref(), en.as_deref()).into_owned())
}

// ---------------------------------------------------------------------------
// Список и создание
// ---------------------------------------------------------------------------

pub struct TestListItem {
    pub id: i64,
    pub title: String,
    pub subject: String,
    pub status: String,
    pub max: String,
    pub assignments: i64,
    pub updated: i64,
}

#[derive(Template)]
#[template(path = "tests.html")]
struct TestsPage {
    c: Ctx,
    status: String,
    items: Vec<TestListItem>,
    subjects: Vec<(i64, String)>,
}

impl TestsPage {
    fn when(&self, ms: &i64) -> String {
        crate::text::format_utc(*ms)
    }
}

#[derive(Deserialize, Default)]
pub struct ListQuery {
    status: Option<String>,
}

fn subjects_of(c: &Connection, dept: i64, lang: crate::i18n::Lang) -> AppResult<Vec<(i64, String)>> {
    let mut st = c.prepare_cached("SELECT id, name_ru, name_uz, name_en FROM subjects WHERE department_id = ?1 AND status = 'active' ORDER BY name_ru")?;
    let v = st
        .query_map([dept], |r| {
            let (ru, uz, en): (String, Option<String>, Option<String>) = (r.get(1)?, r.get(2)?, r.get(3)?);
            Ok((r.get(0)?, pick(lang, &ru, uz.as_deref(), en.as_deref()).into_owned()))
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

pub async fn list(state: Arc<AppState>, auth: Auth, q: ListQuery) -> AppResult<Response> {
    let dept = staff(&auth.user)?;
    let me = auth.user.id;
    let lang = auth.user.lang;
    let status = match q.status.as_deref() {
        Some(s @ ("published" | "archived")) => s.to_owned(),
        _ => "draft".to_owned(),
    };
    let st2 = status.clone();
    let (items, subjects) = state
        .db
        .read(move |c| {
            let mut st = c.prepare_cached(
                "SELECT t.id, t.title, s.name_ru, s.name_uz, s.name_en, t.status, t.max_score,
                        (SELECT count(*) FROM assignments a WHERE a.test_id = t.id AND a.status = 'active'), t.updated_at
                 FROM tests t JOIN subjects s ON s.id = t.subject_id
                 WHERE t.author_id = ?1 AND t.status = ?2 ORDER BY t.updated_at DESC LIMIT 500",
            )?;
            let items = st
                .query_map(params![me, st2], |r| {
                    let (ru, uz, en): (String, Option<String>, Option<String>) = (r.get(2)?, r.get(3)?, r.get(4)?);
                    Ok(TestListItem {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        subject: pick(lang, &ru, uz.as_deref(), en.as_deref()).into_owned(),
                        status: r.get(5)?,
                        max: fmt_num(r.get(6)?),
                        assignments: r.get(7)?,
                        updated: r.get(8)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok((items, subjects_of(c, dept, lang)?))
        })
        .await?;
    render(&TestsPage { c: ctx(&state, &auth, "/tests"), status, items, subjects })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewForm {
    #[serde(rename = "_csrf")]
    csrf: String,
    title: String,
    subject: i64,
}

pub async fn create(State(state): State<Arc<AppState>>, auth: Auth, Form(f): Form<NewForm>) -> AppResult<Response> {
    let dept = staff(&auth.user)?;
    auth.check_csrf(&f.csrf)?;
    let title = f.title.trim().to_owned();
    if !(1..=200).contains(&title.chars().count()) {
        return Ok(flash_to(&state, &auth, Err("test-err-title"), "/tests".into()));
    }
    let me = auth.user.id;
    let lang = auth.user.lang.code();
    let r = state
        .db
        .write(move |tx| {
            let ok: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM subjects WHERE id = ?1 AND department_id = ?2 AND status = 'active')",
                [f.subject, dept],
                |r| r.get(0),
            )?;
            if !ok {
                return Ok(None);
            }
            let now = now_ms();
            tx.execute(
                "INSERT INTO tests (author_id, department_id, subject_id, title, content_lang, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                params![me, dept, f.subject, title, lang, now],
            )?;
            Ok(Some(tx.last_insert_rowid()))
        })
        .await?;
    match r {
        Some(id) => Ok(Redirect::to(&format!("/tests/{id}")).into_response()),
        None => Ok(flash_to(&state, &auth, Err("q-err-subject"), "/tests".into())),
    }
}

// ---------------------------------------------------------------------------
// Страница теста
// ---------------------------------------------------------------------------

pub struct ItemView {
    pub id: i64,
    pub what: String,
    pub question_id: Option<i64>,
    pub kind: String,
    pub count: i64,
    pub points: String,
}

pub struct AssignmentView {
    pub id: i64,
    pub group: String,
    pub opens: Option<i64>,
    pub closes: Option<i64>,
    pub status: String,
    pub done: i64,
}

pub struct BankOption {
    pub id: i64,
    pub title: String,
    pub kind: String,
    pub points: String,
}

#[derive(Template)]
#[template(path = "test.html")]
struct TestPage {
    c: Ctx,
    t: TestRow,
    subject: String,
    items: Vec<ItemView>,
    max: String,
    bank: Vec<BankOption>,
    topics: Vec<(i64, String, i64)>,
    groups: Vec<(i64, String)>,
    assignments: Vec<AssignmentView>,
    limit_min: String,
}

impl TestPage {
    fn draft(&self) -> bool {
        self.t.status == "draft"
    }
    fn when(&self, ms: &i64) -> String {
        crate::text::format_utc(*ms)
    }
    fn kind_label(&self, k: &str) -> String {
        self.c.t.get(&format!("q-kind-{k}"))
    }
}

pub async fn page(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>) -> AppResult<Response> {
    let guest = auth.user.guest;
    let me = auth.user.clone();
    let lang = me.lang;
    let page = state
        .db
        .read(move |c| {
            let t = own_test(c, &me, id)?;
            let subject = subject_name(c, t.subject_id, lang)?;
            let mut items = Vec::new();
            let mut max = 0.0;
            for it in testing::load_items(c, id)? {
                let n = it.pool_count.unwrap_or(1);
                max += it.points * n as f64;
                if let Some(v) = it.version_id {
                    let (qid, title, kind, no, last): (i64, String, String, i64, i64) = c.query_row(
                        "SELECT q.id, q.title, v.kind, v.version_no, (SELECT max(version_no) FROM question_versions WHERE question_id = q.id)
                         FROM question_versions v JOIN questions q ON q.id = v.question_id WHERE v.id = ?1",
                        [v],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                    )?;
                    let what = if no < last { format!("{title} (v{no})") } else { title };
                    items.push(ItemView { id: it.id, what, question_id: Some(qid), kind, count: 1, points: fmt_num(it.points) });
                } else if let Some(tp) = it.pool_topic {
                    let name: String = c.query_row("SELECT name FROM topics WHERE id = ?1", [tp], |r| r.get(0))?;
                    items.push(ItemView { id: it.id, what: name, question_id: None, kind: String::new(), count: n, points: fmt_num(it.points) });
                }
            }
            // Вопросы предмета, которые можно взять: свои и кафедральные.
            let mut st = c.prepare_cached(
                "SELECT q.id, q.title, v.kind, v.default_points FROM questions q
                 JOIN question_versions v ON v.question_id = q.id
                   AND v.version_no = (SELECT max(version_no) FROM question_versions WHERE question_id = q.id)
                 WHERE q.subject_id = ?1 AND q.status = 'active' AND q.department_id = ?3 AND (q.owner_id = ?2 OR q.scope = 'department')
                 ORDER BY q.title LIMIT 1000",
            )?;
            let bank = st
                .query_map(params![t.subject_id, t.author_id, t.department_id], |r| {
                    Ok(BankOption { id: r.get(0)?, title: r.get(1)?, kind: r.get(2)?, points: fmt_num(r.get(3)?) })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let mut st = c.prepare_cached("SELECT id, name FROM topics WHERE subject_id = ?1 ORDER BY position, id")?;
            let topic_rows: Vec<(i64, String)> = st.query_map([t.subject_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            let mut topics = Vec::new();
            for (tid, name) in topic_rows {
                let n = testing::pool_versions(c, t.author_id, t.department_id, tid, &[])?.len() as i64;
                topics.push((tid, name, n));
            }
            // Группы, где автор преподаёт.
            let mut st = c.prepare_cached(
                "SELECT g.id, g.name FROM groups g JOIN group_teachers gt ON gt.group_id = g.id
                 WHERE gt.teacher_id = ?1 AND g.status = 'active' AND g.department_id = ?2 ORDER BY g.name",
            )?;
            let groups = st.query_map([t.author_id, t.department_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<_>, _>>()?;
            let mut st = c.prepare_cached(
                "SELECT a.id, g.name, a.opens_at, a.closes_at, a.status,
                        (SELECT count(*) FROM attempts x WHERE x.assignment_id = a.id AND x.status <> 'in_progress'
                           AND NOT EXISTS (SELECT 1 FROM guest_students gu WHERE gu.student_id = x.student_id AND gu.guest_no IS NOT ?2))
                 FROM assignments a JOIN groups g ON g.id = a.group_id WHERE a.test_id = ?1 ORDER BY a.status, g.name",
            )?;
            let assignments = st
                .query_map(params![id, guest], |r| {
                    Ok(AssignmentView { id: r.get(0)?, group: r.get(1)?, opens: r.get(2)?, closes: r.get(3)?, status: r.get(4)?, done: r.get(5)? })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok((t, subject, items, max, bank, topics, groups, assignments))
        })
        .await?;
    let (t, subject, items, max, bank, topics, groups, assignments) = page;
    let limit_min = t.time_limit_sec.map(|s| (s / 60).to_string()).unwrap_or_default();
    render(&TestPage { c: ctx(&state, &auth, "/tests"), t, subject, items, max: fmt_num(max), bank, topics, groups, assignments, limit_min })
}

#[derive(Deserialize)]
pub struct SettingsForm {
    #[serde(rename = "_csrf")]
    csrf: String,
    title: String,
    limit_min: String,
    scoring_rule: String,
    #[serde(default)]
    allow_mobile: Option<String>,
    flag_focus_losses: String,
    flag_away_sec: String,
}

pub async fn update(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>, Form(f): Form<SettingsForm>) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let me = auth.user.clone();
    let title = f.title.trim().to_owned();
    let limit = match f.limit_min.trim() {
        "" | "0" => Ok(None),
        s => s.parse::<i64>().ok().filter(|m| (1..=1440).contains(m)).map(|m| Some(m * 60)).ok_or("test-err-limit"),
    };
    let rule = if f.scoring_rule == "last" { "last" } else { "best" };
    let focus = f.flag_focus_losses.trim().parse::<i64>().ok().filter(|x| (0..=1000).contains(x));
    let away = f.flag_away_sec.trim().parse::<i64>().ok().filter(|x| (0..=86400).contains(x));
    let r = state
        .db
        .write(move |tx| {
            let t = own_test(tx, &me, id)?;
            if t.status == "archived" {
                return Ok(Err("test-err-archived"));
            }
            if !(1..=200).contains(&title.chars().count()) {
                return Ok(Err("test-err-title"));
            }
            let (Ok(limit), Some(focus), Some(away)) = (limit, focus, away) else { return Ok(Err("test-err-limit")) };
            // Настройки проведения меняются и после публикации: вопросы при этом те же.
            tx.execute(
                "UPDATE tests SET title = ?2, time_limit_sec = ?3, scoring_rule = ?4, allow_mobile = ?5,
                   flag_focus_losses = ?6, flag_away_sec = ?7, updated_at = ?8 WHERE id = ?1",
                params![id, title, limit, rule, f.allow_mobile.is_some(), focus, away, now_ms()],
            )?;
            if rule != t.scoring_rule {
                // Правило итога поменялось: итоги по назначениям пересчитываются.
                let pairs: Vec<(i64, i64)> = tx
                    .prepare("SELECT DISTINCT r.assignment_id, r.student_id FROM assignment_results r JOIN assignments a ON a.id = r.assignment_id WHERE a.test_id = ?1")?
                    .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<Result<_, _>>()?;
                for (a, s) in pairs {
                    testing::recompute_result(tx, a, s, now_ms())?;
                }
            }
            Ok(Ok("saved"))
        })
        .await?;
    Ok(flash_to(&state, &auth, r, format!("/tests/{id}")))
}

#[derive(Deserialize)]
pub struct ItemForm {
    #[serde(rename = "_csrf")]
    csrf: String,
    #[serde(default)]
    question: Option<String>,
    #[serde(default)]
    topic: Option<String>,
    #[serde(default)]
    count: Option<String>,
    points: String,
}

fn next_position(tx: &Transaction<'_>, test: i64) -> AppResult<i64> {
    Ok(tx.query_row("SELECT coalesce(max(position) + 1, 0) FROM test_items WHERE test_id = ?1", [test], |r| r.get(0))?)
}

pub async fn add_item(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>, Form(f): Form<ItemForm>) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let me = auth.user.clone();
    let points = crate::testing::parse_number(&f.points).filter(|p| *p > 0.0 && *p <= 100.0);
    let r = state
        .db
        .write(move |tx| {
            let t = own_test(tx, &me, id)?;
            if t.status != "draft" {
                return Ok(Err("test-err-published"));
            }
            let Some(points) = points else { return Ok(Err("q-err-points")) };
            if tx.query_row("SELECT count(*) FROM test_items WHERE test_id = ?1", [id], |r| r.get::<_, i64>(0))? >= 200 {
                return Ok(Err("test-err-many"));
            }
            let pos = next_position(tx, id)?;
            if let Some(qid) = f.question.as_deref().and_then(|s| s.parse::<i64>().ok()) {
                // Вопрос своего предмета, свой или из банка кафедры; берётся текущая версия.
                let v: Option<i64> = tx
                    .query_row(
                        "SELECT (SELECT id FROM question_versions WHERE question_id = q.id ORDER BY version_no DESC LIMIT 1)
                         FROM questions q WHERE q.id = ?1 AND q.subject_id = ?2 AND q.status = 'active' AND q.department_id = ?4
                           AND (q.owner_id = ?3 OR q.scope = 'department')",
                        params![qid, t.subject_id, t.author_id, t.department_id],
                        |r| r.get(0),
                    )
                    .optional()?;
                let Some(v) = v else { return Ok(Err("test-err-question")) };
                let dup: bool = tx.query_row(
                    "SELECT EXISTS (SELECT 1 FROM test_items i JOIN question_versions v ON v.id = i.question_version_id
                     WHERE i.test_id = ?1 AND v.question_id = ?2)",
                    [id, qid],
                    |r| r.get(0),
                )?;
                if dup {
                    return Ok(Err("test-err-dup"));
                }
                tx.execute(
                    "INSERT INTO test_items (test_id, position, question_version_id, points) VALUES (?1, ?2, ?3, ?4)",
                    params![id, pos, v, points],
                )?;
            } else if let Some(topic) = f.topic.as_deref().and_then(|s| s.parse::<i64>().ok()) {
                let ok: bool = tx.query_row("SELECT EXISTS (SELECT 1 FROM topics WHERE id = ?1 AND subject_id = ?2)", [topic, t.subject_id], |r| r.get(0))?;
                let n = f.count.as_deref().and_then(|s| s.trim().parse::<i64>().ok()).filter(|n| (1..=100).contains(n));
                let (true, Some(n)) = (ok, n) else { return Ok(Err("test-err-pool-form")) };
                tx.execute(
                    "INSERT INTO test_items (test_id, position, pool_topic_id, pool_count, points) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![id, pos, topic, n, points],
                )?;
            } else {
                return Ok(Err("test-err-question"));
            }
            tx.execute("UPDATE tests SET updated_at = ?2 WHERE id = ?1", params![id, now_ms()])?;
            Ok(Ok("test-item-added"))
        })
        .await?;
    Ok(flash_to(&state, &auth, r, format!("/tests/{id}#items")))
}

#[derive(Deserialize)]
pub struct MoveForm {
    #[serde(rename = "_csrf")]
    csrf: String,
    #[serde(default)]
    dir: Option<String>,
}

/// Убрать элемент (без `dir`) или сдвинуть вверх/вниз.
pub async fn item_action(State(state): State<Arc<AppState>>, auth: Auth, Path(item): Path<i64>, Form(f): Form<MoveForm>) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let me = auth.user.clone();
    let (test, r) = state
        .db
        .write(move |tx| {
            let test: i64 = tx.query_row("SELECT test_id FROM test_items WHERE id = ?1", [item], |r| r.get(0)).optional()?.ok_or(AppError::NotFound)?;
            let t = own_test(tx, &me, test)?;
            if t.status != "draft" {
                return Ok((test, Err("test-err-published")));
            }
            let mut ids: Vec<i64> = tx
                .prepare("SELECT id FROM test_items WHERE test_id = ?1 ORDER BY position")?
                .query_map([test], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            let i = ids.iter().position(|x| *x == item).ok_or(AppError::NotFound)?;
            match f.dir.as_deref() {
                Some("up") if i > 0 => ids.swap(i, i - 1),
                Some("down") if i + 1 < ids.len() => ids.swap(i, i + 1),
                Some(_) => {}
                None => {
                    tx.execute("DELETE FROM test_items WHERE id = ?1", [item])?;
                    ids.remove(i);
                }
            }
            // Перенумерация через отрицательные позиции, чтобы не задеть UNIQUE.
            for (n, x) in ids.iter().enumerate() {
                tx.execute("UPDATE test_items SET position = ?2 WHERE id = ?1", params![x, -1 - n as i64])?;
            }
            tx.execute("UPDATE test_items SET position = -1 - position WHERE test_id = ?1", [test])?;
            Ok((test, Ok("saved")))
        })
        .await?;
    Ok(flash_to(&state, &auth, r, format!("/tests/{test}#items")))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CsrfForm {
    #[serde(rename = "_csrf")]
    csrf: String,
}

pub async fn publish(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>, Form(f): Form<CsrfForm>) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let me = auth.user.clone();
    let r = state
        .db
        .write(move |tx| {
            let t = own_test(tx, &me, id)?;
            if t.status != "draft" {
                return Ok(Err("test-err-published"));
            }
            match testing::check_publish(tx, &t)? {
                Ok(max) => {
                    let now = now_ms();
                    tx.execute(
                        "UPDATE tests SET status = 'published', published_at = ?2, max_score = ?3, updated_at = ?2 WHERE id = ?1",
                        params![id, now, max],
                    )?;
                    Ok(Ok("test-published"))
                }
                Err(e) => Ok(Err(e)),
            }
        })
        .await?;
    Ok(flash_to(&state, &auth, r, format!("/tests/{id}")))
}

/// Новая редакция-черновик с теми же настройками и вопросами (текущие версии).
pub async fn copy(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>, Form(f): Form<CsrfForm>) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let me = auth.user.clone();
    let new_id = state
        .db
        .write(move |tx| {
            let t = own_test(tx, &me, id)?;
            let now = now_ms();
            let mut title: String = t.title.chars().take(190).collect();
            if t.status != "draft" {
                title.push_str(" (2)");
            }
            tx.execute(
                "INSERT INTO tests (author_id, department_id, subject_id, title, content_lang, time_limit_sec, scoring_rule,
                   allow_back, review_mode, allow_mobile, flicker_mask, flag_focus_losses, flag_away_sec, copied_from, created_at, updated_at)
                 SELECT author_id, department_id, subject_id, ?2, content_lang, time_limit_sec, scoring_rule, allow_back, review_mode,
                   allow_mobile, flicker_mask, flag_focus_losses, flag_away_sec, id, ?3, ?3 FROM tests WHERE id = ?1",
                params![id, title, now],
            )?;
            let nid = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO test_items (test_id, position, question_version_id, pool_topic_id, pool_count, points, shuffle_options)
                 SELECT ?2, i.position,
                   CASE WHEN i.question_version_id IS NULL THEN NULL ELSE
                     (SELECT v2.id FROM question_versions v JOIN question_versions v2 ON v2.question_id = v.question_id
                      WHERE v.id = i.question_version_id ORDER BY v2.version_no DESC LIMIT 1) END,
                   i.pool_topic_id, i.pool_count, i.points, i.shuffle_options
                 FROM test_items i WHERE i.test_id = ?1",
                params![id, nid],
            )?;
            Ok(nid)
        })
        .await?;
    state.push_flash(&auth.token_hash, Flash::Notice { key: "test-copied", arg: None });
    Ok(Redirect::to(&format!("/tests/{new_id}")).into_response())
}

pub async fn archive(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>, Form(f): Form<CsrfForm>) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let me = auth.user.clone();
    let r = state
        .db
        .write(move |tx| {
            let t = own_test(tx, &me, id)?;
            if t.status == "draft" {
                // Черновик никто не проходил: его можно удалить целиком.
                tx.execute("DELETE FROM tests WHERE id = ?1", [id])?;
                return Ok(Ok("test-deleted"));
            }
            let now = now_ms();
            tx.execute("UPDATE tests SET status = 'archived', updated_at = ?2 WHERE id = ?1", params![id, now])?;
            tx.execute("UPDATE assignments SET status = 'closed' WHERE test_id = ?1 AND status = 'active'", [id])?;
            Ok(Ok("test-archived"))
        })
        .await?;
    let to = if r == Ok("test-deleted") { "/tests".to_owned() } else { format!("/tests/{id}") };
    Ok(flash_to(&state, &auth, r, to))
}

// ---------------------------------------------------------------------------
// Назначения
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct AssignForm {
    #[serde(rename = "_csrf")]
    csrf: String,
    group: i64,
    #[serde(default)]
    opens: String,
    #[serde(default)]
    closes: String,
    #[serde(default)]
    tz: String,
}

pub async fn assign(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>, Form(f): Form<AssignForm>) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let me = auth.user.clone();
    let tz = f.tz.trim().parse::<i64>().unwrap_or(0);
    let parse = |s: &str| -> Result<Option<i64>, ()> {
        if s.trim().is_empty() { Ok(None) } else { crate::text::parse_local_datetime(s, tz).map(Some).ok_or(()) }
    };
    let dates = parse(&f.opens).and_then(|o| parse(&f.closes).map(|c| (o, c)));
    let r = state
        .db
        .write(move |tx| {
            let t = own_test(tx, &me, id)?;
            if t.status != "published" {
                return Ok(Err("test-err-not-published"));
            }
            let member: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM group_teachers gt JOIN groups g ON g.id = gt.group_id
                 WHERE gt.group_id = ?1 AND gt.teacher_id = ?2 AND g.status = 'active' AND g.department_id = ?3)",
                params![f.group, me.id, t.department_id],
                |r| r.get(0),
            )?;
            if !member {
                return Err(AppError::NotFound);
            }
            let Ok((opens, closes)) = dates else { return Ok(Err("test-err-dates")) };
            if let (Some(o), Some(c)) = (opens, closes) && c <= o {
                return Ok(Err("test-err-dates"));
            }
            let busy: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM assignments WHERE test_id = ?1 AND group_id = ?2 AND status = 'active')",
                [id, f.group],
                |r| r.get(0),
            )?;
            if busy {
                return Ok(Err("test-err-assigned"));
            }
            tx.execute(
                "INSERT INTO assignments (test_id, group_id, opens_at, closes_at, created_by, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, f.group, opens, closes, me.id, now_ms()],
            )?;
            Ok(Ok("test-assign-ok"))
        })
        .await?;
    Ok(flash_to(&state, &auth, r, format!("/tests/{id}#assignments")))
}

/// Доступ к назначению: автор теста, преподаватели группы, руководители кафедры, админ.
pub fn assignment_scope(c: &Connection, me: &User, id: i64) -> AppResult<(i64, i64, i64)> {
    let (test, group, author): (i64, i64, i64) = c
        .query_row(
            "SELECT a.test_id, a.group_id, t.author_id FROM assignments a JOIN tests t ON t.id = a.test_id WHERE a.id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or(AppError::NotFound)?;
    if author != me.id {
        // group_scope: преподаватель группы, руководитель её кафедры, админ.
        crate::authz::group_scope(c, me, group)?;
    }
    Ok((test, group, author))
}

pub async fn close_assignment(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>, Form(f): Form<CsrfForm>) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let me = auth.user.clone();
    let test = state
        .db
        .write(move |tx| {
            let (test, _, author) = assignment_scope(tx, &me, id)?;
            if author != me.id {
                return Err(AppError::NotFound);
            }
            let now = now_ms();
            tx.execute("UPDATE assignments SET status = 'closed' WHERE id = ?1 AND status = 'active'", [id])?;
            // Незавершённые попытки сдаются с тем, что успели ответить.
            let open: Vec<i64> = tx
                .prepare("SELECT id FROM attempts WHERE assignment_id = ?1 AND status = 'in_progress'")?
                .query_map([id], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            for a in open {
                testing::finish_attempt(tx, a, "expired", now)?;
            }
            Ok(test)
        })
        .await?;
    state.push_flash(&auth.token_hash, Flash::Notice { key: "test-assignment-closed", arg: None });
    Ok(Redirect::to(&format!("/tests/{test}#assignments")).into_response())
}

pub struct AttemptRow {
    pub id: i64,
    pub student: String,
    pub no: i64,
    pub status: String,
    pub score: String,
    pub pending: i64,
    pub device: String,
    pub started: i64,
    pub focus: i64,
    pub away_s: i64,
    pub blocked: i64,
    pub fs: i64,
    pub flagged: bool,
}

#[derive(Template)]
#[template(path = "assignment.html")]
struct AssignmentPage {
    c: Ctx,
    test_id: i64,
    test_title: String,
    group: String,
    max: String,
    rows: Vec<AttemptRow>,
    is_author: bool,
}

impl AssignmentPage {
    fn when(&self, ms: &i64) -> String {
        crate::text::format_utc(*ms)
    }
}

pub async fn assignment_page(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>) -> AppResult<Response> {
    let me = auth.user.clone();
    let (test_id, test_title, group, max, rows, is_author) = state
        .db
        .read(move |c| {
            let (test, group, author) = assignment_scope(c, &me, id)?;
            let t = testing::load_test(c, test)?;
            let gname: String = c.query_row("SELECT name FROM groups WHERE id = ?1", [group], |r| r.get(0))?;
            let mut st = c.prepare_cached(
                "SELECT a.id, u.last_name, u.first_name, u.middle_name, a.attempt_no, a.status, a.auto_score + a.manual_score,
                        a.pending_manual, a.device, a.started_at, a.focus_losses, a.away_ms, a.blocked_actions, a.fullscreen_exits, a.flagged
                 FROM attempts a JOIN users u ON u.id = a.student_id WHERE a.assignment_id = ?1
                   AND NOT EXISTS (SELECT 1 FROM guest_students gu WHERE gu.student_id = a.student_id AND gu.guest_no IS NOT ?2) -- чужие гости не видны
                 ORDER BY u.last_name, u.first_name, a.attempt_no LIMIT 2000",
            )?;
            let rows = st
                .query_map(params![id, me.guest], |r| {
                    Ok(AttemptRow {
                        id: r.get(0)?,
                        student: crate::text::short_name(&r.get::<_, String>(1)?, &r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?.as_deref()),
                        no: r.get(4)?,
                        status: r.get(5)?,
                        score: fmt_num(r.get(6)?),
                        pending: r.get(7)?,
                        device: r.get(8)?,
                        started: r.get(9)?,
                        focus: r.get(10)?,
                        away_s: r.get::<_, i64>(11)? / 1000,
                        blocked: r.get(12)?,
                        fs: r.get(13)?,
                        flagged: r.get(14)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok((test, t.title, gname, fmt_num(t.max_score), rows, author == me.id))
        })
        .await?;
    render(&AssignmentPage { c: ctx(&state, &auth, "/tests"), test_id, test_title, group, max, rows, is_author })
}

pub async fn list_handler(State(state): State<Arc<AppState>>, auth: Auth, Query(q): Query<ListQuery>) -> AppResult<Response> {
    if auth.user.role == Role::Student {
        return super::take::my_tests(state, auth).await;
    }
    list(state, auth, q).await
}
