"""Exercise the installed tabletop setting predicates and count the weight surviving each layout."""

import argparse
import csv
import hashlib
import io
import json
import os
import sys
from collections import defaultdict
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from common.proc_guard import run_bounded

ROOT = Path(__file__).resolve().parents[1]


def measure(installation, cache):
    cache.mkdir(parents=True, exist_ok=True)
    jar = (installation / "projectzomboid.jar").resolve()
    java = (installation / "jre64/bin/java.exe").resolve()
    source = ROOT / "tools/reference_harness/TableSettingProbe.java"
    run_bounded(["javac", "-Xlint:all", "-Werror", "-d", cache, source], check=True)
    run = [
        java,
        "--enable-native-access=ALL-UNNAMED",
        "-cp",
        os.pathsep.join(map(str, [cache.resolve(), jar])),
        "TableSettingProbe",
    ]
    first, second = [
        run_bounded(
            run, cwd=cache, check=True, capture_output=True, text=True
        ).stdout
        for _ in range(2)
    ]
    if first != second:
        raise ValueError("Table predicates changed between JVM processes")
    weights = {}
    sites = defaultdict(dict)
    for row in csv.DictReader(io.StringIO(first)):
        setting, weight = row["setting"], int(row["weight"])
        if weights.setdefault(setting, weight) != weight:
            raise ValueError(f"Inconsistent weight for {setting}")
        key = row["room"], int(row["second_table"]), int(row["wall"])
        if setting in sites[key] or row["accepted"] not in {"true", "false"}:
            raise ValueError(f"Bad predicate observation for {key} and {setting}")
        sites[key][setting] = row["accepted"] == "true"
    measured = []
    for (room, pair, wall), candidates in sorted(sites.items()):
        if candidates.keys() != weights.keys():
            raise ValueError(f"Missing settings on {room} {pair} {wall}")
        accepted = [name for name, valid in candidates.items() if valid]
        measured.append(
            {
                "room": room,
                "second_table": bool(pair),
                "wall": bool(wall),
                "accepted_settings": accepted,
                "accepted_weight": sum(weights[n] for n in accepted),
            }
        )
    if len(weights) != 9 or len(measured) != 24:
        raise ValueError("Unexpected installed setting registry or room selection")
    with jar.open("rb") as handle:
        jar_hash = hashlib.file_digest(handle, "sha256").hexdigest()
    return {
        "jar_sha256": jar_hash,
        "replicated_jvm_processes": 2,
        "observations_per_process": len(measured) * len(weights),
        "weight_by_setting": weights,
        "weight_total": sum(weights.values()),
        "contexts": measured,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--installation", type=Path, default=ROOT.parent / "Project.Zomboid.v42.22.2"
    )
    parser.add_argument(
        "--cache",
        type=Path,
        default=ROOT / "local/reference_harness/table-settings-v32",
    )
    parser.add_argument(
        "--output",
        type=Path,
        default=ROOT / "local/reports/table-setting-dressing-v32.json",
    )
    args = parser.parse_args()
    result = measure(args.installation, args.cache)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf8")
    print(
        f"{result['observations_per_process']} placement decisions per process, "
        f"{len(result['weight_by_setting'])} settings, total weight {result['weight_total']}"
    )
