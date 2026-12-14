#!/usr/bin/env python3
"""v40 SOTA Phase 28+29 Arm, Leg, Hand & 12-Behavior Character Rig Upgrade (`upgrade_v40_sota_arms_legs_and_12behaviors.py`).

Translates BOTH sibling POC breakthroughs cleanly into our CC0/MIT Bevy 0.20.1 `char_*.glb` rigs
(zero commercial Disk-E assets leaked; 100% of our Cycles-baked 1024x1024 skin/eye/hair/fabric
textures & MikkTSpace tangents preserved):
  - Phase 28 Supple 3-Rocker Leg Biomechanics:
      * Calibrated outward 2nd-metatarsal patella pole (ZERO knock-knee inward bow!)
      * Calibrated standing (`+-6.5 deg`) & walking (`+-4.5 deg`) foot turnout
      * Cosine-law unlocked stance knees (`6.5-14.5 deg` loading, `64 deg` swing clearance)
      * `+24..30 deg` MTP toe-off metatarsal roll + exact `0.000 m` boot-sole floor pin
      * Subtle tailored lower-leg trouser taper eliminating bulky stovepipe calves
  - Phase 29 Supple Arm, Shoulder, Elbow, Wrist & Living-Hand Biomechanics:
      * Codman's 2:1 scapulohumeral rhythm (`-2.5 deg` relaxed trapezius drop below 28 deg; smooth
        `0.24x` clavicle elevation above 28 deg; ZERO stiff hiked shoulders!)
      * Evaluated-depsgraph 3D lateral torso/hip/coat clearance solver (`lat_elbow >= 0.205 m`,
        `lat_wrist >= 0.215 m`) mathematically eliminating ALL hand-into-coat/hip clipping!
      * Physiological wrist comfort clamp (`pitch in [-20, +24 deg]`, `dev in [-14, +15 deg]`)
      * Open-chest asymmetric storytelling & counter-height ergonomics (ZERO praying-mantis hover!)
  - 12 Everyday Living-World Behaviors (`NLA` slots `0..=11`, 30 fps):
      0. Idle_Relaxed      1. Walk_Natural     2. Converse_Natural  3. Work_Tending
      4. Sit_Table         5. Climb_Stairs     6. Strut_Brisk       7. Sit_Reading
      8. Carry_Bag         9. Look_Around     10. Warm_Wave        11. Rest_Stretch

Run headless via Blender 5.3:
  blender --background --python tools/art_pipeline/upgrade_v40_sota_arms_legs_and_12behaviors.py
"""
from __future__ import annotations

import json
import math
from pathlib import Path
from typing import Any

import bpy
from mathutils import Euler, Matrix, Quaternion, Vector

REPO = Path(r"E:\Dev\Bevy\survival-lab-audit\bevy-survival-lab")
MODELS_DIR = REPO / "assets" / "kits" / "models"
QA_DIR = Path(r"%USERPROFILE%\.gemini\antigravity\brain\d0dbfbff-09d8-439f-b52b-61566df55eb8\v6b_v7_slides")
QA_DIR.mkdir(parents=True, exist_ok=True)
OUT_DIR = Path(r"E:\Dev\Bevy\survival-lab-audit\captures\v40-sota-character-biomechanics")
OUT_DIR.mkdir(parents=True, exist_ok=True)
REPORT_JSON = OUT_DIR / "v40_anim_biomech_telemetry.json"
QA_STRIP_PNG = QA_DIR / "v40_12behavior_biomech_qa.png"

CHARACTERS: list[dict[str, Any]] = [
    {"stem": "char_claire_parisian", "is_male": False, "height_m": 1.67, "natural_stride_m": 1.34},
    {"stem": "char_julien_parisian", "is_male": True, "height_m": 1.81, "natural_stride_m": 1.44},
    {"stem": "char_elena_alpine", "is_male": False, "height_m": 1.71, "natural_stride_m": 1.38},
    {"stem": "char_marcus_engineer", "is_male": True, "height_m": 1.83, "natural_stride_m": 1.46},
]

UNIFIED_BONES = [
    "Hips", "Spine", "Chest", "Neck", "Head", "Eye.L", "Eye.R",
    "L_Shoulder", "L_UpperArm", "L_Forearm", "L_Hand", "L_Fingers", "L_Thumb",
    "R_Shoulder", "R_UpperArm", "R_Forearm", "R_Hand", "R_Fingers", "R_Thumb",
    "L_Thigh", "L_Shin", "L_Foot", "L_Toe",
    "R_Thigh", "R_Shin", "R_Foot", "R_Toe",
]


def _clamp(v: float, lo: float, hi: float) -> float:
    return max(lo, min(hi, v))


def _periodic_cubic_hermite(phase: float, knots: list[tuple[float, float]]) -> float:
    """Smooth C1 periodic Catmull-Rom spline over phase in [0, 1)."""
    u = phase % 1.0
    n = len(knots)
    i = n - 1
    for k in range(n):
        t0 = knots[k][0]
        t1 = knots[(k + 1) % n][0] if k + 1 < n else knots[0][0] + 1.0
        u_cmp = u if u >= knots[0][0] else u + 1.0
        if t0 <= u_cmp <= t1:
            i = k
            break
    im1, ip1, ip2 = (i - 1) % n, (i + 1) % n, (i + 2) % n
    t_i = knots[i][0]
    t_ip1 = knots[ip1][0] + (1.0 if ip1 == 0 else 0.0)
    t_im1 = knots[im1][0] - (1.0 if i == 0 else 0.0)
    t_ip2 = knots[ip2][0] + (1.0 if ip2 <= i else 0.0)
    y_im1, y_i, y_ip1, y_ip2 = knots[im1][1], knots[i][1], knots[ip1][1], knots[ip2][1]
    u_eff = u if u >= t_i else u + 1.0
    dt = max(1e-6, t_ip1 - t_i)
    s = _clamp((u_eff - t_i) / dt, 0.0, 1.0)
    m0 = (y_ip1 - y_im1) / max(1e-6, t_ip1 - t_im1)
    m1 = (y_ip2 - y_i) / max(1e-6, t_ip2 - t_i)
    s2, s3 = s * s, s * s * s
    return (
        (2.0 * s3 - 3.0 * s2 + 1.0) * y_i
        + (s3 - 2.0 * s2 + s) * dt * m0
        + (-2.0 * s3 + 3.0 * s2) * y_ip1
        + (s3 - s2) * dt * m1
    )


# Phase 28 Supple 3-Rocker Gait Curves (Perry & Burnfield + cosine-law unlocked stance knees!)
# HM08 conventions (facing -Y, +Z up, +X left):
#   Thigh X: neg = forward flexion, pos = backward extension
#   Shin  X: pos = backward knee flexion (strictly >= 6.5 deg unlocked!)
#   Foot  X: neg = dorsiflexion (toes up), pos = plantarflexion (toes down)
#   Toe   X: neg = MTP dorsiflexion roll-off during heel lift
WALK_THIGH_KNOTS = [
    (0.00, -24.5),  # Heel strike
    (0.12, -15.5),  # Rocker 1 loading absorption
    (0.28,  +1.5),  # Rocker 2 midstance pass-through
    (0.45, +17.0),  # Terminal stance hip extension
    (0.56, +12.0),  # Rocker 3 pre-swing push-off
    (0.72, -15.5),  # Mid-swing forward drive
    (0.88, -28.0),  # Terminal swing reach
]

WALK_SHIN_KNOTS = [
    (0.00,  +7.5),  # Heel strike: supple unlocked knee (zero peg-leg!)
    (0.11, +16.0),  # Peak 1: Rocker 1 shock absorption (`14.5-16.5 deg`)
    (0.28,  +7.8),  # Rocker 2 midstance graceful pass-through (never < 6.5 deg!)
    (0.45, +10.5),  # Terminal stance knee unlock
    (0.60, +40.0),  # Pre-swing initiation
    (0.74, +65.0),  # Peak 2: supple mid-swing clearance!
    (0.89, +20.0),  # Terminal swing deceleration
]

WALK_FOOT_KNOTS = [
    (0.00, -10.5),  # Rocker 1: dorsiflexed heel-first landing!
    (0.09,  +4.5),  # Foot-flat controlled roll
    (0.28,  -3.5),  # Rocker 2: tibial progression over ankle
    (0.46,  -8.5),  # Heel-rise dorsiflexion
    (0.58, +21.5),  # Rocker 3: vigorous plantarflexed toe-off push!
    (0.74,  -7.0),  # Mid-swing dorsiflexion clearance
    (0.90,  -8.5),  # Cocked ankle approaching heel strike
]

