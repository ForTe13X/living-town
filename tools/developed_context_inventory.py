"""Audit authored non-housing context in the installed B42 Muldraugh map.

Display polygons identify building outlines, mapped roads, and railway
surfaces. ParkingStall rectangles describe authored vehicle-spawn zones.
Neither represents a complete land-cover or parcel inventory. Nearness is
Euclidean geometry between outlines. All outputs are aggregates in tile units.

The base-map metazone loader routes ParkingStall to IsoMetaGrid.registerVehiclesZone.
That method creates a VehicleZone, which IsoChunk's vehicle placement queries.
WorldGen annotations and RoomTone tags do not supply a developed parcel class.
"""

import argparse
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path
import re

from shapely import Polygon, STRtree, box, get_parts, make_valid, union_all

from building_inventory import CELL_TILES
from frontage_inventory import features, outline_key, percentiles

ROADS = {"primary", "secondary", "tertiary"}
PARKING = re.compile(r'^\s*\{\s*name = "([^"]*)", type = "ParkingStall",')
BOUND = re.compile(r'\b(x|y|z|width|height) = (-?\d+)')
RADII = (50, 150)


def polygon(rings):
    if not rings or any(len(ring) < 3 for ring in rings):
        return None
    shape = Polygon(rings[0], rings[1:])
    if not shape.is_valid:
        shape = union_all([part for part in get_parts(make_valid(shape))
                           if part.geom_type in ("Polygon", "MultiPolygon") and part.area > 0])
    return shape if shape.area > 0 else None


def display_shapes(data):
    shapes = defaultdict(dict)
    counts = Counter()
    tags_seen = Counter()
    tones = Counter()
    for _, kind, rings, tags in features(data):
        tags_seen.update(tags.keys())
        if "RoomTone" in tags:
            tones[tags["RoomTone"]] += 1
        classes = []
        if "building" in tags:
            classes.append("any_building")
        if tags.get("building") == "Industrial":
            classes.append("industrial_building")
        if tags.get("building") == "CommunityServices":
            classes.append("community_services_building")
        if tags.get("highway") in ROADS:
            classes.append("classified_public_road")
        if tags.get("railway") == "*":
            classes.append("railway")
        if not classes:
            continue
        shape = polygon(rings) if kind == "Polygon" else None
        for category in classes:
            counts[category] += 1
            if shape is not None:
                shapes[category].setdefault(outline_key(shape), shape)
    return {key: list(items.values()) for key, items in shapes.items()}, counts, tags_seen, tones


def parking_shapes(data):
    records = defaultdict(list)
    counts = Counter()
    for line in data.decode("utf-8").splitlines():
        match = PARKING.match(line)
        if match is None:
            continue
        name = match[1].casefold()
        # Traffic-jam spawn zones are a separate vehicle-story context.
        category = "junkyard" if name == "junkyard" else "trafficjam" if "trafficjam" in name else "other"
        counts[category, "all_levels"] += 1
        values = {key: int(value) for key, value in BOUND.findall(line)}
        if values.keys() != {"x", "y", "z", "width", "height"} or 'geometry = ' in line:
            raise ValueError("Expected rectangular ParkingStall record")
        if min(values["width"], values["height"]) <= 0:
            raise ValueError("Nonpositive ParkingStall geometry")
        if values["z"] != 0:
            continue
        x, y = values["x"], values["y"]
        records[category].append(box(x, y, x + values["width"], y + values["height"]))
    return records, counts


def proximity_groups(shapes, search, distance):
    parent = list(range(len(shapes)))

    def find(index):
        while parent[index] != index:
            parent[index] = parent[parent[index]]
            index = parent[index]
        return index

    left, right = search.query(shapes, predicate="dwithin", distance=distance)
    for a, b in zip(left, right):
        if a < b:
            parent[find(int(a))] = find(int(b))
    groups = defaultdict(list)
    for index, shape in enumerate(shapes):
        groups[find(index)].append(shape)
    return list(groups.values())


