//! "Find a round": loops from a start that fit a time or a length, with the bike somebody rides. Every figure comes
//! from the same engine, road network and heights as planning by hand, and a fixed check throws out what cannot be
//! ridden like that. The app and assistants ask here; the built-in AI only fills in the question.

use crate::brake;
use crate::drawing::{
    Bike, Coordinate, Drawing, Leg, LegKind, Line, MAX_HOURS, MAX_NAME, Plan, Point, PointStop,
    Surface, distance, is_unseen,
};
use crate::error::{Error, Result, invalid};
use crate::heights;
use crate::mapfiles::MapFiles;
use crate::planning::{self, Turn};
use crate::sessions::SignedIn;
use crate::web::{App, Input};
use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use brouter_mapaccess::source::segment_base_name;
use flate2::read::GzDecoder;
use router_wasm::engine::{self, Preferences};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;
use std::io::Read;
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

const PER_HOUR: i64 = 60;
/// For one question; after that whatever was found counts.
const TIME: Duration = Duration::from_secs(45);
const WANTED: usize = 3;
/// How far from the wished time or length a round may be.
const TOLERANCE: f64 = 0.15;
/// Gravel and ways nobody described, both unsuitable for a road bike. A few metres at a corner or a crossing do not
/// make a round unfit.
const UNSUITABLE_M: f64 = 100.0;
/// Cobbles and bad asphalt: the streets of an old town at the start and on the way are fine, more is not.
const ROUGH_M: f64 = 500.0;
const ROUGH_SHARE: f64 = 0.03;
/// Share of the way that may run where the round already was: in and out of the own town has to fit.
const DOUBLED: f64 = 0.15;
/// How close a round has to pass a stop.
const AT_STOP_M: f64 = 100.0;
const AT_PASS_M: f64 = 150.0;
/// A triangle of straight lines has a length of 5.2 radii; ways are about a third longer.
const PER_RADIUS: f64 = 6.8;
const PLACE_ZOOM: u32 = 8;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum StopKind {
    Cafe,
    Ice,
    Water,
}

impl StopKind {
    pub fn word(self) -> &'static str {
        match self {
            Self::Cafe => "Café",
            Self::Ice => "Eis",
            Self::Water => "Trinkwasser",
        }
    }

    fn tag(self) -> &'static str {
        match self {
            Self::Cafe => "cafe",
            Self::Ice => "ice",
            Self::Water => "water",
        }
    }
}

/// What is looked for.
#[derive(Deserialize, Clone)]
pub struct Question {
    /// (lon, lat)
    pub start: (f64, f64),
    pub bike: Bike,
    #[serde(default = "yes")]
    pub avoid_big_roads: bool,
    /// Riding time without breaks; or a length in `km`.
    #[serde(default)]
    pub minutes: Option<u32>,
    #[serde(default)]
    pub km: Option<f64>,
    #[serde(default)]
    pub stop: Option<StopKind>,
    /// Names of places the round should go through.
    #[serde(default)]
    pub via: Vec<String>,
    /// Degrees from north: which way the round goes out. For a variant of a round that was shown.
    #[serde(default)]
    pub bearing: Option<f64>,
    /// The start is only the middle of the map, chosen by nobody: the round may begin in the village next to it.
    #[serde(default)]
    pub loose_start: bool,
}

/// How far a start nobody chose may move to get onto a street.
const LOOSE_M: f64 = 5_000.0;
const LOOSE_TRIES: usize = 5;
/// For each village tried; the whole question keeps its own limit.
const LOOSE_TIME: Duration = Duration::from_secs(20);

fn yes() -> bool {
    true
}

/// The middles of the nearest towns and villages, nearest first; the point itself where there is none near.
pub(crate) async fn settle(files: &MapFiles, start: (f64, f64)) -> Result<Vec<(f64, f64)>> {
    let around = places_around(files, start, LOOSE_M).await?;
    let mut near: Vec<(f64, (f64, f64))> = around
        .iter()
        .filter(|p| p.0 == "town")
        .map(|p| (distance(start, p.at()), p.at()))
        .filter(|(away, _)| *away <= LOOSE_M)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(LOOSE_TRIES);
    Ok(match near.is_empty() {
        true => vec![start],
        false => near.into_iter().map(|(_, at)| at).collect(),
    })
}

/// The search for a question. A start nobody chose may be any of the villages around: not every one has a way out
/// that suits the bike.
pub(crate) async fn look(app: &App, question: &Question) -> Result<Vec<Round>> {
    let until = Instant::now() + TIME;
    if !question.loose_start {
        return search(app, question, until).await;
    }
    let mut tried = question.clone();
    let mut failed = None;
    for start in settle(&app.files, question.start).await? {
        tried.start = start;
        match search(app, &tried, until.min(Instant::now() + LOOSE_TIME)).await {
            Err(Error::Invalid(why)) => failed = Some(Error::Invalid(why)),
            other => return other,
        }
        if Instant::now() >= until {
            break;
        }
    }
    Err(failed.expect("there is always one start to try"))
}

impl Question {
    pub(crate) fn check(&self) -> Result<()> {
        let (lon, lat) = self.start;
        if !(lon.abs() < 180.0 && lat.abs() < 85.0) {
            return invalid("Der Start braucht lon und lat in Grad.");
        }
        match (self.minutes, self.km) {
            (Some(30..=480), None) => {}
            (None, Some(km)) if (10.0..=200.0).contains(&km) => {}
            _ => {
                return invalid(
                    "Sag, wie lang die Runde sein soll: 30 Minuten bis 8 Stunden oder 10 bis 200 km.",
                );
            }
        }
        if self.via.len() > 3 || self.bearing.is_some_and(|b| !b.is_finite()) {
            return invalid("Das sind zu viele Wünsche auf einmal.");
        }
        Ok(())
    }

