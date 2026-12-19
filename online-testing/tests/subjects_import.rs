//! Предметы, темы и импорт студентов: права, сценарии, страницы на трёх языках.

mod common;

use axum::http::StatusCode;
use common::World;

async fn subject_id(w: &World, name: &'static str) -> i64 {
    w.sql(move |tx| tx.query_row("SELECT id FROM subjects WHERE name_ru = ?1", [name], |r| r.get(0)))
        .await
}

#[tokio::test]
async fn subjects_rights_and_topics() {
    let w = World::new();
    let ids = w.seed().await;
    let d1 = format!("/departments/{}/subjects", ids.d1);

    let mut head1 = w.login("head1").await;
    let r = head1.post(&d1, &[("name_ru", "Высшая математика"), ("name_uz", "Oliy matematika")]).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    let sid = subject_id(&w, "Высшая математика").await;
    assert_eq!(r.location.as_deref(), Some(format!("/subjects/{sid}").as_str()));
    // Повтор названия в другом регистре не проходит.
    head1.post(&d1, &[("name_ru", "высшая МАТЕМАТИКА")]).await;
    assert_eq!(w.count("SELECT count(*) FROM subjects").await, 1);
    // Пустое название не проходит.
    head1.post(&d1, &[("name_ru", "  ")]).await;
    assert_eq!(w.count("SELECT count(*) FROM subjects").await, 1);

    // Преподаватель кафедры видит предмет и ведёт темы, но не создаёт и не меняет предметы.
    let mut t1 = w.login("teacher1").await;
    assert_eq!(t1.get(&d1).await.status, StatusCode::OK);
    assert_eq!(t1.post(&d1, &[("name_ru", "Физика")]).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t1.post(&format!("/subjects/{sid}"), &[("name_ru", "Другое")]).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t1.post(&format!("/subjects/{sid}/archive"), &[]).await.status, StatusCode::NOT_FOUND);
    for name in ["Пределы", "Производные", "Интегралы"] {
        let r = t1.post(&format!("/subjects/{sid}/topics"), &[("name", name)]).await;
        assert_eq!(r.status, StatusCode::SEE_OTHER);
    }
    t1.post(&format!("/subjects/{sid}/topics"), &[("name", "пределы")]).await;
    assert_eq!(w.count("SELECT count(*) FROM topics").await, 3);

    // Чужая кафедра и студент: предмета «нет».
    for login in ["head2", "teacher2", "student1"] {
        let mut c = w.login(login).await;
        assert_eq!(c.get(&format!("/subjects/{sid}")).await.status, StatusCode::NOT_FOUND, "{login}");
        assert_eq!(c.get(&d1).await.status, StatusCode::NOT_FOUND, "{login}");
        assert_eq!(
            c.post(&format!("/subjects/{sid}/topics"), &[("name", "Чужая")]).await.status,
            StatusCode::NOT_FOUND,
            "{login}"
        );
    }
    let tid: i64 = w
        .sql(|tx| tx.query_row("SELECT id FROM topics WHERE name = 'Интегралы'", [], |r| r.get(0)))
        .await;
    let mut t2 = w.login("teacher2").await;
    assert_eq!(t2.post(&format!("/topics/{tid}/delete"), &[]).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t2.post(&format!("/topics/{tid}"), &[("name", "x")]).await.status, StatusCode::NOT_FOUND);

    // Порядок тем: «Интегралы» на одно место выше.
    t1.post(&format!("/topics/{tid}/move"), &[("dir", "up")]).await;
    let order: Vec<String> = w
        .sql(move |tx| {
            let mut st = tx.prepare("SELECT name FROM topics WHERE subject_id = ?1 ORDER BY position")?;
            st.query_map([sid], |r| r.get(0))?.collect()
        })
        .await;
    assert_eq!(order, ["Пределы", "Интегралы", "Производные"]);
    t1.post(&format!("/topics/{tid}"), &[("name", "Интегрирование")]).await;
    t1.post(&format!("/topics/{tid}/delete"), &[]).await;
    assert_eq!(w.count("SELECT count(*) FROM topics").await, 2);

    // Архив: руководитель убирает и возвращает, админ может на любой кафедре.
    head1.post(&format!("/subjects/{sid}/archive"), &[]).await;
    assert_eq!(w.count("SELECT count(*) FROM subjects WHERE status = 'archived'").await, 1);
    let mut admin = w.login("admin").await;
    admin.post(&format!("/subjects/{sid}/restore"), &[]).await;
    assert_eq!(w.count("SELECT count(*) FROM subjects WHERE status = 'active'").await, 1);
    let r = admin
        .post(&format!("/departments/{}/subjects", ids.d2), &[("name_ru", "Физика")])
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    // Несуществующая кафедра.
    assert_eq!(admin.post("/departments/999/subjects", &[("name_ru", "X")]).await.status, StatusCode::NOT_FOUND);
}

