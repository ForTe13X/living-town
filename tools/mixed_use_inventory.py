"""Measure baked retail with upper domestic room programs in an installed base map.

The strict cohort pairs a grade sales-room label with an upper floor containing
all of bedroom/kidsbedroom, kitchen, and bathroom in the same BuildingDef.
Food-service is a separately reported comparison. Room labels describe intended
use. One record can include several tenants, shops, or dwellings.

Door evidence covers the normal single-leaf IsoDoor types. Exterior includes all
edges between a grade indoor room and another square outside known grade unions.
Road proximity uses display primary/secondary/tertiary polygons as context.
These measurements do not identify a front door or prove a walkable street path.
The local game JAR resolves legacy sprite names exactly as IsoCell.PlaceLot
does. javac compiles a small reflection wrapper in a temporary directory, and
the installed JVM executes it. The audit prints only aggregate results.

IsoGridSquare.HasStairsNorth/West and getStairs use bottom/middle/top sprite
types. AddStairs and CalculateCollide confirm that the upper landing is one
tile north/west of the top tread at z+1. A verified packed flight requires all
three aligned treads and a solid-floor sprite at the known upper landing.
An exterior door into the lower approach's room indicates a candidate separate
entrance. Neither room sharing nor the absence of a packed ordinary swing door
establishes fully navigable or segregated circulation at runtime.
"""

import argparse
from collections import Counter, defaultdict
from dataclasses import dataclass
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from common.proc_guard import run_bounded

from shapely import Point, Polygon, STRtree, get_parts, make_valid, union_all

from building_inventory import CELL_TILES, area, read_buildings, row_mask
from fringe_building_inventory import indoor_records
from fringe_door_inventory import DIRECTIONS, load_tile_properties, selected_stacks, swing_kind
from frontage_inventory import features, percentiles

RETAIL = frozenset("""
    artstore bookstore candystore clothesstore clothingstore conveniencestore
    cornerstore departmentstore electronicsstore electronicstore furniturestore
    gardenstore gasstore generalstore giftstore glassesstore grocery gunstore
    housewarestore jewelrystore knifestore leatherclothesstore liquorstore
    musicstore pawnshop petstore pharmacy plazastore1 sewingstore shoestore
    sportstore tobaccostore toolstore toystore ww_generalstore
    ww_toolstore zippeestore butchery butcher florist
""".split())
FOOD = frozenset("""
    bakery bar barcountertwiggy burgerdining cafe chineserestaurant diner
    icecream italianrestaurant pizzawhirled restaurant restaurantdining
    restaurantdining_fancy sushidining ww_bar
""".split())
CIRCULATION = frozenset("hall hallway corridor stairwell lobby".split())
BEDROOM = frozenset({"bedroom", "kidsbedroom"})
DOMESTIC = BEDROOM | frozenset("kitchen bathroom livingroom diningroom laundry closet".split())
STOCK = frozenset("""
    stockroom storage artstorage bookstorage bookstorestorage candystorage
    clothesstorage clothesstorestorage clothingstorage cornerstorestorage
    electronicsstorage furniturestorage furniturestorestorage garagestorage
    gasstorage generalstorestorage giftstorestorage grocerystorage groceryfreezer
    gunstorestorage liquorstorage pawnshopstorage pharmacystorage producestorage
    sportstorage toolstorage toolstorestorage toystorestorage zippeestorage
""".split())
ROAD_CLASSES = {"primary", "secondary", "tertiary"}
STAIRS = {
    (0, -1): (b"stairsBN", b"stairsMN", b"stairsTN"),
    (-1, 0): (b"stairsBW", b"stairsMW", b"stairsTW"),
}
ROAD_NEAR_TILES = 6


@dataclass(frozen=True)
class Room:
    label: str
    level: int
    rectangles: tuple


def room_use(label):
    if label in RETAIL:
        return "retail"
    if label in FOOD:
        return "food_service"
    if label in CIRCULATION:
        return "circulation"
    if label in DOMESTIC:
        return "domestic"
    if label in STOCK:
        return "stock_or_service"
    return "other"


