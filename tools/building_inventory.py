"""Summarize baked interior geometry without exporting any individual layout."""

import argparse
from collections import Counter, defaultdict
from hashlib import blake2b
import io
import json
from pathlib import Path
from statistics import median
import struct


CHUNK_TILES = 8
CELL_TILES = 32 * CHUNK_TILES
SERVICE_LABELS = {"bathroom_or_wc": ("bathroom", "wc"), "kitchen": ("kitchen",)}


def read_ints(source, count=1):
    return struct.unpack(f"<{count}i", source.read(count * 4))


def read_count(source, item_min_bytes):
    (count,) = read_ints(source)
    if not 0 <= count <= (source.getbuffer().nbytes - source.tell()) // item_min_bytes:
        raise ValueError("invalid record count")
    return count


def read_line(source):
    line = source.readline()
    if not line.endswith(b"\n"):
        raise ValueError("unterminated header string")
    return line.rstrip(b"\r\n")


def read_buildings(path, *, normalize_names=True):
    source = io.BytesIO(path.read_bytes())
    if source.read(4) != b"LOTH" or read_ints(source) != (1,):
        raise ValueError("expected LOTH version 1")
    for _ in range(read_count(source, 1)):
        read_line(source)
    width, height, low, high = read_ints(source, 4)
    if (width, height) != (CHUNK_TILES, CHUNK_TILES) or low > high:
        raise ValueError("unexpected chunk dimensions or level range")

    rooms = []
    for _ in range(read_count(source, 13)):
        label = read_line(source).decode("utf-8", errors="surrogateescape")
        if normalize_names:
            label = label.casefold()
        (level,) = read_ints(source)
        rectangles = tuple(read_ints(source, 4) for _ in range(read_count(source, 16)))
        if any(w <= 0 or h <= 0 for _, _, w, h in rectangles):
            raise ValueError("nonpositive room dimensions")
        source.seek(12 * read_count(source, 12), io.SEEK_CUR)
        rooms.append((label, level, rectangles, not low <= level <= high))

    references = set()
    for _ in range(read_count(source, 4)):
        indices = read_ints(source, read_count(source, 4))
        if any(index < 0 or index >= len(rooms) or index in references for index in indices):
            raise ValueError("invalid or repeated room reference")
        if len(indices) != len(set(indices)):
            raise ValueError("repeated room within building")
        references.update(indices)
        yield [rooms[index] for index in indices]
    if len(references) != len(rooms) or len(source.read()) != 1024:
        raise ValueError("unexpected room ownership or header trailer")


def row_mask(rectangles):
    """Return the exact union as sorted, disjoint half-open horizontal runs."""
    rows = defaultdict(list)
    for x, y, width, height in rectangles:
        for row in range(y, y + height):
            rows[row].append((x, x + width))
    runs = []
    for row, spans in sorted(rows.items()):
        spans.sort()
        start, end = spans[0]
        for left, right in spans[1:]:
            if left > end:
                runs.append((row, start, end))
                start, end = left, right
            else:
                end = max(end, right)
        runs.append((row, start, end))
    return tuple(runs)


def area(mask):
    return sum(right - left for _, left, right in mask)


def intersection_area(lower, upper):
    """Count shared XY tiles in two sorted, disjoint row masks."""
    overlap = 0
    first = iter(lower)
    second = iter(upper)
    a = next(first, None)
    b = next(second, None)
    while a is not None and b is not None:
        ay, left_a, right_a = a
        by, left_b, right_b = b
        if ay == by:
            overlap += max(0, min(right_a, right_b) - max(left_a, left_b))
        if (ay, right_a) <= (by, right_b):
            a = next(first, None)
        else:
            b = next(second, None)
    return overlap


def coverage_bounds(coverage):
    runs = [run for mask in coverage.values() for run in mask]
    left = min(left for _, left, _ in runs)
    right = max(right for _, _, right in runs)
    top = min(y for y, _, _ in runs)
    bottom = max(y for y, _, _ in runs)
    return left, top, right, bottom + 1


def crosses_grid_boundary(bounds, pitch):
    left, top, right, bottom = bounds
    return left // pitch != (right - 1) // pitch or top // pitch != (bottom - 1) // pitch


