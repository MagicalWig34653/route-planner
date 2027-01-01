//! Routes and folders of a person. Every function takes the person and touches nothing of anybody else; the app and
//! assistants use the same ones. Somebody planning along (see together.rs) may read and change one route, no more.

use crate::drawing::{self, Bike, Drawing, Line, Plan};
use crate::error::{Error, Result, invalid};
use crate::pictures;
use crate::sessions::SignedIn;
use crate::web::{App, Input};
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, put};
use axum::{Json, Router};
use bytes::Bytes;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use sqlx::mysql::MySqlRow;
use sqlx::{MySqlConnection, MySqlPool, QueryBuilder, Row};
use std::collections::HashSet;

/// An opened file of 5 MB, once as a file and once as points.
const MAX_BODY: usize = 24 * 1024 * 1024;
const MAX_PICTURE: usize = 300 * 1024;
const MAX_ROUTES: i64 = 5_000;
const MAX_FOLDERS: i64 = 500;
const MAX_PLACES: usize = 30;

pub fn routes() -> Router<App> {
    Router::new()
        .route(
            "/routes",
            get(show_all).post(add).patch(file).delete(remove),
        )
        .route("/routes/{id}", get(show).put(replace).patch(rename))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .route(
            "/routes/{id}/picture",
            put(set_picture)
                .get(show_picture)
                .layer(DefaultBodyLimit::max(MAX_PICTURE)),
        )
        .route("/folders", axum::routing::post(add_folder))
        .route("/folders/{id}", patch(rename_folder).delete(remove_folder))
}

fn done() -> Json<Value> {
    Json(json!({"done": true}))
}

/// Tells "leave the folder as it is" (missing) from "no folder" (null).
pub fn given<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Option<u64>>, D::Error> {
    Option::deserialize(d).map(Some)
}

/// A route as the app sends it. Figures that need the terrain come along, the others are counted here.
#[derive(Deserialize)]
pub struct Save {
    pub plan: Plan,
    pub lines: Vec<(String, Line)>,
    #[serde(default)]
    pub climb_m: Option<u32>,
    #[serde(default)]
    pub places: Vec<String>,
    #[serde(default, deserialize_with = "given")]
    pub folder_id: Option<Option<u64>>,
    /// The state the change was made from; only for changes.
    #[serde(default)]
    pub version: Option<u32>,
}

struct Checked {
    drawing: Drawing,
    packed: Vec<u8>,
    figures: drawing::Figures,
    climb_m: Option<u32>,
    places: String,
    outline: String,
}

fn check(save: Save) -> Result<Checked> {
    let mut drawing = Drawing {
        plan: save.plan,
        lines: save.lines,
    };
    drawing.check()?;
    let places = save.places;
    if places.len() > MAX_PLACES
        || places
            .iter()
            .any(|p| p.chars().count() > 60 || p.chars().any(char::is_control))
    {
        return invalid("Diese Route nennt zu viele Orte.");
    }
    let figures = drawing.figures();
    Ok(Checked {
        packed: drawing.pack()?,
        climb_m: save.climb_m.filter(|c| *c < 200_000),
        places: serde_json::to_string(&places)?,
        outline: serde_json::to_string(&figures.outline)?,
        drawing,
        figures,
    })
}

/// Takes the number of the person who asks, twice.
const SUMMARY: &str = "id, IF(routes.user_id = ?, folder_id, NULL) AS folder_id, \
    IF(routes.user_id = ?, NULL, (SELECT u.name FROM users u WHERE u.id = routes.user_id)) AS shared_by, \
    name, bike, is_loop, length_m, climb_m, asphalt_m, rough_m, gravel_m, unknown_m, places, outline, version, picture_id, \
    DATE_FORMAT(created_at, '%Y-%m-%dT%TZ') AS created_at, DATE_FORMAT(updated_at, '%Y-%m-%dT%TZ') AS updated_at";

/// Routes this person owns or plans along with. Takes their number twice.
const MINE: &str = "(routes.user_id = ? OR EXISTS (SELECT 1 FROM route_editors e JOIN users o ON o.id = routes.user_id \
    AND NOT o.is_blocked WHERE e.route_id = routes.id AND e.user_id = ?))";

#[derive(Serialize, Clone)]
pub struct Surfaces {
    asphalt: u32,
    rough: u32,
    gravel: u32,
    unknown: u32,
}

