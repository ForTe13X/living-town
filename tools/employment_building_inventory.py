"""Measure industrial building groups and join their outlines to signed indoor floors.

Run against the private installed map with Shapely 2.1+. Emits aggregate JSON.
One unit is a map tile. Grouping describes proximity, not parcel ownership.
"""

import argparse
from collections import Counter, defaultdict
import hashlib
import json
from math import hypot
from pathlib import Path

from shapely import Point, STRtree, union_all

from building_inventory import CELL_TILES, read_buildings, row_mask
from developed_context_inventory import display_shapes, proximity_groups
from fringe_door_inventory import load_tile_properties, selected_stacks
from fringe_building_inventory import (
    MIN_DISPLAY_COVERAGE, MIN_GRADE_COVERAGE, indoor_records, positive_overlaps,
    strict_matches,
)
from frontage_inventory import outline_key, percentiles
from mixed_use_inventory import legacy_resolver

# Exact case-folded indoor tags narrow the broad Industrial display category.
# Selection requires one matching building in the group; companions remain.
WORKPLACE_TAGS = {"office", "breakroom", "warehouse", "mechanic", "metalshop", "factory"}


def measure_groups(groups):
    measurements = defaultdict(list)
    gaps = []
    for group in groups:
        footprint = union_all(group)
        rectangle = footprint.minimum_rotated_rectangle
        a, b, c = list(rectangle.exterior.coords)[:3]
        short, long = sorted((hypot(b[0] - a[0], b[1] - a[1]),
                              hypot(c[0] - b[0], c[1] - b[1])))
        measurements["short_span_tiles"].append(short)
        measurements["long_span_tiles"].append(long)
        measurements["outline_union_tiles2"].append(footprint.area)
        measurements["outline_share_of_rotated_rectangle"].append(footprint.area / rectangle.area)
        measurements["outlines_per_group"].append(len(group))
        for i, shape in enumerate(group):
            gaps.append(min(shape.distance(other) for j, other in enumerate(group) if i != j))
    return {
        "groups": len(groups),
        "outlines": sum(map(len, groups)),
        "group_weighted": {k: percentiles(v) for k, v in measurements.items()},
        "outline_weighted_nearest_outline_edge_gap_tiles": percentiles(gaps),
        "outlines_touching_or_overlapping_another": sum(gap == 0 for gap in gaps),
    }


def measure_interiors(matches, records):
    heights = Counter()
    ground_areas = []
    ground_rooms = []
    upper_rooms = []
    programs = Counter()
    exact_labels = Counter()
    building_labels = Counter()
    by_size = defaultdict(list)
    for _, record, _, _ in matches:
        _, ground, levels, rooms = records[record]
        above = sum(z >= 0 for z in levels)
        heights[above] += 1
        ground_areas.append(ground.area)
        ground_rooms.append(len(levels[0]))
        upper_rooms.extend(len(rooms_at_z) for z, rooms_at_z in levels.items() if z > 0)
        signature = tuple(sorted(Counter((z, name) for name, z, _ in rooms).items()))
        programs[signature] += 1
        exact_labels.update(name for name, _, _ in rooms)
        building_labels.update({name for name, _, _ in rooms})
        band = "up_to_80" if ground.area <= 80 else "81_to_400" if ground.area <= 400 else "over_400"
        by_size[band].append((len(levels[0]), above))
    return {
        "buildings": len(matches), "above_grade_occupied_storeys": dict(sorted(heights.items())),
        "grade_indoor_union_tiles2": percentiles(ground_areas),
        "grade_rooms_per_building": percentiles(ground_rooms),
        "rooms_per_occupied_upper_storey": percentiles(upper_rooms),
        "distinct_multisets_of_exact_room_label_and_signed_floor": len(programs),
        "most_common_multiset_count": max(programs.values(), default=0),
        "common_room_labels": [
            {"label": label, "buildings": count, "rooms": exact_labels[label]}
            for label, count in sorted(building_labels.items(), key=lambda pair: (-pair[1], pair[0]))[:20]
        ],
        "by_grade_indoor_area_tiles2": {
            key: {"records": len(values), "grade_rooms": percentiles([n for n, _ in values]),
                  "multiple_above_grade_storeys": sum(h > 1 for _, h in values)}
            for key, values in sorted(by_size.items())
        },
    }


