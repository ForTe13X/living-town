"""Draw paired plans with the verified road links used in the local crossing budget."""

import argparse
import csv
import json
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from matplotlib.colors import BoundaryNorm, ListedColormap
from matplotlib.lines import Line2D
from matplotlib.patches import Patch


SEED = 20_261_117
PHASE = 0
PAPER = "#fcfcf9"
INK = "#192e3a"
MUTED = "#46585e"
LINK = "#673c78"
COLORS = [PAPER, "#e9ece5", "#d3d9d2", "#3d8d85", "#edce94", "#ca8447", "#293e55"]
STYLE = {"color": LINK, "linewidth": 1.05, "linestyle": (0, (2.5, 1.8)),
         "marker": "o", "markersize": 2.7, "markerfacecolor": PAPER, "markeredgewidth": 0.85}


def read_cells(path):
    result = {}
    with path.open(encoding="utf-8-sig", newline="") as f:
        for row in csv.DictReader(f):
            if int(row["seed"]) != SEED or int(row["phase"]) != PHASE:
                continue
            key = int(row["left"]), int(row["top"])
            if key in result:
                raise ValueError(f"Repeated allocation cell {key}")
            result[key] = (
                int(row["existing"]), int(row["metro_probes"]), int(row["crop_probes"]),
                int(row["other_probes"]), bool(row["assigned_units"].strip()),
            )
    if not result:
        raise ValueError(f"Seed {SEED} and phase {PHASE} missing in {path}")
    return result


def read_budget(path):
    candidates = [
        r for r in json.loads(path.read_text(encoding="utf-8-sig"))
        if r["seed"] == SEED and r["phase_m"] == PHASE
        and r["max_crop_probes"] == 16 and r["county_access"] and r["road_limit_m"] == 4000
    ]
    if len(candidates) != 1:
        raise ValueError(f"Expected one crop-allowed county and stitched budget in {path}")
    return candidates[0]


