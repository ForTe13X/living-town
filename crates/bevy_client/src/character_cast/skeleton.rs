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

pub(super) fn joint(role: Bone, short_back: bool, evaluate: impl Fn(Bone) -> Delta) -> Delta {
    let (offset, rotation, world) = evaluate(role);
    if !short_back || role != Bone::ChestOrSpine2 {
        return (offset, rotation, world);
    }
    let lower = evaluate(Bone::Spine1).1;
    // Spine2 and Chest have one shared angular contribution each.
    let middle = (lower * rotation).normalize();
    let rest = SPINE[4] - SPINE[2];
    let bent = lower * (SPINE[3] - SPINE[2]) + middle * (SPINE[4] - SPINE[3]);
    (offset + bent - rest, (middle * rotation).normalize(), true)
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
