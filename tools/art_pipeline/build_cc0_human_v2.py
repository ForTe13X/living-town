#!/usr/bin/env python3
"""100% CC0 / Procedural 72-Joint Parametric Character & Modular Wardrobe Compiler.

Runs inside Blender 5.2.2 LTS (`blender.exe --background --python ...`) and emits
under `assets/kits/characters/`:
  - `cc0_human_v2_lod0.glb`     72-joint rig (incl. articulated fingers, eyeballs, jaw)
                                + 42 morph targets (12 face PCA + 6 soma + 24 ARKit FACS)
  - `cc0_human_v2_lod1.glb`     38-joint mid-field rig + 6 soma morphs
  - `modular_wardrobe_v2.glb`   36 garments (COLOR_0 OGC cloth metadata)
                                + 48 hairstyles + 16 footwear meshes (FootwearSpecV12)
  - `textures/*.ktx2`           Shared BC7_SRGB / BC7_UNORM / BC5_UNORM 2D maps &
                                2D texture arrays (`layer_count > 1`) with full mip chains

Hard Licensing Gate (`PAID_OUTSIDE_LOCAL = 0`):
  100% procedural geometry & procedural numpy/art_baker textures only.
"""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import struct
import sys
import tempfile
from typing import Any

try:
    import bmesh
    import bpy
    from mathutils import Vector
except ImportError:  # Allow pure-Python KTX2 texture baking outside Blender
    bmesh = None  # type: ignore[assignment]
    bpy = None  # type: ignore[assignment]
    Vector = None  # type: ignore[assignment]
import numpy as np

ART_PIPELINE_DIR = Path(__file__).resolve().parent
REPO_ROOT = ART_PIPELINE_DIR.parents[1]
if str(ART_PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(ART_PIPELINE_DIR))

from ktx2_io import (  # noqa: E402
    SUPERCOMPRESSION_ZSTD,
    Ktx2Image,
    batch_encode_raw_mips,
    read_ktx2,
    write_ktx2_image,
)

# ---------------------------------------------------------------------------
# 1. Exact 72-joint (LOD0) & 38-joint (LOD1) CC0 Skeletal Hierarchies
#    Coordinates are glTF Y-up (+Y up, +Z forward, feet at Y = 0.000 m).
# ---------------------------------------------------------------------------

JOINTS_72: list[tuple[str, int, tuple[float, float, float], tuple[float, float, float]]] = [
    # (name, parent_idx, head_xyz_yup, tail_xyz_yup)
    # --- Core Spine / Head / Eyes / Face (0..15) ---
    ("Hips", -1, (0.000, 0.900, 0.000), (0.000, 1.000, 0.000)),
    ("Spine", 0, (0.000, 1.000, 0.000), (0.000, 1.110, 0.000)),
    ("Spine1", 1, (0.000, 1.110, 0.000), (0.000, 1.220, 0.000)),
    ("Spine2", 2, (0.000, 1.220, 0.000), (0.000, 1.320, 0.000)),
    ("Chest", 3, (0.000, 1.320, 0.000), (0.000, 1.410, 0.000)),
    ("Neck", 4, (0.000, 1.410, 0.000), (0.000, 1.470, 0.005)),
    ("Neck1", 5, (0.000, 1.470, 0.005), (0.000, 1.525, 0.010)),
    ("Head", 6, (0.000, 1.525, 0.010), (0.000, 1.695, 0.010)),
    ("Jaw", 7, (0.000, 1.540, 0.025), (0.000, 1.515, 0.088)),
    ("MouthCenter", 8, (0.000, 1.542, 0.095), (0.000, 1.542, 0.115)),
    ("L_Eye", 7, (-0.032, 1.602, 0.082), (-0.032, 1.602, 0.112)),
    ("R_Eye", 7, (0.032, 1.602, 0.082), (0.032, 1.602, 0.112)),
    ("L_EyelidUpper", 7, (-0.032, 1.614, 0.082), (-0.032, 1.610, 0.112)),
    ("R_EyelidUpper", 7, (0.032, 1.614, 0.082), (0.032, 1.610, 0.112)),
    ("L_Brow", 7, (-0.034, 1.628, 0.082), (-0.034, 1.630, 0.110)),
    ("R_Brow", 7, (0.034, 1.628, 0.082), (0.034, 1.630, 0.110)),
    # --- Left Arm + Twist + 15 Finger Phalanges (16..36) ---
    ("L_Shoulder", 4, (-0.045, 1.380, 0.000), (-0.165, 1.385, 0.000)),
    ("L_UpperArm", 16, (-0.165, 1.385, 0.000), (-0.425, 1.385, 0.000)),
    ("L_UpperArmTwist", 17, (-0.295, 1.385, 0.000), (-0.375, 1.385, 0.000)),
    ("L_Forearm", 17, (-0.425, 1.385, 0.000), (-0.670, 1.385, 0.005)),
    ("L_ForearmTwist", 19, (-0.545, 1.385, 0.002), (-0.625, 1.385, 0.004)),
    ("L_Hand", 19, (-0.670, 1.385, 0.005), (-0.755, 1.385, 0.008)),
    ("L_Thumb1", 21, (-0.688, 1.380, 0.025), (-0.712, 1.376, 0.045)),
    ("L_Thumb2", 22, (-0.712, 1.376, 0.045), (-0.734, 1.373, 0.062)),
    ("L_Thumb3", 23, (-0.734, 1.373, 0.062), (-0.752, 1.371, 0.076)),
    ("L_Index1", 21, (-0.750, 1.387, 0.024), (-0.782, 1.387, 0.025)),
    ("L_Index2", 25, (-0.782, 1.387, 0.025), (-0.806, 1.386, 0.026)),
    ("L_Index3", 26, (-0.806, 1.386, 0.026), (-0.824, 1.385, 0.026)),
    ("L_Middle1", 21, (-0.754, 1.388, 0.008), (-0.788, 1.388, 0.008)),
    ("L_Middle2", 28, (-0.788, 1.388, 0.008), (-0.815, 1.387, 0.008)),
    ("L_Middle3", 29, (-0.815, 1.387, 0.008), (-0.834, 1.386, 0.008)),
    ("L_Ring1", 21, (-0.751, 1.387, -0.008), (-0.783, 1.387, -0.008)),
    ("L_Ring2", 31, (-0.783, 1.387, -0.008), (-0.807, 1.386, -0.009)),
    ("L_Ring3", 32, (-0.807, 1.386, -0.009), (-0.825, 1.385, -0.009)),
    ("L_Pinky1", 21, (-0.744, 1.385, -0.022), (-0.768, 1.385, -0.023)),
    ("L_Pinky2", 34, (-0.768, 1.385, -0.023), (-0.786, 1.384, -0.024)),
    ("L_Pinky3", 35, (-0.786, 1.384, -0.024), (-0.801, 1.383, -0.024)),
    # --- Right Arm + Twist + 15 Finger Phalanges (37..57) ---
    ("R_Shoulder", 4, (0.045, 1.380, 0.000), (0.165, 1.385, 0.000)),
    ("R_UpperArm", 37, (0.165, 1.385, 0.000), (0.425, 1.385, 0.000)),
    ("R_UpperArmTwist", 38, (0.295, 1.385, 0.000), (0.375, 1.385, 0.000)),
    ("R_Forearm", 38, (0.425, 1.385, 0.000), (0.670, 1.385, 0.005)),
    ("R_ForearmTwist", 40, (0.545, 1.385, 0.002), (0.625, 1.385, 0.004)),
    ("R_Hand", 40, (0.670, 1.385, 0.005), (0.755, 1.385, 0.008)),
    ("R_Thumb1", 42, (0.688, 1.380, 0.025), (0.712, 1.376, 0.045)),
    ("R_Thumb2", 43, (0.712, 1.376, 0.045), (0.734, 1.373, 0.062)),
    ("R_Thumb3", 44, (0.734, 1.373, 0.062), (0.752, 1.371, 0.076)),
    ("R_Index1", 42, (0.750, 1.387, 0.024), (0.782, 1.387, 0.025)),
    ("R_Index2", 46, (0.782, 1.387, 0.025), (0.806, 1.386, 0.026)),
    ("R_Index3", 47, (0.806, 1.386, 0.026), (0.824, 1.385, 0.026)),
    ("R_Middle1", 42, (0.754, 1.388, 0.008), (0.788, 1.388, 0.008)),
    ("R_Middle2", 49, (0.788, 1.388, 0.008), (0.815, 1.387, 0.008)),
    ("R_Middle3", 50, (0.815, 1.387, 0.008), (0.834, 1.386, 0.008)),
    ("R_Ring1", 42, (0.751, 1.387, -0.008), (0.783, 1.387, -0.008)),
    ("R_Ring2", 52, (0.783, 1.387, -0.008), (0.807, 1.386, -0.009)),
    ("R_Ring3", 53, (0.807, 1.386, -0.009), (0.825, 1.385, -0.009)),
    ("R_Pinky1", 42, (0.744, 1.385, -0.022), (0.768, 1.385, -0.023)),
    ("R_Pinky2", 55, (0.768, 1.385, -0.023), (0.786, 1.384, -0.024)),
    ("R_Pinky3", 56, (0.786, 1.384, -0.024), (0.801, 1.383, -0.024)),
    # --- Left Leg + Twist + Foot / Heel / Toes (58..64) ---
    ("L_Thigh", 0, (-0.095, 0.865, 0.000), (-0.095, 0.460, 0.008)),
    ("L_ThighTwist", 58, (-0.095, 0.660, 0.004), (-0.095, 0.560, 0.006)),
    ("L_Shin", 58, (-0.095, 0.460, 0.008), (-0.095, 0.075, 0.000)),
    ("L_Foot", 60, (-0.095, 0.075, 0.000), (-0.095, 0.032, 0.115)),
    ("L_Heel", 61, (-0.095, 0.040, -0.035), (-0.095, 0.005, -0.055)),
    ("L_ToeBase", 61, (-0.095, 0.032, 0.115), (-0.095, 0.014, 0.180)),
    ("L_ToeTip", 63, (-0.095, 0.014, 0.180), (-0.095, 0.010, 0.215)),
    # --- Right Leg + Twist + Foot / Heel / Toes (65..71) ---
    ("R_Thigh", 0, (0.095, 0.865, 0.000), (0.095, 0.460, 0.008)),
    ("R_ThighTwist", 65, (0.095, 0.660, 0.004), (0.095, 0.560, 0.006)),
    ("R_Shin", 65, (0.095, 0.460, 0.008), (0.095, 0.075, 0.000)),
    ("R_Foot", 67, (0.095, 0.075, 0.000), (0.095, 0.032, 0.115)),
    ("R_Heel", 68, (0.095, 0.040, -0.035), (0.095, 0.005, -0.055)),
    ("R_ToeBase", 68, (0.095, 0.032, 0.115), (0.095, 0.014, 0.180)),
    ("R_ToeTip", 70, (0.095, 0.014, 0.180), (0.095, 0.010, 0.215)),
]

