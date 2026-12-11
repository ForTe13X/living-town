"""Compare typed observations of live doors with complete bytes from the installed serializer."""

import argparse
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded


def compare(runner, files):
    snapshots = []
    for path in files:
        rows = [
            json.loads(line) for line in path.read_text().splitlines() if line.strip()
        ]
        result = run_bounded(
            [str(runner.resolve()), "candidate", str(path)],
            timeout_s=120,
            check=True,
            capture_output=True,
            text=True,
        )
        candidates = [json.loads(line) for line in result.stdout.splitlines()]
        groups = defaultdict(dict)
        for row, observed in zip(rows, candidates, strict=True):
            family = row["family"]
            address = (*row["at"], row["axis"])
            if observed["case"] != row["case"] or observed["family"] != family:
                raise ValueError(f"Candidate order or family differs at {address}")
            if family in groups[address] or observed["actual"] != row["expected"]:
                raise ValueError(f"Duplicate or mismatched {family} at {address}")
            groups[address][family] = (row, observed["actual"])
        if not groups:
            raise ValueError(f"No door observations in {path}")

        sizes = Counter()
        key_changes = 0
        open_doors = 0
        for at, group in groups.items():
            obj, tail = group["door_object_tail"]
            state, _ = group["door_state"]
            key_changes += state["key_before"] != state["input"]["key_id"]
            open_doors += obj["input"]["open"]
            if "plain_door_prefix" in group:
                _, base = group["plain_door_prefix"]
                rebuilt = base["base_hex"] + tail["tail_hex"]
                if rebuilt != obj["full_hex"]:
                    raise ValueError(f"Whole door bytes differ at {at}")
                sizes[len(bytes.fromhex(rebuilt))] += 1
        snapshots.append(
            {
                "snapshot": path.name,
                "doors": len(groups),
                "records_compared": len(rows),
                "complete_plain_doors_by_bytes": dict(sizes),
                "other_base_records": len(groups) - sum(sizes.values()),
                "open": open_doors,
                "compact_write_changed_key_id": key_changes,
            }
        )
    return snapshots


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("runner", type=Path)
    cli.add_argument("files", nargs="+", type=Path)
    cli.add_argument("--output", type=Path)
    args = cli.parse_args()
    text = json.dumps(compare(args.runner, args.files), indent=2) + "\n"
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(text, encoding="utf8")
    else:
        print(text, end="")
