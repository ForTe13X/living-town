"""Summarize the supply-paired v37-v38 shop door survey by held-out seed and frontage."""

import argparse
import csv
import json
from collections import Counter
from pathlib import Path
from statistics import median


def distribution(values):
    values = list(values)
    return (
        {"min": min(values), "median": median(values), "max": max(values)}
        if values
        else None
    )


def measure(rows):
    new = [r for r in rows if int(r["v38_units"]) != int(r["v37_units"])]
    if any((r["v37_units"], r["v38_units"]) != ("2", "3") for r in new):
        raise ValueError("Unexpected dwelling transition")
    modes = {}
    for name, subset in [
        ("outdoor", [r for r in new if r["hall_cells"] == "0"]),
        ("hall", [r for r in new if int(r["hall_cells"])]),
    ]:
        beds = [int(r[f"bedrooms_{suffix}"]) for r in subset for suffix in "abc"]
        modes[name] = {
            "sites": len(subset),
            "flats": len(beds),
            "bedrooms_per_flat": dict(sorted(Counter(beds).items())),
            "private_floor_cells": distribution(
                int(r[f"private_{s}"]) for r in subset for s in "abc"
            ),
            "door_steps_from_landing": distribution(
                int(r[f"walk_{s}"]) for r in subset for s in "abc"
            ),
            "all_working_sides": sum(int(r["working_sides"]) for r in subset),
            "entries_into_living": sum(int(r["entries_into_living"]) for r in subset),
            "deck_cells": distribution(int(r["gallery_cells"]) for r in subset),
            "hall_cells_including_gate": distribution(
                int(r["hall_cells"]) for r in subset
            ),
            "windows": sum(int(r["hall_windows"]) for r in subset),
        }
    by_width = {}
    for low, hi in ((1, 24), (25, 29), (30, 1000)):
        sample = [r for r in new if low <= int(r["width"]) <= hi]
        beds = [int(r[f"bedrooms_{suffix}"]) for r in sample for suffix in "abc"]
        by_width[f"{low}-{hi}" if hi < 1000 else "30+"] = dict(
            sorted(Counter(beds).items())
        )
    return {
        "shops": len(rows),
        "previous_flats": sum(int(r["v37_units"]) for r in rows),
        "current_flats": sum(int(r["v38_units"]) for r in rows),
        "changed_shop_plans": len(new),
        "unchanged_shop_plans": len(rows) - len(new),
        "remaining_two_flat_sites": sum(r["v38_units"] == "2" for r in rows),
        "exact_grade_masks": len({r["grade_mask"] for r in new}),
        "upper_partitions": len({r["upper_signature"] for r in new}),
        "programs": modes,
        "bedrooms_by_grade_bounding_width": by_width,
    }


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directory", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--held-out", type=int, nargs="+", default=[573114, 31122026])
    a = cli.parse_args()
    rows = []
    for path in sorted(a.directory.glob("seed-*.csv")):
        with path.open(encoding="utf-8-sig", newline="") as data:
            rows.extend(csv.DictReader(data))
    if not rows:
        raise ValueError("No site comparisons")
    keys = {(r["seed"], r["supply_x"], r["supply_y"]) for r in rows}
    if len(keys) != len(rows):
        raise ValueError("Repeated supply site in the paired census")
    seeds = {int(r["seed"]) for r in rows}
    if not set(a.held_out) < seeds:
        raise ValueError("Missing evaluation or development seeds")
    report = {
        "seeds": sorted(seeds),
        "held_out_seeds": sorted(a.held_out),
        "all": measure(rows),
        "development": measure([r for r in rows if int(r["seed"]) not in a.held_out]),
        "held_out": measure([r for r in rows if int(r["seed"]) in a.held_out]),
    }
    a.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf8")


if __name__ == "__main__":
    main()
