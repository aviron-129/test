//! Вопрос в HTML для предпросмотра: текст, формулы, значения параметров,
//! картинки, графики. Графики рисуются здесь же в SVG, формулы отдаёт
//! `TexRender` (MathJax рядом с сервером, см. `crate::mathjax`).

use std::collections::BTreeMap;
use std::fmt::Write;

use super::{Block, Graph, expr, fmt_num};

pub trait TexRender {
    /// SVG формулы или None, если отрисовать не удалось.
    fn svg(&self, tex: &str, display: bool) -> Option<String>;
}

/// Без отрисовщика: формула показывается исходным текстом.
pub struct NoTex;
impl TexRender for NoTex {
    fn svg(&self, _: &str, _: bool) -> Option<String> {
        None
    }
}

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(c),
        }
    }
    o
}

/// Подставляет значения параметров в LaTeX. Внутри формулы параметр
/// пишется `@m`: фигурные скобки в LaTeX заняты (`\frac{m}{2}`).
pub fn tex_with_vals(tex: &str, vals: &BTreeMap<String, f64>) -> String {
    let mut names: Vec<&String> = vals.keys().collect();
    // Длинные имена первыми: `@mass` не должен стать значением `@m` и «ass».
    names.sort_by_key(|k| std::cmp::Reverse(k.len()));
    let mut s = tex.to_owned();
    for k in names {
        s = s.replace(&format!("@{k}"), &format!("{{{}}}", fmt_num(vals[k]).replace(',', "{,}")));
    }
    s
}

pub fn blocks(b: &[Block], vals: &BTreeMap<String, f64>, tex: &dyn TexRender) -> String {
    let mut o = String::new();
    for x in b {
        match x {
            Block::Text(t) => o.push_str(&esc(t).replace('\n', "<br>")),
            Block::Var(v) => {
                let shown = vals.get(v).map(|x| fmt_num(*x)).unwrap_or_else(|| format!("{{{v}}}"));
                let _ = write!(o, "<span class=\"q-var\">{}</span>", esc(&shown));
            }
            Block::Tex(t) => {
                let t = tex_with_vals(t, vals);
                match tex.svg(&t, false) {
                    Some(svg) => {
                        let _ = write!(o, "<span class=\"q-tex\" title=\"{}\">{svg}</span>", esc(&t));
                    }
                    None => {
                        let _ = write!(o, "<code class=\"q-tex-src\">{}</code>", esc(&t));
                    }
                }
            }
            Block::Image(id) => {
                let _ = write!(o, "<img class=\"q-img\" src=\"/media/{id}\" alt=\"\" loading=\"lazy\">");
            }
            Block::Graph(g) => o.push_str(&graph_svg(g, vals)),
        }
    }
    o
}

const COLORS: [&str; 5] = ["#3A6BB8", "#B23A2E", "#1F7A4D", "#865000", "#6B4FA0"];

/// «Красивый» шаг делений оси: 1, 2 или 5 на степень десяти.
fn nice_step(range: f64) -> f64 {
    let raw = range / 8.0;
    let p = 10f64.powf(raw.log10().floor());
    let m = raw / p;
    let k = if m < 1.5 {
        1.0
    } else if m < 3.5 {
        2.0
    } else if m < 7.5 {
        5.0
    } else {
        10.0
    };
    k * p
}

