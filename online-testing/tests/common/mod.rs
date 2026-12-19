//! Общая обвязка интеграционных тестов: сервер в памяти, база во временной
//! папке, клиент с cookie и CSRF-токеном.

#![allow(dead_code)]

use std::sync::{Arc, OnceLock};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use tower::ServiceExt;
use zaochka_test::db::Db;
use zaochka_test::security::hash_password_sync;
use zaochka_test::{AppState, Config, now_ms, web};

pub const PW: &str = "test-Password-42";

fn pw_hash() -> &'static str {
    static H: OnceLock<String> = OnceLock::new();
    H.get_or_init(|| hash_password_sync(PW).unwrap())
}

pub struct World {
    pub app: Router,
    pub state: Arc<AppState>,
    pub db: Arc<Db>,
    _dir: tempfile::TempDir,
}

/// Две кафедры, у каждой руководитель, по два преподавателя, группы, студенты.
pub struct Ids {
    pub admin: i64,
    pub d1: i64,
    pub d2: i64,
    pub head1: i64,
    pub head1b: i64,
    pub head2: i64,
    pub t1: i64,
    pub t1b: i64,
    pub t2: i64,
    pub g1: i64,
    pub g1b: i64,
    pub g2: i64,
    pub s1: i64,
    pub s1b: i64,
    pub s2: i64,
}

impl World {
    pub fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("t.db"), 2).unwrap();
        let cfg = Config {
            media_dir: Some(dir.path().join("media")),
            ..Config::default()
        };
        let state = AppState::new(db.clone(), cfg);
        World {
            app: web::router(state.clone()),
            state,
            db,
            _dir: dir,
        }
    }

    pub async fn sql<T: Send + 'static>(
        &self,
        f: impl FnOnce(&rusqlite::Transaction<'_>) -> rusqlite::Result<T> + Send + 'static,
    ) -> T {
        self.db.write(move |tx| Ok(f(tx)?)).await.unwrap()
    }

    pub async fn seed(&self) -> Ids {
        let h = pw_hash().to_owned();
        self.sql(move |tx| {
            let now = now_ms();
            let user = |login: &str, role: &str, dept: Option<i64>, by: Option<i64>| -> rusqlite::Result<i64> {
                tx.execute(
                    "INSERT INTO users (login, password_hash, role, department_id, last_name, first_name,
                       must_change_password, created_by, created_at, password_changed_at)
                     VALUES (?1, ?2, ?3, ?4, ?1, 'Тест', 0, ?5, ?6, ?6)",
                    rusqlite::params![login, h, role, dept, by, now],
                )?;
                Ok(tx.last_insert_rowid())
            };
            let dept = |code: &str| -> rusqlite::Result<i64> {
                tx.execute(
                    "INSERT INTO departments (code, name_ru, created_at) VALUES (?1, ?1, ?2)",
                    rusqlite::params![code, now],
                )?;
                Ok(tx.last_insert_rowid())
            };
            let group = |name: &str, owner: i64, dept: i64| -> rusqlite::Result<i64> {
                tx.execute(
                    "INSERT INTO groups (name, owner_id, department_id, created_at) VALUES (?1, ?2, ?3, ?4)",
                    rusqlite::params![name, owner, dept, now],
                )?;
                let g = tx.last_insert_rowid();
                tx.execute("INSERT INTO group_teachers VALUES (?1, ?2, ?3)", rusqlite::params![g, owner, now])?;
                Ok(g)
            };
            let enrol = |g: i64, s: i64| tx.execute("INSERT INTO group_students VALUES (?1, ?2, ?3)", rusqlite::params![g, s, now]);
            let admin = user("admin", "admin", None, None)?;
            let d1 = dept("D1")?;
            let d2 = dept("D2")?;
            let head1 = user("head1", "head", Some(d1), Some(admin))?;
            let head1b = user("head1b", "head", Some(d1), Some(admin))?;
            let head2 = user("head2", "head", Some(d2), Some(admin))?;
            let t1 = user("teacher1", "teacher", Some(d1), Some(head1))?;
            let t1b = user("teacher1b", "teacher", Some(d1), Some(head1))?;
            let t2 = user("teacher2", "teacher", Some(d2), Some(head2))?;
            let g1 = group("G1", t1, d1)?;
            let g1b = group("G1B", t1b, d1)?;
            let g2 = group("G2", t2, d2)?;
            let s1 = user("student1", "student", Some(d1), Some(t1))?;
            let s1b = user("student1b", "student", Some(d1), Some(t1b))?;
            let s2 = user("student2", "student", Some(d2), Some(t2))?;
            enrol(g1, s1)?;
            enrol(g1b, s1b)?;
            enrol(g2, s2)?;
            Ok(Ids { admin, d1, d2, head1, head1b, head2, t1, t1b, t2, g1, g1b, g2, s1, s1b, s2 })
        })
        .await
    }

    pub fn client(&self) -> Client {
        Client {
            app: self.app.clone(),
            cookie: None,
            csrf: None,
        }
    }

    pub async fn login(&self, login: &str) -> Client {
        let mut c = self.client();
        let r = c.login(login, PW).await;
        assert_eq!(r.status, StatusCode::SEE_OTHER, "вход {login}: {}", r.body);
        c
    }

    pub async fn count(&self, sql: &'static str) -> i64 {
        self.sql(move |tx| tx.query_row(sql, [], |r| r.get(0)))
            .await
    }
}

