//! Вход, выход, смена пароля, профиль, язык.

use std::sync::Arc;

use askama::Template;
use axum::Form;
use axum::extract::State;
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use rusqlite::OptionalExtension;
use serde::Deserialize;

use super::{Ctx, anon_ctx, back_to, ctx, demo_login, render};
use crate::auth::{
    Auth, LANG_COOKIE, LimitCheck, MaybeAuth, clear_session_cookie, cookie_value, create_session,
    lang_cookie, session_cookie,
};
use crate::error::{AppError, AppResult};
use crate::i18n::Lang;
use crate::security::{hash_password, password_problem, verify_password};
use crate::{AppState, Flash, now_ms};

pub(super) fn cookie_lang(headers: &HeaderMap) -> Lang {
    cookie_value(headers, LANG_COOKIE)
        .and_then(Lang::parse)
        .unwrap_or(Lang::Ru)
}

#[derive(Template)]
#[template(path = "login.html")]
struct LoginPage {
    c: Ctx,
    guest: bool,
    people: Vec<demo_login::Dept>,
    login: String,
    error: Option<String>,
}

pub async fn login_page(
    State(state): State<Arc<AppState>>,
    MaybeAuth(auth): MaybeAuth,
    headers: HeaderMap,
) -> AppResult<Response> {
    if auth.is_some() {
        return Ok(Redirect::to("/").into_response());
    }
    let lang = cookie_lang(&headers);
    render(&LoginPage {
        guest: state.cfg.guest_page,
        people: demo_login::people(&state, lang).await?,
        c: anon_ctx(&state, lang),
        login: String::new(),
        error: None,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginForm {
    login: String,
    password: String,
}

pub struct ClientMeta {
    ip: Option<std::net::IpAddr>,
    user_agent: String,
}

impl axum::extract::FromRequestParts<Arc<AppState>> for ClientMeta {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &Arc<AppState>) -> Result<Self, AppError> {
        let ip = crate::auth::client_ip(parts, state.cfg.client_ip_header.as_ref());
        let ua = parts
            .headers
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .chars()
            .take(256)
            .collect();
        Ok(ClientMeta { ip, user_agent: ua })
    }
}

pub async fn login_submit(
    State(state): State<Arc<AppState>>,
    meta: ClientMeta,
    headers: HeaderMap,
    Form(form): Form<LoginForm>,
) -> AppResult<Response> {
    let lang = cookie_lang(&headers);
    let login = crate::text::normalize_login(&form.login);
    let fail_page = async |key: &str, status: StatusCode| -> AppResult<Response> {
        let c = anon_ctx(&state, lang);
        let error = Some(c.t.get(key));
        let mut res = render(&LoginPage {
            guest: state.cfg.guest_page,
            people: demo_login::people(&state, lang).await?,
            c,
            login: form.login.trim().to_owned(),
            error,
        })?;
        *res.status_mut() = status;
        Ok(res)
    };
    if login.is_empty() || form.password.is_empty() {
        return fail_page("login-error-empty", StatusCode::UNPROCESSABLE_ENTITY).await;
    }
    if login.len() > 64 || form.password.len() > 1024 {
        return fail_page("login-error", StatusCode::UNAUTHORIZED).await;
    }
    if let LimitCheck::Locked = state.limiter.check(&login, meta.ip) {
        return fail_page("login-error-locked", StatusCode::TOO_MANY_REQUESTS).await;
    }
    let l = login.clone();
    let user = state
        .db
        .read(move |c| {
            Ok(c.query_row(
                "SELECT id, password_hash, status, department_id FROM users WHERE login = ?1",
                [&l],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)? == "active",
                        r.get::<_, Option<i64>>(3)?,
                    ))
                },
            )
            .optional()?)
        })
        .await?;
    let ok = verify_password(form.password.clone(), user.as_ref().map(|u| u.1.clone())).await?;
    let Some((user_id, _, active, dept)) = user.filter(|_| ok) else {
        let just_locked = state.limiter.fail(&login, meta.ip);
        if just_locked {
            tracing::warn!(login = %login, "вход приостановлен после серии неудач");
            let l = login.clone();
            state
                .db
                .write(move |tx| {
                    let target = tx
                        .query_row(
                            "SELECT id, department_id FROM users WHERE login = ?1",
                            [&l],
                            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)),
                        )
                        .optional()?;
                    super::audit(
                        tx,
                        None,
                        "login_failed_lockout",
                        target.map(|t| t.0),
                        target.and_then(|t| t.1),
                        Some(serde_json::json!({ "login": l })),
                    )
                })
                .await?;
            return fail_page("login-error-locked", StatusCode::TOO_MANY_REQUESTS).await;
        }
        return fail_page("login-error", StatusCode::UNAUTHORIZED).await;
    };
    if !active {
        // Пароль верный, поэтому можно сказать правду: так человек поймёт, к кому идти.
        return fail_page("login-error-blocked", StatusCode::FORBIDDEN).await;
    }
    state.limiter.success(&login);
    let sign_in = SignIn::new(&headers, meta, true);
    let token = state.db.write(move |tx| sign_in.open(tx, user_id)).await?;
    tracing::info!(user_id, department_id = ?dept, "вход");
    Ok(signed_in(&state, &token))
}

