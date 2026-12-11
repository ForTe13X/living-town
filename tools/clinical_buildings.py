"""Measure clinical room programs and same-storey boundary contacts in installed lot headers."""

import argparse
import json
from collections import Counter
from pathlib import Path
from statistics import median

from building_inventory import read_buildings


def measure(building, address):
    rooms = [
        (name, z, rects)
        for name, z, rects, _ in building
        if rects and name not in {"emptyoutside", "empty"}
    ]
    labels = Counter(n for n, _, _ in rooms)
    if labels["hospitalroom"] >= 8 and (
        labels["hospitalstorage"] or labels["hospitalhallway"]
    ):
        group = "departmental"
    elif (
        0 < len(rooms) <= 30
        and not labels["hospitalroom"]
        and any(name in {"medclinic", "clinic"} and z == 0 for name, z, _ in rooms)
        and len({z for _, z, _ in rooms if z >= 0}) <= 2
    ):
        group = "small_clinical_candidate"
    else:
        return None
    grid = {}
    areas = {}
    for i, (name, z, rects) in enumerate(rooms):
        points = {
            (x + dx, y + dy)
            for x, y, w, h in rects
            for dx in range(w)
            for dy in range(h)
        }
        areas.setdefault(name, []).append(len(points))
        for x, y in points:
            grid.setdefault((x, y, z), set()).add(i)
    contacts = set()
    for (x, y, z), here in grid.items():
        for q in [(x + 1, y, z), (x, y + 1, z)]:
            for a in here:
                for b in grid.get(q, ()):
                    if a != b:
                        contacts.add(tuple(sorted((a, b))))
    pairs = Counter(" / ".join(sorted((rooms[i][0], rooms[j][0]))) for i, j in contacts)
    levels = sorted({z for _, z, _ in rooms})
    return {
        "record": address,
        "group": group,
        "levels": levels,
        "grade_area": sum(z == 0 for x, y, z in grid),
        "rooms": len(rooms),
        "labels": dict(labels),
        "room_areas": areas,
        "contact_pairs": dict(pairs),
    }


def run(root):
    sites = []
    headers = sorted(root.glob("*.lotheader"))
    records = 0
    for file in headers:
        for idx, building in enumerate(read_buildings(file)):
            records += 1
            site = measure(building, [file.stem, idx])
            if site:
                sites.append(site)
    result = {}
    for group in sorted({s["group"] for s in sites}):
        subset = [s for s in sites if s["group"] == group]
        pairs = Counter()
        sizes = {}
        for s in subset:
            pairs.update(s["contact_pairs"])
            for name, vals in s["room_areas"].items():
                sizes.setdefault(name, []).extend(vals)
        result[group] = {
            "records": len(subset),
            "median_grade_area": median(s["grade_area"] for s in subset),
            "median_rooms": median(s["rooms"] for s in subset),
            "above_grade_storeys": [
                len([z for z in s["levels"] if z >= 0]) for s in subset
            ],
            "room_area_medians": {k: median(v) for k, v in sizes.items()},
            "adjacent_room_pairs": dict(pairs.most_common()),
        }
    return {
        "headers": len(headers),
        "records": records,
        "groups": result,
        "sites": sites,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    if not args.map.is_dir():
        parser.error("provide an installed map directory")
    result = run(args.map)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(
        json.dumps(result, indent=2, sort_keys=True) + "\n", encoding="utf8"
    )
    for group, stats in result["groups"].items():
        print(
            group, stats["records"], stats["median_grade_area"], stats["median_rooms"]
        )
