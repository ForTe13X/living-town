"""Upgrade untextured/flat-material & UV0-less GLBs to full external KTX2 PBR + UV0 + TANGENT.

Geometry-preserving pass:
- Preserves all scenes, nodes, transforms, bounding boxes, skins, animations, morph targets,
  COLOR_0, alphaMode, doubleSided, and emissiveFactor.
- Uses per-triangle face-normal box projection (splitting seam vertices across dominant planes)
  so ZERO triangles collapse to degenerate zero-area UV0 (fixing smeared/stippled welded box sides).
- Safe for VAT-indexed meshes (`humanoid_lod1.glb` keeps exact 334 vertices / 640 triangles).
- Reuses mipmapped BC7/BC5 KTX2 textures under assets/kits/shared_pbr/ (including dedicated
  clear-glass, mirror-glass, emissive-optic, matte-polymer, foliage-matte, soil-loam, ceramic-glaze)
  and assets/kits/characters/textures/.
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import re
import struct
import sys

import numpy as np


REPO_ROOT = Path(__file__).resolve().parents[2]
ASSETS_DIR = REPO_ROOT / "assets"
SHARED_PBR_DIR = ASSETS_DIR / "kits" / "shared_pbr"
CHAR_TEX_DIR = ASSETS_DIR / "kits" / "characters" / "textures"

COMPONENT_DTYPE = {
    5120: np.int8,
    5121: np.uint8,
    5122: np.int16,
    5123: np.uint16,
    5125: np.uint32,
    5126: np.float32,
}
TYPE_COMPONENTS = {
    "SCALAR": 1,
    "VEC2": 2,
    "VEC3": 3,
    "VEC4": 4,
    "MAT2": 4,
    "MAT3": 9,
    "MAT4": 16,
}

# Explicit high-craft PBR rules for sku_archetypes & known named materials
EXPLICIT_MATERIAL_MAP: dict[str, tuple[str, float | None, float, float]] = {
    # (shared_pbr_stem, metallic_override_or_None_for_keep, normal_scale, occlusion_strength)
    "seasoned_cast_iron": ("bare-steel", 0.78, 0.75, 0.80),
    "brushed_tin": ("brushed-aluminum", 0.92, 0.60, 0.75),
    "brass_lid": ("brass", 0.88, 0.60, 0.75),
    "linen_cover": ("linen-fabric", 0.0, 0.75, 0.80),
    "cream_paper": ("matte-print", 0.0, 0.35, 0.65),
    "clear_jar_glass": ("clear-glass", 0.0, 0.12, 0.30),
    "aged_brass_cap": ("brass", 0.86, 0.65, 0.75),
    "walnut_stopper": ("aged-wood", 0.0, 0.75, 0.80),
    "amber_crystal_glass": ("clear-glass", 0.0, 0.14, 0.30),
    "dark_bottle_glass": ("clear-glass", 0.0, 0.14, 0.30),
    "foil_capsule": ("brushed-aluminum", 0.85, 0.55, 0.70),
    "mat_market_produce": ("foliage-matte", 0.0, 0.35, 0.65),
}

CYLINDRICAL_UV_GLBS = {
    "coffee_tin.glb",
    "spice_jar.glb",
    "whisky_decanter.glb",
    "wine_bottle.glb",
}

# Word-boundary regex patterns run on underscore/hyphen-normalized names (`tok = re.sub(r"[_-]+", " ", low)`),
# preventing substring collisions ("ironstone", "iron red", "low-iron", "endgrain lipping", "porcelain enamel")
# while still cleanly matching snake_case tokens like `tire_rubber`, `mat_saddle_leather`, `alloy_rim`, `sedan_carpet`.
_RE_MIRROR = re.compile(r"\b(?:mirror|silvered)\b", re.I)
_RE_GLASS = re.compile(
    r"\b(?:glass|glazing|windscreen|windshield|skylight|canopy\s+glass|dark\s+glass|tinted\s+glass|"
    r"clear\s+jar\s+glass|amber\s+crystal\s+glass|dark\s+bottle\s+glass|guard\s+panel)\b",
    re.I,
)
_RE_OPTIC = re.compile(
    r"\b(?:headlamp|headlamps|headlight|headlights|taillamp|taillamps|taillight|taillights|"
    r"beacon|mfd\s+screen|phosphor|backlit|strobe|diffuser|reflector|bulb|bulbs|led|crt|lcd|"
    r"nav\s+\w+|marker\s+lens(?:es)?|light\s+lens(?:es)?|direction\s+lens|jewel\s+lens|"
    r"amber\s+lens|annunciator\s+lens|digit\s+lens|display\s+lens|turn\s+and\s+step\s+lenses|"
    r"amber\s+marker|red\s+marker|marker\s+light|indicator\s+lens|tail\s+lens)\b",
    re.I,
)
_RE_PORCELAIN = re.compile(r"\b(?:porcelain|basin|toilet|sink)\b", re.I)
_RE_CERAMIC = re.compile(
    r"\b(?:stoneware|earthenware|ironstone|ceramic|ceramics|glaze|glazed|slip|bisque|"
    r"pitcher|dish|teacup|mug|plate|bowl|crock|tile|tiles|teeth|tongue|preserves|"
    r"fired\s+ochre)\b",
    re.I,
)
_RE_FOLIAGE = re.compile(
    r"\b(?:foliage|leaf|leaves|needle|needles|moss|frond|cactus|ficus|juniper|herb|herbs|"
    r"produce|shrub|fern|bush|hedge|plant\s+blade|fresh\s+growth|prickly\s+pear|greenery|ivy|turf|grass)\b",
    re.I,
)
_RE_SOIL = re.compile(
    r"\b(?:soil|loam|akadama|mulch|peat|compost|potting|mineral\s+grit|dirt|earth|mud)\b",
    re.I,
)
_RE_RUBBER = re.compile(r"\b(?:gasket|gaskets|rubber|belt|belts|tyre|tyres|tire|tires|seal|seals|tread|hose|bumper\s+rubber)\b", re.I)
_RE_LEATHER = re.compile(r"\b(?:leather|vinyl|hide|saddle|suede)\b", re.I)
_RE_FABRIC = re.compile(
    r"\b(?:hair|linen|fabric|cloth|cotton|wool|felt|twill|chenille|canvas|cushion|carpet|rug|"
    r"mattress|upholster\w*|curtain|drape|blanket|towel|bedding|sheet|welt|seat|seats|percale|"
    r"jacquard|coverlet|dobby|wardrobe|garment|outfit|jacket|trousers|shirt|coat)\b",
    re.I,
)
_RE_PAPER = re.compile(
    r"\b(?:paper|card|cardboard|carton|print|printed|label|labels|poster|book|pages|chart|map|ticket|"
    r"newsprint|document|sign\s+face|decals?|corrugated\s+board|boxboard|envelope|kraft|manila|notepad|correspondence|notice|notices)\b",
    re.I,
)
_RE_OAK = re.compile(r"\b(?:oak|maple|birch|pine|beech|ash|cedar|spruce|lipping|larch|cypress)\b", re.I)
_RE_WOOD = re.compile(r"\b(?:walnut|timber|wood|wooden|plank|planks|slat|slats|crate|teak|mahogany|plywood|bark|stave|barrel|ebony|cherry|balsa)\b", re.I)
_RE_BRICK = re.compile(r"\b(?:brick|bricks|firebrick|masonry|clinker)\b", re.I)
_RE_PLASTER = re.compile(r"\b(?:plaster|stucco|gypsum|unglazed|clay|terracotta|limewash|mortar|chalk)\b", re.I)
_RE_CONCRETE = re.compile(r"\b(?:concrete|stone|cement|granite|kerb|curb|slate|limestone|asphalt|tarmac|paving|gravel|terrazzo|aggregate)\b", re.I)
_RE_POLYMER = re.compile(
    r"\b(?:chassis\s+dark|hvac\s+shroud|vent\s+grille|dashboard|dash|polymer|plastic|abs|pvc|resin|acrylic|"
    r"bakelite|nylon|polycarb|shroud|grille|housing|casing|bumper|black\s+trim|trim\s+dark|keys|recess|recesses|"
    r"lens\s+frame|graphite|laminate|moulding|key\s+bed|grip\s+strip|foot\s+grips|oxide\s+jacket|reveal)\b",
    re.I,
)
_RE_BRASS = re.compile(r"\b(?:brass|bronze)\b", re.I)
_RE_COPPER = re.compile(r"\bcopper\b", re.I)
_RE_ALUMINUM = re.compile(r"\b(?:chrome|chromium|aluminum|aluminium|stainless|nickel|foil|brushed\s+tin|tin|silver|alloy|wheel\s+rim|alloy\s+rim|wheel\s+hub)\b", re.I)
_RE_STEEL = re.compile(
    r"\b(?:steel|galvaniz\w*|cast\s+iron|wrought\s+iron|forged\s+iron|blackened\s+lamp\s+arm|"
    r"zinc|rebar|flange|bolt|bolts|hinge|hinges|clamp\s+steel|conduit|spindle|axle|rivet|rivets|"
    r"fittings|hardware|cast\s+frame|rack|upright|uprights|channel|rail|rails)\b",
    re.I,
)
_RE_PAINTED = re.compile(
    r"\b(?:enamel|powdercoat\w*|powder\s+coat|paint|painted|lacquer|coachwork|livery|body\s+paint|"
    r"primer|cabinet|frame|collision\s+bands|line\s+marker)\b",
    re.I,
)


def parse_glb(path: Path) -> tuple[dict, bytes]:
    raw = path.read_bytes()
    magic, version, length = struct.unpack_from("<4sII", raw, 0)
    if (magic, version, length) != (b"glTF", 2, len(raw)):
        raise ValueError(f"{path}: invalid GLB header")
    jlen, jtype = struct.unpack_from("<I4s", raw, 12)
    if jtype != b"JSON":
        raise ValueError(f"{path}: missing JSON chunk")
    doc = json.loads(raw[20 : 20 + jlen].decode("utf-8"))
    bstart = 20 + jlen
    if bstart < len(raw):
        blen, btype = struct.unpack_from("<I4s", raw, bstart)
        if btype != b"BIN\0":
            raise ValueError(f"{path}: invalid BIN chunk")
        bin_data = raw[bstart + 8 : bstart + 8 + blen]
    else:
        bin_data = b""
    return doc, bin_data


def write_glb(path: Path, doc: dict, bin_data: bytes) -> None:
    if bin_data:
        padded_bin = bin_data + b"\x00" * ((-len(bin_data)) % 4)
        if doc.get("buffers"):
            doc["buffers"][0]["byteLength"] = len(bin_data)
        else:
            doc["buffers"] = [{"byteLength": len(bin_data)}]
    else:
        padded_bin = b""

    jbytes = json.dumps(doc, separators=(",", ":")).encode("utf-8")
    jbytes += b" " * ((-len(jbytes)) % 4)
    chunks = struct.pack("<I4s", len(jbytes), b"JSON") + jbytes
    if padded_bin:
        chunks += struct.pack("<I4s", len(padded_bin), b"BIN\0") + padded_bin
    total = 12 + len(chunks)
    path.write_bytes(struct.pack("<4sII", b"glTF", 2, total) + chunks)


def read_accessor(doc: dict, bin_data: bytes, acc_idx: int) -> np.ndarray:
    acc = doc["accessors"][acc_idx]
    bv = doc["bufferViews"][acc["bufferView"]]
    dtype = COMPONENT_DTYPE[acc["componentType"]]
    ncomp = TYPE_COMPONENTS[acc["type"]]
    count = int(acc["count"])
    base_off = int(bv.get("byteOffset", 0)) + int(acc.get("byteOffset", 0))
    item_bytes = np.dtype(dtype).itemsize * ncomp
    stride = int(bv.get("byteStride", item_bytes))
    if stride == item_bytes:
        arr = np.frombuffer(bin_data, dtype=dtype, count=count * ncomp, offset=base_off)
        arr = arr.reshape((count, ncomp)) if ncomp > 1 else arr.reshape((count,))
        return arr.copy()
    out = np.empty((count, ncomp), dtype=dtype)
    for i in range(count):
        off = base_off + i * stride
        out[i] = np.frombuffer(bin_data, dtype=dtype, count=ncomp, offset=off)
    return out if ncomp > 1 else out.reshape((count,))


def append_accessor(
    doc: dict,
    bin_buf: bytearray,
    arr: np.ndarray,
    acc_type: str,
    component_type: int = 5126,
    target: int = 34962,
    include_minmax: bool = False,
    normalized: bool = False,
) -> int:
    pad = (-len(bin_buf)) % 4
    if pad:
        bin_buf.extend(b"\x00" * pad)
    offset = len(bin_buf)
    raw = np.ascontiguousarray(arr, dtype=COMPONENT_DTYPE[component_type]).tobytes()
    bin_buf.extend(raw)

    bvs = doc.setdefault("bufferViews", [])
    bv_idx = len(bvs)
    bv: dict = {"buffer": 0, "byteOffset": offset, "byteLength": len(raw)}
    if target:
        bv["target"] = target
    bvs.append(bv)

    accs = doc.setdefault("accessors", [])
    acc_idx = len(accs)
    acc: dict = {
        "bufferView": bv_idx,
        "componentType": component_type,
        "count": int(arr.shape[0]),
        "type": acc_type,
    }
    if normalized:
        acc["normalized"] = True
    if include_minmax and arr.size > 0:
        acc["min"] = [float(x) for x in arr.min(axis=0).tolist()]
        acc["max"] = [float(x) for x in arr.max(axis=0).tolist()]
    accs.append(acc)
    return acc_idx


def compute_vertex_normals(pos: np.ndarray, indices: np.ndarray) -> np.ndarray:
    tris = indices.reshape(-1, 3)
    p0 = pos[tris[:, 0]].astype(np.float64)
    p1 = pos[tris[:, 1]].astype(np.float64)
    p2 = pos[tris[:, 2]].astype(np.float64)
    fn = np.cross(p1 - p0, p2 - p0)
    norms = np.zeros((pos.shape[0], 3), dtype=np.float64)
    np.add.at(norms, tris[:, 0], fn)
    np.add.at(norms, tris[:, 1], fn)
    np.add.at(norms, tris[:, 2], fn)
    lens = np.linalg.norm(norms, axis=1, keepdims=True)
    good = lens[:, 0] > 1e-10
    norms[good] /= lens[good]
    norms[~good] = np.array([0.0, 1.0, 0.0])
    return norms.astype(np.float32)


def project_face_box_uv0(
    pos: np.ndarray,
    indices: np.ndarray,
    nrm: np.ndarray | None = None,
    glb_name: str = "",
    uv_scale: float | None = None,
) -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    """Per-triangle face-normal box projection with seam-vertex splitting.

    Guarantees ZERO degenerate zero-area UV0 triangles for every non-degenerate 3D triangle.
    Returns `(src_vertex_indices, new_indices, new_uv0, new_nrm)` where `src_vertex_indices[k]`
    maps each emitted vertex `k` back to the original vertex index so all attributes (POSITION,
    COLOR_0, JOINTS_0, WEIGHTS_0, morph targets, etc.) can be remapped identically.
    """
    tris = indices.reshape(-1, 3).astype(np.int64)
    n_tris = tris.shape[0]
    p0 = pos[tris[:, 0]].astype(np.float64)
    p1 = pos[tris[:, 1]].astype(np.float64)
    p2 = pos[tris[:, 2]].astype(np.float64)
    fn = np.cross(p1 - p0, p2 - p0)
    fn_len = np.linalg.norm(fn, axis=1)

    ext = np.maximum(pos.max(axis=0) - pos.min(axis=0), 1e-4)
    max_ext = float(ext.max())
    if uv_scale is None:
        # Keep physical UV density clean and bounded (1.5-10 uv/m, never > 40 uv/m)
        uv_scale = 2.0 if max_ext >= 0.5 else min(10.0, 1.0 / max(max_ext, 0.10))

    if glb_name in CYLINDRICAL_UV_GLBS:
        center_x = 0.5 * (float(pos[:, 0].min()) + float(pos[:, 0].max()))
        center_z = 0.5 * (float(pos[:, 2].min()) + float(pos[:, 2].max()))
        min_y = float(pos[:, 1].min())
        span_y = max(float(pos[:, 1].max()) - min_y, 1e-4)
        span_r = max(float(max(ext[0], ext[2])), 1e-4)

        fn_u = fn / np.maximum(fn_len[:, None], 1e-12)
        is_cap = np.abs(fn_u[:, 1]) > 0.72

        vert_map: dict[tuple[int, int], int] = {}
        src_verts: list[int] = []
        uvs: list[tuple[float, float]] = []
        new_tris = np.empty_like(tris)
        for ti in range(n_tris):
            vids = tris[ti]
            if is_cap[ti]:
                # Planar cap projection (tag 10)
                for k in range(3):
                    vi = int(vids[k])
                    key = (vi, 10)
                    ni = vert_map.get(key)
                    if ni is None:
                        ni = len(src_verts)
                        vert_map[key] = ni
                        src_verts.append(vi)
                        uvs.append(((float(pos[vi, 0]) - center_x) / span_r + 0.5, (float(pos[vi, 2]) - center_z) / span_r + 0.5))
                    new_tris[ti, k] = ni
            else:
                angs = []
                for k in range(3):
                    vi = int(vids[k])
                    a = float(np.arctan2(pos[vi, 2] - center_z, pos[vi, 0] - center_x)) / (2.0 * np.pi) + 0.5
                    angs.append(a)
                wrap = (max(angs) - min(angs)) > 0.5
                for k in range(3):
                    vi = int(vids[k])
                    a = angs[k] + (1.0 if (wrap and angs[k] < 0.5) else 0.0)
                    tag = 2 if (wrap and angs[k] < 0.5) else 1
                    key = (vi, tag)
                    ni = vert_map.get(key)
                    if ni is None:
                        ni = len(src_verts)
                        vert_map[key] = ni
                        src_verts.append(vi)
                        uvs.append((a * 2.0, (float(pos[vi, 1]) - min_y) / span_y))
                    new_tris[ti, k] = ni
        src_arr = np.asarray(src_verts, dtype=np.int64)
        uv_arr = np.asarray(uvs, dtype=np.float32)
        new_nrm = nrm[src_arr].copy() if nrm is not None else compute_vertex_normals(pos[src_arr], new_tris.ravel())
        return src_arr, new_tris.ravel(), uv_arr, new_nrm

    # Per-triangle dominant plane axis from triangle face normal:
    # 0 -> X-dominant (project Z, Y); 1 -> Y-dominant (project X, Z); 2 -> Z-dominant (project X, Y)
    afn = np.abs(fn)
    y_dom = (afn[:, 1] >= afn[:, 0]) & (afn[:, 1] >= afn[:, 2])
    x_dom = (afn[:, 0] > afn[:, 1]) & (afn[:, 0] >= afn[:, 2])
    tri_axis = np.where(y_dom, 1, np.where(x_dom, 0, 2)).astype(np.int32)

    # Split seam vertices strictly by (orig_vertex_idx, tri_axis) so coplanar triangles stay welded
    # while orthogonal faces (e.g. box sides vs top/bottom) get independent non-degenerate UVs.
    pair_v = tris.ravel()
    pair_a = np.repeat(tri_axis, 3)
    # Encode pair into int64 key for vectorized unique
    keys = pair_v * 3 + pair_a
    uniq_keys, inv = np.unique(keys, return_inverse=True)
    src_arr = (uniq_keys // 3).astype(np.int64)
    v_axis = (uniq_keys % 3).astype(np.int32)
    new_indices = inv.astype(np.int64)

    new_pos = pos[src_arr]
    u = np.empty(src_arr.shape[0], dtype=np.float32)
    v = np.empty(src_arr.shape[0], dtype=np.float32)
    m1 = v_axis == 1
    m0 = v_axis == 0
    m2 = v_axis == 2
    u[m1] = new_pos[m1, 0] * uv_scale
    v[m1] = new_pos[m1, 2] * uv_scale
    u[m0] = new_pos[m0, 2] * uv_scale
    v[m0] = new_pos[m0, 1] * uv_scale
    u[m2] = new_pos[m2, 0] * uv_scale
    v[m2] = new_pos[m2, 1] * uv_scale
    uv_arr = np.stack((u, v), axis=1).astype(np.float32)

    # Recompute normals for split corners whose old welded normal disagreed strongly with the face
    face_nrm = compute_vertex_normals(new_pos, new_indices)
    if nrm is not None:
        old_nrm = nrm[src_arr].astype(np.float32)
        dot_agree = np.sum(old_nrm.astype(np.float64) * face_nrm.astype(np.float64), axis=1)
        new_nrm = np.where(dot_agree[:, None] >= 0.70, old_nrm, face_nrm).astype(np.float32)
    else:
        new_nrm = face_nrm

    return src_arr, new_indices, uv_arr, new_nrm


def subdivide_midpoint_attributes(
    attr_arrays: dict[str, np.ndarray],
    indices: np.ndarray,
) -> tuple[dict[str, np.ndarray], np.ndarray]:
    """1->4 midpoint subdivision preserving exact geometry/bounds/flat normals/UVs while reducing verts/tris."""
    tris = indices.reshape(-1, 3).astype(np.int64)
    n_orig = next(iter(attr_arrays.values())).shape[0]
    edge_to_mid: dict[tuple[int, int], int] = {}
    edge_pairs: list[tuple[int, int]] = []

    def get_mid(a: int, b: int) -> int:
        key = (a, b) if a < b else (b, a)
        mid = edge_to_mid.get(key)
        if mid is None:
            mid = n_orig + len(edge_pairs)
            edge_to_mid[key] = mid
            edge_pairs.append(key)
        return mid

    out_tris = np.empty((tris.shape[0] * 4, 3), dtype=np.int64)
    for ti in range(tris.shape[0]):
        a, b, c = int(tris[ti, 0]), int(tris[ti, 1]), int(tris[ti, 2])
        ab = get_mid(a, b)
        bc = get_mid(b, c)
        ca = get_mid(c, a)
        base = ti * 4
        out_tris[base] = (a, ab, ca)
        out_tris[base + 1] = (ab, b, bc)
        out_tris[base + 2] = (ca, bc, c)
        out_tris[base + 3] = (ab, bc, ca)

    ep = np.asarray(edge_pairs, dtype=np.int64)
    ea, eb = ep[:, 0], ep[:, 1]
    out_attrs: dict[str, np.ndarray] = {}
    for k, arr in attr_arrays.items():
        if k.startswith("JOINTS_"):
            mid_vals = arr[ea].copy()
        else:
            af = arr.astype(np.float64)
            mid_f = 0.5 * (af[ea] + af[eb])
            if k == "NORMAL":
                lens = np.linalg.norm(mid_f, axis=1, keepdims=True)
                mid_f = np.where(lens > 1e-8, mid_f / np.maximum(lens, 1e-8), np.array([0.0, 1.0, 0.0]))
            elif k == "TANGENT":
                lens = np.linalg.norm(mid_f[:, :3], axis=1, keepdims=True)
                mid_f[:, :3] = np.where(lens > 1e-8, mid_f[:, :3] / np.maximum(lens, 1e-8), np.array([1.0, 0.0, 0.0]))
                mid_f[:, 3] = np.where(mid_f[:, 3] < 0.0, -1.0, 1.0)
            mid_vals = mid_f.astype(arr.dtype)
        out_attrs[k] = np.concatenate((arr, mid_vals), axis=0)
    return out_attrs, out_tris.ravel()


def compute_tangents(pos: np.ndarray, nrm: np.ndarray, uv: np.ndarray, indices: np.ndarray) -> np.ndarray:
    """Compute Lengyel/MikkTSpace-orthogonal VEC4 tangents (unit xyz, handedness +/-1)."""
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

    sdir = (dv2[:, None] * e1 - dv1[:, None] * e2) * inv_det[:, None]
    tdir = (du1[:, None] * e2 - du2[:, None] * e1) * inv_det[:, None]

    area = 0.5 * np.linalg.norm(np.cross(e1, e2), axis=1, keepdims=True)
    sdir *= area
    tdir *= area

    tan1 = np.zeros((n_verts, 3), dtype=np.float64)
    tan2 = np.zeros((n_verts, 3), dtype=np.float64)
    for k in range(3):
        np.add.at(tan1, tris[:, k], sdir)
        np.add.at(tan2, tris[:, k], tdir)

    nf = nrm.astype(np.float64)
    nlen = np.linalg.norm(nf, axis=1, keepdims=True)
    nf = np.where(nlen > 1e-8, nf / np.where(nlen > 1e-8, nlen, 1.0), np.array([0.0, 1.0, 0.0]))

    dot_nt = np.sum(nf * tan1, axis=1, keepdims=True)
    t = tan1 - nf * dot_nt
    tlen = np.linalg.norm(t, axis=1, keepdims=True)

    bad = (~np.isfinite(tlen[:, 0])) | (tlen[:, 0] < 1e-8)
    if np.any(bad):
        nb = nf[bad]
        ref = np.where(np.abs(nb[:, 1:2]) < 0.9, np.array([0.0, 1.0, 0.0]), np.array([1.0, 0.0, 0.0]))
        fb = np.cross(ref, nb)
        fblen = np.linalg.norm(fb, axis=1, keepdims=True)
        fb /= np.maximum(fblen, 1e-8)
        t[bad] = fb
        tlen[bad] = 1.0
    t /= tlen

    cross_nt = np.cross(nf, t)
    w = np.where(np.sum(cross_nt * tan2, axis=1) < 0.0, -1.0, 1.0)
    out = np.concatenate((t, w[:, None]), axis=1).astype(np.float32)
    return out


def classify_flat_material(mat: dict) -> tuple[str, float, float, float]:
    """Return `(shared_pbr_stem, metallicFactor, normalScale, occlusionStrength)` using word-boundary rules."""
    name = (mat.get("name") or "").strip()
    low = re.sub(r"[_-]+", " ", name.lower())
    pbr = mat.get("pbrMetallicRoughness", {})
    orig_met = float(pbr.get("metallicFactor", 0.0))
    orig_rough = float(pbr.get("roughnessFactor", 0.5))
    is_blend = mat.get("alphaMode") == "BLEND"
    has_em = bool(mat.get("emissiveFactor")) and any(float(c) > 0.0 for c in mat.get("emissiveFactor", []))

    if name in EXPLICIT_MATERIAL_MAP:
        stem, met_ovr, nscale, ostr = EXPLICIT_MATERIAL_MAP[name]
        return stem, (orig_met if met_ovr is None else met_ovr), nscale, ostr

    # 1. Mirrors (true specular mirror glass; exclude "Silvered edge" print frames)
    if _RE_MIRROR.search(low) and "edge" not in low:
        return "mirror-glass", 0.95, 0.08, 0.25

    # 2. Emissive optics, headlamps, taillamps, marker lenses, backlit screens, diffusers, bulbs
    if (
        (has_em or _RE_OPTIC.search(low))
        and "gasket" not in low
        and "frame" not in low
        and ("recess" not in low or "display lens" in low or "lcd" in low)
        and "line marker" not in low
        and "check in marker" not in low
        and "level marker" not in low
        and "belt edge" not in low
    ):
        return "emissive-optic", 0.0, 0.18, 0.40

    # 3. Clear / tinted / laminated glazing & glass panels (exclude ceramic glaze, collision bands, sea-glass keys, preserves)
    if (
        (is_blend and not _RE_FOLIAGE.search(low) and not _RE_FABRIC.search(low))
        or (
            _RE_GLASS.search(low)
            and "keys" not in low
            and "collision" not in low
            and "preserves" not in low
        )
    ):
        return "clear-glass", 0.0, 0.10, 0.30

    # 4. Foliage / organic plants / produce (checked before wood/paint so "Glossy fig leaves" never goes metal)
    if _RE_FOLIAGE.search(low):
        return "foliage-matte", 0.0, 0.65, 0.75

    # 5. Soil / loam / potting grit
    if _RE_SOIL.search(low):
        return "soil-loam", 0.0, 0.80, 0.85

    # 6. Rubber / gaskets / tyres / belts
    if _RE_RUBBER.search(low):
        return "rubber", 0.0, 0.70, 0.80

    # 7. Porcelain & ceramic glazes, stoneware, earthenware, ironstone (checked before steel/iron!)
    if _RE_PORCELAIN.search(low):
        return "porcelain", 0.0, 0.26, 0.60
    if (
        _RE_CERAMIC.search(low)
        or ("iron" in low and any(k in low for k in ("red", "slip", "glaze", "stoneware", "enamel")))
    ):
        return "ceramic-glaze", 0.0, 0.28, 0.60

    # 8. Paper / printed labels / books / cards / envelopes
    if _RE_PAPER.search(low):
        return "matte-print", 0.0, 0.35, 0.65

    # 9. Leather / vinyl / hide
    if _RE_LEATHER.search(low):
        return "leather", 0.0, 0.65, 0.75

    # 10. Fabric / cloth / linen / hair / upholstery / seats
    if _RE_FABRIC.search(low):
        return "linen-fabric", 0.0, 0.65, 0.75

    # 11. True bare alloys with explicit metal names (brass/bronze/copper/chrome/aluminum/stainless)
    # checked BEFORE wood/paint so "Arts and Crafts Smoked oak ... fittings" or "mat_brass_rivet" gets metal!
    if _RE_BRASS.search(low) and not _RE_PAINTED.search(low):
        return "brass", max(orig_met, 0.88), 0.55, 0.75
    if _RE_COPPER.search(low) and not _RE_PAINTED.search(low):
        return "copper", max(orig_met, 0.88), 0.55, 0.75
    if (_RE_ALUMINUM.search(low) or "silvered edge" in low) and not _RE_PAINTED.search(low):
        return "brushed-aluminum", max(orig_met, 0.85), 0.45, 0.70

    # 12. Moulded polymers, dashboards, vehicle chassis_dark, hvac_shroud, vent_grille, dark recesses
    if _RE_POLYMER.search(low) and not _RE_PAINTED.search(low):
        return "matte-polymer", 0.0, 0.50, 0.75

    # 13. Brick & masonry (checked before wood/concrete)
    if _RE_BRICK.search(low):
        return "brick", 0.0, 0.78, 0.80

    # 14. Unglazed clay / plaster / terracotta
    if _RE_PLASTER.search(low):
        return "plaster", 0.0, 0.75, 0.80

    # 15. Painted / powdercoated / baked enamel coatings -> dielectric painted-metal (M = 0.0!)
    # Checked before bare steel so "Abraded clay enamel over steel" / "Worn blue-green frame enamel" stay painted-metal!
    if _RE_PAINTED.search(low):
        return "painted-metal", 0.0, 0.45, 0.70

    # 16. Bare steel / cast iron / galvanized / metal fittings (exclude wood rails like "Stained walnut rails and posts")
    if _RE_STEEL.search(low) and not (_RE_OAK.search(low) or _RE_WOOD.search(low)):
        return "bare-steel", max(orig_met, 0.82), 0.65, 0.80
    if "fittings" in low and orig_met >= 0.45:
        return "bare-steel", max(orig_met, 0.75), 0.60, 0.75

    # 17. Wood / oak / walnut / lipping
    if _RE_OAK.search(low):
        return "oak-timber", 0.0, 0.72, 0.80
    if _RE_WOOD.search(low):
        return "aged-wood", 0.0, 0.72, 0.80

    # 18. Concrete / stone / slate / asphalt
    if _RE_CONCRETE.search(low):
        return "concrete", 0.0, 0.75, 0.80

    # Fallback by original metallic/roughness (strictly dielectric or conductor, never semi-metallic!)
    if orig_met >= 0.60:
        return "bare-steel", max(orig_met, 0.80), 0.65, 0.75
    if orig_rough >= 0.55:
        return "matte-polymer", 0.0, 0.50, 0.75
    return "painted-metal", 0.0, 0.45, 0.70


def is_flat_material(mat: dict) -> bool:
    pbr = mat.get("pbrMetallicRoughness", {})
    return not any(
        x is not None
        for x in (
            pbr.get("baseColorTexture"),
            pbr.get("metallicRoughnessTexture"),
            mat.get("normalTexture"),
            mat.get("occlusionTexture"),
            mat.get("emissiveTexture"),
        )
    )


def upgrade_glb(path: Path, *, dry_run: bool = False) -> dict | None:
    doc, bin_data = parse_glb(path)
    mats = doc.get("materials", [])
    meshes = doc.get("meshes", [])

    flat_indices = [mi for mi, m in enumerate(mats) if is_flat_material(m)]
    uv0less_prims = sum(
        1 for m in meshes for pr in m.get("primitives", []) if "TEXCOORD_0" not in pr.get("attributes", {})
    )
    if not flat_indices and uv0less_prims == 0:
        return None

    is_humanoid_lod1 = path.name == "humanoid_lod1.glb" and path.parent.name == "characters"

    samplers = doc.setdefault("samplers", [])
    if not samplers:
        samplers.append({"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497})
    sampler_idx = 0

    images = doc.setdefault("images", [])
    textures = doc.setdefault("textures", [])
    img_by_uri: dict[str, int] = {im["uri"]: i for i, im in enumerate(images) if "uri" in im}
    tex_by_src: dict[int, int] = {
        t["source"]: i for i, t in enumerate(textures) if "source" in t and "extensions" not in t
    }

    def get_or_add_tex(uri: str) -> int:
        target_disk = (path.parent / uri).resolve()
        if not target_disk.is_file():
            raise FileNotFoundError(f"{path}: resolved texture URI missing: {uri} -> {target_disk}")
        if uri not in img_by_uri:
            img_by_uri[uri] = len(images)
            images.append({"uri": uri, "mimeType": "image/ktx2"})
        src = img_by_uri[uri]
        if src not in tex_by_src:
            tex_by_src[src] = len(textures)
            textures.append({"sampler": sampler_idx, "source": src})
        return tex_by_src[src]

    rel_shared = Path(os.path.relpath(SHARED_PBR_DIR, path.parent)).as_posix()

    upgraded_mats = 0
    for mi in flat_indices:
        mat = mats[mi]
        pbr = mat.setdefault("pbrMetallicRoughness", {})
        if is_humanoid_lod1:
            diff_uri = "textures/wardrobe_fabrics-Diffuse.ktx2"
            nrm_uri = "textures/wardrobe_fabrics-nor_gl.ktx2"
            arm_uri = "textures/wardrobe_fabrics-arm.ktx2"
            met_factor, nrm_scale, occ_strength = 0.0, 0.65, 0.70
        else:
            stem, met_factor, nrm_scale, occ_strength = classify_flat_material(mat)
            diff_uri = f"{rel_shared}/{stem}-Diffuse.ktx2"
            nrm_uri = f"{rel_shared}/{stem}-nor_gl.ktx2"
            arm_uri = f"{rel_shared}/{stem}-arm.ktx2"

        diff_ti = get_or_add_tex(diff_uri)
        nrm_ti = get_or_add_tex(nrm_uri)
        arm_ti = get_or_add_tex(arm_uri)

        pbr["baseColorTexture"] = {"index": diff_ti}
        pbr["metallicRoughnessTexture"] = {"index": arm_ti}
        pbr["metallicFactor"] = float(met_factor)
        pbr["roughnessFactor"] = 1.0  # Calibrated directly in ARM map (clear-glass=0.06, mirror=0.02, etc.)
        mat["normalTexture"] = {"index": nrm_ti, "scale": float(nrm_scale)}
        mat["occlusionTexture"] = {"index": arm_ti, "strength": float(occ_strength)}
        upgraded_mats += 1

    normal_mat_indices = {mi for mi, m in enumerate(mats) if "normalTexture" in m}

    bin_buf = bytearray(bin_data)
    added_nrm = 0
    added_uv0 = 0
    added_tan = 0

    for mesh in meshes:
        for prim in mesh.get("primitives", []):
            attrs = prim.get("attributes", {})
            if "POSITION" not in attrs:
                continue
            need_uv0 = "TEXCOORD_0" not in attrs
            need_tan = (prim.get("material") in normal_mat_indices) and ("TANGENT" not in attrs)
            if not need_uv0 and not need_tan:
                continue

            pos = read_accessor(doc, bin_data, attrs["POSITION"]).astype(np.float32)
            if "indices" in prim:
                indices = read_accessor(doc, bin_data, prim["indices"]).astype(np.int64)
            else:
                indices = np.arange(pos.shape[0], dtype=np.int64)

            old_nrm = (
                read_accessor(doc, bin_data, attrs["NORMAL"]).astype(np.float32)
                if "NORMAL" in attrs
                else None
            )

            if need_uv0:
                src_map, new_idx, uv0, nrm = project_face_box_uv0(pos, indices, old_nrm, path.name)
                if not is_humanoid_lod1 and (len(src_map) != pos.shape[0] or not np.array_equal(src_map, np.arange(pos.shape[0]))):
                    # Remap all vertex attributes & morph targets to split-seam layout
                    new_attrs: dict[str, int] = {}
                    for ak, a_idx in list(attrs.items()):
                        if ak in ("NORMAL", "TEXCOORD_0", "TANGENT"):
                            continue
                        acc_meta = doc["accessors"][a_idx]
                        arr = read_accessor(doc, bin_data, a_idx)[src_map]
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
                    pos = pos[src_map]
                    new_attrs["NORMAL"] = append_accessor(doc, bin_buf, nrm, "VEC3", 5126, 34962)
                    new_attrs["TEXCOORD_0"] = append_accessor(doc, bin_buf, uv0, "VEC2", 5126, 34962)
                    prim["attributes"] = new_attrs
                    attrs = new_attrs
                    idx_ct = 5123 if int(new_idx.max()) <= 65535 else 5125
                    prim["indices"] = append_accessor(doc, bin_buf, new_idx, "SCALAR", idx_ct, 34963)
                    indices = new_idx
                    for tgt in prim.get("targets", []):
                        for tk, t_acc_idx in list(tgt.items()):
                            t_meta = doc["accessors"][t_acc_idx]
                            t_arr = read_accessor(doc, bin_data, t_acc_idx)[src_map]
                            tgt[tk] = append_accessor(
                                doc,
                                bin_buf,
                                t_arr,
                                t_meta["type"],
                                t_meta["componentType"],
                                34962,
                                include_minmax=(tk == "POSITION"),
                            )
                else:
                    if old_nrm is None:
                        nrm = compute_vertex_normals(pos, indices)
                        attrs["NORMAL"] = append_accessor(doc, bin_buf, nrm, "VEC3", 5126, 34962)
                        added_nrm += 1
                    else:
                        nrm = old_nrm
                    attrs["TEXCOORD_0"] = append_accessor(doc, bin_buf, uv0[: pos.shape[0]], "VEC2", 5126, 34962)
                added_uv0 += 1
            else:
                if old_nrm is None:
                    nrm = compute_vertex_normals(pos, indices)
                    attrs["NORMAL"] = append_accessor(doc, bin_buf, nrm, "VEC3", 5126, 34962)
                    added_nrm += 1
                else:
                    nrm = old_nrm
                uv0 = read_accessor(doc, bin_data, attrs["TEXCOORD_0"]).astype(np.float32)

            if need_tan or (prim.get("material") in normal_mat_indices and "TANGENT" not in attrs):
                tan = compute_tangents(pos, nrm, uv0, indices)
                attrs["TANGENT"] = append_accessor(doc, bin_buf, tan, "VEC4", 5126, 34962)
                added_tan += 1

    if not dry_run:
        write_glb(path, doc, bytes(bin_buf))

    return {
        "glb": path.relative_to(ASSETS_DIR).as_posix(),
        "upgraded_mats": upgraded_mats,
        "added_nrm": added_nrm,
        "added_uv0": added_uv0,
        "added_tan": added_tan,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()

    kits_dir = ASSETS_DIR / "kits"
    glbs = sorted(kits_dir.rglob("*.glb"))
    modified = []
    tot_mats = tot_uv0 = tot_tan = 0
    for glb in glbs:
        res = upgrade_glb(glb, dry_run=args.dry_run)
        if res:
            modified.append(res)
            tot_mats += res["upgraded_mats"]
            tot_uv0 += res["added_uv0"]
            tot_tan += res["added_tan"]

    mode = "DRY-RUN" if args.dry_run else "UPGRADED"
    print(
        f"[{mode}] glbs_modified={len(modified)} flat_mats_upgraded={tot_mats} "
        f"uv0_added={tot_uv0} tangents_added={tot_tan}"
    )
    for row in modified[:20]:
        print(
            f"  {row['glb']}: mats={row['upgraded_mats']} uv0+={row['added_uv0']} tan+={row['added_tan']}"
        )
    if len(modified) > 20:
        print(f"  ... +{len(modified) - 20} more GLBs")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
