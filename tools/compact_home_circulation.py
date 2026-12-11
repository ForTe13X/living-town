"""Measure private routes and room areas in two families of shipped attached homes."""
import argparse
import csv
from collections import Counter, defaultdict
from heapq import heappop, heappush
import json
from pathlib import Path

def distances(start, floor, edges, doors_first=False):
    """Minimize cardinal steps then ordinary doors, or doors then steps."""
    best = {start: (0, 0)}
    todo = [(0, 0, start)]
    while todo:
        first, second, p = heappop(todo)
        if (first, second) != best[p]:
            continue
        for dx, dy in ((-1, 0), (1, 0), (0, -1), (0, 1)):
            q = (p[0]+dx, p[1]+dy, p[2])
            edge = tuple(sorted((p, q)))
            if q not in floor or edge in edges.wall:
                continue
            door = int(edge in edges.door)
            cost = (first + door, second + 1) if doors_first else (first + 1, second + door)
            if q not in best or cost < best[q]:
                best[q] = cost
                heappush(todo, (*cost, q))
    return best


def measure(group, entries, links, room_at, labels, edges, add):
    by_label = {labels[room_at[p]]: p for p in group.intersection(entries)}
    front, rear = by_label["livingroom"], by_label["kitchen"]
    lower, = (p for p in group if p[2] == 0 and p in links)
    upper = links[lower]
    grade = {p for p in group if p[2] == 0}
    upstairs = group - grade
    add("households", 1)
    for name, value in (("grade_supported", len(grade)), ("upper_supported", len(upstairs))):
        add(name, value)
    street = distances(front, grade, edges)
    for destination, at in (("street_to_stair", lower), ("street_to_yard", rear)):
        steps, doors = street[at]
        add(destination + "_steps", steps)
        add(destination + "_doors_on_shortest", doors)
    add("street_yard_manhattan", sum(abs(a-b) for a,b in zip(front,rear)))
    landing = distances(upper, upstairs, edges)
    thresholds = distances(upper, upstairs, edges, doors_first=True)
    rooms = defaultdict(list)
    for p in group:
        rooms[room_at[p]].append(p)
    for key, points in rooms.items():
        label = labels[key]
        level = points[0][2]
        add(f"area_{level}_{label}", len(points))
        if level == 1 and label in {"bedroom", "kidsbedroom", "bathroom"}:
            steps, doors = min(landing[p] for p in points)
            add("landing_to_" + label + "_steps", steps)
            add("landing_to_" + label + "_doors_on_shortest", doors)
            add("landing_to_" + label + "_minimum_doors", min(thresholds[p][0] for p in points))


def native_walk(log):
    phases = defaultdict(dict)
    door = defaultdict(dict)
    path, hits, unlocked = [], [], []
    complete = 0
    for line in log.read_text(encoding="utf-8", errors="replace").splitlines():
        if "EDGE26 " not in line:
            continue
        tag, *fields = line.split("EDGE26 ",1)[1].split("\t")
        if tag == "EDGE":
            label,phase,side = fields[:3]
            phases[label,side][phase] = fields[8:12]
        elif tag == "POS":
            path.append({"tick":int(fields[0]), "x":int(fields[1]), "y":int(fields[2]),
                         "level":int(fields[3]), "room":fields[4]})
        elif tag == "HIT":
            hits.append(fields[1])
        elif tag == "DOOR":
            door[fields[0]][fields[1]] = fields[2] == "1"
        elif tag == "RESEARCH-UNLOCK":
            unlocked.append(fields[0])
        elif tag == "COMPLETE":
            complete = int(fields[0])
        elif tag in ("FAIL","MISSING"):
            raise ValueError(f"Incomplete native observation {fields}")
    if not complete or len(hits) != complete:
        raise ValueError("Missing native completion record")
    observations = [v for phases_by_label in phases.values() for v in phases_by_label.values()]
    changes = [{"pose":k[0], "edge":k[1], "before":v["before"][0], "after":v["after"][0]}
               for k,v in phases.items() if v["before"] != v["after"]]
    return {"predicates":["isWallTo","isWindowTo","isDoorTo","isDoorBlockedTo","isBlockedTo","testCollideAdjacent"],
            "positions":path,"waypoints":hits,"unique_squares":len({(p["x"],p["y"],p["level"]) for p in path}),
            "unlocked_for_walk":unlocked,"physical_door_states":dict(door),"edge_observations":len(observations),
            "symmetric_queries":sum(x[0]==x[1] for x in observations),
            "both_sides_floor_supported":sum(x[2:]==["1","1"] for x in observations),
            "party_edge_states":dict(Counter(v[0] for (_,tag),ph in phases.items() if tag=="party" for v in ph.values())),
            "edges_that_changed":changes}


