//! Addresses of the service: the app, `/data` (files for planning), `/l` (links), `/api`.

use crate::config::Config;
use crate::countries::Countries;
use crate::error::{Error, Result};
use crate::feedback;
use crate::links::{self, Sender};
use crate::mapfiles::{MapFiles, Range, parse_range};
use crate::proxy;
use crate::sessions::{self, SignedIn};
use crate::sites::{self, Site};
use crate::storage::Storage;
use crate::traffic::{Counted, Traffic};
use crate::{
    account, admin, connections, export, groups, loops, mcp, moving, operator, planning, register,
    rides, routes, signin, together, tours, training, wishes,
};
use axum::body::Body;
use axum::extract::{
    ConnectInfo, DefaultBodyLimit, FromRequest, FromRequestParts, Path, Request, State,
};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{any, get, post};
use axum::{Json, Router};
use bytes::Bytes;
use serde::de::DeserializeOwned;
use serde_json::json;
use sqlx::MySqlPool;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use tokio::sync::Notify;
use tower_http::compression::CompressionLayer;
use tower_http::services::ServeDir;

#[derive(Clone)]
pub struct App {
    pub db: MySqlPool,
    pub config: Arc<Config>,
    pub files: MapFiles,
    pub storage: Storage,
    /// Tells the worker for pictures that there is something to do.
    pub pictures_changed: Arc<Notify>,
    pub traffic: Arc<Traffic>,
    pub countries: Arc<Countries>,
}

/// Who asks and where: the address in use and the sender behind the reverse proxy.
#[derive(Clone)]
pub struct Caller {
    pub site: Site,
    pub ip: IpAddr,
    /// What limits count by.
    pub network: String,
    pub country: String,
    /// "Safari auf iPhone"
    pub device: String,
    /// The token of the session cookie, whatever it is worth.
    pub session: Option<String>,
}

/// JSON of a request; anything else is answered in words.
pub struct Input<T>(pub T);

impl<T: DeserializeOwned + Send> FromRequest<App> for Input<T> {
    type Rejection = Error;

    async fn from_request(request: Request, app: &App) -> Result<Self> {
        let known = request.extensions();
        let checked = known.get::<SignedIn>().cloned();
        let caller = known.get::<Caller>().cloned();
        match Json::from_request(request, app).await {
            Ok(Json(value)) => {
                // The rest of a request can come much later than its beginning. What was true then may be over.
                if let Some((me, caller)) = checked.zip(caller) {
                    me.check_again(app, &caller).await?;
                }
                Ok(Self(value))
            }
            Err(e) => {
                tracing::debug!("request not understood: {e}");
                Err(Error::Invalid(
                    "Da fehlt etwas oder ist falsch ausgefüllt.".into(),
                ))
            }
        }
    }
}

fn authority(parts: &Parts) -> &str {
    parts
        .headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .or_else(|| parts.uri.authority().map(|a| a.as_str()))
        .unwrap_or_default()
}

pub fn client_ip(app: &App, parts: &Parts) -> IpAddr {
    let peer = parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map_or(IpAddr::from([0, 0, 0, 0]), |c| c.0.ip());
    // Whatever bytes the sender put in front, the part of the proxy at the end still counts.
    let forwarded: Vec<_> = parts
        .headers
        .get_all("x-forwarded-for")
        .iter()
        .map(|v| String::from_utf8_lossy(v.as_bytes()))
        .collect();
    let forwarded = forwarded.iter().map(|v| v.as_ref());
    app.config.proxies.client_ip(peer, forwarded)
}

impl FromRequestParts<App> for Caller {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> {
        if let Some(caller) = parts.extensions.get::<Caller>() {
            return Ok(caller.clone());
        }
        let site = sites::by_authority(&app.db, authority(parts)).await?;
        let ip = client_ip(app, parts);
        let caller = Caller {
            ip,
            network: proxy::network(ip),
            country: app.countries.of(ip),
            device: sessions::device(&parts.headers),
            session: sessions::token(&site, &parts.headers),
            site,
        };
        parts.extensions.insert(caller.clone());
        Ok(caller)
    }
}

