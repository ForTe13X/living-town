"""Measure repeated domestic rooms and ordinary street-level doors and stairs in the installed map."""

import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path

from shapely import STRtree

from building_inventory import CELL_TILES, coverage_bounds, read_buildings, row_mask
from fringe_building_inventory import indoor_records
from mixed_use_inventory import (
    Room, address_rooms, exterior_context, legacy_resolver, measure_stairs, scan_layers,
)


def domestic_programs(root):
    headers = sorted(root.glob("*.lotheader"))
    selected = {}
    totals = Counter()
    kitchens = Counter()
    for path in headers:
        ox, oy = (int(c) * CELL_TILES for c in path.stem.split("_"))
        for index, record in enumerate(read_buildings(path, normalize_names=False)):
            totals["building_records"] += 1
            rooms = [Room(name, z, rects) for name, z, rects, _ in record if name != "emptyoutside" and rects]
            if not rooms:
                continue
            totals["records_with_indoor_geometry"] += 1
            totals["records_with_exact_bedroom"] += any(r.label == "bedroom" for r in rooms)
            totals["records_with_casefolded_bedroom"] += any(r.label.casefold() == "bedroom" for r in rooms)
            by_level = defaultdict(Counter)
            above = Counter()
            for r in rooms:
                if r.level >= 0:
                    by_level[r.level][r.label] += 1
                    above[r.label] += 1
            if 0 not in by_level or not {"bedroom", "bathroom", "kitchen"} <= above.keys():
                continue
            totals["grade_records_with_all_three_labels_on_nonnegative_storeys"] += 1
            count = above["kitchen"]
            kitchens[count] += 1
            if count >= 2:
                same_level = max(min(n["bedroom"], n["kitchen"], n["bathroom"]) for n in by_level.values())
                selected[ox, oy, index] = rooms, count, same_level
    return selected, len(headers), totals, kitchens


def distributions(homes, flights, exterior, direct_links):
    metrics = defaultdict(Counter)
    six_by_extent = defaultdict(Counter)
    for address, (rooms, kitchens, same_level) in homes.items():
        by_level = defaultdict(Counter)
        for room in rooms:
            if room.level >= 0:
                by_level[room.level][room.label] += 1
        grade_flights = [f for f in flights.get(address, ()) if f[0] == 0 and f[4]]
        lower_rooms = {f[1] for f in grade_flights if f[1] is not None}
        upper_rooms = {f[3] for f in grade_flights}
        entrance_rooms = set(exterior[address])
        connected = {lower for lower in lower_rooms if lower in entrance_rooms
                     or any(room in entrance_rooms for room in direct_links[lower])}
        metrics["kitchen_rooms"][kitchens] += 1
        metrics["max_same_storey_triples_of_room_counts"][same_level] += 1
        metrics["grade_kitchens"][by_level[0]["kitchen"]] += 1
        metrics["grade_bedrooms"][by_level[0]["bedroom"]] += 1
        metrics["first_upper_bedrooms"][by_level[1]["bedroom"]] += 1
        metrics["grade_exterior_ordinary_doors"][sum(exterior[address].values())] += 1
        metrics["distinct_rooms_with_exterior_grade_doors"][len(entrance_rooms)] += 1
        metrics["grade_complete_stairs_to_supported_landing"][len(grade_flights)] += 1
        metrics["distinct_labeled_grade_stair_approach_rooms"][len(lower_rooms)] += 1
        metrics["distinct_first_upper_landing_rooms"][len(upper_rooms)] += 1
        metrics["distinct_grade_stair_rooms_with_own_exterior_door"][len(lower_rooms & entrance_rooms)] += 1
        metrics["distinct_stair_approach_rooms_with_exterior_door_in_same_or_one_linked_room"][len(connected)] += 1
        if kitchens == 6:
            matches = (by_level[0]["kitchen"] == 6 and sum(exterior[address].values()) == 12
                       and len(grade_flights) == len(lower_rooms & entrance_rooms) == len(upper_rooms) == 6)
            metrics["six_kitchens_at_grade_twelve_exits_six_direct_stairs_to_distinct_upper_rooms"][int(matches)] += 1
            grade = row_mask(rect for room in rooms if room.level == 0 for rect in room.rectangles)
            x0, y0, x1, y1 = coverage_bounds({0: grade})
            short, long = sorted((x1-x0, y1-y0))
            counts = six_by_extent[f"{short}x{long}"]
            counts["records"] += 1
            counts["matching_entrances_and_stairs"] += int(matches)
    result = {metric: dict(sorted(values.items())) for metric, values in metrics.items()}
    if six_by_extent:
        result["six_kitchen_entrances_and_stairs_by_grade_extent"] = dict(sorted(six_by_extent.items()))
    return result


def audit(install, map_name):
    root = install / "media" / "maps" / map_name
    homes, header_count, totals, kitchens = domestic_programs(root)
    _, records = indoor_records(root)
    grades = STRtree([record[1] for record in records])
    owners, labels = address_rooms(homes)
    java = install / "jre64/bin/java.exe"
    resolve = legacy_resolver(install / "projectzomboid.jar", str(java) if java.is_file() else "java", "javac")
    coverage, edges, solid, steps = scan_layers(root, install / "media/tile_definitions", owners, resolve)
    flights, stair_checks = measure_stairs(steps, solid, owners, labels, grades)
    exterior = defaultdict(Counter)
    direct_links = defaultdict(set)
    for at, across, a, b in edges:
        if at[2] != 0:
            continue
        if a is not None and b is not None:
            if a != b and a[0] == b[0]:
                direct_links[a].add(b)
                direct_links[b].add(a)
        else:
            room, outside = (a, across) if a is not None else (b, at)
            if exterior_context(outside, grades) is not None:
                exterior[room[0]][room] += 1
    groups = {
        "two_kitchens": [2], "three_to_five_kitchens": range(3, 6),
        "six_kitchens": [6], "seven_to_nineteen_kitchens": range(7, 20),
        "twenty_or_more_kitchens": [n for n in kitchens if n >= 20],
    }
    return {
        "map": map_name, "headers": header_count, "census": totals,
        "kitchens_per_selected_domestic_record": dict(sorted(kitchens.items())),
        "multi_kitchen_records_scanned": len(homes), "tile_coverage": coverage,
        "stair_diagnostics": stair_checks, "groups": {
            name: distributions({k: v for k, v in homes.items() if v[1] in counts},
                                flights, exterior, direct_links)
            for name, counts in groups.items()
        },
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("installation", type=Path)
    parser.add_argument("--map", default="Muldraugh, KY")
    args = parser.parse_args()
    print(json.dumps(audit(args.installation.resolve(), args.map), indent=2))
