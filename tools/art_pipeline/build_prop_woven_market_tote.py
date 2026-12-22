"""Reproducible Blender 5.2 builder for assets/kits/models/prop_woven_market_tote.glb.

Run via:
    "D:/Program Files/Blender/blender.exe" --background --python tools/art_pipeline/build_prop_woven_market_tote.py

Optional arguments after `--`:
    --out <glb_path>         Output GLB path (defaults to assets/kits/models/prop_woven_market_tote.glb)
    --render <png_path>      Optional Blender Cycles/EEVEE inspection render at hero + playable camera distance
"""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import struct
import sys

import bmesh
import bpy
from mathutils import Euler, Matrix, Vector


REPO_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_OUT = REPO_ROOT / "assets" / "kits" / "models" / "prop_woven_market_tote.glb"

# External KTX2 PBR material bindings (relative to assets/kits/models/)
MATERIAL_SPECS: dict[str, dict] = {
    "mat_woven_willow": {
        "stem": "rural-golden-straw",
        "baseColorFactor": [0.94, 0.80, 0.54, 1.0],
        "metallicFactor": 0.0,
        "roughnessFactor": 1.0,
        "normalScale": 0.90,
        "occlusionStrength": 0.85,
        "doubleSided": False,
        "preview_rgb": (0.76, 0.58, 0.30, 1.0),
        "preview_rough": 0.78,
        "preview_metal": 0.0,
    },
    "mat_saddle_leather": {
        "stem": "leather",
        "baseColorFactor": [0.34, 0.15, 0.065, 1.0],
        "metallicFactor": 0.0,
        "roughnessFactor": 1.0,
        "normalScale": 0.75,
        "occlusionStrength": 0.80,
        "doubleSided": False,
        "preview_rgb": (0.34, 0.15, 0.065, 1.0),
        "preview_rough": 0.54,
        "preview_metal": 0.0,
    },
    "mat_brass_rivet": {
        "stem": "brass",
        "baseColorFactor": [0.82, 0.62, 0.25, 1.0],
        "metallicFactor": 1.0,
        "roughnessFactor": 1.0,
        "normalScale": 0.55,
        "occlusionStrength": 0.75,
        "doubleSided": False,
        "preview_rgb": (0.82, 0.62, 0.25, 1.0),
        "preview_rough": 0.30,
        "preview_metal": 1.0,
    },
    "mat_linen_liner": {
        "stem": "linen-fabric",
        "baseColorFactor": [0.90, 0.84, 0.72, 1.0],
        "metallicFactor": 0.0,
        "roughnessFactor": 1.0,
        "normalScale": 0.70,
        "occlusionStrength": 0.80,
        "doubleSided": True,
        "preview_rgb": (0.88, 0.82, 0.70, 1.0),
        "preview_rough": 0.88,
        "preview_metal": 0.0,
    },
    "mat_baguette_crust": {
        "stem": "v53-glazed-pastry-crust",
        "baseColorFactor": [0.95, 0.78, 0.50, 1.0],
        "metallicFactor": 0.0,
        "roughnessFactor": 1.0,
        "normalScale": 0.85,
        "occlusionStrength": 0.80,
        "doubleSided": False,
        "preview_rgb": (0.64, 0.36, 0.12, 1.0),
        "preview_rough": 0.62,
        "preview_metal": 0.0,
    },
    "mat_market_produce": {
        "stem": "porcelain",
        "baseColorFactor": [0.68, 0.085, 0.055, 1.0],
        "metallicFactor": 0.0,
        "roughnessFactor": 1.0,
        "normalScale": 0.30,
        "occlusionStrength": 0.65,
        "doubleSided": False,
        "preview_rgb": (0.68, 0.085, 0.055, 1.0),
        "preview_rough": 0.24,
        "preview_metal": 0.0,
    },
    "mat_market_herbs": {
        "stem": "v53-linden-leaf-cluster",
        "baseColorFactor": [0.46, 0.72, 0.28, 1.0],
        "metallicFactor": 0.0,
        "roughnessFactor": 1.0,
        "normalScale": 0.80,
        "occlusionStrength": 0.80,
        "doubleSided": True,
        "preview_rgb": (0.20, 0.48, 0.14, 1.0),
        "preview_rough": 0.60,
        "preview_metal": 0.0,
    },
}


