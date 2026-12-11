"""Trace public stair routes in a mixed-use hotel from an owner's installed map.

Usage: python tools/hotel_stair_routes.py INSTALL OUTPUT.json
Requires Shapely 2, javac on PATH and the installation's bundled Windows Java.
The report includes private map coordinates. The analysis only reads the installation.
"""

import argparse
import heapq
import itertools
import json
from collections import Counter, defaultdict, deque
from pathlib import Path

from attached_home_routes import components, read_edges
from dual_core_apartment import distances, edge
from fringe_building_inventory import indoor_records
from hotel_guest_plates import additional_exits, plate_measurements
from large_home_plates import stair_endpoints
from mixed_use_inventory import address_rooms, exterior_context, offset
from motel_access import (
    DIRECTIONS,
    GUEST_LABELS,
    furniture,
    lodging_records,
    measure_guest,
    room_ownership,
)
from shapely import STRtree

GROUND_PROGRAM = {"bar", "lobby", "restaurantdining_fancy", "restaurantkitchen_fancy"}
HALLS = {"hall", "hallway"}


def select_hotel(map_root, record_number=None):
    _, _, buildings = lodging_records(map_root)
    if record_number is not None:
        ordered = sorted(buildings)
        if not 1 <= record_number <= len(ordered):
            raise ValueError(f"Lodging record number must be in 1..{len(ordered)}")
        address = ordered[record_number - 1]
        return address, buildings[address]
    eligible = []
    for address, (rooms, _, _) in buildings.items():
        if GROUND_PROGRAM <= {r.label for r in rooms if r.level == 0}:
            count = sum(r.label in GUEST_LABELS for r in rooms)
            eligible.append((-count, address))
    if not eligible:
        raise ValueError("No lodging record has the required ground-floor room program")
    _, address = min(eligible)
    return address, buildings[address]


def packed_squares(owners):
    """Include the opposite side of boundaries and possible lower stair treads."""
    requested = set(owners)
    for point in owners:
        requested.update(offset(point, dx, dy) for dx, dy in DIRECTIONS)
        if point[2] > 0:
            for step in range(1, 5):
                requested.add(offset(point, step, 0, -1))
                requested.add(offset(point, 0, step, -1))
    return requested


def minimum_openings(starts, walk, tiles, flights):
    """Minimize doors opened, then distance. A complete flight counts as one step."""
    stairs = defaultdict(list)
    for lower, upper in flights:
        stairs[lower].append(upper)
        stairs[upper].append(lower)
    costs = {p: (0, 0) for p in starts & walk}
    parents = {}
    queue = [(0, 0, p) for p in costs]
    heapq.heapify(queue)
    while queue:
        doors, steps, current = heapq.heappop(queue)
        if costs[current] != (doors, steps):
            continue
        adjacent = [offset(current, dx, dy) for dx, dy in DIRECTIONS]
        for dest in adjacent + stairs[current]:
            boundary = edge(current, dest)
            if dest not in walk or boundary in tiles.wall:
                continue
            cost = (doors + (boundary in tiles.door), steps + 1)
            if dest not in costs or cost < costs[dest]:
                costs[dest] = cost
                parents[dest] = current
                heapq.heappush(queue, (*cost, dest))
    return costs, parents


def witness_route(guests, costs, parents, doors, label):
    reachable = [g for g in guests if g.entry[1] in costs]
    if not reachable:
        return None
    top = max(g.level for g in reachable)
    guest = min(
        (g for g in reachable if g.level == top),
        key=lambda g: (costs[g.entry[1]], g.entry[1], g.entry[0]),
    )
    path = [guest.entry[1]]
    while path[-1] in parents:
        path.append(parents[path[-1]])
    path.reverse()
    events = []
    for start, end in itertools.pairwise(path):
        if start[2] != end[2] or edge(start, end) in doors:
            events.append(
                {
                    "kind": "flight" if start[2] != end[2] else "door",
                    "from": start,
                    "to": end,
                    "from_room": label(start),
                    "to_room": label(end),
                }
            )
    return {
        "level": top,
        "start": path[0],
        "last_threshold_hall": path[-1],
        "guest_bay": guest.entry[0],
        "minimum_doors_then_steps": costs[path[-1]],
        "landings_and_gates": events,
    }


