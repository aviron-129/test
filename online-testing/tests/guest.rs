//! Гостевой режим: вход без пароля, роли, прохождение теста, запрет на
//! изменения и полная изоляция от рабочей базы.

mod common;

use std::sync::Arc;

use axum::http::{StatusCode, header};
use common::{Client, World};
use zaochka_test::question::{Key, Kind, expr};
use zaochka_test::{AppState, Config, default_tex, demo, testing, web};

struct Site {
    w: World,
    demo: Arc<AppState>,
    _dir: tempfile::TempDir,
}

async fn site() -> Site {
    let mut w = World::new();
    let dir = tempfile::tempdir().unwrap();
    let cfg = Config { guest_login: true, ..Config::default() };
    let demo = demo::open(dir.path(), &cfg, default_tex()).await.unwrap();
    let main = AppState::with_tex(w.db.clone(), cfg, demo.tex.clone());
    w.app = web::site(main, Some(demo.clone()));
    Site { w, demo, _dir: dir }
}

impl Site {
    async fn guest(&self) -> Client {
        let mut c = self.w.client();
        let r = c.post_raw("/guest/enter", &[], &[]).await;
        assert_eq!(r.status, StatusCode::SEE_OTHER);
        assert_eq!(r.location.as_deref(), Some("/guest"));
        assert!(c.cookie.as_deref().unwrap().starts_with('g'));
        c
    }
    async fn n(&self, sql: &'static str) -> i64 {
        self.demo.db.read(move |c| Ok(c.query_row(sql, [], |r| r.get(0))?)).await.unwrap()
    }
}

async fn become_(c: &mut Client, role: &str, dept: i64) {
    let r = c.post("/guest/as", &[("role", role), ("dept", &dept.to_string())]).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{role} {dept}: {}", r.body);
}

