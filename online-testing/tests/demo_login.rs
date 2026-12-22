//! Вход из списка без пароля: только при DEMO_LOGIN и никогда под администратором.

mod common;

use axum::http::StatusCode;
use common::{Client, PW, Resp, World};
use zaochka_test::{AppState, Config, web};

fn switch(w: &mut World, demo_login: bool) {
    w.state = AppState::new(w.db.clone(), Config { demo_login, ..Config::default() });
    w.app = web::router(w.state.clone());
}

fn demo() -> World {
    let mut w = World::new();
    switch(&mut w, true);
    w
}

async fn enter(c: &mut Client, id: i64) -> Resp {
    c.post_raw("/login/as", &[("user", &id.to_string())], &[]).await
}

const ENTRIES: &str = "SELECT count(*) FROM audit_log WHERE action = 'login_from_list'";

#[tokio::test]
async fn off_by_default_on_the_server_too() {
    let w = World::new();
    let ids = w.seed().await;
    let mut c = w.client();
    assert!(!c.get("/login").await.body.contains("/login/as"));
    let r = enter(&mut c, ids.t1).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert!(c.cookie.is_none());
    assert_eq!(w.count("SELECT count(*) FROM sessions").await, 0);
    assert_eq!(w.count(ENTRIES).await, 0);
}

#[tokio::test]
async fn list_has_active_people_without_admin() {
    let w = demo();
    let ids = w.seed().await;
    w.sql(move |tx| tx.execute("UPDATE users SET status = 'blocked' WHERE id = ?1", [ids.t2])).await;
    let mut c = w.client();
    let ok = c.get("/login").await.body;
    let failed = c.login("teacher1", "nope").await.body;
    for body in [ok, failed] {
        for id in [ids.head1, ids.head1b, ids.head2, ids.t1, ids.t1b, ids.s1, ids.s1b, ids.s2] {
            assert!(body.contains(&format!("name=\"user\" value=\"{id}\"")), "{id}");
        }
        for id in [ids.admin, ids.t2] {
            assert!(!body.contains(&format!("name=\"user\" value=\"{id}\"")), "{id}");
        }
    }
}

#[tokio::test]
async fn empty_base_has_no_block() {
    assert!(!demo().client().get("/login").await.body.contains("/login/as"));
}

#[tokio::test]
async fn enters_as_the_person_and_logs_it() {
    let w = demo();
    let ids = w.seed().await;
    for (id, home) in [(ids.head1, format!("/departments/{}", ids.d1)), (ids.t1, "/groups".into()), (ids.s1, "/tests".into())] {
        let mut c = w.client();
        let r = enter(&mut c, id).await;
        assert_eq!(r.status, StatusCode::SEE_OTHER);
        assert_eq!(c.get("/").await.location, Some(home.clone()));
        assert_eq!(c.get(&home).await.status, StatusCode::OK);
        // Права те же, что у этого человека при входе по паролю.
        assert_eq!(c.get("/admin").await.status, StatusCode::NOT_FOUND);
    }
    assert_eq!(w.count(ENTRIES).await, 3);
    let log = w.login("admin").await.get("/audit").await.body.replace('\u{a0}', " ");
    assert_eq!(log.matches("Вход из списка").count(), 3);
    // Обычный вход так не помечается.
    w.login("teacher1").await;
    assert_eq!(w.count(ENTRIES).await, 3);
}

#[tokio::test]
async fn admin_blocked_and_unknown_are_refused() {
    let w = demo();
    let ids = w.seed().await;
    w.sql(move |tx| tx.execute("UPDATE users SET status = 'blocked' WHERE id = ?1", [ids.t2])).await;
    for id in [ids.admin, ids.t2, 999_999] {
        let mut c = w.client();
        assert_eq!(enter(&mut c, id).await.status, StatusCode::NOT_FOUND, "{id}");
        assert!(c.cookie.is_none());
    }
    let r = w.client().post_raw("/login/as", &[("user", &ids.t1.to_string())], &[("origin", "https://evil.example")]).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(w.count("SELECT count(*) FROM sessions").await, 0);
    assert_eq!(w.count(ENTRIES).await, 0);
}

#[tokio::test]
async fn temporary_password_does_not_stop_the_list_but_stops_the_password_login() {
    let w = demo();
    let ids = w.seed().await;
    w.sql(move |tx| tx.execute("UPDATE users SET must_change_password = 1 WHERE id = ?1", [ids.t1])).await;
    let mut c = w.client();
    enter(&mut c, ids.t1).await;
    assert_eq!(c.get("/groups").await.status, StatusCode::OK);
    let mut p = w.login("teacher1").await;
    assert_eq!(p.get("/groups").await.location.as_deref(), Some("/password"));
}

#[tokio::test]
async fn switching_off_closes_only_passwordless_sessions() {
    let mut w = demo();
    let ids = w.seed().await;
    let mut listed = w.client();
    enter(&mut listed, ids.t1).await;
    let mut typed = w.client();
    typed.login("teacher1", PW).await;
    switch(&mut w, false);
    listed.app = w.app.clone();
    typed.app = w.app.clone();
    assert_eq!(listed.get("/groups").await.location.as_deref(), Some("/login"));
    assert_eq!(typed.get("/groups").await.status, StatusCode::OK);
}
