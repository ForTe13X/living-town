"""Compare two generated three-flat shops on equal registered grade footprints.

To reproduce the published figure, run these commands from the repository root.

    cargo run -q --release -p worldgen --example shop_floor_plan -- --street-block 38 20261117 -82421 195267 > hall.csv
    cargo run -q --release -p worldgen --example shop_floor_plan -- --street-block 38 31122026 -85892 -164025 > deck.csv
    python tools/present_fixed_shop_footprint.py hall.csv deck.csv figure.png

Inputs are Bevy Worldgen CSV exports, one enclosed hall and one exterior gallery.
Dependencies are matplotlib and numpy. The console summary includes canonical
digests plus full coordinate-set comparisons in the common frontage frame.
"""

import argparse
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import numpy as np
from draw_shop_floor_plans import connected, read_floors
from draw_shop_gallery_variants import INDOOR, digest, distance, marked
from matplotlib import pyplot as plt
from matplotlib.colors import to_rgb
from matplotlib.lines import Line2D
from matplotlib.patches import Rectangle

PAPER = "#faf9f5"
INK = "#233739"
MUTED = "#566967"
TEAL = "#12685e"
GOLD = "#e9aa4b"
COLORS = {
    "Living": "#e9ddc5",
    "Kitchen": "#ebc3a2",
    "Bath": "#b3d5e4",
    "Rest": "#cdd2e8",
    "Wall": "#48585b",
    "Door": "#f7edd3",
    "Hall": "#b7d4ca",
    "Deck": "#d4e9e0",
    "Opening": "#e3e9e1",
    "Retail": "#ead4af",
    "Storage": "#c8b89f",
}
USE_LABEL = {"Living": "Living", "Kitchen": "Kitchen", "Bath": "Bath", "Rest": "Bed"}
STRUCTURE = {"Wall": 1, "Door": 2, "Opening": 3}
WINDOWS = {
    "window_n": (0, -1),
    "window_e": (1, 0),
    "window_s": (0, 1),
    "window_w": (-1, 0),
}


@dataclass
class Shop:
    seed: int
    grade: dict
    upper: dict
    windows: set
    private: list
    homes: list
    beds: list
    deck: set
    hall: set
    gate: tuple | None

    def signature(self):
        # With directed window edges, canonical_cells doubles its cell coordinates
        # and represents each boundary by its midpoint on that finer lattice.
        scale = 2 if self.windows else 1
        cells = {
            (x * scale, y * scale): STRUCTURE.get(r["kind"], 0)
            for (x, y), r in self.upper.items()
        }
        for (x, y), (a, b) in self.windows:
            cells[x + a, y + b] = 5
        return digest(cells)


def inspect(path):
    (((seed, _, _), rows),) = read_floors(path).items()
    grade = {
        (x, y): r for (x, y, z), r in rows.items() if z == 0 and r["kind"] in INDOOR
    }
    upper = {(x, y): r for (x, y, z), r in rows.items() if z == 1}
    xs, ys = zip(*grade)
    street = marked(grade, "shop")
    landing = marked(upper, "upper")
    facing = int(grade[street]["facing"])
    if street[1] != (min(ys) if facing == 1 else max(ys)):
        raise ValueError("Shop entrance must be on the street-facing edge")
    left, right = min(xs), max(xs)
    stair_left = landing[0] - left <= right - landing[0]

    def orient(p):
        x, y = p
        return (x - left if stair_left else right - x), (y - street[1]) * facing

    windows = {
        tuple(sorted((orient((x, y)), orient((x + dx, y + dy)))))
        for (x, y), row in upper.items()
        for name, (dx, dy) in WINDOWS.items()
        if name in row["marks"]
    }
    grade, upper = [
        {orient(p): r for p, r in level.items()} for level in (grade, upper)
    ]
    private = [marked(upper, tag) for tag in ("private", "private2", "private3")]
    gate = next((p for p, r in upper.items() if "common_gate" in r["marks"]), None)
    hall = {p for p, r in upper.items() if "common_hall" in r["marks"]} | (
        {gate} if gate else set()
    )
    deck = {
        p
        for p, r in upper.items()
        if r["kind"] == "Circulation" and "exterior" in r["marks"]
    }
    rooms = {
        p for p, r in upper.items() if r["kind"] in set(USE_LABEL) | {"Door"}
    } - hall
    homes = [set(distance(rooms, p)) for p in private]
    if set.union(*homes) != rooms or sum(map(len, homes)) != len(rooms):
        raise ValueError("Private portals must lead into three disjoint flats")
    if not all(
        d in distance(deck | hall | {d}, marked(upper, "upper")) for d in private
    ):
        raise ValueError("All private entries must connect to the common stair")
    beds = []
    for home in homes:
        sleeping = list(connected({p for p in home if upper[p]["kind"] == "Rest"}))
        if not all(
            sum(upper[p]["fixture"] == "Cot" for p in room) == 1 for room in sleeping
        ):
            raise ValueError("Each bedroom requires its own generated bed")
        beds.append(len(sleeping))
    return Shop(seed, grade, upper, windows, private, homes, beds, deck, hall, gate)