def clear_scene() -> None:
    bpy.ops.wm.read_factory_settings(use_empty=True)


def make_material(name: str) -> bpy.types.Material:
    spec = MATERIAL_SPECS[name]
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    if bsdf:
        bsdf.inputs["Base Color"].default_value = spec["preview_rgb"]
        bsdf.inputs["Roughness"].default_value = spec["preview_rough"]
        bsdf.inputs["Metallic"].default_value = spec["preview_metal"]
    return mat


def squircle_point(theta: float, rx: float, ry: float, p: float = 3.2) -> tuple[float, float]:
    c = math.cos(theta)
    s = math.sin(theta)
    sx = math.copysign(abs(c) ** (2.0 / p), c)
    sy = math.copysign(abs(s) ** (2.0 / p), s)
    return rx * sx, ry * sy


def add_lofted_ring_shell(
    bm: bmesh.types.BMesh,
    rings: list[tuple[float, float, float, float, float]],
    n_seg: int,
    mat_idx: int,
    *,
    cap_bottom: bool = False,
    cap_top: bool = False,
    weave_amp: float = 0.0,
    uv_scale: tuple[float, float] = (3.0, 2.0),
) -> None:
    """Create a lofted squircle shell from rings of (z, rx, ry, p, v_coord)."""
    uv_layer = bm.loops.layers.uv.verify()
    ring_verts: list[list[bmesh.types.BMVert]] = []
    for ri, (z, rx, ry, p, _v) in enumerate(rings):
        verts = []
        for si in range(n_seg):
            th = (2.0 * math.pi * si) / n_seg
            x, y = squircle_point(th, rx, ry, p)
            if weave_amp > 0.0:
                phase = 1.0 if ((si + ri) % 2 == 0) else -1.0
                rlen = max(math.hypot(x, y), 1e-5)
                x += (x / rlen) * weave_amp * phase
                y += (y / rlen) * weave_amp * phase
            verts.append(bm.verts.new((x, y, z)))
        ring_verts.append(verts)

    for ri in range(len(rings) - 1):
        v0 = rings[ri][4] * uv_scale[1]
        v1 = rings[ri + 1][4] * uv_scale[1]
        r_a = ring_verts[ri]
        r_b = ring_verts[ri + 1]
        for si in range(n_seg):
            sn = (si + 1) % n_seg
            u0 = (si / n_seg) * uv_scale[0]
            u1 = ((si + 1) / n_seg) * uv_scale[0]
            f = bm.faces.new((r_a[si], r_a[sn], r_b[sn], r_b[si]))
            f.material_index = mat_idx
            f.smooth = True
            uvs = ((u0, v0), (u1, v0), (u1, v1), (u0, v1))
            for loop, uv in zip(f.loops, uvs):
                loop[uv_layer].uv = uv

    if cap_bottom:
        z0, rx0, ry0, _, _ = rings[0]
        center = bm.verts.new((0.0, 0.0, z0))
        r0 = ring_verts[0]
        for si in range(n_seg):
            sn = (si + 1) % n_seg
            f = bm.faces.new((center, r0[sn], r0[si]))
            f.material_index = mat_idx
            f.smooth = False
            for loop in f.loops:
                vx, vy = loop.vert.co.x, loop.vert.co.y
                loop[uv_layer].uv = (vx * 3.0 + 0.5, vy * 3.0 + 0.5)

    if cap_top:
        zt, _, _, _, _ = rings[-1]
        center = bm.verts.new((0.0, 0.0, zt))
        rt = ring_verts[-1]
        for si in range(n_seg):
            sn = (si + 1) % n_seg
            f = bm.faces.new((center, rt[si], rt[sn]))
            f.material_index = mat_idx
            f.smooth = False
            for loop in f.loops:
                vx, vy = loop.vert.co.x, loop.vert.co.y
                loop[uv_layer].uv = (vx * 3.0 + 0.5, vy * 3.0 + 0.5)


