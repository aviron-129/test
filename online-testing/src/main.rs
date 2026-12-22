//! Запуск сервера и консольные команды.
//!
//! zaochka-test serve [--db data/app.db] [--addr 127.0.0.1:8080] [--secure-cookies] [--emblem файл.svg]
//! zaochka-test create-admin <логин> "<Фамилия Имя Отчество>" [--db …]
//! zaochka-test reset-password <логин> [--db …]
//!
//! Переменные окружения для хостинга: PORT, ADMIN_PASSWORD, ADMIN_LOGIN,
//! ADMIN_FIO, CLIENT_IP_HEADER, GUEST_MODE (описаны в DEPLOY.md).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use rusqlite::OptionalExtension;
use tracing_subscriber::EnvFilter;
use zaochka_test::bootstrap::{NewAdmin, has_admin, insert_admin};
use zaochka_test::db::Db;
use zaochka_test::error::AppError;
use zaochka_test::security::{generate_password, hash_password, hash_password_sync, password_problem};
use zaochka_test::text::normalize_login;
use zaochka_test::{AppState, Config, Tex, default_tex, demo, now_ms, spawn_attempt_sweeper, spawn_housekeeping, web};

const USAGE: &str = "Использование:
  zaochka-test serve [--db data/app.db] [--addr 127.0.0.1:8080] [--secure-cookies] [--emblem файл.svg]
  zaochka-test create-admin <логин> \"<Фамилия Имя Отчество>\" [--db data/app.db]
  zaochka-test reset-password <логин> [--db data/app.db]";

struct Args {
    cmd: String,
    positional: Vec<String>,
    db: PathBuf,
    addr: Option<SocketAddr>,
    secure_cookies: bool,
    emblem: Option<PathBuf>,
}

fn parse_args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let cmd = it.next().ok_or("не указана команда")?;
    let mut a = Args {
        cmd,
        positional: Vec::new(),
        db: PathBuf::from("data/app.db"),
        addr: None,
        secure_cookies: false,
        emblem: None,
    };
    while let Some(x) = it.next() {
        match x.as_str() {
            "--db" => a.db = it.next().ok_or("после --db нужен путь")?.into(),
            "--addr" => {
                a.addr = Some(
                    it.next()
                        .ok_or("после --addr нужен адрес")?
                        .parse()
                        .map_err(|e| format!("--addr: {e}"))?,
                )
            }
            "--secure-cookies" => a.secure_cookies = true,
            "--emblem" => a.emblem = Some(it.next().ok_or("после --emblem нужен файл")?.into()),
            s if s.starts_with("--") => return Err(format!("неизвестный параметр {s}")),
            _ => a.positional.push(x),
        }
    }
    Ok(a)
}

fn open_db(path: &Path) -> Result<std::sync::Arc<Db>, String> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("не создать папку {}: {e}", dir.display()))?;
    }
    let readers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(2, 8);
    Db::open(path, readers).map_err(|e| format!("база {}: {e:?}", path.display()))
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,tower_http=info")),
        )
        .init();
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let result = match args.cmd.as_str() {
        "serve" => serve(args),
        "create-admin" => create_admin(args),
        "reset-password" => reset_password(args),
        "help" | "--help" | "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("неизвестная команда {other}\n\n{USAGE}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Ошибка: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Переменная окружения; пустая значит «не задана».
fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// Гостевой режим: GUEST_MODE=1. Непонятное значение — ошибка, а не «включено».
fn guest_mode() -> Result<bool, String> {
    match env("GUEST_MODE").map(|v| v.trim().to_lowercase()).as_deref() {
        None | Some("0" | "false" | "off" | "no") => Ok(false),
        Some("1" | "true" | "on" | "yes") => Ok(true),
        Some(v) => Err(format!("GUEST_MODE={v}: нужно 1 или 0")),
    }
}

/// Демо-база лежит во временной папке, а не рядом с рабочей: что бы ни делали
/// гости, место на диске с настоящими данными они не займут.
async fn open_demo(port: u16, base: &Config, tex: Tex) -> Result<Arc<AppState>, String> {
    let dir = std::env::temp_dir().join(format!("zaochka-demo-{port}"));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("не очистить {}: {e}", dir.display()))?;
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("не создать {}: {e}", dir.display()))?;
    demo::open(&dir, base, tex).await.map_err(|e| format!("{e:?}"))
}

/// Адрес: `--addr`, иначе порт хостинга из `PORT` на всех интерфейсах, иначе локальный.
fn listen_addr(arg: Option<SocketAddr>) -> Result<SocketAddr, String> {
    if let Some(a) = arg {
        return Ok(a);
    }
    match env("PORT") {
        Some(p) => {
            let port: u16 = p.trim().parse().map_err(|e| format!("PORT={p}: {e}"))?;
            Ok(SocketAddr::from(([0, 0, 0, 0], port)))
        }
        None => Ok(SocketAddr::from(([127, 0, 0, 1], 8080))),
    }
}

