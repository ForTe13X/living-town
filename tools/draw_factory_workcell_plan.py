"""Draw generated factory machinery, legal operator routes and fitted side supports."""

import argparse
from pathlib import Path

from draw_warehouse_partition_plan import INK, MUTED, PAPER, WALL, edge, point, read
from matplotlib import pyplot as plt
from matplotlib.collections import PatchCollection
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle

DEPARTMENTS = {
    "Receiving": "#c8dfd2",
    "Production": "#dedfd8",
    "Finishing": "#ede3c8",
    "Packing": "#e3d3c7",
    "FinishedGoods": "#d0dce7",
    "Staff": "#dfd7e9",
    "Wall": WALL,
    "Door": "#f3e6d0",
}
SECTORS = {
    "WoodProducts": "Wood products",
    "TextileMill": "Textile mill",
    "FoodProcessing": "Food processing",
}
MACHINE = {"HeadSaw": "Saw", "Planer": "Planer", "Winder": "Winder", "Loom": "Loom",
           "Kettle": "Kettle", "FillingLine": "Filling"}
FACING = {(1, 0): "east", (0, 1): "south", (-1, 0): "west", (0, -1): "north"}
SOLID = "#5f7180"
WALK = "#294f93"
SUPPORTS = {"Intake": "#238068", "Discharge": "#ac5c26"}


def signatures(rows):
    return {(r["label"], point(r), point(r, "to_"), r["value"]) for r in rows}


def consecutive(a, b):
    return sum(abs(x - y) for x, y in zip(a, b, strict=True)) == 1


def verify(site, archive):
    for key in ("site", "cell", "edge", "door", "fixture", "machine", "footprint", "relay", "distance"):
        if signatures(site.rows[key]) != signatures(archive.rows[key]):
            raise ValueError(f"Original {key} geometry or operating distance changed at {site.address}")
    if archive.rows["support"]:
        raise ValueError(f"Archived factory unexpectedly contains fitted supports at {site.address}")

    for candidate in (archive, site):
        rows = candidate.rows
        cells = {point(r) for r in rows["cell"] if r["value"].startswith(("Room(", "Door"))}
        blocked = {edge(r) for r in rows["edge"] if r["label"] in {"Wall", "Window"}}
        solids = {point(r) for r in rows["fixture"] + rows["support"]}
        free = cells - solids
        machines = {point(r) for r in rows["machine"]}
        seen = set()
        for support in rows["support"]:
            base, contact = point(support), point(support, "to_")
            x, y, _ = map(int, support["value"].split(","))
            role = support["label"]
            if (base not in cells or contact not in free or not consecutive(base, contact)
                    or edge(support) in blocked or (x, y) not in machines
                    or role not in SUPPORTS or ((x, y), role) in seen):
                raise ValueError(f"Invalid signed {role} support at {base}")
            seen.add(((x, y), role))
        for link in rows["relay"]:
            route = [r for r in rows["walk"] if r["label"] == link["label"]]
            first, last = point(link), point(link, "to_")
            if (not route or len(route) != int(link["value"])
                    or point(route[0]) != first or point(route[-1], "to_") != last
                    or any(point(a, "to_") != point(b) for a, b in zip(route, route[1:]))
                    or any(not consecutive(point(r), point(r, "to_")) or not edge(r) <= free
                           or edge(r) in blocked for r in route)):
                raise ValueError(f"Invalid operating relay for {link['label']} at {site.address}")