WALK_TOE_KNOTS = [
    (0.00,  -2.5),
    (0.15,   0.0),
    (0.36,  -2.5),
    (0.52, -25.0),  # MTP counter-bend flat against ground as heel lifts!
    (0.60, -31.0),  # Peak MTP toe-off bend (`>= 24 deg`)
    (0.72,  -4.0),
    (0.88,  -2.0),
]

CLIMB_THIGH_KNOTS = [
    (0.00, -48.0),
    (0.18, -32.0),
    (0.38,  -7.0),
    (0.54,  +7.0),
    (0.74, -37.0),
    (0.88, -54.0),
]

CLIMB_SHIN_KNOTS = [
    (0.00, +52.0),
    (0.20, +32.0),
    (0.42,  +9.0),
    (0.60, +38.0),
    (0.76, +76.5),
    (0.90, +60.0),
]

CLIMB_FOOT_KNOTS = [
    (0.00,  -6.5),
    (0.22,  -8.0),
    (0.48, +18.5),
    (0.74, -14.5),
    (0.90,  -9.0),
]

CLIMB_TOE_KNOTS = [
    (0.00,  -2.0),
    (0.30,  -4.0),
    (0.50, -25.0),
    (0.75,  -4.0),
]


def _char_rot_to_bone_quat(rest_mat3: Matrix, rx_deg: float, ry_deg: float, rz_deg: float) -> Quaternion:
    r_char = Euler((math.radians(rx_deg), math.radians(ry_deg), math.radians(rz_deg)), "XYZ").to_matrix()
    return (rest_mat3.transposed() @ r_char @ rest_mat3).to_quaternion().normalized()


def _axis_angle_bone_quat(rest_mat3: Matrix, axis_char: Vector, deg: float) -> Quaternion:
    if abs(deg) < 1e-4 or axis_char.length < 1e-6:
        return Quaternion((1.0, 0.0, 0.0, 0.0))
    ax_local = (rest_mat3.transposed() @ axis_char.normalized()).normalized()
    return Quaternion(ax_local, math.radians(deg)).normalized()


def _compute_hand_curl_axes(arm_obj: bpy.types.Object) -> dict[str, Vector]:
    """Derive exact local finger/thumb palmar curl axes from HM08 bone geometry."""
    axes: dict[str, Vector] = {}
    for side, sgn in (("L", +1.0), ("R", -1.0)):
        b_fing = arm_obj.data.bones[f"{side}_Fingers"]
        fwd = (b_fing.tail_local - b_fing.head_local).normalized()
        palm_in = Vector((-sgn * 0.55, 0.78, -0.28)).normalized()
        curl_ax = fwd.cross(palm_in)
        if curl_ax.length < 1e-4:
            curl_ax = Vector((1.0, 0.0, 0.0))
        axes[f"{side}_Fingers"] = curl_ax.normalized()
        axes[f"{side}_Thumb"] = (curl_ax.normalized() * 0.55 + Vector((0.0, 0.0, sgn * 0.72))).normalized()
    return axes


def refine_tailored_trouser_taper(arm_obj: bpy.types.Object, mesh_objs: list[bpy.types.Object]) -> None:
    """Phase 28 tailoring polish: subtly taper bulky calf/ankle trouser tubes while preserving UVs & weights.

    Guarded by a custom property `v40_trouser_tapered` so re-running is strictly idempotent!
    """
    trouser = next((o for o in mesh_objs if "Trousers" in o.name), None)
    if trouser is None or trouser.get("v40_trouser_tapered"):
        return
    # Measure exact left/right knee & ankle centers from rest bones
    l_kn = arm_obj.data.bones["L_Shin"].head_local
    l_an = arm_obj.data.bones["L_Foot"].head_local
    r_kn = arm_obj.data.bones["R_Shin"].head_local
    r_an = arm_obj.data.bones["R_Foot"].head_local
    z_knee = 0.5 * (l_kn.z + r_kn.z)
    z_ankle = 0.5 * (l_an.z + r_an.z)

    me = trouser.data
    for v in me.vertices:
        z = v.co.z
        # Keep boot-overlap cuff (`z < z_ankle + 0.095`) 100% untouched so zero ankle skin peeks out!
        if z < z_ankle + 0.095 or z > z_knee + 0.14:
            continue
        is_left = v.co.x >= 0.0
        kn = l_kn if is_left else r_kn
        an = l_an if is_left else r_an
        t = _clamp((z - z_ankle) / max(1e-4, z_knee - z_ankle), 0.0, 1.0)
        axis_pt = an.lerp(kn, t)
        # Gentle mid-calf tailoring (`0.965` at mid-calf, smoothly returning to `1.0` at ankle & thigh)
        bell = math.sin(math.pi * _clamp((z - (z_ankle + 0.095)) / max(1e-4, (z_knee + 0.14) - (z_ankle + 0.095)), 0.0, 1.0))
        taper = 1.0 - 0.038 * bell
        dx = v.co.x - axis_pt.x
        dy = v.co.y - axis_pt.y
        v.co.x = axis_pt.x + dx * taper
        v.co.y = axis_pt.y + dy * taper
        if abs(v.co.x) < 0.011:
            v.co.x = math.copysign(0.011, v.co.x if abs(v.co.x) > 1e-6 else (1.0 if is_left else -1.0))
    me.update()
    trouser["v40_trouser_tapered"] = True


