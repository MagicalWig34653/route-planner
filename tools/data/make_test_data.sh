#!/bin/bash
# Cuts the small area around Wernigerode out of the full data, for the tests of the app.
# Needs ROUTE_PLANNER_DATA, PMTILES (go-pmtiles) and the python packages of tools/requirements.txt.
set -euo pipefail
cd "$(dirname "$0")/../.."
data="$ROUTE_PLANNER_DATA" out=app/tests/data pmtiles="${PMTILES:-pmtiles}"
west=10.64 south=51.80 east=10.94 north=51.925
rm -rf "$out"/{map,terrain,roads,search,stops} && mkdir -p "$out/map" "$out/terrain" "$out/roads" "$out/search" "$out/stops"
cut() { "$pmtiles" extract "$data/out/$1" "$out/$2" --bbox="$west,$south,$east,$north" "${@:3}" > /dev/null; }
cp "$data/out/overview.pmtiles" "$out/map/"
cut detail-33-21.pmtiles map/detail-33-21.pmtiles
cut cover-33-21.pmtiles map/cover-33-21.pmtiles
cut terrain.pmtiles terrain/terrain.pmtiles --minzoom=8
cut ocean.pmtiles map/ocean.pmtiles --maxzoom=5
# wider than the map: the search looks around before it settles on a route
cargo run --quiet --release -p router-wasm --example cut_roads -- "$data/rd5/E10_N50.rd5" 10.34 51.58 11.24 52.14 "$out/roads/E10_N50.rd5.part"
"${PYTHON:-python3}" tools/search/cut_index.py "$data/out/search" "$out/search" $west $south $east $north
# places to stop at, wider than the map like the roads
"${PYTHON:-python3}" - "$data/out/stops" "$out/stops" <<'P'
import gzip, json, sys
from pathlib import Path
sys.path.insert(0, "tools/search")
from build_stops import write
for tile in sorted(Path(sys.argv[1]).glob("*.json.gz")):
    rows = [tuple(r) for r in json.loads(gzip.decompress(tile.read_bytes()))["places"] if 10.34 <= r[2] <= 11.24 and 51.58 <= r[3] <= 52.14]
    if rows:
        write(Path(sys.argv[2]) / tile.name, rows)
P
"${PYTHON:-python3}" - "$out" <<'P'
import json, sys
from pathlib import Path
sys.path.insert(0, "tools/data")
from assemble import manifest
out = Path(sys.argv[1])
(out / "manifest.json").write_text(json.dumps(manifest(out, "test")) + "\n")
P
du -sh "$out"
