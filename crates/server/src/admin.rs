//! What admins see and do: people, invitations, mails, settings, numbers. Never places, routes or addresses of senders.

use crate::account::Sure;
use crate::accounts;
use crate::connections;
use crate::error::{Error, Result, invalid};
use crate::groups;
use crate::invitations::{self, Kind, New};
use crate::sessions::{self, Confirmed, SignedIn};
use crate::web::{App, Caller, Input};
use crate::{
    feedback, mail, moving, operator, passkeys, settings, signin, storage_admin, storage_use,
    traffic,
};
use axum::extract::{Path, State};
use axum::routing::{any, delete, get, patch, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::Row;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/overview", get(overview))
        .route("/users", get(users))
        .route("/users/{id}", patch(change_user).delete(delete_user))
        .route("/users/{id}/setup-link", post(setup_link))
        .route("/invitations", get(open_invitations).post(invite))
        .route("/invitations/{id}", delete(take_back))
        .route("/settings", get(show_settings).put(save_settings))
        .route("/mail", get(show_mail).put(save_mail).delete(remove_mail))
        .route("/mail/test", post(test_mail))
        .merge(moving::admin_routes())
        .merge(storage_admin::routes())
        .merge(crate::wishes::admin_routes())
        .merge(feedback::admin_routes())
        .merge(operator::admin_routes())
        .fallback(any(|| async { Error::NotFound }))
}

fn done() -> Json<Value> {
    Json(json!({"done": true}))
}

async fn overview(State(app): State<App>, caller: Caller) -> Result<Json<Value>> {
    // What was counted in the last minute belongs in it as well.
    traffic::save(&app.db, &app.traffic).await;
    storage_use::refresh(&app).await;
    let (total, admins, active): (i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), CAST(COALESCE(SUM(is_admin), 0) AS SIGNED), \
         CAST(COALESCE(SUM(last_seen_on > UTC_DATE() - INTERVAL 30 DAY), 0) AS SIGNED) FROM users",
    )
    .fetch_one(&app.db)
    .await?;
    // Only how many: whose they are and where they go is nobody's business.
    let routes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM routes")
        .fetch_one(&app.db)
        .await?;
    let months = sqlx::query(
        "SELECT month, CAST(SUM(IF(kind = 'map', bytes, 0)) AS UNSIGNED) AS map, \
         CAST(SUM(IF(kind = 'map', 0, bytes)) AS UNSIGNED) AS other \
         FROM traffic GROUP BY month ORDER BY month DESC LIMIT 12",
    )
    .fetch_all(&app.db)
    .await?
    .iter()
    .map(|r| {
        Ok(json!({
            "month": r.try_get::<String, _>("month")?,
            "map_bytes": r.try_get::<u64, _>("map")?,
            "other_bytes": r.try_get::<u64, _>("other")?,
        }))
    })
    .collect::<Result<Vec<_>>>()?;
    Ok(Json(json!({
        "accounts": {"total": total, "admins": admins, "active_30_days": active},
        "routes": routes,
        "traffic": months,
        "storage": storage_use::show(&app).await?,
        "version": env!("CARGO_PKG_VERSION"),
        // Shows whether the reverse proxy passes on who asks; a wrong one makes everybody the same sender.
        "your_address": caller.ip.to_string(),
        "your_country": caller.country,
        "countries_known": app.countries.known(),
        // What the page about the operator still lacks.
        "operator_missing": operator::still_missing(&app).await?,
    })))
}

async fn users(State(app): State<App>, me: SignedIn) -> Result<Json<Value>> {
    let users = sqlx::query(
        "SELECT u.id, u.name, u.email, u.is_admin, u.is_blocked, \
         DATE_FORMAT(u.last_seen_on, '%Y-%m-%d') AS last_seen_on, \
         EXISTS (SELECT 1 FROM passkeys p WHERE p.user_id = u.id) AS has_passkey \
         FROM users u ORDER BY u.name, u.id",
    )
    .fetch_all(&app.db)
    .await?
    .iter()
    .map(|r| {
        let id: u64 = r.try_get("id")?;
        Ok(json!({
            "id": id,
            "name": r.try_get::<String, _>("name")?,
            "email": r.try_get::<String, _>("email")?,
            "is_admin": r.try_get::<bool, _>("is_admin")?,
            "is_blocked": r.try_get::<bool, _>("is_blocked")?,
            "last_seen_on": r.try_get::<Option<String>, _>("last_seen_on")?,
            "has_passkey": r.try_get::<i64, _>("has_passkey")? == 1,
            "is_you": id == me.user.id,
        }))
    })
    .collect::<Result<Vec<_>>>()?;
    Ok(Json(json!({"users": users})))
}

#[derive(Deserialize)]
struct UserChange {
    is_admin: Option<bool>,
    is_blocked: Option<bool>,
}

