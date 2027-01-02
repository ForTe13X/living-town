"""Unit tests for canonical v3 character baker, manifest, textures, and CI gates C1-C4."""

from __future__ import annotations

import filecmp
import json
from pathlib import Path
import shutil
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import numpy as np

ART_PIPELINE_DIR = Path(__file__).resolve().parent
REPO_ROOT = ART_PIPELINE_DIR.parents[1]
if str(ART_PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(ART_PIPELINE_DIR))

from bake_characters_v3 import (
    RETIRED_CHARACTER_GLBS,
    bake_character_textures_v3,
    bake_hands,
    compute_lod0_to_lod1_joint_map,
    eye_centres,
    eye_socket_deltas,
    refit_wardrobe,
    parse_glb,
    read_accessor,
    verify_hair_alpha_coverage,
    write_glb,
)
from check_fixture_catalog import (
    check_char_vram,
    check_character_manifest,
    check_character_shapes,
    check_character_rig_parity,
)
from character_stage import character_stage
from check_normal_polarity import check_mipmaps, check_normal_polarity
from garment_skin import arm_membership, shoulder_error, stitch_panels
from hair_base import FRINGE_ROOT, NAPE_ROOT, SCALP_CENTER, _outer_radius, hair_base
from sleeves import forearms
from ktx2_io import batch_encode_raw_mips, decode_ktx2_mip0_map


