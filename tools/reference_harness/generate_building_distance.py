"""Run the installed JVM's geometry and render decisions twice and emit a differential corpus."""

import argparse
import hashlib
import json
import os
import sys
from collections import Counter
from pathlib import Path

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded


def run_probes(installation, output, classes, probes, counts_expected, support=(), probe_dir=None):
    here = Path(__file__).resolve().parent
    classes.mkdir(parents=True, exist_ok=True)
    output.parent.mkdir(parents=True, exist_ok=True)
    run_bounded(
        [
            "javac",
            "-Xlint:all",
            "-Werror",
            "-d",
            str(classes),
            *(str(here / f"{p}.java") for p in support),
            *(str((probe_dir or here) / f"{p}.java") for p in probes),
        ],
        timeout_s=120,
        check=True,
    )
    jar = installation / "projectzomboid.jar"
    java = (installation / "jre64/bin/java.exe").resolve()
    classpath = os.pathsep.join([str(classes.resolve()), str(jar.resolve())])

    def run_once():
        cases = []
        for probe in probes:
            completed = run_bounded(
                [
                    str(java),
                    "--enable-native-access=ALL-UNNAMED",
                    "-cp",
                    classpath,
                    probe,
                ],
                timeout_s=180,
                cwd=classes,
                check=True,
                capture_output=True,
                encoding="utf8",
            )
            cases.extend(
                json.loads(line)
                for line in completed.stdout.splitlines()
                if line.startswith("{")
            )
        return cases

    cases = run_once()
    if cases != run_once():
        raise ValueError("The two JVM runs produced different observations")
    counts = Counter(row["family"] for row in cases)
    if counts != counts_expected:
        raise ValueError(f"Incomplete JVM observations: {counts}")
    data = "".join(json.dumps(row, separators=(",", ":")) + "\n" for row in cases)
    output.write_bytes(data.encode("utf8"))
    with jar.open("rb") as binary:
        digest = hashlib.file_digest(binary, "sha256").hexdigest()
    return {
        "by_family": counts,
        "jar_sha256": digest,
    }


def generate(installation, output, classes):
    return run_probes(
        installation,
        output,
        classes,
        ("BuildingDistanceProbe", "BuildingBlackoutProbe", "WindowAlphaProbe"),
        {"building_distance": 15884, "building_blackout": 40, "window_alpha": 2520},
    )


if __name__ == "__main__":
    root = Path(__file__).resolve().parents[2]
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument(
        "--installation", type=Path, default=root.parent / "Project.Zomboid.v42.22.2"
    )
    cli.add_argument(
        "--output",
        type=Path,
        default=root / "local/reference/building-distance-vectors.jsonl",
    )
    cli.add_argument(
        "--classes",
        type=Path,
        default=root / "local/reference_harness/building-distance",
    )
    args = cli.parse_args()
    print(json.dumps(generate(args.installation, args.output, args.classes), indent=2))
