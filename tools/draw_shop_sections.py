"""Summarize district_inventory --after-hours-pairs and plot against the installed route studies.

Pass a directory of per-seed CSVs, the two installed aggregate JSON reports and the
figure path. --report writes aggregate counts, with paired versions and seed splits.
"""

import argparse
import csv
import json
from collections import Counter, defaultdict
from itertools import pairwise
from pathlib import Path
from statistics import median

import matplotlib

matplotlib.use("Agg")
from matplotlib import pyplot as plt
from matplotlib.patches import Rectangle

TIERS = (
    "metro_core",
    "metro_suburb",
    "regional_center",
    "town_center",
    "village_center",
    "countryside",
)
TIER_LABELS = (
    "Metro core",
    "Suburb",
    "Regional city",
    "Town",
    "Village",
    "Countryside",
)
DEVELOPMENT = {42, 731, 20261117}
HELD_OUT = {31122026, 573114}
PAPER, INK, MUTED = "#fbfaf6", "#183039", "#526169"
COLORS = ["#6a5c92", "#80908d", "#007269"]


def number(row, key):
    return int(row[key]) if row[key] else 0


def window_key(row):
    return row["seed"], row["tier"], row["window_x"], row["window_y"]


def address(row):
    anchor = "supply" if "supply_x" in row else "door"
    return (*window_key(row), row[f"{anchor}_x"], row[f"{anchor}_y"])


def read_pairs(directory, versions=(32, 33)):
    old, new = versions
    rows = {v: [] for v in versions}
    windows = {v: set() for v in versions}
    for path in sorted(directory.glob("*.csv")):
        with path.open(encoding="utf-8-sig", newline="") as handle:
            for row in csv.DictReader(handle):
                version = int(row["version"])
                if row["row"] == "window":
                    key = window_key(row)
                    if key in windows[version]:
                        raise ValueError(f"Duplicate sampled window in {path}")
                    windows[version].add(key)
                elif row["row"] == "shop":
                    rows[version].append(row)
                else:
                    raise ValueError(f"Unknown observation in {path}")
    if not windows[old] or windows[old] != windows[new]:
        raise ValueError("Incomplete matched version windows")
    for seed in {w[0] for w in windows[old]}:
        frequencies = Counter(w[1] for w in windows[old] if w[0] == seed)
        if frequencies != dict.fromkeys(TIERS, 8):
            raise ValueError(
                f"Incomplete six-tier profile for seed {seed}: {frequencies}"
            )
    paired = [{address(r): r for r in rows[v]} for v in versions]
    if paired[0].keys() != paired[1].keys() or any(
        len(mapping) != len(rows[v]) for mapping, v in zip(paired, versions)
    ):
        raise ValueError("Shop addresses disagree or repeat within one window")
    for key, first in paired[0].items():
        second = paired[1][key]
        pinned = ("units", "facing", "storeys") if "supply_x" in first else ("units", "facing", "facade", "depth")
        if any(first[k] != second[k] for k in pinned):
            raise ValueError(
                "Shop frontage or dwelling stock differs across paired versions"
            )
    return rows, windows[old], paired


def observed_route(row):
    if not number(row, "units"):
        return "unfitted"
    if not number(row, "open_beds"):
        return "unresolved"
    if number(row, "strict_exterior_beds"):
        return "exterior"
    if number(row, "strict_indoor_beds"):
        return "indoor"
    if not number(row, "closed_beds"):
        return "requires_shop"
    return "other"


def distribution(values):
    values = sorted(values)
    return (
        {
            "n": len(values),
            "min": values[0],
            "median": median(values),
            "max": values[-1],
        }
        if values
        else {"n": 0}
    )


def neighbor_counts(rows):
    lines = defaultdict(list)
    for r in rows:
        lines[*window_key(r), r["door_y"], r["facing"]].append(r)
    result = Counter(pairs=0)
    for street in lines.values():
        for left, right in pairwise(sorted(street, key=lambda r: int(r["door_x"]))):
            if int(right["door_x"]) - int(left["door_x"]) > 32 or not (
                number(left, "units") and number(right, "units")
            ):
                continue
            result["pairs"] += 1
            for key in (
                "access",
                "portal_graph",
                "partition",
                "grade_partition",
                "upper_partition",
            ):
                result[key] += left[key] == right[key]
            result["physical_route"] += observed_route(left) == observed_route(right)
    return dict(result)