/// What a list shows of a route.
#[derive(Serialize, Clone)]
pub struct Summary {
    pub id: u64,
    pub folder_id: Option<u64>,
    pub name: String,
    pub bike: Bike,
    pub is_loop: bool,
    pub length_m: u32,
    pub climb_m: Option<u32>,
    /// Riding time, unknown as long as the heights are.
    pub minutes: Option<u32>,
    pub surfaces: Surfaces,
    pub places: Vec<String>,
    pub outline: Value,
    pub version: u32,
    pub picture: Option<u64>,
    pub created_at: String,
    pub updated_at: String,
    /// The owner of a route somebody plans along with.
    pub shared_by: Option<String>,
    /// Who plans along; only the owner is told.
    pub shared_with: Vec<String>,
}

impl TryFrom<MySqlRow> for Summary {
    type Error = Error;

    fn try_from(r: MySqlRow) -> Result<Self> {
        let bike = match r.try_get::<String, _>("bike")?.as_str() {
            "gravel" => Bike::Gravel,
            _ => Bike::Road,
        };
        let surfaces = Surfaces {
            asphalt: r.try_get("asphalt_m")?,
            rough: r.try_get("rough_m")?,
            gravel: r.try_get("gravel_m")?,
            unknown: r.try_get("unknown_m")?,
        };
        let climb_m: Option<u32> = r.try_get("climb_m")?;
        let shares = drawing::Shares {
            asphalt: surfaces.asphalt.into(),
            rough: surfaces.rough.into(),
            gravel: surfaces.gravel.into(),
            unknown: surfaces.unknown.into(),
        };
        Ok(Self {
            id: r.try_get("id")?,
            folder_id: r.try_get("folder_id")?,
            name: r.try_get("name")?,
            bike,
            is_loop: r.try_get("is_loop")?,
            length_m: r.try_get("length_m")?,
            minutes: climb_m.map(|c| shares.minutes(c.into(), bike).round() as u32),
            climb_m,
            surfaces,
            places: serde_json::from_str(r.try_get("places")?)?,
            outline: serde_json::from_str(r.try_get("outline")?)?,
            version: r.try_get("version")?,
            picture: r.try_get("picture_id")?,
            created_at: r.try_get("created_at")?,
            updated_at: r.try_get("updated_at")?,
            shared_by: r.try_get("shared_by")?,
            shared_with: Vec::new(),
        })
    }
}

pub async fn list(db: &MySqlPool, user_id: u64) -> Result<Vec<Summary>> {
    let mut routes: Vec<Summary> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SUMMARY} FROM routes WHERE {MINE} ORDER BY updated_at DESC, id DESC"
    )))
    .bind(user_id)
    .bind(user_id)
    .bind(user_id)
    .bind(user_id)
    .fetch_all(db)
    .await?
    .into_iter()
    .map(Summary::try_from)
    .collect::<Result<_>>()?;
    let editors: Vec<(u64, String)> = sqlx::query_as(
        "SELECT e.route_id, u.name FROM route_editors e JOIN routes r ON r.id = e.route_id \
         JOIN users u ON u.id = e.user_id WHERE r.user_id = ? ORDER BY u.name",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    for (route, name) in editors {
        if let Some(summary) = routes.iter_mut().find(|r| r.id == route) {
            summary.shared_with.push(name);
        }
    }
    Ok(routes)
}

/// Those of these routes the person owns or plans along with.
pub async fn some(db: &MySqlPool, user_id: u64, ids: &HashSet<u64>) -> Result<Vec<Summary>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let marks = vec!["?"; ids.len()].join(", ");
    let mut q = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SUMMARY} FROM routes WHERE {MINE} AND id IN ({marks})"
    )));
    for _ in 0..4 {
        q = q.bind(user_id);
    }
    for id in ids {
        q = q.bind(*id);
    }
    q.fetch_all(db)
        .await?
        .into_iter()
        .map(Summary::try_from)
        .collect()
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Folder {
    pub id: u64,
    pub name: String,
}

pub async fn folders(db: &MySqlPool, user_id: u64) -> Result<Vec<Folder>> {
    Ok(
        sqlx::query_as("SELECT id, name FROM folders WHERE user_id = ? ORDER BY name")
            .bind(user_id)
            .fetch_all(db)
            .await?,
    )
}

/// A route that is this person's own: only its owner hands it to people outside.
pub async fn read_own(db: &MySqlPool, user_id: u64, id: u64) -> Result<(Summary, Drawing)> {
    let (summary, drawing) = read(db, user_id, id).await?;
    if summary.shared_by.is_some() {
        return Err(Error::Forbidden("Das geht nur, wenn die Route dir gehört."));
    }
    Ok((summary, drawing))
}

