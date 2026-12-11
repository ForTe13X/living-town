"""Compare compiled room-area semantics with occupied indoor cells in packed map headers."""

import argparse
import csv
import json
from collections import Counter, defaultdict
from pathlib import Path
from statistics import median, quantiles

from building_inventory import area, read_buildings, row_mask


def aspect_summary(values):
    p90 = (
        quantiles(values, n=10, method="inclusive")[8] if len(values) > 1 else values[0]
    )
    return {
        "count": len(values),
        "median": round(median(values), 3),
        "p90": round(p90, 3),
        "over_3_to_1": sum(v > 3 for v in values),
    }


def generated_zones(path):
    """Use the actual connected room components reported by the Rust floor topology."""
    sizes, aspects = defaultdict(list), defaultdict(list)
    with path.open(encoding="utf-8-sig", newline="") as source:
        for row in csv.DictReader(source):
            w, d, tiles = (int(row[k]) for k in ("width", "depth", "tiles"))
            if min(w, d, tiles) <= 0 or tiles > w * d:
                raise ValueError(
                    f"Invalid room bounds at {row['entry_x']}, {row['entry_y']}"
                )
            role = row["zone"]
            sizes[role].append(tiles)
            aspects[role].append(max(w, d) / min(w, d))
    if not sizes:
        raise ValueError(f"No generated room components in {path}")
    return {
        role: {
            "median_area": median(values),
            "max_area": max(values),
            "aspect": aspect_summary(aspects[role]),
        }
        for role, values in sorted(sizes.items())
    }


def audit(root):
    counts = Counter()
    by_label = defaultdict(list)
    aspects = defaultdict(list)
    overlaps = Counter()
    headers = sorted(root.glob("*.lotheader"))
    if not headers:
        raise ValueError(f"No packed room headers in {root}")
    for header in headers:
        for building in read_buildings(header):
            for name, _, rectangles, _ in building:
                if name == "emptyoutside" or not rectangles:
                    continue
                rectangle_sum = sum(w * h for _, _, w, h in rectangles)
                occupied = area(row_mask(rectangles))
                if occupied > rectangle_sum:
                    raise ValueError("Occupied cells exceed rectangle sum")
                by_label[name].append(rectangle_sum)
                width = max(x + w for x, _, w, _ in rectangles) - min(
                    x for x, _, _, _ in rectangles
                )
                depth = max(y + h for _, y, _, h in rectangles) - min(
                    y for _, y, _, _ in rectangles
                )
                if min(width, depth) > 0:
                    aspects[name].append(max(width, depth) / min(width, depth))
                counts["rooms"] += 1
                counts["multi_rectangle_rooms"] += len(rectangles) > 1
                counts["excess_tiles"] += rectangle_sum - occupied
                if rectangle_sum != occupied:
                    counts["overlapping_rooms"] += 1
                    overlaps[name] += 1
    return {
        "headers": len(headers),
        "rooms": counts["rooms"],
        "multi_rectangle_rooms": counts["multi_rectangle_rooms"],
        "rooms_with_overlap": counts["overlapping_rooms"],
        "sum_excess_over_occupied_tiles": counts["excess_tiles"],
        "overlaps_by_room_label": dict(overlaps),
        "bounding_aspect_by_label": {
            name: aspect_summary(values) for name, values in sorted(aspects.items())
        },
        "room_size_by_label": {
            name: {"count": len(values), "median": median(values), "max": max(values)}
            for name, values in sorted(by_label.items())
        },
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    parser.add_argument(
        "--generated-rooms",
        type=Path,
        action="append",
        default=[],
        help="Compare a --dense --room-areas CSV; repeat for additional samples",
    )
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    report = audit(args.map_directory)
    if args.generated_rooms:
        if len({p.name for p in args.generated_rooms}) != len(args.generated_rooms):
            parser.error("Each generated room sample must have a distinct filename")
        report["generated_room_components"] = {
            p.name: generated_zones(p) for p in args.generated_rooms
        }
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
