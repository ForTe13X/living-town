"""Count nearby separate sleeping buildings and stock rooms of mapped grade shops."""

import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path
from statistics import median

from building_inventory import CELL_TILES, read_buildings
from mixed_use_inventory import BEDROOM, RETAIL, STOCK

RADIUS = 100


def measure(root):
    shops = []
    homes = defaultdict(list)
    other = []
    for header in sorted(root.glob("*.lotheader")):
        cx, cy = (int(x) * CELL_TILES for x in header.stem.split("_"))
        if not (root / f"world_{header.stem}.lotpack").is_file():
            raise ValueError(f"Unpaired header {header.stem}")
        for i, rooms in enumerate(read_buildings(header)):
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
            key = (header.stem, i)
            if any(name in BEDROOM and z >= 0 and rs for name, z, rs, _ in rooms):
                homes[int(x // RADIUS), int(y // RADIUS)].append((key, x, y))
            labels = {n for n, _ in grade}
            if labels & RETAIL:
                shops.append((key, x, y, labels))
            elif labels & {"factory", "warehouse", "metalshop", "mechanic"}:
                other.append((key, x, y, labels))

    def stats(sites):
        counts = []
        support = Counter()
        for key, x, y, labels in sites:
            bx, by = int(x // RADIUS), int(y // RADIUS)
            counts.append(
                sum(
                    h != key and (hx - x) ** 2 + (hy - y) ** 2 <= RADIUS**2
                    for dx in (-1, 0, 1)
                    for dy in (-1, 0, 1)
                    for h, hx, hy in homes.get((bx + dx, by + dy), ())
                )
            )
            support["stock_room"] += bool(labels & STOCK)
            support["bathroom"] += "bathroom" in labels
        return {
            "sites": len(counts),
            "one_or_more_nearby_homes": sum(n >= 1 for n in counts),
            "four_or_more_nearby_homes": sum(n >= 4 for n in counts),
            "median_nearby_homes": median(counts) if counts else None,
            "grade_support": dict(sorted(support.items())),
        }

    if not shops or not homes:
        raise ValueError("Missing occupied map data")
    return {
        "radius_m": RADIUS,
        "residential_buildings": sum(map(len, homes.values())),
        "retail": stats(shops),
        "industrial_comparison": stats(other),
        "grocery": stats(
            [
                s
                for s in shops
                if s[3] & {"grocery", "conveniencestore", "cornerstore", "generalstore"}
            ]
        ),
        "method": "Distance between world-translated grade bounding-box centres. Count distinct other buildings with named sleeping rooms on or above grade. Overlapping room labels may give one property several uses. No statutory zoning or walkability inferred.",
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.write_text(
        json.dumps(measure(args.map_directory), indent=2) + "\n", encoding="utf8"
    )
