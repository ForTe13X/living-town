//! Restrained two-stage VOR attention for the neck/head and eyes of canonical CC0 v3 rigs,
//! including deterministic crosswalk curb-pause look-left-right eye-lead saccades (`P26`).
//! Angles are local to the actor (+Z forward, +Y up), in radians.
use bevy::prelude::{Quat, Vec2, Vec3};
use sandbox_world::biomech_v12::{CrosswalkCurbScan, CurbScanPhase, evaluate_crosswalk_curb_scan};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Attention {
    pub head: Vec2,
    pub eyes: Vec2,
}

impl Attention {
    /// A fitted task that controls the head leaves eye motion available.
    /// Blend out the social turn for as long as the contact owns the pose.
    pub(crate) fn follow_contact(mut self, eyes: Vec2, weight: f32) -> Self {
        let w = weight.clamp(0., 1.);
        self.head *= 1. - w;
        self.eyes = self.eyes.lerp(eyes, w);
        self
    }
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

/// Layer a live [`CrosswalkCurbScan`] eye-lead-head traffic check cleanly onto base [`Attention`].
pub(crate) fn layer_curb_scan_onto_attention(
    base: Attention,
    scan: CrosswalkCurbScan,
) -> Attention {
    match scan.phase {
        CurbScanPhase::Inactive => base,
        CurbScanPhase::ApproachDecel => Attention {
            head: Vec2::new(
                base.head.x,
                (base.head.y + scan.gaze_pitch_rad * 0.65).clamp(-0.22, 0.18),
            ),
            eyes: Vec2::new(
                base.eyes.x,
                (base.eyes.y + scan.gaze_pitch_rad * 0.35).clamp(-0.18, 0.16),
            ),
        },
        _ if scan.active => {
            // Preserve the full ±24–34° cervical head turn and ±38–52° eye-lead total saccade.
            let head = Vec2::new(
                scan.head_yaw_rad.clamp(-0.62, 0.62),
                (scan.gaze_pitch_rad * 0.70).clamp(-0.20, 0.18),
            );
            let eyes = Vec2::new(
                scan.eye_local_yaw_rad.clamp(-0.75, 0.75),
                (scan.gaze_pitch_rad * 0.30).clamp(-0.18, 0.16),
            );
            Attention { head, eyes }
        }
        CurbScanPhase::ClearToCross
        | CurbScanPhase::LookNearTraffic
        | CurbScanPhase::LookFarTraffic
        | CurbScanPhase::LookNearRecheck => base,
    }
}

/// Evaluate two-stage head + eyeball [`Attention`] with optional crosswalk curb-pause look-left-right
/// eye-lead saccade layering (`evaluate_crosswalk_curb_scan`).
pub(crate) fn attention_with_curb_scan(
    angles: Option<Vec2>,
    reading: bool,
    turn_compensation: f32,
    dist_to_curb_m: Option<f32>,
    dwell_s: f32,
    drive_on_right: bool,
) -> (Attention, CrosswalkCurbScan) {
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
    let base = Attention { head, eyes };
    let scan = dist_to_curb_m.map_or_else(
        || evaluate_crosswalk_curb_scan(f32::INFINITY, 0.0, drive_on_right),
        |dist| evaluate_crosswalk_curb_scan(dist, dwell_s, drive_on_right),
    );
    (layer_curb_scan_onto_attention(base, scan), scan)
}

pub(crate) fn attention(angles: Option<Vec2>, reading: bool, turn_compensation: f32) -> Attention {
    attention_with_curb_scan(angles, reading, turn_compensation, None, 0.0, true).0
}

/// Look partway into the next turn. Use the same signed yaw rate as
/// the body. Fast travel moves the point of regard further up the path.
pub(crate) fn route_attention(speed: f32, rate: f32, stairs: bool) -> Option<Vec2> {
    if !speed.is_finite() || !rate.is_finite() || speed < 0.08 {
        return None;
    }
    let lead = (rate * 0.13).clamp(-0.37, 0.37);
    let pitch = if stairs {
        -0.245
    } else {
        -0.14 / (1. + speed * 0.31)
    };
    Some(Vec2::new(lead, pitch) * (speed / 0.75).min(1.))
}

/// Attend to the path of the next footfalls. On the descent the
/// next landing is lower in the field of view. Release the target as
/// the last board comes underfoot, before its bearing becomes noisy.
pub(crate) fn stair_attention(local: Vec3) -> Attention {
    let run = local.x.hypot(local.z);
    let slope = local.y.atan2(run.max(0.20));
    let yaw = local.x.atan2(local.z.max(0.16)).clamp(-0.66, 0.66);
    let pitch = (-0.37 + 0.30 * slope).clamp(-0.62, -0.17);
    let angle = Vec2::new(yaw, pitch) * (run / 0.22).min(1.);
    Attention {
        head: angle * 0.62,
        eyes: angle * 0.38,
    }
}

pub(crate) fn settle(current: Vec2, goal: Vec2, dt: f32, eye: bool) -> Vec2 {
    let rate = if eye { 25.0 } else { 7.0 };
    current.lerp(goal, 1.0 - (-rate * dt.clamp(0.0, 0.1)).exp())
}

/// Use parent axes, since exported left and right CC0 eyeballs carry their own bind rotations.
pub(crate) fn overlay(base: Quat, angles: Vec2) -> Quat {
    (Quat::from_rotation_y(angles.x) * Quat::from_rotation_x(-angles.y) * base).normalize()
}

/// Keep the fitted globe centre fixed as the iris turns. The pivot
/// in the character manifest is expressed in the eye joint's bind axes.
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
    fn contact_eases_out_social_turns_and_keeps_the_eye_target() {
        let social = attention(Some(Vec2::new(-0.71, 0.34)), false, 0.04);
        assert_ne!(social.head, Vec2::ZERO);
        let dish = Vec2::new(-0.04, -0.15);
        assert_eq!(social.follow_contact(dish, 0.), social);
        assert_eq!(social.follow_contact(dish, 0.5).head, social.head * 0.5);
        let held = social.follow_contact(dish, 1.);
        assert_eq!(held.head, Vec2::ZERO);
        assert!(held.eyes.distance(dish) < 1e-6);
    }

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
    fn gaze_anticipates_turns_and_follows_nearer_treads_on_stairs() {
        assert!(route_attention(0., 4., false).is_none());
        let flat = route_attention(1.7, 2., false).unwrap();
        let steps = route_attention(1.7, -2., true).unwrap();
        let run = route_attention(4., 0., false).unwrap();
        assert!(flat.x > 0. && steps.x == -flat.x && run.x == 0.);
        assert!(steps.y < flat.y && flat.y < run.y && run.y < 0.);

        let up = stair_attention(Vec3::new(-0.38, 0.35, 0.55));
        let down = stair_attention(Vec3::new(0.38, -0.35, 0.55));
        assert!(down.head.y < up.head.y && up.head.y < 0.);
        assert!(down.eyes.y < up.eyes.y && up.eyes.y < 0.);
        assert!(down.head.x > 0. && up.head.x == -down.head.x);
        assert!(down.eyes.x > 0. && up.eyes.x == -down.eyes.x);
        assert_eq!(stair_attention(Vec3::ZERO), Attention::default());
    }

