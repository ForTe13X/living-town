"""Draw a streamed motel parcel and two furnished rooms from the motel_floor_plan export."""

import argparse
import csv
from collections import Counter, defaultdict
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.collections import LineCollection, PatchCollection
from matplotlib.patches import Circle, Polygon, Rectangle

PAPER = "#f7f5ef"
INK = "#24383c"
SUBTLE = "#576768"
ACCENT = "#934b32"
DOOR = "#a94f2b"
WINDOW = "#36808a"
FLOOR = {
    "Guest": "#e5d5ae",
    "Bath": "#a7cbd0",
    "Reception": "#d1b3a7",
    "Office": "#d8c4bd",
    "Staff": "#c7b8c7",
    "Storage": "#c7b8c7",
    "Forecourt": "#d5d5cc",
    "Walkway": "#efebe0",
    "ServiceYard": "#cbd6c9",
    "Road": "#aeb5b2",
}
FIXTURE = {
    "Cot": "#486e66",
    "Chair": "#92684e",
    "Table": "#a17a53",
    "Lamp": "#b38931",
    "Shelf": "#736d7e",
    "Counter": "#566c78",
}
DIRECTIONS = ((0, -1), (1, 0), (0, 1), (-1, 0))


def rows(directory, filename):
    with (directory / filename).open(newline="", encoding="utf-8-sig") as stream:
        return list(csv.DictReader(stream))


def point(row, prefix=""):
    return int(row[prefix + "x"]), int(row[prefix + "y"])


def segment(a, b):
    x, y = (a[0] + b[0]) / 2, (a[1] + b[1]) / 2
    return (
        [(x, y - 0.5), (x, y + 0.5)] if a[0] != b[0] else [(x - 0.5, y), (x + 0.5, y)]
    )


def colors(ax, cells):
    per_color = defaultdict(list)
    for (x, y), kind in cells.items():
        per_color[kind].append(Rectangle((x - 0.5, y - 0.5), 1, 1))
    for kind, patches in per_color.items():
        ax.add_collection(
            PatchCollection(patches, facecolor=FLOOR[kind], edgecolor="none", zorder=1)
        )


def walls(ax, edges, project, mask=None, enlarged=False):
    lines = defaultdict(list)
    for a, b, kind in edges:
        if mask is None or a in mask or b in mask:
            lines[kind].append(segment(project(a), project(b)))
    for name, color, width in (
        ("Wall", INK, 1.2 if enlarged else 0.54),
        ("Window", WINDOW, 2.6 if enlarged else 1.3),
        ("Door", DOOR, 2.8 if enlarged else 1.55),
    ):
        ax.add_collection(
            LineCollection(
                lines[name], colors=color, linewidths=width, capstyle="butt", zorder=4
            )
        )


def fixture(ax, center, role, forward, scale=1):
    x, y = center
    fx, fy = forward

    def at(u, v):
        return (x + scale * (u * fy + v * fx), y + scale * (-u * fx + v * fy))

    def block(w, h, u=0, v=0, fill=None):
        verts = [
            at(u + du * w / 2, v + dv * h / 2)
            for du, dv in [(-1, -1), (-1, 1), (1, 1), (1, -1)]
        ]
        ax.add_patch(
            Polygon(
                verts,
                closed=True,
                facecolor=fill or FIXTURE[role],
                edgecolor="none",
                zorder=5,
            )
        )

    if role == "Cot":
        block(0.68, 0.9)
        block(0.51, 0.19, v=-0.25, fill="#e3e8d9")
        block(0.66, 0.06, v=0.17, fill="#79998c")
    elif role == "Counter":
        block(0.84, 0.51)
        ax.add_patch(
            Circle(
                at(0, 0.02),
                scale * 0.13,
                facecolor="#d5e4df",
                edgecolor="none",
                zorder=6,
            )
        )
    elif role == "Chair":
        block(0.48, 0.51)
        block(0.58, 0.12, v=-0.22, fill="#5b4d48")
    elif role == "Table":
        block(0.73, 0.67)
    elif role == "Shelf":
        block(0.85, 0.43)
        for u in (-0.24, 0, 0.24):
            block(0.045, 0.28, u=u, fill="#dad4db")
    elif role == "Lamp":
        ax.add_patch(
            Circle(
                (x, y),
                scale * 0.23,
                facecolor=FIXTURE[role],
                edgecolor=INK,
                linewidth=0.6,
                zorder=5,
            )
        )
        ax.add_patch(
            Circle(
                (x, y), scale * 0.09, facecolor="#fcf2d2", edgecolor="none", zorder=6
            )
        )


