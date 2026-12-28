"""Build the place search files the browser searches on its own.

  build_index.py places            cities, towns, villages, suburbs of all blocks -> places.idx.gz
  build_index.py region <block>    streets, hamlets and stops of one block -> 8-<x>-<y>.idx.gz,
                                   one per map tile of zoom 8 (about 100 km wide)

Input are the small extracts build_map.py writes to $ROUTE_PLANNER_DATA/search.

File layout (little endian, gzip around everything):
  uint32  length of the JSON header, header padded with spaces to a multiple of 4
  JSON    {"names": n, "entries": m, "text": bytes}
  int32   lon[m], lat[m]    degrees * 1e4
  uint32  near[m]           entry in places.idx.gz that tells where this is, 0xffffffff = none
  uint16  count[n]          entries per name, padded to a multiple of 4
  uint8   kind[m]           index into KINDS, padded to a multiple of 4
  UTF-8   names, one per line, most important first
"""

import gzip
import json
import math
import os
import sys
from collections import defaultdict
from pathlib import Path

import numpy as np
import osmium
from scipy.spatial import cKDTree

DATA = Path(os.environ.get("ROUTE_PLANNER_DATA", "data"))
KINDS = ["city", "town", "village", "suburb", "hamlet", "peak", "saddle", "station", "water", "cafe", "bike_shop",
         "repair", "viewpoint", "camp_site", "hostel", "street"]
PLACES = {"city": 0, "town": 1, "village": 2, "municipality": 2, "suburb": 3, "borough": 3}
SMALL_PLACES = {"hamlet", "quarter", "neighbourhood", "locality", "isolated_dwelling", "farm", "island", "islet"}
TAGS = {("natural", "peak"): 5, ("natural", "saddle"): 6, ("railway", "station"): 7, ("railway", "halt"): 7,
        ("amenity", "drinking_water"): 8, ("amenity", "cafe"): 9, ("shop", "bicycle"): 10,
        ("amenity", "bicycle_repair_station"): 11, ("tourism", "viewpoint"): 12, ("tourism", "camp_site"): 13,
        ("tourism", "hostel"): 14}
NONE = 0xFFFFFFFF
MAX_ENTRIES = 65535
REGION_ZOOM = 8


def tile_name(lon, lat):
    n = 2**REGION_ZOOM
    y = (1 - math.asinh(math.tan(math.radians(lat))) / math.pi) / 2 * n
    return f"{REGION_ZOOM}-{int((lon + 180) / 360 * n)}-{int(y)}"


def tiles_of(block):
    x, y = map(int, block.split("-"))
    side = 2 ** (REGION_ZOOM - 6)
    return {f"{REGION_ZOOM}-{x * side + dx}-{y * side + dy}" for dx in range(side) for dy in range(side)}


def population(text):
    digits = "".join(c for c in (text or "") if c.isdigit())
    return min(int(digits), 50_000_000) if digits else 0


def small_kind(tags):
    if tags.get("place") in SMALL_PLACES:
        return 4
    for (key, value), kind in TAGS.items():
        if tags.get(key) == value:
            return kind
    return 15 if "highway" in tags else None


def pack(names):
    """names: list of (name, [(lon, lat, near, kind)]) in search order."""
    split = [(name, rows[i:i + MAX_ENTRIES]) for name, rows in names for i in range(0, len(rows), MAX_ENTRIES)]
    rows = [row for _, some in split for row in some]
    text = "\n".join(name for name, _ in split).encode()
    header = json.dumps({"names": len(split), "entries": len(rows), "text": len(text)}).encode()
    header += b" " * (-len(header) % 4)

    def column(values, kind):
        raw = np.array(values, dtype=kind).tobytes()
        return raw + b"\0" * (-len(raw) % 4)

    lon, lat, near, kind = zip(*rows) if rows else ((), (), (), ())
    return b"".join([
        np.uint32(len(header)).tobytes(), header,
        column(np.round(np.array(lon) * 1e4), "<i4"), column(np.round(np.array(lat) * 1e4), "<i4"),
        column(near, "<u4"), column([len(some) for _, some in split], "<u2"), column(kind, "u1"), text])


