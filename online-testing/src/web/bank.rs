//! Банк вопросов: личный и кафедральный, редактор, версии, картинки
//! (01-tz.md, 5.2; 03-screens-api.md, «Банк вопросов»).

use std::sync::Arc;

use askama::Template;
use axum::Form;
use axum::body::Body;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Redirect, Response};
use rusqlite::{Connection, OptionalExtension, Transaction};
use serde::Deserialize;

use super::{Ctx, ctx, render};
use crate::auth::{Auth, Role, User};
use crate::error::{AppError, AppResult};
use crate::i18n::pick;
use crate::question::render::{self as qr, TexRender};
use crate::question::{Block, Body as QBody, Choice, Key, Kind, Param, Params, Question, expr, fmt_num, markup};
use crate::{AppState, Flash, now_ms};

/// Банк ведут преподаватели и руководители своей кафедры. Администратор
/// вопросов не пишет [Д].
fn staff(u: &User) -> AppResult<i64> {
    match (u.role, u.department_id) {
        (Role::Teacher | Role::Head, Some(d)) => Ok(d),
        _ => Err(AppError::NotFound),
    }
}

#[derive(Clone, Debug)]
pub struct QAccess {
    pub id: i64,
    pub owner_id: i64,
    pub department_id: i64,
    pub subject_id: i64,
    pub topic_id: Option<i64>,
    pub department_scope: bool,
    pub archived: bool,
    pub title: String,
    pub is_owner: bool,
    /// Менять: автор; кафедральный вопрос ещё и руководитель кафедры (01-tz.md, 3.2).
    pub can_edit: bool,
}

/// Вопрос, если `me` его видит: свой или кафедральный своей кафедры. Иначе 404.
pub fn question_scope(c: &Connection, me: &User, id: i64) -> AppResult<QAccess> {
    let dept = staff(me)?;
    let q = c
        .query_row(
            "SELECT id, owner_id, department_id, subject_id, topic_id, scope, status, title FROM questions WHERE id = ?1",
            [id],
            |r| {
                Ok(QAccess {
                    id: r.get(0)?,
                    owner_id: r.get(1)?,
                    department_id: r.get(2)?,
                    subject_id: r.get(3)?,
                    topic_id: r.get(4)?,
                    department_scope: r.get::<_, String>(5)? == "department",
                    archived: r.get::<_, String>(6)? == "archived",
                    title: r.get(7)?,
                    is_owner: false,
                    can_edit: false,
                })
            },
        )
        .optional()?
        .ok_or(AppError::NotFound)?;
    let is_owner = q.owner_id == me.id;
    if q.department_id != dept || !(is_owner || q.department_scope) {
        return Err(AppError::NotFound);
    }
    let can_edit = is_owner || (me.role == Role::Head && q.department_scope);
    Ok(QAccess { is_owner, can_edit, ..q })
}

pub struct Version {
    pub id: i64,
    pub no: i64,
    pub q: Question,
}

fn bad_json(e: serde_json::Error) -> AppError {
    AppError::internal(format!("json вопроса: {e}"))
}

pub fn current_version(c: &Connection, qid: i64) -> AppResult<Version> {
    let row = c
        .query_row(
            "SELECT id, version_no, kind, body, params, answer_key, default_points, partial_credit, allow_photo
             FROM question_versions WHERE question_id = ?1 ORDER BY version_no DESC LIMIT 1",
            [qid],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, f64>(6)?,
                    r.get::<_, bool>(7)?,
                    r.get::<_, bool>(8)?,
                ))
            },
        )
        .optional()?
        .ok_or(AppError::NotFound)?;
    let (id, no, kind, body, params, key, points, partial, allow_photo) = row;
    let key: Key = serde_json::from_str(&key).map_err(bad_json)?;
    if key.kind().code() != kind {
        return Err(AppError::internal("kind не совпадает с answer_key"));
    }
    Ok(Version {
        id,
        no,
        q: Question {
            body: serde_json::from_str(&body).map_err(bad_json)?,
            params: params.map(|p| serde_json::from_str(&p)).transpose().map_err(bad_json)?.unwrap_or_default(),
            key,
            points,
            partial,
            allow_photo,
        },
    })
}

/// Версия уже была в чьей-то попытке? Таблица попыток появится на этапе 4;
/// пока её нет, версия считается свободной.
fn version_in_use(c: &Connection, version_id: i64) -> AppResult<bool> {
    let has_table: bool = c.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'attempt_questions')",
        [],
        |r| r.get(0),
    )?;
    if !has_table {
        return Ok(false);
    }
    Ok(c.query_row(
        "SELECT EXISTS (SELECT 1 FROM attempt_questions WHERE question_version_id = ?1)",
        [version_id],
        |r| r.get(0),
    )?)
}

/// Сохранение: если текущая версия уже попала в попытку, создаётся новая,
/// иначе правится текущая (02-db-schema.md, «Правило версий»).
pub(crate) fn save_version(tx: &Transaction<'_>, qid: i64, q: &Question, me: i64) -> AppResult<i64> {
    let body = serde_json::to_string(&q.body).map_err(bad_json)?;
    let params = (!q.params.is_empty()).then(|| serde_json::to_string(&q.params)).transpose().map_err(bad_json)?;
    let key = serde_json::to_string(&q.key).map_err(bad_json)?;
    let kind = q.key.kind().code();
    let now = now_ms();
    let latest = current_version(tx, qid).ok();
    match latest {
        Some(v) if !version_in_use(tx, v.id)? => {
            tx.execute(
                "UPDATE question_versions SET kind = ?1, body = ?2, params = ?3, answer_key = ?4, default_points = ?5,
                   partial_credit = ?6, allow_photo = ?7, created_by = ?8, created_at = ?9 WHERE id = ?10",
                rusqlite::params![kind, body, params, key, q.points, q.partial, q.allow_photo, me, now, v.id],
            )?;
            Ok(v.no)
        }
        latest => {
            let no = latest.map(|v| v.no + 1).unwrap_or(1);
            tx.execute(
                "INSERT INTO question_versions (question_id, version_no, kind, body, params, answer_key, default_points,
                   partial_credit, allow_photo, created_by, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                rusqlite::params![qid, no, kind, body, params, key, q.points, q.partial, q.allow_photo, me, now],
            )?;
            Ok(no)
        }
    }
}

