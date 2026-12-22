//! Страница гостя: видны только кафедры и ФИО сотрудников, остальное закрыто.

mod common;

use axum::http::StatusCode;
use common::World;
use zaochka_test::{AppState, Config, web};

fn with_guest_page() -> World {
    let mut w = World::new();
    w.state = AppState::new(w.db.clone(), Config { guest_page: true, ..Config::default() });
    w.app = web::router(w.state.clone());
    w
}

#[tokio::test]
async fn off_by_default() {
    let w = World::new();
    w.seed().await;
    let mut c = w.client();
    assert!(!c.get("/login").await.body.contains("/guest"));
    assert_eq!(c.get("/guest").await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn shows_departments_and_active_staff_names_only() {
    let w = with_guest_page();
    w.seed().await;
    // У каждого своя фамилия, чтобы по странице было видно, кто на неё попал.
    w.sql(|tx| tx.execute_batch(
        "UPDATE users SET last_name = 'Фамилия-' || login, middle_name = 'Отчество';
         UPDATE users SET status = 'blocked' WHERE login = 'teacher2';",
    ))
    .await;
    let users: Vec<(String, String, String)> = w
        .db
        .read(|c| {
            Ok(c.prepare("SELECT login, role, status FROM users")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<Result<_, _>>()?)
        })
        .await
        .unwrap();
    let mut c = w.client();
    assert!(c.get("/login").await.body.contains("href=\"/guest\""));
    for lang in ["ru", "uz", "en"] {
        c.post_raw("/lang", &[("lang", lang), ("back", "/guest")], &[]).await;
        let r = c.get("/guest").await;
        assert_eq!(r.status, StatusCode::OK);
        assert_eq!(r.body.matches("<h2>").count() as i64, w.count("SELECT count(*) FROM departments").await);
        for (login, role, status) in &users {
            let expected = matches!(role.as_str(), "head" | "teacher") && status == "active";
            let name = format!("<li>Фамилия-{login} ");
            assert_eq!(r.body.contains(&name), expected, "{login} {role} {status}");
        }
        // Логин нигде, кроме подставленной фамилии, не встречается.
        let rest = r.body.replace("Фамилия-", "\u{0}");
        for (login, ..) in &users {
            assert_eq!(rest.matches(login.as_str()).count(), rest.matches(&format!("\u{0}{login}")).count(), "{login}");
        }
    }
}

#[tokio::test]
async fn guest_gets_no_session_and_no_other_page() {
    let w = with_guest_page();
    let ids = w.seed().await;
    let mut c = w.client();
    assert_eq!(c.get("/guest").await.status, StatusCode::OK);
    assert!(c.cookie.is_none());
    assert_eq!(w.count("SELECT count(*) FROM sessions").await, 0);
    for p in ["/", "/admin", "/users", "/audit", "/groups", "/bank", "/tests", "/profile", &format!("/departments/{}", ids.d1)] {
        assert_eq!(c.get(p).await.location.as_deref(), Some("/login"), "{p}");
    }
    for p in ["/guest", "/guest/enter", "/guest/as"] {
        assert!(c.post_raw(p, &[("role", "admin")], &[]).await.status.is_client_error(), "{p}");
    }
}

#[tokio::test]
async fn empty_base_and_logged_in_user() {
    let w = with_guest_page();
    assert!(w.client().get("/guest").await.body.contains("Кафедр пока нет"));
    w.seed().await;
    let mut t = w.login("teacher1").await;
    assert_eq!(t.get("/guest").await.location.as_deref(), Some("/"));
}
