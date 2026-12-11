"""Compare two native HALL28 visits, including door collisions and differing lock states."""

import argparse
import json
from collections import defaultdict
from pathlib import Path


def read_visit(log):
    events = defaultdict(list)
    for line in log.read_text(encoding="utf8", errors="replace").splitlines():
        if "HALL28 " in line:
            kind, *fields = line.split("HALL28 ", 1)[1].split("\t")
            if kind.startswith("FAIL"):
                raise ValueError(f"{log}: game reported {kind} {fields}")
            events[kind].append(fields)
    poses = events["HIT"]
    if (
        len(poses) != 30
        or len(events["COMPLETE"]) != 1
        or events["COMPLETE"][0][0] != "30"
    ):
        raise ValueError(f"{log}: incomplete hall visit")
    if [int(row[0]) for row in poses] != list(range(1, 31)):
        raise ValueError(f"{log}: missing itinerary stage")
    doors = events["THRESHOLD"]
    if len(doors) != 14 or len({row[1] for row in doors}) != 14:
        raise ValueError(f"{log}: expected fourteen distinct apartment doors")
    for row in doors:
        if row[2] != "0" or row[4:] != ["1", "1", "1", "1", "livingroom"]:
            raise ValueError(f"{log}: closed door observation failed at {row[1]}")
    if len(events["COMMON"]) != 3 or not events["POS"]:
        raise ValueError(f"{log}: missing shared-door or movement observations")
    return {
        "complete": events["COMPLETE"],
        "poses": poses,
        "thresholds": doors,
        "walk": events["POS"],
        "common": events["COMMON"],
    }


def compare(first, filmed):
    a, b = read_visit(first), read_visit(filmed)
    unlocks = []
    for old, new in zip(a["thresholds"], b["thresholds"], strict=True):
        if old[:3] + old[4:] != new[:3] + new[4:]:
            raise ValueError(f"Repeated door geometry diverged at {old[1]}")
        if old[3] != new[3]:
            unlocks.append(
                {"door": old[1], "first": int(old[3]), "filmed": int(new[3])}
            )
    if [r[1:] for r in a["walk"]] != [r[1:] for r in b["walk"]]:
        raise ValueError("Repeated tile visits differ")
    if [r[:2] + r[3:] for r in a["poses"]] != [r[:2] + r[3:] for r in b["poses"]]:
        raise ValueError("Repeated waypoints differ")
    return {
        "filmed": b,
        "repeated_positions_exact": True,
        "repeated_threshold_observations": a["thresholds"] == b["thresholds"],
        "repeated_threshold_geometry_and_closed_collisions": True,
        "private_lock_differences": unlocks,
        "independent_ticks": [a["complete"][0][1], b["complete"][0][1]],
        "repeated_common_door_states": a["common"] == b["common"],
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("first_stdout", type=Path)
    cli.add_argument("filmed_stdout", type=Path)
    args = cli.parse_args()
    print(json.dumps(compare(args.first_stdout, args.filmed_stdout), indent=2))
