"""Relate packed lodging access to mapped roads, vehicle-spawn zones and surrounding buildings."""

import argparse
import csv
import hashlib
import json
from collections import Counter, defaultdict
from pathlib import Path
from statistics import median

from attached_home_routes import read_edges
from developed_context_inventory import ROADS, parking_shapes, polygon
from fringe_building_inventory import indoor_records
from frontage_inventory import features, outline_key
from mixed_use_inventory import address_rooms, exterior_context, offset
from motel_access import (
    DIRECTIONS,
    GUEST_LABELS,
    lodging_records,
    measure_guest,
    room_ownership,
)
from shapely import Point, STRtree, box, union_all

RADII = (50, 150)


def context_geometry(root):
    roads = defaultdict(dict)
    for _, kind, rings, tags in features((root / "worldmap.xml.bin").read_bytes()):
        road = tags.get("highway")
        if road in ROADS and kind == "Polygon":
            shape = polygon(rings)
            if shape is not None:
                roads[road].setdefault(outline_key(shape), shape)
    zones, _ = parking_shapes((root / "objects.lua").read_bytes())
    return (
        {key: STRtree(list(shapes.values())) for key, shapes in sorted(roads.items())},
        STRtree(zones["other"]),
        {category: len(group) for category, group in sorted(zones.items())},
    )


def measure_lodging(install, root, selected, grade):
    owners, labels = address_rooms(selected)
    cells, indoor, ambiguous = room_ownership(owners, labels)
    wanted = set(owners)
    for point in owners:
        wanted.update(offset(point, dx, dy) for dx, dy in DIRECTIONS)
    tiles, coverage = read_edges(install, root, wanted)
    closed = tiles.wall | tiles.door

    def context(point):
        if point in indoor:
            return labels[indoor[point]]
        if point[2] == 0 and exterior_context(point, grade) is not None:
            return "outside-grade"
        if any(labels[r] == "emptyoutside" for r in owners.get(point, ())):
            return "emptyoutside-upper" if point[2] else "emptyoutside-grade"
        return "unlabeled-upper" if point[2] else "other-indoor-grade"

    # Furniture evidence is audited in motel_access. The door-cut geometry
    # returned by that reader is independent of the furniture arguments.
    empty_items = defaultdict(Counter)
    by_record = defaultdict(list)
    for room in sorted(cells):
        if labels[room] in GUEST_LABELS:
            guest = measure_guest(
                room,
                cells,
                indoor,
                labels,
                ambiguous,
                tiles,
                closed,
                set(),
                empty_items,
                context,
            )
            by_record[guest.record].append(guest)
    return by_record, dict(coverage)


def level_union(rooms, record, level):
    ox, oy, _ = record
    return union_all(
        [
            box(ox + x, oy + y, ox + x + w, oy + y + h)
            for room in rooms
            if room.level == level and room.label != "emptyoutside"
            for x, y, w, h in room.rectangles
        ]
    )


def nearest(shape, tree):
    if not len(tree.geometries):
        return None
    return float(shape.distance(tree.geometries[tree.nearest(shape)]))


def nearby(shape, tree, radius):
    return tree.query(shape, predicate="dwithin", distance=radius)


def distribution(values):
    if not values:
        return {}
    return {
        "min": round(min(values), 2),
        "median": round(median(values), 2),
        "max": round(max(values), 2),
    }


def access_program(paired):
    exterior = any(g.approach == "outside-grade" for g in paired)
    upper_exterior = any(g.approach == "emptyoutside-upper" for g in paired)
    hall = any(g.approach in {"hall", "hallway"} for g in paired)
    segments = []
    if exterior:
        segments.append("grade_exterior")
    if upper_exterior:
        segments.append("upper_outdoor")
    if hall:
        segments.append("indoor_hall")
    return "+".join(segments) if segments else "no_verified_pairs"