    /// The length the search starts with, in metres.
    fn first_length(&self) -> f64 {
        let speed = match self.bike {
            Bike::Road => 24.0,
            Bike::Gravel => 20.0,
        };
        self.km
            .unwrap_or_else(|| f64::from(self.minutes.unwrap_or(0)) / 60.0 * speed)
            * 1000.0
    }
}

/// (kind, name, lon, lat, opening hours), as tools/search/build_stops.py writes them.
#[derive(Deserialize, Clone, Debug)]
pub struct Place(
    pub String,
    pub Option<String>,
    pub f64,
    pub f64,
    pub Option<String>,
);

impl Place {
    fn at(&self) -> (f64, f64) {
        (self.2, self.3)
    }
}

#[derive(Deserialize)]
struct Places {
    places: Vec<Place>,
}

fn tile(lon: f64, lat: f64) -> (i64, i64) {
    let n = f64::from(1u32 << PLACE_ZOOM);
    let y = (1.0 - lat.to_radians().tan().asinh() / PI) / 2.0 * n;
    (((lon + 180.0) / 360.0 * n) as i64, y as i64)
}

async fn whole(files: &MapFiles, name: &str) -> Result<Option<Vec<u8>>> {
    match files.find(name).await {
        Ok(found) => {
            let size = found.meta.size;
            Ok(Some(files.read(name, &found, 0, size).await?.to_vec()))
        }
        Err(Error::NotFound) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Everything of interest within `reach` metres.
pub async fn places_around(files: &MapFiles, start: (f64, f64), reach: f64) -> Result<Vec<Place>> {
    let north = reach / 111_200.0;
    let east = north / start.1.to_radians().cos().max(0.1);
    let (west, top) = tile(start.0 - east, (start.1 + north).min(85.0));
    let (right, bottom) = tile(start.0 + east, (start.1 - north).max(-85.0));
    let mut found = Vec::new();
    for x in west..=right {
        for y in top..=bottom {
            let name = format!("stops/{PLACE_ZOOM}-{x}-{y}.json.gz");
            let Some(packed) = whole(files, &name).await? else {
                continue;
            };
            let mut text = Vec::new();
            GzDecoder::new(packed.as_slice())
                .take(64 * 1024 * 1024)
                .read_to_end(&mut text)
                .map_err(|e| Error::Internal(format!("{name}: {e}")))?;
            let places: Places = serde_json::from_slice(&text)?;
            found.extend(
                places
                    .places
                    .into_iter()
                    .filter(|p| distance(start, p.at()) <= reach),
            );
        }
    }
    Ok(found)
}

/// `metres` from a place towards `bearing`, in degrees from north.
fn offset(from: (f64, f64), bearing: f64, metres: f64) -> (f64, f64) {
    let (sin, cos) = bearing.to_radians().sin_cos();
    let lat = from.1 + metres * cos / 111_200.0;
    let lon = from.0 + metres * sin / (111_200.0 * from.1.to_radians().cos().max(0.1));
    (lon, lat)
}

/// One point of a round on its way through the search.
#[derive(Clone)]
struct Via {
    at: (f64, f64),
    name: Option<String>,
    /// It stays where it is, also if the way there is out and back.
    is_fixed: bool,
}

/// Which of the towns near each corner a round goes through: the nearest, the next one and so on.
/// Which town is taken for each of the two points and which place for the stop, the best first.
const PICKS: [[usize; 3]; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [0, 1, 0],
    [1, 1, 0],
    [2, 0, 0],
    [0, 2, 0],
    // Not every place can be reached on ways that suit the bike.
    [0, 0, 1],
    [0, 0, 2],
];

/// The points a round of radius `r` going out towards `bearing` is planned through.
fn vias(
    question: &Question,
    places: &[Place],
    bearing: f64,
    r: f64,
    pick: [usize; 3],
) -> Option<Vec<Via>> {
    let start = question.start;
    let center = offset(start, bearing, r);
    // Clockwise, seen from the start.
    let mut vias: Vec<Via> = [bearing - 60.0, bearing + 60.0]
        .into_iter()
        .zip(pick)
        .map(|(angle, pick)| {
            let ideal = offset(center, angle, r);
            // Through a village there is a proper road; a point in the fields may end on a track.
            let mut towns: Vec<(f64, &Place)> = places
                .iter()
                .filter(|p| p.0 == "town" && distance(start, p.at()) > 0.4 * r)
                .map(|p| (distance(ideal, p.at()), p))
                .filter(|(away, _)| *away < 0.7 * r)
                .collect();
            towns.sort_by(|a, b| a.0.total_cmp(&b.0));
            match towns.get(pick) {
                Some((_, p)) => Via {
                    at: p.at(),
                    name: p.1.clone(),
                    is_fixed: false,
                },
                None => Via {
                    at: ideal,
                    name: None,
                    is_fixed: false,
                },
            }
        })
        .collect();
    if vias[0].at == vias[1].at {
        vias[1] = Via {
            at: offset(center, bearing + 60.0, r),
            name: None,
            is_fixed: false,
        };
    }
    let mut taken = [false; 2];
    let nearest = |vias: &[Via], at: (f64, f64), taken: &[bool; 2]| {
        (0..vias.len())
            .filter(|i| !taken[*i])
            .min_by(|a, b| distance(vias[*a].at, at).total_cmp(&distance(vias[*b].at, at)))
    };
    for wished in &question.via {
        let town = places
            .iter()
            .filter(|p| p.0 == "town" && p.1.as_ref() == Some(wished))
            .min_by(|a, b| distance(start, a.at()).total_cmp(&distance(start, b.at())));
        if let Some(town) = town
            && let Some(i) = nearest(&vias, town.at(), &taken)
        {
            vias[i] = Via {
                at: town.at(),
                name: town.1.clone(),
                is_fixed: true,
            };
            taken[i] = true;
        }
    }
    if let Some(kind) = question.stop {
        // Somewhere on the way, not at the door. A known opening time is worth a small detour.
        let mut stops: Vec<(f64, usize, &Place)> = places
            .iter()
            .filter(|p| p.0 == kind.tag())
            .filter(|p| (0.4 * r..=2.4 * r).contains(&distance(start, p.at())))
            .filter_map(|p| {
                let i = nearest(&vias, p.at(), &taken)?;
                let detour = distance(vias[i].at, p.at());
                let unknown = if p.4.is_none() { 0.2 * r } else { 0.0 };
                (detour < 1.2 * r).then_some((detour + unknown, i, p))
            })
            .collect();
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        let stop = stops.get(pick[2].min(stops.len().saturating_sub(1)))?;
        vias[stop.1] = Via {
            at: stop.2.at(),
            name: None,
            is_fixed: true,
        };
    }
    Some(vias)
}

fn same(a: &Coordinate, b: &Coordinate) -> bool {
    a.0 == b.0 && a.1 == b.1
}

/// The part of a line from coordinate `from` to `to`, both included.
fn cut(line: &Line, from: usize, to: usize) -> Line {
    let mut sections = Vec::new();
    for (i, section) in line.sections.iter().enumerate() {
        let end = line
            .sections
            .get(i + 1)
            .map_or(line.coordinates.len(), |s| s.start);
        if end > from && section.start < to {
            let mut section = section.clone();
            section.start = section.start.saturating_sub(from);
            sections.push(section);
        }
    }
    Line {
        coordinates: line.coordinates[from..=to].to_vec(),
        sections,
        verbatim: None,
    }
}

/// Where the way to a point and the way on from it run over the same road, the point moves back to where they part.
fn trim(lines: &mut [Line], vias: &mut [Via]) {
    for (i, via) in vias.iter_mut().enumerate() {
        if via.is_fixed {
            continue;
        }
        let (there, back) = (&lines[i].coordinates, &lines[i + 1].coordinates);
        let common = there
            .iter()
            .rev()
            .zip(back)
            .take_while(|(a, b)| same(a, b))
            .count();
        // Both ways keep at least one stretch.
        let common = common.min(there.len() - 1).min(back.len() - 1);
        if common < 2 {
            continue;
        }
        let end = there.len() - common;
        let moved_to = (there[end].0, there[end].1);
        // Still in the village it was meant for.
        if distance(via.at, moved_to) > 700.0 {
            via.name = None;
        }
        via.at = moved_to;
        lines[i] = cut(&lines[i], 0, end);
        lines[i + 1] = cut(
            &lines[i + 1],
            common - 1,
            lines[i + 1].coordinates.len() - 1,
        );
    }
}

/// What the check looks at, all in metres.
#[derive(Default, Debug)]
pub struct Measured {
    pub length: f64,
    pub asphalt: f64,
    pub rough: f64,
    pub gravel: f64,
    pub unknown: f64,
    pub steps: f64,
    pub big_road: f64,
    pub doubled: f64,
}

/// The two ends of a stretch, whichever way it is ridden.
fn stretch(a: &Coordinate, b: &Coordinate) -> [(i64, i64); 2] {
    let key = |c: &Coordinate| ((c.0 * 1e6).round() as i64, (c.1 * 1e6).round() as i64);
    let mut ends = [key(a), key(b)];
    ends.sort_unstable();
    ends
}

fn stretches<'a>(lines: impl Iterator<Item = &'a Line>) -> HashSet<[(i64, i64); 2]> {
    lines
        .flat_map(|l| l.coordinates.windows(2).map(|w| stretch(&w[0], &w[1])))
        .collect()
}

pub fn measure(lines: &[Line]) -> Measured {
    let mut m = Measured::default();
    let mut seen = HashSet::new();
    for line in lines {
        let mut section = 0;
        for (i, pair) in line.coordinates.windows(2).enumerate() {
            while line.sections.get(section + 1).is_some_and(|s| s.start <= i) {
                section += 1;
            }
            let metres = distance((pair[0].0, pair[0].1), (pair[1].0, pair[1].1));
            let way = &line.sections[section];
            m.length += metres;
            *match way.surface {
                Surface::Asphalt => &mut m.asphalt,
                Surface::Rough => &mut m.rough,
                Surface::Gravel => &mut m.gravel,
                Surface::Unknown => &mut m.unknown,
            } += metres;
            if way.steps {
                m.steps += metres;
            }
            if way.big_road {
                m.big_road += metres;
            }
            if !seen.insert(stretch(&pair[0], &pair[1])) {
                m.doubled += metres;
            }
        }
    }
    m
}

/// Why a round is thrown out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Flaw {
    Surface,
    Steps,
    Doubled,
    Time,
}

