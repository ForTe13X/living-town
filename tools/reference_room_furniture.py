"""Measure room-edge fixture placement in the installed mixed-use building cohort."""

import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path
from statistics import median

from fringe_door_inventory import DIRECTIONS, swing_kind
from mixed_use_inventory import (
    address_rooms,
    candidate_records,
    legacy_resolver,
    load_tile_properties,
    selected_stacks,
)

ROOMS = {
    "kitchen",
    "bedroom",
    "livingroom",
    "bathroom",
    "grocery",
    "bookstore",
    "clothesstore",
}


def measure(install):
    root = install / "media/maps/Muldraugh, KY"
    buildings, _ = candidate_records(root)
    owners, labels = address_rooms(buildings)
    rooms = defaultdict(set)
    for p, records in owners.items():
        if len(records) == 1:
            key = next(iter(records))
            if labels[key] in ROOMS:
                rooms[key].add(p)
    closets = {
        p: next(iter(ids))
        for p, ids in owners.items()
        if len(ids) == 1 and labels[next(iter(ids))] == "closet"
    }
    watched = set().union(*rooms.values(), closets)
    for x, y, z in closets:
        watched.update([(x + 1, y, z), (x, y + 1, z)])

    stacks = dict(selected_stacks(root, watched, Counter()))
    aliases = legacy_resolver(
        install / "projectzomboid.jar", str(install / "jre64/bin/java.exe"), "javac"
    )({n for stack in stacks.values() for n in stack})
    props = load_tile_properties(install / "media/tile_definitions")
    closet_sizes = Counter(closets.values())
    swings = Counter()
    for (x, y, z), stack in stacks.items():
        for name in {aliases.get(n, n) for n in stack} & props.keys():
            axis = swing_kind(name, props)
            if not axis:
                continue
            dx, dy = DIRECTIONS[axis]
            a, b = (x, y, z), (x + dx, y + dy, z)
            for inner, outer in [(a, b), (b, a)]:
                if inner in closets and len(owners.get(outer, ())) == 1:
                    other = next(iter(owners[outer]))
                    if other[0] == closets[inner][0] and labels[other] != "closet":
                        swings[labels[other]] += 1
    closet_report = {
        "labeled": len(closet_sizes),
        "median_area": median(closet_sizes.values()),
        "adjoining_room_at_swing": dict(swings),
    }
    totals = defaultdict(Counter)
    per_room = defaultdict(list)
    roles = defaultdict(Counter)
    for key, cells in rooms.items():
        label = labels[key]
        occupied = set()
        for p in cells:
            for n in stacks.get(p, []):
                flags = props.get(aliases.get(n, n), {})
                if b"attachedCeiling" in flags or b"IsTableTop" in flags:
                    continue
                role = flags.get(b"CustomName", b"").lower()
                container = flags.get(b"container", b"")
                if container in {b"overhead", b"cashregister"}:
                    continue
                if (b"solid" in flags or b"solidtrans" in flags) and (
                    container
                    or b"IsTable" in flags
                    or role in {b"chair", b"bed", b"sofa", b"toilet", b"sink"}
                ):
                    occupied.add(p)
                    roles[label][
                        (container or role or b"table").decode("utf8", errors="replace")
                    ] += 1
        boundary = {
            p
            for p in cells
            if any(
                (p[0] + dx, p[1] + dy, p[2]) not in cells
                for dx, dy in [(1, 0), (-1, 0), (0, 1), (0, -1)]
            )
        }
        totals[label].update(
            rooms=1,
            cells=len(cells),
            perimeter=len(boundary),
            fixtures=len(occupied),
            fixtures_on_perimeter=len(boundary & occupied),
        )
        per_room[label].append(len(occupied) / len(cells))
    return {
        "buildings": len(buildings),
        "closets": closet_report,
        "method": "Unique attributed room cells at all nonnegative levels. Perimeter means an adjacent cardinal cell outside the named room. Counts include only collision-tagged floor furniture with container, table or selected domestic names. Counts of roles count sprites; occupancy counts unique squares. Excludes loose or elevated tabletop objects.",
        "rooms": {
            label: {
                **counts,
                "median_fixture_fraction": round(median(per_room[label]), 3),
                "common_roles": roles[label].most_common(10),
            }
            for label, counts in sorted(totals.items())
        },
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("installation", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.write_text(
        json.dumps(measure(args.installation.resolve()), indent=2) + "\n",
        encoding="utf8",
    )
