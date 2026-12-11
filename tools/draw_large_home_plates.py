"""Compare measured storey bounds, circulation and sleeping space in three shipped buildings."""

import argparse
import json
from itertools import groupby
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.patches import Rectangle

PAPER = "#f9f7f1"
INK = "#203538"
MUTED = "#4d6465"
RULE = "#cdd5d0"
BEDROOM = "#bc6b49"
STUDIO = "#4b8984"
HEAD = "#c6cecb"


def select_records(data):
    records = (
        data["records"] + data["other_large_records_outside_exact_domestic_selection"]
    )
    selected = []
    for count in (51, 52, 66):
        (record,) = [r for r in records if r["kitchens"] == count]
        floors = sorted(record["floors"], key=lambda f: f["level"])
        if [f["level"] for f in floors] != list(range(len(floors))):
            raise ValueError(f"Missing storey in the {count}-kitchen example")
        suite_measure = (
            "kitchens_in_single_threshold_suites"
            if count == 51
            else "of_additional_suites_with_explicit_bed_in_living_room"
        )
        if sum(f["kitchen"] for f in floors) != count or any(
            f[suite_measure] != f["kitchen"] for f in floors
        ):
            raise ValueError(
                "Kitchen and structurally verified suite totals do not agree"
            )
        selected.append((count, suite_measure, floors))
    return selected


def floor_bounds(floors):
    for bounds, group in groupby(floors, key=lambda f: tuple(f["width_depth_sorted"])):
        levels = [f["level"] for f in group]
        if levels == [0]:
            label = "Ground"
        elif len(levels) == 1:
            label = f"L{levels[0]}"
        else:
            start = "Ground" if levels[0] == 0 else f"L{levels[0]}"
            label = f"{start}–L{levels[-1]}"
        yield label, f"{bounds[0]} × {bounds[1]}"


def render(source, output):
    with source.open(encoding="utf-8-sig") as data:
        selected = select_records(json.load(data))
    fig = plt.figure(figsize=(14, 8.0), facecolor=PAPER)
    ax = fig.add_axes([0.0, 0.0, 1.0, 1.0], xlim=(0, 1400), ylim=(0, 800))
    ax.set_axis_off()

    def label(x, y, value, size=11, *, color=INK, bold=False, align="left"):
        ax.text(
            x,
            y,
            value,
            va="center",
            ha=align,
            fontsize=size,
            color=color,
            fontweight="bold" if bold else "normal",
            family="DejaVu Sans",
        )

    left, right = 52, 1350
    label(left, 743, "How three buildings fit 51, 52 and 66 suites", 27, bold=True)
    label(
        left,
        699,
        "Each suite has one kitchen, a bathroom and a private threshold connected to a street entrance.",
        14,
        color=MUTED,
    )

    def row(z):
        return 289 + 43 * z

    starts = [112, 527, 942]
    for start, (total, measure, floors) in zip(starts, selected, strict=True):
        paint = BEDROOM if total == 51 else STUDIO
        label(start, 625, f"{total} suites", 21, bold=True)
        label(
            start,
            595,
            "Named bedrooms" if total == 51 else "Bed tiles in living rooms",
            12,
            color=MUTED,
        )
        metrics = [start + 238, start + 308, start + 367]
        label(start + 93, 553, "Floor width", 10, color=MUTED, align="center")
        for x, title in zip(metrics, ("Suites", "Cells", "Up"), strict=True):
            label(x, 553, title, 10, color=MUTED, align="right")
        ax.plot([start, start + 371], [537] * 2, lw=0.8, color=RULE)
        for f in floors:
            y = row(f["level"])
            width = max(f["width_depth_sorted"]) * 2.85
            ax.add_patch(
                Rectangle(
                    (start + 93 - width / 2, y - 14),
                    width,
                    28,
                    lw=0,
                    facecolor=paint if f[measure] else HEAD,
                )
            )
            values = [
                f[measure],
                f["supported_unique_room_cells"],
                f["departing_flights"],
            ]
            for x, value in zip(metrics, values, strict=True):
                label(x, y, f"{value:,}", 12, align="right", bold=x == metrics[0])
        ax.plot([start, start + 371], [266] * 2, lw=0.8, color=RULE)
        for i, (label_text, size) in enumerate(floor_bounds(floors)):
            label(start, 238 - i * 24, label_text, 10, color=MUTED)
            label(start + 112, 238 - i * 24, size, 11, bold=True)
    for z in range(6):
        label(left, row(z), "G" if z == 0 else f"L{z}", 11, color=MUTED, bold=True)

    ax.plot([left, right], [158] * 2, lw=0.9, color=RULE)
    label(left, 133, "Floor width", 10, bold=True)
    label(
        left + 115,
        133,
        "Longer side of the labeled indoor bounds, centered at a common scale. Dimensions above are in tiles.",
        10,
    )
    label(left, 110, "Cells", 10, bold=True)
    label(
        left + 115,
        110,
        "Unique indoor squares with floor or stair support. Light gray marks the seven-cell stair headhouse.",
        10,
    )
    label(left, 87, "Up", 10, bold=True)
    label(
        left + 115,
        87,
        "Verified flights departing each storey. Each has three aligned treads and supported endpoints.",
        10,
    )
    label(
        left,
        40,
        "Project Zomboid 42.22.2  ·  Muldraugh map  ·  Packed room, tile and stair measurements",
        10,
        color=MUTED,
    )
    fig.savefig(output, dpi=150, facecolor=PAPER)
    plt.close(fig)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    render(args.source, args.output)
