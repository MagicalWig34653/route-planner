//! Riding together. The organizer hands out a link; whoever has it sees the course and says, without an account, where
//! along it they join. Where somebody starts stays on their device: there is no field that could take it, only a
//! distance along the course. The place and the time at it follow from that here.

use crate::brake;
use crate::crypto::{DataKey, digest, secret};
use crate::drawing::{self, Bike, Drawing, distance};
use crate::error::{Error, Result, invalid};
use crate::routes;
use crate::sessions::SignedIn;
use crate::web::{App, Caller, Input};
use axum::extract::{Path, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use jiff::{Span, civil::DateTime};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::Row;
use std::io::{Read, Write};

const MAX_RIDES: i64 = 50;
/// The organizer included.
const MAX_PEOPLE: i64 = 50;
const MAX_NAME: usize = 40;
const JOINS_PER_HOUR: i64 = 30;
const CHANGES_PER_HOUR: i64 = 120;
const OPENS_PER_HOUR: i64 = 1200;
/// Whoever hands the link around, one ride does not take more in a day, however many senders there are.
const JOINS_PER_RIDE_AND_DAY: i64 = 100;
/// So far from the first and the last place of the route the course begins and ends at least, unless the organizer
/// says no. The circle that is cut out has its centre up to `SHIFT_M` beside that place and is `SHIFT_M` to twice that
/// wider, so that nobody can work the place out from where the course begins.
const HIDDEN_M: f64 = 500.0;
const SHIFT_M: f64 = 250.0;
/// No course is drawn with more places than this.
const MOST_PLACES: f64 = 10_000.0;
/// Two lengths end at one place.
const SAME_END_M: f64 = 500.0;
/// Points of a course closer than this add nothing to a map.
const SPACING_M: f64 = 15.0;
/// A ride stays this long after its day.
pub const DAYS_AFTER: u32 = 14;

pub(crate) type Place = (f64, f64);

/// The way everybody rides: nothing of how it was planned.
#[derive(Serialize, Deserialize, Clone)]
struct Way {
    bike: Bike,
    length_m: u32,
    climb_m: Option<u32>,
    minutes: u32,
    course: Vec<Place>,
}

#[derive(Serialize, Deserialize)]
struct Ways {
    long: Way,
    short: Option<Way>,
}

pub(crate) fn metres(course: &[Place]) -> f64 {
    course.windows(2).map(|w| distance(w[0], w[1])).sum()
}

fn between(a: Place, b: Place, t: f64) -> Place {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// The place this far along the course.
pub(crate) fn place_at(course: &[Place], mut at: f64) -> Place {
    for w in course.windows(2) {
        let step = distance(w[0], w[1]);
        if at <= step && step > 0.0 {
            return between(w[0], w[1], (at / step).max(0.0));
        }
        at -= step;
    }
    course[course.len() - 1]
}

/// The circle that hides a place: the same for the same place every time, so that many rides tell no more than one,
/// and not to be guessed without the data key.
fn hiding(key: &DataKey, place: Place) -> (Place, f64) {
    let made = key.digest("ride-hidden", &format!("{:.3},{:.3}", place.0, place.1));
    // Three numbers from 0 to 1.
    let part = |i: usize| {
        let digits = made.get(i * 8..i * 8 + 8).unwrap_or_default();
        f64::from(u32::from_str_radix(digits, 16).unwrap_or(0)) / f64::from(u32::MAX)
    };
    let (angle, shift) = (part(0) * std::f64::consts::TAU, part(1) * SHIFT_M);
    let metres_per_degree = 111_320.0;
    let centre = (
        place.0 + shift * angle.cos() / (metres_per_degree * place.1.to_radians().cos()),
        place.1 + shift * angle.sin() / metres_per_degree,
    );
    (centre, HIDDEN_M + SHIFT_M * (1.0 + part(2)))
}

/// Cuts off the beginning until it leaves the circle around where the route starts.
fn leave_out_start(key: &DataKey, course: &[Place]) -> Vec<Place> {
    leave_out(key, course[0], course)
}

/// Cuts off the beginning as long as it lies in the circle that hides this place.
pub(crate) fn leave_out(key: &DataKey, place: Place, course: &[Place]) -> Vec<Place> {
    let (centre, radius) = hiding(key, place);
    let Some(i) = course.iter().position(|p| distance(centre, *p) >= radius) else {
        return Vec::new();
    };
    if i == 0 {
        return course.to_vec();
    }
    // Where this piece crosses the circle.
    let (mut inside, mut outside) = (0.0, 1.0);
    for _ in 0..30 {
        let t = (inside + outside) / 2.0;
        if distance(centre, between(course[i - 1], course[i], t)) < radius {
            inside = t;
        } else {
            outside = t;
        }
    }
    let mut rest = vec![between(course[i - 1], course[i], outside)];
    rest.extend_from_slice(&course[i..]);
    rest
}

/// Without points that add nothing, and with no more digits than a map shows.
pub(crate) fn thinned(course: &[Place]) -> Vec<Place> {
    let spacing = SPACING_M.max(metres(course) / MOST_PLACES);
    let round = |v: f64| (v * 1e6).round() / 1e6;
    let mut kept: Vec<Place> = Vec::new();
    for (i, p) in course.iter().enumerate() {
        let far = kept
            .last()
            .is_none_or(|last| distance(*last, *p) >= spacing);
        if far || i + 1 == course.len() {
            kept.push((round(p.0), round(p.1)));
        }
    }
    kept
}

/// The places of a route, leg after leg.
pub(crate) fn course_of(drawing: &Drawing) -> Vec<Place> {
    let mut course: Vec<Place> = Vec::new();
    for leg in &drawing.plan.legs {
        let Some((_, line)) = drawing.lines.iter().find(|(id, _)| *id == leg.id) else {
            continue;
        };
        for c in &line.coordinates {
            if course.last() != Some(&(c.0, c.1)) {
                course.push((c.0, c.1));
            }
        }
    }
    course
}

/// Whether a place lies in the circle that hides another.
pub(crate) fn is_hidden(key: &DataKey, hidden: Place, place: Place) -> bool {
    let (centre, radius) = hiding(key, hidden);
    distance(centre, place) < radius
}

/// The course of a route, its figures, and where it really ends.
fn way(
    drawing: &Drawing,
    climb_m: Option<u32>,
    bike: Bike,
    hide_from: Option<&DataKey>,
) -> Result<(Way, Place)> {
    let shares = drawing.figures().shares;
    let mut course = course_of(drawing);
    if course.len() < 2 {
        return invalid("Diese Route hat keine Strecke.");
    }
    let (end, full) = (course[course.len() - 1], metres(&course));
    if let Some(key) = hide_from {
        // Both ends as they are in the route, not as the other cut leaves them.
        let mut cut = leave_out_start(key, &course);
        cut.reverse();
        if !cut.is_empty() {
            cut = leave_out_start(key, &cut);
        }
        cut.reverse();
        course = cut;
    }
    let course = if course.len() < 2 {
        course
    } else {
        thinned(&course)
    };
    let length = metres(&course);
    if course.len() < 2 || length < 1000.0 {
        return invalid(
            "Die Strecke ist zu kurz für eine Verabredung. Ohne Anfang und Ende muss mindestens 1 km bleiben.",
        );
    }
    let part = (length / full).min(1.0);
    let minutes = shares.minutes(climb_m.unwrap_or(0).into(), bike) * part;
    let way = Way {
        bike,
        length_m: length.round() as u32,
        climb_m,
        minutes: minutes.round() as u32,
        course,
    };
    Ok((way, end))
}

fn pack(ways: &Ways) -> Result<Vec<u8>> {
    let mut out = GzEncoder::new(Vec::new(), Compression::default());
    out.write_all(&serde_json::to_vec(ways)?)
        .and_then(|()| out.finish())
        .map_err(|e| Error::Internal(format!("ride: {e}")))
}

fn unpack(packed: &[u8]) -> Result<Ways> {
    let mut json = Vec::new();
    GzDecoder::new(packed)
        .read_to_end(&mut json)
        .map_err(|e| Error::Internal(format!("ride: {e}")))?;
    Ok(serde_json::from_slice(&json)?)
}

struct Ride {
    id: u64,
    name: String,
    organizer: String,
    starts_at: DateTime,
    generation: u32,
    ways: Ways,
}

/// Rides of accounts that are not blocked and whose day is not long over.
const RIDE: &str = "SELECT r.id, r.name, u.name AS organizer, DATE_FORMAT(r.starts_at, '%Y-%m-%dT%H:%i') AS starts_at, \
    r.generation, r.ways FROM rides r JOIN users u ON u.id = r.user_id AND NOT u.is_blocked \
    WHERE r.starts_at > UTC_TIMESTAMP() - INTERVAL ? DAY AND ";

fn ride_of(row: sqlx::mysql::MySqlRow) -> Result<Ride> {
    let starts_at: String = row.try_get("starts_at")?;
    Ok(Ride {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        organizer: row.try_get("organizer")?,
        starts_at: starts_at
            .parse()
            .map_err(|e| Error::Internal(format!("ride: {e}")))?,
        generation: row.try_get("generation")?,
        ways: unpack(row.try_get("ways")?)?,
    })
}

async fn by_token(app: &App, token: &str) -> Result<Ride> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!("{RIDE} r.token_hash = ?")))
        .bind(DAYS_AFTER)
        .bind(digest(token))
        .fetch_optional(&app.db)
        .await?
        .ok_or(Error::NotFound)?;
    ride_of(row)
}

