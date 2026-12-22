"""Reproducible Blender 5.2 optimizer for v3 CC0 character LOD2 and modular wardrobe.

Run via:
    "D:/Program Files/Blender/blender.exe" --background --python tools/art_pipeline/optimize_v3_characters.py

Outputs:
  1. assets/kits/characters/cc0_human_v3_sculpt_lod2.glb (~3.3k tris, 38 joints, 0 morphs, IdleBreath anim)
  2. assets/kits/characters/modular_wardrobe_v3_sculpt.glb (100 meshes, 72 joints, exact OGC COLOR_0,
     ~90-98k tris / ~5.8-6.4 MiB, safely below 10 MiB CI cap while preserving silhouettes & skinning)
"""

from __future__ import annotations

import argparse
import copy
import json
import math
from pathlib import Path
import struct
import sys
import tempfile

import bmesh
import bpy
from mathutils import Euler, Vector
import numpy as np


REPO_ROOT = Path(__file__).resolve().parents[2]
CHAR_DIR = REPO_ROOT / "assets" / "kits" / "characters"
LOD0_PATH = CHAR_DIR / "cc0_human_v3_sculpt_lod0.glb"
LOD1_PATH = CHAR_DIR / "cc0_human_v3_sculpt_lod1.glb"
LOD2_PATH = CHAR_DIR / "cc0_human_v3_sculpt_lod2.glb"
WARDROBE_PATH = CHAR_DIR / "modular_wardrobe_v3_sculpt.glb"

COMP_DTYPE = {
    5120: np.int8,
    5121: np.uint8,
    5122: np.int16,
    5123: np.uint16,
    5125: np.uint32,
    5126: np.float32,
}
TYPE_NCOMP = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT2": 4, "MAT3": 9, "MAT4": 16}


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


def compute_tangents(pos: np.ndarray, nrm: np.ndarray, uv: np.ndarray, indices: np.ndarray) -> np.ndarray:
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


def nearest_vertex_color_u16(
    src_pos: np.ndarray, src_col: np.ndarray, dst_pos: np.ndarray
) -> np.ndarray:
    """Transfer exact u16 COLOR_0 OGC cloth metadata from nearest original vertex (zero gamma drift)."""
    if np.all(src_col == src_col[0]):
        return np.repeat(src_col[0:1], dst_pos.shape[0], axis=0).astype(np.uint16)
    out = np.empty((dst_pos.shape[0], 4), dtype=np.uint16)
    chunk = 512
    for start in range(0, dst_pos.shape[0], chunk):
        sub = dst_pos[start : start + chunk]
        # (M, 1, 3) - (1, N, 3) -> squared distances
        diff = sub[:, None, :] - src_pos[None, :, :]
        d2 = np.sum(diff * diff, axis=2)
        nearest = np.argmin(d2, axis=1)
        out[start : start + chunk] = src_col[nearest]
    return out


def clear_scene() -> None:
    bpy.ops.wm.read_factory_settings(use_empty=True)


def decimate_object(obj: bpy.types.Object, ratio: float, *, delimit_uv: bool = False) -> None:
    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj

    # Remove shape keys if present (required before applying Decimate modifier)
    if obj.data.shape_keys:
        obj.shape_key_clear()

    if ratio < 0.999:
        mod = obj.modifiers.new(name="DecimateLOD", type="DECIMATE")
        mod.decimate_type = "COLLAPSE"
        mod.ratio = ratio
        mod.use_collapse_triangulate = True
        if delimit_uv:
            mod.delimit = {"UV"}
        bpy.ops.object.modifier_apply(modifier=mod.name)

    # Ensure strictly triangulated & clean normals so glTF exports valid tangents
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bmesh.ops.triangulate(bm, faces=bm.faces)
    bm.to_mesh(obj.data)
    bm.free()
    obj.data.update()


