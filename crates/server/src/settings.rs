//! Settings of the operator, kept in the database. Secret ones are encrypted with the data key.

use crate::crypto::DataKey;
use crate::error::Result;
use sqlx::{MySqlExecutor, Row};

pub async fn get(db: impl MySqlExecutor<'_>, name: &str) -> Result<Option<String>> {
    Ok(
        sqlx::query_scalar("SELECT value FROM server_settings WHERE name = ?")
            .bind(name)
            .fetch_optional(db)
            .await?
            .flatten(),
    )
}

pub async fn set(db: impl MySqlExecutor<'_>, name: &str, value: &str) -> Result<()> {
    sqlx::query("INSERT INTO server_settings (name, value) VALUES (?, ?) ON DUPLICATE KEY UPDATE value = VALUES(value)")
        .bind(name)
        .bind(value)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn remove(db: impl MySqlExecutor<'_>, name: &str) -> Result<()> {
    sqlx::query("DELETE FROM server_settings WHERE name = ?")
        .bind(name)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn secret(
    db: impl MySqlExecutor<'_>,
    key: &DataKey,
    name: &str,
) -> Result<Option<String>> {
    let row = sqlx::query("SELECT sealed FROM server_settings WHERE name = ?")
        .bind(name)
        .fetch_optional(db)
        .await?;
    let Some(sealed) = row
        .map(|r| r.try_get::<Option<Vec<u8>>, _>(0))
        .transpose()?
        .flatten()
    else {
        return Ok(None);
    };
    let plain = key.decrypt(&format!("setting:{name}"), &sealed)?;
    Ok(Some(String::from_utf8_lossy(&plain).into_owned()))
}

pub async fn set_secret(
    db: impl MySqlExecutor<'_>,
    key: &DataKey,
    name: &str,
    value: &str,
) -> Result<()> {
    let sealed = key.encrypt(&format!("setting:{name}"), value.as_bytes())?;
    sqlx::query("INSERT INTO server_settings (name, sealed) VALUES (?, ?) ON DUPLICATE KEY UPDATE sealed = VALUES(sealed)")
        .bind(name)
        .bind(sealed)
        .execute(db)
        .await?;
    Ok(())
}
