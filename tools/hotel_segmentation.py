"""Compare generated hotel floor plans after normalizing street direction and frontage reflection.

Read one or more hotel_floor_plan TSV exports or invoke the exporter once per catalogue
address. The JSON records exact floor and stack classes, exhaustive pair distances,
nearest neighbors and adjacent-storey reuse. Its method section specifies registration,
which features count, each denominator and the finite-sample weighting.
"""

import argparse
import csv
import itertools
import json
import subprocess
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from pathlib import Path
import sys
from typing import NamedTuple

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from common.proc_guard import BoundedProcess

CATALOGUE_FIELDS = ("seed", "entrance_x", "entrance_y", "inward_x", "inward_y")
METHOD = {
    "sample": "Each supplied plan is one observation. Pair probabilities weight each unordered pair of different observations once, without replacement. These describe the catalogue, not the generator's population frequencies.",
    "frame": "Depth increases inward from the primary grade entrance. Frontage is centered on the grade cell bounds, with doubled frontage coordinates for even widths. Rotation and translation are removed. Either frontage reflection is allowed, never a front-to-back reflection.",
    "physical": "Each cell is absent, supported or an explicit stair opening. Each cardinal boundary is absent, a fixed barrier (wall/window), or an operable door. Decorations, furniture, lock state, suite IDs and door anchor side are ignored.",
    "labelled": "Supported cells additionally retain their exported room use, e.g. Guest, Bath, Hall, Balcony. Exact classes compare every retained position and type.",
    "distance": "Changed physical or labelled positions divided by the union of exported cell positions and barrier/door positions. A changed type counts once. This excludes the empty plane and unpartitioned neighbor edges from the denominator.",
    "alignment": "For unlike buildings, enumerate both possible relative frontage reflections. Physical and labelled overall distances each take their own minimum. Component distances and absolute changed positions use the physical minimum, breaking ties by labelled distance. Same-alignment adjacent-floor measures keep coordinates fixed.",
    "components": "Cell support and edge fractions use the union of their own positions. Interior partitions include only edges with two explicitly present adjacent cells on that plan. Common-solid use change compares labels on tiles supported in both plans. Missing component denominators are omitted.",
    "stack": "Whole-stack pair distances pool cell and boundary counts across all levels using ONE reflection for the building. Exact classes additionally report complete ascending stair links with ordered tread locations. Missing floors count as absent for stack comparisons.",
    "nearest": "For each site compare its nearest same-program and different-program physical distance. Only sites with both alternatives enter the closest-program tally, and exact ties have their own counter.",
    "statistics": "Min, p10, median, p90 and max use linear interpolation between adjacent sorted observations. The sample includes all qualifying pairs; pair observations share buildings.",
}


class Registry:
    """Share coordinate bits within a run. Exact comparisons use the masks themselves."""

    def __init__(self):
        self.cells = {}
        self.edges = {}
        self.roles = {}

    @staticmethod
    def bit(table, key):
        bit = table.get(key)
        if bit is None:
            bit = 1 << len(table)
            table[key] = bit
        return bit


class Mask(NamedTuple):
    cells: int = 0
    openings: int = 0
    edges: int = 0
    doors: int = 0
    interior: int = 0
    labels: tuple = ()

    def signature(self, labelled):
        return self[:4] + ((self.labels,) if labelled else ())


EMPTY = Mask()


@dataclass
class Floor:
    cells: dict = field(default_factory=dict)
    edges: dict = field(default_factory=dict)


@dataclass
class Site:
    program: str
    inward: tuple
    floors: dict  # level -> (unreflected mask, frontage-reflected mask)
    stairs: tuple  # two corresponding views of directed flights
    source: object


def encode_floor(floor, registry, transform):
    occupied = openings = boundaries = doors = interior = 0
    roles = defaultdict(int)
    for point, role in floor.cells.items():
        bit = registry.bit(registry.cells, transform(point))
        occupied |= bit
        roles[role] |= bit
        if role == "Opening":
            openings |= bit
    # A binary code per room label lets a point with a changed label count once.
    planes = []
    for role, bits in roles.items():
        code = registry.roles.setdefault(role, len(registry.roles) + 1)
        while len(planes) < code.bit_length():
            planes.append(0)
        for i in range(code.bit_length()):
            if code & (1 << i):
                planes[i] |= bits
    for (a, b), label in floor.edges.items():
        ax, ay = transform(a)
        bx, by = transform(b)
        # Cardinal edges have distinct midpoint coordinates on the doubled grid.
        bit = registry.bit(registry.edges, (ax + bx, ay + by))
        boundaries |= bit
        if label == "Door":
            doors |= bit
        if a in floor.cells and b in floor.cells:
            interior |= bit
    return Mask(occupied, openings, boundaries, doors, interior, tuple(planes))


