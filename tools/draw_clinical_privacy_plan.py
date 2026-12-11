"""Compare fixed clinical screens, signed working paths, and sampled sightlines."""

import argparse
from collections import defaultdict
import csv
from dataclasses import dataclass
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle

from draw_guest_suite_atlas import boundary

PAPER = "#f6f7f3"
INK = "#18343d"
MUTED = "#4d6570"
PANEL = "#08766e"
DOOR = "#bb6b31"
OPERATING = "#617c8a"
SIGHT = "#956231"
STOPPED = "#a3455b"
FLOORS = {"Exam": "#e3e9e5", "Door": "#f0e1c9", "Hall": "#d9e5e9"}
FIXTURES = {
    "Cot": ("Cot", "#bddaef"), "BedFoot": ("", "#bddaef"),
    "Wash": ("W", "#b9dcdb"), "WashPrep": ("W/P", "#b9dcdb"),
    "SterilePrep": ("P", "#b9dcdb"), "Records": ("Rec", "#ecd6aa"),
    "Chair": ("Ch", PAPER), "Counter": ("C", PAPER), "Lamp": ("L", PAPER),
    "Table": ("T", PAPER), "Shelf": ("Sh", PAPER),
}
SIDES = ((0, -1), (1, 0), (0, 1), (-1, 0))


def point(row, prefix=""):
    return float(row[prefix + "x"]), float(row[prefix + "y"])


@dataclass
class Exam:
    key: tuple
    version: int
    rows: dict

    def frame(self):
        record, = self.rows["room"]
        door, hall = point(record), point(record, "to_")
        dx, dy = door[0] - hall[0], door[1] - hall[1]
        if (dx, dy) not in SIDES:
            raise ValueError(f"Non-cardinal entrance in {self.key}")

        def project(p):
            x, y = p[0] - door[0], p[1] - door[1]
            return -dy * x + dx * y, dx * x + dy * y

        return project

    def segments(self, kind):
        return {frozenset((point(r), point(r, "to_"))) for r in self.rows[kind]}

    def check(self):
        free = {point(r) for r in self.rows["cell"]} - {point(r) for r in self.rows["fixture"]}
        walls = {frozenset((point(r), point(r, "to_"))) for r in self.rows["edge"] if r["label"] != "Door"}
        reserve = {point(r) for r in self.rows["reserve"]}
        approaches = {point(r, "to_") for r in self.rows["use"]}
        screens = self.segments("panel")
        for pair in screens | self.segments("route"):
            a, b = sorted(pair)
            if (not pair <= free or pair in walls or (b[0] - a[0], b[1] - a[1]) not in SIDES):
                raise ValueError(f"Obstructed signed crossing {a} to {b} in {self.key}")
        if any(pair & (reserve | approaches) for pair in screens):
            raise ValueError(f"Panel uses an occupied clinical contact in {self.key}")
        if screens & self.segments("route"):
            raise ValueError(f"Operating path crosses the screen in {self.key}")


def read(paths):
    groups = defaultdict(lambda: defaultdict(list))
    for path in paths:
        with path.open(encoding="utf-8-sig", newline="") as file:
            for row in csv.DictReader(file, delimiter="\t"):
                key = tuple(int(row[k]) for k in ("seed", "campus_x", "campus_y", "level", "room_x", "room_y"))
                groups[key, int(row["generator"])][row["record"]].append(row)
    return {key: Exam(*key, rows) for key, rows in groups.items()}


def signatures(room, kind, omit=None):
    return {(r["label"], point(r), point(r, "to_")) for r in room.rows[kind]
            if r["label"] != omit}


