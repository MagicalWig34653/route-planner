"""Tables from the routing benchmark: summary.py results/routing-*.jsonl"""

import json
import math
import statistics
import sys
from collections import defaultdict

BUCKETS = [0, 15, 30, 50, 75, 100, 150, 250, 1000]


def nine_of_ten(values):
    """Smallest measured value that at least nine out of ten values do not exceed."""
    return sorted(values)[math.ceil(0.9 * len(values)) - 1]


def round_up(value):
    """One decimal, never below the value, so "nine out of ten within" stays true."""
    return math.ceil(round(value * 10, 6)) / 10


def seconds(group, key):
    values = [row[key] / 1000 for row in group]
    return statistics.median(values), round_up(nine_of_ten(values)), max(values)


def table(title, groups):
    print(f"| {title} | Routes | No throttling, median | 4x slower: median | 9 of 10 within | slowest | 6x slower: median |")
    print("|---|---|---|---|---|---|---|")
    for name, group in groups:
        median, ninety, slowest = seconds(group, "ms_x4")
        print(f"| {name} | {len(group)} | {seconds(group, 'ms_x1')[0]:.2f} s | {median:.1f} s | {ninety:.1f} s "
              f"| {slowest:.1f} s | {seconds(group, 'ms_x6')[0]:.1f} s |")
    print()


def main(paths):
    rows = [json.loads(line) for path in paths for line in open(path)]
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


if __name__ == "__main__":
    main(sys.argv[1:])
