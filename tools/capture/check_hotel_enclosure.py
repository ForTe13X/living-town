"""Compare local listener grids with Rust and cross-check the live room areas on a hotel visit."""

import argparse
import hashlib
import json
import struct
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded


def value(bits):
    return struct.unpack(">f", bytes.fromhex(bits))[0]


def signature(entries):
    raw = json.dumps(entries, separators=(",", ":")).encode()
    return hashlib.sha256(raw).hexdigest()


def audit_run(run, ground, runner, reports):
    recorded = json.loads((run / "report.json").read_text(encoding="utf-8"))
    observations = run / "interior-sound.jsonl"
    output = reports / f"{run.name}-diff.json"
    run_bounded(
        [
            str(runner.resolve()),
            "self-test",
            str(observations),
            "--report",
            str(output),
        ],
        timeout_s=120,
        check=True,
        stdout=subprocess.DEVNULL,
    )
    diff = json.loads(output.read_text(encoding="utf-8"))
    rows = [
        json.loads(row) for row in observations.read_text(encoding="utf-8").splitlines()
    ]
    if (
        not rows
        or diff["passed"] != len(rows)
        or not diff["deliberateCorruptionDetected"]
    ):
        raise ValueError("Incomplete comparison")
    by_role = defaultdict(list)
    plate = defaultdict(set)
    plate["outdoor"].add(0)
    for room in ground["rooms"]:
        plate[room["role"]].add(room["area"])
    for row in rows:
        name = row["room"]
        inside = value(row["listener_bits"])
        area = value(row["room_size_bits"])
        if plate[name] != {area} or row["listener_bits"] != row["expected"]["fraction"]:
            raise ValueError(
                f"Unexpected size, area ambiguity or active listener at {row['case']}"
            )
        by_role[name].append(inside)
    log = (
        (run / "stdout.log").read_text(encoding="utf-8", errors="replace").splitlines()
    )
    positions = [
        line.split("HOTEL29 POS\t", 1)[1].split("\t")[1:]
        for line in log
        if "HOTEL29 POS\t" in line
    ]
    doors = [
        line.split("HOTEL29 DOOR\t", 1)[1].split("\t")
        for line in log
        if "HOTEL29 DOOR\t" in line
    ]
    hits = [
        line.split("HOTEL29 HIT\t", 1)[1].split("\t")
        for line in log
        if "HOTEL29 HIT\t" in line
    ]
    if recorded["waypoints"] != len(hits) or recorded[
        "doors_opened_or_inspected"
    ] * 2 != len(doors):
        raise ValueError("Door or waypoint observations incomplete")
    sizes = {
        name: {
            "samples": len(values),
            "min": min(values),
            "max": max(values),
            "room_size": next(iter(plate[name])),
        }
        for name, values in sorted(by_role.items())
    }
    return {
        "directory": run.name,
        "waypoints": len(hits),
        "door_crossings": len(doors) // 2,
        "initially_locked_research_unlocks": recorded["research_unlocks"],
        "positions": len(positions),
        "ordered_position_room_sha256": signature(positions),
        "waypoint_sha256": signature([(s[1], s[3:]) for s in hits]),
        "samples": len(rows),
        "matched_rust_float_bits": diff["passed"],
        "rooms": sizes,
        "native_frames": recorded["native_frames"],
        "nonzero_pcm_samples": recorded["nonzero_pcm_samples"],
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("ground", type=Path)
    parser.add_argument("runner", type=Path, help="compiled diff_runner")
    parser.add_argument("output", type=Path)
    parser.add_argument("runs", type=Path, nargs="+")
    args = parser.parse_args()
    args.output.parent.mkdir(parents=True, exist_ok=True)
    ground = json.loads(args.ground.read_text(encoding="utf-8"))
    result = [
        audit_run(run, ground, args.runner, args.output.parent) for run in args.runs
    ]
    args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
