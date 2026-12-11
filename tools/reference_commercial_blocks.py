"""Survey retail subtypes and surrounding grade footprints in packaged lot headers."""

import argparse
import json
from collections import defaultdict
from pathlib import Path
from statistics import quantiles

from building_inventory import CELL_TILES, read_buildings
from mixed_use_inventory import BEDROOM, FOOD, RETAIL

FUEL = {"gasstore", "zippeestore"}
GROCERY = {
    "grocery",
    "cornerstore",
    "conveniencestore",
    "generalstore",
    "ww_generalstore",
    "butcher",
    "butchery",
}
BULKY = {
    "furniturestore",
    "gardenstore",
    "toolstore",
    "ww_toolstore",
    "departmentstore",
    "housewarestore",
}


def quartiles(numbers):
    return quantiles(numbers, n=4, method="inclusive")


def measure(root):
    grid = defaultdict(list)
    shops = []
    for header in sorted(root.glob("*.lotheader")):
        if not (root / f"world_{header.stem}.lotpack").is_file():
            raise ValueError(f"Unpaired header {header.stem}")
        x, y = (int(i) * CELL_TILES for i in header.stem.split("_"))
        for rooms in read_buildings(header):
            grade = {
                name
                for name, z, rs, _ in rooms
                if z == 0 and rs and name != "emptyoutside"
            }
            if not grade:
                continue
            rects = [
                r for name, z, rs, _ in rooms if z == 0 and name in grade for r in rs
            ]
            pos = (
                x + (min(r[0] for r in rects) + max(r[0] + r[2] for r in rects)) / 2,
                y + (min(r[1] for r in rects) + max(r[1] + r[3] for r in rects)) / 2,
            )
            retail = grade & RETAIL
            sleeping = any(
                name in BEDROOM and z >= 0 and rs for name, z, rs, _ in rooms
            )
            flags = {
                "sleeping": sleeping,
                "retail": bool(retail),
                "food": bool(grade & FOOD),
                "office": bool(grade & {"office", "offices", "officebuilding"}),
                "stock_service": any(
                    n.endswith("storage")
                    or n in {"warehouse", "storageunit", "garage", "mechanic"}
                    for n in grade
                ),
                "nonretail_nonsleeping": not retail and not sleeping,
            }
            site = (pos, flags)
            grid[int(pos[0] // 100), int(pos[1] // 100)].append(site)
            if retail:
                # Prioritize fuel and bulky goods if a single building contains several sales rooms.
                subtype = (
                    "fuel"
                    if retail & FUEL
                    else "bulky"
                    if retail & BULKY
                    else "groceries"
                    if retail & GROCERY
                    else "specialty"
                )
                shops.append((site, subtype))
    grouped = defaultdict(list)
    for site, subtype in shops:
        (x, y), own = site
        near = []
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                for other in grid.get((int(x // 100) + dx, int(y // 100) + dy), ()):
                    (u, v), flags = other
                    squared = (x - u) ** 2 + (y - v) ** 2
                    if other is not site and squared <= 100**2:
                        near.append((flags, squared))
        for label in ("all", subtype, "mixed" if own["sleeping"] else "dedicated"):
            grouped[label].append((own, near))
    out = {}
    for label, sites in sorted(grouped.items()):
        entry = {
            "properties": len(sites),
            "with_bedrooms": sum(bool(own["sleeping"]) for own, _ in sites),
            "with_stock_service": sum(own["stock_service"] for own, _ in sites),
        }
        for key in sites[0][0]:
            entry[key + "_neighbors_100_q1_q2_q3"] = quartiles(
                [sum(flags[key] for flags, _ in near) for _, near in sites]
            )
        for r in (35, 70):
            entry["sleeping_neighbors_" + str(r) + "_q1_q2_q3"] = quartiles(
                [
                    sum(flags["sleeping"] and d <= r * r for flags, d in near)
                    for _, near in sites
                ]
            )
        out[label] = entry
    return out


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    print(json.dumps(measure(parser.parse_args().map_directory), indent=2))
