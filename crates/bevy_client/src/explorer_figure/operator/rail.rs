//! A gliding support on an inclined handrail. Solve the middle of
//! the curled hand and leave the other arm free to counter the step.
use super::*;
use crate::{assembly_view::stairwell::Contact, character_cast::wrist_rotation};

/// Rail centre in the posed hand, between the thenar pad and the
/// middle knuckle. The hand keeps a light grip around the top edge.
pub(crate) fn grip_center(right: bool) -> Vec3 {
    Vec3::new(if right { -0.041 } else { 0.041 }, 0.085, -0.002)
}

pub(in crate::explorer_figure) fn brace(pose: &mut PlayerCc0Pose, contact: Contact) {
    let i = contact.hand;
    let right = i == 1;
    let sign = if right { -1. } else { 1. };
    let (origin, axes) = chest(pose);
    let local = Quat::from_rotation_y(-pose.root_yaw);
    let target = local * (contact.point - pose.root_offset);
    let span = axes.inverse() * (target - origin) - raised_shoulder(sign, pose.clavicle_lift[i]);
    let along = contact.forward;
    let top = (Vec3::NEG_Y + along * along.y).normalize_or(Vec3::NEG_Y);
    let normal = axes.inverse() * (local * top) * sign;
    let bind = hand_bind(right);
    // Let the upper arm hang under the shoulder when reaching up.
    // A rail that turns in towards the chest needs extra clearance
    // at the ribs. Follow a steep rail forward as the hand rises.
    let pole = if along.y > 0. {
        let inward = (0.19 - sign * span.x).max(0.);
        Vec3::new(
            sign * (0.12 + 1.5 * inward),
            -1.,
            (1.75 * span.y - 0.35).max(-0.55),
        )
    } else {
        // Downhill the hand is beside the hip. Route the elbow
        // behind the body to leave the supporting knee free.
        Vec3::new(sign * 0.56, -0.44, -1.)
    };
    let solve = |w: Vec3| {
        let wrist = bind * wrist_rotation(right, w.x, w.y, w.z);
        let lower = Vec3::Y * FORE + wrist * grip_center(right);
        solve_toward(span, lower, right, pole)
    };

    // Turning the wrist changes the length and direction of the
    // elbow-to-rail link. Alternate pronation and the two-bone solve.
    let mut wrist = Vec3::new(-0.23, sign * 1.24, -0.12);
    for _ in 0..3 {
        let (upper, fore) = solve(wrist);
        let (_, _, frame) = skin::aim_arm(right, pose.clavicle_lift[i], upper, fore);
        let down = (frame * bind).inverse() * normal;
        wrist.x = (-sign * down.y.atan2(down.x.max(0.3))).clamp(-0.57, 0.47);
        wrist.y = (-down.z).clamp(-1., 1.).asin().clamp(-1.45, 1.45);
    }
    let (upper, fore) = solve(wrist);
    let weight = contact.weight;
    pose.upper_arm_dir[i] = pose.upper_arm_dir[i]
        .lerp(upper, weight)
        .normalize_or(upper);
    pose.forearm_dir[i] = pose.forearm_dir[i].lerp(fore, weight).normalize_or(fore);
    let blend = |v: &mut f32, to: f32| *v += (to - *v) * weight;
    blend(&mut pose.wrist_flex[i], wrist.x);
    blend(&mut pose.wrist_roll[i], wrist.y);
    blend(&mut pose.wrist_deviation[i], wrist.z);
    blend(&mut pose.finger_curl[i], 0.54);
    blend(&mut pose.finger_splay[i], 1.);
    blend(&mut pose.thumb_grip[i], 0.57);
}

#[test]
fn the_palm_rides_the_rail_with_either_arm_on_both_skins() {
    use crate::character_cast::rig_test::Rig;
    for mesh in ["cc0_human_v3_sculpt_lod0", "cc0_human_v3_sculpt_lod1"] {
        let rig = Rig::load(mesh);
        for (hand, name) in ["L_Hand", "R_Hand"].into_iter().enumerate() {
            let right = hand == 1;
            let sign = if right { -1. } else { 1. };
            for (x, y, z, rise) in [
                (0.42, 1.08, 0.29, 0.85),
                (0.42, 1.23, 0.29, 0.94),
                (0.42, 0.89, 0.035, -0.85),
                (0.25, 1., 0.27, 0.74),
                (0.25, 0.82, 0.035, -0.74),
            ] {
                let mut pose = PlayerCc0Pose {
                    root_yaw: 0.72,
                    root_offset: Vec3::new(0.013, 0., -0.006),
                    ..Default::default()
                };
                let other = pose.upper_arm_dir[1 - hand];
                let world = Quat::from_rotation_y(pose.root_yaw);
                let point = world * Vec3::new(sign * x, y, z);
                brace(
                    &mut pose,
                    Contact {
                        point,
                        hand,
                        forward: world * Vec3::new(0., rise, 1.).normalize(),
                        weight: 1.,
                    },
                );
                let skin = rig.evaluate(|r| skin::evaluate_player_cc0_bone_char_rot(r, &pose, 0.));
                let palm = rig.frame(&skin, name).transform_point3(grip_center(right));
                let err = point.distance(pose.root_offset + world * palm);
                assert!(err < 0.001, "{name} {mesh} at {point} off by {err}m");
                if rise > 0. {
                    let joint = rig.point(&skin, if right { "R_Forearm" } else { "L_Forearm" });
                    let shoulder =
                        rig.point(&skin, if right { "R_UpperArm" } else { "L_UpperArm" });
                    assert!(
                        joint.x * sign > 0.20 && joint.y < shoulder.y - 0.18,
                        "{mesh} {name} at {point}: elbow {joint}"
                    );
                }
                assert_eq!(pose.upper_arm_dir[1 - hand], other);
            }
        }
    }
}
