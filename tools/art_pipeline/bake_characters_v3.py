"""Deterministic reproducible CC0 v3 character sculpt, LOD1 wardrobe, texture, and manifest baker.

Replaces the legacy v2 texture/character hook in `compile_assets.py` and integrates
`fix_w4_wardrobe_weights.py` as an idempotent pipeline stage.

Pipeline stages:
  1. `fix_body_lod_ibm_parity`: aligns all 38 shared joints in `cc0_human_v3_sculpt_lod1.glb`
     and `cc0_human_v3_sculpt_lod2.glb` (nodes + IBMs + IdleBreath channels) to exact
     `cc0_human_v3_sculpt_lod0.glb` world bind transforms (`max_IBM_diff < 1e-6`).
  2. `bake_wardrobe_lod0`: idempotently enforces canonical `COLOR_0.r = 1.0` pinned / `0.0` free
     OGC cloth convention, zero lower-leg weights on slots `13,16,22,24,25,30,32,34`,
     normalized skin weights, unit finite MikkTSpace tangents, and `lod0` IBM parity on
     `modular_wardrobe_v3_sculpt.glb`.
  3. `bake_wardrobe_lod1`: decimates `modular_wardrobe_v3_sculpt.glb` cleanly (via Blender
     background collapse) into 38-joint `modular_wardrobe_v3_lod1.glb` (exact 100-mesh order,
     ~25k-35k tris, ~2.4 MiB GPU, remapped to `CC0Human38`, `max_IBM_diff < 1e-6`, zero
     lower-leg skirt weights, canonical `COLOR_0.r = 1.0` pins, zero degenerate UV0 tris).
  4. `bake_character_textures_v3`: generates all 5 canonical v3 PBR KTX2 triplets
     (`char_skin` 1024^2, `char_eye` 512^2 real iris/sclera, `hair_strands` 512^2 with
     `preserve_alpha=True` & 10%-40% alpha cutout coverage, `wardrobe_fabrics` 512^2,
     `footwear_leather` 512^2), strictly dielectric (`ARM.b == 0`) with OpenGL `+G` normals.
  5. `write_character_manifest`: emits canonical `assets/kits/characters/character_manifest.json`
     (`schema_version: 1`, `vram_budget_mib: 58.0`) with SHA-256 digests and exact metadata.

Run via:
    python tools/art_pipeline/bake_characters_v3.py
"""

from __future__ import annotations

import argparse
import copy
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import struct
import sys
import tempfile
from typing import Any

import numpy as np

ART_PIPELINE_DIR = Path(__file__).resolve().parent
REPO_ROOT = ART_PIPELINE_DIR.parents[1]
for folder in (ART_PIPELINE_DIR.parent, ART_PIPELINE_DIR):
    if str(folder) not in sys.path:
        sys.path.insert(0, str(folder))

from character_stage import character_stage
from garment_skin import arm_membership, normalize_skin_weights, refine_shoulders, stitch_panels
from hand_surface import hand_pigment
from hair_base import SCALP_SHAPES, coiled_style, fit_hair, hair_base, hair_shapes, scalp_shapes
from sleeves import fit_sleeve, forearms
from ktx2_io import batch_encode_raw_mips, decode_ktx2_mip0_map, read_ktx2
from pipeline_process import run_command

COMP_DTYPE = {
    5120: np.int8,
    5121: np.uint8,
    5122: np.int16,
    5123: np.uint16,
    5125: np.uint32,
    5126: np.float32,
}
TYPE_NCOMP = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT2": 4, "MAT3": 9, "MAT4": 16}

SKIRT_INDICES = (13, 16, 22)
LONG_COAT_INDICES = (24, 25, 30, 32)
APRON_INDICES = (34,)
OGC_CLOTH_SLOTS = (13, 16, 22, 24, 25, 30, 32, 34)

LOWER_LEG_BONES = frozenset({
    "L_Shin",
    "L_Foot",
    "L_Heel",
    "L_ToeBase",
    "L_ToeTip",
    "R_Shin",
    "R_Foot",
    "R_Heel",
    "R_ToeBase",
    "R_ToeTip",
})
LOWER_BODY_BONES = LOWER_LEG_BONES | frozenset({
    "Hips",
    "L_Thigh",
    "L_ThighTwist",
    "R_Thigh",
    "R_ThighTwist",
})

# Canonical retired legacy character GLBs (relative to assets/)
RETIRED_CHARACTER_GLBS: tuple[str, ...] = (
    "kits/characters/cc0_human_v2_lod0.glb",
    "kits/characters/cc0_human_v2_lod1.glb",
    "kits/characters/modular_wardrobe_v2.glb",
    "kits/characters/humanoid_lod1.glb",
    "kits/models/char_claire_parisian.glb",
    "kits/models/char_elena_alpine.glb",
    "kits/models/char_julien_parisian.glb",
    "kits/models/char_marcus_engineer.glb",
    "kits/models/hero_vivid_27j_10facs.glb",
    "kits/models/explorer-skinned.glb",
    "kits/models/explorer-skinned-v141.glb",
)

# Canonical 5 character PBR texture triplets
CHARACTER_TEXTURE_SPECS: tuple[dict[str, Any], ...] = (
    {"stem": "char_skin", "resolution": 1024, "alpha_cutout": False},
    {"stem": "char_eye", "resolution": 512, "alpha_cutout": False},
    {"stem": "hair_strands", "resolution": 512, "alpha_cutout": True},
    {"stem": "wardrobe_fabrics", "resolution": 512, "alpha_cutout": False},
    {"stem": "footwear_leather", "resolution": 512, "alpha_cutout": False},
)

DEFAULT_BLENDER_CANDIDATES = (
    Path(r"D:\Program Files\Blender\blender.exe"),
    Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"),
    Path(r"C:\Program Files\Blender Foundation\Blender 4.3\blender.exe"),
)


# ---------------------------------------------------------------------------
# Low-level glTF / math utilities
# ---------------------------------------------------------------------------


def parse_glb(path: Path) -> tuple[dict, bytes]:
    raw = path.read_bytes()
    magic, version, length = struct.unpack_from("<4sII", raw, 0)
    if (magic, version, length) != (b"glTF", 2, len(raw)):
        raise ValueError(f"Invalid GLB header in {path}")
    jlen, jtype = struct.unpack_from("<I4s", raw, 12)
    if jtype != b"JSON":
        raise ValueError(f"Missing JSON chunk in {path}")
    doc = json.loads(raw[20 : 20 + jlen].decode("utf-8"))
    bstart = 20 + jlen
    if bstart + 8 <= len(raw):
        blen, btype = struct.unpack_from("<I4s", raw, bstart)
        if btype != b"BIN\0":
            raise ValueError(f"Missing BIN chunk in {path}")
        bin_data = raw[bstart + 8 : bstart + 8 + blen]
    else:
        bin_data = b""
    return doc, bin_data


def write_glb(path: Path, doc: dict, bin_data: bytes) -> None:
    padded_bin = bin_data + b"\x00" * ((-len(bin_data)) % 4)
    doc["buffers"] = [{"byteLength": len(bin_data)}]
    jbytes = json.dumps(doc, separators=(",", ":"), ensure_ascii=True).encode("utf-8")
    jbytes += b" " * ((-len(jbytes)) % 4)
    chunks = (
        struct.pack("<I4s", len(jbytes), b"JSON")
        + jbytes
        + struct.pack("<I4s", len(padded_bin), b"BIN\0")
        + padded_bin
    )
    total = 12 + len(chunks)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(struct.pack("<4sII", b"glTF", 2, total) + chunks)


def read_accessor(doc: dict, bin_data: bytes, acc_idx: int) -> np.ndarray:
    acc = doc["accessors"][acc_idx]
    bv = doc["bufferViews"][acc["bufferView"]]
    dtype = COMP_DTYPE[acc["componentType"]]
    ncomp = TYPE_NCOMP[acc["type"]]
    count = int(acc["count"])
    off = int(bv.get("byteOffset", 0)) + int(acc.get("byteOffset", 0))
    item_bytes = np.dtype(dtype).itemsize * ncomp
    stride = int(bv.get("byteStride", item_bytes))
    if stride == item_bytes:
        arr = np.frombuffer(bin_data, dtype=dtype, count=count * ncomp, offset=off)
        return arr.reshape((count, ncomp)).copy() if ncomp > 1 else arr.reshape((count,)).copy()
    out = np.empty((count, ncomp), dtype=dtype)
    for i in range(count):
        out[i] = np.frombuffer(bin_data, dtype=dtype, count=ncomp, offset=off + i * stride)
    return out if ncomp > 1 else out.reshape((count,))


def pack_accessor(
    bvs: list[dict],
    accs: list[dict],
    bin_buf: bytearray,
    arr: np.ndarray,
    acc_type: str,
    comp_type: int,
    *,
    normalized: bool = False,
    target: int | None = None,
    minmax: bool = False,
) -> int:
    pad = (-len(bin_buf)) % 4
    if pad:
        bin_buf.extend(b"\x00" * pad)
    off = len(bin_buf)
    raw = np.ascontiguousarray(arr, dtype=COMP_DTYPE[comp_type]).tobytes()
    bin_buf.extend(raw)

    bv_idx = len(bvs)
    bv: dict[str, Any] = {"buffer": 0, "byteOffset": off, "byteLength": len(raw)}
    if target is not None:
        bv["target"] = target
    bvs.append(bv)

    acc_idx = len(accs)
    acc: dict[str, Any] = {
        "bufferView": bv_idx,
        "componentType": comp_type,
        "count": int(arr.shape[0]),
        "type": acc_type,
    }
    if normalized:
        acc["normalized"] = True
    if minmax and arr.size > 0:
        if arr.ndim == 1:
            acc["min"] = [float(arr.min())] if comp_type == 5126 else [int(arr.min())]
            acc["max"] = [float(arr.max())] if comp_type == 5126 else [int(arr.max())]
        else:
            acc["min"] = [float(x) for x in arr.min(axis=0).tolist()]
            acc["max"] = [float(x) for x in arr.max(axis=0).tolist()]
    accs.append(acc)
    return acc_idx


def smoothstep(e0: float, e1: float, x: float) -> float:
    if abs(e1 - e0) < 1e-8:
        return 1.0 if x >= e1 else 0.0
    t = max(0.0, min(1.0, (x - e0) / (e1 - e0)))
    return t * t * (3.0 - 2.0 * t)