async fn own(app: &App, user_id: u64, id: u64) -> Result<Ride> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "{RIDE} r.id = ? AND r.user_id = ?"
    )))
    .bind(DAYS_AFTER)
    .bind(id)
    .bind(user_id)
    .fetch_optional(&app.db)
    .await?
    .ok_or(Error::NotFound)?;
    ride_of(row)
}

/// The secret part of the link. It comes from the data key, so it can be shown again and a copy of the database
/// does not open anything.
fn token(app: &App, id: u64, generation: u32) -> String {
    app.config
        .key
        .digest("ride-link", &format!("{id}:{generation}"))
}

fn link(origin: &str, token: &str) -> String {
    format!("{origin}/ride#{token}")
}

fn later(time: DateTime, minutes: i64) -> Result<DateTime> {
    time.checked_add(Span::new().minutes(minutes))
        .map_err(|e| Error::Internal(format!("ride: {e}")))
}

fn shown(time: DateTime) -> String {
    time.strftime("%Y-%m-%dT%H:%M").to_string()
}

impl Ride {
    /// Everybody arrives together, so a shorter way starts later.
    fn start_of(&self, way: &Way) -> Result<DateTime> {
        later(
            self.starts_at,
            i64::from(self.ways.long.minutes) - i64::from(way.minutes),
        )
    }

