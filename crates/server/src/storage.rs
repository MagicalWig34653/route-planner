//! Where map files and pictures are kept. One S3 connection serves both; every S3 service works, because address,
//! region, bucket and keys are plain settings.

use crate::config::Config;
use crate::crypto::hex;
use crate::crypto::random_bytes;
use crate::error::{Error, Result};
use crate::settings;
use crate::sites;
use bytes::Bytes;
use object_store::aws::{AmazonS3, AmazonS3Builder};
use object_store::{ClientOptions, ObjectStoreExt, RetryConfig, path::Path};
use serde::{Deserialize, Serialize};
use sqlx::MySqlPool;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use url::Url;

/// How long other replicas may still use the old settings.
const FRESH: Duration = Duration::from_secs(10);

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Connection {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key: String,
}

impl Connection {
    /// The same place, whatever the key.
    pub fn same_place(&self, other: &Self) -> bool {
        self.endpoint == other.endpoint && self.bucket == other.bucket
    }

    pub fn checked(mut self) -> Result<Self> {
        let field = |name, text: &'static str| Err(Error::Field(name, text.into()));
        self.endpoint = self.endpoint.trim().trim_end_matches('/').to_lowercase();
        let url = Url::parse(&self.endpoint).ok();
        let fits = url.is_some_and(|u| {
            let host = u.host_str().unwrap_or_default();
            let safe = u.scheme() == "https" || (u.scheme() == "http" && is_near(host));
            safe && !host.is_empty()
                && u.path() == "/"
                && u.username().is_empty()
                && u.query().is_none()
        });
        if !fits {
            return field(
                "endpoint",
                "Trage die Adresse mit https:// ein, zum Beispiel https://s3.example.org.",
            );
        }
        self.bucket = self.bucket.trim().into();
        let plain =
            |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'.');
        if !(3..=63).contains(&self.bucket.len())
            || !self.bucket.bytes().all(plain)
            || self.bucket.contains("..")
        {
            return field(
                "bucket",
                "Ein Bucket-Name hat 3 bis 63 Zeichen: Kleinbuchstaben, Ziffern, Punkt und Bindestrich.",
            );
        }
        self.region = self.region.trim().into();
        if self.region.is_empty() {
            // What services without regions expect.
            self.region = "us-east-1".into();
        }
        self.access_key = self.access_key.trim().into();
        if self.access_key.is_empty() {
            return field("access_key", "Trage den Zugangsschlüssel ein.");
        }
        Ok(self)
    }

    pub fn open(&self, secret: &str, retries: usize) -> Result<AmazonS3> {
        let options = ClientOptions::new()
            .with_allow_http(self.endpoint.starts_with("http://"))
            .with_connect_timeout(Duration::from_secs(5))
            .with_timeout(Duration::from_secs(120));
        AmazonS3Builder::new()
            .with_client_options(options)
            .with_retry(RetryConfig {
                max_retries: retries,
                retry_timeout: Duration::from_secs(60),
                ..Default::default()
            })
            .with_endpoint(&self.endpoint)
            .with_region(&self.region)
            .with_bucket_name(&self.bucket)
            .with_access_key_id(&self.access_key)
            .with_secret_access_key(secret)
            .build()
            .map_err(|e| Error::Internal(format!("s3: {e}")))
    }

    /// Writes, reads and deletes a small object, so that a wrong setting shows now and not later.
    pub async fn try_out(&self, secret: &str) -> Result<()> {
        let store = self.open(secret, 1)?;
        let path = Path::from(format!("route-planner-check-{}", hex(&random_bytes::<8>())));
        let trial = async {
            store
                .put(&path, Bytes::from_static(b"check").into())
                .await?;
            store.get(&path).await?.bytes().await?;
            store.delete(&path).await
        };
        trial.await.map_err(|e| {
            tracing::warn!("s3 trial: {e}");
            Error::Invalid(explain(&e).into())
        })
    }
}

/// What to do about it, in words.
pub fn explain(e: &object_store::Error) -> &'static str {
    use object_store::Error as E;
    let text = e.to_string();
    match e {
        E::Unauthenticated { .. } | E::PermissionDenied { .. } => {
            "Der S3-Speicher lehnt den Schlüssel ab. Prüfe Zugangsschlüssel, geheimen Schlüssel und Rechte."
        }
        E::NotFound { .. } => "Diesen Bucket gibt es dort nicht.",
        _ if text.contains("InvalidAccessKeyId") || text.contains("SignatureDoesNotMatch") => {
            "Der S3-Speicher lehnt den Schlüssel ab. Prüfe Zugangsschlüssel, geheimen Schlüssel und Region."
        }
        _ if text.contains("507 Insufficient Storage") || text.contains("QuotaExceeded") => {
            "Der S3-Speicher ist voll. Schaffe dort Platz und versuche es noch einmal."
        }
        _ if text.contains("non-2xx status code: 5") => {
            "Der S3-Speicher meldet einen Fehler. Versuche es später noch einmal."
        }
        _ => "Unter dieser Adresse antwortet kein S3-Speicher.",
    }
}

