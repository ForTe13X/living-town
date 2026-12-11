"""Measure explicitly tagged furnishings in the strict mixed-use retail cohort.

Packed cells use the same loader name resolver and tile definitions as the
mixed-use portal study. CellLoader.DoTileObjectCreation invokes
IsoObject.createContainersFromSpriteProperties, which checks the container
flag and reads the container type string. IsoWorld.LoadTileDefinitions also
recognizes solid and solidtrans. Measurements count baked sprite properties
and known room areas. They do not establish runtime objects or clearance.
"""

import argparse
from collections import Counter, defaultdict
from dataclasses import dataclass
import json
from pathlib import Path

from mixed_use_inventory import (
    RETAIL, STOCK, address_rooms, candidate_records, distribution, legacy_resolver,
    load_tile_properties, selected_stacks,
)

SHELF_TYPES = {b"shelves", b"metal_shelves", b"shelvesmag", b"clothingrack"}
MERCHANDISE = SHELF_TYPES | {
    b"counter", b"grocerstand", b"fridge", b"medicine", b"displaycase",
    b"displaycasebakery", b"displaycasebutcher", b"restaurantdisplay",
}
SOLID = {b"solid", b"solidtrans"}
SURFACES = {b"IsTable", b"Countertop"}
ABOVE_FLOOR = {b"IsTableTop", b"attachedCeiling"}
ABOVE_FLOOR_TYPES = {b"overhead", b"cashregister"}
HORIZONTAL_BARRIER_FLAGS = {
    b"collideW", b"WallW", b"WallWTrans", b"DoorWallW", b"DoorWallWTrans",
    b"doorW", b"windowW", b"WindowW", b"HoppableW",
}
VERTICAL_BARRIER_FLAGS = {
    b"collideN", b"WallN", b"WallNTrans", b"DoorWallN", b"DoorWallNTrans",
    b"doorN", b"windowN", b"WindowN", b"HoppableN",
}
SPECIALTIES = {
    "book_sales": {"bookstore"},
    "clothing_sales": {"clothesstore", "clothingstore", "leatherclothesstore"},
    "grocery_sales": {"grocery"},
    "book_stock": {"bookstorage", "bookstorestorage"},
    "clothing_stock": {"clothesstorage", "clothesstorestorage", "clothingstorage"},
    "grocery_stock": {"grocerystorage", "groceryfreezer"},
}


@dataclass(frozen=True)
class Cell:
    evidence: frozenset[str]
    container_types: frozenset[str]
    east_west_block: bool
    north_south_block: bool

    def passes_proxy(self):
        return "solid_floor" in self.evidence and not {"solid_sprite", "unresolved_sprite"} & self.evidence


def classify(stack, properties):
    marks = set()
    container_types = set()
    east_west_block, north_south_block = False, False
    for name in stack:
        if not name:
            continue  # The legacy loader removed it.
        props = properties.get(name)
        if props is None:
            marks.add("unresolved_sprite")
            continue
        keys = props.keys()
        container = props.get(b"container", b"")
        is_merchandise = container in MERCHANDISE
        solid = bool(SOLID & keys)
        has_surface = bool(SURFACES & keys)
        elevated = container in ABOVE_FLOOR_TYPES or bool(ABOVE_FLOOR & keys)
        east_west_block |= bool(HORIZONTAL_BARRIER_FLAGS & keys)
        north_south_block |= bool(VERTICAL_BARRIER_FLAGS & keys)
        if b"solidfloor" in keys:
            marks.add("solid_floor")
        if solid:
            marks.add("solid_sprite")
        if container:
            marks.add("container")
            container_types.add(container.decode("utf-8"))
        if is_merchandise:
            marks.add("explicit_merchandise_container")
        if has_surface:
            marks.add("table_or_countertop_surface")
        if elevated and (container or has_surface):
            marks.add("excluded_elevated_or_on_top_fixture_tag")
        if not solid or elevated:
            continue
        if is_merchandise:
            marks.add("solid_explicit_merchandise_fixture")
        if container in SHELF_TYPES:
            marks.add("solid_shelf_or_rack")
        if container or has_surface:
            marks.add("solid_tagged_fixture")
            if b"IsHigh" not in keys:
                marks.add("solid_tagged_fixture_excluding_is_high")
        elif b"IsMoveAble" in keys:
            marks.add("solid_pickup_mark_without_measured_fixture_tag")
    return Cell(frozenset(marks), frozenset(container_types), east_west_block, north_south_block)


