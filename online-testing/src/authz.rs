//! Права доступа. Все решения «можно ли» собраны здесь, а не разбросаны по
//! обработчикам. Каждое решение принимается по данным из базы на этом
//! запросе (01-tz.md, раздел 4). Если правило не подошло, ответ «нельзя».

use rusqlite::{Connection, OptionalExtension};

use crate::auth::{Role, User};
use crate::error::AppError;

/// Пользователь, над которым совершают действие.
#[derive(Clone, Debug)]
pub struct Target {
    pub id: i64,
    pub login: String,
    pub role: Role,
    pub department_id: Option<i64>,
    pub last_name: String,
    pub first_name: String,
    pub middle_name: Option<String>,
    pub active: bool,
}

impl Target {
    pub fn full_name(&self) -> String {
        crate::text::full_name(
            &self.last_name,
            &self.first_name,
            self.middle_name.as_deref(),
        )
    }
}

pub fn load_target(c: &Connection, id: i64) -> Result<Option<Target>, AppError> {
    Ok(c.query_row(
        "SELECT id, login, role, department_id, last_name, first_name, middle_name, status
             FROM users WHERE id = ?1",
        [id],
        |r| {
            Ok(Target {
                id: r.get(0)?,
                login: r.get(1)?,
                role: r.get(2)?,
                department_id: r.get(3)?,
                last_name: r.get(4)?,
                first_name: r.get(5)?,
                middle_name: r.get(6)?,
                active: r.get::<_, String>(7)? == "active",
            })
        },
    )
    .optional()?)
}

/// Может ли `actor` сбросить пароль `target` и заблокировать его (01-tz.md, 3.2):
/// - админ: любого, кроме себя (свой пароль меняют на странице смены пароля);
/// - руководитель: преподавателей и студентов своей кафедры;
/// - преподаватель: студентов, которые есть хотя бы в одной его группе;
/// - студент: никого.
pub fn can_manage_user(c: &Connection, actor: &User, target: &Target) -> Result<bool, AppError> {
    if actor.id == target.id {
        return Ok(false);
    }
    Ok(match actor.role {
        Role::Admin => true,
        Role::Head => {
            matches!(target.role, Role::Teacher | Role::Student)
                && actor.department_id.is_some()
                && target.department_id == actor.department_id
        }
        Role::Teacher => target.role == Role::Student && teaches_student(c, actor.id, target.id)?,
        Role::Student => false,
    })
}

/// Загружает пользователя, если `actor` вправе им управлять. Иначе 404:
/// чужой и несуществующий пользователь неразличимы.
pub fn manageable_user(c: &Connection, actor: &User, id: i64) -> Result<Target, AppError> {
    let t = load_target(c, id)?.ok_or(AppError::NotFound)?;
    if can_manage_user(c, actor, &t)? {
        Ok(t)
    } else {
        Err(AppError::NotFound)
    }
}

fn teaches_student(c: &Connection, teacher_id: i64, student_id: i64) -> Result<bool, AppError> {
    Ok(c.query_row(
        "SELECT EXISTS (
           SELECT 1 FROM group_students gs
           JOIN group_teachers gt ON gt.group_id = gs.group_id
           JOIN groups g ON g.id = gs.group_id
           WHERE gs.student_id = ?1 AND gt.teacher_id = ?2 AND g.status = 'active')",
        [student_id, teacher_id],
        |r| r.get(0),
    )?)
}

/// Кафедру видят админ (любую) и её руководители.
pub fn can_view_department(actor: &User, department_id: i64) -> bool {
    match actor.role {
        Role::Admin => true,
        Role::Head => actor.department_id == Some(department_id),
        _ => false,
    }
}

/// Создавать преподавателей на кафедре могут админ и руководитель этой кафедры.
pub fn can_create_teacher(actor: &User, department_id: i64) -> bool {
    can_view_department(actor, department_id)
}

/// Руководителей создаёт и меняет кафедры только админ.
pub fn is_admin(actor: &User) -> bool {
    actor.role == Role::Admin
}