def add_swept_tube(
    bm: bmesh.types.BMesh,
    points: list[Vector],
    rx: float,
    ry: float,
    n_profile: int,
    mat_idx: int,
    *,
    closed: bool = False,
    cap_ends: bool = True,
    u_repeat: float = 3.0,
) -> None:
    """Sweep an elliptical cross-section along a 3D polyline."""
    uv_layer = bm.loops.layers.uv.verify()
    n_pts = len(points)
    rings: list[list[bmesh.types.BMVert]] = []
    arc_lens = [0.0]
    for i in range(1, n_pts):
        arc_lens.append(arc_lens[-1] + (points[i] - points[i - 1]).length)
    total_len = max(arc_lens[-1], 1e-5)

    for i, pt in enumerate(points):
        if closed:
            tangent = (points[(i + 1) % n_pts] - points[(i - 1) % n_pts]).normalized()
        elif i == 0:
            tangent = (points[1] - points[0]).normalized()
        elif i == n_pts - 1:
            tangent = (points[-1] - points[-2]).normalized()
        else:
            tangent = (points[i + 1] - points[i - 1]).normalized()

        ref = Vector((0.0, 1.0, 0.0)) if abs(tangent.y) < 0.85 else Vector((0.0, 0.0, 1.0))
        normal = tangent.cross(ref).normalized()
        binorm = tangent.cross(normal).normalized()

        ring = []
        for j in range(n_profile):
            ang = (2.0 * math.pi * j) / n_profile
            offset = normal * (math.cos(ang) * rx) + binorm * (math.sin(ang) * ry)
            ring.append(bm.verts.new(pt + offset))
        rings.append(ring)

    seg_count = n_pts if closed else (n_pts - 1)
    for i in range(seg_count):
        ni = (i + 1) % n_pts
        v0 = (arc_lens[i] / total_len) * u_repeat
        v1 = ((arc_lens[ni] if ni > 0 else total_len) / total_len) * u_repeat
        ra, rb = rings[i], rings[ni]
        for j in range(n_profile):
            jn = (j + 1) % n_profile
            u0 = j / n_profile
            u1 = (j + 1) / n_profile
            f = bm.faces.new((ra[j], ra[jn], rb[jn], rb[j]))
            f.material_index = mat_idx
            f.smooth = True
            for loop, uv in zip(f.loops, ((u0, v0), (u1, v0), (u1, v1), (u0, v1))):
                loop[uv_layer].uv = uv

    if not closed and cap_ends:
        f_start = bm.faces.new(list(reversed(rings[0])))
        f_start.material_index = mat_idx
        f_end = bm.faces.new(rings[-1])
        f_end.material_index = mat_idx
        for face in (f_start, f_end):
            for k, loop in enumerate(face.loops):
                ang = (2.0 * math.pi * k) / len(face.loops)
                loop[uv_layer].uv = (0.5 + 0.4 * math.cos(ang), 0.5 + 0.4 * math.sin(ang))


def add_uv_box(
    bm: bmesh.types.BMesh,
    size: tuple[float, float, float],
    matrix: Matrix,
    mat_idx: int,
    uv_scale: float = 4.0,
) -> None:
    uv_layer = bm.loops.layers.uv.verify()
    res = bmesh.ops.create_cube(bm, size=1.0)
    verts = res["verts"]
    sx, sy, sz = size
    for v in verts:
        v.co = matrix @ Vector((v.co.x * sx, v.co.y * sy, v.co.z * sz))
    vset = set(verts)
    for f in bm.faces:
        if all(v in vset for v in f.verts):
            f.material_index = mat_idx
            f.smooth = False
            n = f.normal
            ax, ay, az = abs(n.x), abs(n.y), abs(n.z)
            for loop in f.loops:
                co = loop.vert.co
                if az >= ax and az >= ay:
                    uv = (co.x * uv_scale, co.y * uv_scale)
                elif ax >= ay:
                    uv = (co.y * uv_scale, co.z * uv_scale)
                else:
                    uv = (co.x * uv_scale, co.z * uv_scale)
                loop[uv_layer].uv = uv


