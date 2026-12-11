"""Draw the streamed shop plans and the street-to-bedroom walks recorded by Bevy.

Pass the shop_floor_plan CSV, the side/frontage/business shop-flat-tour JSON files
in that order, then the output PNG. Each tour must match its generated building.
"""

import argparse
import csv
import json
from collections import defaultdict
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import itertools

from matplotlib import patheffects
from matplotlib import pyplot as plt
from matplotlib.collections import PatchCollection
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle

PAPER, INK = "#f9f8f3", "#20383b"
WALK, STOP, PRIVATE = "#007c73", "#ad482b", "#703a77"
COLORS = {
    "Wall": "#485656",
    "Door": "#f7f3df",
    "Retail": "#efd5b1",
    "Storage": "#d4c2aa",
    "Living": "#c0d7c5",
    "Rest": "#c9d5eb",
    "Bath": "#afcdd7",
    "Kitchen": "#edd1ad",
    "Circulation": "#e7e4ce",
    "Deck": "#b4dfd9",
    "Pavement": "#dee1db",
    "Grass": "#e7ebdf",
    "Road": "#c0c6c1",
    "Opening": "#e3ebe7",
    "OtherBuilding": "#bec2bc",
}
ROOM_LABELS = {
    "Retail": "Sales",
    "Storage": "Stock",
    "Rest": "Bedroom",
    "Living": "Living",
    "Kitchen": "Kitchen",
    "Bath": "Bath",
}


def read_floors(path):
    floors = defaultdict(dict)
    with path.open(encoding="utf-8-sig", newline="") as source:
        for r in csv.DictReader(source):
            site = (int(r["seed"]), int(r["shop_x"]), int(r["shop_y"]))
            key = int(r["x"]), int(r["y"]), int(r["level"])
            r["marks"] = set(r["marks"].split("|")) - {""}
            if key in floors[site]:
                raise ValueError("Duplicate cell in this floor export")
            floors[site][key] = r
    return floors


def position(value):
    return value["point"]["x"], value["point"]["y"], value["level"]


def recorded_walk(plan, tour):
    tested = [
        op
        for op in tour["operations"]
        if op["type"] == "street-to-stair" and not op["businessOpen"]
    ]
    after_close = tested[0]["reachable"]
    successful_start = position(tested[0]["from"])
    positions = [position(item) for item in tour["positions"]]
    lower, upper, bed = map(position, (tour["lower"], tour["upper"], tour["bed"]))
    up_index = next(
        i
        for i, p in enumerate(positions)
        if i and p == upper and positions[i - 1] == lower
    )
    arrival = positions.index(successful_start)
    departure = max(
        i for i, p in enumerate(positions[:up_index]) if p == successful_start
    )
    stop = positions.index(bed, up_index)
    walk = positions[: arrival + 1] + positions[departure + 1 : stop + 1]
    shop = tour["business"]["x"], tour["business"]["y"], 0
    flat = position(tour["flatDoor"])
    if any(
        p not in plan or plan[p]["kind"] in ("Wall", "Opening") or plan[p]["fixture"]
        for p in walk
    ):
        raise ValueError("Recorded walk does not fit the exported furnished floors")
    if (shop in walk) == after_close or flat not in walk or plan[bed]["kind"] != "Rest":
        raise ValueError(
            "Recorded swing-door state or destination disagrees with the floor plan"
        )
    for a, b in itertools.pairwise(walk):
        if a[2] == b[2] and abs(a[0] - b[0]) + abs(a[1] - b[1]) > 1:
            raise ValueError("Missing ordinary movement samples")
        if a[2] != b[2] and (a, b) != (lower, upper):
            raise ValueError("Recorded storey change disagrees with the exported stair")
    return walk, after_close


def connected(points):
    left = set(points)
    while left:
        seed = min(left)
        left.remove(seed)
        part, stack = {seed}, [seed]
        while stack:
            x, y = stack.pop()
            for q in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]:
                if q in left:
                    left.remove(q)
                    part.add(q)
                    stack.append(q)
        yield part


def cell_labels(ax, fields, route, grade):
    for kind, name in ROOM_LABELS.items():
        candidates = {p for p, r in fields.items() if r["kind"] == kind}
        if not candidates:
            continue
        # Name each use once per floor; the tint also identifies disconnected bays.
        room = max(connected(candidates), key=len)
        cx = sum(x for x, _ in room) / len(room)
        cy = sum(y for _, y in room) / len(room)

        def score(p, room=room, cx=cx, cy=cy):
            x, y = p
            span = sum((x + i, y) in room for i in (-2, -1, 1, 2))
            route_distance = min((abs(x - u) + abs(y - v) for u, v in route), default=6)
            return (
                span,
                min(2.0, route_distance)
                - 0.25 * abs(y - cy)
                - 0.24 * abs(x - cx)
                - 0.5 * bool(fields[p]["fixture"]),
                -y,
                -x,
            )

        p = max(room, key=score)
        label = ax.text(
            *p,
            name,
            color=INK,
            ha="center",
            va="center",
            fontsize=9.6 if grade else 9.2,
            fontweight="semibold",
            zorder=9,
        )
        label.set_path_effects(
            [patheffects.withStroke(linewidth=2.6, foreground=COLORS[kind])]
        )


