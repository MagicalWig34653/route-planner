import gzip
import json
import struct
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / "tools" / "search"))
from build_index import NONE, pack, population, small_kind, tile_name  # noqa: E402
from cut_index import unpack  # noqa: E402


class SearchIndexTest(unittest.TestCase):
    def test_layout_keeps_columns_aligned(self):
        raw = pack([("Älpli", [(9.5, 47.25, NONE, 4)]), ("Main Street", [(9.6, 47.0, 0, 15), (9.7, 47.1, 3, 15)])])
        size = struct.unpack("<I", raw[:4])[0]
        header = json.loads(raw[4:4 + size])
        self.assertEqual(size % 4, 0)
        self.assertEqual((header["names"], header["entries"]), (2, 3))
        self.assertEqual(struct.unpack("<3i", raw[4 + size:16 + size]), (95000, 96000, 97000))
        self.assertEqual(raw[-header["text"]:].decode(), "Älpli\nMain Street")

    def test_unpack_reverses_pack(self):
        names = [("Älpli", [(9.5, 47.25, NONE, 4)]), ("Main Street", [(9.6, 47.0, 0, 15), (9.7, 47.1, 3, 15)])]
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder, "x.idx.gz")
            path.write_bytes(gzip.compress(pack(names)))
            self.assertEqual(unpack(path), names)

    def test_population_with_separators(self):
        self.assertEqual(population("12 345"), 12345)
        self.assertEqual(population(None), 0)

    def test_tile_names(self):
        self.assertEqual(tile_name(0.0, 0.0), "8-128-128")
        self.assertEqual(tile_name(6.96, 50.94), "8-132-85")

    def test_kinds(self):
        self.assertEqual(small_kind({"highway": "residential"}), 15)
        self.assertEqual(small_kind({"place": "hamlet"}), 4)
        self.assertIsNone(small_kind({"building": "yes"}))


if __name__ == "__main__":
    unittest.main()
