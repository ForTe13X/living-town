"""Trace street-to-bedroom access before and after closing grade-level commercial thresholds.

Run with Python, Shapely 2, numpy, javac, and an owner's installation.
The output contains aggregate observations only.
"""
import argparse
import json
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from itertools import pairwise
from pathlib import Path
from time import perf_counter

import numpy as np
from attached_home_routes import Edges, wall_flags
from building_inventory import CELL_TILES, read_buildings
from building_program_reuse import classify
from dual_core_apartment import distances, edge
from fringe_building_inventory import indoor_records
from fringe_door_inventory import (
    DIRECTIONS,
    load_tile_properties,
    read_lot_dictionary,
    selected_stacks,
    swing_kind,
)
from hotel_stair_routes import packed_squares
from large_home_plates import stair_endpoints
from mixed_use_inventory import (
    BEDROOM,
    CIRCULATION,
    DOMESTIC,
    FOOD,
    RETAIL,
    STAIRS,
    Room,
    address_rooms,
    legacy_resolver,
    offset,
    road_context,
)
from shapely import STRtree, box, intersects_xy

CARDINALS = ((-1, 0), (1, 0), (0, -1), (0, 1))
COMMERCIAL = FOOD | RETAIL
RESIDENTIAL = CIRCULATION | DOMESTIC
STAIR_FLAGS = {flag for flight in STAIRS.values() for flag in flight}
SCENARIOS = (
    "ordinary_doors_open", "commercial_doors_closed", "commercial_grade_removed",
    "grade_entry_requires_swing", "swing_entry_and_commercial_grade_removed",
    "residential_circulation_only", "residential_with_indoor_grade_stairs",
    "residential_via_direct_exterior_stairs", "no_vertical_links",
)


@dataclass
class Case:
    address: tuple
    rooms: list
    complete_upper: bool
    grade_business: str
    bounds: tuple


def select_cases(root, halo):
    selected = []
    for header in sorted(root.glob("*.lotheader")):
        x, y = (int(c) * CELL_TILES for c in header.stem.split("_"))
        for index, record in enumerate(read_buildings(header)):
            floors = defaultdict(list)
            rooms = []
            for name, z, rects, _ in record:
                if z < 0 or not rects:
                    continue
                if name != "emptyoutside":
                    floors[z].append((name, rects))
                if name != "emptyoutside" or z > 0:
                    rooms.append(Room(name, z, rects))
            if 0 not in floors or classify(floors) != "sleeping_with_grade_sales_or_food":
                continue
            labels = {z: {n for n, _ in contents} for z, contents in floors.items()}
            complete = any(z > 0 and names & BEDROOM and {"kitchen", "bathroom"} <= names
                           for z, names in labels.items())
            retail, food = bool(labels[0] & RETAIL), bool(labels[0] & FOOD)
            business = "sales_and_food" if retail and food else "sales" if retail else "food"
            rectangles = [r for room in rooms for r in room.rectangles]
            bounds = (x + min(i for i, _, _, _ in rectangles) - halo,
                      y + min(j for _, j, _, _ in rectangles) - halo,
                      x + max(i + w for i, _, w, _ in rectangles) + halo,
                      y + max(j + h for _, j, _, h in rectangles) + halo)
            selected.append(Case((x, y, index), rooms, complete, business, bounds))
    return selected


@dataclass(frozen=True)
class Sprite:
    support: bool
    blocked: bool
    treads: frozenset
    doors: frozenset
    excluded: frozenset
    walls: frozenset


