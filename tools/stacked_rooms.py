"""Measure vertical room alignment in the installed map and compare with legal translations.

Each translated room retains its orientation and exact footprint and must fit completely
inside the upper plate. The baseline ignores the other upper rooms, access and structure.
Only aggregate results are written. Requires the building survey's Shapely environment.
"""

import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path

from building_inventory import read_buildings
from building_program_reuse import classify

USES = {
    "bathroom": "bathroom",
    "kitchen": "kitchen",
    "bedroom": "sleeping",
    "kidsbedroom": "sleeping",
}


def raster(rectangles, left):
    rows = {}
    for x, y, width, height in rectangles:
        mask = ((1 << width) - 1) << (x - left)
        for row in range(y, y + height):
            rows[row] = rows.get(row, 0) | mask
    return rows


def normalized(rows):
    left = min((row & -row).bit_length() - 1 for row in rows.values())
    top = min(rows)
    return (left, top), tuple(sorted((y - top, row >> left) for y, row in rows.items()))


def placement_counts(upper, lower_use, shape):
    """Count supported translations, any lower-use overlap, and complete lower-use overlap."""
    offsets = []
    for dy, mask in shape:
        while mask:
            bit = mask & -mask
            offsets.append((bit.bit_length() - 1, dy))
            mask ^= bit
    total = any_overlap = full_overlap = 0
    for top in upper:
        fit = -1
        touches = 0
        covered = -1
        for dx, dy in offsets:
            fit &= upper.get(top + dy, 0) >> dx
            if not fit:
                break
            lower = lower_use.get(top + dy, 0) >> dx
            touches |= lower
            covered &= lower
        total += fit.bit_count()
        any_overlap += (fit & touches).bit_count()
        full_overlap += (fit & covered).bit_count()
    return total, any_overlap, full_overlap


def inspect_pair(rooms_below, rooms_above, cohort, stats):
    left = min(x for _, rects in rooms_below + rooms_above for x, _, _, _ in rects)
    upper = raster((rect for _, rects in rooms_above for rect in rects), left)
    lower = {
        use: raster(
            (
                rect
                for name, rects in rooms_below
                if USES.get(name) == use
                for rect in rects
            ),
            left,
        )
        for use in set(USES.values())
    }
    cache = {}
    for name, rectangles in rooms_above:
        if name not in USES:
            continue
        use = USES[name]
        room = raster(rectangles, left)
        _, shape = normalized(room)
        observed = sum(
            (mask & lower[use].get(y, 0)).bit_count() for y, mask in room.items()
        )
        size = sum(mask.bit_count() for mask in room.values())
        if (use, shape) not in cache:
            cache[use, shape] = (
                placement_counts(upper, lower[use], shape) if lower[use] else (1, 0, 0)
            )
        fits, any_count, full_count = cache[use, shape]
        if not fits:
            raise ValueError("The authored room failed its own upper-plate fit")
        for group in ("all", cohort):
            row = stats[group, use]
            row["rooms"] += 1
            row["rooms_with_use_somewhere_below"] += int(bool(lower[use]))
            row["any_overlap"] += int(observed > 0)
            row["complete_overlap"] += int(observed == size)
            row["expected_any_rooms_under_uniform_placement"] += any_count / fits
            row["expected_complete_rooms_under_uniform_placement"] += full_count / fits
            row["cells"] += size
            row["cells_over_same_use"] += observed


def survey(root):
    headers = sorted(root.glob("*.lotheader"))
    if not headers:
        raise ValueError(f"No map headers at {root}")
    stats = defaultdict(Counter)
    total = transitions = buildings = 0
    for header in headers:
        for building in read_buildings(header):
            total += 1
            floors = defaultdict(list)
            for label, level, rects, _ in building:
                if level >= 0 and label != "emptyoutside" and rects:
                    floors[level].append((label, rects))
            if 0 not in floors:
                continue
            cohort = classify(floors)
            pairs = [(z - 1, z) for z in sorted(floors) if z - 1 in floors]
            buildings += bool(pairs)
            transitions += len(pairs)
            for below, above in pairs:
                inspect_pair(floors[below], floors[above], cohort, stats)
    result = defaultdict(dict)
    for (cohort, use), tally in sorted(stats.items()):
        result[cohort][use] = {
            key: round(v, 4) if isinstance(v, float) else v for key, v in tally.items()
        }
    return {
        "headers": len(headers),
        "building_records": total,
        "records_with_adjacent_floors": buildings,
        "adjacent_floor_pairs": transitions,
        "room_classes": USES,
        "by_cohort": result,
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("map_directory", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    args.output.write_text(
        json.dumps(survey(args.map_directory), indent=2) + "\n", encoding="utf-8"
    )
