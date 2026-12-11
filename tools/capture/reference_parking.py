# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely>=2,<3", "pillow>=10"]
# ///
"""Measure shipped grade parking zones, nearby building uses and a native parking aisle."""

import argparse
import json
import math
import re
import sys
import uuid
from collections import Counter, defaultdict
from pathlib import Path
from statistics import median

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from building_inventory import CELL_TILES, read_buildings
from mixed_use_inventory import BEDROOM, RETAIL
from run_hall_lodging import setup, capture, finish

ZONE = re.compile(
    r'name = "([^"]*)", type = "ParkingStall", x = (-?\d+), y = (-?\d+), z = (-?\d+), width = (\d+), height = (\d+)'
)
USES = {
    "bank": {"bank"},
    "cinema": {"theatre"},
    "hospital": {
        "hospitalroom",
        "hospitalroommale",
        "hospitalroomfemale",
        "hospitalstorage",
        "medicalstorage",
        "hospitalward",
    },
    "lodging": {"motelroom", "hotelroom"},
    "industry": {"warehouse", "factory", "metalshop", "mechanic"},
    "grocery": {"grocery", "conveniencestore", "generalstore", "cornerstore"},
    "retail": RETAIL,
    "residential": BEDROOM,
}


def run(mapdir):
    zones = []
    indexed = defaultdict(list)
    labels = Counter()
    sizes = Counter()
    for line in (mapdir / "objects.lua").read_text(encoding="utf8").splitlines():
        m = ZONE.search(line)
        if not m:
            continue
        label, x, y, z, w, h = m.groups()
        if int(z) != 0:
            continue
        x, y, w, h = map(int, (x, y, w, h))
        labels[label] += 1
        if not label:
            sizes[f"{w}x{h}"] += 1
        if "trafficjam" in label:
            continue
        slot = (label, x, y, w, h)
        zones.append(slot)
        indexed[int((x + w / 2) // 64), int((y + h / 2) // 64)].append(slot)
    counts = defaultdict(list)
    candidates = defaultdict(list)
    for header in sorted(mapdir.glob("*.lotheader")):
        cx, cy = (int(s) * CELL_TILES for s in header.stem.split("_"))
        for rooms in read_buildings(header):
            grade = [
                (n, rs)
                for n, z, rs, _ in rooms
                if z == 0 and n != "emptyoutside" and rs
            ]
            if not grade:
                continue
            rects = [r for _, rs in grade for r in rs]
            x = cx + (min(r[0] for r in rects) + max(r[0] + r[2] for r in rects)) / 2
            y = cy + (min(r[1] for r in rects) + max(r[1] + r[3] for r in rects)) / 2
            bx, by = int(x // 64), int(y // 64)
            close = [
                s
                for dx in (-1, 0, 1)
                for dy in (-1, 0, 1)
                for s in indexed[bx + dx, by + dy]
                if (s[1] + s[3] / 2 - x) ** 2 + (s[2] + s[4] / 2 - y) ** 2 <= 48**2
            ]
            names = {n for n, _ in grade}
            for use, types in USES.items():
                if not names & types:
                    continue
                counts[use].append(len(close))
                rows = [
                    s
                    for s in close
                    if not s[0]
                    and (s[3] == 5 and s[4] >= 15 or s[4] == 5 and s[3] >= 15)
                ]
                if rows:
                    candidates[use].append((len(close), x, y, rows))
    stats = {
        k: {
            "buildings": len(v),
            "with_zones": sum(n > 0 for n in v),
            "median": median(v),
            "p90": sorted(v)[math.ceil(0.9 * len(v)) - 1],
        }
        for k, v in counts.items()
    }
    return {
        "grade_rectangles": sum(labels.values()),
        "zone_labels": labels,
        "untyped_rectangles": labels[""],
        "untyped_3x5_or_5x3": sizes["3x5"] + sizes["5x3"],
        "untyped_sizes": dict(sizes.most_common(10)),
        "nearby_zone_rectangles_48m": stats,
        "method": "Property and zone rectangle centres; untyped or named non-traffic rectangles within 48 squares; a rectangle can contain several stalls. Mixed properties can occur in more than one family. Presence does not imply every stall has a car.",
    }, candidates


def shoot(mapdir, candidates, use, project, settings):
    # Select a bank of perpendicular stalls. Stand in the driving aisle between
    # parallel rows when available, clear of the painted five-metre envelope.
    options = []
    for count, x, y, rows in candidates[use]:
        for _, ax, ay, w, h in rows:
            for _, bx, by, v, t in rows:
                if (
                    w == v == 5
                    and 7 <= bx - ax <= 15
                    and min(ay + h, by + t) - max(ay, by) >= 9
                ):
                    at = (
                        (ax + 5 + bx) // 2,
                        (max(ay, by) + min(ay + h, by + t)) // 2,
                        0,
                    )
                    last = min(min(ay + h, by + t) - 2, at[1] + 8)
                    options.append((abs(count - 16), at, (at[0], last, 0)))
                if (
                    h == t == 5
                    and 7 <= by - ay <= 15
                    and min(ax + w, bx + v) - max(ax, bx) >= 9
                ):
                    at = (
                        (max(ax, bx) + min(ax + w, bx + v)) // 2,
                        (ay + 5 + by) // 2,
                        0,
                    )
                    last = min(min(ax + w, bx + v) - 2, at[0] + 8)
                    options.append((abs(count - 16), at, (last, at[1], 0)))
    _, a, b = min(options)
    name = f"parking45-{use}-{uuid.uuid4().hex[:8]}"
    folder = project / "local/reference/runs" / name
    folder.mkdir(parents=True)
    cache = project / "local/reference/parking45-caches" / name
    cache.mkdir(parents=True)
    terms = dict(
        s.split("=", 1)
        for s in settings.read_text(encoding="utf-8-sig").splitlines()
        if "=" in s
    )["termsOfServiceVersion"]
    stages = [
        {"name": label, "at": p, "room": "outdoor", "shot": label, "vehicles": True}
        for label, p in [("01-parking", a), ("02-aisle", b)]
    ]
    setup(folder, cache, mapdir.name, stages, terms)
    capture(folder, cache, project, mapdir.parents[2], stages, 120)
    finish(folder, cache, stages, use)
    lines = (
        (folder / "stdout.log")
        .read_text(encoding="utf8", errors="replace")
        .splitlines()
    )
    if sum("PARKING45 SURVEY\t" in line for line in lines) != len(stages):
        raise RuntimeError(f"Vehicle survey incomplete at {folder}")
    sightings = [
        l.split("PARKING45 CAR\t", 1)[1].split("\t")
        for l in lines
        if "PARKING45 CAR\t" in l
    ]
    (folder / "cars.json").write_text(json.dumps(sightings, indent=2), encoding="utf8")
    print(folder, len(sightings), "vehicle observations", flush=True)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("installation", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--visit", choices=list(USES))
    cli.add_argument("--settings", type=Path)
    cli.add_argument("--project", type=Path, default=Path.cwd())
    args = cli.parse_args()
    mapdir = args.installation.resolve() / "media/maps/Muldraugh, KY"
    data, sites = run(mapdir)
    args.output.parent.mkdir(exist_ok=True, parents=True)
    args.output.write_text(json.dumps(data, indent=2) + "\n", encoding="utf8")
    if args.visit:
        shoot(mapdir, sites, args.visit, args.project.resolve(), args.settings)