/// The fixed check. `value` and `wished` are both minutes or both metres.
pub fn check(bike: Bike, m: &Measured, value: f64, wished: f64) -> Option<Flaw> {
    if m.steps > 0.0 {
        return Some(Flaw::Steps);
    }
    if bike == Bike::Road
        && (m.gravel + m.unknown > UNSUITABLE_M || m.rough > ROUGH_M.max(ROUGH_SHARE * m.length))
    {
        return Some(Flaw::Surface);
    }
    if m.doubled > DOUBLED * m.length {
        return Some(Flaw::Doubled);
    }
    if (value - wished).abs() > TOLERANCE * wished {
        return Some(Flaw::Time);
    }
    None
}

#[derive(Serialize, Clone)]
pub struct Surfaces {
    pub asphalt: u32,
    pub rough: u32,
    pub gravel: u32,
    pub unknown: u32,
}

#[derive(Serialize, Clone)]
pub struct Stopover {
    pub kind: StopKind,
    pub name: Option<String>,
    pub lon: f64,
    pub lat: f64,
    /// As entered in OpenStreetMap; none when nobody has.
    pub opening_hours: Option<String>,
    /// Metres from the start.
    pub at_m: u32,
    /// The hours name months, and this is none of them.
    pub closed_now: bool,
}

