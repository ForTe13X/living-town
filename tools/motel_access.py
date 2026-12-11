"""Measure single-entry guest rooms, their bathrooms, and connected exterior approaches."""

import argparse
import itertools
import json
from collections import Counter, defaultdict
from dataclasses import dataclass
from pathlib import Path
from statistics import median

from attached_home_routes import read_edges
from building_inventory import CELL_TILES, read_buildings
from fringe_building_inventory import indoor_records
from fringe_door_inventory import load_tile_properties, selected_stacks
from large_home_plates import street_reach
from mixed_use_inventory import (
    Room,
    address_rooms,
    exterior_context,
    legacy_resolver,
    offset,
)
from shapely import STRtree

GUEST_LABELS = {"motelroom", "motelroomoccupied"}
DIRECTIONS = ((0, -1), (1, 0), (0, 1), (-1, 0))
FURNITURE_NAMES = {
    b"Bed",
    b"Beds",
    b"Chair",
    b"Table",
    b"Dresser",
    b"Cabinet",
    b"Mini Fridge",
    b"Television",
    b"Lamp",
    b"Sofa",
    b"Mirror",
    b"Desk",
    b"Bench",
    b"Nightstand",
    b"Side Table",
    b"Wardrobe",
    b"Fridge",
    b"Trash Can",
    b"Armchair",
}


def histogram(values):
    return dict(sorted(Counter(values).items()))


def sizes(values):
    return (
        {"min": min(values), "median": median(values), "max": max(values)}
        if values
        else {}
    )


def lodging_records(root):
    headers = sorted(root.glob("*.lotheader"))
    if not headers:
        raise ValueError(f"No map headers in {root}")
    selected = {}
    total = 0
    for path in headers:
        ox, oy = (int(i) * CELL_TILES for i in path.stem.split("_"))
        for index, record in enumerate(read_buildings(path, normalize_names=False)):
            total += 1
            rooms = [
                Room(label, z, rectangles)
                for label, z, rectangles, _ in record
                if z >= 0 and rectangles
            ]
            if any(room.label in GUEST_LABELS for room in rooms):
                selected[ox, oy, index] = rooms, 0, 0
    return len(headers), total, selected


def boundaries(points):
    for inside in points:
        for dx, dy in DIRECTIONS:
            outside = offset(inside, dx, dy)
            if outside not in points:
                yield inside, outside, tuple(sorted((inside, outside)))


def partition_signature(points, bath, tiles):
    """Mark room centers and typed edge midpoints on a doubled lattice."""
    features = {
        (2 * x, 2 * y, "bath" if (x, y, z) in bath else "guest") for x, y, z in points
    }
    for point in points:
        for dx, dy in DIRECTIONS:
            other = offset(point, dx, dy)
            edge = tuple(sorted((point, other)))
            if edge in tiles.door or edge in tiles.wall:
                role = "door" if edge in tiles.door else "barrier"
                features.add((point[0] + other[0], point[1] + other[1], role))
    signatures = []
    for swap in (False, True):
        for sx, sy in ((1, 1), (-1, 1), (1, -1), (-1, -1)):
            oriented = [
                (sx * (y if swap else x), sy * (x if swap else y), kind)
                for x, y, kind in features
            ]
            x0 = min(x for x, _, _ in oriented)
            y0 = min(y for _, y, _ in oriented)
            signatures.append(
                tuple(sorted((x - x0, y - y0, kind) for x, y, kind in oriented))
            )
    return min(signatures)


def room_ownership(owners, labels):
    cells = defaultdict(set)
    indoor = {}
    ambiguous = set()
    for point, room_ids in owners.items():
        for room_id in room_ids:
            cells[room_id].add(point)
        inside = [room for room in room_ids if labels[room] != "emptyoutside"]
        if len(inside) == 1:
            indoor[point] = inside[0]
        elif len(inside) > 1:
            ambiguous.update(inside)
    return cells, indoor, ambiguous


