r"""Offline GLB bounding-box socket auditor for `assets/kits/fixture_catalog.json` (Report 15 §5).

Reads pure binary glTF 2.0 (`.glb`) chunks with zero third-party deps (only stdlib `json`,
`struct`, `math`, `pathlib`), traversing the default scene node hierarchy (including TRS and
4x4 node matrices) to compute exact world-space AABB `(min_x, min_y, min_z)` / `(max_x, max_y,
max_z)` in metres for tabletop/countertop/shelf fixtures and tabletop prop GLBs.

Usage:
    python tools/audit_fixture_sockets.py            # audit & verify <= 2.0 mm contact error
    python tools/audit_fixture_sockets.py --write    # refresh `surface_sockets` & `prop_bases`
"""
from __future__ import annotations

import argparse
import json
import math
import pathlib
import struct
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
MODELS_DIR = ROOT / "assets" / "kits" / "models"
CATALOG_PATH = ROOT / "assets" / "kits" / "fixture_catalog.json"

# Support furniture GLBs whose top planes host editorial micro-vignettes.
SUPPORT_SURFACES = [
    ("kitchen_peninsula", "kitchen129-peninsula.glb", "counter_top"),
    ("service_counter_oak", "service-counter-oak-doors.glb", "counter_top"),
    ("service_counter_sage", "service-counter-sage-drawers.glb", "counter_top"),
    ("oak_side_table", "oak-side-table.glb", "table_top"),
    ("focal_walnut_table", "focal-walnut-table.glb", "table_top"),
    ("focal_glass_table", "focal-glass-table.glb", "table_top"),
    ("round_dining_table", "home-activity-round-table.glb", "table_top"),
    ("trestle_table", "home-activity-trestle-table.glb", "table_top"),
]

# Tabletop/countertop decorative props grounded strictly onto `surface_y - base_min_y`.
TABLETOP_PROPS = [
    ("living_greenery", "living128-top-greenery.glb", "botanical"),
    ("living_reading", "living128-top-reading.glb", "editorial_stack"),
    ("living_stoneware", "living128-top-stoneware.glb", "ceramic"),
    ("bedroom_ceramic", "bedroom132-top-ceramic.glb", "ceramic"),
    ("bedroom_reading", "bedroom132-top-reading.glb", "editorial_stack"),
    ("place_setting", "home-activity-place-setting.glb", "dining"),
    ("service_carafe", "service-carafe.glb", "beverage"),
    ("guest_water_set", "guest-water-set.glb", "beverage"),
    ("preserves_tray", "preserves196-tray.glb", "pantry"),
    ("preserves_jar", "preserves196-jar.glb", "pantry"),
    ("workroom_ceramics", "workroom-table-ceramics.glb", "ceramic"),
    ("parlor_reading_lamp", "parlor-reading-lamp.glb", "lighting"),
    ("desk_lamp", "home-activity-desk-lamp.glb", "lighting"),
]

COMPONENT_FMT = {5120: "b", 5121: "B", 5122: "h", 5123: "H", 5125: "I", 5126: "f"}
TYPE_COUNT = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT2": 4, "MAT3": 9, "MAT4": 16}


def mat_ident() -> list[float]:
    return [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]


def mat_mul(a: list[float], b: list[float]) -> list[float]:
    # Column-major 4x4 multiplication (glTF convention).
    out = [0.0] * 16
    for c in range(4):
        for r in range(4):
            out[c * 4 + r] = sum(a[k * 4 + r] * b[c * 4 + k] for k in range(4))
    return out


