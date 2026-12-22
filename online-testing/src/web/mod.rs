//! HTTP: маршруты, общие части страниц, заголовки безопасности.

mod admin;
mod audit;
mod auth_pages;
mod groups;
pub(crate) mod bank;
mod guest;
mod take;
mod tests;
mod import;
mod subjects;
mod users;

use std::sync::Arc;

use askama::Template;
use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use rusqlite::{OptionalExtension, Transaction};
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::trace::{DefaultOnResponse, TraceLayer};

use crate::auth::{Auth, Role, User};
use crate::error::{AppError, AppResult};
use crate::i18n::{Lang, Tr};
use crate::{AppState, Flash, now_ms};

/// Весь сайт: рабочая часть и, если включён гостевой режим, гостевая со своей
/// базой. Выбор по cookie делается до обработчиков, поэтому запрос гостя не
/// может добраться до рабочей базы ни при какой ошибке в правах.
pub fn site(state: Arc<AppState>, demo: Option<Arc<AppState>>) -> Router {
    let main = router(state);
    let Some(demo) = demo else { return main };
    let demo = router(demo.clone()).layer(middleware::from_fn_with_state(demo, guest::read_only));
    // Оба роутера вызываются из fallback внешнего: после обычного слоя параметры
    // пути были бы разобраны дважды.
    Router::new().fallback(move |req: Request| {
        let target = if guest::is_guest_request(&req) { demo.clone() } else { main.clone() };
        async move {
            use tower::ServiceExt;
            match target.oneshot(req).await {
                Ok(res) => res,
                Err(never) => match never {},
            }
        }
    })
}

