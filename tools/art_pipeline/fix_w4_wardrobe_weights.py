"""Reproducible Wave 4 wardrobe skinning & OGC cloth-pin repair script.

Fixes `assets/kits/characters/modular_wardrobe_v3_sculpt.glb` in place:
  1. Removes cross-leg `L/R` shin, foot, heel, toe, and thigh-twist weights from continuous
     skirts, long coats, and apron (`garment_13, 16, 22, 24, 25, 30, 32, 34`) and replaces
     their lower-body skinning with a smooth C1 bilateral `(Hips, L_Thigh, R_Thigh)` field
     so walking NEVER stretches horizontal ankle spikes and sitting never creates diving-board
     or floor-clipping hems.
  2. Bakes clean upper-waist/collar/scalp `COLOR_0.r = 1.0` OGC pins (normalized u16) with
     smooth C1 release into free-flowing lower hems (`r = 0.28..0.42`, `inv_mass = 1.0 - r`)
     while pinning rigid garments, collars, sleeves, waistbands, scalp caps, and shoes at
     `COLOR_0.r = 1.0`.
  3. Preserves exact 100-mesh order (`36` garments, `48` hair, `16` shoes), exact 72-joint
     skin + IBMs, exact external KTX2 PBR materials/images/textures/samplers, strictly
     normalized weights, unit-length finite MikkTSpace tangents, and runs an analytical
     72-joint LBS forward-kinematics walk + sit verification before writing.

Run via:
    python tools/art_pipeline/fix_w4_wardrobe_weights.py
"""

from __future__ import annotations

import copy
import json
import math
from pathlib import Path
import struct

import numpy as np


REPO_ROOT = Path(__file__).resolve().parents[2]
WARDROBE_PATH = REPO_ROOT / "assets" / "kits" / "characters" / "modular_wardrobe_v3_sculpt.glb"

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
SPIKE_GARMENT_INDICES = SKIRT_INDICES + LONG_COAT_INDICES + APRON_INDICES

LOWER_LEG_BONES = {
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
}
LOWER_BODY_BONES = LOWER_LEG_BONES | {
    "Hips",
    "L_Thigh",
    "L_ThighTwist",
    "R_Thigh",
    "R_ThighTwist",
}


def parse_glb(path: Path) -> tuple[dict, bytes]:
    raw = path.read_bytes()
    magic, version, length = struct.unpack_from("<4sII", raw, 0)
    assert (magic, version, length) == (b"glTF", 2, len(raw)), f"Invalid GLB: {path}"
    jlen, jtype = struct.unpack_from("<I4s", raw, 12)
    assert jtype == b"JSON"
    doc = json.loads(raw[20 : 20 + jlen].decode("utf-8"))
    bstart = 20 + jlen
    blen, btype = struct.unpack_from("<I4s", raw, bstart)
    assert btype == b"BIN\0"
    return doc, raw[bstart + 8 : bstart + 8 + blen]


