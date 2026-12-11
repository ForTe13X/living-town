"""Measure architectural variety in the exact regional studio_families census."""

import argparse
import csv
import json
from collections import Counter, defaultdict
from itertools import pairwise
from pathlib import Path


def summarize(path):
    groups = defaultdict(list)
    with path.open(encoding="utf-8-sig", newline="") as source:
        reader = csv.DictReader(source)
        private_keys = tuple(
            key
            for key in ("suite_divisions", "private_room_plan")
            if key in (reader.fieldnames or ())
        )
        if len(private_keys) == 1:
            raise ValueError("Incomplete private geometry columns in the census")
        for row in reader:
            data = {k: int(v) for k, v in row.items()}
            groups[data["seed"], data["door_x"], data["door_y"]].append(data)

    by_deck = defaultdict(list)
    adjacent = repeated_partitions = changed_furnishings = 0
    repeated_geometry = Counter()
    for floors in groups.values():
        floors.sort(key=lambda row: row["level"])
        capacity = floors[0]["units"]
        typical_count = (capacity - 10) // 14
        if [r["suites"] for r in floors] != [10, *([14] * typical_count), 0]:
            raise ValueError(f"Unexpected storey sequence in {floors[0]}")
        by_deck["grade"].append(floors[0])
        by_deck["ordinary"].extend(floors[1:-1])
        by_deck["headhouse"].append(floors[-1])
        for lower, upper in pairwise(floors[1:-1]):
            adjacent += 1
            for key in private_keys:
                repeated_geometry[key] += lower[key] == upper[key]
            repeated_partitions += lower["partition"] == upper["partition"]
            changed_furnishings += lower["furnishings"] != upper["furnishings"]

    metrics = {}
    for kind, rows in by_deck.items():
        metrics[kind] = {
            "storeys": len(rows),
            "distinct": {
                key: len({row[key] for row in rows})
                for key in ["shell", "partition", "furnishings", *private_keys]
            },
            "supported_range": [
                min(r["supported"] for r in rows),
                max(r["supported"] for r in rows),
            ],
            "private_range": [
                min(r["private"] for r in rows),
                max(r["private"] for r in rows),
            ],
        }
        if private_keys:
            most_common = {}
            for key in private_keys:
                per_site = {(r["seed"], r["door_x"], r["door_y"], r[key]) for r in rows}
                frequency = Counter(shape for _, _, _, shape in per_site)
                most_common[key] = max(frequency.values())
            metrics[kind]["sites_using_most_common"] = most_common

    result = {
        "seeds": sorted({key[0] for key in groups}),
        "sites": len(groups),
        "homes": sum(floors[0]["units"] for floors in groups.values()),
        "floors": metrics,
        "adjacent_ordinary_pairs": adjacent,
        "adjacent_pairs_with_equal_partitions": repeated_partitions,
        "adjacent_pairs_with_changed_furnishings": changed_furnishings,
    }
    if private_keys:
        result["adjacent_pairs_with_equal_private_geometry"] = dict(repeated_geometry)
    return result


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("census", type=Path)
    print(json.dumps(summarize(cli.parse_args().census), indent=2))
