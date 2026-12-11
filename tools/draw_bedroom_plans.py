"""Draw measured private bedrooms from bedroom_plan TSV exports."""

import argparse
from collections import defaultdict
import csv
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Polygon, Rectangle

from draw_domestic_bath_plan import boundary, point, read


PAPER = "#f8f7f0"
INK = "#293a42"
MUTED = "#556470"
DOOR = "#ad682b"
WINDOW = "#38878a"
WALK = "#36679a"
STOCK = "#2b7462"
DECOR = "#a04c6a"
SCALE = "#344551"
ZONES = {
    "Entry": "#eedbc3",
    "Circulation": "#e8e8e0",
    "Sleeping": "#d2deea",
    "Storage": "#c6dfcd",
    "Dressing": "#e4cb9a",
}
SHORT = {"Bed": "B", "Nightstand": "N", "Shelf": "S", "Cot": "B", "Chair": "C"}
DECOR_LABEL = {
    "BotanicalPrint": "Botanical print",
    "TextilePrint": "Textile print",
    "ReadingSet": "Reading set",
    "CeramicSet": "Ceramic set",
}
SIDES = ((0, -1), (1, 0), (0, 1), (-1, 0))
LAYOUTS = ("Bedside", "Wardrobe", "Dressing")
TIERS = ("Serviceable", "Refined", "Premium")


def info(records):
    room, = records["room"]
    size, = records["size"]
    area, clear, building = size["value"].split(";")
    return room["label"], room["value"], size["label"], int(area), int(clear), building


def footprint(records):
    cells = {point(row) for row in records["zone"]}
    left, top = map(min, zip(*cells, strict=True))
    return tuple(sorted((x - left, y - top) for x, y in cells))


def witnesses(plans):
    """Prefer different storeys for layout, identical measured footprints for finish."""
    first = []
    for layout, desired_level in zip(LAYOUTS, (0, 1, 0), strict=True):
        candidates = [a for a, r in plans.items() if info(r)[0] == layout]
        if candidates:
            first.append(min(candidates, key=lambda a: (
                abs(a[3] - desired_level), not plans[a]["stock"],
                -len(plans[a]["wall_decor"] + plans[a]["top_decor"]), info(plans[a])[3], a,
            )))
    for same_property, by_shape in ((True, True), (False, True), (False, False)):
        repeats = defaultdict(dict)
        for address, records in plans.items():
            layout, tier, _, area, _, _ = info(records)
            if address in first or not records["stock"]:
                continue
            key = (layout, area, footprint(records) if by_shape else (),
                   address[:3] if same_property else ())
            old = repeats[key].get(tier)
            if old is None or (-len(records["top_decor"]), address) < (
                -len(plans[old]["top_decor"]), old
            ):
                repeats[key][tier] = address
        options = [
            (key, [tiers[t] for t in TIERS if t in tiers])
            for key, tiers in repeats.items()
            if len(tiers) == len(TIERS)
        ]
        if options:
            key, finish_set = min(options, key=lambda item: (
                -sum(len(plans[a]["top_decor"]) for a in item[1]),
                sum(abs(a[3]) for a in item[1]), item[1],
            ))
            return first + finish_set, f"{key[1]} m² across all three finish tiers"
    return first, None


def validate(plans):
    for address, records in plans.items():
        layout, _, _, area, _, _ = info(records)
        zones = [point(r) for r in records["zone"]]
        room = set(zones)
        assert len(zones) == len(room) == area, f"Invalid area at {address}"
        assert len(records["stock"]) == len(records["storage"]), f"Invalid stock at {address}"
        bays = len(records["storage"])
        assert bays < len(LAYOUTS) and layout == LAYOUTS[bays], f"Invalid layout at {address}"
        for record in records["contact"] + records["walk"] + records["stock"]:
            a, b = point(record), point(record, "to_")
            assert a in room and b in room, f"Working route leaves room {address}"
        if layout == "Dressing":
            pad = {point(r) for r in records["zone"] if r["label"] == "Dressing"}
            xs, ys = [set(values) for values in zip(*pad, strict=True)]
            assert len(pad) == 4 and len(xs) == len(ys) == 2, f"Invalid pad at {address}"
            assert max(xs) - min(xs) == max(ys) - min(ys) == 1
            assert {point(row, "to_") for row in records["storage"]} <= pad


def projected(center, facing, across, depth):
    dx, dy = SIDES[facing]
    return center[0] - dy * across - dx * depth, center[1] + dx * across - dy * depth


def item(ax, center, facing, width, depth, fill, strip=None):
    profile = [
        projected(center, facing, x, z)
        for x, z in [
            (-width / 2, -depth / 2), (width / 2, -depth / 2),
            (width / 2, depth / 2), (-width / 2, depth / 2),
        ]
    ]
    ax.add_patch(Polygon(profile, closed=True, facecolor=fill, linewidth=.65,
                         edgecolor=PAPER, zorder=5))
    if strip:
        p = projected(center, facing, -.34 * width, -.35 * depth)
        q = projected(center, facing, .34 * width, -.35 * depth)
        ax.plot(*zip(p, q, strict=True), color=strip, lw=1.7, zorder=6)


