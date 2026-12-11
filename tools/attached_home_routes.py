"""Measure connected indoor space using packed walls, openable doors and supported stairs.

The graph models ordinary cardinal walking wholly within the labeled two-storey
building. All ordinary swing doors are considered openable. Furniture, locks and
dynamic occupants are omitted. This is a structural model, not a navigation mesh.
"""
import argparse
from collections import Counter, defaultdict
from dataclasses import dataclass, field
import json
from pathlib import Path

from building_inventory import coverage_bounds, row_mask
from fringe_door_inventory import DIRECTIONS, load_tile_properties, selected_stacks, swing_kind
from housing_access_inventory import domestic_programs
from mixed_use_inventory import STAIRS, address_rooms, legacy_resolver, offset


def extent(rooms):
    grade = row_mask(rect for room in rooms if room.level == 0 for rect in room.rectangles)
    x0, y0, x1, y1 = coverage_bounds({0: grade})
    return tuple(sorted((x1-x0, y1-y0)))


def wall_flags(axis):
    return {b"WallNW", b"WallNWTrans", b"Wall"+axis, b"Wall"+axis+b"Trans",
            b"Window"+axis, b"window"+axis, b"Hoppable"+axis, b"TallHoppable"+axis, b"collide"+axis}


@dataclass
class Edges:
    wall: set = field(default_factory=set)
    door: set = field(default_factory=set)
    supported: set = field(default_factory=set)
    treads: dict = field(default_factory=dict)


def read_edges(install, map_root, owners):
    want = set(owners)
    for at in owners:
        want.update((offset(at, 1, 0), offset(at, 0, 1)))
    props = load_tile_properties(install / "media/tile_definitions")
    info = Counter(requested_stacks=len(want))
    stacks = list(selected_stacks(map_root, want, info))
    names = {name for _, tiles in stacks for name in tiles}
    remap = legacy_resolver(install/"projectzomboid.jar", str(install/"jre64/bin/java.exe"), "javac")(names)
    axes = {name: swing_kind(name, props) for name in props}
    barriers = {axis: wall_flags(axis[-1:]) for axis in DIRECTIONS}
    stair_flags = {key for flight in STAIRS.values() for key in flight}
    edges = Edges()
    for at, tiles in stacks:
        tiles = [remap.get(n, n) for n in tiles]
        info["unresolved_nonempty_refs"] += sum(bool(n) and n not in props for n in tiles)
        flags = set().union(*(props.get(n, {}) for n in tiles))
        if b"solidfloor" in flags:
            edges.supported.add(at)
        if flags & stair_flags:
            edges.treads[at] = flags & stair_flags
        for axis, (dx, dy) in DIRECTIONS.items():
            edge = tuple(sorted((at, offset(at, dx, dy))))
            if any(axes.get(n) == axis for n in tiles):
                edges.door.add(edge)
            elif flags & barriers[axis]:
                edges.wall.add(edge)
    return edges, info


def stair_links(cells, tiles):
    links = {}
    for p in cells:
        if p[2] != 0 or p not in tiles.treads:
            continue
        for (dx, dy), (bot, mid, top) in STAIRS.items():
            if top not in tiles.treads[p]:
                continue
            m, b = offset(p, -dx, -dy), offset(p, -2*dx, -2*dy)
            lower, upper = offset(p, -3*dx, -3*dy), offset(p, dx, dy, 1)
            if ({lower, upper, p, m, b} <= cells and {lower, upper} <= tiles.supported
                    and mid in tiles.treads.get(m, ()) and bot in tiles.treads.get(b, ())):
                links[lower] = upper
                links[upper] = lower
    return links


def components(nodes, blocked, links):
    unseen = set(nodes)
    parts = []
    while unseen:
        stack = [unseen.pop()]
        group = set(stack)
        while stack:
            p = stack.pop()
            neighbors = [offset(p, dx, dy) for dx, dy in ((0,1),(1,0),(0,-1),(-1,0))]
            if p in links:
                neighbors.append(links[p])
            for q in neighbors:
                if q in unseen and tuple(sorted((p, q))) not in blocked:
                    unseen.remove(q)
                    group.add(q)
                    stack.append(q)
        parts.append(group)
    return parts


