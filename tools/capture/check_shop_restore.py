"""Check ordinary shop doors against exact positions consumed by a fresh native chunk reader."""

import argparse
import json
import math
import sqlite3
import struct
import sys
import zlib
from collections import Counter, defaultdict
from contextlib import closing
from pathlib import Path

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded

from run_hall_restore import digest
from run_shop_restore import address


def jsonlines(path):
    return list(map(json.loads, path.read_text(encoding="utf8").splitlines()))


def restored_player(world):
    uri = (world / "players.db").resolve().as_uri() + "?mode=ro"
    with closing(sqlite3.connect(uri, uri=True)) as db:
        [(x, y, z, version, blob)] = db.execute(
            "SELECT x,y,z,worldversion,length(data) FROM localPlayers WHERE NOT isDead"
        ).fetchall()
    return {
        "at": [math.floor(v) for v in (x, y, z)],
        "version": version,
        "blob_bytes": blob,
    }


def rebuild(runner, path):
    observed = jsonlines(path)
    proc = run_bounded(
        [runner, "candidate", path],
        timeout_s=120,
        check=True,
        capture_output=True,
        text=True,
    )
    groups = defaultdict(dict)
    for row, candidate in zip(
        observed, map(json.loads, proc.stdout.splitlines()), strict=True
    ):
        key = (*row["at"], row["axis"])
        family = row["family"]
        if (candidate["case"], candidate["family"], candidate["actual"]) != (
            row["case"],
            family,
            row["expected"],
        ) or family in groups[key]:
            raise ValueError(f"Differing or duplicate object observation at {key}")
        groups[key][family] = row, candidate["actual"]
    doors = {}
    for key, parts in groups.items():
        obj, tail = parts["door_object_tail"]
        _, base = parts["plain_door_prefix"]
        record = bytes.fromhex(base["base_hex"] + tail["tail_hex"])
        if record.hex() != obj["full_hex"]:
            raise ValueError(f"Differing serialized door at {key}")
        doors[key] = (record, obj["input"]["open"])
    return doors


