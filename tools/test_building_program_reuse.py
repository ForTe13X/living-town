import unittest

from building_inventory import fingerprints
from building_program_reuse import Observation, classify, floor_change, summarize_grade


def room(label, x, y, width, height):
    return label, ((x, y, width, height),)


class ProgramReuseTests(unittest.TestCase):
    def test_mirrored_peer_outside_own_district_must_share_room_divisions(self):
        whole = [room("a", 0, 0, 5, 2)]
        divided = [room("a", 0, 0, 1, 2), room("b", 1, 0, 4, 2)]
        rotated = [room("a", 2, 3, 2, 1), room("b", 2, 4, 2, 4)]
        def observation(district, grade):
            return Observation("remainder", district, len(grade), *fingerprints({0: grade}), "no_first_upper")
        samples = [observation((0, 0), divided), observation((0, 0), divided),
                   observation((1, 0), whole)]
        stats = summarize_grade(samples)
        self.assertEqual(stats["shell"]["matched_outside_own_district"]["count"], 3)
        self.assertEqual(stats["partition"]["records_in_repeated_patterns"], 2)
        self.assertEqual(stats["partition"]["matched_outside_own_district"]["count"], 0)
        samples.append(observation((1, 0), rotated))
        self.assertEqual(summarize_grade(samples)["partition"]["matched_outside_own_district"]["count"], 3)

    def test_vertical_translation_changes_plate_even_when_fingerprint_matches(self):
        lower = [room("a", 0, 0, 3, 4)]
        second = [room("b", 1, 0, 3, 4)]
        self.assertEqual(fingerprints({0: lower})[:2], fingerprints({0: second})[:2])
        self.assertEqual(floor_change(lower, second), "changed_partial_overlap")
        divided = [room("b", 0, 0, 1, 4), room("c", 1, 0, 2, 4)]
        self.assertEqual(floor_change(lower, divided), "same_plate_new_partition")
        self.assertEqual(floor_change(lower, [room("b", 0, 0, 3, 4)]), "same_partition")

    def test_overlapping_programs_follow_declared_priority(self):
        floors = {0: [room("grocery", 0, 0, 2, 2), room("kitchen", 2, 0, 2, 2)],
                  1: [room("bedroom", 0, 0, 2, 2), room("kitchen", 2, 0, 2, 2)]}
        self.assertEqual(classify(floors), "sleeping_with_grade_sales_or_food")
        floors[0].pop(0)
        self.assertEqual(classify(floors), "sleeping_with_multiple_kitchens")
        floors[1].append(room("motelroom", 1, 2, 2, 2))
        self.assertEqual(classify(floors), "lodging")


if __name__ == "__main__":
    unittest.main()
