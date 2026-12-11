"""Draw frontage pitch from the aggregate six-kitchen survey, in tile units."""

import argparse
from fractions import Fraction
from itertools import pairwise
import json
from pathlib import Path

import matplotlib.pyplot as plt
from matplotlib.patches import Rectangle


def plot(report, output):
    cohorts = report["six_grade_kitchens_by_grade_extent"]
    repeated = cohorts["10x36"]
    hist = repeated["histograms"]
    width, = map(int, hist["grade_six_strip_width_tiles"])
    examples = sorted(hist["longitudinal_centres_from_grade_edge_tiles"].items(),
                      key=lambda entry: -entry[1])
    fig, ax = plt.subplots(figsize=(9.0, 4.7))
    paper, ink, blue = "#faf8f2", "#263c45", "#206f73"
    fig.patch.set_facecolor(paper)
    ax.set_facecolor(paper)
    fig.subplots_adjust(left=0.18, right=0.95, bottom=0.23, top=0.72)
    fig.text(0.055, 0.90, "Kitchen spacing across six equal bays", fontsize=23,
             weight="bold", color=ink)
    fig.text(0.055, 0.82, "Measured room centres along the long axis of 243 buildings with a 36 × 10 tile extent",
             color=ink, fontsize=11)
    for i, (sequence, records) in enumerate(examples):
        y = len(examples) - 1 - i
        centres = [Fraction(v.strip()) for v in sequence.split(",")]
        gaps = [b-a for a, b in pairwise(centres)]
        for bay in range(6):
            ax.add_patch(Rectangle((bay*width, y-0.18), width, 0.36,
                                   facecolor=("#d7e8e1", "#ebe4d5")[bay % 2],
                                   edgecolor=ink, linewidth=0.8))
        ax.plot(centres, [y]*len(centres), linestyle="none", marker="o",
                color=blue, markersize=6)
        for left, right, gap in zip(centres[:2], centres[1:3], gaps[:2]):
            ax.annotate("", (float(right), y+0.26), (float(left), y+0.26),
                        arrowprops={"arrowstyle": "<->", "color": ink})
            ax.text(float((left+right)/2), y+0.33, f"{float(gap):.2f}",
                    fontsize=9, ha="center", color=ink)
        ax.text(-0.7, y, f"{records} buildings", ha="right", va="center",
                color=ink, fontsize=11)
    ax.set(xlim=(0, 6*width), ylim=(-0.40, len(examples)-0.42), yticks=[],
           xticks=[i*width for i in range(7)], xlabel="Position along the frontage (tiles)")
    for side in ("left", "right", "top"):
        ax.spines[side].set_visible(False)
    ax.spines["bottom"].set_color(ink)
    ax.tick_params(colors=ink)
    ax.xaxis.label.set_color(ink)
    fig.text(0.055, 0.09, "Dot = kitchen centre. Each coloured strip is six tiles wide. Neighbors mirror across their shared seam.",
             fontsize=10, color=ink)
    fig.text(0.055, 0.034, "In both arrangements the first and third kitchen centres are exactly twelve tiles apart.",
             fontsize=10, color=ink)
    fig.savefig(output, dpi=145, facecolor=paper)
    plt.close(fig)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("inventory", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    plot(json.loads(args.inventory.read_text(encoding="utf-8-sig")), args.output)
