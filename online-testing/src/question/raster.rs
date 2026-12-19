//! Картинка вопроса для студента (01-tz.md, 5.4, п. 4): текст, формулы,
//! графики и варианты собираются в один SVG, растеризуются на сервере
//! (resvg), сверху водяной знак, линии-помехи и шум. В браузер уходит
//! только JPEG: ни текста, ни чисел, ни ключей.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::{Arc, OnceLock};

use resvg::{tiny_skia, usvg};

use super::render::{TexRender, esc, graph_svg, tex_with_vals};
use super::{Block, Rng, fmt_num};

static FONT_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Nunito-Regular.ttf");
static FONT_BOLD: &[u8] = include_bytes!("../../assets/fonts/Nunito-Bold.ttf");

const INK: &str = "#2B2A33";
const ACCENT: &str = "#21487F";
const BG: &str = "#FFFEFA";

/// Ширина раскладки в CSS-пикселях: телефон или компьютер. Растр вдвое плотнее.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    Narrow,
    Wide,
}

impl Width {
    pub fn parse(s: &str) -> Width {
        if s == "n" { Width::Narrow } else { Width::Wide }
    }
    pub fn code(self) -> &'static str {
        match self {
            Width::Narrow => "n",
            Width::Wide => "w",
        }
    }
    fn css(self) -> f64 {
        match self {
            Width::Narrow => 360.0,
            Width::Wide => 760.0,
        }
    }
    fn font(self) -> f64 {
        match self {
            Width::Narrow => 16.0,
            Width::Wide => 18.0,
        }
    }
}

const SCALE: f32 = 2.0;
const PAD: f64 = 16.0;

/// Список под условием: варианты, левая и правая часть соответствия.
pub struct List<'a> {
    pub heading: Option<String>,
    pub items: Vec<(String, &'a [Block])>,
}

pub struct Sheet<'a> {
    pub stem: &'a [Block],
    pub lists: Vec<List<'a>>,
}

/// Картинка из банка: байты и размер в пикселях.
pub struct MediaImage {
    pub mime: &'static str,
    pub data: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

pub struct Mark<'a> {
    /// ФИО, номер попытки, дата.
    pub text: &'a str,
    pub seed: u64,
}

struct Metrics {
    face_r: ttf_parser::Face<'static>,
    face_b: ttf_parser::Face<'static>,
}

fn metrics() -> &'static Metrics {
    static M: OnceLock<Metrics> = OnceLock::new();
    M.get_or_init(|| Metrics {
        face_r: ttf_parser::Face::parse(FONT_REGULAR, 0).expect("Nunito Regular"),
        face_b: ttf_parser::Face::parse(FONT_BOLD, 0).expect("Nunito Bold"),
    })
}

fn text_width(s: &str, size: f64, bold: bool) -> f64 {
    let m = metrics();
    let f = if bold { &m.face_b } else { &m.face_r };
    let upem = f.units_per_em() as f64;
    s.chars()
        .map(|c| {
            f.glyph_index(c)
                .and_then(|g| f.glyph_hor_advance(g))
                .map(|a| a as f64 / upem)
                .unwrap_or(0.55)
        })
        .sum::<f64>()
        * size
}

fn fontdb() -> Arc<usvg::fontdb::Database> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_font_data(FONT_REGULAR.to_vec());
        db.load_font_data(FONT_BOLD.to_vec());
        db.set_sans_serif_family("Nunito");
        Arc::new(db)
    })
    .clone()
}

enum Inline {
    Word { text: String, bold: bool, color: &'static str, w: f64 },
    Space(f64),
    Tex { svg: String, w: f64, h: f64, depth: f64 },
    Break,
}

enum Item {
    Inline(Inline),
    /// Блок на всю строку: картинка или график, уже в SVG, со своим размером.
    Block { svg: String, w: f64, h: f64 },
}

fn attr<'a>(svg: &'a str, name: &str) -> Option<&'a str> {
    let head = &svg[..svg.find('>')?];
    let i = head.find(&format!(" {name}=\""))? + name.len() + 3;
    let rest = &head[i..];
    Some(&rest[..rest.find('"')?])
}

