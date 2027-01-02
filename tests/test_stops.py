import gzip
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools" / "search"))
from build_index import tile_name  # noqa: E402
from build_stops import build, kinds  # noqa: E402

XML = """<?xml version="1.0"?>
<osm version="0.6">
 <node id="1" lat="51.84" lon="10.78"><tag k="amenity" v="cafe"/><tag k="name" v="Cafe  Test"/>
  <tag k="cuisine" v="coffee_shop;ice_cream"/><tag k="opening_hours" v="Mo-Fr 09:00-18:00"/></node>
 <node id="2" lat="51.85" lon="10.79"><tag k="amenity" v="drinking_water"/></node>
 <node id="3" lat="51.85" lon="10.80"><tag k="amenity" v="cafe"/><tag k="access" v="private"/></node>
 <node id="4" lat="51.86" lon="10.80"><tag k="natural" v="saddle"/></node>
 <node id="5" lat="51.86" lon="10.81"><tag k="place" v="village"/><tag k="name" v="Dorf"/></node>
 <node id="6" lat="10.0" lon="10.0"><tag k="amenity" v="cafe"/></node>
</osm>"""


class Stops(unittest.TestCase):
    def test_an_ice_cream_cafe_is_both(self):
        self.assertEqual(kinds({"amenity": "cafe", "cuisine": "ice_cream"}), ["cafe", "ice"])
        self.assertEqual(kinds({"shop": "ice_cream"}), ["ice"])
        self.assertEqual(kinds({"amenity": "cafe", "access": "private"}), [])

    def test_one_file_per_tile_with_hours_as_entered(self):
        with tempfile.TemporaryDirectory() as folder:
            extract, out = Path(folder, "block.osm"), Path(folder, "stops")
            extract.write_text(XML)
            tile = tile_name(10.78, 51.84)
            x, y = (int(part) for part in tile.split("-")[1:])
            build(f"{x // 4}-{y // 4}", extract, out)
            rows = json.loads(gzip.decompress((out / f"{tile}.json.gz").read_bytes()))["places"]
        self.assertIn(["cafe", "Cafe Test", 10.78, 51.84, "Mo-Fr 09:00-18:00"], rows)
        self.assertIn(["ice", "Cafe Test", 10.78, 51.84, "Mo-Fr 09:00-18:00"], rows)
        self.assertIn(["water", None, 10.79, 51.85, None], rows)
        self.assertIn(["town", "Dorf", 10.81, 51.86, None], rows)
        self.assertEqual(len(rows), 4)  # nothing private, no nameless pass, nothing from elsewhere


if __name__ == "__main__":
    unittest.main()
