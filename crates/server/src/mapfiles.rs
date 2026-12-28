//! The files the browser plans with: map, road network, terrain, place search. They are read in blocks from a
//! folder of this server or from S3, with ranges, so nobody has to load a whole file.

use crate::blockcache::BlockCache;
use crate::config::Config;
use crate::crypto::digest;
use crate::error::{Error, Result};
use crate::storage::Storage;
use bytes::Bytes;
use futures::{Stream, StreamExt, TryStreamExt};
use object_store::aws::AmazonS3;
use object_store::{GetOptions, ObjectStore, ObjectStoreExt, path::Path as ObjectPath};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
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

/// Where map files are kept inside the bucket.
pub const PREFIX: &str = "map-data";
/// How long an answer from S3 about size and version of a file counts.
const META_SECONDS: u64 = 60;
const MAX_METAS: usize = 10_000;

/// A file as it was when somebody asked for it; what is sent belongs to this version or breaks off.
#[derive(Clone)]
pub struct Found {
    pub meta: Meta,
    source: Source,
}

#[derive(Clone)]
enum Source {
    Folder,
    /// The store and the version as S3 calls it.
    S3(Arc<AmazonS3>, String),
}

struct Known {
    asked: Instant,
    store: Arc<AmazonS3>,
    found: Option<Found>,
}

#[derive(Clone)]
pub struct MapFiles {
    folder: Folder,
    storage: Storage,
    cache: Arc<BlockCache>,
    known: Arc<Mutex<HashMap<String, Known>>>,
}

pub fn s3_failed(e: object_store::Error) -> Error {
    tracing::error!("s3: {e}");
    Error::Unavailable("Der Speicher für die Karten antwortet gerade nicht.".into())
}

pub async fn s3_meta(store: &AmazonS3, name: &str) -> Result<Option<(Meta, String)>> {
    let path = ObjectPath::from(format!("{PREFIX}/{name}"));
    match store.head(&path).await {
        Ok(o) => {
            let version = o
                .e_tag
                .clone()
                .unwrap_or_else(|| o.last_modified.timestamp_millis().to_string());
            let etag = digest(&format!("{version} {}", o.size))[..32].to_owned();
            Ok(Some((
                Meta { size: o.size, etag },
                o.e_tag.unwrap_or_default(),
            )))
        }
        Err(object_store::Error::NotFound { .. }) => Ok(None),
        Err(e) => Err(s3_failed(e)),
    }
}

impl MapFiles {
    pub fn new(config: &Config, storage: Storage) -> Self {
        Self {
            folder: Folder(config.data_dir.clone()),
            storage,
            cache: Arc::new(BlockCache::open(&config.cache_dir, config.cache_mb * BLOCK)),
            known: Arc::default(),
        }
    }

    pub async fn find(&self, name: &str) -> Result<Found> {
        if !valid_name(name) {
            return Err(Error::NotFound);
        }
        let state = self.storage.state().await?;
        match &state.s3 {
            Some(store) if state.map_in_s3 => self.find_in_s3(store, name).await?,
            _ => self.folder.meta(name).await?.map(|meta| Found {
                meta,
                source: Source::Folder,
            }),
        }
        .ok_or(Error::NotFound)
    }

    async fn find_in_s3(&self, store: &Arc<AmazonS3>, name: &str) -> Result<Option<Found>> {
        {
            let known = self.known.lock().expect("no panics while locked");
            if let Some(k) = known.get(name)
                && k.asked.elapsed().as_secs() < META_SECONDS
                && Arc::ptr_eq(&k.store, store)
            {
                return Ok(k.found.clone());
            }
        }
        let found = s3_meta(store, name).await?.map(|(meta, version)| Found {
            meta,
            source: Source::S3(store.clone(), version),
        });
        let mut known = self.known.lock().expect("no panics while locked");
        // Names that do not exist are remembered as well, but nobody may fill the memory with them.
        if known.len() >= MAX_METAS {
            known.clear();
        }
        known.insert(
            name.to_owned(),
            Known {
                asked: Instant::now(),
                store: store.clone(),
                found: found.clone(),
            },
        );
        Ok(found)
    }

    /// The bytes `start..end`, block by block.
    pub fn stream(
        &self,
        name: String,
        found: Found,
        start: u64,
        end: u64,
    ) -> impl Stream<Item = Result<Bytes>> + Send + 'static {
        let files = self.clone();
        futures::stream::iter(start / BLOCK..end.div_ceil(BLOCK)).then(move |block| {
            let (files, name, found) = (files.clone(), name.clone(), found.clone());
            async move {
                let first = block * BLOCK;
                let from = start.max(first);
                let to = end.min(first + BLOCK);
                match &found.source {
                    Source::Folder => files.folder.read(&name, from, to - from).await,
                    Source::S3(store, version) => {
                        let whole = files
                            .block(store, version, &name, &found.meta, first)
                            .await?;
                        Ok(whole.slice((from - first) as usize..(to - first) as usize))
                    }
                }
            }
        })
    }

    /// The bytes `start..end` in one piece.
    pub async fn read(&self, name: &str, found: &Found, start: u64, end: u64) -> Result<Vec<u8>> {
        let parts = self.stream(name.to_owned(), found.clone(), start, end);
        parts
            .try_fold(Vec::new(), async |mut all, part| {
                all.extend_from_slice(&part);
                Ok(all)
            })
            .await
    }

    async fn block(
        &self,
        store: &AmazonS3,
        version: &str,
        name: &str,
        meta: &Meta,
        first: u64,
    ) -> Result<Bytes> {
        let last = meta.size.min(first + BLOCK);
        let key = format!(
            "{}-{first:x}",
            &digest(&format!("{name} {}", meta.etag))[..32]
        );
        let load = async {
            let options = GetOptions {
                range: Some((first..last).into()),
                if_match: (!version.is_empty()).then(|| version.to_owned()),
                ..Default::default()
            };
            let path = ObjectPath::from(format!("{PREFIX}/{name}"));
            let loaded = async { store.get_opts(&path, options).await?.bytes().await }.await;
            match loaded {
                Ok(b) if b.len() as u64 == last - first => Ok(b),
                Ok(_) => Err(Error::Internal(format!(
                    "s3: {name} is shorter than expected"
                ))),
                Err(e) => {
                    // Probably replaced: the next request asks again what is there.
                    self.known
                        .lock()
                        .expect("no panics while locked")
                        .remove(name);
                    Err(s3_failed(e))
                }
            }
        };
        self.cache.get(key, load).await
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
