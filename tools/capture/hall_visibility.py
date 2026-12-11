"""Summarize stationary native doorway observations, retaining each engine float as raw bits."""

import argparse
import json
import struct
from collections import Counter, defaultdict
from pathlib import Path

STAGES = {
    "guest-closed-baseline": False,
    "guest-entrance": True,
    "guest-reclosed": False,
    "guest-reopened": True,
}


def bits(value):
    return struct.pack(">f", float(value)).hex()


def summarize(log):
    visits = {}
    samples = defaultdict(lambda: defaultdict(dict))
    after = {}
    position_changes = []
    observing = False
    for line in log.splitlines():
        if "HOTEL29 HIT\t" in line:
            _, name, _, x, y, z, _ = line.split("HOTEL29 HIT\t", 1)[1].split("\t")
            observing = name in STAGES
            if observing:
                visits[name] = (int(x), int(y), int(z))
        if observing and "HOTEL29 POS\t" in line:
            _, x, y, z, _ = line.split("HOTEL29 POS\t", 1)[1].split("\t")
            position_changes.append((int(x), int(y), int(z)))
        if "HOTEL29 DOOR\tafter\t" in line:
            _, name, opened, *_ = line.split("HOTEL29 DOOR\tafter\t", 1)[1].split("\t")
            after[name] = bool(int(opened))
            if name == "guest-reopened":
                observing = False
        if "HALL32 LIGHT\t" in line:
            name, tick, target, room, can_see, seen, dark, target_dark, level, door = (
                line.split("HALL32 LIGHT\t", 1)[1].split("\t")
            )
            group = samples[name][int(tick)]
            if target in group or int(door) not in (0, 1):
                raise ValueError("Repeated sample or unobserved door")
            group[target] = {
                "room": room,
                "door_open": bool(int(door)),
                "can_see": bool(int(can_see)),
                "seen": bool(int(seen)),
                "darkness_bits": bits(dark),
                "target_darkness_bits": bits(target_dark),
                "light_level_bits": bits(level),
            }
    if (
        list(visits) != list(STAGES)
        or len(set(visits.values())) != 1
        or position_changes
    ):
        raise ValueError(
            "Observer did not stay on the same square for the four doorway stages"
        )
    endpoints = {}
    for name, expected in STAGES.items():
        if after.get(name) is not expected or set(samples[name]) != set(
            range(0, 91, 15)
        ):
            raise ValueError(f"Missing native door action or light samples for {name}")
        for targets in samples[name].values():
            if set(targets) != {"hall", "guest", "bath"}:
                raise ValueError(f"Missing simultaneous target for {name}")
        endpoints[name] = samples[name][90]
        if any(row["door_open"] is not expected for row in endpoints[name].values()):
            raise ValueError(f"Door state changed at endpoint of {name}")
    return {
        "stationary_square": next(iter(visits.values())),
        "sample_count": sum(
            len(group) for stage in samples.values() for group in stage.values()
        ),
        "endpoints": endpoints,
        "samples_by_elapsed_ticks": samples,
    }


def compare_visits(first, second):
    from compare_reference_walk import compare, visit

    def load(run):
        report = json.loads((run / "report.json").read_text(encoding="utf-8"))
        visibility = json.loads(
            (run / "room-visibility.json").read_text(encoding="utf-8")
        )
        frames = Path(report["screenshots"][0]).parent
        return report["record"], visibility, visit(run, frames)

    first_id, a, walk_a = load(first)
    second_id, b, walk_b = load(second)
    if first_id != second_id or a["stationary_square"] != b["stationary_square"]:
        raise ValueError("Runs observe different buildings or positions")
    matched = Counter()
    for name in STAGES:
        for target in ("guest", "hall", "bath"):
            left, right = (run["endpoints"][name][target] for run in (a, b))
            for field in left:
                matched[field] += int(left[field] == right[field])
    return {
        "record": first_id,
        "runs": [first.name, second.name],
        "target_stage_pairs": 12,
        "matched_endpoints_by_field": matched,
        "samples_per_visit": [a["sample_count"], b["sample_count"]],
        "renderer": [a["renderer"], b["renderer"]],
        "walk": compare(walk_a, walk_b),
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    for key in ("first", "second", "output"):
        cli.add_argument(key, type=Path)
    args = cli.parse_args()
    args.output.write_text(
        json.dumps(compare_visits(args.first, args.second), indent=2) + "\n",
        encoding="utf-8",
    )
