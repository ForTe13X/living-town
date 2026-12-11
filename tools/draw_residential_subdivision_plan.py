"""Plot matched v132/v133 residential suite exports at a common metre scale."""

import argparse
from collections import defaultdict
import csv
from math import cos, pi, sin
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle
from matplotlib.patheffects import withStroke

from draw_bedroom_plans import item
from draw_domestic_bath_plan import boundary, point


PAPER = "#f9f7ef"
INK = "#273c45"
MUTED = "#556a74"
GLASS = "#31858d"
PARTITION = "#945632"
GATE = "#b76c28"
WALK = "#386b99"
STOCK = "#3a755d"
PAD = "#a4783d"
SUBROOM = {
    "Unpartitioned": "#eae7da",
    "Sleeping": "#dbe4eb",
    "Dressing": "#ead4ac",
    "Flex": "#dce4cd",
}
SYMBOLS = {"Bed": "B", "Cot": "B", "Shelf": "S", "Chair": "C", "Table": "T", "Lamp": "L",
           "Nightstand": "N", "Wardrobe": "W", "Hanging bay": "H"}
FIELDS = ("record", "seed", "version", "building_x", "building_y", "level",
          "anchor_x", "anchor_y", "label", "x", "y", "to_x", "to_y", "value")


def load(path):
    with path.open(encoding="utf-8-sig", newline="") as handle:
        reader = csv.DictReader(handle, delimiter="\t")
        if tuple(reader.fieldnames or ()) != FIELDS:
            raise ValueError(f"Unexpected export header in {path}")
        rows = list(reader)
    plans = {version: defaultdict(list) for version in (132, 133)}
    for row in rows:
        plans[int(row["version"])][row["record"]].append(row)
    return plans, rows


def edge(row):
    return tuple(sorted((point(row), point(row, "to_"))))


def floor_cells(plan):
    return {point(row): row["label"] for row in plan["cell"]}


def private_rooms(plan):
    rooms = defaultdict(set)
    for row in plan["subroom"]:
        rooms[row["label"]].add(point(row))
    return rooms or {"Unpartitioned": set(floor_cells(plan))}


def all_edges(plan):
    return {edge(row): row["label"] for row in plan["edge"]}


def supports(rows, include_facing):
    return {(row["label"], point(row), point(row, "to_"), row["value"] if include_facing else "")
            for row in rows}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def validate(plans):
    old, new = plans[132], plans[133]
    for plan in plans.values():
        require(len(plan["suite"]) == len(plan["entry"]) == 1, "Expected one signed suite")
        suite, = plan["suite"]
        area = int(suite["value"].split(";", 1)[0])
        cells = set(floor_cells(plan))
        walls = all_edges(plan)
        require(len(plan["cell"]) == len(cells) == area, f"Area mismatch in v{suite['version']}")
        for row in plan["walk"]:
            a, b = edge(row)
            require(a in cells and b in cells and sum(abs(x - y) for x, y in zip(a, b)) == 1,
                    f"Invalid square-to-square route {a} to {b}")
            require(walls.get((a, b)) not in {"Wall", "Window"}, f"Blocked route at {a} to {b}")
        for row in plan["stock"] + plan["contact"]:
            require(set(edge(row)) <= cells, f"Support or contact outside room {edge(row)}")
    before, after = set(floor_cells(old)), set(floor_cells(new))
    require(before == after and supports(old["entry"], False) == supports(new["entry"], False),
            "Outer suite or access changed")
    require({e for e, label in all_edges(old).items() if label == "Window"} ==
            {e for e, label in all_edges(new).items() if label == "Window"}, "Windows changed")
    for key in ("fixture", "storage", "contact", "stock"):
        facing = key in {"fixture", "storage"}
        require(supports(old[key], facing) == supports(new[key], facing), f"Existing {key} changed")
    rooms = private_rooms(new)
    require(len(rooms) > 1 and set.union(*rooms.values()) == after
            and sum(map(len, rooms.values())) == len(after), "Subrooms do not exactly cover suite")
    require(not old["partition"] and not old["suite_door"], "Baseline has a new subdivision")
    partitions = {edge(row): row["label"] for row in new["partition"]}
    doors = {edge(row) for row in new["suite_door"]}
    require(doors == {coords for coords, label in partitions.items() if label == "Door"},
            "Partition door lacks signed swing")
    require(all(all_edges(new).get(e) == role for e, role in partitions.items()),
            "Partition missing from solved floor geometry")
    owner = {p: label for label, cells in rooms.items() for p in cells}
    for key in partitions:
        a, b = key
        require(a in after and b in after and owner[a] != owner[b], "Partition inside one subroom")
    for row in new["suite_door"]:
        anchor = tuple(map(int, row["value"].split(";")))
        require(point(row, "to_") == anchor, "Door hinge side has no matching anchor")


