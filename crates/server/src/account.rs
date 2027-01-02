//! One's own account: name, address, ways to sign in, devices.

use crate::accounts;
use crate::connections;
use crate::error::{Error, Result, invalid};
use crate::passkeys::{self, PasskeyAuthentication, PasskeyRegistration};
use crate::register::PendingPassword;
use crate::sessions::{self, Confirmed, SignedIn};
use crate::web::{App, Caller, Input};
use crate::{brake, flows, mail, passwords, signin};
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::Row;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/account", patch(rename).delete(remove))
        .route("/account/security", get(security))
        .route("/account/email", post(change_email))
        .route("/account/email/confirm", post(confirm_email))
        .route("/account/confirm/passkey/options", post(confirm_options))
        .route("/account/confirm/passkey", post(confirm_passkey))
        .route("/account/confirm/password", post(confirm_password))
        .route("/account/passkeys/options", post(passkey_options))
        .route("/account/passkeys", post(add_passkey))
        .route(
            "/account/passkeys/{id}",
            patch(rename_passkey).delete(remove_passkey),
        )
        .route(
            "/account/password",
            post(set_password).delete(remove_password),
        )
        .route("/account/password/confirm", post(confirm_new_password))
        .route("/account/recovery-codes", post(renew_codes))
        .route("/account/sessions/end-others", post(end_others))
        .route("/account/sessions/{id}", delete(end_session))
}

fn done() -> Json<Value> {
    Json(json!({"done": true}))
}

#[derive(Deserialize)]
struct Name {
    name: String,
}

async fn rename(
    State(app): State<App>,
    me: SignedIn,
    Input(n): Input<Name>,
) -> Result<Json<Value>> {
    sqlx::query("UPDATE users SET name = ? WHERE id = ?")
        .bind(accounts::valid_name(&n.name)?)
        .bind(me.user.id)
        .execute(&app.db)
        .await?;
    Ok(done())
}

#[derive(Deserialize)]
pub struct Sure {
    #[serde(default)]
    pub confirm: bool,
}

async fn remove(
    State(app): State<App>,
    caller: Caller,
    Confirmed(me): Confirmed,
    Input(sure): Input<Sure>,
) -> Result<Response> {
    if !sure.confirm {
        return invalid(
            "Dein Konto, deine Routen, Ausfahrten und Trainings werden gelöscht. Bitte bestätige das.",
        );
    }
    accounts::delete(&app, me.user.id, true).await?;
    mail::notify(
        &app,
        me.user.email,
        "Dein Konto wurde gelöscht",
        format!(
            "Hallo {},\n\ndein Konto beim Routenplaner, deine Routen, deine Ausfahrten und dein Training wurden gelöscht. Links für den Radcomputer gelten noch bis zu 30 Tage.",
            me.user.name
        ),
    );
    Ok((sessions::cookie(&caller.site, None)?, done()).into_response())
}

async fn security(State(app): State<App>, caller: Caller, me: SignedIn) -> Result<Json<Value>> {
    let passkeys = sqlx::query(
        "SELECT id, name, DATE_FORMAT(created_at, '%Y-%m-%dT%TZ') AS created_at, \
         DATE_FORMAT(last_used_at, '%Y-%m-%dT%TZ') AS last_used_at \
         FROM passkeys WHERE user_id = ? AND site_id = ? ORDER BY id",
    )
    .bind(me.user.id)
    .bind(caller.site.id)
    .fetch_all(&app.db)
    .await?
    .iter()
    .map(|r| {
        Ok(json!({
            "id": r.try_get::<u64, _>("id")?,
            "name": r.try_get::<String, _>("name")?,
            "created_at": r.try_get::<String, _>("created_at")?,
            "last_used_at": r.try_get::<Option<String>, _>("last_used_at")?,
        }))
    })
    .collect::<Result<Vec<_>>>()?;
    let sessions = sqlx::query(
        "SELECT id, device, country, DATE_FORMAT(last_seen_at, '%Y-%m-%dT%TZ') AS last_seen_at \
         FROM sessions WHERE user_id = ? ORDER BY last_seen_at DESC, id DESC",
    )
    .bind(me.user.id)
    .fetch_all(&app.db)
    .await?
    .iter()
    .map(|r| {
        let id: u64 = r.try_get("id")?;
        Ok(json!({
            "id": id,
            "device": r.try_get::<String, _>("device")?,
            "country": r.try_get::<String, _>("country")?,
            "last_seen_at": r.try_get::<String, _>("last_seen_at")?,
            "is_this_one": id == me.session_id,
        }))
    })
    .collect::<Result<Vec<_>>>()?;
    Ok(Json(json!({
        "passkeys": passkeys,
        "sessions": sessions,
        "has_password": accounts::has_password(&app.db, me.user.id).await?,
        "password_allowed": !me.user.is_admin && mail::is_set_up(&app).await?,
        "is_confirmed": me.is_confirmed(),
    })))
}

