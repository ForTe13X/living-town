"""Unit tests for v3-sculpt-derived 19-joint humanoid rig, FK VAT baker, and crowd_vat.wesl."""

from __future__ import annotations

import json
import math
from pathlib import Path
import re
import struct
import sys
from tempfile import TemporaryDirectory
import unittest

import numpy as np

ART_PIPELINE_DIR = Path(__file__).resolve().parent
REPO_ROOT = ART_PIPELINE_DIR.parents[1]
if str(ART_PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(ART_PIPELINE_DIR))

from bake_vat import (
    CLIPS_SPEC,
    JOINT_NAMES,
    JOINT_PARENTS,
    VAT_MESH_FILENAME,
    VK_FORMAT_R8G8B8A8_SNORM,
    VK_FORMAT_R16G16B16A16_SFLOAT,
    bake_vat_assets,
    build_canonical_humanoid,
    encode_octahedral,
)
from check_fixture_catalog import _audit_single_glb
from check_normal_polarity import check_mipmaps
from ktx2_io import SUPERCOMPRESSION_ZSTD, VK_FORMAT_BC7_SRGB_BLOCK, decode_ktx2_mip0_map, read_ktx2

EXPECTED_JOINTS = [
    "Hips",
    "Spine",
    "Chest",
    "Neck",
    "Head",
    "L_Shoulder",
    "L_UpperArm",
    "L_Forearm",
    "L_Hand",
    "R_Shoulder",
    "R_UpperArm",
    "R_Forearm",
    "R_Hand",
    "L_Thigh",
    "L_Shin",
    "L_Foot",
    "R_Thigh",
    "R_Shin",
    "R_Foot",
]

EXPECTED_CLIPS = [
    "Idle",
    "Walk",
    "Run",
    "Sit",
    "Work",
    "Carry",
    "Talk",
    "Wave",
    "Eat",
    "Sleep",
    "Limp",
    "Sport",
    "Sing",
    "Read",
    "Handheld",
    "Dance",
]


def _decode_octa_normal(oct_xy: np.ndarray) -> np.ndarray:
    x = oct_xy[..., 0].astype(np.float32)
    y = oct_xy[..., 1].astype(np.float32)
    z = 1.0 - np.abs(x) - np.abs(y)
    neg = z < 0.0
    if np.any(neg):
        ox = x[neg].copy()
        oy = y[neg].copy()
        x[neg] = (1.0 - np.abs(oy)) * np.where(ox >= 0.0, 1.0, -1.0)
        y[neg] = (1.0 - np.abs(ox)) * np.where(oy >= 0.0, 1.0, -1.0)
    vec = np.stack((x, y, z), axis=-1)
    norms = np.maximum(np.linalg.norm(vec, axis=-1, keepdims=True), 1e-8)
    return vec / norms


def _wgsl_struct_size_64b(shader_text: str, struct_name: str) -> tuple[int, list[tuple[str, str, int, int]]]:
    m = re.search(rf"struct\s+{re.escape(struct_name)}\s*\{{([^}}]*)\}}", shader_text, re.DOTALL)
    if not m:
        raise AssertionError(f"struct {struct_name} not found in shader")
    body = m.group(1)
    type_layout = {
        "f32": (4, 4),
        "u32": (4, 4),
        "i32": (4, 4),
        "vec2<f32>": (8, 8),
        "vec2<u32>": (8, 8),
        "vec3<f32>": (16, 12),
        "vec3<u32>": (16, 12),
        "vec4<f32>": (16, 16),
        "vec4<u32>": (16, 16),
    }
    offset = 0
    max_align = 1
    fields = []
    for raw_line in body.splitlines():
        line = raw_line.split("//", 1)[0].strip()
        if not line:
            continue
        fm = re.match(r"([A-Za-z_][A-Za-z0-9_]*)\s*:\s*([^,;]+)\s*,?", line)
        if not fm:
            raise AssertionError(f"Unrecognized WGSL struct field line: {raw_line!r}")
        fname, ftype = fm.group(1), fm.group(2).replace(" ", "")
        if ftype not in type_layout:
            raise AssertionError(f"Unsupported WGSL field type {ftype!r} in {struct_name}")
        align, size = type_layout[ftype]
        offset = (offset + align - 1) // align * align
        fields.append((fname, ftype, offset, size))
        offset += size
        max_align = max(max_align, align)
    total_size = (offset + max_align - 1) // max_align * max_align
    return total_size, fields


