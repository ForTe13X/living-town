"""Draw the actual grade and upper floors and count the private entries on each storey."""

import argparse
import csv
from collections import defaultdict
from pathlib import Path

from draw_urban_block import COLORS, PAPER, bounds, plt, render
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle


def draw(source, output):
    floors = defaultdict(lambda: defaultdict(dict))
    doors, stairs, furnishings = defaultdict(list), defaultdict(list), defaultdict(list)
    addresses = {}
    with source.open(encoding="utf-8-sig", newline="") as f:
        for row in csv.DictReader(f):
            building, level = int(row["building"]), int(row["level"])
            point = int(row["x"]), int(row["y"])
            addresses[building] = int(row["before_units"]), int(row["units"])
            floors[building][level][point] = row["cell"]
            if row["private_door"] == "true":
                doors[building, level].append(point)
            if row["stair"] == "true":
                stairs[building, level].append(point)
            if row["fixture"]:
                furnishings[building, level].append(point)
    if set(floors) != {0, 1}:
        raise ValueError("Expected two fitted buildings")
    fig = plt.figure(figsize=(11, 7.4), facecolor=PAPER)
    grid = fig.add_gridspec(2, 3, width_ratios=(1, 1, 0.85), left=0.06, right=0.94,
                            bottom=0.145, top=0.80, wspace=0.22, hspace=0.50)
    fig.text(0.06, 0.94, "Two addresses on one street", fontsize=23, weight="bold", color="#202e32")
    fig.text(0.06, 0.885, "Private entrances and storeys from the playable building plans", fontsize=12)
    for building, levels in sorted(floors.items()):
        before, units = addresses[building]
        if sum(len(doors[building, z]) for z in levels) != units:
            raise ValueError("Floor entrances do not reconcile to the dwelling ledger")
        extent = bounds(set().union(*(set(cells) for cells in levels.values())), 1)
        for level in (0, 1):
            ax = fig.add_subplot(grid[building, level])
            ax.set_title(("Ground floor", "First upper floor")[level], fontsize=11)
            if level not in levels:
                ax.text(0.5, 0.5, "One storey", ha="center", transform=ax.transAxes)
                ax.set_axis_off()
                continue
            render(ax, levels[level], extent, stairs[building, level])
            for points, scatter in [(furnishings[building, level], {"s": 5, "c": "#614a37"}),
                                    (doors[building, level], {"s": 52, "facecolors": "none",
                                                             "edgecolors": "#6e2677", "linewidths": 1.4})]:
                if points:
                    x, y = zip(*points)
                    ax.scatter(x, y, **scatter)
        bar = fig.add_subplot(grid[building, 2])
        bar.set_title(f"{before} homes → {units} homes", loc="left", weight="bold", fontsize=12)
        for level in sorted(levels):
            count = len(doors[building, level])
            bar.text(-0.15, level+0.5, "G" if level == 0 else f"+{level}", ha="right", va="center", fontsize=9)
            for n in range(count):
                bar.add_patch(Rectangle((n*0.88, level+0.12), 0.80, 0.76,
                                        facecolor="#8eada1", edgecolor="#475e59", linewidth=0.8))
        bar.set(xlim=(-0.52, 2.4), ylim=(-0.1, max(levels)+1.2), aspect="equal")
        bar.set_anchor("W")
        bar.axis("off")
    fig.text(0.06, 0.08, "Each green box is one independently entered home. G marks the ground floor.", fontsize=10)
    handles = [Patch(facecolor=COLORS[k], label=n) for k,n in
               [("Living","Living"),("Rest","Bedroom"),("Kitchen","Kitchen"),("Bath","Bath"),("Circulation","Hall")]]
    handles.extend([Line2D([],[], marker="o", markerfacecolor="none", markeredgecolor="#6e2677", lw=0,
                           label="Private door"), Line2D([],[], marker=".", color="#614a37", lw=0, label="Fixture")])
    fig.legend(handles=handles, loc="lower left", bbox_to_anchor=(0.05,0.006), frameon=False, ncols=7)
    fig.savefig(output, dpi=145, facecolor=PAPER)
    plt.close(fig)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("cells", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    draw(args.cells, args.output)