def inset_kind(lower, upper):
    """Identify upper coverage equal to clipping the lower mask to new bounds."""
    bounds = coverage_bounds({0: upper})
    left, top, right, bottom = bounds
    clipped = tuple(
        (y, max(left, start), min(right, end))
        for y, start, end in lower
        if top <= y < bottom and max(left, start) < min(right, end)
    )
    if clipped != upper:
        return "interior_or_mixed_change"
    changed_edges = sum(a != b for a, b in zip(coverage_bounds({0: lower}), bounds))
    return "single_edge_inset" if changed_edges == 1 else "multi_edge_inset"


def transform(rectangles, swap, reflect_x, reflect_y):
    for x, y, width, height in rectangles:
        if swap:
            x, y, width, height = y, x, height, width
        yield (-x - width if reflect_x else x, -y - height if reflect_y else y, width, height)


def digest(value):
    return blake2b(ascii(value).encode("ascii"), digest_size=16).digest()


def fingerprints(floors):
    """Canonicalize stack geometry and labeled room placement under XY symmetries."""
    shell_candidates = []
    room_candidates = []
    labeled_candidates = []
    for swap, flip_x, flip_y in ((i & 1, i & 2, i & 4) for i in range(8)):
        transformed = [
            (level, [(label, tuple(transform(room, swap, flip_x, flip_y))) for label, room in rooms])
            for level, rooms in sorted(floors.items())
        ]
        origin_x = min(x for _, rooms in transformed for _, room in rooms for x, _, _, _ in room)
        origin_y = min(y for _, rooms in transformed for _, room in rooms for _, y, _, _ in room)
        shells = []
        partitions = []
        labeled_partitions = []
        for level, rooms in transformed:
            shifted = [
                tuple((x - origin_x, y - origin_y, w, h) for x, y, w, h in room)
                for _, room in rooms
            ]
            masks = [row_mask(room) for room in shifted]
            shells.append((level, row_mask(rect for room in shifted for rect in room)))
            partitions.append((level, tuple(sorted(masks))))
            labeled_partitions.append((level, tuple(sorted(
                (mask, label) for mask, (label, _) in zip(masks, rooms)
            ))))
        shell_candidates.append(tuple(shells))
        room_candidates.append(tuple(partitions))
        labeled_candidates.append(tuple(labeled_partitions))
    return tuple(digest(min(candidates)) for candidates in (
        shell_candidates, room_candidates, labeled_candidates
    ))


def frequency_summary(frequencies):
    return {
        "unique_patterns": len(frequencies),
        "singleton_patterns": sum(count == 1 for count in frequencies.values()),
        "records_in_repeated_patterns": sum(count for count in frequencies.values() if count > 1),
        "largest_repeat_group": max(frequencies.values(), default=0),
    }


def ground_area_band(size):
    bands = ((30, "1_to_30"), (80, "31_to_80"), (160, "81_to_160"), (400, "161_to_400"))
    for maximum, band in bands:
        if size <= maximum:
            return band
    return "over_400"


class StoreyInventory:
    """Count matching floors without treating them as whole-building matches."""

    def __init__(self):
        self.coverage = Counter()
        self.partitions = Counter()
        self.partitions_by_coverage = defaultdict(set)
        self.stacks_by_partition = defaultdict(set)

    def record(self, rooms, stack_partition):
        coverage, partition, _ = fingerprints({0: rooms})
        self.coverage[coverage] += 1
        self.partitions[partition] += 1
        self.partitions_by_coverage[coverage].add(partition)
        self.stacks_by_partition[partition].add(stack_partition)
        return coverage, partition

    def summary(self):
        varied_coverage = [
            key for key, group in self.partitions_by_coverage.items() if len(group) > 1
        ]
        shared_partitions = [
            key for key, group in self.stacks_by_partition.items() if len(group) > 1
        ]
        return {
            "storey_records": sum(self.partitions.values()),
            "coverage_patterns": frequency_summary(self.coverage),
            "segmentation_patterns": frequency_summary(self.partitions),
            "coverage_patterns_with_multiple_segmentations": len(varied_coverage),
            "storey_records_with_multiple_segmentations_for_their_coverage": sum(
                self.coverage[key] for key in varied_coverage
            ),
            "segmentations_shared_across_distinct_building_segmentations": len(shared_partitions),
            "storey_records_with_segmentations_shared_across_distinct_building_segmentations": sum(
                self.partitions[key] for key in shared_partitions
            ),
        }