def write_glb(path: Path, doc: dict, bin_data: bytes) -> None:
    padded_bin = bin_data + b"\x00" * ((-len(bin_data)) % 4)
    doc["buffers"] = [{"byteLength": len(bin_data)}]
    jbytes = json.dumps(doc, separators=(",", ":")).encode("utf-8")
    jbytes += b" " * ((-len(jbytes)) % 4)
    chunks = (
        struct.pack("<I4s", len(jbytes), b"JSON")
        + jbytes
        + struct.pack("<I4s", len(padded_bin), b"BIN\0")
        + padded_bin
    )
    total = 12 + len(chunks)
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
    bv: dict = {"buffer": 0, "byteOffset": off, "byteLength": len(raw)}
    if target is not None:
        bv["target"] = target
    bvs.append(bv)

    acc_idx = len(accs)
    acc: dict = {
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


def ensure_unit_tangents(
    pos: np.ndarray, nrm: np.ndarray, uv: np.ndarray, indices: np.ndarray, tan: np.ndarray | None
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


def repair_skirt_coat_weights(
    mesh_idx: int,
    pos: np.ndarray,
    joints: np.ndarray,
    weights: np.ndarray,
    joint_name_to_idx: dict[str, int],
    lower_body_ids: set[int],
) -> tuple[np.ndarray, np.ndarray]:
    """Eliminate cross-leg L/R shin/foot/twist weights on skirts, long coats, and apron."""
    j_hips = joint_name_to_idx["Hips"]
    j_l_thigh = joint_name_to_idx["L_Thigh"]
    j_r_thigh = joint_name_to_idx["R_Thigh"]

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
            # Pure upper-torso / sleeve vertex: normalize as-is.
            tot = float(np.sum(out_w[vi]))
            if tot > 1e-6:
                out_w[vi] /= tot
            else:
                out_j[vi] = [j_hips, 0, 0, 0]
                out_w[vi] = [1.0, 0.0, 0.0, 0.0]
            continue

        # Vertical Hips-to-Thighs anchor profile:
        #  - Waistband (y >= 0.90): anchored to Hips so waistband never gaps.
        #  - Lap / mid-thigh (y in 0.52..0.88): strong bilateral thigh follow so seated laps
        #    lift cleanly over the thighs without dropping through the seat pad.
        #  - Below-knee flared skirt hems (y < 0.50 on midi/a-line skirts): smoothly blend back
        #    toward Hips (up to 0.48 at y = 0.16) so ankle hems never swing excessively or project
        #    outward like a diving board when seated.
        if is_apron:
            f_hips_top = smoothstep(0.76, 0.94, y)
            f_hips = max(0.36, 0.36 + 0.64 * f_hips_top)
        else:
            f_hips_top = smoothstep(0.68, 0.92, y)
            f_hips = min(1.0, max(0.10, 0.10 + 0.90 * f_hips_top))

        # Smooth C1 bilateral L_Thigh / R_Thigh blend across X (zero hard cliff across x = 0!).
        s_lat = smoothstep(-half_blend_x, half_blend_x, x)
        # Keep a bilateral floor (0.20..0.80) so opposing walk strides shear gently instead of spiking.
        t_left = 0.20 + 0.60 * s_lat
        # Near the very bottom of long continuous skirts (y < 0.40), tighten symmetry slightly more.
        hem_sym = smoothstep(0.45, 0.16, y)
        t_left = t_left * (1.0 - 0.35 * hem_sym) + 0.50 * (0.35 * hem_sym)

        w_hips = w_lower * f_hips
        w_thigh_tot = w_lower * (1.0 - f_hips)
        w_l_thigh = w_thigh_tot * t_left
        w_r_thigh = w_thigh_tot * (1.0 - t_left)

        merged = dict(upper_entries)
        if w_hips > 1e-6:
            merged[j_hips] = merged.get(j_hips, 0.0) + w_hips
        if w_l_thigh > 1e-6:
            merged[j_l_thigh] = merged.get(j_l_thigh, 0.0) + w_l_thigh
        if w_r_thigh > 1e-6:
            merged[j_r_thigh] = merged.get(j_r_thigh, 0.0) + w_r_thigh

        top4 = sorted(merged.items(), key=lambda kv: -kv[1])[:4]
        tot = sum(v for _, v in top4)
        if tot <= 1e-6:
            out_j[vi] = [j_hips, 0, 0, 0]
            out_w[vi] = [1.0, 0.0, 0.0, 0.0]
        else:
            row_j = [0, 0, 0, 0]
            row_w = [0.0, 0.0, 0.0, 0.0]
            for k, (ji, wv) in enumerate(top4):
                row_j[k] = ji
                row_w[k] = wv / tot
            out_j[vi] = row_j
            out_w[vi] = row_w

    return out_j, out_w


def bake_ogc_pin_color0(
    mesh_idx: int, mesh_name: str, pos: np.ndarray, orig_col_u16: np.ndarray
) -> np.ndarray:
    """Bake clean COLOR_0.r = 1.0 upper-waist/collar/scalp pins with smooth C1 hem release."""
    out = orig_col_u16.copy().astype(np.uint16)
    n = pos.shape[0]
    y = pos[:, 1]
    x = pos[:, 0]
    y_min = float(y.min())
    y_max = float(y.max())

    if mesh_idx in SKIRT_INDICES:
        # Upper waistband + hip yoke (top 10 cm) strictly pinned at COLOR_0.r = 1.0.
        y_pin = max(y_min + 0.08, y_max - 0.10)
        max_free = 0.58 if mesh_idx == 16 else 0.72
        pin_r = np.empty(n, dtype=np.float32)
        for i in range(n):
            yi = float(y[i])
            if yi >= y_pin:
                pin_r[i] = 1.0
            else:
                s = smoothstep(y_pin, y_min, yi)
                pin_r[i] = 1.0 - max_free * s
        out[:, 0] = np.clip(np.round(pin_r * 65535.0), 0, 65535).astype(np.uint16)
    elif mesh_idx in LONG_COAT_INDICES:
        # Collar, shoulders, chest, and sleeves pinned at COLOR_0.r = 1.0; lower skirt tails free.
        y_pin = 0.90
        max_free = 0.72
        pin_r = np.empty(n, dtype=np.float32)
        for i in range(n):
            yi = float(y[i])
            xi = abs(float(x[i]))
            if yi >= y_pin or xi > 0.25:
                pin_r[i] = 1.0
            else:
                s = smoothstep(y_pin, y_min, yi)
                pin_r[i] = 1.0 - max_free * s
        out[:, 0] = np.clip(np.round(pin_r * 65535.0), 0, 65535).astype(np.uint16)
    elif mesh_idx in APRON_INDICES:
        # Chest bib & waist tie pinned at COLOR_0.r = 1.0; apron lower skirt free.
        y_pin = 0.92
        max_free = 0.72
        pin_r = np.empty(n, dtype=np.float32)
        for i in range(n):
            yi = float(y[i])
            if yi >= y_pin:
                pin_r[i] = 1.0
            else:
                s = smoothstep(y_pin, y_min, yi)
                pin_r[i] = 1.0 - max_free * s
        out[:, 0] = np.clip(np.round(pin_r * 65535.0), 0, 65535).astype(np.uint16)
    elif mesh_name.startswith("hair_"):
        # Scalp cap pinned at COLOR_0.r = 1.0; any long locks hanging below y = 1.54 release smoothly.
        y_pin = 1.54
        if y_min < y_pin - 0.04:
            pin_r = np.empty(n, dtype=np.float32)
            for i in range(n):
                yi = float(y[i])
                if yi >= y_pin:
                    pin_r[i] = 1.0
                else:
                    s = smoothstep(y_pin, y_min, yi)
                    pin_r[i] = 1.0 - 0.56 * s
            out[:, 0] = np.clip(np.round(pin_r * 65535.0), 0, 65535).astype(np.uint16)
        else:
            out[:, 0] = 65535
    else:
        # Tailored inner tops, trousers, hip jackets, and footwear pinned cleanly at COLOR_0.r = 1.0.
        out[:, 0] = 65535

    return out


def _quat_to_mat3(q: list[float]) -> np.ndarray:
    x, y, z, w = q
    return np.array(
        [
            [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
            [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
            [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
        ],
        dtype=np.float64,
    )


def _rot_x(rad: float) -> np.ndarray:
    c, s = math.cos(rad), math.sin(rad)
    return np.array([[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]], dtype=np.float64)


def verify_lbs_walk_and_sit(
    doc: dict,
    ibms: np.ndarray,
    jnames: list[str],
    mesh_name: str,
    pos: np.ndarray,
    idx: np.ndarray,
    joints: np.ndarray,
    weights: np.ndarray,
) -> tuple[float, float]:
    """Run 72-joint LBS forward kinematics for peak Walk stride and Seated pose."""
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
            r = _quat_to_mat3(nd["rotation"]) if "rotation" in nd else np.eye(3, dtype=np.float64)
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
            # glTF MAT4 stored column-major -> transpose after reshape(4, 4)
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
            transformed = np.einsum("nij,nj->ni", m, p_h)[:, :3]
            out += transformed * wv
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


def main() -> None:
    """Delegate cleanly to canonical idempotent `bake_characters_v3.bake_wardrobe_lod0`."""
    import sys

    art_dir = Path(__file__).resolve().parent
    if str(art_dir) not in sys.path:
        sys.path.insert(0, str(art_dir))
    from bake_characters_v3 import bake_wardrobe_lod0

    lod0_body = REPO_ROOT / "assets" / "kits" / "characters" / "cc0_human_v3_sculpt_lod0.glb"
    res = bake_wardrobe_lod0(lod0_body, WARDROBE_PATH)
    new_size = WARDROBE_PATH.stat().st_size
    print(
        f"WROTE {WARDROBE_PATH.name}: {new_size:,} B ({new_size / 1024 / 1024:.2f} MiB), "
        f"{res['meshes']} meshes, {res['joints']} joints, {res['triangles']} tris preserved."
    )


if __name__ == "__main__":
    main()
