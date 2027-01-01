//! A distance-driven walk layer for both the canonical CC0 v3 `1.72 m` player rig
//! and the headless procedural fallback rig.
use crate::assembly_view::stairwell::TreadPose;
use bevy::prelude::*;
use worldgen::Point;

#[cfg(test)]
use super::footing::support_fraction;
use super::footing::{self, SPRINT_STRIDE, STRIDE, Swing, leg_angles, transfer};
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

/// Preserve the incoming gait until each shoe has taken its first
/// step. The heel or ball can still be bearing weight on the flat.
struct StairEntry {
    yaw: f32,
    phase: f32,
    run: f32,
    weight: f32,
    roll: [f32; 2],
    offsets: [Vec3; 2],
}

impl StairEntry {
    fn capture(walk: &WalkCycle) -> Option<Self> {
        let yaw = walk.tracks.facing()?;
        let roll = walk.rocker().angles();
        let soles = walk.targets();
        let offsets = [0, 1].map(|i| {
            Quat::from_rotation_y(yaw) * (soles[i] + footing::Rocker::pivot_point(roll[i]))
        });
        Some(Self {
            yaw,
            phase: walk.phase,
            run: walk.sprint_01,
            weight: walk.blend,
            roll,
            offsets,
        })
    }

    fn support(&self) -> usize {
        // Running can leave both shoes airborne. Use the leading
        // heel in the last part of its descent.
        usize::from((self.phase + 0.11 * self.run).fract() >= 0.5)
    }

    fn transfer(&self, step: &mut TreadPose, yaw: f32, weight: f32) {
        let local = Quat::from_rotation_y(-yaw);
        let old = local * Quat::from_rotation_y(self.yaw) * Vec3::Z;
        let swivel = old.x.atan2(old.z).clamp(-0.38, 0.38);
        for i in 0..2 {
            // One transfer per shoe. The supporting foot releases
            // one beat after the free foot, over the same swing arc.
            let loaded = i == step.first;
            let delay = if loaded { 1. } else { 0. };
            let keep = 1. - TreadPose::sweep(step.beat - delay);
            let angle = swivel + (step.yaw[i] - swivel) * weight;
            let pivot = Quat::from_rotation_y(angle) * footing::Rocker::pivot_point(self.roll[i]);
            let delta = local * self.offsets[i] - pivot;
            let drop = if loaded { step.ease_in(0.25) } else { weight };
            let foot = step.feet[i] + (delta * keep).with_y(delta.y * (1. - drop));

            // A turn can put the incoming footprint across the other
            // boot. Leave room for the inside toe and soften overreach.
            let side = if i == 0 { 1. } else { -1. };
            let inside = 0.068 + (-side * angle.sin() * 0.162).max(0.);
            let x = side * (side * foot.x).clamp(inside, 0.33);
            let z = foot.z + (foot.z.clamp(-0.42, 0.42) - foot.z) * weight;
            step.feet[i] =
                Vec3::new(x, foot.y, z).lerp(foot, TreadPose::sweep((step.beat - 1.55) / 0.45));
            step.yaw[i] = angle;
            step.roll[i] = self.roll[i] + (step.roll[i] - self.roll[i]) * weight;
        }
    }
}

#[derive(Default)]
pub(super) struct WalkCycle {
    tread: Option<TreadPose>,
    arrival: Option<StairEntry>,
    tracks: footing::Tracks,
    pub(super) landing: Option<bool>,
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

    /// Crossing half a stride lands the right heel, wrapping lands
    /// the left. Select the initial support before counting contacts.
    fn travel(&mut self, step: f32) {
        let right = self.phase >= 0.5;
        self.phase = (self.phase + step).fract();
        self.landing = (right != (self.phase >= 0.5)).then_some(!right);
    }

