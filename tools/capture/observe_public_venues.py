"""Survey the installed grade rooms of banks and theatres; optionally photograph a real visit."""

import argparse
import json
import subprocess
import sys
import uuid
from collections import Counter
from pathlib import Path
from statistics import median

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from building_inventory import CELL_TILES, read_buildings
from common.proc_guard import run_bounded
from fringe_door_inventory import selected_stacks
from run_hall_lodging import setup, capture, finish


def census(root):
    rooms = {"bank": [], "theatre": []}
    for h in sorted(root.glob("*.lotheader")):
        dx, dy = (int(x) * CELL_TILES for x in h.stem.split("_"))
        for b in read_buildings(h):
            grade = [
                (name, rects)
                for name, level, rects, _ in b
                if level == 0 and rects and name != "emptyoutside"
            ]
            for kind, records in rooms.items():
                named = [r for n, rr in grade if n == kind for r in rr]
                if not named:
                    continue
                points = {
                    (dx + x + i, dy + y + j, 0)
                    for x, y, w, d in named
                    for i in range(w)
                    for j in range(d)
                }
                records.append((points, set(n for n, _ in grade)))
    return rooms


def compare_walk(run, stages, room, runner):
    waypoints = {tuple(s["at"]) for s in stages}
    comparisons = {}
    for dataset, family in [
        ("wall-distances", "wall_distance"),
        ("interior-sound", "interior_sound"),
        ("footstep-surfaces", "footstep_surface"),
    ]:
        source = run / (dataset + ".jsonl")
        rows = [
            json.loads(line) for line in source.read_text(encoding="utf8").splitlines()
        ]
        positions = {tuple(row["at"]) for row in rows}
        if waypoints - positions or any(row["family"] != family for row in rows):
            raise ValueError(f"{room}: incomplete {family} waypoint capture")
        at_waypoints = [r for r in rows if tuple(r["at"]) in waypoints]
        if family == "interior_sound" and any(
            r["room"] != room or r["listener_bits"] != r["expected"]["fraction"]
            for r in at_waypoints
        ):
            raise ValueError(f"{room}: live room or active listener disagrees")
        report = run / (dataset + "-diff.json")
        run_bounded(
            [runner, "self-test", source, "--report", report],
            timeout_s=120,
            check=True,
            stdout=subprocess.DEVNULL,
        )
        outcome = json.loads(report.read_text(encoding="utf8"))
        if (
            outcome["vectors"] != len(rows)
            or outcome["passed"] != len(rows)
            or outcome["mismatches"]
            or outcome["setupErrors"]
            or not outcome["deliberateCorruptionDetected"]
        ):
            raise ValueError(f"{room}: differential failed for {family}")
        comparisons[family] = {
            "matched": outcome["passed"],
            "at_named_waypoints": len(at_waypoints),
            "report": str(report),
        }
    summary = {"room": room, "exact_on_recorded_inputs": comparisons}
    (run / "public-venue-diffs.json").write_text(
        json.dumps(summary, indent=2) + "\n",
        encoding="utf8",
    )


def visit(root, records, room, settings, project, runner=None):
    # Choose a moderate-sized room, then a central stretch of undecorated floor
    # inside that named room. The live walk independently verifies both room labels.
    size = median(len(p) for p, _ in records)
    for points, _ in sorted(records, key=lambda r: abs(len(r[0]) - size)):
        xmid = sum(x for x, _, _ in points) / len(points)
        ymid = sum(y for _, y, _ in points) / len(points)
        floor = {
            p
            for p, names in selected_stacks(root, points, Counter())
            if len(names) == 1 and b"floor" in names[0].lower()
        }
        pairs = [
            (p, (p[0] + dx, p[1] + dy, 0))
            for p in sorted(floor)
            for dx, dy in [(1, 0), (0, 1)]
            if (p[0] + dx, p[1] + dy, 0) in floor
        ]
        if pairs:
            break
    else:
        raise ValueError("No clear floor")
    a, b = min(
        pairs, key=lambda pair: (pair[0][0] - xmid) ** 2 + (pair[0][1] - ymid) ** 2
    )
    name = f"public44-{room}-{uuid.uuid4().hex[:8]}"
    run = project / "local/reference/runs" / name
    cache = project / "local/reference/public44-caches" / name
    run.mkdir(parents=True)
    cache.mkdir(parents=True)
    stages = [
        {
            "name": label,
            "at": p,
            "room": room,
            "shot": label,
            "support": True,
            "observe": True,
            "light": {"room": a, "aisle": b},
            "lightNames": ["room", "aisle"],
        }
        for label, p in [("01-room", a), ("02-aisle", b)]
    ]
    terms = dict(
        line.split("=", 1)
        for line in settings.read_text(encoding="utf-8-sig").splitlines()
        if "=" in line
    )["termsOfServiceVersion"]
    if int(terms) <= 0:
        raise ValueError("Use existing accepted player settings")
    setup(run, cache, root.name, stages, terms)
    capture(run, cache, project, root.parents[2], stages, 120)
    finish(run, cache, stages, room)
    if runner:
        compare_walk(run, stages, room, runner)
    return str(run)


if __name__ == "__main__":
    c = argparse.ArgumentParser(description=__doc__)
    c.add_argument("installation", type=Path)
    c.add_argument("output", type=Path)
    c.add_argument("--project", type=Path, default=Path.cwd())
    c.add_argument("--settings", type=Path)
    c.add_argument(
        "--runner", type=Path,
        help="Compare the three native datasets with the compiled Rust runner",
    )
    c.add_argument("--visit", choices=["bank", "theatre"], nargs="+")
    a = c.parse_args()
    root = a.installation.resolve() / "media/maps/Muldraugh, KY"
    if not root.is_dir():
        c.error(f"Map directory missing: {root}")
    if a.visit and (a.settings is None or not a.settings.is_file()):
        c.error("--visit needs --settings from an existing native player profile")
    if a.runner and (not a.visit or not a.runner.is_file()):
        c.error("--runner requires --visit and an existing diff_runner executable")
    data = census(root)
    result = {}
    for kind, rec in data.items():
        if not rec:
            c.error(f"No grade {kind!r} room in {root}")
        counts = Counter(n for _, names in rec for n in sorted(names))
        result[kind] = {
            "properties": len(rec),
            "median_named_area_squares": median(len(p) for p, _ in rec),
            "grade_room_presence": dict(counts.most_common()),
        }
    a.output.parent.mkdir(parents=True, exist_ok=True)
    a.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf8")
    runner = a.runner.resolve() if a.runner else None
    for kind in a.visit or []:
        print(
            visit(root, data[kind], kind, a.settings, a.project.resolve(), runner),
            flush=True,
        )
