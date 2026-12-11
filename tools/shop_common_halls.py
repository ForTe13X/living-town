"""Measure common-hall and direct-door routes from mapped, supported shop galleries.

Run shop_gallery_households.py with --private before this study. The input supplies
verified single-entrance units. Output coordinates are restricted to --private.
"""

import argparse
import json
from collections import Counter
from itertools import pairwise
from pathlib import Path

from dual_core_apartment import distances, edge
from fringe_building_inventory import indoor_records
from mixed_use_after_hours import (
    CIRCULATION,
    decode_sprites,
    network_for,
    read_geometry,
    select_cases,
)
from mixed_use_inventory import BEDROOM, address_rooms, road_context
from shapely import STRtree
from shop_gallery_households import galleries
from shop_stair_sections import label_cells, shortest_path


def measure_property(net, names, owners, labels, tiles, units):
    upper, _, decks = galleries(net, names, tiles)
    private = {edge(*gate) for gate in units}
    barriers = tiles.wall | private
    entries = []
    for deck, landings in sorted(decks.items(), key=lambda pair: min(pair[0])):
        level = min(deck)[2]
        hall = {p for p in upper if p[2] == level and names[p] in CIRCULATION}
        access = distances(deck, deck | hall, barriers)
        # A free square touching the entrance must be outside every private gate.
        routes = []
        for outside, inside in units:
            if outside not in access:
                continue
            private_floor = {p for p in upper if p[2] == level}
            interior = distances([inside], private_floor, barriers)
            bedrooms = {
                identifier
                for p in interior
                for identifier in owners[p]
                if labels[identifier] in BEDROOM
            }
            path = list(shortest_path(access, outside, barriers))
            route = {
                "approach": "direct" if outside in deck else "hall",
                "deck_to_door": len(path) - 1,
                "private_room": names[inside],
                "bedrooms": len(bedrooms),
                "private_cells": len(interior),
                "threshold": [outside, inside],
                "path": path,
                "indoor_room": None if outside in deck else names[outside],
                "public_doors": [
                    [a, b] for a, b in pairwise(path) if edge(a, b) in tiles.door
                ],
            }
            if outside not in deck:
                where = next(i for i, p in enumerate(path) if p not in deck)
                a, b = path[where - 1 : where + 1]
                route["deck_hall_edge"] = [a, b]
                route["hall_entry_swing"] = edge(a, b) in tiles.door
            routes.append(route)
        routes.sort(key=lambda r: (r["deck_to_door"], r["threshold"][0]))
        entries.append(
            {
                "deck_cells": len(deck),
                "public_hall_cells": len(access.keys() & hall),
                "flights": sorted(
                    [foot, landing]
                    for foot, landing in net.stair_runs
                    if landing in landings
                    and net.stair_runs[foot, landing].wholly_outdoors_at_grade
                ),
                "routes": routes,
                "hall_labels": {
                    label: sum(names[p] == label for p in access.keys() & hall)
                    for label in sorted({names[p] for p in access.keys() & hall})
                },
            }
        )
    return entries


def summarize(records, total_units):
    counts = Counter()
    deck_sizes = Counter()
    by_use = Counter()
    distances_by_type = {"direct": [], "hall": []}
    hall_areas = []
    through_swing = 0
    bedroom_mix = Counter()
    for record in records:
        known = {}
        for deck in record["decks"]:
            routes = deck["routes"]
            deck_sizes[tuple(sorted(r["approach"] for r in routes))] += 1
            if any(r["approach"] == "hall" for r in routes):
                hall_areas.append(deck["public_hall_cells"])
            for r in routes:
                key = tuple(r["threshold"][0]), tuple(r["threshold"][1])
                # Resolve a gate served by several decks to its shortest approach.
                if key not in known or r["deck_to_door"] < known[key]["deck_to_door"]:
                    known[key] = r
        for r in known.values():
            counts[r["approach"]] += 1
            bedroom_mix[r["approach"], r["bedrooms"]] += 1
            by_use[r["approach"], r["private_room"]] += 1
            distances_by_type[r["approach"]].append(r["deck_to_door"])
            if r.get("hall_entry_swing"):
                through_swing += 1
    return {
        "properties": len(records),
        "verified_private_groups": total_units,
        "groups_by_shortest_same_floor_public_approach": dict(sorted(counts.items())),
        "hall_units_entered_through_deck_swing": through_swing,
        "bedroom_mix_by_approach": {
            f"{kind}/{n}": v for (kind, n), v in sorted(bedroom_mix.items())
        },
        "other_or_different_level": total_units
        - sum(len(v) for v in distances_by_type.values()),
        "private_room_first_entered": {
            "/".join(k): v for k, v in sorted(by_use.items())
        },
        "deck_programs": {
            "+".join(k) or "no_verified_same_floor_entrance": v
            for k, v in sorted(deck_sizes.items())
        },
        "distance_from_nearest_deck_cell_to_public_side_of_gate": {
            k: sorted(v) for k, v in distances_by_type.items()
        },
        "connected_circulation_cells_on_decks_serving_an_indoor_entrance": sorted(
            hall_areas
        ),
        "method": "Same floor only. All verified private gates closed. The public path may traverse the connected exterior deck and rooms labeled hall, hallway, stairwell, lobby or corridor. Other swing doors may open. Distance starts at any cell on the deck. Multiple decks reaching a door count once per property.",
    }


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("installation", type=Path)
    cli.add_argument("households", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--private", type=Path)
    cli.add_argument("--map", default="Muldraugh, KY")
    args = cli.parse_args()
    root = args.installation / "media/maps" / args.map
    candidates = json.loads(args.households.read_text(encoding="utf8"))
    by_address = {tuple(r["property"]): r for r in candidates}
    selected = [case for case in select_cases(root, 48) if case.address in by_address]
    if len(selected) != len(by_address):
        raise ValueError("Candidate inventory does not cover the same map")
    _, buildings = indoor_records(root)
    grade = STRtree([r[1] for r in buildings])
    _, roads = road_context(root)
    sprites = decode_sprites(args.installation, root, selected)
    records = []
    for case in selected:
        units = [(tuple(a), tuple(b)) for a, b in by_address[case.address]["doors"]]
        owners, labels = address_rooms({case.address: (case.rooms, set(), set())})
        tiles, blocked = read_geometry(root, case, owners, sprites, Counter())
        if any(edge(*gate) not in tiles.door for gate in units):
            raise ValueError(
                "A previously verified gate is missing from the tile stream"
            )
        net, _ = network_for(case, owners, labels, tiles, blocked, grade, roads)
        decks = measure_property(
            net, label_cells(owners, labels), owners, labels, tiles, units
        )
        if len(decks) != len(by_address[case.address]["galleries"]):
            raise ValueError("Deck count changed from the input survey")
        records.append({"property": case.address, "decks": decks})
    summary = summarize(records, sum(r["verified_units"] for r in candidates))
    args.output.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf8")
    if args.private:
        args.private.write_text(json.dumps(records, indent=2) + "\n", encoding="utf8")


if __name__ == "__main__":
    main()