// Confirming again who it is.

async fn confirm_options(
    State(app): State<App>,
    caller: Caller,
    me: SignedIn,
) -> Result<Json<Value>> {
    let own = passkeys::of_user(&app.db, me.user.id, &caller.site).await?;
    let (options, state) = passkeys::start_confirmation(&caller.site, &own)?;
    let flow = flows::open(&app, &caller.site, "confirm", Some(me.user.id), 5, &state).await?;
    Ok(Json(json!({"flow": flow, "options": options})))
}

#[derive(Deserialize)]
struct Answer {
    flow: String,
    credential: Value,
    #[serde(default)]
    name: String,
}

/// A flow is only good for the person who started it.
fn own<T>(flow: &flows::Flow<T>, me: &SignedIn) -> Result<()> {
    if flow.user_id == Some(me.user.id) {
        Ok(())
    } else {
        Err(Error::NotFound)
    }
}

async fn confirm_passkey(
    State(app): State<App>,
    caller: Caller,
    me: SignedIn,
    Input(a): Input<Answer>,
) -> Result<Json<Value>> {
    let flow = flows::take::<PasskeyAuthentication>(&app, &caller.site, "confirm", &a.flow).await?;
    own(&flow, &me)?;
    let mut tx = app.db.begin().await?;
    passkeys::finish_confirmation(&mut tx, &caller.site, me.user.id, a.credential, &flow.data)
        .await?;
    tx.commit().await?;
    sessions::confirm(&app, me.session_id).await?;
    Ok(done())
}

#[derive(Deserialize)]
struct PasswordAndCode {
    password: String,
    code: String,
}

async fn confirm_password(
    State(app): State<App>,
    caller: Caller,
    me: SignedIn,
    Input(p): Input<PasswordAndCode>,
) -> Result<Json<Value>> {
    let user = signin::check_password(&app, &caller, &me.user.email, p.password).await?;
    if user.id != me.user.id {
        return Err(Error::NotFound);
    }
    signin::check_code(&app, &user, &p.code).await?;
    sessions::confirm(&app, me.session_id).await?;
    Ok(done())
}

// Address.

#[derive(Serialize, Deserialize)]
struct NewEmail {
    email: String,
    code: String,
}

#[derive(Deserialize)]
struct Email {
    email: String,
}

async fn change_email(
    State(app): State<App>,
    caller: Caller,
    Confirmed(me): Confirmed,
    Input(e): Input<Email>,
) -> Result<Json<Value>> {
    let email = mail::valid_address(&e.email)?;
    // Counted first: the answer tells whether somebody has an account.
    brake::count(&app.db, &format!("new address {}", me.user.id), 5, 60).await?;
    if accounts::email_taken(&app.db, &email).await? {
        return Err(accounts::email_is_taken());
    }
    if !mail::is_set_up(&app).await? {
        set_email(&app, &me, &email, false).await?;
        return Ok(done());
    }
    let empty = NewEmail {
        email: email.clone(),
        code: String::new(),
    };
    let token = flows::open(&app, &caller.site, "email", Some(me.user.id), 10, &empty).await?;
    let mut flow = flows::load::<NewEmail>(&app, &caller.site, "email", &token).await?;
    let code = signin::new_mail_code();
    flow.data.code = signin::mail_code_digest(&app, flow.name(), &code);
    flow.save(&app).await?;
    let text = format!(
        "Hallo {},\n\nmit diesem Code bestätigst du deine neue Adresse. Er gilt 10 Minuten:\n\n{code}",
        me.user.name
    );
    mail::send(&app, &email, "Dein Code für die neue Adresse", &text).await?;
    Ok(Json(json!({"flow": token, "mail_code": true})))
}

async fn set_email(app: &App, me: &SignedIn, email: &str, confirmed: bool) -> Result<()> {
    let changed = sqlx::query("UPDATE users SET email = ?, email_confirmed = ? WHERE id = ?")
        .bind(email)
        .bind(confirmed)
        .bind(me.user.id)
        .execute(&app.db)
        .await;
    match changed {
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            return Err(accounts::email_is_taken());
        }
        Err(e) => return Err(e.into()),
        Ok(_) => {}
    }
    accounts::void_sent_links(&mut *app.db.acquire().await?, me.user.id).await?;
    mail::notify(
        app,
        me.user.email.clone(),
        "Deine E-Mail-Adresse wurde geändert",
        format!(
            "Hallo {},\n\nzu deinem Konto gehört jetzt eine andere E-Mail-Adresse.\n\n\
             Warst du das nicht, sag bitte sofort der Person Bescheid, die den Server betreibt.",
            me.user.name
        ),
    );
    Ok(())
}

