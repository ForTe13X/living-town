//! Stand in the aisle and reach a specific unit of stock.
use super::super::shelf_reach::ShelfContact;
use super::{
    Bone, FORE, PlayerCc0Pose, UPPER, chest, delta, ease, elbow_to_pad, entry, hand_bind,
    head_frame, index_pad, raised_shoulder, skin, skin::Pinch, solve_toward, support,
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
    // Get the arm up before closing on a high shelf. Leave the clock
    // of a large turn alone so the feet have time to come around.
    let overhead = if hand.pinch.is_some() {
        ease((hand.grip.y - 1.44) / 0.25)
    } else {
        0.
    };
    let aligned = (pose.root_yaw - target.root_yaw).cos().max(0.);
    let advance = travel * (1. - 0.8 * overhead * aligned * (1. - travel));
    let boots = entry::step_to(pose, target.root_yaw, target.root_offset, advance);

    // Give the wrist longer to roll at full extension. Pull the hips
    // clear before folding the elbow. The retreat peaks two thirds of
    // the way in, with zero velocity at contact and at the hip.
    let stretch = overhead * ease((hand.grip.y - 1.86) / 0.11);
    let u = (travel / (1. - 0.21 * top - 0.025 * overhead + 0.085 * stretch)).min(1.);
    let step = ease(u + 0.4 * stretch * u * (1. - u));
    let start = 0.56 + 0.10 * overhead;
    let lean = ease((travel - start) / (1. - start));
    let retreat = overhead * (6.75 * travel * travel * (1. - travel)).powi(2);
    let old = pose.hips_delta_pos;
    pose.hips_delta_pos = old
        .lerp(target.hips_delta_pos, step)
        .with_z(old.z + (target.hips_delta_pos.z - old.z) * lean - 0.122 * retreat);
    pose.hips_delta_rot = pose.hips_delta_rot.slerp(Quat::IDENTITY, step);
    support(pose, boots);
    let blend = |a: &mut f32, b: f32| *a += (b - *a) * step;
    blend(&mut pose.torso_pitch, target.torso_pitch);
    pose.torso_pitch -= 0.018 * retreat;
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
    lift_arm(pose, &target, i, step, overhead);
    if let Some((opposite, carrying)) = hand.pinch {
        // Finish closing at contact. Keep pressure while carrying,
        // including when the elbow is already back at the hip.
        if carrying {
            pose.finger_splay[i] = target.finger_splay[i];
            pose.finger_curl[i] = target.finger_curl[i];
            pose.thumb_grip[i] = target.thumb_grip[i];
        }
        let start = wrist(&target, i);
        let current = wrist(pose, i);
        if carrying {
            follow_item(pose, i, current, travel);
        }
        let local = index_pad(&target, i == 1) + start.inverse() * opposite;
        pose.pinch = Some(Pinch {
            right: i == 1,
            thumb: oppose(i == 1, local),
            weight: if carrying {
                1.
            } else {
                ease((travel - 0.58) / 0.42)
            },
            transport: (current * start.inverse()).normalize(),
        });
    }
    pose.sim_posture = ActorPosture::ShopBrowse;
}

// Let the head leave the deck with a carried unit. Track the index
// pad in the head frame, not the stationary shelf target.
// The neck gives up part of the arc as the hand passes below the chest.
fn follow_item(pose: &mut PlayerCc0Pose, i: usize, wrist: Quat, travel: f32) {
    let weight = ease(travel / 0.40) * ease((1. - travel) / 0.36);
    if weight <= 0. {
        return;
    }
    let sign = if i == 0 { 1. } else { -1. };
    let (base, chest_axes) = chest(pose);
    let arm = raised_shoulder(sign, pose.clavicle_lift[i])
        + UPPER * pose.upper_arm_dir[i]
        + FORE * pose.forearm_dir[i];
    let mark = base
        + chest_axes * arm
        + Quat::from_rotation_y(-pose.root_yaw) * wrist * index_pad(pose, i == 1);
    let (pivot, head) = head_frame(pose);
    let toward = head.inverse() * (mark - pivot);
    let forward = toward.z.max(0.26);
    let yaw = toward.x.atan2(forward);
    let pitch = (-toward.y).atan2(forward.hypot(toward.x));
    let turn = |angle: f32, limit: f32| weight * angle * limit / angle.hypot(limit);
    pose.head_yaw = (pose.head_yaw + turn(yaw, 0.38)).clamp(-0.70, 0.70);
    pose.head_pitch = (pose.head_pitch + turn(pitch, 0.63)).clamp(-0.72, 0.70);
}