def add_uv_ellipsoid(
    bm: bmesh.types.BMesh,
    radii: tuple[float, float, float],
    matrix: Matrix,
    mat_idx: int,
    segments: int = 14,
    rings: int = 8,
    *,
    score_slashes: bool = False,
    dimple_top: bool = False,
) -> None:
    uv_layer = bm.loops.layers.uv.verify()
    res = bmesh.ops.create_uvsphere(bm, u_segments=segments, v_segments=rings, radius=1.0)
    verts = res["verts"]
    rx, ry, rz = radii
    for v in verts:
        p = v.co.copy()
        if score_slashes:
            # Artisan diagonal crust scores along top of baguette (+Z face)
            if p.z > 0.2:
                slash = abs(math.sin((p.x * 3.8 + p.y * 1.4) * math.pi))
                if slash < 0.24:
                    p.z *= 0.88
            # Taper baguette ends slightly
            end_taper = max(0.35, 1.0 - 0.35 * (p.x * p.x))
            p.y *= end_taper
            p.z *= end_taper
        if dimple_top and p.z > 0.72:
            p.z -= 0.14 * ((p.z - 0.72) / 0.28) ** 2
        v.co = matrix @ Vector((p.x * rx, p.y * ry, p.z * rz))
    vset = set(verts)
    for f in bm.faces:
        if all(v in vset for v in f.verts):
            f.material_index = mat_idx
            f.smooth = True
            for loop in f.loops:
                local = matrix.inverted() @ loop.vert.co
                u = 0.5 + math.atan2(local.y / max(ry, 1e-4), local.x / max(rx, 1e-4)) / (2.0 * math.pi)
                vv = 0.5 + math.asin(max(-1.0, min(1.0, local.z / max(rz, 1e-4)))) / math.pi
                loop[uv_layer].uv = (u * 2.0, vv * 2.0)


def add_leaf_frond(
    bm: bmesh.types.BMesh,
    base: Vector,
    direction: Vector,
    tilt_rad: float,
    length: float,
    width: float,
    mat_idx: int,
) -> None:
    """Create a curved, multi-segment herb/greens frond peeking out of the tote."""
    uv_layer = bm.loops.layers.uv.verify()
    d = direction.normalized()
    side = d.cross(Vector((0.0, 0.0, 1.0)))
    if side.length < 1e-4:
        side = Vector((1.0, 0.0, 0.0))
    else:
        side.normalize()
    up = side.cross(d).normalized()
    rot = Matrix.Rotation(tilt_rad, 3, d)
    side = rot @ side
    up = rot @ up

    n_rows = 4
    rows: list[list[bmesh.types.BMVert]] = []
    for ri in range(n_rows + 1):
        t = ri / n_rows
        w = width * math.sin(max(0.08, t * math.pi * 0.96)) * (1.0 - 0.15 * t)
        arch = -0.22 * length * (t * t)
        center = base + d * (length * t) + up * arch
        left = center - side * (w * 0.5) + up * (w * 0.12)
        mid = center
        right = center + side * (w * 0.5) + up * (w * 0.12)
        rows.append([bm.verts.new(left), bm.verts.new(mid), bm.verts.new(right)])

    for ri in range(n_rows):
        v0 = ri / n_rows
        v1 = (ri + 1) / n_rows
        for ci in range(2):
            u0 = ci * 0.5
            u1 = (ci + 1) * 0.5
            f = bm.faces.new((rows[ri][ci], rows[ri][ci + 1], rows[ri + 1][ci + 1], rows[ri + 1][ci]))
            f.material_index = mat_idx
            f.smooth = True
            for loop, uv in zip(f.loops, ((u0, v0), (u1, v0), (u1, v1), (u0, v1))):
                loop[uv_layer].uv = uv