JOINTS_38: list[tuple[str, int, tuple[float, float, float], tuple[float, float, float]]] = [
    # Core (0..5)
    ("Hips", -1, (0.000, 0.900, 0.000), (0.000, 1.080, 0.000)),
    ("Spine", 0, (0.000, 1.080, 0.000), (0.000, 1.260, 0.000)),
    ("Chest", 1, (0.000, 1.260, 0.000), (0.000, 1.410, 0.000)),
    ("Neck", 2, (0.000, 1.410, 0.000), (0.000, 1.525, 0.010)),
    ("Head", 3, (0.000, 1.525, 0.010), (0.000, 1.695, 0.010)),
    ("Jaw", 4, (0.000, 1.540, 0.025), (0.000, 1.515, 0.088)),
    # Left Arm (6..16)
    ("L_Shoulder", 2, (-0.045, 1.380, 0.000), (-0.165, 1.385, 0.000)),
    ("L_UpperArm", 6, (-0.165, 1.385, 0.000), (-0.425, 1.385, 0.000)),
    ("L_Forearm", 7, (-0.425, 1.385, 0.000), (-0.670, 1.385, 0.005)),
    ("L_Hand", 8, (-0.670, 1.385, 0.005), (-0.755, 1.385, 0.008)),
    ("L_Thumb1", 9, (-0.688, 1.380, 0.025), (-0.725, 1.374, 0.056)),
    ("L_Thumb2", 10, (-0.725, 1.374, 0.056), (-0.752, 1.371, 0.076)),
    ("L_Index1", 9, (-0.750, 1.387, 0.024), (-0.790, 1.387, 0.025)),
    ("L_Index2", 12, (-0.790, 1.387, 0.025), (-0.824, 1.385, 0.026)),
    ("L_Middle1", 9, (-0.754, 1.388, 0.008), (-0.834, 1.386, 0.008)),
    ("L_Ring1", 9, (-0.751, 1.387, -0.008), (-0.825, 1.385, -0.009)),
    ("L_Pinky1", 9, (-0.744, 1.385, -0.022), (-0.801, 1.383, -0.024)),
    # Right Arm (17..27)
    ("R_Shoulder", 2, (0.045, 1.380, 0.000), (0.165, 1.385, 0.000)),
    ("R_UpperArm", 17, (0.165, 1.385, 0.000), (0.425, 1.385, 0.000)),
    ("R_Forearm", 18, (0.425, 1.385, 0.000), (0.670, 1.385, 0.005)),
    ("R_Hand", 19, (0.670, 1.385, 0.005), (0.755, 1.385, 0.008)),
    ("R_Thumb1", 20, (0.688, 1.380, 0.025), (0.725, 1.374, 0.056)),
    ("R_Thumb2", 21, (0.725, 1.374, 0.056), (0.752, 1.371, 0.076)),
    ("R_Index1", 20, (0.750, 1.387, 0.024), (0.790, 1.387, 0.025)),
    ("R_Index2", 23, (0.790, 1.387, 0.025), (0.824, 1.385, 0.026)),
    ("R_Middle1", 20, (0.754, 1.388, 0.008), (0.834, 1.386, 0.008)),
    ("R_Ring1", 20, (0.751, 1.387, -0.008), (0.825, 1.385, -0.009)),
    ("R_Pinky1", 20, (0.744, 1.385, -0.022), (0.801, 1.383, -0.024)),
    # Left Leg (28..32)
    ("L_Thigh", 0, (-0.095, 0.865, 0.000), (-0.095, 0.460, 0.008)),
    ("L_Shin", 28, (-0.095, 0.460, 0.008), (-0.095, 0.075, 0.000)),
    ("L_Foot", 29, (-0.095, 0.075, 0.000), (-0.095, 0.032, 0.115)),
    ("L_Heel", 30, (-0.095, 0.040, -0.035), (-0.095, 0.005, -0.055)),
    ("L_ToeBase", 30, (-0.095, 0.032, 0.115), (-0.095, 0.010, 0.215)),
    # Right Leg (33..37)
    ("R_Thigh", 0, (0.095, 0.865, 0.000), (0.095, 0.460, 0.008)),
    ("R_Shin", 33, (0.095, 0.460, 0.008), (0.095, 0.075, 0.000)),
    ("R_Foot", 34, (0.095, 0.075, 0.000), (0.095, 0.032, 0.115)),
    ("R_Heel", 35, (0.095, 0.040, -0.035), (0.095, 0.005, -0.055)),
    ("R_ToeBase", 35, (0.095, 0.032, 0.115), (0.095, 0.010, 0.215)),
]

assert len(JOINTS_72) == 72
assert len(JOINTS_38) == 38

# 42 Morph Targets on LOD0: 12 Face PCA + 6 Soma + 24 ARKit FACS
FACE_PCA_MORPHS: list[str] = [
    "pca_00_jaw_width",
    "pca_01_jaw_height",
    "pca_02_chin_proj",
    "pca_03_nose_length",
    "pca_04_nose_width",
    "pca_05_nose_bridge",
    "pca_06_brow_ridge",
    "pca_07_eye_spacing",
    "pca_08_eye_size",
    "pca_09_cheek_prominence",
    "pca_10_lip_fullness",
    "pca_11_face_roundness",
]

SOMA_MORPHS: list[str] = [
    "soma_00_height",
    "soma_01_bmi",
    "soma_02_muscle",
    "soma_03_shoulder_width",
    "soma_04_hip_width",
    "soma_05_torso_ratio",
]

ARKIT_FACS_MORPHS: list[str] = [
    "eyeBlinkLeft",
    "eyeBlinkRight",
    "eyeLookUpLeft",
    "eyeLookUpRight",
    "eyeLookDownLeft",
    "eyeLookDownRight",
    "eyeWideLeft",
    "eyeWideRight",
    "browInnerUp",
    "browDownLeft",
    "browDownRight",
    "browOuterUpLeft",
    "browOuterUpRight",
    "jawOpen",
    "mouthSmileLeft",
    "mouthSmileRight",
    "mouthFrownLeft",
    "mouthFrownRight",
    "mouthPucker",
    "mouthFunnel",
    "cheekPuff",
    "cheekSquintLeft",
    "cheekSquintRight",
    "noseSneerLeft",
]

assert len(FACE_PCA_MORPHS) == 12
assert len(SOMA_MORPHS) == 6
assert len(ARKIT_FACS_MORPHS) == 24
MORPHS_42: list[str] = FACE_PCA_MORPHS + SOMA_MORPHS + ARKIT_FACS_MORPHS

# 16 Footwear specs matching `sandbox_world::biomech_v12::FootwearSpecV12::CATALOG_16`
FOOTWEAR_CATALOG_16: list[tuple[str, float, float, float, str]] = [
    # (slug, heel_height_mm, platform_mm, shaft_height_cm, kind)
    ("shoe_00_patent_stiletto_pump", 95.0, 7.0, 6.2, "pump"),
    ("shoe_01_sculpted_platform_heel", 82.0, 22.0, 10.5, "platform"),
    ("shoe_02_parisian_kitten_slingback", 46.0, 6.0, 5.8, "pump"),
    ("shoe_03_tall_equestrian_boot", 32.0, 10.0, 39.0, "boot"),
    ("shoe_04_lug_sole_combat_boot", 38.0, 18.0, 21.0, "boot"),
    ("shoe_05_savile_chelsea_ankle_boot", 42.0, 11.0, 16.0, "boot"),
    ("shoe_06_heritage_western_boot", 46.0, 9.0, 27.0, "boot"),
    ("shoe_07_carbon_tech_runner", 38.0, 22.0, 10.2, "sneaker"),
    ("shoe_08_minimalist_court_sneaker", 22.0, 18.0, 9.0, "sneaker"),
    ("shoe_09_hand_welted_penny_loafer", 24.0, 9.0, 7.0, "loafer"),
    ("shoe_10_soft_leather_ballet_flat", 12.0, 5.5, 5.5, "loafer"),
    ("shoe_11_mediterranean_cork_sandal", 28.0, 17.0, 9.8, "sandal"),
    ("shoe_12_cloth_sole_scholar_slipper", 20.0, 14.0, 6.0, "loafer"),
    ("shoe_13_silk_trimmed_riding_boot", 24.0, 15.0, 30.0, "boot"),
    ("shoe_14_woven_straw_mountain_sandal", 16.0, 13.0, 14.0, "sandal"),
    ("shoe_15_reinforced_alpine_field_boot", 34.0, 14.0, 38.0, "boot"),
]

# 36 Garments: 12 Inner (layer=0), 12 Bottom (layer=1), 12 Outer (layer=2)
GARMENT_SPECS_36: list[tuple[str, int, str, float, float]] = [
    # (name, layer 0..2, silhouette_kind, bubble_mm, compliance)
    # --- Layer 0: Inner Tops (12) ---
    ("garment_00_crew_tee", 0, "tee", 7.0, 0.14),
    ("garment_01_vneck_tee", 0, "vneck", 7.0, 0.15),
    ("garment_02_oxford_shirt", 0, "shirt", 8.0, 0.10),
    ("garment_03_poplin_blouse", 0, "blouse", 8.0, 0.18),
    ("garment_04_turtleneck", 0, "turtleneck", 7.5, 0.16),
    ("garment_05_linen_tunic", 0, "tunic", 9.0, 0.24),
    ("garment_06_breton_jersey", 0, "longsleeve", 7.5, 0.16),
    ("garment_07_polo_shirt", 0, "polo", 7.5, 0.12),
    ("garment_08_clinic_scrub_top", 0, "scrub", 8.5, 0.14),
    ("garment_09_thermal_henley", 0, "longsleeve", 7.0, 0.14),
    ("garment_10_sleeveless_tank", 0, "tank", 6.5, 0.16),
    ("garment_11_flannel_workshirt", 0, "shirt", 8.5, 0.12),
    # --- Layer 1: Bottoms (12) ---
    ("garment_12_tailored_trousers", 1, "trousers", 10.0, 0.10),
    ("garment_13_work_denim_jeans", 1, "trousers", 10.5, 0.08),
    ("garment_14_pleated_midi_skirt", 1, "skirt_midi", 14.0, 0.34),
    ("garment_15_aline_mini_skirt", 1, "skirt_short", 13.0, 0.28),
    ("garment_16_chinos_straight", 1, "trousers", 10.0, 0.11),
    ("garment_17_cargo_utility_pants", 1, "cargo", 11.5, 0.09),
    ("garment_18_knee_shorts", 1, "shorts", 10.5, 0.12),
    ("garment_19_wool_dress_slacks", 1, "trousers", 10.0, 0.12),
    ("garment_20_flowing_maxi_skirt", 1, "skirt_maxi", 15.0, 0.40),
    ("garment_21_culottes_wide", 1, "culottes", 13.0, 0.26),
    ("garment_22_athletic_joggers", 1, "joggers", 10.5, 0.15),
    ("garment_23_carpenter_overalls", 1, "overalls", 12.0, 0.08),
    # --- Layer 2: Outer Layers (12) ---
    ("garment_24_parisian_trench", 2, "trench", 16.0, 0.28),
    ("garment_25_wool_overcoat", 2, "overcoat", 16.5, 0.24),
    ("garment_26_tailored_blazer", 2, "blazer", 13.5, 0.12),
    ("garment_27_alpine_parka", 2, "parka", 17.5, 0.16),
    ("garment_28_denim_trucker_jacket", 2, "jacket", 13.5, 0.09),
    ("garment_29_chunky_cardigan", 2, "cardigan", 14.5, 0.26),
    ("garment_30_artisan_chef_apron", 2, "apron", 15.0, 0.36),
    ("garment_31_rain_slicker", 2, "raincoat", 16.0, 0.22),
    ("garment_32_tweed_sportcoat", 2, "blazer", 13.5, 0.14),
    ("garment_33_quilted_vest", 2, "vest", 14.0, 0.12),
    ("garment_34_hooded_pullover", 2, "hoodie", 14.5, 0.22),
    ("garment_35_draped_shawl_wrap", 2, "shawl", 17.0, 0.42),
]

# 48 Hairstyles (indices 0..47)
HAIR_CATEGORIES: list[tuple[str, str]] = [
    ("buzz_crop", "cap"),
    ("crew_cut", "cap"),
    ("classic_side_part", "part"),
    ("tousled_quiff", "quiff"),
    ("slick_pompadour", "quiff"),
    ("french_bob", "bob"),
    ("chin_asym_bob", "bob"),
    ("blunt_bangs_bob", "bob"),
    ("layered_shoulder", "shoulder"),
    ("wavy_lob", "shoulder"),
    ("curly_shag", "curly"),
    ("voluminous_afro", "afro"),
    ("tapered_fade_coils", "afro"),
    ("high_ponytail", "pony"),
    ("low_sleek_pony", "pony"),
    ("messy_top_bun", "bun"),
    ("chignon_low_bun", "bun"),
    ("twin_space_buns", "twinbun"),
    ("single_french_braid", "braid_back"),
    ("twin_braids", "braid_twin"),
    ("crown_braid_halo", "halo"),
    ("long_straight_center", "long"),
    ("long_layered_waves", "long"),
    ("long_cascading_curls", "long_curl"),
]


def _yup_to_blender(v: tuple[float, float, float]) -> tuple[float, float, float]:
    """Convert glTF Y-up (+Y up, +Z forward) to Blender Z-up (+Z up, -Y forward)."""
    x, y, z = v
    return (x, -z, y)


def _srgb_to_linear(x: np.ndarray) -> np.ndarray:
    return np.where(x <= 0.04045, x / 12.92, ((np.maximum(x, 0.0) + 0.055) / 1.055) ** 2.4)


def _linear_to_srgb(x: np.ndarray) -> np.ndarray:
    x = np.clip(x, 0.0, 1.0)
    return np.where(x <= 0.0031308, x * 12.92, 1.055 * np.maximum(x, 0.0) ** (1.0 / 2.4) - 0.055)


def _halve_periodic(arr: np.ndarray) -> np.ndarray:
    across = (
        np.roll(arr, 1, axis=1)
        + 3.0 * arr
        + 3.0 * np.roll(arr, -1, axis=1)
        + np.roll(arr, -2, axis=1)
    )[:, ::2] * 0.125
    return (
        np.roll(across, 1, axis=0)
        + 3.0 * across
        + 3.0 * np.roll(across, -1, axis=0)
        + np.roll(across, -2, axis=0)
    )[::2] * 0.125


