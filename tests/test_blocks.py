import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / "tools" / "map"))
from blocks import blocks_for, parse_poly, ring_touches_box, tile_at, tile_bounds  # noqa: E402

POLY = """area
1
   5.0 50.0
   7.0 50.0
   7.0 52.0
   5.0 52.0
END
!2
   5.5 50.5
   6.0 50.5
   6.0 51.0
END
END
"""


class BlocksTest(unittest.TestCase):
    def test_neighbouring_tiles_share_an_edge(self):
        self.assertAlmostEqual(tile_bounds(6, 33, 21)[2], tile_bounds(6, 34, 21)[0])
        self.assertAlmostEqual(tile_bounds(6, 33, 21)[1], tile_bounds(6, 33, 22)[3])

    def test_tile_at_inverts_bounds(self):
        west, south, east, north = tile_bounds(6, 33, 21)
        self.assertEqual(tile_at(6, (west + east) / 2, (south + north) / 2), (33, 21))

    def test_poly_holes_are_ignored(self):
        rings = parse_poly(POLY)
        self.assertEqual(len(rings), 1)
        self.assertEqual(len(rings[0]), 4)

    def test_blocks_cover_a_ring_crossing_tiles(self):
        # 5.625 degrees east is a block edge at zoom 6
        self.assertEqual({x for x, _ in blocks_for(parse_poly(POLY))}, {32, 33})

    def test_ring_inside_a_box_without_touching_its_centre(self):
        ring = [(0.1, 0.1), (0.2, 0.1), (0.2, 0.2)]
        self.assertTrue(ring_touches_box(ring, (0, 0, 10, 10)))
        self.assertFalse(ring_touches_box(ring, (1, 1, 10, 10)))


if __name__ == "__main__":
    unittest.main()
