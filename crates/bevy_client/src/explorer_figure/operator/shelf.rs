//! Draw the reaching shoulder toward a real unit. Select a stance from
//! the target and the index pad's reach, irrespective of the furniture.
use super::super::{footing, shelf_reach::ShelfContact};
use super::{PlayerCc0Pose, aim_pad, chest, ease, lerp_angle, raised_shoulder};
use bevy::prelude::*;
use sandbox_world::site_cast_sim::ActorPosture;

pub(in crate::explorer_figure) fn reach_unit(pose: &mut PlayerCc0Pose, hand: ShelfContact) {
    let travel = hand.engagement();
    let step = ease(travel / 0.93);
    let reach = ease((travel - 0.08) / 0.92);
    let i = hand.arm;
    let sign = if i == 0 { 1. } else { -1. };
    let low = ease((1.07 - hand.grip.y) / 0.76);
    let high = ease((hand.grip.y - 1.35) / 0.46);
    let squat = (0.99 - hand.grip.y).clamp(0., 0.63) * 0.87;
    let shift = Vec3::new(
        0.,
        -0.022 - 0.001 * high - squat,
        0.14 + 0.03 * high - 0.075 * low,
    );
    pose.hips_delta_pos = pose.hips_delta_pos.lerp(shift, step);
    pose.hips_delta_rot = pose.hips_delta_rot.slerp(Quat::IDENTITY, step);
    pose.torso_pitch += (0.38 + 0.44 * low - 0.16 * high - pose.torso_pitch) * step;
    pose.torso_yaw += (-sign * (0.33 + 0.39 * high) - pose.torso_yaw) * step;
    pose.torso_roll += (sign * (0.21 * high - 0.10 * low) - pose.torso_roll) * step;
    pose.chest_breath *= 1. - step;
    let (chest, turn) = chest(pose);
    pose.clavicle_lift[i] += (0.34 * high - pose.clavicle_lift[i]) * step;
    let shoulder = chest + turn * raised_shoulder(sign, pose.clavicle_lift[i]);
    let d = hand.grip.x.hypot(hand.grip.z);
    let bias = (shoulder.x / d.max(0.01)).clamp(-0.25, 0.25).asin();
    let yaw = hand.grip.x.atan2(hand.grip.z) - bias;
    pose.root_yaw = lerp_angle(pose.root_yaw, yaw, step);
    let axes = Quat::from_rotation_y(pose.root_yaw);
    let delta = axes.inverse() * hand.grip - shoulder;
    // Move only as far as needed within the standing cell. The foot
    // outlines extend another 21 cm in front of the ankle.
    let depth = (0.586_f32.powi(2) - delta.x * delta.x - delta.y * delta.y)
        .max(0.045)
        .sqrt();
    let advance = (delta.z - depth).clamp(0., 0.28);
    pose.root_offset = pose.root_offset.lerp(axes * Vec3::Z * advance, step);
    let plant = footing::plant(pose.hips_delta_pos);
    let swing = (step * std::f32::consts::TAU).sin() * (advance / 0.28);
    for (leg, joints) in pose.legs.iter_mut().enumerate() {
        for (joint, target) in joints.iter_mut().zip(plant) {
            *joint += (target - *joint) * step;
        }
        pose.world_ankle_dorsi[leg] *= 1. - step;
        let lift = (if leg == i { swing } else { -swing }).max(0.);
        joints[0] += lift * 0.24;
        joints[1] += lift * 0.42;
    }
    let local = axes.inverse() * (hand.grip - pose.root_offset);
    let gaze = local - Vec3::new(0., 1.57 - squat, 0.14);
    let pitch = (-gaze.y).atan2(gaze.x.hypot(gaze.z));
    pose.head_pitch += ((pitch - pose.torso_pitch).clamp(-0.72, 0.7) - pose.head_pitch) * step;
    pose.head_yaw +=
        ((gaze.x.atan2(gaze.z) - pose.torso_yaw).clamp(-0.7, 0.7) - pose.head_yaw) * step;
    pose.head_roll += (-pose.torso_roll - pose.head_roll) * step;
    pose.wrist_flex[i] += (-0.12 - pose.wrist_flex[i]) * reach;
    pose.wrist_roll[i] += (sign * 0.36 - pose.wrist_roll[i]) * reach;
    pose.finger_curl[i] += (0.28 - pose.finger_curl[i]) * reach;
    pose.thumb_grip[i] += (0.61 - pose.thumb_grip[i]) * reach;
    aim_pad(pose, i, turn.inverse() * (local - shoulder), reach);
    pose.sim_posture = ActorPosture::ShopBrowse;
}