def _periodic_bandpass(
    size: int,
    seed: int,
    f_lo: float,
    f_hi: float,
    aniso_x: float = 1.0,
    aniso_y: float = 1.0,
) -> np.ndarray:
    rng = np.random.default_rng(seed)
    white = rng.standard_normal((size, size)).astype(np.float32)
    spec = np.fft.rfft2(white)
    fy = np.fft.fftfreq(size)[:, None] * size * aniso_y
    fx = np.fft.rfftfreq(size)[None, :] * size * aniso_x
    r = np.sqrt(fx * fx + fy * fy)
    mask = np.exp(-((r / max(f_hi, 1.0)) ** 2)) * (1.0 - np.exp(-((r / max(f_lo, 0.5)) ** 2)))
    out = np.fft.irfft2(spec * mask, s=(size, size)).astype(np.float32)
    lo, hi = float(out.min()), float(out.max())
    return (out - lo) / max(1e-6, hi - lo)


def _make_pbr_mips(
    diff_srgb: np.ndarray,
    height: np.ndarray,
    ao: np.ndarray,
    rough: np.ndarray,
    bump_strength: float = 3.2,
    alpha: np.ndarray | None = None,
) -> dict[str, list[np.ndarray]]:
    """Build linear-space + Toksvig normal-to-roughness full mip chain (down to 1x1)."""
    size = height.shape[0]
    lin_rgb = _srgb_to_linear(np.clip(diff_srgb, 0.0, 1.0).astype(np.float32))
    a_cur = np.ones((size, size), dtype=np.float32) if alpha is None else np.clip(alpha, 0.0, 1.0).astype(np.float32)
    ao_cur = np.clip(ao, 0.35, 1.0).astype(np.float32)
    r_cur = np.clip(rough, 0.05, 0.98).astype(np.float32)

    dx = (np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)) * 0.5 * bump_strength
    dy = (np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)) * 0.5 * bump_strength
    n_cur = np.stack((-dx, dy, np.ones_like(dx)), axis=2).astype(np.float32)
    n_cur /= np.maximum(np.linalg.norm(n_cur, axis=2, keepdims=True), 1e-6)

    levels: dict[str, list[np.ndarray]] = {"Diffuse": [], "nor_gl": [], "arm": []}
    while True:
        n_len = np.clip(np.linalg.norm(n_cur, axis=2), 1e-4, 1.0)
        n_unit = n_cur / n_len[..., None]
        toksvig = np.clip((1.0 - n_len) / (2.0 * np.maximum(n_len, 0.25)), 0.0, 0.45)
        r_mip = np.sqrt(np.clip(r_cur * r_cur + toksvig, 0.0025, 1.0))

        d_u8 = np.rint(
            np.clip(np.concatenate((_linear_to_srgb(lin_rgb), a_cur[..., None]), axis=2), 0.0, 1.0) * 255.0
        ).astype(np.uint8)
        n_u8 = np.rint(
            np.clip(np.concatenate((n_unit * 0.5 + 0.5, np.ones((*ao_cur.shape, 1), dtype=np.float32)), axis=2), 0.0, 1.0)
            * 255.0
        ).astype(np.uint8)
        a_u8 = np.rint(
            np.clip(np.stack((ao_cur, r_mip, np.zeros_like(ao_cur), np.ones_like(ao_cur)), axis=2), 0.0, 1.0)
            * 255.0
        ).astype(np.uint8)

        levels["Diffuse"].append(d_u8)
        levels["nor_gl"].append(n_u8)
        levels["arm"].append(a_u8)

        if lin_rgb.shape[0] == 1:
            return levels
        lin_rgb = _halve_periodic(lin_rgb)
        a_cur = _halve_periodic(a_cur)
        ao_cur = _halve_periodic(ao_cur)
        n_cur = (
            n_cur[0::2, 0::2] + n_cur[0::2, 1::2] + n_cur[1::2, 0::2] + n_cur[1::2, 1::2]
        ) * 0.25
        r_var = r_cur * r_cur
        r_cur = np.sqrt(
            (r_var[0::2, 0::2] + r_var[0::2, 1::2] + r_var[1::2, 0::2] + r_var[1::2, 1::2]) * 0.25
        )


def _gen_skin_layer(layer_idx: int, size: int = 512) -> dict[str, list[np.ndarray]]:
    pores = _periodic_bandpass(size, 7100 + layer_idx * 17, 18.0, 96.0)
    micro = _periodic_bandpass(size, 7200 + layer_idx * 19, 6.0, 32.0, aniso_x=1.4, aniso_y=0.7)
    mottle = _periodic_bandpass(size, 7300 + layer_idx * 23, 2.0, 9.0)
    if layer_idx == 0:  # Smooth youthful skin
        h = 0.50 * pores + 0.30 * micro + 0.20 * mottle
        rgb = np.stack((0.95 + 0.04 * mottle, 0.93 + 0.02 * mottle, 0.91 + 0.01 * mottle), axis=2)
        rough = 0.44 + 0.12 * (1.0 - pores)
    elif layer_idx == 1:  # Freckled sun-warmed skin
        freckle = np.clip((_periodic_bandpass(size, 7401, 14.0, 48.0) - 0.68) * 3.0, 0.0, 1.0)
        h = 0.55 * pores + 0.30 * micro + 0.15 * mottle
        rgb = np.stack(
            (0.95 - 0.12 * freckle, 0.92 - 0.18 * freckle, 0.89 - 0.22 * freckle),
            axis=2,
        )
        rough = 0.46 + 0.14 * (1.0 - pores)
    elif layer_idx == 2:  # Mature weathered dermal creases
        wrinkle = _periodic_bandpass(size, 7402, 6.0, 26.0, aniso_x=0.35, aniso_y=1.0)
        h = 0.38 * pores + 0.44 * wrinkle + 0.18 * mottle
        rgb = np.stack((0.92 + 0.05 * mottle, 0.89 + 0.03 * mottle, 0.87 + 0.02 * mottle), axis=2)
        rough = 0.50 + 0.16 * (1.0 - wrinkle)
    else:  # Eye sclera / iris / lip pigment micro-detail
        yy, xx = np.mgrid[0:size, 0:size].astype(np.float32) / size - 0.5
        rad = np.sqrt(xx * xx + yy * yy)
        ang = np.arctan2(yy, xx)
        iris_fibers = 0.5 + 0.5 * np.sin(ang * 48.0 + mottle * 3.0)
        is_iris = rad < 0.28
        is_pupil = rad < 0.10
        h = np.where(is_iris, 0.4 + 0.4 * iris_fibers, 0.6 + 0.15 * pores)
        base_r = np.where(is_pupil, 0.04, np.where(is_iris, 0.34 + 0.22 * iris_fibers, 0.95))
        base_g = np.where(is_pupil, 0.04, np.where(is_iris, 0.44 + 0.18 * iris_fibers, 0.94))
        base_b = np.where(is_pupil, 0.05, np.where(is_iris, 0.52 + 0.14 * iris_fibers, 0.93))
        rgb = np.stack((base_r, base_g, base_b), axis=2)
        rough = np.where(is_iris, 0.10, 0.14)
    ao = np.clip(0.86 + 0.14 * h, 0.72, 1.0)
    return _make_pbr_mips(rgb, h, ao, rough, bump_strength=2.2)


def _gen_fabric_layer(layer_idx: int, size: int = 512) -> dict[str, list[np.ndarray]]:
    y = np.arange(size, dtype=np.float32)[:, None]
    x = np.arange(size, dtype=np.float32)[None, :]
    slub = _periodic_bandpass(size, 8100 + layer_idx * 31, 10.0, 56.0)
    fine = _periodic_bandpass(size, 8200 + layer_idx * 37, 28.0, 110.0)

    if layer_idx % 4 == 0:  # Twill / Herringbone
        col = ((x / 16.0).astype(np.int32)) % 2
        diag = np.where(col == 0, x + y, -x + y) if layer_idx == 4 else (x + y)
        weave = 0.5 + 0.5 * np.sin(diag * (math.tau / 8.0))
        h = 0.52 * weave + 0.28 * slub + 0.20 * fine
        rough = 0.78 + 0.14 * (1.0 - h)
        strength = 4.2
    elif layer_idx % 4 == 1:  # Poplin / Plain weave
        wx = 0.5 + 0.5 * np.sin(x * (math.tau / 4.0))
        wy = 0.5 + 0.5 * np.sin(y * (math.tau / 4.0))
        h = 0.42 * wx * wy + 0.33 * slub + 0.25 * fine
        rough = 0.74 + 0.14 * (1.0 - h)
        strength = 3.2
    elif layer_idx % 4 == 2:  # Rib Knit / Cable
        rib = 0.5 + 0.5 * np.sin(x * (math.tau / 10.0))
        stitch = 0.5 + 0.5 * np.sin(y * (math.tau / 6.0))
        h = 0.50 * rib + 0.25 * stitch + 0.25 * slub
        rough = 0.84 + 0.12 * (1.0 - h)
        strength = 4.8
    else:  # Leather / Technical Matte / Sole Tread
        if layer_idx == 11:  # Lug sole tread
            lug_x = np.abs(np.sin(x * (math.tau / 32.0))) > 0.35
            lug_y = np.abs(np.sin(y * (math.tau / 32.0))) > 0.35
            h = np.where(lug_x & lug_y, 0.85, 0.20) + 0.15 * fine
            rough = 0.68 + 0.18 * (1.0 - h)
            strength = 5.4
        else:  # Pebbled leather / waxed canvas
            h = 0.55 * fine + 0.45 * slub
            rough = 0.44 + 0.22 * (1.0 - h) if layer_idx == 7 else 0.64 + 0.16 * (1.0 - h)
            strength = 3.8

    shade = np.clip(0.78 + 0.18 * h + 0.04 * (slub - 0.5), 0.68, 1.0)
    rgb = np.stack((shade, shade * 0.99, shade * 0.97), axis=2)
    ao = np.clip(0.68 + 0.32 * h, 0.60, 1.0)
    return _make_pbr_mips(rgb, h, ao, rough, bump_strength=strength)


def _gen_hair_layer(layer_idx: int, size: int = 512) -> dict[str, list[np.ndarray]]:
    strands = _periodic_bandpass(size, 9100 + layer_idx * 29, 32.0, 160.0, aniso_x=0.14, aniso_y=1.0)
    locks = _periodic_bandpass(size, 9200 + layer_idx * 41, 6.0, 32.0, aniso_x=0.20, aniso_y=1.0)
    if layer_idx in (2, 3):  # Curly / Coil
        y = np.arange(size, dtype=np.float32)[:, None]
        x = np.arange(size, dtype=np.float32)[None, :]
        freq = 16.0 if layer_idx == 2 else 28.0
        curl = 0.5 + 0.5 * np.sin((x + 12.0 * np.sin(y * (math.tau / freq))) * (math.tau / freq))
        h = 0.48 * curl + 0.32 * strands + 0.20 * locks
    elif layer_idx == 4:  # Braided
        y = np.arange(size, dtype=np.float32)[:, None]
        x = np.arange(size, dtype=np.float32)[None, :]
        braid = 0.5 + 0.5 * np.sin((x + y) * (math.tau / 24.0)) * np.cos((x - y) * (math.tau / 24.0))
        h = 0.50 * braid + 0.35 * strands + 0.15 * locks
    else:
        h = 0.60 * strands + 0.32 * locks + 0.08 * _periodic_bandpass(size, 9300 + layer_idx, 3.0, 12.0)

    lum = np.clip(0.76 + 0.24 * h, 0.65, 1.0)
    rgb = np.stack((lum, lum * 0.98, lum * 0.96), axis=2)
    ao = np.clip(0.64 + 0.36 * h, 0.55, 1.0)
    rough = np.clip(0.35 + 0.20 * (1.0 - strands), 0.30, 0.60)
    return _make_pbr_mips(rgb, h, ao, rough, bump_strength=4.2)


