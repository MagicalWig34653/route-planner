//! Assistants (Claude, ChatGPT, ...) that somebody lets into the account: OAuth 2.1 as MCP asks for it. The
//! assistant registers itself (RFC 7591), the person agrees on a page of the app, the assistant fetches its keys with
//! PKCE and renews them. The keys open `/mcp` and nothing else.

use crate::accounts::User;
use crate::brake;
use crate::crypto::{digest, secret};
use crate::error::{Error, Result, invalid};
use crate::mail;
use crate::sessions::{Confirmed, SignedIn};
use crate::web::{App, Caller, Input};
use axum::extract::rejection::{FormRejection, JsonRejection};
use axum::extract::{DefaultBodyLimit, Form, Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{MySqlConnection, MySqlExecutor, MySqlPool, Row};
use url::Url;

const KEY_SECONDS: u32 = 3600;
/// Unused for this long, a connection ends by itself; as long as a sign-in lasts.
const DAYS: u32 = crate::sessions::DAYS;
const MAX_CONNECTIONS: i64 = 50;
const REGISTRATIONS_PER_HOUR: i64 = 30;

/// What the app asks for.
pub fn routes() -> Router<App> {
    Router::new()
        .route("/connections", get(list).post(answer))
        .route("/connections/check", post(question))
        .route("/connections/{id}", delete(end))
}

/// What assistants ask for, without a cookie.
pub fn public_routes() -> Router<App> {
    Router::new()
        .route("/.well-known/oauth-protected-resource", get(resource))
        .route("/.well-known/oauth-protected-resource/mcp", get(resource))
        .route("/.well-known/oauth-authorization-server", get(server))
        .route("/oauth/register", post(register))
        .route("/oauth/token", post(token))
        .layer(DefaultBodyLimit::max(16 * 1024))
}

/// Each level includes the ones before it.
#[derive(Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    Read,
    Write,
    /// Run the server, for admins only.
    Admin,
}

impl Access {
    fn name(self) -> &'static str {
        match self {
            Access::Read => "read",
            Access::Write => "write",
            Access::Admin => "admin",
        }
    }
}

impl TryFrom<String> for Access {
    type Error = String;
    fn try_from(text: String) -> std::result::Result<Self, String> {
        match text.as_str() {
            "read" => Ok(Access::Read),
            "write" => Ok(Access::Write),
            "admin" => Ok(Access::Admin),
            _ => Err(format!("unknown access {text}")),
        }
    }
}

// ---- where to go ----

/// RFC 9728: who hands out keys for `/mcp`.
async fn resource(caller: Caller) -> Json<Value> {
    let origin = &caller.site.origin;
    Json(json!({
        "resource": format!("{origin}/mcp"),
        "authorization_servers": [origin],
        "bearer_methods_supported": ["header"],
        "resource_name": "Routenplaner",
    }))
}

/// RFC 8414.
async fn server(caller: Caller) -> Json<Value> {
    let origin = &caller.site.origin;
    Json(json!({
        "issuer": origin,
        "authorization_endpoint": format!("{origin}/oauth/authorize"),
        "token_endpoint": format!("{origin}/oauth/token"),
        "registration_endpoint": format!("{origin}/oauth/register"),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
        "authorization_response_iss_parameter_supported": true,
    }))
}

// ---- registration ----

/// An error as assistants read it: a code of the RFCs instead of a sentence.
enum Failure {
    Protocol(&'static str),
    Service(Error),
}

impl<E: Into<Error>> From<E> for Failure {
    fn from(e: E) -> Self {
        Failure::Service(e.into())
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        match self {
            Failure::Protocol(code) => {
                (StatusCode::BAD_REQUEST, Json(json!({"error": code}))).into_response()
            }
            Failure::Service(e) => e.into_response(),
        }
    }
}

fn on_this_computer(url: &Url) -> bool {
    url.scheme() == "http" && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

/// Where a code may go: https, or a program on the person's own computer.
fn is_return_address(uri: &str) -> bool {
    uri.len() <= 500
        && Url::parse(uri).is_ok_and(|u| {
            u.fragment().is_none()
                && u.host_str().is_some()
                && u.username().is_empty()
                && u.password().is_none()
                && (u.scheme() == "https" || on_this_computer(&u))
        })
}

/// Exactly a registered address; only a program on the own computer takes another port each time (RFC 8252).
fn is_registered(registered: &str, asked: &str) -> bool {
    let portless = |uri: &str| {
        let mut url = Url::parse(uri).ok().filter(on_this_computer)?;
        url.set_port(None).ok()?;
        Some(url)
    };
    registered == asked
        || is_return_address(asked)
            && portless(registered).is_some_and(|r| portless(asked) == Some(r))
}

#[derive(Deserialize)]
struct Registration {
    #[serde(default)]
    client_name: String,
    #[serde(default)]
    redirect_uris: Vec<String>,
}

/// The name comes from a stranger and is shown to people: nothing invisible, nothing that turns the text around.
fn shown_name(text: &str) -> String {
    let name: String = text
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
        })
        .take(60)
        .collect();
    match name.trim() {
        "" => "Unbekannte KI".into(),
        name => name.into(),
    }
}

