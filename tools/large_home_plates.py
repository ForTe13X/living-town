"""Measure large domestic floor plates, served stairs and rooms behind a single threshold."""

import argparse
import json
from collections import Counter, defaultdict
from dataclasses import dataclass
from pathlib import Path
from statistics import median

from attached_home_routes import components, read_edges
from building_inventory import (
    CELL_TILES,
    area,
    coverage_bounds,
    quantiles,
    read_buildings,
    row_mask,
)
from fringe_building_inventory import indoor_records
from fringe_door_inventory import load_tile_properties, selected_stacks
from housing_access_inventory import domestic_programs
from mixed_use_inventory import (
    STAIRS,
    Room,
    address_rooms,
    exterior_context,
    legacy_resolver,
    offset,
)
from shapely import STRtree


def stair_endpoints(tiles, owners):
    """A complete aligned flight must have two supported endpoints and an owned landing."""
    flights = defaultdict(list)
    for top, flags in tiles.treads.items():
        for (dx, dy), (bot, mid, tip) in STAIRS.items():
            if tip not in flags:
                continue
            middle, base = offset(top, -dx, -dy), offset(top, -2 * dx, -2 * dy)
            lower, upper = offset(top, -3 * dx, -3 * dy), offset(top, dx, dy, 1)
            upper_room = owners.get(upper, ())
            if (
                mid not in tiles.treads.get(middle, ())
                or bot not in tiles.treads.get(base, ())
                or lower not in tiles.supported
                or upper not in tiles.supported
                or len(upper_room) != 1
            ):
                continue
            owner = next(iter(upper_room))[0]
            if len(owners.get(lower, ())) > 1 or any(
                room[0] != owner
                for point in [top, middle, base, lower]
                for room in owners.get(point, ())
            ):
                continue
            flights[owner].append((lower, upper))
    return flights


def street_reach(walk, flights, street, walls):
    stairs = defaultdict(set)
    for lo, up in flights:
        stairs[lo].add(up)
        stairs[up].add(lo)
    reached, pending = set(street), list(street)
    while pending:
        at = pending.pop()
        adjacent = [offset(at, dx, dy) for dx, dy in ((0, 1), (1, 0), (0, -1), (-1, 0))]
        adjacent.extend(stairs.get(at, ()))
        for to in adjacent:
            if (
                to in walk
                and to not in reached
                and tuple(sorted((at, to))) not in walls
            ):
                reached.add(to)
                pending.append(to)
    return reached


def bed_furnishings(install, root, owners):
    props = load_tile_properties(install / "media/tile_definitions")
    # Require the bed flag and a literal bed item designation; a couch or
    # restable chair can carry a sleeping quality but does not satisfy this test.
    beds = {
        n
        for n, flags in props.items()
        if b"bed" in flags and flags.get(b"CustomName") in (b"Bed", b"Beds")
    }
    stacks = list(selected_stacks(root, set(owners), Counter()))
    names = {n for _, stack in stacks for n in stack}
    aliases = legacy_resolver(
        install / "projectzomboid.jar", str(install / "jre64/bin/java.exe"), "javac"
    )(names)
    return {at for at, stack in stacks if any(aliases.get(n, n) in beds for n in stack)}


@dataclass
class Suite:
    cells: set
    whole_rooms: set
    bedrooms: set
    bathrooms: set
    bed_in_living_room: bool

    def classification(self):
        if self.bedrooms:
            return "named_bedroom"
        if self.bed_in_living_room:
            return "living_with_explicit_bed"
        return "living_without_explicit_bed"


def summarize_suite_sizes(samples):
    groups = defaultdict(list)
    for category, size, rooms in samples:
        groups[category].append((size, rooms))
    results = {}
    for category, group in sorted(groups.items()):
        sizes = [size for size, _ in group]
        by_label = defaultdict(list)
        for _, rooms in group:
            for label, room_size in rooms:
                by_label[label].append(room_size)
        results[category] = {
            "suites": len(group),
            "total_supported_cells": sum(sizes),
            "suite_supported_cells_q10_50_90_99": quantiles(sizes),
            "whole_rooms_by_label": {
                label: {"count": len(values), "median_supported_cells": median(values)}
                for label, values in sorted(by_label.items())
            },
        }
    return results


