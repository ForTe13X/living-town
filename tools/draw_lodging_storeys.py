"""Plot occupied levels and lodging counts from four private aggregate floor audits."""

import argparse
import json
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.patches import Patch

PAPER = "#f7f5ef"
INK = "#24383c"
MUTED = "#5b6865"
GUEST = "#26766c"
OTHER = "#bcb8a9"
PROGRAMS = (
    (17, "Roadside hall"),
    (27, "Lodging with dining"),
    (20, "Mixed-use hotel"),
    (21, "Tower"),
)


def draw(paths, target):
    fig, axes = plt.subplots(1, 4, figsize=(14.8, 6.7), facecolor=PAPER)
    fig.subplots_adjust(left=0.058, right=0.965, bottom=0.225, top=0.71, wspace=0.45)
    fig.text(
        0.038,
        0.925,
        "Where do the guest rooms begin?",
        color=INK,
        size=27,
        weight="bold",
    )
    fig.text(
        0.039,
        0.855,
        "Four shipped buildings   /   room ownership and floor support measured from the installed map",
        size=12,
        color=MUTED,
    )
    for ax, path, (n, title) in zip(axes, paths, PROGRAMS, strict=True):
        data = json.loads(path.read_bytes())
        if n != data.get("record_number", 20):
            raise ValueError(f"Expected record {n} in {path}")
        counts = {f["level"]: f["guest_labels"] for f in data["floors"]}
        floors = data["guest_plates"]["storeys"]
        largest = max(f["supported_labeled_interior"] for f in floors)
        tower = n == 21
        ax.set_facecolor(PAPER)
        for f in floors:
            z = f["level"]
            width = f["supported_labeled_interior"] / largest
            count = counts[z]
            ax.barh(
                z,
                width,
                height=0.82 if tower else 0.62,
                color=GUEST if count else OTHER,
                edgecolor="none",
            )
            if count:
                ax.text(
                    width + 0.035,
                    z,
                    str(count),
                    va="center",
                    size=8.2 if tower else 10,
                    color=GUEST,
                    weight="bold",
                )
        ax.set_title(
            title + "\n" + f"{sum(counts.values())} guest rooms",
            loc="left",
            pad=14,
            size=13,
            color=INK,
            linespacing=1.5,
        )
        ticks = [0, 5, 10, 15, 20, 25, 27] if tower else list(range(8))
        ax.set(yticks=ticks, ylim=(-0.65, 27.7 if tower else 7.7), xlim=(0, 1.23))
        ax.set_yticklabels([str(z) for z in ticks], color=MUTED, size=8.5)
        ax.set_xticks([])
        ax.tick_params(length=0)
        ax.spines[:].set_visible(False)
        ax.axvline(0, lw=1, color="#85918c", zorder=0)
        ax.text(
            0,
            -0.095,
            f"Peak interior area  {largest:,} cells",
            transform=ax.transAxes,
            color=MUTED,
            size=9,
        )
    fig.legend(
        handles=[
            Patch(fc=GUEST, label="Storey containing guest rooms"),
            Patch(fc=OTHER, label="Other supported interior"),
        ],
        loc="lower left",
        bbox_to_anchor=(0.034, 0.073),
        frameon=False,
        ncol=2,
        fontsize=10,
        labelcolor=INK,
    )
    fig.text(
        0.038,
        0.04,
        "Rows are signed storeys with grade at 0. Bar width is supported interior area relative to each building’s largest floor. Numbers on green bars count guest rooms.",
        color=MUTED,
        size=9,
    )
    fig.savefig(target, dpi=160, facecolor=PAPER)
    plt.close(fig)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("records", nargs=4, type=Path, metavar="REPORT")
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    draw(args.records, args.output)