def candidate_records(map_root):
    headers = sorted(map_root.glob("*.lotheader"))
    packs = {path.stem.removeprefix("world_") for path in map_root.glob("world_*.lotpack")}
    if not headers or {path.stem for path in headers} != packs:
        raise ValueError("Expected paired lot headers and packs")
    census = Counter(header_cells=len(headers))
    homes = {}
    for path in headers:
        x, y = (int(v) * CELL_TILES for v in path.stem.split("_"))
        for index, record in enumerate(read_buildings(path)):
            census["building_records"] += 1
            rooms = [Room(label, z, rectangles) for label, z, rectangles, _ in record
                     if label != "emptyoutside" and rectangles]
            labels = defaultdict(set)
            for room in rooms:
                labels[room.level].add(room.label)
            grade = labels[0]
            census["records_with_grade_retail_label"] += bool(grade & RETAIL)
            census["records_with_grade_food_service_label"] += bool(grade & FOOD)
            if not grade & (RETAIL | FOOD):
                continue
            upper_sleep = {z for z, names in labels.items() if z > 0 and names & BEDROOM}
            upper_full = {z for z in upper_sleep if {"kitchen", "bathroom"} <= labels[z]}
            if upper_sleep:
                census["grade_retail_with_upper_sleeping_label"] += bool(grade & RETAIL)
                census["grade_food_service_with_upper_sleeping_label"] += bool(grade & FOOD)
            if upper_full:
                groups = {name for name, allowed in [("strict_retail", RETAIL), ("food_service", FOOD)]
                          if grade & allowed}
                homes[x, y, index] = (rooms, groups, upper_full)
    return homes, census


def address_rooms(homes):
    owners = defaultdict(set)
    labels = {}
    for address, (rooms, _, _) in homes.items():
        ox, oy, _ = address
        for index, room in enumerate(rooms):
            if room.level < 0:
                continue
            key = address, index
            labels[key] = room.label
            for x, y, width, depth in room.rectangles:
                for yy in range(oy + y, oy + y + depth):
                    for xx in range(ox + x, ox + x + width):
                        owners[xx, yy, room.level].add(key)
    return owners, labels


def road_context(map_root):
    roads = []
    for _, kind, rings, tags in features((map_root / "worldmap.xml.bin").read_bytes()):
        if tags.get("highway") not in ROAD_CLASSES or kind != "Polygon" or not rings:
            continue
        if any(len(ring) < 3 for ring in rings):
            continue
        road = Polygon(rings[0], rings[1:])
        if not road.is_valid:
            road = union_all([part for part in get_parts(make_valid(road))
                              if part.geom_type in ("Polygon", "MultiPolygon") and part.area > 0])
        if road.area > 0:
            roads.append(road)
    if not roads:
        raise ValueError("Missing display road polygons")
    return roads, STRtree(roads)


def offset(point, dx, dy, dz=0):
    x, y, z = point
    return x + dx, y + dy, z + dz


def exterior_context(point, global_grade):
    x, y, _ = point
    square_mid = Point(x + 0.5, y + 0.5)
    return square_mid if len(global_grade.query(square_mid, predicate="intersects")) == 0 else None


def legacy_resolver(jar, java, javac):
    def apply(names):
        helper = Path(__file__).resolve().with_name("mixed_use_tile_names.java")
        with tempfile.TemporaryDirectory(prefix="mixed-use-tile-names-") as workspace:
            run_bounded([javac, "-d", workspace, str(helper)], cwd=workspace, check=True)
            result = run_bounded(
                [java, "-cp", os.pathsep.join((str(jar.resolve()), workspace)), "MixedUseTileNames"],
                input=b"\n".join(sorted(names)) + b"\n", stdout=subprocess.PIPE,
                cwd=workspace, check=True,
            )
        return dict(line.split(b"\t", 1) for line in result.stdout.splitlines())
    return apply