def furniture(install, root, guest_owners):
    flags = load_tile_properties(install / "media/tile_definitions")
    stacks = list(selected_stacks(root, set(guest_owners), Counter()))
    java = install / "jre64/bin/java.exe"
    resolve = legacy_resolver(install / "projectzomboid.jar", str(java), "javac")
    aliases = resolve({name for _, stack in stacks for name in stack})
    beds = set()
    items = defaultdict(Counter)
    for point, stack in stacks:
        for name in stack:
            props = flags.get(aliases.get(name, name), {})
            item = props.get(b"CustomName")
            if b"bed" in props and item in {b"Bed", b"Beds"}:
                beds.add(point)
            if item in FURNITURE_NAMES:
                items[guest_owners[point]][item] += 1
    return beds, items


@dataclass
class Guest:
    record: tuple
    label: str
    level: int
    area: int
    neighbors: tuple
    bed: bool
    items: tuple
    entry: tuple = ()
    approach: str = ""
    bath_area: int = 0
    bath_doors: int = 0
    dimensions: tuple = ()
    signature: tuple = ()


def measure_guest(
    room,
    cells,
    indoor,
    labels,
    ambiguous,
    tiles,
    closed,
    beds,
    items,
    context,
    *,
    balcony_exit=None,
):
    points = cells[room]
    portals = [(a, b) for a, b, edge in boundaries(points) if edge in tiles.door]
    guest = Guest(
        room[0],
        labels[room],
        next(iter(points))[2],
        len(points),
        tuple(context(b) for _, b in portals),
        bool(points & beds),
        tuple(sorted(items[room].items())),
    )
    bathrooms = {
        indoor[b] for _, b in portals if b in indoor and labels[indoor[b]] == "bathroom"
    }
    if len(bathrooms) != 1 or room in ambiguous or bathrooms & ambiguous:
        return guest
    bath = cells[next(iter(bathrooms))]
    unit = points | bath
    if not unit <= tiles.supported:
        return guest
    entries = []
    for inside, outside, edge in boundaries(unit):
        if edge in tiles.door:
            entries.append((inside, outside))
        elif edge not in tiles.wall and outside in tiles.supported:
            return guest
    if balcony_exit is not None:
        if balcony_exit not in entries or balcony_exit[0] not in points:
            return guest
        entries.remove(balcony_exit)
    if len(entries) != 1 or entries[0][0] not in points:
        return guest
    for region, blocked in ((unit, tiles.wall), (points, closed), (bath, closed)):
        if street_reach(region, (), [next(iter(region))], blocked) != region:
            return guest
    guest.entry = entries[0]
    guest.approach = context(guest.entry[1])
    guest.bath_area = len(bath)
    guest.bath_doors = sum(b in bath for _, b in portals)
    guest.dimensions = tuple(
        1 + max(p[i] for p in unit) - min(p[i] for p in unit) for i in (0, 1)
    )
    guest.signature = partition_signature(unit, bath, tiles)
    return guest


