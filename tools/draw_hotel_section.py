"""Draw generated storeys and one private balcony suite from hotel_floor_plan TSV."""

import argparse
import csv
from collections import Counter, defaultdict
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import numpy as np
from draw_motel_plan import fixture, segment
from matplotlib import pyplot as plt
from matplotlib.collections import LineCollection
from matplotlib.colors import to_rgb
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle

PAPER = "#f8f6ee"
INK = "#233937"
MUTED = "#536461"
EDGE = {"Wall": INK, "Window": "#28798d", "Door": "#b64d25"}
COLOR = {
    "Opening": PAPER,
    "Terrace": "#bdccb3",
    "Balcony": "#8cb993",
    "Stairwell": "#aa8fad",
    "Guest": "#eadbb4",
    "Bath": "#a9cfd4",
    "Lobby": "#dec2a9",
    "Dining": "#cb946f",
    "Bar": "#ad7863",
    "Kitchen": "#c0b4c6",
    "Staff": "#c0b4c6",
    "Storage": "#c0b4c6",
    "Transfer": "#d4cbc1",
    "Hall": "#ddd5c5",
    "Lounge": "#cabd9b",
}


def point(row, prefix=""):
    return int(row[prefix + "x"]), int(row[prefix + "y"])


def read_plan(path):
    floors = defaultdict(lambda: defaultdict(list))
    with path.open(encoding="utf-8-sig", newline="") as handle:
        for row in csv.DictReader(handle, delimiter="\t"):
            floors[int(row["level"])][row["record"]].append(row)
    return floors


def draw_floor(ax, floor, area, guest=None):
    left, right, bottom, top = area
    raster = np.tile(to_rgb(PAPER), (top - bottom + 1, right - left + 1, 1))
    roles = {}
    for row in floor["cell"]:
        x, y = point(row)
        if left <= x <= right and bottom <= y <= top:
            roles[x, y] = (row["label"], row["index"])
            c = np.array(to_rgb(COLOR[row["label"]]))
            if guest is not None and row["index"] != guest:
                c = c * 0.32 + np.array(to_rgb(PAPER)) * 0.68
            raster[y - bottom, x - left] = c
    ax.imshow(
        raster,
        origin="lower",
        extent=(left - 0.5, right + 0.5, bottom - 0.5, top + 0.5),
        interpolation="nearest",
    )
    edges = defaultdict(list)
    for row in floor["edge"]:
        a, b = point(row), point(row, "to_")
        if a in roles or b in roles:
            edges[row["label"]].append(segment(a, b))
    for kind, width in (("Wall", 0.46), ("Window", 0.76), ("Door", 1.16)):
        ax.add_collection(
            LineCollection(
                edges[kind],
                colors=EDGE[kind],
                linewidths=width * (2 if guest is not None else 1),
                zorder=3,
            )
        )
    for row in floor["tread"]:
        x, y = point(row)
        if (x, y) in roles:
            ax.add_patch(
                Rectangle(
                    (x - 0.4, y - 0.39),
                    0.80,
                    0.78,
                    fc="#78637e",
                    ec=PAPER,
                    lw=0.22,
                    zorder=2,
                )
            )
    for row in floor["prop"]:
        a = point(row)
        if a not in roles:
            continue
        if guest is not None:
            if roles[a][1] == guest:
                facing = ((0, -1), (1, 0), (0, 1), (-1, 0))[int(row["value"]) % 4]
                fixture(ax, a, row["label"], facing)
        else:
            ax.add_patch(
                Rectangle(
                    (a[0] - 0.29, a[1] - 0.29),
                    0.58,
                    0.58,
                    fc="#7d756b",
                    ec="none",
                    zorder=2,
                )
            )
    ax.set(
        xlim=(left - 0.5, right + 0.5), ylim=(bottom - 0.5, top + 0.5), aspect="equal"
    )
    ax.set_axis_off()


