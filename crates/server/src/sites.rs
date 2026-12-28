//! The addresses this service answers at. One is current; after a move the previous one stays for a while.
//! Everything that depends on an address (passkeys, links, cookies) uses the stored one, never what a request says.

use crate::error::{Error, Result};
use crate::settings;
use sqlx::{Connection, MySqlConnection, MySqlPool};
use url::Url;

#[derive(Clone, Debug, PartialEq, sqlx::FromRow)]
pub struct Site {
    pub id: u64,
    pub origin: String,
    pub role: String,
}

/// `https://host[:port]`, lower case, or `None`. Plain http is only fit for the own computer, where browsers
/// allow passkeys without a certificate.
pub fn parse_origin(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches('/');
    let text = if text.contains("://") {
        text.to_string()
    } else {
        format!("https://{text}")
    };
    let url = Url::parse(&text).ok()?;
    let host = url.host_str()?;
    let local = is_local(host);
    let plain = url.path() == "/" && url.query().is_none() && url.fragment().is_none();
    let nobody = url.username().is_empty() && url.password().is_none();
    let named = matches!(url.host(), Some(url::Host::Domain(d)) if local || (d.contains('.') && !d.ends_with('.')));
    let secure = url.scheme() == "https" || (url.scheme() == "http" && local);
    (plain && nobody && named && secure).then(|| url.origin().ascii_serialization())
}

pub fn is_local(host: &str) -> bool {
    host == "localhost" || host.ends_with(".localhost")
}

impl Site {
    /// Host and port, as a browser sends it.
    pub fn authority(&self) -> &str {
        self.origin.split("://").nth(1).unwrap_or_default()
    }

    /// Host without port: what a passkey is bound to.
    pub fn host(&self) -> &str {
        self.authority().split(':').next().unwrap_or_default()
    }

    pub fn is_current(&self) -> bool {
        self.role == "current"
    }

    pub fn secure(&self) -> bool {
        self.origin.starts_with("https://")
    }
}

pub async fn all(db: &MySqlPool) -> Result<Vec<Site>> {
    Ok(
        sqlx::query_as("SELECT id, origin, role FROM sites ORDER BY role, id")
            .fetch_all(db)
            .await?,
    )
}

pub async fn current(db: &MySqlPool) -> Result<Site> {
    sqlx::query_as("SELECT id, origin, role FROM sites WHERE role = 'current'")
        .fetch_optional(db)
        .await?
        .ok_or(Error::Internal("no current address".into()))
}

/// The site a request was sent to.
pub async fn by_authority(db: &MySqlPool, authority: &str) -> Result<Site> {
    let authority = authority.to_ascii_lowercase();
    all(db)
        .await?
        .into_iter()
        .find(|s| s.authority() == authority)
        .ok_or(Error::WrongAddress)
}

/// Makes `origin` the current address. Without any passkey yet there is nothing to move, only to correct.
pub async fn move_to(db: &mut MySqlConnection, origin: &str) -> Result<()> {
    let current: Option<(u64, String)> =
        sqlx::query_as("SELECT id, origin FROM sites WHERE role = 'current' FOR UPDATE")
            .fetch_optional(&mut *db)
            .await?;
    if let Some((id, known)) = current {
        if known == origin {
            return Ok(());
        }
        let in_use: Option<u64> =
            sqlx::query_scalar("SELECT id FROM passkeys WHERE site_id = ? LIMIT 1")
                .bind(id)
                .fetch_optional(&mut *db)
                .await?;
        let sql = if in_use.is_some() {
            "UPDATE sites SET role = 'previous', since = UTC_TIMESTAMP() WHERE id = ?"
        } else {
            "DELETE FROM sites WHERE id = ?"
        };
        sqlx::query(sql).bind(id).execute(&mut *db).await?;
    }
    sqlx::query(
        "INSERT INTO sites (origin, role, since) VALUES (?, 'current', UTC_TIMESTAMP()) \
         ON DUPLICATE KEY UPDATE role = 'current', since = UTC_TIMESTAMP()",
    )
    .bind(origin)
    .execute(&mut *db)
    .await?;
    Ok(())
}

/// Takes over the address from the environment, once per change there. A move made inside the app stays.
pub async fn prepare(db: &mut MySqlConnection, public_url: &str) -> Result<()> {
    if settings::get(&mut *db, "public_url").await?.as_deref() == Some(public_url) {
        return Ok(());
    }
    let mut tx = db.begin().await?;
    move_to(&mut tx, public_url).await?;
    settings::set(&mut *tx, "public_url", public_url).await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(
            parse_origin("https://Routes.Example.org/").as_deref(),
            Some("https://routes.example.org")
        );
        assert_eq!(
            parse_origin("routes.example.org").as_deref(),
            Some("https://routes.example.org")
        );
        assert_eq!(
            parse_origin("https://routes.example.org:8443").as_deref(),
            Some("https://routes.example.org:8443")
        );
        assert_eq!(
            parse_origin("http://localhost:8080").as_deref(),
            Some("http://localhost:8080")
        );
        for bad in [
            "http://routes.example.org",
            "https://203.0.113.4",
            "https://routes.example.org/path",
            "https://user@routes.example.org",
            "https://intranet",
            "ftp://routes.example.org",
            "",
        ] {
            assert_eq!(parse_origin(bad), None, "{bad}");
        }
    }

    #[test]
    fn parts() {
        let site = Site {
            id: 1,
            origin: "https://a.example.org:8443".into(),
            role: "current".into(),
        };
        assert_eq!(
            (site.authority(), site.host()),
            ("a.example.org:8443", "a.example.org")
        );
    }
}
