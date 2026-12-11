"""Plot measured hotel plans with the v117 check-in and room-entry traces."""

import argparse
from collections import Counter, defaultdict
from collections.abc import Callable
from dataclasses import dataclass
import json
from pathlib import Path

from draw_hotel_section import point, read_plan
from draw_motel_plan import DIRECTIONS, fixture, segment
from matplotlib import pyplot as plt
from matplotlib.collections import LineCollection, PatchCollection
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle

PAPER = "#f5f7f6"
INK = "#162f3d"
MUTED = "#4d646b"
ROUTE = "#822847"
VISITOR = "#b43b54"
STAFF = "#147e79"
BED = "#709182"
WOOD = "#a17a53"
EDGE = {"Wall": "#36505c", "Window": "#247f98", "Door": "#c46d28"}
ZONES = {
    "Lobby": "#dfcbb2",
    "Hall": "#dce6e7",
    "Dining": "#eac38f",
    "Bar": "#eac38f",
    "Lounge": "#eac38f",
    "Kitchen": "#c4c9db",
    "Staff": "#c4c9db",
    "Storage": "#c4c9db",
    "Office": "#c4c9db",
    "Laundry": "#c4c9db",
    "StaffBath": "#9acbd4",
    "Bath": "#9acbd4",
    "Guest": "#ede4b8",
    "Opening": "#eef3f3",
}
Point = tuple[int, int]


def xy(p):
    return p["x"], p["y"]


def add(a, b):
    return a[0] + b[0], a[1] + b[1]


def delta(a, b):
    return a[0] - b[0], a[1] - b[1]


def unique(values, description):
    matches = list(values)
    if len(matches) != 1:
        raise ValueError(f"Expected one {description}; found {len(matches)}.")
    return matches[0]


def frame(origin, u, v):
    def project(p):
        x, y = delta(p, origin)
        return x * u[0] + y * u[1], x * v[0] + y * v[1]

    return project


def limits(points, project):
    u, v = zip(*(project(p) for p in points), strict=True)
    return min(u), max(u), min(v), max(v)


def trace(data, level):
    return [xy(p["point"]) if p["level"] == level else None for p in data["signed_trail"]]


def ports(floor):
    return {frozenset((point(row), point(row, "to_"))): row["label"] for row in floor["edge"]}


def check_trace(floor, path):
    borders = ports(floor)
    obstacles = {point(row) for row in floor["prop"]}
    cells = {point(row): row["label"] for row in floor["cell"]}
    for p in (p for p in path if p is not None):
        if p in obstacles or cells.get(p) == "Opening":
            raise ValueError(f"Route crosses a fixture or void at {p}.")
    for a, b in zip(path, path[1:]):
        if a is None or b is None:
            continue
        if delta(a, b) not in DIRECTIONS or borders.get(frozenset((a, b))) in {"Wall", "Window"}:
            raise ValueError(f"Route has an invalid planar step from {a} to {b}.")