pub async fn read(db: &MySqlPool, user_id: u64, id: u64) -> Result<(Summary, Drawing)> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SUMMARY}, drawing FROM routes WHERE id = ? AND {MINE}"
    )))
    .bind(user_id)
    .bind(user_id)
    .bind(id)
    .bind(user_id)
    .bind(user_id)
    .fetch_optional(db)
    .await?
    .ok_or(Error::NotFound)?;
    let mut drawing = Drawing::unpack(row.try_get("drawing")?)?;
    let is_guest = row.try_get::<Option<String>, _>("shared_by")?.is_some();
    let summary = Summary::try_from(row)?;
    // The name is kept once, in its column.
    drawing.plan.name.clone_from(&summary.name);
    // The opened file holds more than the map shows; it stays with whoever brought it.
    if is_guest {
        drawing.plan.original = None;
    }
    Ok((summary, drawing))
}

async fn own_folder(db: &mut MySqlConnection, user_id: u64, folder: Option<u64>) -> Result<()> {
    let Some(id) = folder else { return Ok(()) };
    sqlx::query_scalar::<_, u64>("SELECT id FROM folders WHERE id = ? AND user_id = ? FOR UPDATE")
        .bind(id)
        .bind(user_id)
        .fetch_optional(db)
        .await?
        .map(|_| ())
        .ok_or(Error::NotFound)
}

/// One after the other, so that nobody gets past the limits.
pub async fn lock_account(db: &mut MySqlConnection, user_id: u64) -> Result<()> {
    sqlx::query("SELECT id FROM users WHERE id = ? FOR UPDATE")
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

/// Whether another `size` bytes fit in, for a new route or in place of `id`. A route may always get smaller.
async fn make_room(
    app: &App,
    db: &mut MySqlConnection,
    user_id: u64,
    id: Option<u64>,
    size: usize,
) -> Result<()> {
    let (count, others, before): (i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), CAST(COALESCE(SUM(IF(id <=> ?, 0, LENGTH(drawing))), 0) AS SIGNED), \
         CAST(COALESCE(SUM(IF(id <=> ?, LENGTH(drawing), 0)), 0) AS SIGNED) FROM routes WHERE user_id = ?",
    )
    .bind(id)
    .bind(id)
    .bind(user_id)
    .fetch_one(db)
    .await?;
    let (size, room) = (size as i64, i64::from(app.config.account_mb) * 1024 * 1024);
    if (id.is_none() && count >= MAX_ROUTES) || (size > before && others + size > room) {
        return invalid("Dein Konto ist voll. Lösche zuerst Routen, die du nicht mehr brauchst.");
    }
    Ok(())
}

/// Puts a route into the account; returns its number.
pub async fn create(app: &App, user_id: u64, save: Save) -> Result<u64> {
    let folder = save.folder_id.flatten();
    let c = check(save)?;
    let mut tx = app.db.begin().await?;
    lock_account(&mut tx, user_id).await?;
    make_room(app, &mut tx, user_id, None, c.packed.len()).await?;
    own_folder(&mut tx, user_id, folder).await?;
    let id = sqlx::query(
        "INSERT INTO routes (user_id, folder_id, name, bike, is_loop, length_m, climb_m, asphalt_m, rough_m, gravel_m, \
         unknown_m, places, outline, drawing, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, UTC_TIMESTAMP(), UTC_TIMESTAMP())",
    )
    .bind(user_id)
    .bind(folder)
    .bind(&c.drawing.plan.name)
    .bind(bike(c.drawing.plan.bike))
    .bind(c.figures.is_loop)
    .bind(c.figures.length.round() as u32)
    .bind(c.climb_m)
    .bind(c.figures.shares.asphalt.round() as u32)
    .bind(c.figures.shares.rough.round() as u32)
    .bind(c.figures.shares.gravel.round() as u32)
    .bind(c.figures.shares.unknown.round() as u32)
    .bind(c.places)
    .bind(c.outline)
    .bind(c.packed)
    .execute(&mut *tx)
    .await?
    .last_insert_id();
    tx.commit().await?;
    Ok(id)
}

fn bike(bike: Bike) -> &'static str {
    match bike {
        Bike::Road => "road",
        Bike::Gravel => "gravel",
    }
}

async fn version(db: &mut MySqlConnection, user_id: u64, id: u64) -> Result<u32> {
    sqlx::query_scalar("SELECT version FROM routes WHERE id = ? AND user_id = ? FOR UPDATE")
        .bind(id)
        .bind(user_id)
        .fetch_optional(db)
        .await?
        .ok_or(Error::NotFound)
}