/// Hosts in the same machine or network, where a missing encryption is nobody else's business.
pub fn is_near(host: &str) -> bool {
    match host.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local(),
        Err(_) => !host.contains('.') || sites::is_local(host),
    }
}

pub async fn connection(db: &MySqlPool) -> Result<Option<Connection>> {
    settings::get(db, "s3")
        .await?
        .map(|s| Ok(serde_json::from_str(&s)?))
        .transpose()
}

/// What is in use right now.
pub struct State {
    pub s3: Option<Arc<AmazonS3>>,
    pub map_in_s3: bool,
}

type Cached = Option<(Instant, Option<Connection>, String, Arc<State>)>;

#[derive(Clone)]
pub struct Storage {
    db: MySqlPool,
    config: Arc<Config>,
    cached: Arc<Mutex<Cached>>,
}

impl Storage {
    pub fn new(db: MySqlPool, config: Arc<Config>) -> Self {
        Self {
            db,
            config,
            cached: Arc::default(),
        }
    }

    pub async fn state(&self) -> Result<Arc<State>> {
        let mut cached = self.cached.lock().await;
        if let Some((read, _, _, state)) = &*cached
            && read.elapsed() < FRESH
        {
            return Ok(state.clone());
        }
        let connection = connection(&self.db).await?;
        let secret = self.secret().await?.unwrap_or_default();
        // The open connections of an unchanged client are worth keeping.
        let kept = match &*cached {
            Some((_, old, old_secret, state)) if *old == connection && *old_secret == secret => {
                state.s3.clone()
            }
            _ => None,
        };
        let s3 = match (&connection, kept) {
            (_, Some(s3)) => Some(s3),
            (Some(c), None) => Some(Arc::new(c.open(&secret, 3)?)),
            (None, None) => None,
        };
        let source = settings::get(&self.db, "map_source").await?;
        let state = Arc::new(State {
            map_in_s3: source.as_deref() == Some("s3") && s3.is_some(),
            s3,
        });
        *cached = Some((Instant::now(), connection, secret, state.clone()));
        Ok(state)
    }

    pub async fn secret(&self) -> Result<Option<String>> {
        settings::secret(&self.db, &self.config.key, "s3_secret_key").await
    }

    /// After a change, so that at least this replica uses it at once.
    pub async fn changed(&self) {
        if let Some(cached) = &mut *self.cached.lock().await
            && let Some(past) = Instant::now().checked_sub(FRESH)
        {
            cached.0 = past;
        }
    }

    pub async fn s3(&self) -> Result<Arc<AmazonS3>> {
        self.state().await?.s3.clone().ok_or(Error::Invalid(
            "Dafür muss zuerst ein S3-Speicher eingetragen sein.".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_hosts() {
        for near in ["localhost", "127.0.0.1", "10.0.0.5", "mailserver", "[::1]"] {
            assert!(is_near(near), "{near}");
        }
        for far in ["smtp.example.org", "203.0.113.4", "[2001:db8::1]"] {
            assert!(!is_near(far), "{far}");
        }
    }

    #[test]
    fn connections() {
        let c = |endpoint: &str, bucket: &str| {
            Connection {
                endpoint: endpoint.into(),
                region: "".into(),
                bucket: bucket.into(),
                access_key: "key".into(),
            }
            .checked()
        };
        assert_eq!(
            c("https://S3.example.org/", "maps").unwrap().endpoint,
            "https://s3.example.org"
        );
        assert_eq!(c("http://minio:9000", "maps").unwrap().region, "us-east-1");
        for (endpoint, bucket) in [
            ("http://s3.example.org", "maps"),
            ("https://s3.example.org/maps", "maps"),
            ("https://key:secret@s3.example.org", "maps"),
            ("https://s3.example.org", "Maps"),
            ("https://s3.example.org", "a/b"),
        ] {
            assert!(c(endpoint, bucket).is_err(), "{endpoint} {bucket}");
        }
    }

    #[test]
    fn a_full_store_is_not_an_absent_one() {
        let error = |text: &str| object_store::Error::Generic {
            store: "S3",
            source: text.into(),
        };
        let full = "Server returned non-2xx status code: 507 Insufficient Storage: ";
        assert!(explain(&error(full)).contains("voll"));
        let broken = "Server returned non-2xx status code: 500 Internal Server Error: ";
        assert!(explain(&error(broken)).contains("Fehler"));
        assert!(explain(&error("error sending request")).contains("antwortet kein"));
    }
}