def dimension(ax, a, b, label, offset, text_offset=0):
    ax.annotate(
        "",
        xy=b,
        xytext=a,
        arrowprops={
            "arrowstyle": "|-|",
            "lw": 0.75,
            "color": SUBTLE,
            "shrinkA": 0,
            "shrinkB": 0,
        },
        zorder=8,
    )
    if a[1] == b[1]:
        ax.text(
            (a[0] + b[0]) / 2,
            a[1] + offset,
            label,
            ha="center",
            va="bottom",
            color=SUBTLE,
            fontsize=8,
            backgroundcolor=PAPER,
            zorder=9,
        )
    else:
        ax.text(
            a[0] + offset,
            (a[1] + b[1]) / 2 + text_offset,
            label,
            ha="right",
            va="center",
            rotation=90,
            color=SUBTLE,
            fontsize=8,
            backgroundcolor=PAPER,
            zorder=9,
        )


def load(directory):
    site = rows(directory, "site.csv")[0]
    cells = {point(r): r for r in rows(directory, "cells.csv")}
    edges = [
        ((int(r["ax"]), int(r["ay"])), (int(r["bx"]), int(r["by"])), r["kind"])
        for r in rows(directory, "edges.csv")
    ]
    return (
        site,
        cells,
        edges,
        rows(directory, "guests.csv"),
        rows(directory, "parking.csv"),
    )


def pick_guests(guests, cells):
    def furniture_counts(g):
        return Counter(
            r["fixture"]
            for r in cells.values()
            if r["row"] == g["row"] and r["bay"] == g["bay"] and r["fixture"]
        )

    front = [g for g in guests if g["row"] == "0"]
    rear = [g for g in guests if g["row"] == "1"]

    def distinct(pair):
        a, b = pair
        x, y = furniture_counts(a), furniture_counts(b)
        return (
            a["occupied_dressing"] == "false" and b["occupied_dressing"] == "true",
            sum((x - y).values()) + sum((y - x).values()),
            a["furnishing"] != b["furnishing"],
        )

    return max(((a, b) for a in front for b in rear), key=distinct)


def bay_projection(members, project, row):
    points = [project(p) for p in members]
    xx, yy = zip(*points, strict=True)
    x0, y0 = min(xx), min(yy) if row == "0" else max(yy)
    direction = 1 if row == "0" else -1

    def detail(point):
        x, y = project(point)
        return x - x0, (y - y0) * direction

    return detail


