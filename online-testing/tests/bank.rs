//! Банк вопросов: права, версии, проверка полей, картинки, страницы на трёх языках.

mod common;

use axum::http::StatusCode;
use common::World;

async fn setup(w: &World, d1: i64) -> (i64, i64) {
    let mut head1 = w.login("head1").await;
    head1.post(&format!("/departments/{d1}/subjects"), &[("name_ru", "Физика")]).await;
    let sid: i64 = w.sql(|tx| tx.query_row("SELECT id FROM subjects WHERE name_ru = 'Физика'", [], |r| r.get(0))).await;
    head1.post(&format!("/subjects/{sid}/topics"), &[("name", "Механика")]).await;
    let tid: i64 = w.sql(|tx| tx.query_row("SELECT id FROM topics", [], |r| r.get(0))).await;
    (sid, tid)
}

fn qid_of(loc: &str) -> i64 {
    loc.trim_start_matches("/bank/").parse().unwrap()
}

#[tokio::test]
async fn bank_rights_and_versions() {
    let w = World::new();
    let ids = w.seed().await;
    let (sid, tid) = setup(&w, ids.d1).await;
    let (s, t) = (sid.to_string(), tid.to_string());

    let mut t1 = w.login("teacher1").await;
    let r = t1
        .post(
            "/bank/new",
            &[
                ("subject", &s), ("topic", &t), ("kind", "number"), ("points", "2"),
                ("stem", "Тело массой {m} кг. Найдите вес, $g = 9{,}8$."),
                ("pname", "m"), ("pmin", "2"), ("pmax", "9"), ("pstep", "1"),
                ("answer", "m*9,8"), ("tol_rel", "1"),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.body);
    let q = qid_of(r.location.as_deref().unwrap());
    let page = t1.get(&format!("/bank/{q}")).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("q-var"), "параметр подставлен");
    // Название по умолчанию взято из условия.
    assert!(page.body.contains("Тело массой"));

    // Личный вопрос видит только автор.
    for login in ["teacher1b", "head1", "head2", "teacher2", "student1", "admin"] {
        let mut c = w.login(login).await;
        assert_eq!(c.get(&format!("/bank/{q}")).await.status, StatusCode::NOT_FOUND, "{login}");
        assert_eq!(c.post(&format!("/bank/{q}/edit"), &[("kind", "open"), ("points", "1"), ("stem", "x"), ("subject", &s)]).await.status, StatusCode::NOT_FOUND, "{login}");
    }
    // Админ и студент банк не открывают.
    for login in ["admin", "student1"] {
        assert_eq!(w.login(login).await.get("/bank").await.status, StatusCode::NOT_FOUND, "{login}");
    }

    // В банк кафедры: видят коллеги своей кафедры, чужая кафедра нет.
    assert_eq!(t1.post(&format!("/bank/{q}/publish"), &[]).await.status, StatusCode::SEE_OTHER);
    let mut t1b = w.login("teacher1b").await;
    assert_eq!(t1b.get(&format!("/bank/{q}")).await.status, StatusCode::OK);
    assert!(t1b.get("/bank?tab=dept").await.body.contains(&format!("/bank/{q}\"")));
    assert!(!t1b.get("/bank").await.body.contains(&format!("/bank/{q}\"")));
    assert_eq!(w.login("teacher2").await.get(&format!("/bank/{q}")).await.status, StatusCode::NOT_FOUND);
    // Коллега не меняет, но копирует себе.
    assert_eq!(t1b.get(&format!("/bank/{q}/edit")).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t1b.post(&format!("/bank/{q}/archive"), &[]).await.status, StatusCode::NOT_FOUND);
    let r = t1b.post(&format!("/bank/{q}/copy"), &[]).await;
    let copy = qid_of(r.location.as_deref().unwrap());
    assert_ne!(copy, q);
    let (owner, from): (i64, i64) = w
        .sql(move |tx| tx.query_row("SELECT owner_id, copied_from FROM questions WHERE id = ?1", [copy], |r| Ok((r.get(0)?, r.get(1)?))))
        .await;
    assert_eq!((owner, from), (ids.t1b, q));
    // Руководитель кафедры правит кафедральный вопрос.
    let mut head1 = w.login("head1").await;
    assert_eq!(head1.get(&format!("/bank/{q}/edit")).await.status, StatusCode::OK);

    // Пока вопрос не был в попытках, правка меняет ту же версию.
    let edit = |stem: &'static str| {
        vec![
            ("subject", s.clone()), ("kind", "number".to_owned()), ("points", "2".to_owned()), ("stem", stem.to_owned()),
            ("pname", "m".to_owned()), ("pmin", "2".to_owned()), ("pmax", "9".to_owned()), ("answer", "m*10".to_owned()),
        ]
    };
    let f = edit("Тело {m} кг");
    let f: Vec<(&str, &str)> = f.iter().map(|(a, b)| (*a, b.as_str())).collect();
    assert_eq!(t1.post(&format!("/bank/{q}/edit"), &f).await.status, StatusCode::SEE_OTHER);
    assert_eq!(w.count("SELECT count(*) FROM question_versions WHERE question_id = 1").await, 1);

    // Версия попала в попытку (таблица появится на этапе 4): правка создаёт новую.
    w.sql(|tx| {
        tx.execute_batch("CREATE TABLE attempt_questions (id INTEGER PRIMARY KEY, question_version_id INTEGER NOT NULL);
                          INSERT INTO attempt_questions (question_version_id) SELECT id FROM question_versions WHERE question_id = 1;")
    })
    .await;
    assert!(t1.get(&format!("/bank/{q}/edit")).await.body.contains("новая версия"));
    let f = edit("Тело массой {m} кг");
    let f: Vec<(&str, &str)> = f.iter().map(|(a, b)| (*a, b.as_str())).collect();
    t1.post(&format!("/bank/{q}/edit"), &f).await;
    assert_eq!(w.count("SELECT count(*) FROM question_versions WHERE question_id = 1").await, 2);
    assert!(t1.get(&format!("/bank/{q}")).await.body.contains("Тело массой"));

    // Архив и возврат.
    t1.post(&format!("/bank/{q}/archive"), &[]).await;
    assert!(!t1b.get("/bank?tab=dept").await.body.contains(&format!("/bank/{q}\"")));
    assert!(t1.get("/bank?archived=1").await.body.contains(&format!("/bank/{q}\"")));
    t1.post(&format!("/bank/{q}/restore"), &[]).await;
    assert!(t1b.get("/bank?tab=dept").await.body.contains(&format!("/bank/{q}\"")));
}

