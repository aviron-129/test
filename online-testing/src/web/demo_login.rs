//! Вход из списка на странице входа, без пароля. Только для демо.
//!
//! Включается `DEMO_LOGIN=1`. Без него списка нет, `POST /login/as` отвечает
//! 404, а уже открытые такие сессии не действуют (см. `auth::load_session`).
//! Администратора в списке нет, и войти под ним так нельзя.

use std::sync::Arc;

use axum::Form;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use rusqlite::OptionalExtension;
use serde::Deserialize;

use super::auth_pages::{ClientMeta, SignIn, signed_in};
use crate::AppState;
use crate::auth::Role;
use crate::error::{AppError, AppResult};
use crate::i18n::{Lang, pick};
use crate::text::full_name;

pub struct Person {
    pub id: i64,
    pub name: String,
}

pub struct Dept {
    id: i64,
    pub name: String,
    pub heads: Vec<Person>,
    pub teachers: Vec<Person>,
    pub students: Vec<Person>,
}

/// Кафедры с действующими пользователями. Пусто, если вход из списка выключен.
pub async fn people(state: &Arc<AppState>, lang: Lang) -> AppResult<Vec<Dept>> {
    if !state.cfg.demo_login {
        return Ok(Vec::new());
    }
    state
        .db
        .read(move |c| {
            let mut depts: Vec<Dept> = c
                .prepare_cached("SELECT id, name_ru, name_uz, name_en FROM departments ORDER BY name_ru")?
                .query_map([], |r| {
                    let (ru, uz, en): (String, Option<String>, Option<String>) = (r.get(1)?, r.get(2)?, r.get(3)?);
                    Ok(Dept {
                        id: r.get(0)?,
                        name: pick(lang, &ru, uz.as_deref(), en.as_deref()).into_owned(),
                        heads: Vec::new(),
                        teachers: Vec::new(),
                        students: Vec::new(),
                    })
                })?
                .collect::<Result<_, _>>()?;
            let mut st = c.prepare_cached(
                "SELECT id, department_id, role, last_name, first_name, middle_name FROM users
                 WHERE role <> 'admin' AND status = 'active' ORDER BY last_name, first_name, id",
            )?;
            let mut rows = st.query([])?;
            while let Some(r) = rows.next()? {
                let dept: i64 = r.get(1)?;
                let Some(d) = depts.iter_mut().find(|d| d.id == dept) else { continue };
                let list = match r.get::<_, Role>(2)? {
                    Role::Head => &mut d.heads,
                    Role::Teacher => &mut d.teachers,
                    Role::Student => &mut d.students,
                    Role::Admin => continue,
                };
                list.push(Person {
                    id: r.get(0)?,
                    name: full_name(&r.get::<_, String>(3)?, &r.get::<_, String>(4)?, r.get::<_, Option<String>>(5)?.as_deref()),
                });
            }
            depts.retain(|d| !(d.heads.is_empty() && d.teachers.is_empty() && d.students.is_empty()));
            Ok(depts)
        })
        .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AsForm {
    user: i64,
}

pub async fn submit(
    State(state): State<Arc<AppState>>,
    meta: ClientMeta,
    headers: HeaderMap,
    Form(f): Form<AsForm>,
) -> AppResult<Response> {
    if !state.cfg.demo_login {
        return Err(AppError::NotFound);
    }
    let sign_in = SignIn::new(&headers, meta, false);
    let (token, dept) = state
        .db
        .write(move |tx| {
            let dept: Option<i64> = tx
                .query_row(
                    "SELECT department_id FROM users WHERE id = ?1 AND role <> 'admin' AND status = 'active'",
                    [f.user],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or(AppError::NotFound)?;
            super::audit(tx, Some(f.user), "login_from_list", None, dept, None)?;
            Ok((sign_in.open(tx, f.user)?, dept))
        })
        .await?;
    tracing::info!(user_id = f.user, department_id = ?dept, "вход из списка");
    Ok(signed_in(&state, &token))
}
