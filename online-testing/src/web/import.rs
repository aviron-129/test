//! Импорт студентов из Excel и CSV: загрузка, сопоставление колонок,
//! предпросмотр с ошибками, создание одной транзакцией, файл с паролями
//! (01-tz.md, 5.8; 03-screens-api.md, «Импорт студентов»).

use std::collections::HashMap;
use std::sync::Arc;

use askama::Template;
use axum::Form;
use axum::body::Body;
use axum::extract::{Multipart, Path, Query, RawQuery, State};
use axum::http::header;
use axum::response::{IntoResponse, Redirect, Response};
use rusqlite::{Connection, OptionalExtension};
use serde::Deserialize;

use super::{Ctx, audit, ctx, insert_user, render, NewUser};
use crate::auth::{Auth, Role, User};
use crate::authz::{self, group_scope};
use crate::error::{AppError, AppResult};
use crate::import::{self as imp, Candidate, Enc, Field, Mapping, ReadOpts, Table};
use crate::security::{generate_password, hash_password, hex, random_bytes};
use crate::text::{Fio, full_name, login_base};
use crate::{AppState, Flash, now_ms};

fn require(auth: &Auth) -> AppResult<()> {
    if authz::can_import_students(&auth.user) {
        Ok(())
    } else {
        Err(AppError::NotFound)
    }
}

/// Группы, в которые человек может добавлять студентов: где он преподаватель,
/// а руководитель ещё и все группы кафедры.
fn my_groups(c: &Connection, me: &User) -> AppResult<Vec<(i64, String)>> {
    let mut st = c.prepare_cached(
        "SELECT g.id, g.name FROM groups g
         WHERE g.status = 'active' AND (
           EXISTS (SELECT 1 FROM group_teachers gt WHERE gt.group_id = g.id AND gt.teacher_id = ?1)
           OR (?2 = 'head' AND g.department_id = ?3))
         ORDER BY g.name",
    )?;
    let v = st
        .query_map(rusqlite::params![me.id, me.role.as_str(), me.department_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(v)
}

// ---------------------------------------------------------------------------
// Шаг 1: загрузка файла
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "import_upload.html")]
struct UploadPage {
    c: Ctx,
    group: Option<i64>,
    max_mb: usize,
    max_rows: usize,
}

#[derive(Deserialize)]
pub struct GroupQuery {
    group: Option<i64>,
}

pub async fn upload_page(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Query(q): Query<GroupQuery>,
) -> AppResult<Response> {
    require(&auth)?;
    render(&UploadPage {
        c: ctx(&state, &auth, "/import"),
        group: q.group,
        max_mb: imp::MAX_BYTES / 1024 / 1024,
        max_rows: imp::MAX_ROWS,
    })
}

pub async fn upload(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    mut mp: Multipart,
) -> AppResult<Response> {
    require(&auth)?;
    let mut csrf = None;
    let mut group = None;
    let mut file: Option<(String, Vec<u8>)> = None;
    while let Some(field) = mp.next_field().await.map_err(|_| AppError::BadRequest)? {
        match field.name().unwrap_or("") {
            "_csrf" => csrf = Some(field.text().await.map_err(|_| AppError::BadRequest)?),
            "group" => group = field.text().await.ok().and_then(|s| s.parse::<i64>().ok()),
            "file" => {
                // CSRF идёт в форме первым: файл от чужого сайта даже не читаем.
                auth.check_csrf(csrf.as_deref().unwrap_or(""))?;
                let name = field.file_name().unwrap_or("file").chars().take(120).collect::<String>();
                let bytes = field.bytes().await.map_err(|_| AppError::BadRequest)?;
                file = Some((name, bytes.to_vec()));
            }
            _ => return Err(AppError::BadRequest),
        }
    }
    auth.check_csrf(csrf.as_deref().unwrap_or(""))?;
    let back = match group {
        Some(g) => format!("/import?group={g}"),
        None => "/import".to_owned(),
    };
    let Some((name, bytes)) = file.filter(|(_, b)| !b.is_empty()) else {
        state.push_flash(&auth.token_hash, Flash::Error { key: "imp-err-empty" });
        return Ok(Redirect::to(&back).into_response());
    };
    // Файл читаем сразу: битый или пустой отклоняется на этом шаге.
    let bytes = Arc::new(bytes);
    let b2 = bytes.clone();
    let checked = tokio::task::spawn_blocking(move || imp::read(&b2, ReadOpts::default()).map(|_| ()))
        .await
        .map_err(|e| AppError::internal(format!("join: {e}")))?;
    if let Err(e) = checked {
        state.push_flash(&auth.token_hash, Flash::Error { key: e.key() });
        return Ok(Redirect::to(&back).into_response());
    }
    let token = hex(&random_bytes::<16>());
    state.imports.put_draft(
        token.clone(),
        imp::Draft {
            owner: auth.user.id,
            created: std::time::Instant::now(),
            filename: name,
            bytes,
        },
    );
    let mut to = format!("/import/{token}");
    if let Some(g) = group {
        to.push_str(&format!("?group={g}"));
    }
    Ok(Redirect::to(&to).into_response())
}

