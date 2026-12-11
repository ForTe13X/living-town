"""Measure street-side spacing and neighboring indoor plans on a local IGMB v2 map."""

import argparse
from collections import Counter, defaultdict
from dataclasses import dataclass
from hashlib import sha256
import json
from pathlib import Path

from shapely import LineString, Point, STRtree, box, get_parts, orient_polygons, union_all

from building_inventory import fingerprints
from developed_context_inventory import ROADS, polygon
from frontage_inventory import features, outline_key, percentiles
from fringe_building_inventory import indoor_records, positive_overlaps, strict_matches


def display(data):
    buildings, roads = {}, {}
    for _, kind, rings, tags in features(data):
        use = tags.get("building")
        road = tags.get("highway") in ROADS
        if kind != "Polygon" or not (use or road):
            continue
        shape = polygon(rings)
        if shape is None:
            continue
        key = outline_key(shape)
        if use:
            buildings.setdefault(key, (shape, set()))[1].add(use)
        if road:
            roads.setdefault(key, shape)
    shapes, labels = zip(*buildings.values())
    return list(shapes), labels, list(roads.values())


@dataclass(frozen=True, order=True)
class Side:
    along: int
    fixed: float
    outward: int
    low: float
    high: float

    def point(self, position, offset):
        cross = self.fixed + self.outward * offset
        return (position, cross) if self.along == 0 else (cross, position)


def roadside_runs(roads, window):
    # Oriented rings keep the road on the left even around holes.
    raw = defaultdict(list)
    for piece in get_parts(orient_polygons(union_all(roads))):
        for ring in (piece.exterior, *piece.interiors):
            coords = list(ring.coords)
            for (x, y), (u, v) in zip(coords, coords[1:]):
                if y == v and u != x:
                    raw[0, y, 1 if u < x else -1].append(tuple(sorted((x, u))))
                elif x == u and v != y:
                    raw[1, x, 1 if v > y else -1].append(tuple(sorted((y, v))))
    sides = []
    for key, intervals in raw.items():
        intervals.sort()
        start, end = intervals[0]
        for left, right in intervals[1:]:
            if left > end:
                if end - start >= window:
                    sides.append(Side(*key, start, end))
                start, end = left, right
            else:
                end = max(end, right)
        if end - start >= window:
            sides.append(Side(*key, start, end))
    return sorted(sides)


@dataclass(frozen=True)
class Face:
    index: int
    start: float
    end: float
    setback: float

    @property
    def middle(self):
        return (self.start + self.end) / 2


def assign_frontages(sides, shapes, roads, depth):
    building_index = STRtree(shapes)
    road_index = STRtree(roads)
    choices = defaultdict(list)
    for side_id, side in enumerate(sides):
        a, b = side.point(side.low, 0), side.point(side.high, depth)
        strip = box(min(a[0], b[0]), min(a[1], b[1]), max(a[0], b[0]), max(a[1], b[1]))
        for i in building_index.query(strip, predicate="intersects"):
            bounds = shapes[i].bounds
            left, right = bounds[side.along], bounds[side.along + 2]
            if left < side.low or right > side.high:
                continue
            mid = (left + right) / 2
            origin = Point(side.point(mid, 0))
            ray = LineString([origin.coords[0], side.point(mid, depth)])
            face = ray.intersection(shapes[i])
            if face.is_empty:
                continue
            distance = origin.distance(face)
            if distance > 1e-6:
                sight = LineString([side.point(mid, distance * 1e-6),
                                    side.point(mid, distance * (1 - 1e-6))])
                if len(road_index.query(sight, predicate="intersects")) or any(
                    other != i for other in building_index.query(sight, predicate="intersects")
                ):
                    continue
            choices[int(i)].append((distance, side_id, Face(int(i), left, right, distance)))
    assigned = defaultdict(list)
    for options in choices.values():
        _, side_id, face = min(options, key=lambda option: option[:2])
        assigned[side_id].append(face)
    for group in assigned.values():
        group.sort(key=lambda face: (face.middle, face.index))
    return assigned, sum(len(options) > 1 for options in choices.values())