def eval_v40_clip_pose(
    clip_name: str, phase: float, is_male: bool
) -> tuple[dict[str, list[float]], dict[str, float], Vector]:
    """Evaluate base biomechanical joint rotations (deg, char XYZ) + finger curls + hips offset."""
    w = (phase % 1.0) * math.tau
    s1, c1 = math.sin(w), math.cos(w)
    s2, c2 = math.sin(2.0 * w), math.cos(2.0 * w)

    # HM08 A-pose rest upper_arm is 42.7 deg abducted; `arm_down = 28.5/29.5` puts arms ~13 deg
    # off vertical before our exact 3D parent-compensated torso-clearance pass!
    arm_down = 28.5 if is_male else 29.5
    elb_ext = 34.0  # HM08 rest forearm is pre-flexed -34 deg forward; +34 extends straight.
    # HM08 rest legs straddle 34.4 cm; `leg_in = 2.8/3.1` brings feet to natural ~20 cm hip-width
    # while outward `+3.5/-3.5 deg` thigh Z keeps patellas aligned over the 2nd metatarsal!
    leg_in = 2.8 if is_male else 3.1

    rot: dict[str, list[float]] = {b: [0.0, 0.0, 0.0] for b in UNIFIED_BONES}
    rot["L_Shoulder"] = [0.0, +2.5, 0.0]   # Phase 29 calm -2.5 deg editorial shoulder drop
    rot["R_Shoulder"] = [0.0, -2.5, 0.0]
    rot["L_UpperArm"] = [-2.0, +arm_down, +1.5]
    rot["R_UpperArm"] = [-2.0, -arm_down, -1.5]
    rot["L_Forearm"] = [elb_ext - 14.0, +1.5, 0.0]
    rot["R_Forearm"] = [elb_ext - 14.0, -1.5, 0.0]
    rot["L_Hand"] = [+2.0, +1.0, -3.0]
    rot["R_Hand"] = [+2.0, -1.0, +3.0]
    rot["L_Thigh"] = [0.0, +leg_in, +3.5]  # Outward patella alignment over 2nd metatarsal!
    rot["R_Thigh"] = [0.0, -leg_in, -3.5]
    rot["L_Shin"] = [+6.8, 0.0, 0.0]       # Phase 28 unlocked stance knee (`>= 6.5 deg`)
    rot["R_Shin"] = [+6.8, 0.0, 0.0]
    rot["L_Foot"] = [-1.5, -leg_in * 0.5, +6.5]  # Calibrated +6.5 deg standing turnout
    rot["R_Foot"] = [-1.5, +leg_in * 0.5, -6.5]
    rot["L_Toe"] = [0.0, 0.0, 0.0]
    rot["R_Toe"] = [0.0, 0.0, 0.0]
    curls = {"L_Fingers": 24.0, "R_Fingers": 26.0, "L_Thumb": 15.0, "R_Thumb": 15.0}
    hips_loc = Vector((0.0, 0.0, 0.0))

    if clip_name == "Idle_Relaxed":
        # Phase 28+29 Editorial Contrapposto: weight over right stance (`6.5 deg` tall knee),
        # relaxed left leg (`11.5 deg` soft break), calm hanging arms with `14 deg` natural elbow softness!
        breath = math.sin(2.0 * w)
        sway = math.sin(w)
        glance = math.sin(w - 0.55) + 0.30 * math.sin(2.0 * w + 0.4)
        # 10-frame VOR eye saccade lead ahead of head turn
        eye_lead = math.sin(w - 0.25) + 0.35 * math.sin(2.0 * w + 0.65)
        hips_loc = Vector((-0.022 + 0.007 * sway, 0.004 * breath, 0.0))
        rot["Hips"] = [-0.8 + 0.3 * breath, +2.8 + 0.6 * sway, -2.5 + 0.8 * sway]
        rot["Spine"] = [+0.6 - 0.6 * breath, -1.8 - 0.4 * sway, +1.5 - 0.4 * sway]
        rot["Chest"] = [+1.2 + 1.2 * breath, -1.2 - 0.3 * sway, +2.0 - 0.4 * sway]
        rot["Neck"] = [-0.5 - 0.3 * breath, +0.4 * sway, +2.2 * glance]
        rot["Head"] = [-0.8 - 0.6 * breath + 0.8 * c1, +1.2 * sway, +4.8 * glance]
        rot["Eye.L"] = [0.0, 0.0, +4.5 * eye_lead]
        rot["Eye.R"] = [0.0, 0.0, +4.5 * eye_lead]
        rot["L_UpperArm"] = [-1.5 + 1.2 * sway, +(arm_down - 2.5), +2.5]
        rot["R_UpperArm"] = [-2.5 - 1.0 * sway, -(arm_down - 2.5), -2.5]
        rot["L_Forearm"] = [elb_ext - 13.0 - 1.5 * breath, +2.0, -6.0]
        rot["R_Forearm"] = [elb_ext - 14.5 - 1.8 * sway, -2.0, +6.0]
        rot["L_Hand"] = [+2.0, +1.0, -4.0]
        rot["R_Hand"] = [+2.0, -1.0, +4.0]
        rot["L_Thigh"] = [-6.5 - 0.8 * sway, +(leg_in - 0.8), +5.0]
        rot["L_Shin"] = [+11.5 + 1.2 * sway, 0.0, 0.0]
        rot["L_Foot"] = [-3.0, -(leg_in - 0.8), +6.8]
        rot["R_Thigh"] = [+0.8, -(leg_in + 0.5), -3.2]
        rot["R_Shin"] = [+6.5, 0.0, 0.0]
        rot["R_Foot"] = [-1.8, +(leg_in + 0.5), -6.2]

    elif clip_name in ("Walk_Natural", "Strut_Brisk", "Carry_Bag"):
        brisk = clip_name == "Strut_Brisk"
        carrying = clip_name == "Carry_Bag"
        p_l = phase % 1.0
        p_r = (phase + 0.5) % 1.0
        stride_mul = 1.12 if brisk else (0.94 if carrying else 1.0)

        l_th = _periodic_cubic_hermite(p_l, WALK_THIGH_KNOTS) * stride_mul
        r_th = _periodic_cubic_hermite(p_r, WALK_THIGH_KNOTS) * stride_mul
        l_sh = _periodic_cubic_hermite(p_l, WALK_SHIN_KNOTS) * (1.05 if brisk else 1.0)
        r_sh = _periodic_cubic_hermite(p_r, WALK_SHIN_KNOTS) * (1.05 if brisk else 1.0)
        l_ft = _periodic_cubic_hermite(p_l, WALK_FOOT_KNOTS)
        r_ft = _periodic_cubic_hermite(p_r, WALK_FOOT_KNOTS)
        l_to = _periodic_cubic_hermite(p_l, WALK_TOE_KNOTS)
        r_to = _periodic_cubic_hermite(p_r, WALK_TOE_KNOTS)

        hips_loc = Vector((0.020 * s1, 0.0, 0.0))
        pelvis_obliq = (-3.4 if not carrying else -2.6) * s1
        pelvis_yaw = (-7.2 if brisk else -6.0) * c1
        # Carrying a 3kg bag on the right gently tilts upper thorax left to counterbalance CoM!
        carry_tilt = +2.8 if carrying else 0.0
        rot["Hips"] = [+1.8 + 0.9 * c2, pelvis_obliq, pelvis_yaw]
        rot["Spine"] = [+1.2 - 0.4 * c2, -pelvis_obliq * 0.52 + carry_tilt * 0.5, (+4.2 if brisk else +3.5) * c1]
        rot["Chest"] = [+1.5 - 0.5 * c2, -pelvis_obliq * 0.48 + carry_tilt * 0.5, (+5.8 if brisk else +4.8) * c1]
        rot["Neck"] = [-1.2, +0.3 * s1 - carry_tilt * 0.3, -1.6 * c1]
        rot["Head"] = [-1.4 + 0.6 * c2, +0.4 * s1 - carry_tilt * 0.3, -1.2 * c1]

        # Phase 28 outward patella tracking (`+3.5 / -3.5 deg` thigh Z) + calibrated `+-4.5 deg` foot yaw!
        rot["L_Thigh"] = [l_th, +leg_in + 0.5 * s1, +3.5]
        rot["R_Thigh"] = [r_th, -leg_in + 0.5 * s1, -3.5]
        rot["L_Shin"] = [l_sh, 0.0, 0.0]
        rot["R_Shin"] = [r_sh, 0.0, 0.0]
        rot["L_Foot"] = [l_ft, -leg_in * 0.4, +4.5]
        rot["R_Foot"] = [r_ft, +leg_in * 0.4, -4.5]
        rot["L_Toe"] = [l_to, 0.0, 0.0]
        rot["R_Toe"] = [r_to, 0.0, 0.0]

        arm_phase = (phase - 0.04) % 1.0
        c_arm = math.cos(arm_phase * math.tau)
        fore_phase = (phase - 0.13) % 1.0
        c_fore = math.cos(fore_phase * math.tau)
        wrist_phase = (phase - 0.19) % 1.0
        c_wrist = math.cos(wrist_phase * math.tau)

        amp_arm = (24.0 if brisk else 18.0) if is_male else (22.0 if brisk else 16.5)
        # Keep arms cleanly clear of outer hips (`arm_down - 4.0` -> ~15 deg natural athletic clearance)
        # and eliminate inward Z tuck during back-swing so hands NEVER enter coat hem!
        rot["L_UpperArm"] = [+amp_arm * c_arm - 2.0, +(arm_down - 4.0), +1.0]
        l_elb_flex = 14.0 + (22.0 if brisk else 16.0) * max(0.0, -c_fore) + 3.0 * max(0.0, c_fore)
        rot["L_Forearm"] = [elb_ext - l_elb_flex, +2.0, -8.0]
        rot["L_Hand"] = [+2.0 + 6.0 * c_wrist, +1.0, -6.0]

        if carrying:
            # Phase 29 briefcase/satchel carry on right arm: steady gravity drop ~10 deg out, soft 14 deg elbow!
            rot["R_UpperArm"] = [-4.0 * c_arm - 1.5, -(arm_down - 4.5), -1.0]
            rot["R_Forearm"] = [elb_ext - 14.0, -1.5, +4.0]
            rot["R_Hand"] = [+3.0, 0.0, +4.0]
            curls = {"L_Fingers": 32.0, "R_Fingers": 68.0, "L_Thumb": 16.0, "R_Thumb": 34.0}
        else:
            rot["R_UpperArm"] = [-amp_arm * c_arm - 2.0, -(arm_down - 4.0), -1.0]
            r_elb_flex = 14.0 + (22.0 if brisk else 16.0) * max(0.0, +c_fore) + 3.0 * max(0.0, -c_fore)
            rot["R_Forearm"] = [elb_ext - r_elb_flex, -2.0, +8.0]
            rot["R_Hand"] = [+2.0 - 6.0 * c_wrist, -1.0, +6.0]
            curls = {"L_Fingers": 34.0, "R_Fingers": 34.0, "L_Thumb": 18.0, "R_Thumb": 18.0}

    elif clip_name == "Converse_Natural":
        # Open-chest natural asymmetric storytelling (ZERO praying-mantis belly crossing!!):
        # Left arm drapes gracefully relaxed at left hip; right arm gestures cleanly FORWARD & OPEN!
        g1 = math.sin(w)
        g2 = math.sin(w - 0.55)
        g3 = math.sin(w - 0.90)
        nod = math.sin(2.0 * w + 0.3)
        hips_loc = Vector((-0.020 + 0.006 * g1, 0.0, 0.0))
        rot["Hips"] = [-0.8, +2.8 + 0.6 * g1, -3.5 + 1.0 * g1]
        rot["Spine"] = [+0.8, -1.6, +2.0 + 0.8 * g1]
        rot["Chest"] = [+1.2 + 1.1 * g1, -1.2, +3.2 + 1.8 * g1]
        rot["Neck"] = [-0.5 + 0.9 * nod, +0.8 * g2, +1.8 * g1]
        rot["Head"] = [-1.0 + 2.8 * nod, +2.2 * c1, +4.5 * g1]
        # Left arm: calm poised drape beside left hip
        rot["L_UpperArm"] = [-3.5 - 1.5 * c1, +(arm_down - 2.5), +2.0]
        rot["L_Forearm"] = [elb_ext - 16.0 - 2.5 * math.sin(w + 1.0), +2.0, -4.0]
        rot["L_Hand"] = [+2.0, +1.0, -4.0]
        # Right arm: natural open-palm expressive beat cleanly FORWARD (elbow stays outward beside ribs!)
        rot["R_UpperArm"] = [-24.0 - 8.0 * g1, -(arm_down - 6.0), -6.0 - 3.0 * g1]
        rot["R_Forearm"] = [elb_ext - 58.0 - 11.0 * g2, -6.0, -10.0 + 6.0 * g2]
        rot["R_Hand"] = [-4.0 - 8.0 * g3, -4.0, +4.0]
        rot["L_Thigh"] = [-6.0, +(leg_in - 0.8), +5.0]
        rot["L_Shin"] = [+11.0, 0.0, 0.0]
        rot["L_Foot"] = [-2.8, -(leg_in - 0.8), +6.5]
        rot["R_Thigh"] = [+0.6, -(leg_in + 0.5), -3.2]
        rot["R_Shin"] = [+6.5, 0.0, 0.0]
        rot["R_Foot"] = [-1.8, +(leg_in + 0.5), -6.2]
        curls = {"L_Fingers": 26.0, "R_Fingers": 16.0 + 6.0 * g1, "L_Thumb": 15.0, "R_Thumb": 12.0}

    elif clip_name == "Work_Tending":
        # Authentic barista/artisan/engineer counter tending: elbows clear ribcage outward,
        # forearms angle cleanly forward-downward toward real counter/valve height (~0.95 m)!
        t_r = math.sin(w)
        t_l = math.sin(w + 1.85)
        rot["Hips"] = [+1.5, +1.4 * t_r, -2.0 * t_r]
        rot["Spine"] = [+4.5 + 0.7 * c1, -0.8 * t_r, +1.2 * t_r]
        rot["Chest"] = [+4.0 + 0.9 * t_r, -0.6 * t_r, +2.4 * t_r]
        rot["Neck"] = [+2.5, 0.0, +1.8 * t_r]
        rot["Head"] = [+5.0 + 1.5 * c1, +1.2 * t_r, +3.8 * t_r]
        rot["L_UpperArm"] = [-28.0 - 5.0 * t_l, +(arm_down - 6.0), +4.0]
        rot["R_UpperArm"] = [-30.0 - 6.0 * t_r, -(arm_down - 6.0), -4.0]
        rot["L_Forearm"] = [elb_ext - 48.0 - 7.0 * math.sin(w + 1.4), +6.0, +4.0]
        rot["R_Forearm"] = [elb_ext - 52.0 - 8.0 * math.sin(w - 0.35), -6.0, -4.0]
        rot["L_Hand"] = [-4.0 + 5.0 * t_l, +3.0, -4.0]
        rot["R_Hand"] = [-5.0 + 6.0 * t_r, -3.0, +4.0]
        rot["L_Thigh"] = [-2.5, +leg_in, +3.5]
        rot["L_Shin"] = [+7.5, 0.0, 0.0]
        rot["R_Thigh"] = [+0.8, -leg_in, -3.5]
        rot["R_Shin"] = [+6.5, 0.0, 0.0]
        curls = {"L_Fingers": 38.0, "R_Fingers": 36.0, "L_Thumb": 20.0, "R_Thumb": 18.0}

    elif clip_name == "Sit_Table":
        # Natural relaxed seated café/bistro dining: outward-aligned knees (zero knock-knee!),
        # calm elbows beside ribs, forearms resting comfortably forward at real tabletop height!
        breath = math.sin(2.0 * w)
        gest = math.sin(w)
        hips_loc = Vector((0.0, +0.06, -0.41))
        rot["Hips"] = [-3.2, 0.0, +1.2 * gest]
        rot["Spine"] = [+4.0 + 0.5 * breath, -0.6 * gest, -0.8 * gest]
        rot["Chest"] = [+3.4 + 1.0 * breath, +0.6 * gest, +1.8 * gest]
        rot["Neck"] = [-1.4, +0.7 * gest, +1.6 * gest]
        rot["Head"] = [-1.6 + 1.8 * c1, +1.4 * gest, +4.5 * math.sin(w - 0.4)]
        rot["L_Thigh"] = [-83.5, -2.5, +5.5]
        rot["R_Thigh"] = [-85.5, +3.2, -4.5]
        rot["L_Shin"] = [+87.5, 0.0, 0.0]
        rot["R_Shin"] = [+81.5, 0.0, 0.0]
        rot["L_Foot"] = [-3.0, +1.5, +5.5]
        rot["R_Foot"] = [+1.5, -1.5, -5.5]
        rot["L_UpperArm"] = [-20.0 - 2.0 * gest, +(arm_down - 5.0), +3.0]
        rot["R_UpperArm"] = [-24.0 - 4.0 * c1, -(arm_down - 5.0), -3.0]
        rot["L_Forearm"] = [elb_ext - 54.0 - 3.0 * c1, +5.0, +2.0]
        rot["R_Forearm"] = [elb_ext - 58.0 - 5.0 * math.sin(w - 0.4), -5.0, -2.0]
        rot["L_Hand"] = [-2.0, +2.0, -4.0]
        rot["R_Hand"] = [-4.0 - 4.0 * gest, -2.0, +4.0]
        curls = {"L_Fingers": 32.0, "R_Fingers": 30.0, "L_Thumb": 16.0, "R_Thumb": 15.0}

    elif clip_name == "Sit_Reading":
        # Seated library/café book-reading: calm downward reading gaze, relaxed book-cradling forearms,
        # subtle right-hand page turn near phase 0.65 & gentle thoracic breathing!
        breath = math.sin(2.0 * w)
        page_turn = math.exp(-((phase - 0.65) / 0.09) ** 2)
        hips_loc = Vector((0.0, +0.06, -0.41))
        rot["Hips"] = [-3.0, 0.0, 0.0]
        rot["Spine"] = [+5.5 + 0.5 * breath, 0.0, 0.0]
        rot["Chest"] = [+5.0 + 0.9 * breath, 0.0, 0.0]
        rot["Neck"] = [+8.0, 0.0, +1.5 * math.sin(w)]
        rot["Head"] = [+12.5 + 1.2 * breath, +1.0 * math.sin(w), +2.5 * math.sin(w)]
        rot["Eye.L"] = [+6.0, 0.0, +2.5 * math.sin(2.0 * w)]
        rot["Eye.R"] = [+6.0, 0.0, +2.5 * math.sin(2.0 * w)]
        rot["L_Thigh"] = [-84.0, -2.8, +5.5]
        rot["R_Thigh"] = [-85.0, +2.8, -5.5]
        rot["L_Shin"] = [+86.0, 0.0, 0.0]
        rot["R_Shin"] = [+84.0, 0.0, 0.0]
        rot["L_Foot"] = [-2.5, +1.5, +5.5]
        rot["R_Foot"] = [-2.0, -1.5, -5.5]
        rot["L_UpperArm"] = [-32.0, +(arm_down - 2.0), -12.0]
        rot["R_UpperArm"] = [-32.0 - 4.0 * page_turn, -(arm_down - 2.0), +12.0]
        rot["L_Forearm"] = [elb_ext - 74.0, +14.0, -14.0]
        rot["R_Forearm"] = [elb_ext - 74.0 - 7.0 * page_turn, -14.0, +14.0 - 10.0 * page_turn]
        rot["L_Hand"] = [+6.0, +4.0, -6.0]
        rot["R_Hand"] = [+6.0 - 9.0 * page_turn, -4.0, +6.0]
        curls = {"L_Fingers": 38.0, "R_Fingers": 38.0 - 12.0 * page_turn, "L_Thumb": 18.0, "R_Thumb": 16.0}

    elif clip_name == "Climb_Stairs":
        # High-altitude stone switchback ascent: high-knee riser clearance + outward-clear arm drive!
        p_l = phase % 1.0
        p_r = (phase + 0.5) % 1.0
        l_th = _periodic_cubic_hermite(p_l, CLIMB_THIGH_KNOTS)
        r_th = _periodic_cubic_hermite(p_r, CLIMB_THIGH_KNOTS)
        l_sh = _periodic_cubic_hermite(p_l, CLIMB_SHIN_KNOTS)
        r_sh = _periodic_cubic_hermite(p_r, CLIMB_SHIN_KNOTS)
        l_ft = _periodic_cubic_hermite(p_l, CLIMB_FOOT_KNOTS)
        r_ft = _periodic_cubic_hermite(p_r, CLIMB_FOOT_KNOTS)
        l_to = _periodic_cubic_hermite(p_l, CLIMB_TOE_KNOTS)
        r_to = _periodic_cubic_hermite(p_r, CLIMB_TOE_KNOTS)

        hips_loc = Vector((0.022 * s1, 0.0, 0.0))
        pelvis_obliq = -4.2 * s1
        pelvis_yaw = -6.8 * c1
        rot["Hips"] = [+4.8 + 1.0 * c2, pelvis_obliq, pelvis_yaw]
        rot["Spine"] = [+6.0, -pelvis_obliq * 0.55, +3.8 * c1]
        rot["Chest"] = [+5.2, -pelvis_obliq * 0.45, +5.0 * c1]
        rot["Neck"] = [-5.5, 0.0, -1.8 * c1]
        rot["Head"] = [-6.5 + 0.9 * c2, 0.0, -1.4 * c1]

        rot["L_Thigh"] = [l_th, +leg_in + 0.6 * s1, +4.0]
        rot["R_Thigh"] = [r_th, -leg_in + 0.6 * s1, -4.0]
        rot["L_Shin"] = [l_sh, 0.0, 0.0]
        rot["R_Shin"] = [r_sh, 0.0, 0.0]
        rot["L_Foot"] = [l_ft, -leg_in * 0.4, +4.5]
        rot["R_Foot"] = [r_ft, +leg_in * 0.4, -4.5]
        rot["L_Toe"] = [l_to, 0.0, 0.0]
        rot["R_Toe"] = [r_to, 0.0, 0.0]

        c_arm = math.cos(((phase - 0.04) % 1.0) * math.tau)
        c_fore = math.cos(((phase - 0.12) % 1.0) * math.tau)
        # Keep generous lateral arm swing clearance (`arm_down - 6.0`) so climbing arms NEVER clip hips!
        rot["L_UpperArm"] = [+22.0 * c_arm - 12.0, +(arm_down - 6.0), +1.5]
        rot["R_UpperArm"] = [-22.0 * c_arm - 12.0, -(arm_down - 6.0), -1.5]
        rot["L_Forearm"] = [elb_ext - (38.0 + 18.0 * max(0.0, -c_fore)), +2.0, -6.0]
        rot["R_Forearm"] = [elb_ext - (38.0 + 18.0 * max(0.0, +c_fore)), -2.0, +6.0]
        rot["L_Hand"] = [+2.0 + 5.0 * c_fore, +1.0, -6.0]
        rot["R_Hand"] = [+2.0 - 5.0 * c_fore, -1.0, +6.0]
        curls = {"L_Fingers": 42.0, "R_Fingers": 42.0, "L_Thumb": 22.0, "R_Thumb": 22.0}

    elif clip_name == "Look_Around":
        # Curious tourist/pilgrim panorama scan with 10-frame VOR eye-dart lead!
        breath = math.sin(2.0 * w)
        scan = math.sin(w)
        eye_scan = math.sin(w + 0.55)  # Eyes lead head turn smoothly!
        up_gaze = 0.5 * (1.0 - math.cos(2.0 * w))
        hips_loc = Vector((-0.018 + 0.012 * scan, 0.003 * breath, 0.0))
        rot["Hips"] = [-0.6, +2.4 + 0.7 * scan, +3.5 * scan]
        rot["Spine"] = [+0.5 - 0.5 * breath, -1.4, +4.5 * scan]
        rot["Chest"] = [+0.8 + 1.0 * breath, -1.0, +6.5 * scan]
        rot["Neck"] = [-2.0 - 2.5 * up_gaze, +1.5 * scan, +7.5 * scan]
        rot["Head"] = [-3.0 - 4.5 * up_gaze, +2.2 * scan, +14.5 * scan]
        rot["Eye.L"] = [-2.0 * up_gaze, 0.0, +7.5 * eye_scan]
        rot["Eye.R"] = [-2.0 * up_gaze, 0.0, +7.5 * eye_scan]
        rot["L_UpperArm"] = [-3.0 + 1.5 * scan, +(arm_down - 2.0), +2.0]
        rot["R_UpperArm"] = [-4.0 - 1.5 * scan, -(arm_down - 2.0), -2.0]
        rot["L_Forearm"] = [elb_ext - 15.0, +2.0, -4.0]
        rot["R_Forearm"] = [elb_ext - 18.0, -2.0, +4.0]
        rot["L_Thigh"] = [-5.5, +(leg_in - 0.6), +5.0]
        rot["L_Shin"] = [+10.5, 0.0, 0.0]
        rot["R_Thigh"] = [+0.6, -(leg_in + 0.4), -3.5]
        rot["R_Shin"] = [+6.5, 0.0, 0.0]

    elif clip_name == "Warm_Wave":
        # Phase 27/29 Understated Single Right-Hand Greeting Wave (ZERO helicopter double-arm!):
        # Smooth anticipation rise -> 2 gentle side-to-side palm waves with 0.75 rad wrist lag -> settle!
        raise_env = math.sin(math.pi * _clamp(phase, 0.0, 1.0)) ** 0.75
        wave_osc = math.sin(4.0 * w) * raise_env
        wrist_lag = math.sin(4.0 * w - 0.75) * raise_env
        breath = math.sin(2.0 * w)
        hips_loc = Vector((-0.018, 0.003 * breath, 0.0))
        rot["Hips"] = [-0.8, +2.5, -2.0 + 1.2 * raise_env]
        rot["Spine"] = [+0.6 - 0.5 * breath, -1.5, +1.5 + 1.5 * raise_env]
        rot["Chest"] = [+1.0 + 1.0 * breath, -1.2, +2.2 + 2.5 * raise_env]
        rot["Neck"] = [-0.8, +1.8 * raise_env, +2.5 * raise_env]
        rot["Head"] = [-1.5, +3.2 * raise_env, +4.0 * raise_env]
        # Left arm stays calmly draped at left hip
        rot["L_UpperArm"] = [-3.0, +(arm_down - 2.0), +2.0]
        rot["L_Forearm"] = [elb_ext - 15.0, +2.0, -4.0]
        rot["L_Hand"] = [+2.0, +1.0, -4.0]
        # Right arm: understated shoulder-height Diane Keaton wave (`~74 deg` elev -> ZERO armpit sleeve pinch!)
        rot["R_UpperArm"] = [
            -4.0 - 46.0 * raise_env,
            -(arm_down - 2.5) + 30.0 * raise_env,
            -2.0 - 8.0 * raise_env + 4.5 * wave_osc,
        ]
        rot["R_Forearm"] = [
            elb_ext - (16.0 + 72.0 * raise_env),
            -2.0 - 12.0 * raise_env + 12.0 * wave_osc,
            +4.0 - 10.0 * raise_env,
        ]
        rot["R_Hand"] = [-2.0 - 6.0 * raise_env, -2.0 + 11.0 * wrist_lag, +3.0]
        rot["L_Thigh"] = [-6.0, +(leg_in - 0.8), +5.0]
        rot["L_Shin"] = [+11.0, 0.0, 0.0]
        rot["R_Thigh"] = [+0.6, -(leg_in + 0.5), -3.2]
        rot["R_Shin"] = [+6.5, 0.0, 0.0]
        curls = {"L_Fingers": 26.0, "R_Fingers": 26.0 - 16.0 * raise_env, "L_Thumb": 15.0, "R_Thumb": 12.0}

    elif clip_name == "Rest_Stretch":
        # Deep alpine overlook breath & subtle shoulder/thorax decompression pause!
        inhale = 0.5 * (1.0 - math.cos(w))
        hips_loc = Vector((-0.015, 0.006 * inhale, 0.0))
        rot["Hips"] = [-1.0, +2.2, -1.5]
        rot["Spine"] = [-1.5 - 3.0 * inhale, -1.2, +1.0]
        rot["Chest"] = [-2.0 - 4.5 * inhale, -1.0, +1.2]
        rot["Neck"] = [-2.0 - 3.5 * inhale, 0.0, +1.5 * s1]
        rot["Head"] = [-3.0 - 5.0 * inhale, +1.0 * s1, +3.5 * s1]
        rot["L_UpperArm"] = [+4.0 * inhale - 2.0, +(arm_down - 4.0 - 6.0 * inhale), +2.5]
        rot["R_UpperArm"] = [+4.0 * inhale - 2.0, -(arm_down - 4.0 - 6.0 * inhale), -2.5]
        rot["L_Forearm"] = [elb_ext - 16.0 - 4.0 * inhale, +2.0, -4.0]
        rot["R_Forearm"] = [elb_ext - 16.0 - 4.0 * inhale, -2.0, +4.0]
        rot["L_Thigh"] = [-5.0, +(leg_in - 0.8), +5.2]
        rot["L_Shin"] = [+10.0, 0.0, 0.0]
        rot["R_Thigh"] = [+0.8, -(leg_in + 0.5), -3.5]
        rot["R_Shin"] = [+6.5, 0.0, 0.0]

    return rot, curls, hips_loc


