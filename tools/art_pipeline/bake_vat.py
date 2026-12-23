"""Pure-Python 18-joint humanoid rig, FK VAT baker, and GLB/KTX2 exporter.

Zero external Blender or ktx CLI dependency: uses numpy, struct, json, and ktx2_io.
Outputs under assets/kits/characters/:
  - humanoid_lod1.glb      (~760 tris, 18-joint skinned mesh with TEXCOORD_1 = (vx + 0.5) / N)
  - vat_pos.ktx2           (VK_FORMAT_R16G16B16A16_SFLOAT, Zstd, single mip 0 lookup table)
  - vat_nrm.ktx2           (VK_FORMAT_R8G8B8A8_SNORM octahedral normal + blend weight, Zstd, single mip 0)
  - billboard_impostor.ktx2(BC7_SRGB 8-angle impostor atlas for LOD2, Zstd, full mip chain)
  - vat_manifest.json      (frozen bake_vat.py <-> crowd.rs schema)
"""

from __future__ import annotations

import argparse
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
    default_kvd,
    write_ktx2_image,
)

VK_FORMAT_R8G8B8A8_SNORM = 38
VK_FORMAT_R16G16B16A16_SFLOAT = 97

# Frozen 18-joint bind hierarchy (indices 0..17).
# Right foot geometry is driven cleanly by 17:R_Shin (documented in vat_manifest.json).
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
]

JOINT_INDEX: dict[str, int] = {name: idx for idx, name in enumerate(JOINT_NAMES)}

# Bind-pose world joint positions (metres, +Y up, +Z forward, feet at Y = 0.0).
BIND_POSITIONS: np.ndarray = np.array(
    [
        [0.000, 0.860, 0.000],  # 0: Hips
        [0.000, 0.990, 0.000],  # 1: Spine
        [0.000, 1.180, 0.000],  # 2: Chest
        [0.000, 1.335, 0.000],  # 3: Neck
        [0.000, 1.420, 0.005],  # 4: Head
        [-0.075, 1.290, 0.000], # 5: L_Shoulder
        [-0.195, 1.250, 0.000], # 6: L_UpperArm
        [-0.210, 0.990, 0.000], # 7: L_Forearm
        [-0.220, 0.745, 0.005], # 8: L_Hand
        [0.075, 1.290, 0.000],  # 9: R_Shoulder
        [0.195, 1.250, 0.000],  # 10: R_UpperArm
        [0.210, 0.990, 0.000],  # 11: R_Forearm
        [0.220, 0.745, 0.005],  # 12: R_Hand
        [-0.095, 0.800, 0.000], # 13: L_Thigh
        [-0.095, 0.430, 0.000], # 14: L_Shin
        [-0.095, 0.075, 0.025], # 15: L_Foot
        [0.095, 0.800, 0.000],  # 16: R_Thigh
        [0.095, 0.430, 0.000],  # 17: R_Shin
    ],
    dtype=np.float32,
)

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


class HumanoidMeshBuilder:
    """Builds a welded, ~760-tri canonical 18-joint rigged humanoid mesh."""

    def __init__(self) -> None:
        self.positions: list[list[float]] = []
        self.uv0: list[list[float]] = []
        self.colors: list[list[float]] = []  # Palette region weights (skin, primary, secondary, accent)
        self.joints: list[list[int]] = []
        self.weights: list[list[float]] = []
        self.triangles: list[list[int]] = []

    def add_vertex(
        self,
        pos: tuple[float, float, float],
        uv: tuple[float, float],
        color_weights: tuple[float, float, float, float],
        skin: list[tuple[int, float]],
    ) -> int:
        total_w = sum(w for _, w in skin)
        if total_w <= 1e-8:
            skin = [(0, 1.0)]
            total_w = 1.0
        # Sort descending by weight, keep top 4
        skin_sorted = sorted(((int(j), float(w) / total_w) for j, w in skin if w > 1e-6), key=lambda p: -p[1])[:4]
        renorm = sum(w for _, w in skin_sorted)
        j_row = [j for j, _ in skin_sorted] + [0] * (4 - len(skin_sorted))
        w_row = [w / renorm for _, w in skin_sorted] + [0.0] * (4 - len(skin_sorted))

        self.positions.append([float(pos[0]), float(pos[1]), float(pos[2])])
        self.uv0.append([float(uv[0]), float(uv[1])])
        self.colors.append([float(c) for c in color_weights])
        self.joints.append(j_row)
        self.weights.append(w_row)
        return len(self.positions) - 1

    def add_loft(
        self,
        cx: float,
        cz: float,
        rows: list[tuple[float, float, float, float, tuple[float, float, float, float], list[tuple[int, float]]]],
        sides: int,
        u_range: tuple[float, float] = (0.0, 1.0),
        v_range: tuple[float, float] = (0.0, 1.0),
        cap_bottom: bool = True,
        cap_top: bool = True,
    ) -> None:
        """Add a closed welded ring-loft tube (shared seam vertices for smooth shading & low vertex/tri ratio)."""
        rings: list[list[int]] = []
        n_rows = len(rows)
        for r_idx, (y, rx, rz, z_off, col_w, skin) in enumerate(rows):
            v = v_range[0] + (v_range[1] - v_range[0]) * (r_idx / max(n_rows - 1, 1))
            ring: list[int] = []
            for s in range(sides):
                ang = math.tau * s / sides
                u = u_range[0] + (u_range[1] - u_range[0]) * (s / sides)
                px = cx + rx * math.sin(ang)
                pz = cz + z_off + rz * math.cos(ang)
                ring.append(self.add_vertex((px, y, pz), (u, v), col_w, skin))
            rings.append(ring)

        for r_idx in range(n_rows - 1):
            lo = rings[r_idx]
            hi = rings[r_idx + 1]
            for s in range(sides):
                sn = (s + 1) % sides
                self.triangles.append([lo[s], lo[sn], hi[sn]])
                self.triangles.append([lo[s], hi[sn], hi[s]])

        if cap_bottom:
            y, _, _, z_off, col_w, skin = rows[0]
            v_span = v_range[1] - v_range[0]
            v_cap_bot = v_range[0] + 0.04 * (v_span if abs(v_span) > 1e-4 else 1.0)
            c_idx = self.add_vertex(
                (cx, y, cz + z_off),
                ((u_range[0] + u_range[1]) * 0.5, v_cap_bot),
                col_w,
                skin,
            )
            ring = rings[0]
            for s in range(sides):
                sn = (s + 1) % sides
                self.triangles.append([c_idx, ring[sn], ring[s]])

        if cap_top:
            y, _, _, z_off, col_w, skin = rows[-1]
            v_span = v_range[1] - v_range[0]
            v_cap_top = v_range[1] - 0.04 * (v_span if abs(v_span) > 1e-4 else 1.0)
            c_idx = self.add_vertex(
                (cx, y, cz + z_off),
                ((u_range[0] + u_range[1]) * 0.5, v_cap_top),
                col_w,
                skin,
            )
            ring = rings[-1]
            for s in range(sides):
                sn = (s + 1) % sides
                self.triangles.append([c_idx, ring[s], ring[sn]])