def scan_layers(map_root, definitions, owners, resolve_names):
    requested = set(owners)
    for point in owners:
        requested.update((offset(point, 1, 0), offset(point, 0, 1)))
        if point[2] > 0:
            # Include every possible tread/approach below a labeled landing.
            for step in range(1, 5):
                requested.update((offset(point, step, 0, -1), offset(point, 0, step, -1)))
    props = load_tile_properties(definitions)
    kinds = {name: swing_kind(name, props) for name in props}
    stair_flags = {flag for flight in STAIRS.values() for flag in flight}
    coverage = Counter(requested_tile_stacks=len(requested))
    stacks = list(selected_stacks(map_root, requested, coverage))
    names = {name for _, sprites in stacks for name in sprites}
    remapped = resolve_names(names)
    coverage["distinct_names_observed_before_legacy_resolution"] = len(names)
    coverage["distinct_legacy_names_rewritten"] = len(remapped)
    solid = set()
    steps = {}
    door_edges = []
    for at, before in stacks:
        sprites = [remapped.get(name, name) for name in before]
        coverage["nonempty_requested_stacks"] += 1
        coverage["unresolved_nonempty_sprite_references"] += sum(bool(name) and name not in props for name in sprites)
        coverage["sprite_references_with_changed_ordinary_door_class"] += sum(
            kinds.get(old) != kinds.get(new) for old, new in zip(before, sprites)
        )
        flags = set().union(*(props.get(name, {}) for name in sprites))
        if b"solidfloor" in flags:
            solid.add(at)
        if flags & stair_flags:
            steps[at] = flags & stair_flags
        axes = Counter(kinds.get(name) for name in sprites)
        coverage["excluded_door_typed_sprite_refs"] += sum(
            name in props and kinds[name] is None and bool(props[name].keys() & DIRECTIONS.keys())
            for name in sprites
        )
        for axis, (dx, dy) in DIRECTIONS.items():
            if axes[axis] == 0:
                continue
            across = offset(at, dx, dy)
            sides = [owners.get(at, set()), owners.get(across, set())]
            if not any(sides):
                continue
            if axes[axis] != 1 or any(len(side) > 1 for side in sides):
                coverage["ambiguous_door_edges_excluded"] += 1
                continue
            door_edges.append((at, across, *(next(iter(side), None) for side in sides)))
            coverage["same_axis_frame_on_door_carrier"] += b"DoorWall" + axis[-1:] in flags
    return coverage, door_edges, solid, steps


def measure_stairs(steps, solid, owners, labels, grade):
    flights = defaultdict(list)
    diagnostics = Counter()
    for at, kinds in sorted(steps.items()):
        for (dx, dy), (bottom, middle, top) in STAIRS.items():
            if top not in kinds:
                continue
            mid, base = offset(at, -dx, -dy), offset(at, -2 * dx, -2 * dy)
            lower, upper = offset(at, -3 * dx, -3 * dy), offset(at, dx, dy, 1)
            if middle not in steps.get(mid, ()) or bottom not in steps.get(base, ()):
                diagnostics["top_candidates_without_complete_aligned_run"] += 1
                continue
            diagnostics["complete_three_tread_runs"] += 1
            land = owners.get(upper, set())
            if len(land) != 1 or upper not in solid:
                diagnostics["runs_without_single_labeled_solid_upper_landing"] += 1
                continue
            (upper_room,) = land
            address = upper_room[0]
            occupants = owners.get(lower, set())
            if len(occupants) > 1 or any(room[0] != address for room in occupants):
                diagnostics["ambiguous_or_other_building_lower_approach"] += 1
                continue
            if any(room[0] != address for point in (base, mid, at) for room in owners.get(point, ())):
                diagnostics["stride_intersects_other_selected_building"] += 1
                continue
            lower_room = next(iter(occupants), None)
            outside = lower[2] == 0 and exterior_context(lower, grade) is not None
            if lower_room is not None:
                lower_type = room_use(labels[lower_room])
            else:
                lower_type = "outside_known_grade_indoors" if outside else "unassigned"
            flights[address].append((at[2], lower_room, lower_type, upper_room, lower in solid))
    return flights, diagnostics