def pair(exams, address, earlier, later):
    key = tuple(map(int, address.split(":")))
    current, archive = exams[key, later], exams[key, earlier]
    for room in (current, archive):
        room.check()
    if not current.rows["panel"] or archive.rows["panel"]:
        raise ValueError(f"Expected one fitted and one archived room at {key}")
    for kind in ("cell", "edge", "fixture", "reserve", "room"):
        if signatures(current, kind) != signatures(archive, kind):
            raise ValueError(f"Geometry changed outside the screen at {key}")
    for kind in ("use", "unreached", "distance"):
        if signatures(current, kind, "Consultation chair") != signatures(archive, kind, "Consultation chair"):
            raise ValueError(f"Clinical fixture reachability or distance changed at {key}")
    if any(row["label"] == "Consultation chair" for row in current.rows["unreached"]):
        raise ValueError(f"Consultation chair cannot be approached at {key}")
    if current.segments("sight") != archive.segments("sight"):
        raise ValueError(f"Baseline sight samples differ at {key}")
    if not any(row["label"] == "Blocked" for row in current.rows["sight"]):
        raise ValueError(f"Screen intercepts no exported sight sample at {key}")
    return current, archive


def line(ax, a, b, **style):
    ax.plot(*zip(a, b, strict=True), **style)


def panel(ax, room, bounds):
    frame = room.frame()
    floors = {frame(point(row)): row["label"] for row in room.rows["cell"]}
    for (x, y), label in floors.items():
        ax.add_patch(Rectangle((x - 0.5, y - 0.5), 1, 1, facecolor=FLOORS[label],
                               edgecolor=PAPER, linewidth=0.8, zorder=1))
    for a, label in floors.items():
        if label != "Exam":
            continue
        for dx, dy in SIDES:
            b = a[0] + dx, a[1] + dy
            if b not in floors:
                ax.plot(*boundary(a, b), color=INK, lw=1.45, zorder=2)
    for row in room.rows["edge"]:
        a, b = frame(point(row)), frame(point(row, "to_"))
        color = {"Wall": INK, "Window": "#4c93a5", "Door": DOOR}[row["label"]]
        ax.plot(*boundary(a, b), color=color, lw=1.45, zorder=2)
    ax.plot(*boundary((0, 0), (0, 1)), color=DOOR, lw=2.25, zorder=3)
    for row in room.rows["reserve"]:
        x, y = frame(point(row))
        ax.add_patch(Rectangle((x - 0.5, y - 0.5), 1, 1, facecolor="none",
                               edgecolor="#826b4c", hatch="//", linewidth=0.35, zorder=3))
    for segment in room.segments("route"):
        a, b = sorted(map(frame, segment))
        line(ax, a, b, color=OPERATING, lw=1.15, alpha=0.64, zorder=3)
    for row in room.rows["fixture"]:
        x, y = frame(point(row))
        short, fill = FIXTURES.get(row["label"], (row["label"][:2], PAPER))
        ax.add_patch(Rectangle((x - 0.38, y - 0.38), 0.76, 0.76, facecolor=fill,
                               edgecolor=MUTED, linewidth=0.8, zorder=4))
        ax.text(x, y, short, ha="center", va="center", color=INK, fontsize=7.1, zorder=5)
    for row in room.rows["sight"]:
        a, b = frame(point(row)), frame(point(row, "to_"))
        color = STOPPED if row["label"] == "Blocked" else SIGHT
        line(ax, a, b, color=color, lw=1.03, alpha=0.76, ls="--", zorder=6)
    for row in room.rows["use"]:
        x, y = frame(point(row, "to_"))
        ax.scatter(x, y, c=INK, s=11, linewidth=0.6, edgecolors=PAPER, zorder=7)
    for pair in room.segments("panel"):
        a, b = sorted(map(frame, pair))
        x, y = boundary(a, b)
        x = [sum(x) / 2 + (v - sum(x) / 2) * 0.966 for v in x]
        y = [sum(y) / 2 + (v - sum(y) / 2) * 0.966 for v in y]
        ax.plot(x, y, color=PANEL, lw=4.05, solid_capstyle="round", zorder=8)
    ax.annotate("Hall", (0, -0.8), (0, -1.75), color=MUTED, ha="center", fontsize=8,
                arrowprops={"arrowstyle": "->", "color": MUTED, "lw": 0.85})
    count = len(room.rows["sight"])
    hidden = sum(r["label"] == "Blocked" for r in room.rows["sight"])
    seed, cx, cy, level, x, y = room.key
    floor = "Grade" if level == 0 else f"L{level}"
    group = "Compact consult" if room.rows["room"][0]["label"] == "Compact" else "Exam"
    ax.text(0, 1.095, f"Seed {seed} · {floor} {group}",
            transform=ax.transAxes, color=INK, fontsize=11.7, weight="bold")
    ax.text(0, 1.03, f"v{room.version} · {hidden} of {count} sampled rays screened",
            transform=ax.transAxes, color=MUTED, fontsize=9.3)
    ax.text(0, -0.043, f"Campus ({cx}, {cy})   Room ({x}, {y})",
            transform=ax.transAxes, color=MUTED, fontsize=7.8)
    ax.set(xlim=bounds[0], ylim=bounds[1], aspect="equal")
    ax.set_axis_off()


