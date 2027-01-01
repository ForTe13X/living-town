//! Move onto the short end first. Both boots clear the extension
//! before it slides, then lower onto the raised quilt. The same
//! poses run in reverse when waking up.
use super::*;
use crate::{assembly_view::BedMotion, explorer_figure::footing};
use std::f32::consts::FRAC_PI_2;

/// Extremal back-of-head vertices in CC0Human72 LOD0, relative to the
/// Head joint. All eight are rigidly bound. Exclude compressible hair.
pub(crate) const OCCIPUT: [Vec3; 8] = [
    Vec3::new(0., 0.07215, -0.0924),
    Vec3::new(-0.01501, 0.09168, -0.08468),
    Vec3::new(0., 0.05471, -0.09182),
    Vec3::new(-0.01207, 0.05455, -0.08997),
    Vec3::new(-0.0237, 0.05329, -0.08734),
    Vec3::new(0.01501, 0.09168, -0.08468),
    Vec3::new(0.01207, 0.05455, -0.08997),
    Vec3::new(0.0237, 0.05329, -0.08734),
];

/// Solve the supporting angle for the fully reclined spine. Project each
/// contact onto the measured incline. Include the current breath so the
/// shoulders can move without lifting the head off the cushion.
fn supported_pitch(
    mut rest: PlayerCc0Pose,
    pillow: Vec3,
    slope: f32,
    height: f32,
    depth: f32,
) -> f32 {
    rest.hips_delta_rot = Quat::from_rotation_x(-FRAC_PI_2);
    rest.torso_pitch = 0.12;
    // Near horizontal the rise per radian is the weighted spine length
    // plus the neck and the part of the skull beyond the head joint.
    for _ in 0..3 {
        let (head, axes) = head_frame(&rest);
        let gap = OCCIPUT
            .into_iter()
            .map(|v| {
                let p = (head + axes * v) * height;
                p.y - (pillow.y + slope * (depth + p.z - pillow.z))
            })
            .fold(f32::INFINITY, f32::min);
        rest.torso_pitch = (rest.torso_pitch + (0.0015 - gap) / (0.52 * height)).clamp(0., 0.28);
    }
    rest.torso_pitch
}

