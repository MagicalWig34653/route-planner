//! What admins do with the storage: enter the S3 connection, bring map files there, move pictures.

use crate::error::{Error, Result, invalid};
use crate::mapfiles::{Folder, PREFIX, s3_meta, valid_name};
use crate::sessions::Confirmed;
use crate::storage::{self, Connection, Storage, explain};
use crate::web::{App, Input};
use crate::{pictures, settings};
use axum::extract::State;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use object_store::aws::AmazonS3;
use object_store::{ObjectStoreExt, WriteMultipart, path::Path};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{Connection as _, MySqlConnection, MySqlPool};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/storage", get(show))
        .route("/storage/s3", put(connect).delete(disconnect))
        .route("/storage/map", post(choose_map_source))
        .route("/storage/map/copy", post(copy_map))
        .route("/storage/pictures", post(choose_picture_store))
        .route("/storage/pictures/pause", post(pause_pictures))
}

fn done() -> Json<Value> {
    Json(json!({"done": true}))
}

/// Which edition of the map there is, as its list of files says.
async fn map_version(app: &App) -> Option<String> {
    let found = app.files.find("manifest.json").await.ok()?;
    let size = found.meta.size.min(16 * 1024 * 1024);
    let parts = app.files.stream("manifest.json".into(), found, 0, size);
    let text: Vec<bytes::Bytes> = futures::TryStreamExt::try_collect(parts).await.ok()?;
    let manifest: Value = serde_json::from_slice(&text.concat()).ok()?;
    manifest["version"].as_str().map(str::to_owned)
}

async fn show(State(app): State<App>) -> Result<Json<Value>> {
    Ok(Json(json!({
        "s3": storage::connection(&app.db).await?,
        "map": {
            "source": if app.storage.state().await?.map_in_s3 { "s3" } else { "folder" },
            "version": map_version(&app).await,
            "copy": copy_status(&app.db).await?,
        },
        "pictures": pictures::status(&app.db).await?,
    })))
}

/// How many pictures only S3 has.
async fn pictures_in_s3(db: &MySqlPool) -> Result<i64> {
    Ok(
        sqlx::query_scalar("SELECT COUNT(*) FROM pictures WHERE store = 's3'")
            .fetch_one(db)
            .await?,
    )
}

async fn is_in_use(app: &App) -> Result<bool> {
    Ok(app.storage.state().await?.map_in_s3
        || pictures::target(&app.db).await? == "s3"
        || pictures_in_s3(&app.db).await? > 0)
}

#[derive(Deserialize)]
struct NewConnection {
    #[serde(flatten)]
    connection: Connection,
    #[serde(default)]
    secret_key: Option<String>,
}

async fn connect(
    State(app): State<App>,
    Confirmed(_): Confirmed,
    Input(new): Input<NewConnection>,
) -> Result<Json<Value>> {
    let connection = new.connection.checked()?;
    let old = storage::connection(&app.db).await?;
    let same_place = old.as_ref().is_some_and(|o| o.same_place(&connection));
    if old.is_some() && !same_place && is_in_use(&app).await? {
        return invalid(
            "Karten oder Bilder liegen noch in diesem Speicher. Hole sie zuerst zurück, dann kannst du ihn wechseln.",
        );
    }
    let secret = match new.secret_key.filter(|s| !s.trim().is_empty()) {
        Some(secret) => secret.trim().to_owned(),
        // The stored key only ever goes to the place it was entered for.
        None if same_place => app.storage.secret().await?.unwrap_or_default(),
        None => {
            return Err(Error::Field(
                "secret_key",
                "Trage den geheimen Schlüssel ein.".into(),
            ));
        }
    };
    connection.try_out(&secret).await?;
    let mut tx = app.db.begin().await?;
    settings::set(&mut *tx, "s3", &serde_json::to_string(&connection)?).await?;
    settings::set_secret(&mut *tx, &app.config.key, "s3_secret_key", &secret).await?;
    tx.commit().await?;
    app.storage.changed().await;
    Ok(done())
}

async fn disconnect(State(app): State<App>, Confirmed(_): Confirmed) -> Result<Json<Value>> {
    app.storage.changed().await;
    if is_in_use(&app).await? {
        return invalid(
            "Karten oder Bilder liegen noch in diesem Speicher. Hole sie zuerst zurück.",
        );
    }
    settings::remove(&app.db, "s3").await?;
    settings::remove(&app.db, "s3_secret_key").await?;
    app.storage.changed().await;
    Ok(done())
}

// Map files.

#[derive(Deserialize)]
struct MapSource {
    source: String,
}

