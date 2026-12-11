"""Summarize packed footstep tags by department in building records containing an inpatient room."""

import argparse
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from building_inventory import CELL_TILES, read_buildings
from mixed_use_inventory import legacy_resolver, load_tile_properties, selected_stacks

DEPARTMENTS = {
    "hospitalroom",
    "hospitalhallway",
    "hall",
    "medclinic",
    "medical",
    "medicaloffice",
    "hospitalstorage",
    "medicalstorage",
}


def measure(installation):
    installation = installation.resolve()
    maps = installation / "media/maps/Muldraugh, KY"
    rooms = defaultdict(set)
    for header in sorted(maps.glob("*.lotheader")):
        ox, oy = (int(c) * CELL_TILES for c in header.stem.split("_"))
        for index, building in enumerate(read_buildings(header)):
            if not any(label == "hospitalroom" for label, *_ in building):
                continue
            for label, level, rects, _ in building:
                if label in DEPARTMENTS:
                    rooms[header.stem, index, label].update(
                        (ox + x + dx, oy + y + dy, level)
                        for x, y, width, height in rects
                        for dx in range(width)
                        for dy in range(height)
                    )
    if not rooms:
        raise ValueError("No inpatient rooms in the selected map")
    stacks = dict(selected_stacks(maps, set.union(*rooms.values()), Counter()))
    resolve = legacy_resolver(
        installation / "projectzomboid.jar",
        str(installation / "jre64/bin/java.exe"),
        "javac",
    )
    aliases = resolve({tile for stack in stacks.values() for tile in stack})
    definitions = load_tile_properties(installation / "media/tile_definitions")
    records = []
    for (header, index, label), points in sorted(rooms.items()):
        counts = Counter()
        missing = untagged = unknown = 0
        for point in points:
            if point not in stacks:
                missing += 1
                continue
            tags = []
            for tile in stacks[point]:
                name = aliases.get(tile, tile)
                if not name:
                    continue
                props = definitions.get(name)
                if props is None:
                    unknown += 1
                    continue
                if material := props.get(b"FootstepMaterial"):
                    tags.append(material.decode())
            if tags:
                counts[tuple(dict.fromkeys(tags))] += 1
            else:
                untagged += 1
        records.append(
            {
                "header": header,
                "record": index,
                "department": label,
                "squares": len(points),
                "missing_stacks": missing,
                "untagged_stacks": untagged,
                "unresolved_sprite_entries": unknown,
                "tagged_stacks": [
                    {"materials": tags, "squares": n}
                    for tags, n in sorted(counts.items())
                ],
            }
        )
    return records


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("installation", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    rows = measure(args.installation)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(rows, indent=2) + "\n", encoding="utf-8")
