"""Test connected metro growth budgets against the v21 physical planning frame."""

import argparse
import csv
import heapq
import json
import math
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class Cell:
    metro: int
    other_settlements: int
    pasture: int
    crop: int
    protected: int
    relief: int
    road: int
    county: int


def read_frame(path):
    frames = defaultdict(dict)
    with path.open(encoding="utf-8-sig", newline="") as source:
        for row in csv.DictReader(source):
            key = int(row["seed"]), int(row["phase"])
            at = int(row["left"]), int(row["top"])
            cell = Cell(
                *(
                    int(row[k])
                    for k in (
                        "metro_probes",
                        "other_settlement_probes",
                        "pasture_probes",
                        "crop_probes",
                        "other_probes",
                        "relief_m",
                        "nearest_stitched_road_m",
                        "nearest_county_road_m",
                    )
                )
            )
            if (
                at in frames[key]
                or cell.metro
                + cell.other_settlements
                + cell.pasture
                + cell.crop
                + cell.protected
                != 16
            ):
                raise ValueError(f"Invalid or repeated sample at {key} {at}")
            frames[key][at] = cell
    return frames


def adjacent(at):
    x, y = at
    return ((x - 1000, y), (x + 1000, y), (x, y - 1000), (x, y + 1000))


def read_crossings(path, mode):
    links = defaultdict(list)
    with path.open(encoding="utf-8-sig", newline="") as source:
        for row in csv.DictReader(source):
            kind = row["source"]
            if kind not in {"local_gate", "metro_stitched_link"}:
                raise ValueError(f"Unknown crossing type {kind!r}")
            if mode == "local" and kind != "local_gate":
                continue
            phase = int(row["phase_m"])
            left = int(row["from_cell_left"]), int(row["from_cell_top"])
            right = int(row["to_cell_left"]), int(row["to_cell_top"])
            steps = int(row["road_steps"])
            if (
                left == right
                or steps <= 0
                or any((v - phase) % 1000 for p in (left, right) for v in p)
            ):
                raise ValueError("Invalid certified road endpoints or length")
            links[int(row["seed"]), phase].append((left, right, steps))
    return links


def grow(frame, max_crop, road_limit, county=False, crossings=()):
    """Rank external cells by least cumulative cost from the measured metro edge."""
    inside = {p for p, c in frame.items() if c.metro >= 8}
    allowed = {
        p
        for p, c in frame.items()
        if p not in inside
        and c.other_settlements == 0
        and c.pasture + c.crop >= 12
        and c.crop <= max_crop
        and c.relief <= 15
        and (
            road_limit is None
            or 0 <= c.road <= road_limit
            or (county and c.county >= 0)
        )
    }

    def cost(p):
        c = frame[p]
        # Stable scenario weights. A 1 km step costs 100; prioritize flatter
        # ground, retained crops and access. Road probes are censored at 4 km.
        return (
            100 + c.crop * 6 + 2 * c.relief + (c.road if c.road >= 0 else 4001) // 100
        )

    best = {p: cost(p) for p in allowed if any(q in inside for q in adjacent(p))}
    roads = defaultdict(list)
    for left, right, steps in crossings:
        if left not in frame or right not in frame:
            raise ValueError(
                "Road endpoint falls outside its certified seed and grid phase"
            )
        # Charge for travel along the certified road. Only a qualifying arrival
        # square can receive development. No intermediate square is admitted.
        travel = math.ceil(steps / 10)
        for start, end in ((left, right), (right, left)):
            if end not in allowed:
                continue
            if start in inside:
                best[end] = min(best.get(end, math.inf), travel + cost(end))
            elif start in allowed:
                roads[start].append((end, travel))
    frontier = [(score, p) for p, score in best.items()]
    heapq.heapify(frontier)
    ordered = []
    while frontier:
        value, p = heapq.heappop(frontier)
        if best[p] != value:
            continue
        ordered.append(p)
        edges = [(q, 0) for q in adjacent(p)]
        edges.extend(roads.get(p, ()))
        for q, travel in edges:
            if q in allowed:
                score = value + cost(q) + travel
                if score < best.get(q, math.inf):
                    best[q] = score
                    heapq.heappush(frontier, (score, q))
    return inside, len(allowed), ordered


