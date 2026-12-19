//! Выражения для параметров и проверки ответов: `m*v^2/2`, `sqrt(2)*sin(pi/4)`.
//!
//! Свой маленький разборщик вместо библиотеки: язык нужен крошечный, а
//! ошибки должны быть понятны преподавателю.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Num(f64),
    Var(String),
    Neg(Box<Expr>),
    Bin(Op, Box<Expr>, Box<Expr>),
    Call(Func, Box<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Func {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sqrt,
    Ln,
    Log10,
    Exp,
    Abs,
}

impl Func {
    fn parse(s: &str) -> Option<Func> {
        Some(match s {
            "sin" => Func::Sin,
            "cos" => Func::Cos,
            "tan" | "tg" => Func::Tan,
            "asin" | "arcsin" => Func::Asin,
            "acos" | "arccos" => Func::Acos,
            "atan" | "arctan" | "arctg" => Func::Atan,
            "sqrt" => Func::Sqrt,
            "ln" => Func::Ln,
            "lg" | "log" => Func::Log10,
            "exp" => Func::Exp,
            "abs" => Func::Abs,
            _ => return None,
        })
    }
    fn apply(self, x: f64) -> f64 {
        match self {
            Func::Sin => x.sin(),
            Func::Cos => x.cos(),
            Func::Tan => x.tan(),
            Func::Asin => x.asin(),
            Func::Acos => x.acos(),
            Func::Atan => x.atan(),
            Func::Sqrt => x.sqrt(),
            Func::Ln => x.ln(),
            Func::Log10 => x.log10(),
            Func::Exp => x.exp(),
            Func::Abs => x.abs(),
        }
    }
}

/// Ошибка разбора: ключ текста и позиция (в символах).
#[derive(Debug, PartialEq, Eq)]
pub struct ParseError {
    pub key: &'static str,
    pub pos: usize,
}

const MAX_LEN: usize = 500;
const MAX_DEPTH: usize = 40;

struct P<'a> {
    s: &'a [char],
    i: usize,
    depth: usize,
}

impl P<'_> {
    fn ws(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<char> {
        self.ws();
        self.s.get(self.i).copied()
    }
    fn err(&self, key: &'static str) -> ParseError {
        ParseError { key, pos: self.i }
    }
    fn expr(&mut self) -> Result<Expr, ParseError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.err("expr-err-deep"));
        }
        let mut a = self.term()?;
        while let Some(c @ ('+' | '-')) = self.peek() {
            self.i += 1;
            let b = self.term()?;
            a = Expr::Bin(if c == '+' { Op::Add } else { Op::Sub }, Box::new(a), Box::new(b));
        }
        self.depth -= 1;
        Ok(a)
    }
    fn term(&mut self) -> Result<Expr, ParseError> {
        let mut a = self.unary()?;
        loop {
            match self.peek() {
                Some(c @ ('*' | '/' | '·' | '×' | ':')) => {
                    self.i += 1;
                    let b = self.unary()?;
                    a = Expr::Bin(if c == '/' || c == ':' { Op::Div } else { Op::Mul }, Box::new(a), Box::new(b));
                }
                // Неявное умножение: `2x`, `2(x+1)`, `x y`.
                Some(c) if c.is_alphabetic() || c == '(' || c.is_ascii_digit() => {
                    let b = self.unary()?;
                    a = Expr::Bin(Op::Mul, Box::new(a), Box::new(b));
                }
                _ => return Ok(a),
            }
        }
    }
    fn unary(&mut self) -> Result<Expr, ParseError> {
        match self.peek() {
            Some('-' | '−') => {
                self.i += 1;
                Ok(Expr::Neg(Box::new(self.unary()?)))
            }
            Some('+') => {
                self.i += 1;
                self.unary()
            }
            _ => self.power(),
        }
    }
    fn power(&mut self) -> Result<Expr, ParseError> {
        let base = self.atom()?;
        if self.peek() == Some('^') {
            self.i += 1;
            // Степень правоассоциативна: 2^3^2 = 2^9.
            let e = self.unary()?;
            return Ok(Expr::Bin(Op::Pow, Box::new(base), Box::new(e)));
        }
        Ok(base)
    }
    fn atom(&mut self) -> Result<Expr, ParseError> {
        match self.peek() {
            Some('(') => {
                self.i += 1;
                let e = self.expr()?;
                if self.peek() != Some(')') {
                    return Err(self.err("expr-err-paren"));
                }
                self.i += 1;
                Ok(e)
            }
            Some(c) if c.is_ascii_digit() || c == '.' || c == ',' => {
                let start = self.i;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == '.' || *c == ',') {
                    self.i += 1;
                }
                // Экспонента: 1e-3, 2.5E4.
                if self.s.get(self.i).is_some_and(|c| *c == 'e' || *c == 'E')
                    && self.s.get(self.i + 1).is_some_and(|c| c.is_ascii_digit() || *c == '-' || *c == '+')
                {
                    self.i += 2;
                    while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit()) {
                        self.i += 1;
                    }
                }
                let t: String = self.s[start..self.i].iter().map(|c| if *c == ',' { '.' } else { *c }).collect();
                t.parse::<f64>()
                    .map(Expr::Num)
                    .map_err(|_| ParseError { key: "expr-err-number", pos: start })
            }
            Some(c) if c.is_alphabetic() || c == 'π' => {
                let start = self.i;
                while self.s.get(self.i).is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == 'π') {
                    self.i += 1;
                }
                let name: String = self.s[start..self.i].iter().collect();
                if let Some(f) = Func::parse(&name.to_lowercase()) {
                    let arg = if self.peek() == Some('(') { self.atom()? } else { self.power()? };
                    return Ok(Expr::Call(f, Box::new(arg)));
                }
                Ok(match name.as_str() {
                    "pi" | "π" => Expr::Num(std::f64::consts::PI),
                    "e" => Expr::Num(std::f64::consts::E),
                    _ => Expr::Var(name),
                })
            }
            Some(_) => Err(self.err("expr-err-char")),
            None => Err(self.err("expr-err-end")),
        }
    }
}

