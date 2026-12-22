//! Аутентификация: сессии, cookie, ограничение попыток входа.
//!
//! Кто вызывает, определяется только по cookie сессии. В базе хранится
//! SHA-256 от токена, сам токен знает только браузер (01-tz.md, 5.1).

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderName, header};
use rusqlite::OptionalExtension;

use crate::error::AppError;
use crate::i18n::Lang;
use crate::security::{ct_eq, hex, random_bytes, sha256, unhex};
use crate::{AppState, now_ms};

pub const SESSION_COOKIE: &str = "sid";
pub const LANG_COOKIE: &str = "lang";
/// Сессия живёт 12 часов без активности…
pub const IDLE_MS: i64 = 12 * 60 * 60 * 1000;
/// …и не дольше 7 дней от входа, даже если ей пользуются каждый день.
pub const ABSOLUTE_MS: i64 = 7 * 24 * 60 * 60 * 1000;
/// `last_seen_at` пишется в базу не чаще раза в минуту.
const TOUCH_MS: i64 = 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Admin,
    Head,
    Teacher,
    Student,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Head => "head",
            Role::Teacher => "teacher",
            Role::Student => "student",
        }
    }

    pub fn parse(s: &str) -> Option<Role> {
        match s {
            "admin" => Some(Role::Admin),
            "head" => Some(Role::Head),
            "teacher" => Some(Role::Teacher),
            "student" => Some(Role::Student),
            _ => None,
        }
    }
}

impl rusqlite::types::FromSql for Role {
    fn column_result(v: rusqlite::types::ValueRef<'_>) -> rusqlite::types::FromSqlResult<Self> {
        let s = v.as_str()?;
        Role::parse(s).ok_or(rusqlite::types::FromSqlError::InvalidType)
    }
}

impl rusqlite::types::FromSql for Lang {
    fn column_result(v: rusqlite::types::ValueRef<'_>) -> rusqlite::types::FromSqlResult<Self> {
        Lang::parse(v.as_str()?).ok_or(rusqlite::types::FromSqlError::InvalidType)
    }
}

/// Вошедший пользователь. Данные взяты из базы на этом запросе.
#[derive(Clone, Debug)]
pub struct User {
    pub id: i64,
    pub login: String,
    pub role: Role,
    pub department_id: Option<i64>,
    pub last_name: String,
    pub first_name: String,
    pub middle_name: Option<String>,
    pub lang: Lang,
    pub must_change_password: bool,
    /// Номер гостя в демо-базе. У настоящих пользователей всегда None.
    pub guest: Option<i64>,
}

impl User {
    /// «Тошматов Б. Р.»
    pub fn short_name(&self) -> String {
        crate::text::short_name(
            &self.last_name,
            &self.first_name,
            self.middle_name.as_deref(),
        )
    }
}

/// Извлекатель: запрос с действующей сессией. Без неё — на страницу входа.
pub struct Auth {
    pub user: User,
    pub token_hash: [u8; 32],
    pub csrf: [u8; 32],
}

impl Auth {
    pub fn csrf_hex(&self) -> String {
        hex(&self.csrf)
    }

    pub fn check_csrf(&self, form_value: &str) -> Result<(), AppError> {
        match unhex::<32>(form_value) {
            Some(v) if ct_eq(&v, &self.csrf) => Ok(()),
            _ => Err(AppError::Forbidden),
        }
    }
}

pub fn cookie_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

pub fn token_hash_from(headers: &HeaderMap) -> Option<[u8; 32]> {
    let token = unhex::<32>(cookie_value(headers, SESSION_COOKIE)?)?;
    Some(sha256(&token))
}

/// Токен гостя начинается с этого знака, поэтому рабочая часть системы его
/// никогда не примет, а гостевая не примет токен настоящего пользователя.
const GUEST_PREFIX: char = 'g';

pub fn guest_token_hash_from(headers: &HeaderMap) -> Option<[u8; 32]> {
    let v = cookie_value(headers, SESSION_COOKIE)?.strip_prefix(GUEST_PREFIX)?;
    Some(sha256(&unhex::<32>(v)?))
}

/// `proxy_header` задаётся, только если сервер доступен исключительно через
/// прокси, который сам ставит этот заголовок: иначе адрес можно подделать.
pub fn client_ip(parts: &Parts, proxy_header: Option<&HeaderName>) -> Option<IpAddr> {
    if let Some(h) = proxy_header {
        return parts.headers.get(h)?.to_str().ok()?.trim().parse().ok();
    }
    parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip())
}

/// Отказ без сессии отличается от отказа «сначала смени пароль».
pub enum SessionError {
    None,
    MustChangePassword,
}

/// Пути, открытые пользователю с временным паролем.
fn allowed_with_temp_password(path: &str) -> bool {
    matches!(path, "/password" | "/logout" | "/lang")
}

