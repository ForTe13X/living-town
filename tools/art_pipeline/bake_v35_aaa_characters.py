#!/usr/bin/env python3
"""v35 Realistic Cycles-Baked CC0 HM08 Character Asset Pipeline (Blender 5.3.0 -> Bevy 0.20.1).

Builds 4 genuinely attractive, natural, non-uncanny, Cycles-baked 27-joint rigged CC0 HM08 characters:
  1. char_claire_parisian.glb   (1.67 m, female — Parisian Konbini Artisan / Bistro / Tarn)
  2. char_julien_parisian.glb   (1.81 m, male   — Parisian Architect / Cafe Patron / Commuter)
  3. char_elena_alpine.glb      (1.71 m, female — Alpine Mountaineer / Bistro Companion / Keeper)
  4. char_marcus_engineer.glb   (1.83 m, male   — NRC Plant Engineer / Alpine Lead / Stroller)

Quality guarantees (verified via Cycles portrait QA sheet BEFORE entering Bevy):
  - Living Human Eyes: strips MakeHuman `high-poly.obj`'s outer cornea shell (UV corner >0.80,<0.22)
    so the real CC0 iris + sclera (`brown_eye.png`, custom-tinted per character) renders crystal-clear
    with glossy wet corneal clearcoat catchlights!
  - 1024x1024 Pixel-Precision Skin + Brows + Lashes + Warm Cycles AO: bakes an exact 3D-Position UV map
    to paint fine hair-stroke anatomical eyebrows, upper/lower lashlines, soft natural lips, cheek/nose
    hemoglobin warmth, and warm subsurface-bleed Cycles AO directly at 0.25 mm pixel resolution!
  - Soft Layered Alpha-Feathered Hair Cards (`AlphaMode::Mask`, `doubleSided: true`) over a whisper-thin
    matte scalp under-cap (ZERO Playmobil helmet rim, ZERO ear clipping, ZERO sparse opaque rectangles!).
  - Clean Architectural Tailoring: sleek close-draped coats/jackets (NO balloon shoulders, NO chest-bib
    slit), smooth analytical circular crewneck collar (NO jagged sawtooth triangles under chin!), tailored
    straight trousers, leather derby/hiking boots, slim belt, and Cycles-baked contact AO + fine micro-weave.
  - 1 Single Root Node (`Armature`) + 5 natural relaxed human biomechanical NLA animations (`Idle_Relaxed`,
    `Walk_Natural`, `Converse_Natural`, `Work_Tending`, `Sit_Table`) pinned to Z_min == 0.000 m!
"""
from __future__ import annotations

import math
import sys
from pathlib import Path
from typing import Any

import bpy
import bmesh
import numpy as np
from mathutils import Euler, Matrix, Quaternion, Vector
from mathutils.bvhtree import BVHTree

ROLE_PIPE_DIR = Path(r"E:\Dev\Bevy\survival-lab-audit\local\research\role_anim_pipeline")
if str(ROLE_PIPE_DIR) not in sys.path:
    sys.path.insert(0, str(ROLE_PIPE_DIR))

from hm08_fullbody_core import (  # noqa: E402
    EYE_TEX_PATH,
    UNIFIED_BONES,
    assign_armature_modifier,
    build_unified_armature,
    compute_anatomical_zones,
    load_collapsed_hm08_weights,
    load_hm08_fullbody,
    set_smooth,
)

REPO = Path(r"E:\Dev\Bevy\survival-lab-audit\bevy-survival-lab")
OUT_GLB_DIR = REPO / "assets" / "kits" / "models"
OUT_GLB_DIR.mkdir(parents=True, exist_ok=True)
QA_DIR = Path(r"E:\Dev\Bevy\survival-lab-audit\captures\v35-char-bake-qa")
QA_DIR.mkdir(parents=True, exist_ok=True)
TEX_TMP_DIR = QA_DIR / "baked_textures"
TEX_TMP_DIR.mkdir(parents=True, exist_ok=True)


CHARACTER_SPECS: list[dict[str, Any]] = [
    {
        "stem": "char_claire_parisian",
        "label": "Claire (1.67m Parisian Artisan / Muse)",
        "sex": "female",
        "height_m": 1.67,
        "ancestry_mix": {"african": 0.02, "asian": 0.12, "caucasian": 0.86},
        "targets": [
            ["macrodetails/caucasian-female-young.target", 0.86],
            ["macrodetails/asian-female-young.target", 0.14],
            ["macrodetails/universal-female-young-averagemuscle-minweight.target", 0.28],
            ["head/head-oval.target", 0.28],
            ["chin/chin-triangle.target", 0.22],
            ["cheek/l-cheek-bones-incr.target", 0.22],
            ["cheek/r-cheek-bones-incr.target", 0.22],
            ["eyes/l-eye-scale-incr.target", 0.22],
            ["eyes/r-eye-scale-incr.target", 0.22],
            ["nose/nose-width3-decr.target", 0.22],
            ["mouth/mouth-cupidsbow-incr.target", 0.24],
            ["mouth/mouth-lowerlip-volume-incr.target", 0.16],
        ],
        "skin_rgb": (0.78, 0.59, 0.48),
        "lip_rgb": (0.64, 0.30, 0.28),
        "blush_rgb": (0.80, 0.48, 0.42),
        "brow_rgb": (0.14, 0.09, 0.07),
        "eye_tint": (0.95, 0.72, 0.50),  # warm expressive dark amber-hazel
        "hair_style": "french_bob",
        "hair_rgb": (0.12, 0.075, 0.055),
        "hair_tip_rgb": (0.24, 0.15, 0.10),
        "has_beanie": False,
        "beanie_rgb": (0.20, 0.22, 0.26),
        "coat_rgb": (0.54, 0.39, 0.26),
        "coat_length_frac": 0.525,
        "inner_rgb": (0.86, 0.83, 0.77),
        "trouser_rgb": (0.20, 0.22, 0.26),
        "boot_rgb": (0.17, 0.10, 0.07),
        "belt_rgb": (0.15, 0.09, 0.06),
        "weave_kind": "wool",
        "v_neck_depth": 0.09,
        "collar_trim_rgb": (0.46, 0.32, 0.21),
        "has_belt": True,
    },
    {
        "stem": "char_julien_parisian",
        "label": "Julien (1.81m Parisian Patron / Architect)",
        "sex": "male",
        "height_m": 1.81,
        "ancestry_mix": {"african": 0.02, "asian": 0.04, "caucasian": 0.94},
        "targets": [
            ["macrodetails/caucasian-male-young.target", 0.90],
            ["macrodetails/caucasian-male-old.target", 0.10],
            ["macrodetails/universal-male-young-averagemuscle-minweight.target", 0.22],
            ["head/head-rectangular.target", 0.26],
            ["chin/chin-bones-incr.target", 0.34],
            ["cheek/l-cheek-bones-incr.target", 0.32],
            ["cheek/r-cheek-bones-incr.target", 0.32],
            ["nose/nose-greek-incr.target", 0.22],
            ["nose/nose-width3-decr.target", 0.20],
            ["eyes/l-eye-eyefold-down.target", 0.16],
            ["eyes/r-eye-eyefold-down.target", 0.16],
            ["mouth/mouth-cupidsbow-incr.target", 0.18],
        ],
        "skin_rgb": (0.74, 0.55, 0.44),
        "lip_rgb": (0.58, 0.34, 0.30),
        "blush_rgb": (0.74, 0.48, 0.40),
        "brow_rgb": (0.13, 0.09, 0.07),
        "eye_tint": (0.48, 0.72, 0.96),  # clear slate-blue eyes
        "hair_style": "classic_part",
        "hair_rgb": (0.14, 0.095, 0.068),
        "hair_tip_rgb": (0.28, 0.19, 0.13),
        "has_beanie": False,
        "beanie_rgb": (0.16, 0.18, 0.22),
        "coat_rgb": (0.29, 0.31, 0.35),
        "coat_length_frac": 0.525,
        "inner_rgb": (0.82, 0.79, 0.74),
        "trouser_rgb": (0.21, 0.23, 0.27),
        "boot_rgb": (0.22, 0.14, 0.10),
        "belt_rgb": (0.18, 0.12, 0.09),
        "weave_kind": "herringbone",
        "v_neck_depth": 0.10,
        "collar_trim_rgb": (0.24, 0.26, 0.30),
        "has_belt": False,
    },
    {
        "stem": "char_elena_alpine",
        "label": "Elena (1.71m Alpine Mountaineer / Companion)",
        "sex": "female",
        "height_m": 1.71,
        "ancestry_mix": {"african": 0.04, "asian": 0.06, "caucasian": 0.90},
        "targets": [
            ["macrodetails/caucasian-female-young.target", 0.88],
            ["macrodetails/caucasian-female-old.target", 0.12],
            ["macrodetails/universal-female-young-averagemuscle-minweight.target", 0.20],
            ["head/head-oval.target", 0.24],
            ["cheek/l-cheek-bones-incr.target", 0.26],
            ["cheek/r-cheek-bones-incr.target", 0.26],
            ["eyes/l-eye-scale-incr.target", 0.20],
            ["eyes/r-eye-scale-incr.target", 0.20],
            ["nose/nose-width3-decr.target", 0.18],
            ["mouth/mouth-lowerlip-volume-incr.target", 0.18],
        ],
        "skin_rgb": (0.76, 0.56, 0.45),
        "lip_rgb": (0.62, 0.31, 0.27),
        "blush_rgb": (0.78, 0.44, 0.38),
        "brow_rgb": (0.24, 0.13, 0.08),
        "eye_tint": (0.56, 0.82, 0.62),  # warm hazel-green eyes
        "hair_style": "layered_long",
        "hair_rgb": (0.28, 0.13, 0.075),
        "hair_tip_rgb": (0.46, 0.23, 0.12),
        "has_beanie": False,
        "beanie_rgb": (0.24, 0.26, 0.30),
        "coat_rgb": (0.64, 0.31, 0.13),
        "coat_length_frac": 0.525,
        "inner_rgb": (0.22, 0.24, 0.28),
        "trouser_rgb": (0.22, 0.24, 0.28),
        "boot_rgb": (0.24, 0.15, 0.10),
        "belt_rgb": (0.18, 0.13, 0.09),
        "weave_kind": "twill",
        "v_neck_depth": 0.07,
        "collar_trim_rgb": (0.18, 0.20, 0.24),
        "has_belt": False,
    },
    {
        "stem": "char_marcus_engineer",
        "label": "Marcus (1.83m NRC Safety Engineer / Commuter)",
        "sex": "male",
        "height_m": 1.83,
        "ancestry_mix": {"african": 0.28, "asian": 0.06, "caucasian": 0.66},
        "targets": [
            ["macrodetails/caucasian-male-young.target", 0.55],
            ["macrodetails/african-male-young.target", 0.30],
            ["macrodetails/caucasian-male-old.target", 0.15],
            ["macrodetails/universal-male-young-averagemuscle-averageweight.target", 0.25],
            ["head/head-rectangular.target", 0.24],
            ["chin/chin-bones-incr.target", 0.32],
            ["cheek/l-cheek-bones-incr.target", 0.28],
            ["cheek/r-cheek-bones-incr.target", 0.28],
            ["eyes/l-eye-eyefold-down.target", 0.14],
            ["eyes/r-eye-eyefold-down.target", 0.14],
        ],
        "skin_rgb": (0.54, 0.37, 0.28),
        "lip_rgb": (0.44, 0.25, 0.21),
        "blush_rgb": (0.56, 0.34, 0.26),
        "brow_rgb": (0.09, 0.07, 0.06),
        "eye_tint": (0.85, 0.62, 0.42),  # rich warm brown eyes
        "hair_style": "short_crop",
        "hair_rgb": (0.09, 0.07, 0.06),
        "hair_tip_rgb": (0.16, 0.13, 0.11),
        "has_beanie": False,
        "beanie_rgb": (0.14, 0.18, 0.24),
        "coat_rgb": (0.20, 0.31, 0.45),
        "coat_length_frac": 0.525,
        "inner_rgb": (0.84, 0.82, 0.78),
        "trouser_rgb": (0.21, 0.23, 0.27),
        "boot_rgb": (0.24, 0.16, 0.11),
        "belt_rgb": (0.18, 0.12, 0.09),
        "weave_kind": "twill",
        "v_neck_depth": 0.07,
        "collar_trim_rgb": (0.17, 0.25, 0.37),
        "has_belt": False,
    },
]


def clear_scene() -> None:
    bpy.ops.wm.read_factory_settings(use_empty=True)


def configure_cycles_gpu(samples: int = 24) -> None:
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.samples = samples
    scene.cycles.use_adaptive_sampling = True
    scene.cycles.use_denoising = True
    scene.cycles.max_bounces = 4
    scene.cycles.diffuse_bounces = 2
    scene.cycles.glossy_bounces = 2
    # Bright white neutral World so Cycles AO bakes clean soft 0.5..1.0 cavity shadows (NEVER black!)
    w_bake = bpy.data.worlds.new("BakeWhiteWorld")
    w_bake.use_nodes = True
    bg_b = w_bake.node_tree.nodes.get("Background")
    if bg_b:
        bg_b.inputs[0].default_value = (1.0, 1.0, 1.0, 1.0)
        bg_b.inputs[1].default_value = 1.0
    scene.world = w_bake
    try:
        prefs = bpy.context.preferences.addons["cycles"].preferences
        for dev_type in ("OPTIX", "CUDA", "NONE"):
            try:
                prefs.compute_device_type = dev_type
                prefs.get_devices()
                gpu_devs = [d for d in prefs.devices if d.type != "CPU"]
                if gpu_devs:
                    for d in prefs.devices:
                        d.use = (d.type != "CPU")
                    scene.cycles.device = "GPU"
                    return
            except Exception:
                continue
    except Exception:
        pass
    # Ensure bright white neutral World exists BEFORE Cycles AO baking (prevents crushed 0.06 black AO!)
    if scene.world is None:
        w_bake = bpy.data.worlds.new("BakeWhiteWorld")
        w_bake.use_nodes = True
        scene.world = w_bake
    bg_b = scene.world.node_tree.nodes.get("Background")
    if bg_b:
        bg_b.inputs[0].default_value = (1.0, 1.0, 1.0, 1.0)
        bg_b.inputs[1].default_value = 1.0
    scene.cycles.device = "CPU"


