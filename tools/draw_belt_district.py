"""Draw the native seed 42 belt district from generator-emitted spans and addresses.

Inputs come from the housing_mix_district example's --native-map and --native
modes. Distances are unweighted four-neighbor step counts on one-metre tiles.
The destination is the nearest reachable converted sidewalk by walking distance
among other complete pairs at least 200 m away in straight-line separation.
"""

import argparse
import csv
import json
from collections import deque
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from matplotlib import patheffects
from matplotlib.colors import to_rgb
from matplotlib.lines import Line2D
from matplotlib.patches import Patch

NATIVE = (52266, -212894)
PAPER = "#f9f7f0"
INK = "#263841"
LAND = "#ede8d7"
ROAD = "#acd0d4"
PAVEMENT = "#c6e0df"
LOW = "#027369"
LARGE = "#ad4f21"
ROUTE = "#703186"
NATIVE_ROUTE = "#a04b14"
HEIGHTS = ("#c6c8bf", "#9da9a3", "#758882", "#485c60")
TERRAIN = {
    "Grass": LAND, "Field": "#e3d8bd", "Forest": "#c4cfb7", "Sand": "#e7dabf",
    "Rock": "#aba69b", "Water": "#7eabb6", "Road": "#d2d3ca", "Bridge": "#d2d3ca",
    "Pavement": "#dfdfd8", "Floor": "#bfc0b6",
}


def rgb(color):
    return (np.array(to_rgb(color)) * 255).round().astype(np.uint8)


def read_addresses(path):
    with path.open(encoding="utf-8-sig", newline="") as source:
        rows = [r for r in csv.DictReader(source) if r["seed"] == "42"]
    bounds = tuple(int(rows[0][name]) for name in ("min_x", "min_y", "max_x_exclusive", "max_y_exclusive"))
    if bounds != (NATIVE[0]-500, NATIVE[1]-500, NATIVE[0]+500, NATIVE[1]+500):
        raise ValueError("Use the --native address census for seed 42")
    changed = {(int(r["door_x"]), int(r["door_y"])): r for r in rows if r["pair_settlement"]}
    return rows, changed, bounds


def read_projection(path, bounds):
    x0, y0, x1, y1 = bounds
    shape = (y1-y0, x1-x0)
    surfaces = np.empty(shape, dtype=np.uint8)
    levels = np.zeros(shape, dtype=np.uint8)
    public = np.zeros(shape, dtype=bool)
    footprints = set()
    terrain_ids = {name: i for i, name in enumerate(TERRAIN)}
    offset = 0
    with path.open(encoding="utf-8-sig", newline="") as source:
        for row in csv.DictReader(source):
            y, left, right = int(row["y"])-y0, int(row["x_min"])-x0, int(row["x_max_exclusive"])-x0
            if offset != y*shape[1] + left or not 0 <= left < right <= shape[1]:
                raise ValueError("Terrain spans must cover every cell exactly once in row order")
            offset += right - left
            terrain = row["terrain"]
            surfaces[y, left:right] = terrain_ids[terrain]
            public[y, left:right] = row["walkable"] == "true" and terrain in ("Pavement", "Road", "Bridge")
            if row["storeys"]:
                levels[y, left:right] = int(row["storeys"])
                footprints.add((int(row["building_door_x"]), int(row["building_door_y"])))
    if offset != surfaces.size:
        raise ValueError("Incomplete projected square")
    return surfaces, levels, public, footprints


def sidewalk(row):
    return int(row["sidewalk_x"]), int(row["sidewalk_y"])


def trace_network(public, bounds, changed):
    """BFS with a blocked one-tile border to prevent row wrapping."""
    x0, y0, _, _ = bounds
    source = sidewalk(changed[NATIVE])
    width = public.shape[1] + 2
    walk = np.pad(public, 1).ravel().tobytes()
    parent_step = bytearray(len(walk))
    steps = (-width, -1, 1, width)

    def index(p):
        return (p[1]-y0+1)*width + p[0]-x0+1

    def position(i):
        return i % width + x0-1, i // width + y0-1

    start = index(source)
    assert walk[start]
    parent_step[start] = 5
    queue = deque([start])
    while queue:
        here = queue.popleft()
        for direction, step in enumerate(steps, 1):
            nxt = here + step
            if walk[nxt] and not parent_step[nxt]:
                parent_step[nxt] = direction
                queue.append(nxt)

    def path(destination):
        i = index(destination)
        if not parent_step[i]:
            raise ValueError(f"Sidewalk {destination} is disconnected")
        result = []
        while i != start:
            result.append(position(i))
            i -= steps[parent_step[i]-1]
        return [source, *reversed(result)]

    candidates = []
    for door, row in changed.items():
        dest = sidewalk(row)
        route = path(dest)
        other_block = (row["block_x"], row["block_y"]) != (changed[NATIVE]["block_x"], changed[NATIVE]["block_y"])
        separation_squared = sum((a-b)**2 for a, b in zip(source, dest))
        if other_block and row["both_addresses_inside"] == "true" and separation_squared >= 200**2:
            candidates.append((len(route)-1, door, route))
    distance, destination, route = min(candidates)
    assert distance >= 200 and all(public[y-y0,x-x0] for x,y in route)
    component = np.frombuffer(parent_step, dtype=np.uint8).reshape(public.shape[0]+2, width)[1:-1,1:-1] > 0
    return destination, route, component