def footprint_context(industrial, rail, roads, parking, buildings):
    industry = union_all(industrial)
    train = union_all(rail)
    parking_union = union_all(parking)
    outdoor_parking = parking_union.difference(buildings)
    km2 = lambda area: round(area / 1_000_000, 4)
    indexes = {key: STRtree(shapes) for key, shapes in [
        ("railway", rail), ("parking", parking), ("display_public_road", roads),
    ]}
    industrial_tree = STRtree(industrial)
    results = {}
    for radius in RADII:
        groups = proximity_groups(industrial, industrial_tree, radius)
        multibuilding = [union_all(group) for group in groups if len(group) > 1]
        contexts = [frozenset(key for key, search in indexes.items()
                              if len(search.query(group, predicate="dwithin", distance=radius)))
                    for group in multibuilding]
        envelope = industry.buffer(radius)
        results[radius] = {
            "industrial_proximity_groups": len(groups),
            "groups_with_multiple_building_outlines": len(multibuilding),
            "maximum_industrial_outlines_in_group": max(map(len, groups), default=0),
            "industrial_buildings_per_multi_outline_group": percentiles([len(group) for group in groups if len(group) > 1]),
            "multi_outline_groups_near": {key: sum(key in site for site in contexts) for key in indexes},
            "multi_outline_groups_near_both_road_and_parking": sum(
                {"display_public_road", "parking"} <= site for site in contexts
            ),
            "multi_outline_groups_near_both_rail_and_parking": sum(
                {"railway", "parking"} <= site for site in contexts
            ),
            "outdoor_parking_zone_km2_near_industrial": km2(outdoor_parking.intersection(envelope).area),
            "railway_polygon_km2_near_industrial": km2(train.intersection(envelope).area),
        }
    return results


def audit(map_root):
    display_data = (map_root / "worldmap.xml.bin").read_bytes()
    zone_data = (map_root / "objects.lua").read_bytes()
    shapes, display_counts, tags, tones = display_shapes(display_data)
    parking, zone_counts = parking_shapes(zone_data)
    header_stems = {path.stem for path in map_root.glob("*.lotheader")}
    pack_stems = {path.stem.removeprefix("world_") for path in map_root.glob("world_*.lotpack")}
    if not header_stems or header_stems != pack_stems:
        raise ValueError("Expected matched lot headers and payloads")
    header_count = len(header_stems)
    buildings = union_all(shapes["any_building"])
    parking_unions = {kind: union_all(rectangles) for kind, rectangles in parking.items()}
    km2 = lambda area: round(area / 1_000_000, 4)
    return {
        "source_sha256": {"worldmap.xml.bin": hashlib.sha256(display_data).hexdigest(),
                          "objects.lua": hashlib.sha256(zone_data).hexdigest()},
        "scope": {
            "header_cells": header_count,
            "header_grid_area_at_1m_per_tile_km2": km2(header_count * CELL_TILES ** 2),
            "parking": "Grade ParkingStall vehicle-spawn rectangle union. Traffic-jam and named junkyard zones are reported separately. Zone rectangles may cover permeable land.",
            "grouping": "Connected components of Industrial display outline pairs within the given distance. Transitive; distance is never converted into a developed footprint.",
            "near_context": "Closest Euclidean outline-to-outline distance. Parking excludes traffic jams and includes named junkyards. Parking and railway areas near industry are geometric intersections with the union buffer. No access or imperviousness inference.",
        },
        "display_tag_record_counts": dict(sorted(tags.items())),
        "selected_audio_tone_tag_counts": {label: tones[label] for label in ("Factory", "School", "Trainyard")},
        "display_outlines": {
            key: {"source_records": display_counts[key], "distinct_positive_polygons": len(items),
                  "union_km2": km2(union_all(items).area), "polygon_area_tiles2": percentiles([shape.area for shape in items])}
            for key, items in sorted(shapes.items())
        },
        "parking_zones": {
            kind: {"records_all_levels": zone_counts[kind, "all_levels"], "grade_rectangles": len(items),
                   "grade_union_km2": km2(parking_unions[kind].area),
                   "grade_union_outside_display_building_outlines_km2": km2(parking_unions[kind].difference(buildings).area),
                   "raw_grade_rectangle_area_tiles2": percentiles([shape.area for shape in items])}
            for kind, items in sorted(parking.items())
        },
        "industrial_co_location": footprint_context(
            shapes["industrial_building"], shapes["railway"], shapes["classified_public_road"],
            parking["other"] + parking["junkyard"], buildings,
        ),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    args = parser.parse_args()
    print(json.dumps(audit(args.map_directory), indent=2))
