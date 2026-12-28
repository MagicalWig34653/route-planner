//! Mails through the server the operator entered. Without one, everything that needs a mail is switched off.

use crate::error::{Error, Result, invalid};
use crate::settings;
use crate::sites;
<<<<<<< HEAD
use crate::storage::is_near;
=======
>>>>>>> origin/main
use crate::web::App;
use lettre::message::{Mailbox, header::ContentType};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{Address, AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use serde::{Deserialize, Serialize};
<<<<<<< HEAD
=======
use std::net::IpAddr;
>>>>>>> origin/main
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Security {
    /// Encrypted from the first byte (usually port 465).
    Tls,
    /// Encrypted after a greeting (usually port 587).
    Starttls,
    None,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Settings {
    pub host: String,
    pub port: u16,
    pub security: Security,
    pub from: String,
    #[serde(default)]
    pub user: String,
}

/// Lower case, one `@`, a host that can get mail. `None`: not an address.
pub fn address(text: &str) -> Option<String> {
    let text = text.trim().to_lowercase();
    let domain = text.rsplit_once('@')?.1;
    let plausible = text.len() <= 254 && domain.contains('.') && !domain.starts_with('[');
    (plausible && text.parse::<Address>().is_ok()).then_some(text)
}

pub fn valid_address(text: &str) -> Result<String> {
    address(text).ok_or(Error::Field(
        "email",
        "Das ist keine vollständige E-Mail-Adresse.".into(),
    ))
}

/// "t…@example.org"
pub fn masked(address: &str) -> String {
    let (name, domain) = address.split_once('@').unwrap_or((address, ""));
    let first = name.chars().next().unwrap_or('…');
    format!("{first}…@{domain}")
}

<<<<<<< HEAD
=======
/// Hosts in the same machine or network, where a missing encryption is nobody else's business.
fn is_near(host: &str) -> bool {
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local(),
        Err(_) => !host.contains('.') || sites::is_local(host),
    }
}

>>>>>>> origin/main
pub async fn settings(app: &App) -> Result<Option<Settings>> {
    settings::get(&app.db, "mail")
        .await?
        .map(|s| Ok(serde_json::from_str(&s)?))
        .transpose()
}

pub async fn is_set_up(app: &App) -> Result<bool> {
    Ok(settings::get(&app.db, "mail").await?.is_some())
}

pub async fn has_password(app: &App) -> Result<bool> {
    let password = settings::secret(&app.db, &app.config.key, "mail_password").await?;
    Ok(password.is_some())
}

/// `password`: `None` keeps the stored one, as long as it would go to the same server and user.
pub async fn save(app: &App, mut new: Settings, password: Option<String>) -> Result<()> {
    new.host = new.host.trim().to_lowercase();
    new.user = new.user.trim().into();
    if new.host.is_empty() || new.host.contains(['/', ' ', '@']) || new.port == 0 {
        return Err(Error::Field(
            "host",
            "Trage den Namen des Mailservers ein, zum Beispiel smtp.example.org.".into(),
        ));
    }
    if address(&new.from).is_none() {
        return Err(Error::Field(
            "from",
            "Trage die Adresse ein, von der die Mails kommen sollen.".into(),
        ));
    }
    if new.security == Security::None && !new.user.is_empty() && !is_near(&new.host) {
        return Err(Error::Field(
            "security",
            "Ohne Verschlüsselung ginge das Passwort offen durchs Internet. Wähle STARTTLS oder TLS."
                .into(),
        ));
    }
    let old = settings(app).await?;
    let same = old.is_some_and(|o| o.host == new.host && o.user == new.user);
    let mut tx = app.db.begin().await?;
    settings::set(&mut *tx, "mail", &serde_json::to_string(&new)?).await?;
    match password.filter(|p| !p.is_empty()) {
        Some(p) => settings::set_secret(&mut *tx, &app.config.key, "mail_password", &p).await?,
        None if !same => settings::remove(&mut *tx, "mail_password").await?,
        None => {}
    }
    tx.commit().await?;
    Ok(())
}

pub async fn remove(app: &App) -> Result<()> {
    settings::remove(&app.db, "mail").await?;
    settings::remove(&app.db, "mail_password").await
}

fn wrong(e: impl std::fmt::Display) -> Error {
    tracing::warn!("mail: {e}");
    Error::Unavailable(
        "Die Mail konnte nicht verschickt werden. Der Mailserver nimmt sie nicht an.".into(),
    )
}

pub async fn send(app: &App, to: &str, subject: &str, text: &str) -> Result<()> {
    let Some(s) = settings(app).await? else {
        return invalid("Dafür muss zuerst ein Mailserver eingetragen sein.");
    };
    let origin = sites::current(&app.db).await?.origin;
    let message = Message::builder()
        .from(Mailbox::new(
            Some("Routenplaner".into()),
            s.from.trim().parse().map_err(wrong)?,
        ))
        .to(Mailbox::new(None, to.parse().map_err(wrong)?))
        .subject(subject)
        .header(ContentType::TEXT_PLAIN)
        .body(format!("{text}\n\nDein Routenplaner\n{origin}\n"))
        .map_err(wrong)?;
    let tls = || TlsParameters::new(s.host.clone()).map_err(wrong);
    let mut transport = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&s.host)
        .port(s.port)
        .timeout(Some(Duration::from_secs(10)))
        .tls(match s.security {
            Security::Tls => Tls::Wrapper(tls()?),
            Security::Starttls => Tls::Required(tls()?),
            Security::None => Tls::None,
        });
    if !s.user.is_empty() {
        let password = settings::secret(&app.db, &app.config.key, "mail_password").await?;
        transport = transport.credentials(Credentials::new(
            s.user.clone(),
            password.unwrap_or_default(),
        ));
    }
    transport.build().send(message).await.map_err(wrong)?;
    Ok(())
}

/// Sends in the background: the answer neither waits for it nor tells whether there was a mail at all.
pub fn notify(app: &App, to: String, subject: &'static str, text: String) {
    let app = app.clone();
    tokio::spawn(async move {
        match is_set_up(&app).await {
            Ok(true) => {
                if let Err(e) = send(&app, &to, subject, &text).await {
                    tracing::warn!("notice not sent: {e}");
                }
            }
            Ok(false) => {}
            Err(e) => tracing::warn!("notice not sent: {e}"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(
            address(" Tom@Example.ORG ").as_deref(),
            Some("tom@example.org")
        );
        for bad in [
            "",
            "tom",
            "tom@",
            "@example.org",
            "a b@example.org",
            "tom@intranet",
            "tom@example.org\r\nBcc: x@example.org",
        ] {
            assert_eq!(address(bad), None, "{bad:?}");
        }
        assert_eq!(masked("tom@example.org"), "t…@example.org");
    }
<<<<<<< HEAD
=======

    #[test]
    fn near_hosts() {
        for near in ["localhost", "127.0.0.1", "10.0.0.5", "mailserver"] {
            assert!(is_near(near), "{near}");
        }
        for far in ["smtp.example.org", "203.0.113.4"] {
            assert!(!is_near(far), "{far}");
        }
    }
>>>>>>> origin/main
}
