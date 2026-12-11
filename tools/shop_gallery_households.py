"""Measure private bedroom groups reached from supported upper shop galleries in Build 42.

Kitchen/bed/bath groups are physical single-entry candidates. The source map
does not encode a legal household or lease. Coordinates stay in the optional private report.
"""

import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path

from dual_core_apartment import distances, edge, thresholds
from fringe_building_inventory import indoor_records
from large_home_plates import single_threshold_candidates
from mixed_use_after_hours import (
    CIRCULATION,
    decode_sprites,
    network_for,
    read_geometry,
    select_cases,
)
from mixed_use_inventory import address_rooms, road_context
from shapely import STRtree
from shop_stair_sections import label_cells, neighbors, upper_foyer


def walk(starts, cells, tiles, flights, closed=frozenset()):
    return set(
        distances(
            starts,
            cells,
            tiles.wall | closed,
            [
                (a, b)
                for (a, b), run in flights.items()
                if run.boundaries.isdisjoint(closed)
            ],
        )
    )


def galleries(net, names, tiles):
    upper = {p for p in net.domestic if p[2] > 0}
    flights = {
        (a, b): run
        for (a, b), run in net.stair_runs.items()
        if a[2] > 0 and run.residential
    }
    groups = defaultdict(list)
    for (foot, land), run in net.stair_runs.items():
        if foot not in net.street or not run.wholly_outdoors_at_grade:
            continue
        if not (walk([land], upper, tiles, flights) & net.targets.keys()):
            continue
        gallery, _ = upper_foyer(land, net, names, tiles)
        if not gallery:
            raise ValueError("Qualifying landing has no supported outdoor component")
        groups[frozenset(gallery)].append(land)
    return upper, flights, groups


def collect(case, net, names, owners, labels, tiles):
    upper, flights, groups = galleries(net, names, tiles)
    if not groups:
        return None
    all_galleries = set().union(*groups)
    reached = walk(all_galleries, upper, tiles, flights)
    reached_beds = {net.targets[p] for p in reached & net.targets.keys()}
    own = {p: next(r for r in owners[p] if labels[r] == names[p]) for p in upper}
    roots = all_galleries | {p for flight in flights for p in flight}
    found = {}
    for level in sorted({p[2] for p in reached}):
        plate = {p for p in upper if p[2] == level}
        proposals = single_threshold_candidates(
            plate, own, labels, roots & plate, reached, tiles, set()
        )
        for entrance, suite in thresholds(
            [s for s in proposals if s.bedrooms], plate, tiles.door
        ).items():
            gate = edge(*entrance)
            without = walk(all_galleries, upper, tiles, flights, {gate})
            if entrance[0] in without and suite.cells.isdisjoint(without):
                found[gate] = (entrance, suite)
    gates = set(found)
    common = walk(all_galleries, upper, tiles, flights, gates)
    accepted = {}
    for gate, (entrance, suite) in found.items():
        if entrance[0] not in common or not common.isdisjoint(suite.cells):
            continue
        own_route = walk(all_galleries, upper, tiles, flights, gates - {gate})
        if suite.cells <= own_route and all(
            other.cells.isdisjoint(own_route)
            for other_gate, (_, other) in found.items()
            if other_gate != gate
        ):
            accepted[gate] = (entrance, suite)
    details = []
    for gallery, landings in sorted(groups.items(), key=lambda pair: min(pair[0])):
        baseline = walk(gallery, upper, tiles, flights)
        approach = walk(gallery, upper, tiles, flights, gates)
        exits = [
            (p, q)
            for p in gallery
            for q in neighbors(p)
            if q in upper
            and q not in gallery
            and names[q] != "emptyoutside"
            and edge(p, q) not in tiles.wall
        ]
        units = [
            (entrance, suite)
            for entrance, suite in accepted.values()
            if entrance[0] in approach
        ]
        bed_count = len({net.targets[p] for p in baseline & net.targets.keys()})
        private_count = len(set().union(*(s.bedrooms for _, s in units)))
        details.append(
            {
                "lanes": len(landings),
                "deck_cells": len(gallery),
                "bedrooms": bed_count,
                "gallery_swing_edges": sum(edge(p, q) in tiles.door for p, q in exits),
                "gallery_open_edges": sum(
                    edge(p, q) not in tiles.door for p, q in exits
                ),
                "independent_suites": len(units),
                "bedrooms_in_suites": private_count,
                "bedrooms_per_suite": sorted(len(s.bedrooms) for _, s in units),
                "suite_access": dict(
                    Counter(
                        "direct_gallery"
                        if a[0] in gallery
                        else "via_hall"
                        if names[a[0]] in CIRCULATION
                        else "via_other"
                        for a, _ in units
                    )
                ),
            }
        )
    private_beds = set().union(*(suite.bedrooms for _, suite in accepted.values()))
    return {
        "property": case.address,
        "galleries": details,
        "lanes": sum(map(len, groups.values())),
        "distinct_reachable_bedrooms": len(reached_beds),
        "verified_units": len(accepted),
        "distinct_bedrooms_in_units": len(private_beds),
        "bedrooms_per_unit": sorted(len(s.bedrooms) for _, s in accepted.values()),
        "isolated_private_cells": sum(len(s.cells) for _, s in accepted.values()),
        "doors": [[list(a[0]), list(a[1])] for a, _ in accepted.values()],
    }


