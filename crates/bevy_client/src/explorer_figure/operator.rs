//! Solve fitted actions in the same skeleton used for ordinary walking.
//! A station provides a path from the current cell, a stance and both
//! hand targets. These remain local across changes of render origin.
mod dining;
mod entry;
mod recline;
mod shelf;
use super::{PlayerCc0Pose, lerp_angle, skin};
use crate::{
    assembly_view::{StationPose, StationTask},
    character_cast::Cc0BoneRole as Bone,
};
use bevy::prelude::*;
pub(crate) use dining::bite_offset;
pub(super) use dining::dine;
pub(crate) use recline::OCCIPUT;
pub(super) use recline::{compact, recline};
use sandbox_world::site_cast_sim::ActorPosture;
pub(super) use shelf::reach_unit;

// CC0Human72 bind positions in character space, from Hips to Chest.
const SPINE: [Vec3; 5] = [
    Vec3::new(0., 0.906682, 0.),
    Vec3::new(0., 0.989091, -0.039836),
    Vec3::new(0., 1.057518, -0.023787),
    Vec3::new(0., 1.135248, -0.021868),
    Vec3::new(0., 1.283957, -0.032841),
];
const UPPER: f32 = 0.249699;
const FORE: f32 = 0.242468;

fn delta(bone: Bone, pose: &PlayerCc0Pose) -> Quat {
    skin::evaluate_player_cc0_bone_char_rot(bone, pose, 0.).1
}

fn chest(pose: &PlayerCc0Pose) -> (Vec3, Quat) {
    let mut position = SPINE[0] + pose.hips_delta_pos;
    let mut axes = pose.hips_delta_rot;
    for (i, role) in [
        Bone::Spine,
        Bone::Spine1,
        Bone::ChestOrSpine2,
        Bone::ChestOrSpine2,
    ]
    .into_iter()
    .enumerate()
    {
        position += axes * (SPINE[i + 1] - SPINE[i]);
        axes = (axes * delta(role, pose)).normalize();
    }
    (position, axes)
}

const HEAD: Vec3 = Vec3::new(0., 1.570494, 0.03042);

fn head_frame(pose: &PlayerCc0Pose) -> (Vec3, Quat) {
    let (base, axes) = chest(pose);
    let neck = Vec3::new(0., 1.464328, -0.008385);
    let neck_axes = axes * delta(Bone::Neck, pose);
    (
        base + axes * (neck - SPINE[4]) + neck_axes * (HEAD - neck),
        neck_axes * delta(Bone::Head, pose),
    )
}

fn head_point(pose: &PlayerCc0Pose, point: Vec3) -> Vec3 {
    let (origin, axes) = head_frame(pose);
    origin + axes * point
}

/// A point just above the hair in the reference head frame. Follow the
/// posed neck through sitting, bending to a counter and lying down.
pub(crate) const CROWN: Vec3 = Vec3::new(0., 0.209, 0.);

pub(crate) fn crown_offset(pose: &PlayerCc0Pose) -> Vec3 {
    Quat::from_rotation_y(pose.root_yaw) * head_point(pose, CROWN) * super::CC0_PLAYER_HEIGHT_SCALE
}

fn ease(t: f32) -> f32 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

fn shoulder(sign: f32) -> Vec3 {
    Vec3::new(sign * 0.17556, 1.367863, 0.006194) - SPINE[4]
}

/// Rotate the upper arm socket about the clavicle's bind origin.
/// The arm solver already compensates for that rotation in aim_arm.
fn raised_shoulder(sign: f32, lift: f32) -> Vec3 {
    let pivot = Vec3::new(sign * 0.023478, 1.390909, 0.008717) - SPINE[4];
    pivot + Quat::from_rotation_z(sign * lift) * (shoulder(sign) - pivot)
}

/// Put the contact on the finger pad. A bent wrist and curled fingers
/// put it several centimetres off the forearm's axis.
fn elbow_to_pad(pose: &PlayerCc0Pose, right: bool) -> Vec3 {
    let sign = if right { -1. } else { 1. };
    let hand = if right { Bone::RHand } else { Bone::LHand };
    let finger = |phalanx| {
        if right {
            Bone::RFinger { digit: 1, phalanx }
        } else {
            Bone::LFinger { digit: 1, phalanx }
        }
    };
    let bind = |x, y: f32, z: f32, w| Quat::from_xyzw(x, y * sign, z * sign, w).normalize();
    let wrist = bind(0.049248, -0.002458, -0.019768, 0.998588) * delta(hand, pose);
    let a = bind(0.069581, -0.036652, -0.147569, 0.985920) * delta(finger(1), pose);
    let b = bind(-0.029174, -0.029795, -0.101866, 0.993924) * delta(finger(2), pose);
    let c = bind(-0.006596, -0.016720, -0.065864, 0.997667) * delta(finger(3), pose);
    let tip = a * (Vec3::Y * 0.0267 + b * (Vec3::Y * 0.023961 + c * Vec3::Y * 0.018));
    FORE * Vec3::Y + wrist * (Vec3::new(sign * 0.004141, 0.106292, 0.027002) + tip)
}

