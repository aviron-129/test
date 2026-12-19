//! Формулы LaTeX → SVG через MathJax в постоянном процессе Node рядом с
//! сервером (01-tz.md, раздел 2). Замер на этапе 3: около 1,3 мс на формулу
//! после запуска, память процесса около 130 МБ.
//!
//! Если Node или MathJax нет, сервер работает дальше: формулы показываются
//! исходным текстом LaTeX, в лог пишется предупреждение.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

use crate::question::render::TexRender;

const TIMEOUT: Duration = Duration::from_secs(5);
const CACHE_MAX: usize = 20_000;

struct Proc {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<String>,
}

pub struct MathJax {
    script: PathBuf,
    proc: Mutex<Option<Proc>>,
    cache: Mutex<HashMap<(String, bool), Option<String>>>,
    /// Запуск уже не удался: не пытаться на каждой формуле.
    broken: std::sync::atomic::AtomicBool,
}

impl MathJax {
    pub fn new(script: PathBuf) -> MathJax {
        MathJax {
            script,
            proc: Mutex::new(None),
            cache: Mutex::new(HashMap::new()),
            broken: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Скрипт рядом с бинарником или в папке проекта: `tools/mathjax/render.js`.
    pub fn locate() -> Option<PathBuf> {
        let mut c = vec![PathBuf::from("tools/mathjax/render.js")];
        if let Ok(exe) = std::env::current_exe() {
            for up in exe.ancestors().skip(1).take(4) {
                c.push(up.join("tools/mathjax/render.js"));
            }
        }
        c.into_iter()
            .find(|p| p.is_file() && p.with_file_name("node_modules").is_dir())
            .and_then(|p| std::path::absolute(p).ok())
    }

    fn spawn(&self) -> std::io::Result<Proc> {
        let mut child = Command::new(if cfg!(windows) { "node.exe" } else { "node" })
            .arg(&self.script)
            .current_dir(self.script.parent().unwrap_or(std::path::Path::new(".")))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdin = child.stdin.take().expect("stdin piped");
        let stdout = child.stdout.take().expect("stdout piped");
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        tracing::info!(script = %self.script.display(), "MathJax запущен");
        Ok(Proc { child, stdin, rx })
    }

    fn ask(&self, tex: &str, display: bool) -> Option<String> {
        if self.broken.load(std::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        let mut guard = self.proc.lock().ok()?;
        if guard.is_none() {
            match self.spawn() {
                Ok(p) => *guard = Some(p),
                Err(e) => {
                    tracing::warn!(error = %e, "Node не запускается, формулы будут показаны текстом");
                    self.broken.store(true, std::sync::atomic::Ordering::Relaxed);
                    return None;
                }
            }
        }
        let p = guard.as_mut()?;
        let req = serde_json::json!({ "tex": tex, "display": display }).to_string();
        let sent = writeln!(p.stdin, "{req}").and_then(|_| p.stdin.flush());
        let reply = match sent {
            Ok(()) => p.rx.recv_timeout(TIMEOUT),
            Err(_) => Err(RecvTimeoutError::Disconnected),
        };
        match reply {
            Ok(line) => {
                let v: serde_json::Value = serde_json::from_str(&line).ok()?;
                v.get("svg").and_then(|s| s.as_str()).map(clean_svg)
            }
            Err(e) => {
                // Процесс завис или упал: убиваем, следующая формула запустит новый.
                tracing::warn!(?e, "MathJax не ответил, перезапуск");
                if let Some(mut p) = guard.take() {
                    let _ = p.child.kill();
                    let _ = p.child.wait();
                }
                None
            }
        }
    }
}

impl TexRender for MathJax {
    fn svg(&self, tex: &str, display: bool) -> Option<String> {
        let key = (tex.to_owned(), display);
        if let Some(v) = self.cache.lock().ok()?.get(&key) {
            return v.clone();
        }
        let v = self.ask(tex, display);
        if let Ok(mut c) = self.cache.lock() {
            if c.len() >= CACHE_MAX {
                c.clear();
            }
            c.insert(key, v.clone());
        }
        v
    }
}

impl Drop for MathJax {
    fn drop(&mut self) {
        if let Ok(mut g) = self.proc.lock()
            && let Some(mut p) = g.take()
        {
            let _ = p.child.kill();
            let _ = p.child.wait();
        }
    }
}

/// Атрибут `style="vertical-align: -0.798ex;"` запрещён политикой CSP без
/// inline-стилей: заменяем его классом `va-8` (сдвиг с шагом 0,1ex, см. app.css).
fn clean_svg(svg: &str) -> String {
    let Some(start) = svg.find(" style=\"") else { return svg.to_owned() };
    let rest = &svg[start + 8..];
    let Some(end) = rest.find('"') else { return svg.to_owned() };
    let style = &rest[..end];
    let class = style
        .strip_prefix("vertical-align: -")
        .and_then(|v| v.trim_end_matches(';').trim_end_matches("ex").parse::<f64>().ok())
        .map(|v| format!(" class=\"va-{}\"", ((v * 10.0).round() as i64).clamp(0, 60)))
        .unwrap_or_default();
    let mut out = format!("{}{}", &svg[..start], class);
    // Остальные style внутри (бывают у цветных частей) просто убираем.
    let mut tail = &rest[end + 1..];
    while let Some(i) = tail.find(" style=\"") {
        out.push_str(&tail[..i]);
        let after = &tail[i + 8..];
        tail = after.find('"').map(|j| &after[j + 1..]).unwrap_or("");
    }
    out.push_str(tail);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_becomes_class() {
        assert_eq!(
            clean_svg("<svg style=\"vertical-align: -0.798ex;\" width=\"1ex\"></svg>"),
            "<svg class=\"va-8\" width=\"1ex\"></svg>"
        );
        assert_eq!(clean_svg("<svg style=\"color:red\" a=\"1\"/>"), "<svg a=\"1\"/>");
        assert_eq!(clean_svg("<svg/>"), "<svg/>");
        assert_eq!(
            clean_svg("<svg style=\"vertical-align: -1ex;\"><g style=\"x\"><p style=\"y\"/></g></svg>"),
            "<svg class=\"va-10\"><g><p/></g></svg>"
        );
    }

    /// Работает, только если рядом установлен MathJax (`npm install` в tools/mathjax).
    #[test]
    fn renders_when_available() {
        let Some(script) = MathJax::locate() else { return };
        let mj = MathJax::new(script);
        let svg = mj.svg("\\frac{a}{b}", false).expect("svg");
        assert!(svg.starts_with("<svg class=\"va-"));
        assert!(mj.svg("\\frac{a", false).is_none());
        // Повтор из кэша.
        assert_eq!(mj.svg("\\frac{a}{b}", false).unwrap(), svg);
    }
}
