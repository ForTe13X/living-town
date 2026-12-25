//! A pair in the existing scene, addressed by resident ID. The transaction has
//! already resolved in Sandbox. These systems change only the sampled poses.
use super::{
    ActorPosture, LivingResidentActorRoot, PlayerCastActorRoot, SimCastActor, SocialActingBridge,
};
use crate::{
    Expedition,
    shop_encounter::{Exchange, Facing, RELEASE, TOUCH, smooth, window},
};
use bevy::prelude::*;

#[path = "shop_bag.rs"]
pub(super) mod bag;
#[path = "shop_eyes.rs"]
mod fixation;
#[path = "shop_gesture.rs"]
mod gesture;
#[path = "shop_hands.rs"]
mod hands;
#[path = "shop_pickup.rs"]
pub(super) mod pickup;
use hands::{Digits, Support};

pub(super) fn handle_basis() -> Quat {
    Digits::handle_basis()
}

pub(super) fn opening_basis() -> Quat {
    Digits::opening_basis()
}

#[derive(Clone, Copy)]
struct Pair {
    player: Entity,
    partner: Entity,
    a: Vec3,
    b: Vec3,
    axis: Vec3,
}

impl Pair {
    fn from_roots(player: (Entity, Vec3), subject: (Entity, Vec3)) -> Option<Self> {
        let a = player.1;
        let b = subject.1;
        let axis = (b - a).with_y(0.0);
        if !(0.48..=1.48).contains(&axis.length()) || (b.y - a.y).abs() > 0.48 {
            return None;
        }
        Some(Self {
            player: player.0,
            partner: subject.0,
            a,
            b,
            axis: axis.normalize(),
        })
    }
}

/// Find a work surface in front of the clerk on this floor. A casual
/// look down at it should yield to a person in the line of sight.
pub(super) fn service_glance(
    eye: Vec3,
    local: Quat,
    surfaces: &[super::FurnAffordanceSDF],
    phase: f32,
) -> Option<Vec2> {
    let to = surfaces
        .iter()
        .filter(|s| matches!(s.kind, super::FurnKind::Counter | super::FurnKind::Desk))
        .map(|s| local * (Vec3::from_array(s.gaze_focus) - eye))
        .filter(|v| v.z > 0.31 && v.z < 1.48 && v.x.abs() < 0.69 && (-1.13..-0.24).contains(&v.y))
        .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))?;
    // Hold a point, then flick across the work surface, looking up
    // between tasks. Settle each joint through the normal gaze rig.
    let t = phase.rem_euclid(5.4);
    let down = window(t, 0.24, 0.68, 3.68, 4.23);
    let glance = smooth(t, 1.26, 1.38) - smooth(t, 2.71, 2.88);
    let yaw = (to.x + 0.21 * glance - 0.075).atan2(to.z);
    let pitch = to.y.atan2(to.x.hypot(to.z));
    Some(Vec2::new(yaw.clamp(-0.49, 0.49), pitch.max(-0.33)) * down)
}

fn current(exp: Option<&Expedition>) -> Option<&Exchange> {
    let exp = exp.filter(|e| e.is_archviz() && e.ordinary_play && e.proc_interior.is_none())?;
    exp.bread.beat.as_ref()
}

#[derive(Resource, Default)]
pub(super) struct Stage {
    pair: Option<Pair>,
    pickup: Option<pickup::Pickup>,
}

/// Select the two subjects by origin, never by ECS iteration order. Animation
/// continues on the same actors. The resident can return to work on release.
#[allow(clippy::type_complexity)]
pub(super) fn block_pair(
    time: Res<Time>,
    exp: Option<Res<Expedition>>,
    mut stage: ResMut<Stage>,
    mut roots: Query<(
        Entity,
        &mut Transform,
        &mut SimCastActor,
        Option<&LivingResidentActorRoot>,
        Has<PlayerCastActorRoot>,
        &Visibility,
    )>,
) {
    stage.pair = None;
    stage.pickup = None;
    let Some(e) = exp.as_deref() else { return };
    let Some(beat) = Facing::sample(e) else {
        if e.shelf_reach.is_some()
            && let Some((player, mut tf, mut actor, _, _, _)) = roots.iter_mut().find(|r| r.4)
            && let Some(p) = pickup::Pickup::sample(e, player)
        {
            stage.pickup = Some(p);
            let target = p.dir.x.atan2(p.dir.z);
            actor.smoothed_yaw_rad += super::shortest_angle_delta(actor.smoothed_yaw_rad, target)
                * p.turn_fraction(time.delta_secs());
            tf.rotation = Quat::from_rotation_y(actor.smoothed_yaw_rad);
            actor.desired_held_prop = super::ActorHeldProp::None;
            actor.desired_posture = ActorPosture::IdleRelaxed;
        }
        return;
    };
    let Some((player, tf, _, _, _, _)) = roots.iter().find(|r| r.4) else {
        return;
    };
    let a = (player, tf.translation);
    let Some((partner, tf, actor, _, _, _)) = roots
        .iter()
        .find(|r| r.3.is_some_and(|tag| tag.0 == beat.id) && *r.5 != Visibility::Hidden)
    else {
        return;
    };
    if matches!(
        actor.desired_posture,
        ActorPosture::SitTable | ActorPosture::SitReading
    ) {
        return;
    }
    let Some(pair) = Pair::from_roots(a, (partner, tf.translation)) else {
        return;
    };
    stage.pair = Some(pair);
    for (e, dir) in [(player, pair.axis), (partner, -pair.axis)] {
        let Ok((_, mut tf, mut actor, _, _, _)) = roots.get_mut(e) else {
            continue;
        };
        let heading = dir.x.atan2(dir.z);
        if !beat.active && e == player {
            continue;
        }
        if e == player {
            // Finish the walking turn into the conversation. Carry this
            // heading into free play instead of unwinding the last step.
            let remaining =
                super::shortest_angle_delta(heading, actor.smoothed_yaw_rad).clamp(-0.89, 0.89);
            actor.smoothed_yaw_rad = heading + remaining * (1. - beat.body());
            actor.yaw_vel_rad_s = 0.;
            tf.rotation = Quat::from_rotation_y(actor.smoothed_yaw_rad);
        } else {
            tf.rotation = tf
                .rotation
                .slerp(Quat::from_rotation_y(heading), beat.body());
        }
        if beat.offer.is_some() || exp.as_deref().is_some_and(|e| e.visit.hold().is_some()) {
            actor.desired_held_prop = super::ActorHeldProp::None;
        }
        if beat.elapsed > 0.18 && actor.move_speed_mps < 1.2 {
            actor.desired_posture = ActorPosture::IdleRelaxed;
        }
    }
}

