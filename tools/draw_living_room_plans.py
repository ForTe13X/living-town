"""Draw ordinary house and apartment living programs from exported signed plans."""

import argparse
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle

from draw_domestic_bath_plan import boundary, point, read


PAPER = "#f8f7f0"
INK = "#263b39"
GRAY = "#546260"
DOOR = "#a3602e"
WINDOW = "#388889"
ROUTE = "#405f9f"
DECOR = "#a14e6a"
ZONES = {
    "Entry": "#eddbc5",
    "Circulation": "#e5e5dc",
    "Reading": "#e4cd9f",
    "Conversation": "#c6dbcb",
    "Media": "#cbd4eb",
    "Dining": "#eec4ab",
}
FIXTURES = {
    "Seat": "S", "Cabinet": "C", "TV": "TV", "Coffee table": "CT",
    "Dining table": "DT", "Dining seat": "DS", "Chair": "S", "Table": "T", "Shelf": "SH", "Lamp": "L",
}
OBJECTS = {
    "Botanical": "Botanical print", "Landscape": "Landscape pair", "Ledge": "Display ledge",
    "Ceramics": "Stoneware", "ReadingSet": "Books and vase", "Bonsai": "Potted jade",
}


def paint(ax, address, records, span):
    cells = {point(row) for row in records["zone"]}
    xs, ys = zip(*cells, strict=True)
    cx, cy = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2

    def local(p):
        return p[0] - cx, p[1] - cy

    for row in records["zone"]:
        x, y = local(point(row))
        ax.add_patch(Rectangle((x - 0.5, y - 0.5), 1, 1,
                               facecolor=ZONES[row["label"]], edgecolor=PAPER, linewidth=0.8))

    for row in records["edge"]:
        role = row["label"]
        if role == "Open":
            continue
        a, b = local(point(row)), local(point(row, "to_"))
        ax.plot(*boundary(a, b), color={"Door": DOOR, "Window": WINDOW}.get(role, INK),
                linewidth=2.3, zorder=4, solid_capstyle="butt")

    edges = {tuple(sorted((point(row), point(row, "to_")))) for row in records["walk"]}
    for a, b in edges:
        ax.plot(*zip(local(a), local(b), strict=True), color=ROUTE, linewidth=1.45, zorder=2)
    for row in records["contact"]:
        a, b = local(point(row)), local(point(row, "to_"))
        edge = (0.42 * a[0] + 0.58 * b[0], 0.42 * a[1] + 0.58 * b[1])
        ax.plot(*zip(a, edge, strict=True), color=ROUTE, linewidth=1.0, linestyle=":", zorder=3)
    for p in {point(row) for row in records["contact"]}:
        ax.scatter(*local(p), marker="o", s=21, facecolor=PAPER, edgecolor=ROUTE, zorder=5)

    for row in records["fixture"]:
        x, y = local(point(row))
        ax.add_patch(Rectangle((x - 0.38, y - 0.38), 0.76, 0.76,
                               facecolor=INK, edgecolor=PAPER, linewidth=0.7, zorder=3))
        ax.text(x, y, FIXTURES.get(row["label"], row["label"][:2]), ha="center", va="center",
                color=PAPER, fontsize=6.2, weight="bold", zorder=4)

    entry, = records["entry"]
    start, end = local(point(entry)), local(point(entry, "to_"))
    if start != end:
        ax.annotate("", end, start, arrowprops={"arrowstyle": "-|>", "color": DOOR, "lw": 1.6}, zorder=5)
    else:
        ax.scatter(*end, marker="^", color=DOOR, edgecolor=PAPER, s=31, zorder=5)
    for row in records["wall_decor"] + records["top_decor"]:
        a, b = local(point(row)), local(point(row, "to_"))
        if row["record"] == "top_decor":
            facing, across_mm, back_mm = map(int, row["value"].split(";"))
            dx, dy = ((0, -1), (1, 0), (0, 1), (-1, 0))[facing]
            x = a[0] + (-dy * across_mm - dx * back_mm) / 1000
            y = a[1] + (dx * across_mm - dy * back_mm) / 1000
        else:
            x, y = 0.59 * a[0] + 0.41 * b[0], 0.59 * a[1] + 0.41 * b[1]
        ax.scatter(x, y, marker="D", s=25, edgecolor=PAPER, facecolor=DECOR, linewidth=0.8, zorder=6)

    room, = records["room"]
    size, = records["size"]
    area, clear, building = size["value"].split(";")
    seed, x, y, level, _, _ = address
    ax.set_title(f'{room["label"]} · {room["value"]}', loc="left", color=INK, fontsize=13, weight="bold", pad=13)
    ax.text(0, 1.005, f'{size["label"]} · {area} m² · {clear} m² clear · Level {level}', transform=ax.transAxes,
            va="top", fontsize=8.8, color=GRAY)
    ax.text(0, -0.03, f"{building} ({x}, {y}) · Seed {seed}", transform=ax.transAxes, va="top", fontsize=8, color=GRAY)
    objects = [OBJECTS[row["label"]] for row in records["wall_decor"] + records["top_decor"]]
    ax.text(0, -0.103, " · ".join(objects), transform=ax.transAxes, va="top", fontsize=8, color=DECOR)
    ax.set(xlim=(-span[0] / 2 - 0.7, span[0] / 2 + 0.7), ylim=(span[1] / 2 + 0.65, -span[1] / 2 - 1.3), aspect="equal")
    ax.set_axis_off()