def build_canonical_humanoid() -> dict:
    """Construct the canonical ~760-triangle 18-joint humanoid mesh."""
    mb = HumanoidMeshBuilder()

    # Palette region weights (skin, outfit_primary/shirt, outfit_secondary/trousers_hair, accent/boots)
    W_SKIN = (1.0, 0.0, 0.0, 0.0)
    W_SHIRT = (0.0, 1.0, 0.0, 0.0)
    W_TROUSERS = (0.0, 0.0, 1.0, 0.0)
    W_HAIR = (0.0, 0.0, 0.72, 0.28)
    W_ACCENT = (0.0, 0.0, 0.0, 1.0)
    W_BOOT = (0.0, 0.0, 0.25, 0.75)

    # 1. Torso & Pelvis (Hips 0 -> Spine 1 -> Chest 2 -> Neck 3)
    torso_rows = [
        (0.740, 0.140, 0.100, 0.000, W_TROUSERS, [(0, 0.75), (13, 0.125), (16, 0.125)]),
        (0.840, 0.158, 0.114, 0.000, W_TROUSERS, [(0, 0.90), (1, 0.10)]),
        (0.910, 0.150, 0.108, 0.002, W_ACCENT,   [(0, 0.50), (1, 0.50)]),  # belt/waistband
        (1.010, 0.158, 0.114, 0.004, W_SHIRT,    [(1, 0.75), (2, 0.25)]),
        (1.160, 0.184, 0.128, 0.004, W_SHIRT,    [(1, 0.18), (2, 0.82)]),
        (1.275, 0.192, 0.118, 0.000, W_SHIRT,    [(2, 0.80), (5, 0.10), (9, 0.10)]),
        (1.320, 0.088, 0.080, 0.000, W_ACCENT,   [(2, 0.50), (3, 0.50)]),  # collar
        (1.365, 0.062, 0.062, 0.002, W_SKIN,     [(3, 0.85), (4, 0.15)]),
    ]
    mb.add_loft(0.0, 0.0, torso_rows, sides=10, u_range=(0.0, 0.5), v_range=(0.0, 0.6))

    # 2. Head & Hair Silhouette (Neck 3 -> Head 4)
    head_rows = [
        (1.360, 0.064, 0.064, 0.002, W_SKIN, [(3, 0.40), (4, 0.60)]),
        (1.425, 0.088, 0.092, 0.012, W_SKIN, [(4, 1.0)]),
        (1.500, 0.095, 0.098, 0.010, W_SKIN, [(4, 1.0)]),
        (1.575, 0.096, 0.100, 0.004, W_HAIR, [(4, 1.0)]),
        (1.640, 0.082, 0.088, -0.002, W_HAIR, [(4, 1.0)]),
        (1.680, 0.044, 0.048, -0.004, W_HAIR, [(4, 1.0)]),
    ]
    mb.add_loft(0.0, 0.0, head_rows, sides=10, u_range=(0.5, 1.0), v_range=(0.6, 1.0))

    # Nose/visor subtle forward indicator on Head so facing +Z is visually unmistakable
    nose_rows = [
        (1.465, 0.016, 0.014, 0.000, W_SKIN, [(4, 1.0)]),
        (1.495, 0.018, 0.020, 0.000, W_SKIN, [(4, 1.0)]),
        (1.520, 0.012, 0.012, 0.000, W_SKIN, [(4, 1.0)]),
    ]
    mb.add_loft(0.0, 0.104, nose_rows, sides=4, u_range=(0.6, 0.7), v_range=(0.7, 0.8))

    # 3. Arms (L: 5,6,7,8; R: 9,10,11,12)
    for sign, sh, ua, fa, hd in ((-1.0, 5, 6, 7, 8), (1.0, 9, 10, 11, 12)):
        ax = sign * 0.200
        arm_rows = [
            (1.275, 0.062, 0.062, 0.000, W_SHIRT, [(2, 0.35), (sh, 0.45), (ua, 0.20)]),
            (1.205, 0.066, 0.066, 0.000, W_SHIRT, [(sh, 0.25), (ua, 0.75)]),
            (1.075, 0.056, 0.056, 0.000, W_SHIRT, [(ua, 0.90), (fa, 0.10)]),
            (0.990, 0.050, 0.050, 0.000, W_ACCENT, [(ua, 0.50), (fa, 0.50)]),  # cuff/elbow
            (0.870, 0.044, 0.045, 0.002, W_SKIN, [(fa, 0.92), (hd, 0.08)]),
            (0.755, 0.036, 0.040, 0.005, W_SKIN, [(fa, 0.25), (hd, 0.75)]),
            (0.675, 0.028, 0.036, 0.008, W_SKIN, [(hd, 1.0)]),
        ]
        mb.add_loft(ax, 0.0, arm_rows, sides=6, u_range=(0.0, 0.5), v_range=(0.6, 1.0))

    # 4. Legs + Feet (L: 13,14,15; R: 16,17 — R_Foot driven by 17:R_Shin)
    for sign, thigh, shin, foot in ((-1.0, 13, 14, 15), (1.0, 16, 17, 17)):
        lx = sign * 0.095
        leg_rows = [
            (0.805, 0.086, 0.092, 0.000, W_TROUSERS, [(0, 0.30), (thigh, 0.70)]),
            (0.620, 0.076, 0.082, 0.000, W_TROUSERS, [(thigh, 1.0)]),
            (0.430, 0.064, 0.068, 0.000, W_TROUSERS, [(thigh, 0.45), (shin, 0.55)]),
            (0.240, 0.056, 0.060, -0.002, W_TROUSERS, [(shin, 1.0)]),
            (0.115, 0.054, 0.064, 0.008, W_BOOT, [(shin, 0.65), (foot, 0.35)]),
            (0.055, 0.058, 0.105, 0.034, W_BOOT, [(shin, 0.20), (foot, 0.80)]),
            (0.000, 0.060, 0.112, 0.036, W_BOOT, [(foot, 1.0)]),
        ]
        mb.add_loft(lx, 0.0, leg_rows, sides=6, u_range=(0.5, 1.0), v_range=(0.0, 0.6))

    positions = np.asarray(mb.positions, dtype=np.float32)
    uv0 = np.asarray(mb.uv0, dtype=np.float32)
    colors = np.asarray(mb.colors, dtype=np.float32)
    joints = np.asarray(mb.joints, dtype=np.uint8)
    weights = np.asarray(mb.weights, dtype=np.float32)
    triangles = np.asarray(mb.triangles, dtype=np.uint16)

    normals = _compute_vertex_normals(positions, triangles)
    v_count = len(positions)
    # TEXCOORD_1.x = normalized vertex U index (vx + 0.5) / vertex_count
    uv1 = np.zeros((v_count, 2), dtype=np.float32)
    uv1[:, 0] = (np.arange(v_count, dtype=np.float32) + 0.5) / float(v_count)
    # TEXCOORD_1.y encodes dominant semantic zone index in [0, 1] for auxiliary lookups
    uv1[:, 1] = np.argmax(colors, axis=1).astype(np.float32) / 3.0

    return {
        "positions": positions,
        "normals": normals,
        "uv0": uv0,
        "uv1": uv1,
        "colors": colors,
        "joints": joints,
        "weights": weights,
        "triangles": triangles,
    }


