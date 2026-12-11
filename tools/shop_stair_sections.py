"""Measure exterior street-to-flat stairs from installed room and packed tile data.

The primary JSON contains aggregate measurements. --private writes optional local
camera waypoints, shop doors and shortest physical routes for two examples.
"""

import argparse
import itertools
import json
from collections import Counter, defaultdict
from pathlib import Path
from statistics import median
from time import perf_counter

from building_inventory import CELL_TILES
from dual_core_apartment import distances, edge
from fringe_building_inventory import indoor_records
from fringe_door_inventory import (
    load_tile_properties,
    read_lot_dictionary,
    selected_stacks,
)
from mixed_use_after_hours import (
    CARDINALS,
    centers_in_polygons,
    decode_sprites,
    network_for,
    reach,
    read_geometry,
    select_cases,
)
from mixed_use_inventory import address_rooms, legacy_resolver, offset, road_context
from shapely import STRtree


def neighbors(p):
    return [offset(p, dx, dy) for dx, dy in CARDINALS]


def shortest_path(dist, dest, barriers, flights=()):
    """Reconstruct a deterministic path from a multi-source distance field."""
    path = [dest]
    leaps = defaultdict(list)
    for lo, up in flights:
        leaps[lo].append(up)
        leaps[up].append(lo)
    while dist[path[-1]]:
        at = path[-1]
        path.append(
            min(
                q
                for q in neighbors(at) + leaps[at]
                if dist.get(q) == dist[at] - 1 and edge(at, q) not in barriers
            )
        )
    return path[::-1]


def label_cells(owners, labels):
    names = {}
    for p, ids in owners.items():
        indoor = [room for room in ids if labels[room] != "emptyoutside"]
        if len(indoor) == 1:
            names[p] = labels[indoor[0]]
        elif not indoor and len(ids) == 1:
            names[p] = "emptyoutside"
    return names


def public_context(case, net, tiles, blocked, grade, roads):
    x0, y0, x1, y1 = case.bounds
    grade_mask = centers_in_polygons(grade, case.bounds)
    streets = centers_in_polygons(roads, case.bounds)
    outside = {
        p
        for p in tiles.supported - blocked - tiles.treads.keys()
        if p[2] == 0
        and x0 <= p[0] < x1
        and y0 <= p[1] < y1
        and not grade_mask[p[1] - y0, p[0] - x0]
    }
    start = {p for p in outside if streets[p[1] - y0, p[0] - x0]}
    road_dist = distances(start, outside, tiles.wall)
    shop_doors = {
        (inside, street)
        for a, b in net.commercial_doors
        for inside, street in ((a, b), (b, a))
        if inside in net.commercial and street in road_dist
    }
    # Select the ordinary grade sales entrance(s) with the shortest supported
    # outdoor walk to a mapped road. Differing tied frontage normals stay ambiguous.
    best = min((road_dist[q] for _, q in shop_doors), default=None)
    public_faces = {
        (q[0] - p[0], q[1] - p[1]) for p, q in shop_doors if road_dist[q] == best
    }
    return outside, road_dist, shop_doors, public_faces


def upper_foyer(landing, net, names, tiles):
    if names[landing] != "emptyoutside":
        return set(), [(0, names[landing], "direct_landing", landing)]
    gallery = {
        p for p in net.nodes if p[2] == landing[2] and names.get(p) == "emptyoutside"
    }
    walked = distances([landing], gallery, tiles.wall)
    entries = []
    for p, steps in walked.items():
        for q in neighbors(p):
            boundary = edge(p, q)
            if q in net.nodes and q not in gallery and boundary not in tiles.wall:
                entries.append(
                    (
                        steps + 1,
                        names[q],
                        "swing" if boundary in tiles.door else "unbarred",
                        q,
                    )
                )
    return set(walked), entries