def exterior_example(install, root, selected, groups, indoor, labels, grade):
    candidates = [
        guests
        for guests in groups.values()
        if all(g.level == 0 and g.approach == "outside-grade" for g in guests)
        and len({g.signature for g in guests}) == 1
    ]
    if not candidates:
        return None
    guests = max(candidates, key=len)
    record = guests[0].record
    inside = {p for p, room in indoor.items() if p[2] == 0 and room[0] == record}
    # Bound the search around this building. Reached cells give a lower bound
    # on the outdoor component; the route itself stays within the search window.
    ranges = [
        range(min(p[i] for p in inside) - 8, max(p[i] for p in inside) + 9)
        for i in (0, 1)
    ]
    local = {(x, y, 0) for x in ranges[0] for y in ranges[1]}
    tiles, _ = read_edges(install, root, local)
    open_air = {
        p for p in local & tiles.supported if exterior_context(p, grade) is not None
    }
    start = guests[0].entry[1]
    reached = (
        street_reach(open_air, (), [start], tiles.wall | tiles.door)
        if start in open_air
        else set()
    )
    entry_labels = Counter()
    for a, b in tiles.door:
        for inner, outer in ((a, b), (b, a)):
            if inner in inside and outer in reached:
                entry_labels[labels[indoor[inner]]] += 1

    rows = defaultdict(list)
    for guest in guests:
        a, b = guest.entry
        dx, dy = b[0] - a[0], b[1] - a[1]
        fixed, along = (0, 1) if dx else (1, 0)
        rows[dx, dy, a[fixed]].append(a[along])
    frontages = []
    for (dx, dy, _), positions in sorted(rows.items()):
        positions.sort()
        frontages.append(
            {
                "outward_normal": [dx, dy],
                "doors": len(positions),
                "pitch_histogram": histogram(
                    b - a for a, b in itertools.pairwise(positions)
                ),
            }
        )
    return {
        "selection": "Largest grade-only record whose guest rooms are all verified exterior pairs of one canonical shape",
        "record_room_labels": histogram(room.label for room in selected[record][0]),
        "guest_rooms": len(guests),
        "guest_label_split": histogram(g.label for g in guests),
        "guest_area": histogram(g.area for g in guests),
        "bath_area": histogram(g.bath_area for g in guests),
        "guest_bath_envelope_dimensions": histogram(
            f"{g.dimensions[0]}x{g.dimensions[1]}" for g in guests
        ),
        "ordinary_guest_bath_door_count": histogram(g.bath_doors for g in guests),
        "frontages": frontages,
        "observed_guest_furniture_count_patterns": len({g.items for g in guests}),
        "observed_guest_furniture_count_patterns_by_label": {
            label: len({g.items for g in guests if g.label == label})
            for label in sorted(GUEST_LABELS)
        },
        "outside_supported_cells_reached_with_doors_closed": len(reached),
        "exterior_approaches_reached_from_first_with_doors_closed": sum(
            g.entry[1] in reached for g in guests
        ),
        "building_doors_adjoining_same_exterior_component_by_inside_room": dict(
            sorted(entry_labels.items())
        ),
    }


