"""Measure grade envelopes and radial sleeping-building spacing by observed use."""

import argparse
import json
from collections import defaultdict
from math import sqrt
from pathlib import Path
from statistics import median

from building_inventory import CELL_TILES, read_buildings
from reference_frontage_neighborhoods import BEDROOM, LABELS

RADII = (35, 70, 100)


def measure(root):
    sites = []
    cells = defaultdict(list)
    for header in sorted(root.glob("*.lotheader")):
        if not (root / f"world_{header.stem}.lotpack").is_file():
            raise ValueError(f"Unpaired header {header.stem}")
        cx, cy = (int(v) * CELL_TILES for v in header.stem.split("_"))
        for rooms in read_buildings(header):
            grade = [
                (name, rs)
                for name, level, rs, _ in rooms
                if level == 0 and rs and name != "emptyoutside"
            ]
            if not grade:
                continue
            sleeping = any(n in BEDROOM and z >= 0 and rs for n, z, rs, _ in rooms)
            retail = any(n in LABELS["retail"] for n, _ in grade)
            if not (sleeping or retail):
                continue
            rects = [r for _, rs in grade for r in rs]
            x0, y0 = min(r[0] for r in rects), min(r[1] for r in rects)
            width = max(r[0] + r[2] for r in rects) - x0
            depth = max(r[1] + r[3] for r in rects) - y0
            x, y = cx + x0 + width / 2, cy + y0 + depth / 2
            sites.append((x, y, sleeping, retail, width, depth))
            if sleeping:
                cells[int(x // 100), int(y // 100)].append(sites[-1])
    groups = defaultdict(lambda: defaultdict(list))
    for site in sites:
        x, y, sleeping, retail, width, depth = site
        gx, gy = int(x // 100), int(y // 100)
        distances = [
            (s[0] - x) ** 2 + (s[1] - y) ** 2
            for dx in (-1, 0, 1)
            for dy in (-1, 0, 1)
            for s in cells.get((gx + dx, gy + dy), ())
            if s is not site
        ]
        within = [d for d in distances if d <= RADII[-1] ** 2]
        for label, matches in [
            ("sleeping", sleeping),
            ("retail", retail),
            ("mixed", retail and sleeping),
            ("retail_only", retail and not sleeping),
            ("sleeping_only", sleeping and not retail),
        ]:
            if not matches:
                continue
            v = groups[label]
            v["short_side"].append(min(width, depth))
            v["long_side"].append(max(width, depth))
            if within:
                v["nearest_sleeping_if_within_100"].append(round(sqrt(min(within)), 2))
            for r in RADII:
                v[f"sleeping_within_{r}"].append(sum(d <= r * r for d in within))
    return {
        "method": "Each occupied building has one translated grade bounding envelope. Neighbors are distinct other sleeping buildings. Distance is center to center. Envelope sides follow grid axes. The nearest-distance median excludes properties with no sleeping neighbor within 100 tiles.",
        "cohorts": {
            label: {
                key: {"sites": len(ns), "median": median(ns)}
                for key, ns in group.items()
            }
            for label, group in sorted(groups.items())
        },
    }


def road_faces(root):
    from fringe_building_inventory import (
        indoor_records,
        positive_overlaps,
        strict_matches,
    )
    from street_block_inventory import assign_frontages, display, roadside_runs

    shapes, _, roads = display((root / "worldmap.xml.bin").read_bytes())
    sides = roadside_runs(roads, 56)
    assigned, _ = assign_frontages(sides, shapes, roads, 24)
    _, records = indoor_records(root)
    _, pairs = strict_matches(
        positive_overlaps(shapes, [r[1] for r in records]),
        set(range(len(shapes))),
        0.65,
        0.90,
    )
    matches = {i: record for i, record, _, _ in pairs}
    group = defaultdict(lambda: defaultdict(list))
    for faces in assigned.values():
        faces = sorted(faces, key=lambda f: f.start)
        for index, face in enumerate(faces):
            if face.index not in matches:
                continue
            row = records[matches[face.index]][3]
            sleeping = any(n in BEDROOM and z >= 0 for n, z, _ in row)
            retail = any(n in LABELS["retail"] and z == 0 for n, z, _ in row)
            for label, include in [
                ("sleeping_only", sleeping and not retail),
                ("retail_only", retail and not sleeping),
                ("mixed", retail and sleeping),
            ]:
                if not include:
                    continue
                v = group[label]
                v["front_width"].append(face.end - face.start)
                v["setback"].append(face.setback)
                peers = [
                    other
                    for j, other in enumerate(faces)
                    if j != index
                    and (other.end <= face.start or other.start >= face.end)
                    and abs(other.middle - face.middle) <= 100
                ]
                if peers:
                    nearest = min(
                        peers, key=lambda peer: abs(peer.middle - face.middle)
                    )
                    v["pitch_if_neighbor_on_same_face"].append(
                        abs(nearest.middle - face.middle)
                    )
                    v["gap_if_neighbor_on_same_face"].append(
                        max(nearest.start - face.end, face.start - nearest.end)
                    )
    return {
        label: {
            key: {"sites": len(ns), "median": median(ns)} for key, ns in values.items()
        }
        for label, values in sorted(group.items())
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    parser.add_argument("--road-faces", action="store_true")
    args = parser.parse_args()
    print(
        json.dumps(
            (
                road_faces(args.map_directory)
                if args.road_faces
                else measure(args.map_directory)
            ),
            indent=2,
        )
    )