def _compute_vertex_normals(positions: np.ndarray, triangles: np.ndarray) -> np.ndarray:
    normals = np.zeros_like(positions, dtype=np.float32)
    a = positions[triangles[:, 0]]
    b = positions[triangles[:, 1]]
    c = positions[triangles[:, 2]]
    fn = np.cross(b - a, c - a)
    np.add.at(normals, triangles[:, 0], fn)
    np.add.at(normals, triangles[:, 1], fn)
    np.add.at(normals, triangles[:, 2], fn)
    lengths = np.linalg.norm(normals, axis=1, keepdims=True)
    lengths = np.maximum(lengths, 1e-8)
    return (normals / lengths).astype(np.float32)


def export_humanoid_glb(mesh: dict, output_path: Path) -> None:
    """Export the 18-joint rigged canonical humanoid as a valid glTF 2.0 GLB."""
    positions = mesh["positions"]
    normals = mesh["normals"]
    uv0 = mesh["uv0"]
    uv1 = mesh["uv1"]
    colors = mesh["colors"]
    joints = mesh["joints"]
    weights = mesh["weights"]
    indices = mesh["triangles"].reshape(-1)

    buf = bytearray()
    buffer_views: list[dict] = []
    accessors: list[dict] = []

    def append_data(arr: np.ndarray, acc_type: str, component_type: int, with_bounds: bool = False) -> int:
        raw = np.ascontiguousarray(arr).tobytes()
        offset = len(buf)
        buf.extend(raw)
        buf.extend(b"\x00" * ((-len(buf)) % 4))
        buffer_views.append({"buffer": 0, "byteOffset": offset, "byteLength": len(raw)})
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

    # glTF component types: 5121=UNSIGNED_BYTE, 5123=UNSIGNED_SHORT, 5126=FLOAT
    attrs = {
        "POSITION": append_data(positions.astype("<f4"), "VEC3", 5126, with_bounds=True),
        "NORMAL": append_data(normals.astype("<f4"), "VEC3", 5126),
        "TEXCOORD_0": append_data(uv0.astype("<f4"), "VEC2", 5126),
        "TEXCOORD_1": append_data(uv1.astype("<f4"), "VEC2", 5126),
        "COLOR_0": append_data(colors.astype("<f4"), "VEC4", 5126),
        "JOINTS_0": append_data(joints.astype(np.uint8), "VEC4", 5121),
        "WEIGHTS_0": append_data(weights.astype("<f4"), "VEC4", 5126),
    }
    idx_acc = append_data(indices.astype("<u2"), "SCALAR", 5123)

    # Inverse bind matrices (column-major 4x4 translation -bind_pos)
    ibm = np.zeros((len(JOINT_NAMES), 4, 4), dtype="<f4")
    ibm[:, 0, 0] = 1.0
    ibm[:, 1, 1] = 1.0
    ibm[:, 2, 2] = 1.0
    ibm[:, 3, 3] = 1.0
    # In column-major storage (transpose of row-major translation), row 3 holds -tx, -ty, -tz, 1
    ibm[:, 3, :3] = -BIND_POSITIONS
    ibm_acc = append_data(ibm.reshape(len(JOINT_NAMES), 16), "MAT4", 5126)

    nodes: list[dict] = []
    for i, name in enumerate(JOINT_NAMES):
        parent = JOINT_PARENTS[i]
        origin = np.zeros(3, dtype=np.float32) if parent < 0 else BIND_POSITIONS[parent]
        rel = BIND_POSITIONS[i] - origin
        node: dict = {
            "name": name,
            "translation": [round(float(rel[0]), 6), round(float(rel[1]), 6), round(float(rel[2]), 6)],
        }
        children = [j for j, p in enumerate(JOINT_PARENTS) if p == i]
        if children:
            node["children"] = children
        nodes.append(node)

    mesh_node_idx = len(nodes)
    nodes.append({"name": "HumanoidLOD1", "mesh": 0, "skin": 0})

    doc = {
        "asset": {"version": "2.0", "generator": "Survival Lab bake_vat.py"},
        "scene": 0,
        "scenes": [{"nodes": [0, mesh_node_idx]}],
        "nodes": nodes,
        "meshes": [
            {
                "name": "HumanoidLOD1",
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
                "name": "HumanoidRig18",
                "joints": list(range(len(JOINT_NAMES))),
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
                    "roughnessFactor": 0.85,
                },
            }
        ],
        "accessors": accessors,
        "bufferViews": buffer_views,
        "buffers": [{"byteLength": len(buf)}],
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