class CharactersV3BakerAndGatesTest(unittest.TestCase):
    def test_only_fitted_hair_accepts_the_three_ordered_scalp_axes(self):
        path = REPO_ROOT / "assets" / "kits" / "characters" / "modular_wardrobe_v3_sculpt.glb"
        kit, _ = parse_glb(path)
        hair = next(m for m in kit["meshes"] if m["name"].startswith("hair_"))
        check_character_shapes(path.name, hair)
        for other in ("garment_", "shoe_"):
            with self.assertRaisesRegex(ValueError, "expected 0 morph targets"):
                check_character_shapes(path.name, dict(hair, name=other + "other"))
        with self.assertRaisesRegex(ValueError, "expected 0 morph targets"):
            check_character_shapes("modular_wardrobe_v3_lod1.glb", hair)
        axes = hair["extras"]["targetNames"]
        with self.assertRaisesRegex(ValueError, "in order"):
            check_character_shapes(path.name, dict(hair, extras={"targetNames": axes[::-1]}))
        prim = hair["primitives"][0]
        for targets in (prim["targets"][:2], [{}, *prim["targets"][1:]]):
            with self.assertRaisesRegex(ValueError, "morph target"):
                check_character_shapes(path.name, dict(hair, primitives=[prim, dict(prim, targets=targets)]))

    def test_checked_in_c1_c2_c3_gates_pass(self) -> None:
        assets = REPO_ROOT / "assets"
        vram = check_char_vram(assets)
        self.assertTrue(vram["passed"], vram["errors"])
        self.assertLessEqual(vram["total_mib"], 58.0)
        # Global discovery should find all 6 canonical skinned character GLBs and zero legacy ones
        self.assertEqual(vram["skinned_glb_count"], 6)
        self.assertTrue(vram["manifest_parity"]["passed"], vram["manifest_parity"]["errors"])
        self.assertTrue(vram["rig_parity"]["passed"], vram["rig_parity"]["errors"])
        self.assertLess(vram["rig_parity"]["max_ibm_diff"], 1e-5)
        hair_cov = vram["rig_parity"]["hair_alpha_transparent_frac"]
        self.assertIsNotNone(hair_cov)
        self.assertGreaterEqual(hair_cov, 0.10)
        self.assertLessEqual(hair_cov, 0.40)

    def test_eye_pivots_come_from_each_exported_globe(self):
        directory = REPO_ROOT / "assets" / "kits" / "characters"
        doc, blob = parse_glb(directory / "cc0_human_v3_sculpt_lod0.glb")
        manifest = json.loads((directory / "character_manifest.json").read_text(encoding="utf-8"))
        centres = eye_centres(doc, blob)
        self.assertEqual(centres, manifest["bodies"]["lod0"]["eye_pivots_m"])
        left, right = (np.array(centres[name]) for name in ("L_Eye", "R_Eye"))
        np.testing.assert_allclose(left, right * [-1, 1, 1], atol=0.00001)
        self.assertTrue(0.006 < np.linalg.norm(left) < 0.012)
        shifts = eye_socket_deltas(doc, blob, centres)
        self.assertEqual(shifts, manifest["bodies"]["lod0"]["eye_socket_deltas_m"])
        left, right = (np.array(shifts[name]) for name in ("L_Eye", "R_Eye"))
        np.testing.assert_allclose(left, right * [-1, 1, 1], atol=0.00001)
        # Spacing moves the sockets apart. Jaw width cannot move an eye.
        self.assertGreater(left[7, 0] - right[7, 0], 0.0006)
        np.testing.assert_allclose(left[0], np.zeros(3), atol=0.00001)
        self.assertLess(np.linalg.norm(left, axis=1).sum(), 0.006)
        for mesh in doc["meshes"]:
            if mesh["name"] == "CC0HumanLOD0Eyes":
                for prim in mesh["primitives"]:
                    prim["attributes"]["JOINTS_0"] = prim["attributes"]["WEIGHTS_0"]
        with self.assertRaisesRegex(ValueError, "globe"):
            eye_centres(doc, blob)

    def test_hand_refit_restores_only_its_own_opaque_colour_stream(self):
        directory = REPO_ROOT / "assets" / "kits" / "characters"
        with TemporaryDirectory() as tmp:
            dest = Path(tmp)
            for lod in range(3):
                path = dest / f"cc0_human_v3_sculpt_lod{lod}.glb"
                doc, blob = parse_glb(directory / path.name)
                body = next(m for m in doc["meshes"] if m["name"].endswith("Body"))
                attrs = body["primitives"][0]["attributes"]
                rgba = read_accessor(doc, blob, attrs["COLOR_0"])
                pos = read_accessor(doc, blob, attrs["POSITION"])
                self.assertTrue((rgba[:, 3] == 255).all())
                self.assertTrue((rgba[abs(pos[:, 0]) < 0.4] == 255).all())
                for sign in (-1, 1):
                    hand = rgba[pos[:, 0] * sign > 0.52].astype(int)
                    self.assertGreater(np.mean(hand[:, 0] - hand[:, 1]), 12)
                # Erase the palette, then require byte-exact restoration of
                # everything, including joints, eyes, morphs and indices.
                acc = doc["accessors"][attrs["COLOR_0"]]
                start = doc["bufferViews"][acc["bufferView"]]["byteOffset"]
                damaged = bytearray(blob)
                damaged[start : start + rgba.nbytes] = bytes(rgba.nbytes)
                write_glb(path, doc, bytes(damaged))
            bake_hands(dest)
            for path in dest.glob("*.glb"):
                self.assertTrue(filecmp.cmp(path, directory / path.name, shallow=False))
            path = dest / "cc0_human_v3_sculpt_lod0.glb"
            doc, blob = parse_glb(path)
            body = next(m for m in doc["meshes"] if m["name"].endswith("Body"))
            body["extras"].pop("body_color")
            write_glb(path, doc, blob)
            with self.assertRaisesRegex(ValueError, "unrecognized skin COLOR_0"):
                bake_hands(dest)

    def test_panel_join_respects_skin_charts_folded_cuffs_and_openings(self):
        # Split a flat shirt down a chart boundary, with two free corners.
        # The second pair of triangles is a separate layer at the cuff.
        p = np.array([
            [0, 0, 0], [18, 0, 0], [0, 25, 0], [0, 0, 0], [-1, 25, 0], [-18, 0, 0],
            [-1, 24, 1], [-1, 39, 1], [-12, 24, 1],
        ], np.float32) * 0.001
        triangles = np.arange(len(p), dtype=np.uint16)
        uv = np.arange(len(p) * 2).reshape((-1, 2)).astype(np.float32)
        normal = np.tile([0., 0., 1.], (len(p), 1))
        ids = np.zeros((len(p), 4), np.uint8)
        ids[4, 0] = 3
        weights = np.tile([1., 0., 0., 0.], (len(p), 1))
        fields = {"POSITION": p.copy(), "NORMAL": normal.copy(), "TEXCOORD_0": uv.copy(),
                  "JOINTS_0": ids, "WEIGHTS_0": weights}
        fields["NORMAL"][4] *= -1
        stitch_panels(fields, triangles)
        np.testing.assert_array_equal(fields["POSITION"], p)
        fields["NORMAL"][:] = normal
        stitch_panels(fields, triangles)
        np.testing.assert_array_equal(fields["POSITION"][2], fields["POSITION"][4])
        np.testing.assert_array_equal(fields["POSITION"][6:], p[6:])
        np.testing.assert_array_equal(fields["TEXCOORD_0"], uv)
        np.testing.assert_array_equal(ids[2], ids[4])
        np.testing.assert_array_equal(weights[2], [0.5, 0.5, 0., 0.])
        self.assertLess(np.linalg.norm(fields["POSITION"] - p, axis=1).max(), 0.0016)
        for data in (p, fields["POSITION"]):
            a, b, c = data.reshape(-1, 3, 3).transpose(1, 0, 2)
            self.assertTrue(np.all(np.cross(b - a, c - a)[:, 2] > 0))

    def test_reduced_panel_keeps_the_moving_corners_of_its_other_chart(self):
        # One face on top meets three below. The boundary bends twice.
        # Keep both corners attached to the same bones on both charts.
        p = np.array([
            [0, 0, 0], [200, 0, 0], [100, 40, 0], [130, -2, 0],
            [70, -1, 0], [100, -40, 0], [-40, 0, 0], [240, 0, 0],
        ], np.float32) * 0.001
        faces = np.array([
            [0, 1, 2], [1, 3, 5], [3, 4, 5], [4, 0, 5],
            [0, 2, 6], [0, 6, 5], [1, 5, 7], [1, 7, 2],
        ], np.uint16).ravel()
        fields = {
            "POSITION": p, "NORMAL": np.tile([0., 0., 1.], (len(p), 1)),
            "TEXCOORD_0": np.tile(np.arange(len(p), dtype=np.float32)[:, None], (1, 2)),
            "JOINTS_0": np.tile(np.arange(len(p), dtype=np.uint8)[:, None], (1, 4)),
            "WEIGHTS_0": np.tile([1., 0., 0., 0.], (len(p), 1)),
        }
        # An open hem, a wide cutout and a folded layer stay separate.
        for indices, vertex, y in [(faces[:-3], 3, p[3, 1]), (faces, 3, -0.025), (faces, 5, 0.04)]:
            source = p.copy()
            source[vertex, 1] = y
            kept, same = stitch_panels(dict(fields, POSITION=source), indices)
            np.testing.assert_array_equal(kept["POSITION"], source)
            np.testing.assert_array_equal(same, indices)

        sewn, indices = stitch_panels(fields, faces)
        self.assertEqual(indices.size, faces.size + 6)
        for key in ("POSITION", "JOINTS_0", "WEIGHTS_0"):
            np.testing.assert_array_equal(sewn[key][-2:], fields[key][[4, 3]])
        np.testing.assert_allclose(sewn["TEXCOORD_0"][-2:, 0], [0.35, 0.65], atol=1e-6)
        a, b, c = sewn["POSITION"][indices.reshape(-1, 3)].transpose(1, 0, 2)
        self.assertTrue(np.all(np.cross(b - a, c - a)[:, 2] > 0))
        again, same = stitch_panels(sewn, indices)
        np.testing.assert_array_equal(same, indices)
        for key in sewn:
            np.testing.assert_array_equal(again[key], sewn[key])

    def test_scalp_rays_keep_outer_layer_edge_weights_and_moving_origins(self):
        # An inner surface, two coincident outer charts with different
        # weights, and a patch behind the head. Keep the first outer hit.
        face = np.array([[0., 0., 2.], [1., 0., 2.], [0., 1., 2.]])
        skin = np.array([face / 2, face, face, -face])
        field = np.zeros((4, 3, 2))
        field[1] = face[:, :2]
        rays = np.array([[0., 0., 1.], [0.25, 0.75, 2.], [0.2, 0.05, 1.]])
        eye = np.zeros_like(rays)
        np.testing.assert_array_equal(_outer_radius(skin, eye, rays), [2., 1., 2.])
        np.testing.assert_allclose(_outer_radius(skin, eye, rays, field=field),
                                   [[0., 0.], [0.25, 0.75], [0.4, 0.1]])
        eye[0, 1] = 0.5
        eye[2, 2] = 0.5
        np.testing.assert_allclose(_outer_radius(skin, eye, rays, field=field),
                                   [[0., 0.5], [0.25, 0.75], [0.3, 0.075]])
        rays[0] = [1., 0., 0.]
        self.assertEqual(_outer_radius(skin, eye, rays, closed=False)[0], 0.)
        with self.assertRaisesRegex(ValueError, "Open head"):
            _outer_radius(skin, eye, rays)
        with self.assertRaisesRegex(ValueError, "Missing surface"):
            _outer_radius(skin, eye, rays, field=field)

    def test_hair_bases_cover_the_actual_crown_after_decimation(self) -> None:
        directory = REPO_ROOT / "assets" / "kits" / "characters"
        for lod, tag in enumerate(("sculpt", "lod1")):
            source = directory / f"cc0_human_v3_sculpt_lod{lod}.glb"
            published = directory / f"modular_wardrobe_v3_{tag}.glb"
            with TemporaryDirectory() as tmp:
                copy = Path(tmp) / published.name
                shutil.copyfile(published, copy)
                shutil.copyfile(source, Path(tmp) / source.name)
                refit_wardrobe(copy, lod)
                self.assertTrue(filecmp.cmp(copy, published, shallow=False), "stale wardrobe geometry")
            doc, data = parse_glb(source)
            body = doc["meshes"][0]["primitives"][0]
            skin = read_accessor(doc, data, body["attributes"]["POSITION"]).astype(float)
            # Check inside each published edge as well as at individual
            # roots. A flat chord can cut the brow even when both ends fit.
            ward, payload = parse_glb(published)
            slot = ward["meshes"][36]
            prim = slot["primitives"][0]
            u, v = read_accessor(ward, payload, prim["attributes"]["TEXCOORD_0"]).T
            order = np.argsort(u)
            edge = order[v[order] > 0.040]
            roots = read_accessor(ward, payload, prim["attributes"]["POSITION"])[edge].astype(float)
            tris = read_accessor(doc, data, body["indices"]).reshape(-1, 3)
            tris = tris[skin[tris, 1].max(axis=1) > 1.54]
            poses = [(roots, skin)]
            if lod == 0:
                axes = [0, 6, 11]
                names = doc["meshes"][0]["extras"]["targetNames"]
                self.assertEqual(slot["extras"]["targetNames"], [names[k] for k in axes])
                for sign in (-1, 1):
                    delta, head = np.zeros_like(roots), np.zeros_like(skin)
                    for k, target in zip(axes, prim["targets"], strict=True):
                        scale = 0.85 * (-sign if k == 6 else sign)
                        delta += scale * read_accessor(ward, payload, target["POSITION"])[edge]
                        head += scale * read_accessor(doc, data, body["targets"][k]["POSITION"])
                    poses.append((roots + delta, skin + head))
            for contour, skull in poses:
                t = np.array([0.25, 0.5, 0.75])[None, :, None]
                samples = contour[:-1, None] + t * np.diff(contour, axis=0)[:, None]
                rays = samples.reshape(-1, 3) - SCALP_CENTER
                lengths = np.linalg.norm(rays, axis=1)
                r = _outer_radius(skull[tris], np.tile(SCALP_CENTER, (len(rays), 1)), rays / lengths[:, None])
                self.assertGreater((lengths - r).min(), 0)
                self.assertLess((lengths - r).max(), 0.003)

            base, faces = hair_base(lod, skin, read_accessor(doc, data, body["indices"]))
            self.assertLessEqual(len(faces), (240, 96)[lod])
            # From a side view the back must reach the nape, rise just
            # over the ears and meet the temple before crossing the brow.
            points = base["POSITION"]
            v = base["TEXCOORD_0"][:, 1]
            self.assertTrue(np.all((v > 0.016) & (v < 0.043)))
            self.assertEqual(np.ptp(base["TEXCOORD_0"][:, 0]), 1.0)
            rim = points[v > 0.040]
            self.assertLess(rim[:, 1].min(), 1.565)
            for side in (-1, 1):
                ear = rim[(rim[:, 0] * side > 0.07) & (rim[:, 2] < 0.045)]
                self.assertTrue(np.all((ear[:, 1] > 1.610) & (ear[:, 1] < 1.633)))
                self.assertGreater(len(ear), 0)
            a, b, c = points[faces].transpose(1, 0, 2)
            cross = np.cross(b - a, c - a)
            normal = cross / np.linalg.norm(cross, axis=1)[:, None]
            shading = base["NORMAL"][faces].mean(axis=1)
            self.assertGreater((shading * normal).sum(axis=1).min(), 0.80)
            crown = skin[skin[:, 1] >= 1.673]
            self.assertGreater(len(crown), 0)
            # Interpolate the surface over each crown vertex. Comparing only
            # vertex heights misses long chords crossing through the head.
            a, b, c = base["POSITION"][faces].astype(float).transpose(1, 0, 2)
            dx, _, dz = (crown[:, None] - a).transpose(2, 0, 1)
            bx, by, bz = (b - a).T
            cx, cy, cz = (c - a).T
            det = bx * cz - bz * cx
            u = (dx * cz - dz * cx) / det
            v = (dz * bx - dx * bz) / det
            inside = (u >= -1e-6) & (v >= -1e-6) & (u + v <= 1 + 1e-6)
            height = np.where(inside, a[:, 1] + by * u + cy * v, -1).max(axis=1)
            clearance = height - crown[:, 1]
            self.assertGreater(clearance.min(), 0)
            self.assertLess(clearance.max(), 0.022)

            # A fringe follows the exposed temple and brow. Once per
            # authored cut, never an extra layer on a buzz or a coiled cap.
            for mesh in ward["meshes"]:
                name = mesh["name"]
                if not name.startswith("hair_"):
                    continue
                part = mesh["primitives"][0]
                a = part["attributes"]
                v = read_accessor(ward, payload, a["TEXCOORD_0"])[:, 1]
                idx = read_accessor(ward, payload, part["indices"]).reshape(-1, 3)
                # Backlighting must not open a window through loose hair
                # below the scalp. A braid or ponytail leaves the neck bare.
                loose = any(s in name for s in ("bob", "shoulder", "_lob", "shag", "_long_"))
                self.assertEqual(bool(np.any(v == NAPE_ROOT)), loose, name)
                if loose:
                    through = np.array([[x, y, 0.026] for x in np.linspace(-0.036, 0.036, 13)
                                        for y in np.linspace(1.514, 1.563, 7)])
                    lock = idx[(v[idx] > 0.11).all(axis=1)]
                    hair = read_accessor(ward, payload, a["POSITION"])[lock].astype(float)
                    depth = _outer_radius(hair, through, np.tile([0., 0., -1.], (len(through), 1)),
                                          closed=False)
                    self.assertGreater(depth.min(), 0.046, name)
                fringe = idx[(v[idx] == FRINGE_ROOT).any(axis=1)]
                if any(s in name for s in ("buzz_crop", "afro", "coils")):
                    self.assertEqual(len(fringe), 0, name)
                    continue
                self.assertTrue(16 <= len(fringe) <= (72, 36)[lod], name)
                p = read_accessor(ward, payload, a["POSITION"])[fringe]
                n = read_accessor(ward, payload, a["NORMAL"])[fringe].mean(1)
                cross = np.cross(p[:, 1] - p[:, 0], p[:, 2] - p[:, 0])
                align = (n * cross).sum(1) / np.maximum(1e-10, np.linalg.norm(cross, axis=1))
                self.assertGreater(align.min(), 0.7, name)
                # Check the left, middle and right tips against this LOD's
                # own forehead. The temple should taper onto the skin.
                vertices = np.unique(fringe)
                tips = read_accessor(ward, payload, a["POSITION"])[vertices[v[vertices] != FRINGE_ROOT]]
                chosen = [tips[:, 0].argmin(), abs(tips[:, 0]).argmin(), tips[:, 0].argmax()]
                rays = tips[chosen] - SCALP_CENTER
                lengths = np.linalg.norm(rays, axis=1)
                surface = _outer_radius(skin[tris], np.tile(SCALP_CENTER, (3, 1)), rays / lengths[:, None])
                self.assertTrue(np.all((lengths > surface) & (lengths < surface + 0.005)), name)

    def test_coils_hug_the_exported_volume_and_face_out_on_both_rigs(self) -> None:
        directory = REPO_ROOT / "assets" / "kits" / "characters"
        for tag, budget in (("sculpt", 770), ("lod1", 250)):
            doc, data = parse_glb(directory / f"modular_wardrobe_v3_{tag}.glb")
            widths = []
            for slot in (47, 48, 71, 72):
                prim = doc["meshes"][slot]["primitives"][0]
                attrs = prim["attributes"]
                points = read_accessor(doc, data, attrs["POSITION"])
                normals = read_accessor(doc, data, attrs["NORMAL"])
                base = read_accessor(doc, data, attrs["TEXCOORD_0"])[:, 1] < 0.1
                faces = read_accessor(doc, data, prim["indices"]).reshape(-1, 3)
                self.assertLessEqual(len(faces), budget)
                a, b, c = points[faces].transpose(1, 0, 2)
                cross = np.cross(b - a, c - a)
                outward = cross / np.linalg.norm(cross, axis=1, keepdims=True)
                self.assertGreater((outward * normals[faces].mean(1)).sum(1).min(), 0.25)
                widths.append(np.ptp(points[base, 0]))
                # Compare the strand tips to the solid silhouette in
                # several views. One stray card can ruin a close profile.
                self.assertGreater(len(points[~base]), 160)
                for axis in np.eye(3).tolist() + [[-1, 0, 0], [0, 0, -1]]:
                    reach = points @ axis
                    self.assertLess(reach.max() - reach[base].max(), 0.015)
            self.assertTrue(widths[0] > widths[1] and widths[2] > widths[3])
            self.assertGreater(widths[2], widths[0])
    def test_hair_lod_preserves_the_outline_at_play_scale(self) -> None:
        from PIL import Image, ImageDraw

        def silhouette(doc, data, slot, angle):
            # Binary coverage, including separate locks, at ~660 px per standing figure.
            prim = doc["meshes"][slot]["primitives"][0]
            x, y, z = read_accessor(doc, data, prim["attributes"]["POSITION"]).T
            faces = read_accessor(doc, data, prim["indices"]).reshape(-1, 3)
            across = x * np.cos(angle) + z * np.sin(angle)
            points = np.column_stack((128 + 384 * across, 16 + 384 * (1.8 - y)))
            self.assertTrue(np.all((points >= 0) & (points < 255)), slot)
            mask = Image.new("1", (256, 256))
            draw = ImageDraw.Draw(mask)
            for tri in np.rint(points[faces]).astype(int).reshape(-1, 6).tolist():
                draw.polygon(tri, fill=1)
            return np.asarray(mask)

        directory = REPO_ROOT / "assets" / "kits" / "characters"
        near, far = (parse_glb(directory / f"modular_wardrobe_v3_{tag}.glb") for tag in ("sculpt", "lod1"))
        for slot, mesh in enumerate(near[0]["meshes"]):
            if not mesh["name"].startswith("hair_"):
                continue
            self.assertEqual(len(mesh["primitives"][0]["targets"]), 3)
            self.assertNotIn("targets", far[0]["meshes"][slot]["primitives"][0])
            for view in range(4):
                angle = view * np.pi / 4
                a = silhouette(*near, slot, angle)
                b = silhouette(*far, slot, angle)
                self.assertGreater(np.count_nonzero(a & b), 0.91 * np.count_nonzero(a | b),
                                   (mesh["name"], view))


    def test_sleeves_follow_the_arm_and_stop_at_the_wrist(self) -> None:
        directory = REPO_ROOT / "assets" / "kits" / "characters"
        for tag in ("sculpt", "lod1"):
            doc, data = parse_glb(directory / f"modular_wardrobe_v3_{tag}.glb")
            binds = read_accessor(doc, data, doc["skins"][0]["inverseBindMatrices"])
            arms = arm_membership(doc)
            for mesh in doc["meshes"]:
                if not mesh["name"].startswith("garment_"):
                    continue
                for prim in mesh["primitives"]:
                    f = {k: read_accessor(doc, data, v) for k, v in prim["attributes"].items()}
                    tri = read_accessor(doc, data, prim["indices"]).reshape(-1, 3)
                    edges = np.stack((tri, np.roll(tri, 1, axis=1)), -1).reshape(-1, 2)
                    error = shoulder_error(f, edges, arms)
                    self.assertLessEqual(error.max(), 0.01801, (tag, mesh["name"]))
                    np.testing.assert_allclose(f["WEIGHTS_0"].sum(axis=1), 1, atol=1e-5)
                    self.assertTrue(np.all(f["JOINTS_0"] < len(arms)))
                    self.assertTrue(np.isfinite(f["TANGENT"]).all())
            for elbow, wrist in forearms(doc, binds):
                axis = (wrist - elbow) / np.linalg.norm(wrist - elbow)
                for slot in (0, 1, 7, 8, 2, 3, 4, 5, 6, 9, 11, *range(24, 34)):
                    attrs = doc["meshes"][slot]["primitives"][0]["attributes"]
                    q = read_accessor(doc, data, attrs["POSITION"]) - wrist
                    station = q @ axis
                    radius = np.linalg.norm(q - station[:, None] * axis, axis=1)
                    reach = station[radius < 0.09].max()
                    if slot in (0, 1, 7, 8):  # short sleeves end above the elbow
                        self.assertLess(reach, -np.linalg.norm(wrist - elbow))
                        continue
                    self.assertTrue(-0.020 < reach < -0.006, (tag, slot, reach))
                    cuff = (station > reach - 0.006) & (radius < 0.09)
                    self.assertTrue(np.all((radius[cuff] > 0.026) & (radius[cuff] < 0.045)))
                    n = read_accessor(doc, data, attrs["NORMAL"])[cuff]
                    t = read_accessor(doc, data, attrs["TANGENT"])[cuff, :3]
                    np.testing.assert_allclose(np.linalg.norm(n, axis=1), 1, atol=0.001)
                    np.testing.assert_allclose(np.linalg.norm(t, axis=1), 1, atol=0.001)
                    np.testing.assert_allclose((n * t).sum(axis=1), 0, atol=0.001)

    def test_lod0_to_lod1_joint_map_matches_canonical_38j(self) -> None:
        char_dir = REPO_ROOT / "assets" / "kits" / "characters"
        d0, _ = parse_glb(char_dir / "cc0_human_v3_sculpt_lod0.glb")
        d1, _ = parse_glb(char_dir / "cc0_human_v3_sculpt_lod1.glb")
        remap = compute_lod0_to_lod1_joint_map(d0, d1)
        self.assertEqual(len(remap), 72)
        self.assertTrue(all(0 <= j < 38 for j in remap))
        manifest = json.loads((char_dir / "character_manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["skeletons"]["cc0_human_38"]["lod0_to_lod1_map"], remap)

    def test_c4_rejects_shared_pbr_char_dielectric_metallic_leak(self) -> None:
        """Gate C4: char_* dielectric exemption removed from check_normal_polarity.py."""
        with TemporaryDirectory() as tmp:
            assets = Path(tmp).resolve()
            sp = assets / "kits" / "shared_pbr"
            sp.mkdir(parents=True)
            bad_arm = np.zeros((64, 64, 4), dtype=np.uint8)
            bad_arm[..., 0] = 240
            bad_arm[..., 1] = 160
            bad_arm[..., 2] = 48  # dielectric metallic leak!
            bad_arm[..., 3] = 255
            mips = [bad_arm]
            cur = bad_arm
            while cur.shape[0] > 1:
                h = cur.shape[0] // 2
                cur = cur.reshape(h, 2, h, 2, 4).mean(axis=(1, 3)).round().astype(np.uint8)
                mips.append(cur)
            batch_encode_raw_mips(
                [{
                    "format": "bc7-unorm",
                    "levels": mips,
                    "output": sp / "char_legacy_coat-arm.ktx2",
                    "preserve_alpha": False,
                    "fast": True,
                }],
                zstd_level=6,
            )
            res = check_mipmaps(assets, strict_p2=True)
            self.assertFalse(res["passed"])
            self.assertTrue(any("char_legacy_coat-arm.ktx2" in e for e in res["errors"]), res["errors"])

    def test_c2_rejects_retired_glb_and_manifest_sha_tamper(self) -> None:
        """Gate C2: detects re-introduced retired character GLBs and SHA-256 drift."""
        with TemporaryDirectory() as tmp:
            assets = Path(tmp).resolve()
            src_char = REPO_ROOT / "assets" / "kits" / "characters"
            dst_char = assets / "kits" / "characters"
            shutil.copytree(src_char, dst_char)
            dst_models = assets / "kits" / "models"
            dst_models.mkdir(parents=True)
            shutil.copy2(
                REPO_ROOT / "assets" / "kits" / "models" / "prop_woven_market_tote.glb",
                dst_models / "prop_woven_market_tote.glb",
            )

            ok = check_character_manifest(assets)
            self.assertTrue(ok["passed"], ok["errors"])

            # Check a proposed kit alongside skinned models from the real project.
            foreign = dst_models / "other.glb"
            shutil.copyfile(dst_char / "cc0_human_v3_sculpt_lod2.glb", foreign)
            catalog = dst_char / "character_manifest.json"
            stamp = catalog.stat().st_mtime_ns
            with character_stage(assets) as stage:
                result = check_char_vram(assets, candidate=stage)
                self.assertEqual(result["skinned_glb_count"], 7)
                self.assertIn("kits/models/other.glb", result["skinned_glbs"])
            self.assertEqual(catalog.stat().st_mtime_ns, stamp)
            foreign.unlink()
            # Simulate an interrupted producer followed by a locked catalog.
            # Neither may leave a new mesh paired with the old manifest.
            payload = dst_char / "modular_wardrobe_v3_lod1.glb"
            before = payload.read_bytes()
            replace = Path.replace

            def locked(path, target):
                if target == catalog:
                    raise PermissionError("open catalog")
                return replace(path, target)

            with patch.object(Path, "replace", locked):
                for interrupted in (False, True):
                    with self.assertRaises(OSError):
                        with character_stage(assets) as stage:
                            files = stage / "kits" / "characters"
                            (files / payload.name).write_bytes(b"candidate")
                            (files / catalog.name).write_text("{}")
                            if interrupted:
                                raise OSError("producer failed")
                    self.assertEqual(payload.read_bytes(), before)
                    self.assertEqual(catalog.stat().st_mtime_ns, stamp)

            # 1. Re-introducing a retired dead GLB must fail C2
            rogue = dst_models / "char_claire_parisian.glb"
            rogue.write_bytes(b"glTF")
            bad_retired = check_character_manifest(assets)
            self.assertFalse(bad_retired["passed"])
            self.assertTrue(any("char_claire_parisian.glb" in e for e in bad_retired["errors"]), bad_retired["errors"])
            rogue.unlink()

            # 2. Tampering manifest SHA-256 must fail C2
            mpath = dst_char / "character_manifest.json"
            mdoc = json.loads(mpath.read_text(encoding="utf-8"))
            mdoc["bodies"]["lod2"]["sha256"] = "0" * 64
            mpath.write_text(json.dumps(mdoc, indent=2), encoding="utf-8")
            bad_sha = check_character_manifest(assets)
            self.assertFalse(bad_sha["passed"])
            self.assertTrue(any("SHA-256 mismatch" in e for e in bad_sha["errors"]), bad_sha["errors"])

    def test_v3_texture_baker_preserves_1k_skin_iris_eye_and_hair_alpha_cutout(self) -> None:
        """compile_assets --characters-only texture baker preserves alpha cutout & passes polarity/mipmaps."""
        with TemporaryDirectory() as tmp:
            assets = Path(tmp).resolve()
            tex_dir = assets / "kits" / "characters" / "textures"
            out = bake_character_textures_v3(tex_dir, fast=True)
            self.assertEqual(len(out), 15)
            hair_cov = verify_hair_alpha_coverage(tex_dir / "hair_strands-Diffuse.ktx2")
            self.assertGreaterEqual(hair_cov, 0.10)
            self.assertLessEqual(hair_cov, 0.40)

            norm_rep = check_normal_polarity(assets)
            self.assertTrue(norm_rep["passed"], norm_rep["errors"])
            mip_rep = check_mipmaps(assets, strict_p2=True)
            self.assertTrue(mip_rep["passed"], mip_rep["errors"])

            # Two pupils on the real UV islands, with a matte band for
            # enamel. Read back BC7 to catch a bad transfer format or flip.
            files = [out["char_eye-Diffuse"], out["char_eye-arm"]]
            decoded = decode_ktx2_mip0_map(files)
            colour, arm = (decoded[path] for path in files)
            for x, y in [(141, 351), (371, 145)]:
                self.assertLess(colour[y, x, :3].max(), 18)
                iris = colour[y - 5:y + 5, x + 25:x + 40, 0]
                self.assertGreater(iris.mean(), 70)
                self.assertGreater(iris.std(), 9)
                self.assertGreater(colour[y, x + 70, :3].mean(), 135)
                self.assertLess(arm[y, x, 1], 92)
            self.assertGreater(arm[20, 30, 1], 115)
            self.assertGreater(colour[20, 30, :3].mean(), 130)

            # A missing normal must never cost the artist a painted map.
            paint = tex_dir / "char_eye-Diffuse.ktx2"
            paint.write_bytes(b"artist colour")
            normal = tex_dir / "char_eye-nor_gl.ktx2"
            normal.unlink()
            filled = bake_character_textures_v3(tex_dir, fast=True, overwrite_existing=False)
            self.assertEqual(len(filled), 15)
            self.assertEqual(paint.read_bytes(), b"artist colour")
            self.assertTrue(normal.is_file())
            just_eyes = bake_character_textures_v3(tex_dir, only="char_eye")
            self.assertEqual(len(just_eyes), 3)
            self.assertTrue(all(key.startswith("char_eye-") for key in just_eyes))
            self.assertNotEqual(paint.read_bytes(), b"artist colour")

    def test_bake_protects_concurrent_edits_and_keeps_a_locked_backup(self):
        with TemporaryDirectory() as tmp:
            assets = Path(tmp)
            kit = Path("kits/characters")
            (assets / kit).mkdir(parents=True)
            mesh = assets / kit / "mesh.glb"
            mesh.write_bytes(b"original")
            with self.assertRaisesRegex(RuntimeError, "changed during"):
                with character_stage(assets) as stage:
                    (stage / kit / mesh.name).write_bytes(b"baked")
                    mesh.write_bytes(b"artist")
            self.assertEqual(mesh.read_bytes(), b"artist")

            replace = Path.replace

            def locked(path, target):
                if path.name == "character_manifest.json" or path.parent.name == "backup":
                    raise PermissionError("file locked")
                return replace(path, target)

            with patch.object(Path, "replace", locked), self.assertRaisesRegex(RuntimeError, "Backup at"):
                with character_stage(assets) as stage:
                    (stage / kit / mesh.name).write_bytes(b"baked")
                    (stage / kit / "character_manifest.json").write_bytes(b"catalog")
            self.assertEqual((stage / "backup" / mesh.name).read_bytes(), b"artist")

    def test_all_retired_character_glbs_absent_from_repo(self) -> None:
        assets = REPO_ROOT / "assets"
        for rel in RETIRED_CHARACTER_GLBS:
            self.assertFalse((assets / rel).exists(), f"Retired character GLB still present: {rel}")


if __name__ == "__main__":
    unittest.main()
