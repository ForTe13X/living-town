"""Draw six realized v36 upstairs plans from shop_floor_plan and shop_gallery_pairs exports.

Usage: python tools/draw_shop_gallery_variants.py local/evidence/shop-gallery-v36 figure.png
The directory contains six-plans-<seed>.csv and matching verified-<seed>.csv files.
Only the PNG is written. All geometry checks use the actual exported cells.
"""

import argparse
import csv
import struct
from collections import deque
from dataclasses import dataclass
from itertools import product
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import numpy as np
from draw_shop_floor_plans import connected, read_floors
from matplotlib import pyplot as plt
from matplotlib.colors import to_rgb
from matplotlib.lines import Line2D
from matplotlib.patches import Rectangle

PAPER, INK, WALL = "#fcfbf7", "#26343b", "#49575b"
DOOR, STAIR = "#f5bc62", "#17675c"
COLORS = {
    "Rest": "#d8d4e9",
    "Bath": "#b4d6e3",
    "Kitchen": "#ecd2ab",
    "Living": "#eee9dc",
    "Circulation": "#a9d6c8",
    "Opening": "#d5e6de",
    "Door": "#fff3d9",
    "Wall": WALL,
}
INDOOR = {"Wall", "Door", "Opening", "Circulation", "Storage", "Retail"}
GRADE_RECT = frozenset(product(range(19), range(16)))


@dataclass
class Plan:
    floor: dict
    foot: tuple
    landing: tuple
    doors: list
    areas: list
    gallery: int
    upper_signature: str
    internal_partitions: frozenset


def digest(cells):
    """Match FloorPlan::canonical_cells and the survey's FNV-1a for cell-only floors."""
    variants = []
    for swap, sx, sy in product((False, True), (1, -1), (1, -1)):
        oriented = [
            (sx * (y if swap else x), sy * (x if swap else y), role)
            for (x, y), role in cells.items()
        ]
        xmin = min(x for x, _, _ in oriented)
        ymin = min(y for _, y, _ in oriented)
        variants.append(sorted((x - xmin, y - ymin, role) for x, y, role in oriented))
    value = 0xCBF29CE484222325
    for x, y, role in min(variants):
        for byte in struct.pack("<IIB", x, y, role):
            value = (value ^ byte) * 0x100000001B3 & 0xFFFFFFFFFFFFFFFF
    return f"{value:016x}"


def marked(floor, tag):
    (point,) = [p for p, row in floor.items() if tag in row["marks"]]
    return point


def distance(cells, start):
    seen = {start: 0}
    queue = deque([start])
    while queue:
        x, y = p = queue.popleft()
        for q in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)):
            if q in cells and q not in seen:
                seen[q] = seen[p] + 1
                queue.append(q)
    return seen


