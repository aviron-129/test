//! Система онлайн-тестирования заочного отделения. Этап «каркас и
//! пользователи»: вход, сессии, роли, кафедры, группы, сброс пароля,
//! предметы и темы, импорт студентов из Excel и CSV.

pub mod auth;
pub mod authz;
pub mod bootstrap;
pub mod db;
pub mod demo;
pub mod error;
pub mod guest;
pub mod i18n;
pub mod import;
pub mod mathjax;
pub mod question;
pub mod testing;
pub mod security;
pub mod text;
pub mod web;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::auth::LoginLimiter;
use crate::db::Db;

/// Меняется вместе со статикой, чтобы браузер не держал старый CSS из кэша.
pub const STATIC_VERSION: &str = "5";

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Clone, Debug, Default)]
pub struct Config {
    /// Ставить флаг Secure на cookie. Включать, как только сервер работает по HTTPS.
    pub secure_cookies: bool,
    /// Файл эмблемы (SVG), если положен рядом с базой. Без него в шапке текст «МИСИС».
    pub emblem_svg: Option<Vec<u8>>,
    /// Папка картинок вопросов. Без неё загрузка картинок выключена.
    pub media_dir: Option<std::path::PathBuf>,
    /// Заголовок с адресом клиента, который ставит прокси хостинга. Без него
    /// берётся адрес соединения. За прокси он у всех один, и лимит неудачных
    /// входов с одного адреса заблокировал бы сразу всех.
    pub client_ip_header: Option<axum::http::HeaderName>,
    /// Показывать на странице входа кнопку «Войти гостем».
    pub guest_login: bool,
    /// Это состояние гостевого режима: демо-база, менять данные нельзя.
    pub demo: bool,
}

pub type Tex = Arc<dyn question::render::TexRender + Send + Sync>;

/// MathJax, если он установлен, иначе формулы показываются исходным текстом.
pub fn default_tex() -> Tex {
    match mathjax::MathJax::locate() {
        Some(script) => Arc::new(mathjax::MathJax::new(script)),
        None => {
            tracing::warn!("MathJax не найден (tools/mathjax, npm install): формулы будут показаны текстом");
            Arc::new(question::render::NoTex)
        }
    }
}

/// Одноразовое сообщение для следующей страницы (после POST → redirect).
#[derive(Clone, Debug)]
pub enum Flash {
    Notice {
        key: &'static str,
        arg: Option<String>,
    },
    Error {
        key: &'static str,
    },
    /// Временный пароль показывается один раз и нигде не хранится.
    NewPassword {
        name: String,
        login: String,
        password: String,
    },
}

/// Ключ — хэш токена сессии; время нужно, чтобы выбросить забытые сообщения.
type FlashStore = HashMap<[u8; 32], (Instant, Vec<Flash>)>;

pub struct AppState {
    pub db: Arc<Db>,
    pub cfg: Config,
    pub limiter: LoginLimiter,
    /// Загруженные для импорта файлы и готовые файлы с паролями.
    pub imports: import::Store,
    /// Отрисовка формул: MathJax, если он установлен, иначе исходный текст.
    pub tex: Tex,
    flashes: Mutex<FlashStore>,
}

const FLASH_TTL: Duration = Duration::from_secs(300);

impl AppState {
    pub fn new(db: Arc<Db>, cfg: Config) -> Arc<Self> {
        Self::with_tex(db, cfg, default_tex())
    }

    /// Рабочая и гостевая части делят один процесс MathJax: на бесплатном
    /// хостинге второй не поместится в память.
    pub fn with_tex(db: Arc<Db>, cfg: Config, tex: Tex) -> Arc<Self> {
        Arc::new(AppState {
            db,
            cfg,
            limiter: LoginLimiter::new(10, 50, Duration::from_secs(15 * 60)),
            imports: import::Store::default(),
            tex,
            flashes: Mutex::new(HashMap::new()),
        })
    }

    pub fn push_flash(&self, session: &[u8; 32], f: Flash) {
        let mut m = self.flashes.lock().expect("flash poisoned");
        let e = m
            .entry(*session)
            .or_insert_with(|| (Instant::now(), Vec::new()));
        e.0 = Instant::now();
        e.1.push(f);
    }

    pub fn take_flashes(&self, session: &[u8; 32]) -> Vec<Flash> {
        let mut m = self.flashes.lock().expect("flash poisoned");
        match m.remove(session) {
            Some((t, v)) if t.elapsed() < FLASH_TTL => v,
            _ => Vec::new(),
        }
    }

    fn prune_flashes(&self) {
        self.flashes
            .lock()
            .expect("flash poisoned")
            .retain(|_, (t, _)| t.elapsed() < FLASH_TTL);
    }
}

/// Раз в 10 с: попытки с истёкшим сроком закрываются, разрывы связи пишутся
/// в журнал (03-screens-api.md, «Фоновые задачи»).
pub fn spawn_attempt_sweeper(state: Arc<AppState>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(10));
        loop {
            tick.tick().await;
            match state.db.write(|tx| testing::sweep(tx, now_ms())).await {
                Ok((0, 0)) => {}
                Ok((expired, lost)) => tracing::info!(expired, lost, "попытки: сроки и разрывы связи"),
                Err(e) => tracing::error!(error = ?e, "проверка сроков попыток не удалась"),
            }
        }
    });
}

/// Фоновая уборка: просроченные сессии, старые счётчики входа, сообщения.
pub fn spawn_housekeeping(state: Arc<AppState>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(600));
        loop {
            tick.tick().await;
            state.limiter.prune();
            state.prune_flashes();
            state.imports.prune();
            let now = now_ms();
            let demo = state.cfg.demo;
            match state
                .db
                .write(move |tx| {
                    let n = tx.execute("DELETE FROM sessions WHERE expires_at <= ?1", [now])?;
                    if demo {
                        guest::purge(tx)?;
                    }
                    Ok(n)
                })
                .await
            {
                Ok(n) if n > 0 => tracing::info!(removed = n, "просроченные сессии удалены"),
                Ok(_) => {}
                Err(e) => tracing::error!(error = ?e, "уборка сессий не удалась"),
            }
        }
    });
}
