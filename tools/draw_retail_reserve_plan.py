"""Draw matched physical openings, working sides and handling paths for retail reserves."""

import argparse
import csv
from collections import defaultdict
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle

from draw_guest_suite_atlas import boundary


PAPER = "#f7f6ef"
INK = "#293d49"
MUTED = "#516775"
ZONES = {"Landing": "#a9cfc8", "Handling": "#e4d9b9", "Stock": "#d5dbdd"}
ENTRY = {"Sales": "#4d689d", "Receiving": "#a66334"}
RACK = {"Dry": "#806650", "Produce": "#3d7062", "Hardware": "#56617a"}
LAYOUT = {"Compact": "Compact reserve", "WallRun": "Wall-run reserve", "CrossAisle": "Cross-aisle reserve"}


def point(row, endpoint=""):
    return int(row[endpoint + "x"]), int(row[endpoint + "y"])


def read(paths):
    sites = defaultdict(lambda: defaultdict(list))
    for path in paths:
        with path.open(encoding="utf-8-sig", newline="") as file:
            for row in csv.DictReader(file, delimiter="\t"):
                key = tuple(int(row[k]) for k in ("seed", "building_x", "building_y"))
                sites[key][row["record"]].append(row)
    return sites


def paint(ax, address, rows):
    meta, = rows["room"]
    xs, ys = zip(*(point(r) for r in rows["zone"]), strict=True)
    mx, my = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2

    def frame(p):
        return p[0] - mx, p[1] - my

    for r in rows["zone"]:
        x, y = frame(point(r))
        ax.add_patch(Rectangle((x - 0.5, y - 0.5), 1., 1., facecolor=ZONES[r["label"]],
                               edgecolor=PAPER, linewidth=0.75, zorder=1))
    for r in rows["edge"]:
        label = r["label"]
        if label == "Open":
            continue
        tint = "#af8856" if label == "Door" else "#5a8f91" if label == "Window" else INK
        a, b = frame(point(r)), frame(point(r, "to_"))
        ax.plot(*boundary(a, b), color=tint, linewidth=2.6, solid_capstyle="butt", zorder=5)
    for r in rows["rack"]:
        x, y = frame(point(r))
        u, v = frame(point(r, "to_"))
        w, d = (0.592, 0.888) if x != u else (0.888, 0.592)
        tint = RACK[meta["value"]]
        ax.add_patch(Rectangle((x - w / 2, y - d / 2), w, d, facecolor=tint,
                               edgecolor=PAPER, linewidth=0.55, zorder=4))
        ax.plot([x, 0.35 * x + 0.65 * u], [y, 0.35 * y + 0.65 * v], color=tint, linewidth=1.0, zorder=3)
        ax.scatter(u, v, facecolor=PAPER, edgecolor=tint, linewidth=0.7, s=8, zorder=6)
    for r in rows["route"]:
        a, b = frame(point(r)), frame(point(r, "to_"))
        ax.plot(*zip(a, b, strict=True), lw=1.6, color=ENTRY[r["label"]], alpha=0.88, zorder=4)
    for r in rows["entry"]:
        x, y = frame(point(r))
        ax.scatter(x, y, facecolor=ENTRY[r["label"]], edgecolor=PAPER, linewidth=0.7, s=22, zorder=6)
    width, depth = max(xs) - min(xs) + 1, max(ys) - min(ys) + 1
    seed, x, y = address
    desc = f"{len(rows['zone'])} m²   ·   {len(rows['rack'])} {'rack' if len(rows['rack']) == 1 else 'racks'}   ·   Seed {seed}"
    ax.set_title(f"{meta['value']} · {LAYOUT[meta['label']]}", loc="left", color=INK,
                 weight="bold", fontsize=11.5, pad=11)
    ax.text(0, 1.005, desc, transform=ax.transAxes, va="top", fontsize=8.0, color=MUTED)
    ax.text(0, -0.025, f"Entrance ({x}, {y})", transform=ax.transAxes, va="top", fontsize=7.5, color=MUTED)
    w, d = max(width, 5) / 2 + 1.15, max(depth, 4) / 2 + 1.15
    ax.set(xlim=(-w, w), ylim=(d, -d), aspect="equal")
    ax.set_axis_off()


def draw(sites, output):
    short, long = [], []
    for address, rows in sites.items():
        kind = rows["room"][0]["label"]
        (long if kind == "CrossAisle" else short).append((address, rows))
    ncol = max(1, len(short))
    fig = plt.figure(figsize=(max(9, 3.95 * ncol), 7.2), facecolor=PAPER)
    fig.text(0.056, 0.936, "Retail reserve plans", color=INK, weight="bold", fontsize=24)
    fig.text(0.057, 0.899, "Goods doors, handling space and working sides of existing shelves", color=MUTED, fontsize=10)
    grid = fig.add_gridspec(1 + len(long), ncol, left=0.06, right=0.955, top=0.814,
                            bottom=0.166, height_ratios=[1.5] + [1.] * len(long), hspace=0.55)
    for i, (address, rows) in enumerate(short):
        paint(fig.add_subplot(grid[0, i]), address, rows)
    for i, (address, rows) in enumerate(long, start=1):
        paint(fig.add_subplot(grid[i, :]), address, rows)
    legend = [Patch(facecolor=color, label=name) for name, color in ZONES.items()]
    legend.extend(Line2D([], [], color=color, marker="o", lw=1.5, label=f"{name} access")
                  for name, color in ENTRY.items())
    legend.append(Line2D([], [], color=INK, marker="o", markerfacecolor=PAPER, lw=0, label="Rack working side"))
    fig.legend(handles=legend, loc="lower center", bbox_to_anchor=(0.5, 0.054),
               ncol=6, frameon=False, fontsize=8.5, labelcolor=INK)
    fig.text(0.057, 0.048, "North is up · Grid cells are 1 m", color=MUTED, fontsize=8.2)
    output.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(output, dpi=180, facecolor=PAPER)
    plt.close(fig)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plans", type=Path, nargs="+")
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    draw(read(args.plans), args.out)


if __name__ == "__main__":
    main()
