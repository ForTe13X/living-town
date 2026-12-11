"""Compare vertical bathroom registration in packed hotels and exported hall hotels.

Each upper bathroom is one observation. Project its cells unchanged into the
immediately lower storey of the same building. Resolve guest suites by their
private bath door and guest-side hall threshold, independently on each storey.
"""

import argparse
import csv
import hashlib
import io
import json
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from pathlib import Path

from attached_home_routes import read_edges
from hotel_stair_routes import packed_squares
from mixed_use_inventory import address_rooms
from motel_access import GUEST_LABELS, lodging_records, room_ownership


@dataclass
class Plate:
    cells: dict = field(default_factory=dict)  # XY -> (room identity, descriptive use)
    doors: list = field(default_factory=list)


@dataclass
class Bathroom:
    cells: set
    entry: tuple | None
    suite: set


def describe(plate):
    rooms = defaultdict(set)
    links = defaultdict(list)
    for point, (room, _) in plate.cells.items():
        rooms[room].add(point)
    for a, b in plate.doors:
        for inside, other in ((a, b), (b, a)):
            owner = plate.cells.get(inside)
            neighbor = plate.cells.get(other)
            if owner and (not neighbor or neighbor[0] != owner[0]):
                links[owner[0]].append((inside, neighbor))
    baths = []
    for room, footprint in rooms.items():
        if plate.cells[next(iter(footprint))][1] != "bathroom":
            continue
        entry = None
        suite = set()
        # Strict leaf bathroom, two-door guest room, one threshold onto the hall.
        if len(links[room]) == 1:
            _, neighbor = links[room][0]
            if neighbor and neighbor[1] == "guest":
                guest = neighbor[0]
                entries = [at for at, to in links[guest] if to and to[1] == "hall"]
                if len(links[guest]) == 2 and len(entries) == 1:
                    entry = entries[0]
                    suite = rooms[guest] | footprint
        baths.append(Bathroom(footprint, entry, suite))
    return baths


def installed(install, map_name, numbers):
    root = install / "media/maps" / map_name
    _, _, records = lodging_records(root)
    order = sorted(records)
    if any(n < 1 or n > len(order) for n in numbers):
        raise ValueError(f"Lodging record numbers must be in 1..{len(order)}")
    selected = {order[i - 1]: records[order[i - 1]] for i in numbers}
    owners, labels = address_rooms(selected)
    _, indoor, ambiguous = room_ownership(owners, labels)
    if ambiguous:
        raise ValueError("Overlapping interior room addresses in the selected records")
    tiles, coverage = read_edges(install, root, packed_squares(owners))
    records_by_address = {key: defaultdict(Plate) for key in selected}
    for (x, y, z), owner in indoor.items():
        label = labels[owner]
        if label == "bathroom" and (x, y, z) not in tiles.supported:
            raise ValueError(
                "Named bathroom contains a square without packed floor support"
            )
        if (x, y, z) in tiles.supported:
            use = "guest" if label in GUEST_LABELS else label
            records_by_address[owner[0]][z].cells[x, y] = owner, use
    for a, b in tiles.door:
        addresses = {indoor[q][0] for q in (a, b) if q in indoor}
        for key in addresses:
            records_by_address[key][a[2]].doors.append((a[:2], b[:2]))
    return {f"record{n}": records_by_address[order[n - 1]] for n in numbers}, dict(
        coverage
    )


def generated(path, address):
    plates = defaultdict(Plate)
    identified = False
    with path.open(encoding="utf-8-sig", newline="") as stream:
        for row in csv.DictReader(stream, delimiter="\t"):
            z = int(row["level"])
            point = int(row["x"]), int(row["y"])
            label = row["label"]
            record = row["record"]
            if record == "site":
                actual = tuple(int(row[k]) for k in ("x", "y", "to_x", "to_y"))
                expected = tuple(
                    int(address[k])
                    for k in ("entrance_x", "entrance_y", "inward_x", "inward_y")
                )
                if (
                    actual != expected
                    or row["value"] != address["program"]
                    or identified
                ):
                    raise ValueError(f"Wrong hotel export at {path}")
                identified = True
            elif record == "cell" and label != "Opening":
                use = "bathroom" if label in {"Bath", "StaffBath"} else label.lower()
                plates[z].cells[point] = (label, row["index"]), use
            elif record == "edge" and label == "Door":
                plates[z].doors.append((point, (int(row["to_x"]), int(row["to_y"]))))
    if not identified:
        raise ValueError(f"Missing hotel identification in {path}")
    return plates


def placements(shape, upper, lower_baths):
    """Move one oriented footprint across the supported upper room mask."""
    outcomes = Counter()
    for x, y in upper:
        candidate = {(x + dx, y + dy) for dx, dy in shape}
        if candidate <= upper:
            hits = candidate & lower_baths
            outcomes[
                "full" if hits == candidate else "partial" if hits else "none"
            ] += 1
    total = outcomes.total()
    if total == 0:
        raise ValueError("Observed bathroom did not fit its own storey")
    return {k: outcomes[k] / total for k in ("full", "partial", "none")}


