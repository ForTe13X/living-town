"""Check the source solids and distributable without Houdini installed."""

import unittest
from collections import Counter
from copy import deepcopy
from functools import cache
from itertools import pairwise

from batch import KIT, pack_parts, unpack_parts
from fittings import catalogue as draw
from gauges import delta, dot, inspect_trundle, intersects, validate
from joinery import FINISHES, cross

# Drawings stay read-only. Each fault injection gets its own metadata.
catalogue = cache(draw)


@cache
def original_parts():
    return unpack_parts(KIT.read_bytes())


def edit_model(name, edit):
    # Send the affected model through the real gauge first. The complete
    # catalogue remains available for attachments and multi-part assemblies.
    parts = original_parts().copy()
    model, geometry = parts.pop(name)
    changed = deepcopy(model)
    edit(changed)
    return pack_parts([(changed, geometry), *parts.values()])


def replace_tray(index, value):
    def modify(m):
        m["trays"][-1][index] = value

    return edit_model("market", modify)


class WorkshopTest(unittest.TestCase):
    def test_dining_chairs_carry_the_cushion_and_two_accessible_grips(self):
        def miss(m):
            m["chair"]["grips"][0][2] = 0

        for name in ("dining", "breakfast_table", "side_chair"):
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "backrest"):
                validate(edit_model(name, miss), catalogue())
        for edit in [
            lambda m: m.pop("chair"),
            lambda m: m["chair"].update(vertex=0, triangle=0),
            lambda m: m["chair"].update(pull=0),
        ]:
            with self.assertRaises(ValueError):
                validate(edit_model("breakfast_table", edit), catalogue())

    def test_appliances_need_a_clear_rectangle_on_the_counter(self):
        # Both edits still pass a check on just the centre and radius.
        def overlap(m):
            m["pads"][0][1] += 65

        def overhang(m):
            m["pads"][1][3] += 80

        for name in ("cold_drawer", "cupboard"):
            for edit, error in [
                (overlap, "Overlapping loads"),
                (overhang, "Unsupported load"),
            ]:
                with (
                    self.subTest(name=name, defect=edit.__name__),
                    self.assertRaisesRegex(ValueError, error),
                ):
                    validate(edit_model(name, edit), catalogue())

    def test_drawers_must_expose_the_loaded_shelf_without_exceeding_reach(self):
        for travel in [
            {"extension": 215},
            {"extension": 370},
            {"rise": 80},
            {"rise": 288, "extension": 0},
            {"grip": [-128, 765, 350]},
        ]:
            with self.subTest(travel=travel), self.assertRaises(ValueError):
                validate(
                    edit_model(
                        "cold_drawer", lambda m, edit=travel: m["slide"].update(edit)
                    ),
                    catalogue(),
                )

    def test_panel_travel_requires_a_clear_shelf_and_attached_handle(self):
        for key, value in [
            ("rise", 100),
            ("rise", 520),
            ("grip", [-95, 1010, 394]),
            ("triangle", 1),
        ]:
            with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                validate(
                    edit_model(
                        "icebox", lambda m, k=key, v=value: m["slide"].update({k: v})
                    ),
                    catalogue(),
                )

    def test_supported_sockets_for_pans_plates_and_hands(self):
        def levitate(m):
            m["pads"][0][2] += 15

        def duplicate(m):
            m["pads"][1] = m["pads"][0]

        def shrink(m):
            m["pads"][0][-1] = 1

        for name, edit in [
            ("cooker", duplicate),
            ("turner", levitate),
            ("spoon", duplicate),
            ("spoon", levitate),
            ("skillet", shrink),
            ("dining", levitate),
            ("breakfast_table", levitate),
            ("place_setting", shrink),
            ("lap_tray", levitate),
        ]:
            with self.assertRaises(ValueError):
                validate(edit_model(name, edit), catalogue())

    def test_glass_and_local_lights_must_match(self):
        lamps = {d.name for d in catalogue() if d.diffusers}
        self.assertTrue(
            {
                "reception",
                "double",
                "single",
                "daybed",
                "basin",
                "compact_suite",
                "stair_light",
            }
            <= lamps
        )

        def drift(m):
            m["lights"][0][1] += 1

        def inflate(m):
            m["lights"][0][5] += 1

        def swap(m):
            m["lights"][0][0] = "task"

        for name, edit in [
            ("reception", drift),
            ("daybed", swap),
            ("stair_light", swap),
            ("single", inflate),
            ("basin", lambda m: m.pop("lights")),
            ("compact_suite", lambda m: m["lights"].append(m["lights"][0])),
        ]:
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "light"):
                validate(edit_model(name, edit), catalogue())

    def test_optional_wall_parts_never_split_the_working_unit(self):
        for name, edit in [
            ("basin", lambda m: m.pop("wall")),
            ("compact_suite", lambda m: m["wall"].update(vertex=1)),
            ("basin", lambda m: m["wall"].update(triangle=m["triangles"])),
            ("single", lambda m: m.update(wall={"vertex": 1, "triangle": 1})),
        ]:
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "assembly"):
                validate(edit_model(name, edit), catalogue())

    def test_water_must_connect_an_outlet_to_a_real_surface(self):
        def detach(m):
            m["jets"][0][3] += 28

        def overlap(m):
            m["jets"][2] = m["jets"][1]

        for name, edit in [
            ("basin", detach),
            ("compact_suite", detach),
            ("rain", overlap),
            ("rain", lambda m: m.pop("jets")),
        ]:
            with self.assertRaises(ValueError):
                validate(edit_model(name, edit), catalogue())

    def test_a_rinse_rail_needs_the_drain_and_all_nine_jets(self):
        def step_back(m):
            m["contact"][3] -= 72

        for edit in (
            step_back,
            lambda m: m["jets"].pop(),
            lambda m: m["jets"][0].__setitem__(3, 112),
            lambda m: m.pop("sill"),
        ):
            with self.subTest(edit=edit), self.assertRaises(ValueError):
                validate(edit_model("rinse_rail", edit), catalogue())

    def test_shower_entry_needs_boot_support_and_a_measured_rim(self):
        def lower(m):
            m["sill"][2] -= 44

        def tighten(m):
            m["sill"][0] = m["contact"][3] + 265

        def shift(m):
            m["contact"][1] += 140

        def truncate(m):
            m["sill"][1] = m["sill"][0]

        for name, edit in [
            ("bath_left", lower),
            ("bath_left", tighten),
            ("bath_right", lambda m: m.pop("sill")),
            ("rain", shift),
            ("rain", lambda m: m.update(sill=[0, 0, 94])),
            ("rain", lambda m: m.update(sill=[394, 469, 94])),
            ("rain", truncate),
            ("compact_suite", lambda m: m.update(sill=[0, 0, 94])),
        ]:
            with self.assertRaises(ValueError):
                validate(edit_model(name, edit), catalogue())

    def test_clear_space_on_the_scale_and_packing_mat(self):
        def under(m):
            m["trays"][0][0] -= 9

        for station in ("intake", "packing"):
            with self.assertRaisesRegex(ValueError, "obstructed|missing support"):
                validate(edit_model(station, under), catalogue())

    def test_projection_onto_actual_controls_is_checked(self):
        with self.assertRaisesRegex(ValueError, "unexpected controls"):
            validate(edit_model("baker", lambda m: m.pop("controls")), catalogue())
        with self.assertRaisesRegex(ValueError, "hand spacing"):
            validate(edit_model("loom", lambda m: m["controls"].reverse()), catalogue())

        def miss(m):
            m["controls"][1][2] += 11

        with self.assertRaisesRegex(ValueError, "control surface"):
            validate(edit_model("mill", miss), catalogue())

    def test_cropped_and_covered_pictures_rejected(self):
        for bounds in ([870, 70, 935, 32], [875, 5, 880, 32], [870, 65, 935, 8]):
            with self.assertRaisesRegex(ValueError, "Unusable picture"):
                validate(
                    edit_model(
                        "projection", lambda m, window=bounds: m.update(picture=window)
                    ),
                    catalogue(),
                )
        with self.assertRaisesRegex(ValueError, "unexpected picture"):
            validate(edit_model("projection", lambda m: m.pop("picture")), catalogue())

    def test_hovering_seat_and_missing_pillow_contact_rejected(self):
        def hover(m):
            m["contact"][2] += 20

        with self.assertRaisesRegex(ValueError, "Unusable sit"):
            validate(edit_model("cinema", hover), catalogue())
        with self.assertRaisesRegex(ValueError, "Missing pillow contact"):
            validate(edit_model("double", lambda m: m.pop("contact")), catalogue())

    def test_head_support_follows_the_incline_of_the_cooked_pillow(self):
        def float_both(m):
            for pad in m["pads"]:
                pad[2] += 6

        def reverse(m):
            m["pads"].reverse()

        def wrong_side(m):
            for pad in m["pads"]:
                pad[1] -= 460

        for name, change, reason in [
            ("daybed", float_both, "Unsupported"),
            ("daybed", reverse, "Unusable"),
            ("trolley", reverse, "Unusable"),
            ("single", float_both, "Unsupported"),
            ("double", wrong_side, "Unusable"),
        ]:
            with (
                self.subTest(name=name),
                self.assertRaisesRegex(ValueError, reason + " pillow"),
            ):
                validate(edit_model(name, change), catalogue())

    def test_bedroll_contact_follows_the_quilt_and_rejects_unsupported_edges(self):
        def nearer(m):
            for pad in m["pads"]:
                pad[3] += 95

        def flat(m):
            m["pads"][0][2] = m["pads"][1][2]

        for change, reason in [(nearer, "Unusable"), (flat, "Unsupported")]:
            with self.assertRaisesRegex(ValueError, reason + " pillow"):
                validate(edit_model("bedroll", change), catalogue())

    def test_linen_bridge_retains_two_full_shelves_and_the_decor_mount(self):
        def pinch(m):
            m["trays"][0][1] -= 80

        with self.assertRaisesRegex(ValueError, "cabinet clearance"):
            validate(edit_model("linen_bridge", pinch), catalogue())

    def test_an_extending_mattress_requires_a_clear_bay_and_aligned_contacts(self):
        def turn(m):
            m["contact"][4] = 1

        with self.assertRaisesRegex(ValueError, "trundle travel"):
            validate(edit_model("bed_leaf", turn), catalogue())
        # A low cross brace is safe at full extension but blocks the slide.
        brace = ((-412, 277, -120), (412, 277, -120), (412, 300, -120))
        front = ((-411, 410, 492), (411, 410, 492), (411, 501, 492))
        rail = ((0, 0, 0), (0, 126, 0), (0, 98, 462))
        quilt = ((405, 192, 471), (-405, 192, 471), (-405, 192, -471))
        parts = {
            "daybed": ({"contact": ["sleep", 0, 602, 405, 0]}, [brace, front]),
            "bed_sled": ({"pads": [["lift", 0, 98, 0, 15]]}, [rail]),
            "bed_leaf": ({"contact": ["sleep", 0, 192, -276, 0]}, [quilt]),
        }
        with self.assertRaisesRegex(ValueError, "Obstructed trundle"):
            inspect_trundle(parts)
        parts["daybed"][1].remove(brace)
        with self.assertRaisesRegex(ValueError, "Unsupported trundle"):
            inspect_trundle(parts)

    def test_stock_is_closed_and_wound_outward_before_bevels(self):
        drawings = catalogue()
        self.assertEqual(len(drawings), len({d.name for d in drawings}))
        for drawing in drawings:
            moving = drawing.drive[-1].parts if drawing.drive else []
            for p in drawing.parts + moving:
                with self.subTest(model=drawing.name, part=p.label):
                    self.assertIn(p.finish, FINISHES)
                    edges = Counter()
                    volume = 0
                    for face in p.faces:
                        self.assertGreaterEqual(len(face), 3)
                        edges.update(pairwise((*face, face[0])))
                        a, *rest = (p.points[i] for i in face)
                        for b, c in pairwise(rest):
                            n = cross(delta(b, a), delta(c, a))
                            self.assertGreater(dot(n, n), 0)
                            volume += dot(n, a)
                    self.assertGreater(volume, 0)
                    self.assertTrue(
                        all(edges[x, y] == edges[y, x] == 1 for x, y in edges)
                    )

    def test_invalid_drive_pivot_speed_and_vertex_partition_are_rejected(self):
        for key, value in [
            ("pivot", [0, 0, 0]),
            ("rpm", 0),
            ("vertex", 1),
            ("axis", 3),
        ]:

            def alter(m, k=key, v=value):
                m["drive"][k] = v

            with self.assertRaisesRegex(ValueError, "[Ss]pindle"):
                validate(edit_model("loom", alter), catalogue())

    def test_runtime_mesh_and_all_clearances(self):
        self.assertGreater(validate(KIT.read_bytes(), catalogue()), 0)

    def test_unsupported_or_blocked_deck_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "missing support"):
            validate(replace_tray(0, 1361), catalogue())
        with self.assertRaisesRegex(ValueError, "obstructed"):
            validate(replace_tray(4, 251), catalogue())

    def test_touching_an_edge_differs_from_cutting_through_a_shelf(self):
        box = ((0, 0, 0), (10, 5, 10))
        self.assertFalse(intersects(((1, 0, 0), (1, 0, 12), (12, 0, 0)), *box))
        self.assertFalse(intersects(((11, 1, 9), (9, 1, 11), (12, 1, 12)), *box))
        self.assertTrue(intersects(((11, 1, 9), (9, 1, 11), (2, 2, 4)), *box))
        self.assertTrue(intersects(((-8, 1, -2), (1, 2, 20), (20, 1, -2)), *box))


if __name__ == "__main__":
    unittest.main()