def label(ax, cells, text, size):
    # Lay text in a continuous run of cells, even in a narrow or L-shaped room.
    x0, y0 = np.mean(list(cells), axis=0)
    xs, ys = zip(*cells)
    rotate = max(xs) - min(xs) < 2 and max(ys) - min(ys) >= 2
    dx, dy = (0, 1) if rotate else (1, 0)
    runs = []
    for x, y in cells:
        if (x - dx, y - dy) in cells:
            continue
        length = 1
        while (x + length * dx, y + length * dy) in cells:
            length += 1
        cx, cy = x + (length - 1) * dx / 2, y + (length - 1) * dy / 2
        needed = len(text) * 0.27 + 0.45
        runs.append((max(0, needed - length), (cx - x0) ** 2 + (cy - y0) ** 2, cx, cy))
    _, _, x, y = min(runs)
    ax.text(
        x,
        y,
        text,
        fontsize=size,
        color=INK,
        rotation=90 if rotate else 0,
        va="center",
        ha="center",
        zorder=4,
    )


def floor_map(ax, shop, upstairs, w, h):
    level = shop.upper if upstairs else shop.grade
    paper = to_rgb(PAPER)
    pixels = np.empty((h, w, 3))
    pixels[:] = paper
    for (x, y), r in level.items():
        kind = r["kind"]
        if kind == "Circulation":
            kind = "Hall" if upstairs and (x, y) in shop.hall else "Deck"
        pixels[y, x] = to_rgb(COLORS[kind])
    ax.imshow(
        pixels,
        extent=(-0.5, w - 0.5, -0.5, h - 0.5),
        origin="lower",
        interpolation="nearest",
        zorder=0,
    )
    # Show the exact grade outline, including the recessed flank.
    for x, y in shop.grade:
        for dx, dy in ((0, 1), (1, 0), (0, -1), (-1, 0)):
            if (x + dx, y + dy) not in shop.grade:
                a, b = x + dx * 0.5, y + dy * 0.5
                ax.plot(
                    [a - dy * 0.5, a + dy * 0.5],
                    [b - dx * 0.5, b + dx * 0.5],
                    color="#a7aca1",
                    lw=0.75,
                    zorder=1,
                )
    for p, r in level.items():
        x, y = p
        if r["kind"] == "Door":
            if upstairs and p in shop.private:
                ax.add_patch(
                    Rectangle(
                        (x - 0.48, y - 0.48), 0.96, 0.96, facecolor=GOLD, zorder=2
                    )
                )
                ax.text(
                    x,
                    y,
                    "ABC"[shop.private.index(p)],
                    va="center",
                    ha="center",
                    size=9.5,
                    weight="bold",
                    color=INK,
                    zorder=4,
                )
            elif upstairs and p == shop.gate:
                ax.scatter(
                    x, y, s=66, marker="D", color=TEAL, edgecolors="white", zorder=4
                )
            else:
                # Wall runs on either side determine the plane of the opening.
                side_walls = sum(
                    level.get((x + dx, y), {}).get("kind") == "Wall" for dx in (-1, 1)
                )
                ddx, ddy = (0.45, 0) if side_walls else (0, 0.45)
                ax.plot([x - ddx, x + ddx], [y - ddy, y + ddy], color="#95693b", lw=1.1)
        if "tread" in r["marks"] and r["kind"] in {"Opening", "Circulation"}:
            for shift in (-0.24, 0.24):
                ax.plot([x + shift] * 2, [y - 0.44, y + 0.44], c=TEAL, lw=0.7)
    for (x, y), (a, b) in shop.windows if upstairs else []:
        cx, cy = (x + a) / 2, (y + b) / 2
        ax.plot(
            [cx - (b - y) * 0.43, cx + (b - y) * 0.43],
            [cy - (a - x) * 0.43, cy + (a - x) * 0.43],
            c="#287f8b",
            lw=2.8,
            solid_capstyle="butt",
        )

    if upstairs:
        for home in shop.homes:
            for role, name in USE_LABEL.items():
                for room in connected({p for p in home if level[p]["kind"] == role}):
                    label(ax, room, name, 8.8)
        public = shop.hall if shop.hall else shop.deck
        label(ax, public, "Common hall" if shop.hall else "Open gallery", 9)
    else:
        for kind, title in (("Retail", "Sales"), ("Storage", "Stock")):
            for room in connected({p for p, r in level.items() if r["kind"] == kind}):
                label(ax, room, title, 7.7)
        shop_x, shop_y = marked(level, "shop")
        ax.scatter(
            shop_x,
            shop_y - 0.42,
            marker="^",
            s=35,
            color=GOLD,
            edgecolors=INK,
            lw=0.6,
            zorder=4,
        )
    toe = marked(shop.grade, "lower")
    top = marked(shop.upper, "upper")
    ax.annotate(
        "",
        xy=top,
        xytext=toe,
        arrowprops={
            "arrowstyle": "-|>",
            "lw": 1.5,
            "color": TEAL,
            "shrinkA": 0,
            "shrinkB": 0,
        },
    )
    ax.set(xlim=(-0.65, w - 0.35), ylim=(-0.9, h - 0.35), aspect="equal")
    ax.axis("off")


