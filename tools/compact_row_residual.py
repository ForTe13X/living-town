"""Measure vacant rectangles inside the former built envelopes of complete attached rows."""

import argparse
import csv
import json
from collections import Counter, defaultdict
from pathlib import Path


def records(path):
    with path.open(encoding="utf-8-sig", newline="") as handle:
        yield from csv.DictReader(handle)


def key(row):
    return tuple(int(row[k]) for k in ("seed", "settlement", "block_x", "block_y"))


def distribution(values):
    # Linear interpolation between sorted observations, including both endpoints.
    values = sorted(values)
    out = {}
    for p in (0, 10, 25, 50, 75, 90, 100):
        lo, frac = divmod((len(values) - 1) * p, 100)
        hi = min(lo + 1, len(values) - 1)
        out[f"p{p}"] = (values[lo] * (100 - frac) + values[hi] * frac) / 100
    return out


def free_rectangles(box, occupied):
    """For every consecutive set of y rows, emit every maximal common free x span."""
    x0, y0, x1, y1 = box
    row_masks = [sum(1 << (x - x0) for x in range(x0, x1) if (x, y) not in occupied)
                 for y in range(y0, y1)]
    for start, mask in enumerate(row_masks):
        for end in range(start, len(row_masks)):
            mask &= row_masks[end]
            if not mask:
                break
            spans = mask
            while spans:
                first = (spans & -spans).bit_length() - 1
                shifted = spans >> first
                width = (shifted ^ (shifted + 1)).bit_length() - 1
                yield x0 + first, y0 + start, width, end - start + 1
                spans &= ~(((1 << width) - 1) << first)


def measure(old_bays, compact):
    old = defaultdict(list)
    for b in records(old_bays):
        old[key(b)].append(b)
    homes = {int(h["id"]): h for h in records(compact / "homes.csv")}
    current = defaultdict(list)
    for h in homes.values():
        current[key(h)].append(h)
    if old.keys() != current.keys():
        raise ValueError("The sets of complete rows differ.")
    plates = defaultdict(set)
    for c in records(compact / "cells.csv"):
        plate = plates[int(c["id"]), int(c["level"])]
        point = (int(c["x"]), int(c["y"]))
        if point in plate:
            raise ValueError("Duplicate cell in a floor plan.")
        plate.add(point)
    results = []
    targets = [(36, 62), (20, 36)]
    for row, bays in sorted(old.items()):
        bays.sort(key=lambda b: int(b["min_x"]))
        x0, y0 = int(bays[0]["min_x"]), int(bays[0]["min_y"])
        x1, y1 = int(bays[-1]["max_x"]), int(bays[0]["max_y"])
        box = x0, y0, x1, y1
        area = (x1 - x0) * (y1 - y0)
        doors = {int(h["index"]): h for h in current[row]}
        if len(doors) != len(bays):
            raise ValueError(f"Unit count changed at {row}.")
        last_x = x0
        floors = [set(), set()]
        for b in bays:
            if (last_x, y0, y1) != (int(b["min_x"]), int(b["min_y"]), int(b["max_y"])):
                raise ValueError(f"Former bay bounds do not make a single rectangle at {row}.")
            last_x = int(b["max_x"])
            h = doors[int(b["index"])]
            if (b["door_x"], b["door_y"], b["grade_tiles"], b["upper_tiles"]) != (
                    h["old_front_x"], h["old_front_y"], h["old_grade_cells"], h["old_upper_cells"]):
                raise ValueError(f"Former floor counts or address differ at {row}.")
            for level in (0, 1):
                cells = plates[int(h["id"]), level]
                if not cells or floors[level] & cells:
                    raise ValueError(f"Missing or overlapping compact floor cells at {row}.")
                floors[level].update(cells)
        if any(sum(int(b[c]) for b in bays) != area for c in ("grade_tiles", "upper_tiles")):
            raise ValueError(f"Former rectangle disagrees with the sum of occupied floors at {row}.")
        occupied = floors[0] | floors[1]
        inside = sum(x0 <= x < x1 and y0 <= y < y1 for x, y in occupied)
        rectangles = list(free_rectangles(box, occupied))
        # Prefer the broader short side when two rectangles have equal area.
        best = max(rectangles, key=lambda r: (r[2]*r[3], min(r[2:]), r[2], -r[1], -r[0]),
                   default=(x0, y0, 0, 0))
        width, depth = best[2:]
        fits = {f"{w}x{d}": {
            "unrotated": any(r[2] >= w and r[3] >= d for r in rectangles),
            "rotated": any(r[2] >= d and r[3] >= w for r in rectangles),
        } for w, d in targets}
        results.append(dict(seed=row[0], settlement=row[1], block=list(row[2:]), homes=len(bays),
                            prior_envelope=box, prior_area=area,
                            occupied_inside=inside, occupied_outside=len(occupied)-inside,
                            upper_only_inside=sum(x0<=x<x1 and y0<=y<y1 for x,y in floors[1]-floors[0]),
                            free_area=area-inside, largest_free_origin=best[:2],
                            largest_free_width=width, largest_free_depth=depth,
                            largest_free_short=min(width, depth), largest_free_long=max(width, depth),
                            largest_free_area=width*depth,
                            largest_fittable_square_side=max((min(r[2:]) for r in rectangles), default=0),
                            target_fit=fits))
    summaries = {k: distribution([r[k] for r in results]) for k in
                 ("free_area", "largest_free_area", "largest_free_short", "largest_free_long",
                  "largest_free_width", "largest_free_depth", "largest_fittable_square_side")}
    maximum = summaries["largest_free_area"]["p100"]
    maximizers = [r for r in results if r["largest_free_area"] == maximum]
    fits = {}
    for w, d in targets:
        label = f"{w}x{d}"
        cases = [r["target_fit"][label] for r in results]
        fits[label] = {k: sum(c[k] for c in cases) for k in ("unrotated", "rotated")}
        fits[label]["either"] = sum(any(c.values()) for c in cases)
    return dict(
        scope="Unweighted population of complete sampled row envelopes. One metre per cell. "
              "All ground and upper cells including stair openings consume projected area. "
              "Former nominal rectangular envelope reconciles to the sum of each former floor. "
              "Rectangles are axis-aligned and contained inside a single former built envelope. "
              "Land ownership, access, setbacks and parcel or neighboring expansion are outside the measurement.",
        rows=len(results), homes=len(homes),
        total={k: sum(r[k] for r in results) for k in
               ("prior_area", "occupied_inside", "occupied_outside", "upper_only_inside", "free_area")},
        distributions=summaries, largest_area_dimensions_width_by_depth=dict(Counter(
            f"{r['largest_free_width']}x{r['largest_free_depth']}" for r in maximizers)),
        rectangle_fit_rows=fits, free_area_threshold_rows={
            str(area): sum(r["free_area"] >= area for r in results) for area in (684, 2028)},
        by_row=results)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("previous_bays", type=Path)
    parser.add_argument("compact_directory", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    report = measure(args.previous_bays, args.compact_directory)
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