def _pose_frame(clip_name: str, frame_idx: int, frame_count: int) -> tuple[np.ndarray, np.ndarray]:
    """Return (root_offset_xyz, joint_local_euler_xyz[18, 3]) using v13 stride-locked biomechanics."""
    rot = np.zeros((18, 3), dtype=np.float32)
    root_off = np.zeros(3, dtype=np.float32)

    u = frame_idx / float(max(frame_count - 1, 1))  # [0, 1] for non-looping
    tau_u = math.tau * (frame_idx / float(frame_count))  # periodic [0, 2pi)
    s1 = math.sin(tau_u)
    c1 = math.cos(tau_u)
    s2 = math.sin(2.0 * tau_u)
    c2 = math.cos(2.0 * tau_u)

    if clip_name == "Idle":
        # v13 quiet stance: 0.24 Hz-equivalent thoracic breath + subtle weight shift + VOR gaze
        root_off[1] = 0.005 * s1
        rot[0] = (0.0, 0.025 * s1, 0.012 * c1)
        rot[1] = (0.018 * c1, -0.010 * s1, 0.0)
        rot[2] = (0.022 * s1, -0.015 * s1, 0.0)
        # VOR head_free = 0.88 counter-stabilization
        rot[4] = (-0.018 * s1, 0.045 * math.sin(tau_u * 0.5 + 0.4), -0.010 * c1)
        rot[6] = (0.035 * s1, 0.0, 0.09)
        rot[7] = (-0.22 + 0.035 * c1, 0.0, 0.0)
        rot[10] = (-0.035 * s1, 0.0, -0.09)
        rot[11] = (-0.22 - 0.035 * c1, 0.0, 0.0)
        rot[13] = (-0.02, 0.0, 0.02)
        rot[14] = (_v13_soft_knee(0.11), 0.0, 0.0)
        rot[16] = (-0.02, 0.0, -0.02)
        rot[17] = (_v13_soft_knee(0.11), 0.0, 0.0)

    elif clip_name == "Walk":
        # v13 bilateral symmetric LIPM gait (SI < 1.5%), C^2 double-support transfer, VOR gaze
        # Inverted pendulum vertical COM excursion + lateral c_foot_bank pelvic glide
        root_off[0] = 0.018 * c1
        root_off[1] = 0.018 * abs(c1) - 0.008
        rot[0] = (0.025, 0.09 * s1, 0.028 * c1)
        rot[1] = (0.045, -0.055 * s1, -0.018 * c1)
        rot[2] = (0.025, -0.075 * s1, -0.010 * c1)
        # VOR horizon-stabilized gaze counter-yaw
        rot[4] = (-0.035, 0.035 * s1, 0.010 * c1)
        # Exact bilateral anti-phase legs: R(tau_u) == L(tau_u + pi)
        l_hip = -0.46 * s1
        l_knee = _v13_soft_knee(0.12 + 0.72 * _softplus(-c1) + 0.14 * _softplus(s1))
        rot[13] = (l_hip, 0.0, 0.02)
        rot[14] = (l_knee, 0.0, 0.0)
        rot[15] = (-0.18 * c1, 0.0, 0.0)
        r_hip = 0.46 * s1
        r_knee = _v13_soft_knee(0.12 + 0.72 * _softplus(c1) + 0.14 * _softplus(-s1))
        rot[16] = (r_hip, 0.0, -0.02)
        rot[17] = (r_knee, 0.0, 0.0)
        # Symmetrical counter-swinging arms with 3-capsule torso clearance & supple elbow floor
        rot[6] = (0.38 * s1, 0.0, 0.10)
        rot[7] = (-0.28 - 0.15 * _softplus(-s1), 0.0, 0.0)
        rot[10] = (-0.38 * s1, 0.0, -0.10)
        rot[11] = (-0.28 - 0.15 * _softplus(s1), 0.0, 0.0)

    elif clip_name == "Run":
        # v13 bilateral symmetric athletic run (SI < 1.5%)
        root_off[0] = 0.014 * c1
        root_off[1] = 0.042 * abs(c1) - 0.015
        rot[0] = (0.12, 0.12 * s1, 0.032 * c1)
        rot[1] = (0.12, -0.09 * s1, -0.02 * c1)
        rot[2] = (0.07, -0.10 * s1, 0.0)
        rot[4] = (-0.11, 0.06 * s1, 0.0)
        l_hip = -0.76 * s1 - 0.08
        l_knee = _v13_soft_knee(0.18 + 1.02 * _softplus(-c1))
        rot[13] = (l_hip, 0.0, 0.02)
        rot[14] = (l_knee, 0.0, 0.0)
        rot[15] = (-0.22 * c1, 0.0, 0.0)
        r_hip = 0.76 * s1 - 0.08
        r_knee = _v13_soft_knee(0.18 + 1.02 * _softplus(c1))
        rot[16] = (r_hip, 0.0, -0.02)
        rot[17] = (r_knee, 0.0, 0.0)
        rot[6] = (0.72 * s1, 0.0, 0.14)
        rot[7] = (-1.12 - 0.22 * s1, 0.0, 0.0)
        rot[10] = (-0.72 * s1, 0.0, -0.14)
        rot[11] = (-1.12 + 0.22 * s1, 0.0, 0.0)

    elif clip_name == "Sit":
        # One-shot ZMP-balanced settle onto seat at Y ~ 0.45 m
        t = _smoothstep(0.0, 0.72, u)
        settle = 0.025 * math.sin(math.pi * max(0.0, (u - 0.72) / 0.28)) if u > 0.72 else 0.0
        root_off[1] = -0.32 * t - settle
        root_off[2] = -0.07 * t
        rot[0] = (-0.08 * t, 0.0, 0.0)
        rot[1] = (0.10 * t, 0.0, 0.0)
        rot[2] = (0.05 * t, 0.0, 0.0)
        rot[4] = (-0.05 * t, 0.05 * math.sin(u * math.pi), 0.0)
        rot[13] = (-1.38 * t, 0.0, 0.05 * t)
        rot[14] = (_v13_soft_knee(1.40 * t + 0.08), 0.0, 0.0)
        rot[15] = (-0.04 * t, 0.0, 0.0)
        rot[16] = (-1.38 * t, 0.0, -0.05 * t)
        rot[17] = (_v13_soft_knee(1.40 * t + 0.08), 0.0, 0.0)
        rot[6] = (-0.26 * t, 0.0, 0.10)
        rot[7] = (-0.82 * t - 0.18, 0.0, 0.0)
        rot[10] = (-0.26 * t, 0.0, -0.10)
        rot[11] = (-0.82 * t - 0.18, 0.0, 0.0)

    elif clip_name == "Work":
        # Forward bench/tool work with balanced ZMP stance & alternating proximal-distal strikes
        root_off[1] = -0.02 + 0.012 * s2
        rot[0] = (0.10, 0.05 * s1, 0.0)
        rot[1] = (0.14 + 0.05 * s2, 0.07 * s1, 0.0)
        rot[2] = (0.09, 0.09 * s1, 0.0)
        rot[4] = (0.15, -0.06 * s1, 0.0)
        rot[6] = (-0.60 - 0.30 * s1, 0.12, 0.14)
        rot[7] = (-0.90 + 0.30 * s1, 0.0, 0.0)
        rot[10] = (-0.70 + 0.26 * s1, -0.15, -0.14)
        rot[11] = (-1.00 - 0.24 * s1, 0.0, 0.0)
        rot[13] = (-0.16, 0.0, 0.05)
        rot[14] = (_v13_soft_knee(0.26), 0.0, 0.0)
        rot[16] = (0.06, 0.0, -0.05)
        rot[17] = (_v13_soft_knee(0.14), 0.0, 0.0)

    elif clip_name == "Carry":
        # v13 bilateral symmetric walking while cradling crate/load in front of torso
        root_off[0] = 0.014 * c1
        root_off[1] = 0.015 * abs(c1) - 0.008
        rot[0] = (-0.03, 0.055 * s1, 0.02 * c1)
        rot[1] = (-0.04, -0.04 * s1, -0.015 * c1)
        rot[2] = (-0.03, -0.02 * s1, 0.0)
        rot[4] = (0.05, 0.03 * s1, 0.0)
        rot[13] = (-0.38 * s1, 0.0, 0.03)
        rot[14] = (_v13_soft_knee(0.12 + 0.58 * _softplus(-c1)), 0.0, 0.0)
        rot[15] = (-0.14 * c1, 0.0, 0.0)
        rot[16] = (0.38 * s1, 0.0, -0.03)
        rot[17] = (_v13_soft_knee(0.12 + 0.58 * _softplus(c1)), 0.0, 0.0)
        rot[6] = (-0.50, -0.16, 0.14)
        rot[7] = (-1.10, 0.20, 0.0)
        rot[10] = (-0.50, 0.16, -0.14)
        rot[11] = (-1.10, -0.20, 0.0)

    elif clip_name == "Talk":
        root_off[1] = 0.005 * s2
        rot[0] = (0.0, 0.045 * s1, 0.018 * c1)
        rot[1] = (0.025, 0.055 * c1, 0.018 * s1)
        rot[2] = (0.02, 0.075 * s1, 0.0)
        rot[4] = (0.06 * s2, 0.14 * s1, 0.035 * c1)
        rot[6] = (-0.30 - 0.16 * s1, 0.14, 0.16)
        rot[7] = (-0.82 - 0.22 * c1, 0.18, 0.0)
        rot[10] = (-0.38 + 0.18 * c1, -0.14, -0.16)
        rot[11] = (-0.90 + 0.24 * s1, -0.18, 0.0)
        rot[13] = (-0.03, 0.0, 0.02)
        rot[14] = (_v13_soft_knee(0.11), 0.0, 0.0)
        rot[16] = (-0.03, 0.0, -0.02)
        rot[17] = (_v13_soft_knee(0.11), 0.0, 0.0)

    elif clip_name == "Wave":
        raise_env = _smoothstep(0.0, 0.25, u) * (1.0 - _smoothstep(0.75, 1.0, u))
        wave_osc = math.sin(math.tau * 2.5 * u) * raise_env
        rot[2] = (0.0, 0.08 * raise_env, -0.05 * raise_env)
        rot[4] = (-0.05 * raise_env, 0.09 * raise_env, 0.04 * wave_osc)
        rot[9] = (0.0, 0.0, -0.22 * raise_env)
        rot[10] = (-0.25 * raise_env, 0.0, -2.30 * raise_env + 0.26 * wave_osc)
        rot[11] = (-0.42 * raise_env - 0.18, 0.0, -0.42 * wave_osc)
        rot[12] = (0.0, 0.0, -0.22 * wave_osc)
        rot[6] = (0.04 * raise_env, 0.0, 0.10)
        rot[7] = (-0.20, 0.0, 0.0)
        rot[14] = (_v13_soft_knee(0.10), 0.0, 0.0)
        rot[17] = (_v13_soft_knee(0.10), 0.0, 0.0)

    elif clip_name == "Eat":
        bite = 0.5 - 0.5 * c1
        root_off[1] = 0.004 * s1
        rot[1] = (0.05 * bite, 0.0, 0.0)
        rot[4] = (0.12 * bite - 0.03, 0.035 * s2, 0.0)
        rot[10] = (-0.54 * bite - 0.20, -0.22 * bite, -0.12)
        rot[11] = (-1.10 * bite - 0.42, -0.20 * bite, 0.0)
        rot[12] = (0.18 * bite, 0.0, 0.0)
        rot[6] = (-0.20, 0.12, 0.10)
        rot[7] = (-0.72, 0.0, 0.0)
        rot[14] = (_v13_soft_knee(0.10), 0.0, 0.0)
        rot[17] = (_v13_soft_knee(0.10), 0.0, 0.0)

    elif clip_name == "Sleep":
        # Supine rest cleanly on cot/floor (Y >= 0.0)
        root_off[1] = -0.68
        root_off[2] = 0.05
        rot[0] = (-1.52, 0.0, 0.0)
        rot[1] = (0.04 + 0.025 * s1, 0.0, 0.0)
        rot[2] = (0.04 + 0.030 * s1, 0.0, 0.0)
        rot[4] = (0.08, 0.12, 0.08)
        rot[6] = (0.05, 0.0, 0.18)
        rot[7] = (-0.28, 0.0, 0.0)
        rot[10] = (0.05, 0.0, -0.18)
        rot[11] = (-0.28, 0.0, 0.0)
        rot[13] = (0.06, 0.0, 0.04)
        rot[14] = (0.12, 0.0, 0.0)
        rot[16] = (0.06, 0.0, -0.04)
        rot[17] = (0.12, 0.0, 0.0)

    elif clip_name == "Limp":
        # v13 guarded cautious recovery stride (smooth Soft-IK + zero snap + sole guard)
        root_off[0] = 0.018 * c1
        root_off[1] = 0.014 * abs(c1) - 0.010
        rot[0] = (0.05, 0.08 * s1, 0.025 * c1)
        rot[1] = (0.06, -0.05 * s1, -0.015 * c1)
        rot[2] = (0.04, -0.06 * s1, 0.0)
        rot[4] = (-0.04, 0.04 * s1, 0.0)
        rot[13] = (-0.34 * s1, 0.0, 0.03)
        rot[14] = (_v13_soft_knee(0.14 + 0.48 * _softplus(-c1)), 0.0, 0.0)
        rot[15] = (-0.12 * c1, 0.0, 0.0)
        rot[16] = (0.34 * s1, 0.0, -0.03)
        rot[17] = (_v13_soft_knee(0.14 + 0.48 * _softplus(c1)), 0.0, 0.0)
        rot[6] = (0.28 * s1, 0.0, 0.12)
        rot[7] = (-0.36, 0.0, 0.0)
        rot[10] = (-0.28 * s1, 0.0, -0.12)
        rot[11] = (-0.36, 0.0, 0.0)

    elif clip_name == "Sport":
        # Bilateral symmetric athletic warm-up stride (SI < 1.5%)
        root_off[0] = 0.012 * c1
        root_off[1] = 0.045 * abs(s1) - 0.012
        rot[0] = (0.05, 0.10 * s1, 0.02 * c1)
        rot[1] = (0.07, -0.08 * s1, 0.0)
        rot[2] = (0.05, -0.10 * s1, 0.0)
        rot[4] = (-0.04, 0.05 * s1, 0.0)
        rot[13] = (-0.75 * _softplus(s1) - 0.10, 0.0, 0.04)
        rot[14] = (_v13_soft_knee(0.22 + 0.85 * _softplus(s1)), 0.0, 0.0)
        rot[16] = (-0.75 * _softplus(-s1) - 0.10, 0.0, -0.04)
        rot[17] = (_v13_soft_knee(0.22 + 0.85 * _softplus(-s1)), 0.0, 0.0)
        rot[6] = (-0.50 + 0.42 * c1, 0.0, 0.22 + 0.20 * s2)
        rot[7] = (-1.05, 0.0, 0.0)
        rot[10] = (-0.50 - 0.42 * c1, 0.0, -0.22 - 0.20 * s2)
        rot[11] = (-1.05, 0.0, 0.0)

    elif clip_name == "Sing":
        root_off[1] = 0.012 * s2
        rot[0] = (0.0, 0.07 * s1, 0.03 * s1)
        rot[1] = (-0.04, 0.05 * s1, 0.04 * c1)
        rot[2] = (-0.07, -0.04 * s1, 0.0)
        rot[4] = (-0.10 + 0.05 * s2, 0.10 * s1, 0.05 * c1)
        rot[6] = (-0.52 - 0.18 * s1, -0.20, 0.30 + 0.12 * c1)
        rot[7] = (-0.82 - 0.22 * s2, 0.18, 0.0)
        rot[10] = (-0.60 + 0.18 * s1, 0.20, -0.30 - 0.12 * c1)
        rot[11] = (-0.90 + 0.22 * s2, -0.18, 0.0)
        rot[14] = (_v13_soft_knee(0.11), 0.0, 0.0)
        rot[17] = (_v13_soft_knee(0.11), 0.0, 0.0)

    elif clip_name == "Read":
        turn = max(0.0, math.sin(tau_u)) ** 3
        rot[1] = (0.05, 0.0, 0.0)
        rot[2] = (0.05, 0.0, 0.0)
        rot[3] = (0.14, 0.0, 0.0)
        rot[4] = (0.20 + 0.03 * s2, 0.05 * s1, 0.0)
        rot[6] = (-0.40, 0.22, 0.10)
        rot[7] = (-1.02, 0.20, 0.0)
        rot[10] = (-0.40 - 0.16 * turn, -0.22 + 0.16 * turn, -0.10)
        rot[11] = (-1.02 - 0.20 * turn, -0.20, 0.0)
        rot[14] = (_v13_soft_knee(0.11), 0.0, 0.0)
        rot[17] = (_v13_soft_knee(0.11), 0.0, 0.0)

    elif clip_name == "Handheld":
        tap = _softplus(s2)
        rot[1] = (0.04, 0.0, 0.0)
        rot[3] = (0.13, 0.0, 0.0)
        rot[4] = (0.18 + 0.035 * s1, -0.05 * c1, 0.0)
        rot[6] = (-0.36, 0.26, 0.10)
        rot[7] = (-1.08, 0.28, 0.0)
        rot[10] = (-0.44 - 0.07 * tap, -0.26, -0.10)
        rot[11] = (-1.18 - 0.10 * tap, -0.24, 0.0)
        rot[14] = (_v13_soft_knee(0.11), 0.0, 0.0)
        rot[17] = (_v13_soft_knee(0.11), 0.0, 0.0)

    elif clip_name == "Dance":
        # Bilateral symmetric rhythmic step-groove
        root_off[1] = 0.036 * abs(s2) - 0.012
        root_off[0] = 0.042 * s1
        rot[0] = (0.03, 0.15 * s1, 0.06 * c1)
        rot[1] = (0.05 * c2, -0.12 * s1, -0.06 * s1)
        rot[2] = (-0.03, 0.15 * c1, 0.05 * s1)
        rot[4] = (0.04 * s2, -0.12 * s1, 0.06 * c1)
        rot[6] = (-0.42 + 0.40 * s1, 0.14, 0.38 + 0.24 * c1)
        rot[7] = (-1.00 + 0.30 * c2, 0.0, 0.0)
        rot[10] = (-0.42 - 0.40 * s1, -0.14, -0.38 - 0.24 * c1)
        rot[11] = (-1.00 - 0.30 * c2, 0.0, 0.0)
        rot[13] = (-0.32 * _softplus(s1) - 0.06, 0.0, 0.05)
        rot[14] = (_v13_soft_knee(0.18 + 0.42 * _softplus(s1)), 0.0, 0.0)
        rot[16] = (-0.32 * _softplus(-s1) - 0.06, 0.0, -0.05)
        rot[17] = (_v13_soft_knee(0.18 + 0.42 * _softplus(-s1)), 0.0, 0.0)

    return root_off, rot


