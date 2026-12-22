//! Страницы открываются на всех трёх языках, а у всех ключей из шаблонов
//! есть перевод.

mod common;

use axum::http::StatusCode;
use common::World;
use zaochka_test::i18n::{Lang, Tr};

#[tokio::test]
async fn every_page_renders_in_every_language() {
    let w = World::new();
    let ids = w.seed().await;
    for lang in ["ru", "uz", "en"] {
        for (login, pages) in [
            (
                "admin",
                vec![
                    "/admin".to_owned(),
                    "/users".into(),
                    "/audit".into(),
                    format!("/departments/{}", ids.d1),
                    "/profile".into(),
                ],
            ),
            (
                "head1",
                vec![
                    format!("/departments/{}", ids.d1),
                    "/groups".into(),
                    "/users".into(),
                    "/audit".into(),
                    format!("/groups/{}", ids.g1),
                ],
            ),
            (
                "teacher1",
                vec![
                    "/groups".to_owned(),
                    format!("/groups/{}", ids.g1),
                    "/users".into(),
                    "/password".into(),
                ],
            ),
            ("student1", vec!["/tests".to_owned(), "/profile".into()]),
        ] {
            let mut c = w.login(login).await;
            c.get("/profile").await;
            c.post("/lang", &[("lang", lang), ("back", "/")]).await;
            for p in pages {
                let r = c.get(&p).await;
                assert_eq!(r.status, StatusCode::OK, "{login} {lang} {p}");
                assert!(
                    r.body.contains(&format!("<html lang=\"{lang}\"")),
                    "{login} {lang} {p}"
                );
            }
        }
        let mut anon = w.client();
        anon.post_raw("/lang", &[("lang", lang), ("back", "/login")], &[])
            .await;
    }
}

#[tokio::test]
async fn admin_edits_department_with_pencil() {
    let w = World::new();
    let ids = w.seed().await;
    let url = format!("/departments/{}", ids.d1);

    // Карандаш и форма есть только у администратора, форма стоит выше списков.
    let mut h = w.login("head1").await;
    let page = h.get(&url).await.body;
    assert!(!page.contains("href=\"#edit\"") && !page.contains("id=\"edit\""));
    let mut a = w.login("admin").await;
    let page = a.get(&url).await.body;
    assert!(page.contains("href=\"#edit\""));
    assert_eq!(page.matches("name=\"name_ru\"").count(), 1);
    assert!(page.find("id=\"edit\"").unwrap() < page.find("/heads\"").unwrap());

    let r = a
        .post(&url, &[("name_ru", "Высшая математика"), ("code", "ВМ"), ("name_en", "Mathematics")])
        .await;
    assert_eq!((r.status, r.location.as_deref()), (StatusCode::SEE_OTHER, Some(url.as_str())));
    let page = a.get(&url).await.body;
    assert!(page.contains("<h1>Высшая математика</h1>"));
    assert!(page.contains("value=\"ВМ\"") && page.contains("value=\"Mathematics\""));

    // Ошибка возвращает к открытой форме и ничего не меняет.
    let edit = format!("{url}#edit");
    for form in [
        [("name_ru", "Другое"), ("code", "D2")],
        [("name_ru", "Другое"), ("code", "с пробелом")],
        [("name_ru", " "), ("code", "ВМ")],
    ] {
        let r = a.post(&url, &form).await;
        assert_eq!(r.location.as_deref(), Some(edit.as_str()), "{form:?}");
        let page = a.get(&url).await.body;
        assert!(page.contains("class=\"alert\"") && page.contains("<h1>Высшая математика</h1>"), "{form:?}");
    }
}

#[test]
fn template_keys_have_translations() {
    let root = env!("CARGO_MANIFEST_DIR");
    let mut keys = Vec::new();
    for dir in ["templates", "src", "src/web"] {
        for e in std::fs::read_dir(format!("{root}/{dir}")).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                continue;
            }
            let s = std::fs::read_to_string(&p).unwrap();
            for marker in ["t.get(\"", "t.n(\"", "t.a(\"", "key: \"", "Some(\""] {
                for part in s.split(marker).skip(1) {
                    let k: String = part
                        .chars()
                        .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-')
                        .collect();
                    if part[k.len()..].starts_with('"') && k.contains('-') {
                        keys.push(k);
                    }
                }
            }
        }
    }
    // Ключи, которые собираются из частей в коде.
    for r in ["admin", "head", "teacher", "student"] {
        keys.push(format!("role-{r}"));
        keys.push(format!("roles-{r}"));
    }
    for n in [
        "departments",
        "users",
        "audit",
        "department",
        "groups",
        "people",
        "students",
        "tests",
    ] {
        keys.push(format!("nav-{n}"));
    }
    for a in [
        "user-create",
        "user-import",
        "password-reset",
        "user-block",
        "user-unblock",
        "department-create",
        "department-update",
        "group-create",
        "group-member-add",
        "group-member-remove",
        "score-override",
        "test-publish",
        "login-failed-lockout",
    ] {
        keys.push(format!("audit-{a}"));
    }
    for k in [
        "users-title-admin",
        "users-title-head",
        "users-title-teacher",
        "user-blocked",
        "user-unblocked",
    ] {
        keys.push(k.to_owned());
    }
    keys.sort();
    keys.dedup();
    assert!(
        keys.len() > 100,
        "ключей подозрительно мало: {}",
        keys.len()
    );
    let ignore = ["x-request-id", "sec-fetch-site"];
    for lang in Lang::ALL {
        let t = Tr::new(lang);
        for k in keys.iter().filter(|k| !ignore.contains(&k.as_str())) {
            assert!(t.has(k), "нет перевода {k} ({})", lang.code());
        }
    }
}

#[tokio::test]
async fn language_chosen_on_login_page_sticks_to_user() {
    let w = World::new();
    w.seed().await;
    let mut c = w.client();
    let r = c
        .post_raw("/lang", &[("lang", "uz"), ("back", "/login")], &[])
        .await;
    let lang_cookie = r
        .set_cookie
        .iter()
        .find(|s| s.starts_with("lang="))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let req = axum::http::Request::post("/login")
        .header("host", "localhost")
        .header("cookie", lang_cookie)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(axum::body::Body::from(format!(
            "login=student1&password={}",
            common::PW
        )))
        .unwrap();
    let res = tower::ServiceExt::oneshot(w.app.clone(), req)
        .await
        .unwrap();
    let sid = res.headers().get_all("set-cookie").iter().find_map(|v| {
        let v = v.to_str().unwrap();
        v.strip_prefix("sid=")
            .map(|x| x.split(';').next().unwrap().to_owned())
    });
    c.cookie = sid;
    assert!(c.get("/tests").await.body.contains("<html lang=\"uz\""));
}