async fn change_user(
    State(app): State<App>,
    caller: Caller,
    Confirmed(_): Confirmed,
    Path(id): Path<u64>,
    Input(change): Input<UserChange>,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    accounts::lock_admins(&mut tx).await?;
    let known: Option<(bool, bool)> =
        sqlx::query_as("SELECT is_admin, is_blocked FROM users WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    let (was_admin, _) = known.ok_or(Error::NotFound)?;
    if change.is_admin == Some(false) || change.is_blocked == Some(true) {
        accounts::keep_an_admin(&mut tx, id).await?;
    }
    if change.is_admin == Some(true) && !was_admin {
        if passkeys::of_user(&mut *tx, id, &caller.site)
            .await?
            .is_empty()
        {
            return invalid(
                "Admins brauchen einen Passkey. Bitte die Person, zuerst einen einzurichten.",
            );
        }
        // From now on only the passkey opens this account.
        for sql in [
            "DELETE FROM password_logins WHERE user_id = ?",
            "DELETE FROM recovery_codes WHERE user_id = ?",
            "DELETE FROM flows WHERE user_id = ?",
        ] {
            sqlx::query(sql).bind(id).execute(&mut *tx).await?;
        }
        // Whoever is signed in or let in did not come through that passkey for sure.
        sessions::end_all(&mut *tx, id, None).await?;
        connections::end_all(&mut tx, id).await?;
    }
    sqlx::query(
        "UPDATE users SET is_admin = COALESCE(?, is_admin), is_blocked = COALESCE(?, is_blocked) WHERE id = ?",
    )
    .bind(change.is_admin)
    .bind(change.is_blocked)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if change.is_admin == Some(false) {
        connections::no_longer_admin(&mut *tx, id).await?;
        invitations::withdraw_from(&mut *tx, id).await?;
    }
    if change.is_blocked == Some(true) {
        groups::hand_on(&mut tx, id, false, false).await?;
        sessions::end_all(&mut *tx, id, None).await?;
        connections::end_all(&mut tx, id).await?;
        invitations::withdraw_from(&mut *tx, id).await?;
        sqlx::query("DELETE FROM flows WHERE user_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(done())
}

async fn delete_user(
    State(app): State<App>,
    Confirmed(_): Confirmed,
    Path(id): Path<u64>,
    Input(sure): Input<Sure>,
) -> Result<Json<Value>> {
    if !sure.confirm {
        return invalid(
            "Das Konto, seine Routen, Ausfahrten und Trainings werden gelöscht. Bitte bestätige das.",
        );
    }
    accounts::delete(&app, id, false).await?;
    Ok(done())
}

/// For somebody who cannot sign in any more. With mails the link goes to its owner and nobody else.
async fn setup_link(
    State(app): State<App>,
    Confirmed(me): Confirmed,
    Path(id): Path<u64>,
) -> Result<Json<Value>> {
    let user = accounts::by_id(&app.db, id).await?.ok_or(Error::NotFound)?;
    let created = invitations::create(
        &app.db,
        New {
            kind: Kind::Setup,
            user_id: Some(id),
            email: None,
            created_by: Some(me.user.id),
        },
    )
    .await?;
    if !mail::is_set_up(&app).await? {
        return Ok(Json(json!({"sent": false, "link": created.link})));
    }
    let text = format!(
        "Hallo {},\n\nmit diesem Link richtest du deine Anmeldung neu ein. Er gilt eine Stunde. Danach gelten deine \
         bisherigen Passkeys und dein bisheriges Passwort nicht mehr:\n{}\n\n\
         Du hast nicht darum gebeten? Dann lösche diese Mail, es ändert sich nichts.",
        user.name, created.link
    );
    mail::send(&app, &user.email, "Anmeldung neu einrichten", &text).await?;
    Ok(Json(json!({"sent": true})))
}

async fn open_invitations(State(app): State<App>) -> Result<Json<Value>> {
    let open = sqlx::query(
        "SELECT i.id, i.email, i.was_mailed, u.name AS invited_by, \
         DATE_FORMAT(i.expires_at, '%Y-%m-%dT%TZ') AS expires_at \
         FROM invitations i LEFT JOIN users u ON u.id = i.created_by \
         WHERE i.kind = 'invite' AND i.used_at IS NULL AND i.expires_at > UTC_TIMESTAMP() ORDER BY i.id DESC",
    )
    .fetch_all(&app.db)
    .await?
    .iter()
    .map(|r| {
        Ok(json!({
            "id": r.try_get::<u64, _>("id")?,
            "email": r.try_get::<Option<String>, _>("email")?,
            "was_mailed": r.try_get::<bool, _>("was_mailed")?,
            "invited_by": r.try_get::<Option<String>, _>("invited_by")?,
            "expires_at": r.try_get::<String, _>("expires_at")?,
        }))
    })
    .collect::<Result<Vec<_>>>()?;
    Ok(Json(json!({"invitations": open})))
}

#[derive(Deserialize)]
struct Invite {
    #[serde(default)]
    email: Option<String>,
}

/// With an address and mails the link is sent, otherwise it is shown once to be handed over.
async fn invite(
    State(app): State<App>,
    Confirmed(me): Confirmed,
    Input(i): Input<Invite>,
) -> Result<Json<Value>> {
    let email = i
        .email
        .filter(|e| !e.trim().is_empty())
        .map(|e| mail::valid_address(&e))
        .transpose()?;
    if let Some(email) = &email
        && accounts::email_taken(&app.db, email).await?
    {
        return Err(accounts::email_is_taken());
    }
    let created = invitations::create(
        &app.db,
        New {
            kind: Kind::Invite,
            user_id: None,
            email: email.clone(),
            created_by: Some(me.user.id),
        },
    )
    .await?;
    if let Some(email) = email
        && mail::is_set_up(&app).await?
    {
        let text = format!(
            "Hallo,\n\n{} lädt dich zum Routenplaner ein. Mit diesem Link legst du dein Konto an. Er gilt 14 Tage:\n{}",
            me.user.name, created.link
        );
        let sent = mail::send(&app, &email, "Einladung zum Routenplaner", &text).await;
        if let Err(e) = sent {
            remove_invitation(&app, created.id).await?;
            return Err(e);
        }
        invitations::mailed(&app.db, created.id).await?;
        return Ok(Json(json!({"sent": true})));
    }
    Ok(Json(json!({"sent": false, "link": created.link})))
}

async fn remove_invitation(app: &App, id: u64) -> Result<bool> {
    let removed =
        sqlx::query("DELETE FROM invitations WHERE id = ? AND kind = 'invite' AND used_at IS NULL")
            .bind(id)
            .execute(&app.db)
            .await?;
    Ok(removed.rows_affected() == 1)
}

async fn take_back(State(app): State<App>, Path(id): Path<u64>) -> Result<Json<Value>> {
    if remove_invitation(&app, id).await? {
        Ok(done())
    } else {
        Err(Error::NotFound)
    }
}

async fn show_settings(State(app): State<App>) -> Result<Json<Value>> {
    Ok(Json(json!({
        "registration": signin::registration(&app).await?,
    })))
}

#[derive(Deserialize)]
struct NewSettings {
    registration: String,
}

async fn save_settings(
    State(app): State<App>,
    Confirmed(_): Confirmed,
    Input(new): Input<NewSettings>,
) -> Result<Json<Value>> {
    match new.registration.as_str() {
        "invite" => {}
        "open" if mail::is_set_up(&app).await? => {}
        "open" => {
            return invalid(
                "Damit sich alle selbst registrieren können, muss zuerst ein Mailserver eingetragen sein.",
            );
        }
        _ => return invalid("Wähle „Nur mit Einladung“ oder „Offen für alle“."),
    }
    settings::set(&app.db, "registration", &new.registration).await?;
    Ok(done())
}

async fn show_mail(State(app): State<App>) -> Result<Json<Value>> {
    let Some(stored) = mail::settings(&app).await? else {
        return Ok(Json(json!({"is_set_up": false, "has_password": false})));
    };
    let mut shown = serde_json::to_value(stored)?;
    shown["is_set_up"] = json!(true);
    shown["has_password"] = json!(mail::has_password(&app).await?);
    Ok(Json(shown))
}

#[derive(Deserialize)]
struct NewMail {
    #[serde(flatten)]
    settings: mail::Settings,
    #[serde(default)]
    password: Option<String>,
}

async fn save_mail(
    State(app): State<App>,
    Confirmed(_): Confirmed,
    Input(new): Input<NewMail>,
) -> Result<Json<Value>> {
    mail::save(&app, new.settings, new.password).await?;
    Ok(done())
}

async fn remove_mail(State(app): State<App>, Confirmed(_): Confirmed) -> Result<Json<Value>> {
    let with_password: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM password_logins l WHERE NOT EXISTS \
         (SELECT 1 FROM passkeys p WHERE p.user_id = l.user_id)",
    )
    .fetch_one(&app.db)
    .await?;
    if with_password > 0 {
        return invalid(
            "Es gibt Konten, die sich nur mit Passwort anmelden. Sie brauchen den Mailserver, um hineinzukommen.",
        );
    }
    mail::remove(&app).await?;
    Ok(done())
}

async fn test_mail(State(app): State<App>, me: SignedIn) -> Result<Json<Value>> {
    let text = format!(
        "Hallo {},\n\ndas ist die Testmail. Der Mailversand funktioniert.",
        me.user.name
    );
    mail::send(&app, &me.user.email, "Testmail vom Routenplaner", &text).await?;
    Ok(Json(json!({"sent_to": me.user.email})))
}