def build_tote_mesh() -> bpy.types.Object:
    mat_names = list(MATERIAL_SPECS.keys())
    mats = [make_material(nm) for nm in mat_names]
    idx = {nm: i for i, nm in enumerate(mat_names)}

    bm = bmesh.new()

    # 1. Woven willow basket body (outer shell + bottom foot + sculpted horizontal weave ribs)
    # Z=0.0 is floor origin; flared stadium cross-section fits (half_span=0.135, radius=0.082)
    outer_rings = [
        (0.000, 0.122, 0.065, 3.6, 0.00),
        (0.014, 0.129, 0.070, 3.5, 0.07),
        (0.036, 0.137, 0.075, 3.4, 0.18),
        (0.058, 0.145, 0.080, 3.3, 0.30),
        (0.082, 0.149, 0.083, 3.2, 0.42),
        (0.106, 0.155, 0.087, 3.1, 0.54),
        (0.130, 0.158, 0.089, 3.1, 0.66),
        (0.154, 0.163, 0.092, 3.0, 0.78),
        (0.178, 0.166, 0.094, 3.0, 0.90),
        (0.202, 0.170, 0.096, 3.0, 1.02),
        (0.220, 0.171, 0.097, 3.0, 1.12),
    ]
    add_lofted_ring_shell(
        bm,
        outer_rings,
        n_seg=28,
        mat_idx=idx["mat_woven_willow"],
        cap_bottom=True,
        weave_amp=0.0024,
        uv_scale=(4.0, 2.4),
    )

    # Thick braided top rim hoop wrapping lip (Z=0.226 m)
    rim_pts = [Vector((*squircle_point(2.0 * math.pi * i / 28, 0.170, 0.096, 3.0), 0.226)) for i in range(28)]
    add_swept_tube(
        bm,
        rim_pts,
        rx=0.0095,
        ry=0.0105,
        n_profile=8,
        mat_idx=idx["mat_woven_willow"],
        closed=True,
        u_repeat=7.0,
    )

    # Subtle mid-body braided decorative accent band (Z=0.118 m)
    mid_pts = [Vector((*squircle_point(2.0 * math.pi * i / 28, 0.157, 0.089, 3.1), 0.118)) for i in range(28)]
    add_swept_tube(
        bm,
        mid_pts,
        rx=0.0042,
        ry=0.0042,
        n_profile=6,
        mat_idx=idx["mat_woven_willow"],
        closed=True,
        u_repeat=6.0,
    )

    # Inner basket lining (cleanly inset inside cavity — zero rim clipping!)
    liner_rings = [
        (0.028, 0.116, 0.059, 3.4, 0.00),
        (0.115, 0.141, 0.076, 3.1, 0.45),
        (0.195, 0.155, 0.084, 3.0, 0.85),
        (0.219, 0.159, 0.086, 3.0, 1.00),
    ]
    add_lofted_ring_shell(
        bm,
        liner_rings,
        n_seg=24,
        mat_idx=idx["mat_linen_liner"],
        cap_bottom=True,
        weave_amp=0.0006,
        uv_scale=(3.0, 1.6),
    )

    # 2. Saddle-leather reinforcing belly straps + anchor patches + twin arched handles
    for x_sign in (-1.0, 1.0):
        sx = x_sign * 0.078
        # Belly strap wrapping under base and up front & back walls to Z=0.205
        strap_pts = [
            Vector((sx, -0.097, 0.206)),
            Vector((sx, -0.092, 0.145)),
            Vector((sx, -0.082, 0.072)),
            Vector((sx, -0.069, 0.010)),
            Vector((sx, -0.056, 0.001)),
            Vector((sx, 0.056, 0.001)),
            Vector((sx, 0.069, 0.010)),
            Vector((sx, 0.082, 0.072)),
            Vector((sx, 0.092, 0.145)),
            Vector((sx, 0.097, 0.206)),
        ]
        add_swept_tube(
            bm,
            strap_pts,
            rx=0.011,
            ry=0.0038,
            n_profile=6,
            mat_idx=idx["mat_saddle_leather"],
            closed=False,
            cap_ends=True,
            u_repeat=3.0,
        )

    # Twin arched leather handles (front Y < 0 and back Y > 0) peaking at Z=0.352 m
    for y_sign in (-1.0, 1.0):
        handle_pts: list[Vector] = []
        n_h = 15
        for k in range(n_h):
            t = k / (n_h - 1)  # 0 -> 1 across arch
            ang = math.pi * (1.0 - t)  # pi -> 0
            hx = 0.078 * math.cos(ang)
            hz = 0.208 + 0.142 * (math.sin(ang) ** 0.88)
            # Gentle outward bow near attachments, converging slightly toward comfortable hand grip
            hy = y_sign * (0.098 - 0.048 * (math.sin(ang) ** 1.15))
            handle_pts.append(Vector((hx, hy, hz)))
        add_swept_tube(
            bm,
            handle_pts,
            rx=0.0085,
            ry=0.0052,
            n_profile=8,
            mat_idx=idx["mat_saddle_leather"],
            closed=False,
            cap_ends=True,
            u_repeat=4.0,
        )

        # Anchor tabs + domed brass rivets at both handle ends
        for x_sign in (-1.0, 1.0):
            ax = x_sign * 0.078
            ay = y_sign * 0.100
            add_uv_box(
                bm,
                (0.026, 0.007, 0.032),
                Matrix.Translation((ax, ay, 0.200)),
                idx["mat_saddle_leather"],
                uv_scale=6.0,
            )
            add_uv_ellipsoid(
                bm,
                (0.0055, 0.0042, 0.0055),
                Matrix.Translation((ax, ay + y_sign * 0.0035, 0.202)),
                idx["mat_brass_rivet"],
                segments=8,
                rings=5,
            )

    # 3. Artisan market contents peeking warmly from the basket top (within tight tote envelope)
    # 3a. Scored crusty French baguette tucked diagonally on the left
    baguette_mat = (
        Matrix.Translation((-0.072, -0.010, 0.228))
        @ Euler((math.radians(8.0), math.radians(-58.0), math.radians(14.0))).to_matrix().to_4x4()
    )
    add_uv_ellipsoid(
        bm,
        (0.118, 0.034, 0.028),
        baguette_mat,
        idx["mat_baguette_crust"],
        segments=14,
        rings=9,
        score_slashes=True,
    )

    # 3b. Two glossy heirloom red tomatoes / crimson apples nestled on the right
    add_uv_ellipsoid(
        bm,
        (0.039, 0.038, 0.034),
        Matrix.Translation((0.068, 0.016, 0.224)),
        idx["mat_market_produce"],
        segments=12,
        rings=8,
        dimple_top=True,
    )
    add_uv_ellipsoid(
        bm,
        (0.036, 0.035, 0.032),
        Matrix.Translation((0.024, -0.022, 0.218)),
        idx["mat_market_produce"],
        segments=12,
        rings=8,
        dimple_top=True,
    )

    # 3c. Fresh leafy market herb fronds fanning cleanly behind/between baguette & tomatoes (zero clipping)
    fronds = [
        (Vector((0.005, 0.036, 0.214)), Vector((0.10, 0.34, 0.93)), 0.15, 0.105, 0.044),
        (Vector((-0.016, 0.042, 0.212)), Vector((-0.26, 0.38, 0.88)), -0.22, 0.110, 0.046),
        (Vector((0.042, 0.048, 0.212)), Vector((0.36, 0.36, 0.86)), 0.28, 0.098, 0.040),
        (Vector((0.096, 0.038, 0.210)), Vector((0.48, 0.24, 0.84)), -0.18, 0.088, 0.036),
        (Vector((-0.032, -0.042, 0.212)), Vector((-0.28, -0.44, 0.85)), 0.25, 0.086, 0.036),
    ]
    for base, direction, tilt, flen, fw in fronds:
        add_leaf_frond(bm, base, direction, tilt, flen, fw, idx["mat_market_herbs"])

    # Clean up normals, ensure floor is exactly Z=0.0, triangulate so Blender exports MikkTSpace tangents
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    min_z = min(v.co.z for v in bm.verts)
    if abs(min_z) > 1e-6:
        for v in bm.verts:
            v.co.z -= min_z
    bmesh.ops.triangulate(bm, faces=bm.faces)

    mesh = bpy.data.meshes.new("prop_woven_market_tote")
    bm.to_mesh(mesh)
    bm.free()

    for mat in mats:
        mesh.materials.append(mat)

    obj = bpy.data.objects.new("prop_woven_market_tote", mesh)
    bpy.context.scene.collection.objects.link(obj)
    return obj