// ---------------------------------------------------------------------------
// Параметры сопоставления: одинаковые в адресе страницы и в форме создания
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
struct Params {
    sheet: Option<usize>,
    delim: Option<u8>,
    enc: Option<Enc>,
    /// Номер первой строки данных в файле, с единицы.
    start: Option<usize>,
    cols: HashMap<usize, Field>,
    group: Option<i64>,
    /// Студент с таким ФИО уже есть: добавить его (по умолчанию) или создать нового.
    create_new: bool,
    csrf: String,
}

fn parse_params(pairs: &[(String, String)]) -> Params {
    let mut p = Params::default();
    for (k, v) in pairs {
        match k.as_str() {
            "sheet" => p.sheet = v.parse().ok(),
            "delim" => p.delim = imp::delim_parse(v),
            "enc" => p.enc = Enc::parse(v),
            "start" => p.start = v.parse().ok().filter(|&n: &usize| n >= 1),
            "group" => p.group = v.parse().ok(),
            "existing" => p.create_new = v == "new",
            "_csrf" => p.csrf = v.clone(),
            _ => {
                if let Some(j) = k.strip_prefix('c').and_then(|j| j.parse::<usize>().ok())
                    && j < imp::MAX_COLS
                    && let Some(f) = Field::parse(v)
                {
                    p.cols.insert(j, f);
                }
            }
        }
    }
    p
}

struct Prepared {
    filename: String,
    table: Table,
    mapping: Mapping,
    /// Сопоставление угадано, а не выбрано человеком.
    guessed: bool,
    candidates: Vec<Candidate>,
}

async fn prepare(state: &AppState, auth: &Auth, token: &str, p: &Params) -> AppResult<Prepared> {
    let (filename, bytes) = state.imports.draft(token, auth.user.id).ok_or(AppError::NotFound)?;
    let p = p.clone();
    tokio::task::spawn_blocking(move || {
        let opts = ReadOpts {
            sheet: p.sheet,
            delim: p.delim,
            enc: p.enc,
        };
        let table = imp::read(&bytes, opts).map_err(|_| AppError::NotFound)?;
        let width = table.width();
        let (mapping, guessed) = if p.cols.is_empty() {
            (imp::guess(&table.rows), true)
        } else {
            let cols = (0..width).map(|j| p.cols.get(&j).copied().unwrap_or(Field::Skip)).collect();
            (Mapping { cols, start: p.start.map(|s| s - 1).unwrap_or(0) }, false)
        };
        let mut mapping = mapping;
        mapping.cols.resize(width, Field::Skip);
        if let Some(s) = p.start {
            mapping.start = s - 1;
        }
        let candidates = imp::extract(&table.rows, &mapping);
        Ok(Prepared {
            filename,
            table,
            mapping,
            guessed,
            candidates,
        })
    })
    .await
    .map_err(|e| AppError::internal(format!("join: {e}")))?
}

