//! Restrained two-stage attention for the neck and weighted eyes of a standing rig.
//! Angles are local to the actor (+Z forward, +Y up), in radians.
use bevy::prelude::{Quat, Vec2, Vec3};

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Attention {
    pub head: Vec2,
    pub eyes: Vec2,
}

pub(crate) fn sight_angles(local: Vec3) -> Option<Vec2> {
    let distance_sq = local.length_squared();
    if !(0.2_f32.powi(2)..=5.0_f32.powi(2)).contains(&distance_sq)
        || local.y.abs() > 1.15
        || local.z <= 0.0
    {
        return None;
    }
    let horizontal = local.x.hypot(local.z);
    let yaw = local.x.atan2(local.z);
    let pitch = local.y.atan2(horizontal);
    (yaw.abs() <= 1.16 && pitch.abs() <= 0.65).then_some(Vec2::new(yaw, pitch))
}

pub(crate) fn attention(angles: Option<Vec2>, reading: bool, turn_compensation: f32) -> Attention {
    let turn = (turn_compensation * 0.45).clamp(-0.13, 0.13);
    let target = if reading {
        Vec2::new(0.0, -0.30)
    } else {
        angles.filter(|v| v.is_finite()).unwrap_or(Vec2::ZERO)
    };
    let head = Vec2::new(
        (target.x * 0.57 + turn).clamp(-0.40, 0.40),
        (target.y * 0.54).clamp(-0.18, 0.18),
    );
    let eyes = (target - head).clamp(Vec2::new(-0.26, -0.16), Vec2::new(0.26, 0.16));
    Attention { head, eyes }
}

pub(crate) fn settle(current: Vec2, goal: Vec2, dt: f32, eye: bool) -> Vec2 {
    let rate = if eye { 25.0 } else { 7.0 };
    current.lerp(goal, 1.0 - (-rate * dt.clamp(0.0, 0.1)).exp())
}

/// Use parent axes, since the exported left and right eyeballs have their own bind rotations.
pub(crate) fn overlay(base: Quat, angles: Vec2) -> Quat {
    (Quat::from_rotation_y(angles.x) * Quat::from_rotation_x(-angles.y) * base).normalize()
}

/// Eye centres in the local joint coordinates of the four HM08 skins. Each row pairs
/// the absolute left/right anchor in Head space with a least-squares sphere centre,
/// in millimetres. The latter is transformed through the inverse bind matrix.
/// An unfamiliar rig must retain its authored pivot. Check the anchor once at bind time.
pub(crate) fn eye_center_local(anchor: Vec3) -> Vec3 {
    const CALIBRATIONS: [([f32; 3], [f32; 3]); 4] = [
        ([30.064, 27.624, 83.251], [0.012, -9.286, 0.339]), // Claire
        ([30.683, 30.230, 84.596], [-0.008, -9.553, 0.376]), // Elena
        ([31.518, 39.814, 95.332], [1.165, -9.131, 1.066]), // Julien
        ([31.463, 39.915, 94.865], [1.100, -9.139, 1.096]), // Marcus
    ];
    let measured = Vec3::new(anchor.x.abs(), anchor.y, anchor.z) * 1000.0;
    for (expected, offset) in CALIBRATIONS {
        if measured.distance_squared(Vec3::from_array(expected)) < 0.1 * 0.1 {
            return Vec3::new(anchor.x.signum() * offset[0], offset[1], offset[2]) * 0.001;
        }
    }
    Vec3::ZERO
}