pub fn graph_svg(g: &Graph, vals: &BTreeMap<String, f64>) -> String {
    const W: f64 = 480.0;
    const H: f64 = 320.0;
    const PAD: f64 = 28.0;
    let [x0, x1] = g.x;
    let n = 240;
    let mut series: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut ys: Vec<f64> = g.points.iter().map(|p| p[1]).collect();
    for f in &g.functions {
        let Ok(e) = expr::parse(f) else { continue };
        let mut v = vals.clone();
        let mut pts = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let x = x0 + (x1 - x0) * i as f64 / n as f64;
            v.insert("x".into(), x);
            let y = e.eval(&v).unwrap_or(f64::NAN);
            if y.is_finite() {
                ys.push(y);
            }
            pts.push((x, y));
        }
        series.push(pts);
    }
    let [y0, y1] = g.y.unwrap_or_else(|| {
        // Без заданных границ: по значениям, отбросив выбросы (асимптоты).
        ys.sort_by(f64::total_cmp);
        if ys.is_empty() {
            return [-1.0, 1.0];
        }
        let lo = ys[ys.len() / 50];
        let hi = ys[ys.len() - 1 - ys.len() / 50];
        let pad = ((hi - lo) * 0.08).max(0.5);
        [lo - pad, hi + pad]
    });
    let sx = |x: f64| PAD + (x - x0) / (x1 - x0) * (W - 2.0 * PAD);
    let sy = |y: f64| H - PAD - (y - y0) / (y1 - y0) * (H - 2.0 * PAD);
    let mut s = String::new();
    let _ = write!(
        s,
        "<svg class=\"q-graph\" viewBox=\"0 0 {W} {H}\" width=\"{W}\" height=\"{H}\" role=\"img\" xmlns=\"http://www.w3.org/2000/svg\" font-family=\"Nunito, sans-serif\" font-size=\"11\">"
    );
    let _ = write!(s, "<rect x=\"0\" y=\"0\" width=\"{W}\" height=\"{H}\" fill=\"#FFFEFA\"/>");
    // Сетка и подписи делений.
    for (lo, hi, vertical) in [(x0, x1, true), (y0, y1, false)] {
        let step = nice_step(hi - lo);
        let mut t = (lo / step).ceil() * step;
        while t <= hi + 1e-9 {
            let label = fmt_num((t / step).round() * step);
            if vertical {
                let x = sx(t);
                let _ = write!(s, "<line x1=\"{x:.1}\" y1=\"{PAD}\" x2=\"{x:.1}\" y2=\"{:.1}\" stroke=\"#E9EEF4\"/>", H - PAD);
                let _ = write!(s, "<text x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"#5F5C68\">{label}</text>", H - PAD + 14.0);
            } else {
                let y = sy(t);
                let _ = write!(s, "<line x1=\"{PAD}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{y:.1}\" stroke=\"#E9EEF4\"/>", W - PAD);
                let _ = write!(s, "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" fill=\"#5F5C68\">{label}</text>", PAD - 4.0, y + 4.0);
            }
            t += step;
        }
    }
    // Оси, если ноль в пределах.
    if x0 <= 0.0 && 0.0 <= x1 {
        let x = sx(0.0);
        let _ = write!(s, "<line x1=\"{x:.1}\" y1=\"{PAD}\" x2=\"{x:.1}\" y2=\"{:.1}\" stroke=\"#2B2A33\" stroke-width=\"1\"/>", H - PAD);
    }
    if y0 <= 0.0 && 0.0 <= y1 {
        let y = sy(0.0);
        let _ = write!(s, "<line x1=\"{PAD}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{y:.1}\" stroke=\"#2B2A33\" stroke-width=\"1\"/>", W - PAD);
    }
    // Своё имя области обрезки у каждого графика: их может быть несколько на странице.
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let cid = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let _ = write!(s, "<clipPath id=\"qg{cid}\"><rect x=\"{PAD}\" y=\"{PAD}\" width=\"{:.1}\" height=\"{:.1}\"/></clipPath><g clip-path=\"url(#qg{cid})\">", W - 2.0 * PAD, H - 2.0 * PAD);
    for (i, pts) in series.iter().enumerate() {
        let mut d = String::new();
        let mut pen = false;
        for &(x, y) in pts {
            // Разрыв линии на асимптотах и вне области определения.
            if !y.is_finite() || y < y0 - (y1 - y0) * 4.0 || y > y1 + (y1 - y0) * 4.0 {
                pen = false;
                continue;
            }
            let _ = write!(d, "{}{:.1},{:.1}", if pen { " L" } else { " M" }, sx(x), sy(y));
            pen = true;
        }
        let _ = write!(s, "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>", COLORS[i % COLORS.len()]);
    }
    for p in &g.points {
        let _ = write!(s, "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"3.5\" fill=\"#2B2A33\"/>", sx(p[0]), sy(p[1]));
    }
    s.push_str("</g></svg>");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_is_escaped_and_vars_shown() {
        let b = vec![
            Block::Text("<b>a & b</b>\nстрока".into()),
            Block::Var("m".into()),
            Block::Tex("\\frac{m}{2}".into()),
        ];
        let mut v = BTreeMap::new();
        v.insert("m".into(), 2.5);
        let h = blocks(&b, &v, &NoTex);
        assert!(h.starts_with("&lt;b&gt;a &amp; b&lt;/b&gt;<br>строка"));
        assert!(h.contains("<span class=\"q-var\">2,5</span>"));
        assert!(h.contains("<code class=\"q-tex-src\">\\frac{m}{2}</code>"));
        assert_eq!(tex_with_vals("x^@m + @mass", &v), "x^{2{,}5} + {2{,}5}ass");
    }

    #[test]
    fn graph_has_lines_and_breaks_at_asymptote() {
        let g = Graph { functions: vec!["1/x".into()], points: vec![[1.0, 1.0]], x: [-3.0, 3.0], y: Some([-5.0, 5.0]) };
        let s = graph_svg(&g, &BTreeMap::new());
        assert!(s.starts_with("<svg"));
        assert!(s.contains("<circle"));
        // Две ветви гиперболы — два начала линии.
        assert_eq!(s.matches(" M").count(), 2);
    }
}
