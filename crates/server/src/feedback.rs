//! Feedback from the app: each message becomes a card in the Todolino of whoever runs the server. The admin connects
//! it once (OAuth with PKCE, Todolino asks which project); the keys are kept encrypted. A card holds the message and
//! the lines the person was shown before sending, built here by the same function: never places or training data.

use crate::accounts::User;
use crate::crypto::{digest, secret};
use crate::error::{Error, Result, invalid};
use crate::sessions::{Confirmed, SignedIn};
use crate::web::{App, Caller, Input};
use crate::{brake, settings};
use axum::extract::{Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::Duration;
use url::Url;

const MAX_MESSAGE: usize = 4000;
const PER_HOUR: i64 = 10;
const SCOPES: &str = "projects:read tasks:write";
const CALLBACK: &str = "/todolino/callback";
/// The version of the MCP protocol Todolino speaks.
const PROTOCOL: &str = "2025-11-25";

/// What the app asks for.
pub fn routes() -> Router<App> {
    Router::new().route("/feedback", get(preview).post(send))
}

pub fn admin_routes() -> Router<App> {
    Router::new()
        .route("/feedback", get(show).delete(disconnect))
        .route("/feedback/connect", post(connect))
        .route("/feedback/project", put(choose_project))
}

/// Where Todolino sends the browser back to. No cookie is needed: only who started knows the state.
pub fn public_routes() -> Router<App> {
    Router::new().route(CALLBACK, get(come_back))
}

fn done() -> Json<Value> {
    Json(json!({"done": true}))
}

// ---- what is kept ----

#[derive(Serialize, Deserialize, Clone)]
struct Project {
    id: String,
    name: String,
}

#[derive(Serialize, Deserialize, Default)]
struct Connection {
    address: String,
    project: Option<Project>,
    /// Todolino no longer accepts the keys.
    #[serde(default)]
    broken: bool,
}

#[derive(Serialize, Deserialize)]
struct Keys {
    client_id: String,
    access: String,
    refresh: String,
    /// Seconds since 1970.
    expires: i64,
}

/// A connection somebody started and Todolino has not sent back yet.
#[derive(Serialize, Deserialize)]
struct Started {
    address: String,
    client_id: String,
    verifier: String,
    redirect: String,
    state: String,
    expires: i64,
}

const CONNECTION: &str = "todolino";
const KEYS: &str = "todolino_keys";
const STARTED: &str = "todolino_started";

async fn connection(app: &App) -> Result<Option<Connection>> {
    Ok(settings::get(&app.db, CONNECTION)
        .await?
        .map(|text| serde_json::from_str(&text))
        .transpose()?)
}

/// Whether people can send feedback, so that their words go to Todolino.
pub async fn is_set_up(app: &App) -> Result<bool> {
    Ok(connection(app).await?.is_some_and(|c| c.project.is_some()))
}

async fn keep(app: &App, connection: &Connection) -> Result<()> {
    settings::set(&app.db, CONNECTION, &serde_json::to_string(connection)?).await
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

// ---- talking to Todolino ----

/// Ended: Todolino says no, the connection has to be made again. Unclear: what was asked for may have happened all the
/// same. Passing: it did not happen, later it may.
enum Trouble {
    Ended,
    Passing(String),
    Unclear(String),
}

impl From<reqwest::Error> for Trouble {
    fn from(e: reqwest::Error) -> Self {
        Trouble::Passing(e.without_url().to_string())
    }
}

impl<E: Into<Error>> From<E> for Failed {
    fn from(e: E) -> Self {
        Failed::Service(e.into())
    }
}

enum Failed {
    Todolino(Trouble),
    Service(Error),
}

impl From<Trouble> for Failed {
    fn from(t: Trouble) -> Self {
        Failed::Todolino(t)
    }
}

fn client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| Error::Internal(e.to_string()))
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: String,
    expires_in: i64,
}