def inspect(site, floors, proof):
    grade = {
        (x, y): r for (x, y, z), r in floors.items() if z == 0 and r["kind"] in INDOOR
    }
    upper = {(x, y): r for (x, y, z), r in floors.items() if z == 1}
    facing = int(next(iter(grade.values()))["facing"])
    landing = marked(upper, "upper")
    xmin = min(x * facing for x, _ in grade)
    xmax = max(x * facing for x, _ in grade)
    stair_on_right = landing[0] * facing > (xmin + xmax) / 2

    def orient(p):
        x, y = p
        along = xmax - x * facing if stair_on_right else x * facing - xmin
        return along, (y - site[2]) * facing

    mask = {orient(p): 0 for p in grade}
    floor = {orient(p): r for p, r in upper.items()}
    roles = {"Wall": 1, "Door": 2, "Opening": 3}
    shape = digest({p: roles.get(r["kind"], 0) for p, r in floor.items()})
    if mask.keys() != GRADE_RECT or digest(mask) != proof["grade_mask"]:
        raise ValueError(
            f"Grade mask differs from the shared 19 × 16 m rectangle at {site}"
        )
    if shape != proof["upper_signature"] or not set(floor) <= GRADE_RECT:
        raise ValueError(
            f"Exported first floor disagrees with its paired survey at {site}"
        )

    doors = [marked(floor, tag) for tag in ("private", "private2")]
    landing = orient(landing)
    foot = orient(marked(grade, "lower"))
    public = {p for p, r in floor.items() if r["kind"] == "Circulation"}
    private = {
        p
        for p, r in floor.items()
        if r["kind"] in {"Living", "Rest", "Bath", "Kitchen", "Door"}
    }
    homes = [set(distance(private, door)) for door in doors]
    if homes[0] & homes[1] or homes[0] | homes[1] != private:
        raise ValueError(f"Private entrances fail to isolate the two flats at {site}")
    areas = [len(home) for home in homes]
    bedrooms = [
        len(list(connected({p for p in home if floor[p]["kind"] == "Rest"})))
        for home in homes
    ]
    if bedrooms != [
        int(proof[k]) for k in ("bedrooms_a", "bedrooms_b")
    ] or bedrooms != [1, 1]:
        raise ValueError(f"Expected one separate bedroom in each flat at {site}")
    walks = [distance(public | {door}, landing)[door] for door in doors]
    observed = [*areas, len(public), *walks]
    if observed != [
        int(proof[k])
        for k in ("private_a", "private_b", "gallery_cells", "walk_a", "walk_b")
    ]:
        raise ValueError(
            f"Private areas or gallery walks disagree with the survey at {site}"
        )
    # Compare the true internal partitions as well as the survey's whole-storey digest.
    rear_wall = min(y for _, y in doors)
    internal = frozenset(
        (p, r["kind"])
        for p, r in floor.items()
        if 0 < p[0] < 18 and 0 < p[1] < rear_wall and r["kind"] in {"Wall", "Door"}
    )
    return Plan(floor, foot, landing, doors, areas, len(public), shape, internal)


