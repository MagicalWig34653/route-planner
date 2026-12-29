import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "bench"))
from summary import nine_of_ten, round_up  # noqa: E402


class NineOfTen(unittest.TestCase):
    def test_at_least_nine_of_ten_values_are_covered(self):
        for count in range(1, 60):
            values = list(range(count))
            limit = nine_of_ten(values)
            self.assertGreaterEqual(sum(v <= limit for v in values), 0.9 * count, count)

    def test_small_groups_fall_back_to_the_slowest(self):
        self.assertEqual(nine_of_ten([3, 1, 2]), 3)

    def test_a_limit_is_never_rounded_down(self):
        self.assertEqual(round_up(0.961), 1.0)
        self.assertEqual(round_up(4.966), 5.0)
        self.assertEqual(round_up(1.608), 1.7)
        self.assertEqual(round_up(1.7), 1.7)


if __name__ == "__main__":
    unittest.main()
