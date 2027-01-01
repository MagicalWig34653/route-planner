//! Routes planned here instead of in the browser, for assistants: the same engine and the same road network.

use crate::brake;
use crate::drawing::{Bike, Coordinate, Leg, LegKind, Line, Plan, Point, distance};
use crate::error::{Error, Result, invalid};
use crate::heights;
use crate::mapfiles::{Found, MapFiles};
use crate::routes::{self, Save};
use crate::sessions::SignedIn;
use crate::web::{App, Input};
use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use brouter_mapaccess::error::MapAccessError;
use brouter_mapaccess::source::segment_base_name;
use router_wasm::engine::{self, Preferences};
use router_wasm::source::{RangeFetcher, RangeSource};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::runtime::Handle;
use tokio::sync::{Semaphore, SemaphorePermit};
use uuid::Uuid;

const MAX_POINTS: usize = 50;
/// Straight, between two points: the search grows with the square of it.
const MAX_LEG_KM: f64 = 100.0;
const MAX_TOTAL_KM: f64 = 500.0;
const PER_HOUR: i64 = 300;
/// For the whole route; assistants do not wait much longer.
const TIME: Duration = Duration::from_secs(50);
/// The search takes a whole core and a lot of memory.
static AT_ONCE: Semaphore = Semaphore::const_new(2);
const WAIT: Duration = Duration::from_secs(20);

const LATER: &str = "Gerade wird schon viel geplant. Versuche es gleich noch einmal.";

/// One search per person, so that nobody keeps the others waiting.
static BUSY: Mutex<BTreeSet<u64>> = Mutex::new(BTreeSet::new());

pub(crate) struct Turn {
    user_id: u64,
    _permit: Option<SemaphorePermit<'static>>,
}

impl Turn {
    pub(crate) async fn take(user_id: u64) -> Result<Self> {
        let mut turn = Self::person(user_id)?;
        turn.queue().await?;
        Ok(turn)
    }

    /// Only the person's own turn, for what has to wait for something else before it computes.
    pub(crate) fn person(user_id: u64) -> Result<Self> {
        if !BUSY.lock().expect("no panics while locked").insert(user_id) {
            return Err(Error::Unavailable(LATER.into()));
        }
        Ok(Self {
            user_id,
            _permit: None,
        })
    }

    /// Waits for one of the places to compute in.
    pub(crate) async fn queue(&mut self) -> Result<()> {
        let permit = tokio::time::timeout(WAIT, AT_ONCE.acquire()).await;
        let permit = permit.map_err(|_| Error::Unavailable(LATER.into()))?;
        self._permit = Some(permit.expect("never closed"));
        Ok(())
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        BUSY.lock()
            .expect("no panics while locked")
            .remove(&self.user_id);
    }
}

#[derive(Deserialize)]
struct Stop {
    lon: f64,
    lat: f64,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
pub struct Wish {
    name: String,
    bike: Bike,
    points: Vec<Stop>,
    #[serde(default)]
    closed: bool,
    #[serde(default = "yes")]
    avoid_big_roads: bool,
    #[serde(default)]
    folder_id: Option<u64>,
}

fn yes() -> bool {
    true
}

/// Reads the road network from wherever the map files are kept.
struct Roads {
    files: MapFiles,
    runtime: Handle,
    /// One route sees one edition of a file, also when it is replaced meanwhile.
    found: Mutex<HashMap<String, Option<Found>>>,
}

fn file(name: &str) -> String {
    format!("roads/{name}.rd5")
}

impl Roads {
    fn find(&self, name: &str) -> Option<Found> {
        let mut found = self.found.lock().expect("no panics while locked");
        found
            .entry(name.to_owned())
            .or_insert_with(|| self.runtime.block_on(self.files.find(&file(name))).ok())
            .clone()
    }
}

impl RangeFetcher for Roads {
    fn size(&self, name: &str) -> Option<u64> {
        self.find(name).map(|f| f.meta.size)
    }

