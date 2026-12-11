"""Count distinct grade RoomDef partitions for an exact filled rectangular footprint."""

import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path

from building_inventory import (
    area,
    coverage_bounds,
    fingerprints,
    read_buildings,
    row_mask,
)
from building_program_reuse import classify


def rectangular_dimensions(rooms):
    mask = row_mask(rect for _, rectangles in rooms for rect in rectangles)
    left, top, right, bottom = coverage_bounds({0: mask})
    width, depth = right - left, bottom - top
    if area(mask) == width * depth:
        return tuple(sorted((width, depth)))
    return None


def measure(directory, dimensions):
    headers = sorted(directory.glob("*.lotheader"))
    if not headers:
        raise ValueError(f"No lot headers in {directory}")
    sizes = {tuple(sorted(pair)) for pair in dimensions}
    if any(min(pair) <= 0 for pair in sizes):
        raise ValueError("Both footprint dimensions must be positive")
    records = defaultdict(lambda: defaultdict(list))
    for header in headers:
        for building in read_buildings(header):
            floors = defaultdict(list)
            for label, level, rectangles, _ in building:
                if level >= 0 and label != "emptyoutside" and rectangles:
                    floors[level].append((label, rectangles))
            if 0 not in floors:
                continue
            grade = floors[0]
            shape = rectangular_dimensions(grade)
            if shape in sizes:
                _, partition, _ = fingerprints({0: grade})
                records[shape][classify(floors)].append((len(grade), partition))
    examples = {}
    for width, depth in sorted(sizes):
        cohorts = {}
        for name, rows in sorted(records[width, depth].items()):
            room_counts = Counter(n for n, _ in rows)
            shapes = defaultdict(set)
            for n, partition in rows:
                shapes[n].add(partition)
            cohorts[name] = {
                "records": len(rows),
                "distinct_partitions": sum(map(len, shapes.values())),
                "by_room_count": {
                    n: {"records": room_counts[n], "partitions": len(shapes[n])}
                    for n in sorted(shapes)
                },
            }
        examples[f"{width}x{depth}"] = cohorts
    return {
        "scope": "Full union of named grade indoor room tiles must fill the rectangle. "
        "Count unlabeled RoomDef masks after translation, quarter-turns and reflection. "
        "Cohorts use the nonnegative levels and priority of building_program_reuse.py.",
        "examples": examples,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    parser.add_argument(
        "--size",
        type=int,
        nargs=2,
        action="append",
        required=True,
        metavar=("WIDTH", "DEPTH"),
    )
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    result = json.dumps(measure(args.map_directory, args.size), indent=2)
    if args.output:
        args.output.write_text(result + "\n", encoding="utf8")
    else:
        print(result)