class RoomProgramInventory:
    def __init__(self):
        self.labels = set()
        self.labeled_partitions = Counter()
        self.programs = Counter()
        self.labeled_by_partition = defaultdict(set)
        self.partitions_by_program = defaultdict(set)

    def record(self, floors, partition, labeled_partition):
        program = tuple(
            (level, tuple(sorted(label for label, _ in rooms)))
            for level, rooms in sorted(floors.items())
        )
        for _, labels in program:
            self.labels.update(labels)
        key = digest(program)
        self.programs[key] += 1
        self.labeled_partitions[labeled_partition] += 1
        self.labeled_by_partition[partition].add(labeled_partition)
        self.partitions_by_program[key].add(partition)

    def summary(self, partition_counts):
        varied_partitions = [key for key, group in self.labeled_by_partition.items() if len(group) > 1]
        varied_programs = [key for key, group in self.partitions_by_program.items() if len(group) > 1]
        return {
            "unique_case_folded_indoor_labels": len(self.labels),
            "labeled_partition_patterns": frequency_summary(self.labeled_partitions),
            "programs_by_label_multiset_per_level": frequency_summary(self.programs),
            "partitions_with_multiple_labeled_arrangements": len(varied_partitions),
            "records_in_partitions_with_multiple_labeled_arrangements": sum(
                partition_counts[key] for key in varied_partitions
            ),
            "programs_with_multiple_partitions": len(varied_programs),
            "records_in_programs_with_multiple_partitions": sum(self.programs[key] for key in varied_programs),
        }


def record_service_alignment(lower_rooms, upper_rooms, upper_coverage, totals, same_segmentation):
    """Compare actual overlap to uniform same-area placement inside the upper floor."""
    upper_area = area(upper_coverage)
    for service, labels in SERVICE_LABELS.items():
        lower = row_mask(rect for label, room in lower_rooms if label in labels for rect in room)
        upper = row_mask(rect for label, room in upper_rooms if label in labels for rect in room)
        if not lower or not upper:
            continue
        upper_service_area = area(upper)
        overlap = intersection_area(lower, upper)
        available = intersection_area(lower, upper_coverage)
        metrics = {
            "eligible_pairs": 1,
            "intersecting_pairs": int(overlap > 0),
            "pairs_with_possible_overlap": int(available > 0),
            "shared_tiles": overlap,
            "upper_service_tiles": upper_service_area,
            "expected_shared_tiles_uniform_within_upper_coverage": (
                upper_service_area * available / upper_area
            ),
        }
        totals[service]["all"].update(metrics)
        if not same_segmentation:
            totals[service]["changed_coverage_or_partition"].update(metrics)


