//! Создание администратора: командой `create-admin` и при старте сервера на
//! хостинге, где консоли нет и пароль приходит через переменные окружения.

use rusqlite::Transaction;

use crate::auth::Role;
use crate::error::AppError;
use crate::text::{Fio, normalize_login, parse_fio};

pub struct NewAdmin {
    pub login: String,
    pub fio: Fio,
}

impl NewAdmin {
    pub fn parse(login: &str, fio: &str) -> Result<NewAdmin, String> {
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
        Ok(NewAdmin { login, fio })
    }
}

/// `temporary` — пароль временный, при первом входе система попросит его сменить.
pub fn insert_admin(
    tx: &Transaction<'_>,
    admin: &NewAdmin,
    hash: &str,
    temporary: bool,
    now: i64,
) -> Result<(), AppError> {
    let taken: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM users WHERE login = ?1)",
        [&admin.login],
        |r| r.get(0),
    )?;
    if taken {
        return Err(AppError::BadRequest);
    }
    tx.execute(
        "INSERT INTO users (login, password_hash, role, last_name, first_name, middle_name,
                            must_change_password, created_at, password_changed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
        rusqlite::params![
            admin.login,
            hash,
            Role::Admin.as_str(),
            admin.fio.last,
            admin.fio.first,
            admin.fio.middle,
            temporary,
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
}

pub fn has_admin(c: &rusqlite::Connection) -> Result<bool, AppError> {
    Ok(c.query_row(
        "SELECT EXISTS (SELECT 1 FROM users WHERE role = 'admin')",
        [],
        |r| r.get(0),
    )?)
}
