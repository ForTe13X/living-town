"""Audit exported studio cells, furnishings and physical thresholds without calling the generator."""

import argparse
import csv
import json
from collections import Counter, defaultdict, deque
from pathlib import Path
from statistics import median


def read(folder, file):
    with (folder / file).open(encoding="utf-8-sig", newline="") as source:
        return list(csv.DictReader(source))


def xy(row, x, y):
    return int(row[x]), int(row[y])


def boundary(a, b):
    return (a, b) if a < b else (b, a)


def adjacent(p):
    x, y = p
    return ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1))


def flood(source, allowed, closed):
    if source not in allowed:
        return set()
    reached = {source}
    queue = deque([source])
    while queue:
        p = queue.popleft()
        for q in adjacent(p):
            if q in allowed and q not in reached and boundary(p, q) not in closed:
                reached.add(q)
                queue.append(q)
    return reached


def percentiles(values):
    values = sorted(values)
    if not values:
        return {}
    return {
        "p10": values[(len(values) - 1) // 10],
        "median": median(values),
        "p90": values[(len(values) - 1) * 9 // 10],
    }


def load(directory):
    (site,) = read(directory, "site.csv")
    floors, edges = defaultdict(dict), defaultdict(dict)
    for r in read(directory, "cells.csv"):
        z, p = int(r["level"]), xy(r, "x", "y")
        if p in floors[z]:
            raise ValueError("Two cells at the same position on one floor")
        r["owner"] = (
            xy(r, "suite_door_x", "suite_door_y") if r["suite_door_x"] else None
        )
        floors[z][p] = r
    for r in read(directory, "edges.csv"):
        z = int(r["level"])
        edge = boundary(xy(r, "ax", "ay"), xy(r, "bx", "by"))
        if edge in edges[z]:
            raise ValueError("Duplicate floor edge")
        edges[z][edge] = (
            r["kind"],
            xy(r, "anchor_x", "anchor_y") if r["anchor_x"] else None,
        )
    return site, floors, edges, read(directory, "stairs.csv")


def analyze(directory):
    site, floors, edges, flights = load(directory)
    roots = {0: xy(site, "door_x", "door_y")}
    for flight in flights:
        roots[int(flight["to_level"])] = xy(flight, "upper_x", "upper_y")
    output, samples, common_roots = [], [], {}
    for z, cells in sorted(floors.items()):
        floor_edges = edges[z]
        support = {p for p, r in cells.items() if r["kind"] not in ("Wall", "Opening")}
        fixtures = {p for p, r in cells.items() if r["fixture"]}
        private = defaultdict(set)
        for p in support:
            if cells[p]["owner"] is not None:
                private[cells[p]["owner"]].add(p)
        barriers = {
            e for e, (kind, _) in floor_edges.items() if kind in ("Wall", "Window")
        }
        thresholds = {
            anchor: e for e, (kind, anchor) in floor_edges.items() if kind == "Door"
        }
        if len(thresholds) != sum(kind == "Door" for kind, _ in floor_edges.values()):
            raise ValueError("Two doors at one save anchor on the same floor")
        private_solid = set().union(*private.values())
        unused = support - fixtures
        assert flood(roots[z], unused, barriers) == unused, (
            z,
            "unreachable furnished square",
        )
        closed_edges = barriers | {thresholds[k] for k in private if k in thresholds}
        old_thresholds = private.keys() - thresholds.keys()
        public = flood(roots[z], unused - old_thresholds, closed_edges)
        assert not public & private_solid, (
            z,
            "apartment leaks into public circulation",
        )
        assert public == unused - private_solid, (z, "isolated common square")
        for door, group in sorted(private.items()):
            if door in thresholds:
                a, b = thresholds[door]
                assert (a in group) != (b in group)
                start, hall = (a, b) if a in group else (b, a)
                assert hall in public and start in unused
                assert (
                    flood(start, unused, barriers | {thresholds[door]})
                    == group - fixtures
                )
            else:
                assert cells[door]["kind"] == "Door" and set(adjacent(door)) & public
                start = next(p for p in adjacent(door) if p in group - fixtures)
                assert flood(start, unused - {door}, barriers) == group - fixtures - {
                    door
                }
            roles = Counter(cells[p]["kind"] for p in group)
            assert all(roles[k] for k in ("Living", "Bath", "Kitchen"))
            assert any(cells[p]["fixture"] == "Cot" for p in group)
            samples.append(
                {
                    "level": z,
                    "door": door,
                    "solid": len(group) - int(door in old_thresholds),
                    "rooms": dict(roles),
                }
            )
        common_roots[z] = public
        output.append(
            {
                "level": z,
                "cells": len(cells),
                "suite_count": len(private),
                "private": len(private_solid) - len(old_thresholds),
                "common_or_other": len(support - private_solid) + len(old_thresholds),
                "whole_cell_suite_thresholds": len(old_thresholds),
                "wall_cells": sum(r["kind"] == "Wall" for r in cells.values()),
                "openings": sum(r["kind"] == "Opening" for r in cells.values()),
                "barrier_edges": len(barriers),
                "door_edges": len(thresholds),
                "fixtures": len(fixtures),
                "reachable_furnished": len(unused),
                "connected_with_all_private_doors_closed": len(public),
            }
        )
    assert sum(r["suite_count"] for r in output) == int(site["units"])
    for flight in flights:
        assert (
            xy(flight, "lower_x", "lower_y") in common_roots[int(flight["from_level"])]
        )
        assert xy(flight, "upper_x", "upper_y") in common_roots[int(flight["to_level"])]
    return {
        "site": site,
        "floors": output,
        "suite_size": percentiles(s["solid"] for s in samples),
        "room_size": {
            k: percentiles(s["rooms"][k] for s in samples)
            for k in ("Living", "Kitchen", "Bath")
        },
        "suites": samples,
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directory", type=Path)
    print(json.dumps(analyze(cli.parse_args().directory), indent=2))