pub fn router(state: Arc<AppState>) -> Router {
    let x_request_id = header::HeaderName::from_static("x-request-id");
    Router::new()
        .route("/", get(home))
        .route("/healthz", get(healthz))
        .route("/login", get(auth_pages::login_page).post(auth_pages::login_submit))
        .route("/logout", post(auth_pages::logout))
        .route("/password", get(auth_pages::password_page).post(auth_pages::password_submit))
        .route("/profile", get(auth_pages::profile))
        .route("/lang", post(auth_pages::set_lang))
        .route("/admin", get(admin::departments_page))
        .route("/admin/departments", post(admin::create_department))
        .route("/departments/{id}", get(admin::department_page).post(admin::rename_department))
        .route("/departments/{id}/heads", post(admin::create_head))
        .route("/departments/{id}/teachers", post(admin::create_teacher))
        .route("/users", get(users::list))
        .route("/users/{id}/reset-password", post(users::reset_password))
        .route("/users/{id}/block", post(users::block))
        .route("/users/{id}/unblock", post(users::unblock))
        .route("/groups", get(groups::list).post(groups::create))
        .route("/groups/{id}", get(groups::page))
        .route("/groups/{id}/students/new", post(groups::create_student))
        .route("/groups/{id}/students/add", post(groups::add_student))
        .route("/groups/{id}/students/{uid}/remove", post(groups::remove_student))
        .route("/groups/{id}/teachers/add", post(groups::add_teacher))
        .route("/bank", get(bank::list))
        .route("/bank/new", get(bank::new_page).post(bank::create))
        .route("/bank/{id}", get(bank::view))
        .route("/bank/{id}/edit", get(bank::edit_page).post(bank::update))
        .route("/bank/{id}/publish", post(bank::publish))
        .route("/bank/{id}/unpublish", post(bank::unpublish))
        .route("/bank/{id}/archive", post(bank::archive))
        .route("/bank/{id}/restore", post(bank::restore))
        .route("/bank/{id}/copy", post(bank::copy))
        .route(
            "/bank/media",
            post(bank::upload_media).layer(axum::extract::DefaultBodyLimit::max(6 * 1024 * 1024)),
        )
        .route("/media/{id}", get(bank::media))
        .route("/subjects", get(subjects::mine))
        .route("/departments/{id}/subjects", get(subjects::list).post(subjects::create))
        .route("/subjects/{id}", get(subjects::page).post(subjects::update))
        .route("/subjects/{id}/archive", post(subjects::archive))
        .route("/subjects/{id}/restore", post(subjects::restore))
        .route("/subjects/{id}/topics", post(subjects::add_topic))
        .route("/topics/{id}", post(subjects::rename_topic))
        .route("/topics/{id}/move", post(subjects::move_topic))
        .route("/topics/{id}/delete", post(subjects::delete_topic))
        .route(
            "/import",
            get(import::upload_page)
                .post(import::upload)
                // Файл до 2 МБ плюс поля формы и обвязка multipart.
                .layer(axum::extract::DefaultBodyLimit::max(crate::import::MAX_BYTES + 64 * 1024)),
        )
        .route("/import/template.xlsx", get(import::template))
        .route("/import/file/{file}", get(import::download))
        .route("/import/{token}", get(import::map_page))
        .route("/import/{token}/commit", post(import::commit))
        .route("/tests", get(tests::list_handler).post(tests::create))
        .route("/tests/{id}", get(tests::page).post(tests::update))
        .route("/tests/{id}/items", post(tests::add_item))
        .route("/test-items/{id}", post(tests::item_action))
        .route("/tests/{id}/publish", post(tests::publish))
        .route("/tests/{id}/copy", post(tests::copy))
        .route("/tests/{id}/archive", post(tests::archive))
        .route("/tests/{id}/assign", post(tests::assign))
        .route("/assignments/{id}", get(tests::assignment_page))
        .route("/assignments/{id}/close", post(tests::close_assignment))
        .route("/attempts/{id}", get(take::review))
        .route("/take/{id}", get(take::take_page))
        .route("/take/{id}/start", post(take::start))
        .route("/attempt/{id}", get(take::attempt_page))
        .route("/attempt/{id}/state", get(take::attempt_state))
        .route("/attempt/{id}/q/{file}", get(take::question_image))
        .route("/attempt/{id}/answer", post(take::answer))
        .route("/attempt/{id}/heartbeat", post(take::heartbeat))
        .route("/attempt/{id}/submit", post(take::submit))
        .route("/attempt/{id}/tex", post(take::formula_preview))
        .route(
            "/attempt/{id}/photo",
            post(take::upload_photo).layer(axum::extract::DefaultBodyLimit::max(6 * 1024 * 1024)),
        )
        .route("/attempt/{id}/result", get(take::result))
        .route("/audit", get(audit::page))
        .route("/guest", get(guest::page))
        .route("/guest/enter", post(guest::enter))
        .route("/guest/as", post(guest::switch))
        .route("/static/{*path}", get(static_file))
        .route("/brand/emblem.svg", get(emblem))
        .fallback(|| async { AppError::NotFound })
        .layer(middleware::from_fn(security_headers))
        .layer(middleware::from_fn(reject_cross_site))
        .layer(PropagateRequestIdLayer::new(x_request_id.clone()))
        .layer(TraceLayer::new_for_http()
            .on_response(DefaultOnResponse::new().level(tracing::Level::INFO).latency_unit(tower_http::LatencyUnit::Micros))
            .make_span_with(|req: &Request| {
            let id = req
                .headers()
                .get("x-request-id")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("-");
            tracing::info_span!("http", method = %req.method(), path = %req.uri().path(), request_id = %id)
        }))
        .layer(SetRequestIdLayer::new(x_request_id, MakeRequestUuid))
        .with_state(state)
}

// ---------------------------------------------------------------------------
// Заголовки и защита от запросов с чужих сайтов
// ---------------------------------------------------------------------------

async fn security_headers(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
             font-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'; object-src 'none'",
        ),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("same-origin"),
    );
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    if !h.contains_key(header::CACHE_CONTROL) {
        // Страницы с личными данными не кэшируются ни браузером, ни прокси.
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    res
}

/// Изменяющий запрос с другого сайта отклоняется до обработчика. Это второй
/// рубеж: первый — cookie SameSite=Strict и CSRF-токен в каждой форме.
async fn reject_cross_site(req: Request, next: Next) -> Response {
    if req.method() != Method::GET && req.method() != Method::HEAD {
        let h = req.headers();
        if h.get("sec-fetch-site")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v == "cross-site")
        {
            return AppError::Forbidden.into_response();
        }
        if let (Some(origin), Some(host)) = (
            h.get(header::ORIGIN).and_then(|v| v.to_str().ok()),
            h.get(header::HOST).and_then(|v| v.to_str().ok()),
        ) {
            let origin_host = origin.split("://").nth(1).unwrap_or("");
            if origin == "null" || origin_host != host {
                return AppError::Forbidden.into_response();
            }
        }
    }
    next.run(req).await
}

