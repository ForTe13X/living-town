"""Count baked single-leaf swing-door edges in the matched sparse-home cohort.

Reads the local base map and binary tile definitions. Outputs aggregate counts
only. Exterior means one endpoint in the building's grade room union and the
other outside every known indoor union. Includes back and side entries. Room
names use exact normalized labels. Open arches, stand-alone frames, windows,
paired double-door leaves, garage doors and runtime additions are outside this
scan. Counts describe building records, which can contain several dwellings.
Requires Shapely 2.1+ through the existing display/indoor matching helper.

The audited 42.22.2 loader path is CellLoader.LoadCellBinaryChunk -> IsoLot.load
-> IsoCell.PlaceLot -> CellLoader.DoTileObjectCreation. The IsoWorld built-in
definition loader maps doorN/doorW to IsoObjectType. IsoDoor takes that axis
from CellLoader, and GridSquareEdgeElement.getOppositeSquare resolves the exact
north/west neighbor. This measures the baked doorway edge, independently of
the visible leaf position after opening. Applying the installed Fix2x name
rewrite to all 3,666 sprite types encountered in this cohort changes none of
their swing-door classes.
"""

import argparse
from collections import Counter, defaultdict
import io
import json
from pathlib import Path
import struct

from shapely import Point, STRtree

from building_inventory import CELL_TILES, CHUNK_TILES, read_buildings, read_count, read_ints, read_line
from fringe_building_inventory import (
    MIN_DISPLAY_COVERAGE, MIN_GRADE_COVERAGE, display_residences, indoor_records,
    positive_overlaps, strict_matches,
)

DEFINITIONS = (
    "newtiledefinitions.tiles", "tiledefinitions_erosion.tiles",
    "tiledefinitions_overlays.tiles", "tiledefinitions_b42chunkcaching.tiles",
    "tiledefinitions_noiseworks.patch.tiles", "jumbo_trees_big.tiles", "jumbo_trees.tiles",
)
DIRECTIONS = {b"doorN": (0, -1), b"doorW": (-1, 0)}
LARGE = {b"DoubleDoor", b"GarageDoor"}
PRIVATE = {"bedroom", "kidsbedroom", "bathroom"}
CHUNKS_PER_CELL = CELL_TILES // CHUNK_TILES


def load_tile_properties(directory):
    """Follow the built-in version-one definitions and property patch order."""
    properties = {}
    for filename in DEFINITIONS:
        source = io.BytesIO((directory / filename).read_bytes())
        if source.read(4) != b"tdef" or read_ints(source) != (1,):
            raise ValueError(f"Unexpected tile definition version: {filename}")
        for _ in range(read_count(source, 18)):
            sheet = read_line(source).strip()
            read_line(source)  # Texture name, unused in the edge census.
            width, height, _, tiles = read_ints(source, 4)
            if width <= 0 or height <= 0 or not 0 <= tiles <= width * height:
                raise ValueError(f"Unexpected tileset dimensions in {filename}")
            for index in range(tiles):
                flags = {read_line(source).strip(): read_line(source).strip()
                         for _ in range(read_count(source, 2))}
                name = sheet + b"_" + str(index).encode("ascii")
                if filename.endswith(".patch.tiles"):
                    if name in properties:
                        properties[name].update(flags)
                else:
                    properties[name] = flags
        if source.read(1):
            raise ValueError(f"Unread data in {filename}")
    return properties


def swing_kind(name, properties):
    """Accept an ordinary closed sprite or its verified open variant."""
    flags = properties[name]
    axes = flags.keys() & DIRECTIONS.keys()
    if len(axes) != 1 or flags.keys() & LARGE:
        return None
    (axis,) = axes
    if b"open" in flags:
        sheet, suffix = name.rsplit(b"_", 1)
        base = sheet + b"_" + str(int(suffix) - 2).encode("ascii")
        partner = properties.get(base, {})
        if partner.keys() & DIRECTIONS.keys() != axes or b"open" in partner or partner.keys() & LARGE:
            return None
    return axis


