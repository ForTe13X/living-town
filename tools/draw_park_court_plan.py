"""Draw the position and measured approach to fitted seating in generated parks."""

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


PAPER = "#f8f7ef"
INK = "#293f49"
MUTED = "#4e6570"
ROUTE = "#315e92"
GATE = "#a25534"
COLORS = {
    "Court": "#e8be79", "Park walk": "#d9cdaa", "Bed": "#768d67", "Lawn": "#b5c9a0",
    "Pavilion": "#8b705a", "Road": "#536670", "Sidewalk": "#d9d8cd", "Building": "#83959e",
    "Water": "#91b9cd", "Ground": "#e5e9d8",
}
LABEL = {"VillageGreen": "Village green", "FormalGarden": "Formal garden",
         "NeighborhoodSquare": "Neighborhood square", "PocketGreen": "Pocket green"}


def point(row, endpoint=""):
    return int(row[endpoint + "x"]), int(row[endpoint + "y"])


def read(paths):
    sites = defaultdict(lambda: defaultdict(list))
    for path in paths:
        with path.open(encoding="utf-8-sig", newline="") as source:
            for row in csv.DictReader(source, delimiter="\t"):
                address = tuple(int(row[k]) for k in ("seed", "center_x", "center_y"))
                sites[address][row["record"]].append(row)
    return sites


def paint(ax, rows, close):
    origin = point(rows["join"][0])

    def frame(world):
        return world[0] - origin[0], world[1] - origin[1]

    tiles = [Rectangle((x - 0.5, y - 0.5), 1, 1) for x, y in (frame(point(row)) for row in rows["cell"])]
    ax.add_collection(PatchCollection(tiles, facecolors=[COLORS[r["label"]] for r in rows["cell"]],
                                      edgecolor=PAPER if close else "none", linewidth=0.5))
    for r in rows["plant"]:
        radius = int(r["value"]) / 10
        ax.add_patch(Circle(frame(point(r)), radius, color="#274f3b", alpha=0.27, linewidth=0))
    for r in rows["walk"]:
        a, b = frame(point(r)), frame(point(r, "to_"))
        ax.plot(*zip(a, b, strict=True), color=ROUTE, linewidth=1.5, zorder=4)
    for r in rows["seat"]:
        x, y = frame(point(r))
        u, v = frame(point(r, "to_"))
        w, d = (0.44, 0.90) if u != x else (0.90, 0.44)
        ax.add_patch(Rectangle((x - w / 2, y - d / 2), w, d, facecolor=INK,
                               edgecolor=PAPER, linewidth=0.5, zorder=6))
        ax.scatter(u, v, facecolor=PAPER, edgecolor=ROUTE, linewidth=0.9, s=14, zorder=7)
    for r in rows["gate"] + rows["frontage"]:
        tint = GATE if r["record"] == "gate" else INK
        ax.scatter(*frame(point(r)), color=tint, marker="D", s=17, edgecolor=PAPER, linewidth=0.5, clip_on=True, zorder=7)
    ax.scatter(0, 0, color=ROUTE, marker="s", s=15, edgecolor=PAPER, linewidth=0.5, zorder=7)

    if close:
        ax.set(xlim=(-4.5, 4.5), ylim=(3.5, -3.5), aspect="equal")
        return
    context, = rows["extent"]
    lo, hi = frame(point(context)), frame(point(context, "to_"))
    ax.set(xlim=(lo[0] - 0.5, hi[0] - 0.5), ylim=(hi[1] - 0.5, lo[1] - 0.5), aspect="equal")


def draw(sites, output):
    fig, axes = plt.subplots(len(sites), 2, squeeze=False, width_ratios=(1.6, 1),
                             figsize=(11.4, 1.9 + 3.16 * len(sites)), facecolor=PAPER)
    fig.subplots_adjust(left=0.067, right=0.965, top=1.0-1.33/fig.get_figheight(),
                        bottom=0.92/fig.get_figheight(), hspace=0.44, wspace=0.10)
    fig.text(0.066, 1.0-0.48/fig.get_figheight(), "Seating courts on public walks", color=INK, weight="bold", fontsize=24)
    fig.text(0.067, 1.0-0.80/fig.get_figheight(), "Neighborhood plan and signed approach to each bench", color=MUTED, fontsize=10)
    for (plan, detail), (address, rows) in zip(axes, sites.items(), strict=True):
        seed, x, y = address
        meta, = rows["park"]
        size = "2 × 2 m compact" if meta["value"] == "Single" else "3 × 2 m paired"
        for ax in (plan, detail):
            ax.set_axis_off()
        paint(plan, rows, False)
        paint(detail, rows, True)
        plan.set_title(f"{LABEL[meta['label']]} · Seed {seed}", loc="left", pad=10, fontsize=11.5, color=INK, weight="bold")
        plan.text(0, -0.025, f"Park center ({x}, {y})", transform=plan.transAxes, va="top", fontsize=7.5, color=MUTED)
        detail.set_title(size, loc="left", pad=10, fontsize=10.5, color=INK, weight="bold")
    legend = [Patch(facecolor=COLORS[key], label=key) for key in ("Court", "Park walk", "Bed", "Road")]
    legend += [Line2D([], [], color=ROUTE, label="Bench approach"),
               Line2D([], [], color=GATE, marker="D", lw=0, label="Park gate"),
               Line2D([], [], color=INK, marker="D", lw=0, label="Occupied frontage")]
    fig.legend(handles=legend, loc="lower center", bbox_to_anchor=(0.5, 0.43/fig.get_figheight()),
               ncol=7, frameon=False, fontsize=8.4, labelcolor=INK)
    fig.text(0.067, 0.19/fig.get_figheight(), "North is up. The detail grid is one metre per cell.", fontsize=8.2, color=MUTED)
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
