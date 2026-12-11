"""Render two exported studio floor plans and the six recorded walks for one funded site."""

import argparse
import csv
from collections import Counter
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import itertools

from draw_studio_floors import COLORS, INK, PAPER, draw
from matplotlib import pyplot as plt
from matplotlib.collections import LineCollection
from matplotlib.lines import Line2D
from matplotlib.patches import Patch
from studio_plan_audit import load

RECEIVER = (43571, -205167)
HALL = "#e7b95e"
ROAD = "#427778"
DONOR = "#874b30"
MUTED = "#52645f"


def label(fig, x, y, text, size, *, bold=False, color=INK):
    fig.text(
        x, y, text, color=color, fontsize=size, fontweight="bold" if bold else "normal"
    )


def plan_panel(fig, left, directory, version, name):
    site, floors, edges, _ = load(directory)
    door = int(site["door_x"]), int(site["door_y"])
    inward = int(site["inward_x"]), int(site["inward_y"])
    cells = floors[1]

    def project(point):
        x, y = point[0] - door[0], point[1] - door[1]
        return (y if inward[0] else x), x * inward[0] + y * inward[1]

    label(fig, left, 0.753, name, 15, bold=True)
    label(fig, left, 0.716, f"Generator v{version}", 10, color=MUTED)
    ax = fig.add_axes((left, 0.233, 0.24, 0.458))
    draw(ax, cells, edges[1], project)
    halls = sum(
        row["kind"] == "Circulation" and row["owner"] is None for row in cells.values()
    )
    label(fig, left, 0.185, f"{halls} m² of shared circulation", 12, bold=True)
    owners = {row["owner"] for row in cells.values() if row["owner"] is not None}
    private = sum(row["owner"] is not None for row in cells.values())
    return site, len(owners), private


def read_walks(ledger):
    routes = []
    with ledger.open(encoding="utf-8-sig", newline="") as source:
        for row in csv.DictReader(source):
            if (int(row["seed"]), int(row["entrance_x"]), int(row["entrance_y"])) != (
                101,
                *RECEIVER,
            ):
                continue
            route = [tuple(map(int, s.split(":"))) for s in row["route"].split("|")]
            old = int(row["old_x"]), int(row["old_y"])
            walk = int(row["walk_m"])
            distance = sum(
                abs(a - c) + abs(b - d) for (a, b), (c, d) in itertools.pairwise(route)
            )
            if old != route[0] or route[-1] != RECEIVER or distance != walk:
                raise ValueError(
                    f"Donor route does not match its ledger entry at {old}"
                )
            routes.append(
                (
                    int(row["units"]),
                    walk,
                    [(x - RECEIVER[0], y - RECEIVER[1]) for x, y in route],
                )
            )
    if len(routes) != 6 or sum(units for units, _, _ in routes) != 52:
        raise ValueError(
            "Expected all six donor buildings at the specified 52-home address"
        )
    return routes


def map_panel(fig, walks):
    ax = fig.add_axes((0.625, 0.240, 0.337, 0.448), facecolor=PAPER)
    # Draw coincident walks in position. The stroke distinguishes shared street segments.
    uses = Counter()
    for _, _, path in walks:
        for a, b in itertools.pairwise(path):
            if a[0] != b[0] and a[1] != b[1]:
                raise ValueError("A walk has a diagonal connection")
            dx = (b[0] > a[0]) - (b[0] < a[0])
            dy = (b[1] > a[1]) - (b[1] < a[1])
            while a != b:
                q = a[0] + dx, a[1] + dy
                uses[tuple(sorted((a, q)))] += 1
                a = q
    for shared in (False, True):
        edges = [e for e, n in uses.items() if (n > 1) == shared]
        ax.add_collection(
            LineCollection(
                edges, colors=ROAD, linewidths=3.8 if shared else 1.7, capstyle="round"
            )
        )

    for units, dist, route in walks:
        x, y = route[0]
        ax.scatter(
            x, y, s=180, facecolor=PAPER, edgecolor=DONOR, linewidth=1.7, zorder=5
        )
        ax.text(
            x,
            y,
            str(units),
            ha="center",
            va="center",
            color=DONOR,
            fontsize=8.4,
            fontweight="bold",
            zorder=6,
        )
        # Place the text toward the open side of each of the three street crossings.
        left = x < 0 or y == max(path[0][1] for _, _, path in walks)
        ax.annotate(
            f"{dist} m",
            (x, y),
            xytext=(-9 if left else 9, 1),
            textcoords="offset points",
            ha="right" if left else "left",
            va="center",
            fontsize=9,
            color=INK,
            bbox={"facecolor": PAPER, "edgecolor": "none", "pad": 0.5},
            zorder=6,
        )

    ax.scatter(
        0,
        0,
        s=155,
        facecolor="#214f54",
        edgecolor=PAPER,
        linewidth=1.25,
        marker="s",
        zorder=5,
    )
    ax.annotate(
        "52 homes",
        (0, 0),
        xytext=(10, 0),
        textcoords="offset points",
        va="center",
        fontsize=10,
        color="#214f54",
        fontweight="bold",
    )
    ax.set(
        xlim=(-100, 111),
        ylim=(-149, 167),
        aspect="equal",
        xticks=(-80, -40, 0, 40, 80),
        yticks=(-100, -50, 0, 50, 100, 150),
    )
    ax.set_axisbelow(True)
    ax.grid(color="#d8ddcf", linewidth=0.55)
    ax.spines[["top", "right"]].set_visible(False)
    for spine in ("bottom", "left"):
        ax.spines[spine].set_color("#acb8af")
    ax.tick_params(axis="both", length=2.5, labelsize=8, colors=MUTED)
    ax.set_xlabel("X offset from new entrance (m)", color=MUTED, fontsize=9)
    ax.set_ylabel("Y offset (m)", color=MUTED, fontsize=9)


