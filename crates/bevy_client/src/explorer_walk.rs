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
    stride: footing::Stride,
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
            stride: walk.stride(),
            weight: walk.blend,
            roll,
            offsets,
        })
    }

    fn support(&self) -> usize {
        // Running can leave both shoes airborne. Use the leading
        // heel in the last part of its descent.
        usize::from((self.stride.phase + 0.11 * self.stride.run).fract() >= 0.5)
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
    turn_load: f32,
    pivot_heel: Option<bool>,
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
    pub(super) hips: Vec3,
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

    fn swing(&self, speed_mps: f32) -> footing::SwingCycle {
        self.tracks
            .swing(self.phase, self.blend(), self.sprint_01, speed_mps)
    }
    pub(super) fn shoulders(&self, speed_mps: f32) -> footing::Shoulders {
        self.swing(speed_mps).shoulders()
    }

    pub fn free_arm(&self, right: bool, speed_mps: f32) -> Swing {
        self.swing(speed_mps).free_arm(right, self.hip_half_width)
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
        self.pivot_heel = None;
        if fitted {
            self.tracks.reset();
        } else {
            self.tracks.place(self.stride(), yaw, 1., dt);
        }
    }

    /// Once per planted support, return the side and whether the heel
    /// carries the weight. Repeating a pose must not retrigger the brush.
    pub(super) fn pivot(
        &mut self,
        yaw: f32,
        arc: f32,
        progress: f32,
        dt: f32,
    ) -> Option<(bool, bool)> {
        self.heading = yaw;
        self.blend = 0.;
        self.tracks.pivot(self.stride(), yaw, arc, progress, dt);
        // A short crouch keeps the knees soft as the hips turn above
        // the planted foot. Unload into the first travelling stride.
        self.turn_load = (progress * 1.9).min(1.);
        let heel = progress > 0.5;
        let previous = self.pivot_heel.replace(heel);
        match (previous, heel) {
            (None, false) | (Some(false), true) => Some(((arc > 0.) ^ heel, heel)),
            _ => None,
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
            self.sprint_01 = entry.stride.run * (1. - blend);
            self.blend = entry.weight + (1. - entry.weight) * blend;
            let lag = (entry.stride.phase - first as f32 * 0.5 + 0.5).rem_euclid(1.) - 0.5;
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

    pub(super) fn contact(&self, right: bool, heel: bool) -> Vec3 {
        let i = usize::from(right);
        let pin = footing::Rocker::contact(heel, self.foot_ground_pitch[i]);
        self.targets()[i] + Quat::from_rotation_y(self.shoe_yaw()[i]) * pin
    }

    pub(super) fn settle(&mut self) {
        self.tread = None;
        self.pivot_heel = None;
        self.arrival = None;
        self.tracks.reset();
        self.landing = None;
        self.phase = 0.;
        self.turn_load = 0.;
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
        self.turn_load = (self.turn_load - dt / 0.17).max(0.);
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
        let nominal = (distance / stride).min(1.70 * safe_dt / self.grade.stride_factor());
        let phase_step = self
            .tracks
            .step_phase(self.stride(), heading, nominal, safe_dt);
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

        // The incoming stride drives pelvis height and reach until the
        // first tread takes the load. Retain its slope and step length.
        let mut stride = self.stride();
        if let Some(entry) = &self.arrival
            && self.tread.is_some()
        {
            stride = footing::Stride {
                phase: stride.phase,
                run: stride.run,
                blend: stride.blend,
                ..entry.stride
            };
        }
        let mut pelvis = footing::Pelvis::at(stride, contrapposto, 0.);
        pelvis.vault -= 0.046 * self.turn_load.powi(2) * (3. - 2. * self.turn_load);
        let rocker = if let Some(step) = self.tread {
            pelvis.on_tread(step.support, step.ease_in(0.72));
            footing::Rocker::on_steps(step.yaw, step.roll)
        } else {
            self.tracks.balance(&mut pelvis);
            self.rocker()
        };
        let world_ankle_rocker = rocker.angles();
        let (hips, legs) = pelvis.plant(targets, rocker);
        Cc0WalkPose {
            hips,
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
        Self::turn_sample(phase, blend, sprint_01, hip_half_width, 0., 0., 0.)
    }
    // Apply a turn and the filtered lean independently. The bank
    // can persist through braking after the feet finish the turn.
    pub(crate) fn turn_sample(
        phase: f32,
        blend: f32,
        sprint_01: f32,
        hip_half_width: f32,
        angle: f32,
        acceleration_pitch: f32,
        bank: f32,
    ) -> Self {
        let mut cycle = WalkCycle {
            phase,
            blend,
            sprint_01,
            hip_half_width,
            ..default()
        };
        if angle != 0. {
            cycle.place(0., 0.125, false);
            cycle.place(angle, 0.125, false);
        }
        let p = cycle.pose_cc0(0.);
        let pitch = 0.13 * sprint_01 * blend + acceleration_pitch;
        let arms =
            [false, true].map(|right| cycle.free_arm(right, 1.68).counter_lean(right, pitch, bank));
        let shoulders = cycle.shoulders(1.68);
        Self {
            hips_delta_rot: p.pelvis_rotation(),
            hips_delta_pos: p.hips,
            legs: p.legs,
            lock_feet: true,
            world_ankle_dorsi: p.world_ankle_rocker,
            torso_pitch: 0.028 * blend + pitch,
            torso_yaw: shoulders.yaw - p.pelvis_yaw,
            torso_roll: shoulders.roll - 0.83 * p.pelvis_roll + bank,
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
    fn pivot_passes_weight_from_a_fixed_ball_to_a_fixed_heel() {
        use std::f32::consts::PI;
        for arc in [PI, -PI, 0.75 * PI, -0.75 * PI] {
            for hz in [15, 30, 60, 120] {
                let mut walk = WalkCycle::default();
                let dt = 1. / hz as f32;
                let mut pins = [None::<Vec3>; 2];
                let mut loads = Vec::new();
                let outside = usize::from(arc > 0.);
                let count = (arc.abs() / (7.1 * dt)).ceil() as usize;
                for i in 0..=count {
                    let t = i as f32 / count as f32;
                    let yaw = (arc * t + 1.7 + PI).rem_euclid(2. * PI) - PI;
                    walk.advance(Point::new(0, 0), Vec3::ZERO, dt);
                    if let Some(load) = walk.pivot(yaw, arc, t, dt) {
                        loads.push(load);
                    }
                    let twist = -walk.shoulders(0.).yaw * arc.signum();
                    assert!((0. ..=0.31).contains(&twist));
                    if t >= 0.5 {
                        assert!(twist > 0.18, "arc={arc} hz={hz} twist={twist}");
                    }
                    assert_eq!(walk.pivot(yaw, arc, t, 0.), None);
                    assert_eq!(-walk.shoulders(0.).yaw * arc.signum(), twist);
                    let feet = walk.targets();
                    assert!(feet[0].x - feet[1].x >= 0.13);
                    let (leg, pin) = if t <= 0.5 {
                        (outside, 0.143)
                    } else {
                        (1 - outside, -0.054)
                    };
                    let at = Quat::from_rotation_y(yaw) * (feet[leg] + Vec3::Z * pin);
                    assert!(at.y.abs() < 0.001);
                    let source = Quat::from_rotation_y(yaw) * walk.contact(leg == 1, t > 0.5);
                    assert!(source.distance(at) < 0.001);
                    assert!(at.distance(*pins[leg].get_or_insert(at)) < 0.001);
                    assert!(walk.pose_cc0(0.).hips.y.is_finite());
                    assert_eq!(walk.landing, None);
                }
                assert_eq!(loads, [(outside == 1, false), (outside == 0, true)]);
                assert!(pins.iter().all(Option::is_some));
                // The chest catches up at rest without an opposite swing.
                let yaw = walk.heading();
                for _ in 0..=(hz / 5) {
                    walk.place(yaw, dt, false);
                }
                assert!(walk.shoulders(0.).yaw.abs() < 0.002);
            }
        }
    }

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

    // During heel rise the ankle moves while the same toe still carries weight.
    fn sole_marks(walk: &WalkCycle, at: Vec3, yaw: f32) -> [[Vec3; 2]; 2] {
        let angles = walk.rocker().angles();
        let turn = Quat::from_rotation_y(yaw);
        [false, true].map(|right| {
            let angle = angles[usize::from(right)];
            let pin = walk.contact(right, angle >= 0.);
            let roll = Quat::from_rotation_x(-angle);
            [false, true].map(|heel| {
                let mark = pin + roll * (walk.contact(right, heel) - pin);
                at + turn * mark
            })
        })
    }

    #[test]
    fn stopping_on_the_inside_shoe_leaves_room_for_the_other_boot() {
        let start = Point::new(-21, -10);
        let via = Point::new(-21, -9);
        let mut inside = [false; 2];
        let mut braced = [false; 2];
        for hz in [15, 30, 60, 144] {
            let dt = 1. / hz as f32;
            let seconds = 0.7;
            let first = crate::foot_travel::Passage::begin(
                None,
                start,
                via,
                IVec2::ZERO,
                seconds,
                seconds,
                0.,
            )
            .unwrap();
            // One room tile starts the turn with a free foot. A longer
            // approach brings heel strike into the bend, with the other
            // foot still crossing the midline.
            for (sign, approach) in [-1, 1]
                .into_iter()
                .flat_map(|sign| [0, 3, 8, 10].map(|n| (sign, n)))
            {
                let end = Point::new(via.x + sign, via.y);
                let step = IVec2::new(sign, 0).as_vec2();
                let mut corner = crate::foot_travel::Passage::begin(
                    Some(first),
                    via,
                    end,
                    IVec2::ZERO,
                    seconds,
                    seconds,
                    f64::from(seconds),
                )
                .unwrap();
                assert_eq!(corner.join_turn(Some(first), via), None);
                let mut walk = WalkCycle::default();
                let mut yaw = 0.;
                let mut previous = None;
                let run_up = (approach as f32 * seconds * hz as f32).round() as i32;
                // The short route plants before the corner. A long approach
                // can transfer weight between the two sampled frames.
                let limit = if approach == 0 { 0.05 } else { 0.60 };
                for tick in -run_up..=hz {
                    let t = f64::from(dt) * f64::from(tick);
                    let pos = if tick < 0 {
                        Vec2::Y * (t as f32 / seconds - 1.)
                    } else if t < f64::from(seconds) {
                        first.offset(via, t).unwrap()
                    } else {
                        step + corner.offset(end, t).unwrap()
                    };
                    let at = Vec3::new(pos.x, 0., pos.y);
                    walk.advance(via, at, dt);
                    yaw += footing::turn_step(walk.heading() - yaw, dt, 8., 18.5);
                    walk.place(yaw, dt, false);
                    let marks = sole_marks(&walk, at, yaw);
                    let prior = previous.replace(marks);
                    if t < f64::from(seconds) {
                        continue;
                    }
                    let slip = marks
                        .into_iter()
                        .flatten()
                        .zip(prior.unwrap().into_iter().flatten())
                        .filter(|(a, b)| a.y.max(b.y) < 0.025)
                        .map(|(a, b)| a.xz().distance(b.xz()) / dt)
                        .fold(f32::INFINITY, f32::min);
                    assert!(
                        slip < limit,
                        "lost contact after {approach} extra tiles at {hz} Hz, tick {tick}: {slip} m/s"
                    );
                    // A midline crossing shifts the belt toward both boots.
                    // Neither leg should have to support a fully extended hip.
                    let neutral = footing::Pelvis::at(walk.stride(), 0., 0.);
                    let pose = walk.pose_cc0(0.);
                    let offset = pose.hips.x - neutral.sway;
                    assert!(offset.abs() <= 0.052);
                    let hips = pose.hips;
                    let knees = [1., -1.].map(|side| {
                        let leg = pose.legs[usize::from(side < 0.)];
                        footing::knee(hips, pose.pelvis_rotation(), leg[0], leg[4], side)
                    });
                    assert!(knees[0].distance(knees[1]) > 0.13);
                    if offset.abs() > 0.009 {
                        braced[usize::from(offset < 0.)] = true;
                    }
                    let mut stop = WalkCycle {
                        phase: walk.phase,
                        blend: walk.blend,
                        tracks: walk.tracks,
                        ..default()
                    };
                    let mut previous = stop.targets();
                    inside[0] |= previous[0].x < 0.;
                    inside[1] |= previous[1].x > 0.;
                    for _ in 0..=hz / 2 {
                        stop.advance(via, at, dt);
                        stop.place(yaw, dt, false);
                        let feet = stop.targets();
                        assert!(feet[0].x - feet[1].x > 0.13 && feet[0].y.min(feet[1].y) < 0.0001);
                        for (foot, old) in feet.into_iter().zip(previous) {
                            assert!(foot.distance(old) < dt * 4.9);
                        }
                        previous = feet;
                    }
                    assert_eq!(stop.footprints(), [Vec2::X * 0.103, Vec2::NEG_X * 0.103]);
                    assert_eq!(stop.pose_cc0(0.).hips.x, 0.);
                }
            }
        }
        assert_eq!(braced, [true; 2]);
        assert!(inside.into_iter().all(|turned| turned));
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
                    assert!(before.hips.distance(after.hips) < 0.0001);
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
                            (previous - solved.hips.y).abs() < 0.0055,
                            "a snapping vertical step at {rise} phase {}",
                            walk.phase
                        );
                    }
                    last_dy = Some(solved.hips.y);
                    range.0 = range.0.min(solved.hips.y);
                    range.1 = range.1.max(solved.hips.y);
                    assert!(
                        range.1 - range.0 < 0.067,
                        "{speed} on {rise}: pelvis {range:?}"
                    );
                }
                let pose = PlayerCc0Pose {
                    hips_delta_rot: solved.pelvis_rotation(),
                    hips_delta_pos: solved.hips,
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
                        let source = walk.contact(leg == 1, true);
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
        assert!((0.09..0.16).contains(&ms.legs[0][1]), "{:?}", ms.legs[0]);
        // Weight transfers onto the leading foot, then the planted leg
        // extends as the torso passes over it. Neither boot moves with it.
        assert!(ds.hips.z > 0.009 && ms.hips.z < -0.009);
        let mut previous = ds.hips.y;
        let mut flexion = 0.0_f32;
        for i in 1..=120 {
            walk.phase = i as f32 / 120.;
            let pose = walk.pose_cc0(0.);
            let y = pose.hips.y;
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
            (0.025..0.065).contains(&(ms.hips.y - ds.hips.y)),
            "vault between double support and mid-stance must be visible in the solved pelvis, got {} to {}",
            ds.hips.y,
            ms.hips.y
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
                        // The upper arm itself must swing past vertical.
                        // Flexing the elbow alone can still lift the wrist.
                        assert!(dir * (elbow.z - shoulder.z) > 0.035);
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