def supported_cells(map_root, definitions, requested):
    coverage = Counter(requested_distinct_cells=len(requested))
    stacks = list(selected_stacks(map_root, requested, coverage))
    coverage["nonempty_stacks"] = len(stacks)
    install = definitions.resolve().parents[1]
    java = install / "jre64/bin/java.exe"
    resolver = legacy_resolver(install / "projectzomboid.jar", str(java) if java.is_file() else "java", "javac")
    aliases = resolver({name for _, sprites in stacks for name in sprites})
    properties = load_tile_properties(definitions)
    solid = set()
    for point, sprites in stacks:
        names = [aliases.get(name, name) for name in sprites]
        coverage["unresolved_nonempty_sprite_references"] += sum(bool(n) and n not in properties for n in names)
        if any(b"solidfloor" in properties.get(name, {}) for name in names):
            solid.add(point)
    return solid, dict(coverage)


def world_cells(cx, cy, z, rectangles):
    return {(cx * CELL_TILES + x, cy * CELL_TILES + y, z)
            for y, left, right in row_mask(rectangles) for x in range(left, right)}


def upper_support(map_root, definitions, matches, records):
    """Measure packed solidfloor flags within the union of labeled upper indoor cells."""
    by_floor = {}
    requested = set()
    for _, index, _, _ in matches:
        (cx, cy), ground, levels, _ = records[index]
        for z, rooms in levels.items():
            if z <= 0:
                continue
            cells = world_cells(cx, cy, z, (rect for room in rooms for rect in room))
            by_floor[index, z] = ground.area, cells
            requested.update(cells)
    solid, coverage = supported_cells(map_root, definitions, requested)
    groups = defaultdict(list)
    for (_, z), (grade_area, cells) in by_floor.items():
        groups["all_positive_levels"].append(cells)
        if z == 1:
            groups["first_upper_level"].append(cells)
            if grade_area > 400:
                groups["first_upper_grade_area_over_400"].append(cells)
    summaries = {}
    for key, floors in sorted(groups.items()):
        counts = [(len(c & solid), len(c)) for c in floors]
        ratios = [n / size for n, size in counts]
        summaries[key] = {
            "floor_records": len(floors), "labeled_cells": sum(size for _, size in counts),
            "labeled_cells_with_packed_solidfloor_flag": sum(n for n, _ in counts),
            "flag_share_per_floor": percentiles(ratios),
            "zero_flagged_cells": sum(n == 0 for n, _ in counts),
            "below_one_fifth_flagged": sum(n * 5 < size for n, size in counts),
            "at_least_four_fifths_flagged": sum(n * 5 >= size * 4 for n, size in counts),
        }
    return {"coverage": coverage, "summaries": summaries}


def probe_room(map_root, definitions, point, matches, records):
    """Follow the probe square's grade room label up a single matched building."""
    x, y = point
    marker = Point(x + 0.5, y + 0.5)
    at = [records[i] for _, i, _, _ in matches if records[i][1].covers(marker)]
    if len(at) != 1:
        raise ValueError("Probe requires one matched workplace-group building at grade")
    (cx, cy), _, _, _ = at[0]
    hits = []
    for record in read_buildings(map_root / f"{cx}_{cy}.lotheader"):
        for name, z, rectangles, _ in record:
            if name != "emptyoutside" and z == 0 and any(
                a <= x - cx * CELL_TILES < a + w and b <= y - cy * CELL_TILES < b + h
                for a, b, w, h in rectangles
            ):
                hits.append((record, name))
    if len(hits) != 1:
        raise ValueError("Probe has no unique grade room label")
    record, name = hits[0]
    floors = defaultdict(set)
    for label, z, rectangles, _ in record:
        if label == name:
            floors[z].update(world_cells(cx, cy, z, rectangles))
    solid, coverage = supported_cells(map_root, definitions, set.union(*floors.values()))
    return {"grade_probe": point, "room_label": name, "coverage": coverage,
            "signed_floors": {str(z): {"labeled_cells": len(cells), "solidfloor": len(cells & solid)}
                              for z, cells in sorted(floors.items())}}


