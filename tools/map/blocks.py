"""Tile maths for building the map in blocks.

A block is one web-mercator tile at BLOCK_ZOOM. Every map tile at or below that
zoom belongs to exactly one block, so nothing is counted twice where country
extracts overlap.
"""

import math

BLOCK_ZOOM = 6
# Degrees of data kept around a block so tile buffers at its edge are filled.
MARGIN_DEG = 0.05


def tile_bounds(z, x, y):
    """(west, south, east, north) of a tile in degrees."""
    n = 2**z

    def lat(row):
        return math.degrees(math.atan(math.sinh(math.pi * (1 - 2 * row / n))))

    return (x / n * 360 - 180, lat(y + 1), (x + 1) / n * 360 - 180, lat(y))


def tile_at(z, lon, lat):
    n = 2**z
    x = int((lon + 180) / 360 * n)
    y = int((1 - math.asinh(math.tan(math.radians(lat))) / math.pi) / 2 * n)
    return min(max(x, 0), n - 1), min(max(y, 0), n - 1)


def parse_poly(text):
    """Outer rings of an Osmosis .poly file as lists of (lon, lat)."""
    rings, ring, hole = [], None, False
    for line in text.splitlines()[1:]:
        parts = line.split()
        if not parts:
            continue
        if parts[0] == "END":
            if ring:
                if not hole:
                    rings.append(ring)
                ring = None
            continue
        if len(parts) == 1:
            ring, hole = [], parts[0].startswith("!")
        elif ring is not None:
            ring.append((float(parts[0]), float(parts[1])))
    return rings


def _inside(ring, lon, lat):
    hit = False
    for (x1, y1), (x2, y2) in zip(ring, ring[1:] + ring[:1]):
        if (y1 > lat) != (y2 > lat) and lon < (x2 - x1) * (lat - y1) / (y2 - y1) + x1:
            hit = not hit
    return hit


def _segment_hits_box(p, q, box):
    """Liang-Barsky clip test."""
    west, south, east, north = box
    dx, dy = q[0] - p[0], q[1] - p[1]
    t0, t1 = 0.0, 1.0
    for d, near, far in ((dx, west - p[0], east - p[0]), (dy, south - p[1], north - p[1])):
        if d == 0:
            if near > 0 or far < 0:
                return False
            continue
        a, b = near / d, far / d
        t0, t1 = max(t0, min(a, b)), min(t1, max(a, b))
        if t0 > t1:
            return False
    return True


def ring_touches_box(ring, box):
    west, south, east, north = box
    if _inside(ring, (west + east) / 2, (south + north) / 2):
        return True
    return any(_segment_hits_box(p, q, box) for p, q in zip(ring, ring[1:] + ring[:1]))


def blocks_for(rings, zoom=BLOCK_ZOOM):
    """Sorted (x, y) of all blocks touched by any of the rings."""
    found = set()
    for ring in rings:
        lons, lats = [p[0] for p in ring], [p[1] for p in ring]
        x0, y0 = tile_at(zoom, min(lons), max(lats))
        x1, y1 = tile_at(zoom, max(lons), min(lats))
        for x in range(x0, x1 + 1):
            for y in range(y0, y1 + 1):
                if (x, y) not in found and ring_touches_box(ring, tile_bounds(zoom, x, y)):
                    found.add((x, y))
    return sorted(found)
