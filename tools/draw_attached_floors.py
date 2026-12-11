"""Draw both storeys and actual room ownership on either side of one stepped party wall."""

import argparse
import csv
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle

PAPER = "#f8f6ef"
INK = "#24363c"
BOUNDARY = "#bd552e"
REFERENCE = "#704077"
USABLE = "#a53e23"
COLORS = {
    "Wall": "#34484d", "Living": "#b1cac3", "Kitchen": "#edba99", "Circulation": "#dfd6b5",
    "Rest": "#ccb4c7", "Bath": "#adc4d6", "Door": "#d69a43", "Opening": "#e4e9e5",
}


def render(source, output):
    with source.open(encoding="utf-8-sig", newline="") as data:
        rows = list(csv.DictReader(data))
    homes = [next(r for r in rows if int(r["west_to_east"]) == i) for i in range(2)]
    x0, seam, x1 = (int(homes[0]["nominal_min_x"]), int(homes[1]["nominal_min_x"]),
                    int(homes[1]["nominal_max_x"]))
    depth = max(int(r["depth_from_street"]) for r in rows) + 1
    jog = int(homes[0]["jog_depth"])
    offset = int(homes[0]["east_offset"])
    if offset == 0:
        raise ValueError("The two homes must share a stepped wall")

    fig = plt.figure(figsize=(12.4, 8.5), facecolor=PAPER)
    fig.text(0.065, 0.935, "Two private homes with a stepped party wall", fontsize=25, color=INK, weight="bold")
    fig.text(0.065, 0.887,
             f"Private floor plans on the captured street in metro {homes[0]['settlement']}  ·  "
             f"Seed {homes[0]['seed']}  ·  One square per metre", fontsize=12, color=INK)
    for level, title in enumerate(["Ground floor", "First upper floor"]):
        left = 0.065 + level * 0.47
        ax = fig.add_axes([left, 0.32, 0.411, 0.456])
        ax.set_aspect("equal")
        ax.set(xlim=(x0-0.3, x1+0.3), ylim=(-1.25, depth+0.4))
        ax.axis("off")
        ax.set_title(title, fontsize=16, color=INK, weight="bold", pad=8)
        borrowed_cells = 0
        for row in rows:
            if int(row["level"]) != level:
                continue
            x, y = int(row["world_x"]), int(row["depth_from_street"])
            kind = row["cell"]
            ax.add_patch(Rectangle((x,y), 1, 1, facecolor=COLORS[kind], edgecolor=PAPER, linewidth=0.32))
            outside = not int(row["nominal_min_x"]) <= x < int(row["nominal_max_x"])
            if outside and kind in ("Kitchen", "Rest") and not row["fixture"]:
                ax.add_patch(Rectangle((x+0.06,y+0.06), 0.88, 0.88, facecolor="none",
                                       hatch="////", edgecolor=USABLE, linewidth=0.45))
                borrowed_cells += 1
            if row["fixture"]:
                ax.plot(x+0.5, y+0.5, marker="s", color="#66594f", markersize=3, zorder=3)
            if row["stair"] == "tread" or kind == "Opening":
                ax.plot([x+0.13, x+0.87], [y+0.28, y+0.72], color=INK, lw=1.3)
            if row["stair"] in ("lower", "upper"):
                ax.plot(x+0.5, y+0.5, marker="o", markersize=6, markerfacecolor="white",
                        markeredgewidth=1.3, markeredgecolor=INK, zorder=4)
        ax.plot([seam,seam,seam+offset,seam+offset], [0,jog,jog,depth],
                color=BOUNDARY, linewidth=2.5, zorder=5, solid_capstyle="butt")
        ax.plot([seam,seam], [jog,depth], color=REFERENCE, ls=(0,(2,1)), lw=2, zorder=6)
        if level == 0:
            for home in homes:
                ax.scatter(int(home["door_x"])+0.5, -0.45, marker="^", color=INK, s=27, clip_on=False)
        prefix = "Kitchen" if level == 0 else "Bedroom"
        fig.text(left, 0.285, f"{prefix} has {borrowed_cells} walkable cells beyond its nominal bay.", fontsize=11, color=INK)
    fig.text(0.065, 0.818, "Rear yards", fontsize=10, color="#526666")
    fig.text(0.065, 0.228,
             f"The wall steps {abs(offset)} m at a depth of {jog} m. Each home has a street door, a yard door and its own stair.",
             fontsize=12, color=INK)
    handles = [Patch(facecolor=COLORS[key], label=name) for key,name in
               (("Living","Living"),("Kitchen","Kitchen"),("Rest","Bedroom"),("Bath","Bath"),
                ("Circulation","Hall"),("Door","Door"))]
    fig.legend(handles=handles, loc="upper left", bbox_to_anchor=(0.06,0.197), ncols=6, frameon=False, fontsize=10)
    marks = [
        Line2D([],[],color=BOUNDARY,lw=2.5,label="Actual party wall"),
        Line2D([],[],color=REFERENCE,lw=2,ls="--",label="Nominal bay line"),
        Patch(facecolor="none",edgecolor=USABLE,hatch="////",label="Borrowed room cells"),
        Line2D([],[],marker="o",color=INK,markerfacecolor="white",lw=0,label="Stair landing"),
        Line2D([],[],marker="s",color="#66594f",lw=0,label="Fixture"),
    ]
    fig.legend(handles=marks, loc="upper left", bbox_to_anchor=(0.06,0.146), ncols=5, frameon=False, fontsize=10)
    fig.text(0.065, 0.064,
             "Street doors at " + " and ".join(f"({int(h['door_x']):,}, {int(h['door_y']):,})" for h in homes)
             + ". Both floor plates come from the version 25 generator.", fontsize=9.5, color="#526666")
    fig.savefig(output, dpi=155, facecolor=PAPER)
    plt.close(fig)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("cells", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    render(args.cells, args.output)