/// A round that passed the check, with its figures and everything needed to take it over.
#[derive(Serialize, Clone)]
pub struct Round {
    pub distance_m: u32,
    pub climb_m: Option<u32>,
    pub steepest_percent: Option<u32>,
    pub minutes: u32,
    pub surfaces: Surfaces,
    pub big_road_m: u32,
    pub bearing: f64,
    pub stop: Option<Stopover>,
    /// Mountain passes on the way; some are closed in winter.
    pub passes: Vec<String>,
    /// Towns along the way, for the name.
    pub places: Vec<String>,
    pub plan: Plan,
    pub lines: Vec<(String, Line)>,
}

impl Round {
    pub fn drawing(&self) -> Drawing {
        Drawing {
            plan: self.plan.clone(),
            lines: self.lines.clone(),
        }
    }

    fn course(&self) -> impl Iterator<Item = &Line> {
        self.lines.iter().map(|(_, l)| l)
    }
}

/// Metres along the course where it comes closest to a place, and how close.
fn closest(lines: &[Line], at: (f64, f64)) -> (f64, f64) {
    let (mut along, mut best) = (0.0, (0.0, f64::MAX));
    for line in lines {
        let mut previous: Option<(f64, f64)> = None;
        for &(lon, lat, _) in &line.coordinates {
            along += previous.map_or(0.0, |p| distance(p, (lon, lat)));
            let away = distance((lon, lat), at);
            if away < best.1 {
                best = (along, away);
            }
            previous = Some((lon, lat));
        }
    }
    best
}

impl From<&Stopover> for PointStop {
    fn from(stop: &Stopover) -> Self {
        let clean = |text: &str, most| text.chars().filter(|c| !is_unseen(*c)).take(most).collect();
        Self {
            name: clean(stop.name.as_deref().unwrap_or(stop.kind.word()), MAX_NAME),
            opening_hours: stop.opening_hours.as_deref().map(|h| clean(h, MAX_HOURS)),
        }
    }
}

/// Whether opening hours, as OpenStreetMap writes them, leave this month out: "May-Oct" in December.
/// Looks at months only; days and times are for the person to read.
fn out_of_season(hours: &str, month: i8) -> bool {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let number = |word: &str| MONTHS.iter().position(|m| *m == word).map(|i| i as i8 + 1);
    let (mut seasonal, mut open_now) = (false, false);
    for rule in hours.split(';').map(str::trim).filter(|r| !r.is_empty()) {
        let off = rule.ends_with("off") || rule.ends_with("closed");
        // The months a rule is about: "Mar 15-Oct 31", "Apr-Sep,Dec". A single day ("Dec 24") is no season.
        let (mut named, mut now) = (false, false);
        for span in rule.split(',') {
            let mut ends = span.split('-').map(|end| {
                let mut words = end.split([' ', ':']).filter(|w| !w.is_empty());
                let first = words.find_map(number);
                let day = words.next().is_some_and(|w| w.parse::<u8>().is_ok());
                (first, day)
            });
            let (Some((Some(from), day)), to) = (ends.next(), ends.next()) else {
                continue;
            };
            let to = match to {
                Some((to, _)) => to.unwrap_or(from),
                None if day => continue,
                None => from,
            };
            named = true;
            now |= if from <= to {
                (from..=to).contains(&month)
            } else {
                month >= from || month <= to
            };
        }
        match (off, named) {
            (true, true) if now => return true,
            (false, true) => {
                seasonal = true;
                open_now |= now;
            }
            // Open without naming months: all year.
            (false, false) => return false,
            _ => {}
        }
    }
    seasonal && !open_now
}

fn name(question: &Question, places: &[String], stop: Option<&Stopover>, bearing: f64) -> String {
    const WAYS: [&str; 8] = [
        "Norden",
        "Nordosten",
        "Osten",
        "Südosten",
        "Süden",
        "Südwesten",
        "Westen",
        "Nordwesten",
    ];
    let mut name = if places.is_empty() {
        format!(
            "Runde nach {}",
            WAYS[(bearing.rem_euclid(360.0) / 45.0).round() as usize % 8]
        )
    } else {
        format!("Runde über {}", places.join(" und "))
    };
    if let Some(kind) = question.stop.filter(|_| stop.is_some()) {
        name += &format!(" mit {}", kind.word());
    }
    name.chars()
        .filter(|c| !is_unseen(*c))
        .take(MAX_NAME)
        .collect()
}

