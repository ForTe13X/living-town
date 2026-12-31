"""Accounting invariants for the route profiler, independent of capture content."""
import json
from pathlib import Path
import tempfile
import unittest

from vegetation_model import (
    LAYERS, busiest_scene, canopy_at_peak, focused_budget, footprint, itinerary, match_walks,
    peaks, stand, summarize,
)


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

    def test_clipped_view_respects_fixed_tiles_and_missing_geometry(self):
        self.assertIsNone(footprint(None, 2, 2))
        row = dict(triangles=100, in_frame=60, below_one_pixel=40,
                   front_px=80.5, back_px=20.25, unavailable=0)
        view = dict(layers=dict.fromkeys(LAYERS, row))
        # One blade layer x3, two tree layers x2.5, plus three fixed layers.
        self.assertEqual(footprint(view, 3, 2.5), dict(
            triangles=1100, in_frame=660, below_one_pixel=440, front_px=886, back_px=223))
        view["layers"]["inner"] = dict(row, unavailable=2)
        self.assertEqual(footprint(view, 2, 2), {"unavailable": 2})
        self.assertEqual(footprint(dict(layers={}), 1, 1)["front_px"], 0)

    def test_canopy_uses_a_single_frame_and_accepts_older_captures(self):
        small = dict(sample(10, 10), frame=1, proxy_bytes_with_allowance=300,
                     tile_area_km2=4, estimated_stems=600, canopy_cells=8)
        large = dict(sample(1, 1), frame=2, proxy_bytes_with_allowance=500,
                     estimated_stems=400)
        large["inner"] = large["outer"]
        self.assertIsNone(busiest_scene([small, large]))
        small["scene"] = dict(meshes=55, visible=8, changed_meshes=5, changed_bounds=3)
        large["scene"] = dict(meshes=33, visible=26, changed_meshes=7, changed_bounds=11)
        self.assertEqual(busiest_scene([small, large]), dict(frame=1, **small["scene"]))
        self.assertEqual(canopy_at_peak([small, large]), dict(
            frame=2, tile_area_km2=None, estimated_stems=400, canopy_cells=None,
            tiles=2, triangles=20, bytes_with_allowance=500, near_trunks=1,
        ))

    def test_terrain_idle_requires_a_known_empty_queue_and_no_worker_results(self):
        row = dict(sample(1, 1), frame=11, proxy_bytes_with_allowance=2,
                   estimated_stems=3, census_us=4, pending_tiles=0)
        samples = [row]
        profile = dict(frame_interval_us=dict(samples=8, p95=17_000), save_round_trip=True,
                       generator=400, seed=42, window=[], render_adapter="", unfocused_samples=0,
                       gpu_passes_us={}, vegetation=dict(samples=samples))
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp, "route-profile.json")

            def read():
                path.write_text(json.dumps(profile), encoding="utf-8")
                return summarize(path, 1, 1, 60)

            self.assertNotIn("first_idle_frame", read())  # legacy capture
            samples.append(dict(row, frame=12, queued_tiles=0, pending_tiles=1))
            self.assertIsNone(read()["first_idle_frame"])
            samples.append(dict(row, frame=13, queued_tiles=0))
            samples.append(dict(row, frame=14, queued_tiles=23, pending_tiles=2))
            report = read()
            self.assertEqual(report["first_idle_frame"], 13)
            self.assertEqual(report["outstanding_tiles_at_last_sample"], 25)
            clock = dict(elapsed_us=4900000, known_us=4600000, busy_us=2500000,
                         first_idle_us=0, idle_since_us=None, outstanding=4, peak=90)
            profile["vegetation"]["terrain_clock"] = clock
            timing = read()["terrain_timing"]
            self.assertEqual(timing["first_idle_s"], 0)
            self.assertIsNone(timing["final_idle_s"])
            self.assertEqual(timing["unknown_s"], 0.3)
            clock.update(idle_since_us=3250000, outstanding=0)
            self.assertEqual(read()["terrain_timing"]["final_idle_s"], 3.25)
            clock.update(busy_us=4800000)
            with self.assertRaisesRegex(ValueError, "durations"):
                read()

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

    def test_terrain_backlog_is_matched_before_ranking_focused_intervals(self):
        run = dict(frame_interval_us={"samples": 5}, unfocused_samples=1,
                   focused_intervals_us=[10_001, 7_000, 8_000, 10_000],
                   focused_terrain_pending=[4, None, 0, 1])
        groups = focused_budget(run, 100)["by_terrain"]
        self.assertEqual(groups["busy"]["over_budget_pct"], 50)
        self.assertEqual(groups["busy"]["p50_us"], 10_000)
        self.assertEqual(groups["unknown"]["max_us"], 7_000)
        self.assertEqual(groups["idle"]["max_us"], 8_000)
        for bad in ([0], [1, 0, 0, -1], [0, 1, 2, False]):
            with self.assertRaises(ValueError):
                focused_budget(dict(run, focused_terrain_pending=bad), 100)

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
        self.assertNotIn("unbroken_woodland", case)
        self.assertAlmostEqual(case["target_stems_per_outer_cell"], 120_000 / (1.1e6 / 31_250))
        recorded = dict(limits, woodland_stems_per_m2=0.02)
        dense = stand([sample(1, 5)], recorded, 120_000, 1.5)
        self.assertEqual(dense["unbroken_woodland"], {
            "expected_stems_before_exclusions": 30_000,
            "target_density_multiple": 4.0,
            "area_for_target_km2": 6.0,
        })
        self.assertEqual(dense["full_outer_triangles"], case["full_outer_triangles"])
        for bad in [0, float("nan")]:
            with self.assertRaises(ValueError):
                stand([], dict(limits, woodland_stems_per_m2=bad), 42, 1.5)


    def test_route_keeps_turns_and_checks_every_signed_position(self):
        def position(x, level=0):
            return dict(point=dict(x=x, y=-19), level=level)

        trail = [position(x) for x in (0, -1, -2, -1)] + [position(-1, 1), position(0, 1)]
        plan = itinerary([300, 42], trail)
        self.assertEqual([s["at"] for s in plan["stops"]], trail[:1] + trail[2:])
        with tempfile.TemporaryDirectory() as tmp:
            a, b = Path(tmp, "a"), Path(tmp, "b")
            a.mkdir()
            b.mkdir()
            (a / "walkthrough.json").write_text(json.dumps(dict(signedTrail=trail)))
            runs = [dict(world=[300, 42])] * 2
            report = b / "observed-route.json"
            for actual in (trail, trail[:-1], trail[:1] + [position(-1, 1)] + trail[2:]):
                report.write_text(json.dumps(dict(generator=300, seed=42, signed_trail=actual)))
                if actual == trail:
                    match_walks([a, b], runs)
                else:
                    with self.assertRaisesRegex(ValueError, "differs at step"):
                        match_walks([a, b], runs)
