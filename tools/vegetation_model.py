"""Summarize native --profile-route runs and project vegetation geometry costs.

Pass capture folders or route-profile.json files. Density factors change the
number of existing stems and blades, retaining the measured LOD mix, coverage
and camera. Trees reuse the same meshes. Distant tiles stay fixed. End views
sum signed triangle areas by winding before wind, culling, depth and alpha.
This estimates geometry and storage. Only real runs provide frame times.
"""
from __future__ import annotations

import argparse
import json
import math
from pathlib import Path

LAYERS = ("blades", "cards", "bark", "leaves", "inner", "outer")
MIB = 1024 * 1024


def check_density(grass: float, trees: float) -> None:
    if any(not math.isfinite(f) or f < 0 for f in (grass, trees)):
        raise ValueError("Density factors must be finite and nonnegative")


def density(layer: str, grass: float, trees: float) -> float:
    if layer in ("bark", "leaves"):
        return trees
    return grass if layer == "blades" else 1


def footprint(view: dict | None, grass: float, trees: float) -> dict | None:
    """One clipped 3D view. A missing mesh invalidates the total, even at low density."""
    if view is None:
        return None
    check_density(grass, trees)
    layers = view["layers"]
    if any(name not in LAYERS for name in layers):
        raise ValueError("Unrecognized vegetation layer")
    missing = sum(row["unavailable"] for row in layers.values())
    if missing:
        return {"unavailable": missing}
    return {
        key: round(sum(density(name, grass, trees) * row[key]
                       for name, row in layers.items()))
        for key in ("triangles", "in_frame", "below_one_pixel", "front_px", "back_px")
    }


def project(sample: dict, grass: float, trees: float) -> dict:
    """Scale one simultaneous observation. Do not sum independent peaks."""
    check_density(grass, trees)
    triangles = visible = storage = 0
    for name in LAYERS:
        row = sample[name]
        factor = density(name, grass, trees)
        triangles += factor * row["triangles"]
        visible += factor * row["visible_triangles"]
        # All generated trees share a fixed asset catalogue. The charged
        # subset already present in this view is reused at higher densities.
        storage_factor = int(trees > 0) if name in ("bark", "leaves") else factor
        storage += storage_factor * row["mesh_bytes"]
    return {
        "resident_triangles": round(triangles),
        "view_visible_triangles": round(visible),
        "mesh_bytes": round(storage),
    }


def peaks(samples: list[dict], grass: float, trees: float) -> dict:
    rows = [project(sample, grass, trees) for sample in samples]
    return {key: max(row[key] for row in rows) for key in rows[0]}


def stand(samples: list[dict], limits: dict, stems: int, area_km2: float) -> dict:
    """Compare all stems as individual meshes with a saturated outer tile cover.

    Tile count rounds up by area only. An irregular footprint can touch more
    tiles. A scenario exceeding retention needs paging. It does not enlarge
    the live pool. No allocation is proportional to the hypothetical stems.
    """
    pairs = [s for s in samples if s["bark"]["instances"] == s["leaves"]["instances"]]
    count = sum(s["bark"]["instances"] for s in pairs)
    tris = sum(s["bark"]["triangles"] + s["leaves"]["triangles"] for s in pairs)
    result = {
        "stems": stems,
        "area_km2": area_km2,
        "stems_per_m2": stems / (area_km2 * 1e6),
        "all_individual_triangles_at_sampled_mix": round(stems * tris / count) if count else None,
    }
    if limits:
        tile_count = math.ceil(area_km2 * 1e6 / limits["outer_tile_area_m2"])
        resident = min(tile_count, limits["outer_slots"])
        result.update(
            outer_tiles_by_area=tile_count,
            retained_outer_tiles=resident,
            needs_paging=tile_count > resident,
            full_outer_triangles=resident * limits["outer_triangles_per_tile"],
            full_outer_bytes_with_allowance=(resident * limits["outer_bytes_per_tile"]
                                             + limits.get("shared_atlas_bytes", 0)),
        )
        if "outer_cells_per_tile" in limits:
            result["full_outer_cells"] = resident * limits["outer_cells_per_tile"]
            cell_area = limits["outer_tile_area_m2"] / limits["outer_cells_per_tile"]
            result["target_stems_per_outer_cell"] = cell_area * result["stems_per_m2"]
        # Only compare to the placement policy serialized by this executable.
        # Older profiles record a proxy weight but no mature tree density.
        if "woodland_stems_per_m2" in limits:
            density = limits["woodland_stems_per_m2"]
            if not math.isfinite(density) or density <= 0:
                raise ValueError("Expected a positive woodland density")
            result["unbroken_woodland"] = {
                "expected_stems_before_exclusions": density * area_km2 * 1e6,
                "target_density_multiple": result["stems_per_m2"] / density,
                "area_for_target_km2": stems / (density * 1e6),
            }
    return result