fn token_of(location: &str) -> String {
    location.trim_start_matches("/import/").split('?').next().unwrap().to_owned()
}

fn file_link(body: &str) -> String {
    let i = body.find("/import/file/").unwrap();
    body[i..i + "/import/file/".len() + 32].to_owned()
}

#[tokio::test]
async fn import_flow() {
    let w = World::new();
    let ids = w.seed().await;
    let csv = "ФИО;Группа\nКаримов Азиз Бахтиёр угли;G1\nНовикова Анна;НГ-1\nкаримов азиз бахтиёр угли;G1\nПлохой;G1\n";

    let mut t1 = w.login("teacher1").await;
    assert_eq!(t1.get("/import").await.status, StatusCode::OK);
    let r = t1.post_file("/import", &[], "list.csv", csv.as_bytes()).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.body);
    let tok = token_of(r.location.as_deref().unwrap());

    let page = t1.get(&format!("/import/{tok}")).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("Повтор: этот студент уже есть выше"));
    assert!(page.body.contains("Нет фамилии или имени"));
    assert!(page.body.contains("НГ-1"));

    // Чужая загрузка недоступна даже коллеге с той же кафедры.
    let mut t1b = w.login("teacher1b").await;
    assert_eq!(t1b.get(&format!("/import/{tok}")).await.status, StatusCode::NOT_FOUND);
    assert_eq!(
        t1b.post(&format!("/import/{tok}/commit"), &[("start", "2"), ("c0", "fio"), ("c1", "group")]).await.status,
        StatusCode::NOT_FOUND
    );

    let params = [("start", "2"), ("c0", "fio"), ("c1", "group"), ("existing", "add")];
    let done = t1.post(&format!("/import/{tok}/commit"), &params).await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.body);
    assert!(done.body.contains("karimov.a.g1"));
    assert_eq!(w.count("SELECT count(*) FROM users WHERE role = 'student' AND last_name IN ('Каримов', 'Новикова')").await, 2);
    assert_eq!(w.count("SELECT count(*) FROM users WHERE middle_name = 'Бахтиёр угли' AND must_change_password = 1").await, 1);
    let ng: i64 = w
        .sql(move |tx| tx.query_row("SELECT owner_id FROM groups WHERE name = 'НГ-1'", [], |r| r.get(0)))
        .await;
    assert_eq!(ng, ids.t1);
    assert_eq!(w.count("SELECT count(*) FROM audit_log WHERE action = 'user_import'").await, 1);
    assert_eq!(
        w.count("SELECT count(*) FROM group_students gs JOIN users u ON u.id = gs.student_id WHERE u.last_name = 'Каримов'").await,
        1
    );

    // Файл с паролями: только автору и только пока не истёк.
    let link = file_link(&done.body);
    let f = t1.get(&link).await;
    assert_eq!(f.status, StatusCode::OK);
    assert_eq!(t1b.get(&link).await.status, StatusCode::NOT_FOUND);
    // Загрузка после создания удалена.
    assert_eq!(t1.get(&format!("/import/{tok}")).await.status, StatusCode::NOT_FOUND);

    // Тот же файл ещё раз: студенты уже в группах, новых не появляется.
    let r = t1.post_file("/import", &[], "list.csv", csv.as_bytes()).await;
    let tok = token_of(r.location.as_deref().unwrap());
    let page = t1.get(&format!("/import/{tok}")).await;
    assert!(page.body.contains("Уже в\u{a0}группе"));
    t1.post(&format!("/import/{tok}/commit"), &params).await;
    assert_eq!(w.count("SELECT count(*) FROM users WHERE role = 'student'").await, 5);

    // Группа по умолчанию чужая: строки без группы не создаются.
    let g1b = ids.g1b.to_string();
    let r = t1.post_file("/import", &[("group", &g1b)], "x.csv", "Иванов Пётр\nСидоров Иван\n".as_bytes()).await;
    let tok = token_of(r.location.as_deref().unwrap());
    let done = t1
        .post(&format!("/import/{tok}/commit"), &[("start", "1"), ("c0", "fio"), ("group", &g1b)])
        .await;
    assert_eq!(done.status, StatusCode::OK);
    assert_eq!(w.count("SELECT count(*) FROM users WHERE last_name IN ('Иванов', 'Сидоров')").await, 0);

    // Своя группа по умолчанию работает.
    let g1 = ids.g1.to_string();
    let r = t1.post_file("/import", &[("group", &g1)], "x.csv", "Иванов Пётр\nСидоров Иван\n".as_bytes()).await;
    let tok = token_of(r.location.as_deref().unwrap());
    t1.post(&format!("/import/{tok}/commit"), &[("start", "1"), ("c0", "fio"), ("group", &g1)]).await;
    assert_eq!(w.count("SELECT count(*) FROM users WHERE last_name IN ('Иванов', 'Сидоров')").await, 2);
}