def private_areas(candidates, walk, room_at, labels, solidfloor):
    supported = walk & solidfloor
    private, sleep_supported = set(), set()
    samples = []
    for suite in candidates:
        if not private.isdisjoint(suite.cells):
            raise ValueError("Distinct accepted kitchen groups overlap on one storey")
        private.update(suite.cells)
        cells = supported & suite.cells
        category = suite.classification()
        if category != "living_without_explicit_bed":
            sleep_supported.update(cells)
        counts = Counter(room_at[p] for p in cells)
        rooms = [(labels[r], counts[r]) for r in suite.whole_rooms]
        samples.append((category, len(cells), rooms))
    private_supported = private & supported
    return {
        "supported_cells": len(supported),
        "accepted_suite_union_supported_cells": len(private_supported),
        "supported_cells_outside_accepted_suites": len(supported - private_supported),
        "named_bedroom_or_living_bed_suite_union_supported_cells": len(sleep_supported),
        "supported_cells_outside_named_bedroom_or_living_bed_suites": len(
            supported - sleep_supported
        ),
        "tread_only_cells_on_plate": len(walk - supported),
        "tread_only_cells_in_accepted_suites": len(private - private_supported),
        "by_suite_class": summarize_suite_sizes(samples),
    }, samples


def single_threshold_candidates(walk, room_at, labels, roots, reached, tiles, bed_tiles):
    """Cut one ordinary door edge and count enclosed same-floor domestic room groups."""
    closed = components(walk, tiles.door | tiles.wall, {})
    node = {at: i for i, part in enumerate(closed) for at in part}
    public = {node[at] for at in roots if at in node}
    street_served = {node[at] for at in roots & reached if at in node}
    uses = [{room_at[point] for point in part} for part in closed]
    bed_nodes = {
        node[at] for at in walk & bed_tiles if labels[room_at[at]] == "livingroom"
    }
    nodes_by_room = defaultdict(set)
    for node_id, rooms in enumerate(uses):
        for room in rooms:
            nodes_by_room[room].add(node_id)
    graph = [set() for _ in closed]
    for a, b in tiles.door:
        if a in node and b in node and node[a] != node[b]:
            i, j = node[a], node[b]
            graph[i].add((j, a, b))
            graph[j].add((i, a, b))

    def flood(start, skip):
        out, stack = {start}, [start]
        while stack:
            for dest, a, b in graph[stack.pop()]:
                if dest not in out and (a, b) != skip:
                    out.add(dest)
                    stack.append(dest)
        return out

    candidates = {}
    for origin, neighbors in enumerate(graph):
        for dest, a, b in neighbors:
            private = flood(origin, (a, b))
            if (
                dest in private
                or public & private
                or not street_served.intersection(flood(dest, (a, b)))
            ):
                continue
            rooms = set().union(*(uses[n] for n in private))
            kitchens = [r for r in rooms if labels[r] == "kitchen"]
            beds = {
                r
                for r in rooms
                if labels[r] in ("bedroom", "kidsbedroom")
                and nodes_by_room[r] <= private
            }
            baths = {
                r
                for r in rooms
                if labels[r] == "bathroom" and nodes_by_room[r] <= private
            }
            living = any(
                labels[r] == "livingroom" and nodes_by_room[r] <= private for r in rooms
            )
            if (
                len(kitchens) != 1
                or not nodes_by_room[kitchens[0]] <= private
                or not (beds or living)
                or not baths
            ):
                continue
            # Several nested single doors can isolate the same kitchen.
            (kitchen,) = kitchens
            size = sum(len(closed[n]) for n in private)
            if kitchen not in candidates or size > len(candidates[kitchen].cells):
                candidates[kitchen] = Suite(
                    set().union(*(closed[n] for n in private)),
                    {r for r in rooms if nodes_by_room[r] <= private},
                    beds,
                    baths,
                    bool(private & bed_nodes),
                )
    return list(candidates.values())


