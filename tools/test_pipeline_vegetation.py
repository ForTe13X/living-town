"""Accounting invariants for the route profiler, independent of capture content."""
import unittest

from vegetation_model import LAYERS, canopy_at_peak, focused_budget, peaks, stand


def sample(blades, trees):
    # One ten-triangle mesh per tree part, one mesh for all of the blades.
    def row(count, size):
        return dict(instances=count, triangles=count * 10,
                    visible_triangles=count * 5, mesh_bytes=size)

    layers = {name: row(0, 0) for name in LAYERS}
    layers.update(blades=row(blades, blades * 20), leaves=row(trees, 80),
                  bark=row(trees, 30), outer=row(1, 40))
    return layers


class VegetationAccounting(unittest.TestCase):
    def test_noncoincident_peaks_and_instance_reuse(self):
        rows = [sample(10, 1), sample(1, 5)]
        self.assertEqual(peaks(rows, grass=1, trees=1), {
            "resident_triangles": 130, "view_visible_triangles": 65, "mesh_bytes": 350,
        })
        self.assertEqual(peaks(rows, grass=0.5, trees=2), {
            "resident_triangles": 215, "view_visible_triangles": 108, "mesh_bytes": 250,
        })
        with self.assertRaises(ValueError):
            peaks(rows, float("nan"), 1)

    def test_canopy_uses_a_single_frame_and_accepts_older_captures(self):
        small = dict(sample(10, 10), frame=1, proxy_bytes_with_allowance=300,
                     tile_area_km2=4, estimated_stems=600, canopy_cells=8)
        large = dict(sample(1, 1), frame=2, proxy_bytes_with_allowance=500,
                     tile_area_km2=2, estimated_stems=400)
        large["inner"] = large["outer"]
        self.assertEqual(canopy_at_peak([small, large]), dict(
            frame=2, tile_area_km2=2, estimated_stems=400, canopy_cells=None,
            tiles=2, triangles=20, bytes_with_allowance=500, near_trunks=1,
        ))

    def test_focused_frame_budget_is_measured_and_omits_background_frames(self):
        run = dict(frame_interval_us={"samples": 5}, unfocused_samples=1)
        self.assertIsNone(focused_budget(run, 100))
        run["focused_intervals_us"] = [10_001, 7_000, 8_000, 10_000]
        self.assertEqual(focused_budget(run, 100), dict(
            samples=4, p50_us=8000, p95_us=10001, max_us=10001,
            over_budget=1, over_budget_pct=25,
        ))
        self.assertEqual(focused_budget(run, 60)["over_budget"], 0)
        run["focused_intervals_us"] = []
        with self.assertRaises(ValueError):
            focused_budget(run, 60)
        run["unfocused_samples"] = 5
        self.assertIsNone(focused_budget(run, 60))

    def test_hypothetical_population_cannot_enlarge_the_resident_pool(self):
        limits = dict(outer_tile_area_m2=250_000, outer_slots=3, outer_cells_per_tile=8,
                      outer_triangles_per_tile=100, outer_bytes_per_tile=1024, shared_atlas_bytes=512)
        case = stand([sample(1, 5)], limits, 120_000, 1.1)
        self.assertEqual(case["all_individual_triangles_at_sampled_mix"], 2_400_000)
        self.assertEqual(case["outer_tiles_by_area"], 5)
        self.assertTrue(case["needs_paging"])
        self.assertEqual(case["full_outer_cells"], 24)
        self.assertEqual(case["full_outer_triangles"], 300)
        self.assertEqual(case["full_outer_bytes_with_allowance"], 3584)