pub struct Resp {
    pub status: StatusCode,
    pub location: Option<String>,
    pub set_cookie: Vec<String>,
    pub body: String,
}

pub struct Client {
    pub app: Router,
    pub cookie: Option<String>,
    pub csrf: Option<String>,
}

pub fn extract_csrf(body: &str) -> Option<String> {
    let i = body.find("name=\"_csrf\" value=\"")? + "name=\"_csrf\" value=\"".len();
    Some(body[i..i + 64].to_owned())
}

/// Временный пароль из панели после создания или сброса.
pub fn extract_password(body: &str) -> Option<String> {
    let i = body.find("data-copy-src>")? + "data-copy-src>".len();
    let j = body[i..].find('<')?;
    Some(body[i..i + j].to_owned())
}

impl Client {
    async fn send(&mut self, req: Request<Body>) -> Resp {
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let location = res
            .headers()
            .get(header::LOCATION)
            .map(|v| v.to_str().unwrap().to_owned());
        let set_cookie: Vec<String> = res
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap().to_owned())
            .collect();
        for c in &set_cookie {
            if let Some(v) = c.strip_prefix("sid=") {
                let v = v.split(';').next().unwrap();
                self.cookie = if v.is_empty() {
                    None
                } else {
                    Some(v.to_owned())
                };
            }
        }
        // Файлы xlsx приходят двоичными: в тестах достаточно текста с заменой байтов.
        let body = String::from_utf8_lossy(&res.into_body().collect().await.unwrap().to_bytes()).into_owned();
        if let Some(t) = extract_csrf(&body) {
            self.csrf = Some(t);
        }
        Resp {
            status,
            location,
            set_cookie,
            body,
        }
    }

    fn base(&self, method: &str, path: &str) -> axum::http::request::Builder {
        let mut b = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, "localhost");
        if let Some(c) = &self.cookie {
            b = b.header(header::COOKIE, format!("sid={c}"));
        }
        b
    }

    pub async fn get(&mut self, path: &str) -> Resp {
        let req = self.base("GET", path).body(Body::empty()).unwrap();
        self.send(req).await
    }

    /// POST формы как есть, без подстановки CSRF.
    pub async fn post_raw(
        &mut self,
        path: &str,
        form: &[(&str, &str)],
        extra: &[(&str, &str)],
    ) -> Resp {
        let body = serde_urlencoded::to_string(form).unwrap();
        let mut b = self
            .base("POST", path)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        for (k, v) in extra {
            b = b.header(*k, *v);
        }
        self.send(b.body(Body::from(body)).unwrap()).await
    }

    /// POST формы с CSRF-токеном текущей сессии (берётся со страницы профиля, если ещё не известен).
    pub async fn post(&mut self, path: &str, form: &[(&str, &str)]) -> Resp {
        if self.csrf.is_none() && self.cookie.is_some() {
            self.get("/profile").await;
        }
        let csrf = self.csrf.clone().unwrap_or_default();
        let mut f: Vec<(&str, &str)> = vec![("_csrf", csrf.as_str())];
        f.extend_from_slice(form);
        self.post_raw(path, &f, &[]).await
    }

    /// POST JSON с CSRF в заголовке, как делает страница теста.
    pub async fn post_json(&mut self, path: &str, json: &str) -> Resp {
        if self.csrf.is_none() && self.cookie.is_some() {
            self.get("/profile").await;
        }
        let csrf = self.csrf.clone().unwrap_or_default();
        let req = self
            .base("POST", path)
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-csrf", csrf)
            .body(Body::from(json.to_owned()))
            .unwrap();
        self.send(req).await
    }

    /// POST multipart-формы с файлом; CSRF подставляется первым полем.
    pub async fn post_file(&mut self, path: &str, fields: &[(&str, &str)], filename: &str, data: &[u8]) -> Resp {
        if self.csrf.is_none() && self.cookie.is_some() {
            self.get("/profile").await;
        }
        let boundary = "----zaochka-test-boundary";
        let mut body: Vec<u8> = Vec::new();
        let csrf = self.csrf.clone().unwrap_or_default();
        let mut all: Vec<(&str, &str)> = vec![("_csrf", csrf.as_str())];
        all.extend_from_slice(fields);
        for (k, v) in all {
            body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").as_bytes());
        }
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(data);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let b = self
            .base("POST", path)
            .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={boundary}"));
        self.send(b.body(Body::from(body)).unwrap()).await
    }

    pub async fn login(&mut self, login: &str, password: &str) -> Resp {
        self.csrf = None;
        self.post_raw("/login", &[("login", login), ("password", password)], &[])
            .await
    }
}