pub(in crate::explorer_figure) fn recline(pose: &mut PlayerCc0Pose, bed: BedMotion, height: f32) {
    let weight = bed.transfer();
    let transfer = weight.entry;
    let phase = weight.phase;
    let stage = |a: f32, b: f32| ease((phase - a) / (b - a));
    let sit = weight.sit;
    let lean = weight.lean;
    let settle = stage(0.87, 1.);
    let tilt = FRAC_PI_2 * lean;
    let c = bed.contact;
    let front = Quat::from_rotation_y(c.yaw) * Vec3::Z;
    // Match the pillow along the spine and keep enough knee bend on
    // taller residents that the feet still fit the supported surface.
    let (pillow, slope) = bed.pillow();
    let depth = pillow.z + (HEAD.y - SPINE[0].y + 0.055) * height;
    let target = c.horizontal() + front * (depth - c.horizontal().dot(front));
    let surface = c.offset.y / height;
    let standing = bed.standing_height() / height;
    let pelvis = (SPINE[0].y + standing) * (1. - sit) + (surface + 0.113) * sit;
    let rot = Quat::from_rotation_x(-tilt);
    let mut walking = None;
    let mut twist = 0.;
    let mut dip = 0.;
    if let Some(route) = transfer {
        let yaw = c.yaw + route.turn;
        let u = phase / BedMotion::SIT_START;
        if u < 1. {
            let steps = entry::step_via(
                pose,
                yaw,
                route.via / height,
                route.stand / height,
                route.boundary / height,
                u,
            );
            pose.root_offset *= height;
            walking = Some(steps);
        } else {
            let swing = entry::pivot((phase - 0.536) / 0.303);
            pose.root_yaw = yaw - route.turn * swing;
            pose.root_offset = route.stand.lerp(route.seat, sit).lerp(target, swing);
        }
    } else if let Some(u) = weight.turn.filter(|&u| u < 1.) {
        let arc = lerp_angle(pose.root_yaw, c.yaw, 1.) - pose.root_yaw;
        dip = (u * std::f32::consts::PI).sin().powi(2);
        twist = arc * dip;
        walking = Some(entry::step_to(pose, c.yaw, Vec3::ZERO, u));
    } else {
        pose.root_offset = c.horizontal().lerp(target, stage(0.45, 0.72)) * sit;
        pose.root_yaw = if weight.turn.is_some() {
            c.yaw
        } else {
            lerp_angle(pose.root_yaw, c.yaw, stage(0., 0.18))
        };
        if weight.turn.is_some() && phase < 0.055 {
            // Keep the same heel pair through the start of the squat.
            walking = Some([Quat::from_rotation_y(-c.yaw) * (-pose.root_offset / height); 2]);
        }
    }
    pose.hips_delta_pos = Vec3::Y * (pelvis - SPINE[0].y - 0.030 * dip);
    pose.hips_delta_rot = rot;
    pose.lock_feet = false;
    if let Some(boots) = walking {
        support(pose, boots);
    }
    pose.torso_yaw = -0.052 * twist;
    pose.torso_roll = 0.;
    pose.chest_breath *= 0.24;
    pose.head_pitch = 0.19 * sit - 0.08 * settle;
    pose.head_yaw = 0.10 * settle + 0.16 * twist;
    pose.head_roll = 0.;
    pose.torso_pitch =
        0.24 * sit * (1. - lean) + lean * supported_pitch(*pose, pillow, slope, height, depth);
    pose.is_seated = lean < 0.5 && sit > 0.5;
    pose.is_supine = lean >= 0.5;
    pose.sim_posture = if pose.is_supine {
        ActorPosture::SupineBed
    } else if pose.is_seated {
        ActorPosture::SitTable
    } else {
        ActorPosture::IdleRelaxed
    };
    let origin = pose.root_offset.dot(front) / height;
    // Preserve the actual hip joint offset as the pelvis rolls back.
    let displacement = hip_shift(pose);
    let rest_z = target.dot(front) / height;
    let end = (bed.ankle_limit() / height - rest_z).min(0.791);
    let shoe = footing::sole(
        Vec3::new(0., 0., 0.009_662),
        Quat::from_rotation_x(-1.47),
        false,
        1.,
    );
    let heel = shoe
        .into_iter()
        .map(|p| {
            let top = bed.quilt_height((rest_z + end + p.z) * height);
            (top + 0.001) / height - p.y
        })
        .fold(0f32, f32::max);
    let guard = bed.foot_bar() / height;
    let rise = bed.to_rise() / height;
    let (chest, axes) = chest(pose);
    let brace = if transfer.is_some() {
        stage(0.158, 0.413)
    } else {
        stage(0., 0.173)
    };
    for i in 0..2 {
        let sign = if i == 0 { 1. } else { -1. };
        if !pose.lock_feet {
            // The inside leg clears the edge first. Mirror the delay on
            // the opposite side, using the same poses in reverse to rise.
            let turn = transfer.map_or(0., |route| route.turn);
            let later = if turn == 0. { i == 1 } else { sign * turn > 0. };
            let lag = |d| if later { d } else { 0. };
            let (lift, extend, start, peak, land) = if transfer.is_some() {
                let d = lag(0.064);
                (
                    stage(0.328 + d, 0.565 + d),
                    stage(0.536 + d, 0.839 + d),
                    BedMotion::LEGROOM / height,
                    surface + 0.112 + guard,
                    stage(0.79, 0.971),
                )
            } else if standing > 0. {
                let d = lag(0.078);
                (
                    stage(0.18 + d, 0.51 + d),
                    stage(0.24 + d, 0.65 + d),
                    0.45,
                    surface + 0.104,
                    settle,
                )
            } else {
                // Follow most of the moving panel's lift. Keep a small
                // margin until both heels settle on the finished quilt.
                let d = lag(0.115);
                (
                    stage(0.055 + d, 0.54 + d),
                    stage(0.254 + d, 0.652 + d),
                    0.466,
                    heel + 0.019 - 0.84 * rise,
                    settle,
                )
            };
            // Leave some knee flex while the panel is below the
            // mattress. Straightening fully here would lock the knee
            // and pull the bracing hand back when the surface rises.
            let end = if weight.turn.is_some() {
                end - 0.023 * (1. - stage(0.67, 0.88))
            } else {
                end
            };
            let leg = start + (end - start) * extend;
            let ankle_z = if transfer.is_some() {
                origin + leg * sit
            } else if weight.turn.is_some() {
                (origin + leg) * sit * ease(lift / 0.22)
            } else {
                (origin + leg) * sit
            };
            let lift = if weight.turn.is_some() {
                // Pick up the trailing knee before sliding that foot,
                // so a shorter actor can still reach the seating edge.
                let u = stage(0.055 + lag(0.045), 0.54 + lag(0.115));
                u + 0.52 * u * (1. - u)
            } else {
                lift
            };
            let mut floor_lift =
                standing * (1. - lift) + (peak - 0.071_267) * lift + (heel - peak) * land;
            // During a pivot on the quilt one shoe can cross embroidery,
            // a fastening or the folded edge. Plant each shoe independently
            // until the normal swing has lifted it clear.
            if standing > 0. && lift < 0.25 {
                let yaw = Quat::from_rotation_y(pose.root_yaw);
                let top = footing::planted_sole(yaw, i == 1, ankle_z - origin, height)
                    .into_iter()
                    .filter_map(|v| bed.mesh_top(pose.root_offset + v))
                    .fold(0., f32::max);
                floor_lift = floor_lift.max(top / height);
            }
            let mut leg =
                footing::plant(displacement + Vec3::new(0., -floor_lift, origin - ankle_z));
            leg[0] -= tilt;
            pose.legs[i] = leg;
            pose.world_ankle_dorsi[i] = 1.47 * extend - tilt;
        }
        pose.upper_arm_dir[i] = Vec3::new(
            sign * (0.11 + 0.16 * sit),
            -0.93,
            0.15 + 0.38 * sit * (1. - lean),
        )
        .normalize();
        pose.forearm_dir[i] = Vec3::new(
            -sign * (0.14 + 0.60 * lean),
            -0.82 + 0.53 * sit,
            0.22 + 0.62 * sit - 0.46 * lean,
        )
        .normalize();
        pose.clavicle_lift[i] = 0.;
        pose.wrist_flex[i] = -0.078 * sit;
        pose.wrist_roll[i] = sign * (0.15 + 0.41 * sit);
        pose.finger_curl[i] = 0.22 + 0.13 * sit;
        pose.thumb_grip[i] = 0.21;
        if let Some(u) = weight.turn {
            // Start with the walking rig's relaxed hands and carry them
            // clear of the belt until the knees take their weight.
            let a = footing::SwingCycle::default().free_arm(i == 1, 0.245);
            let rest = 1. - ease((u - 0.70) * 0.8 + phase / 0.20);
            pose.upper_arm_dir[i] = pose.upper_arm_dir[i]
                .lerp(a.upper, rest)
                .normalize_or(a.upper);
            pose.forearm_dir[i] = pose.forearm_dir[i]
                .lerp(a.lower, rest)
                .normalize_or(a.lower);
            pose.wrist_roll[i] += rest * (a.roll - pose.wrist_roll[i]);
            pose.wrist_flex[i] += rest * (a.wrist - pose.wrist_flex[i]);
            pose.finger_curl[i] += rest * (a.curl - pose.finger_curl[i]);
        }
        if brace > 0. && lean < 1. {
            // Guide the fingers outside the rising knee. Carry them back
            // over the thigh to the resting forearm as the chest reclines.
            let right = i == 1;
            let knee = footing::knee(pose.hips_delta_pos, rot, pose.legs[i][0] + tilt, 0., sign);
            let hand = knee + Vec3::new(sign * 0.105, 0.11, 0.09);
            let span = axes.inverse() * (hand - chest) - shoulder(sign);
            let upper = pose.upper_arm_dir[i];
            let (_, _, basis) = skin::aim_arm(right, 0., upper, pose.forearm_dir[i]);
            let lower = elbow_to_pad(pose, right);
            let rest = upper * UPPER + basis * lower;
            let arc =
                axes.inverse() * Vec3::new(sign * 0.10, 0.19, -0.10) * (4. * lean * (1. - lean));
            let pole = Vec3::new(sign * 0.8, -0.82, -0.54);
            // The hand braces near the knee. Ease into the last few
            // centimetres of reach to avoid snapping the elbow straight.
            let target = span.lerp(rest, lean) + arc;
            let limit = UPPER + lower.length() - 0.009;
            let margin = 0.028;
            let edge = (limit + margin - target.length()).clamp(0., 2. * margin);
            let reach = limit - edge * edge / (4. * margin);
            let (up, down) = solve_toward(target.clamp_length_max(reach), lower, right, pole);
            let pressure = brace * (1. - ease((lean - 0.61) / 0.39));
            pose.upper_arm_dir[i] = upper.lerp(up, pressure).normalize_or(up);
            pose.forearm_dir[i] = pose.forearm_dir[i].lerp(down, pressure).normalize_or(down);
        }
    }
}