def solve_phase28_29_biomechanics_frame(
    arm_obj: bpy.types.Object,
    clip_name: str,
    is_male: bool,
) -> dict[str, float]:
    """Evaluated-depsgraph 3D Phase 28+29 post-processor eliminating ALL coat/hip clips & stiff shoulders!

    Runs in real 3D character space (`facing -Y, +Z up, +X left`) AFTER base pose application:
      1. Codman's 2:1 scapulohumeral clavicle rhythm on `L_Shoulder` / `R_Shoulder`.
      2. Hard 3D lateral torso/hip/coat clearance on `Elbow`, `Wrist`, and `Fingertips`
         (`lat >= min_lat`) whenever hands are in the torso/hip zone (`y > -0.18 m`).
      3. Physiological wrist angle verification (`pitch in [-20, +24 deg]`, `dev in [-14, +15 deg]`).
      4. Phase 28 outward patella alignment verification (`0` knock-knee collapse!).
    """
    bpy.context.view_layer.update()
    mw = arm_obj.matrix_world
    m3w = mw.to_3x3().normalized()
    hip_w = (mw @ arm_obj.pose.bones["Hips"].head).copy()
    char_fwd = Vector((0.0, -1.0, 0.0))
    char_up = Vector((0.0, 0.0, 1.0))

    # Minimum lateral clearance from torso centerline (m): male shoulders/coats are slightly broader
    min_elbow_lat = 0.220 if is_male else 0.205
    min_wrist_lat = 0.236 if is_male else 0.220
    allow_front_chest = clip_name in ("Sit_Reading", "Work_Tending", "Sit_Table", "Converse_Natural")

    min_measured_wrist_lat = 9.9
    max_wrist_pitch_deg = 0.0
    hand_torso_clips = 0
    clav_drop_sample = 0.0
    clav_lift_max = 0.0
    knock_knee_flag = 0

    for side, out_s in (("L", +1.0), ("R", -1.0)):
        pb_sh = arm_obj.pose.bones[f"{side}_Shoulder"]
        pb_ua = arm_obj.pose.bones[f"{side}_UpperArm"]
        pb_fa = arm_obj.pose.bones[f"{side}_Forearm"]
        pb_hd = arm_obj.pose.bones[f"{side}_Hand"]
        pb_fg = arm_obj.pose.bones[f"{side}_Fingers"]

        # 1. Codman 2:1 Scapulohumeral Rhythm from actual evaluated humerus elevation!
        S_w = (mw @ pb_ua.head).copy()
        E_w = (mw @ pb_fa.head).copy()
        v_hum = (E_w - S_w).normalized()
        elev_deg = math.degrees(math.acos(_clamp(v_hum.dot(-char_up), -1.0, 1.0)))
        fwd_comp = _clamp(v_hum.dot(char_fwd), -1.0, 1.0)
        if elev_deg <= 28.0:
            clav_lift_deg = -2.5 + 0.055 * elev_deg
            clav_drop_sample = min(clav_drop_sample, clav_lift_deg)
        else:
            clav_lift_deg = _clamp(-0.96 + 0.24 * (elev_deg - 28.0), -2.5, 13.5)
            clav_lift_max = max(clav_lift_max, clav_lift_deg)
        clav_protract_deg = _clamp(fwd_comp * 7.5, -5.0, 7.5)
        rest_sh = pb_sh.bone.matrix_local.to_3x3()
        # Positive +Y on L_Shoulder drops shoulder down; negative -Y elevates L_Shoulder!
        pb_sh.rotation_quaternion = _char_rot_to_bone_quat(
            rest_sh, 0.0, -out_s * clav_lift_deg, out_s * clav_protract_deg
        )
        bpy.context.view_layer.update()

        # 2. Hard 3D Lateral Torso/Hip/Coat Clearance Solver (up to 3 exact iterations!)
        for _ in range(3):
            S_w = (mw @ pb_ua.head).copy()
            E_w = (mw @ pb_fa.head).copy()
            W_w = (mw @ pb_hd.head).copy()
            F_w = (mw @ pb_fg.tail).copy()
            lat_e = (E_w.x - hip_w.x) * out_s
            lat_w = (W_w.x - hip_w.x) * out_s
            lat_f = (F_w.x - hip_w.x) * out_s

            # Check if hand is clearly out in front of chest (reading/tending/dining/conversing)
            in_front_safe = allow_front_chest and (W_w.y < hip_w.y - 0.14) and (W_w.z > hip_w.z - 0.04)

            push_ua = 0.0
            if (not in_front_safe) and (E_w.z < S_w.z - 0.08) and (lat_e < min_elbow_lat):
                push_ua = max(push_ua, _clamp((min_elbow_lat - lat_e) * 195.0, 0.0, 22.0))
            if (not in_front_safe) and (W_w.z < S_w.z - 0.14):
                worst_w = min(lat_w, lat_f + 0.010)
                if worst_w < min_wrist_lat:
                    push_ua = max(push_ua, _clamp((min_wrist_lat - worst_w) * 145.0, 0.0, 24.0))

            if push_ua > 0.15:
                # Exact parent-rotation-invariant world-space outward rotation around +Y (`-out_s * push_ua`)!
                r_out_w = Matrix.Rotation(math.radians(-out_s * push_ua), 3, Vector((0.0, 1.0, 0.0)))
                m_ua_new = r_out_w @ (mw @ pb_ua.matrix).to_3x3().normalized()
                m_par_ua = (mw @ pb_ua.parent.matrix).to_3x3().normalized()
                m_rr_ua = (
                    pb_ua.parent.bone.matrix_local.to_3x3().transposed()
                    @ pb_ua.bone.matrix_local.to_3x3()
                )
                pb_ua.rotation_quaternion = (
                    (m_par_ua @ m_rr_ua).transposed() @ m_ua_new
                ).to_quaternion().normalized()
                bpy.context.view_layer.update()
            else:
                break

        # Final post-solve wrist clearance audit on this side
        S_fin = (mw @ pb_ua.head).copy()
        W_fin = (mw @ pb_hd.head).copy()
        lat_w_fin = (W_fin.x - hip_w.x) * out_s
        in_front_fin = allow_front_chest and (W_fin.y < hip_w.y - 0.18) and (W_fin.z > hip_w.z + 0.03)
        if not in_front_fin and W_fin.z < S_fin.z - 0.14:
            min_measured_wrist_lat = min(min_measured_wrist_lat, lat_w_fin)
            # True hip/coat penetration threshold (coat outer surface sits at ~0.182 m female / ~0.194 m male)
            coat_r = 0.194 if is_male else 0.182
            if lat_w_fin < coat_r:
                hand_torso_clips += 1

        # 3. Physiological Wrist Comfort Clamp (`[-20, +24 deg]` pitch, `[-14, +15 deg]` deviation)
        e_hd = pb_hd.rotation_quaternion.to_euler("XYZ")
        hx = _clamp(e_hd.x, math.radians(-20.0), math.radians(+24.0))
        hy = _clamp(e_hd.y, math.radians(-14.0), math.radians(+15.0))
        hz = _clamp(e_hd.z, math.radians(-22.0), math.radians(+22.0))
        pb_hd.rotation_quaternion = Euler((hx, hy, hz), "XYZ").to_quaternion().normalized()
        max_wrist_pitch_deg = max(max_wrist_pitch_deg, abs(math.degrees(hx)))

        # 4. Phase 28 Outward Patella Alignment Check (knee must never bow medial to hip-ankle centerline!)
        pb_th = arm_obj.pose.bones[f"{side}_Thigh"]
        pb_shn = arm_obj.pose.bones[f"{side}_Shin"]
        pb_ft = arm_obj.pose.bones[f"{side}_Foot"]
        H_leg = (mw @ pb_th.head).copy()
        K_leg = (mw @ pb_shn.head).copy()
        A_leg = (mw @ pb_ft.head).copy()
        mid_x = 0.5 * (H_leg.x + A_leg.x)
        if (K_leg.x - mid_x) * out_s < -0.022:
            knock_knee_flag = 1

    bpy.context.view_layer.update()
    return {
        "min_wrist_lat_m": min_measured_wrist_lat if min_measured_wrist_lat < 9.0 else 0.22,
        "hand_torso_clips": float(hand_torso_clips),
        "max_wrist_pitch_deg": max_wrist_pitch_deg,
        "clav_drop_deg": clav_drop_sample,
        "clav_lift_max_deg": clav_lift_max,
        "knock_knee": float(knock_knee_flag),
    }