    fn read(
        &self,
        name: &str,
        offset: u64,
        buf: &mut [u8],
    ) -> brouter_mapaccess::error::Result<()> {
        let failed = |detail: &str| MapAccessError::CorruptFile {
            file: name.to_owned(),
            detail: detail.to_owned(),
        };
        let end = offset + buf.len() as u64;
        let found = self
            .find(name)
            .filter(|f| end <= f.meta.size)
            .ok_or_else(|| failed("not there"))?;
        let bytes = self
            .runtime
            .block_on(self.files.read(&file(name), &found, offset, end))
            .map_err(|e| failed(&format!("{e:?}")))?;
        buf.copy_from_slice(&bytes);
        Ok(())
    }
}

/// The road network as the engine reads it.
pub(crate) fn roads(app: &App) -> Arc<RangeSource> {
    Arc::new(RangeSource::new(Arc::new(Roads {
        files: app.files.clone(),
        runtime: Handle::current(),
        found: Mutex::default(),
    })))
}

/// The ways from each stop to the next one.
async fn ways(
    app: &App,
    user_id: u64,
    stops: Vec<(f64, f64)>,
    bike: Bike,
    avoid_big_roads: bool,
) -> Result<Vec<Line>> {
    if stops
        .iter()
        .any(|p| p.0.abs() >= 180.0 || p.1.abs() >= 85.0)
    {
        return invalid("Die Punkte brauchen lon und lat in Grad.");
    }
    let lengths = stops.windows(2).map(|p| distance(p[0], p[1]) / 1000.0);
    if lengths.clone().any(|km| km > MAX_LEG_KM) || lengths.sum::<f64>() > MAX_TOTAL_KM {
        return invalid(
            "Das ist zu weit. Zwischen zwei Punkten dürfen höchstens 100 km Luftlinie liegen, insgesamt 500 km. \
             Setze Punkte dazwischen oder teile die Route.",
        );
    }
    for p in &stops {
        let square = segment_base_name(p.0.floor() as i32 + 180, p.1.floor() as i32 + 90);
        match app.files.find(&file(&square)).await {
            Err(Error::NotFound) => {
                return invalid("Für diese Gegend gibt es hier noch keine Karte.");
            }
            other => other?,
        };
    }
    brake::count(&app.db, &format!("plan {user_id}"), PER_HOUR, 60).await?;
    let turn = Turn::take(user_id).await?;

    let source = roads(app);
    let preferences = Preferences {
        bike: match bike {
            Bike::Road => engine::Bike::Road,
            Bike::Gravel => engine::Bike::Gravel,
        },
        avoid_big_roads,
        paved_only: false,
    };
    let begin = Instant::now();
    let waiting = Arc::new(());
    let someone = Arc::downgrade(&waiting);
    // The engine stops when its clock says so. Ours jumps ahead when the time is over or nobody waits any more.
    let clock: engine::Clock = Arc::new(move || {
        let spent = begin.elapsed();
        let is_over = spent > TIME || someone.strong_count() == 0;
        spent.as_millis() as u64 + if is_over { 1 << 40 } else { 0 }
    });
    let search = move || {
        let _turn = turn;
        stops
            .windows(2)
            .map(|pair| engine::route(source.clone(), pair, preferences, Some(clock.clone())))
            .collect::<std::result::Result<Vec<Value>, String>>()
    };
    let answers = tokio::task::spawn_blocking(search)
        .await
        .map_err(|e| Error::Internal(format!("planning: {e}")))?;
    drop(waiting);
    let answers = answers.or_else(|e| {
        tracing::info!("no route: {e}");
        if begin.elapsed() > TIME {
            return invalid("Das hat zu lange gedauert. Setze mehr Punkte dazwischen.");
        }
        invalid(
            "Zwischen diesen Punkten gibt es keinen Weg fürs Rad. Setze sie näher an eine Straße.",
        )
    })?;
    answers
        .into_iter()
        .map(|mut answer| {
            Ok(Line {
                coordinates: serde_json::from_value(answer["coordinates"].take())?,
                sections: serde_json::from_value(answer["sections"].take())?,
                verbatim: None,
            })
        })
        .collect()
}

/// Plans the route and saves it; returns its number.
pub async fn plan(app: &App, user_id: u64, wish: &Value) -> Result<u64> {
    let Ok(wish) = serde_json::from_value::<Wish>(wish.clone()) else {
        return invalid(
            "Es fehlt etwas: ein Name, das Rad (road oder gravel) und mindestens zwei Punkte mit lon und lat.",
        );
    };
    let mut stops: Vec<(f64, f64)> = wish.points.iter().map(|p| (p.lon, p.lat)).collect();
    if !(2..=MAX_POINTS).contains(&stops.len()) {
        return invalid("Eine Route braucht 2 bis 50 Punkte.");
    }
    let named = |at| Point {
        id: Uuid::new_v4().to_string(),
        at,
        stop: None,
    };
    let points = stops.iter().copied().map(named).collect();
    if wish.closed {
        stops.push(stops[0]);
    }
    let found = ways(app, user_id, stops, wish.bike, wish.avoid_big_roads).await?;
    let mut course: Vec<Coordinate> = found.iter().flat_map(|l| l.coordinates.clone()).collect();
    course.dedup_by_key(|c| (c.0, c.1));
    let climb_m = heights::climbing(&app.files, &course).await?;
    let lines: Vec<(String, Line)> = found
        .into_iter()
        .map(|line| (Uuid::new_v4().to_string(), line))
        .collect();
    let save = Save {
        plan: Plan {
            name: wish.name,
            bike: wish.bike,
            avoid_big_roads: wish.avoid_big_roads,
            points,
            legs: lines
                .iter()
                .map(|(id, _)| Leg {
                    id: id.clone(),
                    kind: LegKind::Routed,
                    held: false,
                })
                .collect(),
            closed: wish.closed,
            original: None,
        },
        lines,
        climb_m,
        places: wish.points.into_iter().filter_map(|p| p.name).collect(),
        folder_id: Some(wish.folder_id),
        version: None,
    };
    routes::create(app, user_id, save).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stretch {
    from: (f64, f64),
    to: (f64, f64),
    bike: Bike,
    avoid_big_roads: bool,
}

/// Long stretches take a phone too long; for people with an account they are planned here.
async fn long_leg(
    State(app): State<App>,
    me: SignedIn,
    Input(leg): Input<Stretch>,
) -> Result<Json<Line>> {
    let stops = vec![leg.from, leg.to];
    let found = ways(&app, me.user.id, stops, leg.bike, leg.avoid_big_roads).await?;
    found
        .into_iter()
        .next()
        .map(Json)
        .ok_or_else(|| Error::Internal("no leg".into()))
}

pub fn routes() -> Router<App> {
    Router::new().route("/legs", post(long_leg))
}
