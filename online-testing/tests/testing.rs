//! Тесты и прохождение: от создания теста до итога, права, журнал, повторы и истечение.

mod common;

use axum::http::StatusCode;
use common::{Client, World};
use serde_json::{Value, json};
use zaochka_test::question::Key;
use zaochka_test::testing;

fn id_after(loc: &str, prefix: &str) -> i64 {
    loc.trim_start_matches(prefix).parse().unwrap_or_else(|_| panic!("{loc}"))
}

/// Правильный (или заведомо неверный) ответ на вопрос на позиции `pos` в индексах показа.
async fn answer_for(w: &World, attempt: i64, pos: i64, right: bool) -> Value {
    let aq = w
        .db
        .write(move |tx| testing::attempt_question(tx, attempt, pos))
        .await
        .unwrap();
    let idx = |id: &str| aq.order.iter().position(|x| x == id).unwrap();
    let mut v = json!({ "pos": pos });
    match &aq.q.key {
        Key::Single { correct } => {
            let i = idx(correct);
            v["choice"] = json!(if right { i } else { (i + 1) % aq.order.len() });
        }
        Key::Multiple { correct } => {
            let c: Vec<usize> = if right { correct.iter().map(|x| idx(x)).collect() } else { vec![] };
            v["choices"] = json!(c);
        }
        Key::Number { expr, .. } => {
            let e = zaochka_test::question::expr::parse(expr).unwrap();
            let x = e.eval(&aq.vals).unwrap();
            v["value"] = json!(if right { format!("{x}").replace('.', ",") } else { "-1".into() });
        }
        Key::Formula { .. } => v["value"] = json!(if right { "x+x" } else { "x" }),
        Key::ShortText { .. } => v["value"] = json!(if right { " ташкент " } else { "Самарканд" }),
        Key::Matching { pairs } => {
            let p: Vec<Option<usize>> = aq
                .q
                .body
                .left
                .iter()
                .map(|l| pairs.iter().find(|(a, _)| *a == l.id).map(|(_, r)| idx(r)))
                .collect();
            v["pairs"] = json!(if right { p } else { vec![None; aq.q.body.left.len()] });
        }
        Key::Ordering { order } => {
            let mut o: Vec<usize> = order.iter().map(|x| idx(x)).collect();
            if !right {
                o.reverse();
            }
            v["order"] = json!(o);
        }
        Key::Open { .. } => v["value"] = json!(if right { "Доказательство" } else { "" }),
    }
    v
}

async fn run_attempt(w: &World, s1: &mut Client, asg: i64, right: bool) -> i64 {
    let r = s1.post(&format!("/take/{asg}/start"), &[]).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.body);
    let a = id_after(r.location.as_deref().unwrap(), "/attempt/");
    for pos in 0..8 {
        let v = answer_for(w, a, pos, right).await;
        let r = s1.post_json(&format!("/attempt/{a}/answer"), &v.to_string()).await;
        assert_eq!(r.status, StatusCode::OK, "{pos}: {}", r.body);
    }
    let r = s1.post_json(&format!("/attempt/{a}/submit"), "{}").await;
    assert_eq!(r.status, StatusCode::OK);
    a
}

