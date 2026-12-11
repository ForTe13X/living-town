"""Measure and optionally plot two Chicago windows from Cook County TIGER roads."""

import argparse
import json
import math
from pathlib import Path
from statistics import median
from struct import unpack_from
from zipfile import ZipFile


ROAD_TYPES = {"S1100", "S1200", "S1400"}
WINDOWS = {
    "West Ridge residential grid": (-87.702, 41.998, -87.687, 42.011),
    "Milwaukee Avenue and the adjacent grid": (-87.697, 41.900, -87.671, 41.922),
}


def road_classes(data):
    rows, header_size, row_size = unpack_from("<IHH", data, 4)
    offset = 1
    for start in range(32, header_size - 1, 32):
        name = data[start:start + 11].split(b"\0", 1)[0]
        width = data[start + 16]
        if name == b"MTFCC":
            return [
                data[pos + offset:pos + offset + width].decode("ascii").strip()
                if data[pos] != ord("*") else ""
                for pos in range(header_size, header_size + rows * row_size, row_size)
            ]
        offset += width
    raise ValueError("The roads table has no MTFCC feature class")


def read_roads(archive):
    with ZipFile(archive) as data:
        shape, = [name for name in data.namelist() if name.endswith(".shp")]
        classes = road_classes(data.read(shape.removesuffix(".shp") + ".dbf"))
        roads = data.read(shape)

    pos = 100
    for road_type in classes:
        _, words = unpack_from(">II", roads, pos)
        body = pos + 8
        pos = body + words * 2
        if road_type not in ROAD_TYPES:
            continue
        kind = unpack_from("<I", roads, body)[0]
        if kind == 0:
            continue
        if kind != 3:
            raise ValueError(f"Expected a 2D PolyLine record, received type {kind}")
        bounds = unpack_from("<4d", roads, body + 4)
        if not any(overlaps(bounds, extent) for extent in WINDOWS.values()):
            continue
        parts, points = unpack_from("<II", roads, body + 36)
        starts = (*unpack_from(f"<{parts}I", roads, body + 44), points)
        coords = [unpack_from("<2d", roads, body + 44 + 4 * parts + i * 16) for i in range(points)]
        yield road_type, [coords[start:end] for start, end in zip(starts, starts[1:])]


def overlaps(a, b):
    return a[0] <= b[2] and b[0] <= a[2] and a[1] <= b[3] and b[1] <= a[3]


def clip_segment(a, b, bounds):
    """Clip an input chord to the longitude/latitude extent."""
    left, bottom, right, top = bounds
    x, y = a
    dx, dy = b[0] - x, b[1] - y
    enter, leave = 0.0, 1.0
    for p, q in ((-dx, x - left), (dx, right - x), (-dy, y - bottom), (dy, top - y)):
        if p < 0:
            enter = max(enter, q / p)
        elif p > 0:
            leave = min(leave, q / p)
        elif q < 0:
            return None
        if enter >= leave:
            return None
    return (x + enter * dx, y + enter * dy), (x + leave * dx, y + leave * dy)


def local_metres(bounds):
    left, bottom, _, top = bounds
    latitude = math.radians((bottom + top) / 2)
    radius = 6_371_008.8
    return lambda p: (
        math.radians(p[0] - left) * radius * math.cos(latitude),
        math.radians(p[1] - bottom) * radius,
    )


def measure(roads, bounds):
    project = local_metres(bounds)
    chords, lengths = [], []
    axial = total = 0.0
    for kind, paths in roads:
        segment_length = 0.0
        for path in paths:
            for a, b in zip(path, path[1:]):
                visible = clip_segment(a, b, bounds)
                if visible is None:
                    continue
                c, d = map(project, visible)
                dx, dy = d[0] - c[0], d[1] - c[1]
                distance = math.hypot(dx, dy)
                segment_length += distance
                angle = math.degrees(math.atan2(dy, dx))
                if abs((angle + 45) % 90 - 45) <= 12:
                    axial += distance
                chords.append((kind, c, d))
        if segment_length:
            total += segment_length
            lengths.append(segment_length)
    width, height = project(bounds[2:])
    stats = {
        "bbox_wgs84": bounds,
        "street_records_intersecting": len(lengths),
        "street_km": round(total / 1000, 2),
        "cardinal_length_percent_within_12_degrees": round(100 * axial / total, 1),
        "median_clipped_street_record_metres": round(median(lengths), 1),
        "street_km_per_km2": round(total * 1000 / (width * height), 1),
    }
    return stats, (width, height), chords


def plot(results, target):
    import matplotlib.pyplot as plt
    from matplotlib.collections import LineCollection

    fig, axes = plt.subplots(1, len(results), figsize=(12, 6))
    fig.subplots_adjust(left=0.035, right=0.965, bottom=0.15, top=0.86, wspace=0.13)
    fig.suptitle("Two Illinois street patterns · Chicago", fontsize=16)
    for ax, (name, (stats, (width, height), chords)) in zip(axes, results.items(), strict=True):
        for classes, tone, width_pt in [({"S1400"}, "#647486", 0.48), ({"S1100", "S1200"}, "#b06c40", 1.15)]:
            lines = [(a, b) for road_type, a, b in chords if road_type in classes]
            ax.add_collection(LineCollection(lines, colors=tone, linewidths=width_pt))
        ax.set_title(name)
        ax.set(xlim=(0, width), ylim=(0, height), aspect="equal", xticks=[], yticks=[])
        share = stats["cardinal_length_percent_within_12_degrees"]
        ax.set_xlabel(f"{stats['street_km']} km of classified roads · {share}% within 12° of cardinal axes", fontsize=9)
        ax.plot([0.06 * width, 0.06 * width + 200], [0.055 * height] * 2, color="#1b242c", linewidth=1.8)
        ax.text(0.06 * width, 0.07 * height, "200 m", fontsize=8)
    fig.text(0.035, 0.035, "Source: U.S. Census Bureau, 2024 TIGER/Line Roads, Cook County · north up", fontsize=8)
    fig.savefig(target, dpi=180)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path, help="Cook County 2024 TIGER/Line roads ZIP")
    parser.add_argument("--plot", type=Path, help="write a side-by-side PNG using matplotlib")
    args = parser.parse_args()
    roads = list(read_roads(args.archive))
    results = {name: measure(roads, bounds) for name, bounds in WINDOWS.items()}
    print(json.dumps({name: value[0] for name, value in results.items()}, indent=2))
    if args.plot:
        plot(results, args.plot)


if __name__ == "__main__":
    main()