def observe(stats, group, z, lower, upper):
    below = describe(lower)
    by_entry = {b.entry: b for b in below if b.entry is not None}
    if len(by_entry) != sum(b.entry is not None for b in below):
        raise ValueError("Ambiguous suite threshold")
    lower_use = {q: use for q, (_, use) in lower.cells.items()}
    lower_baths = {q for bath in below for q in bath.cells}
    upper_cells = set(upper.cells)
    baseline = {}
    for bath in describe(upper):
        paired = by_entry.get(bath.entry)
        if bath.entry is None:
            cohort = "otherBathroom"
        elif paired is None:
            cohort = "guestWithUnmatchedEntrance"
        elif paired.suite == bath.suite:
            cohort = "guestWithSameEntranceAndSuiteOutline"
        else:
            cohort = "guestWithSameEntranceAndDifferentSuiteOutline"
        x0, y0 = min(bath.cells)
        shape = tuple(sorted((x - x0, y - y0) for x, y in bath.cells))
        if shape not in baseline:
            baseline[shape] = placements(shape, upper_cells, lower_baths)
        hits = bath.cells & lower_baths
        fringe = {
            (x + dx, y + dy)
            for x, y in bath.cells
            for dx, dy in ((0, -1), (1, 0), (0, 1), (-1, 0))
        }
        lower_composition = Counter(
            lower_use.get(q, "noSupportedNamedRoom") for q in bath.cells
        )
        for k in ("all", cohort):
            row = stats[group][f"{z}->{z + 1}"][k]
            result = "full" if hits == bath.cells else "partial" if hits else "none"
            row["bathrooms"] += 1
            row[result] += 1
            row["cells"] += len(bath.cells)
            row["cellsOverAnyBathroom"] += len(hits)
            for outcome, chance in baseline[shape].items():
                row["expectedRoomCount:" + outcome] += chance
            if not hits:
                composition = ",".join(
                    f"{use}={n}" for use, n in sorted(lower_composition.items())
                )
                row["noneLowerRoomComposition:" + composition] += 1
                row["noneButTouchesLowerBathroomByCardinalEdge"] += bool(
                    fringe & lower_baths
                )
            for q in bath.cells - hits:
                row["uncoveredOver:" + lower_use.get(q, "noSupportedNamedRoom")] += 1
            if paired is not None:
                own = bath.cells & paired.cells
                row["matchedEntrances"] += 1
                row["cellsOverMatchedSuiteBath"] += len(own)
                row["matchedBathNoneButTouchesItByCardinalEdge"] += not own and bool(
                    fringe & paired.cells
                )
                row["matchedBathExactFootprint"] += bath.cells == paired.cells
                row[
                    "matchedBathFull"
                    if own == bath.cells
                    else "matchedBathPartial"
                    if own
                    else "matchedBathNone"
                ] += 1


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--install", type=Path, required=True)
    cli.add_argument("--map", default="Muldraugh, KY")
    cli.add_argument(
        "--records",
        nargs="+",
        type=int,
        default=[17, 27],
        help="One-based lodging record numbers in header address order",
    )
    cli.add_argument("--catalogue", type=Path, required=True)
    cli.add_argument(
        "--plans",
        type=Path,
        required=True,
        help="Directory of SEED-X-Y-PROGRAM.tsv exports",
    )
    cli.add_argument("-o", "--output", type=Path, required=True)
    args = cli.parse_args()
    stats = defaultdict(lambda: defaultdict(lambda: defaultdict(Counter)))
    sites = Counter()

    def add(group, plates):
        sites[group] += 1
        for z in (0, 1):
            observe(stats, group, z, plates[z], plates[z + 1])

    specimens, coverage = installed(args.install, args.map, args.records)
    for group, plates in specimens.items():
        add(group, plates)
    addressed = set()
    catalogue = args.catalogue.read_bytes()
    with io.StringIO(catalogue.decode("utf-8-sig"), newline="") as stream:
        for row in csv.DictReader(stream):
            key = tuple(row[k] for k in ("seed", "entrance_x", "entrance_y"))
            if key in addressed:
                raise ValueError(f"Repeated hotel address {key}")
            addressed.add(key)
            filename = "-".join((*key, row["program"])) + ".tsv"
            plates = generated(args.plans / filename, row)
            add(row["program"], plates)
    programs = set(sites) - set(specimens)
    if not programs:
        raise ValueError("Empty generated catalogue")
    for program in programs:
        for transition, cohorts in stats[program].items():
            for cohort, tally in cohorts.items():
                stats["generatedAll"][transition][cohort].update(tally)
    sites["generatedAll"] = len(addressed)
    result = {
        "method": {
            "projection": "An upper bathroom is one room. Project every square to identical world XY one storey below, within the same building. Full / partial / none are mutually exclusive. Cell counts are also given. Missing tallies are zero.",
            "bathrooms": "All exact installed bathroom labels, including staff/shared rooms; all generated guest Bath and StaffBath labels. Installed bathroom support is verified on every square. Suite identity requires a one-door bathroom adjoining a two-door guest with a single hall threshold. The guest-side entrance XY joins levels; suite outline is the union of its sleeping and bathing areas.",
            "adjacency": "An unmatched vertical projection touches a lower bath by edge only when the upper footprint contains a cardinal neighbor of a lower bathroom but has no overlapping cells. Aligned-suite overlaps are measured separately against only the bath belonging to the lower hall entrance.",
            "coverage": "Reads the named catalogue addresses only. Hall-hotel exports identify private rooms by level and unit index and contain at most one StaffBath per floor. Lower space use combines guest labels and otherwise preserves each source's terminology. Survey covers grade to level one and level one to two.",
            "baseline": "For each actual upper bathroom, translate its fixed orientation and outline uniformly over every placement entirely on supported named upper-room cells. Sum each room's resulting full, partial and zero probabilities to obtain the expected number of rooms. This unconditioned reference placement ignores suites, door positions, other rooms and stair access.",
        },
        "sites": sites,
        "transitions": stats,
        "installedPackedCoverage": coverage,
        "catalogueSha256": hashlib.sha256(catalogue).hexdigest(),
    }
    args.output.write_text(
        json.dumps(result, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )


if __name__ == "__main__":
    main()
