//! A distance-driven walk layer for both the canonical CC0 v3 `1.72 m` player rig
//! and the headless procedural fallback rig.
use bevy::prelude::*;
use worldgen::Point;

#[cfg(test)]
use super::footing::support_fraction;
use super::footing::{self, SPRINT_STRIDE, STRIDE, Swing, foot_path_for, leg_angles, transfer};
pub use crate::unified_motion::{
    CC0_REST_ANKLE_Y as CC0_ANKLE_Y, CC0_REST_HIP_Y as CC0_HIP_Y,
    CC0_REST_SHIN_LEN as CC0_SHIN_LEN, CC0_REST_THIGH_LEN as CC0_THIGH_LEN,
    stride::CC0_HIPS_REST_Y,
};
const HIP_Y: f32 = 0.735;
const ANKLE_Y: f32 = 0.135;
const THIGH: f32 = 0.345;
const SHIN: f32 = 0.255;

/// Canonical CC0 v3 `LOD0` (`cc0_human_v3_sculpt_lod0.glb`) standing height in metres
/// used identically across ISO and ArchViz (`0.0 m` height jump).
pub const CC0_PLAYER_HEIGHT_M: f32 = 1.72;

#[derive(Default)]
pub(super) struct WalkCycle {
    last: Option<(Point, Vec3)>,
    phase: f32,
    blend: f32,
    heading: f32,
    sprint_01: f32,
    foot_ground_dy: [f32; 2],
    pub(super) foot_ground_pitch: [f32; 2],
    grade: footing::Grade,
    pub(super) hip_half_width: f32,
    climbing_stairs: bool,
}

pub(super) struct WalkPose {
    pub(super) chest_height: f32,
    pub(super) arm_swing: f32,
    pub(super) sprint_01: f32,
    pub(super) legs: [[f32; 3]; 2],
}

/// Analytical 2-bone stance/swing/stair/slope leg IK pose calibrated to the canonical CC0 v3
/// `72`-joint (`1.72 m`) skeleton (`L_Thigh`/`L_Shin`/`L_Foot`/`L_ToeBase` & right equivalents).
#[derive(Clone, Copy, Debug)]
pub(super) struct Cc0WalkPose {
    pub(super) pelvis_dy: f32,
    pub(super) pelvis_sway_x: f32,
    /// Correct-sign pelvic axial twist (`-cos(tau)` advances leading hip forward, `M6`).
    pub(super) pelvis_yaw: f32,
    pub(super) pelvis_roll: f32,
    /// World-space heel contact, support and forefoot roll in radians.
    pub(super) world_ankle_rocker: [f32; 2],
    /// Thigh flexion, knee flexion, ankle bend, toe roll and plane angle.
    pub(super) legs: [[f32; 5]; 2],
}

impl Cc0WalkPose {
    pub(super) fn pelvis_rotation(&self) -> Quat {
        Quat::from_rotation_y(self.pelvis_yaw) * Quat::from_rotation_z(self.pelvis_roll)
    }
}

impl WalkCycle {
    #[inline]
    pub(super) fn phase(&self) -> f32 {
        self.phase
    }

    /// A support change at half a stride lands the right heel. Wrapping
    /// the cycle lands the left. Both advance paths bound catch-up to
    /// less than half a stride, and settling clears blend on a warp.
    pub(super) fn landing_since(&self, previous: f32) -> Option<bool> {
        let right = self.phase >= 0.5;
        (self.blend > 0. && right != (previous >= 0.5)).then_some(right)
    }

    #[inline]
    pub(super) fn blend(&self) -> f32 {
        self.blend
    }

    pub(super) fn effective_stride(&self) -> f32 {
        let base = STRIDE + (SPRINT_STRIDE - STRIDE) * self.sprint_01.clamp(0.0, 1.0);
        if self.climbing_stairs {
            base * 0.78
        } else {
            base * self.grade.stride_factor()
        }
    }

    pub(super) fn shoulders(&self, speed_mps: f32) -> footing::Shoulders {
        footing::Shoulders::at(
            self.phase,
            footing::swing_weight(self.blend, speed_mps),
            self.sprint_01,
        )
    }

    pub fn free_arm(&self, right: bool, speed_mps: f32) -> Swing {
        footing::free_arm(
            self.phase,
            footing::swing_weight(self.blend, speed_mps),
            self.sprint_01,
            right,
            self.hip_half_width,
        )
    }

