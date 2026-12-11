"""Inspect upper motel bedrooms in the private packed-room survey.

Pass the rooms.json produced by the lodging study and a private JSON output path.
Measurements use integer floor squares, native object stacks and signed room addresses.
"""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path


def footprint(points):
    return [max(axis) - min(axis) + 1 for axis in zip(*points)]


def bed_groups(pieces):
    families = defaultdict(dict)
    for piece in pieces:
        if piece["bed"] and piece["custom"] in {"Bed", "Beds"}:
            families[piece["group"], piece["facing"]][tuple(piece["at"][:2])] = piece["grid"]
    result = []
    for (family, facing), tiles in families.items():
        remaining = set(tiles)
        while remaining:
            seed = min(remaining)
            remaining.remove(seed)
            component = {seed}
            queue = [seed]
            while queue:
                x, y = queue.pop()
                for neighbor in ((x-1, y), (x+1, y), (x, y-1), (x, y+1)):
                    if neighbor in remaining:
                        remaining.remove(neighbor)
                        component.add(neighbor)
                        queue.append(neighbor)
            width, height = footprint(component)
            grid = {tiles[p] for p in component}
            if len(grid) != len(component) or len(component) != width * height or "0,0" not in grid:
                raise ValueError(f"Ambiguous or incomplete bed assembly at {seed}")
            result.append({"family": family, "facing": facing, "size": sorted([width, height]),
                           "tiles": sorted(component)})
    return sorted(result, key=lambda b: b["tiles"])


def between(beds):
    if len(beds) != 2 or beds[0]["facing"] != beds[1]["facing"]:
        return None
    along = 0 if beds[0]["facing"] in {"E", "W"} else 1
    across = 1 - along
    first, second = sorted((b["tiles"] for b in beds), key=lambda pts: min(p[across] for p in pts))
    span = {p[along] for p in first}
    if span != {p[along] for p in second}:
        return None
    a, b = max(p[across] for p in first), min(p[across] for p in second)
    if a >= b:
        return None
    return b - a - 1, sorted((u, v) if along == 0 else (v, u)
                             for u in span for v in range(a + 1, b))


def measure(row):
    pieces = row["pieces"]
    cells = {tuple(p["at"][:2]) for p in pieces}
    if len(cells) != row["area"]:
        raise ValueError(f"Incomplete packed bedroom coverage for {row['address']}")
    beds = bed_groups(pieces)
    pair = between(beds)
    supports = []
    if pair:
        for xy in pair[1]:
            stack = [p for p in pieces if tuple(p["at"][:2]) == xy]
            for i, piece in enumerate(stack):
                if piece["custom"] in {"Drawers", "Table", "Low Table", "Counter"}:
                    lamps = [p["group"] for p in stack[i+1:] if p["custom"] == "Lamp"]
                    supports.append({"at": xy, "kind": piece["custom"], "finish": piece["group"],
                                     "lamp_above": lamps})
    return {"address": row["address"], "area": len(cells), "bedroom_bounds": footprint(cells),
            "bath_area": row["attached_bath_area"], "beds": beds,
            "aligned_gap": pair[0] if pair else None, "interbed_supports": supports,
            "floor_tiles": sorted({p["tile"] for p in pieces if p["tile"].startswith("floors_")})}


def survey(rows):
    rooms = [measure(r) for r in rows if r["only_one_supported_bath_and_one_entry"]
             and r["approach"] == "emptyoutside-upper"]
    properties = defaultdict(list)
    for r in rooms:
        properties[r["address"].rsplit("/", 1)[0]].append(r)
    patterns = Counter("+".join(sorted("×".join(map(str, b["size"])) for b in r["beds"]))
                       for r in rooms)
    return {"bed_footprints": dict(sorted(patterns.items())),
            "property_mix": {key: dict(sorted(Counter(len(r["beds"]) for r in group).items()))
                             for key, group in sorted(properties.items())}, "rooms": rooms}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("room_survey", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    rows = json.loads(args.room_survey.read_text(encoding="utf8"))["rooms"]
    args.output.write_text(json.dumps(survey(rows), indent=2) + "\n", encoding="utf8")
