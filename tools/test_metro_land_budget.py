"""Small public fixtures for the metro land, housing and state boundary calculations."""

import tempfile
import unittest
from pathlib import Path

from illinois_urban_areas import FIELDS, read_state
from metro_land_budget import Cell, plan


class MetroBudgetTests(unittest.TestCase):
    def test_certified_bridge_never_converts_its_protected_middle(self):
        dry = Cell(0, 0, 16, 0, 0, 1, 300, -1)
        frame = {
            (0, 0): Cell(16, 0, 0, 0, 0, 0, 0, -1),
            (1000, 0): dry,
            (2000, 0): Cell(0, 0, 0, 0, 16, 40, -1, -1),
            (3000, 0): dry,
        }
        budget = {
            "frame_km2": 1,
            "suburban_dwellings": 31,
            "suburban_frame_km2": 1,
            "core_dwellings": 2,
        }
        closed, _, _ = plan(frame, 0, 4000, False, budget, 3)
        open_, homes, _ = plan(
            frame, 0, 4000, False, budget, 3, [((1000, 0), (3000, 0), 2130)]
        )
        self.assertEqual(closed["shortfall_km2"], 1)
        self.assertEqual(open_["shortfall_km2"], 0)
        self.assertEqual(set(homes), {(1000, 0), (3000, 0)})
        self.assertEqual(sum(homes.values()) + open_["retained_suburban_dwellings"], 31)

    def test_connected_land_and_unit_conservation(self):
        frame = {
            (0, 0): Cell(16, 0, 0, 0, 0, 0, 100, -1),
            (1000, 0): Cell(2, 0, 10, 2, 2, 5, -1, 250),
            (2000, 0): Cell(0, 0, 16, 0, 0, 2, 300, -1),
            (4000, 0): Cell(0, 0, 16, 0, 0, 0, 200, -1),
        }
        stock = {
            "frame_km2": 10,
            "suburban_dwellings": 101,
            "suburban_frame_km2": 1.5,
            "core_dwellings": 19,
        }
        report, allocation, inside = plan(frame, 16, 4000, True, stock, 12)
        self.assertEqual(inside, {(0, 0)})
        self.assertEqual(report["standalone_candidate_cells"], 3)
        self.assertEqual(set(allocation), {(1000, 0), (2000, 0)})
        self.assertEqual(report["new_gross_area_km2"], 1.875)
        self.assertEqual(report["shortfall_km2"], 0.125)
        self.assertEqual(report["new_crop_exposed_km2"], 0.125)
        self.assertEqual(report["other_retained_km2"], 0.125)
        self.assertEqual(
            sum(allocation.values()) + report["retained_suburban_dwellings"], 101
        )
        self.assertEqual(report["retained_core_dwellings"], 19)
        for crop_cap, county in [(0, True), (16, False)]:
            constrained, homes, _ = plan(frame, crop_cap, 4000, county, stock, 12)
            self.assertFalse(homes)
            self.assertEqual(constrained["retained_suburban_dwellings"], 101)

    def test_state_part_ranking_uses_units_and_retains_unoccupied_land(self):
        rows = [
            ("17", "0001", 1000, 5, "10000", "A, IL-IN"),
            ("18", "0001", 9000, 50, "10000", "A, IL-IN"),
            ("17", "0002", 2000, 0, "10000", "A, IL-IN"),
            ("17", "0003", 500, 9, "20000", "B, IL"),
        ]
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "blocks.txt"
            lines = [FIELDS]
            for state, block, area, homes, ua, name in rows:
                geoid = state + "001" + "000100" + block
                lines.append(
                    f"{state}|001|000100|{block}|{geoid}|{area}|{homes}|0|{ua}|{name}"
                )
            path.write_text("\n".join(lines) + "\n", encoding="utf-8")
            result = read_state(path, "17")
        first, second = result["ranked_areas"]
        self.assertEqual((first["uace"], second["uace"]), ("20000", "10000"))
        self.assertEqual(second["housing_units"], 5)
        self.assertEqual(second["zero_unit_land_km2"], 0.002)
        self.assertEqual(result["bands_by_in_state_housing_units"]["all"]["blocks"], 3)


if __name__ == "__main__":
    unittest.main()
