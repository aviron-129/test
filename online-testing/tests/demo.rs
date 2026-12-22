//! Вымышленные студенты: кто может добавить, что появляется, что остаётся после удаления.

mod common;

use axum::http::StatusCode;
use common::{Ids, World};
use zaochka_test::{AppState, Config, web};

/// Кафедра D1: у teacher1 и teacher1b уже есть группы, у двух новых преподавателей нет.
async fn world() -> (World, Ids) {
    let mut w = World::new();
    let media_dir = w.state.cfg.media_dir.clone();
    w.state = AppState::new(w.db.clone(), Config { demo_login: true, media_dir, ..Config::default() });
    w.app = web::router(w.state.clone());
    let ids = w.seed().await;
    let (d1, head) = (ids.d1, ids.head1);
    w.sql(move |tx| {
        for l in ["free1", "free2"] {
            tx.execute(
                "INSERT INTO users (login, password_hash, role, department_id, last_name, first_name, must_change_password, created_by, created_at, password_changed_at)
                 SELECT ?1, password_hash, 'teacher', ?2, 'Каримов', ?1, 0, ?3, 0, 0 FROM users WHERE id = ?3",
                rusqlite::params![l, d1, head],
            )?;
        }
        Ok(())
    })
    .await;
    (w, ids)
}

