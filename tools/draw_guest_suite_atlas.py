"""Plot a signed v119 suite atlas and the same addresses in the preceding generator."""

import argparse
from collections import Counter, defaultdict
import csv
from dataclasses import dataclass
from pathlib import Path
import re

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle

PAPER = "#f7f7f2"
INK = "#192f3b"
MUTED = "#4c656e"
ROUTE = "#8e3157"
BED_ROUTE = "#69728a"
DOOR = "#b96329"
USE = "#155f72"
DECOR = "#946114"
ZONE = {
    "Approach": "#e4ebeb",
    "Bedroom": "#e7e6df",
    "Entry": "#c8d9e5",
    "Circulation": "#e2edf5",
    "Sleeping": "#cfdfcf",
    "Storage": "#ebd9bd",
    "Working": "#dcd6eb",
    "Seating": "#f1dfc7",
    "Media": "#d5dbeb",
    "Bathing": "#b8d9dd",
}
LAYOUTS = ("Compact", "Standard", "Extended")
TIERS = ("Serviceable", "Refined", "Premium")
FIXTURE_LABEL = {
    "BedFoot": "", "Cot": "Bed", "Wardrobe": "W", "Shelf": "Sh",
    "Chair": "Ch", "Table": "T", "Counter": "C", "Lamp": "L",
    "Television": "TV", "Sink": "S", "Toilet": "WC", "Tub": "Tub", "Shower": "Shw",
}
DECOR_LABEL = {
    "Stationery": "St", "DeskReading": "Rd", "CeramicAndTree": "Ct", "ShelfCollection": "Sc",
}
DIRECTIONS = ((0, 1), (1, 0), (0, -1), (-1, 0))


def point(row, prefix=""):
    return int(row[prefix + "x"]), int(row[prefix + "y"])


def words(value):
    return re.sub(r"(?<=[a-z])(?=[A-Z])", " ", value)


@dataclass
class Suite:
    address: tuple
    generator: int
    rows: dict

    def record(self, kind):
        return self.rows[kind][0]

    @property
    def layout(self):
        return self.record("suite")["label"]

    @property
    def style(self):
        return self.record("suite")["value"]

    @property
    def tier(self):
        return self.record("finish")["label"]

    @property
    def area(self):
        return {row["label"]: int(row["value"]) for row in self.rows["area"]}

    def frame(self):
        threshold = next(row for row in self.rows["threshold"] if row["label"] == "Guest")
        entrance = point(threshold)
        outside = point(threshold, "to_")
        dx, dy = (a - b for a, b in zip(entrance, outside, strict=True))
        if (dx, dy) not in DIRECTIONS:
            raise ValueError(f"Non-cardinal entry at {self.address}")

        def project(p):
            x, y = (a - b for a, b in zip(p, entrance, strict=True))
            return -dy * x + dx * y, dx * x + dy * y

        return project

    def check(self):
        cells = {point(row): row["label"] for row in self.rows["cell"]}
        solids = {point(row) for row in self.rows["fixture"]}
        blocks = {
            frozenset((point(row), point(row, "to_")))
            for row in self.rows["edge"] if row["label"] in {"Wall", "Window"}
        }
        if len(cells) != len(self.rows["cell"]) or self.area["Net"] != len(cells) - 1:
            raise ValueError(f"Zone areas disagree at {self.address} in v{self.generator}")
        for row in self.rows["path"]:
            a, b = point(row), point(row, "to_")
            if (a not in cells or b not in cells or a in solids or b in solids
                    or (b[0] - a[0], b[1] - a[1]) not in DIRECTIONS
                    or frozenset((a, b)) in blocks):
                raise ValueError(f"Obstructed plotted path {a} to {b} at {self.address}")
        if self.layout != "Archived":
            advertised = {point(row) for row in self.rows["use"] if row["label"] != "Bed"}
            if advertised - cells.keys() or advertised & solids:
                raise ValueError(f"Obstructed fitted use at {self.address}")
            bath = [row for row in self.rows["path"] if row["label"] == "Bath"]
            if self.tier not in TIERS or not bath:
                raise ValueError(f"Fitted suite lacks a finish or bath route at {self.address}")
            entry = next(row for row in self.rows["threshold"] if row["label"] == "Guest")
            wet = next(row for row in self.rows["threshold"] if row["label"] == "Bath")
            if (point(bath[0]) != point(entry) or point(bath[-1], "to_") != point(wet)
                    or point(bath[-1]) != point(wet, "to_")
                    or any(point(a, "to_") != point(b) for a, b in zip(bath, bath[1:]))):
                raise ValueError(f"Bath route misses its signed thresholds at {self.address}")


