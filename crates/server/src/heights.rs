//! Climbing along a route. The same method as app/src/planner/heights.ts, so that a route planned here and one planned
//! in the app say the same: terrain at zoom 11, a height every 20 m, ups and downs under 5 m are noise.

use crate::drawing::{Coordinate, distance};
use crate::error::{Error, Result};
use crate::mapfiles::{Found, MapFiles};
use image_webp::WebPDecoder;
use pmtiles::{
    AsyncBackend, AsyncPmTilesReader, BackendResponse, PmtError, PmtResult, TileCoord, TileId,
};
use std::collections::HashMap;
use std::io::Cursor;

const FILE: &str = "terrain/terrain.pmtiles";
const ZOOM: u8 = 11;
const SIZE: i64 = 512;
const STEP_M: f64 = 20.0;
const THRESHOLD_M: f64 = 5.0;
/// A road this far above or below the ground is a bridge or a tunnel.
const JUMP_M: f64 = 20.0;

struct Terrain {
    files: MapFiles,
    found: Found,
}

impl AsyncBackend for Terrain {
    async fn read(&self, offset: u64, length: usize) -> PmtResult<BackendResponse> {
        let end = (offset + length as u64).min(self.found.meta.size);
        let bytes = self.files.read(FILE, &self.found, offset, end).await;
        bytes
            .map(|b| BackendResponse::new(b.into()))
            .map_err(|e| PmtError::Reading(std::io::Error::other(format!("{e:?}"))))
    }
}

/// Heights of a tile in metres, row by row.
fn decode(image: &[u8]) -> Option<Vec<f32>> {
    let mut webp = WebPDecoder::new(Cursor::new(image)).ok()?;
    if webp.dimensions() != (SIZE as u32, SIZE as u32) {
        return None;
    }
    let channels = if webp.has_alpha() { 4 } else { 3 };
    let mut pixels = vec![0; webp.output_buffer_size()?];
    webp.read_image(&mut pixels).ok()?;
    let height =
        |p: &[u8]| f32::from(p[0]) * 256.0 + f32::from(p[1]) + f32::from(p[2]) / 256.0 - 32768.0;
    Some(pixels.chunks_exact(channels).map(height).collect())
}

/// Places every 20 m along the line.
fn resample(line: &[Coordinate]) -> Vec<Coordinate> {
    let mut samples: Vec<Coordinate> = line.first().copied().into_iter().collect();
    let mut carry = 0.0;
    for pair in line.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let length = distance((a.0, a.1), (b.0, b.1));
        let mut at = STEP_M - carry;
        while at <= length {
            let t = at / length;
            let height = a.2.zip(b.2).map(|(a, b)| a + t * (b - a));
            samples.push((a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1), height));
            at += STEP_M;
        }
        carry = length - (at - STEP_M);
    }
    samples
}

/// Heights between the four closest points of the terrain grid.
async fn ground(terrain: Terrain, places: &[Coordinate]) -> Result<Vec<Option<f64>>> {
    let failed = |e: PmtError| Error::Internal(format!("terrain: {e}"));
    let reader = AsyncPmTilesReader::try_from_source(terrain)
        .await
        .map_err(failed)?;
    let count = f64::from(1u32 << ZOOM) * SIZE as f64;
    let mut tiles: HashMap<(i64, i64), Option<Vec<f32>>> = HashMap::new();
    let mut heights = Vec::with_capacity(places.len());
    for &(lon, lat, _) in places {
        let x = (lon + 180.0) / 360.0 * count - 0.5;
        let y = (1.0 - lat.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * count - 0.5;
        let (left, top) = (x.floor(), y.floor());
        let mut height = Some(0.0);
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (px, py) = (left as i64 + dx, top as i64 + dy);
            let key = (px.div_euclid(SIZE), py.div_euclid(SIZE));
            if let std::collections::hash_map::Entry::Vacant(free) = tiles.entry(key) {
                let tile = match TileCoord::new(ZOOM, key.0 as u32, key.1 as u32) {
                    Ok(at) => reader
                        .get_tile_decompressed(TileId::from(at))
                        .await
                        .map_err(failed)?,
                    Err(_) => None,
                };
                free.insert(tile.and_then(|t| decode(&t)));
            }
            let share = |d: i64, f: f64| if d == 1 { f } else { 1.0 - f };
            let weight = share(dx, x - left) * share(dy, y - top);
            let at = (py.rem_euclid(SIZE) * SIZE + px.rem_euclid(SIZE)) as usize;
            height = height
                .zip(tiles[&key].as_ref())
                .map(|(sum, tile)| sum + f64::from(tile[at]) * weight);
        }
        heights.push(height);
    }
    Ok(heights)
}

/// Terrain height, except where the road is far above or below it.
fn combine(ground: Option<f64>, network: Option<f64>) -> Option<f64> {
    match (ground, network) {
        (Some(g), Some(n)) if (g - n).abs() > JUMP_M => Some(n),
        (g, n) => g.or(n),
    }
}

