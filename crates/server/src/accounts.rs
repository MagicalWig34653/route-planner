//! People: what is known about them, and the rules that keep at least one admin.

use crate::connections;
use crate::error::{Error, Result, invalid};
use crate::groups;
use crate::invitations;
use crate::passkeys::{self, Passkey, Uuid};
use crate::passwords;
use crate::pictures;
use crate::sites::Site;
use crate::web::App;
use sqlx::{MySqlConnection, MySqlExecutor};

#[derive(Clone, Debug, sqlx::FromRow)]
pub struct User {
    pub id: u64,
    handle: Vec<u8>,
    pub name: String,
    pub email: String,
    pub is_admin: bool,
}

const COLUMNS: &str =
    "SELECT id, handle, name, email, is_admin FROM users WHERE NOT is_blocked AND";

impl User {
    pub fn handle(&self) -> Result<Uuid> {
        Uuid::from_slice(&self.handle).map_err(|e| Error::Internal(e.to_string()))
    }
}

/// Without blocked ones: they cannot do anything.
pub async fn by_id(db: impl MySqlExecutor<'_>, id: u64) -> Result<Option<User>> {
    Ok(
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{COLUMNS} id = ?")))
            .bind(id)
            .fetch_optional(db)
            .await?,
    )
}

pub async fn by_email(db: impl MySqlExecutor<'_>, email: &str) -> Result<Option<User>> {
    Ok(
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{COLUMNS} email = ?")))
            .bind(email)
            .fetch_optional(db)
            .await?,
    )
}

pub async fn email_taken(db: impl MySqlExecutor<'_>, email: &str) -> Result<bool> {
    let found: Option<u64> = sqlx::query_scalar("SELECT id FROM users WHERE email = ?")
        .bind(email)
        .fetch_optional(db)
        .await?;
    Ok(found.is_some())
}

pub fn valid_name(text: &str) -> Result<String> {
    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(crate::drawing::is_unseen) {
        return Err(Error::Field(
            "name",
            "Trage einen Namen mit höchstens 80 Zeichen ein.".into(),
        ));
    }
    Ok(name)
}

pub fn email_is_taken() -> Error {
    Error::Field("email", "Zu dieser Adresse gibt es schon ein Konto.".into())
}

pub struct NewUser<'a> {
    pub handle: Uuid,
    pub name: &'a str,
    pub email: &'a str,
    pub email_confirmed: bool,
    pub is_admin: bool,
}

pub async fn create(db: impl MySqlExecutor<'_>, new: NewUser<'_>) -> Result<u64> {
    let created = sqlx::query(
        "INSERT INTO users (handle, name, email, email_confirmed, is_admin, created_at) \
         VALUES (?, ?, ?, ?, ?, UTC_TIMESTAMP())",
    )
    .bind(new.handle.as_bytes().as_slice())
    .bind(new.name)
    .bind(new.email)
    .bind(new.email_confirmed)
    .bind(new.is_admin)
    .execute(db)
    .await;
    match created {
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Err(email_is_taken()),
        Err(e) => Err(e.into()),
        Ok(done) => Ok(done.last_insert_id()),
    }
}

/// Changes to who is an admin wait for each other, so that two of them cannot remove the last two admins.
pub async fn lock_admins(db: &mut MySqlConnection) -> Result<()> {
    sqlx::query("SELECT value FROM server_settings WHERE name = 'public_url' FOR UPDATE")
        .execute(db)
        .await?;
    Ok(())
}

pub async fn has_admin(db: impl MySqlExecutor<'_>) -> Result<bool> {
    let found: Option<u64> = sqlx::query_scalar("SELECT id FROM users WHERE is_admin LIMIT 1")
        .fetch_optional(db)
        .await?;
    Ok(found.is_some())
}

/// Call with `lock_admins` held, before `id` stops being an admin who can sign in.
pub async fn keep_an_admin(db: &mut MySqlConnection, id: u64) -> Result<()> {
    let is_admin: Option<bool> = sqlx::query_scalar("SELECT is_admin FROM users WHERE id = ?")
        .bind(id)
        .fetch_optional(&mut *db)
        .await?;
    if is_admin != Some(true) {
        return Ok(());
    }
    let others: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM users WHERE is_admin AND NOT is_blocked AND id <> ?",
    )
    .bind(id)
    .fetch_one(db)
    .await?;
    if others == 0 {
        return invalid(
            "Es muss mindestens ein Admin übrig bleiben. Mache zuerst jemand anderen zum Admin.",
        );
    }
    Ok(())
}

