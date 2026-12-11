"""Summarize the Illinois portions of 2020 Census urban areas from the official block file.

The national pipe-delimited file includes all Census-classified urban blocks.
Land area excludes water. A tabulation block may include roads and open land and
need not be enclosed by streets. Urban areas can cross a state boundary.
"""

import argparse
import csv
import json
from collections import defaultdict
from hashlib import sha256
from pathlib import Path
from statistics import quantiles

FIELDS = (
    "STATE|COUNTY|TRACT|BLOCK|GEOID|AREALAND|2020_HOU|2020_POP|2020_UACE|2020_UA_NAME"
)


def percentiles(values):
    if not values:
        return []
    if len(values) == 1:
        return [values[0]] * 3
    cuts = quantiles(values, n=10, method="inclusive")
    return [round(cuts[i], 2) for i in (0, 4, 8)]


def summarize(blocks):
    area = sum(a for a, _, _ in blocks)
    homes = sum(h for _, h, _ in blocks)
    positive = [(a, h) for a, h, _ in blocks if h > 0 and a > 0]
    return {
        "blocks": len(blocks),
        "land_km2": round(area / 1e6, 6),
        "housing_units": homes,
        "population": sum(p for _, _, p in blocks),
        "units_per_land_km2": round(homes * 1e6 / area, 2) if area else None,
        "positive_land_zero_unit_blocks": sum(a > 0 and h == 0 for a, h, _ in blocks),
        "zero_unit_land_km2": round(sum(a for a, h, _ in blocks if h == 0) / 1e6, 6),
        "positive_land_and_units_blocks": len(positive),
        "residential_block_land_m2_p10_50_90": percentiles([a for a, _ in positive]),
        "residential_block_units_p10_50_90": percentiles([h for _, h in positive]),
        "residential_block_units_per_km2_p10_50_90": percentiles(
            [h * 1e6 / a for a, h in positive]
        ),
    }


def read_state(path, state):
    groups, names, seen = defaultdict(list), {}, set()
    digest = sha256()
    with path.open("rb") as source:
        header = source.readline()
        digest.update(header)
        if header.decode("utf-8-sig").strip() != FIELDS:
            raise ValueError("Unexpected Census block columns")
        prefix = state.encode("ascii") + b"|"
        for line in source:
            digest.update(line)
            if not line.startswith(prefix):
                continue
            s, c, t, b, geoid, area, homes, pop, ua, name = (
                line.decode("utf-8").rstrip("\r\n").split("|")
            )
            if geoid != s + c + t + b or geoid in seen:
                raise ValueError(f"Duplicate or inconsistent block ID {geoid}")
            if names.setdefault(ua, name) != name:
                raise ValueError(f"Inconsistent urban area label for {ua}")
            seen.add(geoid)
            values = int(area), int(homes), int(pop)
            if min(values) < 0:
                raise ValueError(f"Negative count on {geoid}")
            groups[ua].append(values)
    if not groups:
        raise ValueError(f"No block records for state {state}")
    ranked = sorted(groups, key=lambda g: (-sum(h for _, h, _ in groups[g]), g))
    bands = {
        "largest": ranked[:1],
        "next_16": ranked[1:17],
        "remainder": ranked[17:],
        "all": ranked,
    }
    return {
        "source_sha256": digest.hexdigest(),
        "state_fips": state,
        "urban_area_count": len(groups),
        "bands_by_in_state_housing_units": {
            key: {
                "urban_areas": len(ids),
                **summarize([v for g in ids for v in groups[g]]),
            }
            for key, ids in bands.items()
        },
        "ranked_areas": [
            {"uace": g, "name": names[g], **summarize(groups[g])} for g in ranked
        ],
    }


def generated_metro(path):
    by_seed = defaultdict(dict)
    with path.open(encoding="utf-8-sig", newline="") as stream:
        for row in csv.DictReader(stream):
            if (
                row["generator_version"] == "21"
                and row["scope"] in {"metro_core", "metro_suburb"}
                and row["measure"] == "declared_dwellings"
            ):
                seed, scope = row["seed"], row["scope"]
                if scope in by_seed[seed]:
                    raise ValueError(f"Duplicate stratum for seed {seed}")
                by_seed[seed][scope] = tuple(
                    float(row[field])
                    for field in ("frame_km2", "estimate", "standard_error")
                )
    if not by_seed:
        raise ValueError("No v21 settlement-frame rows")
    result = {}
    for seed, strata in by_seed.items():
        if strata.keys() != {"metro_core", "metro_suburb"}:
            raise ValueError(f"Incomplete settlement frame for {seed}")
        area = sum(v[0] for v in strata.values())
        units = sum(v[1] for v in strata.values())
        result[seed] = {
            "frame_km2": area,
            "estimated_dwellings": round(units),
            "stratified_sampling_se": round(
                sum(v[2] ** 2 for v in strata.values()) ** 0.5
            ),
            "dwellings_per_frame_km2": round(units / area, 2),
        }
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("blocks", type=Path)
    parser.add_argument("--v21-density", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    report = read_state(args.blocks, "17")
    if args.v21_density:
        report["generated_metro_frame"] = generated_metro(args.v21_density)
    data = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.output:
        args.output.write_text(data, encoding="utf-8")
    else:
        print(data, end="")
