"""Check the source solids and distributable without Houdini installed."""

import json
import unittest
from collections import Counter
from itertools import pairwise
from pathlib import Path

from fittings import catalogue
from gauges import HEADER, delta, dot, intersects, validate
from joinery import FINISHES, cross

KIT = Path(__file__).resolve().parents[2] / "assets/kits/geometry/town-fittings-v1.bin"


def edit_model(name, edit):
    data = KIT.read_bytes()
    magic, size = HEADER.unpack_from(data)
    end = HEADER.size + size
    head = json.loads(data[HEADER.size : end])
    edit(next(m for m in head["models"] if m["name"] == name))
    encoded = json.dumps(head).encode()
    return HEADER.pack(magic, len(encoded)) + encoded + data[end:]


def replace_tray(index, value):
    def modify(m):
        m["trays"][-1][index] = value

    return edit_model("market", modify)


class WorkshopTest(unittest.TestCase):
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
        with self.assertRaisesRegex(ValueError, "Contact count"):
            validate(edit_model("double", lambda m: m.pop("contact")), catalogue())

    def test_stock_is_closed_and_wound_outward_before_bevels(self):
        drawings = catalogue()
        self.assertEqual(len(drawings), len({d.name for d in drawings}))
        for drawing in drawings:
            for p in drawing.parts:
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
