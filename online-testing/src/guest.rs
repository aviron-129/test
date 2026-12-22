//! Гости в демо-базе: сессии, студенты гостей, уборка. HTTP-часть в `web/guest.rs`,
//! наполнение базы в `demo.rs`.

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::auth::Role;
use crate::error::{AppError, AppResult};
use crate::i18n::Lang;
use crate::now_ms;

/// Сколько гостей может быть одновременно.
const MAX_GUESTS: i64 = 500;
/// Сколько раз за час можно войти гостем с одного адреса: за одним адресом
/// может сидеть целая аудитория, поэтому запас большой.
const MAX_PER_IP_HOUR: i64 = 100;
/// Сколько попыток может начать один гость на одной кафедре.
const MAX_ATTEMPTS: i64 = 50;

/// Новый гость: сессия от имени администратора демо-базы. Возвращает токен для cookie.
pub fn enter(tx: &Transaction<'_>, ip: &str, user_agent: &str, lang: Lang) -> AppResult<[u8; 32]> {
    let total: i64 = tx.query_row("SELECT count(*) FROM guest_sessions", [], |r| r.get(0))?;
    let from_ip: i64 = tx.query_row(
        "SELECT count(*) FROM sessions WHERE ip = ?1 AND created_at > ?2",
        params![ip, now_ms() - 3_600_000],
        |r| r.get(0),
    )?;
    if total >= MAX_GUESTS || (!ip.is_empty() && from_ip >= MAX_PER_IP_HOUR) {
        return Err(AppError::RateLimited);
    }
    let admin: i64 = tx.query_row("SELECT min(id) FROM users WHERE role = 'admin'", [], |r| r.get(0))?;
    let token = crate::auth::create_session(tx, admin, ip, user_agent)?;
    tx.execute(
        "INSERT INTO guest_sessions (token_hash, guest_no, lang, department_id)
         VALUES (?1, (SELECT coalesce(max(guest_no), 0) + 1 FROM guest_sessions), ?2, (SELECT min(id) FROM departments))",
        params![&crate::security::sha256(&token)[..], lang.code()],
    )?;
    Ok(token)
}

/// Кафедра, которую гость смотрит сейчас.
pub fn department(c: &Connection, token_hash: &[u8; 32]) -> AppResult<i64> {
    Ok(c.query_row("SELECT department_id FROM guest_sessions WHERE token_hash = ?1", [&token_hash[..]], |r| r.get(0))?)
}

/// Кем стать: роль и кафедра или конкретный руководитель или преподаватель.
pub enum As {
    Role(Role, i64),
    Staff(i64),
}

/// Гость продолжает работу от имени другого демо-пользователя.
pub fn switch(tx: &Transaction<'_>, token_hash: &[u8; 32], guest_no: i64, to: As) -> AppResult<()> {
    let first = |role: Role, dept: i64| {
        tx.query_row(
            "SELECT id FROM users WHERE role = ?1 AND department_id = ?2 ORDER BY id LIMIT 1",
            params![role.as_str(), dept],
            |r| r.get::<_, i64>(0),
        )
        .optional()
    };
    let (user, dept) = match to {
        As::Role(Role::Admin, dept) => (
            tx.query_row("SELECT id FROM users WHERE role = 'admin' ORDER BY id LIMIT 1", [], |r| r.get(0)).optional()?,
            dept,
        ),
        As::Role(Role::Student, dept) => (Some(own_student(tx, guest_no, dept)?), dept),
        As::Role(role, dept) => (first(role, dept)?, dept),
        // Студентом становятся только своим: чужие попытки не продолжить.
        As::Staff(id) => tx
            .query_row(
                "SELECT id, department_id FROM users WHERE id = ?1 AND role IN ('head','teacher')",
                [id],
                |r| Ok((Some(r.get(0)?), r.get(1)?)),
            )
            .optional()?
            .ok_or(AppError::NotFound)?,
    };
    let user = user.ok_or(AppError::NotFound)?;
    tx.execute("UPDATE sessions SET user_id = ?2 WHERE token_hash = ?1", params![&token_hash[..], user])?;
    tx.execute("UPDATE guest_sessions SET department_id = ?2 WHERE token_hash = ?1", params![&token_hash[..], dept])?;
    Ok(())
}

/// Студент этого гостя на кафедре; при первом обращении создаётся и попадает
/// в первую группу, которой назначены все тесты кафедры.
fn own_student(tx: &Transaction<'_>, guest_no: i64, dept: i64) -> AppResult<i64> {
    if let Some(id) = tx
        .query_row(
            "SELECT student_id FROM guest_students WHERE guest_no = ?1 AND department_id = ?2",
            [guest_no, dept],
            |r| r.get(0),
        )
        .optional()?
    {
        return Ok(id);
    }
    let (group, owner): (i64, i64) = tx
        .query_row("SELECT id, owner_id FROM groups WHERE department_id = ?1 ORDER BY id LIMIT 1", [dept], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?
        .ok_or(AppError::NotFound)?;
    let now = now_ms();
    tx.execute(
        "INSERT INTO users (login, password_hash, role, department_id, last_name, first_name, must_change_password,
                            created_by, created_at, password_changed_at, last_login_at)
         VALUES (?1, ?2, 'student', ?3, ?4, 'Демо', 0, ?5, ?6, ?6, ?6)",
        params![format!("guest-{guest_no}-{dept}"), crate::demo::NO_PASSWORD, dept, format!("Гость-{guest_no}"), owner, now],
    )?;
    let id = tx.last_insert_rowid();
    // Сначала пометка гостя, потом группа: в списках он не появляется ни на миг.
    tx.execute("INSERT INTO guest_students (student_id, guest_no, department_id) VALUES (?1, ?2, ?3)", [id, guest_no, dept])?;
    tx.execute("INSERT INTO group_students (group_id, student_id, added_at) VALUES (?1, ?2, ?3)", [group, id, now])?;
    Ok(id)
}

pub fn set_lang(tx: &Transaction<'_>, token_hash: &[u8; 32], lang: Lang) -> AppResult<usize> {
    Ok(tx.execute("UPDATE guest_sessions SET lang = ?2 WHERE token_hash = ?1", params![&token_hash[..], lang.code()])?)
}

/// Попытку сделал другой гость. Его ответы — текст постороннего человека,
/// показывать их остальным нельзя.
pub fn is_other_guest(c: &Connection, me: Option<i64>, student: i64) -> AppResult<bool> {
    Ok(c.query_row(
        "SELECT EXISTS (SELECT 1 FROM guest_students WHERE student_id = ?1 AND guest_no IS NOT ?2)",
        params![student, me],
        |r| r.get(0),
    )?)
}

pub fn too_many_attempts(c: &Connection, student: i64) -> AppResult<bool> {
    let n: i64 = c.query_row("SELECT count(*) FROM attempts WHERE student_id = ?1", [student], |r| r.get(0))?;
    Ok(n >= MAX_ATTEMPTS)
}

/// Удаляет студентов ушедших гостей вместе с попытками.
pub fn purge(tx: &Transaction<'_>) -> AppResult<usize> {
    let gone: Vec<i64> = tx
        .prepare_cached("SELECT student_id FROM guest_students WHERE guest_no NOT IN (SELECT guest_no FROM guest_sessions)")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for id in &gone {
        for sql in [
            "DELETE FROM assignment_results WHERE student_id = ?1",
            "DELETE FROM attempts WHERE student_id = ?1",
            "DELETE FROM group_students WHERE student_id = ?1",
            "DELETE FROM users WHERE id = ?1",
        ] {
            tx.execute(sql, [id])?;
        }
    }
    Ok(gone.len())
}