def write(name, names):
    raw = pack(names)
    out = DATA / "out" / "search"
    out.mkdir(parents=True, exist_ok=True)
    path = out / f"{name}.idx.gz"
    path.write_bytes(gzip.compress(raw, 9, mtime=0))
    print(json.dumps({"file": name, "names": len(names), "entries": sum(len(rows) for _, rows in names),
                      "raw_bytes": len(raw), "gzip_bytes": path.stat().st_size}), flush=True)


def flat(lon, lat):
    """Coordinates in which nearest-neighbour search is roughly metric."""
    lon, lat = np.asarray(lon, dtype=float), np.asarray(lat, dtype=float)
    return np.column_stack([lon * np.cos(np.radians(lat)), lat])


def clean(name):
    return " ".join(name.split())


def places():
    found = {}
    for path in sorted((DATA / "search").glob("*.osm.pbf")):
        for node in osmium.FileProcessor(str(path), osmium.osm.NODE).with_filter(osmium.filter.KeyFilter("place")):
            tags = node.tags
            kind = PLACES.get(tags.get("place"))
            if kind is None or "name" not in tags:
                continue
            spellings = dict.fromkeys(clean(tags[k]) for k in ("name", "name:de", "name:en") if k in tags)
            found[node.id] = (kind, -population(tags.get("population")), node.id, list(spellings), node.lon, node.lat)
    ranked = sorted(found.values())
    big = [i for i, row in enumerate(ranked) if row[0] <= 1]
    tree = cKDTree(flat([ranked[i][4] for i in big], [ranked[i][5] for i in big]))
    _, nearest = tree.query(flat([r[4] for r in ranked], [r[5] for r in ranked]), k=2)
    # one line per spelling; "near" refers to the first line of the town
    line, lines = 0, []
    for row in ranked:
        lines.append(line)
        line += len(row[3])
    names, own = [], []
    for i, (kind, _, _, spellings, lon, lat) in enumerate(ranked):
        near = next((big[j] for j in nearest[i] if j < len(big) and big[j] != i), None)
        for spelling in spellings:
            names.append((spelling, [(lon, lat, NONE if near is None else lines[near], kind)]))
        own.append((lon, lat, lines[i]))
    write("places", names)
    np.save(DATA / "out" / "search" / "places.npy", np.array(own))


def region(block):
    wanted = tiles_of(block)  # the extract reaches a little into its neighbours
    own = np.load(DATA / "out" / "search" / "places.npy")
    tree = cKDTree(flat(own[:, 0], own[:, 1]))
    rows = []
    source = osmium.FileProcessor(str(DATA / "search" / f"{block}.osm.pbf")).with_locations()
    for item in source.with_filter(osmium.filter.KeyFilter("name")):
        kind = small_kind(item.tags)
        if kind is None:
            continue
        if item.is_node():
            lon, lat = item.lon, item.lat
        elif item.is_way():
            spot = item.nodes[len(item.nodes) // 2].location
            if not spot.valid():
                continue
            lon, lat = spot.lon, spot.lat
        else:
            continue
        if tile_name(lon, lat) not in wanted:
            continue
        rows.append((clean(item.tags["name"]), lon, lat, kind))
    if not rows:
        return
    _, nearest = tree.query(flat([r[1] for r in rows], [r[2] for r in rows]))
    tiles, seen = defaultdict(lambda: defaultdict(list)), set()
    for (name, lon, lat, kind), i in zip(rows, nearest):
        near = int(own[i, 2])
        tile = tile_name(lon, lat)
        if (tile, name, near, kind) not in seen:
            seen.add((tile, name, near, kind))
            tiles[tile][name].append((lon, lat, near, kind))
    for tile, names in sorted(tiles.items()):
        for some in names.values():
            some.sort(key=lambda row: (row[3], row[2]))
        write(tile, sorted(names.items(), key=lambda pair: (pair[1][0][3], -len(pair[1]), pair[0])))


if __name__ == "__main__":
    if sys.argv[1] == "places":
        places()
    else:
        for block in sys.argv[2:]:
            region(block)