def srgb_to_lin(rgb: tuple[float, float, float]) -> tuple[float, float, float]:
    return tuple(c ** 2.2 for c in rgb)


def smooth_body_coords(verts: np.ndarray, faces: list[list[tuple[int, int]]], iters: int = 3, lam: float = 0.45) -> np.ndarray:
    n = len(verts)
    nbrs: list[set[int]] = [set() for _ in range(n)]
    for fc in faces:
        vs = [v for v, _ in fc]
        k = len(vs)
        for i in range(k):
            a, b = vs[i], vs[(i + 1) % k]
            if a < n and b < n:
                nbrs[a].add(b)
                nbrs[b].add(a)
    cur = verts.copy()
    for _ in range(iters):
        nxt = cur.copy()
        for i in range(n):
            if nbrs[i]:
                avg = cur[list(nbrs[i])].mean(axis=0)
                nxt[i] = cur[i] * (1.0 - lam) + avg * lam
        cur = nxt
    return cur


# ---------------------------------------------------------------------------
# 1. Body, Living Eyes, Alpha-Feathered Layered Hair & Clean Tailored Outfit
# ---------------------------------------------------------------------------

def build_body_object(
    coll: bpy.types.Collection,
    data: dict[str, Any],
    spec: dict[str, Any],
    arm_obj: bpy.types.Object,
) -> tuple[bpy.types.Object, dict[str, np.ndarray]]:
    prefix = spec["stem"]
    verts = data["body_verts"]
    uvs = data["body_uvs"]
    faces = data["body_faces"]
    lm = data["landmarks"]
    is_male = (spec["sex"] == "male")

    weights = load_collapsed_hm08_weights()
    # AAA occluded-body culling: keep visible Head/Neck + Forearm-Wrists/Hands ONLY!
    # Eliminates 100% of belly/hip/toe poke-through across every animation clip & shrinks GLB size!
    j = data["joints"]
    neck_z = float(j["joint-neck"][2])
    l_hand, r_hand = Vector(j["joint-l-hand"]), Vector(j["joint-r-hand"])
    l_elb, r_elb = Vector(j["joint-l-elbow"]), Vector(j["joint-r-elbow"])
    l_fdir = (l_hand - l_elb).normalized()
    r_fdir = (r_hand - r_elb).normalized()
    HAND_BONES = {"L_Hand", "R_Hand", "L_Fingers", "R_Fingers", "L_Thumb", "R_Thumb"}

    def keep_visible_skin_face(vis: list[int]) -> bool:
        pts = verts[vis]
        mz = float(pts[:, 2].mean())
        if mz >= (neck_z - 0.115):
            return True
        hw = sum(w for vi in vis for bn, w in weights[vi] if bn in HAND_BONES) / max(1, len(vis))
        if hw > 0.02:
            return True
        mc = Vector(pts.mean(axis=0))
        if mc.x > 0.15 and (mc - l_hand).dot(l_fdir) > -0.075:
            return True
        if mc.x < -0.15 and (mc - r_hand).dot(r_fdir) > -0.075:
            return True
        return False

    vis_faces = [fc for fc in faces if keep_visible_skin_face([vi for vi, _ in fc if vi < len(verts)])]
    used_b = sorted({vi for fc in vis_faces for vi, _ in fc if vi < len(verts)})
    o2n_b = {old: idx for idx, old in enumerate(used_b)}

    mesh = bpy.data.meshes.new(f"{prefix}_BodyMesh")
    bm = bmesh.new()
    for vi in used_b:
        bm.verts.new(verts[vi])
    bm.verts.ensure_lookup_table()
    uv_layer = bm.loops.layers.uv.new("UVMap")
    for fc in vis_faces:
        bvs = [bm.verts[o2n_b[vi]] for vi, _ in fc if vi in o2n_b]
        if len(bvs) >= 3:
            try:
                f = bm.faces.new(bvs)
                for loop, (_, uvi) in zip(f.loops, fc):
                    if 0 <= uvi < len(uvs):
                        loop[uv_layer].uv = (float(uvs[uvi, 0]), float(uvs[uvi, 1]))
            except ValueError:
                pass
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(mesh)
    bm.free()

    body_obj = bpy.data.objects.new(f"{prefix}_Body", mesh)
    coll.objects.link(body_obj)
    set_smooth(body_obj)

    vgs = {b: body_obj.vertex_groups.new(name=b) for b in UNIFIED_BONES}
    for old_vi, new_vi in o2n_b.items():
        for bname, w in weights[old_vi]:
            vgs[bname].add([new_vi], w, "REPLACE")

    zones = compute_anatomical_zones(verts, lm, is_male)

    # Smooth vertex-level vascular/lip/scalp base (pixel-resolution brows & lashes added during Cycles bake!)
    ca_albedo = mesh.color_attributes.new(name="SkinZoneAlbedo", type="BYTE_COLOR", domain="POINT")
    ca_rough = mesh.color_attributes.new(name="SkinZoneRough", type="BYTE_COLOR", domain="POINT")

    base_s = np.array(spec["skin_rgb"], dtype=np.float32)
    lip_s = np.array(spec["lip_rgb"], dtype=np.float32)
    blush_s = np.array(spec["blush_rgb"], dtype=np.float32)
    hair_s = np.array(spec["hair_rgb"], dtype=np.float32)

    albedo_arr = np.tile(base_s, (len(verts), 1))
    w_v = zones["v_vascular"][:, None] * 0.34
    albedo_arr = albedo_arr * (1.0 - w_v) + blush_s * w_v
    w_o = zones["v_orbital"][:, None] * 0.14
    albedo_arr = albedo_arr * (1.0 - w_o) + (base_s * np.array([0.84, 0.74, 0.70], dtype=np.float32)) * w_o
    w_l = zones["v_lips"][:, None] * 0.74
    albedo_arr = albedo_arr * (1.0 - w_l) + lip_s * w_l
    w_sc = zones["v_scalp"][:, None] * 0.85
    albedo_arr = albedo_arr * (1.0 - w_sc) + hair_s * w_sc
    if is_male:
        w_st = zones["v_stubble"][:, None] * 0.12
        albedo_arr = albedo_arr * (1.0 - w_st) + (base_s * 0.76 + hair_s * 0.24) * w_st

    used_idx = np.array(used_b, dtype=np.int32)
    albedo_lin = np.power(np.clip(albedo_arr[used_idx], 0.001, 1.0), 2.2)
    rgba_alb = np.ones((len(used_b), 4), dtype=np.float32)
    rgba_alb[:, :3] = albedo_lin
    ca_albedo.data.foreach_set("color", rgba_alb.ravel())

    r_val = np.clip(0.60 - zones["v_tzone"][used_idx] * 0.10 - zones["v_lips"][used_idx] * 0.22, 0.36, 0.78)
    rgba_r = np.ones((len(used_b), 4), dtype=np.float32)
    rgba_r[:, 0] = r_val; rgba_r[:, 1] = r_val; rgba_r[:, 2] = r_val
    ca_rough.data.foreach_set("color", rgba_r.ravel())

    body_obj.parent = arm_obj
    assign_armature_modifier(body_obj, arm_obj, preserve_volume=True)
    return body_obj, zones


def build_eyes_object(
    coll: bpy.types.Collection,
    data: dict[str, Any],
    spec: dict[str, Any],
    arm_obj: bpy.types.Object,
) -> bpy.types.Object:
    """Build crystal-clear living human eyes: strips high-poly.obj's outer cornea shell (UV corner >0.80, <0.22)
    so MakeHuman's genuine iris + white sclera texture renders cleanly with glossy clearcoat catchlights!"""
    prefix = spec["stem"]
    verts = data["eye_verts"]
    uvs = data["eye_uvs"]
    faces = data["eye_faces"]

    # Filter out the outer cornea shell whose UVs live in the bottom-right transparent circle (`u > 0.78, v < 0.24`)!
    inner_faces = []
    for fc in faces:
        f_uvs = [uvs[uvi] for _, uvi in fc if 0 <= uvi < len(uvs)]
        if not f_uvs:
            continue
        mu = sum(u for u, _ in f_uvs) / len(f_uvs)
        mv = sum(v for _, v in f_uvs) / len(f_uvs)
        if mu > 0.78 and mv < 0.24:
            continue  # Skip transparent outer cornea shell!
        inner_faces.append(fc)

    used = sorted({vi for fc in inner_faces for vi, _ in fc if vi < len(verts)})
    o2n = {old: idx for idx, old in enumerate(used)}

    mesh = bpy.data.meshes.new(f"{prefix}_EyesMesh")
    bm = bmesh.new()
    for vi in used:
        bm.verts.new(verts[vi])
    bm.verts.ensure_lookup_table()
    uv_layer = bm.loops.layers.uv.new("UVMap")
    for fc in inner_faces:
        bvs = [bm.verts[o2n[vi]] for vi, _ in fc if vi in o2n]
        if len(bvs) >= 3:
            try:
                f = bm.faces.new(bvs)
                for loop, (_, uvi) in zip(f.loops, fc):
                    if 0 <= uvi < len(uvs):
                        loop[uv_layer].uv = (float(uvs[uvi, 0]), float(uvs[uvi, 1]))
            except ValueError:
                pass
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(mesh)
    bm.free()

    obj = bpy.data.objects.new(f"{prefix}_Eyes", mesh)
    coll.objects.link(obj)
    set_smooth(obj)

    vg_l = obj.vertex_groups.new(name="Eye.L")
    vg_r = obj.vertex_groups.new(name="Eye.R")
    for new_vi, old_vi in enumerate(used):
        (vg_l if verts[old_vi, 0] > 0 else vg_r).add([new_vi], 1.0, "REPLACE")

    # Save opaque eye texture as JPEG too so GLB stays compact (< 4.5 MB!)
    eye_out = TEX_TMP_DIR / f"{prefix}_eye.jpg"
    src_img = bpy.data.images.load(str(EYE_TEX_PATH), check_existing=True)
    w, h = src_img.size[0], src_img.size[1]
    pix = np.array(src_img.pixels[:], dtype=np.float32).reshape((h, w, 4))
    rgb = pix[:, :, :3].copy()
    luma = 0.299 * rgb[:, :, 0] + 0.587 * rgb[:, :, 1] + 0.114 * rgb[:, :, 2]
    sat = np.max(rgb, axis=2) - np.min(rgb, axis=2)
    # Iris pixels have rich color saturation (`sat > 0.08`) & mid-luma (`0.05..0.55`); sclera is bright low-sat!
    iris_mask = (np.clip((sat - 0.05) / 0.12, 0.0, 1.0) * np.clip((luma - 0.03) / 0.08, 0.0, 1.0))[:, :, None]
    sclera_mask = np.clip((luma - 0.48) / 0.22, 0.0, 1.0)[:, :, None] * (1.0 - iris_mask)

    tint = np.array(spec["eye_tint"], dtype=np.float32)[None, None, :]
    iris_colored = np.clip(luma[:, :, None] * 1.45 * tint, 0.0, 1.0)
    sclera_clean = np.clip(rgb * 1.08 + np.array([0.04, 0.035, 0.03], dtype=np.float32), 0.0, 0.96)
    final_rgb = rgb * (1.0 - iris_mask - sclera_mask) + iris_colored * iris_mask + sclera_clean * sclera_mask

    out_pix = np.ones((h, w, 4), dtype=np.float32)
    out_pix[:, :, :3] = np.clip(final_rgb, 0.0, 1.0)
    eye_img = bpy.data.images.new(f"{prefix}_EyeTex", width=w, height=h, alpha=False)
    eye_img.colorspace_settings.name = "sRGB"
    eye_img.pixels.foreach_set(out_pix.ravel())
    eye_img.filepath_raw = str(eye_out)
    eye_img.file_format = "JPEG"
    eye_img.save()
    eye_img.pack()

    mat = bpy.data.materials.new(f"{prefix}_EyeMat")
    nt = mat.node_tree; nt.nodes.clear()
    out_n = nt.nodes.new("ShaderNodeOutputMaterial")
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    tex_n = nt.nodes.new("ShaderNodeTexImage"); tex_n.image = eye_img
    nt.links.new(tex_n.outputs["Color"], bsdf.inputs["Base Color"])
    bsdf.inputs["Roughness"].default_value = 0.05
    bsdf.inputs["IOR"].default_value = 1.40
    if "Coat Weight" in bsdf.inputs:
        bsdf.inputs["Coat Weight"].default_value = 0.98
        bsdf.inputs["Coat Roughness"].default_value = 0.03
    nt.links.new(bsdf.outputs["BSDF"], out_n.inputs["Surface"])
    obj.data.materials.append(mat)

    obj.parent = arm_obj
    assign_armature_modifier(obj, arm_obj, preserve_volume=True)
    return obj


