//! Moving to another address. Passkeys cannot be copied, so both addresses work for a while, everybody is led over
//! signed in and creates a new passkey there. Only then the old address, and every passkey made for it, goes.

use crate::account::Sure;
use crate::crypto::secret;
use crate::error::{Error, Result, invalid};
use crate::sessions::{self, Confirmed};
use crate::sites::{self, Site};
use crate::web::{App, Caller, Input};
use crate::{accounts, brake, flows, mail};
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use url::Url;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/move", post(go_over))
        .route("/login/handover", post(arrive))
}

pub fn admin_routes() -> Router<App> {
    Router::new()
        .route("/address", get(show).post(change))
        .route("/address/remind", post(remind))
        .route("/address/switch-off", post(switch_off))
}

/// Proves that an address leads to this very service: only it knows the key. Answers at any address.
pub async fn prove(State(app): State<App>, Path(question): Path<String>) -> String {
    app.config.key.digest("address", &question)
}

/// Asks the new address itself, the way everybody else will reach it.
async fn leads_here(app: &App, origin: &str) -> Result<bool> {
    let url = Url::parse(origin).map_err(|e| Error::Internal(e.to_string()))?;
    let host = url.host_str().unwrap_or_default();
    let mut client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy();
    if sites::is_local(host) {
        let port = url.port_or_known_default().unwrap_or(80);
        client = client.resolve(host, ([127, 0, 0, 1], port).into());
    }
    let client = client.build().map_err(|e| Error::Internal(e.to_string()))?;
    let question = secret();
    let expected = app.config.key.digest("address", &question);
    let answer = async {
        let mut r = client
            .get(format!("{origin}/address-check/{question}"))
            .send()
            .await?
            .error_for_status()?;
        // No more than the expected answer is read, whoever answers.
        let mut text = Vec::new();
        while let Some(part) = r.chunk().await? {
            text.extend_from_slice(&part);
            if text.len() > expected.len() {
                break;
            }
        }
        Ok::<_, reqwest::Error>(text)
    }
    .await;
    match answer {
        Ok(text) => Ok(text == expected.as_bytes()),
        Err(e) => {
            tracing::info!("new address does not answer: {e}");
            Ok(false)
        }
    }
}

/// Everybody who can sign in at the current address: with a passkey made there, or with a password.
const MOVED: &str = "(EXISTS (SELECT 1 FROM passkeys p JOIN sites s ON s.id = p.site_id \
     WHERE p.user_id = u.id AND s.role = 'current') \
     OR EXISTS (SELECT 1 FROM password_logins l WHERE l.user_id = u.id))";

async fn admin_moved(app: &App) -> Result<bool> {
    let found: Option<u64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT u.id FROM users u WHERE u.is_admin AND NOT u.is_blocked AND {MOVED} LIMIT 1"
    )))
    .fetch_optional(&app.db)
    .await?;
    Ok(found.is_some())
}

async fn previous(app: &App) -> Result<Vec<String>> {
    Ok(
        sqlx::query_scalar("SELECT origin FROM sites WHERE role = 'previous' ORDER BY since DESC")
            .fetch_all(&app.db)
            .await?,
    )
}

/// For the sign-in page: where to go from an old address, and where people may still have their passkey.
pub async fn hint(app: &App, site: &Site) -> Result<(Option<String>, Option<String>)> {
    Ok(if site.is_current() {
        (None, previous(app).await?.into_iter().next())
    } else {
        (Some(sites::current(&app.db).await?.origin), None)
    })
}

async fn show(State(app): State<App>) -> Result<Json<Value>> {
    let (total, moved): (i64, i64) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*), CAST(COALESCE(SUM({MOVED}), 0) AS SIGNED) FROM users u WHERE NOT u.is_blocked"
    )))
    .fetch_one(&app.db)
    .await?;
    let previous = previous(&app).await?;
    Ok(Json(json!({
        "current": sites::current(&app.db).await?.origin,
        "can_switch_off": !previous.is_empty() && admin_moved(&app).await?,
        "previous": previous,
        "moved": moved,
        "total": total,
    })))
}

#[derive(Deserialize)]
struct Address {
    address: String,
}

