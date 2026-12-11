"""Measure street enclosures in the acquired Muldraugh display map.

Requires Shapely 2.1 or later. Distances and areas use tile units. A face is a
bounded polygonal component in the complement of a union of tagged road
surfaces. No centerline buffering, gap closure or inferred connectivity is used.
"""

import argparse
from collections import Counter, defaultdict
from hashlib import sha256
import json
from math import pi
from pathlib import Path

from shapely import Point, Polygon, STRtree, get_parts, union_all

from developed_context_inventory import ROADS, polygon
from employment_building_inventory import upper_support
from frontage_inventory import features, outline_key, percentiles
from fringe_building_inventory import (
    MIN_DISPLAY_COVERAGE, MIN_GRADE_COVERAGE, indoor_records, positive_overlaps,
    strict_matches,
)

SERVICE = {
    "CommunityServices", "Hospitality", "Medical",
    "RestaurantsAndEntertainment", "RetailAndCommercial",
}
ROAD_CLASS_CASES = {
    "primary": {"primary"},
    "primary_secondary": {"primary", "secondary"},
    "classified_vehicle_roads": ROADS,
    "classified_roads_with_trail": ROADS | {"trail"},
}
SCREEN = (1200, 100_000, 0.24, 0.70)
TIGHT_SCREEN = (2500, 40_000, 0.35, 0.80)
MIN_BUILDING_SHARE = 0.90


def display_inventory(data):
    buildings = {}
    roads = defaultdict(dict)
    geometry_counts = defaultdict(Counter)
    for _, kind, rings, tags in features(data):
        road = tags.get("highway")
        use = tags.get("building")
        if road is not None:
            geometry_counts[road][kind] += 1
        if kind != "Polygon" or (road is None and use is None):
            continue
        shape = polygon(rings)
        if shape is None:
            continue
        key = outline_key(shape)
        if road is not None:
            roads[road].setdefault(key, shape)
        if use is not None:
            buildings.setdefault(key, (shape, set()))[1].add(use)
    outlines, labels = zip(*buildings.values())
    return list(outlines), labels, roads, geometry_counts


def enclosed_faces(road_union):
    rings = [
        Polygon(ring)
        for part in get_parts(road_union)
        if part.geom_type == "Polygon"
        for ring in part.interiors
    ]
    # An enclosed island may itself carry a road loop. Pool ring interiors and
    # remove the full road union once so nested faces stay disjoint.
    enclosed = union_all(rings).difference(road_union)
    faces = [
        part for part in get_parts(enclosed)
        if part.geom_type == "Polygon" and part.area > 0
    ]
    return sorted(faces, key=lambda face: (*face.bounds, face.area))


def dimensions(shape):
    return (
        shape.area,
        4 * pi * shape.area / shape.length ** 2,
        shape.area / shape.convex_hull.area,
    )


def passes_screen(geometry, screen):
    area, compactness, solidity = dimensions(geometry)
    minimum, maximum, min_compactness, min_solidity = screen
    return minimum <= area <= maximum and compactness >= min_compactness and solidity >= min_solidity


def attach_buildings(faces, vehicle_union, outlines, index):
    attached = set()
    blocks = []
    for face in faces:
        net = face.difference(vehicle_union)
        if net.area <= 0:
            continue
        members = []
        pieces = []
        for i in index.query(net, predicate="intersects"):
            outline = outlines[i]
            clip = outline.intersection(net)
            if clip.area <= 0:
                continue
            pieces.append(clip)
            if clip.area >= MIN_BUILDING_SHARE * outline.area:
                if i in attached:
                    raise ValueError("A building was attributed to more than one disjoint block")
                members.append(int(i))
                attached.add(int(i))
        blocks.append((face, net, tuple(sorted(members)), union_all(pieces).area))
    return blocks