def canopy_at_peak(samples: list[dict]) -> dict:
    """Report simultaneous workload at the largest resident canopy allocation."""
    row = max(samples, key=lambda s: s["proxy_bytes_with_allowance"])
    return {
        "frame": row["frame"],
        "tile_area_km2": row.get("tile_area_km2"),
        "estimated_stems": row["estimated_stems"],
        "canopy_cells": row.get("canopy_cells"),
        "tiles": row["inner"]["instances"] + row["outer"]["instances"],
        "triangles": row["inner"]["triangles"] + row["outer"]["triangles"],
        "bytes_with_allowance": row["proxy_bytes_with_allowance"],
        "near_trunks": row["bark"]["instances"],
    }


def busiest_scene(samples: list[dict]) -> dict | None:
    """Keep the visible and changed subsets from the largest mesh census."""
    row = max((s for s in samples if "scene" in s),
              key=lambda s: s["scene"]["meshes"], default=None)
    if row is None:
        return None
    return dict(frame=row["frame"], **row["scene"])


def focused_budget(run: dict, fps: float) -> dict | None:
    """Compare focused wall times with a frame budget. Keep missing data explicit."""
    intervals = run.get("focused_intervals_us")
    if intervals is None:
        return None  # Older captures report percentiles only.
    n = len(intervals)
    if n + run["unfocused_samples"] != run["frame_interval_us"]["samples"]:
        raise ValueError("Focused and unfocused counts disagree with the route length")
    pending = run.get("focused_terrain_pending")
    if pending is not None and (not isinstance(pending, list) or len(pending) != n):
        raise ValueError("Expected one terrain backlog per focused interval")
    if not n:
        return None
    result = _interval_budget(intervals, fps)
    if pending is not None:
        groups = {}
        for interval, depth in zip(intervals, pending):
            if depth is not None and (type(depth) is not int or depth < 0):
                raise ValueError("Invalid terrain backlog")
            key = "unknown" if depth is None else "busy" if depth else "idle"
            groups.setdefault(key, []).append(interval)
        result["by_terrain"] = {
            name: _interval_budget(times, fps) for name, times in groups.items()
        }
    return result


def _interval_budget(intervals: list, fps: float) -> dict:
    n = len(intervals)
    times = sorted(intervals)
    if times[0] < 0 or not all(math.isfinite(t) for t in times):
        raise ValueError("Invalid wall interval")
    over = sum(t * fps > 1_000_000 for t in times)
    # Match Bevy's nearest-rank percentiles, including very short runs.
    return {
        "samples": n, "p50_us": times[math.ceil(n * 0.50) - 1],
        "p95_us": times[math.ceil(n * 0.95) - 1], "max_us": times[-1],
        "over_budget": over, "over_budget_pct": round(100 * over / n, 2),
    }


def terrain_timing(clock: dict) -> dict:
    """Seconds since the first render-ready frame. An unknown queue is never idle."""
    elapsed, known, busy = (clock[key] for key in ("elapsed_us", "known_us", "busy_us"))
    if not 0 <= busy <= known <= elapsed:
        raise ValueError("Inconsistent terrain clock durations")
    first, since = clock["first_idle_us"], clock["idle_since_us"]
    if ((first is not None and not 0 <= first <= elapsed)
            or (since is not None and (first is None or not first <= since <= elapsed))
            or ((clock["outstanding"] == 0) != (since is not None))):
        raise ValueError("Inconsistent terrain idle markers")
    return {
        "first_idle_s": None if first is None else first / 1e6,
        "final_idle_s": None if since is None else since / 1e6,
        "busy_s": busy / 1e6, "unknown_s": (elapsed - known) / 1e6,
        "elapsed_s": elapsed / 1e6, "peak": clock["peak"], "outstanding": clock["outstanding"],
    }