#[derive(Deserialize)]
struct Code {
    flow: String,
    code: String,
}

async fn confirm_email(
    State(app): State<App>,
    caller: Caller,
    me: SignedIn,
    Input(c): Input<Code>,
) -> Result<Json<Value>> {
    let flow = flows::attempt::<NewEmail>(&app, &caller.site, "email", &c.flow).await?;
    own(&flow, &me)?;
    if flow.data.code != signin::mail_code_digest(&app, flow.name(), &c.code) {
        return Err(Error::Field("code", "Dieser Code stimmt nicht.".into()));
    }
    flow.end(&app.db).await?;
    set_email(&app, &me, &flow.data.email, true).await?;
    Ok(done())
}

// Passkeys.

async fn passkey_options(
    State(app): State<App>,
    caller: Caller,
    Confirmed(me): Confirmed,
) -> Result<Json<Value>> {
    let existing = passkeys::of_user(&app.db, me.user.id, &caller.site).await?;
    let u = &me.user;
    let (options, state) =
        passkeys::start_registration(&caller.site, u.handle()?, &u.email, &u.name, &existing)?;
    let flow = flows::open(&app, &caller.site, "add_passkey", Some(u.id), 10, &state).await?;
    Ok(Json(json!({"flow": flow, "options": options})))
}

async fn add_passkey(
    State(app): State<App>,
    caller: Caller,
    Confirmed(me): Confirmed,
    Input(a): Input<Answer>,
) -> Result<Json<Value>> {
    let flow =
        flows::take::<PasskeyRegistration>(&app, &caller.site, "add_passkey", &a.flow).await?;
    own(&flow, &me)?;
    let passkey = passkeys::finish_registration(&caller.site, a.credential, &flow.data)?;
    let name = if a.name.trim().is_empty() {
        caller.device.clone()
    } else {
        accounts::valid_name(&a.name)?
    };
    passkeys::add(&app.db, me.user.id, &caller.site, &name, &passkey).await?;
    mail::notify(
        &app,
        me.user.email,
        "Neuer Passkey in deinem Konto",
        format!(
            "Hallo {},\n\nzu deinem Konto gehört jetzt ein weiterer Passkey: {name}.\n\n\
             Warst du das nicht, entferne ihn unter „Konto“ und melde die anderen Geräte ab.",
            me.user.name
        ),
    );
    Ok(done())
}

async fn rename_passkey(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
    Input(n): Input<Name>,
) -> Result<Json<Value>> {
    let name = accounts::valid_name(&n.name)?;
    let found: Option<u64> =
        sqlx::query_scalar("SELECT id FROM passkeys WHERE id = ? AND user_id = ?")
            .bind(id)
            .bind(me.user.id)
            .fetch_optional(&app.db)
            .await?;
    found.ok_or(Error::NotFound)?;
    sqlx::query("UPDATE passkeys SET name = ? WHERE id = ? AND user_id = ?")
        .bind(name)
        .bind(id)
        .bind(me.user.id)
        .execute(&app.db)
        .await?;
    Ok(done())
}