def _pack_ktx2_array(
    layer_paths: list[Path],
    output_path: Path,
    writer_name: bytes,
) -> None:
    """Assemble multiple identical-format/dimension 2D BCn KTX2 files into a true 2D Texture Array."""
    imgs = [read_ktx2(p) for p in layer_paths]
    ref = imgs[0]
    level_count = ref.level_count
    merged_levels: list[bytes] = []
    for lvl_idx in range(level_count):
        merged_levels.append(b"".join(img.levels_raw[lvl_idx] for img in imgs))

    value = b"KTXwriter\0" + writer_name + b"\0"
    raw_kvd = struct.pack("<I", len(value)) + value
    pad_4 = (-len(value)) % 4
    total_mod = (80 + 24 * level_count + len(ref.dfd) + 4 + len(value) + pad_4) % 16
    extra_nuls = (-total_mod) % 16
    value2 = value + (b"\x00" * extra_nuls)
    kvd = struct.pack("<I", len(value2)) + value2
    kvd += b"\x00" * ((-len(kvd)) % 4)

    arr_img = Ktx2Image(
        vk_format=ref.vk_format,
        type_size=ref.type_size,
        width=ref.width,
        height=ref.height,
        depth=0,
        layer_count=len(imgs),
        face_count=1,
        supercompression=SUPERCOMPRESSION_ZSTD,
        dfd=ref.dfd,
        kvd=kvd,
        sgd=b"",
        levels_raw=merged_levels,
    )
    write_ktx2_image(output_path, arr_img, zstd_level=9)


def build_character_ktx2_textures(
    tex_dir: Path,
    *,
    fast: bool = True,
    include_arrays: bool = False,
) -> dict[str, Path]:
    """Build shared 2D KTX2 PBR maps (and optional 2D Texture Arrays) under `assets/kits/characters/textures/`."""
    tex_dir.mkdir(parents=True, exist_ok=True)
    jobs: list[dict[str, Any]] = []
    outputs: dict[str, Path] = {}

    # 1. 2D Base KTX2 maps directly referenced by GLB PBR materials (512x512)
    base_generators = {
        "char_skin": _gen_skin_layer(0, 512),
        "char_eye": _gen_skin_layer(3, 512),
        "wardrobe_fabrics": _gen_fabric_layer(0, 512),
        "hair_strands": _gen_hair_layer(0, 512),
        "footwear_leather": _gen_fabric_layer(7, 512),
    }
    for stem, lvls in base_generators.items():
        for suffix, fmt in (("Diffuse", "bc7-srgb"), ("nor_gl", "bc5-unorm"), ("arm", "bc7-unorm")):
            out = tex_dir / f"{stem}-{suffix}.ktx2"
            outputs[f"{stem}-{suffix}"] = out
            jobs.append(
                {
                    "format": fmt,
                    "levels": lvls[suffix],
                    "output": out,
                    "preserve_alpha": False,
                    "fast": fast,
                    "writer": "Survival Lab CC0 Human v2 PBR",
                }
            )

    if not include_arrays:
        batch_encode_raw_mips(jobs, zstd_level=9)
        return outputs

    # 2. Optional 2D Texture Array layers encoded via art_baker into temp dir, then packed into KTX2 arrays
    array_specs = [
        ("char_skin_array", 4, _gen_skin_layer),
        ("wardrobe_fabrics_array", 12, _gen_fabric_layer),
        ("hair_strands_array", 6, _gen_hair_layer),
    ]
    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = Path(tmp)
        temp_layer_files: dict[tuple[str, str], list[Path]] = {}
        for arr_name, n_layers, gen_fn in array_specs:
            for suffix in ("Diffuse", "nor_gl", "arm"):
                temp_layer_files[(arr_name, suffix)] = []
            for li in range(n_layers):
                lvls = gen_fn(li, 512)
                for suffix, fmt in (("Diffuse", "bc7-srgb"), ("nor_gl", "bc5-unorm"), ("arm", "bc7-unorm")):
                    tpath = tmp_dir / f"{arr_name}_{li}_{suffix}.ktx2"
                    temp_layer_files[(arr_name, suffix)].append(tpath)
                    jobs.append(
                        {
                            "format": fmt,
                            "levels": lvls[suffix],
                            "output": tpath,
                            "preserve_alpha": False,
                            "fast": fast,
                            "writer": f"Survival Lab {arr_name}",
                        }
                    )

        batch_encode_raw_mips(jobs, zstd_level=9)

        for arr_name, _, _ in array_specs:
            for suffix in ("Diffuse", "nor_gl", "arm"):
                arr_out = tex_dir / f"{arr_name}-{suffix}.ktx2"
                outputs[f"{arr_name}-{suffix}"] = arr_out
                _pack_ktx2_array(
                    temp_layer_files[(arr_name, suffix)],
                    arr_out,
                    f"Survival Lab {arr_name}".encode("ascii"),
                )

    return outputs


# ---------------------------------------------------------------------------
# 2. Procedural Blender Armature & Sculpted CC0 Humanoid Mesh Builders
# ---------------------------------------------------------------------------

def _reset_scene() -> None:
    bpy.ops.wm.read_factory_settings(use_empty=True)


def _create_armature(
    name: str,
    joints: list[tuple[str, int, tuple[float, float, float], tuple[float, float, float]]],
) -> bpy.types.Object:
    arm_data = bpy.data.armatures.new(name)
    arm_obj = bpy.data.objects.new(name, arm_data)
    bpy.context.scene.collection.objects.link(arm_obj)
    bpy.context.view_layer.objects.active = arm_obj
    bpy.ops.object.mode_set(mode="EDIT")
    ebones: list[bpy.types.EditBone] = []
    for jname, parent_idx, head_y, tail_y in joints:
        eb = arm_data.edit_bones.new(jname)
        eb.head = Vector(_yup_to_blender(head_y))
        eb.tail = Vector(_yup_to_blender(tail_y))
        if (eb.tail - eb.head).length < 1e-4:
            eb.tail = eb.head + Vector((0.0, 0.0, 0.02))
        if parent_idx >= 0:
            eb.parent = ebones[parent_idx]
        ebones.append(eb)
    bpy.ops.object.mode_set(mode="OBJECT")
    return arm_obj