def summarize_doors(edges, labels, grade, roads, road_index):
    exterior = defaultdict(list)
    interior = defaultdict(list)
    diagnostics = Counter()
    for position, across, a, b in edges:
        if a is not None and b is not None:
            if a != b and a[0] == b[0]:
                interior[a[0]].append((position[2], a, b))
            else:
                diagnostics["same_room_or_cross_record_edges"] += 1
        elif position[2] == 0:
            room = a if a is not None else b
            outside = position if a is None else across
            if exterior_context(outside, grade) is None:
                diagnostics["grade_single_target_side_with_other_indoor_coverage"] += 1
                continue
            midpoint = Point((position[0] + across[0]) / 2 + 0.5,
                             (position[1] + across[1]) / 2 + 0.5)
            distance = midpoint.distance(roads[road_index.nearest(midpoint)])
            exterior[room[0]].append((room, labels[room], distance))
        else:
            diagnostics["upper_single_target_room_edges"] += 1
    return exterior, interior, diagnostics


def distribution(values):
    return {"n": len(values), "p10_p50_p90": percentiles(values)}


def floor_mix(records, group):
    heights = Counter()
    rooms_by_level = defaultdict(list)
    area_by_level = defaultdict(list)
    labels_by_level = defaultdict(Counter)
    area_by_use = defaultdict(list)
    grade_shop_widths, complete_ratios = [], []
    complete_levels = Counter()
    for rooms, _, complete in records.values():
        by_level = defaultdict(list)
        for room in rooms:
            by_level[room.level].append(room)
        heights[sum(z >= 0 for z in by_level)] += 1
        complete_levels.update(complete)
        grade_area = 0
        for z, items in sorted(by_level.items()):
            level_area = area(row_mask([rect for room in items for rect in room.rectangles]))
            if z == 0:
                grade_area = level_area
            if z in complete:
                complete_ratios.append(level_area / grade_area)
            area_by_level[z].append(level_area)
            rooms_by_level[z].append(len(items))
            labels_by_level[z].update(room.label for room in items)
            for room in items:
                key = f"grade_{room_use(room.label)}" if z == 0 else f"upper_{room_use(room.label)}"
                if z >= 0:
                    area_by_use[key].append(area(row_mask(room.rectangles)))
                if z == 0 and room_use(room.label) == group:
                    min_x = min(x for x, _, _, _ in room.rectangles)
                    min_y = min(y for _, y, _, _ in room.rectangles)
                    max_x = max(x + w for x, _, w, _ in room.rectangles)
                    max_y = max(y + h for _, y, _, h in room.rectangles)
                    grade_shop_widths.append(min(max_x - min_x, max_y - min_y))
    return {
        "above_grade_labeled_level_count": dict(sorted(heights.items())),
        "levels_containing_all_three_upper_domestic_labels": dict(sorted(complete_levels.items())),
        "by_signed_level": {
            z: {"typed_room_records": distribution(rooms_by_level[z]),
                "indoor_union_tiles2": distribution(area_by_level[z]),
                "room_label_counts": dict(sorted(labels_by_level[z].items()))}
            for z in sorted(rooms_by_level)
        },
        "individual_room_area_tiles2_by_use": {key: distribution(values) for key, values in sorted(area_by_use.items())},
        "grade_public_room_shorter_envelope_side_tiles": distribution(grade_shop_widths),
        "complete_upper_to_grade_indoor_union_area_ratio": distribution(complete_ratios),
    }