/// `/api` answers only at a known address, and changes only come from pages of that address.
async fn guard_api(State(app): State<App>, request: Request, next: Next) -> Result<Response> {
    let (mut parts, body) = request.into_parts();
    let caller = Caller::from_request_parts(&mut parts, &app).await?;
    if !matches!(parts.method, Method::GET | Method::HEAD) {
        let mut origins = parts.headers.get_all(header::ORIGIN).iter();
        if origins
            .next()
            .is_none_or(|o| o != caller.site.origin.as_str())
            || origins.next().is_some()
        {
            return Err(Error::Forbidden("Diese Anfrage kam nicht von der App."));
        }
    }
    let mut response = next.run(Request::from_parts(parts, body)).await;
    response
        .headers_mut()
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    Ok(response)
}

async fn ready(State(app): State<App>) -> Result<&'static str> {
    sqlx::query("SELECT 1 FROM sites LIMIT 1")
        .execute(&app.db)
        .await?;
    Ok("ready")
}

fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next() {
        Some("json") => "application/json",
        // Everything else is unpacked by the app itself.
        _ => "application/octet-stream",
    }
}

async fn map_file(
    State(app): State<App>,
    Path(name): Path<String>,
    method: Method,
    headers: HeaderMap,
) -> Result<Response> {
    let found = app.files.find(&name).await?;
    let meta = found.meta.clone();
    let etag = format!("\"{}\"", meta.etag);
    let text = |name| {
        headers
            .get(name)
            .and_then(|v: &HeaderValue| v.to_str().ok())
    };
    let caching = if name == "manifest.json" {
        "no-cache"
    } else {
        "public, max-age=86400"
    };
    let base = Response::builder()
        .header(header::ETAG, &etag)
        .header(header::CACHE_CONTROL, caching)
        .header(header::ACCEPT_RANGES, "bytes");
    let build = |b: axum::http::response::Builder, body| {
        b.body(body).map_err(|e| Error::Internal(e.to_string()))
    };
    if text(header::IF_NONE_MATCH).is_some_and(|v| {
        v.split(',')
            .any(|t| t.trim().trim_start_matches("W/") == etag)
    }) {
        return build(base.status(StatusCode::NOT_MODIFIED), Body::empty());
    }
    // A range of an older version must not be mixed with this one.
    let range = text(header::RANGE).filter(|_| text(header::IF_RANGE).is_none_or(|v| v == etag));
    let base = base.header(header::CONTENT_TYPE, content_type(&name));
    let (base, start, end) = match parse_range(range, meta.size) {
        Range::All => (base.status(StatusCode::OK), 0, meta.size),
        Range::Part(start, end) => {
            let part = format!("bytes {start}-{}/{}", end - 1, meta.size);
            (
                base.status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_RANGE, part),
                start,
                end,
            )
        }
        Range::Impossible => {
            let base = base
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{}", meta.size));
            return build(base, Body::empty());
        }
    };
    let base = base.header(header::CONTENT_LENGTH, end - start);
    let body = match method {
        Method::HEAD => Body::empty(),
        _ => Body::from_stream(app.files.stream(name, found, start, end)),
    };
    build(base, body)
}

async fn create_link(
    State(app): State<App>,
    caller: Caller,
    me: std::result::Result<SignedIn, Error>,
    gpx: Bytes,
) -> Result<Response> {
    let sender = match me {
        Ok(me) => Sender::Account(me.user.id),
        Err(Error::NotSignedIn) => Sender::Network(&caller.network),
        Err(e) => return Err(e),
    };
    let shared = links::create(&app.db, sender, &gpx).await?;
    let url = format!("{}/l/{}.gpx", caller.site.origin, shared.token);
    Ok((
        StatusCode::CREATED,
        Json(json!({"url": url, "expires_at": shared.expires_at})),
    )
        .into_response())
}

async fn open_link(
    State(app): State<App>,
    caller: Caller,
    Path(file): Path<String>,
) -> Result<Response> {
    if !caller.site.is_current() {
        let current = sites::current(&app.db).await?.origin;
        return Ok(Redirect::permanent(&format!("{current}/l/{file}")).into_response());
    }
    let token = file.strip_suffix(".gpx").ok_or(Error::NotFound)?;
    let gpx = links::read(&app.db, token).await?;
    let headers = [
        (header::CONTENT_TYPE, "application/gpx+xml"),
        (
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"route.gpx\"",
        ),
        (header::CACHE_CONTROL, "private, no-store"),
    ];
    Ok((headers, gpx).into_response())
}

