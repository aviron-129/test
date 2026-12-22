//! Страница гостя: кафедры и их преподаватели без входа в систему.
//!
//! У гостя нет ни сессии, ни роли, поэтому остальные страницы для него закрыты
//! так же, как для любого, кто не вошёл.

use std::sync::Arc;

use askama::Template;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Redirect, Response};

use super::auth_pages::cookie_lang;
use super::{Ctx, anon_ctx, render};
use crate::AppState;
use crate::auth::{MaybeAuth, Role};
use crate::error::{AppError, AppResult};
use crate::i18n::pick;
use crate::text::full_name;

struct Dept {
    id: i64,
    name: String,
    heads: Vec<String>,
    teachers: Vec<String>,
}

#[derive(Template)]
#[template(path = "guest.html")]
struct GuestPage {
    c: Ctx,
    depts: Vec<Dept>,
}

pub async fn page(State(state): State<Arc<AppState>>, MaybeAuth(auth): MaybeAuth, headers: HeaderMap) -> AppResult<Response> {
    if !state.cfg.guest_page {
        return Err(AppError::NotFound);
    }
    if auth.is_some() {
        return Ok(Redirect::to("/").into_response());
    }
    let lang = cookie_lang(&headers);
    let depts = state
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
                    })
                })?
                .collect::<Result<_, _>>()?;
            // Страница открыта всем: только ФИО и должность. Логины, время входа,
            // студентов и администраторов сюда не добавлять.
            let mut st = c.prepare_cached(
                "SELECT department_id, role, last_name, first_name, middle_name FROM users
                 WHERE role IN ('head','teacher') AND status = 'active' ORDER BY last_name, first_name",
            )?;
            let people = st.query_map([], |r| {
                let name = full_name(&r.get::<_, String>(2)?, &r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?.as_deref());
                Ok((r.get::<_, i64>(0)?, r.get::<_, Role>(1)?, name))
            })?;
            for p in people {
                let (dept, role, name) = p?;
                if let Some(d) = depts.iter_mut().find(|d| d.id == dept) {
                    if role == Role::Head { d.heads.push(name) } else { d.teachers.push(name) }
                }
            }
            Ok(depts)
        })
        .await?;
    render(&GuestPage { c: anon_ctx(&state, lang), depts })
}
