//! Tours of a group. A member proposes one of their routes from a meeting point on; a leader approves it or gives it
//! back with a reason. Until then only the proposer and the leaders see it.
//!
//! What the group gets is a copy that starts at the meeting point. The way there from where the route starts is never
//! stored, and neither are the surroundings of that start and of the end, the same circles as for rides.

use crate::brake;
use crate::drawing::{self, Bike, Drawing, distance};
use crate::error::{Error, Result, invalid};
use crate::groups::{self, Role, words};
use crate::heights;
use crate::rides::{self, Place};
use crate::routes;
use crate::sessions::SignedIn;
use crate::web::{App, Input};
use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{MySqlConnection, MySqlPool, Row};
use std::io::{Read, Write};

/// Proposals of one member that wait in one group.
const MAX_WAITING: i64 = 20;
const MAX_TOURS: i64 = 1000;
const PROPOSALS_PER_HOUR: i64 = 60;
/// A meeting point named by place only is this close to the route at most.
const BESIDE_M: f64 = 300.0;
const MIN_LENGTH_M: f64 = 1000.0;

/// Points of the small picture of a tour.
const OUTLINE_POINTS: usize = 60;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/tours", get(show_all))
        .route("/groups/{id}/tours", post(propose))
        .route("/tours/{id}", get(show).patch(file).delete(remove))
        .route("/tours/{id}/approve", post(approve))
        .route("/tours/{id}/return", post(give_back))
}

fn done() -> Json<Value> {
    Json(json!({"done": true}))
}

#[derive(Deserialize)]
struct Proposal {
    route_id: u64,
    name: String,
    meeting_point: String,
    /// Where along the route, in metres from its start; or else the place itself.
    #[serde(default)]
    at_m: Option<u32>,
    #[serde(default)]
    at: Option<Place>,
    /// An own tour of this group that this proposal is a new version of.
    #[serde(default)]
    replaces: Option<u64>,
}

/// A few points along the course, its ends among them.
fn outline(course: &[Place]) -> Vec<Place> {
    let step = course.len().div_ceil(OUTLINE_POINTS - 1).max(1);
    let mut kept: Vec<Place> = course.iter().step_by(step).copied().collect();
    if !(course.len() - 1).is_multiple_of(step) {
        kept.extend(course.last());
    }
    kept
}

/// Takes an older version out of the way and says which approved tour the new proposal is a version of.
async fn supersede(
    db: &mut MySqlConnection,
    group: u64,
    user_id: u64,
    old: u64,
) -> Result<Option<u64>> {
    let (state, replaces): (String, Option<u64>) = sqlx::query_as(
        "SELECT state, replaces_id FROM group_tours WHERE id = ? AND group_id = ? AND user_id = ?",
    )
    .bind(old)
    .bind(group)
    .bind(user_id)
    .fetch_optional(&mut *db)
    .await?
    .ok_or(Error::NotFound)?;
    let approved = state == "approved";
    // Of an approved tour only one new version is open; anything not approved is simply proposed anew.
    let sql = if approved {
        "DELETE FROM group_tours WHERE replaces_id = ?"
    } else {
        "DELETE FROM group_tours WHERE id = ?"
    };
    sqlx::query(sql).bind(old).execute(db).await?;
    Ok(if approved { Some(old) } else { replaces })
}

fn meeting_wrong(text: &'static str) -> Error {
    Error::Field("at_m", text.into())
}

/// Metres along the course to the first place where it passes this one.
fn along(course: &[Place], place: Place) -> Result<f64> {
    let squeeze = place.1.to_radians().cos();
    let mut before = 0.0;
    let mut best: Option<(f64, f64)> = None;
    for w in course.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (dx, dy) = ((b.0 - a.0) * squeeze, b.1 - a.1);
        let (px, py) = ((place.0 - a.0) * squeeze, place.1 - a.1);
        let square = dx * dx + dy * dy;
        let t = if square > 0.0 {
            ((px * dx + py * dy) / square).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let near = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        let away = distance(near, place);
        match best {
            // Past the first pass: a later one, even a closer one, is not meant.
            Some((closest, _)) if closest <= BESIDE_M && away > BESIDE_M => break,
            Some((closest, _)) if away >= closest => {}
            _ => best = Some((away, before + distance(a, near))),
        }
        before += distance(a, b);
    }
    match best {
        Some((away, at_m)) if away <= BESIDE_M => Ok(at_m),
        _ => Err(meeting_wrong(
            "Dieser Treffpunkt liegt nicht an der Strecke.",
        )),
    }
}

