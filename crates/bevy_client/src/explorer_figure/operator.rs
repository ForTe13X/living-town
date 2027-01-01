//! Solve fitted actions in the same skeleton used for ordinary walking.
//! A station provides a path from the current cell, a stance and both
//! hand targets. These remain local across changes of render origin.
mod chair;
pub(super) use chair::Seating;
mod dining;
mod entry;
mod rail;
mod recline;
pub(super) use rail::brace;
pub(crate) use rail::grip_center;
mod shelf;
use super::{PlayerCc0Pose, lerp_angle, skin};
use crate::{
    assembly_view::{StationPose, StationTask},
    character_cast::Cc0BoneRole as Bone,
};
use bevy::prelude::*;
pub(crate) use dining::bite_offset;
pub(super) use dining::dine;
pub(crate) use entry::tray_contacts;
pub(crate) use recline::OCCIPUT;
pub(super) use recline::{compact, recline};
use sandbox_world::site_cast_sim::ActorPosture;
pub(super) use shelf::reach_unit;

use crate::character_cast::skeleton::{SPINE, hand_bind};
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

/// Crown centre relative to the shower rose. Resolve the same fitted
/// stance as the skin before converting into the outlet's parent space.
pub(crate) fn rinse_center(station: StationPose, scale: f32) -> Option<Vec3> {
    let rose = station.spray_center?;
    let mut pose = PlayerCc0Pose::default();
    operate_scaled(&mut pose, station, scale);
    let center = head_point(&pose, Vec3::new(0., 0.055, 0.005));
    Some(pose.root_offset - rose + Quat::from_rotation_y(pose.root_yaw) * center * scale)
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
    let hand = if right { Bone::RHand } else { Bone::LHand };
    let wrist = hand_bind(right) * delta(hand, pose);
    FORE * Vec3::Y + wrist * index_pad(pose, right)
}

fn index_pad(pose: &PlayerCc0Pose, right: bool) -> Vec3 {
    let sign = if right { -1. } else { 1. };
    let finger = |phalanx| {
        if right {
            Bone::RFinger { digit: 1, phalanx }
        } else {
            Bone::LFinger { digit: 1, phalanx }
        }
    };
    let bind = |x, y: f32, z: f32, w| Quat::from_xyzw(x, y * sign, z * sign, w).normalize();
    let a = bind(0.069581, -0.036652, -0.147569, 0.985920) * delta(finger(1), pose);
    let b = bind(-0.029174, -0.029795, -0.101866, 0.993924) * delta(finger(2), pose);
    let c = bind(-0.006596, -0.016720, -0.065864, 0.997667) * delta(finger(3), pose);
    let tip = a * (Vec3::Y * 0.0267 + b * (Vec3::Y * 0.023961 + c * Vec3::Y * 0.018));
    Vec3::new(sign * 0.004141, 0.106292, 0.027002) + tip
}

fn solve(span: Vec3, lower: Vec3, right: bool) -> (Vec3, Vec3) {
    let pole = Vec3::new(if right { -0.41 } else { 0.41 }, -1., -0.11);
    solve_toward(span, lower, right, pole)
}