def placement(rows):
    requested = Counter()
    admitted = Counter()
    fallbacks = Counter()
    for r in rows:
        if request := r["candidate"]:
            requested[request] += 1
            if r["access"] == request:
                admitted[request] += 1
            else:
                fallbacks[f"{request} to {r['access']}"] += 1
    return {"candidate": requested, "admitted": admitted, "fallback": fallbacks}


def matched_partitions(old, new):
    by_size = defaultdict(list)
    changes = Counter()
    for address, current in new.items():
        previous = old[address]
        if not number(previous, "units") or not number(current, "units"):
            continue
        size = (number(current, "facade"), number(current, "depth"))
        if size != (number(previous, "facade"), number(previous, "depth")):
            continue
        by_size[size].append(current)
        changed = [
            key
            for key in ("grade_partition", "upper_partition", "portal_graph")
            if current[key] != previous[key]
        ]
        changes[", ".join(changed) or "unchanged"] += 1
    groups = []
    for (width, depth), rows in sorted(
        by_size.items(), key=lambda pair: (-len(pair[1]), pair[0])
    ):
        groups.append(
            {
                "frontage": width,
                "depth": depth,
                "flats": len(rows),
                "unique": {
                    key: len({row[key] for row in rows})
                    for key in (
                        "access",
                        "portal_graph",
                        "partition",
                        "grade_partition",
                        "upper_partition",
                    )
                },
            }
        )
    return {
        "same_dimension_flat_pairs": sum(changes.values()),
        "changes_at_the_same_address": changes,
        "distinct_frontage_depth_pairs": len(groups),
        "v33_counts_by_frontage_and_depth": groups,
    }


def stats(rows):
    fitted = [r for r in rows if number(r, "units")]
    exterior = [r for r in fitted if observed_route(r) == "exterior"]
    for row in exterior:
        if any(
            not row[k]
            for k in (
                "road_to_foot_walk",
                "road_to_shop_outside_walk",
                "exterior_shop_threshold_to_foot",
            )
        ):
            raise ValueError(
                "An exterior route has an incomplete street or shop connection"
            )
        if number(row, "road_to_foot_walk") < number(row, "road_to_foot_manhattan"):
            raise ValueError(
                "A physical road route is shorter than its Manhattan lower bound"
            )
    totals = {
        key: sum(number(r, key) for r in fitted)
        for key in (
            "units",
            "bedrooms",
            "bedroom_doors",
            "open_beds",
            "open_thresholds",
            "closed_beds",
            "closed_thresholds",
            "removed_beds",
            "removed_thresholds",
            "no_grade_doors_beds",
            "strict_indoor_beds",
            "strict_exterior_beds",
            "private_closed_beds",
            "no_stairs_beds",
            "stock_reached_after_its_door_closes",
        )
    }
    expected = {
        "FrontLobby": "indoor",
        "SidePassage": "indoor",
        "ExteriorStair": "exterior",
        "ThroughSales": "requires_shop",
    }
    return {
        "all_shops": len(rows),
        "fitted_shops": len(fitted),
        "records_reaching_a_bedroom": sum(bool(number(r, "open_beds")) for r in fitted),
        "unfitted_shops": len(rows) - len(fitted),
        "totals": totals,
        "access": Counter(r["access"] for r in rows),
        "physical_routes": Counter(map(observed_route, rows)),
        "fitted_without_curb": sum(not number(r, "curbs") for r in fitted),
        "fitted_without_one_complete_four_tile_flight": sum(
            number(r, "flights") != 1 or not number(r, "legal_run") for r in fitted
        ),
        "descriptor_route_disagreements": sum(
            observed_route(r) != expected.get(r["access"]) for r in fitted
        ),
        "unique_geometry": {
            key: len({r[key] for r in fitted})
            for key in (
                "partition",
                "portal_graph",
                "grade_partition",
                "upper_partition",
            )
        },
        "same_frontage_neighbors": neighbor_counts(rows),
        "placement": placement(rows),
        "exterior_geometry": {
            "road_to_foot_steps": distribution(
                number(r, "road_to_foot_walk") for r in exterior
            ),
            "road_to_foot_manhattan": distribution(
                number(r, "road_to_foot_manhattan") for r in exterior
            ),
            "road_to_foot_detour": distribution(
                number(r, "road_to_foot_walk") - number(r, "road_to_foot_manhattan")
                for r in exterior
            ),
            "curb_to_foot_steps": distribution(
                number(r, "exterior_curb_to_foot") for r in exterior
            ),
            "road_to_shop_threshold_outside": distribution(
                number(r, "road_to_shop_outside_walk") for r in exterior
            ),
            "outside_shop_door_to_foot": distribution(
                number(r, "exterior_shop_threshold_to_foot") for r in exterior
            ),
            "foot_depth_from_inside_shop_threshold": distribution(
                number(r, "foot_depth_from_front") for r in exterior
            ),
            "landing_to_private_door_steps": distribution(
                number(r, "landing_to_unit_door") for r in exterior
            ),
            "exterior_upper_component_cells": distribution(
                number(r, "upper_gallery_area") for r in exterior
            ),
            "gallery_width_depth": Counter(
                f"{r['upper_gallery_width']}x{r['upper_gallery_depth']}"
                for r in exterior
            ),
            "stair_vs_frontage": Counter(r["stair_vs_frontage"] for r in exterior),
            "room_inside_private_door": Counter(
                r["upper_first_room"] for r in exterior
            ),
            "foot_and_tread_columns_clear": Counter(
                r["clear_upper_columns_above_foot_and_treads"] for r in exterior
            ),
        },
    }