pub(super) fn direct_attention(
    exp: Option<Res<Expedition>>,
    stage: Res<Stage>,
    mut social: ResMut<SocialActingBridge>,
    actors: Query<(&SimCastActor, &Transform)>,
) {
    if let Some(p) = stage.pickup {
        // Pickup aims after the spine and grip have been placed.
        // Let the standard additive glance settle out in the meantime.
        *social.attention.entry(p.player).or_default() = default();
        return;
    }
    let (Some(b), Some(pair)) = (exp.as_deref().and_then(Facing::sample), stage.pair) else {
        return;
    };
    let eye = |entity| {
        actors
            .get(entity)
            .ok()
            .map(|(actor, tf)| super::acting_eye_position(actor, &GlobalTransform::from(*tf)))
    };
    let (Some(a), Some(c)) = (eye(pair.player), eye(pair.partner)) else {
        return;
    };
    for (id, look, subject) in [(pair.player, c - a, false), (pair.partner, a - c, true)] {
        if !subject && !b.active {
            continue;
        }
        let Ok((_, tf)) = actors.get(id) else {
            continue;
        };
        let relative = tf.rotation.inverse() * look;
        let angles = crate::character_gaze::sight_angles(relative);
        let mut pose = crate::character_gaze::attention(angles, false, 0.0);
        // Release an upward sight line to a taller giver while weighing
        // the loaf. Keeping the face target here counteracts the bow.
        if subject && let Some(offer) = b.offer {
            pose.head.y -= pose.head.y.max(0.) * offer.weighing();
        }
        let response = b.performance(subject);
        pose.head =
            (pose.head + response.head).clamp(Vec2::new(-0.42, -0.28), Vec2::new(0.42, 0.23));
        pose.eyes =
            (pose.eyes + response.eyes).clamp(Vec2::new(-0.26, -0.18), Vec2::new(0.26, 0.16));
        let base = social.attention.entry(id).or_default();
        base.head = base.head.lerp(pose.head, b.body());
        base.eyes = base.eyes.lerp(pose.eyes, b.body());
    }
}

/// Solve the wrist and elbow in metres using this actor's sampled limb lengths.
/// The pole is an elbow direction. Never stretch a bone to reach a bad target.
fn elbow_pose(
    shoulder: Vec3,
    goal: Vec3,
    pole: Vec3,
    upper: f32,
    lower: f32,
) -> Option<(Vec3, Vec3)> {
    if !upper.is_finite() || !lower.is_finite() || upper.min(lower) < 0.05 {
        return None;
    }
    let span = goal - shoulder;
    let axis = span.try_normalize()?;
    let distance = span
        .length()
        .clamp((upper - lower).abs() + 0.005, upper + lower - 0.003);
    let along = (upper * upper - lower * lower + distance * distance) / (2.0 * distance);
    let height = (upper * upper - along * along).max(0.0).sqrt();
    let bend = (pole - axis * pole.dot(axis)).try_normalize()?;
    Some((
        shoulder + axis * along + bend * height,
        shoulder + axis * distance,
    ))
}

#[derive(Clone, Copy, Default)]
struct Limb {
    // Upper arm, forearm, wrist, finger group (`Middle1` on CC0 v3) and thumb (`Thumb1` on CC0 v3).
    bones: [Option<Entity>; 5],
    // Additional articulated CC0 v3 proximal finger joints (`Index1`, `Ring1`, `Pinky1`).
    extra_fingers: [Option<Entity>; 3],
}

impl Limb {
    fn bind(&mut self, name: &str, e: Entity) {
        match name {
            "UpperArm" => self.bones[0] = Some(e),
            "Forearm" => self.bones[1] = Some(e),
            "Hand" => self.bones[2] = Some(e),
            "Fingers" | "Middle1" => self.bones[3] = Some(e),
            "Thumb" | "Thumb1" => self.bones[4] = Some(e),
            "Index1" => self.extra_fingers[0] = Some(e),
            "Ring1" => self.extra_fingers[1] = Some(e),
            "Pinky1" => self.extra_fingers[2] = Some(e),
            _ => {}
        }
    }
    fn chain(&self) -> Option<[Entity; 3]> {
        Some([self.bones[0]?, self.bones[1]?, self.bones[2]?])
    }
}

#[derive(Resource, Default)]
pub(super) struct ArmLayer {
    original: Vec<(Entity, Quat, Quat)>,
    wrists: Option<[(Entity, Support); 2]>,
    pelvis: Option<(Entity, Vec3, Vec3)>,
    pickup: Option<pickup::Load>,
}

impl ArmLayer {
    fn overlay(
        &mut self,
        entity: Entity,
        target: Quat,
        amount: f32,
        transforms: &mut Query<&mut Transform>,
    ) {
        if let Ok(mut tf) = transforms.get_mut(entity) {
            let base = tf.rotation;
            tf.rotation = base.slerp(target, amount).normalize();
            self.original.push((entity, base, tf.rotation));
        }
    }
}

// Remove our last pose before Bevy evaluates another clip, including when a
// track is static or the player interrupted an exchange. Never undo other edits.
pub(super) fn restore_arms(mut layer: ResMut<ArmLayer>, mut transforms: Query<&mut Transform>) {
    layer.wrists = None;
    layer.pickup = None;
    if let Some((e, base, written)) = layer.pelvis.take()
        && let Ok(mut tf) = transforms.get_mut(e)
        && tf.translation == written
    {
        tf.translation = base;
    }
    for (e, base, written) in layer.original.drain(..).rev() {
        if let Ok(mut tf) = transforms.get_mut(e)
            && tf.rotation == written
        {
            tf.rotation = base;
        }
    }
}

struct ArmGoal {
    wrist: Vec3,
    palm: Quat,
    pole: Vec3,
    strength: f32,
    fingers: Digits,
}

fn palm_basis(normal: Vec3, fingertips: Vec3) -> Option<Quat> {
    let y = fingertips.try_normalize()?;
    let z = normal.cross(y).try_normalize()?;
    Some(Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z)).normalize())
}

