//! Предметы и темы кафедры.

use std::sync::Arc;

use askama::Template;
use axum::Form;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Redirect, Response};
use rusqlite::OptionalExtension;
use serde::Deserialize;

use super::admin::{opt, valid_name};
use super::{Ctx, ctx, department_name, render};
use crate::auth::{Auth, Role};
use crate::authz::{self, SubjectRights, subject_scope};
use crate::error::{AppError, AppResult};
use crate::i18n::pick;
use crate::{AppState, Flash, now_ms};

/// Раздел «Предметы» в шапке: у руководителя и преподавателя своя кафедра.
pub async fn mine(auth: Auth) -> AppResult<Response> {
    match (auth.user.role, auth.user.department_id) {
        (Role::Head | Role::Teacher, Some(d)) => {
            Ok(Redirect::to(&format!("/departments/{d}/subjects")).into_response())
        }
        (Role::Admin, _) => Ok(Redirect::to("/admin").into_response()),
        _ => Err(AppError::NotFound),
    }
}

pub struct SubjectItem {
    pub id: i64,
    pub name: String,
    pub topics: i64,
    pub archived: bool,
}

#[derive(Template)]
#[template(path = "subjects.html")]
struct SubjectsPage {
    c: Ctx,
    dept_id: i64,
    dept_name: String,
    active: Vec<SubjectItem>,
    archived: Vec<SubjectItem>,
    rights: SubjectRights,
    is_admin: bool,
}