    #[inline]
    pub(super) fn blend(&self) -> f32 {
        self.blend * self.blend * (3. - 2. * self.blend)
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
            footing::swing_weight(self.blend(), speed_mps),
            self.sprint_01,
        )
    }

    pub fn free_arm(&self, right: bool, speed_mps: f32) -> Swing {
        footing::free_arm(
            self.phase,
            footing::swing_weight(self.blend(), speed_mps),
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
        if climbing_stairs && !self.climbing_stairs {
            self.arrival = StairEntry::capture(self);
        } else if !climbing_stairs && self.tread.is_some() {
            self.settle();
        }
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

    pub(super) fn trunk_pitch(&self) -> f32 {
        self.grade.trunk_pitch() * self.blend()
    }

    fn stride(&self) -> footing::Stride {
        footing::Stride {
            phase: self.phase,
            length: self.effective_stride(),
            run: self.sprint_01,
            blend: self.blend(),
            grade: self.grade,
            stairs: self.climbing_stairs,
        }
    }

    pub(super) fn place(&mut self, yaw: f32, dt: f32, fitted: bool) {
        if fitted {
            self.tracks.reset();
        } else {
            self.tracks.place(self.stride(), yaw, 1., dt);
        }
    }

    pub(super) fn turn_limit(&self, error: f32) -> f32 {
        if self.tread.is_some_and(|s| s.step == 0) {
            // Use the first beat for a change of heading. Keep a
            // reversal within reach before the next heel lands.
            (2.7 * error.abs() + 0.35).clamp(4.4, 8.)
        } else {
            8.
        }
    }

    pub(super) fn climb(
        &mut self,
        flight: &crate::assembly_view::stairwell::Flight,
        t: f32,
        up: bool,
        yaw: f32,
    ) {
        let first = self.tread.map_or_else(
            || self.arrival.as_ref().map_or(0, StairEntry::support),
            |p| p.first,
        );
        let mut pose = flight.pose(t, up, yaw, first);
        self.landing = self
            .tread
            .filter(|old| old.step < pose.step)
            .map(|_| !(pose.step + first).is_multiple_of(2));
        self.phase = ((pose.beat + first as f32) * 0.5).fract();
        self.sprint_01 = 0.;
        self.blend = pose.weight;

        if pose.step < 2
            && let Some(entry) = &mut self.arrival
        {
            if self.tread.is_none() {
                // Convert the observed pivot positions to offsets from
                // the marks on the landing once, in the flight frame.
                for (p, mark) in entry.offsets.iter_mut().zip(flight.entry_marks(t, up)) {
                    *p -= mark;
                }
            }
            let blend = pose.ease_in(0.72);
            self.sprint_01 = entry.run * (1. - blend);
            self.blend = entry.weight + (1. - entry.weight) * blend;
            let lag = (entry.phase - first as f32 * 0.5 + 0.5).rem_euclid(1.) - 0.5;
            self.phase = (self.phase + lag * (1. - pose.ease_in(1.5))).rem_euclid(1.);
            entry.transfer(&mut pose, yaw, blend);
        }
        self.tread = Some(pose);
    }

    pub(super) fn shoe_yaw(&self) -> [f32; 2] {
        self.tread.map_or([0.; 2], |step| step.yaw)
    }

    pub(super) fn footprints(&self) -> [Vec2; 2] {
        self.tracks.soles(self.stride()).map(|p| p.xz())
    }

    pub(super) fn heel_strike(&self, right: bool) -> Vec3 {
        let i = usize::from(right);
        let sole = self.targets()[i];
        let heel = footing::Rocker::heel(Vec3::ZERO, self.foot_ground_pitch[i]);
        sole + Quat::from_rotation_y(self.shoe_yaw()[i]) * heel
    }

    pub(super) fn settle(&mut self) {
        self.tread = None;
        self.arrival = None;
        self.tracks.reset();
        self.landing = None;
        self.phase = 0.;
        self.blend = 0.;
        self.foot_ground_pitch = [0.; 2];
        self.grade = footing::Grade::default();
    }

    pub(super) fn heading(&self) -> f32 {
        self.heading
    }

    pub(super) fn face_flight(
        &mut self,
        flight: &crate::assembly_view::stairwell::Flight,
        progress: f32,
        up: bool,
    ) {
        if let Some(angle) = flight.bearing(progress, up) {
            self.heading = angle;
        }
    }

    /// Observe the root once in the rebased frame. Both rigs and the
    /// inertial torso response use this distance. A warp is not a step.
    pub(super) fn advance(&mut self, origin: Point, at: Vec3, dt: f32) -> Option<f32> {
        self.grade
            .follow(self.foot_ground_pitch, dt, self.climbing_stairs);
        self.landing = None;
        let Some(travel) = self.tracks.observe(origin, at) else {
            self.settle();
            return None;
        };
        if self.climbing_stairs
            && self.tread.is_none()
            && let Some(entry) = &mut self.arrival
        {
            for pivot in &mut entry.offsets {
                *pivot -= travel;
            }
        }
        let movement = travel.xz();
        let distance = movement.length();
        let stride = self.effective_stride();
        let safe_dt = dt.clamp(1.0 / 240.0, 0.10);
        if !self.tracks.moving(dt) {
            if self.climbing_stairs && travel.y.abs() > 0.001 {
                let stair_step = travel.y.abs() * 0.95;
                self.travel((stair_step / stride).min(1.70 * safe_dt));
                self.blend = (self.blend + stair_step / 0.18).min(1.);
            } else {
                self.blend = (self.blend - dt / footing::STOP_SECONDS).max(0.);
            }
            return Some(0.);
        }
        let heading = movement.x.atan2(movement.y);
        if self.blend == 0. && !self.climbing_stairs {
            self.phase = self.tracks.departure(heading, self.sprint_01);
        }
        self.heading = heading;
        // Bound catch-up after a hitch without a speed threshold that
        // changes cadence abruptly. The steady 4 m/s run remains locked.
        let phase_step = (distance / stride).min(1.70 * safe_dt / self.grade.stride_factor());
        self.travel(phase_step);
        // Let the knee load over the first fraction of a step, including
        // when running straight from rest.
        let departure = 0.24 + 0.38 * self.sprint_01;
        self.blend = (self.blend + distance / departure).min(1.);
        Some(distance)
    }

    fn targets(&self) -> [Vec3; 2] {
        if let Some(step) = self.tread {
            return step.feet;
        }
        let stride = self.stride();
        let steps = self.tracks.soles(stride);
        let phases = stride.phases();
        std::array::from_fn(|leg| {
            let ph = phases[leg];
            // Foot stations already include the walk blend. Apply the surveyed
            // floor once, including on a slope as the character comes to rest.
            let mut ground = self.foot_ground_dy[leg];
            if self.climbing_stairs {
                let arc = (std::f32::consts::PI * transfer(ph, self.sprint_01)).sin();
                ground = (ground + ground.max(0.) * 0.45 * arc) * self.blend();
            }
            steps[leg] + Vec3::Y * ground
        })
    }

    pub(super) fn pose(&self) -> WalkPose {
        let targets = self.targets().map(|p| p.zy());
        let max_leg_span = THIGH + SHIN - 0.006 * self.blend();
        let min_leg_span = (THIGH - SHIN).abs() + 0.012;
        let height = targets.into_iter().fold(HIP_Y, |upper, target| {
            let horiz_sq = (target.x * target.x).min(max_leg_span * max_leg_span - 0.01);
            upper.min(ANKLE_Y + target.y + (max_leg_span * max_leg_span - horiz_sq).sqrt())
        });
        let arm_amp = 1.0 + 0.42 * self.sprint_01;
        WalkPose {
            chest_height: height - HIP_Y - 0.018 * self.sprint_01 * self.blend(),
            arm_swing: (self.phase * std::f32::consts::TAU).cos() * self.blend() * arm_amp,
            sprint_01: self.sprint_01 * self.blend(),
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

    fn rocker(&self) -> footing::Rocker {
        footing::Rocker::new(
            self.stride().phases(),
            self.sprint_01,
            self.blend(),
            self.foot_ground_pitch,
        )
    }

    /// Calibrate the sole targets against both hip sockets in the shipped rig.
    pub(super) fn pose_cc0(&self, contrapposto: f32) -> Cc0WalkPose {
        let targets = self.targets();

        let mut pelvis =
            footing::Pelvis::at(self.phase, self.sprint_01, self.blend(), contrapposto, 0.);
        let rocker = if let Some(step) = self.tread {
            pelvis.vault += (step.support * self.blend() - pelvis.vault) * step.ease_in(0.72);
            footing::Rocker::on_steps(step.yaw, step.roll)
        } else {
            self.rocker()
        };
        let world_ankle_rocker = rocker.angles();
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
        walk.phase = 0.75;
        assert!(walk.targets()[0].y > 0.10);
    }

    #[test]
    fn a_side_step_turns_over_one_sole_and_closes_one_boot_at_a_time() {
        let start = Point::new(160_410, -92_872);
        for hz in [15, 30, 60, 144] {
            let dt = 1. / hz as f32;
            for side in [-1., 1.] {
                let mut walk = WalkCycle::default();
                let mut yaw = 0.;
                walk.advance(start, Vec3::ZERO, dt);
                walk.place(yaw, dt, false);
                let pivot = |feet: [Vec2; 2], leg: usize, yaw: f32, at: Vec3| {
                    let boot = feet[leg];
                    [-0.054, 0.143].map(|z| {
                        at + Quat::from_rotation_y(yaw) * Vec3::new(boot.x, 0., boot.y + z)
                    })
                };
                let support = usize::from(side > 0.);
                let mut planted = pivot(walk.footprints(), support, yaw, Vec3::ZERO);
                let mut at = Vec3::ZERO;
                for i in 1..=hz {
                    at = Vec3::X * (side * 1.68 * dt * i as f32);
                    // Rebase while the root is still turning.
                    let cell = Point::new(start.x + 16, start.y);
                    walk.advance(cell, at - Vec3::X * 16., dt);
                    yaw += footing::turn_step(walk.heading() - yaw, dt, 8., 18.5);
                    walk.place(yaw, dt, false);
                    let feet = walk.footprints();
                    assert!(feet[0].x - feet[1].x > 0.13);
                    if i as f32 * dt <= 0.135 {
                        let live = pivot(feet, support, yaw, at);
                        let drift = live[0]
                            .distance(planted[0])
                            .min(live[1].distance(planted[1]));
                        assert!(drift < 0.0001, "{hz} Hz, side {side}, frame {i}: {drift}");
                        assert!(walk.landing.is_none());
                        planted = live;
                    }
                }
                let grounded = usize::from(walk.phase >= 0.5);
                let last = walk.footprints()[grounded];
                let mut raised = [false; 2];
                for i in 1..=hz / 2 {
                    walk.advance(start, at, dt);
                    walk.place(yaw, dt, false);
                    let feet = walk.targets();
                    if i as f32 * dt <= 0.16 {
                        assert!(feet[grounded].xz().distance(last) < 0.0001);
                    }
                    assert!(feet[0].y.min(feet[1].y) < 0.0001);
                    for leg in 0..2 {
                        raised[leg] |= feet[leg].y > 0.02;
                    }
                    assert!(walk.landing.is_none());
                }
                assert_eq!(raised, [true; 2]);
                assert_eq!(walk.footprints(), [Vec2::X * 0.103, Vec2::NEG_X * 0.103]);
            }
        }
    }

    #[test]
    fn a_turn_during_recovery_places_the_free_heel_into_the_new_heading() {
        for hz in [15, 30, 60, 144] {
            for side in [-1., 1.] {
                let dt = 1. / hz as f32;
                let mut walk = WalkCycle::default();
                let origin = Point::new(-128, 38);
                let mut at = Vec3::ZERO;
                let mut yaw = 0.;
                walk.advance(origin, at, dt);
                walk.place(yaw, dt, false);
                // Approach on a straight leg until the inside shoe is airborne.
                let start = footing::landing(1., 0.);
                let target = if side > 0. { 0.86 } else { 1.36 };
                let length = (target - start) * STRIDE;
                let steps = (length / (1.68 * dt)).ceil() as i32;
                for _ in 0..steps {
                    at += Vec3::Z * (length / steps as f32);
                    walk.advance(origin, at, dt);
                    walk.place(yaw, dt, false);
                }
                let inside = usize::from(side < 0.);
                let mut spread: f32 = 0.;
                for _ in 0..hz / 5 {
                    at += Vec3::X * (side * 1.68 * dt);
                    walk.advance(origin, at, dt);
                    yaw += footing::turn_step(walk.heading() - yaw, dt, 8., 18.5);
                    walk.place(yaw, dt, false);
                    let pair = walk.footprints();
                    assert!(pair[0].x - pair[1].x > 0.13);
                    spread = spread.max(pair[inside].x * side);
                    if walk.landing.is_some() {
                        break;
                    }
                }
                assert_eq!(walk.landing, Some(inside == 1));
                assert!(spread > 0.112, "{hz} Hz, side {side}, spread {spread}");
            }
        }
    }

    #[test]
    fn continuous_steps_survive_rebases_but_warps_and_pinned_poses_settle() {
        let origin = Point::new(-110000, 110000);
        let mut walk = WalkCycle::default();
        walk.advance(origin, Vec3::ZERO, 0.02);
        walk.advance(origin, Vec3::Z, 0.02);
        assert_eq!(walk.blend, 1.);
        walk.advance(Point::new(-110048, 110000), Vec3::Z, 0.02);
        assert_eq!(walk.landing, None);
        assert_eq!((walk.phase, walk.blend), (0., 0.));
        walk.advance(origin, Vec3::Z, 0.02);
        walk.advance(origin, Vec3::Z * 2., 0.02);
        walk.advance(origin, Vec3::new(0., 0.16, 2.2), 0.02);
        walk.settle();
        assert_eq!((walk.phase, walk.blend), (0., 0.));
    }

    #[test]
    fn a_flight_accepts_the_loaded_shoe_without_restarting_the_stride() {
        use crate::assembly_view::stairwell::{Flight, Layout};
        let end = Vec3::new(0., 2.8, 4.);
        let boards = (1..=12).map(|i| Vec3::new(0., i as f32 * 2.8 / 12., 0.375 + i as f32 * 0.25));
        let flight = Flight::new(Layout::Core(0), boards, end);
        let dt = 1. / 60.;
        for up in [true, false] {
            for run in [0., 1.] {
                for i in 0..40 {
                    let yaw = if up { 0.2 } else { -1.6 };
                    let mut w = WalkCycle::default();
                    w.advance(Point::new(0, 0), Vec3::ZERO, dt);
                    w.phase = i as f32 / 40.;
                    w.blend = 1.;
                    w.set_gait_and_terrain(run, [0.; 2], false);
                    w.place(yaw, dt, false);
                    let before = w.pose_cc0(0.);
                    let feet = w.targets();
                    let arm = w.free_arm(true, 1.8);

                    // The same instant in the adjacent render frame.
                    w.set_gait_and_terrain(run, [0.; 2], true);
                    w.advance(Point::new(32, 0), -32. * Vec3::X, dt);
                    w.place(yaw, dt, false);
                    w.climb(&flight, 0., up, yaw);
                    let after = w.pose_cc0(0.);
                    for (leg, foot) in feet.into_iter().enumerate() {
                        assert!(foot.distance(w.targets()[leg]) < 0.0001);
                        assert!(
                            (before.world_ankle_rocker[leg] - after.world_ankle_rocker[leg]).abs()
                                < 0.0001
                        );
                    }
                    assert!((before.pelvis_dy - after.pelvis_dy).abs() < 0.0001);
                    assert!(arm.upper.distance(w.free_arm(true, 1.8).upper) < 0.0001);
                    assert!(w.landing.is_none());
                }
            }
        }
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
                walk.foot_ground_dy = walk.footprints().map(|p| p.y * rise);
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
                    let lock = Vec3::new(
                        side * footing::half_width(walk.blend, walk.sprint_01),
                        ground[leg] + rise * z,
                        z,
                    );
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
            let distance = (slow.phase() - footing::landing(1., 0.)) * slow.effective_stride();
            assert!((distance - 0.54).abs() < 1e-4);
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
