"""Match sparse display-map residences to indoor room metadata. Requires Shapely 2.1+."""

import argparse
import hashlib
import json
from collections import Counter, defaultdict
from pathlib import Path

from shapely import Polygon, STRtree, box, get_parts, make_valid, union_all
from shapely.affinity import translate

from building_inventory import (
    CELL_TILES, area, coverage_bounds, fingerprints, frequency_summary, read_buildings, row_mask,
)
from frontage_inventory import features, outline_key, percentiles

MIN_DISPLAY_COVERAGE = 0.65
MIN_GRADE_COVERAGE = 0.90


def display_residences(data):
    outlines = {}
    for _, kind, rings, tags in features(data):
        if tags.get("building") != "Residential" or kind != "Polygon":
            continue
        if not rings or any(len(ring) < 3 for ring in rings):
            continue
        shape = Polygon(rings[0], rings[1:])
        if not shape.is_valid:
            shape = union_all([part for part in get_parts(make_valid(shape))
                               if part.geom_type in ("Polygon", "MultiPolygon") and part.area > 0])
        if shape.area > 0:
            outlines.setdefault(outline_key(shape), shape)
    return list(outlines.values())


def indoor_records(map_root):
    headers = sorted(map_root.glob("*.lotheader"))
    packs = {path.stem.removeprefix("world_") for path in map_root.glob("world_*.lotpack")}
    if not headers or {path.stem for path in headers} != packs:
        raise ValueError("Expected matched lotheader and lotpack cell stems")
    records = []
    for path in headers:
        cx, cy = map(int, path.stem.split("_"))
        ox, oy = cx * CELL_TILES, cy * CELL_TILES
        for building in read_buildings(path):
            levels = defaultdict(list)
            labeled_rooms = []
            for name, z, rectangles, _ in building:
                if name != "emptyoutside" and rectangles:
                    levels[z].append(rectangles)
                    labeled_rooms.append((name, z, area(row_mask(rectangles))))
            if 0 not in levels:
                continue
            ground = union_all([box(ox + x, oy + y, ox + x + w, oy + y + h)
                                for room in levels[0] for x, y, w, h in room])
            records.append(((cx, cy), ground, levels, labeled_rooms))
    return len(headers), records


def positive_overlaps(displays, grounds):
    index = STRtree(grounds)
    overlaps = []
    for outline in displays:
        options = []
        for candidate in index.query(outline, predicate="intersects"):
            ground = grounds[candidate]
            shared = outline.intersection(ground).area
            if shared > 0:
                options.append((candidate, shared / outline.area, shared / ground.area))
        overlaps.append(options)
    return overlaps


def strict_matches(overlaps, sample, min_outline, min_ground):
    """Require a unique qualifying pair in both directions before restricting to the sample."""
    eligible = [[pair for pair in options if pair[1] >= min_outline and pair[2] >= min_ground]
                for options in overlaps]
    reverse_counts = Counter(candidate for options in eligible for candidate, _, _ in options)
    counts = Counter(matched=0, ambiguous=0, below_threshold=0, no_positive_overlap=0)
    matches = []
    for house in sample:
        options = eligible[house]
        if not overlaps[house]:
            counts["no_positive_overlap"] += 1
        elif not options:
            counts["below_threshold"] += 1
        elif len(options) != 1 or reverse_counts[options[0][0]] != 1:
            counts["ambiguous"] += 1
        else:
            counts["matched"] += 1
            matches.append((house, *options[0]))
    return dict(counts), matches


def nonrectangular_room(rectangles):
    mask = row_mask(rectangles)
    left, top, right, bottom = coverage_bounds({0: mask})
    return area(mask) != (right - left) * (bottom - top)


def summarize(matches, displays, records):
    above_grade = Counter()
    signed = Counter()
    rooms = []
    ground_rooms = []
    indoor_coverages = []
    display_coverages = []
    display_areas = []
    grade_areas = []
    shape_counts = Counter(
        nonrectangular_display_outline=0, nonrectangular_ground_room_union=0,
        with_nonrectangular_room=0, nonrectangular_rooms=0, identical_display_and_grade_union=0,
    )
    for house, record, display_coverage, indoor_coverage in matches:
        _, ground, levels, _ = records[record]
        occupied = sorted(levels)
        signed[",".join(map(str, occupied))] += 1
        above_grade[sum(z >= 0 for z in occupied)] += 1
        all_rooms = [room for level in levels.values() for room in level]
        ground_rooms.append(len(levels[0]))
        rooms.append(len(all_rooms))
        irregular = sum(nonrectangular_room(room) for room in all_rooms)
        shape_counts["nonrectangular_rooms"] += irregular
        shape_counts["with_nonrectangular_room"] += irregular > 0
        outline = displays[house]
        display_areas.append(outline.area)
        grade_areas.append(ground.area)
        shape_counts["nonrectangular_display_outline"] += not outline.equals(outline.envelope)
        shape_counts["nonrectangular_ground_room_union"] += not ground.equals(ground.envelope)
        shape_counts["identical_display_and_grade_union"] += outline.equals(ground)
        indoor_coverages.append(indoor_coverage)
        display_coverages.append(display_coverage)
    return {
        "buildings": len(matches),
        "above_grade_indoor_levels": dict(sorted(above_grade.items())),
        "signed_indoor_level_sets": dict(sorted(signed.items())),
        "indoor_room_records": sum(rooms),
        "indoor_rooms_per_building": percentiles(rooms),
        "grade_rooms_per_building": percentiles(ground_rooms),
        "display_outline_area_tiles": percentiles(display_areas),
        "grade_room_union_area_tiles": percentiles(grade_areas),
        "shapes": dict(shape_counts),
        "display_area_fraction_covered": percentiles(display_coverages),
        "grade_area_fraction_covered": percentiles(indoor_coverages),
    }


