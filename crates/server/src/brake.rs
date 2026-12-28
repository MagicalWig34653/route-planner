//! Limits per sender, shared by all replicas through the database.

use crate::crypto::digest;
use crate::error::{Error, Result};
use sqlx::MySqlPool;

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
