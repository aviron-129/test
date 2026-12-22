//! Гостевой режим: вход без пароля, выбор роли, запрет на изменения.

use std::sync::Arc;

use askama::Template;
use axum::Form;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use rusqlite::params;
use serde::Deserialize;

use super::auth_pages::{ClientMeta, cookie_lang};
use super::{Ctx, back_to, ctx, render, safe_back};
use crate::auth::{Auth, MaybeAuth, Role, SESSION_COOKIE, cookie_value, guest_session_cookie, guest_token_hash_from};
use crate::error::{AppError, AppResult};
use crate::guest::{self, As};
use crate::i18n::{Tr, pick};
use crate::text::{full_name, short_name};
use crate::{AppState, Flash};

/// Запрос гостя: вход гостем или cookie гостя. Вход по паролю всегда идёт в
/// рабочую часть, иначе гость не смог бы войти под своим логином.
pub fn is_guest_request(req: &Request) -> bool {
    let path = req.uri().path();
    path == "/guest/enter"
        || (cookie_value(req.headers(), SESSION_COOKIE).is_some_and(|v| v.starts_with('g'))
            && path != "/healthz"
            && !(path == "/login" && req.method() == Method::POST))
}

/// Что гость может отправлять: смена роли и языка, выход и прохождение теста.
/// Всё остальное запрещено, новые формы тоже запрещены, пока их сюда не добавят.
fn allowed(path: &str) -> bool {
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    matches!(
        parts.as_slice(),
        ["guest", "enter" | "as"]
            | ["lang" | "logout"]
            | ["take", _, "start"]
            | ["attempt", _, "answer" | "heartbeat" | "submit" | "tex"]
    )
}

pub async fn read_only(State(state): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    if matches!(*req.method(), Method::GET | Method::HEAD) || allowed(path) {
        return next.run(req).await;
    }
    let h = req.headers();
    // Загрузки файлов идут из скрипта, он ждёт JSON с полем error.
    if path == "/bank/media" || path.ends_with("/photo") {
        let text = Tr::new(cookie_lang(h)).get("guest-readonly");
        return ([(header::CONTENT_TYPE, "application/json")], serde_json::json!({ "error": text }).to_string()).into_response();
    }
    if let Some(th) = guest_token_hash_from(h) {
        state.push_flash(&th, Flash::Error { key: "guest-readonly" });
    }
    back_to(&referer_path(h))
}

/// Страница, с которой отправили форму: путь из Referer этого же сайта.
fn referer_path(h: &HeaderMap) -> String {
    let get = |n| h.get(n).and_then(|v| v.to_str().ok());
    get(header::REFERER)
        .and_then(|r| r.split_once("://"))
        .and_then(|(_, rest)| rest.split_once('/'))
        .filter(|(host, _)| Some(*host) == get(header::HOST))
        .map(|(_, path)| format!("/{path}"))
        .unwrap_or_else(|| "/".into())
}