fn solve(span: Vec3, lower: Vec3, right: bool) -> (Vec3, Vec3) {
    let length = lower.length();
    let axis = span.normalize_or(Vec3::Z);
    let distance = span.length().clamp(0.225, UPPER + length - 0.003);
    let along = (UPPER * UPPER - length * length + distance * distance) / (2. * distance);
    let pole = Vec3::new(if right { -0.41 } else { 0.41 }, -1., -0.11);
    let normal = (pole - axis * pole.dot(axis)).normalize_or(Vec3::NEG_Y);
    let elbow = axis * along + normal * (UPPER * UPPER - along * along).max(0.).sqrt();
    let upper = elbow.normalize_or(Vec3::NEG_Y);
    let target = (axis * distance - elbow).normalize_or(Vec3::Z);
    let mut fore = target;
    // Match the tilted pad to the two-link solution while preserving the
    // rig's swing and forearm twist. No scaling or stretching of bones.
    for _ in 0..4 {
        let (_, _, basis) = skin::aim_arm(right, 0., upper, fore);
        let actual = (basis * lower).normalize_or(fore);
        fore = (Quat::from_rotation_arc(actual, target) * fore).normalize_or(fore);
    }
    (upper, fore)
}

/// The root and the surveyed controls stay in metres. Solve the limbs
/// in the resident's unscaled character frame.
pub(super) fn operate_scaled(pose: &mut PlayerCc0Pose, mut station: StationPose, scale: f32) {
    let timing = station;
    station.cell /= scale;
    station.approach /= scale;
    station.hands = station.hands.map(|hand| {
        if station.task == StationTask::Shower {
            station.feet / scale + (hand - station.feet)
        } else {
            hand / scale
        }
    });
    station.feet /= scale;
    station.sill = station.sill.map(|s| s / scale);
    pose.root_offset /= scale;
    pose_at(pose, station, timing);
    pose.root_offset *= scale;
}

/// Approach via the reachable cell and the surveyed working side.
fn advance(pose: &mut PlayerCc0Pose, s: StationPose, step: f32) {
    if step >= 1. {
        pose.root_offset = s.feet;
        return;
    }
    if s.task == StationTask::Machine && s.cell.length_squared() < 1e-5 {
        pose.root_offset = pose.root_offset.lerp(s.feet, step);
        return;
    }
    let a = s.cell.length();
    let b = s.cell.distance(s.approach);
    let c = s.approach.distance(s.feet);
    let distance = (a + b + c) * step;
    let mut along = if distance < a {
        s.cell * (distance / a)
    } else if distance < a + b {
        s.cell.lerp(s.approach, (distance - a) / b)
    } else {
        let t = (distance - a - b) / c.max(1e-5);
        s.approach.lerp(s.feet, t).with_y(s.feet.y * ease(t / 0.35))
    };
    let swing = (step * std::f32::consts::TAU).sin() * ((a + b + c) / 0.65).min(1.);
    let returning = if s.elapsed < s.remaining { 1. } else { -1. };
    along.y += swing.abs() * 0.02;
    pose.root_offset = along;
    for (leg, sign) in pose.legs.iter_mut().zip([1., -1.]) {
        let lift = (swing * sign).max(0.);
        leg[0] += 0.26 * sign * returning * swing + lift * 0.36;
        leg[1] += lift * 0.66;
    }
}

pub(super) fn operate(pose: &mut PlayerCc0Pose, station: StationPose) {
    pose_at(pose, station, station);
}

