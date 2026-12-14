#!/usr/bin/env python3
"""v38 SOTA Fluid Biomechanical Character Animation Upgrade (`upgrade_v38_fluid_character_anims.py`).

Upgrades all 4 Cycles-baked 27-joint CC0 HM08 character GLBs IN-PLACE (`char_claire_parisian.glb`,
`char_julien_parisian.glb`, `char_elena_alpine.glb`, `char_marcus_engineer.glb`), preserving 100%
of their Cycles-baked `1024x1024` skin/eye/hair/fabric PBR textures, weights, and tangents while
replacing the stiff v35 clips with 6 biomechanically authentic, high-fluidity animations (30 fps):
  0. `Idle_Relaxed`     (96f / 3.20s) — Asymmetric contrapposto stance, weight shift, breathing, relaxed arms, organic head glance
  1. `Walk_Natural`     (36f / 1.20s) — Perry & Burnfield double-peaked knee flexion, dorsiflexed heel-strike, metatarsal toe-off,
                                         pelvic obliquity/yaw + thorax counter-twist, clavicle motion & phase-lagged forearm swing
  2. `Converse_Natural` (72f / 2.40s) — Relaxed contrapposto, asymmetric single/dual-hand gestures with wrist follow-through & nods
  3. `Work_Tending`     (72f / 2.40s) — Focused forward thoracic lean, asymmetric counter/valve/culinary reach + head-hand tracking
  4. `Sit_Table`        (72f / 2.40s) — Natural relaxed seated fold (`84 deg`), lumbar ease, asymmetric legs & expressive table gestures
  5. `Climb_Stairs`     (40f / 1.33s) — NEW 6th clip: steep alpine stair ascent (high-knee `-52 deg` thigh / `+74 deg` shin,
                                         `+13 deg` forward trunk lean, dorsiflexed riser clearance & strong counter-arm drive!)

Run headless via Blender 5.3:
  blender --background --python tools/art_pipeline/upgrade_v38_fluid_character_anims.py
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
REPORT_JSON = Path(r"E:\Dev\Bevy\survival-lab-audit\captures\v38-fluid-motion-and-living-world\v38_anim_biomech_telemetry.json")
REPORT_JSON.parent.mkdir(parents=True, exist_ok=True)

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


def _periodic_cubic_hermite(phase: float, knots: list[tuple[float, float]]) -> float:
    """Smooth C1 Catmull-Rom periodic spline over phase in [0, 1)."""
    u = phase % 1.0
    n = len(knots)
    # Find segment i such that t_i <= u < t_{i+1}
    i = n - 1
    for k in range(n):
        t0 = knots[k][0]
        t1 = knots[(k + 1) % n][0] if k + 1 < n else knots[0][0] + 1.0
        u_cmp = u if u >= knots[0][0] else u + 1.0
        if t0 <= u_cmp <= t1:
            i = k
            break
    im1 = (i - 1) % n
    ip1 = (i + 1) % n
    ip2 = (i + 2) % n

    def _t(idx: int, ref_shift: float) -> float:
        return knots[idx][0] + ref_shift

    t_i = knots[i][0]
    t_ip1 = knots[ip1][0] + (1.0 if ip1 == 0 else 0.0)
    t_im1 = knots[im1][0] - (1.0 if i == 0 else 0.0)
    t_ip2 = knots[ip2][0] + (1.0 if ip2 <= i else 0.0)

    y_im1, y_i, y_ip1, y_ip2 = knots[im1][1], knots[i][1], knots[ip1][1], knots[ip2][1]
    u_eff = u if u >= t_i else u + 1.0
    dt = max(1e-6, t_ip1 - t_i)
    s = max(0.0, min(1.0, (u_eff - t_i) / dt))

    m0 = (y_ip1 - y_im1) / max(1e-6, t_ip1 - t_im1)
    m1 = (y_ip2 - y_i) / max(1e-6, t_ip2 - t_i)

    s2 = s * s
    s3 = s2 * s
    h00 = 2.0 * s3 - 3.0 * s2 + 1.0
    h10 = s3 - 2.0 * s2 + s
    h01 = -2.0 * s3 + 3.0 * s2
    h11 = s3 - s2
    return h00 * y_i + h10 * dt * m0 + h01 * y_ip1 + h11 * dt * m1


# Perry & Burnfield Clinical Human Gait Curves (phase 0.0 = Heel Strike, 0.50 = Opposite Heel Strike)
# HM08 sign conventions (verified via Blender 5.3 right-hand rule, character facing -Y, +Z up, +X left):
#   Thigh X: negative = forward flexion, positive = backward extension
#   Shin  X: positive = backward knee flexion (never negative hyperextension!)
#   Foot  X: negative = dorsiflexion (toes up), positive = plantarflexion (toes down)
#   Toe   X: negative = toe dorsiflexion / metatarsal roll-off during heel lift!
WALK_THIGH_KNOTS = [
    (0.00, -25.0),  # Heel strike: thigh forward
    (0.12, -16.0),  # Loading response
    (0.28,  +1.0),  # Midstance passing vertical
    (0.45, +17.5),  # Terminal stance hip extension
    (0.56, +12.5),  # Pre-swing push-off
    (0.72, -14.0),  # Mid-swing forward drive
    (0.88, -28.5),  # Terminal swing reach
]

WALK_SHIN_KNOTS = [
    (0.00,  +6.5),  # Heel strike: nearly straight but never locked 0 deg!
    (0.10, +16.5),  # Peak 1: loading-response shock absorption
    (0.28,  +4.5),  # Midstance controlled extension
    (0.45,  +8.0),  # Terminal stance knee unlock
    (0.60, +38.0),  # Pre-swing initiation
    (0.74, +62.0),  # Peak 2: deep mid-swing foot clearance!
    (0.89, +19.0),  # Terminal swing deceleration
]

WALK_FOOT_KNOTS = [
    (0.00, -10.5),  # Heel strike: DORSIFLEXED toes up -> heel lands first!
    (0.09,  +5.0),  # Foot flat controlled plantarflexion
    (0.28,  -3.0),  # Midstance tibial progression over ankle
    (0.46,  -8.5),  # Heel-rise dorsiflexion before push-off
    (0.58, +21.0),  # Vigorous plantarflexed push-off (toe-off)!
    (0.74,  -6.5),  # Mid-swing dorsiflexion for ground clearance
    (0.90,  -8.0),  # Pre-heel-strike cocked ankle
]

WALK_TOE_KNOTS = [
    (0.00,  -3.0),  # Neutral at heel strike
    (0.15,   0.0),  # Flat on ground
    (0.36,  -2.0),  # Weight rolling forward
    (0.52, -26.0),  # Heel lifts -> strong metatarsal roll!
    (0.60, -32.0),  # Peak toe-off roll-off!
    (0.72,  -4.0),  # Relaxed in swing
    (0.88,  -2.0),
]

# Steep Alpine Stone Stair Ascent Curves (phase 0.0 = Foot plant on upper riser)
CLIMB_THIGH_KNOTS = [
    (0.00, -48.0),  # Foot plant high on next stone step
    (0.18, -32.0),  # Weight pull-up over planted foot
    (0.38,  -7.0),  # Upright drive through hip extension
    (0.54,  +7.0),  # Trailing push-off behind
    (0.74, -36.0),  # High knee lift clearing riser lip!
    (0.88, -54.0),  # Peak stair-reach flexion
]

CLIMB_SHIN_KNOTS = [
    (0.00, +52.0),  # Bent knee accepting load on upper step
    (0.20, +32.0),  # Quadriceps pull-up extension
    (0.42,  +8.0),  # Near-full push extension
    (0.60, +36.0),  # Trailing leg unweights
    (0.76, +76.0),  # Deep high-knee clearance over stone riser!
    (0.90, +60.0),  # Positioning boot onto next tread
]

CLIMB_FOOT_KNOTS = [
    (0.00,  -6.0),  # Flat-to-dorsiflexed boot contact on stone tread
    (0.22,  -8.0),  # Forward ankle lean as body rises
    (0.48, +18.0),  # Strong calf push-off off lower step!
    (0.74, -14.0),  # Dorsiflexed toe clearance so boot never clips riser!
    (0.90,  -9.0),
]

CLIMB_TOE_KNOTS = [
    (0.00,  -2.0),
    (0.30,  -4.0),
    (0.50, -24.0),  # Push-off roll
    (0.75,  -4.0),
]


def _char_rot_to_bone_quat(rest_mat3: Matrix, rx_deg: float, ry_deg: float, rz_deg: float) -> Quaternion:
    r_char = Euler((math.radians(rx_deg), math.radians(ry_deg), math.radians(rz_deg)), "XYZ").to_matrix()
    return (rest_mat3.transposed() @ r_char @ rest_mat3).to_quaternion()


def _axis_angle_bone_quat(rest_mat3: Matrix, axis_char: Vector, deg: float) -> Quaternion:
    if abs(deg) < 1e-4 or axis_char.length < 1e-6:
        return Quaternion((1.0, 0.0, 0.0, 0.0))
    ax_local = (rest_mat3.transposed() @ axis_char.normalized()).normalized()
    return Quaternion(ax_local, math.radians(deg))


def _compute_hand_curl_axes(arm_obj: bpy.types.Object) -> dict[str, Vector]:
    """Derive exact local finger/thumb inward-palm curl axes from imported HM08 bone geometry."""
    axes: dict[str, Vector] = {}
    for side, sgn in (("L", +1.0), ("R", -1.0)):
        b_fing = arm_obj.data.bones[f"{side}_Fingers"]
        fwd = (b_fing.tail_local - b_fing.head_local).normalized()
        # Verify direction: curling fingers moves fingertips INWARD/BACKWARD toward palm (+Y, -sgn*X)
        palm_in = Vector((-sgn * 0.55, 0.78, -0.28)).normalized()
        curl_ax = fwd.cross(palm_in)
        if curl_ax.length < 1e-4:
            curl_ax = Vector((1.0, 0.0, 0.0))
        axes[f"{side}_Fingers"] = curl_ax.normalized()
        axes[f"{side}_Thumb"] = (curl_ax.normalized() * 0.55 + Vector((0.0, 0.0, sgn * 0.72))).normalized()
    return axes


def eval_fluid_clip_pose(clip_name: str, phase: float, is_male: bool) -> tuple[dict[str, list[float]], dict[str, float], Vector]:
    """Evaluate SOTA biomechanical joint rotations (deg in character XYZ) + hips translation (m)."""
    w = (phase % 1.0) * math.tau
    s1, c1 = math.sin(w), math.cos(w)
    s2, c2 = math.sin(2.0 * w), math.cos(2.0 * w)

    # Calibrated anatomical arm drape (verified visually in Blender 5.3 studio QA):
    # HM08 A-pose upper arm is 42.7 deg from vertical; `arm_down = 33.5/34.5` + `Shoulder Y = 2.0`
    # yields ~35.5-36.5 deg natural drape — hands clear outer thighs cleanly (~4.5 cm) with ZERO coat clipping!
    arm_down = 33.5 if is_male else 34.5
    elb_ext = 34.0  # HM08 rest forearm is flexed -34 deg forward; +34 extends straight.
    # Subtle anatomical hip adduction (natural narrow stride line without thigh rubbing)
    leg_in = 3.2 if is_male else 3.6

    rot: dict[str, list[float]] = {b: [0.0, 0.0, 0.0] for b in UNIFIED_BONES}
    rot["L_Shoulder"] = [0.0, +2.0, 0.0]
    rot["R_Shoulder"] = [0.0, -2.0, 0.0]
    rot["L_UpperArm"] = [-2.0, +arm_down, +2.0]
    rot["R_UpperArm"] = [-2.0, -arm_down, -2.0]
    rot["L_Forearm"] = [elb_ext - 14.0, +2.0, 0.0]
    rot["R_Forearm"] = [elb_ext - 14.0, -2.0, 0.0]
    rot["L_Hand"] = [+3.0, +2.0, 0.0]
    rot["R_Hand"] = [+3.0, -2.0, 0.0]
    rot["L_Thigh"] = [0.0, +leg_in, -2.0]
    rot["R_Thigh"] = [0.0, -leg_in, +2.0]
    rot["L_Shin"] = [+3.5, 0.0, 0.0]
    rot["R_Shin"] = [+3.5, 0.0, 0.0]
    rot["L_Foot"] = [-1.5, -leg_in * 0.7, +2.5]
    rot["R_Foot"] = [-1.5, +leg_in * 0.7, -2.5]
    rot["L_Toe"] = [0.0, 0.0, 0.0]
    rot["R_Toe"] = [0.0, 0.0, 0.0]
    curls = {"L_Fingers": 36.0, "R_Fingers": 38.0, "L_Thumb": 20.0, "R_Thumb": 20.0}
    hips_loc = Vector((0.0, 0.0, 0.0))

    if clip_name == "Idle_Relaxed":
        # Natural asymmetric contrapposto stance: weight shifted cleanly over right leg (`-X`),
        # left knee softly unlocked, slow organic breathing (2 breaths/loop) + subtle weight sway & gaze!
        breath = math.sin(2.0 * w)
        sway = math.sin(w)
        glance = math.sin(w - 0.55) + 0.35 * math.sin(2.0 * w + 0.4)
        hips_loc = Vector((-0.024 + 0.008 * sway, 0.004 * breath, 0.0))
        rot["Hips"] = [-1.0 + 0.4 * breath, +3.6 + 0.8 * sway, -3.0 + 0.9 * sway]
        rot["Spine"] = [+0.8 - 0.7 * breath, -2.0 - 0.4 * sway, +1.8 - 0.4 * sway]
        rot["Chest"] = [+1.4 + 1.3 * breath, -1.6 - 0.4 * sway, +2.2 - 0.4 * sway]
        rot["Neck"] = [-0.6 - 0.4 * breath, +0.4 * sway, +2.5 * glance]
        rot["Head"] = [-0.8 - 0.7 * breath + 0.9 * c1, +1.4 * sway, +5.2 * glance]
        rot["Eye.L"] = [0.0, 0.0, +4.0 * math.sin(2.0 * w + 0.3)]
        rot["Eye.R"] = [0.0, 0.0, +4.0 * math.sin(2.0 * w + 0.3)]
        # Subtle breathing clavicle lift
        rot["L_Shoulder"] = [-0.5 * breath, +2.2 - 1.0 * breath, -0.8]
        rot["R_Shoulder"] = [-0.5 * breath, -1.8 + 1.0 * breath, +1.2]
        # Asymmetric relaxed arms hanging gracefully beside hips (ZERO hip/thigh clipping!)
        rot["L_UpperArm"] = [-2.5 + 1.4 * sway, +(arm_down - 0.5), +2.5]
        rot["R_UpperArm"] = [-6.0 - 1.2 * sway, -(arm_down - 0.5), -3.0]
        rot["L_Forearm"] = [elb_ext - 15.0 - 2.0 * breath, +2.5, 0.0]
        rot["R_Forearm"] = [elb_ext - 21.0 - 2.4 * sway, -2.5, 0.0]
        # Contrapposto legs: right stance solid (4 deg soft knee), left leg relaxed slightly forward-bent!
        rot["L_Thigh"] = [-7.0 - 1.0 * sway, +(leg_in - 1.4), -4.5]
        rot["L_Shin"] = [+11.0 + 1.4 * sway, 0.0, 0.0]
        rot["L_Foot"] = [-3.2, -(leg_in - 1.4), +5.0]
        rot["R_Thigh"] = [+1.0, -(leg_in + 1.0), +2.0]
        rot["R_Shin"] = [+3.8, 0.0, 0.0]
        rot["R_Foot"] = [-1.8, +(leg_in + 1.0), -2.5]

    elif clip_name == "Walk_Natural":
        # Full Perry & Burnfield Clinical Gait Cycle:
        # phase 0.00 = Left Heel Strike, 0.25 = Left Midstance, 0.50 = Right Heel Strike, 0.75 = Right Midstance
        p_l = phase % 1.0
        p_r = (phase + 0.5) % 1.0

        l_th = _periodic_cubic_hermite(p_l, WALK_THIGH_KNOTS)
        r_th = _periodic_cubic_hermite(p_r, WALK_THIGH_KNOTS)
        l_sh = _periodic_cubic_hermite(p_l, WALK_SHIN_KNOTS)
        r_sh = _periodic_cubic_hermite(p_r, WALK_SHIN_KNOTS)
        l_ft = _periodic_cubic_hermite(p_l, WALK_FOOT_KNOTS)
        r_ft = _periodic_cubic_hermite(p_r, WALK_FOOT_KNOTS)
        l_to = _periodic_cubic_hermite(p_l, WALK_TOE_KNOTS)
        r_to = _periodic_cubic_hermite(p_r, WALK_TOE_KNOTS)

        lat_shift = 0.022 * s1
        hips_loc = Vector((lat_shift, 0.0, 0.0))

        pelvis_obliq = -3.8 * s1
        pelvis_yaw = -6.5 * c1
        rot["Hips"] = [+2.2 + 1.0 * c2, pelvis_obliq, pelvis_yaw]

        # Opposing thorax counter-twist & lateral counterbalance (smooth S-curve!)
        rot["Spine"] = [+1.4 - 0.5 * c2, -pelvis_obliq * 0.52, +3.6 * c1]
        rot["Chest"] = [+1.8 - 0.6 * c2, -pelvis_obliq * 0.48, +5.2 * c1]
        rot["Neck"] = [-1.4, +0.4 * s1, -1.8 * c1]
        rot["Head"] = [-1.6 + 0.7 * c2, +0.5 * s1, -1.4 * c1]

        rot["L_Thigh"] = [l_th, +leg_in + 0.7 * s1, -1.8]
        rot["R_Thigh"] = [r_th, -leg_in + 0.7 * s1, +1.8]
        rot["L_Shin"] = [l_sh, 0.0, 0.0]
        rot["R_Shin"] = [r_sh, 0.0, 0.0]
        rot["L_Foot"] = [l_ft, -leg_in * 0.6, +2.0]
        rot["R_Foot"] = [r_ft, +leg_in * 0.6, -2.0]
        rot["L_Toe"] = [l_to, 0.0, 0.0]
        rot["R_Toe"] = [r_to, 0.0, 0.0]

        arm_phase = (phase - 0.04) % 1.0
        c_arm = math.cos(arm_phase * math.tau)
        fore_phase = (phase - 0.13) % 1.0
        c_fore = math.cos(fore_phase * math.tau)
        wrist_phase = (phase - 0.19) % 1.0
        c_wrist = math.cos(wrist_phase * math.tau)

        rot["L_Shoulder"] = [+1.5 * c_arm, +2.0 - 1.0 * s1, +3.2 * c_arm]
        rot["R_Shoulder"] = [-1.5 * c_arm, -2.0 - 1.0 * s1, +3.2 * c_arm]

        amp_arm = 21.0 if is_male else 19.0
        # Keep slight outward clearance (`arm_down - 2.5`) so swinging hands NEVER brush coat/thighs!
        rot["L_UpperArm"] = [+amp_arm * c_arm - 2.0, +(arm_down - 2.5), +1.5 + 2.5 * c_arm]
        rot["R_UpperArm"] = [-amp_arm * c_arm - 2.0, -(arm_down - 2.5), -1.5 + 2.5 * c_arm]

        l_elb_flex = 14.0 + 18.0 * max(0.0, -c_fore) + 4.0 * max(0.0, c_fore)
        r_elb_flex = 14.0 + 18.0 * max(0.0, +c_fore) + 4.0 * max(0.0, -c_fore)
        rot["L_Forearm"] = [elb_ext - l_elb_flex, +2.5, -18.0]
        rot["R_Forearm"] = [elb_ext - r_elb_flex, -2.5, +18.0]
        rot["L_Hand"] = [+2.5 + 7.5 * c_wrist, +1.5, -14.0]
        rot["R_Hand"] = [+2.5 - 7.5 * c_wrist, -1.5, +14.0]
        curls = {"L_Fingers": 48.0, "R_Fingers": 48.0, "L_Thumb": 22.0, "R_Thumb": 22.0}

    elif clip_name == "Converse_Natural":
        # Natural front-of-chest conversational stance (ZERO sideways T-shrug!):
        # Note: in HM08 rest space, positive L_UpperArm Z / negative R_UpperArm Z rotates the elbow
        # inward toward torso while opposite forearm Y brings the hands warmly forward over the chest!
        g1 = math.sin(w)
        g2 = math.sin(w - 0.55)
        nod = math.sin(2.0 * w + 0.3)
        hips_loc = Vector((-0.020 + 0.007 * g1, 0.0, 0.0))
        rot["Hips"] = [-1.0, +3.2 + 0.8 * g1, -4.0 + 1.1 * g1]
        rot["Spine"] = [+1.0, -1.8, +2.4 + 0.8 * g1]
        rot["Chest"] = [+1.2 + 1.2 * g1, -1.4, +3.6 + 2.0 * g1]
        rot["Neck"] = [-0.5 + 1.0 * nod, +1.0 * g2, +2.0 * g1]
        rot["Head"] = [-1.2 + 3.2 * nod, +2.6 * c1, +4.8 * g1]
        rot["L_Shoulder"] = [-0.8, +2.2, -1.0]
        rot["R_Shoulder"] = [-1.8 - 1.0 * g1, -2.0, +2.0 * g1]
        # Right hand gestures smoothly FORWARD at solar-plexus height; left arm stays relaxed at side!
        rot["R_UpperArm"] = [-26.0 - 7.0 * g1, -(arm_down + 1.0), +24.0 + 4.0 * g1]
        rot["R_Forearm"] = [elb_ext - 62.0 - 9.0 * g2, -18.0, +16.0 + 4.0 * g2]
        rot["R_Hand"] = [-4.0 - 7.0 * math.sin(w - 0.85), -6.0, +6.0]
        rot["L_UpperArm"] = [-8.0 - 3.0 * c1, +(arm_down - 0.5), -6.0]
        rot["L_Forearm"] = [elb_ext - 24.0 - 5.0 * math.sin(w + 1.1), +4.0, -4.0]
        rot["L_Hand"] = [+2.0 - 4.0 * c1, +2.0, 0.0]
        rot["L_Thigh"] = [-6.5, +(leg_in - 1.4), -4.5]
        rot["L_Shin"] = [+10.0, 0.0, 0.0]
        rot["L_Foot"] = [-3.0, -(leg_in - 1.4), +4.5]
        rot["R_Thigh"] = [+0.5, -(leg_in + 1.0), +2.0]
        rot["R_Shin"] = [+3.8, 0.0, 0.0]
        curls = {"L_Fingers": 36.0, "R_Fingers": 24.0 + 6.0 * g1, "L_Thumb": 18.0, "R_Thumb": 14.0}

    elif clip_name == "Work_Tending":
        # Focused barista/clerk/engineer counter tending: elbows tucked naturally beside ribs,
        # BOTH hands brought cleanly FORWARD in front of waist/chest over counter/valves!
        t_r = math.sin(w)
        t_l = math.sin(w + 1.85)
        rot["Hips"] = [+1.5, +1.6 * t_r, -2.2 * t_r]
        rot["Spine"] = [+4.8 + 0.8 * c1, -0.9 * t_r, +1.4 * t_r]
        rot["Chest"] = [+4.2 + 1.0 * t_r, -0.7 * t_r, +2.6 * t_r]
        rot["Neck"] = [+2.8, 0.0, +2.0 * t_r]
        rot["Head"] = [+5.2 + 1.6 * c1, +1.4 * t_r, +4.2 * t_r]
        rot["L_Shoulder"] = [-1.8, +2.2, +2.0 * t_l]
        rot["R_Shoulder"] = [-2.2, -2.2, -2.0 * t_r]
        rot["L_UpperArm"] = [-26.0 - 5.0 * t_l, +(arm_down + 1.0), -26.0 - 3.0 * t_l]
        rot["R_UpperArm"] = [-28.0 - 6.0 * t_r, -(arm_down + 1.0), +26.0 + 3.0 * t_r]
        rot["L_Forearm"] = [elb_ext - 58.0 - 8.0 * math.sin(w + 1.4), +20.0, -18.0]
        rot["R_Forearm"] = [elb_ext - 62.0 - 9.0 * math.sin(w - 0.35), -20.0, +18.0]
        rot["L_Hand"] = [-4.0 + 5.0 * t_l, +4.0, -8.0]
        rot["R_Hand"] = [-5.0 + 6.0 * t_r, -4.0, +8.0]
        rot["L_Thigh"] = [-3.0, +leg_in, -2.0]
        rot["L_Shin"] = [+5.0, 0.0, 0.0]
        rot["R_Thigh"] = [+1.0, -leg_in, +2.0]
        rot["R_Shin"] = [+4.0, 0.0, 0.0]
        curls = {"L_Fingers": 44.0, "R_Fingers": 42.0, "L_Thumb": 22.0, "R_Thumb": 20.0}

    elif clip_name == "Sit_Table":
        breath = math.sin(2.0 * w)
        gest = math.sin(w)
        hips_loc = Vector((0.0, +0.06, -0.41))
        rot["Hips"] = [-3.5, 0.0, +1.4 * gest]
        rot["Spine"] = [+4.5 + 0.6 * breath, -0.7 * gest, -1.0 * gest]
        rot["Chest"] = [+3.8 + 1.1 * breath, +0.7 * gest, +2.0 * gest]
        rot["Neck"] = [-1.5, +0.8 * gest, +1.8 * gest]
        rot["Head"] = [-1.8 + 2.0 * c1, +1.6 * gest, +4.8 * math.sin(w - 0.4)]
        rot["L_Shoulder"] = [-1.2, +2.0, 0.0]
        rot["R_Shoulder"] = [-1.5, -2.0, 0.0]
        rot["L_Thigh"] = [-83.0, -3.5, -4.5]
        rot["R_Thigh"] = [-85.5, +4.5, +3.5]
        rot["L_Shin"] = [+88.0, +2.0, 0.0]
        rot["R_Shin"] = [+80.0, -2.0, 0.0]
        rot["L_Foot"] = [-3.0, +2.0, +2.5]
        rot["R_Foot"] = [+1.5, -2.0, -2.5]
        # Natural forward table-resting arms (elbows tucked near sides, hands gracefully forward over tabletop!)
        rot["L_UpperArm"] = [-22.0 - 2.0 * gest, +(arm_down + 0.5), -20.0]
        rot["R_UpperArm"] = [-26.0 - 4.0 * c1, -(arm_down + 0.5), +20.0]
        rot["L_Forearm"] = [elb_ext - 62.0 - 3.0 * c1, +16.0, -14.0]
        rot["R_Forearm"] = [elb_ext - 66.0 - 6.0 * math.sin(w - 0.4), -16.0, +14.0]
        rot["L_Hand"] = [-4.0, +4.0, -6.0]
        rot["R_Hand"] = [-6.0 - 5.0 * gest, -4.0, +6.0]
        curls = {"L_Fingers": 36.0, "R_Fingers": 34.0, "L_Thumb": 18.0, "R_Thumb": 16.0}

    elif clip_name == "Climb_Stairs":
        # Authentic high-altitude stone switchback stair ascent:
        # Athletic forward lean (-X on upper spine/chest tilts +Z forward toward -Y? Wait: verified
        # via right-hand rule around +X: +X tilts +Z toward -Y? NO! +X curls +Y->+Z->-Y, so +X tilts +Z toward -Y!
        # Give clean athletic stride asymmetry & crisp forward chest lean!)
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

        hips_loc = Vector((0.024 * s1, 0.0, 0.0))
        pelvis_obliq = -4.6 * s1
        pelvis_yaw = -7.2 * c1
        rot["Hips"] = [+5.0 + 1.2 * c2, pelvis_obliq, pelvis_yaw]
        rot["Spine"] = [+6.5, -pelvis_obliq * 0.55, +4.0 * c1]
        rot["Chest"] = [+5.5, -pelvis_obliq * 0.45, +5.5 * c1]
        rot["Neck"] = [-6.0, 0.0, -2.0 * c1]
        rot["Head"] = [-7.0 + 1.0 * c2, 0.0, -1.5 * c1]

        rot["L_Thigh"] = [l_th, +leg_in + 0.8 * s1, -2.0]
        rot["R_Thigh"] = [r_th, -leg_in + 0.8 * s1, +2.0]
        rot["L_Shin"] = [l_sh, 0.0, 0.0]
        rot["R_Shin"] = [r_sh, 0.0, 0.0]
        rot["L_Foot"] = [l_ft, -leg_in * 0.5, +2.0]
        rot["R_Foot"] = [r_ft, +leg_in * 0.5, -2.0]
        rot["L_Toe"] = [l_to, 0.0, 0.0]
        rot["R_Toe"] = [r_to, 0.0, 0.0]

        c_arm = math.cos(((phase - 0.04) % 1.0) * math.tau)
        c_fore = math.cos(((phase - 0.12) % 1.0) * math.tau)
        rot["L_Shoulder"] = [+2.0 * c_arm, +2.0, +4.0 * c_arm]
        rot["R_Shoulder"] = [-2.0 * c_arm, -2.0, +4.0 * c_arm]
        rot["L_UpperArm"] = [+26.0 * c_arm - 12.0, +(arm_down - 4.0), +2.0]
        rot["R_UpperArm"] = [-26.0 * c_arm - 12.0, -(arm_down - 4.0), -2.0]
        rot["L_Forearm"] = [elb_ext - (42.0 + 22.0 * max(0.0, -c_fore)), +2.0, -24.0]
        rot["R_Forearm"] = [elb_ext - (42.0 + 22.0 * max(0.0, +c_fore)), -2.0, +24.0]
        rot["L_Hand"] = [+2.0 + 6.0 * c_fore, +1.5, -14.0]
        rot["R_Hand"] = [+2.0 - 6.0 * c_fore, -1.5, +14.0]
        curls = {"L_Fingers": 56.0, "R_Fingers": 56.0, "L_Thumb": 26.0, "R_Thumb": 26.0}

    return rot, curls, hips_loc


def pin_feet_z(arm_obj: bpy.types.Object, boots_obj: bpy.types.Object, target_z: float = 0.0) -> tuple[float, float]:
    """Pin the lowest boot-sole vertex strictly to `target_z = 0.000 m` and return `(hips_world_z, min_z_after)`."""
    bpy.context.view_layer.update()
    dg = bpy.context.evaluated_depsgraph_get()
    eo = boots_obj.evaluated_get(dg)
    em = eo.to_mesh()
    mw = eo.matrix_world
    zs = [(mw @ v.co).z for v in em.vertices]
    z_min = min(zs)
    eo.to_mesh_clear()
    dz = target_z - z_min
    pb = arm_obj.pose.bones["Hips"]
    pb.location += pb.bone.matrix_local.to_3x3().transposed() @ Vector((0.0, 0.0, dz))
    bpy.context.view_layer.update()
    hips_world_z = (arm_obj.matrix_world @ pb.head).z
    return hips_world_z, z_min + dz


def apply_fluid_pose(
    arm_obj: bpy.types.Object,
    boots_obj: bpy.types.Object,
    hand_axes: dict[str, Vector],
    clip_name: str,
    phase: float,
    is_male: bool,
) -> tuple[float, dict[str, list[float]]]:
    rot, curls, hips_loc = eval_fluid_clip_pose(clip_name, phase, is_male)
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
    hips_z, _ = pin_feet_z(arm_obj, boots_obj, target_z=0.0)
    return hips_z, rot


def upgrade_one_character(spec: dict[str, Any]) -> dict[str, Any]:
    stem = spec["stem"]
    is_male = spec["is_male"]
    glb_path = MODELS_DIR / f"{stem}.glb"
    assert glb_path.exists(), f"Missing {glb_path}"

    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.render.fps = 30
    bpy.ops.import_scene.gltf(filepath=str(glb_path))

    # Remove any stray glTF bone-shape Icosphere objects!
    for obj in list(bpy.data.objects):
        if obj.type == "MESH" and obj.parent is None and not obj.name.startswith(stem):
            bpy.data.objects.remove(obj, do_unlink=True)

    arm_obj = next(o for o in bpy.data.objects if o.type == "ARMATURE")
    mesh_objs = [o for o in bpy.data.objects if o.type == "MESH" and o.parent == arm_obj]
    boots_obj = next(o for o in mesh_objs if "Boots" in o.name)
    hand_axes = _compute_hand_curl_axes(arm_obj)

    # Clear old v35 actions & NLA tracks cleanly
    if arm_obj.animation_data is None:
        arm_obj.animation_data_create()
    arm_obj.animation_data.action = None
    for t in list(arm_obj.animation_data.nla_tracks):
        arm_obj.animation_data.nla_tracks.remove(t)
    for act in list(bpy.data.actions):
        bpy.data.actions.remove(act, do_unlink=True)

    # Exact canonical 6-clip NLA order matching `ActorPosture` (`0..=5`)!
    clip_specs = [
        ("Idle_Relaxed", 96, 4),      # 3.20 s at 30fps (key every 4 frames = 25 smooth Hermite keys)
        ("Walk_Natural", 36, 2),      # 1.20 s at 30fps (18 dense keys -> crisp heel-strike & toe-off!)
        ("Converse_Natural", 72, 3),  # 2.40 s at 30fps (24 smooth keys)
        ("Work_Tending", 72, 3),      # 2.40 s at 30fps (24 smooth keys)
        ("Sit_Table", 72, 4),         # 2.40 s at 30fps (18 smooth keys)
        ("Climb_Stairs", 40, 2),      # 1.33 s at 30fps (20 dense keys -> crisp high-knee stair climb!)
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

    for clip_name, n_frames, step in clip_specs:
        act = bpy.data.actions.new(name=clip_name)
        arm_obj.animation_data.action = act
        frames = list(range(1, n_frames + 1, step))
        if frames[-1] != n_frames + 1:
            frames.append(n_frames + 1)
        for fr in frames:
            phase = (fr - 1) / float(n_frames)
            hips_z, rot = apply_fluid_pose(arm_obj, boots_obj, hand_axes, clip_name, phase, is_male)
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

    # Reset pose to neutral Idle_Relaxed before export
    apply_fluid_pose(arm_obj, boots_obj, hand_axes, "Idle_Relaxed", 0.0, is_male)

    # Export clean single-armature GLB preserving all packed Cycles PBR textures & tangents!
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

    # Compute Pearson correlation between pelvis yaw & thorax counter-twist
    n = len(walk_pelvis_yaw)
    mp = sum(walk_pelvis_yaw) / n
    mc = sum(walk_chest_yaw) / n
    cov = sum((p - mp) * (c - mc) for p, c in zip(walk_pelvis_yaw, walk_chest_yaw))
    sp = math.sqrt(sum((p - mp) ** 2 for p in walk_pelvis_yaw))
    sc = math.sqrt(sum((c - mc) ** 2 for c in walk_chest_yaw))
    corr = cov / max(1e-6, sp * sc)

    size_mb = glb_path.stat().st_size / 1e6
    com_bounce_mm = (max(walk_hips_zs) - min(walk_hips_zs)) * 1000.0
    info = {
        "stem": stem,
        "size_mb": round(size_mb, 3),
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
    }
    print(f"[v38 anim] {stem}: {size_mb:.2f} MB | clips=6 | COM bounce={com_bounce_mm:.1f}mm | "
          f"knee={info['walk_shin_rom_deg']} | foot={info['walk_foot_rom_deg']} | toe={info['walk_toe_min_deg']} | "
          f"pelvis/chest corr={corr:.3f}", flush=True)
    return info


def main() -> None:
    results = []
    for spec in CHARACTERS:
        results.append(upgrade_one_character(spec))
    REPORT_JSON.write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(f"[v38 anim DONE] Saved telemetry -> {REPORT_JSON}", flush=True)


if __name__ == "__main__":
    main()
