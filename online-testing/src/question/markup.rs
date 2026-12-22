//! Текст вопроса в редакторе — обычная строка с короткой разметкой:
//!
//! - `$\frac{a}{b}$` — формула LaTeX (из визуального редактора или вручную);
//! - `{m}` — значение параметра `m`, своё у каждого студента;
//! - `[img:12]` — картинка, загруженная в банк;
//! - `[graph: sin(x); x^2 | x=-5..5 | y=-2..2 | (1,2) (3,4)]` — график.
//!
//! `\$`, `\{`, `\[` дают сами знаки. Сервер хранит разобранные блоки, а
//! для правки собирает строку обратно.

use super::{Block, Graph};

pub fn parse(s: &str, params: &[String]) -> Result<Vec<Block>, &'static str> {
    let chars: Vec<char> = s.chars().collect();
    let mut out: Vec<Block> = Vec::new();
    let mut text = String::new();
    let flush = |text: &mut String, out: &mut Vec<Block>| {
        if !text.is_empty() {
            out.push(Block::Text(std::mem::take(text)));
        }
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && matches!(chars.get(i + 1), Some('$' | '{' | '[' | '\\')) {
            text.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if c == '$' {
            let end = chars[i + 1..].iter().position(|&x| x == '$').ok_or("q-err-tex-open")?;
            let tex: String = chars[i + 1..i + 1 + end].iter().collect();
            let tex = tex.trim().to_owned();
            if tex.is_empty() {
                return Err("q-err-tex-empty");
            }
            flush(&mut text, &mut out);
            out.push(Block::Tex(tex));
            i += end + 2;
            continue;
        }
        if c == '{'
            && let Some(end) = chars[i + 1..].iter().position(|&x| x == '}')
        {
            let name: String = chars[i + 1..i + 1 + end].iter().collect();
            if params.contains(&name) {
                flush(&mut text, &mut out);
                out.push(Block::Var(name));
                i += end + 2;
                continue;
            }
        }
        if c == '['
            && let Some(end) = chars[i + 1..].iter().position(|&x| x == ']')
        {
            let inner: String = chars[i + 1..i + 1 + end].iter().collect();
            if let Some(id) = inner.strip_prefix("img:") {
                let id = id.trim().parse::<i64>().map_err(|_| "q-err-img")?;
                flush(&mut text, &mut out);
                out.push(Block::Image(id));
                i += end + 2;
                continue;
            }
            if let Some(g) = inner.strip_prefix("graph:") {
                flush(&mut text, &mut out);
                out.push(Block::Graph(parse_graph(g)?));
                i += end + 2;
                continue;
            }
        }
        text.push(c);
        i += 1;
    }
    flush(&mut text, &mut out);
    Ok(out)
}

fn parse_range(s: &str) -> Option<[f64; 2]> {
    let (a, b) = s.split_once("..")?;
    let a = super::expr::parse(a.trim()).ok()?.eval(&Default::default())?;
    let b = super::expr::parse(b.trim()).ok()?.eval(&Default::default())?;
    (a.is_finite() && b.is_finite() && a < b).then_some([a, b])
}