def record_context(key, rooms, guests, grade, roads, parking):
    levels = sorted({r.level for r in rooms if r.label != "emptyoutside"})
    plane = 0 if 0 in levels else levels[0]
    footprint = level_union(rooms, key, plane)
    paired = [g for g in guests if g.entry]
    distances = {name: nearest(footprint, tree) for name, tree in roads.items()}
    shortest = min(d for d in distances.values() if d is not None)
    nearest_classes = [
        name for name, d in distances.items() if abs(d - shortest) < 1e-7
    ]

    # A tower portion can have a separate header record or multiple display
    # outlines. Remove any positive-area overlap, including its own ground.
    neighbors = {}
    for r in RADII:
        candidates = nearby(footprint, grade, r)
        neighbors[r] = sum(
            footprint.intersection(grade.geometries[i]).area == 0 for i in candidates
        )
    approaches = []
    for g in paired:
        if g.approach == "outside-grade":
            x, y, _ = g.entry[1]
            center = Point(x + 0.5, y + 0.5)
            approaches.append(min(nearest(center, tree) for tree in roads.values()))
    return {
        "access_program": access_program(paired),
        "footprint_level": plane,
        "footprint_area": round(float(footprint.area), 2),
        "guest_labels": len(guests),
        "guest_label_levels": dict(sorted(Counter(g.level for g in guests).items())),
        "verified_pairs": len(paired),
        "verified_approaches": dict(
            sorted(Counter(g.approach for g in paired).items())
        ),
        "verified_pairs_at_levels": dict(
            sorted(Counter(g.level for g in paired).items())
        ),
        "grade_labels": dict(
            sorted(
                Counter(
                    r.label for r in rooms if r.level == 0 and r.label != "emptyoutside"
                ).items()
            )
        ),
        "nearest_road_classes": nearest_classes,
        "nearest_road_tiles": round(shortest, 3),
        "nearest_polygon_by_road_class_tiles": {
            k: round(v, 3) for k, v in distances.items()
        },
        "nearest_parking_zone_tiles": round(nearest(footprint, parking), 3)
        if len(parking.geometries)
        else None,
        "vehicle_spawn_zones_within": {
            r: len(nearby(footprint, parking, r)) for r in RADII
        },
        "surrounding_other_indoor_grade_records_within": neighbors,
        "verified_grade_guest_approach_to_road_tiles": distribution(approaches),
    }


def summarize(records):
    def total_dicts(field):
        counts = Counter()
        for row in records:
            counts.update(row[field])
        return dict(sorted(counts.items()))

    return {
        "records": len(records),
        "guest_labels": sum(r["guest_labels"] for r in records),
        "verified_pairs": sum(r["verified_pairs"] for r in records),
        "verified_approaches": total_dicts("verified_approaches"),
        "verified_pairs_at_levels": total_dicts("verified_pairs_at_levels"),
        "nearest_road_classes_including_ties": dict(
            sorted(
                Counter("|".join(r["nearest_road_classes"]) for r in records).items()
            )
        ),
        "nearest_road_tiles": distribution([r["nearest_road_tiles"] for r in records]),
        "nearest_parking_zone_tiles": distribution(
            [
                r["nearest_parking_zone_tiles"]
                for r in records
                if r["nearest_parking_zone_tiles"] is not None
            ]
        ),
        "surrounding_other_indoor_grade_records_within": {
            radius: distribution(
                [
                    r["surrounding_other_indoor_grade_records_within"][radius]
                    for r in records
                ]
            )
            for radius in RADII
        },
        "vehicle_spawn_zones_within": {
            radius: distribution(
                [r["vehicle_spawn_zones_within"][radius] for r in records]
            )
            for radius in RADII
        },
    }