/// Everything of a person goes with them. `by_themselves`: they are asked to hand on the groups they lead alone,
/// while an admin's deletion hands them on by itself.
pub async fn delete(app: &App, id: u64, by_themselves: bool) -> Result<()> {
    let mut tx = app.db.begin().await?;
    lock_admins(&mut tx).await?;
    keep_an_admin(&mut tx, id).await?;
    groups::hand_on(&mut tx, id, by_themselves, true).await?;
    pictures::leave_behind(&mut *tx, id).await?;
    invitations::withdraw_from(&mut *tx, id).await?;
    let done = sqlx::query("DELETE FROM users WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() != 1 {
        return Err(Error::NotFound);
    }
    tx.commit().await?;
    app.pictures_changed.notify_one();
    Ok(())
}

pub async fn has_password(db: impl MySqlExecutor<'_>, user_id: u64) -> Result<bool> {
    let found: Option<u64> =
        sqlx::query_scalar("SELECT user_id FROM password_logins WHERE user_id = ?")
            .bind(user_id)
            .fetch_optional(db)
            .await?;
    Ok(found.is_some())
}

pub async fn password_hash(db: impl MySqlExecutor<'_>, user_id: u64) -> Result<Option<String>> {
    Ok(
        sqlx::query_scalar("SELECT password_hash FROM password_logins WHERE user_id = ?")
            .bind(user_id)
            .fetch_optional(db)
            .await?,
    )
}

/// What somebody signs in with from now on.
pub enum Login {
    Passkey(Box<Passkey>, String),
    Password {
        hash: String,
        secret: Vec<u8>,
        step: i64,
    },
}

/// Stores the way in and hands out recovery codes. Admins get none: they use passkeys only.
pub async fn set_up_login(
    app: &App,
    db: &mut MySqlConnection,
    site: &Site,
    user_id: u64,
    is_admin: bool,
    login: &Login,
) -> Result<Option<Vec<String>>> {
    let key = &app.config.key;
    match login {
        Login::Passkey(passkey, name) => {
            passkeys::add(&mut *db, user_id, site, name, passkey).await?
        }
        Login::Password { hash, secret, step } => {
            passwords::set_login(&mut *db, key, user_id, hash, secret, *step).await?
        }
    }
    if is_admin {
        return Ok(None);
    }
    Ok(Some(
        passwords::renew_recovery_codes(db, key, user_id).await?,
    ))
}

/// After a new password or address: links and codes sent before open nothing any more.
pub async fn void_sent_links(db: &mut MySqlConnection, user_id: u64) -> Result<()> {
    for sql in [
        "DELETE FROM flows WHERE user_id = ?",
        "DELETE FROM invitations WHERE user_id = ? AND used_at IS NULL",
    ] {
        sqlx::query(sql).bind(user_id).execute(&mut *db).await?;
    }
    Ok(())
}

/// Before the sign-in is set up again: nothing old opens the account any more.
pub async fn clear_logins(db: &mut MySqlConnection, user_id: u64) -> Result<()> {
    for sql in [
        "DELETE FROM passkeys WHERE user_id = ?",
        "DELETE FROM password_logins WHERE user_id = ?",
        "DELETE FROM recovery_codes WHERE user_id = ?",
        "DELETE FROM sessions WHERE user_id = ?",
        "DELETE FROM flows WHERE user_id = ?",
    ] {
        sqlx::query(sql).bind(user_id).execute(&mut *db).await?;
    }
    connections::end_all(db, user_id).await
}

/// Remembers the country; tells whether it is a new one.
pub async fn is_new_country(
    db: impl MySqlExecutor<'_>,
    user_id: u64,
    country: &str,
) -> Result<bool> {
    let added = sqlx::query("INSERT IGNORE INTO known_countries (user_id, country) VALUES (?, ?)")
        .bind(user_id)
        .bind(country)
        .execute(db)
        .await?;
    Ok(added.rows_affected() == 1)
}

pub async fn knows_country(
    db: impl MySqlExecutor<'_>,
    user_id: u64,
    country: &str,
) -> Result<bool> {
    let found: Option<String> =
        sqlx::query_scalar("SELECT country FROM known_countries WHERE user_id = ? AND country = ?")
            .bind(user_id)
            .bind(country)
            .fetch_optional(db)
            .await?;
    Ok(found.is_some())
}