@dataclass
class Hotel:
    name: str
    floors: dict
    entrance: Point
    project_grade: Callable[[Point], Point]
    project_suite: Callable[[Point], Point]
    desk: Point
    visitor: Point
    staff: Point
    level: int
    index: str
    doorway: Point
    rooms: dict
    warm: list
    cold: list

    @classmethod
    def read(cls, name, tsv, captures):
        floors = read_plan(tsv)
        side = floors[0]["site"][0]
        entrance = point(side)
        forward = point(side, "to_")
        project_grade = frame(entrance, (abs(forward[1]), abs(forward[0])), forward)
        def observed(phase):
            path = captures / phase / "frames" / "observed-route.json"
            return json.loads(path.read_text(encoding="utf-8"))

        warm, cold = observed("warm"), observed("cold")
        if any((r["seed"], r["generator"]) != (42, 117) for r in (warm, cold)):
            raise ValueError(f"{name}: expected native seed 42, generator 117.")
        issue = unique((e for e in warm["events"] if e.get("stop") == "check-in"), "check-in")
        entry = unique((e for e in cold["events"] if e.get("stop") == "suite-entered"), "suite entry")
        stay = issue["hotel_check_in"]["stay"]
        arrived = entry["hotel_check_in"]
        if (issue["hotel_check_in"]["result"] != "assigned"
                or not issue["hotel_check_in"]["door_locked"]
                or xy(stay["hotel"]) != entrance
                or arrived["stay"] != stay
                or not arrived["opened_with_key"]
                or entry["at"] != stay["suite"]):
            raise ValueError(f"{name}: native check-in and cold key entry disagree.")

        visitor = xy(issue["at"]["point"])
        grade = floors[0]
        desk_row = unique(
            (row for row in grade["prop"]
             if row["label"] == "Counter"
             and add(point(row), DIRECTIONS[int(row["value"])]) == visitor),
            "signed desk facing the observed visitor",
        )
        desk = point(desk_row)
        staff = add(desk, delta(desk, visitor))
        grade_cells = {point(r) for r in grade["cell"]}
        grade_props = {point(r) for r in grade["prop"]}
        if (not {staff, visitor} <= grade_cells or {staff, visitor} & grade_props
                or any(frozenset((desk, p)) in ports(grade) for p in (staff, visitor))):
            raise ValueError(f"{name}: the counter has an obstructed working face.")

        level = stay["suite"]["level"]
        doorway, hall = xy(stay["suite"]["point"]), xy(arrived["from"]["point"])
        floor = floors[level]
        threshold = unique(
            (r for r in floor["threshold"] if r["label"] == "Guest" and point(r) == doorway),
            "assigned guest threshold",
        )
        index = threshold["index"]
        rooms = {point(r): r["label"] for r in floor["cell"]
                 if r["index"] == index and r["label"] in {"Guest", "Bath"}}
        bath = unique(
            (r for r in floor["threshold"] if r["label"] == "Bath" and r["index"] == index),
            "assigned bath threshold",
        )
        inner = point(bath), point(bath, "to_")
        borders = ports(floor)
        if (point(threshold, "to_") != hall or borders.get(frozenset((doorway, hall))) != "Door"
                or borders.get(frozenset(inner)) != "Door"
                or {rooms.get(p) for p in inner} != {"Bath", "Guest"}):
            raise ValueError(f"{name}: the guest and bath edges do not match their labels.")
        cold_path = trace(cold, level)
        warm_path = trace(warm, 0)
        check_trace(floor, cold_path)
        check_trace(grade, warm_path)
        unique(
            (e for e in cold["events"] if e.get("hotel_key") == stay["suite"]
             and xy(e["from"]["point"]) == hall),
            "native key operation at the hall",
        )
        if [hall, doorway] != cold_path[-2:] or warm_path[-1] != visitor:
            raise ValueError(f"{name}: the route did not finish at the signed contact.")
        dx, dy = delta(doorway, hall)
        return cls(name, floors, entrance, project_grade, frame(doorway, (dx, dy), (-dy, dx)),
                   desk, visitor, staff, level, index, doorway, rooms, warm_path, cold_path)


def tile(u, v):
    return Rectangle((u - 0.5, v - 0.5), 1, 1)


def bed_footprints(ax, props, project):
    footprints = {point(r) for r in props if r["label"] in {"Cot", "BedFoot"}}
    fills = [tile(*project(p)) for p in footprints]
    ax.add_collection(PatchCollection(fills, fc=BED, ec="none", zorder=5))
    edges = [
        segment(project(p), project(add(p, direction)))
        for p in footprints
        for direction in DIRECTIONS
        if add(p, direction) not in footprints
    ]
    ax.add_collection(LineCollection(edges, color="#486e66", linewidths=0.72, zorder=5.1))


def plan(ax, floor, project, highlight=None):
    colors = defaultdict(list)
    for row in floor["cell"]:
        p, role = point(row), row["label"]
        color = ZONES.get(role, ZONES["Hall"])
        if highlight is not None and p not in highlight:
            color = "#edf1f0"
        colors[color].append(tile(*project(p)))
    for c, patches in colors.items():
        ax.add_collection(PatchCollection(patches, fc=c, ec="none", zorder=1))

    for kind, color in EDGE.items():
        widths = {"Wall": 0.50, "Window": 1.12, "Door": 1.34}
        lines = [
            segment(project(point(r)), project(point(r, "to_")))
            for r in floor["edge"]
            if r["label"] == kind
            and (highlight is None or point(r) in highlight or point(r, "to_") in highlight)
        ]
        ax.add_collection(LineCollection(lines, color=color,
                                          linewidths=widths[kind] * (1.65 if highlight else 1),
                                          zorder=4))
    if highlight is None:
        for row in floor["tread"]:
            u, v = project(point(row))
            ax.add_patch(Rectangle((u - 0.34, v - 0.34), 0.68, 0.68, fc="#776887",
                                   ec="none", zorder=2))
    props = [row for row in floor["prop"] if highlight is None or point(row) in highlight]
    if highlight is not None:
        bed_footprints(ax, props, project)
    for row in props:
        p, role = point(row), row["label"]
        u, v = project(p)
        if highlight is None:
            ax.add_patch(Rectangle((u - 0.27, v - 0.27), 0.54, 0.54, fc="#667173",
                                   ec="none", zorder=2))
            continue
        heading = delta(project(add(p, DIRECTIONS[int(row["value"])])), (u, v))
        if role == "BedFoot":
            continue
        elif highlight[p] == "Bath" and role == "Counter":
            ax.add_patch(Rectangle((u - 0.34, v - 0.34), 0.68, 0.68, fc="#e6f1f2",
                                   ec="#406975", lw=0.72, zorder=5))
            ax.plot([u, u + 0.24 * heading[0]], [v, v + 0.24 * heading[1]],
                    color="#406975", lw=1.05, zorder=6)
        else:
            fixture(ax, (u, v), role, heading)
    ax.set_aspect("equal")
    ax.set_axis_off()