/// Всё содержимое базы, кроме сессий, журнала и времени входа.
async fn snapshot(w: &World) -> String {
    w.sql(|tx| {
        let tables: Vec<String> = tx
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT IN ('sessions','audit_log') AND name NOT LIKE 'sqlite_%' ORDER BY name")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let mut out = String::new();
        for t in tables {
            let cols: Vec<String> = tx
                .prepare(&format!("SELECT name FROM pragma_table_info('{t}') WHERE name <> 'last_login_at'"))?
                .query_map([], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            let expr = cols.iter().map(|c| format!("quote({c})")).collect::<Vec<_>>().join("||'|'||");
            let mut rows: Vec<String> = tx.prepare(&format!("SELECT {expr} FROM {t}"))?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
            rows.sort();
            out += &format!("{t}\n{}\n", rows.join("\n"));
        }
        Ok(out)
    })
    .await
}

const STUDENTS: &str = "SELECT count(*) FROM demo_records WHERE kind = 'user'";

#[tokio::test]
async fn only_admin_and_only_with_demo_login() {
    let (w, ids) = world().await;
    let url = format!("/departments/{}/demo", ids.d1);
    for login in ["head1", "teacher1", "student1"] {
        let mut c = w.login(login).await;
        assert_eq!(c.post(&url, &[]).await.status, StatusCode::NOT_FOUND, "{login}");
        assert_eq!(c.post(&format!("{url}/clear"), &[]).await.status, StatusCode::NOT_FOUND, "{login}");
    }
    let mut h = w.login("head1").await;
    assert!(!h.get(&format!("/departments/{}", ids.d1)).await.body.contains("/demo\""));
    let mut a = w.login("admin").await;
    assert_eq!(a.post_raw(&url, &[("_csrf", "00")], &[]).await.status, StatusCode::FORBIDDEN);
    assert_eq!(a.post("/departments/999/demo", &[]).await.status, StatusCode::NOT_FOUND);

    let off = World::new();
    let ids = off.seed().await;
    let mut a = off.login("admin").await;
    assert_eq!(a.post(&format!("/departments/{}/demo", ids.d1), &[]).await.status, StatusCode::NOT_FOUND);
    assert_eq!(w.count(STUDENTS).await + off.count(STUDENTS).await, 0);
}

#[tokio::test]
async fn fills_free_teachers_and_clears_without_a_trace() {
    let (w, ids) = world().await;
    let before = snapshot(&w).await;
    let page = format!("/departments/{}", ids.d1);
    let mut a = w.login("admin").await;
    assert!(a.get(&page).await.body.contains("/demo\""));
    let r = a.post(&format!("{page}/demo"), &[]).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);

    let n = w.count(STUDENTS).await;
    assert!((40..=112).contains(&n), "{n}");
    assert_eq!(r.body.matches("<tr><td>").count() as i64, n);
    assert_eq!(w.count("SELECT count(*) FROM users WHERE login LIKE 'demo.%' AND role = 'student'").await, n);
    // Группы только у тех, у кого их не было.
    assert_eq!(w.count("SELECT count(DISTINCT u.login) FROM demo_records d JOIN groups g ON g.id = d.id JOIN users u ON u.id = g.owner_id WHERE d.kind = 'group' AND u.login LIKE 'free%'").await, 2);
    assert_eq!(w.count("SELECT count(*) FROM demo_records d JOIN groups g ON g.id = d.id JOIN users u ON u.id = g.owner_id WHERE d.kind = 'group' AND u.login NOT LIKE 'free%'").await, 0);
    assert_eq!(w.count("SELECT count(*) FROM tests WHERE status = 'published'").await, 4);
    assert!(w.count("SELECT count(*) FROM attempts WHERE status = 'submitted'").await > n / 2);
    assert_eq!(w.count("SELECT count(*) FROM attempts WHERE status = 'in_progress' OR finished_at > strftime('%s','now') * 1000").await, 0);
    assert!(w.count("SELECT count(*) FROM attempts WHERE pending_manual > 0").await > 0);

    // Файл паролей открывается только администратору, пароль из таблицы подходит.
    let file = r.body.split("/import/file/").nth(1).unwrap()[..32].to_owned();
    assert_eq!(a.get(&format!("/import/file/{file}")).await.status, StatusCode::OK);
    assert_eq!(w.login("teacher1").await.get(&format!("/import/file/{file}")).await.status, StatusCode::NOT_FOUND);
    let row = r.body.split("<tr><td>").nth(1).unwrap();
    let cells: Vec<&str> = row.split("</td>").map(|c| c.rsplit('>').next().unwrap()).collect();
    assert_eq!(w.client().login(cells[2], cells[3]).await.status, StatusCode::SEE_OTHER);

    // Страницы преподавателя и студента открываются.
    let (g, asg, att, sid, free) = w
        .sql(|tx| {
            tx.query_row(
                "SELECT a.group_id, a.id, x.id, x.student_id, t.author_id FROM attempts x JOIN assignments a ON a.id = x.assignment_id JOIN tests t ON t.id = a.test_id LIMIT 1",
                [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?)),
            )
        })
        .await;
    let mut t = w.client();
    assert!(t.get("/login").await.body.contains(&format!("value=\"{sid}\"")));
    t.post_raw("/login/as", &[("user", &free.to_string())], &[]).await;
    for p in [format!("/groups/{g}"), format!("/assignments/{asg}"), format!("/attempts/{att}"), "/bank".into(), "/tests?status=published".into()] {
        assert_eq!(t.get(&p).await.status, StatusCode::OK, "{p}");
    }
    let mut s = w.client();
    s.post_raw("/login/as", &[("user", &sid.to_string())], &[]).await;
    assert_eq!(s.get("/tests").await.status, StatusCode::OK);
    // Открытый тест можно пройти: картинка вопроса ложится на диск.
    let open: i64 = w
        .sql(move |tx| tx.query_row("SELECT a.id FROM assignments a JOIN group_students g ON g.group_id = a.group_id WHERE g.student_id = ?1 AND a.closes_at > a.created_at", [sid], |r| r.get(0)))
        .await;
    let r = s.post(&format!("/take/{open}/start"), &[]).await;
    let attempt = r.location.unwrap();
    assert_eq!(s.get(&format!("{attempt}/q/0.jpg")).await.status, StatusCode::OK);
    let img = w.state.cfg.media_dir.clone().unwrap().join("attempts").join(attempt.trim_start_matches("/attempt/"));
    assert!(img.exists());

    // Второй раз добавлять некому.
    let r = a.post(&format!("{page}/demo"), &[]).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(w.count(STUDENTS).await, n);

    let r = a.post(&format!("{page}/demo/clear"), &[]).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.body);
    assert!(!img.exists());
    assert_eq!(snapshot(&w).await, before);
    assert_eq!(w.count("SELECT count(*) FROM pragma_foreign_key_check").await, 0);
    assert_eq!(s.get("/tests").await.location.as_deref(), Some("/login"));
    assert_eq!(w.count("SELECT count(*) FROM audit_log WHERE action IN ('demo_fill','demo_clear')").await, 2);
    assert!(a.get("/audit").await.body.contains("Удаление вымышленных студентов"));
}

