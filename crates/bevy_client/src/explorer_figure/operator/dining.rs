//! The left hand steadies the rim. The right index pad follows the
//! projected grip from plate to mouth, using the same solver as a stove.
use super::*;
use crate::assembly_view::Eating;

/// Offset from the seated hips to the bowl at the top of a bite. Compute
/// this once from the same posture and joint chain used by both diners.
pub(crate) fn bite_offset() -> Vec3 {
    static OFFSET: std::sync::LazyLock<Vec3> = std::sync::LazyLock::new(|| {
        let mut pose = PlayerCc0Pose {
            is_seated: true,
            ..default()
        };
        lean_over_dish(&mut pose, 1., 1.);
        head_point(&pose, Vec3::new(0., -0.036, 0.09)) - SPINE[0] + Vec3::Z * 0.002
    });
    *OFFSET
}

fn lean_over_dish(pose: &mut PlayerCc0Pose, lift: f32, weight: f32) {
    let lean = 0.144 - 0.046 * lift;
    pose.torso_pitch += (lean - pose.torso_pitch) * weight;
    pose.torso_roll *= 1. - weight;
    pose.torso_yaw *= 1. - weight;
    pose.head_pitch += (0.39 - 0.29 * lift - pose.head_pitch) * weight;
    pose.head_yaw += (-0.066 + 0.051 * lift - pose.head_yaw) * weight;
    pose.head_roll *= 1. - weight;
    pose.chest_breath *= 1. - weight;
}

pub(in crate::explorer_figure) fn dine(pose: &mut PlayerCc0Pose, job: Eating, height: f32) {
    let weight = job.reach;
    let lift = job.lift;
    lean_over_dish(pose, lift, weight);
    let (origin, axes) = chest(pose);
    let facing = Quat::from_rotation_y(-pose.root_yaw);
    for (i, pad) in job.hands.into_iter().enumerate() {
        let sign = if i == 0 { 1. } else { -1. };
        let goal = facing * (pad - pose.root_offset) / height;
        let span = axes.inverse() * (goal - origin) - shoulder(sign);
        let (flex, roll, curl, thumb) = if i == 0 {
            (-0.21, 0.43, 0.25, 0.32)
        } else {
            (-0.15 + 0.17 * lift, 0.58 + 0.28 * lift, 0.63, 0.58)
        };
        pose.clavicle_lift[i] *= 1. - weight;
        pose.wrist_flex[i] += (flex - pose.wrist_flex[i]) * weight;
        pose.wrist_roll[i] += (sign * roll - pose.wrist_roll[i]) * weight;
        pose.finger_curl[i] += (curl - pose.finger_curl[i]) * weight;
        pose.thumb_grip[i] += (thumb - pose.thumb_grip[i]) * weight;
        aim_pad(pose, i, span, weight);
    }
}
