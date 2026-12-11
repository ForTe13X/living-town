"""Draw two full floors and a matched pair of furnished studios from the regional export."""

import argparse
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.collections import LineCollection, PatchCollection
from matplotlib.patches import Rectangle
from studio_plan_audit import analyze, load

PAPER, INK = "#f6f4ed", "#23383b"
COLORS = {
    "Living": "#ccdaca",
    "Kitchen": "#efc697",
    "Bath": "#a8cdd6",
    "Circulation": "#e8ddba",
    "Opening": "#687875",
    "Staff": "#d4c8d5",
    "Storage": "#ddccc1",
    "Reading": "#c6c4d2",
    "Meeting": "#d4c8d5",
    "Service": "#d4c8d5",
    "Wall": "#465957",
    "Door": "#e6d19d",
}
FIXTURES = {
    "Cot": ("#48634d", 0.82, 0.49),
    "Counter": ("#a57450", 0.80, 0.43),
    "Table": ("#887969", 0.60, 0.60),
    "Chair": ("#81756d", 0.36, 0.36),
    "Shelf": ("#776e7a", 0.73, 0.28),
    "Lamp": ("#928455", 0.24, 0.24),
}


def draw(ax, cells, edges, t, lens=None):
    world_points = {p: t(p) for p in cells if lens is None or p in lens}
    x0 = min(x for x, y in world_points.values()) - 0.53
    x1 = max(x for x, y in world_points.values()) + 0.53
    y0 = min(y for x, y in world_points.values()) - 0.53
    y1 = max(y for x, y in world_points.values()) + 0.53
    shapes, paints, props, inks, stair_lines = [], [], [], [], []
    for p, (x, y) in world_points.items():
        r = cells[p]
        shapes.append(Rectangle((x - 0.5, y - 0.5), 1, 1))
        paints.append(COLORS.get(r["kind"], "#d8d1c5"))
        if r["fixture"]:
            color, width, height = FIXTURES[r["fixture"]]
            facing = int(r["facing"])
            d = [(0, -1), (1, 0), (0, 1), (-1, 0)][facing % 4]
            front = t((p[0] + d[0], p[1] + d[1]))
            if front[0] != x:
                width, height = height, width
            props.append(Rectangle((x - width / 2, y - height / 2), width, height))
            inks.append(color)
        if r["stair"] == "tread":
            for shift in (-0.26, 0.16):
                stair_lines.append([(x - 0.36, y + shift), (x + 0.36, y + shift)])
    ax.add_collection(
        PatchCollection(shapes, facecolors=paints, edgecolors=PAPER, linewidths=0.13)
    )
    ax.add_collection(PatchCollection(props, facecolors=inks, edgecolors="none"))
    styles = {"Wall": (INK, 1.0), "Window": ("#427e8b", 1.65), "Door": ("#bc702c", 1.8)}
    for kind, (color, thickness) in styles.items():
        segments = []
        for (a, b), (role, _) in edges.items():
            if role != kind or (a not in world_points and b not in world_points):
                continue
            x, y = t(a)
            u, v = t(b)
            mx, my = (x + u) / 2, (y + v) / 2
            dx, dy = (y - v) / 2, (u - x) / 2
            segments.append([(mx - dx, my - dy), (mx + dx, my + dy)])
        ax.add_collection(LineCollection(segments, colors=color, linewidths=thickness))
    ax.add_collection(LineCollection(stair_lines, colors=INK, linewidths=0.8))
    ax.set(xlim=(x0, x1), ylim=(y0, y1), aspect="equal")
    ax.axis("off")


