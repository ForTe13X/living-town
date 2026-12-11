"""Draw measured hospital lift plans, retained stairs, and a dimensioned shaft section."""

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


PAPER = "#f7f6ee"
INK = "#172c32"
MUTED = "#4b6168"
SHAFT = "#c0dfd6"
LIFT = "#235f58"
GATE = "#ae6734"
ROUTE = "#376881"
STAIR = "#627598"
WARD = "#e6cdb6"
HALL = "#e0e7df"
CELL_COLORS = {
    "Wall": "#5d7678",
    "Door": "#e6b882",
    "Circulation": HALL,
    "Ward": WARD,
    "Rest": WARD,
    "Lift shaft": SHAFT,
    "Stair opening": "#d9dbe9",
}


def read(paths):
    cases = defaultdict(lambda: defaultdict(lambda: defaultdict(list)))
    for path in paths:
        with path.open(encoding="utf-8-sig", newline="") as source:
            for row in csv.DictReader(source, delimiter="\t"):
                key = tuple(int(row[field]) for field in ("seed", "building_x", "building_y"))
                cases[key][int(row["level"])][row["record"]].append(row)
    if not cases:
        raise ValueError("The exports contain no fitted hospitals")
    return cases


def point(row, prefix=""):
    return int(row[prefix + "x"]), int(row[prefix + "y"])


def tile(p, margin=0):
    return Rectangle((p[0] - 0.5 + margin, p[1] - 0.5 + margin), 1 - 2 * margin, 1 - 2 * margin)


def paint(ax, key, level, rows, compact=False):
    shaft = [point(row) for row in rows["cell"] if row["label"] == "Lift shaft"]
    xs, ys = zip(*shaft, strict=True)
    cx, cy = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2
    half = 12 if compact else 12.5
    span = 11 if compact else 12.5

    def frame(p):
        return p[0] - cx, p[1] - cy

    def nearby(p):
        x, y = frame(p)
        return abs(x) <= half + 1 and abs(y) <= span + 1

    visible = [row for row in rows["cell"] if nearby(point(row))]
    ax.add_collection(PatchCollection(
        [tile(frame(point(row))) for row in visible],
        facecolors=[CELL_COLORS.get(row["label"], "#e9e9e1") for row in visible],
        edgecolor=PAPER, linewidth=0.35, zorder=1,
    ))
    if rows["tread"]:
        treads = [frame(point(row)) for row in rows["tread"] if nearby(point(row))]
        if treads:
            ax.add_collection(PatchCollection(
                [tile(p, 0.03) for p in treads],
                facecolor=STAIR, edgecolor=PAPER, linewidth=0.65, zorder=3,
            ))
    for row in rows["stair"]:
        p = point(row)
        if nearby(p):
            ax.scatter(*frame(p), marker="s", s=27 if not compact else 14,
                       color=PAPER, edgecolor=STAIR, linewidth=1.2, zorder=6)
    for row in rows["edge"]:
        if nearby(point(row)):
            ax.plot(*boundary(frame(point(row)), frame(point(row, "to_"))),
                    color=GATE if row["label"] == "Door" else INK, lw=1.1, zorder=4)
    for row in rows["bed"]:
        a, b = frame(point(row)), frame(point(row, "to_"))
        if nearby(point(row)):
            x, y = min(a[0], b[0]), min(a[1], b[1])
            ax.add_patch(Rectangle((x - 0.32, y - 0.32), abs(a[0] - b[0]) + 0.64,
                                   abs(a[1] - b[1]) + 0.64, facecolor="#ad8266",
                                   edgecolor=PAPER, linewidth=0.46, zorder=3))
    for row in rows["fixture"]:
        p = point(row)
        if nearby(p) and row["label"] not in ("Cot", "BedFoot"):
            ax.add_patch(Circle(frame(p), 0.17, facecolor="#8d9488", zorder=3))
    for row in rows["ward"]:
        p = point(row)
        if nearby(p):
            ax.scatter(*frame(p), marker="s", s=19 if not compact else 11,
                       facecolor=GATE, edgecolor=PAPER, linewidth=0.55, zorder=5)
    xmin, ymin = frame((min(xs), min(ys)))
    ax.add_patch(Rectangle((xmin - 0.5, ymin - 0.5), max(xs) - min(xs) + 1,
                           max(ys) - min(ys) + 1, fill=False, edgecolor=LIFT,
                           linewidth=1.7 if not compact else 1., zorder=5))
    for row in rows["gate"]:
        ax.plot(*boundary(frame(point(row)), frame(point(row, "to_"))),
                color=GATE, lw=2.8 if not compact else 1.7, solid_capstyle="butt", zorder=7)
    for row in rows["bypass"]:
        a, b = frame(point(row)), frame(point(row, "to_"))
        ax.plot(*zip(a, b, strict=True), color=ROUTE, ls=(0, (3, 2)),
                lw=1.5 if not compact else 1, zorder=5)
    boarding, = rows["boarding"]
    a, b = frame(point(boarding)), frame(point(boarding, "to_"))
    ax.annotate("", xy=b, xytext=a,
                arrowprops={"arrowstyle": "-|>", "lw": 1.7 if not compact else 1.,
                            "color": LIFT, "shrinkA": 0, "shrinkB": 2}, zorder=9)
    ax.scatter(*a, facecolor=PAPER, edgecolor=LIFT, linewidth=1.25,
               s=29 if not compact else 13, zorder=10)
    ax.set(xlim=(-half, half), ylim=(span, -span), aspect="equal")
    for side in ax.spines.values():
        side.set_edgecolor("#c8d2ca")
    ax.tick_params(bottom=False, left=False, labelbottom=False, labelleft=False)
    if compact:
        height, = rows["level"]
        ax.set_title(f"L{level} · {int(height['value']) / 1000:.1f} m",
                     loc="left", color=INK, fontsize=9.2, weight="bold", pad=5)
        return
    seed, x, y = key
    ax.set_title(f"Seed {seed:,} · level {level}", color=INK, loc="left",
                 fontsize=13, weight="bold", pad=18)
    ax.text(0, 1.025, f"Campus ({x}, {y})", transform=ax.transAxes, color=MUTED, fontsize=8.5)
    ax.annotate("N", xy=(half - 1.35, -span + 2.75), xytext=(half - 1.35, -span + 4.5),
                arrowprops={"arrowstyle": "-|>", "color": INK, "lw": 1.2},
                ha="center", va="top", color=INK, fontsize=8, weight="bold", zorder=12)
    x, y = half - 5.1, span - 1.4
    ax.plot([x, x + 4], [y, y], color=INK, lw=1.4, zorder=12)
    ax.plot([x, x], [y - .17, y + .17], color=INK, lw=1.05, zorder=12)
    ax.plot([x + 4, x + 4], [y - .17, y + .17], color=INK, lw=1.05, zorder=12)
    ax.text(x + 2, y - .12, "4 m", ha="center", va="bottom", fontsize=8, color=INK, zorder=12)