def paint(ax, site, limit):
    rows = site.rows
    frame = site.frame()
    cells = rows["cell"]
    blocks = [Rectangle((x - 0.5, y - 0.5), 1, 1) for x, y in (frame(point(r)) for r in cells)]
    ax.add_collection(PatchCollection(
        blocks, facecolors=[DEPARTMENTS.get(r["label"], PAPER) for r in cells],
        edgecolors=PAPER, linewidths=0.45, zorder=1,
    ))
    footprints = {point(r) for r in rows["footprint"]}
    for row in rows["fixture"]:
        at = point(row)
        if at not in footprints:
            x, y = frame(at)
            ax.add_patch(Rectangle((x - 0.29, y - 0.29), 0.58, 0.58, fc="#596973", zorder=2))
    mounted = {tuple(map(int, r["value"].split(",")[:2])) for r in rows["support"]}
    for m in rows["machine"]:
        a = point(m)
        xs, ys = zip(*(frame(point(r)) for r in rows["footprint"] if point(r, "to_") == a),
                     strict=True)
        x, y = min(xs), min(ys)
        w, h = max(xs) - x + 1, max(ys) - y + 1
        ax.add_patch(Rectangle((x - 0.5, y - 0.5), w, h, facecolor=SOLID, edgecolor=INK,
                               linewidth=0.8, zorder=3))
        if a not in mounted:
            ax.add_patch(Rectangle((x - 0.62, y - 0.62), w + 0.24, h + 0.24, fill=False,
                                   edgecolor=INK, linestyle=":", linewidth=1.1, zorder=4))
        ax.text(x + (w - 1) / 2, y + (h - 1) / 2, MACHINE[m["label"]], ha="center",
                va="center", color=PAPER, fontsize=5.7, weight="bold", rotation=90 if w < 3 else 0,
                zorder=4)
        ax.scatter(*frame(a), color=PAPER, s=7, alpha=0.85, linewidths=0, zorder=5)
    for link in rows["relay"]:
        steps = [r for r in rows["walk"] if r["label"] == link["label"]]
        a = frame(point(steps[0]))
        coords = [a, *(frame(point(s, "to_")) for s in steps)]
        ax.plot(*zip(*coords, strict=True), color=WALK, lw=1.15, zorder=5)
        a, b = coords[-2:]
        ax.annotate("", xy=b, xytext=a,
                    arrowprops={"arrowstyle": "-|>", "color": WALK, "lw": 1.25, "shrinkB": 2.5},
                    zorder=6)
    for m in rows["machine"]:
        ax.scatter(*frame(point(m, "to_")), facecolors=PAPER, edgecolors=WALK,
                   s=20, linewidths=0.9, zorder=7)
    for s in rows["support"]:
        a, b, tint = frame(point(s)), frame(point(s, "to_")), SUPPORTS[s["label"]]
        ax.plot(*zip(a, b, strict=True), color=tint, lw=0.8, zorder=7)
        ax.add_patch(Rectangle((a[0] - 0.38, a[1] - 0.38), 0.76, 0.76, fc=tint, ec=PAPER,
                               linewidth=0.65, zorder=8))
        ax.scatter(*b, facecolors=PAPER, edgecolors=tint, s=13, linewidths=0.8, zorder=9)

    site_row, = rows["site"]
    door, inside = point(site_row), point(site_row, "to_")
    dx, dy = inside[0] - door[0], inside[1] - door[1]
    for d in rows["door"]:
        x, y = frame(point(d))
        name = d["label"]
        if name == "Stockroom":
            ax.scatter(x, y, color=INK, marker="D", s=9, zorder=9)
            continue
        ax.annotate(name, (x, y), (x - dx * 1.2, y - dy * 1.2), ha="center", va="center",
                    color=INK, fontsize=6.4, rotation=90 if dx else 0, zorder=9)

    seed, x, y = site.address
    count = len(rows["support"])
    ax.text(0, 1.032, f"{SECTORS[site_row['label']]} · {FACING[dx, dy]} inward",
            transform=ax.transAxes, fontsize=12.1, color=INK, weight="bold")
    ax.text(0, 0.994, f"Seed {seed} · ({x}, {y}) · {count} solid supports",
            transform=ax.transAxes, va="top", fontsize=8.25, color=MUTED)
    left, top = limit[0] + 0.6, limit[1] - 0.75
    ax.plot([left, left + 5], [top, top], color=INK, lw=0.95)
    ax.text(left + 2.5, top + 0.3, "5 m", ha="center", va="top", color=MUTED, fontsize=6.4)
    first = rows["relay"][0]
    steps = " / ".join(link["value"] for link in rows["relay"])
    ax.text(limit[1] - 0.3, top, f"{first['label'].rsplit(' ', 1)[0]} · {steps} steps",
            ha="right", va="top", color=MUTED, fontsize=7.3)
    ax.set(xlim=limit, ylim=limit[::-1], aspect="equal")
    ax.set_axis_off()


