"""Summarize native --profile-route runs and project vegetation geometry costs.

Pass capture folders or route-profile.json files. Density factors change the
number of existing stems and blades, retaining the measured LOD mix, coverage
and camera. Trees reuse the same meshes. Distant tiles stay fixed. This models
work and storage, not pixel overdraw or hypothetical frame times.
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


def project(sample: dict, grass: float, trees: float) -> dict:
    """Scale one simultaneous observation. Do not sum independent peaks."""
    check_density(grass, trees)
    triangles = visible = storage = 0
    for name in LAYERS:
        row = sample[name]
        timber = name in ("bark", "leaves")
        factor = trees if timber else grass if name == "blades" else 1
        triangles += factor * row["triangles"]
        visible += factor * row["visible_triangles"]
        # All generated trees share a fixed asset catalogue. The charged
        # subset already present in this view is reused at higher densities.
        storage += (int(trees > 0) if timber else factor) * row["mesh_bytes"]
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
    return result


def canopy_at_peak(samples: list[dict]) -> dict:
    """Report simultaneous workload at the largest resident canopy allocation."""
    row = max(samples, key=lambda s: s["proxy_bytes_with_allowance"])
    return {
        "frame": row["frame"],
        "tile_area_km2": row["tile_area_km2"],
        "estimated_stems": row["estimated_stems"],
        "canopy_cells": row.get("canopy_cells"),
        "tiles": row["inner"]["instances"] + row["outer"]["instances"],
        "triangles": row["inner"]["triangles"] + row["outer"]["triangles"],
        "bytes_with_allowance": row["proxy_bytes_with_allowance"],
        "near_trunks": row["bark"]["instances"],
    }


def focused_budget(run: dict, fps: float) -> dict | None:
    """Compare focused wall times with a frame budget. Keep missing data explicit."""
    intervals = run.get("focused_intervals_us")
    if intervals is None:
        return None  # Older captures report percentiles only.
    n = len(intervals)
    if n + run["unfocused_samples"] != run["frame_interval_us"]["samples"]:
        raise ValueError("Focused and unfocused counts disagree with the route length")
    if not n:
        return None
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
        "unfocused_samples": run["unfocused_samples"],
        "focused": focused_budget(run, fps),
        "camera": run.get("camera_settings"),
        "p95_headroom_ms": round(1000 / fps - frame["p95"] / 1000, 3),
        "stage_us": run.get("stage_us"),
        "gpu_passes_us": run["gpu_passes_us"],
        "vegetation_samples": len(rows),
    }
    if population is not None or area_km2 is not None:
        if not population or population < 0 or not area_km2 or not math.isfinite(area_km2) or area_km2 < 0:
            raise ValueError("Supply positive values for both --population and --area-km2")
        if not rows:
            raise ValueError(f"{path} lacks vegetation observations")
        result["stand"] = stand(rows, limits, population, area_km2)
    if rows:
        result["proxy_limits"] = limits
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
    return result


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profiles", type=Path, nargs="+")
    parser.add_argument("--grass", type=float, default=1, help="Blade batch density multiplier")
    parser.add_argument("--trees", type=float, default=1, help="Placed tree density multiplier")
    parser.add_argument("--fps", type=float, default=60, help="Reference frame rate")
    parser.add_argument("--population", type=int, help="Total stems in a hypothetical stand")
    parser.add_argument("--area-km2", type=float, help="Area of that stand, in square kilometres")
    parser.add_argument("--json", action="store_true")
    opt = parser.parse_args()
    try:
        runs = [
            summarize(p, opt.grass, opt.trees, opt.fps, opt.population, opt.area_km2)
            for p in opt.profiles
        ]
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
        if focused := run["focused"]:
            print(f"  Focused p50 / p95 / max {focused['p50_us']/1000:.2f} / "
                  f"{focused['p95_us']/1000:.2f} / {focused['max_us']/1000:.2f} ms, "
                  f"{focused['over_budget']}/{focused['samples']} over budget "
                  f"({focused['over_budget_pct']:.2f}%)")
        if canopy := run.get("canopy_at_peak_bytes"):
            count = canopy["canopy_cells"]
            cells = "" if count is None else f", {count:,} cells"
            print(f"  Resident at frame {canopy['frame']}, {canopy['near_trunks']:,} near trunks"
                  f", {canopy['tiles']} canopy tiles{cells}, {canopy['triangles']:,} proxy triangles"
                  f", {canopy['bytes_with_allowance']/MIB:.2f} MiB with allowance")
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
    print("Arrows show sampled peak -> projected peak at the selected density. Frame times are measured.")


if __name__ == "__main__":
    main()
