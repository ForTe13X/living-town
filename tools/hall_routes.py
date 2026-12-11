"""Measure public walking distances, turns and apartment shapes on installed and generated floors."""

import argparse
import json
from collections import Counter, defaultdict
from heapq import heappop, heappush
from pathlib import Path
from statistics import median

from studio_boundary_mix import long_hall_runs
from studio_plan_audit import adjacent, boundary, load, xy


def routes(starts, public, walls):
    """Minimize cardinal steps first, then turns among equally short routes."""
    best, poses, queue = {}, {}, []
    for p in sorted(set(starts) & public):
        poses[p, -1] = (0, 0)
        heappush(queue, (0, 0, p, -1))
    while queue:
        steps, turns, p, facing = heappop(queue)
        if poses[p, facing] != (steps, turns):
            continue
        if p not in best or (steps, turns) < best[p]:
            best[p] = steps, turns
        for heading, q in enumerate(adjacent(p)):
            if q not in public or boundary(p, q) in walls:
                continue
            cost = steps + 1, turns + int(facing >= 0 and facing != heading)
            if (q, heading) not in poses or cost < poses[q, heading]:
                poses[q, heading] = cost
                heappush(queue, (*cost, q, heading))
    return best


def floor_observations(
    rooms, private_suites, public_starts, flat, barriers, doors, hall_name
):
    owned = set()
    for cells, _ in private_suites:
        if not owned.isdisjoint(cells):
            raise ValueError("Private suite memberships overlap")
        owned.update(cells)
    public = flat - owned
    paths = routes(public_starts, public, barriers)
    closed = routes(public_starts, public, barriers | doors)
    samples = []
    fronts = []
    for cells, program in private_suites:
        portals = [(a, b) for a, b in doors if a in public and b in cells]
        portals += [(b, a) for a, b in doors if b in public and a in cells]
        x, y = zip(*cells, strict=True)
        sides = [max(x) - min(x) + 1, max(y) - min(y) + 1]
        sample = {
            "program": program,
            "area": len(cells),
            "aspect": round(max(sides) / min(sides), 4),
            "perimeter": sum(q not in cells for p in cells for q in adjacent(p)),
            "public_edges": len(portals),
        }
        if len(portals) == 1:
            outside, inside = portals[0]
            fronts.append(outside)
            sample.update(outside_room=rooms[outside], entry_room=rooms[inside])
            if outside in paths:
                steps, turns = paths[outside]
                sample.update(
                    steps=steps, turns=turns, common_doors_shut=outside in closed
                )
        samples.append(sample)
    hall = {p for p, room in rooms.items() if room == hall_name}
    spans = long_hall_runs(hall)
    remaining = Counter(fronts)
    groups = []
    while remaining:
        start = next(iter(remaining))
        connected = routes([start], public, barriers | doors)
        groups.append(sum(remaining.pop(p, 0) for p in connected))
    return {
        "hall_labeled_cells": len(hall),
        "long_hall_axes": bool(spans["straight_x_runs"])
        + bool(spans["straight_y_runs"]),
        "public_starts": len(set(public_starts) & public),
        "floor_public_reachable": len(paths),
        "door_front_groups_with_all_doors_shut": sorted(groups, reverse=True),
        "suites": samples,
    }


def installed_floor(building, kitchens, level, suites, room_at, labels, tiles, roots):
    rooms = {p[:2]: labels[r] for p, r in room_at.items()}
    flat = {p[:2] for p in room_at if p in tiles.supported and p not in tiles.treads}

    def edges(group):
        return {
            boundary(a[:2], b[:2])
            for a, b in group
            if a[2] == level and (a in room_at or b in room_at)
        }

    observations = floor_observations(
        rooms,
        [({p[:2] for p in s.cells}, s.classification()) for s in suites],
        {p[:2] for p in roots},
        flat,
        edges(tiles.wall),
        edges(tiles.door),
        "hall",
    )
    return {
        "record": building,
        "building_kitchens": kitchens,
        "level": level,
        **observations,
    }