def paint(ax, address, records, span):
    cells = {point(r) for r in records["zone"]}
    xs, ys = zip(*cells, strict=True)
    mid_x, mid_y = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2

    def local(p):
        return p[0] - mid_x, p[1] - mid_y

    pad = []
    for row in records["zone"]:
        x, y = local(point(row))
        label = row["label"]
        ax.add_patch(Rectangle((x - .5, y - .5), 1, 1, facecolor=ZONES[label],
                               edgecolor=PAPER, linewidth=.8, zorder=1))
        if label == "Dressing":
            pad.append((x, y))
    if pad:
        a, b = map(min, zip(*pad, strict=True))
        ax.add_patch(Rectangle((a - .49, b - .49), 1.98, 1.98, fill=False,
                               linewidth=1.1, edgecolor="#c59848", linestyle="--", zorder=3))
    for row in records["edge"]:
        label = row["label"]
        if label != "Open":
            p, q = local(point(row)), local(point(row, "to_"))
            ax.plot(*boundary(p, q), color={"Door": DOOR, "Window": WINDOW}.get(label, INK),
                    linewidth=2.3, zorder=4, solid_capstyle="butt")

    walks = {}
    for row in records["walk"]:
        edge = tuple(sorted((point(row), point(row, "to_"))))
        walks[edge] = walks.get(edge, False) or row["label"] == "Storage"
    for (p, q), stock in walks.items():
        ax.plot(*zip(local(p), local(q), strict=True), color=STOCK if stock else WALK,
                alpha=.83, linewidth=1.5, zorder=2)
    for row in records["contact"]:
        p, q = local(point(row)), local(point(row, "to_"))
        tone = STOCK if row["label"] == "Storage" else WALK
        q = (.45 * p[0] + .55 * q[0], .45 * p[1] + .55 * q[1])
        ax.plot(*zip(p, q, strict=True), linewidth=.9, color=tone, linestyle=":", zorder=3)
        ax.scatter(*p, s=20, facecolor=PAPER, edgecolor=tone, linewidth=1, zorder=6)
    for row in records["fixture"]:
        p, label = local(point(row)), row["label"]
        width, depth = (.76, .90) if label == "Bed" else (.65, .66)
        item(ax, p, int(row["value"]), width, depth, INK,
             "#c0d5e1" if label == "Bed" else None)
        ax.text(*p, SHORT.get(label, label[:2]), ha="center", va="center", color=PAPER,
                fontsize=6.5, weight="bold", zorder=7)
    for i, row in enumerate(records["storage"]):
        pos = local(point(row))
        direction, reused = row["value"].split(";")
        item(ax, pos, int(direction), .970, .66, "#285348" if i == 0 else "#345f52", "#c5d7a1")
        ax.text(*pos, "W" if i == 0 else "H", ha="center", va="center",
                color=PAPER, fontsize=7, weight="bold", zorder=8)
        if reused == "true":
            ax.scatter(pos[0] + .26, pos[1] - .24, s=8, color=PAPER, zorder=9)

    entry, = records["entry"]
    start, end = local(point(entry)), local(point(entry, "to_"))
    begin = (.68 * start[0] + .32 * end[0], .68 * start[1] + .32 * end[1])
    ax.annotate("", end, begin, arrowprops={"arrowstyle": "-|>", "color": DOOR, "lw": 1.55}, zorder=8)
    for row in records["legacy_decor"] + records["wall_decor"] + records["top_decor"]:
        p, q = local(point(row)), local(point(row, "to_"))
        old = row["record"] == "legacy_decor"
        if row["record"] == "top_decor":
            turn, x, z, _ = map(int, row["value"].split(";"))
            anchor = projected(p, turn, .001 * x, .001 * z)
        else:
            anchor = (.60 * p[0] + .40 * q[0], .60 * p[1] + .40 * q[1])
        ax.scatter(*anchor, marker="D", s=14 if old else 25,
                   facecolor=PAPER if old else DECOR, edgecolor=DECOR if old else PAPER,
                   linewidth=.8, zorder=9)

    layout, tier, size, area, clear, building = info(records)
    seed, x, y, level, _, _ = address
    storey = "Grade" if level == 0 else f"Level {level}"
    ax.set_title(f"{layout} · {tier}", loc="left", fontsize=13,
                 color=INK, weight="bold", pad=17)
    ax.text(0, 1.017, f"{size} · {area} m² · {clear} m² clear · {storey}",
            transform=ax.transAxes, va="top", fontsize=8.8, color=MUTED)
    ax.text(0, -0.018, f"{building} ({x}, {y}) · Seed {seed}",
            transform=ax.transAxes, va="top", fontsize=8, color=MUTED)
    decor = " · ".join(DECOR_LABEL[r["label"]] for r in records["wall_decor"] + records["top_decor"])
    if decor:
        ax.text(0, -.086, decor, transform=ax.transAxes, va="top", fontsize=8, color=DECOR)
    ax.set(xlim=(-span[0] / 2 - .7, span[0] / 2 + .7),
           ylim=(span[1] / 2 + .7, -span[1] / 2 - 1.1), aspect="equal")
    ax.set_axis_off()


