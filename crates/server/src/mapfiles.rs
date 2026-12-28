//! The files the browser plans with: map, road network, terrain, place search. They are read in blocks from a
//! folder of this server, with ranges, so nobody has to load a whole file.

use crate::error::{Error, Result};
use bytes::Bytes;
use futures::{Stream, StreamExt};
use std::path::{Path, PathBuf};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

/// How much is read at once.
pub const BLOCK: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Meta {
    pub size: u64,
    pub etag: String,
}

/// `map/detail-33-21.pmtiles`: plain names only, so an address never leaves the folder.
pub fn valid_name(name: &str) -> bool {
    let parts: Vec<&str> = name.split('/').collect();
    parts.len() <= 4
        && name.len() <= 200
        && parts.iter().all(|p| {
            !p.is_empty()
                && !p.starts_with('.')
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        })
}

fn unreadable(e: std::io::Error) -> Error {
    Error::Internal(format!("map files: {e}"))
}

#[derive(Clone)]
pub struct Folder(pub PathBuf);

impl Folder {
    pub async fn meta(&self, name: &str) -> Result<Option<Meta>> {
        // Links could point anywhere; the folder may only hold real files.
        let mut path = self.0.clone();
        for part in name.split('/') {
            path.push(part);
            match tokio::fs::symlink_metadata(&path).await {
                Ok(m) if m.file_type().is_symlink() => return Ok(None),
                Ok(_) => {}
                Err(_) => return Ok(None),
            }
        }
        let m = tokio::fs::metadata(&path).await.map_err(unreadable)?;
        if !m.is_file() {
            return Ok(None);
        }
        let changed = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis());
        Ok(Some(Meta {
            size: m.len(),
            etag: format!("{:x}-{changed:x}", m.len()),
        }))
    }

    pub async fn read(&self, name: &str, start: u64, length: u64) -> Result<Bytes> {
        let mut file = tokio::fs::File::open(self.0.join(Path::new(name)))
            .await
            .map_err(unreadable)?;
        file.seek(std::io::SeekFrom::Start(start))
            .await
            .map_err(unreadable)?;
        let mut content = Vec::with_capacity(length as usize);
        file.take(length)
            .read_to_end(&mut content)
            .await
            .map_err(unreadable)?;
        if content.len() as u64 != length {
            return Err(Error::Internal(format!(
                "map files: {name} is shorter than expected"
            )));
        }
        Ok(content.into())
    }
}

#[derive(Clone)]
pub struct MapFiles {
    folder: Folder,
}

impl MapFiles {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder: Folder(folder),
        }
    }

    pub async fn meta(&self, name: &str) -> Result<Meta> {
        if !valid_name(name) {
            return Err(Error::NotFound);
        }
        self.folder.meta(name).await?.ok_or(Error::NotFound)
    }

    /// The bytes `start..end`, block by block.
    pub fn stream(
        &self,
        name: String,
        start: u64,
        end: u64,
    ) -> impl Stream<Item = Result<Bytes>> + Send + 'static {
        let folder = self.folder.clone();
        futures::stream::iter(start / BLOCK..end.div_ceil(BLOCK)).then(move |block| {
            let (folder, name) = (folder.clone(), name.clone());
            async move {
                let from = start.max(block * BLOCK);
                let to = end.min((block + 1) * BLOCK);
                folder.read(&name, from, to - from).await
            }
        })
    }
}

/// What a `Range` header asks for.
#[derive(Debug, PartialEq)]
pub enum Range {
    All,
    Part(u64, u64),
    Impossible,
}

/// One range; several at once, or something else than bytes, count as no wish at all (RFC 9110 allows that).
pub fn parse_range(header: Option<&str>, size: u64) -> Range {
    let Some((from, to)) = header
        .and_then(|h| h.trim().strip_prefix("bytes="))
        .filter(|r| !r.contains(','))
        .and_then(|r| r.split_once('-'))
    else {
        return Range::All;
    };
    let number = |t: &str| t.trim().parse::<u64>();
    let (start, end) = match (
        from.trim().is_empty(),
        number(from),
        to.trim().is_empty(),
        number(to),
    ) {
        (true, _, false, Ok(last)) => (size.saturating_sub(last), size),
        (false, Ok(start), true, _) => (start, size),
        (false, Ok(start), false, Ok(end)) if end >= start => {
            (start, end.saturating_add(1).min(size))
        }
        _ => return Range::All,
    };
    if start >= size || start >= end {
        Range::Impossible
    } else {
        Range::Part(start, end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_inside() {
        for good in [
            "manifest.json",
            "map/detail-33-21.pmtiles",
            "roads/E10_N50.rd5",
        ] {
            assert!(valid_name(good), "{good}");
        }
        for bad in [
            "",
            "/etc/passwd",
            "../x",
            "map/../x",
            "map//x",
            ".env",
            "map/.x",
            "a\\b",
            "a%2fb",
            "a/b/c/d/e",
            "ä",
        ] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    #[test]
    fn ranges() {
        assert_eq!(parse_range(None, 10), Range::All);
        assert_eq!(parse_range(Some("bytes=0-3"), 10), Range::Part(0, 4));
        assert_eq!(parse_range(Some("bytes=4-"), 10), Range::Part(4, 10));
        assert_eq!(parse_range(Some("bytes=-4"), 10), Range::Part(6, 10));
        assert_eq!(parse_range(Some("bytes=-40"), 10), Range::Part(0, 10));
        assert_eq!(parse_range(Some("bytes=4-400"), 10), Range::Part(4, 10));
        assert_eq!(parse_range(Some("bytes=10-"), 10), Range::Impossible);
        assert_eq!(parse_range(Some("bytes=-0"), 10), Range::Impossible);
        assert_eq!(
            parse_range(Some("bytes=0-18446744073709551615"), 10),
            Range::Part(0, 10)
        );
        for odd in [
            "bytes=5-4",
            "bytes=0-1,3-4",
            "lines=1-2",
            "bytes=a-b",
            "bytes=-",
        ] {
            assert_eq!(parse_range(Some(odd), 10), Range::All, "{odd}");
        }
    }
}