/// Removes one way in, unless it is the last one at this address.
async fn remove_passkey(
    State(app): State<App>,
    caller: Caller,
    Confirmed(me): Confirmed,
    Path(id): Path<u64>,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    let own: Vec<(u64, u64)> =
        sqlx::query_as("SELECT id, site_id FROM passkeys WHERE user_id = ? FOR UPDATE")
            .bind(me.user.id)
            .fetch_all(&mut *tx)
            .await?;
    if !own.iter().any(|(own, _)| *own == id) {
        return Err(Error::NotFound);
    }
    let stays = own
        .iter()
        .any(|(own, site)| *own != id && *site == caller.site.id);
    if !stays && !accounts::has_password(&mut *tx, me.user.id).await? {
        return invalid(
            "Das ist dein einziger Weg ins Konto. Füge zuerst einen anderen Passkey hinzu.",
        );
    }
    sqlx::query("DELETE FROM passkeys WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(done())
}

// Password and authenticator app.

#[derive(Deserialize)]
struct NewPassword {
    password: String,
    /// Set up the authenticator app again as well.
    #[serde(default)]
    new_app: bool,
}

async fn set_password(
    State(app): State<App>,
    caller: Caller,
    Confirmed(me): Confirmed,
    Input(p): Input<NewPassword>,
) -> Result<Json<Value>> {
    if me.user.is_admin {
        return Err(Error::Forbidden("Admins melden sich nur mit Passkey an."));
    }
    if !mail::is_set_up(&app).await? {
        return Err(Error::Forbidden("Hier geht die Anmeldung nur mit Passkey."));
    }
    if accounts::has_password(&app.db, me.user.id).await? && !p.new_app {
        passwords::check_rules(&p.password, &me.user.email)?;
        let hash = passwords::hash(p.password).await?;
        sqlx::query("UPDATE password_logins SET password_hash = ? WHERE user_id = ?")
            .bind(hash)
            .bind(me.user.id)
            .execute(&app.db)
            .await?;
        password_changed(&app, &me).await?;
        return Ok(done());
    }
    let (pending, shown) = PendingPassword::new(p.password, &me.user.email).await?;
    let flow = flows::open(
        &app,
        &caller.site,
        "set_password",
        Some(me.user.id),
        30,
        &pending,
    )
    .await?;
    Ok(Json(json!({"flow": flow, "totp": shown})))
}

/// Whoever knew the old password is out.
async fn password_changed(app: &App, me: &SignedIn) -> Result<()> {
    sessions::end_all(&app.db, me.user.id, Some(me.session_id)).await?;
    let mut db = app.db.acquire().await?;
    connections::end_all(&mut db, me.user.id).await?;
    accounts::void_sent_links(&mut db, me.user.id).await?;
    drop(db);
    mail::notify(
        app,
        me.user.email.clone(),
        "Dein Passwort wurde geändert",
        format!(
            "Hallo {},\n\ndein Passwort wurde gerade geändert, alle anderen Geräte sind abgemeldet und verbundene KIs getrennt.\n\n\
             Warst du das nicht, sag bitte sofort der Person Bescheid, die den Server betreibt.",
            me.user.name
        ),
    );
    Ok(())
}

async fn confirm_new_password(
    State(app): State<App>,
    caller: Caller,
    Confirmed(me): Confirmed,
    Input(c): Input<Code>,
) -> Result<Json<Value>> {
    let flow =
        flows::attempt::<PendingPassword>(&app, &caller.site, "set_password", &c.flow).await?;
    own(&flow, &me)?;
    let mut tx = app.db.begin().await?;
    accounts::lock_admins(&mut tx).await?;
    let user = accounts::by_id(&mut *tx, me.user.id).await?;
    if user.is_none_or(|u| u.is_admin) {
        return Err(Error::Forbidden("Admins melden sich nur mit Passkey an."));
    }
    let pending = PendingPassword {
        hash: flow.data.hash.clone(),
        secret: flow.data.secret.clone(),
    };
    let login = pending.confirm(&c.code)?;
    flow.end(&mut *tx).await?;
    let codes =
        accounts::set_up_login(&app, &mut tx, &caller.site, me.user.id, false, &login).await?;
    tx.commit().await?;
    password_changed(&app, &me).await?;
    Ok(Json(json!({"recovery_codes": codes})))
}

async fn remove_password(
    State(app): State<App>,
    caller: Caller,
    Confirmed(me): Confirmed,
) -> Result<Json<Value>> {
    if passkeys::of_user(&app.db, me.user.id, &caller.site)
        .await?
        .is_empty()
    {
        return invalid("Das ist dein einziger Weg ins Konto. Füge zuerst einen Passkey hinzu.");
    }
    sqlx::query("DELETE FROM password_logins WHERE user_id = ?")
        .bind(me.user.id)
        .execute(&app.db)
        .await?;
    Ok(done())
}

async fn renew_codes(State(app): State<App>, Confirmed(me): Confirmed) -> Result<Json<Value>> {
    if me.user.is_admin {
        return Err(Error::Forbidden(
            "Admins brauchen keine Ersatzcodes: Ein Link vom Server hilft, wenn alle Passkeys weg sind.",
        ));
    }
    let mut tx = app.db.begin().await?;
    let codes = passwords::renew_recovery_codes(&mut tx, &app.config.key, me.user.id).await?;
    tx.commit().await?;
    Ok(Json(json!({"recovery_codes": codes})))
}

// Devices.

async fn end_others(State(app): State<App>, me: SignedIn) -> Result<Json<Value>> {
    sessions::end_all(&app.db, me.user.id, Some(me.session_id)).await?;
    Ok(done())
}

async fn end_session(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
) -> Result<Json<Value>> {
    let ended = sqlx::query("DELETE FROM sessions WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(me.user.id)
        .execute(&app.db)
        .await?;
    if ended.rows_affected() == 1 {
        Ok(done())
    } else {
        Err(Error::NotFound)
    }
}
