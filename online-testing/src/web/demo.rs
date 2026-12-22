//! Вымышленные студенты кафедры: добавить и удалить. Только администратор.
//!
//! Добавить можно, лишь пока включён `DEMO_LOGIN`, чтобы вымышленное не попало
//! в настоящую работу. Удалить можно всегда.

use std::sync::Arc;

use askama::Template;
use axum::Form;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Redirect, Response};
use rusqlite::Connection;
use serde::Deserialize;

use super::{Ctx, ctx, import, render};
use crate::auth::Auth;
use crate::error::{AppError, AppResult};
use crate::security::{issue_passwords, random_bytes};
use crate::{AppState, Flash, authz, demo, now_ms};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CsrfForm {
    #[serde(rename = "_csrf")]
    csrf: String,
}

fn admin(auth: &Auth, f: &CsrfForm) -> AppResult<()> {
    auth.check_csrf(&f.csrf)?;
    if authz::is_admin(&auth.user) { Ok(()) } else { Err(AppError::NotFound) }
}

fn department(c: &Connection, id: i64) -> AppResult<()> {
    let ok: bool = c.query_row("SELECT EXISTS (SELECT 1 FROM departments WHERE id = ?1)", [id], |r| r.get(0))?;
    if ok { Ok(()) } else { Err(AppError::NotFound) }
}

#[derive(Template)]
#[template(path = "demo_done.html")]
struct DonePage {
    c: Ctx,
    dept: i64,
    rows: Vec<demo::Student>,
    file: String,
}

pub async fn fill(State(state): State<Arc<AppState>>, auth: Auth, Path(dept): Path<i64>, Form(f): Form<CsrfForm>) -> AppResult<Response> {
    admin(&auth, &f)?;
    if !state.cfg.demo_login {
        return Err(AppError::NotFound);
    }
    let seed = u64::from_le_bytes(random_bytes::<8>());
    let plan = state
        .db
        .read(move |c| {
            department(c, dept)?;
            demo::plan(c, dept, seed)
        })
        .await?;
    // Пароли считаются до транзакции записи, базу на это время не держим.
    let secrets = issue_passwords(plan.students()).await?;
    let actor = auth.user.id;
    let rows = state.db.write(move |tx| demo::fill(tx, actor, dept, &plan, secrets, now_ms())).await?;
    if rows.is_empty() {
        state.push_flash(&auth.token_hash, Flash::Error { key: "demo-err-none" });
        return Ok(Redirect::to(&format!("/departments/{dept}")).into_response());
    }
    let c = ctx(&state, &auth, &format!("/departments/{dept}"));
    let t = c.t;
    let headers = ["col-name", "col-group", "login-label", "password-label"].map(|k| t.get(k));
    let table: Vec<Vec<String>> = rows.iter().map(|r| vec![r.name.clone(), r.group.clone(), r.login.clone(), r.password.clone()]).collect();
    let file = import::store_passwords(&state, auth.user.id, &headers, &table)?;
    render(&DonePage { c, dept, rows, file })
}

pub async fn clear(State(state): State<Arc<AppState>>, auth: Auth, Path(dept): Path<i64>, Form(f): Form<CsrfForm>) -> AppResult<Response> {
    admin(&auth, &f)?;
    let actor = auth.user.id;
    let images = state.cfg.media_dir.as_ref().map(|d| d.join("attempts"));
    let n = state
        .db
        .write(move |tx| {
            department(tx, dept)?;
            let done = demo::clear(tx, actor, dept)?;
            // Номера попыток база выдаст заново, поэтому старые картинки вопросов
            // убираем до фиксации: новая попытка не должна получить чужую.
            if let Some(dir) = images {
                for id in &done.attempts {
                    match std::fs::remove_dir_all(dir.join(id.to_string())) {
                        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                            return Err(AppError::internal(format!("картинки попытки {id}: {e}")));
                        }
                        _ => {}
                    }
                }
            }
            Ok(done.students)
        })
        .await?;
    state.push_flash(&auth.token_hash, Flash::Notice { key: "demo-cleared", arg: Some(n.to_string()) });
    Ok(Redirect::to(&format!("/departments/{dept}")).into_response())
}
