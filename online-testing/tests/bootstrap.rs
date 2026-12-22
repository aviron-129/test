//! Запуск на хостинге: администратор из переменных окружения, PORT, SIGTERM,
//! адрес клиента из заголовка прокси.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use axum::http::{HeaderName, Request};
use zaochka_test::auth::client_ip;

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn serve(db: &Path, port: u16, vars: &[(&str, &str)]) -> Child {
    let mut c = Command::new(env!("CARGO_BIN_EXE_zaochka-test"));
    c.args(["serve", "--db"]).arg(db).env("PORT", port.to_string());
    for k in ["ADMIN_LOGIN", "ADMIN_PASSWORD", "ADMIN_FIO", "CLIENT_IP_HEADER"] {
        c.env_remove(k);
    }
    c.envs(vars.iter().copied()).stdout(Stdio::null()).stderr(Stdio::null());
    c.spawn().unwrap()
}

fn wait_ready(port: u16) {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(20) {
        if let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) {
            s.write_all(b"GET /healthz HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").unwrap();
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
            assert!(out.starts_with("HTTP/1.1 200"), "{out}");
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("сервер не ответил на порту {port}");
}

fn stop(mut c: Child) {
    c.kill().unwrap();
    c.wait().unwrap();
}

fn admins(db: &Path) -> Vec<(String, String, bool)> {
    let c = rusqlite::Connection::open(db).unwrap();
    let mut q = c
        .prepare("SELECT login, password_hash, must_change_password FROM users WHERE role = 'admin'")
        .unwrap();
    q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn admin_is_created_once_from_env() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("app.db");

    // Без пароля сервер поднимается, но никого не создаёт.
    let port = free_port();
    let c = serve(&db, port, &[]);
    wait_ready(port);
    stop(c);
    assert!(admins(&db).is_empty());

    let port = free_port();
    let c = serve(&db, port, &[("ADMIN_PASSWORD", "Сосна-кедр-12")]);
    wait_ready(port);
    stop(c);
    let first = admins(&db);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].0, "admin");
    assert!(!first[0].2, "пароль выбрал владелец, менять его не просим");

    // Другие значения при следующем запуске ничего не меняют.
    let port = free_port();
    let c = serve(&db, port, &[("ADMIN_PASSWORD", "Другой-пароль-7"), ("ADMIN_LOGIN", "root")]);
    wait_ready(port);
    stop(c);
    assert_eq!(admins(&db), first);
}

#[test]
fn weak_admin_password_stops_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = serve(&dir.path().join("app.db"), free_port(), &[("ADMIN_PASSWORD", "123")]);
    assert!(!c.wait().unwrap().success());
}

#[cfg(unix)]
#[test]
fn sigterm_stops_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let mut c = serve(&dir.path().join("app.db"), port, &[]);
    wait_ready(port);
    Command::new("kill").args(["-TERM", &c.id().to_string()]).status().unwrap();
    assert!(c.wait().unwrap().success());
}

#[test]
fn client_ip_from_proxy_header() {
    let h = HeaderName::from_static("x-real-ip");
    let parts = |v: Option<&str>| {
        let mut r = Request::builder();
        if let Some(v) = v {
            r = r.header("x-real-ip", v);
        }
        r.body(()).unwrap().into_parts().0
    };
    assert_eq!(client_ip(&parts(Some("203.0.113.7")), Some(&h)), "203.0.113.7".parse().ok());
    assert_eq!(client_ip(&parts(Some("unknown")), Some(&h)), None);
    // Пока прокси не настроен, заголовку не верим.
    assert_eq!(client_ip(&parts(Some("203.0.113.7")), None), None);
}