def extents(cells):
    xs, ys = zip(*cells, strict=True)
    return min(xs) - .5, max(xs) + .5, min(ys) - .5, max(ys) + .5


def draw_swing(ax, a, b):
    mid = tuple((p + q) / 2 for p, q in zip(a, b, strict=True))
    dx, dy = b[0] - a[0], b[1] - a[1]
    tx, ty = dy, -dx
    left = mid[0] - .392 * tx + .052 * dx
    top = mid[1] - .392 * ty + .052 * dy
    arc = []
    for i in range(19):
        angle = i * pi / 36
        arc.append((left + .782 * (tx * cos(angle) + dx * sin(angle)),
                    top + .782 * (ty * cos(angle) + dy * sin(angle))))
    ax.plot(*zip(*arc, strict=True), color=GATE, lw=1.2, linestyle=(0, (2, 1.4)), zorder=10)
    ax.plot(*zip((left, top), arc[-1], strict=True), color=GATE, lw=2, zorder=10)
    ax.scatter(left, top, marker="o", s=7, color=GATE, zorder=11)
    for sign in (-1, 1):
        x = mid[0] + sign * .46 * tx
        y = mid[1] + sign * .46 * ty
        ax.plot([x - .06 * dx, x + .06 * dx], [y - .06 * dy, y + .06 * dy],
                color=PARTITION, lw=2.1, zorder=9)


def dimension(ax, x0, x1, y0, y1):
    horizontal = y0 == y1
    length = abs(x1 - x0) if horizontal else abs(y1 - y0)
    ax.plot([x0, x1], [y0, y1], color=MUTED, linewidth=.65)
    for x, y in ((x0, y0), (x1, y1)):
        ax.plot([x - .11, x + .11], [y + .11, y - .11], color=MUTED, linewidth=.85)
    if horizontal:
        x, y, rotation = (x0 + x1) / 2, y0 - .18, 0
    else:
        x, y, rotation = x0 + .20, (y0 + y1) / 2, 90
    ax.text(x, y, f"{length:g} m", ha="center", va="center",
            color=MUTED, fontsize=7.7, rotation=rotation)


def label_position(cells, obstacles, routes):
    left, right, top, bottom = extents(cells)
    cx, cy = (left + right) / 2, (top + bottom) / 2
    candidates = [p for p in cells if p not in obstacles] or sorted(cells)
    distractions = obstacles | routes

    def rank(p):
        x, y = p
        centered = all((x + i, y) in cells and (x + i, y) not in obstacles for i in (-1, 0, 1))
        depth = sum((x, y + i) in cells for i in range(-1, 2))
        free = min((abs(x - a) + abs(y - b) for a, b in distractions), default=4)
        center = (x - cx) ** 2 + (y - cy) ** 2
        return centered, depth, min(free, 3), -center, -y, -x

    return max(candidates, key=rank)


def draw_fixtures(ax, plan, to_local):
    for row in plan["fixture"] + plan["storage"]:
        p = to_local(point(row))
        label = row["label"]
        facing = int(row["value"].split(";", 1)[0])
        stock = label in {"Shelf", "Wardrobe", "Hanging bay"}
        bed = label in {"Cot", "Bed"}
        width, depth = (.72, .86) if bed else (.90, .53) if stock else (.60, .60)
        item(ax, p, facing, width, depth, STOCK if stock else INK,
             "#d5dfb6" if stock else "#b9d0e6" if bed else None)
        ax.text(*p, SYMBOLS.get(label, label[:1]), ha="center", va="center",
                color=PAPER, fontsize=5.8, weight="bold", zorder=7)


