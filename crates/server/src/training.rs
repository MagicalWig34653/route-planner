//! The training calendar of a person: workouts on days, and templates, which are workouts without a day. Everybody
//! plans for themselves; the app and assistants use the same functions.

use crate::error::{Error, Result, invalid};
use crate::routes::{self, Summary, given, lock_account};
use crate::sessions::SignedIn;
use crate::web::{App, Input};
use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use jiff::{ToSpan, civil::Date};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{MySqlConnection, MySqlPool, QueryBuilder};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

const MAX_WORKOUTS: i64 = 5_000;
const MAX_TEMPLATES: i64 = 200;
const MAX_PARTS: usize = 50;
const MAX_STEPS_REPEATED: usize = 10;
const MAX_TIMES: u32 = 50;
const MAX_SECONDS: u32 = 24 * 3600;
const MAX_NAME: usize = 100;
const MAX_STEP_NAME: usize = 60;
const MAX_NOTES: usize = 2000;
/// Days looked at in one request; a month in its weeks has 42.
const MAX_DAYS: i32 = 100;
const MAX_COPIES: usize = 60;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/training", get(show_plan))
        .route("/training/templates", get(show_templates))
        .route("/training/workouts", post(add).delete(remove))
        .route("/training/workouts/{id}", get(show).patch(change))
        .route("/training/workouts/{id}/copy", post(copy))
        .route("/training/weeks/copy", post(copy_week))
}

// ---- what a workout consists of ----

/// So long in this zone, from 1 (very easy) to 5 (hard).
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Step {
    #[serde(default)]
    name: String,
    seconds: u32,
    zone: u8,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(untagged, deny_unknown_fields)]
pub enum Part {
    Repeat { times: u32, steps: Vec<Step> },
    Once(Step),
}

impl Part {
    fn steps(&self) -> (u32, &[Step]) {
        match self {
            Part::Repeat { times, steps } => (*times, steps),
            Part::Once(step) => (1, std::slice::from_ref(step)),
        }
    }

    /// The sum over all steps of what `of` counts.
    fn sum(&self, of: impl Fn(&Step) -> u64) -> u64 {
        let (times, steps) = self.steps();
        u64::from(times) * steps.iter().map(of).sum::<u64>()
    }
}

fn seconds(parts: &[Part]) -> u64 {
    parts.iter().map(|p| p.sum(|s| s.seconds.into())).sum()
}

/// Minutes times zone: easy to work out by hand, and the same with heart rate or power.
fn load(parts: &[Part]) -> u64 {
    let sum: u64 = parts
        .iter()
        .map(|p| p.sum(|s| u64::from(s.seconds) * u64::from(s.zone)))
        .sum();
    (sum + 30) / 60
}

fn check_steps(parts: &mut [Part]) -> Result<()> {
    if parts.len() > MAX_PARTS {
        return invalid(
            "Mehr als 50 Schritte gehen nicht. Fasse gleiche zu einer Wiederholung zusammen.",
        );
    }
    for part in parts.iter_mut() {
        let steps = match part {
            Part::Once(step) => std::slice::from_mut(step),
            Part::Repeat { times, steps } => {
                if !(2..=MAX_TIMES).contains(times) {
                    return invalid("Wiederhole Schritte 2- bis 50-mal.");
                }
                if steps.is_empty() || steps.len() > MAX_STEPS_REPEATED {
                    return invalid("Eine Wiederholung braucht 1 bis 10 Schritte.");
                }
                steps
            }
        };
        for step in steps {
            step.name = one_line(&step.name);
            if step.name.chars().count() > MAX_STEP_NAME {
                return invalid("Der Name eines Schritts darf höchstens 60 Zeichen haben.");
            }
            if !(1..=5).contains(&step.zone) {
                return invalid("Wähle für jeden Schritt einen Bereich von 1 bis 5.");
            }
            if step.seconds == 0 || step.seconds > MAX_SECONDS {
                return invalid("Gib für jeden Schritt an, wie lange er dauert.");
            }
        }
    }
    if seconds(parts) > MAX_SECONDS.into() {
        return invalid("Ein Training darf höchstens 24 Stunden dauern.");
    }
    Ok(())
}

fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn check_name(text: &str) -> Result<String> {
    let name = one_line(text);
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(Error::Field(
            "name",
            "Gib dem Training einen Namen mit höchstens 100 Zeichen.".into(),
        ));
    }
    Ok(name)
}