def read(paths):
    groups = defaultdict(lambda: defaultdict(list))
    for path in paths:
        with path.open(encoding="utf-8-sig", newline="") as file:
            for row in csv.DictReader(file, delimiter="\t"):
                address = tuple(int(row[key]) for key in (
                    "seed", "building_x", "building_y", "level", "entrance_x", "entrance_y"
                ))
                groups[address, int(row["generator"])][row["record"]].append(row)
    suites = {key: Suite(*key, rows) for key, rows in groups.items()}
    for suite in suites.values():
        if len(suite.rows["suite"]) != 1:
            raise ValueError(f"Duplicate suite export at {suite.address}")
        suite.check()
    return suites


def choose(suites, baseline, current):
    def decoration_kinds(suite):
        return {row["label"] for row in suite.rows["decor"] if row["label"] in DECOR_LABEL}

    selected = []
    for layout in LAYOUTS:
        candidates = [
            suite for suite in suites.values()
            if suite.generator == current and suite.layout == layout
            and (suite.address, baseline) in suites
        ]
        if not candidates:
            raise ValueError(f"No {layout.lower()} suite has an archived address match")
        seen = {suite.address[0] for suite in selected}
        styles = {suite.style for suite in selected}
        tiers = {suite.tier for suite in selected}
        shown = set().union(*(decoration_kinds(suite) for suite in selected))
        selected.append(min(candidates, key=lambda suite: (
            suite.address[0] in seen, suite.tier in tiers, suite.style in styles,
            -len(decoration_kinds(suite) - shown), suite.address,
        )))
    return selected


def choose_finish(suites, baseline, current):
    matched = defaultdict(lambda: defaultdict(list))
    for suite in suites.values():
        if suite.generator == current and suite.layout in LAYOUTS and (suite.address, baseline) in suites:
            size = suite.layout, suite.style, suite.area["Guest"], suite.area["Bath"]
            matched[size][suite.tier].append(suite)
    options = [by_tier for by_tier in matched.values() if all(tier in by_tier for tier in TIERS)]
    if not options:
        raise ValueError("No one size and property style has all three finish tiers")

    def footprint(suite):
        frame = suite.frame()
        return frozenset((frame(point(row)), row["label"] == "Bathing") for row in suite.rows["cell"])

    def prioritize(group):
        common = set.intersection(*[{footprint(s) for s in group[t]} for t in TIERS])
        return not common, -min(map(len, group.values()))

    group = min(options, key=prioritize)
    common = set.intersection(*[{footprint(s) for s in group[t]} for t in TIERS])
    if common:
        def rank(shape):
            matches = [s for tier in TIERS for s in group[tier] if footprint(s) == shape]
            return -len({s.address[0] for s in matches}), -len(matches), tuple(sorted(shape))

        chosen_shape = min(common, key=rank)
        group = {
            tier: [s for s in group[tier] if footprint(s) == chosen_shape] for tier in TIERS
        }
    selected = []
    for tier in TIERS:
        seen = {suite.address[0] for suite in selected}
        selected.append(min(group[tier], key=lambda suite: (
            suite.address[0] in seen, -len(suite.rows["decor"]), suite.address,
        )))
    return selected


def boundary(a, b):
    mx, my = (a[0] + b[0]) / 2, (a[1] + b[1]) / 2
    dx, dy = (a[1] - b[1]) / 2, (b[0] - a[0]) / 2
    return (mx - dx, mx + dx), (my - dy, my + dy)