pub async fn enter(
    State(state): State<Arc<AppState>>,
    MaybeAuth(auth): MaybeAuth,
    meta: ClientMeta,
    headers: HeaderMap,
) -> AppResult<Response> {
    if !state.cfg.demo {
        return Err(AppError::NotFound);
    }
    if auth.is_some() {
        return Ok(Redirect::to("/guest").into_response());
    }
    let lang = cookie_lang(&headers);
    let ip = meta.ip.map(|i| i.to_string()).unwrap_or_default();
    let token = state.db.write(move |tx| guest::enter(tx, &ip, &meta.user_agent, lang)).await?;
    tracing::info!("вход гостем");
    Ok(([(header::SET_COOKIE, guest_session_cookie(&token, state.cfg.secure_cookies))], Redirect::to("/guest")).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AsForm {
    #[serde(rename = "_csrf")]
    csrf: String,
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    dept: Option<i64>,
    /// Конкретный руководитель или преподаватель вместо роли.
    #[serde(default)]
    user: Option<i64>,
    /// Куда перейти; по умолчанию на главную страницу роли.
    #[serde(default)]
    to: Option<String>,
}

pub async fn switch(State(state): State<Arc<AppState>>, auth: Auth, Form(f): Form<AsForm>) -> AppResult<Response> {
    let guest_no = auth.user.guest.ok_or(AppError::NotFound)?;
    auth.check_csrf(&f.csrf)?;
    let role = f.role.as_deref().map(|r| Role::parse(r).ok_or(AppError::BadRequest)).transpose()?;
    let th = auth.token_hash;
    state
        .db
        .write(move |tx| {
            let to = match (f.user, role) {
                (Some(id), None) => As::Staff(id),
                (None, Some(r)) => As::Role(r, f.dept.map_or_else(|| guest::department(tx, &th), Ok)?),
                _ => return Err(AppError::BadRequest),
            };
            guest::switch(tx, &th, guest_no, to)
        })
        .await?;
    Ok(Redirect::to(&safe_back(f.to.as_deref().unwrap_or("/"))).into_response())
}

pub struct Person {
    pub id: i64,
    pub name: String,
}

pub struct Dept {
    pub id: i64,
    pub name: String,
    pub heads: Vec<Person>,
    pub teachers: Vec<Person>,
}

pub struct TestRow {
    pub id: i64,
    pub title: String,
    pub subject: String,
    pub author_id: i64,
    pub author: String,
    pub dept_id: i64,
    pub dept: String,
    pub questions: i64,
    pub limit_min: Option<i64>,
    /// Назначение, по которому гость может пройти тест.
    pub take: Option<i64>,
}

#[derive(Template)]
#[template(path = "guest.html")]
struct GuestPage {
    c: Ctx,
    depts: Vec<Dept>,
    tests: Vec<TestRow>,
}

/// Начальная страница гостя: все кафедры, люди и тесты с переходом в нужную роль.
pub async fn page(State(state): State<Arc<AppState>>, auth: Auth) -> AppResult<Response> {
    if auth.user.guest.is_none() {
        return Err(AppError::NotFound);
    }
    let lang = auth.user.lang;
    let now = crate::now_ms();
    let (depts, tests) = state
        .db
        .read(move |c| {
            let name = |r: &rusqlite::Row<'_>, i: usize| -> rusqlite::Result<String> {
                Ok(pick(
                    lang,
                    &r.get::<_, String>(i)?,
                    r.get::<_, Option<String>>(i + 1)?.as_deref(),
                    r.get::<_, Option<String>>(i + 2)?.as_deref(),
                )
                .into_owned())
            };
            let mut depts: Vec<Dept> = c
                .prepare_cached("SELECT id, name_ru, name_uz, name_en FROM departments ORDER BY id")?
                .query_map([], |r| Ok(Dept { id: r.get(0)?, name: name(r, 1)?, heads: Vec::new(), teachers: Vec::new() }))?
                .collect::<Result<_, _>>()?;
            let mut st = c.prepare_cached(
                "SELECT department_id, role, id, last_name, first_name, middle_name FROM users
                 WHERE role IN ('head','teacher') ORDER BY last_name, first_name",
            )?;
            let people = st.query_map([], |r| {
                let n = full_name(&r.get::<_, String>(3)?, &r.get::<_, String>(4)?, r.get::<_, Option<String>>(5)?.as_deref());
                Ok((r.get::<_, i64>(0)?, r.get::<_, Role>(1)?, Person { id: r.get(2)?, name: n }))
            })?;
            for p in people {
                let (d, role, person) = p?;
                if let Some(d) = depts.iter_mut().find(|x| x.id == d) {
                    if role == Role::Head { d.heads.push(person) } else { d.teachers.push(person) }
                }
            }
            let mut st = c.prepare_cached(
                "SELECT t.id, t.title, s.name_ru, s.name_uz, s.name_en, d.name_ru, d.name_uz, d.name_en, t.department_id,
                        u.id, u.last_name, u.first_name, u.middle_name, t.time_limit_sec,
                        (SELECT sum(coalesce(i.pool_count, 1)) FROM test_items i WHERE i.test_id = t.id),
                        (SELECT a.id FROM assignments a WHERE a.test_id = t.id AND a.status = 'active'
                           AND a.group_id = (SELECT min(id) FROM groups g WHERE g.department_id = t.department_id)
                           AND coalesce(a.opens_at, 0) <= ?1 AND coalesce(a.closes_at, 9e15) > ?1)
                 FROM tests t JOIN subjects s ON s.id = t.subject_id JOIN departments d ON d.id = t.department_id
                 JOIN users u ON u.id = t.author_id
                 WHERE t.status = 'published' ORDER BY t.department_id, t.id",
            )?;
            let tests = st
                .query_map(params![now], |r| {
                    Ok(TestRow {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        subject: name(r, 2)?,
                        dept: name(r, 5)?,
                        dept_id: r.get(8)?,
                        author_id: r.get(9)?,
                        author: short_name(&r.get::<_, String>(10)?, &r.get::<_, String>(11)?, r.get::<_, Option<String>>(12)?.as_deref()),
                        limit_min: r.get::<_, Option<i64>>(13)?.map(|s| s / 60),
                        questions: r.get(14)?,
                        take: r.get(15)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok((depts, tests))
        })
        .await?;
    render(&GuestPage { c: ctx(&state, &auth, "/guest"), depts, tests })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_posts_are_allowed() {
        for p in ["/guest/as", "/lang", "/logout", "/take/5/start", "/attempt/5/answer", "/attempt/5/submit"] {
            assert!(allowed(p), "{p}");
        }
        for p in ["/password", "/groups", "/users/1/block", "/bank/new", "/attempt/5/photo", "/tests/1/publish", "/take/5", "/lang/x", "/"] {
            assert!(!allowed(p), "{p}");
        }
    }

    #[test]
    fn referer_from_other_site_is_ignored() {
        let h = |r: &str| {
            let mut h = HeaderMap::new();
            h.insert(header::HOST, "a.ru".parse().unwrap());
            h.insert(header::REFERER, r.parse().unwrap());
            referer_path(&h)
        };
        assert_eq!(h("https://a.ru/tests/1?x=2"), "/tests/1?x=2");
        assert_eq!(h("https://b.ru/tests/1"), "/");
        assert_eq!(h("мусор-не-адрес".escape_unicode().to_string().as_str()), "/");
    }
}
