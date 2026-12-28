"""Cut search files down to a box: cut_index.py <from> <to> <west> <south> <east> <north>"""

import gzip
import json
import sys
from pathlib import Path

import numpy as np

from build_index import NONE, pack, tile_name


def unpack(path):
    """Reverse of build_index.pack: [(name, [(lon, lat, near, kind)])]."""
    raw = gzip.decompress(path.read_bytes())
    size = int.from_bytes(raw[:4], "little")
    header, at = json.loads(raw[4:4 + size]), 4 + size

    def column(kind, count):
        nonlocal at
        values = np.frombuffer(raw, kind, count, at)
        at += -(-values.nbytes // 4) * 4
        return values.tolist()

    entries = header["entries"]
    lon, lat, near = column("<i4", entries), column("<i4", entries), column("<u4", entries)
    counts, kind = column("<u2", header["names"]), column("u1", entries)
    names, first = raw[at:at + header["text"]].decode().split("\n"), 0
    out = []
    for name, count in zip(names, counts):
        out.append((name, [(lon[i] / 1e4, lat[i] / 1e4, near[i], kind[i]) for i in range(first, first + count)]))
        first += count
    return out


def main():
    source, target = Path(sys.argv[1]), Path(sys.argv[2])
    west, south, east, north = map(float, sys.argv[3:])
    inside = lambda row: west <= row[0] <= east and south <= row[1] <= north  # noqa: E731
    places = unpack(source / "places.idx.gz")
    keep = {i for i, (_, rows) in enumerate(places) if any(map(inside, rows))}
    regions = {}
    for name in sorted({tile_name(lon, lat) for lon in (west, east) for lat in (south, north)}):
        rows = [(text, [row for row in rows if inside(row)]) for text, rows in unpack(source / f"{name}.idx.gz")]
        regions[name] = [(text, rows) for text, rows in rows if rows]
    referred = {row[2] for rows in regions.values() for _, some in rows for row in some}
    referred |= {row[2] for i in keep for row in places[i][1]}
    # towns that only serve as a description are kept too, and theirs are not needed
    lines = sorted(keep | (referred - {NONE}))
    number = {line: i for i, line in enumerate(lines)}
    move = lambda rows: [(*row[:2], number.get(row[2], NONE), row[3]) for row in rows]  # noqa: E731
    target.mkdir(parents=True, exist_ok=True)
    out = {"places": [(places[line][0], move(places[line][1])) for line in lines],
           **{name: [(text, move(some)) for text, some in rows] for name, rows in regions.items()}}
    for name, rows in out.items():
        (target / f"{name}.idx.gz").write_bytes(gzip.compress(pack(rows), 9, mtime=0))


if __name__ == "__main__":
    main()