def summarize(rows, windows, paired):
    all_seeds = {int(w[0]) for w in windows}
    versions = {}
    for v in (32, 33):
        sample = rows[v]
        tiers = {
            tier: stats([r for r in sample if r["tier"] == tier]) for tier in TIERS
        }
        for tier, group in tiers.items():
            area = sum(w[1] == tier for w in windows) * 0.16
            group["nominal_km2"] = area
            group["shop_entrances_per_sampled_km2"] = round(
                group["all_shops"] / area, 4
            )
            group["shop_dwelling_units_per_sampled_km2"] = round(
                group["totals"]["units"] / area, 4
            )
        by_width = {
            str(w): stats([r for r in sample if int(r["facade"]) == w])
            for w in sorted({int(r["facade"]) for r in sample})
        }
        versions[str(v)] = {
            "all": stats(sample),
            "tier": tiers,
            "realized_facade_metres": by_width,
            "development": stats([r for r in sample if int(r["seed"]) in DEVELOPMENT]),
            "held_out": stats([r for r in sample if int(r["seed"]) in HELD_OUT]),
            "seed": {
                str(s): stats([r for r in sample if int(r["seed"]) == s])
                for s in sorted(all_seeds)
            },
        }
    transitions = Counter(
        f"{observed_route(r)} to {observed_route(paired[1][key])}"
        for key, r in paired[0].items()
    )
    return {
        "seeds": sorted(all_seeds),
        "development": sorted(all_seeds & DEVELOPMENT),
        "held_out": sorted(all_seeds & HELD_OUT),
        "matched_windows": len(windows),
        "window_area_km2": 0.16,
        "nominal_area_per_epoch_km2": round(len(windows) * 0.16, 2),
        "matched_shop_window_observations": len(paired[0]),
        "distinct_seed_shop_addresses": len(
            {(r["seed"], r["door_x"], r["door_y"]) for r in rows[32]}
        ),
        "transitions": transitions,
        "matched_partitions": matched_partitions(*paired),
        "versions": versions,
        "method": {
            "sample": "Eight matched 400 x 400 m entrance-based windows per settlement tier per seed. Equal-area sampling weights the six tiers equally. Statewide stock estimates would require geographic weights. All shop entrances, including unfitted ones, enter the denominator.",
            "routing": "Start on walkable regional pavement touching an actual road or bridge. A route can cross a road. Include a two-tile exterior ring and up to 16 tiles on the storefront side, blocking other buildings. Traverse clear floor cells around fixtures, ordinary doors and realized stair links. Closing the sole dwelling's private door tests bedroom privacy. The four-tile stair displacement includes three treads.",
            "threshold": "Count an upper ordinary door adjacent to a clear sleeping-room cell if the curb can reach the door without entering any bedroom first. Sleeping rooms use connected, typed room nodes.",
            "closure": "Block all grade doors touching retail. Independently remove every grade retail cell. The strict path additionally excludes storage. A strict exterior path reaches the foot with all grade doors closed and all four foot/tread columns open overhead. Each sampled building has one stair.",
            "geometry": "Whole-plan typed partition and room graph use dihedral canonical fingerprints. Grade and upper signatures independently use walls, doors and stair openings without room labels. Neighbor pairs are consecutive shops on the same frontage direction and y-coordinate within a window, at most 32 m apart, with both flats fitted.",
            "section": "Measure the exterior upper landing's component while its private doorway is closed. Road-to-foot starts on actual walkable regional road or bridge cells. Street and threshold distance comparisons bar every grade door, sales and storage. Signed foot depth takes the grade shop door's inside square as zero.",
        },
    }


