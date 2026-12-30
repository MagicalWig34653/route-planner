"""Build the bike map for a set of countries, block by block.

  build_map.py split    <country> ...   cut country extracts into blocks (deletes each extract when done)
  build_map.py build                    build every block that has data, largest last
  build_map.py overview                 zoom 0 to 5 for the whole area
  build_map.py ocean                    sea surface for the whole area

Work happens in $ROUTE_PLANNER_DATA. Peak disk use stays near the size of the
country extracts plus about ten times the largest block.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from blocks import BLOCK_ZOOM, MARGIN_DEG, blocks_for, parse_poly, tile_bounds  # noqa: E402

HERE = Path(__file__).resolve().parent
DATA = Path(os.environ.get("ROUTE_PLANNER_DATA", HERE.parent.parent / "data"))
OSMIUM = os.environ.get("OSMIUM", "osmium")
PLANETILER = os.environ.get("PLANETILER_JAR", "planetiler.jar")
PMTILES = os.environ.get("PMTILES", "pmtiles")
MIN_FREE_GB = 12
OVERVIEW_FILTER = [
    "w/highway=motorway,trunk",
    "n/place=city",
    "r/admin_level=2",
]
SEARCH_FILTER = [
    "n/place",
    "w/highway",
    "nw/amenity=drinking_water,cafe,ice_cream,bicycle_repair_station",
    "nw/shop=bicycle,ice_cream",
    "n/natural=peak,saddle",
    "nw/mountain_pass=yes",
    "nw/railway=station,halt",
    "nw/tourism=viewpoint,camp_site,hostel",
]


def run(cmd, log):
    with open(log, "a") as out:
        out.write("$ " + " ".join(map(str, cmd)) + "\n")
        out.flush()
        subprocess.run([str(c) for c in cmd], stdout=out, stderr=out, check=True)


def check_disk():
    free = shutil.disk_usage(DATA).free / 1e9
    if free < MIN_FREE_GB:
        sys.exit(f"only {free:.0f} GB free, stopping")


def record(name, **values):
    with open(DATA / "logs" / f"{name}.jsonl", "a") as out:
        out.write(json.dumps(values) + "\n")
    print(json.dumps(values), flush=True)


def split(country):
    source = DATA / "pbf" / f"{country}.osm.pbf"
    started = time.time()
    rings = parse_poly((DATA / "pbf" / f"{country}.poly").read_text())
    log = DATA / "logs" / f"split-{country}.log"
    extracts = []
    for x, y in blocks_for(rings):
        west, south, east, north = tile_bounds(BLOCK_ZOOM, x, y)
        folder = DATA / "blocks" / f"{x}-{y}"
        folder.mkdir(parents=True, exist_ok=True)
        extracts.append({
            "output": str(folder / f"{country}.osm.pbf"),
            "bbox": [west - MARGIN_DEG, south - MARGIN_DEG, east + MARGIN_DEG, north + MARGIN_DEG],
        })
    config = DATA / "logs" / f"split-{country}.json"
    config.write_text(json.dumps({"extracts": extracts}))
    run([OSMIUM, "extract", "--overwrite", "-s", "smart", "-S", "types=multipolygon",
         "-c", config, source], log)
    run([OSMIUM, "tags-filter", "--overwrite", "-o", DATA / "overview" / f"{country}.osm.pbf",
         source, *OVERVIEW_FILTER], log)
    size = source.stat().st_size
    source.unlink()
    record("split", country=country, blocks=len(extracts), bytes=size,
           seconds=round(time.time() - started))


def planetiler(schema, source_key, source, output, log, *extra):
    # The schema's source path can be overridden on the command line.
    run(["java", f"-Xmx{os.environ.get('MAP_HEAP', '8g')}", "-jar", PLANETILER, "generate-custom",
         f"--schema={HERE / schema}", f"--{source_key}_path={source}", f"--output={output}",
         # Planetiler empties this folder on start, so it must not hold any input.
         f"--tmpdir={DATA / 'tmp' / 'planetiler'}", "--force", *extra], log)


def build_block(folder):
    check_disk()
    x, y = map(int, folder.name.split("-"))
    log = DATA / "logs" / f"build-{folder.name}.log"
    detail, cover = DATA / "out" / f"detail-{folder.name}.pmtiles", DATA / "out" / f"cover-{folder.name}.pmtiles"
    if detail.exists() and cover.exists():
        return
    started = time.time()
    merged = DATA / "tmp" / f"{folder.name}.osm.pbf"
    merged.parent.mkdir(exist_ok=True)
    pieces = sorted(folder.glob("*.osm.pbf"))
    # Same snapshot everywhere: merge drops objects that several extracts share.
    run([OSMIUM, "merge", "--overwrite", "-o", merged, *pieces], log)
    west, south, east, north = tile_bounds(BLOCK_ZOOM, x, y)
    eps = 1e-6
    bounds = f"--bounds={west + eps},{south + eps},{east - eps},{north - eps}"
    minzoom = f"--minzoom={BLOCK_ZOOM}"
    pbf_bytes = merged.stat().st_size
    planetiler("bike-map.yml", "osm", merged, detail, log, bounds, minzoom, "--maxzoom=14")
    planetiler("landcover.yml", "osm", merged, cover, log, bounds, minzoom, "--maxzoom=11")
    run([OSMIUM, "tags-filter", "--overwrite", "-o", DATA / "search" / f"{folder.name}.osm.pbf",
         merged, *SEARCH_FILTER], log)
    merged.unlink()
    shutil.rmtree(folder)
    record("build", block=folder.name, pbf_bytes=pbf_bytes, detail_bytes=detail.stat().st_size,
           cover_bytes=cover.stat().st_size, seconds=round(time.time() - started))


def build_all():
    folders = [f for f in (DATA / "blocks").iterdir() if any(f.glob("*.osm.pbf"))]
    folders.sort(key=lambda f: sum(p.stat().st_size for p in f.glob("*.osm.pbf")))
    for folder in folders:
        build_block(folder)


def overview():
    log = DATA / "logs" / "overview.log"
    merged = DATA / "tmp" / "overview.osm.pbf"
    merged.parent.mkdir(exist_ok=True)
    run([OSMIUM, "merge", "--overwrite", "-o", merged, *sorted((DATA / "overview").glob("*.osm.pbf"))], log)
    out = DATA / "out" / "overview.pmtiles"
    planetiler("bike-map.yml", "osm", merged, out, log, "--minzoom=0", f"--maxzoom={BLOCK_ZOOM - 1}")
    record("build", block="overview", detail_bytes=out.stat().st_size)


def ocean():
    log = DATA / "logs" / "ocean.log"
    out = DATA / "out" / "ocean.pmtiles"
    planetiler("ocean.yml", "ocean", DATA / "water" / "water.zip", out, log,
               f"--polygon={DATA / 'area.poly'}", "--minzoom=0", "--maxzoom=14")
    record("build", block="ocean", detail_bytes=out.stat().st_size)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("step", choices=["split", "build", "overview", "ocean"])
    parser.add_argument("countries", nargs="*")
    args = parser.parse_args()
    for name in ("logs", "blocks", "overview", "out", "search", "tmp"):
        (DATA / name).mkdir(parents=True, exist_ok=True)
    if args.step == "split":
        for country in args.countries:
            check_disk()
            split(country)
    else:
        {"build": build_all, "overview": overview, "ocean": ocean}[args.step]()


if __name__ == "__main__":
    main()