def draw(ax, info, seed, index, show_scale):
    floor, foot, landing = info.floor, info.foot, info.landing
    doors, areas, gallery = info.doors, info.areas, info.gallery
    raster = np.empty((16, 19, 3))
    raster[:] = to_rgb(PAPER)
    for (x, y), cell in floor.items():
        raster[y, x] = to_rgb(DOOR if (x, y) in doors else COLORS[cell["kind"]])
    ax.imshow(
        raster, origin="upper", extent=(-0.5, 18.5, 15.5, -0.5), interpolation="nearest"
    )
    # Outline the full grade even under the rear voids of each upper floor.
    ax.add_patch(
        Rectangle(
            (-0.5, -0.5),
            19,
            16,
            fill=False,
            edgecolor="#8d9187",
            lw=1,
            linestyle=(0, (2, 2)),
        )
    )
    for rtype, label in (
        ("Rest", "Bed"),
        ("Bath", "Bath"),
        ("Living", "Living"),
        ("Kitchen", "Kitchen"),
    ):
        for room in connected({p for p, r in floor.items() if r["kind"] == rtype}):
            x, y = np.mean(list(room), axis=0)
            ax.text(x, y, label, ha="center", va="center", color=INK, fontsize=9)
    for p, r in floor.items():
        x, y = p
        if r["kind"] == "Door" and p not in doors:
            ax.plot([x - 0.45, x + 0.45], [y, y], color="#916d44", lw=1.1)
        if r["kind"] == "Opening" and "tread" in r["marks"]:
            for offset in (-0.25, 0.25):
                ax.plot([x + offset] * 2, [y - 0.44, y + 0.44], color=STAIR, lw=0.7)
    for (x, y), letter in zip(doors, "AB", strict=True):
        ax.text(
            x, y, letter, ha="center", va="center", fontsize=9, weight="bold", color=INK
        )
    ax.annotate(
        "",
        xy=landing,
        xytext=foot,
        arrowprops={"arrowstyle": "-|>", "color": STAIR, "lw": 1.6},
    )
    ax.scatter(*landing, s=12, color=STAIR, zorder=5)
    if show_scale:
        ax.plot([12.8, 17.8], [14.9, 14.9], color=INK, lw=1, marker="|", markersize=4)
        ax.text(15.3, 14.55, "5 m", ha="center", va="bottom", fontsize=8, color=INK)
    ax.set(xlim=(-0.75, 18.75), ylim=(15.75, -0.75), aspect="equal")
    ax.axis("off")
    ax.set_title(
        f"Seed {seed:,}   ·   Shop {index}",
        loc="left",
        fontsize=13,
        weight="bold",
        color=INK,
        pad=6,
    )
    ax.text(
        0.0,
        -0.06,
        f"Flat A  {areas[0]} m²     Flat B  {areas[1]} m²",
        transform=ax.transAxes,
        fontsize=11,
        color=INK,
        va="top",
    )
    ax.text(
        1.0,
        -0.06,
        f"Gallery  {gallery} m²",
        transform=ax.transAxes,
        fontsize=10,
        color=STAIR,
        ha="right",
        va="top",
    )


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("directory", type=Path)
    p.add_argument("output", type=Path)
    args = p.parse_args()
    plans = []
    for path in sorted(args.directory.glob("six-plans-*.csv")):
        proof_file = path.with_name(path.name.replace("six-plans-", "verified-"))
        with proof_file.open(encoding="utf-8-sig", newline="") as stream:
            proof = {
                (int(r["seed"]), int(r["door_x"]), int(r["door_y"])): r
                for r in csv.DictReader(stream)
            }
        for site, floors in sorted(read_floors(path).items()):
            plans.append((site, inspect(site, floors, proof[site])))
    if (
        len(plans) != 6
        or len({info.upper_signature for _, info in plans}) != 6
        or len({info.internal_partitions for _, info in plans}) != 6
    ):
        raise ValueError(
            "Expected six distinct, verified upper plans and private partitions"
        )

    with plt.rc_context({"font.family": "DejaVu Sans", "text.color": INK}):
        fig, axes = plt.subplots(2, 3, figsize=(13.4, 9.6), facecolor=PAPER)
        fig.subplots_adjust(
            left=0.047, right=0.953, top=0.82, bottom=0.115, hspace=0.36, wspace=0.14
        )
        fig.text(
            0.047,
            0.962,
            "Six upstairs plans on one shop footprint",
            fontsize=26,
            weight="bold",
            va="top",
        )
        fig.text(
            0.047,
            0.906,
            "Each ground floor occupies the same 19 × 16 m rectangle. One rear stair serves two one-bedroom flats.",
            fontsize=13,
            va="top",
        )
        fig.text(
            0.047,
            0.870,
            "Street frontage is at the top. Plans are rotated and reflected to put the shared stair on the left.",
            fontsize=11.4,
            color="#4c605e",
            va="top",
        )
        counted = {}
        for ax, (site, info) in zip(axes.flat, plans, strict=True):
            seed = site[0]
            counted[seed] = counted.get(seed, 0) + 1
            draw(ax, info, seed, counted[seed], ax == axes[0, 0])
        fig.add_artist(
            Line2D(
                [0.047, 0.953],
                [0.067, 0.067],
                transform=fig.transFigure,
                color="#c3c7bb",
                lw=0.9,
            )
        )
        legend = [
            (0.047, DOOR, "A / B", "Private entrances"),
            (0.258, COLORS["Circulation"], "", "Shared outdoor gallery"),
            (0.505, COLORS["Opening"], "→", "Stair up from grade"),
        ]
        for x, color, mark, label in legend:
            fig.add_artist(
                Rectangle(
                    (x, 0.033),
                    0.039,
                    0.022,
                    transform=fig.transFigure,
                    facecolor=color,
                    edgecolor="none",
                )
            )
            fig.text(
                x + 0.0195,
                0.044,
                mark,
                ha="center",
                va="center",
                fontsize=10,
                weight="bold",
                color=INK,
            )
            fig.text(x + 0.045, 0.044, label, va="center", fontsize=10.5)
        fig.add_artist(
            Rectangle(
                (0.737, 0.033),
                0.034,
                0.022,
                transform=fig.transFigure,
                fill=False,
                edgecolor="#8d9187",
                linestyle=(0, (2, 2)),
            )
        )
        fig.text(0.78, 0.044, "Footprint at grade", va="center", fontsize=10.5)
        args.output.parent.mkdir(parents=True, exist_ok=True)
        fig.savefig(args.output, dpi=160, facecolor=PAPER)
        plt.close(fig)


if __name__ == "__main__":
    main()
