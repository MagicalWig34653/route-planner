//! What the app draws: a plan with its points and legs, and the line of every leg. The same shapes as in
//! app/src/planner/types.ts. Nothing goes into the database that would not come out as a sound route.

use crate::error::{Error, Result, invalid};
use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Compression, bufread::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};

pub const MAX_NAME: usize = 100;
pub const MAX_HOURS: usize = 300;
const MAX_POINTS: usize = 2_000;
const MAX_COORDINATES: usize = 300_000;
const MAX_WAYPOINTS: usize = 5_000;
/// Compressed; more does not fit into one message to the database.
const MAX_PACKED: usize = 8 * 1024 * 1024;
const OUTLINE_POINTS: usize = 80;
const EARTH_M: f64 = 6_371_008.8;
/// Closer than this the end is the start.
const LOOP_M: f64 = 200.0;

pub type Coordinate = (f64, f64, Option<f64>);

// Unknown fields are refused: a newer app loses nothing without anybody noticing.
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Drawing {
    pub plan: Plan,
    pub lines: Vec<(String, Line)>,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Bike {
    Road,
    Gravel,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Surface {
    Asphalt,
    Rough,
    Gravel,
    Unknown,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Plan {
    pub name: String,
    pub bike: Bike,
    pub avoid_big_roads: bool,
    pub points: Vec<Point>,
    pub legs: Vec<Leg>,
    pub closed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original: Option<Original>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub id: String,
    pub at: (f64, f64),
    /// The café, ice or water this point was put there for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<PointStop>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct PointStop {
    pub name: String,
    /// As entered in OpenStreetMap; none when nobody has.
    pub opening_hours: Option<String>,
}

impl PointStop {
    fn is_sound(&self) -> bool {
        let clean = |text: &str, most| text.chars().count() <= most && !text.chars().any(is_unseen);
        clean(&self.name, MAX_NAME)
            && self
                .opening_hours
                .as_deref()
                .is_none_or(|h| clean(h, MAX_HOURS))
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum LegKind {
    Routed,
    Drawn,
    Imported,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Leg {
    pub id: String,
    pub kind: LegKind,
    pub held: bool,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub coordinates: Vec<Coordinate>,
    pub sections: Vec<Section>,
    /// "lat lon height" exactly as in the opened file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verbatim: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Section {
    pub start: usize,
    pub surface: Surface,
    pub big_road: bool,
    pub one_way: bool,
    pub steps: bool,
}

/// The file a plan was opened from, `bytes` as base64.
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Original {
    pub bytes: String,
    pub name: String,
    pub legs: Vec<String>,
    pub waypoints: Vec<Waypoint>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Waypoint {
    pub at: (f64, f64),
    pub lat: String,
    pub lon: String,
    pub fields: Vec<(String, String)>,
}

/// Metres by surface.
#[derive(Default, Clone, Copy)]
pub struct Shares {
    pub asphalt: f64,
    pub rough: f64,
    pub gravel: f64,
    pub unknown: f64,
}

pub struct Figures {
    pub length: f64,
    pub shares: Shares,
    pub is_loop: bool,
    pub outline: Vec<(f64, f64)>,
}

/// Control and format characters: they are not seen, but turn text around or make two names look like one. Names
/// that other people read must not hold them. The joiners (U+200C, U+200D) stay: some scripts and pictures need them.
pub fn is_unseen(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

pub fn valid_name(text: &str) -> Result<String> {
    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
        return Err(Error::Field(
            "name",
            "Gib der Route einen Namen mit höchstens 100 Zeichen.".into(),
        ));
    }
    Ok(name)
}

fn on_earth(lon: f64, lat: f64) -> bool {
    lon.abs() <= 180.0 && lat.abs() <= 90.0
}

/// Digits as they may stand in a GPX file: nothing in them can break out of an attribute.
fn is_decimal(text: &str) -> bool {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    text.len() <= 40
        && digits.bytes().any(|b| b.is_ascii_digit())
        && digits.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && digits.bytes().filter(|b| *b == b'.').count() <= 1
}

fn is_id(text: &str) -> bool {
    (1..=40).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn unique<'a>(ids: impl Iterator<Item = &'a str>) -> bool {
    let mut seen = HashSet::new();
    ids.into_iter().all(|id| is_id(id) && seen.insert(id))
}

impl Line {
    fn is_sound(&self) -> bool {
        let n = self.coordinates.len();
        n >= 2
            && self
                .coordinates
                .iter()
                .all(|c| on_earth(c.0, c.1) && c.2.is_none_or(|h| h.abs() < 12_000.0))
            && self.sections.first().is_some_and(|s| s.start == 0)
            && self.sections.windows(2).all(|s| s[0].start < s[1].start)
            && self.sections.last().is_some_and(|s| s.start < n)
            && self.verbatim.as_ref().is_none_or(|v| {
                v.len() == n
                    && v.iter().all(|place| {
                        let parts: Vec<&str> = place.split(' ').collect();
                        matches!(parts[..], [lat, lon, height]
                            if is_decimal(lat) && is_decimal(lon) && (height.is_empty() || is_decimal(height)))
                    })
            })
    }
}

impl Original {
    pub fn file(&self) -> Option<Vec<u8>> {
        STANDARD.decode(&self.bytes).ok()
    }

    fn is_sound(&self) -> bool {
        const FIELDS: [&str; 6] = ["ele", "name", "cmt", "desc", "sym", "type"];
        // Files may be written in other alphabets than UTF-8; the app has read them, here it is only about the kind.
        let is_gpx = self.file().is_some_and(|f| {
            let letters: Vec<u8> = f.into_iter().filter(|b| *b != 0).collect();
            letters.contains(&b'<') && letters.windows(4).any(|w| w == b"gpx " || w == b"gpx>")
        });
        is_gpx
            && self.legs.len() < MAX_POINTS
            && self.legs.iter().all(|id| is_id(id))
            && self.waypoints.len() <= MAX_WAYPOINTS
            && self.waypoints.iter().all(|w| {
                on_earth(w.at.0, w.at.1)
                    && is_decimal(&w.lat)
                    && is_decimal(&w.lon)
                    && w.fields.iter().all(|(tag, text)| {
                        FIELDS.contains(&tag.as_str()) && (tag != "ele" || is_decimal(text))
                    })
            })
    }
}

fn gzip(value: &impl Serialize) -> Result<Vec<u8>> {
    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    let failed = |e: std::io::Error| Error::Internal(format!("gzip: {e}"));
    gzip.write_all(&serde_json::to_vec(value)?)
        .map_err(failed)?;
    gzip.finish().map_err(failed)
}

/// Reads one gzip member and leaves what follows it in `packed`.
fn gunzip<T: serde::de::DeserializeOwned>(packed: &mut &[u8]) -> Result<T> {
    let mut json = Vec::new();
    GzDecoder::new(packed)
        .read_to_end(&mut json)
        .map_err(|e| Error::Internal(format!("stored route: {e}")))?;
    Ok(serde_json::from_slice(&json)?)
}

impl Drawing {
    /// Refuses what the app would never send.
    pub fn check(&mut self) -> Result<()> {
        self.plan.name = valid_name(&self.plan.name)?;
        let Plan {
            points,
            legs,
            closed,
            original,
            ..
        } = &self.plan;
        let lines: HashMap<&str, &Line> =
            self.lines.iter().map(|(id, l)| (id.as_str(), l)).collect();
        let sound = (2..=MAX_POINTS).contains(&points.len())
            && legs.len() == points.len() - usize::from(!closed)
            && points.iter().all(|p| on_earth(p.at.0, p.at.1))
            && points
                .iter()
                .all(|p| p.stop.as_ref().is_none_or(PointStop::is_sound))
            && unique(points.iter().map(|p| p.id.as_str()))
            && unique(legs.iter().map(|l| l.id.as_str()))
            && self.lines.len() == legs.len()
            && legs
                .iter()
                .all(|l| lines.get(l.id.as_str()).is_some_and(|l| l.is_sound()))
            && original.as_ref().is_none_or(Original::is_sound);
        if !sound {
            return invalid(
                "Diese Route lässt sich so nicht sichern. Plane sie zu Ende und versuche es noch einmal.",
            );
        }
        if self
            .lines
            .iter()
            .map(|(_, l)| l.coordinates.len())
            .sum::<usize>()
            > MAX_COORDINATES
        {
            return Err(too_big());
        }
        Ok(())
    }

    fn lines_in_order(&self) -> impl Iterator<Item = &Line> {
        let lines: HashMap<&str, &Line> =
            self.lines.iter().map(|(id, l)| (id.as_str(), l)).collect();
        self.plan
            .legs
            .iter()
            .filter_map(move |leg| lines.get(leg.id.as_str()).copied())
    }

    /// Whether legs and name are still those of the opened file.
    fn unchanged_original(&self) -> Option<&Original> {
        self.plan.original.as_ref().filter(|o| {
            o.name == self.plan.name && self.plan.legs.iter().map(|l| &l.id).eq(o.legs.iter())
        })
    }

    pub fn figures(&self) -> Figures {
        let mut shares = Shares::default();
        let mut way: Vec<(f64, f64, f64)> = Vec::new();
        let mut length = 0.0;
        for line in self.lines_in_order() {
            let mut section = 0;
            for (i, &(lon, lat, _)) in line.coordinates.iter().enumerate() {
                let step = way.last().map_or(0.0, |p| distance((p.0, p.1), (lon, lat)));
                length += step;
                way.push((lon, lat, length));
                while line.sections.get(section + 1).is_some_and(|s| s.start < i) {
                    section += 1;
                }
                *match line.sections[section].surface {
                    Surface::Asphalt => &mut shares.asphalt,
                    Surface::Rough => &mut shares.rough,
                    Surface::Gravel => &mut shares.gravel,
                    Surface::Unknown => &mut shares.unknown,
                } += step;
            }
        }
        let ends = way.first().zip(way.last());
        let is_loop = self.plan.closed
            || ends.is_some_and(|(a, b)| {
                distance((a.0, a.1), (b.0, b.1)) < LOOP_M && length > 5.0 * LOOP_M
            });
        Figures {
            length,
            shares,
            is_loop,
            outline: outline(&way, length),
        }
    }

    /// The stored form. Readers before the stops refuse fields they do not know, and a server may be set back to
    /// one of them: the stops follow as a second gzip member, which those readers pass over.
    pub fn pack(&self) -> Result<Vec<u8>> {
        let mut bare = self.clone();
        let stops: HashMap<String, PointStop> = bare
            .plan
            .points
            .iter_mut()
            .filter_map(|p| Some((p.id.clone(), p.stop.take()?)))
            .collect();
        let mut packed = gzip(&bare)?;
        if !stops.is_empty() {
            packed.extend(gzip(&stops)?);
        }
        if packed.len() > MAX_PACKED {
            return Err(too_big());
        }
        Ok(packed)
    }

    pub fn unpack(mut packed: &[u8]) -> Result<Self> {
        let mut drawing: Self = gunzip(&mut packed)?;
        if !packed.is_empty() {
            let mut stops: HashMap<String, PointStop> = gunzip(&mut packed)?;
            for point in &mut drawing.plan.points {
                point.stop = stops.remove(&point.id);
            }
        }
        Ok(drawing)
    }

    /// The file for the bike computer, the same as exportGpx in app/src/planner/gpx.ts: an opened file that was
    /// not changed comes out as it went in, and changed ones keep their own digits.
    pub fn gpx(&self) -> Result<Vec<u8>> {
        if let Some(file) = self.unchanged_original().and_then(Original::file) {
            return Ok(file);
        }
        let name = escape(&self.plan.name);
        let mut out = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <gpx xmlns=\"http://www.topografix.com/GPX/1/1\" version=\"1.1\" creator=\"route-planner\">\n\
             <metadata><name>{name}</name></metadata>\n"
        );
        for w in self.plan.original.iter().flat_map(|o| &o.waypoints) {
            out += &format!("<wpt lat=\"{}\" lon=\"{}\">", w.lat, w.lon);
            for (tag, text) in &w.fields {
                out += &format!("<{tag}>{}</{tag}>", escape(text));
            }
            out += "</wpt>\n";
        }
        out += &format!("<trk><name>{name}</name><trkseg>\n");
        let mut previous = None;
        for line in self.lines_in_order() {
            for (i, c) in line.coordinates.iter().enumerate() {
                if i == 0 && previous == Some((c.0, c.1)) {
                    continue;
                }
                let written = match &line.verbatim {
                    Some(v) => v[i].clone(),
                    None => written(c),
                };
                let mut parts = written.splitn(3, ' ');
                let (lat, lon) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                out += &format!("<trkpt lat=\"{lat}\" lon=\"{lon}\">");
                if let Some(height) = parts.next().filter(|h| !h.is_empty()) {
                    out += &format!("<ele>{height}</ele>");
                }
                out += "</trkpt>\n";
            }
            previous = line.coordinates.last().map(|c| (c.0, c.1));
        }
        out += "</trkseg></trk>\n</gpx>\n";
        Ok(out.into_bytes())
    }
}

fn too_big() -> Error {
    Error::TooLarge("Diese Route ist zu groß zum Sichern. Teile sie in mehrere auf.")
}

fn written(&(lon, lat, height): &Coordinate) -> String {
    let short = |v: f64, digits: i32| {
        let scale = 10f64.powi(digits);
        (v * scale).round() / scale + 0.0
    };
    let height = height.map_or(String::new(), |h| short(h, 1).to_string());
    format!("{} {} {height}", short(lat, 7), short(lon, 7))
}

/// Text for XML, without signs that XML does not know.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\t' | '\n' | '\r' => out.push(c),
            '\0'..='\x1f' | '\u{fffe}' | '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

/// Metres between two places given as (lon, lat).
pub fn distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (lat1, lat2) = (a.1.to_radians(), b.1.to_radians());
    let north = ((lat2 - lat1) / 2.0).sin().powi(2);
    let east = ((b.0 - a.0).to_radians() / 2.0).sin().powi(2);
    2.0 * EARTH_M
        * (north + lat1.cos() * lat2.cos() * east)
            .sqrt()
            .min(1.0)
            .asin()
}

/// The line with few points, evenly along the way, for small pictures and first impressions.
fn outline(way: &[(f64, f64, f64)], length: f64) -> Vec<(f64, f64)> {
    let gap = length / (OUTLINE_POINTS - 1) as f64;
    let mut next = 0.0;
    let mut kept = Vec::new();
    for (i, &(lon, lat, along)) in way.iter().enumerate() {
        if along >= next || i + 1 == way.len() {
            let short = |v: f64| (v * 1e5).round() / 1e5;
            kept.push((short(lon), short(lat)));
            next = along + gap;
        }
    }
    kept
}

impl Shares {
    /// Rough riding time without breaks, the same numbers as in app/src/planner/route.ts.
    pub fn minutes(&self, climbed: f64, bike: Bike) -> f64 {
        let (asphalt, rough, gravel, unknown) = match bike {
            Bike::Road => (29.0, 20.0, 13.0, 20.0),
            Bike::Gravel => (28.0, 20.0, 19.0, 21.0),
        };
        let level = self.asphalt / asphalt
            + self.rough / rough
            + self.gravel / gravel
            + self.unknown / unknown;
        (level / 1000.0 + climbed / 1500.0) * 60.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stop_is_kept_and_a_version_without_stops_still_reads_the_route() {
        let point = |id: &str, stop| Point {
            id: id.to_owned(),
            at: (10.0, 50.0),
            stop,
        };
        let cafe = PointStop {
            name: "Hofcafé".to_owned(),
            opening_hours: Some("May-Oct".to_owned()),
        };
        let drawing = Drawing {
            plan: Plan {
                name: "Runde".to_owned(),
                bike: Bike::Road,
                avoid_big_roads: true,
                points: vec![point("a", None), point("b", Some(cafe))],
                legs: Vec::new(),
                closed: false,
                original: None,
            },
            lines: Vec::new(),
        };
        let packed = drawing.pack().unwrap();
        let back = Drawing::unpack(&packed).unwrap();
        assert_eq!(back.plan.points[1].stop.as_ref().unwrap().name, "Hofcafé");
        assert!(back.plan.points[0].stop.is_none());
        // What an older version does: it reads the first member only, and finds no field it does not know.
        let mut old = String::new();
        flate2::read::GzDecoder::new(&packed[..])
            .read_to_string(&mut old)
            .unwrap();
        assert!(!old.contains("stop"), "{old}");
    }
}
