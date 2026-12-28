"""Join the country outlines into $ROUTE_PLANNER_DATA/area.poly."""

import os
from pathlib import Path

from blocks import blocks_for, parse_poly

data = Path(os.environ["ROUTE_PLANNER_DATA"])
rings = []
for country in (Path(__file__).parent / "countries.txt").read_text().split():
    rings += parse_poly((data / "pbf" / f"{country}.poly").read_text())
with open(data / "area.poly", "w") as out:
    out.write("area\n")
    for number, ring in enumerate(rings, 1):
        out.write(f"{number}\n" + "".join(f"   {lon} {lat}\n" for lon, lat in ring) + "END\n")
    out.write("END\n")
print(f"{len(rings)} rings, {len(blocks_for(rings))} blocks")