fn pose_at(pose: &mut PlayerCc0Pose, station: StationPose, timing: StationPose) {
    let t = station.elapsed;
    let settle = t.min(station.remaining);
    let step = ease(settle / timing.entry_time());
    let lead = timing.approach_time();
    let phase = (settle - lead) / (timing.entry_time() - lead);
    let (start, span) = timing.reach_window();
    let reach = ease((settle - start) / span);
    // A low pull asks the operator to squat. Height is measured in
    // their own skeleton, so a shorter resident needs less knee flexion.
    let handle = station.hands[0].y - station.feet.y;
    let low = if station.task == StationTask::Collect {
        ease((0.92 - handle) / 0.095)
    } else {
        0.
    };
    let squat = low * (1.0 - handle).clamp(0., 0.26);
    let (posture, pitch) = match station.task {
        StationTask::Machine => (ActorPosture::OperateMachine, 0.17),
        StationTask::Basin => (ActorPosture::WashHands, 0.46),
        StationTask::Laundry => (ActorPosture::WashHands, 0.43),
        StationTask::Shower => (ActorPosture::TakeShower, 0.055),
        StationTask::Cook => (ActorPosture::CookStove, 0.26),
        StationTask::Collect => (ActorPosture::ShopBrowse, 0.22 + low * 0.40),
    };
    let cycle = station.phase();
    let sway = cycle.sin();
    let gaze = (cycle + 0.4).sin();
    if let Some(sill) = station.sill {
        let approach = if lead > 0. { ease(settle / lead) } else { 0. };
        entry::cross(pose, station, sill, phase, approach);
    } else {
        pose.root_yaw = lerp_angle(pose.root_yaw, station.yaw, step);
        advance(pose, station, step);
        pose.hips_delta_rot = pose.hips_delta_rot.slerp(Quat::IDENTITY, step);
        pose.hips_delta_pos = pose
            .hips_delta_pos
            .lerp(Vec3::new(0.012 * sway, -0.006 - squat, 0.), step);
    }
    pose.torso_pitch += (pitch + (2. * cycle).cos() * 0.025 - pose.torso_pitch) * step;
    pose.torso_yaw += (0.045 * sway - pose.torso_yaw) * step;
    pose.torso_roll += (-0.018 * sway - pose.torso_roll) * step;
    pose.chest_breath += (0.009 * (t * 1.71).sin() - pose.chest_breath) * step;
    pose.is_working = station.task == StationTask::Machine;
    pose.sim_posture = posture;
    let to_actor = Quat::from_rotation_y(-pose.root_yaw);
    let local = station
        .hands
        .map(|point| to_actor * (point - pose.root_offset));
    let focus = if station.task == StationTask::Shower {
        Vec3::new(0.22 * sway, 0.10, 1.)
    } else {
        local[1].lerp(local[0], 0.5 + 0.42 * gaze) - Vec3::new(0., 1.58, 0.14)
    };
    let downward = (-focus.y).atan2(focus.x.hypot(focus.z)).clamp(0., 0.70);
    pose.head_pitch += (downward * 0.77 - pose.torso_pitch * 0.6 - pose.head_pitch) * step;
    pose.head_yaw += (focus.x.atan2(focus.z).clamp(-0.44, 0.44) * 0.64 - pose.head_yaw) * step;
    pose.head_roll *= 1. - step;
    let (mut origin, rotation) = chest(pose);
    if matches!(
        station.task,
        StationTask::Collect | StationTask::Cook | StationTask::Laundry
    ) {
        // Keep both arms inside their reach while a handle slides or an
        // ingredient comes towards the body. The feet stay on the surveyed
        // working side. A small shift of weight moves both shoulders.
        let mut back = -0.085_f32;
        let mut front = 0.085_f32;
        for (sign, target) in [1., -1.].into_iter().zip(local) {
            let d = target - (origin + rotation * shoulder(sign));
            let lateral2 = d.x * d.x + d.y * d.y;
            let depth = |radius: f32| (radius * radius - lateral2).max(0.).sqrt();
            back = back.max(d.z - depth(0.625));
            if lateral2 < 0.24 * 0.24 {
                front = front.min(d.z - depth(0.24));
            }
        }
        if back <= front {
            let shift = 0_f32.clamp(back, front) * reach;
            pose.hips_delta_pos.z += shift;
            origin.z += shift;
        }
    }
    if low > 0. {
        let plant = super::footing::plant(pose.hips_delta_pos);
        for (i, leg) in pose.legs.iter_mut().enumerate() {
            for (angle, goal) in leg.iter_mut().zip(plant) {
                *angle += (goal - *angle) * step * low;
            }
            pose.world_ankle_dorsi[i] *= 1. - step * low;
        }
    }
    for (i, contact) in local.into_iter().enumerate() {
        let sign = if i == 0 { 1. } else { -1. };
        let press = ease(0.54 + 0.78 * sign * sway);
        let hover = match station.task {
            StationTask::Machine => Vec3::new(sign * 0.015, 0.017, -0.065) * (1. - press),
            StationTask::Basin => {
                // Alternating fingertips pass through the falling stream.
                // Stagger the other palm to keep the two hands apart.
                Vec3::new(sign * 0.063, -0.018, -0.058 + 0.018 * cycle.cos()) * (1. - press)
            }
            StationTask::Shower => Vec3::new(sign * 0.058, -0.26, 0.126) * (1. - press),
            StationTask::Laundry | StationTask::Cook | StationTask::Collect => Vec3::ZERO,
        };
        let (goal, reach) = if station.sill.is_some() {
            let neutral = entry::balance(pose.hips_delta_pos, phase, sign);
            (neutral.lerp(contact + hover, reach), ease(settle / 0.14))
        } else {
            (contact + hover, reach)
        };
        let span = rotation.inverse() * (goal - origin) - shoulder(sign);
        pose.clavicle_lift[i] *= 1. - step.max(reach);
        let (flex, roll, curl) = match station.task {
            StationTask::Machine => (
                -0.23 - 0.09 * press,
                0.18 + 0.14 * press,
                0.48 - 0.18 * press,
            ),
            StationTask::Basin => (
                -0.20 + 0.18 * press,
                0.62 + 0.3 * sign * gaze,
                0.34 - 0.12 * press,
            ),
            StationTask::Shower => (-0.12, 0.46, 0.40 - 0.17 * press),
            StationTask::Cook => (-0.15, 0.52, 0.54),
            StationTask::Laundry => (-0.25 + 0.14 * press, 0.54 + 0.17 * sign * gaze, 0.57),
            StationTask::Collect => (-0.16, 0.45, if i == 0 { 0.55 } else { 0.42 }),
        };
        pose.wrist_flex[i] += (flex - pose.wrist_flex[i]) * reach;
        pose.wrist_roll[i] += (sign * roll - pose.wrist_roll[i]) * reach;
        pose.finger_curl[i] += (curl - pose.finger_curl[i]) * reach;
        pose.thumb_grip[i] = 0.52;
        aim_pad(pose, i, span, reach);
    }
}