def block_summary(blocks, labels):
    mixtures = Counter()
    once = Counter()
    areas, compactness, solidity, cover, counts = [], [], [], [], []
    for face, net, members, covered in blocks:
        uses = {label for member in members for label in labels[member]}
        residential = "Residential" in uses
        service = bool(uses & SERVICE)
        mixtures["with_residential"] += residential
        mixtures["with_service"] += service
        mixtures["with_residential_and_service"] += residential and service
        mixtures["with_residential_only_labels"] += uses == {"Residential"}
        mixtures["with_service_only_labels"] += bool(uses) and uses <= SERVICE
        mixtures["with_industrial"] += "Industrial" in uses
        mixtures["with_unspecified_building_label"] += "yes" in uses
        mixtures["with_zero_attributed_outlines"] += len(members) == 0
        mixtures["with_two_or_more_attributed_outlines"] += len(members) >= 2
        once.update(label for member in members for label in labels[member])
        area, pp, hull = dimensions(face)
        areas.append(area)
        compactness.append(pp)
        solidity.append(hull)
        cover.append(100 * covered / net.area)
        counts.append(len(members))
    net_area = sum(net.area for _, net, _, _ in blocks)
    footprint = sum(covered for _, _, _, covered in blocks)
    return {
        "selected_faces": len(blocks),
        "total_face_tiles2": round(sum(areas), 3),
        "non_vehicle_road_face_tiles2": round(net_area, 3),
        "other_vehicle_road_area_inside_faces_tiles2": round(sum(areas) - net_area, 3),
        "face_area_tiles2": percentiles(areas),
        "polsby_popper": percentiles(compactness),
        "area_to_convex_hull": percentiles(solidity),
        "attributed_outlines_per_face": percentiles(counts),
        "attributed_outline_count": sum(counts),
        "attributed_outlines_by_display_label": dict(once),
        "face_mixtures": dict(mixtures),
        "clipped_footprint_union_tiles2": round(footprint, 3),
        "coverage_pct_per_face": percentiles(cover),
        "coverage_pct_over_all_non_road_area": round(100 * footprint / net_area, 4) if net_area else None,
    }


def indoor_summary(blocks, matches, records):
    counts = Counter()
    grade_area, upper_area, storeys_by_face, in_face = [], [], [], []
    for _, _, members, _ in blocks:
        found = []
        for i in members:
            if i not in matches:
                continue
            _, ground, levels, _ = records[matches[i]]
            positive = sum(z > 0 for z in levels)
            counts[positive] += 1
            found.append(positive)
            grade_area.append(ground.area)
            # Per-level union keeps same-floor overlapping room labels from
            # counting the same ground projection twice.
            upper_area.append(sum(
                union_all([Polygon.from_bounds(x, y, x + w, y + h)
                           for room in rooms for x, y, w, h in room]).area
                for z, rooms in levels.items()
                if z > 0
            ))
        in_face.append(len(found))
        if found:
            storeys_by_face.append(max(found))
    return {
        "strict_matched_buildings": len(grade_area),
        "buildings_by_labeled_positive_level_count": dict(sorted(counts.items())),
        "faces_with_at_least_one_strict_match": len(storeys_by_face),
        "faces_with_at_least_one_labeled_upper_level": sum(n > 0 for n in storeys_by_face),
        "matched_buildings_per_face": percentiles(in_face),
        "matched_grade_union_total_tiles2": round(sum(grade_area), 3),
        "matched_grade_union_per_building_tiles2": percentiles(grade_area),
        "summed_positive_level_union_total_tiles2": round(sum(upper_area), 3),
        "summed_positive_level_union_per_building_with_upper_tiles2": percentiles([a for a in upper_area if a]),
    }


def locate(faces, points, vehicle_union, outlines, index, labels):
    observations = []
    for x, y in points:
        point = Point(x + 0.5, y + 0.5)
        face_id = next((i for i, face in enumerate(faces) if face.covers(point)), None)
        observation = {"square_center": [point.x, point.y], "face_index": face_id}
        if face_id is not None:
            face = faces[face_id]
            observation.update({
                "passes_standard": passes_screen(face, SCREEN),
                "passes_tighter": passes_screen(face, TIGHT_SCREEN),
                "perimeter_tiles": round(face.length, 3),
                "internal_island_count": len(face.interiors),
                "face_summary": block_summary(
                    attach_buildings([face], vehicle_union, outlines, index), labels,
                ),
            })
        observations.append(observation)
    return observations