    fn way_shown(&self, way: &Way) -> Result<Value> {
        let start = self.start_of(way)?;
        Ok(json!({
            "bike": way.bike,
            "length_m": way.length_m,
            "climb_m": way.climb_m,
            "minutes": way.minutes,
            "starts_at": shown(start),
            "arrives_at": shown(later(start, way.minutes.into())?),
            "course": way.course,
        }))
    }

    fn person(
        &self,
        id: u64,
        name: &str,
        is_short: bool,
        at_m: u32,
        you: Option<u64>,
    ) -> Result<Value> {
        let way = match (&self.ways.short, is_short) {
            (Some(short), true) => short,
            _ => &self.ways.long,
        };
        let part = f64::from(at_m) / f64::from(way.length_m.max(1));
        let minutes = (f64::from(way.minutes) * part.min(1.0)).round() as i64;
        let at = place_at(&way.course, at_m.into());
        let round = |v: f64| (v * 1e6).round() / 1e6;
        Ok(json!({
            "id": id,
            "name": name,
            "length": if is_short { "short" } else { "long" },
            "at_m": at_m,
            "at": [round(at.0), round(at.1)],
            "time": shown(later(self.start_of(way)?, minutes)?),
            "is_you": you == Some(id),
            "is_organizer": id == 0,
        }))
    }