def audit(root, tile_definitions=None, probe=None):
    display = (root / "worldmap.xml.bin").read_bytes()
    outlines = display_shapes(display)[0]["industrial_building"]
    groups = [group for group in proximity_groups(outlines, STRtree(outlines), 50) if len(group) >= 2]
    lookup = {outline_key(outline): i for i, outline in enumerate(outlines)}
    cells, records = indoor_records(root)
    overlaps = positive_overlaps(outlines, [r[1] for r in records])
    _, matches = strict_matches(overlaps, range(len(outlines)), MIN_DISPLAY_COVERAGE, MIN_GRADE_COVERAGE)
    workplace_outlines = {
        outline for outline, record, _, _ in matches
        if any(name in WORKPLACE_TAGS for name, _, _ in records[record][3])
    }
    sets = {
        "all_multi_outline_groups": groups,
        "exactly_three_outline_groups": [g for g in groups if len(g) == 3],
        "with_a_matched_workplace_label": [
            g for g in groups if any(lookup[outline_key(s)] in workplace_outlines for s in g)
        ],
    }
    result = {}
    for key, collection in sets.items():
        sample = [lookup[outline_key(shape)] for group in collection for shape in group]
        counts, matches = strict_matches(overlaps, sample, MIN_DISPLAY_COVERAGE, MIN_GRADE_COVERAGE)
        result[key] = {"geometry": measure_groups(collection), "indoor_join": counts,
                       "indoor_records": measure_interiors(matches, records)}
        if tile_definitions is not None and key == "with_a_matched_workplace_label":
            result[key]["packed_upper_floor_support"] = upper_support(root, tile_definitions, matches, records)
            if probe is not None:
                result[key]["probe"] = probe_room(root, tile_definitions, probe, matches, records)
    return {
        "display_sha256": hashlib.sha256(display).hexdigest(), "paired_header_cells": cells,
        "industrial_outlines_including_singletons": len(outlines),
        "method": {
            "group_distance_tiles": 50, "group_rule": "Transitive outline-to-outline Euclidean proximity",
            "span": "Minimum-area rotated rectangle around the union of distinct display outlines",
            "outline_share": "Union area divided by rectangle area. The rectangle is only a geometric descriptor.",
            "minimum_display_overlap": MIN_DISPLAY_COVERAGE, "minimum_ground_room_union_overlap": MIN_GRADE_COVERAGE,
            "matching": "Unique in both directions among all industrial outlines and all indoor grade unions before subgroup selection",
            "workplace_selection_tags": sorted(WORKPLACE_TAGS),
            "storeys": "Number of occupied indoor levels at z >= 0. Room labels and signed levels exclude emptyoutside.",
            "program": "Multiset of (signed level, case-folded room label) with counts. Adjacency and room size are not part of the signature.",
            "percentiles": "Inclusive p10, p50, p90. Empty objects indicate no observations.",
        }, "cohorts": result,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    parser.add_argument("--tile-definitions", type=Path, help="Check positive levels against the packed floor sprites")
    parser.add_argument("--probe", type=int, nargs=2, metavar=("X", "Y"),
                        help="Trace the grade room label at this workplace square through its signed floors")
    args = parser.parse_args()
    if args.probe and not args.tile_definitions:
        parser.error("--probe requires --tile-definitions")
    print(json.dumps(audit(args.map_directory, args.tile_definitions, args.probe), indent=2, sort_keys=True))