def show_trace(ax, points, project):
    lines = [(project(a), project(b)) for a, b in zip(points, points[1:])
             if a is not None and b is not None]
    ax.add_collection(LineCollection(lines, color=PAPER, linewidths=3.5, zorder=7))
    ax.add_collection(LineCollection(lines, color=ROUTE, linewidths=1.70, zorder=8))


def mark(ax, point, color, size=28):
    ax.scatter(*point, s=size, color=color, edgecolor=PAPER, linewidth=0.9, zorder=10)


def scale(ax, length, u, v):
    ax.plot((u, u + length), (v, v), color=INK, lw=1.35, solid_capstyle="butt", zorder=12)
    ax.plot((u, u + length), (v, v), linestyle="none", marker="|", color=INK, zorder=12)
    ax.annotate(f"{length} m", (u + length / 2, v), xytext=(0, 5), textcoords="offset points",
                ha="center", fontsize=9, color=MUTED)


def plate_letters(ax, title, subtitle):
    ax.text(0, 1.13, title, transform=ax.transAxes, color=INK, fontsize=15, weight="bold")
    ax.text(0, 1.055, subtitle, transform=ax.transAxes, color=MUTED, fontsize=10)


def plot_grade(ax, hotel, height):
    floor = hotel.floors[0]
    project = hotel.project_grade
    a, b, c, d = limits((point(r) for r in floor["cell"]), project)
    plan(ax, floor, project)
    show_trace(ax, hotel.warm, project)
    mark(ax, project(hotel.visitor), VISITOR, 36)
    mark(ax, project(hotel.staff), STAFF, 36)
    x, y = project(hotel.desk)
    ax.add_patch(Rectangle((x - 0.46, y - 0.42), 0.92, 0.84, fc="none", ec=INK, lw=1.2, zorder=9))
    ax.set(xlim=(a - 2, b + 2), ylim=(-4.2, height + 1.1))
    ax.set_anchor("N")
    scale(ax, 10, b - 10, -2.9)
    ax.annotate("Street entry", project(hotel.entrance), xytext=(-8, -19), textcoords="offset points",
                fontsize=9, ha="right", color=MUTED)
    areas = Counter(r["label"] for r in floor["cell"] if r["label"] != "Opening")
    rooms = sum(r["label"] == "Guest" for f in hotel.floors.values() for r in f["threshold"])
    plate_letters(ax, f"{hotel.name} / Street level",
                  f"{b-a+1} × {d-c+1} m extent  ·  {sum(areas.values()):,} m² labeled floor  ·  {rooms} suites")
    ax.text(0, -0.06, f"Desk {hotel.desk}   ·   Guest {hotel.visitor}   ·   Staff {hotel.staff}",
            color=MUTED, fontsize=9, transform=ax.transAxes)
    labels = ("Lobby", "Dining", "Kitchen", "Lounge", "Storage", "Bar") if "Lobby" in areas else ("Dining",)
    for role in labels:
        pts = [project(point(r)) for r in floor["cell"] if r["label"] == role]
        u, v = map(lambda values: sum(values) / len(values), zip(*pts, strict=True))
        if role == "Lobby":
            u, v = max(u, 2), 8
        ax.text(u, v, role, color=INK, fontweight="medium", fontsize=8.5, ha="center",
                va="center", zorder=6, bbox=dict(fc=PAPER, ec="none", alpha=0.72, pad=1.1))
    if "Lobby" not in areas:
        ax.text(a, d + 13.0, "Street-level allocation", color=INK, fontsize=11, weight="bold")
        ax.text(a, d + 10.0,
                f"{areas['Guest']} m² guest rooms  ·  {areas['Bath']} m² guest baths\n"
                f"{areas['Hall']} m² public hall  ·  {areas['Dining']} m² dining",
                color=MUTED, fontsize=9.4, linespacing=1.6, va="top")