def inspect(cells, edges):
    links = stair_links(cells, edges)
    entries = []
    observed = set()
    for at in cells:
        for dx, dy in ((1,0),(-1,0),(0,1),(0,-1)):
            near = offset(at, dx, dy)
            edge = tuple(sorted((at, near)))
            if edge in edges.door:
                observed.add(edge)
                if at[2] == 0 and near not in cells:
                    entries.append(at)
    walk = {p for p in cells if p in edges.supported or p in edges.treads}
    variants = {
        "all_labeled_open": components(cells, edges.wall, links),
        "supported_open": components(walk, edges.wall, links),
        "supported_closed": components(walk, edges.wall | observed, links),
    }
    return variants, entries, links


def record(stats, cells, room_at, labels, variants, entries, links):
    def count(name, val):
        stats[name][str(val)] += 1
    count("ordinary_grade_doors_per_record", len(entries))
    count("supported_grade_flights_per_record", len(links)//2)
    for name, parts in variants.items():
        reached = [c for c in parts if any(p in c for p in entries)]
        count(name+"_components_with_entry", len(reached))
        count(name+"_all_components", len(parts))
    rooms = variants["supported_open"]
    households = [c for c in rooms if any(p in c for p in entries)]
    xy = list(zip(*cells))
    axis = int(max(xy[1])-min(xy[1]) > max(xy[0])-min(xy[0]))
    start = min(p[axis] for p in cells if p[2] == 0)
    length = 1 + max(p[axis] for p in cells if p[2] == 0) - start
    spans = []
    upper_spans = []
    area_order = []
    profiles = []
    for group in households:
        ids = {room_at[p] for p in group}
        functions = Counter(labels[r] for r in ids)
        floors = Counter(p[2] for p in group)
        upstairs_beds = {room_at[p] for p in group if p[2] == 1 and labels[room_at[p]] in {"bedroom","kidsbedroom"}}
        nentries = sum(p in group for p in entries)
        stairs = sum(p[2] == 0 and p in group for p in links)
        signature = (nentries, stairs, functions["kitchen"], len(upstairs_beds))
        profiles.append(signature)
        count("entry_component_doors_stairs_kitchens_upstairs_bedrooms", "/".join(map(str, signature)))
        count("entry_component_grade_supported_tiles", floors[0])
        count("entry_component_upper_supported_tiles", floors[1])
        count("entry_component_bathrooms_both_storeys", functions["bathroom"])
        entry_labels = sorted(labels[room_at[p]] for p in entries if p in group)
        count("entry_component_grade_door_room_labels", "/".join(entry_labels))
        count("entry_component_supported_room_ids", len(ids))
        lower = [p[axis] for p in group if p[2] == 0]
        lo, hi = min(lower), max(lower)
        spans.append((lo,hi))
        upper = [p[axis] for p in group if p[2] == 1]
        if upper:
            upper_spans.append((min(upper), max(upper)))
        area_order.append((lo,hi,floors[0],floors[1]))
    spans.sort()
    overlaps = [max(0,a[1]-b[0]+1) for a,b in zip(spans,spans[1:])]
    count("max_grade_long_axis_overlap_adjacent_entry_components_tiles",max(overlaps, default=0))
    for level, intervals in (("grade", spans), ("upper", upper_spans)):
        crossing = sum(6*(lo-start)//length != 6*(hi-start)//length for lo,hi in intervals)
        count("entry_components_crossing_equal_sixth_at_"+level, crossing)
    ordered = tuple((a,b) for _,_,a,b in sorted(area_order))
    pattern = min(ordered,ordered[::-1])
    count("grade_upper_area_pairs_along_full_frontage", ",".join(f"{a}/{b}" for a,b in pattern))
    count("all_six_components_have_two_doors_one_stair_one_kitchen_upper_bedroom",
          int(len(households)==6 and all(s[:3]==(2,1,1) and s[3]>=1 for s in profiles)))


def runtime_edges(path, cells, tiles, room_at, labels):
    """Check structural edges on a native instance using actual cardinal adjacent squares."""
    rows = {}
    for line in path.read_text(encoding="utf-8",errors="replace").splitlines():
        if "ROW25 TILE\t" in line:
            x,y,z,label,floor,free,stair,west,north = line.split("ROW25 TILE\t",1)[1].split("\t")
            rows[int(x),int(y),int(z)] = label, floor, stair, west, north
    matches = [a for a, points in cells.items() if all(p in rows for p in points)]
    if len(matches) != 1:
        raise ValueError(f"Expected one completely observed building, found {len(matches)}")
    (address,) = matches
    points = cells[address]
    counts = Counter()
    differences = Counter()
    native_wall = set()
    native_door = set()
    actual_inside = {p for p in points if rows[p][0] != "outside"}
    for p in sorted(actual_inside):
        for i,(dx,dy) in enumerate(((-1,0),(0,-1))):
            q = offset(p,dx,dy)
            if q not in actual_inside:
                continue
            wall, window, blocked, door, fence = map(int,rows[p][3+i])
            edge = tuple(sorted((p,q)))
            barrier = bool(wall or window or fence) and not door
            if barrier:
                native_wall.add(edge)
            if door:
                native_door.add(edge)
            counts["cardinal_edges"] += 1
            counts["matching_structural_barrier"] += (edge in tiles.wall)==barrier
            counts["matching_ordinary_door"] += (edge in tiles.door)==bool(door)
            if barrier != (edge in tiles.wall):
                differences[f"packed={int(edge in tiles.wall)}, native={wall}{window}{blocked}{door}{fence}"] += 1
    supported = {p for p in actual_inside if rows[p][1]=="1" or rows[p][2]=="1"}
    links = stair_links(points,tiles)
    confirmed = {}
    for p,q in links.items():
        if p[2] != 0 or p not in supported or q not in supported:
            continue
        dx, dy = (q[0]-p[0])//4, (q[1]-p[1])//4
        if all(rows[offset(p,dx*step,dy*step)][2]=="1" for step in (1,2,3)):
            confirmed[p], confirmed[q] = q,p
    parts = components(supported,native_wall,confirmed)
    return {"packed_labeled_tiles":len(points),"runtime_indoor_tiles":len(actual_inside),
            "matching_runtime_room_labels":sum(rows[p][0]==labels[room_at[p]] for p in points),
            "runtime_supported_or_stair_tiles":len(supported),"edges":counts,"edge_differences":differences,
            "packed_flights_with_three_native_treads_and_both_supported_endpoints":len(confirmed)//2,
            "components_on_runtime_edges_and_support_with_packed_stair_links":len(parts),
            "ordinary_interior_doors":len(native_door),
            "flags":"isWallTo, isWindowTo, isBlockedTo, ordinary IsoDoor, isHoppableTo; crossing allows ordinary doors and ignores furniture."}


def audit(install, native):
    root = install / "media/maps/Muldraugh, KY"
    programs, _, _, _ = domestic_programs(root)
    cohort = {a:v for a,v in programs.items() if v[1]==6 and extent(v[0]) in ((10,36),(11,42))}
    owners, labels = address_rooms(cohort)
    if any(len(records)!=1 for records in owners.values()):
        raise ValueError("Overlapping indoor room assignments")
    room_at = {p:next(iter(records)) for p,records in owners.items()}
    buildings = defaultdict(set)
    for p,(address,_) in room_at.items():
        buildings[address].add(p)
    edges, coverage = read_edges(install,root,owners)
    stats = defaultdict(lambda:defaultdict(Counter))
    for address,cells in buildings.items():
        size = "x".join(map(str,extent(cohort[address][0])))
        record(stats[size],cells,room_at,labels,*inspect(cells,edges))
    result = {"buildings":len(buildings),"coverage":coverage,"by_short_and_long_grade_extent":stats,
              "assumptions":"Indoor cardinal graph on named room tiles, limited to ground and first upper. Survey permits all ordinary swing doors. Six verified directional stair flights connect supported approaches and landings. Walls, windows and hoppables block axial edges. Closed model seals ordinary doorways. All-labeled variant also admits unsupported indoor tiles. Dynamic objects, furniture, locks, crawling/climbing, exterior detours and occupancy are outside this model."}
    if native:
        result["runtime_cross_check"] = runtime_edges(native,buildings,edges,room_at,labels)
    return result


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("installation", type=Path)
    cli.add_argument("--native-log", type=Path)
    args = cli.parse_args()
    print(json.dumps(audit(args.installation.resolve(), args.native_log), indent=2))
