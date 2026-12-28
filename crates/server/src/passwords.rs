//! Passwords with an authenticator app, and recovery codes.

use crate::crypto::{DataKey, random_bytes};
use crate::error::{Error, Result};
use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use hmac::{Hmac, KeyInit, Mac};
use sqlx::{MySqlConnection, MySqlExecutor, MySqlPool};
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::Semaphore;

const MIN_LENGTH: usize = 12;
const MAX_LENGTH: usize = 200;
pub const RECOVERY_CODES: usize = 10;

/// Each check takes 19 MB and a core; more at once would starve everything else.
static CHECKS: Semaphore = Semaphore::const_new(4);

/// Compared against when there is no account, so that the answer takes as long.
static NOBODY: LazyLock<String> = LazyLock::new(|| {
    Argon2::default()
        .hash_password(&random_bytes::<32>())
        .expect("default parameters are valid")
        .to_string()
});

async fn busy<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    let _slot = CHECKS.acquire().await.expect("never closed");
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| Error::Internal(e.to_string()))
}

pub fn check_rules(password: &str, email: &str) -> Result<()> {
    let length = password.chars().count();
    if length < MIN_LENGTH {
        return Err(Error::Field(
            "password",
            "Das Passwort braucht mindestens 12 Zeichen.".into(),
        ));
    }
    if length > MAX_LENGTH {
        return Err(Error::Field(
            "password",
            "Das Passwort darf höchstens 200 Zeichen haben.".into(),
        ));
    }
    let first = password.chars().next();
    if password.to_lowercase() == email || password.chars().all(|c| Some(c) == first) {
        return Err(Error::Field(
            "password",
            "Dieses Passwort ist zu leicht zu erraten.".into(),
        ));
    }
    Ok(())
}

pub async fn hash(password: String) -> Result<String> {
    busy(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|h| h.to_string())
    })
    .await?
    .map_err(|e| Error::Internal(e.to_string()))
}

/// `None`: there is nothing to compare with, but it takes the same time.
pub async fn verify(password: String, stored: Option<String>) -> Result<bool> {
    if password.len() > MAX_LENGTH * 4 {
        return Ok(false);
    }
    busy(move || {
        let known = stored.is_some();
        let stored = stored.unwrap_or_else(|| NOBODY.clone());
        let matches = PasswordHash::new(&stored).is_ok_and(|h| {
            Argon2::default()
                .verify_password(password.as_bytes(), &h)
                .is_ok()
        });
        matches && known
    })
    .await
}

const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

pub fn base32(bytes: &[u8]) -> String {
    let (mut out, mut bits, mut n) = (String::new(), 0u32, 0);
    for b in bytes {
        bits = bits << 8 | u32::from(*b);
        n += 8;
        while n >= 5 {
            n -= 5;
            out.push(BASE32[(bits >> n & 31) as usize] as char);
        }
    }
    if n > 0 {
        out.push(BASE32[(bits << (5 - n) & 31) as usize] as char);
    }
    out
}

pub fn new_totp_secret() -> [u8; 20] {
    random_bytes()
}

fn totp(secret: &[u8], step: i64) -> String {
    let mut mac = <Hmac<sha1::Sha1> as KeyInit>::new_from_slice(secret).expect("any length");
    mac.update(&step.to_be_bytes());
    let h = mac.finalize().into_bytes();
    let o = (h[19] & 15) as usize;
    let v = u32::from_be_bytes([h[o] & 0x7f, h[o + 1], h[o + 2], h[o + 3]]);
    format!("{:06}", v % 1_000_000)
}

/// The half minute a code belongs to. One to either side is allowed, clocks are never exact.
pub fn totp_step(secret: &[u8], code: &str) -> Option<i64> {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    step_at(secret, &code, now / 30)
}

fn step_at(secret: &[u8], code: &str, now: i64) -> Option<i64> {
    (now - 1..=now + 1).find(|step| totp(secret, *step) == code)
}

fn totp_place(user_id: u64) -> String {
    format!("totp:{user_id}")
}

