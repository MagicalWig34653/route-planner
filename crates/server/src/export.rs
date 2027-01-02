//! Everything of an account to take along: each route as a GPX file in its folder, the training, and what is known about the person.

use crate::error::{Error, Result};
use crate::groups;
use crate::routes;
use crate::sessions::SignedIn;
use crate::training;
use crate::web::App;
use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use bytes::Bytes;
use futures::channel::mpsc;
use futures::{SinkExt, StreamExt};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::sync::{Arc, Mutex};
use zip::write::SimpleFileOptions;
use zip::{DateTime, ZipWriter};

pub fn routes() -> Router<App> {
    Router::new().route("/account/export", get(export))
}

/// Takes what the archive writes until it goes out.
#[derive(Clone, Default)]
struct Outbox(Arc<Mutex<Vec<u8>>>);

impl Outbox {
    fn take(&self) -> Bytes {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner())).into()
    }
}

impl Write for Outbox {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .write(bytes)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A name every computer accepts.
fn file_name(text: &str) -> String {
    let plain: String = text
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let name = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name.trim_matches(['.', ' ']);
    if name.is_empty() {
        "Route".into()
    } else {
        name.into()
    }
}

fn modified(at: &str) -> DateTime {
    let part = |range: std::ops::Range<usize>| {
        at.get(range)
            .and_then(|t| t.parse::<u16>().ok())
            .unwrap_or(0)
    };
    let small = |range| part(range) as u8;
    DateTime::from_date_and_time(
        part(0..4),
        small(5..7),
        small(8..10),
        small(11..13),
        small(14..16),
        small(17..19),
    )
    .unwrap_or_default()
}

fn failed(e: impl std::fmt::Display) -> Error {
    Error::Internal(format!("export: {e}"))
}

async fn write(
    app: App,
    me: SignedIn,
    out: &mut mpsc::Sender<std::io::Result<Bytes>>,
) -> Result<()> {
    let user = me.user;
    let (mut all, folders) = (
        routes::list(&app.db, user.id).await?,
        routes::folders(&app.db, user.id).await?,
    );
    // What one only plans along with belongs to somebody else.
    all.retain(|r| r.shared_by.is_none());
    let since: String =
        sqlx::query_scalar("SELECT DATE_FORMAT(created_at, '%d.%m.%Y') FROM users WHERE id = ?")
            .bind(user.id)
            .fetch_one(&app.db)
            .await?;
    let groups = groups::names_of(&app.db, user.id).await?;
    let wishes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ai_wishes WHERE user_id = ?")
        .bind(user.id)
        .fetch_one(&app.db)
        .await?;
    let outbox = Outbox::default();
    let mut zip = ZipWriter::new_stream(outbox.clone());
    let options = SimpleFileOptions::default();
    zip.start_file("Konto.txt", options).map_err(failed)?;
    write!(
        zip,
        "Dein Konto beim Routenplaner\r\n\r\nName: {}\r\nE-Mail: {}\r\nKonto seit: {since}\r\nRouten: {}\r\nOrdner: {}\r\nGruppen: {}\r\nKI-Wünsche in den letzten 13 Monaten: {wishes}\r\n",
        user.name,
        user.email,
        all.len(),
        folders.len(),
        if groups.is_empty() {
            "keine".into()
        } else {
            groups.join(", ")
        }
    )
    .map_err(failed)?;
    if let Some(text) = training::as_text(&app.db, user.id).await? {
        zip.start_file("Training.txt", options).map_err(failed)?;
        zip.write_all(text.as_bytes()).map_err(failed)?;
    }
    let folders: HashMap<u64, String> = folders
        .into_iter()
        .map(|f| (f.id, file_name(&f.name)))
        .collect();
    let mut used = HashSet::new();
    for route in all {
        let (summary, drawing) = match routes::read(&app.db, user.id, route.id).await {
            // Deleted a moment ago.
            Err(Error::NotFound) => continue,
            found => found?,
        };
        let folder = summary.folder_id.and_then(|f| folders.get(&f));
        let base = folder.map_or(String::new(), |f| format!("{f}/")) + &file_name(&summary.name);
        let name = std::iter::once(format!("{base}.gpx"))
            .chain((2..).map(|n| format!("{base} ({n}).gpx")))
            .find(|n| used.insert(n.to_lowercase()))
            .unwrap_or_default();
        zip.start_file(
            name,
            options.last_modified_time(modified(&summary.updated_at)),
        )
        .map_err(failed)?;
        zip.write_all(&drawing.gpx()?).map_err(failed)?;
        if out.send(Ok(outbox.take())).await.is_err() {
            return Ok(()); // nobody is listening any more
        }
    }
    zip.finish().map_err(failed)?;
    let _ = out.send(Ok(outbox.take())).await;
    Ok(())
}

async fn export(State(app): State<App>, me: SignedIn) -> Response {
    let (mut sender, receiver) = mpsc::channel(1);
    tokio::spawn(async move {
        if let Err(e) = write(app, me, &mut sender).await {
            tracing::error!("{e}");
            // A broken download is better than one that only looks complete.
            let _ = sender
                .send(Err(std::io::Error::other("export failed")))
                .await;
        }
    });
    let headers = [
        (header::CONTENT_TYPE, "application/zip"),
        (
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"routenplaner.zip\"",
        ),
    ];
    (headers, Body::from_stream(receiver.map(|b| b))).into_response()
}