async fn change(
    State(app): State<App>,
    Confirmed(_): Confirmed,
    Input(new): Input<Address>,
) -> Result<Json<Value>> {
    let wrong = |text: &'static str| Err(Error::Field("address", text.into()));
    let Some(origin) = sites::parse_origin(&new.address) else {
        return wrong("Trage eine Adresse ein wie https://routen.example.org.");
    };
    if origin == sites::current(&app.db).await?.origin {
        return wrong("Das ist schon die aktuelle Adresse.");
    }
    if !leads_here(&app, &origin).await? {
        return wrong(
            "Diese Adresse führt noch nicht zu diesem Server. Richte zuerst Domain und HTTPS ein.",
        );
    }
    let mut tx = app.db.begin().await?;
    sites::move_to(&mut tx, &origin).await?;
    tx.commit().await?;
    Ok(Json(json!({"done": true})))
}

/// From an old address to the current one, still signed in. The secret works once, for a minute.
async fn go_over(
    State(app): State<App>,
    caller: Caller,
    Confirmed(me): Confirmed,
) -> Result<Json<Value>> {
    if caller.site.is_current() {
        return Err(Error::NotFound);
    }
    let current = sites::current(&app.db).await?;
    let code = flows::open(&app, &current, "handover", Some(me.user.id), 1, &()).await?;
    Ok(Json(
        json!({"url": format!("{}/welcome#{code}", current.origin)}),
    ))
}

#[derive(Deserialize)]
struct Handover {
    code: String,
}

async fn arrive(
    State(app): State<App>,
    caller: Caller,
    Input(h): Input<Handover>,
) -> Result<Response> {
    let flow = flows::take::<()>(&app, &caller.site, "handover", &h.code).await?;
    let user = match flow.user_id {
        Some(id) => accounts::by_id(&app.db, id).await?,
        None => None,
    }
    .ok_or(Error::NotSignedIn)?;
    accounts::is_new_country(&app.db, user.id, &caller.country).await?;
    let cookie = sessions::start(&app, &caller, user.id).await?;
    Ok((cookie, Json(json!({"done": true}))).into_response())
}

async fn remind(State(app): State<App>) -> Result<Json<Value>> {
    let Some(old) = previous(&app).await?.into_iter().next() else {
        return invalid("Es läuft gerade kein Umzug.");
    };
    if !mail::is_set_up(&app).await? {
        return invalid("Dafür muss zuerst ein Mailserver eingetragen sein.");
    }
    brake::count(&app.db, "remind", 1, 24 * 60).await?;
    let new = sites::current(&app.db).await?.origin;
    let missing: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT u.name, u.email FROM users u WHERE NOT u.is_blocked AND NOT {MOVED}"
    )))
    .fetch_all(&app.db)
    .await?;
    let count = missing.len();
    tokio::spawn(async move {
        // One after the other, so that the mail server does not take it for spam.
        for (name, email) in missing {
            let text = format!(
                "Hallo {name},\n\nder Routenplaner ist umgezogen. Dein Passkey gehört noch zur alten Adresse. \
                 Melde dich dort einmal an, dann führt er dich hinüber und du legst mit einem Tipp einen neuen an:\n\
                 {old}\n\nDanach nutzt du nur noch die neue Adresse:\n{new}"
            );
            if let Err(e) = mail::send(&app, &email, "Wir sind umgezogen", &text).await {
                tracing::warn!("reminder not sent: {e}");
            }
        }
    });
    Ok(Json(json!({"reminded": count})))
}

/// First the server forgets the old address and its passkeys, then the domain may be given up.
async fn switch_off(
    State(app): State<App>,
    caller: Caller,
    Confirmed(_): Confirmed,
    Input(sure): Input<Sure>,
) -> Result<Json<Value>> {
    if previous(&app).await?.is_empty() {
        return invalid("Es gibt keine alte Adresse mehr.");
    }
    if !caller.site.is_current() {
        return invalid(
            "Melde dich zuerst an der neuen Adresse an und schalte die alte von dort ab.",
        );
    }
    if !admin_moved(&app).await? {
        return invalid(
            "Zuerst muss mindestens ein Admin an der neuen Adresse einen Passkey haben.",
        );
    }
    if !sure.confirm {
        return invalid(
            "Wer noch nicht umgezogen ist, braucht danach einen Ersatzcode oder einen neuen Link. Bitte bestätige das.",
        );
    }
    // Passkeys, sessions and flows of these addresses go with them.
    sqlx::query("DELETE FROM sites WHERE role = 'previous'")
        .execute(&app.db)
        .await?;
    Ok(Json(json!({"done": true})))
}