/// A straight line through places nobody knows the height of, a level one at the ends.
fn fill_gaps(heights: &[Option<f64>]) -> Option<Vec<f64>> {
    let known: Vec<(usize, f64)> = heights
        .iter()
        .enumerate()
        .filter_map(|(i, h)| h.map(|h| (i, h)))
        .collect();
    let (first, last) = (*known.first()?, *known.last()?);
    let mut filled = vec![first.1; first.0];
    for pair in known.windows(2) {
        let ((from, a), (to, b)) = (pair[0], pair[1]);
        filled.extend((from..to).map(|i| a + (i - from) as f64 / (to - from) as f64 * (b - a)));
    }
    filled.resize(heights.len(), last.1);
    Some(filled)
}

/// Running mean over five values, fewer at the ends.
fn smooth(values: &[f64]) -> Vec<f64> {
    (0..values.len())
        .map(|i| {
            let near = &values[i.saturating_sub(2)..(i + 3).min(values.len())];
            near.iter().sum::<f64>() / near.len() as f64
        })
        .collect()
}

/// Sum of all climbs, ignoring ups and downs smaller than the threshold.
fn climb(heights: &[f64]) -> f64 {
    let Some(&start) = heights.first() else {
        return 0.0;
    };
    let (mut total, mut low, mut high, mut is_climbing) = (0.0, start, start, false);
    for &height in heights {
        if is_climbing {
            if height > high {
                high = height;
            } else if high - height >= THRESHOLD_M {
                total += high - low;
                low = height;
                is_climbing = false;
            }
        } else if height < low {
            low = height;
        } else if height - low >= THRESHOLD_M {
            high = height;
            is_climbing = true;
        }
    }
    if is_climbing {
        total + high - low
    } else {
        total
    }
}

/// The height every 20 m along a line, smoothed.
pub struct Profile {
    pub climb_m: u32,
    heights: Vec<f64>,
}

impl Profile {
    /// The steepest 100 m uphill, in percent.
    pub fn steepest_percent(&self) -> u32 {
        const OVER: usize = 5;
        let rises = self.heights.windows(OVER + 1).map(|w| w[OVER] - w[0]);
        (rises.fold(0.0, f64::max) / (OVER as f64 * STEP_M) * 100.0).round() as u32
    }
}

/// Metres of climbing; none when no height is known at all.
pub async fn climbing(files: &MapFiles, line: &[Coordinate]) -> Result<Option<u32>> {
    Ok(profile(files, line).await?.map(|p| p.climb_m))
}

pub async fn profile(files: &MapFiles, line: &[Coordinate]) -> Result<Option<Profile>> {
    let samples = resample(line);
    let ground = match files.find(FILE).await {
        Ok(found) => {
            let files = files.clone();
            ground(Terrain { files, found }, &samples).await?
        }
        Err(Error::NotFound) => vec![None; samples.len()],
        Err(e) => return Err(e),
    };
    let heights: Vec<Option<f64>> = ground
        .into_iter()
        .zip(&samples)
        .map(|(g, s)| combine(g, s.2))
        .collect();
    Ok(fill_gaps(&heights).map(|h| {
        let heights = smooth(&h);
        Profile {
            climb_m: climb(&heights).round() as u32,
            heights,
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_ups_and_downs_do_not_count() {
        assert_eq!(climb(&[100.0, 104.0, 100.0, 104.0]), 0.0);
        assert_eq!(climb(&[100.0, 120.0, 117.0, 130.0, 100.0, 110.0]), 40.0);
        assert_eq!(climb(&[]), 0.0);
    }

    #[test]
    fn gaps_are_bridged_and_tunnels_follow_the_road() {
        let h = [None, Some(10.0), None, Some(20.0), None];
        assert_eq!(fill_gaps(&h).unwrap(), [10.0, 10.0, 15.0, 20.0, 20.0]);
        assert!(fill_gaps(&[None, None]).is_none());
        assert_eq!(combine(Some(900.0), Some(500.0)), Some(500.0));
        assert_eq!(combine(Some(510.0), Some(500.0)), Some(510.0));
        assert_eq!(combine(None, Some(500.0)), Some(500.0));
    }

    #[test]
    fn the_steepest_hundred_metres_count() {
        let heights = [0.0, 0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 10.0, 0.0];
        let profile = Profile {
            climb_m: 10,
            heights: heights.to_vec(),
        };
        assert_eq!(profile.steepest_percent(), 10);
    }

    #[test]
    fn a_place_every_twenty_metres() {
        // 0.001 degrees of latitude are 111.2 m, so two pieces make 222.4 m.
        let line = [
            (10.0, 50.0, Some(0.0)),
            (10.0, 50.001, Some(100.0)),
            (10.0, 50.002, None),
        ];
        let samples = resample(&line);
        assert_eq!(samples.len(), 12);
        assert!((samples[5].2.unwrap() - 89.9).abs() < 0.1);
        assert_eq!(samples[6].2, None);
    }
}