/// Подставляет координаты и размер во внешний `<svg>` формулы или графика.
fn place(svg: &str, x: f64, y: f64, w: f64, h: f64) -> String {
    let Some(end) = svg.find('>') else { return String::new() };
    let mut head = svg[..end].to_owned();
    for a in ["width", "height", "x", "y", "class", "role", "focusable"] {
        if let Some(i) = head.find(&format!(" {a}=\"")) {
            let j = head[i + a.len() + 3..].find('"').map(|j| i + a.len() + 4 + j).unwrap_or(head.len());
            head.replace_range(i..j, "");
        }
    }
    format!(
        "{head} x=\"{x:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" color=\"{INK}\"{}",
        &svg[end..]
    )
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for k in 0..4 {
            if k <= c.len() {
                o.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                o.push('=');
            }
        }
    }
    o
}

struct Ctx<'a> {
    vals: &'a BTreeMap<String, f64>,
    tex: &'a dyn TexRender,
    media: &'a dyn Fn(i64) -> Option<MediaImage>,
    size: f64,
    max_w: f64,
}

fn items(blocks: &[Block], c: &Ctx<'_>) -> Vec<Item> {
    let mut out = Vec::new();
    let ex = c.size * 0.45;
    let word = |out: &mut Vec<Item>, text: &str, bold: bool, color: &'static str| {
        out.push(Item::Inline(Inline::Word { w: text_width(text, c.size, bold), text: text.to_owned(), bold, color }));
    };
    for b in blocks {
        match b {
            Block::Text(t) => {
                for (li, line) in t.split('\n').enumerate() {
                    if li > 0 {
                        out.push(Item::Inline(Inline::Break));
                    }
                    let mut cur = String::new();
                    for ch in line.chars() {
                        if ch.is_whitespace() {
                            if !cur.is_empty() {
                                word(&mut out, &cur, false, INK);
                                cur.clear();
                            }
                            out.push(Item::Inline(Inline::Space(text_width(" ", c.size, false))));
                        } else {
                            cur.push(ch);
                        }
                    }
                    if !cur.is_empty() {
                        word(&mut out, &cur, false, INK);
                    }
                }
            }
            Block::Var(v) => {
                let shown = c.vals.get(v).map(|x| fmt_num(*x)).unwrap_or_else(|| v.clone());
                word(&mut out, &shown, true, ACCENT);
            }
            Block::Tex(t) => {
                let src = tex_with_vals(t, c.vals);
                let svg = c.tex.svg(&src, false);
                let parsed = svg.as_deref().and_then(|s| {
                    let w = attr(s, "width")?.trim_end_matches("ex").parse::<f64>().ok()?;
                    let h = attr(s, "height")?.trim_end_matches("ex").parse::<f64>().ok()?;
                    let depth = attr(s, "class")
                        .and_then(|c| c.strip_prefix("va-"))
                        .and_then(|v| v.parse::<f64>().ok())
                        .unwrap_or(0.0)
                        / 10.0;
                    Some((w * ex, h * ex, depth * ex))
                });
                match (svg, parsed) {
                    (Some(svg), Some((mut w, mut h, mut depth))) => {
                        // Слишком широкая формула ужимается до строки.
                        if w > c.max_w {
                            let k = c.max_w / w;
                            (w, h, depth) = (w * k, h * k, depth * k);
                        }
                        out.push(Item::Inline(Inline::Tex { svg, w, h, depth }));
                    }
                    _ => word(&mut out, &src, false, INK),
                }
            }
            Block::Image(id) => {
                if let Some(img) = (c.media)(*id) {
                    let k = (c.max_w / img.w as f64).min(1.0);
                    let (w, h) = (img.w as f64 * k, img.h as f64 * k);
                    let svg = format!(
                        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 {w:.2} {h:.2}\"><image width=\"{w:.2}\" height=\"{h:.2}\" xlink:href=\"data:{};base64,{}\"/></svg>",
                        img.mime,
                        base64(&img.data)
                    );
                    out.push(Item::Block { svg, w, h });
                }
            }
            Block::Graph(g) => {
                let w = c.max_w.min(480.0);
                out.push(Item::Block { svg: graph_svg(g, c.vals), w, h: w * 320.0 / 480.0 });
            }
        }
    }
    out
}