/// The course from `at_m` on, without the surroundings of where the route starts and ends.
fn copy(app: &App, course: &[Place], at_m: f64) -> Result<Vec<Place>> {
    let key = &app.config.key;
    let (home, end) = (course[0], course[course.len() - 1]);
    if at_m >= rides::metres(course) {
        return Err(meeting_wrong(
            "Dieser Treffpunkt liegt nicht auf der Strecke.",
        ));
    }
    let meeting = rides::place_at(course, at_m);
    if rides::is_hidden(key, home, meeting) {
        return Err(meeting_wrong(
            "Dieser Treffpunkt liegt zu nah am Anfang deiner Route. Alle in der Gruppe sehen ihn.",
        ));
    }
    let mut rest = vec![meeting];
    let mut before = 0.0;
    for w in course.windows(2) {
        before += distance(w[0], w[1]);
        if before > at_m {
            rest.push(w[1]);
        }
    }
    rest.reverse();
    // Again until both circles are satisfied: cutting for one can end inside the other.
    loop {
        let before = rest.len();
        for hidden in [end, home] {
            if !rest.is_empty() {
                rest = rides::leave_out(key, hidden, &rest);
            }
        }
        // A cut moves the first point onto the circle, so a course that no longer loses points is done.
        if rest.len() == before {
            break;
        }
    }
    rest.reverse();
    if rest.len() < 2 || rest[0] != meeting || rides::metres(&rest) < MIN_LENGTH_M {
        return Err(meeting_wrong(
            "Ab diesem Treffpunkt bleibt zu wenig Strecke. Wähle einen früheren.",
        ));
    }
    Ok(rides::thinned(&rest))
}

fn pack(course: &[Place]) -> Result<Vec<u8>> {
    let mut out = GzEncoder::new(Vec::new(), Compression::default());
    out.write_all(&serde_json::to_vec(course)?)
        .and_then(|()| out.finish())
        .map_err(|e| Error::Internal(format!("tour: {e}")))
}

fn unpack(packed: &[u8]) -> Result<Vec<Place>> {
    let mut json = Vec::new();
    GzDecoder::new(packed)
        .read_to_end(&mut json)
        .map_err(|e| Error::Internal(format!("tour: {e}")))?;
    Ok(serde_json::from_slice(&json)?)
}