async fn choose_map_source(
    State(app): State<App>,
    Confirmed(_): Confirmed,
    Input(new): Input<MapSource>,
) -> Result<Json<Value>> {
    let there = match new.source.as_str() {
        "s3" => s3_meta(&*app.storage.s3().await?, "manifest.json")
            .await?
            .is_some(),
        "folder" => Folder(app.config.data_dir.clone())
            .meta("manifest.json")
            .await?
            .is_some(),
        _ => return invalid("Wähle, woher die Karten kommen sollen."),
    };
    if !there {
        return invalid("Dort liegen noch keine Kartendaten. Kopiere sie zuerst dorthin.");
    }
    settings::set(&app.db, "map_source", &new.source).await?;
    app.storage.changed().await;
    Ok(done())
}

/// How far the copy is. Kept in the database, so every replica can show it.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Copy {
    /// "running", "done", "failed"
    pub state: String,
    pub files: usize,
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub error: Option<String>,
}

const COPY_LOCK: &str = "CONCAT('route-planner map copy ', DATABASE())";

async fn copy_status(db: &MySqlPool) -> Result<Option<Copy>> {
    let Some(text) = settings::get(db, "map_copy").await? else {
        return Ok(None);
    };
    let mut copy: Copy = serde_json::from_str(&text)?;
    if copy.state == "running" {
        let free: Option<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT IS_FREE_LOCK({COPY_LOCK})"
        )))
        .fetch_one(db)
        .await?;
        if free == Some(1) {
            copy.state = "failed".into();
            copy.error = Some(
                "Das Kopieren wurde unterbrochen. Starte es noch einmal, Fertiges bleibt.".into(),
            );
        }
    }
    Ok(Some(copy))
}

async fn save(db: &MySqlPool, copy: &Copy) -> Result<()> {
    settings::set(db, "map_copy", &serde_json::to_string(copy)?).await
}

/// Every file with its size, the list of them last: whoever finds it finds everything else.
pub fn files_of(folder: &std::path::Path) -> std::io::Result<Vec<(String, u64)>> {
    fn walk(folder: PathBuf, prefix: String, all: &mut Vec<(String, u64)>) -> std::io::Result<()> {
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            let kind = entry.file_type()?;
            if !valid_name(&name) {
                continue;
            }
            if kind.is_dir() {
                walk(entry.path(), format!("{name}/"), all)?;
            } else if kind.is_file() {
                all.push((name, entry.metadata()?.len()));
            }
        }
        Ok(())
    }
    let mut all = Vec::new();
    walk(folder.into(), String::new(), &mut all)?;
    all.sort_by_key(|(name, _)| (name == "manifest.json", name.clone()));
    Ok(all)
}

const PART: usize = 8 * 1024 * 1024;

/// Counts what was sent and writes it down now and then.
struct Progress<'a> {
    db: &'a MySqlPool,
    /// Holds the lock of this copy; asking it something keeps it open.
    lock: MySqlConnection,
    status: Copy,
    saved: Instant,
}

impl Progress<'_> {
    async fn sent(&mut self, bytes: u64) {
        self.status.done_bytes += bytes;
        if self.saved.elapsed() > Duration::from_secs(2) {
            self.saved = Instant::now();
            if save(self.db, &self.status).await.is_err() || self.lock.ping().await.is_err() {
                tracing::warn!("progress of the copy not saved");
            }
        }
    }
}

type Failure = Box<dyn std::error::Error + Send + Sync>;

async fn next_part(file: &mut tokio::fs::File) -> std::io::Result<bytes::Bytes> {
    let mut part = Vec::with_capacity(PART);
    file.take(PART as u64).read_to_end(&mut part).await?;
    Ok(part.into())
}

async fn send_parts(
    writer: &mut WriteMultipart,
    file: &mut tokio::fs::File,
    mut part: bytes::Bytes,
    progress: &mut Progress<'_>,
) -> std::result::Result<(), Failure> {
    while !part.is_empty() {
        writer.wait_for_capacity(3).await?;
        let length = part.len() as u64;
        writer.put(part);
        progress.sent(length).await;
        part = next_part(file).await?;
    }
    Ok(())
}

async fn upload(
    s3: &AmazonS3,
    from: &std::path::Path,
    to: &Path,
    progress: &mut Progress<'_>,
) -> std::result::Result<(), Failure> {
    let mut file = tokio::fs::File::open(from).await?;
    let first = next_part(&mut file).await?;
    if first.len() < PART {
        let length = first.len() as u64;
        s3.put(to, first.into()).await?;
        progress.sent(length).await;
        return Ok(());
    }
    let mut writer = WriteMultipart::new_with_chunk_size(s3.put_multipart(to).await?, PART);
    if let Err(e) = send_parts(&mut writer, &mut file, first, progress).await {
        let _ = writer.abort().await;
        return Err(e);
    }
    writer.finish().await?;
    Ok(())
}

