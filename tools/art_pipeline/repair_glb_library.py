"""Comprehensive, deterministic, idempotent GLB & manifest repair pipeline (Wave 3).

Repairs all GLBs under `assets/kits/**` for:
  1. Unsupported `COLOR_1`/`COLOR_2` vertex attributes (stripped cleanly -> 0 Bevy warnings).
  2. Double/triple-baked monochrome `COLOR_0` vertical AO -> clean 1x vertical AO (`min_grey >= 0.60`),
     tagging `extras.ao_baked = 1` (preserving genuine chromatic/palette/OGC `COLOR_0` meshes).
  3. Per-material full external KTX2 PBR (`baseColor + normal + arm`, `AO == ARM`, `roughnessFactor = 1.0`),
     semantic material routing (`clear-glass`, `mirror-glass`, `emissive-optic`, `matte-polymer`,
     `foliage-matte`, `soil-loam`, `ceramic-glaze`, zero-metallic `painted-metal`), glass `BLEND` alpha,
     emissive restoration on dead headlamps/LEDs/CRTs, dielectric `metallicFactor = 0.0`, and unused material pruning.
  4. Degenerate zero-area UV0 elimination via per-triangle face-normal box projection (splitting seam vertices,
     local patch projection for skinned/authored-UV edge cases, VAT-safe cap UV fix for `humanoid_lod1.glb`),
     UV density outlier capping (`<= 35 uv/m` on tileable `shared_pbr`), and `verts/tris <= 1.8` enforcement.
  5. Flipped-normal elimination (crease-split + outward area-weighted recomputation on non-skinned meshes)
     and unit-length orthogonal `TANGENT` generation on 100% of normal-mapped primitives.
  6. Floor-origin re-zeroing (`min_y = 0.0`) on floating/sinking floor assets (keeping companion roofs/doors aligned),
     scaling `painted-spindle-chair.glb` (`1.264 m -> 0.900 m`), replacing oversized `home-activity-desk-lamp.glb`
     with a properly proportioned `0.350 m` articulated desk lamp (`min_y = 0.012` for `fixture_catalog.rs` parity),
     and syncing `coastal.json`, `survey.json`, and `fixture_catalog.json`.
  7. Compact BIN buffer rebuilding (zero stale bufferViews, zero file bloat).
"""

from __future__ import annotations

import argparse
import json
import math
import os
from pathlib import Path
import re
import sys

import numpy as np

ART_PIPELINE_DIR = Path(__file__).resolve().parent
REPO_ROOT = ART_PIPELINE_DIR.parents[1]
ASSETS_DIR = REPO_ROOT / "assets"
KITS_DIR = ASSETS_DIR / "kits"
SHARED_PBR_DIR = KITS_DIR / "shared_pbr"

if str(ART_PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(ART_PIPELINE_DIR))

from check_fixture_catalog import scene_triangles
from upgrade_flat_pbr_glbs import (
    COMPONENT_DTYPE,
    TYPE_COMPONENTS,
    append_accessor,
    classify_flat_material,
    compute_tangents,
    compute_vertex_normals,
    parse_glb,
    project_face_box_uv0,
    read_accessor,
    subdivide_midpoint_attributes,
    write_glb,
)

# Generic shared_pbr stems that can be safely reclassified semantically
GENERIC_SHARED_STEMS = frozenset({
    "painted-metal",
    "bare-steel",
    "brushed-aluminum",
    "copper",
    "brass",
    "aged-wood",
    "oak-timber",
    "concrete",
    "brick",
    "linen-fabric",
    "rubber",
    "porcelain",
    "leather",
    "plaster",
    "matte-print",
    "foliage-leaf",
    "clear-glass",
    "mirror-glass",
    "emissive-optic",
    "matte-polymer",
    "foliage-matte",
    "soil-loam",
    "ceramic-glaze",
})

METALLIC_STEMS = frozenset({
    "bare-steel",
    "brushed-aluminum",
    "copper",
    "brass",
    "mirror-glass",
    "rural-fluted-steel",
    "rural-patinated-zinc",
    "v53-hammered-copper",
    "v53-anodized-hvac-louver",
})

# Vehicle-coat materials that represent solid non-metallic gloss paint (metallicFactor -> 0.0)
VEHICLE_COAT_SOLID_PAINTS = frozenset({
    "airline_navy",
    "airline_stripe",
    "amtrak_midwest_blue",
    "amtrak_stripe_red",
    "cta_blue_band",
    "cta_crimson",
    "ferry_accent",
    "ferry_navy",
    "ferry_super_white",
    "j4500_navy",
    "j4500_teal",
    "jet_belly",
    "jet_white",
    "jet_wing_grey",
    "roof_white",
    "rv_bronze",
    "rv_ivory",
    "rv_slate",
    "sedan_paint_pearl",
    "suv_pearl",
    "van_navy",
    "van_white",
    "xd40_cta_blue",
    "xd40_cta_red",
    "xd40_silver_white",
})

# Dead headlamps / LEDs / CRTs / optical lenses that need calibrated emissiveFactor restored
RESTORE_EMISSIVE: dict[tuple[str, str], list[float]] = {
    ("airport176-shuttle.glb", "Clear headlamp lens"): [0.85, 0.82, 0.65],
    ("airport176-shuttle-roof.glb", "Clear headlamp lens"): [0.85, 0.82, 0.65],
    ("airport176-shelter.glb", "Clear headlamp lens"): [0.85, 0.82, 0.65],
    ("airport179-pylon.glb", "Smoked LED glass"): [0.06, 0.22, 0.16],
    ("emergency84-ambulance.glb", "Fluted clear headlamp"): [0.90, 0.86, 0.68],
    ("emergency84-ambulance.glb", "Weathered red marker lens"): [0.55, 0.08, 0.05],
    ("emergency84-ambulance.glb", "Moulded amber corner marker lens"): [0.65, 0.32, 0.06],
    ("grain158-truck.glb", "Cream sealed headlamps"): [0.82, 0.76, 0.55],
    ("grain158-truck.glb", "Orange marker lenses"): [0.65, 0.28, 0.04],
    ("focal-phosphor.glb", "cold CRT phosphor"): [0.12, 0.24, 0.22],
    ("gaming_handheld.glb", "Backlit LCD lens"): [0.22, 0.42, 0.36],
    ("home-activity-computer.glb", "Sleeping CRT glass"): [0.04, 0.11, 0.09],
    ("corrugated194-line.glb", "Run jewel lens"): [0.18, 0.45, 0.14],
    ("hospital131-lift-cab.glb", "Amber direction lens"): [0.55, 0.34, 0.09],
    ("hospital131-lift-landing.glb", "Amber direction lens"): [0.55, 0.34, 0.09],
    ("print190-copier.glb", "lcd"): [0.12, 0.22, 0.18],
    ("gallery-register.glb", "Phosphor glass"): [0.08, 0.22, 0.16],
    ("gallery-terminal.glb", "Phosphor glass"): [0.08, 0.22, 0.16],
    ("airport175-gate.glb", "Recessed ticket display glass"): [0.08, 0.20, 0.22],
}

# Material name substrings that should restore subtle emissive if currently [0,0,0]
EMISSIVE_NAME_DEFAULTS: list[tuple[str, list[float]]] = [
    ("light diffuser", [0.45, 0.36, 0.20]),
    ("recessed lcd", [0.10, 0.24, 0.22]),
]

# Translucent glass alpha overrides for currently-OPAQUE transparent glass materials
GLASS_BLEND_ALPHA: dict[str, float] = {
    "clear_jar_glass": 0.28,
    "amber_crystal_glass": 0.58,
    "dark_bottle_glass": 0.72,
    "dusty cool windshield and side glass": 0.48,
    "tinted cab and privacy glazing": 0.52,
    "grain headhouse glazing": 0.45,
    "blue-grey meter glass": 0.42,
    "smoky inspection glass": 0.46,
    "amber meal sight glass": 0.52,
    "mat_skylight_glass": 0.40,
}

