//! Route calculation shared by the browser and the server.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use brouter_core::{OutputFormat, RoutingEngine, RoutingRequest, WaypointInput};
use brouter_expressions::{CompiledProfile, LookupMetadata};
use brouter_mapaccess::source::SegmentSource;
use serde_json::{Value, json};

const LOOKUPS: &str = include_str!("../profiles/lookups.dat");
const TIMEOUT_MS: u64 = 120_000;

pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

pub fn lookups() -> Result<Arc<LookupMetadata>, String> {
    static PARSED: OnceLock<Result<Arc<LookupMetadata>, String>> = OnceLock::new();
    PARSED.get_or_init(|| LookupMetadata::parse(LOOKUPS).map(Arc::new).map_err(|e| e.to_string())).clone()
}

fn profile(bike: &str) -> Result<Arc<CompiledProfile>, String> {
    let source = match bike {
        "road" => include_str!("../profiles/fastbike.brf"),
        "gravel" => include_str!("../profiles/gravel.brf"),
        other => return Err(format!("unknown bike `{other}`")),
    };
    CompiledProfile::compile(bike, source, lookups()?, &HashMap::new(), false)
        .map(Arc::new)
        .map_err(|e| e.to_string())
}

/// Route through all points (lon, lat). Coordinates come back as [lon, lat, metres or null].
pub fn route(
    source: Arc<dyn SegmentSource>,
    points: &[(f64, f64)],
    bike: &str,
    clock: Option<Clock>,
) -> Result<Value, String> {
    let waypoints = points
        .iter()
        .enumerate()
        .map(|(i, &(lon, lat))| WaypointInput::from_lon_lat(format!("p{i}"), lon, lat))
        .collect();
    let mut request = RoutingRequest::new(waypoints);
    // The cheapest text format; the track itself is what we use.
    request.format = OutputFormat::Csv;
    request.timeout_ms = Some(TIMEOUT_MS);
    let mut engine = RoutingEngine::new(source, profile(bike)?);
    if let Some(clock) = clock {
        engine = engine.with_now_ms(clock);
    }
    let track = engine.route(&request).map_err(|e| e.to_string())?.track.ok_or("no route found")?;
    let coordinates: Vec<Value> = track
        .nodes
        .iter()
        .map(|node| {
            let p = node.coord.to_lon_lat();
            let ele = if node.selev == i16::MIN { Value::Null } else { json!(node.elev_meters()) };
            json!([p.lon, p.lat, ele])
        })
        .collect();
    Ok(json!({
        "distance_m": track.distance,
        "ascent_m": track.ascend,
        "coordinates": coordinates,
    }))
}