def audit(root, definitions=None, points=()):
    display_data = (root / "worldmap.xml.bin").read_bytes()
    outlines, labels, roads, geometry_counts = display_inventory(display_data)
    index = STRtree(outlines)
    vehicle_union = union_all([shape for tag in sorted(ROADS) for shape in roads[tag].values()])
    result = {}
    all_samples = set()
    for name, tags in ROAD_CLASS_CASES.items():
        roads_in_case = {key: value for tag in sorted(tags) for key, value in roads[tag].items()}
        road_union = union_all(list(roads_in_case.values()))
        faces = enclosed_faces(road_union)
        screens = {}
        for label, screen in [("standard", SCREEN), ("tighter", TIGHT_SCREEN)]:
            accepted = [face for face in faces if passes_screen(face, screen)]
            blocks = attach_buildings(accepted, vehicle_union, outlines, index)
            screens[label] = blocks
            all_samples.update(i for _, _, members, _ in blocks for i in members)
        result[name] = (tags, road_union.area, len(roads_in_case), faces, screens)
    headers, records = indoor_records(root)
    overlaps = positive_overlaps(outlines, [r[1] for r in records])
    _, eligible = strict_matches(overlaps, sorted(all_samples), MIN_DISPLAY_COVERAGE, MIN_GRADE_COVERAGE)
    matches = {i: j for i, j, _, _ in eligible}
    cases = {}
    for name, (tags, road_area, road_count, faces, screens) in result.items():
        cases[name] = {
            "highway_polygon_tags": sorted(tags),
            "unique_positive_road_polygons": road_count,
            "selected_road_union_tiles2": round(road_area, 3),
            "all_exact_enclosed_faces": len(faces),
            "all_enclosed_area_tiles2": round(sum(face.area for face in faces), 3),
            "all_face_area_tiles2": percentiles([face.area for face in faces]),
            "screens": {},
        }
        for label, blocks in screens.items():
            sample = sorted({i for _, _, members, _ in blocks for i in members})
            coverage, _ = strict_matches(overlaps, sample, MIN_DISPLAY_COVERAGE, MIN_GRADE_COVERAGE)
            screen_summary = block_summary(blocks, labels)
            screen_summary["indoor_join_denominator"] = coverage
            screen_summary["indoor"] = indoor_summary(blocks, matches, records)
            cases[name]["screens"][label] = screen_summary
    if definitions is not None:
        blocks = result["classified_vehicle_roads"][4]["standard"]
        sample = {i for _, _, members, _ in blocks for i in members}
        cases["classified_vehicle_roads"]["screens"]["standard"]["packed_upper_floor_support"] = upper_support(
            root, definitions, [row for row in eligible if row[0] in sample], records,
        )
    road_counts = {tag: len(geometries) for tag, geometries in sorted(roads.items())}
    report = {
        "display_map_sha256": sha256(display_data).hexdigest(),
        "method": {
            "face": "Disjoint bounded faces of the selected tagged road surface union. Polygon seams are unioned. LineString roads and unmapped links leave gaps.",
            "screens": {
                label: dict(zip(("minimum_area_tiles2", "maximum_area_tiles2", "minimum_polsby_popper", "minimum_area_to_hull"), screen))
                for label, screen in [("standard", SCREEN), ("tighter", TIGHT_SCREEN)]
            },
            "non_road_area": "Excludes all primary, secondary and tertiary polygon area, including roads inside a boundary case that uses fewer classes. Trail polygons extend boundaries only in the trail case.",
            "occupancy": "Map outline counts use at least 90 percent of each unique outline inside one non-road face. Coverage unions all positive clipped outlines, including edge fragments. Empty blocks remain in all face denominators.",
            "services": sorted(SERVICE),
            "floors": "A unique bilateral display/header overlap match uses at least 65 percent of the outline and 90 percent of the grade room union. Signed nonempty room labels represent intended indoor areas. Optional packed solidfloor flags test material support on upper labeled cells.",
        },
        "source_frame": {
            "building_outlines": len(outlines),
            "paired_header_cells": headers,
            "ground_building_records_in_headers": len(records),
            "highway_feature_types": {tag: dict(types) for tag, types in sorted(geometry_counts.items())},
            "unique_road_polygons_by_tag": road_counts,
        },
        "road_class_cases": cases,
    }
    if points:
        faces = result["classified_vehicle_roads"][3]
        report["classified_road_face_probes"] = locate(faces, points, vehicle_union, outlines, index, labels)
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    parser.add_argument("--tile-definitions", type=Path, help="Audit packed upper-floor support in the standard classified-road cohort")
    parser.add_argument("--probe", type=int, nargs=2, action="append", default=[], metavar=("X", "Y"),
                        help="Locate the center of this square in the classified-road face dataset")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    encoded = json.dumps(audit(args.map_directory, args.tile_definitions, args.probe), indent=2, sort_keys=True) + "\n"
    if args.output:
        args.output.write_text(encoded, encoding="utf-8")
    else:
        print(encoded, end="")
