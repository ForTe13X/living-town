"""Unit tests for canonical v3 character baker, manifest, textures, and CI gates C1-C4."""

from __future__ import annotations

import filecmp
import json
from pathlib import Path
import shutil
import sys
from tempfile import TemporaryDirectory
import unittest

import numpy as np

ART_PIPELINE_DIR = Path(__file__).resolve().parent
REPO_ROOT = ART_PIPELINE_DIR.parents[1]
if str(ART_PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(ART_PIPELINE_DIR))

from bake_characters_v3 import (
    RETIRED_CHARACTER_GLBS,
    bake_character_textures_v3,
    compute_lod0_to_lod1_joint_map,
    fit_wardrobe_hair,
    parse_glb,
    read_accessor,
    verify_hair_alpha_coverage,
)
from check_fixture_catalog import (
    check_char_vram,
    check_character_manifest,
    check_character_rig_parity,
)
from check_normal_polarity import check_mipmaps, check_normal_polarity
from hair_base import hair_base
from ktx2_io import batch_encode_raw_mips


class CharactersV3BakerAndGatesTest(unittest.TestCase):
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

    def test_hair_bases_cover_the_actual_crown_after_decimation(self) -> None:
        directory = REPO_ROOT / "assets" / "kits" / "characters"
        for lod, tag in enumerate(("sculpt", "lod1")):
            published = directory / f"modular_wardrobe_v3_{tag}.glb"
            with TemporaryDirectory() as tmp:
                copy = Path(tmp) / published.name
                shutil.copyfile(published, copy)
                fit_wardrobe_hair(copy, lod)
                self.assertTrue(filecmp.cmp(copy, published, shallow=False), "stale hair geometry")
            base, faces = hair_base(lod)
            self.assertLessEqual(len(faces), (240, 96)[lod])
            doc, data = parse_glb(directory / f"cc0_human_v3_sculpt_lod{lod}.glb")
            body = doc["meshes"][0]["primitives"][0]
            skin = read_accessor(doc, data, body["attributes"]["POSITION"]).astype(float)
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

    def test_all_retired_character_glbs_absent_from_repo(self) -> None:
        assets = REPO_ROOT / "assets"
        for rel in RETIRED_CHARACTER_GLBS:
            self.assertFalse((assets / rel).exists(), f"Retired character GLB still present: {rel}")


if __name__ == "__main__":
    unittest.main()