// ---------------------------------------------------------------------------
// Общая часть страниц
// ---------------------------------------------------------------------------

pub struct NavItem {
    pub href: String,
    pub label: String,
    pub current: bool,
}

pub struct FlashView {
    /// notice, error или password
    pub kind: &'static str,
    pub text: String,
    pub login: String,
    pub password: String,
}

impl FlashView {
    fn msg(kind: &'static str, text: String) -> Self {
        FlashView {
            kind,
            text,
            login: String::new(),
            password: String::new(),
        }
    }
}

/// То, что нужно шаблону base.html на каждой странице.
pub struct Ctx {
    pub t: Tr,
    pub user: Option<User>,
    pub user_name: String,
    pub user_role: String,
    pub csrf: String,
    pub nav: Vec<NavItem>,
    pub path: String,
    pub flashes: Vec<FlashView>,
    pub emblem: bool,
    pub static_v: &'static str,
    /// Роли для полосы гостевого режима (код, название, выбрана). Пусто у обычных пользователей.
    pub guest_roles: Vec<(&'static str, String, bool)>,
}

impl Ctx {
    pub fn langs(&self) -> Vec<(&'static str, &'static str, &'static str, bool)> {
        Lang::ALL
            .iter()
            .map(|l| (l.code(), l.short(), l.native_name(), *l == self.t.lang))
            .collect()
    }
}

pub fn ctx(state: &AppState, auth: &Auth, path: &str) -> Ctx {
    let t = Tr::new(auth.user.lang);
    let u = &auth.user;
    let mut nav: Vec<(String, &str)> = Vec::new();
    match u.role {
        Role::Admin => {
            nav.push(("/admin".into(), "nav-departments"));
            nav.push(("/users".into(), "nav-users"));
            nav.push(("/audit".into(), "nav-audit"));
        }
        Role::Head => {
            if let Some(d) = u.department_id {
                nav.push((format!("/departments/{d}"), "nav-department"));
                nav.push((format!("/departments/{d}/subjects"), "nav-subjects"));
                nav.push(("/bank".into(), "nav-bank"));
                nav.push(("/tests".into(), "nav-tests"));
            }
            nav.push(("/groups".into(), "nav-groups"));
            nav.push(("/users".into(), "nav-people"));
            nav.push(("/audit".into(), "nav-audit"));
        }
        Role::Teacher => {
            nav.push(("/groups".into(), "nav-groups"));
            nav.push(("/users".into(), "nav-students"));
            if let Some(d) = u.department_id {
                nav.push((format!("/departments/{d}/subjects"), "nav-subjects"));
                nav.push(("/bank".into(), "nav-bank"));
                nav.push(("/tests".into(), "nav-tests"));
            }
        }
        Role::Student => nav.push(("/tests".into(), "nav-tests")),
    }
    // Текущий раздел — самый длинный подходящий адрес: «/departments/1/subjects»
    // относится к «Предметам», а не к «Кафедре».
    let matches = |href: &str| path == href || (href != "/" && path.starts_with(&format!("{href}/")));
    let current = nav
        .iter()
        .filter(|(href, _)| matches(href))
        .max_by_key(|(href, _)| href.len())
        .map(|(href, _)| href.clone());
    let nav = if u.must_change_password {
        Vec::new()
    } else {
        nav.into_iter()
            .map(|(href, key)| NavItem {
                current: current.as_deref() == Some(href.as_str()),
                label: t.get(key),
                href,
            })
            .collect()
    };
    let flashes = state
        .take_flashes(&auth.token_hash)
        .into_iter()
        .map(|f| match f {
            Flash::Notice { key, arg: None } => FlashView::msg("notice", t.get(key)),
            Flash::Notice { key, arg: Some(a) } => FlashView::msg("notice", t.a(key, "name", &a)),
            Flash::Error { key } => FlashView::msg("error", t.get(key)),
            Flash::NewPassword {
                name,
                login,
                password,
            } => FlashView {
                kind: "password",
                text: name,
                login,
                password,
            },
        })
        .collect();
    let role_key = format!("role-{}", u.role.as_str());
    Ctx {
        user_name: u.short_name(),
        user_role: t.get(&role_key),
        guest_roles: match u.guest {
            Some(_) => [Role::Admin, Role::Head, Role::Teacher, Role::Student]
                .iter()
                .map(|r| (r.as_str(), t.get(&format!("guest-as-{}", r.as_str())), *r == u.role))
                .collect(),
            None => Vec::new(),
        },
        user: Some(u.clone()),
        csrf: auth.csrf_hex(),
        nav,
        path: path.to_owned(),
        flashes,
        emblem: state.cfg.emblem_svg.is_some(),
        static_v: crate::STATIC_VERSION,
        t,
    }
}

pub fn anon_ctx(state: &AppState, lang: Lang) -> Ctx {
    Ctx {
        t: Tr::new(lang),
        user: None,
        user_name: String::new(),
        user_role: String::new(),
        csrf: String::new(),
        nav: Vec::new(),
        guest_roles: Vec::new(),
        path: "/login".into(),
        flashes: Vec::new(),
        emblem: state.cfg.emblem_svg.is_some(),
        static_v: crate::STATIC_VERSION,
    }
}

pub fn render<T: Template>(page: &T) -> AppResult<Response> {
    let html = page
        .render()
        .map_err(|e| AppError::internal(format!("template: {e}")))?;
    Ok(Html(html).into_response())
}

/// Адрес возврата из формы: только путь внутри сайта, иначе на главную.
pub fn safe_back(back: &str) -> String {
    let ok = back.starts_with('/')
        && !back.starts_with("//")
        && !back.contains('\\')
        && back.len() < 512
        && !back.chars().any(|c| c.is_control());
    if ok { back.to_owned() } else { "/".to_owned() }
}

pub fn back_to(back: &str) -> Response {
    Redirect::to(&safe_back(back)).into_response()
}

/// Запись в журнал аудита. Пароли сюда не попадают.
pub fn audit(
    tx: &Transaction<'_>,
    actor: Option<i64>,
    action: &str,
    target: Option<i64>,
    department_id: Option<i64>,
    detail: Option<serde_json::Value>,
) -> AppResult<()> {
    tx.execute(
        "INSERT INTO audit_log (actor_id, action, target_user_id, department_id, detail, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![actor, action, target, department_id, detail.map(|d| d.to_string()), now_ms()],
    )?;
    Ok(())
}

/// Свободный логин: основа, затем основа с цифрой (`aliyev.m`, `aliyev.m2`).
pub fn unique_login(tx: &Transaction<'_>, base: &str) -> AppResult<String> {
    for i in 1..1000 {
        let candidate = if i == 1 {
            base.to_owned()
        } else {
            format!("{base}{i}")
        };
        let taken: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM users WHERE login = ?1)",
            [&candidate],
            |r| r.get(0),
        )?;
        if !taken {
            return Ok(candidate);
        }
    }
    Err(AppError::internal(format!(
        "нет свободного логина для {base}"
    )))
}