/// Открытие сессии после проверки, что человека можно пустить.
pub(super) struct SignIn {
    old_session: Option<[u8; 32]>,
    lang: Option<Lang>,
    ip: String,
    user_agent: String,
    by_password: bool,
}

impl SignIn {
    pub(super) fn new(headers: &HeaderMap, meta: ClientMeta, by_password: bool) -> Self {
        SignIn {
            old_session: crate::auth::token_hash_from(headers),
            lang: cookie_value(headers, LANG_COOKIE).and_then(Lang::parse),
            ip: meta.ip.map(|i| i.to_string()).unwrap_or_default(),
            user_agent: meta.user_agent,
            by_password,
        }
    }

    /// Возвращает токен для cookie.
    pub(super) fn open(&self, tx: &rusqlite::Transaction<'_>, user_id: i64) -> AppResult<[u8; 32]> {
        if let Some(old) = self.old_session {
            tx.execute("DELETE FROM sessions WHERE token_hash = ?1", [&old[..]])?;
        }
        let now = now_ms();
        tx.execute(
            "DELETE FROM sessions WHERE user_id = ?1 AND expires_at <= ?2",
            rusqlite::params![user_id, now],
        )?;
        tx.execute(
            "UPDATE users SET last_login_at = ?1 WHERE id = ?2",
            rusqlite::params![now, user_id],
        )?;
        // Язык, выбранный на странице входа, становится языком пользователя.
        if let Some(l) = self.lang {
            tx.execute(
                "UPDATE users SET lang = ?1 WHERE id = ?2",
                rusqlite::params![l.code(), user_id],
            )?;
        }
        create_session(tx, user_id, &self.ip, &self.user_agent, self.by_password)
    }
}