/// One free cell permits a seated rest. Draw the heels forward one at a
/// time and keep the hips back so the toes never enter the next cell.
/// Fold the arms across the shins only after both shoes are planted.
pub(in crate::explorer_figure) fn compact(pose: &mut PlayerCc0Pose, phase: f32, height: f32) {
    let stage = |a: f32, b: f32| ease((phase - a) / (b - a));
    let sit = stage(0., 0.82);
    let tuck = stage(0.60, 1.);
    let tilt = 0.30 * sit;
    let rot = Quat::from_rotation_x(-tilt);
    let back = 0.19 * sit;
    pose.root_offset = Quat::from_rotation_y(pose.root_yaw) * Vec3::NEG_Z * (back * height);
    pose.hips_delta_pos = Vec3::Y * ((0.133 - SPINE[0].y) * sit);
    pose.hips_delta_rot = rot;
    pose.torso_pitch = 0.53 * sit + 0.12 * tuck;
    pose.head_pitch = 0.17 * sit + 0.35 * tuck;
    pose.head_roll = 0.065 * tuck;
    pose.chest_breath *= 1. - 0.75 * sit;
    pose.is_seated = sit > 0.5;
    pose.sim_posture = if pose.is_seated {
        ActorPosture::SitTable
    } else {
        ActorPosture::IdleRelaxed
    };
    let displacement = hip_shift(pose);
    let (base, axes) = chest(pose);
    for (i, delay) in [0.07, 0.39].into_iter().enumerate() {
        let sign = if i == 0 { 1. } else { -1. };
        let step = stage(delay, delay + 0.30);
        let lift = 0.034 * 4. * step * (1. - step);
        let mut leg = footing::plant(displacement + Vec3::new(0., -lift, -back - 0.115 * step));
        leg[0] -= tilt;
        pose.legs[i] = leg;
        pose.world_ankle_dorsi[i] = -tilt;
        pose.upper_arm_dir[i] =
            Vec3::new(sign * (0.11 + 0.24 * sit), -0.96, 0.15 + 0.37 * sit).normalize();
        pose.forearm_dir[i] =
            Vec3::new(-sign * 0.14, -0.83 + 0.61 * sit, 0.22 + 0.66 * sit).normalize();
        pose.wrist_flex[i] = -0.12 * tuck;
        pose.wrist_roll[i] = sign * (0.18 + 0.50 * tuck);
        pose.finger_curl[i] = 0.24 + 0.22 * tuck;
        pose.thumb_grip[i] = 0.21;
        if tuck > 0. {
            let thigh = if i == 0 { Bone::LThigh } else { Bone::RThigh };
            let knee = SPINE[0]
                + displacement
                + Vec3::new(0., 0.898_310 - SPINE[0].y, -0.008_626)
                + rot * delta(thigh, pose) * Vec3::new(0., -0.409_535, 0.033_426);
            let palm = knee + Vec3::new(-sign * 0.078, 0.082 + sign * 0.026, 0.082);
            let span = axes.inverse() * (palm - base) - shoulder(sign);
            aim_pad(pose, i, span, tuck);
        }
    }
}

fn hip_shift(pose: &PlayerCc0Pose) -> Vec3 {
    let pivot = Vec3::new(0., 0.898_310 - SPINE[0].y, -0.008_626);
    pose.hips_delta_pos + pose.hips_delta_rot * pivot - pivot
}