def trs_to_mat(node: dict) -> list[float]:
    if "matrix" in node:
        return [float(v) for v in node["matrix"]]
    tx, ty, tz = [float(v) for v in node.get("translation", [0.0, 0.0, 0.0])]
    qx, qy, qz, qw = [float(v) for v in node.get("rotation", [0.0, 0.0, 0.0, 1.0])]
    sx, sy, sz = [float(v) for v in node.get("scale", [1.0, 1.0, 1.0])]
    xx, yy, zz = qx * qx, qy * qy, qz * qz
    xy, xz, yz = qx * qy, qx * qz, qy * qz
    wx, wy, wz = qw * qx, qw * qy, qw * qz
    return [
        (1.0 - 2.0 * (yy + zz)) * sx,
        2.0 * (xy + wz) * sx,
        2.0 * (xz - wy) * sx,
        0.0,
        2.0 * (xy - wz) * sy,
        (1.0 - 2.0 * (xx + zz)) * sy,
        2.0 * (yz + wx) * sy,
        0.0,
        2.0 * (xz + wy) * sz,
        2.0 * (yz - wx) * sz,
        (1.0 - 2.0 * (xx + yy)) * sz,
        0.0,
        tx,
        ty,
        tz,
        1.0,
    ]


def xform_point(m: list[float], p: tuple[float, float, float]) -> tuple[float, float, float]:
    x, y, z = p
    return (
        m[0] * x + m[4] * y + m[8] * z + m[12],
        m[1] * x + m[5] * y + m[9] * z + m[13],
        m[2] * x + m[6] * y + m[10] * z + m[14],
    )


def glb_world_aabb(path: pathlib.Path) -> tuple[list[float], list[float]]:
    raw = path.read_bytes()
    magic, version, _length = struct.unpack_from("<III", raw, 0)
    if magic != 0x46546C67 or version != 2:
        raise ValueError(f"{path.name}: not a glTF 2.0 binary")
    off = 12
    gltf = None
    bin_blob = b""
    while off + 8 <= len(raw):
        chunk_len, chunk_type = struct.unpack_from("<II", raw, off)
        data = raw[off + 8 : off + 8 + chunk_len]
        if chunk_type == 0x4E4F534A:
            gltf = json.loads(data.decode("utf-8"))
        elif chunk_type == 0x004E4942:
            bin_blob = data
        off += 8 + chunk_len
    if gltf is None:
        raise ValueError(f"{path.name}: missing JSON chunk")

    nodes = gltf.get("nodes", [])
    meshes = gltf.get("meshes", [])
    accessors = gltf.get("accessors", [])
    views = gltf.get("bufferViews", [])
    bmin = [math.inf, math.inf, math.inf]
    bmax = [-math.inf, -math.inf, -math.inf]

    def include_accessor(acc_idx: int, world_m: list[float]) -> None:
        acc = accessors[acc_idx]
        if "min" in acc and "max" in acc and len(acc["min"]) == 3 and len(acc["max"]) == 3:
            lo, hi = acc["min"], acc["max"]
            for ix in (0, 1):
                for iy in (0, 1):
                    for iz in (0, 1):
                        pt = xform_point(world_m, (lo[0] if ix == 0 else hi[0], lo[1] if iy == 0 else hi[1], lo[2] if iz == 0 else hi[2]))
                        for k in range(3):
                            bmin[k] = min(bmin[k], pt[k])
                            bmax[k] = max(bmax[k], pt[k])
            return
        bv = views[acc["bufferView"]]
        stride = bv.get("byteStride", 12)
        base = bv.get("byteOffset", 0) + acc.get("byteOffset", 0)
        fmt = "<" + COMPONENT_FMT[acc["componentType"]] * TYPE_COUNT[acc["type"]]
        for i in range(acc["count"]):
            v = struct.unpack_from(fmt, bin_blob, base + i * stride)
            pt = xform_point(world_m, (float(v[0]), float(v[1]), float(v[2])))
            for k in range(3):
                bmin[k] = min(bmin[k], pt[k])
                bmax[k] = max(bmax[k], pt[k])

    def visit(idx: int, parent_m: list[float]) -> None:
        node = nodes[idx]
        wm = mat_mul(parent_m, trs_to_mat(node))
        if "mesh" in node:
            for prim in meshes[node["mesh"]].get("primitives", []):
                pos = prim.get("attributes", {}).get("POSITION")
                if pos is not None:
                    include_accessor(pos, wm)
        for child in node.get("children", []):
            visit(child, wm)

    scenes = gltf.get("scenes", [])
    if scenes:
        roots = scenes[gltf.get("scene", 0)].get("nodes", [])
    else:
        roots = list(range(len(nodes)))
    for r in roots:
        visit(r, mat_ident())
    if not math.isfinite(bmin[0]):
        raise ValueError(f"{path.name}: empty vertex bounds")
    return [round(v, 4) for v in bmin], [round(v, 4) for v in bmax]


