"""Generate synthetic door constructor and serialization cases on a supplied installed JVM."""

import argparse
import json
from pathlib import Path

from generate_building_distance import run_probes

if __name__ == "__main__":
    root = Path(__file__).resolve().parents[2]
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument(
        "--installation", type=Path, default=root.parent / "Project.Zomboid.v42.22.2"
    )
    cli.add_argument(
        "--output", type=Path, default=root / "local/reference/door-vectors.jsonl"
    )
    cli.add_argument(
        "--classes", type=Path, default=root / "local/reference_harness/door-v29"
    )
    args = cli.parse_args()
    print(
        json.dumps(
            run_probes(
                args.installation,
                args.output,
                args.classes,
                ("DoorObservationProbe",),
                {
                    "door_lock": 7200,
                    "door_state": 432,
                    "door_object_tail": 256,
                    "plain_door_prefix": 48,
                },
                support=("BuildingDistanceProbe",),
            ),
            indent=2,
        )
    )