def draw(pairs, output):
    rooms = [current for current, _ in pairs] + [archive for _, archive in pairs]
    points = [r.frame()(point(row)) for r in rooms for row in r.rows["cell"]]
    xs, ys = zip(*points, strict=True)
    bounds = (min(xs) - 0.72, max(xs) + 0.72), (-2.05, max(ys) + 0.74)
    fig, axes = plt.subplots(2, len(pairs), squeeze=False, figsize=(4.9 * len(pairs), 10.4),
                             facecolor=PAPER)
    fig.subplots_adjust(left=0.055, right=0.96, bottom=0.197, top=0.815, hspace=0.38, wspace=0.19)
    fig.text(0.055, 0.949, "Clinical privacy plans", color=INK, fontsize=28, weight="bold")
    fig.text(0.056, 0.909, "The same signed examination rooms before and after the fitted screen",
             color=MUTED, fontsize=11.4)
    for ax, room in zip(axes.flat, rooms, strict=True):
        panel(ax, room, bounds)
    legend = [
        Line2D([], [], color=PANEL, lw=3.5, label="Fixed privacy screen"),
        Line2D([], [], color=DOOR, lw=2.2, label="Existing door"),
        Line2D([], [], color=OPERATING, lw=1.15, label="Operating route"),
        Line2D([], [], color=INK, marker="o", lw=0, label="Working contact"),
        Line2D([], [], color=SIGHT, ls="--", label="Clear sight sample"),
        Line2D([], [], color=STOPPED, ls="--", label="Blocked sight sample"),
        Patch(facecolor=PAPER, edgecolor="#826b4c", hatch="//", label="Stretcher reserve"),
    ]
    fig.legend(handles=legend, loc="lower center", bbox_to_anchor=(0.5, 0.082), ncol=4,
               frameon=False, fontsize=9.1, labelcolor=INK, columnspacing=1.9)
    fig.text(0.055, 0.064, "W  Wash    P  Sterile preparation    W/P  Combined station    Rec  Records    Ch  Chair",
             color=MUTED, fontsize=9)
    fig.text(0.055, 0.038, "One tile per square. Sampled rays start at three positions in the hall "
             "and target cot centers or the records approach with the door open.",
             color=MUTED, fontsize=8.8)
    fig.savefig(output, dpi=180, facecolor=PAPER)
    plt.close(fig)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plans", nargs="+", type=Path, help="TSVs from the clinical_privacy_plan example")
    parser.add_argument("--case", action="append", required=True,
                        help="seed:campus_x:campus_y:level:room_x:room_y")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--earlier", type=int, default=119)
    parser.add_argument("--later", type=int, default=120)
    args = parser.parse_args()
    exams = read(args.plans)
    pairs = [pair(exams, address, args.earlier, args.later) for address in args.case]
    args.out.parent.mkdir(parents=True, exist_ok=True)
    draw(pairs, args.out)
    for current, _ in pairs:
        rays = current.rows["sight"]
        print(current.key, sum(r["label"] == "Blocked" for r in rays), "of", len(rays), "rays screened")


if __name__ == "__main__":
    main()