#[tokio::test]
async fn bank_validation_and_media() {
    let w = World::new();
    let ids = w.seed().await;
    let (sid, _) = setup(&w, ids.d1).await;
    let s = sid.to_string();
    let mut t1 = w.login("teacher1").await;

    // Ошибка: форма возвращается с текстом ошибки и введёнными данными, вопрос не создан.
    let r = t1
        .post("/bank/new", &[("subject", &s), ("kind", "single"), ("points", "1"), ("stem", "Сколько будет 2+2?"), ("opt", "3"), ("opt", "4")])
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.body.contains("ровно один"), "{}", r.body);
    assert!(r.body.contains("Сколько будет 2+2?"));
    let r = t1.post("/bank/new", &[("subject", &s), ("kind", "number"), ("points", "1"), ("stem", "x $a"), ("answer", "1")]).await;
    assert!(r.body.contains("закрыта знаком"));
    let r = t1.post("/bank/new", &[("subject", &s), ("kind", "number"), ("points", "1"), ("stem", "Найдите"), ("answer", "k*2")]).await;
    assert!(r.body.contains("неизвестная переменная"));
    assert_eq!(w.count("SELECT count(*) FROM questions").await, 0);

    // Предмет чужой кафедры не принимается.
    let mut head2 = w.login("head2").await;
    head2.post(&format!("/departments/{}/subjects", ids.d2), &[("name_ru", "Химия")]).await;
    let foreign: i64 = w.sql(|tx| tx.query_row("SELECT id FROM subjects WHERE name_ru = 'Химия'", [], |r| r.get(0))).await;
    let r = t1
        .post("/bank/new", &[("subject", &foreign.to_string()), ("kind", "open"), ("points", "1"), ("stem", "Докажите")])
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(w.count("SELECT count(*) FROM questions").await, 0);

    // Без CSRF ничего не создаётся.
    let r = t1.post_raw("/bank/new", &[("subject", &s), ("kind", "open"), ("points", "1"), ("stem", "x")], &[]).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);

    // Картинка: PNG принимается, SVG нет; повтор того же файла — та же запись.
    let png: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x02\0\0\0\x03\x08\x02\0\0\0\0\0\0\0";
    let r = t1.post_file("/bank/media", &[], "a.png", png).await;
    assert!(r.body.contains("\"id\":1"), "{}", r.body);
    let r = t1.post_file("/bank/media", &[], "b.png", png).await;
    assert!(r.body.contains("\"id\":1"));
    assert_eq!(w.count("SELECT count(*) FROM media").await, 1);
    let r = t1.post_file("/bank/media", &[], "x.svg", b"<svg onload=alert(1)>").await;
    assert!(r.body.contains("error"));
    assert_eq!(w.count("SELECT count(*) FROM media").await, 1);
    assert_eq!(t1.get("/media/1").await.status, StatusCode::OK);
    assert_eq!(w.login("teacher2").await.get("/media/1").await.status, StatusCode::NOT_FOUND);
    assert_eq!(w.login("student1").await.get("/media/1").await.status, StatusCode::NOT_FOUND);

    // Вопрос с картинкой: своя картинка проходит, несуществующая нет.
    let r = t1.post("/bank/new", &[("subject", &s), ("kind", "open"), ("points", "1"), ("stem", "Опишите [img:1]")]).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    let r = t1.post("/bank/new", &[("subject", &s), ("kind", "open"), ("points", "1"), ("stem", "Опишите [img:99]")]).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(w.count("SELECT count(*) FROM questions").await, 1);
}

