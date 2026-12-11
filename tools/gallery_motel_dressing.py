"""Measure furniture supports and gallery edges at verified exterior-access lodging sites.

Consumes the private room and stair surveys produced for the preceding lodging study.
Records are keyed by map cell, building, room and signed floor. Output contains
installed map coordinates and belongs in local research storage.
"""

import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path

from building_inventory import read_buildings
from fringe_door_inventory import load_tile_properties, selected_stacks
from mixed_use_inventory import legacy_resolver


def cells(rectangles, ox, oy, z):
    return {
        (ox + x, oy + y, z)
        for left, top, width, height in rectangles
        for x in range(left, left + width)
        for y in range(top, top + height)
    }


def collect(installation, gallery_survey, room_survey, context):
    root = installation / "media/maps/Muldraugh, KY"
    guests = json.loads(room_survey.read_text())["rooms"]
    keys = sorted({tuple(r["record"]) for r in guests})
    records = json.loads(context.read_text())["records"]
    assert len(keys) == len(records)
    site_context = dict(zip(keys, records, strict=True))
    components = json.loads(gallery_survey.read_text())
    properties = {}
    wanted = set()
    for address, site in components.items():
        header, number = address.split("/")
        ox, oy = (int(k) * 256 for k in header.split("_"))
        source = list(read_buildings(root / (header + ".lotheader"), normalize_names=False))[int(number)]
        rooms = [(name, cells(rs, ox, oy, z)) for name, z, rs, _ in source if z >= 0 and rs]
        ids = {int(k.split("/")[-1]) for c in site["components"] for k in c["entries"]}
        studies = {
            i: (name, points) for i, (name, points) in enumerate(rooms)
            if i in ids or (name in {"office", "motelreception"} and min(points)[2] == 0)
        }
        decks = set().union(*(points for name, points in rooms
                               if name == "emptyoutside" and min(points)[2] == 1))
        indoors = set().union(*(points for name, points in rooms if name != "emptyoutside"))
        for _, points in studies.values():
            wanted.update(points)
        for x, y, z in decks:
            wanted.update(((x, y, z), (x + 1, y, z), (x, y + 1, z)))
        properties[address] = (studies, decks, indoors, site_context[(ox, oy, int(number))])
    coverage = Counter()
    stacks = dict(selected_stacks(root, wanted, coverage))
    resolve = legacy_resolver(installation / "projectzomboid.jar", str(installation / "jre64/bin/java.exe"), "javac")
    aliases = resolve({name for stack in stacks.values() for name in stack})
    definitions = load_tile_properties(installation / "media/tile_definitions")
    tiles = {p: [(n, definitions.get(n, {})) for raw in stack if (n := aliases.get(raw, raw))]
             for p, stack in stacks.items()}
    results = {}
    for address, (studies, decks, indoors, siting) in properties.items():
        rooms = []
        for i, (name, points) in studies.items():
            objects = []
            for p in sorted(points):
                for tile, flags in tiles.get(p, ()):
                    custom = flags.get(b"CustomName", b"").decode()
                    if custom:
                        objects.append({
                            "at": p, "tile": tile.decode(), "name": custom,
                            "group": flags.get(b"GroupName", b"").decode(),
                            "surface": flags.get(b"Surface", b"").decode(),
                            "tabletop": b"IsTableTop" in flags,
                            "container": flags.get(b"container", b"").decode(),
                        })
            rooms.append({"room": i, "name": name, "area": len(points), "objects": objects})
        edges = Counter()
        names = defaultdict(Counter)
        deck_objects = Counter()
        floor_tiles = Counter()
        for x, y, z in decks:
            for tile, flags in tiles.get((x, y, z), ()):
                if b"solidfloor" in flags:
                    floor_tiles[tile.decode()] += 1
                elif b"CustomName" in flags:
                    deck_objects[flags[b"CustomName"].decode()] += 1
            for dx, dy in ((-1, 0), (0, -1), (1, 0), (0, 1)):
                neighbor = x + dx, y + dy, z
                if neighbor in decks or neighbor in indoors:
                    continue
                axis = b"W" if dx else b"N"
                owner = max(x, x + dx), max(y, y + dy), z
                stack = tiles.get(owner, ())
                matched = [tile.decode() for tile, flags in stack
                           if {b"Hoppable" + axis, b"TallHoppable" + axis} & flags.keys()]
                edges["exposed"] += 1
                if matched:
                    edges["hoppable"] += 1
                    names["barriers"].update(matched)
        results[address] = {
            "rooms": rooms, "labeled_deck": len(decks), "edges": edges, "tiles": names,
            "deck_objects": deck_objects, "deck_floor_tiles": floor_tiles,
            "context": {k: siting[k] for k in (
                "nearest_road_classes", "nearest_road_tiles", "nearest_parking_zone_tiles",
                "surrounding_other_indoor_grade_records_within", "grade_labels")},
        }
    return {"properties": results, "coverage": coverage}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("installation", "gallery_survey", "room_survey", "road_survey", "output"):
        parser.add_argument(name, type=Path)
    a = parser.parse_args()
    result = collect(a.installation, a.gallery_survey, a.room_survey, a.road_survey)
    a.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf8")