def summarize(path: Path, grass: float, trees: float, fps: float,
              population: int | None = None, area_km2: float | None = None) -> dict:
    check_density(grass, trees)
    if not math.isfinite(fps) or fps <= 0:
        raise ValueError("Use a positive frame rate")
    if path.is_dir():
        path /= "route-profile.json"
    run = json.loads(path.read_text(encoding="utf-8"))
    frame = run["frame_interval_us"]
    if not frame["samples"] or not run["save_round_trip"]:
        raise ValueError(f"{path} has no usable frame intervals or failed save verification")
    census = run.get("vegetation") or {}
    rows = census.get("samples", [])
    limits = census.get("proxy_limits", {})
    result = {
        "run": path.parent.name,
        "world": [run["generator"], run["seed"]],
        "window": run["window"],
        "adapter": run["render_adapter"],
        "frame_interval_us": frame,
        "interval_clock": run.get("interval_clock", "bevy_time_real"),
        "time_real_delta_us": run.get("time_real_delta_us"),
        "task_threads": run.get("task_threads"),
        "unfocused_samples": run["unfocused_samples"],
        "focused": focused_budget(run, fps),
        "camera": run.get("camera_settings"),
        "quality": run.get("quality"),
        "p95_headroom_ms": round(1000 / fps - frame["p95"] / 1000, 3),
        "stage_us": run.get("stage_us"),
        "after_hud_us": run.get("after_hud_us"),
        "gpu_passes_us": run["gpu_passes_us"],
        "vegetation_samples": len(rows),
        "end_view": census.get("end_view"),
        "projected_end_view": footprint(census.get("end_view"), grass, trees),
    }
    if clock := census.get("terrain_clock"):
        result["terrain_timing"] = terrain_timing(clock)
    if population is not None or area_km2 is not None:
        if not population or population < 0 or not area_km2 or not math.isfinite(area_km2) or area_km2 < 0:
            raise ValueError("Supply positive values for both --population and --area-km2")
        if not rows:
            raise ValueError(f"{path} lacks vegetation observations")
        result["stand"] = stand(rows, limits, population, area_km2)
    if rows:
        result["proxy_limits"] = limits
        result["scene_at_peak_meshes"] = busiest_scene(rows)
        result["canopy_at_peak_bytes"] = canopy_at_peak(rows)
        result.update(
            peak=peaks(rows, 1, 1),
            projected_peak=peaks(rows, grass, trees),
            peak_by_layer={
                name: {key: max(s[name][key] for s in rows) for key in rows[0][name]}
                for name in LAYERS
            },
            peak_proxy_bytes_with_allowance=result["canopy_at_peak_bytes"]["bytes_with_allowance"],
            peak_estimated_stems=max(s["estimated_stems"] for s in rows),
            peak_census_us=max(s["census_us"] for s in rows),
            pending_tiles_at_last_sample=rows[-1]["pending_tiles"],
        )
        if (queued := rows[-1].get("queued_tiles")) is not None:
            result["queued_tiles_at_last_sample"] = queued
            result["outstanding_tiles_at_last_sample"] = queued + rows[-1]["pending_tiles"]
            result["first_idle_frame"] = next((
                s["frame"] for s in rows if s.get("queued_tiles") == 0 and s["pending_tiles"] == 0
            ), None)
    return result


def signed_walk(path: Path, run: dict) -> list[dict]:
    folder = path if path.is_dir() else path.parent
    files = [folder / f for f in ("walkthrough.json", "observed-route.json")
             if (folder / f).is_file()]
    if len(files) != 1:
        raise ValueError(f"{folder} needs exactly one walk report")
    report = json.loads(files[0].read_text(encoding="utf-8"))
    if files[0].name == "observed-route.json":
        if [report["generator"], report["seed"]] != run["world"]:
            raise ValueError(f"{folder} itinerary and profile worlds differ")
        trail = report["signed_trail"]
    else:
        trail = report["signedTrail"]
    if not trail or all(p == trail[0] for p in trail):
        raise ValueError(f"{folder} has no recorded movement")
    return trail