def partitions_by_level(matches, records):
    """Normalize each floor's unlabeled room unions without treating doorways as known."""
    by_level = defaultdict(Counter)
    for _, record, _, _ in matches:
        for z, rooms in records[record][2].items():
            _, partition, _ = fingerprints({0: [("", room) for room in rooms]})
            by_level[z][partition] += 1
    return {str(z): frequency_summary(counts) for z, counts in sorted(by_level.items())}


def residential_programs(matches, displays, records):
    """Count explicit room labels; a display use alone cannot identify a household."""
    singleton_labels = Counter()
    all_three = defaultdict(list)
    sleeping_only = Counter()
    for pair in matches:
        _, index, _, _ = pair
        _, _, levels, labeled_rooms = records[index]
        labels = Counter(name for name, _, _ in labeled_rooms)
        if labels.total() == 1:
            singleton_labels.update(labels)
        if not (labels.keys() & {"bedroom", "kidsbedroom"}):
            continue
        count = sum(z >= 0 for z in levels)
        band = str(count) if count < 3 else "3_or_more"
        sleeping_only[band] += 1
        if "bathroom" in labels and "kitchen" in labels:
            all_three[band].append(pair)
    strata = {}
    for band, group in sorted(all_three.items()):
        summary = summarize(group, displays, records)
        areas_by_label = defaultdict(list)
        for _, index, _, _ in group:
            for name, _, indoor_area in records[index][3]:
                if name in {"bedroom", "kidsbedroom", "bathroom", "kitchen", "livingroom", "hall"}:
                    areas_by_label[name].append(indoor_area)
        summary["room_area_tiles_by_exact_label"] = {
            name: {"rooms": len(areas), "area": percentiles(areas)}
            for name, areas in sorted(areas_by_label.items())
        }
        strata[band] = summary
    return {
        "only_room_label_in_single_room_buildings": dict(singleton_labels.most_common()),
        "buildings_with_bedroom_or_kidsbedroom": dict(sorted(sleeping_only.items())),
        "with_sleeping_kitchen_bathroom_labels": strata,
    }


def audit(map_root):
    data = (map_root / "worldmap.xml.bin").read_bytes()
    displays = display_residences(data)
    centroids = [house.centroid for house in displays]
    nearest = STRtree(centroids)
    sample = [index for index, center in enumerate(centroids)
              if len(nearest.query(center, predicate="dwithin", distance=100)) <= 3]
    header_count, records = indoor_records(map_root)
    overlaps = positive_overlaps(displays, [record[1] for record in records])
    counts, matches = strict_matches(overlaps, sample, MIN_DISPLAY_COVERAGE, MIN_GRADE_COVERAGE)
    # Contrasting with the display XML's legacy grid checks the header world origin.
    delta = 300 - CELL_TILES
    wrong_grid = [translate(grade, xoff=cx * delta, yoff=cy * delta)
                  for (cx, cy), grade, _, _ in records]
    wrong_counts, _ = strict_matches(positive_overlaps(displays, wrong_grid), sample,
                                     MIN_DISPLAY_COVERAGE, MIN_GRADE_COVERAGE)
    by_height = defaultdict(list)
    for match in matches:
        above_grade = sum(z >= 0 for z in records[match[1]][2])
        band = str(above_grade) if above_grade < 3 else "3_or_more"
        by_height[band].append(match)
    sensitivity = []
    for display_min, grade_min in [(0.55, 0.85), (0.60, 0.90), (0.70, 0.95), (0.75, 0.95)]:
        alternative_counts, alternative = strict_matches(overlaps, sample, display_min, grade_min)
        level_counts = Counter(sum(z >= 0 for z in records[index][2]) for _, index, _, _ in alternative)
        sensitivity.append({"min_display_fraction": display_min, "min_grade_fraction": grade_min,
                            "match_counts": alternative_counts,
                            "above_grade_indoor_levels": dict(sorted(level_counts.items()))})
    return {
        "display_sha256": hashlib.sha256(data).hexdigest(),
        "display_residences": len(displays),
        "sparse_display_residences": len(sample),
        "matched_header_cells": header_count,
        "indoor_definitions_with_grade": len(records),
        "min_display_fraction": MIN_DISPLAY_COVERAGE,
        "min_grade_fraction": MIN_GRADE_COVERAGE,
        "match_counts": counts,
        "matched_building_summary": summarize(matches, displays, records),
        "matched_by_above_grade_indoor_level_count": {
            band: summarize(group, displays, records) for band, group in sorted(by_height.items())
        },
        "doorless_partition_frequencies_by_signed_level": partitions_by_level(matches, records),
        "residential_programs": residential_programs(matches, displays, records),
        "coordinate_sanity": {"actual_header_cell_side": CELL_TILES,
                              "counterfactual_300_tile_header_grid": wrong_counts},
        "overlap_threshold_sensitivity": sensitivity,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    args = parser.parse_args()
    print(json.dumps(audit(args.map_directory), indent=2))