def minimum_door_cut(starts, targets, walk, tiles, flights):
    """Fewest public doors whose closure separates all lobby starts from all targets.

    Contract routes that are free with every door closed. Each physical door between
    components has unit capacity; parallel doorways count separately. A maximum flow
    then identifies the minimum cut. Replay its doors as walls on the tile graph.
    """
    if not (starts & walk) or not (targets & walk):
        return {
            "door_count": None,
            "reason": "No eligible public start or guest threshold",
        }
    group_at = {}
    closed = tiles.wall | tiles.door
    for point in sorted(walk):
        if point not in group_at:
            group = len(group_at)
            for member in distances([point], walk, closed, flights):
                group_at[member] = group
    origins = {group_at[p] for p in starts & walk}
    destinations = {group_at[p] for p in targets & walk}
    if origins & destinations:
        return {"door_count": None, "reason": "A target has a door-free route"}

    residual = defaultdict(Counter)
    public_doors = []
    for a, b in sorted(tiles.door):
        if a in walk and b in walk and group_at[a] != group_at[b]:
            u, v = group_at[a], group_at[b]
            residual[u][v] += 1
            residual[v][u] += 1
            public_doors.append((a, b))
    source, sink = -1, -2
    capacity = len(public_doors) + 1
    for group in origins:
        residual[source][group] = capacity
    for group in destinations:
        residual[group][sink] = capacity
    flow = 0
    while True:
        parents = {source: None}
        queue = deque([source])
        while queue and sink not in parents:
            node = queue.popleft()
            for neighbor, remaining in residual[node].items():
                if remaining and neighbor not in parents:
                    parents[neighbor] = node
                    queue.append(neighbor)
        if sink not in parents:
            break
        node = sink
        amount = capacity
        while node != source:
            parent = parents[node]
            amount = min(amount, residual[parent][node])
            node = parent
        node = sink
        while node != source:
            parent = parents[node]
            residual[parent][node] -= amount
            residual[node][parent] += amount
            node = parent
        flow += amount

    cut = [
        (a, b)
        for a, b in public_doors
        if (group_at[a] in parents) != (group_at[b] in parents)
    ]
    replay = distances(starts, walk, tiles.wall | set(cut), flights)
    if len(cut) != flow or targets & replay.keys():
        raise ValueError("Door cut failed to disconnect its targets in the tile graph")
    return {"door_count": flow, "doors": cut, "targets_reached_after_closure": 0}


