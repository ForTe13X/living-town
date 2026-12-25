"""v3-sculpt-derived 19-joint humanoid VAT baker and GLB/KTX2 exporter.

Pure Python (numpy + struct + json + ktx2_io) — zero Blender CLI dependency.
Derives the dressed crowd VAT mesh directly from `cc0_human_v3_sculpt_lod2.glb`
(1.72 m v3 proportions, relaxed standing bind pose, deterministic QEM decimation
to ~700 tris, 19 joints including R_Foot, 4-region COLOR_0 palette weights,
TEXCOORD_1.x = (vx + 0.5) / N, unit MikkTSpace TANGENT, full PBR material).

Outputs under assets/kits/characters/:
  - cc0_human_v3_vat.glb   (~700 tris, 19-joint skinned mesh derived from v3 sculpt LOD2)
  - vat_pos.ktx2           (VK_FORMAT_R16G16B16A16_SFLOAT, Zstd, single mip 0 lookup table)
  - vat_nrm.ktx2           (VK_FORMAT_R8G8B8A8_SNORM octahedral normal + blend weight, Zstd, mip 0)
  - billboard_impostor.ktx2(BC7_SRGB 8-angle sRGB-calibrated impostor atlas, Zstd, full mip chain)
  - vat_manifest.json      (frozen bake_vat.py <-> crowd.rs schema)
"""

from __future__ import annotations

import argparse
import heapq
import json
import math
from pathlib import Path
import struct
import sys

import numpy as np

ART_PIPELINE_DIR = Path(__file__).resolve().parent
REPO_ROOT = ART_PIPELINE_DIR.parents[1]
if str(ART_PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(ART_PIPELINE_DIR))

from ktx2_io import (
    Ktx2Image,
    SUPERCOMPRESSION_ZSTD,
    batch_encode_raw_mips,
    write_ktx2_image,
)

VK_FORMAT_R8G8B8A8_SNORM = 38
VK_FORMAT_R16G16B16A16_SFLOAT = 97

VAT_MESH_FILENAME = "cc0_human_v3_vat.glb"
DEFAULT_SOURCE_LOD2 = REPO_ROOT / "assets" / "kits" / "characters" / "cc0_human_v3_sculpt_lod2.glb"

# Frozen 19-joint bind hierarchy (indices 0..18, including proper R_Foot at 18).
# Right-handed glTF coordinates matching CC0 v3 sculpt: +Y up, +Z forward, +X character left.
JOINT_NAMES: list[str] = [
    "Hips",        # 0
    "Spine",       # 1
    "Chest",       # 2
    "Neck",        # 3
    "Head",        # 4
    "L_Shoulder",  # 5
    "L_UpperArm",  # 6
    "L_Forearm",   # 7
    "L_Hand",      # 8
    "R_Shoulder",  # 9
    "R_UpperArm",  # 10
    "R_Forearm",   # 11
    "R_Hand",      # 12
    "L_Thigh",     # 13
    "L_Shin",      # 14
    "L_Foot",      # 15
    "R_Thigh",     # 16
    "R_Shin",      # 17
    "R_Foot",      # 18
]

JOINT_PARENTS: list[int] = [
    -1,  # 0: Hips
    0,   # 1: Spine
    1,   # 2: Chest
    2,   # 3: Neck
    3,   # 4: Head
    2,   # 5: L_Shoulder
    5,   # 6: L_UpperArm
    6,   # 7: L_Forearm
    7,   # 8: L_Hand
    2,   # 9: R_Shoulder
    9,   # 10: R_UpperArm
    10,  # 11: R_Forearm
    11,  # 12: R_Hand
    0,   # 13: L_Thigh
    13,  # 14: L_Shin
    14,  # 15: L_Foot
    0,   # 16: R_Thigh
    16,  # 17: R_Shin
    17,  # 18: R_Foot
]

JOINT_INDEX: dict[str, int] = {name: idx for idx, name in enumerate(JOINT_NAMES)}

# Fallback v3-proportioned bind-pose world joint positions (metres, +Y up, +Z forward, +X left).
# Overridden from actual relaxed v3 sculpt LOD2 joint positions when LOD2 source GLB is present.
BIND_POSITIONS: np.ndarray = np.array(
    [
        [0.0000, 0.9072, 0.0000],  # 0: Hips
        [0.0000, 0.9896, -0.0398], # 1: Spine
        [0.0000, 1.2845, -0.0328], # 2: Chest
        [0.0000, 1.4648, -0.0084], # 3: Neck
        [0.0000, 1.5710, 0.0304],  # 4: Head
        [0.0235, 1.3914, 0.0087],  # 5: L_Shoulder
        [0.1756, 1.3684, 0.0062],  # 6: L_UpperArm
        [0.2130, 1.1216, 0.0062],  # 7: L_Forearm
        [0.2490, 0.8820, 0.0242],  # 8: L_Hand
        [-0.0235, 1.3914, 0.0087], # 9: R_Shoulder
        [-0.1756, 1.3684, 0.0062], # 10: R_UpperArm
        [-0.2130, 1.1216, 0.0062], # 11: R_Forearm
        [-0.2490, 0.8820, 0.0242], # 12: R_Hand
        [0.1048, 0.8988, -0.0086], # 13: L_Thigh
        [0.1209, 0.4893, 0.0248],  # 14: L_Shin
        [0.1318, 0.0718, 0.0097],  # 15: L_Foot
        [-0.1048, 0.8988, -0.0086],# 16: R_Thigh
        [-0.1209, 0.4893, 0.0248], # 17: R_Shin
        [-0.1318, 0.0718, 0.0097], # 18: R_Foot
    ],
    dtype=np.float32,
)

# Map CC0Human38 bone names -> 19 VAT joint index
CC0_38_TO_VAT19: dict[str, int] = {
    "Hips": 0,
    "Spine": 1,
    "Chest": 2,
    "Neck": 3,
    "Head": 4,
    "Jaw": 4,
    "L_Shoulder": 5,
    "L_UpperArm": 6,
    "L_Forearm": 7,
    "L_Hand": 8,
    "L_Index1": 8,
    "L_Index2": 8,
    "L_Middle1": 8,
    "L_Pinky1": 8,
    "L_Ring1": 8,
    "L_Thumb1": 8,
    "L_Thumb2": 8,
    "R_Shoulder": 9,
    "R_UpperArm": 10,
    "R_Forearm": 11,
    "R_Hand": 12,
    "R_Index1": 12,
    "R_Index2": 12,
    "R_Middle1": 12,
    "R_Pinky1": 12,
    "R_Ring1": 12,
    "R_Thumb1": 12,
    "R_Thumb2": 12,
    "L_Thigh": 13,
    "L_Shin": 14,
    "L_Foot": 15,
    "L_Heel": 15,
    "L_ToeBase": 15,
    "R_Thigh": 16,
    "R_Shin": 17,
    "R_Foot": 18,
    "R_Heel": 18,
    "R_ToeBase": 18,
}

# Frozen ordered 16-clip enum (0..15).
CLIPS_SPEC: list[dict] = [
    {"id": 0, "name": "Idle", "frame_count": 32, "fps": 24.0, "looping": True},
    {"id": 1, "name": "Walk", "frame_count": 32, "fps": 30.0, "looping": True},
    {"id": 2, "name": "Run", "frame_count": 24, "fps": 36.0, "looping": True},
    {"id": 3, "name": "Sit", "frame_count": 24, "fps": 24.0, "looping": False},
    {"id": 4, "name": "Work", "frame_count": 32, "fps": 30.0, "looping": True},
    {"id": 5, "name": "Carry", "frame_count": 32, "fps": 30.0, "looping": True},
    {"id": 6, "name": "Talk", "frame_count": 32, "fps": 24.0, "looping": True},
    {"id": 7, "name": "Wave", "frame_count": 28, "fps": 24.0, "looping": False},
    {"id": 8, "name": "Eat", "frame_count": 32, "fps": 24.0, "looping": True},
    {"id": 9, "name": "Sleep", "frame_count": 24, "fps": 16.0, "looping": True},
    {"id": 10, "name": "Limp", "frame_count": 32, "fps": 24.0, "looping": True},
    {"id": 11, "name": "Sport", "frame_count": 32, "fps": 30.0, "looping": True},
    {"id": 12, "name": "Sing", "frame_count": 32, "fps": 24.0, "looping": True},
    {"id": 13, "name": "Read", "frame_count": 32, "fps": 24.0, "looping": True},
    {"id": 14, "name": "Handheld", "frame_count": 32, "fps": 24.0, "looping": True},
    {"id": 15, "name": "Dance", "frame_count": 36, "fps": 30.0, "looping": True},
]

_COMP_DTYPE = {
    5120: np.int8,
    5121: np.uint8,
    5122: np.int16,
    5123: np.uint16,
    5125: np.uint32,
    5126: np.float32,
}
_TYPE_NCOMP = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT2": 4, "MAT3": 9, "MAT4": 16}


def _smoothstep(edge0: float, edge1: float, x: float) -> float:
    if edge1 <= edge0:
        return 1.0 if x >= edge1 else 0.0
    t = max(0.0, min(1.0, (x - edge0) / (edge1 - edge0)))
    return t * t * (3.0 - 2.0 * t)


def _euler_xyz_to_mat3(rx: float, ry: float, rz: float) -> np.ndarray:
    cx, sx = math.cos(rx), math.sin(rx)
    cy, sy = math.cos(ry), math.sin(ry)
    cz, sz = math.cos(rz), math.sin(rz)
    mx = np.array([[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]], dtype=np.float32)
    my = np.array([[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]], dtype=np.float32)
    mz = np.array([[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]], dtype=np.float32)
    return (my @ mx @ mz).astype(np.float32)


def _read_glb(path: Path) -> tuple[dict, bytes]:
    raw = path.read_bytes()
    jlen = struct.unpack_from("<I", raw, 12)[0]
    doc = json.loads(raw[20 : 20 + jlen].decode("utf-8"))
    bstart = 20 + jlen
    blen = struct.unpack_from("<I", raw, bstart)[0]
    return doc, raw[bstart + 8 : bstart + 8 + blen]


def _read_acc(doc: dict, bd: bytes, acc_idx: int) -> np.ndarray:
    acc = doc["accessors"][acc_idx]
    bv = doc["bufferViews"][acc["bufferView"]]
    dt = _COMP_DTYPE[acc["componentType"]]
    nc = _TYPE_NCOMP[acc["type"]]
    cnt = int(acc["count"])
    off = int(bv.get("byteOffset", 0)) + int(acc.get("byteOffset", 0))
    arr = np.frombuffer(bd, dtype=dt, count=cnt * nc, offset=off)
    return arr.reshape((cnt, nc)).copy() if nc > 1 else arr.reshape((cnt,)).copy()


def _compute_vertex_normals(positions: np.ndarray, triangles: np.ndarray) -> np.ndarray:
    normals = np.zeros_like(positions, dtype=np.float32)
    a = positions[triangles[:, 0]]
    b = positions[triangles[:, 1]]
    c = positions[triangles[:, 2]]
    fn = np.cross(b - a, c - a)
    np.add.at(normals, triangles[:, 0], fn)
    np.add.at(normals, triangles[:, 1], fn)
    np.add.at(normals, triangles[:, 2], fn)
    lengths = np.maximum(np.linalg.norm(normals, axis=1, keepdims=True), 1e-8)
    return (normals / lengths).astype(np.float32)