pub fn parse(s: &str) -> Result<Expr, ParseError> {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() > MAX_LEN {
        return Err(ParseError { key: "expr-err-long", pos: MAX_LEN });
    }
    let mut p = P { s: &chars, i: 0, depth: 0 };
    if p.peek().is_none() {
        return Err(p.err("expr-err-empty"));
    }
    let e = p.expr()?;
    if p.peek().is_some() {
        return Err(p.err("expr-err-char"));
    }
    Ok(e)
}

impl Expr {
    /// Значение при подстановке переменных. Неизвестная переменная — None.
    pub fn eval(&self, vars: &BTreeMap<String, f64>) -> Option<f64> {
        Some(match self {
            Expr::Num(x) => *x,
            Expr::Var(v) => *vars.get(v)?,
            Expr::Neg(a) => -a.eval(vars)?,
            Expr::Call(f, a) => f.apply(a.eval(vars)?),
            Expr::Bin(op, a, b) => {
                let (a, b) = (a.eval(vars)?, b.eval(vars)?);
                match op {
                    Op::Add => a + b,
                    Op::Sub => a - b,
                    Op::Mul => a * b,
                    Op::Div => a / b,
                    Op::Pow => a.powf(b),
                }
            }
        })
    }

    pub fn vars(&self, out: &mut Vec<String>) {
        match self {
            Expr::Var(v) if !out.contains(v) => out.push(v.clone()),
            Expr::Var(_) | Expr::Num(_) => {}
            Expr::Neg(a) | Expr::Call(_, a) => a.vars(out),
            Expr::Bin(_, a, b) => {
                a.vars(out);
                b.vars(out);
            }
        }
    }
}

impl Expr {
    /// Запись в LaTeX для предпросмотра ответа студента.
    pub fn to_tex(&self) -> String {
        self.tex(0)
    }

    fn prec(&self) -> u8 {
        match self {
            Expr::Bin(Op::Add | Op::Sub, ..) => 1,
            Expr::Bin(Op::Mul | Op::Div, ..) => 2,
            Expr::Neg(_) => 3,
            Expr::Bin(Op::Pow, ..) => 4,
            _ => 5,
        }
    }

