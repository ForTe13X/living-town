"""Compare a statewide ACS B25024 replicate file with the generator's housing-unit census."""

import argparse
import csv
import json
from collections import defaultdict
from io import TextIOWrapper
from math import sqrt
from pathlib import Path
from zipfile import ZipFile

BANDS = {
    "single_unit_buildings": (2, 3),
    "two_unit_buildings": (4,),
    "3_to_4_unit_buildings": (5,),
    "5_to_9_unit_buildings": (6,),
    "10_to_19_unit_buildings": (7,),
    "20_to_49_unit_buildings": (8,),
    "50_plus_unit_buildings": (9,),
    "mobile_or_other": (10, 11),
}


def margin(full, replicates):
    return 1.645 * sqrt(4 / len(replicates) * sum((r - full) ** 2 for r in replicates))


def state_stock(source):
    with ZipFile(source) as archive, archive.open("040/B25024.csv") as data:
        rows = {
            int(r["ORDER"]): r
            for r in csv.DictReader(TextIOWrapper(data, encoding="utf-8-sig"))
            if r["GEOID"] == "0400000US17" and r["TBLID"] == "B25024"
        }
    if set(rows) != set(range(1, 12)):
        raise ValueError("Missing Illinois structure category")
    fields = ["ESTIMATE"] + [f"Var_Rep{i}" for i in range(1, 81)]
    denominator = [int(rows[1][key]) for key in fields]
    results = {}
    for band, orders in BANDS.items():
        totals = [sum(int(rows[i][key]) for i in orders) for key in fields]
        shares = [100 * n / d for n, d in zip(totals, denominator, strict=True)]
        results[band] = {
            "units": totals[0],
            "share_pct": round(shares[0], 3),
            "count_moe90": round(margin(totals[0], totals[1:])),
            "share_moe90_pp": round(margin(shares[0], shares[1:]), 3),
        }
    if sum(band["units"] for band in results.values()) != denominator[0]:
        raise ValueError("Structure counts do not reconcile to state total")
    return {
        "units": denominator[0],
        "published_total_moe90": int(rows[1]["MOE"]),
        "bands": results,
    }


def generated_stock(path, version):
    observed = defaultdict(dict)
    with path.open(encoding="utf-8-sig", newline="") as f:
        for r in csv.DictReader(f):
            if r["generator_version"] != str(version) or r["scope"] != "region_total":
                continue
            metric = r["measure"]
            if metric == "declared_dwellings" or metric.startswith("units_in_"):
                seed = int(r["seed"])
                if metric in observed[seed]:
                    raise ValueError(f"Duplicate row for seed {seed} and {metric}")
                observed[seed][metric] = (
                    float(r["estimate"]),
                    float(r["standard_error"]),
                )
    if not observed:
        raise ValueError("Missing generated region totals")
    result = {}
    for seed, metrics in observed.items():
        total, se = metrics.pop("declared_dwellings")
        bins = {
            band: metrics["units_in_" + band]
            for band in BANDS
            if band != "mobile_or_other"
        }
        if abs(sum(u for u, _ in bins.values()) - total) > 0.01:
            raise ValueError("Unit bands do not sum")
        result[seed] = {
            "estimated_units": total,
            "sampling_standard_error": se,
            "bands": {
                band: {
                    "estimated_units": u,
                    "sampling_standard_error": error,
                    "share_pct": round(100 * u / total, 3),
                }
                for band, (u, error) in bins.items()
            },
        }
    return result


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("replicate_zip", type=Path)
    cli.add_argument("stock_csv", type=Path)
    cli.add_argument("--version", type=int, required=True)
    cli.add_argument(
        "--acs-end-year",
        type=int,
        required=True,
        help="Ending year of the downloaded five-year file",
    )
    cli.add_argument("--output", type=Path, required=True)
    args = cli.parse_args()
    result = {
        "state": "Illinois",
        "acs_5year": f"{args.acs_end_year - 4}–{args.acs_end_year}",
        "table": "B25024",
        "reference": state_stock(args.replicate_zip),
        "generator_version": args.version,
        "generated": generated_stock(args.stock_csv, args.version),
    }
    args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
