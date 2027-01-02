//! Who is signed in. The browser keeps a random token in a cookie scripts cannot read, the database its digest.

use crate::accounts::User;
use crate::crypto::{digest, secret};
use crate::error::{Error, Result};
use crate::sites::Site;
use crate::web::{App, Caller};
use axum::extract::{FromRequestParts, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, header, request::Parts};
use axum::middleware::Next;
use axum::response::Response;
use sqlx::MySqlExecutor;

/// The longest browsers keep a cookie; every visit starts it anew.
pub const DAYS: u32 = 400;
/// How long somebody counts as confirmed for important changes.
const CONFIRMED_MINUTES: u32 = 15;

const NO_ADMIN: Error = Error::Forbidden("Das können nur Admins.");

#[derive(Clone, sqlx::FromRow)]
pub struct SignedIn {
    #[sqlx(flatten)]
    pub user: User,
    pub session_id: u64,
    is_confirmed: i64,
    is_stale: i64,
}

impl SignedIn {
    /// Somebody an assistant acts for: no session of a browser. Confirmed only for what the person was asked about.
    pub fn through_assistant(user: User, is_confirmed: bool) -> Self {
        Self {
            user,
            session_id: 0,
            is_confirmed: is_confirmed.into(),
            is_stale: 0,
        }
    }

    /// Whether all of this still holds, for requests that took their time.
    pub async fn check_again(&self, app: &App, caller: &Caller) -> Result<()> {
        if self.session_id == 0 {
            return Ok(()); // an assistant, checked after its request was complete
        }
        let now = load(app, caller).await?;
        if self.is_confirmed() && !now.is_confirmed() {
            return Err(Error::ConfirmIdentity);
        }
        if self.user.is_admin && !now.user.is_admin {
            return Err(NO_ADMIN);
        }
        Ok(())
    }

    pub fn is_assistant(&self) -> bool {
        self.session_id == 0
    }

    pub fn is_confirmed(&self) -> bool {
        self.is_confirmed == 1
    }
}

/// With https the prefix makes browsers refuse a cookie that came from another host or over plain http.
fn cookie_name(site: &Site) -> &'static str {
    if site.secure() {
        "__Host-session"
    } else {
        "session"
    }
}

pub fn token(site: &Site, headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(name, _)| *name == cookie_name(site))
        .map(|(_, value)| value.to_owned())
}

pub type Cookie = [(HeaderName, HeaderValue); 1];

pub fn cookie(site: &Site, token: Option<&str>) -> Result<Cookie> {
    let secure = if site.secure() { "; Secure" } else { "" };
    let age = token.map_or(0, |_| DAYS * 24 * 3600);
    let text = format!(
        "{}={}; Path=/; HttpOnly; SameSite=Strict; Max-Age={age}{secure}",
        cookie_name(site),
        token.unwrap_or_default()
    );
    let value = HeaderValue::from_str(&text).map_err(|e| Error::Internal(e.to_string()))?;
    Ok([(header::SET_COOKIE, value)])
}

/// Signs somebody in who has just proved who they are.
pub async fn start(app: &App, caller: &Caller, user_id: u64) -> Result<Cookie> {
    if let Some(old) = &caller.session {
        end(&app.db, old).await?;
    }
    let token = secret();
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, site_id, device, country, created_at, last_seen_at, confirmed_at) \
         VALUES (?, ?, ?, ?, ?, UTC_TIMESTAMP(), UTC_TIMESTAMP(), UTC_TIMESTAMP())",
    )
    .bind(digest(&token))
    .bind(user_id)
    .bind(caller.site.id)
    .bind(&caller.device)
    .bind(&caller.country)
    .execute(&app.db)
    .await?;
    sqlx::query("UPDATE users SET last_seen_on = UTC_DATE() WHERE id = ?")
        .bind(user_id)
        .execute(&app.db)
        .await?;
    cookie(&caller.site, Some(&token))
}

pub async fn end(db: impl MySqlExecutor<'_>, token: &str) -> Result<()> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
        .bind(digest(token))
        .execute(db)
        .await?;
    Ok(())
}

/// Signs a person out everywhere, `except` for one session.
pub async fn end_all(db: impl MySqlExecutor<'_>, user_id: u64, except: Option<u64>) -> Result<()> {
    sqlx::query("DELETE FROM sessions WHERE user_id = ? AND id <> ?")
        .bind(user_id)
        .bind(except.unwrap_or(0))
        .execute(db)
        .await?;
    Ok(())
}

pub async fn confirm(app: &App, session_id: u64) -> Result<()> {
    sqlx::query("UPDATE sessions SET confirmed_at = UTC_TIMESTAMP() WHERE id = ?")
        .bind(session_id)
        .execute(&app.db)
        .await?;
    Ok(())
}