/// Первый запуск на хостинге: если в базе нет ни одного администратора, он
/// создаётся из ADMIN_LOGIN, ADMIN_PASSWORD и ADMIN_FIO. Дальше переменные не
/// действуют: пароль, сменённый в системе, при перезапуске не вернётся.
async fn ensure_admin(db: &std::sync::Arc<Db>) -> Result<(), String> {
    if db.read(has_admin).await.map_err(|e| format!("{e:?}"))? {
        return Ok(());
    }
    let Some(password) = env("ADMIN_PASSWORD") else {
        tracing::warn!("в базе нет администратора: задайте ADMIN_PASSWORD или выполните create-admin");
        return Ok(());
    };
    let admin = NewAdmin::parse(
        &env("ADMIN_LOGIN").unwrap_or_else(|| "admin".into()),
        &env("ADMIN_FIO").unwrap_or_else(|| "Администратор Системы".into()),
    )
    .map_err(|e| format!("ADMIN_LOGIN или ADMIN_FIO: {e}"))?;
    match password_problem(&password, &admin.login) {
        None => {}
        Some("err-password-short") => return Err("ADMIN_PASSWORD: нужно не меньше 8 знаков".into()),
        Some("err-password-long") => return Err("ADMIN_PASSWORD: не больше 128 знаков".into()),
        Some(_) => return Err("ADMIN_PASSWORD: пароль не должен содержать логин".into()),
    }
    let hash = hash_password(password).await.map_err(|e| format!("{e:?}"))?;
    let login = admin.login.clone();
    db.write(move |tx| insert_admin(tx, &admin, &hash, false, now_ms()))
        .await
        .map_err(|e| format!("администратор {login} не создан: {e:?}"))?;
    tracing::info!(login, "создан администратор из переменных окружения");
    Ok(())
}

/// Ctrl+C в консоли или SIGTERM, которым контейнер останавливает хостинг.
async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

fn serve(args: Args) -> Result<(), String> {
    let addr = listen_addr(args.addr)?;
    let guests = guest_mode()?;
    let client_ip_header = env("CLIENT_IP_HEADER")
        .map(|h| h.trim().parse().map_err(|e| format!("CLIENT_IP_HEADER={h}: {e}")))
        .transpose()?;
    let db = open_db(&args.db)?;
    let emblem_svg = match &args.emblem {
        Some(p) => Some(std::fs::read(p).map_err(|e| format!("эмблема {}: {e}", p.display()))?),
        None => None,
    };
    let mut cfg = Config {
            secure_cookies: args.secure_cookies,
            emblem_svg,
            // Картинки вопросов лежат рядом с базой: data/media/ab/cd/<sha256>.
            media_dir: Some(
                args.db
                    .parent()
                    .filter(|d| !d.as_os_str().is_empty())
                    .unwrap_or(Path::new("."))
                    .join("media"),
            ),
            client_ip_header,
            ..Config::default()
    };
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async move {
        ensure_admin(&db).await?;
        let tex = default_tex();
        // Без демо-базы рабочая часть всё равно должна запуститься.
        let demo = match guests {
            true => open_demo(addr.port(), &cfg, tex.clone())
                .await
                .inspect_err(|e| tracing::error!(error = %e, "гостевой режим не включён"))
                .ok(),
            false => None,
        };
        cfg.guest_login = demo.is_some();
        let state = AppState::with_tex(db.clone(), cfg, tex);
        for s in demo.iter().chain([&state]) {
            spawn_housekeeping(s.clone());
            spawn_attempt_sweeper(s.clone());
        }
        if demo.is_some() {
            tracing::info!("гостевой режим включён (GUEST_MODE)");
        }
        let app = web::site(state, demo).into_make_service_with_connect_info::<SocketAddr>();
        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .map_err(|e| format!("не занять адрес {addr}: {e}"))?;
        tracing::info!(addr = %addr, db = %args.db.display(), "сервер запущен");
        if !args.secure_cookies && !addr.ip().is_loopback() {
            tracing::warn!("сервер слушает сеть без HTTPS: пароли и cookie идут открытым текстом");
        }
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                stop_signal().await;
                tracing::info!("остановка по сигналу");
            })
            .await
            .map_err(|e| e.to_string())
    })
}

fn create_admin(args: Args) -> Result<(), String> {
    let [login, fio] = args.positional.as_slice() else {
        return Err(format!("нужны логин и ФИО\n\n{USAGE}"));
    };
    let admin = NewAdmin::parse(login, fio)?;
    let login = admin.login.clone();
    let db = open_db(&args.db)?;
    let password = generate_password();
    let hash = hash_password_sync(&password).map_err(|e| format!("{e:?}"))?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(db.write(move |tx| insert_admin(tx, &admin, &hash, true, now_ms())))
    .map_err(|e| match e {
        AppError::BadRequest => format!("логин {login} уже занят"),
        e => format!("{e:?}"),
    })?;
    println!(
        "Администратор создан.\nЛогин: {login}\nВременный пароль: {password}\nПри первом входе система попросит его сменить."
    );
    Ok(())
}

fn reset_password(args: Args) -> Result<(), String> {
    let [login] = args.positional.as_slice() else {
        return Err(format!("нужен логин\n\n{USAGE}"));
    };
    let login = normalize_login(login);
    let db = open_db(&args.db)?;
    let password = generate_password();
    let hash = hash_password_sync(&password).map_err(|e| format!("{e:?}"))?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let l = login.clone();
    let found = rt
        .block_on(db.write(move |tx| {
            let Some((id, dept)) = tx
                .query_row("SELECT id, department_id FROM users WHERE login = ?1", [&l], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?))
                })
                .optional()?
            else {
                return Ok(false);
            };
            tx.execute(
                "UPDATE users SET password_hash = ?1, must_change_password = 1, password_changed_at = ?2, status = 'active'
                 WHERE id = ?3",
                rusqlite::params![hash, now_ms(), id],
            )?;
            tx.execute("DELETE FROM sessions WHERE user_id = ?1", [id])?;
            tx.execute(
                "INSERT INTO audit_log (actor_id, action, target_user_id, department_id, created_at)
                 VALUES (NULL, 'password_reset', ?1, ?2, ?3)",
                rusqlite::params![id, dept, now_ms()],
            )?;
            Ok(true)
        }))
        .map_err(|e| format!("{e:?}"))?;
    if !found {
        return Err(format!("пользователя {login} нет"));
    }
    println!(
        "Пароль сброшен, учётная запись разблокирована.\nЛогин: {login}\nВременный пароль: {password}"
    );
    Ok(())
}