def render(projection_path, address_path, output, captured_trace=None):
    rows, changed, bounds = read_addresses(address_path)
    surfaces, levels, public, footprints = read_projection(projection_path, bounds)
    end_door, route, component = trace_network(public, bounds, changed)
    native = changed[NATIVE]
    companion = int(native["other_door_x"]), int(native["other_door_y"])
    assert companion in changed
    x0,y0,x1,y1 = bounds
    walked = []
    if captured_trace:
        report = json.loads(captured_trace.read_text(encoding="utf-8-sig"))
        walked = [(p["x"], p["y"]) for p in report["exactPlayerTrace"]]
        if (len(walked) != len(route) or walked[0] != route[0] or walked[-1] != route[-1]
                or any(abs(a-c) + abs(b-d) != 1 for (a,b),(c,d) in zip(walked, walked[1:]))
                or any(not (x0 <= x < x1 and y0 <= y < y1 and public[y-y0,x-x0]) for x,y in walked)):
            raise ValueError("Native walk does not match the measured length, endpoints and public surfaces")
    palette = np.array([rgb(c) for c in TERRAIN.values()])
    raster = palette[surfaces]
    raster[component] = rgb(ROAD)
    raster[component & (surfaces == list(TERRAIN).index("Pavement"))] = rgb(PAVEMENT)
    for mask, color in zip((levels==1, levels==2, (levels>=3)&(levels<=5), levels>=6), HEIGHTS):
        raster[mask] = rgb(color)

    def local(p):
        return p[0]-x0+0.5, p[1]-y0+0.5

    def add_map(ax):
        ax.imshow(raster, extent=(0,1000,1000,0), interpolation="nearest", origin="upper")
        for s in ax.spines.values():
            s.set_color("#7f8f8c")
            s.set_linewidth(0.7)
        ax.tick_params(labelsize=8, colors="#536369", length=3)

    def door_marker(ax, door, size):
        small = int(changed[door]["units_after"]) <= 2
        x, y = local(door)
        ax.scatter(x,y,marker="o" if small else "s",s=size, facecolor=LOW if small else LARGE,
                   edgecolors="#ffffff",linewidths=0.8,zorder=5)

    def tag(ax, letter, p, offset):
        ax.annotate(letter, local(p), xytext=offset, textcoords="offset points", ha="center", va="center",
                    color="white", fontsize=9, weight="bold", clip_on=False,
                    bbox=dict(boxstyle="round,pad=0.21", facecolor=ROUTE, edgecolor="white", linewidth=0.7),
                    arrowprops=dict(arrowstyle="-", color=ROUTE, lw=1, shrinkA=0, shrinkB=1), zorder=6)

    plt.rcParams.update({"font.family":"DejaVu Sans", "text.color":INK, "axes.labelcolor":INK})
    fig = plt.figure(figsize=(12.3,8.5),facecolor=PAPER)
    fig.text(0.06,0.954,f"{len(changed)} changed doors in one square kilometre",fontsize=22,weight="bold")
    fig.text(0.06,0.911,"Metro 156  ·  Seed 42  ·  Generator v24  ·  Window centred on the playable duplex",fontsize=11)
    ax = fig.add_axes([0.065,0.095,0.544,0.787])
    add_map(ax)
    rx,ry = zip(*(local(p) for p in route))
    ax.plot(rx,ry,color=ROUTE,lw=1.65,zorder=4,solid_capstyle="round",
            path_effects=[patheffects.withStroke(linewidth=3.4,foreground="white")])
    if walked:
        wx, wy = zip(*(local(p) for p in walked))
        ax.plot(wx, wy, color=NATIVE_ROUTE, lw=1.75, zorder=4, linestyle="--",
                path_effects=[patheffects.withStroke(linewidth=3.2,foreground="white")])
    for door in changed:
        door_marker(ax,door,30)
    tag(ax,"A",route[0],(-13,17))
    tag(ax,"B",route[-1],(-12,-17))
    ax.set_xticks(range(0,1001,250))
    ax.set_yticks(range(0,1001,250))
    ax.set_xlabel("Local x (m)")
    ax.set_ylabel("Local y (m)")

    right = 0.65
    fig.text(right,0.846,"A   The captured frontage",fontsize=14,weight="bold")
    inset = fig.add_axes([right,0.648,0.312,0.169])
    add_map(inset)
    ax0,ay0 = local(NATIVE)
    inset.set_xlim(ax0-30,ax0+44)
    inset.set_ylim(ay0+13,ay0-21)
    inset.set_xticks([])
    inset.set_yticks([])
    for door in (NATIVE, companion):
        x,y = local(door)
        inset.text(x,y-8,changed[door]["units_after"],ha="center",va="center",weight="bold",color="white",fontsize=12,
                   path_effects=[patheffects.withStroke(linewidth=2,foreground="#445456")])
        door_marker(inset,door,49)
    inset.plot([ax0-26, ax0-16],[ay0+8,ay0+8],linewidth=2,color=INK)
    inset.text(ax0-21,ay0+6,"10 m",ha="center",va="bottom",fontsize=7)
    fig.text(right,0.614,f"Duplex {native['units_before']} → {native['units_after']} homes  ·  Apartment {native['other_before']} → {native['other_after']} homes",fontsize=10)
    fig.text(right,0.590,f"The two buildings retain {int(native['units_after']) + int(native['other_after'])} homes between them.",fontsize=10)

    distance = len(route)-1
    fig.text(right,0.528,f"A → B   {distance:,} m on public streets",fontsize=14,weight="bold")
    fig.text(right,0.491,"Two shortest paths connect the marked" if walked else "Shortest four-direction walk between the marked",fontsize=10)
    fig.text(right,0.468,f"sidewalks, confined to this square. All {len(changed)} changed",fontsize=10)
    fig.text(right,0.445,"doors reach the same street component.",fontsize=10)
    fig.text(right,0.386,"Map key",fontsize=12,weight="bold")
    handles = [
        Line2D([],[],marker="o",lw=0,color=LOW,label="1–2 homes after conversion"),
        Line2D([],[],marker="s",lw=0,color=LARGE,label="10–19 homes after conversion"),
        Line2D([],[],color=ROUTE,lw=2,label="Surveyed shortest path"),
        Patch(facecolor=ROAD,label="Connected road surface"),
        Patch(facecolor=PAVEMENT,label="Connected pavement"),
    ]
    if walked:
        handles.insert(3, Line2D([],[],color=NATIVE_ROUTE,lw=2,ls="--",label="Recorded Bevy walk"))
    fig.legend(handles=handles,loc="upper left",bbox_to_anchor=(right-0.005,0.374),frameon=False,
               fontsize=9, borderaxespad=0, handlelength=1.7, labelspacing=0.24)
    fig.text(right,0.208,"Building footprints by storey count",fontsize=10,weight="bold")
    fig.legend(handles=[Patch(facecolor=c,label=t) for c,t in zip(HEIGHTS,["1","2","3–5","6+"])],
               loc="upper left",bbox_to_anchor=(right-0.005,0.195),frameon=False,fontsize=9,
               ncols=4,handlelength=1.25,columnspacing=1.2,borderaxespad=0)

    units = sum(int(r["units_after"]) for r in rows)
    fig.text(right,0.134,f"{units:,} homes in both v23 and v24",fontsize=11,weight="bold")
    fig.text(right,0.103,f"{len(rows):,} front doors inside the boundary",fontsize=9.5)
    fig.text(right,0.080,f"{len(footprints):,} building footprints intersect the map.",fontsize=9.5)
    fig.text(0.065,0.019,f"Upper-left world coordinate ({x0:,}, {y0:,}) m. Tile resolution 1 m. All shapes and street surfaces come from the playable generator.",fontsize=8.5)
    fig.savefig(output,dpi=165,facecolor=PAPER)
    plt.close(fig)
    print(f"Shortest eligible route: {route[0]} to {route[-1]}, {distance} metres.")
    print(f"Native door {NATIVE}; endpoint door {end_door}; {component.sum()} in-window connected street tiles; {len(footprints)} intersecting footprints.")
    return route


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("terrain_spans",type=Path)
    cli.add_argument("native_addresses",type=Path)
    cli.add_argument("output",type=Path)
    cli.add_argument("--route",type=Path, help="Write the measured route as one world coordinate per step")
    cli.add_argument("--native-trace",type=Path, help="Also draw the player trace of the native district walkthrough")
    args = cli.parse_args()
    measured = render(args.terrain_spans, args.native_addresses, args.output, args.native_trace)
    if args.route:
        with args.route.open("w", newline="", encoding="utf-8") as destination:
            writer = csv.writer(destination)
            writer.writerow(("metres_from_start", "x", "y"))
            writer.writerows((metres, x, y) for metres, (x, y) in enumerate(measured))