def dispatch_comparison(path):
    """Compare reversed calls and the two incident faces of each cardinal edge."""
    faces = {(1, 0, 0): ("B.WEST", "A.EAST"), (-1, 0, 0): ("A.WEST", "B.EAST"),
             (0, 1, 0): ("B.NORTH", "A.SOUTH"), (0, -1, 0): ("A.NORTH", "B.SOUTH")}
    pairs = defaultdict(dict)
    cardinal_tests = Counter()
    differences = []
    with path.open(encoding="utf-8-sig", newline="") as source:
        for row in csv.DictReader(source):
            delta = tuple(int(row[k]) for k in ("dx", "dy", "dz"))
            hit, order = row["hit"], row["query"]
            pair = pairs[delta, hit]
            if order not in {"AB", "BA"} or order in pair or row["result"] not in {"true", "false"}:
                raise ValueError(f"Unexpected dispatcher row {row}")
            result, trace = row["result"] == "true", tuple(row["ordered_tests"].split())
            pair[order] = (result, trace)
            if delta in faces:
                candidates = faces[delta]
                expected_trace = candidates[:candidates.index(hit)+1] if hit in candidates else candidates
                matches = (result, trace) == (hit in candidates, expected_trace)
                cardinal_tests["rows"] += 1
                cardinal_tests["hit_returns"] += result
                cardinal_tests["face_order_and_return_matches"] += matches
                if not matches:
                    differences.append(row)
    if not pairs or any(p.keys() != {"AB", "BA"} for p in pairs.values()):
        raise ValueError("Missing forward or reverse JVM query")
    cardinal_pairs = [p for (delta, _), p in pairs.items() if delta in faces]
    return {"method": "IsoGridSquare.isEdgeElementTo with synthetic face hits",
            "rows": 2 * len(pairs), "pairs": len(pairs),
            "equal_return_and_trace_under_reversal": sum(p["AB"] == p["BA"] for p in pairs.values()),
            "cardinal": {**cardinal_tests, "pairs": len(cardinal_pairs),
                         "equal_return_and_trace_under_reversal": sum(p["AB"] == p["BA"] for p in cardinal_pairs),
                         "directions": len({d for d, _ in pairs if d in faces}),
                         "differences": differences}}


def compare_edge_observations(native, sandbox, jvm_path):
    """Pair door actions by site, approach side and state. Cardinal orientation may differ."""
    phases = {"initial_closed": ("before", "before"), "opened_from_first_side": ("before", "after"),
              "closed_from_second_side": ("inside", "after"), "reopened_from_second_side": ("return", "after")}
    door_sites = {"street_door": ("street", "west"), "bedroom_door": ("bed", "north")}
    door_edges = {(e["pose"], e["edge"]): e for e in native["edges_that_changed"]}
    party_states = native["party_edge_states"]
    if len(party_states) != 1:
        raise ValueError("Native party-wall samples differ; the aggregate cannot identify a unique reference")
    native_labels, generated_labels = native["predicates"], sandbox["comparison_bits"]
    if len(native_labels) != 6 or len(generated_labels) != 6:
        raise ValueError("Expected six ordered observables for both records")
    bit_matches = [0] * 6
    records = []
    for row in sandbox["observations"]:
        site, phase = row["site"], row["phase"]
        if site == "party_wall" and phase == "fixed":
            reference, = party_states
            origin = "party_edge_states"
            state_match = None
        else:
            prefix, side = door_sites[site]
            suffix, moment = phases[phase]
            pose = f"{prefix}-{suffix}"
            reference = door_edges[pose, side][moment]
            state_match = native["physical_door_states"][pose][moment] == row["door_open"]
            origin = f"{pose}/{side}/{moment}"
        bits = row["comparison_bits"]
        if any(len(s) != 6 or set(s) - {"0", "1"} for s in (reference, bits)):
            raise ValueError(f"Invalid edge signature at {site}/{phase}: {reference}, {bits}")
        for i, (original, generated) in enumerate(zip(reference, bits)):
            bit_matches[i] += original == generated
        forward, reverse = row["can_step_forward_reverse"]
        door_forward, door_reverse = row["door_forward_reverse"]
        records.append({"site": site, "phase": phase, "level": row["level"], "native_source": origin,
                        "native_bits": reference, "generated_bits": bits, "physical_door_state_matches": state_match,
                        "from": row["from"], "to": row["to"], "moved": row["moved"],
                        "query_agrees_with_move": forward == row["moved"],
                        "reversal_agrees": forward == reverse and door_forward == door_reverse,
                        "both_endpoints_walkable_in_active_view": all(row["walkable_in_active_view"])})
    return {"cases": records, "cases_compared": len(records),
            "matching_signatures": sum(r["native_bits"] == r["generated_bits"] for r in records),
            "generated_signature_counts": dict(Counter(r["generated_bits"] for r in records)),
            "physical_door_state_matches": sum(r["physical_door_state_matches"] is True for r in records),
            "door_state_cases": sum(r["physical_door_state_matches"] is not None for r in records),
            "matching_bits": sum(bit_matches), "bits_compared": 6 * len(records),
            "bit_columns": [{"native": a, "generated": b, "matches": n}
                            for a, b, n in zip(native_labels, generated_labels, bit_matches)],
            "generated_symmetric_queries": sum(r["reversal_agrees"] for r in records),
            "query_agrees_with_actual_move": sum(r["query_agrees_with_move"] for r in records),
            "successful_moves": sum(r["moved"] for r in records),
            "active_view_both_endpoints_walkable": sum(r["both_endpoints_walkable_in_active_view"] for r in records),
            "native_samples": {k: native[k] for k in ("edge_observations", "symmetric_queries",
                                                       "both_sides_floor_supported", "party_edge_states")},
            "native_changed_door_before_and_after_samples": len(door_edges) * 2,
            "other_native_directional_controls": native["edge_observations"] - len(door_edges) * 2 - sum(party_states.values()),
            "jvm_dispatch": dispatch_comparison(jvm_path),
            "scope": ["Cases align by physical role and door action across differently oriented houses.",
                      "Generated movement is an actual attempted step. The sixth native predicate is a collision query.",
                      "The original walk unlocked the bedroom door before opening it.",
                      "The native party signature pools both floors; generated walls were approached from both homes.",
                      "Native solid floor support and walkability in the generated active home measure different properties.",
                      "The JVM fixture checks operand reversal and face dispatch. It contains no physical door or wall.",
                      "These cases cover door and wall states. No positive window, diagonal movement, save or audiovisual comparison is included."]}


