"""Measure the two public stair columns of the installed 51-kitchen setback apartment."""

import argparse
import json
from collections import Counter, defaultdict, deque
from itertools import combinations
from pathlib import Path

from attached_home_routes import read_edges
from fringe_building_inventory import indoor_records
from housing_access_inventory import domestic_programs
from large_home_plates import single_threshold_candidates, stair_endpoints, street_reach
from mixed_use_inventory import address_rooms, exterior_context, offset
from shapely import STRtree


def edge(a, b):
    return tuple(sorted((a, b)))


def distances(start, allowed, barriers, flights=()):
    """Cardinal tile steps; a verified flight is one link in the multi-storey graph."""
    stairs = defaultdict(list)
    for lower, upper in flights:
        stairs[lower].append(upper)
        stairs[upper].append(lower)
    reached = {p: 0 for p in start if p in allowed}
    queue = deque(reached)
    while queue:
        at = queue.popleft()
        adjacent = [offset(at, x, y) for x, y in ((0, -1), (1, 0), (0, 1), (-1, 0))]
        for dest in adjacent + stairs[at]:
            if (
                dest in allowed
                and dest not in reached
                and edge(at, dest) not in barriers
            ):
                reached[dest] = reached[at] + 1
                queue.append(dest)
    return reached


def thresholds(candidates, walk, doors):
    found = {}
    union = set()
    for suite in candidates:
        if (
            not suite.bedrooms
            or not suite.bathrooms
            or not union.isdisjoint(suite.cells)
        ):
            raise ValueError("Expected disjoint kitchen/bedroom/bath suites")
        exits = [
            (outside, inside)
            for a, b in doors
            for outside, inside in ((a, b), (b, a))
            if inside in suite.cells and outside in walk and outside not in suite.cells
        ]
        if len(exits) != 1:
            raise ValueError("A suite must have a unique physical threshold")
        found[exits[0]] = suite
        union.update(suite.cells)
    return found