def label(ax, x, y, words, size=11, bold=False, color=INK, **kwargs):
    ax.text(
        x,
        y,
        words,
        fontsize=size,
        fontweight="bold" if bold else "normal",
        color=color,
        va="center",
        **kwargs,
    )


def draw(report, reference, sections, output):
    original = reference["groups"]["all"]
    counts = original["scenarios"]
    base = counts["ordinary_doors_open"]["records_reaching_any_upper_bedroom"]
    v32 = report["versions"]["32"]["all"]
    v33 = report["versions"]["33"]["all"]
    denominators = [
        base,
        v32["records_reaching_a_bedroom"],
        v33["records_reaching_a_bedroom"],
    ]
    results = [
        [
            counts["residential_with_indoor_grade_stairs"][
                "records_reaching_any_upper_bedroom"
            ],
            counts["residential_via_direct_exterior_stairs"][
                "records_reaching_any_upper_bedroom"
            ],
            original["record_classes"]["all_baseline_routes_require_grade_commercial"],
        ],
        *[
            [
                v["physical_routes"].get(k, 0)
                for k in ("indoor", "exterior", "requires_shop")
            ]
            for v in (v32, v33)
        ],
    ]
    fig = plt.figure(figsize=(13.9, 8.0), facecolor=PAPER)
    ax = fig.add_axes((0, 0, 1, 1), xlim=(0, 1), ylim=(0, 1), facecolor=PAPER)
    ax.axis("off")
    label(ax, 0.038, 0.935, "Reaching the flat above the shop", 29, True)
    label(
        ax,
        0.039,
        0.874,
        f"Verified routes from the street   ·   {report['matched_windows']} paired settlement windows   ·   "
        f"{len(report['seeds'])} generated worlds",
        13,
        color=MUTED,
    )
    label(ax, 0.039, 0.778, "Which route reaches a bedroom?", 17, True)
    label(
        ax,
        0.039,
        0.735,
        "Share of buildings with a verified street-to-bedroom route",
        11,
        color=MUTED,
    )
    xpos = [0.266, 0.372, 0.478]
    for x, name, n, color in zip(
        xpos, ["Installed", "Bevy v32", "Bevy v33"], denominators, COLORS
    ):
        label(ax, x, 0.663, name, 12.1, True, color)
        label(ax, x, 0.624, f"n = {n:,}", 9.6, color=MUTED)
    for i, (y, words) in enumerate(
        zip(
            [0.551, 0.455, 0.359],
            [
                "Indoor residential stair",
                "Exterior residential stair",
                "Needs an open shop",
            ],
        )
    ):
        label(ax, 0.04, y, words, 11.6)
        for j, x in enumerate(xpos):
            share = results[j][i] / denominators[j] if denominators[j] else 0
            ax.add_patch(
                Rectangle(
                    (x, y - 0.032), 0.080, 0.008, facecolor="#e1e3dc", edgecolor="none"
                )
            )
            ax.add_patch(
                Rectangle(
                    (x, y - 0.032),
                    0.080 * share,
                    0.008,
                    facecolor=COLORS[j],
                    edgecolor="none",
                )
            )
            label(ax, x, y + 0.005, f"{share:.1%}", 13.4, True, COLORS[j])
    label(
        ax,
        0.04,
        0.272,
        "Installed routes can overlap. Some surviving routes pass through other room types.",
        9.8,
        color=MUTED,
    )
    ax.plot([0.602, 0.602], [0.26, 0.80], color="#c9d0c9", lw=1)
    label(ax, 0.63, 0.778, "Shops by settlement", 17, True)
    label(
        ax,
        0.63,
        0.735,
        "Matched v33 counts across the sampled windows",
        10.6,
        color=MUTED,
    )
    for x, name in zip([0.794, 0.865, 0.941], ["All shops", "Flats", "Exterior"]):
        label(ax, x, 0.655, name, 10.7, True, ha="right")
    for i, (tier, name) in enumerate(zip(TIERS, TIER_LABELS)):
        y = 0.602 - 0.052 * i
        g = report["versions"]["33"]["tier"][tier]
        label(ax, 0.630, y, name, 10.7)
        for x, val in zip(
            [0.794, 0.865, 0.941],
            [
                g["all_shops"],
                g["fitted_shops"],
                g["physical_routes"].get("exterior", 0),
            ],
        ):
            label(ax, x, y, f"{val:,}", 11, ha="right")
    ax.plot([0.039, 0.948], [0.227, 0.227], color=MUTED, lw=0.8)
    label(ax, 0.04, 0.177, "Two-storey exterior stairs", 14, True)
    src = sections["serving_flights_in_two_storey_properties"]
    gen = v33["exterior_geometry"]
    source_n = src["flight_lanes"]
    gen_n = gen["road_to_foot_steps"]["n"]
    label(
        ax, 0.04, 0.132, f"Installed n={source_n}  ·  v33 n={gen_n:,}", 10, color=MUTED
    )
    metrics = [
        (
            "Road to stair foot",
            src["distributions"]["grade_to_road_steps"]["median"],
            gen["road_to_foot_steps"]["median"],
            "steps",
        ),
        (
            "Outdoor landing area",
            src["distributions"]["upper_outdoor_component_cells"]["median"],
            gen["exterior_upper_component_cells"]["median"],
            "tiles",
        ),
        (
            "Landing to indoor door",
            src["distributions"]["upper_first_entry_steps"]["median"],
            gen["landing_to_private_door_steps"]["median"],
            "steps",
        ),
    ]
    for x, (title, original_value, generated_value, unit) in zip(
        [0.318, 0.551, 0.781], metrics
    ):
        label(ax, x, 0.176, title, 11.7, True)
        label(
            ax,
            x,
            0.131,
            f"{original_value:g}  /  {generated_value:g} {unit}",
            13,
            color=COLORS[2],
            bold=True,
        )
    label(
        ax,
        0.04,
        0.061,
        "Lower comparisons report installed / v33 medians. Windows sample six tiers equally. Room labels measure access and geometry.",
        10,
        color=MUTED,
    )
    fig.savefig(output, dpi=160, facecolor=PAPER, metadata={"Software": "Matplotlib"})
    plt.close(fig)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pairs", type=Path)
    parser.add_argument("installed_access", type=Path)
    parser.add_argument("installed_sections", type=Path)
    parser.add_argument("figure", type=Path)
    parser.add_argument("--report", type=Path)
    opts = parser.parse_args()
    report = summarize(*read_pairs(opts.pairs))
    source = json.loads(opts.installed_access.read_text(encoding="utf-8"))
    sections = json.loads(opts.installed_sections.read_text(encoding="utf-8"))
    draw(report, source, sections, opts.figure)
    if opts.report:
        opts.report.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