def itinerary(world: list[int], trail: list[dict]) -> dict:
    """Keep turns, reversals and both ends of each stair or transfer."""
    def straight(a, b, c):
        if a["level"] != b["level"] or b["level"] != c["level"]:
            return False

        def delta(p, q):
            return tuple(q["point"][k] - p["point"][k] for k in ("x", "y"))

        step = delta(a, b)
        return sum(map(abs, step)) == 1 and step == delta(b, c)

    stops = [dict(name=f"step-{i}", at=p) for i, p in enumerate(trail)
             if i in (0, len(trail) - 1) or not straight(trail[i - 1], p, trail[i + 1])]
    return dict(generator=world[0], seed=world[1], stops=stops)


def match_walks(paths: list[Path], runs: list[dict]) -> None:
    """Compare full trajectories, including intermediate squares and storeys."""
    if len(paths) < 2:
        raise ValueError("--same-walk needs at least two profiles")
    reference = signed_walk(paths[0], runs[0])
    for path, run in zip(paths[1:], runs[1:]):
        if run["world"] != runs[0]["world"]:
            raise ValueError(f"{path} is from a different world")
        trail = signed_walk(path, run)
        if trail != reference:
            index = next((i for i, (a, b) in enumerate(zip(reference, trail)) if a != b),
                         min(len(reference), len(trail)))
            raise ValueError(f"{path} differs at step {index} "
                             f"({len(reference)} vs {len(trail)} positions)")