// ---------------------------------------------------------------------------
// Проверка строк по базе
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Create,
    /// Такой студент уже есть у преподавателя: добавить его в группу.
    AddExisting { id: i64, login: String },
    /// Уже в этой группе: ничего не делать.
    AlreadyIn { login: String },
    Error(&'static str),
}

#[derive(Clone, Debug)]
struct PlanRow {
    c: Candidate,
    group: Option<String>,
    /// Группа есть у преподавателя (id), иначе будет создана.
    group_id: Option<i64>,
    action: Action,
}

/// Группа преподавателя по названию: сначала своя, потом та, где он второй преподаватель.
fn find_group(c: &Connection, me: &User, name: &str) -> AppResult<Option<i64>> {
    Ok(c.query_row(
        "SELECT g.id FROM groups g
         WHERE g.status = 'active' AND ulower(g.name) = ulower(?2) AND (
           EXISTS (SELECT 1 FROM group_teachers gt WHERE gt.group_id = g.id AND gt.teacher_id = ?1)
           OR (?3 = 'head' AND g.department_id = ?4))
         ORDER BY g.owner_id = ?1 DESC, g.id LIMIT 1",
        rusqlite::params![me.id, name, me.role.as_str(), me.department_id],
        |r| r.get(0),
    )
    .optional()?)
}

fn archived_group_named(c: &Connection, me: &User, name: &str) -> AppResult<bool> {
    Ok(c.query_row(
        "SELECT EXISTS (SELECT 1 FROM groups WHERE owner_id = ?1 AND ulower(name) = ulower(?2) AND status <> 'active')",
        rusqlite::params![me.id, name],
        |r| r.get(0),
    )?)
}

