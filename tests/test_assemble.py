import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / "tools" / "data"))
from assemble import manifest  # noqa: E402


class ManifestTest(unittest.TestCase):
    def test_lists_what_is_there(self):
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder)
            header = json.dumps({"size": 99, "ranges": []}).encode()
            for name, content in {
                "map/detail-33-21.pmtiles": b"", "map/cover-33-21.pmtiles": b"", "map/overview.pmtiles": b"",
                "roads/E5_N50.rd5": b"12345", "roads/E10_N50.rd5.part": len(header).to_bytes(4, "little") + header,
                "search/places.idx.gz": b"", "search/8-135-84.idx.gz": b"",
            }.items():
                path = target / name
                path.parent.mkdir(exist_ok=True)
                path.write_bytes(content)
            self.assertEqual(manifest(target, "v1"), {
                "version": "v1", "blocks": ["33-21"], "roads": {"E10_N50": 99, "E5_N50": 5}, "search": ["8-135-84"]})


if __name__ == "__main__":
    unittest.main()