def audit(installation, map_name):
    root = installation / "media/maps" / map_name
    cases = select_cases(root, 48)
    _, buildings = indoor_records(root)
    grade = STRtree([r[1] for r in buildings])
    _, roads = road_context(root)
    sprites = decode_sprites(installation, root, cases)
    rows = []
    for case in cases:
        owners, labels = address_rooms({case.address: (case.rooms, set(), set())})
        tiles, blocked = read_geometry(root, case, owners, sprites, Counter())
        net, summary = network_for(case, owners, labels, tiles, blocked, grade, roads)
        if summary["grade_outdoor_flights_directly_reached_from_road"]:
            row = collect(case, net, label_cells(owners, labels), owners, labels, tiles)
            if row:
                rows.append(row)
    decks = [g for row in rows for g in row["galleries"]]
    return {
        "cohort": len(cases),
        "properties": len(rows),
        "physical_lanes": sum(r["lanes"] for r in rows),
        "unique_decks": len(decks),
        "distinct_exterior_reached_bedrooms": sum(
            r["distinct_reachable_bedrooms"] for r in rows
        ),
        "single_threshold_kitchen_bed_bath_groups": sum(
            r["verified_units"] for r in rows
        ),
        "distinct_bedrooms_in_verified_groups": sum(
            r["distinct_bedrooms_in_units"] for r in rows
        ),
        "bedrooms_per_verified_group": dict(
            sorted(Counter(n for r in rows for n in r["bedrooms_per_unit"]).items())
        ),
        "decks_by_accessible_groups": dict(
            sorted(Counter(g["independent_suites"] for g in decks).items())
        ),
        "properties_with_multiple_groups": sum(r["verified_units"] > 1 for r in rows),
        "support_and_ambiguity": "Signed upper storeys, supported cells, complete domestic rooms; all selected grade sales removed. Each private cut has exactly one complete kitchen, at least one whole named bedroom and bathroom. Closing every private cut leaves each counted threshold reachable. Reopening one admits its own group alone. A bedroom without this evidence remains unassigned. Multiple lanes and decks may reach the same group; cohort totals deduplicate rooms and doors per property.",
        "deck_details": decks,
    }, rows


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("installation", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--private", type=Path)
    cli.add_argument("--map", default="Muldraugh, KY")
    args = cli.parse_args()
    report, rows = audit(args.installation.resolve(), args.map)
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf8")
    if args.private:
        args.private.write_text(json.dumps(rows, indent=2) + "\n", encoding="utf8")
    print({k: v for k, v in report.items() if k != "deck_details"})
