"""Verify a private native shop walk and summarize listener readings at its photographed tiles."""

import argparse
import itertools
import json
import struct
from collections import Counter, defaultdict
from pathlib import Path


def require(condition, message):
    if not condition:
        raise ValueError(message)


def inspect(run):
    def load(name):
        return json.loads((run / name).read_text(encoding="utf8"))

    def rows(name):
        return [
            json.loads(s) for s in (run / name).read_text(encoding="utf8").splitlines()
        ]

    report = load("report.json")
    stages = load("itinerary.json")
    logs = (
        (run / "stdout.log").read_text(encoding="utf8", errors="replace").splitlines()
    )

    def events(marker):
        return [
            line.split(marker + "\t", 1)[1].split("\t")
            for line in logs
            if marker + "\t" in line
        ]

    hits = events("HOTEL29 HIT")
    guards = events("SHOP33 GUARD")
    positions = [
        (int(tick), (int(x), int(y), int(z)), room)
        for tick, x, y, z, room in events("HOTEL29 POS")
    ]
    doors = events("HOTEL29 DOOR")
    require(
        len(hits) == len(stages) == report["waypoints"]
        and events("HOTEL29 COMPLETE")
        and not events("HOTEL29 FAIL"),
        "Incomplete walk",
    )
    require(
        [(s["name"], s["at"]) for s in stages]
        == [(h[1], list(map(int, h[3:6]))) for h in hits],
        "Waypoint mismatch",
    )
    require(
        [
            (int(i), n, int(count), bool(int(out)), int(tick))
            for i, n, count, out, tick in guards
        ]
        == [
            (
                i,
                s["name"],
                len(s["closedSales"]),
                s["outdoorGrade"],
                int(hits[i - 1][2]),
            )
            for i, s in enumerate(stages, 1)
            if s.get("closedSales")
        ],
        "Protected door evidence disagrees with itinerary",
    )
    by_name = {s["name"]: s for s in stages}
    closures = by_name["closed-shop"]["closedSales"]
    exterior = by_name["closed-shop"]["outdoorGrade"]
    shutters = [
        r for r in doors if r[0] == "after" and r[2].startswith("close-storefront-")
    ]
    require(
        len(shutters) == len(closures)
        and all(r[3] == "0" and r[6:10] == ["1"] * 4 for r in shutters),
        "A closed public door permitted passage",
    )
    observed = {h[1]: (int(h[2]), h[-1]) for h in hits}
    closed_tick = observed["closed-shop"][0]
    travel = [(p, room) for tick, p, room in positions if tick >= closed_tick]
    grades = Counter(room for p, room in travel if p[2] == 0)
    changes = [
        (a[2], b[2]) for (a, _), (b, _) in itertools.pairwise(travel) if a[2] != b[2]
    ]
    require(
        changes == [(0, 1), (1, 0)] and observed["bedroom"][1] == "bedroom",
        "Missing actual stair round trip",
    )
    require(
        stages[0]["at"] == stages[-1]["at"] and stages[-1]["name"] == "back-on-street",
        "Street return changed",
    )
    if exterior:
        require(
            set(grades) <= {"emptyoutside", "outside"}
            and all(
                s.get("closedSales") == closures
                for s in stages[stages.index(by_name["closed-shop"]) :]
            ),
            "Closed-shop bypass failed",
        )
    else:
        openings = [
            r
            for r in doors
            if r[0] == "after"
            and r[3] == "1"
            and r[8:10] == ["0", "0"]
            and r[10] in {"outside", "emptyoutside"}
            and r[11] not in {"outside", "emptyoutside"}
        ]
        require(
            openings and openings[0][11] in grades,
            "Missing opened street door into trading floor",
        )
    by_position = defaultdict(set)
    walls = rows("wall-distances.jsonl")
    sound = rows("interior-sound.jsonl")
    require(len(walls) == 2 * len(sound), "Wall and enclosure sample counts differ")

    def decode(bits):
        return struct.unpack(">f", bytes.fromhex(bits))[0]

    for i, row in enumerate(sound):
        both = walls[2 * i : 2 * i + 2]
        require(
            [w["input"]["exterior_only"] for w in both] == [False, True]
            and all(
                w["at"] == row["at"] and w["listener_sequence"] == i + 1 for w in both
            ),
            "Unpaired listener cell",
        )
        by_position[tuple(row["at"])].add(
            (
                row["room"],
                row["in_room"],
                row["exterior_flag"],
                row["have_roof"],
                row["first_overhead_blocker"],
                both[0]["expected"]["value"],
                both[1]["expected"]["value"],
                decode(row["expected"]["fraction"]),
                decode(row["listener_bits"]),
                decode(row["room_size_bits"]),
            )
        )
    keys = (
        "room",
        "in_room",
        "exterior_flag",
        "have_roof",
        "overhead_blocker_level",
        "wall_span",
        "facade_clearance",
        "direct_inside_fraction",
        "active_inside_fraction",
        "room_size",
    )
    photographed = {
        s["name"]: [
            dict(zip(keys, values))
            for values in sorted(by_position[tuple(s["at"])], key=repr)
        ]
        for s in stages
        if s.get("shot")
    }
    require(
        all(photographed.values()),
        "A photographed position has no matching listener sample",
    )
    return {
        "run": run.name,
        "kind": "exterior" if exterior else "business",
        "native_frames": report["native_frames"],
        "nonzero_pcm_samples": report["nonzero_pcm_samples"],
        "waypoints": len(stages),
        "guarded_stops": len(guards),
        "shut_public_doors": len(closures),
        "shut_doors_at_bedroom": len(by_name["bedroom"]["closedSales"]),
        "research_unlocks": report["research_unlocks"],
        "changed_grade_positions_after_closure_by_room": dict(grades),
        "level_transitions": changes,
        "native_listener_grids": len(sound),
        "wall_distance_vectors": len(walls),
        "active_and_direct_fraction_disagreements": sum(
            r["expected"]["fraction"] != r["listener_bits"] for r in sound
        ),
        "values_at_photographed_positions_over_the_walk": photographed,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runs", type=Path, nargs="+")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    result = json.dumps([inspect(run) for run in args.runs], indent=2) + "\n"
    if args.output:
        args.output.write_text(result, encoding="utf8")
    else:
        print(result, end="")


if __name__ == "__main__":
    main()
