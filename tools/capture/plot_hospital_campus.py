"""Draw the generated storeys and compare named floor area with two measured campuses."""
import argparse
import json
from pathlib import Path

import matplotlib.pyplot as plt
import numpy as np
from matplotlib.colors import ListedColormap
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle


PAL = {
    " ": "#fbfaf7", "#": "#405565", "+": "#f27d3b", "O": "#afbbb8",
    ".": "#d3dad7", "W": "#5993a2", "R": "#e6b46b", "E": "#84bdad",
    "N": "#96bfae", "S": "#ac93ac", "T": "#cebfa6", "B": "#c3d4d7", "x": "#d7cdae",
}


def floors(ax, floor, bounds):
    xmin, xmax, ymin, ymax = bounds
    values = np.zeros((ymax - ymin + 1, xmax - xmin + 1), dtype=np.uint8)
    symbols = list(PAL)
    x0, y0 = floor["min"]["x"] - xmin, floor["min"]["y"] - ymin
    for y, row in enumerate(floor["rows"]):
        values[y0 + y, x0:x0 + len(row)] = [symbols.index(c) for c in row]
    ax.imshow(values, vmin=0, vmax=len(PAL) - 1, cmap=ListedColormap(list(PAL.values())), interpolation="nearest")
    ax.set_xlim(-3.5, values.shape[1] + 2.5)
    ax.set_ylim(values.shape[0] + 2.5, -3.5)
    ax.set_title(f'Level {floor["level"]}   ·   {floor["named_cells"]:,} squares', fontsize=11, loc="left")
    ax.axis("off")


def ward_plan(ax, ward):
    x0 = min(p["x"] for p in ward["floor_cells"])
    y0 = min(p["y"] for p in ward["floor_cells"])
    def at(p):
        return (p["x"] - x0, p["y"] - y0)
    def put(p, color, margin=0):
        x, y = at(p)
        ax.add_patch(Rectangle((x + margin, y + margin), 1 - 2 * margin, 1 - 2 * margin, facecolor=color))
    for p in ward["floor_cells"]:
        put(p, "#e4ece8")
    for fix in ward["fittings"]:
        put(fix["point"], "#a68d74", 0.1)
    for bed in ward["beds"]:
        put(bed["head"], "#386075", 0.03)
        put(bed["foot"], "#81acb3", 0.03)
    for visit in ward["occupied_bed_visits"].values():
        x, y = at(visit["standing_at"])
        ax.scatter(x + .5, y + .5, s=15, color="#dc722e", zorder=3)
    put(ward["entrance"]["point"], "#ce762e", 0.04)
    ax.autoscale()
    ax.set_aspect("equal")
    ax.invert_yaxis()
    ax.axis("off")


def main():
    args = argparse.ArgumentParser(description=__doc__)
    for name in ["five_level_rounds", "four_level_rounds", "output"]:
        args.add_argument(name, type=Path)
    a = args.parse_args()
    five, four = [json.loads(p.read_text()) for p in (a.five_level_rounds, a.four_level_rounds)]
    fs = five["campus"]["floors"]
    if len(fs) != 5:
        raise ValueError("first walk needs a five-level campus")
    ward = next(iter(four["wards"].values()))
    bounds = (min(f["min"]["x"] for f in fs), max(f["max"]["x"] for f in fs),
              min(f["min"]["y"] for f in fs), max(f["max"]["y"] for f in fs))
    plt.rcParams.update({"font.family": "DejaVu Sans", "font.size": 10, "text.color":"#263b43",
                         "axes.labelcolor":"#263b43","xtick.color":"#46595e","ytick.color":"#46595e"})
    fig = plt.figure(figsize=(15.4,8.3),facecolor="#fbfaf7", layout="constrained")
    rows = fig.add_gridspec(4, 1, height_ratios=[0.36, 1.28, .18, 1.85])
    title = fig.add_subplot(rows[0]); title.axis("off")
    title.text(0,.65,"A hospital with two stair cores and four pavilion wings on either side", fontsize=22, weight="bold")
    title.text(0,.04,f'Bevy seed {five["seed"]} · Footprints share one tile scale and origin. Counts exclude walls, doors and stair openings.',fontsize=11)
    for ax, f in zip(rows[1].subgridspec(1,5).subplots(), fs):
        floors(ax, f, bounds)
    key = fig.add_subplot(rows[2]); key.axis("off")
    key.legend(handles=[Patch(color=PAL[c],label=n) for c,n in [("W","Patient ward"),("E","Clinical department"),("R","Reception"),("S","Storage"),(".","Circulation"),("#","Wall")]],loc="center",ncol=6,frameon=False)
    left, right = rows[3].subgridspec(1,2,width_ratios=[1.15,1]).subplots()
    left.set_facecolor("#fbfaf7")
    for label, counts, color, style in [
        ("Installed · larger",[6542,5432,6286,2548,133],"#80577a","--"),
        ("Installed · smaller",[4190,3543,2738,128],"#488479","--"),
        (f'Bevy · seed {five["seed"]}',[f["named_cells"] for f in fs],"#b3662f","-"),
        (f'Bevy · seed {four["seed"]}',[f["named_cells"] for f in four["campus"]["floors"]],"#335c71","-")]:
        left.plot(range(len(counts)),counts,style,marker="o",lw=2,ms=4,color=color,label=label)
    left.set_title("Named floor area by level",loc="left",weight="bold",fontsize=14)
    left.set(xlabel="Storey",ylabel="Named floor squares",xticks=range(5),ylim=(0,7100))
    left.spines[["right","top"]].set_visible(False)
    left.grid(axis="y",alpha=.18)
    left.legend(ncol=2,loc="upper right",frameon=False,fontsize=9)
    ward_plan(right,ward)
    right.set_title(f'{len(ward["beds"])} occupied beds · {ward["area"]} room squares\nSeed {four["seed"]}, level +{ward["level"]}',loc="left",weight="bold",fontsize=14)
    right.legend(handles=[Patch(color="#386075",label="Bed head"),Patch(color="#81acb3",label="Bed foot"),
        Line2D([0],[0],marker="o",linestyle="none",color="#dc722e",label="Visitor standing position")],
        frameon=False,ncol=3,loc="lower left",bbox_to_anchor=(0,-.22),fontsize=9)
    fig.savefig(a.output,dpi=150,facecolor=fig.get_facecolor(),bbox_inches="tight")
    plt.close(fig)


if __name__ == "__main__":
    main()