fn check_notes(text: &str) -> Result<String> {
    let notes: String = text
        .trim()
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect();
    if notes.chars().count() > MAX_NOTES {
        return Err(Error::Field(
            "notes",
            "Die Notiz darf höchstens 2.000 Zeichen haben.".into(),
        ));
    }
    Ok(notes)
}

fn needs_content(steps: &[Part], route: Option<u64>) -> Result<()> {
    if steps.is_empty() && route.is_none() {
        return invalid("Füge mindestens einen Schritt hinzu oder hänge eine Route an.");
    }
    Ok(())
}

fn date(text: &str) -> Result<Date> {
    text.parse::<Date>()
        .ok()
        .filter(|d| text.len() == 10 && (2020..=2100).contains(&d.year()))
        .ok_or_else(|| {
            Error::Field(
                "day",
                "Wähle einen Tag. Es gehen Tage von 2020 bis 2100, zum Beispiel 2027-01-04.".into(),
            )
        })
}

// ---- reading ----

#[derive(sqlx::FromRow)]
struct Row {
    id: u64,
    day: Option<String>,
    name: String,
    notes: String,
    steps: String,
    route_id: Option<u64>,
    version: u32,
}

const ROW: &str = "SELECT id, DATE_FORMAT(day, '%Y-%m-%d') AS day, name, notes, steps, route_id, version FROM workouts \
    WHERE user_id = ? AND ";

#[derive(Serialize)]
pub struct Workout {
    id: u64,
    /// None: a template
    day: Option<String>,
    name: String,
    notes: String,
    steps: Vec<Part>,
    /// By the steps, or without any by the route.
    minutes: Option<u64>,
    load: Option<u64>,
    /// Only as long as the person can open it.
    route: Option<Summary>,
    version: u32,
}

async fn complete(db: &MySqlPool, user_id: u64, rows: Vec<Row>) -> Result<Vec<Workout>> {
    let ids: HashSet<u64> = rows.iter().filter_map(|r| r.route_id).collect();
    let known: HashMap<u64, Summary> = routes::some(db, user_id, &ids)
        .await?
        .into_iter()
        .map(|r| (r.id, r))
        .collect();
    rows.into_iter()
        .map(|r| {
            let steps: Vec<Part> = serde_json::from_str(&r.steps)?;
            let route = r.route_id.and_then(|id| known.get(&id)).cloned();
            let (minutes, load) = if steps.is_empty() {
                (route.as_ref().and_then(|r| r.minutes).map(u64::from), None)
            } else {
                (Some((seconds(&steps) + 30) / 60), Some(load(&steps)))
            };
            Ok(Workout {
                id: r.id,
                day: r.day,
                name: r.name,
                notes: r.notes,
                steps,
                minutes,
                load,
                route,
                version: r.version,
            })
        })
        .collect()
}

pub async fn plan(db: &MySqlPool, user_id: u64, from: &str, to: &str) -> Result<Vec<Workout>> {
    let (from, to) = (date(from)?, date(to)?);
    let days = from.until(to).map_or(-1, |s| s.get_days());
    if !(0..MAX_DAYS).contains(&days) {
        return invalid("Wähle höchstens 100 Tage, den ersten zuerst.");
    }
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{ROW} day BETWEEN ? AND ? ORDER BY day, id"
    )))
    .bind(user_id)
    .bind(from.to_string())
    .bind(to.to_string())
    .fetch_all(db)
    .await?;
    complete(db, user_id, rows).await
}

/// Everything there is, for taking along: the plan first, then the templates.
async fn all(db: &MySqlPool, user_id: u64) -> Result<Vec<Workout>> {
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{ROW} TRUE ORDER BY day IS NULL, day, id"
    )))
    .bind(user_id)
    .fetch_all(db)
    .await?;
    complete(db, user_id, rows).await
}

pub async fn templates(db: &MySqlPool, user_id: u64) -> Result<Value> {
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{ROW} day IS NULL ORDER BY name, id"
    )))
    .bind(user_id)
    .fetch_all(db)
    .await?;
    Ok(json!({"own": complete(db, user_id, rows).await?, "starters": starters()}))
}

