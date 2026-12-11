"""Draw the signed walls, supports and access of generated domestic bathrooms."""

import argparse
from collections import defaultdict
import csv
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle

from draw_guest_suite_atlas import boundary


PAPER = "#f8f7f1"
INK = "#293e49"
MUTED = "#4f6470"
ENTRY = "#a76930"
WALK = "#325d92"
DECOR = "#955573"
GLASS = "#408788"
SERVICE = "#7b5a3f"
SURFACES = {"Circulation": "#e6e6dd", "Vanity": "#e8d3b9", "Toilet": "#cbd4d9", "Wet": "#a5cdc1"}
LAYOUT = {"BathWash": "Washroom", "BathShower": "Shower room", "BathTub": "Tub bathroom"}
FIXTURE = {"Vanity": "Sink", "Toilet": "WC", "Shower": "Shower", "Tub": "Tub"}
DECOR_LABEL = {"SoapDish": "Soap", "TowelRack": "Towels", "ToiletryLedge": "Toiletries"}


def read(paths):
    plans = defaultdict(lambda: defaultdict(list))
    for path in paths:
        with path.open(encoding="utf-8-sig", newline="") as handle:
            for row in csv.DictReader(handle, delimiter="\t"):
                address = tuple(int(row[k]) for k in ("seed", "building_x", "building_y", "level", "anchor_x", "anchor_y"))
                plans[address][row["record"]].append(row)
    return plans


def point(row, endpoint=""):
    return int(row[endpoint + "x"]), int(row[endpoint + "y"])


def paint(ax, address, rows, half_width, half_depth):
    cells = {point(row) for row in rows["cell"]}
    xs, ys = zip(*cells, strict=True)
    cx, cy = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2

    def frame(p):
        return p[0] - cx, p[1] - cy

    zone = {point(row): SURFACES[row["label"]] for row in rows["zone"]}
    for p in cells:
        x, y = frame(p)
        ax.add_patch(Rectangle((x - 0.5, y - 0.5), 1., 1., facecolor=zone.get(p, "#e9eae1"),
                               edgecolor=PAPER, linewidth=0.75, zorder=1))
    for row in rows["edge"] + rows["screen"]:
        label = row["label"]
        if label == "Open":
            continue
        screen = row["record"] == "screen"
        color = ENTRY if label == "Door" else GLASS if screen or label == "Window" else INK
        a, b = frame(point(row)), frame(point(row, "to_"))
        ax.plot(*boundary(a, b), color=color, linewidth=2.6 if not screen else 1.7,
                linestyle="--" if screen else "-", solid_capstyle="butt", zorder=7)
    for row in rows["service"]:
        a, b = frame(point(row)), frame(point(row, "to_"))
        x, y = boundary(a, b)
        shift = (0.07 * (a[0] - b[0]), 0.07 * (a[1] - b[1]))
        ax.plot([v + shift[0] for v in x], [v + shift[1] for v in y], color=SERVICE,
                linewidth=1.3, linestyle=":", zorder=7)
    for row in rows["walk"]:
        a, b = frame(point(row)), frame(point(row, "to_"))
        ax.plot(*zip(a, b, strict=True), color=WALK, alpha=0.72, linewidth=1.25, zorder=3)
    for row in rows["contact"]:
        ax.scatter(*frame(point(row)), facecolor=PAPER, edgecolor=WALK, linewidth=1.2, s=24, zorder=5)
    fixtures = defaultdict(list)
    for row in rows["fixture"]:
        fixtures[row["label"]].append(frame(point(row)))
    for kind, points in fixtures.items():
        fx, fy = zip(*points, strict=True)
        left, top = min(fx) - 0.43, min(fy) - 0.43
        width, depth = max(fx) - min(fx) + 0.86, max(fy) - min(fy) + 0.86
        ax.add_patch(Rectangle((left, top), width, depth, facecolor=INK, edgecolor=PAPER,
                               linewidth=0.6, zorder=4))
        ax.text(left + width / 2, top + depth / 2, FIXTURE[kind], ha="center", va="center",
                fontsize=5.6, weight="bold", color=PAPER, zorder=5)
    for row in rows["decor"]:
        a, b = frame(point(row)), frame(point(row, "to_"))
        if a == b:
            dx, dy = ((0, -1), (1, 0), (0, 1), (-1, 0))[int(row["value"])]
            anchor = a[0] + dy * 0.37, a[1] - dx * 0.37
        else:
            anchor = 0.57 * a[0] + 0.43 * b[0], 0.57 * a[1] + 0.43 * b[1]
        ax.scatter(*anchor, marker="D", color=DECOR, edgecolor=PAPER, linewidth=0.7, s=22, zorder=8)
    entry, = rows["entry"]
    ax.scatter(*frame(point(entry, "to_")), marker="^", color=ENTRY, edgecolor=PAPER, linewidth=0.7, s=37, zorder=6)
    spec, = rows["room"]
    seed, x, y, level, _, _ = address
    ax.set_title(f"{LAYOUT[spec['label']]} · {spec['value']}", loc="left", fontsize=12,
                 weight="bold", color=INK, pad=11)
    ax.text(0, 0.99, f"Level {level} · {len(cells)} m² · seed {seed}", transform=ax.transAxes,
            va="top", fontsize=8.5, color=MUTED)
    labels = " · ".join(DECOR_LABEL[row["label"]] for row in rows["decor"])
    ax.text(0, -0.01, f"({x}, {y})", transform=ax.transAxes, va="top", fontsize=7.5, color=MUTED)
    ax.text(0, -0.073, labels, transform=ax.transAxes, va="top", fontsize=7.5, color=DECOR)
    ax.set(xlim=(-half_width, half_width), ylim=(half_depth, -half_depth), aspect="equal")
    ax.set_axis_off()