def generated_sites(path):
    with path.open(newline="", encoding="utf-8-sig") as source:
        rows = list(csv.DictReader(source))
    identities = {(r["seed"], r["entrance_x"], r["entrance_y"]) for r in rows}
    if len(identities) != len(rows):
        raise ValueError("Duplicate motel address in generated site catalogue")
    programs = defaultdict(list)
    for row in rows:
        if row.get("context"):
            programs[row["context"]].append(row)
    by_context = {
        context: {
            "sites": len(group),
            "ground_exterior_guest_bays": sum(
                int(r["front_bays"]) + int(r["rear_bays"]) for r in group
            ),
            "ordinary_entrances_within_150_tiles_of_reception": distribution(
                [
                    int(r["ordinary_entrances_150m"])
                    for r in group
                    if r.get("ordinary_entrances_150m")
                ]
            ),
        }
        for context, group in sorted(programs.items())
    }
    return {
        "by_siting_context": by_context,
        "manifest_sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
        "worlds": len({r["seed"] for r in rows}),
        "sites": len(rows),
        "ground_exterior_guest_bays": sum(
            int(r["front_bays"]) + int(r["rear_bays"]) for r in rows
        ),
        "regional_link_class": dict(sorted(Counter(r["class"] for r in rows).items())),
        "settlement_tier": dict(sorted(Counter(r["tier"] for r in rows).items())),
        "method": "v29 lodging programme has only grade exterior guest bays. The catalogue supplies regional link classes and both row capacities.",
    }


def audit(installation, map_name):
    root = installation / "media/maps" / map_name
    headers, total, selected = lodging_records(root)
    grade_shapes = [r[1] for r in indoor_records(root)[1]]
    grade = STRtree(grade_shapes)
    roads, parking, zone_counts = context_geometry(root)
    if not roads:
        raise ValueError("No mapped primary, secondary or tertiary road polygons")
    groups, coverage = measure_lodging(installation, root, selected, grade)
    report = []
    for number, (key, (rooms, _, _)) in enumerate(sorted(selected.items()), 1):
        row = record_context(key, rooms, groups[key], grade, roads, parking)
        report.append({"record_number": number, **row})
    by_program = defaultdict(list)
    for r in report:
        by_program[r["access_program"]].append(r)
    return {
        "map": map_name,
        "headers": headers,
        "building_records_scanned": total,
        "grade_records_indexed": len(grade_shapes),
        "unique_road_polygons_by_display_class": {
            k: len(v.geometries) for k, v in roads.items()
        },
        "vehicle_spawn_rectangle_counts": zone_counts,
        "packed_coverage": coverage,
        "all_lodging": summarize(report),
        "by_verified_access_program": {
            k: summarize(v) for k, v in sorted(by_program.items())
        },
        "upper_hall_guest_program_over_nonguest_grade": summarize(
            [
                row
                for row in report
                if row["access_program"] == "indoor_hall"
                and row["footprint_level"] == 0
                and 0 not in row["guest_label_levels"]
            ]
        ),
        "site_context_source_sha256": {
            name: hashlib.sha256((root / name).read_bytes()).hexdigest()
            for name in ("worldmap.xml.bin", "objects.lua")
        },
        "records": report,
        "method": (
            "Exact nonnegative-storey motelroom/motelroomoccupied labels select building records. "
            "Single-entry guest/bath classification reuses motel_access. The distance origin is the union of indoor grade rooms "
            "of the whole record, or its lowest indoor floor projected horizontally if grade is absent. Distances are Euclidean "
            "edge-to-edge game tiles to deduplicated worldmap.xml.bin primary/secondary/tertiary highway polygons. "
            "Grade exterior guest approaches additionally use the center of each outside threshold square. "
            "Nearby ParkingStall counts index authored ordinary grade vehicle-spawn rectangles from objects.lua, "
            "excluding traffic-jam and junkyard zones. A rectangle is not a car count or a paved surface. "
            "Neighbors are complete grade building records within 50 or 150 tiles of the footprint, ignoring every overlapping "
            "ground polygon but retaining touching buildings. These figures measure physical proximity; entrances, vehicle routes, "
            "administrative district boundaries and guest occupancy are separate questions."
        ),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("installation", type=Path)
    parser.add_argument("--map", default="Muldraugh, KY")
    parser.add_argument("--generated-sites", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    result = audit(args.installation.resolve(), args.map)
    if args.generated_sites:
        result["generated_v29_comparison"] = generated_sites(args.generated_sites)
    payload = json.dumps(result, indent=2) + "\n"
    if args.output:
        args.output.write_text(payload, encoding="utf-8")
    else:
        print(payload, end="")
