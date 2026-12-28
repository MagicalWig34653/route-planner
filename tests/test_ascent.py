import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / "tools" / "elevation"))
from ascent import ascent_m, combine, distance_m, resample, smooth  # noqa: E402


class AscentTest(unittest.TestCase):
    def test_steady_climb_counts_fully(self):
        self.assertEqual(ascent_m([100, 150, 220], 5), 120)

    def test_small_ripples_do_not_count(self):
        self.assertEqual(ascent_m([100, 102, 100, 103, 100], 5), 0)

    def test_two_climbs_add_up(self):
        self.assertEqual(ascent_m([100, 150, 120, 200, 100], 5), 130)

    def test_descent_is_no_ascent(self):
        self.assertEqual(ascent_m([200, 150, 100], 5), 0)

    def test_climb_still_running_at_the_end(self):
        self.assertEqual(ascent_m([100, 90, 130], 5), 40)

    def test_resample_keeps_spacing_across_corners(self):
        line = [(10.0, 50.0, 0.0), (10.001, 50.0, 10.0), (10.001, 50.001, 20.0)]
        points = resample(line, 25)
        gaps = [distance_m(a, b) for a, b in zip(points, points[1:])]
        self.assertLessEqual(max(gaps), 25.01)
        self.assertAlmostEqual(points[1][2], 10 * 25 / distance_m(line[0], line[1]), places=3)

    def test_tunnel_uses_the_road_height(self):
        self.assertEqual(combine([100, 290, 120], [102, 110, None], 15), [100, 110, 120])

    def test_smooth_keeps_a_constant(self):
        self.assertEqual(smooth([5, 5, 5, 5], 2), [5, 5, 5, 5])


if __name__ == "__main__":
    unittest.main()
