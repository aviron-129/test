//! Журнал аудита: админ видит весь, руководитель только свою кафедру.

use std::sync::Arc;

use askama::Template;
use axum::extract::{Query, State};
use axum::response::Response;
use serde::Deserialize;

use super::{Ctx, ctx, render};
use crate::AppState;
use crate::auth::Auth;
use crate::authz::audit_scope;
use crate::error::{AppError, AppResult};
const PAGE: i64 = 50;

#[derive(Deserialize)]
pub struct AuditQuery {
    before: Option<i64>,
}

pub struct AuditRow {
    pub at: i64,
    pub actor: String,
    pub action: String,
    pub target: String,
    pub detail: String,
}

impl AuditRow {
    pub fn at_text(&self) -> String {
        crate::text::format_utc(self.at)
    }
}

#[derive(Template)]
#[template(path = "audit.html")]
struct AuditPage {
    c: Ctx,
    rows: Vec<AuditRow>,
    next: Option<i64>,
}

pub async fn page(
    State(state): State<Arc<AppState>>,
    auth: Auth,
    Query(q): Query<AuditQuery>,
) -> AppResult<Response> {
    let Some(dept) = audit_scope(&auth.user) else {
        return Err(AppError::NotFound);
    };
    let before = q.before.unwrap_or(i64::MAX);
    let c = ctx(&state, &auth, "/audit");
    let t = c.t;
    let (rows, next) = state
        .db
        .read(move |c| {
            let mut st = c.prepare_cached(
                "SELECT a.id, a.created_at, a.action, act.login, tgt.login, a.detail
                 FROM audit_log a
                 LEFT JOIN users act ON act.id = a.actor_id
                 LEFT JOIN users tgt ON tgt.id = a.target_user_id
                 WHERE a.id < ?1 AND (?2 IS NULL OR a.department_id = ?2)
                 ORDER BY a.id DESC LIMIT ?3",
            )?;
            let mut rows = Vec::new();
            let mut last_id = None;
            let mut more = false;
            let mut it = st.query(rusqlite::params![before, dept, PAGE + 1])?;
            while let Some(r) = it.next()? {
                if rows.len() as i64 == PAGE {
                    more = true;
                    break;
                }
                last_id = Some(r.get::<_, i64>(0)?);
                let action: String = r.get(2)?;
                let detail: Option<String> = r.get(5)?;
                let detail = detail
                    .and_then(|d| serde_json::from_str::<serde_json::Value>(&d).ok())
                    .map(|v| {
                        ["group", "code", "name", "login"]
                            .iter()
                            .filter_map(|k| v.get(*k).and_then(|x| x.as_str()).map(str::to_owned))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                rows.push(AuditRow {
                    at: r.get(1)?,
                    actor: r
                        .get::<_, Option<String>>(3)?
                        .unwrap_or_else(|| t.get("audit-console")),
                    action: t.get(&format!("audit-{}", action.replace('_', "-"))),
                    target: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                    detail,
                });
            }
            Ok((rows, if more { last_id } else { None }))
        })
        .await?;
    render(&AuditPage { c, rows, next })
}
