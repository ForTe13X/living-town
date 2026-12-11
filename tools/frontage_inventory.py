"""Aggregate residential spacing from a local IGMB v2 display map. Requires Shapely 2.1+."""

import argparse
import hashlib
import io
import json
import struct
from collections import Counter, defaultdict
from pathlib import Path
from statistics import quantiles
from xml.etree import ElementTree

from shapely import Polygon, STRtree, get_parts, make_valid, normalize, union_all


def features(data):
    stream = io.BytesIO(data)

    def numbers(fmt):
        layout = struct.Struct("<" + fmt)
        return layout.unpack(stream.read(layout.size))

    def count(fmt):
        (value,) = numbers(fmt)
        if value < 0:
            raise ValueError("Negative count in map")
        return value

    if stream.read(4) != b"IGMB":
        raise ValueError("Expected an IGMB display map")
    version, side, width, height = numbers("iiii")
    if (version, side) != (2, 256) or min(width, height) < 1:
        raise ValueError("Expected version 2 with 256-tile cells")
    strings = [stream.read(count("h")).decode() for _ in range(count("i"))]

    def indexed():
        index = count("h")
        return strings[index]

    for _ in range(width * height):
        (cx,) = numbers("i")
        if cx == -1:
            continue
        (cy,) = numbers("i")
        for _ in range(count("i")):
            kind = indexed()
            rings = []
            for _ in range(count("B")):
                points = [numbers("hh") for _ in range(count("h"))]
                rings.append([(side * cx + x, side * cy + y) for x, y in points])
            tags = {indexed(): indexed() for _ in range(count("B"))}
            yield (cx, cy), kind, rings, tags
    if stream.read(1):
        raise ValueError("Unconsumed bytes after final map cell")


def outline_key(shape):
    return normalize(shape.simplify(0)).wkb


def xml_residential_outlines(path):
    """The Build 42 companion XML uses the legacy 300-tile display grid."""
    counts = Counter()
    for _, cell in ElementTree.iterparse(path, events=("end",)):
        if cell.tag != "cell":
            continue
        x, y = (300 * int(cell.attrib[axis]) for axis in ("x", "y"))
        for feature in cell.findall("feature"):
            if feature.find("./properties/property[@name='building'][@value='Residential']") is None:
                continue
            for geometry in feature.findall("./geometry[@type='Polygon']"):
                rings = [[(x + int(p.attrib["x"]), y + int(p.attrib["y"])) for p in ring.findall("point")]
                         for ring in geometry.findall("coordinates")]
                counts[outline_key(Polygon(rings[0], rings[1:]))] += 1
        cell.clear()
    return counts


def percentiles(values):
    if not values:
        return {}
    cuts = quantiles(values, n=10, method="inclusive") if len(values) > 1 else [values[0]] * 9
    return {str(p): round(cuts[p // 10 - 1], 2) for p in (10, 50, 90)}


def survey(data, xml=None):
    house_outlines, road_surfaces = {}, []
    audit = Counter()
    for _, kind, rings, tags in features(data):
        house = tags.get("building") == "Residential"
        road = tags.get("highway") in {"primary", "secondary", "tertiary"}
        if not (house or road):
            continue
        label = "residential" if house else "road"
        audit[label + "_records"] += 1
        if kind != "Polygon" or not rings or any(len(r) < 3 for r in rings):
            audit[label + "_nonpolygon_or_degenerate"] += 1
            continue
        shape = Polygon(rings[0], rings[1:])
        if not shape.is_valid:
            parts = [part for part in get_parts(make_valid(shape))
                     if part.geom_type in ("Polygon", "MultiPolygon") and part.area > 0]
            shape = union_all(parts)
            suffix = "_repaired_with_area" if parts else "_collapsed_on_repair"
            audit[label + suffix] += 1
        if shape.area <= 0:
            audit[label + "_zero_area_excluded"] += 1
            continue
        if house:
            key = outline_key(shape)
            if key in house_outlines:
                audit["duplicate_residential_outlines"] += 1
            else:
                house_outlines[key] = shape
        if road:
            road_surfaces.append(shape)
    houses = list(house_outlines.values())
    if len(houses) < 2 or not road_surfaces:
        raise ValueError("Insufficient residential or road polygons")
    centers = [house.centroid for house in houses]
    neighbors, roads = STRtree(centers), STRtree(road_surfaces)
    sets = defaultdict(list)
    for i, (house, center) in enumerate(zip(houses, centers)):
        nearby = neighbors.query(center, predicate="dwithin", distance=100)
        density = len(nearby) - 1
        closest_road = roads.nearest(house)
        distance = house.distance(road_surfaces[closest_road])
        # Keep coincident centers in distinct features as zero-distance neighbors.
        if density:
            spacing = min(center.distance(centers[j]) for j in nearby if j != i)
        else:
            _, distances = neighbors.query_nearest(center, exclusive=True, return_distance=True)
            spacing = min(distances)
        key = "0_to_2" if density <= 2 else "3_to_11" if density <= 11 else "12_or_more"
        sets[key].append((distance, spacing))
        sets["all"].append((distance, spacing))
    result = {
        "sha256": hashlib.sha256(data).hexdigest(),
        "feature_audit": dict(audit),
        "residential_outlines_after_assembly": len(houses),
        "by_other_residential_centroids_within_100_tiles": {
            key: {"houses": len(rows), "outline_to_road_surface_tiles": percentiles([r[0] for r in rows]),
                  "nearest_residential_centroid_tiles": percentiles([r[1] for r in rows])}
            for key, rows in sorted(sets.items())
        },
    }
    if xml is not None:
        xml_counts = xml_residential_outlines(xml)
        result["companion_xml"] = {
            "residential_records": xml_counts.total(),
            "distinct_outlines": len(xml_counts),
            "matched_distinct_outlines": len(xml_counts.keys() & house_outlines.keys()),
            "xml_only": len(xml_counts.keys() - house_outlines.keys()),
            "binary_only": len(house_outlines.keys() - xml_counts.keys()),
        }
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_binary", type=Path)
    parser.add_argument("--compare-xml", type=Path, help="Compare world-space residential outlines with the companion map")
    args = parser.parse_args()
    print(json.dumps(survey(args.map_binary.read_bytes(), args.compare_xml), indent=2))