pub async fn load_session(
    state: &Arc<AppState>,
    headers: &HeaderMap,
) -> Result<Option<Auth>, AppError> {
    let th = if state.cfg.demo {
        guest_token_hash_from(headers)
    } else {
        token_hash_from(headers)
    };
    let Some(th) = th else {
        return Ok(None);
    };
    let now = now_ms();
    let row = state
        .db
        .read(move |c| {
            Ok(c.query_row(
                "SELECT s.csrf_token, s.created_at, s.last_seen_at, s.expires_at,
                        u.id, u.login, u.role, u.department_id, u.last_name, u.first_name,
                        u.middle_name, coalesce(g.lang, u.lang), u.must_change_password, u.status, g.guest_no
                 FROM sessions s JOIN users u ON u.id = s.user_id
                 LEFT JOIN guest_sessions g ON g.token_hash = s.token_hash
                 WHERE s.token_hash = ?1",
                [&th[..]],
                |r| {
                    let csrf: Vec<u8> = r.get(0)?;
                    Ok((
                        csrf,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, i64>(3)?,
                        User {
                            id: r.get(4)?,
                            login: r.get(5)?,
                            role: r.get(6)?,
                            department_id: r.get(7)?,
                            last_name: r.get(8)?,
                            first_name: r.get(9)?,
                            middle_name: r.get(10)?,
                            lang: r.get(11)?,
                            must_change_password: r.get::<_, i64>(12)? == 1,
                            guest: r.get(14)?,
                        },
                        r.get::<_, String>(13)? == "active",
                    ))
                },
            )
            .optional()?)
        })
        .await?;
    let Some((csrf, created_at, last_seen, expires_at, user, active)) = row else {
        return Ok(None);
    };
    if expires_at <= now || !active {
        return Ok(None);
    }
    if now - last_seen >= TOUCH_MS {
        let new_exp = (now + IDLE_MS).min(created_at + ABSOLUTE_MS);
        state
            .db
            .write(move |tx| {
                tx.execute(
                    "UPDATE sessions SET last_seen_at = ?1, expires_at = ?2 WHERE token_hash = ?3",
                    rusqlite::params![now, new_exp, &th[..]],
                )?;
                Ok(())
            })
            .await?;
    }
    let csrf: [u8; 32] = csrf
        .try_into()
        .map_err(|_| AppError::internal("csrf length"))?;
    Ok(Some(Auth {
        user,
        token_hash: th,
        csrf,
    }))
}

impl FromRequestParts<Arc<AppState>> for Auth {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        match load_session(state, &parts.headers).await? {
            None => Err(AppError::Unauthenticated),
            Some(a)
                if a.user.must_change_password && !allowed_with_temp_password(parts.uri.path()) =>
            {
                Err(AppError::MustChangePassword)
            }
            Some(a) => Ok(a),
        }
    }
}

/// Необязательная сессия: страница входа и переключатель языка.
pub struct MaybeAuth(pub Option<Auth>);

impl FromRequestParts<Arc<AppState>> for MaybeAuth {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        Ok(MaybeAuth(load_session(state, &parts.headers).await?))
    }
}

pub fn session_cookie(token: &[u8; 32], secure: bool) -> String {
    session_cookie_value(&hex(token), secure)
}

pub fn guest_session_cookie(token: &[u8; 32], secure: bool) -> String {
    session_cookie_value(&format!("{GUEST_PREFIX}{}", hex(token)), secure)
}

fn session_cookie_value(value: &str, secure: bool) -> String {
    format!(
        "{SESSION_COOKIE}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{}",
        ABSOLUTE_MS / 1000,
        if secure { "; Secure" } else { "" }
    )
}

pub fn clear_session_cookie(secure: bool) -> String {
    format!(
        "{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0{}",
        if secure { "; Secure" } else { "" }
    )
}

pub fn lang_cookie(lang: Lang, secure: bool) -> String {
    format!(
        "{LANG_COOKIE}={}; Path=/; SameSite=Lax; Max-Age=31536000{}",
        lang.code(),
        if secure { "; Secure" } else { "" }
    )
}

/// Создаёт сессию. Возвращает токен для cookie.
pub fn create_session(
    tx: &rusqlite::Transaction<'_>,
    user_id: i64,
    ip: &str,
    user_agent: &str,
) -> Result<[u8; 32], AppError> {
    let token = random_bytes::<32>();
    let csrf = random_bytes::<32>();
    let now = now_ms();
    tx.execute(
        "INSERT INTO sessions (token_hash, user_id, csrf_token, created_at, last_seen_at, expires_at, ip, user_agent)
         VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6, ?7)",
        rusqlite::params![&sha256(&token)[..], user_id, &csrf[..], now, now + IDLE_MS, ip, user_agent],
    )?;
    Ok(token)
}

