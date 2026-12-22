//! Тексты интерфейса на трёх языках. Файлы Fluent вкомпилированы в бинарник
//! (01-tz.md, раздел 5.9).

use std::borrow::Cow;
use std::sync::OnceLock;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Ru,
    Uz,
    En,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::Ru, Lang::Uz, Lang::En];

    pub fn code(self) -> &'static str {
        match self {
            Lang::Ru => "ru",
            Lang::Uz => "uz",
            Lang::En => "en",
        }
    }

    pub fn parse(s: &str) -> Option<Lang> {
        match s {
            "ru" => Some(Lang::Ru),
            "uz" => Some(Lang::Uz),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    /// Название языка на нём самом, для переключателя.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Ru => "Русский",
            Lang::Uz => "Oʻzbekcha",
            Lang::En => "English",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Lang::Ru => "RU",
            Lang::Uz => "UZ",
            Lang::En => "EN",
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

const SOURCES: [(&str, &str); 3] = [
    ("ru", include_str!("../locales/ru.ftl")),
    ("uz", include_str!("../locales/uz.ftl")),
    ("en", include_str!("../locales/en.ftl")),
];

fn bundles() -> &'static [FluentBundle<FluentResource>; 3] {
    static B: OnceLock<[FluentBundle<FluentResource>; 3]> = OnceLock::new();
    B.get_or_init(|| {
        SOURCES.map(|(code, src)| {
            let id: LanguageIdentifier = code.parse().expect("language id");
            let mut b = FluentBundle::new_concurrent(vec![id]);
            b.set_use_isolating(false);
            let res = FluentResource::try_new(src.to_owned())
                .unwrap_or_else(|(_, errs)| panic!("ошибка в locales/{code}.ftl: {errs:?}"));
            b.add_resource(res)
                .unwrap_or_else(|errs| panic!("повтор ключей в locales/{code}.ftl: {errs:?}"));
            b
        })
    })
}

/// Переводчик для одного запроса. Методы вызываются из шаблонов.
#[derive(Clone, Copy, Debug)]
pub struct Tr {
    pub lang: Lang,
}

impl Tr {
    pub fn new(lang: Lang) -> Self {
        Tr { lang }
    }

    fn format(&self, key: &str, args: Option<&FluentArgs>) -> String {
        let bundle = &bundles()[self.lang.index()];
        let Some(pattern) = bundle.get_message(key).and_then(|m| m.value()) else {
            tracing::warn!(key, lang = self.lang.code(), "нет перевода");
            return key.to_owned();
        };
        let mut errors = Vec::new();
        let s = bundle.format_pattern(pattern, args, &mut errors);
        if !errors.is_empty() {
            tracing::warn!(key, ?errors, "ошибка в переводе");
        }
        nbsp(&s)
    }

    pub fn get(&self, key: &str) -> String {
        self.format(key, None)
    }

    /// Строка с числом: форма слова зависит от числа (Fluent, правила CLDR).
    pub fn n(&self, key: &str, n: impl Count) -> String {
        let mut a = FluentArgs::new();
        a.set("n", FluentValue::from(n.count()));
        self.format(key, Some(&a))
    }

    pub fn a(&self, key: &str, name: &str, value: &str) -> String {
        let mut a = FluentArgs::new();
        a.set(name.to_owned(), FluentValue::from(value.to_owned()));
        self.format(key, Some(&a))
    }

    pub fn a2(&self, key: &str, n1: &str, v1: &str, n2: &str, v2: &str) -> String {
        let mut a = FluentArgs::new();
        a.set(n1.to_owned(), FluentValue::from(v1.to_owned()));
        a.set(n2.to_owned(), FluentValue::from(v2.to_owned()));
        self.format(key, Some(&a))
    }

    pub fn has(&self, key: &str) -> bool {
        bundles()[self.lang.index()].has_message(key)
    }
}

/// Число для строк с количеством: шаблоны передают и значение, и ссылку.
pub trait Count {
    fn count(&self) -> i64;
}
impl Count for i64 {
    fn count(&self) -> i64 {
        *self
    }
}
impl Count for &i64 {
    fn count(&self) -> i64 {
        **self
    }
}
impl Count for usize {
    fn count(&self) -> i64 {
        *self as i64
    }
}
impl Count for &usize {
    fn count(&self) -> i64 {
        **self as i64
    }
}

/// Неразрывный пробел после коротких слов («в», «и», «на») и перед тире:
/// так предлог не остаётся в конце строки. Ставится при выводе, в файлах
/// переводов текст хранится без него.
fn nbsp(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let mut word_len = 0usize;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == ' ' {
            let before_dash = chars.peek() == Some(&'—');
            if (1..=2).contains(&word_len) || before_dash {
                out.push('\u{00A0}');
            } else {
                out.push(' ');
            }
            word_len = 0;
        } else {
            out.push(c);
            if c.is_alphabetic() {
                word_len += 1;
            } else {
                word_len = 3; // число или знак: не прижимаем
            }
        }
    }
    out
}

/// Название из трёх языковых столбцов: язык пользователя, иначе русский.
pub fn pick<'a>(lang: Lang, ru: &'a str, uz: Option<&'a str>, en: Option<&'a str>) -> Cow<'a, str> {
    let v = match lang {
        Lang::Ru => None,
        Lang::Uz => uz,
        Lang::En => en,
    };
    Cow::Borrowed(v.filter(|s| !s.is_empty()).unwrap_or(ru))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_exists_in_every_language() {
        let keys = |src: &str| -> Vec<String> {
            src.lines()
                .filter(|l| !l.starts_with([' ', '#', '\t']) && l.contains(" ="))
                .map(|l| l.split(" =").next().unwrap().trim().to_owned())
                .collect()
        };
        let ru = keys(SOURCES[0].1);
        for (code, src) in &SOURCES[1..] {
            let other = keys(src);
            for k in &ru {
                assert!(other.contains(k), "в {code}.ftl нет ключа {k}");
            }
            for k in &other {
                assert!(ru.contains(k), "в ru.ftl нет ключа {k} из {code}.ftl");
            }
        }
        // Файлы разбираются без ошибок.
        let _ = bundles();
    }

    #[test]
    fn plural_forms_ru() {
        let t = Tr::new(Lang::Ru);
        assert_eq!(t.n("count-students", 1i64), "1 студент");
        assert_eq!(t.n("count-students", 3i64), "3 студента");
        assert_eq!(t.n("count-students", 11i64), "11 студентов");
    }

    #[test]
    fn nbsp_after_short_words() {
        assert_eq!(nbsp("Войти в систему"), "Войти в\u{a0}систему");
        assert_eq!(nbsp("Пароль — секрет"), "Пароль\u{a0}— секрет");
    }
}