def draw(sites, output):
    frames = [(site.frame(), site.rows["cell"]) for site in sites]
    extent = max(abs(x) for frame, cells in frames for row in cells for x in frame(point(row)))
    limit = (-extent - 2.4, extent + 2.4)
    ncol = 2
    fig, axes = plt.subplots((len(sites) + 1) // ncol, ncol, figsize=(10.4, 10.9),
                             facecolor=PAPER, squeeze=False)
    fig.subplots_adjust(left=0.07, right=0.974, bottom=0.15, top=0.862, wspace=0.16, hspace=0.18)
    fig.text(0.07, 0.952, "Factory workcells", color=INK, weight="bold", fontsize=25)
    fig.text(0.071, 0.921, f"Generator {sites[0].version} · Signed operator walks, measured side supports and factory departments",
             color=MUTED, fontsize=10.1)
    fig.text(0.965, 0.921, "N ↑", ha="right", color=MUTED, fontsize=9.6)
    for i, ax in enumerate(axes.flat):
        if i < len(sites):
            paint(ax, sites[i], limit)
        else:
            ax.set_axis_off()

    legend = [Patch(fc=DEPARTMENTS[d], label=label) for d, label in [
        ("Receiving", "Receiving"), ("Production", "Production"), ("Finishing", "Finishing"),
        ("Packing", "Packing"), ("FinishedGoods", "Finished stock"), ("Staff", "Staff"),
    ]]
    legend.extend([
        Patch(fc=SOLID, label="Machine footprint"),
        Line2D([], [], c=WALK, lw=1.3, label="Operator relay"),
        Line2D([], [], color=WALK, marker="o", markerfacecolor=PAPER, lw=0, label="Operator"),
        Patch(fc=SUPPORTS["Intake"], label="Intake support"),
        Patch(fc=SUPPORTS["Discharge"], label="Discharge support"),
        Line2D([], [], color=INK, marker="D", lw=0, markersize=4, label="Stockroom threshold"),
        Line2D([], [], color=INK, ls=":", label="Clear workcell"),
    ])
    fig.legend(handles=legend, loc="lower center", bbox_to_anchor=(0.52, 0.061), ncol=5,
               frameon=False, labelcolor=INK, fontsize=7.5)
    fig.text(0.071, 0.045, "Blue walks join the existing signed operators. "
             "The small rings beside colored supports show their separate working sides.", color=MUTED, fontsize=8)
    fig.text(0.071, 0.025, "The earlier plan was checked for the same fixtures, thresholds, "
             "machine footprints and shortest operating distances.", color=MUTED, fontsize=8)
    output.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(output, dpi=185, facecolor=PAPER)
    plt.close(fig)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plans", type=Path, nargs="+")
    parser.add_argument("--case", action="append", required=True, help="seed:factory_x:factory_y")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--earlier", type=int, default=121)
    parser.add_argument("--later", type=int, default=122)
    args = parser.parse_args()
    plans = read(args.plans)
    sites = []
    for case in args.case:
        at = tuple(map(int, case.split(":")))
        site = plans[at, args.later]
        verify(site, plans[at, args.earlier])
        sites.append(site)
        print(at, "solid supports", len(site.rows["support"]),
              "operating relay steps", [r["value"] for r in site.rows["relay"]])
    draw(sites, args.out)


if __name__ == "__main__":
    main()
