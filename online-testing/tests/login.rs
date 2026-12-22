//! Вход, сессии, пароли.

mod common;

use axum::http::StatusCode;
use common::{PW, World, extract_password};

#[tokio::test]
async fn login_sets_strict_httponly_cookie_and_redirects_home() {
    let w = World::new();
    w.seed().await;
    let mut c = w.client();
    let r = c.login("teacher1", PW).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    let cookie = r
        .set_cookie
        .iter()
        .find(|c| c.starts_with("sid="))
        .expect("cookie сессии");
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Strict"));
    assert_eq!(c.get("/").await.location.as_deref(), Some("/groups"));
    // В базе лежит только хэш токена.
    let token = c.cookie.clone().unwrap();
    let stored = w.count("SELECT count(*) FROM sessions").await;
    assert_eq!(stored, 1);
    let raw_hits: i64 = w
        .sql(move |tx| {
            tx.query_row(
                "SELECT count(*) FROM sessions WHERE hex(token_hash) = upper(?1)",
                [token],
                |r| r.get(0),
            )
        })
        .await;
    assert_eq!(raw_hits, 0, "токен не должен храниться в открытом виде");
}

#[tokio::test]
async fn login_is_case_insensitive_for_login() {
    let w = World::new();
    w.seed().await;
    let r = w.client().login("  Teacher1 ", PW).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn wrong_password_and_unknown_login_look_the_same() {
    let w = World::new();
    w.seed().await;
    let a = w.client().login("teacher1", "wrong-password").await;
    let b = w.client().login("nobody.here", "wrong-password").await;
    assert_eq!(a.status, StatusCode::UNAUTHORIZED);
    assert_eq!(b.status, StatusCode::UNAUTHORIZED);
    assert!(a.set_cookie.iter().all(|c| !c.starts_with("sid=")));
    let msg = |s: &str| {
        s[s.find("role=\"alert\"").unwrap()..]
            .split('<')
            .next()
            .unwrap()
            .to_owned()
    };
    assert_eq!(msg(&a.body), msg(&b.body));
}

#[tokio::test]
async fn ten_failures_pause_the_login_even_with_right_password() {
    let w = World::new();
    w.seed().await;
    let mut c = w.client();
    for i in 0..9 {
        let r = c.login("student1", "nope").await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "попытка {i}");
    }
    let r = c.login("student1", "nope").await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    let r = c.login("student1", PW).await;
    assert_eq!(
        r.status,
        StatusCode::TOO_MANY_REQUESTS,
        "верный пароль во время паузы не пускает"
    );
    // Другой логин не задет.
    assert_eq!(
        w.client().login("student2", PW).await.status,
        StatusCode::SEE_OTHER
    );
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'login_failed_lockout'")
            .await,
        1
    );
}

#[tokio::test]
async fn blocked_user_cannot_sign_in() {
    let w = World::new();
    let ids = w.seed().await;
    w.sql(move |tx| {
        tx.execute(
            "UPDATE users SET status = 'blocked' WHERE id = ?1",
            [ids.s1],
        )
    })
    .await;
    let r = w.client().login("student1", PW).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert!(r.set_cookie.iter().all(|c| !c.starts_with("sid=")));
}

#[tokio::test]
async fn logout_kills_the_session_on_the_server() {
    let w = World::new();
    w.seed().await;
    let mut c = w.login("teacher1").await;
    let stolen = c.cookie.clone();
    let r = c.post("/logout", &[]).await;
    assert_eq!(r.location.as_deref(), Some("/login"));
    // Старая cookie, сохранённая кем-то, больше не работает.
    let mut thief = w.client();
    thief.cookie = stolen;
    assert_eq!(
        thief.get("/groups").await.location.as_deref(),
        Some("/login")
    );
    assert_eq!(w.count("SELECT count(*) FROM sessions").await, 0);
}