def flight_side(foot, dx, dy, names, tiles):
    treads = [offset(foot, dx * i, dy * i) for i in (1, 2, 3)]
    barriers = tiles.wall | tiles.door
    contacts = []
    clearances = []
    for direction in (-1, 1):
        side = dy * direction, -dx * direction
        row = [offset(p, *side) for p in treads]
        contacts.append(
            sum(q in names and edge(p, q) in barriers for p, q in zip(treads, row))
        )
        # A recessed side counts only when a single side of all three treads
        # lies at the same offset from a physical edge of this grade interior.
        for clearance in range(5):
            faces = [
                offset(p, side[0] * clearance, side[1] * clearance) for p in treads
            ]
            walls = [offset(p, *side) for p in faces]
            if all(q in names and edge(p, q) in barriers for p, q in zip(faces, walls)):
                clearances.append(clearance)
                break
            if any(q in names for q in walls):
                break
    return max(contacts), min(clearances, default=None)


def storefront_orientation(dx, dy, faces):
    if not faces:
        return "no_road_reached_grade_sales_food_swing"
    if len(faces) != 1:
        return "ambiguous_tied_streetward_door_normals"
    nx, ny = next(iter(faces))
    dot = dx * nx + dy * ny
    return {
        0: "along_frontage",
        1: "perpendicular_rising_toward_front",
        -1: "perpendicular_rising_away",
    }[dot]


def position_relative_to_grade(foot, faces, indoor_grade):
    if len(faces) != 1:
        return "frontage_unresolved"
    nx, ny = next(iter(faces))
    projected = [x * nx + y * ny for x, y, _ in indoor_grade]
    at = foot[0] * nx + foot[1] * ny
    if at < min(projected):
        return "beyond_back_edge"
    if at > max(projected):
        return "beyond_front_edge"
    return "within_front_to_back_extent"


def grouped_lanes(flights, barriers):
    remaining = set(flights)
    groups = []
    while remaining:
        seed = min(remaining)
        remaining.remove(seed)
        group, pending = [seed], [seed]
        while pending:
            a, b = pending.pop()
            dx, dy = (b[0] - a[0]) // 4, (b[1] - a[1]) // 4
            for sign in (-1, 1):
                shift = dy * sign, -dx * sign
                other = offset(a, *shift), offset(b, *shift)
                run = [offset(a, i * dx, i * dy) for i in range(4)] + [b]
                if other in remaining and all(
                    edge(p, offset(p, *shift)) not in barriers for p in run
                ):
                    remaining.remove(other)
                    pending.append(other)
                    group.append(other)
        groups.append(group)
    return groups


def dimensions(points):
    return [max(p[i] for p in points) - min(p[i] for p in points) + 1 for i in (0, 1)]


def approach_lengths(foot, road_dist, origin_tiles, doors):
    # A mapped, supported road tile is a lower bound even when a fence or
    # neighbouring building prevents walking straight to the nearest one.
    direct = min(abs(foot[0] - x) + abs(foot[1] - y) for x, y, _ in origin_tiles)
    entry = min((road_dist[q] for _, q in doors), default=None)
    depths = {
        (foot[0] - p[0]) * (p[0] - q[0]) + (foot[1] - p[1]) * (p[1] - q[1])
        for p, q in doors
        if road_dist[q] == entry
    }
    return {
        "nearest_road_manhattan_steps": direct,
        "road_to_foot_detour_steps": road_dist[foot] - direct,
        "road_to_nearest_shopping_entrance_outside": entry,
        "toe_depth_from_nearest_sales_threshold": next(iter(depths))
        if len(depths) == 1
        else None,
    }