def render(directory, output):
    site, floors, edges, _ = load(directory)
    audit = analyze(directory)
    door = int(site["door_x"]), int(site["door_y"])
    inward = int(site["inward_x"]), int(site["inward_y"])

    def project(p):
        x, y = p[0] - door[0], p[1] - door[1]
        return (y if inward[0] else x), x * inward[0] + y * inward[1]

    facets = []
    for p, r in floors[1].items():
        if r["owner"] != p:
            continue
        members = {q for q, v in floors[1].items() if v["owner"] == p}
        cot = [
            next(q for q in members if floors[z][q]["fixture"] == "Cot") for z in (1, 2)
        ]
        if cot[0] != cot[1]:
            facets.append((len(members), p, members))
    if not facets:
        raise ValueError(
            "Expected a matched suite with different furnished bed positions"
        )
    _, _, members = min(facets, key=lambda f: (abs(f[0] - 48), f[1]))
    fig = plt.figure(figsize=(14, 8), facecolor=PAPER)

    def label(x, y, title, size, weight="normal", colour=INK):
        fig.text(
            x,
            y,
            title,
            fontsize=size,
            fontweight=weight,
            color=colour,
            fontfamily="DejaVu Sans",
        )

    label(
        0.042,
        0.924,
        "One shared stair, fourteen independently entered studios",
        23,
        "bold",
    )
    label(
        0.043,
        0.878,
        f"Regional seed {site['seed']}   ·   {site['units']} homes   ·   28 × 32 m street envelope   ·   each square is one metre",
        11,
    )
    for z, (left, title) in enumerate(
        ((0.047, "Ground floor"), (0.374, "Ordinary upper floor"))
    ):
        label(left, 0.802, title, 16, "bold")
        ax = fig.add_axes([left, 0.245, 0.28, 0.53])
        draw(ax, floors[z], edges[z], project)
        metrics = audit["floors"][z]
        label(
            left,
            0.196,
            f"{metrics['suite_count']} studios   ·   {metrics['private']} private squares",
            10,
            "bold",
        )
        label(left, 0.160, f"{metrics['common_or_other']} other supported squares", 10)
        if z == 1:
            points = {project(q) for q in members}
            outline = []
            for x, y in sorted(points):
                for dx, dy in ((0, 1), (1, 0), (0, -1), (-1, 0)):
                    if (x + dx, y + dy) in points:
                        continue
                    mid_x, mid_y = x + dx / 2, y + dy / 2
                    outline.append(
                        [
                            (mid_x - dy / 2, mid_y + dx / 2),
                            (mid_x + dy / 2, mid_y - dx / 2),
                        ]
                    )
            ax.add_collection(
                LineCollection(
                    outline, colors="#a0444c", linewidths=1.5, linestyles="--"
                )
            )
    label(0.703, 0.802, "The same studio upstairs", 14, "bold")
    label(0.704, 0.765, "One private threshold and a movable bed.", 9)
    for z, bottom in [(1, 0.52), (2, 0.245)]:
        ax = fig.add_axes([0.716, bottom, 0.23, 0.16])
        draw(ax, floors[z], edges[z], project, members)
        label(
            0.704,
            bottom + 0.175,
            f"Level {z}   ·   {len(members)} private squares",
            10,
            "bold",
        )
    entries = [
        ("Living / sleeping", "Living"),
        ("Kitchen", "Kitchen"),
        ("Bath", "Bath"),
        ("Shared hall", "Circulation"),
        ("Storage / service", "Storage"),
        ("Door", "#bc702c"),
        ("Window", "#427e8b"),
        ("Bed", "#48634d"),
    ]
    for (name, role), x in zip(
        entries, (0.044, 0.196, 0.293, 0.372, 0.491, 0.649, 0.735, 0.838)
    ):
        fig.add_artist(
            Rectangle(
                (x, 0.078),
                0.012,
                0.014,
                transform=fig.transFigure,
                facecolor=COLORS.get(role, role),
                edgecolor="none",
            )
        )
        label(x + 0.016, 0.076, name, 8)
    label(
        0.044,
        0.031,
        "Street at lower edge. Dashed outline identifies the apartment enlarged at right. Floor geometry, door edges and fixtures come from the streamed Bevy building.",
        8,
        colour="#526763",
    )
    fig.savefig(output, dpi=155, facecolor=PAPER)
    plt.close(fig)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("export", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    render(args.export, args.output)
