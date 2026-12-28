//! Things that take more than one request. The browser holds a random token, the database what belongs to it.
//! A flow belongs to one address, allows five wrong codes, and ends when it succeeds or runs out.

use crate::crypto::{digest, secret};
use crate::error::{Error, Result};
use crate::sites::Site;
use crate::web::App;
use serde::Serialize;
use serde::de::DeserializeOwned;
use sqlx::{MySqlExecutor, Row};

const MAX_ATTEMPTS: u32 = 5;

pub struct Flow<T> {
    hash: String,
    kind: &'static str,
    pub user_id: Option<u64>,
    pub data: T,
}

fn over() -> Error {
    Error::Invalid(
        "Das hat zu lange gedauert oder es waren zu viele Versuche. Bitte fang noch einmal an."
            .into(),
    )
}

fn place(hash: &str) -> String {
    format!("flow:{hash}")
}

pub async fn open<T: Serialize>(
    app: &App,
    site: &Site,
    kind: &'static str,
    user_id: Option<u64>,
    minutes: u32,
    data: &T,
) -> Result<String> {
    let token = secret();
    let hash = digest(&token);
    let sealed = app
        .config
        .key
        .encrypt(&place(&hash), &serde_json::to_vec(data)?)?;
    sqlx::query(
        "INSERT INTO flows (token_hash, kind, site_id, user_id, data, expires_at) \
         VALUES (?, ?, ?, ?, ?, UTC_TIMESTAMP() + INTERVAL ? MINUTE)",
    )
    .bind(&hash)
    .bind(kind)
    .bind(site.id)
    .bind(user_id)
    .bind(sealed)
    .bind(minutes)
    .execute(&app.db)
    .await?;
    Ok(token)
}

pub async fn load<T: DeserializeOwned>(
    app: &App,
    site: &Site,
    kind: &'static str,
    token: &str,
) -> Result<Flow<T>> {
    let hash = digest(token);
    let row = sqlx::query(
        "SELECT user_id, data FROM flows WHERE token_hash = ? AND kind = ? AND site_id = ? AND attempts <= ? \
         AND expires_at > UTC_TIMESTAMP()",
    )
    .bind(&hash)
    .bind(kind)
    .bind(site.id)
    .bind(MAX_ATTEMPTS)
    .fetch_optional(&app.db)
    .await?
    .ok_or_else(over)?;
    let sealed: Vec<u8> = row.try_get("data")?;
    let plain = app.config.key.decrypt(&place(&hash), &sealed)?;
    Ok(Flow {
        kind,
        user_id: row.try_get("user_id")?,
        data: serde_json::from_slice(&plain)?,
        hash,
    })
}

/// Like `load`, but counts first: for every answer that could be guessed.
pub async fn attempt<T: DeserializeOwned>(
    app: &App,
    site: &Site,
    kind: &'static str,
    token: &str,
) -> Result<Flow<T>> {
    let counted = sqlx::query(
        "UPDATE flows SET attempts = attempts + 1 WHERE token_hash = ? AND kind = ? AND site_id = ? AND attempts < ?",
    )
    .bind(digest(token))
    .bind(kind)
    .bind(site.id)
    .bind(MAX_ATTEMPTS)
    .execute(&app.db)
    .await?;
    if counted.rows_affected() != 1 {
        return Err(over());
    }
    load(app, site, kind, token).await
}

/// Loads and ends it, whatever comes next.
pub async fn take<T: DeserializeOwned>(
    app: &App,
    site: &Site,
    kind: &'static str,
    token: &str,
) -> Result<Flow<T>> {
    let flow = load(app, site, kind, token).await?;
    flow.end(&app.db).await?;
    Ok(flow)
}

impl<T: Serialize> Flow<T> {
    fn sealed<D: Serialize>(&self, app: &App, data: &D) -> Result<Vec<u8>> {
        app.config
            .key
            .encrypt(&place(&self.hash), &serde_json::to_vec(data)?)
    }

    pub async fn save(&self, app: &App) -> Result<()> {
        sqlx::query("UPDATE flows SET data = ? WHERE token_hash = ?")
            .bind(self.sealed(app, &self.data)?)
            .bind(&self.hash)
            .execute(&app.db)
            .await?;
        Ok(())
    }

    /// Turns this flow into its next step, with new content and its own time and attempts.
    pub async fn advance<D: Serialize>(
        &self,
        app: &App,
        kind: &'static str,
        minutes: u32,
        data: &D,
    ) -> Result<()> {
        let done = sqlx::query(
            "UPDATE flows SET kind = ?, data = ?, attempts = 0, expires_at = UTC_TIMESTAMP() + INTERVAL ? MINUTE \
             WHERE token_hash = ? AND kind = ?",
        )
        .bind(kind)
        .bind(self.sealed(app, data)?)
        .bind(minutes)
        .bind(&self.hash)
        .bind(self.kind)
        .execute(&app.db)
        .await?;
        if done.rows_affected() == 1 {
            Ok(())
        } else {
            Err(over())
        }
    }
}

impl<T> Flow<T> {
    /// Ends the flow. Of two requests at the same time only one gets through.
    pub async fn end(&self, db: impl MySqlExecutor<'_>) -> Result<()> {
        let done = sqlx::query("DELETE FROM flows WHERE token_hash = ? AND kind = ?")
            .bind(&self.hash)
            .bind(self.kind)
            .execute(db)
            .await?;
        if done.rows_affected() == 1 {
            Ok(())
        } else {
            Err(over())
        }
    }

    /// Ties a value to this flow.
    pub fn name(&self) -> &str {
        &self.hash
    }
}