def access_mix(records, group, exterior, interior, flights, labels):
    counts = Counter()
    doors_by_label, records_by_label, grade_door_count = Counter(), Counter(), Counter()
    stairs_by_from_level = Counter()
    grade_lower, grade_upper = Counter(), Counter()
    grade_lower_labels, grade_upper_labels = Counter(), Counter()
    grade_to_complete_labels = Counter()
    public_door_evidence = []
    for address, (_, _, complete) in records.items():
        doors = exterior.get(address, ())
        edges = interior.get(address, ())
        runs = flights.get(address, ())
        grade_door_count[len(doors)] += 1
        counts["records_with_grade_boundary_door"] += bool(doors)
        doors_by_label.update(label for _, label, _ in doors)
        records_by_label.update({label for _, label, _ in doors})
        public = [distance for _, label, distance in doors if room_use(label) == group]
        public_entries = {room for room, label, _ in doors if room_use(label) == group}
        public_door_evidence.extend(public)
        counts["records_with_direct_public_room_grade_door"] += bool(public)
        counts["records_with_direct_public_room_grade_door_within_six_tiles_of_display_road"] += any(
            d <= ROAD_NEAR_TILES for d in public
        )
        circulation_entries = {room for room, label, _ in doors if label in CIRCULATION}
        circulation_links = any(z == 0 and {room_use(labels[a]), room_use(labels[b])} == {group, "circulation"}
                                for z, a, b in edges)
        stock_links = any(z == 0 and {room_use(labels[a]), room_use(labels[b])} == {group, "stock_or_service"}
                          for z, a, b in edges)
        counts["records_with_grade_swing_door_between_public_and_circulation_rooms"] += circulation_links
        counts["records_with_grade_swing_door_between_public_and_stock_rooms"] += stock_links
        counts["records_with_grade_circulation_room_exterior_swing_door"] += bool(circulation_entries)
        counts["records_with_both_public_and_circulation_grade_boundary_doors"] += bool(public and circulation_entries)
        counts["records_with_verified_flight_to_any_labeled_level"] += bool(runs)
        stairs_by_from_level.update(z for z, _, _, _, _ in runs)
        grade_runs = [(lower, kind, upper, is_solid) for z, lower, kind, upper, is_solid in runs if z == 0]
        grade_lower.update(kind for _, kind, _, _ in grade_runs)
        grade_upper.update(room_use(labels[upper]) for _, _, upper, _ in grade_runs)
        grade_lower_labels.update(labels[room] if room is not None else kind for room, kind, _, _ in grade_runs)
        grade_upper_labels.update(labels[room] for _, _, room, _ in grade_runs)
        counts["records_with_verified_grade_flight"] += bool(grade_runs)
        counts["records_with_verified_grade_flight_into_complete_first_upper_floor"] += bool(grade_runs and 1 in complete)
        counts["records_with_grade_flight_lower_approach_outside_known_indoor_coverage"] += any(
            kind == "outside_known_grade_indoors" and is_solid for _, kind, _, is_solid in grade_runs
        )
        counts["records_with_grade_flight_lower_approach_in_public_room"] += any(
            kind == group and is_solid for _, kind, _, is_solid in grade_runs
        )
        counts["records_with_public_exterior_door_in_lower_stair_approach_room"] += any(
            lower in public_entries and is_solid for lower, _, _, is_solid in grade_runs
        )
        same_room_landings = [upper for lower, _, upper, is_solid in grade_runs
                              if public and lower in circulation_entries and is_solid]
        same_room_witness = bool(same_room_landings)
        counts["records_with_public_exterior_door_and_distinct_circulation_entry_in_lower_stair_approach_room"] += same_room_witness
        counts["same_room_witnesses_with_grade_swing_link_between_public_and_circulation"] += same_room_witness and circulation_links
        counts["same_room_witnesses_with_complete_first_upper_floor"] += same_room_witness and 1 in complete
        counts["same_room_witnesses_with_upper_circulation_landing"] += any(
            labels[upper] in CIRCULATION for upper in same_room_landings
        )
        grade_to_complete_labels.update(labels[upper] for _, _, upper, _ in grade_runs if 1 in complete)
    return {
        "record_counts": dict(sorted(counts.items())),
        "grade_boundary_door_count_histogram": dict(sorted(grade_door_count.items())),
        "grade_boundary_door_edges_by_exact_inside_label": dict(sorted(doors_by_label.items())),
        "records_with_grade_boundary_door_by_exact_inside_label": dict(sorted(records_by_label.items())),
        "public_grade_edge_midpoint_to_display_road_tiles": distribution(public_door_evidence),
        "verified_flights_by_origin_level": dict(sorted(stairs_by_from_level.items())),
        "grade_stair_lower_approach_by_use": dict(sorted(grade_lower.items())),
        "grade_stair_upper_landing_by_use": dict(sorted(grade_upper.items())),
        "grade_stair_lower_approach_by_label": dict(sorted(grade_lower_labels.items())),
        "grade_stair_upper_landing_by_label": dict(sorted(grade_upper_labels.items())),
        "grade_stair_landing_labels_when_first_upper_is_complete": dict(sorted(grade_to_complete_labels.items())),
    }


