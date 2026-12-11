"""Draw schematic building sections from the aggregate mixed_use_after_hours.py report."""

import argparse
import json
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.patches import Rectangle

PAPER = "#fcfbf7"
INK = "#172d35"
MUTED = "#4f6063"
STONE = "#617476"
SKY = "#e6f1ed"
SHOP = "#f7e8d6"
CLOSED = "#ad4a2f"
ROUTE = "#006c61"
GRAY = "#dbe1dc"
SLAB = 3.25
GRADE = 1.00
TOP = 5.15
RIGHT = 9.6


def line(ax, points, color=INK, width=2, **kwargs):
    xs, ys = zip(*points)
    ax.plot(xs, ys, color=color, linewidth=width, solid_capstyle="butt", **kwargs)


def text(ax, x, y, words, size=10, color=INK, **kwargs):
    ax.text(x, y, words, fontsize=size, color=color, va="center", **kwargs)


def room(ax, x0, x1, bottom, top, fill):
    ax.add_patch(Rectangle((x0, bottom), x1-x0, top-bottom, color=fill, linewidth=0))


def cut_wall(ax, x, bottom, top, opening):
    low, high = opening
    line(ax, [(x, bottom), (x, low)], width=2.8)
    line(ax, [(x, high), (x, top)], width=2.8)


def shut_door(ax, x):
    line(ax, [(x, GRADE), (x, GRADE+1.08)], CLOSED, 3.2, zorder=5)
    for slope in (-1, 1):
        line(ax, [(x-.18, 1.55-.18*slope), (x+.18, 1.55+.18*slope)], PAPER, 4, zorder=6)
        line(ax, [(x-.18, 1.55-.18*slope), (x+.18, 1.55+.18*slope)], CLOSED, 2.1, zorder=7)


def steps(ax, foot, head):
    x, y = foot
    dx = (head[0]-x)/9
    dy = (head[1]-y)/9
    points = [(x, y)]
    for _ in range(9):
        points.extend(((x, y+dy), (x+dx, y+dy)))
        x, y = x+dx, y+dy
    line(ax, points, STONE, 1.45, zorder=2)


def route(ax, points, available=True):
    color = ROUTE if available else CLOSED
    kwargs = {"zorder": 4}
    if not available:
        kwargs["linestyle"] = (0, (2.6, 2.7))
    line(ax, points, color, 2.65 if available else 1.8, **kwargs)
    last, prev = points[-1], points[-2]
    ax.annotate("", xy=last, xytext=((last[0]+prev[0])/2, (last[1]+prev[1])/2),
                arrowprops={"arrowstyle": "-|>", "mutation_scale": 14, "linewidth": 0,
                            "color": color, "shrinkB": 0}, zorder=5)


def bedroom(ax, x, y):
    # A symbolic bed identifies the target independently of the route color.
    room(ax, x+.05, x+.40, y+.18, y+.39, "#b4ceca")
    line(ax, [(x, y+.55), (x, y), (x+1.02, y), (x+1.02, y+.28),
              (x+.41, y+.28), (x+.41, y+.12), (x, y+.12)], STONE, 1.35)


def section(ax, kind):
    ax.set(xlim=(-.1, 10), ylim=(.1, 5.62), aspect="equal")
    ax.axis("off")
    x = 4.75 if kind == "outside" else 1.65
    room(ax, x, RIGHT, GRADE, SLAB, SHOP)
    room(ax, x, RIGHT, SLAB, TOP, SKY)
    line(ax, [(0, GRADE), (RIGHT+.18, GRADE)], STONE, 1.4)
    line(ax, [(x, GRADE), (RIGHT, GRADE), (RIGHT, TOP), (x, TOP)], width=2.8)
    text(ax, .12, .57, "Street", 10, MUTED)
    bedroom(ax, 8.12, SLAB+.055)
    if kind == "outside":
        cut_wall(ax, x, GRADE, SLAB, (GRADE, 2.08))
        cut_wall(ax, x, SLAB, TOP, (SLAB, SLAB+1.10))
        line(ax, [(x, SLAB), (RIGHT, SLAB)], width=2.8)
        steps(ax, (.92, GRADE), (4.26, SLAB))
        line(ax, [(4.26, SLAB), (x, SLAB)], STONE, 1.55)
        route(ax, [(.12, 1.34), (.84, 1.34), (4.18, 3.60), (7.64, 3.60)])
        shut_door(ax, x)
        text(ax, 6.78, 2.00, "Closed shop", 10.6, CLOSED, ha="center")
        text(ax, 6.92, 4.53, "Upstairs flat", 10.6, ha="center")
        return

    end = 5.27 if kind == "inside" else 7.35
    start = 2.35 if kind == "inside" else 4.45
    if kind == "inside":
        room(ax, x, 5.65, GRADE+.035, SLAB, "#eaece3")
        line(ax, [(5.65, GRADE), (5.65, SLAB)], width=2.3)
        text(ax, 7.61, 2.0, "Closed shop", 10.6, CLOSED, ha="center")
    else:
        text(ax, 3.48, 2.35, "Closed shop", 10.6, CLOSED, ha="center")
    text(ax, 5.78, 4.53, "Upstairs flat", 10.6, ha="center")
    line(ax, [(x, SLAB), (start-.1, SLAB)], width=2.8)
    line(ax, [(end, SLAB), (RIGHT, SLAB)], width=2.8)
    cut_wall(ax, x, GRADE, TOP, (GRADE, 2.08))
    steps(ax, (start, GRADE), (end, SLAB))
    if kind == "inside":
        route(ax, [(.14, 1.35), (start-.1, 1.35), (end-.1, 3.60), (7.64, 3.60)])
    else:
        route(ax, [(.14, 1.35), (x-.13, 1.35)])
        route(ax, [(x+.18, 1.35), (start-.1, 1.35), (end-.1, 3.60), (7.92, 3.60)], False)
        shut_door(ax, x)


