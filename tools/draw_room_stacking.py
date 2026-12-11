"""Draw exact bathroom stacking rates by building use from stacked_rooms.py output."""

import argparse
import json
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.patches import Patch


def render(report, target):
    groups = [
        ("lodging", "Lodging"),
        ("sleeping_with_grade_sales_or_food", "Sleeping + ground-floor sales or food"),
        ("sleeping_with_multiple_kitchens", "Sleeping + multiple kitchens"),
        ("other_sleeping", "Other buildings with sleeping rooms"),
        ("all", "All building uses"),
    ]
    data = json.loads(report.read_text(encoding="utf-8"))["by_cohort"]
    paper, ink, muted = "#f8f6ee", "#233937", "#536461"
    colors = ["#246b66", "#e0bc73", "#dddcd5"]
    fig = plt.figure(figsize=(12.4, 5.3), facecolor=paper)
    fig.text(
        0.045,
        0.885,
        "Where does an upstairs bathroom land?",
        size=24,
        weight="bold",
        color=ink,
    )
    fig.text(
        0.045,
        0.80,
        "Share of upper bathrooms by how much of their footprint sits above a bathroom on the floor below.",
        size=11.8,
        color=muted,
    )
    ax = fig.add_axes((0.37, 0.20, 0.44, 0.53), facecolor=paper)
    for i, (group, name) in enumerate(groups):
        row = data[group]["bathroom"]
        n = row["rooms"]
        fractions = [
            row["complete_overlap"] / n,
            (row["any_overlap"] - row["complete_overlap"]) / n,
            1 - row["any_overlap"] / n,
        ]
        offset = 0
        for share, color in zip(fractions, colors, strict=True):
            ax.barh(i, share, left=offset, height=0.56, color=color)
            offset += share
        ax.text(-0.04, i, name, ha="right", va="center", color=ink, size=10.3)
        ax.text(
            1.04,
            i,
            f"{row['complete_overlap']:,} / {n:,}",
            ha="left",
            va="center",
            color=ink,
            size=10.4,
        )
    ax.text(1.04, -0.62, "Fully aligned", color=muted, size=9.5)
    ax.set(xlim=(0, 1), ylim=(4.55, -0.6))
    ax.set_axis_off()
    fig.legend(
        handles=[
            Patch(color=c, label=t)
            for c, t in zip(
                colors, ("Completely above", "Partly above", "No overlap"), strict=True
            )
        ],
        loc="lower center",
        ncol=3,
        bbox_to_anchor=(0.54, 0.087),
        frameon=False,
    )
    fig.text(
        0.045,
        0.034,
        "Measured in common map coordinates across adjacent, nonnegative storeys. Each upper room counts once.",
        size=9.6,
        color=muted,
    )
    fig.savefig(target, dpi=155)
    plt.close(fig)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("report", type=Path)
    cli.add_argument("target", type=Path)
    args = cli.parse_args()
    render(args.report, args.target)
