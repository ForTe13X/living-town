"""Count installed clinical fixture tiles and optionally walk beside a bed in the native game."""

import argparse
import json
import sys
import uuid
from collections import Counter, defaultdict
from pathlib import Path
from statistics import median

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from building_inventory import CELL_TILES, read_buildings
from mixed_use_inventory import legacy_resolver, load_tile_properties, selected_stacks
from run_hall_lodging import capture, finish, setup
from observe_public_venues import compare_walk

LABELS = {"hospitalroom", "medclinic", "clinic", "medical", "medicaloffice"}
BED_GROUPS = {"Hospital Bed", "Large Medical Bed", "Stretcher Bed"}


def measure(installation, curtains=False, bed_count=None, storey=None):
    root = installation / "media/maps/Muldraugh, KY"
    rooms = []
    for path in sorted(root.glob("*.lotheader")):
        ox, oy = (int(x) * CELL_TILES for x in path.stem.split("_"))
        for building in read_buildings(path):
            for label, level, rects, _ in building:
                if label in LABELS and rects:
                    cells = {
                        (ox + x + i, oy + y + j, level)
                        for x, y, w, h in rects
                        for i in range(w)
                        for j in range(h)
                    }
                    rooms.append((label, cells))
    if not rooms:
        raise ValueError("No labelled clinical rooms in the installed map")
    stacks = dict(
        selected_stacks(root, set.union(*(pts for _, pts in rooms)), Counter())
    )
    resolve = legacy_resolver(
        installation / "projectzomboid.jar",
        str(installation / "jre64/bin/java.exe"),
        "javac",
    )
    aliases = resolve({s for tiles in stacks.values() for s in tiles})
    definitions = load_tile_properties(installation / "media/tile_definitions")
    coverage = Counter(unresolved_sprite_entries=0, sampled_stacks=len(stacks))
    # IsoObject.getSpriteGridObjects traverses an oriented grid from the
    # owning sprite's offset. Match the full declared footprint before counting.
    definitions_by_sprite = {}
    offsets_by_grid = defaultdict(set)
    for sprite, props in definitions.items():
        name = b" ".join(
            (props.get(b"GroupName", b""), props.get(b"CustomName", b""))
        ).decode()
        if name in BED_GROUPS:
            offset = tuple(map(int, props[b"SpriteGridPos"].split(b",")))
            grid = (name, sprite.rsplit(b"_", 1)[0], props[b"Facing"])
            offsets_by_grid[grid].add(offset)
            definitions_by_sprite[sprite] = grid, offset
    parts = defaultdict(list)
    fixtures = {}
    for point, stack in stacks.items():
        groups = set()
        for tile in stack:
            resolved = aliases.get(tile, tile)
            if not resolved:
                continue
            props = definitions.get(resolved)
            if props is None:
                coverage["unresolved_sprite_entries"] += 1
                continue
            if resolved in definitions_by_sprite:
                grid, offset = definitions_by_sprite[resolved]
                absolute = (point[0] - offset[0], point[1] - offset[1], point[2])
                parts[point].append((grid, absolute, offset))
            group = props.get(b"GroupName", b"").decode()
            custom = props.get(b"CustomName", b"").decode()
            name = " ".join(filter(None, (group, custom)))
            if (
                name in BED_GROUPS
                or group in {"Medical", "Wide Medical", "Blue Hospital"}
                or custom == "Medical Stool"
            ):
                groups.add(
                    "Blue Hospital Curtain" if group == "Blue Hospital" else name
                )
        if groups:
            fixtures[point] = groups

    result, candidates = {}, []
    for label in sorted(LABELS):
        selected = [pts for kind, pts in rooms if kind == label]
        if not selected:
            continue
        target_area = median(map(len, selected))
        occupied, present = Counter(), Counter()
        complete, incomplete, bed_counts = Counter(), Counter(), Counter()
        areas_by_beds = defaultdict(list)
        screened_by_beds = Counter()
        for points in selected:
            counts = Counter(g for p in points for g in fixtures.get(p, ()))
            assemblies = defaultdict(set)
            for point in points:
                for grid, anchor, offset in parts.get(point, ()):
                    assemblies[grid, anchor].add(offset)
            total = 0
            for (grid, _), offsets in assemblies.items():
                if offsets == offsets_by_grid[grid]:
                    complete[grid[0]] += 1
                    total += 1
                else:
                    incomplete[grid[0]] += 1
            bed_counts[total] += 1
            areas_by_beds[total].append(len(points))
            if counts["Blue Hospital Curtain"]:
                screened_by_beds[total] += 1
            present.update(counts.keys())
            occupied.update(counts)
            beds = {p for p in points if BED_GROUPS.intersection(fixtures.get(p, ()))}
            if label != "hospitalroom" or not beds:
                continue
            if bed_count is not None and bed_count != total:
                continue
            if storey is not None and next(iter(points))[2] != storey:
                continue
            if curtains and not counts["Blue Hospital Curtain"]:
                continue
            clear = {
                p
                for p in points
                if len(stacks.get(p, ())) == 1 and b"floor" in stacks[p][0].lower()
            }
            for a in sorted(clear):
                x, y, z = a
                adjacent = sorted(
                    beds.intersection(
                        ((x - 1, y, z), (x + 1, y, z), (x, y - 1, z), (x, y + 1, z))
                    )
                )
                if not adjacent:
                    continue
                for b in ((x - 1, y, z), (x + 1, y, z), (x, y - 1, z), (x, y + 1, z)):
                    if b in clear:
                        candidates.append(
                            (
                                (
                                    -z,
                                    abs(len(points) - target_area),
                                    -len(counts),
                                    a,
                                    b,
                                ),
                                (b, a, adjacent[0]),
                                (total, len(points), counts["Blue Hospital Curtain"]),
                            )
                        )
        result[label] = {
            "room_records": len(selected),
            "median_area_tiles": target_area,
            "complete_bed_grids": dict(sorted(complete.items())),
            "incomplete_in_room_bed_grids": dict(sorted(incomplete.items())),
            "area_by_complete_beds": {
                beds: {"min": min(areas), "median": median(areas), "max": max(areas)}
                for beds, areas in sorted(areas_by_beds.items())
            },
            "curtained_rooms_by_complete_beds": dict(sorted(screened_by_beds.items())),
            "room_count_by_complete_beds": dict(sorted(bed_counts.items())),
            "rooms_containing_group": dict(sorted(present.items())),
            "room_tile_occurrences_by_group": dict(sorted(occupied.items())),
        }
    if not candidates:
        raise ValueError(
            "No verified clear bedside walk in the extracted room geometry"
        )
    _, pair, (total, area, screens) = min(candidates)
    report = {"rooms": result, "coverage": dict(coverage)}
    if bed_count is not None:
        report["selected_ward"] = {
            "complete_beds": total,
            "room_squares": area,
            "curtain_squares": screens,
            "aisle": pair[0],
            "bedside": pair[1],
            "bed": pair[2],
        }
    return report, pair


