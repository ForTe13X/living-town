"""Compare generated lodging site counts with Illinois CBP and USFA tabulations."""

import argparse
import csv
import hashlib
import io
import json
import statistics
import zipfile
from collections import Counter, defaultdict
from pathlib import Path


def measure(cbp, usfa, sites):
    with zipfile.ZipFile(cbp) as archive, archive.open("cbp23st.txt") as raw:
        establishments = [
            int(r["est"])
            for r in csv.DictReader(io.TextIOWrapper(raw, encoding="ascii"))
            if (r["fipstate"], r["naics"], r["lfo"]) == ("17", "721110", "-")
        ]
    if len(establishments) != 1:
        raise ValueError("Expected a single Illinois all-legal-forms CBP row")

    with usfa.open(encoding="utf-8-sig", newline="") as src:
        listed = [r for r in csv.DictReader(src) if r["State"] == "Illinois"]
    ids = [r["Fema ID"] for r in listed]
    if "" in ids or len(ids) != len(set(ids)):
        raise ValueError("Missing or duplicate Illinois USFA property ID")
    heights = Counter(
        r["Stories"] for r in listed if r["Property type"] == "Hotel/Motel"
    )

    worlds = defaultdict(Counter)
    seen = set()
    with sites.open(encoding="utf-8-sig", newline="") as src:
        for r in csv.DictReader(src):
            site = (r["seed"], r["entrance_x"], r["entrance_y"])
            if site in seen:
                raise ValueError(f"Duplicate generated reception at {site}")
            seen.add(site)
            worlds[r["seed"]][r["context"]] += 1
    if not worlds:
        raise ValueError("Expected a generated motel inventory")
    return {
        "sha256": {
            f.name: hashlib.sha256(f.read_bytes()).hexdigest()
            for f in (cbp, usfa, sites)
        },
        "cbp_2023_il_naics_721110_establishments": establishments[0],
        "usfa_il_all_property_types": len(ids),
        "usfa_il_hotel_motel": sum(heights.values()),
        "usfa_il_hotel_motel_by_storeys": dict(sorted(heights.items())),
        "generated_sites_per_world": dict(sorted(worlds.items())),
        "generated_mean_per_world": statistics.mean(c.total() for c in worlds.values()),
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    for key in ("cbp", "usfa", "sites", "output"):
        cli.add_argument(key, type=Path)
    args = cli.parse_args()
    report = measure(args.cbp, args.usfa, args.sites)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf8")