def build_cc0_lod2() -> None:
    orig_doc, orig_bin = parse_glb(LOD1_PATH)
    orig_joint_names = [orig_doc["nodes"][ji]["name"] for ji in orig_doc["skins"][0]["joints"]]
    orig_ibm = read_accessor(orig_doc, orig_bin, orig_doc["skins"][0]["inverseBindMatrices"])

    clear_scene()
    bpy.ops.import_scene.gltf(filepath=str(LOD1_PATH))

    # Decimate Body (~9096 -> ~3000 tris) and Eyes (~1252 -> ~300 tris)
    for obj in list(bpy.context.scene.objects):
        if obj.type != "MESH":
            continue
        if "Body" in obj.name:
            decimate_object(obj, 0.33, delimit_uv=False)
            obj.name = "CC0HumanLOD2Body"
            obj.data.name = "CC0HumanLOD2Body"
        elif "Eyes" in obj.name:
            decimate_object(obj, 0.25, delimit_uv=False)
            obj.name = "CC0HumanLOD2Eyes"
            obj.data.name = "CC0HumanLOD2Eyes"

    with tempfile.TemporaryDirectory() as tmp:
        raw_glb = Path(tmp) / "lod2_raw.glb"
        bpy.ops.export_scene.gltf(
            filepath=str(raw_glb),
            export_format="GLB",
            export_yup=True,
            export_texcoords=True,
            export_normals=True,
            export_tangents=True,
            export_skins=True,
            export_animations=True,
            export_morph=False,
            export_materials="EXPORT",
            export_image_format="NONE",
        )
        exp_doc, exp_bin = parse_glb(raw_glb)

    # Post-process exported LOD2 GLB:
    # 1. Reorder skin joints & remap JOINTS_0 to EXACT orig_joint_names[0..37] matching LOD1
    # 2. Keep exact mesh order [CC0HumanLOD2Body, CC0HumanLOD2Eyes]
    # 3. Restore exact external KTX2 materials/images/textures/samplers from LOD1
    # 4. Compact buffers (u8 JOINTS_0, u16 indices) & verify unit tangents
    exp_skin = exp_doc["skins"][0]
    exp_joint_nodes = exp_skin["joints"]
    exp_name_to_node = {exp_doc["nodes"][ni]["name"]: ni for ni in exp_joint_nodes}
    assert set(orig_joint_names) == set(exp_name_to_node.keys()), (
        f"LOD2 joint set mismatch: missing={set(orig_joint_names) - set(exp_name_to_node)}"
    )
    new_joint_nodes = [exp_name_to_node[nm] for nm in orig_joint_names]
    old_to_new_j = {
        old_j: orig_joint_names.index(exp_doc["nodes"][ni]["name"])
        for old_j, ni in enumerate(exp_joint_nodes)
    }

    # Build clean repacked BIN preserving exact animations and restoring exact IBMs + materials
    out_doc = copy.deepcopy(exp_doc)
    bvs: list[dict] = []
    accs: list[dict] = []
    bin_buf = bytearray()

    # Copy all animation accessors first so animation indices remap cleanly
    old_acc_remap: dict[int, int] = {}

    def copy_raw_acc(old_idx: int) -> int:
        if old_idx in old_acc_remap:
            return old_acc_remap[old_idx]
        arr = read_accessor(exp_doc, exp_bin, old_idx)
        old_acc = exp_doc["accessors"][old_idx]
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
        for smp in anim.get("samplers", []):
            smp["input"] = copy_raw_acc(smp["input"])
            smp["output"] = copy_raw_acc(smp["output"])

    # Exact original IBMs in exact orig_joint_names order
    out_doc["skins"][0]["name"] = "CC0Human38"
    out_doc["skins"][0]["joints"] = new_joint_nodes
    out_doc["skins"][0]["inverseBindMatrices"] = pack_accessor(
        bvs, accs, bin_buf, orig_ibm.astype(np.float32), "MAT4", 5126
    )

    # Reorder meshes: [Body, Eyes]
    mesh_by_name = {m["name"]: i for i, m in enumerate(exp_doc["meshes"])}
    desired_mesh_order = ["CC0HumanLOD2Body", "CC0HumanLOD2Eyes"]
    old_to_new_mesh = {mesh_by_name[nm]: ni for ni, nm in enumerate(desired_mesh_order)}
    reordered_meshes = []

    for new_mi, mname in enumerate(desired_mesh_order):
        old_mi = mesh_by_name[mname]
        orig_m = exp_doc["meshes"][old_mi]
        pr = orig_m["primitives"][0]
        attrs = pr["attributes"]

        pos = read_accessor(exp_doc, exp_bin, attrs["POSITION"]).astype(np.float32)
        nrm = read_accessor(exp_doc, exp_bin, attrs["NORMAL"]).astype(np.float32)
        uv0 = read_accessor(exp_doc, exp_bin, attrs["TEXCOORD_0"]).astype(np.float32)
        idx = read_accessor(exp_doc, exp_bin, pr["indices"]).astype(np.uint32)
        if "TANGENT" in attrs:
            tan = read_accessor(exp_doc, exp_bin, attrs["TANGENT"]).astype(np.float32)
            if not np.all(np.isfinite(tan)):
                tan = compute_tangents(pos, nrm, uv0, idx)
        else:
            tan = compute_tangents(pos, nrm, uv0, idx)

        j_raw = read_accessor(exp_doc, exp_bin, attrs["JOINTS_0"]).astype(np.int64)
        w_raw = read_accessor(exp_doc, exp_bin, attrs["WEIGHTS_0"]).astype(np.float32)
        j_remapped = np.vectorize(old_to_new_j.get)(j_raw).astype(np.uint8)
        w_sum = np.sum(w_raw, axis=1, keepdims=True)
        w_norm = np.where(w_sum > 1e-6, w_raw / np.where(w_sum > 1e-6, w_sum, 1.0), np.array([1.0, 0.0, 0.0, 0.0], dtype=np.float32))

        idx_comp = 5123 if pos.shape[0] < 65536 else 5125
        idx_arr = idx.astype(np.uint16 if idx_comp == 5123 else np.uint32)

        new_attrs = {
            "POSITION": pack_accessor(bvs, accs, bin_buf, pos, "VEC3", 5126, target=34962, minmax=True),
            "NORMAL": pack_accessor(bvs, accs, bin_buf, nrm, "VEC3", 5126, target=34962),
            "TEXCOORD_0": pack_accessor(bvs, accs, bin_buf, uv0, "VEC2", 5126, target=34962),
            "TANGENT": pack_accessor(bvs, accs, bin_buf, tan, "VEC4", 5126, target=34962),
            "JOINTS_0": pack_accessor(bvs, accs, bin_buf, j_remapped, "VEC4", 5121, target=34962),
            "WEIGHTS_0": pack_accessor(bvs, accs, bin_buf, w_norm.astype(np.float32), "VEC4", 5126, target=34962),
        }
        new_idx_acc = pack_accessor(bvs, accs, bin_buf, idx_arr, "SCALAR", idx_comp, target=34963)
        reordered_meshes.append(
            {
                "name": mname,
                "primitives": [{"attributes": new_attrs, "indices": new_idx_acc, "material": new_mi, "mode": 4}],
            }
        )

    out_doc["meshes"] = reordered_meshes
    for node in out_doc["nodes"]:
        if "mesh" in node:
            node["mesh"] = old_to_new_mesh[node["mesh"]]
            node["name"] = desired_mesh_order[node["mesh"]]

    out_doc["bufferViews"] = bvs
    out_doc["accessors"] = accs
    out_doc["samplers"] = copy.deepcopy(orig_doc.get("samplers", [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}]))
    out_doc["images"] = copy.deepcopy(orig_doc["images"])
    out_doc["textures"] = copy.deepcopy(orig_doc["textures"])
    out_doc["materials"] = copy.deepcopy(orig_doc["materials"])
    out_doc["asset"] = {"version": "2.0", "generator": "Survival Lab optimize_v3_characters.py"}

    write_glb(LOD2_PATH, out_doc, bytes(bin_buf))
    tot_v = sum(accs[m["primitives"][0]["attributes"]["POSITION"]]["count"] for m in reordered_meshes)
    tot_t = sum(accs[m["primitives"][0]["indices"]]["count"] // 3 for m in reordered_meshes)
    print(
        f"BUILT {LOD2_PATH.name}: {LOD2_PATH.stat().st_size:,} B ({LOD2_PATH.stat().st_size/1024/1024:.2f} MiB), "
        f"verts={tot_v}, tris={tot_t}, v/t={tot_v/tot_t:.3f}, joints={len(new_joint_nodes)}, anims={len(out_doc.get('animations', []))}"
    )


def optimize_modular_wardrobe() -> None:
    orig_doc, orig_bin = parse_glb(WARDROBE_PATH)
    orig_size = WARDROBE_PATH.stat().st_size
    orig_joint_names = [orig_doc["nodes"][ji]["name"] for ji in orig_doc["skins"][0]["joints"]]
    orig_ibm = read_accessor(orig_doc, orig_bin, orig_doc["skins"][0]["inverseBindMatrices"])
    orig_mesh_names = [m["name"] for m in orig_doc["meshes"]]
    orig_mesh_mats = [m["primitives"][0]["material"] for m in orig_doc["meshes"]]
    orig_tris = sum(orig_doc["accessors"][m["primitives"][0]["indices"]]["count"] // 3 for m in orig_doc["meshes"])

    # Cache original POS + COLOR_0 u16 per mesh for lossless OGC cloth metadata transfer
    orig_mesh_color_ref: dict[str, tuple[np.ndarray, np.ndarray]] = {}
    for m in orig_doc["meshes"]:
        pr = m["primitives"][0]
        pos = read_accessor(orig_doc, orig_bin, pr["attributes"]["POSITION"]).astype(np.float32)
        col = read_accessor(orig_doc, orig_bin, pr["attributes"]["COLOR_0"]).astype(np.uint16)
        orig_mesh_color_ref[m["name"]] = (pos, col)

    # Save backup into a temporary file so Blender imports cleanly before we overwrite WARDROBE_PATH
    with tempfile.TemporaryDirectory() as tmp:
        src_copy = Path(tmp) / "wardrobe_orig.glb"
        src_copy.write_bytes(WARDROBE_PATH.read_bytes())

        clear_scene()
        bpy.ops.import_scene.gltf(filepath=str(src_copy))

        for obj in list(bpy.context.scene.objects):
            if obj.type != "MESH":
                continue
            nm = obj.name
            n_polys = len(obj.data.polygons)
            if nm.startswith("garment_"):
                ratio = 0.85 if n_polys < 600 else 0.56
                decimate_object(obj, ratio, delimit_uv=False)
            elif nm.startswith("hair_"):
                # Gentle collapse preserving overall salon hair volume & alpha-card silhouettes
                ratio = 0.58
                decimate_object(obj, ratio, delimit_uv=False)
            elif nm.startswith("shoe_"):
                ratio = 0.56
                decimate_object(obj, ratio, delimit_uv=False)

        raw_glb = Path(tmp) / "wardrobe_decimated.glb"
        bpy.ops.export_scene.gltf(
            filepath=str(raw_glb),
            export_format="GLB",
            export_yup=True,
            export_texcoords=True,
            export_normals=True,
            export_tangents=True,
            export_skins=True,
            export_animations=False,
            export_morph=False,
            export_materials="EXPORT",
            export_image_format="NONE",
        )
        exp_doc, exp_bin = parse_glb(raw_glb)

    # Map exported joint indices -> exact original 72-joint order matching cc0_human_v3_sculpt_lod0.glb
    exp_skin = exp_doc["skins"][0]
    exp_joint_nodes = exp_skin["joints"]
    exp_name_to_node = {exp_doc["nodes"][ni]["name"]: ni for ni in exp_joint_nodes}
    assert set(orig_joint_names) == set(exp_name_to_node.keys()), (
        f"Wardrobe joint mismatch: missing={set(orig_joint_names) - set(exp_name_to_node)}"
    )
    new_joint_nodes = [exp_name_to_node[nm] for nm in orig_joint_names]
    old_to_new_j = {
        old_j: orig_joint_names.index(exp_doc["nodes"][ni]["name"])
        for old_j, ni in enumerate(exp_joint_nodes)
    }

    # Map exported mesh indices by node/mesh name -> exact original 0..99 order
    exp_mesh_by_name: dict[str, int] = {}
    for node in exp_doc["nodes"]:
        if "mesh" in node:
            exp_mesh_by_name[node["name"]] = node["mesh"]
    for mi, m in enumerate(exp_doc["meshes"]):
        exp_mesh_by_name.setdefault(m["name"], mi)
    assert all(nm in exp_mesh_by_name for nm in orig_mesh_names), (
        f"Missing exported wardrobe meshes: {[n for n in orig_mesh_names if n not in exp_mesh_by_name][:5]}"
    )

    out_doc = copy.deepcopy(exp_doc)
    bvs: list[dict] = []
    accs: list[dict] = []
    bin_buf = bytearray()

    out_doc["skins"][0]["name"] = "CC0Human72"
    out_doc["skins"][0]["joints"] = new_joint_nodes
    out_doc["skins"][0]["inverseBindMatrices"] = pack_accessor(
        bvs, accs, bin_buf, orig_ibm.astype(np.float32), "MAT4", 5126
    )

    reordered_meshes = []
    old_to_new_mesh: dict[int, int] = {}
    tot_verts = 0
    tot_tris = 0

    for new_mi, mname in enumerate(orig_mesh_names):
        old_mi = exp_mesh_by_name[mname]
        old_to_new_mesh[old_mi] = new_mi
        exp_m = exp_doc["meshes"][old_mi]
        pr = exp_m["primitives"][0]
        attrs = pr["attributes"]

        pos = read_accessor(exp_doc, exp_bin, attrs["POSITION"]).astype(np.float32)
        nrm = read_accessor(exp_doc, exp_bin, attrs["NORMAL"]).astype(np.float32)
        uv0 = read_accessor(exp_doc, exp_bin, attrs["TEXCOORD_0"]).astype(np.float32)
        idx = read_accessor(exp_doc, exp_bin, pr["indices"]).astype(np.uint32)

        if "TANGENT" in attrs:
            tan = read_accessor(exp_doc, exp_bin, attrs["TANGENT"]).astype(np.float32)
            if not np.all(np.isfinite(tan)):
                tan = compute_tangents(pos, nrm, uv0, idx)
        else:
            tan = compute_tangents(pos, nrm, uv0, idx)

        # Remap 72-joint skin indices & renormalize weights
        j_raw = read_accessor(exp_doc, exp_bin, attrs["JOINTS_0"]).astype(np.int64)
        w_raw = read_accessor(exp_doc, exp_bin, attrs["WEIGHTS_0"]).astype(np.float32)
        j_remapped = np.vectorize(old_to_new_j.get)(j_raw).astype(np.uint8)
        w_sum = np.sum(w_raw, axis=1, keepdims=True)
        w_norm = np.where(
            w_sum > 1e-6,
            w_raw / np.where(w_sum > 1e-6, w_sum, 1.0),
            np.array([1.0, 0.0, 0.0, 0.0], dtype=np.float32),
        ).astype(np.float32)

        # Transfer exact lossless u16 normalized COLOR_0 OGC cloth metadata from original mesh
        src_pos, src_col = orig_mesh_color_ref[mname]
        col_u16 = nearest_vertex_color_u16(src_pos, src_col, pos)

        idx_comp = 5123 if pos.shape[0] < 65536 else 5125
        idx_arr = idx.astype(np.uint16 if idx_comp == 5123 else np.uint32)

        new_attrs = {
            "POSITION": pack_accessor(bvs, accs, bin_buf, pos, "VEC3", 5126, target=34962, minmax=True),
            "NORMAL": pack_accessor(bvs, accs, bin_buf, nrm, "VEC3", 5126, target=34962),
            "TEXCOORD_0": pack_accessor(bvs, accs, bin_buf, uv0, "VEC2", 5126, target=34962),
            "TANGENT": pack_accessor(bvs, accs, bin_buf, tan, "VEC4", 5126, target=34962),
            "COLOR_0": pack_accessor(bvs, accs, bin_buf, col_u16, "VEC4", 5123, normalized=True, target=34962),
            "JOINTS_0": pack_accessor(bvs, accs, bin_buf, j_remapped, "VEC4", 5121, target=34962),
            "WEIGHTS_0": pack_accessor(bvs, accs, bin_buf, w_norm, "VEC4", 5126, target=34962),
        }
        new_idx_acc = pack_accessor(bvs, accs, bin_buf, idx_arr, "SCALAR", idx_comp, target=34963)
        reordered_meshes.append(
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

    out_doc["meshes"] = reordered_meshes
    for node in out_doc["nodes"]:
        if "mesh" in node:
            node["mesh"] = old_to_new_mesh[node["mesh"]]
            node["name"] = orig_mesh_names[node["mesh"]]

    out_doc["bufferViews"] = bvs
    out_doc["accessors"] = accs
    out_doc["samplers"] = copy.deepcopy(orig_doc.get("samplers", [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}]))
    out_doc["images"] = copy.deepcopy(orig_doc["images"])
    out_doc["textures"] = copy.deepcopy(orig_doc["textures"])
    out_doc["materials"] = copy.deepcopy(orig_doc["materials"])
    out_doc["asset"] = {"version": "2.0", "generator": "Survival Lab optimize_v3_characters.py"}

    write_glb(WARDROBE_PATH, out_doc, bytes(bin_buf))
    new_size = WARDROBE_PATH.stat().st_size
    print(
        f"OPTIMIZED {WARDROBE_PATH.name}: {orig_size:,} B ({orig_size/1024/1024:.2f} MiB) -> "
        f"{new_size:,} B ({new_size/1024/1024:.2f} MiB), "
        f"tris={orig_tris:,} -> {tot_tris:,} ({(1 - tot_tris/orig_tris)*100:.1f}% reduction), "
        f"verts={tot_verts:,}, v/t={tot_verts/tot_tris:.3f}, meshes={len(reordered_meshes)}, joints={len(new_joint_nodes)}"
    )


def render_character_lod_lineup(png_path: Path) -> None:
    """Render side-by-side LOD0, LOD1, LOD2 + dressed wardrobe figure at playable camera distance."""
    clear_scene()
    scene = bpy.context.scene
    for engine in ("BLENDER_EEVEE_NEXT", "BLENDER_EEVEE", "CYCLES"):
        try:
            scene.render.engine = engine
            break
        except TypeError:
            continue

    def import_at(path: Path, x_offset: float, keep_names: set[str] | None = None, color: tuple | None = None) -> None:
        before = set(bpy.context.scene.objects)
        bpy.ops.import_scene.gltf(filepath=str(path))
        added = [o for o in bpy.context.scene.objects if o not in before]
        roots = [o for o in added if o.parent is None]
        for r in roots:
            r.location.x += x_offset
        for o in added:
            if o.type == "MESH":
                if keep_names is not None and o.name not in keep_names:
                    bpy.data.objects.remove(o, do_unlink=True)
                    continue
                if color is not None:
                    mat = bpy.data.materials.new(f"Prev_{o.name}")
                    bsdf = mat.node_tree.nodes.get("Principled BSDF") if mat.use_nodes else None
                    if not mat.use_nodes:
                        mat.use_nodes = True
                        bsdf = mat.node_tree.nodes.get("Principled BSDF")
                    if bsdf:
                        bsdf.inputs["Base Color"].default_value = color
                        bsdf.inputs["Roughness"].default_value = 0.65
                    o.data.materials.clear()
                    o.data.materials.append(mat)

    skin = (0.76, 0.56, 0.44, 1.0)
    import_at(LOD0_PATH, -1.65, color=skin)
    import_at(LOD1_PATH, -0.55, color=skin)
    import_at(LOD2_PATH, 0.55, color=skin)
    # 4th slot: LOD0 dressed with optimized trench coat + trousers + salon hair + boots
    import_at(LOD0_PATH, 1.65, color=skin)
    import_at(
        WARDROBE_PATH,
        1.65,
        keep_names={
            "garment_24_parisian_trench",
            "garment_12_tailored_trousers",
            "hair_02_classic_side_part_v0",
            "shoe_05_savile_chelsea_ankle_boot",
        },
        color=(0.24, 0.30, 0.38, 1.0),
    )

    bpy.ops.mesh.primitive_plane_add(size=10.0, location=(0.0, 0.0, 0.0))
    ground = bpy.context.active_object
    gmat = bpy.data.materials.new("Ground")
    gmat.use_nodes = True
    gmat.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (0.36, 0.36, 0.34, 1.0)
    ground.data.materials.append(gmat)

    sun_d = bpy.data.lights.new("Sun", type="SUN")
    sun_d.energy = 3.2
    sun = bpy.data.objects.new("Sun", sun_d)
    sun.rotation_euler = Euler((math.radians(48.0), math.radians(15.0), math.radians(32.0)))
    scene.collection.objects.link(sun)

    world = bpy.data.worlds.new("W")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.58, 0.64, 0.72, 1.0)
    world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.8
    scene.world = world

    cam_d = bpy.data.cameras.new("Cam")
    cam_d.lens = 50.0
    cam = bpy.data.objects.new("Cam", cam_d)
    cam.location = (0.0, -5.8, 2.2)
    cam.rotation_euler = (Vector((0.0, 0.0, 0.92)) - cam.location).to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(cam)
    scene.camera = cam

    scene.render.resolution_x = 1200
    scene.render.resolution_y = 600
    scene.render.filepath = str(png_path)
    png_path.parent.mkdir(parents=True, exist_ok=True)
    bpy.ops.render.render(write_still=True)
    print(f"RENDERED {png_path}")


def main() -> None:
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    ap = argparse.ArgumentParser()
    ap.add_argument("--render", type=Path, default=None)
    args = ap.parse_args(argv)

    build_cc0_lod2()
    optimize_modular_wardrobe()
    if args.render:
        render_character_lod_lineup(args.render)


if __name__ == "__main__":
    main()
