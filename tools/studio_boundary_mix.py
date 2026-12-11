"""Compare the lengths of party, common, exterior and interior walls by actual suite ownership."""

import argparse
import json
from collections import Counter, defaultdict
from itertools import chain
from pathlib import Path
from statistics import median

from studio_plan_audit import adjacent, load


def use_of_edge(a, b, owners):
    if a not in owners or b not in owners:
        return "plan_perimeter"
    left, right = owners[a], owners[b]
    if left is None and right is None:
        return "within_common_or_other"
    if left is None or right is None:
        return "private_to_common_or_other"
    if left == right:
        return "within_one_apartment"
    return "between_apartments"


def long_hall_runs(hall):
    # Count uninterrupted straight hall runs of eight or more labeled cells.
    # Adjacent parallel runs remain separate, so a two-wide corridor contributes two.
    axes = []
    for dx, dy in ((1, 0), (0, 1)):
        counts = Counter()
        for x, y in hall:
            if (x - dx, y - dy) in hall:
                continue
            length = 1
            while (x + length * dx, y + length * dy) in hall:
                length += 1
            if length >= 8:
                counts[length] += 1
        axes.append(dict(sorted(counts.items())))
    return {
        "labeled_cells": len(hall),
        "straight_x_runs": axes[0],
        "straight_y_runs": axes[1],
    }


def measure(owners, barriers, doors, hall):
    suites = defaultdict(set)
    for point, owner in owners.items():
        if owner is not None:
            suites[owner].add(point)
    aspects, perimeters = [], []
    for cells in suites.values():
        xs, ys = zip(*cells, strict=True)
        width, depth = max(xs) - min(xs) + 1, max(ys) - min(ys) + 1
        aspects.append(max(width, depth) / min(width, depth))
        perimeters.append(sum(q not in cells for p in cells for q in adjacent(p)))
    return {
        "non_door_barriers": Counter(use_of_edge(a, b, owners) for a, b in barriers),
        "ordinary_doors": Counter(use_of_edge(a, b, owners) for a, b in doors),
        "suites": len(suites),
        "median_suite_bounding_aspect": round(median(aspects), 3) if aspects else None,
        "median_suite_perimeter": median(perimeters) if perimeters else None,
        "hall": long_hall_runs(hall),
    }


def from_install(record):
    all_rooms = defaultdict(dict)
    halls = defaultdict(set)
    for key, label in record["room_by_point"].items():
        x, y, z = map(int, key.split(","))
        all_rooms[z][x, y] = None
        if label == "hall":
            halls[z].add((x, y))
    out = {}
    for z, owners in sorted(all_rooms.items()):
        for suite in record["suites"][str(z)]:
            token = tuple(suite["threshold"][1][:2])
            for x, y, level in chain.from_iterable(suite["rooms"].values()):
                if level != z or (x, y) not in owners or owners[x, y] is not None:
                    raise ValueError("Private room membership is ambiguous")
                owners[x, y] = token
        barriers, doors = (
            [
                (tuple(a[:2]), tuple(b[:2]))
                for a, b in record[k]
                if a[2] == z and b[2] == z
            ]
            for k in ("barriers", "doors")
        )
        out[z] = measure(owners, barriers, doors, halls[z])
    return out


def from_generated(directory):
    site, floors, edges, _ = load(directory)
    out = {}
    for z, floor in sorted(floors.items()):
        owners = {p: cell["owner"] for p, cell in floor.items()}
        barriers, doors = [], []
        for edge, (role, _) in edges[z].items():
            if role == "Door":
                doors.append(edge)
            elif role in {"Wall", "Window"}:
                barriers.append(edge)
            else:
                raise ValueError(f"Unknown edge role {role}")
        hall = {p for p, cell in floor.items() if cell["kind"] == "Circulation"}
        out[z] = measure(owners, barriers, doors, hall)
    return {"site": site, "floors": out}


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("private_walk_data", type=Path)
    cli.add_argument("floor_exports", type=Path, nargs="+")
    args = cli.parse_args()
    installed = json.loads(args.private_walk_data.read_bytes())
    print(
        json.dumps(
            {
                "definition": "Each measured blocking edge is counted once. Perimeter means one side "
                "has no labeled plan cell. Suite aspect is the long/short bounding-box dimension, "
                "and suite perimeter is counted on four-neighbour cell edges, including door edges.",
                "installed": {k: from_install(v) for k, v in installed.items()},
                "generated": [from_generated(path) for path in args.floor_exports],
            },
            indent=2,
        )
    )
