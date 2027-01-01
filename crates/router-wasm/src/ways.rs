//! What kind of way a route runs on: surface class, big roads, one-ways.

/// Surface classes, the same four as on the map. What nobody entered stays `Unknown`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Asphalt,
    Rough,
    Gravel,
    Unknown,
}

impl Surface {
    pub fn name(self) -> &'static str {
        match self {
            Self::Asphalt => "asphalt",
            Self::Rough => "rough",
            Self::Gravel => "gravel",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Way {
    pub surface: Surface,
    /// Trunk or primary road without a cycle track of its own.
    pub big_road: bool,
    /// May only be ridden in the direction of the route.
    pub one_way: bool,
    pub steps: bool,
}

/// Tags as `key=value key=value`, the way the engine reports them.
pub struct Tags<'a>(pub &'a str);

impl Tags<'_> {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0
            .split(' ')
            .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('='))
    }

    pub fn is(&self, key: &str, values: &[&str]) -> bool {
        self.get(key).is_some_and(|value| values.contains(&value))
    }
}

impl Way {
    pub fn from_tags(text: &str) -> Self {
        let tags = Tags(text);
        let reversed = tags.is("reversedirection", &["yes"]);
        let track = ["track", "opposite_track"];
        let near_side = if reversed {
            "cycleway:left"
        } else {
            "cycleway:right"
        };
        let has_track = ["cycleway", "cycleway:both", near_side]
            .iter()
            .any(|key| tags.is(key, &track));
        // A track beside the road has its own surface; the road's surface says nothing about it.
        let surface = if has_track {
            tags.get("cycleway:surface")
                .map_or(Surface::Unknown, |value| {
                    paved_class(value).unwrap_or(Surface::Gravel)
                })
        } else {
            surface_of(&tags)
        };
        Self {
            surface,
            big_road: tags.is(
                "highway",
                &[
                    "motorway",
                    "motorway_link",
                    "trunk",
                    "trunk_link",
                    "primary",
                    "primary_link",
                ],
            ) && !has_track,
            one_way: is_one_way(&tags),
            steps: tags.is("highway", &["steps"]),
        }
    }
}

fn paved_class(surface: &str) -> Option<Surface> {
    match surface {
        "asphalt" | "concrete" | "paved" => Some(Surface::Asphalt),
        "paving_stones" | "sett" | "cobblestone" | "grass_paver" | "metal" | "wood" => {
            Some(Surface::Rough)
        }
        _ => None,
    }
}

fn surface_of(tags: &Tags) -> Surface {
    let worn = tags.is(
        "smoothness",
        &[
            "intermediate",
            "bad",
            "very_bad",
            "horrible",
            "very_horrible",
            "impassable",
        ],
    );
    match tags.get("surface") {
        Some(surface) => match paved_class(surface) {
            Some(Surface::Asphalt) if worn => Surface::Rough,
            Some(class) => class,
            None => Surface::Gravel,
        },
        None if tags.is("tracktype", &["grade2", "grade3", "grade4", "grade5"]) => Surface::Gravel,
        None => Surface::Unknown,
    }
}

fn is_one_way(tags: &Tags) -> bool {
    let both_ways = tags.is("oneway:bicycle", &["no"])
        || ["cycleway", "cycleway:left", "cycleway:right"]
            .iter()
            .any(|key| tags.is(key, &["opposite", "opposite_lane", "opposite_track"]));
    (tags.is("oneway", &["yes", "-1", "true", "1"])
        || tags.is("junction", &["roundabout"])
        || tags.is("oneway:bicycle", &["yes"]))
        && !both_ways
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(tags: &str) -> Way {
        Way::from_tags(tags)
    }

    #[test]
    fn surfaces_match_the_map() {
        for (tags, surface) in [
            ("highway=tertiary surface=asphalt", Surface::Asphalt),
            (
                "highway=tertiary surface=asphalt smoothness=bad",
                Surface::Rough,
            ),
            ("highway=residential surface=sett", Surface::Rough),
            ("highway=track surface=fine_gravel", Surface::Gravel),
            ("highway=track tracktype=grade3", Surface::Gravel),
        ] {
            assert_eq!(way(tags).surface, surface, "{tags}");
        }
    }

    #[test]
    fn never_guesses_a_surface() {
        assert_eq!(way("highway=secondary").surface, Surface::Unknown);
        assert_eq!(
            way("highway=track tracktype=grade1").surface,
            Surface::Unknown
        );
        assert_eq!(
            way("highway=secondary surface=asphalt cycleway=track").surface,
            Surface::Unknown
        );
    }

    #[test]
    fn big_roads_count_unless_they_have_a_cycle_track() {
        assert!(way("highway=primary surface=asphalt").big_road);
        assert!(way("highway=trunk cycleway=lane").big_road);
        assert!(!way("highway=primary cycleway:right=track").big_road);
        assert!(way("reversedirection=yes highway=primary cycleway:right=track").big_road);
        assert!(!way("highway=secondary").big_road);
    }

    #[test]
    fn one_ways() {
        assert!(way("highway=residential oneway=yes").one_way);
        assert!(way("highway=tertiary junction=roundabout").one_way);
        assert!(!way("highway=residential oneway=yes oneway:bicycle=no").one_way);
        assert!(!way("highway=residential oneway=no").one_way);
    }
}
