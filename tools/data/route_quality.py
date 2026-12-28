"""How suitable are the routes? Measures the rules for road and gravel bikes on many ordinary routes.

  route_quality.py sample <count> > jobs.jsonl       random pairs of towns and villages, 8 to 30 km apart
  cargo run --release --example route -- <roads> --tags < jobs.jsonl | route_quality.py report

Needs ROUTE_PLANNER_DATA for `sample` (place list) and the road files that cover the box below.
"""

import json
import math
import os
import random
import sys
from collections import defaultdict
from pathlib import Path

BOX = (5.5, 45.6, 14.5, 54.0)
NATURAL = {"ground", "dirt", "earth", "mud", "grass", "sand", "rock", "clay"}


def km(a, b):
    return 111.2 * math.hypot((a[0] - b[0]) * math.cos(math.radians((a[1] + b[1]) / 2)), a[1] - b[1])


def sample(count):
    sys.path.insert(0, str(Path(__file__).parent.parent / "search"))
    from cut_index import unpack
    folder = Path(os.environ["ROUTE_PLANNER_DATA"]) / "out" / "search"
    places = [row for _, rows in unpack(folder / "places.idx.gz") for row in rows
              if row[3] <= 2 and BOX[0] < row[0] < BOX[2] and BOX[1] < row[1] < BOX[3]]
    random.seed(7)
    while count:
        start = random.choice(places)
        near = [p for p in places if 8 < km(start, p) < 30]
        if not near:
            continue
        end = random.choice(near)
        count -= 1
        for bike in ("road", "gravel"):
            for avoid in (True, False):
                print(json.dumps({"name": f"{start[0]},{start[1]}", "bike": bike, "avoid_big_roads": avoid,
                                  "points": [start[:2], end[:2]]}))


def bearing(a, b):
    return math.degrees(math.atan2((b[0] - a[0]) * math.cos(math.radians(a[1])), b[1] - a[1]))


def measure(job):
    points, out = job["route"]["coordinates"], defaultdict(float)
    out["beeline"] = km(*job["points"])
    starts = [start for start, _ in job["tags"]]
    before = None
    for (start, text), end in zip(job["tags"], [*starts[1:], len(points) - 1]):
        tags = dict(pair.split("=", 1) for pair in text.split(" ") if "=" in pair)
        length = sum(km(points[i], points[i + 1]) for i in range(start, end))
        way, surface = tags.get("highway", ""), tags.get("surface", "")
        out["km"] += length
        if way.split("_")[0] in ("trunk", "primary") and "track" not in (tags.get("cycleway"), tags.get("cycleway:right"), tags.get("cycleway:both")):
            out["big road"] += length
        out["steps m"] += 1000 * length * (way == "steps")
        rough = way in ("path", "footway", "bridleway") and tags.get("bicycle") not in ("yes", "designated")
        if rough and (surface in NATURAL or not surface) or tags.get("mtb:scale", "0")[0] not in "0" or tags.get("sac_scale"):
            out["rough path"] += length
        out["unpaved"] += length * (surface in NATURAL | {"gravel", "fine_gravel", "compacted", "unpaved", "pebblestone"}
                                    or tags.get("tracktype") in ("grade2", "grade3", "grade4", "grade5"))
        out["small streets"] += length * (way in ("residential", "living_street", "service"))
        if end > start:
            if before is not None:
                turn = abs((bearing(points[start], points[start + 1]) - before + 180) % 360 - 180)
                # turning off within a town: from or into a small street
                out["turns in towns"] += turn > 50 and (way in ("residential", "living_street", "service") or out["_small"])
            before, out["_small"] = bearing(points[end - 1], points[end]), way in ("residential", "living_street", "service")
    return out


def report():
    groups, failed = defaultdict(list), 0
    for line in sys.stdin:
        job = json.loads(line)
        if "error" in job["route"]:
            failed += 1
            continue
        groups[job["bike"], job["avoid_big_roads"]].append(measure(job))
    print(f"{failed} without a route")
    print("| Bike | Big roads | Routes | Length / beeline | Big roads | Steps, m per 100 km | Rough paths | Unpaved | Small streets | Turns in towns per 10 km |")
    print("|---|---|---|---|---|---|---|---|---|---|")
    for (bike, avoid), rows in sorted(groups.items()):
        total = {key: sum(row[key] for row in rows) for key in ("km", "beeline", "big road", "steps m", "rough path", "unpaved", "small streets", "turns in towns")}
        share = lambda key: f"{100 * total[key] / total['km']:.1f} %"  # noqa: E731
        print(f"| {bike} | {'avoided' if avoid else 'allowed'} | {len(rows)} | {total['km'] / total['beeline']:.2f} | {share('big road')} | "
              f"{100 * total['steps m'] / total['km']:.0f} | {share('rough path')} | {share('unpaved')} | {share('small streets')} | {10 * total['turns in towns'] / total['km']:.1f} |")


if __name__ == "__main__":
    sample(int(sys.argv[2])) if sys.argv[1] == "sample" else report()
