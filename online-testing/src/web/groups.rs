//! Группы: создание, состав, новые студенты.

use std::sync::Arc;

use askama::Template;
use axum::Form;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Redirect, Response};
use rusqlite::OptionalExtension;
use serde::Deserialize;

use super::admin::{FioForm, person_cols};
use super::{Ctx, NewUser, PersonRow, audit, ctx, insert_user, render};
use crate::auth::{Auth, Role};
use crate::authz::{self, group_scope};
use crate::error::{AppError, AppResult};
use crate::security::{generate_password, hash_password};
use crate::text::{full_name, login_base, normalize_login, parse_fio, short_name};
use crate::{AppState, Flash, now_ms};

pub struct GroupItem {
    pub id: i64,
    pub name: String,
    pub owner: String,
    pub students: i64,
}

#[derive(Template)]
#[template(path = "groups.html")]
struct GroupsPage {
    c: Ctx,
    mine: Vec<GroupItem>,
    others: Vec<GroupItem>,
    can_create: bool,
}

pub async fn list(State(state): State<Arc<AppState>>, auth: Auth) -> AppResult<Response> {
    let me = auth.user.clone();
    if !matches!(me.role, Role::Teacher | Role::Head) {
        return Err(AppError::NotFound);
    }
    let (mine, others) = state
        .db
        .read(move |c| {
            let row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<GroupItem> {
                Ok(GroupItem {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    owner: short_name(&r.get::<_, String>(2)?, &r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?.as_deref()),
                    students: r.get(5)?,
                })
            };
            let mut st = c.prepare_cached(
                "SELECT g.id, g.name, o.last_name, o.first_name, o.middle_name,
                   (SELECT count(*) FROM listed_group_students gs WHERE gs.group_id = g.id)
                 FROM group_teachers gt JOIN groups g ON g.id = gt.group_id JOIN users o ON o.id = g.owner_id
                 WHERE gt.teacher_id = ?1 AND g.status = 'active' ORDER BY g.name",
            )?;
            let mine = st.query_map([me.id], row)?.collect::<Result<Vec<_>, _>>()?;
            // Руководитель видит и остальные группы своей кафедры.
            let others = if me.role == Role::Head {
                let mut st = c.prepare_cached(
                    "SELECT g.id, g.name, o.last_name, o.first_name, o.middle_name,
                       (SELECT count(*) FROM listed_group_students gs WHERE gs.group_id = g.id)
                     FROM groups g JOIN users o ON o.id = g.owner_id
                     WHERE g.department_id = ?1 AND g.status = 'active'
                       AND NOT EXISTS (SELECT 1 FROM group_teachers gt WHERE gt.group_id = g.id AND gt.teacher_id = ?2)
                     ORDER BY g.name",
                )?;
                st.query_map(rusqlite::params![me.department_id, me.id], row)?.collect::<Result<Vec<_>, _>>()?
            } else {
                Vec::new()
            };
            Ok((mine, others))
        })
        .await?;
    render(&GroupsPage {
        c: ctx(&state, &auth, "/groups"),
        mine,
        others,
        can_create: authz::can_create_group(&auth.user),
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NameForm {
    #[serde(rename = "_csrf")]
    csrf: String,
    name: String,
}

pub async fn create(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Form(f): Form<NameForm>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    if !authz::can_create_group(&auth.user) {
        return Err(AppError::NotFound);
    }
    let name = f.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if !(1..=64).contains(&name.chars().count()) {
        state.push_flash(
            &auth.token_hash,
            Flash::Error {
                key: "err-group-name",
            },
        );
        return Ok(Redirect::to("/groups").into_response());
    }
    let me = auth.user.clone();
    let dept = me
        .department_id
        .ok_or_else(|| AppError::internal("у преподавателя нет кафедры"))?;
    let id = state
        .db
        .write(move |tx| {
            let taken: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM groups WHERE owner_id = ?1 AND name = ?2)",
                rusqlite::params![me.id, name],
                |r| r.get(0),
            )?;
            if taken {
                return Ok(None);
            }
            let now = now_ms();
            tx.execute(
                "INSERT INTO groups (name, owner_id, department_id, created_at) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![name, me.id, dept, now],
            )?;
            let id = tx.last_insert_rowid();
            // Владелец тоже в group_teachers: одна проверка «преподаватель группы».
            tx.execute(
                "INSERT INTO group_teachers (group_id, teacher_id, added_at) VALUES (?1, ?2, ?3)",
                rusqlite::params![id, me.id, now],
            )?;
            audit(tx, Some(me.id), "group_create", None, Some(dept), Some(serde_json::json!({ "group_id": id, "group": name })))?;
            Ok(Some(id))
        })
        .await?;
    match id {
        Some(id) => Ok(Redirect::to(&format!("/groups/{id}")).into_response()),
        None => {
            state.push_flash(
                &auth.token_hash,
                Flash::Error {
                    key: "err-group-taken",
                },
            );
            Ok(Redirect::to("/groups").into_response())
        }
    }
}

#[derive(Template)]
#[template(path = "group.html")]
struct GroupPage {
    c: Ctx,
    id: i64,
    name: String,
    teachers: Vec<(String, String, bool)>,
    students: Vec<PersonRow>,
    can_add_teachers: bool,
}

pub async fn page(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let me = auth.user.clone();
    let c = ctx(&state, &auth, &format!("/groups/{id}"));
    let t = c.t;
    let (g, teachers, students) = state
        .db
        .read(move |c| {
            let g = group_scope(c, &me, id)?;
            let mut st = c.prepare_cached(
                "SELECT u.last_name, u.first_name, u.middle_name, u.login, u.id
                 FROM group_teachers gt JOIN users u ON u.id = gt.teacher_id
                 WHERE gt.group_id = ?1 ORDER BY u.last_name, u.first_name",
            )?;
            let teachers = st
                .query_map([id], |r| {
                    Ok((
                        full_name(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?.as_deref()),
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)? == g.owner_id,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let mut st = c.prepare_cached(
                "SELECT u.id, u.last_name, u.first_name, u.middle_name, u.login, u.last_login_at, u.status
                 FROM listed_group_students gs JOIN users u ON u.id = gs.student_id
                 WHERE gs.group_id = ?1 ORDER BY u.last_name, u.first_name",
            )?;
            let students = st
                .query_map([id], person_cols)?
                .map(|r| {
                    r.map(|(id, name, login, last, active)| PersonRow {
                        can_manage: true, // доступ к группе даёт право управлять её студентами (01-tz.md, 3.2)
                        id,
                        name,
                        login,
                        role_label: t.get("role-student"),
                        place: String::new(),
                        last_login: last,
                        active,
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok((g, teachers, students))
        })
        .await?;
    render(&GroupPage {
        c,
        id: g.id,
        name: g.name,
        teachers,
        students,
        can_add_teachers: g.can_add_teachers,
    })
}

fn to_group(id: i64) -> Response {
    Redirect::to(&format!("/groups/{id}")).into_response()
}

pub async fn create_student(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
    Form(f): Form<FioForm>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let me = auth.user.clone();
    let g = state.db.read(move |c| group_scope(c, &me, id)).await?;
    let Some(fio) = parse_fio(&f.fio) else {
        state.push_flash(&auth.token_hash, Flash::Error { key: "err-fio" });
        return Ok(to_group(id));
    };
    let password = generate_password();
    let hash = hash_password(password.clone()).await?;
    let me = auth.user.clone();
    let name = full_name(&fio.last, &fio.first, fio.middle.as_deref());
    let login = state
        .db
        .write(move |tx| {
            let g = group_scope(tx, &me, g.id)?;
            let (sid, login) = insert_user(
                tx,
                NewUser {
                    role: Role::Student,
                    department_id: Some(g.department_id),
                    login_base: login_base(&fio, Some(&g.name)),
                    fio: &fio,
                    password_hash: hash,
                    created_by: me.id,
                },
            )?;
            tx.execute(
                "INSERT INTO group_students (group_id, student_id, added_at) VALUES (?1, ?2, ?3)",
                rusqlite::params![g.id, sid, now_ms()],
            )?;
            audit(
                tx,
                Some(me.id),
                "group_member_add",
                Some(sid),
                Some(g.department_id),
                Some(serde_json::json!({ "group_id": g.id, "group": g.name })),
            )?;
            Ok(login)
        })
        .await?;
    state.push_flash(
        &auth.token_hash,
        Flash::NewPassword {
            name,
            login,
            password,
        },
    );
    Ok(to_group(id))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginForm {
    #[serde(rename = "_csrf")]
    csrf: String,
    login: String,
}

/// Добавить в группу уже существующего пользователя по точному логину.
/// Ищем только на кафедре группы: чужие кафедры так не перебрать.
async fn add_member(
    state: Arc<AppState>,
    auth: Auth,
    id: i64,
    f: LoginForm,
    teacher: bool,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let me = auth.user.clone();
    let login = normalize_login(&f.login);
    let result = state
        .db
        .write(move |tx| {
            let g = group_scope(tx, &me, id)?;
            if teacher && !g.can_add_teachers {
                return Err(AppError::NotFound);
            }
            let roles = if teacher { "('teacher','head')" } else { "('student')" };
            let found: Option<(i64, String, String, Option<String>)> = tx
                .query_row(
                    &format!(
                        "SELECT id, last_name, first_name, middle_name FROM users
                         WHERE login = ?1 AND department_id = ?2 AND role IN {roles} AND status = 'active'"
                    ),
                    rusqlite::params![login, g.department_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;
            let Some((uid, last, first, middle)) = found else { return Ok(Err(())) };
            let table = if teacher { "group_teachers (group_id, teacher_id" } else { "group_students (group_id, student_id" };
            let n = tx.execute(
                &format!("INSERT OR IGNORE INTO {table}, added_at) VALUES (?1, ?2, ?3)"),
                rusqlite::params![g.id, uid, now_ms()],
            )?;
            if n == 1 {
                audit(
                    tx,
                    Some(me.id),
                    "group_member_add",
                    Some(uid),
                    Some(g.department_id),
                    Some(serde_json::json!({ "group_id": g.id, "group": g.name })),
                )?;
            }
            Ok(Ok(full_name(&last, &first, middle.as_deref())))
        })
        .await?;
    match result {
        Ok(name) => state.push_flash(
            &auth.token_hash,
            Flash::Notice {
                key: "member-added",
                arg: Some(name),
            },
        ),
        Err(()) => state.push_flash(
            &auth.token_hash,
            Flash::Error {
                key: if teacher {
                    "err-teacher-not-found"
                } else {
                    "err-student-not-found"
                },
            },
        ),
    }
    Ok(to_group(id))
}

pub async fn add_student(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
    Form(f): Form<LoginForm>,
) -> AppResult<Response> {
    add_member(state, auth, id, f, false).await
}

pub async fn add_teacher(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
    Form(f): Form<LoginForm>,
) -> AppResult<Response> {
    add_member(state, auth, id, f, true).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CsrfForm {
    #[serde(rename = "_csrf")]
    csrf: String,
}

pub async fn remove_student(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path((id, uid)): Path<(i64, i64)>,
    Form(f): Form<CsrfForm>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let me = auth.user.clone();
    let name = state
        .db
        .write(move |tx| {
            let g = group_scope(tx, &me, id)?;
            let Some(t) = authz::load_target(tx, uid)? else {
                return Err(AppError::NotFound);
            };
            let n = tx.execute(
                "DELETE FROM group_students WHERE group_id = ?1 AND student_id = ?2",
                rusqlite::params![g.id, uid],
            )?;
            if n == 0 {
                return Err(AppError::NotFound);
            }
            audit(
                tx,
                Some(me.id),
                "group_member_remove",
                Some(uid),
                Some(g.department_id),
                Some(serde_json::json!({ "group_id": g.id, "group": g.name })),
            )?;
            Ok(t.full_name())
        })
        .await?;
    state.push_flash(
        &auth.token_hash,
        Flash::Notice {
            key: "member-removed",
            arg: Some(name),
        },
    );
    Ok(to_group(id))
}
