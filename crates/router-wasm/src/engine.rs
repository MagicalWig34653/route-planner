//! Route calculation shared by the browser and the server.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use brouter_core::{OsmTrack, OutputFormat, RoutingEngine, RoutingRequest, WaypointInput};
use brouter_expressions::{CompiledProfile, LookupMetadata};
use brouter_mapaccess::source::SegmentSource;
use serde_json::{Value, json};

use crate::ways::Way;

const LOOKUPS: &str = include_str!("../profiles/lookups.dat");
const TIMEOUT_MS: u64 = 120_000;

pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

pub fn lookups() -> Result<Arc<LookupMetadata>, String> {
    static PARSED: OnceLock<Result<Arc<LookupMetadata>, String>> = OnceLock::new();
    PARSED
        .get_or_init(|| {
            LookupMetadata::parse(LOOKUPS)
                .map(Arc::new)
                .map_err(|e| e.to_string())
        })
        .clone()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bike {
    Road,
    Gravel,
}

impl std::str::FromStr for Bike {
    type Err = String;
    fn from_str(name: &str) -> Result<Self, String> {
        match name {
            "road" => Ok(Self::Road),
            "gravel" => Ok(Self::Gravel),
            other => Err(format!("unknown bike `{other}`")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preferences {
    pub bike: Bike,
    /// Use trunk and primary roads only when there is hardly another way.
    pub avoid_big_roads: bool,
    /// Keep off whatever is not described as paved, as far as there is another way. Only for proposed rounds with a
    /// road bike.
    pub paved_only: bool,
}

fn profile(wish: Preferences) -> Result<Arc<CompiledProfile>, String> {
    let (name, source) = match wish.bike {
        Bike::Road => ("road", include_str!("../profiles/road.brf")),
        Bike::Gravel => ("gravel", include_str!("../profiles/gravel.brf")),
    };
    let settings = HashMap::from([
        (
            "avoid_big_roads".to_owned(),
            wish.avoid_big_roads.to_string(),
        ),
        ("paved_only".to_owned(), wish.paved_only.to_string()),
    ]);
    CompiledProfile::compile(name, source, lookups()?, &settings, false)
        .map(Arc::new)
        .map_err(|e| e.to_string())
}

/// Finds a route through all points (lon, lat).
pub fn find(
    source: Arc<dyn SegmentSource>,
    points: &[(f64, f64)],
    wish: Preferences,
    clock: Option<Clock>,
) -> Result<OsmTrack, String> {
    let waypoints = points
        .iter()
        .enumerate()
        .map(|(i, &(lon, lat))| WaypointInput::from_lon_lat(format!("p{i}"), lon, lat))
        .collect();
    let mut request = RoutingRequest::new(waypoints);
    // The cheapest text format; the track itself is what we use.
    request.format = OutputFormat::Csv;
    request.timeout_ms = Some(TIMEOUT_MS);
    let mut engine = RoutingEngine::new(source, profile(wish)?);
    if let Some(clock) = clock {
        engine = engine.with_now_ms(clock);
    }
    engine
        .route(&request)
        .map_err(|e| e.to_string())?
        .track
        .ok_or_else(|| "no route found".to_owned())
}

/// Tags of the way each stretch runs on, as (index of its first coordinate, tags).
pub fn stretches(track: &OsmTrack) -> Vec<(usize, &str)> {
    let mut out: Vec<(usize, &str)> = Vec::new();
    // A node carries the tags of the way that leads to it.
    for (i, node) in track.nodes.iter().enumerate().skip(1) {
        let tags = node
            .message
            .as_ref()
            .and_then(|m| m.way_key_values.as_deref())
            .unwrap_or("");
        if out.last().is_none_or(|last| last.1 != tags) {
            out.push((i - 1, tags));
        }
    }
    out
}

/// Route through all points (lon, lat) as JSON. Coordinates are [lon, lat, metres or null];
/// a section holds from its `start` coordinate to the start of the next one.
pub fn route(
    source: Arc<dyn SegmentSource>,
    points: &[(f64, f64)],
    wish: Preferences,
    clock: Option<Clock>,
) -> Result<Value, String> {
    let track = find(source, points, wish, clock)?;
    let coordinates: Vec<Value> = track
        .nodes
        .iter()
        .map(|node| {
            let p = node.coord.to_lon_lat();
            let ele = if node.selev == i16::MIN {
                Value::Null
            } else {
                json!(node.elev_meters())
            };
            // The network knows places to a millionth of a degree
            json!([
                (p.lon * 1e6).round() / 1e6,
                (p.lat * 1e6).round() / 1e6,
                ele
            ])
        })
        .collect();
    let mut sections: Vec<(usize, Way)> = Vec::new();
    for (start, tags) in stretches(&track) {
        let way = Way::from_tags(tags);
        if sections.last().is_none_or(|last| last.1 != way) {
            sections.push((start, way));
        }
    }
    let sections: Vec<Value> = sections
        .into_iter()
        .map(|(start, way)| {
            json!({ "start": start, "surface": way.surface.name(), "bigRoad": way.big_road, "oneWay": way.one_way, "steps": way.steps })
        })
        .collect();
    Ok(json!({
        "distance_m": track.distance,
        "ascent_m": track.ascend,
        "coordinates": coordinates,
        "sections": sections,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{folder::Folder, source::RangeSource};
    use brouter_expressions::WayEvaluator;

    const ROAD: Preferences = Preferences {
        bike: Bike::Road,
        avoid_big_roads: true,
        paved_only: false,
    };
    const GRAVEL: Preferences = Preferences {
        bike: Bike::Gravel,
        avoid_big_roads: true,
        paved_only: false,
    };

    fn allowing_big_roads(wish: Preferences) -> Preferences {
        Preferences {
            avoid_big_roads: false,
            ..wish
        }
    }

    /// How many metres of detour one metre of this way is worth; 10,000 is impassable.
    fn cost(wish: Preferences, tags: &str) -> f32 {
        let lookups = lookups().unwrap();
        let mut data = lookups.way.new_lookup_data();
        for (key, value) in tags.split(' ').filter_map(|pair| pair.split_once('=')) {
            assert!(
                lookups
                    .way
                    .name_idx(key)
                    .is_some_and(|i| lookups.way.value_idx(i, value).is_some()),
                "unknown tag {key}={value}"
            );
            lookups.way.add_tag_to_data(key, value, &mut data);
        }
        WayEvaluator::new(profile(wish).unwrap())
            .evaluate(false, &lookups.way.encode(&data).unwrap())
            .cost_factor
    }

    #[test]
    fn big_roads_only_when_there_is_hardly_another_way() {
        for wish in [ROAD, GRAVEL] {
            let side_road = cost(wish, "highway=tertiary surface=asphalt");
            for big in [
                "highway=primary surface=asphalt",
                "highway=trunk surface=asphalt",
            ] {
                assert!(
                    cost(wish, big) >= 5.0 * side_road,
                    "{wish:?} {big} costs {}, a side road {side_road}",
                    cost(wish, big)
                );
                assert!(cost(wish, big) < 10_000.0, "still passable: {big}");
                assert!(
                    cost(allowing_big_roads(wish), big) < cost(wish, big) / 2.0,
                    "can be switched off: {big}"
                );
            }
        }
    }

    #[test]
    fn a_cycle_track_beside_a_big_road_is_fine() {
        assert!(cost(ROAD, "highway=primary surface=asphalt cycleway=track") < 2.0);
        assert!(
            cost(GRAVEL, "highway=primary surface=asphalt cycleway=track")
                < cost(GRAVEL, "highway=primary surface=asphalt") / 2.0
        );
    }

    #[test]
    fn gravel_bikes_stay_off_root_paths_and_steps() {
        let track = cost(GRAVEL, "highway=track surface=gravel tracktype=grade2");
        for path in [
            "highway=path surface=ground",
            "highway=path surface=dirt mtb:scale=1",
            "highway=path",
            "highway=path sac_scale=hiking",
            "highway=footway surface=ground",
            "highway=track tracktype=grade5 surface=mud",
        ] {
            assert!(
                cost(GRAVEL, path) >= 6.0 * track,
                "{path} costs {}, a gravel track {track}",
                cost(GRAVEL, path)
            );
        }
        for wish in [ROAD, GRAVEL] {
            assert!(cost(wish, "highway=steps") >= 1000.0);
            assert!(cost(wish, "highway=steps surface=paving_stones") >= 1000.0);
        }
        assert!(
            cost(GRAVEL, "highway=path surface=compacted bicycle=designated") < 2.0 * track,
            "built bike paths stay welcome"
        );
        assert!(cost(GRAVEL, "highway=path surface=fine_gravel") < 3.0 * track);
    }

    #[test]
    fn road_bikes_keep_to_the_through_road_in_towns() {
        let through = cost(ROAD, "highway=secondary surface=asphalt");
        for street in [
            "highway=residential surface=asphalt",
            "highway=living_street surface=asphalt",
            "highway=service surface=asphalt",
        ] {
            assert!(
                cost(ROAD, street) >= 1.4 * through,
                "{street} costs {}, the through road {through}",
                cost(ROAD, street)
            );
        }
        assert!(cost(ROAD, "highway=track surface=gravel") >= 10.0 * through);
        assert!(
            cost(ROAD, "highway=tertiary surface=gravel") >= 8.0 * through,
            "gravel is no road surface, whatever the class"
        );
        assert!(cost(ROAD, "highway=tertiary surface=cobblestone") >= 2.5 * through);
    }

    #[test]
    fn a_big_road_is_still_better_than_a_hiking_path() {
        // On a mountain pass the big road is the only road there is.
        let pass = cost(ROAD, "highway=primary surface=asphalt");
        for way in [
            "highway=path",
            "highway=path surface=ground",
            "highway=path surface=gravel bicycle=designated",
            "highway=cycleway surface=gravel",
            "highway=track",
            "highway=track tracktype=grade2",
            "highway=track tracktype=grade3",
            "highway=track surface=gravel tracktype=grade1",
        ] {
            assert!(
                cost(ROAD, way) >= 1.5 * pass,
                "{way} costs {}, the big road {pass}",
                cost(ROAD, way)
            );
        }
    }

    fn test_area() -> Arc<dyn SegmentSource> {
        Arc::new(RangeSource::new(Arc::new(Folder(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../app/tests/data/roads").into(),
        ))))
    }

    /// Metres of big road in an answer, by straight lines between the coordinates.
    fn big_road_m(answer: &Value) -> f64 {
        let at = |i: usize, k: usize| answer["coordinates"][i][k].as_f64().unwrap();
        let sections = answer["sections"].as_array().unwrap();
        let ends = sections
            .iter()
            .skip(1)
            .map(|s| s["start"].as_u64().unwrap() as usize);
        let last = answer["coordinates"].as_array().unwrap().len() - 1;
        sections
            .iter()
            .zip(ends.chain([last]))
            .filter(|(section, _)| section["bigRoad"] == true)
            .flat_map(|(section, end)| section["start"].as_u64().unwrap() as usize..end)
            .map(|i| 111_200.0 * ((at(i, 0) - at(i + 1, 0)) * 0.618).hypot(at(i, 1) - at(i + 1, 1)))
            .sum()
    }

    /// Reddeber to Wernigerode: the straight way in is a primary road.
    #[test]
    fn goes_around_the_big_road_into_town() {
        let points = [(10.7895, 51.8635), (10.7853, 51.8337)];
        let calm = route(test_area(), &points, ROAD, None).unwrap();
        let busy = route(test_area(), &points, allowing_big_roads(ROAD), None).unwrap();
        assert!(big_road_m(&calm) < 100.0, "{}", big_road_m(&calm));
        assert!(big_road_m(&busy) > 1000.0, "{}", big_road_m(&busy));
    }

    #[test]
    fn sections_cover_the_whole_route() {
        let answer = route(
            test_area(),
            &[(10.6800, 51.8640), (10.9100, 51.8700)],
            ROAD,
            None,
        )
        .unwrap();
        let count = answer["coordinates"].as_array().unwrap().len();
        let starts: Vec<usize> = answer["sections"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["start"].as_u64().unwrap() as usize)
            .collect();
        assert_eq!(starts[0], 0);
        assert!(starts.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(*starts.last().unwrap() < count - 1);
    }
}