#[tokio::test]
async fn temporary_password_must_be_changed_first() {
    let w = World::new();
    let ids = w.seed().await;
    let mut admin = w.login("admin").await;
    let r = admin
        .post(
            &format!("/users/{}/reset-password", ids.t1),
            &[("back", "/users")],
        )
        .await;
    assert_eq!(r.location.as_deref(), Some("/users"));
    let page = admin.get("/users").await;
    let temp = extract_password(&page.body).expect("временный пароль показан");
    // Второй раз пароль не показывается.
    assert!(extract_password(&admin.get("/users").await.body).is_none());

    let mut t = w.client();
    assert_eq!(
        t.login("teacher1", &temp).await.status,
        StatusCode::SEE_OTHER
    );
    assert_eq!(
        t.get("/groups").await.location.as_deref(),
        Some("/password")
    );
    assert_eq!(t.get("/users").await.location.as_deref(), Some("/password"));
    t.get("/password").await;
    let r = t
        .post(
            "/password",
            &[("old", &temp), ("new", "short"), ("repeat", "short")],
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = t
        .post(
            "/password",
            &[
                ("old", &temp),
                ("new", "teacher1-pass"),
                ("repeat", "teacher1-pass"),
            ],
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "пароль с логином внутри не принимается"
    );
    let r = t
        .post(
            "/password",
            &[
                ("old", &temp),
                ("new", "sosna-kedr-lipa"),
                ("repeat", "sosna-kedr-lipa"),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(t.get("/groups").await.status, StatusCode::OK);
}

#[tokio::test]
async fn password_change_closes_other_sessions() {
    let w = World::new();
    w.seed().await;
    let mut phone = w.login("student1").await;
    let mut laptop = w.login("student1").await;
    laptop.get("/password").await;
    let r = laptop
        .post(
            "/password",
            &[
                ("old", PW),
                ("new", "novyi-parol-77"),
                ("repeat", "novyi-parol-77"),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(
        phone.get("/tests").await.location.as_deref(),
        Some("/login")
    );
    assert_eq!(laptop.get("/tests").await.status, StatusCode::OK);
    assert_eq!(
        w.client().login("student1", PW).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        w.client().login("student1", "novyi-parol-77").await.status,
        StatusCode::SEE_OTHER
    );
}

#[tokio::test]
async fn expired_session_is_rejected() {
    let w = World::new();
    w.seed().await;
    let mut c = w.login("student1").await;
    w.sql(|tx| {
        tx.execute(
            "UPDATE sessions SET created_at = created_at - 100000, expires_at = created_at - 50000",
            [],
        )
    })
    .await;
    assert_eq!(c.get("/tests").await.location.as_deref(), Some("/login"));
}

#[tokio::test]
async fn forged_cookie_is_rejected() {
    let w = World::new();
    w.seed().await;
    let mut c = w.client();
    c.cookie = Some("00".repeat(32));
    assert_eq!(c.get("/tests").await.location.as_deref(), Some("/login"));
    c.cookie = Some("not-hex".into());
    assert_eq!(c.get("/tests").await.location.as_deref(), Some("/login"));
}

#[tokio::test]
async fn post_without_valid_csrf_is_refused() {
    let w = World::new();
    let ids = w.seed().await;
    let mut c = w.login("teacher1").await;
    let path = format!("/users/{}/reset-password", ids.s1);
    let r = c
        .post_raw(&path, &[("_csrf", &"ab".repeat(32)), ("back", "/")], &[])
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = c.post_raw(&path, &[("back", "/")], &[]).await;
    assert!(r.status.is_client_error());
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'password_reset'")
            .await,
        0
    );
}

#[tokio::test]
async fn cross_site_post_is_refused_before_handler() {
    let w = World::new();
    w.seed().await;
    let mut c = w.client();
    let r = c
        .post_raw(
            "/login",
            &[("login", "teacher1"), ("password", PW)],
            &[("origin", "https://evil.example")],
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = c
        .post_raw(
            "/login",
            &[("login", "teacher1"), ("password", PW)],
            &[("sec-fetch-site", "cross-site")],
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = c
        .post_raw(
            "/login",
            &[("login", "teacher1"), ("password", PW)],
            &[("origin", "http://localhost")],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn open_redirect_through_back_is_not_possible() {
    let w = World::new();
    w.seed().await;
    let mut c = w.client();
    for back in ["https://evil.example", "//evil.example", "/\\evil.example"] {
        let r = c
            .post_raw("/lang", &[("lang", "en"), ("back", back)], &[])
            .await;
        assert_eq!(r.location.as_deref(), Some("/"), "back={back}");
    }
}

#[tokio::test]
async fn login_page_has_only_the_form() {
    let w = World::new();
    let mut c = w.client();
    let page = c.get("/login").await.body;
    assert!(page.contains("login-form"));
    assert!(!page.contains("Перед началом теста"));
    assert!(!page.contains("О системе"));
    assert!(!page.contains("Логин и пароль выдаёт преподаватель"));
}

#[tokio::test]
async fn security_headers_are_set() {
    let w = World::new();
    let res = tower::ServiceExt::oneshot(
        w.app.clone(),
        axum::http::Request::get("/login")
            .body(axum::body::Body::empty())
            .unwrap(),
    )
    .await
    .unwrap();
    let h = res.headers();
    assert!(
        h.get("content-security-policy")
            .unwrap()
            .to_str()
            .unwrap()
            .contains("default-src 'self'")
    );
    assert_eq!(h.get("x-content-type-options").unwrap(), "nosniff");
    assert_eq!(h.get("cache-control").unwrap(), "no-store");
}