def read_lot_dictionary(path):
    source = io.BytesIO(path.read_bytes())
    if source.read(4) != b"LOTH" or read_ints(source) != (1,):
        raise ValueError("Expected a version-one lot header")
    dictionary = [read_line(source) for _ in range(read_count(source, 1))]
    width, height, low, high = read_ints(source, 4)
    if (width, height) != (CHUNK_TILES, CHUNK_TILES) or not -32 <= low <= high <= 31:
        raise ValueError("Unexpected header chunk dimensions or levels")
    return dictionary, low, high


def chunk_stacks(payload, low, high, dictionary, used_here):
    """Decode the lot's x-first, y-inner sequence; retain selected stacks only."""
    source = io.BytesIO(payload)
    size = CHUNK_TILES * CHUNK_TILES
    skip = 0
    for slot in range(size * (high - low + 1)):
        if skip:
            skip -= 1
            continue
        (count,) = read_ints(source)
        if count == -1:
            (run,) = read_ints(source)
            if not 1 <= run <= size * (high - low + 1) - slot:
                raise ValueError("Invalid empty-tile run")
            skip = run - 1
        elif count > 1:
            read_ints(source)  # Retired room field, separate from header room labels.
            ids = read_ints(source, count - 1)
            if any(not 0 <= tile < len(dictionary) for tile in ids):
                raise ValueError("Tile stack references an unknown dictionary row")
            if slot in used_here:
                yield used_here[slot], [dictionary[tile] for tile in ids]
        elif count != 0 and count != 1:
            raise ValueError("Invalid tile stack count")
    if source.read(1):
        raise ValueError("Unexpected data after a chunk's final tile slot")


def selected_stacks(map_root, points, coverage):
    cells = defaultdict(lambda: defaultdict(list))
    for x, y, z in points:
        cx, lx = divmod(x, CELL_TILES)
        cy, ly = divmod(y, CELL_TILES)
        tx, sx = divmod(lx, CHUNK_TILES)
        ty, sy = divmod(ly, CHUNK_TILES)
        cells[cx, cy][tx * CHUNKS_PER_CELL + ty].append((sx, sy, x, y, z))
    for (cx, cy), chunks in sorted(cells.items()):
        stem = f"{cx}_{cy}"
        header = map_root / f"{stem}.lotheader"
        if not header.exists():
            coverage["requested_cells_outside_base_map"] += 1
            continue
        dictionary, low, high = read_lot_dictionary(header)
        coverage["cells_read"] += 1
        with (map_root / f"world_{stem}.lotpack").open("rb") as source:
            if source.read(4) != b"LOTP" or read_ints(source, 2) != (1, CHUNKS_PER_CELL ** 2):
                raise ValueError("Expected a version-one pack with 1,024 chunks")
            offsets = read_ints(source, CHUNKS_PER_CELL ** 2 * 2)[::2]
            minimum = source.tell()
            offsets += (source.seek(0, io.SEEK_END),)
            if offsets[0] < minimum or any(a >= b for a, b in zip(offsets, offsets[1:])):
                raise ValueError("Unexpected chunk offset table")
            for chunk, selected in sorted(chunks.items()):
                coverage["chunks_read"] += 1
                looked_up = {(z - low) * CHUNK_TILES ** 2 + sx * CHUNK_TILES + sy: (x, y, z)
                             for sx, sy, x, y, z in selected if low <= z <= high}
                coverage["requested_points_outside_header_level_range"] += len(selected) - len(looked_up)
                source.seek(offsets[chunk])
                yield from chunk_stacks(source.read(offsets[chunk + 1] - offsets[chunk]),
                                        low, high, dictionary, looked_up)


