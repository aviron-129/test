//! Пароли, токены, случайные значения.

use std::sync::{Arc, OnceLock};

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;

use crate::error::AppError;

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("системный генератор случайных чисел недоступен");
    b
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

pub fn hex(bytes: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(H[(b >> 4) as usize] as char);
        s.push(H[(b & 15) as usize] as char);
    }
    s
}

pub fn unhex<const N: usize>(s: &str) -> Option<[u8; N]> {
    let s = s.as_bytes();
    if s.len() != N * 2 {
        return None;
    }
    let val = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    let mut out = [0u8; N];
    for i in 0..N {
        out[i] = (val(s[2 * i])? << 4) | val(s[2 * i + 1])?;
    }
    Some(out)
}

pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && bool::from(a.ct_eq(b))
}

/// Временный пароль: три группы по три знака, например `k7Q-mR4-2xv`.
/// Алфавит без похожих знаков (0/O, 1/l/I), 9 знаков из 57 дают около 52 бит.
pub fn generate_password() -> String {
    const ALPHABET: &[u8] = b"abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut out = String::with_capacity(11);
    let mut i = 0;
    while i < 9 {
        // Отбрасываем значения, которые дали бы перекос в распределении.
        let [b] = random_bytes::<1>();
        let limit = 256 - (256 % ALPHABET.len());
        if (b as usize) >= limit {
            continue;
        }
        if i > 0 && i % 3 == 0 {
            out.push('-');
        }
        out.push(ALPHABET[b as usize % ALPHABET.len()] as char);
        i += 1;
    }
    out
}

/// argon2id тратит ~19 МБ памяти и десятки миллисекунд на хэш. Одновременно
/// считаем не больше, чем ядер, чтобы поток попыток входа не съел память.
fn hash_gate() -> &'static Arc<Semaphore> {
    static GATE: OnceLock<Arc<Semaphore>> = OnceLock::new();
    GATE.get_or_init(|| {
        let n = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2);
        Arc::new(Semaphore::new(n))
    })
}

pub async fn hash_password(password: String) -> Result<String, AppError> {
    let _permit = hash_gate()
        .acquire()
        .await
        .map_err(|_| AppError::internal("gate closed"))?;
    tokio::task::spawn_blocking(move || hash_password_sync(&password))
        .await
        .map_err(|e| AppError::internal(format!("join: {e}")))?
}

/// Временные пароли с хэшами для списка студентов. Считаем не больше четырёх
/// сразу: иначе сотни хэшей заняли бы всю очередь и память, а вход других людей ждал бы.
pub async fn issue_passwords(n: usize) -> Result<Vec<(String, String)>, AppError> {
    const AT_ONCE: usize = 4;
    let mut jobs = tokio::task::JoinSet::new();
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        if jobs.len() == AT_ONCE
            && let Some(r) = jobs.join_next().await
        {
            out.push(r.map_err(|e| AppError::internal(format!("join: {e}")))??);
        }
        jobs.spawn(async {
            let pw = generate_password();
            let h = hash_password(pw.clone()).await?;
            Ok::<_, AppError>((pw, h))
        });
    }
    while let Some(r) = jobs.join_next().await {
        out.push(r.map_err(|e| AppError::internal(format!("join: {e}")))??);
    }
    Ok(out)
}

pub fn hash_password_sync(password: &str) -> Result<String, AppError> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| AppError::internal(format!("argon2: {e}")))
}

/// Сверка пароля. Если пользователя нет, сверяем с подставным хэшем, чтобы
/// время ответа не выдавало, существует ли логин.
pub async fn verify_password(password: String, phc: Option<String>) -> Result<bool, AppError> {
    let _permit = hash_gate()
        .acquire()
        .await
        .map_err(|_| AppError::internal("gate closed"))?;
    tokio::task::spawn_blocking(move || {
        let real = phc.is_some();
        let phc = phc.unwrap_or_else(|| dummy_hash().to_owned());
        let parsed = match PasswordHash::new(&phc) {
            Ok(p) => p,
            Err(e) => return Err(AppError::internal(format!("bad stored hash: {e}"))),
        };
        let ok = Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok();
        Ok(ok && real)
    })
    .await
    .map_err(|e| AppError::internal(format!("join: {e}")))?
}

fn dummy_hash() -> &'static str {
    static H: OnceLock<String> = OnceLock::new();
    H.get_or_init(|| hash_password_sync("dummy-password-for-timing").expect("argon2"))
}

/// Требования к новому паролю. Возвращает ключ текста ошибки.
pub fn password_problem(new: &str, login: &str) -> Option<&'static str> {
    let n = new.chars().count();
    if n < 8 {
        Some("err-password-short")
    } else if n > 128 {
        Some("err-password-long")
    } else if new.to_lowercase().contains(&login.to_lowercase()) {
        Some("err-password-login")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_password_shape() {
        for _ in 0..200 {
            let p = generate_password();
            assert_eq!(p.len(), 11);
            let parts: Vec<_> = p.split('-').collect();
            assert_eq!(parts.len(), 3);
            assert!(!p.contains(['0', 'O', '1', 'l', 'I']));
        }
    }

    #[test]
    fn hex_roundtrip() {
        let b = random_bytes::<32>();
        assert_eq!(unhex::<32>(&hex(&b)), Some(b));
        assert_eq!(unhex::<32>("zz"), None);
    }

    #[test]
    fn password_rules() {
        assert_eq!(password_problem("short", "x"), Some("err-password-short"));
        assert_eq!(
            password_problem("ivanov.a-2026", "ivanov.a"),
            Some("err-password-login")
        );
        assert_eq!(password_problem("Сосна-кедр-12", "ivanov.a"), None);
    }
}