def export_raw_glb(out_path: Path) -> None:
    out_path.parent.mkdir(parents=True, exist_ok=True)
    bpy.ops.export_scene.gltf(
        filepath=str(out_path),
        export_format="GLB",
        export_yup=True,
        export_apply=True,
        export_texcoords=True,
        export_normals=True,
        export_tangents=True,
        export_materials="EXPORT",
        export_image_format="NONE",
        use_selection=False,
    )


def wire_external_ktx2_pbr(glb_path: Path) -> dict:
    """Rewrite GLB materials/images/textures to reference external ../shared_pbr/*.ktx2 maps."""
    raw = glb_path.read_bytes()
    magic, version, _ = struct.unpack_from("<4sII", raw, 0)
    assert magic == b"glTF" and version == 2
    jlen, jtype = struct.unpack_from("<I4s", raw, 12)
    assert jtype == b"JSON"
    doc = json.loads(raw[20 : 20 + jlen].decode("utf-8"))
    bstart = 20 + jlen
    blen, btype = struct.unpack_from("<I4s", raw, bstart)
    assert btype == b"BIN\0"
    bin_payload = raw[bstart + 8 : bstart + 8 + blen]

    doc["samplers"] = [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}]
    images: list[dict] = []
    textures: list[dict] = []
    img_idx_by_uri: dict[str, int] = {}

    def add_tex(uri: str) -> int:
        if uri not in img_idx_by_uri:
            img_idx_by_uri[uri] = len(images)
            images.append({"uri": uri, "mimeType": "image/ktx2"})
        src = img_idx_by_uri[uri]
        ti = len(textures)
        textures.append({"sampler": 0, "source": src})
        return ti

    new_materials = []
    for mat in doc.get("materials", []):
        name = mat["name"]
        spec = MATERIAL_SPECS[name]
        stem = spec["stem"]
        diff_ti = add_tex(f"../shared_pbr/{stem}-Diffuse.ktx2")
        nrm_ti = add_tex(f"../shared_pbr/{stem}-nor_gl.ktx2")
        arm_ti = add_tex(f"../shared_pbr/{stem}-arm.ktx2")
        m_out: dict = {
            "name": name,
            "pbrMetallicRoughness": {
                "baseColorFactor": spec["baseColorFactor"],
                "baseColorTexture": {"index": diff_ti},
                "metallicFactor": spec["metallicFactor"],
                "roughnessFactor": spec["roughnessFactor"],
                "metallicRoughnessTexture": {"index": arm_ti},
            },
            "normalTexture": {"index": nrm_ti, "scale": spec["normalScale"]},
            "occlusionTexture": {"index": arm_ti, "strength": spec["occlusionStrength"]},
        }
        if spec.get("doubleSided"):
            m_out["doubleSided"] = True
        new_materials.append(m_out)

    doc["images"] = images
    doc["textures"] = textures
    doc["materials"] = new_materials
    doc.setdefault("asset", {})["generator"] = "Survival Lab build_prop_woven_market_tote.py"

    jbytes = json.dumps(doc, separators=(",", ":")).encode("utf-8")
    jbytes += b" " * ((-len(jbytes)) % 4)
    total = 12 + 8 + len(jbytes) + 8 + len(bin_payload)
    out = (
        struct.pack("<4sII", b"glTF", 2, total)
        + struct.pack("<I4s", len(jbytes), b"JSON")
        + jbytes
        + struct.pack("<I4s", len(bin_payload), b"BIN\0")
        + bin_payload
    )
    glb_path.write_bytes(out)
    return doc


