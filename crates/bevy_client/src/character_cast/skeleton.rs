//! Retarget the fitted pose at the joint that survives reduction.
//! The smaller rig parents Chest directly to Spine. Apply the two
//! omitted rotations around their own sockets so both wrists, the head
//! and any held prop reach the same place through the camera change.
use super::{Cc0BoneRest, Cc0BoneRole as Bone, apply_char_space_bone_delta};
use bevy::prelude::*;

// CC0Human72 bind positions in character space, from Hips to Chest.
pub(crate) const SPINE: [Vec3; 5] = [
    Vec3::new(0., 0.906682, 0.),
    Vec3::new(0., 0.989091, -0.039836),
    Vec3::new(0., 1.057518, -0.023787),
    Vec3::new(0., 1.135248, -0.021868),
    Vec3::new(0., 1.283957, -0.032841),
];

type Delta = (Vec3, Quat, bool);

// Mirrored CC0 bind axes. Both arms carry a slight lateral angle at
// the elbow. Use the same frames for skinning and contact geometry.
pub(crate) fn forearm_bind(right: bool) -> Quat {
    let sign = if right { 1. } else { -1. };
    Quat::from_xyzw(0.0372066, sign * 0.00004385, sign * 0.00118015, 0.9993069).normalize()
}

pub(crate) fn hand_bind(right: bool) -> Quat {
    let sign = if right { 1. } else { -1. };
    Quat::from_xyzw(0.049248, sign * 0.002458, sign * 0.019768, 0.998588).normalize()
}

// Split rotation about the shaft (+Y) after inertial blending. At a
// half turn the sign is ambiguous. Ease out before the shortest arc
// changes side, including the singular case of a reversed limb.
fn share(q: Quat, fraction: f32) -> Quat {
    let c = q.w.abs();
    let fade = (3. * c).min(1.);
    if fade == 0. {
        return Quat::IDENTITY;
    }
    let y = if q.w < 0. { -q.y } else { q.y };
    let part = fraction * fade * fade * (3. - 2. * fade);
    // Interpolate just the axial component. No change to the swing.
    let m = (c * c + y * y).sqrt();
    Quat::from_xyzw(0., part * y, 0., (1. - part) * m + part * c).normalize()
}

fn arm(role: Bone, right: bool, evaluate: impl Fn(Bone) -> Delta) -> Quat {
    let upper = if right {
        Bone::RUpperArm
    } else {
        Bone::LUpperArm
    };
    let hand = if right { Bone::RHand } else { Bone::LHand };
    let shoulder = || share(evaluate(upper).1, 0.4);
    let roll = |wrist: Quat, part| {
        let bind = hand_bind(right);
        share(bind * wrist * bind.inverse(), part)
    };
    // Twist helpers are children beside the next joint. They affect
    // only the weighted mesh. Counter each transfer at the next socket
    // so a shorter skeleton and the detailed one carry the same prop.
    match role {
        Bone::ArmTwist { upper: true, .. } => shoulder(),
        Bone::ArmTwist { upper: false, .. } => roll(evaluate(hand).1, 0.5),
        Bone::LUpperArm | Bone::RUpperArm => {
            let q = evaluate(upper).1;
            q * share(q, 0.4).inverse()
        }
        Bone::LForearm | Bone::RForearm => {
            let bind = forearm_bind(right);
            bind.inverse() * shoulder() * bind * evaluate(role).1 * roll(evaluate(hand).1, 1. / 3.)
        }
        Bone::LHand | Bone::RHand => {
            let q = evaluate(hand).1;
            let bind = hand_bind(right);
            bind.inverse() * roll(q, 1. / 3.).inverse() * bind * q
        }
        _ => unreachable!(),
    }
    .normalize()
}

pub(crate) fn joint(role: Bone, short_back: bool, evaluate: impl Fn(Bone) -> Delta) -> Delta {
    let side = match role {
        Bone::LUpperArm | Bone::LForearm | Bone::LHand => false,
        Bone::RUpperArm | Bone::RForearm | Bone::RHand => true,
        Bone::ArmTwist { right, .. } => right,
        Bone::ChestOrSpine2 if short_back => {
            let (offset, rotation, _) = evaluate(role);
            let lower = evaluate(Bone::Spine1).1;
            // Spine2 and Chest have one shared angular contribution each.
            let middle = (lower * rotation).normalize();
            let rest = SPINE[4] - SPINE[2];
            let bent = lower * (SPINE[3] - SPINE[2]) + middle * (SPINE[4] - SPINE[3]);
            return (offset + bent - rest, (middle * rotation).normalize(), true);
        }
        _ => return evaluate(role),
    };
    (Vec3::ZERO, arm(role, side, evaluate), false)
}

impl Cc0BoneRest {
    pub(super) fn drive(&mut self, tf: &mut Transform, evaluate: impl Fn(Bone) -> Delta) {
        let (shift, q, world) = joint(self.role, self.short_back, evaluate);
        // Character-space displacement is added in the bind parent's
        // local axes. The actor root is already in character space.
        let shift = if self.short_back {
            self.rot * (self.rest_world_rot.inverse() * shift)
        } else {
            shift
        };
        tf.translation = self.pos + shift;
        tf.rotation = if world {
            apply_char_space_bone_delta(self.rot, self.rest_world_rot, q)
        } else {
            (self.rot * q).normalize()
        };
        self.posed_once = true;
    }
}