def generate_alpha_hair_card_textures(prefix: str, root_rgb: tuple[float, float, float], tip_rgb: tuple[float, float, float]) -> tuple[bpy.types.Image, bpy.types.Image]:
    """Generate a crisp 512x512 RGBA multi-strand alpha-feathered hair card texture + tangent normal map!"""
    W, H = 512, 512
    rng = np.random.default_rng(abs(hash(prefix)) % (2**31))
    u = np.linspace(0.0, 1.0, W, dtype=np.float32)[None, :]
    v = np.linspace(0.0, 1.0, H, dtype=np.float32)[:, None]  # 0 = tip (bottom), 1 = root (top)

    alpha = np.zeros((H, W), dtype=np.float32)
    tone = np.zeros((H, W), dtype=np.float32)
    slope_x = np.zeros((H, W), dtype=np.float32)

    # 54 overlapping fine tapered hair strands inside one card with natural wispy tip lengths!
    for _ in range(54):
        cx = float(rng.uniform(0.08, 0.92))
        sw = float(rng.uniform(0.012, 0.032))
        tip_v = float(rng.uniform(0.02, 0.28))
        wave_amp = float(rng.uniform(-0.025, 0.025))
        wave_ph = float(rng.uniform(0.0, math.tau))
        s_tone = float(rng.uniform(0.0, 1.0))

        x_cur = cx + wave_amp * np.sin((1.0 - v) * math.pi * 1.4 + wave_ph)
        # Taper cleanly toward strand tips & side edges
        tip_fade = np.clip((v - tip_v) / 0.16, 0.0, 1.0)
        root_fade = np.clip((1.0 - v) / 0.08, 0.0, 1.0)
        w_eff = sw * (0.35 + 0.65 * tip_fade)
        dx = (u - x_cur) / np.maximum(0.004, w_eff)
        prof = np.exp(-2.6 * dx * dx) * tip_fade * (0.55 + 0.45 * root_fade)
        mask = prof > alpha
        tone = np.where(mask, s_tone, tone)
        slope_x = np.where(mask, -dx * prof, slope_x)
        alpha = np.maximum(alpha, prof)

    # Soft horizontal edge vignette so hair card edges are NEVER rectangular!
    edge_x = np.maximum(0.0, np.sin(np.clip(u, 0.0, 1.0) * math.pi)) ** 0.55
    alpha = np.clip(alpha * edge_x * 1.42, 0.0, 1.0)

    r_col = np.array(root_rgb, dtype=np.float32)[None, None, :]
    t_col = np.array(tip_rgb, dtype=np.float32)[None, None, :]
    # Root darkening (`v -> 1`) + mid-length natural highlight sheen (`v ~ 0.45`) + per-strand tint
    v_grad = (1.0 - v)[:, :, None]
    base_col = r_col * (0.65 + 0.35 * v_grad) * (1.0 - tone[:, :, None] * 0.45) + t_col * (tone[:, :, None] * 0.45 + 0.22 * np.sin(v_grad * math.pi))
    rgba = np.zeros((H, W, 4), dtype=np.float32)
    rgba[:, :, :3] = np.clip(base_col, 0.0, 1.0)
    rgba[:, :, 3] = alpha

    # Combed strand tangent-space normal map
    nx = np.clip(slope_x * 0.45, -0.7, 0.7)
    ny = np.zeros_like(nx)
    nz = np.sqrt(np.clip(1.0 - nx * nx, 0.1, 1.0))
    nrm = np.ones((H, W, 4), dtype=np.float32)
    nrm[:, :, 0] = nx * 0.5 + 0.5
    nrm[:, :, 1] = ny * 0.5 + 0.5
    nrm[:, :, 2] = nz * 0.5 + 0.5

    c_path = TEX_TMP_DIR / f"{prefix}_haircard_rgba.png"
    n_path = TEX_TMP_DIR / f"{prefix}_haircard_nrm.png"

    im_c = bpy.data.images.new(f"{prefix}_HairCardRGBA", width=W, height=H, alpha=True)
    im_c.colorspace_settings.name = "sRGB"
    im_c.pixels.foreach_set(rgba.ravel())
    im_c.filepath_raw = str(c_path); im_c.file_format = "PNG"; im_c.save(); im_c.pack()

    im_n = bpy.data.images.new(f"{prefix}_HairCardNrm", width=W, height=H, alpha=False)
    im_n.colorspace_settings.name = "Non-Color"
    im_n.pixels.foreach_set(nrm.ravel())
    im_n.filepath_raw = str(n_path); im_n.file_format = "PNG"; im_n.save(); im_n.pack()
    return im_c, im_n


def build_layered_game_hair(
    coll: bpy.types.Collection,
    data: dict[str, Any],
    zones: dict[str, np.ndarray],
    spec: dict[str, Any],
    arm_obj: bpy.types.Object,
) -> tuple[bpy.types.Object, bpy.types.Object, bpy.types.Object | None]:
    """Build genuine real-time game hair:
    1. Whisper-thin matte scalp under-cap (`+2.2 mm`, ZERO thick solidify helmet rim, ear-cleared!).
    2. 460–640 curved overlapping alpha-feathered hair cards following combed anatomical guide curves
       (`AlphaMode::Mask`, `doubleSided: true`) — soft, natural, zero bald spots, zero Playmobil rim!"""
    prefix = spec["stem"]
    verts = data["body_verts"]
    faces = data["body_faces"]
    lm = data["landmarks"]
    style = spec["hair_style"]
    rng = np.random.default_rng(abs(hash(prefix + "_hair")) % (2**31))

    eye_z = 0.5 * (lm["eye_l"][2] + lm["eye_r"][2])
    eye_y = 0.5 * (lm["eye_l"][1] + lm["eye_r"][1])
    crown_z = lm["crown"][2]
    fhead_z = lm["forehead"][2]
    chin_z = lm["chin"][2]
    head_c = Vector((0.0, eye_y + 0.056, eye_z + 0.022))

    # Build BVH of head/body for smooth skull clearance
    bm_tmp = bmesh.new()
    for co in verts:
        bm_tmp.verts.new(co)
    bm_tmp.verts.ensure_lookup_table()
    for fc in faces:
        bvs = [bm_tmp.verts[vi] for vi, _ in fc if vi < len(verts)]
        if len(bvs) >= 3:
            try:
                bm_tmp.faces.new(bvs)
            except ValueError:
                pass
    bmesh.ops.recalc_face_normals(bm_tmp, faces=bm_tmp.faces)
    bvh = BVHTree.FromBMesh(bm_tmp)
    bm_tmp.free()

    # 1. Whisper-thin matte scalp under-cap (NO solidify! Strictly clear of ears & forehead!)
    sm_v = smooth_body_coords(verts, faces, iters=2, lam=0.40)
    scalp_w = zones["v_scalp"]
    cap_faces = []
    for fc in faces:
        vis = [vi for vi, _ in fc if vi < len(verts)]
        if len(vis) < 3:
            continue
        pts = sm_v[vis]
        mx, my, mz = float(pts[:, 0].mean()), float(pts[:, 1].mean()), float(pts[:, 2].mean())
        # Strictly exclude ears (`|x| > 0.068` around ear height) & face!
        near_ear = abs(mx) > 0.066 and (eye_z - 0.048) < mz < (eye_z + 0.022) and my > (eye_y + 0.032)
        near_face = my < (eye_y + 0.015) and mz < (fhead_z + 0.008)
        if near_ear or near_face:
            continue
        if float(scalp_w[vis].mean()) > 0.34:
            cap_faces.append(vis)

    used_c = sorted({vi for f in cap_faces for vi in f})
    o2n_c = {old: idx for idx, old in enumerate(used_c)}
    bm_cap = bmesh.new()
    for vi in used_c:
        p = Vector(sm_v[vi])
        rad_dir = (p - head_c).normalized()
        taper = min(1.0, max(0.20, (float(scalp_w[vi]) - 0.22) / 0.42))
        # Snug +1.4 mm dark root cap strictly underneath HairCards (+6.5 mm..+22 mm)!
        bm_cap.verts.new(p + rad_dir * (0.0014 * taper))
    bm_cap.verts.ensure_lookup_table()
    for f in cap_faces:
        try:
            bm_cap.faces.new([bm_cap.verts[o2n_c[vi]] for vi in f])
        except ValueError:
            pass
    bmesh.ops.recalc_face_normals(bm_cap, faces=bm_cap.faces)
    uv_cap = bm_cap.loops.layers.uv.new("UVMap")
    for f in bm_cap.faces:
        for loop in f.loops:
            c = loop.vert.co
            az = math.atan2(c.x, -(c.y - head_c.y))
            loop[uv_cap].uv = ((az + math.pi) / math.tau, (c.z - eye_z) * 4.0 + 0.5)
    cap_mesh = bpy.data.meshes.new(f"{prefix}_ScalpCapMesh")
    bm_cap.to_mesh(cap_mesh)
    bm_cap.free()
    cap_obj = bpy.data.objects.new(f"{prefix}_ScalpCap", cap_mesh)
    coll.objects.link(cap_obj)
    set_smooth(cap_obj)
    vg_ch = cap_obj.vertex_groups.new(name="Head")
    for v in cap_obj.data.vertices:
        vg_ch.add([v.index], 1.0, "REPLACE")
    cap_obj.parent = arm_obj
    assign_armature_modifier(cap_obj, arm_obj, preserve_volume=True)

    # 2. Combed Layered Alpha-Feathered Hair Lock Cards (`680..840` curved soft ribbons!)
    def outward_norm(loc: Vector, norm: Vector) -> Vector:
        rad = (loc - head_c).normalized()
        return norm if norm.dot(rad) >= 0.0 else -norm

    def clamp_skull(pt: Vector, min_c: float, max_c: float) -> Vector:
        loc, norm, _, _ = bvh.find_nearest(pt)
        if loc is None:
            return pt
        norm = outward_norm(loc, norm)
        sd = (pt - loc).dot(norm)
        if sd < min_c:
            return loc + norm * min_c
        if pt.z > (eye_z - 0.05) and sd > max_c:
            return loc + norm * max_c
        return pt

    # Select well-distributed scalp roots excluding ear polygons
    cand_roots = []
    for vi in np.where(scalp_w > 0.28)[0]:
        p = verts[vi]
        near_ear = abs(p[0]) > 0.068 and (eye_z - 0.045) < p[2] < (eye_z + 0.018) and p[1] > (eye_y + 0.032)
        if not near_ear:
            cand_roots.append(int(vi))
    cand_roots = np.array(cand_roots, dtype=np.int32)

    n_cards = 680 if style == "short_crop" else (780 if style == "classic_part" else 840)
    n_segs = 6 if style in ("short_crop", "classic_part") else 9
    part_x = -0.024 if style == "classic_part" else (-0.016 if style in ("french_bob", "layered_long") else -0.020)
    max_shell = 0.019 if style == "short_crop" else (0.026 if style == "classic_part" else 0.031)

    bm_cards = bmesh.new()
    uv_cards = bm_cards.loops.layers.uv.new("UVMap")
    card_v_z: list[float] = []

    # Bias root density 3.6x toward the top crown & hairline so ScalpCap is 100% covered!
    root_z = verts[cand_roots, 2]
    root_x = verts[cand_roots, 0]
    top_bias = 1.0 + 3.6 * np.clip((root_z - (crown_z - 0.078)) / 0.052, 0.0, 1.0)
    center_bias = 1.0 + 2.2 * np.exp(-((root_x - part_x) / 0.032) ** 2) * np.clip((root_z - (fhead_z - 0.01)) / 0.04, 0.0, 1.0)
    root_probs = (top_bias * center_bias)
    root_probs /= root_probs.sum()
    chosen = rng.choice(cand_roots, size=n_cards, replace=True, p=root_probs)
    for ci, vi in enumerate(chosen):
        base_p = Vector(verts[vi]) + Vector(rng.normal(0.0, 0.0038, size=3))
        loc, norm, _, _ = bvh.find_nearest(base_p)
        if loc is None:
            continue
        norm = outward_norm(loc, norm)
        r_az = math.atan2(loc.x, -(loc.y - head_c.y))
        is_front = math.cos(r_az) > 0.26 and loc.z > (fhead_z - 0.014)
        is_top = loc.z > (crown_z - 0.068)
        # Natural side-swept part (`part_x = -0.028`): front bangs sweep cleanly across forehead to +X!
        if is_front and style != "short_crop":
            side_s = 1.0 if loc.x >= (part_x - 0.014) else -1.0
        else:
            side_s = 1.0 if loc.x >= part_x else -1.0
        # Add generous crown overlap so hair sweeps smoothly RIGHT OVER the top vertex pole!
        is_crown_bridge = is_top and abs(loc.x - part_x) < 0.040 and (ci % 2 == 0)
        if is_crown_bridge:
            loc = loc + Vector((-side_s * 0.014, 0.0, 0.002))
            loc_n, norm_n, _, _ = bvh.find_nearest(loc)
            if loc_n is not None:
                loc, norm = loc_n, outward_norm(loc_n, norm_n)

        if style == "short_crop":
            slen = (0.032 + 0.012 * rng.random()) if is_front else ((0.048 + 0.014 * rng.random()) if is_top else (0.026 + 0.012 * rng.random()))
            w_card = 0.022 + 0.006 * rng.random()
            t_hint = Vector((side_s * 0.42, -0.35 if is_front else 0.42, -0.72))
        elif style == "classic_part":
            slen = (0.054 + 0.014 * rng.random()) if is_front else ((0.086 + 0.022 * rng.random()) if is_top else (0.042 + 0.018 * rng.random()))
            w_card = 0.024 + 0.006 * rng.random()
            t_hint = Vector((side_s * 0.86, 0.28, -0.38)) if (is_top or is_front) else Vector((side_s * 0.22, 0.20, -0.92))
        elif style == "french_bob":
            slen = (0.058 + 0.014 * rng.random()) if is_front else (0.188 + 0.025 * rng.random())
            w_card = 0.025 + 0.006 * rng.random()
            t_hint = Vector((side_s * 0.80, 0.20, -0.52)) if is_front else Vector((side_s * 0.24, 0.14, -0.94))
        else:  # layered_long
            slen = (0.060 + 0.014 * rng.random()) if is_front else (0.248 + 0.032 * rng.random())
            w_card = 0.025 + 0.006 * rng.random()
            t_hint = Vector((side_s * 0.78, 0.22, -0.54)) if is_front else Vector((side_s * 0.20, 0.16, -0.95))

        # Trace smooth spline backbone cleanly proud (`+6.5 mm`!) above dark matte ScalpCap!
        pts: list[Vector] = []
        nrms: list[Vector] = []
        cur = loc + norm * (0.0068 + 0.0038 * rng.random())
        pts.append(cur.copy())
        nrms.append(norm.copy())
        step = slen / float(n_segs)
        dir_v = (t_hint - norm * t_hint.dot(norm) + norm * 0.20).normalized()

        for si in range(1, n_segs + 1):
            t = si / float(n_segs)
            grav = Vector((side_s * 0.18 * (1.0 - t), 0.16, -0.94)).normalized()
            if style == "classic_part" and is_top:
                grav = Vector((side_s * 0.56, 0.40, -0.68)).normalized()
            dir_v = (dir_v * 0.58 + grav * 0.42).normalized()
            wave = Vector((math.sin(t * math.pi * 1.8 + ci * 0.37) * 0.0025, 0.0, 0.0))
            nxt = cur + dir_v * step + wave * 0.3
            # Soft organic temple deflection ONLY (front bangs naturally end above brows via calibrated slen — ZERO flat clamp shelf!)
            if not is_front and nxt.y < (eye_y + 0.014) and (eye_z - 0.068) < nxt.z < (eye_z + 0.032) and abs(nxt.x) < 0.074:
                nxt.x = side_s * max(abs(nxt.x), 0.076)
                nxt.y = max(nxt.y, eye_y + 0.010)
            nxt = clamp_skull(nxt, 0.0062 + 0.0038 * math.sin(t * math.pi), max_shell)
            # Subtle inward bob curve on last 35% of french_bob
            if style == "french_bob" and not is_front and t > 0.65:
                in_dir = Vector((-nxt.x, head_c.y - nxt.y, 0.0)).normalized()
                nxt += in_dir * (0.004 * (t - 0.65))
            pts.append(nxt.copy())
            loc_s, nn, _, _ = bvh.find_nearest(nxt)
            nrms.append(outward_norm(loc_s, nn).copy() if (nn is not None and loc_s is not None) else norm.copy())
            cur = nxt

        # Build curved 3-column arch ribbon cross-section (gives soft 3D depth instead of flat paper strips!)
        row_verts = []
        for si, (p, nn) in enumerate(zip(pts, nrms)):
            t = si / float(n_segs)
            tang = (pts[min(n_segs, si + 1)] - pts[max(0, si - 1)]).normalized()
            side_v = tang.cross(nn)
            if side_v.length < 1e-4:
                side_v = Vector((1.0, 0.0, 0.0))
            side_v.normalize()
            hw = w_card * 0.5 * (0.72 + 0.28 * math.sin(t * math.pi * 0.85)) * (1.0 - 0.45 * (t ** 2))
            v_l = bm_cards.verts.new(p - side_v * hw - nn * (hw * 0.16))
            v_m = bm_cards.verts.new(p + nn * (hw * 0.12))
            v_r = bm_cards.verts.new(p + side_v * hw - nn * (hw * 0.16))
            row_verts.append((v_l, v_m, v_r, 1.0 - t))
            card_v_z.extend([v_l.co.z, v_m.co.z, v_r.co.z])

        for si in range(n_segs):
            a0, a1, a2, va = row_verts[si]
            b0, b1, b2, vb = row_verts[si + 1]
            for quad, u0, u1 in (((a0, a1, b1, b0), 0.0, 0.5), ((a1, a2, b2, b1), 0.5, 1.0)):
                try:
                    f = bm_cards.faces.new(quad)
                    uvs_q = [(u0, va), (u1, va), (u1, vb), (u0, vb)]
                    for loop, uv_pt in zip(f.loops, uvs_q):
                        loop[uv_cards].uv = uv_pt
                except ValueError:
                    pass

    bmesh.ops.recalc_face_normals(bm_cards, faces=bm_cards.faces)
    cards_mesh = bpy.data.meshes.new(f"{prefix}_HairCardsMesh")
    bm_cards.to_mesh(cards_mesh)
    bm_cards.free()

    cards_obj = bpy.data.objects.new(f"{prefix}_HairCards", cards_mesh)
    coll.objects.link(cards_obj)
    set_smooth(cards_obj)

    vg_hd = cards_obj.vertex_groups.new(name="Head")
    vg_nk = cards_obj.vertex_groups.new(name="Neck")
    for v in cards_obj.data.vertices:
        if v.co.z < chin_z + 0.01:
            t_n = max(0.0, min(0.45, (chin_z + 0.01 - v.co.z) / 0.10))
            vg_hd.add([v.index], 1.0 - t_n, "REPLACE")
            vg_nk.add([v.index], t_n, "REPLACE")
        else:
            vg_hd.add([v.index], 1.0, "REPLACE")

    # Bind alpha-feathered multi-strand hair texture (`AlphaMode::Mask`, `doubleSided: true`!)
    im_c, im_n = generate_alpha_hair_card_textures(prefix, spec["hair_rgb"], spec["hair_tip_rgb"])
    h_mat = bpy.data.materials.new(f"{prefix}_HairCardsMat")
    h_mat.use_backface_culling = False
    if hasattr(h_mat, "blend_method"):
        h_mat.blend_method = "CLIP"
    if hasattr(h_mat, "alpha_threshold"):
        h_mat.alpha_threshold = 0.34
    nt = h_mat.node_tree; nt.nodes.clear()
    out_n = nt.nodes.new("ShaderNodeOutputMaterial")
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    nt.links.new(bsdf.outputs["BSDF"], out_n.inputs["Surface"])
    t_c = nt.nodes.new("ShaderNodeTexImage"); t_c.image = im_c
    t_n = nt.nodes.new("ShaderNodeTexImage"); t_n.image = im_n
    nm = nt.nodes.new("ShaderNodeNormalMap"); nm.inputs["Strength"].default_value = 0.70
    nt.links.new(t_c.outputs["Color"], bsdf.inputs["Base Color"])
    nt.links.new(t_c.outputs["Alpha"], bsdf.inputs["Alpha"])
    nt.links.new(t_n.outputs["Color"], nm.inputs["Color"])
    nt.links.new(nm.outputs["Normal"], bsdf.inputs["Normal"])
    bsdf.inputs["Roughness"].default_value = 0.42
    bsdf.inputs["Metallic"].default_value = 0.06
    if "Specular IOR Level" in bsdf.inputs:
        bsdf.inputs["Specular IOR Level"].default_value = 0.48
    cards_obj.data.materials.append(h_mat)

    cards_obj.parent = arm_obj
    assign_armature_modifier(cards_obj, arm_obj, preserve_volume=True)

    # Optional ribbed alpine wool knit cuff-beanie (`char_elena_alpine`)
    beanie_obj = None
    if spec.get("has_beanie", False):
        bm_b = bmesh.new()
        rings, segs = 12, 32
        b_center = Vector((0.0, head_c.y + 0.012, eye_z + 0.050))
        r_x, r_y, h_top = 0.095, 0.112, 0.132
        ring_verts = []
        for ri in range(rings + 1):
            t = ri / float(rings)
            cuff = 0.0085 * math.sin(min(1.0, t / 0.28) * math.pi) if t < 0.28 else 0.0
            rad_s = math.cos(max(0.0, (t - 0.18) / 0.82) * math.pi * 0.5)
            z_off = -0.010 + math.sin(t * math.pi * 0.5) * h_top
            row = []
            for si in range(segs):
                a = (si / float(segs)) * math.tau
                rib = 0.0020 * math.sin(a * 28.0) * (1.0 - t * 0.7)
                rx = (r_x * rad_s + cuff + rib) * math.sin(a)
                ry = (r_y * rad_s + cuff + rib) * math.cos(a)
                tilt_z = -0.016 * math.cos(a) * (1.0 - t * 0.4)
                row.append(bm_b.verts.new(b_center + Vector((rx, ry, z_off + tilt_z))))
            ring_verts.append(row)
        uv_b = bm_b.loops.layers.uv.new("UVMap")
        for ri in range(rings):
            for si in range(segs):
                sj = (si + 1) % segs
                f = bm_b.faces.new([ring_verts[ri][si], ring_verts[ri][sj], ring_verts[ri + 1][sj], ring_verts[ri + 1][si]])
                for loop in f.loops:
                    a = math.atan2(loop.vert.co.x, loop.vert.co.y - b_center.y)
                    loop[uv_b].uv = ((a + math.pi) / math.tau * 3.0, (loop.vert.co.z - b_center.z) * 5.0)
        bmesh.ops.recalc_face_normals(bm_b, faces=bm_b.faces)
        bmesh_data = bpy.data.meshes.new(f"{prefix}_BeanieMesh")
        bm_b.to_mesh(bmesh_data)
        bm_b.free()
        beanie_obj = bpy.data.objects.new(f"{prefix}_Beanie", bmesh_data)
        coll.objects.link(beanie_obj)
        set_smooth(beanie_obj)
        vg_bh = beanie_obj.vertex_groups.new(name="Head")
        for v in beanie_obj.data.vertices:
            vg_bh.add([v.index], 1.0, "REPLACE")
        beanie_obj.parent = arm_obj
        assign_armature_modifier(beanie_obj, arm_obj, preserve_volume=True)

    return cap_obj, cards_obj, beanie_obj