/// Version and owner of a route this person owns or plans along with.
async fn reachable(db: &mut MySqlConnection, user_id: u64, id: u64) -> Result<(u32, u64)> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT version, user_id FROM routes WHERE id = ? AND {MINE} FOR UPDATE"
    )))
    .bind(id)
    .bind(user_id)
    .bind(user_id)
    .fetch_optional(db)
    .await?
    .ok_or(Error::NotFound)
}

pub async fn version_of(db: &MySqlPool, user_id: u64, id: u64) -> Result<u32> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT version FROM routes WHERE id = ? AND {MINE}"
    )))
    .bind(id)
    .bind(user_id)
    .bind(user_id)
    .fetch_optional(db)
    .await?
    .ok_or(Error::NotFound)
}

/// Replaces a route by a newer state; returns the new version.
pub async fn change(app: &App, user_id: u64, id: u64, mut save: Save) -> Result<u32> {
    let (folder, base) = (save.folder_id, save.version);
    let (summary, _) = read(&app.db, user_id, id).await?;
    if summary.shared_by.is_some() {
        // What was brought along stays as the owner has it. A change in between is caught by the version below.
        let stored: Vec<u8> = sqlx::query_scalar("SELECT drawing FROM routes WHERE id = ?")
            .bind(id)
            .fetch_one(&app.db)
            .await?;
        save.plan.original = Drawing::unpack(&stored)?.plan.original;
    }
    let c = check(save)?;
    let mut tx = app.db.begin().await?;
    // The room is the owner's, also when somebody else changes the route. Account before route, as everywhere.
    let owner: u64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT user_id FROM routes WHERE id = ? AND {MINE}"
    )))
    .bind(id)
    .bind(user_id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    lock_account(&mut tx, owner).await?;
    let (version, owner) = reachable(&mut tx, user_id, id).await?;
    // Folders are the owner's business.
    if owner != user_id && folder.is_some() {
        return Err(Error::NotFound);
    }
    if base != Some(version) {
        return Err(Error::ChangedElsewhere);
    }
    make_room(app, &mut tx, owner, Some(id), c.packed.len()).await?;
    if let Some(folder) = folder {
        own_folder(&mut tx, user_id, folder).await?;
        sqlx::query("UPDATE routes SET folder_id = ? WHERE id = ?")
            .bind(folder)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query(
        "UPDATE routes SET name = ?, bike = ?, is_loop = ?, length_m = ?, climb_m = ?, asphalt_m = ?, rough_m = ?, \
         gravel_m = ?, unknown_m = ?, places = ?, outline = ?, drawing = ?, version = version + 1, \
         updated_at = UTC_TIMESTAMP() WHERE id = ?",
    )
    .bind(&c.drawing.plan.name)
    .bind(bike(c.drawing.plan.bike))
    .bind(c.figures.is_loop)
    .bind(c.figures.length.round() as u32)
    .bind(c.climb_m)
    .bind(c.figures.shares.asphalt.round() as u32)
    .bind(c.figures.shares.rough.round() as u32)
    .bind(c.figures.shares.gravel.round() as u32)
    .bind(c.figures.shares.unknown.round() as u32)
    .bind(c.places)
    .bind(c.outline)
    .bind(c.packed)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(version + 1)
}

pub async fn set_name(db: &MySqlPool, user_id: u64, id: u64, name: &str) -> Result<u32> {
    let name = drawing::valid_name(name)?;
    let mut tx = db.begin().await?;
    let version = version(&mut tx, user_id, id).await?;
    sqlx::query("UPDATE routes SET name = ?, version = version + 1, updated_at = UTC_TIMESTAMP() WHERE id = ?")
        .bind(name)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(version + 1)
}

/// "id IN (1, 2, 3)" for routes that all belong to this person, or nothing happens at all.
async fn lock_own(db: &mut MySqlConnection, user_id: u64, ids: &[u64]) -> Result<Vec<u64>> {
    let ids: HashSet<u64> = ids.iter().copied().collect();
    if ids.is_empty() || ids.len() as i64 > MAX_ROUTES {
        return invalid("Wähle zuerst Routen aus.");
    }
    let mut q = QueryBuilder::new("SELECT id FROM routes WHERE user_id = ");
    q.push_bind(user_id);
    among(&mut q, &ids.iter().copied().collect::<Vec<_>>());
    q.push(" FOR UPDATE");
    let found: Vec<u64> = q.build_query_scalar().fetch_all(db).await?;
    if found.len() == ids.len() {
        Ok(found)
    } else {
        Err(Error::NotFound)
    }
}

pub fn among(q: &mut QueryBuilder<sqlx::MySql>, ids: &[u64]) {
    q.push(" AND id IN (");
    let mut list = q.separated(", ");
    for id in ids {
        list.push_bind(*id);
    }
    q.push(")");
}

/// Puts routes into a folder, or takes them out of theirs.
pub async fn put_into(
    db: &MySqlPool,
    user_id: u64,
    ids: &[u64],
    folder: Option<u64>,
) -> Result<()> {
    let mut tx = db.begin().await?;
    own_folder(&mut tx, user_id, folder).await?;
    let ids = lock_own(&mut tx, user_id, ids).await?;
    let mut q = QueryBuilder::new("UPDATE routes SET folder_id = ");
    q.push_bind(folder)
        .push(" WHERE user_id = ")
        .push_bind(user_id);
    among(&mut q, &ids);
    q.build().execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn delete(app: &App, user_id: u64, ids: &[u64]) -> Result<()> {
    let mut tx = app.db.begin().await?;
    let ids = lock_own(&mut tx, user_id, ids).await?;
    let mut q = QueryBuilder::new(
        "SELECT picture_id FROM routes WHERE picture_id IS NOT NULL AND user_id = ",
    );
    q.push_bind(user_id);
    among(&mut q, &ids);
    let old: Vec<u64> = q.build_query_scalar().fetch_all(&mut *tx).await?;
    let mut q = QueryBuilder::new("DELETE FROM routes WHERE user_id = ");
    q.push_bind(user_id);
    among(&mut q, &ids);
    q.build().execute(&mut *tx).await?;
    for picture in old {
        pictures::remove(&mut tx, picture).await?;
    }
    tx.commit().await?;
    app.pictures_changed.notify_one();
    Ok(())
}

fn folder_name(text: &str) -> Result<String> {
    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
        return Err(Error::Field(
            "name",
            "Gib dem Ordner einen Namen mit höchstens 60 Zeichen.".into(),
        ));
    }
    Ok(name)
}

fn folder_exists(e: sqlx::Error) -> Error {
    match e.as_database_error() {
        Some(d) if d.is_unique_violation() => Error::Field(
            "name",
            "Einen Ordner mit diesem Namen hast du schon.".into(),
        ),
        _ => e.into(),
    }
}

pub async fn create_folder(db: &MySqlPool, user_id: u64, name: &str) -> Result<u64> {
    let name = folder_name(name)?;
    let mut tx = db.begin().await?;
    lock_account(&mut tx, user_id).await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM folders WHERE user_id = ?")
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
    if count >= MAX_FOLDERS {
        return invalid(
            "Mehr Ordner gehen nicht. Lösche zuerst einen, den du nicht mehr brauchst.",
        );
    }
    let id = sqlx::query(
        "INSERT INTO folders (user_id, name, created_at) VALUES (?, ?, UTC_TIMESTAMP())",
    )
    .bind(user_id)
    .bind(name)
    .execute(&mut *tx)
    .await
    .map_err(folder_exists)?
    .last_insert_id();
    tx.commit().await?;
    Ok(id)
}

pub async fn change_folder(db: &MySqlPool, user_id: u64, id: u64, name: &str) -> Result<()> {
    let name = folder_name(name)?;
    let mut tx = db.begin().await?;
    own_folder(&mut tx, user_id, Some(id)).await?;
    sqlx::query("UPDATE folders SET name = ? WHERE id = ?")
        .bind(name)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(folder_exists)?;
    tx.commit().await?;
    Ok(())
}

/// The routes inside stay, without a folder.
pub async fn delete_folder(db: &MySqlPool, user_id: u64, id: u64) -> Result<()> {
    let gone = sqlx::query("DELETE FROM folders WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .execute(db)
        .await?;
    if gone.rows_affected() == 1 {
        Ok(())
    } else {
        Err(Error::NotFound)
    }
}

// ---- requests of the app ----

async fn show_all(State(app): State<App>, me: SignedIn) -> Result<Json<Value>> {
    let (routes, folders) =
        tokio::try_join!(list(&app.db, me.user.id), folders(&app.db, me.user.id))?;
    Ok(Json(json!({"routes": routes, "folders": folders})))
}

/// One route with everything, as the app opens it.
#[derive(Serialize)]
pub struct Full {
    #[serde(flatten)]
    summary: Summary,
    #[serde(flatten)]
    drawing: Drawing,
}

pub async fn full(db: &MySqlPool, user_id: u64, id: u64) -> Result<Full> {
    let (summary, drawing) = read(db, user_id, id).await?;
    Ok(Full { summary, drawing })
}

async fn show(State(app): State<App>, me: SignedIn, Path(id): Path<u64>) -> Result<Response> {
    Ok(Json(full(&app.db, me.user.id, id).await?).into_response())
}

async fn add(
    State(app): State<App>,
    me: SignedIn,
    Input(save): Input<Save>,
) -> Result<Json<Value>> {
    let id = create(&app, me.user.id, save).await?;
    Ok(Json(json!({"id": id, "version": 1})))
}

async fn replace(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
    Input(save): Input<Save>,
) -> Result<Json<Value>> {
    let version = change(&app, me.user.id, id, save).await?;
    Ok(Json(json!({"id": id, "version": version})))
}

#[derive(Deserialize)]
struct Name {
    name: String,
}

async fn rename(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
    Input(n): Input<Name>,
) -> Result<Json<Value>> {
    let version = set_name(&app.db, me.user.id, id, &n.name).await?;
    Ok(Json(json!({"id": id, "version": version})))
}

#[derive(Deserialize)]
struct Filing {
    ids: Vec<u64>,
    folder_id: Option<u64>,
}

async fn file(
    State(app): State<App>,
    me: SignedIn,
    Input(f): Input<Filing>,
) -> Result<Json<Value>> {
    put_into(&app.db, me.user.id, &f.ids, f.folder_id).await?;
    Ok(done())
}

#[derive(Deserialize)]
struct Chosen {
    ids: Vec<u64>,
}

async fn remove(
    State(app): State<App>,
    me: SignedIn,
    Input(c): Input<Chosen>,
) -> Result<Json<Value>> {
    delete(&app, me.user.id, &c.ids).await?;
    Ok(done())
}

async fn add_folder(
    State(app): State<App>,
    me: SignedIn,
    Input(n): Input<Name>,
) -> Result<Json<Value>> {
    Ok(Json(
        json!({"id": create_folder(&app.db, me.user.id, &n.name).await?}),
    ))
}

async fn rename_folder(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
    Input(n): Input<Name>,
) -> Result<Json<Value>> {
    change_folder(&app.db, me.user.id, id, &n.name).await?;
    Ok(done())
}

async fn remove_folder(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
) -> Result<Json<Value>> {
    delete_folder(&app.db, me.user.id, id).await?;
    Ok(done())
}

async fn set_picture(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
    headers: HeaderMap,
    content: Bytes,
) -> Result<Json<Value>> {
    let is_jpeg = headers
        .get(header::CONTENT_TYPE)
        .is_some_and(|t| t == "image/jpeg")
        && content.starts_with(&[0xff, 0xd8, 0xff])
        && content.ends_with(&[0xff, 0xd9]);
    if !is_jpeg {
        return invalid("Das ist kein Bild einer Route.");
    }
    let mut tx = app.db.begin().await?;
    let (_, owner) = reachable(&mut tx, me.user.id, id).await?;
    let old: Option<u64> = sqlx::query_scalar("SELECT picture_id FROM routes WHERE id = ?")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    let new = pictures::add(&mut tx, owner, "image/jpeg", &content).await?;
    sqlx::query("UPDATE routes SET picture_id = ? WHERE id = ?")
        .bind(new)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if let Some(old) = old {
        pictures::remove(&mut tx, old).await?;
    }
    tx.commit().await?;
    app.pictures_changed.notify_one();
    Ok(Json(json!({"picture": new})))
}

async fn show_picture(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
) -> Result<Response> {
    let picture: Option<u64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT picture_id FROM routes WHERE id = ? AND {MINE}"
    )))
    .bind(id)
    .bind(me.user.id)
    .bind(me.user.id)
    .fetch_optional(&app.db)
    .await?
    .ok_or(Error::NotFound)?;
    let (content_type, content) = pictures::read(&app, picture.ok_or(Error::NotFound)?).await?;
    let headers = [
        (header::CONTENT_TYPE, content_type),
        // The app asks with the number of the picture; somebody else at the same browser gets nothing from its store.
        (header::CACHE_CONTROL, "private, max-age=86400".into()),
        (header::VARY, "cookie".into()),
    ];
    Ok((headers, content).into_response())
}
