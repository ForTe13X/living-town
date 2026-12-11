"""Draw the cross-district reuse and adjacent-storey results from building_program_reuse."""

import argparse
import json
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.patches import Patch

LABELS = {
    "grade_outbuilding": "Dedicated outbuilding",
    "other_sleeping": "Other sleeping",
    "sleeping_with_multiple_kitchens": "Sleeping + multiple kitchens",
    "sleeping_with_grade_sales_or_food": "Sleeping + grade sales / food",
    "lodging": "Lodging",
    "grade_sales_or_food": "Grade sales / food",
    "grade_office": "Grade office",
    "grade_industrial": "Grade industrial",
    "grade_public_service": "Grade public service",
    "remainder": "Other labels",
}
PAPER, INK, SUBTLE = "#faf8f2", "#243b39", "#5f6a63"
SHELL, PARTITION = "#ba6131", "#146d71"
FLOORS = ["#3c7778", "#d2a056", "#a0a9ac"]


def render(report, output):
    data = json.loads(report.read_text(encoding="utf-8"))
    cohorts = data["exclusive_cohorts"]
    fig, (repeat, upper) = plt.subplots(1, 2, figsize=(13.7, 6.3), facecolor=PAPER)
    fig.subplots_adjust(left=0.245, right=0.928, bottom=0.204, top=0.756, wspace=0.29)
    fig.text(
        0.041,
        0.923,
        "How often a building plan repeats depends on its use",
        fontsize=23,
        weight="bold",
        color=INK,
    )
    fig.text(
        0.041,
        0.872,
        "Build 42.22.2  ·  9,102 ground-floor records  ·  matches across 1,024-tile districts",
        fontsize=12,
        color=SUBTLE,
    )
    repeat.set_title(
        "Ground plan found in another district",
        loc="left",
        size=13,
        pad=14,
        weight="bold",
        color=INK,
    )
    upper.set_title(
        "What changes on the first upper floor?",
        loc="left",
        size=13,
        pad=14,
        weight="bold",
        color=INK,
    )
    labels = []
    for y, (key, label) in enumerate(LABELS.items()):
        entry = cohorts[key]
        reuse = entry["grade_reuse"]
        n = reuse["grade_records"]
        labels.append(f"{label}   ({n:,})")
        data_at = [
            100 * reuse[s]["matched_outside_own_district"]["fraction"]
            for s in ("shell", "partition")
        ]
        repeat.plot(data_at, [y, y], lw=2.3, c="#c5c1b7", zorder=1)
        repeat.scatter(data_at[0], y, marker="D", s=30, c=SHELL, zorder=2)
        repeat.scatter(
            data_at[1],
            y,
            marker="o",
            s=38,
            facecolors=PAPER,
            edgecolors=PARTITION,
            linewidths=1.8,
            zorder=3,
        )
        rates = entry["grade_to_first_upper"]
        eligible = rates["records_with_level_1"]["count"]
        left = 0
        for metric, color in zip(
            (
                "same_plate_same_partition",
                "same_plate_new_partition",
                "changed_coverage",
            ),
            FLOORS,
            strict=True,
        ):
            width = 100 * rates[metric]["count"] / eligible if eligible else 0
            upper.barh(y, width, left=left, height=0.51, color=color)
            left += width
        upper.text(
            103,
            y,
            f"{eligible:,}",
            va="center",
            ha="left",
            size=9,
            color=SUBTLE,
            clip_on=False,
        )
    for ax in (repeat, upper):
        ax.set(
            xlim=(-2, 101),
            ylim=(len(labels) - 0.43, -0.65),
            xticks=[0, 25, 50, 75, 100],
        )
        ax.set_xticklabels(["0", "25", "50", "75", "100%"], color=SUBTLE)
        ax.set_facecolor(PAPER)
        ax.tick_params(length=0, pad=4)
        ax.grid(axis="x", color="#dedcd2", lw=0.7)
        ax.set_axisbelow(True)
        ax.spines[:].set_visible(False)
    repeat.set_yticks(range(len(labels)), labels, fontsize=10, color=INK)
    upper.set_yticks([])
    upper.text(103, -0.84, "Pairs", size=9, color=SUBTLE, clip_on=False)
    legends = [
        Line2D([], [], ls="", marker="D", color=SHELL, label="Footprint"),
        Line2D(
            [], [], ls="", marker="o", mfc=PAPER, mec=PARTITION, label="Room partition"
        ),
    ]
    repeat.legend(
        handles=legends,
        loc="upper center",
        bbox_to_anchor=(0.53, -0.105),
        ncol=2,
        frameon=False,
        fontsize=9,
    )
    upper.legend(
        handles=[
            Patch(fc=c, label=l)
            for c, l in zip(
                FLOORS, ["Both repeat", "Repartition", "New footprint"], strict=True
            )
        ],
        loc="upper center",
        bbox_to_anchor=(0.51, -0.105),
        ncol=3,
        frameon=False,
        fontsize=9,
        columnspacing=1,
    )
    fig.text(
        0.041,
        0.039,
        "Each record enters one label-defined cohort. Parentheses give ground-floor counts. The right-hand chart includes only buildings with both floors.",
        size=10,
        color=SUBTLE,
    )
    fig.savefig(output, dpi=154, facecolor=PAPER)
    plt.close(fig)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("report", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    render(args.report, args.output)
