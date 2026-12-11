"""Plot a paired v33/v34 shop_floor_plan --street-block export and its actual two routes.

Pass the two versioned one-site CSV exports, followed by the PNG destination.
The small-multiple plans share a metre scale and point north. Dashed lines
trace the shortest external walk from a sales door; solid lines start on a
connected road or continue from the upper landing to a furnished bedroom.
"""

import argparse
from itertools import pairwise
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import numpy as np
from draw_shop_floor_plans import (
    COLORS,
    INK,
    PAPER,
    PRIVATE,
    STOP,
    WALK,
    draw_floor,
    read_floors,
)
from matplotlib import pyplot as plt
from matplotlib.colors import to_rgb
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle

STREET = "#376783"
DASH = "#ae672e"
BLOCK = "#a8afa7"


def route(fields, prefix):
    values = sorted(
        (int(mark[len(prefix) :]), p)
        for p, r in fields.items()
        for mark in r["marks"]
        if mark.startswith(prefix)
    )
    if [n for n, _ in values] != list(range(len(values))) or not values:
        raise ValueError(f"Missing or repeated steps in {prefix}")
    out = [p for _, p in values]
    if any(abs(a[0] - b[0]) + abs(a[1] - b[1]) != 1 for a, b in pairwise(out)):
        raise ValueError(f"Walk leaves cardinal footprint in {prefix}")
    return out


def marked(fields, mark):
    (p,) = [p for p, r in fields.items() if mark in r["marks"]]
    return p


def plans(path):
    sites = read_floors(path)
    if len(sites) != 1:
        raise ValueError("Supply one-site exports")
    (seed, x0, y0), values = next(iter(sites.items()))
    floors = [
        {(x - x0, y0 - y): r for (x, y, z), r in values.items() if z == level}
        for level in (0, 1)
    ]
    grade, upper = floors
    walks = [route(grade, "road:"), route(grade, "sales:"), route(upper, "bed:")]
    lower = marked(grade, "lower")
    landing = marked(upper, "upper")
    if walks[0][-1] != lower or walks[1][-1] != lower or walks[2][0] != landing:
        raise ValueError("Route endpoints differ from the exported flight")
    if (
        grade[walks[0][0]]["kind"] not in ("Road", "Bridge")
        or upper[walks[2][-1]]["kind"] != "Rest"
    ):
        raise ValueError("Unexpected road origin or bedroom destination")
    if any(
        grade[p]["kind"] in ("Retail", "Storage", "Door", "OtherBuilding", "Wall")
        for p in walks[0] + walks[1]
    ):
        raise ValueError("An outdoor route goes through a closed shop or neighbor")
    return (seed, x0, y0), floors, walks, (lower, landing)


def extent(points, padding):
    x, y = zip(*points)
    return min(x) - padding, max(x) + padding, min(y) - padding, max(y) + padding


def line(ax, points, color, width=2, ls="-", z=7):
    x, y = zip(*points)
    ax.plot(x, y, color=PAPER, lw=width + 1.6, zorder=z, solid_capstyle="round")
    ax.plot(x, y, color=color, ls=ls, lw=width, zorder=z + 1, solid_capstyle="round")


def scale(ax, x, y, m):
    ax.plot([x, x + m], [y, y], color=INK, lw=1.8, marker="|", ms=5, zorder=15)
    ax.text(
        x + m / 2,
        y + 0.5,
        f"{m} m",
        color=INK,
        ha="center",
        va="bottom",
        fontsize=8,
        zorder=15,
    )


def block(ax, grade, walk, limits):
    bounds = extent(grade, 0)
    xs, xe, ys, ye = bounds
    bitmap = np.ones((ye - ys + 1, xe - xs + 1, 3))
    for (x, y), r in grade.items():
        kind = r["kind"]
        if kind == "OtherBuilding":
            color = BLOCK
        elif kind in ("Road", "Bridge"):
            color = "#9db1bb"
        elif kind in ("Room", "Wall", "Retail", "Storage", "Circulation", "Door"):
            color = "#567970"
        else:
            color = COLORS.get(kind, "#e1e8dd")
        bitmap[y - ys, x - xs] = to_rgb(color)
    ax.imshow(
        bitmap,
        origin="lower",
        extent=(xs - 0.5, xe + 0.5, ys - 0.5, ye + 0.5),
        interpolation="nearest",
    )
    x0, x1, y0, y1 = limits
    ax.add_patch(
        Rectangle(
            (x0, y0),
            x1 - x0,
            y1 - y0,
            linewidth=1.8,
            fill=False,
            edgecolor=STOP,
            zorder=4,
        )
    )
    line(ax, walk, WALK, 1.9)
    scale(ax, xs + 3, ys + 4, 20)
    ax.annotate(
        "N",
        xy=(xe - 4, ye - 4),
        xytext=(xe - 4, ye - 13),
        arrowprops={"arrowstyle": "-|>", "lw": 1.05, "color": INK},
        color=INK,
        fontsize=8,
        ha="center",
    )
    ax.set(xlim=(xs - 0.5, xe + 0.5), ylim=(ys - 0.5, ye + 0.5), aspect="equal")
    ax.set_axis_off()