    pub(super) fn set_gait_and_terrain(
        &mut self,
        sprint_01: f32,
        foot_ground_dy: [f32; 2],
        climbing_stairs: bool,
    ) {
        self.sprint_01 = if sprint_01.is_finite() {
            sprint_01.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.foot_ground_dy = foot_ground_dy.map(|dy| {
            if dy.is_finite() {
                dy.clamp(-0.28, 0.34)
            } else {
                0.0
            }
        });
        self.climbing_stairs = climbing_stairs;
    }

    pub(super) fn half_width(&self) -> f32 {
        footing::half_width(self.blend, self.sprint_01)
    }

    pub(super) fn trunk_pitch(&self) -> f32 {
        self.grade.trunk_pitch() * self.blend
    }

    fn step(&self, phase: f32) -> Vec2 {
        let path = foot_path_for(
            phase,
            self.effective_stride(),
            self.sprint_01,
            self.climbing_stairs,
        );
        (path + Vec2::X * self.grade.offset(1.)) * self.blend
    }

    pub(super) fn foot_forward_offsets(&self) -> [f32; 2] {
        [0.0, 0.5].map(|offset| self.step((self.phase + offset).fract()).x)
    }

    pub(super) fn heel_strike(&self, right: bool) -> Vec3 {
        let phases = [self.phase.fract(), (self.phase + 0.5).fract()];
        let i = usize::from(right);
        let width = self.half_width();
        footing::Rocker::heel(
            self.targets(phases)[i],
            if right { -width } else { width },
            self.foot_ground_pitch[i],
        )
    }

    pub(super) fn settle(&mut self) {
        self.phase = 0.;
        self.blend = 0.;
        self.foot_ground_pitch = [0.; 2];
        self.grade = footing::Grade::default();
    }

    pub(super) fn heading(&self) -> f32 {
        self.heading
    }

    /// Observe the root once in the rebased frame. Both rigs and the
    /// inertial torso response use this distance. A warp is not a step.
    pub(super) fn advance(&mut self, origin: Point, at: Vec3, dt: f32) -> Option<f32> {
        self.grade
            .follow(self.foot_ground_pitch, dt, self.climbing_stairs);
        let Some((prior_origin, prior_at)) = self.last.replace((origin, at)) else {
            self.settle();
            return None;
        };
        let origin_delta = Vec3::new(
            prior_origin.x.saturating_sub(origin.x) as f32,
            0.0,
            prior_origin.y.saturating_sub(origin.y) as f32,
        );
        let last = prior_at + origin_delta;
        let travel = at - last;
        let movement = Vec2::new(travel.x, travel.z);
        let distance = movement.length();
        // Allow steep terrain and full stair riser motion (`|dy| <= 1.85 m`) without resetting
        // `blend = 0`, while still resetting cleanly on teleports or large world jumps.
        if !travel.is_finite() || distance > 2.40 || travel.y.abs() > 1.85 {
            self.settle();
            return None;
        }
        let stride = self.effective_stride();
        let safe_dt = dt.clamp(1.0 / 240.0, 0.10);
        // Reject idle jitter in metres per second. A per-frame threshold
        // erases slow steps on a high-refresh display.
        if distance <= (dt * 0.08).clamp(0.0001, 0.004) {
            if self.climbing_stairs && travel.y.abs() > 0.001 {
                let stair_step = travel.y.abs() * 0.95;
                self.phase = (self.phase + (stair_step / stride).min(1.70 * safe_dt)).fract();
                self.blend = (self.blend + stair_step / 0.18).min(1.);
            } else {
                self.blend = (self.blend - dt * 6.).max(0.);
            }
            return Some(0.);
        }
        let heading = movement.x.atan2(movement.y);
        let align = (heading - self.heading).cos();
        if align < -0.5 {
            // Dt-invariant direction-reversal damping (no frame-rate-dependent hard snap).
            self.blend *= (-28.0 * safe_dt).exp();
        } else if align < 0.45 {
            // Dt-invariant 90-degree corner damping preserving natural stride flow.
            self.blend *= (-8.0 * safe_dt).exp();
        }
        self.heading = heading;
        // Bound catch-up after a hitch without a speed threshold that
        // changes cadence abruptly. The steady 4 m/s run remains locked.
        let phase_step = (distance / stride).min(1.70 * safe_dt / self.grade.stride_factor());
        self.phase = (self.phase + phase_step).fract();
        self.blend = (self.blend + distance / 0.22).min(1.);
        Some(distance)
    }

    fn targets(&self, phases: [f32; 2]) -> [Vec2; 2] {
        std::array::from_fn(|leg| {
            let ph = phases[leg];
            let step = self.step(ph);
            // Foot stations already include the walk blend. Apply the surveyed
            // floor once, including on a slope as the character comes to rest.
            let mut ground = self.foot_ground_dy[leg];
            if self.climbing_stairs {
                let arc = (std::f32::consts::PI * transfer(ph, self.sprint_01)).sin();
                ground = (ground + ground.max(0.) * 0.45 * arc) * self.blend;
            }
            step + Vec2::Y * ground
        })
    }

    pub(super) fn pose(&self) -> WalkPose {
        let phases = [self.phase.fract(), (self.phase + 0.5).fract()];
        let targets = self.targets(phases);
        let max_leg_span = THIGH + SHIN - 0.006 * self.blend;
        let min_leg_span = (THIGH - SHIN).abs() + 0.012;
        let height = targets.into_iter().fold(HIP_Y, |upper, target| {
            let horiz_sq = (target.x * target.x).min(max_leg_span * max_leg_span - 0.01);
            upper.min(ANKLE_Y + target.y + (max_leg_span * max_leg_span - horiz_sq).sqrt())
        });
        let arm_amp = 1.0 + 0.42 * self.sprint_01;
        WalkPose {
            chest_height: height - HIP_Y - 0.018 * self.sprint_01 * self.blend,
            arm_swing: (self.phase * std::f32::consts::TAU).cos() * self.blend * arm_amp,
            sprint_01: self.sprint_01 * self.blend,
            legs: std::array::from_fn(|leg| {
                let target = targets[leg];
                let down = (height - ANKLE_Y - target.y).max(0.06);
                let reach = target.x.hypot(down).clamp(min_leg_span, max_leg_span);
                let axis = -target.x.atan2(down);
                let (thigh, shin) = leg_angles(axis, reach, THIGH, SHIN);
                let sole_comp = -self.foot_ground_pitch[leg];
                [thigh, shin - thigh, -shin + sole_comp]
            }),
        }
    }

    /// Calibrate the sole targets against both hip sockets in the shipped rig.
    pub(super) fn pose_cc0(&self, contrapposto: f32) -> Cc0WalkPose {
        let phases = [self.phase.fract(), (self.phase + 0.5).fract()];
        let targets = self.targets(phases);

        let rocker =
            footing::Rocker::new(phases, self.sprint_01, self.blend, self.foot_ground_pitch);
        let world_ankle_rocker = rocker.angles();
        let pelvis = footing::Pelvis::at(self.phase, self.sprint_01, self.blend, contrapposto, 0.);
        let (dy, legs) = pelvis.plant(targets, rocker);
        Cc0WalkPose {
            pelvis_dy: dy,
            pelvis_sway_x: pelvis.sway,
            pelvis_yaw: pelvis.yaw,
            pelvis_roll: pelvis.roll,
            world_ankle_rocker,
            legs,
        }
    }
}

#[cfg(test)]
impl super::PlayerCc0Pose {
    /// Level ground with a quiet head and a relaxed pair of hands.
    pub(crate) fn stride_sample(
        phase: f32,
        blend: f32,
        sprint_01: f32,
        hip_half_width: f32,
    ) -> Self {
        let cycle = WalkCycle {
            phase,
            blend,
            sprint_01,
            hip_half_width,
            ..default()
        };
        let p = cycle.pose_cc0(0.);
        let arms = [false, true].map(|right| cycle.free_arm(right, 1.68));
        let shoulders = cycle.shoulders(1.68);
        Self {
            hips_delta_rot: p.pelvis_rotation(),
            hips_delta_pos: Vec3::new(p.pelvis_sway_x, p.pelvis_dy, 0.),
            legs: p.legs,
            lock_feet: true,
            world_ankle_dorsi: p.world_ankle_rocker,
            torso_pitch: blend * (0.028 + 0.13 * sprint_01),
            torso_yaw: shoulders.yaw - p.pelvis_yaw,
            torso_roll: shoulders.roll - 0.83 * p.pelvis_roll,
            head_yaw: shoulders.head_yaw(),
            head_roll: shoulders.head_roll(),
            upper_arm_dir: arms.map(|a| a.upper),
            forearm_dir: arms.map(|a| a.lower),
            clavicle_lift: arms.map(|arm| 0.016 + arm.lift),
            finger_splay: arms.map(|a| a.gather),
            wrist_flex: arms.map(|a| a.wrist),
            wrist_roll: arms.map(|a| a.roll),
            wrist_deviation: arms.map(|a| a.deviation),
            finger_curl: arms.map(|a| a.curl.max(0.32)),
            ..default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walk_layer_keeps_a_support_boot_flat_and_in_place() {
        let mut walk = WalkCycle {
            blend: 1.,
            ..default()
        };
        for (leg, start) in [(0, 0.), (1, 0.5)] {
            for sample in 0..50 {
                let phase = sample as f32 / 100.;
                walk.phase = phase + start;
                let pose = walk.pose();
                let [hip, knee, boot] = pose.legs[leg];
                let ankle = Vec3::Y * (HIP_Y + pose.chest_height)
                    - Quat::from_rotation_x(hip) * Vec3::Y * THIGH
                    - Quat::from_rotation_x(hip + knee) * Vec3::Y * SHIN;
                assert!((ankle.y - ANKLE_Y).abs() < 0.0001);
                assert!((ankle.z + phase * STRIDE - footing::landing(STRIDE, 0.)).abs() < 0.0001);
                assert!((hip + knee + boot).abs() < 0.0001);
            }
        }
        assert!(foot_path_for(0.75, STRIDE, 0., false).y > 0.10);
    }

    #[test]
    fn continuous_steps_survive_rebases_but_warps_and_pinned_poses_settle() {
        let origin = Point::new(-110000, 110000);
        let mut walk = WalkCycle::default();
        walk.advance(origin, Vec3::ZERO, 0.02);
        walk.advance(origin, Vec3::Z, 0.02);
        assert_eq!(walk.blend, 1.);
        walk.advance(Point::new(-110048, 110000), Vec3::Z, 0.02);
        assert_eq!(walk.landing_since(0.76), None);
        assert_eq!((walk.phase, walk.blend), (0., 0.));
        walk.advance(origin, Vec3::Z, 0.02);
        walk.advance(origin, Vec3::Z * 2., 0.02);
        walk.advance(origin, Vec3::new(0., 0.16, 2.2), 0.02);
        walk.settle();
        assert_eq!((walk.phase, walk.blend), (0., 0.));
    }

    #[test]
    fn stair_climb_and_origin_rebase_preserve_continuous_blend_and_riser_foot_ik() {
        let origin_a = Point::new(0, 0);
        let mut walk = WalkCycle::default();
        walk.set_gait_and_terrain(0.0, [0.18, -0.04], true);
        walk.advance(origin_a, Vec3::ZERO, 0.02);
        // Climb 0.42 m vertically while advancing 0.35 m horizontally (exceeding the old 0.26 m cap!).
        walk.advance(origin_a, Vec3::new(0.0, 0.42, 0.35), 0.02);
        assert!(
            walk.blend > 0.9,
            "stair traversal must preserve continuous walk blend instead of resetting to 0"
        );
        assert!(walk.phase > 0.0);

        // Seamless origin rebase: world position moves from z=96.20 (origin=0) to z=96.32 (origin=96, local z=0.32).
        let mut rebased = WalkCycle::default();
        rebased.advance(Point::new(0, 0), Vec3::new(0.0, 0.0, 96.0), 0.02);
        rebased.advance(Point::new(0, 0), Vec3::new(0.0, 0.0, 96.20), 0.02);
        let blend_before = rebased.blend;
        rebased.advance(Point::new(0, 96), Vec3::new(0.0, 0.0, 0.32), 0.02);
        assert!(
            rebased.blend >= blend_before,
            "seamless origin rebase must preserve walk blend without snapping stride"
        );

        // Verify dual-foot riser elevation IK plants each stance foot at its sampled tread height
        // (`+0.18 m` upper tread vs `-0.04 m` lower tread) and lifts the swing foot to clear nosing.
        let ankle_y = |pose: &WalkPose, leg: usize| {
            let [hip, knee, _] = pose.legs[leg];
            let v = Vec3::Y * (HIP_Y + pose.chest_height)
                - Quat::from_rotation_x(hip) * Vec3::Y * THIGH
                - Quat::from_rotation_x(hip + knee) * Vec3::Y * SHIN;
            v.y
        };
        walk.phase = 0.20; // leg 0 in stance (+0.18 m riser), leg 1 mid-swing
        let pose_upper = walk.pose();
        let planted_upper = ankle_y(&pose_upper, 0);
        let swing_leg1 = ankle_y(&pose_upper, 1);

        walk.phase = 0.70; // leg 1 in stance (-0.04 m lower tread), leg 0 mid-swing
        let pose_lower = walk.pose();
        let planted_lower = ankle_y(&pose_lower, 1);

        assert!(
            (planted_upper - (ANKLE_Y + 0.18)).abs() < 0.005,
            "upper stance foot ({planted_upper:.3}) must match ANKLE_Y + 0.18 riser"
        );
        assert!(
            (planted_lower - (ANKLE_Y - 0.04)).abs() < 0.005,
            "lower stance foot ({planted_lower:.3}) must match ANKLE_Y - 0.04 tread"
        );
        assert!(
            planted_upper > planted_lower + 0.18,
            "upper stair riser foot ({planted_upper:.3}) must plant higher than lower tread foot ({planted_lower:.3})"
        );
        assert!(
            swing_leg1 > planted_lower + 0.15,
            "stair swing foot ({swing_leg1:.3}) must lift clear above lower tread ({planted_lower:.3})"
        );
    }

    #[test]
    fn the_exported_boot_stays_put_through_load_transfer_and_risers() {
        use super::super::{PlayerCc0Pose, evaluate_player_cc0_bone_char_rot};
        use crate::character_cast::rig_test::{Rig, deform};
        let rig = Rig::load("modular_wardrobe_v3_sculpt");
        let shoes = [rig.mesh(99), rig.mesh(92)];
        for (speed, ground, stairs, rise) in [
            (0., [0.; 2], false, 0.0_f32),
            (0.5, [0.; 2], false, 0.),
            (1., [0.; 2], false, 0.),
            (0., [0.18, -0.04], true, 0.),
            (0.5, [-0.04, 0.18], true, 0.),
            (0., [0.; 2], false, 0.32),
            (0., [0.; 2], false, -0.32),
            (0.5, [0.; 2], false, -0.12),
            (1., [0.; 2], false, 0.25),
        ] {
            let mut walk = WalkCycle::default();
            let pitch = rise.atan();
            walk.foot_ground_pitch = [pitch; 2];
            walk.set_gait_and_terrain(speed, ground, stairs);
            for _ in 0..20 {
                walk.grade.follow([pitch; 2], 0.1, stairs);
            }
            let mut range = (f32::INFINITY, f32::NEG_INFINITY);
            let mut last_dy = None::<f32>;
            let stance = support_fraction(speed);
            let stride = walk.effective_stride();
            for i in 0..=80 {
                let idle = i > 76;
                if idle && (stairs || speed != 0.) {
                    continue;
                }
                walk.phase = i as f32 / 76.;
                walk.blend = if idle { 0. } else { 1. };
                walk.foot_ground_dy = walk.foot_forward_offsets().map(|x| x * rise);
                for (y, base) in walk.foot_ground_dy.iter_mut().zip(ground) {
                    *y += base;
                }
                let solved = walk.pose_cc0(if i % 2 == 0 { 1. } else { -1. });
                if !stairs && !idle {
                    if let Some(previous) = last_dy
                        && speed == 0.
                    {
                        assert!(
                            (previous - solved.pelvis_dy).abs() < 0.0055,
                            "a snapping vertical step at {rise} phase {}",
                            walk.phase
                        );
                    }
                    last_dy = Some(solved.pelvis_dy);
                    range.0 = range.0.min(solved.pelvis_dy);
                    range.1 = range.1.max(solved.pelvis_dy);
                    assert!(
                        range.1 - range.0 < 0.067,
                        "{speed} on {rise}: pelvis {range:?}"
                    );
                }
                let pose = PlayerCc0Pose {
                    hips_delta_rot: solved.pelvis_rotation(),
                    hips_delta_pos: Vec3::new(solved.pelvis_sway_x, solved.pelvis_dy, 0.),
                    legs: solved.legs,
                    lock_feet: true,
                    world_ankle_dorsi: solved.world_ankle_rocker,
                    ..default()
                };
                let palette =
                    rig.evaluate(|role| evaluate_player_cc0_bone_char_rot(role, &pose, 0.));
                let mesh = &shoes[i % 2];
                let vertices = deform(mesh, &palette);
                for (leg, foot) in ["L_Foot", "R_Foot"].iter().enumerate() {
                    let side = if leg == 0 { 1. } else { -1. };
                    let t = (walk.phase + leg as f32 * 0.5).fract();
                    let sole = mesh
                        .indices()
                        .expect("shoe triangles")
                        .iter()
                        .map(|k| vertices[k])
                        .filter(|v| side * v.x > 0.)
                        .map(|v| v.y - rise * v.z)
                        .fold(f32::INFINITY, f32::min)
                        - ground[leg];
                    assert!(
                        sole >= -0.0015,
                        "{foot} speed {speed} phase {t}: penetration {sole}"
                    );
                    if t > stance && !idle {
                        let air = transfer(t, speed);
                        if (0.4..0.6).contains(&air) {
                            assert!(sole > 0.075, "{foot} swing clearance {sole}");
                        }
                        continue;
                    }
                    assert!(
                        sole < 0.0015,
                        "{foot} speed {speed} phase {t}: hover {sole}"
                    );
                    let at = if pose.world_ankle_dorsi[leg] >= pitch {
                        -0.054
                    } else {
                        0.143
                    };
                    let pivot =
                        palette[rig.id(foot)].transform_point3(Vec3::new(side * 0.131_848, 0., at));
                    if t == 0. && !idle {
                        let source = walk.heel_strike(leg == 1);
                        assert!(
                            source.distance(pivot) < 0.001,
                            "{foot} sound at {source}, heel at {pivot}"
                        );
                    }
                    let expected = if idle {
                        0.
                    } else {
                        footing::landing(stride, speed) - t * stride + walk.grade.offset(1.)
                    };
                    let z = expected + at * pitch.cos();
                    let lock = Vec3::new(side * walk.half_width(), ground[leg] + rise * z, z);
                    assert!(
                        pivot.distance(lock) < 0.001,
                        "{foot} speed {speed} phase {t}: slip {pivot} vs {lock}"
                    );
                }
            }
        }
    }

    #[test]
    fn advancing_hip_and_midstance_vault_follow_the_support_leg() {
        let mut walk = WalkCycle {
            blend: 1.,
            ..default()
        };
        walk.phase = 0.52;
        assert!(walk.pose_cc0(0.).legs[0][3] > 0.20);
        walk.phase = 0.;
        let ds = walk.pose_cc0(0.);
        walk.phase = 0.25;
        let ms = walk.pose_cc0(0.);
        // A little residual flex absorbs the step. A permanently bent
        // support knee makes a walk read as a shuffle.
        assert!((0.09..0.24).contains(&ms.legs[0][1]), "{:?}", ms.legs[0]);
        let mut previous = ds.pelvis_dy;
        let mut flexion = 0.0_f32;
        for i in 1..=120 {
            walk.phase = i as f32 / 120.;
            let pose = walk.pose_cc0(0.);
            let y = pose.pelvis_dy;
            // Straightening the unloaded knee twice gives a visible kick
            // behind the body, even when both contacts are exact.
            if (0.36..0.68).contains(&walk.phase) {
                let knee = pose.legs[0][1];
                flexion = flexion.max(knee);
                assert!(
                    flexion - knee < 2.0_f32.to_radians(),
                    "knee reverses during toe-off at {}: {flexion} to {knee}",
                    walk.phase
                );
            }
            assert!((y - previous).abs() < 0.0045, "step {i}: {previous} to {y}");
            previous = y;
        }
        assert!(
            ds.pelvis_yaw < -0.04,
            "M6: leading L hip at phase=0 must twist forward (pelvis_yaw < 0), got {}",
            ds.pelvis_yaw
        );
        assert!(
            (0.025..0.065).contains(&(ms.pelvis_dy - ds.pelvis_dy)),
            "vault between double support and mid-stance must be visible in the solved pelvis, got {} to {}",
            ds.pelvis_dy,
            ms.pelvis_dy
        );
    }
    #[test]
    fn quiet_shuffles_keep_full_foot_phase_without_full_arm_swing() {
        let origin = Point::new(28, -903);
        for hz in [15, 60, 144] {
            let dt = 1. / hz as f32;
            let mut slow = WalkCycle::default();
            slow.advance(origin, Vec3::ZERO, dt);
            for i in 1..=hz * 3 {
                slow.advance(origin, Vec3::Z * (0.18 * i as f32 * dt), dt);
            }
            assert_eq!(slow.blend(), 1.);
            assert!((slow.phase() * slow.effective_stride() - 0.54).abs() < 1e-4);
            for right in [false, true] {
                let hand = |speed| {
                    let swing = slow.free_arm(right, speed);
                    0.25 * swing.upper + 0.242 * swing.lower
                };
                let reach = hand(0.).distance(hand(0.18));
                let brisk = hand(0.).distance(hand(1.68));
                assert!(
                    reach > 0.005 && reach < 0.26 * brisk,
                    "{hz}: {reach} vs {brisk}"
                );
                assert!(slow.shoulders(0.18).yaw.abs() < 0.018);
            }
        }
    }

    #[test]
    fn free_hands_counter_their_own_leg_and_keep_a_soft_elbow_through_the_whole_stride() {
        use super::super::{PlayerCc0Pose, evaluate_player_cc0_bone_char_rot};
        use crate::character_cast::rig_test::Rig;
        let rig = Rig::load("cc0_human_v3_sculpt_lod0");
        for run in [0., 0.4, 1.] {
            let mut walk = WalkCycle {
                blend: 1.,
                sprint_01: run,
                ..default()
            };
            let mut previous = walk.free_arm(false, 1.68);
            let mut bend = (f32::INFINITY, 0.0_f32);
            let mut wrist = (f32::INFINITY, f32::NEG_INFINITY);
            for i in 0..=120 {
                walk.phase = i as f32 / 120.;
                let left = walk.free_arm(false, 1.68);
                let right = walk.free_arm(true, 1.68);
                if run == 0. {
                    // The forward wrist rises after it clears the hip.
                    // Check that the elbow actually hinges and the torso
                    // turn hasn't leaked into the gaze of the skinned rig.
                    let pose = PlayerCc0Pose::stride_sample(walk.phase, 1., run, 0.222);
                    let skin = rig.evaluate(|r| evaluate_player_cc0_bone_char_rot(r, &pose, 0.));
                    let point = |name| rig.point(&skin, name);
                    let shoulder = point("L_UpperArm");
                    let elbow = point("L_Forearm");
                    let palm = point("L_Hand");
                    let angle = (elbow - shoulder).angle_between(palm - elbow);
                    bend.0 = bend.0.min(angle);
                    bend.1 = bend.1.max(angle);
                    let y = palm.y - pose.hips_delta_pos.y;
                    wrist.0 = wrist.0.min(y);
                    wrist.1 = wrist.1.max(y);
                    let gaze = skin[rig.id("Head")].transform_vector3(Vec3::Z);
                    assert!(gaze.x.abs() < 0.032, "head wobble at {i}: {gaze:?}");
                    if i == 0 || i == 60 {
                        let dir = if i == 0 { -1. } else { 1. };
                        assert!(dir * (shoulder.z - point("R_UpperArm").z) > 0.020);
                    }
                }
                if i == 0 || i == 60 {
                    let (leading, trailing) = if i == 0 { (right, left) } else { (left, right) };
                    assert!(leading.upper.z > 0.10 && trailing.upper.z < -0.28);
                    assert!(leading.lower.z > trailing.lower.z);
                }
                for arm in [left, right] {
                    assert!(arm.upper.is_normalized() && arm.lower.is_normalized());
                    assert!((0.16..1.6).contains(&arm.upper.angle_between(arm.lower)));
                    assert!((0.28..0.6).contains(&arm.curl));
                }
                let hand = |a: Swing| 0.25 * a.upper + 0.242 * a.lower;
                assert!(hand(left).distance(hand(previous)) < 0.022);
                previous = left;
            }
            if run == 0. {
                assert!(bend.1 - bend.0 > 0.205, "elbow excursion {bend:?}");
                // The hand trails the forearm in opposite directions
                // as it passes the hip on its way out and back.
                walk.phase = 0.25;
                let outward = walk.free_arm(false, 1.68).deviation;
                walk.phase = 0.75;
                let returning = walk.free_arm(false, 1.68).deviation;
                assert!(outward < -0.16 && returning > 0.);
                assert!(
                    (0.042..0.082).contains(&(wrist.1 - wrist.0)),
                    "wrist {wrist:?}"
                );
            }
        }
    }
}
