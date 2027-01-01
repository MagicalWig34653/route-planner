//! JavaScript interface. The worker provides two functions on `globalThis`:
//! `roadFileSize(name)` and `readRoadBytes(name, offset, length)`.

use std::sync::{Arc, OnceLock};

use brouter_mapaccess::error::{MapAccessError, Result};
use brouter_mapaccess::source::SegmentSource;
use wasm_bindgen::prelude::*;

use crate::corridor::{self, Reach};
use crate::engine::{self, Preferences};
use crate::source::{RangeFetcher, RangeSource};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = roadFileSize)]
    fn road_file_size(name: &str) -> f64;
    #[wasm_bindgen(js_name = readRoadBytes, catch)]
    fn read_road_bytes(
        name: &str,
        offset: f64,
        length: u32,
    ) -> std::result::Result<js_sys::Uint8Array, JsValue>;
}

struct WorkerFetcher;

impl RangeFetcher for WorkerFetcher {
    fn size(&self, name: &str) -> Option<u64> {
        let size = road_file_size(name);
        (size > 0.0).then_some(size as u64)
    }

    fn read(&self, name: &str, offset: u64, buf: &mut [u8]) -> Result<()> {
        let failed = |detail: String| MapAccessError::CorruptFile {
            file: name.to_owned(),
            detail,
        };
        let bytes = read_road_bytes(name, offset as f64, buf.len() as u32)
            .map_err(|e| failed(format!("{e:?}")))?;
        if bytes.length() as usize != buf.len() {
            return Err(failed(format!(
                "got {} of {} bytes",
                bytes.length(),
                buf.len()
            )));
        }
        bytes.copy_to(buf);
        Ok(())
    }
}

fn source() -> Arc<dyn SegmentSource> {
    static SOURCE: OnceLock<Arc<RangeSource>> = OnceLock::new();
    Arc::clone(SOURCE.get_or_init(|| Arc::new(RangeSource::new(Arc::new(WorkerFetcher))))) as _
}

fn pairs(flat: &[f64]) -> Vec<(f64, f64)> {
    flat.chunks_exact(2).map(|p| (p[0], p[1])).collect()
}

/// Route through `points` (lon, lat, lon, lat, ...) as a JSON string.
#[wasm_bindgen]
pub fn route(
    points: &[f64],
    bike: &str,
    avoid_big_roads: bool,
) -> std::result::Result<String, JsError> {
    let wish = Preferences {
        bike: bike.parse().map_err(|e: String| JsError::new(&e))?,
        avoid_big_roads,
        paved_only: false,
    };
    engine::route(
        source(),
        &pairs(points),
        wish,
        Some(Arc::new(|| js_sys::Date::now() as u64)),
    )
    .map(|value| value.to_string())
    .map_err(|e| JsError::new(&e))
}

/// Byte ranges to load before routing, as JSON `[[file, offset, length], ...]`.
#[wasm_bindgen]
pub fn ranges_to_load(
    points: &[f64],
    stretch: f64,
    margin_km: f64,
) -> std::result::Result<String, JsError> {
    let version = engine::lookups()
        .map_err(|e| JsError::new(&e))?
        .lookup_version;
    let mut all = Vec::new();
    for pair in pairs(points).windows(2) {
        let ranges = corridor::ranges_between(
            &source(),
            pair[0],
            pair[1],
            Reach { stretch, margin_km },
            Some(version),
        )
        .map_err(|e| JsError::new(&e.to_string()))?;
        all.extend(
            ranges
                .into_iter()
                .map(|r| serde_json::json!([r.file, r.offset, r.length])),
        );
    }
    Ok(serde_json::Value::from(all).to_string())
}
