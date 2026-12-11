"""Compare generated compact terraces using the same private-route distances as the installed study."""
import argparse
from collections import Counter, defaultdict
import csv
from dataclasses import dataclass, field
import json
from pathlib import Path

from compact_home_circulation import distances


@dataclass
class Boundaries:
    wall: set = field(default_factory=set)
    door: set = field(default_factory=set)


def rooms_by_access(points, kinds, blocked):
    remaining = set(points)
    while remaining:
        p = remaining.pop()
        label = kinds[p]
        cells = {p}
        todo = [p]
        while todo:
            x,y,z = todo.pop()
            for q in ((x-1,y,z),(x+1,y,z),(x,y-1,z),(x,y+1,z)):
                if q in remaining and kinds[q] == label and tuple(sorted(((x,y,z),q))) not in blocked:
                    remaining.remove(q)
                    cells.add(q)
                    todo.append(q)
        yield label, cells


def signature(home, cells, edges, mirrored):
    width = home["max_x"] - home["min_x"]
    facing = 1 if home["rear_y"] > home["front_y"] else -1
    def xy(x,y):
        u = x - home["min_x"]
        return (width-1-u if mirrored else u, (y-home["front_y"])*facing)
    mask = tuple(sorted((*xy(x,y),kind) for (x,y,_),kind in cells.items()))
    barriers = tuple(sorted((*sorted((xy(a[0],a[1]),xy(b[0],b[1]))),kind)
                            for (a,b),kind in edges.items()))
    return mask, barriers


def survey(folder):
    with (folder/"homes.csv").open() as f:
        homes = {int(r["id"]): {k:int(v) for k,v in r.items()} for r in csv.DictReader(f)}
    floors, fixtures, edge_types = defaultdict(dict), defaultdict(set), defaultdict(dict)
    with (folder/"cells.csv").open() as f:
        for r in csv.DictReader(f):
            i,z,x,y = (int(r[k]) for k in ("id","level","x","y"))
            p = (x,y,z)
            floors[i,z][p] = r["kind"]
            if r["fixture"]:
                fixtures[i,z].add(p)
    with (folder/"edges.csv").open() as f:
        for r in csv.DictReader(f):
            i,z,x,y,u,v = (int(r[k]) for k in ("id","level","ax","ay","bx","by"))
            edge_types[i,z][((x,y,z),(u,v,z))] = r["kind"]
    families = defaultdict(lambda: defaultdict(Counter))
    shapes = [set(),set()]
    part_counts = [set(),set()]
    last = None
    pairs = Counter()
    failures = []
    for i,h in homes.items():
        row = tuple(h[k] for k in ("seed","settlement","block_x","block_y"))
        wide = h["max_x"] - h["min_x"] == 7
        stats = families["7x11" if wide else "6x10"]
        stats["households"][1] += 1
        signatures = []
        mirrored_signatures = []
        for z in (0,1):
            kinds = floors[i,z]
            edges = edge_types[i,z]
            bound = Boundaries({e for e,k in edges.items() if k != "Door"}, {e for e,k in edges.items() if k == "Door"})
            supported = {p for p,k in kinds.items() if k not in ("Opening","Wall")}
            label = "grade" if z == 0 else "upper"
            stats[label+"_supported"][len(supported)] += 1
            stats[label+"_fixtures"][len(fixtures[i,z])] += 1
            stats[label+"_v25_gross"][h["old_"+label+"_cells"]] += 1
            stats[label+"_v26_gross"][len(kinds)] += 1
            stats[label+"_borrowed_cells"][sum(p[0]<h["min_x"] or p[0]>=h["max_x"] for p in supported)] += 1
            sig = signature(h,kinds,edges,False)
            mir = signature(h,kinds,edges,True)
            signatures.append(sig)
            mirrored_signatures.append(mir)
            part_counts[z].add(min(sig,mir))
            shapes[z].add(min(tuple((x,y) for x,y,_ in s[0]) for s in (sig,mir)))
            rooms = list(rooms_by_access(supported,kinds,bound.wall | bound.door))
            for kind, points in rooms:
                stats[label+"_area_"+kind][len(points)] += 1
            start = (h["front_x"],h["front_y"],z) if z==0 else (h["stair_upper_x"],h["stair_upper_y"],z)
            for mode, allowed in (("structure",supported),("furnished",supported-fixtures[i,z])):
                paths = distances(start,allowed,bound)
                if paths.keys() != allowed:
                    failures.append({"id":i,"floor":z,"mode":mode,"unreachable":len(allowed-paths.keys())})
                if z == 0:
                    for name,p in (("stair",(h["stair_lower_x"],h["stair_lower_y"],z)),
                                   ("yard",(h["rear_x"],h["rear_y"],z))):
                        if p in paths:
                            steps,doors = paths[p]
                            stats[f"{mode}_street_to_{name}_steps"][steps] += 1
                            stats[f"{mode}_street_to_{name}_doors"][doors] += 1
                else:
                    minimum = distances(start,allowed,bound,doors_first=True)
                    for kind,points in rooms:
                        if kind in ("Bath","Rest"):
                            reaches = points & paths.keys()
                            if reaches:
                                stats[f"{mode}_landing_to_{kind}_steps"][min(paths[p] for p in reaches)[0]] += 1
                                stats[f"{mode}_landing_to_{kind}_minimum_doors"][min(minimum[p][0] for p in reaches)] += 1
        if last and last[0] == row:
            pairs[str(tuple(left==right for left,right in zip(last[1],signatures)))] += 1
        last = row,mirrored_signatures
    return {"homes":len(homes),"rows":len({tuple(h[k] for k in ("seed","settlement","block_x","block_y")) for h in homes.values()}),
            "orientation":"Translation and frontage reflection relative to the building's street-facing axis; partition signatures include typed rooms and physical edge types.",
            "shells_by_level":[len(s) for s in shapes], "partitions_by_level":[len(s) for s in part_counts],
            "adjacent_pairs_mirrored_grade_upper":pairs,"unreachable_floor_cases":len(failures),
            "unreachable_examples":failures[:20],"histograms":families}


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("folder",type=Path)
    print(json.dumps(survey(cli.parse_args().folder),indent=2,sort_keys=True))
