"""Draw a full block plan and an enlarged house directly from the v22 cell export."""

import argparse
import csv
from collections import defaultdict
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from draw_tract_plans import COLORS
from matplotlib.colors import to_rgb
from matplotlib.patches import Patch

LAND = {
    "Street": "#747d7e",
    "Sidewalk": "#c4bdb1",
    "Path": "#d9c9b2",
    "Lawn": "#c1d1ae",
    "Meadow": "#dde2c6",
    "Planting": "#92b08a",
}
PAPER = "#fcfaf4"


def render(ax, tiles, extent, stairs=()):
    left, right, bottom, top = extent
    canvas = np.empty((top - bottom + 1, right - left + 1, 3))
    canvas[:] = to_rgb(PAPER)
    colors = LAND | COLORS
    for (x, y), role in tiles.items():
        if role in colors:
            canvas[y - bottom, x - left] = to_rgb(colors[role])
    ax.imshow(
        canvas,
        origin="lower",
        interpolation="nearest",
        extent=[left - 0.5, right + 0.5, bottom - 0.5, top + 0.5],
    )
    for x, y in stairs:
        ax.plot(
            [x - 0.35, x + 0.35], [y - 0.35, y + 0.35], color="#263539", linewidth=1.2
        )
    ax.set_axis_off()


def bounds(cells, pad=0):
    xs, ys = zip(*cells)
    return min(xs) - pad, max(xs) + pad, min(ys) - pad, max(ys) + pad


def draw(source, output):
    land, entries, accesses = {}, {}, []
    buildings = defaultdict(lambda: defaultdict(dict))
    stairs = defaultdict(list)
    unit_doors = defaultdict(list)
    with source.open(encoding="utf-8-sig", newline="") as stream:
        for row in csv.DictReader(stream):
            seed, settlement = row["seed"], row["settlement"]
            p = int(row["x"]), -int(row["y"])
            layer, kind = row["layer"], row["kind"]
            if layer == "site":
                land[p] = kind
            elif layer == "access":
                accesses.append(p)
            elif layer == "entry":
                entries[p] = kind
            elif layer == "unit":
                building = int(row["entry_x"]), -int(row["entry_y"])
                unit_doors[building, int(kind)].append(p)
            else:
                home = int(row["entry_x"]), -int(row["entry_y"])
                level = int(layer)
                buildings[home][level][p] = kind
                if row["stair"] == "true":
                    stairs[home, level].append(p)
    eligible = [p for p in entries if entries[p] == "Home" and 1 in buildings[p]]
    if not eligible:
        raise ValueError("Choose a district with an upstairs home for the plate")
    home = max(eligible, key=lambda p: (len(buildings[p][0]), p))
    for floors in buildings.values():
        land.update(floors[0])
    fig = plt.figure(figsize=(11.5, 7.5), facecolor=PAPER)
    gs = fig.add_gridspec(
        2,
        2,
        width_ratios=[2.4, 1],
        left=0.055,
        right=0.94,
        bottom=0.15,
        top=0.81,
        wspace=0.18,
        hspace=0.24,
    )
    ax = fig.add_subplot(gs[:, 0])
    outer = bounds(land.keys() | set(accesses), 2)
    render(ax, land, outer)
    ax.set_title(
        f"Metro district  {settlement}     /     seed {seed}", loc="left", fontsize=11
    )
    for p in accesses:
        ax.scatter(*p, marker="D", s=33, color="#283c55", edgecolor="white", zorder=3)
    for p, kind in entries.items():
        if kind in {"Commons", "Service"} or p == home:
            ax.annotate(
                {"Home": "A", "Commons": "Green", "Service": "Service"}[kind],
                p,
                ha="center",
                va="center",
                size=8,
                weight="bold",
                color="#243640",
                bbox={
                    "boxstyle": "round,pad=0.22",
                    "facecolor": PAPER,
                    "edgecolor": "#455157",
                },
            )
    x, y = outer[0] + 7, outer[3] - 13
    ax.plot([x, x + 20], [y, y], color="#283c55", linewidth=2)
    ax.text(x + 10, y + 1.8, "20 m", ha="center", fontsize=8, backgroundcolor=PAPER)
    local = bounds(set(buildings[home][0]) | set(buildings[home][1]), 1)
    for i, title in enumerate(["A   Ground floor", "A   First upper floor"]):
        detail = fig.add_subplot(gs[i, 1])
        render(detail, buildings[home][i], local, stairs[home, i])
        for x, y in unit_doors.get((home, i), []):
            detail.scatter(
                x,
                y,
                s=45,
                marker="o",
                facecolors="none",
                edgecolors="#4f1867",
                linewidths=1.5,
            )
        detail.set_title(title, loc="left", fontsize=11)
    fig.text(
        0.055,
        0.94,
        "Adding independently entered flats to the block"
        if unit_doors
        else "Two street blocks, down to the rooms",
        fontsize=20,
        weight="bold",
    )
    fig.text(
        0.055,
        0.885,
        (
            "Diamonds mark public road connections. Rings mark private apartment doors. Both floor plans share a scale."
            if unit_doors
            else "Two road connections (diamonds) serve the district. Both floor plans use the same scale and orientation."
        ),
        fontsize=11,
    )
    legend = [
        ("Street", "Street"),
        ("Lawn", "Yard"),
        ("Wall", "Wall"),
        ("Door", "Door"),
        ("Living", "Living"),
        ("Kitchen", "Kitchen"),
        ("Rest", "Bedroom"),
        ("Bath", "Bath"),
        ("Circulation", "Circulation"),
        ("Opening", "Opening"),
        ("Storage", "Storage"),
        ("Workshop", "Workshop"),
    ]
    colors = LAND | COLORS
    fig.legend(
        [Patch(facecolor=colors[k]) for k, _ in legend],
        [v for _, v in legend],
        loc="lower center",
        ncol=6,
        fontsize=9,
        frameon=False,
        bbox_to_anchor=(0.5, 0.048),
    )
    fig.text(
        0.055,
        0.025,
        "Each cell is 1 m. Diagonal strokes mark stair and landing cells. Source: original Bevy sandbox world generator.",
        fontsize=9,
    )
    fig.savefig(output, dpi=155, facecolor=PAPER)
    plt.close(fig)
    print(f"seed {seed}, district {settlement}, featured home {home[0]}, {-home[1]}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    draw(args.source, args.output)
