"""Tables from the routing benchmark: summary.py results/routing-*.jsonl"""

import json
import statistics
import sys
from collections import defaultdict

BUCKETS = [0, 15, 30, 50, 75, 100, 150, 250, 1000]

rows = [json.loads(line) for path in sys.argv[1:] for line in open(path)]


def seconds(group, key):
    values = sorted(row[key] / 1000 for row in group)
    return statistics.median(values), values[int(0.9 * (len(values) - 1))], values[-1]


def table(title, groups):
    print(f"| {title} | Routes | No throttling, median | 4x slower: median | 9 of 10 below | slowest | 6x slower: median |")
    print("|---|---|---|---|---|---|---|")
    for name, group in groups:
        median, ninety, slowest = seconds(group, "ms_x4")
        print(f"| {name} | {len(group)} | {seconds(group, 'ms_x1')[0]:.2f} s | {median:.1f} s | {ninety:.1f} s "
              f"| {slowest:.1f} s | {seconds(group, 'ms_x6')[0]:.1f} s |")
    print()


by_length = defaultdict(list)
by_beeline = defaultdict(list)
for row in rows:
    low = max(b for b in BUCKETS if b <= row["distance_m"] / 1000)
    by_length[low].append(row)
    by_beeline[row["bike"] != "road", row["km"]].append(row)

table("Route length", [(f"{low} to {BUCKETS[BUCKETS.index(low) + 1]} km" if low < 250 else "over 250 km", group)
                       for low, group in sorted(by_length.items())])
table("Bike, beeline", [(f"{'gravel' if gravel else 'road'}, {km} km", group)
                        for (gravel, km), group in sorted(by_beeline.items())])
detours = statistics.median(row["distance_m"] / 1000 / row["km"] for row in rows)
print(f"Route length divided by beeline, median: {detours:.2f}")
