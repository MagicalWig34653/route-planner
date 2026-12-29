//! Measures how much is stored on the server and in S3, so the operator notices early when it gets tight.

use crate::error::{Error, Result};
use crate::mapfiles::PREFIX;
use crate::storage_admin::files_of;
use crate::web::App;
use futures::TryStreamExt;
use object_store::{ObjectStore, path::Path};
use serde_json::{Value, json};
use sqlx::{MySqlPool, Row};
use std::time::Duration;

async fn note(db: &MySqlPool, kind: &str, bytes: u64) -> Result<()> {
    sqlx::query(
        "INSERT INTO storage_use (month, kind, bytes) VALUES (DATE_FORMAT(UTC_TIMESTAMP(), '%Y-%m'), ?, ?) \
         ON DUPLICATE KEY UPDATE bytes = VALUES(bytes)",
    )
    .bind(kind)
    .bind(bytes)
    .execute(db)
    .await?;
    Ok(())
}

/// Notes the numbers of this month. S3 comes last: if it does not answer, what was measured before stays.
async fn measure(app: &App) -> Result<()> {
    let database: u64 = sqlx::query_scalar(
        "SELECT CAST(COALESCE(SUM(data_length + index_length), 0) AS UNSIGNED) \
         FROM information_schema.tables WHERE table_schema = DATABASE()",
    )
    .fetch_one(&app.db)
    .await?;
    note(&app.db, "database", database).await?;
    let pictures: u64 = sqlx::query_scalar(
        "SELECT CAST(COALESCE(SUM(size), 0) AS UNSIGNED) FROM pictures WHERE store = 's3'",
    )
    .fetch_one(&app.db)
    .await?;
    note(&app.db, "pictures_s3", pictures).await?;
    let folder = app.config.data_dir.clone();
    let files = tokio::task::spawn_blocking(move || files_of(&folder))
        .await
        .map_err(|e| Error::Internal(format!("map files: {e}")))?
        // Without the folder there are none on the server.
        .unwrap_or_default();
    note(
        &app.db,
        "map_folder",
        files.iter().map(|(_, size)| size).sum(),
    )
    .await?;
    let maps = match &app.storage.state().await?.s3 {
        Some(s3) => s3
            .list(Some(&Path::from(PREFIX)))
            .try_fold(0, |sum, file| async move { Ok(sum + file.size) })
            .await
            .map_err(|e| Error::Internal(format!("map files in s3: {e}")))?,
        None => 0,
    };
    note(&app.db, "map_s3", maps).await
}

/// Measures, but nobody waits long for an S3 service that does not answer.
pub async fn refresh(app: &App) {
    match tokio::time::timeout(Duration::from_secs(4), measure(app)).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => tracing::warn!("storage not measured: {e}"),
        Err(_) => tracing::warn!("storage not measured: S3 takes too long"),
    }
}

pub async fn regularly(app: App) {
    loop {
        refresh(&app).await;
        tokio::time::sleep(Duration::from_secs(3600)).await;
    }
}

/// The last twelve months, and what there is now.
pub async fn show(app: &App) -> Result<Value> {
    let months = sqlx::query(
        "SELECT month, \
         CAST(SUM(IF(kind IN ('database', 'map_folder'), bytes, 0)) AS UNSIGNED) AS server, \
         CAST(SUM(IF(kind IN ('map_s3', 'pictures_s3'), bytes, 0)) AS UNSIGNED) AS s3, \
         CAST(SUM(IF(kind = 'database', bytes, 0)) AS UNSIGNED) AS db, \
         CAST(SUM(IF(kind = ?, bytes, 0)) AS UNSIGNED) AS map \
         FROM storage_use GROUP BY month ORDER BY month DESC LIMIT 12",
    )
    .bind(if app.storage.state().await?.map_in_s3 {
        "map_s3"
    } else {
        "map_folder"
    })
    .fetch_all(&app.db)
    .await?;
    let now = |column: &str| -> Result<u64> {
        Ok(match months.first() {
            Some(month) => month.try_get(column)?,
            None => 0,
        })
    };
    Ok(json!({
        "database_bytes": now("db")?,
        "map_bytes": now("map")?,
        "months": months
            .iter()
            .map(|r| {
                Ok(json!({
                    "month": r.try_get::<String, _>("month")?,
                    "server_bytes": r.try_get::<u64, _>("server")?,
                    "s3_bytes": r.try_get::<u64, _>("s3")?,
                }))
            })
            .collect::<Result<Vec<_>>>()?,
    }))
}
