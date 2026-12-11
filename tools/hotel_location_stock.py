"""Compare the Illinois USFA hotel list by city and reported stories with generated hotel sites."""

import argparse
import csv
import hashlib
import json
from collections import Counter, defaultdict
from pathlib import Path
from statistics import mean


def measure(usfa, sites):
    with usfa.open(encoding="utf-8-sig", newline="") as stream:
        properties = [
            r
            for r in csv.DictReader(stream)
            if r["State"] == "Illinois" and r["Property type"] == "Hotel/Motel"
        ]
    ids = [r["Fema ID"] for r in properties]
    if not properties or "" in ids or len(set(ids)) != len(ids):
        raise ValueError(
            "Expected a nonempty Illinois hotel sample with a unique ID per property"
        )
    by_height = defaultdict(Counter)
    all_heights = Counter()
    cities = defaultdict(Counter)
    for prop in properties:
        city = prop["City"].strip().casefold()
        if not city:
            raise ValueError("A property has no city name")
        group = "Chicago" if city == "chicago" else "rest_of_Illinois"
        all_heights[group] += 1
        height = prop["Stories"].strip()
        if height in {"6", "7", "8"}:
            by_height[height][group] += 1
            cities[height][city] += 1
    with sites.open(encoding="utf-8-sig", newline="") as stream:
        rows = list(csv.DictReader(stream))
    addresses = {(r["seed"], r["entrance_x"], r["entrance_y"]) for r in rows}
    if not rows or len(addresses) != len(rows):
        raise ValueError(
            "Expected a nonempty hotel catalogue with one entrance per seeded site"
        )
    worlds = defaultdict(Counter)
    for row in rows:
        worlds[row["seed"]][row["tier"]] += 1
    properties_by_tier = sum(worlds.values(), Counter())
    return {
        "source": "U.S. Fire Administration National Master List. Counts reflect registered "
        "properties approved for federal travelers; unrelated hotel programs are included.",
        "usfa_url": "https://apps.usfa.fema.gov/hotel/",
        "input_sha256": {
            p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in (usfa, sites)
        },
        "city_rule": "Exact case-insensitive trimmed address city Chicago. All other Illinois "
        "address cities, including Chicago suburbs, are in the remainder.",
        "all_illinois_hotel_motel_listings": len(properties),
        "all_reported_heights_by_city": all_heights,
        "city_by_reported_stories": by_height,
        "city_names_by_reported_stories": cities,
        "six_through_eight_by_city": sum(by_height.values(), Counter()),
        "generated_hotels_by_seed_and_settlement_tier": worlds,
        "generated_hotels_by_tier_across_worlds": properties_by_tier,
        "generated_hotels_mean_per_world": mean(v.total() for v in worlds.values()),
        "generated_metro_percent": 100 * properties_by_tier["Metro"] / len(rows),
        "comparability": "The model has seven occupied stories and an eighth stair headhouse "
        "plate. USFA's reported story count does not identify headhouses or "
        "the mixed-use interior program. A synthetic metro settlement is not "
        "the Chicago municipal boundary. The listing is not a census of hotels.",
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("usfa", type=Path, help="USFA National Master List CSV")
    parser.add_argument(
        "sites", type=Path, help="hotels.csv from the hotel_siting example"
    )
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    report = measure(args.usfa, args.sites)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(
        json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )


if __name__ == "__main__":
    main()