async fn create(app: &App, user_id: u64, group: u64, wish: Proposal) -> Result<u64> {
    let mut connection = app.db.acquire().await?;
    if groups::role_of(&mut connection, group, user_id)
        .await?
        .is_none()
    {
        return Err(Error::NotFound);
    }
    drop(connection);
    brake::count(&app.db, &format!("tour {user_id}"), PROPOSALS_PER_HOUR, 60).await?;
    let name = drawing::valid_name(&wish.name)
        .ok()
        .filter(|n| !n.chars().any(drawing::is_unseen))
        .ok_or_else(|| {
            Error::Field(
                "name",
                "Gib der Tour einen Namen mit höchstens 100 Zeichen.".into(),
            )
        })?;
    const NAMED: &str = "Nenne den Treffpunkt mit höchstens 100 Zeichen.";
    let meeting_point = words("meeting_point", &wish.meeting_point, 100, false, NAMED)?;
    if meeting_point.is_empty() {
        return Err(Error::Field("meeting_point", NAMED.into()));
    }
    let (summary, drawing): (routes::Summary, Drawing) =
        routes::read_own(&app.db, user_id, wish.route_id).await?;
    let course = rides::course_of(&drawing);
    if course.len() < 2 {
        return invalid("Diese Route hat keine Strecke.");
    }
    let at_m = match (wish.at_m, wish.at) {
        (Some(at_m), _) => f64::from(at_m),
        (None, Some(place)) => along(&course, place)?,
        (None, None) => return Err(meeting_wrong("Wähle einen Treffpunkt.")),
    };
    let kept = copy(app, &course, at_m)?;
    let length = rides::metres(&kept);
    let heights: Vec<_> = kept.iter().map(|p| (p.0, p.1, None)).collect();
    let climb_m = heights::climbing(&app.files, &heights).await?;
    let part = (length / rides::metres(&course)).min(1.0);
    let whole_climb = f64::from(climb_m.unwrap_or(0));
    let mut shares = drawing.figures().shares;
    shares.asphalt *= part;
    shares.rough *= part;
    shares.gravel *= part;
    shares.unknown *= part;
    let minutes = shares.minutes(whole_climb, summary.bike).round() as u32;
    let packed = pack(&kept)?;
    let small = serde_json::to_string(&outline(&kept))?;
    let surfaces = serde_json::to_string(&json!({
        "asphalt": shares.asphalt.round(),
        "rough": shares.rough.round(),
        "gravel": shares.gravel.round(),
        "unknown": shares.unknown.round(),
    }))?;

    let mut tx = app.db.begin().await?;
    groups::lock(&mut tx, group).await?;
    // Left or removed meanwhile.
    if groups::role_of(&mut tx, group, user_id).await?.is_none() {
        return Err(Error::NotFound);
    }
    let replaces = match wish.replaces {
        Some(old) => supersede(&mut tx, group, user_id, old).await?,
        None => None,
    };
    let (all, waiting): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), CAST(COALESCE(SUM(user_id = ? AND state <> 'approved'), 0) AS SIGNED) \
         FROM group_tours WHERE group_id = ?",
    )
    .bind(user_id)
    .bind(group)
    .fetch_one(&mut *tx)
    .await?;
    if waiting >= MAX_WAITING {
        return invalid("Du hast hier schon viele offene Vorschläge. Entferne zuerst welche.");
    }
    if all >= MAX_TOURS {
        return invalid("Diese Gruppe ist voll. Lösche zuerst Touren.");
    }
    let id = sqlx::query(
        "INSERT INTO group_tours (group_id, user_id, name, meeting_point, state, bike, length_m, climb_m, minutes, \
         course, outline, shares, replaces_id, created_at) \
         VALUES (?, ?, ?, ?, 'proposed', ?, ?, ?, ?, ?, ?, ?, ?, UTC_TIMESTAMP())",
    )
    .bind(group)
    .bind(user_id)
    .bind(name)
    .bind(meeting_point)
    .bind(match summary.bike {
        Bike::Road => "road",
        Bike::Gravel => "gravel",
    })
    .bind(length.round() as u32)
    .bind(climb_m)
    .bind(minutes)
    .bind(packed)
    .bind(small)
    .bind(surfaces)
    .bind(replaces)
    .execute(&mut *tx)
    .await?
    .last_insert_id();
    tx.commit().await?;
    Ok(id)
}

/// A tour as a list shows it.
#[derive(Serialize, sqlx::FromRow)]
pub struct Summary {
    id: u64,
    folder_id: Option<u64>,
    name: String,
    by: String,
    is_yours: bool,
    meeting_point: String,
    state: String,
    reason: Option<String>,
    bike: String,
    length_m: u32,
    climb_m: Option<u32>,
    minutes: u32,
    #[sqlx(try_from = "String")]
    outline: Stored,
    #[sqlx(try_from = "String")]
    shares: Stored,
    /// The approved tour this one is a new version of.
    replaces: Option<u64>,
    /// The new version that waits, for whoever may see it.
    next_version: Option<u64>,
}

/// JSON as it lies in the database.
#[derive(Serialize)]
#[serde(transparent)]
struct Stored(Value);

impl TryFrom<String> for Stored {
    type Error = serde_json::Error;
    fn try_from(text: String) -> std::result::Result<Self, Self::Error> {
        serde_json::from_str(&text).map(Stored)
    }
}

impl Summary {
    /// Only the proposer and the leaders know of a version that is not approved yet.
    fn seen_by(mut self, role: Role) -> Self {
        if role != Role::Leader && !self.is_yours {
            self.next_version = None;
        }
        self
    }
}

/// Takes the number of the person who asks. Tours of blocked people are not shown.
const SUMMARY: &str = "t.id, t.folder_id, t.name, u.name AS `by`, t.user_id = ? AS is_yours, t.meeting_point, t.state, \
    t.reason, t.bike, t.length_m, t.climb_m, t.minutes, t.outline, t.shares, t.replaces_id AS `replaces`, \
    (SELECT n.id FROM group_tours n WHERE n.replaces_id = t.id LIMIT 1) AS next_version \
    FROM group_tours t JOIN users u ON u.id = t.user_id AND NOT u.is_blocked";

