"""Measure ground-floor room connections and furniture in an installed multi-use hotel.

Run with Python and Shapely 2. The JSON contains private map coordinates.
"""

import argparse
import itertools
import json
from collections import Counter, defaultdict
from pathlib import Path

from attached_home_routes import read_edges
from fringe_door_inventory import load_tile_properties, selected_stacks
from hotel_stair_routes import minimum_openings, select_hotel
from mixed_use_inventory import address_rooms, legacy_resolver, offset
from motel_access import DIRECTIONS, boundaries, room_ownership


def furniture_and_obstacles(install, root, positions):
    properties = load_tile_properties(install / "media/tile_definitions")
    stacks = list(selected_stacks(root, positions, Counter()))
    resolver = legacy_resolver(
        install / "projectzomboid.jar", str(install / "jre64/bin/java.exe"), "javac"
    )
    aliases = resolver({name for _, stack in stacks for name in stack})
    displays = defaultdict(set)
    blocked = set()
    for point, stack in stacks:
        for name in stack:
            props = properties.get(aliases.get(name, name), {})
            if (b"solid" in props or b"solidtrans" in props) and not any(
                k in props for k in (b"doorN", b"doorW")
            ):
                blocked.add(point)
            if item := props.get(b"CustomName"):
                displays[point].add(item.decode("utf-8", errors="replace"))
    return displays, blocked


def measure(installation, map_name, record):
    root = installation / "media/maps" / map_name
    key, record_data = select_hotel(root, record)
    owners, labels = address_rooms({key: record_data})
    ground = {p: ids for p, ids in owners.items() if p[2] == 0}
    rooms, indoor, ambiguous = room_ownership(ground, labels)
    positions = set(ground)
    for p in ground:
        positions.update(offset(p, dx, dy) for dx, dy in DIRECTIONS)
    tiles, coverage = read_edges(installation, root, positions)
    furniture, blocked = furniture_and_obstacles(installation, root, positions)
    report = []
    for room, points in sorted(rooms.items()):
        if labels[room] == "emptyoutside":
            continue
        counts = Counter(item for p in points for item in furniture.get(p, ()))
        interfaces = defaultdict(Counter)
        for _, other, edge in boundaries(points):
            if other not in tiles.supported:
                continue
            target = labels[indoor[other]] if other in indoor else "outdoor"
            kind = (
                "door"
                if edge in tiles.door
                else "wall"
                if edge in tiles.wall
                else "open"
            )
            interfaces[target][kind] += 1
        report.append(
            {
                "room": room[-1],
                "role": labels[room],
                "area": len(points),
                "supported": len(points & tiles.supported),
                "ambiguous": room in ambiguous,
                "interfaces": interfaces,
                "named_furniture_squares": counts,
            }
        )
    return report, coverage, (indoor, labels, tiles, furniture, blocked)


def service_tour(indoor, labels, tiles, furniture, blocked):
    def role(point):
        return labels[indoor[point]] if point in indoor else "outdoor"

    safe = set(indoor) & tiles.supported - blocked
    entries = [
        (inside, outside)
        for e in tiles.door
        for inside, outside in (e, e[::-1])
        if role(inside) == "lobby"
        and role(outside) == "outdoor"
        and inside in safe
        and outside in tiles.supported - blocked
    ]

    def destinations(name, furnishings):
        area = {p for p in safe if role(p) == name}
        if not area:
            raise ValueError(f"No walkable squares for {name}")
        anchors = {
            p
            for p in area
            if any(
                furniture.get(offset(p, dx, dy), set()) & furnishings
                for dx, dy in DIRECTIONS
            )
        }
        cx = sum(p[0] for p in area) / len(area)
        cy = sum(p[1] for p in area) / len(area)
        return sorted(
            anchors or area, key=lambda p: ((p[0] - cx) ** 2 + (p[1] - cy) ** 2, p)
        )

    stops = [
        ("lobby", {"Counter", "Desk", "Sofa", "Armchair"}),
        ("bar", {"Bar", "Counter", "Stool"}),
        ("restaurantdining_fancy", {"Table", "Chair"}),
        ("restaurantkitchen_fancy", {"Stove", "Oven", "Sink"}),
    ]
    lobby = destinations(*stops[0])[0]
    access, _ = minimum_openings({lobby}, safe, tiles, ())
    start, street = min(
        ((p, q) for p, q in entries if p in access), key=lambda e: (access[e[0]], e)
    )
    stages = []

    def add(name, point, opening=None, shot=False):
        stage = {"name": name, "at": point, "room": role(point), "observe": True}
        if opening:
            stage["open"] = opening
        if shot:
            stage["shot"] = f"{len(stages) + 1:02}-{name}"
        stages.append(stage)

    add("public-entrance", street, start, True)
    current = start
    spans = []
    add("hotel-vestibule", start, shot=True)
    for name, props in stops:
        costs, parents = minimum_openings({current}, safe, tiles, ())
        target = next(p for p in destinations(name, props) if p in costs)
        path = [target]
        while path[-1] != current:
            path.append(parents[path[-1]])
        path.reverse()
        spans.append(
            {
                "from": role(current),
                "to": name,
                "doors": costs[target][0],
                "walk_steps": costs[target][1],
            }
        )
        last_waypoint = 0
        for index, (a, b) in enumerate(itertools.pairwise(path)):
            if tuple(sorted((a, b))) in tiles.door:
                add(f"door-{len(stages) + 1}", a, b)
                add(f"cross-{len(stages) + 1}", b)
                last_waypoint = index + 1
            elif index + 1 - last_waypoint >= 10 and index + 1 < len(path) - 1:
                add(f"walk-{len(stages) + 1}", b)
                last_waypoint = index + 1
        add(name.split("_")[0], target, shot=True)
        current = target
    service = {p for p in safe if role(p) == "restaurantkitchen_fancy"}
    costs, _ = minimum_openings({current}, service, tiles, ())
    exit_at, yard = min(
        (
            (a, b)
            for edge in tiles.door
            for a, b in (edge, edge[::-1])
            if a in costs and b in tiles.supported - blocked and role(b) == "outdoor"
        ),
        key=lambda pair: (costs[pair[0]], pair),
    )
    add("delivery-door", exit_at, yard, True)
    add("service-yard", yard, shot=True)
    spans.append(
        {
            "from": role(current),
            "to": "outdoor",
            "doors": costs[exit_at][0] + 1,
            "walk_steps": costs[exit_at][1] + 1,
        }
    )
    return stages, spans


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("installation", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--map", default="Muldraugh, KY")
    cli.add_argument("--record", type=int, default=20)
    args = cli.parse_args()
    rooms, coverage, data = measure(args.installation.resolve(), args.map, args.record)
    result = {"record": args.record, "rooms": rooms, "packed_coverage": coverage}
    if args.record == 20:
        result["tour"], result["legs"] = service_tour(*data)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