#[tokio::test]
async fn bank_pages_render_in_every_language() {
    let w = World::new();
    let ids = w.seed().await;
    let (sid, tid) = setup(&w, ids.d1).await;
    let (s, t) = (sid.to_string(), tid.to_string());
    let mut t1 = w.login("teacher1").await;
    let forms: Vec<Vec<(&str, &str)>> = vec![
        vec![("kind", "single"), ("stem", "Корень $\\sqrt{4}$"), ("opt", "2"), ("opt", "4"), ("correct", "0")],
        vec![("kind", "multiple"), ("stem", "Чётные"), ("opt", "2"), ("opt", "3"), ("opt", "4"), ("correct", "0"), ("correct", "2"), ("partial", "on")],
        vec![("kind", "number"), ("stem", "Вес {m} кг [graph: x^2; 1/x | x=-3..3]"), ("pname", "m"), ("pmin", "1"), ("pmax", "5"), ("answer", "m*9,8")],
        vec![("kind", "formula"), ("stem", "Производная $x^2$"), ("answer", "2*x"), ("formula_vars", "x")],
        vec![("kind", "short_text"), ("stem", "Столица"), ("accepted", "Ташкент\nToshkent")],
        vec![("kind", "matching"), ("stem", "Сопоставьте"), ("left", "H"), ("right", "водород"), ("left", "O"), ("right", "кислород"), ("extra", "азот")],
        vec![("kind", "ordering"), ("stem", "По порядку"), ("opt", "один"), ("opt", "два"), ("opt", "три")],
        vec![("kind", "open"), ("stem", "Докажите"), ("criteria", "Полное доказательство"), ("photo", "on")],
    ];
    let mut qs = Vec::new();
    for f in forms {
        let mut f2 = vec![("subject", s.as_str()), ("topic", t.as_str()), ("points", "1")];
        f2.extend(f);
        let r = t1.post("/bank/new", &f2).await;
        assert_eq!(r.status, StatusCode::SEE_OTHER, "{:?}: {}", f2, r.body);
        qs.push(qid_of(r.location.as_deref().unwrap()));
    }
    for lang in ["ru", "uz", "en"] {
        t1.post("/lang", &[("lang", lang), ("back", "/")]).await;
        let mut pages = vec!["/bank".to_owned(), "/bank?tab=dept".into(), "/bank/new".into(), format!("/bank?subject={sid}&kind=number&q=Вес")];
        for q in &qs {
            pages.push(format!("/bank/{q}"));
            pages.push(format!("/bank/{q}/edit"));
        }
        for p in pages {
            let r = t1.get(&p).await;
            assert_eq!(r.status, StatusCode::OK, "{lang} {p}");
            assert!(r.body.contains(&format!("<html lang=\"{lang}\"")), "{lang} {p}");
            for prefix in [">q-", ">bank-", "\"q-err", ">expr-"] {
                assert!(!r.body.contains(prefix), "ключ без перевода {prefix}: {lang} {p}");
            }
        }
    }
    // Фильтр по виду и поиску.
    let r = t1.get("/bank?kind=number").await;
    assert!(r.body.contains(&format!("/bank/{}\"", qs[2])));
    assert!(!r.body.contains(&format!("/bank/{}\"", qs[0])));
}
