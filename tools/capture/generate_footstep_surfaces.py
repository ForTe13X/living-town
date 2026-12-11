"""Run the installed footstep selectors twice on controlled real squares and player slots."""

import argparse
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "tools/reference_harness"))
from generate_building_distance import run_probes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--installation", type=Path, default=ROOT.parent / "Project.Zomboid.v42.22.2"
    )
    parser.add_argument(
        "--output", type=Path, default=ROOT / "local/reference/footstep-vectors.jsonl"
    )
    parser.add_argument(
        "--classes", type=Path, default=ROOT / "local/reference_harness/footsteps-v34"
    )
    args = parser.parse_args()
    result = run_probes(
        args.installation,
        args.output,
        args.classes,
        ("FootstepSurfaceProbe",),
        {"footstep_surface": 304},
        support=("BuildingDistanceProbe",),
        probe_dir=HERE,
    )
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