def quat_to_mat3(q: list[float] | np.ndarray) -> np.ndarray:
    x, y, z, w = [float(v) for v in q]
    n = math.sqrt(x * x + y * y + z * z + w * w) or 1.0
    x, y, z, w = x / n, y / n, z / n, w / n
    return np.array(
        [
            [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
            [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
            [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
        ],
        dtype=np.float64,
    )


def mat3_to_quat(m: np.ndarray) -> list[float]:
    """Convert orthonormal 3x3 rotation matrix to canonical glTF [x, y, z, w] unit quaternion."""
    # Re-orthonormalize via SVD to prevent accumulated numerical skew
    u, _, vt = np.linalg.svd(m.astype(np.float64))
    r = u @ vt
    if np.linalg.det(r) < 0.0:
        u[:, -1] *= -1.0
        r = u @ vt
    tr = float(r[0, 0] + r[1, 1] + r[2, 2])
    if tr > 0.0:
        s = 2.0 * math.sqrt(tr + 1.0)
        w = 0.25 * s
        x = (r[2, 1] - r[1, 2]) / s
        y = (r[0, 2] - r[2, 0]) / s
        z = (r[1, 0] - r[0, 1]) / s
    elif r[0, 0] > r[1, 1] and r[0, 0] > r[2, 2]:
        s = 2.0 * math.sqrt(max(1.0 + r[0, 0] - r[1, 1] - r[2, 2], 1e-12))
        w = (r[2, 1] - r[1, 2]) / s
        x = 0.25 * s
        y = (r[0, 1] + r[1, 0]) / s
        z = (r[0, 2] + r[2, 0]) / s
    elif r[1, 1] > r[2, 2]:
        s = 2.0 * math.sqrt(max(1.0 + r[1, 1] - r[0, 0] - r[2, 2], 1e-12))
        w = (r[0, 2] - r[2, 0]) / s
        x = (r[0, 1] + r[1, 0]) / s
        y = 0.25 * s
        z = (r[1, 2] + r[2, 1]) / s
    else:
        s = 2.0 * math.sqrt(max(1.0 + r[2, 2] - r[0, 0] - r[1, 1], 1e-12))
        w = (r[1, 0] - r[0, 1]) / s
        x = (r[0, 2] + r[2, 0]) / s
        y = (r[1, 2] + r[2, 1]) / s
        z = 0.25 * s
    norm = math.sqrt(x * x + y * y + z * z + w * w) or 1.0
    x, y, z, w = x / norm, y / norm, z / norm, w / norm
    # Canonical hemisphere sign for deterministic serialization
    if w < 0.0 or (abs(w) < 1e-12 and (x < 0.0 or (abs(x) < 1e-12 and (y < 0.0 or (abs(y) < 1e-12 and z < 0.0))))):
        x, y, z, w = -x, -y, -z, -w
    return [float(x), float(y), float(z), float(w)]


def _rot_x(rad: float) -> np.ndarray:
    c, s = math.cos(rad), math.sin(rad)
    return np.array([[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]], dtype=np.float64)


def compute_node_world_mats(doc: dict) -> tuple[dict[int, np.ndarray], dict[int, int]]:
    parents: dict[int, int] = {}
    for pi, node in enumerate(doc.get("nodes", [])):
        for ci in node.get("children", []):
            parents[ci] = pi

    cache: dict[int, np.ndarray] = {}

    def world_m(ni: int) -> np.ndarray:
        if ni in cache:
            return cache[ni]
        node = doc["nodes"][ni]
        if "matrix" in node:
            m = np.array(node["matrix"], dtype=np.float64).reshape(4, 4).T
        else:
            m = np.eye(4, dtype=np.float64)
            if "rotation" in node:
                m[:3, :3] = quat_to_mat3(node["rotation"])
            if "scale" in node:
                m[:3, :3] = m[:3, :3] * np.array(node["scale"], dtype=np.float64)[None, :]
            if "translation" in node:
                m[:3, 3] = np.array(node["translation"], dtype=np.float64)
        p = parents.get(ni)
        wm = m if p is None else (world_m(p) @ m)
        cache[ni] = wm
        return wm

    return {ni: world_m(ni) for ni in range(len(doc.get("nodes", [])))}, parents


def compute_lod0_to_lod1_joint_map(lod0_doc: dict, lod1_doc: dict) -> list[int]:
    """Derive canonical 72->38 joint remap by walking LOD0 parent chains to nearest shared joint."""
    j0_nodes = lod0_doc["skins"][0]["joints"]
    j0_names = [lod0_doc["nodes"][ni]["name"] for ni in j0_nodes]
    j1_names = [lod1_doc["nodes"][ni]["name"] for ni in lod1_doc["skins"][0]["joints"]]
    j1_index = {nm: i for i, nm in enumerate(j1_names)}

    parents: dict[int, int] = {}
    for pi, node in enumerate(lod0_doc["nodes"]):
        for ci in node.get("children", []):
            parents[ci] = pi

    remap: list[int] = []
    for ni, nm in zip(j0_nodes, j0_names):
        cur = ni
        found = None
        while cur is not None:
            cn = lod0_doc["nodes"][cur].get("name", "")
            if cn in j1_index:
                found = j1_index[cn]
                break
            cur = parents.get(cur)
        if found is None:
            raise ValueError(f"LOD0 joint {nm} has no ancestor in LOD1 skeleton")
        remap.append(found)
    return remap


def ensure_unit_tangents(
    pos: np.ndarray,
    nrm: np.ndarray,
    uv: np.ndarray,
    indices: np.ndarray,
    tan: np.ndarray | None,
) -> np.ndarray:
    if tan is not None and tan.shape == (pos.shape[0], 4) and np.all(np.isfinite(tan)):
        lens = np.linalg.norm(tan[:, :3], axis=1)
        ws = np.round(tan[:, 3], 2)
        if np.all(np.abs(lens - 1.0) <= 0.02) and np.all((ws == 1.0) | (ws == -1.0)):
            return tan.astype(np.float32)

    n_verts = pos.shape[0]
    tris = indices.reshape(-1, 3)
    p0 = pos[tris[:, 0]].astype(np.float64)
    p1 = pos[tris[:, 1]].astype(np.float64)
    p2 = pos[tris[:, 2]].astype(np.float64)
    uv0 = uv[tris[:, 0]].astype(np.float64)
    uv1 = uv[tris[:, 1]].astype(np.float64)
    uv2 = uv[tris[:, 2]].astype(np.float64)

    e1 = p1 - p0
    e2 = p2 - p0
    du1 = uv1[:, 0] - uv0[:, 0]
    dv1 = uv1[:, 1] - uv0[:, 1]
    du2 = uv2[:, 0] - uv0[:, 0]
    dv2 = uv2[:, 1] - uv0[:, 1]

    det = du1 * dv2 - du2 * dv1
    inv_det = np.where(np.abs(det) > 1e-12, 1.0 / np.where(np.abs(det) > 1e-12, det, 1.0), 0.0)
    area = 0.5 * np.linalg.norm(np.cross(e1, e2), axis=1, keepdims=True)
    sdir = (dv2[:, None] * e1 - dv1[:, None] * e2) * inv_det[:, None] * area
    tdir = (du1[:, None] * e2 - du2[:, None] * e1) * inv_det[:, None] * area

    tan1 = np.zeros((n_verts, 3), dtype=np.float64)
    tan2 = np.zeros((n_verts, 3), dtype=np.float64)
    for k in range(3):
        np.add.at(tan1, tris[:, k], sdir)
        np.add.at(tan2, tris[:, k], tdir)

    nf = nrm.astype(np.float64)
    nlen = np.linalg.norm(nf, axis=1, keepdims=True)
    nf = np.where(nlen > 1e-8, nf / np.where(nlen > 1e-8, nlen, 1.0), np.array([0.0, 1.0, 0.0]))
    t = tan1 - nf * np.sum(nf * tan1, axis=1, keepdims=True)
    tlen = np.linalg.norm(t, axis=1, keepdims=True)

    bad = tlen[:, 0] < 1e-8
    if np.any(bad):
        nb = nf[bad]
        ref = np.where(np.abs(nb[:, 1:2]) < 0.9, np.array([0.0, 1.0, 0.0]), np.array([1.0, 0.0, 0.0]))
        fb = np.cross(ref, nb)
        fb /= np.maximum(np.linalg.norm(fb, axis=1, keepdims=True), 1e-8)
        t[bad] = fb
        tlen[bad] = 1.0
    t /= tlen
    w = np.where(np.sum(np.cross(nf, t) * tan2, axis=1) < 0.0, -1.0, 1.0)
    return np.concatenate((t, w[:, None]), axis=1).astype(np.float32)


def repair_degenerate_uv0(pos: np.ndarray, uv0: np.ndarray, indices: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Filter zero-area 3D triangles and fix any zero-area UV0 triangles created by decimation."""
    tris = indices.reshape(-1, 3)
    p0 = pos[tris[:, 0]].astype(np.float64)
    p1 = pos[tris[:, 1]].astype(np.float64)
    p2 = pos[tris[:, 2]].astype(np.float64)
    area3d = 0.5 * np.linalg.norm(np.cross(p1 - p0, p2 - p0), axis=1)
    keep = (tris[:, 0] != tris[:, 1]) & (tris[:, 1] != tris[:, 2]) & (tris[:, 2] != tris[:, 0]) & (area3d > 1e-10)
    tris = tris[keep]

    uv = uv0.astype(np.float32).copy()
    for _ in range(4):
        u0 = uv[tris[:, 0]].astype(np.float64)
        u1 = uv[tris[:, 1]].astype(np.float64)
        u2 = uv[tris[:, 2]].astype(np.float64)
        uv_area = 0.5 * np.abs((u1[:, 0] - u0[:, 0]) * (u2[:, 1] - u0[:, 1]) - (u1[:, 1] - u0[:, 1]) * (u2[:, 0] - u0[:, 0]))
        bad_idx = np.nonzero(uv_area < 1e-9)[0]
        if bad_idx.size == 0:
            break
        for ti in bad_idx:
            i0, i1, i2 = int(tris[ti, 0]), int(tris[ti, 1]), int(tris[ti, 2])
            # Nudge triangle UV vertices deterministically by a sub-texel epsilon
            d1 = uv[i1] - uv[i0]
            if float(np.linalg.norm(d1)) < 1e-4:
                uv[i1, 0] = min(1.0, float(uv[i0, 0]) + 4e-4)
                d1 = uv[i1] - uv[i0]
            perp = np.array([-d1[1], d1[0]], dtype=np.float32)
            plen = float(np.linalg.norm(perp))
            if plen < 1e-6:
                perp = np.array([0.0, 1.0], dtype=np.float32)
            else:
                perp /= plen
            uv[i2] = np.clip(uv[i2] + perp * 4e-4, 0.0, 1.0)
    return uv, tris.reshape(-1).astype(np.uint32)


# ---------------------------------------------------------------------------
# Stage 1: Fix 13-joint IBM & bind-pose rotation drift on LOD1 & LOD2 bodies
# ---------------------------------------------------------------------------


def fix_body_lod_ibm_parity(lod0_path: Path, target_lod_path: Path) -> dict[str, Any]:
    """Align all 38 shared joints in `lod1`/`lod2` to exact `lod0` world bind transforms & IBMs."""
    d0, b0 = parse_glb(lod0_path)
    dt, bt = parse_glb(target_lod_path)

    wm0, _ = compute_node_world_mats(d0)
    j0_nodes = d0["skins"][0]["joints"]
    j0_names = [d0["nodes"][ni]["name"] for ni in j0_nodes]
    ibm0_raw = read_accessor(d0, b0, d0["skins"][0]["inverseBindMatrices"]).astype(np.float32)
    ibm0_by_name = {nm: ibm0_raw[i] for i, nm in enumerate(j0_names)}
    wm0_by_name = {nm: wm0[ni] for ni, nm in zip(j0_nodes, j0_names)}

    jt_nodes = dt["skins"][0]["joints"]
    jt_names = [dt["nodes"][ni]["name"] for ni in jt_nodes]
    if len(jt_names) != 38:
        raise ValueError(f"{target_lod_path.name}: expected 38 joints, got {len(jt_names)}")
    if not set(jt_names).issubset(set(j0_names)):
        raise ValueError(f"{target_lod_path.name}: joints not subset of LOD0")

    # Compute parent map in target skeleton
    _, pt = compute_node_world_mats(dt)

    out_doc = copy.deepcopy(dt)
    # Build exact local bind TRS for each of the 38 joints from W_lod0
    new_trs_by_node: dict[int, tuple[list[float], list[float], list[float]]] = {}
    new_ibms = np.empty((len(jt_nodes), 16), dtype=np.float32)

    for ji, (ni, nm) in enumerate(zip(jt_nodes, jt_names)):
        w_target = wm0_by_name[nm]
        p_ni = pt.get(ni)
        if p_ni is not None and dt["nodes"][p_ni].get("name", "") in wm0_by_name:
            w_parent = wm0_by_name[dt["nodes"][p_ni]["name"]]
        else:
            w_parent = np.eye(4, dtype=np.float64)
        l_mat = np.linalg.inv(w_parent) @ w_target
        trans = [float(x) for x in l_mat[:3, 3]]
        scl_arr = np.linalg.norm(l_mat[:3, :3], axis=0)
        rot_m = l_mat[:3, :3] / np.maximum(scl_arr[None, :], 1e-12)
        rot = mat3_to_quat(rot_m)
        scl = [float(x) for x in scl_arr]
        new_trs_by_node[ni] = (trans, rot, scl)

        node = out_doc["nodes"][ni]
        node.pop("matrix", None)
        node["translation"] = trans
        node["rotation"] = rot
        if float(np.max(np.abs(scl_arr - 1.0))) > 1e-6:
            node["scale"] = scl
        else:
            node.pop("scale", None)
        new_ibms[ji] = ibm0_by_name[nm]

    # Verify exact composed world * IBM == I
    wm_new, _ = compute_node_world_mats(out_doc)
    max_bind_err = 0.0
    max_ibm_diff = 0.0
    for ji, (ni, nm) in enumerate(zip(jt_nodes, jt_names)):
        ibm_m = new_ibms[ji].reshape(4, 4).T.astype(np.float64)
        prod_err = float(np.max(np.abs(wm_new[ni] @ ibm_m - np.eye(4))))
        max_bind_err = max(max_bind_err, prod_err)
        ref_ibm = ibm0_by_name[nm]
        max_ibm_diff = max(max_ibm_diff, float(np.max(np.abs(new_ibms[ji] - ref_ibm))))
    assert max_bind_err < 1e-5, f"{target_lod_path.name}: |W * IBM - I| = {max_bind_err:.2e}"
    assert max_ibm_diff < 1e-6, f"{target_lod_path.name}: max_IBM_diff = {max_ibm_diff:.2e}"

    # Repack BIN cleanly preserving morph targets, materials, and updating IdleBreath channels
    bvs: list[dict] = []
    accs: list[dict] = []
    bin_buf = bytearray()

    # Copy animations, updating bind-pose TRS channels for the 38 joints
    old_acc_remap: dict[int, int] = {}

    def copy_accessor(old_idx: int) -> int:
        if old_idx in old_acc_remap:
            return old_acc_remap[old_idx]
        arr = read_accessor(dt, bt, old_idx)
        old_acc = dt["accessors"][old_idx]
        new_idx = pack_accessor(
            bvs,
            accs,
            bin_buf,
            arr,
            old_acc["type"],
            old_acc["componentType"],
            normalized=bool(old_acc.get("normalized", False)),
            minmax=("min" in old_acc and "max" in old_acc),
        )
        old_acc_remap[old_idx] = new_idx
        return new_idx

    for anim in out_doc.get("animations", []):
        samplers = anim.get("samplers", [])
        channels = anim.get("channels", [])
        # Map sampler index -> target (node, path) so we can rebuild channel outputs cleanly
        new_samplers: list[dict] = []
        for ch in channels:
            old_s = samplers[ch["sampler"]]
            inp_acc = copy_accessor(old_s["input"])
            n_keys = int(accs[inp_acc]["count"])
            tgt_node = ch["target"].get("node")
            tgt_path = ch["target"].get("path")
            if tgt_node in new_trs_by_node and tgt_path in ("translation", "rotation", "scale"):
                trans, rot, scl = new_trs_by_node[tgt_node]
                if tgt_path == "translation":
                    arr = np.tile(np.array(trans, dtype=np.float32), (n_keys, 1))
                    out_acc = pack_accessor(bvs, accs, bin_buf, arr, "VEC3", 5126)
                elif tgt_path == "rotation":
                    arr = np.tile(np.array(rot, dtype=np.float32), (n_keys, 1))
                    out_acc = pack_accessor(bvs, accs, bin_buf, arr, "VEC4", 5126)
                else:
                    arr = np.tile(np.array(scl, dtype=np.float32), (n_keys, 1))
                    out_acc = pack_accessor(bvs, accs, bin_buf, arr, "VEC3", 5126)
            else:
                out_acc = copy_accessor(old_s["output"])
            ch["sampler"] = len(new_samplers)
            new_samplers.append(
                {
                    "input": inp_acc,
                    "interpolation": old_s.get("interpolation", "LINEAR"),
                    "output": out_acc,
                }
            )
        anim["samplers"] = new_samplers

    out_doc["skins"][0]["inverseBindMatrices"] = pack_accessor(
        bvs, accs, bin_buf, new_ibms, "MAT4", 5126
    )

    rebuilt_meshes = []
    tot_verts = 0
    tot_tris = 0
    for orig_m in dt["meshes"]:
        new_prims = []
        for pr in orig_m["primitives"]:
            attrs = pr["attributes"]
            pos = read_accessor(dt, bt, attrs["POSITION"]).astype(np.float32)
            nrm = read_accessor(dt, bt, attrs["NORMAL"]).astype(np.float32)
            uv0 = read_accessor(dt, bt, attrs["TEXCOORD_0"]).astype(np.float32)
            idx = read_accessor(dt, bt, pr["indices"]).astype(np.uint32)
            tan_raw = (
                read_accessor(dt, bt, attrs["TANGENT"]).astype(np.float32)
                if "TANGENT" in attrs
                else None
            )
            tan = ensure_unit_tangents(pos, nrm, uv0, idx, tan_raw)
            j_raw = read_accessor(dt, bt, attrs["JOINTS_0"]).astype(np.uint8)
            w_raw = read_accessor(dt, bt, attrs["WEIGHTS_0"]).astype(np.float32)
            j_norm, w_norm = normalize_skin_weights(j_raw, w_raw)

            new_attrs: dict[str, int] = {
                "POSITION": pack_accessor(bvs, accs, bin_buf, pos, "VEC3", 5126, target=34962, minmax=True),
                "NORMAL": pack_accessor(bvs, accs, bin_buf, nrm, "VEC3", 5126, target=34962),
                "TEXCOORD_0": pack_accessor(bvs, accs, bin_buf, uv0, "VEC2", 5126, target=34962),
                "TANGENT": pack_accessor(bvs, accs, bin_buf, tan, "VEC4", 5126, target=34962),
                "JOINTS_0": pack_accessor(bvs, accs, bin_buf, j_norm, "VEC4", 5121, target=34962),
                "WEIGHTS_0": pack_accessor(bvs, accs, bin_buf, w_norm, "VEC4", 5126, target=34962),
            }
            if "COLOR_0" in attrs:
                c_acc = dt["accessors"][attrs["COLOR_0"]]
                c_arr = read_accessor(dt, bt, attrs["COLOR_0"])
                new_attrs["COLOR_0"] = pack_accessor(
                    bvs,
                    accs,
                    bin_buf,
                    c_arr,
                    c_acc["type"],
                    c_acc["componentType"],
                    normalized=bool(c_acc.get("normalized", False)),
                    target=34962,
                )

            idx_comp = 5123 if pos.shape[0] < 65536 else 5125
            idx_arr = idx.astype(np.uint16 if idx_comp == 5123 else np.uint32)
            new_idx_acc = pack_accessor(bvs, accs, bin_buf, idx_arr, "SCALAR", idx_comp, target=34963)

            new_prim: dict[str, Any] = {
                "attributes": new_attrs,
                "indices": new_idx_acc,
                "material": pr["material"],
                "mode": pr.get("mode", 4),
            }
            if pr.get("targets"):
                new_targets = []
                for tgt in pr["targets"]:
                    nt: dict[str, int] = {}
                    for k, acc_i in tgt.items():
                        t_arr = read_accessor(dt, bt, acc_i).astype(np.float32)
                        nt[k] = pack_accessor(
                            bvs, accs, bin_buf, t_arr, "VEC3", 5126, target=34962, minmax=(k == "POSITION")
                        )
                    new_targets.append(nt)
                new_prim["targets"] = new_targets
            new_prims.append(new_prim)
            tot_verts += int(pos.shape[0])
            tot_tris += int(idx.shape[0] // 3)

        new_m: dict[str, Any] = {"name": orig_m["name"], "primitives": new_prims}
        if "weights" in orig_m:
            new_m["weights"] = orig_m["weights"]
        if "extras" in orig_m:
            new_m["extras"] = orig_m["extras"]
        rebuilt_meshes.append(new_m)

    out_doc["meshes"] = rebuilt_meshes
    out_doc["bufferViews"] = bvs
    out_doc["accessors"] = accs
    out_doc["asset"] = {"version": "2.0", "generator": "Survival Lab bake_characters_v3.py"}

    write_glb(target_lod_path, out_doc, bytes(bin_buf))
    return {
        "file": target_lod_path.name,
        "joints": len(jt_nodes),
        "vertices": tot_verts,
        "triangles": tot_tris,
        "max_ibm_diff": max_ibm_diff,
        "max_bind_err": max_bind_err,
    }


# ---------------------------------------------------------------------------
# Stage 2 & 3: Wardrobe weight repair, OGC pin baking & LOD1 decimation
# ---------------------------------------------------------------------------


def repair_skirt_coat_weights(
    mesh_idx: int,
    pos: np.ndarray,
    joints: np.ndarray,
    weights: np.ndarray,
    joint_name_to_idx: dict[str, int],
) -> tuple[np.ndarray, np.ndarray]:
    """Eliminate cross-leg L/R shin/foot/twist weights on skirts, long coats, and apron."""
    j_hips = joint_name_to_idx["Hips"]
    j_l_thigh = joint_name_to_idx["L_Thigh"]
    j_r_thigh = joint_name_to_idx["R_Thigh"]
    lower_body_ids = {joint_name_to_idx[nm] for nm in LOWER_BODY_BONES if nm in joint_name_to_idx}

    out_j = joints.copy().astype(np.uint8)
    out_w = weights.copy().astype(np.float32)

    hem_mask = pos[:, 1] <= float(pos[:, 1].min()) + 0.20
    max_hem_x = float(np.max(np.abs(pos[hem_mask, 0]))) if np.any(hem_mask) else 0.22
    half_blend_x = max(0.18, 0.85 * max_hem_x)
    is_apron = mesh_idx in APRON_INDICES

    for vi in range(pos.shape[0]):
        x = float(pos[vi, 0])
        y = float(pos[vi, 1])

        upper_entries: dict[int, float] = {}
        w_lower = 0.0
        for sl in range(4):
            ji = int(out_j[vi, sl])
            wv = float(out_w[vi, sl])
            if wv <= 1e-7:
                continue
            if ji in lower_body_ids:
                w_lower += wv
            else:
                upper_entries[ji] = upper_entries.get(ji, 0.0) + wv

        if w_lower <= 1e-5:
            top4 = sorted(upper_entries.items(), key=lambda kv: (-kv[1], kv[0]))[:4]
            tot = sum(v for _, v in top4)
            if tot > 1e-6:
                row_j = [0, 0, 0, 0]
                row_w = np.zeros(4, dtype=np.float32)
                already_unit = len(upper_entries) <= 4 and abs(tot - 1.0) <= 1e-6
                for k, (ji, wv) in enumerate(top4):
                    row_j[k] = ji
                    row_w[k] = np.float32(wv if already_unit else (wv / tot))
                row_w[0] = np.float32(max(0.0, 1.0 - float(row_w[1] + row_w[2] + row_w[3])))
                out_j[vi] = row_j
                out_w[vi] = row_w
            else:
                out_j[vi] = [j_hips, 0, 0, 0]
                out_w[vi] = [1.0, 0.0, 0.0, 0.0]
            continue

        if is_apron:
            f_hips_top = smoothstep(0.76, 0.94, y)
            f_hips = max(0.36, 0.36 + 0.64 * f_hips_top)
        else:
            f_hips_top = smoothstep(0.68, 0.92, y)
            f_hips = min(1.0, max(0.10, 0.10 + 0.90 * f_hips_top))

        # Smooth C1 bilateral L_Thigh / R_Thigh blend across X (+X is character left)
        s_lat = smoothstep(-half_blend_x, half_blend_x, x)
        t_left = 0.20 + 0.60 * s_lat
        hem_sym = smoothstep(0.45, 0.16, y)
        t_left = t_left * (1.0 - 0.35 * hem_sym) + 0.50 * (0.35 * hem_sym)

        w_hips = w_lower * f_hips
        w_thigh_tot = w_lower * (1.0 - f_hips)
        w_l_thigh = w_thigh_tot * t_left
        w_r_thigh = w_thigh_tot * (1.0 - t_left)

        lower_out: dict[int, float] = {}
        if w_hips > 1e-6:
            lower_out[j_hips] = w_hips
        if w_l_thigh > 1e-6:
            lower_out[j_l_thigh] = w_l_thigh
        if w_r_thigh > 1e-6:
            lower_out[j_r_thigh] = w_r_thigh

        # Keep upper_entries + lower_out strictly <= 4 slots with exact w_upper/w_lower invariance
        max_upper = max(0, 4 - len(lower_out))
        merged: dict[int, float] = {}
        if upper_entries and max_upper > 0:
            w_upper_tot = sum(upper_entries.values())
            kept_upper = sorted(upper_entries.items(), key=lambda kv: (-kv[1], kv[0]))[:max_upper]
            kept_sum = sum(v for _, v in kept_upper)
            if kept_sum > 1e-7:
                scale_u = w_upper_tot / kept_sum
                for ji, wv in kept_upper:
                    merged[ji] = wv * scale_u
        for ji, wv in lower_out.items():
            merged[ji] = merged.get(ji, 0.0) + wv

        top4 = sorted(merged.items(), key=lambda kv: (-kv[1], kv[0]))[:4]
        tot = sum(v for _, v in top4)
        if tot <= 1e-6:
            out_j[vi] = [j_hips, 0, 0, 0]
            out_w[vi] = [1.0, 0.0, 0.0, 0.0]
        else:
            row_j = np.array([0, 0, 0, 0], dtype=np.uint8)
            row_w = np.zeros(4, dtype=np.float32)
            for k, (ji, wv) in enumerate(top4):
                row_j[k] = ji
                row_w[k] = np.float32(wv / tot)
            row_w[0] = np.float32(max(0.0, 1.0 - float(row_w[1] + row_w[2] + row_w[3])))
            if np.array_equal(out_j[vi], row_j) and float(np.max(np.abs(out_w[vi] - row_w))) < 1e-5:
                continue
            out_j[vi] = row_j
            out_w[vi] = row_w

    return out_j, out_w


def bake_ogc_pin_color0(
    mesh_idx: int, mesh_name: str, pos: np.ndarray, orig_col_u16: np.ndarray
) -> np.ndarray:
    """Freeze canonical COLOR_0.r = 1.0 pinned / 0.0 free (inv_mass = 1.0 - r)."""
    out = orig_col_u16.copy().astype(np.uint16)
    n = pos.shape[0]
    y = pos[:, 1]
    x = pos[:, 0]
    y_min = float(y.min())
    y_max = float(y.max())

    if mesh_idx in SKIRT_INDICES:
        y_pin = max(y_min + 0.08, y_max - 0.10)
        max_free = 0.58 if mesh_idx == 16 else 0.72
        pin_r = np.empty(n, dtype=np.float32)
        for i in range(n):
            yi = float(y[i])
            pin_r[i] = 1.0 if yi >= y_pin else (1.0 - max_free * smoothstep(y_pin, y_min, yi))
        out[:, 0] = np.clip(np.round(pin_r * 65535.0), 0, 65535).astype(np.uint16)
    elif mesh_idx in LONG_COAT_INDICES:
        y_pin = 0.90
        max_free = 0.72
        pin_r = np.empty(n, dtype=np.float32)
        for i in range(n):
            yi = float(y[i])
            xi = abs(float(x[i]))
            pin_r[i] = 1.0 if (yi >= y_pin or xi > 0.25) else (1.0 - max_free * smoothstep(y_pin, y_min, yi))
        out[:, 0] = np.clip(np.round(pin_r * 65535.0), 0, 65535).astype(np.uint16)
    elif mesh_idx in APRON_INDICES:
        y_pin = 0.92
        max_free = 0.72
        pin_r = np.empty(n, dtype=np.float32)
        for i in range(n):
            yi = float(y[i])
            pin_r[i] = 1.0 if yi >= y_pin else (1.0 - max_free * smoothstep(y_pin, y_min, yi))
        out[:, 0] = np.clip(np.round(pin_r * 65535.0), 0, 65535).astype(np.uint16)
    elif mesh_name.startswith("hair_"):
        y_pin = 1.54
        if y_min < y_pin - 0.04:
            pin_r = np.empty(n, dtype=np.float32)
            for i in range(n):
                yi = float(y[i])
                pin_r[i] = 1.0 if yi >= y_pin else (1.0 - 0.56 * smoothstep(y_pin, y_min, yi))
            out[:, 0] = np.clip(np.round(pin_r * 65535.0), 0, 65535).astype(np.uint16)
        else:
            out[:, 0] = 65535
    else:
        out[:, 0] = 65535

    return out


def verify_lbs_walk_and_sit(
    doc: dict,
    ibms: np.ndarray,
    mesh_name: str,
    pos: np.ndarray,
    idx: np.ndarray,
    joints: np.ndarray,
    weights: np.ndarray,
) -> tuple[float, float]:
    """Run analytical LBS forward kinematics for peak Walk stride and Seated pose."""
    joint_nodes = doc["skins"][0]["joints"]
    parents: dict[int, int] = {}
    for pi, nd in enumerate(doc["nodes"]):
        for ci in nd.get("children", []):
            parents[ci] = pi

    def eval_skin_mats(
        delta_rot_by_name: dict[str, np.ndarray], hips_dy: float = 0.0
    ) -> np.ndarray:
        def local_m(ni: int) -> np.ndarray:
            nd = doc["nodes"][ni]
            m = np.eye(4, dtype=np.float64)
            r = quat_to_mat3(nd["rotation"]) if "rotation" in nd else np.eye(3, dtype=np.float64)
            nm = nd.get("name", "")
            if nm in delta_rot_by_name:
                r = r @ delta_rot_by_name[nm]
            m[:3, :3] = r
            if "translation" in nd:
                m[:3, 3] = nd["translation"]
            if nm == "Hips":
                m[1, 3] += hips_dy
            return m

        cache: dict[int, np.ndarray] = {}

        def world_m(ni: int) -> np.ndarray:
            if ni in cache:
                return cache[ni]
            p = parents.get(ni)
            wm = local_m(ni) if p is None else (world_m(p) @ local_m(ni))
            cache[ni] = wm
            return wm

        mats = np.empty((len(joint_nodes), 4, 4), dtype=np.float64)
        for ji, ni in enumerate(joint_nodes):
            ibm = ibms[ji].reshape(4, 4).T.astype(np.float64)
            mats[ji] = world_m(ni) @ ibm
        return mats

    def deform(skin_mats: np.ndarray) -> np.ndarray:
        n = pos.shape[0]
        p_h = np.concatenate([pos.astype(np.float64), np.ones((n, 1), dtype=np.float64)], axis=1)
        out = np.zeros((n, 3), dtype=np.float64)
        for sl in range(4):
            ji = joints[:, sl]
            wv = weights[:, sl : sl + 1].astype(np.float64)
            m = skin_mats[ji]
            out += np.einsum("nij,nj->ni", m, p_h)[:, :3] * wv
        return out

    tris = idx.reshape(-1, 3)
    e01_rest = np.linalg.norm(pos[tris[:, 1]] - pos[tris[:, 0]], axis=1)
    e12_rest = np.linalg.norm(pos[tris[:, 2]] - pos[tris[:, 1]], axis=1)
    e20_rest = np.linalg.norm(pos[tris[:, 0]] - pos[tris[:, 2]], axis=1)
    rest_edges = np.concatenate([e01_rest, e12_rest, e20_rest])
    valid_e = rest_edges > 1e-4

    walk_mats = eval_skin_mats(
        {
            "L_Thigh": _rot_x(0.42),
            "R_Thigh": _rot_x(-0.42),
            "L_Shin": _rot_x(-0.10),
            "R_Shin": _rot_x(-0.56),
        }
    )
    p_walk = deform(walk_mats)
    w_edges = np.concatenate(
        [
            np.linalg.norm(p_walk[tris[:, 1]] - p_walk[tris[:, 0]], axis=1),
            np.linalg.norm(p_walk[tris[:, 2]] - p_walk[tris[:, 1]], axis=1),
            np.linalg.norm(p_walk[tris[:, 0]] - p_walk[tris[:, 2]], axis=1),
        ]
    )
    max_stretch = float(np.max(w_edges[valid_e] / rest_edges[valid_e]))

    sit_mats = eval_skin_mats(
        {
            "L_Thigh": _rot_x(1.42),
            "R_Thigh": _rot_x(1.42),
            "L_Shin": _rot_x(-1.42),
            "R_Shin": _rot_x(-1.42),
        },
        hips_dy=-0.42,
    )
    p_sit = deform(sit_mats)
    sit_min_y = float(np.min(p_sit[:, 1]))

    assert max_stretch < 1.38, f"{mesh_name}: excessive walk edge stretch {max_stretch:.3f}x"
    assert sit_min_y >= 0.02, f"{mesh_name}: seated hem clips floor at y={sit_min_y:.3f} m"
    return max_stretch, sit_min_y


def bake_wardrobe_lod0(lod0_body_path: Path, wardrobe_path: Path) -> dict[str, Any]:
    """Idempotently normalize and verify 72-joint `modular_wardrobe_v3_sculpt.glb`."""
    d0, b0 = parse_glb(lod0_body_path)
    doc, bin_data = parse_glb(wardrobe_path)

    j0_names = [d0["nodes"][ni]["name"] for ni in d0["skins"][0]["joints"]]
    ibm0 = read_accessor(d0, b0, d0["skins"][0]["inverseBindMatrices"]).astype(np.float32)

    skin = doc["skins"][0]
    joint_nodes = skin["joints"]
    jnames = [doc["nodes"][ji]["name"] for ji in joint_nodes]
    assert jnames == j0_names, "Wardrobe LOD0 joint order mismatch vs body LOD0"
    assert len(doc["meshes"]) == 100, f"Expected 100 wardrobe meshes, got {len(doc['meshes'])}"

    jname_to_idx = {nm: i for i, nm in enumerate(jnames)}
    lower_leg_ids = {jname_to_idx[nm] for nm in LOWER_LEG_BONES if nm in jname_to_idx}

    out_doc = copy.deepcopy(doc)
    bvs: list[dict] = []
    accs: list[dict] = []
    bin_buf = bytearray()

    out_doc["skins"][0]["name"] = "CC0Human72"
    out_doc["skins"][0]["inverseBindMatrices"] = pack_accessor(
        bvs, accs, bin_buf, ibm0, "MAT4", 5126
    )

    rebuilt_meshes = []
    tot_verts = 0
    tot_tris = 0

    for mi, m in enumerate(doc["meshes"]):
        mname = m["name"]
        pr = m["primitives"][0]
        attrs = pr["attributes"]

        pos = read_accessor(doc, bin_data, attrs["POSITION"]).astype(np.float32)
        nrm = read_accessor(doc, bin_data, attrs["NORMAL"]).astype(np.float32)
        uv0 = read_accessor(doc, bin_data, attrs["TEXCOORD_0"]).astype(np.float32)
        idx = read_accessor(doc, bin_data, pr["indices"]).astype(np.uint32)
        uv0, idx = repair_degenerate_uv0(pos, uv0, idx)
        tan_raw = (
            read_accessor(doc, bin_data, attrs["TANGENT"]).astype(np.float32)
            if "TANGENT" in attrs
            else None
        )
        tan = ensure_unit_tangents(pos, nrm, uv0, idx, tan_raw)

        col_u16 = read_accessor(doc, bin_data, attrs["COLOR_0"]).astype(np.uint16)
        j_raw = read_accessor(doc, bin_data, attrs["JOINTS_0"]).astype(np.uint8)
        w_raw = read_accessor(doc, bin_data, attrs["WEIGHTS_0"]).astype(np.float32)

        if mi in OGC_CLOTH_SLOTS:
            j_fixed, w_fixed = repair_skirt_coat_weights(mi, pos, j_raw, w_raw, jname_to_idx)
            bad_leg = np.any(np.isin(j_fixed, list(lower_leg_ids)) & (w_fixed > 1e-6))
            assert not bad_leg, f"{mname}: residual shin/foot weight detected!"
            verify_lbs_walk_and_sit(out_doc, ibm0, mname, pos, idx, j_fixed, w_fixed)
        else:
            j_fixed, w_fixed = normalize_skin_weights(j_raw, w_raw)

        col_fixed = bake_ogc_pin_color0(mi, mname, pos, col_u16)

        w_sums = np.sum(w_fixed, axis=1)
        assert np.all(np.isfinite(w_fixed)) and np.all(np.abs(w_sums - 1.0) < 1e-4), (
            f"{mname}: non-normalized skin weights"
        )

        idx_comp = 5123 if pos.shape[0] < 65536 else 5125
        idx_arr = idx.astype(np.uint16 if idx_comp == 5123 else np.uint32)

        new_attrs = {
            "POSITION": pack_accessor(bvs, accs, bin_buf, pos, "VEC3", 5126, target=34962, minmax=True),
            "NORMAL": pack_accessor(bvs, accs, bin_buf, nrm, "VEC3", 5126, target=34962),
            "TEXCOORD_0": pack_accessor(bvs, accs, bin_buf, uv0, "VEC2", 5126, target=34962),
            "TANGENT": pack_accessor(bvs, accs, bin_buf, tan, "VEC4", 5126, target=34962),
            "COLOR_0": pack_accessor(
                bvs, accs, bin_buf, col_fixed, "VEC4", 5123, normalized=True, target=34962
            ),
            "JOINTS_0": pack_accessor(bvs, accs, bin_buf, j_fixed, "VEC4", 5121, target=34962),
            "WEIGHTS_0": pack_accessor(bvs, accs, bin_buf, w_fixed, "VEC4", 5126, target=34962),
        }
        new_idx_acc = pack_accessor(bvs, accs, bin_buf, idx_arr, "SCALAR", idx_comp, target=34963)
        rebuilt_meshes.append(
            {
                "name": mname,
                "primitives": [
                    {
                        "attributes": new_attrs,
                        "indices": new_idx_acc,
                        "material": pr["material"],
                        "mode": pr.get("mode", 4),
                    }
                ],
            }
        )
        tot_verts += int(pos.shape[0])
        tot_tris += int(idx.shape[0] // 3)

    out_doc["meshes"] = rebuilt_meshes
    out_doc["bufferViews"] = bvs
    out_doc["accessors"] = accs
    out_doc["asset"] = {"version": "2.0", "generator": "Survival Lab bake_characters_v3.py"}

    write_glb(wardrobe_path, out_doc, bytes(bin_buf))
    return {
        "file": wardrobe_path.name,
        "joints": 72,
        "meshes": len(rebuilt_meshes),
        "vertices": tot_verts,
        "triangles": tot_tris,
    }


def _find_blender() -> Path | None:
    env_b = os.environ.get("BLENDER_BIN")
    if env_b and Path(env_b).is_file():
        return Path(env_b)
    for cand in DEFAULT_BLENDER_CANDIDATES:
        if cand.is_file():
            return cand
    found = shutil.which("blender")
    return Path(found) if found else None


def _nearest_vertex_color_u16(
    src_pos: np.ndarray, src_col: np.ndarray, dst_pos: np.ndarray
) -> np.ndarray:
    if np.all(src_col == src_col[0]):
        return np.repeat(src_col[0:1], dst_pos.shape[0], axis=0).astype(np.uint16)
    out = np.empty((dst_pos.shape[0], 4), dtype=np.uint16)
    chunk = 512
    for start in range(0, dst_pos.shape[0], chunk):
        sub = dst_pos[start : start + chunk]
        diff = sub[:, None, :] - src_pos[None, :, :]
        d2 = np.sum(diff * diff, axis=2)
        nearest = np.argmin(d2, axis=1)
        out[start : start + chunk] = src_col[nearest]
    return out


_BLENDER_DECIMATE_HELPER = r"""
import sys
from pathlib import Path
import bmesh
import bpy

argv = sys.argv[sys.argv.index("--") + 1:]
src_glb = Path(argv[0])
dst_glb = Path(argv[1])

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=str(src_glb))

for obj in list(bpy.context.scene.objects):
    if obj.type != "MESH":
        continue
    nm = obj.name
    n_polys = len(obj.data.polygons)
    if nm.startswith("garment_"):
        ratio = max(0.32, 90.0 / max(n_polys, 1)) if n_polys > 120 else 0.80
        ratio = min(ratio, 0.36 if n_polys >= 600 else 0.55)
    elif nm.startswith("hair_"):
        # Long free locks and narrow, disconnected plaits lose their
        # outline first. Compact caps are replaced by the fitted scalp.
        height = obj.dimensions.z
        fragmented = len(obj.data.vertices) > n_polys * 1.15
        if height > 0.29 and fragmented:
            ratio = 0.52
        elif height >= 0.36:
            ratio = 0.42
        elif height >= 0.30:
            ratio = 0.34
        else:
            ratio = 0.26 if height < 0.20 else 0.30
        ratio = min(0.55, max(ratio, 80.0 / max(n_polys, 1)))
    elif nm.startswith("shoe_"):
        ratio = max(0.34, 70.0 / max(n_polys, 1)) if n_polys > 100 else 0.80
        ratio = min(ratio, 0.38 if n_polys >= 400 else 0.55)
    else:
        ratio = 0.35

    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj
    if obj.data.shape_keys:
        obj.shape_key_clear()
    if nm.startswith("garment_"):
        # A GLB stores separate vertices on either side of every UV
        # seam. Collapse each *position* once. BMesh keeps the UVs on
        # face corners, so adjacent patterns stay independent. Use the
        # same 10 micron scale as the runtime seam pass.
        surface = bmesh.new()
        surface.from_mesh(obj.data)
        bmesh.ops.remove_doubles(surface, verts=surface.verts[:], dist=1.0e-5)
        surface.to_mesh(obj.data)
        surface.free()
        obj.data.update()
    if ratio < 0.999 and n_polys > 40:
        mod = obj.modifiers.new(name="DecimateLOD1", type="DECIMATE")
        mod.decimate_type = "COLLAPSE"
        mod.ratio = ratio
        mod.use_collapse_triangulate = True
        bpy.ops.object.modifier_apply(modifier=mod.name)

    for attr_name in ("custom_normal", "sharp_edge", "sharp_face"):
        if attr_name in obj.data.attributes:
            obj.data.attributes.remove(obj.data.attributes[attr_name])
    try:
        bpy.ops.mesh.customdata_custom_splitnormals_clear()
    except Exception:
        pass

    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bmesh.ops.triangulate(bm, faces=bm.faces)
    for f in bm.faces:
        f.smooth = True
    for e in bm.edges:
        e.smooth = True
    bm.to_mesh(obj.data)
    bm.free()
    obj.data.update()

bpy.ops.export_scene.gltf(
    filepath=str(dst_glb),
    export_format="GLB",
    export_yup=True,
    export_texcoords=True,
    export_normals=True,
    export_tangents=False,
    export_skins=True,
    export_animations=False,
    export_morph=False,
    export_materials="EXPORT",
    export_image_format="NONE",
)
"""


def bake_wardrobe_lod1(
    lod0_body_path: Path,
    lod1_body_path: Path,
    wardrobe_lod0_path: Path,
    wardrobe_lod1_path: Path,
) -> dict[str, Any]:
    """Bake 38-joint decimated `modular_wardrobe_v3_lod1.glb` from `modular_wardrobe_v3_sculpt.glb`."""
    blender = _find_blender()
    if blender is None:
        raise RuntimeError("Blender executable not found (set BLENDER_BIN or install Blender)")

    d0_body, _ = parse_glb(lod0_body_path)
    d1_body, b1_body = parse_glb(lod1_body_path)
    dw0, bw0 = parse_glb(wardrobe_lod0_path)

    lod0_to_lod1 = compute_lod0_to_lod1_joint_map(d0_body, d1_body)
    j0_names = [dw0["nodes"][ni]["name"] for ni in dw0["skins"][0]["joints"]]
    j1_names = [d1_body["nodes"][ni]["name"] for ni in d1_body["skins"][0]["joints"]]
    j1_name_to_idx = {nm: i for i, nm in enumerate(j1_names)}
    ibm1 = read_accessor(d1_body, b1_body, d1_body["skins"][0]["inverseBindMatrices"]).astype(np.float32)
    lower_leg_ids_38 = {j1_name_to_idx[nm] for nm in LOWER_LEG_BONES if nm in j1_name_to_idx}

    orig_mesh_names = [m["name"] for m in dw0["meshes"]]
    orig_mesh_mats = [m["primitives"][0]["material"] for m in dw0["meshes"]]
    assert len(orig_mesh_names) == 100

    # Cache LOD0 pos + COLOR_0 u16 for lossless channel transfer (g=layer, b=bubble, a=compliance)
    orig_color_ref: dict[str, tuple[np.ndarray, np.ndarray]] = {}
    for m in dw0["meshes"]:
        pr = m["primitives"][0]
        p = read_accessor(dw0, bw0, pr["attributes"]["POSITION"]).astype(np.float32)
        c = read_accessor(dw0, bw0, pr["attributes"]["COLOR_0"]).astype(np.uint16)
        orig_color_ref[m["name"]] = (p, c)

    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = Path(tmp)
        helper_py = tmp_dir / "decimate_wardrobe_lod1.py"
        helper_py.write_text(_BLENDER_DECIMATE_HELPER, encoding="utf-8")
        raw_dec_glb = tmp_dir / "wardrobe_lod1_raw.glb"

        proc = run_command(
            [
                str(blender),
                "--background",
                "--python-exit-code",
                "1",
                "--factory-startup",
                "--python",
                str(helper_py),
                "--",
                str(wardrobe_lod0_path),
                str(raw_dec_glb),
            ],
            timeout=300,
        )
        if proc.returncode != 0 or not raw_dec_glb.is_file():
            raise RuntimeError(
                f"Blender LOD1 wardrobe decimation failed (rc={proc.returncode}):\n"
                f"{proc.stdout[-800:]}\n{proc.stderr[-800:]}"
            )
        exp_doc, exp_bin = parse_glb(raw_dec_glb)

    # Map exported 72-joint skin index -> LOD0 joint index -> LOD1 38-joint index
    exp_joint_nodes = exp_doc["skins"][0]["joints"]
    exp_j_to_lod1: dict[int, int] = {}
    for exp_ji, ni in enumerate(exp_joint_nodes):
        nm = exp_doc["nodes"][ni]["name"]
        lod0_ji = j0_names.index(nm)
        exp_j_to_lod1[exp_ji] = lod0_to_lod1[lod0_ji]

    exp_mesh_by_name: dict[str, int] = {}
    for node in exp_doc["nodes"]:
        if "mesh" in node:
            exp_mesh_by_name[node["name"]] = node["mesh"]
    for mi, m in enumerate(exp_doc["meshes"]):
        exp_mesh_by_name.setdefault(m["name"], mi)
    missing_m = [nm for nm in orig_mesh_names if nm not in exp_mesh_by_name]
    if missing_m:
        raise RuntimeError(f"Missing decimated LOD1 wardrobe meshes: {missing_m[:5]}")

    # Build clean 38-joint node hierarchy cloned directly from fixed `cc0_human_v3_sculpt_lod1.glb`
    # Nodes 0..37 = the 38 joints in exact `CC0Human38` order; node 38 = `CC0Human38` root;
    # nodes 39..138 = the 100 wardrobe mesh nodes under root.
    d1_joint_nodes = d1_body["skins"][0]["joints"]
    d1_old_to_new: dict[int, int] = {old_ni: new_i for new_i, old_ni in enumerate(d1_joint_nodes)}
    _, d1_parents = compute_node_world_mats(d1_body)

    out_nodes: list[dict[str, Any]] = []
    root_joint_children: list[int] = []
    for new_i, old_ni in enumerate(d1_joint_nodes):
        src_nd = d1_body["nodes"][old_ni]
        nd: dict[str, Any] = {"name": src_nd["name"]}
        if "translation" in src_nd:
            nd["translation"] = list(src_nd["translation"])
        if "rotation" in src_nd:
            nd["rotation"] = list(src_nd["rotation"])
        if "scale" in src_nd:
            nd["scale"] = list(src_nd["scale"])
        child_joints = [d1_old_to_new[c] for c in src_nd.get("children", []) if c in d1_old_to_new]
        if child_joints:
            nd["children"] = child_joints
        out_nodes.append(nd)
        if d1_parents.get(old_ni) not in d1_old_to_new:
            root_joint_children.append(new_i)

    mesh_node_start = len(out_nodes)
    mesh_node_indices = list(range(mesh_node_start, mesh_node_start + 100))
    for mi, mname in enumerate(orig_mesh_names):
        out_nodes.append({"name": mname, "mesh": mi, "skin": 0})

    root_node_idx = len(out_nodes)
    out_nodes.append({"name": "CC0Human38", "children": root_joint_children + mesh_node_indices})

    bvs: list[dict] = []
    accs: list[dict] = []
    bin_buf = bytearray()

    ibm_acc = pack_accessor(bvs, accs, bin_buf, ibm1, "MAT4", 5126)

    out_doc: dict[str, Any] = {
        "asset": {"version": "2.0", "generator": "Survival Lab bake_characters_v3.py"},
        "scene": 0,
        "scenes": [{"name": "ModularWardrobeLOD1", "nodes": [root_node_idx]}],
        "nodes": out_nodes,
        "skins": [
            {
                "name": "CC0Human38",
                "joints": list(range(38)),
                "skeleton": 0,
                "inverseBindMatrices": ibm_acc,
            }
        ],
        "meshes": [],
        "samplers": copy.deepcopy(
            dw0.get("samplers", [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}])
        ),
        "images": copy.deepcopy(dw0["images"]),
        "textures": copy.deepcopy(dw0["textures"]),
        "materials": copy.deepcopy(dw0["materials"]),
        "bufferViews": bvs,
        "accessors": accs,
    }

    rebuilt_meshes = []
    tot_verts = 0
    tot_tris = 0

    for new_mi, mname in enumerate(orig_mesh_names):
        old_mi = exp_mesh_by_name[mname]
        pr = exp_doc["meshes"][old_mi]["primitives"][0]
        attrs = pr["attributes"]

        pos = read_accessor(exp_doc, exp_bin, attrs["POSITION"]).astype(np.float32)
        nrm = read_accessor(exp_doc, exp_bin, attrs["NORMAL"]).astype(np.float32)
        uv0 = read_accessor(exp_doc, exp_bin, attrs["TEXCOORD_0"]).astype(np.float32)
        idx = read_accessor(exp_doc, exp_bin, pr["indices"]).astype(np.uint32)
        uv0, idx = repair_degenerate_uv0(pos, uv0, idx)
        tan_raw = (
            read_accessor(exp_doc, exp_bin, attrs["TANGENT"]).astype(np.float32)
            if "TANGENT" in attrs
            else None
        )
        tan = ensure_unit_tangents(pos, nrm, uv0, idx, tan_raw)

        # Remap 72j -> 38j and merge duplicate joint weights
        j_raw = read_accessor(exp_doc, exp_bin, attrs["JOINTS_0"]).astype(np.int64)
        w_raw = read_accessor(exp_doc, exp_bin, attrs["WEIGHTS_0"]).astype(np.float32)
        j_mapped = np.vectorize(exp_j_to_lod1.get)(j_raw).astype(np.uint8)
        j_38, w_38 = normalize_skin_weights(j_mapped, w_raw)

        if new_mi in OGC_CLOTH_SLOTS:
            j_38, w_38 = repair_skirt_coat_weights(new_mi, pos, j_38, w_38, j1_name_to_idx)
            bad_leg = np.any(np.isin(j_38, list(lower_leg_ids_38)) & (w_38 > 1e-6))
            assert not bad_leg, f"LOD1 {mname}: residual lower-leg weight detected!"
            verify_lbs_walk_and_sit(out_doc, ibm1, f"LOD1:{mname}", pos, idx, j_38, w_38)

        src_pos, src_col = orig_color_ref[mname]
        col_trans = _nearest_vertex_color_u16(src_pos, src_col, pos)
        col_fixed = bake_ogc_pin_color0(new_mi, mname, pos, col_trans)

        assert np.all(j_38 < 38), f"LOD1 {mname}: joint index >= 38"
        assert np.all(np.abs(np.sum(w_38, axis=1) - 1.0) < 1e-4), f"LOD1 {mname}: non-normalized weights"

        idx_comp = 5123 if pos.shape[0] < 65536 else 5125
        idx_arr = idx.astype(np.uint16 if idx_comp == 5123 else np.uint32)

        new_attrs = {
            "POSITION": pack_accessor(bvs, accs, bin_buf, pos, "VEC3", 5126, target=34962, minmax=True),
            "NORMAL": pack_accessor(bvs, accs, bin_buf, nrm, "VEC3", 5126, target=34962),
            "TEXCOORD_0": pack_accessor(bvs, accs, bin_buf, uv0, "VEC2", 5126, target=34962),
            "TANGENT": pack_accessor(bvs, accs, bin_buf, tan, "VEC4", 5126, target=34962),
            "COLOR_0": pack_accessor(
                bvs, accs, bin_buf, col_fixed, "VEC4", 5123, normalized=True, target=34962
            ),
            "JOINTS_0": pack_accessor(bvs, accs, bin_buf, j_38, "VEC4", 5121, target=34962),
            "WEIGHTS_0": pack_accessor(bvs, accs, bin_buf, w_38, "VEC4", 5126, target=34962),
        }
        new_idx_acc = pack_accessor(bvs, accs, bin_buf, idx_arr, "SCALAR", idx_comp, target=34963)
        rebuilt_meshes.append(
            {
                "name": mname,
                "primitives": [
                    {
                        "attributes": new_attrs,
                        "indices": new_idx_acc,
                        "material": orig_mesh_mats[new_mi],
                        "mode": 4,
                    }
                ],
            }
        )
        tot_verts += int(pos.shape[0])
        tot_tris += int(idx.shape[0] // 3)

    out_doc["meshes"] = rebuilt_meshes
    write_glb(wardrobe_lod1_path, out_doc, bytes(bin_buf))

    return {
        "file": wardrobe_lod1_path.name,
        "joints": 38,
        "meshes": len(rebuilt_meshes),
        "vertices": tot_verts,
        "triangles": tot_tris,
        "verts_per_tri": round(tot_verts / max(tot_tris, 1), 3),
        "bytes": wardrobe_lod1_path.stat().st_size,
    }


# ---------------------------------------------------------------------------
# Stage 4: Dedicated v3 Character PBR Texture Baker (1K skin, iris eye, alpha hair)
# ---------------------------------------------------------------------------


def _periodic_bandpass(
    size: int,
    seed: int,
    f_lo: float,
    f_hi: float,
    *,
    aniso_x: float = 1.0,
    aniso_y: float = 1.0,
) -> np.ndarray:
    rng = np.random.default_rng(seed)
    white = rng.standard_normal((size, size))
    spec = np.fft.rfft2(white)
    fy = np.fft.fftfreq(size)[:, None] * size
    fx = np.fft.rfftfreq(size)[None, :] * size
    r = np.sqrt((fx / max(aniso_x, 1e-4)) ** 2 + (fy / max(aniso_y, 1e-4)) ** 2)
    band = (r >= f_lo) & (r <= f_hi)
    weight = np.where(band, 1.0 / np.maximum(r, 1.0), 0.0)
    field = np.fft.irfft2(spec * weight, s=(size, size)).astype(np.float32)
    lo, hi = float(field.min()), float(field.max())
    if hi - lo < 1e-8:
        return np.full((size, size), 0.5, dtype=np.float32)
    return (field - lo) / (hi - lo)


def _height_to_opengl_normal(height: np.ndarray, strength: float) -> np.ndarray:
    """Compute OpenGL (+G = up) tangent-space normal map from periodic height field."""
    dx = (np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)) * (0.5 * strength)
    dy = (np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)) * (0.5 * strength)
    nrm = np.stack((-dx, dy, np.ones_like(dx)), axis=2)
    nrm /= np.maximum(np.linalg.norm(nrm, axis=2, keepdims=True), 1e-6)
    return nrm.astype(np.float32)


def _build_rgba_mips(rgba0: np.ndarray, *, preserve_alpha_coverage: bool = False) -> list[np.ndarray]:
    """Build full mip chain down to 1x1; optionally preserve alpha cutout coverage across mips."""
    levels = [rgba0.astype(np.uint8)]
    ref_cov = float(np.mean(rgba0[..., 3] >= 128)) if preserve_alpha_coverage else 1.0
    cur = rgba0.astype(np.float32)
    while cur.shape[0] > 1 or cur.shape[1] > 1:
        h = max(1, cur.shape[0] // 2)
        w = max(1, cur.shape[1] // 2)
        fh = 2 if cur.shape[0] > 1 else 1
        fw = 2 if cur.shape[1] > 1 else 1
        down = cur.reshape(h, fh, w, fw, 4).mean(axis=(1, 3))
        if preserve_alpha_coverage and down.shape[0] >= 4:
            a = down[..., 3]
            # Scale alpha subtly so coverage >= 128 tracks mip0 closely without collapsing
            lo_s, hi_s = 0.7, 2.0
            for _ in range(10):
                mid = 0.5 * (lo_s + hi_s)
                cov = float(np.mean(np.clip(a * mid, 0.0, 255.0) >= 128.0))
                if cov < ref_cov:
                    lo_s = mid
                else:
                    hi_s = mid
            down[..., 3] = np.clip(a * (0.5 * (lo_s + hi_s)), 0.0, 255.0)
        levels.append(np.rint(np.clip(down, 0.0, 255.0)).astype(np.uint8))
        cur = down
    return levels


def _build_normal_mips(nrm0: np.ndarray) -> list[np.ndarray]:
    levels = []
    cur = nrm0.astype(np.float32)
    while True:
        u = cur / np.maximum(np.linalg.norm(cur, axis=2, keepdims=True), 1e-6)
        rgba = np.concatenate((u * 0.5 + 0.5, np.ones((*u.shape[:2], 1), dtype=np.float32)), axis=2)
        levels.append(np.rint(np.clip(rgba, 0.0, 1.0) * 255.0).astype(np.uint8))
        if cur.shape[0] == 1 and cur.shape[1] == 1:
            break
        h = max(1, cur.shape[0] // 2)
        w = max(1, cur.shape[1] // 2)
        fh = 2 if cur.shape[0] > 1 else 1
        fw = 2 if cur.shape[1] > 1 else 1
        cur = cur.reshape(h, fh, w, fw, 3).mean(axis=(1, 3))
    return levels


def _pack_pbr_triplet(
    rgb: np.ndarray,
    alpha: np.ndarray,
    height: np.ndarray,
    ao: np.ndarray,
    rough: np.ndarray,
    *,
    bump_strength: float,
    preserve_alpha_coverage: bool = False,
) -> dict[str, list[np.ndarray]]:
    diff0 = np.concatenate(
        (
            np.rint(np.clip(rgb, 0.0, 1.0) * 255.0).astype(np.uint8),
            np.rint(np.clip(alpha, 0.0, 1.0) * 255.0).astype(np.uint8)[..., None],
        ),
        axis=2,
    )
    arm0 = np.stack(
        (
            np.rint(np.clip(ao, 0.0, 1.0) * 255.0).astype(np.uint8),
            np.rint(np.clip(rough, 0.0, 1.0) * 255.0).astype(np.uint8),
            np.zeros(ao.shape, dtype=np.uint8),  # strictly dielectric metallic = 0
            np.full(ao.shape, 255, dtype=np.uint8),
        ),
        axis=2,
    )
    nrm0 = _height_to_opengl_normal(height, bump_strength)
    return {
        "Diffuse": _build_rgba_mips(diff0, preserve_alpha_coverage=preserve_alpha_coverage),
        "arm": _build_rgba_mips(arm0, preserve_alpha_coverage=False),
        "nor_gl": _build_normal_mips(nrm0),
    }


def _gen_v3_skin(size: int = 1024) -> dict[str, list[np.ndarray]]:
    pores = _periodic_bandpass(size, 3101, 48.0, 190.0)
    micro = _periodic_bandpass(size, 3102, 14.0, 48.0)
    broad = _periodic_bandpass(size, 3103, 3.0, 14.0)
    h = 0.55 * pores + 0.30 * micro + 0.15 * broad
    # Neutral warm-ivory base for clean ResidentDNA melanin tinting
    base = 0.62 + 0.08 * h + 0.03 * (broad - 0.5)
    rgb = np.stack(
        (
            np.clip(base * 1.03, 0.45, 0.90),
            np.clip(base * 0.99, 0.42, 0.88),
            np.clip(base * 0.96, 0.40, 0.86),
        ),
        axis=2,
    )
    ao = np.clip(0.84 + 0.14 * h, 0.78, 0.99)
    rough = np.clip(0.52 + 0.12 * (1.0 - pores), 0.45, 0.68)
    return _pack_pbr_triplet(rgb, np.ones((size, size), dtype=np.float32), h, ao, rough, bump_strength=1.8)


# The CC0 head uses one material for two globes and both rows of teeth.
# These UVs project the fitted rotation axes through the front of each
# globe at neutral gaze. The third coordinate is the limbus radius (~6 mm).
IRIS_REGIONS_UV = ((0.2751, 0.6852, 0.109), (0.7238, 0.2838, 0.109))


def _gen_v3_eye(size: int = 512) -> dict[str, list[np.ndarray]]:
    """Paint the shared eye and tooth atlas. Pigment comes from the resident."""
    y, x = (np.mgrid[0:size, 0:size].astype(np.float32) + 0.5) / float(size)
    left, right = IRIS_REGIONS_UV
    side = np.hypot(x - left[0], y - left[1]) < np.hypot(x - right[0], y - right[1])
    u, v, radius = (np.where(side, a, b) for a, b in zip(left, right, strict=True))
    r = np.hypot(x - u, y - v) / radius
    angle = np.arctan2(y - v, x - u) / math.tau + 0.5 * side
    grain = _periodic_bandpass(size, 3201, 12.0, 78.0) - 0.5

    def smooth(a, b):
        t = np.clip((r - a) / (b - a), 0.0, 1.0)
        return t * t * (3.0 - 2.0 * t)

    # A common angular warp carries several scales of fibres between
    # the scalloped pupil border, the golden collarette and the dark rim.
    rng = np.random.default_rng(3202)

    def strands(n, phase):
        samples = rng.uniform(-1.0, 1.0, n)
        f = (phase % 1.0) * n
        i = f.astype(np.int32)
        t = f - i
        return samples[i % n] * (1.0 - t) + samples[(i + 1) % n] * t

    flow = strands(19, angle)
    ray = angle + 0.009 * flow * (r - 0.48) + 0.003 * np.sin(r * 8.0 + flow * 4.0)
    wisps = strands(83, ray)
    fibres = 0.12 * wisps + 0.17 * strands(173, ray + 0.0015 * grain)
    collar = np.exp(-((r - 0.49 - 0.065 * wisps) / 0.07) ** 2)
    value = (0.49 + 0.07 * flow + fibres + 0.06 * grain) * (0.6 + 0.4 * smooth(0.34, 0.53))
    value *= 1.0 - 0.74 * smooth(0.77 + 0.05 * wisps, 0.98)
    iris = np.stack((value + 0.12 * collar, value + 0.04 * collar, value - 0.08 * collar), axis=2)
    iris = 0.032 + (iris - 0.032) * smooth(0.30, 0.35)[..., None]

    edge = smooth(1.10, 2.28)
    blush = edge * np.maximum(0.0, strands(54, angle + 0.007 * grain + 0.015 * r) - 0.58)
    white = 0.715 - 0.18 * edge + 0.06 * grain
    sclera = np.stack((white, white - 0.028 - 0.18 * blush, white - 0.046 - 0.12 * blush), axis=2)
    surface = smooth(0.955 + 0.018 * flow, 1.048)
    diffuse = iris + (sclera - iris) * surface[..., None]
    rough = 0.235 + 0.16 * surface + 0.04 * grain
    ao = 0.98 - 0.19 * edge

    # Leave gutters around the separate enamel island. Wet catchlights
    # belong to the scene lighting and the corneal normals, never the paint.
    teeth = (x < 0.15) & (y < 0.11)
    enamel = np.clip(1.0 - 18.0 * np.abs(y - 0.041), 0.0, 1.0)
    diffuse[teeth] = (0.54 + 0.22 * enamel[teeth, None]) * np.array([1.0, 0.94, 0.86])
    rough[teeth] = 0.60 - 0.09 * enamel[teeth]
    ao[teeth] = 0.67 + 0.26 * enamel[teeth]
    texture = grain * (0.08 + 0.32 * surface + 0.34 * teeth)
    return _pack_pbr_triplet(diffuse, np.ones_like(rough), texture, ao, rough, bump_strength=0.33)


def _gen_v3_hair_strands(size: int = 512) -> dict[str, list[np.ndarray]]:
    """Generate anisotropic hair strand PBR triplet with 21%-25% alpha cutout coverage."""
    strands_hi = _periodic_bandpass(size, 3301, 24.0, 140.0, aniso_x=0.14, aniso_y=1.0)
    strands_lo = _periodic_bandpass(size, 3302, 8.0, 36.0, aniso_x=0.18, aniso_y=1.0)
    h = 0.62 * strands_hi + 0.38 * strands_lo

    # Vertical coordinate v in [0, 1]: 0 = scalp root (dense), 1 = tapered wispy tips
    v = np.linspace(0.0, 1.0, size, dtype=np.float32)[:, None]
    u = np.linspace(0.0, 1.0, size, dtype=np.float32)[None, :]
    # Strand taper waves across U so hair cards terminate in natural locks
    tip_cut = 0.72 + 0.20 * np.sin(u * math.tau * 7.0 + 0.4) * 0.5 + 0.18 * strands_lo
    root_solid = np.clip(1.0 - v / 0.12, 0.0, 1.0)
    mid_density = np.clip((h - 0.14) / 0.24, 0.0, 1.0)
    tip_fade = np.clip((tip_cut - v) / 0.12, 0.0, 1.0)
    alpha = np.clip(np.maximum(root_solid, mid_density * tip_fade), 0.0, 1.0)

    lum = np.clip(0.62 + 0.32 * h, 0.50, 0.96)
    rgb = np.stack((lum, lum * 0.985, lum * 0.97), axis=2)
    ao = np.clip(0.76 + 0.24 * h, 0.66, 0.99)
    rough = np.clip(0.74 + 0.16 * (1.0 - strands_hi), 0.68, 0.92)
    return _pack_pbr_triplet(
        rgb, alpha, h, ao, rough, bump_strength=3.6, preserve_alpha_coverage=True
    )


def _gen_v3_wardrobe_fabrics(size: int = 512) -> dict[str, list[np.ndarray]]:
    y = np.arange(size, dtype=np.float32)[:, None]
    x = np.arange(size, dtype=np.float32)[None, :]
    twill = 0.5 + 0.5 * np.sin((x + y) * (math.tau / 8.0)) * np.cos((x - y) * (math.tau / 16.0))
    slub = _periodic_bandpass(size, 3401, 10.0, 56.0, aniso_x=0.35, aniso_y=1.0)
    h = 0.55 * twill + 0.45 * slub
    shade = np.clip(0.84 + 0.14 * h, 0.78, 0.99)
    rgb = np.stack((shade, shade * 0.992, shade * 0.984), axis=2)
    ao = np.clip(0.76 + 0.22 * h, 0.70, 0.99)
    rough = np.clip(0.82 + 0.10 * (1.0 - h), 0.78, 0.95)
    return _pack_pbr_triplet(rgb, np.ones((size, size), dtype=np.float32), h, ao, rough, bump_strength=3.2)


def _gen_v3_footwear_leather(size: int = 512) -> dict[str, list[np.ndarray]]:
    pebble = _periodic_bandpass(size, 3501, 22.0, 96.0)
    crease = _periodic_bandpass(size, 3502, 5.0, 22.0)
    h = 0.68 * pebble + 0.32 * crease
    shade = np.clip(0.82 + 0.16 * h, 0.76, 0.98)
    rgb = np.stack((shade, shade * 0.993, shade * 0.985), axis=2)
    ao = np.clip(0.74 + 0.24 * h, 0.68, 0.99)
    rough = np.clip(0.40 + 0.14 * (1.0 - pebble), 0.34, 0.58)
    return _pack_pbr_triplet(rgb, np.ones((size, size), dtype=np.float32), h, ao, rough, bump_strength=2.8)


def verify_hair_alpha_coverage(hair_diffuse_path: Path) -> float:
    """Return fraction of mip-0 pixels with alpha < 128 on `hair_strands-Diffuse.ktx2`."""
    arr = decode_ktx2_mip0_map([hair_diffuse_path])[hair_diffuse_path]
    return float(np.mean(arr[..., 3] < 128))


def bake_character_textures_v3(
    tex_dir: Path,
    *,
    fast: bool = True,
    overwrite_existing: bool = True,
    only: str | None = None,
) -> dict[str, Path]:
    """Bake all 5 canonical v3 character KTX2 PBR triplets with alpha-preserved hair strands.

    When `overwrite_existing=False`, preserves curated UV-unwrapped v3 textures (e.g. painted
    facial features on `char_skin-Diffuse.ktx2`) that already exist and pass validation, while
    filling each missing channel without replacing its neighbours.
    """
    tex_dir.mkdir(parents=True, exist_ok=True)
    generators = {
        "char_skin": _gen_v3_skin,
        "char_eye": _gen_v3_eye,
        "hair_strands": _gen_v3_hair_strands,
        "wardrobe_fabrics": _gen_v3_wardrobe_fabrics,
        "footwear_leather": _gen_v3_footwear_leather,
    }
    if only is not None and only not in generators:
        raise ValueError(f"unknown character texture {only}")

    jobs: list[dict[str, Any]] = []
    outputs: dict[str, Path] = {}
    for spec in CHARACTER_TEXTURE_SPECS:
        stem = spec["stem"]
        if only is not None and stem != only:
            continue
        gen_fn, res, alpha_cutout = generators[stem], spec["resolution"], spec["alpha_cutout"]
        lvls = None
        for suffix, fmt in (("Diffuse", "bc7-srgb"), ("nor_gl", "bc5-unorm"), ("arm", "bc7-unorm")):
            out = tex_dir / f"{stem}-{suffix}.ktx2"
            outputs[f"{stem}-{suffix}"] = out
            if not overwrite_existing and out.is_file():
                continue
            if lvls is None:
                lvls = gen_fn(res)
            jobs.append(
                {
                    "format": fmt,
                    "levels": lvls[suffix],
                    "output": out,
                    "preserve_alpha": bool(alpha_cutout and suffix == "Diffuse"),
                    "fast": fast,
                    "writer": "Survival Lab CC0 Human v3 Sculpt PBR",
                }
            )
    if jobs:
        batch_encode_raw_mips(jobs, zstd_level=9)

    if only not in (None, "hair_strands"):
        return outputs
    hair_cov = verify_hair_alpha_coverage(tex_dir / "hair_strands-Diffuse.ktx2")
    if not (0.10 <= hair_cov <= 0.40):
        raise RuntimeError(
            f"hair_strands-Diffuse.ktx2 alpha<128 coverage {hair_cov * 100:.1f}% outside [10%, 40%]"
        )
    return outputs


# ---------------------------------------------------------------------------
# Stage 5: Canonical `assets/kits/characters/character_manifest.json` writer
# ---------------------------------------------------------------------------


def _sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _glb_summary(path: Path) -> dict[str, Any]:
    doc, bin_data = parse_glb(path)
    skins = doc.get("skins", [])
    joints = [doc["nodes"][ni]["name"] for ni in skins[0]["joints"]] if skins else []
    meshes = doc.get("meshes", [])
    tot_v = 0
    tot_t = 0
    max_morph = 0
    min_y = math.inf
    max_y = -math.inf
    for m in meshes:
        for pr in m.get("primitives", []):
            attrs = pr.get("attributes", {})
            pos = read_accessor(doc, bin_data, attrs["POSITION"]).astype(np.float32)
            tot_v += int(pos.shape[0])
            min_y = min(min_y, float(pos[:, 1].min()))
            max_y = max(max_y, float(pos[:, 1].max()))
            if "indices" in pr:
                tot_t += int(doc["accessors"][pr["indices"]]["count"]) // 3
            else:
                tot_t += int(pos.shape[0]) // 3
            max_morph = max(max_morph, len(pr.get("targets", [])))
    return {
        "joints": joints,
        "joint_count": len(joints),
        "mesh_count": len(meshes),
        "mesh_names": [m.get("name", "") for m in meshes],
        "morph_count": max_morph,
        "animation_count": len(doc.get("animations", [])),
        "vertex_count": tot_v,
        "triangle_count": tot_t,
        "height_m": round(max_y - min_y, 4) if math.isfinite(min_y) else 0.0,
        "sha256": _sha256_file(path),
    }


def bake_hands(char_dir: Path) -> None:
    """Retain one pigment stream on each skin. Leave eyes and garments alone."""
    tag = "hand_pigment_linear_v1"
    for lod in range(3):
        path = char_dir / f"cc0_human_v3_sculpt_lod{lod}.glb"
        doc, blob = parse_glb(path)
        (body,) = (m for m in doc["meshes"] if m["name"].endswith("Body"))
        (prim,) = body["primitives"]
        attrs = prim["attributes"]
        pos = read_accessor(doc, blob, attrs["POSITION"])
        normal = read_accessor(doc, blob, attrs["NORMAL"])
        if lod == 0:
            skin = doc["skins"][0]
            names = [doc["nodes"][i]["name"] for i in skin["joints"]]
            inverse = read_accessor(doc, blob, skin["inverseBindMatrices"])
            binds = np.linalg.inv(inverse.reshape(-1, 4, 4).transpose(0, 2, 1).astype(np.float64))
            joints = dict(zip(names, binds, strict=True))
            ids = read_accessor(doc, blob, attrs["JOINTS_0"])
            weights = read_accessor(doc, blob, attrs["WEIGHTS_0"])
            major = ids[np.arange(len(pos)), weights.argmax(axis=1)]
            dominant = {name: np.flatnonzero(major == i) for i, name in enumerate(names)}
            reference = pos
        rgba = hand_pigment(pos, normal, joints, reference, dominant)
        extras = body.setdefault("extras", {})
        data = bytearray(blob)
        if "COLOR_0" in attrs:
            attr = doc["accessors"][attrs["COLOR_0"]]
            view = doc["bufferViews"][attr["bufferView"]]
            offset = view.get("byteOffset", 0)
            if (
                extras.get("body_color") != tag
                or attr["type"] != "VEC4"
                or attr["componentType"] != 5121
                or not attr.get("normalized")
                or attr["count"] != len(pos)
                or attr.get("byteOffset", 0)
                or view.get("byteStride", 4) != 4
                or view["byteLength"] != rgba.nbytes
                or not 0 <= offset <= len(blob) - rgba.nbytes
            ):
                raise ValueError(f"{path.name}: unrecognized skin COLOR_0")
            data[offset : offset + rgba.nbytes] = rgba.tobytes()
        else:
            attrs["COLOR_0"] = pack_accessor(
                doc["bufferViews"], doc["accessors"], data,
                rgba, "VEC4", 5121, target=34962, normalized=True,
            )
            extras["body_color"] = tag
        write_glb(path, doc, bytes(data))


def eye_centres(doc, data):
    """Fit the sclera in bind space and express its centre in each eye joint.

    The front of the mesh includes raised iris geometry. Fit the side wall
    of the globe instead. This also excludes the mouth and teeth sharing
    the eyes primitive, using skin membership rather than a vertex range.
    """
    skin = doc["skins"][0]
    bones = [doc["nodes"][i]["name"] for i in skin["joints"]]
    inverse = read_accessor(doc, data, skin["inverseBindMatrices"]).reshape(-1, 4, 4)
    eyes = next(m for m in doc["meshes"] if m.get("name") == "CC0HumanLOD0Eyes")
    result = {}
    for label in ("L_Eye", "R_Eye"):
        joint = bones.index(label)
        samples = []
        for prim in eyes["primitives"]:
            a = prim["attributes"]
            ids = read_accessor(doc, data, a["JOINTS_0"])
            weights = read_accessor(doc, data, a["WEIGHTS_0"]).astype(np.float64)
            member = (weights * (ids == joint)).sum(1) > weights.sum(1) * 0.9
            xyz = read_accessor(doc, data, a["POSITION"])[member]
            normals = read_accessor(doc, data, a["NORMAL"])[member]
            samples.append(np.column_stack((xyz, normals)))
        points = np.unique(np.vstack(samples), axis=0).astype(np.float64)
        if len(points) < 12 or not np.isfinite(points).all():
            raise ValueError(f"{label} has no usable globe")
        normals = points[:, 3:]
        # Use the splitting plane of the normal distribution. The more
        # densely tessellated cornea faces along its average normal.
        alignment = normals @ normals.mean(axis=0)
        shell = points[alignment <= np.median(alignment), :3]
        origin = shell.mean(axis=0)
        p = shell - origin
        rhs = (p * p).sum(axis=1)
        centre, _, rank, _ = np.linalg.lstsq(2 * p, rhs - rhs.mean(), rcond=None)
        radii = np.linalg.norm(p - centre, axis=1)
        if rank != 3 or radii.std() > 0.06 * radii.mean():
            raise ValueError(f"{label} sclera has no stable centre")
        local = inverse[joint].T @ np.append(centre + origin, 1.0)
        if not np.isfinite(local).all() or np.linalg.norm(local[:3]) > 2 * radii.mean():
            raise ValueError(f"{label} pivot is outside the eye socket")
        result[label] = local[:3].round(8).tolist()
    return result


def eye_socket_deltas(doc, data, centres):
    """Fit the rigid part of each lid deformation to the globe below it.

    A tangent slide over the cornea leaves the socket alone. For each
    identity channel solve for the translation whose radial components
    best follow the *closed* eyelid, then express it in the parent's axes.
    """
    skin = doc["skins"][0]
    bones = [doc["nodes"][i]["name"] for i in skin["joints"]]
    inverse = read_accessor(doc, data, skin["inverseBindMatrices"]).reshape(-1, 4, 4)
    head = inverse[bones.index("Head")].T[:3, :3]
    body = next(m for m in doc["meshes"] if m.get("name") == "CC0HumanLOD0Body")
    names = body["extras"]["targetNames"]
    if any(not names[i].startswith(f"pca_{i:02}_") for i in range(12)):
        raise ValueError("unexpected face control order")
    result = {}
    for label, blink in (("L_Eye", "eyeBlinkLeft"), ("R_Eye", "eyeBlinkRight")):
        bone = bones.index(label)
        centre = np.linalg.solve(inverse[bone].T, np.append(centres[label], 1.0))[:3]
        normals, radial = [], []
        for prim in body["primitives"]:
            xyz = read_accessor(doc, data, prim["attributes"]["POSITION"])
            targets = prim["targets"]
            closed = read_accessor(doc, data, targets[names.index(blink)]["POSITION"])
            lid = np.linalg.norm(closed, axis=1) > 0.0001
            ray = (xyz + closed)[lid] - centre
            ray /= np.linalg.norm(ray, axis=1, keepdims=True)
            normals.append(ray)
            radial.append(np.column_stack([
                (read_accessor(doc, data, t["POSITION"])[lid] * ray).sum(axis=1)
                for t in targets[:12]
            ]))
        shifts, _, rank, _ = np.linalg.lstsq(np.vstack(normals), np.vstack(radial), rcond=None)
        if rank != 3 or not np.isfinite(shifts).all() or np.linalg.norm(shifts, axis=0).sum() > 0.006:
            raise ValueError(f"unstable eyelid fit for {label}")
        result[label] = (head @ shifts).T.round(8).tolist()
    return result


def write_character_manifest(assets_dir: Path) -> dict[str, Any]:
    """Generate canonical `assets/kits/characters/character_manifest.json` from baked assets."""
    assets_dir = assets_dir.resolve()
    char_dir = assets_dir / "kits" / "characters"
    tex_dir = char_dir / "textures"

    lod0_path = char_dir / "cc0_human_v3_sculpt_lod0.glb"
    lod1_path = char_dir / "cc0_human_v3_sculpt_lod1.glb"
    lod2_path = char_dir / "cc0_human_v3_sculpt_lod2.glb"
    w_lod0_path = char_dir / "modular_wardrobe_v3_sculpt.glb"
    w_lod1_path = char_dir / "modular_wardrobe_v3_lod1.glb"
    vat_manifest_path = char_dir / "vat_manifest.json"
    tote_path = assets_dir / "kits" / "models" / "prop_woven_market_tote.glb"

    d0_doc, d0_data = parse_glb(lod0_path)
    d1_doc, _ = parse_glb(lod1_path)
    lod0_to_lod1_map = compute_lod0_to_lod1_joint_map(d0_doc, d1_doc)

    s_lod0 = _glb_summary(lod0_path)
    s_lod1 = _glb_summary(lod1_path)
    s_lod2 = _glb_summary(lod2_path)
    s_wlod0 = _glb_summary(w_lod0_path)
    s_wlod1 = _glb_summary(w_lod1_path)

    vat_doc = json.loads(vat_manifest_path.read_text(encoding="utf-8"))
    vat_mesh_file = vat_doc["mesh_file"]
    vat_mesh_path = char_dir / vat_mesh_file
    vat_pos_file = vat_doc["vat_pos_file"]
    vat_nrm_file = vat_doc["vat_nrm_file"]
    vat_bb_file = vat_doc["billboard_file"]

    slots = []
    for idx, mname in enumerate(s_wlod0["mesh_names"]):
        if mname.startswith("garment_"):
            cat = "garment"
        elif mname.startswith("hair_"):
            cat = "hair"
        elif mname.startswith("shoe_"):
            cat = "shoe"
        else:
            cat = "other"
        slots.append(
            {
                "index": idx,
                "name": mname,
                "category": cat,
                "ogc_cloth": idx in OGC_CLOTH_SLOTS,
                **({"coiled": True} if coiled_style(mname) else {}),
            }
        )

    textures_entry: dict[str, Any] = {}
    for spec in CHARACTER_TEXTURE_SPECS:
        stem = spec["stem"]
        diff_p = tex_dir / f"{stem}-Diffuse.ktx2"
        arm_p = tex_dir / f"{stem}-arm.ktx2"
        nrm_p = tex_dir / f"{stem}-nor_gl.ktx2"
        textures_entry[stem] = {
            "resolution": int(spec["resolution"]),
            "alpha_cutout": bool(spec["alpha_cutout"]),
            "diffuse": {
                "asset_path": f"kits/characters/textures/{stem}-Diffuse.ktx2",
                "file": f"textures/{stem}-Diffuse.ktx2",
                "sha256": _sha256_file(diff_p),
            },
            "arm": {
                "asset_path": f"kits/characters/textures/{stem}-arm.ktx2",
                "file": f"textures/{stem}-arm.ktx2",
                "sha256": _sha256_file(arm_p),
            },
            "normal": {
                "asset_path": f"kits/characters/textures/{stem}-nor_gl.ktx2",
                "file": f"textures/{stem}-nor_gl.ktx2",
                "sha256": _sha256_file(nrm_p),
            },
        }
    textures_entry["char_eye"]["iris_regions_uv"] = IRIS_REGIONS_UV

    centres = eye_centres(d0_doc, d0_data)
    manifest: dict[str, Any] = {
        "schema_version": 1,
        "vram_budget_mib": 58.0,
        "asset_root": "kits/characters",
        "skeletons": {
            "cc0_human_72": {
                "name": "CC0Human72",
                "joint_count": len(s_lod0["joints"]),
                "joints": s_lod0["joints"],
            },
            "cc0_human_38": {
                "name": "CC0Human38",
                "joint_count": len(s_lod1["joints"]),
                "joints": s_lod1["joints"],
                "lod0_to_lod1_map": lod0_to_lod1_map,
            },
            "vat_19": {
                "name": "CC0HumanVAT19",
                "joint_count": len(vat_doc["joint_names"]),
                "joints": vat_doc["joint_names"],
            },
        },
        "bodies": {
            "lod0": {
                "asset_path": "kits/characters/cc0_human_v3_sculpt_lod0.glb",
                "file": "cc0_human_v3_sculpt_lod0.glb",
                "skeleton": "cc0_human_72",
                "eye_pivots_m": centres,
                "eye_socket_deltas_m": eye_socket_deltas(d0_doc, d0_data, centres),
                "joint_count": s_lod0["joint_count"],
                "mesh_count": s_lod0["mesh_count"],
                "morph_count": s_lod0["morph_count"],
                "animation_count": s_lod0["animation_count"],
                "vertex_count": s_lod0["vertex_count"],
                "triangle_count": s_lod0["triangle_count"],
                "max_triangles": 30000,
                "height_m": s_lod0["height_m"],
                "sha256": s_lod0["sha256"],
            },
            "lod1": {
                "asset_path": "kits/characters/cc0_human_v3_sculpt_lod1.glb",
                "file": "cc0_human_v3_sculpt_lod1.glb",
                "skeleton": "cc0_human_38",
                "joint_count": s_lod1["joint_count"],
                "mesh_count": s_lod1["mesh_count"],
                "morph_count": s_lod1["morph_count"],
                "animation_count": s_lod1["animation_count"],
                "vertex_count": s_lod1["vertex_count"],
                "triangle_count": s_lod1["triangle_count"],
                "max_triangles": 12000,
                "height_m": s_lod1["height_m"],
                "sha256": s_lod1["sha256"],
            },
            "lod2": {
                "asset_path": "kits/characters/cc0_human_v3_sculpt_lod2.glb",
                "file": "cc0_human_v3_sculpt_lod2.glb",
                "skeleton": "cc0_human_38",
                "joint_count": s_lod2["joint_count"],
                "mesh_count": s_lod2["mesh_count"],
                "morph_count": s_lod2["morph_count"],
                "animation_count": s_lod2["animation_count"],
                "vertex_count": s_lod2["vertex_count"],
                "triangle_count": s_lod2["triangle_count"],
                "max_triangles": 4000,
                "height_m": s_lod2["height_m"],
                "sha256": s_lod2["sha256"],
            },
        },
        "wardrobe": {
            "slot_count": len(slots),
            "color0_convention": "pin_weight_r1_pinned",
            "ogc_cloth_slots": list(OGC_CLOTH_SLOTS),
            "lod0": {
                "asset_path": "kits/characters/modular_wardrobe_v3_sculpt.glb",
                "file": "modular_wardrobe_v3_sculpt.glb",
                "skeleton": "cc0_human_72",
                "joint_count": s_wlod0["joint_count"],
                "mesh_count": s_wlod0["mesh_count"],
                "vertex_count": s_wlod0["vertex_count"],
                "triangle_count": s_wlod0["triangle_count"],
                "max_triangles": 95000,
                "sha256": s_wlod0["sha256"],
            },
            "lod1": {
                "asset_path": "kits/characters/modular_wardrobe_v3_lod1.glb",
                "file": "modular_wardrobe_v3_lod1.glb",
                "skeleton": "cc0_human_38",
                "joint_count": s_wlod1["joint_count"],
                "mesh_count": s_wlod1["mesh_count"],
                "vertex_count": s_wlod1["vertex_count"],
                "triangle_count": s_wlod1["triangle_count"],
                "max_triangles": 36000,
                "sha256": s_wlod1["sha256"],
            },
            "slots": slots,
        },
        "textures": textures_entry,
        "vat": {
            "manifest_asset_path": "kits/characters/vat_manifest.json",
            "manifest_file": "vat_manifest.json",
            "manifest_sha256": _sha256_file(vat_manifest_path),
            "mesh_asset_path": f"kits/characters/{vat_mesh_file}",
            "mesh_file": vat_mesh_file,
            "mesh_sha256": _sha256_file(vat_mesh_path),
            "joint_count": len(vat_doc["joint_names"]),
            "clip_count": len(vat_doc["clips"]),
            "pos_asset_path": f"kits/characters/{vat_pos_file}",
            "pos_file": vat_pos_file,
            "pos_sha256": _sha256_file(char_dir / vat_pos_file),
            "nrm_asset_path": f"kits/characters/{vat_nrm_file}",
            "nrm_file": vat_nrm_file,
            "nrm_sha256": _sha256_file(char_dir / vat_nrm_file),
            "billboard_asset_path": f"kits/characters/{vat_bb_file}",
            "billboard_file": vat_bb_file,
            "billboard_sha256": _sha256_file(char_dir / vat_bb_file),
        },
        "props": {
            "woven_market_tote": {
                "asset_path": "kits/models/prop_woven_market_tote.glb",
                "repo_path": "assets/kits/models/prop_woven_market_tote.glb",
                "socket_joint": "R_Hand",
                "sha256": _sha256_file(tote_path),
            }
        },
        "retired_dead_glbs": list(RETIRED_CHARACTER_GLBS),
    }

    manifest_path = char_dir / "character_manifest.json"
    contents = json.dumps(manifest, indent=2) + "\n"
    if not manifest_path.exists() or manifest_path.read_text(encoding="utf-8") != contents:
        manifest_path.write_text(contents, encoding="utf-8")
    return manifest


def refit_wardrobe(path: Path, lod: int, *, hair_only=False) -> dict[str, int | float]:
    """Fit after decimation, keeping every joint and material slot in place."""
    doc, data = parse_glb(path)
    if len(doc["accessors"]) != len(doc["bufferViews"]) or any(
        a["bufferView"] != i for i, a in enumerate(doc["accessors"])
    ):
        raise ValueError(f"Expected the v3 packed wardrobe layout in {path}")
    changes = {}
    body, blob = parse_glb(path.with_name(f"cc0_human_v3_sculpt_lod{lod}.glb"))
    head = body["meshes"][0]["primitives"][0]
    skin = read_accessor(body, blob, head["attributes"]["POSITION"])
    faces = read_accessor(body, blob, head["indices"])
    templates = {rounded: hair_base(lod, skin, faces, rounded=rounded) for rounded in (True, False)}
    head_tris = skin[faces.reshape(-1, 3)]
    head_tris = head_tris[head_tris[:, :, 1].max(axis=1) > 1.575].astype(float)
    new_shapes = []
    if lod == 0:
        names = body["meshes"][0]["extras"]["targetNames"]
        controls = np.stack([
            read_accessor(body, blob, head["targets"][names.index(n)]["POSITION"])
            for n in SCALP_SHAPES
        ])
        shells = {k: scalp_shapes(shape, skin, faces, controls) for k, shape in templates.items()}
    arms = forearms(doc, read_accessor(doc, data, doc["skins"][0]["inverseBindMatrices"]))
    membership = arm_membership(doc)
    for mesh in doc["meshes"]:
        if not hair_only and mesh["name"].startswith("garment_"):
            for prim in mesh["primitives"]:
                attrs = prim["attributes"]
                fields = {k: read_accessor(doc, data, i) for k, i in attrs.items()}
                for elbow, wrist in arms:
                    fit_sleeve(fields, elbow, wrist)
                idx = prim["indices"]
                triangles = read_accessor(doc, data, idx)
                fields, triangles = stitch_panels(fields, triangles)
                fitted, faces = refine_shoulders(fields, triangles, membership)
                changes.update({attrs[k]: array for k, array in fitted.items()})
                changes[idx] = faces
        if not mesh["name"].startswith("hair_"):
            continue
        for prim in mesh["primitives"]:
            fields = {k: read_accessor(doc, data, i) for k, i in prim["attributes"].items()}
            idx = prim["indices"]
            style = mesh["name"]
            rounded = coiled_style(style)
            template = templates[rounded]
            fitted, faces = fit_hair(fields, read_accessor(doc, data, idx), template, style, lod, head_tris)
            if lod == 0:
                shapes = hair_shapes(fitted["POSITION"], template, shells[rounded])
                # A refit reuses the existing target accessors. A full
                # rebuild creates them after the base GLB is packed.
                if "targets" in prim:
                    if mesh.get("extras", {}).get("targetNames") != list(SCALP_SHAPES):
                        raise ValueError(f"Unrecognized hair shapes on {style}")
                    for target, delta in zip(prim["targets"], shapes, strict=True):
                        changes[target["POSITION"]] = delta
                else:
                    first = len(doc["accessors"]) + len(new_shapes)
                    mesh.setdefault("extras", {})["targetNames"] = list(SCALP_SHAPES)
                    prim["targets"] = [{"POSITION": first + j} for j in range(len(shapes))]
                    new_shapes.extend(shapes)
            for name, arr in fitted.items():
                changes[prim["attributes"][name]] = arr
            changes[idx] = faces

    # Each accessor owns its buffer view. Preserve the order so references
    # from skeletons, material slots and every unaffected mesh stay valid.
    views, accessors, blob = [], [], bytearray()
    for i, a in enumerate(doc["accessors"]):
        array = changes[i] if i in changes else read_accessor(doc, data, i)
        pack_accessor(
            views, accessors, blob, array, a["type"], a["componentType"],
            normalized=a.get("normalized", False),
            target=doc["bufferViews"][i].get("target"), minmax="min" in a,
        )
    for delta in new_shapes:
        pack_accessor(views, accessors, blob, delta, "VEC3", 5126, target=34962, minmax=True)
    doc["bufferViews"], doc["accessors"] = views, accessors
    if blob != data:
        with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
            staged = Path(tmp) / path.name
            write_glb(staged, doc, bytes(blob))
            staged.replace(path)
    prims = [p for m in doc["meshes"] for p in m["primitives"]]
    vertices = sum(accessors[p["attributes"]["POSITION"]]["count"] for p in prims)
    triangles = sum(accessors[p["indices"]]["count"] // 3 for p in prims)
    return {
        "vertices": vertices, "triangles": triangles, "bytes": path.stat().st_size,
        "verts_per_tri": round(vertices / max(1, triangles), 3),
    }


def _check_kit(assets, candidate):
    from check_fixture_catalog import check_char_vram

    report = check_char_vram(assets, candidate=candidate)
    if not report["passed"]:
        raise RuntimeError(f"Character kit rejected: {report['errors'][:5]}")
    return report


def bake_characters_v3(
    assets_dir: Path,
    *,
    rebake_textures: bool = False,
    complete_kit: bool = False,
    rebake_wardrobe_lod1: bool = True,
    rebake_vat: bool = False,
    fast: bool = True,
) -> dict[str, Any]:
    """Run deterministic v3 character pipeline stages and regenerate `character_manifest.json`."""
    assets_dir = assets_dir.resolve()
    # The compiler fills missing channels and always expects a playable
    # kit. The standalone baker can also bootstrap a rig before VAT exists.
    with character_stage(assets_dir) as candidate:
        char_dir = candidate / "kits" / "characters"
        lod0 = char_dir / "cc0_human_v3_sculpt_lod0.glb"
        lod1 = char_dir / "cc0_human_v3_sculpt_lod1.glb"
        lod2 = char_dir / "cc0_human_v3_sculpt_lod2.glb"
        w_lod0 = char_dir / "modular_wardrobe_v3_sculpt.glb"
        w_lod1 = char_dir / "modular_wardrobe_v3_lod1.glb"

        res: dict[str, Any] = {}
        res["lod1_body"] = fix_body_lod_ibm_parity(lod0, lod1)
        res["lod2_body"] = fix_body_lod_ibm_parity(lod0, lod2)
        bake_hands(char_dir)
        res["wardrobe_lod0"] = bake_wardrobe_lod0(lod0, w_lod0)
        if rebake_wardrobe_lod1 or not w_lod1.is_file():
            res["wardrobe_lod1"] = bake_wardrobe_lod1(lod0, lod1, w_lod0, w_lod1)
        res.setdefault("wardrobe_lod1", {}).update(refit_wardrobe(w_lod1, 1))
        res["wardrobe_lod0"].update(refit_wardrobe(w_lod0, 0))
        if rebake_textures or complete_kit:
            maps = bake_character_textures_v3(char_dir / "textures", fast=fast, overwrite_existing=rebake_textures)
            res["textures"] = len(maps)
            res["hair_alpha_cutout"] = verify_hair_alpha_coverage(maps["hair_strands-Diffuse"])
        if rebake_vat:
            from bake_vat import bake_vat_assets

            res["vat"] = bake_vat_assets(char_dir, encode_billboard_bc7=True, source_lod2=lod2)
        if (char_dir / "vat_manifest.json").is_file() or complete_kit:
            res["manifest"] = write_character_manifest(candidate)
            res["vram"] = _check_kit(assets_dir, candidate)
    return res


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--assets", type=Path, default=REPO_ROOT / "assets")
    parser.add_argument("--rebake-textures", action="store_true", help="Re-generate all 5 v3 character KTX2 PBR triplets")
    parser.add_argument("--skip-wardrobe-lod1", action="store_true", help="Skip Blender decimation of modular_wardrobe_v3_lod1.glb if it exists")
    parser.add_argument("--rebake-vat", action="store_true", help="Also run v3-sculpt-derived bake_vat.py")
    partial = parser.add_mutually_exclusive_group()
    partial.add_argument("--manifest-only", action="store_true", help="Only regenerate character_manifest.json")
    partial.add_argument("--hair-only", action="store_true", help="Refit existing v3 hair bases and update the manifest")
    partial.add_argument("--hands-only", action="store_true", help="Refit hand pigment on all body resolutions")
    partial.add_argument("--refit-only", action="store_true", help="Fit hair, shoulders and sleeves on existing wardrobe exports")
    partial.add_argument("--texture-only", choices=[spec["stem"] for spec in CHARACTER_TEXTURE_SPECS],
                         help="Repaint one material without refitting garments or replacing other painted maps")
    parser.add_argument("--high-quality", action="store_true", help="Use slower BC7 basic profile instead of fast")
    args = parser.parse_args()

    assets = args.assets.resolve()
    if args.manifest_only or args.hair_only or args.refit_only or args.texture_only or args.hands_only:
        with character_stage(assets) as candidate:
            if args.hands_only:
                bake_hands(candidate / "kits" / "characters")
            elif args.texture_only:
                bake_character_textures_v3(
                    candidate / "kits" / "characters" / "textures",
                    fast=not args.high_quality, only=args.texture_only,
                )
            elif not args.manifest_only:
                for lod, tag in enumerate(("sculpt", "lod1")):
                    path = candidate / "kits" / "characters" / f"modular_wardrobe_v3_{tag}.glb"
                    print(path.name, refit_wardrobe(path, lod, hair_only=args.hair_only))
            m = write_character_manifest(candidate)
            _check_kit(assets, candidate)
        print(f"[bake_characters_v3] character kit ready (slots={m['wardrobe']['slot_count']}, vat={m['vat']['mesh_file']})")
        return 0

    res = bake_characters_v3(
        assets,
        rebake_textures=args.rebake_textures,
        rebake_wardrobe_lod1=not args.skip_wardrobe_lod1,
        rebake_vat=args.rebake_vat,
        fast=not args.high_quality,
    )
    print(
        f"[bake_characters_v3] lod1_ibm_diff={res['lod1_body']['max_ibm_diff']:.2e} "
        f"lod2_ibm_diff={res['lod2_body']['max_ibm_diff']:.2e} "
        f"w_lod0={res['wardrobe_lod0']['triangles']}t "
        + (f"w_lod1={res['wardrobe_lod1']['triangles']}t ({res['wardrobe_lod1']['bytes']/1024/1024:.2f} MiB)" if "wardrobe_lod1" in res else "")
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