#[tokio::test]
async fn import_guards() {
    let w = World::new();
    w.seed().await;
    let mut s = w.login("student1").await;
    assert_eq!(s.get("/import").await.status, StatusCode::NOT_FOUND);
    assert_eq!(s.post_file("/import", &[], "a.csv", b"a;b").await.status, StatusCode::NOT_FOUND);
    let mut admin = w.login("admin").await;
    assert_eq!(admin.get("/import").await.status, StatusCode::NOT_FOUND);

    let mut t1 = w.login("teacher1").await;
    t1.get("/profile").await;
    // Без CSRF файл не принимается.
    t1.csrf = Some("0".repeat(64));
    assert_eq!(t1.post_file("/import", &[], "a.csv", b"a;b").await.status, StatusCode::FORBIDDEN);
    t1.csrf = None;
    // Пустой и нечитаемый файлы возвращают на загрузку с сообщением.
    let r = t1.post_file("/import", &[], "a.csv", b"").await;
    assert_eq!(r.location.as_deref(), Some("/import"));
    let r = t1.post_file("/import", &[], "a.xlsx", b"PK\x03\x04garbage").await;
    assert_eq!(r.location.as_deref(), Some("/import"));
    assert!(t1.get("/import").await.body.contains("читается. Сохраните"));
    assert_eq!(t1.get("/import/0123456789abcdef0123456789abcdef").await.status, StatusCode::NOT_FOUND);
    let tpl = t1.get("/import/template.xlsx").await;
    assert_eq!(tpl.status, StatusCode::OK);
}

#[tokio::test]
async fn new_pages_render_in_every_language() {
    let w = World::new();
    let ids = w.seed().await;
    let mut head1 = w.login("head1").await;
    head1
        .post(&format!("/departments/{}/subjects", ids.d1), &[("name_ru", "Химия")])
        .await;
    let sid = subject_id(&w, "Химия").await;
    head1.post(&format!("/subjects/{sid}/topics"), &[("name", "Атомы")]).await;
    let mut t1 = w.login("teacher1").await;
    let r = t1
        .post_file("/import", &[], "a.csv", "Фамилия;Имя;Группа\nКаримов;Азиз;G1\n".as_bytes())
        .await;
    let tok = token_of(r.location.as_deref().unwrap());
    for lang in ["ru", "uz", "en"] {
        for (c, pages) in [
            (
                &mut head1,
                vec![format!("/departments/{}/subjects", ids.d1), format!("/subjects/{sid}"), "/import".into(), format!("/departments/{}", ids.d1)],
            ),
            (
                &mut t1,
                vec![format!("/departments/{}/subjects", ids.d1), format!("/subjects/{sid}"), "/import".into(), format!("/import/{tok}")],
            ),
        ] {
            c.post("/lang", &[("lang", lang), ("back", "/")]).await;
            for p in pages {
                let r = c.get(&p).await;
                assert_eq!(r.status, StatusCode::OK, "{lang} {p}");
                assert!(r.body.contains(&format!("<html lang=\"{lang}\"")), "{lang} {p}");
                assert!(!r.body.contains("imp-") || !r.body.contains(">imp-"), "ключ без перевода: {lang} {p}");
            }
        }
    }
    // Раздел «Предметы» подсвечен один, «Кафедра» на странице предметов не текущая.
    let r = head1.get(&format!("/departments/{}/subjects", ids.d1)).await;
    assert_eq!(r.body.matches("aria-current=\"page\"").count(), 1);
}