/// A round as it came from the engine, before the check.
struct Draft {
    lines: Vec<Line>,
    vias: Vec<Via>,
}

type Ends = [(i64, i64); 2];

/// The ways of one search. Many candidate rounds share one, and finding it is what takes the time.
struct Ways {
    source: Arc<router_wasm::source::RangeSource>,
    preferences: Preferences,
    until: Instant,
    found: HashMap<Ends, Option<Line>>,
}

impl Ways {
    /// The way from one point to another; none if there is no way or the time is over.
    async fn get(&mut self, from: (f64, f64), to: (f64, f64)) -> Result<Option<Line>> {
        let key = |p: (f64, f64)| ((p.0 * 1e6) as i64, (p.1 * 1e6) as i64);
        let ends = [key(from), key(to)];
        if let Some(line) = self.found.get(&ends) {
            return Ok(line.clone());
        }
        let begin = Instant::now();
        let left = self.until.saturating_duration_since(begin);
        let waiting = Arc::new(());
        let someone = Arc::downgrade(&waiting);
        // As in planning: the engine stops when its clock says so.
        let clock: engine::Clock = Arc::new(move || {
            let spent = begin.elapsed();
            let is_over = spent > left || someone.strong_count() == 0;
            spent.as_millis() as u64 + if is_over { 1 << 40 } else { 0 }
        });
        let (source, preferences) = (self.source.clone(), self.preferences);
        let search = move || engine::route(source, &[from, to], preferences, Some(clock));
        let answer: std::result::Result<Value, String> = tokio::task::spawn_blocking(search)
            .await
            .map_err(|e| Error::Internal(format!("rounds: {e}")))?;
        drop(waiting);
        let line = match answer {
            Ok(mut answer) => {
                let line = Line {
                    coordinates: serde_json::from_value(answer["coordinates"].take())?,
                    sections: serde_json::from_value(answer["sections"].take())?,
                    verbatim: None,
                };
                (line.coordinates.len() >= 2 && !line.sections.is_empty()).then_some(line)
            }
            Err(_) => None,
        };
        self.found.insert(ends, line.clone());
        Ok(line)
    }

    /// The round through these points, or why there is none worth a look.
    async fn draft(
        &mut self,
        question: &Question,
        mut vias: Vec<Via>,
    ) -> Result<std::result::Result<Draft, Option<Flaw>>> {
        let mut stops = vec![question.start];
        stops.extend(vias.iter().map(|v| v.at));
        stops.push(question.start);
        let mut lines = Vec::new();
        for pair in stops.windows(2) {
            let Some(line) = self.get(pair[0], pair[1]).await? else {
                return Ok(Err(None));
            };
            lines.push(line);
            // One way with too much gravel spoils the whole round: no need to look for the others.
            let so_far = measure(&lines);
            if question.bike == Bike::Road && so_far.gravel + so_far.unknown > UNSUITABLE_M {
                return Ok(Err(Some(Flaw::Surface)));
            }
        }
        trim(&mut lines, &mut vias);
        Ok(Ok(Draft { lines, vias }))
    }
}

/// Why nothing is shown, in the words for the person.
#[derive(Default)]
struct Rejected {
    flaws: HashMap<Flaw, usize>,
    no_stop: usize,
    no_way: usize,
}

impl Rejected {
    fn add(&mut self, flaw: Flaw) {
        *self.flaws.entry(flaw).or_default() += 1;
    }

    fn sentence(&self, question: &Question, out_of_time: bool) -> String {
        if out_of_time {
            // Not everything was looked at, so nothing is said about the ways.
            return "Die Suche hat zu lange gedauert. Versuch es noch einmal oder wähle eine kürzere Runde.".to_owned();
        }
        if let Some(kind) = question.stop
            && self.flaws.is_empty()
            && self.no_way == 0
        {
            return format!(
                "In passender Entfernung ist kein Ziel für „{}“ eingetragen. Wähle eine andere Länge oder lass den Stopp weg.",
                kind.word()
            );
        }
        let most = self.flaws.iter().max_by_key(|(_, n)| **n).map(|(f, _)| *f);
        // Rounds without the stop may well exist, so the ways to it are to blame, not the whole area.
        if let Some(kind) = question.stop
            && matches!(most, Some(Flaw::Surface))
        {
            return format!(
                "Mit dem Stopp „{}“ findet sich keine Runde fürs Rennrad: Die Wege dorthin haben Schotter oder \
                unbekannten Belag. Wähle einen anderen Stopp oder lass ihn weg.",
                kind.word()
            );
        }
        let why = match most {
            Some(Flaw::Surface) => {
                "Hier findet sich keine Runde, die durchgehend fürs Rennrad taugt: überall führt \
                sie über Schotter oder Wege mit unbekanntem Belag. Wähle eine andere Länge oder setz den Start an \
                eine Straße."
            }
            Some(Flaw::Doubled) => {
                "Hier geht es fast nur auf demselben Weg hin und zurück. Wähle eine andere Länge \
                oder einen anderen Start."
            }
            Some(Flaw::Time) => "Keine Runde passt ungefähr zu dieser Länge. Wähle eine andere.",
            Some(Flaw::Steps) | None => {
                "Von hier aus findet sich keine Runde. Liegt der Start an einer Straße?"
            }
        };
        match question.stop {
            // The way to the stop may be what does not suit the bike.
            Some(kind) => format!("{why} Oder lass den Stopp „{}“ weg.", kind.word()),
            None => why.to_owned(),
        }
    }
}

