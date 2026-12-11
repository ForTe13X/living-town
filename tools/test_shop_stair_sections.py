import unittest

from attached_home_routes import Edges
from dual_core_apartment import edge
from shop_stair_sections import (
    approach_lengths,
    flight_side,
    grouped_lanes,
    position_relative_to_grade,
    storefront_orientation,
)


class ExteriorStairGeometryTests(unittest.TestCase):
    def test_public_setback_stair_depth_and_walk_detour_have_distinct_origins(self):
        foot = (5, 4, 0)
        a, b = (2, 2, 0), (2, 1, 0)
        road = [(0, 0, 0), (5, 0, 0)]
        dist = {b: 3, foot: 10}
        self.assertEqual(
            approach_lengths(foot, dist, road, [(a, b)]),
            {
                "nearest_road_manhattan_steps": 4,
                "road_to_foot_detour_steps": 6,
                "road_to_nearest_shopping_entrance_outside": 3,
                "toe_depth_from_nearest_sales_threshold": 2,
            },
        )
        self.assertIsNone(
            approach_lengths(
                foot, {**dist, (3, 2, 0): 3}, road, [(a, b), (a, (3, 2, 0))]
            )["toe_depth_from_nearest_sales_threshold"]
        )

    def test_three_treads_require_three_physical_edges_on_one_side(self):
        foot = (0, 0, 0)
        grade = {(x, -1, 0): "shop" for x in (1, 2, 3)}
        tiles = Edges()
        tiles.wall = {edge((x, 0, 0), (x, -1, 0)) for x in (1, 2, 3)}
        self.assertEqual(flight_side(foot, 1, 0, grade, tiles), (3, 0))
        tiles.wall.remove(edge((2, 0, 0), (2, -1, 0)))
        self.assertEqual(flight_side(foot, 1, 0, grade, tiles), (2, None))

    def test_parallel_lanes_need_unobstructed_adjacent_treads(self):
        north = ((0, 0, 0), (4, 0, 1))
        south = ((0, 1, 0), (4, 1, 1))
        detached = ((0, 4, 0), (4, 4, 1))
        flights = [north, south, detached]
        self.assertEqual(sorted(map(len, grouped_lanes(flights, set()))), [1, 2])
        self.assertEqual(
            sorted(map(len, grouped_lanes(flights, {edge((2, 0, 0), (2, 1, 0))}))),
            [1, 1, 1],
        )

    def test_tied_storefront_normals_remain_unresolved(self):
        north = {(0, -1)}
        self.assertEqual(storefront_orientation(1, 0, north), "along_frontage")
        self.assertEqual(
            storefront_orientation(0, 1, north), "perpendicular_rising_away"
        )
        self.assertEqual(
            storefront_orientation(0, -1, north), "perpendicular_rising_toward_front"
        )
        self.assertIn("ambiguous", storefront_orientation(1, 0, {(1, 0), (0, -1)}))
        self.assertEqual(
            position_relative_to_grade((1, 2, 0), north, {(1, 0, 0), (1, 1, 0)}),
            "beyond_back_edge",
        )


if __name__ == "__main__":
    unittest.main()
