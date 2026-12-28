//! Routes on the command line: one JSON object per input line,
//! `{"name": "...", "bike": "road", "points": [[lon, lat], ...]}`, result added to it.
//! Usage: route <folder with .rd5 files> < routes.jsonl

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use brouter_mapaccess::error::{MapAccessError, Result};
use router_wasm::{engine, source::{RangeFetcher, RangeSource}};
use serde_json::{Value, json};

struct Folder {
    path: PathBuf,
    open: Mutex<HashMap<String, File>>,
}

impl RangeFetcher for Folder {
    fn size(&self, name: &str) -> Option<u64> {
        Some(self.path.join(format!("{name}.rd5")).metadata().ok()?.len())
    }
    fn read(&self, name: &str, offset: u64, buf: &mut [u8]) -> Result<()> {
        let mut open = self.open.lock().unwrap();
        let read = |file: &mut File, buf: &mut [u8]| {
            file.seek(SeekFrom::Start(offset))?;
            file.read_exact(buf)
        };
        let failed = |e: std::io::Error| MapAccessError::CorruptFile { file: name.to_owned(), detail: e.to_string() };
        if !open.contains_key(name) {
            open.insert(name.to_owned(), File::open(self.path.join(format!("{name}.rd5"))).map_err(failed)?);
        }
        read(open.get_mut(name).unwrap(), buf).map_err(failed)
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("folder with .rd5 files").into();
    let source = Arc::new(RangeSource::new(Arc::new(Folder { path, open: Mutex::default() })));
    for line in std::io::stdin().lines() {
        let mut job: Value = serde_json::from_str(&line.unwrap()).expect("one JSON object per line");
        let points: Vec<(f64, f64)> = job["points"]
            .as_array()
            .expect("points")
            .iter()
            .map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap()))
            .collect();
        let bike = job["bike"].as_str().unwrap_or("road").to_owned();
        job["route"] = engine::route(source.clone(), &points, &bike, None).unwrap_or_else(|e| json!({ "error": e }));
        println!("{job}");
    }
}
