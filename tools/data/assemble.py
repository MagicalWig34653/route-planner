"""Lay out the built data the way the app asks for it, with a list of what is there.

  assemble.py <target folder> [--copy]

Links (or copies) the files from $ROUTE_PLANNER_DATA:

  manifest.json                         what exists, see `manifest`
  map/{overview,ocean}.pmtiles          zoom 0 to 5, sea surface
  map/{detail,cover}-<x>-<y>.pmtiles    one block per tile of zoom 6
  roads/E10_N50.rd5                     road network, 5 x 5 degrees
  terrain/terrain.pmtiles               heights to zoom 11
  search/places.idx.gz, search/8-<x>-<y>.idx.gz
  stops/8-<x>-<y>.json.gz               places to stop at, for proposed rounds (only the service reads them)
"""

import argparse
import json
import os
import shutil
from datetime import date
from pathlib import Path


def manifest(target, version):
    """The app never asks for a file that is not listed here."""
    maps = sorted(p.name for p in (target / "map").glob("detail-*.pmtiles"))
    return {
        "version": version,
        "blocks": [name.removeprefix("detail-").removesuffix(".pmtiles") for name in maps],
        "roads": {p.name.removesuffix(".rd5").removesuffix(".rd5.part"): road_file_size(p)
                  for p in sorted((target / "roads").glob("*.rd5*"))},
        "search": sorted(p.name.removesuffix(".idx.gz") for p in (target / "search").glob("8-*.idx.gz")),
    }


def road_file_size(path):
    """Test data keeps only parts of a road file; the part file knows the full size."""
    if path.suffix != ".part":
        return path.stat().st_size
    with path.open("rb") as file:
        return json.loads(file.read(int.from_bytes(file.read(4), "little")))["size"]


def put(source, target, copy):
    target.parent.mkdir(parents=True, exist_ok=True)
    if target.is_symlink() or target.exists():
        target.unlink()
    shutil.copy2(source, target) if copy else target.symlink_to(source.resolve())


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("target", type=Path)
    parser.add_argument("--copy", action="store_true")
    args = parser.parse_args()
    data = Path(os.environ["ROUTE_PLANNER_DATA"])
    for source in sorted((data / "out").glob("*.pmtiles")):
        put(source, args.target / ("terrain" if source.name == "terrain.pmtiles" else "map") / source.name, args.copy)
    for source in sorted((data / "rd5").glob("*.rd5")):
        put(source, args.target / "roads" / source.name, args.copy)
    for source in sorted((data / "out" / "search").glob("*.idx.gz")):
        put(source, args.target / "search" / source.name, args.copy)
    for source in sorted((data / "out" / "stops").glob("*.json.gz")):
        put(source, args.target / "stops" / source.name, args.copy)
    (args.target / "manifest.json").write_text(json.dumps(manifest(args.target, date.today().isoformat())) + "\n")


if __name__ == "__main__":
    main()