def compare_adjacent_above_ground_levels(
    floors, coverage, transitions, insets, upper_pairs, service_alignment
):
    """Compare levels in the same coordinate frame, preserving vertical alignment."""
    highest = max(floors)
    for level in sorted(floors):
        next_level = level + 1
        if level < 0 or next_level not in floors:
            continue
        pair = "ground_to_first_upper" if level == 0 else "upper_to_upper"
        counts = transitions[pair]
        lower, upper = coverage[level], coverage[next_level]
        lower_area, upper_area = area(lower), area(upper)
        is_subset = False
        same_segmentation = False
        if lower != upper:
            counts["different_coverage"] += 1
            overlap = intersection_area(lower, upper)
            is_subset = overlap == upper_area
            if is_subset:
                counts["upper_strict_subset"] += 1
                counts[inset_kind(lower, upper)] += 1
                insets[pair].append(10_000 * (lower_area - upper_area) // lower_area)
            elif overlap == lower_area:
                counts["upper_strict_superset"] += 1
            elif overlap:
                counts["partial_overlap_with_gains_and_losses"] += 1
            else:
                counts["disjoint_coverage"] += 1
        else:
            labeled_partition = sorted((row_mask(room), label) for label, room in floors[level])
            next_labeled_partition = sorted((row_mask(room), label) for label, room in floors[next_level])
            partition = [mask for mask, _ in labeled_partition]
            next_partition = [mask for mask, _ in next_labeled_partition]
            same_segmentation = partition == next_partition
            if same_segmentation:
                counts["same_coverage_and_segmentation"] += 1
                if labeled_partition != next_labeled_partition:
                    counts["same_segmentation_different_label_placement"] += 1
            else:
                counts["same_coverage_different_segmentation"] += 1
        record_service_alignment(
            floors[level], floors[next_level], upper, service_alignment[pair], same_segmentation
        )
        if level > 0:
            position = "terminal" if next_level == highest else "nonterminal"
            upper_pairs[position].append((upper_area / lower_area, is_subset, same_segmentation))


def upper_pair_summary(pairs):
    return {
        "pairs": len(pairs),
        "upper_strict_subset": sum(subset for _, subset, _ in pairs),
        "same_coverage_and_segmentation": sum(same for _, _, same in pairs),
        "median_area_ratio": median(ratio for ratio, _, _ in pairs),
    }


def quantiles(values):
    ordered = sorted(values)
    if not ordered:
        return {}
    return {str(p): ordered[p * (len(ordered) - 1) // 100] for p in (10, 50, 90, 99)}


def audit(map_root, selected_labels=()):
    headers = sorted(map_root.glob("*.lotheader"))
    pack_stems = {path.stem.removeprefix("world_") for path in map_root.glob("world_*.lotpack")}
    if not headers or {p.stem for p in headers} != pack_stems:
        raise ValueError("expected a nonempty set of matched header and payload stems")

    counts = Counter()
    selected_labels = {label.casefold() for label in selected_labels}
    selected_areas = defaultdict(list)
    companion_buildings = Counter()
    level_histogram = Counter()
    contiguous_above_grade = Counter()
    contiguous_room_counts = defaultdict(list)
    broad_coverage = defaultdict(list)
    ground_records = defaultdict(list)
    headers_with_tall_records = Counter()
    shell_patterns = Counter()
    room_patterns = Counter()
    programs = RoomProgramInventory()
    storeys = {band: StoreyInventory() for band in ("below_ground", "ground", "upper")}
    transitions = {pair: Counter() for pair in ("ground_to_first_upper", "upper_to_upper")}
    insets = {pair: [] for pair in transitions}
    service_alignment = {
        pair: {
            service: {"all": Counter(), "changed_coverage_or_partition": Counter()}
            for service in SERVICE_LABELS
        }
        for pair in transitions
    }
    upper_pairs = defaultdict(list)
    rooms_per_building = []
    room_areas = []
    for path in headers:
        try:
            for building in read_buildings(path):
                if selected_labels:
                    indoor_labels = {
                        label for label, _, rects, _ in building if rects and label != "emptyoutside"
                    }
                    if selected_labels.isdisjoint(indoor_labels):
                        continue
                    companion_buildings.update(indoor_labels - selected_labels)
                counts["building_records"] += 1
                floors = defaultdict(list)
                for label, level, rectangles, out_of_range in building:
                    counts["room_records"] += 1
                    counts["room_rectangle_pieces"] += len(rectangles)
                    counts["records_outside_header_level_range"] += out_of_range
                    if label == "emptyoutside":
                        counts["outside_records"] += 1
                        continue
                    counts["indoor_rectangle_pieces"] += len(rectangles)
                    counts["indoor_multi_rectangle_records"] += len(rectangles) > 1
                    counts["indoor_records_outside_header_level_range"] += out_of_range
                    if not rectangles:
                        counts["empty_indoor_records"] += 1
                        continue
                    x0 = min(x for x, _, _, _ in rectangles)
                    y0 = min(y for _, y, _, _ in rectangles)
                    x1 = max(x + w for x, _, w, _ in rectangles)
                    y1 = max(y + h for _, y, _, h in rectangles)
                    size = area(row_mask(rectangles))
                    if label in selected_labels:
                        selected_areas[label].append(size)
                    counts["indoor_nonrectangular_records"] += size != (x1 - x0) * (y1 - y0)
                    room_areas.append(size)
                    floors[level].append((label, rectangles))
                level_histogram[len(floors)] += 1
                if not floors:
                    continue
                rooms_per_building.append(sum(len(rooms) for rooms in floors.values()))
                counts["records_with_indoor_below_ground"] += min(floors) < 0
                coverage = {
                    level: row_mask(rect for _, room in rooms for rect in room)
                    for level, rooms in floors.items()
                }
                if 0 in coverage:
                    consecutive = 1
                    while consecutive in coverage:
                        consecutive += 1
                    contiguous_above_grade[consecutive] += 1
                    contiguous_room_counts[min(consecutive, 6)].append(
                        sum(len(floors[level]) for level in range(consecutive))
                    )
                    if 3 <= consecutive <= 5:
                        broad_coverage["3_to_5"].append(area(coverage[0]))
                    if consecutive >= 6:
                        broad_coverage["6_plus"].append(area(coverage[0]))
                        headers_with_tall_records[path.stem] += 1
                    if consecutive >= 8:
                        broad_coverage["8_plus"].append(area(coverage[0]))
                bounds = coverage_bounds(coverage)
                counts["indoor_building_records_spanning_chunks"] += crosses_grid_boundary(
                    bounds, CHUNK_TILES
                )
                counts["indoor_building_records_spanning_cells"] += crosses_grid_boundary(
                    bounds, CELL_TILES
                )
                if len(floors) > 1:
                    counts["records_with_multiple_indoor_levels"] += 1
                    counts["multilevel_records_with_differing_level_coverage"] += len(set(coverage.values())) > 1
                    compare_adjacent_above_ground_levels(
                        floors, coverage, transitions, insets, upper_pairs, service_alignment
                    )
                shell, partitions, labeled_partition = fingerprints(floors)
                shell_patterns[shell] += 1
                room_patterns[partitions] += 1
                programs.record(floors, partitions, labeled_partition)
                for level, rooms in floors.items():
                    band = "below_ground" if level < 0 else "upper" if level > 0 else "ground"
                    shape, partition = storeys[band].record(rooms, partitions)
                    if level == 0:
                        size_band = ground_area_band(area(coverage[0]))
                        ground_records[size_band].append((len(rooms), 1 in floors, shape, partition))
        except (ValueError, struct.error) as error:
            raise ValueError(f"{path.name}: {error}") from error

    report = {
        "matched_cells": len(headers),
        "counts": counts,
        "indoor_levels_per_building": level_histogram,
        "consecutive_indoor_levels_starting_at_grade": contiguous_above_grade,
        "rooms_on_consecutive_levels_by_storey_count": {
            str(levels) if levels < 6 else "6_plus": {
                "records": len(values), "quantiles": quantiles(values)
            }
            for levels, values in sorted(contiguous_room_counts.items())
        },
        "ground_room_patterns_by_indoor_area_tiles": {
            band: {
                "records": len(records),
                "room_count_quantiles": quantiles([rooms for rooms, _, _, _ in records]),
                "records_with_level_1": sum(upper for _, upper, _, _ in records),
                "records_with_repeated_coverage": sum(
                    storeys["ground"].coverage[shape] > 1 for _, _, shape, _ in records
                ),
                "records_with_repeated_partition": sum(
                    storeys["ground"].partitions[partition] > 1 for _, _, _, partition in records
                ),
            }
            for band, records in ground_records.items()
        },
        "ground_indoor_coverage_tiles_by_consecutive_storeys": {
            band: {"records": len(areas), "area_tiles_quantiles": quantiles(areas)}
            for band, areas in broad_coverage.items()
        },
        "headers_containing_records_with_six_or_more_consecutive_levels": {
            "headers": len(headers_with_tall_records),
            "largest_header_count": max(headers_with_tall_records.values(), default=0),
        },
        "rooms_per_indoor_building_quantiles": quantiles(rooms_per_building),
        "indoor_room_area_tiles_quantiles": quantiles(room_areas),
        "indoor_coverage_patterns": frequency_summary(shell_patterns),
        "indoor_segmentation_patterns": frequency_summary(room_patterns),
        "indoor_room_programs": programs.summary(room_patterns),
        "storey_patterns": {band: inventory.summary() for band, inventory in storeys.items()},
        "adjacent_above_ground_levels": transitions,
        "vertical_service_alignment": {"exact_room_labels": SERVICE_LABELS, **service_alignment},
        "upper_transitions_by_position": {
            position: upper_pair_summary(pairs) for position, pairs in upper_pairs.items()
        },
        "strict_subset_area_loss_basis_points_quantiles": {
            pair: quantiles(losses) for pair, losses in insets.items()
        },
    }
    if selected_labels:
        report["room_selection"] = {
            "exact_labels_any": sorted(selected_labels),
            "matching_rooms": {
                label: {"rooms": len(selected_areas[label]), "area_tiles": quantiles(selected_areas[label])}
                for label in sorted(selected_labels)
            },
            "buildings_containing_each_companion_label": companion_buildings,
        }
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("map_directory", type=Path)
    parser.add_argument("--with-room", action="append", default=[], metavar="LABEL",
                        help="limit building summaries to records containing any given exact room label")
    args = parser.parse_args()
    print(json.dumps(audit(args.map_directory, args.with_room), indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