def draw_floor(ax, fields, path, stairs, horizontal, after_close, grade, span):
    palette = defaultdict(list)
    for (x, y), r in fields.items():
        kind = r["kind"]
        if "exterior" in r["marks"] and kind == "Circulation":
            kind = "Deck"
        palette[COLORS.get(kind, "#dfe3df")].append(Rectangle((x - 0.5, y - 0.5), 1, 1))
    for color, tiles in palette.items():
        ax.add_collection(
            PatchCollection(tiles, facecolor=color, edgecolor="none", zorder=1)
        )

    furniture = []
    for (x, y), r in fields.items():
        if r["fixture"]:
            size = (
                (0.64, 0.38)
                if r["fixture"] in ("Shelf", "Counter", "Cot")
                else (0.40, 0.40)
            )
            furniture.append(Rectangle((x - size[0] / 2, y - size[1] / 2), *size))
        if r["kind"] == "Door":
            # Keep a small threshold stroke visible even in a one-metre partition.
            left = fields.get((x - 1, y), {}).get("kind") == "Wall"
            right = fields.get((x + 1, y), {}).get("kind") == "Wall"
            if left or right:
                ax.plot(
                    [x - 0.45, x + 0.45], [y, y], color="#96754c", lw=1.15, zorder=2
                )
            else:
                ax.plot(
                    [x, x], [y - 0.45, y + 0.45], color="#96754c", lw=1.15, zorder=2
                )
        if "tread" in r["marks"] and (grade or r["kind"] == "Opening"):
            for shift in (-0.25, 0.17):
                if horizontal:
                    a, b = ([x + shift, x + shift], [y - 0.48, y + 0.48])
                else:
                    a, b = ([x - 0.48, x + 0.48], [y + shift, y + shift])
                ax.plot(a, b, color="#637573", lw=0.8, zorder=2)
    ax.add_collection(
        PatchCollection(furniture, facecolor="#6e7570", edgecolor="none", zorder=3)
    )

    door = next((p for p, r in fields.items() if "shop" in r["marks"]), None)
    route = path

    def stroke(points, color, style="-"):
        if len(points) < 2:
            return
        xs, ys = zip(*points)
        ax.plot(xs, ys, color=PAPER, lw=3.5, zorder=4, solid_capstyle="round")
        ax.plot(xs, ys, color=color, lw=2, ls=style, zorder=5, solid_capstyle="round")

    if after_close:
        stroke(route, WALK)
    elif grade:
        split = route.index(door)
        stroke(route[: split + 1], WALK)
        stroke(route[split:], STOP, (0, (2.3, 1.6)))
    else:
        stroke(route, STOP, (0, (2.3, 1.6)))
    if grade:
        # Runtime changes elevation between the actual feet and upper landing.
        ax.annotate(
            "",
            xy=stairs[1],
            xytext=stairs[0],
            arrowprops={
                "arrowstyle": "-|>",
                "lw": 1.7,
                "color": WALK if after_close else STOP,
                "mutation_scale": 10,
                "linestyle": "-" if after_close else "--",
                "shrinkA": 0,
                "shrinkB": 1,
            },
            zorder=6,
        )
        ax.plot(*route[0], marker="o", ms=4.6, mec=PAPER, mfc=WALK, zorder=6)
        ax.plot(*door, marker="x", ms=7, mew=1.85, color=STOP, zorder=8)
    else:
        ax.plot(
            *route[-1],
            marker="o",
            ms=5.0,
            mec=PAPER,
            mfc=WALK if after_close else STOP,
            zorder=8,
        )
        threshold = next(p for p, r in fields.items() if "private" in r["marks"])
        ax.add_patch(
            Rectangle(
                (threshold[0] - 0.46, threshold[1] - 0.46),
                0.92,
                0.92,
                fill=False,
                edgecolor=PRIVATE,
                lw=2.1,
                zorder=8,
            )
        )
    cell_labels(ax, fields, route, grade)
    ax.set(xlim=span[:2], ylim=span[2:], aspect="equal")
    ax.set_axis_off()