/// Solve the fully supported pose in the display's frame. Using an
/// intermediate shoulder position here changes the turn direction
/// near half a revolution and can send the wrist behind the shopper.
fn destination(hand: ShelfContact, top: f32) -> PlayerCc0Pose {
    let i = hand.arm;
    let sign = if i == 0 { 1. } else { -1. };
    let low = ease((1.07 - hand.grip.y) / 0.76);
    // Lead an overhead pinch with the shoulder. A fully extended
    // elbow has no spare bend to turn the fingertips over the edge.
    let high = if hand.pinch.is_some() {
        ease((hand.grip.y - 1.80) / 0.18)
    } else {
        0.
    };
    let squat = (0.99 - hand.grip.y).clamp(0., 0.63) * 0.87;
    let shift = Vec3::new(
        0.,
        -0.022 - 0.001 * top - squat,
        0.14 + 0.03 * top - 0.075 * low + 0.05 * high,
    );
    let mut pose = PlayerCc0Pose {
        hips_delta_pos: shift,
        torso_pitch: 0.38 + 0.44 * low - 0.16 * top + 0.12 * high,
        torso_yaw: -sign * (0.33 + 0.39 * top - 0.18 * high),
        torso_roll: sign * (0.21 * top - 0.1 * low),
        ..Default::default()
    };
    support(&mut pose, [Vec3::ZERO; 2]);
    pose.clavicle_lift[i] = 0.61 * top + 0.31 * high;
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
    if let Some((gap, _)) = hand.pinch {
        let low = ease((1.4 - hand.grip.y) / 0.48);
        let over = ease((hand.grip.y - 1.45) / 0.52);
        let thin = ease((0.060 + gap.y) / 0.040);
        pose.wrist_flex[i] = -0.584 - 0.09 * low + 0.66 * over - 0.08 * thin - 0.4 * high;
        pose.wrist_roll[i] = sign * (0.89 + 0.64 * low - 0.85 * over + 0.08 * high);
        pose.wrist_deviation[i] = -0.154 - 0.12 * low + 0.12 * over;
        pose.finger_curl[i] = 0.60 + 0.20 * low - 0.059 * over + 0.12 * thin;
    }
    let pole = if hand.pinch.is_some() {
        let over = ease((hand.grip.y - 1.67) / 0.28);
        Vec3::new(
            sign * (0.97 - 0.30 * over),
            -0.31 + 0.51 * over,
            -0.11 - 1.39 * top,
        )
    } else {
        Vec3::new(sign * 0.41, -1. + 2. * top, -0.11 - 1.39 * top)
    };
    let right = i == 1;
    // A smaller aperture needs a deeper hook, but rolling in too far
    // shortens the arm. Bound the curl by the available reach, then
    // correct it toward the useful thumb span (71 to 86 mm).
    let mut limit = 0.97_f32;
    for iteration in 0..=4 {
        let lower = elbow_to_pad(&pose, right);
        (pose.upper_arm_dir[i], pose.forearm_dir[i]) = solve_toward(span, lower, right, pole);
        let Some((gap, _)) = hand.pinch else { break };
        if iteration == 4 {
            break;
        }
        let end = index_pad(&pose, right) + wrist(&pose, i).inverse() * gap;
        let distance = end.distance(thumb_base(sign));
        let short = span.length() - UPPER - lower.length() + 0.003;
        let over = distance - distance.clamp(0.071, 0.086);
        if short <= 0. && over.abs() < 0.0003 {
            break;
        }
        if short > 0. {
            limit = limit.min((pose.finger_curl[i] - short * 7.8).max(0.26));
        }
        let change = over * 9.;
        pose.finger_curl[i] = (pose.finger_curl[i] + change.clamp(-0.17, 0.17)).clamp(0.26, limit);
    }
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

fn lift_arm(pose: &mut PlayerCc0Pose, target: &PlayerCc0Pose, i: usize, t: f32, overhead: f32) {
    let from = pose.upper_arm_dir[i];
    let fore = pose.forearm_dir[i];
    let to = target.upper_arm_dir[i];
    let end = target.forearm_dir[i];
    let start = arm_frame(from, fore);
    let finish = arm_frame(to, end);
    let mut axis = start.slerp(finish, t);
    if overhead > 0. {
        // Guide the elbow down and forward, then bring the forearm up
        // in front of the chest. The short arc alone swings the goods
        // sideways through the next standing cell.
        let inward = if i == 0 { -0.28 } else { 0.28 };
        let folded = arm_frame(
            Vec3::new(0., -2., 1.).normalize(),
            Vec3::new(inward, 1., 0.),
        );
        let guide = chest(pose).1.inverse() * folded;
        let through = start.slerp(guide, t).slerp(guide.slerp(finish, t), t);
        axis = axis.slerp(through, overhead);
    }
    let a = from.angle_between(fore);
    let b = to.angle_between(end);
    // Keep the hand close to the body through the middle of the lift.
    let fold = 0.67 + overhead * (0.05 - 0.16 * t);
    let bend = a + (b - a) * t + fold * 4. * t * (1. - t);
    pose.upper_arm_dir[i] = axis * Vec3::Y;
    pose.forearm_dir[i] = axis * Vec3::new(0., bend.cos(), bend.sin());
}

/// Wrist orientation in room axes. The same forearm twist and rest
/// orientation apply to the contact solve and to the animated bones.
fn wrist(pose: &PlayerCc0Pose, i: usize) -> Quat {
    let r = i == 1;
    let hand = if r { Bone::RHand } else { Bone::LHand };
    let (_, _, fore) = skin::aim_arm(
        r,
        pose.clavicle_lift[i],
        pose.upper_arm_dir[i],
        pose.forearm_dir[i],
    );
    (Quat::from_rotation_y(pose.root_yaw) * chest(pose).1 * fore * hand_bind(r) * delta(hand, pose))
        .normalize()
}

fn thumb_base(sign: f32) -> Vec3 {
    Vec3::new(0.002425 * sign, 0.038469, 0.025232)
}

/// Bring the thumb pad to the other side of the same piece. Solve
/// the two longer links in their natural plane, leaving a small bend
/// at the end. All offsets are in the CC0 rest hand's local metres.
fn oppose(r: bool, target: Vec3) -> [Quat; 3] {
    let sign = if r { -1. } else { 1. };
    let bind = |x, y: f32, z: f32, w| Quat::from_xyzw(x, sign * y, sign * z, w).normalize();
    let a = bind(0.242059, -0.266801, -0.518198, 0.775690);
    let b = bind(-0.027692, 0.183449, 0.197239, 0.962640);
    let c = bind(-0.158043, 0.017582, 0.027942, 0.986880);
    let joint = target - thumb_base(sign);
    let flex = Quat::from_rotation_x(-0.08) * Quat::from_rotation_z(-sign * 0.19);
    let first = 0.032057;
    let lower = Vec3::Y * 0.037443 + c * flex * Vec3::new(0., 0.020, -0.002);
    let second = lower.length();
    let reach = joint.length();
    let cosine =
        ((reach * reach - first * first - second * second) / (2. * first * second)).clamp(0.18, 1.);
    let rest = b * Quat::from_rotation_z(-sign * 0.37) * lower.normalize();
    let normal = rest.with_y(0.).normalize_or(Vec3::X * sign);
    let hinge = Vec3::Y * cosine + normal * (1. - cosine * cosine).sqrt();
    let middle = b.inverse()
        * Quat::from_rotation_arc(rest, hinge)
        * b
        * Quat::from_rotation_z(-sign * 0.37);
    let base = a * Quat::from_rotation_x(-0.21) * Quat::from_rotation_z(sign * 0.12);
    let tip = base * (Vec3::Y * first + hinge * second);
    let root =
        a.inverse() * Quat::from_rotation_arc(tip.normalize(), joint.normalize_or(Vec3::Y)) * base;
    [root.normalize(), middle.normalize(), flex]
}

#[cfg(test)]
impl crate::explorer_figure::ShelfReach {
    /// Replay a take from the shelf into a relaxed hand using the skin's
    /// actual index pad. The return stroke traverses the same path.
    pub(crate) fn withdraw(
        target: crate::assembly_view::ShelfTarget,
    ) -> impl Iterator<Item = (Vec3, Quat)> {
        use crate::character_cast::rig_test::Rig;
        let rig = Rig::load("cc0_human_v3_sculpt_lod0");
        let gap = target.article.unwrap().opposition().unwrap();
        (0..=48).map(move |sample| {
            let start = *ShelfContact::HOLD.end();
            let phase = start + (1. - start) * (sample as f32 / 48.);
            let mut hand = ShelfContact::at(target.point, Vec3::Z, phase);
            hand.pinch = Some((gap, true));
            let i = hand.arm;
            let relaxed = super::super::footing::SwingCycle::default().free_arm(i == 1, 0.245);
            let mut pose = PlayerCc0Pose::default();
            pose.upper_arm_dir[i] = relaxed.upper;
            pose.forearm_dir[i] = relaxed.lower;
            pose.wrist_flex[i] = relaxed.wrist;
            pose.wrist_roll[i] = relaxed.roll;
            reach_unit(&mut pose, hand);
            let bones =
                rig.evaluate(|role| skin::evaluate_player_cc0_bone_char_rot(role, &pose, 0.));
            let name = if i == 0 { "L_Index3" } else { "R_Index3" };
            let pad = rig.frame(&bones, name).transform_point3(Vec3::Y * 0.018);
            (
                pose.root_offset + Quat::from_rotation_y(pose.root_yaw) * pad,
                pose.pinch.unwrap().transport,
            )
        })
    }
}

#[cfg(test)]
#[test]
fn a_pinch_closes_on_both_faces_and_turns_with_the_wrist() {
    use crate::character_cast::rig_test::Rig;
    let rig = Rig::load("cc0_human_v3_sculpt_lod0");
    let mut slip = 0f32;
    let mut reach = 0f32;
    for turn in 0..4 {
        let frame = Quat::from_rotation_y(turn as f32 * std::f32::consts::FRAC_PI_2);
        for x in [-0.30, -0.14, 0.08, 0.28] {
            for (y, z) in [
                (0.36, 0.64),
                (0.85, 0.88),
                (1.18, 0.8),
                (1.36, 0.86),
                (1.54, 0.83),
                (1.72, 0.87),
                (1.91, 0.89),
                (1.94, 0.9),
                (1.96, 0.89),
                (2.00, 0.90),
            ] {
                for height in [0.012, 0.033, 0.043] {
                    let gap = frame * Vec3::new(0., -height, -(height * 0.5_f32).max(0.011));
                    for phase in [0.03, 0.18, 0.44, 0.72, 0.79, 0.87, 0.98] {
                        let mut hand =
                            ShelfContact::at(frame * Vec3::new(x, y, z), frame * Vec3::Z, phase);
                        hand.pinch = Some((gap, true));
                        let mut pose = PlayerCc0Pose::default();
                        reach_unit(&mut pose, hand);
                        let palette =
                            rig.evaluate(|r| skin::evaluate_player_cc0_bone_char_rot(r, &pose, 0.));
                        let at = |name, point| {
                            pose.root_offset
                                + Quat::from_rotation_y(pose.root_yaw)
                                    * rig.frame(&palette, name).transform_point3(point)
                        };
                        let (finger, thumb) = if hand.arm == 0 {
                            ("L_Index3", "L_Thumb3")
                        } else {
                            ("R_Index3", "R_Thumb3")
                        };
                        let a = at(finger, Vec3::Y * 0.018);
                        let b = at(thumb, Vec3::new(0., 0.020, -0.002));
                        assert!(a.is_finite() && b.is_finite());
                        if y > 1.80 && phase == 0.79 {
                            // Compare the same hand path without stock. Aim at
                            // the index marker from the exported skeleton.
                            let mut empty = PlayerCc0Pose::default();
                            hand.pinch = Some((gap, false));
                            reach_unit(&mut empty, hand);
                            let miss = |p: &PlayerCc0Pose| {
                                let (origin, axes) = head_frame(p);
                                let goal = Quat::from_rotation_y(-p.root_yaw) * (a - p.root_offset);
                                (axes * Vec3::Z).angle_between(goal - origin)
                            };
                            assert!(
                                miss(&pose) < miss(&empty),
                                "y {y} x {x} angles {} {}",
                                miss(&pose),
                                miss(&empty)
                            );
                        }
                        let swing = pose.pinch.unwrap().transport;
                        if hand.pressing() {
                            reach = reach.max(a.distance(hand.grip));
                            assert!(swing.w.abs() > 0.99999);
                        }
                        slip = slip.max(b.distance(a + swing * gap));
                    }
                }
            }
        }
    }
    assert!(
        reach < 0.005 && slip < 0.005,
        "index to shelf {reach}, opposed thumb to item {slip}"
    );
}
