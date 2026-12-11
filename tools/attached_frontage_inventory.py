"""Aggregate six-kitchen room alignment and partition repetition in compiled map headers."""

import argparse
from collections import Counter, defaultdict
from fractions import Fraction
from itertools import combinations, pairwise
import json
from pathlib import Path

from building_inventory import area, coverage_bounds, fingerprints, read_buildings, row_mask


def centroid(rectangles):
    """Tile-centre centroid of the exact room union with overlapping rectangles counted once."""
    mask = row_mask(rectangles)
    twice_area = 2 * area(mask)
    return (
        Fraction(sum((end + start) * (end - start) for _, start, end in mask), twice_area),
        Fraction(sum((2*y + 1) * (end - start) for y, start, end in mask), twice_area),
    )


def row_pattern(points):
    """Try every direction defined by a pair. All members must belong to a populated row."""
    if len(set(points)) != len(points):
        return "coincident_centres", []
    directions = set()
    for (x, y), (a, b) in combinations(points, 2):
        directions.add(None if x == a else (y - b) / (x - a))
    multi = set()
    for slope in directions:
        rows = Counter(x if slope is None else y - slope*x for x, y in points)
        if len(rows) == 1:
            along = sorted(y if slope is None else x for x, y in points)
            distances = {b-a for a,b in pairwise(along)}
            return ("one_line_equal_pitch" if len(distances) == 1 else "one_line_unequal_pitch"), []
        if min(rows.values()) >= 2:
            multi.add("+".join(str(v) for v in sorted(rows.values())))
    return ("multiple_parallel_rows" if multi else "irregular"), sorted(multi)


def cell_set(mask):
    return {(x,y) for y, left, right in mask for x in range(left,right)}


def components(mask):
    remaining = cell_set(mask)
    count = 0
    while remaining:
        queue = [remaining.pop()]
        count += 1
        while queue:
            x,y = queue.pop()
            for other in ((x+1,y),(x-1,y),(x,y+1),(x,y-1)):
                if other in remaining:
                    remaining.remove(other)
                    queue.append(other)
    return count