def section(ax, cases):
    sections = defaultdict(list)
    for (seed, _, _), levels in cases.items():
        stops = tuple(int(levels[n]["level"][0]["value"]) / 1000 for n in sorted(levels))
        sections[stops].append(seed)
    highest = max(stops[-1] for stops in sections)
    for index, (stops, seeds) in enumerate(sections.items()):
        x = index * 6.1
        story = stops[1] - stops[0]
        roof = stops[-1] + story
        ax.add_patch(Rectangle((x, 0), 3, roof, facecolor=SHAFT, edgecolor=LIFT, linewidth=1.55))
        for level, h in enumerate(stops):
            ax.plot([x - 1.2, x], [h, h], color=INK, lw=1.3)
            ax.plot([x, x], [h + 0.05, h + 2.2], color=GATE, lw=3, solid_capstyle="butt")
            ax.plot([x, x + 3], [h, h], color=LIFT, linewidth=0.65, alpha=0.37, ls=(0, (2, 2)))
            ax.text(x - .21, h + .31, f"{level}  {h:.1f} m", fontsize=7.5, color=INK,
                    ha="right", va="center")
        selected = stops[min(1, len(stops) - 1)]
        ax.add_patch(Rectangle((x + 0.11, selected + .08), 2.78, 2.14, facecolor=LIFT,
                               edgecolor=PAPER, lw=0.9))
        ax.text(x + 1.5, selected + 1.17, "Car", ha="center", va="center",
                color=PAPER, fontsize=8.5, weight="bold")
        ax.annotate("", xy=(x + 3.47, story), xytext=(x + 3.47, 0),
                    arrowprops={"arrowstyle": "<->", "color": GATE, "lw": 1.2})
        ax.text(x + 3.57, story / 2, f"{story:.1f} m", rotation=90,
                va="center", ha="left", color=GATE, fontsize=8.1, weight="bold")
        ax.annotate("", xy=(x + 3, -0.56), xytext=(x, -0.56),
                    arrowprops={"arrowstyle": "<->", "color": MUTED, "lw": 0.95})
        ax.text(x + 1.5, -1.07, "3.0 m depth", ha="center", color=MUTED, fontsize=7.6)
        seeds = " / ".join(f"{seed:,}" for seed in seeds)
        ax.text(x + 1.5, roof + .32, f"{len(stops)} stops\n{seeds}", ha="center", va="bottom",
                color=INK, fontsize=8.8, weight="bold")
    ax.set(xlim=(-1.8, (len(sections) - 1) * 6.1 + 4.25), ylim=(-1.33, highest + 4.8))
    ax.set_axis_off()
    ax.set_title("Shaft section", loc="left", fontweight="bold", fontsize=13, color=INK, pad=18)
    ax.text(0, 1.025, "Car illustrated at L1", transform=ax.transAxes, color=MUTED, fontsize=8.5)


