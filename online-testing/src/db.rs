//! Доступ к SQLite: одно соединение-писатель и несколько читателей.
//!
//! SQLite в режиме WAL пускает чтения параллельно записи, но писатель всегда
//! один. Поэтому все записи идут через один мьютекс, а чтения через небольшой
//! пул (01-tz.md, раздел 2.1). Работа с базой синхронная и выполняется в
//! `spawn_blocking`, чтобы не держать потоки tokio.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};

use crate::error::AppError;

const MIGRATIONS: &[(i64, &str, &str)] = &[
    (1, "users", include_str!("../migrations/0001_users.sql")),
    (2, "subjects", include_str!("../migrations/0002_subjects.sql")),
    (3, "questions", include_str!("../migrations/0003_questions.sql")),
    (4, "tests", include_str!("../migrations/0004_tests.sql")),
    (5, "guests", include_str!("../migrations/0005_guests.sql")),
    (6, "login_from_list", include_str!("../migrations/0006_login_from_list.sql")),
    (7, "demo_records", include_str!("../migrations/0007_demo_records.sql")),
];

pub struct Db {
    writer: Mutex<Connection>,
    readers: Vec<Mutex<Connection>>,
    next: AtomicUsize,
}

fn configure(conn: &Connection, read_only: bool) -> rusqlite::Result<()> {
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")?;
    if read_only {
        conn.execute_batch("PRAGMA query_only = 1;")?;
    } else {
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
    }
    // Поиск по ФИО без учёта регистра: встроенный lower() в SQLite знает только ASCII.
    conn.create_scalar_function(
        "ulower",
        1,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let s: Option<String> = ctx.get(0)?;
            Ok(s.map(|s| s.to_lowercase()))
        },
    )?;
    Ok(())
}

impl Db {
    /// Открывает базу, применяет миграции. `readers` — размер пула чтения.
    pub fn open(path: &Path, readers: usize) -> Result<Arc<Db>, AppError> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let mut writer = Connection::open_with_flags(path, flags)?;
        configure(&writer, false)?;
        migrate(&mut writer, path)?;
        let mut pool = Vec::with_capacity(readers.max(1));
        for _ in 0..readers.max(1) {
            let c = Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            configure(&c, true)?;
            pool.push(Mutex::new(c));
        }
        Ok(Arc::new(Db {
            writer: Mutex::new(writer),
            readers: pool,
            next: AtomicUsize::new(0),
        }))
    }

    /// Чтение на одном из соединений пула.
    pub async fn read<T, F>(self: &Arc<Self>, f: F) -> Result<T, AppError>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T, AppError> + Send + 'static,
    {
        let db = Arc::clone(self);
        tokio::task::spawn_blocking(move || {
            let n = db.readers.len();
            let start = db.next.fetch_add(1, Ordering::Relaxed);
            // Сначала ищем свободное соединение, иначе ждём «своё» по кругу.
            for i in 0..n {
                if let Ok(c) = db.readers[(start + i) % n].try_lock() {
                    return f(&c);
                }
            }
            let c = db.readers[start % n]
                .lock()
                .map_err(|_| AppError::internal("reader poisoned"))?;
            f(&c)
        })
        .await
        .map_err(|e| AppError::internal(format!("join: {e}")))?
    }

    /// Запись в короткой транзакции `BEGIN IMMEDIATE`. Ошибка в `f` откатывает всё.
    pub async fn write<T, F>(self: &Arc<Self>, f: F) -> Result<T, AppError>
    where
        T: Send + 'static,
        F: FnOnce(&Transaction<'_>) -> Result<T, AppError> + Send + 'static,
    {
        let db = Arc::clone(self);
        tokio::task::spawn_blocking(move || {
            let mut c = db
                .writer
                .lock()
                .map_err(|_| AppError::internal("writer poisoned"))?;
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let out = f(&tx)?;
            tx.commit()?;
            Ok(out)
        })
        .await
        .map_err(|e| AppError::internal(format!("join: {e}")))?
    }
}

fn migrate(conn: &mut Connection, path: &Path) -> Result<(), AppError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
           version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at INTEGER NOT NULL
         ) STRICT;",
    )?;
    let current: i64 = conn.query_row(
        "SELECT coalesce(max(version), 0) FROM schema_migrations",
        [],
        |r| r.get(0),
    )?;
    for &(version, name, sql) in MIGRATIONS.iter().filter(|m| m.0 > current) {
        // Перед изменением существующей базы делаем копию (02-db-schema.md, «Миграции»).
        if current > 0 {
            let backup = backup_path(path, version);
            conn.execute("VACUUM INTO ?1", [backup.to_string_lossy()])?;
            tracing::info!(backup = %backup.display(), "копия базы перед миграцией");
        }
        let tx = conn.transaction_with_behavior(TransactionBehavior::Exclusive)?;
        tx.execute_batch(sql)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
            rusqlite::params![version, name, crate::now_ms()],
        )?;
        tx.commit()?;
        tracing::info!(version, name, "миграция применена");
    }
    Ok(())
}

fn backup_path(path: &Path, version: i64) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(format!(".before-{version:04}-{}.bak", crate::now_ms()));
    PathBuf::from(s)
}
