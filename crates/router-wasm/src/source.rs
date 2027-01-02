//! Road network source that reads byte ranges on demand instead of whole 5x5 degree files.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

use brouter_mapaccess::error::Result;
use brouter_mapaccess::osm_file::OsmFile;
use brouter_mapaccess::physical_file::PhysicalFile;
use brouter_mapaccess::source::{SegmentBounds, SegmentReader, SegmentSource, segment_base_name};

/// Where the bytes come from: the web worker's cache in the browser, files in tests.
pub trait RangeFetcher: Send + Sync {
    /// Total file size, or `None` if there is no such file.
    fn size(&self, name: &str) -> Option<u64>;
    fn read(&self, name: &str, offset: u64, buf: &mut [u8]) -> Result<()>;
}

struct RangeReader {
    name: String,
    size: u64,
    fetcher: Arc<dyn RangeFetcher>,
}

impl fmt::Debug for RangeReader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RangeReader({}, {} bytes)", self.name, self.size)
    }
}

impl SegmentReader for RangeReader {
    fn name(&self) -> &str {
        &self.name
    }
    fn len(&self) -> u64 {
        self.size
    }
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        self.fetcher.read(&self.name, offset, buf)
    }
}

/// Keeps parsed file headers and degree-square indexes across routes. The raw
/// bytes are cached one level below, by the fetcher.
pub struct RangeSource {
    fetcher: Arc<dyn RangeFetcher>,
    files: Mutex<HashMap<String, Option<Arc<PhysicalFile>>>>,
    squares: Mutex<HashMap<(i32, i32), Option<Arc<OsmFile>>>>,
}

impl fmt::Debug for RangeSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RangeSource")
    }
}

impl RangeSource {
    pub fn new(fetcher: Arc<dyn RangeFetcher>) -> Self {
        Self {
            fetcher,
            files: Mutex::default(),
            squares: Mutex::default(),
        }
    }
}

impl SegmentSource for RangeSource {
    fn open_segment(&self, base_name: &str) -> Result<Option<Arc<dyn SegmentReader>>> {
        Ok(self.fetcher.size(base_name).map(|size| {
            Arc::new(RangeReader {
                name: base_name.to_owned(),
                size,
                fetcher: Arc::clone(&self.fetcher),
            }) as Arc<dyn SegmentReader>
        }))
    }

    fn list_segments(&self) -> Vec<SegmentBounds> {
        Vec::new()
    }

    fn open_physical_file(
        &self,
        base_name: &str,
        version: Option<i16>,
    ) -> Result<Option<Arc<PhysicalFile>>> {
        if let Some(known) = self.files.lock().unwrap().get(base_name) {
            return Ok(known.clone());
        }
        let file = match self.open_segment(base_name)? {
            Some(reader) => Some(Arc::new(PhysicalFile::open(reader, version)?)),
            None => None,
        };
        self.files
            .lock()
            .unwrap()
            .insert(base_name.to_owned(), file.clone());
        Ok(file)
    }

    fn open_osm_file(
        &self,
        lon_degree: i32,
        lat_degree: i32,
        version: Option<i16>,
    ) -> Result<Option<Arc<OsmFile>>> {
        let key = (lon_degree, lat_degree);
        if let Some(known) = self.squares.lock().unwrap().get(&key) {
            return Ok(known.clone());
        }
        let square =
            match self.open_physical_file(&segment_base_name(lon_degree, lat_degree), version)? {
                Some(file) => Some(Arc::new(OsmFile::open(&file, lon_degree, lat_degree)?)),
                None => None,
            };
        self.squares.lock().unwrap().insert(key, square.clone());
        Ok(square)
    }
}