// Distribute requested palm axial roll smoothly across upper arm, forearm and wrist
// so CC0 v3 sleeves twist naturally without collapsing linear-blend skinning rings.
// Preserves both segment directions, sampled segment lengths and the final palm pose.
fn arm_frames(y: Vec3, fore: Vec3, palm: Quat) -> Option<(Quat, Quat)> {
    let x = y.cross(fore).try_normalize()?;
    let hinge = Quat::from_mat3(&Mat3::from_cols(x, y, x.cross(y))).normalize();
    let lower = (Quat::from_rotation_arc(y, fore) * hinge).normalize();
    let desired = Quat::from_rotation_arc(palm * Vec3::Y, fore) * (palm * Vec3::X);
    let cosine = x.dot(desired).clamp(-1., 1.);
    let roll = fore.dot(x.cross(desired)).atan2(cosine);
    // At the ambiguous half turn leave the original wrist orientation
    // intact instead of switching the sign of a large twist mid-gesture.
    let share = smooth(cosine, -1., -0.94);
    let upper = Quat::from_axis_angle(y, 0.19 * share * roll) * hinge;
    let lower = Quat::from_axis_angle(fore, 0.68 * share * roll) * lower;
    Some((upper.normalize(), lower.normalize()))
}

/// Sample once after the torso pass. Reuse the same lengths for deciding
/// where the pair can meet and solving the two individual elbows.
#[derive(Clone, Copy)]
struct ArmSpan {
    base: Quat,
    shoulder: Vec3,
    upper: f32,
    lower: f32,
}

impl ArmSpan {
    fn sample(
        arm: &Limb,
        helper: &bevy::transform::helper::TransformHelper,
        parents: &Query<&ChildOf>,
    ) -> Option<Self> {
        let [u, l, h] = arm.chain()?;
        if parents.get(h).ok()?.parent() != l || parents.get(l).ok()?.parent() != u {
            return None;
        }
        let base = helper
            .compute_global_transform(parents.get(u).ok()?.parent())
            .ok()?
            .rotation();
        let shoulder = helper.compute_global_transform(u).ok()?.translation();
        let elbow = helper.compute_global_transform(l).ok()?.translation();
        let wrist = helper.compute_global_transform(h).ok()?.translation();
        let upper = shoulder.distance(elbow);
        let lower = elbow.distance(wrist);
        if !upper.is_finite() || !lower.is_finite() || upper.min(lower) < 0.05 {
            return None;
        }
        Some(Self {
            base,
            shoulder,
            upper,
            lower,
        })
    }

    fn solve(self, goal: &ArmGoal) -> Option<[Quat; 3]> {
        let Self {
            base,
            shoulder,
            upper,
            lower,
        } = self;
        let (bend, grip) = elbow_pose(shoulder, goal.wrist, goal.pole, upper, lower)?;
        // Canonical CC0 v3 arm chains run +Y from shoulder -> elbow -> wrist.
        let y = (bend - shoulder).try_normalize()?;
        let fore = (grip - bend).try_normalize()?;
        let (upper, lower) = arm_frames(y, fore, goal.palm)?;
        Some([
            base.inverse() * upper,
            upper.inverse() * lower,
            lower.inverse() * goal.palm,
        ])
    }
}

/// Translate both wrist targets together. Clamping one elbow independently
/// leaves a visible gap when the recipient is shorter than the giver.
/// Each reachable set is a ball with a small margin for elbow flexion.
fn common_shift(arms: [ArmSpan; 2], wrists: [Vec3; 2]) -> Vec3 {
    let mut shift = Vec3::ZERO;
    for _ in 0..3 {
        for (arm, wrist) in arms.into_iter().zip(wrists) {
            let center = arm.shoulder - wrist;
            let radius = arm.upper + arm.lower - 0.018;
            shift = center + (shift - center).clamp_length_max(radius);
        }
    }
    shift.clamp_length_max(0.15)
}

fn reach_pose(
    arm: &Limb,
    goal: &ArmGoal,
    helper: &bevy::transform::helper::TransformHelper,
    parents: &Query<&ChildOf>,
) -> Option<[Quat; 3]> {
    ArmSpan::sample(arm, helper, parents)?.solve(goal)
}

// Both supports move in one frame. The near end dips as the other
// hand takes weight, then lifts. A declined loaf comes back instead.
// Units are metres along the approach and up, and radians of pitch.
fn carry_path(t: f32, accepted: bool) -> (f32, f32, f32) {
    if !accepted {
        let retreat = smooth(t, 1.29, 2.06);
        return (-0.018 - 0.044 * retreat, -0.019 * retreat, -0.037 * retreat);
    }
    let cross = smooth(t, 1.12, 1.685);
    let load = window(t, 1.28, 1.432, 1.45, 1.637);
    let lift = window(t, RELEASE, 1.676, 1.695, 2.01);
    (
        -0.021 + 0.075 * cross,
        -0.013 * load + 0.014 * lift,
        0.049 * load - 0.027 * lift,
    )
}

