"""Measure the location and neighborhood concentration of Illinois single-unit attached housing."""

import argparse
from collections import defaultdict
import json
from pathlib import Path

from housing_structure_stock import margin
from tract_housing_mix import DENSITIES, read_tracts


def ratio(numerators, denominators):
    shares = [100 * a / b for a, b in zip(numerators, denominators, strict=True)]
    return {"percent": round(shares[0], 3), "moe90_pp": round(margin(shares[0], shares[1:]), 3)}


def summarize(tracts):
    all_units = [sum(tract[2][1][i] for tract in tracts) for i in range(81)]
    attached = [sum(tract[2][3][i] for tract in tracts) for i in range(81)]
    detached = [sum(tract[2][2][i] for tract in tracts) for i in range(81)]
    # Weight neighborhood quantiles by homes, so the median describes the neighborhood
    # of a typical dwelling, including dwellings outside attached housing.
    ordered = sorted((rows[3][0]/rows[1][0], rows[1][0]) for _, _, rows in tracts if rows[1][0])
    quantiles = {}
    running = 0
    for share, homes in ordered:
        running += homes
        for q in (10, 50, 90):
            if q not in quantiles and running * 100 >= q * all_units[0]:
                quantiles[q] = round(100 * share, 3)
    top_attached = 0.0
    remaining = all_units[0] / 10
    for share, homes in reversed(ordered):
        take = min(homes, remaining)
        top_attached += take * share
        remaining -= take
        if remaining == 0:
            break
    return {"tracts": len(tracts), "land_km2": round(sum(t[1] for t in tracts) / 1e6, 3),
            "all_units": all_units[0], "detached_units": detached[0], "attached_units": attached[0],
            "attached_share_of_all": ratio(attached, all_units),
            "attached_share_of_one_unit": ratio(attached, [a+b for a,b in zip(attached,detached,strict=True)]),
            "tract_share_percentiles_weighted_by_all_units": quantiles,
            "attached_units_in_top_tenth_of_all_units_pct": round(100*top_attached/attached[0], 3)}


def audit(table, gazetteer):
    bands = defaultdict(list)
    all_tracts = []
    for geoid, area, group, rows in read_tracts(table, gazetteer):
        entry = (geoid, area, rows)
        bands[group].append(entry)
        all_tracts.append(entry)
    return {"table": "2020-2024 ACS B25024, Illinois", "counties": len({t[0][:5] for t in all_tracts}),
            "density_breaks_units_per_land_km2": DENSITIES, "state": summarize(all_tracts),
            "density_bands": [summarize(bands[i]) for i in range(len(DENSITIES)+1)]}


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("replicate_zip", type=Path)
    cli.add_argument("gazetteer_txt", type=Path)
    args = cli.parse_args()
    print(json.dumps(audit(args.replicate_zip, args.gazetteer_txt), indent=2))