pub async fn list(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(dept): Path<i64>,
) -> AppResult<Response> {
    let rights = authz::subject_rights(&auth.user, dept).ok_or(AppError::NotFound)?;
    let lang = auth.user.lang;
    let (dept_name, items) = state
        .db
        .read(move |c| {
            let name = department_name(c, dept, lang)?.ok_or(AppError::NotFound)?;
            let mut st = c.prepare_cached(
                "SELECT s.id, s.name_ru, s.name_uz, s.name_en, s.status,
                   (SELECT count(*) FROM topics t WHERE t.subject_id = s.id)
                 FROM subjects s WHERE s.department_id = ?1 ORDER BY s.name_ru",
            )?;
            let items = st
                .query_map([dept], |r| {
                    let (ru, uz, en): (String, Option<String>, Option<String>) = (r.get(1)?, r.get(2)?, r.get(3)?);
                    Ok(SubjectItem {
                        id: r.get(0)?,
                        name: pick(lang, &ru, uz.as_deref(), en.as_deref()).into_owned(),
                        archived: r.get::<_, String>(4)? == "archived",
                        topics: r.get(5)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok((name, items))
        })
        .await?;
    let (archived, active): (Vec<_>, Vec<_>) = items.into_iter().partition(|s| s.archived);
    render(&SubjectsPage {
        c: ctx(&state, &auth, &format!("/departments/{dept}/subjects")),
        dept_id: dept,
        dept_name,
        active,
        archived,
        rights,
        is_admin: auth.user.role == Role::Admin,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamesForm {
    #[serde(rename = "_csrf")]
    csrf: String,
    name_ru: String,
    #[serde(default)]
    name_uz: String,
    #[serde(default)]
    name_en: String,
}

impl NamesForm {
    fn valid(&self) -> bool {
        valid_name(&self.name_ru)
            && [&self.name_uz, &self.name_en]
                .iter()
                .all(|n| n.trim().is_empty() || valid_name(n))
    }
    fn values(&self) -> (String, Option<String>, Option<String>) {
        (squash(&self.name_ru), opt(&squash(&self.name_uz)), opt(&squash(&self.name_en)))
    }
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn flash_err(state: &AppState, auth: &Auth, key: &'static str) {
    state.push_flash(&auth.token_hash, Flash::Error { key });
}

fn flash_ok(state: &AppState, auth: &Auth, key: &'static str, arg: Option<String>) {
    state.push_flash(&auth.token_hash, Flash::Notice { key, arg });
}

/// Название уже занято на кафедре (без учёта регистра).
fn name_taken(c: &rusqlite::Connection, dept: i64, name: &str, except: i64) -> AppResult<bool> {
    Ok(c.query_row(
        "SELECT EXISTS (SELECT 1 FROM subjects WHERE department_id = ?1 AND ulower(name_ru) = ulower(?2) AND id <> ?3)",
        rusqlite::params![dept, name, except],
        |r| r.get(0),
    )?)
}

pub async fn create(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(dept): Path<i64>,
    Form(f): Form<NamesForm>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let rights = authz::subject_rights(&auth.user, dept).ok_or(AppError::NotFound)?;
    if !rights.edit {
        return Err(AppError::NotFound);
    }
    let back = format!("/departments/{dept}/subjects");
    if !f.valid() {
        flash_err(&state, &auth, "err-subject-name");
        return Ok(Redirect::to(&back).into_response());
    }
    let (ru, uz, en) = f.values();
    let shown = ru.clone();
    let id = state
        .db
        .write(move |tx| {
            let exists: bool = tx.query_row("SELECT EXISTS (SELECT 1 FROM departments WHERE id = ?1)", [dept], |r| r.get(0))?;
            if !exists {
                return Err(AppError::NotFound);
            }
            if name_taken(tx, dept, &ru, 0)? {
                return Ok(None);
            }
            tx.execute(
                "INSERT INTO subjects (department_id, name_ru, name_uz, name_en, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![dept, ru, uz, en, now_ms()],
            )?;
            Ok(Some(tx.last_insert_rowid()))
        })
        .await?;
    match id {
        Some(id) => {
            flash_ok(&state, &auth, "subject-created", Some(shown));
            Ok(Redirect::to(&format!("/subjects/{id}")).into_response())
        }
        None => {
            flash_err(&state, &auth, "err-subject-taken");
            Ok(Redirect::to(&back).into_response())
        }
    }
}

pub struct TopicItem {
    pub id: i64,
    pub name: String,
}

#[derive(Template)]
#[template(path = "subject.html")]
struct SubjectPage {
    c: Ctx,
    s: authz::SubjectScope,
    name: String,
    dept_name: String,
    topics: Vec<TopicItem>,
}

impl SubjectPage {
    fn uz(&self) -> &str {
        self.s.name_uz.as_deref().unwrap_or("")
    }
    fn en(&self) -> &str {
        self.s.name_en.as_deref().unwrap_or("")
    }
}

pub async fn page(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let me = auth.user.clone();
    let lang = me.lang;
    let (s, dept_name, topics) = state
        .db
        .read(move |c| {
            let s = subject_scope(c, &me, id)?;
            let dept_name = department_name(c, s.department_id, lang)?.unwrap_or_default();
            let mut st = c.prepare_cached("SELECT id, name FROM topics WHERE subject_id = ?1 ORDER BY position, id")?;
            let topics = st
                .query_map([id], |r| Ok(TopicItem { id: r.get(0)?, name: r.get(1)? }))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok((s, dept_name, topics))
        })
        .await?;
    let name = pick(lang, &s.name_ru, s.name_uz.as_deref(), s.name_en.as_deref()).into_owned();
    render(&SubjectPage {
        c: ctx(&state, &auth, &format!("/departments/{}/subjects", s.department_id)),
        s,
        name,
        dept_name,
        topics,
    })
}

fn to_subject(id: i64) -> Response {
    Redirect::to(&format!("/subjects/{id}")).into_response()
}

pub async fn update(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
    Form(f): Form<NamesForm>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    if !f.valid() {
        // Права проверяются до сообщения: чужой предмет должен дать 404, а не подсказку.
        let me = auth.user.clone();
        state.db.read(move |c| subject_scope(c, &me, id)).await?;
        flash_err(&state, &auth, "err-subject-name");
        return Ok(to_subject(id));
    }
    let (ru, uz, en) = f.values();
    let me = auth.user.clone();
    let ok = state
        .db
        .write(move |tx| {
            let s = subject_scope(tx, &me, id)?;
            if !s.rights.edit {
                return Err(AppError::NotFound);
            }
            if name_taken(tx, s.department_id, &ru, id)? {
                return Ok(false);
            }
            tx.execute(
                "UPDATE subjects SET name_ru = ?1, name_uz = ?2, name_en = ?3 WHERE id = ?4",
                rusqlite::params![ru, uz, en, id],
            )?;
            Ok(true)
        })
        .await?;
    if ok {
        flash_ok(&state, &auth, "saved", None);
    } else {
        flash_err(&state, &auth, "err-subject-taken");
    }
    Ok(to_subject(id))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CsrfForm {
    #[serde(rename = "_csrf")]
    csrf: String,
}

async fn set_status(state: Arc<AppState>, auth: Auth, id: i64, csrf: &str, archived: bool) -> AppResult<Response> {
    auth.check_csrf(csrf)?;
    let me = auth.user.clone();
    state
        .db
        .write(move |tx| {
            let s = subject_scope(tx, &me, id)?;
            if !s.rights.edit {
                return Err(AppError::NotFound);
            }
            tx.execute(
                "UPDATE subjects SET status = ?1 WHERE id = ?2",
                rusqlite::params![if archived { "archived" } else { "active" }, id],
            )?;
            Ok(())
        })
        .await?;
    flash_ok(&state, &auth, if archived { "subject-archived" } else { "subject-restored" }, None);
    Ok(to_subject(id))
}

pub async fn archive(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
    Form(f): Form<CsrfForm>,
) -> AppResult<Response> {
    set_status(state, auth, id, &f.csrf, true).await
}

pub async fn restore(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
    Form(f): Form<CsrfForm>,
) -> AppResult<Response> {
    set_status(state, auth, id, &f.csrf, false).await
}

// ---------------------------------------------------------------------------
// Темы
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopicForm {
    #[serde(rename = "_csrf")]
    csrf: String,
    name: String,
}

fn topic_name(s: &str) -> Option<String> {
    let s = squash(s);
    valid_name(&s).then_some(s)
}

pub async fn add_topic(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
    Form(f): Form<TopicForm>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let me = auth.user.clone();
    let name = topic_name(&f.name);
    let result = state
        .db
        .write(move |tx| {
            let s = subject_scope(tx, &me, id)?;
            if !s.rights.edit_topics {
                return Err(AppError::NotFound);
            }
            let Some(name) = name else { return Ok(Err("err-topic-name")) };
            let taken: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM topics WHERE subject_id = ?1 AND ulower(name) = ulower(?2))",
                rusqlite::params![id, name],
                |r| r.get(0),
            )?;
            if taken {
                return Ok(Err("err-topic-taken"));
            }
            tx.execute(
                "INSERT INTO topics (subject_id, name, position)
                 VALUES (?1, ?2, (SELECT coalesce(max(position), 0) + 1 FROM topics WHERE subject_id = ?1))",
                rusqlite::params![id, name],
            )?;
            Ok(Ok(()))
        })
        .await?;
    if let Err(key) = result {
        flash_err(&state, &auth, key);
    }
    Ok(to_subject(id))
}

/// Тема и её предмет, если `actor` может менять темы этого предмета.
fn topic_scope(c: &rusqlite::Connection, actor: &crate::auth::User, topic: i64) -> AppResult<(i64, i64)> {
    let (subject, position): (i64, i64) = c
        .query_row("SELECT subject_id, position FROM topics WHERE id = ?1", [topic], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or(AppError::NotFound)?;
    let s = subject_scope(c, actor, subject)?;
    if !s.rights.edit_topics {
        return Err(AppError::NotFound);
    }
    Ok((subject, position))
}

pub async fn rename_topic(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(tid): Path<i64>,
    Form(f): Form<TopicForm>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let me = auth.user.clone();
    let name = topic_name(&f.name);
    let (subject, result) = state
        .db
        .write(move |tx| {
            let (subject, _) = topic_scope(tx, &me, tid)?;
            let Some(name) = name else { return Ok((subject, Err("err-topic-name"))) };
            let taken: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM topics WHERE subject_id = ?1 AND ulower(name) = ulower(?2) AND id <> ?3)",
                rusqlite::params![subject, name, tid],
                |r| r.get(0),
            )?;
            if taken {
                return Ok((subject, Err("err-topic-taken")));
            }
            tx.execute("UPDATE topics SET name = ?1 WHERE id = ?2", rusqlite::params![name, tid])?;
            Ok((subject, Ok(())))
        })
        .await?;
    match result {
        Ok(()) => flash_ok(&state, &auth, "saved", None),
        Err(key) => flash_err(&state, &auth, key),
    }
    Ok(to_subject(subject))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveForm {
    #[serde(rename = "_csrf")]
    csrf: String,
    dir: String,
}

/// Сдвиг темы на одно место вверх или вниз: обмен позициями с соседом.
pub async fn move_topic(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(tid): Path<i64>,
    Form(f): Form<MoveForm>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let up = match f.dir.as_str() {
        "up" => true,
        "down" => false,
        _ => return Err(AppError::BadRequest),
    };
    let me = auth.user.clone();
    let subject = state
        .db
        .write(move |tx| {
            let (subject, _) = topic_scope(tx, &me, tid)?;
            // Позиции могут совпадать у старых записей: сначала нумеруем подряд.
            let ids: Vec<i64> = tx
                .prepare("SELECT id FROM topics WHERE subject_id = ?1 ORDER BY position, id")?
                .query_map([subject], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            let Some(i) = ids.iter().position(|&x| x == tid) else { return Err(AppError::NotFound) };
            let j = if up { i.checked_sub(1) } else { (i + 1 < ids.len()).then_some(i + 1) };
            let mut order = ids.clone();
            if let Some(j) = j {
                order.swap(i, j);
            }
            let mut st = tx.prepare("UPDATE topics SET position = ?1 WHERE id = ?2")?;
            for (pos, id) in order.iter().enumerate() {
                st.execute(rusqlite::params![pos as i64 + 1, id])?;
            }
            Ok(subject)
        })
        .await?;
    Ok(to_subject(subject))
}

pub async fn delete_topic(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(tid): Path<i64>,
    Form(f): Form<CsrfForm>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let me = auth.user.clone();
    let (subject, name) = state
        .db
        .write(move |tx| {
            let (subject, _) = topic_scope(tx, &me, tid)?;
            let name: String = tx.query_row("SELECT name FROM topics WHERE id = ?1", [tid], |r| r.get(0))?;
            // Когда появятся вопросы, база не даст удалить тему с вопросами (ON DELETE RESTRICT).
            tx.execute("DELETE FROM topics WHERE id = ?1", [tid])?;
            Ok((subject, name))
        })
        .await?;
    flash_ok(&state, &auth, "topic-deleted", Some(name));
    Ok(to_subject(subject))
}