/// Студенты с таким же ФИО у этого преподавателя (руководитель: на кафедре).
fn same_name_students(c: &Connection, me: &User, cand: &Candidate) -> AppResult<Vec<(i64, String)>> {
    let mut st = c.prepare_cached(
        "SELECT u.id, u.login FROM users u
         WHERE u.role = 'student' AND u.status = 'active' AND u.department_id = ?1
           AND ulower(u.last_name) = ulower(?2) AND ulower(u.first_name) = ulower(?3)
           AND coalesce(ulower(u.middle_name), '') = coalesce(ulower(?4), '')
           AND (?6 = 'head' OR EXISTS (
             SELECT 1 FROM group_students gs JOIN group_teachers gt ON gt.group_id = gs.group_id
             WHERE gs.student_id = u.id AND gt.teacher_id = ?5))
         LIMIT 2",
    )?;
    let v = st
        .query_map(
            rusqlite::params![me.department_id, cand.last, cand.first, cand.middle, me.id, me.role.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(v)
}

fn plan(c: &Connection, me: &User, cands: &[Candidate], p: &Params) -> AppResult<(Vec<PlanRow>, Option<String>)> {
    // Группа по умолчанию: только та, к которой у человека есть доступ.
    let default_group = match p.group {
        Some(g) => match group_scope(c, me, g) {
            Ok(s) => Some((s.id, s.name)),
            Err(AppError::NotFound) => None,
            Err(e) => return Err(e),
        },
        None => None,
    };
    let mut groups: HashMap<String, Option<i64>> = HashMap::new();
    let mut out = Vec::with_capacity(cands.len());
    for cand in cands {
        let (group, group_id) = match (&cand.group, &default_group) {
            (Some(name), _) => {
                let key = name.to_lowercase();
                let id = match groups.get(&key) {
                    Some(id) => *id,
                    None => {
                        let id = find_group(c, me, name)?;
                        groups.insert(key, id);
                        id
                    }
                };
                (Some(name.clone()), id)
            }
            (None, Some((id, name))) => (Some(name.clone()), Some(*id)),
            (None, None) => (None, None),
        };
        let action = if let Some(key) = cand.problem {
            Action::Error(key)
        } else if group.is_none() {
            Action::Error("imp-err-no-group")
        } else if group_id.is_none() && archived_group_named(c, me, group.as_deref().unwrap_or(""))? {
            Action::Error("imp-err-group-archived")
        } else {
            let same = if p.create_new { Vec::new() } else { same_name_students(c, me, cand)? };
            match same.as_slice() {
                [(id, login)] if cand.login.as_deref().is_none_or(|l| l == login) => {
                    let in_group = match group_id {
                        Some(g) => c.query_row(
                            "SELECT EXISTS (SELECT 1 FROM group_students WHERE group_id = ?1 AND student_id = ?2)",
                            [g, *id],
                            |r| r.get::<_, bool>(0),
                        )?,
                        None => false,
                    };
                    if in_group {
                        Action::AlreadyIn { login: login.clone() }
                    } else {
                        Action::AddExisting { id: *id, login: login.clone() }
                    }
                }
                _ => match &cand.login {
                    Some(l) => {
                        let taken: bool = c.query_row(
                            "SELECT EXISTS (SELECT 1 FROM users WHERE login = ?1)",
                            [l],
                            |r| r.get(0),
                        )?;
                        if taken { Action::Error("imp-err-login-taken") } else { Action::Create }
                    }
                    None => Action::Create,
                },
            }
        };
        out.push(PlanRow {
            c: cand.clone(),
            group,
            group_id,
            action,
        });
    }
    Ok((out, default_group.map(|g| g.1)))
}

// ---------------------------------------------------------------------------
// Шаг 2: сопоставление и предпросмотр
// ---------------------------------------------------------------------------

pub struct ColView {
    pub idx: usize,
    pub field: &'static str,
}

pub struct RowView {
    pub line: usize,
    pub name: String,
    pub group: String,
    pub group_new: bool,
    pub login: String,
    /// create, existing, already, error
    pub kind: &'static str,
    pub note: String,
}

#[derive(Template)]
#[template(path = "import_map.html")]
struct MapPage {
    c: Ctx,
    token: String,
    filename: String,
    sheets: Vec<String>,
    sheet: usize,
    delim: Option<&'static str>,
    enc: Option<&'static str>,
    cols: Vec<ColView>,
    fields: Vec<&'static str>,
    sample: Vec<(usize, Vec<String>)>,
    start: usize,
    groups: Vec<(i64, String)>,
    group: Option<i64>,
    create_new: bool,
    guessed: bool,
    truncated: bool,
    max_rows: usize,
    rows: Vec<RowView>,
    n_create: usize,
    n_existing: usize,
    n_already: usize,
    n_error: usize,
    new_groups: Vec<String>,
    hidden: Vec<(String, String)>,
}

impl MapPage {
    fn cell<'a>(&self, row: &'a [String], j: &usize) -> &'a str {
        row.get(*j).map(|s| s.as_str()).unwrap_or("")
    }
    fn label(&self, field: &str) -> String {
        self.c.t.get(&field_key(field))
    }
    fn is_group(&self, id: &i64) -> bool {
        self.group == Some(*id)
    }
}

fn field_key(f: &str) -> String {
    format!("imp-field-{f}")
}

/// Параметры сопоставления в виде полей формы, чтобы создание шло ровно по тому, что показано.
fn hidden_fields(p: &Prepared, q: &Params) -> Vec<(String, String)> {
    let mut h = Vec::new();
    if !p.table.sheets.is_empty() {
        h.push(("sheet".into(), p.table.sheet.to_string()));
    }
    if let Some(d) = p.table.delim {
        h.push(("delim".into(), imp::delim_code(d).into()));
    }
    if let Some(e) = p.table.enc {
        h.push(("enc".into(), e.code().into()));
    }
    h.push(("start".into(), (p.mapping.start + 1).to_string()));
    for (j, f) in p.mapping.cols.iter().enumerate() {
        h.push((format!("c{j}"), f.code().into()));
    }
    if let Some(g) = q.group {
        h.push(("group".into(), g.to_string()));
    }
    h.push(("existing".into(), if q.create_new { "new" } else { "add" }.into()));
    h
}