    /// What whoever has the link sees. The organizer is number 0 and joins at the start.
    async fn view(&self, app: &App, you: Option<u64>) -> Result<Value> {
        let mut participants = vec![self.person(0, &self.organizer, false, 0, you)?];
        let rows: Vec<(u64, String, bool, u32)> = sqlx::query_as(
            "SELECT id, name, is_short, at_m FROM ride_participants WHERE ride_id = ? ORDER BY id",
        )
        .bind(self.id)
        .fetch_all(&app.db)
        .await?;
        for (id, name, is_short, at_m) in rows {
            participants.push(self.person(id, &name, is_short, at_m, you)?);
        }
        let short = self
            .ways
            .short
            .as_ref()
            .map(|w| self.way_shown(w))
            .transpose()?;
        Ok(json!({
            "ride": {
                "name": self.name,
                "organizer": self.organizer,
                "starts_at": shown(self.starts_at),
                "long": self.way_shown(&self.ways.long)?,
                "short": short,
            },
            "participants": participants,
            "you": you,
        }))
    }

    /// The place to join must be on the way somebody chose.
    fn check_place(&self, length: Length, at_m: u32) -> Result<bool> {
        let way = match length {
            Length::Long => &self.ways.long,
            Length::Short => match &self.ways.short {
                Some(short) => short,
                None => return invalid("Diese Verabredung hat nur eine Länge."),
            },
        };
        if at_m > way.length_m {
            return invalid("Dieser Treffpunkt liegt nicht auf der Strecke.");
        }
        Ok(length == Length::Short)
    }
}

// ---- the organizer ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wish {
    /// Assistants say here that the person agreed; the service of the tools has checked it.
    #[serde(default, rename = "confirm")]
    _confirm: bool,
    name: String,
    starts_at: String,
    route_id: u64,
    #[serde(default)]
    short_route_id: Option<u64>,
    #[serde(default = "yes")]
    hide_ends: bool,
}

fn yes() -> bool {
    true
}

fn start_time(text: &str) -> Result<DateTime> {
    let wrong = || {
        Error::Field(
            "starts_at",
            "Wähle Tag und Uhrzeit, ab heute und höchstens ein Jahr voraus.".into(),
        )
    };
    let time: DateTime = text.parse().map_err(|_| wrong())?;
    let today = jiff::Timestamp::now()
        .to_zoned(jiff::tz::TimeZone::UTC)
        .datetime();
    let days = |d: i64| today.checked_add(Span::new().days(d)).map_err(|_| wrong());
    if time < days(-1)? || time > days(370)? {
        return Err(wrong());
    }
    Ok(time)
}

fn ride_name(text: &str) -> Result<String> {
    drawing::valid_name(text)
        .ok()
        .filter(|name| !name.chars().any(drawing::is_unseen))
        .ok_or_else(|| {
            Error::Field(
                "name",
                "Gib der Verabredung einen Namen mit höchstens 100 Zeichen.".into(),
            )
        })
}

