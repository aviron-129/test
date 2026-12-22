//! Импорт студентов из Excel и CSV (01-tz.md, 5.8): чтение файла, угадывание
//! колонок, разбор строк. Здесь только работа с таблицей, без базы и HTTP:
//! проверки по базе и создание учётных записей в `web/import.rs`.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use calamine::{Reader, open_workbook_auto_from_rs};

/// До 2 МБ и до 1000 строк данных (01-tz.md, 5.8).
pub const MAX_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_ROWS: usize = 1000;
/// Колонок больше этого в списке студентов не бывает, лишние не показываем.
pub const MAX_COLS: usize = 30;
/// Сколько строк показывать при сопоставлении колонок.
pub const SAMPLE_ROWS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enc {
    Utf8,
    Cp1251,
}

impl Enc {
    pub fn code(self) -> &'static str {
        match self {
            Enc::Utf8 => "utf8",
            Enc::Cp1251 => "cp1251",
        }
    }
    pub fn parse(s: &str) -> Option<Enc> {
        match s {
            "utf8" => Some(Enc::Utf8),
            "cp1251" => Some(Enc::Cp1251),
            _ => None,
        }
    }
}

/// Разделители CSV, которые встречаются в выгрузках: запятая, точка с запятой, табуляция.
pub const DELIMS: [(u8, &str); 3] = [(b';', "semicolon"), (b',', "comma"), (b'\t', "tab")];

pub fn delim_code(d: u8) -> &'static str {
    DELIMS.iter().find(|x| x.0 == d).map(|x| x.1).unwrap_or("semicolon")
}

pub fn delim_parse(s: &str) -> Option<u8> {
    DELIMS.iter().find(|x| x.1 == s).map(|x| x.0)
}

/// Что лежит в колонке.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Skip,
    Last,
    First,
    Middle,
    Fio,
    Group,
    Login,
}

impl Field {
    pub const ALL: [Field; 7] = [
        Field::Skip,
        Field::Fio,
        Field::Last,
        Field::First,
        Field::Middle,
        Field::Group,
        Field::Login,
    ];
    pub fn code(self) -> &'static str {
        match self {
            Field::Skip => "skip",
            Field::Last => "last",
            Field::First => "first",
            Field::Middle => "middle",
            Field::Fio => "fio",
            Field::Group => "group",
            Field::Login => "login",
        }
    }
    pub fn parse(s: &str) -> Option<Field> {
        Field::ALL.iter().copied().find(|f| f.code() == s)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ReadOpts {
    pub sheet: Option<usize>,
    pub delim: Option<u8>,
    pub enc: Option<Enc>,
}

/// Таблица из файла. Для CSV `sheets` пуст, для книги пусты `delim` и `enc`.
#[derive(Debug)]
pub struct Table {
    pub sheets: Vec<String>,
    pub sheet: usize,
    pub delim: Option<u8>,
    pub enc: Option<Enc>,
    pub rows: Vec<Vec<String>>,
    /// Строк в файле больше `MAX_ROWS` + 1 (шапка): лишние отброшены.
    pub truncated: bool,
}

impl Table {
    pub fn width(&self) -> usize {
        self.rows.iter().map(|r| r.len()).max().unwrap_or(0)
    }
}

/// Ошибки чтения файла: ключ текста для пользователя.
#[derive(Debug, PartialEq, Eq)]
pub enum ReadError {
    TooBig,
    Unreadable,
    Empty,
}

impl ReadError {
    pub fn key(&self) -> &'static str {
        match self {
            ReadError::TooBig => "imp-err-too-big",
            ReadError::Unreadable => "imp-err-unreadable",
            ReadError::Empty => "imp-err-empty",
        }
    }
}

pub fn is_csv_name(name: &str) -> bool {
    let n = name.to_lowercase();
    n.ends_with(".csv") || n.ends_with(".txt") || n.ends_with(".tsv")
}