def _compute_unit_tangents(
    pos: np.ndarray, nrm: np.ndarray, uv: np.ndarray, triangles: np.ndarray
) -> np.ndarray:
    n_verts = pos.shape[0]
    p0 = pos[triangles[:, 0]].astype(np.float64)
    p1 = pos[triangles[:, 1]].astype(np.float64)
    p2 = pos[triangles[:, 2]].astype(np.float64)
    uv0 = uv[triangles[:, 0]].astype(np.float64)
    uv1 = uv[triangles[:, 1]].astype(np.float64)
    uv2 = uv[triangles[:, 2]].astype(np.float64)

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
        np.add.at(tan1, triangles[:, k], sdir)
        np.add.at(tan2, triangles[:, k], tdir)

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


def _fix_degenerate_uv0(pos: np.ndarray, uv0: np.ndarray, tris: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    p0 = pos[tris[:, 0]].astype(np.float64)
    p1 = pos[tris[:, 1]].astype(np.float64)
    p2 = pos[tris[:, 2]].astype(np.float64)
    area3d = 0.5 * np.linalg.norm(np.cross(p1 - p0, p2 - p0), axis=1)
    keep = (tris[:, 0] != tris[:, 1]) & (tris[:, 1] != tris[:, 2]) & (tris[:, 2] != tris[:, 0]) & (area3d > 1e-10)
    tris = tris[keep].copy()

    uv = uv0.astype(np.float32).copy()
    for _ in range(5):
        u0 = uv[tris[:, 0]].astype(np.float64)
        u1 = uv[tris[:, 1]].astype(np.float64)
        u2 = uv[tris[:, 2]].astype(np.float64)
        uv_area = 0.5 * np.abs((u1[:, 0] - u0[:, 0]) * (u2[:, 1] - u0[:, 1]) - (u1[:, 1] - u0[:, 1]) * (u2[:, 0] - u0[:, 0]))
        bad = np.nonzero(uv_area < 1e-9)[0]
        if bad.size == 0:
            break
        for ti in bad:
            i0, i1, i2 = int(tris[ti, 0]), int(tris[ti, 1]), int(tris[ti, 2])
            d1 = uv[i1] - uv[i0]
            if float(np.linalg.norm(d1)) < 2e-4:
                uv[i1, 0] = min(0.999, float(uv[i0, 0]) + 5e-4)
                d1 = uv[i1] - uv[i0]
            perp = np.array([-d1[1], d1[0]], dtype=np.float32)
            plen = float(np.linalg.norm(perp))
            perp = np.array([0.0, 1.0], dtype=np.float32) if plen < 1e-6 else (perp / plen)
            uv[i2] = np.clip(uv[i2] + perp * 5e-4, 0.001, 0.999)
    return uv, tris


def _qem_decimate_skinned_mesh(
    pos: np.ndarray,
    uv0: np.ndarray,
    colors: np.ndarray,
    dense_weights: np.ndarray,
    tris: np.ndarray,
    target_tris: int = 720,
) -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    """Deterministic Garland-Heckbert QEM edge collapse preserving silhouette, UVs, and skinning."""
    n_verts = int(pos.shape[0])
    v_pos = pos.astype(np.float64).copy()
    v_uv = uv0.astype(np.float64).copy()
    v_col = colors.astype(np.float64).copy()
    v_w = dense_weights.astype(np.float64).copy()
    v_alive = [True] * n_verts
    v_ver = [0] * n_verts

    # Pre-weld duplicate seam vertices in QEM error computation via position hash
    tri_list = [[int(a), int(b), int(c)] for a, b, c in tris]
    tri_alive = [True] * len(tri_list)
    v_tris: list[set[int]] = [set() for _ in range(n_verts)]
    for ti, (a, b, c) in enumerate(tri_list):
        if a == b or b == c or c == a:
            tri_alive[ti] = False
            continue
        v_tris[a].add(ti)
        v_tris[b].add(ti)
        v_tris[c].add(ti)

    # Compute initial quadric Q (4x4 symmetric) per vertex from incident triangle planes
    Q = np.zeros((n_verts, 4, 4), dtype=np.float64)
    p0 = v_pos[tris[:, 0]]
    p1 = v_pos[tris[:, 1]]
    p2 = v_pos[tris[:, 2]]
    fn = np.cross(p1 - p0, p2 - p0)
    fn_len = np.linalg.norm(fn, axis=1, keepdims=True)
    valid_f = fn_len[:, 0] > 1e-12
    fn_u = np.where(valid_f[:, None], fn / np.where(valid_f[:, None], fn_len, 1.0), 0.0)
    d = -np.sum(fn_u * p0, axis=1)
    planes = np.concatenate((fn_u, d[:, None]), axis=1)  # (T, 4)
    # Weight plane quadric by triangle area so larger silhouette planes anchor strongly
    areas = 0.5 * fn_len[:, 0]
    for ti, (a, b, c) in enumerate(tri_list):
        if not tri_alive[ti] or not valid_f[ti]:
            continue
        pl = planes[ti]
        kp = np.outer(pl, pl) * max(float(areas[ti]), 1e-6)
        Q[a] += kp
        Q[b] += kp
        Q[c] += kp

    # Add light boundary edge penalty so open UV seam boundaries collapse cleanly without tearing
    edge_count: dict[tuple[int, int], int] = {}
    for ti, (a, b, c) in enumerate(tri_list):
        if not tri_alive[ti]:
            continue
        for u, v in ((a, b), (b, c), (c, a)):
            e = (u, v) if u < v else (v, u)
            edge_count[e] = edge_count.get(e, 0) + 1

    boundary_verts: set[int] = set()
    for (u, v), cnt in edge_count.items():
        if cnt == 1:
            boundary_verts.add(u)
            boundary_verts.add(v)

    def edge_cost(u: int, v: int) -> tuple[float, np.ndarray, float]:
        qsum = Q[u] + Q[v]
        pu = v_pos[u]
        pv = v_pos[v]
        pm = 0.5 * (pu + pv)
        # Evaluate midpoint & endpoints (more stable than inverting near-singular 3x3 on thin limbs)
        cands = (
            (pm, 0.5),
            (pu, 0.0),
            (pv, 1.0),
        )
        best_c = math.inf
        best_p = pm
        best_t = 0.5
        for cp, ct in cands:
            vh = np.array([cp[0], cp[1], cp[2], 1.0], dtype=np.float64)
            val = float(vh @ qsum @ vh)
            if val < best_c:
                best_c = val
                best_p = cp
                best_t = ct
        # Regularize by squared edge length (encourages even triangle sizing) and UV/region discontinuity
        elen2 = float(np.sum((pu - pv) ** 2))
        col_diff = float(np.sum((v_col[u] - v_col[v]) ** 2))
        bnd_pen = 4.0 if (u in boundary_verts) != (v in boundary_verts) else (1.8 if (u in boundary_verts and v in boundary_verts) else 1.0)
        # Mildly protect head/hands/feet proportions
        y_mid = float(best_p[1])
        detail_scale = 1.6 if (y_mid > 1.44 or y_mid < 0.14) else 1.0
        cost = (max(best_c, 0.0) + 2e-5 * elen2 + 4e-6 * col_diff) * bnd_pen * detail_scale
        return cost, best_p, best_t

    heap: list[tuple[float, int, int, int, int, float]] = []
    for u, v in edge_count:
        c, _, t = edge_cost(u, v)
        heapq.heappush(heap, (c, u, v, 0, 0, t))

    live_tris = sum(1 for ok in tri_alive if ok)

    while live_tris > target_tris and heap:
        _, u, v, vu, vv, t = heapq.heappop(heap)
        if not (v_alive[u] and v_alive[v]) or v_ver[u] != vu or v_ver[v] != vv:
            continue

        # Reject collapses that flip surviving triangle normals
        new_p = (1.0 - t) * v_pos[u] + t * v_pos[v]
        flip = False
        affected = v_tris[u] | v_tris[v]
        for ti in affected:
            if not tri_alive[ti]:
                continue
            a, b, c = tri_list[ti]
            if (u in (a, b, c)) and (v in (a, b, c)):
                continue
            old_n = np.cross(v_pos[b] - v_pos[a], v_pos[c] - v_pos[a])
            pa = new_p if (a == u or a == v) else v_pos[a]
            pb = new_p if (b == u or b == v) else v_pos[b]
            pc = new_p if (c == u or c == v) else v_pos[c]
            new_n = np.cross(pb - pa, pc - pa)
            if float(np.dot(old_n, new_n)) <= 0.0:
                flip = True
                break
        if flip:
            continue

        # Collapse v -> u
        v_pos[u] = new_p
        v_uv[u] = (1.0 - t) * v_uv[u] + t * v_uv[v]
        # Snap dominant color region cleanly if close, else blend
        v_col[u] = (1.0 - t) * v_col[u] + t * v_col[v]
        v_w[u] = (1.0 - t) * v_w[u] + t * v_w[v]
        w_tot = float(np.sum(v_w[u]))
        if w_tot > 1e-8:
            v_w[u] /= w_tot
        Q[u] += Q[v]
        v_alive[v] = False
        v_ver[u] += 1
        if v in boundary_verts:
            boundary_verts.add(u)

        neighbors: set[int] = set()
        for ti in list(affected):
            if not tri_alive[ti]:
                continue
            tri = tri_list[ti]
            for k in range(3):
                if tri[k] == v:
                    tri[k] = u
            if tri[0] == tri[1] or tri[1] == tri[2] or tri[2] == tri[0]:
                tri_alive[ti] = False
                live_tris -= 1
                for k in tri:
                    v_tris[k].discard(ti)
            else:
                v_tris[u].add(ti)
                for k in tri:
                    if k != u and v_alive[k]:
                        neighbors.add(k)
        v_tris[v].clear()

        for nb in neighbors:
            a, b = (u, nb) if u < nb else (nb, u)
            c_new, _, t_new = edge_cost(a, b)
            heapq.heappush(heap, (c_new, a, b, v_ver[a], v_ver[b], t_new))

    # Compact surviving vertices and triangles
    used_verts = sorted({vi for ti, ok in enumerate(tri_alive) if ok for vi in tri_list[ti]})
    old_to_new = {old: new for new, old in enumerate(used_verts)}
    out_pos = v_pos[used_verts].astype(np.float32)
    out_uv = v_uv[used_verts].astype(np.float32)
    out_col = v_col[used_verts].astype(np.float32)
    # Normalize COLOR_0 weights so regions stay crisp & sum cleanly to 1.0
    col_sum = np.maximum(np.sum(out_col, axis=1, keepdims=True), 1e-6)
    out_col = (out_col / col_sum).astype(np.float32)
    out_w = v_w[used_verts].astype(np.float32)
    out_tris = np.array(
        [[old_to_new[a], old_to_new[b], old_to_new[c]] for ti, (a, b, c) in enumerate(tri_list) if tri_alive[ti]],
        dtype=np.uint16,
    )
    return out_pos, out_uv, out_col, out_w, out_tris


def _dense_to_top4_skin(dense_w: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    n = dense_w.shape[0]
    joints = np.zeros((n, 4), dtype=np.uint8)
    weights = np.zeros((n, 4), dtype=np.float32)
    for i in range(n):
        row = dense_w[i]
        nz = [(int(j), float(row[j])) for j in range(row.shape[0]) if row[j] > 1e-5]
        if not nz:
            joints[i, 0] = 0
            weights[i, 0] = 1.0
            continue
        nz.sort(key=lambda kv: (-kv[1], kv[0]))
        top4 = nz[:4]
        tot = sum(w for _, w in top4)
        for k, (ji, wv) in enumerate(top4):
            joints[i, k] = ji
            weights[i, k] = np.float32(wv / tot)
        weights[i, 0] = np.float32(max(0.0, 1.0 - float(weights[i, 1] + weights[i, 2] + weights[i, 3])))
    return joints, weights


def _weld_watertight_mesh(
    pos: np.ndarray,
    uv0: np.ndarray,
    dense_w: np.ndarray,
    tris: np.ndarray,
    tol: float = 2e-4,
) -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    """Weld UV-seam coincident vertices so QEM decimation operates on a watertight manifold."""
    keys = np.round(pos.astype(np.float64) / tol).astype(np.int64)
    key_to_new: dict[tuple[int, int, int], int] = {}
    old_to_new = np.empty(pos.shape[0], dtype=np.int32)
    groups: list[list[int]] = []
    for i in range(pos.shape[0]):
        k = (int(keys[i, 0]), int(keys[i, 1]), int(keys[i, 2]))
        ni = key_to_new.get(k)
        if ni is None:
            ni = len(groups)
            key_to_new[k] = ni
            groups.append([i])
        else:
            groups[ni].append(i)
        old_to_new[i] = ni

    n_new = len(groups)
    w_pos = np.empty((n_new, 3), dtype=np.float32)
    w_uv = np.empty((n_new, 2), dtype=np.float32)
    w_dw = np.empty((n_new, dense_w.shape[1]), dtype=np.float32)
    for ni, members in enumerate(groups):
        w_pos[ni] = pos[members].mean(axis=0)
        w_uv[ni] = uv0[members[0]]
        dw_avg = dense_w[members].mean(axis=0)
        s = float(np.sum(dw_avg))
        w_dw[ni] = dw_avg / s if s > 1e-6 else dense_w[members[0]]

    w_tris = old_to_new[tris]
    valid = (w_tris[:, 0] != w_tris[:, 1]) & (w_tris[:, 1] != w_tris[:, 2]) & (w_tris[:, 2] != w_tris[:, 0])
    return w_pos, w_uv, w_dw, w_tris[valid].astype(np.int32)


def _assign_v3_dressed_palette_and_silhouette(
    pos: np.ndarray,
    nrm: np.ndarray,
    dense_w: np.ndarray,
    *,
    apply_inflation: bool = True,
) -> tuple[np.ndarray, np.ndarray]:
    """Assign crisp 4-region crowd palette COLOR_0 and optional subtle dressed silhouette inflation."""
    n = pos.shape[0]
    colors = np.zeros((n, 4), dtype=np.float32)
    out_pos = pos.astype(np.float32).copy()

    # Palette channels: (skin, primary/shirt, secondary/trousers_hair, accent/trim_boots)
    W_SKIN = np.array([1.0, 0.0, 0.0, 0.0], dtype=np.float32)
    W_SHIRT = np.array([0.0, 1.0, 0.0, 0.0], dtype=np.float32)
    W_TROUSERS = np.array([0.0, 0.0, 1.0, 0.0], dtype=np.float32)
    W_HAIR = np.array([0.0, 0.0, 0.72, 0.28], dtype=np.float32)
    W_BOOT = np.array([0.0, 0.0, 0.25, 0.75], dtype=np.float32)

    dom_j = np.argmax(dense_w, axis=1)
    for i in range(n):
        x, y, z = float(pos[i, 0]), float(pos[i, 1]), float(pos[i, 2])
        j = int(dom_j[i])
        # Head & Neck
        if j in (3, 4) or y > 1.43:
            if y > 1.615 or (y > 1.500 and z < 0.015) or (y > 1.555 and abs(x) > 0.055):
                colors[i] = W_HAIR
                if apply_inflation:
                    out_pos[i] += nrm[i] * 0.012
            else:
                colors[i] = W_SKIN
        # Hands -> skin; wrists/lower forearms -> shirt sleeve cuff (prevents thin 1px wrist gap)
        elif j in (8, 12) or (j in (7, 11) and y < 0.93):
            colors[i] = W_SKIN
            if apply_inflation:
                out_pos[i] += nrm[i] * 0.004
        # Feet & ankles -> footwear boots
        elif j in (15, 18) or y < 0.14:
            colors[i] = W_BOOT
            if apply_inflation:
                out_pos[i] += nrm[i] * 0.006
        # Upper torso & sleeves -> primary shirt/jacket (crisp waist hem at y = 0.93)
        elif j in (1, 2, 5, 6, 7, 9, 10, 11) or y >= 0.93:
            colors[i] = W_SHIRT
            if apply_inflation:
                out_pos[i] += nrm[i] * 0.009
        # Pelvis & legs -> secondary trousers
        else:
            colors[i] = W_TROUSERS
            if apply_inflation:
                out_pos[i] += nrm[i] * 0.006

    return out_pos, colors


def build_canonical_humanoid(source_lod2: Path | None = None, *, target_tris: int = 720) -> dict:
    """Build v3-sculpt-derived ~720-tri 19-joint humanoid mesh matching 1.72 m v3 proportions."""
    src_path = source_lod2 if source_lod2 is not None else DEFAULT_SOURCE_LOD2
    if not src_path.is_file():
        raise FileNotFoundError(f"v3 sculpt LOD2 source not found: {src_path}")

    doc, bd = _read_glb(src_path)
    skin = doc["skins"][0]
    j38_nodes = skin["joints"]
    j38_names = [doc["nodes"][ni]["name"] for ni in j38_nodes]
    ibm38 = _read_acc(doc, bd, skin["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1).astype(np.float64)

    # Extract body mesh (mesh 0 = CC0HumanLOD2Body)
    pr = doc["meshes"][0]["primitives"][0]
    attrs = pr["attributes"]
    pos0 = _read_acc(doc, bd, attrs["POSITION"]).astype(np.float32)
    uv0 = _read_acc(doc, bd, attrs["TEXCOORD_0"]).astype(np.float32)
    j_raw = _read_acc(doc, bd, attrs["JOINTS_0"]).astype(np.int64)
    w_raw = _read_acc(doc, bd, attrs["WEIGHTS_0"]).astype(np.float32)
    tris0 = _read_acc(doc, bd, pr["indices"]).reshape(-1, 3).astype(np.int32)

    # Compute world bind positions of the 19 VAT joints from v3 sculpt LOD2 IBMs
    bind_pos_apose = np.zeros((19, 3), dtype=np.float64)
    for ji38, nm in enumerate(j38_names):
        if nm in JOINT_INDEX:
            v_idx = JOINT_INDEX[nm]
            w_m = np.linalg.inv(ibm38[ji38])
            bind_pos_apose[v_idx] = w_m[:3, 3]

    # Map 38-joint skin weights -> dense 19-joint weight array
    j38_to_19 = np.array([CC0_38_TO_VAT19[nm] for nm in j38_names], dtype=np.int64)
    dense_w = np.zeros((pos0.shape[0], 19), dtype=np.float32)
    for sl in range(4):
        j19 = j38_to_19[j_raw[:, sl]]
        np.add.at(dense_w, (np.arange(pos0.shape[0]), j19), w_raw[:, sl])
    w_sum = np.maximum(np.sum(dense_w, axis=1, keepdims=True), 1e-6)
    dense_w /= w_sum

    # Relax A-pose arms down (~37 deg) around L/R_UpperArm into natural standing VAT bind pose
    # (+X is character left: L_UpperArm rotates -0.64 rad around +Z; R_UpperArm rotates +0.64 rad)
    relax_rot = np.zeros((19, 3), dtype=np.float32)
    relax_rot[6] = (0.0, 0.0, -0.64)  # L_UpperArm down toward side
    relax_rot[7] = (0.0, 0.0, -0.04)  # L_Forearm relaxed hang
    relax_rot[10] = (0.0, 0.0, 0.64)  # R_UpperArm down toward side
    relax_rot[11] = (0.0, 0.0, 0.04)  # R_Forearm relaxed hang

    world_relax = np.zeros((19, 4, 4), dtype=np.float64)
    for j in range(19):
        p = JOINT_PARENTS[j]
        lm = np.eye(4, dtype=np.float64)
        lm[:3, :3] = _euler_xyz_to_mat3(*relax_rot[j]).astype(np.float64)
        if p < 0:
            lm[:3, 3] = bind_pos_apose[j]
            world_relax[j] = lm
        else:
            lm[:3, 3] = bind_pos_apose[j] - bind_pos_apose[p]
            world_relax[j] = world_relax[p] @ lm

    skin_relax = np.empty((19, 4, 4), dtype=np.float64)
    for j in range(19):
        inv_b = np.eye(4, dtype=np.float64)
        inv_b[:3, 3] = -bind_pos_apose[j]
        skin_relax[j] = world_relax[j] @ inv_b

    # Deform body vertices into relaxed standing bind pose via 19-joint LBS
    pos_h = np.concatenate((pos0.astype(np.float64), np.ones((pos0.shape[0], 1), dtype=np.float64)), axis=1)
    pos_relaxed = np.zeros((pos0.shape[0], 3), dtype=np.float64)
    for j in range(19):
        wj = dense_w[:, j]
        mask = wj > 1e-6
        if np.any(mask):
            tp = (pos_h[mask] @ skin_relax[j].T)[:, :3]
            pos_relaxed[mask] += tp * wj[mask, None]

    # Ground relaxed pose cleanly at min_y = 0.0 m (preserving exact 1.72 m height)
    min_y = float(pos_relaxed[:, 1].min())
    pos_relaxed[:, 1] -= min_y
    bind_pos_relaxed = world_relax[:, :3, 3].astype(np.float32).copy()
    bind_pos_relaxed[:, 1] -= np.float32(min_y)

    # Weld UV-seam split vertices into a watertight manifold BEFORE QEM so zero cracks open
    w_pos, w_uv0, w_dense, w_tris = _weld_watertight_mesh(
        pos_relaxed.astype(np.float32), uv0, dense_w, tris0, tol=2e-3
    )

    # Compute smooth normals & apply subtle dressed silhouette inflation
    nrm_relaxed = _compute_vertex_normals(w_pos, w_tris)
    pos_dressed, colors0 = _assign_v3_dressed_palette_and_silhouette(
        w_pos, nrm_relaxed, w_dense, apply_inflation=True
    )
    # Keep ground origin exact at Y = 0.0 after slight boot sole inflation
    min_y2 = float(pos_dressed[:, 1].min())
    pos_dressed[:, 1] -= np.float32(min_y2)
    bind_pos_relaxed[:, 1] -= np.float32(min_y2)

    # Decimate cleanly from watertight 3,000 tris -> target_tris (~720 tris)
    positions, _, _, dense_w_dec, triangles = _qem_decimate_skinned_mesh(
        pos_dressed, w_uv0, colors0, w_dense, w_tris, target_tris=target_tris
    )
    # Assign crisp post-decimation 4-region COLOR_0 (zero smeared borders) and clean planar-cylindrical UV0
    normals_pre = _compute_vertex_normals(positions, triangles)
    _, colors = _assign_v3_dressed_palette_and_silhouette(
        positions, normals_pre, dense_w_dec, apply_inflation=False
    )
    # Seamless tileable body UV0 (x/z angle + y height, scaled cleanly for fabric weave ~2 uv/m)
    uv_dec = np.stack(
        (
            (np.arctan2(positions[:, 0], positions[:, 2]) / math.tau + 0.5) * 1.6,
            positions[:, 1] * 1.4,
        ),
        axis=1,
    ).astype(np.float32)
    uv_dec, triangles = _fix_degenerate_uv0(positions, uv_dec, triangles)
    triangles = triangles.astype(np.uint16)

    joints, weights = _dense_to_top4_skin(dense_w_dec)
    normals = _compute_vertex_normals(positions, triangles)
    tangents = _compute_unit_tangents(positions, normals, uv_dec, triangles)

    v_count = int(positions.shape[0])
    uv1 = np.zeros((v_count, 2), dtype=np.float32)
    uv1[:, 0] = (np.arange(v_count, dtype=np.float32) + 0.5) / float(v_count)
    uv1[:, 1] = np.argmax(colors, axis=1).astype(np.float32) / 3.0

    # Ensure all 19 joints (0..18, incl. R_Foot) are referenced by JOINTS_0
    used_joints = set(joints[weights > 0.0].tolist())
    missing_j = set(range(19)) - used_joints
    if missing_j:
        # Anchor any pruned joint onto its nearest vertex with a minimal skin blend
        for mj in sorted(missing_j):
            d2 = np.sum((positions - bind_pos_relaxed[mj][None, :]) ** 2, axis=1)
            vi = int(np.argmin(d2))
            dense_w_dec[vi, mj] = max(float(dense_w_dec[vi, mj]), 0.15)
            dense_w_dec[vi] /= float(np.sum(dense_w_dec[vi]))
        joints, weights = _dense_to_top4_skin(dense_w_dec)

    return {
        "positions": positions,
        "normals": normals,
        "tangents": tangents,
        "uv0": uv_dec,
        "uv1": uv1,
        "colors": colors,
        "joints": joints,
        "weights": weights,
        "triangles": triangles,
        "bind_positions": bind_pos_relaxed,
    }


def export_humanoid_glb(mesh: dict, output_path: Path, *, attach_pbr_textures: bool | None = None) -> None:
    """Export the 19-joint rigged v3-sculpt-derived VAT humanoid as a valid glTF 2.0 GLB."""
    positions = mesh["positions"]
    normals = mesh["normals"]
    tangents = mesh["tangents"]
    uv0 = mesh["uv0"]
    uv1 = mesh["uv1"]
    colors = mesh["colors"]
    joints = mesh["joints"]
    weights = mesh["weights"]
    indices = mesh["triangles"].reshape(-1)
    bind_positions = mesh.get("bind_positions", BIND_POSITIONS)

    buf = bytearray()
    buffer_views: list[dict] = []
    accessors: list[dict] = []

    def append_data(
        arr: np.ndarray,
        acc_type: str,
        component_type: int,
        *,
        with_bounds: bool = False,
        target: int | None = None,
    ) -> int:
        raw = np.ascontiguousarray(arr).tobytes()
        offset = len(buf)
        buf.extend(raw)
        buf.extend(b"\x00" * ((-len(buf)) % 4))
        bv: dict = {"buffer": 0, "byteOffset": offset, "byteLength": len(raw)}
        if target is not None:
            bv["target"] = target
        buffer_views.append(bv)
        acc: dict = {
            "bufferView": len(buffer_views) - 1,
            "componentType": component_type,
            "count": int(arr.shape[0]),
            "type": acc_type,
        }
        if with_bounds:
            acc["min"] = [float(x) for x in arr.min(axis=0)]
            acc["max"] = [float(x) for x in arr.max(axis=0)]
        accessors.append(acc)
        return len(accessors) - 1

    attrs = {
        "POSITION": append_data(positions.astype("<f4"), "VEC3", 5126, with_bounds=True, target=34962),
        "NORMAL": append_data(normals.astype("<f4"), "VEC3", 5126, target=34962),
        "TANGENT": append_data(tangents.astype("<f4"), "VEC4", 5126, target=34962),
        "TEXCOORD_0": append_data(uv0.astype("<f4"), "VEC2", 5126, target=34962),
        "TEXCOORD_1": append_data(uv1.astype("<f4"), "VEC2", 5126, target=34962),
        "COLOR_0": append_data(colors.astype("<f4"), "VEC4", 5126, target=34962),
        "JOINTS_0": append_data(joints.astype(np.uint8), "VEC4", 5121, target=34962),
        "WEIGHTS_0": append_data(weights.astype("<f4"), "VEC4", 5126, target=34962),
    }
    idx_acc = append_data(indices.astype("<u2"), "SCALAR", 5123, target=34963)

    n_joints = len(JOINT_NAMES)
    ibm = np.zeros((n_joints, 4, 4), dtype="<f4")
    ibm[:, 0, 0] = 1.0
    ibm[:, 1, 1] = 1.0
    ibm[:, 2, 2] = 1.0
    ibm[:, 3, 3] = 1.0
    ibm[:, 3, :3] = -bind_positions
    ibm_acc = append_data(ibm.reshape(n_joints, 16), "MAT4", 5126)

    nodes: list[dict] = []
    for i, name in enumerate(JOINT_NAMES):
        parent = JOINT_PARENTS[i]
        origin = np.zeros(3, dtype=np.float32) if parent < 0 else bind_positions[parent]
        rel = bind_positions[i] - origin
        node: dict = {
            "name": name,
            "translation": [round(float(rel[0]), 6), round(float(rel[1]), 6), round(float(rel[2]), 6)],
        }
        children = [j for j, p in enumerate(JOINT_PARENTS) if p == i]
        if children:
            node["children"] = children
        nodes.append(node)

    mesh_node_idx = len(nodes)
    nodes.append({"name": "CC0HumanV3VAT", "mesh": 0, "skin": 0})

    tex_dir = output_path.parent / "textures"
    has_pbr = (
        attach_pbr_textures
        if attach_pbr_textures is not None
        else (
            (tex_dir / "wardrobe_fabrics-Diffuse.ktx2").is_file()
            and (tex_dir / "wardrobe_fabrics-nor_gl.ktx2").is_file()
            and (tex_dir / "wardrobe_fabrics-arm.ktx2").is_file()
        )
    )

    doc: dict = {
        "asset": {"version": "2.0", "generator": "Survival Lab bake_vat.py v3"},
        "scene": 0,
        "scenes": [{"nodes": [0, mesh_node_idx]}],
        "nodes": nodes,
        "meshes": [
            {
                "name": "CC0HumanV3VAT",
                "primitives": [
                    {
                        "attributes": attrs,
                        "indices": idx_acc,
                        "material": 0,
                        "mode": 4,
                    }
                ],
            }
        ],
        "skins": [
            {
                "name": "CC0HumanVAT19",
                "joints": list(range(n_joints)),
                "skeleton": 0,
                "inverseBindMatrices": ibm_acc,
            }
        ],
        "materials": [
            {
                "name": "CrowdPaletteMat",
                "pbrMetallicRoughness": {
                    "baseColorFactor": [1.0, 1.0, 1.0, 1.0],
                    "metallicFactor": 0.0,
                    "roughnessFactor": 1.0,
                },
            }
        ],
        "accessors": accessors,
        "bufferViews": buffer_views,
        "buffers": [{"byteLength": len(buf)}],
    }

    if has_pbr:
        doc["samplers"] = [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}]
        doc["images"] = [
            {"uri": "textures/wardrobe_fabrics-Diffuse.ktx2", "mimeType": "image/ktx2"},
            {"uri": "textures/wardrobe_fabrics-nor_gl.ktx2", "mimeType": "image/ktx2"},
            {"uri": "textures/wardrobe_fabrics-arm.ktx2", "mimeType": "image/ktx2"},
        ]
        doc["textures"] = [
            {"sampler": 0, "source": 0},
            {"sampler": 0, "source": 1},
            {"sampler": 0, "source": 2},
        ]
        doc["materials"][0] = {
            "name": "CrowdPaletteMat",
            "pbrMetallicRoughness": {
                "baseColorFactor": [1.0, 1.0, 1.0, 1.0],
                "metallicFactor": 0.0,
                "roughnessFactor": 1.0,
                "baseColorTexture": {"index": 0},
                "metallicRoughnessTexture": {"index": 2},
            },
            "normalTexture": {"index": 1, "scale": 0.65},
            "occlusionTexture": {"index": 2, "strength": 0.7},
        }

    json_bytes = json.dumps(doc, separators=(",", ":"), ensure_ascii=True).encode("utf-8")
    json_bytes += b" " * ((-len(json_bytes)) % 4)
    bin_bytes = bytes(buf)
    total_len = 12 + 8 + len(json_bytes) + 8 + len(bin_bytes)

    output_path.parent.mkdir(parents=True, exist_ok=True)
    glb_bytes = (
        struct.pack("<4sII", b"glTF", 2, total_len)
        + struct.pack("<I4s", len(json_bytes), b"JSON")
        + json_bytes
        + struct.pack("<I4s", len(bin_bytes), b"BIN\x00")
        + bin_bytes
    )
    output_path.write_bytes(glb_bytes)


def _softplus(x: float, eps: float = 0.04) -> float:
    return 0.5 * (x + math.sqrt(x * x + eps * eps))


def _v13_soft_knee(angle_rad: float, min_flex: float = 0.10, max_flex: float = 1.95) -> float:
    """Asymptotic tanh Soft-IK knee compression preventing peg-leg snaps and hyperextension."""
    if angle_rad < min_flex:
        return min_flex + 0.04 * math.tanh((angle_rad - min_flex) / 0.15)
    soft_hi = max_flex * 0.88
    if angle_rad <= soft_hi:
        return angle_rad
    span = max_flex - soft_hi
    return soft_hi + span * math.tanh((angle_rad - soft_hi) / max(span, 1e-4))


def _three_rocker_ankle(hip_x: float, knee_x: float, s: float, c: float, push_amp: float = 0.24) -> float:
    """Compute world-compensated ankle pitch (rad) for 3-rocker foot contact.

    Convention (`+Z` forward, `+Y` up): `hip_x < 0` swings thigh forward (`+Z`),
    `knee_x > 0` flexes shin backward (`-Z`). Foot local pitch must subtract shin world
    pitch `(hip_x + knee_x)` so stance sole stays flush with ground instead of plunging.
    - `c < 0`: stance (`s > 0` heel-strike rocker 1, `s ~ 0` flat rocker 2, `s < 0` push-off rocker 3)
    - `c > 0`: swing (slight dorsiflexion for toe clearance)
    """
    shin_world_x = hip_x + knee_x
    stance_w = _smoothstep(0.15, -0.25, c)
    # Rocker 1 heel-strike (+0.16 rad dorsiflex) -> Rocker 2 flat -> Rocker 3 heel-lift (-push_amp plantarflex)
    heel_strike = 0.16 * max(0.0, s) ** 1.4
    toe_off = -push_amp * max(0.0, -s) ** 1.2
    world_foot_x = stance_w * (heel_strike + toe_off) + (1.0 - stance_w) * 0.08
    return max(-0.78, min(0.68, world_foot_x - shin_world_x))


def _pose_frame(clip_name: str, frame_idx: int, frame_count: int) -> tuple[np.ndarray, np.ndarray]:
    """Return (root_offset_xyz, joint_local_euler_xyz[19, 3]) using unified v14 3-rocker biomechanics.

    Phase convention (`tau_u = 2*pi*frame/count`, `s1 = sin(tau_u)`, `c1 = cos(tau_u)`):
    - `L_Thigh` (`rot[13].x = -amp * s1`): forward max at `tau_u = pi/2` (`s1=+1`), backward max at `3*pi/2` (`s1=-1`).
    - Left SWING occurs when `c1 > 0` (sweeping `-Z -> +Z`); Left STANCE occurs when `c1 < 0` (sweeping `+Z -> -Z`).
    - Right leg is 180 deg out of phase (`+amp * s1`, SWING when `c1 < 0`, STANCE when `c1 > 0`).
    - Pelvis vertical vault is smooth `2x` cosine peaking at single-leg mid-stance (`c2 = +1`, `tau_u = 0, pi`)
      and troughing at double-support (`c2 = -1`, `tau_u = pi/2, 3*pi/2`) with zero V-cusps.
    """
    rot = np.zeros((19, 3), dtype=np.float32)
    root_off = np.zeros(3, dtype=np.float32)

    u = frame_idx / float(max(frame_count - 1, 1))
    tau_u = math.tau * (frame_idx / float(frame_count))
    s1 = math.sin(tau_u)
    c1 = math.cos(tau_u)
    s2 = math.sin(2.0 * tau_u)
    c2 = math.cos(2.0 * tau_u)
    # 35 deg (~0.61 rad) phase-lagged forearm pendulum
    s1_lag = math.sin(tau_u - 0.61)

    if clip_name == "Idle":
        # Contrapposto standing idle: gentle right-stance weight shift, natural adducted stance,
        # relaxed hanging arms (clearing bind flare), and 1x ribcage + clavicle breath lift.
        breath = 0.5 + 0.5 * s1
        shift = math.sin(tau_u * 0.5 + 0.35)
        root_off[0] = -0.018 + 0.008 * shift
        root_off[1] = -0.006 + 0.003 * s1
        rot[0] = (0.0, 0.022 * shift, 0.032 - 0.010 * shift)
        rot[1] = (0.012 * breath, -0.014 * shift, -0.022 + 0.008 * shift)
        rot[2] = (0.018 * breath, -0.012 * shift, -0.014)
        rot[4] = (-0.014 * breath, 0.048 * math.sin(tau_u * 0.5 + 0.5), -0.008 * c1)
        # Subtle clavicle breathing lift
        rot[5] = (0.0, 0.0, 0.024 * breath)
        rot[9] = (0.0, 0.0, -0.024 * breath)
        # Relaxed arms hanging close to body with slight natural asymmetry
        rot[6] = (0.030 + 0.018 * s1, 0.0, -0.035)
        rot[7] = (-0.24 + 0.022 * c1, 0.0, 0.0)
        rot[10] = (-0.020 - 0.016 * s1, 0.0, 0.035)
        rot[11] = (-0.28 - 0.020 * c1, 0.0, 0.0)
        # Contrapposto legs: R loaded straighter (~4 deg knee), L slightly unloaded (~11 deg break)
        l_hip, l_knee = -0.06, _v13_soft_knee(0.16, min_flex=0.05)
        r_hip, r_knee = -0.01, _v13_soft_knee(0.06, min_flex=0.04)
        rot[13] = (l_hip, -0.06, -0.032)
        rot[14] = (l_knee, 0.0, 0.0)
        rot[15] = (-(l_hip + l_knee), 0.0, 0.0)
        rot[16] = (r_hip, 0.04, 0.032)
        rot[17] = (r_knee, 0.0, 0.0)
        rot[18] = (-(r_hip + r_knee), 0.0, 0.0)

    elif clip_name == "Walk":
        # Smooth 2x cosine vault peaking at mid-stance (c2=+1) & dropping at double-support (c2=-1)
        # so the stance foot tracks y = 0.001 m without mid-stride float.
        root_off[0] = -0.022 * c1
        root_off[1] = -0.036 + 0.024 * c2
        # Correct-sign counter-twist: pelvis reaches forward with leading leg (-s1), thorax counter-twists (+s1)
        rot[0] = (0.028, -0.072 * s1, -0.026 * c1)
        rot[1] = (0.038, 0.042 * s1, 0.016 * c1)
        rot[2] = (0.022, 0.064 * s1, 0.010 * c1)
        rot[4] = (-0.028, -0.032 * s1, -0.008 * c1)
        # Left leg: swing knee bend on +c1 (forward stroke), near-straight stance on -c1 (backward stroke)
        l_hip = -0.44 * s1
        l_knee = _v13_soft_knee(
            0.07 + 0.92 * _softplus(c1) + 0.11 * _softplus(s1) * max(0.0, -c1),
            min_flex=0.06,
        )
        rot[13] = (l_hip, 0.0, -0.015)
        rot[14] = (l_knee, 0.0, 0.0)
        rot[15] = (_three_rocker_ankle(l_hip, l_knee, s1, c1, 0.24), 0.0, 0.0)
        # Right leg: 180 deg opposite (-s1, -c1)
        r_hip = 0.44 * s1
        r_knee = _v13_soft_knee(
            0.07 + 0.92 * _softplus(-c1) + 0.11 * _softplus(-s1) * max(0.0, c1),
            min_flex=0.06,
        )
        rot[16] = (r_hip, 0.0, 0.015)
        rot[17] = (r_knee, 0.0, 0.0)
        rot[18] = (_three_rocker_ankle(r_hip, r_knee, -s1, -c1, 0.24), 0.0, 0.0)
        # Natural opposing arm swing + 35 deg lagged forearm pendulum
        rot[5] = (0.0, 0.04 * s1, 0.0)
        rot[6] = (0.36 * s1, 0.0, 0.02)
        rot[7] = (-0.24 - 0.22 * _softplus(-s1_lag), 0.0, 0.0)
        rot[9] = (0.0, -0.04 * s1, 0.0)
        rot[10] = (-0.36 * s1, 0.0, -0.02)
        rot[11] = (-0.24 - 0.22 * _softplus(s1_lag), 0.0, 0.0)

    elif clip_name == "Run":
        # Athletic stride with smooth 2x cosine vault peaking briefly at flight (3..5 cm)
        # and grounding cleanly during mid-stance loading (zero 19 cm mid-stride float).
        root_off[0] = -0.014 * c1
        root_off[1] = -0.032 + 0.022 * c2
        rot[0] = (0.11, -0.105 * s1, -0.030 * c1)
        rot[1] = (0.10, 0.075 * s1, 0.020 * c1)
        rot[2] = (0.06, 0.095 * s1, 0.010 * c1)
        rot[4] = (-0.09, -0.055 * s1, 0.0)
        l_hip = -0.70 * s1 - 0.05
        l_knee = _v13_soft_knee(
            0.14 + 1.18 * _softplus(c1) + 0.16 * _softplus(s1) * max(0.0, -c1),
            min_flex=0.10,
        )
        rot[13] = (l_hip, 0.0, -0.015)
        rot[14] = (l_knee, 0.0, 0.0)
        rot[15] = (_three_rocker_ankle(l_hip, l_knee, s1, c1, 0.28), 0.0, 0.0)
        r_hip = 0.70 * s1 - 0.05
        r_knee = _v13_soft_knee(
            0.14 + 1.18 * _softplus(-c1) + 0.16 * _softplus(-s1) * max(0.0, c1),
            min_flex=0.10,
        )
        rot[16] = (r_hip, 0.0, 0.015)
        rot[17] = (r_knee, 0.0, 0.0)
        rot[18] = (_three_rocker_ankle(r_hip, r_knee, -s1, -c1, 0.28), 0.0, 0.0)
        rot[6] = (0.68 * s1, 0.0, 0.05)
        rot[7] = (-1.06 - 0.22 * s1_lag, 0.0, 0.0)
        rot[10] = (-0.68 * s1, 0.0, -0.05)
        rot[11] = (-1.06 + 0.22 * s1_lag, 0.0, 0.0)

    elif clip_name == "Sit":
        # Grounded seated transition: hips follow exact thigh cos(theta) vertical drop onto ~0.46 m
        # seat height with symmetric outward thigh splay and floor-flush compensated ankles.
        t = _smoothstep(0.0, 0.72, u)
        settle = 0.012 * math.sin(math.pi * max(0.0, (u - 0.72) / 0.28)) if u > 0.72 else 0.0
        sit_hip = -1.46 * t
        sit_knee = _v13_soft_knee(1.48 * t + 0.06, min_flex=0.05)
        sit_ankle = -(sit_hip + sit_knee)
        # Exact vertical descent of 0.41 m thigh so feet remain planted at y = 0.001 m throughout
        thigh_drop = 0.410 * (1.0 - math.cos(abs(sit_hip)))
        root_off[1] = -thigh_drop - settle
        root_off[2] = -0.095 * t
        rot[0] = (-0.06 * t, 0.0, 0.0)
        rot[1] = (0.09 * t, 0.0, 0.0)
        rot[2] = (0.04 * t, 0.0, 0.0)
        rot[4] = (-0.04 * t, 0.05 * math.sin(u * math.pi), 0.0)
        # Symmetric outward splay: +rz abducts L_Thigh (+X outward), -rz abducts R_Thigh (-X outward)
        rot[13] = (sit_hip, 0.0, 0.045 * t)
        rot[14] = (sit_knee, 0.0, 0.0)
        rot[15] = (sit_ankle, 0.0, 0.0)
        rot[16] = (sit_hip, 0.0, -0.045 * t)
        rot[17] = (sit_knee, 0.0, 0.0)
        rot[18] = (sit_ankle, 0.0, 0.0)
        rot[6] = (-0.28 * t, 0.0, 0.04)
        rot[7] = (-0.86 * t - 0.16, 0.0, 0.0)
        rot[10] = (-0.28 * t, 0.0, -0.04)
        rot[11] = (-0.86 * t - 0.16, 0.0, 0.0)

    elif clip_name == "Work":
        root_off[1] = -0.02 + 0.012 * s2
        rot[0] = (0.10, 0.05 * s1, 0.0)
        rot[1] = (0.14 + 0.05 * s2, 0.07 * s1, 0.0)
        rot[2] = (0.09, 0.09 * s1, 0.0)
        rot[4] = (0.15, -0.06 * s1, 0.0)
        rot[6] = (-0.60 - 0.30 * s1, -0.12, 0.10)
        rot[7] = (-0.90 + 0.30 * s1, 0.0, 0.0)
        rot[10] = (-0.70 + 0.26 * s1, 0.15, -0.10)
        rot[11] = (-1.00 - 0.24 * s1, 0.0, 0.0)
        rot[13] = (-0.16, 0.0, 0.04)
        rot[14] = (_v13_soft_knee(0.26), 0.0, 0.0)
        rot[15] = (-(-0.16 + _v13_soft_knee(0.26)), 0.0, 0.0)
        rot[16] = (0.06, 0.0, -0.04)
        rot[17] = (_v13_soft_knee(0.14), 0.0, 0.0)
        rot[18] = (-(0.06 + _v13_soft_knee(0.14)), 0.0, 0.0)

    elif clip_name == "Carry":
        root_off[0] = -0.018 * c1
        root_off[1] = -0.032 + 0.020 * c2
        rot[0] = (-0.025, -0.052 * s1, -0.020 * c1)
        rot[1] = (-0.035, 0.035 * s1, 0.014 * c1)
        rot[2] = (-0.025, 0.024 * s1, 0.0)
        rot[4] = (0.04, -0.025 * s1, 0.0)
        l_hip = -0.37 * s1
        l_knee = _v13_soft_knee(
            0.08 + 0.78 * _softplus(c1) + 0.09 * _softplus(s1) * max(0.0, -c1),
            min_flex=0.06,
        )
        rot[13] = (l_hip, 0.0, -0.012)
        rot[14] = (l_knee, 0.0, 0.0)
        rot[15] = (_three_rocker_ankle(l_hip, l_knee, s1, c1, 0.20), 0.0, 0.0)
        r_hip = 0.37 * s1
        r_knee = _v13_soft_knee(
            0.08 + 0.78 * _softplus(-c1) + 0.09 * _softplus(-s1) * max(0.0, c1),
            min_flex=0.06,
        )
        rot[16] = (r_hip, 0.0, 0.012)
        rot[17] = (r_knee, 0.0, 0.0)
        rot[18] = (_three_rocker_ankle(r_hip, r_knee, -s1, -c1, 0.20), 0.0, 0.0)
        rot[6] = (-0.48, 0.14, 0.04)
        rot[7] = (-1.08, -0.16, 0.0)
        rot[10] = (-0.48, -0.14, -0.04)
        rot[11] = (-1.08, 0.16, 0.0)

    elif clip_name == "Talk":
        root_off[1] = 0.005 * s2
        rot[0] = (0.0, 0.045 * s1, 0.018 * c1)
        rot[1] = (0.025, 0.055 * c1, 0.018 * s1)
        rot[2] = (0.02, 0.075 * s1, 0.0)
        rot[4] = (0.06 * s2, 0.14 * s1, 0.035 * c1)
        rot[6] = (-0.30 - 0.16 * s1, -0.12, 0.12)
        rot[7] = (-0.82 - 0.22 * c1, -0.16, 0.0)
        rot[10] = (-0.38 + 0.18 * c1, 0.12, -0.12)
        rot[11] = (-0.90 + 0.24 * s1, 0.16, 0.0)
        rot[13] = (-0.03, 0.0, 0.02)
        rot[14] = (_v13_soft_knee(0.11), 0.0, 0.0)
        rot[16] = (-0.03, 0.0, -0.02)
        rot[17] = (_v13_soft_knee(0.11), 0.0, 0.0)

    elif clip_name == "Wave":
        raise_env = _smoothstep(0.0, 0.25, u) * (1.0 - _smoothstep(0.75, 1.0, u))
        wave_osc = math.sin(math.tau * 2.5 * u) * raise_env
        rot[2] = (0.0, 0.08 * raise_env, -0.05 * raise_env)
        rot[4] = (-0.05 * raise_env, 0.09 * raise_env, 0.04 * wave_osc)
        rot[9] = (0.0, 0.0, -0.20 * raise_env)
        rot[10] = (-0.25 * raise_env, 0.0, -2.25 * raise_env + 0.26 * wave_osc)
        rot[11] = (-0.42 * raise_env - 0.18, 0.0, -0.40 * wave_osc)
        rot[12] = (0.0, 0.0, -0.22 * wave_osc)
        rot[6] = (0.04 * raise_env, 0.0, 0.06)
        rot[7] = (-0.20, 0.0, 0.0)
        rot[14] = (_v13_soft_knee(0.10), 0.0, 0.0)
        rot[17] = (_v13_soft_knee(0.10), 0.0, 0.0)

    elif clip_name == "Eat":
        bite = 0.5 - 0.5 * c1
        root_off[1] = 0.004 * s1
        rot[1] = (0.05 * bite, 0.0, 0.0)
        rot[4] = (0.12 * bite - 0.03, 0.035 * s2, 0.0)
        rot[10] = (-0.54 * bite - 0.20, 0.22 * bite, -0.08)
        rot[11] = (-1.10 * bite - 0.42, 0.20 * bite, 0.0)
        rot[12] = (0.18 * bite, 0.0, 0.0)
        rot[6] = (-0.20, -0.12, 0.06)
        rot[7] = (-0.72, 0.0, 0.0)
        rot[14] = (_v13_soft_knee(0.10), 0.0, 0.0)
        rot[17] = (_v13_soft_knee(0.10), 0.0, 0.0)

    elif clip_name == "Sleep":
        root_off[1] = -0.68
        root_off[2] = 0.05
        rot[0] = (-1.52, 0.0, 0.0)
        rot[1] = (0.04 + 0.025 * s1, 0.0, 0.0)
        rot[2] = (0.04 + 0.030 * s1, 0.0, 0.0)
        rot[4] = (0.08, 0.12, 0.08)
        rot[6] = (0.05, 0.0, 0.14)
        rot[7] = (-0.28, 0.0, 0.0)
        rot[10] = (0.05, 0.0, -0.14)
        rot[11] = (-0.28, 0.0, 0.0)
        rot[13] = (0.06, 0.0, 0.04)
        rot[14] = (0.12, 0.0, 0.0)
        rot[16] = (0.06, 0.0, -0.04)
        rot[17] = (0.12, 0.0, 0.0)

    elif clip_name == "Limp":
        # Guarded asymmetric gait: fixed +c1 swing knee bend and smooth 2x vault (zero moonwalk).
        root_off[0] = -0.026 * c1 + 0.010
        root_off[1] = -0.028 + 0.016 * c2 - 0.008 * _softplus(-c1)
        rot[0] = (0.045, -0.065 * s1, -0.030 * c1 + 0.018)
        rot[1] = (0.055, 0.042 * s1, 0.018 * c1 - 0.012)
        rot[2] = (0.038, 0.052 * s1, 0.0)
        rot[4] = (-0.035, -0.032 * s1, 0.0)
        l_hip = -0.34 * s1
        l_knee = _v13_soft_knee(
            0.09 + 0.66 * _softplus(c1) + 0.08 * _softplus(s1) * max(0.0, -c1),
            min_flex=0.06,
        )
        rot[13] = (l_hip, 0.0, -0.010)
        rot[14] = (l_knee, 0.0, 0.0)
        rot[15] = (_three_rocker_ankle(l_hip, l_knee, s1, c1, 0.16), 0.0, 0.0)
        r_hip = 0.28 * s1
        r_knee = _v13_soft_knee(
            0.12 + 0.44 * _softplus(-c1) + 0.08 * _softplus(-s1) * max(0.0, c1),
            min_flex=0.08,
        )
        rot[16] = (r_hip, 0.0, 0.010)
        rot[17] = (r_knee, 0.0, 0.0)
        rot[18] = (_three_rocker_ankle(r_hip, r_knee, -s1, -c1, 0.14), 0.0, 0.0)
        rot[6] = (0.26 * s1, 0.0, 0.05)
        rot[7] = (-0.34 - 0.14 * _softplus(-s1_lag), 0.0, 0.0)
        rot[10] = (-0.26 * s1, 0.0, -0.05)
        rot[11] = (-0.34 - 0.14 * _softplus(s1_lag), 0.0, 0.0)

    elif clip_name == "Sport":
        root_off[0] = 0.012 * c1
        root_off[1] = 0.045 * abs(s1) - 0.012
        rot[0] = (0.05, 0.10 * s1, 0.02 * c1)
        rot[1] = (0.07, -0.08 * s1, 0.0)
        rot[2] = (0.05, -0.10 * s1, 0.0)
        rot[4] = (-0.04, 0.05 * s1, 0.0)
        rot[13] = (-0.75 * _softplus(s1) - 0.10, 0.0, 0.04)
        rot[14] = (_v13_soft_knee(0.22 + 0.85 * _softplus(s1)), 0.0, 0.0)
        rot[15] = (-0.14 * s1, 0.0, 0.0)
        rot[16] = (-0.75 * _softplus(-s1) - 0.10, 0.0, -0.04)
        rot[17] = (_v13_soft_knee(0.22 + 0.85 * _softplus(-s1)), 0.0, 0.0)
        rot[18] = (0.14 * s1, 0.0, 0.0)
        rot[6] = (-0.50 + 0.42 * c1, 0.0, 0.18 + 0.18 * s2)
        rot[7] = (-1.05, 0.0, 0.0)
        rot[10] = (-0.50 - 0.42 * c1, 0.0, -0.18 - 0.18 * s2)
        rot[11] = (-1.05, 0.0, 0.0)

    elif clip_name == "Sing":
        root_off[1] = 0.012 * s2
        rot[0] = (0.0, 0.07 * s1, 0.03 * s1)
        rot[1] = (-0.04, 0.05 * s1, 0.04 * c1)
        rot[2] = (-0.07, -0.04 * s1, 0.0)
        rot[4] = (-0.10 + 0.05 * s2, 0.10 * s1, 0.05 * c1)
        rot[6] = (-0.52 - 0.18 * s1, 0.20, 0.26 + 0.12 * c1)
        rot[7] = (-0.82 - 0.22 * s2, -0.18, 0.0)
        rot[10] = (-0.60 + 0.18 * s1, -0.20, -0.26 - 0.12 * c1)
        rot[11] = (-0.90 + 0.22 * s2, 0.18, 0.0)
        rot[14] = (_v13_soft_knee(0.11), 0.0, 0.0)
        rot[17] = (_v13_soft_knee(0.11), 0.0, 0.0)

    elif clip_name == "Read":
        turn = max(0.0, math.sin(tau_u)) ** 3
        rot[1] = (0.05, 0.0, 0.0)
        rot[2] = (0.05, 0.0, 0.0)
        rot[3] = (0.14, 0.0, 0.0)
        rot[4] = (0.20 + 0.03 * s2, 0.05 * s1, 0.0)
        rot[6] = (-0.40, -0.22, 0.06)
        rot[7] = (-1.02, -0.20, 0.0)
        rot[10] = (-0.40 - 0.16 * turn, 0.22 - 0.16 * turn, -0.06)
        rot[11] = (-1.02 - 0.20 * turn, 0.20, 0.0)
        rot[14] = (_v13_soft_knee(0.11), 0.0, 0.0)
        rot[17] = (_v13_soft_knee(0.11), 0.0, 0.0)

    elif clip_name == "Handheld":
        tap = _softplus(s2)
        rot[1] = (0.04, 0.0, 0.0)
        rot[3] = (0.13, 0.0, 0.0)
        rot[4] = (0.18 + 0.035 * s1, -0.05 * c1, 0.0)
        rot[6] = (-0.36, -0.26, 0.06)
        rot[7] = (-1.08, -0.28, 0.0)
        rot[10] = (-0.44 - 0.07 * tap, 0.26, -0.06)
        rot[11] = (-1.18 - 0.10 * tap, 0.24, 0.0)
        rot[14] = (_v13_soft_knee(0.11), 0.0, 0.0)
        rot[17] = (_v13_soft_knee(0.11), 0.0, 0.0)

    elif clip_name == "Dance":
        root_off[1] = 0.036 * abs(s2) - 0.012
        root_off[0] = 0.042 * s1
        rot[0] = (0.03, 0.15 * s1, 0.06 * c1)
        rot[1] = (0.05 * c2, -0.12 * s1, -0.06 * s1)
        rot[2] = (-0.03, 0.15 * c1, 0.05 * s1)
        rot[4] = (0.04 * s2, -0.12 * s1, 0.06 * c1)
        rot[6] = (-0.42 + 0.40 * s1, -0.14, 0.34 + 0.22 * c1)
        rot[7] = (-1.00 + 0.30 * c2, 0.0, 0.0)
        rot[10] = (-0.42 - 0.40 * s1, 0.14, -0.34 - 0.22 * c1)
        rot[11] = (-1.00 - 0.30 * c2, 0.0, 0.0)
        rot[13] = (-0.32 * _softplus(s1) - 0.06, 0.0, 0.05)
        rot[14] = (_v13_soft_knee(0.18 + 0.42 * _softplus(s1)), 0.0, 0.0)
        rot[16] = (-0.32 * _softplus(-s1) - 0.06, 0.0, -0.05)
        rot[17] = (_v13_soft_knee(0.18 + 0.42 * _softplus(-s1)), 0.0, 0.0)

    return root_off, rot


def _solve_fk_skin(mesh: dict, root_off: np.ndarray, local_eulers: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Evaluate 19-joint FK hierarchy and apply Linear Blend Skinning to positions & normals."""
    bind_positions = mesh.get("bind_positions", BIND_POSITIONS)
    n_joints = len(JOINT_NAMES)
    world_mats = np.zeros((n_joints, 4, 4), dtype=np.float32)
    for j in range(n_joints):
        p = JOINT_PARENTS[j]
        local_m = np.eye(4, dtype=np.float32)
        local_m[:3, :3] = _euler_xyz_to_mat3(*local_eulers[j])
        if p < 0:
            local_m[:3, 3] = bind_positions[j] + root_off
            world_mats[j] = local_m
        else:
            local_m[:3, 3] = bind_positions[j] - bind_positions[p]
            world_mats[j] = world_mats[p] @ local_m

    skin_mats = world_mats.copy()
    for j in range(n_joints):
        inv_b = np.eye(4, dtype=np.float32)
        inv_b[:3, 3] = -bind_positions[j]
        skin_mats[j] = world_mats[j] @ inv_b

    pos = mesh["positions"]
    nrm = mesh["normals"]
    j_idx = mesh["joints"]
    w = mesh["weights"]

    v_mats = (
        skin_mats[j_idx[:, 0]] * w[:, 0, None, None]
        + skin_mats[j_idx[:, 1]] * w[:, 1, None, None]
        + skin_mats[j_idx[:, 2]] * w[:, 2, None, None]
        + skin_mats[j_idx[:, 3]] * w[:, 3, None, None]
    )
    pos_h = np.concatenate((pos, np.ones((len(pos), 1), dtype=np.float32)), axis=1)
    deformed_pos = np.einsum("vij,vj->vi", v_mats, pos_h)[:, :3]
    deformed_nrm = np.einsum("vij,vj->vi", v_mats[:, :3, :3], nrm)
    n_len = np.maximum(np.linalg.norm(deformed_nrm, axis=1, keepdims=True), 1e-8)
    deformed_nrm = (deformed_nrm / n_len).astype(np.float32)
    return deformed_pos.astype(np.float32), deformed_nrm


def encode_octahedral(normals: np.ndarray) -> np.ndarray:
    """Encode unit (N, 3) normals into octahedral [-1, 1]^2 (N, 2)."""
    nx = normals[:, 0]
    ny = normals[:, 1]
    nz = normals[:, 2]
    l1 = np.maximum(np.abs(nx) + np.abs(ny) + np.abs(nz), 1e-8)
    ox = nx / l1
    oy = ny / l1
    neg_z = nz < 0.0
    if np.any(neg_z):
        ox_flip = (1.0 - np.abs(oy[neg_z])) * np.where(ox[neg_z] >= 0.0, 1.0, -1.0)
        oy_flip = (1.0 - np.abs(ox[neg_z])) * np.where(oy[neg_z] >= 0.0, 1.0, -1.0)
        ox[neg_z] = ox_flip
        oy[neg_z] = oy_flip
    return np.stack((np.clip(ox, -1.0, 1.0), np.clip(oy, -1.0, 1.0)), axis=1).astype(np.float32)


def _dfd_r16g16b16a16_sfloat() -> bytes:
    header = struct.pack(
        "<IIHH4B4B8B",
        92, 0, 2, 88,
        1, 1, 1, 0,
        0, 0, 0, 0,
        8, 0, 0, 0, 0, 0, 0, 0,
    )
    samples = b"".join(
        struct.pack("<HBB4BII", 16 * i, 15, ch | 0xC0, 0, 0, 0, 0, 0xBF800000, 0x3F800000)
        for i, ch in enumerate((0, 1, 2, 15))
    )
    return header + samples


def _dfd_r8g8b8a8_snorm() -> bytes:
    header = struct.pack(
        "<IIHH4B4B8B",
        92, 0, 2, 88,
        1, 1, 1, 0,
        0, 0, 0, 0,
        4, 0, 0, 0, 0, 0, 0, 0,
    )
    lower_u32 = (-127) & 0xFFFFFFFF
    samples = b"".join(
        struct.pack("<HBB4BII", 8 * i, 7, ch | 0x40, 0, 0, 0, 0, lower_u32, 127)
        for i, ch in enumerate((0, 1, 2, 15))
    )
    return header + samples


def _aligned_kvd(level_count: int, dfd_len: int, writer: bytes) -> bytes:
    value = b"KTXwriter\0" + writer + b"\0"
    pad_4 = (-len(value)) % 4
    total_mod = (80 + 24 * level_count + dfd_len + 4 + len(value) + pad_4) % 16
    extra_nuls = (-total_mod) % 16
    value2 = value + (b"\x00" * extra_nuls)
    raw2 = struct.pack("<I", len(value2)) + value2
    raw2 += b"\x00" * ((-len(raw2)) % 4)
    return raw2


def _linear_to_srgb(c: np.ndarray) -> np.ndarray:
    c = np.clip(c, 0.0, 1.0)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * np.power(np.maximum(c, 1e-8), 1.0 / 2.4) - 0.055)


def _build_full_mip_chain_array(base: np.ndarray) -> list[np.ndarray]:
    """Generate full mip chain down to 1x1; preserve premultiplied RGB weighting on alpha edges."""
    levels = [base]
    cur = base.astype(np.float32)
    h, w = cur.shape[:2]
    while h > 1 or w > 1:
        nh = max(1, h // 2)
        nw = max(1, w // 2)
        h_crop = cur[: nh * 2 if h > 1 else 1, : nw * 2 if w > 1 else 1]
        fh = 2 if h > 1 else 1
        fw = 2 if w > 1 else 1
        blocks = h_crop.reshape(nh, fh, nw, fw, cur.shape[2])
        if base.dtype == np.uint8 and cur.shape[2] == 4:
            a = blocks[..., 3:4] / 255.0
            a_sum = a.sum(axis=(1, 3))
            rgb_num = (blocks[..., :3] * a).sum(axis=(1, 3))
            rgb_avg = np.where(a_sum > 1e-4, rgb_num / np.maximum(a_sum, 1e-4), blocks[..., :3].mean(axis=(1, 3)))
            a_avg = blocks[..., 3:4].mean(axis=(1, 3))
            down = np.concatenate((rgb_avg, a_avg), axis=2)
            levels.append(np.rint(np.clip(down, 0.0, 255.0)).astype(np.uint8))
        else:
            down = blocks.mean(axis=(1, 3))
            if base.dtype == np.float16:
                levels.append(down.astype("<f2"))
            elif base.dtype == np.uint16:
                levels.append(np.rint(np.clip(down, 0.0, 65535.0)).astype("<u2"))
            elif base.dtype == np.int8:
                levels.append(np.rint(np.clip(down, -127.0, 127.0)).astype(np.int8))
            else:
                levels.append(np.rint(np.clip(down, 0.0, 255.0)).astype(np.uint8))
        cur = down
        h, w = nh, nw
    return levels


def _render_billboard_impostor(mesh: dict, size: int = 256) -> list[np.ndarray]:
    """Render an sRGB-calibrated 8-view azimuthal impostor atlas (4x2 cells of 64x128).

    Projects [-0.45, 0.45] x [0.0, 1.75] into each 64x128 cell matching `build_impostor_quad_mesh`.
    """
    cols, rows = 4, 2
    cell_w, cell_h = size // cols, size // rows
    atlas = np.zeros((size, size, 4), dtype=np.uint8)

    pos = mesh["positions"]
    nrm = mesh["normals"]
    col_w = mesh["colors"]
    tris = mesh["triangles"]

    # Bright neutral-tintable linear PBR albedo palette (matches LOD2Vat before sRGB encoding)
    palette_lin = np.array(
        [
            [0.64, 0.44, 0.32],  # skin
            [0.36, 0.44, 0.50],  # primary outfit (tintable neutral slate)
            [0.24, 0.26, 0.30],  # secondary / trousers / hair
            [0.54, 0.38, 0.24],  # accent / boots
        ],
        dtype=np.float32,
    )
    v_lin = np.clip(col_w @ palette_lin, 0.0, 1.0)

    light = np.array([0.35, 0.78, 0.52], dtype=np.float32)
    light /= np.linalg.norm(light)

    for view_idx in range(8):
        ang = math.tau * (view_idx / 8.0)
        ca, sa = math.cos(ang), math.sin(ang)
        rx = pos[:, 0] * ca - pos[:, 2] * sa
        rz = pos[:, 0] * sa + pos[:, 2] * ca
        ry = pos[:, 1]

        nx_r = nrm[:, 0] * ca - nrm[:, 2] * sa
        nz_r = nrm[:, 0] * sa + nrm[:, 2] * ca
        ny_r = nrm[:, 1]

        px = (rx + 0.45) / 0.90 * (cell_w - 1)
        py = (1.0 - np.clip(ry / 1.75, 0.0, 1.0)) * (cell_h - 1)

        c_buf = np.zeros((cell_h, cell_w, 4), dtype=np.float32)
        z_buf = np.full((cell_h, cell_w), -1e9, dtype=np.float32)

        for t in tris:
            i0, i1, i2 = int(t[0]), int(t[1]), int(t[2])
            x0, y0 = float(px[i0]), float(py[i0])
            x1, y1 = float(px[i1]), float(py[i1])
            x2, y2 = float(px[i2]), float(py[i2])
            area = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0)
            if abs(area) < 1e-4:
                continue
            xmin = max(0, int(math.floor(min(x0, x1, x2))))
            xmax = min(cell_w - 1, int(math.ceil(max(x0, x1, x2))))
            ymin = max(0, int(math.floor(min(y0, y1, y2))))
            ymax = min(cell_h - 1, int(math.ceil(max(y0, y1, y2))))
            if xmax < xmin or ymax < ymin:
                continue
            inv_area = 1.0 / area
            for yy in range(ymin, ymax + 1):
                py_c = yy + 0.5
                for xx in range(xmin, xmax + 1):
                    px_c = xx + 0.5
                    w0 = ((x1 - px_c) * (y2 - py_c) - (y1 - py_c) * (x2 - px_c)) * inv_area
                    w1 = ((x2 - px_c) * (y0 - py_c) - (y2 - py_c) * (x0 - px_c)) * inv_area
                    w2 = 1.0 - w0 - w1
                    if w0 >= -0.01 and w1 >= -0.01 and w2 >= -0.01:
                        zz = float(w0 * rz[i0] + w1 * rz[i1] + w2 * rz[i2])
                        if zz > z_buf[yy, xx]:
                            z_buf[yy, xx] = zz
                            nn = np.array(
                                [
                                    w0 * nx_r[i0] + w1 * nx_r[i1] + w2 * nx_r[i2],
                                    w0 * ny_r[i0] + w1 * ny_r[i1] + w2 * ny_r[i2],
                                    w0 * nz_r[i0] + w1 * nz_r[i1] + w2 * nz_r[i2],
                                ],
                                dtype=np.float32,
                            )
                            nn /= max(float(np.linalg.norm(nn)), 1e-6)
                            hemi = 0.52 + 0.48 * max(0.0, float(nn[1]))
                            ndotl = max(0.15, float(np.dot(nn, light)))
                            albedo = w0 * v_lin[i0] + w1 * v_lin[i1] + w2 * v_lin[i2]
                            lin_rgb = np.clip(albedo * (0.42 * hemi + 0.78 * ndotl), 0.0, 1.0)
                            c_buf[yy, xx, :3] = _linear_to_srgb(lin_rgb)
                            c_buf[yy, xx, 3] = 1.0

        # Dilate RGB 2px into transparent border to prevent dark BC7/mipmap edge halos
        opaque = c_buf[..., 3] > 0.5
        rgb_pad = c_buf[..., :3].copy()
        for _ in range(2):
            cur_op = opaque.copy()
            for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1)):
                shifted_op = np.roll(cur_op, shift=(dy, dx), axis=(0, 1))
                shifted_rgb = np.roll(rgb_pad, shift=(dy, dx), axis=(0, 1))
                fill = (~opaque) & shifted_op
                if np.any(fill):
                    rgb_pad[fill] = shifted_rgb[fill]
                    opaque[fill] = True
        c_buf[..., :3] = rgb_pad

        cx_off = (view_idx % cols) * cell_w
        cy_off = (view_idx // cols) * cell_h
        atlas[cy_off : cy_off + cell_h, cx_off : cx_off + cell_w] = np.rint(
            np.clip(c_buf, 0.0, 1.0) * 255.0
        ).astype(np.uint8)

    return _build_full_mip_chain_array(atlas)


def bake_vat_assets(
    output_dir: Path,
    *,
    encode_billboard_bc7: bool = True,
    source_lod2: Path | None = None,
    attach_pbr_textures: bool | None = None,
) -> dict:
    """Bake cc0_human_v3_vat.glb, vat_pos.ktx2, vat_nrm.ktx2, billboard_impostor.ktx2, and vat_manifest.json."""
    output_dir = output_dir.resolve()
    output_dir.mkdir(parents=True, exist_ok=True)

    mesh = build_canonical_humanoid(source_lod2=source_lod2, target_tris=720)
    vertex_count = int(mesh["positions"].shape[0])
    triangle_count = int(mesh["triangles"].shape[0])

    glb_path = output_dir / VAT_MESH_FILENAME
    export_humanoid_glb(mesh, glb_path, attach_pbr_textures=attach_pbr_textures)

    clips_meta: list[dict] = []
    pos_rows: list[np.ndarray] = []
    nrm_rows: list[np.ndarray] = []
    start_row = 0

    l_foot_verts = np.where((mesh["joints"][:, 0] == 15) & (mesh["weights"][:, 0] > 0.4))[0]
    grounded_clips = {"Idle", "Walk", "Sit", "Work", "Carry", "Talk", "Wave", "Eat", "Limp", "Sing", "Read", "Handheld"}
    locomotion_clips = {"Walk", "Run", "Carry", "Limp", "Sport", "Dance"}

    for spec in CLIPS_SPEC:
        frame_count = int(spec["frame_count"])
        fps = float(spec["fps"])
        name = spec["name"]
        clip_pos_rows: list[np.ndarray] = []
        clip_nrm_rows: list[np.ndarray] = []
        foot_zs: list[float] = []
        for f_idx in range(frame_count):
            root_off, local_rot = _pose_frame(name, f_idx, frame_count)
            d_pos, d_nrm = _solve_fk_skin(mesh, root_off, local_rot)
            min_y = float(d_pos[:, 1].min())
            if name in grounded_clips:
                # Flush grounded contact at y = 0.001 m (zero mid-stride hover and zero floor sink).
                d_pos = d_pos.copy()
                d_pos[:, 1] += np.float32(0.001 - min_y)
            elif min_y < 0.001:
                d_pos = d_pos.copy()
                d_pos[:, 1] += np.float32(0.001 - min_y)
            if len(l_foot_verts) > 0:
                foot_zs.append(float(d_pos[l_foot_verts, 2].mean()))
            clip_pos_rows.append(d_pos)
            clip_nrm_rows.append(d_nrm)

        if name in locomotion_clips and len(foot_zs) >= 2:
            measured_stride_m = 2.0 * (max(foot_zs) - min(foot_zs))
            natural_speed_mps = round(measured_stride_m * (fps / float(frame_count)), 3)
            if name == "Dance":
                natural_speed_mps = 0.9
            elif name == "Sport":
                natural_speed_mps = max(natural_speed_mps, 1.8)
        else:
            natural_speed_mps = 0.0

        clips_meta.append(
            {
                "id": int(spec["id"]),
                "name": name,
                "start_row": start_row,
                "frame_count": frame_count,
                "fps": fps,
                "looping": bool(spec["looping"]),
                "natural_speed_mps": float(natural_speed_mps),
                "zero_limp": True,
            }
        )
        pos_rows.extend(clip_pos_rows)
        nrm_rows.extend(clip_nrm_rows)
        start_row += frame_count

    total_frames = start_row
    pos_grid = np.stack(pos_rows, axis=0)
    nrm_grid = np.stack(nrm_rows, axis=0)

    bbox_min = pos_grid.min(axis=(0, 1)).astype(np.float32) - np.float32(0.01)
    bbox_max = pos_grid.max(axis=(0, 1)).astype(np.float32) + np.float32(0.01)
    extent = np.maximum(bbox_max - bbox_min, 1e-4)

    norm_pos = np.clip((pos_grid - bbox_min[None, None, :]) / extent[None, None, :], 0.0, 1.0)
    pos_rgba16 = np.empty((total_frames, vertex_count, 4), dtype="<f2")
    pos_rgba16[..., :3] = norm_pos.astype("<f2")
    pos_rgba16[..., 3] = np.float16(1.0)

    pos_levels = [pos_rgba16]
    pos_dfd = _dfd_r16g16b16a16_sfloat()
    pos_kvd = _aligned_kvd(len(pos_levels), len(pos_dfd), b"Survival Lab bake_vat.py v3")
    pos_ktx2 = Ktx2Image(
        vk_format=VK_FORMAT_R16G16B16A16_SFLOAT,
        type_size=2,
        width=vertex_count,
        height=total_frames,
        depth=0,
        layer_count=0,
        face_count=1,
        supercompression=SUPERCOMPRESSION_ZSTD,
        dfd=pos_dfd,
        kvd=pos_kvd,
        sgd=b"",
        levels_raw=[np.ascontiguousarray(lvl).astype("<f2").tobytes() for lvl in pos_levels],
    )
    write_ktx2_image(output_dir / "vat_pos.ktx2", pos_ktx2, zstd_level=9)

    oct_flat = encode_octahedral(nrm_grid.reshape(-1, 3)).reshape(total_frames, vertex_count, 2)
    smooth_w = np.clip(mesh["weights"].max(axis=1), 0.0, 1.0)[None, :]
    nrm_rgba8s = np.empty((total_frames, vertex_count, 4), dtype=np.int8)
    nrm_rgba8s[..., 0] = np.rint(np.clip(oct_flat[..., 0], -1.0, 1.0) * 127.0).astype(np.int8)
    nrm_rgba8s[..., 1] = np.rint(np.clip(oct_flat[..., 1], -1.0, 1.0) * 127.0).astype(np.int8)
    nrm_rgba8s[..., 2] = np.rint(smooth_w * 127.0).astype(np.int8)
    nrm_rgba8s[..., 3] = 127

    nrm_levels = [nrm_rgba8s]
    nrm_dfd = _dfd_r8g8b8a8_snorm()
    nrm_kvd = _aligned_kvd(len(nrm_levels), len(nrm_dfd), b"Survival Lab bake_vat.py v3")
    nrm_ktx2 = Ktx2Image(
        vk_format=VK_FORMAT_R8G8B8A8_SNORM,
        type_size=1,
        width=vertex_count,
        height=total_frames,
        depth=0,
        layer_count=0,
        face_count=1,
        supercompression=SUPERCOMPRESSION_ZSTD,
        dfd=nrm_dfd,
        kvd=nrm_kvd,
        sgd=b"",
        levels_raw=[np.ascontiguousarray(lvl, dtype=np.int8).tobytes() for lvl in nrm_levels],
    )
    write_ktx2_image(output_dir / "vat_nrm.ktx2", nrm_ktx2, zstd_level=9)

    billboard_path = output_dir / "billboard_impostor.ktx2"
    billboard_levels = _render_billboard_impostor(mesh, size=256)
    if encode_billboard_bc7:
        batch_encode_raw_mips(
            [
                {
                    "format": "bc7-srgb",
                    "levels": billboard_levels,
                    "output": billboard_path,
                    "preserve_alpha": True,
                    "fast": True,
                    "writer": "Survival Lab bake_vat.py v3 billboard",
                }
            ],
            zstd_level=9,
        )
    else:
        from ktx2_io import write_ktx2

        write_ktx2(billboard_path, billboard_levels, srgb=True, zstd_level=9)

    manifest = {
        "schema_version": 1,
        "vertex_count": vertex_count,
        "triangle_count": triangle_count,
        "total_frames": total_frames,
        "vat_pos_file": "vat_pos.ktx2",
        "vat_pos_vk_format": VK_FORMAT_R16G16B16A16_SFLOAT,
        "vat_nrm_file": "vat_nrm.ktx2",
        "vat_nrm_vk_format": VK_FORMAT_R8G8B8A8_SNORM,
        "mesh_file": VAT_MESH_FILENAME,
        "billboard_file": "billboard_impostor.ktx2",
        "bbox_min": [round(float(x), 6) for x in bbox_min],
        "bbox_max": [round(float(x), 6) for x in bbox_max],
        "joint_names": JOINT_NAMES,
        "joint_parents": JOINT_PARENTS,
        "r_foot_driven_by": 18,
        "clips": clips_meta,
    }
    manifest_path = output_dir / "vat_manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return manifest


def main() -> int:
    default_out = REPO_ROOT / "assets" / "kits" / "characters"
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out-dir", type=Path, default=default_out)
    parser.add_argument("--source-lod2", type=Path, default=DEFAULT_SOURCE_LOD2)
    parser.add_argument("--no-bc7", action="store_true", help="Write RGBA8 billboard instead of BC7")
    args = parser.parse_args()
    manifest = bake_vat_assets(
        args.out_dir, encode_billboard_bc7=not args.no_bc7, source_lod2=args.source_lod2
    )
    print(
        f"[bake_vat] baked {manifest['mesh_file']}: {manifest['vertex_count']} verts, "
        f"{manifest['triangle_count']} tris, {len(manifest['joint_names'])} joints, "
        f"{len(manifest['clips'])} clips ({manifest['total_frames']} rows) -> {args.out_dir}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
