"""Draw generated ward plans with the measured working sides of beds and fixtures."""

import argparse
import csv
from collections import defaultdict
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.collections import PatchCollection
from matplotlib.lines import Line2D
from matplotlib.patches import Circle, Patch, Rectangle

from draw_guest_suite_atlas import boundary


PAPER = "#f7f7ef"
INK = "#2a4048"
MUTED = "#526973"
COLORS = {"Entry": "#ead7ac", "Circulation": "#e6e9df", "Bedside": "#bed8d1", "Supply": "#dbd5b9", "Observation": "#bad0dc"}
ROUTES = {"Supply": "#98713c", "Observation": "#375f8e"}
HEAD = "#955877"


def point(row, endpoint=""):
    return int(row[endpoint + "x"]), int(row[endpoint + "y"])


def read(paths):
    cases = defaultdict(lambda: defaultdict(list))
    for path in paths:
        with path.open(encoding="utf-8-sig", newline="") as source:
            for row in csv.DictReader(source, delimiter="\t"):
                key = tuple(int(row[f]) for f in ("seed", "building_x", "building_y", "level", "door_x", "door_y"))
                cases[key][row["record"]].append(row)
    return cases


def paint(ax, address, rows):
    meta, = rows["ward"]
    xs, ys = zip(*(point(r) for r in rows["zone"]), strict=True)
    cx, cy = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2

    def local(p):
        return p[0] - cx, p[1] - cy

    grid = [Rectangle((x - 0.5, y - 0.5), 1, 1) for x, y in (local(point(r)) for r in rows["zone"])]
    ax.add_collection(PatchCollection(grid, facecolors=[COLORS[r["label"]] for r in rows["zone"]],
                                      edgecolor=PAPER, linewidth=0.52, zorder=1))
    for r in rows["edge"]:
        if r["label"] != "Open":
            tint = ROUTES["Supply"] if r["label"] == "Door" else "#52939b" if r["label"] == "Window" else INK
            ax.plot(*boundary(local(point(r)), local(point(r, "to_"))), color=tint,
                    lw=2.1, solid_capstyle="butt", zorder=4)
    for r in rows["route"]:
        pair = [local(point(r)), local(point(r, "to_"))]
        ax.plot(*zip(*pair, strict=True), lw=1.2, color=ROUTES[r["label"]], alpha=0.84, zorder=2)
    for r in rows["bed"]:
        a, b = local(point(r)), local(point(r, "to_"))
        left, top = min(a[0], b[0]) - 0.39, min(a[1], b[1]) - 0.39
        w, d = abs(a[0] - b[0]) + 0.78, abs(a[1] - b[1]) + 0.78
        ax.add_patch(Rectangle((left, top), w, d, facecolor=INK, edgecolor=PAPER, linewidth=0.6, zorder=3))
        ax.text(*a, r["label"], color=PAPER, fontsize=7, weight="bold", ha="center", va="center", zorder=4)
    for r in rows["bedside"]:
        ax.scatter(*local(point(r)), color="#4d8a7f", s=7, zorder=3)
    for r in rows["headwall"]:
        a, b = local(point(r)), local(point(r, "to_"))
        x, y = 0.56 * a[0] + 0.44 * b[0], 0.56 * a[1] + 0.44 * b[1]
        ax.scatter(x, y, marker="D", color=HEAD, edgecolor=PAPER, linewidth=0.4, s=18, zorder=5)
    for r in rows["fixture"]:
        a, b = local(point(r)), local(point(r, "to_"))
        tint = ROUTES[r["label"]]
        ax.add_patch(Rectangle((a[0] - 0.42, a[1] - 0.34), 0.84, 0.68,
                               facecolor=tint, edgecolor=PAPER, linewidth=0.6, zorder=3))
        ax.scatter(*b, color=PAPER, edgecolor=tint, linewidth=1.05, s=18, zorder=4)
    for r in rows["furniture"]:
        x, y = local(point(r))
        tint = "#8b9496"
        if r["label"] == "Stool":
            ax.add_patch(Circle((x, y), 0.24, facecolor=tint, edgecolor=PAPER, linewidth=0.6, zorder=3))
        else:
            w, d = (0.44, 0.71) if int(r["value"]) % 2 else (0.71, 0.44)
            ax.add_patch(Rectangle((x - w/2, y - d/2), w, d, facecolor=tint, edgecolor=PAPER, linewidth=0.6, zorder=3))
    ax.scatter(*local(point(meta)), color=ROUTES["Supply"], marker="^", edgecolor=PAPER, linewidth=0.7, s=28, zorder=5)
    seed, _, _, level, dx, dy = address
    ax.set_title(f"{meta['label']} ward · {len(rows['bed'])} {'bed' if len(rows['bed']) == 1 else 'beds'}", loc="left",
                 fontsize=13, weight="bold", color=INK, pad=11)
    ax.text(0, 1.0, f"{len(rows['zone'])} m² · Level {level} · Seed {seed}", transform=ax.transAxes, va="top", fontsize=8.2, color=MUTED)
    station = next((r["value"] for r in rows["fixture"] if r["label"] == "Observation"), "")
    ax.text(0, -0.018, f"Door ({dx}, {dy}) · {station}", transform=ax.transAxes, va="top", fontsize=7.7, color=MUTED)
    wx, wy = (max(xs) - min(xs) + 1) / 2, (max(ys) - min(ys) + 1) / 2
    ax.set(xlim=(-wx - 0.7, wx + 0.7), ylim=(wy + 1.0, -wy - 1.0), aspect="equal")
    ax.set_axis_off()