/// Читает файл. Тип определяется по содержимому: книга Excel/ODS — это zip
/// или OLE-контейнер, всё остальное читается как CSV.
pub fn read(bytes: &[u8], opts: ReadOpts) -> Result<Table, ReadError> {
    if bytes.len() > MAX_BYTES {
        return Err(ReadError::TooBig);
    }
    if bytes.is_empty() {
        return Err(ReadError::Empty);
    }
    let is_zip = bytes.starts_with(b"PK\x03\x04");
    let is_ole = bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]);
    let mut t = if is_zip || is_ole {
        read_book(bytes, opts)?
    } else {
        read_csv(bytes, opts)?
    };
    // Пустые строки в конце и в середине не нужны: в Excel их полно.
    t.rows.retain(|r| r.iter().any(|c| !c.is_empty()));
    if t.rows.is_empty() {
        return Err(ReadError::Empty);
    }
    if t.rows.len() > MAX_ROWS + 1 {
        t.rows.truncate(MAX_ROWS + 1);
        t.truncated = true;
    }
    for r in &mut t.rows {
        r.truncate(MAX_COLS);
        // Хвостовые пустые ячейки не создают лишних колонок.
        while r.last().is_some_and(|c| c.is_empty()) {
            r.pop();
        }
    }
    Ok(t)
}

fn read_book(bytes: &[u8], opts: ReadOpts) -> Result<Table, ReadError> {
    let mut wb = open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(|_| ReadError::Unreadable)?;
    let sheets = wb.sheet_names();
    if sheets.is_empty() {
        return Err(ReadError::Empty);
    }
    // По умолчанию первый непустой лист.
    let mut chosen = opts.sheet.filter(|&i| i < sheets.len());
    let mut range = None;
    if let Some(i) = chosen {
        range = Some(wb.worksheet_range(&sheets[i]).map_err(|_| ReadError::Unreadable)?);
    } else {
        for (i, name) in sheets.iter().enumerate() {
            let r = wb.worksheet_range(name).map_err(|_| ReadError::Unreadable)?;
            if !r.is_empty() {
                chosen = Some(i);
                range = Some(r);
                break;
            }
        }
    }
    let (Some(sheet), Some(range)) = (chosen, range) else {
        return Err(ReadError::Empty);
    };
    let rows = range
        .rows()
        .take(MAX_ROWS + 50)
        .map(|r| r.iter().take(MAX_COLS).map(|c| clean(&c.to_string())).collect())
        .collect();
    Ok(Table {
        sheets,
        sheet,
        delim: None,
        enc: None,
        rows,
        truncated: false,
    })
}

fn decode(bytes: &[u8], enc: Option<Enc>) -> (String, Enc) {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let enc = enc.unwrap_or(if std::str::from_utf8(bytes).is_ok() {
        Enc::Utf8
    } else {
        Enc::Cp1251
    });
    let text = match enc {
        Enc::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
        Enc::Cp1251 => encoding_rs::WINDOWS_1251.decode_without_bom_handling(bytes).0.into_owned(),
    };
    (text, enc)
}

fn parse_csv(text: &str, delim: u8, limit: usize) -> Vec<Vec<String>> {
    csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delim)
        .from_reader(text.as_bytes())
        .records()
        .take(limit)
        .filter_map(Result::ok)
        .map(|r| r.iter().map(clean).collect())
        .collect()
}

/// Разделитель угадываем по первым строкам: у правильного одинаковое число
/// полей в большинстве строк, и полей больше одного.
fn guess_delim(text: &str) -> u8 {
    let mut best = (b';', 0usize);
    for (d, _) in DELIMS {
        let rows = parse_csv(text, d, 20);
        let mut counts: HashMap<usize, usize> = HashMap::new();
        for r in rows.iter().filter(|r| r.iter().any(|c| !c.is_empty())) {
            *counts.entry(r.len()).or_default() += 1;
        }
        let score = counts
            .iter()
            .filter(|(w, _)| **w > 1)
            .map(|(w, n)| n * 100 + w)
            .max()
            .unwrap_or(0);
        if score > best.1 {
            best = (d, score);
        }
    }
    best.0
}

fn read_csv(bytes: &[u8], opts: ReadOpts) -> Result<Table, ReadError> {
    let (text, enc) = decode(bytes, opts.enc);
    let delim = opts.delim.unwrap_or_else(|| guess_delim(&text));
    Ok(Table {
        sheets: Vec::new(),
        sheet: 0,
        delim: Some(delim),
        enc: Some(enc),
        rows: parse_csv(&text, delim, MAX_ROWS + 50),
        truncated: false,
    })
}

