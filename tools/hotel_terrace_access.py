"""Measure shared terraces reachable from public stair doors in generated hotel plans."""

import argparse
import csv
import json
import subprocess
from collections import Counter, defaultdict
from pathlib import Path
from statistics import median
import sys

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from common.proc_guard import BoundedProcess

PUBLIC = {"Hall", "Lounge", "Transfer", "Stairwell", "Terrace"}
CATALOGUE_FIELDS = ("seed", "entrance_x", "entrance_y", "inward_x", "inward_y")


def flood(starts, allowed, walls):
    visited = set(starts)
    stack = list(visited)
    while stack:
        point = stack.pop()
        x, y = point
        for neighbor in ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)):
            if (
                neighbor in allowed
                and neighbor not in visited
                and tuple(sorted((point, neighbor))) not in walls
            ):
                stack.append(neighbor)
                visited.add(neighbor)
    return visited


def measure_floor(level, cells, props, walls, doors):
    public = {p for p, room in cells.items() if room in PUBLIC} - props
    outlets = set()
    for a, b in doors:
        if a in public and b in public:
            for stair, hall in ((a, b), (b, a)):
                if cells[stair] == "Stairwell" and cells[hall] in {
                    "Hall",
                    "Transfer",
                    "Lounge",
                }:
                    outlets.add(hall)
    reachable = flood(outlets, public, walls)
    terrace = {p for p in public if cells[p] == "Terrace"}
    sizes = {True: [], False: []}
    while terrace:
        start = next(iter(terrace))
        part = flood([start], terrace, walls)
        sizes[start in reachable].append(len(part))
        terrace.difference_update(part)
    counts = Counter(cells.values())
    return {
        "level": level,
        "publicStairOutletSquares": len(outlets),
        "enclosedSupported": len(cells)
        - sum(counts[r] for r in ("Opening", "Balcony", "Terrace")),
        "balconySupported": counts["Balcony"],
        "ordinaryTerraceSupported": counts["Terrace"],
        "ordinaryTerraceFixtures": sum(cells.get(p) == "Terrace" for p in props),
        "reachableComponentSizes": sorted(sizes[True]),
        "isolatedComponentSizes": sorted(sizes[False]),
    }


def survey(stream, source):
    cells, props = defaultdict(dict), defaultdict(set)
    walls, doors = defaultdict(set), defaultdict(set)
    for row in csv.DictReader(stream, delimiter="\t"):
        level = int(row["level"])
        point = int(row["x"]), int(row["y"])
        record, label = row["record"], row["label"]
        if record == "cell":
            cells[level][point] = label
        elif record == "prop":
            props[level].add(point)
        elif record == "edge":
            other = int(row["to_x"]), int(row["to_y"])
            boundary = tuple(sorted((point, other)))
            if label == "Door":
                doors[level].add(boundary)
            elif label in ("Wall", "Window"):
                walls[level].add(boundary)
            else:
                raise ValueError(f"unknown boundary {label!r} in {source}")
    floors = [
        measure_floor(z, cells[z], props[z], walls[z], doors[z])
        for z in sorted(cells)
        if "Guest" in cells[z].values()
    ]
    if not floors:
        raise ValueError(f"no guest-floor cells in {source}")
    return {"source": source, "levels": floors}


def read_sites(args):
    for path in args.plans:
        with path.open(encoding="utf-8-sig", newline="") as stream:
            yield survey(stream, str(path))
    if args.catalogue:
        with args.catalogue.open(encoding="utf-8-sig", newline="") as stream:
            for row in csv.DictReader(stream):
                address = {field: int(row[field]) for field in CATALOGUE_FIELDS}
                command = [
                    str(args.exporter.resolve()),
                    *map(str, address.values()),
                    str(args.version),
                ]
                with BoundedProcess(
                    command, stdout=subprocess.PIPE, text=True, encoding="utf-8"
                ) as job:
                    site = survey(job.stdout, address)
                    rc = job.wait()
                    if rc:
                        raise subprocess.CalledProcessError(rc, command)
                yield site


def summarize(records):
    result = {}
    for prefix in ("reachable", "isolated"):
        sizes = [size for r in records for size in r[f"{prefix}ComponentSizes"]]
        result[f"{prefix}TerraceComponents"] = len(sizes)
        result[f"{prefix}TerraceCells"] = sum(sizes)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "plans", nargs="*", type=Path, help="hotel_floor_plan TSV exports"
    )
    parser.add_argument("--catalogue", type=Path, help="regional hotel address CSV")
    parser.add_argument(
        "--version",
        type=int,
        choices=(30, 31),
        default=30,
        help="generator used by the catalogue exporter",
    )
    parser.add_argument(
        "--exporter",
        type=Path,
        help="compiled hotel_floor_plan executable for --catalogue",
    )
    parser.add_argument(
        "-o", "--output", type=Path, help="write JSON here (default: stdout)"
    )
    args = parser.parse_args()
    if bool(args.catalogue) != bool(args.exporter) or not (
        args.plans or args.catalogue
    ):
        parser.error("supply TSV paths or both --catalogue and --exporter")
    sites = list(read_sites(args))
    if not sites:
        parser.error("empty catalogue")
    floors = [floor for site in sites for floor in site["levels"]]
    by_level = []
    for z in sorted({r["level"] for r in floors}):
        rows = [r for r in floors if r["level"] == z]
        by_level.append(
            {
                "level": z,
                "sites": len(rows),
                **summarize(rows),
                "enclosedSupportedMedian": median(r["enclosedSupported"] for r in rows),
                "sitesWithAnIsolatedTerrace": sum(
                    bool(r["isolatedComponentSizes"]) for r in rows
                ),
            }
        )
    report = {
        "siteCount": len(sites),
        "total": summarize(floors),
        "byLevel": by_level,
        "sites": sites,
    }
    output = json.dumps(report, indent=2)
    if args.output:
        args.output.write_text(output + "\n", encoding="utf-8")
    else:
        print(output)


if __name__ == "__main__":
    main()
