"""Summarize 100-tile neighborhoods of mapped buildings without exporting geometry."""

import argparse
import json
from collections import defaultdict
from pathlib import Path
from statistics import median

from building_inventory import CELL_TILES, read_buildings
from mixed_use_inventory import BEDROOM, RETAIL

RADIUS = 100
LABELS = {
    "retail": RETAIL,
    "industry": {"factory", "warehouse", "metalshop", "mechanic"},
    "civic": {"library", "universitylibrary", "bank", "theatre", "hospitalroom", "hospitalhallway", "hospitalstorage"},
}


def measure(root):
    bins = defaultdict(list)
    grade_properties = 0
    for header in sorted(root.glob("*.lotheader")):
        if not (root / f"world_{header.stem}.lotpack").is_file():
            raise ValueError(f"Unpaired header {header.stem}")
        cx, cy = (int(v) * CELL_TILES for v in header.stem.split("_"))
        for rooms in read_buildings(header):
            grade = [(n, rs) for n, z, rs, _ in rooms if z == 0 and n != "emptyoutside" and rs]
            if not grade:
                continue
            grade_properties += 1
            rects = [r for _, rs in grade for r in rs]
            x = cx + (min(r[0] for r in rects) + max(r[0] + r[2] for r in rects)) / 2
            y = cy + (min(r[1] for r in rects) + max(r[1] + r[3] for r in rects)) / 2
            names = {n for n, _ in grade}
            uses = {label for label, match in LABELS.items() if names & match}
            if any(n in BEDROOM and z >= 0 and rs for n, z, rs, _ in rooms):
                uses.add("residential")
            if uses:
                bins[int(x // RADIUS), int(y // RADIUS)].append((x, y, uses))
    counts = defaultdict(lambda: defaultdict(list))
    shares = defaultdict(int)
    for (bx, by), group in bins.items():
        nearby = [site for dx in (-1, 0, 1) for dy in (-1, 0, 1)
                  for site in bins.get((bx + dx, by + dy), ())]
        for site in group:
            x, y, uses = site
            other = [candidate[2] for candidate in nearby if candidate is not site
                     and (x - candidate[0])**2 + (y - candidate[1])**2 <= RADIUS**2]
            for use in uses:
                shares[use] += "residential" in uses
                for label in (*LABELS, "residential"):
                    counts[use][label].append(sum(label in tags for tags in other))
    if not all(use in counts for use in (*LABELS, "residential")):
        raise ValueError("Incomplete map or missing use labels")
    return {
        "radius_tiles": RADIUS,
        "grade_properties": grade_properties,
        "with_sleeping_rooms_on_property": dict(sorted(shares.items())),
        "method": "Other distinct buildings within Euclidean radius of grade bounding-box center. Overlapping uses. Sleeping rooms above or on grade. Selected civic room labels only.",
        "districts": {
            use: {label: {"sites": len(ns), "median": median(ns),
                          "with_neighbor": sum(n > 0 for n in ns)}
                  for label, ns in sorted(neighbors.items())}
            for use, neighbors in sorted(counts.items())
        },
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    args = parser.parse_args()
    print(json.dumps(measure(args.map_directory), indent=2))