def audit(install):
    from attached_home_routes import extent, inspect, read_edges
    from housing_access_inventory import domestic_programs
    from mixed_use_inventory import address_rooms

    root = install / "media/maps/Muldraugh, KY"
    programs, _, _, _ = domestic_programs(root)
    cohort = {address: value for address, value in programs.items()
              if value[1] == 6 and extent(value[0]) in ((10, 36), (11, 42))}
    owners, labels = address_rooms(cohort)
    if any(len(records) != 1 for records in owners.values()):
        raise ValueError("Expected exactly one room for each named square")
    room_at = {p: next(iter(records)) for p, records in owners.items()}
    buildings = defaultdict(set)
    for p,(address,_) in room_at.items():
        buildings[address].add(p)
    edges, coverage = read_edges(install, root, owners)
    families = defaultdict(lambda: defaultdict(Counter))
    for address, cells in buildings.items():
        size = extent(cohort[address][0])
        counts = families["x".join(map(str, size))]
        variants, entries, links = inspect(cells, edges)
        for part in variants["supported_open"]:
            measure(part, entries, links, room_at, labels, edges,
                    lambda metric, value: counts[metric].update([value]))
    return {"building_records": len(cohort), "coverage": coverage, "histograms": families,
            "definitions": "Routes start on the interior side of the exterior door or on the upper landing. "
                "Ends are the stair approach, interior side of the yard door or the first cell in the target room. "
                "The graph includes supported named squares and grade stair treads. An ordinary door is openable. "
                "Counts on shortest routes minimize steps, then opened door edges. Minimum-door counts minimize "
                "doors regardless of distance. Dynamic furniture, locking and outdoor detours are omitted. "
                "Area counts are supported named squares. Each upstairs room is one observation."}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("installation", nargs="?", type=Path)
    parser.add_argument("--oracle-report", type=Path, help="Read a previously measured installation report")
    parser.add_argument("--native-log", type=Path)
    parser.add_argument("--sandbox-observations", type=Path)
    parser.add_argument("--jvm-edges", type=Path, help="CSV produced by GridEdgeProbe")
    args = parser.parse_args()
    if bool(args.installation) == bool(args.oracle_report):
        parser.error("supply an installation path or --oracle-report")
    if bool(args.sandbox_observations) != bool(args.jvm_edges):
        parser.error("--sandbox-observations and --jvm-edges must be supplied together")
    result = (json.loads(args.oracle_report.read_text(encoding="utf-8-sig")) if args.oracle_report
              else audit(args.installation.resolve()))
    if args.native_log:
        walk = native_walk(args.native_log)
        if "original_game_walk" in result and result["original_game_walk"] != walk:
            parser.error("--native-log disagrees with the walk in --oracle-report")
        result["original_game_walk"] = walk
    if args.sandbox_observations:
        if "original_game_walk" not in result:
            parser.error("edge comparison requires a recorded original_game_walk or --native-log")
        sandbox = json.loads(args.sandbox_observations.read_text(encoding="utf-8-sig"))
        result["sandbox_edge_comparison"] = compare_edge_observations(result["original_game_walk"], sandbox, args.jvm_edges)
    print(json.dumps(result, indent=2, sort_keys=True))