class BakeVatTest(unittest.TestCase):
    def test_canonical_rig_and_clips_contract(self) -> None:
        self.assertEqual(JOINT_NAMES, EXPECTED_JOINTS)
        self.assertEqual(len(JOINT_NAMES), 19)
        self.assertEqual(len(JOINT_PARENTS), 19)
        self.assertEqual(JOINT_PARENTS[0], -1)
        self.assertEqual(JOINT_NAMES[18], "R_Foot")
        self.assertEqual(JOINT_PARENTS[18], 17)
        for idx, parent in enumerate(JOINT_PARENTS[1:], start=1):
            self.assertGreaterEqual(parent, 0)
            self.assertLess(parent, idx)

        self.assertEqual([c["name"] for c in CLIPS_SPEC], EXPECTED_CLIPS)
        self.assertEqual([c["id"] for c in CLIPS_SPEC], list(range(16)))
        self.assertFalse(CLIPS_SPEC[3]["looping"])  # Sit
        self.assertFalse(CLIPS_SPEC[7]["looping"])  # Wave

    def test_octahedral_roundtrip_precision(self) -> None:
        rng = np.random.default_rng(1234)
        vecs = rng.normal(size=(512, 3)).astype(np.float32)
        vecs /= np.linalg.norm(vecs, axis=1, keepdims=True)
        oct2 = encode_octahedral(vecs)
        q = np.rint(np.clip(oct2, -1.0, 1.0) * 127.0).astype(np.int8)
        decoded = _decode_octa_normal(q.astype(np.float32) / 127.0)
        dots = np.sum(vecs * decoded, axis=1)
        self.assertGreater(float(dots.min()), 0.99)

    def test_bake_to_temp_dir_and_validate_outputs(self) -> None:
        with TemporaryDirectory() as tmp:
            out_dir = Path(tmp) / "kits" / "characters"
            manifest = bake_vat_assets(out_dir, encode_billboard_bc7=True, attach_pbr_textures=False)

            self.assertEqual(manifest["mesh_file"], VAT_MESH_FILENAME)
            self.assertEqual(manifest["joint_names"], EXPECTED_JOINTS)
            self.assertEqual(len(manifest["joint_parents"]), 19)
            self.assertEqual(manifest["r_foot_driven_by"], 18)
            self.assertEqual(len(manifest["clips"]), 16)
            self.assertEqual([c["name"] for c in manifest["clips"]], EXPECTED_CLIPS)

            v_count = manifest["vertex_count"]
            t_count = manifest["triangle_count"]
            total_frames = manifest["total_frames"]
            self.assertGreaterEqual(t_count, 600)
            self.assertLessEqual(t_count, 800)
            self.assertLessEqual(v_count / t_count, 1.8)

            cursor = 0
            for idx, clip in enumerate(manifest["clips"]):
                self.assertEqual(clip["id"], idx)
                self.assertEqual(clip["start_row"], cursor)
                self.assertGreater(clip["frame_count"], 0)
                self.assertGreater(clip["fps"], 0.0)
                cursor += clip["frame_count"]
            self.assertEqual(cursor, total_frames)

            bmin = manifest["bbox_min"]
            bmax = manifest["bbox_max"]
            self.assertEqual(len(bmin), 3)
            self.assertEqual(len(bmax), 3)
            for lo, hi in zip(bmin, bmax):
                self.assertTrue(math.isfinite(lo) and math.isfinite(hi))
                self.assertLess(lo, hi)

            # Check vat_pos.ktx2
            pos_img = read_ktx2(out_dir / "vat_pos.ktx2")
            self.assertEqual(pos_img.vk_format, VK_FORMAT_R16G16B16A16_SFLOAT)
            self.assertEqual(pos_img.type_size, 2)
            self.assertEqual(pos_img.width, v_count)
            self.assertEqual(pos_img.height, total_frames)
            self.assertEqual(pos_img.supercompression, SUPERCOMPRESSION_ZSTD)
            self.assertEqual(pos_img.level_count, 1)
            for ch in range(4):
                self.assertEqual(pos_img.dfd[28 + ch * 16 + 3] & 0xC0, 0xC0)
            pos_mip0 = np.frombuffer(pos_img.levels_raw[0], dtype="<f2").reshape(total_frames, v_count, 4)
            self.assertTrue(np.all(pos_mip0[..., 3] == np.float16(1.0)))
            idle_row = pos_mip0[0, :, :3].astype(np.float32)
            sleep_clip = manifest["clips"][9]
            sleep_row = pos_mip0[sleep_clip["start_row"], :, :3].astype(np.float32)
            self.assertGreater(float(np.abs(idle_row - sleep_row).mean()), 0.10)

            # Check vat_nrm.ktx2
            nrm_img = read_ktx2(out_dir / "vat_nrm.ktx2")
            self.assertEqual(nrm_img.vk_format, VK_FORMAT_R8G8B8A8_SNORM)
            self.assertEqual(nrm_img.type_size, 1)
            self.assertEqual(nrm_img.width, v_count)
            self.assertEqual(nrm_img.height, total_frames)
            self.assertEqual(nrm_img.supercompression, SUPERCOMPRESSION_ZSTD)
            self.assertEqual(nrm_img.level_count, 1)
            nrm_mip0 = np.frombuffer(nrm_img.levels_raw[0], dtype=np.int8).reshape(total_frames, v_count, 4)
            decoded_nrms = _decode_octa_normal(nrm_mip0[..., :2].astype(np.float32) / 127.0)
            nrm_lens = np.linalg.norm(decoded_nrms, axis=-1)
            self.assertTrue(np.allclose(nrm_lens, 1.0, atol=1e-4))
            self.assertTrue(np.all(nrm_mip0[..., 2] > 0))

            # Check sRGB-calibrated billboard_impostor.ktx2
            bb_path = out_dir / "billboard_impostor.ktx2"
            bb_img = read_ktx2(bb_path)
            self.assertEqual(bb_img.vk_format, VK_FORMAT_BC7_SRGB_BLOCK)
            self.assertEqual(bb_img.width, 256)
            self.assertEqual(bb_img.height, 256)
            self.assertEqual(bb_img.level_count, 9)
            bb_mip0 = decode_ktx2_mip0_map([bb_path])[bb_path]
            opaque = bb_mip0[..., 3] >= 128
            self.assertGreater(float(opaque.mean()), 0.15)
            # sRGB-calibrated brightness well above legacy dark 20.5 crush
            self.assertGreater(float(bb_mip0[opaque, :3].mean()), 80.0)

            mip_report = check_mipmaps(Path(tmp), strict_p2=False)
            self.assertTrue(mip_report["passed"], mip_report["errors"])

            # Check GLB validity & attributes
            glb_path = out_dir / VAT_MESH_FILENAME
            glb_audit = _audit_single_glb(glb_path, Path(tmp))
            self.assertEqual(glb_audit["triangles"], t_count)
            self.assertEqual(glb_audit["vertices"], v_count)
            self.assertLessEqual(glb_audit["verts_per_tri"], 1.8)

            raw = glb_path.read_bytes()
            js_len, = struct.unpack_from("<I", raw, 12)
            doc = json.loads(raw[20 : 20 + js_len])
            prim = doc["meshes"][0]["primitives"][0]
            attrs = prim["attributes"]
            for required_attr in ("POSITION", "NORMAL", "TANGENT", "TEXCOORD_0", "TEXCOORD_1", "COLOR_0", "JOINTS_0", "WEIGHTS_0"):
                self.assertIn(required_attr, attrs)
            self.assertEqual(len(doc["skins"][0]["joints"]), 19)

            # Verify v3 ~1.72m rest proportions
            pos_acc = doc["accessors"][attrs["POSITION"]]
            height_m = pos_acc["max"][1] - pos_acc["min"][1]
            self.assertGreaterEqual(height_m, 1.68)
            self.assertLessEqual(height_m, 1.78)

            # Verify TEXCOORD_1.x carries (vx + 0.5) / vertex_count
            bin_start = 20 + js_len + 8
            bin_buf = memoryview(raw)[bin_start:]
            uv1_acc = doc["accessors"][attrs["TEXCOORD_1"]]
            uv1_view = doc["bufferViews"][uv1_acc["bufferView"]]
            uv1_arr = np.frombuffer(
                bin_buf[uv1_view["byteOffset"] : uv1_view["byteOffset"] + uv1_view["byteLength"]],
                dtype="<f4",
            ).reshape(v_count, 2)
            expected_u = (np.arange(v_count, dtype=np.float32) + 0.5) / float(v_count)
            self.assertTrue(np.allclose(uv1_arr[:, 0], expected_u, atol=1e-6))

            # Verify all 19 joints (incl. R_Foot) are referenced by JOINTS_0 with weights summing to 1.0
            j_acc = doc["accessors"][attrs["JOINTS_0"]]
            j_view = doc["bufferViews"][j_acc["bufferView"]]
            j_arr = np.frombuffer(
                bin_buf[j_view["byteOffset"] : j_view["byteOffset"] + j_view["byteLength"]],
                dtype=np.uint8,
            ).reshape(v_count, 4)
            w_acc = doc["accessors"][attrs["WEIGHTS_0"]]
            w_view = doc["bufferViews"][w_acc["bufferView"]]
            w_arr = np.frombuffer(
                bin_buf[w_view["byteOffset"] : w_view["byteOffset"] + w_view["byteLength"]],
                dtype="<f4",
            ).reshape(v_count, 4)
            self.assertTrue(np.allclose(w_arr.sum(axis=1), 1.0, atol=1e-5))
            used_joints = set(j_arr[w_arr > 0.0].tolist())
            self.assertEqual(used_joints, set(range(19)))

    def test_checked_in_character_assets_match_manifest(self) -> None:
        char_dir = REPO_ROOT / "assets" / "kits" / "characters"
        manifest_path = char_dir / "vat_manifest.json"
        self.assertTrue(manifest_path.is_file(), f"Missing {manifest_path}")
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        self.assertEqual(manifest["mesh_file"], VAT_MESH_FILENAME)
        self.assertEqual(manifest["joint_names"], EXPECTED_JOINTS)
        self.assertEqual(manifest["r_foot_driven_by"], 18)
        self.assertEqual([c["name"] for c in manifest["clips"]], EXPECTED_CLIPS)
        for fname in (VAT_MESH_FILENAME, "vat_pos.ktx2", "vat_nrm.ktx2", "billboard_impostor.ktx2"):
            self.assertTrue((char_dir / fname).is_file(), f"Missing {fname}")
        self.assertFalse((char_dir / "humanoid_lod1.glb").exists(), "Retired humanoid_lod1.glb must not exist")
        pos_img = read_ktx2(char_dir / "vat_pos.ktx2")
        nrm_img = read_ktx2(char_dir / "vat_nrm.ktx2")
        self.assertEqual(pos_img.level_count, 1)
        self.assertEqual(nrm_img.level_count, 1)
        self.assertEqual(pos_img.width, manifest["vertex_count"])
        self.assertEqual(pos_img.height, manifest["total_frames"])
        self.assertEqual(nrm_img.width, manifest["vertex_count"])
        self.assertEqual(nrm_img.height, manifest["total_frames"])

    def test_crowd_vat_wesl_syntax_and_64b_struct_layout(self) -> None:
        wesl_path = REPO_ROOT / "assets" / "shaders" / "crowd_vat.wesl"
        self.assertTrue(wesl_path.is_file(), f"Missing {wesl_path}")
        text = wesl_path.read_text(encoding="utf-8")

        self.assertEqual(text.count("{"), text.count("}"))
        self.assertEqual(text.count("("), text.count(")"))

        size_bytes, fields = _wgsl_struct_size_64b(text, "CrowdInstance")
        self.assertEqual(size_bytes, 64)
        self.assertEqual(
            [(name, off, sz) for name, _, off, sz in fields],
            [
                ("world_pos", 0, 12),
                ("yaw", 12, 4),
                ("clip_frame_a", 16, 4),
                ("clip_frame_b", 20, 4),
                ("clip_blend", 24, 4),
                ("height_scale", 28, 4),
                ("palette_packed", 32, 16),
                ("flags_lod", 48, 16),
            ],
        )

        for token in (
            "vat_pos_tex",
            "vat_nrm_tex",
            "vat_sampler",
            "instances",
            "PREPASS_PIPELINE",
            "@vertex",
            "@fragment",
            "decode_octa_normal",
            "resolve_instance_tint",
        ):
            self.assertIn(token, text)

    def test_v13_zero_limp_bilateral_symmetry_and_sole_ground_guard(self) -> None:
        from bake_vat import _pose_frame

        build_canonical_humanoid()
        for clip_name, n_frames in (("Walk", 32), ("Run", 24), ("Carry", 32)):
            l_hips = []
            r_hips = []
            l_feet = []
            r_feet = []
            for f in range(n_frames):
                _, rot = _pose_frame(clip_name, f, n_frames)
                l_hips.append(float(rot[13, 0]))
                r_hips.append(float(rot[16, 0]))
                l_feet.append(float(rot[15, 0]))
                r_feet.append(float(rot[18, 0]))
            l_amp = max(l_hips) - min(l_hips)
            r_amp = max(r_hips) - min(r_hips)
            si_pct = abs(l_amp - r_amp) / (0.5 * (l_amp + r_amp)) * 100.0
            self.assertLess(si_pct, 2.5, f"{clip_name} symmetry index {si_pct:.2f}% >= 2.5%")
            # Verify R_Foot (18) matches L_Foot (15) amplitude symmetrically
            lf_amp = max(l_feet) - min(l_feet)
            rf_amp = max(r_feet) - min(r_feet)
            self.assertAlmostEqual(lf_amp, rf_amp, places=4)

        char_dir = REPO_ROOT / "assets" / "kits" / "characters"
        manifest = json.loads((char_dir / "vat_manifest.json").read_text(encoding="utf-8"))
        pos_img = read_ktx2(char_dir / "vat_pos.ktx2")
        pos_mip0 = np.frombuffer(pos_img.levels_raw[0], dtype="<f2").reshape(
            manifest["total_frames"], manifest["vertex_count"], 4
        )
        bmin_y = manifest["bbox_min"][1]
        bmax_y = manifest["bbox_max"][1]
        decoded_y = bmin_y + pos_mip0[..., 1].astype(np.float32) * (bmax_y - bmin_y)
        self.assertGreaterEqual(float(decoded_y.min()), -0.002, "VAT floor penetration detected")


if __name__ == "__main__":
    unittest.main()
