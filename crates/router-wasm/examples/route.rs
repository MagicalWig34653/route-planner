//! Routes on the command line: one JSON object per input line,
//! `{"name": "...", "bike": "road", "points": [[lon, lat], ...]}`, result added to it.
//! `"avoid_big_roads": false` allows trunk and primary roads. With `--tags` the raw tags are added too.
//! Usage: route <folder with .rd5 files> [--tags] < routes.jsonl

use std::sync::Arc;

use router_wasm::{
    engine::{self, Preferences},
    folder::Folder,
    source::RangeSource,
};
use serde_json::{Value, json};

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("folder with .rd5 files")
        .into();
    let with_tags = std::env::args().any(|arg| arg == "--tags");
    let source = Arc::new(RangeSource::new(Arc::new(Folder(path))));
    for line in std::io::stdin().lines() {
        let mut job: Value =
            serde_json::from_str(&line.unwrap()).expect("one JSON object per line");
        let points: Vec<(f64, f64)> = job["points"]
            .as_array()
            .expect("points")
            .iter()
            .map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap()))
            .collect();
        let wish = Preferences {
            bike: job["bike"].as_str().unwrap_or("road").parse().unwrap(),
            avoid_big_roads: job["avoid_big_roads"].as_bool().unwrap_or(true),
            paved_only: job["paved_only"].as_bool().unwrap_or(false),
        };
        job["route"] = engine::route(source.clone(), &points, wish, None)
            .unwrap_or_else(|e| json!({ "error": e }));
        if with_tags && let Ok(track) = engine::find(source.clone(), &points, wish, None) {
            job["tags"] = json!(engine::stretches(&track));
        }
        println!("{job}");
    }
}