    #[test]
    fn cc0_eye_and_head_joints_hold_the_baked_pivot_through_turns() {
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

        let body = crate::character_registry::CharacterManifest::canonical_fallback()
            .bodies
            .lod0;
        assert_eq!(body.eye_pivot("Head"), Vec3::ZERO);
        let rest = Quat::from_xyzw(0.0, 0.6995554, 0.7145784, 0.0).normalize();
        for (name, sign) in [("L_Eye", 1.0), ("R_Eye", -1.0)] {
            let anchor = Vec3::new(0.030445 * sign, 0.033045, 0.087581);
            let centre = body.eye_pivot(name);
            assert!((0.006..0.012).contains(&centre.length()));
            let scale = Vec3::new(1.04, 0.98, 1.);
            let fixed = anchor + rest * (scale * centre);
            for step in -75..=75 {
                let next = overlay(rest, Vec2::new(step as f32 * 0.01, 0.14));
                let translation = pivot_translation(anchor, rest, next, scale, centre);
                assert!((translation + next * (scale * centre)).distance(fixed) < 1e-7);
            }
        }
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

    #[test]
    fn curb_scan_layers_eye_lead_look_left_right_onto_attention_for_both_traffic_hands() {
        let base_angles = sight_angles(Vec3::new(0.25, 0.04, 2.0));
        let base = attention(base_angles, false, 0.0);

        // Far from curb (> 2.2 m): attention is bit-identical to baseline.
        let (far_att, far_scan) =
            attention_with_curb_scan(base_angles, false, 0.0, Some(5.0), 0.0, true);
        assert!(!far_scan.active);
        assert_eq!(far_att, base);

        // Approach decel (1.4 m): downward curb glance added without hijacking social yaw.
        let (app_att, app_scan) =
            attention_with_curb_scan(base_angles, false, 0.0, Some(1.4), 0.0, true);
        assert!(!app_scan.active);
        assert_eq!(app_att.head.x, base.head.x);
        assert!(app_att.head.y < base.head.y);
        assert!(app_scan.speed_scale < 0.95);

        // Active curb pause (0.35 m): drive_on_right looks LEFT first (+), then RIGHT (-).
        let (left_att, left_scan) =
            attention_with_curb_scan(base_angles, false, 0.0, Some(0.35), 0.42, true);
        assert!(left_scan.active && left_scan.speed_scale < 0.25);
        let total_left_deg = (left_att.head.x + left_att.eyes.x).to_degrees();
        let head_left_deg = left_att.head.x.to_degrees();
        assert!((38.0..=52.0).contains(&total_left_deg));
        assert!((24.0..=34.0).contains(&head_left_deg));
        assert!(
            left_att.eyes.x > 0.0,
            "eyes must lead head toward near lane"
        );

        let (right_att, right_scan) =
            attention_with_curb_scan(base_angles, false, 0.0, Some(0.35), 1.15, true);
        assert!(right_scan.active && right_scan.speed_scale < 0.25);
        let total_right_deg = -(right_att.head.x + right_att.eyes.x).to_degrees();
        let head_right_deg = -right_att.head.x.to_degrees();
        assert!((38.0..=52.0).contains(&total_right_deg));
        assert!((24.0..=34.0).contains(&head_right_deg));

        // Left-hand traffic mirrors the first glance toward the RIGHT (-).
        let (uk_att, uk_scan) =
            attention_with_curb_scan(base_angles, false, 0.0, Some(0.35), 0.42, false);
        assert!(uk_scan.active);
        assert!((uk_att.head.x + left_att.head.x).abs() < 1e-4);
        assert!((uk_att.eyes.x + left_att.eyes.x).abs() < 1e-4);
    }
}
