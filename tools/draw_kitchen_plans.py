"""Draw dimensioned kitchen plans from the regional compiler's signed export."""

import argparse
from pathlib import Path

from draw_domestic_bath_plan import boundary, point, read
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle


PAPER, INK, GRAY = "#f7f6ef", "#283d3b", "#566e68"
DOOR, WINDOW, ROUTE, ADD, ART = "#99613a", "#32887d", "#435e9a", "#c27436", "#9a5170"
ZONES = {
    "Entry": "#efdbc5",
    "Circulation": "#e1e5db",
    "Preparation": "#bad9cf",
    "Storage": "#dad8e9",
    "Utility": "#f1cd9d",
}
FIXTURES = {"Sink": "S", "Prep": "P", "Pantry": "C", "Table": "T", "Chair": "Ch", "Fixture": "F"}
ACCENTS = {"UtensilRail": "Utensil rail", "Ceramics": "Ceramic rack", "HerbLedge": "Herb ledge"}
LAYOUTS = {"Single": "Single cupboard", "Straight": "Straight run", "Return": "L-shaped return"}


def paint(ax, address, rows, span):
    cells = {point(row) for row in rows["zone"]}
    xx, yy = zip(*cells, strict=True)
    cx, cy = (min(xx) + max(xx)) / 2, (min(yy) + max(yy)) / 2

    def local(p):
        return p[0] - cx, p[1] - cy

    for row in rows["zone"]:
        x, y = local(point(row))
        ax.add_patch(Rectangle((x - 0.5, y - 0.5), 1, 1,
                               facecolor=ZONES[row["label"]], edgecolor=PAPER, linewidth=0.8))
    for row in rows["edge"]:
        label = row["label"]
        if label == "Open":
            continue
        a, b = local(point(row)), local(point(row, "to_"))
        ax.plot(*boundary(a, b), color={"Door": DOOR, "Window": WINDOW}.get(label, INK),
                linewidth=2.3, solid_capstyle="butt", zorder=4)
    paths = {tuple(sorted((point(row), point(row, "to_")))) for row in rows["walk"]}
    for a, b in paths:
        ax.plot(*zip(local(a), local(b), strict=True), color=ROUTE, linewidth=1.5, zorder=2)
    for row in rows["contact"]:
        a, b = local(point(row)), local(point(row, "to_"))
        end = (0.36 * a[0] + 0.64 * b[0], 0.36 * a[1] + 0.64 * b[1])
        ax.plot(*zip(a, end, strict=True), color=ROUTE, linewidth=1.1, linestyle=":", zorder=3)
    for p in {point(row) for row in rows["contact"]}:
        ax.scatter(*local(p), s=20, facecolor=PAPER, edgecolor=ROUTE, zorder=5)
    for row in rows["fixture"] + rows["addition"]:
        x, y = local(point(row))
        tint = ADD if row["record"] == "addition" else INK
        ax.add_patch(Rectangle((x - 0.377, y - 0.377), 0.754, 0.754,
                               facecolor=tint, edgecolor=PAPER, linewidth=0.75, zorder=3))
        ax.text(x, y, FIXTURES[row["label"]], color=PAPER, ha="center", va="center",
                fontsize=7, weight="bold", zorder=4)
    for row in rows["join"]:
        a, b = local(point(row)), local(point(row, "to_"))
        ax.plot(*zip(a, b, strict=True), color=ADD, linewidth=1.8, linestyle="--", zorder=2)
    entry, = rows["entry"]
    a, b = local(point(entry)), local(point(entry, "to_"))
    if a != b:
        ax.annotate("", b, a, arrowprops={"arrowstyle": "-|>", "color": DOOR, "lw": 1.8}, zorder=6)
    else:
        ax.scatter(*b, marker="^", s=28, facecolor=DOOR, edgecolor=PAPER, zorder=6)
    for row in rows["accent"]:
        a, b = local(point(row)), local(point(row, "to_"))
        x, y = 0.59 * a[0] + 0.41 * b[0], 0.59 * a[1] + 0.41 * b[1]
        ax.scatter(x, y, marker="D", s=23, facecolor=ART, edgecolor=PAPER, linewidth=0.65, zorder=7)

    kind, = rows["room"]
    spec, = rows["size"]
    gross, clear, building = spec["value"].split(";")
    seed, x, y, level, _, _ = address
    name = LAYOUTS.get(kind["label"], kind["label"])
    ax.set_title(f'{name} · {kind["value"]}', loc="left", color=INK, fontsize=13, weight="bold", pad=14)
    ax.text(0, 1.005, f'{spec["label"]} · {gross} m² · {clear} m² clear · Level {level}', transform=ax.transAxes,
            va="top", fontsize=8.7, color=GRAY)
    ax.text(0, -0.04, f"{building} ({x}, {y}) · Seed {seed}", transform=ax.transAxes, va="top", fontsize=8.1, color=GRAY)
    art = " · ".join(ACCENTS[row["label"]] for row in rows["accent"])
    ax.text(0, -0.105, art, transform=ax.transAxes, va="top", fontsize=7.9, color=ART)
    ax.set(xlim=(-span[0] / 2 - 0.72, span[0] / 2 + 0.72),
           ylim=(span[1] / 2 + 0.68, -span[1] / 2 - 1.05), aspect="equal")
    ax.set_axis_off()