/// A few workouts to begin with, for people who have no templates of their own yet.
fn starters() -> Vec<Value> {
    let step = |name: &str, minutes: u32, zone| Step {
        name: name.into(),
        seconds: minutes * 60,
        zone,
    };
    let once = |name, minutes, zone| Part::Once(step(name, minutes, zone));
    let (warm_up, cool_down) = (once("Einfahren", 15, 2), once("Ausfahren", 10, 1));
    let intervals = |times, work: Step, rest| {
        vec![
            warm_up.clone(),
            Part::Repeat {
                times,
                steps: vec![work, step("Erholen", rest, 1)],
            },
            cool_down.clone(),
        ]
    };
    [
        ("Ganz locker rollen", "Zum Erholen. Leichter Gang, flache Strecke.", vec![once("Rollen", 45, 1)]),
        ("Lockere Runde", "So, dass du dich dabei unterhalten kannst.", vec![once("Locker fahren", 60, 2)]),
        ("Lange ruhig", "Gleichmäßig bleiben und unterwegs essen und trinken.", vec![once("Ruhig fahren", 150, 2)]),
        ("2 × 20 Minuten mittel", "Fordernd, aber gleichmäßig.", intervals(2, step("Mittel", 20, 3), 5)),
        ("3 × 12 Minuten zügig", "Alle drei gleich schnell, lieber etwas ruhiger beginnen.", intervals(3, step("Zügig", 12, 4), 5)),
        ("5 × 4 Minuten hart", "Am besten an einem Anstieg.", intervals(5, step("Hart", 4, 5), 4)),
    ]
    .into_iter()
    .map(|(name, notes, steps)| {
        json!({"name": name, "notes": notes, "minutes": seconds(&steps) / 60, "load": load(&steps), "steps": steps})
    })
    .collect()
}

pub async fn read(db: &MySqlPool, user_id: u64, id: u64) -> Result<Workout> {
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!("{ROW} id = ?")))
        .bind(user_id)
        .bind(id)
        .fetch_all(db)
        .await?;
    complete(db, user_id, rows)
        .await?
        .pop()
        .ok_or(Error::NotFound)
}

// ---- changing ----

/// Whether so many more fit in. Requests of one account wait for each other here.
async fn make_room(
    db: &mut MySqlConnection,
    user_id: u64,
    planned: usize,
    kept: usize,
) -> Result<()> {
    lock_account(db, user_id).await?;
    let (plan, templates): (i64, i64) =
        sqlx::query_as("SELECT COUNT(day), COUNT(*) - COUNT(day) FROM workouts WHERE user_id = ?")
            .bind(user_id)
            .fetch_one(db)
            .await?;
    if planned > 0 && plan + planned as i64 > MAX_WORKOUTS {
        return invalid("Mehr als 5.000 Trainings gehen nicht. Lösche zuerst alte.");
    }
    if kept > 0 && templates + kept as i64 > MAX_TEMPLATES {
        return invalid(
            "Mehr als 200 Vorlagen gehen nicht. Lösche zuerst eine, die du nicht mehr brauchst.",
        );
    }
    Ok(())
}

/// What this request added before, when its answer did not arrive and it is sent again.
async fn added_by(
    db: &mut MySqlConnection,
    user_id: u64,
    request: Option<&str>,
) -> Result<Vec<u64>> {
    let Some(request) = request else {
        return Ok(Vec::new());
    };
    if request.is_empty() || request.len() > 64 || !request.is_ascii() {
        return invalid("Die Kennung einer Anfrage hat 1 bis 64 einfache Zeichen.");
    }
    lock_account(db, user_id).await?;
    Ok(
        sqlx::query_scalar("SELECT id FROM workouts WHERE user_id = ? AND request = ? ORDER BY id")
            .bind(user_id)
            .bind(request)
            .fetch_all(db)
            .await?,
    )
}

async fn check_route(db: &MySqlPool, user_id: u64, route: Option<u64>) -> Result<()> {
    match route {
        Some(id) => routes::version_of(db, user_id, id).await.map(|_| ()),
        None => Ok(()),
    }
}

#[derive(Deserialize)]
pub struct New {
    /// None: a template
    #[serde(default)]
    day: Option<String>,
    name: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    steps: Vec<Part>,
    #[serde(default)]
    route_id: Option<u64>,
    #[serde(default)]
    request: Option<String>,
}

