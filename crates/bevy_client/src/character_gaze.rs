//! Restrained two-stage VOR attention for the neck/head and eyes of canonical CC0 v3 rigs.
//! Angles are local to the actor (+Z forward, +Y up), in radians.
use bevy::prelude::{Quat, Vec2, Vec3};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Attention {
    pub head: Vec2,
    pub eyes: Vec2,
}

/// Canonical skeletal joint role for two-stage head + eyeball VOR gaze on CC0 v3 rigs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GazeJointKind {
    Head,
    Eye,
}

/// Classify a canonical CC0 v3 (`Head` under `Neck`/`Neck1`, `L_Eye`/`R_Eye` under `Head`)
/// joint pair for VOR eye & head gaze tracking (zero legacy HM08 `Eye.L`/`Eye.R` reliance).
pub(crate) fn classify_gaze_joint(name: &str, parent_name: &str) -> Option<GazeJointKind> {
    match (name, parent_name) {
        ("L_Eye" | "R_Eye", "Head") => Some(GazeJointKind::Eye),
        ("Head", "Neck" | "Neck1") => Some(GazeJointKind::Head),
        _ => None,
    }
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

/// Use parent axes, since exported left and right CC0 eyeballs carry their own bind rotations.
pub(crate) fn overlay(base: Quat, angles: Vec2) -> Quat {
    (Quat::from_rotation_y(angles.x) * Quat::from_rotation_x(-angles.y) * base).normalize()
}

/// Canonical CC0 v3 `L_Eye`/`R_Eye` joints are authored directly at the eyeball sphere center,
/// requiring zero per-skin inverse-bind pivot offset correction.
pub(crate) fn eye_center_local(_anchor: Vec3) -> Vec3 {
    Vec3::ZERO
}

/// Preserve the eyeball globe center in place while rotating the iris (`center == Vec3::ZERO`
/// on canonical CC0 v3 rigs yields `base` directly with zero translational drift).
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
    fn cc0_eye_and_head_joints_classify_and_revolve_in_place_without_hm08_offsets() {
        // CC0 LOD0 (`72j`: Neck1 -> Head -> L_Eye/R_Eye) and LOD1/2 (`38j`: Neck -> Head).
        assert_eq!(
            classify_gaze_joint("Head", "Neck1"),
            Some(GazeJointKind::Head)
        );
        assert_eq!(
            classify_gaze_joint("Head", "Neck"),
            Some(GazeJointKind::Head)
        );
        assert_eq!(
            classify_gaze_joint("L_Eye", "Head"),
            Some(GazeJointKind::Eye)
        );
        assert_eq!(
            classify_gaze_joint("R_Eye", "Head"),
            Some(GazeJointKind::Eye)
        );
        // Legacy HM08 `Eye.L`/`Eye.R` and unrelated bones are not matched.
        assert_eq!(classify_gaze_joint("Eye.L", "Head"), None);
        assert_eq!(classify_gaze_joint("Eye.R", "Head"), None);
        assert_eq!(classify_gaze_joint("Jaw", "Head"), None);
        assert_eq!(classify_gaze_joint("Head", "Chest"), None);

        // Authored CC0 v3 `L_Eye`/`R_Eye` anchors in Head space pivot directly at globe center.
        for sign in [-1.0_f32, 1.0_f32] {
            let anchor = Vec3::new(0.030445 * sign, 0.033045, 0.087581);
            let center = eye_center_local(anchor);
            assert_eq!(center, Vec3::ZERO);
            let rest = Quat::from_xyzw(0.0, 0.6995554, 0.7145784, 0.0).normalize();
            for step in -26..=26 {
                let next = overlay(rest, Vec2::new(step as f32 * 0.01, 0.14));
                let translation = pivot_translation(anchor, rest, next, Vec3::ONE, center);
                assert_eq!(translation, anchor);
            }
        }
        assert_eq!(eye_center_local(Vec3::NAN), Vec3::ZERO);
        assert_eq!(eye_center_local(Vec3::ZERO), Vec3::ZERO);
    }

    #[test]
    fn eye_bind_rotation_is_preserved_at_rest_and_turns_towards_partner() {
        let rest = Quat::from_xyzw(0.0, 0.6995554, 0.7145784, 0.0).normalize();
        assert!(overlay(rest, Vec2::ZERO).dot(rest).abs() > 0.99999);
        let turned = overlay(rest, Vec2::new(0.18, 0.07));
        let relative = turned * rest.inverse();
        let axis = relative * Vec3::Z;
        assert!(axis.x > 0.17 && axis.y > 0.06);
    }
}