fn aim_pad(pose: &mut PlayerCc0Pose, i: usize, span: Vec3, reach: f32) {
    let (upper, fore) = solve(span, elbow_to_pad(pose, i == 1), i == 1);
    pose.upper_arm_dir[i] = pose.upper_arm_dir[i].lerp(upper, reach).normalize_or(upper);
    pose.forearm_dir[i] = pose.forearm_dir[i].lerp(fore, reach).normalize_or(fore);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly_view::station_pose;
    use sandbox_world::{WORLD_TICK, economy::FacilityRole};

    /// Forward evaluation from the posed shoulders, through the rendered
    /// elbow and wrist frames, to the distal index pad.
    fn pad(pose: &PlayerCc0Pose, right: bool) -> Vec3 {
        let (base, axes) = chest(pose);
        let i = usize::from(right);
        let upper = pose.upper_arm_dir[i];
        let (_, _, fore) = skin::aim_arm(right, pose.clavicle_lift[i], upper, pose.forearm_dir[i]);
        let offset = raised_shoulder(if right { -1. } else { 1. }, pose.clavicle_lift[i])
            + upper * UPPER
            + fore * elbow_to_pad(pose, right);
        pose.root_offset + Quat::from_rotation_y(pose.root_yaw) * (base + axes * offset)
    }

    #[test]
    fn a_stock_transfer_reaches_either_side_at_every_shelf_height() {
        use crate::explorer_figure::shelf_reach::ShelfContact;
        let mut peak = 0_f32;
        let mut worst = None;
        for turn in 0..4 {
            let axes = Quat::from_rotation_y(turn as f32 * std::f32::consts::FRAC_PI_2);
            for x in [-0.30, -0.27, -0.12, 0., 0.12, 0.27, 0.30] {
                for (y, z) in [
                    (0.36, 0.86),
                    (0.57, 1.),
                    (0.8, 1.),
                    (0.94, 1.07),
                    (1.04, 0.65),
                    (1.39, 1.08),
                    (1.70, 0.84),
                    (1.75, 0.86),
                    (1.88, 0.84),
                    (1.92, 0.84),
                    (1.94, 0.9),
                ] {
                    for phase in [0.38, 0.44, 0.54] {
                        let grip = axes * Vec3::new(x, y, z);
                        let hand = ShelfContact::at(grip, axes * Vec3::Z, phase);
                        assert!(hand.pressing());
                        let mut pose = PlayerCc0Pose::default();
                        reach_unit(&mut pose, hand);
                        assert!(pose.root_offset.length() <= 0.281);
                        let actual = pad(&pose, hand.arm == 1);
                        let err = actual.distance(grip);
                        assert!(err.is_finite());
                        if err > peak {
                            peak = err;
                            worst = Some((turn, x, y, z, hand.arm, actual));
                        }
                    }
                }
            }
        }
        eprintln!("shelf reach peak {} mm {worst:?}", peak * 1000.);
        assert!(peak < 0.005);
    }

    #[test]
    fn both_index_pads_track_an_entire_bite_across_heights_and_meal_places() {
        use crate::assembly_view::Eating;
        let mut peak = 0f32;
        let mut miss = None;
        for seat in Eating::places() {
            for height in [0.89, 1., 1.13] {
                for i in 0..=40 {
                    let meal = Eating::sample(seat, height, i as f32 / 40.);
                    let mut pose = PlayerCc0Pose {
                        root_offset: seat.horizontal(),
                        root_yaw: seat.yaw,
                        hips_delta_pos: Vec3::Y * (seat.hips_y() / height - SPINE[0].y),
                        is_seated: true,
                        ..default()
                    };
                    dine(&mut pose, meal, height);
                    pose.root_offset /= height;
                    if i == 40 {
                        let face = head_point(&pose, Vec3::new(0., -0.036, 0.09));
                        let marker = (pose.root_offset
                            + Quat::from_rotation_y(pose.root_yaw) * face)
                            * height;
                        assert!(meal.bowl.distance(marker) < 0.003);
                    }
                    for (arm, target) in meal.hands.into_iter().enumerate() {
                        let actual = pad(&pose, arm == 1) * height;
                        let d = target.distance(actual);
                        assert!(d.is_finite());
                        if d > peak {
                            peak = d;
                            miss = Some((seat, height, i, arm, target, actual));
                        }
                    }
                }
            }
        }
        eprintln!("meal reach peak {} mm {miss:?}", peak * 1000.);
        assert!(peak < 0.005);
    }
    mod rest;

    fn crown(pose: &PlayerCc0Pose) -> Vec3 {
        head_point(pose, Vec3::Y * 0.101)
    }

    /// Bind joint locations are independent of the solver's planar
    /// lengths. Propagate the same deltas and ankle limits as the skin.
    fn leg_chain(pose: &PlayerCc0Pose, right: bool) -> ([Vec3; 3], Quat) {
        let sign = if right { -1. } else { 1. };
        let [thigh, shin, foot] = if right {
            [Bone::RThigh, Bone::RShin, Bone::RFoot]
        } else {
            [Bone::LThigh, Bone::LShin, Bone::LFoot]
        };
        let hip = pose.hips_delta_pos
            + SPINE[0]
            + pose.hips_delta_rot * Vec3::new(sign * 0.104787, 0.898310 - SPINE[0].y, -0.008626);
        let upper = pose.hips_delta_rot * delta(thigh, pose);
        let knee = hip + upper * Vec3::new(sign * 0.016078, -0.409535, 0.033426);
        let lower = upper * delta(shin, pose);
        let ankle = knee + lower * Vec3::new(sign * 0.010983, -0.417508, -0.015138);
        ([hip, knee, ankle], lower * delta(foot, pose))
    }

    /// Recover both knees, ankles and soles by evaluating the rotations
    /// delivered to the character. Measure the whole crossing in the
    /// surveyed plane, including transfer onto and off the supporting leg.
    #[test]
    fn the_trailing_shin_clears_the_lip_with_one_boot_always_supported() {
        use super::super::footing;
        let tray = Vec3::new(0.396, 0.414, 0.094);
        let tub = Vec3::new(0.297, 0.426, 0.463);
        for (sill, depth, side) in [
            (tub, 0.970, 0.),
            (tray, 0.945, 0.),
            (tray, 0.662, -0.150),
            (tray, 0.662, 0.150),
        ] {
            let mut closest = f32::INFINITY;
            let mut lowest = f32::INFINITY;
            for yaw in [
                0.,
                std::f32::consts::FRAC_PI_2,
                std::f32::consts::PI,
                -std::f32::consts::FRAC_PI_2,
            ] {
                let out = Quat::from_rotation_y(yaw) * Vec3::Z;
                let lateral = Vec3::Y.cross(out);
                let approach = if side == 0. {
                    Vec3::ZERO
                } else {
                    lateral * side - out * 0.27
                };
                let feet = approach - out * depth - lateral * side + Vec3::Y * 0.094;
                let mut s = StationPose {
                    task: StationTask::Shower,
                    cell: Vec3::ZERO,
                    approach,
                    feet,
                    hands: [0.08, -0.08]
                        .map(|x| feet + lateral * x + Vec3::Y * 1.664 + out * 0.108),
                    yaw,
                    spray_center: None,
                    sill: Some(sill),
                    elapsed: 0.,
                    remaining: 0.,
                };
                for scale in [0.955, 1., 1.045] {
                    for entering in [true, false] {
                        for sample in 0..=500 {
                            let f = sample as f32 / 500.;
                            let time = s.approach_time() + (s.entry_time() - s.approach_time()) * f;
                            (s.elapsed, s.remaining) = if entering {
                                (time, 8. - time)
                            } else {
                                (8. - time, time)
                            };
                            let mut pose = PlayerCc0Pose {
                                root_yaw: yaw + std::f32::consts::PI,
                                ..default()
                            };
                            operate_scaled(&mut pose, s, scale);
                            let root = Quat::from_rotation_y(pose.root_yaw);
                            if sample == 0 {
                                assert!(pose.root_offset.distance(approach) < 0.001);
                            }
                            if sample == 500 {
                                assert!(pose.root_offset.distance(feet) < 0.001);
                            }
                            let mut grounded = false;
                            for right in [false, true] {
                                if (0.20..0.72).contains(&f) {
                                    let hand =
                                        root.inverse() * (pad(&pose, right) - pose.root_offset);
                                    assert!(
                                        (0.06..0.32).contains(&hand.z) && hand.y < 1.45,
                                        "{f} {hand:?}"
                                    );
                                }
                                let (joints, rot) = leg_chain(&pose, right);
                                let [hip, knee, ankle] =
                                    joints.map(|p| pose.root_offset + root * p * scale);
                                let depth = |p: Vec3| (p - s.feet).dot(out);
                                for (a, b) in [(hip, knee), (knee, ankle)] {
                                    for i in 0..=24 {
                                        let p = a.lerp(b, i as f32 / 24.);
                                        let d = depth(p);
                                        let gap = (sill.x - d)
                                            .max(d - sill.y)
                                            .max(0.)
                                            .hypot((p.y - sill.z).max(0.));
                                        closest = closest.min(gap);
                                    }
                                }
                                let sole = footing::sole(ankle, root * rot, right, scale);
                                let floor = if depth(ankle) < sill.x { s.feet.y } else { 0. };
                                let y = sole.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
                                assert!(y >= floor - 0.001, "{f} {ankle:?} {floor}");
                                grounded |= (y - floor).abs() < 0.001;
                                if let Some(gap) = footing::clearance(&sole, depth, sill) {
                                    lowest = lowest.min(gap);
                                }
                            }
                            assert!(
                                grounded,
                                "flight during weight transfer at {f}, scale {scale}"
                            );
                        }
                    }
                }
            }
            eprintln!(
                "entry {depth:.3}/{side:.3} clearances in metres: lower limb {closest:.4}, sole {lowest:.4}"
            );
            assert!(closest > 0.080 && lowest > 0.041 && lowest.is_finite());
        }
    }

    #[test]
    fn the_laundry_grips_meet_the_moving_cloth_for_both_layouts_and_all_heights() {
        use crate::town_visit::{WashVisit, breakfast::follow};
        for (seed, visit, offset) in [
            (42, "grid-laundry", 649),
            (573114, "grid-laundry-3", 325),
            (99173, "grid-laundry --classic-atlas", 0),
            (573114, "town-laundry", 649),
            (99173, "town-laundry", 107),
            (42, "town-laundry", 0),
        ] {
            let args = format!("--region --visit {visit} --seed {seed} --hour 7 --weather clear");
            let opts =
                crate::Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
            let mut w = crate::build_ordinary_expedition(&opts).unwrap().world;
            let id = w.active_protagonist_id();
            let stop = WashVisit::Laundry.stops(&w, id).unwrap()[0];
            for p in w.local_actor_path(id, stop.standing.point).unwrap() {
                assert!(follow(&mut w, p));
                w.advance_time(WORLD_TICK);
            }
            assert!(stop.select(&mut w));
            w.advance_time(std::time::Duration::from_millis(offset));
            let control = w.usable_fixture_for(id).unwrap();
            assert!(w.start_player_fixture_action(control).accepted);
            let initial = station_pose(&w).expect("freshly started");
            assert_eq!(initial.task, StationTask::Laundry);
            assert_eq!(initial.elapsed, 0.);
            assert!(!initial.settled());
            let mut sampled = 0;
            let mut last = 0.;
            let mut worst = [0f32; 2];
            let mut motion = [0f32; 2];
            for _ in 0..=260 {
                w.advance_time(WORLD_TICK / 20);
                let Some(station) = station_pose(&w) else {
                    break;
                };
                assert!(station.elapsed > last && station.elapsed - last < 0.037);
                last = station.elapsed;
                if !station.settled() {
                    continue;
                }
                sampled += 1;
                for scale in [0.955, 1., 1.045] {
                    let mut pose = PlayerCc0Pose::default();
                    operate_scaled(&mut pose, station, scale);
                    assert!(pose.root_offset.distance(station.feet) < 0.001);
                    for (i, goal) in station.hands.into_iter().enumerate() {
                        let local = pad(&pose, i == 1) - pose.root_offset;
                        let diff = (pose.root_offset + local * scale).distance(goal);
                        worst[i] = worst[i].max(diff * 1000.);
                        motion[i] = motion[i].max(goal.distance(initial.hands[i]));
                    }
                }
            }
            eprintln!(
                "{visit} {seed} L{} {sampled} wash samples, motion {motion:?}, peak {worst:?} mm",
                stop.at.level
            );
            assert!(station_pose(&w).is_none());
            assert!(sampled >= 190 && motion.iter().all(|v| *v > 0.02));
            assert!(worst.iter().all(|mm| *mm < 1.), "{seed} {initial:?}");
        }
    }

    #[test]
    fn both_grips_follow_the_hob_and_the_pan_for_every_body_height() {
        for (seed, visit) in [
            (42, "town-breakfast"),
            (573114, "town-breakfast-1"),
            (99173, "town-breakfast-0"),
            (42, "grid-breakfast-1"),
            (573114, "grid-breakfast-0"),
            (99173, "grid-breakfast"),
        ] {
            let args = format!("--region --visit {visit} --seed {seed} --hour 7 --weather clear");
            let opts =
                crate::Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
            let mut w = crate::build_ordinary_expedition(&opts).unwrap().world;
            let id = w.active_protagonist_id();
            let [_, stove, _] = crate::town_visit::breakfast_stations(&w, id).unwrap();
            let collect = w.usable_fixture_for(id).unwrap();
            assert!(w.start_player_fixture_action(collect).accepted);
            let mut sampled = [0; 2];
            let mut error = [0f32; 2];
            for _ in 0..29 {
                w.advance_time(WORLD_TICK / 10);
                let station = station_pose(&w).expect("live collection");
                assert_eq!(station.task, StationTask::Collect);
                for (i, goal) in station.hands.into_iter().enumerate() {
                    if !station.pressing(i) {
                        continue;
                    }
                    sampled[i] += 1;
                    for scale in [0.955, 1., 1.045] {
                        let mut pose = PlayerCc0Pose::default();
                        operate_scaled(&mut pose, station, scale);
                        if goal.y < 0.89 && visit.starts_with("grid-") {
                            let ([_, _, ankle], rot) = leg_chain(&pose, i == 1);
                            let heel = Vec2::new(ankle.z - 0.009662, ankle.y - 0.071267);
                            assert!(heel.length() < 0.001, "slipped {heel:?}");
                            assert!((rot * Vec3::Y).distance(Vec3::Y) < 0.001);
                        }
                        let local = pad(&pose, i == 1) - pose.root_offset;
                        let mm = (pose.root_offset + local * scale).distance(goal) * 1000.;
                        error[i] = error[i].max(mm);
                    }
                }
            }
            eprintln!("{seed} hatch contacts {sampled:?} peak {error:?} mm");
            assert!(sampled[0] >= 17 && sampled[1] >= 9);
            assert!(error.iter().all(|mm| *mm < 1.0));
            w.advance_time(WORLD_TICK / 10);
            for p in w.local_actor_path(id, stove.point).unwrap() {
                assert!(crate::town_visit::breakfast::follow(&mut w, p));
                w.advance_time(WORLD_TICK);
            }
            crate::town_visit::select_course(&mut w, 1).expect("cook at stove");
            let cook = w.usable_fixture_for(id).unwrap();
            assert_eq!(w.agent_position(id), stove);
            assert!(w.start_player_fixture_action(cook).accepted);
            let mut ranges = [0.0f32; 2];
            let mut worst = [0.0f32; 2];
            let initial = station_pose(&w).expect("grips");
            for _ in 0..79 {
                w.advance_time(WORLD_TICK / 10);
                let station = station_pose(&w).unwrap();
                assert_eq!(station.task, StationTask::Cook);
                if station.elapsed.min(station.remaining) < 0.66 {
                    continue;
                }
                assert!(
                    super::super::active_routine_props(&w)
                        .iter()
                        .all(Option::is_none)
                );
                for scale in [0.955, 1., 1.045] {
                    let mut pose = PlayerCc0Pose::default();
                    operate_scaled(&mut pose, station, scale);
                    assert!(pose.root_offset.distance(station.feet) < 0.001);
                    for (i, goal) in station.hands.into_iter().enumerate() {
                        let local = pad(&pose, i == 1) - pose.root_offset;
                        let diff = (pose.root_offset + local * scale).distance(goal);
                        worst[i] = worst[i].max(diff * 1000.);
                        ranges[i] = ranges[i].max(initial.hands[i].distance(goal));
                    }
                }
            }
            eprintln!(
                "{seed} L{} moving grips {ranges:?}, worst {worst:?} mm",
                stove.level
            );
            assert!(ranges[0] > 0.005 && ranges[1] > 0.025);
            assert!(worst.into_iter().all(|v| v < 6.), "{seed} {initial:?}");
            w.advance_time(WORLD_TICK);
            assert!(station_pose(&w).is_none());
        }
    }

    #[test]
    fn fitted_water_uses_the_tray_or_stream_at_every_body_height() {
        for (seed, name, task) in [
            (42, "town-clinic-basin", StationTask::Basin),
            (573114, "town-apartment-shower-1", StationTask::Shower),
            (99173, "town-grocery-basin", StationTask::Basin),
            (42, "town-hotel-shower-1", StationTask::Shower),
            (573114, "town-home-basin", StationTask::Basin),
        ] {
            let mut w = crate::StartSite::parse(name)
                .expect("site selector")
                .start(seed)
                .expect("room");
            let user = w.ensure_player_agent();
            w.set_district_utilities(true, true);
            let offer = w.usable_fixture_for(user).expect("fitting");
            assert!(w.start_player_fixture_action(offer).accepted);
            let mut station = station_pose(&w).expect("live fixture");
            assert_eq!(station.task, task);
            assert!(
                super::super::active_routine_props(&w)
                    .iter()
                    .all(Option::is_none)
            );
            if task == StationTask::Shower {
                assert!((0.09..0.10).contains(&station.feet.y));
                assert!(station.approach.distance(station.feet) > 0.5);
            } else {
                assert_eq!(station.feet, station.approach);
                assert_eq!(station.hands[0], station.hands[1]);
                assert!((0.90..0.95).contains(&station.hands[0].y));
            }
            let duration = station.elapsed + station.remaining;
            let mut peak = 0.0_f32;
            let mut hits = [0usize; 2];
            for frame in 0..=120 {
                station.elapsed = duration * frame as f32 / 120.;
                station.remaining = duration - station.elapsed;
                for scale in [0.955, 1., 1.045] {
                    let mut pose = PlayerCc0Pose::default();
                    operate_scaled(&mut pose, station, scale);
                    assert!(pose.root_offset.is_finite() && !pose.is_working);
                    if frame == 0 || frame == 120 {
                        assert!(pose.root_offset.length() < 0.001);
                    }
                    if station.elapsed.min(station.remaining) < station.entry_time() + 0.18 {
                        continue;
                    }
                    assert!(station.feet.distance(pose.root_offset) < 0.001);
                    assert!((pose.root_yaw - station.yaw).cos() > 0.999);
                    if let Some(rose) = station.spray_center {
                        let position = pose.root_offset
                            + Quat::from_rotation_y(pose.root_yaw) * crown(&pose) * scale;
                        let offset = rose - position;
                        assert!(
                            offset.y > 0.04 && offset.x.hypot(offset.z) < 0.068,
                            "{name} {scale} {offset:?}"
                        );
                    }
                    for (arm, &target) in station.hands.iter().enumerate() {
                        let local = pad(&pose, arm == 1) - pose.root_offset;
                        assert!(local.is_finite());
                        if station.pressing(arm) {
                            let goal = if task == StationTask::Basin {
                                target
                            } else {
                                station.feet + (target - station.feet) * scale
                            };
                            peak = peak.max((pose.root_offset + local * scale).distance(goal));
                            hits[arm] += 1;
                        }
                    }
                }
            }
            eprintln!(
                "{seed} {name} {hits:?} contacts, peak error {:.3} mm",
                peak * 1000.
            );
            assert!(hits.into_iter().all(|n| n > 0));
            assert!(peak < 0.008, "{name} {station:?}");
            w.set_district_water(None, false);
            assert!(station_pose(&w).is_none());
            w.advance_time(WORLD_TICK);
            assert!(w.agent_fixture_use(user).is_none());
            assert!(w.player_active_fixture_action().is_none());
        }
    }

    #[test]
    fn both_hands_operate_the_installed_equipment_and_release_the_claim() {
        for (seed, slug) in [
            (42, "town-bakery"),
            (573114, "town-machine-1"),
            (99173, "town-textile"),
            (42, "town-mill-1"),
            (573114, "town-soap"),
            (99173, "town-dairy-1"),
            (42, "town-power"),
            (573114, "town-sanitation"),
        ] {
            let mut world = crate::StartSite::parse(slug)
                .expect("trade")
                .start(seed)
                .expect("shop");
            world.ensure_player_agent();
            world.set_clock_minute_of_day(9 * 60);
            let p = world.player();
            let site = world.active_non_grid_fixtures().expect("workshop").door;
            let tenant = world.town_tenant(world.active_non_grid_fixtures().expect("workshop"));
            match tenant {
                Some(FacilityRole::UtilityPlant) => world.set_district_power(Some(site), false),
                Some(FacilityRole::SanitationDepot) => {
                    world.seed_venue_toiletry_stock(site, 24, 32);
                    for _ in 0..24 {
                        world.consume_toiletry_supply(site, false);
                    }
                }
                _ => {}
            }
            assert!(station_pose(&world).is_none());
            let prompt = world.player_usable_fixture_at(p).expect("post");
            let outcome = world.start_player_fixture_action(prompt);
            assert!(outcome.accepted, "{slug} {outcome:?}");
            world.advance_time(WORLD_TICK * 2);
            let mut station = station_pose(&world).expect("controls");
            let b = world.active_non_grid_building().expect("address");
            let fx = world.active_non_grid_fixtures().expect("plan");
            let floor = fx.floor(world.player_level()).expect("level");
            let origin = b.interior_point_mm(p);
            let d = Quat::from_rotation_y(b.obb.angle_rad as f32) * station.feet;
            let end = [
                origin[0] + (d.x * 1000.).round() as i32,
                origin[1] + (d.z * 1000.).round() as i32,
            ];
            assert!(floor.plate.clear_segment(origin, end, 390));
            assert!(
                floor
                    .obstacles()
                    .all(|r| !r.expanded(230).crosses(origin, end))
            );
            assert!(station.feet.y.abs() < 1e-6);
            assert!(
                super::super::active_routine_props(&world)
                    .iter()
                    .all(Option::is_none)
            );
            let mut peak = 0.0_f32;
            let mut hits = [0usize; 2];
            for i in 0..129 {
                station.elapsed = 1. + i as f32 / 30.;
                let mut pose = PlayerCc0Pose::default();
                operate(&mut pose, station);
                assert!(pose.is_working);
                for (arm, hand) in station.hands.iter().enumerate() {
                    let tip = pad(&pose, arm == 1);

                    assert!(tip.distance(*hand) < 0.10, "{slug} {arm} {tip} {hand}");
                    if station.pressing(arm) {
                        peak = peak.max(tip.distance(*hand));
                        hits[arm] += 1;
                    }
                }
            }
            for h in [0.955, 1.045] {
                let mut error = 0.0_f32;
                for i in 0..129 {
                    station.elapsed = 1. + i as f32 / 30.;
                    let mut pose = PlayerCc0Pose::default();
                    operate_scaled(&mut pose, station, h);
                    for (arm, &goal) in station.hands.iter().enumerate() {
                        if station.pressing(arm) {
                            let tip =
                                pose.root_offset + (pad(&pose, arm == 1) - pose.root_offset) * h;
                            error = error.max(tip.distance(goal));
                        }
                    }
                }
                assert!(error < 0.008, "{slug}, scale {h}, {error}m from controls");
            }
            assert!(hits.into_iter().all(|h| h >= 24));
            eprintln!(
                "{seed} {slug} {hits:?} contacts, peak error {:.2} mm",
                peak * 1000.
            );
            assert!(peak < 0.008, "{slug}: {station:?}");
            let worker = world.active_protagonist_id();
            assert!(world.abort_agent_atomic(worker, true));
            assert!(station_pose(&world).is_none());
        }
    }
}