/// Directions to try, the wished one and its neighbours first.
fn bearings(wished: Option<f64>) -> Vec<f64> {
    match wished {
        Some(b) => [0.0, 20.0, -20.0, 45.0, -45.0, 90.0, -90.0, 180.0]
            .iter()
            .map(|turn| (b + turn).rem_euclid(360.0))
            .collect(),
        None => vec![
            0.0, 120.0, 240.0, 60.0, 180.0, 300.0, 30.0, 150.0, 270.0, 90.0, 210.0, 330.0,
        ],
    }
}

/// Mostly the same ways as one that is already there.
fn is_alike(round: &Round, others: &[(f64, Round)]) -> bool {
    let mine = stretches(round.course());
    others.iter().any(|(_, other)| {
        let theirs = stretches(other.course());
        mine.intersection(&theirs).count() * 10 > mine.len() * 6
    })
}

/// The search itself, without limits and turns.
async fn search(app: &App, question: &Question, until: Instant) -> Result<Vec<Round>> {
    let wished_length = question.first_length();
    let radius = wished_length / PER_RADIUS;
    let places = places_around(&app.files, question.start, 3.0 * radius).await?;
    if let Some(kind) = question.stop
        && !places.iter().any(|p| p.0 == kind.tag())
    {
        return invalid(format!(
            "Im Umkreis ist kein Ziel für „{}“ eingetragen. Lass den Stopp weg oder wähle eine längere Runde.",
            kind.word()
        ));
    }
    let mut ways = Ways {
        source: planning::roads(app),
        preferences: Preferences {
            bike: match question.bike {
                Bike::Road => engine::Bike::Road,
                Bike::Gravel => engine::Bike::Gravel,
            },
            avoid_big_roads: question.avoid_big_roads,
            paved_only: question.bike == Bike::Road,
        },
        until,
        found: HashMap::new(),
    };
    let mut found: Vec<(f64, Round)> = Vec::new();
    let mut rejected = Rejected::default();
    // Different picks often mean the same places; those are not looked at twice.
    let mut tried: HashSet<Vec<(i64, i64)>> = HashSet::new();
    // Rounds of the fitting size first, in every direction; then a little smaller and larger.
    'search: for size in [1.0, 0.85, 1.2] {
        for bearing in bearings(question.bearing) {
            'picks: for pick in PICKS {
                let mut r = radius * size;
                for _ in 0..2 {
                    if Instant::now() >= ways.until {
                        break 'search;
                    }
                    let Some(vias) = vias(question, &places, bearing, r, pick) else {
                        rejected.no_stop += 1;
                        break;
                    };
                    let points = vias
                        .iter()
                        .map(|v| ((v.at.0 * 1e4) as i64, (v.at.1 * 1e4) as i64))
                        .collect();
                    if !tried.insert(points) {
                        break;
                    }
                    let draft = match ways.draft(question, vias).await? {
                        Ok(draft) => draft,
                        Err(flaw) => {
                            match flaw {
                                Some(flaw) => rejected.add(flaw),
                                None => rejected.no_way += 1,
                            }
                            break;
                        }
                    };
                    let measured = measure(&draft.lines);
                    let mut course: Vec<Coordinate> = draft
                        .lines
                        .iter()
                        .flat_map(|l| l.coordinates.clone())
                        .collect();
                    course.dedup_by_key(|c| (c.0, c.1));
                    let profile = heights::profile(&app.files, &course).await?;
                    let shares = crate::drawing::Shares {
                        asphalt: measured.asphalt,
                        rough: measured.rough,
                        gravel: measured.gravel,
                        unknown: measured.unknown,
                    };
                    let climbed = profile.as_ref().map(|p| p.climb_m);
                    let minutes = shares.minutes(f64::from(climbed.unwrap_or(0)), question.bike);
                    let (value, wished) = match question.minutes {
                        Some(wished) => (minutes, f64::from(wished)),
                        None => (measured.length, wished_length),
                    };
                    if let Some(flaw) = check(question.bike, &measured, value, wished) {
                        rejected.add(flaw);
                        if flaw == Flaw::Time && value > 0.0 {
                            r *= (wished / value).clamp(0.6, 1.6);
                            continue;
                        }
                        break;
                    }
                    let Some(round) = finish(
                        question, &places, bearing, draft, measured, profile, minutes,
                    ) else {
                        rejected.no_stop += 1;
                        break;
                    };
                    if !is_alike(&round, &found) {
                        let off = (value - wished).abs() / wished;
                        let score =
                            off + 2.0 * f64::from(round.big_road_m) / f64::from(round.distance_m);
                        found.push((score, round));
                        if found.len() >= WANTED {
                            break 'search;
                        }
                        break 'picks;
                    }
                    break;
                }
            }
        }
    }
    if found.is_empty() {
        return invalid(rejected.sentence(question, Instant::now() >= ways.until));
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(found.into_iter().map(|(_, round)| round).collect())
}