def plot_suite(ax, hotel, run, padding):
    project = hotel.project_suite
    floor = hotel.floors[hotel.level]
    a, b, c, d = limits(hotel.rooms, project)
    center = (c + d) / 2
    plan(ax, floor, project, hotel.rooms)
    show_trace(ax, hotel.cold, project)
    mark(ax, project(hotel.doorway), ROUTE, 34)
    ax.set(xlim=(-3.2, run + 1.4), ylim=(center - padding, center + padding))
    ax.set_anchor("W")
    scale(ax, 3, 4, center - padding + 0.28)
    ax.annotate("Keyed entry from hall", xy=(-0.55, 0), xytext=(0.2, center + padding - 0.83),
                arrowprops=dict(arrowstyle="-", color=ROUTE, lw=0.8), fontsize=9, color=ROUTE)
    areas = Counter(hotel.rooms.values())
    beds = sum(r["label"] == "Cot" and point(r) in hotel.rooms for r in floor["prop"])
    plate_letters(ax, f"{hotel.name} / Assigned suite",
                  f"Level {hotel.level}  ·  Suite index {hotel.index}  ·  Hall door {hotel.doorway}")
    ax.text(0, -0.065, f"{areas['Guest'] + areas['Bath']} m² net  ·  Guest {areas['Guest']} m²"
            f"  ·  Bath {areas['Bath']} m²  ·  {d-c+1} × {b-a+1} m  ·  {beds} bed{'s' if beds != 1 else ''}",
            fontsize=10, color=INK, transform=ax.transAxes)


def draw(hotels, output):
    fig = plt.figure(figsize=(17.2, 10.8), facecolor=PAPER)
    rows = fig.add_gridspec(2, 1, left=0.045, right=0.955, bottom=0.15, top=0.805,
                            hspace=0.34, height_ratios=(1.13, 1))
    grade_bounds = [limits((point(r) for r in h.floors[0]["cell"]), h.project_grade) for h in hotels]
    top = rows[0].subgridspec(1, 2, width_ratios=[b-a+4 for a, b, _, _ in grade_bounds], wspace=0.16)
    bottom = rows[1].subgridspec(1, 2, wspace=0.16)
    height = max(d for _, _, _, d in grade_bounds)
    suite_bounds = [limits(h.rooms, h.project_suite) for h in hotels]
    run = max(b for _, b, _, _ in suite_bounds)
    padding = max(d-c for _, _, c, d in suite_bounds) / 2 + 1.75
    for i, h in enumerate(hotels):
        plot_grade(fig.add_subplot(top[0, i]), h, height)
        plot_suite(fig.add_subplot(bottom[0, i]), h, run, padding)

    fig.text(0.045, 0.943, "Hotel blueprints", size=32, weight="bold", color=INK)
    fig.text(0.046, 0.908, "Seed 42 · Generator 117 · Measured floor plates and native check-in routes",
             size=13, color=MUTED)
    fig.add_artist(Line2D([0.045, 0.955], [0.877, 0.877], transform=fig.transFigure,
                          linewidth=0.85, color="#a6b8ba"))
    swatches = [
        Patch(fc=ZONES[role], label=label)
        for role, label in (("Lobby", "Lobby"), ("Hall", "Hall"), ("Dining", "Dining / bar / lounge"),
                            ("Staff", "Kitchen / staff / storage"), ("Guest", "Guest room"), ("Bath", "Bathroom"))
    ]
    notation = [
        Line2D([0], [0], color=EDGE["Window"], label="Window"),
        Line2D([0], [0], color=EDGE["Door"], label="Door"),
        Line2D([0], [0], color=ROUTE, lw=2, label="Observed footsteps"),
        Line2D([0], [0], marker="o", color=VISITOR, lw=0, label="Guest contact"),
        Line2D([0], [0], marker="o", color=STAFF, lw=0, label="Staff contact"),
        Patch(fc="#776887", label="Stair tread"),
    ]
    objects = [
        Patch(fc=BED, label="Bed footprint"), Patch(fc=WOOD, label="Table / chair"),
        Patch(fc="#736d7e", label="Shelf"), Patch(fc="#e6f1f2", ec="#406975", label="Bath fixture"),
    ]
    fig.legend(handles=swatches + notation + objects, loc="lower center", bbox_to_anchor=(0.5, 0.063),
               ncol=6, frameon=False, labelcolor=INK, fontsize=9.3)
    fig.text(0.045, 0.043, "Street plans share a scale. Suite details share a separate scale.",
             color=MUTED, fontsize=9.4)
    fig.text(0.045, 0.026, "Net suite area counts guest and bath floor cells. Furniture reflects the exported footprints and facing.",
             color=MUTED, fontsize=9.4)
    fig.savefig(output, dpi=160, facecolor=PAPER)
    plt.close(fig)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mixed_tsv", type=Path)
    parser.add_argument("dining_tsv", type=Path)
    parser.add_argument("routes", type=Path, help="Root containing mixed-42 and dining-42 capture folders.")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    draw([
        Hotel.read("Mixed-use Grand", args.mixed_tsv, args.routes / "mixed-42" / "v117"),
        Hotel.read("Dining34", args.dining_tsv, args.routes / "dining-42" / "v117"),
    ], args.output)


if __name__ == "__main__":
    main()
