"""Synthetic road faces and footprint assignment without reference files."""

import unittest

from shapely import STRtree, box, union_all

from urban_block_inventory import attach_buildings, block_summary, enclosed_faces, locate


def loop(minimum, maximum, width):
    return box(minimum, minimum, maximum, maximum).difference(
        box(minimum + width, minimum + width, maximum - width, maximum - width)
    )


class UrbanBlockSurvey(unittest.TestCase):
    def test_nested_surface_enclosures_have_disjoint_road_free_faces(self):
        roads = union_all([loop(0, 100, 5), loop(30, 60, 5)])
        faces = enclosed_faces(roads)
        self.assertEqual([face.area for face in faces], [7200, 400])
        self.assertEqual(faces[0].intersection(faces[1]).area, 0)
        self.assertTrue(all(face.intersection(roads).area == 0 for face in faces))
        broken = loop(0, 100, 5).difference(box(48, -1, 52, 6))
        self.assertEqual(enclosed_faces(broken), [])

    def test_coverage_unions_edges_and_excludes_internal_vehicle_road(self):
        major = loop(0, 100, 5)
        minor = box(46, 5, 54, 95)
        outlines = [box(9, 9, 19, 19), box(17, 9, 27, 19), box(40, 8, 60, 18)]
        index = STRtree(outlines)
        labels = [{"Residential"}, {"CommunityServices"}, {"yes"}]
        full = union_all([major, minor])
        blocks = attach_buildings(enclosed_faces(major), full, outlines, index)
        report = block_summary(blocks, labels)
        self.assertEqual(report["attributed_outline_count"], 2)
        self.assertEqual(report["face_mixtures"]["with_residential_and_service"], 1)
        self.assertEqual(report["other_vehicle_road_area_inside_faces_tiles2"], 720)
        self.assertEqual(report["clipped_footprint_union_tiles2"], 300)
        observations = locate(enclosed_faces(full), [(12, 12), (50, 11), (80, 40)], full, outlines, index, labels)
        self.assertEqual([p["face_index"] for p in observations], [0, None, 1])


if __name__ == "__main__":
    unittest.main()