def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profiles", type=Path, nargs="+")
    parser.add_argument("--grass", type=float, default=1, help="Blade batch density multiplier")
    parser.add_argument("--trees", type=float, default=1, help="Placed tree density multiplier")
    parser.add_argument("--fps", type=float, default=60, help="Reference frame rate")
    parser.add_argument("--population", type=int, help="Total stems in a hypothetical stand")
    parser.add_argument("--area-km2", type=float, help="Area of that stand, in square kilometres")
    parser.add_argument("--write-route", type=Path, help="Export one signed walk as a new itinerary")
    parser.add_argument("--same-walk", action="store_true", help="Require matching worlds and trails")
    parser.add_argument("--json", action="store_true")
    opt = parser.parse_args()
    try:
        runs = [
            summarize(p, opt.grass, opt.trees, opt.fps, opt.population, opt.area_km2)
            for p in opt.profiles
        ]
        if opt.same_walk:
            match_walks(opt.profiles, runs)
        if opt.write_route is not None:
            if len(runs) != 1:
                parser.error("--write-route takes one walk")
            route = itinerary(runs[0]["world"], signed_walk(opt.profiles[0], runs[0]))
            with opt.write_route.open("x", encoding="utf-8") as out:
                json.dump(route, out, indent=2)
                out.write("\n")
    except (ValueError, OSError, KeyError, OverflowError) as error:
        parser.error(str(error))
    if opt.json:
        print(json.dumps({
            "fps": opt.fps, "grass": opt.grass, "trees": opt.trees,
            "assumptions": __doc__, "runs": runs,
        }, indent=2))
        return
    print(f"route | all p50 / p95 ms | p95 headroom at {opt.fps:g} fps (ms) | unfocused | "
          "visible Mtris | mesh MiB")
    for run in runs:
        f = run["frame_interval_us"]
        line = (f"{run['run']} | {f['p50']/1000:.2f} / {f['p95']/1000:.2f} | "
                f"{run['p95_headroom_ms']:+.2f} | {run['unfocused_samples']}")
        if run["vegetation_samples"]:
            for key, divisor in (("view_visible_triangles", 1e6), ("mesh_bytes", MIB)):
                line += f" | {run['peak'][key]/divisor:.2f} -> {run['projected_peak'][key]/divisor:.2f}"
        else:
            line += " | unavailable | unavailable"
        print(line)
        clock = f"  Clock {run['interval_clock']}"
        if pools := run.get("task_threads"):
            clock += f", compute {pools['compute']}, async {pools['async_compute']}, I/O {pools['io']}"
        print(clock)
        if focused := run["focused"]:
            print(f"  Focused p50 / p95 / max {focused['p50_us']/1000:.2f} / "
                  f"{focused['p95_us']/1000:.2f} / {focused['max_us']/1000:.2f} ms, "
                  f"{focused['over_budget']}/{focused['samples']} over budget "
                  f"({focused['over_budget_pct']:.2f}%)")
            for name, group in focused.get("by_terrain", {}).items():
                print(f"    Terrain {name} p50 / p95 {group['p50_us']/1000:.2f} / "
                      f"{group['p95_us']/1000:.2f} ms, {group['over_budget']}/{group['samples']} over budget")
        if scene := run.get("scene_at_peak_meshes"):
            print(f"  Scene at frame {scene['frame']}, {scene['visible']:,} of "
                  f"{scene['meshes']:,} mesh entities visible, {scene['changed_meshes']:,} "
                  f"mesh handles and {scene['changed_bounds']:,} bounds changed")
        if canopy := run.get("canopy_at_peak_bytes"):
            count = canopy["canopy_cells"]
            cells = "" if count is None else f", {count:,} cells"
            print(f"  Resident at frame {canopy['frame']}, {canopy['near_trunks']:,} near trunks"
                  f", {canopy['tiles']} canopy tiles{cells}, {canopy['triangles']:,} proxy triangles"
                  f", {canopy['bytes_with_allowance']/MIB:.2f} MiB with allowance")
        if (queued := run.get("queued_tiles_at_last_sample")) is not None:
            pending = run["pending_tiles_at_last_sample"]
            idle = run["first_idle_frame"]
            status = "no idle sample" if idle is None else f"first idle sample at frame {idle}"
            print(f"  Last terrain sample, {queued:,} waiting, {pending:,} running or ready, {status}")
        if timing := run.get("terrain_timing"):
            first, final = timing["first_idle_s"], timing["final_idle_s"]
            first_label = "never" if first is None else f"{first:.3f} s"
            end_label = "unknown" if timing["outstanding"] is None else f"{timing['outstanding']} left"
            if final is not None:
                end_label = f"idle since {final:.3f} s"
            print(f"  Terrain queue, first idle {first_label}, {end_label}, peak {timing['peak']:,}"
                  f", busy {timing['busy_s']:.3f} of {timing['elapsed_s']:.3f} s"
                  f", unknown {timing['unknown_s']:.3f} s")
        if view := run.get("end_view"):
            totals = run["projected_end_view"]
            if skipped := totals.get("unavailable"):
                print(f"  End view incomplete, {skipped:,} meshes unavailable")
            else:
                w, h = view["viewport"]
                print(f"  End view {w}x{h} at selected density, "
                      f"{totals['in_frame']:,} triangles in frame, "
                      f"{totals['below_one_pixel']:,} below one pixel, "
                      f"{totals['front_px']/1e6:.2f} / {totals['back_px']/1e6:.2f} "
                      "front / back Mpixels before culling and shading")
        if plan := run.get("stand"):
            tris = plan["all_individual_triangles_at_sampled_mix"]
            extra = f"{tris:,} individual triangles" if tris else "no individual mix sampled"
            if "outer_tiles_by_area" in plan:
                extra += (f", {plan['retained_outer_tiles']}/{plan['outer_tiles_by_area']} outer tiles"
                          f" at full coverage, {plan['full_outer_triangles']:,} triangles"
                          f", {plan['full_outer_bytes_with_allowance']/MIB:.2f} MiB with allowance")
                if plan["needs_paging"]:
                    extra += ", paging required"
            print(f"  Model for {plan['stems']:,} stems on {plan['area_km2']:g} km^2, {extra}")
            if woodland := plan.get("unbroken_woodland"):
                print("  Before exclusions, the generator places an estimated "
                      f"{woodland['expected_stems_before_exclusions']:,.0f} stems in continuous woodland."
                      f" The target requires {woodland['target_density_multiple']:.2f}x the density"
                      f" or {woodland['area_for_target_km2']:.2f} km^2 at the current density.")
    print("Arrows show sampled peak -> projected peak at the selected density. Frame times are measured.")


if __name__ == "__main__":
    main()