/// Turns a checked draft into a round; none if it does not come past its stop after all.
fn finish(
    question: &Question,
    places: &[Place],
    bearing: f64,
    draft: Draft,
    measured: Measured,
    profile: Option<heights::Profile>,
    minutes: f64,
) -> Option<Round> {
    let Draft { lines, vias } = draft;
    let stop = match question.stop {
        None => None,
        Some(kind) => {
            let (at_m, place) = places
                .iter()
                .filter(|p| p.0 == kind.tag())
                .filter(|p| vias.iter().any(|v| v.is_fixed && v.at == p.at()))
                .map(|p| (closest(&lines, p.at()), p))
                .filter(|((_, away), _)| *away <= AT_STOP_M)
                .map(|((along, _), p)| (along, p))
                .next()?;
            let this_month = jiff::Timestamp::now()
                .in_tz("Europe/Berlin")
                .map_or(0, |now| now.month());
            Some(Stopover {
                closed_now: place
                    .4
                    .as_deref()
                    .is_some_and(|h| out_of_season(h, this_month)),
                kind,
                name: place.1.clone(),
                lon: place.2,
                lat: place.3,
                opening_hours: place.4.clone(),
                at_m: at_m.round() as u32,
            })
        }
    };
    let mut passes: Vec<String> = places
        .iter()
        .filter(|p| p.0 == "pass" && closest(&lines, p.at()).1 <= AT_PASS_M)
        .filter_map(|p| p.1.clone())
        .collect();
    passes.sort();
    passes.dedup();
    let mut towns: Vec<String> = Vec::new();
    for town in vias.iter().filter_map(|v| v.name.clone()) {
        if !towns.contains(&town) && town.chars().count() <= 60 {
            towns.push(town);
        }
    }
    let new_id = || Uuid::new_v4().to_string();
    let points: Vec<Point> = std::iter::once(question.start)
        .chain(vias.iter().map(|v| v.at))
        .enumerate()
        .map(|(i, at)| Point {
            id: new_id(),
            at,
            // The start stays a start, also when it is at a café.
            stop: stop
                .as_ref()
                .filter(|s| i > 0 && at == (s.lon, s.lat))
                .map(PointStop::from),
        })
        .collect();
    let lines: Vec<(String, Line)> = lines.into_iter().map(|l| (new_id(), l)).collect();
    let plan = Plan {
        name: name(question, &towns, stop.as_ref(), bearing),
        bike: question.bike,
        avoid_big_roads: question.avoid_big_roads,
        points,
        legs: lines
            .iter()
            .map(|(id, _)| Leg {
                id: id.clone(),
                kind: LegKind::Routed,
                held: false,
            })
            .collect(),
        closed: true,
        original: None,
    };
    let whole = |v: f64| v.round() as u32;
    Some(Round {
        distance_m: whole(measured.length),
        climb_m: profile.as_ref().map(|p| p.climb_m),
        steepest_percent: profile.as_ref().map(|p| p.steepest_percent()),
        minutes: whole(minutes),
        surfaces: Surfaces {
            asphalt: whole(measured.asphalt),
            rough: whole(measured.rough),
            gravel: whole(measured.gravel),
            unknown: whole(measured.unknown),
        },
        big_road_m: whole(measured.big_road),
        bearing,
        stop,
        passes,
        places: towns,
        plan,
        lines,
    })
}

/// Before anything costs time or money: the question makes sense, the roads are there, and it is this person's turn.
pub(crate) async fn admit(app: &App, user_id: u64, start: (f64, f64)) -> Result<Turn> {
    if !(start.0.abs() < 180.0 && start.1.abs() < 85.0) {
        return invalid("Der Start braucht lon und lat in Grad.");
    }
    let square = segment_base_name(start.0.floor() as i32 + 180, start.1.floor() as i32 + 90);
    match app.files.find(&format!("roads/{square}.rd5")).await {
        Err(Error::NotFound) => {
            return invalid("Für diese Gegend gibt es hier noch keine Karte.");
        }
        other => other?,
    };
    brake::count(&app.db, &format!("rounds {user_id}"), PER_HOUR, 60).await?;
    Turn::person(user_id)
}

/// Rounds for a question of one person: counted, one at a time.
pub async fn find(app: &App, user_id: u64, question: &Question) -> Result<Vec<Round>> {
    question.check()?;
    let mut turn = admit(app, user_id, question.start).await?;
    turn.queue().await?;
    look(app, question).await
}

async fn ask(
    State(app): State<App>,
    me: SignedIn,
    Input(question): Input<Question>,
) -> Result<Json<Value>> {
    let rounds = find(&app, me.user.id, &question).await?;
    Ok(Json(serde_json::json!({ "rounds": rounds })))
}

