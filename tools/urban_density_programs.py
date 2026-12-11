"""Condition building and storey programs on street-face footprint density."""

import argparse
from collections import Counter, defaultdict
import csv
from functools import cache
from hashlib import sha256
import json
from pathlib import Path

from shapely import STRtree, box, union_all

from building_inventory import fingerprints, frequency_summary
from urban_block_inventory import (
    MIN_DISPLAY_COVERAGE, MIN_GRADE_COVERAGE, ROADS, SCREEN, SERVICE,
    attach_buildings, block_summary, display_inventory, enclosed_faces,
    indoor_records, passes_screen, percentiles, positive_overlaps, strict_matches,
)

BANDS = ("under_10_pct", "10_to_under_25_pct", "25_pct_or_more")
BEDROOMS = {"bedroom", "kidsbedroom"}


def band(percentage):
    if percentage < 10:
        return BANDS[0]
    return BANDS[1] if percentage < 25 else BANDS[2]


def program_counts(programs):
    """Summarize matched instances and room counts, with explicit upper denominators."""
    return {
        "buildings": len(programs),
        "buildings_with_labeled_pos_level": sum(upper > 0 for _, upper in programs),
        "positive_labeled_levels_per_building": dict(sorted(Counter(upper for _, upper in programs).items())),
        "grade_rooms_per_building": percentiles([rooms for rooms, _ in programs]),
        "grade_room_count_frequency": dict(sorted(Counter(rooms for rooms, _ in programs).items())),
        "grade_rooms_without_positive_levels": {
            "buildings": sum(upper == 0 for _, upper in programs),
            "distribution": percentiles([rooms for rooms, upper in programs if upper == 0]),
        },
        "grade_rooms_with_positive_levels": {
            "buildings": sum(upper > 0 for _, upper in programs),
            "distribution": percentiles([rooms for rooms, upper in programs if upper > 0]),
        },
    }


def patterns(record):
    levels = record[2]

    def masks(rooms_by_level):
        return fingerprints({z: [("", room) for room in rooms] for z, rooms in rooms_by_level.items()})

    grade_shell, grade_partition, _ = masks({0: levels[0]})
    upper = {z: rooms for z, rooms in levels.items() if z > 0}
    return {
        "grade_room_union_shell": grade_shell,
        "unlabeled_grade_room_partition": grade_partition,
        "positive_level_union_stack": masks(upper)[0] if upper else None,
    }


def summarize_reference(blocks, labels, matches, records, get_patterns):
    members = {i for _, _, buildings, _ in blocks for i in buildings}
    residential = {i for i in members if "Residential" in labels[i]}
    joined = {i: records[matches[i]] for i in members if i in matches}
    residential_only = {i for i in residential & joined.keys() if labels[i] == {"Residential"}}
    with_bedroom = {i for i in residential_only
                    if any(name in BEDROOMS for name, _, _ in joined[i][3])}
    programs = {i: (len(record[2][0]), sum(z > 0 for z in record[2])) for i, record in joined.items()}
    geometry = block_summary(blocks, labels)
    report = {
        "faces": len(blocks),
        "face_area_tiles2": geometry["face_area_tiles2"],
        "coverage_pct_per_face": geometry["coverage_pct_per_face"],
        "buildings_per_face": geometry["attributed_outlines_per_face"],
        "buildings_per_face_frequency": dict(sorted(Counter(len(m) for _, _, m, _ in blocks).items())),
        "outlines": len(members),
        "residential_outlines": len(residential),
        "with_residential_face": geometry["face_mixtures"].get("with_residential", 0),
        "with_service_face": geometry["face_mixtures"].get("with_service", 0),
        "with_residential_and_service_face": geometry["face_mixtures"].get("with_residential_and_service", 0),
        "with_residential_and_service_on_distinct_outlines_face": sum(
            any("Residential" in labels[i] and any(j != i and labels[j] & SERVICE for j in group)
                for i in group) for _, _, group, _ in blocks
        ),
        "faces_with_any_joined_building": sum(bool(joined.keys() & set(group)) for _, _, group, _ in blocks),
        "faces_with_any_joined_upper_building": sum(
            any(i in programs and programs[i][1] > 0 for i in group) for _, _, group, _ in blocks
        ),
        "join": {
            "matched_outlines": len(joined),
            "unmatched_outlines": len(members) - len(joined),
            "matched_residential_outlines_before_bedroom_filter": len(residential & joined.keys()),
            "matched_residential_only_outlines_before_bedroom_filter": len(residential_only),
        },
        "all_matched_programs": program_counts(list(programs.values())),
        "residential_bedroom_matched_programs": program_counts([programs[i] for i in with_bedroom]),
    }
    if get_patterns is not None:
        profiles = {"all_matched": joined.keys(), "residential_bedroom_matched": with_bedroom}
        report["fingerprints"] = {}
        for name, cohort in profiles.items():
            counts = defaultdict(Counter)
            for i in cohort:
                signatures = get_patterns(matches[i])
                for kind, signature in signatures.items():
                    if signature is not None:
                        counts[kind][signature] += 1
                counts["observed_joint_grade_and_upper"][tuple(signatures.values())] += 1
            report["fingerprints"][name] = {
                kind: {"instances": sum(counter.values()), **frequency_summary(counter)}
                for kind, counter in sorted(counts.items())
            }
    return report