pub struct NewUser<'a> {
    pub role: Role,
    pub department_id: Option<i64>,
    pub fio: &'a crate::text::Fio,
    pub login_base: String,
    pub password_hash: String,
    pub created_by: i64,
}

/// Создаёт пользователя с временным паролем и пишет аудит. Возвращает (id, логин).
pub fn insert_user(tx: &Transaction<'_>, u: NewUser<'_>) -> AppResult<(i64, String)> {
    let login = unique_login(tx, &u.login_base)?;
    let now = now_ms();
    tx.execute(
        "INSERT INTO users (login, password_hash, role, department_id, last_name, first_name, middle_name,
                            must_change_password, created_by, created_at, password_changed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?9, ?9)",
        rusqlite::params![
            login,
            u.password_hash,
            u.role.as_str(),
            u.department_id,
            u.fio.last,
            u.fio.first,
            u.fio.middle,
            u.created_by,
            now
        ],
    )?;
    let id = tx.last_insert_rowid();
    audit(
        tx,
        Some(u.created_by),
        "user_create",
        Some(id),
        u.department_id,
        Some(serde_json::json!({ "role": u.role.as_str() })),
    )?;
    Ok((id, login))
}

/// Строка таблицы людей с действиями над ними.
pub struct PersonRow {
    pub id: i64,
    pub name: String,
    pub login: String,
    pub role_label: String,
    pub place: String,
    pub last_login: Option<i64>,
    pub active: bool,
    pub can_manage: bool,
}

impl PersonRow {
    /// Время последнего входа: UTC в тексте, app.js переводит в местное.
    pub fn last_text(&self) -> String {
        self.last_login
            .map(crate::text::format_utc)
            .unwrap_or_else(|| "—".to_owned())
    }

