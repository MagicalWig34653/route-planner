"""Table from the routing benchmark: summary.py results/routing-*.jsonl"""

import json
import statistics
import sys
from collections import defaultdict

groups = defaultdict(list)
for path in sys.argv[1:]:
    for line in open(path):
        row = json.loads(line)
        groups[row["bike"], row["km"]].append(row)

print("| Bike | Beeline | Routes | Route length, median | 1x | 4x slower, median | 4x, slowest | 6x, median |")
print("|---|---|---|---|---|---|---|---|")
for (bike, km), rows in sorted(groups.items(), key=lambda pair: (pair[0][0] != "road", pair[0][1])):
    def median(key):
        return statistics.median(row[key] for row in rows)
    print(f"| {bike} | {km} km | {len(rows)} | {median('distance_m') / 1000:.0f} km | {median('ms_x1') / 1000:.2f} s "
          f"| {median('ms_x4') / 1000:.1f} s | {max(r['ms_x4'] for r in rows) / 1000:.1f} s | {median('ms_x6') / 1000:.1f} s |")