fn solve_toward(span: Vec3, lower: Vec3, right: bool, pole: Vec3) -> (Vec3, Vec3) {
    let length = lower.length();
    let axis = span.normalize_or(Vec3::Z);
    let distance = span.length().clamp(0.225, UPPER + length - 0.003);
    let along = (UPPER * UPPER - length * length + distance * distance) / (2. * distance);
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

fn support(pose: &mut PlayerCc0Pose, boots: [Vec3; 2]) {
    (pose.hips_delta_pos.y, pose.legs) = super::footing::stance(
        pose.hips_delta_pos,
        pose.hips_delta_rot,
        boots,
        pose.foot_yaw,
    );
    pose.world_ankle_dorsi = [0.; 2];
    pose.lock_feet = true;
}

pub(super) fn operate(pose: &mut PlayerCc0Pose, station: StationPose) {
    pose_at(pose, station, station);
}

fn pose_at(pose: &mut PlayerCc0Pose, station: StationPose, timing: StationPose) {
    let t = station.elapsed;
    let settle = t.min(station.remaining);
    let change = timing.change_time();
    let progress = (settle - change) / (timing.entry_time() - change).max(0.001);
    let step = ease(progress);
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
    let (boots, right_first) = if let Some(sill) = station.sill {
        let approach = if lead > change {
            ((settle - change) / (lead - change)).clamp(0., 1.)
        } else if change > 0. {
            (settle / change).clamp(0., 1.)
        } else {
            1.
        };
        let right_first = entry::cross(
            pose,
            station,
            sill,
            phase,
            approach,
            timing.entry_time() - lead,
        );
        (None, right_first)
    } else {
        let boots = entry::approach(pose, station, progress);
        pose.hips_delta_rot = pose.hips_delta_rot.slerp(Quat::IDENTITY, step);
        // In a shower the head and both palms move together relative to
        // the tray. Keep the same stance on flush and raised installations.
        let shift = if station.task == StationTask::Shower {
            Vec3::ZERO
        } else {
            Vec3::new(0.012 * sway, -0.006 - squat, 0.)
        };
        pose.hips_delta_pos = pose.hips_delta_pos.lerp(shift, step);
        (Some(boots), false)
    };
    pose.torso_pitch += (pitch + (2. * cycle).cos() * 0.025 - pose.torso_pitch) * step;
    pose.torso_yaw += (0.045 * sway - pose.torso_yaw) * step;
    pose.torso_roll += (-0.018 * sway - pose.torso_roll) * step;
    pose.chest_breath += (0.009 * (t * 1.71).sin() - pose.chest_breath) * step;
    pose.is_working = station.task == StationTask::Machine;
    pose.sim_posture = posture;
    // Reach relative to the working side through the turn. A live handle
    // behind the operator would otherwise sweep through the elbow pole.
    let to_actor = Quat::from_rotation_y(-station.yaw);
    let local = station.hands.map(|point| to_actor * (point - station.feet));
    let focus = if station.task == StationTask::Shower {
        Vec3::new(0.22 * sway, 0.10, 1.)
    } else {
        local[1].lerp(local[0], 0.5 + 0.42 * gaze) - Vec3::new(0., 1.58, 0.14)
    };
    let downward = (-focus.y).atan2(focus.x.hypot(focus.z)).clamp(0., 0.70);
    pose.head_pitch += (downward * 0.77 - pose.torso_pitch * 0.6 - pose.head_pitch) * step;
    pose.head_yaw += (focus.x.atan2(focus.z).clamp(-0.44, 0.44) * 0.64 - pose.head_yaw) * step;
    let roll = if station.task == StationTask::Shower {
        -0.055 * sway
    } else {
        0.
    };
    pose.head_roll += (roll - pose.head_roll) * step;
    let changing = if change > 0. {
        settle / change
    } else {
        f32::INFINITY
    };
    // Finish fastening the wrap on the dry side. Release it as the
    // arms take over balance, even with no approach walk before the rim.
    let gather = ease(changing / 0.45) * (1. - ease((changing - 0.70) / 0.56));
    pose.head_pitch += gather * 0.29;
    pose.torso_pitch += gather * 0.12;
    let (mut origin, rotation) = chest(pose);
    if matches!(
        station.task,
        StationTask::Collect | StationTask::Cook | StationTask::Laundry
    ) {
        // Keep both arms inside their reach while a handle slides or an
        // ingredient comes towards the body. The feet stay on the surveyed
        // working side. A small shift of weight moves both shoulders.
        let mut back = f32::NEG_INFINITY;
        let mut front = f32::INFINITY;
        for (sign, target) in [1., -1.].into_iter().zip(local) {
            let d = target - (origin + rotation * shoulder(sign));
            let lateral2 = d.x * d.x + d.y * d.y;
            let depth = |radius: f32| (radius * radius - lateral2).max(0.).sqrt();
            back = back.max(d.z - depth(0.625));
            if lateral2 < 0.24 * 0.24 {
                front = front.min(d.z - depth(0.24));
            }
        }
        // When both contacts are still out of reach, lean towards them.
        // Discarding the shift here caused a snap as soon as they came
        // within range of the arms.
        let best = if back <= front {
            0_f32.clamp(back, front)
        } else {
            (back + front) * 0.5
        };
        let shift = best.clamp(-0.085, 0.085) * reach;
        pose.hips_delta_pos.z += shift;
        origin.z += shift;
    }
    if let Some(boots) = boots {
        // Squat and reach already include the entry fraction. Blending
        // the solved knee angles again buries both feet mid-crouch.
        let y = pose.hips_delta_pos.y;
        let travel = (station.feet.length() / 0.35).min(1.);
        pose.hips_delta_pos.y -= 0.054 * 4. * step * (1. - step) * travel;
        support(pose, boots);
        origin.y += pose.hips_delta_pos.y - y;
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
            StationTask::Shower => {
                Vec3::new(
                    sign * (0.029 + 0.025 * sign * cycle.cos()),
                    -0.215 - 0.040 * sign * cycle.cos(),
                    0.045 + 0.035 * (1. - press),
                ) * (1. - press)
            }
            StationTask::Laundry | StationTask::Cook | StationTask::Collect => Vec3::ZERO,
        };
        let (goal, reach) = if station.sill.is_some() || station.task == StationTask::Shower {
            let neutral = entry::balance(pose.hips_delta_pos, phase, sign, right_first);
            let point = if station.task == StationTask::Shower {
                // Sweep the palm out in an arc past the ribcage. The
                // endpoints retain the surveyed contacts and full grip.
                neutral.lerp(contact + hover, reach) + Vec3::Z * (0.74 * reach * (1. - reach))
            } else {
                neutral.lerp(contact + hover, reach)
            };
            (point, ease(settle / 0.14))
        } else {
            (contact + hover, reach)
        };
        let target = rotation.inverse() * (goal - origin);
        // Take the hem in both hands, then lift one hand to secure
        // the edge of the wrap at the collar. Reverse on the way out.
        let pull = ease((changing - 0.26 - i as f32 * 0.14) / 0.54);
        let collar = Vec3::new(
            sign * (0.11 - 0.062 * pull),
            -0.23 + pull * (0.26 - 0.068 * i as f32),
            0.245 + 0.028 * (1. - pull),
        );
        let span = target.lerp(collar, gather) - shoulder(sign);
        let reach = reach.max(gather);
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
            StationTask::Shower => {
                let pass = sign * cycle.cos() * (1. - gather);
                let gather_fingers = 1.75 - 0.50 * gather;
                pose.finger_splay[i] += (gather_fingers - pose.finger_splay[i]) * reach;
                let tilt = -0.035 + 0.095 * pass;
                pose.wrist_deviation[i] += (tilt - pose.wrist_deviation[i]) * reach;
                (
                    -0.11 - 0.09 * gather + 0.075 * pass,
                    0.42 + 0.42 * gather - 0.60 * press * (1. - gather) - 0.10 * pass,
                    0.41 - 0.16 * press + 0.22 * gather,
                )
            }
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
        use crate::character_cast::rig_test::Rig;
        use crate::explorer_figure::shelf_reach::ShelfContact;
        let near = Rig::load("cc0_human_v3_sculpt_lod0");
        let mid = Rig::load("cc0_human_v3_sculpt_lod1");
        let mut peak = 0_f32;
        let mut speed = 0_f32;
        let mut slip = 0_f32;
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
                    let grip = axes * Vec3::new(x, y, z);
                    let mut previous = None::<(Vec3, [Vec3; 2])>;
                    // Sample both travel directions and each support change,
                    // including a half turn and the end of the withdrawal.
                    const SAMPLES: u32 = 100;
                    for frame in 0..=SAMPLES {
                        let phase = frame as f32 / SAMPLES as f32;
                        let hand = ShelfContact::at(grip, axes * Vec3::Z, phase);
                        let mut pose = PlayerCc0Pose::default();
                        reach_unit(&mut pose, hand);
                        assert!(pose.root_offset.length() <= 0.281);
                        let actual = pad(&pose, hand.arm == 1);
                        let facing = Quat::from_rotation_y(pose.root_yaw);
                        // A planted heel can carry a turning ankle. Compare
                        // the same floor contact before and after each step.
                        let heel = super::super::footing::Rocker::contact_marks()[0];
                        let heels = [false, true].map(|right| {
                            let ([_, _, ankle], shoe) = leg_chain(&pose, right);
                            pose.root_offset + facing * (ankle + shoe * heel)
                        });
                        if frame == 0 || frame == SAMPLES {
                            let stance = 2. * super::super::footing::half_width(0., 0.);
                            assert!((heels[0].distance(heels[1]) - stance).abs() < 0.001);
                        }
                        if let Some((point, feet)) = previous {
                            let rate =
                                SAMPLES as f32 / crate::explorer_figure::ShelfReach::DURATION;
                            speed = speed.max(point.distance(actual) * rate);
                            let drift = [0, 1].map(|i| {
                                if feet[i].y.abs().max(heels[i].y.abs()) < 0.001 {
                                    feet[i].distance(heels[i])
                                } else {
                                    f32::INFINITY
                                }
                            });
                            slip = slip.max(drift[0].min(drift[1]));
                        }
                        previous = Some((actual, heels));
                        if !hand.pressing() {
                            continue;
                        }
                        if turn == 0 && frame == 44 {
                            let evaluate =
                                |r| skin::evaluate_player_cc0_bone_char_rot(r, &pose, 0.);
                            let a = near.evaluate(evaluate);
                            let b = mid.evaluate(evaluate);
                            for name in ["L_Hand", "R_Hand", "L_Index2", "R_Index2", "Head"] {
                                let p = near.point(&a, name);
                                let q = mid.point(&b, name);
                                assert!(p.distance(q) < 0.001, "{name} shelf {y} jumps {p} -> {q}");
                            }
                            assert!(near.point(&a, "Head").distance(head_frame(&pose).0) < 0.001);
                        }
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
        eprintln!(
            "shelf peak {:.3} mm {worst:?}, hand {speed:.2} m/s, support heel {:.3} mm",
            peak * 1000.,
            slip * 1000.
        );
        assert!(peak < 0.005);
        assert!(speed < 8.5, "hand snapped at {speed} m/s");
        assert!(slip < 0.001, "both feet moved by {slip} m");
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
    mod seating;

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

    /// Measure the boot after hip turn, knee bend and ankle counter-rotation.
    /// A hold pins both soles. Across the approach one must carry the load.
    fn grounded_at_counter(pose: &PlayerCc0Pose, station: StationPose, scale: f32) {
        let mut resting = false;
        for right in [false, true] {
            let ([_, _, ankle], axes) = leg_chain(pose, right);
            let sole = super::super::footing::sole(ankle * scale, axes, right, scale);
            let bottom = sole
                .into_iter()
                .map(|p| p.y + pose.root_offset.y)
                .reduce(f32::min)
                .unwrap();
            assert!(bottom > -0.001, "buried {bottom} at {station:?}");
            resting |= bottom < 0.001;
            if station.settled() {
                let target =
                    Vec3::new(if right { -0.131848 } else { 0.131848 }, 0.071267, 0.009662);
                assert!(
                    ankle.distance(target) < 0.001,
                    "slipped {ankle:?} at {station:?}"
                );
                assert!((axes * Vec3::Y).distance(Vec3::Y) < 0.001);
            }
        }
        assert!(resting, "unsupported at {station:?}");
    }

    /// The sound source follows the ankle in the horizontal plane and
    /// the lowest point of the sole in the vertical plane.
    fn check_rim_contacts(mut station: StationPose) {
        let total = station.elapsed + station.remaining;
        let mut last = 0.;
        for (time, target) in tray_contacts(station).unwrap() {
            assert!(time > last && time < total);
            last = time;
            station.elapsed = time;
            station.remaining = total - time;
            let mut pose = PlayerCc0Pose {
                root_yaw: station.approach_yaw(),
                ..default()
            };
            operate(&mut pose, station);
            let root = Quat::from_rotation_y(pose.root_yaw);
            let landed = [false, true].map(|right| {
                let ([_, _, ankle], rot) = leg_chain(&pose, right);
                let ankle = pose.root_offset + root * ankle;
                let y = super::super::footing::sole(ankle, root * rot, right, 1.)
                    .iter()
                    .map(|p| p.y)
                    .fold(f32::INFINITY, f32::min);
                ankle.with_y(y)
            });
            assert!(
                landed.iter().any(|p| p.distance(target) < 0.001),
                "step {time} at {target:?} missed {landed:?}"
            );
        }
    }

    /// Recover both knees, ankles and soles by evaluating the rotations
    /// delivered to the character. Measure the whole crossing in the
    /// surveyed plane, including transfer onto and off the supporting leg.
    #[test]
    fn the_trailing_shin_clears_the_lip_with_one_boot_always_supported() {
        use super::super::footing;
        let tray = Vec3::new(0.396, 0.414, 0.094);
        let tub = Vec3::new(0.297, 0.426, 0.463);
        for (sill, depth, side, total) in [
            (tub, 0.970, 0., 8.),
            (tray, 0.945, 0., 5.2),
            (tray, 0.662, -0.150, 5.2),
            (tray, 0.662, 0.150, 5.2),
            (tray, 0.640, 0.280, 6.5),
            (tub, 0.975, -0.140, 5.2),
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
                    hob: None,
                    sill: Some(sill),
                    elapsed: 0.,
                    remaining: total,
                };
                let on_floor = (feet - approach).with_y(0.).normalize();
                assert!(
                    (Quat::from_rotation_y(s.approach_yaw()) * Vec3::Z).dot(on_floor) > 0.99999
                );
                check_rim_contacts(s);
                let dt = (s.entry_time() - s.approach_time()) / 500.;
                for scale in [0.955, 1., 1.045] {
                    for entering in [true, false] {
                        // Include the last pivot while the hands rise.
                        let mut previous = None::<(f32, [Vec3; 2])>;
                        for sample in 0..=650 {
                            let f = sample as f32 / 500.;
                            let time = s.approach_time() + (s.entry_time() - s.approach_time()) * f;
                            (s.elapsed, s.remaining) = if entering {
                                (time, total - time)
                            } else {
                                (total - time, time)
                            };
                            let mut pose = PlayerCc0Pose {
                                root_yaw: s.approach_yaw(),
                                ..default()
                            };
                            operate_scaled(&mut pose, s, scale);
                            let root = Quat::from_rotation_y(pose.root_yaw);
                            if sample == 0 {
                                assert!(pose.root_offset.distance(approach) < 0.001);
                                assert!((root * Vec3::Z).dot(on_floor) > 0.99999);
                            }
                            if sample == 500 {
                                assert!(pose.root_offset.distance(feet) < 0.001);
                            }
                            let mut grounded = false;
                            let mut ankles = [Vec3::ZERO; 2];
                            for right in [false, true] {
                                if (0.20..0.72).contains(&f) {
                                    let hand =
                                        root.inverse() * (pad(&pose, right) - pose.root_offset);
                                    assert!(
                                        (0.06..0.32).contains(&hand.z) && hand.y < 1.45,
                                        "{f} {hand:?}"
                                    );
                                }
                                if f < 0.64 {
                                    let upper = pose.upper_arm_dir[usize::from(right)];
                                    assert!(
                                        upper.y < -0.59,
                                        "elbow behind the shoulder during entry, {f} {upper:?}"
                                    );
                                }
                                let hand = root.inverse() * (pad(&pose, right) - pose.root_offset);
                                assert!(hand.z > 0.048, "palm behind the turn at {f}, {hand:?}");
                                let (joints, rot) = leg_chain(&pose, right);
                                let [hip, knee, ankle] =
                                    joints.map(|p| pose.root_offset + root * p * scale);
                                ankles[usize::from(right)] = ankle;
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
                            if let Some((yaw, feet)) = previous {
                                let omega = (lerp_angle(yaw, pose.root_yaw, 1.) - yaw).abs() / dt;
                                let speed =
                                    feet[0].distance(ankles[0]).min(feet[1].distance(ankles[1]))
                                        / dt;
                                assert!(omega < 9.2, "turned at {omega} rad/s at {f}");
                                assert!(speed < 0.08, "both ankles moving at {speed} m/s at {f}");
                            }
                            previous = Some((pose.root_yaw, ankles));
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

    // Sample a reversal at the real installation before the panel moves.
    // Follow the propagated joints, including both support changes.
    fn check_approach(mut station: StationPose) {
        let total = station.elapsed + station.remaining;
        let entry = station.entry_time();
        let mut previous = None::<([Vec3; 2], [Vec3; 2])>;
        let mut lifts = [0.; 2];
        for tick in 0..=54 {
            station.elapsed = entry * tick as f32 / 54.;
            station.remaining = total - station.elapsed;
            let mut p = PlayerCc0Pose {
                root_yaw: station.yaw + std::f32::consts::PI,
                ..default()
            };
            operate(&mut p, station);
            grounded_at_counter(&p, station, 1.);
            let facing = Quat::from_rotation_y(p.root_yaw);
            let ankles = [false, true].map(|right| {
                let ([_, _, ankle], _) = leg_chain(&p, right);
                p.root_offset + facing * ankle
            });
            if let Some((feet, arms)) = previous {
                let mut pinned = false;
                for i in 0..2 {
                    pinned |= feet[i].distance(ankles[i]) < 0.001;
                    lifts[i] = f32::max(lifts[i], ankles[i].y);
                    let angle = arms[i].angle_between(p.upper_arm_dir[i]);
                    assert!(angle < 0.16, "arm {i} snapped {angle} rad on frame {tick}");
                }
                assert!(pinned, "both feet sliding at {tick} for {station:?}");
            }
            previous = Some((ankles, p.upper_arm_dir));
        }
        assert!(lifts.into_iter().all(|y| y > 0.08));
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
            let pickup = station_pose(&w).expect("live drawer or icebox");
            check_approach(pickup);
            // The shopping fallback is a legitimate simulation hint, but
            // its right-hand reach must never compete with either grip.
            let kind = super::super::resolve_player_live_atomic_and_wash(&w).0;
            assert!(kind.is_some());
            let mut gait = super::super::Gait {
                fixture_event_atomic: kind,
                fixture_event_remaining_s: 3.,
                ..default()
            };
            let interaction = super::super::fittings::Interaction::routine(&w);
            let (active, _, _) = gait.gesture(&w, interaction.is_some(), 1. / 60.);
            assert!(active.is_none() && gait.fixture_event_atomic.is_none());
            let mut p = PlayerCc0Pose::default();
            interaction.unwrap().apply(&mut p);
            assert!(p.contact_driven);
            let mut sampled = [0; 2];
            let mut error = [0f32; 2];
            for _ in 0..29 {
                w.advance_time(WORLD_TICK / 10);
                let station = station_pose(&w).expect("live collection");
                assert_eq!(station.task, StationTask::Collect);
                for (index, scale) in [0.955, 1., 1.045].into_iter().enumerate() {
                    let mut pose = PlayerCc0Pose::default();
                    operate_scaled(&mut pose, station, scale);
                    grounded_at_counter(&pose, station, scale);
                    for (i, goal) in station.hands.into_iter().enumerate() {
                        if !station.pressing(i) {
                            continue;
                        }
                        sampled[i] += usize::from(index == 0);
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
                assert!(
                    super::super::active_routine_props(&w)
                        .iter()
                        .all(Option::is_none)
                );
                for scale in [0.955, 1., 1.045] {
                    let mut pose = PlayerCc0Pose::default();
                    operate_scaled(&mut pose, station, scale);
                    grounded_at_counter(&pose, station, scale);
                    if station.elapsed.min(station.remaining) < 0.66 {
                        continue;
                    }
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
            let sample = std::time::Duration::from_secs_f32(duration / 120.);
            let mut sweep = [(f32::INFINITY, f32::NEG_INFINITY); 2];
            for frame in 0..=120 {
                if frame == 120 {
                    // Observe release before exercising the live utility cut.
                    station.elapsed = duration;
                    station.remaining = 0.;
                } else if frame != 0 {
                    w.advance_time(sample);
                    station = station_pose(&w).expect("active fitting");
                }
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
                                let (head, axes) = head_frame(&pose);
                                let hand = Quat::from_rotation_y(-pose.root_yaw) * local;
                                let p = axes.inverse() * (hand - head);
                                assert!(
                                    (0.012..0.09).contains(&p.x.abs())
                                        && (0.045..0.15).contains(&p.y)
                                        && (0.055..0.13).contains(&p.z),
                                    "{name} {scale} pad missed the brow {p:?}"
                                );
                                let (lo, hi) = &mut sweep[arm];
                                *lo = lo.min(p.y);
                                *hi = hi.max(p.y);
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
            if task == StationTask::Shower {
                assert!(
                    sweep.into_iter().all(|(lo, hi)| hi - lo > 0.024),
                    "static hands {sweep:?}"
                );
            }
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