def scale_bar(ax, y):
    axes = ax.get_xaxis_transform()
    ax.plot([0, 5], [y, y], transform=axes, clip_on=False, c=INK, marker="|", lw=1)
    ax.text(5.5, y, "5 m", transform=axes, va="center", size=8, color=INK)


def changed(first, second, typed=True):
    def category(level, p):
        if p not in level:
            return "Absent"
        kind = level[p]["kind"]
        return kind if typed or kind in STRUCTURE else "Room"

    return sum(
        category(first, p) != category(second, p) for p in first.keys() | second.keys()
    )


def present(first, second, output):
    if set(first.grade) != set(second.grade) or not first.hall or second.hall:
        raise ValueError(
            "Expected an enclosed hall and an open gallery above identical grade cells"
        )
    w, h = (max(p[i] for p in first.grade) + 1 for i in (0, 1))
    if not all(set(s.upper) <= set(s.grade) for s in (first, second)):
        raise ValueError("Upper support extends beyond the registered shop footprint")
    mask = digest({p: 0 for p in first.grade})
    grade_delta, upper_delta = (
        changed(first.grade, second.grade),
        changed(first.upper, second.upper),
    )
    structural_delta = changed(first.upper, second.upper, typed=False)
    union = len(first.upper.keys() | second.upper.keys())
    print(
        f"Shared grade {w} x {h}, {len(first.grade)} cells, canonical mask {mask}. Types differ at {grade_delta} cells."
    )
    print(
        f"Upper union {union}, intersection {len(first.upper.keys() & second.upper.keys())}, {upper_delta} typed or absent changes, {structural_delta} changes with room uses pooled."
    )
    for s in (first, second):
        print(
            f"Seed {s.seed}: upper {len(s.upper)}, structural signature {s.signature()}, bedrooms {s.beds}, private areas {list(map(len, s.homes))}, outdoor deck {len(s.deck)}, enclosed hall incl. gate {len(s.hall)}, window edges {len(s.windows)}."
        )
    if first.signature() == second.signature():
        raise ValueError(
            "The two upper storeys have the same canonical structural signature"
        )

    plt.rcParams.update({"font.family": "DejaVu Sans", "font.size": 11})
    fig = plt.figure(figsize=(13.8, 10.4), facecolor=PAPER)

    def text(x, y, value, **kwargs):
        fig.text(x, y, value, color=kwargs.pop("color", INK), va="top", **kwargs)

    text(
        0.044,
        0.969,
        "One shop footprint, two upper-floor plans",
        size=27,
        weight="bold",
    )
    text(
        0.046,
        0.917,
        f"Both shops occupy the same {len(first.grade)} one-metre squares within a {w} × {h} m envelope. Street frontage faces down in every plan.",
        size=12.4,
        color=MUTED,
    )
    for i, s in enumerate((first, second)):
        x = 0.045 + i * 0.495
        text(
            x,
            0.863,
            "Enclosed common hall" if s.hall else "Open rear gallery",
            size=18,
            weight="bold",
        )
        text(
            x,
            0.830,
            f"Seed {s.seed:,}   ·   Flats A / B / C have {' / '.join(map(str, s.beds))} bedrooms",
            size=11.2,
        )
        ax = fig.add_axes((x, 0.366, 0.422, 0.444))
        floor_map(ax, s, True, w, h)
        scale_bar(ax, -0.055)
        text(
            x,
            0.337,
            f"{len(s.upper)} upper cells   ·   {len(s.deck)} m² open deck   ·   {len(s.hall)} m² enclosed hall",
            size=10.5,
            weight="semibold",
        )
        text(
            x,
            0.314,
            "Private floor A / B / C     "
            + " / ".join(str(len(home)) for home in s.homes)
            + " m²",
            size=9.5,
            color=MUTED,
        )
        grade = fig.add_axes((x, 0.094, 0.206, 0.188))
        floor_map(grade, s, False, w, h)
        counts = Counter(r["kind"] for r in s.grade.values())
        text(x + 0.224, 0.269, "Ground floor", size=12, weight="bold")
        text(
            x + 0.224,
            0.240,
            f"{counts['Retail']} m² sales\n{counts['Storage']} m² stock",
            size=10.4,
            linespacing=1.5,
        )
        text(x + 0.224, 0.186, "▲   Shop entrance", size=9, color=MUTED)
        scale_bar(grade, -0.055)
    fig.add_artist(
        Line2D(
            [0.509, 0.509],
            [0.103, 0.866],
            transform=fig.transFigure,
            color="#ccd0c5",
            lw=1,
        )
    )
    text(
        0.046,
        0.069,
        "A / B / C   private entries       ◆   common entry       →   stair ascent       ━   hall window",
        size=10.3,
        weight="semibold",
        color=TEAL,
    )
    text(
        0.046,
        0.042,
        f"{grade_delta}/{len(first.grade)} grade cells change type. Of {union} upper positions, {structural_delta} change structure or presence and {upper_delta} differ when room use is included.",
        size=10.5,
        color=MUTED,
    )
    fig.savefig(output, dpi=165, facecolor=PAPER)
    plt.close(fig)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("hall_csv", type=Path)
    parser.add_argument("gallery_csv", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    present(inspect(args.hall_csv), inspect(args.gallery_csv), args.output)