def _make_bmesh_loft(
    bm: bmesh.types.BMesh,
    rows: list[tuple[tuple[float, float, float], float, float, float]],
    sides: int,
    *,
    u_range: tuple[float, float] = (0.0, 1.0),
    v_range: tuple[float, float] = (0.0, 1.0),
    cap_bottom: bool = True,
    cap_top: bool = True,
    axis: str = "Y",
    vgroup_tag: list[tuple[str, float]] | None = None,
    uv_layer: Any = None,
    ogc_colors: list[tuple[float, float, float, float]] | None = None,
    row_colors: list[tuple[float, float, float, float]] | None = None,
    vert_meta: list[tuple[int, list[tuple[str, float]], tuple[float, float, float, float]]] | None = None,
    row_skins: list[list[tuple[str, float]]] | None = None,
) -> list[list[bmesh.types.BMVert]]:
    """Build a welded smooth ring-loft in Y-up coordinates converted directly into Blender Z-up."""
    rings: list[list[bmesh.types.BMVert]] = []
    n_rows = len(rows)
    for r_idx, (center, r1, r2, tilt) in enumerate(rows):
        ring: list[bmesh.types.BMVert] = []
        skin = row_skins[r_idx] if row_skins is not None else (vgroup_tag or [("Hips", 1.0)])
        col = row_colors[r_idx] if row_colors is not None else (0.0, 0.0, 0.0, 0.0)
        for s in range(sides):
            ang = math.tau * s / sides
            ca, sa = math.cos(ang), math.sin(ang)
            if axis == "Y":
                px = center[0] + r1 * sa
                py = center[1] + tilt * ca
                pz = center[2] + r2 * ca
            elif axis == "X":
                px = center[0] + tilt * ca
                py = center[1] + r1 * ca
                pz = center[2] + r2 * sa
            else:  # "Z"
                px = center[0] + r1 * sa
                py = center[1] + r2 * ca
                pz = center[2] + tilt * ca
            v = bm.verts.new(_yup_to_blender((px, py, pz)))
            if vert_meta is not None:
                vert_meta.append((v, skin, col))
            if ogc_colors is not None:
                ogc_colors.append(col)
            ring.append(v)
        rings.append(ring)

    for r_idx in range(n_rows - 1):
        lo = rings[r_idx]
        hi = rings[r_idx + 1]
        v0 = v_range[0] + (v_range[1] - v_range[0]) * (r_idx / max(n_rows - 1, 1))
        v1 = v_range[0] + (v_range[1] - v_range[0]) * ((r_idx + 1) / max(n_rows - 1, 1))
        for s in range(sides):
            sn = (s + 1) % sides
            u0 = u_range[0] + (u_range[1] - u_range[0]) * (s / sides)
            u1 = u_range[0] + (u_range[1] - u_range[0]) * ((s + 1) / sides)
            f = bm.faces.new((lo[s], lo[sn], hi[sn], hi[s]))
            f.smooth = True
            if uv_layer is not None:
                uvs = [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
                for loop, uv in zip(f.loops, uvs):
                    loop[uv_layer].uv = uv

    if cap_bottom and n_rows > 0:
        f = bm.faces.new(list(reversed(rings[0])))
        f.smooth = True
        if uv_layer is not None:
            for s, loop in enumerate(f.loops):
                ang = math.tau * s / sides
                loop[uv_layer].uv = (
                    (u_range[0] + u_range[1]) * 0.5 + 0.1 * math.cos(ang),
                    v_range[0] + 0.1 * math.sin(ang),
                )
    if cap_top and n_rows > 0:
        f = bm.faces.new(list(rings[-1]))
        f.smooth = True
        if uv_layer is not None:
            for s, loop in enumerate(f.loops):
                ang = math.tau * s / sides
                loop[uv_layer].uv = (
                    (u_range[0] + u_range[1]) * 0.5 + 0.1 * math.cos(ang),
                    v_range[1] - 0.1 * math.sin(ang),
                )
    return rings


def _assign_weights_by_joints_idx(
    obj: bpy.types.Object,
    arm_obj: bpy.types.Object,
    joint_names: list[str],
    meta_records: list[tuple[int, list[tuple[str, float]], tuple[float, float, float, float]]],
) -> None:
    mod = obj.modifiers.new("Armature", "ARMATURE")
    mod.object = arm_obj
    obj.parent = arm_obj
    vgroups: dict[str, bpy.types.VertexGroup] = {
        jn: obj.vertex_groups.new(name=jn) for jn in joint_names
    }
    valid = set(joint_names)
    for v_idx, skin, _ in meta_records:
        filtered = [(jn if jn in valid else "Hips", float(w)) for jn, w in skin if w > 1e-5]
        if not filtered:
            filtered = [("Hips", 1.0)]
        tot = sum(w for _, w in filtered)
        for jn, w in filtered:
            vgroups[jn].add([v_idx], w / tot, "ADD")


def _apply_color_0_attribute_idx(
    mesh: bpy.types.Mesh,
    meta_records: list[tuple[int, list[tuple[str, float]], tuple[float, float, float, float]]],
) -> None:
    ca = mesh.color_attributes.new(name="COLOR_0", type="FLOAT_COLOR", domain="POINT")
    for v_idx, _, rgba in meta_records:
        if 0 <= v_idx < len(ca.data):
            ca.data[v_idx].color = rgba
    mesh.color_attributes.active_color = ca


def _add_material_to_object(obj: bpy.types.Object, name: str) -> None:
    mat = bpy.data.materials.get(name) or bpy.data.materials.new(name=name)
    if not obj.data.materials:
        obj.data.materials.append(mat)


def _build_humanoid_mesh(
    name: str,
    arm_obj: bpy.types.Object,
    joints_spec: list[tuple[str, int, tuple[float, float, float], tuple[float, float, float]]],
    *,
    lod: int,
    morph_names: list[str],
) -> bpy.types.Object:
    joint_names = [j[0] for j in joints_spec]
    joint_set = set(joint_names)

    def jpick(preferred: str, fallback: str) -> str:
        return preferred if preferred in joint_set else fallback

    bm = bmesh.new()
    uv_layer = bm.loops.layers.uv.new("UVMap")
    meta: list[tuple[int, list[tuple[str, float]], tuple[float, float, float, float]]] = []

    sides_torso = 16 if lod == 0 else 10
    sides_limb = 12 if lod == 0 else 8
    sides_finger = 6 if lod == 0 else 4

    # 1. Pelvis -> Torso -> Chest -> Neck -> Head (anatomical sculpted silhouette)
    torso_rows = [
        ((0.0, 0.785, -0.005), 0.132, 0.095, 0.0),
        ((0.0, 0.875, 0.000), 0.156, 0.112, 0.0),
        ((0.0, 0.960, 0.005), 0.136, 0.098, 0.0),
        ((0.0, 1.070, 0.008), 0.144, 0.106, 0.0),
        ((0.0, 1.190, 0.008), 0.164, 0.118, 0.0),
        ((0.0, 1.310, 0.004), 0.178, 0.116, 0.0),
        ((0.0, 1.385, 0.002), 0.155, 0.096, 0.0),
        ((0.0, 1.425, 0.004), 0.068, 0.066, 0.0),
        ((0.0, 1.485, 0.008), 0.056, 0.058, 0.0),
        ((0.0, 1.525, 0.012), 0.062, 0.066, 0.0),
        ((0.0, 1.555, 0.022), 0.074, 0.088, 0.0),
        ((0.0, 1.600, 0.020), 0.082, 0.096, 0.0),
        ((0.0, 1.645, 0.014), 0.080, 0.094, 0.0),
        ((0.0, 1.690, 0.006), 0.064, 0.076, 0.0),
        ((0.0, 1.718, 0.000), 0.032, 0.038, 0.0),
    ]
    torso_skins = [
        [("Hips", 0.78), ("L_Thigh", 0.11), ("R_Thigh", 0.11)],
        [("Hips", 0.90), ("Spine", 0.10)],
        [("Hips", 0.35), ("Spine", 0.65)],
        [(jpick("Spine1", "Spine"), 0.80), ("Spine", 0.20)],
        [(jpick("Spine2", "Chest"), 0.70), (jpick("Spine1", "Spine"), 0.30)],
        [("Chest", 0.82), ("L_Shoulder", 0.09), ("R_Shoulder", 0.09)],
        [("Chest", 0.65), ("Neck", 0.35)],
        [("Neck", 0.85), ("Chest", 0.15)],
        [(jpick("Neck1", "Neck"), 0.75), ("Head", 0.25)],
        [("Head", 0.72), ("Jaw", 0.28)],
        [("Head", 0.78), ("Jaw", 0.22)],
        [("Head", 1.0)],
        [("Head", 1.0)],
        [("Head", 1.0)],
        [("Head", 1.0)],
    ]
    _make_bmesh_loft(
        bm,
        torso_rows,
        sides_torso,
        u_range=(0.0, 0.5),
        v_range=(0.0, 0.65),
        axis="Y",
        uv_layer=uv_layer,
        vert_meta=meta,
        row_skins=torso_skins,
    )

    # Subtle sculpted nose bridge & tip
    nose_rows = [
        ((0.0, 1.568, 0.102), 0.014, 0.014, 0.0),
        ((0.0, 1.592, 0.110), 0.012, 0.016, 0.0),
        ((0.0, 1.616, 0.104), 0.010, 0.010, 0.0),
    ]
    _make_bmesh_loft(
        bm,
        nose_rows,
        6 if lod == 0 else 4,
        u_range=(0.35, 0.45),
        v_range=(0.65, 0.75),
        axis="Y",
        uv_layer=uv_layer,
        vert_meta=meta,
        row_skins=[[("Head", 1.0)]] * 3,
    )

    # 2. Arms & Hands + Articulated Fingers
    for side_sign, pfx in ((-1.0, "L_"), (1.0, "R_")):
        arm_rows = [
            ((side_sign * 0.155, 1.375, 0.000), 0.058, 0.056, 0.0),
            ((side_sign * 0.235, 1.385, 0.000), 0.052, 0.052, 0.0),
            ((side_sign * 0.335, 1.385, 0.000), 0.047, 0.047, 0.0),
            ((side_sign * 0.425, 1.385, 0.000), 0.042, 0.042, 0.0),
            ((side_sign * 0.545, 1.385, 0.002), 0.039, 0.038, 0.0),
            ((side_sign * 0.670, 1.385, 0.005), 0.029, 0.025, 0.0),
            ((side_sign * 0.715, 1.385, 0.007), 0.034, 0.015, 0.0),
            ((side_sign * 0.752, 1.385, 0.008), 0.033, 0.013, 0.0),
        ]
        arm_skins = [
            [("Chest", 0.30), (f"{pfx}Shoulder", 0.70)],
            [(f"{pfx}Shoulder", 0.25), (f"{pfx}UpperArm", 0.75)],
            [(jpick(f"{pfx}UpperArmTwist", f"{pfx}UpperArm"), 0.55), (f"{pfx}UpperArm", 0.45)],
            [(f"{pfx}UpperArm", 0.45), (f"{pfx}Forearm", 0.55)],
            [(jpick(f"{pfx}ForearmTwist", f"{pfx}Forearm"), 0.55), (f"{pfx}Forearm", 0.45)],
            [(f"{pfx}Forearm", 0.25), (f"{pfx}Hand", 0.75)],
            [(f"{pfx}Hand", 1.0)],
            [(f"{pfx}Hand", 1.0)],
        ]
        _make_bmesh_loft(
            bm,
            arm_rows,
            sides_limb,
            u_range=(0.5, 0.8),
            v_range=(0.0, 0.45),
            axis="X",
            uv_layer=uv_layer,
            vert_meta=meta,
            row_skins=arm_skins,
        )

        # Articulated 5 fingers per hand
        finger_defs = [
            ("Thumb", (side_sign * 0.692, 1.380, 0.025), (side_sign * 0.020, -0.003, 0.018), 0.0095),
            ("Index", (side_sign * 0.750, 1.387, 0.024), (side_sign * 0.026, -0.001, 0.001), 0.0082),
            ("Middle", (side_sign * 0.754, 1.388, 0.008), (side_sign * 0.028, -0.001, 0.000), 0.0084),
            ("Ring", (side_sign * 0.751, 1.387, -0.008), (side_sign * 0.026, -0.001, -0.0005), 0.0078),
            ("Pinky", (side_sign * 0.744, 1.385, -0.022), (side_sign * 0.021, -0.001, -0.001), 0.0068),
        ]
        for fname, base_p, step_v, rad in finger_defs:
            p0 = base_p
            p1 = (base_p[0] + step_v[0], base_p[1] + step_v[1], base_p[2] + step_v[2])
            p2 = (p1[0] + step_v[0] * 0.85, p1[1] + step_v[1], p1[2] + step_v[2] * 0.85)
            p3 = (p2[0] + step_v[0] * 0.70, p2[1] + step_v[1], p2[2] + step_v[2] * 0.70)
            j1 = f"{pfx}{fname}1"
            j2 = jpick(f"{pfx}{fname}2", j1)
            j3 = jpick(f"{pfx}{fname}3", j2)
            f_rows = [
                (p0, rad, rad * 0.9, 0.0),
                (p1, rad * 0.95, rad * 0.85, 0.0),
                (p2, rad * 0.85, rad * 0.78, 0.0),
                (p3, rad * 0.68, rad * 0.64, 0.0),
            ]
            f_skins = [[(j1, 1.0)], [(j1, 0.35), (j2, 0.65)], [(j2, 0.35), (j3, 0.65)], [(j3, 1.0)]]
            _make_bmesh_loft(
                bm,
                f_rows,
                sides_finger,
                u_range=(0.8, 1.0),
                v_range=(0.0, 0.3),
                axis="X",
                uv_layer=uv_layer,
                vert_meta=meta,
                row_skins=f_skins,
            )

    # 3. Legs + Feet + Heels + Toes (resting strictly on Y = 0.000 m)
    for side_sign, pfx in ((-1.0, "L_"), (1.0, "R_")):
        lx = side_sign * 0.095
        leg_rows = [
            ((lx, 0.865, 0.000), 0.084, 0.088, 0.0),
            ((lx, 0.660, 0.004), 0.072, 0.076, 0.0),
            ((lx, 0.460, 0.008), 0.056, 0.060, 0.0),
            ((lx, 0.280, -0.004), 0.052, 0.056, 0.0),
            ((lx, 0.140, 0.000), 0.042, 0.046, 0.0),
            ((lx, 0.075, 0.000), 0.039, 0.044, 0.0),
            ((lx, 0.036, 0.052), 0.044, 0.078, 0.0),
            ((lx, 0.000, 0.058), 0.045, 0.090, 0.0),
        ]
        leg_skins = [
            [("Hips", 0.25), (f"{pfx}Thigh", 0.75)],
            [(jpick(f"{pfx}ThighTwist", f"{pfx}Thigh"), 0.55), (f"{pfx}Thigh", 0.45)],
            [(f"{pfx}Thigh", 0.45), (f"{pfx}Shin", 0.55)],
            [(f"{pfx}Shin", 1.0)],
            [(f"{pfx}Shin", 0.85), (f"{pfx}Foot", 0.15)],
            [(f"{pfx}Shin", 0.35), (f"{pfx}Foot", 0.65)],
            [(f"{pfx}Foot", 0.65), (f"{pfx}ToeBase", 0.20), (f"{pfx}Heel", 0.15)],
            [(f"{pfx}Foot", 0.45), (f"{pfx}ToeBase", 0.35), (f"{pfx}Heel", 0.20)],
        ]
        _make_bmesh_loft(
            bm,
            leg_rows,
            sides_limb,
            u_range=(0.5, 1.0),
            v_range=(0.45, 1.0),
            axis="Y",
            uv_layer=uv_layer,
            vert_meta=meta,
            row_skins=leg_skins,
        )

        # Forefoot toe box extending forward to Y = 0.000, Z = +0.215
        toe_rows = [
            ((lx, 0.020, 0.125), 0.042, 0.020, 0.0),
            ((lx, 0.015, 0.180), 0.038, 0.015, 0.0),
            ((lx, 0.012, 0.215), 0.026, 0.012, 0.0),
        ]
        toe_skins = [
            [(f"{pfx}Foot", 0.35), (f"{pfx}ToeBase", 0.65)],
            [(f"{pfx}ToeBase", 0.70), (jpick(f"{pfx}ToeTip", f"{pfx}ToeBase"), 0.30)],
            [(jpick(f"{pfx}ToeTip", f"{pfx}ToeBase"), 1.0)],
        ]
        _make_bmesh_loft(
            bm,
            toe_rows,
            8 if lod == 0 else 6,
            u_range=(0.75, 1.0),
            v_range=(0.8, 1.0),
            axis="Z",
            uv_layer=uv_layer,
            vert_meta=meta,
            row_skins=toe_skins,
        )

    # 4. Left & Right Eyeballs (LOD0 uses L_Eye/R_Eye joints; LOD1 uses Head)
    if lod == 0:
        for side_sign, jn in ((-1.0, "L_Eye"), (1.0, "R_Eye")):
            ex = side_sign * 0.032
            eye_rows = [
                ((ex, 1.602, 0.072), 0.006, 0.006, 0.0),
                ((ex, 1.602, 0.082), 0.012, 0.012, 0.0),
                ((ex, 1.602, 0.092), 0.011, 0.011, 0.0),
                ((ex, 1.602, 0.098), 0.005, 0.005, 0.0),
            ]
            _make_bmesh_loft(
                bm,
                eye_rows,
                10,
                u_range=(0.85, 0.98),
                v_range=(0.85, 0.98),
                axis="Z",
                uv_layer=uv_layer,
                vert_meta=meta,
                row_skins=[[(jn, 1.0)]] * 4,
            )

    bm.verts.index_update()
    bm.verts.ensure_lookup_table()
    bmesh.ops.triangulate(bm, faces=bm.faces)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.verts.index_update()
    bm.verts.ensure_lookup_table()

    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    # Free bmesh AFTER assigning weights so vert.index stays valid -> wait: read indices first!

    # Snapshot resolved vertex indices before bm.free()
    resolved_meta = [(v.index, skin, col) for v, skin, col in meta]
    bm.free()

    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    _add_material_to_object(obj, "CharSkinMat")
    _assign_weights_by_joints_idx(obj, arm_obj, joint_names, resolved_meta)

    # 5. Shape Keys (42 on LOD0, 6 Soma on LOD1)
    obj.shape_key_add(name="Basis", from_mix=False)
    base_co = np.array([v.co[:] for v in mesh.vertices], dtype=np.float32)  # Blender Z-up: (X, -Z_yup, Y_yup)

    def falloff(center_yup: tuple[float, float, float], sigma: tuple[float, float, float]) -> np.ndarray:
        cx, cy, cz = _yup_to_blender(center_yup)
        sx, sy, sz = _yup_to_blender(sigma)
        dx = (base_co[:, 0] - cx) / max(abs(sx), 1e-4)
        dy = (base_co[:, 1] - cy) / max(abs(sy), 1e-4)
        dz = (base_co[:, 2] - cz) / max(abs(sz), 1e-4)
        return np.exp(-(dx * dx + dy * dy + dz * dz)).astype(np.float32)

    for mname in morph_names:
        sk = obj.shape_key_add(name=mname, from_mix=False)
        delta = np.zeros_like(base_co)
        x = base_co[:, 0]
        y_fwd = -base_co[:, 1]  # glTF +Z forward
        z_up = base_co[:, 2]    # glTF +Y up

        if mname == "soma_00_height":
            delta[:, 2] = z_up * 0.08
        elif mname == "soma_01_bmi":
            w_body = np.clip((z_up - 0.15) / 1.35, 0.0, 1.0) * (z_up < 1.50)
            rad = np.maximum(np.sqrt(x * x + y_fwd * y_fwd), 1e-4)
            delta[:, 0] = (x / rad) * 0.028 * w_body
            delta[:, 1] = (base_co[:, 1] / rad) * 0.024 * w_body
        elif mname == "soma_02_muscle":
            w_chest = falloff((0.0, 1.28, 0.0), (0.28, 0.20, 0.16))
            w_arms = (np.abs(x) > 0.18).astype(np.float32) * 0.012
            delta[:, 0] = np.sign(x) * (0.016 * w_chest + w_arms)
            delta[:, 1] = -np.sign(y_fwd) * 0.012 * w_chest
        elif mname == "soma_03_shoulder_width":
            w_sh = np.clip((z_up - 1.24) / 0.18, 0.0, 1.0) * (z_up < 1.48)
            delta[:, 0] = np.sign(x) * 0.032 * w_sh
        elif mname == "soma_04_hip_width":
            w_hip = falloff((0.0, 0.88, 0.0), (0.22, 0.14, 0.16))
            delta[:, 0] = np.sign(x) * 0.028 * w_hip
        elif mname == "soma_05_torso_ratio":
            delta[:, 2] = np.clip((z_up - 0.88) / 0.60, 0.0, 1.0) * 0.028 - 0.012 * (z_up < 0.88)
        elif mname.startswith("pca_"):
            idx = FACE_PCA_MORPHS.index(mname)
            w_face = falloff((0.0, 1.59, 0.05), (0.11, 0.11, 0.11))
            if idx == 0:  # jaw_width
                delta[:, 0] = np.sign(x) * 0.014 * falloff((0.0, 1.53, 0.05), (0.08, 0.05, 0.08))
            elif idx == 1:  # jaw_height
                delta[:, 2] = -0.012 * falloff((0.0, 1.52, 0.06), (0.07, 0.04, 0.08))
            elif idx == 2:  # chin_proj
                delta[:, 1] = -0.014 * falloff((0.0, 1.52, 0.09), (0.04, 0.04, 0.05))
            elif idx == 3:  # nose_length
                delta[:, 2] = -0.010 * falloff((0.0, 1.58, 0.11), (0.03, 0.03, 0.03))
            elif idx == 4:  # nose_width
                delta[:, 0] = np.sign(x) * 0.008 * falloff((0.0, 1.58, 0.11), (0.03, 0.03, 0.03))
            elif idx == 5:  # nose_bridge
                delta[:, 1] = -0.009 * falloff((0.0, 1.60, 0.11), (0.025, 0.03, 0.03))
            elif idx == 6:  # brow_ridge
                delta[:, 1] = -0.010 * falloff((0.0, 1.63, 0.09), (0.07, 0.025, 0.04))
            elif idx == 7:  # eye_spacing
                delta[:, 0] = np.sign(x) * 0.007 * falloff((0.0, 1.60, 0.09), (0.08, 0.025, 0.04))
            elif idx == 8:  # eye_size
                delta[:, 2] = np.sign(z_up - 1.602) * 0.006 * falloff((0.0, 1.602, 0.09), (0.07, 0.02, 0.04))
            elif idx == 9:  # cheek_prominence
                delta[:, 1] = -0.011 * falloff((0.0, 1.58, 0.08), (0.07, 0.03, 0.04))
            elif idx == 10:  # lip_fullness
                delta[:, 1] = -0.008 * falloff((0.0, 1.545, 0.095), (0.04, 0.02, 0.03))
            else:  # face_roundness
                delta[:, 0] = np.sign(x) * 0.012 * w_face
        else:  # 24 ARKit FACS
            w_l_eye = falloff((-0.032, 1.602, 0.088), (0.025, 0.022, 0.03))
            w_r_eye = falloff((0.032, 1.602, 0.088), (0.025, 0.022, 0.03))
            w_l_brow = falloff((-0.034, 1.628, 0.090), (0.028, 0.020, 0.03))
            w_r_brow = falloff((0.034, 1.628, 0.090), (0.028, 0.020, 0.03))
            w_mouth = falloff((0.0, 1.545, 0.095), (0.042, 0.022, 0.03))
            if mname == "eyeBlinkLeft":
                delta[:, 2] = -0.008 * w_l_eye
            elif mname == "eyeBlinkRight":
                delta[:, 2] = -0.008 * w_r_eye
            elif mname == "eyeLookUpLeft":
                delta[:, 2] = 0.005 * w_l_eye
            elif mname == "eyeLookUpRight":
                delta[:, 2] = 0.005 * w_r_eye
            elif mname == "eyeLookDownLeft":
                delta[:, 2] = -0.005 * w_l_eye
            elif mname == "eyeLookDownRight":
                delta[:, 2] = -0.005 * w_r_eye
            elif mname == "eyeWideLeft":
                delta[:, 2] = 0.007 * w_l_eye
            elif mname == "eyeWideRight":
                delta[:, 2] = 0.007 * w_r_eye
            elif mname == "browInnerUp":
                delta[:, 2] = 0.010 * falloff((0.0, 1.628, 0.090), (0.035, 0.020, 0.03))
            elif mname == "browDownLeft":
                delta[:, 2] = -0.008 * w_l_brow
            elif mname == "browDownRight":
                delta[:, 2] = -0.008 * w_r_brow
            elif mname == "browOuterUpLeft":
                delta[:, 2] = 0.009 * falloff((-0.052, 1.628, 0.088), (0.025, 0.020, 0.03))
            elif mname == "browOuterUpRight":
                delta[:, 2] = 0.009 * falloff((0.052, 1.628, 0.088), (0.025, 0.020, 0.03))
            elif mname == "jawOpen":
                w_jaw = falloff((0.0, 1.525, 0.075), (0.060, 0.042, 0.065))
                delta[:, 2] = -0.024 * w_jaw
                delta[:, 1] = 0.006 * w_jaw
            elif mname == "mouthSmileLeft":
                w_ml = falloff((-0.030, 1.546, 0.092), (0.024, 0.020, 0.03))
                delta[:, 2] = 0.009 * w_ml
                delta[:, 0] = -0.005 * w_ml
            elif mname == "mouthSmileRight":
                w_mr = falloff((0.030, 1.546, 0.092), (0.024, 0.020, 0.03))
                delta[:, 2] = 0.009 * w_mr
                delta[:, 0] = 0.005 * w_mr
            elif mname == "mouthFrownLeft":
                w_ml = falloff((-0.030, 1.542, 0.092), (0.024, 0.020, 0.03))
                delta[:, 2] = -0.008 * w_ml
            elif mname == "mouthFrownRight":
                w_mr = falloff((0.030, 1.542, 0.092), (0.024, 0.020, 0.03))
                delta[:, 2] = -0.008 * w_mr
            elif mname == "mouthPucker":
                delta[:, 1] = -0.011 * w_mouth
                delta[:, 0] = -0.006 * np.sign(x) * w_mouth
            elif mname == "mouthFunnel":
                delta[:, 1] = -0.010 * w_mouth
                delta[:, 2] = np.sign(z_up - 1.545) * 0.006 * w_mouth
            elif mname == "cheekPuff":
                delta[:, 0] = np.sign(x) * 0.015 * falloff((0.0, 1.565, 0.080), (0.075, 0.035, 0.045))
            elif mname == "cheekSquintLeft":
                delta[:, 2] = 0.007 * falloff((-0.036, 1.580, 0.088), (0.028, 0.022, 0.03))
            elif mname == "cheekSquintRight":
                delta[:, 2] = 0.007 * falloff((0.036, 1.580, 0.088), (0.028, 0.022, 0.03))
            elif mname == "noseSneerLeft":
                delta[:, 2] = 0.008 * falloff((-0.018, 1.575, 0.098), (0.020, 0.020, 0.03))

        # Guarantee non-zero morph delta so dense target is meaningful
        if float(np.abs(delta).max()) < 1e-5:
            delta[0, 2] = 0.002
        pts = base_co + delta
        for vi in range(len(sk.data)):
            sk.data[vi].co = (float(pts[vi, 0]), float(pts[vi, 1]), float(pts[vi, 2]))

    return obj


def _add_idle_breath_action(arm_obj: bpy.types.Object) -> None:
    """Add a gentle 24-frame IdleBreath skeletal clip so character GLBs carry animation data."""
    bpy.context.view_layer.objects.active = arm_obj
    bpy.ops.object.mode_set(mode="POSE")
    chest = arm_obj.pose.bones.get("Chest")
    head = arm_obj.pose.bones.get("Head")
    for frame in (1, 13, 25):
        bpy.context.scene.frame_set(frame)
        phase = math.sin(math.tau * ((frame - 1) / 24.0))
        if chest is not None:
            chest.rotation_mode = "XYZ"
            chest.rotation_euler = (0.025 * phase, 0.0, 0.0)
            chest.keyframe_insert(data_path="rotation_euler", frame=frame)
        if head is not None:
            head.rotation_mode = "XYZ"
            head.rotation_euler = (-0.015 * phase, 0.02 * phase, 0.0)
            head.keyframe_insert(data_path="rotation_euler", frame=frame)
    bpy.ops.object.mode_set(mode="OBJECT")
    if arm_obj.animation_data and arm_obj.animation_data.action:
        act = arm_obj.animation_data.action
        act.name = "IdleBreath"
        track = arm_obj.animation_data.nla_tracks.new()
        track.name = "IdleBreath"
        track.strips.new("IdleBreath", 1, act)
        arm_obj.animation_data.action = None


# ---------------------------------------------------------------------------
# 3. Modular Wardrobe v2 Builder (36 Garments, 48 Hairstyles, 16 Footwear)
# ---------------------------------------------------------------------------

def _build_garment_object(
    name: str,
    layer: int,
    kind: str,
    bubble_mm: float,
    compliance: float,
    arm_obj: bpy.types.Object,
    joint_names: list[str],
) -> bpy.types.Object:
    bm = bmesh.new()
    uv_layer = bm.loops.layers.uv.new("UVMap")
    meta: list[tuple[int, list[tuple[str, float]], tuple[float, float, float, float]]] = []

    g_layer = layer / 3.0
    b_bubble = min(max(bubble_mm / 20.0, 0.05), 1.0)
    a_comp = min(max(compliance, 0.01), 1.0)
    off = 0.008 + layer * 0.007

    def ctag(pin: float) -> tuple[float, float, float, float]:
        return (min(max(pin, 0.0), 1.0), g_layer, b_bubble, a_comp)

    if layer in (0, 2) and kind not in ("apron", "shawl", "vest"):
        # Upper-body torso + optional sleeves + optional long skirt/coat hem
        is_long_coat = kind in ("trench", "overcoat", "raincoat")
        is_mid_coat = kind in ("blazer", "parka", "cardigan", "tunic", "hoodie")
        y_bot = 0.62 if is_long_coat else (0.82 if is_mid_coat else 0.94)
        flare = 0.045 if is_long_coat else (0.018 if is_mid_coat else 0.005)
        rows = [
            ((0.0, y_bot, 0.002), 0.148 + off + flare, 0.106 + off + flare, 0.0),
            ((0.0, 0.96, 0.005), 0.140 + off, 0.102 + off, 0.0),
            ((0.0, 1.12, 0.008), 0.156 + off, 0.114 + off, 0.0),
            ((0.0, 1.28, 0.006), 0.178 + off, 0.120 + off, 0.0),
            ((0.0, 1.39, 0.002), 0.158 + off, 0.100 + off, 0.0),
            ((0.0, 1.44 if kind == "turtleneck" else 1.41, 0.004), 0.072 + off * 0.5, 0.070 + off * 0.5, 0.0),
        ]
        skins = [
            [("Hips", 0.85), ("Spine", 0.15)],
            [("Hips", 0.35), ("Spine", 0.65)],
            [("Spine1", 0.75), ("Spine", 0.25)],
            [("Chest", 0.80), ("Spine2", 0.20)],
            [("Chest", 0.70), ("L_Shoulder", 0.15), ("R_Shoulder", 0.15)],
            [("Neck", 0.70), ("Chest", 0.30)],
        ]
        pins = [1.0, 0.65, 0.35, 0.15, 0.0, 0.0]
        _make_bmesh_loft(
            bm,
            rows,
            12,
            u_range=(0.0, 0.6),
            v_range=(0.0, 0.7),
            cap_bottom=False,
            cap_top=False,
            uv_layer=uv_layer,
            vert_meta=meta,
            row_skins=skins,
            row_colors=[ctag(p) for p in pins],
        )

        if kind != "tank":
            is_short = kind in ("tee", "vneck", "polo", "scrub")
            end_x = 0.34 if is_short else 0.63
            for sgn, pfx in ((-1.0, "L_"), (1.0, "R_")):
                s_rows = [
                    ((sgn * 0.165, 1.385, 0.0), 0.060 + off, 0.058 + off, 0.0),
                    ((sgn * (0.25 if is_short else 0.42), 1.385, 0.0), 0.052 + off, 0.052 + off, 0.0),
                    ((sgn * end_x, 1.385, 0.003), 0.044 + off * 0.8, 0.044 + off * 0.8, 0.0),
                ]
                s_skins = [
                    [(f"{pfx}Shoulder", 0.6), (f"{pfx}UpperArm", 0.4)],
                    [(f"{pfx}UpperArm", 0.7), (f"{pfx}Forearm", 0.3)],
                    [(f"{pfx}UpperArm", 1.0)] if is_short else [(f"{pfx}Forearm", 0.8), (f"{pfx}Hand", 0.2)],
                ]
                _make_bmesh_loft(
                    bm,
                    s_rows,
                    8,
                    axis="X",
                    u_range=(0.6, 1.0),
                    v_range=(0.0, 0.4),
                    cap_bottom=False,
                    cap_top=False,
                    uv_layer=uv_layer,
                    vert_meta=meta,
                    row_skins=s_skins,
                    row_colors=[ctag(0.05), ctag(0.35), ctag(0.65)],
                )

    elif kind in ("apron", "shawl", "vest"):
        y_lo = 0.56 if kind == "apron" else (1.05 if kind == "shawl" else 0.94)
        rows = [
            ((0.0, y_lo, 0.015), 0.155 + off, 0.120 + off, 0.0),
            ((0.0, (y_lo + 1.35) * 0.5, 0.010), 0.165 + off, 0.122 + off, 0.0),
            ((0.0, 1.38, 0.005), 0.158 + off, 0.105 + off, 0.0),
        ]
        skins = [[("Hips", 0.8), ("Spine", 0.2)], [("Spine1", 0.6), ("Chest", 0.4)], [("Chest", 0.8), ("Neck", 0.2)]]
        _make_bmesh_loft(
            bm,
            rows,
            10,
            cap_bottom=False,
            cap_top=False,
            uv_layer=uv_layer,
            vert_meta=meta,
            row_skins=skins,
            row_colors=[ctag(1.0), ctag(0.45), ctag(0.0)],
        )

    else:
        # Layer 1 Bottoms (trousers, skirts, shorts, overalls)
        is_skirt = kind.startswith("skirt") or kind == "culottes"
        if is_skirt:
            y_lo = 0.22 if kind == "skirt_maxi" else (0.44 if kind == "skirt_midi" else 0.62)
            rad_lo = 0.24 if kind == "skirt_maxi" else (0.20 if kind == "skirt_midi" else 0.18)
            rows = [
                ((0.0, y_lo, 0.0), rad_lo, rad_lo * 0.86, 0.0),
                ((0.0, (y_lo + 0.90) * 0.5, 0.0), 0.178 + off, 0.132 + off, 0.0),
                ((0.0, 0.92, 0.004), 0.148 + off, 0.106 + off, 0.0),
            ]
            skins = [
                [("Hips", 0.4), ("L_Thigh", 0.3), ("R_Thigh", 0.3)],
                [("Hips", 0.6), ("L_Thigh", 0.2), ("R_Thigh", 0.2)],
                [("Hips", 0.85), ("Spine", 0.15)],
            ]
            _make_bmesh_loft(
                bm,
                rows,
                14,
                cap_bottom=False,
                cap_top=False,
                uv_layer=uv_layer,
                vert_meta=meta,
                row_skins=skins,
                row_colors=[ctag(1.0), ctag(0.55), ctag(0.0)],
            )
        else:
            # Waistband + two trouser legs
            w_rows = [
                ((0.0, 0.80, 0.0), 0.158 + off, 0.115 + off, 0.0),
                ((0.0, 0.93, 0.004), 0.146 + off, 0.104 + off, 0.0),
            ]
            _make_bmesh_loft(
                bm,
                w_rows,
                12,
                cap_bottom=False,
                cap_top=False,
                uv_layer=uv_layer,
                vert_meta=meta,
                row_skins=[[("Hips", 0.8), ("L_Thigh", 0.1), ("R_Thigh", 0.1)], [("Hips", 0.85), ("Spine", 0.15)]],
                row_colors=[ctag(0.15), ctag(0.0)],
            )
            y_hem = 0.50 if kind == "shorts" else 0.09
            for sgn, pfx in ((-1.0, "L_"), (1.0, "R_")):
                lx = sgn * 0.095
                l_rows = [
                    ((lx, y_hem, 0.0), 0.050 + off, 0.052 + off, 0.0),
                    ((lx, 0.46, 0.006), 0.062 + off, 0.066 + off, 0.0),
                    ((lx, 0.83, 0.0), 0.088 + off, 0.092 + off, 0.0),
                ]
                l_skins = [
                    [(f"{pfx}Shin", 1.0)],
                    [(f"{pfx}Thigh", 0.45), (f"{pfx}Shin", 0.55)],
                    [(f"{pfx}Thigh", 0.8), ("Hips", 0.2)],
                ]
                _make_bmesh_loft(
                    bm,
                    l_rows,
                    10,
                    cap_bottom=False,
                    cap_top=False,
                    uv_layer=uv_layer,
                    vert_meta=meta,
                    row_skins=l_skins,
                    row_colors=[ctag(0.85), ctag(0.45), ctag(0.10)],
                )

    bm.verts.index_update()
    bm.verts.ensure_lookup_table()
    bmesh.ops.triangulate(bm, faces=bm.faces)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.verts.index_update()
    bm.verts.ensure_lookup_table()
    resolved_meta = [(v.index, skin, col) for v, skin, col in meta]
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()

    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    _add_material_to_object(obj, "WardrobeFabricMat")
    _assign_weights_by_joints_idx(obj, arm_obj, joint_names, resolved_meta)
    _apply_color_0_attribute_idx(mesh, resolved_meta)
    return obj


def _build_hairstyle_object(
    idx: int,
    arm_obj: bpy.types.Object,
    joint_names: list[str],
) -> bpy.types.Object:
    cat_slug, cat_kind = HAIR_CATEGORIES[idx % len(HAIR_CATEGORIES)]
    variant = idx // len(HAIR_CATEGORIES)
    name = f"hair_{idx:02d}_{cat_slug}_v{variant}"

    bm = bmesh.new()
    uv_layer = bm.loops.layers.uv.new("UVMap")
    meta: list[tuple[int, list[tuple[str, float]], tuple[float, float, float, float]]] = []

    thick = 0.007 + 0.004 * (variant % 2)
    if cat_kind == "afro":
        thick = 0.028 + 0.010 * variant

    # Scalp dome (pinned r = 0.0, layer = 3 -> g = 1.0)
    cap_rows = [
        ((0.0, 1.595, -0.004), 0.084 + thick, 0.098 + thick, 0.0),
        ((0.0, 1.650, -0.002), 0.082 + thick, 0.095 + thick, 0.0),
        ((0.0, 1.695, -0.004), 0.066 + thick, 0.078 + thick, 0.0),
        ((0.0, 1.724, -0.006), 0.030 + thick * 0.5, 0.036 + thick * 0.5, 0.0),
    ]
    _make_bmesh_loft(
        bm,
        cap_rows,
        10,
        uv_layer=uv_layer,
        vert_meta=meta,
        row_skins=[[("Head", 1.0)]] * 4,
        row_colors=[(0.0, 1.0, 0.65, 0.35), (0.0, 1.0, 0.65, 0.35), (0.0, 1.0, 0.65, 0.35), (0.0, 1.0, 0.65, 0.35)],
    )

    # Style-specific hanging / sculpted volume
    if cat_kind in ("bob", "shoulder", "long", "long_curl", "curly"):
        y_end = 1.48 if cat_kind == "bob" else (1.36 if cat_kind in ("shoulder", "curly") else 1.18)
        flare = 0.018 if cat_kind in ("curly", "long_curl") else 0.008
        drape_rows = [
            ((0.0, y_end, -0.028), 0.095 + flare, 0.078 + flare, 0.0),
            ((0.0, (y_end + 1.60) * 0.5, -0.022), 0.092 + thick, 0.082 + thick, 0.0),
            ((0.0, 1.61, -0.012), 0.086 + thick, 0.088 + thick, 0.0),
        ]
        drape_skins = [
            [("Head", 0.35), ("Neck", 0.35), ("Chest", 0.30)] if y_end < 1.38 else [("Head", 0.7), ("Neck", 0.3)],
            [("Head", 0.85), ("Neck", 0.15)],
            [("Head", 1.0)],
        ]
        _make_bmesh_loft(
            bm,
            drape_rows,
            10,
            cap_bottom=False,
            uv_layer=uv_layer,
            vert_meta=meta,
            row_skins=drape_skins,
            row_colors=[(1.0, 1.0, 0.65, 0.45), (0.55, 1.0, 0.65, 0.40), (0.0, 1.0, 0.65, 0.35)],
        )
    elif cat_kind in ("pony", "braid_back"):
        y_tail = 1.34 if cat_kind == "braid_back" else 1.42
        tail_rows = [
            ((0.0, y_tail, -0.105), 0.018, 0.018, 0.0),
            ((0.0, (y_tail + 1.63) * 0.5, -0.115), 0.032, 0.028, 0.0),
            ((0.0, 1.64, -0.095), 0.024, 0.024, 0.0),
        ]
        _make_bmesh_loft(
            bm,
            tail_rows,
            6,
            uv_layer=uv_layer,
            vert_meta=meta,
            row_skins=[[("Head", 0.6), ("Neck", 0.4)], [("Head", 0.85), ("Neck", 0.15)], [("Head", 1.0)]],
            row_colors=[(1.0, 1.0, 0.65, 0.50), (0.5, 1.0, 0.65, 0.45), (0.0, 1.0, 0.65, 0.35)],
        )
    elif cat_kind in ("bun", "twinbun", "quiff"):
        offsets = [(-0.065, 1.72, -0.03), (0.065, 1.72, -0.03)] if cat_kind == "twinbun" else [(0.0, 1.74 if cat_kind == "bun" else 1.70, -0.05 if cat_kind == "bun" else 0.04)]
        for ox, oy, oz in offsets:
            b_rows = [
                ((ox, oy - 0.025, oz), 0.038, 0.038, 0.0),
                ((ox, oy + 0.010, oz), 0.044, 0.044, 0.0),
                ((ox, oy + 0.035, oz), 0.024, 0.024, 0.0),
            ]
            _make_bmesh_loft(
                bm,
                b_rows,
                6,
                uv_layer=uv_layer,
                vert_meta=meta,
                row_skins=[[("Head", 1.0)]] * 3,
                row_colors=[(0.35, 1.0, 0.65, 0.30)] * 3,
            )
    elif cat_kind == "braid_twin":
        for sgn in (-1.0, 1.0):
            t_rows = [
                ((sgn * 0.088, 1.38, -0.025), 0.016, 0.016, 0.0),
                ((sgn * 0.090, 1.50, -0.020), 0.022, 0.022, 0.0),
                ((sgn * 0.082, 1.61, -0.010), 0.018, 0.018, 0.0),
            ]
            _make_bmesh_loft(
                bm,
                t_rows,
                6,
                uv_layer=uv_layer,
                vert_meta=meta,
                row_skins=[[("Head", 0.5), ("Neck", 0.5)], [("Head", 0.8), ("Neck", 0.2)], [("Head", 1.0)]],
                row_colors=[(1.0, 1.0, 0.65, 0.50), (0.5, 1.0, 0.65, 0.45), (0.0, 1.0, 0.65, 0.35)],
            )

    bm.verts.index_update()
    bm.verts.ensure_lookup_table()
    bmesh.ops.triangulate(bm, faces=bm.faces)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.verts.index_update()
    bm.verts.ensure_lookup_table()
    resolved_meta = [(v.index, skin, col) for v, skin, col in meta]
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()

    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    _add_material_to_object(obj, "HairStrandMat")
    _assign_weights_by_joints_idx(obj, arm_obj, joint_names, resolved_meta)
    _apply_color_0_attribute_idx(mesh, resolved_meta)
    return obj


def _build_footwear_object(
    slug: str,
    heel_mm: float,
    platform_mm: float,
    shaft_cm: float,
    kind: str,
    arm_obj: bpy.types.Object,
    joint_names: list[str],
) -> bpy.types.Object:
    bm = bmesh.new()
    uv_layer = bm.loops.layers.uv.new("UVMap")
    meta: list[tuple[int, list[tuple[str, float]], tuple[float, float, float, float]]] = []

    sole_h = max(0.008, platform_mm * 0.001)
    heel_h = max(sole_h, heel_mm * 0.001)
    shaft_h = min(max(0.055, shaft_cm * 0.01), 0.40)
    col_shoe = (0.0, 2.0 / 3.0, 0.40, 0.02)

    for sgn, pfx in ((-1.0, "L_"), (1.0, "R_")):
        fx = sgn * 0.095
        # Outsole + Upper shoe body + Ankle/Boot shaft
        upper_rows = [
            ((fx, 0.000, 0.055), 0.048, 0.130, 0.0),
            ((fx, sole_h, 0.055), 0.049, 0.132, 0.0),
            ((fx, sole_h + 0.036, 0.040), 0.047, 0.110, 0.0),
            ((fx, min(0.085, shaft_h), 0.000), 0.044, 0.052, 0.0),
        ]
        upper_skins = [
            [(f"{pfx}Foot", 0.45), (f"{pfx}ToeBase", 0.35), (f"{pfx}Heel", 0.20)],
            [(f"{pfx}Foot", 0.50), (f"{pfx}ToeBase", 0.35), (f"{pfx}Heel", 0.15)],
            [(f"{pfx}Foot", 0.70), (f"{pfx}ToeBase", 0.20), (f"{pfx}Heel", 0.10)],
            [(f"{pfx}Foot", 0.65), (f"{pfx}Shin", 0.35)],
        ]
        if shaft_h > 0.10:
            upper_rows.append(((fx, shaft_h, 0.000), 0.050, 0.056, 0.0))
            upper_skins.append([(f"{pfx}Shin", 0.90), (f"{pfx}Foot", 0.10)])

        _make_bmesh_loft(
            bm,
            upper_rows,
            10,
            uv_layer=uv_layer,
            vert_meta=meta,
            row_skins=upper_skins,
            row_colors=[col_shoe] * len(upper_rows),
        )

        # Distinct Heel Post / Block when heel_h > sole_h + 4mm
        if heel_h > sole_h + 0.004:
            rad_heel = 0.014 if kind == "pump" else 0.036
            h_rows = [
                ((fx, 0.000, -0.032), rad_heel, rad_heel, 0.0),
                ((fx, heel_h, -0.030), rad_heel * 1.15, rad_heel * 1.15, 0.0),
            ]
            _make_bmesh_loft(
                bm,
                h_rows,
                6,
                uv_layer=uv_layer,
                vert_meta=meta,
                row_skins=[[(f"{pfx}Heel", 1.0)], [(f"{pfx}Heel", 0.7), (f"{pfx}Foot", 0.3)]],
                row_colors=[col_shoe, col_shoe],
            )

    bm.verts.index_update()
    bm.verts.ensure_lookup_table()
    bmesh.ops.triangulate(bm, faces=bm.faces)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.verts.index_update()
    bm.verts.ensure_lookup_table()
    resolved_meta = [(v.index, skin, col) for v, skin, col in meta]
    mesh = bpy.data.meshes.new(slug)
    bm.to_mesh(mesh)
    bm.free()

    obj = bpy.data.objects.new(slug, mesh)
    bpy.context.scene.collection.objects.link(obj)
    _add_material_to_object(obj, "FootwearLeatherMat")
    _assign_weights_by_joints_idx(obj, arm_obj, joint_names, resolved_meta)
    _apply_color_0_attribute_idx(mesh, resolved_meta)
    return obj


# ---------------------------------------------------------------------------
# 4. GLB Export + External KTX2 PBR URI Binder
# ---------------------------------------------------------------------------

def _export_glb_with_external_ktx2(
    glb_path: Path,
    material_texture_map: dict[str, tuple[str, str, str]],
) -> dict[str, Any]:
    """Export current Blender scene to GLB and bind external KTX2 URIs onto its PBR materials."""
    bpy.ops.export_scene.gltf(
        filepath=str(glb_path),
        export_format="GLB",
        export_yup=True,
        export_apply=False,
        export_skins=True,
        export_def_bones=False,
        export_all_influences=False,
        export_morph=True,
        export_morph_normal=True,
        export_morph_tangent=False,
        export_try_sparse_sk=False,
        export_try_omit_sparse_sk=False,
        export_tangents=True,
        export_texcoords=True,
        export_normals=True,
        export_materials="EXPORT",
        export_image_format="NONE",
        export_vertex_color="ACTIVE",
        export_active_vertex_color_when_no_material=True,
        export_animations=True,
    )

    raw = glb_path.read_bytes()
    js_len = struct.unpack_from("<I", raw, 12)[0]
    doc = json.loads(raw[20 : 20 + js_len].decode("utf-8"))
    bin_chunk = raw[20 + js_len :]

    # Rebuild images / textures / samplers cleanly pointing to relative `textures/*.ktx2`
    images: list[dict[str, Any]] = []
    textures: list[dict[str, Any]] = []
    uri_to_tex_idx: dict[str, int] = {}

    def ensure_tex(uri: str) -> int:
        if uri not in uri_to_tex_idx:
            img_idx = len(images)
            images.append({"uri": uri, "mimeType": "image/ktx2"})
            tex_idx = len(textures)
            textures.append({"sampler": 0, "source": img_idx})
            uri_to_tex_idx[uri] = tex_idx
        return uri_to_tex_idx[uri]

    for mat in doc.get("materials", []):
        mname = mat.get("name", "")
        diff_uri, norm_uri, arm_uri = material_texture_map.get(
            mname,
            ("textures/wardrobe_fabrics-Diffuse.ktx2", "textures/wardrobe_fabrics-nor_gl.ktx2", "textures/wardrobe_fabrics-arm.ktx2"),
        )
        t_diff = ensure_tex(diff_uri)
        t_norm = ensure_tex(norm_uri)
        t_arm = ensure_tex(arm_uri)
        pbr = mat.setdefault("pbrMetallicRoughness", {})
        pbr["baseColorFactor"] = [1.0, 1.0, 1.0, 1.0]
        pbr["baseColorTexture"] = {"index": t_diff}
        pbr["metallicRoughnessTexture"] = {"index": t_arm}
        pbr["metallicFactor"] = 0.0
        pbr["roughnessFactor"] = 1.0
        mat["normalTexture"] = {"index": t_norm, "scale": 1.0}
        mat["occlusionTexture"] = {"index": t_arm, "strength": 1.0}

    doc["images"] = images
    doc["textures"] = textures
    doc["samplers"] = [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}]
    doc.setdefault("asset", {})["generator"] = "Survival Lab build_cc0_human_v2.py (100% CC0)"

    new_json = json.dumps(doc, separators=(",", ":"), ensure_ascii=True).encode("utf-8")
    new_json += b" " * ((-len(new_json)) % 4)
    total_len = 12 + 8 + len(new_json) + len(bin_chunk)
    out_bytes = (
        struct.pack("<4sII", b"glTF", 2, total_len)
        + struct.pack("<I4s", len(new_json), b"JSON")
        + new_json
        + bin_chunk
    )
    glb_path.write_bytes(out_bytes)
    return doc


