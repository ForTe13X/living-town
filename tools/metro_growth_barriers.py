"""Diagnose road-independent barriers in the metro land budget survey.

For the named land-cover split, run with --cover-request requests.csv, then
pipe that file through the worldgen metro_barrier_cover example. Pass its
output back with --cover-results. The original survey combines those covers.
"""

import argparse
from collections import Counter, deque
import csv
import json
from pathlib import Path

from metro_land_budget import adjacent, grow, read_frame


CELL_M = 1000
FRAME_RADIUS_M = 65_000
REGION_LIMITS = (-120_000, -300_000, 120_000, 300_000)
KEY = ("seed", "phase", "left", "top")
COVER = ("lake", "river", "wetland", "dry_woodland", "nondry_woodland", "other_nondry")


def frame_centers(path):
    centers = {}
    with path.open(encoding="utf-8-sig", newline="") as source:
        for row in csv.DictReader(source):
            key = tuple(int(row[name]) for name in KEY[:2])
            center = int(row["metro_x"]), int(row["metro_y"])
            if centers.setdefault(key, center) != center:
                raise ValueError(f"Conflicting metro centers at {key}")
    return centers


def flood(allowed, starts, diagonal=False):
    found = set(starts)
    queue = deque(found)
    while queue:
        point = queue.popleft()
        neighbors = adjacent(point)
        if diagonal:
            x, y = point
            neighbors += tuple((x + dx, y + dy) for dx in (-CELL_M, CELL_M)
                               for dy in (-CELL_M, CELL_M))
        for neighbor in neighbors:
            if neighbor in allowed and neighbor not in found:
                found.add(neighbor)
                queue.append(neighbor)
    return found


def exterior(points, universe):
    return {near for p in points for near in adjacent(p) if near in universe}


def region_contains(point):
    left, top, right, bottom = REGION_LIMITS
    x, y = point
    return left <= x <= right - CELL_M and top <= y <= bottom - CELL_M


def clipped_cells(center, phase):
    x, y = center

    def axis(m):
        return range((m - FRAME_RADIUS_M) // CELL_M * CELL_M + phase - CELL_M,
                     (m + FRAME_RADIUS_M) // CELL_M * CELL_M + phase + 2 * CELL_M, CELL_M)

    return sum(
        not region_contains((left, top))
        for left in axis(x) for top in axis(y)
        if (left + CELL_M // 2 - x)**2 + (top + CELL_M // 2 - y)**2 <= FRAME_RADIUS_M**2
    )


def failures(cell, min_cover=12, max_other=0, max_relief=15):
    return "+".join(name for name, fails in (
        ("cover", cell.pasture + cell.crop < min_cover),
        ("settlement", cell.other_settlements > max_other),
        ("relief", cell.relief > max_relief),
    ) if fails)


def credit(frame, cells):
    return sum(16 - frame[p].metro for p in cells) / 16


def diagnose(frame, center, phase):
    metro, possible, order = grow(frame, 16, None)
    reached = set(order)
    outside = frame.keys() - metro
    failed = {p: failures(frame[p]) for p in outside}
    allowed = {p for p in outside if not failed[p]}
    assert len(allowed) == possible
    detached = allowed - reached
    remaining = detached.copy()
    largest = set()
    while remaining:
        component = flood(remaining, [next(iter(remaining))])
        remaining.difference_update(component)
        if not largest or (len(component), min(component)) > (len(largest), min(largest)):
            largest = component
    rim = exterior(metro, outside)
    frontier = exterior(metro | reached, outside - allowed)
    gates = frontier & exterior(largest, outside)
    groups = {
        "metro_rim_cover_failure": {p for p in rim if "cover" in failed[p]},
        "reachable_frontier_cover_failure": {p for p in frontier if "cover" in failed[p]},
        "one_cell_gates_to_largest_detached": gates,
    }
    sensitivity = {}
    for name, cover, settlement, relief, diagonal in (
        ("diagonal", 12, 0, 15, True),
        ("no_settlement_screen", 12, 16, 15, False),
        ("no_relief_screen", 12, 0, 65535, False),
        ("no_settlement_or_relief_screen", 12, 16, 65535, False),
        ("11_of_16_cover", 11, 0, 15, False),
        ("8_of_16_cover", 8, 0, 15, False),
    ):
        candidate = {p for p in outside if not failures(frame[p], cover, settlement, relief)}
        connected = flood(candidate, metro, diagonal) - metro
        sensitivity[name] = {"eligible_cells": len(candidate), "connected_cells": len(connected),
                             "new_area_km2": credit(frame, connected)}
    return {
        "frame_cells": len(frame), "metro_cells": len(metro),
        "eligible_cells": possible, "connected_cells": len(reached),
        "connected_new_area_km2": credit(frame, reached),
        "detached_cells": len(detached), "largest_detached_cells": len(largest),
        "largest_detached_center": (
            [round(sum(p[d] + CELL_M / 2 for p in largest) / len(largest)) for d in (0, 1)]
            if largest else None
        ),
        "clipped_at_region_edge": clipped_cells(center, phase),
        "eligible_cells_touching_clipped_edge": sum(
            any(not region_contains(q) for q in adjacent(p)) for p in allowed
        ),
        "outside_screens": Counter(failed[p] or "eligible" for p in outside),
        "metro_rim_screens": Counter(failed[p] or "eligible" for p in rim),
        "reachable_frontier_screens": Counter(failed[p] for p in frontier),
        "one_cell_gates": [
            {"left": p[0], "top": p[1], "failed": failed[p], "cover_probes": frame[p].pasture + frame[p].crop,
             "other_settlement_probes": frame[p].other_settlements, "relief_m": frame[p].relief}
            for p in sorted(gates)
        ],
        "sensitivity": sensitivity,
    }, groups


def parse_covers(path):
    with path.open(encoding="utf-8-sig", newline="") as source:
        rows = {}
        for row in csv.DictReader(source):
            key = tuple(int(row[name]) for name in KEY)
            if key in rows:
                raise ValueError(f"Repeated cover sample at {key}")
            rows[key] = tuple(int(row[name]) for name in COVER)
        return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("frame", type=Path)
    parser.add_argument("--cover-request", type=Path)
    parser.add_argument("--cover-results", type=Path)
    args = parser.parse_args()
    frames = read_frame(args.frame)
    centers = frame_centers(args.frame)
    covers = parse_covers(args.cover_results) if args.cover_results else None
    requests = {}
    report = []
    for key, frame in sorted(frames.items()):
        data, groups = diagnose(frame, centers[key], key[1])
        if covers is not None:
            data["cover_probes"] = {}
        for name, points in groups.items():
            totals = Counter({cover: 0 for cover in COVER})
            for point in points:
                cell = frame[point]
                probe = (*key, *point)
                requests[probe] = cell.protected, cell.relief
                if covers is not None:
                    counts = covers[probe]
                    if min(counts) < 0 or sum(counts) != cell.protected:
                        raise ValueError(f"Cover split differs from frame at {probe}")
                    totals.update(dict(zip(COVER, counts)))
            if covers is not None:
                data["cover_probes"][name] = totals
        report.append(dict(seed=key[0], phase_m=key[1], **data))
    if args.cover_request:
        with args.cover_request.open("w", encoding="utf-8", newline="") as target:
            output = csv.writer(target)
            output.writerow([*KEY, "other_probes", "relief_m"])
            output.writerows((*key, *requests[key]) for key in sorted(requests))
    print(json.dumps(report, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