def matched_rooms(map_root, records, matches):
    """Rejoin each fitted grade union with its original labeled header rooms."""
    selected = {building for _, building, _, _ in matches}
    by_cell = defaultdict(list)
    for building, record in enumerate(records):
        by_cell[record[0]].append(building)
    for (cx, cy), buildings in sorted(by_cell.items()):
        if selected.isdisjoint(buildings):
            continue
        labeled = ([(label, z, rectangles) for label, z, rectangles, _ in building
                    if label != "emptyoutside" and rectangles]
                   for building in read_buildings(map_root / f"{cx}_{cy}.lotheader"))
        with_grade = (rooms for rooms in labeled if any(z == 0 for _, z, _ in rooms))
        for building, rooms in zip(buildings, with_grade, strict=True):
            if building in selected:
                yield building, cx, cy, rooms


def audit(map_root, definition_root):
    displays = display_residences((map_root / "worldmap.xml.bin").read_bytes())
    centers = [outline.centroid for outline in displays]
    index = STRtree(centers)
    sparse = [i for i, center in enumerate(centers)
              if len(index.query(center, predicate="dwithin", distance=100)) <= 3]
    _, records = indoor_records(map_root)
    grounds = [record[1] for record in records]
    ground_index = STRtree(grounds)
    _, matches = strict_matches(positive_overlaps(displays, grounds), sparse,
                                MIN_DISPLAY_COVERAGE, MIN_GRADE_COVERAGE)

    homes = {}
    owners = defaultdict(set)
    room_info = {}
    for building, cx, cy, rooms in matched_rooms(map_root, records, matches):
        height = len({z for _, z, _ in rooms if z >= 0})
        functions = {label for label, _, _ in rooms}
        if height not in (1, 2) or not {"kitchen", "bathroom"} <= functions or not {"bedroom", "kidsbedroom"} & functions:
            continue
        homes[building] = height
        for ordinal, (label, z, rectangles) in enumerate(rooms):
            room = building, ordinal
            if z < 0:
                continue
            room_info[room] = label, z
            for x, y, width, depth in rectangles:
                for ty in range(CELL_TILES * cy + y, CELL_TILES * cy + y + depth):
                    for tx in range(CELL_TILES * cx + x, CELL_TILES * cx + x + width):
                        owners[tx, ty, z].add(room)

    # North/west-owning sprites can be on either side of the indoor mask.
    candidates = set(owners)
    for x, y, z in owners:
        candidates.update(((x + 1, y, z), (x, y + 1, z)))
    props = load_tile_properties(definition_root)
    kinds = {name: swing_kind(name, props) for name in props}
    coverage = Counter(requested_tile_stacks=len(candidates))
    boundary_labels = defaultdict(Counter)
    private_neighbors = defaultdict(set)
    for at, sprites in selected_stacks(map_root, candidates, coverage):
        coverage["nonempty_requested_stacks"] += 1
        axes = Counter(kinds.get(name) for name in sprites)
        coverage["unknown_sprite_references"] += sum(name not in props for name in sprites)
        coverage["excluded_nonordinary_door_sprite_references"] += sum(
            name in props and kinds[name] is None and bool(props[name].keys() & DIRECTIONS.keys())
            for name in sprites
        )
        x, y, z = at
        for axis, (dx, dy) in DIRECTIONS.items():
            if not axes[axis]:
                continue
            across = x + dx, y + dy, z
            sides = [owners.get(at, set()), owners.get(across, set())]
            if not any(sides):
                continue
            if axes[axis] != 1 or any(len(side) > 1 for side in sides):
                coverage["ambiguous_door_edges_excluded"] += 1
                continue
            frame = b"DoorWall" + axis[-1:]
            coverage["unambiguous_door_edges"] += 1
            coverage["same_axis_frame_on_carrier"] += any(frame in props.get(name, {}) for name in sprites)
            a, b = [next(iter(side), None) for side in sides]
            if a is not None and b is not None:
                if a[0] != b[0]:
                    coverage["doors_between_selected_buildings_excluded"] += 1
                elif a == b:
                    coverage["doors_inside_one_room_label_excluded"] += 1
                else:
                    coverage["interior_edges_attributed"] += 1
                    private_neighbors[a].add(room_info[b][0])
                    private_neighbors[b].add(room_info[a][0])
            elif z == 0:
                outside = across if a is not None else at
                if len(ground_index.query(Point(outside[0] + 0.5, outside[1] + 0.5), predicate="intersects")):
                    coverage["doors_to_other_indoor_coverage_excluded"] += 1
                else:
                    inside = a if a is not None else b
                    boundary_labels[inside[0]][room_info[inside][0]] += 1
            else:
                coverage["upper_single_sided_edges_outside_grade_scope"] += 1

    bands = {}
    for height in (1, 2):
        building_ids = {building for building, count in homes.items() if count == height}
        edge_labels = Counter()
        houses_with_label = Counter()
        grade_entry_labels = Counter()
        only_boundary_label = Counter()
        grade_boundary_counts = Counter()
        multiple_with_kitchen = 0
        for building in building_ids:
            edge_labels.update(boundary_labels[building])
            houses_with_label.update(boundary_labels[building].keys())
            labels = boundary_labels[building]
            hall, living = "hall" in labels, "livingroom" in labels
            group = "both" if hall and living else "hall_only" if hall else "livingroom_only" if living else "neither"
            grade_entry_labels[group] += 1
            count = labels.total()
            grade_boundary_counts[count] += 1
            if count == 1:
                only_boundary_label.update(labels)
            if count >= 2 and "kitchen" in labels:
                multiple_with_kitchen += 1
        private = defaultdict(Counter)
        private_labels = defaultdict(Counter)
        for room, (label, z) in room_info.items():
            if room[0] not in building_ids or label not in PRIVATE:
                continue
            group = "bathroom" if label == "bathroom" else "bedroom_or_kidsbedroom"
            hall = "hall" in private_neighbors[room]
            other = bool(private_neighbors[room] - {"hall"})
            bucket = "hall_and_other" if hall and other else "hall_only" if hall else "other_only" if other else "no_verified_interior_swing_door"
            for level in (str(z), "all_above_grade"):
                private[group, level][bucket] += 1
                private_labels[group, level].update(private_neighbors[room])
        bands[str(height)] = {
            "houses": len(building_ids),
            "grade_boundary_door_edges_by_inside_label": dict(sorted(edge_labels.items())),
            "houses_with_grade_boundary_door_by_inside_label": dict(sorted(houses_with_label.items())),
            "houses_by_grade_boundary_swing_edge_count": dict(sorted(grade_boundary_counts.items())),
            "houses_with_multiple_grade_boundary_swing_edges_including_kitchen": multiple_with_kitchen,
            "houses_by_presence_of_hall_and_livingroom_grade_boundary_doors": dict(sorted(grade_entry_labels.items())),
            "houses_without_verified_grade_boundary_door": sum(not boundary_labels[i] for i in building_ids),
            "houses_with_exactly_one_verified_grade_boundary_swing_edge": {
                "houses": only_boundary_label.total(),
                "by_inside_label": dict(sorted(only_boundary_label.items())),
            },
            "private_room_interior_door_connections": {
                f"{kind}_{level}": dict(sorted(counts.items())) for (kind, level), counts in sorted(private.items())
            },
            "private_rooms_with_interior_door_to_each_exact_label": {
                f"{kind}_{level}": dict(sorted(counts.items())) for (kind, level), counts in sorted(private_labels.items())
            },
        }
    return {"coverage": dict(sorted(coverage.items())), "above_grade_storeys": bands}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    parser.add_argument("tile_definitions_directory", type=Path)
    args = parser.parse_args()
    print(json.dumps(audit(args.map_directory, args.tile_definitions_directory), indent=2))