def describe_case(case, net, names, tiles, context):
    outside, road_dist, doors, faces = context
    origin_tiles = [p for p, steps in road_dist.items() if steps == 0]
    indoor_grade = {p for p in names if p[2] == 0}
    higher = {p for p in net.domestic if p[2] > 0}
    high_flights = [
        (a, b) for (a, b), run in net.stair_runs.items() if a[2] > 0 and run.residential
    ]
    inside_flights = [
        (a, b)
        for (a, b), run in net.stair_runs.items()
        if a[2] > 0 or run.wholly_indoors_at_grade
    ]
    from_shop = distances(
        [p for p, _ in doors],
        net.nodes - net.outdoor_portals,
        tiles.wall,
        inside_flights,
    )
    from_shop_without_bedrooms = distances(
        [p for p, _ in doors],
        net.nodes - net.outdoor_portals - net.targets.keys(),
        tiles.wall,
        inside_flights,
    )
    to_shop = distances([q for _, q in doors], outside, tiles.wall)
    footprint = dimensions(indoor_grade)
    x0 = min(x for x, _, _ in indoor_grade)
    y0 = min(y for _, y, _ in indoor_grade)
    data = {
        "grade_width_depth": footprint,
        "grade_indoor_tiles": len(indoor_grade),
        "top": max(p[2] for p in names),
        "complete": case.complete_upper,
    }
    rows, seen_bedrooms, camera_options = [], set(), []
    for (foot, landing), run in sorted(net.stair_runs.items()):
        if not run.wholly_outdoors_at_grade or foot not in net.street:
            continue
        assert foot in road_dist
        dx, dy = (landing[0] - foot[0]) // 4, (landing[1] - foot[1]) // 4
        walked = distances([landing], higher, tiles.wall, high_flights)
        bed_cells = net.targets.keys() & walked.keys()
        bedrooms = {net.targets[p] for p in bed_cells}
        seen_bedrooms.update(bedrooms)
        gallery, entries = upper_foyer(landing, net, names, tiles)
        nearest = min((steps for steps, *_ in entries), default=None)
        contacts, clearance = flight_side(foot, dx, dy, names, tiles)
        trace = [offset(foot, dx * i, dy * i) for i in range(4)]
        row = {
            "foot": foot,
            "landing": landing,
            "trace": trace,
            "gallery": gallery,
            "top": data["top"],
            "grade_width_depth": footprint,
            **approach_lengths(foot, road_dist, origin_tiles, doors),
            "grade_to_road_steps": road_dist[foot],
            "grade_to_shop_door_steps": to_shop.get(foot),
            "treads_contacting_same_side_wall": contacts,
            "clearance_to_full_parallel_grade_wall": clearance,
            "storefront_orientation": storefront_orientation(dx, dy, faces),
            "foot_position": position_relative_to_grade(foot, faces, indoor_grade),
            "treads_inside_grade_bounding_rectangle": sum(
                x0 <= x < x0 + footprint[0] and y0 <= y < y0 + footprint[1]
                for x, y, _ in trace[1:]
            ),
            "upper_landing_label": names[landing],
            "upper_outdoor_component_cells": len(gallery),
            "upper_first_entry_steps": nearest,
            "nearest_first_labels": sorted(
                {label for distance, label, _, _ in entries if distance == nearest}
            ),
            "nearest_first_types": sorted(
                {kind for distance, _, kind, _ in entries if distance == nearest}
            ),
            "upper_first_entry_edges": len(entries),
            "strict_bedrooms": len(bedrooms),
            "also_reached_from_entered_shop_via_indoor_grade_stair": landing
            in from_shop,
            "also_reached_from_shop_without_crossing_any_upper_bedroom": landing
            in from_shop_without_bedrooms,
        }
        rows.append(row)
        if bedrooms:
            bed = min(bed_cells, key=lambda p: (walked[p], p))
            upper_path = shortest_path(walked, bed, tiles.wall, high_flights)
            path = shortest_path(road_dist, foot, tiles.wall) + trace[1:] + upper_path
            shop_walk = (
                shortest_path(to_shop, foot, tiles.wall) if foot in to_shop else []
            )
            via_shop = shop_walk + trace[1:] + upper_path if shop_walk else []
            camera_options.append(
                {
                    "route": path,
                    "foot": foot,
                    "landing": landing,
                    "upper_first_room": next(
                        (names[p] for p in upper_path if names[p] != "emptyoutside"),
                        None,
                    ),
                    "bed": bed,
                    "shop_exterior_to_foot": shop_walk,
                    "shop_exterior_to_bed": via_shop,
                    "ordinary_doors_crossed": [
                        e for e in itertools.pairwise(path) if edge(*e) in tiles.door
                    ],
                }
            )
    direct = reach(net, "residential_via_direct_exterior_stairs")[0]
    if seen_bedrooms != direct:
        raise ValueError(
            "The individual-flight routes disagree with the whole-building exterior control"
        )
    baseline = reach(net, "ordinary_doors_open")[0]
    closed = reach(net, "commercial_doors_closed")[0]
    data.update(
        exterior_bedrooms=len(direct),
        baseline_bedrooms=len(baseline),
        lost_bedrooms=len(baseline - closed),
    )
    data["road_connected_flights"] = len(rows)
    data["unique_landings"] = len({r["landing"] for r in rows})
    qualifying = [(r["foot"], r["landing"]) for r in rows if r["strict_bedrooms"]]
    data["eligible_lane_widths"] = [
        len(group) for group in grouped_lanes(qualifying, tiles.wall)
    ]
    private = {
        "header_origin_record": case.address,
        "shop_doors_inside_outside": sorted(doors),
        **data,
    }
    private["commercial_doors"] = [[q, p] for p, q in sorted(doors)]
    private["all_grade_commercial_thresholds"] = [
        {
            "a": a,
            "b": b,
            "a_room": names.get(a, "outside"),
            "b_room": names.get(b, "outside"),
        }
        for a, b in sorted(net.commercial_doors)
    ]
    private["grade_storefronts"] = [
        {"outside": q, "inside": p, "inside_room": names[p]} for p, q in sorted(doors)
    ]
    if camera_options:
        private.update(
            min(
                camera_options,
                key=lambda option: (len(option["route"]), option["foot"]),
            )
        )
    if baseline - closed:
        # Reconstruct a true street-to-bedroom path without the outdoor-component
        # contraction. A storefront along this path will be sealed by the closure.
        walk = net.nodes | outside
        physical = distances(
            (p for p, n in road_dist.items() if n == 0), walk, tiles.wall, net.flights
        )
        bed = min(
            (
                p
                for p, r in net.targets.items()
                if r in baseline - closed and p in physical
            ),
            key=lambda p: (physical[p], p),
        )
        path = shortest_path(physical, bed, tiles.wall, net.flights)
        private["business_dependent"] = {
            "route": path,
            "bed": bed,
            "commercial_doors_crossed": [
                e for e in itertools.pairwise(path) if edge(*e) in net.commercial_doors
            ],
            "flights": [(a, b) for a, b in itertools.pairwise(path) if a[2] != b[2]],
        }
    itinerary = (
        private.get("shop_exterior_to_bed")
        or private.get("business_dependent", {}).get("route")
        or []
    )
    private["thresholds_in_order_of_travel"] = [
        {
            "from": a,
            "to": b,
            "from_room": names.get(a, "outside"),
            "to_room": names.get(b, "outside"),
        }
        for a, b in itertools.pairwise(itinerary)
        if edge(a, b) in tiles.door
    ]
    private["rooms_in_order_of_travel"] = [
        [p, names.get(p, "outside")]
        for i, p in enumerate(itinerary)
        if i == 0 or names.get(itinerary[i - 1]) != names.get(p)
    ]
    if itinerary and doors:
        # Provide a public-side patrol so a native pathfinder never shortcuts
        # through a sales door the observer has just closed.
        at = (private.get("route") or itinerary)[0]
        remaining = {q: p for p, q in doors}
        patrol = []
        while remaining:
            dist = distances([at], outside, tiles.wall)
            choices = [q for q in remaining if q in dist]
            if not choices:
                break
            target = min(choices, key=lambda q: (dist[q], q))
            patrol.append(
                {
                    "path": shortest_path(dist, target, tiles.wall),
                    "inside": remaining.pop(target),
                }
            )
            at = target
        entry = next((p for p in itinerary if p in {q for _, q in doors}), None)
        if not remaining and entry is not None:
            dist = distances([at], outside, tiles.wall)
            if entry in dist:
                private["closure_patrol"] = patrol
                private["closed_return_to_entry"] = shortest_path(
                    dist, entry, tiles.wall
                )
                start = (private.get("route") or itinerary)[0]
                private["entry_to_street"] = shortest_path(
                    distances([entry], outside, tiles.wall), start, tiles.wall
                )
    return data, rows, private


