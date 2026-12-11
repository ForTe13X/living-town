"""Compare paired whole-block shop approaches against the six observed two-storey lanes.

Use per-seed CSVs from district_inventory --street-stair-pairs and the installed
shop_stair_sections.py JSON. Report counts, per-orientation conditional distributions
and paired plan changes on development and independently held-out regions.
"""

import argparse
import json
from collections import Counter
from pathlib import Path

from draw_shop_sections import (
    DEVELOPMENT,
    HELD_OUT,
    TIERS,
    distribution,
    neighbor_counts,
    number,
    read_pairs,
)

FIELDS = {
    "road_walk": ("block_road_walk", "grade_to_road_steps"),
    "road_manhattan": ("block_road_direct", "nearest_road_manhattan_steps"),
    "road_sales": ("block_road_sales", "road_to_nearest_shopping_entrance_outside"),
    "sales_to_foot": ("block_sales_walk", "grade_to_shop_door_steps"),
    "depth": ("block_signed_depth", "toe_depth_from_nearest_sales_threshold"),
}

ORIENTATION = {
    "along_frontage": "along",
    "perpendicular_rising_away": "away",
    "perpendicular_rising_toward_front": "toward",
}


def metric(rows, key):
    return distribution(int(r[key]) for r in rows if r.get(key) not in (None, ""))


def length_table(rows, source=False):
    index = int(source)
    out = {name: metric(rows, fields[index]) for name, fields in FIELDS.items()}
    out["detour"] = distribution(
        int(r[FIELDS["road_walk"][index]]) - int(r[FIELDS["road_manhattan"][index]])
        for r in rows
    )
    return out


def direction_table(rows, source=False):
    def direction(r):
        return (
            ORIENTATION.get(r["storefront_orientation"], "ambiguous")
            if source
            else r["stair_vs_frontage"]
        )

    return {
        d: length_table([r for r in rows if direction(r) == d], source)
        for d in sorted({direction(r) for r in rows})
    }


def route(r):
    if not number(r, "units"):
        return "unfitted"
    if not number(r, "block_open_beds"):
        return "unreached"
    if number(r, "block_strict_beds"):
        return (
            "exterior"
            if number(r, "block_grade_closed_beds")
            and number(r, "clear_upper_columns_above_foot_and_treads") == 4
            else "indoor"
        )
    return "requires_shop" if not number(r, "block_closed_beds") else "other"


def subgroup(rows):
    fitted = [r for r in rows if number(r, "units")]
    exterior = [r for r in rows if route(r) == "exterior"]
    measured = [r for r in exterior if r["block_road_walk"]]
    checked = (
        "bedrooms",
        "bedroom_doors",
        "block_open_beds",
        "block_open_thresholds",
        "block_closed_beds",
        "block_closed_thresholds",
        "block_removed_beds",
        "block_removed_thresholds",
        "block_strict_beds",
        "block_strict_thresholds",
        "block_private_closed_beds",
        "block_no_stairs_beds",
        "block_stock_bypass",
        "block_curb_no_road_open_beds",
        "block_curb_no_road_strict_beds",
    )
    return {
        "shops": len(rows),
        "dwellings": sum(number(r, "units") for r in rows),
        "controls": {k: sum(number(r, k) for r in fitted) for k in checked},
        "observed_access": dict(Counter(map(route, rows))),
        "exterior_orientations": dict(
            Counter(r["stair_vs_frontage"] for r in exterior)
        ),
        "exterior_first_private_room": dict(
            Counter(r["upper_first_room"] for r in exterior)
        ),
        "exterior_measured": len(measured),
        "prescribed_resident_route_visits_road": sum(
            number(r, "resident_path_road_cells") > 0 for r in fitted
        ),
        "prescribed_resident_route_crosses_opposite_banks": sum(
            number(r, "resident_path_opposite_bank_crossings") > 0 for r in fitted
        ),
        "exterior_lengths": length_table(measured),
        "exterior_by_orientation": direction_table(measured),
        "nearest_road_side_including_ties": dict(
            Counter(r["block_nearest_sides"] for r in measured)
        ),
        "another_street_strictly_shorter_than_front": sum(
            int(r["block_road_walk"]) < int(r["block_front_walk"])
            for r in measured
            if r["block_front_walk"]
        ),
        "front_street_unreachable": sum(not r["block_front_walk"] for r in measured),
        "depth_at_least_9_road_at_most_3": sum(
            number(r, "block_signed_depth") >= 9 and number(r, "block_road_walk") <= 3
            for r in measured
        ),
        "sales_to_toe_has_no_road_free_walk": sum(
            not r["block_sales_road_free"] for r in measured
        ),
        "stepping_on_road_shortens_sales_walk": sum(
            int(r["block_sales_road_free"]) > int(r["block_sales_walk"])
            for r in measured
            if r["block_sales_road_free"]
        ),
        "gallery_cells": metric(exterior, "upper_gallery_area"),
        "gallery_to_flat": metric(exterior, "landing_to_unit_door"),
        "unique_fitted_shapes": {
            k: len({r[k] for r in fitted})
            for k in ("grade_partition", "upper_partition", "partition", "portal_graph")
        },
        "neighbor_repeats": neighbor_counts(rows),
    }