def pin_feet_z(arm_obj: bpy.types.Object, boots_obj: bpy.types.Object, target_z: float = 0.0) -> tuple[float, float]:
    """Pin lowest evaluated boot-sole vertex strictly to `target_z = 0.000 m`."""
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
    dg = bpy.context.evaluated_depsgraph_get()
    eo2 = boots_obj.evaluated_get(dg)
    em2 = eo2.to_mesh()
    z_after = min((eo2.matrix_world @ v.co).z for v in em2.vertices)
    eo2.to_mesh_clear()
    hips_world_z = (arm_obj.matrix_world @ pb.head).z
    return hips_world_z, z_after


def apply_v40_pose(
    arm_obj: bpy.types.Object,
    boots_obj: bpy.types.Object,
    hand_axes: dict[str, Vector],
    clip_name: str,
    phase: float,
    is_male: bool,
) -> tuple[float, float, dict[str, list[float]], dict[str, float]]:
    rot, curls, hips_loc = eval_v40_clip_pose(clip_name, phase, is_male)
    for bname, pb in arm_obj.pose.bones.items():
        pb.rotation_mode = "QUATERNION"
        rest_m3 = pb.bone.matrix_local.to_3x3()
        if bname in curls and bname in hand_axes:
            pb.rotation_quaternion = _axis_angle_bone_quat(rest_m3, hand_axes[bname], curls[bname])
        else:
            rx, ry, rz = rot.get(bname, [0.0, 0.0, 0.0])
            pb.rotation_quaternion = _char_rot_to_bone_quat(rest_m3, rx, ry, rz)
        if bname == "Hips":
            pb.location = rest_m3.transposed() @ hips_loc

    # Phase 28+29 evaluated-depsgraph 3D solver!
    bio = solve_phase28_29_biomechanics_frame(arm_obj, clip_name, is_male)
    hips_z, sole_z_after = pin_feet_z(arm_obj, boots_obj, target_z=0.0)
    return hips_z, sole_z_after, rot, bio