#[derive(Clone, Debug)]
pub struct GroupScope {
    pub id: i64,
    pub name: String,
    pub owner_id: i64,
    pub department_id: i64,
    /// Добавлять преподавателей: владелец группы, руководитель кафедры, админ.
    pub can_add_teachers: bool,
}

/// Доступ к группе: преподаватель группы, руководитель её кафедры, админ.
/// Остальным группа «не существует».
pub fn group_scope(c: &Connection, actor: &User, group_id: i64) -> Result<GroupScope, AppError> {
    let g = c
        .query_row(
            "SELECT id, name, owner_id, department_id FROM groups WHERE id = ?1 AND status = 'active'",
            [group_id],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)),
        )
        .optional()?
        .ok_or(AppError::NotFound)?;
    let (id, name, owner_id, department_id) = g;
    let dept_power = match actor.role {
        Role::Admin => true,
        Role::Head => actor.department_id == Some(department_id),
        _ => false,
    };
    let member = matches!(actor.role, Role::Teacher | Role::Head)
        && c.query_row(
            "SELECT EXISTS (SELECT 1 FROM group_teachers WHERE group_id = ?1 AND teacher_id = ?2)",
            [id, actor.id],
            |r| r.get::<_, bool>(0),
        )?;
    if !(dept_power || member) {
        return Err(AppError::NotFound);
    }
    Ok(GroupScope {
        id,
        name,
        owner_id,
        department_id,
        can_add_teachers: dept_power || owner_id == actor.id,
    })
}

/// Создают группы преподаватели и руководители: группа принадлежит создателю.
pub fn can_create_group(actor: &User) -> bool {
    matches!(actor.role, Role::Teacher | Role::Head)
}

/// Журнал аудита: админ весь, руководитель по своей кафедре.
pub fn audit_scope(actor: &User) -> Option<Option<i64>> {
    match actor.role {
        Role::Admin => Some(None),
        Role::Head => actor.department_id.map(Some),
        _ => None,
    }
}

/// Предметы кафедры: что можно делать с ними (01-tz.md, 3.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubjectRights {
    /// Создавать, переименовывать, убирать в архив: админ и руководители кафедры.
    pub edit: bool,
    /// Темы внутри предмета: ещё и преподаватели кафедры [Д], им темы нужны для вопросов.
    pub edit_topics: bool,
}

/// Список предметов кафедры видят админ, руководители и преподаватели этой кафедры.
pub fn subject_rights(actor: &User, department_id: i64) -> Option<SubjectRights> {
    match actor.role {
        Role::Admin => Some(SubjectRights { edit: true, edit_topics: true }),
        Role::Head if actor.department_id == Some(department_id) => {
            Some(SubjectRights { edit: true, edit_topics: true })
        }
        Role::Teacher if actor.department_id == Some(department_id) => {
            Some(SubjectRights { edit: false, edit_topics: true })
        }
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct SubjectScope {
    pub id: i64,
    pub department_id: i64,
    pub name_ru: String,
    pub name_uz: Option<String>,
    pub name_en: Option<String>,
    pub archived: bool,
    pub rights: SubjectRights,
}

/// Предмет, если `actor` его видит. Иначе 404.
pub fn subject_scope(c: &Connection, actor: &User, subject_id: i64) -> Result<SubjectScope, AppError> {
    let s = c
        .query_row(
            "SELECT id, department_id, name_ru, name_uz, name_en, status FROM subjects WHERE id = ?1",
            [subject_id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)? == "archived",
                ))
            },
        )
        .optional()?
        .ok_or(AppError::NotFound)?;
    let rights = subject_rights(actor, s.1).ok_or(AppError::NotFound)?;
    Ok(SubjectScope {
        id: s.0,
        department_id: s.1,
        name_ru: s.2,
        name_uz: s.3,
        name_en: s.4,
        archived: s.5,
        rights,
    })
}

/// Импорт студентов: преподаватели и руководители, в свои группы.
/// Администратор студентов напрямую не создаёт (README, «Допущения»).
pub fn can_import_students(actor: &User) -> bool {
    matches!(actor.role, Role::Teacher | Role::Head) && actor.department_id.is_some()
}
