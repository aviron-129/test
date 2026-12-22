//! Права доступа: каждый видит и меняет только своё (01-tz.md, раздел 4).
//! Чужой объект отвечает 404, как несуществующий.

mod common;

use axum::http::StatusCode;
use common::{PW, World, extract_password};

const NF: StatusCode = StatusCode::NOT_FOUND;

#[tokio::test]
async fn student_sees_only_own_page() {
    let w = World::new();
    let ids = w.seed().await;
    let mut s = w.login("student1").await;
    assert_eq!(s.get("/").await.location.as_deref(), Some("/tests"));
    assert_eq!(s.get("/tests").await.status, StatusCode::OK);
    for p in [
        "/admin".to_owned(),
        "/users".to_owned(),
        "/groups".to_owned(),
        "/audit".to_owned(),
        format!("/groups/{}", ids.g1),
        format!("/departments/{}", ids.d1),
    ] {
        assert_eq!(s.get(&p).await.status, NF, "студент открыл {p}");
    }
    // Студент не сбрасывает пароли, даже одногруппнику.
    let r = s
        .post(
            &format!("/users/{}/reset-password", ids.s1b),
            &[("back", "/")],
        )
        .await;
    assert_eq!(r.status, NF);
}

#[tokio::test]
async fn teacher_cannot_touch_other_teachers_group() {
    let w = World::new();
    let ids = w.seed().await;
    let mut t = w.login("teacher1").await;
    assert_eq!(
        t.get(&format!("/groups/{}", ids.g1)).await.status,
        StatusCode::OK
    );
    // Группа коллеги с той же кафедры и группа с другой кафедры.
    for g in [ids.g1b, ids.g2, 999_999] {
        assert_eq!(
            t.get(&format!("/groups/{g}")).await.status,
            NF,
            "группа {g}"
        );
        let r = t
            .post(
                &format!("/groups/{g}/students/new"),
                &[("fio", "Чужой Студент")],
            )
            .await;
        assert_eq!(r.status, NF);
        let r = t
            .post(
                &format!("/groups/{g}/students/add"),
                &[("login", "student1")],
            )
            .await;
        assert_eq!(r.status, NF);
        let r = t
            .post(
                &format!("/groups/{g}/teachers/add"),
                &[("login", "teacher1")],
            )
            .await;
        assert_eq!(r.status, NF);
    }
    let r = t
        .post(
            &format!("/groups/{}/students/{}/remove", ids.g1b, ids.s1b),
            &[],
        )
        .await;
    assert_eq!(r.status, NF);
    assert_eq!(
        w.count("SELECT count(*) FROM users WHERE last_name = 'Чужой'")
            .await,
        0
    );
    assert_eq!(w.count("SELECT count(*) FROM group_students").await, 3);
}

#[tokio::test]
async fn teacher_resets_only_students_of_own_groups() {
    let w = World::new();
    let ids = w.seed().await;
    let mut t = w.login("teacher1").await;
    let ok = t
        .post(
            &format!("/users/{}/reset-password", ids.s1),
            &[("back", "/users")],
        )
        .await;
    assert_eq!(ok.status, StatusCode::SEE_OTHER);
    for (who, id) in [
        ("студент коллеги", ids.s1b),
        ("студент другой кафедры", ids.s2),
        ("коллега", ids.t1b),
        ("руководитель", ids.head1),
        ("админ", ids.admin),
        ("сам себе", ids.t1),
    ] {
        for action in ["reset-password", "block", "unblock"] {
            let r = t
                .post(&format!("/users/{id}/{action}"), &[("back", "/")])
                .await;
            assert_eq!(r.status, NF, "{action}: {who}");
        }
    }
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'password_reset'")
            .await,
        1
    );
    assert_eq!(
        w.count("SELECT count(*) FROM users WHERE status = 'blocked'")
            .await,
        0
    );
}