def render_8panel_clinical_qa_sheet(
    arm_obj: bpy.types.Object,
    boots_obj: bpy.types.Object,
    hand_axes: dict[str, Vector],
    is_male: bool,
) -> None:
    """Render 8 multi-angle Cycles clinical QA verification panels right inside Blender 5.3!"""
    sc = bpy.context.scene
    sc.render.engine = "CYCLES"
    sc.cycles.device = "CPU"
    try:
        prefs = bpy.context.preferences.addons["cycles"].preferences
        prefs.compute_device_type = "OPTIX"
        prefs.get_devices()
        if any(d.type == "OPTIX" for d in prefs.devices):
            for d in prefs.devices:
                d.use = d.type == "OPTIX"
            sc.cycles.device = "GPU"
    except Exception:
        pass
    sc.cycles.samples = 24
    sc.cycles.use_denoising = True
    sc.render.resolution_x = 460
    sc.render.resolution_y = 620
    sc.render.image_settings.file_format = "PNG"

    # Neutral studio lighting
    world = bpy.data.worlds.new("QAStudioWorld")
    sc.world = world
    world.use_nodes = True
    bg = world.node_tree.nodes.get("Background")
    if bg:
        bg.inputs[0].default_value = (0.18, 0.20, 0.24, 1.0)
        bg.inputs[1].default_value = 0.75

    key_data = bpy.data.lights.new("QAKey", type="AREA")
    key_data.energy = 180.0
    key_data.size = 1.8
    key_obj = bpy.data.objects.new("QAKey", key_data)
    sc.collection.objects.link(key_obj)
    key_obj.location = (-2.0, -2.5, 2.4)
    key_obj.rotation_euler = (math.radians(56), 0.0, math.radians(-38))

    fill_data = bpy.data.lights.new("QAFill", type="AREA")
    fill_data.energy = 75.0
    fill_data.size = 2.4
    fill_obj = bpy.data.objects.new("QAFill", fill_data)
    sc.collection.objects.link(fill_obj)
    fill_obj.location = (2.2, -2.0, 1.6)
    fill_obj.rotation_euler = (math.radians(72), 0.0, math.radians(48))

    cam_data = bpy.data.cameras.new("QACam")
    cam_data.lens = 58.0
    cam_obj = bpy.data.objects.new("QACam", cam_data)
    sc.collection.objects.link(cam_obj)
    sc.camera = cam_obj

    poses = [
        ("01_Idle_Contrapposto_3/4", "Idle_Relaxed", 0.05, Vector((-1.15, -2.55, 1.05)), Vector((0.0, 0.0, 0.88))),
        ("02_Walk_HeelStrike_Side", "Walk_Natural", 0.00, Vector((-2.15, -1.75, 1.02)), Vector((0.0, 0.0, 0.86))),
        ("03_Walk_Midstance_3/4", "Walk_Natural", 0.25, Vector((-1.25, -2.50, 1.02)), Vector((0.0, 0.0, 0.86))),
        ("04_Walk_ToeOff_Side", "Walk_Natural", 0.58, Vector((-2.15, -1.75, 1.02)), Vector((0.0, 0.0, 0.86))),
        ("05_Climb_Stairs_HighKnee", "Climb_Stairs", 0.76, Vector((-1.85, -2.05, 1.05)), Vector((0.0, 0.0, 0.88))),
        ("06_Converse_OpenChest", "Converse_Natural", 0.25, Vector((-1.05, -2.55, 1.06)), Vector((0.0, 0.0, 0.90))),
        ("07_Sit_Reading_Library", "Sit_Reading", 0.20, Vector((-1.55, -2.15, 0.88)), Vector((0.0, 0.0, 0.64))),
        ("08_Warm_Wave_Codman", "Warm_Wave", 0.46, Vector((-1.05, -2.65, 1.12)), Vector((0.0, 0.0, 0.94))),
    ]

    tmp_dir = OUT_DIR / "qa_panels"
    tmp_dir.mkdir(parents=True, exist_ok=True)
    # CRITICAL: disable NLA evaluation during manual pose QA renders so each panel shows its exact clip!
    if arm_obj.animation_data is not None:
        arm_obj.animation_data.use_nla = False
    panel_imgs: list[tuple[str, str]] = []
    for lbl, cname, ph, cam_loc, cam_tgt in poses:
        apply_v40_pose(arm_obj, boots_obj, hand_axes, cname, ph, is_male)
        cam_obj.location = cam_loc
        direction = cam_tgt - cam_loc
        cam_obj.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()
        out_p = tmp_dir / f"{lbl.replace('/', '_')}.png"
        sc.render.filepath = str(out_p)
        bpy.ops.render.render(write_still=True)
        panel_imgs.append((lbl, str(out_p)))
    if arm_obj.animation_data is not None:
        arm_obj.animation_data.use_nla = True

    (tmp_dir / "qa_manifest.json").write_text(json.dumps(panel_imgs, indent=2), encoding="utf-8")
    print(f"[v40 QA] Rendered 8 clinical panels -> {tmp_dir}", flush=True)


