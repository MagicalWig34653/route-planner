//! Cuts test data out of a road network file: keeps the indexes and the cells inside a box.
//! Usage: cut_roads <file.rd5> <west> <south> <east> <north> <out.rd5.part>
//! The layout of part files is described in bench/server.mjs.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use brouter_mapaccess::error::{MapAccessError, Result};
use brouter_mapaccess::source::SegmentSource;
use router_wasm::{
    engine,
    source::{RangeFetcher, RangeSource},
};
use serde_json::json;

const CELLS_PER_DEGREE: i32 = 32;

struct OneFile(PathBuf);

impl RangeFetcher for OneFile {
    fn size(&self, name: &str) -> Option<u64> {
        (self.0.file_stem()?.to_str()? == name).then(|| self.0.metadata().ok().map(|m| m.len()))?
    }
    fn read(&self, name: &str, offset: u64, buf: &mut [u8]) -> Result<()> {
        read_at(&self.0, offset, buf).map_err(|e| MapAccessError::CorruptFile {
            file: name.to_owned(),
            detail: e.to_string(),
        })
    }
}

fn read_at(path: &Path, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    file.read_exact(buf)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, west, south, east, north, out] = args.as_slice() else {
        panic!("see the usage note in the source")
    };
    let path = PathBuf::from(file);
    let cell = |value: &String, origin: f64| {
        ((value.parse::<f64>().unwrap() + origin) * f64::from(CELLS_PER_DEGREE)).floor() as i32
    };
    let source = RangeSource::new(Arc::new(OneFile(path.clone())));
    let version = engine::lookups().unwrap().lookup_version;
    let size = path.metadata().unwrap().len();
    // file header with the 25 degree squares and, at the very end, their checksums
    let mut ranges: Vec<(u64, u64)> = vec![(0, 200), (size - 4096, 4096)];
    for y in cell(south, 90.0)..=cell(north, 90.0) {
        for x in cell(west, 180.0)..=cell(east, 180.0) {
            let (lon, lat) = (
                x.div_euclid(CELLS_PER_DEGREE),
                y.div_euclid(CELLS_PER_DEGREE),
            );
            let Some(square) = source.open_osm_file(lon, lat, Some(version)).unwrap() else {
                continue;
            };
            if !square.has_data() {
                continue;
            }
            let (base, ends) = square.sub_tile_layout();
            let index = square.sub_idx(x, y);
            let first = ends.len() as u64 * 4;
            let start = if index == 0 {
                first
            } else {
                u64::from(ends[index - 1])
            };
            ranges.push((base, first));
            ranges.push((base + start, u64::from(ends[index]) - start));
        }
    }
    ranges.sort_unstable();
    ranges.dedup();
    let mut merged: Vec<(u64, u64)> = Vec::new();
    for (offset, length) in ranges.into_iter().filter(|r| r.1 > 0) {
        match merged.last_mut() {
            Some(last) if last.0 + last.1 >= offset => {
                last.1 = last.1.max(offset + length - last.0)
            }
            _ => merged.push((offset, length)),
        }
    }
    let header = json!({ "size": size, "ranges": merged }).to_string();
    fs::create_dir_all(Path::new(out).parent().unwrap()).unwrap();
    let mut target = File::create(out).unwrap();
    target
        .write_all(&(header.len() as u32).to_le_bytes())
        .unwrap();
    target.write_all(header.as_bytes()).unwrap();
    for (offset, length) in &merged {
        let mut bytes = vec![0; *length as usize];
        read_at(&path, *offset, &mut bytes).unwrap();
        target.write_all(&bytes).unwrap();
    }
    println!(
        "{} ranges, {} bytes",
        merged.len(),
        merged.iter().map(|r| r.1).sum::<u64>()
    );
}