#[tokio::test]
async fn test_flow_end_to_end() {
    let w = World::new();
    let ids = w.seed().await;
    let mut head1 = w.login("head1").await;
    head1.post(&format!("/departments/{}/subjects", ids.d1), &[("name_ru", "Физика")]).await;
    let sid: i64 = w.sql(|tx| tx.query_row("SELECT id FROM subjects", [], |r| r.get(0))).await;
    head1.post(&format!("/subjects/{sid}/topics"), &[("name", "Механика")]).await;
    let tid: i64 = w.sql(|tx| tx.query_row("SELECT id FROM topics", [], |r| r.get(0))).await;
    let (s, t) = (sid.to_string(), tid.to_string());

    let mut t1 = w.login("teacher1").await;
    let forms: Vec<Vec<(&str, &str)>> = vec![
        vec![("kind", "single"), ("stem", "Корень $\\sqrt{4}$"), ("opt", "2"), ("opt", "4"), ("correct", "0")],
        vec![("kind", "multiple"), ("stem", "Чётные"), ("opt", "2"), ("opt", "3"), ("opt", "4"), ("correct", "0"), ("correct", "2"), ("partial", "on")],
        vec![("kind", "number"), ("stem", "Вес {m} кг"), ("pname", "m"), ("pmin", "1"), ("pmax", "5"), ("pstep", "1"), ("answer", "m*9,8"), ("tol_rel", "1")],
        vec![("kind", "formula"), ("stem", "Производная $x^2$"), ("answer", "2*x"), ("formula_vars", "x")],
        vec![("kind", "short_text"), ("stem", "Столица"), ("accepted", "Ташкент\nToshkent")],
        vec![("kind", "matching"), ("stem", "Сопоставьте"), ("left", "H"), ("right", "водород"), ("left", "O"), ("right", "кислород"), ("extra", "азот")],
        vec![("kind", "ordering"), ("stem", "По порядку"), ("opt", "один"), ("opt", "два"), ("opt", "три")],
        vec![("kind", "open"), ("stem", "Докажите"), ("criteria", "Полное доказательство")],
    ];
    let mut qs = Vec::new();
    for f in forms {
        let mut f2 = vec![("subject", s.as_str()), ("topic", t.as_str()), ("points", "1")];
        f2.extend(f);
        let r = t1.post("/bank/new", &f2).await;
        assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.body);
        qs.push(id_after(r.location.as_deref().unwrap(), "/bank/"));
    }

    // Тест: 7 вопросов поимённо и один случайный из темы (остаётся только открытый).
    let r = t1.post("/tests", &[("title", "Контрольная 1"), ("subject", &s)]).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.body);
    let test = id_after(r.location.as_deref().unwrap(), "/tests/");
    for q in &qs[..7] {
        let r = t1.post(&format!("/tests/{test}/items"), &[("question", &q.to_string()), ("points", "1")]).await;
        assert_eq!(r.status, StatusCode::SEE_OTHER);
    }
    t1.post(&format!("/tests/{test}/items"), &[("topic", &t), ("count", "1"), ("points", "2")]).await;
    assert_eq!(w.count("SELECT count(*) FROM test_items").await, 8);
    // Чужой тест не виден.
    for login in ["teacher1b", "teacher2", "student1", "head2"] {
        assert_eq!(w.login(login).await.get(&format!("/tests/{test}")).await.status, StatusCode::NOT_FOUND, "{login}");
    }
    // Черновик назначить нельзя.
    t1.post(&format!("/tests/{test}/assign"), &[("group", &ids.g1.to_string()), ("tz", "0")]).await;
    assert_eq!(w.count("SELECT count(*) FROM assignments").await, 0);
    assert_eq!(t1.post(&format!("/tests/{test}/publish"), &[]).await.status, StatusCode::SEE_OTHER);
    let st: String = w.sql(move |tx| tx.query_row("SELECT status FROM tests WHERE id = ?1", [test], |r| r.get(0))).await;
    assert_eq!(st, "published");
    // После публикации состав заморожен.
    t1.post(&format!("/tests/{test}/items"), &[("question", &qs[0].to_string()), ("points", "1")]).await;
    assert_eq!(w.count("SELECT count(*) FROM test_items").await, 8);
    // Чужой группе назначить нельзя.
    t1.post(&format!("/tests/{test}/assign"), &[("group", &ids.g2.to_string()), ("tz", "0")]).await;
    assert_eq!(w.count("SELECT count(*) FROM assignments").await, 0);
    let r = t1.post(&format!("/tests/{test}/assign"), &[("group", &ids.g1.to_string()), ("tz", "-300")]).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    let asg: i64 = w.sql(|tx| tx.query_row("SELECT id FROM assignments", [], |r| r.get(0))).await;

    // Студент другой группы назначения не видит.
    let mut s1b = w.login("student1b").await;
    assert_eq!(s1b.get(&format!("/take/{asg}")).await.status, StatusCode::NOT_FOUND);
    assert_eq!(s1b.post(&format!("/take/{asg}/start"), &[]).await.status, StatusCode::NOT_FOUND);

    let mut s1 = w.login("student1").await;
    let my = s1.get("/tests").await;
    assert!(my.body.contains(&format!("/take/{asg}")), "{}", my.body);
    assert_eq!(s1.get(&format!("/take/{asg}")).await.status, StatusCode::OK);
    let r = s1.post(&format!("/take/{asg}/start"), &[]).await;
    let a = id_after(r.location.as_deref().unwrap(), "/attempt/");
    // Повторный «начать» возвращает ту же попытку.
    let r = s1.post(&format!("/take/{asg}/start"), &[]).await;
    assert_eq!(r.location.as_deref(), Some(format!("/attempt/{a}").as_str()));
    assert_eq!(s1.get(&format!("/attempt/{a}")).await.status, StatusCode::OK);

    // Состояние без текста вопроса и ключей; картинка только текущего вопроса.
    let st = s1.get(&format!("/attempt/{a}/state")).await;
    assert_eq!(st.status, StatusCode::OK);
    for bad in ["Корень", "Чётные", "correct", "водород", "9,8"] {
        assert!(!st.body.contains(bad), "{bad}: {}", st.body);
    }
    let img = s1.get(&format!("/attempt/{a}/q/0.jpg?w=n")).await;
    assert_eq!(img.status, StatusCode::OK);
    assert_eq!(s1.get(&format!("/attempt/{a}/q/1.jpg")).await.status, StatusCode::NOT_FOUND);
    // Чужая попытка: 404 для всех, кроме владельца.
    for c in [&mut s1b, &mut w.login("teacher2").await] {
        assert_eq!(c.get(&format!("/attempt/{a}/state")).await.status, StatusCode::NOT_FOUND);
        assert_eq!(c.get(&format!("/attempt/{a}/q/0.jpg")).await.status, StatusCode::NOT_FOUND);
    }

    for pos in 0..8 {
        let v = answer_for(&w, a, pos, true).await;
        if pos == 3 {
            // Ответ на вопрос «из будущего» отклоняется и пишется в журнал.
            let mut f = v.clone();
            f["pos"] = json!(5);
            assert_eq!(s1.post_json(&format!("/attempt/{a}/answer"), &f.to_string()).await.status, StatusCode::CONFLICT);
        }
        let r = s1.post_json(&format!("/attempt/{a}/answer"), &v.to_string()).await;
        assert_eq!(r.status, StatusCode::OK, "{pos}: {}", r.body);
        if pos == 3 {
            // Повтор принятого ответа после обрыва сети безопасен.
            assert_eq!(s1.post_json(&format!("/attempt/{a}/answer"), &v.to_string()).await.status, StatusCode::OK);
        }
    }
    let ev = json!({ "events": [
        { "kind": "blur", "ms": 4000 }, { "kind": "blur", "ms": 3000 }, { "kind": "copy" },
        { "kind": "no_such_kind" }, { "kind": "fullscreen_exit" }
    ]});
    assert_eq!(s1.post_json(&format!("/attempt/{a}/heartbeat"), &ev.to_string()).await.status, StatusCode::OK);
    // Вторая вкладка с другой сессией: запись в журнал, попытка продолжается.
    let mut s1_other = w.login("student1").await;
    assert_eq!(s1_other.get(&format!("/attempt/{a}")).await.status, StatusCode::OK);

    assert_eq!(s1.post_json(&format!("/attempt/{a}/submit"), "{}").await.status, StatusCode::OK);
    let (status, auto, pending, focus, blocked, fs): (String, f64, i64, i64, i64, i64) = w
        .sql(move |tx| {
            tx.query_row(
                "SELECT status, auto_score, pending_manual, focus_losses, blocked_actions, fullscreen_exits FROM attempts WHERE id = ?1",
                [a],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
        })
        .await;
    assert_eq!((status.as_str(), auto, pending), ("submitted", 7.0, 1));
    assert_eq!((focus, blocked, fs), (2, 1, 1));
    let kinds: Vec<String> = w
        .sql(move |tx| {
            let mut st = tx.prepare("SELECT kind FROM attempt_events WHERE attempt_id = ?1 ORDER BY id")?;
            st.query_map([a], |r| r.get(0))?.collect()
        })
        .await;
    for k in ["start", "stale_answer", "blur", "copy", "second_session", "submit"] {
        assert!(kinds.iter().any(|x| x == k), "{k}: {kinds:?}");
    }
    assert!(!kinds.iter().any(|x| x == "no_such_kind"));
    // После сдачи ответы не принимаются.
    let v = json!({ "pos": 7, "value": "ещё" });
    assert_eq!(s1.post_json(&format!("/attempt/{a}/answer"), &v.to_string()).await.status, StatusCode::GONE);
    let res = s1.get(&format!("/attempt/{a}/result")).await;
    assert_eq!(res.status, StatusCode::OK);
    assert!(!res.body.contains("Корень"), "разбор не показывается до проверки");

    // Журнал попытки: преподаватель группы и кафедра да, остальные нет.
    for login in ["teacher1", "head1"] {
        let r = w.login(login).await.get(&format!("/attempts/{a}")).await;
        assert_eq!(r.status, StatusCode::OK, "{login}");
    }
    for login in ["teacher1b", "teacher2", "head2", "student1"] {
        assert_eq!(w.login(login).await.get(&format!("/attempts/{a}")).await.status, StatusCode::NOT_FOUND, "{login}");
    }

    // Вторая попытка хуже: итог остаётся лучшим.
    let a2 = run_attempt(&w, &mut s1, asg, false).await;
    assert_ne!(a2, a);
    let (best, cnt): (f64, i64) = w
        .sql(move |tx| tx.query_row("SELECT auto_score, (SELECT count(*) FROM attempts) FROM attempts WHERE id = ?1", [a2], |r| Ok((r.get(0)?, r.get(1)?))))
        .await;
    assert_eq!(cnt, 2);
    assert!(best < 7.0, "{best}");
    let score: f64 = w.sql(move |tx| tx.query_row("SELECT score FROM assignment_results WHERE assignment_id = ?1", [asg], |r| r.get(0))).await;
    assert_eq!(score, 7.0);

    // Истечение времени: фоновая проверка закрывает попытку.
    let r = s1.post(&format!("/take/{asg}/start"), &[]).await;
    let a3 = id_after(r.location.as_deref().unwrap(), "/attempt/");
    w.sql(move |tx| tx.execute("UPDATE attempts SET deadline_at = 1 WHERE id = ?1", [a3])).await;
    let (expired, _) = w.db.write(|tx| testing::sweep(tx, 1_000_000)).await.unwrap();
    assert_eq!(expired, 1);
    let st: String = w.sql(move |tx| tx.query_row("SELECT status FROM attempts WHERE id = ?1", [a3], |r| r.get(0))).await;
    assert_eq!(st, "expired");

    // Вопрос уже был в попытках: правка создаёт новую версию.
    let before = w.count("SELECT count(*) FROM question_versions").await;
    let r = t1
        .post(&format!("/bank/{}/edit", qs[0]), &[("subject", &s), ("topic", &t), ("points", "1"), ("kind", "single"), ("stem", "Корень $\\sqrt{9}$"), ("opt", "3"), ("opt", "4"), ("correct", "0")])
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.body);
    assert_eq!(w.count("SELECT count(*) FROM question_versions").await, before + 1);

    // Страницы на трёх языках без ключей без перевода.
    for lang in ["ru", "uz", "en"] {
        t1.post("/lang", &[("lang", lang), ("back", "/")]).await;
        s1.post("/lang", &[("lang", lang), ("back", "/")]).await;
        for p in ["/tests".to_owned(), format!("/tests/{test}"), format!("/assignments/{asg}"), format!("/attempts/{a}")] {
            check_page(&mut t1, &p, lang).await;
        }
        for p in ["/tests".to_owned(), format!("/take/{asg}"), format!("/attempt/{a}/result")] {
            check_page(&mut s1, &p, lang).await;
        }
    }
}

async fn check_page(c: &mut Client, p: &str, lang: &str) {
    let r = c.get(p).await;
    assert_eq!(r.status, StatusCode::OK, "{lang} {p}");
    assert!(r.body.contains(&format!("<html lang=\"{lang}\"")), "{lang} {p}");
    for prefix in [">test-", ">take-", ">res-", ">ev-", ">my-", ">att-", "\"test-", ">asg-", ">dev-"] {
        assert!(!r.body.contains(prefix), "ключ без перевода {prefix}: {lang} {p}");
    }
}