/// Предметы кафедры с темами, для выпадающих списков.
pub struct SubjectOpt {
    pub id: i64,
    pub name: String,
    pub topics: Vec<(i64, String)>,
}

fn subjects_with_topics(c: &Connection, dept: i64, lang: crate::i18n::Lang, include: Option<i64>) -> AppResult<Vec<SubjectOpt>> {
    let mut st = c.prepare_cached(
        "SELECT id, name_ru, name_uz, name_en FROM subjects WHERE department_id = ?1 AND (status = 'active' OR id = ?2) ORDER BY name_ru",
    )?;
    let mut subs: Vec<SubjectOpt> = st
        .query_map(rusqlite::params![dept, include], |r| {
            let (ru, uz, en): (String, Option<String>, Option<String>) = (r.get(1)?, r.get(2)?, r.get(3)?);
            Ok(SubjectOpt { id: r.get(0)?, name: pick(lang, &ru, uz.as_deref(), en.as_deref()).into_owned(), topics: Vec::new() })
        })?
        .collect::<Result<_, _>>()?;
    let mut st = c.prepare_cached("SELECT id, name FROM topics WHERE subject_id = ?1 ORDER BY position, id")?;
    for s in &mut subs {
        s.topics = st.query_map([s.id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    }
    Ok(subs)
}

// ---------------------------------------------------------------------------
// Список
// ---------------------------------------------------------------------------

#[derive(Deserialize, Default)]
pub struct ListQuery {
    #[serde(default)]
    tab: Option<String>,
    #[serde(default)]
    subject: Option<String>,
    #[serde(default)]
    topic: Option<String>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    q: Option<String>,
    #[serde(default)]
    archived: Option<String>,
}

fn opt_id(s: &Option<String>) -> Option<i64> {
    s.as_deref().and_then(|s| s.parse().ok())
}

pub struct ListItem {
    pub id: i64,
    pub title: String,
    pub kind: String,
    pub subject: String,
    pub topic: String,
    pub author: String,
    pub department_scope: bool,
    pub archived: bool,
    pub updated: i64,
}

#[derive(Template)]
#[template(path = "bank.html")]
struct BankPage {
    c: Ctx,
    dept_tab: bool,
    items: Vec<ListItem>,
    subjects: Vec<SubjectOpt>,
    subject: Option<i64>,
    topic: Option<i64>,
    kind: String,
    q: String,
    archived: bool,
    kinds: Vec<&'static str>,
    limit_hit: bool,
}

impl BankPage {
    fn kind_label(&self, k: &str) -> String {
        self.c.t.get(&format!("q-kind-{k}"))
    }
    fn is_subject(&self, id: &i64) -> bool {
        self.subject == Some(*id)
    }
    fn is_topic(&self, id: &i64) -> bool {
        self.topic == Some(*id)
    }
    fn when(&self, ms: &i64) -> String {
        crate::text::format_utc(*ms)
    }
}

const LIST_LIMIT: usize = 500;

pub async fn list(State(state): State<Arc<AppState>>, auth: Auth, Query(f): Query<ListQuery>) -> AppResult<Response> {
    let dept = staff(&auth.user)?;
    let me = auth.user.clone();
    let lang = me.lang;
    let dept_tab = f.tab.as_deref() == Some("dept");
    let subject = opt_id(&f.subject);
    let topic = opt_id(&f.topic);
    let kind = f.kind.clone().filter(|k| Kind::parse(k).is_some()).unwrap_or_default();
    let q = f.q.clone().unwrap_or_default().trim().to_owned();
    let archived = f.archived.as_deref() == Some("1") && !dept_tab;
    let (k2, q2) = (kind.clone(), q.clone());
    let (items, subjects) = state
        .db
        .read(move |c| {
            let mut st = c.prepare_cached(
                "SELECT q.id, q.title, v.kind, s.name_ru, s.name_uz, s.name_en, t.name,
                        u.last_name, u.first_name, u.middle_name, q.scope, q.status, q.updated_at
                 FROM questions q
                 JOIN question_versions v ON v.question_id = q.id
                   AND v.version_no = (SELECT max(version_no) FROM question_versions WHERE question_id = q.id)
                 JOIN subjects s ON s.id = q.subject_id
                 LEFT JOIN topics t ON t.id = q.topic_id
                 JOIN users u ON u.id = q.owner_id
                 WHERE q.department_id = ?1
                   AND (CASE WHEN ?2 THEN q.scope = 'department' AND q.status = 'active'
                             ELSE q.owner_id = ?3 AND q.status = (CASE WHEN ?4 THEN 'archived' ELSE 'active' END) END)
                   AND (?5 IS NULL OR q.subject_id = ?5)
                   AND (?6 IS NULL OR q.topic_id = ?6)
                   AND (?7 = '' OR v.kind = ?7)
                   AND (?8 = '' OR ulower(q.title) LIKE '%' || ulower(?8) || '%')
                 ORDER BY q.updated_at DESC LIMIT ?9",
            )?;
            let items = st
                .query_map(
                    rusqlite::params![dept, dept_tab, me.id, archived, subject, topic, k2, q2, LIST_LIMIT as i64 + 1],
                    |r| {
                        let (ru, uz, en): (String, Option<String>, Option<String>) = (r.get(3)?, r.get(4)?, r.get(5)?);
                        Ok(ListItem {
                            id: r.get(0)?,
                            title: r.get(1)?,
                            kind: r.get(2)?,
                            subject: pick(lang, &ru, uz.as_deref(), en.as_deref()).into_owned(),
                            topic: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                            author: crate::text::short_name(&r.get::<_, String>(7)?, &r.get::<_, String>(8)?, r.get::<_, Option<String>>(9)?.as_deref()),
                            department_scope: r.get::<_, String>(10)? == "department",
                            archived: r.get::<_, String>(11)? == "archived",
                            updated: r.get(12)?,
                        })
                    },
                )?
                .collect::<Result<Vec<_>, _>>()?;
            Ok((items, subjects_with_topics(c, dept, lang, None)?))
        })
        .await?;
    let limit_hit = items.len() > LIST_LIMIT;
    let mut items = items;
    items.truncate(LIST_LIMIT);
    render(&BankPage {
        c: ctx(&state, &auth, "/bank"),
        dept_tab,
        items,
        subjects,
        subject,
        topic,
        kind,
        q,
        archived,
        kinds: Kind::ALL.iter().map(|k| k.code()).collect(),
        limit_hit,
    })
}

// ---------------------------------------------------------------------------
// Редактор: форма в обе стороны
// ---------------------------------------------------------------------------

/// Поля формы как строки: с ними форма показывается снова при ошибке.
#[derive(Clone, Debug, Default)]
pub struct Draft {
    pub title: String,
    pub subject: Option<i64>,
    pub topic: Option<i64>,
    pub kind: String,
    pub points: String,
    pub partial: bool,
    pub photo: bool,
    pub stem: String,
    pub params: Vec<[String; 4]>,
    /// Текст варианта и отметка «верный».
    pub options: Vec<(String, bool)>,
    pub pairs: Vec<(String, String)>,
    pub extra: Vec<String>,
    pub answer: String,
    pub tol_abs: String,
    pub tol_rel: String,
    pub formula_vars: String,
    pub accepted: String,
    pub criteria: String,
}

fn id_for(i: usize) -> String {
    // a, b, … t: вариантов не больше 20.
    ((b'a' + i as u8) as char).to_string()
}

fn parse_num(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    if s.is_empty() {
        return None;
    }
    s.parse::<f64>().ok().filter(|x| x.is_finite())
}

impl Draft {
    fn from_form(pairs: &[(String, String)]) -> (Draft, String) {
        let mut d = Draft::default();
        let mut csrf = String::new();
        let mut correct: Vec<usize> = Vec::new();
        let mut opts: Vec<String> = Vec::new();
        let (mut pn, mut pmin, mut pmax, mut pstep) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let (mut lefts, mut rights) = (Vec::new(), Vec::new());
        for (k, v) in pairs {
            match k.as_str() {
                "_csrf" => csrf = v.clone(),
                "title" => d.title = v.trim().to_owned(),
                "subject" => d.subject = v.parse().ok(),
                "topic" => d.topic = v.parse().ok(),
                "kind" => d.kind = v.clone(),
                "points" => d.points = v.clone(),
                "partial" => d.partial = true,
                "photo" => d.photo = true,
                "stem" => d.stem = v.replace("\r\n", "\n"),
                "pname" => pn.push(v.trim().to_owned()),
                "pmin" => pmin.push(v.clone()),
                "pmax" => pmax.push(v.clone()),
                "pstep" => pstep.push(v.clone()),
                "opt" => opts.push(v.replace("\r\n", "\n")),
                "correct" => {
                    if let Ok(i) = v.parse() {
                        correct.push(i)
                    }
                }
                "left" => lefts.push(v.clone()),
                "right" => rights.push(v.clone()),
                "extra" => d.extra.push(v.clone()),
                // Поле ответа есть и у числа, и у формулы: пустое не затирает заполненное.
                "answer" if !v.trim().is_empty() => d.answer = v.clone(),
                "tol_abs" => d.tol_abs = v.clone(),
                "tol_rel" => d.tol_rel = v.clone(),
                "formula_vars" => d.formula_vars = v.clone(),
                "accepted" => d.accepted = v.replace("\r\n", "\n"),
                "criteria" => d.criteria = v.replace("\r\n", "\n"),
                _ => {}
            }
        }
        let get = |v: &Vec<String>, i: usize| v.get(i).cloned().unwrap_or_default();
        d.params = (0..pn.len()).map(|i| [get(&pn, i), get(&pmin, i), get(&pmax, i), get(&pstep, i)]).collect();
        d.options = opts.into_iter().enumerate().map(|(i, t)| (t, correct.contains(&i))).collect();
        d.pairs = (0..lefts.len().max(rights.len())).map(|i| (get(&lefts, i), get(&rights, i))).collect();
        (d, csrf)
    }

    fn from_question(title: &str, subject: i64, topic: Option<i64>, q: &Question) -> Draft {
        let m = |b: &[Block]| markup::to_markup(b);
        let mut d = Draft {
            title: title.to_owned(),
            subject: Some(subject),
            topic,
            kind: q.key.kind().code().to_owned(),
            points: fmt_num(q.points),
            partial: q.partial,
            photo: q.allow_photo,
            stem: m(&q.body.stem),
            params: q.params.iter().map(|(k, p)| [k.clone(), fmt_num(p.min), fmt_num(p.max), fmt_num(p.step)]).collect(),
            ..Default::default()
        };
        match &q.key {
            Key::Single { correct } => d.options = q.body.options.iter().map(|c| (m(&c.blocks), c.id == *correct)).collect(),
            Key::Multiple { correct } => d.options = q.body.options.iter().map(|c| (m(&c.blocks), correct.contains(&c.id))).collect(),
            Key::Ordering { order } => {
                d.options = order
                    .iter()
                    .filter_map(|id| q.body.options.iter().find(|c| c.id == *id))
                    .map(|c| (m(&c.blocks), false))
                    .collect()
            }
            Key::Matching { pairs } => {
                let find = |v: &[Choice], id: &str| v.iter().find(|c| c.id == id).map(|c| m(&c.blocks)).unwrap_or_default();
                d.pairs = pairs.iter().map(|(l, r)| (find(&q.body.left, l), find(&q.body.right, r))).collect();
                d.extra = q.body.right.iter().filter(|c| !pairs.iter().any(|p| p.1 == c.id)).map(|c| m(&c.blocks)).collect();
            }
            Key::Number { expr, tol_abs, tol_rel } => {
                d.answer = expr.clone();
                d.tol_abs = if *tol_abs > 0.0 { fmt_num(*tol_abs) } else { String::new() };
                d.tol_rel = if *tol_rel > 0.0 { fmt_num(tol_rel * 100.0) } else { String::new() };
            }
            Key::Formula { expr, vars } => {
                d.answer = expr.clone();
                d.formula_vars = vars.join(", ");
            }
            Key::ShortText { accepted } => d.accepted = accepted.join("\n"),
            Key::Open { criteria } => d.criteria = criteria.clone(),
        }
        d
    }

    /// В вопрос. Ошибка — ключ текста.
    fn to_question(&self) -> Result<Question, &'static str> {
        let kind = Kind::parse(&self.kind).ok_or("q-err-kind")?;
        let mut params = Params::new();
        for [name, min, max, step] in &self.params {
            if name.is_empty() && min.trim().is_empty() && max.trim().is_empty() {
                continue;
            }
            if !crate::question::valid_param_name(name) {
                return Err("q-err-param-name");
            }
            let p = Param {
                min: parse_num(min).ok_or("q-err-param-range")?,
                max: parse_num(max).ok_or("q-err-param-range")?,
                step: parse_num(step).unwrap_or(1.0),
            };
            if params.insert(name.clone(), p).is_some() {
                return Err("q-err-param-name");
            }
        }
        let names: Vec<String> = params.keys().cloned().collect();
        let mk = |s: &str| markup::parse(s.trim(), &names);
        let mut body = QBody { stem: mk(&self.stem)?, ..Default::default() };
        let filled: Vec<(usize, &(String, bool))> = self.options.iter().enumerate().filter(|(_, o)| !o.0.trim().is_empty()).collect();
        let mut choices = Vec::new();
        for (n, (_, (text, _))) in filled.iter().enumerate() {
            choices.push(Choice { id: id_for(n), blocks: mk(text)? });
        }
        let correct_ids: Vec<String> = filled.iter().enumerate().filter(|(_, (_, o))| o.1).map(|(n, _)| id_for(n)).collect();
        let key = match kind {
            Kind::Single => {
                if correct_ids.len() != 1 {
                    return Err("q-err-correct-one");
                }
                body.options = choices;
                Key::Single { correct: correct_ids[0].clone() }
            }
            Kind::Multiple => {
                body.options = choices;
                Key::Multiple { correct: correct_ids }
            }
            Kind::Ordering => {
                let order = choices.iter().map(|c| c.id.clone()).collect();
                body.options = choices;
                Key::Ordering { order }
            }
            Kind::Matching => {
                let mut pairs = Vec::new();
                for (l, r) in self.pairs.iter().filter(|(l, r)| !l.trim().is_empty() || !r.trim().is_empty()) {
                    if l.trim().is_empty() || r.trim().is_empty() {
                        return Err("q-err-pairs");
                    }
                    let n = body.left.len();
                    body.left.push(Choice { id: (n + 1).to_string(), blocks: mk(l)? });
                    body.right.push(Choice { id: id_for(n), blocks: mk(r)? });
                    pairs.push(((n + 1).to_string(), id_for(n)));
                }
                for e in self.extra.iter().filter(|e| !e.trim().is_empty()) {
                    let n = body.right.len();
                    body.right.push(Choice { id: id_for(n), blocks: mk(e)? });
                }
                Key::Matching { pairs }
            }
            Kind::Number => Key::Number {
                expr: self.answer.trim().to_owned(),
                tol_abs: parse_num(&self.tol_abs).unwrap_or(0.0),
                tol_rel: parse_num(&self.tol_rel).unwrap_or(0.0) / 100.0,
            },
            Kind::Formula => Key::Formula {
                expr: self.answer.trim().to_owned(),
                vars: self.formula_vars.split([',', ' ', ';']).map(str::trim).filter(|v| !v.is_empty()).map(String::from).collect(),
            },
            Kind::ShortText => Key::ShortText {
                accepted: self.accepted.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect(),
            },
            Kind::Open => Key::Open { criteria: self.criteria.trim().to_owned() },
        };
        let q = Question {
            body,
            params,
            key,
            points: parse_num(&self.points).ok_or("q-err-points")?,
            partial: self.partial && matches!(kind, Kind::Multiple | Kind::Matching | Kind::Ordering),
            allow_photo: self.photo && kind == Kind::Open,
        };
        q.validate()?;
        Ok(q)
    }

    /// Пустые строки в конце, чтобы было куда дописать без JavaScript.
    fn padded(mut self) -> Draft {
        while self.options.len() < 4 || self.options.last().is_some_and(|o| !o.0.is_empty()) && self.options.len() < crate::question::MAX_OPTIONS {
            self.options.push((String::new(), false));
        }
        while self.params.len() < 2 || self.params.last().is_some_and(|p| !p[0].is_empty()) && self.params.len() < crate::question::MAX_PARAMS {
            self.params.push(Default::default());
        }
        while self.pairs.len() < 3 || self.pairs.last().is_some_and(|p| !p.0.is_empty()) && self.pairs.len() < crate::question::MAX_OPTIONS {
            self.pairs.push(Default::default());
        }
        if self.extra.is_empty() || self.extra.last().is_some_and(|e| !e.is_empty()) {
            self.extra.push(String::new());
        }
        self
    }
}

#[derive(Template)]
#[template(path = "question_edit.html")]
struct EditPage {
    c: Ctx,
    /// None — новый вопрос.
    id: Option<i64>,
    d: Draft,
    error: Option<String>,
    subjects: Vec<SubjectOpt>,
    kinds: Vec<&'static str>,
    version_note: bool,
    can_upload: bool,
}

impl EditPage {
    fn kind_label(&self, k: &str) -> String {
        self.c.t.get(&format!("q-kind-{k}"))
    }
    fn is_kind(&self, k: &&str) -> bool {
        self.d.kind == *k
    }
    fn is_subject(&self, id: &i64) -> bool {
        self.d.subject == Some(*id)
    }
    fn is_topic(&self, id: &i64) -> bool {
        self.d.topic == Some(*id)
    }
    fn action(&self) -> String {
        match self.id {
            Some(id) => format!("/bank/{id}/edit"),
            None => "/bank/new".to_owned(),
        }
    }
}

#[derive(Deserialize)]
pub struct NewQuery {
    subject: Option<i64>,
    topic: Option<i64>,
    kind: Option<String>,
}

pub async fn new_page(State(state): State<Arc<AppState>>, auth: Auth, Query(nq): Query<NewQuery>) -> AppResult<Response> {
    let dept = staff(&auth.user)?;
    let lang = auth.user.lang;
    let subjects = state.db.read(move |c| subjects_with_topics(c, dept, lang, None)).await?;
    let d = Draft {
        subject: nq.subject.or_else(|| subjects.first().map(|s| s.id)),
        topic: nq.topic,
        kind: nq.kind.filter(|k| Kind::parse(k).is_some()).unwrap_or_else(|| "single".into()),
        points: "1".into(),
        ..Default::default()
    };
    render(&EditPage {
        c: ctx(&state, &auth, "/bank"),
        id: None,
        d: d.padded(),
        error: None,
        subjects,
        kinds: Kind::ALL.iter().map(|k| k.code()).collect(),
        version_note: false,
        can_upload: state.cfg.media_dir.is_some(),
    })
}

pub async fn edit_page(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>) -> AppResult<Response> {
    let me = auth.user.clone();
    let lang = me.lang;
    let (d, subjects, in_use) = state
        .db
        .read(move |c| {
            let a = question_scope(c, &me, id)?;
            if !a.can_edit {
                return Err(AppError::NotFound);
            }
            let v = current_version(c, id)?;
            let in_use = version_in_use(c, v.id)?;
            Ok((
                Draft::from_question(&a.title, a.subject_id, a.topic_id, &v.q),
                subjects_with_topics(c, a.department_id, lang, Some(a.subject_id))?,
                in_use,
            ))
        })
        .await?;
    render(&EditPage {
        c: ctx(&state, &auth, "/bank"),
        id: Some(id),
        d: d.padded(),
        error: None,
        subjects,
        kinds: Kind::ALL.iter().map(|k| k.code()).collect(),
        version_note: in_use,
        can_upload: state.cfg.media_dir.is_some(),
    })
}

/// Проверки по базе: предмет и тема своей кафедры, картинки существуют.
fn check_refs(c: &Connection, dept: i64, d: &Draft, q: &Question) -> AppResult<Result<(i64, Option<i64>), &'static str>> {
    let Some(subject) = d.subject else { return Ok(Err("q-err-subject")) };
    let ok: bool = c.query_row(
        "SELECT EXISTS (SELECT 1 FROM subjects WHERE id = ?1 AND department_id = ?2)",
        [subject, dept],
        |r| r.get(0),
    )?;
    if !ok {
        return Ok(Err("q-err-subject"));
    }
    if let Some(t) = d.topic {
        let ok: bool = c.query_row("SELECT EXISTS (SELECT 1 FROM topics WHERE id = ?1 AND subject_id = ?2)", [t, subject], |r| r.get(0))?;
        if !ok {
            return Ok(Err("q-err-topic"));
        }
    }
    for m in q.media_ids() {
        let ok: bool = c.query_row(
            "SELECT EXISTS (SELECT 1 FROM media m JOIN users u ON u.id = m.uploaded_by WHERE m.id = ?1 AND u.department_id = ?2)",
            [m, dept],
            |r| r.get(0),
        )?;
        if !ok {
            return Ok(Err("q-err-img"));
        }
    }
    Ok(Ok((subject, d.topic)))
}