async fn load(app: &App, caller: &Caller) -> Result<SignedIn> {
    let token = caller.session.as_ref().ok_or(Error::NotSignedIn)?;
    let found: SignedIn = sqlx::query_as(
        "SELECT u.id, u.handle, u.name, u.email, u.is_admin, s.id AS session_id, \
         s.confirmed_at > UTC_TIMESTAMP() - INTERVAL ? MINUTE AS is_confirmed, \
         s.last_seen_at < UTC_TIMESTAMP() - INTERVAL 1 HOUR AS is_stale \
         FROM sessions s JOIN users u ON u.id = s.user_id WHERE s.token_hash = ? AND s.site_id = ? \
         AND NOT u.is_blocked AND s.last_seen_at > UTC_TIMESTAMP() - INTERVAL ? DAY",
    )
    .bind(CONFIRMED_MINUTES)
    .bind(digest(token))
    .bind(caller.site.id)
    .bind(DAYS)
    .fetch_optional(&app.db)
    .await?
    .ok_or(Error::NotSignedIn)?;
    if found.is_stale == 1 {
        sqlx::query("UPDATE sessions SET last_seen_at = UTC_TIMESTAMP(), country = ? WHERE id = ?")
            .bind(&caller.country)
            .bind(found.session_id)
            .execute(&app.db)
            .await?;
        sqlx::query("UPDATE users SET last_seen_on = UTC_DATE() WHERE id = ?")
            .bind(found.user.id)
            .execute(&app.db)
            .await?;
    }
    Ok(found)
}

impl FromRequestParts<App> for SignedIn {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> {
        if let Some(found) = parts.extensions.get::<SignedIn>() {
            return Ok(found.clone());
        }
        let caller = Caller::from_request_parts(parts, app).await?;
        let found = load(app, &caller).await?;
        parts.extensions.insert(found.clone());
        Ok(found)
    }
}

/// Somebody signed in who proved in the last minutes who they are. For everything that changes who gets in.
pub struct Confirmed(pub SignedIn);

impl FromRequestParts<App> for Confirmed {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> {
        let me = SignedIn::from_request_parts(parts, app).await?;
        if me.is_confirmed() {
            Ok(Self(me))
        } else {
            Err(Error::ConfirmIdentity)
        }
    }
}

/// In front of everything below `/api/admin`.
pub async fn admins_only(State(app): State<App>, request: Request, next: Next) -> Result<Response> {
    let (mut parts, body) = request.into_parts();
    let me = SignedIn::from_request_parts(&mut parts, &app).await?;
    if !me.user.is_admin {
        return Err(NO_ADMIN);
    }
    Ok(next.run(Request::from_parts(parts, body)).await)
}

/// "Safari auf iPhone", for the list of devices.
pub fn device(headers: &HeaderMap) -> String {
    let agent = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let pick = |list: &[(&str, &'static str)]| {
        list.iter()
            .find(|(part, _)| agent.contains(part))
            .map(|(_, name)| *name)
    };
    let browser = pick(&[
        ("Edg", "Edge"),
        ("OPR/", "Opera"),
        ("SamsungBrowser", "Samsung Internet"),
        ("Firefox", "Firefox"),
        ("FxiOS", "Firefox"),
        ("CriOS", "Chrome"),
        ("Chrome", "Chrome"),
        ("Safari", "Safari"),
    ]);
    let system = pick(&[
        ("iPhone", "iPhone"),
        ("iPad", "iPad"),
        ("Android", "Android"),
        ("Macintosh", "Mac"),
        ("Windows", "Windows"),
        ("CrOS", "Chromebook"),
        ("Linux", "Linux"),
    ]);
    match (browser, system) {
        (Some(b), Some(s)) => format!("{b} auf {s}"),
        (Some(one), None) | (None, Some(one)) => one.into(),
        (None, None) => "Unbekanntes Gerät".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices() {
        let name = |agent: &'static str| {
            device(
                &[(header::USER_AGENT, HeaderValue::from_static(agent))]
                    .into_iter()
                    .collect(),
            )
        };
        assert_eq!(
            name(
                "Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X) AppleWebKit/605.1.15 Version/19.0 Mobile/15E148 Safari/604.1"
            ),
            "Safari auf iPhone"
        );
        assert_eq!(
            name(
                "Mozilla/5.0 (Linux; Android 16; Pixel 9) AppleWebKit/537.36 Chrome/142.0 Mobile Safari/537.36"
            ),
            "Chrome auf Android"
        );
        assert_eq!(name("curl/8"), "Unbekanntes Gerät");
    }

    #[test]
    fn the_cookie_is_found_by_its_exact_name() {
        let site = Site {
            id: 1,
            origin: "https://a.example.org".into(),
            role: "current".into(),
        };
        let headers: HeaderMap = [(
            header::COOKIE,
            HeaderValue::from_static("session=no; x__Host-session=no; __Host-session=yes"),
        )]
        .into_iter()
        .collect();
        assert_eq!(token(&site, &headers).as_deref(), Some("yes"));
        assert!(
            cookie(&site, Some("t")).unwrap()[0]
                .1
                .to_str()
                .unwrap()
                .ends_with("; Secure")
        );
    }
}