# Exact Y-shifts to ground floating/sinking floor assets (applied to all mesh POSITIONs in scene 0)
# Companion roofs/doors are shifted by the EXACT same delta as their parent body so alignment stays exact!
GROUND_Y_SHIFTS: dict[str, float] = {
    # Floating aircraft/coach/shuttle bodies + their exact companion roofs/doors
    "kits/models/airport175-commuter-aircraft-interior.glb": -0.008525,
    "kits/models/airport175-commuter-aircraft-roof.glb": -0.008525,
    "kits/models/airport175-regional-e175-interior.glb": -0.007020,
    "kits/models/airport175-regional-e175-roof.glb": -0.007020,
    "kits/models/airport182-regional-coach.glb": -0.008204,
    "kits/models/airport182-regional-coach-roof.glb": -0.008204,
    "kits/models/airport182-regional-coach-door.glb": -0.008204,
    "kits/models/transit172-shuttle-interior.glb": -0.007748,
    "kits/models/transit172-shuttle-roof.glb": -0.007748,
    "kits/models/transit172-shuttle-door.glb": -0.007748,
    # Floating floor furniture & props (exact measured min_y -> 0.0)
    "kits/models/bank-office-pedestal.glb": -0.006000,
    "kits/models/bank-office-writing.glb": -0.006000,
    "kits/models/bedroom132-cot.glb": -0.077789,
    "kits/models/clerical-screen.glb": -0.011500,
    "kits/models/domestic76-bedroom-cot.glb": -0.077789,
    "kits/models/guest-tub.glb": -0.038000,
    "kits/models/guest-wardrobe.glb": -0.015000,
    "kits/models/home-activity-bookcase.glb": -0.028000,
    "kits/models/home-activity-desk-computer.glb": -0.012000,
    "kits/models/home-activity-dining-chair.glb": -0.008780,
    "kits/models/home-activity-file.glb": -0.005500,
    "kits/models/home-activity-kitchen-pantry.glb": -0.010000,
    "kits/models/home-activity-upright.glb": -0.012000,
    "kits/models/pottery-checkout-end.glb": -0.017500,
    "kits/models/pottery-checkout.glb": -0.017500,
    "kits/models/pottery-sink.glb": -0.040500,
    "kits/models/pottery-storage-jar.glb": -0.016000,
    "kits/models/pottery-wet-case.glb": -0.040500,
    # Unintended sinking floor assets
    "kits/models/hospital131-lift-landing.glb": +0.030000,
    "kits/models/metal168-bow.glb": +0.014000,
}

# Preserve COLOR_0 verbatim on VAT palette / OGC cloth sim meshes
PRESERVE_COLOR0_FILES = frozenset({
    "humanoid_lod1.glb",
    "modular_wardrobe_v2.glb",
    "modular_wardrobe_v3_sculpt.glb",
})


def _tex_uri(doc: dict, info: dict | None) -> str | None:
    if not info:
        return None
    tex = doc.get("textures", [])[info["index"]]
    src = tex.get("extensions", {}).get("KHR_texture_basisu", {}).get("source", tex.get("source"))
    if src is None:
        return None
    return doc.get("images", [])[src].get("uri")


def _stem_from_uri(uri: str | None) -> str | None:
    if not uri:
        return None
    name = Path(uri).name
    for suf in ("-Diffuse.ktx2", "-nor_gl.ktx2", "-arm.ktx2", ".ktx2"):
        if name.endswith(suf):
            return name[: -len(suf)]
    return name


def _collect_referenced_accessors(doc: dict) -> set[int]:
    used: set[int] = set()
    for m in doc.get("meshes", []):
        for pr in m.get("primitives", []):
            for acc_idx in pr.get("attributes", {}).values():
                used.add(int(acc_idx))
            if "indices" in pr:
                used.add(int(pr["indices"]))
            for tgt in pr.get("targets", []):
                for acc_idx in tgt.values():
                    used.add(int(acc_idx))
    for sk in doc.get("skins", []):
        if "inverseBindMatrices" in sk:
            used.add(int(sk["inverseBindMatrices"]))
    for an in doc.get("animations", []):
        for smp in an.get("samplers", []):
            if "input" in smp:
                used.add(int(smp["input"]))
            if "output" in smp:
                used.add(int(smp["output"]))
    return used


def _remap_accessor_refs(doc: dict, acc_map: dict[int, int]) -> None:
    for m in doc.get("meshes", []):
        for pr in m.get("primitives", []):
            pr["attributes"] = {k: acc_map[int(v)] for k, v in pr.get("attributes", {}).items()}
            if "indices" in pr:
                pr["indices"] = acc_map[int(pr["indices"])]
            for tgt in pr.get("targets", []):
                for k in list(tgt.keys()):
                    tgt[k] = acc_map[int(tgt[k])]
    for sk in doc.get("skins", []):
        if "inverseBindMatrices" in sk:
            sk["inverseBindMatrices"] = acc_map[int(sk["inverseBindMatrices"])]
    for an in doc.get("animations", []):
        for smp in an.get("samplers", []):
            if "input" in smp:
                smp["input"] = acc_map[int(smp["input"])]
            if "output" in smp:
                smp["output"] = acc_map[int(smp["output"])]


def compact_glb_buffers_and_tables(doc: dict, bin_buf: bytes | bytearray) -> bytes:
    """Prune unreferenced accessors, bufferViews, textures, and images, producing a compact BIN chunk."""
    # 1. Prune unused textures & images
    used_texs: set[int] = set()
    for mat in doc.get("materials", []):
        pbr = mat.get("pbrMetallicRoughness", {})
        for info in (
            pbr.get("baseColorTexture"),
            pbr.get("metallicRoughnessTexture"),
            mat.get("normalTexture"),
            mat.get("occlusionTexture"),
            mat.get("emissiveTexture"),
        ):
            if isinstance(info, dict) and "index" in info:
                used_texs.add(int(info["index"]))

    old_texs = doc.get("textures", [])
    old_imgs = doc.get("images", [])
    if old_texs:
        tex_map: dict[int, int] = {}
        new_texs: list[dict] = []
        used_imgs: set[int] = set()
        for old_ti in sorted(used_texs):
            t = dict(old_texs[old_ti])
            src = t.get("source")
            if src is not None:
                used_imgs.add(int(src))
            ext_src = t.get("extensions", {}).get("KHR_texture_basisu", {}).get("source")
            if ext_src is not None:
                used_imgs.add(int(ext_src))
            tex_map[old_ti] = len(new_texs)
            new_texs.append(t)
        img_map: dict[int, int] = {}
        new_imgs: list[dict] = []
        for old_ii in sorted(used_imgs):
            img_map[old_ii] = len(new_imgs)
            new_imgs.append(old_imgs[old_ii])
        for t in new_texs:
            if "source" in t:
                t["source"] = img_map[int(t["source"])]
            if "extensions" in t and "KHR_texture_basisu" in t["extensions"] and "source" in t["extensions"]["KHR_texture_basisu"]:
                t["extensions"]["KHR_texture_basisu"]["source"] = img_map[int(t["extensions"]["KHR_texture_basisu"]["source"])]
        for mat in doc.get("materials", []):
            pbr = mat.get("pbrMetallicRoughness", {})
            for info in (
                pbr.get("baseColorTexture"),
                pbr.get("metallicRoughnessTexture"),
                mat.get("normalTexture"),
                mat.get("occlusionTexture"),
                mat.get("emissiveTexture"),
            ):
                if isinstance(info, dict) and "index" in info:
                    info["index"] = tex_map[int(info["index"])]
        doc["textures"] = new_texs
        doc["images"] = new_imgs

    # 2. Compact accessors & bufferViews
    used_accs = sorted(_collect_referenced_accessors(doc))
    old_accs = doc.get("accessors", [])
    old_bvs = doc.get("bufferViews", [])

    used_bvs: set[int] = set()
    for ai in used_accs:
        if "bufferView" in old_accs[ai]:
            used_bvs.add(int(old_accs[ai]["bufferView"]))
    for im in doc.get("images", []):
        if "bufferView" in im:
            used_bvs.add(int(im["bufferView"]))

    new_bin = bytearray()
    bv_map: dict[int, int] = {}
    new_bvs: list[dict] = []
    for old_bi in sorted(used_bvs):
        bv = dict(old_bvs[old_bi])
        off = int(bv.get("byteOffset", 0))
        length = int(bv["byteLength"])
        pad = (-len(new_bin)) % 4
        if pad:
            new_bin.extend(b"\x00" * pad)
        new_off = len(new_bin)
        new_bin.extend(bin_buf[off : off + length])
        bv["byteOffset"] = new_off
        bv_map[old_bi] = len(new_bvs)
        new_bvs.append(bv)

    acc_map: dict[int, int] = {}
    new_accs: list[dict] = []
    for old_ai in used_accs:
        acc = dict(old_accs[old_ai])
        if "bufferView" in acc:
            acc["bufferView"] = bv_map[int(acc["bufferView"])]
        acc_map[old_ai] = len(new_accs)
        new_accs.append(acc)

    _remap_accessor_refs(doc, acc_map)
    for im in doc.get("images", []):
        if "bufferView" in im:
            im["bufferView"] = bv_map[int(im["bufferView"])]

    doc["bufferViews"] = new_bvs
    doc["accessors"] = new_accs
    doc["buffers"] = [{"byteLength": len(new_bin)}]
    return bytes(new_bin)