def bay_repetition(rooms, bounds, vertical):
    """Compare exact unlabeled room unions in six equal strips in the grade-shell frame."""
    x0, y0, x1, y1 = bounds
    span = (y1-y0) if vertical else (x1-x0)
    if span % 6 or not rooms:
        return None
    pitch = span // 6
    by_bay = [[] for _ in range(6)]
    crossing = 0
    for _, rectangles in rooms:
        pieces = defaultdict(set)
        for x,y in cell_set(row_mask(rectangles)):
            along, across = (y-y0,x-x0) if vertical else (x-x0,y-y0)
            if not 0 <= along < span:
                return None
            pieces[along//pitch].add((along%pitch,across))
        crossing += len(pieces) > 1
        for bay, piece in pieces.items():
            by_bay[bay].append(frozenset(piece))
    def signature(parts, reverse=False):
        return tuple(sorted(tuple(sorted((pitch-1-x if reverse else x, y) for x,y in part))
                            for part in parts))

    signatures = [signature(parts) for parts in by_bay]
    period = next(k for k in (1,2,3,6) if all(a==b for a,b in zip(signatures,signatures[k:])))
    mirrors = sum(signature(parts,reverse=True) == neighbor
                  for parts, neighbor in zip(by_bay,signatures[1:]))
    return pitch, period, crossing, mirrors


def profile(grade_kitchens, bounds):
    points = [centroid(rects) for rects in grade_kitchens]
    shape, rows = row_pattern(points)
    left, top, right, bottom = bounds
    vertical = bottom-top > right-left
    axis = 1 if vertical else 0
    along = sorted(p[axis] for p in points)
    across = [p[1-axis] for p in points]
    start, end = (top, bottom) if vertical else (left, right)
    forward = tuple(v - start for v in along)
    reflected = tuple(end - v for v in reversed(along))
    adjacent = tuple(b-a for a,b in pairwise(along))
    alternate = {b-a for a,b in zip(along,along[2:])}
    return {
        "alignment": shape,
        "parallel_row_sizes_if_any": " or ".join(rows) if rows else "none",
        "transverse_centroid_span_tiles": str(max(across)-min(across)),
        "longitudinal_adjacent_gap_sequence_tiles": ", ".join(map(str,min(adjacent,adjacent[::-1]))),
        "longitudinal_centres_from_grade_edge_tiles": ", ".join(map(str, min(forward, reflected))),
        "constant_two_bay_longitudinal_spacing_tiles": str(alternate.pop()) if len(alternate)==1 else "varies",
    }


def count_group():
    return {"records": 0, "frequencies": defaultdict(Counter), "fingerprints": defaultdict(set)}


def record(group, floors, shell, grade_kitchens):
    group["records"] += 1
    frequencies = group["frequencies"]
    patterns = group["fingerprints"]
    bounds = coverage_bounds({0:shell})
    left,top,right,bottom = bounds
    vertical = bottom-top > right-left
    frequencies["grade_union_area_tiles"][area(shell)] += 1
    frequencies["grade_union_axial_components"][components(shell)] += 1
    for key, value in profile(grade_kitchens, bounds).items():
        frequencies[key][value] += 1
    upper = {z: rooms for z,rooms in floors.items() if z > 0}
    groups = {"grade": {0:floors[0]}, "first_upper": {1:floors[1]} if 1 in floors else {},
              "all_upper": upper, "whole_above_grade_stack": floors}
    for name, partitions in groups.items():
        if partitions:
            coverage, plain, labeled = fingerprints(partitions)
            patterns[f"{name}_coverage"].add(coverage)
            patterns[f"{name}_partition"].add(plain)
            patterns[f"{name}_labeled_partition"].add(labeled)
    for name, z in (("grade",0),("first_upper",1)):
        repetition = bay_repetition(floors.get(z,[]),bounds,vertical)
        if repetition is not None:
            pitch, period, crossing, mirrors = repetition
            frequencies[f"{name}_six_strip_width_tiles"][pitch] += 1
            frequencies[f"{name}_translation_repeat_period_in_strips"][period] += 1
            frequencies[f"{name}_rooms_crossing_internal_strip_seams"][crossing] += 1
            frequencies[f"{name}_adjacent_pairs_matching_across_mirrored_seam"][mirrors] += 1


def summarize(group):
    return {"records":group["records"],
            "histograms": {k:dict(sorted(c.items())) for k,c in sorted(group["frequencies"].items())},
            "distinct_normalized_patterns": {k:len(values) for k,values in sorted(group["fingerprints"].items())}}


def audit(map_dir):
    headers = sorted(map_dir.glob("*.lotheader"))
    if not headers:
        raise ValueError(f"No .lotheader files in {map_dir}")
    kitchen_counts = Counter()
    cohorts = defaultdict(count_group)
    shell_sizes = Counter()
    building_count = 0
    for rooms in (record for path in headers for record in read_buildings(path,normalize_names=False)):
        building_count += 1
        floors = defaultdict(list)
        labels = Counter()
        for label, level, rectangles, _ in rooms:
            if level >= 0 and rectangles and label != "emptyoutside":
                floors[level].append((label,rectangles))
                labels[label] += 1
        if 0 not in floors or labels["kitchen"] != 6 or not labels["bedroom"] or not labels["bathroom"]:
            continue
        grade = floors[0]
        kitchens = [rects for label,rects in grade if label=="kitchen"]
        kitchen_counts[len(kitchens)] += 1
        shell = row_mask(rect for _,rectangles in grade for rect in rectangles)
        x0,y0,x1,y1 = coverage_bounds({0:shell})
        short, long = sorted((x1-x0,y1-y0))
        extent = f"{short}x{long}"
        shell_sizes[extent] += 1
        if len(kitchens)==6:
            record(cohorts[extent], floors, shell, kitchens)
    combined = count_group()
    for cohort in cohorts.values():
        combined["records"] += cohort["records"]
        for k,v in cohort["frequencies"].items():
            combined["frequencies"][k].update(v)
        for k,v in cohort["fingerprints"].items():
            combined["fingerprints"][k].update(v)
    return {
        "header_count":len(headers), "building_records":building_count,
        "six_kitchen_records":sum(kitchen_counts.values()), "number_of_grade_kitchens":kitchen_counts,
        "grade_shell_extents_tiles_all_six_kitchen_records":shell_sizes,
        "definitions":{
            "selection":"Ground indoor geometry and exact lowercase bedroom, bathroom, kitchen above or at grade; exactly six nonnegative-storey kitchen room IDs. Nonempty room masks exclude emptyoutside. Units are unmeasured.",
            "centroid":"Exact area-weighted mean of unit tile centres in the rectangle union of each room, with rational arithmetic.",
            "alignment":"One straight line in any direction, testing all pair-defined directions. Equal pitch means five identical consecutive displacements. Parallel rows require at least two centres per line and no singleton in a common direction. Report all qualifying row-size partitions.",
            "axes":"Gap and transverse-span histograms use the longest grade bounding-box axis. Reverse the gap list when lexicographically smaller. Tile distance refers to this axis. XY rotations by quarter turns and reflections leave counts invariant; all measured cohorts have unequal axis lengths.",
            "shell":"Half-open bounds of the union of indoor room tiles at grade. Extents sorted short by long. No exterior walls inferred. Components use shared tile edges.",
            "partitions":"Exact per-room tile masks normalized for translation, signed axis flips and axis swaps. Upper-only partitions have their own origin. The joint stack retains storey offsets. Unlabeled and room-label-preserving counts are separate.",
            "strips":"When the long grade-shell span divides exactly by six, cut six equal strips across it. Compare unlabeled per-room tile fragments by translation only, keeping transverse position and multiplicity. Period is smallest divisor of six with matching successive groups. First-upper uses the grade frame; skip if outside its longitudinal bounds. Also count rooms intersecting multiple strips and adjacent pairs made identical by reflection across their shared seam."
        },
        "six_grade_kitchens":summarize(combined),
        "six_grade_kitchens_by_grade_extent":{k:summarize(v) for k,v in sorted(cohorts.items())},
    }


def self_test():
    rooms = [[(x,0,2,2)] for x in range(0,24,4)]
    split = [(0,0,1,2),(1,0,1,2),(0,1,2,1)]
    assert centroid(split)==centroid(rooms[0])==(1,1)
    shape = profile(rooms,(0,0,24,2))
    assert shape["alignment"]=="one_line_equal_pitch"
    rotated = [[(13-y-h,x-27,h,w) for x,y,w,h in room] for room in rooms]
    assert profile(rotated,(11,-27,13,-3))==shape
    reflected = [[(8-x-w,y+7,w,h) for x,y,w,h in room] for room in rooms]
    assert profile(reflected,(-16,7,8,9))==shape
    offset = rooms[:-1]+[[(20,1,2,2)]]
    assert profile(offset,(0,0,24,3))["alignment"]=="irregular"
    grid = [(Fraction(x),Fraction(y)) for x in range(3) for y in range(2)]
    assert row_pattern(grid)==("multiple_parallel_rows",["2+2+2","3+3"])
    assert row_pattern([(Fraction(i),Fraction(2*i)) for i in [0,1,3,4,5,6]])[0]=="one_line_unequal_pitch"
    assert bay_repetition([("x",r) for r in rooms],(0,0,24,2),False)==(4,1,0,0)
    assert bay_repetition([("x",r) for r in rotated],(11,-27,13,-3),True)==(4,1,0,0)
    assert bay_repetition([("x",r) for r in reflected],(-16,7,8,9),False)==(4,1,0,0)
    return True


if __name__=="__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("map_directory",type=Path,nargs="?")
    cli.add_argument("--output",type=Path)
    cli.add_argument("--self-test",action="store_true")
    args = cli.parse_args()
    if args.self_test:
        self_test()
        print("Synthetic alignment, rotation, offset, row, strip and rectangle-union checks passed.")
    if args.map_directory:
        data = json.dumps(audit(args.map_directory),indent=2)
        if args.output:
            args.output.write_text(data+"\n",encoding="utf-8")
        else:
            print(data)
    elif not args.self_test:
        cli.error("supply the installed map directory or --self-test")
