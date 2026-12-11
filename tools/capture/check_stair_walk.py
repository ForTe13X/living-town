"""Compare native stair samples against packed tread lines and the Rust height calculation."""

import argparse
import json
import struct
import sys
from collections import Counter
from pathlib import Path

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded


def bits(number):
    return struct.pack(">f", float(number)).hex()


def sample_run(graph, log, runner, output):
    treads = {}
    for column in graph["by_column"]:
        (x, y), (u, v) = column["projection"]
        dx, dy = (u - x) // 4, (v - y) // 4
        if (dx, dy) not in ((-1, 0), (0, -1)) or (u - x, v - y) != (dx * 4, dy * 4):
            raise ValueError("Unexpected packed stair direction or length")
        for z in column["lower_levels"]:
            for offset in (1, 2, 3):
                mask = 1 << (2 * (3 - offset) + (dx != 0))
                key = x + dx * offset, y + dy * offset, z
                treads[key] = treads.get(key, 0) | mask
    rows = []
    actor = []
    elevations = Counter()
    for line in log.read_text(encoding="utf8", errors="replace").splitlines():
        if "HOTEL30 STAIR\t" not in line:
            continue
        _, tick, x, y, z, fx, fy, height, pz = line[
            line.index("HOTEL30 STAIR") :
        ].split("\t")
        point = tuple(map(int, (x, y, z)))
        mask = treads[point]
        elevations[point[2]] += 1
        actor.append(bits(pz) == bits(height))
        for fbo in (False, True):
            rows.append(
                {
                    "family": "stair_height",
                    "case": f"live-{tick}-{int(fbo)}",
                    "input": {
                        "level": point[2],
                        "mask": mask,
                        "x": bits(fx),
                        "y": bits(fy),
                        "chunk": fbo,
                        "direction": 0,
                        "low": 0,
                        "high": 0,
                    },
                    "expected": {"z": bits(height)},
                }
            )
    if not rows:
        raise ValueError("No native stair height samples")
    vectors = output.with_suffix(".jsonl")
    vectors.write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf8")
    candidate = run_bounded(
        [runner.resolve(), "candidate", vectors],
        timeout_s=120,
        capture_output=True,
        text=True,
        check=True,
    )
    matches = Counter()
    for row, result in zip(
        rows, map(json.loads, candidate.stdout.splitlines()), strict=True
    ):
        if row["case"] != result["case"]:
            raise ValueError("Candidate sample IDs differ")
        matches[str(row["input"]["chunk"])] += result["actual"] == row["expected"]
    return {
        "samples": len(actor),
        "by_lower_level": dict(sorted(elevations.items())),
        "actor_height_bits_equal_square_sample": sum(actor),
        "rust_bit_matches_by_chunk_render": dict(matches),
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    for key in ("stair_graph", "native_log", "diff_runner", "output"):
        cli.add_argument(key, type=Path)
    args = cli.parse_args()
    args.output.parent.mkdir(parents=True, exist_ok=True)
    report = sample_run(
        json.loads(args.stair_graph.read_bytes()),
        args.native_log,
        args.diff_runner,
        args.output,
    )
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf8")
    print(report)