def summarize(rows, pairs, windows, shipped):
    out = {
        "window_count": len(windows),
        "area_km2": round(len(windows) * 0.16, 2),
        "seeds": sorted({int(p[0]) for p in windows}),
        "sampling": "Eight fixed 400 by 400 metre windows per tier per seed. Addresses are matched across versions. Development and held-out totals are separate. Statewide use shares require area weighting.",
        "walks": "Each block includes eight metres past each street centerline. Origin roads are physical grade road/bridge components continuing out of that frame. Exterior walks allow unowned passable ground plus the tested shop's furnished circulation, with every grade door closed. Road-free walks start on pavement beside a connected road and exclude all carriageway cells.",
        "street_sides": "Sides are reported from inside facing the sales frontage. Road tiles within eight metres of a block boundary need at least 17 continuous road cells along that axis to represent its street. Intersections can tie. Other connected roads are unclassified; the shortest overall walk includes them.",
        "source_scope": "The six supplied-map lanes serve an upstairs bedroom in a two-storey sales/food property. Each supplies a measured distance and direction. The matching tolerance below is two metres on each sorted footprint side. Support counts describe these generated regions.",
        "source_two_storey": {
            "lanes": len(shipped),
            "by_orientation": direction_table(shipped, True),
            "lengths": length_table(shipped, True),
            "rows": shipped,
        },
    }
    for v, data in rows.items():
        out[v] = {
            "all": subgroup(data),
            "development": subgroup([r for r in data if int(r["seed"]) in DEVELOPMENT]),
            "held_out": subgroup([r for r in data if int(r["seed"]) in HELD_OUT]),
            "by_tier": {
                tier: subgroup([r for r in data if r["tier"] == tier]) for tier in TIERS
            },
        }
        exterior_rows = [
            r for r in data if route(r) == "exterior" and r["block_road_walk"]
        ]
        samples = []
        for src in shipped:
            short, long = sorted(src["grade_width_depth"])
            subset = []
            for r in exterior_rows:
                a, b = sorted((int(r["facade"]), int(r["depth"])))
                if (
                    r["stair_vs_frontage"]
                    == ORIENTATION.get(src["storefront_orientation"])
                    and abs(a - short) <= 2
                    and abs(b - long) <= 2
                ):
                    subset.append(r)
            samples.append(
                {
                    "source_sides_m": [short, long],
                    "source_direction": src["storefront_orientation"],
                    "source_road_walk_m": src["grade_to_road_steps"],
                    "within_2_m_both_sides_and_same_direction": len(subset),
                    "generated": length_table(subset),
                }
            )
        out[v]["source_conditioned_by_sorted_dimensions_and_orientation"] = samples
    by_version = list(pairs)
    pairs = [
        (r, by_version[1][k]) for k, r in by_version[0].items() if number(r, "units")
    ]
    exterior = [(r, s) for r, s in pairs if route(r) == route(s) == "exterior"]
    moved = [(r, s) for r, s in exterior if r["partition"] != s["partition"]]
    out["paired"] = {
        "access_changes": dict(Counter(f"{route(r)} to {route(s)}" for r, s in pairs)),
        "changed_plan": {
            k: sum(r[k] != s[k] for r, s in pairs)
            for k in ("grade_partition", "upper_partition", "partition", "portal_graph")
        },
        "changed_exterior_plans": len(moved),
        "changed_exterior_orientations": dict(
            Counter(
                r["stair_vs_frontage"] + " to " + s["stair_vs_frontage"]
                for r, s in moved
            )
        ),
        "changed_exterior_matched_old": subgroup([r for r, _ in moved]),
        "changed_exterior_matched_new": subgroup([s for _, s in moved]),
        "changed_exterior_length_deltas": {
            k: distribution(
                int(s[cols[0]]) - int(r[cols[0]])
                for r, s in moved
                if r[cols[0]] and s[cols[0]]
            )
            for k, cols in FIELDS.items()
        },
    }
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--transverse", action="store_true", help="Compare v34/v35 in supply-anchored windows")
    parser.add_argument("paired_csv_dir", type=Path)
    parser.add_argument("source_report", type=Path)
    parser.add_argument("report", type=Path)
    args = parser.parse_args()
    rows, windows, pairs = read_pairs(args.paired_csv_dir, (34, 35) if args.transverse else (33, 34))
    shipped = json.loads(args.source_report.read_text(encoding="utf-8-sig"))[
        "two_storey_approaches"
    ]
    result = summarize(rows, pairs, windows, shipped)
    if args.transverse:
        result["sampling"] = (
            "Eight fixed 400 by 400 metre windows per tier per seed. The unchanged stock location "
            "determines inclusion and pairing when the sales entrance moves. Development and "
            "held-out results are separate. Regional use shares require area weighting."
        )
        for name, seeds in [("all", None), ("held_out", HELD_OUT), ("development", DEVELOPMENT)]:
            courts = [
                r for r in rows[35] if number(r, "transverse_court")
                and (seeds is None or int(r["seed"]) in seeds)
            ]
            setbacks = [r for r in courts if number(r, "front_setback_m") > 0]
            result[35][name]["new_courts"] = {
                "sites": len(courts),
                "setback_sites": len(setbacks),
                "deep_and_three_from_road": sum(
                    number(r, "block_signed_depth") >= 9 and number(r, "block_road_walk") == 3
                    for r in courts
                ),
                "setbacks": metric(setbacks, "front_setback_m"),
                "setback_road_to_sales": metric(setbacks, "block_road_sales"),
                "released_front_cells": sum(number(r, "released_front_cells") for r in courts),
                "clear_floor_cells_reached_from_either_entry": sum(number(r, "court_floor_clear_cells") for r in courts),
                "fixture_working_sides_reached": sum(number(r, "court_fixture_working_sides") for r in courts),
                "approaches": length_table(courts),
            }
    args.report.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