/// Files of the app. Addresses without a dot belong to its pages; a missing file stays missing.
async fn app_files(State(app): State<App>, request: Request) -> Response {
    let path = request.uri().path().to_owned();
    let page = !path.rsplit('/').next().unwrap_or_default().contains('.');
    if !matches!(*request.method(), Method::GET | Method::HEAD) {
        return Error::NotFound.into_response();
    }
    let request = if page {
        let mut index = Request::new(Body::empty());
        *index.method_mut() = request.method().clone();
        *index.uri_mut() = axum::http::Uri::from_static("/index.html");
        *index.headers_mut() = request.headers().clone();
        index
    } else {
        request
    };
    let mut service = ServeDir::new(&app.config.app_dir).append_index_html_on_directories(false);
    let mut response = match service.try_call(request).await {
        Ok(r)
            if r.status() == StatusCode::NOT_FOUND
                || r.status().is_redirection() && r.status() != StatusCode::NOT_MODIFIED =>
        {
            return Error::NotFound.into_response();
        }
        Ok(r) => r.map(Body::new),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Error::NotFound.into_response();
        }
        Err(e) => return Error::Internal(format!("app files: {e}")).into_response(),
    };
    // Files in assets/ carry a digest in their name, everything else is asked for again.
    let caching = if path.starts_with("/assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(caching));
    response
}

/// Satellite pictures come straight from their provider, everything else from here.
const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; \
    style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https:; connect-src 'self' https:; \
    worker-src 'self' blob:; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

async fn finish(State(app): State<App>, request: Request, next: Next) -> Response {
    let map = request.uri().path().starts_with("/data/");
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    for (name, value) in [
        ("content-security-policy", CONTENT_SECURITY_POLICY),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("cross-origin-opener-policy", "same-origin"),
        (
            "permissions-policy",
            "geolocation=(self), camera=(), microphone=(), payment=()",
        ),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    if app.config.public_url.starts_with("https://") {
        headers.insert(
            "strict-transport-security",
            HeaderValue::from_static("max-age=31536000"),
        );
    }
    response.map(|body| Counted::body(body, app.traffic.clone(), map))
}

/// What the app asks for, still without the check where a request comes from.
pub fn api(app: App) -> Router<App> {
    let admins = admin::routes().layer(middleware::from_fn_with_state(
        app.clone(),
        sessions::admins_only,
    ));
    Router::new()
        .merge(signin::routes())
        .merge(register::routes())
        .merge(account::routes())
        .merge(moving::routes())
        .merge(export::routes())
        .merge(connections::routes())
        .merge(planning::routes())
        .merge(loops::routes())
        .merge(wishes::routes())
        .merge(rides::routes())
        .merge(together::routes())
        .merge(groups::routes())
        .merge(tours::routes())
        .merge(feedback::routes())
        .merge(training::routes())
        .merge(operator::routes())
        .nest("/admin", admins)
        .route(
            "/shared-links",
            post(create_link).layer(DefaultBodyLimit::max(links::MAX_SIZE)),
        )
        .fallback(any(|| async { Error::NotFound }))
        .layer(DefaultBodyLimit::max(64 * 1024))
        .merge(routes::routes())
}

pub fn router(app: App) -> Router {
    let api = api(app.clone()).layer(middleware::from_fn_with_state(app.clone(), guard_api));
    Router::new()
        .merge(connections::public_routes())
        .merge(mcp::routes())
        .merge(feedback::public_routes())
        .route("/ready", get(ready))
        .route("/address-check/{question}", get(moving::prove))
        .route("/l/{file}", get(open_link))
        .nest("/api", api)
        .fallback(app_files)
        .layer(CompressionLayer::new())
        .route("/data/{*name}", get(map_file))
        .route("/data/", any(|| async { Error::NotFound }))
        .layer(middleware::from_fn_with_state(app.clone(), finish))
        .with_state(app)
}
