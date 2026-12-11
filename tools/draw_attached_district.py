"""Draw the actual generated housing and tabulate exact row geometry and stock counts."""
import argparse
from collections import Counter, defaultdict
import csv
import json
from pathlib import Path
from statistics import median

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.collections import LineCollection
from matplotlib.colors import ListedColormap
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle
from PIL import Image

PAPER = "#faf8f1"
INK = "#25383e"
ATTACHED = "#a44922"
STEPPED = "#005c63"


def read(folder, name):
    with (folder / name).open(encoding="utf-8-sig", newline="") as source:
        return list(csv.DictReader(source))


def key(row):
    return tuple(int(row[name]) for name in ("seed", "settlement", "block_x", "block_y"))


def quant(values):
    return {"min": min(values), "median": median(values), "max": max(values)}


def aggregate(windows, rows, bays):
    groups = defaultdict(list)
    shells = defaultdict(lambda: (set(), set(), set()))
    for b in bays:
        groups[key(b)].append(b)
        shell = shells[b["shell_id"]]
        shell[0].add(b["grade_layout"])
        shell[1].add(b["upper_layout"])
        shell[2].add((b["grade_layout"], b["upper_layout"]))
    assert len(rows) == len(groups)
    stepped = {k for k, group in groups.items() if any(b["grade_jog"]=="true" for b in group)}
    assert all((b["grade_jog"] == b["upper_jog"]) for b in bays)
    grid = [w for w in windows if w["seed"]=="42" and w["window"].startswith("metro_")]
    sums = {m: sum(int(w[m]) for w in grid) for m in (
        "old_addresses","new_addresses","old_units","new_units","new_attached","boundary_delta","old_5_9","new_5_9")}
    assert len(grid)==9
    pairs = Counter((b["grade_mirrors_previous"], b["upper_mirrors_previous"]) for b in bays if int(b["index"])>0)
    counts = Counter(int(r["bays"]) for r in rows)
    report = {
        "selection":"Nine adjacent 1 km squares around the v24 seed 42 native capture, the other three fixed v24 windows, lowest-ID seed 42 Town and lowest-ID seed 42 Village. Single-square denominators use authoritative street doors. The old and new unit counts reconcile through every incoming bay and outgoing donor. The western seed 42 window overlaps the grid.",
        "geometry_population":"Every complete row with an old donor door or new bay door in any window, deduplicated by seed, settlement and block. Includes members outside boundaries. Survey verifies every street approach and all sidewalk segments between adjoining homes.",
        "floor_measure":"One-metre cells. Gross footprint includes walls and doors. A normalized shell uses the grade floor cell mask. Each partition identity uses the exact room type, wall, door and opening mask, canonical over translation and all eight square symmetries. The adjacent mirror test reflects the actual plan across its party-wall seam. No building age is assigned or estimated.",
        "seed42_nine_contiguous_km2":sums,
        "windows": windows,
        "unique_rows":len(rows),"bays":len(bays),"stepped_rows":len(stepped),
        "stepped_bays":sum(b["grade_jog"]=="true" for b in bays),
        "bays_per_row":dict(sorted(counts.items())),
        "sidewalk_span_m":quant([int(r["sidewalk_m"]) for r in rows]),
        "grade_footprint_m2_per_unit":quant([int(b["grade_tiles"]) for b in bays]),
        "gross_both_floors_m2_per_unit":quant([int(b["grade_tiles"])+int(b["upper_tiles"]) for b in bays]),
        "both_floors_room_cells_excluding_walls_doors_openings":quant([int(b["grade_room_tiles"])+int(b["upper_room_tiles"]) for b in bays]),
        "rows_with_medium_apartment_donors":sum(int(r["donor_5_9_units"])>0 for r in rows),
        "total_medium_apartment_donor_units":sum(int(r["donor_5_9_units"]) for r in rows),
        "unique_shells": len(shells),"shells_with_multiple_grade_layouts":sum(len(g)>1 for g,_,_ in shells.values()),
        "shells_with_multiple_upper_layouts":sum(len(u)>1 for _,u,_ in shells.values()),
        "grade_layouts":len({b["grade_layout"] for b in bays}),"upper_layouts":len({b["upper_layout"] for b in bays}),
        "by_grade_shell":{s:{"grade_partitions":len(g),"upper_partitions":len(u),"paired_partitions":len(p)} for s,(g,u,p) in shells.items()},
        "adjacent_mirrored_on_grade_and_upper":{f"{g}/{u}":n for (g,u),n in sorted(pairs.items())}
    }
    return groups, stepped, grid, report