def reference(root, include_fingerprints):
    data = (root / "worldmap.xml.bin").read_bytes()
    outlines, labels, roads, _ = display_inventory(data)
    polygon_union = union_all([shape for tag in sorted(ROADS) for shape in roads[tag].values()])
    faces = [face for face in enclosed_faces(polygon_union) if passes_screen(face, SCREEN)]
    blocks = attach_buildings(faces, polygon_union, outlines, STRtree(outlines))
    members = {i for _, _, buildings, _ in blocks for i in buildings}
    headers, records = indoor_records(root)
    # Uniqueness in each direction uses the complete display inventory. Outlines
    # from other faces and all display uses can invalidate a candidate match.
    overlaps = positive_overlaps(outlines, [r[1] for r in records])
    join_counts, pairs = strict_matches(overlaps, sorted(members), MIN_DISPLAY_COVERAGE, MIN_GRADE_COVERAGE)
    matches = {i: j for i, j, _, _ in pairs}

    @cache
    def get_patterns(index):
        return patterns(records[index])

    by_band = {key: [] for key in BANDS}
    for block in blocks:
        _, net, _, covered = block
        by_band[band(100 * covered / net.area)].append(block)
    return {
        "display_sha256": sha256(data).hexdigest(),
        "standard_screen_faces": len(blocks),
        "all_display_outlines_for_bilateral_match": len(outlines),
        "all_grade_records_for_bilateral_match": len(records),
        "header_cells": headers,
        "cohort_join_outcomes": join_counts,
        "bands": {
            key: summarize_reference(group, labels, matches, records, get_patterns if include_fingerprints else None)
            for key, group in by_band.items()
        },
    }


def grade_regions(cells):
    # Generated labeled regions are tile components, with door/wall/opening
    # cells leaving a gap between rooms. Source rooms are header records.
    remaining = {p for p, kind in cells.items() if kind not in {"Door", "Wall", "Opening"}}
    rooms = 0
    while remaining:
        stack = [remaining.pop()]
        rooms += 1
        kind = cells[stack[0]]
        while stack:
            x, y = stack.pop()
            for near in ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)):
                if near in remaining and cells[near] == kind:
                    remaining.remove(near)
                    stack.append(near)
    return rooms


def generated_plates(paths):
    result = []
    for path in paths:
        sites = defaultdict(lambda: (set(), {}, defaultdict(lambda: defaultdict(dict))))
        with path.open(encoding="utf-8-sig", newline="") as source:
            for row in csv.DictReader(source):
                seed, settlement = int(row["seed"]), int(row["settlement"])
                point = int(row["x"]), int(row["y"])
                roads, entries, buildings = sites[seed, settlement]
                layer, kind = row["layer"], row["kind"]
                if layer == "site" and kind == "Street":
                    roads.add(point)
                elif layer == "entry":
                    entries[point] = kind
                elif layer not in {"site", "access"}:
                    entry = int(row["entry_x"]), int(row["entry_y"])
                    buildings[entry][int(layer)][point] = kind
        for (seed, settlement), (roads, entries, buildings) in sorted(sites.items()):
            road_union = union_all([box(x, y, x + 1, y + 1) for x, y in roads])
            shapes = [union_all([box(x, y, x + 1, y + 1) for x, y in floors[0]]) for floors in buildings.values()]
            programs = [(grade_regions(floors[0]), sum(z > 0 for z in floors)) for floors in buildings.values()]
            labels = [entries[entry] for entry in buildings]
            blocks = attach_buildings(enclosed_faces(road_union), road_union, shapes, STRtree(shapes))
            rows = []
            for _, area, members, footprint in blocks:
                coverage = 100 * footprint / area.area
                homes = [i for i in members if labels[i] == "Home"]
                rows.append({
                    "non_road_area_m2": area.area, "footprint_pct": round(coverage, 4), "density_band": band(coverage),
                    "buildings": len(members), "homes": len(homes), "services": sum(labels[i] == "Service" for i in members),
                    "all_programs": program_counts([programs[i] for i in members]),
                    "home_programs": program_counts([programs[i] for i in homes]),
                })
            result.append({"seed": seed, "settlement": settlement, "enclosed_faces": rows})
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    parser.add_argument("--generated-plate", type=Path, action="append", default=[])
    parser.add_argument("--fingerprints", action="store_true")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    report = {
        "method": {
            "coverage": "Clipped footprint union / non-road face area; bands are fixed. Empty faces retained.",
            "mixture": "Display Residential and any service tag, with a separate test for distinct outlines.",
            "joined_room_programs": "Nonempty authored header rooms other than emptyoutside. Residential-only means the unique outline carries just the Residential tag, with bedroom or kidsbedroom on any level.",
            "upper": "Positive labeled levels in headers; they do not by themselves identify supported tiles.",
            "fingerprints": "Optional indoor grade union, grade partition, and positive-level union stack under translation and XY rotation/reflection. Upper stacks use their own origin and ignore grade-relative position. Observed joint counts count only triples that actually co-occur in one building, including no upper. Marginal geometry counts cannot be summed into a plan catalogue or multiplied into valid combinations.",
            "generated_plate": "Witness only. Road raster enclosed faces include sidewalks; grade programs count same-role cardinal components. Neither generated room counts nor witness prevalence are interchangeable with authored room metadata.",
        },
        "reference": reference(args.map_directory, args.fingerprints),
        "generated_plate_witnesses": generated_plates(args.generated_plate),
    }
    encoded = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.output:
        args.output.write_text(encoded, encoding="utf-8")
    else:
        print(encoded, end="")


if __name__ == "__main__":
    main()
