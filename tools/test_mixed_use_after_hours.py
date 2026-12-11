import unittest
from collections import Counter

from dual_core_apartment import edge
from mixed_use_after_hours import (
    SCENARIOS,
    Network,
    StairRun,
    Summary,
    outdoor_components,
    reach,
)


class AfterHoursTests(unittest.TestCase):
    def test_ordinary_commercial_door_and_independent_residential_stair(self):
        road, shop, landing, bed = (0, 0, 0), (1, 0, 0), (1, 0, 1), (2, 0, 1)
        side, hall, up, other_bed = (0, 5, 0), (1, 5, 0), (1, 5, 1), (2, 5, 1)
        all_nodes = {road, shop, landing, bed, side, hall, up, other_bed}
        g = Network(all_nodes, {road, side}, set(), [], [(shop, landing), (hall, up)],
                    {shop}, all_nodes - {shop}, {edge(road, shop)}, set(),
                    {bed: "shared", other_bed: "independent"}, {(bed, landing), (other_bed, up)},
                    {road, side}, {(shop, landing): StairRun(True, False, False, True, set()),
                                   (hall, up): StairRun(False, True, False, True, set())})
        cases = {name: reach(g, name) for name in SCENARIOS}
        self.assertEqual(cases["ordinary_doors_open"], ({"shared", "independent"}, g.thresholds))
        self.assertEqual(cases["commercial_doors_closed"], ({"independent"}, {(other_bed, up)}))
        self.assertEqual(cases["no_vertical_links"], (set(), set()))
        summary = Summary()
        summary.add(Counter(upper_bedroom_defs=2), cases, g.targets)
        self.assertEqual(summary.records["some_baseline_reachable_bedrooms_bypass_grade_commercial"], 1)
        self.assertEqual(summary.bedrooms["requires_at_least_one_grade_commercial_swing_door"], 1)
        self.assertEqual(summary.bedrooms["strict_residential_or_circulation_witness"], 1)
        self.assertEqual(summary.stairs["bedrooms_with_only_indoor_witness"], 1)

    def test_commercial_doorless_passage_stays_open_until_the_program_is_removed(self):
        road, shop, landing, bed = (0, 0, 0), (1, 0, 0), (1, 0, 1), (2, 0, 1)
        nodes = {road, shop, landing, bed}
        g = Network(nodes, {road}, set(), [], [(shop, landing)], {shop}, nodes - {shop}, set(),
                    {edge(road, shop)}, {bed: "room"}, {(bed, landing)}, {road},
                    {(shop, landing): StairRun(True, False, False, True, set())})
        self.assertEqual(reach(g, "commercial_doors_closed")[0], {"room"})
        self.assertEqual(reach(g, "commercial_grade_removed")[0], set())
        self.assertEqual(reach(g, "grade_entry_requires_swing")[0], set())

    def test_commercial_threshold_on_a_tread_is_shut_even_with_exterior_foot(self):
        foot, landing, bed = (0, 0, 0), (4, 0, 1), (5, 0, 1)
        threshold = edge((1, 0, 0), (2, 0, 0))
        g = Network({foot, landing, bed}, {foot}, set(), [], [(foot, landing)], set(),
                    {foot, landing, bed}, {threshold}, set(), {bed: "room"}, {(bed, landing)},
                    {foot}, {(foot, landing): StairRun(True, False, False, False, {threshold})})
        self.assertEqual(reach(g, "ordinary_doors_open")[0], {"room"})
        self.assertEqual(reach(g, "commercial_doors_closed")[0], set())
        self.assertEqual(reach(g, "commercial_grade_removed")[0], set())
        g.stair_runs[foot, landing] = StairRun(False, True, True, False, set())
        self.assertEqual(reach(g, "residential_via_direct_exterior_stairs")[0], {"room"})
        self.assertEqual(reach(g, "residential_with_indoor_grade_stairs")[0], set())

    def test_enclosed_court_links_its_own_exits_without_gaining_a_street_start(self):
        street, front, court_a, court_b = (0, 0, 0), (1, 0, 0), (2, 0, 0), (3, 0, 0)
        public, links = outdoor_components({street, front, court_a, court_b}, {street},
                                         {front, court_a, court_b}, {edge(front, court_a)})
        self.assertEqual(public, {front})
        self.assertEqual({edge(a, b) for a, b in links}, {edge(court_a, court_b)})


if __name__ == "__main__":
    unittest.main()
