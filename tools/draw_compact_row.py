"""Draw the two compact homes visited at one horizontal coordinate on separate storeys."""
import argparse
import csv
import json
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, Rectangle


PAPER, INK, SEAM, NOMINAL = "#f7f5ed", "#253b41", "#b44935", "#50446e"
WINDOW, DOOR = "#228ca3", "#c98425"
ROOMS = {"Living": "#aac7bc", "Kitchen": "#edc39e", "Rest": "#cab9d4",
         "Bath": "#b0cddc", "Circulation": "#ded6ae", "Opening": "#dadcda", "Storage": "#d5b88c"}


def load_rows(folder, name):
    with (folder / name).open(encoding="utf-8-sig", newline="") as file:
        yield from csv.DictReader(file)


def coords(row, x, y):
    return int(row[x]), int(row[y])


def native_addresses(report):
    visit = report["visitedKitchenExtension"]
    doors = [coords(visit[tag], "x", "y") for tag in ("owningDoor", "upperOwner")]
    xy = coords(visit["position"]["point"], "x", "y")
    return doors, xy


def render(folder, destination, report=None):
    doors, xy = native_addresses(report) if report else ([(52008, -213124), (52017, -213124)], (52013, -213133))
    homes = sorted((h for h in load_rows(folder, "homes.csv")
                    if coords(h, "front_x", "front_y") in doors
                    and (not report or int(h["seed"]) == report["seed"])), key=lambda h: int(h["front_x"]))
    if len(homes) != 2 or homes[0]["max_x"] != homes[1]["min_x"]:
        raise ValueError("The native walk must select two adjoining homes.")
    ids = {h["id"] for h in homes}
    labels = {h["id"]: c for h, c in zip(homes, ("A", "B"), strict=True)}
    all_cells = [c for c in load_rows(folder, "cells.csv") if c["id"] in ids]
    all_edges = [e for e in load_rows(folder, "edges.csv") if e["id"] in ids]
    x0, front = coords(homes[0], "min_x", "front_y")
    sign = 1 if int(homes[0]["rear_y"]) > front else -1
    width = int(homes[1]["max_x"]) - x0
    depth = abs(int(homes[0]["rear_y"]) - front) + 1
    nominal = int(homes[1]["min_x"]) - x0
    local = lambda p: (p[0] - x0, sign * (p[1] - front))
    fig = plt.figure(figsize=(12.6, 8.35), facecolor=PAPER)
    fig.text(.058, .926, "One kitchen beneath the neighbor’s bedroom", weight="bold", fontsize=27, color=INK)
    fig.text(.059, .878, f"Seed {homes[0]['seed']}  ·  Metro {homes[0]['settlement']}  ·  Compact two-storey row  ·  One metre per square",
             fontsize=12, color=INK)
    for level, expected in enumerate(["Kitchen", "Rest"]):
        cells = {coords(c, "x", "y"): c for c in all_cells if int(c["level"]) == level}
        owner = cells[xy]["id"]
        if cells[xy]["kind"] != expected or coords(next(h for h in homes if h["id"] == owner), "front_x", "front_y") != doors[level]:
            raise ValueError("The sampled floor and native owner disagree.")
        ax = fig.add_axes([.056 + .47 * level, .296, .43, .456])
        ax.set_aspect("equal")
        ax.set(xlim=(-.35, width+.35), ylim=(-1.03, depth+.32))
        ax.axis("off")
        ax.set_title(["Ground floor", "First upper floor"][level], color=INK, fontsize=18, weight="bold", pad=9)
        for p, c in cells.items():
            x, y = local(p)
            ax.add_patch(Rectangle((x, y), 1, 1, facecolor=ROOMS[c["kind"]], edgecolor=PAPER, linewidth=.48))
            if c["fixture"]:
                ax.plot(x+.5, y+.5, marker="s", color="#675e52", markersize=3.8)
            if c["stair"] == "tread" or c["kind"] == "Opening":
                for off in (.25,.68):
                    ax.plot([x+.18,x+.82], [y+off,y+off], color=INK, linewidth=.8)
            if c["stair"] in ("lower","upper"):
                ax.plot(x+.5, y+.5, marker="o", markerfacecolor=PAPER, markeredgecolor=INK, markersize=5)
        edges = {}
        for e in all_edges:
            if int(e["level"]) == level:
                a, b = coords(e,"ax","ay"), coords(e,"bx","by")
                if (a,b) in edges and edges[a,b] != e["kind"]:
                    raise ValueError("Neighboring homes disagree on a shared edge.")
                edges[a,b] = e["kind"]
        for (a,b), kind in edges.items():
            ax0, ay0 = local(a)
            bx, by = local(b)
            x, y = (ax0+bx+1)/2, (ay0+by+1)/2
            dx, dy = (0.5,0) if ax0 == bx else (0,0.5)
            shared = a in cells and b in cells and cells[a]["id"] != cells[b]["id"]
            color = SEAM if shared else {"Wall": INK, "Window": WINDOW, "Door": DOOR}[kind]
            lw = 2.8 if kind != "Wall" or shared else 1.45
            ax.plot([x-dx,x+dx], [y-dy,y+dy], color=color, linewidth=lw, solid_capstyle="butt", zorder=4)
        ax.plot([nominal]*2, [0,depth], color=NOMINAL, linewidth=1.15, linestyle=(0,(3,2)), zorder=5)
        x,y = local(xy)
        ax.plot(x+.5,y+.5,marker="o",markerfacecolor=PAPER,markeredgewidth=2,
                markeredgecolor="#873a42",markersize=9,zorder=6)
        ax.plot(x+.5,y+.5,marker="o",color="#873a42",markersize=3,zorder=7)
        for h in homes:
            center = (int(h["min_x"])+int(h["max_x"]))/2-x0
            ax.text(center,-.58,"Home "+labels[h["id"]],ha="center",va="center",color=INK,fontsize=11)
        word = ("kitchen","bedroom")[level]
        fig.text(.071 + .47*level, .264, f"Marked tile belongs to Home {labels[owner]}’s {word}.",
                 color=INK, fontsize=12, weight="bold")
    handles = [Patch(facecolor=ROOMS[k], label=label) for k,label in
               [("Living","Living"),("Kitchen","Kitchen"),("Bath","Bath"),("Rest","Bedroom"),("Circulation","Hall"),("Storage","Storage")]]
    handles += [Line2D([],[],color=c,lw=3,ls=ls,label=s) for c,ls,s in [
        (INK,"-","Wall"),(WINDOW,"-","Window"),(DOOR,"-","Door"),
        (SEAM,"-","Shared wall"),(NOMINAL,"--","Nominal bay line")]]
    handles += [Line2D([],[],ls="",marker=m,markerfacecolor=c,markeredgecolor=INK,markersize=6,label=s)
                for m,c,s in [("o",PAPER,"Stair landing"),("s","#675e52","Fixture")]]
    fig.legend(handles=handles,ncols=7,loc="lower left",bbox_to_anchor=(.055,.108),
               frameon=False,handlelength=1.7,columnspacing=1.25,fontsize=10,labelcolor=INK)
    fig.text(.059,.059, f"Marked world tile ({xy[0]}, {xy[1]}). Street along the lower edge. "
             f"Doors of homes A and B at x = {homes[0]['front_x']} and {homes[1]['front_x']}.",
             fontsize=10.2,color=INK)
    fig.savefig(destination, dpi=155)
    plt.close(fig)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directory", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--native-report", type=Path)
    args = cli.parse_args()
    render(args.directory, args.output,
           json.loads(args.native_report.read_text(encoding="utf-8-sig")) if args.native_report else None)