def read_plan(stream, registry, source):
    floors = defaultdict(Floor)
    flights, treads = {}, defaultdict(dict)
    site = None
    for row in csv.DictReader(stream, delimiter="\t"):
        record = row["record"]
        if record not in {"site", "cell", "edge", "stair", "tread"}:
            continue
        z = int(row["level"])
        point = int(row["x"]), int(row["y"])
        if record == "site":
            if site is not None:
                raise ValueError(f"multiple site records in {source}")
            site = (point, (int(row["to_x"]), int(row["to_y"])), row["value"])
        elif record == "cell":
            floors[z].cells[point] = row["label"]
        elif record == "tread":
            treads[z, row["index"]][int(row["value"])] = point
        else:
            other = int(row["to_x"]), int(row["to_y"])
            if record == "stair":
                flights[z, row["index"]] = point, int(row["value"]), other
            else:
                if abs(point[0] - other[0]) + abs(point[1] - other[1]) != 1:
                    raise ValueError(f"non-cardinal boundary in {source}")
                if row["label"] not in {"Wall", "Window", "Door"}:
                    raise ValueError(f"unknown boundary {row['label']} in {source}")
                floors[z].edges[tuple(sorted((point, other)))] = row["label"]
    if site is None or not floors[0].cells:
        raise ValueError(f"missing site or grade cells in {source}")
    origin, inward, program = site
    dx, dy = inward
    if abs(dx) + abs(dy) != 1:
        raise ValueError(f"non-cardinal frontage in {source}")
    frontage = [x * abs(dy) + y * abs(dx) for x, y in floors[0].cells]
    center_twice = min(frontage) + max(frontage)
    masks, stair_views = defaultdict(list), []
    if flights.keys() != treads.keys() or any(
        set(steps) != {0, 1, 2} for steps in treads.values()
    ):
        raise ValueError(f"incomplete three-tread flight in {source}")
    for sign in (1, -1):

        def transform(point, reflection=sign):
            x, y = point
            u = 2 * (x * abs(dy) + y * abs(dx)) - center_twice
            v = (x - origin[0]) * dx + (y - origin[1]) * dy
            return reflection * u, v

        for level, floor in floors.items():
            masks[level].append(encode_floor(floor, registry, transform))
        stair_views.append(
            tuple(
                sorted(
                    (
                        key[0],
                        transform(a),
                        z,
                        transform(b),
                        tuple(transform(treads[key][step]) for step in range(3)),
                    )
                    for key, (a, z, b) in flights.items()
                )
            )
        )
    return Site(program, inward, dict(masks), tuple(stair_views), source)


class Counts(NamedTuple):
    cell_union: int
    edge_union: int
    support_changed: int
    edge_changed: int
    label_changed: int
    interior_union: int
    interior_changed: int
    common_solid: int
    common_labels_changed: int

    def distance(self, labelled=False):
        changed = self.label_changed if labelled else self.support_changed
        return (changed + self.edge_changed) / max(1, self.cell_union + self.edge_union)


def compare(a, b):
    edge_delta = (a.edges ^ b.edges) | (a.doors ^ b.doors)
    label_delta = 0
    for x, y in itertools.zip_longest(a.labels, b.labels, fillvalue=0):
        label_delta |= x ^ y
    interior_delta = (a.interior ^ b.interior) | (
        (a.doors ^ b.doors) & a.interior & b.interior
    )
    solid = a.cells & b.cells & ~(a.openings | b.openings)
    return Counts(
        (a.cells | b.cells).bit_count(),
        (a.edges | b.edges).bit_count(),
        ((a.cells ^ b.cells) | (a.openings ^ b.openings)).bit_count(),
        edge_delta.bit_count(),
        label_delta.bit_count(),
        (a.interior | b.interior).bit_count(),
        interior_delta.bit_count(),
        solid.bit_count(),
        (solid & label_delta).bit_count(),
    )


class Effect(NamedTuple):
    physical: float
    labelled: float
    changed_physical_positions: int
    cell_support: float | None
    all_boundaries: float | None
    interior_partitions: float | None
    use_on_shared_support: float | None


