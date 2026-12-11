"""Compare fitted bit-mask translations with direct enumeration on small irregular plans."""

import random
import unittest
from collections import Counter, defaultdict

from stacked_rooms import inspect_pair, normalized, placement_counts, raster


class StackedRoomsTests(unittest.TestCase):
    def test_irregular_plates_and_sparse_rooms(self):
        rng = random.Random(42)
        for _ in range(150):
            plate = {(x, y) for x in range(9) for y in range(8) if rng.random() < 0.8}
            lower = {(x, y) for x in range(9) for y in range(8) if rng.random() < 0.35}
            shape = {
                (x, y) for x in range(4) for y in range(3) if rng.random() < 0.5
            } or {(0, 0)}
            minx, miny = min(x for x, _ in shape), min(y for _, y in shape)
            shape = {(x - minx, y - miny) for x, y in shape}
            masks = [
                raster([(x, y, 1, 1) for x, y in points], 0)
                for points in (plate, lower, shape)
            ]
            _, footprint = normalized(masks[2])
            candidates = [
                {(x + dx, y + dy) for dx, dy in shape}
                for x in range(9)
                for y in range(8)
            ]
            fits = [points for points in candidates if points <= plate]
            self.assertEqual(
                placement_counts(masks[0], masks[1], footprint),
                (
                    len(fits),
                    sum(bool(p & lower) for p in fits),
                    sum(p <= lower for p in fits),
                ),
            )

    def test_one_upper_room_can_project_onto_two_lower_bathrooms(self):
        lower = [("bathroom", ((-2, 7, 1, 2),)), ("bathroom", ((-1, 7, 1, 2),))]
        upper = [("bathroom", ((-2, 7, 2, 2),)), ("hall", ((0, 7, 2, 2),))]
        stats = defaultdict(Counter)
        inspect_pair(lower, upper, "test", stats)
        row = stats["all", "bathroom"]
        self.assertEqual(
            (row["rooms"], row["complete_overlap"], row["cells_over_same_use"]),
            (1, 1, 4),
        )
        self.assertAlmostEqual(
            row["expected_complete_rooms_under_uniform_placement"], 1 / 3
        )
        self.assertAlmostEqual(row["expected_any_rooms_under_uniform_placement"], 2 / 3)


if __name__ == "__main__":
    unittest.main()