def draw_plan(ax, plan, common):
    cells = floor_cells(plan)
    rooms = private_rooms(plan)
    left, right, top, bottom = extents(cells)
    mx, my = (left + right) / 2, (top + bottom) / 2

    def local(p):
        return p[0] - mx, p[1] - my

    for label, region in rooms.items():
        for p in sorted(region):
            x, y = local(p)
            ax.add_patch(Rectangle((x - .5, y - .5), 1, 1, facecolor=SUBROOM[label],
                                   edgecolor=PAPER, linewidth=.5, zorder=1))
    for p, zone in sorted(cells.items()):
        if zone == "Dressing":
            x, y = local(p)
            ax.add_patch(Rectangle((x - .45, y - .45), .90, .90, facecolor="none",
                                   edgecolor=PAD, linewidth=.85, linestyle=(0, (2, 1)), zorder=2))
    signed = {edge(row) for row in plan["partition"]}
    for row in plan["edge"]:
        a, b = (local(p) for p in edge(row))
        label = row["label"]
        partition = edge(row) in signed
        if partition and label == "Door":
            continue
        color = PARTITION if partition else {"Door": GATE, "Window": GLASS}.get(label, INK)
        ax.plot(*boundary(a, b), color=color, lw=2.45 if partition else 1.80,
                solid_capstyle="butt", zorder=8)
    walk_paths = {}
    for row in plan["walk"]:
        coords = edge(row)
        walk_paths[coords] = walk_paths.get(coords, False) or row["label"] == "Storage"
    for coords, stock in sorted(walk_paths.items()):
        a, b = (local(p) for p in coords)
        ax.plot(*zip(a, b, strict=True), color=STOCK if stock else WALK, lw=1.35,
                alpha=.82, zorder=3)
    for row in plan["contact"]:
        a, b = local(point(row)), local(point(row, "to_"))
        end = tuple(.45 * x + .55 * y for x, y in zip(a, b, strict=True))
        tint = STOCK if row["label"] == "Storage" else WALK
        ax.plot(*zip(a, end, strict=True), color=tint, lw=.9, linestyle=":", zorder=3)
        ax.scatter(*a, s=17, facecolor=PAPER, edgecolor=tint, linewidth=.95, zorder=7)
    draw_fixtures(ax, plan, local)
    for row in plan["suite_door"]:
        draw_swing(ax, local(point(row)), local(point(row, "to_")))
    entry, = plan["entry"]
    a, b = local(point(entry)), local(point(entry, "to_"))
    ax.annotate("", b, a, arrowprops={"arrowstyle": "-|>", "lw": 1.45, "color": GATE}, zorder=9)
    fixtures = {point(row) for row in plan["fixture"] + plan["storage"]}
    routes = {p for path in walk_paths for p in path}
    for label, region in sorted(rooms.items()):
        p = local(label_position(region, fixtures, routes))
        title = "Bedroom" if label == "Unpartitioned" else label
        ax.text(*p, f"{title}\n{len(region)} m²", fontsize=7.9, weight="semibold",
                ha="center", va="center", linespacing=1.3, color=INK, zorder=12,
                path_effects=[withStroke(linewidth=2.9, foreground=SUBROOM[label])])
    x0, y0 = local((left, top))
    x1, y1 = local((right, bottom))
    dimension(ax, x0, x1, y0 - .73, y0 - .73)
    dimension(ax, x1 + .60, x1 + .60, y0, y1)

    suite, = plan["suite"]
    area, clear, _, layout, tier = suite["value"].split(";")
    grade = "Grade" if suite["level"] == "0" else f"Level {suite['level']}"
    v = suite["version"]
    phase = "Unpartitioned" if v == "132" else "Subdivided"
    ax.set_title(f"{phase} · v{v}", loc="left", fontsize=14, weight="bold", color=INK, pad=17)
    ax.text(0, 1.025, f"Seed {suite['seed']} · {grade} · {area} m² · {clear} m² reachable",
            transform=ax.transAxes, color=MUTED, fontsize=9.1, va="top")
    ax.text(0, -.018, f"{suite['label']} ({suite['building_x']}, {suite['building_y']}) · {layout} · {tier}",
            transform=ax.transAxes, color=MUTED, fontsize=8.7, va="top")
    ax.set(xlim=(-common[0] / 2 - 1.13, common[0] / 2 + 1.13),
           ylim=(common[1] / 2 + .78, -common[1] / 2 - 1.20), aspect="equal")
    ax.set_axis_off()


