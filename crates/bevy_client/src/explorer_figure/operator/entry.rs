//! Lower body support and upper body balance during a change of level.
use super::super::{footing, walk::CC0_HIP_Y};
use super::{PlayerCc0Pose, StationPose, advance, ease, lerp_angle};
use bevy::prelude::*;

/// Follow the dry leg around intervening fittings before placing either
/// boot on the step. The last segment can be oblique to the entrance.
pub(super) fn cross(
    pose: &mut PlayerCc0Pose,
    s: StationPose,
    sill: Vec3,
    phase: f32,
    approach: f32,
) {
    let u = |a: f32, b: f32| ease((phase - a) / (b - a));
    let normal = Quat::from_rotation_y(s.yaw) * Vec3::Z;
    let run = (s.approach - s.feet).with_y(0.);
    let out = run.normalize_or(normal);
    let skew = normal.cross(out).y.atan2(normal.dot(out));
    let inward = (std::f32::consts::PI + skew) * (1. - u(0.80, 1.0));
    pose.root_yaw = lerp_angle(
        pose.root_yaw,
        s.yaw + inward,
        ease(approach).max(u(0., 0.12)),
    );
    if phase < 0. {
        let boots = advance(
            pose,
            StationPose {
                feet: s.approach,
                ..s
            },
            approach,
        );
        super::support(pose, boots);
        return;
    }
    let start = run.length();
    let outer = sill.y / normal.dot(out).max(0.01);
    let outside = (outer + 0.38).min(start);
    let depth = start + (outside - start) * u(0., 0.18) + (outer - outside) * u(0.24, 0.45)
        - outer * u(0.45, 0.74);
    // Keep the toes on the dry side even at a tight diagonal entry.
    // The person can lean forward from their heels at the landing.
    let shoe = outside.max(outer + 0.30);
    let raised = ease((sill.z - s.feet.y) / 0.35);
    let boots = [false, true].map(|trailing| {
        let delay = if trailing { 0.31 } else { 0. };
        let lift = sill.z
            + if trailing {
                0.080 + 0.064 * raised
            } else {
                0.064
            };
        let stride = if trailing { u(0.09, 0.18) } else { u(0., 0.09) };
        let rise = u(0.18 + delay, 0.27 + delay);
        let over = u(0.27 + delay, 0.40 + delay);
        let land = u(0.40 + delay, 0.49 + delay);
        let mut foot = shoe * (1. - over) + (start - shoe).max(0.) * (1. - stride);
        if trailing {
            // Dorsiflexion is limited. Fold the trailing leg behind
            // the body to lift the toe clear of a high rim.
            foot += raised * 0.18 * (u(0.49, 0.55) - u(0.55, 0.64));
        }
        let y =
            lift * (rise - land) + s.feet.y * land + 0.052 * (std::f32::consts::PI * stride).sin();
        Vec2::new(depth - foot, y)
    });
    let height = footing::pelvis(boots, CC0_HIP_Y + s.feet.y);
    let base = s.feet.y * u(0.49, 0.74);
    pose.root_offset = (s.feet + out * depth).with_y(base);
    pose.hips_delta_rot = Quat::IDENTITY;
    pose.hips_delta_pos = Vec3::Y * (height - CC0_HIP_Y - base);
    pose.legs =
        boots.map(|boot| footing::plant(Vec3::new(0., height - CC0_HIP_Y - boot.y, -boot.x)));
    pose.world_ankle_dorsi = [0.; 2];
}

/// Keep the hands low and apart until the turn. Lead with the arm
/// opposite the stepping leg, then draw both elbows in to clear the wall.
pub(super) fn balance(hips: Vec3, phase: f32, sign: f32) -> Vec3 {
    let loading = ease((phase - 0.06) / 0.22) * (1. - ease((phase - 0.67) / 0.15));
    let counter = -sign * (phase * std::f32::consts::TAU).sin() * loading;
    hips + Vec3::new(
        sign * (0.211 + 0.034 * loading),
        0.770 + 0.116 * loading + 0.034 * counter,
        0.146 + 0.105 * loading + 0.048 * counter,
    )
}