def draw(plans, output):
    cols = min(3, len(plans))
    rows = (len(plans) + cols - 1) // cols
    fig, axes = plt.subplots(rows, cols, squeeze=False, figsize=(4.4 * cols, 3.4 + 3.8 * rows), facecolor=PAPER)
    height = fig.get_figheight()
    fig.subplots_adjust(left=0.052, right=0.955, top=1.0 - 1.38 / height, bottom=1.95 / height, hspace=0.52, wspace=0.24)
    fig.text(0.052, 1.0 - 0.46 / height, "Fitted domestic living rooms", fontsize=24, weight="bold", color=INK)
    fig.text(0.052, 1.0 - 0.76 / height, "Generated footprints, utility zones, furniture and routes · Common metre scale", fontsize=10, color=GRAY)
    frames = [list(zip(*(point(row) for row in rs["zone"]), strict=True)) for rs in plans.values()]
    span = [max(max(frame[i]) - min(frame[i]) + 1 for frame in frames) for i in (0, 1)]
    for ax, (address, records) in zip(axes.flat, plans.items()):
        paint(ax, address, records, span)
    for ax in list(axes.flat)[len(plans):]:
        ax.set_axis_off()
    names = {row["label"] for rs in plans.values() for row in rs["zone"]}
    legend = [Patch(facecolor=color, label=name) for name, color in ZONES.items() if name in names]
    legend.extend([
        Line2D([], [], color=DOOR, marker=">", label="Entry"),
        Line2D([], [], color=WINDOW, label="Window"),
        Line2D([], [], color=ROUTE, marker="o", markerfacecolor=PAPER, label="Walk and contact"),
        Line2D([], [], color=DECOR, marker="D", lw=0, label="Decor support"),
    ])
    fig.legend(handles=legend, loc="lower center", bbox_to_anchor=(0.5, 0.43 / height), ncol=max(2, cols + 1),
               frameon=False, labelcolor=INK, fontsize=8.5)
    fig.text(0.052, 0.2 / height, "North is up. S seat · C cabinet · T table · CT coffee table · DT dining table · DS dining seat · SH shelf · L lamp.", fontsize=8, color=GRAY)
    output.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(output, dpi=170, facecolor=PAPER)
    plt.close(fig)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plans", type=Path, nargs="+")
    parser.add_argument("--room", action="append", help="Seed:building_x:building_y:level:anchor_x:anchor_y")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    plans = read(args.plans)
    if args.room:
        addresses = [tuple(map(int, value.split(":"))) for value in args.room]
        plans = {address: plans[address] for address in addresses}
    if not plans:
        parser.error("no fitted living rooms found")
    draw(plans, args.out)


if __name__ == "__main__":
    main()