def decode_sprites(install, root, cases):
    headers = set()
    for case in cases:
        x0, y0, x1, y1 = case.bounds
        for x in range((x0-1)//CELL_TILES, (x1+1)//CELL_TILES+1):
            for y in range((y0-1)//CELL_TILES, (y1+1)//CELL_TILES+1):
                headers.add(root/f"{x}_{y}.lotheader")
    names = {n for p in headers if p.is_file() for n in read_lot_dictionary(p)[0] if n}
    bundled_java = install / "jre64/bin/java.exe"
    java = str(bundled_java) if bundled_java.is_file() else "java"
    aliases = legacy_resolver(install / "projectzomboid.jar", java, "javac")(names)
    props = load_tile_properties(install/"media/tile_definitions")
    by_axis = {k: wall_flags(k[-1:]) for k in DIRECTIONS}
    result = {}
    for name in names:
        fixed = aliases.get(name, name)
        if fixed not in props:
            continue
        flags = props[fixed].keys()
        axis = swing_kind(fixed, props)
        doors = frozenset([axis]) if axis else frozenset()
        declared = flags & DIRECTIONS.keys()
        result[name] = Sprite(b"solidfloor" in flags,
                              b"water" in flags or (not declared and bool(flags & {b"solid", b"solidtrans"})),
                              frozenset(flags & STAIR_FLAGS), doors, frozenset(declared - doors),
                              frozenset(k for k, mask in by_axis.items() if flags & mask))
    return result


def read_geometry(root, case, owners, sprites, counts):
    x0, y0, x1, y1 = case.bounds
    requested = packed_squares(owners)
    requested.update((x, y, 0) for x in range(x0, x1+1) for y in range(y0, y1+1))
    # North/west edges are serialized on one specific side of each cell.
    requested.update(offset(p, d, 1-d) for p in tuple(requested) if p[2] > 0 for d in (0, 1))
    result, blocked = Edges(), set()
    for p, names in selected_stacks(root, requested, counts):
        layers = [sprites[n] for n in names if n in sprites]
        unknown = any(n and n not in sprites for n in names)
        if unknown:
            counts["nonempty_stacks_with_unresolved_sprite"] += 1
        if any(s.support for s in layers):
            result.supported.add(p)
        if unknown or any(s.blocked for s in layers):
            blocked.add(p)
        stairs = frozenset().union(*(s.treads for s in layers))
        if stairs:
            result.treads[p] = stairs
        for axis, (dx, dy) in DIRECTIONS.items():
            ordinary = sum(axis in s.doors for s in layers)
            boundary = edge(p, offset(p, dx, dy))
            if any(axis in s.excluded for s in layers) or ordinary > 1:
                result.wall.add(boundary)
                counts["unsupported_or_ambiguous_door_edges_blocked"] += 1
            elif ordinary:
                result.door.add(boundary)
            elif any(axis in s.walls for s in layers):
                result.wall.add(boundary)
    return result, blocked


def centers_in_polygons(index, bounds):
    x0, y0, x1, y1 = bounds
    mask = np.zeros((y1-y0, x1-x0), dtype=bool)
    for i in index.query(box(*bounds)):
        poly = index.geometries[i]
        left, top, right, bottom = poly.bounds
        a, b = max(x0, int(np.floor(left))), max(y0, int(np.floor(top)))
        c, d = min(x1, int(np.ceil(right))), min(y1, int(np.ceil(bottom)))
        if a < c and b < d:
            mask[b-y0:d-y0, a-x0:c-x0] |= intersects_xy(
                poly, np.arange(a, c)[None, :] + .5, np.arange(b, d)[:, None] + .5)
    return mask


@dataclass
class Network:
    nodes: set
    street: set
    barriers: set
    outdoor_links: list
    flights: list
    commercial: set
    domestic: set
    commercial_doors: set
    doorless_exterior: set
    targets: dict
    thresholds: set
    outdoor_portals: set = field(default_factory=set)
    stair_runs: dict = field(default_factory=dict)


@dataclass
class StairRun:
    commercial: bool
    residential: bool
    wholly_outdoors_at_grade: bool
    wholly_indoors_at_grade: bool
    boundaries: set


def reach(network, scenario):
    walk = network.nodes
    barriers = network.barriers
    residential = scenario.startswith("residential_")
    remove_commercial = residential or scenario in (
        "commercial_grade_removed", "swing_entry_and_commercial_grade_removed")
    if scenario == "commercial_doors_closed":
        barriers = barriers | network.commercial_doors
    if remove_commercial:
        walk = walk - network.commercial
    if residential:
        walk = network.domestic
    if residential or scenario in ("grade_entry_requires_swing", "swing_entry_and_commercial_grade_removed"):
        barriers = barriers | network.doorless_exterior
    if scenario == "residential_via_direct_exterior_stairs":
        walk = {p for p in walk if p[2] > 0 or p in network.outdoor_portals}
    flights = []
    for lower, upper in network.flights:
        run = network.stair_runs[lower, upper]
        if scenario == "no_vertical_links" or not run.boundaries.isdisjoint(barriers):
            continue
        if (remove_commercial and run.commercial) or (residential and not run.residential):
            continue
        if lower[2] == 0 and (
            (scenario == "residential_with_indoor_grade_stairs" and not run.wholly_indoors_at_grade)
            or (scenario == "residential_via_direct_exterior_stairs" and not run.wholly_outdoors_at_grade)
        ):
            continue
        flights.append((lower, upper))
    links = network.outdoor_links + flights
    reached = distances(network.street, walk, barriers, links)
    rooms = {room for p, room in network.targets.items() if p in reached}
    # Verify the approach without using any upper sleeping room as a passage.
    outside_bedrooms = distances(network.street, walk - network.targets.keys(), barriers, links)
    thresholds = {(inside, outside) for inside, outside in network.thresholds
                  if inside in walk and outside in outside_bedrooms and edge(inside, outside) not in barriers}
    return rooms, thresholds


def outdoor_components(outdoors, road_starts, portals, barriers):
    road_reached = set(distances(road_starts, outdoors, barriers))
    public_starts = portals & road_reached
    remaining = portals - road_reached
    links = []
    while remaining:
        p = next(iter(remaining))
        same = remaining.intersection(distances([p], outdoors, barriers))
        links.extend((p, q) for q in same if q != p)
        remaining -= same
    return public_starts, links


def network_for(case, owners, labels, tiles, blocked, grade, roads):
    x0, y0, x1, y1 = case.bounds
    solid = tiles.supported - blocked - tiles.treads.keys()
    # Skip overlapping indoor definitions. An explicitly owned outdoor upper
    # floor can carry a gallery or landing, but cannot become a bedroom.
    room_at = {}
    for p, room_ids in owners.items():
        indoor = [r for r in room_ids if labels[r] != "emptyoutside"]
        if len(indoor) == 1:
            room_at[p] = indoor[0]
        elif not indoor and len(room_ids) == 1:
            room_at[p] = next(iter(room_ids))
    inside = solid & room_at.keys()
    global_grade = centers_in_polygons(grade, case.bounds)
    road_mask = centers_in_polygons(roads, case.bounds)
    outdoors = {p for p in solid if p[2] == 0 and x0 <= p[0] < x1 and y0 <= p[1] < y1
                and not global_grade[p[1]-y0, p[0]-x0]}
    starts = {p for p in outdoors if road_mask[p[1]-y0, p[0]-x0]}
    named = {p: labels[room_at[p]] for p in inside}
    commercial = {p for p in inside if p[2] == 0 and named[p] in COMMERCIAL}
    targets = {p: room_at[p] for p in inside if p[2] > 0 and named[p] in BEDROOM}
    portals, unmarked, exterior_doors, interior_commercial, closure = set(), set(), set(), set(), set()
    thresholds = set()
    for p in inside:
        for dx, dy in CARDINALS:
            q = offset(p, dx, dy)
            e = edge(p, q)
            if e in tiles.wall:
                continue
            if p[2] == 0 and q in outdoors:
                portals.add(q)
                if e in tiles.door:
                    exterior_doors.add((p, q))
                else:
                    unmarked.add(e)
            if q not in outdoors and q not in inside:
                continue
            if p in commercial and room_at[p] != room_at.get(q) and e in tiles.door:
                closure.add(e)
                if q in inside:
                    interior_commercial.add(e)
            if p in targets and q in inside and q not in targets and e in tiles.door:
                thresholds.add((p, q))
    # Resolve ordinary-inside versus emptyoutside overlap before accepting the
    # upper landing. Every endpoint is supported and each of the three treads exists.
    assigned = {p: {r} for p, r in room_at.items()}
    runs = {}
    def on_exterior_grade(point):
        x, y, level = point
        return level == 0 and x0 <= x < x1 and y0 <= y < y1 and not global_grade[y-y0, x-x0]

    for a, b in stair_endpoints(tiles, assigned)[case.address]:
        if b not in inside or (a not in inside and a not in outdoors):
            continue
        dx, dy = (b[0] - a[0]) // 4, (b[1] - a[1]) // 4
        trace = [offset(a, dx*i, dy*i) for i in range(4)]
        trace_labels = [labels.get(room_at.get(p)) for p in trace]
        outside = [on_exterior_grade(p) for p in trace]
        if any(label is None and not exterior for label, exterior in zip(trace_labels, outside)):
            continue
        # Check the three horizontal transitions on the lower flight and the lip
        # into its upper landing. The intermediate stair cells are never generic
        # horizontal shortcuts. Lower commercial doors also close on a stair run.
        segments = list(pairwise(trace))
        segments.append((offset(trace[-1], 0, 0, 1), b))
        boundaries = {edge(p, q) for p, q in segments}
        if not tiles.wall.isdisjoint(boundaries) or any(p in blocked for p in trace):
            continue
        if a[2] == 0:
            for i, (p, q) in enumerate(segments[:3]):
                boundary = edge(p, q)
                if outside[i] != outside[i + 1] and boundary not in tiles.door:
                    unmarked.add(boundary)
                touches_commercial = trace_labels[i] in COMMERCIAL or trace_labels[i + 1] in COMMERCIAL
                if boundary in tiles.door and room_at.get(p) != room_at.get(q) and touches_commercial:
                    closure.add(boundary)
                    if not outside[i] and not outside[i + 1]:
                        interior_commercial.add(boundary)
        runs[a, b] = StairRun(
            a[2] == 0 and any(label in COMMERCIAL for label in trace_labels),
            all(exterior or label in RESIDENTIAL or label == "emptyoutside"
                for label, exterior in zip(trace_labels, outside)),
            all(outside), a[2] == 0 and not any(outside), boundaries,
        )
    flights = list(runs)
    portals.update(a for a, _ in flights if a in outdoors)
    street, links = outdoor_components(outdoors, starts, portals, tiles.wall)
    network = Network(inside | portals, street, tiles.wall, links, flights, commercial,
                      portals | {p for p in inside if named[p] in RESIDENTIAL or named[p] == "emptyoutside"},
                      closure, unmarked, targets, thresholds, portals, runs)
    counts = Counter({
        "records": 1, "upper_bedroom_defs": sum(room.level > 0 and room.label in BEDROOM for room in case.rooms),
        "upper_bedroom_defs_with_clear_supported_tiles": len(set(targets.values())),
        "ordinary_upper_sleeping_thresholds": len(thresholds),
        "records_with_supported_mapped_road_starts": int(bool(starts)),
        "records_with_road_connected_grade_exterior_portal_or_stair": int(bool(street)),
        "grade_exterior_swing_edges": len(exterior_doors),
        "grade_exterior_swing_edges_directly_reached_from_road": sum(q in street for _, q in exterior_doors),
        "grade_exterior_doorless_open_edges": len(unmarked),
        "commercial_exterior_swing_doors_closed": len(closure - interior_commercial),
        "commercial_interior_swing_doors_closed": len(interior_commercial),
        "supported_flights": len(flights), "supported_grade_flights": sum(a[2] == 0 for a, _ in flights),
        "grade_outdoor_flights_directly_reached_from_road": sum(
            a in street and run.wholly_outdoors_at_grade for (a, _), run in runs.items()),
        "records_with_supported_grade_flight": int(any(a[2] == 0 for a, _ in flights)),
        "records_with_road_connected_swing_into_commercial": int(any(
            q in street and p in commercial for p, q in exterior_doors)),
        "records_with_road_connected_swing_into_domestic_or_circulation": int(any(
            q in street and named[p] in RESIDENTIAL for p, q in exterior_doors)),
    })
    return network, counts


@dataclass
class Summary:
    geometry: Counter = field(default_factory=Counter)
    outcomes: dict = field(default_factory=lambda: defaultdict(Counter))
    records: Counter = field(default_factory=Counter)
    bedrooms: Counter = field(default_factory=Counter)
    stairs: Counter = field(default_factory=Counter)
    unresolved: Counter = field(default_factory=Counter)

    def add(self, counts, results, target_by_cell):
        self.geometry.update(counts)
        for name, (rooms, thresholds) in results.items():
            threshold_rooms = {target_by_cell[inside] for inside, _ in thresholds}
            assert threshold_rooms <= rooms
            self.outcomes[name].update({
                "reached_upper_bedroom_defs": len(rooms), "reached_supported_swing_thresholds": len(thresholds),
                "distinct_bedrooms_behind_reached_swing_thresholds": len(threshold_rooms),
                "records_with_at_least_one_reached_swing_threshold": int(bool(threshold_rooms)),
                "records_reaching_any_upper_bedroom": int(bool(rooms)),
                "records_reaching_all_labeled_upper_bedrooms": int(bool(rooms) and len(rooms) == counts["upper_bedroom_defs"]),
            })
        baseline, closed, bypass, confirmed, residential = (results[k][0] for k in (
            "ordinary_doors_open", "commercial_doors_closed", "commercial_grade_removed",
            "swing_entry_and_commercial_grade_removed", "residential_circulation_only"))
        assert closed <= baseline and bypass <= closed and confirmed <= bypass and residential <= confirmed
        assert not any(results["no_vertical_links"])
        indoors = results["residential_with_indoor_grade_stairs"][0]
        outside = results["residential_via_direct_exterior_stairs"][0]
        assert indoors | outside <= residential
        self.stairs.update({
            "bedrooms_with_both_kinds_of_witness": len(indoors & outside),
            "bedrooms_with_only_indoor_witness": len(indoors - outside),
            "bedrooms_with_only_direct_exterior_witness": len(outside - indoors),
            "bedrooms_requiring_another_or_mixed_stair_route": len(residential - indoors - outside),
        })
        self.bedrooms.update({
            "strict_residential_or_circulation_witness": len(residential),
            "confirmed_grade_entry_bypass_using_other_labels": len(confirmed - residential),
            "bypass_requiring_an_unmarked_grade_exterior_opening": len(bypass - confirmed),
            "commercial_floor_still_traversed_after_shutting_its_doors": len(closed - bypass),
            "requires_at_least_one_grade_commercial_swing_door": len(baseline - closed),
            "unreached_or_unsupported": counts["upper_bedroom_defs"] - len(baseline),
        })
        if not counts["upper_bedroom_defs"]:
            self.records["no_upper_sleeping_target"] += 1
        elif not baseline:
            self.records["no_baseline_upper_reach"] += 1
            if not counts["records_with_supported_mapped_road_starts"]:
                reason = "no_supported_mapped_road_in_halo"
            elif not counts["records_with_road_connected_grade_exterior_portal_or_stair"]:
                reason = "no_road_connected_grade_exterior_portal_or_stair"
            elif not counts["records_with_supported_grade_flight"]:
                reason = "no_verified_grade_flight"
            else:
                reason = "portal_and_grade_flight_exist_but_no_target_path"
            self.unresolved[reason] += 1
        elif bypass == baseline:
            self.records["all_baseline_reachable_bedrooms_bypass_grade_commercial"] += 1
        elif bypass:
            self.records["some_baseline_reachable_bedrooms_bypass_grade_commercial"] += 1
        else:
            self.records["all_baseline_routes_require_grade_commercial"] += 1

    def report(self):
        return {"geometry": self.geometry, "scenarios": self.outcomes,
                "record_classes": self.records, "upper_bedroom_classes": self.bedrooms,
                "strict_grade_stair_witnesses": self.stairs, "no_baseline_upper_reach": self.unresolved}


def audit(install, map_name, halo):
    if not 1 <= halo <= 128:
        raise ValueError("The outdoor halo must be 1–128 tiles.")
    started = perf_counter()
    install = install.resolve()
    root = install/"media/maps"/map_name
    cases = select_cases(root, halo)
    if not cases:
        raise ValueError("No non-lodging mixed sleeping and grade sales/food program was found.")
    _, buildings = indoor_records(root)
    grade = STRtree([r[1] for r in buildings])
    _, roads = road_context(root)
    sprites = decode_sprites(install, root, cases)
    coverage, summaries = Counter(), defaultdict(Summary)
    for case in cases:
        owners, labels = address_rooms({case.address: (case.rooms, set(), set())})
        tiles, blocked = read_geometry(root, case, owners, sprites, coverage)
        network, counts = network_for(case, owners, labels, tiles, blocked, grade, roads)
        results = {name: reach(network, name) for name in SCENARIOS}
        groups = ["all", "grade_" + case.grade_business]
        if case.complete_upper:
            groups.append("complete_upper_domestic")
        for group in groups:
            summaries[group].add(counts, results, network.targets)
    return {
        "scope": {
            "map": map_name, "halo_tiles": halo, "grade_interior_indexed": len(buildings),
            "room_allowlists": {
                "sleeping": sorted(BEDROOM), "grade_sales": sorted(RETAIL), "grade_food": sorted(FOOD),
                "residential": sorted(DOMESTIC), "circulation": sorted(CIRCULATION),
            },
            "population": (
                "BuildingDef with nonnegative bedroom/kidsbedroom and an exact grade sales or food-service "
                "room, after excluding motelroom. Each distinct upper sleeping RoomDef is one target. "
                "A second subgroup requires a bedroom, kitchen and bathroom on the same positive level."
            ),
            "street": (
                "Start on supported outdoor square centres covered by mapped primary/secondary/tertiary road "
                "polygons in the building halo. Exclude every known indoor grade footprint. An enclosed outdoor "
                "region may connect two exits of this building when a reachable route enters it."
            ),
            "packed_geometry": (
                "Static supported cells and ordinary swing doors. Windows, collision edges, fences, nonordinary "
                "door leaves, unresolved stacks, water, non-door solids and solidtrans obstruct travel. A flight "
                "requires three aligned treads, clear supported endpoints, and clear transitions across tread "
                "edges and the upper lip. Treads are traversed only along the flight. An explicitly owned upper "
                "emptyoutside gallery can support travel. Unassigned upper roofs, ladders, operating elevators, "
                "dynamic objects and runtime door locks are outside this structural model."
            ),
            "openings": (
                "Keep supported unbarred cardinal gaps, including doorless passages. Close supported ordinary "
                "doors between a grade sales/food RoomDef and any other room or outdoors. Removing every grade "
                "commercial cell also prevents passage through open-plan gaps and stairs in sales areas."
            ),
            "strict_witness": (
                "Require an ordinary exterior grade door or a verified outdoor stair. The residential witness "
                "also limits all owned rooms and treads to domestic/circulation labels and owned upper "
                "galleries. Its indoor-stair subset requires the lower endpoint and all three treads to be "
                "indoors for every grade flight used. Its direct exterior subset forbids entering any indoor "
                "grade cell and requires the entire lower run outdoors. A common hall may serve both programs. "
                "Legal exclusivity and occupancy are unobserved."
            ),
            "targets": (
                "Bedroom reach requires a clear supported cell in that bedroom. A threshold approach reaches "
                "an ordinary door into that bedroom from a supported non-sleeping owned cell without traversing "
                "any upper bedroom. Several thresholds may serve one room. Overlapping indoor definitions are "
                "excluded from routing. Geometry and stock counts are per selected building record."
            ),
        },
        "groups": {group: summary.report() for group, summary in summaries.items()},
        "packed_work": coverage, "elapsed_seconds": round(perf_counter() - started, 3),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("install", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--map", default="Muldraugh, KY")
    parser.add_argument("--halo", type=int, default=48)
    opts = parser.parse_args()
    report = audit(opts.install, opts.map, opts.halo)
    opts.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