/// Раскладывает элементы по строкам начиная с `y`, дописывает SVG в `o`.
/// Возвращает новую высоту.
fn flow(o: &mut String, its: Vec<Item>, x0: f64, max_w: f64, mut y: f64, size: f64) -> f64 {
    let lead = size * 1.55;
    let mut line: Vec<(f64, Inline)> = Vec::new();
    let mut x = 0.0;
    let flush = |o: &mut String, line: &mut Vec<(f64, Inline)>, y: &mut f64| {
        // Высота строки: обычная или по самой высокой формуле.
        let mut asc = size * 1.0;
        let mut desc = lead - asc;
        for (_, it) in line.iter() {
            if let Inline::Tex { h, depth, .. } = it {
                asc = asc.max(h - depth + 3.0);
                desc = desc.max(depth + 5.0);
            }
        }
        let base = *y + asc;
        for (lx, it) in line.drain(..) {
            match it {
                Inline::Word { text, bold, color, .. } => {
                    let _ = write!(
                        o,
                        "<text x=\"{:.2}\" y=\"{base:.2}\" font-family=\"Nunito\" font-size=\"{size}\"{} fill=\"{color}\">{}</text>",
                        x0 + lx,
                        if bold { " font-weight=\"700\"" } else { "" },
                        esc(&text)
                    );
                }
                Inline::Tex { svg, w, h, depth } => o.push_str(&place(&svg, x0 + lx, base - h + depth, w, h)),
                Inline::Space(_) | Inline::Break => {}
            }
        }
        *y = base + desc;
    };
    for it in its {
        match it {
            Item::Block { svg, w, h } => {
                if !line.is_empty() {
                    flush(o, &mut line, &mut y);
                }
                y += 6.0;
                o.push_str(&place(&svg, x0, y, w, h));
                y += h + 6.0;
                x = 0.0;
            }
            Item::Inline(Inline::Break) => {
                if line.is_empty() {
                    y += lead;
                } else {
                    flush(o, &mut line, &mut y);
                }
                x = 0.0;
            }
            Item::Inline(Inline::Space(w)) => {
                if x > 0.0 {
                    x += w;
                }
            }
            Item::Inline(i) => {
                let w = match &i {
                    Inline::Word { w, .. } | Inline::Tex { w, .. } => *w,
                    _ => 0.0,
                };
                if x > 0.0 && x + w > max_w {
                    flush(o, &mut line, &mut y);
                    x = 0.0;
                }
                line.push((x, i));
                x += w;
            }
        }
    }
    if !line.is_empty() {
        flush(o, &mut line, &mut y);
    }
    y
}

/// Собирает SVG листа. Отдельно от растеризации, чтобы проверять в тестах.
pub fn sheet_svg(
    s: &Sheet<'_>,
    vals: &BTreeMap<String, f64>,
    tex: &dyn TexRender,
    media: &dyn Fn(i64) -> Option<MediaImage>,
    width: Width,
) -> (String, f64, f64) {
    let size = width.font();
    let w = width.css();
    let inner = w - 2.0 * PAD;
    let c = Ctx { vals, tex, media, size, max_w: inner };
    let mut body = String::new();
    let mut y = flow(&mut body, items(s.stem, &c), PAD, inner, PAD, size);
    for list in &s.lists {
        y += size * 0.6;
        if let Some(hd) = &list.heading {
            let _ = write!(
                body,
                "<text x=\"{PAD}\" y=\"{:.2}\" font-family=\"Nunito\" font-size=\"{}\" fill=\"#5F5C68\">{}</text>",
                y + size * 0.9,
                size * 0.85,
                esc(hd)
            );
            y += size * 1.4;
        }
        for (label, blocks) in &list.items {
            let lw = text_width(label, size, true) + size * 0.6;
            let lw = lw.max(size * 1.9);
            let top = y;
            let _ = write!(
                body,
                "<text x=\"{PAD}\" y=\"{:.2}\" font-family=\"Nunito\" font-size=\"{size}\" font-weight=\"700\" fill=\"{ACCENT}\">{}</text>",
                top + size,
                esc(label)
            );
            let c2 = Ctx { max_w: inner - lw, ..c };
            y = flow(&mut body, items(blocks, &c2), PAD + lw, inner - lw, top, size).max(top + size * 1.55);
            y += size * 0.35;
        }
    }
    let h = (y + PAD).ceil();
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><rect width=\"{w}\" height=\"{h}\" fill=\"{BG}\"/>{body}"
    );
    (svg, w, h)
}