/// Hold the fitted globe centre in place while rotating the iris. Recompute from the
/// sampled clip transform each frame. Applying the correction cumulatively causes drift.
pub(crate) fn pivot_translation(
    base: Vec3,
    rotation: Quat,
    next: Quat,
    scale: Vec3,
    center: Vec3,
) -> Vec3 {
    let local = scale * center;
    base + (rotation * local - next * local)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attention_rejects_targets_behind_on_other_floors_or_out_of_range() {
        assert!(sight_angles(Vec3::NEG_Z).is_none());
        assert!(sight_angles(Vec3::new(0., 2.85, 2.0)).is_none());
        assert!(sight_angles(Vec3::Z * 8.0).is_none());
        assert!(sight_angles(Vec3::ZERO).is_none());
        assert!(sight_angles(Vec3::NAN).is_none());
        let near = sight_angles(Vec3::new(0.4, 0.18, 1.8)).expect("visible partner");
        assert!(near.x > 0.0 && near.y > 0.0);
        let pose = attention(Some(near), false, 0.0);
        assert!((pose.head + pose.eyes - near).length() < 0.0001);
        let page = attention(Some(near), true, 0.0);
        assert!(page.eyes.y < 0.0 && page.eyes.x == 0.0);
        let idle = attention(None, false, 0.0);
        assert_eq!(idle.head, Vec2::ZERO);
        assert_eq!(idle.eyes, Vec2::ZERO);
    }

    #[test]
    fn eyes_lead_head_and_damping_is_independent_of_capture_rate() {
        let goal = Vec2::new(0.23, -0.08);
        let step = |eye| settle(Vec2::ZERO, goal, 1.0 / 60.0, eye);
        assert!(step(true).length() > step(false).length());
        let simulate =
            |fps| (0..fps).fold(Vec2::ZERO, |p, _| settle(p, goal, 1.0 / fps as f32, false));
        assert!((simulate(30) - simulate(60)).length() < 1e-5);
        let extreme = attention(Some(Vec2::splat(10.0)), false, 0.7);
        assert!(extreme.eyes.x <= 0.26 && extreme.head.x <= 0.40);
        assert_eq!(settle(goal, Vec2::ZERO, 0.0, false), goal);
    }

    #[test]
    fn both_globes_of_each_calibrated_skin_revolve_in_place() {
        for (x, y, z) in [
            (30.064, 27.624, 83.251),
            (30.683, 30.230, 84.596),
            (31.518, 39.813, 95.332),
            (31.463, 39.915, 94.866),
        ] {
            for sign in [-1.0, 1.0] {
                let anchor = Vec3::new(x * sign, y, z) * 0.001;
                let center = eye_center_local(anchor);
                assert!((0.009..0.010).contains(&center.length()));
                let rest = Quat::from_xyzw(0.0, 0.696625, 0.717436, 0.0).normalize();
                let scale = Vec3::new(1.0, 0.9999997, 1.0);
                let fixed = anchor + rest * (scale * center);
                for step in -26..=26 {
                    let next = overlay(rest, Vec2::new(step as f32 * 0.01, 0.14));
                    let translation = pivot_translation(anchor, rest, next, scale, center);
                    assert!(fixed.distance(translation + next * (scale * center)) < 1e-7);
                    if step == 26 {
                        assert!(fixed.distance(anchor + next * (scale * center)) > 0.002);
                    }
                }
                assert_eq!(pivot_translation(anchor, rest, rest, scale, center), anchor);
                assert_eq!(eye_center_local(anchor + Vec3::Y * 0.001), Vec3::ZERO);
            }
        }
        assert_eq!(eye_center_local(Vec3::NAN), Vec3::ZERO);
        assert_eq!(eye_center_local(Vec3::ZERO), Vec3::ZERO);
    }

    #[test]
    fn eye_bind_rotation_is_preserved_at_rest_and_turns_towards_partner() {
        let rest = Quat::from_xyzw(0.0, 0.696625, 0.717436, 0.0).normalize();
        assert!(overlay(rest, Vec2::ZERO).dot(rest).abs() > 0.99999);
        let turned = overlay(rest, Vec2::new(0.18, 0.07));
        let relative = turned * rest.inverse();
        let axis = relative * Vec3::Z;
        assert!(axis.x > 0.17 && axis.y > 0.06);
    }
}