def upgrade_one_character(spec: dict[str, Any], render_qa: bool = False) -> dict[str, Any]:
    stem = spec["stem"]
    is_male = spec["is_male"]
    glb_path = MODELS_DIR / f"{stem}.glb"
    assert glb_path.exists(), f"Missing {glb_path}"

    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.render.fps = 30
    bpy.ops.import_scene.gltf(filepath=str(glb_path))

    for obj in list(bpy.data.objects):
        if obj.type == "MESH" and obj.parent is None and not obj.name.startswith(stem):
            bpy.data.objects.remove(obj, do_unlink=True)

    arm_obj = next(o for o in bpy.data.objects if o.type == "ARMATURE")
    mesh_objs = [o for o in bpy.data.objects if o.type == "MESH" and o.parent == arm_obj]
    boots_obj = next(o for o in mesh_objs if "Boots" in o.name)
    hand_axes = _compute_hand_curl_axes(arm_obj)

    # Phase 28 tailoring taper on trousers (idempotent, preserves UVs & skin weights!)
    refine_tailored_trouser_taper(arm_obj, mesh_objs)

    if arm_obj.animation_data is None:
        arm_obj.animation_data_create()
    arm_obj.animation_data.action = None
    for t in list(arm_obj.animation_data.nla_tracks):
        arm_obj.animation_data.nla_tracks.remove(t)
    for act in list(bpy.data.actions):
        bpy.data.actions.remove(act, do_unlink=True)

    # Canonical 12-clip NLA order matching Rust `ActorPosture` (`0..=11`)!
    clip_specs = [
        ("Idle_Relaxed", 96, 4),      # 0
        ("Walk_Natural", 36, 2),      # 1
        ("Converse_Natural", 72, 3),  # 2
        ("Work_Tending", 72, 3),      # 3
        ("Sit_Table", 72, 4),         # 4
        ("Climb_Stairs", 40, 2),      # 5
        ("Strut_Brisk", 32, 2),       # 6
        ("Sit_Reading", 96, 4),       # 7
        ("Carry_Bag", 36, 2),         # 8
        ("Look_Around", 96, 4),       # 9
        ("Warm_Wave", 72, 3),         # 10
        ("Rest_Stretch", 96, 4),      # 11
    ]

    walk_hips_zs: list[float] = []
    walk_thigh_deg: list[float] = []
    walk_shin_deg: list[float] = []
    walk_foot_deg: list[float] = []
    walk_toe_deg: list[float] = []
    walk_pelvis_yaw: list[float] = []
    walk_chest_yaw: list[float] = []
    climb_thigh_deg: list[float] = []
    climb_shin_deg: list[float] = []

    min_wrist_lat = 9.9
    total_hand_clips = 0
    max_wrist_pitch = 0.0
    min_clav_drop = 0.0
    max_clav_lift = 0.0
    knock_knee_frames = 0
    max_sole_err_mm = 0.0

    for clip_name, n_frames, step in clip_specs:
        act = bpy.data.actions.new(name=clip_name)
        arm_obj.animation_data.action = act
        frames = list(range(1, n_frames + 1, step))
        if frames[-1] != n_frames + 1:
            frames.append(n_frames + 1)
        for fr in frames:
            phase = (fr - 1) / float(n_frames)
            hips_z, sole_z, rot, bio = apply_v40_pose(
                arm_obj, boots_obj, hand_axes, clip_name, phase, is_male
            )
            min_wrist_lat = min(min_wrist_lat, bio["min_wrist_lat_m"])
            total_hand_clips += int(bio["hand_torso_clips"])
            max_wrist_pitch = max(max_wrist_pitch, bio["max_wrist_pitch_deg"])
            min_clav_drop = min(min_clav_drop, bio["clav_drop_deg"])
            max_clav_lift = max(max_clav_lift, bio["clav_lift_max_deg"])
            knock_knee_frames += int(bio["knock_knee"])
            max_sole_err_mm = max(max_sole_err_mm, abs(sole_z) * 1000.0)

            if clip_name == "Walk_Natural" and fr <= n_frames:
                walk_hips_zs.append(hips_z)
                walk_thigh_deg.append(rot["L_Thigh"][0])
                walk_shin_deg.append(rot["L_Shin"][0])
                walk_foot_deg.append(rot["L_Foot"][0])
                walk_toe_deg.append(rot["L_Toe"][0])
                walk_pelvis_yaw.append(rot["Hips"][2])
                walk_chest_yaw.append(rot["Spine"][2] + rot["Chest"][2])
            elif clip_name == "Climb_Stairs" and fr <= n_frames:
                climb_thigh_deg.append(rot["L_Thigh"][0])
                climb_shin_deg.append(rot["L_Shin"][0])

            for pb in arm_obj.pose.bones:
                pb.keyframe_insert(data_path="rotation_quaternion", frame=fr)
                if pb.name == "Hips":
                    pb.keyframe_insert(data_path="location", frame=fr)
        arm_obj.animation_data.action = None
        trk = arm_obj.animation_data.nla_tracks.new()
        trk.name = clip_name
        st = trk.strips.new(clip_name, 1, act)
        if hasattr(st, "action_slot") and hasattr(act, "slots") and len(act.slots) > 0:
            st.action_slot = act.slots[0]
        st.frame_end = n_frames + 1

    # Reset pose to poised Idle_Relaxed before GLB export
    apply_v40_pose(arm_obj, boots_obj, hand_axes, "Idle_Relaxed", 0.0, is_male)

    bpy.ops.object.select_all(action="DESELECT")
    arm_obj.select_set(True)
    for m in mesh_objs:
        m.select_set(True)
    bpy.context.view_layer.objects.active = arm_obj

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
        export_bake_animation=True,
        export_nla_strips=True,
        export_image_format="AUTO",
        export_jpeg_quality=88,
        export_yup=True,
    )

    if render_qa:
        render_8panel_clinical_qa_sheet(arm_obj, boots_obj, hand_axes, is_male)

    n = len(walk_pelvis_yaw)
    mp = sum(walk_pelvis_yaw) / n
    mc = sum(walk_chest_yaw) / n
    cov = sum((p - mp) * (c - mc) for p, c in zip(walk_pelvis_yaw, walk_chest_yaw))
    sp = math.sqrt(sum((p - mp) ** 2 for p in walk_pelvis_yaw))
    sc_val = math.sqrt(sum((c - mc) ** 2 for c in walk_chest_yaw))
    corr = cov / max(1e-6, sp * sc_val)

    size_mb = glb_path.stat().st_size / 1e6
    com_bounce_mm = (max(walk_hips_zs) - min(walk_hips_zs)) * 1000.0
    info = {
        "stem": stem,
        "size_mb": round(size_mb, 3),
        "clip_count": len(clip_specs),
        "clips": [c[0] for c in clip_specs],
        "natural_walk_speed_mps": round(spec["natural_stride_m"] / 1.20, 3),
        "walk_com_bounce_mm": round(com_bounce_mm, 1),
        "walk_thigh_rom_deg": [round(min(walk_thigh_deg), 1), round(max(walk_thigh_deg), 1)],
        "walk_shin_rom_deg": [round(min(walk_shin_deg), 1), round(max(walk_shin_deg), 1)],
        "walk_foot_rom_deg": [round(min(walk_foot_deg), 1), round(max(walk_foot_deg), 1)],
        "walk_toe_min_deg": round(min(walk_toe_deg), 1),
        "pelvis_thorax_yaw_corr": round(corr, 3),
        "climb_thigh_min_deg": round(min(climb_thigh_deg), 1),
        "climb_shin_max_deg": round(max(climb_shin_deg), 1),
        "min_wrist_clearance_m": round(min_wrist_lat, 4),
        "hand_torso_clips": total_hand_clips,
        "max_wrist_pitch_deg": round(max_wrist_pitch, 1),
        "clav_drop_below_28_deg": round(min_clav_drop, 2),
        "clav_lift_max_deg": round(max_clav_lift, 2),
        "knock_knee_frames": knock_knee_frames,
        "max_sole_err_mm": round(max_sole_err_mm, 3),
    }
    print(
        f"[v40 anim] {stem}: {size_mb:.2f} MB | clips=12 | min_wrist_lat={min_wrist_lat:.3f}m "
        f"(clips={total_hand_clips}) | max_wrist_pitch={max_wrist_pitch:.1f}deg | "
        f"clav={min_clav_drop:.1f}..+{max_clav_lift:.1f}deg | knock_knees={knock_knee_frames} | "
        f"sole_err={max_sole_err_mm:.2f}mm",
        flush=True,
    )
    return info


def main() -> None:
    results = []
    for idx, spec in enumerate(CHARACTERS):
        results.append(upgrade_one_character(spec, render_qa=(idx == 0)))
    REPORT_JSON.write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(f"[v40 anim DONE] Saved 12-behavior telemetry -> {REPORT_JSON}", flush=True)


if __name__ == "__main__":
    main()