fn overlay(svg: &mut String, w: f64, h: f64, mark: &Mark<'_>) {
    let mut rng = Rng::new(mark.seed);
    // Линии-помехи: тонкие кривые через весь лист, мешают распознаванию с фото.
    for _ in 0..7 {
        let (y0, y1) = (rng.f64() * h, rng.f64() * h);
        let (c1, c2) = (rng.f64() * h, rng.f64() * h);
        let _ = write!(
            svg,
            "<path d=\"M -10 {y0:.1} C {:.1} {c1:.1} {:.1} {c2:.1} {:.1} {y1:.1}\" stroke=\"{INK}\" stroke-opacity=\"0.09\" stroke-width=\"0.8\" fill=\"none\"/>",
            w * 0.33,
            w * 0.66,
            w + 10.0
        );
    }
    // Водяной знак наискосок, повторяется по всему листу.
    let fs = 13.0;
    let step_x = text_width(mark.text, fs, false) + 60.0;
    let step_y = 70.0;
    let _ = write!(svg, "<g transform=\"rotate(-18 {:.1} {:.1})\" fill=\"{INK}\" fill-opacity=\"0.075\" font-family=\"Nunito\" font-size=\"{fs}\">", w / 2.0, h / 2.0);
    let mut row = 0;
    let mut yy = -h * 0.5;
    while yy < h * 1.5 {
        let mut xx = -w * 0.6 + (row % 2) as f64 * step_x / 2.0;
        while xx < w * 1.4 {
            let _ = write!(svg, "<text x=\"{xx:.1}\" y=\"{yy:.1}\">{}</text>", esc(mark.text));
            xx += step_x;
        }
        yy += step_y;
        row += 1;
    }
    svg.push_str("</g>");
}