def shelf_sections(cells):
    """Measure explicit solid shelf/rack runs and perpendicular clear slices."""
    shelves = {point for point, cell in cells.items() if "solid_shelf_or_rack" in cell.evidence}
    run_lengths, gap_widths = [], []
    for dx, dy in ((1, 0), (0, 1)):
        row = set()
        for x, y in sorted(shelves):
            if (x - dx, y - dy) in shelves:
                continue
            run = []
            while (x, y) in shelves:
                run.append((x, y))
                x, y = x + dx, y + dy
            if len(run) >= 2:
                row.update(run)
                run_lengths.append(len(run))
        for x, y in sorted(row):
            cross_x, cross_y = dy, dx
            width = 0
            next_point = x + cross_x, y + cross_y
            while next_point in cells and cells[next_point].passes_proxy():
                cell = cells[next_point]
                if width and (cell.east_west_block if cross_x else cell.north_south_block):
                    break
                width += 1
                next_point = next_point[0] + cross_x, next_point[1] + cross_y
            if width and next_point in row:
                # The positive-direction carrier owns the between-cell edge.
                boundary = cells[next_point]
                entry = cells[x + cross_x, y + cross_y]
                if cross_x:
                    blocked = boundary.east_west_block or entry.east_west_block
                else:
                    blocked = boundary.north_south_block or entry.north_south_block
                if not blocked:
                    gap_widths.append(width)
    return run_lengths, gap_widths


def room_summary(room_cells, room_areas):
    counts = Counter()
    rooms_with = Counter()
    container_types = Counter()
    densities = defaultdict(list)
    run_lengths, gap_widths = [], []
    metrics = (
        "solid_floor", "container", "explicit_merchandise_container",
        "solid_explicit_merchandise_fixture", "solid_shelf_or_rack",
        "table_or_countertop_surface", "solid_tagged_fixture",
        "solid_tagged_fixture_excluding_is_high", "excluded_elevated_or_on_top_fixture_tag",
        "solid_pickup_mark_without_measured_fixture_tag", "solid_sprite", "unresolved_sprite",
    )
    for room, cells in room_cells.items():
        observed = Counter(mark for cell in cells.values() for mark in cell.evidence)
        counts.update(observed)
        rooms_with.update(observed.keys())
        container_types.update(kind for cell in cells.values() for kind in cell.container_types)
        for metric in metrics:
            densities[metric].append(100 * observed[metric] / room_areas[room])
        runs, widths = shelf_sections(cells)
        run_lengths.extend(runs)
        gap_widths.extend(widths)
        rooms_with["solid_shelf_or_rack_run"] += bool(runs)
        rooms_with["clear_cross_section_between_parallel_shelf_or_rack_runs"] += bool(widths)
    area = sum(room_areas[room] for room in room_cells)
    return {
        "rooms": len(room_cells),
        "building_records": len({room[0] for room in room_cells}),
        "authored_room_area_tiles2": area,
        "room_area_distribution_tiles2": distribution([room_areas[room] for room in room_cells]),
        "metrics": {metric: {
            "tagged_cells": counts[metric], "rooms_with_tagged_cell": rooms_with[metric],
            "pooled_percent_of_area": round(100 * counts[metric] / area, 2) if area else None,
            "room_percent_of_area": distribution(densities[metric]),
        } for metric in metrics},
        "cells_by_exact_container_type": dict(sorted(container_types.items())),
        "rooms_with_solid_shelf_or_rack_run": rooms_with["solid_shelf_or_rack_run"],
        "solid_shelf_or_rack_run_length_tiles": distribution(run_lengths),
        "rooms_with_clear_cross_section_between_parallel_shelf_or_rack_runs": rooms_with[
            "clear_cross_section_between_parallel_shelf_or_rack_runs"
        ],
        "clear_cross_section_between_parallel_shelf_or_rack_runs_tiles": distribution(gap_widths),
    }