def disk_records(world, positions, doors, version):
    counts, results = Counter(), []
    for row in positions:
        x, y, _ = row["at"]
        filename = Path("map", str(x // 8), f"{y // 8}.bin")
        data = (world / filename).read_bytes()
        _, disk_version, length, checksum = struct.unpack(">BIIQ", data[:17])
        if (disk_version, length, checksum) != (
            version,
            len(data),
            zlib.crc32(data[17:]),
        ):
            raise ValueError(f"Chunk envelope differs in {filename}")
        start, end = row["door_start"], row["door_end"]
        if not 17 <= row["square_start"] <= start - 2 < start < end <= len(data):
            raise ValueError(f"Invalid object offsets in {filename}")
        if data[start:end].hex() != row["loaded_hex"]:
            raise ValueError(f"Loaded bytes differ from disk in {filename}")
        matches = [
            key
            for key, (record, _) in doors.items()
            if key[:3] == (x, y, row["at"][2]) and data[start - 2 : end] == record
        ]
        if len(matches) != 1:
            raise ValueError(
                f"Expected one matching Rust door in {filename} at {start}"
            )
        key = matches[0]
        if not counts[key]:
            changed = bytearray(data)
            changed[end - 1] ^= 1
            if (
                changed[start - 2 : end] == doors[key][0]
                or zlib.crc32(changed[17:]) == checksum
            ):
                raise ValueError("In-memory corruption control passed unexpectedly")
            results.append(
                {
                    "at": key,
                    "chunk": filename.as_posix(),
                    "offset": start - 2,
                    "end": end,
                    "bytes": end - start + 2,
                    "open": doors[key][1],
                }
            )
        counts[key] += 1
    if set(counts) != set(doors):
        raise ValueError("The native reader missed a protected door")
    return results


def check(lineage, runner):
    project = Path(__file__).resolve().parents[2]
    report = json.loads(lineage.read_text(encoding="utf8"))
    warm, cold = report["phases"]
    archives = [project / phase["world"] for phase in (warm, cold)]
    runs = [project / "local/reference/runs" / phase["run"] for phase in (warm, cold)]
    original = (
        archives[0].parents[2].parent
        / report["source"]
        / "Saves/Sandbox"
        / archives[0].name
    )
    if (
        digest(original) != report["source_digest"]
        or report["source_digest"] != warm["input"]
    ):
        raise ValueError("Original save lineage differs")
    if warm["output"] != cold["input"] or any(
        digest(world) != phase["output"]
        for world, phase in zip(archives, (warm, cold), strict=True)
    ):
        raise ValueError("Saved archive hash differs")
    itineraries = [
        json.loads((run / "itinerary.json").read_text(encoding="utf8")) for run in runs
    ]
    saved, final = [restored_player(world) for world in archives]
    if (
        saved["at"] != cold["first"]
        or saved["at"] != itineraries[0][-1]["at"]
        or final["at"] != itineraries[1][-1]["at"]
    ):
        raise ValueError("Saved and observed first or final player positions differ")
    inside = itineraries[0][-1]
    bedroom = address(inside["at"], inside["open"])
    closed = {address(a, b) for a, b in inside["closedSales"]}
    expected = {
        address(s["at"], s["open"]) for s in itineraries[0] if "open" in s
    } | closed
    before, resumed, after = [
        rebuild(runner, run / (label + ".ingame.door-objects.jsonl"))
        for run, label in [
            (runs[0], "after-walk"),
            (runs[1], "before-walk"),
            (runs[1], "after-walk"),
        ]
    ]
    if (
        not expected
        or set(before) != expected
        or before != resumed
        or set(after) != expected
    ):
        raise ValueError("Door cohort or bytes changed over cold restart")
    for key in expected:
        if resumed[key][1] != (key not in closed and key != bedroom) or after[key][
            1
        ] != (key not in closed):
            raise ValueError(f"Unexpected closure at {key}")
        if key != bedroom and after[key] != resumed[key]:
            raise ValueError(f"Unrelated door changed at {key}")
    native = jsonlines(runs[1] / "door-load-offsets.jsonl")
    records = disk_records(archives[0], native, resumed, saved["version"])
    surfaces = Counter()
    for run in runs:
        path = run / "footstep-surfaces.jsonl"
        proc = run_bounded(
            [runner, "candidate", path],
            timeout_s=120,
            check=True,
            capture_output=True,
            text=True,
        )
        for row, candidate in zip(
            jsonlines(path), map(json.loads, proc.stdout.splitlines()), strict=True
        ):
            if (candidate["case"], candidate["actual"]) != (
                row["case"],
                row["expected"],
            ):
                raise ValueError(f"Listener cell differs in {run.name}")
            surfaces[(row["expected"]["base"], row["expected"]["overlay"])] += 1
    return {
        "source": report["source"],
        "fresh_runs": [r.name for r in runs],
        "saved_player": saved,
        "returned_player": final,
        "protected_stops": [p["guarded_stops"] for p in (warm, cold)],
        "exact_door_records": records,
        "native_load_observations": len(native),
        "chunk_count": len({r["chunk"] for r in records}),
        "record_bytes": sum(r["bytes"] for r in records),
        "identical_doors_after_cold_restart": len(resumed),
        "reopened_on_return": [bedroom],
        "in_memory_negative_controls": len(records),
        "rust_whole_door_comparisons": sum(map(len, (before, resumed, after))),
        "listener_cell_readings": sum(surfaces.values()),
        "footstep_materials": [
            {"base": b, "overlay": o, "readings": n}
            for (b, o), n in sorted(surfaces.items())
        ],
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    for name in ("lineage", "runner", "output"):
        cli.add_argument(name, type=Path)
    args = cli.parse_args()
    summary = check(args.lineage, args.runner.resolve())
    args.output.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf8")
    print(json.dumps(summary, indent=2))