def block_summary(sides, assigned, labels, depth, window):
    windows = Counter()
    spacings, setbacks, widths, gaps, pairs = [], [], [], [], []
    for i, side in enumerate(sides):
        count = int((side.high - side.low) // window)
        bins = [0] * count
        group = [face for face in assigned[i] if face.setback <= depth]
        for face in group:
            slot = int((face.middle - side.low) // window)
            if slot < count:
                bins[slot] += 1
            setbacks.append(face.setback)
            widths.append(face.end - face.start)
        windows.update(bins)
        for a, b in zip(group, group[1:]):
            distance = b.middle - a.middle
            if distance <= window and a.end <= b.start:
                spacings.append(distance)
                gaps.append(b.start - a.end)
                if labels[a.index] == labels[b.index] == {"Residential"}:
                    pairs.append((a.index, b.index))
    return {
        "assigned_outlines": len(widths), "setback_tiles": percentiles(setbacks),
        "width_projected_on_street_tiles": percentiles(widths),
        "outlines_per_complete_window": dict(sorted(windows.items())),
        "nearby_disjoint_neighbor_pairs": len(gaps),
        "nearby_pair_center_pitch_tiles": percentiles(spacings),
        "nearby_pair_projected_clear_gap_tiles": percentiles(gaps),
        "nearby_residential_neighbor_pairs": len(pairs),
    }, pairs


def indoor_pairs(root, shapes, pairs):
    nheaders, records = indoor_records(root)
    overlaps = positive_overlaps(shapes, [record[1] for record in records])
    ids = sorted({i for pair in pairs for i in pair})
    coverage, matches = strict_matches(overlaps, ids, 0.65, 0.90)
    plans = {}
    for i, j, _, _ in matches:
        levels, labels = records[j][2:]
        if not any(name in {"bedroom", "kidsbedroom"} for name, _, _ in labels):
            continue
        def floor_signatures(z):
            shell, partition, _ = fingerprints({0: [("", room) for room in levels[z]]})
            return shell, partition

        plans[i] = (floor_signatures(0), tuple(sorted(z for z in levels if z >= 0)),
                    floor_signatures(1) if 1 in levels else None)
    result = Counter()
    for a, b in pairs:
        if a not in plans or b not in plans:
            continue
        (sa, pa), za, upper_a = plans[a]
        (sb, pb), zb, upper_b = plans[b]
        result["eligible_pairs"] += 1
        result["same_ground_shell"] += sa == sb
        result["same_ground_partition"] += pa == pb
        result["same_ground_shell_different_partition"] += sa == sb and pa != pb
        result["same_occupied_nonnegative_levels"] += za == zb
        result["both_grade_only_above_ground"] += za == zb == (0,)
        if upper_a is not None and upper_b is not None:
            result["both_have_first_upper"] += 1
            result["same_first_upper_shell"] += upper_a[0] == upper_b[0]
            result["same_first_upper_partition"] += upper_a == upper_b
            if pa == pb:
                result["same_ground_partition_both_have_first_upper"] += 1
                result["same_ground_partition_different_first_upper_partition"] += upper_a != upper_b
    return {"headers": nheaders, "unique_residential_pair_members": len(ids),
            "indoor_matches_among_members": coverage, "matched_with_sleeping_label": len(plans),
            "neighbor_plan_comparison": dict(result)}


def audit(root):
    data = (root / "worldmap.xml.bin").read_bytes()
    shapes, labels, roads = display(data)
    sides = roadside_runs(roads, 56)
    assigned, multiple = assign_frontages(sides, shapes, roads, 24)
    shallow, _ = block_summary(sides, assigned, labels, 12, 56)
    full, pairs = block_summary(sides, assigned, labels, 24, 56)
    return {"display_map_sha256": sha256(data).hexdigest(), "unique_building_outlines": len(shapes),
            "unique_classified_road_polygons": len(roads), "straight_sides_at_least_56_tiles": len(sides),
            "outlines_with_multiple_eligible_sides": multiple, "12_tile_depth": shallow,
            "24_tile_depth": full, "24_tile_depth_indoor_neighbors": indoor_pairs(root, shapes, pairs)}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_root", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    encoded = json.dumps(audit(args.map_root), indent=2, sort_keys=True) + "\n"
    if args.output:
        args.output.write_text(encoded, encoding="utf-8")
    else:
        print(encoded, end="")