def audit(map_root, tile_definitions, resolve_names):
    homes, _ = candidate_records(map_root)
    mixed_use = {address: plan for address, plan in homes.items() if "strict_retail" in plan[1]}
    owners, labels = address_rooms(mixed_use)
    target = RETAIL | STOCK
    areas = Counter()
    watched = {}
    coverage = Counter()
    for at, occupants in owners.items():
        if at[2] != 0:
            continue
        measured = [room for room in occupants if labels[room] in target]
        areas.update(measured)
        if not measured:
            continue
        if len(occupants) == 1:
            watched[at] = measured[0]
        else:
            coverage["ambiguous_room_cell_attributions_excluded"] += len(measured)
    tiled_stacks = list(selected_stacks(map_root, watched, coverage))
    props = load_tile_properties(tile_definitions)
    names = {name for _, sprites in tiled_stacks for name in sprites}
    remapped = resolve_names(names)
    coverage["target_room_square_tracks"] = sum(areas.values())
    coverage["unambiguous_wanted_tile_stacks"] = len(watched)
    coverage["nonempty_wanted_tile_stacks"] = len(tiled_stacks)
    coverage["distinct_raw_sprite_names"] = len(names)
    coverage["distinct_names_rewritten"] = len(remapped)
    cells = {room: {} for room in areas}
    for (x, y, z), stack in tiled_stacks:
        data = classify([remapped.get(name, name) for name in stack], props)
        cells[watched[x, y, z]][x, y] = data
    groups = {}
    for key, group in {"all_sales": RETAIL, "all_stock_or_service": STOCK, **SPECIALTIES}.items():
        matching = {room: squares for room, squares in cells.items() if labels[room] in group}
        largest = {}
        for room in sorted(matching):
            address = room[0]
            if address not in largest or areas[room] > areas[largest[address]]:
                largest[address] = room
        groups[key] = {
            "included_labels": sorted(group),
            "all_labeled_rooms": room_summary(matching, areas),
            "largest_matching_room_per_record": room_summary({room: cells[room] for room in largest.values()}, areas),
            "rooms_of_at_least_25_tiles2": room_summary({room: squares for room, squares in matching.items()
                                                         if areas[room] >= 25}, areas),
        }
    return {
        "scope": {
            "strict_mixed_use_building_records": len(mixed_use),
            "room_area": "Unique labeled grade room tiles. Shares in the denominator include empty or ambiguous covered tiles.",
            "positive_physical_fixture_proxy": "One resolved sprite on that tile carried solid/solidtrans and a container or IsTable/Countertop. Overhead, cash register, attached-ceiling and IsTableTop sprites are excluded. IsHigh sensitivity is separate.",
            "explicit_merchandise_container_types": sorted(kind.decode() for kind in MERCHANDISE),
            "shelf_or_rack_container_types": sorted(kind.decode() for kind in SHELF_TYPES),
            "clear_cross_section": "A straight gap between parallel solid-tagged shelf/rack runs, with a known solid floor on each tile and without known full-cell solid flags, unresolved sprites or serialized cardinal barriers. Individual slices can share an aisle. These are room measurements and not engine path queries.",
            "generic_furniture": "The fixture metric uses explicit tags. Untagged generic movable solids are separately counted by IsMoveAble with a collision flag and left uncategorized.",
        },
        "coverage": dict(sorted(coverage.items())),
        "groups": groups,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    parser.add_argument("tile_definitions_directory", type=Path)
    parser.add_argument("--game-jar", type=Path)
    parser.add_argument("--java")
    parser.add_argument("--javac", default="javac")
    args = parser.parse_args()
    install = args.tile_definitions_directory.resolve().parents[1]
    jar = args.game_jar or install / "projectzomboid.jar"
    bundled = install / "jre64/bin/java.exe"
    java = args.java or (str(bundled) if bundled.is_file() else "java")
    print(json.dumps(audit(args.map_directory, args.tile_definitions_directory,
                           legacy_resolver(jar, java, args.javac)), indent=2))