/// The tours of a group this member may see.
pub(crate) async fn of_group(
    db: &mut MySqlConnection,
    group: u64,
    user_id: u64,
    role: Role,
) -> Result<Vec<Summary>> {
    let tours: Vec<Summary> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {SUMMARY} WHERE t.group_id = ? AND (t.state = 'approved' OR t.user_id = ? OR ?) \
         ORDER BY t.created_at DESC, t.id DESC"
    )))
    .bind(user_id)
    .bind(group)
    .bind(user_id)
    .bind(role == Role::Leader)
    .fetch_all(db)
    .await?;
    Ok(tours.into_iter().map(|t| t.seen_by(role)).collect())
}

/// The tours of all groups the person is in, as far as they may see them.
async fn all(db: &MySqlPool, user_id: u64) -> Result<Value> {
    let mut connection = db.acquire().await?;
    let groups: Vec<(u64, String, String)> = sqlx::query_as(
        "SELECT g.id, g.name, m.role FROM rider_groups g JOIN group_members m ON m.group_id = g.id \
         WHERE m.user_id = ? AND m.role <> 'requested' ORDER BY g.name, g.id",
    )
    .bind(user_id)
    .fetch_all(&mut *connection)
    .await?;
    let mut tours = Vec::new();
    for (group, name, role) in &groups {
        let role = if role == "leader" {
            Role::Leader
        } else {
            Role::Member
        };
        for tour in of_group(&mut connection, *group, user_id, role).await? {
            let mut value = serde_json::to_value(tour)?;
            value["group_id"] = json!(group);
            value["group"] = json!(name);
            tours.push(value);
        }
    }
    let groups: Vec<Value> = groups
        .into_iter()
        .map(|(id, name, _)| json!({"id": id, "name": name}))
        .collect();
    Ok(json!({"groups": groups, "tours": tours}))
}

/// Where a tour is and what the person may do with it. To whoever may not see it, it is not there.
struct Seen {
    group: u64,
    state: String,
    role: Role,
    is_yours: bool,
}

async fn seen(db: &mut MySqlConnection, user_id: u64, id: u64) -> Result<Seen> {
    let row = sqlx::query(
        "SELECT t.group_id, t.state, t.user_id = ? AS is_yours FROM group_tours t \
         JOIN users u ON u.id = t.user_id AND NOT u.is_blocked WHERE t.id = ?",
    )
    .bind(user_id)
    .bind(id)
    .fetch_optional(&mut *db)
    .await?
    .ok_or(Error::NotFound)?;
    let group: u64 = row.try_get("group_id")?;
    let state: String = row.try_get("state")?;
    let is_yours: bool = row.try_get("is_yours")?;
    let role = groups::role_of(db, group, user_id)
        .await?
        .ok_or(Error::NotFound)?;
    if role != Role::Leader && !is_yours && state != "approved" {
        return Err(Error::NotFound);
    }
    Ok(Seen {
        group,
        state,
        role,
        is_yours,
    })
}

/// The same, with the group locked for a change.
async fn locked(db: &mut MySqlConnection, user_id: u64, id: u64) -> Result<Seen> {
    let group: u64 = sqlx::query_scalar("SELECT group_id FROM group_tours WHERE id = ?")
        .bind(id)
        .fetch_optional(&mut *db)
        .await?
        .ok_or(Error::NotFound)?;
    // The group first, as everywhere; then what holds now.
    groups::lock(db, group).await?;
    seen(db, user_id, id).await
}

fn leads(tour: &Seen) -> Result<()> {
    if tour.role != Role::Leader {
        return Err(Error::Forbidden(
            "Das kann nur, wer für die Gruppe verantwortlich ist.",
        ));
    }
    Ok(())
}

pub async fn full(db: &MySqlPool, user_id: u64, id: u64) -> Result<Value> {
    let mut connection = db.acquire().await?;
    let tour = seen(&mut connection, user_id, id).await?;
    let summary: Summary = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {SUMMARY} WHERE t.id = ?"
    )))
    .bind(user_id)
    .bind(id)
    .fetch_optional(&mut *connection)
    .await?
    .ok_or(Error::NotFound)?;
    let summary = summary.seen_by(tour.role);
    let (course, group_name): (Vec<u8>, String) = sqlx::query_as(
        "SELECT t.course, g.name FROM group_tours t JOIN rider_groups g ON g.id = t.group_id WHERE t.id = ?",
    )
    .bind(id)
    .fetch_one(&mut *connection)
    .await?;
    let folders: Vec<(u64, String)> =
        sqlx::query_as("SELECT id, name FROM group_folders WHERE group_id = ? ORDER BY name")
            .bind(tour.group)
            .fetch_all(&mut *connection)
            .await?;
    let mut value = serde_json::to_value(summary)?;
    value["group_id"] = json!(tour.group);
    value["group"] = json!(group_name);
    value["is_leader"] = json!(tour.role == Role::Leader);
    value["folders"] = folders
        .into_iter()
        .map(|(id, name)| json!({"id": id, "name": name}))
        .collect();
    value["course"] = serde_json::to_value(unpack(&course)?)?;
    Ok(value)
}