/// Returns its id, and whether the same request had already added it. What it says now is not taken over then.
async fn create(db: &MySqlPool, user_id: u64, mut new: New) -> Result<(u64, bool)> {
    let day = new.day.as_deref().map(date).transpose()?;
    let (name, notes) = (check_name(&new.name)?, check_notes(&new.notes)?);
    check_steps(&mut new.steps)?;
    needs_content(&new.steps, new.route_id)?;
    check_route(db, user_id, new.route_id).await?;
    let mut tx = db.begin().await?;
    if let Some(id) = added_by(&mut tx, user_id, new.request.as_deref())
        .await?
        .pop()
    {
        return Ok((id, true));
    }
    make_room(&mut tx, user_id, day.is_some().into(), day.is_none().into()).await?;
    let id = sqlx::query(
        "INSERT INTO workouts (user_id, day, name, notes, steps, route_id, request, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, UTC_TIMESTAMP(), UTC_TIMESTAMP())",
    )
    .bind(user_id)
    .bind(day.map(|d| d.to_string()))
    .bind(name)
    .bind(notes)
    .bind(serde_json::to_string(&new.steps)?)
    .bind(new.route_id)
    .bind(new.request)
    .execute(&mut *tx)
    .await?
    .last_insert_id();
    tx.commit().await?;
    Ok((id, false))
}

/// Only what is given changes.
#[derive(Deserialize)]
pub struct Change {
    #[serde(default)]
    day: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    steps: Option<Vec<Part>>,
    #[serde(default, deserialize_with = "given")]
    route_id: Option<Option<u64>>,
    /// The state the change was made from; needed for everything but another day.
    #[serde(default)]
    version: Option<u32>,
}