def draw(tsv, target):
    floors = read_plan(tsv)
    site = floors[0]["site"][0]
    points = [point(row) for row in floors[0]["cell"]]
    xs, ys = zip(*points, strict=True)
    extent = (min(xs) - 1, max(xs) + 1, min(ys) - 1, max(ys) + 1)
    book = {
        z: Counter(row["label"] for row in f["threshold"]) for z, f in floors.items()
    }
    total = sum(c["Guest"] for c in book.values())
    fig = plt.figure(figsize=(15.4, 10), facecolor=PAPER)
    grid = fig.add_gridspec(
        3,
        3,
        left=0.037,
        right=0.975,
        top=0.808,
        bottom=0.105,
        wspace=0.13,
        hspace=0.32,
        width_ratios=[1.0, 1.0, 0.87],
    )
    fig.text(
        0.037,
        0.95,
        "How a hotel changes above its lobby",
        size=27,
        weight="bold",
        color=INK,
    )
    fig.text(
        0.038,
        0.909,
        f"{site['value']} program  /  {total} suites  /  actual floors and doors exported from the Bevy world",
        size=12,
        color=MUTED,
    )
    for i, (z, caption) in enumerate(
        (
            (0, "Street level"),
            (1, "Stair transfer"),
            (2, "Full guest floor"),
            (3, "Balcony floor"),
            (4, "Repeated upper footprint"),
            (6, "Upper setback"),
        )
    ):
        ax = fig.add_subplot(grid[i // 2, i % 2])
        draw_floor(ax, floors[z], extent)
        if z == 6:
            balcony = [r for r in floors[z]["threshold"] if r["label"] == "Balcony"]
            suite = balcony[0]["index"]
            p = [point(r) for r in floors[z]["cell"] if r["index"] == suite]
            ux, uy = zip(*p, strict=True)
            box = (
                min(ux) - 0.5,
                min(uy) - 0.5,
                max(ux) - min(ux) + 1,
                max(uy) - min(uy) + 1,
            )
            ax.add_patch(
                Rectangle(
                    box[:2], *box[2:], fill=False, ec="#076657", lw=1.45, zorder=6
                )
            )
        count = book[z]
        detail = {
            0: "Lobby, dining, bar and service rooms",
            1: "Two enclosed cores feed the guest halls",
        }.get(
            z, f"{count['Guest']} suites, including {count['Balcony']} with a balcony"
        )
        title = f"Level {z}   {caption}"
        ax.set_title(
            title + "\n" + detail,
            loc="left",
            color=INK,
            size=10.8,
            linespacing=1.45,
            pad=6,
        )
    ax = fig.add_subplot(grid[:2, 2])
    upper = floors[6]
    detail_area = min(ux) - 3, max(ux) + 3, min(uy) - 3, max(uy) + 3
    draw_floor(ax, upper, detail_area, guest=suite)
    counts = Counter(r["label"] for r in upper["cell"] if r["index"] == suite)
    ax.set_title(
        "Inside one sixth-floor suite\n"
        + f"{counts['Guest']} guest cells  ·  {counts['Bath']} bath  ·  {counts['Balcony']} balcony",
        loc="left",
        size=11.4,
        color=INK,
        linespacing=1.45,
        pad=8,
    )
    for row in upper["threshold"]:
        if row["index"] == suite:
            a, b = point(row), point(row, "to_")
            x, y = (a[0] + b[0]) / 2, (a[1] + b[1]) / 2
            name = {
                "Guest": "Hall entry",
                "Bath": "Private bath",
                "Balcony": "Balcony door",
            }[row["label"]]
            offset = {"Guest": (13, -12), "Bath": (8, 12), "Balcony": (11, 7)}[
                row["label"]
            ]
            ax.annotate(
                name,
                (x, y),
                xytext=offset,
                textcoords="offset points",
                fontsize=8,
                color=INK,
                bbox={
                    "boxstyle": "round,pad=.17",
                    "fc": PAPER,
                    "ec": "none",
                    "alpha": 0.94,
                },
                arrowprops={"arrowstyle": "-", "color": EDGE["Door"], "lw": 0.9},
                zorder=10,
            )
    ax = fig.add_subplot(grid[2, 2])
    areas = [
        sum(row["label"] != "Opening" for row in floors[z]["cell"]) for z in range(8)
    ]
    ax.barh(
        range(8),
        areas,
        color=["#b18268", "#ae9b82", *["#ad9b73"] * 5, "#907c95"],
        height=0.62,
    )
    for z, a in enumerate(areas):
        ax.text(a + 38, z, f"{a:,}", va="center", size=8.2, color=INK)
    ax.set(
        xlim=(0, max(areas) * 1.21),
        yticks=range(8),
        yticklabels=[f"L{z}" for z in range(8)],
    )
    ax.set_title("Supported cells by storey", loc="left", size=11.2, color=INK, pad=6)
    ax.set_facecolor(PAPER)
    ax.tick_params(length=0, colors=MUTED, labelsize=8)
    ax.set_xticks([])
    ax.spines[:].set_visible(False)
    legend = [
        Patch(fc=COLOR[k], label=v)
        for k, v in [
            ("Guest", "Guest room"),
            ("Bath", "Bath"),
            ("Balcony", "Private balcony"),
            ("Terrace", "Common terrace"),
            ("Hall", "Common hall"),
            ("Stairwell", "Stair core"),
        ]
    ]
    legend += [Line2D([], [], color=EDGE[k], lw=2, label=k) for k in ("Door", "Window")]
    fig.legend(
        handles=legend,
        loc="lower left",
        bbox_to_anchor=(0.032, 0.037),
        ncol=8,
        frameon=False,
        fontsize=9.3,
        labelcolor=INK,
        handlelength=1.4,
        columnspacing=1.5,
    )
    fig.text(
        0.038,
        0.022,
        "Whole-floor plans share a scale. The outlined suite is enlarged at right. Level 7 is the stair headhouse.",
        color=MUTED,
        size=9.5,
    )
    fig.savefig(target, dpi=158, facecolor=PAPER)
    plt.close(fig)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("tsv", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    draw(args.tsv, args.output)
