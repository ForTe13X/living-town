"""Walk a copied native shop save to an upstairs bedroom and return from it in a fresh JVM."""

import argparse
import json
import shutil
import time
import uuid
from pathlib import Path

from run_hall_lodging import capture, finish, lua, prepare_walk, put
from run_hall_restore import digest


def address(a, b):
    if a[2] != b[2] or sum(abs(x - y) for x, y in zip(a, b)) != 1:
        raise ValueError("Expected an ordinary door between two neighboring squares")
    return (
        max(a[0], b[0]),
        max(a[1], b[1]),
        a[2],
        "NORTH_SOUTH" if a[0] == b[0] else "EAST_WEST",
    )


def restore(installation, source, output):
    project = Path(__file__).resolve().parents[2]
    caches = project / "local/reference/shop-stair-caches"
    runs = project / "local/reference/runs"
    original = json.loads((source / "itinerary.json").read_text(encoding="utf8"))
    source_report = json.loads((source / "report.json").read_text(encoding="utf8"))
    i = next(i for i, s in enumerate(original) if s["name"] == "bedroom")
    bedroom, returning = original[i], original[i + 1]
    if (
        returning["name"] != "return-bedroom"
        or not returning.get("open")
        or not bedroom.get("outdoorGrade")
    ):
        raise ValueError(
            "This experiment requires a measured exterior route ending just inside a bedroom door"
        )
    guard = original[i]["closedSales"]
    saved_bed = {
        **bedroom,
        "name": "saved-bedroom",
        "open": returning["open"],
        "close": True,
        "shot": "05-saved-bedroom",
    }
    cold_bed = {
        **saved_bed,
        "name": "resumed-bedroom",
        "verifyOnly": True,
        "shot": "01-resumed-bedroom",
        "observe": True,
    }
    record_doors = {address(a, b) for a, b in guard}
    for stage in original[: i + 1]:
        if "open" in stage and stage["at"][2] == bedroom["at"][2]:
            record_doors.add(address(stage["at"], stage["open"]))
    door_request = (
        "\n".join(" ".join(map(str, edge)) for edge in sorted(record_doors)) + "\n"
    )
    source_cache = caches / source.name
    [initial] = [p for p in (source_cache / "Saves/Sandbox").iterdir() if p.is_dir()]
    original_digest = digest(initial)
    previous = initial
    result = []
    for phase, stages, expected_start in [
        ("establish", original[:i] + [saved_bed], original[0]["at"]),
        ("reload", [cold_bed] + original[i + 1 :], bedroom["at"]),
    ]:
        name = f"shop34-{phase}-{time.strftime('%Y%m%d-%H%M%S')}-{uuid.uuid4().hex[:6]}"
        run, cache = runs / name, caches / name
        copied = cache / "Saves/Sandbox" / initial.name
        (run / "commands").mkdir(parents=True)
        shutil.copytree(previous, copied)
        shutil.copy2(source_cache / "options.ini", cache / "options.ini")
        before = digest(copied)
        if before != digest(previous):
            raise ValueError("Input save copy differs")
        (run / "door-load-squares.txt").write_text(
            "\n".join(" ".join(map(str, e[:3])) for e in sorted(record_doors)) + "\n",
            encoding="ascii",
        )
        for stage in stages:
            stage["at"] = tuple(stage["at"])
        (run / "itinerary.json").write_text(
            json.dumps(stages, indent=2), encoding="utf8"
        )
        put(
            run,
            "001.menu.lua",
            "getCore():setOptionPauseOnFocusloss(false)\n"
            + f"MainScreen.continueLatestSave('Sandbox',{lua(initial.name)})",
        )
        prepare_walk(run)
        put(
            run,
            "003a.ingame.lua",
            "local function first() local p=getPlayer(); local s=p and p:getCurrentSquare(); if not s then return end\n"
            "Events.OnTick.Remove(first); print('SHOP34 FIRST',s:getX(),s:getY(),s:getZ()) end\nEvents.OnTick.Add(first)",
        )
        print(f"{phase} {run}", flush=True)
        snapshots = (
            {"after-walk": door_request}
            if phase == "establish"
            else {"before-walk": door_request, "after-walk": door_request}
        )
        capture(
            run,
            cache,
            project,
            installation,
            stages,
            max(240, len(stages) * 12),
            door_snapshots=snapshots,
        )
        finish(run, cache, stages, source_report["record"])
        lines = (
            (run / "stdout.log")
            .read_text(encoding="utf8", errors="replace")
            .splitlines()
        )
        starts = [
            list(map(int, s.split("SHOP34 FIRST\t")[1].split("\t")))
            for s in lines
            if "SHOP34 FIRST\t" in s
        ]
        if starts != [list(expected_start)]:
            raise ValueError(f"Unexpected first position {starts}")
        guarded = [s for s in lines if "SHOP33 GUARD\t" in s]
        if len(guarded) != sum(bool(s.get("closedSales")) for s in stages):
            raise ValueError("Native closure check missing")
        result.append(
            {
                "phase": phase,
                "run": run.name,
                "first": starts[0],
                "world": str(copied.relative_to(project)),
                "input": before,
                "output": digest(copied),
                "guarded_stops": len(guarded),
            }
        )
        previous = copied
        output.write_text(
            json.dumps(
                {
                    "source": source.name,
                    "source_digest": original_digest,
                    "phases": result,
                },
                indent=2,
            )
            + "\n",
            encoding="utf8",
        )
    if digest(initial) != original_digest or result[0]["output"] != result[1]["input"]:
        raise ValueError("Save lineage changed unexpectedly")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    for name in ["installation", "source", "output"]:
        cli.add_argument(name, type=Path)
    args = cli.parse_args()
    restore(args.installation.resolve(), args.source, args.output)
