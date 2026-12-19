//! Запуск сервера и консольные команды.
//!
//! zaochka-test serve [--db data/app.db] [--addr 127.0.0.1:8080] [--secure-cookies] [--emblem файл.svg]
//! zaochka-test create-admin <логин> "<Фамилия Имя Отчество>" [--db …]
//! zaochka-test reset-password <логин> [--db …]

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rusqlite::OptionalExtension;
use tracing_subscriber::EnvFilter;
use zaochka_test::auth::Role;
use zaochka_test::db::Db;
use zaochka_test::error::AppError;
use zaochka_test::security::{generate_password, hash_password_sync};
use zaochka_test::text::{normalize_login, parse_fio};
use zaochka_test::{AppState, Config, now_ms, spawn_attempt_sweeper, spawn_housekeeping, web};

const USAGE: &str = "Использование:
  zaochka-test serve [--db data/app.db] [--addr 127.0.0.1:8080] [--secure-cookies] [--emblem файл.svg]
  zaochka-test create-admin <логин> \"<Фамилия Имя Отчество>\" [--db data/app.db]
  zaochka-test reset-password <логин> [--db data/app.db]";

struct Args {
    cmd: String,
    positional: Vec<String>,
    db: PathBuf,
    addr: SocketAddr,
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
        addr: "127.0.0.1:8080".parse().expect("адрес по умолчанию"),
        secure_cookies: false,
        emblem: None,
    };
    while let Some(x) = it.next() {
        match x.as_str() {
            "--db" => a.db = it.next().ok_or("после --db нужен путь")?.into(),
            "--addr" => {
                a.addr = it
                    .next()
                    .ok_or("после --addr нужен адрес")?
                    .parse()
                    .map_err(|e| format!("--addr: {e}"))?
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

fn serve(args: Args) -> Result<(), String> {
    let db = open_db(&args.db)?;
    let emblem_svg = match &args.emblem {
        Some(p) => Some(std::fs::read(p).map_err(|e| format!("эмблема {}: {e}", p.display()))?),
        None => None,
    };
    let state = AppState::new(
        db,
        Config {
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
        },
    );
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async move {
        spawn_housekeeping(state.clone());
        spawn_attempt_sweeper(state.clone());
        let app = web::router(state).into_make_service_with_connect_info::<SocketAddr>();
        let listener = tokio::net::TcpListener::bind(args.addr)
            .await
            .map_err(|e| format!("не занять адрес {}: {e}", args.addr))?;
        tracing::info!(addr = %args.addr, db = %args.db.display(), "сервер запущен");
        if !args.secure_cookies && !args.addr.ip().is_loopback() {
            tracing::warn!("сервер слушает сеть без HTTPS: пароли и cookie идут открытым текстом");
        }
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
                tracing::info!("остановка по Ctrl+C");
            })
            .await
            .map_err(|e| e.to_string())
    })
}

fn create_admin(args: Args) -> Result<(), String> {
    let [login, fio] = args.positional.as_slice() else {
        return Err(format!("нужны логин и ФИО\n\n{USAGE}"));
    };
    let login = normalize_login(login);
    if !(3..=64).contains(&login.len())
        || !login
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c))
    {
        return Err(
            "логин: от 3 до 64 знаков, латиница, цифры, точка, дефис, подчёркивание".into(),
        );
    }
    let fio = parse_fio(fio).ok_or("ФИО: нужны хотя бы фамилия и имя")?;
    let db = open_db(&args.db)?;
    let password = generate_password();
    let hash = hash_password_sync(&password).map_err(|e| format!("{e:?}"))?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let login2 = login.clone();
    rt.block_on(db.write(move |tx| {
        let taken: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM users WHERE login = ?1)",
            [&login2],
            |r| r.get(0),
        )?;
        if taken {
            return Err(AppError::BadRequest);
        }
        let now = now_ms();
        tx.execute(
            "INSERT INTO users (login, password_hash, role, last_name, first_name, middle_name,
                                must_change_password, created_at, password_changed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
            rusqlite::params![
                login2,
                hash,
                Role::Admin.as_str(),
                fio.last,
                fio.first,
                fio.middle,
                now
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO audit_log (actor_id, action, target_user_id, detail, created_at)
             VALUES (NULL, 'user_create', ?1, '{\"role\":\"admin\"}', ?2)",
            rusqlite::params![id, now],
        )?;
        Ok(())
    }))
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
