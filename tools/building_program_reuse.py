"""Measure exact reuse of baked ground-floor room geometry within declared room programs.

Reads the owner's installed base map. Only aggregate counts and rates leave the reader.
Requires the same Shapely environment as mixed_use_inventory.py.
"""

import argparse
from collections import Counter, defaultdict
from dataclasses import dataclass
import json
from pathlib import Path

from building_inventory import (
    CELL_TILES, area, fingerprints, frequency_summary, intersection_area, read_buildings, row_mask,
)
from employment_building_inventory import WORKPLACE_TAGS
from mixed_use_inventory import BEDROOM, FOOD, RETAIL


PUBLIC_SERVICE = {"classroom", "church", "library", "medical", "medclinic", "prisoncells"}
INDUSTRIAL = WORKPLACE_TAGS - {"office", "breakroom"}
OUTBUILDING = {"garage", "garagestorage", "farmstorage", "barn", "shed", "stable", "chickencoop"}
RULES = {
    "lodging": "At least one motelroom on any nonnegative level.",
    "sleeping_with_grade_sales_or_food": "Bedroom or kidsbedroom on a nonnegative level, plus an exact sales or food-service label at grade.",
    "sleeping_with_multiple_kitchens": "Sleeping label plus two or more distinct kitchen RoomDefs across nonnegative levels; a proxy for several domestic programs.",
    "other_sleeping": "At least one bedroom or kidsbedroom on a nonnegative level.",
    "grade_sales_or_food": "At least one exact sales or food-service label at grade.",
    "grade_public_service": "At least one selected classroom, worship, library, medical or prison-cell label at grade.",
    "grade_industrial": "At least one exact warehouse, mechanic, metalshop or factory label at grade.",
    "grade_office": "At least one exact office label at grade.",
    "grade_outbuilding": "Every grade label belongs to the garage, storage garage, farm storage, barn, shed, stable or coop list.",
    "remainder": "No higher-priority match.",
}


def classify(floors):
    grade = {label for label, _ in floors[0]}
    program = Counter(label for rooms in floors.values() for label, _ in rooms)
    sales_or_food = bool(grade & (RETAIL | FOOD))
    if "motelroom" in program:
        return "lodging"
    if not BEDROOM.isdisjoint(program):
        if sales_or_food:
            return "sleeping_with_grade_sales_or_food"
        if program["kitchen"] >= 2:
            return "sleeping_with_multiple_kitchens"
        return "other_sleeping"
    if sales_or_food:
        return "grade_sales_or_food"
    if grade & PUBLIC_SERVICE:
        return "grade_public_service"
    if grade & INDUSTRIAL:
        return "grade_industrial"
    if "office" in grade:
        return "grade_office"
    if grade <= OUTBUILDING:
        return "grade_outbuilding"
    return "remainder"


def floor_change(grade, upper):
    """Keep both levels in their original XY frame, including offsets of the upper plate."""
    def coverage(rooms):
        return row_mask(rect for _, rectangles in rooms for rect in rectangles)

    lower, higher = coverage(grade), coverage(upper)
    if lower == higher:
        lower_partition = sorted(row_mask(room) for _, room in grade)
        upper_partition = sorted(row_mask(room) for _, room in upper)
        return "same_partition" if lower_partition == upper_partition else "same_plate_new_partition"
    overlap = intersection_area(lower, higher)
    if overlap == area(higher):
        return "upper_strict_subset"
    if overlap == area(lower):
        return "upper_strict_superset"
    return "changed_partial_overlap" if overlap else "disjoint"


@dataclass(frozen=True)
class Observation:
    cohort: str
    district: tuple
    rooms: int
    shell: bytes
    partition: bytes
    labeled: bytes
    transition: str