pub fn routes() -> Router<App> {
    Router::new().route("/rounds", post(ask))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::Section;

    fn way(surface: Surface, coordinates: &[(f64, f64)]) -> Line {
        Line {
            coordinates: coordinates.iter().map(|c| (c.0, c.1, None)).collect(),
            sections: vec![Section {
                start: 0,
                surface,
                big_road: false,
                one_way: false,
                steps: false,
            }],
            verbatim: None,
        }
    }

    /// A square of about 4.4 km.
    const SQUARE: [(f64, f64); 5] = [
        (10.0, 50.0),
        (10.015, 50.0),
        (10.015, 50.01),
        (10.0, 50.01),
        (10.0, 50.0),
    ];

    fn flaw(bike: Bike, lines: &[Line]) -> Option<Flaw> {
        let m = measure(lines);
        check(bike, &m, m.length, m.length)
    }

    #[test]
    fn a_road_bike_gets_no_gravel_and_no_way_nobody_described() {
        for surface in [Surface::Gravel, Surface::Unknown] {
            let lines = [way(surface, &SQUARE)];
            assert_eq!(flaw(Bike::Road, &lines), Some(Flaw::Surface), "{surface:?}");
            assert_eq!(flaw(Bike::Gravel, &lines), None, "{surface:?}");
        }
        assert_eq!(flaw(Bike::Road, &[way(Surface::Asphalt, &SQUARE)]), None);
        // Long cobbles are no road surface either, a few metres of gravel at a crossing do not matter.
        assert_eq!(
            flaw(Bike::Road, &[way(Surface::Rough, &SQUARE)]),
            Some(Flaw::Surface)
        );
        let crossing = way(Surface::Unknown, &[(10.0, 50.0), (10.0005, 50.0)]);
        assert_eq!(
            flaw(Bike::Road, &[way(Surface::Asphalt, &SQUARE), crossing]),
            None
        );
    }

    #[test]
    fn out_and_back_steps_and_a_wrong_length_are_thrown_out() {
        let there = way(Surface::Asphalt, &SQUARE[..2]);
        let back = way(Surface::Asphalt, &[SQUARE[1], SQUARE[0]]);
        assert_eq!(flaw(Bike::Gravel, &[there, back]), Some(Flaw::Doubled));
        let mut steps = way(Surface::Asphalt, &SQUARE);
        steps.sections[0].steps = true;
        assert_eq!(flaw(Bike::Gravel, &[steps]), Some(Flaw::Steps));
        let m = measure(&[way(Surface::Asphalt, &SQUARE)]);
        assert_eq!(check(Bike::Road, &m, 140.0, 120.0), Some(Flaw::Time));
        assert_eq!(check(Bike::Road, &m, 100.0, 120.0), Some(Flaw::Time));
        assert_eq!(check(Bike::Road, &m, 135.0, 120.0), None);
    }

    #[test]
    fn a_place_that_is_closed_this_time_of_year_is_known() {
        for (hours, month, closed) in [
            ("May-Oct", 12, true),
            ("May-Oct", 6, false),
            ("Mar 15-Oct 31: Mo-Su 11:00-18:00; Nov-Feb off", 12, true),
            ("Apr-Sep Mo-Su 12:00-18:00; Dec 10:00-16:00", 12, false),
            ("Nov-Mar off; Mo-Su 10:00-18:00", 1, true),
            ("Nov-Feb", 1, false),
            ("Mo-Fr 09:00-18:00; Dec 24 off", 12, false),
            ("24/7", 12, false),
        ] {
            assert_eq!(out_of_season(hours, month), closed, "{hours} {month}");
        }
    }

    #[test]
    fn a_stop_nothing_leads_to_is_not_blamed_on_every_way() {
        let mut rejected = Rejected::default();
        rejected.add(Flaw::Surface);
        let mut question: Question =
            serde_json::from_value(serde_json::json!({"start": [10.0, 50.0], "bike": "road", "minutes": 60, "stop": "ice"}))
                .unwrap();
        let said = rejected.sentence(&question, false);
        assert!(said.starts_with("Mit dem Stopp „Eis“"), "{said}");
        question.stop = None;
        assert!(
            rejected
                .sentence(&question, false)
                .starts_with("Hier findet sich")
        );
    }

    /// What was not looked at in time says nothing about the ways.
    #[test]
    fn a_search_that_ran_out_of_time_does_not_blame_the_ways() {
        let mut rejected = Rejected::default();
        rejected.add(Flaw::Surface);
        let question: Question = serde_json::from_value(
            serde_json::json!({"start": [10.0, 50.0], "bike": "road", "minutes": 60, "stop": "cafe"}),
        )
        .unwrap();
        let said = rejected.sentence(&question, true);
        assert!(
            said.starts_with("Die Suche hat zu lange gedauert"),
            "{said}"
        );
        assert!(!said.contains("Schotter"), "{said}");
    }

    #[test]
    fn a_dead_end_at_a_point_is_cut_off() {
        let (a, fork, end, b) = ((10.0, 50.0), (10.01, 50.0), (10.01, 50.005), (10.02, 50.0));
        let mut lines = vec![
            way(Surface::Asphalt, &[a, fork, end]),
            way(Surface::Asphalt, &[end, fork, b]),
        ];
        let mut vias = vec![Via {
            at: end,
            name: Some("Dorf".into()),
            is_fixed: false,
        }];
        trim(&mut lines, &mut vias);
        assert_eq!(vias[0].at, fork);
        assert_eq!(lines[0].coordinates.len(), 2);
        assert_eq!(lines[1].coordinates.len(), 2);
        assert_eq!(measure(&lines).doubled, 0.0);
    }

    #[test]
    fn a_stop_stays_also_at_the_end_of_a_dead_end() {
        let (a, fork, end) = ((10.0, 50.0), (10.01, 50.0), (10.01, 50.005));
        let mut lines = vec![
            way(Surface::Asphalt, &[a, fork, end]),
            way(Surface::Asphalt, &[end, fork, a]),
        ];
        let mut vias = vec![Via {
            at: end,
            name: None,
            is_fixed: true,
        }];
        trim(&mut lines, &mut vias);
        assert_eq!(vias[0].at, end);
    }
}