pub(super) fn signed_in(state: &AppState, token: &[u8; 32]) -> Response {
    (
        [(header::SET_COOKIE, session_cookie(token, state.cfg.secure_cookies))],
        Redirect::to("/"),
    )
        .into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CsrfOnly {
    #[serde(rename = "_csrf")]
    csrf: String,
}

pub async fn logout(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Form(f): Form<CsrfOnly>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let th = auth.token_hash;
    state
        .db
        .write(move |tx| Ok(tx.execute("DELETE FROM sessions WHERE token_hash = ?1", [&th[..]])?))
        .await?;
    Ok((
        [(
            header::SET_COOKIE,
            clear_session_cookie(state.cfg.secure_cookies),
        )],
        Redirect::to("/login"),
    )
        .into_response())
}

#[derive(Template)]
#[template(path = "password.html")]
struct PasswordPage {
    c: Ctx,
    forced: bool,
    error: Option<String>,
}

pub async fn password_page(State(state): State<Arc<AppState>>, auth: Auth) -> AppResult<Response> {
    let forced = auth.user.must_change_password;
    render(&PasswordPage {
        c: ctx(&state, &auth, "/password"),
        forced,
        error: None,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PasswordForm {
    #[serde(rename = "_csrf")]
    csrf: String,
    old: String,
    new: String,
    repeat: String,
}

pub async fn password_submit(
    State(state): State<Arc<AppState>>,
    meta: ClientMeta,
    auth: Auth,
    Form(f): Form<PasswordForm>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    let forced = auth.user.must_change_password;
    let fail = |key: &str| -> AppResult<Response> {
        let c = ctx(&state, &auth, "/password");
        let error = Some(c.t.get(key));
        let mut res = render(&PasswordPage { c, forced, error })?;
        *res.status_mut() = StatusCode::UNPROCESSABLE_ENTITY;
        Ok(res)
    };
    // Старый пароль подбирают так же, как при входе: тот же счётчик.
    let limiter_key = auth.user.login.to_lowercase();
    if let LimitCheck::Locked = state.limiter.check(&limiter_key, meta.ip) {
        return Err(AppError::RateLimited);
    }
    let uid = auth.user.id;
    let current: String = state
        .db
        .read(move |c| {
            Ok(c.query_row(
                "SELECT password_hash FROM users WHERE id = ?1",
                [uid],
                |r| r.get(0),
            )?)
        })
        .await?;
    if f.old.len() > 1024 || !verify_password(f.old.clone(), Some(current)).await? {
        state.limiter.fail(&limiter_key, meta.ip);
        return fail("password-error-old");
    }
    if f.new != f.repeat {
        return fail("password-error-repeat");
    }
    if f.new == f.old {
        return fail("password-error-same");
    }
    if let Some(key) = password_problem(&f.new, &auth.user.login) {
        return fail(key);
    }
    let hash = hash_password(f.new).await?;
    let th = auth.token_hash;
    state
        .db
        .write(move |tx| {
            tx.execute(
                "UPDATE users SET password_hash = ?1, must_change_password = 0, password_changed_at = ?2 WHERE id = ?3",
                rusqlite::params![hash, now_ms(), uid],
            )?;
            // Остальные сессии закрываются: если пароль меняют из-за утечки, чужой вход прекращается.
            tx.execute(
                "DELETE FROM sessions WHERE user_id = ?1 AND token_hash <> ?2",
                rusqlite::params![uid, &th[..]],
            )?;
            Ok(())
        })
        .await?;
    state.push_flash(
        &auth.token_hash,
        Flash::Notice {
            key: "password-changed",
            arg: None,
        },
    );
    Ok(Redirect::to("/").into_response())
}

#[derive(Template)]
#[template(path = "profile.html")]
struct ProfilePage {
    c: Ctx,
    full_name: String,
    login: String,
    role: String,
    department: Option<String>,
}

pub async fn profile(State(state): State<Arc<AppState>>, auth: Auth) -> AppResult<Response> {
    let lang = auth.user.lang;
    let dept = match auth.user.department_id {
        Some(d) => {
            state
                .db
                .read(move |c| super::department_name(c, d, lang))
                .await?
        }
        None => None,
    };
    let c = ctx(&state, &auth, "/profile");
    let u = &auth.user;
    render(&ProfilePage {
        full_name: crate::text::full_name(&u.last_name, &u.first_name, u.middle_name.as_deref()),
        login: u.login.clone(),
        role: c.t.get(&format!("role-{}", u.role.as_str())),
        department: dept,
        c,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LangForm {
    lang: String,
    back: String,
    #[serde(rename = "_csrf", default)]
    csrf: String,
}

/// Язык меняется и до входа (cookie), и в профиле (в базе у пользователя).
pub async fn set_lang(
    State(state): State<Arc<AppState>>,
    MaybeAuth(auth): MaybeAuth,
    Form(f): Form<LangForm>,
) -> AppResult<Response> {
    let lang = Lang::parse(&f.lang).ok_or(AppError::BadRequest)?;
    if let Some(auth) = auth {
        auth.check_csrf(&f.csrf)?;
        let uid = auth.user.id;
        state
            .db
            .write(move |tx| {
                Ok(tx.execute(
                    "UPDATE users SET lang = ?1 WHERE id = ?2",
                    rusqlite::params![lang.code(), uid],
                )?)
            })
            .await?;
    }
    let mut res = back_to(&f.back);
    res.headers_mut().append(
        header::SET_COOKIE,
        lang_cookie(lang, state.cfg.secure_cookies)
            .parse()
            .map_err(|_| AppError::internal("cookie"))?,
    );
    Ok(res)
}