def audit(install, map_name, measure_plates=False, record_number=None):
    map_root = install / "media/maps" / map_name
    address, building = select_hotel(map_root, record_number)
    owners, labels = address_rooms({address: building})
    rooms, indoor, ambiguous = room_ownership(owners, labels)
    tiles, coverage = read_edges(install, map_root, packed_squares(owners))
    grade = STRtree([record[1] for record in indoor_records(map_root)[1]])

    def label(point):
        if point in indoor:
            return labels[indoor[point]]
        if point[2] == 0 and exterior_context(point, grade) is not None:
            return "outside-grade"
        return "not-indoor"

    guest_cells = {
        p: room for p, room in indoor.items() if labels[room] in GUEST_LABELS
    }
    beds, items = furniture(install, map_root, guest_cells)
    closed = tiles.wall | tiles.door
    guests = [
        measure_guest(
            room, rooms, indoor, labels, ambiguous, tiles, closed, beds, items, label
        )
        for room in rooms
        if labels[room] in GUEST_LABELS
    ]
    pairs = [g for g in guests if g.entry and g.approach in HALLS]
    owners_with_bath = {indoor[g.entry[0]] for g in guests if g.entry}
    private_rooms = set(guest_cells.values())
    hall_neighbors = defaultdict(set)
    for a, b in tiles.door:
        for inside, outside in ((a, b), (b, a)):
            owner = guest_cells.get(inside)
            if owner is None:
                continue
            if (
                outside in indoor
                and labels[indoor[outside]] == "bathroom"
                and owner in owners_with_bath
            ):
                private_rooms.add(indoor[outside])
            if outside in indoor and labels[indoor[outside]] in HALLS:
                hall_neighbors[owner].add(outside)

    public = {
        p
        for p, room in indoor.items()
        if room not in private_rooms and p in tiles.supported and p not in tiles.treads
    }
    entries = [
        (p, q)
        for a, b in tiles.door
        for p, q in ((a, b), (b, a))
        if p in public
        and p[2] == 0
        and q in tiles.supported
        and label(q) == "outside-grade"
    ]
    street = {p for p, _ in entries}
    lobby = {p for p in street if label(p) == "lobby"}
    if record_number is None and not lobby:
        raise ValueError("Selected hotel has no supported exterior door into its lobby")
    # Explicitly requested specimens can have a grade-level common hall without a lobby.
    starts = lobby
    origin = "exterior doors into lobby"
    if record_number is not None and not starts:
        starts = street & {p for p in street if label(p) in HALLS}
        origin = "exterior doors into hall or hallway"
        if not starts:
            starts = street
            origin = "all non-guest supported grade entrances"
    flights = sorted(stair_endpoints(tiles, owners)[address])
    public_flights = [(a, b) for a, b in flights if a in public and b in public]
    elevator = {p for p in public if label(p) == "elevator"}
    stair_walk = public - elevator
    reach = {
        "all_ordinary_public_doors_open": distances(
            street, public, tiles.wall, public_flights
        ),
        "every_ordinary_public_door_shut": distances(
            street, public, closed, public_flights
        ),
        "all_open_without_any_elevator_labeled_cell": distances(
            street, stair_walk, tiles.wall, public_flights
        ),
        "all_open_without_any_vertical_link": distances(street, public, tiles.wall),
    }
    costs, parents = minimum_openings(starts, stair_walk, tiles, public_flights)
    witness = witness_route(pairs, costs, parents, tiles.door, label)
    approaches = {g.entry[1] for g in pairs}
    reached = reach["all_ordinary_public_doors_open"]
    landings = {point for flight in public_flights for point in flight}
    columns = defaultdict(list)
    for lower, upper in public_flights:
        columns[(lower[:2], upper[:2])].append((lower, upper))
    levels = sorted({p[2] for p in indoor})
    floors = []
    for level in levels:
        flat = {p for p in public if p[2] == level}
        thresholds = {p for p in approaches if p[2] == level}
        parts = components(flat, tiles.wall, {})
        serving_thresholds = sorted((p for p in parts if p & thresholds), key=min)
        unreached = flat - reached.keys()
        floors.append(
            {
                "level": level,
                "guest_labels": sum(g.level == level for g in guests),
                "verified_hall_approaches": len(thresholds),
                "minimum_opened_public_doors_from_lobby_histogram": dict(
                    sorted(
                        Counter(costs[p][0] for p in thresholds if p in costs).items()
                    )
                ),
                "covered_approaches": {
                    name: len(thresholds & visit.keys())
                    for name, visit in reach.items()
                },
                "approach_distances_from_any_exterior_grade_entry_open_public_doors_unit_cost_flights": sorted(
                    reached[p] for p in thresholds if p in reached
                ),
                "public_flat_cells": len(flat),
                "same_floor_public_open_components": len(parts),
                "approaches_per_component": [
                    len(p & thresholds) for p in serving_thresholds
                ],
                "stair_endpoints_per_such_component": [
                    len(p & landings) for p in serving_thresholds
                ],
                "unreached_public_flat_cells_open": len(unreached),
                "unreached_open_labels": dict(Counter(label(p) for p in unreached)),
                "elevator_label_rooms": len({indoor[p] for p in elevator & flat}),
                "supported_public_elevator_label_cells": len(elevator & flat),
                "verified_flights_departing": sum(
                    a[2] == level for a, b in public_flights
                ),
                "verified_flights_arriving": sum(
                    b[2] == level for a, b in public_flights
                ),
            }
        )
    result = {
        **(
            {
                "guest_plates": plate_measurements(rooms, indoor, labels, pairs, tiles),
                "additional_guest_exits": additional_exits(
                    install,
                    map_root,
                    rooms,
                    indoor,
                    labels,
                    pairs,
                    tiles,
                    ambiguous,
                    beds,
                    items,
                ),
            }
            if measure_plates
            else {}
        ),
        "selection": "Most guest-room labels among buildings containing the required grade program; "
        "ties go to the lowest building record address.",
        "required_ground_program": sorted(GROUND_PROGRAM),
        "record": address,
        "map": map_name,
        "packed_coverage": dict(coverage),
        "level_range": levels,
        "interior_overlap_rooms": len(ambiguous),
        "guest_labels": len(guests),
        "verified_pairs": len(pairs),
        "verified_hall_pairs_with_bed": sum(g.bed for g in pairs),
        "exterior_grade_entries": len(entries),
        "exterior_entry_labels": dict(Counter(label(p) for p, q in entries)),
        "complete_aligned_stair_flights": len(flights),
        "public_flights": len(public_flights),
        "distinct_public_stair_projections": len(columns),
        "by_column": [
            {
                "projection": projection,
                "lower_levels": sorted(a[2] for a, b in aligned),
                "endpoint_label_pairs": sorted(
                    {(label(a), label(b)) for a, b in aligned}
                ),
            }
            for projection, aligned in sorted(columns.items())
        ],
        "lobby_only_with_elevators_excluded_reach": len(approaches & costs.keys()),
        "guest_room_labels_with_reachable_indoor_hall_door_even_without_bath_pair": sum(
            bool(sides & costs.keys()) for sides in hall_neighbors.values()
        ),
        "highest_floor_lobby_witness": witness,
        "minimum_public_door_cut_from_lobby_to_all_hall_approaches_without_elevators": minimum_door_cut(
            starts, approaches, stair_walk, tiles, public_flights
        ),
        "verified_reach": {
            name: len(approaches & visit.keys()) for name, visit in reach.items()
        },
        "floors": floors,
        "method": "Walk supported indoor cardinal squares. Exclude treads from flat walking, guest rooms "
        "and the private bath of every complete guest-bath pair. A verified flight connects "
        "two supported landings through three aligned treads. Start inside physical exterior "
        "doors. Stop on the hall side of the guest threshold. Door counts exclude the street "
        "door and the guest's door. Furniture collision, locks and occupants are not modeled.",
    }

    if record_number is not None:
        result.pop("required_ground_program")
        result["record_number"] = record_number
        result["selection"] = "One-based lodging record in sorted header address order."
        result["public_starts"] = {"selection": origin, "count": len(starts)}
        for old, new in (
            ("highest_floor_lobby_witness", "highest_reachable_suite_route"),
            (
                "lobby_only_with_elevators_excluded_reach",
                "public_start_reach_without_elevators",
            ),
            (
                "minimum_public_door_cut_from_lobby_to_all_hall_approaches_without_elevators",
                "minimum_public_door_cut_without_elevators",
            ),
        ):
            result[new] = result.pop(old)
        for floor in floors:
            floor["minimum_opened_doors_from_selected_starts"] = floor.pop(
                "minimum_opened_public_doors_from_lobby_histogram"
            )
    return result


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument(
        "install",
        type=Path,
        help="Game installation containing media/ and projectzomboid.jar",
    )
    parser.add_argument("output", type=Path, help="Private output JSON path")
    parser.add_argument(
        "--map", default="Muldraugh, KY", help="Folder under media/maps"
    )
    parser.add_argument(
        "--plates",
        action="store_true",
        help="Measure suite geometry and reuse between consecutive floors",
    )
    parser.add_argument(
        "--lodging-record",
        type=int,
        help="One-based record number from motel_frontages.py, in stable address order",
    )
    args = parser.parse_args()
    report = audit(args.install.resolve(), args.map, args.plates, args.lodging_record)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(
        json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    print(
        f"Wrote {args.output} ({report['verified_pairs']} verified hall-side guest/bath pairs)"
    )


if __name__ == "__main__":
    main()