pub async fn set_login(
    db: impl MySqlExecutor<'_>,
    key: &DataKey,
    user_id: u64,
    password_hash: &str,
    secret: &[u8],
    step: i64,
) -> Result<()> {
    sqlx::query(
        "REPLACE INTO password_logins (user_id, password_hash, totp_secret, last_step) VALUES (?, ?, ?, ?)",
    )
    .bind(user_id)
    .bind(password_hash)
    .bind(key.encrypt(&totp_place(user_id), secret)?)
    .bind(step)
    .execute(db)
    .await?;
    Ok(())
}

/// Whether the code of the authenticator app is right and was not used before.
pub async fn use_totp(db: &MySqlPool, key: &DataKey, user_id: u64, code: &str) -> Result<bool> {
    let sealed: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT totp_secret FROM password_logins WHERE user_id = ?")
            .bind(user_id)
            .fetch_optional(db)
            .await?;
    let Some(sealed) = sealed else {
        return Ok(false);
    };
    let secret = key.decrypt(&totp_place(user_id), &sealed)?;
    let Some(step) = totp_step(&secret, code) else {
        return Ok(false);
    };
    let used =
        sqlx::query("UPDATE password_logins SET last_step = ? WHERE user_id = ? AND last_step < ?")
            .bind(step)
            .bind(user_id)
            .bind(step)
            .execute(db)
            .await?;
    Ok(used.rows_affected() == 1)
}

/// Without letters and digits that look alike.
const CODE_LETTERS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

fn new_recovery_code() -> String {
    let letters: Vec<char> = random_bytes::<12>()
        .iter()
        .map(|b| CODE_LETTERS[(b & 31) as usize] as char)
        .collect();
    let parts: Vec<String> = letters.chunks(4).map(|c| c.iter().collect()).collect();
    parts.join("-")
}

fn code_hash(key: &DataKey, user_id: u64, code: &str) -> String {
    let code: String = code
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_uppercase();
    key.digest("recovery-code", &format!("{user_id}:{code}"))
}

/// Ten new codes; the old ones stop working. They are shown once and never again.
pub async fn renew_recovery_codes(
    db: &mut MySqlConnection,
    key: &DataKey,
    user_id: u64,
) -> Result<Vec<String>> {
    sqlx::query("DELETE FROM recovery_codes WHERE user_id = ?")
        .bind(user_id)
        .execute(&mut *db)
        .await?;
    let codes: Vec<String> = (0..RECOVERY_CODES).map(|_| new_recovery_code()).collect();
    for code in &codes {
        sqlx::query("INSERT INTO recovery_codes (user_id, code_hash) VALUES (?, ?)")
            .bind(user_id)
            .bind(code_hash(key, user_id, code))
            .execute(&mut *db)
            .await?;
    }
    Ok(codes)
}

pub async fn use_recovery_code(
    db: impl MySqlExecutor<'_>,
    key: &DataKey,
    user_id: u64,
    code: &str,
) -> Result<bool> {
    let used = sqlx::query("DELETE FROM recovery_codes WHERE user_id = ? AND code_hash = ?")
        .bind(user_id)
        .bind(code_hash(key, user_id, code))
        .execute(db)
        .await?;
    Ok(used.rows_affected() == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_follow_the_standard() {
        // RFC 6238, appendix B, last six digits.
        let secret = b"12345678901234567890";
        assert_eq!(totp(secret, 59 / 30), "287082");
        assert_eq!(totp(secret, 1_111_111_109 / 30), "081804");
        assert_eq!(base32(secret), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
    }

    #[test]
    fn a_code_counts_for_its_half_minute_and_one_to_either_side() {
        let secret = new_totp_secret();
        let code = totp(&secret, 1000);
        assert_eq!(step_at(&secret, &code, 1001), Some(1000));
        assert_eq!(step_at(&secret, &code, 999), Some(1000));
        if totp(&secret, 1002) != code && totp(&secret, 1003) != code {
            assert_eq!(step_at(&secret, &code, 1002), None);
        }
    }

    #[test]
    fn weak_passwords() {
        for bad in ["short", "aaaaaaaaaaaaaaa", "tom.long@example.org"] {
            assert!(check_rules(bad, "tom.long@example.org").is_err(), "{bad}");
        }
        assert!(check_rules("Grüße vom Deister", "tom@example.org").is_ok());
    }
}