    pub fn last_ms(&self) -> i64 {
        self.last_login.unwrap_or(0)
    }
}

// ---------------------------------------------------------------------------
// Простые страницы
// ---------------------------------------------------------------------------

async fn home(auth: Auth) -> Response {
    let to = match auth.user.role {
        Role::Admin => "/admin".to_owned(),
        Role::Head => auth
            .user
            .department_id
            .map(|d| format!("/departments/{d}"))
            .unwrap_or("/groups".into()),
        Role::Teacher => "/groups".to_owned(),
        Role::Student => "/tests".to_owned(),
    };
    Redirect::to(&to).into_response()
}

async fn healthz(State(state): State<Arc<AppState>>) -> Response {
    match state
        .db
        .read(|c| Ok(c.query_row("SELECT 1", [], |r| r.get::<_, i64>(0))?))
        .await
    {
        Ok(_) => (StatusCode::OK, "ok").into_response(),
        Err(e) => {
            tracing::error!(error = ?e, "healthz: база недоступна");
            (StatusCode::SERVICE_UNAVAILABLE, "db unavailable").into_response()
        }
    }
}

// ---------------------------------------------------------------------------
// Статика: вкомпилирована в бинарник, кэшируется надолго (адрес с ?v=).
// ---------------------------------------------------------------------------

struct Asset {
    path: &'static str,
    mime: &'static str,
    body: &'static [u8],
}

const ASSETS: &[Asset] = &[
    Asset {
        path: "app.css",
        mime: "text/css; charset=utf-8",
        body: include_bytes!("../../static/app.css"),
    },
    Asset {
        path: "app.js",
        mime: "text/javascript; charset=utf-8",
        body: include_bytes!("../../static/app.js"),
    },
    Asset {
        path: "test.js",
        mime: "text/javascript; charset=utf-8",
        body: include_bytes!("../../static/test.js"),
    },
    Asset {
        path: "fonts/nunito-latin.woff2",
        mime: "font/woff2",
        body: include_bytes!("../../static/fonts/nunito-latin.woff2"),
    },
    Asset {
        path: "fonts/nunito-latin-ext.woff2",
        mime: "font/woff2",
        body: include_bytes!("../../static/fonts/nunito-latin-ext.woff2"),
    },
    Asset {
        path: "fonts/nunito-cyrillic.woff2",
        mime: "font/woff2",
        body: include_bytes!("../../static/fonts/nunito-cyrillic.woff2"),
    },
    Asset {
        path: "fonts/nunito-cyrillic-ext.woff2",
        mime: "font/woff2",
        body: include_bytes!("../../static/fonts/nunito-cyrillic-ext.woff2"),
    },
    Asset {
        path: "fonts/sourcesans3-okina.woff2",
        mime: "font/woff2",
        body: include_bytes!("../../static/fonts/sourcesans3-okina.woff2"),
    },
];

async fn static_file(axum::extract::Path(path): axum::extract::Path<String>) -> Response {
    match ASSETS.iter().find(|a| a.path == path) {
        Some(a) => (
            [
                (header::CONTENT_TYPE, a.mime),
                (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
            ],
            Body::from(a.body),
        )
            .into_response(),
        None => AppError::NotFound.into_response(),
    }
}

async fn emblem(State(state): State<Arc<AppState>>) -> Response {
    match &state.cfg.emblem_svg {
        Some(svg) => (
            [
                (header::CONTENT_TYPE, "image/svg+xml"),
                (header::CACHE_CONTROL, "public, max-age=86400"),
            ],
            svg.clone(),
        )
            .into_response(),
        None => AppError::NotFound.into_response(),
    }
}

/// Название кафедры на языке пользователя.
pub fn department_name(c: &rusqlite::Connection, id: i64, lang: Lang) -> AppResult<Option<String>> {
    Ok(c.query_row(
        "SELECT name_ru, name_uz, name_en FROM departments WHERE id = ?1",
        [id],
        |r| {
            let (ru, uz, en): (String, Option<String>, Option<String>) =
                (r.get(0)?, r.get(1)?, r.get(2)?);
            Ok(crate::i18n::pick(lang, &ru, uz.as_deref(), en.as_deref()).into_owned())
        },
    )
    .optional()?)
}