def overhead(root, install, rows):
    # Read the complete available vertical column for each run and gallery square.
    floors = {
        p
        for row in rows
        for p in row["trace"] + [row["landing"]] + list(row["gallery"])
    }
    headers = {(x // CELL_TILES, y // CELL_TILES) for x, y, _ in floors}
    highest = {
        (cx, cy): read_lot_dictionary(root / f"{cx}_{cy}.lotheader")[2]
        for cx, cy in headers
    }
    columns = {
        (x, y, z)
        for x, y, base in floors
        for z in range(base, highest[x // CELL_TILES, y // CELL_TILES] + 1)
    }
    stacks = dict(selected_stacks(root, columns, Counter()))
    raw_names = {n for stack in stacks.values() for n in stack if n}
    bundled = install / "jre64/bin/java.exe"
    aliases = legacy_resolver(
        install / "projectzomboid.jar",
        str(bundled) if bundled.is_file() else "java",
        "javac",
    )(raw_names)
    props = load_tile_properties(install / "media/tile_definitions")
    flags = {
        p: set().union(*(props.get(aliases.get(n, n), {}) for n in stack))
        for p, stack in stacks.items()
    }
    unresolved = {
        p
        for p, stack in stacks.items()
        if any(n and aliases.get(n, n) not in props for n in stack)
    }
    classification = {}
    for x, y, base in floors:
        column = [
            (x, y, z)
            for z in range(base, highest[x // CELL_TILES, y // CELL_TILES] + 1)
        ]
        if any(b"BlockRain" in flags.get(p, ()) for p in column):
            kind = "same_or_higher_BlockRain"
        elif any(b"solidfloor" in flags.get(p, ()) for p in column[1:]):
            kind = "higher_solidfloor"
        elif not unresolved.isdisjoint(column):
            kind = "unresolved_sprite"
        else:
            kind = "no_observed_overhead_marker"
        classification[x, y, base] = kind
    return classification


def distribution(values):
    values = sorted(n for n in values if n is not None)
    return (
        {
            "n": len(values),
            "min": values[0],
            "median": median(values),
            "max": values[-1],
        }
        if values
        else {"n": 0}
    )


def summarize(rows, roof):
    getters = (
        "grade_to_road_steps",
        "nearest_road_manhattan_steps",
        "road_to_foot_detour_steps",
        "road_to_nearest_shopping_entrance_outside",
        "toe_depth_from_nearest_sales_threshold",
        "grade_to_shop_door_steps",
        "upper_outdoor_component_cells",
        "upper_first_entry_steps",
        "upper_first_entry_edges",
        "strict_bedrooms",
        "clearance_to_full_parallel_grade_wall",
    )
    return {
        "flight_lanes": len(rows),
        "distributions": {key: distribution(r[key] for r in rows) for key in getters},
        "orientation": Counter(r["storefront_orientation"] for r in rows),
        "foot_position_relative_to_frontage": Counter(r["foot_position"] for r in rows),
        "treads_inside_grade_bounding_rectangle": Counter(
            r["treads_inside_grade_bounding_rectangle"] for r in rows
        ),
        "treads_touching_same_side_of_grade_building": Counter(
            r["treads_contacting_same_side_wall"] for r in rows
        ),
        "landing_label": Counter(r["upper_landing_label"] for r in rows),
        "nearest_first_upper_room_labels_including_ties": Counter(
            label for r in rows for label in r["nearest_first_labels"]
        ),
        "nearest_first_upper_entry_kind_including_ties": Counter(
            kind for r in rows for kind in r["nearest_first_types"]
        ),
        "landing_also_reachable_from_grade_shop_without_returning_outdoors_at_grade": sum(
            r["also_reached_from_entered_shop_via_indoor_grade_stair"] for r in rows
        ),
        "landing_also_reachable_from_grade_shop_without_crossing_upper_bedroom": sum(
            r["also_reached_from_shop_without_crossing_any_upper_bedroom"] for r in rows
        ),
        "vertical_column_evidence_unique_cells": {
            section: Counter(roof[p] for p in points)
            for section, points in [
                ("grade_foot_plus_treads", {p for r in rows for p in r["trace"]}),
                ("upper_landing", {r["landing"] for r in rows}),
                ("upper_outdoor_gallery", {p for r in rows for p in r["gallery"]}),
            ]
        },
    }


def audit(install, map_name):
    start = perf_counter()
    install = install.resolve()
    root = install / "media/maps" / map_name
    cases = select_cases(root, 48)
    _, buildings = indoor_records(root)
    grade = STRtree([r[1] for r in buildings])
    _, roads = road_context(root)
    sprites = decode_sprites(install, root, cases)
    case_data, rows, cameras = [], [], []
    for case in cases:
        owners, labels = address_rooms({case.address: (case.rooms, set(), set())})
        tiles, blocked = read_geometry(root, case, owners, sprites, Counter())
        net, summary = network_for(case, owners, labels, tiles, blocked, grade, roads)
        if not summary["grade_outdoor_flights_directly_reached_from_road"] and (
            reach(net, "ordinary_doors_open")[0]
            == reach(net, "commercial_doors_closed")[0]
        ):
            continue
        context = public_context(case, net, tiles, blocked, grade, roads)
        data, measured, private = describe_case(
            case, net, label_cells(owners, labels), tiles, context
        )
        case_data.append(data)
        rows.extend(measured)
        cameras.append(private)
    roof = overhead(root, install, rows)
    served = [b for b in case_data if b["exterior_bedrooms"]]
    eligible = [r for r in rows if r["strict_bedrooms"]]
    dependent = [b for b in case_data if b["lost_bedrooms"]]
    lowrise = [b for b in served if b["top"] == 1]
    report = {
        "map": map_name,
        "records_examined": len(cases),
        "records_with_street_reached_exterior_flight": sum(
            bool(b["road_connected_flights"]) for b in case_data
        ),
        "records_with_exterior_residential_route": len(served),
        "distinct_bedrooms_with_exterior_residential_route": sum(
            b["exterior_bedrooms"] for b in served
        ),
        "all_street_reached_exterior_grade_flights": summarize(rows, roof),
        "exterior_flights_serving_a_bedroom_via_residential_or_circulation_space": summarize(
            eligible, roof
        ),
        "serving_flights_in_two_storey_properties": summarize(
            [r for r in eligible if r["top"] == 1], roof
        ),
        "two_storey_approaches": [
            {
                k: r[k]
                for k in (
                    "grade_width_depth",
                    "grade_to_road_steps",
                    "nearest_road_manhattan_steps",
                    "road_to_foot_detour_steps",
                    "road_to_nearest_shopping_entrance_outside",
                    "grade_to_shop_door_steps",
                    "toe_depth_from_nearest_sales_threshold",
                    "storefront_orientation",
                )
            }
            for r in sorted(
                (r for r in eligible if r["top"] == 1),
                key=lambda r: (r["grade_to_road_steps"], r["foot"]),
            )
        ],
        "served_buildings": {
            "road_connected_exterior_landing_tiles_per_building": distribution(
                b["unique_landings"] for b in served
            ),
            "distinct_serving_staircases_per_building": distribution(
                len(b["eligible_lane_widths"]) for b in served
            ),
            "serving_staircase_width_in_parallel_lanes": Counter(
                n for b in served for n in b["eligible_lane_widths"]
            ),
            "top_level": Counter(b["top"] for b in served),
            "grade_short_bbox_side": distribution(
                min(b["grade_width_depth"]) for b in served
            ),
            "grade_long_bbox_side": distribution(
                max(b["grade_width_depth"]) for b in served
            ),
            "grade_indoor_union_cells": distribution(
                b["grade_indoor_tiles"] for b in served
            ),
        },
        "two_storey_exterior_served_buildings": {
            "records": len(lowrise),
            "served_bedrooms": sum(b["exterior_bedrooms"] for b in lowrise),
            "grade_short_bbox_side": distribution(
                min(b["grade_width_depth"]) for b in lowrise
            ),
            "grade_long_bbox_side": distribution(
                max(b["grade_width_depth"]) for b in lowrise
            ),
        },
        "business_dependent_buildings": {
            "records": len(dependent),
            "bedrooms_losing_reach": sum(b["lost_bedrooms"] for b in dependent),
            "top_level": Counter(b["top"] for b in dependent),
            "grade_short_bbox_side": distribution(
                min(b["grade_width_depth"]) for b in dependent
            ),
            "grade_long_bbox_side": distribution(
                max(b["grade_width_depth"]) for b in dependent
            ),
        },
        "interpretation": {
            "population": "The mixed_use_after_hours 106-record definition, 48-tile halo and physical graph. "
            "A serving flight has a street-reached foot and three wholly exterior grade treads. "
            "From its own upper landing a labeled bedroom is reached through domestic/circulation "
            "rooms or explicit upper emptyoutside galleries without returning to grade.",
            "frontage": "Compare uphill axis to the wall of the supported exterior sales/food door nearest "
            "a mapped road by outdoor walking. Tied different normals are ambiguous. This is a "
            "storefront proxy. Distance to door ends on its exterior square.",
            "shell": "A contact requires a cardinal side edge of a tread against this building's grade "
            "interior with a physical wall, window, fence or door. An aligned wall beyond the run "
            "is searched to four clear geometric offsets. Width groups neighboring identical lanes "
            "when their feet, three treads and landings share unobstructed side edges. A tread inside "
            "the grade bounding rectangle still lies outside the true interior union. This distinguishes "
            "an inset or courtyard from stairs projecting beyond the building's overall extent.",
            "upper": "First interior rooms are reached across ordinary doors or unbarred gaps from the "
            "landing's same-level supported outdoor component. All equally nearest labels are counted. "
            "A direct indoor landing has distance zero. Shared shop circulation asks whether a second "
            "route connects a street-reached sales door to that landing without going outdoors at grade.",
            "weather": "Count the grade foot and three treads, upper landings and supported emptyoutside gallery "
            "cells separately. Each column is read through the packed header's highest level. "
            "Priority is same/higher BlockRain tile, higher solidfloor, unresolved reference, then "
            "no observed marker. These static markers do not establish real-time rain or shelter.",
        },
        "elapsed_seconds": round(perf_counter() - start, 3),
    }

    def size_key(row):
        width, depth = row["grade_width_depth"]
        return (
            row["top"],
            not row["complete"],
            width * depth,
            row["header_origin_record"],
        )

    witnesses = {}
    for key, field in (("exterior", "route"), ("business", "business_dependent")):
        candidates = [row for row in cameras if row.get(field)]
        if candidates:
            witnesses[key] = min(candidates, key=size_key)
    reverse_flights = {
        r["foot"]: r
        for r in eligible
        if r["top"] == 1
        and r["storefront_orientation"] == "perpendicular_rising_toward_front"
    }
    rear = [
        c
        for c in cameras
        if c.get("foot") in reverse_flights and c.get("closure_patrol")
    ]
    if rear:
        witnesses["rear"] = max(
            rear, key=lambda c: reverse_flights[c["foot"]]["grade_to_road_steps"]
        )
    for camera in (witnesses[k] for k in ("exterior", "rear") if k in witnesses):
        row = next(
            r
            for r in rows
            if r["foot"] == camera["foot"] and r["landing"] == camera["landing"]
        )
        camera["measured_section"] = {
            key: value for key, value in row.items() if key not in ("trace", "gallery")
        }
        camera["measured_section"]["overhead_at_foot_and_treads"] = [
            roof[p] for p in row["trace"]
        ]
        camera["measured_section"]["overhead_at_landing"] = roof[row["landing"]]
    return report, witnesses


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("install", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--map", default="Muldraugh, KY")
    parser.add_argument(
        "--private",
        type=Path,
        help="Optional local camera waypoints with original coordinates",
    )
    args = parser.parse_args()
    report, witnesses = audit(args.install, args.map)
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    if args.private:
        args.private.write_text(
            json.dumps(witnesses, indent=2) + "\n", encoding="utf-8"
        )