def render_inspection_png(obj: bpy.types.Object, png_path: Path) -> None:
    scene = bpy.context.scene
    # Use Workbench/EEVEE cleanly in headless background mode
    for engine in ("BLENDER_EEVEE_NEXT", "BLENDER_EEVEE", "CYCLES"):
        try:
            scene.render.engine = engine
            break
        except TypeError:
            continue
    if scene.render.engine == "CYCLES":
        scene.cycles.samples = 32
        scene.cycles.device = "CPU"

    # Ground plane for contact shadow & scale reference (1m x 1m)
    bpy.ops.mesh.primitive_plane_add(size=1.4, location=(0.0, 0.0, 0.0))
    ground = bpy.context.active_object
    gmat = bpy.data.materials.new("GroundPreview")
    gmat.use_nodes = True
    gbsdf = gmat.node_tree.nodes.get("Principled BSDF")
    if gbsdf:
        gbsdf.inputs["Base Color"].default_value = (0.34, 0.33, 0.31, 1.0)
        gbsdf.inputs["Roughness"].default_value = 0.85
    ground.data.materials.append(gmat)

    # Warm sunlit key + cool sky fill
    key_data = bpy.data.lights.new("KeySun", type="SUN")
    key_data.energy = 3.2
    key_data.color = (1.0, 0.95, 0.86)
    key_obj = bpy.data.objects.new("KeySun", key_data)
    key_obj.rotation_euler = Euler((math.radians(48.0), math.radians(12.0), math.radians(38.0)))
    scene.collection.objects.link(key_obj)

    fill_data = bpy.data.lights.new("FillArea", type="AREA")
    fill_data.energy = 18.0
    fill_data.color = (0.76, 0.86, 1.0)
    fill_data.size = 1.8
    fill_obj = bpy.data.objects.new("FillArea", fill_data)
    fill_obj.location = (-1.1, 1.0, 1.2)
    fill_obj.rotation_euler = (Vector((0.0, 0.0, 0.18)) - fill_obj.location).to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(fill_obj)

    world = bpy.data.worlds.new("PreviewWorld")
    world.use_nodes = True
    bg = world.node_tree.nodes.get("Background")
    if bg:
        bg.inputs["Color"].default_value = (0.55, 0.62, 0.72, 1.0)
        bg.inputs["Strength"].default_value = 0.7
    scene.world = world

    # Playable 3/4 isometric-style camera framing tote clearly
    cam_data = bpy.data.cameras.new("PreviewCam")
    cam_data.lens = 50.0
    cam_obj = bpy.data.objects.new("PreviewCam", cam_data)
    cam_obj.location = (0.62, -0.78, 0.62)
    cam_obj.rotation_euler = (Vector((0.0, 0.0, 0.17)) - cam_obj.location).to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(cam_obj)
    scene.camera = cam_obj

    scene.render.resolution_x = 800
    scene.render.resolution_y = 600
    scene.render.filepath = str(png_path)
    png_path.parent.mkdir(parents=True, exist_ok=True)
    bpy.ops.render.render(write_still=True)