/// Пробелы по краям и внутри схлопываются, неразрывный пробел считается пробелом.
fn clean(s: &str) -> String {
    s.split(|c: char| c.is_whitespace() || c == '\u{a0}')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Заголовок колонки в упрощённом виде: строчные, без точек и лишних пробелов.
fn norm_header(s: &str) -> String {
    s.to_lowercase()
        .replace(['.', ':', '*', '_'], " ")
        .replace(['ʻ', '‘', '’', '\''], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Поле по заголовку на трёх языках.
fn header_field(h: &str) -> Option<Field> {
    let h = norm_header(h);
    if h.is_empty() {
        return None;
    }
    let squashed = h.replace(' ', "");
    let is = |list: &[&str]| list.iter().any(|x| h == *x || squashed == *x);
    let starts = |list: &[&str]| list.iter().any(|x| h.starts_with(x));
    if is(&["фио", "fish", "fio", "fullname", "full name", "studentname"]) || starts(&["фио ", "fish ", "ф и о", "f i sh", "full name"]) {
        return Some(Field::Fio);
    }
    if is(&["фамилия", "familiya", "lastname", "last name", "surname", "family name"]) {
        return Some(Field::Last);
    }
    if is(&["имя", "ism", "ismi", "firstname", "first name", "given name"]) {
        return Some(Field::First);
    }
    if is(&["отчество", "otasining ismi", "sharifi", "middle name", "middlename", "patronymic"]) {
        return Some(Field::Middle);
    }
    if is(&["группа", "guruh", "group", "№ группы", "группа студента"]) || starts(&["группа", "guruh", "group"]) {
        return Some(Field::Group);
    }
    if is(&["логин", "login", "username", "user name"]) {
        return Some(Field::Login);
    }
    if is(&["студент", "student", "talaba", "name", "ф и о студента"]) {
        return Some(Field::Fio);
    }
    None
}

fn is_word(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| c.is_alphabetic() || matches!(c, '-' | 'ʻ' | '\'' | '’' | '‘'))
        && s.chars().any(|c| c.is_alphabetic())
}

fn words(s: &str) -> usize {
    s.split(' ').filter(|w| is_word(w)).count()
}

/// Похоже на название группы: короткое, есть цифра и буква («ЗФ-21», «MT-22-1»).
fn looks_like_group(s: &str) -> bool {
    let n = s.chars().count();
    (2..=16).contains(&n)
        && s.chars().any(|c| c.is_ascii_digit())
        && s.chars().any(|c| c.is_alphabetic())
        && !s.contains(' ')
}

fn looks_like_login(s: &str) -> bool {
    (3..=64).contains(&s.len())
        && s.contains('.')
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

/// Сопоставление колонок и строка начала данных (с нуля).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mapping {
    pub cols: Vec<Field>,
    pub start: usize,
}

/// Угадывает колонки: сначала по шапке, если её нет — по содержимому.
pub fn guess(rows: &[Vec<String>]) -> Mapping {
    let width = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    let mut cols = vec![Field::Skip; width];
    // Шапка ищется в первых пяти строках: сверху бывает название ведомости.
    for (i, r) in rows.iter().take(5).enumerate() {
        let hits: Vec<(usize, Field)> = r
            .iter()
            .enumerate()
            .filter_map(|(j, c)| header_field(c).map(|f| (j, f)))
            .collect();
        let has_name = hits.iter().any(|(_, f)| matches!(f, Field::Fio | Field::Last));
        if has_name {
            for (j, f) in hits {
                // Одно поле — одна колонка: «Студент» после «ФИО» не перебивает его.
                if !cols.contains(&f) {
                    cols[j] = f;
                }
            }
            return Mapping { cols, start: i + 1 };
        }
    }
    // Шапки нет: смотрим на первые строки данных.
    let sample: Vec<&Vec<String>> = rows.iter().take(SAMPLE_ROWS).collect();
    let share = |j: usize, f: &dyn Fn(&str) -> bool| -> f64 {
        let vals: Vec<&str> = sample.iter().filter_map(|r| r.get(j)).map(|s| s.as_str()).filter(|s| !s.is_empty()).collect();
        if vals.is_empty() {
            return 0.0;
        }
        vals.iter().filter(|v| f(v)).count() as f64 / vals.len() as f64
    };
    let fio = (0..width)
        .map(|j| (j, share(j, &|v| words(v) >= 2 && words(v) == v.split(' ').count())))
        .filter(|x| x.1 >= 0.6)
        .max_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((j, _)) = fio {
        cols[j] = Field::Fio;
    } else {
        // Фамилия, имя, отчество в соседних колонках по одному слову.
        let singles: Vec<usize> = (0..width)
            .filter(|&j| share(j, &|v| words(v) == 1 && v.split(' ').count() == 1 && !looks_like_group(v)) >= 0.8)
            .collect();
        for (k, f) in [Field::Last, Field::First, Field::Middle].into_iter().enumerate() {
            if let Some(&j) = singles.get(k) {
                cols[j] = f;
            }
        }
    }
    for j in 0..width {
        if cols[j] != Field::Skip {
            continue;
        }
        if !cols.contains(&Field::Group) && share(j, &looks_like_group) >= 0.8 {
            cols[j] = Field::Group;
        } else if !cols.contains(&Field::Login) && share(j, &looks_like_login) >= 0.8 {
            cols[j] = Field::Login;
        }
    }
    Mapping { cols, start: 0 }
}

/// Одна строка файла после сопоставления, до проверок по базе.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// Номер строки в файле, с единицы.
    pub line: usize,
    pub last: String,
    pub first: String,
    pub middle: Option<String>,
    pub group: Option<String>,
    pub login: Option<String>,
    /// Ключ текста ошибки, если строку нельзя взять.
    pub problem: Option<&'static str>,
}

/// Разбирает строки по сопоставлению. Ошибки, которые видны без базы
/// (пустое ФИО, длина, повтор в файле, кривой логин), отмечаются здесь.
pub fn extract(rows: &[Vec<String>], m: &Mapping) -> Vec<Candidate> {
    let col = |r: &Vec<String>, f: Field| -> Option<String> {
        let parts: Vec<&str> = m
            .cols
            .iter()
            .enumerate()
            .filter(|(_, x)| **x == f)
            .filter_map(|(j, _)| r.get(j).map(|s| s.as_str()))
            .filter(|s| !s.is_empty())
            .collect();
        (!parts.is_empty()).then(|| parts.join(" "))
    };
    let mut out: Vec<Candidate> = Vec::new();
    let mut seen_fio: HashMap<(String, String), usize> = HashMap::new();
    let mut seen_login: HashMap<String, usize> = HashMap::new();
    for (i, r) in rows.iter().enumerate().skip(m.start) {
        let mut last = col(r, Field::Last).unwrap_or_default();
        let mut first = col(r, Field::First).unwrap_or_default();
        let mut middle = col(r, Field::Middle);
        if let Some(fio) = col(r, Field::Fio) {
            // «ФИО одной строкой»: фамилия, имя, остальное в отчество (01-tz.md, 5.8).
            let mut it = fio.split(' ');
            let a = it.next().unwrap_or_default().to_owned();
            let b = it.next().unwrap_or_default().to_owned();
            let rest: Vec<&str> = it.collect();
            if last.is_empty() {
                last = a;
                if first.is_empty() {
                    first = b;
                }
                if middle.is_none() && !rest.is_empty() {
                    middle = Some(rest.join(" "));
                }
            }
        }
        if last.is_empty() && first.is_empty() && middle.is_none() {
            // Строка без имени и без всего остального: итоговая строка или мусор.
            if col(r, Field::Group).is_none() && col(r, Field::Login).is_none() {
                continue;
            }
        }
        let group = col(r, Field::Group);
        let login = col(r, Field::Login).map(|l| l.trim().to_lowercase());
        let mut problem = None;
        let long = |s: &str| s.chars().count() > 64;
        if last.is_empty() || first.is_empty() || !is_word(&last.replace(' ', "")) {
            problem = Some("imp-err-fio");
        } else if long(&last) || long(&first) || middle.as_deref().is_some_and(long) {
            problem = Some("imp-err-fio-long");
        } else if group.as_deref().is_some_and(|g| g.chars().count() > 64) {
            problem = Some("imp-err-group-long");
        } else if login.as_deref().is_some_and(|l| !valid_login(l)) {
            problem = Some("imp-err-login");
        }
        let key = (
            format!("{} {} {}", last, first, middle.as_deref().unwrap_or("")).to_lowercase(),
            group.clone().unwrap_or_default().to_lowercase(),
        );
        if problem.is_none() {
            if seen_fio.contains_key(&key) {
                problem = Some("imp-err-dup");
            } else if let Some(l) = &login
                && seen_login.contains_key(l)
            {
                problem = Some("imp-err-login-dup");
            }
        }
        if problem.is_none() {
            seen_fio.insert(key, i);
            if let Some(l) = &login {
                seen_login.insert(l.clone(), i);
            }
        }
        out.push(Candidate {
            line: i + 1,
            last,
            first,
            middle,
            group,
            login,
            problem,
        });
    }
    out
}

pub fn valid_login(l: &str) -> bool {
    (3..=64).contains(&l.len())
        && l.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
        && l.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
}

/// Шаблон для тех, кому удобнее заполнить готовую таблицу.
pub fn template_xlsx(headers: &[String]) -> Result<Vec<u8>, String> {
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    let bold = rust_xlsxwriter::Format::new().set_bold();
    for (j, h) in headers.iter().enumerate() {
        ws.write_string_with_format(0, j as u16, h, &bold).map_err(|e| e.to_string())?;
        ws.set_column_width(j as u16, 22).map_err(|e| e.to_string())?;
    }
    wb.save_to_buffer().map_err(|e| e.to_string())
}

/// Файл с логинами и паролями после импорта.
pub fn passwords_xlsx(headers: &[String], rows: &[Vec<String>]) -> Result<Vec<u8>, String> {
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    let bold = rust_xlsxwriter::Format::new().set_bold();
    for (j, h) in headers.iter().enumerate() {
        ws.write_string_with_format(0, j as u16, h, &bold).map_err(|e| e.to_string())?;
    }
    for (i, r) in rows.iter().enumerate() {
        for (j, v) in r.iter().enumerate() {
            ws.write_string(i as u32 + 1, j as u16, v).map_err(|e| e.to_string())?;
        }
    }
    for (j, w) in [36.0, 14.0, 24.0, 16.0, 30.0].iter().enumerate().take(headers.len()) {
        ws.set_column_width(j as u16, *w).map_err(|e| e.to_string())?;
    }
    wb.save_to_buffer().map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Хранилище загруженных файлов и готовых файлов с паролями. Живут в памяти:
// файл нужен только на время сопоставления, пароли нельзя класть в базу.
// ---------------------------------------------------------------------------

pub const DRAFT_TTL: Duration = Duration::from_secs(3600);
pub const RESULT_TTL: Duration = Duration::from_secs(15 * 60);
/// Не больше трёх незаконченных загрузок на человека и 200 на сервер.
const DRAFTS_PER_USER: usize = 3;
const DRAFTS_TOTAL: usize = 200;

pub struct Draft {
    pub owner: i64,
    pub created: Instant,
    pub filename: String,
    pub bytes: std::sync::Arc<Vec<u8>>,
}

pub struct Ready {
    pub owner: i64,
    pub created: Instant,
    pub xlsx: Vec<u8>,
}

#[derive(Default)]
pub struct Store {
    drafts: Mutex<HashMap<String, Draft>>,
    ready: Mutex<HashMap<String, Ready>>,
}

impl Store {
    pub fn put_draft(&self, token: String, d: Draft) {
        let mut m = self.drafts.lock().expect("drafts poisoned");
        m.retain(|_, x| x.created.elapsed() < DRAFT_TTL);
        // Самые старые загрузки этого человека уступают место новой.
        let mut mine: Vec<(String, Instant)> = m
            .iter()
            .filter(|(_, x)| x.owner == d.owner)
            .map(|(k, x)| (k.clone(), x.created))
            .collect();
        mine.sort_by_key(|x| x.1);
        while mine.len() >= DRAFTS_PER_USER {
            let (k, _) = mine.remove(0);
            m.remove(&k);
        }
        if m.len() >= DRAFTS_TOTAL
            && let Some(k) = m.iter().min_by_key(|(_, x)| x.created).map(|(k, _)| k.clone())
        {
            m.remove(&k);
        }
        m.insert(token, d);
    }

    /// Файл загрузки, если он есть и принадлежит этому человеку.
    pub fn draft(&self, token: &str, owner: i64) -> Option<(String, std::sync::Arc<Vec<u8>>)> {
        let m = self.drafts.lock().expect("drafts poisoned");
        m.get(token)
            .filter(|d| d.owner == owner && d.created.elapsed() < DRAFT_TTL)
            .map(|d| (d.filename.clone(), d.bytes.clone()))
    }

    pub fn drop_draft(&self, token: &str) {
        self.drafts.lock().expect("drafts poisoned").remove(token);
    }

    pub fn put_ready(&self, token: String, r: Ready) {
        let mut m = self.ready.lock().expect("ready poisoned");
        m.retain(|_, x| x.created.elapsed() < RESULT_TTL);
        m.insert(token, r);
    }

    pub fn ready(&self, token: &str, owner: i64) -> Option<Vec<u8>> {
        let m = self.ready.lock().expect("ready poisoned");
        m.get(token)
            .filter(|r| r.owner == owner && r.created.elapsed() < RESULT_TTL)
            .map(|r| r.xlsx.clone())
    }

    pub fn prune(&self) {
        self.drafts
            .lock()
            .expect("drafts poisoned")
            .retain(|_, x| x.created.elapsed() < DRAFT_TTL);
        self.ready
            .lock()
            .expect("ready poisoned")
            .retain(|_, x| x.created.elapsed() < RESULT_TTL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(t: &str) -> Vec<Vec<String>> {
        read(t.as_bytes(), ReadOpts::default()).unwrap().rows
    }

    #[test]
    fn csv_semicolon_with_header() {
        let t = read("ФИО;Группа\nКаримов Азиз Бахтиёр угли;ЗФ-21\nАлиева Нигора;ЗФ-21\n".as_bytes(), ReadOpts::default()).unwrap();
        assert_eq!(t.delim, Some(b';'));
        assert_eq!(t.enc, Some(Enc::Utf8));
        let m = guess(&t.rows);
        assert_eq!(m.cols, vec![Field::Fio, Field::Group]);
        assert_eq!(m.start, 1);
        let c = extract(&t.rows, &m);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].last, "Каримов");
        assert_eq!(c[0].middle.as_deref(), Some("Бахтиёр угли"));
        assert_eq!(c[0].group.as_deref(), Some("ЗФ-21"));
        assert_eq!(c[0].line, 2);
        assert_eq!(c[1].middle, None);
    }

    #[test]
    fn cp1251_and_comma() {
        let (bytes, _, _) = encoding_rs::WINDOWS_1251.encode("Фамилия,Имя,Отчество\nИванов,Пётр,Сергеевич\n");
        let t = read(&bytes, ReadOpts::default()).unwrap();
        assert_eq!(t.enc, Some(Enc::Cp1251));
        assert_eq!(t.delim, Some(b','));
        let m = guess(&t.rows);
        assert_eq!(m.cols, vec![Field::Last, Field::First, Field::Middle]);
        assert_eq!(extract(&t.rows, &m)[0].first, "Пётр");
    }

    #[test]
    fn no_header_guess_by_content() {
        let r = rows("1\tKarimov Aziz\tZF-21\tkarimov.a\n2\tAliyeva Nigora\tZF-21\taliyeva.n\n");
        let m = guess(&r);
        assert_eq!(m.cols, vec![Field::Skip, Field::Fio, Field::Group, Field::Login]);
        assert_eq!(m.start, 0);
        let r = rows("Каримов;Азиз;ЗФ-21\nАлиева;Нигора;ЗФ-21\n");
        assert_eq!(guess(&r).cols, vec![Field::Last, Field::First, Field::Group]);
    }

    #[test]
    fn title_row_above_header() {
        let r = rows("Список группы ЗФ-21;;\n№;Ф.И.О.;Guruh\n1;Каримов Азиз;ЗФ-21\n");
        let m = guess(&r);
        assert_eq!(m.start, 2);
        assert_eq!(m.cols, vec![Field::Skip, Field::Fio, Field::Group]);
    }

    #[test]
    fn problems() {
        let r = rows("ФИО;Логин\nКаримов;\nАлиева Нигора;Bad Login\nИванов Пётр;\nиванов пётр;\nСидоров Иван;a.b\nПетров Иван;a.b\n;\n");
        let c = extract(&r, &guess(&r));
        let p: Vec<_> = c.iter().map(|x| x.problem).collect();
        assert_eq!(
            p,
            vec![Some("imp-err-fio"), Some("imp-err-login"), None, Some("imp-err-dup"), None, Some("imp-err-login-dup")]
        );
    }

    #[test]
    fn xlsx_roundtrip() {
        let x = passwords_xlsx(&["ФИО".into(), "Группа".into()], &[vec!["Каримов Азиз".into(), "ЗФ-21".into()]]).unwrap();
        let t = read(&x, ReadOpts::default()).unwrap();
        assert_eq!(t.sheets.len(), 1);
        assert_eq!(t.rows[1], vec!["Каримов Азиз", "ЗФ-21"]);
        assert_eq!(guess(&t.rows).cols, vec![Field::Fio, Field::Group]);
    }

    #[test]
    fn limits() {
        assert_eq!(read(&vec![b'a'; MAX_BYTES + 1], ReadOpts::default()).unwrap_err(), ReadError::TooBig);
        assert_eq!(read(b"\n\n;;\n", ReadOpts::default()).unwrap_err(), ReadError::Empty);
        let big: String = (0..1200).map(|i| format!("Иванов{i} Пётр\n")).collect();
        let t = read(big.as_bytes(), ReadOpts::default()).unwrap();
        assert!(t.truncated);
        assert_eq!(t.rows.len(), MAX_ROWS + 1);
    }
}