pub async fn map_page(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(token): Path<String>,
    RawQuery(raw): RawQuery,
) -> AppResult<Response> {
    require(&auth)?;
    let pairs: Vec<(String, String)> = serde_urlencoded::from_str(raw.as_deref().unwrap_or("")).map_err(|_| AppError::BadRequest)?;
    let q = parse_params(&pairs);
    let prepared = prepare(&state, &auth, &token, &q).await?;
    let me = auth.user.clone();
    let cands = prepared.candidates.clone();
    let q2 = q.clone();
    let (plan_rows, groups) = state
        .db
        .read(move |c| {
            let (rows, _) = plan(c, &me, &cands, &q2)?;
            Ok((rows, my_groups(c, &me)?))
        })
        .await?;
    let c = ctx(&state, &auth, "/import");
    let t = c.t;
    let mut new_groups: Vec<String> = Vec::new();
    let mut counts = [0usize; 4];
    let rows: Vec<RowView> = plan_rows
        .iter()
        .map(|r| {
            let (kind, note, login, i) = match &r.action {
                Action::Create => ("create", t.get("imp-will-create"), r.c.login.clone().unwrap_or_else(|| t.get("imp-login-auto")), 0),
                Action::AddExisting { login, .. } => ("existing", t.get("imp-will-add-existing"), login.clone(), 1),
                Action::AlreadyIn { login } => ("already", t.get("imp-already-in"), login.clone(), 2),
                Action::Error(key) => ("error", t.get(key), r.c.login.clone().unwrap_or_default(), 3),
            };
            counts[i] += 1;
            let group_new = r.group.is_some() && r.group_id.is_none();
            if group_new
                && !matches!(r.action, Action::Error(_))
                && let Some(g) = &r.group
                && !new_groups.iter().any(|x| x.to_lowercase() == g.to_lowercase())
            {
                new_groups.push(g.clone());
            }
            RowView {
                line: r.c.line,
                name: full_name(&r.c.last, &r.c.first, r.c.middle.as_deref()),
                group: r.group.clone().unwrap_or_default(),
                group_new,
                login,
                kind,
                note,
            }
        })
        .collect();
    let width = prepared.table.width();
    let cols = (0..width)
        .map(|j| ColView {
            idx: j,
            field: prepared.mapping.cols.get(j).copied().unwrap_or(Field::Skip).code(),
        })
        .collect();
    let sample = prepared
        .table
        .rows
        .iter()
        .enumerate()
        .take(prepared.mapping.start + imp::SAMPLE_ROWS)
        .map(|(i, r)| (i + 1, r.clone()))
        .collect();
    render(&MapPage {
        hidden: hidden_fields(&prepared, &q),
        c,
        token,
        filename: prepared.filename,
        sheets: prepared.table.sheets.clone(),
        sheet: prepared.table.sheet,
        delim: prepared.table.delim.map(imp::delim_code),
        enc: prepared.table.enc.map(|e| e.code()),
        cols,
        fields: Field::ALL.iter().map(|f| f.code()).collect(),
        sample,
        start: prepared.mapping.start + 1,
        groups,
        group: q.group,
        create_new: q.create_new,
        guessed: prepared.guessed,
        truncated: prepared.table.truncated,
        max_rows: imp::MAX_ROWS,
        rows,
        n_create: counts[0],
        n_existing: counts[1],
        n_already: counts[2],
        n_error: counts[3],
        new_groups,
    })
}

// ---------------------------------------------------------------------------
// Шаг 3: создание
// ---------------------------------------------------------------------------

pub struct DoneRow {
    pub name: String,
    pub group: String,
    pub login: String,
    pub password: String,
}

#[derive(Template)]
#[template(path = "import_done.html")]
struct DonePage {
    c: Ctx,
    rows: Vec<DoneRow>,
    created: usize,
    added: usize,
    skipped: usize,
    groups_created: usize,
    file: String,
}

