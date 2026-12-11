"""Draw signed receiving lanes, separator openings, and warehouse finish zones."""

import argparse
from collections import defaultdict
import csv
from dataclasses import dataclass
from itertools import groupby
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.collections import PatchCollection
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle

from draw_guest_suite_atlas import boundary

PAPER = "#f7f7f1"
INK = "#203443"
MUTED = "#526672"
WALL = "#334550"
MESH = "#25635f"
OPENING = "#d19930"
DOCK = "#ad6943"
HANDLING = ("#385aa1", "#a84062")
STOCK_RACK = {"Receiving": "#287274", "Bulk": "#745035"}
ZONE = {
    "Receiving": "#b7d8ca",
    "Aisle": "#f1d68f",
    "BulkStorage": "#d9ded8",
    "Dispatch": "#c6d6e8",
    "Staff": "#dcd4e8",
    "Washroom": "#c8e4e5",
    "Storage": "#e0e2dd",
    "Service": "#d7e0e9",
    "Bath": "#d3e7e8",
    "Wall": WALL,
    "Door": "#f2ddc1",
    "Void": PAPER,
}
KIND = {"ArterialBlock": "Arterial block", "DepotEstate": "Depot estate"}


def point(row, prefix=""):
    return int(row[prefix + "x"]), int(row[prefix + "y"])


def edge(row):
    return frozenset((point(row), point(row, "to_")))


def marks(rows, label="label"):
    return {(row[label], point(row), point(row, "to_")) for row in rows}