pub async fn create(app: &App, user_id: u64, wish: Wish) -> Result<(u64, String)> {
    let (name, starts_at) = (ride_name(&wish.name)?, start_time(&wish.starts_at)?);
    let hide = wish.hide_ends.then_some(&app.config.key);
    let (summary, drawing) = routes::read_own(&app.db, user_id, wish.route_id).await?;
    let (long, long_end) = way(&drawing, summary.climb_m, summary.bike, hide)?;
    let short = match wish.short_route_id {
        None => None,
        Some(id) => {
            let (summary, drawing) = routes::read_own(&app.db, user_id, id).await?;
            let (short, end) = way(&drawing, summary.climb_m, summary.bike, hide)?;
            if distance(end, long_end) > SAME_END_M {
                return Err(Error::Field(
                    "short_route_id",
                    "Die kurze Runde muss dort enden, wo die lange endet.".into(),
                ));
            }
            if short.minutes >= long.minutes {
                return Err(Error::Field(
                    "short_route_id",
                    "Die kurze Runde muss kürzer sein als die lange.".into(),
                ));
            }
            Some(short)
        }
    };
    let packed = pack(&Ways { long, short })?;
    let mut tx = app.db.begin().await?;
    sqlx::query("SELECT id FROM users WHERE id = ? FOR UPDATE")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rides WHERE user_id = ?")
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
    if count >= MAX_RIDES {
        return invalid("Mehr Verabredungen gehen nicht. Sage zuerst eine ab.");
    }
    let id = sqlx::query(
        "INSERT INTO rides (user_id, name, starts_at, generation, token_hash, ways, created_at) \
         VALUES (?, ?, ?, 1, ?, ?, UTC_TIMESTAMP())",
    )
    .bind(user_id)
    .bind(name)
    .bind(shown(starts_at))
    .bind(digest(&secret()))
    .bind(packed)
    .execute(&mut *tx)
    .await?
    .last_insert_id();
    let token = token(app, id, 1);
    sqlx::query("UPDATE rides SET token_hash = ? WHERE id = ?")
        .bind(digest(&token))
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((id, token))
}

pub async fn list(app: &App, user_id: u64) -> Result<Value> {
    let rows: Vec<(u64, String, String, i64)> = sqlx::query_as(
        "SELECT r.id, r.name, DATE_FORMAT(r.starts_at, '%Y-%m-%dT%H:%i'), \
         (SELECT COUNT(*) FROM ride_participants p WHERE p.ride_id = r.id) + 1 \
         FROM rides r WHERE r.user_id = ? AND r.starts_at > UTC_TIMESTAMP() - INTERVAL ? DAY ORDER BY r.starts_at, r.id",
    )
    .bind(user_id)
    .bind(DAYS_AFTER)
    .fetch_all(&app.db)
    .await?;
    let rides: Vec<Value> = rows
        .into_iter()
        .map(|(id, name, starts_at, people)| {
            json!({"id": id, "name": name, "starts_at": starts_at, "people": people})
        })
        .collect();
    Ok(json!({"rides": rides}))
}

/// One ride for its organizer, with the link to hand out.
pub async fn read(app: &App, origin: &str, user_id: u64, id: u64) -> Result<Value> {
    let ride = own(app, user_id, id).await?;
    let mut view = ride.view(app, Some(0)).await?;
    view["id"] = json!(ride.id);
    view["link"] = json!(link(origin, &token(app, ride.id, ride.generation)));
    Ok(view)
}

async fn show_all(State(app): State<App>, me: SignedIn) -> Result<Json<Value>> {
    Ok(Json(list(&app, me.user.id).await?))
}

async fn show(
    State(app): State<App>,
    caller: Caller,
    me: SignedIn,
    Path(id): Path<u64>,
) -> Result<Json<Value>> {
    Ok(Json(read(&app, &caller.site.origin, me.user.id, id).await?))
}

async fn add(
    State(app): State<App>,
    caller: Caller,
    me: SignedIn,
    Input(wish): Input<Wish>,
) -> Result<Json<Value>> {
    let (id, token) = create(&app, me.user.id, wish).await?;
    Ok(Json(
        json!({"id": id, "link": link(&caller.site.origin, &token)}),
    ))
}