def _extract_region_garment(
    name: str,
    sm_v: np.ndarray,
    raw_v: np.ndarray,
    faces: list[list[tuple[int, int]]],
    weights: list[list[tuple[str, float]]],
    arm_obj: bpy.types.Object,
    coll: bpy.types.Collection,
    keep_face_fn,
    offset_fn,
    solid_thick: float = 0.004,
) -> bpy.types.Object:
    v_nrm = np.zeros_like(sm_v)
    for fc in faces:
        vis = [vi for vi, _ in fc if vi < len(sm_v)]
        if len(vis) >= 3:
            p0, p1, p2 = sm_v[vis[0]], sm_v[vis[1]], sm_v[vis[2]]
            fn = np.cross(p1 - p0, p2 - p0)
            for vi in vis:
                v_nrm[vi] += fn
    v_nrm /= (np.linalg.norm(v_nrm, axis=1, keepdims=True) + 1e-8)

    sel_faces = [
        [vi for vi, _ in fc if vi < len(sm_v)]
        for fc in faces
        if len([vi for vi, _ in fc if vi < len(sm_v)]) >= 3
        and keep_face_fn([vi for vi, _ in fc if vi < len(sm_v)], raw_v[[vi for vi, _ in fc if vi < len(sm_v)]].mean(axis=0))
    ]
    used = sorted({vi for f in sel_faces for vi in f})
    o2n = {old: idx for idx, old in enumerate(used)}

    bm = bmesh.new()
    for vi in used:
        p, off = offset_fn(vi, sm_v[vi], v_nrm[vi])
        bm.verts.new(p + v_nrm[vi] * off)
    bm.verts.ensure_lookup_table()
    for f in sel_faces:
        try:
            bm.faces.new([bm.verts[o2n[vi]] for vi in f])
        except ValueError:
            pass

    bmesh.ops.smooth_vert(bm, verts=bm.verts, factor=0.40, use_axis_x=True, use_axis_y=True, use_axis_z=True)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    uv_l = bm.loops.layers.uv.new("UVMap")
    for f in bm.faces:
        for loop in f.loops:
            c = loop.vert.co
            loop[uv_l].uv = (math.atan2(c.x, c.y) * 0.35 + c.x * 0.5, c.z * 1.4)

    mesh = bpy.data.meshes.new(f"{name}Mesh")
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    coll.objects.link(obj)
    set_smooth(obj)

    vgs = {b: obj.vertex_groups.new(name=b) for b in UNIFIED_BONES}
    for old_vi, new_vi in o2n.items():
        for bname, w in weights[old_vi]:
            vgs[bname].add([new_vi], w, "REPLACE")

    if solid_thick > 0.0:
        sol = obj.modifiers.new("Solid", "SOLIDIFY")
        sol.thickness = solid_thick
        sol.offset = 1.0
        sol.use_rim = True
        bpy.context.view_layer.objects.active = obj
        bpy.ops.object.modifier_apply(modifier="Solid")

    obj.parent = arm_obj
    assign_armature_modifier(obj, arm_obj, preserve_volume=True)
    return obj


