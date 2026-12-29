//! Routes the way the app sends them.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

/// A loop near Wernigerode with two legs: 1,000 m of asphalt out and the same as gravel back.
pub fn loop_of(name: &str) -> Value {
    json!({
        "plan": {
            "name": name, "bike": "gravel", "avoidBigRoads": true, "closed": true,
            "points": [{"id": "p1", "at": [10.78, 51.84]}, {"id": "p2", "at": [10.78, 51.848993216]}],
            "legs": [{"id": "l1", "kind": "routed", "held": false}, {"id": "l2", "kind": "routed", "held": true}],
        },
        "lines": [
            ["l1", {"coordinates": [[10.78, 51.84, 240.5], [10.78, 51.845, 251.0], [10.78, 51.848993216, null]],
                "sections": [{"start": 0, "surface": "asphalt", "bigRoad": true, "oneWay": false, "steps": false}]}],
            ["l2", {"coordinates": [[10.78, 51.848993216, null], [10.78, 51.84, 240.5]],
                "sections": [{"start": 0, "surface": "gravel", "bigRoad": false, "oneWay": false, "steps": false}]}],
        ],
        "climb_m": 11, "places": ["Wernigerode", "Hasserode"],
    })
}

/// What the app makes of an opened file.
pub fn opened(file: &str) -> Value {
    json!({
        "plan": {
            "name": "Alte Runde", "bike": "road", "avoidBigRoads": true, "closed": false,
            "points": [{"id": "a", "at": [9.0, 52.0]}, {"id": "b", "at": [9.1, 52.0]}],
            "legs": [{"id": "x", "kind": "imported", "held": true}],
            "original": {"bytes": STANDARD.encode(file), "name": "Alte Runde", "legs": ["x"],
                "waypoints": [{"at": [9.0, 52.0], "lat": "52.00", "lon": "9.0", "fields": [["name", "Bäcker & Co"]]}]},
        },
        "lines": [["x", {"coordinates": [[9.0, 52.0, 80.0], [9.1, 52.0, null]], "verbatim": ["52.00 9.0 80.00", "52.00 9.1 "],
            "sections": [{"start": 0, "surface": "unknown", "bigRoad": false, "oneWay": false, "steps": false}]}]],
        "climb_m": null, "places": [],
    })
}

/// Metres per degree of longitude at this latitude.
pub const METRES_PER_DEGREE_EAST: f64 = 68_700.0;

/// A straight way of `km` kilometres east, ending at `end_lon`, with a point every 100 m.
pub fn eastward(name: &str, end_lon: f64, km: u32) -> Value {
    let n = km * 10;
    let lon = |i: u32| end_lon - f64::from(n - i) * 100.0 / METRES_PER_DEGREE_EAST;
    let coordinates: Vec<Value> = (0..=n).map(|i| json!([lon(i), 51.84, 240.0])).collect();
    json!({
        "plan": {
            "name": name, "bike": "road", "avoidBigRoads": true, "closed": false,
            "points": [{"id": "secret-home", "at": [lon(0), 51.84]}, {"id": "cafe", "at": [end_lon, 51.84]}],
            "legs": [{"id": "l1", "kind": "routed", "held": false}],
        },
        "lines": [["l1", {"coordinates": coordinates,
            "sections": [{"start": 0, "surface": "asphalt", "bigRoad": false, "oneWay": false, "steps": false}]}]],
        "climb_m": 0, "places": ["Heimatdorf"],
    })
}