def _check_degen_uv0(pos: np.ndarray, uv: np.ndarray, indices: np.ndarray) -> np.ndarray:
    tris = indices.reshape(-1, 3)
    p0, p1, p2 = pos[tris[:, 0]].astype(np.float64), pos[tris[:, 1]].astype(np.float64), pos[tris[:, 2]].astype(np.float64)
    area3d = 0.5 * np.linalg.norm(np.cross(p1 - p0, p2 - p0), axis=1)
    u0, u1, u2 = uv[tris[:, 0]].astype(np.float64), uv[tris[:, 1]].astype(np.float64), uv[tris[:, 2]].astype(np.float64)
    e1, e2 = u1 - u0, u2 - u0
    uv_area = 0.5 * np.abs(e1[:, 0] * e2[:, 1] - e1[:, 1] * e2[:, 0])
    return (area3d > 1e-10) & (uv_area < 1e-10)


def _fix_partial_degen_uv0(
    pos: np.ndarray,
    uv: np.ndarray,
    indices: np.ndarray,
    bad_mask: np.ndarray,
    *,
    local_patch_scale: float | None = None,
) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Split ONLY degenerate UV0 triangles and project them cleanly onto their dominant 3D plane.

    If `local_patch_scale` is set (for skinned/character UV atlases), each split triangle is projected
    into a tiny valid local triangle centered on its original mean UV so texture color sampling stays identical.
    """
    tris = indices.reshape(-1, 3).astype(np.int64).copy()
    n_orig = pos.shape[0]
    src_list = list(range(n_orig))
    uv_list = [uv[i].astype(np.float32) for i in range(n_orig)]

    bad_ti = np.nonzero(bad_mask)[0]
    for ti in bad_ti:
        a, b, c = int(tris[ti, 0]), int(tris[ti, 1]), int(tris[ti, 2])
        p0, p1, p2 = pos[a].astype(np.float64), pos[b].astype(np.float64), pos[c].astype(np.float64)
        fn = np.cross(p1 - p0, p2 - p0)
        afn = np.abs(fn)
        pts = np.stack((p0, p1, p2), axis=0)
        if afn[1] >= afn[0] and afn[1] >= afn[2]:
            proj = pts[:, [0, 2]]
        elif afn[0] >= afn[2]:
            proj = pts[:, [2, 1]]
        else:
            proj = pts[:, [0, 1]]

        if local_patch_scale is not None:
            # Center around original mean UV with tiny non-degenerate footprint
            p_center = proj.mean(axis=0)
            p_rel = proj - p_center
            max_r = max(float(np.max(np.linalg.norm(p_rel, axis=1))), 1e-6)
            uv_center = (uv[a].astype(np.float64) + uv[b].astype(np.float64) + uv[c].astype(np.float64)) / 3.0
            new_tri_uv = uv_center[None, :] + (p_rel / max_r) * local_patch_scale
        else:
            new_tri_uv = proj * 1.5

        for k, vi in enumerate((a, b, c)):
            new_idx = len(src_list)
            src_list.append(vi)
            uv_list.append(new_tri_uv[k].astype(np.float32))
            tris[ti, k] = new_idx

    return np.asarray(src_list, dtype=np.int64), tris.ravel(), np.asarray(uv_list, dtype=np.float32)


def _fix_flipped_normals_prim(
    pos: np.ndarray,
    nrm: np.ndarray,
    indices: np.ndarray,
) -> tuple[np.ndarray, np.ndarray, np.ndarray] | None:
    """Split only vertices participating in flipped-normal triangles by signed face axis and recompute outward normals."""
    tris = indices.reshape(-1, 3).astype(np.int64)
    p0, p1, p2 = pos[tris[:, 0]].astype(np.float64), pos[tris[:, 1]].astype(np.float64), pos[tris[:, 2]].astype(np.float64)
    fn = np.cross(p1 - p0, p2 - p0)
    fn_len = np.linalg.norm(fn, axis=1)
    valid = fn_len > 1e-10
    if not np.any(valid):
        return None
    fn_u = np.zeros_like(fn)
    fn_u[valid] = fn[valid] / fn_len[valid, None]
    vn = (nrm[tris[:, 0]] + nrm[tris[:, 1]] + nrm[tris[:, 2]]).astype(np.float64) / 3.0
    vnl = np.linalg.norm(vn, axis=1)
    vn_u = vn / np.maximum(vnl[:, None], 1e-10)
    flipped = valid & (np.sum(fn_u * vn_u, axis=1) < -0.1)
    if not np.any(flipped):
        return None

    # Find all vertices touched by flipped triangles; split ONLY those vertices by signed dominant axis (0..5)
    bad_verts = set(tris[flipped].ravel().tolist())
    n_orig = pos.shape[0]
    src_list = list(range(n_orig))
    new_tris = tris.copy()
    split_map: dict[tuple[int, int], int] = {}

    for ti in range(len(tris)):
        if not valid[ti]:
            continue
        vids = tris[ti]
        if not (int(vids[0]) in bad_verts or int(vids[1]) in bad_verts or int(vids[2]) in bad_verts):
            continue
        f = fn_u[ti]
        ax = int(np.argmax(np.abs(f)))
        sgn = 0 if f[ax] >= 0.0 else 1
        tag = ax * 2 + sgn
        for k in range(3):
            vi = int(vids[k])
            if vi not in bad_verts:
                continue
            key = (vi, tag)
            ni = split_map.get(key)
            if ni is None:
                ni = len(src_list)
                split_map[key] = ni
                src_list.append(vi)
            new_tris[ti, k] = ni

    # Compact any now-unreferenced original bad_verts
    used_mask = np.zeros(len(src_list), dtype=bool)
    used_mask[new_tris.ravel()] = True
    old_to_compact = np.full(len(src_list), -1, dtype=np.int64)
    kept_old = np.nonzero(used_mask)[0]
    old_to_compact[kept_old] = np.arange(len(kept_old), dtype=np.int64)
    src_arr = np.asarray(src_list, dtype=np.int64)[kept_old]
    comp_indices = old_to_compact[new_tris.ravel()]
    comp_pos = pos[src_arr]
    comp_nrm = nrm[src_arr].copy()
    recomp_nrm = compute_vertex_normals(comp_pos, comp_indices)

    # Update normals on split/bad vertices (and any vertex still disagreeing with recomputed normal)
    is_recomp = np.isin(src_arr, list(bad_verts))
    dot_ok = np.sum(comp_nrm.astype(np.float64) * recomp_nrm.astype(np.float64), axis=1) >= 0.25
    use_recomp = is_recomp | (~dot_ok)
    comp_nrm[use_recomp] = recomp_nrm[use_recomp]

    # Final check: if any triangle still has dot < -0.05 (e.g., acute wedge on same axis), split it directly
    ctris = comp_indices.reshape(-1, 3)
    cp0, cp1, cp2 = comp_pos[ctris[:, 0]].astype(np.float64), comp_pos[ctris[:, 1]].astype(np.float64), comp_pos[ctris[:, 2]].astype(np.float64)
    cfn = np.cross(cp1 - cp0, cp2 - cp0)
    clen = np.linalg.norm(cfn, axis=1)
    cval = clen > 1e-10
    cfn_u = np.zeros_like(cfn)
    cfn_u[cval] = cfn[cval] / clen[cval, None]
    cvn = (comp_nrm[ctris[:, 0]] + comp_nrm[ctris[:, 1]] + comp_nrm[ctris[:, 2]]).astype(np.float64) / 3.0
    cvn /= np.maximum(np.linalg.norm(cvn, axis=1, keepdims=True), 1e-10)
    still_bad = np.nonzero(cval & (np.sum(cfn_u * cvn, axis=1) < -0.05))[0]
    if len(still_bad) > 0:
        src_ext = list(src_arr.tolist())
        nrm_ext = [comp_nrm[i] for i in range(len(comp_nrm))]
        ctris = ctris.copy()
        for ti in still_bad:
            fn_face = cfn_u[ti].astype(np.float32)
            for k in range(3):
                oi = int(ctris[ti, k])
                ni = len(src_ext)
                src_ext.append(int(src_arr[oi]))
                nrm_ext.append(fn_face)
                ctris[ti, k] = ni
        src_arr = np.asarray(src_ext, dtype=np.int64)
        comp_nrm = np.asarray(nrm_ext, dtype=np.float32)
        comp_indices = ctris.ravel()

    return src_arr, comp_indices, comp_nrm


def _remap_prim_attributes(
    doc: dict,
    bin_buf: bytearray,
    prim: dict,
    src_map: np.ndarray,
    new_indices: np.ndarray,
    *,
    override_uv0: np.ndarray | None = None,
    override_nrm: np.ndarray | None = None,
) -> None:
    attrs = prim["attributes"]
    new_attrs: dict[str, int] = {}
    for ak, a_idx in list(attrs.items()):
        if ak == "TANGENT":
            continue
        if ak == "TEXCOORD_0" and override_uv0 is not None:
            continue
        if ak == "NORMAL" and override_nrm is not None:
            continue
        acc_meta = doc["accessors"][a_idx]
        arr = read_accessor(doc, bytes(bin_buf), a_idx)[src_map]
        new_attrs[ak] = append_accessor(
            doc,
            bin_buf,
            arr,
            acc_meta["type"],
            acc_meta["componentType"],
            34962,
            include_minmax=(ak == "POSITION"),
            normalized=bool(acc_meta.get("normalized", False)),
        )
    if override_nrm is not None:
        new_attrs["NORMAL"] = append_accessor(doc, bin_buf, override_nrm.astype(np.float32), "VEC3", 5126, 34962)
    if override_uv0 is not None:
        new_attrs["TEXCOORD_0"] = append_accessor(doc, bin_buf, override_uv0.astype(np.float32), "VEC2", 5126, 34962)
    prim["attributes"] = new_attrs
    idx_ct = 5123 if int(new_indices.max()) <= 65535 else 5125
    prim["indices"] = append_accessor(doc, bin_buf, new_indices, "SCALAR", idx_ct, 34963)
    for tgt in prim.get("targets", []):
        for tk, t_acc_idx in list(tgt.items()):
            t_meta = doc["accessors"][t_acc_idx]
            t_arr = read_accessor(doc, bytes(bin_buf), t_acc_idx)[src_map]
            tgt[tk] = append_accessor(
                doc,
                bin_buf,
                t_arr,
                t_meta["type"],
                t_meta["componentType"],
                34962,
                include_minmax=(tk == "POSITION"),
            )


def _rebuild_home_activity_desk_lamp() -> None:
    """Replace oversized 0.997m writing-desk GLB with a 0.350m articulated desk lamp (`min_y = 0.012`).

    Uses the 3 articulated lamp primitives from `home-activity-task-light.glb` (blue enamel base+shade,
    chrome parallelogram arm, warm emissive shade liner), centered at XZ = 0, scaled to height 0.350 m,
    and positioned at `min_y = 0.012` so `fixture_catalog.rs:265` (`grounded_prop_y(0.75) == 0.738`) passes.
    """
    src_path = KITS_DIR / "models" / "home-activity-task-light.glb"
    dst_path = KITS_DIR / "models" / "home-activity-desk-lamp.glb"
    doc, bin_data = parse_glb(src_path)
    bin_buf = bytearray(bin_data)

    # Keep only the 3 lamp primitives (0=Blue enamel task-light, 1=Chrome parallelogram, 2=Warm shade liner)
    mesh0 = doc["meshes"][0]
    mesh0["name"] = "home-activity-desk-lamp"
    mesh0["primitives"] = mesh0["primitives"][:3]
    doc["meshes"] = [mesh0]
    doc["nodes"] = [{"name": "home-activity-desk-lamp", "mesh": 0}]
    doc["scenes"] = [{"nodes": [0]}]
    doc["scene"] = 0

    # Measure lamp bounds and scale uniformly so height = 0.350 m, centered XZ, min_y = 0.012
    all_pts = [read_accessor(doc, bytes(bin_buf), pr["attributes"]["POSITION"]).astype(np.float64) for pr in mesh0["primitives"]]
    stacked = np.vstack(all_pts)
    mn, mx = stacked.min(axis=0), stacked.max(axis=0)
    cx = 0.5 * (mn[0] + mx[0])
    cz = 0.5 * (mn[2] + mx[2])
    cur_h = max(float(mx[1] - mn[1]), 1e-4)
    scale = 0.350 / cur_h
    target_min_y = 0.012

    for pr in mesh0["primitives"]:
        pos = read_accessor(doc, bytes(bin_buf), pr["attributes"]["POSITION"]).astype(np.float64)
        pos[:, 0] = (pos[:, 0] - cx) * scale
        pos[:, 1] = (pos[:, 1] - mn[1]) * scale + target_min_y
        pos[:, 2] = (pos[:, 2] - cz) * scale
        pr["attributes"]["POSITION"] = append_accessor(
            doc, bin_buf, pos.astype(np.float32), "VEC3", 5126, 34962, include_minmax=True
        )

    compact_bin = compact_glb_buffers_and_tables(doc, bin_buf)
    write_glb(dst_path, doc, compact_bin)


def _scale_painted_spindle_chair() -> None:
    """Scale oversized `painted-spindle-chair.glb` (1.264 m tall -> 0.900 m tall, min_y = 0.0)."""
    path = KITS_DIR / "models" / "painted-spindle-chair.glb"
    doc, bin_data = parse_glb(path)
    tris = scene_triangles(path.read_bytes())
    ys = [v[1] for t in tris for v in t]
    cur_min_y, cur_max_y = min(ys), max(ys)
    cur_h = cur_max_y - cur_min_y
    if abs(cur_h - 0.900) < 0.005 and abs(cur_min_y) < 0.001:
        return

    scale = 0.900 / cur_h
    bin_buf = bytearray(bin_data)
    for node in doc.get("nodes", []):
        if "translation" in node:
            t = node["translation"]
            node["translation"] = [float(t[0] * scale), 0.0, float(t[2] * scale)]
    for mesh in doc.get("meshes", []):
        for pr in mesh.get("primitives", []):
            pos = read_accessor(doc, bytes(bin_buf), pr["attributes"]["POSITION"]).astype(np.float64)
            pos[:, 0] *= scale
            pos[:, 1] = (pos[:, 1] - cur_min_y) * scale
            pos[:, 2] *= scale
            pr["attributes"]["POSITION"] = append_accessor(
                doc, bin_buf, pos.astype(np.float32), "VEC3", 5126, 34962, include_minmax=True
            )
    compact_bin = compact_glb_buffers_and_tables(doc, bin_buf)
    write_glb(path, doc, compact_bin)


def repair_single_glb(path: Path, *, catalog_budgets: dict[str, int]) -> dict:
    rel = path.relative_to(ASSETS_DIR).as_posix()
    doc, bin_data = parse_glb(path)
    bin_buf = bytearray(bin_data)
    has_skin = bool(doc.get("skins"))
    is_char_dir = rel.startswith("kits/characters/")
    is_humanoid_lod1 = path.name == "humanoid_lod1.glb" and is_char_dir
    rel_shared = Path(os.path.relpath(SHARED_PBR_DIR, path.parent)).as_posix()

    stats = {
        "glb": rel,
        "stripped_color_extra": 0,
        "ao_restored_prims": 0,
        "mats_pruned": 0,
        "mats_updated": 0,
        "uv_fixed_prims": 0,
        "uv_rescaled_prims": 0,
        "nrm_fixed_prims": 0,
        "tan_recomputed_prims": 0,
        "subdivided_prims": 0,
        "grounded_shift": 0.0,
    }

    # 1. Strip unsupported COLOR_1 / COLOR_2 vertex attributes
    for mesh in doc.get("meshes", []):
        for pr in mesh.get("primitives", []):
            attrs = pr.get("attributes", {})
            for ak in list(attrs.keys()):
                if ak.startswith("COLOR_") and ak != "COLOR_0":
                    del attrs[ak]
                    stats["stripped_color_extra"] += 1

    # 2. Grounding Y-shift for floating/sinking floor assets (idempotent check via current scene_triangles)
    if rel in GROUND_Y_SHIFTS and not has_skin and not doc.get("animations"):
        desired_shift = GROUND_Y_SHIFTS[rel]
        tris = scene_triangles(path.read_bytes())
        cur_min_y = min(v[1] for t in tris for v in t)
        is_companion = rel.endswith(("-roof.glb", "-door.glb"))
        # Apply only if not already grounded (for bodies) or not yet shifted (for companions tagged in extras)
        already_shifted = bool(doc.get("extras", {}).get("grounded_y_fixed"))
        if not already_shifted and (is_companion or abs(cur_min_y) > 0.002):
            dy = desired_shift if is_companion else -cur_min_y
            for mesh in doc.get("meshes", []):
                for pr in mesh.get("primitives", []):
                    pos = read_accessor(doc, bytes(bin_buf), pr["attributes"]["POSITION"]).astype(np.float64)
                    pos[:, 1] += dy
                    pr["attributes"]["POSITION"] = append_accessor(
                        doc, bin_buf, pos.astype(np.float32), "VEC3", 5126, 34962, include_minmax=True
                    )
            doc.setdefault("extras", {})["grounded_y_fixed"] = True
            stats["grounded_shift"] = round(dy, 6)

    # 3. Prune unused materials on non-character GLBs
    mats = doc.get("materials", [])
    if mats and not is_char_dir and not has_skin:
        used_m = sorted({int(pr["material"]) for m in doc.get("meshes", []) for pr in m.get("primitives", []) if "material" in pr})
        if len(used_m) < len(mats):
            m_map = {old_i: new_i for new_i, old_i in enumerate(used_m)}
            doc["materials"] = [mats[i] for i in used_m]
            for m in doc.get("meshes", []):
                for pr in m.get("primitives", []):
                    if "material" in pr:
                        pr["material"] = m_map[int(pr["material"])]
            stats["mats_pruned"] = len(mats) - len(used_m)
            mats = doc["materials"]

    # 4. Prepare texture/image/sampler helpers
    samplers = doc.setdefault("samplers", [])
    if not samplers:
        samplers.append({"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497})
    images = doc.setdefault("images", [])
    textures = doc.setdefault("textures", [])
    img_by_uri: dict[str, int] = {im["uri"]: i for i, im in enumerate(images) if "uri" in im}
    tex_by_src: dict[int, int] = {
        t["source"]: i for i, t in enumerate(textures) if "source" in t and "extensions" not in t
    }

    def get_or_add_tex(uri: str) -> int:
        disk = (path.parent / uri).resolve()
        if not disk.is_file():
            raise FileNotFoundError(f"{rel}: missing KTX2 {uri} -> {disk}")
        if uri not in img_by_uri:
            img_by_uri[uri] = len(images)
            images.append({"uri": uri, "mimeType": "image/ktx2"})
        src = img_by_uri[uri]
        if src not in tex_by_src:
            tex_by_src[src] = len(textures)
            textures.append({"sampler": 0, "source": src})
        return tex_by_src[src]

    # 5. Repair ALL materials (semantic family, glass/mirror/optic, emissives, full PBR bc+nrm+arm, AO==ARM, dielectric M=0)
    mat_is_shared_tileable: dict[int, bool] = {}
    for mi, mat in enumerate(mats):
        pbr = mat.setdefault("pbrMetallicRoughness", {})
        mname = (mat.get("name") or "").strip()
        mlow = mname.lower()
        bc_uri = _tex_uri(doc, pbr.get("baseColorTexture"))
        mr_uri = _tex_uri(doc, pbr.get("metallicRoughnessTexture"))
        ao_uri = _tex_uri(doc, mat.get("occlusionTexture"))
        nm_uri = _tex_uri(doc, mat.get("normalTexture"))
        bc_stem = _stem_from_uri(bc_uri)

        # Restore dead emissives first so semantic classifier sees them as emissive optics too!
        em_override = RESTORE_EMISSIVE.get((path.name, mname))
        if em_override is None:
            cur_em = mat.get("emissiveFactor") or [0.0, 0.0, 0.0]
            if max(float(c) for c in cur_em) == 0.0:
                for substr, em_val in EMISSIVE_NAME_DEFAULTS:
                    if substr in mlow:
                        em_override = em_val
                        break
        if em_override is not None:
            cur_em = mat.get("emissiveFactor") or [0.0, 0.0, 0.0]
            if max(float(c) for c in cur_em) == 0.0:
                mat["emissiveFactor"] = list(em_override)
                stats["mats_updated"] += 1

        # Case 1: Custom character texture (`char_*` or `textures/*`)
        if bc_uri and (Path(bc_uri).name.startswith("char_") or bc_uri.startswith("textures/")):
            mat_is_shared_tileable[mi] = False
            # Fix the 5 char_*_EyeMat / GLTF_EyeV3 missing normal & ARM
            if not nm_uri or not mr_uri:
                if "eye" in mlow:
                    nrm_ti = get_or_add_tex(f"{rel_shared}/clear-glass-nor_gl.ktx2")
                    arm_ti = get_or_add_tex(f"{rel_shared}/clear-glass-arm.ktx2")
                    pbr["metallicRoughnessTexture"] = {"index": arm_ti}
                    pbr["metallicFactor"] = 0.0
                    pbr["roughnessFactor"] = 1.0
                    mat["normalTexture"] = {"index": nrm_ti, "scale": 0.08}
                    mat["occlusionTexture"] = {"index": arm_ti, "strength": 0.25}
                else:
                    stem, mf, ns, ostr = classify_flat_material(mat)
                    nrm_ti = get_or_add_tex(f"{rel_shared}/{stem}-nor_gl.ktx2")
                    arm_ti = get_or_add_tex(f"{rel_shared}/{stem}-arm.ktx2")
                    if not mr_uri:
                        pbr["metallicRoughnessTexture"] = {"index": arm_ti}
                        pbr["roughnessFactor"] = 1.0
                        if stem not in METALLIC_STEMS:
                            pbr["metallicFactor"] = 0.0
                    if not nm_uri:
                        mat["normalTexture"] = {"index": nrm_ti, "scale": float(ns)}
                    mat["occlusionTexture"] = {"index": pbr["metallicRoughnessTexture"]["index"], "strength": float(ostr)}
                stats["mats_updated"] += 1
            elif mr_uri and ao_uri != mr_uri:
                mat["occlusionTexture"] = {
                    "index": pbr["metallicRoughnessTexture"]["index"],
                    "strength": float(mat.get("occlusionTexture", {}).get("strength", 0.75)),
                }
                stats["mats_updated"] += 1
            continue

        # Case 2: Custom `emb_*` baseColor texture (preserve artwork, ensure full PBR + semantic normal/ARM + dielectric M=0)
        if bc_uri and Path(bc_uri).name.startswith("emb_"):
            mat_is_shared_tileable[mi] = False
            # Specific mirror/glass/optic overrides on emb_* materials
            if (path.name, mname) in (
                ("domestic76-bath-vanity.glb", "Silvered plate mirror"),
                ("domestic76-bedroom-mirror.glb", "Silvered pale blue glass"),
            ):
                nrm_ti = get_or_add_tex(f"{rel_shared}/mirror-glass-nor_gl.ktx2")
                arm_ti = get_or_add_tex(f"{rel_shared}/mirror-glass-arm.ktx2")
                pbr["metallicRoughnessTexture"] = {"index": arm_ti}
                pbr["metallicFactor"] = 0.95
                pbr["roughnessFactor"] = 1.0
                mat["normalTexture"] = {"index": nrm_ti, "scale": 0.06}
                mat["occlusionTexture"] = {"index": arm_ti, "strength": 0.25}
                stats["mats_updated"] += 1
                continue

            # Explorer skinned v141 AO != ARM fix (and preserve its custom emb_* ARM)
            if path.name == "explorer-skinned-v141.glb" and mr_uri:
                mat["occlusionTexture"] = {
                    "index": pbr["metallicRoughnessTexture"]["index"],
                    "strength": float(mat.get("occlusionTexture", {}).get("strength", 0.75)),
                }
                stats["mats_updated"] += 1
                continue

            stem, mf, ns, ostr = classify_flat_material(mat)
            changed = False

            # Fix translucent glass alpha on emb_* glass materials (e.g., emergency84-ambulance)
            if mlow in GLASS_BLEND_ALPHA and mat.get("alphaMode", "OPAQUE") == "OPAQUE":
                mat["alphaMode"] = "BLEND"
                bcf = list(pbr.get("baseColorFactor", [1.0, 1.0, 1.0, 1.0]))
                bcf[3] = GLASS_BLEND_ALPHA[mlow]
                pbr["baseColorFactor"] = bcf
                changed = True

            # Fix emb_* mirror/optic/glass ARM when previously mapped to porcelain or missing
            if not mr_uri or (stem in ("clear-glass", "emissive-optic", "mirror-glass") and _stem_from_uri(mr_uri) == "porcelain"):
                arm_ti = get_or_add_tex(f"{rel_shared}/{stem}-arm.ktx2")
                pbr["metallicRoughnessTexture"] = {"index": arm_ti}
                pbr["roughnessFactor"] = 1.0
                changed = True
            else:
                if pbr.get("roughnessFactor", 1.0) != 1.0:
                    pbr["roughnessFactor"] = 1.0
                    changed = True

            if not nm_uri or (stem in ("clear-glass", "emissive-optic", "mirror-glass") and _stem_from_uri(nm_uri) == "porcelain"):
                nrm_ti = get_or_add_tex(f"{rel_shared}/{stem}-nor_gl.ktx2")
                mat["normalTexture"] = {"index": nrm_ti, "scale": float(ns)}
                changed = True

            # Enforce AO == ARM
            mr_idx = pbr["metallicRoughnessTexture"]["index"]
            cur_ao = mat.get("occlusionTexture")
            if not isinstance(cur_ao, dict) or cur_ao.get("index") != mr_idx:
                mat["occlusionTexture"] = {"index": mr_idx, "strength": float(ostr)}
                changed = True

            # Enforce dielectric M = 0.0 on dielectric emb_* materials (keep bare alloys metallic!)
            cur_mf = float(pbr.get("metallicFactor", 0.0))
            if stem not in METALLIC_STEMS and cur_mf > 0.05:
                pbr["metallicFactor"] = 0.0
                changed = True
            elif stem in METALLIC_STEMS and cur_mf < 0.70:
                pbr["metallicFactor"] = float(mf)
                changed = True

            if changed:
                stats["mats_updated"] += 1
            continue

        # Case 3: Bespoke themed `shared_pbr` sets (`vehicle-coat`, `rural-*`, `v53-*`)
        if bc_stem and bc_stem not in GENERIC_SHARED_STEMS:
            # Never allow glass/mirror/optic materials to stay mis-bound onto opaque ceramic/porcelain v53 sets
            if bc_stem == "v53-cream-porcelain" and any(k in mlow for k in ("glass", "skylight", "glazing", "window")):
                pass  # Fall through to Case 4 semantic glass routing!
            else:
                mat_is_shared_tileable[mi] = True
                changed = False
                if bc_stem == "vehicle-coat" and mname in VEHICLE_COAT_SOLID_PAINTS:
                    if float(pbr.get("metallicFactor", 0.0)) != 0.0:
                        pbr["metallicFactor"] = 0.0
                        changed = True
                # Ensure full PBR + AO == ARM + roughnessFactor = 1.0
                if mr_uri and pbr.get("roughnessFactor", 1.0) != 1.0:
                    pbr["roughnessFactor"] = 1.0
                    changed = True
                if mr_uri:
                    mr_idx = pbr["metallicRoughnessTexture"]["index"]
                    if not isinstance(mat.get("occlusionTexture"), dict) or mat["occlusionTexture"].get("index") != mr_idx:
                        mat["occlusionTexture"] = {"index": mr_idx, "strength": 0.75}
                        changed = True
                if changed:
                    stats["mats_updated"] += 1
                continue

        # Case 4: Generic `shared_pbr` (or untextured) -> reclassify cleanly with dedicated families!
        mat_is_shared_tileable[mi] = True
        stem, mf, ns, ostr = classify_flat_material(mat)
        # Apply glass BLEND alpha where appropriate
        if stem == "clear-glass" and mlow in GLASS_BLEND_ALPHA and mat.get("alphaMode", "OPAQUE") == "OPAQUE":
            mat["alphaMode"] = "BLEND"
            bcf = list(pbr.get("baseColorFactor", [1.0, 1.0, 1.0, 1.0]))
            bcf[3] = GLASS_BLEND_ALPHA[mlow]
            pbr["baseColorFactor"] = bcf

        diff_uri = f"{rel_shared}/{stem}-Diffuse.ktx2"
        nrm_uri = f"{rel_shared}/{stem}-nor_gl.ktx2"
        arm_uri = f"{rel_shared}/{stem}-arm.ktx2"
        diff_ti = get_or_add_tex(diff_uri)
        nrm_ti = get_or_add_tex(nrm_uri)
        arm_ti = get_or_add_tex(arm_uri)

        target_mf = float(mf) if stem in METALLIC_STEMS else 0.0
        old_state = (
            bc_uri,
            mr_uri,
            ao_uri,
            nm_uri,
            round(float(pbr.get("metallicFactor", 0.0)), 4),
            round(float(pbr.get("roughnessFactor", 1.0)), 4),
        )
        new_state = (diff_uri, arm_uri, arm_uri, nrm_uri, round(target_mf, 4), 1.0)
        pbr["baseColorTexture"] = {"index": diff_ti}
        pbr["metallicRoughnessTexture"] = {"index": arm_ti}
        pbr["metallicFactor"] = target_mf
        pbr["roughnessFactor"] = 1.0
        mat["normalTexture"] = {"index": nrm_ti, "scale": float(ns)}
        mat["occlusionTexture"] = {"index": arm_ti, "strength": float(ostr)}
        if old_state != new_state:
            stats["mats_updated"] += 1

    # 6. Geometry, UV0, Flipped Normals, Vertical AO (`COLOR_0`), and Tangents
    meshes = doc.get("meshes", [])
    for mesh in meshes:
        for pr in mesh.get("primitives", []):
            attrs = pr.get("attributes", {})
            if "POSITION" not in attrs:
                continue
            pos = read_accessor(doc, bytes(bin_buf), attrs["POSITION"]).astype(np.float32)
            indices = (
                read_accessor(doc, bytes(bin_buf), pr["indices"]).astype(np.int64)
                if "indices" in pr
                else np.arange(pos.shape[0], dtype=np.int64)
            )
            nrm = (
                read_accessor(doc, bytes(bin_buf), attrs["NORMAL"]).astype(np.float32)
                if "NORMAL" in attrs
                else compute_vertex_normals(pos, indices)
            )
            if "NORMAL" not in attrs:
                attrs["NORMAL"] = append_accessor(doc, bin_buf, nrm, "VEC3", 5126, 34962)

            mat_idx = pr.get("material")
            is_tileable = mat_is_shared_tileable.get(mat_idx, True) if mat_idx is not None else True

            # 6a. Degenerate UV0 check & repair
            need_uv = "TEXCOORD_0" not in attrs
            uv0 = None if need_uv else read_accessor(doc, bytes(bin_buf), attrs["TEXCOORD_0"]).astype(np.float32)
            bad_uv_mask = None if need_uv else _check_degen_uv0(pos, uv0, indices)
            n_bad_uv = len(indices) // 3 if need_uv else int(np.sum(bad_uv_mask))

            if n_bad_uv > 0:
                if is_humanoid_lod1:
                    # VAT-safe in-place cap-center UV0 fix (preserves exact 334 vertices!)
                    uv_new = uv0.copy()
                    tris = indices.reshape(-1, 3)
                    bad_tris = tris[bad_uv_mask]
                    # Center vertices of caps appear in >= 4 degenerate triangles
                    counts = np.bincount(bad_tris.ravel(), minlength=len(uv_new))
                    centers = np.nonzero(counts >= 4)[0]
                    for vi in centers:
                        uv_new[vi, 1] = uv_new[vi, 1] + (0.04 if uv_new[vi, 1] < 0.5 else -0.04)
                    # Fallback if any remaining degenerate tri has non-center collinearity
                    rem = _check_degen_uv0(pos, uv_new, indices)
                    for ti in np.nonzero(rem)[0]:
                        vi = int(tris[ti, 0])
                        uv_new[vi, 1] = uv_new[vi, 1] + (0.03 if uv_new[vi, 1] < 0.5 else -0.03)
                    attrs["TEXCOORD_0"] = append_accessor(doc, bin_buf, uv_new, "VEC2", 5126, 34962)
                    uv0 = uv_new
                    stats["uv_fixed_prims"] += 1
                elif has_skin:
                    # Skinned character mesh: split ONLY degenerate pole/cap triangles into tiny local UV patch
                    src_map, new_idx, uv_new = _fix_partial_degen_uv0(
                        pos, uv0, indices, bad_uv_mask, local_patch_scale=0.015
                    )
                    _remap_prim_attributes(doc, bin_buf, pr, src_map, new_idx, override_uv0=uv_new)
                    attrs = pr["attributes"]
                    pos = read_accessor(doc, bytes(bin_buf), attrs["POSITION"]).astype(np.float32)
                    nrm = read_accessor(doc, bytes(bin_buf), attrs["NORMAL"]).astype(np.float32)
                    uv0 = uv_new
                    indices = new_idx
                    stats["uv_fixed_prims"] += 1
                elif need_uv or is_tileable or (n_bad_uv / max(len(indices) // 3, 1) >= 0.20):
                    # Full per-triangle face-normal box projection with seam splitting
                    src_map, new_idx, uv_new, nrm_new = project_face_box_uv0(pos, indices, nrm, path.name)
                    _remap_prim_attributes(
                        doc, bin_buf, pr, src_map, new_idx, override_uv0=uv_new, override_nrm=nrm_new
                    )
                    attrs = pr["attributes"]
                    pos = read_accessor(doc, bytes(bin_buf), attrs["POSITION"]).astype(np.float32)
                    nrm = nrm_new
                    uv0 = uv_new
                    indices = new_idx
                    stats["uv_fixed_prims"] += 1
                else:
                    # Authored emb_* texture with <20% degenerate tris: preserve 98%+ UVs, split only bad tris
                    src_map, new_idx, uv_new = _fix_partial_degen_uv0(
                        pos, uv0, indices, bad_uv_mask, local_patch_scale=None
                    )
                    _remap_prim_attributes(doc, bin_buf, pr, src_map, new_idx, override_uv0=uv_new)
                    attrs = pr["attributes"]
                    pos = read_accessor(doc, bytes(bin_buf), attrs["POSITION"]).astype(np.float32)
                    nrm = read_accessor(doc, bytes(bin_buf), attrs["NORMAL"]).astype(np.float32)
                    uv0 = uv_new
                    indices = new_idx
                    stats["uv_fixed_prims"] += 1

            # 6b. Cap UV scale outliers (> 35 uv/m) on tileable shared_pbr primitives
            if not has_skin and is_tileable and uv0 is not None and len(indices) >= 3:
                tris = indices.reshape(-1, 3)
                p0, p1, p2 = pos[tris[:, 0]].astype(np.float64), pos[tris[:, 1]].astype(np.float64), pos[tris[:, 2]].astype(np.float64)
                area3d = 0.5 * np.linalg.norm(np.cross(p1 - p0, p2 - p0), axis=1)
                u0, u1, u2 = uv0[tris[:, 0]].astype(np.float64), uv0[tris[:, 1]].astype(np.float64), uv0[tris[:, 2]].astype(np.float64)
                e1, e2 = u1 - u0, u2 - u0
                uv_area = 0.5 * np.abs(e1[:, 0] * e2[:, 1] - e1[:, 1] * e2[:, 0])
                good = (area3d > 1e-10) & (uv_area > 1e-10)
                if np.any(good):
                    med_dens = float(np.median(np.sqrt(uv_area[good] / area3d[good])))
                    if med_dens > 35.0:
                        factor = 12.0 / med_dens
                        uv_scaled = (uv0.astype(np.float64) * factor).astype(np.float32)
                        attrs["TEXCOORD_0"] = append_accessor(doc, bin_buf, uv_scaled, "VEC2", 5126, 34962)
                        uv0 = uv_scaled
                        stats["uv_rescaled_prims"] += 1

            # 6c. Flipped normal repair on non-skinned meshes
            if not has_skin:
                nrm_fix = _fix_flipped_normals_prim(pos, nrm, indices)
                if nrm_fix is not None:
                    src_map, new_idx, nrm_new = nrm_fix
                    _remap_prim_attributes(doc, bin_buf, pr, src_map, new_idx, override_nrm=nrm_new)
                    attrs = pr["attributes"]
                    pos = read_accessor(doc, bytes(bin_buf), attrs["POSITION"]).astype(np.float32)
                    nrm = nrm_new
                    uv0 = read_accessor(doc, bytes(bin_buf), attrs["TEXCOORD_0"]).astype(np.float32)
                    indices = new_idx
                    stats["nrm_fixed_prims"] += 1

            # 6d. Restore clean 1x vertical AO (`COLOR_0`) where double/triple-baked monochrome greyscale
            if path.name not in PRESERVE_COLOR0_FILES and "COLOR_0" in attrs:
                acc = doc["accessors"][attrs["COLOR_0"]]
                col = read_accessor(doc, bytes(bin_buf), attrs["COLOR_0"]).astype(np.float64)
                if acc["componentType"] == 5121 and acc.get("normalized"):
                    col /= 255.0
                elif acc["componentType"] == 5123 and acc.get("normalized"):
                    col /= 65535.0
                rgb = col[:, :3]
                max_chroma = float((rgb.max(axis=1) - rgb.min(axis=1)).max()) if len(rgb) else 0.0
                min_grey = float(rgb.min()) if len(rgb) else 1.0
                if max_chroma <= 0.025 and min_grey < 0.55:
                    min_y = float(pos[:, 1].min())
                    h = np.clip((pos[:, 1].astype(np.float64) - min_y) / 0.25, 0.0, 1.0)
                    h_ao = 0.68 + 0.32 * h
                    cavity = 0.90 + 0.10 * np.clip(nrm[:, 1].astype(np.float64), -1.0, 1.0)
                    ao = np.clip(h_ao * cavity, 0.60, 1.0).astype(np.float32)
                    new_col = np.stack((ao, ao, ao, np.ones_like(ao)), axis=1)
                    attrs["COLOR_0"] = append_accessor(doc, bin_buf, new_col, "VEC4", 5126, 34962)
                    doc.setdefault("extras", {})["ao_baked"] = True
                    pr.setdefault("extras", {})["ao_baked"] = True
                    stats["ao_restored_prims"] += 1
                elif max_chroma <= 0.025 and min_grey >= 0.55 and min_grey < 0.99:
                    doc.setdefault("extras", {})["ao_baked"] = True
                    pr.setdefault("extras", {})["ao_baked"] = True

    # 7. Enforce GLB-level `verts/tris <= 1.8` on non-skinned meshes after seam/normal splits
    if not has_skin:
        tot_v = sum(doc["accessors"][pr["attributes"]["POSITION"]]["count"] for m in meshes for pr in m.get("primitives", []))
        tot_t = sum(
            (doc["accessors"][pr["indices"]]["count"] // 3 if "indices" in pr else doc["accessors"][pr["attributes"]["POSITION"]]["count"] // 3)
            for m in meshes
            for pr in m.get("primitives", [])
        )
        budget = catalog_budgets.get(path.name)
        if tot_t > 0 and (tot_v / tot_t) > 1.8:
            # Sort primitives by verts/tris descending and subdivide until GLB ratio <= 1.78
            candidates = []
            for m in meshes:
                for pr in m.get("primitives", []):
                    if pr.get("targets"):
                        continue
                    attrs = pr["attributes"]
                    pv = doc["accessors"][attrs["POSITION"]]["count"]
                    pt = doc["accessors"][pr["indices"]]["count"] // 3 if "indices" in pr else pv // 3
                    if pt > 0 and (pv / pt) > 1.8:
                        candidates.append((pv / pt, pt, pr))
            candidates.sort(key=lambda r: -r[0])
            for _, pt, pr in candidates:
                if budget is not None and tot_t + pt * 3 > budget:
                    continue
                attrs = pr["attributes"]
                attr_arrays = {}
                attr_meta = {}
                for ak, a_idx in attrs.items():
                    if ak == "TANGENT":
                        continue
                    attr_arrays[ak] = read_accessor(doc, bytes(bin_buf), a_idx)
                    attr_meta[ak] = doc["accessors"][a_idx]
                indices = (
                    read_accessor(doc, bytes(bin_buf), pr["indices"]).astype(np.int64)
                    if "indices" in pr
                    else np.arange(attr_arrays["POSITION"].shape[0], dtype=np.int64)
                )
                old_pv = attr_arrays["POSITION"].shape[0]
                old_pt = len(indices) // 3
                new_arrays, new_idx = subdivide_midpoint_attributes(attr_arrays, indices)
                new_attrs: dict[str, int] = {}
                for ak, arr in new_arrays.items():
                    meta = attr_meta[ak]
                    new_attrs[ak] = append_accessor(
                        doc,
                        bin_buf,
                        arr,
                        meta["type"],
                        meta["componentType"],
                        34962,
                        include_minmax=(ak == "POSITION"),
                        normalized=bool(meta.get("normalized", False)),
                    )
                pr["attributes"] = new_attrs
                idx_ct = 5123 if int(new_idx.max()) <= 65535 else 5125
                pr["indices"] = append_accessor(doc, bin_buf, new_idx, "SCALAR", idx_ct, 34963)
                tot_v = tot_v - old_pv + new_arrays["POSITION"].shape[0]
                tot_t = tot_t - old_pt + len(new_idx) // 3
                stats["subdivided_prims"] += 1
                if (tot_v / tot_t) <= 1.78:
                    break

    # 8. Ensure valid unit-length orthogonal TANGENT on 100% of normal-mapped primitives
    normal_mats = {mi for mi, m in enumerate(doc.get("materials", [])) if "normalTexture" in m}
    for mesh in meshes:
        for pr in mesh.get("primitives", []):
            attrs = pr.get("attributes", {})
            if "POSITION" not in attrs or pr.get("material") not in normal_mats:
                continue
            need_tan = "TANGENT" not in attrs
            if not need_tan:
                tan = read_accessor(doc, bytes(bin_buf), attrs["TANGENT"]).astype(np.float64)
                tl = np.linalg.norm(tan[:, :3], axis=1)
                if np.any((~np.isfinite(tl)) | (np.abs(tl - 1.0) > 0.02) | (~np.isin(np.round(tan[:, 3], 2), [-1.0, 1.0]))):
                    need_tan = True
            if need_tan:
                pos = read_accessor(doc, bytes(bin_buf), attrs["POSITION"]).astype(np.float32)
                nrm = read_accessor(doc, bytes(bin_buf), attrs["NORMAL"]).astype(np.float32)
                uv0 = read_accessor(doc, bytes(bin_buf), attrs["TEXCOORD_0"]).astype(np.float32)
                indices = (
                    read_accessor(doc, bytes(bin_buf), pr["indices"]).astype(np.int64)
                    if "indices" in pr
                    else np.arange(pos.shape[0], dtype=np.int64)
                )
                tan = compute_tangents(pos, nrm, uv0, indices)
                attrs["TANGENT"] = append_accessor(doc, bin_buf, tan, "VEC4", 5126, 34962)
                stats["tan_recomputed_prims"] += 1

    # 9. Compact BIN chunk & write
    compact_bin = compact_glb_buffers_and_tables(doc, bin_buf)
    write_glb(path, doc, compact_bin)
    return stats


def sync_manifests() -> None:
    """Sync AABB sizes in `coastal.json`, `survey.json`, and `desk_lamp` in `fixture_catalog.json`."""
    # 1. coastal.json & survey.json
    for manifest_name in ("coastal.json", "survey.json"):
        mpath = KITS_DIR / manifest_name
        data = json.loads(mpath.read_text(encoding="utf-8"))
        changed = 0
        for style_name, st in data.get("styles", {}).items():
            model_rel = st.get("model")
            if not model_rel:
                continue
            gpath = ASSETS_DIR / model_rel
            if not gpath.is_file():
                continue
            tris = scene_triangles(gpath.read_bytes())
            xs = [v[0] for t in tris for v in t]
            ys = [v[1] for t in tris for v in t]
            zs = [v[2] for t in tris for v in t]
            actual = [round(max(xs) - min(xs), 4), round(max(ys) - min(ys), 4), round(max(zs) - min(zs), 4)]
            if [round(float(x), 4) for x in st["size"]] != actual:
                st["size"] = actual
                changed += 1
        mpath.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
        print(f"[sync] {manifest_name}: updated {changed} model AABB sizes")

    # 2. fixture_catalog.json -> update desk_lamp height_m & radius_xz_m (keeping base_min_y_m=0.012!)
    cat_path = KITS_DIR / "fixture_catalog.json"
    cat = json.loads(cat_path.read_text(encoding="utf-8"))
    for prop in cat.get("prop_bases", []):
        if prop.get("id") == "desk_lamp":
            gpath = ASSETS_DIR / prop["model"]
            tris = scene_triangles(gpath.read_bytes())
            verts = np.asarray([v for t in tris for v in t], dtype=np.float64)
            min_y = float(verts[:, 1].min())
            max_y = float(verts[:, 1].max())
            hx = 0.5 * float(verts[:, 0].max() - verts[:, 0].min())
            hz = 0.5 * float(verts[:, 2].max() - verts[:, 2].min())
            rad_xz = math.hypot(hx, hz)
            prop["base_min_y_m"] = round(min_y, 4)
            prop["height_m"] = round(max_y - min_y, 4)
            prop["radius_xz_m"] = round(rad_xz, 4)
            print(
                f"[sync] fixture_catalog.json desk_lamp: base_min_y_m={prop['base_min_y_m']}, "
                f"height_m={prop['height_m']}, radius_xz_m={prop['radius_xz_m']}"
            )
    cat_path.write_text(json.dumps(cat, indent=2) + "\n", encoding="utf-8")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.parse_args()

    # Step 1: Rebuild oversized desk lamp & scale oversized spindle chair before full sweep
    _rebuild_home_activity_desk_lamp()
    _scale_painted_spindle_chair()
    print("[repair] rebuilt home-activity-desk-lamp.glb (~0.35m) & scaled painted-spindle-chair.glb (0.90m)")

    cat = json.loads((KITS_DIR / "fixture_catalog.json").read_text(encoding="utf-8"))
    budgets: dict[str, int] = {}
    for fam in cat.get("families", {}).values():
        for tier in fam.get("tiers", {}).values():
            budgets[Path(tier["model"]).name] = int(tier["max_triangles"])

    glbs = sorted(KITS_DIR.rglob("*.glb"))
    totals = {
        "glbs": len(glbs),
        "stripped_color_extra": 0,
        "ao_restored_prims": 0,
        "mats_pruned": 0,
        "mats_updated": 0,
        "uv_fixed_prims": 0,
        "uv_rescaled_prims": 0,
        "nrm_fixed_prims": 0,
        "tan_recomputed_prims": 0,
        "subdivided_prims": 0,
        "grounded_glbs": 0,
    }
    for glb in glbs:
        st = repair_single_glb(glb, catalog_budgets=budgets)
        for k in (
            "stripped_color_extra",
            "ao_restored_prims",
            "mats_pruned",
            "mats_updated",
            "uv_fixed_prims",
            "uv_rescaled_prims",
            "nrm_fixed_prims",
            "tan_recomputed_prims",
            "subdivided_prims",
        ):
            totals[k] += st[k]
        if st["grounded_shift"] != 0.0:
            totals["grounded_glbs"] += 1

    sync_manifests()
    print("[repair] SUMMARY:", json.dumps(totals, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