#[tokio::test]
async fn off_by_default() {
    let w = World::new();
    w.seed().await;
    let mut c = w.client();
    assert!(!c.get("/login").await.body.contains("/guest/enter"));
    assert_eq!(c.post_raw("/guest/enter", &[], &[]).await.status, StatusCode::NOT_FOUND);
    assert!(c.cookie.is_none());
    // Cookie гостя, оставшаяся с включённого режима, ничего не открывает.
    c.cookie = Some(format!("g{}", "0".repeat(64)));
    assert_eq!(c.get("/admin").await.location.as_deref(), Some("/login"));
    // Настоящему пользователю страницы гостя не нужны.
    let mut t = w.login("teacher1").await;
    assert_eq!(t.get("/guest").await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.post("/guest/as", &[("role", "admin")]).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn demo_has_everything_and_all_pages_open() {
    let s = site().await;
    assert_eq!(s.n("SELECT count(*) FROM departments").await, 4);
    assert_eq!(s.n("SELECT count(*) FROM (SELECT DISTINCT v.kind, q.department_id FROM question_versions v JOIN questions q ON q.id = v.question_id)").await, 32);
    assert_eq!(s.n("SELECT count(*) FROM (SELECT last_name, first_name, middle_name FROM users GROUP BY 1, 2, 3 HAVING count(*) > 1)").await, 0, "имена не повторяются");
    assert!(s.n("SELECT count(*) FROM attempts WHERE status = 'submitted' AND auto_score > 0").await >= 20);
    assert!(s.n("SELECT count(*) FROM attempts WHERE flagged").await > 0);
    // Отличник на каждой кафедре набирает всё, кроме непроверенного развёрнутого ответа (4 балла).
    assert!(s.n("SELECT count(*) FROM attempts WHERE auto_score = max_score - 4 AND pending_manual = 1").await >= 4);

    let mut c = s.guest().await;
    for lang in ["ru", "uz", "en"] {
        become_(&mut c, "admin", 1).await;
        c.post("/lang", &[("lang", lang), ("back", "/guest")]).await;
        let r = c.get("/guest").await;
        assert_eq!(r.status, StatusCode::OK);
        assert!(r.body.contains(&format!("<html lang=\"{lang}\"")));
        assert_eq!(r.body.matches("value=\"student\" class=").count(), 8, "по два открытых теста на кафедру");
        for p in ["/admin", "/users", "/audit", "/departments/2"] {
            assert_eq!(c.get(p).await.status, StatusCode::OK, "admin {p}");
        }
        for dept in 1..=4 {
            become_(&mut c, "head", dept).await;
            for p in [format!("/departments/{dept}"), format!("/departments/{dept}/subjects"), "/bank?tab=dept".into(), "/groups".into(), "/users".into(), "/audit".into()] {
                assert_eq!(c.get(&p).await.status, StatusCode::OK, "head {p}");
            }
            become_(&mut c, "teacher", dept).await;
            for p in ["/groups", "/users", "/bank", "/bank?tab=dept", "/tests", "/tests?status=published"] {
                assert_eq!(c.get(p).await.status, StatusCode::OK, "teacher {p}");
            }
            become_(&mut c, "student", dept).await;
            assert_eq!(c.get("/tests").await.status, StatusCode::OK);
        }
    }
    // Каждый вопрос, тест, назначение и попытка открываются у своего преподавателя.
    for (sql, path) in [
        ("SELECT owner_id, id FROM questions", "/bank/"),
        ("SELECT author_id, id FROM tests", "/tests/"),
        ("SELECT created_by, id FROM assignments", "/assignments/"),
        ("SELECT a.created_by, x.id FROM attempts x JOIN assignments a ON a.id = x.assignment_id", "/attempts/"),
    ] {
        let rows: Vec<(i64, i64)> = s
            .demo
            .db
            .read(move |c| Ok(c.prepare(sql)?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?))
            .await
            .unwrap();
        assert!(!rows.is_empty());
        for (user, id) in rows {
            c.post("/guest/as", &[("user", &user.to_string())]).await;
            assert_eq!(c.get(&format!("{path}{id}")).await.status, StatusCode::OK, "{path}{id}");
        }
    }
}

/// Верный ответ в том виде, в каком его шлёт браузер.
fn right_answer(aq: &testing::AQ, pos: i64) -> String {
    let at = |id: &String| aq.order.iter().position(|x| x == id).unwrap();
    let v = match &aq.q.key {
        Key::Single { correct } => serde_json::json!({ "choice": at(correct) }),
        Key::Multiple { correct } => serde_json::json!({ "choices": correct.iter().map(at).collect::<Vec<_>>() }),
        Key::Ordering { order } => serde_json::json!({ "order": order.iter().map(at).collect::<Vec<_>>() }),
        Key::Matching { pairs } => serde_json::json!({ "pairs": pairs.iter().map(|(_, r)| at(r)).collect::<Vec<_>>() }),
        Key::Number { expr: e, .. } => serde_json::json!({ "value": expr::parse(e).unwrap().eval(&aq.vals).unwrap().to_string() }),
        Key::Formula { expr, .. } => serde_json::json!({ "value": expr }),
        Key::ShortText { accepted } => serde_json::json!({ "value": accepted[0] }),
        Key::Open { .. } => serde_json::json!({ "value": "секретный текст гостя" }),
    };
    let mut v = v;
    v["pos"] = pos.into();
    v.to_string()
}

#[tokio::test]
async fn guest_takes_a_test_and_others_do_not_see_it() {
    let s = site().await;
    let mut c = s.guest().await;
    // Кафедра физики: первый тест, все виды вопросов.
    let a: i64 = s
        .n("SELECT a.id FROM assignments a JOIN tests t ON t.id = a.test_id WHERE t.department_id = 2 ORDER BY a.id LIMIT 1")
        .await;
    let r = c.post("/guest/as", &[("role", "student"), ("dept", "2"), ("to", &format!("/take/{a}"))]).await;
    assert_eq!(r.location, Some(format!("/take/{a}")));
    assert_eq!(c.get(&format!("/take/{a}")).await.status, StatusCode::OK);
    let r = c.post(&format!("/take/{a}/start"), &[]).await;
    let at = r.location.unwrap();
    let id: i64 = at.strip_prefix("/attempt/").unwrap().parse().unwrap();
    assert_eq!(c.get(&at).await.status, StatusCode::OK);
    let mut kinds = Vec::new();
    for pos in 0..10 {
        let img = c.get(&format!("{at}/q/{pos}.jpg")).await;
        assert_eq!(img.status, StatusCode::OK, "картинка вопроса {pos}");
        let aq = s.demo.db.read(move |c| testing::attempt_question(c, id, pos)).await.unwrap();
        kinds.push(aq.q.key.kind().code());
        let r = c.post_json(&format!("{at}/answer"), &right_answer(&aq, pos)).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    }
    assert!(Kind::ALL.iter().all(|k| kinds.contains(&k.code())), "{kinds:?}");
    c.post_json(&format!("{at}/heartbeat"), "{\"events\":[]}").await;
    c.post_json(&format!("{at}/submit"), "{}").await;
    let r = c.get(&format!("{at}/result")).await;
    assert_eq!(r.status, StatusCode::OK);
    let (score, max): (f64, f64) = s
        .demo
        .db
        .read(move |c| Ok(c.query_row("SELECT auto_score, max_score FROM attempts WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?))
        .await
        .unwrap();
    assert_eq!(score, max - 4.0, "всё верно, кроме непроверенного развёрнутого ответа");

    // Сам гость видит свою попытку глазами преподавателя.
    become_(&mut c, "teacher", 2).await;
    assert!(c.get(&format!("/assignments/{a}")).await.body.contains("Гость-1"));
    assert!(c.get(&format!("/attempts/{id}")).await.body.contains("секретный текст гостя"));
    // В составе группы и среди студентов гостя нет.
    let g = s.n("SELECT min(id) FROM groups WHERE department_id = 2").await;
    for p in [format!("/groups/{g}"), "/users".into()] {
        assert!(!c.get(&p).await.body.contains("Гость-1"), "{p}");
    }

    // Другой гость чужую попытку не видит ни преподавателем, ни студентом.
    let mut other = s.guest().await;
    become_(&mut other, "teacher", 2).await;
    assert!(!other.get(&format!("/assignments/{a}")).await.body.contains("Гость-1"));
    assert_eq!(other.get(&format!("/attempts/{id}")).await.status, StatusCode::NOT_FOUND);
    become_(&mut other, "student", 2).await;
    assert_eq!(other.get(&format!("{at}/result")).await.status, StatusCode::NOT_FOUND);
    let st = s.n("SELECT student_id FROM guest_students WHERE guest_no = 1").await;
    assert_eq!(other.post("/guest/as", &[("user", &st.to_string())]).await.status, StatusCode::NOT_FOUND);

    // Язык у каждого гостя свой.
    become_(&mut c, "teacher", 2).await;
    become_(&mut other, "teacher", 2).await;
    c.post("/lang", &[("lang", "en"), ("back", "/")]).await;
    assert!(c.get("/groups").await.body.contains("<html lang=\"en\""));
    assert!(other.get("/groups").await.body.contains("<html lang=\"ru\""));

    // Выход стирает студента и попытки только этого гостя.
    let before = s.n("SELECT count(*) FROM attempts").await;
    c.post("/logout", &[]).await;
    assert_eq!(s.n("SELECT count(*) FROM attempts").await, before - 1);
    assert_eq!(s.n("SELECT count(*) FROM guest_students").await, 1);
}

#[tokio::test]
async fn guest_cannot_change_anything() {
    let s = site().await;
    let mut c = s.guest().await;
    // Снимок таблиц, которые гость мог бы испортить.
    const SUM: &str = "SELECT (SELECT count(*) FROM users) * 1000000 + (SELECT count(*) FROM audit_log) * 1000
        + (SELECT count(*) FROM questions) + (SELECT count(*) FROM tests) + (SELECT count(*) FROM groups) + (SELECT count(*) FROM media)
        + (SELECT count(*) FROM users WHERE status = 'blocked') + (SELECT count(*) FROM departments)";
    let before = s.n(SUM).await;
    let teacher = s.n("SELECT min(id) FROM users WHERE role = 'teacher'").await;
    for (role, path, form) in [
        ("admin", format!("/users/{teacher}/reset-password"), vec![("back", "/users")]),
        ("admin", format!("/users/{teacher}/block"), vec![("back", "/users")]),
        ("admin", "/admin/departments".into(), vec![("code", "X"), ("name_ru", "X"), ("head_fio", "Иванов Иван")]),
        ("head", "/departments/1/teachers".into(), vec![("fio", "Иванов Иван")]),
        ("teacher", "/groups".into(), vec![("name", "Новая")]),
        ("teacher", "/tests".into(), vec![("title", "Новый"), ("subject", "1")]),
        ("teacher", "/password".into(), vec![("old", "a"), ("new", "b"), ("repeat", "b")]),
        ("teacher", "/bank/1/archive".into(), vec![]),
    ] {
        become_(&mut c, role, 1).await;
        c.get("/profile").await;
        let csrf = c.csrf.clone().unwrap();
        let mut f = vec![("_csrf", csrf.as_str())];
        f.extend(form);
        let r = c.post_raw(&path, &f, &[(header::REFERER.as_str(), "http://localhost/profile")]).await;
        assert_eq!((r.status, r.location.as_deref()), (StatusCode::SEE_OTHER, Some("/profile")), "{path}");
        assert!(c.get("/profile").await.body.contains("изменения отключены"), "{path}");
    }
    let r = c.post_file("/bank/media", &[], "a.png", include_bytes!("../assets/demo/tree.png")).await;
    assert!(r.body.contains("error"), "{}", r.body);
    assert_eq!(s.n(SUM).await, before);
    // Смена роли тоже защищена токеном.
    assert_eq!(c.post_raw("/guest/as", &[("_csrf", "0"), ("role", "admin")], &[]).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn real_database_is_out_of_reach() {
    let s = site().await;
    s.w.seed().await;
    let sessions = "SELECT count(*) FROM sessions";
    let mut c = s.guest().await;
    become_(&mut c, "admin", 1).await;
    let body = c.get("/users").await.body;
    assert!(body.contains("demo.") && !body.contains("teacher1"));
    assert_eq!(s.w.count(sessions).await, 0);
    assert_eq!(s.w.count("SELECT count(*) FROM guest_sessions").await, 0);

    // Токен гостя без приставки в рабочей части не действует, и наоборот.
    let token = c.cookie.clone().unwrap();
    let mut x = s.w.client();
    x.cookie = Some(token[1..].to_owned());
    assert_eq!(x.get("/users").await.location.as_deref(), Some("/login"));
    let real = s.w.login("teacher1").await;
    x.cookie = real.cookie.as_ref().map(|t| format!("g{t}"));
    assert_eq!(x.get("/users").await.location.as_deref(), Some("/login"));

    // Из гостевого режима можно войти под настоящим логином; демо-логины не пускают.
    assert_eq!(c.login("demo.admin1", "demo").await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(c.login("teacher1", common::PW).await.status, StatusCode::SEE_OTHER);
    assert!(!c.cookie.as_deref().unwrap().starts_with('g'));
    let body = c.get("/profile").await.body;
    assert!(body.contains("teacher1") && !body.contains("guest-bar"));
}
