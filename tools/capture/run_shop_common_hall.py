"""Record an installed game's shared hall with three private entrances.

Reads the optional private output from shop_common_halls.py. The live itinerary
and recording go to the project owner's ignored reference area.
"""

import argparse
import json
import subprocess
import sys
import time
import uuid
from pathlib import Path

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded
from run_hall_lodging import capture, finish, setup


def itinerary(records):
    candidates = []
    for record in records:
        for deck in record["decks"]:
            routes = deck["routes"]
            if len(routes) != 3 or len(deck["flights"]) != 1:
                continue
            if any(
                r["approach"] != "hall" or len(r["public_doors"]) != 1 for r in routes
            ):
                continue
            first = routes[0]["deck_hall_edge"]
            if all(r["deck_hall_edge"] == first for r in routes):
                candidates.append(
                    (sum(r["deck_to_door"] for r in routes), record["property"], deck)
                )
    _, _, deck = min(candidates, key=lambda row: row[:2])
    routes = deck["routes"]
    gates = [r["threshold"] for r in routes]
    foot, top = deck["flights"][0]
    outside, inside = routes[0]["deck_hall_edge"]
    hall = routes[0]["indoor_room"]
    stages = []

    def arrive(name, point, room, *, gate=None, close=False, guarded=(), shot=False):
        stage = {"name": name, "at": tuple(point), "room": room}
        if gate:
            stage.update(open=gate, close=close)
        if guarded:
            stage["closedSales"] = list(guarded)
        if shot:
            stage["shot"] = f"{sum('shot' in s for s in stages) + 1:02}-{name}"
        stages.append(stage)

    arrive("street-stair", foot, "outdoor", shot=True)
    arrive("shared-landing", top, "outdoor", shot=True)
    arrive("common-door-closed", outside, "outdoor", gate=inside, close=True, shot=True)
    arrive("common-door-open", outside, "outdoor", gate=inside)
    arrive("inside-common-hall", inside, hall, shot=True)
    for i, (outer, inner) in enumerate(gates):
        arrive(
            f"shut-private-{i + 1}",
            outer,
            routes[i]["indoor_room"],
            gate=inner,
            close=True,
            guarded=gates[:i],
        )
    arrive(
        "three-doors-shut",
        gates[-1][0],
        routes[-1]["indoor_room"],
        guarded=gates,
        shot=True,
    )
    for i in (2, 1, 0):
        outer, inner = gates[i]
        others = gates[:i] + gates[i + 1 :]
        room = routes[i]["indoor_room"]
        arrive(f"open-private-{i + 1}", outer, room, gate=inner, guarded=others)
        arrive(
            f"inside-flat-{i + 1}",
            inner,
            routes[i]["private_room"],
            guarded=others,
            shot=True,
        )
        arrive(
            f"latch-private-{i + 1}",
            outer,
            room,
            gate=inner,
            close=True,
            guarded=others,
        )
    arrive("hall-return", inside, hall, guarded=gates, shot=True)
    arrive(
        "common-door-reclosed",
        outside,
        "outdoor",
        gate=inside,
        close=True,
        guarded=gates,
    )
    arrive("return-to-street", foot, "outdoor", guarded=gates, shot=True)
    targets = {
        "hall": gates[2][0],
        "selected_living": gates[2][1],
        "neighbor_living": gates[1][1],
    }
    for stage in stages:
        stage["observe"] = True
        if stage["name"] in {
            "three-doors-shut",
            "open-private-3",
            "inside-flat-3",
            "latch-private-3",
            "inside-flat-2",
            "hall-return",
        }:
            stage.update(light=targets, lightNames=list(targets))
    return stages