def parse_args() -> argparse.Namespace:
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", type=Path, default=DEFAULT_OUT)
    ap.add_argument("--render", type=Path, default=None)
    return ap.parse_args(argv)


def main() -> None:
    args = parse_args()
    clear_scene()
    obj = build_tote_mesh()
    export_raw_glb(args.out)
    doc = wire_external_ktx2_pbr(args.out)

    # Print summary metrics
    accs = doc["accessors"]
    verts = sum(accs[pr["attributes"]["POSITION"]]["count"] for m in doc["meshes"] for pr in m["primitives"])
    tris = sum(accs[pr["indices"]]["count"] // 3 for m in doc["meshes"] for pr in m["primitives"])
    has_tan = all("TANGENT" in pr["attributes"] for m in doc["meshes"] for pr in m["primitives"])
    has_uv = all("TEXCOORD_0" in pr["attributes"] for m in doc["meshes"] for pr in m["primitives"])
    mins = [min(accs[pr["attributes"]["POSITION"]]["min"][i] for m in doc["meshes"] for pr in m["primitives"]) for i in range(3)]
    maxs = [max(accs[pr["attributes"]["POSITION"]]["max"][i] for m in doc["meshes"] for pr in m["primitives"]) for i in range(3)]
    print(
        f"BUILT {args.out}: size={args.out.stat().st_size:,} B, verts={verts}, tris={tris}, "
        f"v/t={verts/tris:.3f}, uv0={has_uv}, tan={has_tan}, "
        f"min={[round(x,4) for x in mins]}, max={[round(x,4) for x in maxs]}, "
        f"mats={len(doc['materials'])}, imgs={len(doc['images'])}"
    )

    if args.render:
        render_inspection_png(obj, args.render)
        print(f"RENDERED {args.render}")


if __name__ == "__main__":
    main()