def draw(folder, groups, stepped, grid, output):
    detail = next(w for w in grid if w["window"]=="metro_0_0")
    min_x, min_y = int(detail["min_x"]), int(detail["min_y"])
    grid_x,grid_y=min_x-1000,min_y-1000
    fig = plt.figure(figsize=(13,7.4),facecolor=PAPER)
    fig.text(.055,.944,"Attached housing across nine adjoining square kilometres",fontsize=22,weight="bold",color=INK)
    fig.text(.055,.892,"Seed 42   ·   Metropolitan belt   ·   Generator v25   ·   One metre per tile",fontsize=11,color=INK)
    grid_ax=fig.add_axes([.055,.194,.415,.635],facecolor="#f1efe6")
    detail_ax=fig.add_axes([.544,.194,.415,.635])
    for w in grid:
        x,y=int(w["min_x"])-grid_x,int(w["min_y"])-grid_y
        ratio=int(w["new_attached"])/int(w["new_units"])
        color=plt.get_cmap("YlOrBr")(0.05+ratio*1.2)
        grid_ax.add_patch(Rectangle((x,y),1000,1000,edgecolor="#abafa8",facecolor=color,lw=.8))
        grid_ax.text(x+37,y+90,f"{100*ratio:.1f}%",weight="bold",fontsize=9.5,color=INK,
                     bbox={"facecolor":PAPER,"alpha":.88,"linewidth":0,"pad":1.4},zorder=6)
    palette=["#eeebdd","#a4cbd0","#aebbbd","#dfdfd1","#87938f",ATTACHED]
    with Image.open(folder/"metro_0_0.pgm") as raster:
        detail_ax.imshow(raster,origin="upper",extent=(0,1000,1000,0),
                         cmap=ListedColormap(palette),vmin=-.5,vmax=5.5,interpolation="nearest")
    lines, colors = [], []
    for k, group in groups.items():
        if k[0]!=42:continue
        left=min(int(b["min_x"]) for b in group); right=max(int(b["max_x"]) for b in group)
        y=int(group[0]["door_y"])
        if right<=grid_x or left>=grid_x+3000 or not grid_y<=y<grid_y+3000:continue
        lines.append([(left-grid_x,y-grid_y),(right-grid_x,y-grid_y)])
        colors.append(STEPPED if k in stepped else ATTACHED)
        if k in stepped:
            affected=[b for b in group if b["grade_jog"]=="true"]
            px=sum(int(b["door_x"]) for b in affected)/len(affected)-min_x
            py=y-min_y
            if 0<=px<1000 and 0<=py<1000:
                detail_ax.scatter(px,py,s=46,facecolors="none",edgecolors=STEPPED,linewidths=1.4,zorder=4)
    grid_ax.add_collection(LineCollection(lines,colors=colors,linewidths=1.55))
    grid_ax.add_patch(Rectangle((1000,1000),1000,1000,fill=False,edgecolor=INK,lw=1.9,zorder=5))
    for ax,n,title in [(grid_ax,3000,"Housing share and generated frontages"),(detail_ax,1000,"The central square at street scale")]:
        ax.set(xlim=(0,n),ylim=(n,0),aspect="equal")
        ax.set_title(title,loc="left",color=INK,weight="bold",fontsize=13,pad=11)
        ax.set_xticks([0,n//2,n]);ax.set_yticks([0,n//2,n])
        ax.set_xlabel("Local x (m)",color=INK);ax.set_ylabel("Local y (m)",color=INK)
        ax.tick_params(colors=INK,labelsize=9)
        for spine in ax.spines.values():spine.set_color("#8e9c9c")
    fig.legend(handles=[
        Line2D([],[],color=ATTACHED,lw=2.5,label="Straight party walls"),
        Line2D([],[],color=STEPPED,lw=2.5,label="Row with stepped wall")],
        loc="lower left",bbox_to_anchor=(.050,.087),ncols=2,frameon=False,fontsize=9.2)
    fig.legend(handles=[Patch(facecolor=ATTACHED,label="Attached home"),Patch(facecolor="#87938f",label="Other building"),
                       Line2D([],[],lw=0,marker="o",markeredgecolor=STEPPED,markerfacecolor="none",label="Stepped wall")],
        loc="lower left",bbox_to_anchor=(.532,.087),ncols=3,frameon=False,fontsize=9.2,columnspacing=1.2)
    fig.text(.055,.045,"Percentages count attached dwellings among all homes in each square.",fontsize=9.3,color=INK)
    fig.text(.544,.045,f"{int(detail['new_attached']):,} attached homes among {int(detail['new_units']):,} dwellings.",fontsize=9.3,color=INK)
    fig.savefig(output,dpi=160,facecolor=PAPER)
    plt.close(fig)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("folder",type=Path)
    cli.add_argument("output",type=Path)
    cli.add_argument("--report",type=Path)
    args=cli.parse_args()
    windows,rows,bays=(read(args.folder,n) for n in ("windows.csv","rows.csv","bays.csv"))
    groups,stepped,grid,report=aggregate(windows,rows,bays)
    draw(args.folder,groups,stepped,grid,args.output)
    if args.report:
        args.report.write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
