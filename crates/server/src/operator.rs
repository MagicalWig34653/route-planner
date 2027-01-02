//! Who runs this server and what happens to data here. Admins fill it in, everybody reads it, also without an account.
//! What the server knows itself (mails, S3, feedback, assistants of admins) is not asked for but told as it is.

use crate::drawing::is_unseen;
use crate::error::{Error, Result};
use crate::sessions::Confirmed;
use crate::web::{App, Input};
use crate::{feedback, mail, settings, storage};
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

const SETTING: &str = "operator";
const MAX_TEXT: usize = 300;
const MAX_DAYS: u16 = 3650;

pub fn routes() -> Router<App> {
    Router::new().route("/operator", get(show))
}

pub fn admin_routes() -> Router<App> {
    Router::new().route("/operator", get(show_form).put(save))
}

/// Empty means: not filled in yet, or does not apply.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Operator {
    name: String,
    address: String,
    email: String,
    /// Whether the web server in front keeps a log of requests: "none", "days" or not filled in.
    access_log: String,
    access_log_days: Option<u16>,
    server_host: String,
    mail_host: String,
    storage_host: String,
    feedback_host: String,
    feedback_assistants: String,
    feedback_kept: String,
    admin_assistants: String,
    /// On what grounds data leaves the EU.
    outside_eu: String,
    backup_days: Option<u16>,
    /// Where the source of a changed version is.
    source_url: String,
}

/// What decides which entries apply.
#[derive(Serialize)]
struct Facts {
    has_mail: bool,
    has_s3: bool,
    has_feedback: bool,
    has_admin_assistant: bool,
    /// Wishes for rounds are read by an AI of somebody else, not by the stand-in.
    has_ai: bool,
}

async fn facts(app: &App) -> Result<Facts> {
    let assistants: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM connections WHERE access = 'admin' AND refresh_expires_at > UTC_TIMESTAMP()",
    )
    .fetch_one(&app.db)
    .await?;
    Ok(Facts {
        has_mail: mail::is_set_up(app).await?,
        has_s3: storage::connection(&app.db).await?.is_some(),
        has_feedback: feedback::is_set_up(app).await?,
        has_admin_assistant: assistants > 0,
        has_ai: app.config.ai_key.is_some(),
    })
}

async fn stored(app: &App) -> Result<Operator> {
    match settings::get(&app.db, SETTING).await? {
        Some(text) => Ok(serde_json::from_str(&text)?),
        None => Ok(Operator::default()),
    }
}

/// The entries that apply and are still empty, in the order of the form.
fn missing(o: &Operator, facts: &Facts) -> Vec<&'static str> {
    [
        ("name", o.name.is_empty()),
        ("address", o.address.is_empty()),
        ("email", o.email.is_empty()),
        ("access_log", o.access_log.is_empty()),
        ("server_host", o.server_host.is_empty()),
        ("mail_host", facts.has_mail && o.mail_host.is_empty()),
        ("storage_host", facts.has_s3 && o.storage_host.is_empty()),
        (
            "feedback_host",
            facts.has_feedback && o.feedback_host.is_empty(),
        ),
        (
            "feedback_kept",
            facts.has_feedback && o.feedback_kept.is_empty(),
        ),
        (
            "admin_assistants",
            facts.has_admin_assistant && o.admin_assistants.is_empty(),
        ),
        ("backup_days", o.backup_days.is_none()),
    ]
    .into_iter()
    .filter_map(|(name, is_missing)| is_missing.then_some(name))
    .collect()
}

pub async fn still_missing(app: &App) -> Result<Vec<&'static str>> {
    Ok(missing(&stored(app).await?, &facts(app).await?))
}

fn answer(operator: &Operator, facts: &Facts) -> Result<Json<Value>> {
    let mut all = serde_json::to_value(facts)?;
    all["operator"] = serde_json::to_value(operator)?;
    all["missing"] = json!(missing(operator, facts));
    all["version"] = json!(env!("CARGO_PKG_VERSION"));
    Ok(Json(all))
}

async fn show(State(app): State<App>) -> Result<Json<Value>> {
    let (mut operator, facts) = (stored(&app).await?, facts(&app).await?);
    // Kept for the form, but not true at the moment.
    if !facts.has_mail {
        operator.mail_host.clear();
    }
    if !facts.has_s3 {
        operator.storage_host.clear();
    }
    if !facts.has_feedback {
        operator.feedback_host.clear();
        operator.feedback_assistants.clear();
        operator.feedback_kept.clear();
    }
    answer(&operator, &facts)
}

async fn show_form(State(app): State<App>) -> Result<Json<Value>> {
    answer(&stored(&app).await?, &facts(&app).await?)
}

fn days(name: &'static str, value: Option<u16>) -> Result<()> {
    match value {
        Some(days) if !(1..=MAX_DAYS).contains(&days) => Err(Error::Field(
            name,
            "Trage eine Zahl von 1 bis 3650 ein.".into(),
        )),
        _ => Ok(()),
    }
}

fn checked(mut o: Operator) -> Result<Operator> {
    for (name, text) in [
        ("name", &mut o.name),
        ("address", &mut o.address),
        ("email", &mut o.email),
        ("server_host", &mut o.server_host),
        ("mail_host", &mut o.mail_host),
        ("storage_host", &mut o.storage_host),
        ("feedback_host", &mut o.feedback_host),
        ("feedback_assistants", &mut o.feedback_assistants),
        ("feedback_kept", &mut o.feedback_kept),
        ("admin_assistants", &mut o.admin_assistants),
        ("outside_eu", &mut o.outside_eu),
        ("source_url", &mut o.source_url),
    ] {
        *text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.chars().count() > MAX_TEXT || text.chars().any(is_unseen) {
            return Err(Error::Field(
                name,
                "Höchstens 300 Zeichen, ohne unsichtbare Zeichen.".into(),
            ));
        }
    }
    if !o.email.is_empty() {
        o.email = mail::valid_address(&o.email)?;
    }
    match o.access_log.as_str() {
        "days" if o.access_log_days.is_none() => {
            return Err(Error::Field(
                "access_log_days",
                "Trage ein, nach wie vielen Tagen die Einträge gelöscht werden.".into(),
            ));
        }
        "days" => {}
        "" | "none" => o.access_log_days = None,
        _ => {
            return Err(Error::Field(
                "access_log",
                "Wähle, ob der Webserver ein Protokoll führt.".into(),
            ));
        }
    }
    days("access_log_days", o.access_log_days)?;
    days("backup_days", o.backup_days)?;
    if !o.source_url.is_empty() {
        // Becomes a link for everybody, so nothing but a web address.
        let url = Url::parse(&o.source_url)
            .ok()
            .filter(|u| u.scheme() == "https" && u.username().is_empty() && u.password().is_none());
        let Some(url) = url else {
            return Err(Error::Field(
                "source_url",
                "Trage die Adresse mit https:// ein.".into(),
            ));
        };
        o.source_url = url.into();
    }
    Ok(o)
}

async fn save(
    State(app): State<App>,
    Confirmed(_): Confirmed,
    Input(new): Input<Operator>,
) -> Result<Json<Value>> {
    let new = checked(new)?;
    settings::set(&app.db, SETTING, &serde_json::to_string(&new)?).await?;
    Ok(Json(json!({"done": true})))
}