def draw(cases, output):
    if len(cases) == 3:
        fig = plt.figure(figsize=(10.8, 7.4), facecolor=PAPER)
        grid = fig.add_gridspec(2, 2, width_ratios=(1.13, 1.), left=0.073, right=0.96,
                               top=0.784, bottom=0.17, hspace=0.45, wspace=0.18)
        axes = [fig.add_subplot(grid[0, 0]), fig.add_subplot(grid[1, 0]), fig.add_subplot(grid[:, 1])]
    else:
        fig, rows = plt.subplots(len(cases), 1, squeeze=False, figsize=(9.7, 1.9 + 3.15 * len(cases)), facecolor=PAPER)
        fig.subplots_adjust(left=0.075, right=0.947, top=1.-1.32/fig.get_figheight(),
                            bottom=1.40/fig.get_figheight(), hspace=0.53)
        axes = list(rows.flat)
    fig.text(0.073, 1.-0.48/fig.get_figheight(), "Inpatient ward plans", color=INK, fontsize=23, weight="bold")
    fig.text(0.074, 1.-0.79/fig.get_figheight(), "Bedside clearance, supply walks and observation equipment",
             color=MUTED, fontsize=10)
    for ax, (address, rows) in zip(axes, cases.items(), strict=True):
        paint(ax, address, rows)
    keys = [Patch(facecolor=tint, label=name) for name, tint in COLORS.items()]
    keys.extend(Line2D([], [], lw=1.6, color=ink, marker="o", markerfacecolor=PAPER, label=f"{name} route")
                for name, ink in ROUTES.items())
    keys.extend([Line2D([], [], color=HEAD, marker="D", lw=0, label="Signed headwall"),
                 Line2D([], [], color="#4d8a7f", marker="o", lw=0, label="Bedside contact"),
                 Patch(facecolor="#8b9496", label="Table or stool")])
    fig.legend(handles=keys, loc="lower center", bbox_to_anchor=(0.5, 0.37/fig.get_figheight()),
               ncol=5, frameon=False, labelcolor=INK, fontsize=8.4)
    fig.text(0.073, 0.21/fig.get_figheight(), "North is up. Each floor square is one metre.", color=MUTED, fontsize=8.2)
    output.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(output, dpi=180, facecolor=PAPER)
    plt.close(fig)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plans", nargs="+", type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    draw(read(args.plans), args.out)


if __name__ == "__main__":
    main()
