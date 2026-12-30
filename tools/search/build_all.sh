#!/bin/bash
# Builds all search files, four regions at a time: build_all.sh [python]
set -euo pipefail
cd "$(dirname "$0")"
python="${1:-python3}"
"$python" build_index.py places
find "$ROUTE_PLANNER_DATA/search" -name '*.osm.pbf' -exec basename {} .osm.pbf \; | xargs -n 1 -P 4 "$python" build_index.py region
find "$ROUTE_PLANNER_DATA/search" -name '*.osm.pbf' -exec basename {} .osm.pbf \; | xargs -n 1 -P 4 "$python" build_stops.py