async fn fetch_keys(
    address: &str,
    client_id: &str,
    form: &[(&str, &str)],
) -> std::result::Result<Keys, Failed> {
    let resource = format!("{address}/mcp");
    let mut all = vec![("client_id", client_id), ("resource", &resource)];
    all.extend_from_slice(form);
    // Finished before the request: the serializer must not live across an await.
    let body = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(&all)
        .finish();
    let answer = client()?
        .post(format!("{address}/oauth/token"))
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(Trouble::from)?;
    if matches!(answer.status().as_u16(), 400 | 401) {
        return Err(Trouble::Ended.into());
    }
    let tokens: Tokens = answer
        .error_for_status()
        .map_err(Trouble::from)?
        .json()
        .await
        .map_err(Trouble::from)?;
    Ok(Keys {
        client_id: client_id.to_owned(),
        access: tokens.access_token,
        refresh: tokens.refresh_token,
        expires: now() + tokens.expires_in,
    })
}

/// A key that works, renewed if it is about to run out. The row stays locked meanwhile: a refresh token is good for
/// one renewal, also across replicas.
async fn access(app: &App, address: &str) -> std::result::Result<String, Failed> {
    let mut tx = app.db.begin().await?;
    sqlx::query("SELECT name FROM server_settings WHERE name = ? FOR UPDATE")
        .bind(KEYS)
        .fetch_optional(&mut *tx)
        .await?;
    let stored = settings::secret(&mut *tx, &app.config.key, KEYS)
        .await?
        .ok_or(Trouble::Ended)?;
    let mut keys: Keys = serde_json::from_str(&stored)?;
    if keys.expires - 60 <= now() {
        let form = [
            ("grant_type", "refresh_token"),
            ("refresh_token", keys.refresh.as_str()),
        ];
        keys = fetch_keys(address, &keys.client_id, &form).await?;
        let text = serde_json::to_string(&keys)?;
        settings::set_secret(&mut *tx, &app.config.key, KEYS, &text).await?;
    }
    tx.commit().await?;
    Ok(keys.access)
}

/// One tool of Todolino's MCP interface.
async fn call(
    address: &str,
    key: &str,
    tool: &str,
    arguments: Value,
) -> std::result::Result<Value, Failed> {
    let answer = client()?
        .post(format!("{address}/mcp"))
        .bearer_auth(key)
        .header(header::ACCEPT, "application/json, text/event-stream")
        .header("mcp-protocol-version", PROTOCOL)
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                      "params": {"name": tool, "arguments": arguments}}))
        .send()
        .await
        .map_err(|e| match e.is_connect() {
            true => Trouble::from(e),
            false => Trouble::Unclear(e.without_url().to_string()),
        })?;
    if matches!(answer.status().as_u16(), 401 | 403) {
        return Err(Trouble::Ended.into());
    }
    let unclear = |e: reqwest::Error| Trouble::Unclear(e.without_url().to_string());
    let answer: Value = answer
        .error_for_status()
        .map_err(unclear)?
        .json()
        .await
        .map_err(unclear)?;
    let text = answer["result"]["content"][0]["text"].as_str();
    match text {
        Some(text) if answer["result"]["isError"] != true => Ok(serde_json::from_str(text)?),
        _ => Err(Trouble::Passing(format!("{tool}: {}", text.unwrap_or("no result"))).into()),
    }
}

async fn projects(app: &App, address: &str) -> std::result::Result<Vec<Project>, Failed> {
    let key = access(app, address).await?;
    let list = call(address, &key, "list_projects", json!({})).await?;
    Ok(serde_json::from_value(list)?)
}

// ---- the admin's side ----

/// https, or a program on this very computer. Returns it without a slash at the end.
fn checked_address(text: &str) -> Result<String> {
    let text = text.trim().trim_end_matches('/');
    let good = text.len() <= 200
        && Url::parse(text).is_ok_and(|u| {
            u.query().is_none()
                && u.fragment().is_none()
                && u.username().is_empty()
                && u.password().is_none()
                && match u.scheme() {
                    "https" => u.host_str().is_some(),
                    "http" => matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")),
                    _ => false,
                }
        });
    if good {
        Ok(text.to_owned())
    } else {
        Err(Error::Field(
            "address",
            "Trage die Adresse deines Todolino ein, zum Beispiel https://todo.example.org.".into(),
        ))
    }
}