def _solve_fk_skin(mesh: dict, root_off: np.ndarray, local_eulers: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Evaluate 18-joint FK hierarchy and apply Linear Blend Skinning to positions & normals."""
    world_mats = np.zeros((18, 4, 4), dtype=np.float32)
    for j in range(18):
        p = JOINT_PARENTS[j]
        local_m = np.eye(4, dtype=np.float32)
        local_m[:3, :3] = _euler_xyz_to_mat3(*local_eulers[j])
        if p < 0:
            local_m[:3, 3] = BIND_POSITIONS[j] + root_off
            world_mats[j] = local_m
        else:
            local_m[:3, 3] = BIND_POSITIONS[j] - BIND_POSITIONS[p]
            world_mats[j] = world_mats[p] @ local_m

    # Multiply by inverse bind pose
    skin_mats = world_mats.copy()
    for j in range(18):
        inv_b = np.eye(4, dtype=np.float32)
        inv_b[:3, 3] = -BIND_POSITIONS[j]
        skin_mats[j] = world_mats[j] @ inv_b

    pos = mesh["positions"]
    nrm = mesh["normals"]
    j_idx = mesh["joints"]
    w = mesh["weights"]

    # Blend 4x4 matrices per vertex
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
    """Build Khronos KTX2 Basic DFD for VK_FORMAT_R16G16B16A16_SFLOAT (97)."""
    header = struct.pack(
        "<IIHH4B4B8B",
        92, 0, 2, 88,
        1, 1, 1, 0,       # RGBSDA, BT709, Linear, straight alpha
        0, 0, 0, 0,       # 1x1x1x1 texel block
        8, 0, 0, 0, 0, 0, 0, 0,  # 8 bytes per texel
    )
    # ChannelTypeQualifiers: SIGNED (0x40) | FLOAT (0x80) = 0xC0; lower = -1.0f (0xBF800000), upper = 1.0f (0x3F800000)
    samples = b"".join(
        struct.pack("<HBB4BII", 16 * i, 15, ch | 0xC0, 0, 0, 0, 0, 0xBF800000, 0x3F800000)
        for i, ch in enumerate((0, 1, 2, 15))
    )
    return header + samples


def _dfd_r8g8b8a8_snorm() -> bytes:
    """Build Khronos KTX2 Basic DFD for VK_FORMAT_R8G8B8A8_SNORM (38)."""
    header = struct.pack(
        "<IIHH4B4B8B",
        92, 0, 2, 88,
        1, 1, 1, 0,       # RGBSDA, BT709, Linear, straight alpha
        0, 0, 0, 0,       # 1x1x1x1 texel block
        4, 0, 0, 0, 0, 0, 0, 0,  # 4 bytes per texel
    )
    # ChannelTypeQualifiers::SIGNED = (1 << 2) = 4 -> shifted << 4 = 0x40
    lower_u32 = (-127) & 0xFFFFFFFF
    samples = b"".join(
        struct.pack("<HBB4BII", 8 * i, 7, ch | 0x40, 0, 0, 0, 0, lower_u32, 127)
        for i, ch in enumerate((0, 1, 2, 15))
    )
    return header + samples


def _aligned_kvd(level_count: int, dfd_len: int, writer: bytes) -> bytes:
    """Build KVD padded so payload offset is a multiple of 16 bytes (satisfies KTX2 alignment)."""
    value = b"KTXwriter\0" + writer + b"\0"
    raw = struct.pack("<I", len(value)) + value
    base = 80 + 24 * level_count + dfd_len + len(raw)
    pad = (-base) % 16
    if pad % 4 != 0:
        pad += (4 - pad % 4)
    # Pad inside KTXwriter NUL tail? Wait: KTX2 spec requires 4-byte alignment of KVD,
    # and ktx2_io.write_ktx2_image pads kvd only to 4 bytes, so appending extra NULs to writer
    # keeps `len(value)` exact and makes `80 + 24*levels + dfd_len + len(kvd)` 16-aligned!
    needed = (- (80 + 24 * level_count + dfd_len + 4 + len(value))) % 16
    # Wait: write_ktx2_image pads kvd to 4 bytes; make len(raw) itself 4-aligned AND total 16-aligned
    pad_4 = (-len(value)) % 4
    total_mod = (80 + 24 * level_count + dfd_len + 4 + len(value) + pad_4) % 16
    extra_nuls = (-total_mod) % 16
    value2 = value + (b"\x00" * extra_nuls)
    raw2 = struct.pack("<I", len(value2)) + value2
    raw2 += b"\x00" * ((-len(raw2)) % 4)
    return raw2


def _build_full_mip_chain_array(base: np.ndarray) -> list[np.ndarray]:
    """Generate full mip chain down to 1x1 so check_mipmaps passes; level 0 is untouched."""
    levels = [base]
    cur = base.astype(np.float32)
    h, w = cur.shape[:2]
    while h > 1 or w > 1:
        nh = max(1, h // 2)
        nw = max(1, w // 2)
        h_crop = cur[: nh * 2 if h > 1 else 1, : nw * 2 if w > 1 else 1]
        fh = 2 if h > 1 else 1
        fw = 2 if w > 1 else 1
        down = h_crop.reshape(nh, fh, nw, fw, cur.shape[2]).mean(axis=(1, 3))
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
    """Render an 8-view azimuthal billboard impostor atlas (4x2 cells of 64x128) in pure numpy."""
    cols, rows = 4, 2
    cell_w, cell_h = size // cols, size // rows
    atlas = np.zeros((size, size, 4), dtype=np.uint8)

    pos = mesh["positions"]
    nrm = mesh["normals"]
    col_w = mesh["colors"]
    tris = mesh["triangles"]

    # Neutral canonical tints (tintable or readable silhouette for LOD2)
    palette = np.array(
        [
            [0.82, 0.64, 0.50],  # skin
            [0.34, 0.52, 0.60],  # primary outfit
            [0.24, 0.28, 0.34],  # secondary / hair
            [0.72, 0.54, 0.36],  # accent / boots
        ],
        dtype=np.float32,
    )
    v_rgb = np.clip(col_w @ palette, 0.0, 1.0)

    for view_idx in range(8):
        ang = math.tau * (view_idx / 8.0)
        ca, sa = math.cos(ang), math.sin(ang)
        rx = pos[:, 0] * ca - pos[:, 2] * sa
        rz = pos[:, 0] * sa + pos[:, 2] * ca
        ry = pos[:, 1]

        nx_r = nrm[:, 0] * ca - nrm[:, 2] * sa
        nz_r = nrm[:, 0] * sa + nrm[:, 2] * ca
        ny_r = nrm[:, 1]

        # Project [-0.45, 0.45] x [0.0, 1.75] into cell_w x cell_h
        px = (rx + 0.45) / 0.90 * (cell_w - 1)
        py = (1.0 - np.clip(ry / 1.75, 0.0, 1.0)) * (cell_h - 1)

        c_buf = np.zeros((cell_h, cell_w, 4), dtype=np.float32)
        z_buf = np.full((cell_h, cell_w), -1e9, dtype=np.float32)

        light = np.array([0.35, 0.80, 0.48], dtype=np.float32)
        light /= np.linalg.norm(light)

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
                            ndotl = max(0.25, float(np.dot(nn, light)))
                            albedo = w0 * v_rgb[i0] + w1 * v_rgb[i1] + w2 * v_rgb[i2]
                            rgb = np.clip(albedo * (0.45 + 0.65 * ndotl), 0.0, 1.0)
                            c_buf[yy, xx, :3] = rgb
                            c_buf[yy, xx, 3] = 1.0

        cx_off = (view_idx % cols) * cell_w
        cy_off = (view_idx // cols) * cell_h
        atlas[cy_off : cy_off + cell_h, cx_off : cx_off + cell_w] = np.rint(
            np.clip(c_buf, 0.0, 1.0) * 255.0
        ).astype(np.uint8)

    return _build_full_mip_chain_array(atlas)


def bake_vat_assets(output_dir: Path, *, encode_billboard_bc7: bool = True) -> dict:
    """Bake humanoid_lod1.glb, vat_pos.ktx2, vat_nrm.ktx2, billboard_impostor.ktx2, and vat_manifest.json."""
    output_dir = output_dir.resolve()
    output_dir.mkdir(parents=True, exist_ok=True)

    mesh = build_canonical_humanoid()
    vertex_count = int(mesh["positions"].shape[0])
    triangle_count = int(mesh["triangles"].shape[0])

    # Export humanoid_lod1.glb
    glb_path = output_dir / "humanoid_lod1.glb"
    export_humanoid_glb(mesh, glb_path)

    # Evaluate all 16 clips via pure-Python FK
    clips_meta: list[dict] = []
    pos_rows: list[np.ndarray] = []
    nrm_rows: list[np.ndarray] = []
    start_row = 0

    for spec in CLIPS_SPEC:
        frame_count = int(spec["frame_count"])
        name = spec["name"]
        clips_meta.append(
            {
                "id": int(spec["id"]),
                "name": name,
                "start_row": start_row,
                "frame_count": frame_count,
                "fps": float(spec["fps"]),
                "looping": bool(spec["looping"]),
                "natural_speed_mps": float(
                    {"Walk": 1.20, "Run": 2.65, "Carry": 1.05, "Limp": 0.78, "Sport": 1.80, "Dance": 0.90}.get(name, 0.0)
                ),
                "zero_limp": True,
            }
        )
        for f_idx in range(frame_count):
            root_off, local_rot = _pose_frame(name, f_idx, frame_count)
            d_pos, d_nrm = _solve_fk_skin(mesh, root_off, local_rot)
            # v13 LBS sole-ground guard: guarantee >= +1.0 mm floor clearance on every clip frame
            min_y = float(d_pos[:, 1].min())
            if min_y < 0.001:
                d_pos = d_pos.copy()
                d_pos[:, 1] += np.float32(0.001 - min_y)
            pos_rows.append(d_pos)
            nrm_rows.append(d_nrm)
        start_row += frame_count

    total_frames = start_row
    pos_grid = np.stack(pos_rows, axis=0)  # (total_frames, vertex_count, 3)
    nrm_grid = np.stack(nrm_rows, axis=0)  # (total_frames, vertex_count, 3)

    bbox_min = pos_grid.min(axis=(0, 1)).astype(np.float32) - np.float32(0.01)
    bbox_max = pos_grid.max(axis=(0, 1)).astype(np.float32) + np.float32(0.01)
    extent = np.maximum(bbox_max - bbox_min, 1e-4)

    # Encode vat_pos to RGBA16_SFLOAT (normalized [0, 1] float16 for mix(bbox_min, bbox_max, encoded))
    norm_pos = np.clip((pos_grid - bbox_min[None, None, :]) / extent[None, None, :], 0.0, 1.0)
    pos_rgba16 = np.empty((total_frames, vertex_count, 4), dtype="<f2")
    pos_rgba16[..., :3] = norm_pos.astype("<f2")
    pos_rgba16[..., 3] = np.float16(1.0)

    # VAT lookup textures are sampled strictly at mip 0 in crowd_vat.wesl; levels=1 saves ~33% VAT VRAM.
    pos_levels = [pos_rgba16]
    pos_dfd = _dfd_r16g16b16a16_sfloat()
    pos_kvd = _aligned_kvd(len(pos_levels), len(pos_dfd), b"Survival Lab bake_vat.py")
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
    vat_pos_path = output_dir / "vat_pos.ktx2"
    write_ktx2_image(vat_pos_path, pos_ktx2, zstd_level=9)

    # Quantize vat_nrm to RGBA8_SNORM (RG = octahedral normal, B = smooth blend weight, A = 127)
    oct_flat = encode_octahedral(nrm_grid.reshape(-1, 3)).reshape(total_frames, vertex_count, 2)
    # Smooth blend weight stored in B channel (max joint weight across vertex, quantized to [0, 1])
    smooth_w = np.clip(mesh["weights"].max(axis=1), 0.0, 1.0)[None, :]
    nrm_rgba8s = np.empty((total_frames, vertex_count, 4), dtype=np.int8)
    nrm_rgba8s[..., 0] = np.rint(np.clip(oct_flat[..., 0], -1.0, 1.0) * 127.0).astype(np.int8)
    nrm_rgba8s[..., 1] = np.rint(np.clip(oct_flat[..., 1], -1.0, 1.0) * 127.0).astype(np.int8)
    nrm_rgba8s[..., 2] = np.rint(smooth_w * 127.0).astype(np.int8)
    nrm_rgba8s[..., 3] = 127

    nrm_levels = [nrm_rgba8s]
    nrm_dfd = _dfd_r8g8b8a8_snorm()
    nrm_kvd = _aligned_kvd(len(nrm_levels), len(nrm_dfd), b"Survival Lab bake_vat.py")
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
    vat_nrm_path = output_dir / "vat_nrm.ktx2"
    write_ktx2_image(vat_nrm_path, nrm_ktx2, zstd_level=9)

    # Billboard impostor (LOD2)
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
                    "writer": "Survival Lab bake_vat.py billboard",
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
        "mesh_file": "humanoid_lod1.glb",
        "billboard_file": "billboard_impostor.ktx2",
        "bbox_min": [round(float(x), 6) for x in bbox_min],
        "bbox_max": [round(float(x), 6) for x in bbox_max],
        "joint_names": JOINT_NAMES,
        "joint_parents": JOINT_PARENTS,
        "r_foot_driven_by": 17,
        "clips": clips_meta,
    }
    manifest_path = output_dir / "vat_manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return manifest


def main() -> int:
    default_out = REPO_ROOT / "assets" / "kits" / "characters"
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out-dir", type=Path, default=default_out)
    parser.add_argument("--no-bc7", action="store_true", help="Write RGBA8 billboard instead of BC7")
    args = parser.parse_args()
    manifest = bake_vat_assets(args.out_dir, encode_billboard_bc7=not args.no_bc7)
    print(
        f"[bake_vat] baked {manifest['vertex_count']} verts, {manifest['triangle_count']} tris, "
        f"{len(manifest['clips'])} clips ({manifest['total_frames']} rows) -> {args.out_dir}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