def effect(alignments):
    best = min(alignments, key=lambda r: (r.distance(), r.distance(True)))

    def ratio(numerator, denominator):
        return numerator / denominator if denominator else None

    return Effect(
        best.distance(),
        min(r.distance(True) for r in alignments),
        best.support_changed + best.edge_changed,
        ratio(best.support_changed, best.cell_union),
        ratio(best.edge_changed, best.edge_union),
        ratio(best.interior_changed, best.interior_union),
        ratio(best.common_labels_changed, best.common_solid),
    )


def quantiles(values):
    data = sorted(v for v in values if v is not None)
    if not data:
        return {"n": 0}

    def at(p):
        position = (len(data) - 1) * p
        i = int(position)
        return round(
            data[i] + (position - i) * (data[min(i + 1, len(data) - 1)] - data[i]), 7
        )

    return {
        "n": len(data),
        "min": at(0),
        "p10": at(0.1),
        "median": at(0.5),
        "p90": at(0.9),
        "max": at(1),
    }


def summarize(samples):
    n = len(samples)
    rates = {}
    for metric in ("physical", "labelled"):
        distances = [getattr(s, metric) for s in samples]
        rates[metric] = {
            name: sum(v <= limit for v in distances) / n
            for name, limit in (
                ("exact", 0),
                ("atMost1Percent", 0.01),
                ("atMost5Percent", 0.05),
                ("atMost10Percent", 0.10),
                ("atMost20Percent", 0.20),
            )
        }
        rates[metric]["atLeast25Percent"] = sum(v >= 0.25 for v in distances) / n
    return {
        "pairs": n,
        "observedProbability": rates,
        "distance": {
            name: quantiles(getattr(s, name) for s in samples)
            for name in Effect._fields
        },
    }


def class_summary(keys):
    counts = Counter(keys)
    return {
        "distinct": len(counts),
        "classSizeHistogram": dict(sorted(Counter(counts.values()).items())),
    }


def stack_signature(site, flip, labelled, include_stairs):
    planes = tuple(
        (z, site.floors[z][flip].signature(labelled)) for z in sorted(site.floors)
    )
    return (planes, site.stairs[flip]) if include_stairs else planes


def exact_classes(sites, levels):
    floors, stacks = {}, {}
    for z in levels:
        views = [site.floors[z] for site in sites if z in site.floors]
        floors[z] = {
            name: class_summary(
                min(a.signature(flag), b.signature(flag)) for a, b in views
            )
            for name, flag in (("physical", False), ("labelled", True))
        }
    for name, flag in (("physical", False), ("labelled", True)):
        for include_stairs in (False, True):
            keys = (
                min(
                    stack_signature(site, flip, flag, include_stairs) for flip in (0, 1)
                )
                for site in sites
            )
            stacks[name + ("WithStairs" if include_stairs else "")] = class_summary(
                keys
            )
    stacks["stairFlightsAlone"] = class_summary(min(site.stairs) for site in sites)
    return {"floors": floors, "stack": stacks}


def nearest_summary(neighbors):
    same = []
    different = []
    either = []
    tally = Counter()
    for choices in neighbors.values():
        a = choices.get("sameProgram")
        b = choices.get("differentProgram")
        either.append(min(choices.values()))
        if a is not None:
            same.append(a)
        if b is not None:
            different.append(b)
        if a is not None and b is not None:
            outcome = (
                "sameProgram" if a < b else "differentProgram" if b < a else "tied"
            )
            tally[outcome] += 1
    return {
        "anyNeighborPhysical": quantiles(either),
        "sameProgramNeighborPhysical": quantiles(same),
        "differentProgramNeighborPhysical": quantiles(different),
        "closestProgramCounts": tally,
    }


def record_pair(samples, neighbors, sample, tags, indices, program_group):
    for tag in tags:
        samples[tag].append(sample)
    for index in indices:
        best = neighbors[index]
        best[program_group] = min(best.get(program_group, 1.0), sample.physical)