fn parse_graph(s: &str) -> Result<Graph, &'static str> {
    let mut g = Graph {
        functions: Vec::new(),
        points: Vec::new(),
        x: [-5.0, 5.0],
        y: None,
    };
    for (n, part) in s.split('|').enumerate() {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some(r) = part.strip_prefix("x=") {
            g.x = parse_range(r).ok_or("q-err-graph-range")?;
        } else if let Some(r) = part.strip_prefix("y=") {
            g.y = Some(parse_range(r).ok_or("q-err-graph-range")?);
        } else if n > 0 && part.starts_with('(') {
            for p in part.split(')').map(|p| p.trim().trim_start_matches('(')).filter(|p| !p.is_empty()) {
                let (a, b) = p.split_once([';', ',']).ok_or("q-err-graph-point")?;
                let a: f64 = a.trim().replace(',', ".").parse().map_err(|_| "q-err-graph-point")?;
                let b: f64 = b.trim().replace(',', ".").parse().map_err(|_| "q-err-graph-point")?;
                g.points.push([a, b]);
            }
        } else if n == 0 {
            for f in part.split(';').map(str::trim).filter(|f| !f.is_empty()) {
                let e = super::expr::parse(f).map_err(|_| "q-err-graph-fn")?;
                let mut vars = Vec::new();
                e.vars(&mut vars);
                if vars.iter().any(|v| v != "x") {
                    return Err("q-err-graph-fn");
                }
                g.functions.push(f.to_owned());
            }
        } else {
            return Err("q-err-graph");
        }
    }
    if g.functions.is_empty() && g.points.is_empty() {
        return Err("q-err-graph");
    }
    if g.functions.len() > 5 || g.points.len() > 200 {
        return Err("q-err-graph");
    }
    Ok(g)
}

fn num(x: f64) -> String {
    let s = format!("{x}");
    s
}

/// Обратно в строку для поля редактора.
pub fn to_markup(blocks: &[Block]) -> String {
    let mut s = String::new();
    for b in blocks {
        match b {
            Block::Text(t) => {
                for c in t.chars() {
                    if matches!(c, '$' | '{' | '[' | '\\') {
                        s.push('\\');
                    }
                    s.push(c);
                }
            }
            Block::Tex(t) => {
                s.push('$');
                s.push_str(t);
                s.push('$');
            }
            Block::Var(v) => {
                s.push('{');
                s.push_str(v);
                s.push('}');
            }
            Block::Image(id) => s.push_str(&format!("[img:{id}]")),
            Block::Graph(g) => {
                s.push_str("[graph: ");
                s.push_str(&g.functions.join("; "));
                s.push_str(&format!(" | x={}..{}", num(g.x[0]), num(g.x[1])));
                if let Some(y) = g.y {
                    s.push_str(&format!(" | y={}..{}", num(y[0]), num(y[1])));
                }
                if !g.points.is_empty() {
                    s.push_str(" | ");
                    let pts: Vec<String> = g.points.iter().map(|p| format!("({}; {})", num(p[0]), num(p[1]))).collect();
                    s.push_str(&pts.join(" "));
                }
                s.push(']');
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let params = vec!["m".to_owned(), "v".to_owned()];
        let src = "Тело массой {m} кг движется со скоростью {v} м/с. Найдите $E_k=\\frac{mv^2}{2}$. Цена \\$5, скобки {x} и \\[1]. [img:7] [graph: sin(x); x^2 | x=-3..3 | y=-1..9 | (1; 2) (2; 4)]";
        let b = parse(src, &params).unwrap();
        assert!(b.contains(&Block::Var("m".into())));
        assert!(b.contains(&Block::Tex("E_k=\\frac{mv^2}{2}".into())));
        assert!(b.contains(&Block::Image(7)));
        let g = b.iter().find_map(|x| if let Block::Graph(g) = x { Some(g) } else { None }).unwrap();
        assert_eq!(g.functions, ["sin(x)", "x^2"]);
        assert_eq!(g.x, [-3.0, 3.0]);
        assert_eq!(g.points, [[1.0, 2.0], [2.0, 4.0]]);
        // {x} не параметр: остаётся текстом.
        assert!(b.iter().any(|x| matches!(x, Block::Text(t) if t.contains("скобки {x} и [1]"))));
        let again = parse(&to_markup(&b), &params).unwrap();
        assert_eq!(again, b);
    }

    #[test]
    fn errors() {
        assert_eq!(parse("$x", &[]), Err("q-err-tex-open"));
        assert_eq!(parse("$ $", &[]), Err("q-err-tex-empty"));
        assert_eq!(parse("[img:abc]", &[]), Err("q-err-img"));
        assert_eq!(parse("[graph: y+1]", &[]), Err("q-err-graph-fn"));
        assert_eq!(parse("[graph: x | x=5..1]", &[]), Err("q-err-graph-range"));
    }
}
