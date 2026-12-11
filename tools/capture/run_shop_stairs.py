"""Record a measured exterior or business-dependent street-to-flat route in the installed game."""

import argparse
import json
import time
import uuid
from pathlib import Path

from check_shop_stairs import inspect
from run_hall_lodging import CAPTURE, capture, finish, setup


def itinerary(record, kind):
    exterior = kind in {"exterior", "rear"}
    route = [
        tuple(p)
        for p in (
            record["shop_exterior_to_bed"]
            if exterior
            else record["business_dependent"]["route"]
        )
    ]
    street = tuple(record["route"][0]) if exterior else route[0]
    flights = (
        [(record["foot"], record["landing"])]
        if exterior
        else record["business_dependent"]["flights"]
    )
    thresholds = {
        (tuple(d["from"]), tuple(d["to"]))
        for d in record["thresholds_in_order_of_travel"]
    }
    shops = record["commercial_doors"]
    room_at = {tuple(p): room for p, room in record["rooms_in_order_of_travel"]}
    room = "outside"
    labels = {}
    for p in route:
        room = room_at.get(p, room)
        labels[p] = "outdoor" if room in {"emptyoutside", "outside"} else room
    if len(flights) != 1:
        raise ValueError("Expected one grade-to-upper stair")
    foot, landing = (tuple(p) for p in flights[0])
    bed = route[-1]
    if labels[bed] != "bedroom" or foot not in route or landing not in route:
        raise ValueError("Missing measured bedroom or stair endpoint")
    stages = []
    guard = []

    def add(name, p, *, photo=False, room=None, **actions):
        stage = {
            "name": name,
            "at": tuple(p),
            "room": room or labels.get(tuple(p), "outdoor"),
            **actions,
        }
        if guard:
            stage["closedSales"] = list(guard)
            stage["outdoorGrade"] = exterior
        if photo:
            stage["shot"] = f"{sum('shot' in s for s in stages) + 1:02d}-{name}"
        stages.append(stage)

    add("street", street, photo=True, room="outdoor", observe=True)
    shop_entry = next((p for p in route if any(tuple(a) == p for a, _ in shops)), None)
    if shop_entry is None:
        raise ValueError("No shop entrance on the street route")

    def patrol(path, leg):
        for i in range(1, len(path) - 1):
            previous, point, following = path[i - 1 : i + 2]
            turned = (
                point[0] - previous[0] != following[0] - point[0]
                or point[1] - previous[1] != following[1] - point[1]
            )
            if turned or i % 5 == 0:
                add(f"pavement-{leg}-{i}", point, room="outdoor")

    for i, leg in enumerate(record["closure_patrol"], 1):
        patrol(leg["path"], i)
        outside, inside = leg["path"][-1], leg["inside"]
        add(f"close-storefront-{i}", outside, room="outdoor", open=inside, close=True)
        guard.append([outside, inside])
    if len(guard) != len(shops):
        raise ValueError("Outdoor visit did not cover the storefront entrances")
    patrol(record["closed_return_to_entry"], "closed")
    add("closed-shop", shop_entry, photo=True, room="outdoor")

    def traverse(points, returning):
        prefix = "return-" if returning else ""
        door_edges = thresholds | {(b, a) for a, b in thresholds}
        ordered = [
            p
            for p in points
            if p not in route[route.index(foot) + 1 : route.index(landing)]
        ]
        for i, p in enumerate(ordered):
            next_point = ordered[i + 1] if i + 1 < len(ordered) else None
            prev = ordered[i - 1] if i else None
            if (
                not exterior
                and not returning
                and next_point
                and (p, next_point) in thresholds
            ):
                guard[:] = [
                    door
                    for door in guard
                    if (tuple(door[0]), tuple(door[1])) != (p, next_point)
                ]
            opening = {"open": next_point} if (p, next_point) in door_edges else {}
            turn = (
                prev
                and next_point
                and p[2] == prev[2] == next_point[2]
                and (p[0] - prev[0], p[1] - prev[1])
                != (next_point[0] - p[0], next_point[1] - p[1])
            )
            if p == foot or p == landing or p == bed:
                name = (
                    "lower-approach"
                    if p == foot
                    else "upper-landing"
                    if p == landing
                    else "bedroom"
                )
                add(prefix + name, p, photo=not returning, support=True, **opening)
            elif (
                opening
                or (prev and labels[prev] != labels[p])
                or turn
                or i == len(ordered) - 1
            ):
                add(f"{prefix}route-{i:02d}", p, **opening)

    start = route.index(shop_entry)
    traverse(route[start:], False)
    traverse(list(reversed(route[start:])), True)
    if kind == "rear":
        patrol(record["entry_to_street"], "home")
    add("back-on-street", street, photo=True, room="outdoor")
    return stages


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("installation", type=Path)
    parser.add_argument(
        "witnesses", type=Path, help="Private route export from shop_stair_sections.py"
    )
    parser.add_argument("kind", choices=("exterior", "business", "rear"))
    parser.add_argument("--map", default="Muldraugh, KY")
    parser.add_argument(
        "--settings",
        required=True,
        type=Path,
        help="Previously accepted installation settings",
    )
    args = parser.parse_args()
    data = json.loads(args.witnesses.read_text(encoding="utf8"))[args.kind]
    stages = itinerary(data, args.kind)
    settings = dict(
        line.split("=", 1)
        for line in args.settings.read_text(encoding="utf-8-sig").splitlines()
        if "=" in line
    )
    terms = settings.get("termsOfServiceVersion", "")
    if not terms.isdecimal() or int(terms) < 1:
        parser.error("Existing options.ini must record the owner's accepted terms")
    project = CAPTURE.parents[1]
    name = f"shop33-{args.kind}-{time.strftime('%Y%m%d-%H%M%S')}-{uuid.uuid4().hex[:6]}"
    run = project / "local/reference/runs" / name
    cache = project / "local/reference/shop-stair-caches" / name
    run.mkdir(parents=True)
    cache.mkdir(parents=True)
    print(run, flush=True)
    setup(run, cache, args.map, stages, terms)
    capture(
        run,
        cache,
        project,
        args.installation.resolve(),
        stages,
        max(240, 12 * len(stages)),
    )
    finish(run, cache, stages, data["header_origin_record"])
    checked = inspect(run)
    (run / "shop-stair-check.json").write_text(
        json.dumps(checked, indent=2) + "\n", encoding="utf8"
    )
    print(f"Confirmed {checked['guarded_stops']} guarded stops", flush=True)


if __name__ == "__main__":
    main()