/// Начало условия обычным текстом: параметры именем, формулы исходником.
fn auto_title(stem: &[Block]) -> String {
    let mut s = String::new();
    for b in stem {
        match b {
            Block::Text(t) | Block::Var(t) => s.push_str(t),
            // В названии формула без разметки: «\\sin x» → «sin x», «9{,}8» → «9,8».
            Block::Tex(t) => s.push_str(&t.replace("\\,", " ").replace("\\ ", " ").replace(['\\', '{', '}'], "")),
            Block::Image(_) | Block::Graph(_) => s.push(' '),
        }
        if s.chars().count() > 200 {
            break;
        }
    }
    let words: Vec<&str> = s.split_whitespace().collect();
    let mut out = String::new();
    for w in words {
        if out.chars().count() + w.chars().count() > 80 {
            out.push('…');
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    if out.is_empty() { "?".into() } else { out }
}

fn valid_title(t: &str) -> bool {
    (1..=200).contains(&t.chars().count())
}

async fn save(state: Arc<AppState>, auth: Auth, id: Option<i64>, pairs: Vec<(String, String)>) -> AppResult<Response> {
    let dept = staff(&auth.user)?;
    let (mut d, csrf) = Draft::from_form(&pairs);
    auth.check_csrf(&csrf)?;
    let parsed = d.to_question();
    if d.title.is_empty() {
        // Название по умолчанию — начало условия без разметки.
        if let Ok(q) = &parsed {
            d.title = auto_title(&q.body.stem);
        }
    }
    let parsed = parsed.and_then(|q| if valid_title(&d.title) { Ok(q) } else { Err("q-err-title") });
    let me = auth.user.clone();
    let d2 = d.clone();
    let result = state
        .db
        .write(move |tx| {
            if let Some(id) = id {
                let a = question_scope(tx, &me, id)?;
                if !a.can_edit {
                    return Err(AppError::NotFound);
                }
            }
            let q = match parsed {
                Ok(q) => q,
                Err(e) => return Ok(Err(e)),
            };
            let (subject, topic) = match check_refs(tx, dept, &d2, &q)? {
                Ok(x) => x,
                Err(e) => return Ok(Err(e)),
            };
            let now = now_ms();
            let qid = match id {
                Some(id) => {
                    tx.execute(
                        "UPDATE questions SET title = ?1, subject_id = ?2, topic_id = ?3, updated_at = ?4 WHERE id = ?5",
                        rusqlite::params![d2.title, subject, topic, now, id],
                    )?;
                    id
                }
                None => {
                    tx.execute(
                        "INSERT INTO questions (owner_id, department_id, subject_id, topic_id, title, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                        rusqlite::params![me.id, dept, subject, topic, d2.title, now],
                    )?;
                    tx.last_insert_rowid()
                }
            };
            save_version(tx, qid, &q, me.id)?;
            Ok(Ok(qid))
        })
        .await?;
    match result {
        Ok(qid) => {
            state.push_flash(&auth.token_hash, Flash::Notice { key: "saved", arg: None });
            Ok(Redirect::to(&format!("/bank/{qid}")).into_response())
        }
        Err(key) => {
            let lang = auth.user.lang;
            let include = d.subject;
            let subjects = state.db.read(move |c| subjects_with_topics(c, dept, lang, include)).await?;
            let c = ctx(&state, &auth, "/bank");
            let error = Some(c.t.get(key));
            render(&EditPage {
                c,
                id,
                d: d.padded(),
                error,
                subjects,
                kinds: Kind::ALL.iter().map(|k| k.code()).collect(),
                version_note: false,
                can_upload: state.cfg.media_dir.is_some(),
            })
        }
    }
}

pub async fn create(State(state): State<Arc<AppState>>, auth: Auth, Form(pairs): Form<Vec<(String, String)>>) -> AppResult<Response> {
    save(state, auth, None, pairs).await
}

pub async fn update(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> AppResult<Response> {
    save(state, auth, Some(id), pairs).await
}

// ---------------------------------------------------------------------------
// Просмотр с предпросмотром
// ---------------------------------------------------------------------------

pub struct OptView {
    pub html: String,
    pub correct: bool,
}

#[derive(Template)]
#[template(path = "question.html")]
struct ViewPage {
    c: Ctx,
    a: QAccess,
    version: i64,
    kind: &'static str,
    subject: String,
    topic: String,
    author: String,
    points: String,
    stem: String,
    options: Vec<OptView>,
    pairs: Vec<(String, String)>,
    extra: Vec<String>,
    answer: String,
    params: Vec<(String, String, String)>,
    seed: u64,
    has_params: bool,
    tex_ok: bool,
}

impl ViewPage {
    fn kind_label(&self) -> String {
        self.c.t.get(&format!("q-kind-{}", self.kind))
    }
}

#[derive(Deserialize)]
pub struct SeedQuery {
    seed: Option<u64>,
}

pub async fn view(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Path(id): Path<i64>,
    Query(sq): Query<SeedQuery>,
) -> AppResult<Response> {
    let me = auth.user.clone();
    let lang = me.lang;
    let (a, v, subject, topic, author) = state
        .db
        .read(move |c| {
            let a = question_scope(c, &me, id)?;
            let v = current_version(c, id)?;
            let (ru, uz, en): (String, Option<String>, Option<String>) =
                c.query_row("SELECT name_ru, name_uz, name_en FROM subjects WHERE id = ?1", [a.subject_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            let topic: String = match a.topic_id {
                Some(t) => c.query_row("SELECT name FROM topics WHERE id = ?1", [t], |r| r.get(0)).optional()?.unwrap_or_default(),
                None => String::new(),
            };
            let author: String = c.query_row(
                "SELECT last_name, first_name, middle_name FROM users WHERE id = ?1",
                [a.owner_id],
                |r| Ok(crate::text::short_name(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?.as_deref())),
            )?;
            Ok((a, v, pick(lang, &ru, uz.as_deref(), en.as_deref()).into_owned(), topic, author))
        })
        .await?;
    let seed = sq.seed.unwrap_or(1);
    let tex = state.tex.clone();
    let c = ctx(&state, &auth, "/bank");
    let t = c.t;
    // Отрисовка формул ходит в процесс MathJax: не держим поток tokio.
    let q = v.q.clone();
    let rendered = tokio::task::spawn_blocking(move || {
        let vals = crate::question::sample_params(&q.params, seed);
        let tex: &dyn TexRender = tex.as_ref();
        let r = |b: &[Block]| qr::blocks(b, &vals, tex);
        let stem = r(&q.body.stem);
        let (mut options, mut pairs, mut extra, mut answer) = (Vec::new(), Vec::new(), Vec::new(), String::new());
        match &q.key {
            Key::Single { correct } => options = q.body.options.iter().map(|c| OptView { html: r(&c.blocks), correct: c.id == *correct }).collect(),
            Key::Multiple { correct } => {
                options = q.body.options.iter().map(|c| OptView { html: r(&c.blocks), correct: correct.contains(&c.id) }).collect()
            }
            Key::Ordering { order } => {
                options = order
                    .iter()
                    .filter_map(|id| q.body.options.iter().find(|c| c.id == *id))
                    .map(|c| OptView { html: r(&c.blocks), correct: false })
                    .collect()
            }
            Key::Matching { pairs: p } => {
                let find = |v: &[Choice], id: &str| v.iter().find(|c| c.id == id).map(|c| r(&c.blocks)).unwrap_or_default();
                pairs = p.iter().map(|(l, rr)| (find(&q.body.left, l), find(&q.body.right, rr))).collect();
                extra = q.body.right.iter().filter(|c| !p.iter().any(|x| x.1 == c.id)).map(|c| r(&c.blocks)).collect();
            }
            Key::Number { expr: e, tol_abs, tol_rel } => {
                let value = expr::parse(e).ok().and_then(|x| x.eval(&vals));
                answer = format!(
                    "{}{}",
                    value.map(fmt_num).unwrap_or_else(|| "—".into()),
                    if *tol_abs > 0.0 {
                        format!(" ± {}", fmt_num(*tol_abs))
                    } else if *tol_rel > 0.0 {
                        format!(" ± {} %", fmt_num(tol_rel * 100.0))
                    } else {
                        String::new()
                    }
                );
                if !q.params.is_empty() {
                    answer.push_str(&format!(" ({})", e));
                }
            }
            Key::Formula { expr: e, vars } => answer = format!("{e}  [{}]", vars.join(", ")),
            Key::ShortText { accepted } => answer = accepted.join(" · "),
            Key::Open { criteria } => answer = criteria.clone(),
        }
        let params: Vec<(String, String, String)> = q
            .params
            .iter()
            .map(|(k, p)| (k.clone(), format!("{} … {}, Δ {}", fmt_num(p.min), fmt_num(p.max), fmt_num(p.step)), vals.get(k).map(|x| fmt_num(*x)).unwrap_or_default()))
            .collect();
        (stem, options, pairs, extra, answer, params)
    })
    .await
    .map_err(|e| AppError::internal(format!("join: {e}")))?;
    let (stem, options, pairs, extra, answer, params) = rendered;
    let tex_ok = state.tex.svg("x", false).is_some();
    render(&ViewPage {
        kind: v.q.key.kind().code(),
        points: fmt_num(v.q.points),
        has_params: !params.is_empty(),
        version: v.no,
        a,
        subject,
        topic,
        author,
        stem,
        options,
        pairs,
        extra,
        answer: if answer.is_empty() { t.get("q-no-answer") } else { answer },
        params,
        seed,
        tex_ok,
        c,
    })
}

// ---------------------------------------------------------------------------
// Действия: в банк кафедры, копия, архив
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CsrfForm {
    #[serde(rename = "_csrf")]
    csrf: String,
}

async fn simple(
    state: Arc<AppState>,
    auth: Auth,
    id: i64,
    csrf: &str,
    f: impl FnOnce(&Transaction<'_>, &QAccess, &User) -> AppResult<Result<i64, &'static str>> + Send + 'static,
    ok_key: &'static str,
) -> AppResult<Response> {
    auth.check_csrf(csrf)?;
    let me = auth.user.clone();
    let r = state
        .db
        .write(move |tx| {
            let a = question_scope(tx, &me, id)?;
            f(tx, &a, &me)
        })
        .await?;
    match r {
        Ok(to) => {
            state.push_flash(&auth.token_hash, Flash::Notice { key: ok_key, arg: None });
            Ok(Redirect::to(&format!("/bank/{to}")).into_response())
        }
        Err(key) => {
            state.push_flash(&auth.token_hash, Flash::Error { key });
            Ok(Redirect::to(&format!("/bank/{id}")).into_response())
        }
    }
}

fn set_col(tx: &Transaction<'_>, id: i64, sql: &str) -> AppResult<()> {
    tx.execute(sql, rusqlite::params![now_ms(), id])?;
    Ok(())
}

pub async fn publish(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>, Form(f): Form<CsrfForm>) -> AppResult<Response> {
    simple(state, auth, id, &f.csrf, |tx, a, _| {
        if !a.is_owner {
            return Err(AppError::NotFound);
        }
        set_col(tx, a.id, "UPDATE questions SET scope = 'department', updated_at = ?1 WHERE id = ?2")?;
        Ok(Ok(a.id))
    }, "q-published")
    .await
}

pub async fn unpublish(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>, Form(f): Form<CsrfForm>) -> AppResult<Response> {
    simple(state, auth, id, &f.csrf, |tx, a, _| {
        // Убрать из банка кафедры может автор; руководитель тоже, но вопрос
        // тогда уходит обратно в личный банк автора.
        if !a.can_edit || !a.department_scope {
            return Err(AppError::NotFound);
        }
        set_col(tx, a.id, "UPDATE questions SET scope = 'personal', updated_at = ?1 WHERE id = ?2")?;
        Ok(Ok(a.id))
    }, "q-unpublished")
    .await
}

pub async fn archive(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>, Form(f): Form<CsrfForm>) -> AppResult<Response> {
    simple(state, auth, id, &f.csrf, |tx, a, _| {
        if !a.can_edit {
            return Err(AppError::NotFound);
        }
        set_col(tx, a.id, "UPDATE questions SET status = 'archived', updated_at = ?1 WHERE id = ?2")?;
        Ok(Ok(a.id))
    }, "q-archived")
    .await
}

pub async fn restore(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>, Form(f): Form<CsrfForm>) -> AppResult<Response> {
    simple(state, auth, id, &f.csrf, |tx, a, _| {
        if !a.can_edit {
            return Err(AppError::NotFound);
        }
        set_col(tx, a.id, "UPDATE questions SET status = 'active', updated_at = ?1 WHERE id = ?2")?;
        Ok(Ok(a.id))
    }, "q-restored")
    .await
}

/// Копия кафедрального (или своего) вопроса в личный банк.
pub async fn copy(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>, Form(f): Form<CsrfForm>) -> AppResult<Response> {
    simple(state, auth, id, &f.csrf, |tx, a, me| {
        let v = current_version(tx, a.id)?;
        let now = now_ms();
        let mut title: String = a.title.chars().take(190).collect();
        title.push_str(" (копия)");
        tx.execute(
            "INSERT INTO questions (owner_id, department_id, subject_id, topic_id, copied_from, title, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            rusqlite::params![me.id, a.department_id, a.subject_id, a.topic_id, a.id, title, now],
        )?;
        let qid = tx.last_insert_rowid();
        save_version(tx, qid, &v.q, me.id)?;
        Ok(Ok(qid))
    }, "q-copied")
    .await
}

// ---------------------------------------------------------------------------
// Картинки
// ---------------------------------------------------------------------------

const MAX_IMAGE: usize = 5 * 1024 * 1024;

fn sniff(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

pub(crate) fn media_path(dir: &std::path::Path, hash: &[u8; 32]) -> std::path::PathBuf {
    let h = crate::security::hex(hash);
    dir.join(&h[0..2]).join(&h[2..4]).join(h)
}

/// Загрузка картинки из редактора. Ответ — JSON `{"id": 12}` или `{"error": "текст"}`.
pub async fn upload_media(State(state): State<Arc<AppState>>, auth: Auth, mp: Multipart) -> AppResult<Response> {
    staff(&auth.user)?;
    upload_media_any(state, auth, mp).await
}

/// Загрузка без проверки роли: права проверяет вызывающий (банк или фото к ответу).
pub async fn upload_media_any(state: Arc<AppState>, auth: Auth, mut mp: Multipart) -> AppResult<Response> {
    let dir = state.cfg.media_dir.clone().ok_or(AppError::NotFound)?;
    let t = crate::i18n::Tr::new(auth.user.lang);
    let mut csrf = None;
    let mut data = None;
    while let Some(field) = mp.next_field().await.map_err(|_| AppError::BadRequest)? {
        match field.name().unwrap_or("") {
            "_csrf" => csrf = Some(field.text().await.map_err(|_| AppError::BadRequest)?),
            "file" => {
                auth.check_csrf(csrf.as_deref().unwrap_or(""))?;
                data = Some(field.bytes().await.map_err(|_| AppError::BadRequest)?.to_vec());
            }
            _ => return Err(AppError::BadRequest),
        }
    }
    auth.check_csrf(csrf.as_deref().unwrap_or(""))?;
    let json = |v: serde_json::Value| ([(header::CONTENT_TYPE, "application/json")], v.to_string()).into_response();
    let Some(data) = data.filter(|d| !d.is_empty()) else {
        return Ok(json(serde_json::json!({ "error": t.get("q-err-img-type") })));
    };
    if data.len() > MAX_IMAGE {
        return Ok(json(serde_json::json!({ "error": t.get("q-err-img-big") })));
    }
    // SVG от людей не принимаем: внутри могут быть скрипты (02-db-schema.md, «Файлы»).
    let (Some(mime), Ok(size)) = (sniff(&data), imagesize::blob_size(&data)) else {
        return Ok(json(serde_json::json!({ "error": t.get("q-err-img-type") })));
    };
    if size.width == 0 || size.height == 0 || size.width > 10_000 || size.height > 10_000 {
        return Ok(json(serde_json::json!({ "error": t.get("q-err-img-type") })));
    }
    let hash = crate::security::sha256(&data);
    let path = media_path(&dir, &hash);
    let p2 = path.clone();
    let len = data.len();
    tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        if p2.exists() {
            return Ok(());
        }
        std::fs::create_dir_all(p2.parent().expect("parent"))?;
        // Сначала во временный файл, потом переименование: обрыв не оставит половину картинки.
        let tmp = p2.with_extension("part");
        std::fs::write(&tmp, &data)?;
        std::fs::rename(&tmp, &p2)
    })
    .await
    .map_err(|e| AppError::internal(format!("join: {e}")))?
    .map_err(|e| AppError::internal(format!("media write {}: {e}", path.display())))?;
    let me = auth.user.id;
    let (w, h) = (size.width as i64, size.height as i64);
    let id = state
        .db
        .write(move |tx| {
            if let Some(id) = tx.query_row("SELECT id FROM media WHERE sha256 = ?1", [&hash[..]], |r| r.get::<_, i64>(0)).optional()? {
                return Ok(id);
            }
            tx.execute(
                "INSERT INTO media (sha256, mime, size_bytes, width, height, uploaded_by, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![&hash[..], mime, len as i64, w, h, me, now_ms()],
            )?;
            Ok(tx.last_insert_rowid())
        })
        .await?;
    Ok(json(serde_json::json!({ "id": id, "markup": format!("[img:{id}]") })))
}

/// Картинка: сотрудникам кафедры, на которой её загрузили. Студенты получат
/// картинки внутри попытки на этапе 4.
pub async fn media(State(state): State<Arc<AppState>>, auth: Auth, Path(id): Path<i64>) -> AppResult<Response> {
    let dept = staff(&auth.user)?;
    let dir = state.cfg.media_dir.clone().ok_or(AppError::NotFound)?;
    let (hash, mime): (Vec<u8>, String) = state
        .db
        .read(move |c| {
            c.query_row(
                "SELECT m.sha256, m.mime FROM media m JOIN users u ON u.id = m.uploaded_by WHERE m.id = ?1 AND u.department_id = ?2",
                rusqlite::params![id, dept],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or(AppError::NotFound)
        })
        .await?;
    let hash: [u8; 32] = hash.try_into().map_err(|_| AppError::internal("sha256 length"))?;
    let path = media_path(&dir, &hash);
    let p2 = path.clone();
    let body = tokio::task::spawn_blocking(move || std::fs::read(p2))
        .await
        .map_err(|e| AppError::internal(format!("join: {e}")))?
        .map_err(|e| AppError::internal(format!("media read {}: {e}", path.display())))?;
    Ok((
        [(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, "private, max-age=86400".to_owned())],
        Body::from(body),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(s: &str) -> Vec<(String, String)> {
        serde_urlencoded::from_str(s).unwrap()
    }

    #[test]
    fn draft_roundtrip_all_kinds() {
        let cases = [
            "kind=single&points=1&stem=2%2B2%3F&opt=3&opt=4&opt=&correct=1",
            "kind=multiple&points=2&partial=on&stem=Simple&opt=2&opt=3&opt=4&correct=0&correct=1",
            "kind=ordering&points=1&stem=Order&opt=one&opt=two&opt=three",
            "kind=matching&points=1&stem=Match&left=a&right=1&left=b&right=2&extra=3",
            "kind=number&points=1&stem=Mass+%7Bm%7D&pname=m&pmin=2&pmax=9&pstep=1&answer=m*2&tol_abs=0%2C5",
            "kind=formula&points=1&stem=Derivative&answer=2x&formula_vars=x",
            "kind=short_text&points=1&stem=Capital&accepted=Tashkent%0D%0AToshkent",
            "kind=open&points=5&photo=on&stem=Prove&criteria=Full+proof",
        ];
        for s in cases {
            let (d, _) = Draft::from_form(&form(s));
            let q = d.to_question().unwrap_or_else(|e| panic!("{s}: {e}"));
            let back = Draft::from_question("t", 1, None, &q).to_question().unwrap();
            assert_eq!(back, q, "{s}");
        }
    }

    #[test]
    fn draft_errors() {
        let e = |s: &str| Draft::from_form(&form(s)).0.to_question().unwrap_err();
        assert_eq!(e("kind=single&points=1&stem=x&opt=a&opt=b"), "q-err-correct-one");
        assert_eq!(e("kind=single&points=1&stem=&opt=a&opt=b&correct=0"), "q-err-stem");
        assert_eq!(e("kind=number&points=1&stem=x&answer=2*"), "expr-err-end");
        assert_eq!(e("kind=number&points=0&stem=x&answer=2"), "q-err-points");
        assert_eq!(e("kind=matching&points=1&stem=x&left=a&right="), "q-err-pairs");
        assert_eq!(e("kind=number&points=1&stem=x&pname=pi&pmin=1&pmax=2&answer=1"), "q-err-param-name");
    }

    #[test]
    fn image_sniffing() {
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(sniff(b"<svg onload=alert(1)>"), None);
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
    }
}