def bay_reuse(by_shape, district_tiles=1024):
    """Compare physically verified guest/bath modules at several independent scales."""
    tally = defaultdict(Counter)
    prevalence = Counter()
    for group in by_shape.values():
        records = {g.record for g in group}
        districts = {(r[0] // district_tiles, r[1] // district_tiles) for r in records}
        prevalence[len(records)] += 1
        for guest in group:
            others = [g for g in group if g is not guest]
            same_site = [g for g in others if g.record == guest.record]
            flags = {
                "verified": True,
                "same_floor_same_site": any(g.level == guest.level for g in same_site),
                "other_floor_same_site": any(g.level != guest.level for g in same_site),
                "another_building": len(records) > 1,
                "another_district": len(districts) > 1,
                "different_approach": any(g.approach != guest.approach for g in others),
                "different_furnishing_counts": any(g.items != guest.items for g in others),
            }
            for cohort in ("all", "approach/" + guest.approach):
                for name, present in flags.items():
                    tally[cohort][name] += int(present)
    return {
        "district_side_tiles": district_tiles,
        "motifs_by_number_of_distinct_buildings": dict(sorted(prevalence.items())),
        "guest_instances_with_a_matching_guest": dict(sorted(tally.items())),
    }


def audit(install, map_name):
    root = install / "media/maps" / map_name
    headers, total, selected = lodging_records(root)
    owners, labels = address_rooms(selected)
    cells, indoor, ambiguous = room_ownership(owners, labels)
    wanted = {
        offset(p, dx, dy) for p in owners for dx, dy in DIRECTIONS
    } | owners.keys()
    tiles, coverage = read_edges(install, root, wanted)
    closed = tiles.wall | tiles.door
    beds, items = furniture(
        install, root, {p: r for p, r in indoor.items() if labels[r] in GUEST_LABELS}
    )
    grade = STRtree([record[1] for record in indoor_records(root)[1]])

    def context(point):
        if point in indoor:
            return labels[indoor[point]]
        if point[2] == 0 and exterior_context(point, grade) is not None:
            return "outside-grade"
        if any(labels[r] == "emptyoutside" for r in owners.get(point, ())):
            return "emptyoutside-upper" if point[2] else "emptyoutside-grade"
        return "unlabeled-upper" if point[2] else "other-indoor-grade"

    by_record = defaultdict(list)
    by_shape = defaultdict(list)
    for room in sorted(cells):
        if labels[room] in GUEST_LABELS:
            guest = measure_guest(
                room,
                cells,
                indoor,
                labels,
                ambiguous,
                tiles,
                closed,
                beds,
                items,
                context,
            )
            by_record[guest.record].append(guest)
            if guest.entry:
                by_shape[guest.signature].append(guest)
    guests = [g for group in by_record.values() for g in group]
    paired = [g for group in by_shape.values() for g in group]
    mixed = [group for group in by_shape.values() if len({g.label for g in group}) > 1]
    return {
        "map": map_name,
        "headers": headers,
        "records_scanned": total,
        "records_with_guest_labels": len(selected),
        "guest_labels": histogram(g.label for g in guests),
        "guest_room_instances": len(guests),
        "ambiguous_guest_labels": sum(labels[r] in GUEST_LABELS for r in ambiguous),
        "packed": dict(coverage),
        "guest_rooms_with_direct_grade_exterior_door": sum(
            "outside-grade" in g.neighbors for g in guests
        ),
        "guest_rooms_with_direct_hall_door": sum("hall" in g.neighbors for g in guests),
        "verified_single_entry_guest_bath_pairs": len(paired),
        "verified_pairs_by_approach": histogram(g.approach for g in paired),
        "verified_at_each_level": {
            str(z): histogram(g.approach for g in paired if g.level == z)
            for z in sorted({g.level for g in guests})
        },
        "verified_guest_room_area": sizes([g.area for g in paired]),
        "verified_bathroom_area": sizes([g.bath_area for g in paired]),
        "verified_total_area": sizes([g.area + g.bath_area for g in paired]),
        "paired_with_explicit_bed": sum(g.bed for g in paired),
        "unique_oriented_reflected_geometry_classes": len(by_shape),
        "bay_reuse": bay_reuse(by_shape),
        "geometry_classes_shared_by_labels": len(mixed),
        "pairs_in_shared_classes": sum(map(len, mixed)),
        "shared_classes_with_different_observed_prop_counts": sum(
            len({g.items for g in group}) > 1 for group in mixed
        ),
        "within_record_shared_classes": sum(
            len({g.label for g in group if g.record == record}) > 1
            for group in mixed
            for record in {g.record for g in group}
        ),
        "witness": exterior_example(
            install, root, selected, by_record, indoor, labels, grade
        ),
        "method": (
            "Exact guest labels on nonnegative storeys. Each pair has whole, solid, connected guest "
            "and bath rooms with an ordinary door between them, one entry into the guest side and "
            "no other opening onto supported floor. Ground exterior excludes the complete mapped "
            "indoor grade union. An upper outdoor label identifies local frontage. Structural "
            "equivalence retains guest/bath cells and barrier/door edges under translation, rotation "
            "and reflection. Selected furniture counts are sprite incidences, including multi-tile items. "
            "The structural graph omits locks, occupants, movement around furniture and runtime changes."
        ),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("installation", type=Path)
    parser.add_argument("--map", default="Muldraugh, KY")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    report = json.dumps(audit(args.installation.resolve(), args.map), indent=2)
    if args.output:
        args.output.write_text(report + "\n", encoding="utf-8")
    else:
        print(report)
