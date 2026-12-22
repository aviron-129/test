//! Кафедры: список (админ), страница кафедры (админ и её руководители),
//! создание руководителей и преподавателей.

use std::sync::Arc;

use askama::Template;
use axum::Form;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Redirect, Response};
use rusqlite::OptionalExtension;
use serde::Deserialize;

use super::{Ctx, NewUser, PersonRow, audit, ctx, insert_user, render};
use crate::auth::{Auth, Role};
use crate::authz;
use crate::error::{AppError, AppResult};
use crate::i18n::pick;
use crate::security::{generate_password, hash_password};
use crate::text::{full_name, login_base, parse_fio, short_name};
use crate::{AppState, Flash, now_ms};

pub struct DeptRow {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub heads: Vec<(String, String)>,
    pub teachers: i64,
    pub students: i64,
}

#[derive(Template)]
#[template(path = "admin_departments.html")]
struct DepartmentsPage {
    c: Ctx,
    rows: Vec<DeptRow>,
    total_teachers: i64,
    total_students: i64,
}

pub async fn departments_page(
    State(state): State<Arc<AppState>>,
    auth: Auth,
) -> AppResult<Response> {
    if !authz::is_admin(&auth.user) {
        return Err(AppError::NotFound);
    }
    let lang = auth.user.lang;
    let rows = state
        .db
        .read(move |c| {
            let mut st = c.prepare_cached("SELECT id, code, name_ru, name_uz, name_en FROM departments ORDER BY name_ru")?;
            let mut rows: Vec<DeptRow> = st
                .query_map([], |r| {
                    let (ru, uz, en): (String, Option<String>, Option<String>) = (r.get(2)?, r.get(3)?, r.get(4)?);
                    Ok(DeptRow {
                        id: r.get(0)?,
                        code: r.get(1)?,
                        name: pick(lang, &ru, uz.as_deref(), en.as_deref()).into_owned(),
                        heads: Vec::new(),
                        teachers: 0,
                        students: 0,
                    })
                })?
                .collect::<Result<_, _>>()?;
            // Руководители и счётчики двумя запросами на все кафедры, без запроса на строку.
            let mut st = c.prepare_cached(
                "SELECT department_id, last_name, first_name, middle_name, login FROM users
                 WHERE role = 'head' AND status = 'active' ORDER BY last_name, first_name",
            )?;
            let heads = st.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    full_name(&r.get::<_, String>(1)?, &r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?.as_deref()),
                    r.get::<_, String>(4)?,
                ))
            })?;
            for h in heads {
                let (d, name, login) = h?;
                if let Some(row) = rows.iter_mut().find(|x| x.id == d) {
                    row.heads.push((name, login));
                }
            }
            let mut st = c.prepare_cached(
                "SELECT department_id, role, count(*) FROM users
                 WHERE role IN ('teacher','student') AND status = 'active' GROUP BY department_id, role",
            )?;
            let counts = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
            for x in counts {
                let (d, role, n) = x?;
                if let Some(row) = rows.iter_mut().find(|x| x.id == d) {
                    if role == "teacher" { row.teachers = n } else { row.students = n }
                }
            }
            Ok(rows)
        })
        .await?;
    let total_teachers = rows.iter().map(|r| r.teachers).sum();
    let total_students = rows.iter().map(|r| r.students).sum();
    render(&DepartmentsPage {
        c: ctx(&state, &auth, "/admin"),
        rows,
        total_teachers,
        total_students,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateDepartmentForm {
    #[serde(rename = "_csrf")]
    csrf: String,
    code: String,
    name_ru: String,
    #[serde(default)]
    name_uz: String,
    #[serde(default)]
    name_en: String,
    head_fio: String,
}

pub(super) fn opt(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

pub(super) fn valid_name(s: &str) -> bool {
    let n = s.trim().chars().count();
    (1..=200).contains(&n)
}

fn valid_code(s: &str) -> bool {
    let n = s.chars().count();
    (1..=16).contains(&n)
        && s.chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
}

pub async fn create_department(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Form(f): Form<CreateDepartmentForm>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    if !authz::is_admin(&auth.user) {
        return Err(AppError::NotFound);
    }
    let back = Redirect::to("/admin").into_response();
    let code = f.code.trim().to_owned();
    let err = |key: &'static str| {
        state.push_flash(&auth.token_hash, Flash::Error { key });
        Ok(Redirect::to("/admin").into_response())
    };
    if !valid_code(&code) {
        return err("err-dept-code");
    }
    let names_ok = valid_name(&f.name_ru)
        && [&f.name_uz, &f.name_en]
            .iter()
            .all(|n| n.trim().is_empty() || valid_name(n));
    if !names_ok {
        return err("err-dept-name");
    }
    let Some(fio) = parse_fio(&f.head_fio) else {
        return err("err-fio");
    };
    let password = generate_password();
    let hash = hash_password(password.clone()).await?;
    let actor = auth.user.id;
    let (name_ru, name_uz, name_en) = (
        f.name_ru.trim().to_owned(),
        opt(&f.name_uz),
        opt(&f.name_en),
    );
    let fio_for_tx = parse_fio(&f.head_fio).expect("уже проверено");
    let res = state
        .db
        .write(move |tx| {
            let taken: bool =
                tx.query_row("SELECT EXISTS (SELECT 1 FROM departments WHERE code = ?1)", [&code], |r| r.get(0))?;
            if taken {
                return Ok(None);
            }
            tx.execute(
                "INSERT INTO departments (code, name_ru, name_uz, name_en, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![code, name_ru, name_uz, name_en, now_ms()],
            )?;
            let dept = tx.last_insert_rowid();
            audit(tx, Some(actor), "department_create", None, Some(dept), Some(serde_json::json!({ "code": code })))?;
            let (_, login) = insert_user(
                tx,
                NewUser {
                    role: Role::Head,
                    department_id: Some(dept),
                    login_base: login_base(&fio_for_tx, None),
                    fio: &fio_for_tx,
                    password_hash: hash,
                    created_by: actor,
                },
            )?;
            Ok(Some(login))
        })
        .await?;
    match res {
        None => err("err-dept-code-taken"),
        Some(login) => {
            state.push_flash(
                &auth.token_hash,
                Flash::NewPassword {
                    name: full_name(&fio.last, &fio.first, fio.middle.as_deref()),
                    login,
                    password,
                },
            );
            Ok(back)
        }
    }
}

pub struct TeacherRow {
    pub person: PersonRow,
    pub groups: i64,
    pub students: i64,
}

pub struct GroupRow {
    pub id: i64,
    pub name: String,
    pub owner: String,
    pub students: i64,
}

#[derive(Template)]
#[template(path = "department.html")]
struct DepartmentPage {
    c: Ctx,
    id: i64,
    code: String,
    name: String,
    name_ru: String,
    name_uz: String,
    name_en: String,
    is_admin: bool,
    heads: Vec<PersonRow>,
    teachers: Vec<TeacherRow>,
    groups: Vec<GroupRow>,
    students_total: i64,
    /// Можно добавить вымышленных: включён DEMO_LOGIN и есть преподаватели без групп.
    demo_add: bool,
    demo: Option<i64>,
}

pub async fn department_page(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    if !authz::can_view_department(&auth.user, id) {
        return Err(AppError::NotFound);
    }
    let lang = auth.user.lang;
    let actor = auth.user.clone();
    let c = ctx(&state, &auth, &format!("/departments/{id}"));
    let t = c.t;
    let data = state
        .db
        .read(move |c| {
            let Some((code, ru, uz, en)) = c
                .query_row("SELECT code, name_ru, name_uz, name_en FROM departments WHERE id = ?1", [id], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                    ))
                })
                .optional()?
            else {
                return Err(AppError::NotFound);
            };
            let mut heads = Vec::new();
            let mut st = c.prepare_cached(
                "SELECT id, last_name, first_name, middle_name, login, last_login_at, status
                 FROM users WHERE department_id = ?1 AND role = 'head' ORDER BY last_name, first_name",
            )?;
            for r in st.query_map([id], person_cols)? {
                let (pid, name, login, last, active) = r?;
                heads.push(PersonRow {
                    can_manage: actor.role == Role::Admin,
                    id: pid,
                    name,
                    login,
                    role_label: t.get("role-head"),
                    place: String::new(),
                    last_login: last,
                    active,
                });
            }
            let mut teachers = Vec::new();
            let mut st = c.prepare_cached(
                "SELECT u.id, u.last_name, u.first_name, u.middle_name, u.login, u.last_login_at, u.status,
                   (SELECT count(*) FROM group_teachers gt JOIN groups g ON g.id = gt.group_id
                     WHERE gt.teacher_id = u.id AND g.status = 'active'),
                   (SELECT count(DISTINCT gs.student_id) FROM group_teachers gt
                     JOIN group_students gs ON gs.group_id = gt.group_id
                     JOIN groups g ON g.id = gt.group_id
                     WHERE gt.teacher_id = u.id AND g.status = 'active')
                 FROM users u WHERE u.department_id = ?1 AND u.role = 'teacher'
                 ORDER BY u.status, u.last_name, u.first_name",
            )?;
            for r in st.query_map([id], |r| Ok((person_cols(r)?, r.get::<_, i64>(7)?, r.get::<_, i64>(8)?)))? {
                let ((pid, name, login, last, active), groups, students) = r?;
                teachers.push(TeacherRow {
                    person: PersonRow {
                        can_manage: true, // админ или руководитель этой кафедры: проверено выше
                        id: pid,
                        name,
                        login,
                        role_label: t.get("role-teacher"),
                        place: String::new(),
                        last_login: last,
                        active,
                    },
                    groups,
                    students,
                });
            }
            let mut st = c.prepare_cached(
                "SELECT g.id, g.name, o.last_name, o.first_name, o.middle_name,
                   (SELECT count(*) FROM group_students gs WHERE gs.group_id = g.id)
                 FROM groups g JOIN users o ON o.id = g.owner_id
                 WHERE g.department_id = ?1 AND g.status = 'active' ORDER BY g.name",
            )?;
            let groups = st
                .query_map([id], |r| {
                    Ok(GroupRow {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        owner: short_name(&r.get::<_, String>(2)?, &r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?.as_deref()),
                        students: r.get(5)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let students_total: i64 = c.query_row(
                "SELECT count(*) FROM users WHERE department_id = ?1 AND role = 'student' AND status = 'active'",
                [id],
                |r| r.get(0),
            )?;
            let demo = crate::demo::count(c, id)?;
            Ok((code, ru, uz, en, heads, teachers, groups, students_total, demo))
        })
        .await?;
    let (code, ru, uz, en, heads, teachers, groups, students_total, demo) = data;
    render(&DepartmentPage {
        id,
        name: pick(lang, &ru, uz.as_deref(), en.as_deref()).into_owned(),
        code,
        name_ru: ru,
        name_uz: uz.unwrap_or_default(),
        name_en: en.unwrap_or_default(),
        is_admin: authz::is_admin(&auth.user),
        demo_add: state.cfg.demo_login && teachers.iter().any(|t| t.person.active && t.groups == 0),
        demo,
        heads,
        teachers,
        groups,
        students_total,
        c,
    })
}

type PersonCols = (i64, String, String, Option<i64>, bool);

/// Общие столбцы: id, ФИО (3 столбца), логин, последний вход, статус.
pub fn person_cols(r: &rusqlite::Row<'_>) -> rusqlite::Result<PersonCols> {
    Ok((
        r.get(0)?,
        full_name(
            &r.get::<_, String>(1)?,
            &r.get::<_, String>(2)?,
            r.get::<_, Option<String>>(3)?.as_deref(),
        ),
        r.get(4)?,
        r.get(5)?,
        r.get::<_, String>(6)? == "active",
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditDepartmentForm {
    #[serde(rename = "_csrf")]
    csrf: String,
    /// Нет поля — сокращение не меняется.
    code: Option<String>,
    name_ru: String,
    #[serde(default)]
    name_uz: String,
    #[serde(default)]
    name_en: String,
}

pub async fn edit_department(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
    Form(f): Form<EditDepartmentForm>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    if !authz::is_admin(&auth.user) {
        return Err(AppError::NotFound);
    }
    let to = format!("/departments/{id}");
    // С ошибкой возвращаемся к открытой форме, а не к свёрнутой.
    let err = |key: &'static str| {
        state.push_flash(&auth.token_hash, Flash::Error { key });
        Ok(Redirect::to(&format!("{to}#edit")).into_response())
    };
    let code = f.code.map(|c| c.trim().to_owned());
    if code.as_deref().is_some_and(|c| !valid_code(c)) {
        return err("err-dept-code");
    }
    let names_ok = valid_name(&f.name_ru)
        && [&f.name_uz, &f.name_en]
            .iter()
            .all(|n| n.trim().is_empty() || valid_name(n));
    if !names_ok {
        return err("err-dept-name");
    }
    let actor = auth.user.id;
    let (ru, uz, en) = (
        f.name_ru.trim().to_owned(),
        opt(&f.name_uz),
        opt(&f.name_en),
    );
    let n = state
        .db
        .write(move |tx| {
            let taken: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM departments WHERE code = ?1 AND id <> ?2)",
                rusqlite::params![code, id],
                |r| r.get(0),
            )?;
            if taken {
                return Ok(None);
            }
            let n = tx.execute(
                "UPDATE departments SET name_ru = ?1, name_uz = ?2, name_en = ?3, code = coalesce(?4, code) WHERE id = ?5",
                rusqlite::params![ru, uz, en, code, id],
            )?;
            if n == 1 {
                audit(
                    tx,
                    Some(actor),
                    "department_update",
                    None,
                    Some(id),
                    Some(serde_json::json!({ "name": ru, "code": code })),
                )?;
            }
            Ok(Some(n))
        })
        .await?;
    match n {
        None => return err("err-dept-code-taken"),
        Some(0) => return Err(AppError::NotFound),
        Some(_) => {}
    }
    state.push_flash(
        &auth.token_hash,
        Flash::Notice {
            key: "saved",
            arg: None,
        },
    );
    Ok(Redirect::to(&to).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FioForm {
    #[serde(rename = "_csrf")]
    pub csrf: String,
    pub fio: String,
}

async fn create_staff(
    state: Arc<AppState>,
    auth: Auth,
    dept: i64,
    role: Role,
    f: FioForm,
) -> AppResult<Response> {
    let to = format!("/departments/{dept}");
    let Some(fio) = parse_fio(&f.fio) else {
        state.push_flash(&auth.token_hash, Flash::Error { key: "err-fio" });
        return Ok(Redirect::to(&to).into_response());
    };
    let exists = state
        .db
        .read(move |c| {
            Ok(c.query_row(
                "SELECT EXISTS (SELECT 1 FROM departments WHERE id = ?1)",
                [dept],
                |r| r.get::<_, bool>(0),
            )?)
        })
        .await?;
    if !exists {
        return Err(AppError::NotFound);
    }
    let password = generate_password();
    let hash = hash_password(password.clone()).await?;
    let actor = auth.user.id;
    let name = full_name(&fio.last, &fio.first, fio.middle.as_deref());
    let (_, login) = state
        .db
        .write(move |tx| {
            insert_user(
                tx,
                NewUser {
                    role,
                    department_id: Some(dept),
                    login_base: login_base(&fio, None),
                    fio: &fio,
                    password_hash: hash,
                    created_by: actor,
                },
            )
        })
        .await?;
    state.push_flash(
        &auth.token_hash,
        Flash::NewPassword {
            name,
            login,
            password,
        },
    );
    Ok(Redirect::to(&to).into_response())
}

pub async fn create_head(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
    Form(f): Form<FioForm>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    if !authz::is_admin(&auth.user) {
        return Err(AppError::NotFound);
    }
    create_staff(state, auth, id, Role::Head, f).await
}

pub async fn create_teacher(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
    Form(f): Form<FioForm>,
) -> AppResult<Response> {
    auth.check_csrf(&f.csrf)?;
    if !authz::can_create_teacher(&auth.user, id) {
        return Err(AppError::NotFound);
    }
    create_staff(state, auth, id, Role::Teacher, f).await
}