def stats(values):
    values = sorted(values)
    return (
        None
        if not values
        else {
            "min": values[0],
            "median": (values[(len(values) - 1) // 2] + values[len(values) // 2]) / 2,
            "max": values[-1],
        }
    )


def bounds(points):
    return [
        min(p[0] for p in points),
        min(p[1] for p in points),
        max(p[0] for p in points) + 1,
        max(p[1] for p in points) + 1,
    ]


def compare_floors(below, above, room_at, labels):
    def relative_suites(found):
        result = {}
        for (hall, inside), suite in found.items():
            footprint = frozenset(p[:2] for p in suite.cells)
            rooms = defaultdict(set)
            for p in suite.cells:
                rooms[room_at[p]].add(p[:2])
            room_shapes = frozenset(
                (labels[r], frozenset(points)) for r, points in rooms.items()
            )
            result[hall[:2], inside[:2]] = footprint, room_shapes
        return result

    old, new = relative_suites(below), relative_suites(above)
    shared = old.keys() & new.keys()
    return {
        "same_oriented_threshold": len(shared),
        "same_threshold_and_private_cells": sum(old[k][0] == new[k][0] for k in shared),
        "same_threshold_and_every_labeled_room_shape": sum(
            old[k][1] == new[k][1] for k in shared
        ),
        "retained_thresholds": [list(k) for k in sorted(shared)],
    }


def measure(install, map_name):
    root = install / "media/maps" / map_name
    domestic, _, census, _ = domestic_programs(root)
    selected = {k: v for k, v in domestic.items() if v[1] == 51}
    if len(selected) != 1:
        raise ValueError(
            f"Expected one 51-kitchen record with named bedrooms, found {len(selected)}"
        )
    key = next(iter(selected))
    owners, labels = address_rooms(selected)
    if any(len(ids) != 1 for ids in owners.values()):
        raise ValueError("Overlapping labeled room ownership")
    room_at = {p: next(iter(ids)) for p, ids in owners.items()}

    requested = set(owners)
    for p in owners:
        if p[2] > 0:
            for depth in range(1, 5):
                requested.update((offset(p, depth, 0, -1), offset(p, 0, depth, -1)))
    tiles, coverage = read_edges(install, root, requested)
    flights = sorted(
        stair_endpoints(tiles, owners)[key], key=lambda f: (f[0][2], f[0][1], f[0][0])
    )
    all_walk = set(room_at) & (tiles.supported | tiles.treads.keys())
    _, indoor = indoor_records(root)
    grade_records = STRtree([record[1] for record in indoor])
    entries = sorted(
        (inside, outside)
        for a, b in tiles.door
        if a[2] == 0
        for inside, outside in ((a, b), (b, a))
        if inside in all_walk
        and outside not in room_at
        and exterior_context(outside, grade_records) is not None
    )
    street = {inside for inside, _ in entries}
    if not street:
        raise ValueError("Missing supported grade entry")
    all_open = street_reach(all_walk, flights, street, tiles.wall)
    levels = sorted({p[2] for p in room_at})
    suites = {}
    for z in levels:
        walk = {p for p in all_walk if p[2] == z}
        roots = street | {p for pair in flights for p in pair if p[2] == z}
        candidates = single_threshold_candidates(
            walk, room_at, labels, roots, all_open, tiles, set()
        )
        suites[z] = thresholds(candidates, walk, tiles.door)
    entrances = {
        edge(hall, inside) for floor in suites.values() for hall, inside in floor
    }
    if len(entrances) != 51:
        raise ValueError(
            f"Expected 51 distinct suite thresholds, found {len(entrances)}"
        )
    barriers = tiles.wall | entrances
    # A horizontal shortcut across the footprint of an ascending stair can give a
    # misleading shorter distance. Access a flight only at its verified ends.
    flat = (set(room_at) & tiles.supported) - tiles.treads.keys()
    public = distances(street, flat, barriers, flights)
    public_doors_shut = distances(street, flat, barriers | tiles.door, flights)
    private = set().union(
        *(s.cells for floor in suites.values() for s in floor.values())
    )
    if private.intersection(public) or not all(
        hall in public for floor in suites.values() for hall, _ in floor
    ):
        raise ValueError(
            "Street flood with all private doors closed failed the 51-suite cut"
        )
    if not all(p in public for f in flights for p in f):
        raise ValueError("A stair approach or arrival needs a private interior")

    columns = sorted(
        {(a[:2], b[:2]) for a, b in flights}, key=lambda c: (c[0][1], c[0][0])
    )
    if len(columns) != 2 or columns[0][0][1] == columns[1][0][1]:
        raise ValueError(
            "Expected two different north/south horizontal flight projections"
        )
    names = dict(zip(columns, ("north", "south"), strict=True))
    flight_table = []
    endpoints = defaultdict(dict)
    for lower, upper in flights:
        core = names[lower[:2], upper[:2]]
        endpoints[lower[2]][f"{core}_depart"] = lower
        endpoints[upper[2]][f"{core}_arrive"] = upper
        flight_table.append(
            {
                "core": core,
                "lower": lower,
                "upper": upper,
                "lower_room": [labels[room_at[lower]], room_at[lower][1]],
                "upper_room": [labels[room_at[upper]], room_at[upper][1]],
            }
        )

    floors = []
    for z in levels:
        flat_floor = {p for p in flat if p[2] == z}
        named = endpoints[z]
        by_endpoint = {
            label: distances([p], flat_floor, barriers)
            for label, p in sorted(named.items())
        }
        labeled_hall = {p for p in flat_floor if labels[room_at[p]] == "hall"}
        hall_only = {
            label: distances([p], labeled_hall, barriers | tiles.door)
            for label, p in sorted(named.items())
        }
        # Repeat using fully shut public doors to show whether extra common doors
        # are needed after reaching a private outside threshold or stair landing.
        shut_public = {
            label: distances([p], flat_floor, barriers | tiles.door)
            for label, p in sorted(named.items())
        }
        nearest = Counter()
        best_distances = []
        records = []
        for (hall, inside), suite in sorted(suites[z].items()):
            steps = {name: distance.get(hall) for name, distance in by_endpoint.items()}
            cores = {}
            for endpoint, count in steps.items():
                name = endpoint.split("_")[0]
                if count is not None:
                    cores[name] = min(cores.get(name, count), count)
            if not cores:
                raise ValueError(
                    f"No same-storey public stair path for level {z} threshold {hall}"
                )
            best = min(cores.values())
            best_distances.append(best)
            nearest[
                "+".join(sorted(core for core, n in cores.items() if n == best))
            ] += 1
            records.append(
                {
                    "public_cell": hall,
                    "private_cell": inside,
                    "public_room": [labels[room_at[hall]], room_at[hall][1]],
                    "private_entry_room": labels[room_at[inside]],
                    "private_solid_cells": len(suite.cells & tiles.supported),
                    "hall_steps_to_each_endpoint": steps,
                    "named_hall_only_steps_with_all_doors_shut": {
                        name: distance.get(hall) for name, distance in hall_only.items()
                    },
                    "hall_steps_with_other_common_doors_shut": {
                        name: distance.get(hall)
                        for name, distance in shut_public.items()
                    },
                    "street_steps_with_unit_cost_per_flight": public[hall],
                }
            )
        mask = {p[:2] for p in room_at if p[2] == z}
        shared_rooms = defaultdict(Counter)
        for point in flat_floor - private:
            group = shared_rooms[labels[room_at[point]]]
            group["nonprivate_flat_cells"] += 1
            if point in public:
                group["street_reachable_flat_cells"] += 1
        floor = {
            "level": z,
            "labeled_xy_bounds_exclusive": bounds(mask),
            "labeled_cells": len(mask),
            "street_reachable_public_flat_cells": sum(p[2] == z for p in public),
            "public_endpoints": named,
            "suite_count": len(records),
            "shared_room_labels": dict(sorted(shared_rooms.items())),
            "suites_reached_from_grade_entrance_with_all_interior_doors_shut": sum(
                hall in public_doors_shut for hall, _ in suites[z]
            ),
            "nearest_core_by_any_same_floor_endpoint": dict(sorted(nearest.items())),
            "nearest_hall_distance": stats(best_distances),
            "endpoint_to_endpoint_hall_steps": {
                f"{a}_to_{b}": by_endpoint[a].get(named[b])
                for a, b in combinations(sorted(named), 2)
            },
            "suites_with_same_floor_access_to_every_present_endpoint": sum(
                all(n is not None for n in s["hall_steps_to_each_endpoint"].values())
                for s in records
            ),
            "suites_with_same_floor_access_to_every_endpoint_common_doors_shut": sum(
                all(
                    n is not None
                    for n in s["hall_steps_with_other_common_doors_shut"].values()
                )
                for s in records
            ),
            "suites": records,
        }
        if z != levels[0]:
            prior_mask = {p[:2] for p in room_at if p[2] == z - 1}
            floor["comparison_to_previous_level"] = {
                "shared_labeled_xy": len(mask & prior_mask),
                "new_labeled_xy": len(mask - prior_mask),
                "removed_labeled_xy": len(prior_mask - mask),
                **compare_floors(suites[z - 1], suites[z], room_at, labels),
            }
        floors.append(floor)
    return {
        "map": map_name,
        "building_records_scanned": census["building_records"],
        "record_key": key,
        "packed_geometry_coverage": coverage,
        "exterior_grade_entries_inside_outside": entries,
        "flights": flight_table,
        "method": "Suite entrances are disjoint single ordinary-door cuts around one whole kitchen, one or more named bedrooms and a bathroom. Close all 51 private edges simultaneously and flood from verified exterior grade entries. The hall graph uses cardinal steps on uniquely room-owned solidfloor squares and excludes all tread squares. Other ordinary doors may open unless stated. Vertical connections are verified aligned flights with supported ends. Horizontal distances terminate on the public side of a suite door. No furniture, door locks, elevators, outside shortcuts or moving actors enter the structural distances. Room references give source label and within-record ordinal, not an address. Core identity compares both projected endpoints exactly.",
        "top_floor_suites_compared_to_each_level": {
            str(z): compare_floors(suites[z], suites[levels[-1]], room_at, labels)
            for z in levels[:-1]
        },
        "floors": floors,
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("installation", type=Path)
    cli.add_argument("--map", default="Muldraugh, KY")
    cli.add_argument("--output", type=Path)
    args = cli.parse_args()
    report = json.dumps(measure(args.installation.resolve(), args.map), indent=2) + "\n"
    if args.output:
        args.output.write_text(report, encoding="utf-8")
    else:
        print(report, end="")