def draw(report, output):
    group = report["groups"]["all"]
    scenarios = group["scenarios"]
    raw = group["geometry"]

    def count(scenario):
        return scenarios[scenario]["reached_upper_bedroom_defs"]

    baseline = count("ordinary_doors_open")
    after = count("commercial_doors_closed")
    strict = count("residential_circulation_only")
    inside = count("residential_with_indoor_grade_stairs")
    outside = count("residential_via_direct_exterior_stairs")
    both = group["strict_grade_stair_witnesses"]["bedrooms_with_both_kinds_of_witness"]
    if baseline < after or after < strict or inside + outside - both > strict:
        raise ValueError("Room totals in report are inconsistent.")

    fig = plt.figure(figsize=(13, 7.75), facecolor=PAPER)
    fig.text(.038, .932, "Getting upstairs after the shop closes", fontsize=29,
             color=INK, fontweight="bold")
    fig.text(.039, .872,
             f"Schematic building sections   ·   {raw['records']} mixed-use buildings   ·   "
             f"{raw['upper_bedroom_defs']} labeled upstairs bedrooms", fontsize=13.2, color=MUTED)

    panels = [
        ("inside", "Separate indoor stair", f"{inside} bedrooms have this route"),
        ("outside", "Exterior stair", f"{outside} bedrooms have this route"),
        ("shop", "Stair through the shop", f"{baseline-after} bedrooms lose access"),
    ]
    for i, (kind, title, subtitle) in enumerate(panels):
        left = .039 + .317 * i
        fig.text(left, .771, title, fontsize=16.6, fontweight="bold", color=INK)
        fig.text(left, .728, subtitle, fontsize=11.6, color=CLOSED if kind == "shop" else ROUTE)
        ax = fig.add_axes((left, .427, .289, .281))
        section(ax, kind)

    fig.text(.039, .402, f"{both} bedrooms have both stair routes.", fontsize=12,
             fontweight="bold", color=INK)
    fig.text(.48, .402, "Solid arrow", fontsize=11, color=ROUTE, fontweight="bold")
    fig.text(.566, .402, "available route", fontsize=11, color=INK)
    fig.text(.715, .402, "Dashed arrow", fontsize=11, color=CLOSED, fontweight="bold")
    fig.text(.82, .402, "route before closure", fontsize=11, color=INK)
    fig.add_artist(plt.Line2D([.039, .957], [.365, .365], transform=fig.transFigure,
                              color=STONE, linewidth=.85))

    fig.text(.039, .291, "Reachable bedrooms", fontsize=18, fontweight="bold", color=INK)
    fig.text(.039, .246, "across the full sample", fontsize=13, color=INK)
    fig.text(.039, .180, f"Scale   0–{raw['upper_bedroom_defs']} bedrooms",
             fontsize=10.9, color=MUTED)
    ax = fig.add_axes((.415, .145, .540, .177))
    total = raw["upper_bedroom_defs"]
    ax.set(xlim=(-.02*total, 1.19*total), ylim=(-.55, 2.55))
    ax.axis("off")
    bars = [(baseline, "Doors open", STONE), (after, "Shop doors closed", ROUTE),
            (strict, "Domestic or circulation spaces only", "#174c47")]
    for y, (value, label, color) in zip((2, 1, 0), bars):
        text(ax, -.03*total, y, label, 11.2, ha="right")
        ax.barh(y, total, height=.39, color=GRAY)
        ax.barh(y, value, height=.39, color=color)
        text(ax, 1.045*total, y, f"{value}", 14, color, fontweight="bold")

    fig.text(.039, .070,
             "Measured from static map rooms, ordinary doors and complete stairs. "
             "Room labels describe spaces. Occupancy and tenancy are unmeasured.",
             fontsize=10, color=MUTED)
    fig.savefig(output, dpi=160, facecolor=PAPER, metadata={"Software": "Matplotlib"})
    plt.close(fig)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("report", type=Path, help="Aggregate JSON from mixed_use_after_hours.py")
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    draw(json.loads(args.report.read_text(encoding="utf-8")), args.output)