def draw(plans, output):
    cols = min(3, len(plans))
    count = (len(plans) + cols - 1) // cols
    fig, axes = plt.subplots(count, cols, squeeze=False, figsize=(4.15 * cols, 2.70 + 3.65 * count), facecolor=PAPER)
    fig.subplots_adjust(left=0.055, right=0.963, top=1.0 - 1.40 / fig.get_figheight(), bottom=1.36 / fig.get_figheight(), hspace=0.46, wspace=0.20)
    fig.text(0.055, 1.0 - 0.46 / fig.get_figheight(), "Fitted domestic bathroom plans", fontsize=23, weight="bold", color=INK)
    fig.text(0.056, 1.0 - 0.76 / fig.get_figheight(), "Signed thresholds, utility zones, fixture footprints and supported accessories",
             fontsize=10, color=MUTED)
    extents = [list(zip(*(point(row) for row in rows["cell"]), strict=True)) for rows in plans.values()]
    w, d = [max(max(frame[i]) - min(frame[i]) + 1 for frame in extents) for i in range(2)]
    for ax, (address, rows) in zip(axes.flat, plans.items()):
        paint(ax, address, rows, w * 0.5 + 0.4, d * 0.5 + 0.9)
    for ax in list(axes.flat)[len(plans):]:
        ax.set_axis_off()
    legend = [Patch(facecolor=tint, label=name) for name, tint in SURFACES.items()]
    legend.extend([
        Line2D([], [], color=ENTRY, marker="^", lw=0, label="Room entry"),
        Line2D([], [], color=WALK, label="Walk and fixture contact", marker="o", markerfacecolor=PAPER),
        Line2D([], [], color=GLASS, linestyle="--", label="Shower screen"),
        Line2D([], [], color=SERVICE, linestyle=":", label="Fixture backing"),
        Line2D([], [], color=DECOR, marker="D", lw=0, label="Accessory support"),
    ])
    fig.legend(handles=legend, loc="lower center", bbox_to_anchor=(0.5, 0.36 / fig.get_figheight()), ncol=min(4, cols * 2),
               frameon=False, labelcolor=INK, fontsize=8.3)
    fig.text(0.055, 0.13 / fig.get_figheight(), "North is up. Each square represents one metre.", fontsize=8, color=MUTED)
    output.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(output, dpi=180, facecolor=PAPER)
    plt.close(fig)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plans", nargs="+", type=Path)
    parser.add_argument("--room", action="append", help="Seed:building_x:building_y:level:anchor_x:anchor_y")
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    plans = read(args.plans)
    if args.room:
        chosen = [tuple(map(int, value.split(":"))) for value in args.room]
        plans = {address: plans[address] for address in chosen}
    draw(plans, args.out)


if __name__ == "__main__":
    main()
