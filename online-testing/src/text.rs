//! ФИО, логины, даты.

/// «Тошматов Б. Р.»
pub fn short_name(last: &str, first: &str, middle: Option<&str>) -> String {
    let initial = |s: &str| {
        s.chars()
            .next()
            .map(|c| format!("{c}."))
            .unwrap_or_default()
    };
    match middle {
        Some(m) => format!("{last} {} {}", initial(first), initial(m)),
        None => format!("{last} {}", initial(first)),
    }
}

pub fn full_name(last: &str, first: &str, middle: Option<&str>) -> String {
    match middle {
        Some(m) => format!("{last} {first} {m}"),
        None => format!("{last} {first}"),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Fio {
    pub last: String,
    pub first: String,
    pub middle: Option<String>,
}

/// «Фамилия Имя Отчество» одной строкой. Всё после имени идёт в отчество:
/// у узбекских имён бывает «Бахтиёр угли» (01-tz.md, 5.8).
pub fn parse_fio(s: &str) -> Option<Fio> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() < 2 || parts.iter().any(|p| p.chars().count() > 64) {
        return None;
    }
    let middle = (parts.len() > 2).then(|| parts[2..].join(" "));
    if middle.as_ref().is_some_and(|m| m.chars().count() > 64) {
        return None;
    }
    Some(Fio {
        last: parts[0].to_owned(),
        first: parts[1].to_owned(),
        middle,
    })
}

/// Латиница для логина: русская и узбекская кириллица, узбекская латиница.
pub fn translit(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.to_lowercase().chars() {
        let r = match c {
            'а' => "a",
            'б' => "b",
            'в' => "v",
            'г' => "g",
            'д' => "d",
            'е' => "e",
            'ё' => "yo",
            'ж' => "j",
            'з' => "z",
            'и' => "i",
            'й' => "y",
            'к' => "k",
            'л' => "l",
            'м' => "m",
            'н' => "n",
            'о' => "o",
            'п' => "p",
            'р' => "r",
            'с' => "s",
            'т' => "t",
            'у' => "u",
            'ф' => "f",
            'х' => "kh",
            'ц' => "ts",
            'ч' => "ch",
            'ш' => "sh",
            'щ' => "sh",
            'ъ' => "",
            'ы' => "i",
            'ь' => "",
            'э' => "e",
            'ю' => "yu",
            'я' => "ya",
            'ў' => "o",
            'қ' => "q",
            'ғ' => "g",
            'ҳ' => "h",
            'a'..='z' | '0'..='9' => {
                out.push(c);
                continue;
            }
            _ => "",
        };
        out.push_str(r);
    }
    out
}

/// Основа логина: `karimov.a`, у студента с суффиксом группы `karimov.a.zf21`.
pub fn login_base(fio: &Fio, group: Option<&str>) -> String {
    let mut last = translit(&fio.last);
    if last.is_empty() {
        last = "user".to_owned();
    }
    last.truncate(40);
    let first = translit(&fio.first);
    let mut s = match first.chars().next() {
        Some(c) => format!("{last}.{c}"),
        None => last,
    };
    if let Some(g) = group.map(translit).filter(|g| !g.is_empty()) {
        s.push('.');
        s.push_str(&g[..g.len().min(12)]);
    }
    while s.len() < 3 {
        s.push('x');
    }
    s
}

/// Логин без пробелов и только из разрешённых знаков.
pub fn normalize_login(s: &str) -> String {
    s.trim().to_lowercase()
}

/// Дата и время UTC вида `18.12.2026 10:58`. В браузере app.js переводит в
/// местное время, этот текст виден без JS.
pub fn format_utc(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{d:02}.{m:02}.{y} {:02}:{:02} UTC",
        sod / 3600,
        (sod % 3600) / 60
    )
}

/// Алгоритм Говарда Хиннанта: дни от 1970-01-01 в григорианскую дату.
/// Время из поля `datetime-local` («2026-12-20T09:30») и смещения часового
/// пояса браузера в минутах (`Date.getTimezoneOffset`, для Ташкента −300).
pub fn parse_local_datetime(s: &str, tz_offset_min: i64) -> Option<i64> {
    let (d, t) = s.trim().split_once('T')?;
    let mut dp = d.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, day) = (dp.next()??, dp.next()??, dp.next()??);
    let mut tp = t.split(':').map(|x| x.parse::<i64>().ok());
    let (hh, mm) = (tp.next()??, tp.next()??);
    if !(2000..=2100).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&day) || !(0..24).contains(&hh) || !(0..60).contains(&mm) {
        return None;
    }
    let days = days_from_civil(y, m as u32, day as u32);
    if civil_from_days(days) != (y, m as u32, day as u32) {
        return None;
    }
    Some(((days * 86_400 + hh * 3600 + mm * 60) + tz_offset_min.clamp(-900, 900) * 60) * 1000)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_datetime() {
        // 20.12.2026 09:30 в Ташкенте (UTC+5) = 04:30 UTC.
        let ms = parse_local_datetime("2026-12-20T09:30", -300).unwrap();
        assert_eq!(format_utc(ms), "20.12.2026 04:30 UTC");
        assert_eq!(parse_local_datetime("2026-02-30T09:30", 0), None);
        assert_eq!(parse_local_datetime("вчера", 0), None);
    }

    #[test]
    fn fio_parsing() {
        let f = parse_fio("  Каримов  Азиз Бахтиёр угли ").unwrap();
        assert_eq!(f.last, "Каримов");
        assert_eq!(f.first, "Азиз");
        assert_eq!(f.middle.as_deref(), Some("Бахтиёр угли"));
        assert!(parse_fio("Каримов").is_none());
    }

    #[test]
    fn logins() {
        let f = parse_fio("Хасанова Гулнора Маратовна").unwrap();
        assert_eq!(login_base(&f, None), "khasanova.g");
        let f = parse_fio("Каримов Азиз").unwrap();
        assert_eq!(login_base(&f, Some("ЗФ-21")), "karimov.a.zf21");
        let f = parse_fio("Qoʻchqorov Oʻtkir").unwrap();
        assert_eq!(login_base(&f, None), "qochqorov.o");
    }

    #[test]
    fn dates() {
        assert_eq!(format_utc(0), "01.01.1970 00:00 UTC");
        // 18.12.2026 10:58 UTC
        assert_eq!(format_utc(1_797_591_480_000), "18.12.2026 10:58 UTC");
    }
}