/// Returns the version afterwards.
async fn update(db: &MySqlPool, user_id: u64, id: u64, change: Change) -> Result<u32> {
    let day = change.day.as_deref().map(date).transpose()?;
    let is_new_content = change.name.is_some()
        || change.notes.is_some()
        || change.steps.is_some()
        || change.route_id.is_some();
    check_route(db, user_id, change.route_id.flatten()).await?;
    let mut tx = db.begin().await?;
    let mut now: Row = sqlx::query_as(sqlx::AssertSqlSafe(format!("{ROW} id = ? FOR UPDATE")))
        .bind(user_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    if let Some(day) = day {
        if now.day.is_none() {
            return invalid(
                "Eine Vorlage hat keinen Tag. Kopiere sie auf den Tag, an dem du sie fahren willst.",
            );
        }
        sqlx::query("UPDATE workouts SET day = ? WHERE id = ?")
            .bind(day.to_string())
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    if is_new_content {
        match change.version {
            Some(v) if v == now.version => {}
            Some(_) => return Err(Error::ChangedElsewhere),
            None => {
                return invalid(
                    "Es fehlt, welchen Stand (version) du ändern willst. Lies das Training zuerst.",
                );
            }
        }
        let mut steps: Vec<Part> = match change.steps {
            Some(steps) => steps,
            None => serde_json::from_str(&now.steps)?,
        };
        check_steps(&mut steps)?;
        now.name = change.name.as_deref().map_or(Ok(now.name), check_name)?;
        now.notes = change.notes.as_deref().map_or(Ok(now.notes), check_notes)?;
        // What lost its route may still get another name.
        let had_none = now.steps == "[]" && now.route_id.is_none();
        now.route_id = change.route_id.unwrap_or(now.route_id);
        if !had_none {
            needs_content(&steps, now.route_id)?;
        }
        now.version += 1;
        sqlx::query(
            "UPDATE workouts SET name = ?, notes = ?, steps = ?, route_id = ?, version = ?, updated_at = UTC_TIMESTAMP() \
             WHERE id = ?",
        )
        .bind(now.name)
        .bind(now.notes)
        .bind(serde_json::to_string(&steps)?)
        .bind(now.route_id)
        .bind(now.version)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(now.version)
}

/// The same workout once more. None: as a template.
async fn duplicate(
    db: &mut MySqlConnection,
    user_id: u64,
    id: u64,
    day: Option<Date>,
    request: Option<&str>,
) -> Result<u64> {
    let made = sqlx::query(
        "INSERT INTO workouts (user_id, day, name, notes, steps, route_id, request, created_at, updated_at) \
         SELECT user_id, ?, name, notes, steps, route_id, ?, UTC_TIMESTAMP(), UTC_TIMESTAMP() FROM workouts \
         WHERE id = ? AND user_id = ?",
    )
    .bind(day.map(|d| d.to_string()))
    .bind(request)
    .bind(id)
    .bind(user_id)
    .execute(db)
    .await?;
    if made.rows_affected() == 1 {
        Ok(made.last_insert_id())
    } else {
        Err(Error::NotFound)
    }
}

async fn copy_to(
    db: &MySqlPool,
    user_id: u64,
    id: u64,
    days: Vec<Option<Date>>,
    request: Option<&str>,
) -> Result<Vec<u64>> {
    if days.is_empty() || days.len() > MAX_COPIES {
        return invalid("Wähle 1 bis 60 Tage, auf die das Training kopiert wird.");
    }
    let planned = days.iter().flatten().count();
    let mut tx = db.begin().await?;
    let mut made = added_by(&mut tx, user_id, request).await?;
    if !made.is_empty() {
        return Ok(made);
    }
    make_room(&mut tx, user_id, planned, days.len() - planned).await?;
    for day in days {
        made.push(duplicate(&mut tx, user_id, id, day, request).await?);
    }
    tx.commit().await?;
    Ok(made)
}

/// The seven days from `from` once more, from `to` on. What is there already stays.
async fn copy_seven_days(
    db: &MySqlPool,
    user_id: u64,
    from: Date,
    to: Date,
    request: Option<&str>,
) -> Result<Vec<u64>> {
    if from == to {
        return invalid("Wähle eine andere Woche als Ziel.");
    }
    let shift = from.until(to).map_or(0, |s| s.get_days());
    let after = |day: Date, days: i32| {
        day.checked_add(days.days())
            .map_err(|e| Error::Internal(format!("training: {e}")))
    };
    let mut tx = db.begin().await?;
    let mut made = added_by(&mut tx, user_id, request).await?;
    if !made.is_empty() {
        return Ok(made);
    }
    lock_account(&mut tx, user_id).await?;
    let found: Vec<(u64, String)> = sqlx::query_as(
        "SELECT id, DATE_FORMAT(day, '%Y-%m-%d') FROM workouts WHERE user_id = ? AND day BETWEEN ? AND ? ORDER BY day, id",
    )
    .bind(user_id)
    .bind(from.to_string())
    .bind(after(from, 6)?.to_string())
    .fetch_all(&mut *tx)
    .await?;
    if found.is_empty() {
        return invalid("In dieser Woche ist nichts geplant.");
    }
    make_room(&mut tx, user_id, found.len(), 0).await?;
    for (id, day) in found {
        made.push(
            duplicate(
                &mut tx,
                user_id,
                id,
                Some(after(date(&day)?, shift)?),
                request,
            )
            .await?,
        );
    }
    tx.commit().await?;
    Ok(made)
}

/// All of them, or none if one is not there.
async fn delete(db: &MySqlPool, user_id: u64, ids: &[u64]) -> Result<()> {
    let ids: HashSet<u64> = ids.iter().copied().collect();
    if ids.is_empty() || ids.len() as i64 > MAX_WORKOUTS {
        return invalid("Wähle zuerst Trainings aus.");
    }
    let mut tx = db.begin().await?;
    let mut q = QueryBuilder::new("DELETE FROM workouts WHERE user_id = ");
    q.push_bind(user_id);
    routes::among(&mut q, &ids.iter().copied().collect::<Vec<_>>());
    let gone = q.build().execute(&mut *tx).await?.rows_affected();
    if gone != ids.len() as u64 {
        return Err(Error::NotFound);
    }
    tx.commit().await?;
    Ok(())
}

// ---- for assistants and for taking along ----

/// The same without what only pictures need.
pub fn without_pictures(mut plan: Value) -> Value {
    for list in plan
        .as_object_mut()
        .into_iter()
        .flat_map(|p| p.values_mut())
    {
        for workout in list.as_array_mut().into_iter().flatten() {
            if let Some(route) = workout.get_mut("route").and_then(Value::as_object_mut) {
                for field in ["outline", "picture", "version"] {
                    route.remove(field);
                }
            }
        }
    }
    plan
}

fn length(seconds: u32) -> String {
    [
        (seconds / 3600, "Std"),
        (seconds / 60 % 60, "Min"),
        (seconds % 60, "Sek"),
    ]
    .iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, unit)| format!("{n} {unit}"))
    .collect::<Vec<_>>()
    .join(" ")
}

/// Plan and templates as a text people can read, if there are any.
pub async fn as_text(db: &MySqlPool, user_id: u64) -> Result<Option<String>> {
    let workouts = all(db, user_id).await?;
    if workouts.is_empty() {
        return Ok(None);
    }
    let mut text = String::from("Dein Training\r\n");
    let mut line = |indent: &str, content: std::fmt::Arguments| {
        let _ = write!(text, "{indent}{content}\r\n");
    };
    for w in workouts {
        let day = match &w.day {
            Some(day) => date(day)?.strftime("%d.%m.%Y").to_string(),
            None => "Vorlage".into(),
        };
        line("\r\n", format_args!("{day}: {}", w.name));
        for part in &w.steps {
            let (times, steps) = part.steps();
            let indent = if times > 1 { "    " } else { "  " };
            if times > 1 {
                line("  ", format_args!("{times}-mal:"));
            }
            for s in steps {
                let name = if s.name.is_empty() {
                    "Schritt"
                } else {
                    &s.name
                };
                line(
                    indent,
                    format_args!("{name}: {}, Bereich {}", length(s.seconds), s.zone),
                );
            }
        }
        if let Some(route) = &w.route {
            line("  ", format_args!("Route: {}", route.name));
        }
        for note in w.notes.lines() {
            line("  ", format_args!("{note}"));
        }
    }
    Ok(Some(text))
}

// ---- requests of the app ----

#[derive(Deserialize)]
struct Days {
    from: String,
    to: String,
}

async fn show_plan(
    State(app): State<App>,
    me: SignedIn,
    days: std::result::Result<Query<Days>, QueryRejection>,
) -> Result<Json<Value>> {
    let Ok(Query(days)) = days else {
        return invalid("Wähle den ersten und den letzten Tag.");
    };
    let workouts = plan(&app.db, me.user.id, &days.from, &days.to).await?;
    Ok(Json(json!({"workouts": workouts})))
}

async fn show_templates(State(app): State<App>, me: SignedIn) -> Result<Json<Value>> {
    Ok(Json(templates(&app.db, me.user.id).await?))
}

async fn show(State(app): State<App>, me: SignedIn, Path(id): Path<u64>) -> Result<Json<Workout>> {
    Ok(Json(read(&app.db, me.user.id, id).await?))
}

async fn add(State(app): State<App>, me: SignedIn, Input(new): Input<New>) -> Result<Json<Value>> {
    let (id, again) = create(&app.db, me.user.id, new).await?;
    let version = (!again).then_some(1);
    Ok(Json(json!({"id": id, "version": version, "again": again})))
}

async fn change(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
    Input(change): Input<Change>,
) -> Result<Json<Value>> {
    let version = update(&app.db, me.user.id, id, change).await?;
    Ok(Json(json!({"id": id, "version": version})))
}

#[derive(Deserialize)]
struct Copies {
    #[serde(default)]
    days: Vec<String>,
    /// Also, or only, as a template.
    #[serde(default)]
    template: bool,
    #[serde(default)]
    request: Option<String>,
}

async fn copy(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
    Input(copies): Input<Copies>,
) -> Result<Json<Value>> {
    let mut days = copies
        .days
        .iter()
        .map(|d| date(d).map(Some))
        .collect::<Result<Vec<_>>>()?;
    if copies.template {
        days.push(None);
    }
    let ids = copy_to(&app.db, me.user.id, id, days, copies.request.as_deref()).await?;
    Ok(Json(json!({"ids": ids})))
}

#[derive(Deserialize)]
struct WeekCopy {
    from: String,
    to: String,
    #[serde(default)]
    request: Option<String>,
}

async fn copy_week(
    State(app): State<App>,
    me: SignedIn,
    Input(copy): Input<WeekCopy>,
) -> Result<Json<Value>> {
    let (from, to) = (date(&copy.from)?, date(&copy.to)?);
    let ids = copy_seven_days(&app.db, me.user.id, from, to, copy.request.as_deref()).await?;
    Ok(Json(json!({"ids": ids})))
}

#[derive(Deserialize)]
struct Chosen {
    ids: Vec<u64>,
}

async fn remove(
    State(app): State<App>,
    me: SignedIn,
    Input(chosen): Input<Chosen>,
) -> Result<Json<Value>> {
    delete(&app.db, me.user.id, &chosen.ids).await?;
    Ok(Json(json!({"done": true})))
}
