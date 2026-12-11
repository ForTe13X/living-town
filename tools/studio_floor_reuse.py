"""Compare the installed 52- and 66-kitchen buildings floor by floor in building coordinates."""

import argparse
import json
from collections import Counter, defaultdict
from dataclasses import dataclass
from itertools import combinations
from pathlib import Path

from attached_home_routes import read_edges
from building_inventory import CELL_TILES, read_buildings
from fringe_door_inventory import load_tile_properties, selected_stacks
from large_home_plates import single_threshold_candidates, stair_endpoints, street_reach
from mixed_use_inventory import STAIRS, Room, address_rooms, legacy_resolver, offset


@dataclass
class Level:
    rooms: set
    support: set
    walls: set
    doors: set
    stairs: set
    beds: set
    stacks: dict


def selected_buildings(root):
    found = {}
    for header in sorted(root.glob("*.lotheader")):
        ox, oy = (int(v) * CELL_TILES for v in header.stem.split("_"))
        for index, record in enumerate(read_buildings(header, normalize_names=False)):
            kitchens = sum(
                label == "kitchen" and z >= 0 and bool(rects)
                for label, z, rects, _ in record
            )
            if kitchens in (52, 66):
                rooms = [
                    Room(label, z, rects)
                    for label, z, rects, _ in record
                    if rects and z >= 0 and label != "emptyoutside"
                ]
                found[ox, oy, index] = rooms, kitchens, None
    if sorted(v[1] for v in found.values()) != [52, 66]:
        raise ValueError("Expected the two previously measured studio records")
    return found


def measure(install):
    root = install / "media/maps/Muldraugh, KY"
    records = selected_buildings(root)
    owners, labels = address_rooms(records)
    if any(len(v) != 1 for v in owners.values()):
        raise ValueError("Overlapping room ownership in studio cohort")
    room_at = {p: next(iter(v)) for p, v in owners.items()}
    requested = set(owners)
    for p in owners:
        if p[2] > 0:
            for d in range(1, 5):
                requested.update([offset(p, d, 0, -1), offset(p, 0, d, -1)])
    edges, coverage = read_edges(install, root, requested)
    flights = stair_endpoints(edges, owners)
    stacks = dict(selected_stacks(root, set(owners), Counter()))
    aliases = legacy_resolver(
        install / "projectzomboid.jar", str(install / "jre64/bin/java.exe"), "javac"
    )({n for stack in stacks.values() for n in stack})
    props = load_tile_properties(install / "media/tile_definitions")
    bed_names = {
        n
        for n, flags in props.items()
        if b"bed" in flags and flags.get(b"CustomName") in (b"Bed", b"Beds")
    }
    beds = {
        p
        for p, stack in stacks.items()
        if any(aliases.get(n, n) in bed_names for n in stack)
    }
    studio = {}
    for key, (_, count, _) in records.items():
        room = {p: r for p, r in room_at.items() if r[0] == key}
        supported = {p for p in room if p in edges.supported or p in edges.treads}
        entries = sorted(
            (a, b)
            for x, y in edges.door
            for a, b in ((x, y), (y, x))
            if a[2] == 0 and a in supported and b not in room_at
        )
        street = {a for a, _ in entries}
        reached = street_reach(supported, flights[key], street, edges.wall)
        by_level, witnesses = {}, {}
        ox = min(x for x, y, z in room if z == 0)
        oy = min(y for x, y, z in room if z == 0)

        def xy(p, ox=ox, oy=oy):
            return p[0] - ox, p[1] - oy

        for z in sorted({p[2] for p in room}):
            interior = {p for p in room if p[2] == z}
            walk = supported & interior
            groups = defaultdict(set)
            for p in interior:
                groups[room[p]].add(xy(p))

            def boundary(items, interior=interior, xy=xy):
                return {
                    (xy(a), xy(b)) for a, b in items if a in interior or b in interior
                }

            by_level[z] = Level(
                {(labels[r], tuple(sorted(points))) for r, points in groups.items()},
                {xy(p) for p in interior & edges.supported},
                boundary(edges.wall),
                boundary(edges.door),
                {
                    (xy(p), direction, stage)
                    for p in walk
                    if p in edges.treads
                    for direction, flags in STAIRS.items()
                    for stage, flag in enumerate(flags)
                    if flag in edges.treads[p]
                },
                {xy(p) for p in interior & beds},
                {xy(p): tuple(stacks.get(p, ())) for p in interior},
            )
            roots = street | {p for flight in flights[key] for p in flight if p[2] == z}
            suites = single_threshold_candidates(
                walk, room, labels, roots, reached, edges, beds
            )
            witnesses[z] = []
            for suite in sorted(suites, key=lambda v: min(v.cells)):
                doors = [
                    (a, b)
                    for x, y in edges.door
                    for a, b in ((x, y), (y, x))
                    if a in walk and a not in suite.cells and b in suite.cells
                ]
                if len(doors) != 1 or not suite.bed_in_living_room:
                    raise ValueError(
                        "Studio without unique public threshold or living-room bed"
                    )
                witnesses[z].append(
                    {
                        "threshold": doors[0],
                        "rooms": {
                            labels[r]: sorted(p for p in suite.cells if room[p] == r)
                            for r in sorted(suite.whole_rooms)
                        },
                        "beds": sorted(suite.cells & beds),
                    }
                )
        studio[count] = (
            by_level,
            {
                "entrances": entries,
                "flights": sorted(flights[key]),
                "suites": witnesses,
                "room_by_point": {
                    ",".join(map(str, p)): labels[r] for p, r in sorted(room.items())
                },
                "doors": sorted(
                    (a, b) for a, b in edges.door if a in room or b in room
                ),
                "barriers": sorted(
                    (a, b) for a, b in edges.wall if a in room or b in room
                ),
                "supported": sorted(supported),
                "fixture_squares": sorted(
                    p
                    for p in supported
                    if any(
                        {b"solid", b"solidtrans", b"bed"}
                        & props.get(aliases.get(n, n), {}).keys()
                        for n in stacks.get(p, ())
                    )
                ),
            },
        )
    return studio, coverage


