//! Вопрос: содержимое из блоков, параметры, эталон ответа (01-tz.md, 5.2;
//! 02-db-schema.md, «Банк вопросов»). В базе хранится JSON этих структур,
//! при чтении лишние поля отклоняются.

pub mod expr;
pub mod markup;
pub mod raster;
pub mod render;

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", content = "v", rename_all = "snake_case")]
pub enum Block {
    Text(String),
    /// Формула LaTeX.
    Tex(String),
    /// Значение параметра.
    Var(String),
    /// Картинка из таблицы media.
    Image(i64),
    Graph(Graph),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    #[serde(default)]
    pub functions: Vec<String>,
    #[serde(default)]
    pub points: Vec<[f64; 2]>,
    pub x: [f64; 2],
    #[serde(default)]
    pub y: Option<[f64; 2]>,
}

/// Вариант ответа, элемент порядка или половина пары соответствия.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub id: String,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    pub stem: Vec<Block>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Choice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left: Vec<Choice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub right: Vec<Choice>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Single,
    Multiple,
    Number,
    Formula,
    ShortText,
    Matching,
    Ordering,
    Open,
}

impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Single,
        Kind::Multiple,
        Kind::Number,
        Kind::Formula,
        Kind::ShortText,
        Kind::Matching,
        Kind::Ordering,
        Kind::Open,
    ];
    pub fn code(self) -> &'static str {
        match self {
            Kind::Single => "single",
            Kind::Multiple => "multiple",
            Kind::Number => "number",
            Kind::Formula => "formula",
            Kind::ShortText => "short_text",
            Kind::Matching => "matching",
            Kind::Ordering => "ordering",
            Kind::Open => "open",
        }
    }
    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.iter().copied().find(|k| k.code() == s)
    }
    pub fn has_options(self) -> bool {
        matches!(self, Kind::Single | Kind::Multiple | Kind::Ordering)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Key {
    Single {
        correct: String,
    },
    Multiple {
        correct: Vec<String>,
    },
    /// Правильное число — выражение от параметров (или просто число).
    Number {
        expr: String,
        #[serde(default)]
        tol_abs: f64,
        #[serde(default)]
        tol_rel: f64,
    },
    /// Эталонная формула; сравнивается подстановкой значений переменных.
    Formula {
        expr: String,
        vars: Vec<String>,
    },
    ShortText {
        accepted: Vec<String>,
    },
    /// Пары «id слева — id справа». Лишние элементы справа — отвлекающие.
    Matching {
        pairs: Vec<(String, String)>,
    },
    /// Правильный порядок id.
    Ordering {
        order: Vec<String>,
    },
    Open {
        #[serde(default)]
        criteria: String,
    },
}

impl Key {
    pub fn kind(&self) -> Kind {
        match self {
            Key::Single { .. } => Kind::Single,
            Key::Multiple { .. } => Kind::Multiple,
            Key::Number { .. } => Kind::Number,
            Key::Formula { .. } => Kind::Formula,
            Key::ShortText { .. } => Kind::ShortText,
            Key::Matching { .. } => Kind::Matching,
            Key::Ordering { .. } => Kind::Ordering,
            Key::Open { .. } => Kind::Open,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Param {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

pub type Params = BTreeMap<String, Param>;

#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub body: Body,
    pub params: Params,
    pub key: Key,
    pub points: f64,
    pub partial: bool,
    pub allow_photo: bool,
}

pub const MAX_PARAMS: usize = 10;
pub const MAX_OPTIONS: usize = 20;
const MAX_TEXT: usize = 20_000;

pub fn valid_param_name(s: &str) -> bool {
    let mut it = s.chars();
    it.next().is_some_and(|c| c.is_ascii_alphabetic())
        && it.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && s.len() <= 16
        && !matches!(s, "pi" | "e" | "x")
}

fn blocks_text_len(b: &[Block]) -> usize {
    b.iter()
        .map(|x| match x {
            Block::Text(t) | Block::Tex(t) | Block::Var(t) => t.len(),
            Block::Image(_) => 8,
            Block::Graph(g) => g.functions.iter().map(|f| f.len()).sum::<usize>() + g.points.len() * 16,
        })
        .sum()
}

fn blocks_empty(b: &[Block]) -> bool {
    b.iter().all(|x| matches!(x, Block::Text(t) if t.trim().is_empty()))
}

/// Переменные в блоках должны быть параметрами вопроса.
fn check_vars(b: &[Block], params: &Params) -> Result<(), &'static str> {
    for x in b {
        if let Block::Var(v) = x
            && !params.contains_key(v)
        {
            return Err("q-err-var");
        }
    }
    Ok(())
}

fn ids_unique(c: &[Choice]) -> bool {
    let mut seen = HashSet::new();
    c.iter().all(|x| !x.id.is_empty() && x.id.len() <= 8 && seen.insert(x.id.as_str()))
}

impl Question {
    /// Все проверки, кроме существования картинок (это делает обработчик по базе).
    /// Ошибка — ключ текста для преподавателя.
    pub fn validate(&self) -> Result<(), &'static str> {
        let b = &self.body;
        if blocks_empty(&b.stem) {
            return Err("q-err-stem");
        }
        let total: usize = blocks_text_len(&b.stem)
            + [&b.options, &b.left, &b.right]
                .iter()
                .flat_map(|v| v.iter())
                .map(|c| blocks_text_len(&c.blocks))
                .sum::<usize>();
        if total > MAX_TEXT {
            return Err("q-err-too-long");
        }
        if !(self.points > 0.0 && self.points <= 100.0) {
            return Err("q-err-points");
        }
        if self.params.len() > MAX_PARAMS {
            return Err("q-err-params-many");
        }
        for (name, p) in &self.params {
            if !valid_param_name(name) {
                return Err("q-err-param-name");
            }
            let ok = p.min.is_finite()
                && p.max.is_finite()
                && p.step.is_finite()
                && p.step > 0.0
                && p.min <= p.max
                && (p.max - p.min) / p.step <= 100_000.0;
            if !ok {
                return Err("q-err-param-range");
            }
        }
        check_vars(&b.stem, &self.params)?;
        for c in b.options.iter().chain(&b.left).chain(&b.right) {
            check_vars(&c.blocks, &self.params)?;
            if blocks_empty(&c.blocks) {
                return Err("q-err-option-empty");
            }
        }
        if [&b.options, &b.left, &b.right].iter().any(|v| v.len() > MAX_OPTIONS) {
            return Err("q-err-options-many");
        }
        let ids = |v: &[Choice]| v.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
        let kind = self.key.kind();
        if !kind.has_options() && !b.options.is_empty() {
            return Err("q-err-shape");
        }
        if kind != Kind::Matching && (!b.left.is_empty() || !b.right.is_empty()) {
            return Err("q-err-shape");
        }
        if kind.has_options() && (b.options.len() < 2 || !ids_unique(&b.options)) {
            return Err("q-err-options-few");
        }
        match &self.key {
            Key::Single { correct } => {
                if !ids(&b.options).contains(correct) {
                    return Err("q-err-correct");
                }
            }
            Key::Multiple { correct } => {
                let all = ids(&b.options);
                let set: HashSet<&String> = correct.iter().collect();
                if correct.is_empty() || set.len() != correct.len() || !correct.iter().all(|c| all.contains(c)) {
                    return Err("q-err-correct");
                }
            }
            Key::Ordering { order } => {
                let mut a = order.clone();
                let mut b2 = ids(&b.options);
                a.sort();
                b2.sort();
                if a != b2 {
                    return Err("q-err-correct");
                }
            }
            Key::Matching { pairs } => {
                if b.left.len() < 2 || b.right.len() < b.left.len() || !ids_unique(&b.left) || !ids_unique(&b.right) {
                    return Err("q-err-pairs");
                }
                let l = ids(&b.left);
                let r = ids(&b.right);
                let ls: HashSet<&String> = pairs.iter().map(|p| &p.0).collect();
                let rs: HashSet<&String> = pairs.iter().map(|p| &p.1).collect();
                if pairs.len() != l.len()
                    || ls.len() != pairs.len()
                    || rs.len() != pairs.len()
                    || !pairs.iter().all(|p| l.contains(&p.0) && r.contains(&p.1))
                {
                    return Err("q-err-pairs");
                }
            }
            Key::Number { expr, tol_abs, tol_rel } => {
                if !(tol_abs.is_finite() && *tol_abs >= 0.0 && tol_rel.is_finite() && (0.0..=1.0).contains(tol_rel)) {
                    return Err("q-err-tolerance");
                }
                let e = expr::parse(expr).map_err(|e| e.key)?;
                let mut vars = Vec::new();
                e.vars(&mut vars);
                if vars.iter().any(|v| !self.params.contains_key(v)) {
                    return Err("q-err-answer-var");
                }
                // Ответ должен считаться хотя бы на краях диапазонов.
                for corner in [false, true] {
                    let vals: BTreeMap<String, f64> = self
                        .params
                        .iter()
                        .map(|(k, p)| (k.clone(), if corner { p.max } else { p.min }))
                        .collect();
                    if !e.eval(&vals).is_some_and(f64::is_finite) {
                        return Err("q-err-answer-nan");
                    }
                }
            }
            Key::Formula { expr, vars } => {
                if vars.is_empty() || vars.len() > 5 || !vars.iter().all(|v| v.len() <= 16 && v.chars().all(|c| c.is_alphabetic())) {
                    return Err("q-err-formula-vars");
                }
                let e = expr::parse(expr).map_err(|e| e.key)?;
                let mut used = Vec::new();
                e.vars(&mut used);
                if used.iter().any(|v| !vars.contains(v) && !self.params.contains_key(v)) {
                    return Err("q-err-answer-var");
                }
            }
            Key::ShortText { accepted } => {
                if accepted.iter().all(|a| a.trim().is_empty()) || accepted.len() > 20 || accepted.iter().any(|a| a.len() > 200) {
                    return Err("q-err-accepted");
                }
            }
            Key::Open { criteria } => {
                if criteria.len() > 4000 {
                    return Err("q-err-too-long");
                }
            }
        }
        if self.allow_photo && kind != Kind::Open {
            return Err("q-err-shape");
        }
        if self.partial && !matches!(kind, Kind::Multiple | Kind::Matching | Kind::Ordering) {
            return Err("q-err-shape");
        }
        Ok(())
    }

    /// Номера картинок, на которые ссылается вопрос.
    pub fn media_ids(&self) -> Vec<i64> {
        let b = &self.body;
        b.stem
            .iter()
            .chain(b.options.iter().chain(&b.left).chain(&b.right).flat_map(|c| c.blocks.iter()))
            .filter_map(|x| if let Block::Image(id) = x { Some(*id) } else { None })
            .collect()
    }
}

/// Значения параметров для одной попытки или предпросмотра. `seed` даёт
/// одинаковые числа при повторе (одна и та же попытка — те же числа).
pub fn sample_params(params: &Params, seed: u64) -> BTreeMap<String, f64> {
    let mut s = seed ^ 0x9E37_79B9_7F4A_7C15;
    let mut next = || {
        // splitmix64: простой и равномерный, криптостойкость здесь не нужна.
        s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = s;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    params
        .iter()
        .map(|(k, p)| {
            let n = ((p.max - p.min) / p.step + 1e-9).floor() as u64 + 1;
            let i = next() % n.max(1);
            // Округление убирает хвосты вида 0.30000000000000004.
            let v = p.min + i as f64 * p.step;
            (k.clone(), (v * 1e9).round() / 1e9)
        })
        .collect()
}

/// Число для показа: без лишних нулей, с запятой.
pub fn fmt_num(x: f64) -> String {
    let r = (x * 1e6).round() / 1e6;
    let s = format!("{r}");
    s.replace('.', ",")
}

/// Детерминированный генератор (splitmix64) для порядка вопросов, вариантов
/// и шума картинки. Криптостойкость не нужна: зерно хранится на сервере.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed ^ 0xD1B5_4A32_D192_ED03)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Число в [0, 1).
    pub fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n.max(1) as u64) as usize
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    fn txt(s: &str) -> Vec<Block> {
        vec![Block::Text(s.into())]
    }

    fn choice(id: &str) -> Choice {
        Choice { id: id.into(), blocks: txt(id) }
    }

    fn q(key: Key) -> Question {
        Question {
            body: Body { stem: txt("Вопрос"), ..Default::default() },
            params: Params::new(),
            key,
            points: 1.0,
            partial: false,
            allow_photo: false,
        }
    }

    #[test]
    fn choices() {
        let mut x = q(Key::Single { correct: "b".into() });
        assert_eq!(x.validate(), Err("q-err-options-few"));
        x.body.options = vec![choice("a"), choice("b")];
        assert_eq!(x.validate(), Ok(()));
        x.key = Key::Single { correct: "c".into() };
        assert_eq!(x.validate(), Err("q-err-correct"));
        x.key = Key::Multiple { correct: vec!["a".into(), "a".into()] };
        assert_eq!(x.validate(), Err("q-err-correct"));
        x.key = Key::Ordering { order: vec!["b".into(), "a".into()] };
        assert_eq!(x.validate(), Ok(()));
        x.body.options[1].id = "a".into();
        assert_eq!(x.validate(), Err("q-err-options-few"));
    }

    #[test]
    fn matching() {
        let mut x = q(Key::Matching { pairs: vec![("1".into(), "a".into()), ("2".into(), "b".into())] });
        x.body.left = vec![choice("1"), choice("2")];
        x.body.right = vec![choice("a"), choice("b"), choice("c")];
        assert_eq!(x.validate(), Ok(()));
        x.key = Key::Matching { pairs: vec![("1".into(), "a".into()), ("2".into(), "a".into())] };
        assert_eq!(x.validate(), Err("q-err-pairs"));
    }

    #[test]
    fn number_with_params() {
        let mut x = q(Key::Number { expr: "m*v^2/2".into(), tol_abs: 0.01, tol_rel: 0.0 });
        assert_eq!(x.validate(), Err("q-err-answer-var"));
        x.params.insert("m".into(), Param { min: 2.0, max: 9.0, step: 1.0 });
        x.params.insert("v".into(), Param { min: 3.0, max: 12.0, step: 1.0 });
        x.body.stem = markup::parse("Масса {m}, скорость {v}", &["m".into(), "v".into()]).unwrap();
        assert_eq!(x.validate(), Ok(()));
        x.key = Key::Number { expr: "1/(m-2)".into(), tol_abs: 0.0, tol_rel: 0.0 };
        assert_eq!(x.validate(), Err("q-err-answer-nan"));
        x.params.insert("pi".into(), Param { min: 1.0, max: 2.0, step: 1.0 });
        assert_eq!(x.validate(), Err("q-err-param-name"));
    }

    #[test]
    fn params_sampling_is_stable_and_in_range() {
        let mut p = Params::new();
        p.insert("a".into(), Param { min: 0.1, max: 0.5, step: 0.1 });
        p.insert("n".into(), Param { min: 2.0, max: 9.0, step: 1.0 });
        for seed in 0..200 {
            let v = sample_params(&p, seed);
            assert_eq!(v, sample_params(&p, seed));
            assert!((0.1..=0.5).contains(&v["a"]));
            assert!((2.0..=9.0).contains(&v["n"]) && v["n"].fract() == 0.0);
        }
        let distinct: HashSet<u64> = (0..200).map(|s| sample_params(&p, s)["n"] as u64).collect();
        assert_eq!(distinct.len(), 8);
        assert_eq!(fmt_num(0.30000000000000004), "0,3");
    }

    #[test]
    fn json_is_strict() {
        let k: Result<Key, _> = serde_json::from_str(r#"{"kind":"single","correct":"a","extra":1}"#);
        assert!(k.is_err());
        let b: Body = serde_json::from_str(r#"{"stem":[{"t":"text","v":"x"},{"t":"tex","v":"\\frac12"}]}"#).unwrap();
        assert_eq!(b.stem.len(), 2);
        assert_eq!(serde_json::to_string(&b).unwrap(), r#"{"stem":[{"t":"text","v":"x"},{"t":"tex","v":"\\frac12"}]}"#);
    }
}