def summarize_thresholds(suites, walk, room_at, labels, solidfloor):
    areas, samples = private_areas(suites, walk, room_at, labels, solidfloor)
    return {
        "kitchens_in_single_threshold_suites": sum(bool(s.bedrooms) for s in suites),
        "additional_living_kitchen_bath_suites_without_named_bedroom": sum(
            not s.bedrooms for s in suites
        ),
        "of_additional_suites_with_explicit_bed_in_living_room": sum(
            not s.bedrooms and s.bed_in_living_room for s in suites
        ),
        "suite_bedroom_rooms": len(set().union(*(s.bedrooms for s in suites))),
        "suite_bathroom_rooms": len(
            set().union(*(s.bathrooms for s in suites if s.bedrooms))
        ),
        "suite_supported_cells_q10_50_90_99": quantiles(
            [len(s.cells) for s in suites if s.bedrooms]
        ),
        "private_areas": areas,
    }, samples


def audit(install, name, observe_floor=None):
    root = install / "media/maps" / name
    domestic, headers, census, _ = domestic_programs(root)
    selected = {k: v for k, v in domestic.items() if v[1] >= 20}
    all_counts = []
    additional = {}
    for path in sorted(root.glob("*.lotheader")):
        ox, oy = (int(v) * CELL_TILES for v in path.stem.split("_"))
        for index, record in enumerate(read_buildings(path, normalize_names=False)):
            kitchens = sum(
                label == "kitchen" and z >= 0 and bool(rects)
                for label, z, rects, _ in record
            )
            all_counts.append(kitchens)
            key = ox, oy, index
            if kitchens >= 20 and key not in selected:
                rooms = [
                    Room(label, z, rects)
                    for label, z, rects, _ in record
                    if rects and label != "emptyoutside"
                ]
                additional[key] = rooms, kitchens, None
    if len(all_counts) != census["building_records"]:
        raise ValueError("Full kitchen census did not cover every building record")
    all_large = selected | additional
    owners, labels = address_rooms(all_large)
    bed_tiles = bed_furnishings(install, root, owners)
    requested = set(owners)
    for point in owners:
        if point[2] > 0:
            for k in range(1, 5):
                requested.update((offset(point, k, 0, -1), offset(point, 0, k, -1)))
    tiles, coverage = read_edges(install, root, requested)
    flights = stair_endpoints(tiles, owners)
    _, indoor = indoor_records(root)
    grade = STRtree([r[1] for r in indoor])
    per_level = defaultdict(dict)
    for p, ids in owners.items():
        if len(ids) == 1:
            (room,) = ids
            per_level[room[0], p[2]][p] = room
    records, other_records = [], []
    for key, (rooms, kitchens, _) in sorted(
        all_large.items(), key=lambda item: (item[1][1], item[0])
    ):
        floors, building_samples = [], []
        available = {r.level for r in rooms if r.level >= 0}
        building_walk = {
            p
            for z in available
            for p in per_level[key, z]
            if p in tiles.supported or p in tiles.treads
        }
        street = set()
        for a, b in tiles.door:
            if a[2] == 0:
                for inside, outside in ((a, b), (b, a)):
                    if (
                        inside in building_walk
                        and outside not in per_level[key, 0]
                        and exterior_context(outside, grade) is not None
                    ):
                        street.add(inside)
        reached = street_reach(building_walk, flights[key], street, tiles.wall)
        for z in sorted(available):
            storey = [r for r in rooms if r.level == z]
            mask = row_mask(rect for r in storey for rect in r.rectangles)
            x, y, x1, y1 = coverage_bounds({z: mask})
            counts = Counter(r.label for r in storey)
            lower = [lo for lo, up in flights[key] if lo[2] == z]
            upper = [up for lo, up in flights[key] if up[2] == z]
            room_at = per_level[key, z]
            walk = {p for p in room_at if p in tiles.supported or p in tiles.treads}
            roots = set(lower) | set(upper) | street
            candidates = single_threshold_candidates(
                walk, room_at, labels, roots, reached, tiles, bed_tiles
            )
            if observe_floor is not None:
                observe_floor(key, kitchens, z, candidates, room_at, labels, tiles, street if z == 0 else upper)
            suites, samples = summarize_thresholds(candidates, walk, room_at, labels, tiles.supported)
            building_samples.extend(samples)
            floors.append(
                {
                    "level": z,
                    "width_depth_sorted": sorted((x1 - x, y1 - y)),
                    "labeled_union_cells": area(mask),
                    "supported_unique_room_cells": len(walk),
                    "bounding_rect_fill_percent": round(
                        100 * area(mask) / ((x1 - x) * (y1 - y)), 2
                    ),
                    "kitchen": counts["kitchen"],
                    "bedroom": counts["bedroom"],
                    "kidsbedroom": counts["kidsbedroom"],
                    "bathroom": counts["bathroom"],
                    "departing_flights": len(lower),
                    "arriving_flights": len(upper),
                    "distinct_named_departure_rooms": len(
                        {room_at[at] for at in lower if at in room_at}
                    ),
                    "distinct_named_landing_rooms": len(
                        {room_at[at] for at in upper if at in room_at}
                    ),
                    "grade_entry_squares": len(street) if z == 0 else 0,
                    "street_reachable_supported_cells": len(walk & reached),
                    **suites,
                }
            )
        group = records if key in selected else other_records
        group.append(
            {
                "kitchens": kitchens,
                "floors": floors,
                "private_areas_by_suite_class": summarize_suite_sizes(building_samples),
                "single_threshold_suites": sum(
                    f["kitchens_in_single_threshold_suites"] for f in floors
                ),
                "additional_living_kitchen_bath_suites_without_named_bedroom": sum(
                    f["additional_living_kitchen_bath_suites_without_named_bedroom"]
                    for f in floors
                ),
                "of_additional_suites_with_explicit_bed_in_living_room": sum(
                    f["of_additional_suites_with_explicit_bed_in_living_room"]
                    for f in floors
                ),
            }
        )
    plates = [floor for r in records for floor in r["floors"] if floor["kitchen"]]
    return {
        "map": name,
        "headers": headers,
        "all_building_records": census["building_records"],
        "unrestricted_building_records_with_20_plus_kitchens": sum(
            n >= 20 for n in all_counts
        ),
        "unrestricted_building_records_with_50_plus_kitchens": sum(
            n >= 50 for n in all_counts
        ),
        "maximum_named_nonnegative_storey_kitchens_in_any_record": max(all_counts),
        "records_with_20_plus_named_kitchens": len(records),
        "records_with_50_plus_named_kitchens": sum(
            r["kitchens"] >= 50 for r in records
        ),
        "coverage": coverage,
        "ambiguous_room_cells_excluded": sum(len(v) > 1 for v in owners.values()),
        "kitchen_bearing_floor_count": len(plates),
        "kitchen_bearing_floor_quantiles": {
            k: quantiles([f[k] for f in plates])
            for k in (
                "kitchen",
                "labeled_union_cells",
                "supported_unique_room_cells",
                "bounding_rect_fill_percent",
            )
        },
        "method": "Records contain named bedroom, bathroom and kitchen rooms across nonnegative storeys. A suite candidate contains exactly one whole kitchen and at least one whole bedroom and bathroom on a supported labeled storey behind a single ordinary swing-door cut. The other side reaches a stair approach, landing or grade doorway connected through the building to an exterior grade entrance. Each kitchen is counted once. Dual-entry, cross-floor, or unlabeled units can be missed. Furniture, locks, occupants, elevators and outdoor detours are omitted. Square counts measure the indoor map, not zoning floor area.",
        "additional_selection": "Also test every other record with at least 20 kitchens. A living/kitchen/bath group enclosed by one threshold and served by stairs can indicate a studio layout. As a separate test, count these groups containing an explicitly flagged bed tile named Bed or Beds inside the living room. Furniture does not declare an address or occupancy.",
        "private_area_method": "Count distinct cells with solidfloor support and exactly one room owner on each nonnegative storey. The disjointness of every pair of accepted kitchen groups is checked before taking their union. The remainder includes circulation and any unassigned rooms. Treads lacking solidfloor are reported separately. Whole-room areas count solidfloor cells of source-labeled rooms whose entire walkable component membership is private. Suite quantiles use the lower ordered observation at p*(n-1)/100. Room medians average the middle pair for an even sample. Living-room bed evidence is reported separately from named bedrooms.",
        "records": records,
        "other_large_records_outside_exact_domestic_selection": other_records,
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("installation", type=Path)
    cli.add_argument("--map", default="Muldraugh, KY")
    args = cli.parse_args()
    print(json.dumps(audit(args.installation.resolve(), args.map), indent=2))