def visit(installation, project, settings, pair, bed_count=None, runner=None):
    prefix = "clinical47-" if bed_count is None else f"ward-{bed_count}bed-"
    name = prefix + uuid.uuid4().hex[:8]
    run = project / "local/reference/runs" / name
    cache = project / "local/reference/clinical47-caches" / name
    options = dict(
        line.split("=", 1)
        for line in settings.read_text(encoding="utf-8-sig").splitlines()
        if "=" in line
    )
    terms = options.get("termsOfServiceVersion", "")
    if not terms.isdecimal() or int(terms) < 1:
        raise ValueError("The native profile must already have completed first launch")
    stages = [
        {
            "name": label,
            "at": p,
            "room": "hospitalroom",
            "shot": label,
            "support": True,
            "observe": True,
            "look": pair[2][:2],
            "settleTicks": 290,
            "light": {"aisle": pair[0], "bedside": pair[1]},
            "lightNames": ["aisle", "bedside"],
        }
        for label, p in zip(("01-aisle", "02-bedside"), pair[:2])
    ]
    run.mkdir(parents=True)
    cache.mkdir(parents=True)
    setup(run, cache, "Muldraugh, KY", stages, terms)
    capture(run, cache, project, installation, stages, 120)
    finish(run, cache, stages, "hospitalroom")
    if runner is not None:
        compare_walk(run, stages, "hospitalroom", runner)
    return run


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("installation", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--project", type=Path, default=Path.cwd())
    parser.add_argument(
        "--curtains",
        action="store_true",
        help="Walk in a ward with mapped curtain sections",
    )
    parser.add_argument(
        "--settings",
        type=Path,
        help="Capture a native bedside walk using a previously accepted profile",
    )
    parser.add_argument(
        "--beds",
        type=int,
        help="Select a native ward by its count of complete bed assemblies",
    )
    parser.add_argument(
        "--storey", type=int, help="Limit the native visit to this signed floor level"
    )
    parser.add_argument(
        "--runner",
        type=Path,
        help="Check the live ward samples with the Rust diff_runner",
    )
    args = parser.parse_args()
    if args.runner and (not args.settings or not args.runner.is_file()):
        parser.error(
            "--runner requires --settings and an existing diff_runner executable"
        )
    if args.beds is not None and args.beds < 1:
        parser.error("--beds must be positive")
    installation = args.installation.resolve()
    result, pair = measure(installation, args.curtains, args.beds, args.storey)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + "\n")
    if args.settings:
        print(
            visit(
                installation,
                args.project.resolve(),
                args.settings,
                pair,
                args.beds,
                args.runner.resolve() if args.runner else None,
            )
        )