/// Copies what is not there yet or has changed since.
async fn copy(db: &MySqlPool, folder: PathBuf, s3: &AmazonS3) -> Result<Copy> {
    let mut lock = db.acquire().await?.detach();
    let mine: Option<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT GET_LOCK({COPY_LOCK}, 0)"
    )))
    .fetch_one(&mut lock)
    .await?;
    if mine != Some(1) {
        return invalid("Die Karten werden gerade schon kopiert.");
    }
    let files = files_of(&folder).map_err(|e| Error::Internal(format!("map files: {e}")))?;
    let mut progress = Progress {
        db,
        lock,
        status: Copy {
            state: "running".into(),
            files: files.len(),
            total_bytes: files.iter().map(|(_, size)| size).sum(),
            ..Default::default()
        },
        saved: Instant::now(),
    };
    save(db, &progress.status).await?;
    match copy_files(&folder, files, s3, &mut progress).await {
        Ok(()) => progress.status.state = "done".into(),
        Err(e) => {
            tracing::error!("copy of the map files: {e}");
            progress.status.state = "failed".into();
            progress.status.error = Some(
                e.downcast_ref::<object_store::Error>()
                    .map_or("Eine Datei ließ sich nicht lesen.", explain)
                    .into(),
            );
        }
    }
    save(db, &progress.status).await?;
    progress.lock.close().await?;
    Ok(progress.status)
}

async fn copy_files(
    folder: &std::path::Path,
    files: Vec<(String, u64)>,
    s3: &AmazonS3,
    progress: &mut Progress<'_>,
) -> std::result::Result<(), Failure> {
    for (name, size) in files {
        let from = folder.join(&name);
        let to = Path::from(format!("{PREFIX}/{name}"));
        if name != "manifest.json" && is_current(s3, &from, &to, size).await {
            progress.sent(size).await;
        } else {
            upload(s3, &from, &to, progress).await?;
        }
    }
    Ok(())
}

async fn is_current(s3: &AmazonS3, from: &std::path::Path, to: &Path, size: u64) -> bool {
    let changed = std::fs::metadata(from)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    match (s3.head(to).await, changed) {
        (Ok(there), Some(changed)) => {
            there.size == size && there.last_modified.timestamp() > changed.as_secs() as i64
        }
        _ => false,
    }
}

async fn copy_map(State(app): State<App>, Confirmed(_): Confirmed) -> Result<Json<Value>> {
    let s3 = app.storage.s3().await?;
    let folder = app.config.data_dir.clone();
    if Folder(folder.clone())
        .meta("manifest.json")
        .await?
        .is_none()
    {
        return invalid("Auf dem Server liegen keine Kartendaten, die kopiert werden könnten.");
    }
    if copy_status(&app.db)
        .await?
        .is_some_and(|c| c.state == "running")
    {
        return invalid("Die Karten werden gerade schon kopiert.");
    }
    let db = app.db.clone();
    tokio::spawn(async move {
        if let Err(e) = copy(&db, folder, &s3).await {
            tracing::error!("copy of the map files: {e}");
        }
    });
    Ok(done())
}

/// `route-planner data push`
pub async fn push(
    db: &MySqlPool,
    storage: &Storage,
    folder: PathBuf,
) -> std::result::Result<Copy, String> {
    let s3 = storage
        .s3()
        .await
        .map_err(|_| "no S3 connection is set up in the app yet")?;
    match copy(db, folder, &s3).await {
        Ok(c) if c.state == "done" => Ok(c),
        Ok(c) => Err(c.error.unwrap_or_default()),
        Err(e) => Err(e.to_string()),
    }
}

// Pictures.

#[derive(Deserialize)]
struct PictureStore {
    store: String,
}

async fn choose_picture_store(
    State(app): State<App>,
    Confirmed(_): Confirmed,
    Input(new): Input<PictureStore>,
) -> Result<Json<Value>> {
    match new.store.as_str() {
        "database" => {}
        "s3" => {
            app.storage.s3().await?;
        }
        _ => return invalid("Wähle, wo die Bilder liegen sollen."),
    }
    settings::set(&app.db, "picture_store", &new.store).await?;
    // A new start is also a new try for those that did not work.
    sqlx::query("UPDATE pictures SET has_problem = FALSE WHERE has_problem")
        .execute(&app.db)
        .await?;
    app.pictures_changed.notify_one();
    Ok(done())
}

#[derive(Deserialize)]
struct Pause {
    paused: bool,
}

async fn pause_pictures(
    State(app): State<App>,
    Confirmed(_): Confirmed,
    Input(p): Input<Pause>,
) -> Result<Json<Value>> {
    if p.paused {
        settings::set(&app.db, "pictures_paused", "yes").await?;
    } else {
        settings::remove(&app.db, "pictures_paused").await?;
        app.pictures_changed.notify_one();
    }
    Ok(done())
}