    fn tex(&self, min: u8) -> String {
        let s = match self {
            Expr::Num(x) => {
                if (*x - std::f64::consts::PI).abs() < 1e-15 {
                    "\\pi".to_owned()
                } else if (*x - std::f64::consts::E).abs() < 1e-15 {
                    "e".to_owned()
                } else {
                    super::fmt_num(*x).replace(',', "{,}")
                }
            }
            Expr::Var(v) if v.chars().count() > 1 => format!("\\mathit{{{v}}}"),
            Expr::Var(v) => v.clone(),
            Expr::Neg(a) => format!("-{}", a.tex(3)),
            Expr::Call(f, a) => {
                let arg = a.tex(0);
                match f {
                    Func::Sqrt => format!("\\sqrt{{{arg}}}"),
                    Func::Abs => format!("\\left|{arg}\\right|"),
                    Func::Exp => format!("e^{{{arg}}}"),
                    _ => {
                        let name = match f {
                            Func::Sin => "\\sin",
                            Func::Cos => "\\cos",
                            Func::Tan => "\\operatorname{tg}",
                            Func::Asin => "\\arcsin",
                            Func::Acos => "\\arccos",
                            Func::Atan => "\\operatorname{arctg}",
                            Func::Ln => "\\ln",
                            _ => "\\lg",
                        };
                        format!("{name}\\left({arg}\\right)")
                    }
                }
            }
            Expr::Bin(Op::Div, a, b) => format!("\\frac{{{}}}{{{}}}", a.tex(0), b.tex(0)),
            Expr::Bin(Op::Pow, a, b) => format!("{{{}}}^{{{}}}", a.tex(5), b.tex(0)),
            Expr::Bin(op, a, b) => {
                let p = self.prec();
                let sign = match op {
                    Op::Add => " + ",
                    Op::Sub => " - ",
                    _ => " \\cdot ",
                };
                format!("{}{sign}{}", a.tex(p), b.tex(p + 1))
            }
        };
        if self.prec() < min { format!("\\left({s}\\right)") } else { s }
    }
}

/// Совпадение двух чисел с допуском: абсолютным или в долях (0,01 = 1 %).
pub fn close(got: f64, want: f64, tol_abs: f64, tol_rel: f64) -> bool {
    if !got.is_finite() || !want.is_finite() {
        return false;
    }
    let d = (got - want).abs();
    d <= tol_abs.max(0.0) || d <= tol_rel.max(0.0) * want.abs() || d <= 1e-9 * want.abs().max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(s: &str, vars: &[(&str, f64)]) -> f64 {
        let m: BTreeMap<String, f64> = vars.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        parse(s).unwrap().eval(&m).unwrap()
    }

    #[test]
    fn arithmetic() {
        assert_eq!(ev("1 + 2*3", &[]), 7.0);
        assert_eq!(ev("2^3^2", &[]), 512.0);
        assert_eq!(ev("-2^2", &[]), -4.0);
        assert_eq!(ev("m*v^2/2", &[("m", 2.0), ("v", 3.0)]), 9.0);
        assert_eq!(ev("2x + 3(x-1)", &[("x", 2.0)]), 7.0);
        assert_eq!(ev("1,5 * 2", &[]), 3.0);
        assert_eq!(ev("1e-3*1000", &[]), 1.0);
        assert!((ev("sqrt(2)*sin(pi/4)", &[]) - 1.0).abs() < 1e-12);
        assert!((ev("ln e + lg 100", &[]) - 3.0).abs() < 1e-12);
        assert!((ev("arctg 1 * 4", &[]) - std::f64::consts::PI).abs() < 1e-12);
    }

    #[test]
    fn errors() {
        assert_eq!(parse("").unwrap_err().key, "expr-err-empty");
        assert_eq!(parse("(1+2").unwrap_err().key, "expr-err-paren");
        assert_eq!(parse("1 + ").unwrap_err().key, "expr-err-end");
        assert_eq!(parse("2 # 3").unwrap_err().key, "expr-err-char");
        assert_eq!(parse(&"(".repeat(100)).unwrap_err().key, "expr-err-deep");
        assert!(parse("x").unwrap().eval(&BTreeMap::new()).is_none());
    }

    #[test]
    fn variables_and_tolerance() {
        let mut v = Vec::new();
        parse("a*x^2 + b*x + sin(c)").unwrap().vars(&mut v);
        assert_eq!(v, ["a", "x", "b", "c"]);
        assert!(close(100.4, 100.0, 0.5, 0.0));
        assert!(!close(101.0, 100.0, 0.5, 0.0));
        assert!(close(101.0, 100.0, 0.0, 0.01));
        assert!(!close(f64::NAN, 1.0, 1.0, 1.0));
    }
}