MATERIAL_TEXTURE_URIS: dict[str, tuple[str, str, str]] = {
    "CharSkinMat": (
        "textures/char_skin-Diffuse.ktx2",
        "textures/char_skin-nor_gl.ktx2",
        "textures/char_skin-arm.ktx2",
    ),
    "WardrobeFabricMat": (
        "textures/wardrobe_fabrics-Diffuse.ktx2",
        "textures/wardrobe_fabrics-nor_gl.ktx2",
        "textures/wardrobe_fabrics-arm.ktx2",
    ),
    "HairStrandMat": (
        "textures/hair_strands-Diffuse.ktx2",
        "textures/hair_strands-nor_gl.ktx2",
        "textures/hair_strands-arm.ktx2",
    ),
    "FootwearLeatherMat": (
        "textures/footwear_leather-Diffuse.ktx2",
        "textures/footwear_leather-nor_gl.ktx2",
        "textures/footwear_leather-arm.ktx2",
    ),
}


def build_all(out_dir: Path, *, fast_bc: bool = True) -> dict[str, Any]:
    out_dir = out_dir.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    tex_dir = out_dir / "textures"

    print("[build_cc0_human_v2] Baking shared KTX2 BC7/BC5 textures & texture arrays...", flush=True)
    tex_paths = build_character_ktx2_textures(tex_dir, fast=fast_bc)

    # 1. cc0_human_v2_lod0.glb (72 joints + 42 morphs)
    print("[build_cc0_human_v2] Building cc0_human_v2_lod0.glb (72 joints, 42 morphs)...", flush=True)
    _reset_scene()
    arm0 = _create_armature("CC0Human72", JOINTS_72)
    _build_humanoid_mesh("CC0HumanLOD0Body", arm0, JOINTS_72, lod=0, morph_names=MORPHS_42)
    _add_idle_breath_action(arm0)
    lod0_path = out_dir / "cc0_human_v2_lod0.glb"
    lod0_doc = _export_glb_with_external_ktx2(lod0_path, MATERIAL_TEXTURE_URIS)

    # 2. cc0_human_v2_lod1.glb (38 joints + 6 soma morphs)
    print("[build_cc0_human_v2] Building cc0_human_v2_lod1.glb (38 joints, 6 soma morphs)...", flush=True)
    _reset_scene()
    arm1 = _create_armature("CC0Human38", JOINTS_38)
    _build_humanoid_mesh("CC0HumanLOD1Body", arm1, JOINTS_38, lod=1, morph_names=SOMA_MORPHS)
    _add_idle_breath_action(arm1)
    lod1_path = out_dir / "cc0_human_v2_lod1.glb"
    lod1_doc = _export_glb_with_external_ktx2(lod1_path, MATERIAL_TEXTURE_URIS)

    # 3. modular_wardrobe_v2.glb (36 garments + 48 hairstyles + 16 footwear)
    print("[build_cc0_human_v2] Building modular_wardrobe_v2.glb (36 garments, 48 hair, 16 shoes)...", flush=True)
    _reset_scene()
    arm_w = _create_armature("CC0Human72", JOINTS_72)
    j72_names = [j[0] for j in JOINTS_72]
    for g_name, layer, kind, bubble_mm, comp in GARMENT_SPECS_36:
        _build_garment_object(g_name, layer, kind, bubble_mm, comp, arm_w, j72_names)
    for h_idx in range(48):
        _build_hairstyle_object(h_idx, arm_w, j72_names)
    for s_slug, heel_mm, plat_mm, shaft_cm, skind in FOOTWEAR_CATALOG_16:
        _build_footwear_object(s_slug, heel_mm, plat_mm, shaft_cm, skind, arm_w, j72_names)

    wardrobe_path = out_dir / "modular_wardrobe_v2.glb"
    wardrobe_doc = _export_glb_with_external_ktx2(wardrobe_path, MATERIAL_TEXTURE_URIS)

    summary = {
        "lod0_joints": len(lod0_doc["skins"][0]["joints"]),
        "lod0_morphs": len(lod0_doc["meshes"][0]["primitives"][0].get("targets", [])),
        "lod1_joints": len(lod1_doc["skins"][0]["joints"]),
        "lod1_morphs": len(lod1_doc["meshes"][0]["primitives"][0].get("targets", [])),
        "wardrobe_joints": len(wardrobe_doc["skins"][0]["joints"]),
        "wardrobe_meshes": len(wardrobe_doc["meshes"]),
        "garments": len(GARMENT_SPECS_36),
        "hairstyles": 48,
        "footwear": len(FOOTWEAR_CATALOG_16),
        "ktx2_textures": len(tex_paths),
    }
    print(f"[build_cc0_human_v2] Done: {json.dumps(summary)}", flush=True)
    return summary


def main() -> int:
    argv = sys.argv
    if "--" in argv:
        argv = argv[argv.index("--") + 1 :]
    elif argv and "blender" in Path(argv[0]).name.lower():
        argv = []
    else:
        argv = argv[1:]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out-dir", type=Path, default=REPO_ROOT / "assets" / "kits" / "characters")
    parser.add_argument("--high-quality", action="store_true")
    args = parser.parse_args(argv)
    build_all(args.out_dir, fast_bc=not args.high_quality)
    return 0


if __name__ == "__main__":
    sys.exit(main())