async fn show(State(app): State<App>) -> Result<Json<Value>> {
    let Some(mut connection) = connection(&app).await? else {
        return Ok(Json(json!({"connected": false})));
    };
    let mut unreachable = false;
    let list = match projects(&app, &connection.address).await {
        Ok(list) => list,
        Err(Failed::Todolino(Trouble::Ended)) => {
            connection.broken = true;
            keep(&app, &connection).await?;
            Vec::new()
        }
        Err(Failed::Todolino(Trouble::Passing(cause) | Trouble::Unclear(cause))) => {
            tracing::warn!("todolino: {cause}");
            unreachable = true;
            Vec::new()
        }
        Err(Failed::Service(e)) => return Err(e),
    };
    Ok(Json(json!({
        "connected": true,
        "address": connection.address,
        "project": connection.project,
        "projects": list,
        "broken": connection.broken,
        "unreachable": unreachable,
    })))
}

#[derive(Deserialize)]
struct Wish {
    address: String,
}

/// Registers at Todolino and says where the admin agrees.
async fn connect(
    State(app): State<App>,
    caller: Caller,
    Confirmed(_): Confirmed,
    Input(wish): Input<Wish>,
) -> Result<Json<Value>> {
    let address = checked_address(&wish.address)?;
    let redirect = format!("{}{CALLBACK}", caller.site.origin);
    let no_answer = || {
        Error::Field(
            "address",
            "Unter dieser Adresse antwortet kein Todolino.".into(),
        )
    };
    let registered: Value = client()?
        .post(format!("{address}/oauth/register"))
        .json(&json!({"client_name": format!("Routenplaner ({})", caller.site.origin.split_once("://").map_or("", |(_, host)| host)),
                      "redirect_uris": [redirect]}))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|_| no_answer())?
        .json()
        .await
        .map_err(|_| no_answer())?;
    let client_id = registered["client_id"].as_str().ok_or_else(no_answer)?;
    let (verifier, state) = (secret(), secret());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut url = Url::parse(&format!("{address}/oauth/authorize")).map_err(|_| no_answer())?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", &redirect)
        .append_pair("scope", SCOPES)
        .append_pair("state", &state)
        .append_pair("resource", &format!("{address}/mcp"))
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    let started = Started {
        address,
        client_id: client_id.to_owned(),
        verifier,
        redirect,
        state: digest(&state),
        expires: now() + 600,
    };
    let text = serde_json::to_string(&started)?;
    settings::set_secret(&app.db, &app.config.key, STARTED, &text).await?;
    Ok(Json(json!({"url": url.as_str()})))
}

#[derive(Deserialize)]
struct Back {
    #[serde(default)]
    code: String,
    #[serde(default)]
    state: String,
}

async fn finish_connecting(app: &App, back: Back) -> std::result::Result<bool, Failed> {
    let Some(text) = settings::secret(&app.db, &app.config.key, STARTED).await? else {
        return Ok(false);
    };
    let started: Started = serde_json::from_str(&text)?;
    if started.state != digest(&back.state) || started.expires < now() || back.code.is_empty() {
        return Ok(false);
    }
    settings::remove(&app.db, STARTED).await?;
    let form = [
        ("grant_type", "authorization_code"),
        ("code", back.code.as_str()),
        ("redirect_uri", started.redirect.as_str()),
        ("code_verifier", started.verifier.as_str()),
    ];
    let keys = fetch_keys(&started.address, &started.client_id, &form).await?;
    let text = serde_json::to_string(&keys)?;
    settings::set_secret(&app.db, &app.config.key, KEYS, &text).await?;
    let before = connection(app).await?;
    let mut connection = Connection {
        address: started.address,
        ..Connection::default()
    };
    keep(app, &connection).await?;
    let mut list = projects(app, &connection.address).await?;
    // The one Todolino offers, or the one chosen before; otherwise the admin chooses.
    let chosen = before.and_then(|b| b.project);
    connection.project = if list.len() == 1 {
        list.pop()
    } else {
        list.into_iter()
            .find(|p| chosen.as_ref().is_some_and(|c| c.id == p.id))
    };
    keep(app, &connection).await?;
    Ok(true)
}