def draw(directory, out):
    site, cells, edges, guests, parking = load(directory)
    chosen = pick_guests(guests, cells)
    ref = point(site, "entrance_")
    dx, dy = point(site, "inward_")

    def project(p):
        x, y = p[0] - ref[0], p[1] - ref[1]
        return x * abs(dy) + y * abs(dx), x * dx + y * dy

    def label(
        fig, x, y, txt, size, weight="normal", color=INK, family="DejaVu Sans", **kw
    ):
        fig.text(
            x, y, txt, fontsize=size, weight=weight, color=color, family=family, **kw
        )

    fig = plt.figure(figsize=(15.6, 9), facecolor=PAPER)
    label(
        fig, 0.045, 0.925, "An exterior-access motor court", 30, family="DejaVu Serif"
    )
    label(
        fig,
        0.046,
        0.878,
        f"Seed {site['seed']}    ·    Regional {site['road'].lower()}    ·    Reception ({ref[0]:,}, {ref[1]:,})",
        12,
        color=SUBTLE,
    )
    fig.add_artist(
        plt.Line2D(
            [0.045, 0.955],
            [0.847, 0.847],
            transform=fig.transFigure,
            color="#b1bbb2",
            lw=0.8,
        )
    )
    label(fig, 0.045, 0.803, "Parcel and street access", 16, weight="bold")
    label(fig, 0.58, 0.803, "Inside two guest bays", 16, weight="bold")
    ax = fig.add_axes([0.032, 0.218, 0.51, 0.535])
    ax.set_aspect("equal")
    ax.axis("off")
    projected = {project(p): r["use"] for p, r in cells.items()}
    colors(ax, projected)
    walls(ax, edges, project)
    for rec in parking:
        lo = point(rec, "min_")
        hi = point(rec, "max_")
        p, q = project(lo), project((hi[0] - 1, hi[1] - 1))
        x0, y0 = min(p[0], q[0]) - 0.5, min(p[1], q[1]) - 0.5
        ax.add_patch(
            Rectangle(
                (x0, y0),
                abs(q[0] - p[0]) + 1,
                abs(q[1] - p[1]) + 1,
                facecolor="none",
                edgecolor="#f7f8f0",
                linewidth=0.9,
                zorder=3,
            )
        )
    indoor = [
        p
        for p, kind in projected.items()
        if kind in {"Guest", "Bath", "Staff", "Storage", "Office", "Reception"}
    ]
    xs, ys = zip(*indoor)
    left, right = min(xs) - 0.5, max(xs) + 0.5
    bottom, top = min(ys) - 0.5, max(ys) + 0.5
    dimension(
        ax,
        (left, top + 4.8),
        (right, top + 4.8),
        f"{int(right - left)} tiles of indoor frontage",
        0.4,
    )
    dimension(
        ax, (left - 3, bottom), (left - 3, top), f"{int(top - bottom)} tiles", -0.55
    )
    for group in ("Reception", "Office", "Storage", "Staff"):
        tiles = [p for p, k in projected.items() if k == group]
        cx = sum(p[0] for p in tiles) / len(tiles)
        cy = sum(p[1] for p in tiles) / len(tiles)
        ax.text(
            cx, cy, group, ha="center", va="center", fontsize=6, color=INK, zorder=8
        )
    parking_points = [
        project(corner)
        for stall in parking
        for corner in (
            point(stall, "min_"),
            (int(stall["max_x"]) - 1, int(stall["max_y"]) - 1),
        )
    ]
    if parking_points:
        cx = (min(p[0] for p in parking_points) + max(p[0] for p in parking_points)) / 2
        cy = min(p[1] for p in parking_points) - 3.0
        ax.text(
            cx,
            cy,
            f"Motor court  ·  {len(parking)} stalls",
            ha="center",
            fontsize=8,
            weight="bold",
            color=INK,
            zorder=8,
        )
    # The separate road connectors are present in the regional paving, outside
    # the building envelope. Label their narrow sections just before the court.
    road_walk = [
        y for (x, y), use in projected.items() if x == 0 and use == "Walkway" and y < -3
    ]
    if road_walk:
        walk_y = (min(road_walk) - 3) / 2
        ax.text(
            -0.5,
            walk_y,
            "Footpath",
            rotation=90,
            ha="center",
            va="center",
            fontsize=6,
            color=INK,
            zorder=8,
        )
    drive = [
        (x, y) for (x, y), use in projected.items() if use == "Forecourt" and y < -3
    ]
    if drive:
        rows_by_y = defaultdict(list)
        for x, y in drive:
            rows_by_y[y].append(x)
        lanes = [(y, xs) for y, xs in rows_by_y.items() if len(xs) == 5]
        if lanes:
            y, xs = sorted(lanes)[len(lanes) // 2]
            cx = sum(xs) / len(xs)
            ax.annotate(
                "Driveway",
                xy=(cx, y),
                xytext=(cx + 8, y - 1),
                ha="left",
                va="center",
                fontsize=7,
                color=SUBTLE,
                arrowprops={"arrowstyle": "-", "color": SUBTLE, "lw": 0.65},
            )
    street = project(point(site, "street_"))
    ax.annotate(
        site["road"],
        xy=street,
        xytext=(street[0] + 4, street[1] - 1),
        fontsize=7.5,
        color=INK,
    )
    for mark, g in zip("AB", chosen):
        members = [
            project(p)
            for p, r in cells.items()
            if r["row"] == g["row"] and r["bay"] == g["bay"]
        ]
        xx, yy = zip(*members)
        ax.add_patch(
            Rectangle(
                (min(xx) - 0.5, min(yy) - 0.5),
                max(xx) - min(xx) + 1,
                max(yy) - min(yy) + 1,
                facecolor="none",
                edgecolor=ACCENT,
                lw=1.5,
                zorder=7,
            )
        )
        ax.text(
            (min(xx) + max(xx)) / 2,
            (min(yy) + max(yy)) / 2,
            mark,
            fontsize=9,
            ha="center",
            va="center",
            weight="bold",
            color="white",
            bbox={"boxstyle": "circle,pad=.20", "fc": ACCENT, "ec": "none"},
            zorder=8,
        )
    xx, yy = zip(*projected)
    ax.set_xlim(min(min(xx) - 0.5, left - 5), max(xx) + 1)
    ax.set_ylim(min(yy) - 1.2, top + 7.3)
    label(
        fig,
        0.047,
        0.183,
        f"{site['front_bays']} front bays and {site['rear_bays']} rear bays share the outdoor approach to reception.",
        10,
        color=SUBTLE,
    )

    for panel, (mark, g) in enumerate(zip("AB", chosen)):
        left_panel = 0.575 + panel * 0.204
        members = {
            p for p, r in cells.items() if r["row"] == g["row"] and r["bay"] == g["bay"]
        }
        detail = bay_projection(members, project, g["row"])
        role = {detail(p): cells[p]["use"] for p in members}
        counts = Counter(role.values())
        floor = fig.add_axes([left_panel, 0.267, 0.161, 0.443])
        floor.set_aspect("equal")
        floor.axis("off")
        colors(floor, role)
        grid = [[(x - 0.5, y - 0.5), (x + 0.5, y - 0.5)] for x, y in role]
        grid += [[(x - 0.5, y - 0.5), (x - 0.5, y + 0.5)] for x, y in role]
        floor.add_collection(
            LineCollection(grid, colors="#f5f4e9", linewidths=0.55, zorder=2)
        )
        walls(floor, edges, detail, members, True)
        for p in members:
            item = cells[p]
            if not item["fixture"]:
                continue
            d = DIRECTIONS[int(item["facing"])]
            x, y = detail(p)
            fx, fy = detail((p[0] + d[0], p[1] + d[1]))
            fixture(floor, (x, y), item["fixture"], (fx - x, fy - y))
        for outer, inner in (("outside_", "entrance_"), ("approach_", "bath_")):
            a = detail(point(g, outer))
            b = detail(point(g, inner))
            floor.annotate(
                "",
                xy=b,
                xytext=a,
                arrowprops={
                    "arrowstyle": "-|>",
                    "color": DOOR,
                    "lw": 1.7,
                    "mutation_scale": 9,
                    "shrinkA": 2,
                    "shrinkB": 2,
                },
                zorder=7,
            )
        floor.set_xlim(-0.9, 3.9)
        floor.set_ylim(-1.4, 8.8)
        label(
            fig,
            left_panel,
            0.747,
            f"{mark}   {'Front' if g['row'] == '0' else 'Rear'} bay {int(g['bay']) + 1}",
            13,
            weight="bold",
        )
        label(
            fig,
            left_panel,
            0.719,
            "Occupied dressing"
            if g["occupied_dressing"] == "true"
            else "Standard dressing",
            10,
            color=SUBTLE,
        )
        label(fig, left_panel, 0.233, "4 × 9 tiles", 12, weight="bold")
        label(
            fig,
            left_panel,
            0.205,
            f"{counts['Guest']} guest  +  {counts['Bath']} bath",
            10,
            color=SUBTLE,
        )

    fig.add_artist(
        plt.Line2D(
            [0.045, 0.955],
            [0.15, 0.15],
            transform=fig.transFigure,
            color="#b1bbb2",
            lw=0.8,
        )
    )
    for x, k, name in [
        (0.046, "Guest", "Guest room"),
        (0.151, "Bath", "Bath"),
        (0.226, "Reception", "Reception / office"),
        (0.373, "Staff", "Service rooms"),
        (0.496, "Walkway", "Walkway"),
        (0.596, "Forecourt", "Motor court"),
    ]:
        fig.add_artist(
            Rectangle(
                (x, 0.098),
                0.011,
                0.018,
                transform=fig.transFigure,
                facecolor=FLOOR[k],
                edgecolor=SUBTLE,
                lw=0.5,
            )
        )
        label(fig, x + 0.016, 0.099, name, 9, color=INK)
    for x, k, col, txt in [
        (0.707, "Door", DOOR, "Door and crossing"),
        (0.868, "Window", WINDOW, "Window"),
    ]:
        fig.add_artist(
            plt.Line2D(
                [x, x + 0.018],
                [0.107, 0.107],
                transform=fig.transFigure,
                color=col,
                lw=2,
            )
        )
        label(fig, x + 0.024, 0.099, txt, 9, color=INK)
    ax_key = fig.add_axes([0.045, 0.036, 0.9, 0.04])
    ax_key.set_xlim(0, 62)
    ax_key.set_ylim(0, 1)
    ax_key.axis("off")
    for ix, (k, name) in enumerate(
        [
            ("Cot", "Bed"),
            ("Lamp", "Lamp"),
            ("Chair", "Chair"),
            ("Table", "Table"),
            ("Shelf", "Shelf"),
            ("Counter", "Bath counter"),
        ]
    ):
        pos = 1 + ix * 10.1
        fixture(ax_key, (pos, 0.5), k, (0, 1), 0.75)
        ax_key.text(pos + 1.0, 0.5, name, fontsize=9, color=INK, va="center")
    fig.savefig(out, dpi=160, facecolor=PAPER)
    plt.close(fig)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("export", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    draw(args.export, args.output)
