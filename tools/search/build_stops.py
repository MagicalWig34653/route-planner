"""Build the files the service looks at when it proposes rounds: build_stops.py <block> [<block> ...]

One file per map tile of zoom 8, stops/8-<x>-<y>.json.gz under $ROUTE_PLANNER_DATA/out, from the same extracts
as the place search ($ROUTE_PLANNER_DATA/search/<block>.osm.pbf):

  {"places": [[kind, name or null, lon, lat, opening_hours or null], ...]}

kind: "cafe", "ice" and "water" to stop at, "pass" for mountain passes, "town" for villages a round can go through.
"""

import gzip
import json
import os
import sys
from collections import defaultdict
from pathlib import Path

import osmium

from build_index import clean, tile_name, tiles_of

DATA = Path(os.environ.get("ROUTE_PLANNER_DATA", "data"))
KEYS = ("amenity", "shop", "natural", "mountain_pass", "place")
TOWNS = {"city", "town", "village", "suburb"}
MAX_TEXT = 200


def kinds(tags):
    """What a place is to somebody planning a round; an ice cream parlour with coffee is both."""
    found = []
    if tags.get("access") in ("private", "no"):
        return found
    amenity, shop = tags.get("amenity"), tags.get("shop")
    ice = amenity == "ice_cream" or shop == "ice_cream" or "ice_cream" in (tags.get("cuisine") or "").split(";")
    if amenity == "cafe":
        found.append("cafe")
    if ice:
        found.append("ice")
    refused = tags.get("drinking_water") == "no" or "kein trinkwasser" in (tags.get("name") or "").lower()
    if amenity == "drinking_water" and not refused:
        found.append("water")
    if tags.get("mountain_pass") == "yes" or tags.get("natural") == "saddle":
        found.append("pass")
    if tags.get("place") in TOWNS:
        found.append("town")
    return found


def places_in(path):
    """(kind, name, lon, lat, opening hours) of everything of interest in an extract."""
    source = osmium.FileProcessor(str(path)).with_locations().with_filter(osmium.filter.KeyFilter(*KEYS))
    for item in source:
        if item.is_node():
            lon, lat = item.lon, item.lat
        elif item.is_way():
            spot = item.nodes[len(item.nodes) // 2].location
            if not spot.valid():
                continue
            lon, lat = spot.lon, spot.lat
        else:
            continue
        for kind in kinds(item.tags):
            name, hours = item.tags.get("name"), item.tags.get("opening_hours")
            if not name and kind in ("pass", "town"):
                continue
            yield (kind, clean(name)[:MAX_TEXT] if name else None, round(lon, 5), round(lat, 5),
                   clean(hours)[:MAX_TEXT] if hours else None)


def write(out, rows):
    """rows of one tile, in a fixed order so that the same data gives the same file."""
    rows = sorted(set(rows), key=lambda row: (row[0], row[2], row[3], row[1] or ""))
    out.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps({"places": rows}, ensure_ascii=False, separators=(",", ":"))
    out.write_bytes(gzip.compress(text.encode(), 9, mtime=0))


def build(block, extract, out):
    wanted, tiles = tiles_of(block), defaultdict(list)
    for row in places_in(extract):
        tile = tile_name(row[2], row[3])
        if tile in wanted:
            tiles[tile].append(row)
    for tile, rows in sorted(tiles.items()):
        write(out / f"{tile}.json.gz", rows)
        print(json.dumps({"file": tile, "places": len(rows)}), flush=True)


if __name__ == "__main__":
    for block in sys.argv[1:]:
        build(block, DATA / "search" / f"{block}.osm.pbf", DATA / "out" / "stops")
