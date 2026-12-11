"""Compare two upper-floor exports from the same shop.

    cargo run --release -p worldgen --example shop_floor_plan -- --street-block 38 31122026 -52345 100151 > floor-38.csv
    cargo run --release -p worldgen --example shop_floor_plan -- --street-block 39 31122026 -52345 100151 > floor-39.csv
    python tools/present_living_entry.py floor-38.csv floor-39.csv gallery-living-entry-v39.png
"""

import argparse
from pathlib import Path

from matplotlib import pyplot as plt
from matplotlib.lines import Line2D

from present_fixed_shop_footprint import INK, MUTED, PAPER, floor_map, inspect, scale_bar


def entry_rooms(shop):
    return [shop.upper[x, y - 1]["kind"] for x, y in shop.private]


def draw_furniture(ax, shop):
    # Show the furniture at each end of the route from front door to kitchen.
    for (x, y), row in shop.upper.items():
        symbol = {
            ("Kitchen", "Counter"): ("s", "#32616d"),
            ("Living", "Table"): ("o", "#9f4a33"),
            ("Living", "Chair"): ("^", "#2b6243"),
        }.get((row["kind"], row["fixture"]))
        if symbol:
            marker, color = symbol
            ax.scatter(
                x, y, s=31, marker=marker, color=color,
                edgecolor="white", linewidth=0.8, zorder=5,
            )


def present(prior, current, output):
    a, b = inspect(prior), inspect(current)
    address = a.grade[next(p for p, r in a.grade.items() if "shop" in r["marks"])]
    next_address = b.grade[next(p for p, r in b.grade.items() if "shop" in r["marks"])]
    site = ("seed", "shop_x", "shop_y")
    if any(address[k] != next_address[k] for k in site):
        raise ValueError("Both exports must describe the same address")
    if a.private != b.private or a.beds != b.beds or a.deck != b.deck or a.hall or b.hall:
        raise ValueError("Expected matching private doors, bedrooms and open gallery")
    if entry_rooms(a) != ["Kitchen"] * 3 or entry_rooms(b) != ["Living", "Kitchen", "Living"]:
        raise ValueError("This plate illustrates two new living rooms around a kitchen-entry home")

    width, height = (max(p[i] for p in b.grade) + 1 for i in (0, 1))
    fig = plt.figure(figsize=(13.2, 6.5), facecolor=PAPER)
    fig.text(.045, .90, "The room behind the front door", family="DejaVu Serif",
             size=29, color=INK)
    fig.text(.047, .844,
             "In flats A and C, the table moves toward the gallery and the kitchen counter moves farther inside.",
             size=13.1, color=MUTED)
    for i, (shop, title) in enumerate([
        (a, "v38    Three kitchen entrances"),
        (b, "v39    Two living-room entrances"),
    ]):
        x = .046 + i * .475
        fig.add_artist(Line2D([x, x + .431], [.786, .786], transform=fig.transFigure,
                              color="#aeb7ae", lw=.95))
        fig.text(x, .739, title, size=14, weight="bold", color=INK)
        ax = fig.add_axes([x, .237, .432, .463])
        floor_map(ax, shop, True, width, height)
        draw_furniture(ax, shop)
        scale_bar(ax, -.06)

    symbols = [
        Line2D([], [], color="#32616d", marker="s", ls="", label="Kitchen counter", markersize=7),
        Line2D([], [], color="#9f4a33", marker="o", ls="", label="Living-room table", markersize=7),
        Line2D([], [], color="#2b6243", marker="^", ls="", label="Seat", markersize=7),
    ]
    fig.legend(handles=symbols, loc="center left", bbox_to_anchor=(.038, .135),
               ncol=3, borderaxespad=0, frameon=False, handletextpad=.25,
               columnspacing=1.5, labelcolor=INK, fontsize=11)
    fig.text(.52, .125, f"{sum(b.beds)} bedrooms   ·   {len(b.deck)} m² shared deck   ·   3 private doors",
             size=11, color=INK)
    fig.add_artist(Line2D([.046, .951], [.085, .085], transform=fig.transFigure,
                          color="#b9beb5", lw=.8))
    fig.text(.046, .040, f"Upper storey   /   Seed {b.seed}    ·    Shop at ({address['shop_x']}, {address['shop_y']})",
             color=MUTED, size=9.7)
    fig.text(.95, .04, "One grid cell = 1 m²", ha="right", color=MUTED, size=9.7)
    fig.savefig(output, dpi=180, facecolor=PAPER)
    plt.close(fig)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("prior", "current", "output"):
        parser.add_argument(argument, type=Path)
    args = parser.parse_args()
    present(args.prior, args.current, args.output)
