//! Links for bike computers: the only thing somebody without an account can put on the server. The address is a
//! long random one, the file is gone after 30 days, and only routes are accepted.

use crate::brake;
use crate::crypto::{digest, secret};
use crate::error::{Error, Result, invalid};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use sqlx::MySqlPool;

pub const MAX_SIZE: usize = 5 * 1024 * 1024;
/// All links together; more would be abuse.
const MAX_STORED: i64 = 4 * 1024 * 1024 * 1024;
/// Of that for people without an account. They can fill it, but take nothing from those who have one.
const MAX_FROM_STRANGERS: i64 = MAX_STORED / 2;
const MAX_PER_SENDER: i64 = 100 * 1024 * 1024;
const PER_SENDER_AND_HOUR: i64 = 30;

/// Whether this is a route: well-formed, a `gpx` root, no document type, two or more points on this planet.
pub fn check_gpx(gpx: &[u8]) -> Result<()> {
    const NOT_GPX: &str = "Das ist keine GPX-Datei mit einer Strecke.";
    let text = std::str::from_utf8(gpx).map_err(|_| Error::Invalid(NOT_GPX.into()))?;
    let mut reader = Reader::from_str(text);
    let (mut depth, mut roots, mut points) = (0usize, 0, 0);
    let mut open = |e: &BytesStart, depth: usize| -> Option<()> {
        if depth == 0 {
            roots += 1;
            return (roots == 1 && e.local_name().as_ref() == "gpx").then_some(());
        }
        if matches!(e.local_name().as_ref(), "trkpt" | "rtept") {
            let number = |name: &str, limit: f64| {
                let value = e.try_get_attribute(name).ok()??;
                let value: f64 = value.value.trim().parse().ok()?;
                (value.abs() <= limit).then_some(())
            };
            number("lat", 90.0)?;
            number("lon", 180.0)?;
            points += 1;
        }
        Some(())
    };
    let fine = loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if depth > 50 || open(&e, depth).is_none() {
                    break false;
                }
                depth += 1;
            }
            Ok(Event::Empty(e)) => {
                if open(&e, depth).is_none() {
                    break false;
                }
            }
            Ok(Event::End(_)) => depth = depth.saturating_sub(1),
            Ok(Event::DocType(_)) | Err(_) => break false,
            Ok(Event::Eof) => break depth == 0,
            Ok(_) => {}
        }
    };
    if fine && points >= 2 {
        Ok(())
    } else {
        invalid(NOT_GPX)
    }
}

#[derive(Clone, Copy)]
pub enum Sender<'a> {
    Account(u64),
    Network(&'a str),
}

pub struct Shared {
    pub token: String,
    pub expires_at: String,
}

pub async fn create(db: &MySqlPool, sender: Sender<'_>, gpx: &[u8]) -> Result<Shared> {
    check_gpx(gpx)?;
    let is_from_account = matches!(sender, Sender::Account(_));
    let sender = match sender {
        Sender::Account(id) => format!("link account {id}"),
        Sender::Network(network) => format!("link {network}"),
    };
    brake::count(db, &sender, PER_SENDER_AND_HOUR, 60).await?;
    let sender = brake::digest(&sender);
    sqlx::query("DELETE FROM shared_links WHERE expires_at < UTC_TIMESTAMP()")
        .execute(db)
        .await?;
    let (stored, from_strangers, own): (i64, i64, i64) = sqlx::query_as(
        "SELECT CAST(COALESCE(SUM(size), 0) AS SIGNED), \
         CAST(COALESCE(SUM(IF(is_from_account, 0, size)), 0) AS SIGNED), \
         CAST(COALESCE(SUM(IF(sender_hash = ?, size, 0)), 0) AS SIGNED) FROM shared_links",
    )
    .bind(&sender)
    .fetch_one(db)
    .await?;
    if own >= MAX_PER_SENDER {
        return invalid(
            "Von dir liegen schon sehr viele Links hier. Sie verschwinden nach 30 Tagen. Lade die Route als Datei herunter.",
        );
    }
    if stored >= MAX_STORED || (!is_from_account && from_strangers >= MAX_FROM_STRANGERS) {
        return Err(Error::Unavailable(
            "Gerade sind keine neuen Links möglich. Lade die Route als Datei herunter.".into(),
        ));
    }
    let token = secret();
    let id = sqlx::query(
        "INSERT INTO shared_links (token_hash, gpx, size, sender_hash, is_from_account, created_at, expires_at) \
         VALUES (?, ?, ?, ?, ?, UTC_TIMESTAMP(), UTC_TIMESTAMP() + INTERVAL 30 DAY)",
    )
    .bind(digest(&token))
    .bind(gpx)
    .bind(gpx.len() as u32)
    .bind(sender)
    .bind(is_from_account)
    .execute(db)
    .await?
    .last_insert_id();
    let expires_at = sqlx::query_scalar(
        "SELECT DATE_FORMAT(expires_at, '%Y-%m-%dT%TZ') FROM shared_links WHERE id = ?",
    )
    .bind(id)
    .fetch_one(db)
    .await?;
    Ok(Shared { token, expires_at })
}

pub async fn read(db: &MySqlPool, token: &str) -> Result<Vec<u8>> {
    sqlx::query_scalar(
        "SELECT gpx FROM shared_links WHERE token_hash = ? AND expires_at > UTC_TIMESTAMP()",
    )
    .bind(digest(token))
    .fetch_optional(db)
    .await?
    .ok_or(Error::NotFound)
}