@dataclass
class Site:
    address: tuple
    version: int
    rows: dict

    def frame(self):
        xs, ys = zip(*(point(r) for r in self.rows["cell"]), strict=True)
        cx, cy = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2

        def project(p):
            return p[0] - cx, p[1] - cy

        return project

    def widths(self):
        site, = self.rows["site"]
        door, inside = point(site), point(site, "to_")
        dx, dy = inside[0] - door[0], inside[1] - door[1]
        if abs(dx) + abs(dy) != 1:
            raise ValueError(f"Non-cardinal warehouse orientation at {self.address}")
        positions = []
        for row in self.rows["opening"]:
            a, b = sorted(edge(row))
            mx, my = a[0] + b[0], a[1] + b[1]
            positions.append((mx * dx + my * dy, (mx * dy - my * dx) // 2))
        widths = []
        for _, row in groupby(sorted(positions), key=lambda p: p[0]):
            values = [u for _, u in row]
            widths.extend(len(list(run)) for _, run in groupby(
                enumerate(values), key=lambda x: x[1] - x[0]
            ))
        return widths

    def check(self):
        cells = {point(r): r["value"] for r in self.rows["cell"]}
        solids = {point(r) for r in self.rows["fixture"]}
        free = {p for p, kind in cells.items() if kind in {"Floor", "Door"}} - solids
        partitions = {edge(r) for r in self.rows["partition"]}
        openings = {edge(r) for r in self.rows["opening"]}
        blocked = {edge(r) for r in self.rows["edge"]
                   if r["label"] in {"Wall", "Window"}}
        if not partitions <= blocked or openings & blocked:
            raise ValueError(f"Fitted edges disagree with physical crossings at {self.address}")
        if partitions and any(width not in {2, 3} for width in self.widths()):
            raise ValueError(f"An opening is outside the fitted two- or three-tile range at {self.address}")
        for seam in openings | {edge(r) for r in self.rows["carry"]}:
            a, b = sorted(seam)
            if not seam <= free or seam in blocked or sum(abs(x - y) for x, y in zip(a, b, strict=True)) != 1:
                raise ValueError(f"Blocked handling crossing {a} to {b} at {self.address}")
        docks = {r["label"]: r for r in self.rows["dock"]}
        for route in self.rows["handling"]:
            name = route["label"]
            if point(route) != point(docks[name]) or point(route, "to_") != point(docks[name], "to_"):
                raise ValueError(f"Handling moved a signed receiving contact at {self.address}")
            carry = [r for r in self.rows["carry"] if r["label"] == name]
            visits_rack = any(point(r, "to_") == point(route, "to_") for r in carry)
            crosses_gap = any(edge(r) in openings for r in carry)
            if (not carry or point(route) != point(carry[0]) or not visits_rack
                    or (partitions and not crosses_gap)
                    or any(point(a, "to_") != point(b) for a, b in zip(carry, carry[1:]))):
                raise ValueError(f"Invalid shutter-to-rack handling route for {name} at {self.address}")
        if self.rows["handling"] and marks(self.rows["rack"]) != marks(self.rows["handling_rack"]):
            raise ValueError(f"Handling changed receiving racks at {self.address}")


def read(paths):
    groups = defaultdict(lambda: defaultdict(list))
    for path in paths:
        with path.open(encoding="utf-8-sig", newline="") as file:
            for row in csv.DictReader(file, delimiter="\t"):
                key = tuple(int(row[name]) for name in ("seed", "building_x", "building_y"))
                groups[key, int(row["generator"])][row["record"]].append(row)
    return {key: Site(*key, rows) for key, rows in groups.items()}


def compare(current, archive):
    current.check()
    archive.check()
    for kind in ("site", "cell", "fixture", "dispatch", "dock", "rack", "shutter", "control", "staging", "cart"):
        key = "value" if kind == "cell" else "label"
        if marks(current.rows[kind], key) != marks(archive.rows[kind], key):
            raise ValueError(f"{kind} geometry changed at {current.address}")
    committed = {edge(r) for r in current.rows["partition"]}
    retained = {m for m in marks(current.rows["edge"]) if frozenset(m[1:]) not in committed}
    if retained != marks(archive.rows["edge"]):
        raise ValueError(f"Earlier structural edges changed at {current.address}")
    if [r["value"] for r in current.rows["dock"]] != [r["value"] for r in archive.rows["dock"]]:
        raise ValueError(f"Cart journey length changed at {current.address}")


def paint(ax, site, extent):
    frame = site.frame()
    cells = site.rows["cell"]
    tiles = [Rectangle((x - 0.5, y - 0.5), 1, 1) for x, y in (frame(point(r)) for r in cells)]
    ax.add_collection(PatchCollection(tiles, facecolors=[ZONE.get(r["label"], ZONE["Storage"]) for r in cells],
                                      edgecolor=PAPER, linewidth=0.46, zorder=1))
    racks = {point(r): r for r in site.rows["stock_rack"]}
    for row in site.rows["fixture"]:
        if point(row) in racks:
            continue
        x, y = frame(point(row))
        ax.add_patch(Rectangle((x - 0.31, y - 0.31), 0.62, 0.62, facecolor="#53626b",
                               edgecolor="none", zorder=3))
    for p, row in racks.items():
        x, y = frame(p)
        u, v = frame(point(row, "to_"))
        w, d = (0.607, 0.888) if x != u else (0.888, 0.607)
        tint = STOCK_RACK[row["label"]]
        ax.add_patch(Rectangle((x - w / 2, y - d / 2), w, d, facecolor=tint,
                               edgecolor="none", zorder=3))
        ax.plot([x, (x + u) / 2], [y, (y + v) / 2], color=tint, linewidth=0.8, zorder=3)
    for row in site.rows["staging"]:
        x, y = frame(point(row))
        ax.add_patch(Rectangle((x - 0.5, y - 0.5), 1, 1, facecolor="#e5ded0",
                               edgecolor=MUTED, linewidth=0.5, hatch="//", zorder=1))
    panels = site.rows["partition"]
    divided_edges = panels + site.rows["opening"] if panels else []
    for row in divided_edges:
        a, b = frame(point(row)), frame(point(row, "to_"))
        mesh = row["record"] == "partition"
        ax.plot(*boundary(a, b), color=MESH if mesh else OPENING,
                lw=2.0 if mesh else 3.1, solid_capstyle="butt", zorder=4)
    for row in site.rows["shutter"]:
        a, b = frame(point(row)), frame(point(row, "to_"))
        ax.plot(*boundary(a, b), color=DOCK, lw=2.55, solid_capstyle="butt", zorder=6)
    for row in site.rows["cart"] + site.rows["carry"]:
        a, b = frame(point(row)), frame(point(row, "to_"))
        dock_index = int(row["label"].split()[-1]) - 1
        tint = HANDLING[dock_index % len(HANDLING)]
        is_cart = row["record"] == "cart"
        ax.plot(*zip(a, b, strict=True), color=tint, lw=1.25,
                ls=":" if is_cart else "-", alpha=0.85, zorder=5)
    for row in site.rows["rack"] + site.rows["dispatch"]:
        ax.scatter(*frame(point(row, "to_")), color=DOCK if row["record"] == "rack" else INK,
                   s=11, linewidth=0.55, edgecolors=PAPER, zorder=7)
    for row in site.rows["dock"]:
        x, y = frame(point(row))
        ax.annotate(row["label"], (x, y), (x, y + 1.5 * (1 if y > 0 else -1)),
                    ha="center", va="center", color=DOCK, fontsize=6.4, zorder=8,
                    bbox={"facecolor": PAPER, "edgecolor": "none", "pad": 0.25})
    site_row, = site.rows["site"]
    x, y = frame(point(site_row))
    ax.annotate("Public", (x, y), (x, y + 1.35 * (1 if y > 0 else -1)),
                ha="center", va="center", color=INK, fontsize=6.5, zorder=8)
    xs, ys = extent
    ax.annotate("N", (xs[0] + 0.65, ys[0] + 0.55), (xs[0] + 0.65, ys[0] + 2.6),
                ha="center", va="center", color=MUTED, fontsize=7.5,
                arrowprops={"arrowstyle": "->", "color": MUTED, "lw": 0.75})
    left, top = xs[0] + 0.5, ys[1] - 0.9
    ax.plot([left, left + 5], [top, top], color=INK, lw=1.0)
    ax.text(left + 2.5, top + 0.48, "5 m", ha="center", va="top", color=MUTED, fontsize=6.4)
    status = "Open plan"
    if panels:
        openings = " + ".join(f"{w} m" for w in site.widths())
        status = f"{openings} openings"
    spans = " / ".join(r["value"] for r in site.rows["dock"])
    seed, x, y = site.address
    ax.text(0, 1.105, f"Seed {seed} · {KIND.get(site_row['label'], site_row['label'])}",
            transform=ax.transAxes, fontsize=11.35, color=INK, weight="bold")
    ax.text(0, 1.045, f"v{site.version} · {site_row['value']} m · {status}",
            transform=ax.transAxes, fontsize=8.8, color=MUTED)
    ax.text(0, -0.045, f"Entrance ({x}, {y}) · {spans} cart steps", transform=ax.transAxes,
            fontsize=7.1, color=MUTED)
    ax.set(xlim=xs, ylim=ys[::-1], aspect="equal")
    ax.set_axis_off()


def draw_stock_racks(sites, output):
    fig, axes = plt.subplots(1, len(sites), squeeze=False, figsize=(4.7 * len(sites), 7.0), facecolor=PAPER)
    fig.subplots_adjust(left=0.058, right=0.962, bottom=0.145, top=0.795, wspace=0.16)
    fig.text(0.058, 0.948, "Receiving and bulk storage plans", color=INK, fontsize=23, weight="bold")
    fig.text(0.059, 0.908, "Fitted shelf footprints, working sides and signed dock contacts", color=MUTED, fontsize=10)
    for ax, site in zip(axes.flat, sites, strict=True):
        site.check()
        frame = site.frame()
        points = [frame(point(row)) for kind in ("cell", "cart") for row in site.rows[kind]]
        xs, ys = zip(*points, strict=True)
        paint(ax, site, ((min(xs) - 1.4, max(xs) + 1.4), (min(ys) - 1.4, max(ys) + 1.6)))
        low = sum(r["label"] == "Receiving" for r in site.rows["stock_rack"])
        tall = len(site.rows["stock_rack"]) - low
        ax.text(0, -0.105, f"{low} low racks · {tall} tall bulk bays", transform=ax.transAxes,
                fontsize=8.0, color=INK, weight="bold")
    legend = [Patch(facecolor=color, label=label) for color, label in [
        (STOCK_RACK["Receiving"], "Low receiving or staging rack"),
        (STOCK_RACK["Bulk"], "Tall bulk bay"),
        (ZONE["Aisle"], "Handling aisle"),
    ]]
    legend.append(Line2D([], [], color=DOCK, marker="o", lw=0, label="Signed dock contact"))
    fig.legend(handles=legend, loc="lower center", bbox_to_anchor=(0.50, 0.032), ncol=4,
               frameon=False, labelcolor=INK, fontsize=8.2)
    fig.savefig(output, dpi=180, facecolor=PAPER)
    plt.close(fig)


def draw(pairs, output):
    sites = [a for a, _ in pairs] + [b for _, b in pairs]
    all_points = []
    for site in sites:
        frame = site.frame()
        all_points.extend(frame(point(r)) for kind in ("cell", "staging", "cart") for r in site.rows[kind])
        all_points.extend(frame(point(r, "to_")) for r in site.rows["cart"])
    xs, ys = zip(*all_points, strict=True)
    extent = (min(xs) - 1.5, max(xs) + 1.5), (min(ys) - 1.5, max(ys) + 1.75)
    fig, axes = plt.subplots(2, len(pairs), squeeze=False, figsize=(4.7 * len(pairs), 12.4),
                             facecolor=PAPER)
    fig.subplots_adjust(left=0.055, right=0.962, bottom=0.149, top=0.827, wspace=0.13, hspace=0.40)
    fig.text(0.055, 0.95, "Warehouse work zones", color=INK, fontsize=27, weight="bold")
    fig.text(0.056, 0.912, "Signed dock contacts, interior handling and existing freight routes",
             color=MUTED, fontsize=11.1)
    for ax, site in zip(axes.flat, sites, strict=True):
        paint(ax, site, extent)
    legend = [
        Patch(facecolor=ZONE[key], label=label)
        for key, label in [
            ("Receiving", "Receiving"), ("Aisle", "Aisle"), ("BulkStorage", "Bulk storage"),
            ("Dispatch", "Dispatch"), ("Staff", "Staff"), ("Washroom", "Washroom"),
        ]
    ]
    legend.extend([
        Line2D([], [], color=MESH, lw=2, label="Mesh separator"),
        Line2D([], [], color=OPENING, lw=2.6, label="Open crossing"),
        Line2D([], [], color=DOCK, lw=2.2, label="Fitted shutter"),
        Line2D([], [], color=DOCK, marker="o", lw=0, label="Rack contact"),
        Line2D([], [], color=INK, marker="o", lw=0, label="Dispatch contact"),
        Line2D([], [], color=HANDLING[0], lw=1.4, label="Interior handling"),
        Line2D([], [], color=HANDLING[0], ls=":", lw=1.4, label="Exterior cart route tail"),
    ])
    fig.legend(handles=legend, loc="lower center", bbox_to_anchor=(0.5, 0.055), ncol=6,
               frameon=False, labelcolor=INK, fontsize=8.8, columnspacing=1.4)
    fig.text(0.055, 0.036, "North is up in every panel. The cart route ends at the shutter. "
             "Solid handling lines pass the rack contact and use any fitted opening.",
             color=MUTED, fontsize=8.6)
    fig.savefig(output, dpi=180, facecolor=PAPER)
    plt.close(fig)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plans", type=Path, nargs="+")
    parser.add_argument("--case", action="append", required=True, help="seed:warehouse_x:warehouse_y")
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--earlier", type=int, default=120)
    parser.add_argument("--later", type=int, default=121)
    parser.add_argument("--stock-racks", action="store_true", help="Draw only the fitted stock plan for the selected version")
    args = parser.parse_args()
    sites = read(args.plans)
    addresses = [tuple(map(int, value.split(":"))) for value in args.case]
    args.out.parent.mkdir(parents=True, exist_ok=True)
    if args.stock_racks:
        draw_stock_racks([sites[address, args.later] for address in addresses], args.out)
        return
    pairs = [(sites[address, args.later], sites[address, args.earlier]) for address in addresses]
    for current, archive in pairs:
        compare(current, archive)
        panels = current.rows["partition"]
        if panels:
            print(current.address, len(panels), "mesh edges", current.widths(), "opening widths")
        else:
            print(current.address, "open plan")
    draw(pairs, args.out)


if __name__ == "__main__":
    main()