#[tokio::test]
async fn clearing_keeps_what_real_people_use() {
    let (w, ids) = world().await;
    let page = format!("/departments/{}", ids.d1);
    let mut a = w.login("admin").await;
    a.post(&format!("{page}/demo"), &[]).await;
    // Настоящий студент добавлен в вымышленную группу, вопрос взят в свой тест,
    // тема взята для случайных вопросов, вымышленный студент прошёл настоящий тест.
    let real = ids.s1;
    let g1 = ids.g1;
    let (group, test, topic) = w
        .sql(move |tx| {
            let group: i64 = tx.query_row("SELECT min(id) FROM demo_records WHERE kind = 'group'", [], |r| r.get(0))?;
            tx.execute("INSERT INTO group_students VALUES (?1, ?2, 0)", [group, real])?;
            let demo: i64 = tx.query_row("SELECT min(id) FROM demo_records WHERE kind = 'user'", [], |r| r.get(0))?;
            tx.execute("INSERT INTO group_students VALUES (?1, ?2, 0)", [g1, demo])?;
            tx.execute("INSERT INTO tests (author_id, department_id, subject_id, title, created_at, updated_at) SELECT author_id, department_id, subject_id, 'Свой', 0, 0 FROM tests ORDER BY id LIMIT 1", [])?;
            let test = tx.last_insert_rowid();
            let topic: i64 = tx.query_row("SELECT max(q.topic_id) FROM questions q JOIN tests t ON t.subject_id = q.subject_id WHERE t.id = ?1", [test], |r| r.get(0))?;
            tx.execute("INSERT INTO test_items (test_id, position, question_version_id, points) SELECT ?1, 0, min(id), 1 FROM question_versions", [test])?;
            tx.execute("INSERT INTO test_items (test_id, position, pool_topic_id, pool_count, points) VALUES (?1, 1, ?2, 2, 1)", [test, topic])?;
            Ok((group, test, topic))
        })
        .await;
    let r = a.post(&format!("{page}/demo/clear"), &[]).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.body);
    assert_eq!(w.count("SELECT count(*) FROM users WHERE login LIKE 'demo.%'").await, 0);
    assert_eq!(w.count("SELECT count(*) FROM demo_records").await, 0);
    let kept = w
        .sql(move |tx| {
            tx.query_row(
                "SELECT (SELECT count(*) FROM group_students WHERE group_id = ?1), (SELECT count(*) FROM test_items WHERE test_id = ?2),
                        (SELECT count(*) FROM questions WHERE topic_id = ?3), (SELECT count(*) FROM group_students WHERE group_id = ?4)",
                [group, test, topic, g1],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)),
            )
        })
        .await;
    assert_eq!(kept, (1, 2, 5, 1));
    assert_eq!(w.count("SELECT count(*) FROM questions").await, 6);
    assert_eq!(w.count("SELECT count(*) FROM pragma_foreign_key_check").await, 0);
}

#[tokio::test]
async fn audit_log_stays_append_only() {
    let (w, ids) = world().await;
    let mut a = w.login("admin").await;
    a.post(&format!("/departments/{}/demo", ids.d1), &[]).await;
    let r = w.db.write(|tx| Ok(tx.execute("DELETE FROM audit_log WHERE action = 'demo_fill'", [])?)).await;
    assert!(r.is_err());
}
