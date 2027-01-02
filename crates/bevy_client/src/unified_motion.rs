//! Unified `Protagonist == NPC` procedural human motion, biomechanics, lazy hand props, and
//! per-SKU gesture overlay controller (`Wave 7 Track 6`).
//!
//! Eliminates all M1–M6 human locomotion and posture defects across `LOD0` (`72j`), `LOD1`/`LOD2`
//! (`38j`), and the canonical CC0 v3 `1.72 m` protagonist rig:
//! - **M1:** True stance/swing signs (planted feet sweep linearly backward; lifted swing feet
//!   advance forward via minimum-jerk arc).
//! - **M2:** Dt-invariant integrated `ActorLocomotionState::stride_phase` (`phase += (v / L) * dt`),
//!   eliminating backward leg-spin on decel or speed jitter.
//! - **M3:** Exact stride lock (`2 * amp = stride_len / 2`, `0 mm/s` skate) and calibrated human
//!   walk/run cadence curves (`~1.8–2.1 steps/s` walk, `~2.9–3.2 steps/s` jog/run).
//! - **M4:** Natural contrapposto idle stance, relaxed `~5.7°` shoulder/elbow hang clearing A-pose
//!   flare, `0.24 Hz` ribcage + clavicle breathing, stochastic eye-lead micro-glances, wired
//!   `evaluate_sole_ground_guard_v47` (`+2.0 mm` flush), and zero root-`Transform` ankle rocking.
//! - **M5:** Character-space conjugate bone delta application (`rest_world_rot^-1 * q_char *
//!   rest_world_rot`) eliminating `-25.8°` `Hips` yaw->roll coupling, exact shin-tilt subtraction on
//!   `L/R_Foot` eliminating `-58°` toe plunge, symmetric outward-positive thigh splay, and
//!   floor-contact seated leg IK (`0 mm` toe floor clip).
//! - **M6:** Smooth `-cos(2*tau)` pelvis vault (zero `|sin(2*theta)|` 4× cusps), phase-aligned
//!   pelvis/thorax counter-twist, `35°` lagged forearm pendulum, and zero-alloc `C^2` Bollo quintic
//!   `PostureInertializer` (`0.22–0.36 s`) on every posture/action switch.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use sandbox_world::{
    agents::AgentId,
    biomech_v12::{
        ArmClearanceInputV12, CrosswalkCurbScan, FootwearSpecV12, LocomotionDynamicsOverlay,
        POSTURE_INERTIAL_BONE_COUNT, PostureInertializer, TerrainFootPlantInput,
        TerrainFootPlantOutput, TerrainSurfaceProfile, Vec3f as BiomechVec3,
        compute_locomotion_dynamics_overlay, compute_narrow_passage_shoulder_yaw,
        evaluate_terrain_foot_plant, evaluate_terrain_foot_plant_for_stride,
        solve_arm_3capsule_v12,
    },
    site_cast_sim::{ActorHeldProp, ActorPosture},
    stock::ItemKind,
    zeroclip_v14::evaluate_ergonomic_chair_pullback,
};

use crate::{
    character_cast::{Cc0BoneRole, HeldPropKind},
    character_gaze::attention_with_curb_scan,
    character_registry::Cc0BodyLod,
    explorer_figure::{
        CC0_PLAYER_HEIGHT_M, RoutinePropKind, solve_cc0_arm_deltas, solve_driver_steering_arms,
    },
};

pub(crate) mod stride;

/// Maximum queued per-SKU gesture/prop/handoff triggers retained per frame (`0` unbounded growth).
pub const MAX_PENDING_SKU_TRIGGERS: usize = 128;

/// Canonical `1.72 m` CC0 v3 thigh/shin segment lengths & standing ankle/hip elevations.
pub const CC0_REST_HIP_Y: f32 = 0.8983;
pub const CC0_REST_ANKLE_Y: f32 = 0.0713;
pub const CC0_REST_THIGH_LEN: f32 = 0.4112;
pub const CC0_REST_SHIN_LEN: f32 = 0.4179;

/// Links ANY canonical CC0 rigged actor entity (`Protagonist` OR `NPC`) to its live simulation
/// [`AgentId`] in `sandbox_world::Sandbox`.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ActorSimLink(pub AgentId);

impl ActorSimLink {
    #[inline]
    pub const fn new(agent_id: AgentId) -> Self {
        Self(agent_id)
    }

    #[inline]
    pub const fn agent_id(self) -> AgentId {
        self.0
    }
}

/// Unified metadata component present on BOTH the Protagonist and every rigged `LOD0`/`LOD1`/`LOD2`
/// NPC actor so animation, FACS, VOR gaze, OGC cloth, hand props, and handoffs run on ONE rig.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Cc0UnifiedActorRig {
    pub agent_id: AgentId,
    pub is_protagonist: bool,
    pub lod: Cc0BodyLod,
    pub height_scale: f32,
}

impl Default for Cc0UnifiedActorRig {
    fn default() -> Self {
        Self {
            agent_id: AgentId(0),
            is_protagonist: false,
            lod: Cc0BodyLod::Lod0,
            height_scale: 1.0,
        }
    }
}

/// Sub-frame heel-strike / toe-off contact trigger per leg for `footfall_audio` and
/// `Ring-1` continuum ground stamps (`P26`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FootfallContactTrigger {
    pub is_left: bool,
    pub heel_strike: bool,
    pub toe_off: bool,
    pub subframe_t: f32,
    pub sole_clearance_mm: f32,
    pub stance_slip_pct: f32,
    pub foot_ground_dy: f32,
    pub footwear: FootwearSpecV12,
}

/// Dt-invariant (`G1`) locomotion, contrapposto idle, pivot-turn, terrain/curb/stair IK,
/// narrow-passage shoulder turn-in, crosswalk curb-scan, and dynamics state attached
/// to every rigged actor (`Protagonist` and `NPC`, `LOD0` and `LOD1`/`LOD2`).
#[derive(Component, Clone, Copy, Debug)]
pub struct ActorLocomotionState {
    /// Outermost hip panel in bind metres, measured once on wardrobe assembly.
    pub(crate) hip_half_width: f32,
    /// Integrated gait stride phase in `[0.0, 1.0)` — strictly non-reversing across decel/stop!
    pub stride_phase: f32,
    /// Previous frame stride phase `[0.0, 1.0)` for sub-frame contact edge detection.
    pub prev_stride_phase: f32,
    /// Last integration timestep (`s`) for sub-frame contact trigger interpolation.
    pub last_dt_s: f32,
    /// Smooth locomotion blend `[0.0, 1.0]` (`0` = full idle, `1` = full stride).
    pub gait_blend: f32,
    /// Exponentially smoothed horizontal ground speed (`m/s`).
    pub speed_mps: f32,
    /// Previous frame smoothed speed (`m/s`).
    pub prev_speed_mps: f32,
    /// Exponentially smoothed tangential acceleration (`m/s^2`) for pelvis/spine lean.
    pub accel_mps2: f32,
    /// Active stride length (`m`) locked identically across phase integration and foot sweep.
    pub stride_len_m: f32,
    /// Instantaneous calibrated step cadence (`steps/s`: `~1.8–2.1` walk, `~2.9–3.2` jog/run).
    pub cadence_steps_per_sec: f32,
    /// Continuous jog/sprint intensity `[0.0, 1.0]`.
    pub sprint_01: f32,
    /// Current heading yaw (`rad`).
    pub heading_rad: f32,
    /// Smoothed yaw angular velocity (`rad/s`) for pelvis/spine cornering bank.
    pub yaw_vel_rps: f32,
    /// Whether actor is traversing stairs (`0.78×` stride, elevated swing arc).
    pub climbing_stairs: bool,
    /// `[left, right]` longitudinal + lateral dual-foot surface height delta relative to root `y`.
    pub foot_ground_dy: [f32; 2],
    /// `[left, right]` longitudinal local slope pitch (`rad`, `+` uphill, `-` downhill).
    pub foot_ground_pitch: [f32; 2],
    /// `[left, right]` footwear-stabilized lateral ankle roll (`rad`) on road crowns & cross-slopes.
    pub foot_ground_roll: [f32; 2],
    /// `[left, right]` active terrain surface profile evaluated by `evaluate_terrain_foot_plant`.
    pub foot_terrain_surfaces: [TerrainSurfaceProfile; 2],
    /// Active footwear profile coupled into `evaluate_terrain_foot_plant`.
    pub footwear: FootwearSpecV12,
    /// `[left, right]` sub-frame heel-strike contact trigger flags (for `footfall_audio` & `Ring-1`).
    pub heel_strike_events: [bool; 2],
    /// `[left, right]` sub-frame toe-off push-off trigger flags.
    pub toe_off_events: [bool; 2],
    /// `[left, right]` sub-frame interpolation timestamp `[0.0, 1.0]` within `last_dt_s`.
    pub contact_subframe_t: [f32; 2],
    /// `[left, right]` latest terrain-coupled 2-bone knee-pole foot-plant solution.
    pub last_foot_plant: [TerrainFootPlantOutput; 2],
    /// Elapsed time (`s`) since decelerating to a halt (`< 0.0` while moving or fully settled).
    pub stop_settle_t_s: f32,
    /// Clear corridor / sidewalk width (`m`, `<= 1.45 m` triggers anticipatory shoulder turn-in).
    pub passage_width_m: f32,
    /// Center-to-center lateral distance to closest passing actor (`m`).
    pub passing_lateral_gap_m: f32,
    /// Passing turn-in polarity (`+1.0` left, `-1.0` right).
    pub passing_side_sign: f32,
    /// Normalized C2-quintic approach progress `[0.0, 1.0]` for narrow-passage shoulder turn-in.
    pub passing_approach_01: f32,
    /// Actor-local ambient wind velocity `[wx, wz]` (`m/s`, headwind has `wz < 0`).
    pub wind_local_xz: [f32; 2],
    /// Whether actor is holding an open umbrella canopy (drives wind-angled pitch/roll tilt).
    pub holding_umbrella: bool,
    /// Optional forward distance to an upcoming crosswalk curb (`m`).
    pub curb_dist_m: Option<f32>,
    /// Accumulated dwell time (`s`) in the crosswalk curb-pause zone.
    pub curb_dwell_s: f32,
    /// Traffic handedness for curb-pause look-left-right (`true` = right-hand traffic, look left first).
    pub drive_on_right: bool,
    /// Latest evaluated crosswalk curb-pause eye-lead-head scan state.
    pub active_curb_scan: CrosswalkCurbScan,
    /// Active turn-in-place 2-beat pivot footstep (`|dyaw| > 18°` while nearly stationary).
    pub pivot_active: bool,
    /// Normalized progress `[0.0, 1.0]` of the active `0.38 s` 2-beat pivot step.
    pub pivot_t: f32,
    /// Turn sign (`+1.0` left turn, `-1.0` right turn).
    pub pivot_dir: f32,
    /// Smooth contrapposto stance weight side (`-1.0` right leg loaded .. `+1.0` left leg loaded).
    pub idle_weight_side: f32,
    /// Countdown timer (`s`) until the next subtle contrapposto weight shift (`7..14 s`).
    pub idle_shift_timer: f32,
    /// Current eye-lead stochastic micro-glance yaw (`rad`).
    pub glance_yaw: f32,
    /// Current eye-lead stochastic micro-glance pitch (`rad`).
    pub glance_pitch: f32,
    /// Countdown timer (`s`) until the next stochastic micro-glance target (`2.5..6.0 s`).
    pub glance_dwell_s: f32,
    seed: u64,
    idle_target_side: f32,
    glance_target_yaw: f32,
    glance_target_pitch: f32,
    glance_step: u32,
    heading_init: bool,
    was_moving: bool,
    grade: stride::Grade,
    tracks: stride::Tracks,
}

impl Default for ActorLocomotionState {
    fn default() -> Self {
        Self::new(0x55AA_1234, 1.0)
    }
}