async fn come_back(State(app): State<App>, Query(back): Query<Back>) -> Response {
    let to = match finish_connecting(&app, back).await {
        Ok(true) => "/server/feedback",
        Ok(false) | Err(Failed::Todolino(_)) => "/server/feedback#failed",
        Err(Failed::Service(e)) => return e.into_response(),
    };
    (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response()
}

#[derive(Deserialize)]
struct Chosen {
    id: String,
}

async fn choose_project(
    State(app): State<App>,
    Confirmed(_): Confirmed,
    Input(chosen): Input<Chosen>,
) -> Result<Json<Value>> {
    let Some(mut connection) = connection(&app).await? else {
        return Err(Error::NotFound);
    };
    let Ok(list) = projects(&app, &connection.address).await else {
        return Err(unreachable_board());
    };
    let Some(project) = list.into_iter().find(|p| p.id == chosen.id) else {
        return invalid("Dieses Projekt hat Todolino nicht freigegeben.");
    };
    connection.project = Some(project);
    keep(&app, &connection).await?;
    Ok(done())
}

async fn disconnect(State(app): State<App>, Confirmed(_): Confirmed) -> Result<Json<Value>> {
    for name in [CONNECTION, KEYS, STARTED] {
        settings::remove(&app.db, name).await?;
    }
    Ok(done())
}

fn unreachable_board() -> Error {
    Error::Unavailable("Todolino antwortet gerade nicht. Versuche es gleich noch einmal.".into())
}

// ---- the person's side ----

#[derive(Deserialize)]
struct Screen {
    page: String,
    width: u32,
    height: u32,
    theme: Theme,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Theme {
    Light,
    Dark,
}

/// The name of a page of the app. Its address is never passed on: it can hold places or the key of a ride.
fn page_name(path: &str) -> &'static str {
    match path {
        "/" => "Karte",
        "/routes" => "Routen",
        "/ride" => "Ausfahrt",
        "/together" => "Zusammen planen",
        "/account" => "Konto",
        "/login" => "Anmelden",
        "/server" | "/server/accounts" | "/server/mail" | "/server/storage" | "/server/address"
        | "/server/feedback" | "/server/operator" => "Server verwalten",
        "/operator" => "Betreiber und Datenschutz",
        "/about" => "Über diese App",
        _ => "Andere Seite",
    }
}

#[derive(Serialize)]
struct Line {
    label: &'static str,
    value: String,
}

/// What goes along with a message: (always, only if the person leaves it on).
fn context(me: &SignedIn, caller: &Caller, screen: &Screen) -> (Vec<Line>, Vec<Line>) {
    let line = |label, value: String| Line { label, value };
    let theme = match screen.theme {
        Theme::Light => "hell",
        Theme::Dark => "dunkel",
    };
    (
        about(&me.user, page_name(&screen.page)),
        vec![
            line("Gerät", caller.device.clone()),
            line(
                "Bildschirm",
                format!("{} × {}, {theme}", screen.width, screen.height),
            ),
        ],
    )
}

/// What goes along with every message.
fn about(user: &User, page: &str) -> Vec<Line> {
    let line = |label, value: String| Line { label, value };
    vec![
        line("Von", user.name.clone()),
        line("Seite", page.into()),
        line("Version", env!("CARGO_PKG_VERSION").into()),
    ]
}

/// The project cards go to, if everything is in place.
async fn target(app: &App) -> Result<Option<(Connection, String)>> {
    Ok(connection(app).await?.and_then(|c| {
        let project = c.project.as_ref()?.id.clone();
        (!c.broken).then_some((c, project))
    }))
}

async fn preview(
    State(app): State<App>,
    me: SignedIn,
    caller: Caller,
    Query(screen): Query<Screen>,
) -> Result<Json<Value>> {
    let (basic, device) = context(&me, &caller, &screen);
    Ok(Json(json!({
        "ready": target(&app).await?.is_some(),
        "basic": basic,
        "device": device,
    })))
}

/// Exactly these fields: there is nowhere to put a place or a ride.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Feedback {
    message: String,
    page: String,
    width: u32,
    height: u32,
    theme: Theme,
    /// Whether device and screen go along.
    device: bool,
}

