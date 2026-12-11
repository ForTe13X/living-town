"""Draw three floors of two original low-rise Bevy hotels from the TSV exports."""

import argparse
from pathlib import Path

from draw_hotel_section import COLOR, INK, MUTED, PAPER, draw_floor, point, read_plan
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.patches import Patch


def street_frame(floors):
    site = floors[0]["site"][0]
    cx, cy = point(site)
    nx, ny = point(site, "to_")
    for level in floors.values():
        for kind, records in level.items():
            if kind == "site":
                continue
            for row in records:
                for prefix in ("", "to_", "anchor_"):
                    if row[prefix + "x"]:
                        x, y = point(row, prefix)
                        x, y = x - cx, y - cy
                        row[prefix + "x"] = x * abs(ny) + y * abs(nx)
                        row[prefix + "y"] = x * nx + y * ny
    cells = [point(row) for floor in floors.values() for row in floor["cell"]]
    return (
        min(x for x, _ in cells) - 1,
        max(x for x, _ in cells) + 1,
        -1,
        max(y for _, y in cells) + 1,
    )


def render(compact, dining, output):
    COLOR.update(
        dict.fromkeys(
            ("Office", "Laundry", "StaffBath", "StaffRest", "StaffLiving"),
            COLOR["Staff"],
        )
    )
    fig = plt.figure(figsize=(14.2, 8.6), facecolor=PAPER)
    fig.text(0.04, 0.94, "One stair bank or two?", size=27, weight="bold", color=INK)
    fig.text(
        0.04,
        0.899,
        "Two original three-storey hotels in the seed-42 region. The primary street entrance is at the bottom of each floor.",
        size=12,
        color=MUTED,
    )
    columns = [0.043, 0.365, 0.687]
    for tsv, title, top, bottom in [
        (compact, "Compact hotel  ·  two adjacent stair lanes", 0.828, 0.501),
        (dining, "Dining hotel  ·  stairs at opposite ends of the hall", 0.437, 0.124),
    ]:
        floors = read_plan(tsv)
        bounds = street_frame(floors)
        fig.text(0.04, top + 0.016, title, size=15, weight="bold", color=INK)
        for z, left in enumerate(columns):
            floor = floors[z]
            rooms = sum(row["label"] == "Guest" for row in floor["threshold"])
            ax = fig.add_axes([left, bottom + 0.018, 0.274, top - bottom - 0.04])
            draw_floor(ax, floor, bounds)
            fig.text(
                left + 0.137,
                bottom,
                f"{'Ground floor' if z == 0 else 'Level ' + str(z)}  ·  {rooms} suites",
                ha="center",
                size=10.5,
                color=INK,
            )
    handles = [
        Patch(color=COLOR[value], label=name)
        for value, name in (
            ("Guest", "Guest room"),
            ("Bath", "Private bath"),
            ("Hall", "Public hall"),
            ("Dining", "Dining room"),
            ("Staff", "Staff / service"),
        )
    ]
    handles.extend(
        [
            Patch(color="#78637e", label="Stair tread"),
            Line2D([0], [0], color="#b64d25", lw=2, label="Operable door"),
        ]
    )
    fig.legend(
        handles=handles,
        loc="lower center",
        bbox_to_anchor=(0.5, 0.033),
        ncol=len(handles),
        frameon=False,
        fontsize=10,
    )
    fig.savefig(output, dpi=155, facecolor=PAPER)
    plt.close(fig)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("compact", "dining", "output"):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    render(args.compact, args.dining, args.output)
