//! Road network files in a folder, for the command line tools and tests.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use brouter_mapaccess::error::{MapAccessError, Result};
use serde_json::Value;

use crate::source::RangeFetcher;

pub struct Folder(pub PathBuf);

/// Test data keeps only some ranges of a file, see `bench/server.mjs` for the layout.
fn read_part(path: &Path, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
    let mut file = File::open(path)?;
    let mut length = [0; 4];
    file.read_exact(&mut length)?;
    let mut header = vec![0; u32::from_le_bytes(length) as usize];
    file.read_exact(&mut header)?;
    let header: Value = serde_json::from_slice(&header)?;
    let mut at = file.stream_position()?;
    let end = offset + buf.len() as u64;
    for range in header["ranges"].as_array().into_iter().flatten() {
        let (start, count) = (
            range[0].as_u64().unwrap_or(0),
            range[1].as_u64().unwrap_or(0),
        );
        let (from, to) = (offset.max(start), end.min(start + count));
        if from < to {
            file.seek(SeekFrom::Start(at + from - start))?;
            file.read_exact(&mut buf[(from - offset) as usize..(to - offset) as usize])?;
        }
        at += count;
    }
    Ok(())
}

impl RangeFetcher for Folder {
    fn size(&self, name: &str) -> Option<u64> {
        if let Ok(whole) = self.0.join(format!("{name}.rd5")).metadata() {
            return Some(whole.len());
        }
        let mut file = File::open(self.0.join(format!("{name}.rd5.part"))).ok()?;
        let mut length = [0; 4];
        file.read_exact(&mut length).ok()?;
        let mut header = vec![0; u32::from_le_bytes(length) as usize];
        file.read_exact(&mut header).ok()?;
        serde_json::from_slice::<Value>(&header).ok()?["size"].as_u64()
    }

    fn read(&self, name: &str, offset: u64, buf: &mut [u8]) -> Result<()> {
        let whole = self.0.join(format!("{name}.rd5"));
        let mut read = || {
            if !whole.exists() {
                return read_part(&self.0.join(format!("{name}.rd5.part")), offset, buf);
            }
            let mut file = File::open(&whole)?;
            file.seek(SeekFrom::Start(offset))?;
            file.read_exact(buf)
        };
        read().map_err(|e| MapAccessError::CorruptFile {
            file: name.to_owned(),
            detail: e.to_string(),
        })
    }
}
