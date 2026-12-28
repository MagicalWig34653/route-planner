"""Compare ascent from several height sources along routes.

  compare.py < routes.jsonl     (output of the `route` example)

Reference is the finest terrain model of Mapterhorn (laser scans, about 3 m per pixel at
zoom 14). Compared are the heights stored in the road network and coarser terrain zooms.
"""

import io
import json
import math
import os
import sys
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

from ascent import ascent_m, combine, resample, smooth

TILES = "https://tiles.mapterhorn.com/{z}/{x}/{y}.webp"
CACHE = Path(os.environ["ROUTE_PLANNER_DATA"]) / "terrain"
SIZE = 512
STEP_M = 20
REFERENCE_ZOOM = 14
ZOOMS = [10, 11, 12]
THRESHOLDS_M = [2, 5, 10]
JUMPS_M = [10, 15, 20, 30]


def pixel(z, lon, lat):
    n = 2**z * SIZE
    return ((lon + 180) / 360 * n, (1 - math.asinh(math.tan(math.radians(lat))) / math.pi) / 2 * n)


def load(tile):
    z, x, y = tile
    path = CACHE / f"{z}-{x}-{y}.webp"
    if not path.exists():
        request = urllib.request.Request(TILES.format(z=z, x=x, y=y), headers={"user-agent": "route-planner-elevation-check"})
        try:
            path.write_bytes(urllib.request.urlopen(request, timeout=30).read())
        except urllib.error.HTTPError as error:
            if error.code not in (204, 404):
                raise
            return tile, None
    rgb = np.asarray(Image.open(io.BytesIO(path.read_bytes())).convert("RGB"), dtype=np.float64)
    return tile, rgb[..., 0] * 256 + rgb[..., 1] + rgb[..., 2] / 256 - 32768


def heights(points, zoom):
    """Bilinear heights at (lon, lat, ...) points, None where the zoom has no data."""
    spots = [pixel(zoom, p[0], p[1]) for p in points]
    corners = [[(int(px - 0.5) + dx, int(py - 0.5) + dy) for dx in (0, 1) for dy in (0, 1)] for px, py in spots]
    needed = {(zoom, cx // SIZE, cy // SIZE) for four in corners for cx, cy in four}
    with ThreadPoolExecutor(8) as pool:
        tiles = dict(pool.map(load, needed))
    if any(tile is None for tile in tiles.values()):
        return None
    out = []
    for (px, py), four in zip(spots, corners):
        fx, fy = px - 0.5 - four[0][0], py - 0.5 - four[0][1]
        a, b, c, d = (tiles[zoom, cx // SIZE, cy // SIZE][cy % SIZE, cx % SIZE] for cx, cy in four)
        out.append((a * (1 - fy) + b * fy) * (1 - fx) + (c * (1 - fy) + d * fy) * fx)
    return out


def main():
    CACHE.mkdir(parents=True, exist_ok=True)
    for line in sys.stdin:
        job = json.loads(line)
        route = job.pop("route")
        if "error" in route:
            print(json.dumps({**job, "error": route["error"]}), flush=True)
            continue
        points = resample(route["coordinates"], STEP_M)
        profiles = {"network": [p[2] for p in points]}
        for zoom in [*ZOOMS, REFERENCE_ZOOM]:
            profiles[f"terrain{zoom}"] = heights(points, zoom)
        for jump in JUMPS_M:
            if profiles["terrain11"]:
                profiles[f"combined{jump}"] = combine(profiles["terrain11"], profiles["network"], jump)
        row = {"name": job["name"], "known_ascent_m": job.get("known_ascent_m"), "km": round(route["distance_m"] / 1000, 1),
               "router_ascent_m": route["ascent_m"]}
        for name, profile in profiles.items():
            if profile is None or None in profile:
                continue
            for threshold in THRESHOLDS_M:
                row[f"{name}_h{threshold}"] = round(ascent_m(smooth(profile, 2), threshold))
        reference = profiles[f"terrain{REFERENCE_ZOOM}"]
        if reference:
            for name, profile in profiles.items():
                if profile and None not in profile:
                    row[f"{name}_rms_m"] = round(float(np.sqrt(np.mean((np.array(profile) - np.array(reference)) ** 2))), 1)
        print(json.dumps(row), flush=True)


if __name__ == "__main__":
    main()