pub async fn commit(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(token): Path<String>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> AppResult<Response> {
    require(&auth)?;
    let q = parse_params(&pairs);
    auth.check_csrf(&q.csrf)?;
    let prepared = prepare(&state, &auth, &token, &q).await?;

    // Пароли считаются до транзакции записи: argon2 на сотни строк занимает
    // секунды, базу на это время не держим.
    let me = auth.user.clone();
    let cands = prepared.candidates.clone();
    let q2 = q.clone();
    let planned = state
        .db
        .read(move |c| Ok(plan(c, &me, &cands, &q2)?.0))
        .await?;
    let n_new = planned.iter().filter(|r| r.action == Action::Create).count();
    let mut jobs = tokio::task::JoinSet::new();
    for i in 0..n_new {
        jobs.spawn(async move {
            let pw = generate_password();
            let h = hash_password(pw.clone()).await;
            (i, pw, h)
        });
    }
    let mut secrets: Vec<Option<(String, String)>> = vec![None; n_new];
    while let Some(r) = jobs.join_next().await {
        let (i, pw, h) = r.map_err(|e| AppError::internal(format!("join: {e}")))?;
        secrets[i] = Some((pw, h?));
    }
    let secrets: Vec<(String, String)> = secrets.into_iter().flatten().collect();

    let me = auth.user.clone();
    let cands = prepared.candidates.clone();
    let filename = prepared.filename.clone();
    let (rows, groups_created, skipped) = state
        .db
        .write(move |tx| {
            // План заново внутри транзакции: между предпросмотром и нажатием
            // кто-то мог занять логин или создать группу.
            let (plan_rows, _) = plan(tx, &me, &cands, &q)?;
            let dept = me.department_id.ok_or_else(|| AppError::internal("нет кафедры"))?;
            let mut secrets = secrets.into_iter();
            let mut created_groups: HashMap<String, (i64, String)> = HashMap::new();
            let mut rows = Vec::new();
            let mut skipped = 0usize;
            let now = now_ms();
            for r in plan_rows {
                let group_name = r.group.clone().unwrap_or_default();
                let (gid, gname) = match (&r.action, r.group_id) {
                    (Action::Error(_), _) => {
                        skipped += 1;
                        continue;
                    }
                    (_, Some(g)) => (g, group_name.clone()),
                    (_, None) => {
                        let key = group_name.to_lowercase();
                        if let Some(g) = created_groups.get(&key) {
                            g.clone()
                        } else {
                            tx.execute(
                                "INSERT INTO groups (name, owner_id, department_id, created_at) VALUES (?1, ?2, ?3, ?4)",
                                rusqlite::params![group_name, me.id, dept, now],
                            )?;
                            let gid = tx.last_insert_rowid();
                            tx.execute(
                                "INSERT INTO group_teachers (group_id, teacher_id, added_at) VALUES (?1, ?2, ?3)",
                                rusqlite::params![gid, me.id, now],
                            )?;
                            audit(tx, Some(me.id), "group_create", None, Some(dept), Some(serde_json::json!({ "group_id": gid, "group": group_name, "via": "import" })))?;
                            created_groups.insert(key, (gid, group_name.clone()));
                            (gid, group_name.clone())
                        }
                    }
                };
                let name = full_name(&r.c.last, &r.c.first, r.c.middle.as_deref());
                let (sid, login, password) = match r.action {
                    Action::AlreadyIn { login } => {
                        rows.push(DoneRow { name, group: gname, login, password: String::new() });
                        continue;
                    }
                    Action::AddExisting { id, login } => (id, login, String::new()),
                    Action::Create => {
                        let Some((pw, hash)) = secrets.next() else {
                            // Строк для создания стало больше, чем при предпросмотре.
                            skipped += 1;
                            continue;
                        };
                        let fio = Fio { last: r.c.last.clone(), first: r.c.first.clone(), middle: r.c.middle.clone() };
                        let base = r.c.login.clone().unwrap_or_else(|| login_base(&fio, Some(&gname)));
                        let (id, login) = insert_user(
                            tx,
                            NewUser {
                                role: Role::Student,
                                department_id: Some(dept),
                                fio: &fio,
                                login_base: base,
                                password_hash: hash,
                                created_by: me.id,
                            },
                        )?;
                        (id, login, pw)
                    }
                    Action::Error(_) => unreachable!("строки с ошибкой пропущены выше"),
                };
                let n = tx.execute(
                    "INSERT OR IGNORE INTO group_students (group_id, student_id, added_at) VALUES (?1, ?2, ?3)",
                    rusqlite::params![gid, sid, now],
                )?;
                if n == 1 {
                    audit(tx, Some(me.id), "group_member_add", Some(sid), Some(dept), Some(serde_json::json!({ "group_id": gid, "group": gname })))?;
                }
                rows.push(DoneRow { name, group: gname, login, password });
            }
            let created = rows.iter().filter(|r| !r.password.is_empty()).count();
            audit(
                tx,
                Some(me.id),
                "user_import",
                None,
                Some(dept),
                Some(serde_json::json!({
                    "file": filename,
                    "created": created,
                    "rows": rows.len(),
                    "skipped": skipped,
                    "groups_created": created_groups.len(),
                })),
            )?;
            Ok((rows, created_groups.len(), skipped))
        })
        .await?;
    state.imports.drop_draft(&token);

    let c = ctx(&state, &auth, "/import");
    let t = c.t;
    let headers = vec![
        t.get("col-name"),
        t.get("col-group"),
        t.get("login-label"),
        t.get("password-label"),
        t.get("imp-col-note"),
    ];
    let table: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            vec![
                r.name.clone(),
                r.group.clone(),
                r.login.clone(),
                r.password.clone(),
                if r.password.is_empty() { t.get("imp-note-existing") } else { String::new() },
            ]
        })
        .collect();
    let xlsx = imp::passwords_xlsx(&headers, &table).map_err(AppError::internal)?;
    let file = hex(&random_bytes::<16>());
    state.imports.put_ready(
        file.clone(),
        imp::Ready {
            owner: auth.user.id,
            created: std::time::Instant::now(),
            xlsx,
        },
    );
    let created = rows.iter().filter(|r| !r.password.is_empty()).count();
    render(&DonePage {
        added: rows.len() - created,
        created,
        skipped,
        groups_created,
        rows,
        file,
        c,
    })
}