// ---- requests of the app ----

async fn propose(
    State(app): State<App>,
    me: SignedIn,
    Path(group): Path<u64>,
    Input(wish): Input<Proposal>,
) -> Result<Json<Value>> {
    let id = create(&app, me.user.id, group, wish).await?;
    Ok(Json(json!({"id": id})))
}

async fn show_all(State(app): State<App>, me: SignedIn) -> Result<Json<Value>> {
    Ok(Json(all(&app.db, me.user.id).await?))
}

async fn show(State(app): State<App>, me: SignedIn, Path(id): Path<u64>) -> Result<Json<Value>> {
    Ok(Json(full(&app.db, me.user.id, id).await?))
}

#[derive(Deserialize)]
struct Filing {
    folder_id: Option<u64>,
}

async fn put_into(
    db: &mut MySqlConnection,
    group: u64,
    id: u64,
    folder: Option<u64>,
) -> Result<()> {
    if let Some(folder) = folder {
        groups::own_folder(db, group, folder).await?;
    }
    sqlx::query("UPDATE group_tours SET folder_id = ? WHERE id = ?")
        .bind(folder)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

async fn file(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
    Input(filing): Input<Filing>,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    let tour = locked(&mut tx, me.user.id, id).await?;
    leads(&tour)?;
    put_into(&mut tx, tour.group, id, filing.folder_id).await?;
    tx.commit().await?;
    Ok(done())
}

/// Only what waits is answered, so that two leaders do not undo each other.
fn waits(tour: &Seen) -> Result<()> {
    if tour.state != "proposed" {
        return invalid("Dieser Vorschlag ist schon beantwortet.");
    }
    Ok(())
}

async fn approve(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
    Input(filing): Input<Filing>,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    let tour = locked(&mut tx, me.user.id, id).await?;
    leads(&tour)?;
    waits(&tour)?;
    let replaces: Option<u64> =
        sqlx::query_scalar("SELECT replaces_id FROM group_tours WHERE id = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    // A new version takes the place of the approved tour, which keeps its number and its folder.
    let kept = if let Some(old) = replaces {
        sqlx::query(
            "UPDATE group_tours t, group_tours n SET t.name = n.name, t.meeting_point = n.meeting_point, \
             t.bike = n.bike, t.length_m = n.length_m, t.climb_m = n.climb_m, t.minutes = n.minutes, \
             t.course = n.course, t.outline = n.outline, t.shares = n.shares WHERE t.id = ? AND n.id = ?",
        )
        .bind(old)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM group_tours WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        old
    } else {
        sqlx::query("UPDATE group_tours SET state = 'approved' WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        id
    };
    if replaces.is_none() || filing.folder_id.is_some() {
        put_into(&mut tx, tour.group, kept, filing.folder_id).await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"done": true, "id": kept})))
}

#[derive(Deserialize)]
struct Reason {
    #[serde(default)]
    reason: String,
}

async fn give_back(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
    Input(back): Input<Reason>,
) -> Result<Json<Value>> {
    const MESSAGE: &str = "Schreib kurz, warum. Höchstens 500 Zeichen.";
    let reason = words("reason", &back.reason, 500, true, MESSAGE)?;
    let mut tx = app.db.begin().await?;
    let tour = locked(&mut tx, me.user.id, id).await?;
    leads(&tour)?;
    waits(&tour)?;
    if reason.is_empty() {
        return Err(Error::Field("reason", "Schreib kurz, warum.".into()));
    }
    sqlx::query("UPDATE group_tours SET state = 'returned', reason = ? WHERE id = ?")
        .bind(reason)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(done())
}

/// The proposer takes their own back, a leader removes any.
async fn remove(State(app): State<App>, me: SignedIn, Path(id): Path<u64>) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    let tour = locked(&mut tx, me.user.id, id).await?;
    if !tour.is_yours {
        leads(&tour)?;
    }
    sqlx::query("DELETE FROM group_tours WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(done())
}