def panel(ax, suite, bounds):
    project = suite.frame()
    cells = {project(point(row)): row["label"] for row in suite.rows["cell"]}
    for (x, y), zone in cells.items():
        ax.add_patch(Rectangle((x - 0.5, y - 0.5), 1, 1, facecolor=ZONE[zone],
                               edgecolor=PAPER, linewidth=0.85, zorder=1))
    for a, zone in cells.items():
        if zone == "Approach":
            continue
        for dx, dy in DIRECTIONS:
            b = a[0] + dx, a[1] + dy
            if b not in cells:
                ax.plot(*boundary(a, b), color=MUTED, lw=0.6, zorder=2)
    for row in suite.rows["edge"]:
        a, b = project(point(row)), project(point(row, "to_"))
        if a not in cells and b not in cells:
            continue
        color, lw = {"Wall": (INK, 1.8), "Door": (DOOR, 2.3), "Window": ("#5c99a9", 2.1)}[row["label"]]
        ax.plot(*boundary(a, b), color=color, lw=lw, zorder=3, solid_capstyle="round")
    desks = {point(row) for row in suite.rows["zone-fixture"] if row["label"] == "Working"}
    for row in suite.rows["fixture"]:
        x, y = project(point(row))
        label = FIXTURE_LABEL.get(row["label"], row["label"][:2])
        if row["label"] == "Table" and point(row) in desks:
            label = "Desk"
        ax.add_patch(Rectangle((x - 0.36, y - 0.36), 0.72, 0.72, facecolor="#fcfcf7",
                               edgecolor=MUTED, linewidth=0.85, zorder=4))
        if label:
            ax.text(x, y, label, ha="center", va="center", color=INK, fontsize=7.1, zorder=5)
    for row in suite.rows["path"]:
        if row["label"] != "Bath":
            a, b = project(point(row)), project(point(row, "to_"))
            ax.plot(*zip(a, b, strict=True), color=BED_ROUTE, lw=1.0, ls="--", zorder=6)
    for row in suite.rows["path"]:
        if row["label"] == "Bath":
            a, b = project(point(row)), project(point(row, "to_"))
            ax.plot(*zip(a, b, strict=True), color=ROUTE, lw=1.7, zorder=7)
    for contact in {project(point(row)) for row in suite.rows["use"]}:
        ax.scatter(*contact, c=USE, s=11, linewidth=0.6, edgecolors=PAPER, zorder=8)
    for row in suite.rows["decor"]:
        if label := DECOR_LABEL.get(row["label"]):
            x, y = project(point(row))
            ax.text(x + 0.35, y + 0.43, label, color=PAPER, fontsize=6.1, ha="center", va="center",
                    bbox={"boxstyle": "round,pad=0.18", "facecolor": DECOR, "edgecolor": PAPER,
                          "linewidth": 0.55}, zorder=9)
    arrival = {"Corridor": "Hall", "OutdoorGallery": "Gallery", "OutdoorGrade": "Court"}[
        suite.record("access")["label"]
    ]
    ax.annotate(arrival, xy=(0, -0.75), xytext=(0, -1.75), color=MUTED, ha="center", fontsize=8.2,
                arrowprops={"arrowstyle": "->", "color": MUTED, "lw": 0.85})
    seed, bx, by, level, x, y = suite.address
    header = (
        f"v{suite.generator} · {words(suite.style)}" if suite.layout == "Archived"
        else f"{suite.layout} · {suite.tier}"
    )
    ax.text(0, 1.12, header, transform=ax.transAxes, fontsize=12.4, weight="bold", color=INK)
    ax.text(
        0, 1.04,
        f"{suite.area['Net']} tiles · {suite.area['Guest']} guest + {suite.area['Bath']} bath",
        transform=ax.transAxes, fontsize=9.5, color=MUTED,
    )
    ax.text(
        0, -0.045, f"Seed {seed} · building ({bx}, {by}) · L{level}\nEntry ({x}, {y})",
        transform=ax.transAxes, fontsize=7.7, color=MUTED, linespacing=1.28,
    )
    ax.set(xlim=bounds[0], ylim=bounds[1], aspect="equal")
    ax.set_axis_off()