def audit(map_root, tile_definitions, resolve_names):
    homes, census = candidate_records(map_root)
    _, all_indoor = indoor_records(map_root)
    grade = STRtree([record[1] for record in all_indoor])
    roads, road_index = road_context(map_root)
    owners, labels = address_rooms(homes)
    coverage, door_edges, solid, steps = scan_layers(map_root, tile_definitions, owners, resolve_names)
    exterior, interior, door_diagnostics = summarize_doors(door_edges, labels, grade, roads, road_index)
    flights, stair_diagnostics = measure_stairs(steps, solid, owners, labels, grade)

    groups = {}
    for cohort, public_function in [("strict_retail", "retail"), ("food_service", "food_service")]:
        records = {address: record for address, record in homes.items() if cohort in record[1]}
        lower = {address: record for address, record in records.items()
                 if len({room.level for room in record[0] if room.level >= 0}) in (2, 3)}
        groups[cohort] = {
            "building_records": len(records),
            "program": floor_mix(records, public_function),
            "physical_access": access_mix(records, public_function, exterior, interior, flights, labels),
            "two_or_three_above_grade_levels": {
                "building_records": len(lower),
                "physical_access": access_mix(lower, public_function, exterior, interior, flights, labels),
            },
        }
    return {
        "scope": {
            "grade_sales_label_allowlist": sorted(RETAIL),
            "grade_food_service_label_allowlist": sorted(FOOD),
            "circulation_label_allowlist": sorted(CIRCULATION),
            "upper_full_program": "Bedroom or kidsbedroom, kitchen and bathroom on the same signed level above zero.",
            "grade_exterior_door": "One endpoint in a labeled room and one outside all known grade indoor unions.",
            "tile_name_resolution": "Installed IsoChunk.Fix2x followed by the runtime order of built-in binary tile definitions.",
            "road_proximity": "Geometric midpoint distance to mapped primary, secondary or tertiary road surface. It does not test walking access.",
            "stair_witness": "Aligned bottom, middle and top treads and an unambiguous solid-floor upper landing.",
            "separate_entry_candidate": "One exterior door into a public room and another into the same circulation RoomDef as a solid lower stair approach. Scoped to classified swing-door evidence.",
            "overlap_between_strict_cohorts": sum(len(groups) > 1 for _, groups, _ in homes.values()),
        },
        "base_map_census": dict(sorted(census.items())),
        "payload_coverage": {**dict(sorted(coverage.items())), "unambiguous_attributed_door_edges": len(door_edges)},
        "door_diagnostics": dict(sorted(door_diagnostics.items())),
        "stair_diagnostics": dict(sorted(stair_diagnostics.items())),
        "cohorts": groups,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    parser.add_argument("tile_definitions_directory", type=Path)
    parser.add_argument("--game-jar", type=Path, help="Defaults to projectzomboid.jar in the install root")
    parser.add_argument("--java", help="Defaults to the bundled Windows JVM, then java on PATH")
    parser.add_argument("--javac", default="javac", help="Java compiler path or command")
    args = parser.parse_args()
    install = args.tile_definitions_directory.resolve().parents[1]
    jar = args.game_jar or install / "projectzomboid.jar"
    bundled = install / "jre64/bin/java.exe"
    java = args.java or (str(bundled) if bundled.is_file() else "java")
    print(json.dumps(audit(args.map_directory, args.tile_definitions_directory,
                           legacy_resolver(jar, java, args.javac)), indent=2))
