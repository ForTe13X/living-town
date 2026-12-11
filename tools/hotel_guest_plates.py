"""Measure supported storeys, private suites and vertical reuse in a packed hotel."""

from collections import Counter
from itertools import pairwise
from statistics import median

from attached_home_routes import components, read_edges
from motel_access import GUEST_LABELS, measure_guest


def additional_exits(
    install, map_root, rooms, indoor, labels, pairs, tiles, ambiguous, beds, items
):
    """Measure the supported landing and its reachable neighbors behind each extra door."""
    verified = {indoor[g.entry[0]] for g in pairs}
    extra = sorted(
        (a, b)
        for x, y in tiles.door
        for a, b in ((x, y), (y, x))
        if a in indoor
        and a[2] > 0
        and labels[indoor[a]] in GUEST_LABELS
        and indoor[a] not in verified
        and b not in indoor
    )
    if not extra:
        return {"doors": [], "components": []}
    xs = [p[0] for p in indoor]
    ys = [p[1] for p in indoor]
    left, right = min(xs) - 4, max(xs) + 4
    top, bottom = min(ys) - 4, max(ys) + 4
    floors = sorted({a[2] for a, _ in extra})
    requested = {
        (x, y, z)
        for z in floors
        for x in range(left, right + 1)
        for y in range(top, bottom + 1)
    }
    surroundings, coverage = read_edges(install, map_root, requested)
    outside = (surroundings.supported & requested) - indoor.keys()
    groups = sorted(
        components(outside, surroundings.wall | surroundings.door, {}), key=min
    )
    by_cell = {p: i for i, group in enumerate(groups) for p in group}
    partners = {}
    for x, y in tiles.door:
        for guest, destination in ((x, y), (y, x)):
            if (
                guest in indoor
                and destination in indoor
                and labels[indoor[guest]] in GUEST_LABELS
            ):
                partners.setdefault(indoor[guest], []).append(
                    (labels[indoor[destination]], guest, destination)
                )
    observations = [
        {
            "guest_side": a,
            "other_side": b,
            "guest_label": labels[indoor[a]],
            "other_guest_thresholds": sorted(partners.get(indoor[a], [])),
            "distant_supported_tile": max(
                groups[by_cell[b]],
                key=lambda p: (abs(p[0] - b[0]) + abs(p[1] - b[1]), p),
            )
            if b in by_cell
            else None,
            "packed_solid_floor": b in outside,
            "component": by_cell.get(b),
        }
        for a, b in extra
    ]
    counts = Counter(by_cell[b] for _, b in extra if b in by_cell)
    closed = tiles.wall | tiles.door
    for row in observations:
        inside, outside_point = row["guest_side"], row["other_side"]
        paired = measure_guest(
            indoor[inside],
            rooms,
            indoor,
            labels,
            ambiguous,
            tiles,
            closed,
            beds,
            items,
            lambda p: labels[indoor[p]] if p in indoor else "outside",
            balcony_exit=(inside, outside_point),
        )
        row["bed"] = paired.bed
        row["verified_supported_private_bath_area"] = paired.bath_area
        row["verified_hall_threshold"] = (
            paired.entry if paired.approach in {"hall", "hallway"} else None
        )
    reached = []
    for i in sorted(counts):
        group = groups[i]
        reached.append(
            {
                "component": i,
                "level": min(group)[2],
                "guest_doors": counts[i],
                "supported_cells": len(group),
                "bounding_box": extent(group),
                "reaches_sample_border": any(
                    x in (left, right) or y in (top, bottom) for x, y, _ in group
                ),
            }
        )
    return {
        "doors": observations,
        "components": reached,
        "packed_coverage": dict(coverage),
    }


def extent(points):
    return [max(p[i] for p in points) - min(p[i] for p in points) + 1 for i in (0, 1)]


def span(values):
    return [min(values), median(values), max(values)] if values else []


def plate_measurements(rooms, indoor, labels, pairs, tiles):
    levels = sorted({p[2] for p in indoor})
    suites = {}
    for guest in pairs:
        owner = indoor[guest.entry[0]]
        cells = rooms[owner]
        baths = {
            indoor[b]
            for a in cells
            for dx, dy in ((1, 0), (0, 1), (-1, 0), (0, -1))
            if (b := (a[0] + dx, a[1] + dy, a[2])) in indoor
            and labels[indoor[b]] == "bathroom"
            and tuple(sorted((a, b))) in tiles.door
        }
        if len(baths) != 1:
            raise ValueError("Verified suite must have one private bath")
        bath = rooms[baths.pop()]
        outline = frozenset(p[:2] for p in cells | bath)
        bath_outline = frozenset(p[:2] for p in bath)
        suites[owner] = guest, outline, bath_outline

    masks = {}
    entries = {}
    result = []
    for level in levels:
        supported = {p for p in indoor if p[2] == level and p in tiles.supported}
        masks[level] = {p[:2] for p in supported}
        counted = [
            (g, polygon, b) for g, polygon, b in suites.values() if g.level == level
        ]
        entries[level] = {g.entry[0][:2]: (g, outline, b) for g, outline, b in counted}
        signatures = Counter(g.signature for g, _, _ in counted)
        result.append(
            {
                "level": level,
                "supported_labeled_interior": len(supported),
                "supported_bounding_box": extent(supported) if supported else [],
                "supported_by_room_label": dict(
                    Counter(labels[indoor[p]] for p in supported)
                ),
                "verified_suites": len(counted),
                "verified_suite_total_area": sum(
                    len(polygon) for _, polygon, _ in counted
                ),
                "suite_area_min_median_max": span(
                    [len(polygon) for _, polygon, _ in counted]
                ),
                "guest_area_min_median_max": span([g.area for g, _, _ in counted]),
                "bath_area_min_median_max": span([g.bath_area for g, _, _ in counted]),
                "short_dimension_min_median_max": span(
                    [min(g.dimensions) for g, _, _ in counted]
                ),
                "long_dimension_min_median_max": span(
                    [max(g.dimensions) for g, _, _ in counted]
                ),
                "unique_partition_and_edge_signatures": len(signatures),
                "largest_repeated_partition_count": max(signatures.values(), default=0),
                "unique_selected_furnishing_count_patterns": len(
                    {g.items for g, _, _ in counted}
                ),
            }
        )

    transitions = []
    for lower, upper in pairwise(levels):
        a, b = entries[lower], entries[upper]
        common = a.keys() & b.keys()
        same_polygon = {p for p in common if a[p][1] == b[p][1]}
        same_bath = {p for p in same_polygon if a[p][2] == b[p][2]}
        transitions.append(
            {
                "lower": lower,
                "upper": upper,
                "support_kept": len(masks[lower] & masks[upper]),
                "support_lost": len(masks[lower] - masks[upper]),
                "support_added": len(masks[upper] - masks[lower]),
                "guest_entries_at_same_xy": len(common),
                "same_entry_and_suite_outline": len(same_polygon),
                "same_entry_outline_and_bath": len(same_bath),
                "same_entry_outline_and_bath_with_changed_furnishing_counts": sum(
                    a[p][0].items != b[p][0].items for p in same_bath
                ),
            }
        )
    return {
        "storeys": result,
        "adjacent_storeys_in_common_world_coordinates": transitions,
    }
