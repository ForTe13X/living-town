"""Record one placed window through the game's ordinary curtain timed action."""

import argparse
import json
import uuid
from pathlib import Path

from run_hall_lodging import capture, setup


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("installation", type=Path)
    parser.add_argument("--project", type=Path, default=Path.cwd())
    parser.add_argument("--settings", type=Path, required=True)
    parser.add_argument("--at", type=int, nargs=3, required=True)
    args = parser.parse_args()
    name = "curtain-" + uuid.uuid4().hex[:8]
    run = args.project.resolve() / "local/reference/runs" / name
    cache = args.project.resolve() / "local/reference/curtain-caches" / name
    for directory in (run, cache):
        directory.mkdir(parents=True)
    options = dict(
        line.split("=", 1)
        for line in args.settings.read_text(encoding="utf-8-sig").splitlines()
        if "=" in line
    )
    terms = options["termsOfServiceVersion"]
    if int(terms) <= 0:
        parser.error("use accepted local player settings")
    stages = [{"at": args.at}]
    print(run, flush=True)
    setup(run, cache, "Muldraugh, KY", stages, terms)
    capture(
        run,
        cache,
        args.project.resolve(),
        args.installation.resolve(),
        stages,
        90,
        walk_script="curtain_walk.lua",
    )
    pictures = sorted((cache / "Screenshots" / name).glob("*.png"))
    samples = [
        line.split("CURTAIN SAMPLE\t", 1)[1].split("\t")
        for line in (run / "stdout.log")
        .read_text(errors="replace", encoding="utf-8")
        .splitlines()
        if "CURTAIN SAMPLE\t" in line
    ]
    if len(samples) != 3 or len(pictures) != 3:
        raise RuntimeError("missing paired screenshots or state observations")
    start, changed, restored = samples
    if start[1] != restored[1] or changed[1] == start[1]:
        raise RuntimeError("curtain did not complete its state cycle")
    if not start[2:6] == changed[2:6] == restored[2:6]:
        raise RuntimeError("window glass or player position changed during observation")
    (run / "curtain-report.json").write_text(
        json.dumps(
            {"samples": samples, "screenshots": list(map(str, pictures))}, indent=2
        )
    )


if __name__ == "__main__":
    main()
