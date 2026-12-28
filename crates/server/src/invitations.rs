//! Links that lead to an account. Each works once and for a limited time; the database only knows a digest.

use crate::crypto::{digest, secret};
use crate::error::{Error, Result};
use crate::sites;
use serde::{Deserialize, Serialize};
use sqlx::{MySqlConnection, MySqlExecutor, MySqlPool};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// From the command line of the server, as long as there is no admin.
    FirstAdmin,
    /// An admin invites somebody.
    Invite,
    /// Somebody registered on their own and confirms the address.
    Registration,
    /// Somebody who cannot sign in any more gets a new way in.
    Setup,
}

impl TryFrom<String> for Kind {
    type Error = String;

    fn try_from(stored: String) -> std::result::Result<Self, String> {
        [
            Kind::FirstAdmin,
            Kind::Invite,
            Kind::Registration,
            Kind::Setup,
        ]
        .into_iter()
        .find(|k| k.stored() == stored)
        .ok_or(stored)
    }
}

impl Kind {
    fn stored(self) -> &'static str {
        match self {
            Kind::FirstAdmin => "first_admin",
            Kind::Invite => "invite",
            Kind::Registration => "registration",
            Kind::Setup => "setup",
        }
    }

    fn minutes(self) -> u32 {
        match self {
            Kind::FirstAdmin | Kind::Setup => 60,
            Kind::Registration => 24 * 60,
            Kind::Invite => 14 * 24 * 60,
        }
    }

    fn page(self) -> &'static str {
        match self {
            Kind::FirstAdmin | Kind::Setup => "setup",
            Kind::Invite | Kind::Registration => "invite",
        }
    }
}

#[derive(Clone, Debug, sqlx::FromRow)]
pub struct Invitation {
    pub id: u64,
    #[sqlx(try_from = "String")]
    pub kind: Kind,
    pub user_id: Option<u64>,
    pub email: Option<String>,
    pub was_mailed: bool,
    pub invited_by: Option<String>,
}

const OPEN: &str = "SELECT i.id, i.kind, i.user_id, i.email, i.was_mailed, u.name AS invited_by FROM invitations i \
    LEFT JOIN users u ON u.id = i.created_by WHERE i.used_at IS NULL AND i.expires_at > UTC_TIMESTAMP() \
    AND (i.kind <> 'first_admin' OR NOT EXISTS (SELECT 1 FROM users a WHERE a.is_admin)) \
    AND (i.user_id IS NULL OR EXISTS (SELECT 1 FROM users b WHERE b.id = i.user_id AND NOT b.is_blocked)) AND";

pub async fn by_token(db: impl MySqlExecutor<'_>, token: &str) -> Result<Invitation> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{OPEN} i.token_hash = ?")))
        .bind(digest(token))
        .fetch_optional(db)
        .await?
        .ok_or(Error::NotFound)
}

pub async fn by_id(db: impl MySqlExecutor<'_>, id: u64) -> Result<Invitation> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{OPEN} i.id = ?")))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(Error::NotFound)
}

/// Uses it up. Of two people with the same link only one gets through.
pub async fn use_up(db: &mut MySqlConnection, id: u64) -> Result<Invitation> {
    let found = by_id(&mut *db, id).await?;
    let used = sqlx::query(
        "UPDATE invitations SET used_at = UTC_TIMESTAMP() WHERE id = ? AND used_at IS NULL",
    )
    .bind(id)
    .execute(db)
    .await?;
    if used.rows_affected() == 1 {
        Ok(found)
    } else {
        Err(Error::NotFound)
    }
}

pub struct New {
    pub kind: Kind,
    pub user_id: Option<u64>,
    pub email: Option<String>,
    pub created_by: Option<u64>,
}

pub struct Created {
    pub id: u64,
    pub link: String,
}

/// A new link. For the first admin and for a new way in, older ones stop working.
pub async fn create(db: &MySqlPool, new: New) -> Result<Created> {
    let token = secret();
    let mut tx = db.begin().await?;
    if matches!(new.kind, Kind::FirstAdmin | Kind::Setup) {
        sqlx::query("DELETE FROM invitations WHERE kind = ? AND user_id <=> ? AND used_at IS NULL")
            .bind(new.kind.stored())
            .bind(new.user_id)
            .execute(&mut *tx)
            .await?;
    }
    let id = sqlx::query(
        "INSERT INTO invitations (kind, token_hash, user_id, email, created_by, created_at, expires_at) \
         VALUES (?, ?, ?, ?, ?, UTC_TIMESTAMP(), UTC_TIMESTAMP() + INTERVAL ? MINUTE)",
    )
    .bind(new.kind.stored())
    .bind(digest(&token))
    .bind(new.user_id)
    .bind(new.email)
    .bind(new.created_by)
    .bind(new.kind.minutes())
    .execute(&mut *tx)
    .await?
    .last_insert_id();
    tx.commit().await?;
    // Behind the "#", so that it shows up in no log and is sent to nobody.
    let origin = sites::current(db).await?.origin;
    let link = format!("{origin}/{}#{token}", new.kind.page());
    Ok(Created { id, link })
}

/// Somebody stops being an admin: the links they made stop working too.
pub async fn withdraw_from(db: impl MySqlExecutor<'_>, admin_id: u64) -> Result<()> {
    sqlx::query("DELETE FROM invitations WHERE created_by = ? AND used_at IS NULL")
        .bind(admin_id)
        .execute(db)
        .await?;
    Ok(())
}

/// The link went out by mail: whoever uses it owns the address.
pub async fn mailed(db: &MySqlPool, id: u64) -> Result<()> {
    sqlx::query("UPDATE invitations SET was_mailed = TRUE WHERE id = ?")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}