fn reach_goals(
    p: Pair,
    b: &Exchange,
    ah: f32,
    bh: f32,
    seats: [Support; 2],
) -> Option<[ArmGoal; 2]> {
    let [offer, accept] = seats;
    let d = p.axis;
    let out = d.cross(Vec3::Y);
    let (across, lift, tilt) = carry_path(b.elapsed, b.accepted());
    let center =
        p.a.midpoint(p.b) + out * 0.14 + Vec3::Y * (ah.min(bh) * 0.738 + lift) + d * across;
    let yaw = Quat::from_rotation_y(d.x.atan2(d.z)) * Quat::from_rotation_x(tilt);
    // A second request can arrive during the first hand's release.
    // Keep tracing its way back to the lap until that palm is free.
    let lowering = b.lowering();
    let taking = b.accepted() || lowering.is_some();
    let take = smooth(lowering.unwrap_or(b.elapsed), 1.63, 2.21);
    let wave = window(b.elapsed, 0.98, 1.15, 1.18, 1.42);
    let soften = smooth(b.elapsed, 1.51, 2.18);
    let stop = p.b - d * (0.251 - 0.070 * wave - 0.051 * soften)
        + out * (0.158 + 0.037 * wave)
        + Vec3::Y * (bh * 0.807 - 0.051 * soften);
    let lap = p.b - d * 0.20 + out * 0.095 + Vec3::Y * (bh * 0.705);
    // Keep the loaf upright through the rise and, on refusal, all the
    // way back to the body. Blend out the fingers only after it is stowed.
    let stage = window(
        b.elapsed,
        0.29,
        1.065,
        if b.accepted() { 2.45 } else { 1.90 },
        2.62,
    );
    let hip = p.a + d * 0.30 + out * 0.245 + Vec3::Y * (ah * 0.552);
    let raised = hip.lerp(center, stage) + Vec3::Y * (stage * (1. - stage) * 0.149);
    let turn = Quat::from_rotation_y(-0.38 * (1. - stage)) * yaw;
    // Slide the unloaded palm down before pulling it clear of the loaf.
    let clear = if b.accepted() {
        -Vec3::Y * (0.041 * smooth(b.elapsed, RELEASE, 1.68))
            - d * (0.095 * smooth(b.elapsed, 1.54, 1.89))
    } else {
        Vec3::ZERO
    };
    let player = ArmGoal {
        wrist: offer.wrist(raised, turn) + clear,
        pole: out * 0.235 - Vec3::Y,
        palm: turn * offer.palm,
        strength: b.present(),
        fingers: offer.digits,
    };
    let subject = ArmGoal {
        wrist: if taking {
            accept.wrist(center, yaw).lerp(lap, take)
        } else {
            stop
        },
        pole: out * (if taking { 0.255 } else { 0.50 }) - Vec3::Y,
        palm: if taking {
            Quat::from_rotation_y(take * 0.27) * yaw * accept.palm
        } else {
            // Let the palm face the visitor, then turn it in as the
            // hand comes down. A flat forward stop reads as alarm.
            palm_basis(
                -d - out * (0.088 + soften * 0.238),
                Vec3::Y * 0.92 - out * (0.265 + soften * 0.331) - d * (0.032 + soften * 0.127),
            )?
        },
        strength: b.receive(),
        fingers: if taking {
            accept.digits
        } else {
            Digits::decline(soften)
        },
    };
    Some([player, subject])
}

// Only an accepted request can stage a clasp. The player offers the
// right palm. The resident reaches later, rests the left hand across the
// fingers, then lifts it first. Both use the same moving contact frame.
fn clasp_goals(
    pair: Pair,
    t: f32,
    eyes: [f32; 2],
    hands: [Support; 2],
    long: bool,
    scale: f32,
) -> Option<[ArmGoal; 2]> {
    let axis = pair.axis;
    let side = axis.cross(Vec3::Y);
    let lift = window(t, 1.12, 1.70, 1.78, 2.20);
    let roll = Quat::from_axis_angle(axis, 0.16 + 0.124 * lift);
    let up = roll * Vec3::Y;
    let across = roll * side;
    let center = pair.a.midpoint(pair.b)
        + side * 0.154
        + Vec3::Y * (0.706 * eyes[0].min(eyes[1]) + 0.023 * lift)
        + axis * (0.009 - 0.019 * lift);
    let ask = window(t, 0.12, 0.76, 2.35, 2.89);
    // Lift the forearm on the resident's side of the gap. A joint-space
    // blend straight into the final contact sweeps fingers through the
    // other palm on both the approach and withdrawal.
    let join = window(t, 0.46, 0.983, 2.17, 2.84);
    let meet = window(t, 0.94, 1.226, 1.946, 2.242);
    let offer = window(t, 0.28, 0.84, 2.246, 2.8);
    let reach = window(t, 0.759, 1.186, 1.991, 2.426);
    // Distances to the knuckles and across the pads in the bind frames.
    // The longer fingers need more lateral separation to clear the thumb.
    let (length, thickness, stagger) = if long {
        (0.114, 0.0291, 0.013)
    } else {
        (0.099, 0.02275, -0.001)
    };
    let first = center + across * stagger - up * 0.023 - axis * 0.113;
    let second = center - across * stagger + (up * thickness + axis * length) * scale;
    let player = ArmGoal {
        wrist: first - (axis * 0.119 + up * 0.144 - across * 0.046) * (1. - offer),
        pole: side * 0.237 - Vec3::Y,
        palm: palm_basis(-up, axis)?,
        strength: ask,
        fingers: hands[0].digits.clasp(false),
    };
    let partner = ArmGoal {
        wrist: second + (axis * 0.192 + across * 0.024) * (1. - reach) + up * 0.078 * (1. - meet),
        pole: side * 0.31 - Vec3::Y,
        palm: palm_basis(-up, -axis)?,
        strength: join,
        fingers: hands[1].digits.clasp(true),
    };
    Some([player, partner])
}

fn clasp_lean(t: f32, second: bool) -> Vec3 {
    let forward = if second {
        window(t, 0.29, 1.02, 2.03, 2.68)
    } else {
        window(t, 0.05, 0.77, 2.27, 2.89)
    };
    let turn = if second { -1. } else { 1. };
    Vec3::new(0.089, turn * 0.068, -turn * 0.014) * forward
}

// Weight shifts begin at the spine. The shoulder leads the palm. Keep
// both foot chains at the animated pose and solve the arms *after* the lean.
fn torso_cue(t: f32, receiving: bool, accepts: bool) -> Vec3 {
    if !receiving {
        let reach = window(
            t,
            0.19,
            0.97,
            if accepts { 1.42 } else { 1.79 },
            if accepts { 2.13 } else { 2.49 },
        );
        let settle = window(t, 1.86, 2.28, 2.53, 3.23);
        Vec3::new(
            0.112 * reach - 0.026 * settle,
            0.095 * reach,
            -0.026 * reach,
        )
    } else if accepts {
        let lean = window(t, 0.58, 1.23, 1.49, 2.13);
        let nod = window(t, 1.52, 1.85, 1.95, 2.53);
        Vec3::new(0.104 * lean + 0.039 * nod, -0.087 * lean, 0.023 * lean)
    } else {
        let recoil = window(t, 0.87, 1.34, 1.76, 2.57);
        let soften = window(t, 1.89, 2.34, 2.60, 3.19);
        Vec3::new(
            -0.076 * recoil + 0.026 * soften,
            0.056 * recoil,
            0.039 * recoil - 0.023 * soften,
        )
    }
}