def read_edges(path, frame):
    edges = []
    with path.open(encoding="utf-8-sig", newline="") as f:
        for row in csv.DictReader(f):
            if int(row["seed"]) != SEED or int(row["phase_m"]) != PHASE or row["source"] != "local_gate":
                continue
            start = int(row["start_x"]), int(row["start_y"])
            end = int(row["end_x"]), int(row["end_y"])
            for endpoint, side in [(start, "from"), (end, "to")]:
                cell = int(row[f"{side}_cell_left"]), int(row[f"{side}_cell_top"])
                if cell not in frame or tuple(x // 1000 * 1000 for x in endpoint) != cell:
                    raise ValueError(f"Unmatched road endpoint {endpoint} at {cell}")
            edges.append((start, end))
    return edges


def verify_budget(rows, budget):
    chosen = [row for row in rows.values() if row[4]]
    gross = sum(16 - row[1] for row in chosen) / 16
    crop = sum(row[2] for row in chosen) / 16
    if (gross, crop, len(chosen)) != (
        budget["new_gross_area_km2"], budget["new_crop_exposed_km2"], budget["allocated_grid_cells"]
    ):
        raise ValueError("Selected planning cells and budget totals differ")


def image_grid(rows, extent):
    left, right, top, bottom = extent
    image = np.zeros((bottom - top, right - left), dtype=np.uint8)
    for (x, y), (existing, _, crop, other, allocated) in rows.items():
        if existing:
            color = 6
        elif allocated:
            color = 3 if crop == 0 else 4 if crop <= 8 else 5
        else:
            color = 2 if other > 8 else 1
        image[y // 1000 - top, x // 1000 - left] = color
    return image


def panel(ax, rows, extent, edges):
    left, right, top, bottom = extent
    ax.imshow(
        image_grid(rows, extent), extent=(left, right, bottom, top), origin="upper",
        cmap=ListedColormap(COLORS), norm=BoundaryNorm(np.arange(-0.5, 7), len(COLORS)),
        interpolation="nearest",
    )
    for (x0, y0), (x1, y1) in edges:
        ax.plot([x0 / 1000, x1 / 1000], [y0 / 1000, y1 / 1000], **STYLE, zorder=4)
    ax.set_xlim(left - 2, right + 2)
    ax.set_ylim(bottom + 2, top - 2)
    ax.set_axis_off()
    ruler_x, ruler_y = left + 6, bottom - 8
    ax.plot([ruler_x, ruler_x + 20], [ruler_y] * 2, color=INK, linewidth=1.4)
    ax.vlines([ruler_x, ruler_x + 20], ruler_y - 0.8, ruler_y + 0.8, color=INK, linewidth=1.15)
    ax.text(ruler_x + 10, ruler_y - 2, "20 km", va="bottom", ha="center", color=MUTED, fontsize=8.5)
    arrow_x, arrow_y = right - 6, top + 10
    ax.annotate("", (arrow_x, arrow_y), (arrow_x, arrow_y + 7),
                arrowprops={"arrowstyle": "-|>", "color": INK, "linewidth": 1.05})
    ax.text(arrow_x, arrow_y - 2, "N", ha="center", va="bottom", color=INK, fontsize=8.5)


def heading(fig, left, name, budget):
    gross = budget["new_gross_area_km2"]
    crop = budget["new_crop_exposed_km2"]
    short = budget["shortfall_km2"]
    note = "Area target met" if budget["target_met"] else f"{short:,.0f} km² short of target"
    fig.text(left, 0.808, name, color=INK, fontsize=13, weight="bold")
    fig.text(left, 0.769, f"{gross:,.0f} km² allocated", color=INK, fontsize=16, weight="bold")
    fig.text(left, 0.743, f"{crop:,.0f} km² crop exposure  ·  {note}", color=MUTED, fontsize=9.5)


def draw(before, after, old_budget, new_budget, edges, output):
    if before.keys() != after.keys() or any(row[:4] != after[key][:4] for key, row in before.items()):
        raise ValueError("Before and after require the same measured frame and cover probes")
    if new_budget.get("crossing_mode") != "local" or new_budget["certified_road_edges_in_frame"] != len(edges):
        raise ValueError("Expected the verified local-crossing scenario and its complete edge set")
    verify_budget(before, old_budget)
    verify_budget(after, new_budget)
    xs, ys = zip(*before)
    extent = min(xs) // 1000, max(xs) // 1000 + 1, min(ys) // 1000, max(ys) // 1000 + 1
    fig = plt.figure(figsize=(12.6, 8.25), facecolor=PAPER)
    left, right = 0.060, 0.520
    fig.text(left, 0.945, "Existing road crossings reconnect the western expansion area",
             fontsize=20, color=INK, weight="bold", va="top")
    fig.text(left, 0.889, "Seed 20261117  ·  Phase 0  ·  Same dry-land and road-access screens",
             fontsize=10.5, color=MUTED)
    fig.text(left, 0.863, "One-kilometre cells with 16 terrain probes each. Both scenarios allow cropland exposure.",
             fontsize=10, color=MUTED)
    for x, name, budget, rows in [
        (left, "Land adjacency only", old_budget, before),
        (right, "Land adjacency + verified local crossings", new_budget, after),
    ]:
        heading(fig, x, name, budget)
        ax = fig.add_axes((x - 0.01, 0.139, 0.44, 0.59))
        panel(ax, rows, extent, edges)

    handles = [
        Patch(facecolor=COLORS[6], label="Existing metro"),
        Patch(facecolor=COLORS[3], label="Allocated · no crop probes"),
        Patch(facecolor=COLORS[4], label="Allocated · 1–8 crop probes"),
        Patch(facecolor=COLORS[5], label="Allocated · 9–16 crop probes"),
        Patch(facecolor=COLORS[1], edgecolor=COLORS[2], label="Surveyed land"),
        Patch(facecolor=COLORS[2], label="Mostly other cover"),
        Line2D([], [], **STYLE, label="Existing crossing endpoints"),
    ]
    fig.legend(handles=handles, loc="lower left", bbox_to_anchor=(left - 0.006, 0.070),
               ncols=4, fontsize=8.6, handlelength=1.9, labelcolor=INK, frameon=False,
               columnspacing=1.55, handletextpad=0.6, labelspacing=1.0)
    fig.text(left, 0.050,
             "Dashed lines join measured endpoints schematically. The right-hand budget admits five existing access links.",
             color=MUTED, fontsize=9.0)
    fig.text(left, 0.026,
             "Colors show planning allocations and existing crop exposure over the same terrain and roads.",
             color=MUTED, fontsize=9.0)
    fig.savefig(output, dpi=195, facecolor=PAPER)
    plt.close(fig)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline_allocation", type=Path)
    parser.add_argument("local_crossing_allocation", type=Path)
    parser.add_argument("baseline_budget", type=Path)
    parser.add_argument("local_crossing_budget", type=Path)
    parser.add_argument("crossings", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    baseline = read_cells(args.baseline_allocation)
    crossing = read_cells(args.local_crossing_allocation)
    draw(baseline, crossing, read_budget(args.baseline_budget), read_budget(args.local_crossing_budget),
         read_edges(args.crossings, baseline), args.output)