def check_controls(run, stages):
    log = (run / "stdout.log").read_text(encoding="utf8", errors="replace").splitlines()
    observed = [
        line.split("HOTEL29 DOOR\tafter\t", 1)[1].split("\t")
        for line in log
        if "HOTEL29 DOOR\tafter\t" in line
    ]
    gates = [s for s in stages if "open" in s]
    if len(observed) != len(gates):
        raise ValueError("Missing native after-action gate readings")
    for actual, stage in zip(observed, gates, strict=True):
        shut = int(stage.get("close", False))
        if actual[1] != stage["name"] or (
            int(actual[2]),
            int(actual[7]),
            int(actual[8]),
        ) != (1 - shut, shut, shut):
            raise ValueError(f"Unexpected native collision after {stage['name']}")
    guarded = {
        line.split("SHOP33 GUARD\t", 1)[1].split("\t")[1]
        for line in log
        if "SHOP33 GUARD\t" in line
    }
    if guarded != {s["name"] for s in stages if s.get("closedSales")}:
        raise ValueError("Incomplete independent private-door observations")
    return {
        "verified_bidirectional_gate_changes": len(gates),
        "guarded_arrivals": len(guarded),
        "entered_living_rooms": [
            s["name"] for s in stages if s["room"] == "livingroom"
        ],
        "conditions": "Fresh protected actor, native time and door interactions, research unlocks logged. Save or original cross-engine PCM equality is outside this walk.",
    }


def inspect_presentation(run, runner=None):
    controls = check_controls(
        run, json.loads((run / "itinerary.json").read_text(encoding="utf8"))
    )
    readings = [
        line.split("HALL32 LIGHT\t", 1)[1].split("\t")
        for line in (run / "stdout.log")
        .read_text(encoding="utf8", errors="replace")
        .splitlines()
        if "HALL32 LIGHT\t" in line
    ]
    last = {}
    for stage, elapsed, label, room, can_see, seen, _, _, light, _ in readings:
        last.setdefault(stage, {})[label] = {
            "ticks_waited": int(elapsed),
            "room": room,
            "can_see": bool(int(can_see)),
            "previously_seen": bool(int(seen)),
            "light_level": float(light),
        }
    for stage in (
        "three-doors-shut",
        "open-private-3",
        "inside-flat-3",
        "latch-private-3",
        "inside-flat-2",
        "hall-return",
    ):
        if set(last.get(stage, {})) != {"hall", "selected_living", "neighbor_living"}:
            raise ValueError(f"Missing native sight probes at {stage}")
    controls["sight_samples"] = len(readings)
    controls["last_sight_reading_by_stage"] = last
    if runner:
        outcomes = {}
        for dataset in ("wall-distances", "interior-sound", "footstep-surfaces"):
            report = run / (dataset + "-diff.json")
            run_bounded(
                [runner, "self-test", run / (dataset + ".jsonl"), "--report", report],
                timeout_s=120,
                check=True,
                stdout=subprocess.DEVNULL,
            )
            proof = json.loads(report.read_text(encoding="utf8"))
            if (
                not proof["passed"]
                or proof["mismatches"]
                or not proof["deliberateCorruptionDetected"]
            ):
                raise ValueError(f"Reference differential failed for {dataset}")
            outcomes[dataset] = proof["passed"]
        controls["compiled_native_exact_on_same_inputs"] = outcomes
    return controls


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("installation", type=Path)
    cli.add_argument("private_survey", type=Path)
    cli.add_argument(
        "--project", type=Path, default=Path(__file__).resolve().parents[2]
    )
    cli.add_argument("--settings", type=Path, required=True)
    cli.add_argument(
        "--runner",
        type=Path,
        help="Optional compiled diff_runner for the three listener datasets",
    )
    cli.add_argument("--map", default="Muldraugh, KY")
    args = cli.parse_args()
    settings = dict(
        line.split("=", 1)
        for line in args.settings.read_text(encoding="utf-8-sig").splitlines()
        if "=" in line
    )
    terms = settings["termsOfServiceVersion"]
    if int(terms) <= 0:
        raise ValueError("Use the player's existing game settings")
    stages = itinerary(json.loads(args.private_survey.read_text(encoding="utf8")))
    root = args.project.resolve()
    name = (
        "gallery38-hall-" + time.strftime("%Y%m%d-%H%M%S") + "-" + uuid.uuid4().hex[:6]
    )
    run = root / "local/reference/runs" / name
    cache = root / "local/reference/gallery38-caches" / name
    run.mkdir(parents=True)
    cache.mkdir(parents=True)
    print(run, flush=True)
    setup(run, cache, args.map, stages, terms)
    capture(run, cache, root, args.installation.resolve(), stages, 240)
    finish(run, cache, stages, "three-entrance-common-hall")
    (run / "controls.json").write_text(
        json.dumps(inspect_presentation(run, args.runner), indent=2) + "\n",
        encoding="utf8",
    )


if __name__ == "__main__":
    main()