fn lean_target(
    upper_arm: Entity,
    direction: Vec3,
    cue: Vec3,
    helper: &bevy::transform::helper::TransformHelper,
    parents: &Query<&ChildOf>,
    names: &Query<&Name>,
) -> Option<(Entity, Quat)> {
    let mut spine = upper_arm;
    for _ in 0..7 {
        spine = parents.get(spine).ok()?.parent();
        if names.get(spine).is_ok_and(|n| n.as_str() == "Spine") {
            let pelvis = parents.get(spine).ok()?.parent();
            if names.get(pelvis).ok()?.as_str() != "Hips" {
                return None;
            }
            let parent = helper.compute_global_transform(pelvis).ok()?.rotation();
            let rot = helper.compute_global_transform(spine).ok()?.rotation();
            let shift = Quat::from_axis_angle(Vec3::Y.cross(direction), cue.x)
                * Quat::from_rotation_y(cue.y)
                * Quat::from_axis_angle(direction, cue.z);
            return Some((spine, (parent.inverse() * shift * rot).normalize()));
        }
    }
    None
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn pose_hands(
    time: Res<Time>,
    mut response: Local<gesture::Response>,
    exp: Option<Res<Expedition>>,
    stage: Res<Stage>,
    mut layer: ResMut<ArmLayer>,
    parents: Query<&ChildOf>,
    actors: Query<&SimCastActor>,
    hands: Query<(Entity, &Name), With<super::ActorHandPropsAttached>>,
    names: Query<&Name>,
    children: Query<&Children>,
    mut set: ParamSet<(
        bevy::transform::helper::TransformHelper,
        Query<&mut Transform>,
    )>,
) {
    let (Some(pair), Some(exp)) = (stage.pair, exp.as_deref()) else {
        *response = gesture::Response::default();
        return;
    };
    let bread = current(Some(exp));
    let hold = exp.visit.hold();
    let contact = bread.map(|b| b.elapsed).or(hold);
    let speaking = response.sample(exp, pair.partner, time.delta_secs(), contact.is_some());
    if contact.is_none() && speaking.is_none() {
        return;
    }
    let mut limbs = [Limb::default(); 2];
    for (entity, name) in &hands {
        let index = match name.as_str() {
            "R_Hand" => 0,
            "L_Hand" => 1,
            _ => continue,
        };
        if super::find_actor_ancestor(entity, &parents, &actors)
            != Some([pair.player, pair.partner][index])
        {
            continue;
        }
        let mut cursor = entity;
        for _ in 0..3 {
            if let Ok(n) = names.get(cursor)
                && let Some((_, part)) = n.as_str().split_once('_')
            {
                limbs[index].bind(part, cursor);
            }
            let Ok(up) = parents.get(cursor) else { break };
            cursor = up.parent();
        }
        if let Ok(kids) = children.get(entity) {
            for child in kids.iter() {
                if let Ok(n) = names.get(child)
                    && let Some((_, part)) = n.as_str().split_once('_')
                {
                    limbs[index].bind(part, child);
                }
            }
        }
    }
    let [Some(a), Some(c)] = limbs.each_ref().map(Limb::chain) else {
        return;
    };
    let gesture = if let Some(g) = speaking
        && g.weight > 0.
        && actors.get(pair.partner).is_ok_and(|a| {
            a.desired_posture == ActorPosture::IdleRelaxed
                && a.desired_held_prop == super::ActorHeldProp::None
        })
        && let Ok(parent) = parents.get(c[0])
        && let Some(targets) = set
            .p0()
            .compute_global_transform(parent.parent())
            .ok()
            .and_then(|base| g.rotations(base.rotation(), pair.axis))
    {
        let yield_arm = if let Some(b) = bread {
            window(b.elapsed, 0., 0.66, 2.71, 3.38)
        } else {
            hold.map_or(0., |t| window(t, 0., 0.32, 2.34, 2.89))
        };
        Some((g.weight * (1. - yield_arm), targets))
    } else {
        None
    };
    if let Some((weight, targets)) = gesture
        && weight > 0.
    {
        let mut transforms = set.p1();
        for (bone, target) in c.into_iter().zip(targets) {
            layer.overlay(bone, target, weight, &mut transforms);
        }
    }
    let Some(t) = contact else { return };
    let lean = {
        let helper = set.p0();
        [false, true].map(|receiving| {
            let (arm, dir) = if receiving {
                (c[0], -pair.axis)
            } else {
                (a[0], pair.axis)
            };
            let cue = bread.map_or_else(
                || clasp_lean(t, receiving),
                |b| {
                    let settle = b.settling().map_or(Vec3::ZERO, |(reply, t)| {
                        torso_cue(
                            t,
                            receiving,
                            reply == sandbox_world::inhabitants::MealReply::Accepted,
                        )
                    });
                    settle + torso_cue(t, receiving, b.accepted())
                },
            );
            lean_target(arm, dir, cue, &helper, &parents, &names)
        })
    };
    if let [Some(giver), Some(receiver)] = lean {
        let mut transforms = set.p1();
        for (bone, rotation) in [giver, receiver] {
            layer.overlay(bone, rotation, 1., &mut transforms);
        }
    }
    let helper = set.p0();
    let height = |e, root: Vec3| {
        let actor = actors.get(e).ok()?;
        let g = helper.compute_global_transform(e).ok()?;
        Some(super::acting_eye_position(actor, &g).y - root.y)
    };
    let (Some(h1), Some(h2)) = (height(pair.player, pair.a), height(pair.partner, pair.b)) else {
        return;
    };
    let Ok(other) = actors.get(pair.partner) else {
        return;
    };
    let long = !other.dna.is_female();
    let (Some(giver), Some(receiver)) = (
        Support::new(false, true, 1.),
        Support::new(true, long, other.height_scale),
    ) else {
        return;
    };
    let plan = if let Some(b) = bread {
        reach_goals(pair, b, h1, h2, [giver, receiver])
    } else {
        clasp_goals(
            pair,
            t,
            [h1, h2],
            [giver, receiver],
            long,
            other.height_scale,
        )
    };
    let Some(mut goals) = plan else {
        return;
    };
    let [Some(first), Some(second)] = limbs
        .each_ref()
        .map(|arm| ArmSpan::sample(arm, &helper, &parents))
    else {
        return;
    };
    let overlap = match bread {
        None => window(t, 0.74, 1.07, 2., 2.27),
        Some(b) if b.accepted() => window(t, 0.83, 1.22, RELEASE, 1.70),
        _ => 0.,
    };
    if overlap > 0. {
        let shift = common_shift([first, second], goals.each_ref().map(|g| g.wrist)) * overlap;
        for goal in &mut goals {
            goal.wrist += shift;
        }
    }
    let poses = [first.solve(&goals[0]), second.solve(&goals[1])];
    let [Some(offer), Some(receive)] = poses else {
        return;
    };
    // The bread prop follows the solved wrists only on bread exchanges.
    if bread.is_some() {
        layer.wrists = Some([(a[2], giver), (c[2], receiver)]);
    }
    let mut transforms = set.p1();
    for (i, (bones, targets)) in [(a, offer), (c, receive)].into_iter().enumerate() {
        let goal = &goals[i];
        for (entity, target) in bones.into_iter().zip(targets) {
            layer.overlay(entity, target, goal.strength, &mut transforms);
        }
        // The thumb opens ahead of the reach, then relaxes after release.
        let fit = if let Some(b) = bread {
            b.grip(i == 1)
        } else if i == 0 {
            window(t, 0.06, 0.63, 2.35, 2.89)
        } else {
            window(t, 0.32, 0.84, 2.235, 2.79)
        };
        goal.fingers
            .apply(&limbs[i], fit, &mut layer, &mut transforms);
        // Mirror articulated proximal finger pose across CC0 v3 `Index1`/`Ring1`/`Pinky1`.
        if fit > 0.0
            && let Some(mid_ent) = limbs[i].bones[3]
            && let Ok(mid_rot) = transforms.get(mid_ent).map(|t| t.rotation)
        {
            for extra in limbs[i].extra_fingers.into_iter().flatten() {
                layer.overlay(extra, mid_rot, fit, &mut transforms);
            }
        }
    }
}

// The shelf unit was already bought. This prop has no inventory component.
#[derive(Component)]
pub(super) struct SharedLoaf;

pub(super) fn carry_loaf(
    mut commands: Commands,
    exp: Option<Res<Expedition>>,
    stage: Res<Stage>,
    layer: Res<ArmLayer>,
    assets: Res<crate::shop_bread::LoafAssets>,
    mut set: ParamSet<(
        bevy::transform::helper::TransformHelper,
        Query<(Entity, &mut Transform), With<SharedLoaf>>,
    )>,
) {
    let pose = (|| {
        if let Some(p) = stage.pickup {
            let load = layer.pickup?;
            let hand = set.p0().compute_global_transform(load.wrist).ok()?;
            return p.carried(hand, load.paper);
        }
        let b = current(exp.as_deref())?;
        let [(giver, a), (receiver, z)] = layer.wrists?;
        if b.elapsed < 0.32 || b.elapsed > 2.66 {
            return None;
        }
        let helper = set.p0();
        let from = a.loaf(helper.compute_global_transform(giver).ok()?);
        if !b.accepted() || b.elapsed <= TOUCH {
            return Some(from);
        }
        let to = z.loaf(helper.compute_global_transform(receiver).ok()?);
        let transfer = smooth(b.elapsed, TOUCH, RELEASE);
        Some(
            Transform::from_translation(from.translation.lerp(to.translation, transfer))
                .with_rotation(from.rotation.slerp(to.rotation, transfer)),
        )
    })();
    let mut items = set.p1();
    let Some(pose) = pose else {
        for (e, _) in &mut items {
            commands.entity(e).try_despawn();
        }
        return;
    };
    if let Some((_, mut tf)) = items.iter_mut().next() {
        *tf = pose;
        return;
    }
    let (mesh, mat) = (assets.0.clone(), assets.1.clone());
    commands.spawn((
        Name::new("Bread • offer"),
        crate::footfall_audio::CounterSource::Loaf,
        SharedLoaf,
        Mesh3d(mesh),
        MeshMaterial3d(mat),
        pose,
    ));
}

#[derive(Clone, Copy)]
struct Cc0EyeSocket {
    id: Entity,
    center: Vec3,
    parent: Quat,
}

impl Cc0EyeSocket {
    fn sample(id: Entity, parent: GlobalTransform, eye: &super::ActorHeadGazeBound) -> Self {
        let center =
            parent.transform_point(eye.base_translation + eye.base_rot * eye.center_in_joint);
        Self {
            id,
            center,
            parent: parent.rotation(),
        }
    }

    fn midpoint(&self, other: &Self, reference: Vec3) -> Option<Vec3> {
        ((0.035_f32.powi(2)..0.13_f32.powi(2))
            .contains(&self.center.distance_squared(other.center))
            && self.center.distance_squared(reference) < 0.64)
            .then(|| self.center.midpoint(other.center))
    }

    fn attend(
        &self,
        target: Vec3,
        weight: f32,
        eyes: &mut Query<(Entity, &ChildOf, &mut super::ActorHeadGazeBound)>,
        transforms: &mut Query<&mut Transform>,
    ) {
        if weight <= 0.0 {
            return;
        }
        let Ok((_, _, mut joint)) = eyes.get_mut(self.id) else {
            return;
        };
        let Ok(mut tf) = transforms.get_mut(self.id) else {
            return;
        };
        let relative = self.parent.inverse() * (target - self.center);
        let len_sq = relative.length_squared();
        if !(0.18_f32.powi(2)..=3.0_f32.powi(2)).contains(&len_sq) || relative.z <= 0.0 {
            return;
        }
        // Canonical CC0 v3 `L_Eye`/`R_Eye` optical axis points along `base_rot * Vec3::Y` (+Z).
        let forward = joint.base_rot * Vec3::Y;
        let desired = relative / len_sq.sqrt();
        let swing = Quat::from_rotation_arc(forward, desired);
        let angle = swing.to_axis_angle().1;
        let allowed = if desired.y < forward.y {
            0.40_f32
        } else {
            0.32_f32
        };
        let part = (allowed / angle.max(1e-6)).min(1.0);
        let want = (Quat::IDENTITY.slerp(swing, part) * joint.base_rot).normalize();
        let next = tf.rotation.slerp(want, weight).normalize();
        tf.translation = crate::character_gaze::pivot_translation(
            joint.base_translation,
            joint.base_rot,
            next,
            tf.scale,
            joint.center_in_joint,
        );
        tf.rotation = next;
        joint.last_written_translation = tf.translation;
        joint.last_written_rot = next;
    }
}

fn cc0_purchase_eyes(
    p: pickup::Pickup,
    helper: &bevy::transform::helper::TransformHelper,
    eyes: &Query<(Entity, &ChildOf, &mut super::ActorHeadGazeBound)>,
) -> Option<([Cc0EyeSocket; 2], Vec3, f32)> {
    let mut sockets = eyes.iter().filter_map(|(id, parent, j)| {
        if !j.is_eye || j.actor_ent != p.player {
            return None;
        }
        let head = helper.compute_global_transform(parent.parent()).ok()?;
        Some((Cc0EyeSocket::sample(id, head, j), head.translation()))
    });
    let (a, head) = sockets.next()?;
    let (b, _) = sockets.next()?;
    let mid = a.midpoint(&b, head)?;
    let delta = p.attention() - mid;
    let ray = delta.try_normalize()?;
    let visible = smooth((a.parent * Vec3::Z).dot(ray), 0.14, 0.5);
    let target = mid + ray * delta.length().max(0.29);
    Some(([a, b], target, p.watching(true) * visible))
}

#[allow(clippy::type_complexity)]
pub(super) fn plan_frame(
    exp: Option<Res<Expedition>>,
    stage: Res<Stage>,
    mut framing: ResMut<crate::shop_encounter::Framing>,
    actors: Query<&SimCastActor>,
    mut eyes: Query<(Entity, &ChildOf, &mut super::ActorHeadGazeBound)>,
    bread: Query<Entity, With<SharedLoaf>>,
    mut rig: ParamSet<(
        bevy::transform::helper::TransformHelper,
        Query<&mut Transform>,
    )>,
) {
    framing.shot = None;
    if let Some(p) = stage.pickup {
        framing.clear();
        framing.shot = exp.as_deref().and_then(|e| p.frame(e));
        if let Some((sockets, at, weight)) = fixation::purchase(p, &rig.p0(), &eyes) {
            let mut transforms = rig.p1();
            for socket in sockets {
                socket.attend(at, weight, &mut eyes, &mut transforms);
            }
        } else if let Some((sockets, at, weight)) = cc0_purchase_eyes(p, &rig.p0(), &eyes) {
            let mut transforms = rig.p1();
            for socket in sockets {
                socket.attend(at, weight, &mut eyes, &mut transforms);
            }
        }
        return;
    }
    let (Some(b), Some(p), Some(exp)) = (
        exp.as_deref().and_then(Facing::sample),
        stage.pair,
        exp.as_deref(),
    ) else {
        framing.clear();
        return;
    };
    let loaf = bread
        .iter()
        .next()
        .and_then(|id| rig.p0().compute_global_transform(id).ok())
        .map(|t| t.translation());
    // The wrist solve owns the moving loaf. Correct the head from the
    // resulting transform before measuring the sockets for both the lens
    // and the eye joints. Mark our write so paused clips cannot drift.
    let turn = b
        .offer
        .zip(loaf)
        .and_then(|(offer, at)| fixation::follow_weight(p.partner, offer, at, &rig.p0(), &eyes));
    if let Some((head, correction)) = turn
        && let Ok((_, _, mut joint)) = eyes.get_mut(head)
        && !joint.is_eye
        && joint.actor_ent == p.partner
        && let Ok(mut transform) = rig.p1().get_mut(head)
    {
        transform.rotation = (transform.rotation * correction).normalize();
        joint.last_written_rot = transform.rotation;
    }
    let (player, other) = {
        let transforms = rig.p0();
        let sampled = |entity| {
            let reference = super::acting_eye_position(
                actors.get(entity).ok()?,
                &transforms.compute_global_transform(entity).ok()?,
            );
            let mut legacy_sockets = eyes
                .iter()
                .filter(|(_, _, j)| j.is_eye && j.actor_ent == entity)
                .filter_map(|(id, parent, joint)| {
                    fixation::Socket::sample(
                        id,
                        transforms.compute_global_transform(parent.parent()).ok()?,
                        joint,
                    )
                });
            if let (Some(a), Some(z)) = (legacy_sockets.next(), legacy_sockets.next())
                && let Some(mid) = a.midpoint(&z, reference)
            {
                return Some((mid, Some([a, z]), None));
            }
            // Canonical CC0 v3 `L_Eye`/`R_Eye` pivot at eyeball center (`center_in_joint == ZERO`).
            let mut cc0_sockets = eyes
                .iter()
                .filter(|(_, _, j)| j.is_eye && j.actor_ent == entity)
                .filter_map(|(id, parent, joint)| {
                    Some(Cc0EyeSocket::sample(
                        id,
                        transforms.compute_global_transform(parent.parent()).ok()?,
                        joint,
                    ))
                });
            if let (Some(a), Some(z)) = (cc0_sockets.next(), cc0_sockets.next())
                && let Some(mid) = a.midpoint(&z, reference)
            {
                return Some((mid, None, Some([a, z])));
            }
            Some((reference, None, None))
        };
        (sampled(p.player), sampled(p.partner))
    };
    let (Some((a, player, player_cc0)), Some((c, other, other_cc0))) = (player, other) else {
        framing.clear();
        return;
    };
    framing.track(exp, b, a, c);
    let mut transforms = rig.p1();
    for (legacy_pair, cc0_pair, face, receiving) in
        [(player, player_cc0, c, false), (other, other_cc0, a, true)]
    {
        if !receiving && !b.active {
            continue;
        }
        let (at, weight) = b.offer.map_or_else(
            || {
                let check = p.a.midpoint(p.b)
                    + p.axis.cross(Vec3::Y) * 0.154
                    + Vec3::Y * (a.y - p.a.y).min(c.y - p.b.y) * 0.706;
                (
                    face.lerp(check, b.glance_at_hands(receiving)),
                    b.body() * 0.94,
                )
            },
            |meal| fixation::fixation(meal, b.body(), receiving, face, loaf, p.axis.cross(Vec3::Y)),
        );
        if let Some(pair) = legacy_pair {
            for eye in pair {
                eye.attend(at, weight, &mut eyes, &mut transforms);
            }
        } else if let Some(pair) = cc0_pair {
            for eye in pair {
                eye.attend(at, weight, &mut eyes, &mut transforms);
            }
        }
    }
}

/// Choose the visible side of a window once per shot. When the window
/// is nearly on axis its light still wraps across the facing planes.
/// Keep some lateral separation for the actors' profiles.
fn window_key(side: Vec3, opening: Option<Vec3>) -> Vec3 {
    let Some(dir) = opening else { return -side };
    let cross = if dir.dot(side) > 0.18 { side } else { -side };
    (cross * 0.71 + dir * 0.6)
        .normalize_or(cross)
        .lerp(cross, 0.16)
        .normalize_or(cross)
}

#[derive(Component)]
pub(super) struct AisleLight(u8);

/// Local, metered light for the two actors. Anchor it to the clear aisle and
/// counter, independent of the cut. Only the high-tier key casts a shadow.
pub(super) fn light_pair(
    mut commands: Commands,
    exp: Option<Res<Expedition>>,
    stage: Res<Stage>,
    framing: Res<crate::shop_encounter::Framing>,
    sky: Option<Res<crate::lighting_cycle::CircadianLightingState>>,
    cinema: Option<Res<crate::cinema_scope::CinemaScopeState>>,
    quality: Option<Res<crate::QualityTier>>,
    mut lights: Query<(Entity, &AisleLight, &mut SpotLight, &mut Transform)>,
) {
    let setup = (|| {
        let e = exp.as_deref()?;
        let shot = framing.shot?;
        let room = e.world.active_building_plan().is_some() && !e.force_exterior;
        if !room
            || cinema.as_deref().is_some_and(|c| {
                c.rail_active || c.film_spec.as_ref().is_some_and(|s| !s.shots.is_empty())
            })
        {
            return None;
        }
        let exposure = sky
            .as_deref()
            .map_or(11.0, |v| v.exposure_ev100)
            .clamp(5.0, 13.0);
        // These shots cut in and out. Keep the meter and the light stable
        // even if a second offer starts during the first reaction.
        let light = 2.0_f32.powf(exposure);
        if let Some(p) = stage.pickup {
            let axis = p.dir;
            let side = axis.cross(Vec3::Y);
            let view = side * (shot.eye - p.foot).dot(side).signum();
            let mid = p.foot + axis * 0.55 + Vec3::Y * 1.01;
            return Some((mid, axis, view, light * 0.69));
        }
        let beat = Facing::sample(e)?;
        let p = stage.pair?;
        let side = framing.side()?;
        let direction = Vec3::new(
            (beat.at.point.x - e.world.player().x) as f32,
            0.,
            (beat.at.point.y - e.world.player().y) as f32,
        );
        Some((
            p.b - direction * 0.5 + Vec3::Y * 1.535,
            direction,
            side,
            light,
        ))
    })();
    let Some((mid, axis, side, light)) = setup else {
        for (entity, _, _, _) in &lights {
            commands.entity(entity).try_despawn();
        }
        return;
    };
    // Hold the aperture direction through the cut. The high-tier edge
    // source separates hair from the plaster.
    let high = matches!(quality.as_deref(), Some(crate::QualityTier::High));
    let bounce = high && stage.pickup.is_none();
    let limit = if bounce {
        4
    } else if high {
        3
    } else {
        2
    };
    for (entity, tag, _, _) in &lights {
        if tag.0 >= limit {
            commands.entity(entity).try_despawn();
        }
    }
    let window = window_key(side, framing.window_axis());
    let across = if window.dot(side) > 0. { side } else { -side };
    for key in 0..limit {
        let axial = window.dot(axis);
        let (source, target, ratio, color, radius) = match key {
            // Meter for the open window, then bring up just the pair.
            // At a three-quarter view leave the far cheek in half light.
            0 => (
                mid + window * 0.99 - axis * (0.503 + 0.48 * axial) + Vec3::Y * 0.503,
                mid + axis * 0.284 + Vec3::Y * 0.06,
                if bounce { 310. } else { 545. },
                Color::srgb(1., 0.906, 0.809),
                0.196,
            ),
            // Skylight coming back off the opposite side of the shop.
            1 => (
                mid - across * 0.857 + axis * 0.518 + Vec3::Y * 0.372,
                mid - axis * 0.341 - Vec3::Y * 0.036,
                if bounce { 248. } else { 291. },
                Color::srgb(0.633, 0.81, 1.),
                0.216,
            ),
            // A narrow return from the counter. Keep it off the foreground shoulder.
            2 => (
                mid - across * 0.274 + axis * 1.237 + Vec3::Y * 0.577,
                mid + axis * 0.461 + Vec3::Y * 0.135,
                286.,
                Color::srgb(1., 0.733, 0.456),
                0.112,
            ),
            // A broad, warm reflection on the camera side of the aisle.
            // Split the window's flux between the key and this return so
            // the nose and brow keep colour on the shadowed side. The
            // position stays fixed across the reverse.
            _ => (
                mid + side * 0.86 - axis * 0.62 + Vec3::Y * 0.15,
                mid + axis * 0.41,
                235.,
                Color::srgb(1., 0.905, 0.834),
                0.327,
            ),
        };
        let transform = Transform::from_translation(source).looking_at(target, Vec3::Y);
        let lumens = light * ratio;
        // Keep the softer fill and hair light unshadowed. Suppress light
        // leaks between the loaf, fingers and face on the window side.
        let casts_shadow = high && key == 0;
        if let Some((_, _, mut lamp, mut pose)) =
            lights.iter_mut().find(|(_, tag, _, _)| tag.0 == key)
        {
            if (lamp.intensity - lumens).abs() > 0.01 {
                lamp.intensity = lumens;
            }
            if lamp.shadow_maps_enabled != casts_shadow {
                lamp.shadow_maps_enabled = casts_shadow;
            }
            pose.set_if_neq(transform);
        } else {
            commands.spawn((
                AisleLight(key),
                SpotLight {
                    color,
                    intensity: lumens,
                    radius,
                    range: 3.35,
                    shadow_maps_enabled: casts_shadow,
                    shadow_depth_bias: 0.0018,
                    shadow_normal_bias: 1.15,
                    shadow_map_near_z: 0.075,
                    inner_angle: if key == 2 { 0.11 } else { 0.24 },
                    outer_angle: if key == 2 { 0.48 } else { 0.78 },
                    ..default()
                },
                transform,
            ));
        }
    }
}

#[cfg(test)]
#[path = "shop_performance_tests.rs"]
mod tests;
