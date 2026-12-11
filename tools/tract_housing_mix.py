"""Relate Illinois structure sizes to dwelling density using matched 2024 Census tract geography."""

import argparse
from bisect import bisect_right
from collections import defaultdict
import csv
from io import TextIOWrapper
import json
from pathlib import Path
from zipfile import ZipFile

from housing_structure_stock import BANDS, margin


DENSITIES = (150, 600, 1500, 3000)


def read_tracts(table, gazetteer):
    with gazetteer.open(encoding="utf-8-sig", newline="") as f:
        land = {r["GEOID"]: int(r["ALAND"]) for r in csv.DictReader(f, delimiter="\t")}
    tracts = defaultdict(dict)
    fields = ["ESTIMATE", *(f"Var_Rep{i}" for i in range(1, 81))]
    with ZipFile(table) as archive, archive.open("140/B25024_17.csv") as raw:
        for row in csv.DictReader(TextIOWrapper(raw, encoding="utf-8-sig")):
            if not row["GEOID"]:
                continue
            if row["TBLID"] != "B25024" or not row["GEOID"].startswith("1400000US17"):
                raise ValueError("Unexpected table or state")
            geoid = row["GEOID"].removeprefix("1400000US")
            order = int(row["ORDER"])
            if order in tracts[geoid]:
                raise ValueError(f"Duplicate row for {geoid}")
            tracts[geoid][order] = [int(row[f]) for f in fields]
    if land.keys() != tracts.keys():
        raise ValueError("Tract sets from the Gazetteer and ACS differ")
    for geoid, rows in tracts.items():
        if set(rows) != set(range(1, 12)) or sum(rows[i][0] for i in range(2, 12)) != rows[1][0]:
            raise ValueError(f"Categories do not reconcile for {geoid}")
        area, units = land[geoid], rows[1][0]
        if area == 0 and units:
            raise ValueError(f"Occupied zero-land tract {geoid}")
        yield geoid, area, bisect_right(DENSITIES, units * 1e6 / area if area else 0), rows


def audit(table, gazetteer):
    groups = [defaultdict(lambda: [0] * 81) for _ in range(len(DENSITIES) + 1)]
    areas = [0] * len(groups)
    counts = [0] * len(groups)
    for _, area, group, rows in read_tracts(table, gazetteer):
        areas[group] += area
        counts[group] += 1
        for order, values in rows.items():
            totals = groups[group][order]
            for i, value in enumerate(values):
                totals[i] += value
    result = []
    for i, rows in enumerate(groups):
        denominators = rows[1]
        bands = {}
        for name, orders in BANDS.items():
            totals = [sum(vals) for vals in zip(*(rows[n] for n in orders), strict=True)]
            shares = [100 * n / d for n, d in zip(totals, denominators, strict=True)]
            bands[name] = {"units": totals[0], "share_pct": round(shares[0], 3),
                           "share_moe90_pp_fixed_tracts": round(margin(shares[0], shares[1:]), 3)}
        result.append({"min_units_per_land_km2": (0, *DENSITIES)[i],
                       "max_units_per_land_km2_exclusive": (*DENSITIES, None)[i],
                       "tracts": counts[i], "land_km2": areas[i] / 1e6,
                       "total_units": denominators[0], "bands": bands})
    return {"tracts": sum(counts), "units": sum(r["total_units"] for r in result),
            "groups": result}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("replicate_zip", type=Path)
    parser.add_argument("gazetteer_txt", type=Path)
    args = parser.parse_args()
    print(json.dumps(audit(args.replicate_zip, args.gazetteer_txt), indent=2))