def render(v27, v28, ledger, output):
    plt.rcParams.update({"font.family": "DejaVu Sans", "svg.fonttype": "none"})
    fig = plt.figure(figsize=(15.6, 8.1), facecolor=PAPER)
    label(fig, 0.040, 0.917, "Studio halls and a fixed housing budget", 27, bold=True)
    label(
        fig,
        0.042,
        0.866,
        "First upper storey at the same seed 42 address (51921, −212423).",
        12,
    )
    fig.add_artist(
        Line2D(
            [0.590, 0.590],
            [0.115, 0.795],
            transform=fig.transFigure,
            linewidth=0.85,
            color="#ccd2c4",
        )
    )

    common_colors = {
        "Circulation": HALL,
        "Reading": "#cfccd2",
        "Staff": "#cfccd2",
        "Storage": "#cfccd2",
    }
    original = {role: COLORS[role] for role in common_colors}
    COLORS.update(common_colors)
    try:
        a, n, private = plan_panel(fig, 0.043, v27, 27, "Longitudinal hall")
        b, m, other = plan_panel(fig, 0.317, v28, 28, "Branched galleries")
    finally:
        COLORS.update(original)
    if a != b or (n, private) != (m, other) or (n, private) != (14, 686):
        raise ValueError(
            "Expected the same site and private floor area in both generated plans"
        )

    label(
        fig,
        0.043,
        0.133,
        f"Each plan has {n} studios and {private} m² of private floor.",
        11,
    )
    label(
        fig,
        0.043,
        0.101,
        "Same scale and orientation. Street side is at the bottom.",
        9,
        color=MUTED,
    )
    keys = [
        Patch(facecolor=COLORS[k], edgecolor="none", label=v)
        for k, v in [("Living", "Living"), ("Kitchen", "Kitchen"), ("Bath", "Bath")]
    ]
    keys.extend(
        [
            Patch(facecolor=HALL, label="Shared hall"),
            Patch(facecolor=common_colors["Staff"], label="Other shared rooms"),
            Line2D([0], [0], color="#bc702c", lw=2.2, label="Door"),
            Line2D([0], [0], color="#427e8b", lw=2.2, label="Window"),
        ]
    )
    fig.legend(
        handles=keys,
        loc="lower left",
        bbox_to_anchor=(0.038, 0.035),
        frameon=False,
        ncol=7,
        fontsize=8.8,
        labelcolor=INK,
        columnspacing=1.2,
        handlelength=1.15,
    )

    walks = read_walks(ledger)
    label(fig, 0.615, 0.753, "Six buildings fund one new address", 15, bold=True)
    label(
        fig, 0.615, 0.716, "Seed 101  ·  new entrance (43571, −205167)", 10, color=MUTED
    )
    map_panel(fig, walks)
    label(
        fig,
        0.615,
        0.152,
        "Circles give the homes in each retired building.",
        10.5,
        bold=True,
    )
    label(fig, 0.615, 0.111, "Walk lengths follow the actual door-to-door routes.", 10)
    label(
        fig, 0.615, 0.077, "Heavier lines carry multiple routes on the same street.", 10
    )
    fig.savefig(output, dpi=160, facecolor=PAPER)
    plt.close(fig)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    for name in ("v27", "v28", "ledger", "output"):
        cli.add_argument(name, type=Path)
    args = cli.parse_args()
    render(args.v27, args.v28, args.ledger, args.output)
