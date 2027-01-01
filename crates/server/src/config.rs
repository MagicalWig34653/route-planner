//! What has to be known before the start. Everything else is a setting inside the app.

use crate::crypto::DataKey;
use crate::proxy::TrustedProxies;
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Clone)]
pub struct Config {
    pub database: String,
    pub listen: SocketAddr,
    pub public_url: String,
    pub key: DataKey,
    pub proxies: TrustedProxies,
    pub app_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub cache_mb: u64,
    /// Room for the routes of one account.
    pub account_mb: u32,
    pub countries: PathBuf,
    /// Without a key a stand-in answers the wishes.
    pub ai_key: Option<String>,
    pub ai_url: String,
    pub ai_model: String,
}

/// The value itself, or the content of the file named by `NAME_FILE` (container secrets).
fn value(name: &str) -> Result<Option<String>, String> {
    if let Some(v) = std::env::var(name).ok().filter(|v| !v.trim().is_empty()) {
        return Ok(Some(v.trim().to_owned()));
    }
    match std::env::var(format!("{name}_FILE"))
        .ok()
        .filter(|v| !v.is_empty())
    {
        Some(path) => std::fs::read_to_string(&path)
            .map(|v| Some(v.trim().to_owned()))
            .map_err(|e| format!("{name}_FILE: {path}: {e}")),
        None => Ok(None),
    }
}

fn required(name: &str) -> Result<String, String> {
    value(name)?.ok_or_else(|| format!("{name} is missing"))
}

/// `DATABASE_URL`, or its parts, so that only the password has to be a secret.
fn database() -> Result<String, String> {
    if let Some(url) = value("DATABASE_URL")? {
        return Ok(url);
    }
    let mut url = url::Url::parse("mysql://localhost").expect("constant");
    let host = required("DB_HOST")?;
    url.set_host(Some(&host))
        .map_err(|e| format!("DB_HOST: {e}"))?;
    let port = value("DB_PORT")?.unwrap_or_else(|| "3306".into());
    let port = port
        .parse()
        .map_err(|_| "DB_PORT: not a port".to_string())?;
    let wrong = |()| "DB_USER or DB_PASSWORD cannot be used".to_string();
    url.set_port(Some(port)).map_err(wrong)?;
    url.set_username(&required("DB_USER")?).map_err(wrong)?;
    url.set_password(Some(&required("DB_PASSWORD")?))
        .map_err(wrong)?;
    url.set_path(&required("DB_NAME")?);
    Ok(url.into())
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let path = |name: &str, default: &str| -> Result<PathBuf, String> {
            Ok(value(name)?.unwrap_or_else(|| default.into()).into())
        };
        Ok(Self {
            database: database()?,
            listen: value("ROUTE_PLANNER_LISTEN")?
                .unwrap_or_else(|| "127.0.0.1:8080".into())
                .parse()
                .map_err(|e| format!("ROUTE_PLANNER_LISTEN: {e}"))?,
            public_url: crate::sites::parse_origin(&required("ROUTE_PLANNER_PUBLIC_URL")?)
                .ok_or("ROUTE_PLANNER_PUBLIC_URL must look like https://routes.example.org")?,
            key: DataKey::parse(&required("ROUTE_PLANNER_DATA_KEY")?)?,
            proxies: TrustedProxies::parse(
                &value("ROUTE_PLANNER_TRUSTED_PROXIES")?.unwrap_or_default(),
            )?,
            app_dir: path("ROUTE_PLANNER_APP_DIR", "/usr/share/route-planner/app")?,
            data_dir: path("ROUTE_PLANNER_DATA_DIR", "/data")?,
            cache_dir: path("ROUTE_PLANNER_CACHE_DIR", "/cache")?,
            cache_mb: value("ROUTE_PLANNER_CACHE_MB")?
                .unwrap_or_else(|| "2048".into())
                .parse()
                .map_err(|_| "ROUTE_PLANNER_CACHE_MB: not a number")?,
            account_mb: value("ROUTE_PLANNER_ACCOUNT_MB")?
                .unwrap_or_else(|| "1024".into())
                .parse()
                .map_err(|_| "ROUTE_PLANNER_ACCOUNT_MB: not a number")?,
            countries: path(
                "ROUTE_PLANNER_COUNTRIES",
                "/usr/share/route-planner/countries.mmdb",
            )?,
            ai_key: value("ROUTE_PLANNER_AI_KEY")?,
            ai_url: value("ROUTE_PLANNER_AI_URL")?
                .unwrap_or_else(|| "https://api.anthropic.com".into()),
            ai_model: value("ROUTE_PLANNER_AI_MODEL")?.unwrap_or_else(|| "claude-opus-5-6".into()),
        })
    }
}
