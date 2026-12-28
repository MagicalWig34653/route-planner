//! Which parts of the road network a route will most likely need, so they can be
//! loaded in parallel before the search starts.

use std::sync::Arc;

use brouter_mapaccess::error::Result;
use brouter_mapaccess::source::{SegmentSource, segment_base_name};

const KM_PER_DEGREE: f64 = 111.2;

/// Byte range inside one road network file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByteRange {
    pub file: String,
    pub offset: u64,
    pub length: u64,
}

/// Cell indexes `(x, y)` at `1/divisor` degree, counted from 180 W / 90 S, whose centre
/// lies within `width_km` of the straight line between two points given as (lon, lat).
pub fn cells_near_line(from: (f64, f64), to: (f64, f64), width_km: f64, divisor: i32) -> Vec<(i32, i32)> {
    let div = f64::from(divisor);
    let shrink = ((from.1 + to.1) / 2.0).to_radians().cos();
    let km = |p: (f64, f64)| (p.0 * KM_PER_DEGREE * shrink, p.1 * KM_PER_DEGREE);
    let (a, b) = (km(from), km(to));
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let square = dx * dx + dy * dy;
    // Half a cell diagonal, so a cell that is only touched counts too.
    let reach = width_km + 0.5 * KM_PER_DEGREE / div * (1.0 + shrink * shrink).sqrt();
    let (margin_x, margin_y) = (reach / (KM_PER_DEGREE * shrink), reach / KM_PER_DEGREE);
    let index = |value: f64, origin: f64| ((value + origin) * div).floor() as i32;
    let mut cells = Vec::new();
    for y in index(from.1.min(to.1) - margin_y, 90.0)..=index(from.1.max(to.1) + margin_y, 90.0) {
        for x in index(from.0.min(to.0) - margin_x, 180.0)..=index(from.0.max(to.0) + margin_x, 180.0) {
            let p = km(((f64::from(x) + 0.5) / div - 180.0, (f64::from(y) + 0.5) / div - 90.0));
            let t = if square > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / square).clamp(0.0, 1.0) } else { 0.0 };
            if (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy) <= reach {
                cells.push((x, y));
            }
        }
    }
    cells
}

/// Byte ranges of all cells near the line, neighbours joined.
pub fn ranges_near_line(
    source: &Arc<dyn SegmentSource>,
    from: (f64, f64),
    to: (f64, f64),
    width_km: f64,
    version: Option<i16>,
) -> Result<Vec<ByteRange>> {
    const DIVISOR: i32 = 32;
    let mut ranges: Vec<ByteRange> = Vec::new();
    let mut cells = cells_near_line(from, to, width_km, DIVISOR);
    cells.sort_by_key(|&(x, y)| (x.div_euclid(DIVISOR), y.div_euclid(DIVISOR), y, x));
    for (x, y) in cells {
        let (lon, lat) = (x.div_euclid(DIVISOR), y.div_euclid(DIVISOR));
        let Some(square) = source.open_osm_file(lon, lat, version)? else { continue };
        if !square.has_data() {
            continue;
        }
        let (base, ends) = square.sub_tile_layout();
        let cell = square.sub_idx(x, y);
        let start = if cell == 0 { ends.len() as u32 * 4 } else { ends[cell - 1] };
        let (offset, length) = (base + u64::from(start), u64::from(ends[cell] - start));
        if length == 0 {
            continue;
        }
        let file = segment_base_name(lon, lat);
        match ranges.last_mut() {
            Some(last) if last.file == file && last.offset + last.length == offset => last.length += length,
            _ => ranges.push(ByteRange { file, offset, length }),
        }
    }
    Ok(ranges)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell_of(p: (f64, f64)) -> (i32, i32) {
        (((p.0 + 180.0) * 32.0).floor() as i32, ((p.1 + 90.0) * 32.0).floor() as i32)
    }

    #[test]
    fn covers_both_ends_and_the_middle() {
        let (from, to) = ((10.6, 51.8), (11.4, 52.1));
        let cells = cells_near_line(from, to, 2.0, 32);
        for p in [from, to, (11.0, 51.95)] {
            assert!(cells.contains(&cell_of(p)), "missing {p:?}");
        }
    }

    #[test]
    fn leaves_out_what_is_far_away() {
        let cells = cells_near_line((10.6, 51.8), (11.4, 51.8), 5.0, 32);
        assert!(!cells.contains(&cell_of((11.0, 51.95))));
    }

    #[test]
    fn same_start_and_end_gives_a_small_disc() {
        let cells = cells_near_line((10.6, 51.8), (10.6, 51.8), 3.0, 32);
        assert!((4..=30).contains(&cells.len()), "{}", cells.len());
    }
}