def analyze(sites):
    levels = sorted(set().union(*(s.floors for s in sites)))
    groups = defaultdict(lambda: defaultdict(list))
    vertical = defaultdict(lambda: defaultdict(list))
    nearest = defaultdict(lambda: defaultdict(dict))
    for (i, a), (j, b) in itertools.combinations(enumerate(sites), 2):
        program_group = "sameProgram" if a.program == b.program else "differentProgram"
        tags = ["all", program_group, "+".join(sorted((a.program, b.program)))]
        if a.inward == b.inward:
            tags.append("sameInward:" + program_group)

        pooled = [[0] * len(Counts._fields) for _ in range(2)]
        for z in sorted(a.floors.keys() | b.floors.keys()):
            first = a.floors.get(z, (EMPTY, EMPTY))[0]
            alternatives = [compare(first, m) for m in b.floors.get(z, (EMPTY, EMPTY))]
            for total, counts in zip(pooled, alternatives):
                for k, value in enumerate(counts):
                    total[k] += value
            if z in a.floors and z in b.floors:
                level = str(z)
                record_pair(
                    groups[level],
                    nearest[level],
                    effect(alternatives),
                    tags,
                    (i, j),
                    program_group,
                )
        sample = effect([Counts(*row) for row in pooled])
        record_pair(
            groups["wholeStack"],
            nearest["wholeStack"],
            sample,
            tags,
            (i, j),
            program_group,
        )
    for site in sites:
        for z in sorted(site.floors):
            if z + 1 not in site.floors:
                continue
            lower = site.floors[z][0]
            upper = site.floors[z + 1]
            fixed = compare(lower, upper[0])
            transition = vertical[f"{z}->{z + 1}"]
            transition["sameAlignment"].append(effect([fixed]))
            transition["allowReflection"].append(
                effect([fixed, compare(lower, upper[1])])
            )
    families = Counter(site.program for site in sites)
    n = len(sites)
    return {
        "method": METHOD,
        "observations": n,
        "unorderedPairs": n * (n - 1) // 2,
        "programs": {
            k: {"sites": v, "siteShare": v / n} for k, v in sorted(families.items())
        },
        "pairComposition": {
            k: {"pairs": len(v), "shareOfAllPairs": len(v) / (n * (n - 1) // 2)}
            for k, v in groups["wholeStack"].items()
            if k != "all"
        },
        "exactClasses": exact_classes(sites, levels),
        "nearestNeighbor": {z: nearest_summary(rows) for z, rows in nearest.items()},
        "pairwise": {
            k: {g: summarize(samples) for g, samples in rows.items()}
            for k, rows in groups.items()
        },
        "adjacentStoreysWithinSites": {
            k: {g: summarize(samples) for g, samples in rows.items()}
            for k, rows in vertical.items()
        },
        "inputs": [
            {"source": s.source, "program": s.program, "inward": s.inward}
            for s in sites
        ],
    }


def read_inputs(args):
    registry = Registry()
    for file in args.plans:
        with file.open(encoding="utf-8-sig", newline="") as stream:
            yield read_plan(stream, registry, str(file))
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
                    plan = read_plan(job.stdout, registry, address)
                    rc = job.wait()
                    if rc:
                        raise subprocess.CalledProcessError(rc, command)
                yield plan


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog="Read exports directly\n  hotel_segmentation.py first.tsv second.tsv -o shapes.json\n"
        "Export a regional catalogue\n  hotel_segmentation.py --catalogue hotels.csv --exporter target/release/examples/hotel_floor_plan "
        "--version 31 -o shapes.json",
    )
    parser.add_argument(
        "plans", nargs="*", type=Path, help="hotel_floor_plan TSV exports"
    )
    parser.add_argument(
        "--catalogue", type=Path, help="CSV of seeded, oriented hotel addresses"
    )
    parser.add_argument(
        "--exporter", type=Path, help="compiled hotel_floor_plan executable"
    )
    parser.add_argument(
        "--version", type=int, help="explicit generator version for catalogue exports"
    )
    parser.add_argument(
        "-o", "--output", type=Path, help="JSON destination (default: stdout)"
    )
    args = parser.parse_args()
    if bool(args.catalogue) != bool(args.exporter) or bool(args.catalogue) != (
        args.version is not None
    ):
        parser.error(
            "catalogue mode requires --catalogue, --exporter and --version together"
        )
    sites = list(read_inputs(args))
    if not sites:
        parser.error("supply plan TSVs or a nonempty catalogue")
    report = analyze(sites)
    if args.catalogue:
        report["catalogue"] = str(args.catalogue)
        report["catalogueGeneratorVersion"] = args.version
    result = json.dumps(report, indent=2)
    if args.output:
        args.output.write_text(result + "\n", encoding="utf-8")
    else:
        print(result)


if __name__ == "__main__":
    main()
