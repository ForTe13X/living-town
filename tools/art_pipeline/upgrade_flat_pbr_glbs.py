"""Upgrade untextured/flat-material & UV0-less GLBs to full external KTX2 PBR + UV0 + TANGENT.

Geometry-preserving pass:
- Preserves all scenes, nodes, transforms, bounding boxes, vertex counts, vertex order,
  indices, skins, animations, morph targets, COLOR_0, alphaMode, doubleSided, and emissiveFactor.
- Safe for VAT-indexed meshes (humanoid_lod1.glb keeps exact 334 vertices / 640 triangles).
- Reuses existing mipmapped BC7/BC5 KTX2 textures under assets/kits/shared_pbr/ and
  assets/kits/characters/textures/ (zero RGBA8 bloat, zero embedded images, roughnessFactor=1.0).
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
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

# Explicit high-craft PBR rules for the 7 completely untextured GLBs (6 sku_archetypes + humanoid_lod1)
EXPLICIT_MATERIAL_MAP: dict[str, tuple[str, float | None, float, float]] = {
    # (shared_pbr_stem_or_char_rel, metallic_override_or_None_for_keep, normal_scale, occlusion_strength)
    "seasoned_cast_iron": ("bare-steel", 0.78, 0.75, 0.80),
    "brushed_tin": ("brushed-aluminum", 0.92, 0.60, 0.75),
    "brass_lid": ("brass", 0.88, 0.60, 0.75),
    "linen_cover": ("linen-fabric", 0.0, 0.75, 0.80),
    "cream_paper": ("matte-print", 0.0, 0.35, 0.65),
    "clear_jar_glass": ("porcelain", 0.0, 0.18, 0.40),
    "aged_brass_cap": ("brass", 0.86, 0.65, 0.75),
    "walnut_stopper": ("aged-wood", 0.0, 0.75, 0.80),
    "amber_crystal_glass": ("porcelain", 0.0, 0.20, 0.40),
    "dark_bottle_glass": ("porcelain", 0.0, 0.18, 0.40),
    "foil_capsule": ("brushed-aluminum", 0.85, 0.55, 0.70),
}

CYLINDRICAL_UV_GLBS = {
    "coffee_tin.glb",
    "spice_jar.glb",
    "whisky_decanter.glb",
    "wine_bottle.glb",
}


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
) -> int:
    # 4-byte align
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
    if include_minmax and arr.size > 0:
        acc["min"] = [float(x) for x in arr.min(axis=0).tolist()]
        acc["max"] = [float(x) for x in arr.max(axis=0).tolist()]
    accs.append(acc)
    return acc_idx


def compute_vertex_normals(pos: np.ndarray, indices: np.ndarray) -> np.ndarray:
    tris = indices.reshape(-1, 3)
    p0 = pos[tris[:, 0]]
    p1 = pos[tris[:, 1]]
    p2 = pos[tris[:, 2]]
    fn = np.cross(p1 - p0, p2 - p0)
    norms = np.zeros_like(pos, dtype=np.float64)
    np.add.at(norms, tris[:, 0], fn)
    np.add.at(norms, tris[:, 1], fn)
    np.add.at(norms, tris[:, 2], fn)
    lens = np.linalg.norm(norms, axis=1, keepdims=True)
    good = lens[:, 0] > 1e-10
    norms[good] /= lens[good]
    norms[~good] = np.array([0.0, 1.0, 0.0])
    return norms.astype(np.float32)


def compute_uv0(pos: np.ndarray, nrm: np.ndarray, glb_name: str) -> np.ndarray:
    """Compute clean deterministic UV0 without splitting vertices."""
    if glb_name in CYLINDRICAL_UV_GLBS:
        # Cylindrical mapping around Y-up axis with planar cap blend for top/bottom faces
        center_x = 0.5 * (pos[:, 0].min() + pos[:, 0].max())
        center_z = 0.5 * (pos[:, 2].min() + pos[:, 2].max())
        min_y = pos[:, 1].min()
        span_y = max(float(pos[:, 1].max() - min_y), 1e-4)
        span_r = max(float(max(pos[:, 0].max() - pos[:, 0].min(), pos[:, 2].max() - pos[:, 2].min())), 1e-4)

        dx = pos[:, 0] - center_x
        dz = pos[:, 2] - center_z
        ang = np.arctan2(dz, dx) / (2.0 * np.pi) + 0.5
        u = ang * 2.0
        v = (pos[:, 1] - min_y) / span_y

        cap_mask = np.abs(nrm[:, 1]) > 0.78
        u[cap_mask] = dx[cap_mask] / span_r + 0.5
        v[cap_mask] = dz[cap_mask] / span_r + 0.5
        return np.stack((u, v), axis=1).astype(np.float32)

    # Scale UV density sensibly based on primitive extent (~2-4 tiles per meter, normalized for small props)
    ext = np.maximum(pos.max(axis=0) - pos.min(axis=0), 1e-4)
    max_ext = float(ext.max())
    # Keep micro-texture frequency readable both on 15cm props and 12m vehicles
    uv_scale = 2.0 if max_ext >= 0.5 else (1.0 / max(max_ext, 0.05))

    ax = np.abs(nrm[:, 0])
    ay = np.abs(nrm[:, 1])
    az = np.abs(nrm[:, 2])

    u = np.empty(pos.shape[0], dtype=np.float32)
    v = np.empty(pos.shape[0], dtype=np.float32)

    y_dom = (ay >= ax) & (ay >= az)
    x_dom = (ax > ay) & (ax >= az)
    z_dom = ~(y_dom | x_dom)

    u[y_dom] = pos[y_dom, 0] * uv_scale
    v[y_dom] = pos[y_dom, 2] * uv_scale

    u[x_dom] = pos[x_dom, 2] * uv_scale
    v[x_dom] = pos[x_dom, 1] * uv_scale

    u[z_dom] = pos[z_dom, 0] * uv_scale
    v[z_dom] = pos[z_dom, 1] * uv_scale

    return np.stack((u, v), axis=1).astype(np.float32)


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

    # Weight by triangle area magnitude so tiny sliver triangles don't dominate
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

    # Gram-Schmidt orthogonalize
    dot_nt = np.sum(nf * tan1, axis=1, keepdims=True)
    t = tan1 - nf * dot_nt
    tlen = np.linalg.norm(t, axis=1, keepdims=True)

    # Safe deterministic tangent fallback for degenerate/zero-UV vertices
    bad = tlen[:, 0] < 1e-8
    if np.any(bad):
        nb = nf[bad]
        ref = np.where(np.abs(nb[:, 1:2]) < 0.9, np.array([0.0, 1.0, 0.0]), np.array([1.0, 0.0, 0.0]))
        fb = np.cross(ref, nb)
        fblen = np.linalg.norm(fb, axis=1, keepdims=True)
        fb /= np.maximum(fblen, 1e-8)
        t[bad] = fb
        tlen[bad] = 1.0
    t /= tlen

    # Handedness sign
    cross_nt = np.cross(nf, t)
    w = np.where(np.sum(cross_nt * tan2, axis=1) < 0.0, -1.0, 1.0)
    out = np.concatenate((t, w[:, None]), axis=1).astype(np.float32)
    return out


def classify_flat_material(mat: dict) -> tuple[str, float, float, float]:
    """Return (shared_pbr_stem, metallicFactor, normalScale, occlusionStrength)."""
    name = (mat.get("name") or "").strip()
    low = name.lower()
    pbr = mat.get("pbrMetallicRoughness", {})
    orig_met = float(pbr.get("metallicFactor", 0.0))
    orig_rough = float(pbr.get("roughnessFactor", 0.5))
    is_blend = mat.get("alphaMode") == "BLEND"
    has_em = bool(mat.get("emissiveFactor")) and any(float(c) > 0.0 for c in mat.get("emissiveFactor", []))

    if name in EXPLICIT_MATERIAL_MAP:
        stem, met_ovr, nscale, ostr = EXPLICIT_MATERIAL_MAP[name]
        return stem, (orig_met if met_ovr is None else met_ovr), nscale, ostr

    # 1. Mirrors & high-metallic bright alloys
    if any(k in low for k in ("mirror", "nickel", "silvered", "chrome", "foil", "brushed_tin")):
        return "brushed-aluminum", max(orig_met, 0.72), 0.28, 0.55

    # 2. Brass / bronze / copper
    if any(k in low for k in ("brass", "bronze")):
        return "brass", max(orig_met, 0.85), 0.60, 0.75
    if "copper" in low:
        return "copper", max(orig_met, 0.85), 0.60, 0.75

    # 3. Bare steel / clamp steel / cast iron (exclude iron glaze, iron red, ironstone, low-iron glass)
    if (
        any(k in low for k in ("clamp steel", "cast_iron", "blackened lamp arm", "galvaniz"))
        or (orig_met >= 0.48 and not any(k in low for k in ("glass", "glaz", "lens", "mirror")))
    ):
        return "bare-steel", orig_met, 0.70, 0.80

    # 4. Rubber / gaskets / belts / bedding
    if any(k in low for k in ("gasket", "rubber", "belt", "bedding", "tyre", "tire", "seal")):
        return "rubber", 0.0, 0.70, 0.80

    # 5. Unglazed clay / terracotta / pot foot
    if any(k in low for k in ("unglazed", "clay", "terracotta")):
        return "plaster", 0.0, 0.75, 0.80

    # 6. Hair / linen / cloth / fabric
    if any(k in low for k in ("hair", "linen", "fabric", "cloth")):
        return "linen-fabric", 0.0, 0.60, 0.75

    # 7. Wood / walnut (exclude "Smoked oak ... enamel and glazed surface")
    if any(k in low for k in ("walnut", "timber", "wood")) and "glaze" not in low and "enamel" not in low:
        return "aged-wood", 0.0, 0.72, 0.80

    # 8. Transparent / tinted / smoked glazing & glass panels
    if is_blend or any(k in low for k in ("glass", "glazing", "windscreen", "windshield", "skylight", "guard panel", "window")):
        # Very clean specular glass finish with subtle micro-normal variation; preserves BLEND & tint
        return "porcelain", 0.0, 0.14, 0.35

    # 9. Emissive / optical lenses, headlamps, taillamps, beacons, MFD screens, bulbs
    if has_em or any(k in low for k in ("headlamp", "taillamp", "marker", "nav_", "mfd_screen", "lens", "bulb", "diffuser", "reflector", "display")):
        return "porcelain", 0.0, 0.22, 0.45

    # 10. Ceramic glazes, fired enamel, porcelain, earthenware, teeth, tongue, preserves
    if any(k in low for k in ("glaze", "glazed", "enamel", "ceramic", "porcelain", "earthenware", "ironstone", "teeth", "tongue", "preserves", "pitcher", "dish", "keys")):
        return "porcelain", 0.0, 0.32, 0.65

    # 11. Matte dark mechanical clamps / frames / receiving screens / paper
    if any(k in low for k in ("paper", "card", "graphite", "frame", "clamp", "load cell", "screen", "recess")):
        if orig_rough >= 0.55:
            return "painted-metal", (1.0 if orig_met >= 0.12 else 0.0), 0.50, 0.75
        return "matte-print", 0.0, 0.40, 0.70

    # Fallback by original roughness/metallic
    if orig_met >= 0.5:
        return "bare-steel", orig_met, 0.65, 0.75
    if orig_rough >= 0.60:
        return "painted-metal", 0.0, 0.50, 0.75
    return "porcelain", 0.0, 0.30, 0.60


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

    # Prepare texture/image/sampler tables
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
        # Sanity check target exists on disk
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
        pbr["roughnessFactor"] = 1.0  # Mandatory: never double-multiply ARM roughness!
        mat["normalTexture"] = {"index": nrm_ti, "scale": float(nrm_scale)}
        mat["occlusionTexture"] = {"index": arm_ti, "strength": float(occ_strength)}
        upgraded_mats += 1

    # Determine which materials now have normalTexture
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

            if "NORMAL" in attrs:
                nrm = read_accessor(doc, bin_data, attrs["NORMAL"]).astype(np.float32)
            else:
                nrm = compute_vertex_normals(pos, indices)
                attrs["NORMAL"] = append_accessor(doc, bin_buf, nrm, "VEC3", 5126, 34962)
                added_nrm += 1

            if need_uv0:
                uv0 = compute_uv0(pos, nrm, path.name)
                attrs["TEXCOORD_0"] = append_accessor(doc, bin_buf, uv0, "VEC2", 5126, 34962)
                added_uv0 += 1
            else:
                uv0 = read_accessor(doc, bin_data, attrs["TEXCOORD_0"]).astype(np.float32)

            if need_tan:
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
