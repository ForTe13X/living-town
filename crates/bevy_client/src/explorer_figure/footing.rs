//! Foot contacts for fitted actions on the resident rig. Work in the
//! sagittal plane of each hip. The bind pose is slightly bent and the
//! ankle rests ahead of the hip, even when all deltas are identity.
use super::walk::{CC0_HIP_Y, leg_angles, support_height};
use bevy::prelude::*;

// YZ projections of thigh -> shin and shin -> foot in CC0Human72.
// Preserve the lateral separation. The toe follows the ankle rotation.
const UPPER: f32 = 0.410_897;
const LOWER: f32 = 0.417_782;
const UPPER_PITCH: f32 = 0.081_439;
const LOWER_PITCH: f32 = -0.036_242;
const FORWARD: f32 = 0.018_288;
const ANKLE_Y: f32 = 0.071_267;

pub(super) fn pelvis(boots: [Vec2; 2], limit: f32) -> f32 {
    support_height(
        boots.map(|p| p + Vec2::X * FORWARD),
        limit,
        UPPER + LOWER - 0.002,
    )
}

/// A planted foot when crouching, or a sole target during a step.
/// Return deltas from the bind pose, not absolute segment angles.
pub(super) fn plant(shift: Vec3) -> [f32; 5] {
    let down = CC0_HIP_Y + shift.y - ANKLE_Y;
    let back = shift.z - FORWARD;
    let reach = down
        .hypot(back)
        .clamp((UPPER - LOWER).abs() + 0.001, UPPER + LOWER);
    let (thigh, shin) = leg_angles(back.atan2(down), reach, UPPER, LOWER);
    let a = -thigh - UPPER_PITCH;
    let b = -shin - LOWER_PITCH;
    [a, a - b, -b, 0., 0.]
}

/// Flat shoe at a planted ankle, relative to the moving root.
/// Use the same bind offset as the measured shoe envelope.
pub(super) fn planted_sole(yaw: Quat, right: bool, forward: f32, scale: f32) -> [Vec3; 5] {
    let ankle = bind_ankle(right) + Vec3::Z * forward;
    sole(yaw * ankle * scale, yaw, right, scale)
}

fn bind_ankle(right: bool) -> Vec3 {
    Vec3::new(
        if right { -0.131_848 } else { 0.131_848 },
        ANKLE_Y,
        0.009_662,
    )
}

/// Sole envelope of the sixteen wardrobe shoes up to ankle height,
/// relative to the foot joint. Keep the tapered toe during a pivot.
pub(crate) fn sole(ankle: Vec3, rotation: Quat, right: bool, scale: f32) -> [Vec3; 5] {
    let sign = if right { -1. } else { 1. };
    [
        (0.067, -0.056),
        (0.211, -0.056),
        (0.211, 0.156),
        (0.148, 0.219),
        (0.067, 0.219),
    ]
    .map(|(x, z)| ankle + rotation * (Vec3::new(sign * x, 0., z) - bind_ankle(right)) * scale)
}

/// Clip the outline to the depths occupied by the rim before measuring
/// the lowest point. A pointed toe and a raised heel differ in height.
pub(crate) fn clearance(sole: &[Vec3; 5], depth: impl Fn(Vec3) -> f32, rim: Vec3) -> Option<f32> {
    let mut lowest = f32::INFINITY;
    let mut prev = sole[4];
    let mut start = depth(prev);
    for &end in sole {
        let d = depth(end);
        if (rim.x..=rim.y).contains(&d) {
            lowest = lowest.min(end.y);
        }
        for limit in [rim.x, rim.y] {
            if start.min(d) < limit && limit < start.max(d) {
                let at = (limit - start) / (d - start);
                lowest = lowest.min(prev.y + at * (end.y - prev.y));
            }
        }
        prev = end;
        start = d;
    }
    lowest.is_finite().then_some(lowest - rim.z)
}