/// The message as a quote, so that whoever reads the card sees what a person wrote; pictures are not loaded.
fn card(message: &str, lines: &[Line]) -> (String, String) {
    let line = message.lines().next().unwrap_or_default();
    let mut first: String = line.chars().take(80).collect();
    if first.len() < line.len() {
        first.push('…');
    }
    let quote: Vec<String> = message
        .lines()
        .map(|l| format!("> {}", l.replace("![", "!\\[")))
        .collect();
    let lines: Vec<String> = lines
        .iter()
        .map(|l| format!("- {}: {}", l.label, l.value))
        .collect();
    (
        format!("Rückmeldung: {first}"),
        format!("{}\n\n{}", quote.join("\n"), lines.join("\n")),
    )
}

/// The message as typed, if it can be sent.
fn checked_message(text: &str) -> Result<String> {
    let message = text.replace("\r\n", "\n").trim().to_owned();
    if message.is_empty() {
        return Err(Error::Field(
            "message",
            "Schreib kurz, worum es geht.".into(),
        ));
    }
    if message.chars().count() > MAX_MESSAGE {
        return Err(Error::Field(
            "message",
            "Das ist zu lang. Bitte höchstens 4.000 Zeichen.".into(),
        ));
    }
    Ok(message)
}

fn not_possible() -> Error {
    Error::Unavailable(
        "Rückmeldungen kommen gerade nicht an. Dein Text bleibt hier stehen: Versuche es später noch einmal.".into(),
    )
}

fn ended() -> Error {
    Error::Unavailable(
        "Rückmeldungen kommen nicht an: Wer den Server betreibt, muss die Verbindung erneuern. Dein Text bleibt hier stehen.".into(),
    )
}

fn unclear() -> Error {
    Error::Unavailable(
        "Todolino hat nicht geantwortet. Vielleicht ist deine Rückmeldung trotzdem angekommen: Wenn du noch einmal sendest, kann sie doppelt dort liegen. Dein Text bleibt hier stehen.".into(),
    )
}

/// Makes the card. Returns its text.
async fn deliver(app: &App, user_id: u64, message: &str, lines: &[Line]) -> Result<String> {
    let Some((mut connection, project)) = target(app).await? else {
        let broken = connection(app).await?.is_some_and(|c| c.broken);
        return Err(if broken { ended() } else { not_possible() });
    };
    brake::count(&app.db, &format!("feedback:{user_id}"), PER_HOUR, 60).await?;
    let (title, description) = card(message, lines);
    let sent = async {
        let key = access(app, &connection.address).await?;
        let arguments = json!({"projectID": project, "title": title, "description": description});
        call(&connection.address, &key, "create_task", arguments).await
    }
    .await;
    match sent {
        Ok(_) => Ok(description),
        Err(Failed::Todolino(Trouble::Ended)) => {
            connection.broken = true;
            keep(app, &connection).await?;
            Err(ended())
        }
        Err(Failed::Todolino(Trouble::Passing(cause))) => {
            tracing::warn!("todolino: {cause}");
            Err(not_possible())
        }
        Err(Failed::Todolino(Trouble::Unclear(cause))) => {
            tracing::warn!("todolino: {cause}");
            Err(unclear())
        }
        Err(Failed::Service(e)) => Err(e),
    }
}

async fn send(
    State(app): State<App>,
    me: SignedIn,
    caller: Caller,
    Input(feedback): Input<Feedback>,
) -> Result<Json<Value>> {
    let message = checked_message(&feedback.message)?;
    let screen = Screen {
        page: feedback.page,
        width: feedback.width,
        height: feedback.height,
        theme: feedback.theme,
    };
    let (mut lines, device) = context(&me, &caller, &screen);
    if feedback.device {
        lines.extend(device);
    }
    deliver(&app, me.user.id, &message, &lines).await?;
    Ok(done())
}

/// The same from an assistant: it sees no page and no screen, and is told what went along.
pub async fn from_assistant(app: &App, user: &User, message: &str) -> Result<Value> {
    let message = checked_message(message)?;
    let lines = about(user, "KI-Programm");
    let sent = deliver(app, user.id, &message, &lines).await?;
    Ok(json!({"sent": sent}))
}