def overlap(a, b):
    result = {}
    for key in ("rooms", "support", "walls", "doors", "stairs", "beds"):
        x, y = getattr(a, key), getattr(b, key)
        result[key] = {"left": len(x), "right": len(y), "common": len(x & y)}
    shared = a.stacks.keys() & b.stacks.keys()
    result["ordered_tile_stacks"] = {
        "shared_cells": len(shared),
        "equal": sum(a.stacks[p] == b.stacks[p] for p in shared),
    }
    return result


def reorient(levels, swap, sx, sy):
    def direction(p):
        x, y = reversed(p) if swap else p
        return sx * x, sy * y

    corners = [direction(p) for p in levels[0].stacks]
    ox, oy = min(p[0] for p in corners), min(p[1] for p in corners)

    def transform(p):
        x, y = direction(p)
        return x - ox, y - oy

    def boundary(edges):
        return {tuple(sorted((transform(a), transform(b)))) for a, b in edges}

    return {
        z: Level(
            {
                (label, tuple(sorted(transform(p) for p in group)))
                for label, group in level.rooms
            },
            {transform(p) for p in level.support},
            boundary(level.walls),
            boundary(level.doors),
            {(transform(p), direction(d), i) for p, d, i in level.stairs},
            {transform(p) for p in level.beds},
            {transform(p): stack for p, stack in level.stacks.items()},
        )
        for z, level in levels.items()
    }


def report(studio, coverage):
    counts = {
        size: {z: len(items) for z, items in meta["suites"].items()}
        for size, (_, meta) in studio.items()
    }
    comparisons = {}
    per_suite_beds = {}
    for size, (levels, meta) in sorted(studio.items()):
        for z, w in combinations(sorted(levels), 2):
            comparisons[f"{size}/L{z}_to_{size}/L{w}"] = overlap(levels[z], levels[w])
        occupied = {
            z: {
                tuple(s["threshold"][1][:2]): {p[:2] for p in s["beds"]} for s in suites
            }
            for z, suites in meta["suites"].items()
            if len(suites) == 14
        }
        for z, left in occupied.items():
            if z + 1 not in occupied:
                continue
            right = occupied[z + 1]
            if left.keys() != right.keys():
                raise ValueError("Studio entrances changed between ordinary levels")
            per_suite_beds[f"{size}/L{z}_to_L{z + 1}"] = {
                "matched_suites": len(left),
                "suites_with_different_bed_cells": sum(
                    points != right[k] for k, points in left.items()
                ),
                "lost_bed_cells": sum(
                    len(points - right[k]) for k, points in left.items()
                ),
                "gained_bed_cells": sum(
                    len(right[k] - points) for k, points in left.items()
                ),
            }
    small, large = studio[52][0], studio[66][0]
    for z, a in small.items():
        for w, b in large.items():
            comparisons[f"52/L{z}_to_66/L{w}"] = overlap(a, b)
    choices = []
    for swap in (False, True):
        for sx in (1, -1):
            for sy in (1, -1):
                oriented = reorient(large, swap, sx, sy)
                score = tuple(
                    len(getattr(small[0], attr) & getattr(oriented[0], attr))
                    for attr in ("rooms", "walls", "doors", "support")
                )
                choices.append((score, (swap, sx, sy), oriented))
    best = max(s for s, _, _ in choices)
    matches = [(op, levels) for score, op, levels in choices if score == best]
    orientation, aligned = matches[0]
    aligned_pairs = {
        f"52/L{z}_to_66/L{w}": overlap(a, b)
        for z, a in small.items()
        for w, b in aligned.items()
    }
    return {
        "method": "Translate the two ground origins to (0,0), retain their compass orientation "
        "and compare all pairs of levels. Each room key includes its entire labeled footprint. "
        "Each stack preserves the packed tile name order. Support uses the solidfloor property. "
        "A bed requires both bed and Bed/Beds. Physical barriers and swing doors use the installed "
        "tile flags. The source plan, tiles and source coordinates stay local.",
        "coverage": coverage,
        "suite_counts": counts,
        "pairs": comparisons,
        "bed_footprints_by_suite": per_suite_beds,
        "alignment": {
            "rule": "Choose a single square symmetry for the whole 66-suite building "
            "by maximum grade room, wall, door and support correspondence, in that priority order. "
            "Directional tile names are kept literal even under rotation.",
            "equally_scoring_orientations": len(matches),
            "swap_xy_then_signs": orientation,
            "pairs": aligned_pairs,
        },
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("installation", type=Path)
    cli.add_argument("--private-walk-data", type=Path)
    args = cli.parse_args()
    study, coverage = measure(args.installation.resolve())
    if args.private_walk_data:
        args.private_walk_data.write_text(
            json.dumps({k: v[1] for k, v in study.items()}), encoding="utf8"
        )
    print(json.dumps(report(study, coverage), indent=2))
