//! Stand in the aisle and reach a specific unit of stock.
use super::super::shelf_reach::ShelfContact;
use super::{
    PlayerCc0Pose, chest, ease, elbow_to_pad, entry, raised_shoulder, solve_toward, support,
};
use bevy::prelude::*;
use sandbox_world::site_cast_sim::ActorPosture;

pub(in crate::explorer_figure) fn reach_unit(pose: &mut PlayerCc0Pose, hand: ShelfContact) {
    let i = hand.arm;
    let travel = hand.engagement();
    let top = ease((hand.grip.y - 1.34) / 0.39);
    let target = destination(hand, top);
    // Step back facing the stock. The approach bearing belongs only
    // to the turn in, and is irrelevant once the hand has landed.
    if hand.phase > *ShelfContact::HOLD.end() {
        pose.root_yaw = target.root_yaw;
    }
    let boots = entry::step_to(pose, target.root_yaw, target.root_offset, travel);

    // Lift past the lip before leaning forward. On the way out the
    // knuckles withdraw before the elbow drops.
    let step = ease(travel / (1. - 0.21 * top));
    let lean = ease((travel - 0.56) / 0.44);
    let old = pose.hips_delta_pos;
    pose.hips_delta_pos = old
        .lerp(target.hips_delta_pos, step)
        .with_z(old.z + (target.hips_delta_pos.z - old.z) * lean);
    pose.hips_delta_rot = pose.hips_delta_rot.slerp(Quat::IDENTITY, step);
    support(pose, boots);
    let blend = |a: &mut f32, b: f32| *a += (b - *a) * step;
    blend(&mut pose.torso_pitch, target.torso_pitch);
    blend(&mut pose.torso_yaw, target.torso_yaw);
    blend(&mut pose.torso_roll, target.torso_roll);
    blend(&mut pose.head_pitch, target.head_pitch);
    blend(&mut pose.head_yaw, target.head_yaw);
    blend(&mut pose.head_roll, target.head_roll);
    blend(&mut pose.clavicle_lift[i], target.clavicle_lift[i]);
    pose.chest_breath *= 1. - step;
    blend(&mut pose.wrist_flex[i], target.wrist_flex[i]);
    blend(&mut pose.wrist_roll[i], target.wrist_roll[i]);
    blend(&mut pose.wrist_deviation[i], target.wrist_deviation[i]);
    blend(&mut pose.finger_splay[i], target.finger_splay[i]);
    blend(&mut pose.thumb_grip[i], target.thumb_grip[i]);
    blend(&mut pose.finger_curl[i], target.finger_curl[i]);
    lift_arm(pose, &target, i, step);
    pose.sim_posture = ActorPosture::ShopBrowse;
}

/// Solve the fully supported pose in the display's frame. Using an
/// intermediate shoulder position here changes the turn direction
/// near half a revolution and can send the wrist behind the shopper.
fn destination(hand: ShelfContact, top: f32) -> PlayerCc0Pose {
    let i = hand.arm;
    let sign = if i == 0 { 1. } else { -1. };
    let low = ease((1.07 - hand.grip.y) / 0.76);
    let squat = (0.99 - hand.grip.y).clamp(0., 0.63) * 0.87;
    let shift = Vec3::new(
        0.,
        -0.022 - 0.001 * top - squat,
        0.14 + 0.03 * top - 0.075 * low,
    );
    let mut pose = PlayerCc0Pose {
        hips_delta_pos: shift,
        torso_pitch: 0.38 + 0.44 * low - 0.16 * top,
        torso_yaw: -sign * (0.33 + 0.39 * top),
        torso_roll: sign * (0.21 * top - 0.1 * low),
        ..Default::default()
    };
    support(&mut pose, [Vec3::ZERO; 2]);
    pose.clavicle_lift[i] = 0.61 * top;
    let (chest, turn) = chest(&pose);
    let shoulder = chest + turn * raised_shoulder(sign, pose.clavicle_lift[i]);
    let d = hand.grip.x.hypot(hand.grip.z);
    let bias = (shoulder.x / d.max(0.01)).clamp(-0.25, 0.25).asin();
    let yaw = hand.grip.x.atan2(hand.grip.z) - bias;
    pose.root_yaw = yaw;
    let axes = Quat::from_rotation_y(pose.root_yaw);
    let delta = axes.inverse() * hand.grip - shoulder;
    // Move only as far as needed within the standing cell. The foot
    // outlines extend another 21 cm in front of the ankle.
    let depth = (0.586_f32.powi(2) - delta.x * delta.x - delta.y * delta.y)
        .max(0.045)
        .sqrt();
    let advance = (delta.z - depth).clamp(0., 0.28);
    pose.root_offset = axes * Vec3::Z * advance;
    let local = axes.inverse() * (hand.grip - pose.root_offset);
    let gaze = local - Vec3::new(0., 1.57 - squat, 0.14);
    let pitch = (-gaze.y).atan2(gaze.x.hypot(gaze.z));
    pose.head_pitch = (pitch - pose.torso_pitch).clamp(-0.72, 0.7);
    pose.head_yaw = (gaze.x.atan2(gaze.z) - pose.torso_yaw).clamp(-0.7, 0.7);
    pose.head_roll = -pose.torso_roll;
    let span = turn.inverse() * (local - shoulder);
    // Fold the wrist over a high deck only if there is room to
    // bend the elbow. At full extension this shortens the reach.
    let fold = top * (1. - ease((span.length() - 0.592) / 0.032));
    pose.wrist_flex[i] = -0.12 + 0.56 * fold;
    pose.wrist_roll[i] = sign * (0.36 + 0.04 * fold);
    pose.wrist_deviation[i] = 0.16 * fold;
    pose.finger_curl[i] = 0.28;
    pose.thumb_grip[i] = 0.61;
    let pole = Vec3::new(sign * 0.41, -1. + 2. * top, -0.11 - 1.39 * top);
    (pose.upper_arm_dir[i], pose.forearm_dir[i]) =
        solve_toward(span, elbow_to_pad(&pose, i == 1), i == 1, pole);
    // The live stance will apply the support limit once to this intent.
    pose.hips_delta_pos = shift;
    pose
}

// Interpolate the plane of the arm and the elbow angle separately.
// Blending two nearly opposite directions through zero snaps the
// forearm across the shoulder and can invert the wrist.
fn arm_frame(upper: Vec3, fore: Vec3) -> Quat {
    let normal = upper.cross(fore).try_normalize().unwrap_or_else(|| {
        upper
            .cross(Vec3::Z)
            .normalize_or(upper.any_orthonormal_vector())
    });
    Quat::from_mat3(&Mat3::from_cols(normal, upper, normal.cross(upper))).normalize()
}

fn lift_arm(pose: &mut PlayerCc0Pose, target: &PlayerCc0Pose, i: usize, t: f32) {
    let from = pose.upper_arm_dir[i];
    let fore = pose.forearm_dir[i];
    let to = target.upper_arm_dir[i];
    let end = target.forearm_dir[i];
    let start = arm_frame(from, fore);
    let finish = arm_frame(to, end);
    let axis = start.slerp(finish, t);
    let a = from.angle_between(fore);
    let b = to.angle_between(end);
    // Keep the hand close to the body through the middle of the lift.
    let bend = a + (b - a) * t + 0.67 * 4. * t * (1. - t);
    pose.upper_arm_dir[i] = axis * Vec3::Y;
    pose.forearm_dir[i] = axis * Vec3::new(0., bend.cos(), bend.sin());
}