#[tokio::test]
async fn teacher_loses_rights_when_student_leaves_group() {
    let w = World::new();
    let ids = w.seed().await;
    let mut t = w.login("teacher1").await;
    let r = t
        .post(
            &format!("/groups/{}/students/{}/remove", ids.g1, ids.s1),
            &[],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    let r = t
        .post(
            &format!("/users/{}/reset-password", ids.s1),
            &[("back", "/")],
        )
        .await;
    assert_eq!(r.status, NF);
    assert!(!t.get("/users").await.body.contains("student1<"));
}

#[tokio::test]
async fn people_list_is_scoped() {
    let w = World::new();
    w.seed().await;
    let mut t = w.login("teacher1").await;
    let body = t.get("/users").await.body;
    assert!(body.contains(">student1<"));
    for other in ["student1b", "student2", "teacher1b", "head1", "admin"] {
        assert!(
            !body.contains(&format!(">{other}<")),
            "преподаватель видит {other}"
        );
    }
    // Подбор роли через адрес не расширяет область.
    let body = t.get("/users?role=admin").await.body;
    assert!(!body.contains(">admin<"));

    let mut h = w.login("head1").await;
    let body = h.get("/users").await.body;
    for mine in ["student1", "student1b", "teacher1", "teacher1b"] {
        assert!(
            body.contains(&format!(">{mine}<")),
            "руководитель не видит {mine}"
        );
    }
    for other in ["student2", "teacher2", "head2", "admin", "head1b"] {
        assert!(
            !body.contains(&format!(">{other}<")),
            "руководитель видит {other}"
        );
    }
    let mut a = w.login("admin").await;
    let body = a.get("/users?q=student").await.body;
    for x in ["student1", "student1b", "student2"] {
        assert!(body.contains(&format!(">{x}<")));
    }
}

#[tokio::test]
async fn head_is_limited_to_own_department() {
    let w = World::new();
    let ids = w.seed().await;
    let mut h = w.login("head1").await;
    assert_eq!(
        h.get(&format!("/departments/{}", ids.d1)).await.status,
        StatusCode::OK
    );
    assert_eq!(h.get(&format!("/departments/{}", ids.d2)).await.status, NF);
    assert_eq!(h.get("/admin").await.status, NF);
    // Своих преподавателей и студентов можно, чужих и руководителей нельзя.
    for id in [ids.t1, ids.s1b] {
        let r = h
            .post(&format!("/users/{id}/reset-password"), &[("back", "/")])
            .await;
        assert_eq!(r.status, StatusCode::SEE_OTHER);
    }
    for id in [ids.t2, ids.s2, ids.head1b, ids.head2, ids.admin] {
        let r = h
            .post(&format!("/users/{id}/reset-password"), &[("back", "/")])
            .await;
        assert_eq!(r.status, NF, "руководитель сбросил пароль {id}");
    }
    // Преподавателя на чужой кафедре не создать, руководителя не создать вообще.
    let r = h
        .post(
            &format!("/departments/{}/teachers", ids.d2),
            &[("fio", "Чужой Препод")],
        )
        .await;
    assert_eq!(r.status, NF);
    let r = h
        .post(
            &format!("/departments/{}/heads", ids.d1),
            &[("fio", "Второй Завкаф")],
        )
        .await;
    assert_eq!(r.status, NF);
    let r = h
        .post(
            &format!("/departments/{}", ids.d1),
            &[("name_ru", "Новое имя")],
        )
        .await;
    assert_eq!(r.status, NF);
    let r = h
        .post(
            "/admin/departments",
            &[("code", "X"), ("name_ru", "X"), ("head_fio", "А Б")],
        )
        .await;
    assert_eq!(r.status, NF);
    // Группы чужой кафедры закрыты, своей открыты.
    assert_eq!(h.get(&format!("/groups/{}", ids.g2)).await.status, NF);
    assert_eq!(
        h.get(&format!("/groups/{}", ids.g1b)).await.status,
        StatusCode::OK
    );
    assert_eq!(
        w.count("SELECT count(*) FROM users WHERE last_name IN ('Чужой', 'Второй')")
            .await,
        0
    );
}

#[tokio::test]
async fn audit_log_is_scoped() {
    let w = World::new();
    let ids = w.seed().await;
    let mut a = w.login("admin").await;
    a.post(
        &format!("/users/{}/reset-password", ids.s2),
        &[("back", "/")],
    )
    .await;
    a.post(
        &format!("/users/{}/reset-password", ids.s1),
        &[("back", "/")],
    )
    .await;
    let mut h = w.login("head1").await;
    let body = h.get("/audit").await.body;
    assert!(body.contains(">student1<"));
    assert!(
        !body.contains(">student2<"),
        "руководитель видит журнал чужой кафедры"
    );
    let mut t = w.login("teacher1").await;
    assert_eq!(t.get("/audit").await.status, NF);
}

#[tokio::test]
async fn extra_form_fields_are_rejected() {
    // Нельзя дописать в форму role или department_id и получить больше прав.
    let w = World::new();
    let ids = w.seed().await;
    let mut t = w.login("teacher1").await;
    let path = format!("/groups/{}/students/new", ids.g1);
    let r = t
        .post(&path, &[("fio", "Хитрый Студент"), ("role", "admin")])
        .await;
    assert!(r.status.is_client_error());
    let r = t
        .post(
            &path,
            &[
                ("fio", "Хитрый Студент"),
                ("department_id", &ids.d2.to_string()),
            ],
        )
        .await;
    assert!(r.status.is_client_error());
    assert_eq!(
        w.count("SELECT count(*) FROM users WHERE last_name = 'Хитрый'")
            .await,
        0
    );
}

#[tokio::test]
async fn reset_and_block_end_target_sessions() {
    let w = World::new();
    let ids = w.seed().await;
    let mut s = w.login("student1").await;
    assert_eq!(s.get("/tests").await.status, StatusCode::OK);
    let mut t = w.login("teacher1").await;
    t.post(
        &format!("/users/{}/reset-password", ids.s1),
        &[("back", "/")],
    )
    .await;
    assert_eq!(s.get("/tests").await.location.as_deref(), Some("/login"));
    assert_eq!(
        w.client().login("student1", PW).await.status,
        StatusCode::UNAUTHORIZED
    );

    let mut s1b = w.login("student1b").await;
    let mut h = w.login("head1").await;
    h.post(&format!("/users/{}/block", ids.s1b), &[("back", "/")])
        .await;
    assert_eq!(s1b.get("/tests").await.location.as_deref(), Some("/login"));
    assert_eq!(
        w.client().login("student1b", PW).await.status,
        StatusCode::FORBIDDEN
    );
    h.post(&format!("/users/{}/unblock", ids.s1b), &[("back", "/")])
        .await;
    assert_eq!(
        w.client().login("student1b", PW).await.status,
        StatusCode::SEE_OTHER
    );
}

#[tokio::test]
async fn adding_members_is_limited_to_group_department() {
    let w = World::new();
    let ids = w.seed().await;
    let mut t = w.login("teacher1").await;
    let g = format!("/groups/{}", ids.g1);
    // Студент другой кафедры и преподаватель другой кафедры не находятся.
    t.post(&format!("{g}/students/add"), &[("login", "student2")])
        .await;
    t.post(&format!("{g}/teachers/add"), &[("login", "teacher2")])
        .await;
    // Админ не может стать преподавателем группы.
    t.post(&format!("{g}/teachers/add"), &[("login", "admin")])
        .await;
    assert_eq!(w.count("SELECT count(*) FROM group_students").await, 3);
    assert_eq!(w.count("SELECT count(*) FROM group_teachers").await, 3);
    // Студент своей кафедры и коллега добавляются.
    t.post(&format!("{g}/students/add"), &[("login", "student1b")])
        .await;
    t.post(&format!("{g}/teachers/add"), &[("login", "teacher1b")])
        .await;
    assert_eq!(w.count("SELECT count(*) FROM group_students").await, 4);
    assert_eq!(w.count("SELECT count(*) FROM group_teachers").await, 4);
    // Коллега получил доступ к группе, но не право добавлять преподавателей: он не владелец.
    let mut t1b = w.login("teacher1b").await;
    assert_eq!(t1b.get(&g).await.status, StatusCode::OK);
    let r = t1b
        .post(&format!("{g}/teachers/add"), &[("login", "head1")])
        .await;
    assert_eq!(r.status, NF);
}

#[tokio::test]
async fn database_refuses_cross_department_membership() {
    // Даже если обработчик ошибётся, триггеры не дадут смешать кафедры и роли.
    let w = World::new();
    let ids = w.seed().await;
    let r =
        w.db.write(move |tx| {
            Ok(tx.execute(
                "INSERT INTO group_students VALUES (?1, ?2, 0)",
                [ids.g1, ids.s2],
            )?)
        })
        .await;
    assert!(r.is_err());
    let r =
        w.db.write(move |tx| {
            Ok(tx.execute(
                "INSERT INTO group_students VALUES (?1, ?2, 0)",
                [ids.g1, ids.t1b],
            )?)
        })
        .await;
    assert!(r.is_err());
    let r = w
        .db
        .write(move |tx| Ok(tx.execute("UPDATE users SET role = 'admin' WHERE id = ?1", [ids.t1])?))
        .await;
    assert!(r.is_err());
    w.sql(|tx| {
        tx.execute(
            "INSERT INTO audit_log (action, created_at) VALUES ('user_create', 0)",
            [],
        )
    })
    .await;
    let r =
        w.db.write(|tx| Ok(tx.execute("DELETE FROM audit_log", [])?))
            .await;
    assert!(r.is_err());
}

/// Вся цепочка: админ → кафедра и руководитель → преподаватель → группа и студент.
#[tokio::test]
async fn creation_chain_end_to_end() {
    let w = World::new();
    w.seed().await;
    let mut a = w.login("admin").await;
    let r = a
        .post(
            "/admin/departments",
            &[
                ("code", "ВМ"),
                ("name_ru", "Высшая математика"),
                ("name_uz", ""),
                ("name_en", ""),
                ("head_fio", "Хасанова Гулнора Маратовна"),
            ],
        )
        .await;
    assert_eq!(r.location.as_deref(), Some("/admin"));
    let page = a.get("/admin").await.body;
    assert!(page.contains("khasanova.g"));
    let head_pw = extract_password(&page).unwrap();

    let mut h = w.client();
    h.login("khasanova.g", &head_pw).await;
    h.get("/password").await;
    h.post(
        "/password",
        &[
            ("old", &head_pw),
            ("new", "gora-reka-les"),
            ("repeat", "gora-reka-les"),
        ],
    )
    .await;
    let dept: i64 = w
        .count("SELECT id FROM departments WHERE code = 'ВМ'")
        .await;
    let r = h
        .post(
            &format!("/departments/{dept}/teachers"),
            &[("fio", "Тошматов Бахром Рустамович")],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    let page = h.get(&format!("/departments/{dept}")).await.body;
    let t_pw = extract_password(&page).unwrap();

    let mut t = w.client();
    t.login("toshmatov.b", &t_pw).await;
    t.get("/password").await;
    t.post(
        "/password",
        &[
            ("old", &t_pw),
            ("new", "pero-bumaga-mel"),
            ("repeat", "pero-bumaga-mel"),
        ],
    )
    .await;
    let r = t.post("/groups", &[("name", "ЗФ-21")]).await;
    let group_path = r.location.clone().unwrap();
    assert!(group_path.starts_with("/groups/"));
    // Форма ручного добавления видна на странице группы рядом с импортом.
    let page = t.get(&group_path).await.body;
    assert!(page.contains("Добавить студента вручную"));
    assert!(page.contains("/students/new"));
    t.post(
        &format!("{group_path}/students/new"),
        &[("fio", "Каримов Азиз Бахтиёрович")],
    )
    .await;
    let page = t.get(&group_path).await.body;
    assert!(page.contains("karimov.a.zf21"));
    let s_pw = extract_password(&page).unwrap();
    // Тёзка получает логин с цифрой.
    t.post(
        &format!("{group_path}/students/new"),
        &[("fio", "Каримов Алишер")],
    )
    .await;
    assert!(t.get(&group_path).await.body.contains("karimov.a.zf212"));

    let mut s = w.client();
    assert_eq!(
        s.login("karimov.a.zf21", &s_pw).await.status,
        StatusCode::SEE_OTHER
    );
    assert_eq!(s.get("/tests").await.location.as_deref(), Some("/password"));

    // Кто кого создал, записано в журнал.
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'user_create'")
            .await,
        4
    );
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'department_create'")
            .await,
        1
    );
    // Временные пароли в базе не лежат.
    for p in [head_pw, t_pw, s_pw] {
        let n: i64 = w
            .sql(move |tx| {
                tx.query_row(
                    "SELECT count(*) FROM audit_log WHERE detail LIKE '%' || ?1 || '%'",
                    [p],
                    |r| r.get(0),
                )
            })
            .await;
        assert_eq!(n, 0);
    }
}
