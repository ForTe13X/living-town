"""Compare frozen and revised Bevy floor plans with aggregate installed-hotel measurements."""

import argparse
import json
from collections import Counter
from pathlib import Path

from draw_hotel_section import COLOR, INK, MUTED, PAPER, draw_floor, point, read_plan
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.patches import Patch

ROLES = {
    "Bar": "bar",
    "Kitchen": "restaurantkitchen_fancy",
    "Dining": "restaurantdining_fancy",
    "Lobby": "lobby",
    "Hall": "hall",
}
OUTSIDE = {"Opening", "Balcony", "Terrace"}


def render(old_file, new_file, reference, output):
    old, new = read_plan(old_file), read_plan(new_file)
    ref = json.loads(reference.read_text(encoding="utf-8"))["guest_plates"]["storeys"]

    def counts(floor):
        return Counter(row["label"] for row in floor["cell"])

    fig = plt.figure(figsize=(13, 7.9), facecolor=PAPER)
    fig.text(
        0.045, 0.945, "Inside the same hotel site", size=27, color=INK, weight="bold"
    )
    fig.text(
        0.045,
        0.907,
        "Original Bevy plans at a fixed address, with aggregate measurements from the installed hotel",
        size=12,
        color=MUTED,
    )
    grid = fig.add_gridspec(
        2,
        2,
        left=0.05,
        right=0.958,
        top=0.823,
        bottom=0.11,
        wspace=0.22,
        hspace=0.70,
        height_ratios=[1.10, 1.0],
    )
    swatches = [
        Patch(color=COLOR[role], label=role)
        for role in ("Lobby", "Dining", "Bar", "Kitchen", "Hall")
    ]
    swatches[3].set_label("Kitchen / service")
    for ax, plan, title in [
        (fig.add_subplot(grid[0, 0]), old, "Previous ground floor · v30"),
        (fig.add_subplot(grid[0, 1]), new, "Refitted ground floor · v31"),
    ]:
        coords = [point(row) for row in plan[0]["cell"]]
        xs, ys = zip(*coords, strict=True)
        draw_floor(ax, plan[0], (min(xs) - 1, max(xs) + 1, min(ys) - 1, max(ys) + 1))
        ax.set_title(title, color=INK, size=15, loc="left", pad=5, weight="bold")
    fig.legend(
        handles=swatches,
        loc="center",
        bbox_to_anchor=(0.50, 0.488),
        ncol=5,
        frameon=False,
        fontsize=10,
    )
    prior, latest = counts(old[0]), counts(new[0])
    ax = fig.add_subplot(grid[1, 0])
    styles = [
        ("Installed", "#243d3a", "o"),
        ("v30", "#a85c38", "x"),
        ("v31", "#287b8b", "+"),
    ]
    for job, key in enumerate(ROLES):
        values = [
            ref[0]["supported_by_room_label"][ROLES[key]],
            prior[key],
            latest[key],
        ]
        for value, (_, color, marker), jitter in zip(
            values, styles, [0.14, 0, -0.14], strict=True
        ):
            ax.scatter(value, job + jitter, s=36, marker=marker, c=color, zorder=3)
    ax.set(
        yticks=range(len(ROLES)),
        yticklabels=list(ROLES),
        xlabel="Floor squares assigned to the room use",
    )
    ax.set_title("Ground-floor allocation", loc="left")
    ax.invert_yaxis()
    ax.set_xlim(-45, 1590)
    ax = fig.add_subplot(grid[1, 1])
    zs = list(range(8))
    for i, plan in enumerate((None, old, new)):
        values = [
            sum(ref[z]["supported_by_room_label"].values())
            if plan is None
            else sum(v for k, v in counts(plan[z]).items() if k not in OUTSIDE)
            for z in zs
        ]
        _, c, m = styles[i]
        ax.plot(
            zs,
            values,
            marker=m,
            color=c,
            lw=2 if i == 1 else 1,
            ms=7,
            linestyle=("--" if i == 2 else "-"),
        )
    ax.set(xticks=zs, xlabel="Storey above grade", ylabel="Enclosed, supported squares")
    ax.set_title("Enclosed area through the building", loc="left")
    for ax in fig.axes[-2:]:
        ax.set_facecolor(PAPER)
        ax.grid(axis="both", color="#d9d9cd", linewidth=0.55)
        ax.set_axisbelow(True)
        ax.spines[["top", "right"]].set_visible(False)
        ax.tick_params(labelsize=9)
        ax.title.set_fontsize(14)
        ax.title.set_fontweight("bold")
        ax.title.set_color(INK)
    handles = [Line2D([0], [0], color=c, marker=m, lw=0, label=l) for l, c, m in styles]
    fig.legend(
        handles=handles,
        loc="center",
        bbox_to_anchor=(0.51, 0.036),
        ncol=3,
        frameon=False,
    )
    fig.savefig(output, dpi=155, facecolor=PAPER)
    plt.close(fig)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    for name in ("old_file", "new_file", "reference", "output"):
        cli.add_argument(name, type=Path)
    args = cli.parse_args()
    render(**vars(args))