fn xlsx_response(name: &str, body: Vec<u8>) -> Response {
    (
        [
            (header::CONTENT_TYPE, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\"")),
        ],
        Body::from(body),
    )
        .into_response()
}

pub async fn download(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(file): Path<String>,
) -> AppResult<Response> {
    require(&auth)?;
    let body = state.imports.ready(&file, auth.user.id).ok_or(AppError::NotFound)?;
    Ok(xlsx_response("passwords.xlsx", body))
}

pub async fn template(State(_state): State<Arc<AppState>>, auth: Auth) -> AppResult<Response> {
    require(&auth)?;
    let t = crate::i18n::Tr::new(auth.user.lang);
    let headers: Vec<String> = ["imp-field-last", "imp-field-first", "imp-field-middle", "imp-field-group"]
        .iter()
        .map(|k| t.get(k))
        .collect();
    let body = imp::template_xlsx(&headers).map_err(AppError::internal)?;
    Ok(xlsx_response("students-template.xlsx", body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_roundtrip() {
        let pairs: Vec<(String, String)> = serde_urlencoded::from_str("sheet=1&delim=tab&enc=cp1251&start=2&c0=fio&c3=group&c99=fio&c1=bogus&group=7&existing=new").unwrap();
        let p = parse_params(&pairs);
        assert_eq!(p.sheet, Some(1));
        assert_eq!(p.delim, Some(b'\t'));
        assert_eq!(p.enc, Some(Enc::Cp1251));
        assert_eq!(p.start, Some(2));
        assert_eq!(p.cols.len(), 2);
        assert_eq!(p.cols[&3], Field::Group);
        assert_eq!(p.group, Some(7));
        assert!(p.create_new);
        assert_eq!(field_key("fio"), "imp-field-fio");
    }
}