#[inline]
fn hash_u01(seed: u64, salt: u32) -> f32 {
    let mut x = seed ^ (u64::from(salt).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    ((x >> 40) as f32) / ((1u32 << 24) as f32)
}

#[inline]
fn wrap_angle_pi(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

impl ActorLocomotionState {
    /// Construct a deterministically seeded locomotion controller with desynchronized contrapposto
    /// weight-shift and micro-glance clocks so nearby citizens never move in lockstep.
    pub fn new(seed: u64, height_scale: f32) -> Self {
        let initial_side = if (seed & 1) == 0 { 1.0 } else { -1.0 };
        let initial_phase = hash_u01(seed, 1);
        let shift_timer = 7.0 + hash_u01(seed, 2) * 7.0;
        let glance_dwell = 2.5 + hash_u01(seed, 3) * 3.5;
        let hs = if height_scale.is_finite() {
            height_scale.clamp(0.72, 1.18)
        } else {
            1.0
        };
        let footwear = FootwearSpecV12::for_resident_seed(seed);
        let stride_len_m = Self::stride_length_for_speed(1.30, hs, 1.0, false);
        let default_plant = |is_left: bool| {
            evaluate_terrain_foot_plant(&TerrainFootPlantInput {
                surface: TerrainSurfaceProfile::Level,
                prev_stride_phase: initial_phase,
                stride_phase: initial_phase,
                stride_len_m,
                ground_speed_mps: 0.0,
                dt_s: 1.0 / 60.0,
                is_left,
                rig_scale: hs,
                footwear,
                foot_lateral_offset_m: if is_left { 0.105 * hs } else { -0.105 * hs },
                root_hip_height_m: CC0_REST_HIP_Y * hs,
                thigh_len_m: CC0_REST_THIGH_LEN * hs,
                shin_len_m: CC0_REST_SHIN_LEN * hs,
                swing_lift_m: 0.0,
                uncoupled_slip_bias_mps: 0.0,
            })
        };
        Self {
            hip_half_width: 0.238,
            stride_phase: initial_phase,
            prev_stride_phase: initial_phase,
            last_dt_s: 1.0 / 60.0,
            gait_blend: 0.0,
            speed_mps: 0.0,
            prev_speed_mps: 0.0,
            accel_mps2: 0.0,
            stride_len_m,
            cadence_steps_per_sec: 0.0,
            sprint_01: 0.0,
            heading_rad: 0.0,
            yaw_vel_rps: 0.0,
            climbing_stairs: false,
            foot_ground_dy: [0.0, 0.0],
            foot_ground_pitch: [0.0, 0.0],
            foot_ground_roll: [0.0, 0.0],
            foot_terrain_surfaces: [TerrainSurfaceProfile::Level, TerrainSurfaceProfile::Level],
            footwear,
            heel_strike_events: [false, false],
            toe_off_events: [false, false],
            contact_subframe_t: [0.0, 0.0],
            last_foot_plant: [default_plant(true), default_plant(false)],
            stop_settle_t_s: -1.0,
            passage_width_m: 4.0,
            passing_lateral_gap_m: 4.0,
            passing_side_sign: 1.0,
            passing_approach_01: 0.0,
            wind_local_xz: [0.0, 0.0],
            holding_umbrella: false,
            curb_dist_m: None,
            curb_dwell_s: 0.0,
            drive_on_right: true,
            active_curb_scan: CrosswalkCurbScan::default(),
            pivot_active: false,
            pivot_t: 0.0,
            pivot_dir: 1.0,
            idle_weight_side: initial_side,
            idle_shift_timer: shift_timer,
            glance_yaw: 0.0,
            glance_pitch: 0.0,
            glance_dwell_s: glance_dwell,
            seed,
            idle_target_side: initial_side,
            glance_target_yaw: 0.0,
            glance_target_pitch: 0.0,
            glance_step: 4,
            heading_init: false,
            was_moving: false,
            grade: default(),
            tracks: default(),
        }
    }

    /// Calibrated biomechanically realistic stride length (`m`, 1 full left+right cycle = 2 steps).
    ///
    /// At `height_scale = 1.0`, `footwear_mult = 1.0`:
    /// - Stroll (`1.10 m/s`): `1.20 m` -> `1.83 steps/s`
    /// - Walk (`1.35 m/s`): `1.30 m` -> `2.08 steps/s`
    /// - Jog (`2.85 m/s`): `1.90 m` -> `3.00 steps/s`
    /// - Run (`3.20 m/s`): `2.02 m` -> `3.17 steps/s`
    #[inline]
    pub fn stride_length_for_speed(
        speed_mps: f32,
        height_scale: f32,
        footwear_mult: f32,
        climbing_stairs: bool,
    ) -> f32 {
        let v = if speed_mps.is_finite() {
            speed_mps.clamp(0.0, 3.6)
        } else {
            0.0
        };
        let hs = if height_scale.is_finite() {
            height_scale.clamp(0.72, 1.18)
        } else {
            1.0
        };
        let fw = if footwear_mult.is_finite() {
            footwear_mult.clamp(0.75, 1.15)
        } else {
            1.0
        };
        let base = (0.76 + 0.40 * v).clamp(0.84, 2.02) * hs * fw;
        stride::resident_cycle(if climbing_stairs { base * 0.78 } else { base })
    }

    /// Natural human step cadence (`steps/s = 2 * eff_speed / stride_len`) with athletic cap so
    /// fast grid cruise never devolves into `18+ steps/s` roadrunner blur.
    #[inline]
    pub fn natural_cadence_steps_per_sec(
        speed_mps: f32,
        height_scale: f32,
        footwear_mult: f32,
        climbing_stairs: bool,
    ) -> f32 {
        if !speed_mps.is_finite() || speed_mps <= 0.04 {
            return 0.0;
        }
        let stride =
            Self::stride_length_for_speed(speed_mps, height_scale, footwear_mult, climbing_stairs);
        // Smooth athletic cadence ceiling (`<= 3.26 steps/s` at full sprint).
        let eff_v = speed_mps.min(3.30);
        (2.0 * eff_v / stride).clamp(0.0, 3.28)
    }

    /// Update dual-foot longitudinal + lateral surface height deltas and slope pitches.
    #[inline]
    pub fn set_foot_ground(&mut self, foot_ground_dy: [f32; 2], foot_ground_pitch: [f32; 2]) {
        self.set_foot_ground_with_roll(foot_ground_dy, foot_ground_pitch, self.foot_ground_roll);
    }

    /// Update dual-foot surface height deltas, slope pitches, and lateral cross-slope roll,
    /// synchronizing live `TerrainSurfaceProfile::CustomSample` inputs for 2-bone knee-pole IK.
    #[inline]
    pub fn set_foot_ground_with_roll(
        &mut self,
        foot_ground_dy: [f32; 2],
        foot_ground_pitch: [f32; 2],
        foot_ground_roll: [f32; 2],
    ) {
        self.foot_ground_dy = foot_ground_dy.map(|d| {
            if d.is_finite() {
                d.clamp(-0.28, 0.34)
            } else {
                0.0
            }
        });
        self.foot_ground_pitch = foot_ground_pitch.map(|p| {
            if p.is_finite() {
                p.clamp(-0.42, 0.42)
            } else {
                0.0
            }
        });
        self.foot_ground_roll = foot_ground_roll.map(|r| {
            if r.is_finite() {
                r.clamp(-0.35, 0.35)
            } else {
                0.0
            }
        });
        for i in 0..2 {
            self.foot_terrain_surfaces[i] = TerrainSurfaceProfile::CustomSample {
                ground_dy_m: self.foot_ground_dy[i],
                slope_pitch_rad: self.foot_ground_pitch[i],
                cross_slope_roll_rad: self.foot_ground_roll[i],
            };
        }
    }

    /// Assign structured terrain surface profiles (road `2.0%` parabolic crown, `15 cm` curb,
    /// ADA curb-cut, or `17.5 cm` stair riser) directly to `[left, right]` feet.
    #[inline]
    pub fn set_terrain_surfaces(&mut self, surfaces: [TerrainSurfaceProfile; 2]) {
        self.foot_terrain_surfaces = surfaces;
    }

    /// Set narrow-corridor / passing-resident shoulder turn-in context (`<= 1.45 m` triggers `±14–22°`).
    #[inline]
    pub fn set_narrow_passage_context(
        &mut self,
        passage_width_m: f32,
        passing_lateral_gap_m: f32,
        side_sign: f32,
        approach_t_01: f32,
    ) {
        self.passage_width_m = if passage_width_m.is_finite() {
            passage_width_m.clamp(0.40, 12.0)
        } else {
            4.0
        };
        self.passing_lateral_gap_m = if passing_lateral_gap_m.is_finite() {
            passing_lateral_gap_m.clamp(0.25, 12.0)
        } else {
            4.0
        };
        self.passing_side_sign = if side_sign < 0.0 { -1.0 } else { 1.0 };
        self.passing_approach_01 = if approach_t_01.is_finite() {
            approach_t_01.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    /// Set actor-local wind velocity `[wx, wz]` (`m/s`) and umbrella state for canopy pitch/roll tilt.
    #[inline]
    pub fn set_weather_umbrella_context(
        &mut self,
        wind_local_xz: [f32; 2],
        holding_umbrella: bool,
    ) {
        self.wind_local_xz = [
            if wind_local_xz[0].is_finite() {
                wind_local_xz[0].clamp(-25.0, 25.0)
            } else {
                0.0
            },
            if wind_local_xz[1].is_finite() {
                wind_local_xz[1].clamp(-25.0, 25.0)
            } else {
                0.0
            },
        ];
        self.holding_umbrella = holding_umbrella;
    }

    /// Set crosswalk curb proximity (`m`) and traffic handedness for curb-pause look-left-right scan.
    #[inline]
    pub fn set_crosswalk_curb_context(
        &mut self,
        dist_to_curb_m: Option<f32>,
        drive_on_right: bool,
    ) {
        let prev_in_zone = self
            .curb_dist_m
            .is_some_and(|d| (-0.15..=0.75).contains(&d));
        let now_in_zone = dist_to_curb_m.is_some_and(|d| (-0.15..=0.75).contains(&d));
        if !prev_in_zone || !now_in_zone {
            self.curb_dwell_s = 0.0;
        }
        self.curb_dist_m = dist_to_curb_m;
        self.drive_on_right = drive_on_right;
    }

    /// Read the latest sub-frame `[left, right]` footfall contact triggers for `footfall_audio`
    /// and `Ring-1` continuum ground stamps.
    #[inline]
    pub fn footfall_contact_triggers(&self) -> [FootfallContactTrigger; 2] {
        std::array::from_fn(|i| FootfallContactTrigger {
            is_left: i == 0,
            heel_strike: self.heel_strike_events[i],
            toe_off: self.toe_off_events[i],
            subframe_t: self.contact_subframe_t[i],
            sole_clearance_mm: self.last_foot_plant[i].sole_clearance_mm,
            stance_slip_pct: self.last_foot_plant[i].stance_slip_pct,
            foot_ground_dy: self.last_foot_plant[i].foot_ground_dy,
            footwear: self.footwear,
        })
    }

    /// Reset transient motion state cleanly on teleports / world restores.
    pub fn reset_phase(&mut self, heading_rad: f32) {
        self.tracks.reset();
        self.prev_stride_phase = self.stride_phase;
        self.gait_blend = 0.0;
        self.speed_mps = 0.0;
        self.prev_speed_mps = 0.0;
        self.accel_mps2 = 0.0;
        self.yaw_vel_rps = 0.0;
        self.cadence_steps_per_sec = 0.0;
        self.sprint_01 = 0.0;
        self.heading_rad = if heading_rad.is_finite() {
            heading_rad
        } else {
            0.0
        };
        self.heading_init = true;
        self.pivot_active = false;
        self.pivot_t = 0.0;
        self.heel_strike_events = [false, false];
        self.toe_off_events = [false, false];
        self.contact_subframe_t = [0.0, 0.0];
        self.stop_settle_t_s = -1.0;
        self.was_moving = false;
        self.curb_dwell_s = 0.0;
        self.active_curb_scan = CrosswalkCurbScan::default();
    }

    /// Advance dt-invariant stride phase, speed/accel/heading smoothing, turn-in-place pivot
    /// footsteps, contrapposto weight shifts, and stochastic eye-lead micro-glances.
    ///
    /// **M2 guarantee:** `stride_phase` NEVER moves backward when `speed_mps` drops or jitters.
    pub fn advance(
        &mut self,
        speed_mps: f32,
        heading_rad: f32,
        dt: f32,
        height_scale: f32,
        footwear_mult: f32,
        climbing_stairs: bool,
    ) {
        let dt = if dt.is_finite() && dt > 0.0 {
            dt.clamp(1.0 / 240.0, 0.10)
        } else {
            1.0 / 60.0
        };
        let hs = if height_scale.is_finite() {
            height_scale.clamp(0.72, 1.18)
        } else {
            1.0
        };
        self.last_dt_s = dt;
        self.prev_stride_phase = self.stride_phase;
        let prev_sprint = self.sprint_01;

        // Live crosswalk curb-pause look-left-right gaze & deceleration schedule (`character_gaze.rs`).
        if self
            .curb_dist_m
            .is_some_and(|d| (-0.15..=0.75).contains(&d))
        {
            self.curb_dwell_s = (self.curb_dwell_s + dt).min(4.0);
        } else {
            self.curb_dwell_s = 0.0;
        }
        let (_curb_attention, curb_scan) = attention_with_curb_scan(
            None,
            false,
            self.yaw_vel_rps,
            self.curb_dist_m,
            self.curb_dwell_s,
            self.drive_on_right,
        );
        self.active_curb_scan = curb_scan;

        let raw_target_speed = if speed_mps.is_finite() {
            speed_mps.clamp(0.0, 12.0)
        } else {
            0.0
        };
        let target_speed = raw_target_speed * curb_scan.speed_scale;
        let target_heading = if heading_rad.is_finite() {
            heading_rad
        } else {
            self.heading_rad
        };

        let speed_alpha = 1.0 - (-10.0 * dt).exp();
        let accel_alpha = 1.0 - (-8.5 * dt).exp();
        let yaw_alpha = 1.0 - (-11.0 * dt).exp();

        self.prev_speed_mps = self.speed_mps;
        self.speed_mps += (target_speed - self.speed_mps) * speed_alpha;
        let inst_accel = ((self.speed_mps - self.prev_speed_mps) / dt).clamp(-10.0, 10.0);
        self.accel_mps2 += (inst_accel - self.accel_mps2) * accel_alpha;

        let dyaw = if self.heading_init {
            wrap_angle_pi(target_heading - self.heading_rad)
        } else {
            self.heading_init = true;
            0.0
        };
        self.heading_rad = wrap_angle_pi(self.heading_rad + dyaw);
        let inst_yaw_vel = (dyaw / dt).clamp(-8.0, 8.0);
        self.yaw_vel_rps += (inst_yaw_vel - self.yaw_vel_rps) * yaw_alpha;

        self.climbing_stairs = climbing_stairs;
        self.grade
            .follow(self.foot_ground_pitch, dt, climbing_stairs);
        let stride_len = stride::resident_cycle(
            Self::stride_length_for_speed(
                self.speed_mps,
                height_scale,
                footwear_mult,
                climbing_stairs,
            ) * self.grade.stride_factor(),
        );
        self.stride_len_m = stride_len;

        let target_sprint = ((self.speed_mps - 1.85) / 1.55).clamp(0.0, 1.0);
        self.sprint_01 += (target_sprint - self.sprint_01) * (1.0 - (-8.0 * dt).exp());

        let moving = self.speed_mps > 0.06;
        if moving {
            self.was_moving = true;
            self.stop_settle_t_s = -1.0;
            let eff_v = self.speed_mps.min(3.30);
            let nominal = ((eff_v / stride_len) * dt).clamp(0.0, 0.35);
            let d_phase = self
                .tracks
                .step_phase(self.stride(true, hs), target_heading, nominal, dt)
                .min(0.35);
            self.stride_phase = (self.stride_phase + d_phase).rem_euclid(1.0);
            self.cadence_steps_per_sec = (2.0 * eff_v / stride_len).clamp(0.0, 3.28);
            let blend_rate = (self.speed_mps / 0.24).clamp(4.0, 14.0);
            self.gait_blend += (1.0 - self.gait_blend) * (1.0 - (-blend_rate * dt).exp());
            self.pivot_active = false;
            self.pivot_t = 0.0;
        } else {
            if self.was_moving {
                self.was_moving = false;
                self.stop_settle_t_s = 0.0;
            } else if self.stop_settle_t_s >= 0.0 {
                self.stop_settle_t_s += dt;
                if self.stop_settle_t_s > 2.2 {
                    self.stop_settle_t_s = -1.0;
                }
            }
            // Deceleration closing step: NEVER reverse `stride_phase`; gently advance forward
            // toward the nearest neutral double-support (`0.0` or `0.5`) as `gait_blend` decays!
            self.cadence_steps_per_sec = 0.0;
            if self.gait_blend > 0.005 {
                let to_half = (0.5 - self.stride_phase).rem_euclid(1.0);
                let to_zero = (1.0 - self.stride_phase).rem_euclid(1.0);
                let forward_rem = to_half.min(to_zero);
                if forward_rem > 0.002 && forward_rem < 0.45 {
                    let close_step = (dt * 1.15).min(forward_rem);
                    self.stride_phase = (self.stride_phase + close_step).rem_euclid(1.0);
                }
            }
            self.gait_blend *= (-7.5 * dt).exp();
            if self.gait_blend < 0.003 {
                self.gait_blend = 0.0;
            }

            // Turn-in-place 2-beat pivot footstep (`|dyaw| > 18°` or sustained yaw rate > 0.85 rad/s).
            if !self.pivot_active && (dyaw.abs() > 0.314 || self.yaw_vel_rps.abs() > 0.85) {
                self.pivot_active = true;
                self.pivot_t = 0.0;
                self.pivot_dir = if dyaw.abs() > 0.02 {
                    dyaw.signum()
                } else {
                    self.yaw_vel_rps.signum()
                };
            }
            if self.pivot_active {
                self.pivot_t += dt / 0.38;
                if self.pivot_t >= 1.0 {
                    self.pivot_active = false;
                    self.pivot_t = 0.0;
                }
            }
        }

        // Contrapposto idle weight shift (`7..14 s` dwell, smooth `1.2 s` weight transfer).
        if self.gait_blend < 0.25 {
            self.idle_shift_timer -= dt;
            if self.idle_shift_timer <= 0.0 {
                self.idle_target_side = -self.idle_target_side;
                self.glance_step = self.glance_step.wrapping_add(1);
                self.idle_shift_timer = 7.0 + hash_u01(self.seed, self.glance_step) * 7.0;
            }
        }
        let shift_alpha = 1.0 - (-2.4 * dt).exp();
        self.idle_weight_side += (self.idle_target_side - self.idle_weight_side) * shift_alpha;

        // Stochastic eye-lead micro-glances (`2.5..6.0 s` dwell).
        self.glance_dwell_s -= dt;
        if self.glance_dwell_s <= 0.0 {
            self.glance_step = self.glance_step.wrapping_add(1);
            let r1 = hash_u01(self.seed, self.glance_step);
            let r2 = hash_u01(self.seed, self.glance_step.wrapping_add(17));
            let r3 = hash_u01(self.seed, self.glance_step.wrapping_add(31));
            self.glance_dwell_s = 2.5 + r1 * 3.5;
            if r2 < 0.35 || moving {
                self.glance_target_yaw = 0.0;
                self.glance_target_pitch = 0.0;
            } else {
                self.glance_target_yaw = (r2 * 2.0 - 1.0) * 0.26;
                self.glance_target_pitch = (r3 * 2.0 - 1.0) * 0.065;
            }
        }
        let glance_alpha = 1.0 - (-8.5 * dt).exp();
        self.glance_yaw += (self.glance_target_yaw - self.glance_yaw) * glance_alpha;
        self.glance_pitch += (self.glance_target_pitch - self.glance_pitch) * glance_alpha;

        // Live P26 terrain/curb/stair 2-bone knee-pole IK foot-plant + sub-frame heel-strike /
        // toe-off contact triggers (`footfall_audio` & `Ring-1` continuum ground stamps).
        let eff_v_for_plant = if moving {
            self.speed_mps.min(3.30)
        } else {
            0.0
        };
        let phases = self.phase_pair();
        for (i, phase) in phases.into_iter().enumerate() {
            let is_left = i == 0;
            let swing_lift_m = sandbox_world::biomech_v12::stride::lift(
                phase,
                self.sprint_01,
                self.climbing_stairs,
            ) * hs
                * self.gait_blend;
            let plant = evaluate_terrain_foot_plant_for_stride(
                &TerrainFootPlantInput {
                    surface: self.foot_terrain_surfaces[i],
                    prev_stride_phase: self.prev_stride_phase,
                    stride_phase: self.stride_phase,
                    stride_len_m: self.stride_len_m,
                    ground_speed_mps: eff_v_for_plant,
                    dt_s: dt,
                    is_left,
                    rig_scale: hs,
                    footwear: self.footwear,
                    foot_lateral_offset_m: if is_left { 0.105 * hs } else { -0.105 * hs },
                    root_hip_height_m: CC0_REST_HIP_Y * hs,
                    thigh_len_m: CC0_REST_THIGH_LEN * hs,
                    shin_len_m: CC0_REST_SHIN_LEN * hs,
                    swing_lift_m,
                    uncoupled_slip_bias_mps: 0.0,
                },
                [prev_sprint, self.sprint_01],
                self.gait_blend,
                self.grade,
            );
            self.last_foot_plant[i] = plant;
            self.foot_ground_dy[i] = plant.foot_ground_dy;
            self.foot_ground_pitch[i] = plant.foot_ground_pitch;
            self.foot_ground_roll[i] = plant.foot_ground_roll;
            self.heel_strike_events[i] = plant.heel_strike_event;
            self.toe_off_events[i] = plant.toe_off_event;
            self.contact_subframe_t[i] = plant.contact_subframe_t;
        }
    }
}

/// Complete unified locomotion & contrapposto-idle kinematics shared by Protagonist, `LOD0`, and `LOD1`.
#[derive(Clone, Copy, Debug, Default)]
pub struct UnifiedLocomotionPose {
    /// `[left, right]` foot forward/backward offset relative to hip (`+` forward, `-` backward).
    pub foot_fwd: [f32; 2],
    /// `[left, right]` vertical swing foot clearance above ground (`m`, `0.0` while planted!).
    pub foot_lift: [f32; 2],
    /// `[left, right]` stance weight (`~0.94` planted, `~0.15` swinging).
    pub stance_weight: [f32; 2],
    /// `[left, right]` desired world-space ankle dorsiflexion (`rad`, `+` toes UP, `-` heel UP).
    pub world_ankle_dorsi: [f32; 2],
    /// `[left, right]` metatarsophalangeal toe dorsiflexion (`rad`, keeps toes flush on push-off).
    pub mtp_toe_dorsi: [f32; 2],
    /// `[left, right]` rocker-3 heel-lift ankle elevation (`m`).
    pub rocker3_ankle_lift: [f32; 2],
    /// Smooth `-cos(2*tau)` pelvis vertical vault (`m`) — peak at mid-stance, trough at double-support.
    pub pelvis_vault_y: f32,
    /// Pelvis lateral sway (`m`, `+X` over left stance foot at `phase = 0.25`, plus idle contrapposto).
    pub pelvis_sway_x: f32,
    /// Correct-sign pelvic axial yaw (`rad`, `-cos(tau)` brings leading hip forward!).
    pub pelvis_yaw: f32,
    /// Pelvis lateral roll (`rad`, contrapposto hip tilt + subtle cornering bank).
    pub pelvis_roll: f32,
    /// Pelvis/spine forward pitch lean (`rad`, acceleration & sprint lean — NEVER on root `Transform`!).
    pub pelvis_pitch_lean: f32,
    /// Counter-rotating thorax yaw (`rad`, `+cos(tau)` opposite pelvis!).
    pub thorax_yaw: f32,
    /// Spine lateral counter-roll (`rad`, balancing contrapposto hip tilt & cornering bank).
    pub spine_roll: f32,
    /// `0.24 Hz` ribcage breathing pitch (`rad`).
    pub breath_pitch: f32,
    /// `0.24 Hz` clavicle/shoulder breath lift (`rad`).
    pub clavicle_breath_lift: f32,
    /// Lateral plane of each leg relative to the translated hips.
    pub hip_splay: [f32; 2],
    /// Contact-constrained vertical offset in skeleton metres.
    pub support_dy: f32,
    /// Fore-aft shift of the same pelvis used to reach the ground.
    pub support_dz: f32,
    /// Eye-lead stochastic micro-glance yaw & pitch (`rad`).
    pub eye_glance_yaw: f32,
    pub eye_glance_pitch: f32,
    /// `35%` head follow for eye-lead micro-glances (`rad`).
    pub head_glance_yaw: f32,
    pub head_glance_pitch: f32,
    /// Neck yaw and roll that keep the gaze steady through a stride.
    pub neck_balance: Vec2,
    /// Thigh pitch and knee flexion on both skinned rigs, relative to bind.
    pub hip_pitch: [f32; 2],
    pub knee_flex: [f32; 2],
    /// `[left, right]` footwear-stabilized lateral ankle roll (`rad`) from terrain foot-plant IK.
    pub foot_ground_roll: [f32; 2],
    /// `[left, right]` sub-frame heel-strike contact trigger flags (for `footfall_audio` & `Ring-1`).
    pub heel_strike_events: [bool; 2],
    /// `[left, right]` sub-frame toe-off trigger flags.
    pub toe_off_events: [bool; 2],
    /// `[left, right]` sub-frame contact trigger fraction `[0.0, 1.0]`.
    pub contact_subframe_t: [f32; 2],
    /// Anticipatory `C^2`-quintic narrow-passage shoulder turn-in yaw (`rad`, `±14–22°`).
    pub narrow_passage_shoulder_yaw: f32,
    /// Acceleration lean, damped stop-settle rebound, and wind-angled umbrella tilt overlay.
    pub dynamics_overlay: LocomotionDynamicsOverlay,
    /// Wind-angled umbrella canopy pitch tilt (`rad`).
    pub umbrella_pitch_rad: f32,
    /// Wind-angled umbrella canopy roll tilt (`rad`).
    pub umbrella_roll_rad: f32,
    /// Active crosswalk curb-pause look-left-right eye-lead-head scan state.
    pub curb_scan: CrosswalkCurbScan,
}

#[inline]
fn smoothstep01(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl ActorLocomotionState {
    pub(crate) fn movement_weight(&self, moving: bool) -> f32 {
        self.gait_blend.clamp(0., 1.) * if moving { 1. } else { 0.25 }
    }

    pub(crate) fn swing(&self, moving: bool) -> stride::SwingCycle {
        self.tracks.swing(
            self.stride_phase,
            self.movement_weight(moving),
            self.sprint_01,
            self.speed_mps,
        )
    }

    fn phase_pair(&self) -> [f32; 2] {
        [
            self.stride_phase.rem_euclid(1.),
            (self.stride_phase + 0.5).rem_euclid(1.),
        ]
    }

    fn stride(&self, moving: bool, scale: f32) -> stride::Stride {
        stride::Stride {
            phase: self.stride_phase.rem_euclid(1.),
            length: stride::resident_cycle(self.stride_len_m) / scale,
            run: self.sprint_01.clamp(0., 1.),
            blend: self.movement_weight(moving),
            grade: self.grade,
            stairs: self.climbing_stairs,
        }
    }

    pub(crate) fn place_feet(
        &mut self,
        origin: worldgen::Point,
        at: Vec3,
        yaw: f32,
        height: f32,
        moving: bool,
    ) {
        let scale = height.clamp(0.72, 1.18);
        self.tracks.observe(origin, at);
        self.tracks
            .place(self.stride(moving, scale), yaw, scale, self.last_dt_s);
    }

    /// Sample with the actor's current scale even before its first tick.
    pub(crate) fn foot_stations(&self, moving: bool, height: f32) -> [Vec3; 2] {
        let scale = height.clamp(0.72, 1.18);
        self.tracks
            .soles(self.stride(moving, scale))
            .map(|p| p * scale)
    }
}

/// Use the last surveyed floor for an unsampled actor.
pub fn evaluate_unified_locomotion(
    state: &ActorLocomotionState,
    time_s: f32,
    height_scale: f32,
    footwear_sole_m: f32,
    is_moving: bool,
) -> UnifiedLocomotionPose {
    grounded_locomotion(
        state,
        time_s,
        height_scale,
        footwear_sole_m,
        is_moving,
        state.foot_ground_dy,
        state.foot_ground_pitch,
    )
}

pub(crate) fn grounded_locomotion(
    state: &ActorLocomotionState,
    time_s: f32,
    height_scale: f32,
    footwear_sole_m: f32,
    is_moving: bool,
    ground: [f32; 2],
    pitch: [f32; 2],
) -> UnifiedLocomotionPose {
    let hs = height_scale.clamp(0.72, 1.18);
    let blend = state.movement_weight(is_moving);
    let w_idle = 1. - blend;
    let sp = state.sprint_01.clamp(0., 1.);
    let phases = state.phase_pair();
    let steps = state.foot_stations(is_moving, hs);
    let foot_fwd = steps.map(|p| p.z);
    let mut foot_lift = steps.map(|p| p.y);
    let stance_weight = phases.map(|phase| {
        if phase < stride::support_fraction(sp) {
            0.94
        } else {
            0.15
        }
    });
    let rocker = stride::Rocker::new(phases, sp, blend, pitch);
    let world_ankle_dorsi = rocker.angles();
    let rocker3_ankle_lift = rocker
        .roll
        .map(|a| (-a).max(0.).sin() * (0.135 + footwear_sole_m * 0.15) * hs);

    // Turn-in-place 2-beat pivot footstep (`0.38 s`): outside foot lifts 4 cm in beat 1, trailing foot closes in beat 2.
    if state.pivot_active && w_idle > 0.5 {
        let outside = usize::from(state.pivot_dir > 0.0); // left turn (+1) -> right foot (1) leads
        let inside = 1 - outside;
        let pt = state.pivot_t.clamp(0.0, 1.0);
        if pt < 0.5 {
            let u = pt * 2.0;
            let arc = (PI * u).sin();
            foot_lift[outside] = foot_lift[outside].max(0.042 * hs * arc * w_idle);
        } else {
            let u = (pt - 0.5) * 2.0;
            let arc = (PI * u).sin();
            foot_lift[inside] = foot_lift[inside].max(0.032 * hs * arc * w_idle);
        }
    }

    let shoulders = state.swing(is_moving).shoulders();
    let side = state.idle_weight_side.clamp(-1., 1.);

    // Keep anticipatory passage turns separate from the walking rhythm.
    let narrow_passage_shoulder_yaw = compute_narrow_passage_shoulder_yaw(
        state.passage_width_m,
        state.passing_lateral_gap_m,
        state.passing_side_sign,
        state.passing_approach_01,
    );

    // P26: Acceleration forward trunk lean, damped stop-settle torso rebound, and wind-angled
    // umbrella canopy tilt applied strictly to pelvis/spine/prop (NEVER root Transform!).
    let dynamics_overlay = compute_locomotion_dynamics_overlay(
        state.accel_mps2,
        state.speed_mps,
        state.stop_settle_t_s,
        state.wind_local_xz,
        state.holding_umbrella,
    );
    let sprint_lean = (0.028 + 0.11 * sp + state.grade.trunk_pitch()) * blend;
    let pelvis_pitch_lean = (dynamics_overlay.pitch_rad + sprint_lean * 0.65).clamp(-0.14, 0.24);
    let corner_bank =
        (-state.yaw_vel_rps * state.speed_mps.clamp(0.0, 6.0) * 0.024).clamp(-0.12, 0.12) * blend;
    let mut pelvis = stride::Pelvis::at(state.stride(is_moving, hs), side, corner_bank * 0.45);
    state.tracks.balance(&mut pelvis);
    let pelvis_roll = pelvis.roll;
    let pelvis_yaw = pelvis.yaw;
    let thorax_yaw = shoulders.yaw - pelvis_yaw + narrow_passage_shoulder_yaw;
    let pelvis_vault_y = pelvis.vault;
    let spine_roll = shoulders.roll - side * 0.042 * w_idle
        + corner_bank * 0.55
        + dynamics_overlay.wind_trunk_roll_rad;

    // M4: 0.24 Hz ribcage + `+1.6°` clavicle/shoulder breathing.
    let breath_wave = (TAU * 0.24 * time_s).sin();
    let breath_pitch = breath_wave * 0.026;
    let clavicle_breath_lift = (0.016 + breath_wave * 0.028).max(-0.015);

    // World travel already reflects the resident's height. Undo actor
    // scale exactly once, before converting to the shared bind pose.
    let targets = [0, 1].map(|i| steps[i].with_y(ground[i] + foot_lift[i]) / hs);
    let (hips, legs) = pelvis.plant(targets, rocker);
    let [hip_pitch, knee_flex, mtp_toe_dorsi, hip_splay] =
        [0, 1, 3, 4].map(|component| legs.map(|l| l[component]));

    // M4 + P26: Eye-lead stochastic micro-glances, layered with crosswalk curb-pause look-left-right
    // saccades (`character_gaze::attention_with_curb_scan`) when approaching a curb.
    let (curb_att, curb_scan) = attention_with_curb_scan(
        None,
        false,
        state.yaw_vel_rps,
        state.curb_dist_m,
        state.curb_dwell_s,
        state.drive_on_right,
    );
    let (eye_glance_yaw, eye_glance_pitch, head_glance_yaw, head_glance_pitch) = if curb_scan.active
    {
        (
            curb_att.head.x + curb_att.eyes.x,
            curb_att.head.y + curb_att.eyes.y,
            curb_att.head.x,
            curb_att.head.y,
        )
    } else {
        (
            state.glance_yaw,
            state.glance_pitch + curb_scan.gaze_pitch_rad * 0.5,
            state.glance_yaw * 0.35,
            state.glance_pitch * 0.35 + curb_scan.gaze_pitch_rad * 0.5,
        )
    };

    UnifiedLocomotionPose {
        foot_fwd,
        foot_lift,
        stance_weight,
        world_ankle_dorsi,
        mtp_toe_dorsi,
        rocker3_ankle_lift,
        pelvis_vault_y,
        pelvis_sway_x: hips.x,
        pelvis_yaw,
        pelvis_roll,
        pelvis_pitch_lean,
        thorax_yaw,
        spine_roll,
        breath_pitch,
        clavicle_breath_lift,
        hip_splay,
        support_dy: hips.y,
        support_dz: hips.z,
        eye_glance_yaw,
        eye_glance_pitch,
        head_glance_yaw,
        head_glance_pitch,
        neck_balance: Vec2::new(shoulders.head_yaw(), shoulders.head_roll()),
        hip_pitch,
        knee_flex,
        foot_ground_roll: state.foot_ground_roll,
        heel_strike_events: state.heel_strike_events,
        toe_off_events: state.toe_off_events,
        contact_subframe_t: state.contact_subframe_t,
        narrow_passage_shoulder_yaw,
        dynamics_overlay,
        umbrella_pitch_rad: dynamics_overlay.umbrella_pitch_rad,
        umbrella_roll_rad: dynamics_overlay.umbrella_roll_rad,
        curb_scan,
    }
}

// ============================================================================
// M5: Character-Space Conjugate Bone Deltas, Ankle Compensation & Seated IK
// ============================================================================

/// Conjugate a character-space rotation `q_char` (`+X=left, +Y=up, +Z=forward`) into the local
/// frame of a bone whose bind-pose world rotation is `rest_world_rot`.
///
/// Guarantees `rest_world_rot * conjugate_char_delta(rest_world_rot, q_char) == q_char * rest_world_rot`,
/// completely eliminating `-25.8°` `Hips` yaw->roll coupling and skewed glTF bone-axis drift.
#[inline]
pub fn conjugate_char_delta(rest_world_rot: Quat, q_char: Quat) -> Quat {
    let rw = rest_world_rot.normalize();
    (rw.inverse() * q_char.normalize() * rw).normalize()
}

/// Apply character-space rotation `q_char` onto a bone with bind-pose `(rest_local_rot, rest_world_rot)`.
#[inline]
pub fn apply_char_space_bone_delta(
    rest_local_rot: Quat,
    rest_world_rot: Quat,
    q_char: Quat,
) -> Quat {
    (rest_local_rot * conjugate_char_delta(rest_world_rot, q_char)).normalize()
}

/// Compute the exact character-space X-rotation delta for `L_Foot`/`R_Foot` by subtracting the
/// parent shin's accumulated tilt (`knee_flex_back - hip_pitch_fwd`) from the desired world-space
/// ankle dorsiflexion (`+` = toes UP, `0` = flat sole, `-` = heel lifted).
///
/// Eliminates M5 `-12°` idle and `-58°` push-off toe plunge!
#[inline]
pub fn compute_foot_char_pitch_delta(
    hip_pitch_fwd: f32,
    knee_flex_back: f32,
    world_ankle_dorsi: f32,
) -> f32 {
    let shin_char_x = knee_flex_back - hip_pitch_fwd;
    let desired_foot_char_x = -world_ankle_dorsi;
    (desired_foot_char_x - shin_char_x).clamp(-1.35, 1.35)
}

/// Solve exact 2-bone seated floor-contact leg IK (`Hips.y = seat_surface_y + 0.095 * h_scale`,
/// ankle grounded at `floor_y + ankle_z` -> `0 mm` toe floor clip!).
///
/// Returns `(hip_pitch_fwd, knee_flex_back, world_ankle_dorsi)`.
pub fn solve_seated_floor_contact_leg_ik(
    hips_y: f32,
    floor_y: f32,
    ankle_z: f32,
    thigh_len: f32,
    shin_len: f32,
    foot_fwd_m: f32,
) -> (f32, f32, f32) {
    let hip_to_ankle_y = (hips_y - (floor_y + ankle_z)).clamp(0.18, thigh_len + shin_len - 0.04);
    let fwd = foot_fwd_m.clamp(0.14, 0.46);
    let min_span = (thigh_len - shin_len).abs() + 0.04;
    let max_span = thigh_len + shin_len - 0.015;
    let reach = fwd.hypot(hip_to_ankle_y).clamp(min_span, max_span);

    // Axis angle forward from vertical downward (`-Y` toward `+Z`).
    let axis_fwd = fwd.atan2(hip_to_ankle_y);
    let cos_hip_tri = ((reach * reach + thigh_len * thigh_len - shin_len * shin_len)
        / (2.0 * reach * thigh_len))
        .clamp(-1.0, 1.0);
    let hip_pitch_fwd = (axis_fwd + cos_hip_tri.acos()).clamp(0.65, 1.58);

    let cos_knee_int = ((thigh_len * thigh_len + shin_len * shin_len - reach * reach)
        / (2.0 * thigh_len * shin_len))
        .clamp(-1.0, 1.0);
    let knee_flex_back = (PI - cos_knee_int.acos()).clamp(0.55, 1.72);

    // Flat planted sole on the floor (`world_ankle_dorsi = 0.0`).
    (hip_pitch_fwd, knee_flex_back, 0.0)
}

/// Smooth ergonomic seated-to-standing chair pullback alignment coupled to
/// `zeroclip_v14::evaluate_ergonomic_chair_pullback` and floor-contact leg IK (`P26`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeatedStandChairAlignment {
    pub chair_xy: [f32; 2],
    pub chair_pull_offset_m: f32,
    pub hand_on_chair_weight: f32,
    pub hips_y: f32,
    pub torso_forward_pitch_rad: f32,
    pub hip_pitch_fwd: f32,
    pub knee_flex_back: f32,
    pub world_ankle_dorsi: f32,
    pub seat_clearance_m: f32,
}

/// Evaluate smooth `C^2`-quintic seated-to-standing ergonomic chair pullback alignment (`0.0` =
/// tucked seated at table, `1.0` = chair pulled back `+16.5 cm`, standing clear with `0 mm` toe clip).
#[allow(clippy::too_many_arguments)]
pub fn evaluate_seated_to_standing_chair_alignment(
    stand_progress_01: f32,
    chair_home_xy: [f32; 2],
    pull_out_dir_xy: [f32; 2],
    seat_surface_y: f32,
    floor_y: f32,
    ankle_z: f32,
    height_scale: f32,
) -> SeatedStandChairAlignment {
    let hs = if height_scale.is_finite() {
        height_scale.clamp(0.72, 1.18)
    } else {
        1.0
    };
    let u_raw = if stand_progress_01.is_finite() {
        stand_progress_01.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let u = u_raw * u_raw * u_raw * (10.0 + u_raw * (-15.0 + 6.0 * u_raw));

    // Normalize chair slide direction away from table.
    let dir_len = pull_out_dir_xy[0].hypot(pull_out_dir_xy[1]);
    let dir = if dir_len > 1e-5 {
        [pull_out_dir_xy[0] / dir_len, pull_out_dir_xy[1] / dir_len]
    } else {
        [1.0, 0.0]
    };

    // Map stand progress `0.0 -> 1.0` cleanly from seated tuck (`t_s = 11.15`) back to full
    // pulled-out clearance (`t_s = 8.40`, `+0.165 m` chair pullback vs `0.090 m` seated tuck).
    let pull_m = 0.165_f32;
    let tuck_m = 0.075_f32;
    let t_s = 11.15 - (11.15 - 8.40) * u;
    let chair = evaluate_ergonomic_chair_pullback(t_s, chair_home_xy, dir, pull_m, tuck_m);

    // Biomechanical sit-to-stand hip elevation + forward momentum-transfer lean peaking at seat-off (`u ≈ 0.45`).
    let seated_hips_y = (seat_surface_y + 0.095 * hs).max(floor_y + 0.38 * hs);
    let standing_hips_y = floor_y + CC0_REST_HIP_Y * hs;
    let hips_y = seated_hips_y + (standing_hips_y - seated_hips_y) * u;
    let momentum_bell = (PI * u).sin().powf(1.3);
    let torso_forward_pitch_rad = 0.24 * momentum_bell;

    // Feet draw slightly back underneath CoM during rise, keeping soles planted flush (`0 mm` toe clip).
    let thigh_len = CC0_REST_THIGH_LEN * hs;
    let shin_len = CC0_REST_SHIN_LEN * hs;
    let foot_fwd_m = (0.34 - 0.18 * u) * hs;
    let (sit_hp, sit_kf, wd) = solve_seated_floor_contact_leg_ik(
        hips_y, floor_y, ankle_z, thigh_len, shin_len, foot_fwd_m,
    );
    // Smoothly transition from 2-bone seated leg IK into natural upright extension as `u -> 1.0`.
    let stand_blend = smoothstep01(0.75, 1.0, u);
    let hip_pitch_fwd = sit_hp * (1.0 - stand_blend);
    let knee_flex_back = sit_kf * (1.0 - stand_blend) + 0.044 * stand_blend;
    let seat_clearance_m = (chair.pull_offset_m - (pull_m - tuck_m)).max(0.0);

    SeatedStandChairAlignment {
        chair_xy: chair.chair_xy,
        chair_pull_offset_m: chair.pull_offset_m,
        hand_on_chair_weight: chair.hand_on_chair_weight,
        hips_y,
        torso_forward_pitch_rad,
        hip_pitch_fwd,
        knee_flex_back,
        world_ankle_dorsi: wd,
        seat_clearance_m,
    }
}

/// Unified 3-capsule anti-clip arm solver (`solve_arm_3capsule_v12` -> singularity-free
/// `solve_cc0_arm_deltas`) returning `(clavicle_lift_rad, clavicle_protract_rad, delta_upper,
/// delta_forearm, cleared_u_cc0, cleared_f_cc0)`.
#[allow(clippy::too_many_arguments)]
pub fn solve_unified_cc0_arm(
    is_right: bool,
    height_scale: f32,
    torso_clearance_m: f32,
    hip_drop_m: f32,
    u_cc0_desired: Vec3,
    f_cc0_desired: Vec3,
    thigh_l_knee_zup: BiomechVec3,
    thigh_r_knee_zup: BiomechVec3,
) -> (f32, f32, Quat, Quat, Vec3, Vec3) {
    let is_left = !is_right;
    let out_s = if is_left { 1.0_f32 } else { -1.0_f32 };
    let hs = height_scale.clamp(0.72, 1.18);
    let u_in = u_cc0_desired.normalize_or(Vec3::NEG_Y);
    let f_in = f_cc0_desired.normalize_or(u_in);

    // Convert CC0 Y-up (`+X=left, +Y=up, +Z=fwd`) -> biomech_v12 Z-up (`+X=left, -Y=fwd, +Z=up`).
    let dir_h_zup = BiomechVec3::new(u_in.x, -u_in.z, u_in.y).normalized();
    let dir_f_zup = BiomechVec3::new(f_in.x, -f_in.z, f_in.y).normalized();

    let arm_out = solve_arm_3capsule_v12(&ArmClearanceInputV12 {
        shoulder_world: BiomechVec3::new(out_s * 0.176 * hs, 0.0, (1.368 + hip_drop_m) * hs),
        upper_arm_len: 0.250 * hs,
        forearm_len: 0.242 * hs,
        dir_humerus: dir_h_zup,
        dir_forearm: dir_f_zup,
        char_fwd: BiomechVec3::new(0.0, -1.0, 0.0),
        char_left: BiomechVec3::X,
        is_left,
        rig_scale: hs,
        torso_clearance_m,
        spine_a: BiomechVec3::new(0.0, 0.0, (0.92 + hip_drop_m) * hs),
        spine_b: BiomechVec3::new(0.0, 0.0, (1.36 + hip_drop_m) * hs),
        // Calibrate `solve_arm_3capsule_v12`'s `r_thigh = 0.160 * hs` capsule outer envelope to the
        // true CC0 v3 `1.72 m` lateral trouser+hand clearance (`0.048 + 0.160 = 0.208 m`) so relaxed
        // hanging idle arms (`~6°` from vertical) clear the thigh without spurious A-pose flare!
        thigh_l_a: BiomechVec3::new(0.048 * hs, 0.0, (0.898 + hip_drop_m) * hs),
        thigh_l_b: BiomechVec3::new(
            (thigh_l_knee_zup.x - 0.057 * hs).max(0.02 * hs),
            thigh_l_knee_zup.y,
            thigh_l_knee_zup.z,
        ),
        thigh_r_a: BiomechVec3::new(-0.048 * hs, 0.0, (0.898 + hip_drop_m) * hs),
        thigh_r_b: BiomechVec3::new(
            (thigh_r_knee_zup.x + 0.057 * hs).min(-0.02 * hs),
            thigh_r_knee_zup.y,
            thigh_r_knee_zup.z,
        ),
    });

    // Convert cleared Z-up unit vectors back to CC0 Y-up space (`+X=left, +Y=up, +Z=fwd`).
    let u_cleared = Vec3::new(
        arm_out.dir_humerus_cleared.x,
        arm_out.dir_humerus_cleared.z,
        -arm_out.dir_humerus_cleared.y,
    )
    .normalize_or(u_in);
    let f_cleared = Vec3::new(
        arm_out.dir_forearm_cleared.x,
        arm_out.dir_forearm_cleared.z,
        -arm_out.dir_forearm_cleared.y,
    )
    .normalize_or(f_in);

    let clav_lift = arm_out.clavicle_lift_deg.to_radians();
    let clav_pro = arm_out.clavicle_protract_deg.to_radians();
    let (du, df) = solve_cc0_arm_deltas(is_right, clav_lift, u_cleared, f_cleared);
    (clav_lift, clav_pro, du, df, u_cleared, f_cleared)
}

/// Convert `explorer_figure::solve_driver_steering_arms` into CC0 torso-space `(u_dir, f_dir)`
/// pairs (`[left, right]`) and Codman clavicle lifts so NPC drivers grip the steering wheel /
/// bicycle handlebars with identical real IK to the Protagonist!
pub fn solve_npc_driver_steering_cc0_arms(
    steer_rad: f32,
    is_bicycle: bool,
) -> ([(Vec3, Vec3); 2], [f32; 2]) {
    let raw = solve_driver_steering_arms(steer_rad, is_bicycle);
    let mut dirs = [(Vec3::NEG_Y, Vec3::Z); 2];
    let mut clavs = [0.0_f32; 2];
    for i in 0..2 {
        let (sh, el) = raw[i];
        let u_leg = sh * Vec3::NEG_Y;
        let f_leg = (sh * el) * Vec3::NEG_Y;
        // Mirror legacy `-X=left` into CC0 `+X=left`.
        let u_cc0 = Vec3::new(-u_leg.x, u_leg.y, u_leg.z).normalize_or(Vec3::NEG_Y);
        let f_cc0 = Vec3::new(-f_leg.x, f_leg.y, f_leg.z).normalize_or(u_cc0);
        dirs[i] = (u_cc0, f_cc0);
        clavs[i] = ((u_cc0.y + 0.30).max(0.0) * 0.22).clamp(0.0, 0.24);
    }
    (dirs, clavs)
}

// ============================================================================
// M6: Zero-Alloc `C^2` Bollo Quintic `PostureInertializer` Component Wrapper
// ============================================================================

/// The player and the cast retain offsets for the very same joints.
pub(crate) const INERTIAL_JOINTS: [Cc0BoneRole; POSTURE_INERTIAL_BONE_COUNT] = [
    Cc0BoneRole::Hips,
    Cc0BoneRole::Spine,
    Cc0BoneRole::Spine1,
    Cc0BoneRole::ChestOrSpine2,
    Cc0BoneRole::LClavicle,
    Cc0BoneRole::RClavicle,
    Cc0BoneRole::Neck,
    Cc0BoneRole::Head,
    Cc0BoneRole::LThigh,
    Cc0BoneRole::RThigh,
    Cc0BoneRole::LShin,
    Cc0BoneRole::RShin,
    Cc0BoneRole::LFoot,
    Cc0BoneRole::RFoot,
    Cc0BoneRole::LToe,
    Cc0BoneRole::RToe,
    Cc0BoneRole::LUpperArm,
    Cc0BoneRole::RUpperArm,
    Cc0BoneRole::LForearm,
    Cc0BoneRole::RForearm,
    Cc0BoneRole::LHand,
    Cc0BoneRole::RHand,
    Cc0BoneRole::Jaw,
    Cc0BoneRole::Eye,
];

/// Map a canonical CC0 bone role onto its fixed slot (`0..24`) in `PostureInertializer`.
#[inline]
pub(crate) const fn posture_inertial_slot(role: Cc0BoneRole) -> Option<usize> {
    match role {
        Cc0BoneRole::Hips => Some(0),
        Cc0BoneRole::Spine => Some(1),
        Cc0BoneRole::Spine1 => Some(2),
        Cc0BoneRole::ChestOrSpine2 => Some(3),
        Cc0BoneRole::LClavicle => Some(4),
        Cc0BoneRole::RClavicle => Some(5),
        Cc0BoneRole::Neck => Some(6),
        Cc0BoneRole::Head => Some(7),
        Cc0BoneRole::LThigh => Some(8),
        Cc0BoneRole::RThigh => Some(9),
        Cc0BoneRole::LShin => Some(10),
        Cc0BoneRole::RShin => Some(11),
        Cc0BoneRole::LFoot => Some(12),
        Cc0BoneRole::RFoot => Some(13),
        Cc0BoneRole::LToe => Some(14),
        Cc0BoneRole::RToe => Some(15),
        Cc0BoneRole::LUpperArm => Some(16),
        Cc0BoneRole::RUpperArm => Some(17),
        Cc0BoneRole::LForearm => Some(18),
        Cc0BoneRole::RForearm => Some(19),
        Cc0BoneRole::LHand => Some(20),
        Cc0BoneRole::RHand => Some(21),
        Cc0BoneRole::Jaw => Some(22),
        Cc0BoneRole::Eye => Some(23),
        Cc0BoneRole::LFinger { .. }
        | Cc0BoneRole::RFinger { .. }
        | Cc0BoneRole::ArmTwist { .. } => None,
    }
}

/// Stable `u16` posture/action state ID for triggering `PostureInertializer` transitions.
#[inline]
pub const fn posture_state_id(
    posture: ActorPosture,
    gesture: SkuGestureKind,
    driving: bool,
) -> u16 {
    let base: u16 = match posture {
        ActorPosture::IdleRelaxed => 1,
        ActorPosture::WalkNatural => 2,
        ActorPosture::StrutBrisk => 3,
        ActorPosture::CarryBag => 4,
        ActorPosture::ClimbStairs => 5,
        ActorPosture::ConverseNatural => 6,
        ActorPosture::WorkTending => 7,
        ActorPosture::SitTable => 8,
        ActorPosture::SitReading => 9,
        ActorPosture::LookAround => 10,
        ActorPosture::WarmWave => 11,
        ActorPosture::RestStretch => 12,
        ActorPosture::UseToilet => 13,
        ActorPosture::TakeShower => 14,
        ActorPosture::WashHands => 15,
        ActorPosture::SupineBed => 16,
        ActorPosture::OperateMachine => 17,
        ActorPosture::ShopBrowse => 18,
        ActorPosture::EntertainCheer => 19,
        ActorPosture::CleanSweep => 20,
        ActorPosture::TreatPatient => 21,
        ActorPosture::CookStove => 22,
        ActorPosture::RepairUtility => 23,
    };
    let g_off: u16 = (gesture as u16) * 64;
    let d_off: u16 = if driving { 32 } else { 0 };
    base + d_off + g_off
}

/// Choose a biomechanically natural Bollo quintic blend window (`0.22–0.36 s`) for any transition.
#[inline]
pub const fn posture_transition_duration_s(prev_id: u16, next_id: u16) -> f32 {
    let p_base = prev_id & 31;
    let n_base = next_id & 31;
    if p_base == 16 || n_base == 16 {
        // SupineBed <-> standing/sitting
        0.36
    } else if matches!(p_base, 8 | 9 | 13) || matches!(n_base, 8 | 9 | 13) {
        // SitTable / SitReading / UseToilet <-> standing/walking
        0.34
    } else if matches!(p_base, 7 | 17 | 20 | 21 | 22 | 23)
        || matches!(n_base, 7 | 17 | 20 | 21 | 22 | 23)
    {
        // Labor / crouch / stove / clinic work
        0.28
    } else if p_base == n_base {
        // Same base posture, gesture overlay change
        0.22
    } else {
        // Idle <-> Walk <-> Run <-> Carry <-> Talk
        0.24
    }
}

/// Inline, zero-allocation `C^2` Bollo quintic pose inertializer component attached to every
/// rigged actor (`Protagonist` and `NPC`) to eliminate 1-frame posture teleports.
#[derive(Component, Clone, Copy, Debug)]
pub struct ActorPostureInertializer {
    pub inner: PostureInertializer,
    pub prev_hips_pos: [f32; 3],
    pub prev_bones_xyzw: [[f32; 4]; POSTURE_INERTIAL_BONE_COUNT],
    pub initialized: bool,
}

impl Default for ActorPostureInertializer {
    fn default() -> Self {
        Self::new(0)
    }
}

impl ActorPostureInertializer {
    pub fn new(initial_posture_id: u16) -> Self {
        Self {
            inner: PostureInertializer::new(initial_posture_id),
            prev_hips_pos: [0.0; 3],
            prev_bones_xyzw: [[0.0, 0.0, 0.0, 1.0]; POSTURE_INERTIAL_BONE_COUNT],
            initialized: false,
        }
    }

    pub fn reset(&mut self, posture_id: u16) {
        self.inner.reset(posture_id);
        self.initialized = false;
    }

    /// Fitted actions ease into their own moving contacts. Keep their exact
    /// pose as the departure point for the next free movement.
    pub(crate) fn follow_contact(
        &mut self,
        posture_id: u16,
        hips: Vec3,
        bones: &[Quat; POSTURE_INERTIAL_BONE_COUNT],
    ) -> (Vec3, [Quat; POSTURE_INERTIAL_BONE_COUNT]) {
        if !self.initialized || self.inner.is_active() || self.inner.active_posture_id != posture_id
        {
            self.inner.reset(posture_id);
        }
        self.prev_hips_pos = hips.to_array();
        self.prev_bones_xyzw = std::array::from_fn(|i| bones[i].normalize().to_array());
        self.initialized = true;
        (hips, *bones)
    }

    /// Snapshot and smooth a full 24-bone character-space target pose (`0` heap allocs).
    /// Returns `(blended_hips_pos, blended_bones_xyzw)`.
    pub fn evaluate_and_blend(
        &mut self,
        posture_id: u16,
        dt: f32,
        target_hips: Vec3,
        target_bones: &[Quat; POSTURE_INERTIAL_BONE_COUNT],
    ) -> (Vec3, [Quat; POSTURE_INERTIAL_BONE_COUNT]) {
        if !self.initialized {
            return self.follow_contact(posture_id, target_hips, target_bones);
        }
        let target_hips_arr = target_hips.to_array();
        let target_xyzw: [[f32; 4]; POSTURE_INERTIAL_BONE_COUNT] =
            std::array::from_fn(|i| target_bones[i].normalize().to_array());

        if posture_id != self.inner.active_posture_id {
            let from = self.inner.active_posture_id;
            let dur = posture_transition_duration_s(from, posture_id);
            // Walking, running and shifting weight already ease through the
            // stride solver. Another root or leg offset would drag a planted
            // shoe. Keep arm follow-through and full-body sit/stand blends.
            let supported = |id: u16| matches!(id & 63, 1..=5);
            if supported(from) && supported(posture_id) {
                self.prev_hips_pos = target_hips_arr;
                self.prev_bones_xyzw[0] = target_xyzw[0];
                self.prev_bones_xyzw[8..16].copy_from_slice(&target_xyzw[8..16]);
            }
            self.inner.trigger_transition_xyzw(
                posture_id,
                self.prev_hips_pos,
                target_hips_arr,
                &self.prev_bones_xyzw,
                &target_xyzw,
                dur,
            );
        }

        let safe_dt = if dt.is_finite() && dt > 0.0 {
            dt.clamp(1.0 / 240.0, 0.10)
        } else {
            1.0 / 60.0
        };
        self.inner.step(safe_dt);

        let out_hips_arr = self.inner.apply_hips(target_hips_arr);
        let mut out_xyzw = target_xyzw;
        let mut out_quats = *target_bones;
        if self.inner.is_active() {
            for i in 0..POSTURE_INERTIAL_BONE_COUNT {
                let blended = self.inner.apply_bone_xyzw(i, target_xyzw[i]);
                out_xyzw[i] = blended;
                out_quats[i] = Quat::from_array(blended).normalize();
            }
        }

        // Persist the blended frame so rapid consecutive transitions remain strictly `C^2` smooth!
        self.prev_hips_pos = out_hips_arr;
        self.prev_bones_xyzw = out_xyzw;
        (Vec3::from_array(out_hips_arr), out_quats)
    }
}

// ============================================================================
// Unified Lazy Per-SKU CGI Hand Props (`47` variants in `u64` bitmask, `0 B` VRAM)
// ============================================================================

/// Unified physical hand/socket prop catalog merging all `14` `HeldPropKind`s, `4` new zero-VRAM
/// procedural CGI meshes (`UmbrellaCanopy`, `BeverageBottle`, `FlowerBouquet`,
/// `MedicinePackBottle`), and all `29` distinct `RoutinePropKind`s (`47 <= 64` bits).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum UnifiedPropKind {
    // --- Existing 14 HeldPropKind variants (`0..=13`) ---
    Briefcase = 0,
    TrekkingPole = 1,
    OpenBook = 2,
    EspressoCup = 3,
    CastIronSkillet = 4,
    WoodenTastingSpoon = 5,
    WovenMarketTote = 6,
    BrassLantern = 7,
    GlacierCleaver = 8,
    LuthierViolin = 9,
    BroomMop = 10,
    MedicalClipboard = 11,
    UtilityWrench = 12,
    SupplyCrate = 13,
    // --- New 4 zero-VRAM procedural CGI meshes (`14..=17`, #660 Track B) ---
    UmbrellaCanopy = 14,
    BeverageBottle = 15,
    FlowerBouquet = 16,
    MedicinePackBottle = 17,
    // --- Merged 29 RoutinePropKind variants (`18..=46`) ---
    CoffeeMugLeft = 18,
    MokaPot = 19,
    Spatula = 20,
    BreakfastPlate = 21,
    Fork = 22,
    Handheld = 23,
    Toothbrush = 24,
    Clipboard = 25,
    Pen = 26,
    GroceryBag = 27,
    Microphone = 28,
    Dumbbell = 29,
    LeftDumbbell = 30,
    Headphones = 31,
    ShowerMist = 32,
    PrepHam = 33,
    PrepBacon = 34,
    PrepGrilledToast = 35,
    PrepOrangeJuice = 36,
    PrepSimpleSalad = 37,
    PrepFriedMushrooms = 38,
    PrepSandwich = 39,
    PlateHam = 40,
    PlateBacon = 41,
    PlateGrilledToast = 42,
    PlateOrangeJuice = 43,
    PlateSimpleSalad = 44,
    PlateFriedMushrooms = 45,
    PlateSandwich = 46,
}

impl UnifiedPropKind {
    pub const COUNT: usize = 47;

    pub const ALL: [Self; Self::COUNT] = [
        Self::Briefcase,
        Self::TrekkingPole,
        Self::OpenBook,
        Self::EspressoCup,
        Self::CastIronSkillet,
        Self::WoodenTastingSpoon,
        Self::WovenMarketTote,
        Self::BrassLantern,
        Self::GlacierCleaver,
        Self::LuthierViolin,
        Self::BroomMop,
        Self::MedicalClipboard,
        Self::UtilityWrench,
        Self::SupplyCrate,
        Self::UmbrellaCanopy,
        Self::BeverageBottle,
        Self::FlowerBouquet,
        Self::MedicinePackBottle,
        Self::CoffeeMugLeft,
        Self::MokaPot,
        Self::Spatula,
        Self::BreakfastPlate,
        Self::Fork,
        Self::Handheld,
        Self::Toothbrush,
        Self::Clipboard,
        Self::Pen,
        Self::GroceryBag,
        Self::Microphone,
        Self::Dumbbell,
        Self::LeftDumbbell,
        Self::Headphones,
        Self::ShowerMist,
        Self::PrepHam,
        Self::PrepBacon,
        Self::PrepGrilledToast,
        Self::PrepOrangeJuice,
        Self::PrepSimpleSalad,
        Self::PrepFriedMushrooms,
        Self::PrepSandwich,
        Self::PlateHam,
        Self::PlateBacon,
        Self::PlateGrilledToast,
        Self::PlateOrangeJuice,
        Self::PlateSimpleSalad,
        Self::PlateFriedMushrooms,
        Self::PlateSandwich,
    ];

    #[inline]
    pub const fn bit(self) -> u64 {
        1u64 << (self as u8)
    }

    #[inline]
    pub const fn from_held_prop(prop: HeldPropKind) -> Self {
        match prop {
            HeldPropKind::Briefcase => Self::Briefcase,
            HeldPropKind::TrekkingPole => Self::TrekkingPole,
            HeldPropKind::OpenBook => Self::OpenBook,
            HeldPropKind::EspressoCup => Self::EspressoCup,
            HeldPropKind::CastIronSkillet => Self::CastIronSkillet,
            HeldPropKind::WoodenTastingSpoon => Self::WoodenTastingSpoon,
            HeldPropKind::WovenMarketTote => Self::WovenMarketTote,
            HeldPropKind::BrassLantern => Self::BrassLantern,
            HeldPropKind::GlacierCleaver => Self::GlacierCleaver,
            HeldPropKind::LuthierViolin => Self::LuthierViolin,
            HeldPropKind::BroomMop => Self::BroomMop,
            HeldPropKind::MedicalClipboard => Self::MedicalClipboard,
            HeldPropKind::UtilityWrench => Self::UtilityWrench,
            HeldPropKind::SupplyCrate => Self::SupplyCrate,
        }
    }

    #[inline]
    pub const fn from_actor_prop(prop: ActorHeldProp) -> Option<Self> {
        match prop {
            ActorHeldProp::None => None,
            ActorHeldProp::Briefcase => Some(Self::Briefcase),
            ActorHeldProp::TrekkingPole => Some(Self::TrekkingPole),
            ActorHeldProp::OpenBook => Some(Self::OpenBook),
            ActorHeldProp::EspressoCup => Some(Self::EspressoCup),
            ActorHeldProp::CastIronSkillet => Some(Self::CastIronSkillet),
            ActorHeldProp::WoodenTastingSpoon => Some(Self::WoodenTastingSpoon),
            ActorHeldProp::WovenMarketTote => Some(Self::WovenMarketTote),
            ActorHeldProp::BrassLantern => Some(Self::BrassLantern),
            ActorHeldProp::GlacierCleaver => Some(Self::GlacierCleaver),
            ActorHeldProp::LuthierViolin => Some(Self::LuthierViolin),
        }
    }

    #[inline]
    pub const fn to_actor_prop(self) -> ActorHeldProp {
        match self {
            Self::Briefcase => ActorHeldProp::Briefcase,
            Self::TrekkingPole => ActorHeldProp::TrekkingPole,
            Self::OpenBook => ActorHeldProp::OpenBook,
            Self::EspressoCup | Self::CoffeeMugLeft | Self::BeverageBottle => {
                ActorHeldProp::EspressoCup
            }
            Self::CastIronSkillet | Self::MokaPot | Self::Spatula => ActorHeldProp::CastIronSkillet,
            Self::WoodenTastingSpoon | Self::Fork => ActorHeldProp::WoodenTastingSpoon,
            Self::WovenMarketTote
            | Self::GroceryBag
            | Self::FlowerBouquet
            | Self::UmbrellaCanopy
            | Self::MedicinePackBottle => ActorHeldProp::WovenMarketTote,
            Self::BrassLantern => ActorHeldProp::BrassLantern,
            Self::GlacierCleaver => ActorHeldProp::GlacierCleaver,
            Self::LuthierViolin => ActorHeldProp::LuthierViolin,
            _ => ActorHeldProp::Briefcase,
        }
    }

    #[inline]
    #[allow(dead_code)]
    pub(crate) const fn from_routine_prop(prop: RoutinePropKind) -> Self {
        match prop {
            RoutinePropKind::CoffeeMug => Self::EspressoCup,
            RoutinePropKind::CoffeeMugLeft => Self::CoffeeMugLeft,
            RoutinePropKind::MokaPot => Self::MokaPot,
            RoutinePropKind::Skillet => Self::CastIronSkillet,
            RoutinePropKind::PrepHam => Self::PrepHam,
            RoutinePropKind::PrepBacon => Self::PrepBacon,
            RoutinePropKind::PrepGrilledToast => Self::PrepGrilledToast,
            RoutinePropKind::PrepOrangeJuice => Self::PrepOrangeJuice,
            RoutinePropKind::PrepSimpleSalad => Self::PrepSimpleSalad,
            RoutinePropKind::PrepFriedMushrooms => Self::PrepFriedMushrooms,
            RoutinePropKind::PrepSandwich => Self::PrepSandwich,
            RoutinePropKind::Spatula => Self::Spatula,
            RoutinePropKind::BreakfastPlate => Self::BreakfastPlate,
            RoutinePropKind::PlateHam => Self::PlateHam,
            RoutinePropKind::PlateBacon => Self::PlateBacon,
            RoutinePropKind::PlateGrilledToast => Self::PlateGrilledToast,
            RoutinePropKind::PlateOrangeJuice => Self::PlateOrangeJuice,
            RoutinePropKind::PlateSimpleSalad => Self::PlateSimpleSalad,
            RoutinePropKind::PlateFriedMushrooms => Self::PlateFriedMushrooms,
            RoutinePropKind::PlateSandwich => Self::PlateSandwich,
            RoutinePropKind::Fork => Self::Fork,
            RoutinePropKind::OpenBook => Self::OpenBook,
            RoutinePropKind::Handheld => Self::Handheld,
            RoutinePropKind::Toothbrush => Self::Toothbrush,
            RoutinePropKind::Clipboard => Self::Clipboard,
            RoutinePropKind::Pen => Self::Pen,
            RoutinePropKind::GroceryBag => Self::GroceryBag,
            RoutinePropKind::Microphone => Self::Microphone,
            RoutinePropKind::Dumbbell => Self::Dumbbell,
            RoutinePropKind::LeftDumbbell => Self::LeftDumbbell,
            RoutinePropKind::Headphones => Self::Headphones,
            RoutinePropKind::ShowerMist => Self::ShowerMist,
        }
    }

    /// Returns `true` when this prop mounts on `R_Hand` (`false` mounts on `L_Hand` or head/spine).
    #[inline]
    pub const fn is_right_hand(self) -> bool {
        !matches!(
            self,
            Self::OpenBook
                | Self::WoodenTastingSpoon
                | Self::LuthierViolin
                | Self::MedicalClipboard
                | Self::FlowerBouquet
                | Self::CoffeeMugLeft
                | Self::BreakfastPlate
                | Self::Clipboard
                | Self::GroceryBag
                | Self::LeftDumbbell
                | Self::PrepHam
                | Self::PrepBacon
                | Self::PrepGrilledToast
                | Self::PrepOrangeJuice
                | Self::PrepSimpleSalad
                | Self::PrepFriedMushrooms
                | Self::PrepSandwich
                | Self::PlateHam
                | Self::PlateBacon
                | Self::PlateGrilledToast
                | Self::PlateOrangeJuice
                | Self::PlateSimpleSalad
                | Self::PlateFriedMushrooms
                | Self::PlateSandwich
                | Self::Headphones
                | Self::ShowerMist
        )
    }

    /// Exhaustive zero-VRAM mapping from any of the `87` [`ItemKind`]s + outdoor rain flag onto
    /// the canonical physical hand prop (`#660` Track B).
    pub const fn from_item_and_weather(item: ItemKind, rain_outdoors: bool) -> Option<Self> {
        match item {
            // 1. Hot culinary & cookware
            ItemKind::BrewedCoffee | ItemKind::StonewareMug | ItemKind::GlazedBowl => {
                Some(Self::EspressoCup)
            }
            ItemKind::CastIronPan | ItemKind::MokaPot | ItemKind::CeramicPlate => {
                Some(Self::CastIronSkillet)
            }
            ItemKind::PreparedBreakfast | ItemKind::CoffeeGrounds => Some(Self::EspressoCup),
            // 2. Cold drinks & bottles
            ItemKind::Tea
            | ItemKind::WaterMeasure
            | ItemKind::EarthenwareJug
            | ItemKind::OrangeJuice
            | ItemKind::Milk
            | ItemKind::CraftSoda
            | ItemKind::Shampoo
            | ItemKind::Detergent => Some(Self::BeverageBottle),
            // 3. Fresh bakery / groceries / pantry -> WovenMarketTote
            ItemKind::Bread
            | ItemKind::Apple
            | ItemKind::Beans
            | ItemKind::FruitMash
            | ItemKind::Preserves
            | ItemKind::Popcorn
            | ItemKind::Ham
            | ItemKind::Bacon
            | ItemKind::Egg
            | ItemKind::Orange
            | ItemKind::SaladGreens
            | ItemKind::Mushrooms
            | ItemKind::ConvenienceSandwich
            | ItemKind::Meat
            | ItemKind::FishFillet
            | ItemKind::PastaPack
            | ItemKind::PastryBox
            | ItemKind::OliveOil
            | ItemKind::Soap
            | ItemKind::Toothbrush
            | ItemKind::BlankPaper
            | ItemKind::Cloth
            | ItemKind::Spool
            | ItemKind::Fiber
            | ItemKind::WinterCoat
            | ItemKind::RainBoots
            | ItemKind::BedLinens => Some(Self::WovenMarketTote),
            // 4. Umbrella canopy (auto-raised outdoors in rain, carried cleanly otherwise)
            ItemKind::Umbrella => {
                let _ = rain_outdoors;
                Some(Self::UmbrellaCanopy)
            }
            // 5. Clinic & OTC medicine
            ItemKind::Bandage | ItemKind::Antiseptic | ItemKind::ColdMedicine => {
                Some(Self::MedicinePackBottle)
            }
            // 6. Books, paper & print media
            ItemKind::Notebook
            | ItemKind::Pencil
            | ItemKind::ReferenceBook
            | ItemKind::LocalNewspaper
            | ItemKind::DailyNewspaper
            | ItemKind::PictureBook
            | ItemKind::Magazine
            | ItemKind::Paperback
            | ItemKind::PhotoBook
            | ItemKind::ReadingGuide => Some(Self::OpenBook),
            ItemKind::DepositSlip | ItemKind::AdmissionTicket => Some(Self::Briefcase),
            // 7. Hardware & tools
            ItemKind::Wrench | ItemKind::Nails => Some(Self::UtilityWrench),
            ItemKind::Timber
            | ItemKind::RoughBoard
            | ItemKind::Board
            | ItemKind::Clay
            | ItemKind::UnfiredMug
            | ItemKind::SteelStock
            | ItemKind::SteelBlank
            | ItemKind::TurnedSleeve
            | ItemKind::BearingSleeve
            | ItemKind::CornGrain
            | ItemKind::SoybeanMeal
            | ItemKind::PelletedFeed
            | ItemKind::CrudeSoyOil
            | ItemKind::Manure => Some(Self::SupplyCrate),
            // 8. Electrical / lighting / media devices
            ItemKind::LightBulb | ItemKind::BatteryPack | ItemKind::Igniter => {
                Some(Self::BrassLantern)
            }
            ItemKind::GamingHandheld
            | ItemKind::PortableCdPlayer
            | ItemKind::MusicDisc
            | ItemKind::VideoCassette
            | ItemKind::FilmCan => Some(Self::Briefcase),
            // 9. Cut flowers & bouquet
            ItemKind::CutFlowers => Some(Self::FlowerBouquet),
            // 10. Leisure / sport / curios
            ItemKind::Basketball | ItemKind::SnowGlobe | ItemKind::CoinRoll => {
                Some(Self::Briefcase)
            }
        }
    }
}

// ============================================================================
// Per-SKU Gesture Overlay & Event Trigger Queue (`sku_interaction_fx.rs` Bridge)
// ============================================================================

/// Expressive per-SKU upper-body gesture overlays shared identically by Protagonist & NPCs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum SkuGestureKind {
    #[default]
    None,
    SipTilt,
    EatBite,
    HoldUmbrella,
    ApplyMedicine,
    InstallBulb,
    HoldBouquet,
    PageFlip,
    WashScrub,
    WorkTool,
    CheckoutHandoff,
}

/// Active transient gesture overlay component on any rigged actor (`Protagonist` or `NPC`).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct SkuGestureOverlay {
    pub kind: SkuGestureKind,
    pub prop: Option<UnifiedPropKind>,
    pub elapsed_s: f32,
    pub duration_s: f32,
    pub tint_rgb: [f32; 3],
    pub active: bool,
}

impl SkuGestureOverlay {
    /// Start or refresh a per-SKU gesture overlay with bounded duration (`0.35..=8.0 s`).
    pub fn trigger(
        &mut self,
        kind: SkuGestureKind,
        prop: Option<UnifiedPropKind>,
        duration_s: f32,
        tint_rgb: [f32; 3],
    ) {
        if kind == SkuGestureKind::None {
            self.active = false;
            self.kind = SkuGestureKind::None;
            self.prop = None;
            self.elapsed_s = 0.0;
            self.duration_s = 0.0;
            return;
        }
        self.kind = kind;
        self.prop = prop;
        self.elapsed_s = 0.0;
        self.duration_s = if duration_s.is_finite() {
            duration_s.clamp(0.35, 8.0)
        } else {
            1.4
        };
        self.tint_rgb = tint_rgb;
        self.active = true;
    }

    /// Smooth attack/sustain/release envelope `[0.0, 1.0]` (`0.22 s` attack & release).
    #[inline]
    pub fn weight(&self) -> f32 {
        if !self.active || self.kind == SkuGestureKind::None || self.duration_s <= 0.0 {
            return 0.0;
        }
        let fade = 0.22_f32.min(self.duration_s * 0.35);
        let attack = smoothstep01(0.0, fade, self.elapsed_s);
        let release = smoothstep01(0.0, fade, self.duration_s - self.elapsed_s);
        (attack * release).clamp(0.0, 1.0)
    }

    /// Advance elapsed timer dt-invariantly and clear cleanly once expired.
    pub fn step(&mut self, dt: f32) {
        if !self.active {
            return;
        }
        let safe_dt = if dt.is_finite() && dt > 0.0 {
            dt.clamp(0.0, 0.25)
        } else {
            0.0
        };
        self.elapsed_s += safe_dt;
        if self.elapsed_s >= self.duration_s {
            self.active = false;
            self.kind = SkuGestureKind::None;
            self.prop = None;
            self.elapsed_s = 0.0;
            self.duration_s = 0.0;
        }
    }
}

/// One queued per-SKU gesture, prop, and optional two-actor handoff trigger pushed from
/// `sku_interaction_fx.rs`, `crowd.rs`, or `lib.rs` onto any `ActorSimLink(AgentId)`.
#[derive(Clone, Copy, Debug)]
pub struct SkuActorTrigger {
    pub actor: AgentId,
    pub target_actor: Option<AgentId>,
    pub gesture: SkuGestureKind,
    pub prop: Option<UnifiedPropKind>,
    pub duration_s: f32,
    pub tint_rgb: [f32; 3],
    pub trigger_handoff: bool,
}

/// Resource queue initialized by `CharacterCastPlugin` and drained each frame in
/// `PostUpdate::CharacterCastPostSet` to dispatch SKU gestures, lazy hand props, and two-actor
/// checkout/offer handoffs identically across Protagonist and NPCs.
#[derive(Resource, Default, Debug)]
pub struct SkuGestureOverlayQueue {
    pub pending: Vec<SkuActorTrigger>,
}

impl SkuGestureOverlayQueue {
    /// Push a [`SkuActorTrigger`] (ring-bounded at [`MAX_PENDING_SKU_TRIGGERS`] = `128`).
    pub fn push(&mut self, trigger: SkuActorTrigger) {
        if self.pending.len() >= MAX_PENDING_SKU_TRIGGERS {
            self.pending.remove(0);
        }
        self.pending.push(trigger);
    }

    /// Convenience helper called by `sku_interaction_fx.rs` when draining `Sandbox::drain_interaction_fx()`.
    #[allow(clippy::too_many_arguments)]
    pub fn push_sku_interaction(
        &mut self,
        actor: AgentId,
        target_actor: Option<AgentId>,
        gesture: SkuGestureKind,
        prop: Option<UnifiedPropKind>,
        duration_s: f32,
        tint_rgb: [f32; 3],
        trigger_handoff: bool,
    ) {
        self.push(SkuActorTrigger {
            actor,
            target_actor,
            gesture,
            prop,
            duration_s,
            tint_rgb,
            trigger_handoff,
        });
    }
}

/// Target pose deltas produced by a live [`SkuGestureOverlay`] (`[left, right]` arm parameters +
/// head pitch + jaw opening for sipping/eating).
#[derive(Clone, Copy, Debug, Default)]
pub struct SkuGesturePoseDelta {
    pub weight: f32,
    pub arm_adduct_l: Option<f32>,
    pub arm_pitch_l: Option<f32>,
    pub elbow_flex_l: Option<f32>,
    pub wrist_roll_l: Option<f32>,
    pub arm_adduct_r: Option<f32>,
    pub arm_pitch_r: Option<f32>,
    pub elbow_flex_r: Option<f32>,
    pub wrist_roll_r: Option<f32>,
    pub head_pitch_add: f32,
    pub jaw_add: f32,
    pub finger_curl_l: Option<f32>,
    pub finger_curl_r: Option<f32>,
    /// Wind-angled umbrella canopy pitch tilt (`rad`, active during `SkuGestureKind::HoldUmbrella`).
    pub umbrella_pitch_rad: f32,
    /// Wind-angled umbrella canopy roll tilt (`rad`, active during `SkuGestureKind::HoldUmbrella`).
    pub umbrella_roll_rad: f32,
}

/// Evaluate upper-body gesture targets for a live [`SkuGestureOverlay`].
pub fn evaluate_sku_gesture_overlay(overlay: &SkuGestureOverlay) -> SkuGesturePoseDelta {
    evaluate_sku_gesture_overlay_with_wind(overlay, [0.0, 0.0], 0.0)
}

/// Evaluate upper-body gesture targets for a live [`SkuGestureOverlay`] with wind-angled umbrella
/// canopy tilt (`compute_locomotion_dynamics_overlay`) leaning cleanly into oncoming wind & rain.
pub fn evaluate_sku_gesture_overlay_with_wind(
    overlay: &SkuGestureOverlay,
    wind_local_xz: [f32; 2],
    speed_mps: f32,
) -> SkuGesturePoseDelta {
    let w = overlay.weight();
    if w <= 0.005 {
        return SkuGesturePoseDelta::default();
    }
    let t = overlay.elapsed_s;
    match overlay.kind {
        SkuGestureKind::None => SkuGesturePoseDelta::default(),
        SkuGestureKind::SipTilt => {
            let sip_pulse = (t * 2.4).sin().max(0.0);
            SkuGesturePoseDelta {
                weight: w,
                arm_adduct_r: Some(0.46),
                arm_pitch_r: Some(0.92 + 0.14 * sip_pulse),
                elbow_flex_r: Some(1.62 + 0.16 * sip_pulse),
                wrist_roll_r: Some(0.42 * sip_pulse),
                head_pitch_add: -0.14 * sip_pulse * w,
                jaw_add: 0.12 * sip_pulse * w,
                finger_curl_r: Some(0.78),
                ..Default::default()
            }
        }
        SkuGestureKind::EatBite => {
            let chew = (t * 4.8).sin() * 0.5 + 0.5;
            SkuGesturePoseDelta {
                weight: w,
                arm_adduct_r: Some(0.48),
                arm_pitch_r: Some(0.84 + 0.12 * chew),
                elbow_flex_r: Some(1.56),
                wrist_roll_r: Some(0.24),
                head_pitch_add: 0.08 * w,
                jaw_add: 0.22 * chew * w,
                finger_curl_r: Some(0.74),
                ..Default::default()
            }
        }
        SkuGestureKind::HoldUmbrella => {
            let dyn_ov =
                compute_locomotion_dynamics_overlay(0.0, speed_mps, -1.0, wind_local_xz, true);
            let umb_pitch = dyn_ov.umbrella_pitch_rad * w;
            let umb_roll = dyn_ov.umbrella_roll_rad * w;
            SkuGesturePoseDelta {
                weight: w,
                arm_adduct_r: Some((0.52 - umb_roll * 0.18).clamp(0.36, 0.68)),
                arm_pitch_r: Some((0.78 + umb_pitch * 0.45).clamp(0.55, 1.05)),
                elbow_flex_r: Some((1.32 - umb_pitch * 0.15).clamp(1.05, 1.48)),
                wrist_roll_r: Some((0.06 + umb_roll * 0.65).clamp(-0.42, 0.48)),
                finger_curl_r: Some(0.84),
                umbrella_pitch_rad: umb_pitch,
                umbrella_roll_rad: umb_roll,
                ..Default::default()
            }
        }
        SkuGestureKind::ApplyMedicine => {
            let rub = (t * 3.8).sin();
            SkuGesturePoseDelta {
                weight: w,
                arm_adduct_l: Some(0.44),
                arm_pitch_l: Some(0.58),
                elbow_flex_l: Some(1.18),
                arm_adduct_r: Some(0.44),
                arm_pitch_r: Some(0.76 + 0.10 * rub),
                elbow_flex_r: Some(1.42 + 0.12 * rub),
                wrist_roll_r: Some(0.28 * rub),
                head_pitch_add: 0.16 * w,
                finger_curl_r: Some(0.74),
                ..Default::default()
            }
        }
        SkuGestureKind::InstallBulb => {
            let twist = (t * 5.2).sin();
            SkuGesturePoseDelta {
                weight: w,
                arm_adduct_r: Some(-0.42),
                arm_pitch_r: Some(1.42),
                elbow_flex_r: Some(0.44),
                wrist_roll_r: Some(0.55 * twist),
                head_pitch_add: -0.32 * w,
                finger_curl_r: Some(0.76),
                ..Default::default()
            }
        }
        SkuGestureKind::HoldBouquet => SkuGesturePoseDelta {
            weight: w,
            arm_adduct_l: Some(0.54),
            arm_pitch_l: Some(0.54),
            elbow_flex_l: Some(1.24),
            wrist_roll_l: Some(-0.26),
            finger_curl_l: Some(0.76),
            ..Default::default()
        },
        SkuGestureKind::PageFlip => {
            let flip = ((t * 1.4).sin() - 0.35).max(0.0) / 0.65;
            SkuGesturePoseDelta {
                weight: w,
                arm_adduct_l: Some(0.52),
                arm_pitch_l: Some(0.56),
                elbow_flex_l: Some(1.22),
                arm_adduct_r: Some(0.48 - 0.12 * flip),
                arm_pitch_r: Some(0.60 + 0.18 * flip),
                elbow_flex_r: Some(1.18 - 0.22 * flip),
                wrist_roll_r: Some(-0.35 * flip),
                head_pitch_add: 0.22 * w,
                finger_curl_l: Some(0.62),
                finger_curl_r: Some(0.52),
                ..Default::default()
            }
        }
        SkuGestureKind::WashScrub => {
            let scrub = (t * 6.8).sin();
            SkuGesturePoseDelta {
                weight: w,
                arm_adduct_l: Some(0.46),
                arm_pitch_l: Some(0.56 + 0.08 * scrub),
                elbow_flex_l: Some(1.16),
                arm_adduct_r: Some(0.46),
                arm_pitch_r: Some(0.56 - 0.08 * scrub),
                elbow_flex_r: Some(1.16),
                head_pitch_add: 0.20 * w,
                ..Default::default()
            }
        }
        SkuGestureKind::WorkTool => {
            let work = (t * 5.8).sin();
            SkuGesturePoseDelta {
                weight: w,
                arm_adduct_r: Some(0.44),
                arm_pitch_r: Some(0.64 + 0.14 * work),
                elbow_flex_r: Some(0.96 + 0.14 * work),
                wrist_roll_r: Some(0.48 * work),
                head_pitch_add: 0.16 * w,
                finger_curl_r: Some(0.84),
                ..Default::default()
            }
        }
        SkuGestureKind::CheckoutHandoff => SkuGesturePoseDelta {
            weight: w,
            arm_adduct_r: Some(0.40),
            arm_pitch_r: Some(0.82),
            elbow_flex_r: Some(0.86),
            wrist_roll_r: Some(0.24),
            finger_curl_r: Some(0.72),
            ..Default::default()
        },
    }
}

/// Build the 8-panel octagonal umbrella canopy dome mesh (`0` extra texture VRAM; reuses
/// `HeldPropAssets` PBR materials with smooth outward normals, UVs, and tangents).
pub fn build_umbrella_canopy_dome_mesh(radius: f32, height: f32) -> Mesh {
    use bevy::{
        asset::RenderAssetUsages,
        mesh::{Indices, PrimitiveTopology},
    };
    const PANELS: usize = 8;
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(1 + PANELS * 2);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(1 + PANELS * 2);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(1 + PANELS * 2);
    let mut indices: Vec<u32> = Vec::with_capacity(PANELS * 9);

    // Apex vertex
    positions.push([0.0, height, 0.0]);
    normals.push([0.0, 1.0, 0.0]);
    uvs.push([0.5, 0.5]);

    // Mid-rib ring (rounded dome shoulder) + scalloped rim ring
    let mid_r = radius * 0.58;
    let mid_y = height * 0.68;
    for ring_idx in 0..2 {
        let (r, y, uv_r) = if ring_idx == 0 {
            (mid_r, mid_y, 0.28_f32)
        } else {
            (radius, 0.0_f32, 0.48_f32)
        };
        for p in 0..PANELS {
            let a = (p as f32 / PANELS as f32) * TAU;
            let (sa, ca) = a.sin_cos();
            let px = ca * r;
            let pz = sa * r;
            let ny = if ring_idx == 0 { 0.82 } else { 0.45 };
            let n = Vec3::new(ca, ny, sa).normalize();
            positions.push([px, y, pz]);
            normals.push(n.to_array());
            uvs.push([0.5 + ca * uv_r, 0.5 + sa * uv_r]);
        }
    }

    for p in 0..PANELS {
        let p_next = (p + 1) % PANELS;
        let m0 = (1 + p) as u32;
        let m1 = (1 + p_next) as u32;
        let r0 = (1 + PANELS + p) as u32;
        let r1 = (1 + PANELS + p_next) as u32;
        // Upper cap triangle
        indices.extend_from_slice(&[0, m1, m0]);
        // Lower skirt quad
        indices.extend_from_slice(&[m0, m1, r1, m0, r1, r0]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    crate::character_cast::ensure_character_tangents(&mut mesh);
    mesh
}

/// Keep canonical player height reference accessible for tests & telemetry.
#[inline]
pub const fn canonical_cc0_standing_height_m() -> f32 {
    CC0_PLAYER_HEIGHT_M
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_of_gait_preserves_support_but_allows_the_hands_to_follow() {
        let mut blend = ActorPostureInertializer::default();
        let mut rest = [Quat::IDENTITY; POSTURE_INERTIAL_BONE_COUNT];
        let pose_id = |p| posture_state_id(p, SkuGestureKind::None, false);
        blend.evaluate_and_blend(pose_id(ActorPosture::IdleRelaxed), 0.016, Vec3::ZERO, &rest);
        for (posture, angle) in [
            (ActorPosture::WalkNatural, 0.5),
            (ActorPosture::StrutBrisk, 0.9),
            (ActorPosture::IdleRelaxed, -0.12),
        ] {
            let root = Vec3::Y * 0.06 * angle;
            rest.fill(Quat::from_rotation_x(angle));
            let (hips, out) = blend.evaluate_and_blend(pose_id(posture), 0.016, root, &rest);
            assert!(hips.distance(root) < 1e-6);
            for (i, role) in INERTIAL_JOINTS.into_iter().enumerate() {
                assert_eq!(posture_inertial_slot(role), Some(i));
                let error = out[i].angle_between(rest[i]);
                if matches!(i, 0 | 8..=15) {
                    assert!(error < 0.002);
                }
                if matches!(role, Cc0BoneRole::LHand | Cc0BoneRole::RHand) {
                    assert!(error > 0.02);
                }
            }
        }
    }

    #[test]
    fn a_contact_supersedes_the_free_blend_and_seeds_the_departure() {
        let mut blend = ActorPostureInertializer::default();
        let rest = [Quat::IDENTITY; POSTURE_INERTIAL_BONE_COUNT];
        let pose_id = |p| posture_state_id(p, SkuGestureKind::None, false);
        let walk = pose_id(ActorPosture::WalkNatural);
        let reach = pose_id(ActorPosture::ShopBrowse);
        blend.evaluate_and_blend(walk, 0.016, Vec3::ZERO, &rest);
        let bones = [Quat::from_rotation_x(0.42); POSTURE_INERTIAL_BONE_COUNT];
        let at = Vec3::Z * -0.06;
        let (hips, _) = blend.evaluate_and_blend(reach, 0.016, at, &bones);
        assert!(blend.inner.is_active() && hips.distance(at) > 0.01);
        assert_eq!(blend.follow_contact(reach, at, &bones), (at, bones));
        let final_bones = [Quat::from_rotation_z(0.65); POSTURE_INERTIAL_BONE_COUNT];
        let released = at * 0.8;
        assert_eq!(
            blend.follow_contact(reach, released, &final_bones),
            (released, final_bones)
        );
        assert!(!blend.inner.is_active());
        let (exit, turn) = blend.evaluate_and_blend(walk, 0.016, Vec3::ZERO, &rest);
        assert!(blend.inner.is_active());
        assert!(exit.distance(released) < 0.003);
        assert!(turn[18].angle_between(final_bones[18]) < 0.04);
    }

    #[test]
    fn m1_unified_locomotion_sweeps_planted_foot_backward_and_swings_lifted_foot_forward() {
        let mut loco = ActorLocomotionState::new(7, 1.0);
        loco.gait_blend = 1.0;
        loco.speed_mps = 1.35;
        loco.stride_len_m = ActorLocomotionState::stride_length_for_speed(1.35, 1.0, 1.0, false);

        // Stance mid-stroke (`phase = 0.20 -> 0.25`): left foot MUST be planted (`lift == 0`)
        // and moving strictly BACKWARD (`fwd` decreasing!).
        loco.stride_phase = 0.20;
        let p0 = evaluate_unified_locomotion(&loco, 0.0, 1.0, 0.0713, true);
        loco.stride_phase = 0.25;
        let p1 = evaluate_unified_locomotion(&loco, 0.05, 1.0, 0.0713, true);
        assert_eq!(p0.foot_lift[0], 0.0, "stance foot must stay planted");
        assert_eq!(p1.foot_lift[0], 0.0, "stance foot must stay planted");
        assert!(
            p1.foot_fwd[0] < p0.foot_fwd[0] - 0.04,
            "M1: planted stance foot must sweep BACKWARD ({} -> {})",
            p0.foot_fwd[0],
            p1.foot_fwd[0]
        );
        assert!(
            p1.hip_pitch[0] < p0.hip_pitch[0],
            "M1 LOD1: planted thigh must sweep backward"
        );

        // Swing mid-stroke (`phase = 0.70 -> 0.75`): left foot MUST be lifted (`lift > 0.04 m`)
        // and advancing strictly FORWARD (`fwd` increasing!) with elevated swing knee flex.
        loco.stride_phase = 0.70;
        let s0 = evaluate_unified_locomotion(&loco, 0.50, 1.0, 0.0713, true);
        loco.stride_phase = 0.75;
        let s1 = evaluate_unified_locomotion(&loco, 0.55, 1.0, 0.0713, true);
        assert!(
            s0.foot_lift[0] > 0.04 && s1.foot_lift[0] > 0.04,
            "M1: swing foot must lift clear of ground ({}, {})",
            s0.foot_lift[0],
            s1.foot_lift[0]
        );
        assert!(
            s1.foot_fwd[0] > s0.foot_fwd[0] + 0.05,
            "M1: lifted swing foot must advance FORWARD ({} -> {})",
            s0.foot_fwd[0],
            s1.foot_fwd[0]
        );
        assert!(
            s0.knee_flex[0] > p0.knee_flex[0] + 0.40,
            "M1 LOD1: swing knee ({}) must flex far deeper than stance knee ({})",
            s0.knee_flex[0],
            p0.knee_flex[0]
        );
    }

    #[test]
    fn m2_integrated_stride_phase_has_zero_backward_spin_on_decel_and_jitter() {
        let mut loco = ActorLocomotionState::new(42, 1.0);
        // Walk steadily at 1.4 m/s for 60 s (previously t = 60 s caused -193 rad backward spin!).
        for _ in 0..3600 {
            loco.advance(1.4, 0.0, 1.0 / 60.0, 1.0, 1.0, false);
        }
        // Now decelerate sharply from 1.4 -> 0.0 with speed jitter across 30/60/144 Hz!
        for hz in [30_u32, 60, 144] {
            let mut test_loco = loco;
            let dt = 1.0 / hz as f32;
            let mut prev_phase = test_loco.stride_phase;
            for step in 0..hz {
                let frac = step as f32 / hz as f32;
                let jitter = ((step as f32 * 1.7).sin()) * 0.06;
                let target_v = (1.4 * (1.0 - frac) + jitter).max(0.0);
                test_loco.advance(target_v, 0.0, dt, 1.0, 1.0, false);
                let delta = (test_loco.stride_phase - prev_phase).rem_euclid(1.0);
                // Forward wrap is in [0.0, 0.35]; any backward spin would wrap near (0.5..1.0)!
                assert!(
                    delta <= 0.35,
                    "M2: backward phase jump detected at {hz}Hz step {step}: prev={prev_phase} next={} delta={delta}",
                    test_loco.stride_phase
                );
                prev_phase = test_loco.stride_phase;
            }
        }
    }

    #[test]
    fn m3_exact_stride_lock_and_natural_walk_run_cadence() {
        // Walk (~1.8–2.1 steps/s) and jog/run (~2.9–3.2 steps/s)
        let walk_cad = ActorLocomotionState::natural_cadence_steps_per_sec(1.30, 1.0, 1.0, false);
        let run_cad = ActorLocomotionState::natural_cadence_steps_per_sec(3.05, 1.0, 1.0, false);
        assert!(
            (1.8..=2.15).contains(&walk_cad),
            "walk cadence {walk_cad:.2} steps/s outside 1.8–2.15"
        );
        assert!(
            (2.85..=3.25).contains(&run_cad),
            "run cadence {run_cad:.2} steps/s outside 2.85–3.25"
        );
        // Even at high speed cruise, cadence caps smoothly (never 18.5 steps/s!).
        let cruise_cad =
            ActorLocomotionState::natural_cadence_steps_per_sec(11.11, 1.0, 1.0, false);
        assert!(
            cruise_cad <= 3.30,
            "fast cruise must cap athletic cadence, got {cruise_cad:.2}"
        );

        // Verify exact 0 mm/s stance ground lock (`2 * amp = stride_len / 2`, `dfwd/dph = -stride_len`).
        let mut loco = ActorLocomotionState::new(9, 1.0);
        loco.gait_blend = 1.0;
        loco.speed_mps = 1.35;
        loco.stride_len_m = ActorLocomotionState::stride_length_for_speed(1.35, 1.0, 1.0, false);
        loco.stride_phase = 0.0;
        let a = evaluate_unified_locomotion(&loco, 0.0, 1.0, 0.0713, true);
        loco.stride_phase = 0.49;
        let b = evaluate_unified_locomotion(&loco, 0.0, 1.0, 0.0713, true);
        let travel = a.foot_fwd[0] - b.foot_fwd[0];
        let expected = 0.49 * loco.stride_len_m;
        assert!(
            (travel - expected).abs() < 1e-4,
            "M3: stance sweep {travel:.4} must equal 0.49*stride {expected:.4} (0% slip)"
        );

        // Short shoes on stairs used to drive three different lengths
        // for the clock, terrain contact and visible stride.
        for (speed, scale, shoes, stairs) in [
            (0.48, 0.72, 0.75, true),
            (0.44, 0.8, 0.80, false),
            (3.2, 1.18, 1.15, false),
        ] {
            let mut step = ActorLocomotionState::new(29, scale);
            step.speed_mps = speed;
            step.gait_blend = 1.;
            step.stride_phase = 0.1;
            step.sprint_01 = ((speed - 1.85) / 1.55).clamp(0., 1.);
            step.stride_len_m =
                ActorLocomotionState::stride_length_for_speed(speed, scale, shoes, stairs);
            let before = step.foot_stations(true, scale)[0].z;
            let dt = 1. / 60.;
            step.advance(speed, 0., dt, scale, shoes, stairs);
            let travel = before - step.foot_stations(true, scale)[0].z;
            assert!(
                (travel - speed * dt).abs() < 1e-5,
                "{travel}m at {speed} m/s"
            );
        }
    }

    #[test]
    fn m4_m5_m6_conjugate_hips_ankle_compensation_smooth_vault_and_seated_ik() {
        // M5: `-25.8°` Hips rest quat conjugated yaw produces ZERO roll wobble!
        let hips_rest = Quat::from_xyzw(-0.2232, 0.0, 0.0, 0.9748).normalize();
        let pure_yaw = Quat::from_rotation_y(0.12);
        let applied = apply_char_space_bone_delta(hips_rest, hips_rest, pure_yaw);
        let char_rot = (applied * hips_rest.inverse()).normalize();
        let up_after = char_rot * Vec3::Y;
        assert!(
            up_after.distance(Vec3::Y) < 1e-4,
            "M5: conjugated Hips yaw must have 0.0 roll wobble, up={up_after:?}"
        );

        // M5: Ankle pitch subtracts shin tilt (`0°` plunge on push-off & flat stance!).
        let foot_delta_pushoff = compute_foot_char_pitch_delta(-0.25, 0.15, -18.0_f32.to_radians());
        let shin_tilt = 0.15 - (-0.25);
        let total_foot_x = shin_tilt + foot_delta_pushoff;
        assert!(
            (total_foot_x - 18.0_f32.to_radians()).abs() < 1e-4,
            "M5: world foot pitch must be exact -18° heel-lift (not -58° plunge!), got {}°",
            total_foot_x.to_degrees()
        );

        // M5: Seated contact IK keeps ankle grounded at exact `floor_y + ankle_z` (0 mm toe clip!).
        let seat_y = 0.46;
        let hips_y = seat_y + 0.095;
        let ankle_z = 0.0713;
        let (hp, kf, wd) = solve_seated_floor_contact_leg_ik(
            hips_y,
            0.0,
            ankle_z,
            CC0_REST_THIGH_LEN,
            CC0_REST_SHIN_LEN,
            0.34,
        );
        let knee = Vec3::new(0.0, hips_y, 0.0)
            + Quat::from_rotation_x(-hp) * Vec3::new(0.0, -CC0_REST_THIGH_LEN, 0.0);
        let ankle = knee + Quat::from_rotation_x(kf - hp) * Vec3::new(0.0, -CC0_REST_SHIN_LEN, 0.0);
        assert!(
            (ankle.y - ankle_z).abs() < 0.002,
            "M5 seated IK ankle.y={} must equal floor+ankle_z={ankle_z}",
            ankle.y
        );
        assert!(wd.abs() < 1e-5);

        // M6: Smooth `-cos(2*tau)` pelvis vault (lowest at 0.0/0.5 double-support, highest at 0.25/0.75 mid-stance)
        // + correct-sign counter-twist (`pelvis_yaw < 0` at phase=0, `thorax_yaw > 0`).
        let mut loco = ActorLocomotionState::new(3, 1.0);
        loco.gait_blend = 1.0;
        loco.speed_mps = 1.35;
        loco.stride_phase = 0.0;
        let ds = evaluate_unified_locomotion(&loco, 0.0, 1.0, 0.0713, true);
        loco.stride_phase = 0.25;
        let ms = evaluate_unified_locomotion(&loco, 0.0, 1.0, 0.0713, true);
        assert!(
            ds.pelvis_vault_y < -0.015 && ms.pelvis_vault_y > 0.015,
            "M6: pelvis vault must drop at double-support ({}) and vault at mid-stance ({})",
            ds.pelvis_vault_y,
            ms.pelvis_vault_y
        );
        assert!(
            ds.pelvis_yaw < -0.04 && ds.thorax_yaw > 0.05,
            "M6: leading L hip must twist forward (pelvis_yaw<0) with opposing thorax_yaw>0"
        );

        // Check the unloaded knee under either weight shift.
        loco.gait_blend = 0.0;
        loco.speed_mps = 0.0;
        for side in [-1., 0., 1.] {
            loco.idle_weight_side = side;
            let idle = evaluate_unified_locomotion(&loco, 0., 1., 0.0713, false);
            assert!(
                idle.knee_flex.iter().all(|k| k.to_degrees().abs() < 12.),
                "{} {:?}",
                side,
                idle.knee_flex
            );
        }
    }

    #[test]
    fn unified_prop_bitmask_covers_all_47_props_with_distinct_u64_bits_and_umbrella_mesh() {
        let mut union_mask = 0u64;
        for kind in UnifiedPropKind::ALL {
            let b = kind.bit();
            assert_ne!(b, 0);
            assert_eq!(union_mask & b, 0, "duplicate bit for {kind:?}");
            union_mask |= b;
        }
        assert_eq!(union_mask.count_ones() as usize, UnifiedPropKind::COUNT);
        assert_eq!(
            UnifiedPropKind::from_item_and_weather(ItemKind::Umbrella, true),
            Some(UnifiedPropKind::UmbrellaCanopy)
        );
        assert_eq!(
            UnifiedPropKind::from_item_and_weather(ItemKind::CutFlowers, false),
            Some(UnifiedPropKind::FlowerBouquet)
        );
        assert_eq!(
            UnifiedPropKind::from_item_and_weather(ItemKind::ColdMedicine, false),
            Some(UnifiedPropKind::MedicinePackBottle)
        );
        assert_eq!(
            UnifiedPropKind::from_item_and_weather(ItemKind::CraftSoda, false),
            Some(UnifiedPropKind::BeverageBottle)
        );

        let dome = build_umbrella_canopy_dome_mesh(0.48, 0.16);
        assert!(dome.attribute(Mesh::ATTRIBUTE_POSITION).is_some());
        assert!(dome.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
        assert_eq!(dome.count_vertices(), 17);
    }

    #[test]
    fn contact_triggers_follow_the_rendered_foot_through_walk_run_transitions() {
        let mut gait = ActorLocomotionState::new(57, 1.);
        gait.stride_phase = 0.;
        gait.gait_blend = 1.;
        let mut toes = [0; 2];
        for (speed, dt) in [(1.35, 1. / 30.), (3.4, 1. / 60.), (1.6, 1. / 45.)] {
            for _ in 0..120 {
                let before = gait.foot_stations(true, 1.);
                let previous = gait.phase_pair();
                let release = stride::support_fraction(gait.sprint_01);
                gait.advance(speed, 0., dt, 1., 1., false);
                let after = gait.foot_stations(true, 1.);
                let current = gait.phase_pair();
                for (i, trigger) in gait.footfall_contact_triggers().iter().enumerate() {
                    let takeoff = before[i].y == 0. && after[i].y > 0.;
                    assert_eq!(
                        trigger.toe_off, takeoff,
                        "{speed} m/s leg {i} {previous:?} -> {current:?}"
                    );
                    assert_eq!(trigger.heel_strike, current[i] < previous[i]);
                    if takeoff {
                        toes[i] += 1;
                        let t = trigger.subframe_t;
                        let ph = previous[i] + t * (current[i] - previous[i]);
                        let edge =
                            release + t * (stride::support_fraction(gait.sprint_01) - release);
                        assert!((ph - edge).abs() < 1e-5);
                    }
                }
            }
        }
        assert!(toes.into_iter().all(|n| n >= 8));
    }

    #[test]
    fn p26_live_wired_terrain_foot_plant_contact_triggers_and_road_crown_roll() {
        let mut loco = ActorLocomotionState::new(11, 1.0);
        loco.set_terrain_surfaces([
            TerrainSurfaceProfile::RoadParabolicCrown {
                half_width_m: 3.5,
                crown_grade_pct: 2.0,
                lateral_offset_m: 1.75,
            },
            TerrainSurfaceProfile::RoadParabolicCrown {
                half_width_m: 3.5,
                crown_grade_pct: 2.0,
                lateral_offset_m: 1.75,
            },
        ]);
        let mut left_hs = 0_u32;
        let mut right_hs = 0_u32;
        let mut max_slip = 0.0_f32;
        let mut max_roll = 0.0_f32;
        for _ in 0..240 {
            loco.advance(1.35, 0.0, 1.0 / 60.0, 1.0, 1.0, false);
            let trigs = loco.footfall_contact_triggers();
            if trigs[0].heel_strike {
                left_hs += 1;
            }
            if trigs[1].heel_strike {
                right_hs += 1;
            }
            for (i, trigger) in trigs.iter().enumerate() {
                assert!(trigger.sole_clearance_mm >= 0.45);
                assert_eq!(loco.last_foot_plant[i].ankle_sink_mm, 0.0);
                assert_eq!(loco.last_foot_plant[i].knee_hyperextension_deg, 0.0);
                max_slip = max_slip.max(trigger.stance_slip_pct);
                max_roll = max_roll.max(loco.foot_ground_roll[i].abs());
            }
        }
        assert!(
            left_hs >= 3 && right_hs >= 3,
            "expected alternating sub-frame heel-strikes, got L={left_hs} R={right_hs}"
        );
        assert!(max_slip < 2.0, "live stance slip {max_slip}% >= 2%");
        assert!(max_roll > 0.008, "road crown roll {max_roll} rad too small");

        // 15 cm curb + 17.5 cm stair riser live step-up keeps 0 mm ankle sink & 0 deg hyperextension.
        loco.set_terrain_surfaces([
            TerrainSurfaceProfile::CurbStep {
                curb_height_m: 0.15,
                step_progress_01: 1.0,
            },
            TerrainSurfaceProfile::StairRiser {
                riser_height_m: 0.175,
                tread_depth_m: 0.29,
                step_index_delta: 1,
            },
        ]);
        loco.advance(0.95, 0.0, 1.0 / 60.0, 1.0, 1.0, true);
        assert!((loco.foot_ground_dy[0] - 0.15).abs() < 1e-4);
        assert!((loco.foot_ground_dy[1] - 0.175).abs() < 1e-4);
        assert_eq!(loco.last_foot_plant[0].ankle_sink_mm, 0.0);
        assert_eq!(loco.last_foot_plant[1].ankle_sink_mm, 0.0);
        assert_eq!(loco.last_foot_plant[0].knee_hyperextension_deg, 0.0);
        assert_eq!(loco.last_foot_plant[1].knee_hyperextension_deg, 0.0);
    }

    #[test]
    fn p26_live_wired_narrow_passage_shoulder_turn_in_umbrella_wind_curb_scan_and_chair_pullback() {
        // 1. Narrow passage shoulder turn-in layered cleanly into thorax_yaw (`14..=22 deg`).
        let mut loco = ActorLocomotionState::new(29, 1.0);
        loco.gait_blend = 1.0;
        loco.speed_mps = 1.25;
        loco.stride_phase = 0.25; // cos(tau) = 0 -> zero baseline walk twist!
        let open_pose = evaluate_unified_locomotion(&loco, 0.0, 1.0, 0.0713, true);
        assert_eq!(open_pose.narrow_passage_shoulder_yaw, 0.0);

        loco.set_narrow_passage_context(1.15, 0.50, 1.0, 1.0);
        let narrow_pose = evaluate_unified_locomotion(&loco, 0.0, 1.0, 0.0713, true);
        let turn_deg = narrow_pose.narrow_passage_shoulder_yaw.to_degrees();
        assert!((14.0..=22.0).contains(&turn_deg), "got {turn_deg:.2} deg");
        assert!(
            (narrow_pose.thorax_yaw
                - open_pose.thorax_yaw
                - narrow_pose.narrow_passage_shoulder_yaw)
                .abs()
                < 1e-5
        );

        // 2. Wind-angled umbrella tilt in both UnifiedLocomotionPose and SkuGestureOverlay.
        loco.set_weather_umbrella_context([-5.5, -7.0], true);
        let storm_pose = evaluate_unified_locomotion(&loco, 0.0, 1.0, 0.0713, true);
        assert!(storm_pose.umbrella_pitch_rad > 0.16 && storm_pose.umbrella_pitch_rad <= 0.43);
        assert!(storm_pose.umbrella_roll_rad > 0.10 && storm_pose.umbrella_roll_rad <= 0.43);

        let mut overlay = SkuGestureOverlay::default();
        overlay.trigger(
            SkuGestureKind::HoldUmbrella,
            Some(UnifiedPropKind::UmbrellaCanopy),
            2.0,
            [0.2, 0.3, 0.5],
        );
        overlay.step(0.5);
        let gd = evaluate_sku_gesture_overlay_with_wind(&overlay, [-5.5, -7.0], 1.25);
        assert!(gd.umbrella_pitch_rad > 0.16 && gd.umbrella_roll_rad > 0.10);

        // 3. Stop-settle rebound triggers on moving -> halt transition.
        let mut stopper = ActorLocomotionState::new(31, 1.0);
        for _ in 0..30 {
            stopper.advance(1.35, 0.0, 1.0 / 60.0, 1.0, 1.0, false);
        }
        let mut saw_rebound = false;
        for _ in 0..90 {
            stopper.advance(0.0, 0.0, 1.0 / 60.0, 1.0, 1.0, false);
            let p = evaluate_unified_locomotion(&stopper, 0.0, 1.0, 0.0713, false);
            if p.dynamics_overlay.stop_settle_pitch_rad.abs() > 0.01 {
                saw_rebound = true;
            }
        }
        assert!(
            saw_rebound,
            "moving -> halt must trigger damped stop-settle rebound"
        );

        // 4. Crosswalk curb-pause decelerates & drives eye-lead-head look-left-right glances.
        let mut walker = ActorLocomotionState::new(37, 1.0);
        walker.set_crosswalk_curb_context(Some(0.35), true);
        for _ in 0..26 {
            walker.advance(1.35, 0.0, 1.0 / 60.0, 1.0, 1.0, false);
        }
        let curb_pose = evaluate_unified_locomotion(&walker, 0.0, 1.0, 0.0713, true);
        assert!(curb_pose.curb_scan.active && curb_pose.curb_scan.speed_scale < 0.25);
        assert!((38.0..=52.0).contains(&curb_pose.eye_glance_yaw.to_degrees()));
        assert!((24.0..=34.0).contains(&curb_pose.head_glance_yaw.to_degrees()));

        // 5. Smooth seated-to-standing ergonomic chair pullback alignment.
        let seated = evaluate_seated_to_standing_chair_alignment(
            0.0,
            [0.64, 0.0],
            [1.0, 0.0],
            0.46,
            0.0,
            0.0713,
            1.0,
        );
        let mid_rise = evaluate_seated_to_standing_chair_alignment(
            0.5,
            [0.64, 0.0],
            [1.0, 0.0],
            0.46,
            0.0,
            0.0713,
            1.0,
        );
        let standing = evaluate_seated_to_standing_chair_alignment(
            1.0,
            [0.64, 0.0],
            [1.0, 0.0],
            0.46,
            0.0,
            0.0713,
            1.0,
        );
        assert!(standing.chair_pull_offset_m > seated.chair_pull_offset_m + 0.06);
        assert!(standing.seat_clearance_m >= 0.07);
        assert!(mid_rise.torso_forward_pitch_rad > 0.15);
        assert!(standing.hips_y > seated.hips_y + 0.30);
    }
}
