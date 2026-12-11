"""Draw generated farm compounds and enlarged signed court details."""

import argparse
from pathlib import Path

from draw_domestic_bath_plan import point, read
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle


PAPER, INK, MUTED = "#f7f6ed", "#293c36", "#586b60"
GROUND = "#e8ebd8"
CONTEXT = {
    "County road": "#b8bdba", "Farm drive": "#c9b89a", "Original apron or walk": "#e5d8bc",
    "Kitchen garden": "#a8bd81",
    "House": "#72806b", "Shed": "#917951",
}
ZONES = {"Branch": "#7facb1", "Handling": "#accbcc", "Bench": "#365f60"}
ROUTES = {"Shed approach": "#9e6442", "Court work route": "#354d87"}


def frame(ax, records, centre, width, depth, detail):
    cx, cy = centre

    def local(p):
        return p[0] - cx, p[1] - cy

    ax.add_patch(Rectangle((-width / 2, -depth / 2), width, depth, facecolor=GROUND))
    for kind, palette in [("context", CONTEXT), ("zone", ZONES)]:
        for row in records[kind]:
            x, y = local(point(row))
            ax.add_patch(Rectangle((x - 0.5, y - 0.5), 1, 1, facecolor=palette[row["label"]],
                                   edgecolor=PAPER if detail else "none", linewidth=0.42))
    # Draw both paths at a shared width. The new court branch stays legible where the walks coincide.
    for label, pigment in ROUTES.items():
        for row in records["walk"]:
            if row["label"] == label:
                a, b = local(point(row)), local(point(row, "to_"))
                ax.plot(*zip(a, b, strict=True), color=pigment, lw=1.35,
                        alpha=0.95, linestyle="--" if label == "Shed approach" else "-", zorder=3)
    for row in records["door"] + records["access"]:
        x, y = local(point(row))
        ax.scatter(x, y, s=18, marker="s", color=INK, edgecolor=PAPER, linewidth=0.55, zorder=5)
    contact, = records["contact"]
    stand, bench = local(point(contact)), local(point(contact, "to_"))
    ax.scatter(*stand, s=22 if detail else 16, facecolor=PAPER, edgecolor=ROUTES["Court work route"], zorder=5)
    if detail:
        ax.annotate("", bench, stand, arrowprops={"arrowstyle": "-|>", "lw": 1.3, "color": INK}, zorder=5)
        ax.text(bench[0], bench[1] - 0.67, "Bench", ha="center", va="bottom", color=INK, fontsize=7.8)
    else:
        for label in ("House", "Shed"):
            cells = [local(point(row)) for row in records["context"] if row["label"] == label]
            x = sum(p[0] for p in cells) / len(cells)
            y = sum(p[1] for p in cells) / len(cells)
            ax.text(x, y, label, color=PAPER, ha="center", va="center", fontsize=8, weight="bold", zorder=5)
    ax.set(xlim=(-width / 2, width / 2), ylim=(depth / 2, -depth / 2), aspect="equal")
    ax.set_axis_off()


def extent(points):
    x, y = zip(*points, strict=True)
    centre = ((max(x) + min(x)) / 2, (max(y) + min(y)) / 2)
    return centre, max(x) - min(x) + 1, max(y) - min(y) + 1


def draw(plans, output):
    n = len(plans)
    fig, axes = plt.subplots(2, n, squeeze=False, figsize=(4.25 * n, 10.0), facecolor=PAPER,
                             gridspec_kw={"height_ratios": [1.56, 1]})
    fig.subplots_adjust(left=0.062, right=0.952, top=0.844, bottom=0.154, hspace=0.37, wspace=0.21)
    fig.text(0.062, 0.947, "Farm work courts", fontsize=24, color=INK, weight="bold")
    fig.text(0.062, 0.908, "County access, retained farm buildings, and enlarged workbench plans", fontsize=10, color=MUTED)
    fields = [extent([point(r) for r in rs["context"] + rs["zone"]]) for rs in plans.values()]
    width, depth = (max(span[i] for span in fields) + 2 for i in (1, 2))
    for col, ((address, records), (centre, _, _)) in enumerate(zip(plans.items(), fields, strict=True)):
        spec, = records["court"]
        w, d = map(int, spec["value"].split(";"))
        seed, fx, fy, _, _, _ = address
        frame(axes[0][col], records, centre, width, depth, False)
        axes[0][col].set_title(f'{spec["label"]} · {w} × {d} m', loc="left", fontsize=13, color=INK, weight="bold", pad=14)
        axes[0][col].text(0, 1.003, f"Seed {seed} · Farm ({fx}, {fy})", transform=axes[0][col].transAxes,
                          va="top", fontsize=8, color=MUTED)
        near, _, _ = extent([point(r) for r in records["zone"]] + [point(spec)])
        frame(axes[1][col], records, near, 12, 10, True)
        axes[1][col].set_title("Branch and working side", loc="left", fontsize=10, color=INK, pad=8)
    legend = [Patch(facecolor=tint, label=label) for label, tint in CONTEXT.items()]
    legend.extend(Patch(facecolor=tint, label=label) for label, tint in ZONES.items())
    legend.extend(Line2D([], [], color=tint, label=label) for label, tint in ROUTES.items())
    fig.legend(handles=legend, loc="lower center", bbox_to_anchor=(0.5, 0.052), ncol=4, frameon=False,
               labelcolor=INK, fontsize=8.4)
    fig.text(0.062, 0.023, "North is up. Scale is shared within each row. The enlarged grid is one metre per square.",
             color=MUTED, fontsize=8)
    output.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(output, dpi=170, facecolor=PAPER)
    plt.close(fig)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("plans", type=Path, nargs="+")
    cli.add_argument("--out", required=True, type=Path)
    args = cli.parse_args()
    plans = read(args.plans)
    if not plans:
        cli.error("no fitted courts found")
    draw(plans, args.out)


if __name__ == "__main__":
    main()