// ---------------------------------------------------------------------------
// Ограничение попыток входа
// ---------------------------------------------------------------------------

/// 10 неудачных попыток на логин за 15 минут, затем пауза 15 минут
/// (01-tz.md, 5.1). Дополнительно 50 неудач с одного адреса за 15 минут:
/// перебор многих логинов с одной машины. Счётчики в памяти: после
/// перезапуска сервера они обнуляются, это допустимо.
pub struct LoginLimiter {
    inner: Mutex<LimiterState>,
    pub per_login: u32,
    pub per_ip: u32,
    pub window: Duration,
}

#[derive(Default)]
struct LimiterState {
    logins: HashMap<String, Counter>,
    ips: HashMap<IpAddr, Counter>,
}

#[derive(Clone, Copy)]
struct Counter {
    failures: u32,
    window_start: Instant,
    locked_until: Option<Instant>,
}

pub enum LimitCheck {
    Allowed,
    Locked,
}

impl Counter {
    fn fresh(now: Instant) -> Self {
        Counter {
            failures: 0,
            window_start: now,
            locked_until: None,
        }
    }

    fn locked(&self, now: Instant) -> bool {
        self.locked_until.is_some_and(|t| t > now)
    }

    /// Возвращает true, если эта неудача включила паузу.
    fn fail(&mut self, now: Instant, limit: u32, window: Duration) -> bool {
        if now.duration_since(self.window_start) > window
            || self.locked_until.is_some_and(|t| t <= now)
        {
            *self = Counter::fresh(now);
        }
        self.failures += 1;
        if self.failures >= limit && self.locked_until.is_none() {
            self.locked_until = Some(now + window);
            return true;
        }
        false
    }
}

impl LoginLimiter {
    pub fn new(per_login: u32, per_ip: u32, window: Duration) -> Self {
        LoginLimiter {
            inner: Mutex::new(LimiterState::default()),
            per_login,
            per_ip,
            window,
        }
    }

    pub fn check(&self, login: &str, ip: Option<IpAddr>) -> LimitCheck {
        let now = Instant::now();
        let st = self.inner.lock().expect("limiter poisoned");
        let by_login = st.logins.get(login).is_some_and(|c| c.locked(now));
        let by_ip = ip
            .and_then(|ip| st.ips.get(&ip))
            .is_some_and(|c| c.locked(now));
        if by_login || by_ip {
            LimitCheck::Locked
        } else {
            LimitCheck::Allowed
        }
    }

    /// Учитывает неудачу. Возвращает true, если логин только что заблокирован.
    pub fn fail(&self, login: &str, ip: Option<IpAddr>) -> bool {
        let now = Instant::now();
        let mut st = self.inner.lock().expect("limiter poisoned");
        if st.logins.len() > 50_000 || st.ips.len() > 50_000 {
            let w = self.window;
            st.logins
                .retain(|_, c| c.locked(now) || now.duration_since(c.window_start) <= w);
            st.ips
                .retain(|_, c| c.locked(now) || now.duration_since(c.window_start) <= w);
        }
        let (pl, pi, w) = (self.per_login, self.per_ip, self.window);
        if let Some(ip) = ip {
            st.ips
                .entry(ip)
                .or_insert_with(|| Counter::fresh(now))
                .fail(now, pi, w);
        }
        st.logins
            .entry(login.to_owned())
            .or_insert_with(|| Counter::fresh(now))
            .fail(now, pl, w)
    }

    pub fn success(&self, login: &str) {
        self.inner
            .lock()
            .expect("limiter poisoned")
            .logins
            .remove(login);
    }

    /// Чистка старых записей (фоновая задача).
    pub fn prune(&self) {
        let now = Instant::now();
        let w = self.window;
        let mut st = self.inner.lock().expect("limiter poisoned");
        st.logins
            .retain(|_, c| c.locked(now) || now.duration_since(c.window_start) <= w);
        st.ips
            .retain(|_, c| c.locked(now) || now.duration_since(c.window_start) <= w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locks_after_limit_and_only_that_login() {
        let l = LoginLimiter::new(3, 100, Duration::from_secs(900));
        assert!(!l.fail("a", None));
        assert!(!l.fail("a", None));
        assert!(l.fail("a", None));
        assert!(matches!(l.check("a", None), LimitCheck::Locked));
        assert!(matches!(l.check("b", None), LimitCheck::Allowed));
    }

    #[test]
    fn ip_limit_covers_many_logins() {
        let ip: IpAddr = "10.0.0.1".parse().unwrap();
        let l = LoginLimiter::new(100, 3, Duration::from_secs(900));
        l.fail("a", Some(ip));
        l.fail("b", Some(ip));
        l.fail("c", Some(ip));
        assert!(matches!(l.check("d", Some(ip)), LimitCheck::Locked));
        assert!(matches!(l.check("d", None), LimitCheck::Allowed));
    }
}
