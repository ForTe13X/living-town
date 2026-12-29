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
    let stage = |a: f32, b: f32| ease((bed.phase - a) / (b - a));
    let transfer = bed.entry();
    let sit = if transfer.is_some() {
        stage(0.18, 0.40)
    } else {
        stage(0., 0.32)
    };
    let lean = if transfer.is_some() {
        stage(0.57, 0.88)
    } else {
        stage(0.32, 0.86)
    };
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
    if let Some((edge, turn, boundary)) = transfer {
        // Sit at the open edge, raise the shoes clear of the frame and
        // only then pivot onto the surveyed sleeping line.
        let swing = stage(0.48, 0.69);
        let outward = Quat::from_rotation_y(c.yaw + turn) * Vec3::Z;
        let stand = edge + outward * 0.461;
        let align = stage(0., 0.18);
        pose.root_yaw = lerp_angle(pose.root_yaw, c.yaw + turn, stage(0., 0.16)) - turn * swing;
        let mut approach = stand * align;
        if align < 1. {
            // Walking clearance is circular. A turning shoe can extend
            // past that circle. Stay outside the furniture until the
            // toes face away, then close up to the sitting edge.
            let q = Quat::from_rotation_y(pose.root_yaw);
            let reach = [false, true]
                .into_iter()
                .flat_map(|right| footing::planted_sole(q, right, 0., height))
                .map(|p| -p.dot(outward))
                .fold(0., f32::max);
            let limit = boundary + reach + 0.004;
            approach +=
                outward * (limit - approach.dot(outward)).max(0.) * (1. - stage(0.12, 0.18));
        }
        pose.root_offset = approach.lerp(edge, sit).lerp(target, swing);
    } else {
        pose.root_offset = c.horizontal().lerp(target, stage(0.45, 0.72)) * sit;
        pose.root_yaw = lerp_angle(pose.root_yaw, c.yaw, stage(0., 0.18));
    }
    pose.hips_delta_pos = Vec3::Y * (pelvis - SPINE[0].y);
    pose.hips_delta_rot = rot;
    pose.torso_yaw = 0.;
    pose.torso_roll = 0.;
    pose.chest_breath *= 0.24;
    pose.head_pitch = 0.19 * sit - 0.08 * settle;
    pose.head_yaw = 0.10 * settle;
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
    for i in 0..2 {
        let (sign, delay) = if i == 0 { (1., 0.) } else { (-1., 0.026) };
        let lift = if transfer.is_some() {
            stage(0.29 + delay, 0.51 + delay)
        } else {
            stage(0.18 + delay, 0.49 + delay)
        };
        let extend = if transfer.is_some() {
            stage(0.49 + delay, 0.75 + delay)
        } else {
            stage(0.24 + delay, 0.62 + delay)
        };
        let start = if transfer.is_some() {
            0.461 / height
        } else {
            0.450
        };
        let leg = start + (end - start) * extend;
        let ankle_z = if transfer.is_some() {
            origin + leg * sit
        } else {
            (origin + leg) * sit
        };
        let clearance = if transfer.is_some() { 0.35 } else { 0.191 };
        let mut floor_lift = standing * (1. - lift)
            + (surface + clearance - 0.071_267) * lift
            + (heel - surface - clearance) * settle;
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
        let mut leg = footing::plant(displacement + Vec3::new(0., -floor_lift, origin - ankle_z));
        leg[0] -= tilt;
        pose.legs[i] = leg;
        pose.world_ankle_dorsi[i] = 1.47 * extend - tilt;
        // Move the hands forward past the raised knees, then let the
        // forearms turn inwards and rest across the abdomen.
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