def plan(frame, crop, limit, county, housing, target, crossings=()):
    inside, potential, order = grow(frame, crop, limit, county, crossings)
    # Each admitted square is one gross km². Credit its non-metro fraction
    # only. Preserve all existing metro land represented in the density frame.
    goal = max(0, target - housing["frame_km2"])
    picked = []
    credit = 0
    for p in order:
        if credit >= goal:
            break
        picked.append(p)
        credit += (16 - frame[p].metro) / 16
    pasture_area = sum(frame[p].pasture for p in picked) / 16
    crop_area = sum(frame[p].crop for p in picked) / 16
    retained_area = sum(frame[p].protected for p in picked) / 16
    assert pasture_area + crop_area + retained_area == credit
    # Rebalance ONLY the sampled suburban stock. Core dwellings stay at home.
    # Existing suburban frame receives one unit of weight per km². New land
    # receives weights only for dry pasture/crop probes. Remaining ground
    # remains in the footprint as public or protected land with zero allocation.
    weights = [(p, (frame[p].pasture + frame[p].crop) / 16) for p in picked]
    housing_total = housing["suburban_dwellings"]
    weights.append((None, housing["suburban_frame_km2"]))
    divisor = sum(w for _, w in weights)
    quotas = [housing_total * w / divisor for _, w in weights]
    allocation = [math.floor(q) for q in quotas]
    for index in sorted(
        range(len(quotas)), key=lambda i: (-(quotas[i] - allocation[i]), i)
    )[: housing_total - sum(allocation)]:
        allocation[index] += 1
    assert sum(allocation) == housing_total
    homes = dict(zip((p for p, _ in weights), allocation))
    return (
        {
            "sampled_existing_metro_cells": len(inside),
            "standalone_candidate_cells": potential,
            "connected_candidate_cells": len(order),
            "allocated_grid_cells": len(picked),
            "new_gross_area_km2": credit,
            "target_extra_area_km2": round(goal, 4),
            "shortfall_km2": round(max(0, goal - credit), 4),
            "target_met": credit >= goal,
            "new_dry_pasture_km2": pasture_area,
            "new_crop_exposed_km2": crop_area,
            "other_retained_km2": retained_area,
            "original_suburban_budget": housing_total,
            "retained_suburban_dwellings": homes[None],
            "transferred_dwellings": housing_total - homes[None],
            "retained_core_dwellings": housing["core_dwellings"],
            "new_outer_dwellings_per_gross_km2": round(
                (housing_total - homes[None]) / credit, 2
            )
            if credit
            else None,
        },
        {p: homes[p] for p in picked},
        inside,
    )


def housing_by_seed(path):
    result = defaultdict(dict)
    with path.open(encoding="utf-8-sig", newline="") as source:
        for row in csv.DictReader(source):
            if (
                row["generator_version"] != "21"
                or row["measure"] != "declared_dwellings"
            ):
                continue
            if row["scope"] not in {"metro_core", "metro_suburb"}:
                continue
            key = "core" if row["scope"] == "metro_core" else "suburban"
            attrs = result[int(row["seed"])]
            if key + "_dwellings" in attrs:
                raise ValueError("Duplicate metro stratum")
            attrs[key + "_dwellings"] = round(float(row["estimate"]))
            attrs[key + "_frame_km2"] = float(row["frame_km2"])
    for attrs in result.values():
        attrs["frame_km2"] = attrs["core_frame_km2"] + attrs["suburban_frame_km2"]
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("frame", type=Path)
    parser.add_argument("density", type=Path)
    parser.add_argument("census", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--allocation", type=Path, required=True)
    parser.add_argument(
        "--crossings", type=Path, help="Verified edge CSV from metro_west_crossing"
    )
    parser.add_argument(
        "--crossing-mode",
        choices=["local", "all"],
        default="local",
        help="Use local gate crossings alone or also allow certified metro-origin roads",
    )
    args = parser.parse_args()
    housing = housing_by_seed(args.density)
    crossings = (
        read_crossings(args.crossings, args.crossing_mode) if args.crossings else {}
    )
    target = json.loads(args.census.read_text(encoding="utf-8"))[
        "bands_by_in_state_housing_units"
    ]["largest"]["land_km2"]
    rows = []
    with args.allocation.open("w", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(
            [
                "seed",
                "phase",
                "left",
                "top",
                "metro_probes",
                "other_settlement_probes",
                "pasture_probes",
                "crop_probes",
                "other_probes",
                "road_m",
                "existing",
                "assigned_units",
                "county_road_m",
            ]
        )
        for (seed, phase), frame in sorted(read_frame(args.frame).items()):
            for crop in (0, 4, 16):
                for limit, county in (
                    (2000, False),
                    (4000, False),
                    (4000, True),
                    (None, False),
                ):
                    data, homes, inside = plan(
                        frame,
                        crop,
                        limit,
                        county,
                        housing[seed],
                        target,
                        crossings.get((seed, phase), ()),
                    )
                    if args.crossings:
                        data["crossing_mode"] = args.crossing_mode
                        data["certified_road_edges_in_frame"] = len(
                            crossings.get((seed, phase), ())
                        )
                    rows.append(
                        dict(
                            seed=seed,
                            phase_m=phase,
                            max_crop_probes=crop,
                            road_limit_m=limit,
                            county_access=county,
                            **data,
                        )
                    )
                    if crop == 16 and county:
                        for (x, y), cell in sorted(frame.items()):
                            writer.writerow(
                                [
                                    seed,
                                    phase,
                                    x,
                                    y,
                                    cell.metro,
                                    cell.other_settlements,
                                    cell.pasture,
                                    cell.crop,
                                    cell.protected,
                                    cell.road,
                                    int((x, y) in inside),
                                    homes.get((x, y), ""),
                                    cell.county,
                                ]
                            )
    args.output.write_text(json.dumps(rows, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
