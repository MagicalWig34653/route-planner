//! Limits per sender, shared by all replicas through the database.

use crate::crypto::DataKey;
use crate::error::{Error, Result};
use sqlx::MySqlPool;
use std::sync::OnceLock;

static KEY: OnceLock<DataKey> = OnceLock::new();

/// At the start of the service. The keys hold addresses, which a plain digest would give away to anybody with a copy
/// of the database.
pub fn keep_secret_with(key: DataKey) {
    let _ = KEY.set(key);
}

pub fn digest(sender: &str) -> String {
    KEY.get()
        .expect("set at the start")
        .digest("attempts", sender)
}

/// Counts an attempt and refuses it when `limit` were made within `minutes`. Counting comes first, so parallel
/// attempts cannot slip through; a refused attempt does not extend the wait.
pub async fn count(db: &MySqlPool, key: &str, limit: i64, minutes: u32) -> Result<()> {
    let key = digest(key);
    let id =
        sqlx::query("INSERT INTO attempts (key_hash, attempted_at) VALUES (?, UTC_TIMESTAMP(3))")
            .bind(&key)
            .execute(db)
            .await?
            .last_insert_id();
    // The row that has to expire before the next attempt fits in again.
    let wait: Option<i64> = sqlx::query_scalar(
        "SELECT TIMESTAMPDIFF(SECOND, UTC_TIMESTAMP(3), attempted_at + INTERVAL ? MINUTE) FROM attempts \
         WHERE key_hash = ? AND id < ? AND attempted_at > UTC_TIMESTAMP(3) - INTERVAL ? MINUTE \
         ORDER BY id DESC LIMIT 1 OFFSET ?",
    )
    .bind(minutes)
    .bind(&key)
    .bind(id)
    .bind(minutes)
    .bind(limit - 1)
    .fetch_optional(db)
    .await?;
    match wait {
        None => Ok(()),
        Some(seconds) => {
            sqlx::query("DELETE FROM attempts WHERE id = ?")
                .bind(id)
                .execute(db)
                .await?;
            Err(Error::TooMany {
                seconds: seconds.max(1) as u64,
            })
        }
    }
}

/// A wait that grows with every failure: none for the first five within an hour, then 5 s, 10 s, 20 s up to 5 min.
/// Counts like `count` before anything is checked; `forget` after success.
pub async fn slow_down(db: &MySqlPool, key: &str) -> Result<()> {
    let key = digest(key);
    let id =
        sqlx::query("INSERT INTO attempts (key_hash, attempted_at) VALUES (?, UTC_TIMESTAMP(3))")
            .bind(&key)
            .execute(db)
            .await?
            .last_insert_id();
    let (before, since): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(TIMESTAMPDIFF(SECOND, MAX(attempted_at), UTC_TIMESTAMP(3)), 0) FROM attempts \
         WHERE key_hash = ? AND id < ? AND attempted_at > UTC_TIMESTAMP(3) - INTERVAL 60 MINUTE",
    )
    .bind(&key)
    .bind(id)
    .fetch_one(db)
    .await?;
    let wait = match before {
        0..5 => 0,
        n => (5 << (n - 5).min(6)).min(300),
    };
    if since >= wait {
        return Ok(());
    }
    sqlx::query("DELETE FROM attempts WHERE id = ?")
        .bind(id)
        .execute(db)
        .await?;
    Err(Error::TooMany {
        seconds: (wait - since) as u64,
    })
}

/// How often `note` was called for this key within `minutes`, and seconds since the last time.
pub async fn seen(db: &MySqlPool, key: &str, minutes: u32) -> Result<(i64, i64)> {
    Ok(sqlx::query_as(
        "SELECT COUNT(*), COALESCE(TIMESTAMPDIFF(SECOND, MAX(attempted_at), UTC_TIMESTAMP(3)), 0) FROM attempts \
         WHERE key_hash = ? AND attempted_at > UTC_TIMESTAMP(3) - INTERVAL ? MINUTE",
    )
    .bind(digest(key))
    .bind(minutes)
    .fetch_one(db)
    .await?)
}

pub async fn note(db: &MySqlPool, key: &str) -> Result<()> {
    sqlx::query("INSERT INTO attempts (key_hash, attempted_at) VALUES (?, UTC_TIMESTAMP(3))")
        .bind(digest(key))
        .execute(db)
        .await?;
    Ok(())
}

pub async fn forget(db: &MySqlPool, key: &str) -> Result<()> {
    sqlx::query("DELETE FROM attempts WHERE key_hash = ?")
        .bind(digest(key))
        .execute(db)
        .await?;
    Ok(())
}