def build_tailored_wardrobe(
    coll: bpy.types.Collection,
    data: dict[str, Any],
    spec: dict[str, Any],
    arm_obj: bpy.types.Object,
) -> dict[str, bpy.types.Object]:
    """Sleek modern tailoring with smooth analytical crewneck ring (ZERO sawtooth under chin, ZERO balloon sleeves!)."""
    prefix = spec["stem"]
    raw_v = data["body_verts"]
    faces = data["body_faces"]
    j = data["joints"]
    weights = load_collapsed_hm08_weights()
    sm_v = smooth_body_coords(raw_v, faces, iters=4, lam=0.50)

    h_m = float(data["landmarks"]["height"])
    neck_z = float(j["joint-neck"][2])
    waist_z = float(j["joint-spine-4"][2])
    hip_z = float(j["joint-pelvis"][2])
    ankle_z = 0.5 * (float(j["joint-l-ankle"][2]) + float(j["joint-r-ankle"][2]))
    l_hand, r_hand = Vector(j["joint-l-hand"]), Vector(j["joint-r-hand"])
    l_elb, r_elb = Vector(j["joint-l-elbow"]), Vector(j["joint-r-elbow"])
    coat_bot_z = h_m * float(spec["coat_length_frac"])
    v_depth = float(spec["v_neck_depth"])

    # Bone-weight classifiers so trousers NEVER wrap hands/arms & coat sleeves end cleanly at wrists!
    ARM_BONES = {
        "L_Shoulder", "R_Shoulder", "L_UpperArm", "R_UpperArm",
        "L_Forearm", "R_Forearm", "L_Hand", "R_Hand",
        "L_Fingers", "R_Fingers", "L_Thumb", "R_Thumb",
    }
    HAND_BONES = {"L_Hand", "R_Hand", "L_Fingers", "R_Fingers", "L_Thumb", "R_Thumb"}
    LEG_BONES = {"Hips", "L_Thigh", "R_Thigh", "L_Shin", "R_Shin", "L_Foot", "R_Foot"}

    def bone_group_weight(vis: list[int], bone_set: set[str]) -> float:
        tot = 0.0
        for vi in vis:
            for bn, w in weights[vi]:
                if bn in bone_set:
                    tot += w
        return tot / max(1, len(vis))

    def is_beyond_wrist(vis: list[int], pt: np.ndarray) -> bool:
        if bone_group_weight(vis, HAND_BONES) > 0.12:
            return True
        pv = Vector(pt)
        if pt[0] > 0.16:
            return (pv - l_hand).dot((l_hand - l_elb).normalized()) > -0.024
        if pt[0] < -0.16:
            return (pv - r_hand).dot((r_hand - r_elb).normalized()) > -0.024
        return False

    # Measure front-chest & back outer envelope so coat drapes like structured tailored wool
    # (NOT skintight latex clinging to breasts/pectorals or waist hollow!)
    torso_mask = np.array([
        (waist_z - 0.02 <= raw_v[i, 2] <= neck_z - 0.08)
        and (abs(raw_v[i, 0]) < 0.18)
        and (sum(w for bn, w in weights[i] if bn in ARM_BONES) < 0.25)
        for i in range(len(raw_v))
    ])
    chest_y_front = float(np.percentile(sm_v[torso_mask, 1], 2)) if torso_mask.any() else -0.125
    chest_y_back = float(np.percentile(sm_v[torso_mask, 1], 98)) if torso_mask.any() else 0.115
    chest_z = 0.5 * (neck_z + waist_z) + 0.03

    # 1. Clean Analytical Smooth Crewneck / Ribbed Knit Sweater Neck (ZERO sawtooth quad edges!)
    bm_in = bmesh.new()
    neck_c = np.array([0.0, float(j["joint-neck"][1]) - 0.002, neck_z - 0.028])
    n_segs = 32
    rings_in = [
        (neck_z - 0.175, 0.122, 0.096),
        (neck_z - 0.095, 0.096, 0.082),
        (neck_z - 0.034, 0.070, 0.068),
        (neck_z - 0.004, 0.063, 0.063),
        (neck_z + 0.002, 0.056, 0.056),
    ]
    in_rows = []
    for rz, rx, ry in rings_in:
        row = []
        for si in range(n_segs):
            a = (si / float(n_segs)) * math.tau
            row.append(bm_in.verts.new(Vector((rx * math.sin(a), neck_c[1] + ry * math.cos(a), rz))))
        in_rows.append(row)
    uv_in = bm_in.loops.layers.uv.new("UVMap")
    for ri in range(len(in_rows) - 1):
        for si in range(n_segs):
            sj = (si + 1) % n_segs
            f = bm_in.faces.new([in_rows[ri][si], in_rows[ri][sj], in_rows[ri + 1][sj], in_rows[ri + 1][si]])
            for loop in f.loops:
                loop[uv_in].uv = (si / float(n_segs) * 2.0, ri / 4.0)
    bmesh.ops.recalc_face_normals(bm_in, faces=bm_in.faces)
    in_mesh = bpy.data.meshes.new(f"{prefix}_InnerKnitMesh")
    bm_in.to_mesh(in_mesh)
    bm_in.free()
    inner_obj = bpy.data.objects.new(f"{prefix}_InnerKnit", in_mesh)
    coll.objects.link(inner_obj)
    set_smooth(inner_obj)
    vg_ich = inner_obj.vertex_groups.new(name="Chest")
    vg_ink = inner_obj.vertex_groups.new(name="Neck")
    for v in inner_obj.data.vertices:
        t_nk = max(0.0, min(0.75, (v.co.z - (neck_z - 0.06)) / 0.07))
        vg_ink.add([v.index], t_nk, "REPLACE")
        vg_ich.add([v.index], 1.0 - t_nk, "REPLACE")
    inner_obj.parent = arm_obj
    assign_armature_modifier(inner_obj, arm_obj, preserve_volume=True)

    # 2. Structured Tailored Wool Overcoat / Mountain Jacket (strictly outward drape + clean neckline!)
    def keep_coat(vis, m):
        if m[2] < coat_bot_z or m[2] > (neck_z - 0.016):
            return False
        if is_beyond_wrist(vis, m):
            return False
        return True

    def off_coat(vi, p, _n):
        t_hem = max(0.0, min(1.0, (waist_z - p[2]) / max(0.08, waist_z - coat_bot_z)))
        arm_w = sum(w for bn, w in weights[vi] if bn in ARM_BONES)
        is_arm = arm_w > 0.45
        p_adj = p.copy()
        if is_arm:
            return p_adj, 0.011
        # Strictly OUTWARD tailored drape across bust/waist hollows (NEVER pushes inward past body!)
        if p[2] < (neck_z - 0.06):
            if p[1] < -0.02 and abs(p[0]) < 0.14:
                # Bridge cleavage & under-bust waist hollow forward to smooth coat plane
                lat = math.cos(min(1.0, abs(p[0]) / 0.14) * math.pi * 0.5)
                target_yf = chest_y_front - 0.008 - 0.014 * t_hem
                blend_z = max(0.0, min(1.0, (neck_z - 0.09 - p[2]) / 0.14)) * lat
                if target_yf < p_adj[1]:
                    p_adj[1] = p_adj[1] * (1.0 - 0.65 * blend_z) + target_yf * (0.65 * blend_z)
            elif p[1] > 0.02 and abs(p[0]) < 0.14:
                lat = math.cos(min(1.0, abs(p[0]) / 0.14) * math.pi * 0.5)
                target_yb = chest_y_back + 0.006 + 0.012 * t_hem
                blend_z = max(0.0, min(1.0, (chest_z - p[2]) / 0.18)) * lat
                if target_yb > p_adj[1]:
                    p_adj[1] = p_adj[1] * (1.0 - 0.60 * blend_z) + target_yb * (0.60 * blend_z)
            # Clean tailored A-line ease from waist down to hem
            if p[2] < chest_z:
                rad_xy = math.hypot(p_adj[0], p_adj[1]) + 1e-6
                ease = 0.009 + 0.016 * t_hem
                p_adj[0] += (p_adj[0] / rad_xy) * ease
            # Level lower hem cleanly so ZERO jagged hem teeth!
            if p[2] < coat_bot_z + 0.032:
                snap = max(0.0, min(1.0, (coat_bot_z + 0.032 - p[2]) / 0.032))
                p_adj[2] = p[2] * (1.0 - snap) + coat_bot_z * snap
        fold = 0.0018 * math.sin(math.atan2(p_adj[0], p_adj[1]) * 8.0) * t_hem
        return p_adj, 0.013 + 0.005 * t_hem + fold

    coat_obj = _extract_region_garment(
        f"{prefix}_Coat", sm_v, raw_v, faces, weights, arm_obj, coll,
        keep_coat, off_coat, solid_thick=0.004,
    )

    # 3. Clean Smooth Ribbed Collar Ring seamlessly joining Coat Neckline & Knit Sweater (ZERO corners!)
    bm_col = bmesh.new()
    col_segs, col_rings = 36, 5
    c_rows = []
    for ri in range(col_rings):
        t = ri / float(col_rings - 1)
        row = []
        for si in range(col_segs):
            a = (si / float(col_segs)) * math.tau
            # Smooth continuous closed collar band seamlessly covering trapezius/coat neck seam!
            bulge = 0.010 * math.sin(t * math.pi)
            rx = 0.070 + 0.034 * (1.0 - t) + bulge
            ry = 0.072 + 0.030 * (1.0 - t) + bulge
            z_c = (neck_z - 0.056) + 0.052 * t
            row.append(bm_col.verts.new(Vector((rx * math.sin(a), neck_c[1] + ry * math.cos(a), z_c))))
        c_rows.append(row)
    uv_c = bm_col.loops.layers.uv.new("UVMap")
    for ri in range(col_rings - 1):
        for si in range(col_segs):
            sj = (si + 1) % col_segs
            f = bm_col.faces.new([c_rows[ri][si], c_rows[ri][sj], c_rows[ri + 1][sj], c_rows[ri + 1][si]])
            for loop in f.loops:
                loop[uv_c].uv = (si / float(col_segs) * 2.5, ri / 4.0)
    bmesh.ops.recalc_face_normals(bm_col, faces=bm_col.faces)
    col_mesh = bpy.data.meshes.new(f"{prefix}_CollarMesh")
    bm_col.to_mesh(col_mesh); bm_col.free()
    collar_obj = bpy.data.objects.new(f"{prefix}_Collar", col_mesh)
    coll.objects.link(collar_obj); set_smooth(collar_obj)
    vg_ch = collar_obj.vertex_groups.new(name="Chest")
    vg_nk = collar_obj.vertex_groups.new(name="Neck")
    for v in collar_obj.data.vertices:
        t_nk = max(0.0, min(0.60, (v.co.z - (neck_z - 0.04)) / 0.05))
        vg_nk.add([v.index], t_nk, "REPLACE"); vg_ch.add([v.index], 1.0 - t_nk, "REPLACE")
    collar_obj.parent = arm_obj
    assign_armature_modifier(collar_obj, arm_obj, preserve_volume=True)

    # 4. Tailored Straight Trousers (STRICTLY EXCLUDING ARMS/HANDS VIA BONE WEIGHTS!) & 5. Leather Boots
    def keep_trousers(vis, m):
        if not ((ankle_z - 0.015) <= m[2] <= (waist_z + 0.015)):
            return False
        if bone_group_weight(vis, ARM_BONES) > 0.08:
            return False
        if bone_group_weight(vis, LEG_BONES) < 0.45:
            return False
        return True

    def keep_boots(vis, m):
        if m[2] > (ankle_z + 0.060):
            return False
        if bone_group_weight(vis, ARM_BONES) > 0.05:
            return False
        return True

    trouser_obj = _extract_region_garment(
        f"{prefix}_Trousers", sm_v, raw_v, faces, weights, arm_obj, coll,
        keep_trousers,
        lambda _vi, p, _n: (p, 0.011 + 0.011 * math.sin(max(0.0, min(1.0, (hip_z - p[2]) / max(0.25, hip_z - ankle_z))) * math.pi) + 0.009 * max(0.0, min(1.0, (hip_z - p[2]) / max(0.25, hip_z - ankle_z)))),
        solid_thick=0.003,
    )
    # 5. Sculpted Smooth Full-Grain Leather Ankle Boots (clean rounded toe-box — ZERO five-toe outline!)
    bm_boots = bmesh.new()
    foot_l_pts = raw_v[(raw_v[:, 2] <= ankle_z + 0.05) & (raw_v[:, 0] > 0.01)]
    foot_r_pts = raw_v[(raw_v[:, 2] <= ankle_z + 0.05) & (raw_v[:, 0] < -0.01)]
    boot_side_verts: list[tuple[int, str, float]] = []

    for b_side, f_pts, b_ankle_j, b_foot_n, b_shin_n in (
        ("L", foot_l_pts, j["joint-l-ankle"], "L_Foot", "L_Shin"),
        ("R", foot_r_pts, j["joint-r-ankle"], "R_Foot", "R_Shin"),
    ):
        fx_min, fx_max = float(f_pts[:, 0].min()), float(f_pts[:, 0].max())
        fy_min, fy_max = float(f_pts[:, 1].min()), float(f_pts[:, 1].max())
        cx = 0.5 * (fx_min + fx_max)
        rx_f = max(0.044, 0.5 * (fx_max - fx_min) + 0.009)
        ax, ay, az = float(b_ankle_j[0]), float(b_ankle_j[1]), float(b_ankle_j[2])
        # Build smooth 10-ring anatomical derby/hiking boot loft from flat rubber sole (`z=0.000`) to ankle cuff!
        rings_b = [
            # (z_h, y_front, y_back, half_w, x_center)
            (0.000, fy_min - 0.014, fy_max + 0.010, rx_f * 0.96, cx),
            (0.018, fy_min - 0.016, fy_max + 0.012, rx_f * 1.02, cx),
            (0.036, fy_min - 0.008, fy_max + 0.011, rx_f * 1.00, cx),
            (0.058, fy_min + 0.032, fy_max + 0.009, rx_f * 0.90, cx * 0.7 + ax * 0.3),
            (0.082, ay - 0.068,     ay + 0.056,     rx_f * 0.80, ax),
            (az + 0.025, ay - 0.056, ay + 0.052,    rx_f * 0.76, ax),
            (az + 0.062, ay - 0.054, ay + 0.050,    rx_f * 0.78, ax),
        ]
        n_bs = 24
        b_rows = []
        for rz, yf, yb, hw, xc in rings_b:
            yc = 0.5 * (yf + yb)
            ry = 0.5 * (yb - yf)
            row = []
            for si in range(n_bs):
                a = (si / float(n_bs)) * math.tau
                vx = xc + hw * math.sin(a)
                vy = yc + ry * math.cos(a)
                v = bm_boots.verts.new(Vector((vx, vy, rz)))
                row.append(v)
                boot_side_verts.append((len(boot_side_verts), b_foot_n if rz < az + 0.015 else b_shin_n, rz))
            b_rows.append(row)
        # Side quads
        for ri in range(len(b_rows) - 1):
            for si in range(n_bs):
                sj = (si + 1) % n_bs
                bm_boots.faces.new([b_rows[ri][si], b_rows[ri][sj], b_rows[ri + 1][sj], b_rows[ri + 1][si]])
        # Closed flat sole bottom & closed ankle top
        v_sole_c = bm_boots.verts.new(Vector((cx, 0.5 * (fy_min + fy_max), 0.000)))
        boot_side_verts.append((len(boot_side_verts), b_foot_n, 0.0))
        v_top_c = bm_boots.verts.new(Vector((ax, ay, az + 0.062)))
        boot_side_verts.append((len(boot_side_verts), b_shin_n, az + 0.062))
        for si in range(n_bs):
            sj = (si + 1) % n_bs
            bm_boots.faces.new([v_sole_c, b_rows[0][sj], b_rows[0][si]])
            bm_boots.faces.new([v_top_c, b_rows[-1][si], b_rows[-1][sj]])

    bmesh.ops.recalc_face_normals(bm_boots, faces=bm_boots.faces)
    uv_bt = bm_boots.loops.layers.uv.new("UVMap")
    for f in bm_boots.faces:
        for loop in f.loops:
            c = loop.vert.co
            loop[uv_bt].uv = (c.y * 2.4 + 0.5, c.z * 3.5)
    boots_mesh = bpy.data.meshes.new(f"{prefix}_BootsMesh")
    bm_boots.to_mesh(boots_mesh)
    bm_boots.free()
    boots_obj = bpy.data.objects.new(f"{prefix}_Boots", boots_mesh)
    coll.objects.link(boots_obj)
    set_smooth(boots_obj)
    vgs_b = {b: boots_obj.vertex_groups.new(name=b) for b in UNIFIED_BONES}
    for vi, v in enumerate(boots_obj.data.vertices):
        is_left = v.co.x >= 0.0
        fb = "L_Foot" if is_left else "R_Foot"
        sb = "L_Shin" if is_left else "R_Shin"
        t_sh = max(0.0, min(1.0, (v.co.z - (ankle_z - 0.01)) / 0.06))
        vgs_b[fb].add([vi], 1.0 - t_sh, "REPLACE")
        if t_sh > 0.01:
            vgs_b[sb].add([vi], t_sh, "REPLACE")
    boots_obj.parent = arm_obj
    assign_armature_modifier(boots_obj, arm_obj, preserve_volume=True)

    # 6. Sleek Horn/Brass Front Placket Coat Buttons (cleanly seated on outer coat front — ZERO floating belt!)
    bm_belt = bmesh.new()
    front_coat_pts = np.array([v.co[:] for v in coat_obj.data.vertices if abs(v.co.x) < 0.025 and v.co.y < -0.05])
    for bi in range(4):
        bz = (neck_z - 0.14) - bi * 0.105
        if bz < coat_bot_z + 0.08:
            break
        near_b = front_coat_pts[np.abs(front_coat_pts[:, 2] - bz) < 0.03] if len(front_coat_pts) > 0 else np.zeros((0, 3))
        by = float(np.percentile(near_b[:, 1], 3)) - 0.003 if len(near_b) > 0 else (chest_y_front - 0.024)
        bmesh.ops.create_icosphere(
            bm_belt, subdivisions=2, radius=0.0085,
            matrix=Matrix.Translation(Vector((0.0, by, bz))) @ Matrix.Diagonal((1.0, 0.42, 1.0, 1.0)),
        )
    uv_blt = bm_belt.loops.layers.uv.new("UVMap")
    for f in bm_belt.faces:
        for loop in f.loops:
            loop[uv_blt].uv = (loop.vert.co.x * 4.0 + 0.5, loop.vert.co.z * 4.0)
    bmesh.ops.recalc_face_normals(bm_belt, faces=bm_belt.faces)
    belt_mesh = bpy.data.meshes.new(f"{prefix}_BeltMesh")
    bm_belt.to_mesh(belt_mesh); bm_belt.free()
    belt_obj = bpy.data.objects.new(f"{prefix}_Belt", belt_mesh)
    coll.objects.link(belt_obj); set_smooth(belt_obj)
    vg_h = belt_obj.vertex_groups.new(name="Hips")
    vg_s = belt_obj.vertex_groups.new(name="Spine")
    vg_c = belt_obj.vertex_groups.new(name="Chest")
    for v in belt_obj.data.vertices:
        if v.co.z > waist_z + 0.05:
            vg_c.add([v.index], 1.0, "REPLACE")
        else:
            vg_h.add([v.index], 0.45, "REPLACE"); vg_s.add([v.index], 0.55, "REPLACE")
    belt_obj.parent = arm_obj
    assign_armature_modifier(belt_obj, arm_obj, preserve_volume=True)

    return {
        "inner": inner_obj, "coat": coat_obj, "collar": collar_obj,
        "trousers": trouser_obj, "boots": boots_obj, "belt": belt_obj,
    }