def generated_floors(directory):
    site, floors, edges, flights = load(directory)
    starts = defaultdict(set)
    starts[0].add(xy(site, "door_x", "door_y"))
    for flight in flights:
        starts[int(flight["to_level"])].add(xy(flight, "upper_x", "upper_y"))
    output = []
    for z, cells in sorted(floors.items()):
        owners = defaultdict(set)
        for p, row in cells.items():
            if row["owner"] is not None:
                owners[row["owner"]].add(p)
        rooms = {p: v["kind"] for p, v in cells.items()}
        flat = {
            p
            for p, r in cells.items()
            if r["kind"] not in {"Opening", "Wall"} and r["stair"] != "tread"
        }
        walls = {e for e, (role, _) in edges[z].items() if role in {"Wall", "Window"}}
        doors = {e for e, (role, _) in edges[z].items() if role == "Door"}
        program = [(v, "living_with_explicit_bed") for v in owners.values()]
        obs = floor_observations(
            rooms, program, starts[z], flat, walls, doors, "Circulation"
        )
        fixtures = {p for p, r in cells.items() if r["fixture"]}
        furnished = floor_observations(
            rooms, program, starts[z], flat - fixtures, walls, doors, "Circulation"
        )
        output.append(
            {
                "level": z,
                **obs,
                "furnished_suites": furnished["suites"],
                "furnished_front_groups_with_all_doors_shut": furnished[
                    "door_front_groups_with_all_doors_shut"
                ],
            }
        )
    return {"site": site, "floors": output}


def quantiles(values):
    a = sorted(values)
    if not a:
        return None
    return {
        "n": len(a),
        "p10": a[(len(a) - 1) // 10],
        "median": median(a),
        "p90": a[9 * (len(a) - 1) // 10],
        "max": a[-1],
    }


def summarize(floors):
    samples = [suite for f in floors for suite in f["suites"]]
    programs = defaultdict(list)
    for sample in samples:
        programs[sample["program"]].append(sample)
    return {
        "buildings": len({tuple(f["record"]) for f in floors}),
        "floors_with_suites": sum(bool(f["suites"]) for f in floors),
        "hall_axes_on_occupied_floors": Counter(
            f["long_hall_axes"] for f in floors if f["suites"]
        ),
        "suites": len(samples),
        "unique_threshold_to_public_flat_floor": sum(
            s["public_edges"] == 1 for s in samples
        ),
        "reachable_from_grade_or_arriving_stair": sum("steps" in s for s in samples),
        "reachable_with_all_common_doors_shut": sum(
            s.get("common_doors_shut", False) for s in samples
        ),
        "by_program": {
            program: {
                "count": len(group),
                "geometry": {
                    key: quantiles(s[key] for s in group if key in s)
                    for key in ("area", "aspect", "perimeter", "steps", "turns")
                },
                "inside_of_private_threshold": Counter(
                    s["entry_room"] for s in group if "entry_room" in s
                ),
                "outside_of_private_threshold": Counter(
                    s["outside_room"] for s in group if "outside_room" in s
                ),
            }
            for program, group in sorted(programs.items())
        },
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--installation", type=Path)
    cli.add_argument("--generated", type=Path, nargs="*")
    args = cli.parse_args()
    result = {}
    if args.installation:
        from large_home_plates import audit

        plates = []

        def collect(*inputs):
            plates.append(installed_floor(*inputs))

        census = audit(args.installation.resolve(), "Muldraugh, KY", collect)
        result.update(
            installed_buildings_scanned=census["all_building_records"],
            installed_all=summarize(plates),
            installed_ordinary_52_66=summarize(
                [
                    f
                    for f in plates
                    if f["building_kitchens"] in {52, 66} and f["level"] > 0
                ]
            ),
            installed_other_buildings=summarize(
                [f for f in plates if f["building_kitchens"] not in {52, 66}]
            ),
            installed_floors=plates,
        )
    if args.generated:
        result["generated"] = [generated_floors(d) for d in args.generated]
    if not result:
        cli.error("supply an installation or an exported floor plan")
    print(json.dumps(result, indent=2))