def legend(fig, y):
    handles = [
        Patch(facecolor=SHAFT, edgecolor=LIFT, label="2 × 3 m shaft"),
        Line2D([], [], lw=2.6, color=GATE, label="Lift doorway"),
        Line2D([], [], lw=1.5, color=LIFT, marker="o", markerfacecolor=PAPER,
               label="Signed boarding position"),
        Line2D([], [], lw=1.5, color=ROUTE, ls=(0, (3, 2)), label="Retained public lanes"),
        Patch(facecolor=STAIR, label="Existing stairs"),
        Patch(facecolor=WARD, label="Patient rooms"),
    ]
    fig.legend(handles=handles, loc="lower left", bbox_to_anchor=(.043, y), ncol=6,
               frameon=False, labelcolor=INK, fontsize=8.7, handlelength=1.8, columnspacing=1.2)


def overview(cases, output, level):
    maps = list(cases.items())[:2]
    fig = plt.figure(figsize=(16.2, 7.1), facecolor=PAPER)
    grid = fig.add_gridspec(1, len(maps) + 1, left=.047, right=.963, bottom=.187, top=.764,
                           width_ratios=[1] * len(maps) + [.88], wspace=.21)
    for index, (key, levels) in enumerate(maps):
        z = level if level in levels else max(levels)
        paint(fig.add_subplot(grid[0, index]), key, z, levels[z])
    section(fig.add_subplot(grid[0, len(maps)]), cases)
    fig.text(.047, .920, "Hospital lifts and public halls", color=INK, fontsize=27, weight="bold")
    fig.text(.048, .865, "Both orientations retain the original stairs and two circulation lanes at the shaft.",
             color=MUTED, fontsize=11)
    legend(fig, .076)
    fig.text(.048, .048, "Plans are north-up on a one-metre grid. A shaft tile requires a docked car.",
             color=MUTED, fontsize=8.4)
    save(fig, output)


def stack(cases, output):
    count = max(len(levels) for levels in cases.values())
    fig = plt.figure(figsize=(3.05 * count, 1.7 + 3.2 * len(cases)), facecolor=PAPER)
    grid = fig.add_gridspec(len(cases), count, left=.052, right=.963, bottom=.123, top=.836,
                           wspace=.125, hspace=.48)
    fig.text(.052, .941, "Every fitted landing", color=INK, fontsize=24, weight="bold")
    fig.text(.053, .901, "North-up plans at one scale. Shaft positions align vertically within each campus.",
             color=MUTED, fontsize=10)
    for index, (key, levels) in enumerate(cases.items()):
        start = grid[index, 0].get_position(fig)
        seed, x, y = key
        fig.text(start.x0, start.y1 + .028, f"Seed {seed:,}   ·   Campus ({x}, {y})",
                 color=INK, fontsize=10.1, weight="bold")
        for col, (level, rows) in enumerate(sorted(levels.items())):
            paint(fig.add_subplot(grid[index, col]), key, level, rows, compact=True)
    legend(fig, .051)
    save(fig, output)


def save(fig, output):
    output.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(output, dpi=180, facecolor=PAPER)
    plt.close(fig)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plans", nargs="+", type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--stack", type=Path)
    parser.add_argument("--level", type=int, default=2)
    args = parser.parse_args()
    cases = read(args.plans)
    overview(cases, args.out, args.level)
    if args.stack:
        stack(cases, args.stack)


if __name__ == "__main__":
    main()