def read_observations(map_directory, district_headers):
    headers = sorted(map_directory.glob("*.lotheader"))
    packs = {p.stem.removeprefix("world_") for p in map_directory.glob("world_*.lotpack")}
    if not headers or {p.stem for p in headers} != packs:
        raise ValueError("Expected a nonempty set of paired lot headers and packs.")
    census = Counter(paired_headers=len(headers), building_records=0, without_grade_interior=0)
    mixed_sleeping = Counter()
    records = []
    for header in headers:
        district = tuple(int(value) // district_headers for value in header.stem.split("_"))
        for building in read_buildings(header):
            census["building_records"] += 1
            floors = defaultdict(list)
            for label, level, rectangles, _ in building:
                if level >= 0 and rectangles and label != "emptyoutside":
                    floors[level].append((label, rectangles))
            if 0 not in floors:
                census["without_grade_interior"] += 1
                continue
            grade = floors[0]
            change = floor_change(grade, floors[1]) if 1 in floors else "no_first_upper"
            cohort = classify(floors)
            if cohort == "sleeping_with_grade_sales_or_food":
                upper_labels = [{label for label, _ in rooms} for z, rooms in floors.items() if z > 0]
                upper_sleeping = [names for names in upper_labels if BEDROOM & names]
                mixed_sleeping["with_upper_sleeping"] += bool(upper_sleeping)
                mixed_sleeping["with_sleeping_only_at_grade"] += not upper_sleeping
                mixed_sleeping["with_bedroom_kitchen_bathroom_together_on_upper_floor"] += any(
                    {"kitchen", "bathroom"} <= names for names in upper_sleeping)
            records.append(Observation(cohort, district, len(grade),
                                       *fingerprints({0: grade}), change))
    return records, dict(census), dict(mixed_sleeping)


def ratio(count, denominator):
    return {"count": count, "denominator": denominator,
            "fraction": round(count / denominator, 6) if denominator else None}


def count_patterns(records, attribute):
    counts = Counter()
    districts = defaultdict(set)
    for record in records:
        key = getattr(record, attribute)
        counts[key] += 1
        districts[key].add(record.district)
    peers_elsewhere = {key for key, places in districts.items() if len(places) >= 2}
    return counts, peers_elsewhere


def summarize_grade(records):
    size = len(records)
    result = {"grade_records": size, "occupied_districts": len({r.district for r in records})}
    elsewhere = {}
    for name in ("shell", "partition", "labeled"):
        counts, elsewhere[name] = count_patterns(records, name)
        patterns = frequency_summary(counts)
        matched = sum(counts[key] for key in elsewhere[name])
        result[name] = {
            **patterns,
            "repeated_fraction": ratio(patterns["records_in_repeated_patterns"], size),
            "matched_outside_own_district": ratio(matched, size),
        }
    partitions_by_shell = defaultdict(set)
    for r in records:
        partitions_by_shell[r.shell].add(r.partition)
    result["records_whose_shell_has_multiple_partitions"] = ratio(
        sum(len(partitions_by_shell[r.shell]) > 1 for r in records), size)
    result["shell_matched_but_partition_unseen_outside_own_district"] = ratio(
        sum(r.shell in elsewhere["shell"] and r.partition not in elsewhere["partition"] for r in records),
        size)
    return result


def summarize_vertical(records):
    changes = Counter(r.transition for r in records)
    upper = len(records) - changes["no_first_upper"]
    same = changes["same_partition"]
    altered = changes["same_plate_new_partition"]
    return {
        "records_with_level_1": ratio(upper, len(records)),
        "same_plate_same_partition": ratio(same, upper),
        "same_plate_new_partition": ratio(altered, upper),
        "changed_coverage": ratio(upper - same - altered, upper),
        "changed_partition_given_same_plate": ratio(altered, same + altered),
        "coverage_change_cases": {kind: changes[kind] for kind in
                                  ("upper_strict_subset", "upper_strict_superset",
                                   "changed_partial_overlap", "disjoint")},
    }


def summarize(records, denominator):
    return {
        "prior": ratio(len(records), denominator),
        "grade_reuse": summarize_grade(records),
        "grade_reuse_multiple_rooms_only": summarize_grade([r for r in records if r.rooms >= 2]),
        "grade_to_first_upper": summarize_vertical(records),
    }


def audit(map_directory, district_headers=4):
    if district_headers <= 0:
        raise ValueError("district_headers must be positive")
    records, census, mixed_sleeping = read_observations(map_directory, district_headers)
    if not records:
        raise ValueError("No records with grade indoor geometry.")
    groups = defaultdict(list)
    for record in records:
        groups[record.cohort].append(record)
    summaries = {name: summarize(groups[name], len(records)) for name in RULES}
    cross_district = {
        name: ratio(sum(s["grade_reuse"][name]["matched_outside_own_district"]["count"]
                        for s in summaries.values()), len(records))
        for name in ("shell", "partition", "labeled")
    }
    return {
        "scope": {
            "population": "One observation per serialized BuildingDef with at least one positive-area RoomDef at signed grade, excluding emptyoutside. Classifiers ignore all negative levels.",
            "program_proxy": "Exact case-folded room names describe use. They do not establish ownership, dwelling counts, legal occupancy, or how an author produced the layout.",
            "cohort_priority_first_matching_rule_wins": list(RULES.items()),
            "allowlists": {"sleeping": sorted(BEDROOM), "sales": sorted(RETAIL), "food": sorted(FOOD),
                           "public_service": sorted(PUBLIC_SERVICE), "industrial": sorted(INDUSTRIAL),
                           "outbuilding": sorted(OUTBUILDING)},
            "grade_reuse": "Compare the union of all labeled indoor tiles (shell), the unordered multiset of the individual RoomDef masks (partition), and the same masks paired with labels (labeled). Remove translation, quarter turns and reflections; retain scale. A record needs a different record for a match.",
            "district_assignment": f"Owning lot-header coordinates floor-divided by {district_headers} on both axes, aligned to the map origin. Each district spans {CELL_TILES * district_headers} tiles per side.",
            "cross_district": "For every target record, exclude all records from its own district and search the remaining districts in the same cohort. The aggregate is weighted by target records. The all-records control permits peers of any program; the multiple-room sensitivity restricts both targets and peers.",
            "vertical": "Compare grade and signed level 1 in their common XY frame, with no independent alignment. Named indoor coverage describes room metadata; structural floor support and physical walls require the tile payload.",
        },
        "census": {**census, "grade_interior_records": len(records)},
        "sleeping_with_grade_sales_or_food_detail_after_lodging_priority": mixed_sleeping,
        "all_records_any_program": summarize(records, len(records)),
        "same_program_matches_outside_own_district_pooled_by_records": cross_district,
        "exclusive_cohorts": summaries,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    parser.add_argument("--district-headers", type=int, default=4)
    parser.add_argument("--output", type=Path, help="Write aggregate JSON to this path (default stdout).")
    args = parser.parse_args()
    report = json.dumps(audit(args.map_directory, args.district_headers), indent=2) + "\n"
    if args.output:
        args.output.write_text(report, encoding="utf-8")
    else:
        print(report, end="")