/// Another link; the one before stops working.
async fn renew(
    State(app): State<App>,
    caller: Caller,
    me: SignedIn,
    Path(id): Path<u64>,
) -> Result<Json<Value>> {
    let generation = own(&app, me.user.id, id).await?.generation + 1;
    let token = token(&app, id, generation);
    sqlx::query("UPDATE rides SET generation = ?, token_hash = ? WHERE id = ? AND user_id = ?")
        .bind(generation)
        .bind(digest(&token))
        .bind(id)
        .bind(me.user.id)
        .execute(&app.db)
        .await?;
    Ok(Json(json!({"link": link(&caller.site.origin, &token)})))
}

async fn remove(State(app): State<App>, me: SignedIn, Path(id): Path<u64>) -> Result<Json<Value>> {
    let gone = sqlx::query("DELETE FROM rides WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(me.user.id)
        .execute(&app.db)
        .await?;
    if gone.rows_affected() != 1 {
        return Err(Error::NotFound);
    }
    Ok(Json(json!({"done": true})))
}

async fn remove_person(
    State(app): State<App>,
    me: SignedIn,
    Path((id, person)): Path<(u64, u64)>,
) -> Result<Json<Value>> {
    own(&app, me.user.id, id).await?;
    let gone = sqlx::query("DELETE FROM ride_participants WHERE id = ? AND ride_id = ?")
        .bind(person)
        .bind(id)
        .execute(&app.db)
        .await?;
    if gone.rows_affected() != 1 {
        return Err(Error::NotFound);
    }
    Ok(Json(json!({"done": true})))
}

// ---- guests, without an account ----

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Length {
    Long,
    Short,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Visit {
    token: String,
    #[serde(default)]
    secret: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Joining {
    token: String,
    name: String,
    length: Length,
    at_m: u32,
    /// Made by the device and kept there before it asks, so that asking again is the same join.
    #[serde(default)]
    secret: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Changing {
    token: String,
    secret: String,
    length: Length,
    at_m: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Leaving {
    token: String,
    secret: String,
}

/// The number of whoever holds this secret, in this ride only.
async fn person_of(app: &App, ride: u64, secret: &str) -> Result<Option<u64>> {
    Ok(
        sqlx::query_scalar(
            "SELECT id FROM ride_participants WHERE ride_id = ? AND secret_hash = ?",
        )
        .bind(ride)
        .bind(digest(secret))
        .fetch_optional(&app.db)
        .await?,
    )
}

async fn open(
    State(app): State<App>,
    caller: Caller,
    Input(visit): Input<Visit>,
) -> Result<Json<Value>> {
    let key = format!("ride open {}", caller.network);
    brake::count(&app.db, &key, OPENS_PER_HOUR, 60).await?;
    let ride = by_token(&app, &visit.token).await?;
    let you = match &visit.secret {
        Some(secret) => person_of(&app, ride.id, secret).await?,
        None => None,
    };
    Ok(Json(ride.view(&app, you).await?))
}

async fn join(
    State(app): State<App>,
    caller: Caller,
    Input(joining): Input<Joining>,
) -> Result<Json<Value>> {
    brake::count(
        &app.db,
        &format!("ride join {}", caller.network),
        JOINS_PER_HOUR,
        60,
    )
    .await?;
    let ride = by_token(&app, &joining.token).await?;
    let name = joining
        .name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(drawing::is_unseen) {
        return Err(Error::Field(
            "name",
            "Gib deinen Namen mit höchstens 40 Zeichen ein.".into(),
        ));
    }
    let is_short = ride.check_place(joining.length, joining.at_m)?;
    let mine = match joining.secret {
        Some(own) if own.len() == 64 && own.bytes().all(|b| b.is_ascii_hexdigit()) => own,
        Some(_) => return invalid("Da fehlt etwas oder ist falsch ausgefüllt."),
        None => secret(),
    };
    // Sent again because the answer got lost: that is no further person.
    if person_of(&app, ride.id, &mine).await?.is_none() {
        let key = format!("ride joins {}", ride.id);
        brake::count(&app.db, &key, JOINS_PER_RIDE_AND_DAY, 24 * 60).await?;
    }
    let mut tx = app.db.begin().await?;
    // One after the other, so that nobody gets past the limit.
    sqlx::query("SELECT id FROM rides WHERE id = ? FOR UPDATE")
        .bind(ride.id)
        .execute(&mut *tx)
        .await?;
    let before: Option<u64> = sqlx::query_scalar(
        "SELECT id FROM ride_participants WHERE ride_id = ? AND secret_hash = ?",
    )
    .bind(ride.id)
    .bind(digest(&mine))
    .fetch_optional(&mut *tx)
    .await?;
    let id = if let Some(id) = before {
        sqlx::query("UPDATE ride_participants SET name = ?, is_short = ?, at_m = ? WHERE id = ?")
            .bind(name)
            .bind(is_short)
            .bind(joining.at_m)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        id
    } else {
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM ride_participants WHERE ride_id = ?")
                .bind(ride.id)
                .fetch_one(&mut *tx)
                .await?;
        if count + 1 >= MAX_PEOPLE {
            return invalid("Diese Verabredung ist voll.");
        }
        sqlx::query(
            "INSERT INTO ride_participants (ride_id, name, secret_hash, is_short, at_m, created_at) \
             VALUES (?, ?, ?, ?, ?, UTC_TIMESTAMP())",
        )
        .bind(ride.id)
        .bind(name)
        .bind(digest(&mine))
        .bind(is_short)
        .bind(joining.at_m)
        .execute(&mut *tx)
        .await?
        .last_insert_id()
    };
    tx.commit().await?;
    // The answer carries the ride as it now is, so the device needs no second request to show it.
    let mut answer = ride.view(&app, Some(id)).await?;
    answer["id"] = id.into();
    answer["secret"] = mine.into();
    Ok(Json(answer))
}

async fn change(
    State(app): State<App>,
    caller: Caller,
    Input(changing): Input<Changing>,
) -> Result<Json<Value>> {
    brake::count(
        &app.db,
        &format!("ride change {}", caller.network),
        CHANGES_PER_HOUR,
        60,
    )
    .await?;
    let ride = by_token(&app, &changing.token).await?;
    let id = person_of(&app, ride.id, &changing.secret)
        .await?
        .ok_or(Error::NotFound)?;
    let is_short = ride.check_place(changing.length, changing.at_m)?;
    sqlx::query("UPDATE ride_participants SET is_short = ?, at_m = ? WHERE id = ?")
        .bind(is_short)
        .bind(changing.at_m)
        .bind(id)
        .execute(&app.db)
        .await?;
    Ok(Json(ride.view(&app, Some(id)).await?))
}

async fn leave(
    State(app): State<App>,
    caller: Caller,
    Input(leaving): Input<Leaving>,
) -> Result<Json<Value>> {
    let key = format!("ride leave {}", caller.network);
    brake::count(&app.db, &key, CHANGES_PER_HOUR, 60).await?;
    let ride = by_token(&app, &leaving.token).await?;
    let gone = sqlx::query("DELETE FROM ride_participants WHERE ride_id = ? AND secret_hash = ?")
        .bind(ride.id)
        .bind(digest(&leaving.secret))
        .execute(&app.db)
        .await?;
    if gone.rows_affected() != 1 {
        return Err(Error::NotFound);
    }
    Ok(Json(json!({"done": true})))
}

pub fn routes() -> Router<App> {
    Router::new()
        .route("/rides", get(show_all).post(add))
        .route("/rides/{id}", get(show).delete(remove))
        .route("/rides/{id}/link", post(renew))
        .route("/rides/{id}/participants/{person}", delete(remove_person))
        .route("/ride/open", post(open))
        .route("/ride/join", post(join))
        .route("/ride/change", post(change))
        .route("/ride/leave", post(leave))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_course_has_more_places_than_a_map_shows() {
        let long: Vec<Place> = (0..100_000)
            .map(|i| (10.0 + f64::from(i) * 0.000_2, 51.0))
            .collect();
        let kept = thinned(&long);
        assert!(kept.len() <= MOST_PLACES as usize + 1, "{}", kept.len());
    }
}