def render(before, after, out):
    addr, old, oldwalk, oldstairs = plans(before)
    other, new, newwalk, newstairs = plans(after)
    if addr != other:
        raise ValueError("The two exports must show the same seed and parcel")
    whole = [(old, oldwalk, oldstairs), (new, newwalk, newstairs)]
    occupied = {
        p
        for floor, walk, _ in whole
        for p, r in floor[0].items()
        if r["kind"] == "Wall"
    }
    # Bring the actual road edge on the sales-facing side into the common view.
    nearest_to_sales = min(
        (p for p, r in new[0].items() if r["kind"] in ("Road", "Bridge")),
        key=lambda p: abs(p[0] - newwalk[1][0][0]) + abs(p[1] - newwalk[1][0][1]),
    )
    span = extent(
        occupied
        | set(oldwalk[0])
        | set(newwalk[0])
        | set(newwalk[1])
        | {nearest_to_sales},
        2.5,
    )
    fig = plt.figure(figsize=(13.5, 9.1), facecolor=PAPER)
    fig.text(
        0.045,
        0.946,
        "A shop flat at two intersecting streets",
        fontsize=25.5,
        color=INK,
        fontweight="bold",
    )
    fig.text(
        0.046,
        0.905,
        "Same seeded parcel and dwelling. A side street keeps the deeper stair close to a public road.",
        fontsize=12.2,
        color="#4c6362",
    )
    fig.text(0.045, 0.836, "Street block", fontsize=15.5, color=INK, fontweight="bold")
    fig.text(
        0.045, 0.809, "Actual grade occupancy · north up", fontsize=9.7, color="#566563"
    )
    block(fig.add_axes((0.044, 0.466, 0.285, 0.32)), new[0], newwalk[0], span)
    fig.text(
        0.046,
        0.413,
        "Shortest walks, metres",
        color=INK,
        fontsize=12.5,
        fontweight="bold",
    )
    fig.text(0.226, 0.373, "v33", ha="right", color=INK, fontsize=10, fontweight="bold")
    fig.text(0.304, 0.373, "v34", ha="right", color=INK, fontsize=10, fontweight="bold")
    metrics = [
        ("Road to stair foot", len(oldwalk[0]) - 1, len(newwalk[0]) - 1),
        ("Sales door to stair foot", len(oldwalk[1]) - 1, len(newwalk[1]) - 1),
        ("Foot behind sales door", abs(oldstairs[0][1]), abs(newstairs[0][1])),
    ]
    for i, (name, v0, v1) in enumerate(metrics):
        y = 0.340 - i * 0.045
        fig.text(0.046, y, name, color=INK, fontsize=10)
        fig.text(0.226, y, str(v0), ha="right", color=INK, fontsize=11)
        fig.text(
            0.304, y, str(v1), ha="right", color=INK, fontsize=11, fontweight="bold"
        )
    fig.text(
        0.046,
        0.154,
        "Red outline shows the floor-plan view.\nEach route follows passable one-metre cells.",
        linespacing=1.5,
        color="#506160",
        fontsize=9,
    )
    for col, (floors, walks, ends) in enumerate(whole):
        x = 0.374 + col * 0.319
        fig.text(
            x + 0.131,
            0.836,
            ["v33 · Side stair", "v34 · Rear-return stair"][col],
            ha="center",
            fontsize=15.4,
            color=INK,
            fontweight="bold",
        )
        for level, y in [(0, 0.48), (1, 0.128)]:
            ax = fig.add_axes((x, y, 0.267, 0.316))
            fields = {
                p: r
                for p, r in floors[level].items()
                if span[0] - 0.5 <= p[0] <= span[1] + 0.5
                and span[2] - 0.5 <= p[1] <= span[3] + 0.5
            }
            draw_floor(
                ax,
                fields,
                walks[0 if level == 0 else 2],
                ends,
                ends[0][1] == ends[1][1],
                True,
                level == 0,
                span,
            )
            for label in ax.texts:
                if label.get_text() in ("Bedroom", "Bath"):
                    u, v = label.get_position()
                    label.set_position(
                        (u + (-0.27 if label.get_text() == "Bedroom" else 0.28), v)
                    )
                    label.set_fontsize(8.3)
            if level == 0:
                line(ax, walks[1], DASH, 1.45, (0, (2, 1.7)), z=4)
                # The stair/road route is still visible where paths coincide.
                line(ax, walks[0], WALK, 1.7, z=5)
            if col == 0:
                fig.text(
                    x - 0.015,
                    y + 0.158,
                    ["GROUND", "UPPER"][level],
                    rotation=90,
                    ha="center",
                    va="center",
                    fontsize=9.5,
                    color="#536863",
                    fontweight="bold",
                )
            if level == 1 and col == 1:
                scale(ax, span[0] + 0.3, span[2] + 0.65, 5)
    legend = [
        Line2D([], [], color=WALK, lw=2.2, label="Road to stair / landing to bedroom"),
        Line2D([], [], color=DASH, lw=2, ls="--", label="Outside sales door to stair"),
        Line2D([], [], marker="x", color=STOP, ls="", label="Closed sales door"),
        Patch(facecolor="none", edgecolor=PRIVATE, lw=1.7, label="Private door"),
        Patch(facecolor=COLORS["Deck"], label="Outside stair / landing"),
    ]
    fig.legend(
        handles=legend,
        loc="lower center",
        bbox_to_anchor=(0.5, 0.048),
        frameon=False,
        ncol=5,
        fontsize=9,
        columnspacing=1.4,
    )
    fig.savefig(out, dpi=165, facecolor=PAPER, bbox_inches="tight", pad_inches=0.25)
    plt.close(fig)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("before", type=Path)
    p.add_argument("after", type=Path)
    p.add_argument("output", type=Path)
    a = p.parse_args()
    render(a.before, a.after, a.output)