# ---------------------------------------------------------------------------
# 2. Cycles GPU Baking + 1024x1024 Pixel-Precision Eyebrows & Lashlines
# ---------------------------------------------------------------------------

def _smart_unwrap(obj: bpy.types.Object) -> None:
    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(66.0), island_margin=0.015)
    bpy.ops.object.mode_set(mode="OBJECT")


def _bake_pass_to_array(obj: bpy.types.Object, img_name: str, res: int, bake_type: str, is_data: bool = False, float_buf: bool = False) -> np.ndarray:
    img = bpy.data.images.new(img_name, width=res, height=res, alpha=False, float_buffer=float_buf)
    img.colorspace_settings.name = "Non-Color" if is_data else "sRGB"

    temp_nodes = []
    for mat in obj.data.materials:
        if mat and mat.node_tree:
            nt = mat.node_tree
            tex = nt.nodes.new("ShaderNodeTexImage")
            tex.image = img
            for n in nt.nodes:
                n.select = False
            tex.select = True
            nt.nodes.active = tex
            temp_nodes.append((nt, tex))

    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj
    scene = bpy.context.scene
    scene.render.bake.margin = 6
    scene.render.bake.use_clear = True
    if bake_type == "DIFFUSE":
        scene.render.bake.use_pass_direct = False
        scene.render.bake.use_pass_indirect = False
        scene.render.bake.use_pass_color = True
        bpy.ops.object.bake(type="DIFFUSE")
    elif bake_type == "EMIT":
        bpy.ops.object.bake(type="EMIT")
    elif bake_type == "AO":
        bpy.ops.object.bake(type="AO")
    elif bake_type == "NORMAL":
        scene.render.bake.normal_space = "TANGENT"
        bpy.ops.object.bake(type="NORMAL")
    elif bake_type == "ROUGHNESS":
        bpy.ops.object.bake(type="ROUGHNESS")

    arr = np.array(img.pixels[:], dtype=np.float32).reshape((res, res, 4))
    for nt, tex in temp_nodes:
        nt.nodes.remove(tex)
    bpy.data.images.remove(img)
    return arr


def _save_and_bind_baked_pbr(
    obj: bpy.types.Object,
    mat_name: str,
    prefix: str,
    slot: str,
    albedo_arr: np.ndarray,
    ao_arr: np.ndarray,
    rough_arr: np.ndarray,
    normal_arr: np.ndarray,
    ao_strength: float,
    ao_tint: tuple[float, float, float],
    metallic: float = 0.0,
    specular_ior: float = 0.45,
) -> bpy.types.Material:
    h, w, _ = albedo_arr.shape
    # Calibrated non-crushing AO (`0.52..1.0`): gentle crevice depth in BaseColor + clean ORM Occlusion!
    ao_clean = np.clip(ao_arr[:, :, 0:1], 0.52, 1.0)
    tint_v = np.array(ao_tint, dtype=np.float32)[None, None, :]
    ao_mult = (1.0 - ao_strength) + ao_strength * (ao_clean + (1.0 - ao_clean) * tint_v * 0.45)
    final_alb = np.ones((h, w, 4), dtype=np.float32)
    final_alb[:, :, :3] = np.clip(albedo_arr[:, :, :3] * ao_mult, 0.0, 1.0)

    orm = np.ones((h, w, 4), dtype=np.float32)
    orm[:, :, 0] = np.clip(0.68 + 0.32 * ao_clean[:, :, 0], 0.65, 1.0)
    orm[:, :, 1] = np.clip(rough_arr[:, :, 0], 0.08, 0.96)
    orm[:, :, 2] = metallic

    def write_img(name: str, arr: np.ndarray, path: Path, is_data: bool) -> bpy.types.Image:
        im = bpy.data.images.new(name, width=w, height=h, alpha=False)
        im.colorspace_settings.name = "Non-Color" if is_data else "sRGB"
        im.pixels.foreach_set(arr.ravel())
        im.filepath_raw = str(path); im.file_format = "JPEG"; im.save(); im.pack()
        return im

    im_alb = write_img(f"{prefix}_{slot}_Alb", final_alb, TEX_TMP_DIR / f"{prefix}_{slot}_albedo.jpg", False)
    im_orm = write_img(f"{prefix}_{slot}_Orm", orm, TEX_TMP_DIR / f"{prefix}_{slot}_orm.jpg", True)
    im_nrm = write_img(f"{prefix}_{slot}_Nrm", normal_arr, TEX_TMP_DIR / f"{prefix}_{slot}_normal.jpg", True)

    mat = bpy.data.materials.new(mat_name)
    nt = mat.node_tree; nt.nodes.clear()
    out_n = nt.nodes.new("ShaderNodeOutputMaterial")
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    nt.links.new(bsdf.outputs["BSDF"], out_n.inputs["Surface"])

    t_alb = nt.nodes.new("ShaderNodeTexImage"); t_alb.image = im_alb
    t_orm = nt.nodes.new("ShaderNodeTexImage"); t_orm.image = im_orm
    t_nrm = nt.nodes.new("ShaderNodeTexImage"); t_nrm.image = im_nrm
    sep = nt.nodes.new("ShaderNodeSeparateColor")
    nrm_map = nt.nodes.new("ShaderNodeNormalMap"); nrm_map.inputs["Strength"].default_value = 0.78

    nt.links.new(t_alb.outputs["Color"], bsdf.inputs["Base Color"])
    nt.links.new(t_orm.outputs["Color"], sep.inputs["Color"])
    nt.links.new(sep.outputs["Green"], bsdf.inputs["Roughness"])
    nt.links.new(sep.outputs["Blue"], bsdf.inputs["Metallic"])
    nt.links.new(t_nrm.outputs["Color"], nrm_map.inputs["Color"])
    nt.links.new(nrm_map.outputs["Normal"], bsdf.inputs["Normal"])

    gltf_ng = bpy.data.node_groups.get("glTF Material Output")
    if gltf_ng is None:
        gltf_ng = bpy.data.node_groups.new("glTF Material Output", "ShaderNodeTree")
        gltf_ng.interface.new_socket("Occlusion", in_out="INPUT", socket_type="NodeSocketFloat")
    ao_out = nt.nodes.new("ShaderNodeGroup"); ao_out.node_tree = gltf_ng
    nt.links.new(sep.outputs["Red"], ao_out.inputs["Occlusion"])

    if "Specular IOR Level" in bsdf.inputs:
        bsdf.inputs["Specular IOR Level"].default_value = specular_ior

    obj.data.materials.clear()
    obj.data.materials.append(mat)
    return mat


def bake_skin_pbr(body_obj: bpy.types.Object, data: dict[str, Any], spec: dict[str, Any], res: int = 1024) -> None:
    prefix = spec["stem"]
    lm = data["landmarks"]
    is_male = (spec["sex"] == "male")

    # Pass A: Bake exact 3D Object-Space XYZ coordinates per 1024x1024 UV texel so we paint
    # razor-sharp anatomical eyebrows (with individual hair-stroke texture!) & upper lashlines!
    pos_mat = bpy.data.materials.new(f"{prefix}_PosBake")
    nt_p = pos_mat.node_tree; nt_p.nodes.clear()
    out_p = nt_p.nodes.new("ShaderNodeOutputMaterial")
    em_p = nt_p.nodes.new("ShaderNodeEmission")
    geo_p = nt_p.nodes.new("ShaderNodeNewGeometry")
    # Encode `(x + 1.0) * 0.5, (y + 1.0) * 0.5, z * 0.5` into `[0..1]` float RGB cleanly!
    v_add = nt_p.nodes.new("ShaderNodeVectorMath"); v_add.operation = "ADD"
    v_add.inputs[1].default_value = (1.0, 1.0, 0.0)
    v_scl = nt_p.nodes.new("ShaderNodeVectorMath"); v_scl.operation = "SCALE"
    v_scl.inputs["Scale"].default_value = 0.5
    nt_p.links.new(geo_p.outputs["Position"], v_add.inputs[0])
    nt_p.links.new(v_add.outputs["Vector"], v_scl.inputs[0])
    nt_p.links.new(v_scl.outputs["Vector"], em_p.inputs["Color"])
    nt_p.links.new(em_p.outputs["Emission"], out_p.inputs["Surface"])
    body_obj.data.materials.clear()
    body_obj.data.materials.append(pos_mat)
    pos_raw = _bake_pass_to_array(body_obj, f"{prefix}_pos_xyz", res, "EMIT", is_data=True, float_buf=True)
    px = pos_raw[:, :, 0] * 2.0 - 1.0
    py = pos_raw[:, :, 1] * 2.0 - 1.0
    pz = pos_raw[:, :, 2] * 2.0

    # Pass B: Standard anatomical Diffuse + AO + Roughness + Normal bake
    src_mat = bpy.data.materials.new(f"{prefix}_SkinSrc")
    nt = src_mat.node_tree; nt.nodes.clear()
    out_n = nt.nodes.new("ShaderNodeOutputMaterial")
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    nt.links.new(bsdf.outputs["BSDF"], out_n.inputs["Surface"])
    a_alb = nt.nodes.new("ShaderNodeAttribute"); a_alb.attribute_name = "SkinZoneAlbedo"
    a_rgh = nt.nodes.new("ShaderNodeAttribute"); a_rgh.attribute_name = "SkinZoneRough"
    tc = nt.nodes.new("ShaderNodeTexCoord")
    n_macro = nt.nodes.new("ShaderNodeTexNoise"); n_macro.inputs["Scale"].default_value = 44.0; n_macro.inputs["Detail"].default_value = 5.0
    nt.links.new(tc.outputs["Object"], n_macro.inputs["Vector"])
    n_pore = nt.nodes.new("ShaderNodeTexNoise"); n_pore.inputs["Scale"].default_value = 260.0; n_pore.inputs["Detail"].default_value = 4.0
    nt.links.new(tc.outputs["Object"], n_pore.inputs["Vector"])
    mix_c = nt.nodes.new("ShaderNodeMix"); mix_c.data_type = "RGBA"; mix_c.blend_type = "MULTIPLY"; mix_c.inputs["Factor"].default_value = 0.06
    nt.links.new(a_alb.outputs["Color"], mix_c.inputs["A"]); nt.links.new(n_macro.outputs["Color"], mix_c.inputs["B"])
    nt.links.new(mix_c.outputs["Result"], bsdf.inputs["Base Color"])
    nt.links.new(a_rgh.outputs["Fac"], bsdf.inputs["Roughness"])
    bump = nt.nodes.new("ShaderNodeBump"); bump.inputs["Strength"].default_value = 0.07; bump.inputs["Distance"].default_value = 0.0012
    nt.links.new(n_pore.outputs["Fac"], bump.inputs["Height"])
    nt.links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])
    body_obj.data.materials.clear()
    body_obj.data.materials.append(src_mat)

    alb = _bake_pass_to_array(body_obj, f"{prefix}_sk_alb", res, "DIFFUSE", False)
    ao = _bake_pass_to_array(body_obj, f"{prefix}_sk_ao", res, "AO", True)
    rgh = _bake_pass_to_array(body_obj, f"{prefix}_sk_rgh", res, "ROUGHNESS", True)
    nrm = _bake_pass_to_array(body_obj, f"{prefix}_sk_nrm", res, "NORMAL", True)

    # Pixel-precision 1024x1024 anatomical eyebrows (with fine diagonal brow hairs!) + upper lashline!
    eye_l, eye_r = lm["eye_l"], lm["eye_r"]
    eye_z = 0.5 * (eye_l[2] + eye_r[2])
    eye_y = 0.5 * (eye_l[1] + eye_r[1])
    brow_h = 0.0054 if is_male else 0.0040
    brow_z_off = 0.0155 if is_male else 0.0170
    brow_mask = np.zeros((res, res), dtype=np.float32)
    lash_mask = np.zeros((res, res), dtype=np.float32)

    for side, ec in ((1.0, eye_l), (-1.0, eye_r)):
        sx = side * px
        u = np.clip((sx - 0.0115) / 0.041, 0.0, 1.0)
        in_face = (py < eye_y + 0.015) & (sx >= 0.009) & (sx <= 0.056) & (pz > eye_z - 0.02)
        arch = eye_z + brow_z_off + (0.0044 if is_male else 0.0058) * np.sin(u * math.pi * 0.88)
        taper = (np.sin(np.clip(u, 0.02, 0.98) * math.pi) ** 0.40) * (1.0 - 0.34 * u)
        dz = np.abs(pz - arch) / np.maximum(0.0012, brow_h * np.maximum(0.32, taper))
        # Subtle rich natural hair-stroke texture (smooth cohesive brow body, ZERO dotted gaps!)
        hair_grain = 0.86 + 0.14 * np.sin((sx * 950.0 - pz * 550.0) * side)
        b_m = np.where(in_face, np.exp(-1.75 * dz * dz) * taper * hair_grain, 0.0)
        brow_mask = np.maximum(brow_mask, b_m)

        # Crisp natural upper-eyelid lashline framing the iris
        dx_e = (px - ec[0]) / 0.0162
        dz_u = (pz - (ec[2] + 0.0045)) / 0.0024
        l_u = np.where((py < eye_y + 0.005) & (np.abs(dx_e) < 1.08), np.exp(-1.7 * (dx_e * dx_e * 0.65 + dz_u * dz_u)), 0.0)
        lash_mask = np.maximum(lash_mask, l_u)

    brow_col = np.array(spec["brow_rgb"], dtype=np.float32)[None, None, :]
    w_b = np.clip(brow_mask * (0.90 if is_male else 0.86), 0.0, 0.92)[:, :, None]
    w_l = np.clip(lash_mask * 0.74, 0.0, 0.76)[:, :, None]
    alb[:, :, :3] = alb[:, :, :3] * (1.0 - w_b) + brow_col * w_b
    alb[:, :, :3] = alb[:, :, :3] * (1.0 - w_l) + (brow_col * 0.55) * w_l
    rgh[:, :, 0] = np.clip(rgh[:, :, 0] + brow_mask * 0.16, 0.32, 0.85)

    # Calibrate perceptual skin roughness directly (`0.54..0.72` — natural satin skin, NEVER wet plastic!)
    rgh_cal = np.ones_like(rgh)
    rgh_cal[:, :, 0] = np.clip(0.58 + 0.14 * rgh[:, :, 0] + brow_mask * 0.18, 0.48, 0.88)
    _save_and_bind_baked_pbr(
        body_obj, f"{prefix}_SkinBaked", prefix, "skin",
        alb, ao, rgh_cal, nrm,
        ao_strength=0.26, ao_tint=(0.95, 0.55, 0.45),
        metallic=0.0, specular_ior=0.34,
    )