def draw(suites, selected, baseline, current, output, title):
    archived = [suites[suite.address, baseline] for suite in selected]
    points = [s.frame()(point(row)) for s in [*selected, *archived] for row in s.rows["cell"]]
    xs, ys = zip(*points, strict=True)
    bounds = (min(xs) - 0.65, max(xs) + 0.65), (-2.12, max(ys) + 0.85)
    fig, axes = plt.subplots(2, 3, figsize=(15.8, 12), facecolor=PAPER)
    fig.subplots_adjust(left=0.057, right=0.964, bottom=0.181, top=0.789, wspace=0.16, hspace=0.38)
    fig.text(0.056, 0.953, title, color=INK, fontsize=30, weight="bold")
    fig.text(
        0.057, 0.910,
        f"Generator {current} layouts paired with the same signed entries in generator {baseline}",
        color=MUTED, fontsize=13,
    )
    fitted = [s for s in suites.values() if s.generator == current and s.layout in LAYOUTS]
    fig.text(0.057, 0.882, f"Sampled exports · {len(fitted)} fitted suites", color=MUTED, fontsize=9.5)
    counts = Counter((s.layout, s.tier) for s in fitted)
    for i, layout in enumerate(LAYOUTS):
        details = "   ".join(f"{tier} {counts[layout, tier]}" for tier in TIERS)
        fig.text(0.057 + i * 0.313, 0.853, f"{layout}  ·  {details}", color=MUTED, fontsize=9.1)
    for ax, suite in zip(axes.flat, [*selected, *archived], strict=True):
        panel(ax, suite, bounds)
    handles = [
        Patch(facecolor=color, edgecolor=PAPER, label=name)
        for name, color in ZONE.items() if name not in {"Approach", "Bedroom"}
    ]
    handles += [
        Line2D([], [], color=DOOR, lw=2.2, label="Door"),
        Line2D([], [], color="#5c99a9", lw=2.1, label="Window"),
        Line2D([], [], color=ROUTE, lw=1.7, label="Bath route"),
        Line2D([], [], color=BED_ROUTE, lw=1.1, ls="--", label="Bed route"),
        Line2D([], [], color=USE, marker="o", lw=0, label="Fixture approach"),
    ]
    fig.legend(handles=handles, loc="lower center", bbox_to_anchor=(0.5, 0.083), ncol=7,
               frameon=False, fontsize=9, labelcolor=INK, columnspacing=1.9)
    decoration_key = "   ".join(f"{label}  {words(kind)}" for kind, label in DECOR_LABEL.items())
    fig.text(0.057, 0.064, decoration_key, color=DECOR, fontsize=9.3)
    fig.text(0.057, 0.045, "W  Wardrobe   Sh  Shelf   Ch  Chair   T  Table   C  Counter   "
             "L  Lamp   S  Sink   WC  Toilet   Shw  Shower", color=MUTED, fontsize=8.8)
    fig.text(
        0.057, 0.027,
        "One square per world tile. Plans face inward from the signed entry contact. "
        "Routes assume open leaves and respect fitted fixtures and walls.",
        color=MUTED, fontsize=8.8,
    )
    fig.savefig(output, dpi=180, facecolor=PAPER)
    plt.close(fig)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plans", nargs="+", type=Path, help="TSVs from the guest_suite_atlas example")
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--baseline", type=int, default=118)
    parser.add_argument("--current", type=int, default=119)
    selection = parser.add_mutually_exclusive_group()
    selection.add_argument("--case", action="append", help="seed:building_x:building_y:level:entry_x:entry_y")
    selection.add_argument("--finish-compare", action="store_true", help="match size and property across tiers")
    args = parser.parse_args()
    suites = read(args.plans)
    if args.case:
        selected = [suites[tuple(map(int, address.split(":"))), args.current] for address in args.case]
        if len(selected) != 3 or any(s.layout not in LAYOUTS or (s.address, args.baseline) not in suites
                                     for s in selected):
            parser.error("select three fitted cases with archived counterparts")
        title = ("Guest suite plans" if tuple(s.layout for s in selected) == LAYOUTS
                 else "Signed guest suite witnesses")
    elif args.finish_compare:
        selected = choose_finish(suites, args.baseline, args.current)
        title = "One suite size, three finish tiers"
    else:
        selected = choose(suites, args.baseline, args.current)
        title = "Guest suite plans"
    args.out.parent.mkdir(parents=True, exist_ok=True)
    draw(suites, selected, args.baseline, args.current, args.out, title)
    for suite in selected:
        print(suite.layout, suite.tier, ":".join(map(str, suite.address)))


if __name__ == "__main__":
    main()