def plot(comparisons, output):
    rows = len(comparisons)
    fig, axes = plt.subplots(rows, 2, squeeze=False, figsize=(12.4, 2.5 + rows * 5.2), facecolor=PAPER)
    height = fig.get_figheight()
    fig.subplots_adjust(left=.055, right=.948, top=1 - 1.34 / height,
                        bottom=1.18 / height, hspace=.35, wspace=.24)
    fig.text(.06, 1 - .43 / height, "Private bedroom subdivision",
             color=INK, fontsize=27, weight="bold")
    fig.text(.06, 1 - .73 / height, "Matched generated suites · North up · Common scale · 1 m² grid",
             color=MUTED, fontsize=10.2)
    spans = [extents(floor_cells(c[132])) for c in comparisons]
    common = max(b - a for a, b, _, _ in spans), max(d - c for _, _, c, d in spans)
    for row, comparison in zip(axes, comparisons, strict=True):
        for ax, plan in zip(row, comparison.values(), strict=True):
            draw_plan(ax, plan, common)
    legend = [
        Patch(facecolor=SUBROOM["Unpartitioned"], label="Original suite"),
        Patch(facecolor=SUBROOM["Sleeping"], label="Sleeping"),
        Patch(facecolor=SUBROOM["Dressing"], label="Dressing"),
        Patch(facecolor="none", edgecolor=PAD, linestyle="--", label="Changing pad"),
        Line2D([], [], color=PARTITION, lw=2.4, label="New partition"),
        Line2D([], [], color=GATE, linestyle="--", label="Door swing"),
        Line2D([], [], color=GATE, marker=">", label="Private threshold"),
        Line2D([], [], color=GLASS, label="Window"),
        Line2D([], [], color=WALK, marker="o", markerfacecolor=PAPER, label="Bedside route"),
        Line2D([], [], color=STOCK, marker="o", markerfacecolor=PAPER, label="Stock route"),
    ]
    if any(comparison[133]["subroom"] and "Flex" in private_rooms(comparison[133])
           for comparison in comparisons):
        legend.insert(3, Patch(facecolor=SUBROOM["Flex"], label="Flex"))
    fig.legend(handles=legend, ncol=6, frameon=False, fontsize=8.5, labelcolor=INK,
               loc="lower center", bbox_to_anchor=(.5, .37 / height))
    fig.text(.06, .17 / height, "B cot · N nightstand · W wardrobe · H hanging bay · S shelf · C chair · T table · L lamp",
             color=MUTED, fontsize=8)
    output.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(output, dpi=168, facecolor=PAPER)
    plt.close(fig)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exports", nargs="+", type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--table", type=Path)
    args = parser.parse_args()
    datasets = [load(path) for path in args.exports]
    for plans, _ in datasets:
        validate(plans)
    plot([plans for plans, _ in datasets], args.out)
    if args.table:
        args.table.parent.mkdir(parents=True, exist_ok=True)
        with args.table.open("w", newline="", encoding="utf-8") as handle:
            writer = csv.DictWriter(handle, fieldnames=FIELDS, delimiter="\t")
            writer.writeheader()
            for _, entries in datasets:
                writer.writerows(entries)


if __name__ == "__main__":
    main()
