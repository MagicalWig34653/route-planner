//! Pictures: in the database, or in S3. They move in both directions while the service runs, one after the other:
//! copy, compare, switch over, and only then remove the old one. Every step can break off without a loss.

use crate::crypto::{hex, random_bytes};
use crate::error::{Error, Result};
use crate::settings;
use crate::web::App;
use bytes::Bytes;
use object_store::aws::AmazonS3;
use object_store::{ObjectStoreExt, path::Path};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Connection, MySqlConnection, MySqlExecutor, MySqlPool, Row};
use std::time::Duration;

/// Where new pictures go and old ones move to.
pub async fn target(db: impl MySqlExecutor<'_>) -> Result<&'static str> {
    let stored = settings::get(db, "picture_store").await?;
    Ok(if stored.as_deref() == Some("s3") {
        "s3"
    } else {
        "database"
    })
}

pub async fn is_paused(db: impl MySqlExecutor<'_>) -> Result<bool> {
    Ok(settings::get(db, "pictures_paused").await?.is_some())
}

/// Which objects of a person have to go; call it before their pictures are deleted. Locks them, so that none moves
/// in between and stays in S3 for good.
pub async fn leave_behind(db: impl MySqlExecutor<'_>, user_id: u64) -> Result<()> {
    sqlx::query(
        "INSERT IGNORE INTO picture_leftovers (object_key, remove_after) \
         SELECT object_key, UTC_TIMESTAMP() FROM pictures \
         WHERE user_id = ? AND object_key IS NOT NULL FOR UPDATE",
    )
    .bind(user_id)
    .execute(db)
    .await?;
    Ok(())
}

/// Puts a picture into the database. If they belong in S3 it moves there like all others: keeping it does not depend
/// on whether S3 answers right now.
pub async fn add(
    db: &mut MySqlConnection,
    user_id: u64,
    content_type: &str,
    content: &[u8],
) -> Result<u64> {
    Ok(sqlx::query(
        "INSERT INTO pictures (user_id, content_type, size, sha256, store, content, created_at) \
         VALUES (?, ?, ?, ?, 'database', ?, UTC_TIMESTAMP())",
    )
    .bind(user_id)
    .bind(content_type)
    .bind(content.len() as u32)
    .bind(hex(&Sha256::digest(content)))
    .bind(content)
    .execute(db)
    .await?
    .last_insert_id())
}

/// Content type and content.
pub async fn read(app: &App, id: u64) -> Result<(String, Bytes)> {
    let mut again = false;
    loop {
        let row: Option<(String, Option<Vec<u8>>, Option<String>)> =
            sqlx::query_as("SELECT content_type, content, object_key FROM pictures WHERE id = ?")
                .bind(id)
                .fetch_optional(&app.db)
                .await?;
        let (content_type, content, key) = row.ok_or(Error::NotFound)?;
        if let Some(content) = content {
            return Ok((content_type, content.into()));
        }
        let s3 = app.storage.s3().await?;
        match read_object(&s3, key.as_deref().unwrap_or_default()).await {
            Ok(content) => return Ok((content_type, content)),
            // It may have moved to the database between the two questions.
            Err(_) if !again => again = true,
            Err(e) => {
                tracing::warn!("picture {id}: {e}");
                return Err(Error::Unavailable(
                    "Das Bild ist gerade nicht erreichbar.".into(),
                ));
            }
        }
    }
}

pub async fn remove(db: &mut MySqlConnection, id: u64) -> Result<()> {
    sqlx::query(
        "INSERT IGNORE INTO picture_leftovers (object_key, remove_after) \
         SELECT object_key, UTC_TIMESTAMP() FROM pictures \
         WHERE id = ? AND object_key IS NOT NULL FOR UPDATE",
    )
    .bind(id)
    .execute(&mut *db)
    .await?;
    sqlx::query("DELETE FROM pictures WHERE id = ?")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn status(db: &MySqlPool) -> Result<Value> {
    let target = target(db).await?;
    let mut shown = json!({"store": target, "is_paused": is_paused(db).await?});
    // One query for both, so that a picture on its way is counted exactly once.
    let rows = sqlx::query(
        "SELECT store, COUNT(*) AS count, CAST(SUM(size) AS UNSIGNED) AS bytes, \
         CAST(SUM(has_problem) AS SIGNED) AS problems FROM pictures GROUP BY store",
    )
    .fetch_all(db)
    .await?;
    shown["left"] = json!(0);
    shown["problems"] = json!(0);
    for store in ["database", "s3"] {
        shown[store] = json!({"count": 0, "bytes": 0});
    }
    for row in rows {
        let store: String = row.try_get("store")?;
        let count: i64 = row.try_get("count")?;
        if store != target {
            shown["left"] = json!(count);
            shown["problems"] = json!(row.try_get::<i64, _>("problems")?);
        }
        shown[store] = json!({"count": count, "bytes": row.try_get::<u64, _>("bytes")?});
    }
    Ok(shown)
}

fn new_key() -> String {
    format!("pictures/{}", hex(&random_bytes::<16>()))
}

fn failed(e: object_store::Error) -> Error {
    Error::Unavailable(format!("s3: {e}").into())
}

async fn read_object(s3: &AmazonS3, key: &str) -> Result<Bytes> {
    let found = s3.get(&Path::from(key)).await.map_err(failed)?;
    found.bytes().await.map_err(failed)
}

/// Whether what arrived is what was stored.
fn is_whole(content: &[u8], sha256: &str) -> bool {
    hex(&Sha256::digest(content)) == sha256
}

async fn leftover(db: impl MySqlExecutor<'_>, key: &str, minutes: u32) -> Result<()> {
    sqlx::query(
        "REPLACE INTO picture_leftovers (object_key, remove_after) VALUES (?, UTC_TIMESTAMP() + INTERVAL ? MINUTE)",
    )
    .bind(key)
    .bind(minutes)
    .execute(db)
    .await?;
    Ok(())
}

async fn to_s3(db: &MySqlPool, s3: &AmazonS3, id: u64) -> Result<bool> {
    let row: Option<(Option<Vec<u8>>, String)> =
        sqlx::query_as("SELECT content, sha256 FROM pictures WHERE id = ? AND store = 'database'")
            .bind(id)
            .fetch_optional(db)
            .await?;
    let Some((content, sha256)) = row else {
        return Ok(true);
    };
    let Some(content) = content.filter(|c| is_whole(c, &sha256)) else {
        return Ok(false);
    };
    let key = new_key();
    // Noted first: if this breaks off, somebody still knows that the object is there.
    leftover(db, &key, 60).await?;
    s3.put(&Path::from(key.as_str()), Bytes::from(content).into())
        .await
        .map_err(failed)?;
    if !is_whole(&read_object(s3, &key).await?, &sha256) {
        return Ok(false);
    }
    let mut tx = db.begin().await?;
    let moved = sqlx::query(
        "UPDATE pictures SET store = 's3', object_key = ?, content = NULL WHERE id = ? AND store = 'database'",
    )
    .bind(&key)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if moved.rows_affected() == 1 {
        sqlx::query("DELETE FROM picture_leftovers WHERE object_key = ?")
            .bind(&key)
            .execute(&mut *tx)
            .await?;
    } else {
        // Deleted in the meantime: the copy goes in this round.
        leftover(&mut *tx, &key, 0).await?;
    }
    tx.commit().await?;
    Ok(true)
}

async fn to_database(db: &MySqlPool, s3: &AmazonS3, id: u64) -> Result<bool> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT object_key, sha256 FROM pictures WHERE id = ? AND store = 's3'")
            .bind(id)
            .fetch_optional(db)
            .await?;
    let Some((key, sha256)) = row else {
        return Ok(true);
    };
    let content = match s3.get(&Path::from(key.as_str())).await {
        Ok(found) => found.bytes().await.map_err(failed)?,
        Err(object_store::Error::NotFound { .. }) => return Ok(false),
        Err(e) => return Err(failed(e)),
    };
    if !is_whole(&content, &sha256) {
        return Ok(false);
    }
    let mut tx = db.begin().await?;
    let moved = sqlx::query(
        "UPDATE pictures SET store = 'database', content = ?, object_key = NULL WHERE id = ? AND object_key = ?",
    )
    .bind(content.as_ref())
    .bind(id)
    .bind(&key)
    .execute(&mut *tx)
    .await?;
    if moved.rows_affected() == 1 {
        leftover(&mut *tx, &key, 0).await?;
    }
    tx.commit().await?;
    Ok(true)
}

/// Removes what nobody needs any more from S3.
async fn clear_leftovers(app: &App) -> Result<()> {
    let old: Vec<String> = sqlx::query_scalar(
        "SELECT object_key FROM picture_leftovers WHERE remove_after <= UTC_TIMESTAMP() LIMIT 1000",
    )
    .fetch_all(&app.db)
    .await?;
    if old.is_empty() {
        return Ok(());
    }
    let s3 = app.storage.s3().await?;
    for key in old {
        match s3.delete(&Path::from(key.as_str())).await {
            Ok(()) | Err(object_store::Error::NotFound { .. }) => {}
            Err(e) => return Err(failed(e)),
        }
        sqlx::query("DELETE FROM picture_leftovers WHERE object_key = ?")
            .bind(&key)
            .execute(&app.db)
            .await?;
    }
    Ok(())
}

/// Moves until everything is where it belongs, or somebody pauses it.
async fn move_all(app: &App) -> Result<()> {
    loop {
        if is_paused(&app.db).await? {
            return Ok(());
        }
        let target = target(&app.db).await?;
        let next: Vec<u64> = sqlx::query_scalar(
            "SELECT id FROM pictures WHERE store <> ? AND NOT has_problem ORDER BY id LIMIT 20",
        )
        .bind(target)
        .fetch_all(&app.db)
        .await?;
        if next.is_empty() {
            return Ok(());
        }
        let s3 = app.storage.s3().await?;
        for id in next {
            let whole = match target {
                "s3" => to_s3(&app.db, &s3, id).await?,
                _ => to_database(&app.db, &s3, id).await?,
            };
            if !whole {
                tracing::error!("picture {id} is damaged and stays where it is");
                sqlx::query("UPDATE pictures SET has_problem = TRUE WHERE id = ?")
                    .bind(id)
                    .execute(&app.db)
                    .await?;
            }
        }
    }
}

async fn round(app: &App) -> Result<()> {
    // One replica at a time; the lock goes with its connection, but the database may take a moment to notice. So this
    // waits for it: whoever came away empty-handed would leave the new work lying until the next minute.
    let mut lock: MySqlConnection = app.db.acquire().await?.detach();
    let mine: Option<i64> =
        sqlx::query_scalar("SELECT GET_LOCK(CONCAT('route-planner pictures ', DATABASE()), 10)")
            .fetch_one(&mut lock)
            .await?;
    let done = if mine == Some(1) {
        match move_all(app).await {
            Ok(()) => clear_leftovers(app).await,
            e => e,
        }
    } else {
        Ok(())
    };
    lock.close().await?;
    done
}

pub async fn work(app: App) {
    loop {
        if let Err(e) = round(&app).await {
            tracing::warn!("pictures: {e}");
        }
        let _ =
            tokio::time::timeout(Duration::from_secs(60), app.pictures_changed.notified()).await;
    }
}
