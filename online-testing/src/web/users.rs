//! Поиск людей в своей области, сброс пароля, блокировка.

use std::sync::Arc;

use askama::Template;
use axum::Form;
use axum::extract::{Path, Query, State};
use axum::response::Response;
use serde::Deserialize;

use super::{Ctx, PersonRow, audit, back_to, ctx, render};
use crate::auth::{Auth, Role};
use crate::authz::manageable_user;
use crate::error::{AppError, AppResult};
use crate::i18n::pick;
use crate::security::{generate_password, hash_password};
use crate::{AppState, Flash, now_ms};

const PAGE: i64 = 50;

#[derive(Deserialize, Default)]
pub struct ListQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    role: String,
    #[serde(default)]
    after: Option<i64>,
}

pub struct RoleFilter {
    pub code: &'static str,
    pub label: String,
    pub on: bool,
}

#[derive(Template)]
#[template(path = "users.html")]
struct UsersPage {
    c: Ctx,
    q: String,
    role: String,
    filters: Vec<RoleFilter>,
    rows: Vec<PersonRow>,
    next: Option<i64>,
    title: String,
}

pub async fn list(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Query(q): Query<ListQuery>,
) -> AppResult<Response> {
    let me = auth.user.clone();
    // Какие роли пользователь вообще видит в этом списке.
    let visible: &[Role] = match me.role {
        Role::Admin => &[Role::Admin, Role::Head, Role::Teacher, Role::Student],
        Role::Head => &[Role::Teacher, Role::Student],
        Role::Teacher => &[Role::Student],
        Role::Student => return Err(AppError::NotFound),
    };
    let role = Role::parse(&q.role).filter(|r| visible.contains(r));
    let needle = q.q.trim().to_lowercase();
    let needle = (!needle.is_empty()).then(|| format!("%{}%", needle.replace(['%', '_'], "")));
    let after = q.after.unwrap_or(0);
    let c = ctx(&state, &auth, "/users");
    let t = c.t;
    let lang = me.lang;
    let (rows, next) = state
        .db
        .read(move |c| {
            // Область видимости задаётся здесь, в запросе, а не фильтром после выборки.
            let scope = match me.role {
                Role::Admin => "1 = 1",
                Role::Head => "u.department_id = ?5 AND u.role IN ('teacher','student')",
                Role::Teacher => {
                    "u.role = 'student' AND EXISTS (
                       SELECT 1 FROM group_students gs
                       JOIN group_teachers gt ON gt.group_id = gs.group_id
                       JOIN groups g ON g.id = gs.group_id
                       WHERE gs.student_id = u.id AND gt.teacher_id = ?6 AND g.status = 'active')"
                }
                Role::Student => "0 = 1",
            };
            let sql = format!(
                "SELECT u.id, u.last_name, u.first_name, u.middle_name, u.login, u.last_login_at, u.status, u.role,
                        d.name_ru, d.name_uz, d.name_en,
                        (SELECT group_concat(name, ', ') FROM (
                           SELECT g.name FROM group_students gs JOIN groups g ON g.id = gs.group_id
                           WHERE gs.student_id = u.id AND g.status = 'active' ORDER BY g.name LIMIT 5))
                 FROM users u LEFT JOIN departments d ON d.id = u.department_id
                 WHERE {scope}
                   AND u.id > ?1
                   AND u.id NOT IN (SELECT student_id FROM guest_students)
                   AND (?2 IS NULL OR u.role = ?2)
                   AND (?3 IS NULL OR ulower(u.last_name || ' ' || u.first_name || ' ' || coalesce(u.middle_name, '')) LIKE ?3
                        OR u.login LIKE ?3)
                   AND ?6 = ?6 -- все шесть параметров есть в запросе при любой области
                 ORDER BY u.id LIMIT ?4"
            );
            let mut st = c.prepare_cached(&sql)?;
            let mut rows = Vec::new();
            let params = rusqlite::params![after, role.map(|r| r.as_str()), needle, PAGE + 1, me.department_id, me.id];
            let mut it = st.query(params)?;
            while let Some(r) = it.next()? {
                let (id, name, login, last, active) = super::admin::person_cols(r)?;
                let role: Role = r.get(7)?;
                let dept = match r.get::<_, Option<String>>(8)? {
                    Some(ru) => pick(lang, &ru, r.get::<_, Option<String>>(9)?.as_deref(), r.get::<_, Option<String>>(10)?.as_deref())
                        .into_owned(),
                    None => String::new(),
                };
                let groups: Option<String> = r.get(11)?;
                let place = match (role, groups) {
                    (Role::Student, Some(g)) if me.role != Role::Admin => g,
                    (Role::Student, Some(g)) => format!("{dept} · {g}"),
                    _ => dept,
                };
                rows.push(PersonRow {
                    // Всё, что попало в область, этим пользователем управляется, кроме себя.
                    can_manage: id != me.id,
                    id,
                    name,
                    login,
                    role_label: t.get(&format!("role-{}", role.as_str())),
                    place,
                    last_login: last,
                    active,
                });
            }
            let next = if rows.len() as i64 > PAGE {
                rows.pop();
                rows.last().map(|r| r.id)
            } else {
                None
            };
            Ok((rows, next))
        })
        .await?;
    let mut filters = vec![RoleFilter {
        code: "",
        label: t.get("filter-all"),
        on: role.is_none(),
    }];
    if visible.len() > 1 {
        for r in visible {
            filters.push(RoleFilter {
                code: r.as_str(),
                label: t.get(&format!("roles-{}", r.as_str())),
                on: role == Some(*r),
            });
        }
    } else {
        filters.clear();
    }
    let title = t.get(match auth.user.role {
        Role::Teacher => "users-title-teacher",
        Role::Head => "users-title-head",
        _ => "users-title-admin",
    });
    render(&UsersPage {
        c,
        q: q.q.trim().to_owned(),
        role: role.map(|r| r.as_str().to_owned()).unwrap_or_default(),
        filters,
        rows,
        next,
        title,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionForm {
    #[serde(rename = "_csrf")]
    csrf: String,
    #[serde(default)]
    back: String,
}

pub async fn reset_password(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
    Form(f): Form<ActionForm>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let actor = auth.user.clone();
    let target = state
        .db
        .read(move |c| manageable_user(c, &actor, id))
        .await?;
    let password = generate_password();
    let hash = hash_password(password.clone()).await?;
    let actor = auth.user.clone();
    let t2 = target.clone();
    state
        .db
        .write(move |tx| {
            // Права проверяются ещё раз внутри транзакции записи: между чтением и записью
            // пользователя могли убрать из группы.
            let t = manageable_user(tx, &actor, t2.id)?;
            tx.execute(
                "UPDATE users SET password_hash = ?1, must_change_password = 1, password_changed_at = ?2 WHERE id = ?3",
                rusqlite::params![hash, now_ms(), t.id],
            )?;
            tx.execute("DELETE FROM sessions WHERE user_id = ?1", [t.id])?;
            audit(tx, Some(actor.id), "password_reset", Some(t.id), t.department_id, None)
        })
        .await?;
    tracing::info!(actor = auth.user.id, target = target.id, "пароль сброшен");
    state.push_flash(
        &auth.token_hash,
        Flash::NewPassword {
            name: target.full_name(),
            login: target.login.clone(),
            password,
        },
    );
    Ok(back_to(&f.back))
}

async fn set_status(
    state: Arc<AppState>,
    auth: Auth,
    id: i64,
    f: ActionForm,
    block: bool,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let actor = auth.user.clone();
    let name = state
        .db
        .write(move |tx| {
            let t = manageable_user(tx, &actor, id)?;
            let (status, action) = if block {
                ("blocked", "user_block")
            } else {
                ("active", "user_unblock")
            };
            tx.execute(
                "UPDATE users SET status = ?1 WHERE id = ?2",
                rusqlite::params![status, t.id],
            )?;
            if block {
                tx.execute("DELETE FROM sessions WHERE user_id = ?1", [t.id])?;
            }
            audit(
                tx,
                Some(actor.id),
                action,
                Some(t.id),
                t.department_id,
                None,
            )?;
            Ok(t.full_name())
        })
        .await?;
    let key = if block {
        "user-blocked"
    } else {
        "user-unblocked"
    };
    state.push_flash(
        &auth.token_hash,
        Flash::Notice {
            key,
            arg: Some(name),
        },
    );
    Ok(back_to(&f.back))
}

pub async fn block(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
    Form(f): Form<ActionForm>,
) -> AppResult<Response> {
    set_status(state, auth, id, f, true).await
}

pub async fn unblock(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
    Form(f): Form<ActionForm>,
) -> AppResult<Response> {
    set_status(state, auth, id, f, false).await
}
