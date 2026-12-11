"""Resume a copied native hotel save twice to check the player, guest door and sight history.

Run from the research workspace on Windows. Supply the directory of a completed native
low-rise hotel tour ending in the private bath. Both launches use separate copies.
"""

import argparse
import hashlib
import json
import shutil
import time
import uuid
from pathlib import Path

from hall_visibility import bits
from run_hall_lodging import capture, finish, lua, prepare_walk, put


def digest(directory):
    h = hashlib.sha256()
    files = sorted(p for p in directory.rglob("*") if p.is_file())
    if not files:
        raise ValueError("Empty saved game")
    for path in files:
        h.update(path.relative_to(directory).as_posix().encode() + b"\0")
        with path.open("rb") as src:
            h.update(hashlib.file_digest(src, "sha256").digest())
    return h.hexdigest()


def restore(installation, source):
    project = Path(__file__).resolve().parents[2]
    runs = project / "local/reference/runs"
    caches = project / "local/reference/hall caches"
    source = source.resolve()
    report = json.loads((source / "report.json").read_text(encoding="utf-8"))
    itinerary = json.loads((source / "itinerary.json").read_text(encoding="utf-8"))
    stops = {row["name"]: tuple(row["at"]) for row in itinerary}
    hall, guest, bath = (
        stops[k] for k in ("guest-entrance", "guest-room", "private-bath")
    )
    targets = {"hall": hall, "guest": guest, "bath": bath}
    source_cache = caches / source.name
    saves = list((source_cache / "Saves/Sandbox").iterdir())
    if len(saves) != 1 or not saves[0].is_dir():
        raise ValueError("Expected one saved research world")
    previous_save = saves[0]
    initial_hash = digest(previous_save)
    results = []
    for phase in ("establish", "reload"):
        name = f"hall-restore-{report['record']}-{phase}-{time.strftime('%Y%m%d-%H%M%S')}-{uuid.uuid4().hex[:6]}"
        run = runs / name
        cache = caches / name
        cache.mkdir(parents=True)
        (run / "commands").mkdir(parents=True)
        copied = cache / "Saves/Sandbox" / previous_save.name
        shutil.copytree(previous_save, copied)
        before = digest(copied)
        if before != digest(previous_save):
            raise ValueError("Save copy differs before launch")
        shutil.copy2(source_cache / "options.ini", cache / "options.ini")
        expected_start = bath if phase == "establish" else hall
        put(
            run,
            "001.menu.lua",
            "getCore():setOptionPauseOnFocusloss(false)\n"
            f"MainScreen.continueLatestSave('Sandbox',{lua(copied.name)})",
        )
        prepare_walk(run)
        # Observe the first position before issuing any movement. A misplaced player must fail here.
        put(
            run,
            "003a.ingame.lua",
            "local function check() local p=getPlayer(); local s=p and p:getCurrentSquare(); if not s then return end\n"
            "Events.OnTick.Remove(check); print('HALL32 RESUMED',s:getX(),s:getY(),s:getZ()) end\n"
            "Events.OnTick.Add(check)",
        )
        stages = []
        if phase == "establish":
            stages.extend(
                [
                    {
                        "name": "resumed-bath",
                        "at": bath,
                        "room": "bathroom",
                        "shot": "01-resumed-bath",
                    },
                    {"name": "guest-room", "at": guest, "room": "motelroom"},
                ]
            )
        stages.append(
            {
                "name": phase,
                "at": hall,
                "room": "hall",
                "open": guest,
                "close": True,
                "verifyOnly": phase == "reload",
                "light": targets,
                "shot": "02-closed-hall",
            }
        )
        (run / "itinerary.json").write_text(
            json.dumps(stages, indent=2), encoding="utf-8"
        )
        print(f"{phase}: {run}", flush=True)
        capture(run, cache, project, installation, stages, 180)
        finish(run, cache, stages, report["record"])
        log = (
            (run / "stdout.log")
            .read_text(encoding="utf-8", errors="replace")
            .splitlines()
        )
        positions = [
            tuple(map(int, line.split("HALL32 RESUMED\t")[1].split("\t")))
            for line in log
            if "HALL32 RESUMED\t" in line
        ]
        if positions != [expected_start]:
            raise RuntimeError(f"Saved player position did not restore: {positions!r}")
        observations = {}
        for line in log:
            marker = f"HALL32 LIGHT\t{phase}\t90\t"
            if marker in line:
                target, room, sight, seen, dark, target_dark, light, opened = (
                    line.split(marker)[1].split("\t")
                )
                observations[target] = {
                    "room": room,
                    "can_see": bool(int(sight)),
                    "seen": bool(int(seen)),
                    "darkness_bits": bits(dark),
                    "target_darkness_bits": bits(target_dark),
                    "level_bits": bits(light),
                    "door_open": bool(int(opened)),
                }
        if set(observations) != set(targets) or any(
            v["door_open"] for v in observations.values()
        ):
            raise ValueError("Incomplete or open door observation")
        results.append(
            {
                "phase": phase,
                "run": name,
                "first_position": positions[0],
                "input_save_sha256": before,
                "written_save_sha256": digest(copied),
                "observations": observations,
            }
        )
        previous_save = copied
    if (
        digest(saves[0]) != initial_hash
        or results[0]["written_save_sha256"] != results[1]["input_save_sha256"]
    ):
        raise RuntimeError("The copy lineage did not verify")
    return {
        "record": report["record"],
        "initial_run": source.name,
        "initial_save_sha256": initial_hash,
        "visits": results,
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    for key in ("installation", "source_run", "output"):
        cli.add_argument(key, type=Path)
    args = cli.parse_args()
    args.output.write_text(
        json.dumps(restore(args.installation.resolve(), args.source_run), indent=2)
        + "\n",
        encoding="utf-8",
    )