async fn register(
    State(app): State<App>,
    caller: Caller,
    new: std::result::Result<Json<Registration>, JsonRejection>,
) -> std::result::Result<Response, Failure> {
    let Ok(Json(new)) = new else {
        return Err(Failure::Protocol("invalid_client_metadata"));
    };
    let uris = new.redirect_uris;
    if uris.is_empty() || uris.len() > 5 || !uris.iter().all(|u| is_return_address(u)) {
        return Err(Failure::Protocol("invalid_redirect_uri"));
    }
    brake::count(
        &app.db,
        &format!("register assistant {}", caller.network),
        REGISTRATIONS_PER_HOUR,
        60,
    )
    .await?;
    let (id, name) = (secret(), shown_name(&new.client_name));
    sqlx::query("INSERT INTO oauth_clients (id, name, redirect_uris, created_at) VALUES (?, ?, ?, UTC_TIMESTAMP())")
        .bind(&id)
        .bind(&name)
        .bind(serde_json::to_string(&uris)?)
        .execute(&app.db)
        .await?;
    let client = json!({
        "client_id": id,
        "client_name": name,
        "redirect_uris": uris,
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    Ok((StatusCode::CREATED, no_store(), Json(client)).into_response())
}

fn no_store() -> [(header::HeaderName, &'static str); 1] {
    [(header::CACHE_CONTROL, "no-store")]
}

// ---- consent ----

/// What the assistant put into the address of the consent page.
#[derive(Deserialize)]
#[serde(default)]
#[derive(Default)]
struct Request {
    response_type: String,
    client_id: String,
    redirect_uri: String,
    code_challenge: String,
    code_challenge_method: String,
    state: Option<String>,
    resource: Option<String>,
}

fn is_ours(origin: &str, resource: Option<&str>) -> bool {
    resource.is_none_or(|r| {
        let r = r.trim_end_matches('/');
        r == origin || r.strip_prefix(origin) == Some("/mcp")
    })
}

/// Name of the assistant. A bad request is told to the person and not to the assistant: anybody can register an
/// address, and nobody should be led there without having agreed to anything.
async fn examine(db: &MySqlPool, origin: &str, request: &Request) -> Result<String> {
    let row = sqlx::query("SELECT name, redirect_uris FROM oauth_clients WHERE id = ?")
        .bind(&request.client_id)
        .fetch_optional(db)
        .await?;
    let known = match row {
        Some(row) => {
            let uris: Vec<String> = serde_json::from_str(row.try_get("redirect_uris")?)?;
            uris.iter()
                .any(|u| is_registered(u, &request.redirect_uri))
                .then(|| row.try_get("name"))
                .transpose()?
        }
        None => None,
    };
    let Some(name) = known else {
        return invalid(
            "Diese Anfrage gehört zu keiner bekannten KI. Beginne die Verbindung dort noch einmal von vorn.",
        );
    };
    let is_challenge = request.code_challenge_method == "S256"
        && request.code_challenge.len() == 43
        && request
            .code_challenge
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if request.response_type != "code"
        || !is_challenge
        || !is_ours(origin, request.resource.as_deref())
    {
        return invalid(
            "Diese KI fragt auf eine Art, die hier nicht geht. Beginne die Verbindung dort noch einmal von vorn.",
        );
    }
    Ok(name)
}

/// The registered address with the answer; `iss` says whose answer it is (RFC 9207).
fn go_back(origin: &str, request: &Request, name: &str, value: &str) -> Result<Json<Value>> {
    let mut url = Url::parse(&request.redirect_uri).map_err(|e| Error::Internal(e.to_string()))?;
    let mut query = url.query_pairs_mut();
    query.append_pair(name, value);
    if let Some(state) = &request.state {
        query.append_pair("state", state);
    }
    query.append_pair("iss", origin);
    drop(query);
    Ok(Json(json!({"go_to": url.as_str()})))
}

#[derive(Deserialize)]
struct Question {
    request: Request,
}

/// For the consent page: who asks, where the answer goes, and what this person can allow.
async fn question(
    State(app): State<App>,
    caller: Caller,
    me: SignedIn,
    Input(q): Input<Question>,
) -> Result<Json<Value>> {
    let origin = &caller.site.origin;
    let name = examine(&app.db, origin, &q.request).await?;
    let url = Url::parse(&q.request.redirect_uri).map_err(|e| Error::Internal(e.to_string()))?;
    let returns_to = if on_this_computer(&url) {
        "deinem Computer"
    } else {
        url.host_str().unwrap_or_default()
    };
    let mut access = vec![Access::Read, Access::Write];
    if me.user.is_admin {
        access.push(Access::Admin);
    }
    Ok(Json(
        json!({"name": name, "returns_to": returns_to, "access": access}),
    ))
}

#[derive(Deserialize)]
struct Answer {
    request: Request,
    /// Nothing: the person said no.
    access: Option<Access>,
}

async fn answer(
    State(app): State<App>,
    caller: Caller,
    Confirmed(me): Confirmed,
    Input(a): Input<Answer>,
) -> Result<Json<Value>> {
    let (origin, request) = (&caller.site.origin, &a.request);
    let name = examine(&app.db, origin, request).await?;
    let Some(access) = a.access else {
        return go_back(origin, request, "error", "access_denied");
    };
    if access == Access::Admin && !me.user.is_admin {
        return Err(Error::Forbidden("Das können nur Admins."));
    }
    // Codes count too: each can become a connection.
    let count: i64 = sqlx::query_scalar(
        "SELECT (SELECT COUNT(*) FROM connections WHERE user_id = ?) + (SELECT COUNT(*) FROM oauth_codes WHERE user_id = ?)",
    )
        .bind(me.user.id)
        .bind(me.user.id)
        .fetch_one(&app.db)
        .await?;
    if count >= MAX_CONNECTIONS {
        return invalid("Trenne zuerst eine KI, die du nicht mehr nutzt.");
    }
    let code = secret();
    sqlx::query(
        "INSERT INTO oauth_codes (code_hash, client_id, user_id, access, redirect_uri, challenge, expires_at) \
         VALUES (?, ?, ?, ?, ?, ?, UTC_TIMESTAMP() + INTERVAL 5 MINUTE)",
    )
    .bind(digest(&code))
    .bind(&request.client_id)
    .bind(me.user.id)
    .bind(access.name())
    .bind(&request.redirect_uri)
    .bind(&request.code_challenge)
    .execute(&app.db)
    .await?;
    let allowed = match access {
        Access::Read => "deine Routen ansehen",
        Access::Write => "deine Routen ansehen und ändern",
        Access::Admin => "deine Routen ansehen und ändern und den Server verwalten",
    };
    mail::notify(
        &app,
        me.user.email,
        "Eine KI wurde mit deinem Konto verbunden",
        format!(
            "Hallo {},\n\n„{}“ darf jetzt {allowed}. Unter „Konto“ kannst du die Verbindung jederzeit trennen.\n\n\
             Warst du das nicht? Dann trenne sie dort sofort und melde alle anderen Geräte ab:\n{origin}/account",
            me.user.name, name
        ),
    );
    go_back(origin, request, "code", &code)
}

// ---- keys ----

#[derive(Deserialize)]
#[serde(default)]
#[derive(Default)]
struct KeyRequest {
    grant_type: String,
    client_id: String,
    code: String,
    redirect_uri: String,
    code_verifier: String,
    refresh_token: String,
    resource: Option<String>,
}

struct Keys {
    access: String,
    refresh: String,
}

impl Keys {
    /// `family` is the same for all refresh tokens of one connection.
    fn new(family: &str) -> Self {
        Self {
            access: secret(),
            refresh: format!("{family}.{}", secret()),
        }
    }

    fn handed_over(self) -> Value {
        json!({
            "access_token": self.access,
            "token_type": "Bearer",
            "expires_in": KEY_SECONDS,
            "refresh_token": self.refresh,
        })
    }
}

const BAD_GRANT: Failure = Failure::Protocol("invalid_grant");

async fn token(
    State(app): State<App>,
    caller: Caller,
    request: std::result::Result<Form<KeyRequest>, FormRejection>,
) -> std::result::Result<Response, Failure> {
    let Ok(Form(request)) = request else {
        return Err(Failure::Protocol("invalid_request"));
    };
    if !is_ours(&caller.site.origin, request.resource.as_deref()) {
        return Err(Failure::Protocol("invalid_target"));
    }
    let keys = match request.grant_type.as_str() {
        "authorization_code" => redeem(&app.db, request).await?,
        "refresh_token" => renew(&app.db, request).await?,
        _ => return Err(Failure::Protocol("unsupported_grant_type")),
    };
    Ok((no_store(), Json(keys.handed_over())).into_response())
}

async fn redeem(db: &MySqlPool, request: KeyRequest) -> std::result::Result<Keys, Failure> {
    let hash = digest(&request.code);
    let mut tx = db.begin().await?;
    let row = sqlx::query(
        "SELECT c.client_id, c.user_id, c.access, c.redirect_uri, c.challenge, \
         c.expires_at > UTC_TIMESTAMP() AND NOT u.is_blocked AND (c.access <> 'admin' OR u.is_admin) AS is_good \
         FROM oauth_codes c JOIN users u ON u.id = c.user_id WHERE c.code_hash = ? FOR UPDATE",
    )
    .bind(&hash)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(BAD_GRANT)?;
    // Used up whatever comes next: a code is good for one try.
    sqlx::query("DELETE FROM oauth_codes WHERE code_hash = ?")
        .bind(&hash)
        .execute(&mut *tx)
        .await?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(request.code_verifier.as_bytes()));
    let is_right = row.try_get::<i64, _>("is_good")? == 1
        && row.try_get::<String, _>("client_id")? == request.client_id
        && row.try_get::<String, _>("redirect_uri")? == request.redirect_uri
        && (43..=128).contains(&request.code_verifier.len())
        && row.try_get::<String, _>("challenge")? == challenge;
    if !is_right {
        tx.commit().await?;
        return Err(BAD_GRANT);
    }
    let family = secret();
    let keys = Keys::new(&family);
    // The same assistant again: the new permission takes the place of the old one.
    sqlx::query(
        "REPLACE INTO connections (user_id, client_id, access, access_hash, access_expires_at, refresh_hash, \
         family_hash, refresh_expires_at, created_at) VALUES (?, ?, ?, ?, UTC_TIMESTAMP() + INTERVAL ? SECOND, ?, ?, \
         UTC_TIMESTAMP() + INTERVAL ? DAY, UTC_TIMESTAMP())",
    )
    .bind(row.try_get::<u64, _>("user_id")?)
    .bind(&request.client_id)
    .bind(row.try_get::<String, _>("access")?)
    .bind(digest(&keys.access))
    .bind(KEY_SECONDS)
    .bind(digest(&keys.refresh))
    .bind(digest(&family))
    .bind(DAYS)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(keys)
}

async fn renew(db: &MySqlPool, request: KeyRequest) -> std::result::Result<Keys, Failure> {
    let (family, _) = request.refresh_token.split_once('.').ok_or(BAD_GRANT)?;
    let keys = Keys::new(family);
    let renewed = sqlx::query(
        "UPDATE connections c JOIN users u ON u.id = c.user_id \
         SET c.refresh_hash = ?, c.access_hash = ?, \
         c.access_expires_at = UTC_TIMESTAMP() + INTERVAL ? SECOND, \
         c.refresh_expires_at = UTC_TIMESTAMP() + INTERVAL ? DAY \
         WHERE c.refresh_hash = ? AND c.client_id = ? AND c.refresh_expires_at > UTC_TIMESTAMP() AND NOT u.is_blocked",
    )
    .bind(digest(&keys.refresh))
    .bind(digest(&keys.access))
    .bind(KEY_SECONDS)
    .bind(DAYS)
    .bind(digest(&request.refresh_token))
    .bind(&request.client_id)
    .execute(db)
    .await?;
    if renewed.rows_affected() > 0 {
        return Ok(keys);
    }
    // One that was already exchanged turns up again: somebody has a copy, so nobody keeps the connection.
    let ended = sqlx::query("DELETE FROM connections WHERE family_hash = ? AND client_id = ?")
        .bind(digest(family))
        .bind(&request.client_id)
        .execute(db)
        .await?;
    if ended.rows_affected() > 0 {
        tracing::warn!("a connection was ended because an old key was shown again");
    }
    Err(BAD_GRANT)
}

/// Who an assistant acts for, and how far.
pub struct Visitor {
    pub user: User,
    pub access: Access,
}

/// The connection a key belongs to, if it still opens anything.
pub async fn by_key(db: &MySqlPool, key: &str) -> Result<Option<Visitor>> {
    #[derive(sqlx::FromRow)]
    struct Found {
        #[sqlx(flatten)]
        user: User,
        connection_id: u64,
        access: String,
        is_stale: i64,
    }
    let found: Option<Found> = sqlx::query_as(
        "SELECT u.id, u.handle, u.name, u.email, u.is_admin, c.id AS connection_id, c.access, \
         COALESCE(c.last_used_at < UTC_TIMESTAMP() - INTERVAL 5 MINUTE, 1) AS is_stale \
         FROM connections c JOIN users u ON u.id = c.user_id \
         WHERE c.access_hash = ? AND c.access_expires_at > UTC_TIMESTAMP() AND NOT u.is_blocked",
    )
    .bind(digest(key))
    .fetch_optional(db)
    .await?;
    let Some(found) = found else { return Ok(None) };
    if found.is_stale == 1 {
        sqlx::query("UPDATE connections SET last_used_at = UTC_TIMESTAMP() WHERE id = ?")
            .bind(found.connection_id)
            .execute(db)
            .await?;
    }
    let mut access = Access::try_from(found.access).map_err(Error::Internal)?;
    if access == Access::Admin && !found.user.is_admin {
        access = Access::Write;
    }
    Ok(Some(Visitor {
        user: found.user,
        access,
    }))
}

// ---- the list in the account ----

async fn list(State(app): State<App>, me: SignedIn) -> Result<Json<Value>> {
    let all = sqlx::query(
        "SELECT c.id, k.name, c.access, DATE_FORMAT(c.created_at, '%Y-%m-%dT%TZ') AS created_at, \
         DATE_FORMAT(c.last_used_at, '%Y-%m-%dT%TZ') AS last_used_at \
         FROM connections c JOIN oauth_clients k ON k.id = c.client_id \
         WHERE c.user_id = ? AND c.refresh_expires_at > UTC_TIMESTAMP() ORDER BY c.id DESC",
    )
    .bind(me.user.id)
    .fetch_all(&app.db)
    .await?
    .iter()
    .map(|r| {
        Ok(json!({
            "id": r.try_get::<u64, _>("id")?,
            "name": r.try_get::<String, _>("name")?,
            "access": r.try_get::<String, _>("access")?,
            "created_at": r.try_get::<String, _>("created_at")?,
            "last_used_at": r.try_get::<Option<String>, _>("last_used_at")?,
        }))
    })
    .collect::<Result<Vec<_>>>()?;
    Ok(Json(json!({"connections": all})))
}

async fn end(State(app): State<App>, me: SignedIn, Path(id): Path<u64>) -> Result<Json<Value>> {
    let ended = sqlx::query("DELETE FROM connections WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(me.user.id)
        .execute(&app.db)
        .await?;
    if ended.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    Ok(Json(json!({"done": true})))
}

/// Somebody secures the account again: whatever was let in is out.
pub async fn end_all(db: &mut MySqlConnection, user_id: u64) -> Result<()> {
    // Codes first: one that is being exchanged right now is a connection by the time those are deleted.
    for sql in [
        "DELETE FROM oauth_codes WHERE user_id = ?",
        "DELETE FROM connections WHERE user_id = ?",
    ] {
        sqlx::query(sql).bind(user_id).execute(&mut *db).await?;
    }
    Ok(())
}

/// Somebody is no admin any more. If they become one again, their assistants do not.
pub async fn no_longer_admin(db: impl MySqlExecutor<'_>, user_id: u64) -> Result<()> {
    sqlx::query("UPDATE connections SET access = 'write' WHERE user_id = ? AND access = 'admin'")
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}