def draw(plans, output):
    cols = min(3, len(plans))
    rows = (len(plans) + cols - 1) // cols
    fig, axes = plt.subplots(rows, cols, squeeze=False, figsize=(4.4 * cols, 3.15 + 3.6 * rows), facecolor=PAPER)
    height = fig.get_figheight()
    fig.subplots_adjust(left=0.052, right=0.955, top=1.0 - 1.40 / height, bottom=1.68 / height,
                        hspace=0.52, wspace=0.24)
    fig.text(0.052, 1.0 - 0.46 / height, "Fitted domestic kitchens", fontsize=23, weight="bold", color=INK)
    fig.text(0.052, 1.0 - 0.76 / height, "Preparation, storage, and working aisles · Common metre scale",
             fontsize=10, color=GRAY)
    frames = [list(zip(*(point(row) for row in rs["zone"]), strict=True)) for rs in plans.values()]
    span = [max(max(frame[i]) - min(frame[i]) + 1 for frame in frames) for i in (0, 1)]
    for ax, (address, records) in zip(axes.flat, plans.items()):
        paint(ax, address, records, span)
    for ax in list(axes.flat)[len(plans):]:
        ax.set_axis_off()
    legend = [Patch(facecolor=tint, label=name) for name, tint in ZONES.items()]
    legend.extend([
        Patch(facecolor=ADD, label="New solid cabinet"),
        Line2D([], [], color=DOOR, marker=">", label="Entry"),
        Line2D([], [], color=WINDOW, label="Window"),
        Line2D([], [], color=ROUTE, marker="o", markerfacecolor=PAPER, label="Walk and contact"),
        Line2D([], [], color=ART, marker="D", lw=0, label="Wall accent"),
    ])
    fig.legend(handles=legend, loc="lower center", bbox_to_anchor=(0.5, 0.40 / height), ncol=max(2, cols + 1),
               frameon=False, labelcolor=INK, fontsize=8.5)
    fig.text(0.052, 0.18 / height, "North is up. S sink · P prep · C pantry · T table · Ch chair.", fontsize=8, color=GRAY)
    output.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(output, dpi=172, facecolor=PAPER)
    plt.close(fig)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plans", type=Path, nargs="+")
    parser.add_argument("--room", action="append", help="Seed:building_x:building_y:level:anchor_x:anchor_y")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    plans = read(args.plans)
    if args.room:
        addresses = [tuple(map(int, room.split(":"))) for room in args.room]
        plans = {address: plans[address] for address in addresses}
    if not plans:
        parser.error("no fitted kitchen plans found")
    draw(plans, args.out)


if __name__ == "__main__":
    main()