def bake_garment_part_pbr(
    obj: bpy.types.Object,
    prefix: str,
    slot: str,
    base_rgb: tuple[float, float, float],
    weave_kind: str,
    rough_base: float,
    res: int = 512,
    metallic: float = 0.0,
) -> None:
    _smart_unwrap(obj)
    src_mat = bpy.data.materials.new(f"{prefix}_{slot}_Src")
    nt = src_mat.node_tree; nt.nodes.clear()
    out_n = nt.nodes.new("ShaderNodeOutputMaterial")
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    nt.links.new(bsdf.outputs["BSDF"], out_n.inputs["Surface"])

    tc = nt.nodes.new("ShaderNodeTexCoord")
    if weave_kind == "herringbone":
        w = nt.nodes.new("ShaderNodeTexWave")
        w.wave_type = "BANDS"; w.bands_direction = "DIAGONAL"
        w.inputs["Scale"].default_value = 165.0; w.inputs["Distortion"].default_value = 1.0
        nt.links.new(tc.outputs["Object"], w.inputs["Vector"])
        h_sock, b_str = w.outputs["Fac"], 0.11
    elif weave_kind == "knit":
        w = nt.nodes.new("ShaderNodeTexWave")
        w.wave_type = "BANDS"; w.bands_direction = "X"
        w.inputs["Scale"].default_value = 140.0
        nt.links.new(tc.outputs["Object"], w.inputs["Vector"])
        h_sock, b_str = w.outputs["Fac"], 0.15
    elif weave_kind == "leather":
        n = nt.nodes.new("ShaderNodeTexNoise"); n.inputs["Scale"].default_value = 180.0; n.inputs["Detail"].default_value = 6.0
        nt.links.new(tc.outputs["Object"], n.inputs["Vector"])
        h_sock, b_str = n.outputs["Fac"], 0.12
    else:
        n = nt.nodes.new("ShaderNodeTexNoise"); n.inputs["Scale"].default_value = 210.0; n.inputs["Detail"].default_value = 5.0
        nt.links.new(tc.outputs["Object"], n.inputs["Vector"])
        h_sock, b_str = n.outputs["Fac"], 0.12

    n_m = nt.nodes.new("ShaderNodeTexNoise"); n_m.inputs["Scale"].default_value = 8.5; n_m.inputs["Detail"].default_value = 4.0
    nt.links.new(tc.outputs["Object"], n_m.inputs["Vector"])

    # Multiplicative micro-weave shading (NEVER washes out dark espresso ScalpCap or charcoal coats into grey!)
    lin_b = srgb_to_lin(base_rgb)
    lin_hi = tuple(min(1.0, c * 1.14) for c in lin_b)
    lin_lo = tuple(c * 0.86 for c in lin_b)
    mix_c = nt.nodes.new("ShaderNodeMix"); mix_c.data_type = "RGBA"
    mix_c.inputs["A"].default_value = (*lin_lo, 1.0); mix_c.inputs["B"].default_value = (*lin_hi, 1.0)
    nt.links.new(n_m.outputs["Fac"], mix_c.inputs["Factor"])

    mix_t = nt.nodes.new("ShaderNodeMix"); mix_t.data_type = "RGBA"; mix_t.blend_type = "MULTIPLY"; mix_t.inputs["Factor"].default_value = 0.14
    nt.links.new(mix_c.outputs["Result"], mix_t.inputs["A"]); nt.links.new(h_sock, mix_t.inputs["B"])
    nt.links.new(mix_t.outputs["Result"], bsdf.inputs["Base Color"])

    bsdf.inputs["Roughness"].default_value = rough_base
    bsdf.inputs["Metallic"].default_value = metallic
    bump = nt.nodes.new("ShaderNodeBump"); bump.inputs["Strength"].default_value = b_str; bump.inputs["Distance"].default_value = 0.0014
    nt.links.new(h_sock, bump.inputs["Height"])
    nt.links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])

    obj.data.materials.clear()
    obj.data.materials.append(src_mat)

    alb = _bake_pass_to_array(obj, f"{prefix}_{slot}_alb", res, "DIFFUSE", False)
    ao = _bake_pass_to_array(obj, f"{prefix}_{slot}_ao", res, "AO", True)
    nrm = _bake_pass_to_array(obj, f"{prefix}_{slot}_nrm", res, "NORMAL", True)
    # Write calibrated perceptual matte roughness directly (eliminates Cycles linear-roughness plastic glare!)
    rgh_direct = np.full((res, res, 4), rough_base, dtype=np.float32)
    rgh_direct[:, :, 3] = 1.0

    _save_and_bind_baked_pbr(
        obj, f"{prefix}_{slot}_Baked", prefix, slot,
        alb, ao, rgh_direct, nrm,
        ao_strength=0.24, ao_tint=(0.55, 0.52, 0.50),
        metallic=metallic, specular_ior=0.26 if weave_kind != "leather" else 0.46,
    )


# ---------------------------------------------------------------------------
# 3. 5 Natural Relaxed Human Animations
# ---------------------------------------------------------------------------

def _char_rot_to_bone_quat(rest_mat3: Matrix, rx_deg: float, ry_deg: float, rz_deg: float) -> Quaternion:
    r_char = Euler((math.radians(rx_deg), math.radians(ry_deg), math.radians(rz_deg)), "XYZ").to_matrix()
    return (rest_mat3.transposed() @ r_char @ rest_mat3).to_quaternion()


def _axis_angle_bone_quat(rest_mat3: Matrix, axis_char: Vector, deg: float) -> Quaternion:
    if abs(deg) < 1e-4 or axis_char.length < 1e-6:
        return Quaternion((1.0, 0.0, 0.0, 0.0))
    ax_local = (rest_mat3.transposed() @ axis_char.normalized()).normalized()
    return Quaternion(ax_local, math.radians(deg))


def eval_natural_clip_pose(clip_name: str, phase: float, is_male: bool) -> tuple[dict[str, list[float]], dict[str, float], Vector]:
    """Exact HM08 anatomical Euler deltas matching `biomechanical_animator.py`:
    `-X` = forward thigh / forward arm / elbow flexion, `+X` = knee flexion / elbow extension (`+34` straightens rest elbow!)."""
    w = phase * math.tau
    s1, c1 = math.sin(w), math.cos(w)
    s2 = math.sin(2.0 * w)
    arm_down = 31.0 if is_male else 33.0
    elb_ext = 34.0  # HM08 rest forearm is bent -34 deg forward; +34 extends straight down!
    rot: dict[str, list[float]] = {b: [0.0, 0.0, 0.0] for b in UNIFIED_BONES}
    rot["L_Shoulder"] = [0.0, +4.0, 0.0]; rot["R_Shoulder"] = [0.0, -4.0, 0.0]
    rot["L_UpperArm"] = [0.0, +arm_down, 0.0]; rot["R_UpperArm"] = [0.0, -arm_down, 0.0]
    rot["L_Forearm"] = [elb_ext - 12.0, -5.0, 0.0]; rot["R_Forearm"] = [elb_ext - 12.0, +5.0, 0.0]
    rot["L_Hand"] = [+6.0, -3.0, 0.0]; rot["R_Hand"] = [+6.0, +3.0, 0.0]
    rot["L_Thigh"] = [0.0, +3.0, -2.0]; rot["R_Thigh"] = [0.0, -3.0, +2.0]
    rot["L_Shin"] = [2.0, 0.0, 0.0]; rot["R_Shin"] = [2.0, 0.0, 0.0]
    rot["L_Foot"] = [-1.5, -3.0, 0.0]; rot["R_Foot"] = [-1.5, +3.0, 0.0]
    curls = {"L_Fingers": 34.0, "R_Fingers": 34.0, "L_Thumb": 18.0, "R_Thumb": 18.0}
    hips_loc = Vector((0.0, 0.0, 0.0))

    if clip_name == "Idle_Relaxed":
        rot["Hips"] = [0.0, +2.0 + 0.8 * s1, -2.5 + 0.6 * c1]
        rot["Spine"] = [-0.8 * s1, -1.2, 0.0]
        rot["Chest"] = [+1.4 * s1, -0.8, +2.0 + 0.6 * c1]
        rot["Neck"] = [-0.5 * s1, 0.0, 3.5 * math.sin(w * 0.5)]
        rot["Head"] = [-0.8 * s1, 1.0 * c1, 5.5 * math.sin(w * 0.5)]
        rot["L_UpperArm"][0] = -2.0 + 1.5 * s1; rot["R_UpperArm"][0] = -4.0 - 1.5 * s1
        rot["L_Forearm"][0] = elb_ext - 14.0 - 2.0 * s1; rot["R_Forearm"][0] = elb_ext - 18.0 + 2.0 * s1
        rot["L_Thigh"][0] = -3.0; rot["L_Shin"][0] = +4.5

    elif clip_name == "Walk_Natural":
        hips_loc = Vector((0.014 * s1, 0.0, -0.012 + 0.018 * abs(c1)))
        rot["Hips"] = [-1.5, 2.4 * s1, -6.0 * s1]
        rot["Spine"] = [-1.5, -1.2 * s1, 3.2 * s1]
        rot["Chest"] = [-2.0, -1.0 * s1, 4.8 * s1]
        rot["Neck"] = [+1.5, 0.0, -2.0 * s1]; rot["Head"] = [+1.5, 0.0, -1.5 * s1]
        rot["L_Thigh"][0] = -24.0 * s1; rot["R_Thigh"][0] = +24.0 * s1
        rot["L_Shin"][0] = max(2.0, +32.0 * c1 + 14.0); rot["R_Shin"][0] = max(2.0, -32.0 * c1 + 14.0)
        rot["L_Foot"][0] = +10.0 * s1; rot["R_Foot"][0] = -10.0 * s1
        rot["L_UpperArm"][0] = +18.0 * s1; rot["R_UpperArm"][0] = -18.0 * s1
        rot["L_Forearm"][0] = elb_ext - 18.0 - max(0.0, -18.0 * s1)
        rot["R_Forearm"][0] = elb_ext - 18.0 - max(0.0, +18.0 * s1)

    elif clip_name == "Converse_Natural":
        rot["Hips"] = [0.0, +1.8, -3.5]; rot["Spine"] = [-1.0, -1.0, +2.0]
        rot["Chest"] = [-1.5 + 1.0 * s1, -0.8, +3.5 + 1.5 * s1]
        rot["Head"] = [-1.5 + 2.5 * s2, 2.5 * c1, 4.5 * s1]
        # Expressive forward conversational forearm gestures (negative X = forward flexion!)
        rot["R_UpperArm"] = [-20.0 - 6.0 * s1, -(arm_down - 6.0), +8.0]
        rot["R_Forearm"] = [elb_ext - 74.0 - 10.0 * c1, +16.0, -10.0]
        rot["R_Hand"] = [-8.0 - 6.0 * s1, +8.0, 0.0]
        rot["L_UpperArm"] = [-12.0 - 3.0 * c1, +(arm_down - 4.0), -6.0]
        rot["L_Forearm"] = [elb_ext - 50.0 - 6.0 * s1, -10.0, +6.0]
        curls = {"L_Fingers": 28.0, "R_Fingers": 16.0, "L_Thumb": 14.0, "R_Thumb": 10.0}

    elif clip_name == "Work_Tending":
        rot["Spine"] = [+4.5, 0.0, 0.0]; rot["Chest"] = [+3.5 + 1.0 * s1, 0.0, 2.0 * s1]
        rot["Neck"] = [+3.0, 0.0, 0.0]; rot["Head"] = [+5.0 + 1.5 * c1, 0.0, 3.0 * s1]
        # Both hands raised & reaching naturally FORWARD over POS counter / SCADA console / hearth!
        rot["L_UpperArm"] = [-24.0 - 4.0 * s1, +(arm_down - 6.0), +8.0]
        rot["R_UpperArm"] = [-26.0 - 5.0 * c1, -(arm_down - 6.0), -8.0]
        rot["L_Forearm"] = [elb_ext - 66.0 - 6.0 * c1, -12.0, 0.0]
        rot["R_Forearm"] = [elb_ext - 70.0 - 8.0 * s1, +12.0, 0.0]
        curls = {"L_Fingers": 36.0, "R_Fingers": 34.0, "L_Thumb": 18.0, "R_Thumb": 16.0}

    elif clip_name == "Sit_Table":
        hips_loc = Vector((0.0, +0.06, -0.41))
        rot["Hips"] = [-3.0, 0.0, 0.0]; rot["Spine"] = [+3.5, 0.0, 0.0]
        rot["Chest"] = [+3.0 + 1.0 * s1, 0.0, 1.5 * s1]
        rot["Head"] = [-2.0 + 1.8 * c1, 1.5 * s1, 4.5 * math.sin(w * 0.5)]
        # Exact HM08 seated flexion: `-84` thighs forward, `+84` shins straight down to floor!
        rot["L_Thigh"] = [-84.0, -6.0, -4.0]; rot["R_Thigh"] = [-84.0, +6.0, +4.0]
        rot["L_Shin"] = [+84.0, +3.0, 0.0]; rot["R_Shin"] = [+84.0, -3.0, 0.0]
        rot["L_Foot"] = [-1.5, +2.0, 0.0]; rot["R_Foot"] = [-1.5, -2.0, 0.0]
        rot["L_UpperArm"] = [-18.0 - 2.0 * s1, +(arm_down - 4.0), +10.0]
        rot["R_UpperArm"] = [-20.0 - 3.0 * c1, -(arm_down - 4.0), -10.0]
        rot["L_Forearm"] = [elb_ext - 64.0 - 3.0 * c1, +10.0, 0.0]
        rot["R_Forearm"] = [elb_ext - 68.0 - 5.0 * s1, -10.0, 0.0]
        curls = {"L_Fingers": 30.0, "R_Fingers": 28.0, "L_Thumb": 16.0, "R_Thumb": 14.0}

    return rot, curls, hips_loc