def draw(plans, tours, output):
    fig = plt.figure(figsize=(13.1, 11.6), facecolor=PAPER)
    fig.text(
        0.044,
        0.954,
        "Three shop flats in plan",
        fontsize=28,
        color=INK,
        fontweight="bold",
    )
    fig.text(
        0.045,
        0.912,
        "Two storeys at the seed-42 sites visited in Bevy. All six plans share the same metre scale.",
        fontsize=12.4,
        color=INK,
    )
    names = ["Side stair", "Stair along the frontage", "Stair through the sales floor"]
    panels = []
    for j, tour in enumerate(tours):
        door = tour["business"]
        plan = plans[tour["seed"], door["x"], door["y"]]
        walk, after_close = recorded_walk(plan, tour)
        if after_close != (j < 2) or bool(tour["frontageStair"]) != (j == 1):
            raise ValueError(
                "Supply side, frontage and business-dependent tours in that order"
            )
        facing = int(next(iter(plan.values()))["facing"])
        x0 = min(x for (x, _, z), r in plan.items() if z == 0 and r["kind"] == "Wall")
        x1 = max(x for (x, _, z), r in plan.items() if z == 0 and r["kind"] == "Wall")
        origin = (x0 + x1) / 2

        def project(x, y, origin=origin, front=door["y"], direction=facing):
            return x - origin, (y - front) * direction

        floors = [
            {project(x, y): r for (x, y, z), r in plan.items() if z == level}
            for level in (0, 1)
        ]
        paths = [[project(x, y) for x, y, z in walk if z == level] for level in (0, 1)]
        endpoints = [project(*position(tour[key])[:2]) for key in ("lower", "upper")]
        panels.append((floors, paths, endpoints, after_close))
    coords = [p for fields, _, _, _ in panels for p in fields[0]]
    extent = (
        -max(abs(x) for x, _ in coords) - 0.85,
        max(abs(x) for x, _ in coords) + 0.85,
        min(y for _, y in coords) - 0.8,
        max(y for _, y in coords) + 0.8,
    )
    for j, (floors, paths, stairs, after_close) in enumerate(panels):
        left = 0.064 + j * 0.310
        fig.text(
            left + 0.14,
            0.841,
            names[j],
            fontsize=15,
            fontweight="bold",
            color=INK,
            ha="center",
        )
        description = (
            "Shop stays shut" if after_close else "Reopens the shop to reach the stair"
        )
        fig.text(
            left + 0.14,
            0.811,
            description,
            fontsize=10.4,
            color=WALK if after_close else STOP,
            ha="center",
        )
        for level, (bottom, height) in enumerate([(0.490, 0.290), (0.169, 0.290)]):
            ax = fig.add_axes((left, bottom, 0.282, height))
            draw_floor(
                ax,
                floors[level],
                paths[level],
                stairs,
                stairs[0][1] == stairs[1][1],
                after_close,
                level == 0,
                extent,
            )
            if j == 0 and level == 1:
                # The same axes limits and physical aspect apply to every plan.
                x, y = extent[0] + 1, extent[2] + 1.3
                ax.plot([x, x + 5], [y, y], color=INK, lw=2)
                ax.plot(
                    [x, x + 5], [y, y], linestyle="none", marker="|", ms=5, color=INK
                )
                ax.text(
                    x + 2.5,
                    y + 0.38,
                    "5 m",
                    color=INK,
                    ha="center",
                    va="bottom",
                    fontsize=8,
                )
    for y, label in ((0.63, "GROUND"), (0.31, "UPPER")):
        fig.text(
            0.035,
            y,
            label,
            rotation=90,
            ha="center",
            va="center",
            fontsize=11.4,
            fontweight="bold",
            color=INK,
        )
    fig.add_artist(
        Line2D(
            [0.055, 0.960],
            [0.475, 0.475],
            transform=fig.transFigure,
            color="#c5ccc5",
            lw=0.8,
        )
    )
    handles = [
        Line2D([], [], color=WALK, lw=2.6, label="Walk with shop closed"),
        Line2D([], [], color=STOP, lw=2, ls="--", label="Walk after reopening"),
        Line2D(
            [],
            [],
            color=STOP,
            marker="x",
            lw=0,
            ms=7,
            mew=2,
            label="Shop door at closure",
        ),
        Patch(facecolor=PAPER, edgecolor=PRIVATE, lw=1.8, label="Private flat door"),
        Patch(
            facecolor=COLORS["Deck"], edgecolor="none", label="Outdoor stair or landing"
        ),
        Patch(facecolor="#6e7570", edgecolor="none", label="Fixture"),
    ]
    fig.legend(
        handles=handles,
        ncol=3,
        loc="center",
        bbox_to_anchor=(0.51, 0.105),
        frameon=False,
        fontsize=10.1,
        handlelength=2.5,
        columnspacing=3,
    )
    fig.text(
        0.056,
        0.038,
        "Lines follow recorded player steps from street to bedroom. The stair arrow links the floors. Closing the purple doorway isolates each bedroom.",
        fontsize=9.5,
        color=INK,
    )
    fig.savefig(output, dpi=170, facecolor=PAPER, metadata={"Software": "Matplotlib"})
    plt.close(fig)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cells", type=Path)
    parser.add_argument("tours", type=Path, nargs=3)
    parser.add_argument("figure", type=Path)
    args = parser.parse_args()
    draw(
        read_floors(args.cells),
        [json.loads(p.read_text(encoding="utf-8")) for p in args.tours],
        args.figure,
    )
