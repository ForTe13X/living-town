"""Synthetic invariance and mismatch-count checks; no installation required."""

import csv
import io
import unittest

from hotel_segmentation import Registry, analyze, compare, effect, read_plan


def plan(
    registry,
    *,
    inward=(0, 1),
    anchor=(10, -17),
    mirror=(),
    paint=False,
    replace_door=False,
    pane="Window",
    reverse_stair=False,
    program="Grand",
):
    output = io.StringIO()
    fields = [
        "record",
        "level",
        "x",
        "y",
        "to_x",
        "to_y",
        "label",
        "index",
        "anchor_x",
        "anchor_y",
        "value",
    ]
    writer = csv.DictWriter(output, fields, delimiter="\t")
    writer.writeheader()
    ox, oy = anchor
    dx, dy = inward

    def world(z, x, y):
        u = 5 - x if z in mirror else x
        return ox + (u - 3) * abs(dy) + y * dx, oy + (u - 3) * abs(dx) + y * dy

    def record(kind, z, xy, label, to=None, **other):
        x, y = world(z, *xy)
        row = dict(record=kind, level=z, x=x, y=y, label=label, **other)
        if to is not None:
            row["to_x"], row["to_y"] = world(z, *to)
        writer.writerow(row)

    writer.writerow(
        {
            "record": "site",
            "level": 0,
            "x": ox,
            "y": oy,
            "to_x": dx,
            "to_y": dy,
            "label": "Hotel",
            "value": program,
        }
    )
    for z in range(2):
        for y in range(3):
            for x in range(6):
                role = "Opening" if (x, y) == (4, 0) else "Hall"
                if paint and (x, y) == (2, 1):
                    role = "Lounge"
                record("cell", z, (x, y), role)
        record("edge", z, (0, 1), "Wall" if replace_door else "Door", (1, 1))
        record("edge", z, (4, 0), pane, (5, 0))
        record("edge", z, (2, 2), "Wall", (2, 3))
        record("prop", z, (5, 2), "Table" if paint else "Chair")
    line = list(range(5))
    if reverse_stair:
        line.reverse()
    record("stair", 0, (line[0], 1), "Flight", (line[4], 1), index=3, value=1)
    for step, u in enumerate(line[1:4]):
        record("tread", 0, (u, 1), "Tread", index=3, value=step)
    output.seek(0)
    return read_plan(output, registry, "synthetic")


class HotelSegmentation(unittest.TestCase):
    def test_orientations_reflections_and_translations(self):
        registry = Registry()
        sites = [plan(registry)]
        for inward in ((0, 1), (1, 0), (0, -1), (-1, 0)):
            sites.append(
                plan(
                    registry,
                    inward=inward,
                    anchor=(-229, 114),
                    mirror=(0, 1),
                    pane="Wall",
                )
            )
        result = analyze(sites)
        self.assertEqual(result["unorderedPairs"], 10)
        self.assertEqual(
            result["exactClasses"]["stack"]["labelledWithStairs"]["distinct"], 1
        )
        self.assertEqual(
            result["pairwise"]["wholeStack"]["all"]["observedProbability"]["physical"][
                "exact"
            ],
            1,
        )

    def test_retyped_room_and_barrier_count_once(self):
        registry = Registry()
        a = plan(registry)
        b = plan(registry, mirror=(0, 1), paint=True, replace_door=True)
        obs = effect([compare(a.floors[0][0], m) for m in b.floors[0]])
        self.assertEqual(obs.changed_physical_positions, 1)
        self.assertAlmostEqual(obs.physical, 1 / 21)
        self.assertAlmostEqual(obs.labelled, 2 / 21)
        self.assertEqual(obs.cell_support, 0)
        self.assertAlmostEqual(obs.all_boundaries, 1 / 3)
        self.assertAlmostEqual(obs.interior_partitions, 1 / 2)
        self.assertAlmostEqual(obs.use_on_shared_support, 1 / 17)

    def test_pair_weights_and_nearest_program_ties(self):
        registry = Registry()
        sites = [
            plan(registry),
            plan(registry, replace_door=True),
            plan(registry, program="BroadSuites"),
            plan(registry, paint=True, program="CornerWings"),
        ]
        result = analyze(sites)
        self.assertEqual(result["pairComposition"]["sameProgram"]["pairs"], 1)
        self.assertEqual(result["pairComposition"]["differentProgram"]["pairs"], 5)
        self.assertEqual(
            result["pairwise"]["0"]["all"]["observedProbability"]["physical"]["exact"],
            0.5,
        )
        self.assertEqual(
            result["nearestNeighbor"]["0"]["closestProgramCounts"],
            {"differentProgram": 1, "tied": 1},
        )

    def test_stack_uses_one_reflection_and_retains_flight_direction(self):
        registry = Registry()
        a, b = plan(registry), plan(registry, mirror=(1,))
        mixed = analyze([a, b])
        self.assertEqual(mixed["exactClasses"]["floors"][1]["physical"]["distinct"], 1)
        self.assertEqual(mixed["exactClasses"]["stack"]["physical"]["distinct"], 2)
        self.assertGreater(
            mixed["pairwise"]["wholeStack"]["all"]["distance"]["physical"]["min"], 0
        )
        adjacent = mixed["adjacentStoreysWithinSites"]["0->1"]
        self.assertEqual(
            adjacent["sameAlignment"]["observedProbability"]["physical"]["exact"], 0.5
        )
        self.assertEqual(
            adjacent["allowReflection"]["observedProbability"]["physical"]["exact"], 1
        )
        stairs = analyze([a, plan(registry, reverse_stair=True)])["exactClasses"][
            "stack"
        ]
        self.assertEqual(stairs["physical"]["distinct"], 1)
        self.assertEqual(stairs["physicalWithStairs"]["distinct"], 2)


if __name__ == "__main__":
    unittest.main()