def build_records() -> tuple[list[dict], list[dict]]:
    supports = []
    for socket_id, filename, role in SUPPORT_SURFACES:
        p = MODELS_DIR / filename
        if not p.is_file():
            continue
        bmin, bmax = glb_world_aabb(p)
        cx = round(0.5 * (bmin[0] + bmax[0]), 4)
        cz = round(0.5 * (bmin[2] + bmax[2]), 4)
        hx = round(max(0.05, 0.5 * (bmax[0] - bmin[0]) - 0.06), 4)
        hz = round(max(0.05, 0.5 * (bmax[2] - bmin[2]) - 0.06), 4)
        supports.append(
            {
                "id": socket_id,
                "model": f"kits/models/{filename}",
                "role": role,
                "base_min_y_m": bmin[1],
                "socket_y_m": bmax[1],
                "center_xz_m": [cx, cz],
                "usable_half_xz_m": [hx, hz],
                "bounds_min_m": bmin,
                "bounds_max_m": bmax,
            }
        )
    props = []
    for prop_id, filename, tag in TABLETOP_PROPS:
        p = MODELS_DIR / filename
        if not p.is_file():
            continue
        bmin, bmax = glb_world_aabb(p)
        props.append(
            {
                "id": prop_id,
                "model": f"kits/models/{filename}",
                "tag": tag,
                "base_min_y_m": bmin[1],
                "height_m": round(bmax[1] - bmin[1], 4),
                "radius_xz_m": round(0.5 * math.hypot(bmax[0] - bmin[0], bmax[2] - bmin[2]), 4),
            }
        )
    return supports, props


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--write", action="store_true", help="Write measured sockets into fixture_catalog.json")
    ap.add_argument("--tol-mm", type=float, default=2.0, help="Max vertical contact drift in millimetres")
    args = ap.parse_args()

    catalog = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
    supports, props = build_records()
    if args.write:
        catalog["surface_sockets"] = supports
        catalog["prop_bases"] = props
        CATALOG_PATH.write_text(json.dumps(catalog, indent=2) + "\n", encoding="utf-8")
        print(f"WROTE {len(supports)} surface_sockets and {len(props)} prop_bases -> {CATALOG_PATH}")
        return 0

    tol_m = args.tol_mm / 1000.0
    cat_s = {e["id"]: e for e in catalog.get("surface_sockets", [])}
    cat_p = {e["id"]: e for e in catalog.get("prop_bases", [])}
    failures = []
    max_err_mm = 0.0
    for rec in supports:
        cur = cat_s.get(rec["id"])
        if cur is None:
            failures.append(f"missing surface_socket {rec['id']}")
            continue
        err = abs(float(cur["socket_y_m"]) - rec["socket_y_m"])
        max_err_mm = max(max_err_mm, err * 1000.0)
        if err > tol_m:
            failures.append(f"{rec['id']}: catalog={cur['socket_y_m']} actual={rec['socket_y_m']} ({err*1000:.2f} mm)")
    for rec in props:
        cur = cat_p.get(rec["id"])
        if cur is None:
            failures.append(f"missing prop_base {rec['id']}")
            continue
        err = abs(float(cur["base_min_y_m"]) - rec["base_min_y_m"])
        max_err_mm = max(max_err_mm, err * 1000.0)
        if err > tol_m:
            failures.append(f"{rec['id']}: catalog={cur['base_min_y_m']} actual={rec['base_min_y_m']} ({err*1000:.2f} mm)")
    if failures:
        for f in failures:
            print("FAIL:", f, file=sys.stderr)
        return 1
    print(f"PASS: {len(supports)} surface_sockets, {len(props)} prop_bases (max_vertical_err={max_err_mm:.2f} mm <= {args.tol_mm:.2f} mm)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