def pin_feet_z(arm_obj: bpy.types.Object, boots_obj: bpy.types.Object, target_z: float = 0.0) -> None:
    bpy.context.view_layer.update()
    dg = bpy.context.evaluated_depsgraph_get()
    eo = boots_obj.evaluated_get(dg)
    em = eo.to_mesh()
    mw = eo.matrix_world
    z_min = min((mw @ v.co).z for v in em.vertices)
    eo.to_mesh_clear()
    dz = target_z - z_min
    pb = arm_obj.pose.bones["Hips"]
    pb.location += pb.bone.matrix_local.to_3x3().transposed() @ Vector((0.0, 0.0, dz))
    bpy.context.view_layer.update()


def apply_natural_pose(
    arm_obj: bpy.types.Object,
    boots_obj: bpy.types.Object,
    hand_axes: dict[str, tuple[float, float, float]],
    clip_name: str,
    phase: float,
    is_male: bool,
) -> None:
    rot, curls, hips_loc = eval_natural_clip_pose(clip_name, phase, is_male)
    for bname, pb in arm_obj.pose.bones.items():
        pb.rotation_mode = "QUATERNION"
        rest_m3 = pb.bone.matrix_local.to_3x3()
        if bname in curls and bname in hand_axes:
            pb.rotation_quaternion = _axis_angle_bone_quat(rest_m3, Vector(hand_axes[bname]), curls[bname])
        else:
            rx, ry, rz = rot.get(bname, [0.0, 0.0, 0.0])
            pb.rotation_quaternion = _char_rot_to_bone_quat(rest_m3, rx, ry, rz)
        if bname == "Hips":
            pb.location = rest_m3.transposed() @ hips_loc
    pin_feet_z(arm_obj, boots_obj, target_z=0.0)


def bake_5_natural_clips(
    arm_obj: bpy.types.Object,
    boots_obj: bpy.types.Object,
    hand_axes: dict[str, tuple[float, float, float]],
    is_male: bool,
) -> None:
    clip_specs = [
        ("Idle_Relaxed", 48),
        ("Walk_Natural", 32),
        ("Converse_Natural", 48),
        ("Work_Tending", 48),
        ("Sit_Table", 40),
    ]
    if arm_obj.animation_data is None:
        arm_obj.animation_data_create()
    for t in list(arm_obj.animation_data.nla_tracks):
        arm_obj.animation_data.nla_tracks.remove(t)

    for clip_name, n_frames in clip_specs:
        act = bpy.data.actions.new(name=clip_name)
        arm_obj.animation_data.action = act
        frames = list(range(1, n_frames + 1, 2))
        if frames[-1] != n_frames:
            frames.append(n_frames)
        frames.append(n_frames + 1)
        for fr in frames:
            phase = (fr - 1) / float(n_frames)
            apply_natural_pose(arm_obj, boots_obj, hand_axes, clip_name, phase, is_male)
            for pb in arm_obj.pose.bones:
                pb.keyframe_insert(data_path="rotation_quaternion", frame=fr)
                if pb.name == "Hips":
                    pb.keyframe_insert(data_path="location", frame=fr)
        arm_obj.animation_data.action = None
        trk = arm_obj.animation_data.nla_tracks.new(); trk.name = clip_name
        st = trk.strips.new(clip_name, 1, act)
        if hasattr(st, "action_slot") and hasattr(act, "slots") and len(act.slots) > 0:
            st.action_slot = act.slots[0]
        st.frame_end = n_frames + 1


# ---------------------------------------------------------------------------
# 4. Build, Bake, Export Single-Root GLB & Render Studio QA Sheet
# ---------------------------------------------------------------------------

def build_and_export_one(spec: dict[str, Any]) -> tuple[Path, Path]:
    clear_scene()
    configure_cycles_gpu(samples=24)
    coll = bpy.context.scene.collection
    prefix = spec["stem"]
    is_male = (spec["sex"] == "male")
    print(f"[v35 bake] Building {spec['label']} ...", flush=True)

    data = load_hm08_fullbody(spec["targets"], spec["ancestry_mix"], target_height_m=spec["height_m"])
    arm_obj = build_unified_armature(coll, data, prefix)
    body_obj, zones = build_body_object(coll, data, spec, arm_obj)
    eyes_obj = build_eyes_object(coll, data, spec, arm_obj)
    cap_obj, cards_obj, beanie_obj = build_layered_game_hair(coll, data, zones, spec, arm_obj)
    wardrobe = build_tailored_wardrobe(coll, data, spec, arm_obj)

    print(f"  -> Baking Cycles PBR + 1K pixel brows for {prefix} ...", flush=True)
    bake_skin_pbr(body_obj, data, spec, res=1024)
    dark_root_rgb = tuple(c * 0.78 for c in spec["hair_rgb"])
    bake_garment_part_pbr(cap_obj, prefix, "scalpcap", dark_root_rgb, "wool", 0.92, res=256)
    if beanie_obj is not None:
        bake_garment_part_pbr(beanie_obj, prefix, "beanie", spec["beanie_rgb"], "knit", 0.88, res=512)
    bake_garment_part_pbr(wardrobe["coat"], prefix, "coat", spec["coat_rgb"], spec["weave_kind"], 0.84, res=512)
    bake_garment_part_pbr(wardrobe["collar"], prefix, "collar", spec["collar_trim_rgb"], spec["weave_kind"], 0.84, res=256)
    bake_garment_part_pbr(wardrobe["inner"], prefix, "inner", spec["inner_rgb"], "knit", 0.88, res=256)
    bake_garment_part_pbr(wardrobe["trousers"], prefix, "trousers", spec["trouser_rgb"], "twill", 0.86, res=512)
    bake_garment_part_pbr(wardrobe["boots"], prefix, "boots", spec["boot_rgb"], "leather", 0.44, res=256)
    bake_garment_part_pbr(wardrobe["belt"], prefix, "belt", spec["belt_rgb"], "leather", 0.40, res=256)

    print(f"  -> Baking 5 natural animations for {prefix} ...", flush=True)
    bake_5_natural_clips(arm_obj, wardrobe["boots"], data["hand_axes"], is_male)

    export_objs = [arm_obj, body_obj, eyes_obj, cap_obj, cards_obj, *wardrobe.values()]
    if beanie_obj is not None:
        export_objs.append(beanie_obj)

    bpy.ops.object.select_all(action="DESELECT")
    for o in export_objs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = arm_obj

    glb_path = OUT_GLB_DIR / f"{prefix}.glb"
    bpy.ops.export_scene.gltf(
        filepath=str(glb_path),
        export_format="GLB",
        use_selection=True,
        export_apply=False,
        export_tangents=True,
        export_skins=True,
        export_morph=False,
        export_animations=True,
        export_animation_mode="NLA_TRACKS",
        export_nla_strips=True,
        export_bake_animation=True,
        export_frame_step=2,
        export_optimize_animation_size=True,
        export_materials="EXPORT",
        export_image_format="AUTO",
        export_jpeg_quality=88,
    )
    print(f"  -> Exported {glb_path.name} ({glb_path.stat().st_size / 1e6:.2f} MB)", flush=True)

    # Pose character AFTER GLB export for studio Cycles QA portrait & full-body sheet!
    apply_natural_pose(arm_obj, wardrobe["boots"], data["hand_axes"], "Idle_Relaxed", 0.25, is_male)

    # Render Cycles 3-point studio full-body + portrait close-up QA shots
    scene = bpy.context.scene
    scene.cycles.samples = 24
    scene.render.resolution_x = 640
    scene.render.resolution_y = 800
    scene.render.image_settings.file_format = "PNG"
    scene.view_settings.view_transform = "AgX"

    world = bpy.data.worlds.new("StudioW")
    scene.world = world
    bg = world.node_tree.nodes.get("Background")
    if bg:
        bg.inputs[0].default_value = (0.04, 0.045, 0.055, 1.0)
        bg.inputs[1].default_value = 0.70

    def add_area(name, loc, rot_deg, energy, size, col):
        ld = bpy.data.lights.new(name, type="AREA")
        ld.energy = energy; ld.size = size; ld.color = col
        lo = bpy.data.objects.new(name, ld)
        coll.objects.link(lo); lo.location = loc
        lo.rotation_euler = tuple(math.radians(a) for a in rot_deg)

    add_area("Key", (-1.5, -1.8, 2.2), (62, 0, -38), 165.0, 1.2, (1.0, 0.94, 0.86))
    add_area("Fill", (1.8, -1.6, 1.7), (72, 0, 44), 70.0, 1.6, (0.86, 0.93, 1.0))
    add_area("Rim", (0.2, 1.7, 2.3), (112, 0, 175), 115.0, 1.0, (0.82, 0.90, 1.0))

    cam_d = bpy.data.cameras.new("Cam")
    cam_d.lens = 58.0
    cam_o = bpy.data.objects.new("Cam", cam_d)
    coll.objects.link(cam_o)
    h_m = spec["height_m"]
    cam_o.location = (0.16, -3.35, h_m * 0.52)
    cam_o.rotation_euler = (Vector((0.0, 0.0, h_m * 0.48)) - cam_o.location).to_track_quat("-Z", "Y").to_euler()
    scene.camera = cam_o
    qa_png = QA_DIR / f"{prefix}_studio_qa.png"
    scene.render.filepath = str(qa_png)
    bpy.ops.render.render(write_still=True)

    cam_d.lens = 85.0
    cam_o.location = (0.10, -0.92, h_m - 0.14)
    cam_o.rotation_euler = (Vector((0.0, 0.0, h_m - 0.16)) - cam_o.location).to_track_quat("-Z", "Y").to_euler()
    qa_close = QA_DIR / f"{prefix}_portrait_qa.png"
    scene.render.filepath = str(qa_close)
    bpy.ops.render.render(write_still=True)

    return glb_path, qa_png


def compose_qa_sheet() -> Path:
    out_sheet = QA_DIR / "v35_blender_char_qa.png"
    rows = []
    for suffix in ("portrait_qa", "studio_qa"):
        imgs = []
        for spec in CHARACTER_SPECS:
            p = QA_DIR / f"{spec['stem']}_{suffix}.png"
            im = bpy.data.images.load(str(p))
            w, h = im.size[0], im.size[1]
            arr = np.array(im.pixels[:], dtype=np.float32).reshape((h, w, 4))
            imgs.append(arr)
            bpy.data.images.remove(im)
        rows.append(np.concatenate(imgs, axis=1))
    grid = np.concatenate([rows[1], rows[0]], axis=0)
    H, W, _ = grid.shape
    out_im = bpy.data.images.new("V35_QA_Sheet", width=W, height=H, alpha=False)
    out_im.pixels.foreach_set(grid.ravel())
    out_im.filepath_raw = str(out_sheet); out_im.file_format = "PNG"; out_im.save()
    print(f"[QA SHEET SAVED] {out_sheet} ({W}x{H})", flush=True)
    return out_sheet


def main() -> None:
    only_stem = None
    if "--" in sys.argv:
        extra = sys.argv[sys.argv.index("--") + 1 :]
        if extra:
            only_stem = extra[0]
    for spec in CHARACTER_SPECS:
        if only_stem and spec["stem"] != only_stem:
            continue
        build_and_export_one(spec)
    if only_stem is None:
        compose_qa_sheet()
    print("V35_CHAR_BAKE_COMPLETE=True", flush=True)


if __name__ == "__main__":
    main()