def draw(plans, output, finish):
    cols = min(3, len(plans))
    rows = (len(plans) + cols - 1) // cols
    fig, axes = plt.subplots(rows, cols, squeeze=False, figsize=(4.65 * cols, 2.95 + 3.36 * rows),
                             facecolor=PAPER)
    h = fig.get_figheight()
    fig.subplots_adjust(left=.053, right=.952, top=1 - 1.24 / h, bottom=1.55 / h,
                        hspace=.55, wspace=.26)
    fig.text(.053, 1 - .42 / h, "Fitted private bedrooms", fontsize=25, weight="bold", color=INK)
    description = "Generated rooms and working sides · Common metre scale"
    if finish:
        description += f" · {finish}"
    fig.text(.053, 1 - .72 / h, description, fontsize=10, color=MUTED)
    shapes = [footprint(r) for r in plans.values()]
    span = [max(max(point[i] for point in f) + 1 for f in shapes) for i in (0, 1)]
    for ax, (address, records) in zip(axes.flat, plans.items()):
        paint(ax, address, records, span)
    for ax in list(axes.flat)[len(plans):]:
        ax.set_axis_off()
    scale = list(axes.flat)[0]
    left, top = scale.get_xlim()[0] + .12, scale.get_ylim()[1] + .55
    scale.plot([left, left + 1], [top, top], color=SCALE, lw=1.9, solid_capstyle="butt")
    for dx in (0, 1):
        scale.plot([left + dx, left + dx], [top - .07, top + .07], color=SCALE, lw=1.1)
    scale.text(left + .5, top + .09, "1 m", ha="center", va="top", fontsize=8, color=SCALE)
    names = {row["label"] for rs in plans.values() for row in rs["zone"]}
    legend = [Patch(facecolor=tone, label=label) for label, tone in ZONES.items() if label in names]
    legend += [
        Line2D([], [], color=DOOR, marker=">", label="Threshold"),
        Line2D([], [], color=WINDOW, label="Window"),
        Line2D([], [], color=WALK, marker="o", markerfacecolor=PAPER, label="Bedside walk"),
        Line2D([], [], color=STOCK, marker="o", markerfacecolor=PAPER, label="Stock contact"),
        Line2D([], [], color=DECOR, marker="D", lw=0, label="Décor mount"),
    ]
    fig.legend(handles=legend, ncol=max(2, cols + 2), loc="lower center",
               bbox_to_anchor=(.5, .37 / h), frameon=False, fontsize=8.4, labelcolor=INK)
    fig.text(
        .053, .16 / h,
        "North is up. B bed · N nightstand · W wardrobe · H hanging bay · S shelf · Ta table · C chair. "
        "Hollow diamonds mark earlier wall fittings.",
        color=MUTED, fontsize=8,
    )
    output.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(output, dpi=168, facecolor=PAPER)
    plt.close(fig)


def table(plans, output):
    fields = ("record", "seed", "building_x", "building_y", "level", "anchor_x", "anchor_y",
              "label", "x", "y", "to_x", "to_y", "value")
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.DictWriter(handle, fields, delimiter="\t")
        writer.writeheader()
        for records in plans.values():
            for key in ("room", "size", "owner", "entry", "zone", "contact", "walk",
                        "storage", "stock", "wall_decor", "top_decor", "legacy_decor"):
                writer.writerows(records[key])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exports", type=Path, nargs="+")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--table", type=Path)
    parser.add_argument("--room", nargs=6, type=int, action="append",
                        metavar=("SEED", "X", "Y", "L", "ANCHOR_X", "ANCHOR_Y"))
    args = parser.parse_args()
    plans = read(args.exports)
    if args.room:
        keys, finish = [tuple(room) for room in args.room], None
    else:
        keys, finish = witnesses(plans)
    if not keys:
        parser.error("no matching bedroom plans in these exports")
    missing = [key for key in keys if key not in plans]
    if missing:
        parser.error(f"missing exported rooms {missing}")
    selected = {key: plans[key] for key in keys}
    if len(keys) == 6 and finish is None:
        repeated = [plans[key] for key in keys[-3:]]
        metadata = [info(records) for records in repeated]
        tiers = {row[1] for row in metadata}
        if tiers == set(TIERS) and len({footprint(records) for records in repeated}) == 1:
            finish = f'{metadata[0][3]} m² across all three finish tiers'
    validate(selected)
    draw(selected, args.out, finish)
    if args.table:
        table(selected, args.table)
    for key, record in selected.items():
        layout, tier, _, area, clear, building = info(record)
        print(*key, layout, tier, area, clear, building, sep="\t")


if __name__ == "__main__":
    main()
