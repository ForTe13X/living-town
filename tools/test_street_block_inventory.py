"""Synthetic geometry checks for the private street survey; no game files required."""
import unittest

from shapely import Polygon, box

from street_block_inventory import assign_frontages, block_summary, roadside_runs


class StreetSurvey(unittest.TestCase):
    def test_seams_rear_buildings_and_empty_windows(self):
        roads = [box(0, 0, 56, 7), box(56, 0, 112, 7)]
        buildings = [box(7, 11, 17, 21), box(7, 23, 17, 32), box(29, 12, 39, 20), box(60, -13, 70, -6)]
        sides = roadside_runs(roads, 56)
        self.assertEqual([side.high - side.low for side in sides], [112, 112])
        assigned, multiple = assign_frontages(sides, buildings, roads, 24)
        data, pairs = block_summary(sides, assigned, [{"Residential"}] * 4, 24, 56)
        self.assertEqual((data["assigned_outlines"], multiple), (3, 0))
        self.assertEqual(pairs, [(0, 2)])
        self.assertEqual(data["nearby_pair_center_pitch_tiles"]["50"], 22)
        self.assertEqual(data["nearby_pair_projected_clear_gap_tiles"]["50"], 12)
        self.assertEqual(data["outlines_per_complete_window"], {0: 2, 1: 1, 2: 1})

    def test_outward_ray_on_inner_road_edge(self):
        ring = Polygon([(0, 0), (130, 0), (130, 130), (0, 130)],
                       holes=[[(10, 10), (120, 10), (120, 120), (10, 120)]])
        sides = roadside_runs([ring], 56)
        assigned, _ = assign_frontages(sides, [box(40, 16, 48, 28)], [ring], 24)
        self.assertEqual([(s.fixed, s.outward, f.setback) for i, s in enumerate(sides) for f in assigned[i]],
                         [(10, 1, 6)])


if __name__ == "__main__":
    unittest.main()
