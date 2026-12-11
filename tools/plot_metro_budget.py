"""Draw the measured metropolitan planning frames. Input is produced by metro_land_budget.py."""

import argparse
import csv
import json
from collections import defaultdict
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from matplotlib.colors import BoundaryNorm, ListedColormap
from matplotlib.patches import Patch


def draw(allocation, budgets, output):
    groups = defaultdict(list)
    with allocation.open(newline="") as stream:
        for row in csv.DictReader(stream):
            if row["phase"] == "0":
                groups[int(row["seed"])].append(row)
    stats = {
        r["seed"]: r
        for r in json.loads(budgets.read_text())
        if r["phase_m"] == 0
        and r["max_crop_probes"] == 16
        and r["county_access"]
        and r["road_limit_m"] == 4000
    }
    colors = [
        "#ffffff",
        "#edeae1",
        "#adbab6",
        "#f2b66d",
        "#71b5a3",
        "#254b69",
        "#9b788d",
    ]
    names = [
        "Outside frame",
        "Surveyed land",
        "Mostly other cover",
        "Allocated / majority crop",
        "Allocated / other mix",
        "Existing metro",
        "Other settlement present",
    ]
    fig, axes = plt.subplots(1, len(groups), figsize=(14.4, 5.75), squeeze=False)
    for ax, (seed, rows) in zip(axes[0], sorted(groups.items())):
        xx = [int(r["left"]) // 1000 for r in rows]
        yy = [int(r["top"]) // 1000 for r in rows]
        arr = np.zeros((max(yy) - min(yy) + 1, max(xx) - min(xx) + 1), dtype=int)
        for x, y, r in zip(xx, yy, rows):
            if r["existing"] == "1":
                role = 5
            elif r["assigned_units"] != "":
                role = 3 if int(r["crop_probes"]) > 8 else 4
            elif int(r["other_settlement_probes"]):
                role = 6
            elif int(r["other_probes"]) > 8:
                role = 2
            else:
                role = 1
            arr[y - min(yy), x - min(xx)] = role
        ax.imshow(
            arr,
            cmap=ListedColormap(colors),
            norm=BoundaryNorm(np.arange(-0.5, 7), len(colors)),
            interpolation="nearest",
            origin="upper",
        )
        ax.set_axis_off()
        s = stats[seed]
        ax.set_title(
            f"Seed {seed:,}\n{s['new_gross_area_km2']:,.0f} km² allocated   ·   {s['shortfall_km2']:,.0f} km² short",
            size=11,
            pad=8,
        )
        ax.plot([3, 23], [arr.shape[0] - 5] * 2, color="#213037", linewidth=2)
        ax.text(
            13,
            arr.shape[0] - 6,
            "20 km",
            ha="center",
            va="bottom",
            fontsize=8,
            bbox={"facecolor": "white", "edgecolor": "none", "pad": 1},
        )
    fig.suptitle(
        "How far can each metro expand near its existing roads?",
        x=0.035,
        ha="left",
        fontsize=19,
        weight="bold",
    )
    fig.text(
        0.035,
        0.89,
        "1 km planning squares within 65 km of the metro center. Each square samples 16 points. Target area: 5,332 km².",
        fontsize=10,
    )
    fig.legend(
        [Patch(facecolor=c, edgecolor="#ddd") for c in colors[1:]],
        names[1:],
        ncol=3,
        loc="lower center",
        frameon=False,
        fontsize=9,
        bbox_to_anchor=(0.5, 0.032),
    )
    fig.text(
        0.035,
        0.012,
        "Allocation is a land-budget scenario. Eligible cells connect to the existing metro and lie near a tested public road. Crop conversion is permitted.",
        fontsize=9,
        color="#39494d",
    )
    fig.subplots_adjust(left=0.035, right=0.97, top=0.77, bottom=0.20, wspace=0.12)
    fig.savefig(output, dpi=145, facecolor="white")
    plt.close(fig)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("allocation", type=Path)
    cli.add_argument("budgets", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    draw(args.allocation, args.budgets, args.output)