/// Готовая картинка вопроса в JPEG.
pub fn render_jpeg(
    s: &Sheet<'_>,
    vals: &BTreeMap<String, f64>,
    tex: &dyn TexRender,
    media: &dyn Fn(i64) -> Option<MediaImage>,
    width: Width,
    mark: &Mark<'_>,
) -> Result<Vec<u8>, String> {
    let (mut svg, w, h) = sheet_svg(s, vals, tex, media, width);
    overlay(&mut svg, w, h, mark);
    svg.push_str("</svg>");
    let opt = usvg::Options { font_family: "Nunito".into(), ..usvg::Options::default() };
    let fonts = usvg::FontdbResolver::new(fontdb);
    let resolvers = usvg::Resolvers { font: &fonts, ..usvg::Resolvers::default() };
    let tree = usvg::Tree::from_str(&svg, &opt, &resolvers).map_err(|e| format!("svg: {e}"))?;
    let (pw, ph) = ((w * SCALE as f64).ceil() as u32, (h * SCALE as f64).ceil() as u32);
    if ph > 12_000 {
        return Err("вопрос слишком длинный для картинки".into());
    }
    let mut pix = tiny_skia::Pixmap::new(pw, ph).ok_or("pixmap")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(SCALE, SCALE), &mut pix.as_mut());
    // Шум: небольшой разброс яркости по пикселям, глазу почти не виден.
    let mut rng = Rng::new(mark.seed.rotate_left(17));
    let mut rgb = Vec::with_capacity((pw * ph * 3) as usize);
    for px in pix.data().chunks_exact(4) {
        let r = rng.next_u64();
        for (k, c) in px[..3].iter().enumerate() {
            let n = ((r >> (k * 8)) & 0xFF) as i32 % 15 - 7;
            rgb.push((*c as i32 + n).clamp(0, 255) as u8);
        }
    }
    let mut out = Vec::new();
    let enc = jpeg_encoder::Encoder::new(&mut out, 82);
    enc.encode(&rgb, pw as u16, ph as u16, jpeg_encoder::ColorType::Rgb).map_err(|e| format!("jpeg: {e}"))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::question::markup;
    use crate::question::render::NoTex;

    #[test]
    fn base64_matches_reference() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn sheet_wraps_and_renders() {
        let stem = markup::parse(
            "Тело массой {m} кг лежит на столе. Найдите силу тяжести, если ускорение свободного падения равно 9,8 м/с².",
            &["m".to_owned()],
        )
        .unwrap();
        let a = markup::parse("ответ $x$", &[]).unwrap();
        let s = Sheet { stem: &stem, lists: vec![List { heading: None, items: vec![("A".into(), &a), ("B".into(), &a)] }] };
        let vals = BTreeMap::from([("m".to_owned(), 3.0)]);
        let none = |_| None;
        let (svg, _, h_narrow) = sheet_svg(&s, &vals, &NoTex, &none, Width::Narrow);
        let (_, _, h_wide) = sheet_svg(&s, &vals, &NoTex, &none, Width::Wide);
        assert!(h_narrow > h_wide, "узкий лист выше: {h_narrow} {h_wide}");
        assert!(svg.contains(">3</text>"), "значение параметра подставлено");
        assert!(!svg.contains("{m}"));
        let g = markup::parse("{m} [graph: x^2; 1/x | x=-2..2] $\\frac{1}{2}$", &["m".to_owned()]).unwrap();
        let s = Sheet { stem: &g, ..s };
        let jpg = render_jpeg(&s, &vals, &NoTex, &none, Width::Wide, &Mark { text: "Иванов И. · попытка 1", seed: 7 }).unwrap();
        assert_eq!(&jpg[..3], &[0xFF, 0xD8, 0xFF]);
        if let Ok(p) = std::env::var("RASTER_OUT") {
            std::fs::write(p, &jpg).unwrap();
        }
    }

    /// С настоящим MathJax, если он установлен. Картинку можно сохранить: RASTER_OUT2=файл.jpg.
    #[test]
    fn renders_formulas_with_mathjax() {
        let Some(script) = crate::mathjax::MathJax::locate() else { return };
        let mj = crate::mathjax::MathJax::new(script);
        let stem = markup::parse(
            "Найдите производную функции $f(x) = \\frac{x^2 + @a}{\\sqrt{x}}$ в точке $x_0 = {a}$. \
             Ответ округлите до сотых.\n[graph: x^2/4; 1/x | x=-4..4 | y=-3..4 | (2; 1)]",
            &["a".to_owned()],
        )
        .unwrap();
        let o: Vec<Vec<Block>> = ["$\\tg x$", "$\\cos x$", "$-\\sin^2 x + \\int_0^1 t\\,dt$", "Нет верного ответа"]
            .iter()
            .map(|t| markup::parse(t, &[]).unwrap())
            .collect();
        let items = o.iter().enumerate().map(|(i, b)| (((b'A' + i as u8) as char).to_string(), b.as_slice())).collect();
        let s = Sheet { stem: &stem, lists: vec![List { heading: None, items }] };
        let vals = BTreeMap::from([("a".to_owned(), 4.0)]);
        for w in [Width::Wide, Width::Narrow] {
            let t = std::time::Instant::now();
            let jpg = render_jpeg(&s, &vals, &mj, &|_| None, w, &Mark { text: "Каримов Азиз · попытка 2 · 19.12.2026", seed: 3 }).unwrap();
            eprintln!("{:?}: {} КБ, {:?}", w, jpg.len() / 1024, t.elapsed());
            if let Ok(p) = std::env::var(if w == Width::Wide { "RASTER_OUT2" } else { "RASTER_OUT3" }) {
                std::fs::write(p, &jpg).unwrap();
            }
        }
    }
}
