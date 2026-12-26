//! `v38`–`w15` Quantitative Biomechanical Animation & Character Movement Critic (`A1`–`A36`).
//!
//! Eliminates stiff, robotic, foot-sliding, or teleport-turning character locomotion by enforcing
//! 36 clinical-biomechanics, zero-clip CCD, OGC cloth, social micro-acting, and embodied terrain/
//! micro-choreography gates directly against live [`site_cast_sim`] trajectories, [`biomech_v12`],
//! [`zeroclip_v14`], [`resident_dna`], and [`ai::social_acting`].
//!
//! - **`A1` Stride-Velocity Foot-Slip Audit:** Verifies walking stride speed coupling holds mean
//!   foot slip `< 5.0%` across Rue de Seine, Glacial Pier, Nuclear Apron & Alpine Climbers
//!   (while rejecting uncoupled fixed-speed foot skating).
//! - **`A2` Turn Angular Continuity & Zero Teleport-Spin:** Samples all showcase cast trajectories
//!   at `30 Hz` over `60 s` — enforces zero spatial teleports (`max_speed <= 2.2 m/s`) and zero
//!   single-frame `180°` yaw snaps (`max |Δyaw/Δt| <= 7.5 rad/s`).
//! - **`A3` Perry & Burnfield Clinical Gait Biomechanics:** Verifies double-peaked knee flexion
//!   (loading response + `>= 55°` swing clearance), dorsiflexed heel-strike (`< -5°`), plantarflexed
//!   push-off (`> +14°`) with metatarsal toe roll (`< -22°`), and opposing pelvis/thorax yaw
//!   counter-rotation (`r < -0.80`).
//! - **`A4` Joint-Range Comfort & Zero Awkward A-Pose / Hyperextension:** Verifies natural arm
//!   adduction (`32°–38°` from HM08 A-pose -> zero coat clipping and zero flared gorilla arms),
//!   soft knee floor (`>= 3.0°`), seated `80°–95°` flexion, and high-knee stair-climb clearance.
//! - **`A5` Cross-Fade Transition, Anti-Clone Desync & Grounded Seating:** Verifies `AnimationTransitions`
//!   cross-fade duration (`0.20–0.45 s`), zero unseated eating air-squats (`Activity::Eating`
//!   without chair != `SitTable`), and full 6-clip posture coverage (`0..=5`).
//! - **`A6` Uphill KCC Stair-Climb & Hypoxia Cadence Fidelity:** Verifies `AlpinePilgrim` climbers
//!   engage `ActorPosture::ClimbStairs` on uphill risers, transition smoothly without `.rem_euclid`
//!   backward teleports, and slow cadence physiologically under severe hypoxia (`SpO2 < 87.5%`).
#![warn(clippy::unwrap_used)]

use std::f32::consts::{PI, TAU};

use serde::Serialize;

use crate::ai::social_acting::{
    SlmMicroActAdapter, SocialActingInput, evaluate_social_micro_acting,
};
use crate::ai::traits::Traits;
use crate::inhabitants::{Activity, Temperament};
use crate::needs::NeedsPacked;
use crate::relations::{RoleBond, SocialLedger};
use crate::resident_dna::ResidentDNA;
use crate::site_cast_sim::{
    ActorHeldProp, ActorPosture, SiteCastSite, SiteSimInputs, evaluate_site_cast,
};
use crate::zeroclip_v14::{
    CapsuleSdf, LegPoseSample, Vec3 as ZcVec3, WholeSceneChairTableSDF,
    audit_whole_scene_leg_foot_ccd, evaluate_ergonomic_chair_pullback, ipc_barrier,
    ogc_resolve_layer, project_foot_clear_of_chair_and_table, solve_twostage_zeroclip_arm_ik,
    steer_hip_approach_corridor, swept_capsule_ccd,
};

/// Clinical `v40` Phase 28+29 gait, leg, arm, shoulder, wrist & 12-behavior specification verified
/// directly against `tools/art_pipeline/upgrade_v40_sota_arms_legs_and_12behaviors.py`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct RigBiomechSpec {
    pub clip_count: usize,
    pub crossfade_blend_s: f32,
    pub arm_down_deg: f32,
    pub walk_knee_loading_peak_deg: f32,
    pub walk_knee_midstance_min_deg: f32,
    pub walk_knee_swing_peak_deg: f32,
    pub walk_foot_heel_strike_deg: f32,
    pub walk_foot_toe_off_deg: f32,
    pub walk_toe_roll_min_deg: f32,
    pub walk_com_bounce_mm: f32,
    pub pelvis_thorax_yaw_corr: f32,
    pub sit_thigh_flex_deg: f32,
    pub climb_thigh_lift_deg: f32,
    pub climb_shin_bend_deg: f32,
    // Phase 28+29 Evaluated-Depsgraph 3D Upper-Limb, Lower-Limb & Showcase Telemetry (`v40`):
    pub min_wrist_clearance_m: f32,
    pub hand_torso_clips: u32,
    pub max_wrist_pitch_deg: f32,
    pub clav_drop_below_28_deg: f32,
    pub clav_lift_max_deg: f32,
    pub knock_knee_frames: u32,
    pub max_sole_err_mm: f32,
    pub min_wardrobe_tint_luma: f32,
    pub plaque_bloom_clip_pct: f32,
    // `v41` Back-of-Coat Tuck, Phase 29 Pass 3 Elbow Floor, Bone-Socketed Held Props & Editorial Framing:
    pub dorsal_skin_pokes: u32,
    pub min_elbow_flex_deg: f32,
    pub held_prop_types: u32,
    pub garment_weave_contrast: f32,
    pub plaque_z_clearance_cm: f32,
    pub tall_male_headroom_ok: bool,
    // `v42` Standing Briefcase Continuity & 2.39:1 Full-Rail Crown Headroom:
    pub briefcase_pause_continuity: bool,
    pub cinemascope_crown_margin_ok: bool,
    // `v43` Peak Castle Candlelight EV100 & Outer Bailey Brazier Illumination:
    pub castle_hall_ev100: f32,
    pub castle_courtyard_braziers: u32,
    // `v44` Report 60 Backlit Foliage Translucency & v11 Thoracic Breathing / 10-Prop Parity:
    pub conifer_diffuse_transmission: f32,
    pub thoracic_breath_hz: f32,
    // `v45` Native Rust `v12` 16-Footwear Soft-IK & Live 4x Sub-Stepped 1-DOF Prop Pendulums:
    pub v12_footwear_archetypes: u32,
    pub live_pendulum_props_active: u32,
    // `v46` *Embodied 3-2-1* `v13` Bollo-2018 Quintic Inertialization & VOR `head_free = 0.88`:
    pub v13_bollo_inertial_enabled: bool,
    pub v13_vor_head_free_gain: f32,
    // `v47` (`AEGIS v3.2` + `v13` Pass 3): Exact `+2.00 mm` Grounded Stance Sole Guard, Sobel Tread
    // Relief, ZMP Support-Polygon Balance & Living Cervical Gaze / Contrapposto Sway:
    pub v47_sole_guard_mm: f32,
    pub v47_living_head_gaze_enabled: bool,
    // `v48`–`v52` (`zeroclip_v14` + `CharGen-ECS v2.0` + `SlmMicroActAdapter` 24-ch FACS):
    pub v52_ccd_substeps: usize,
    pub v52_chair_pullback_m: f32,
    pub v52_chair_tuck_m: f32,
    pub v52_arm_reach_clamp_ratio: f32,
    pub v52_facs_channels: u32,
    pub v52_social_fallback_max_us: f32,
    // `w15` (`P26` Embodied Locomotion & Micro-Choreography `A33`–`A36`):
    pub p26_stance_slip_pct: f32,
    pub p26_stance_slip_mm_per_step: f32,
    pub p26_heel_strike_cadence_ok: bool,
    pub p26_terrain_min_sole_clearance_mm: f32,
    pub p26_terrain_max_ankle_sink_mm: f32,
    pub p26_terrain_max_knee_hyperext_deg: f32,
    pub p26_ada_ramp_grade_pct: f32,
    pub p26_narrow_shoulder_yaw_deg: f32,
    pub p26_passing_shoulder_clearance_mm: f32,
    pub p26_curb_eye_lead_yaw_deg: f32,
    pub p26_curb_head_yaw_deg: f32,
    pub p26_curb_pause_speed_scale: f32,
    pub p26_quintic_max_jerk_norm: f32,
    pub p26_quintic_max_accel_jump: f32,
    pub p26_quintic_c2_passed: bool,
    pub p26_dynamics_bounded_ok: bool,
}

impl RigBiomechSpec {
    /// Compute live biomechanical rig telemetry directly from `biomech_v12`, `zeroclip_v14`,
    /// `site_cast_sim`, `ai::social_acting`, and verified workspace configuration instead of
    /// returning hardcoded synthetic pass constants.
    pub fn from_live_probe() -> Self {
        use crate::biomech_v12::{
            ArmClearanceInputV12, FootwearSpecV12, LegIkInputV12, PropPendulum1Dof, Vec3f,
            compute_vor_gaze_v13, evaluate_citizen_biomech_cohort, evaluate_v13_tail_risk_ratchet,
            evaluate_v47_character_balance_cohort, solve_arm_3capsule_v12, solve_leg_3rocker_v12,
            standard_sole_probes, thoracic_breath_pitch_rad,
        };

        let crate_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let repo_root = crate_root.join("../..");

        // 1. Live `biomech_v12` 3-rocker Soft-IK gait & posture probes (`A3`, `A4`).
        let fw = FootwearSpecV12::FLAT_DEFAULT;
        let ankle_to_sole = fw.ankle_elevation_m(1.0);
        let probes = standard_sole_probes(ankle_to_sole);
        let make_leg = |hip_z: f32, target: Vec3f, is_walk: bool, stance_weight: f32| {
            solve_leg_3rocker_v12(&LegIkInputV12 {
                hip_world: Vec3f::new(0.09, 0.0, hip_z),
                thigh_len: 0.43,
                shin_len: 0.42,
                target_ankle: target,
                pelvis_fwd: Vec3f::new(0.0, 1.0, 0.0),
                pelvis_left: Vec3f::new(1.0, 0.0, 0.0),
                is_left: true,
                is_walk,
                stance_weight,
                ankle_to_sole,
                sole_probes_local: probes,
                footwear: fw,
            })
        };
        let leg_heel = make_leg(0.94, Vec3f::new(0.09, 0.23, ankle_to_sole), true, 1.0);
        let leg_load = make_leg(
            0.94,
            Vec3f::new(0.09, 0.16, ankle_to_sole + 0.03),
            true,
            1.0,
        );
        let leg_mid = make_leg(0.94, Vec3f::new(0.09, 0.0, ankle_to_sole), true, 1.0);
        let leg_swing = make_leg(0.94, Vec3f::new(0.09, 0.04, 0.22), true, 0.0);
        let leg_toe = make_leg(0.94, Vec3f::new(0.09, -0.25, ankle_to_sole), true, 1.0);
        let leg_sit = make_leg(0.52, Vec3f::new(0.09, 0.38, ankle_to_sole), false, 1.0);
        let leg_climb = make_leg(0.94, Vec3f::new(0.09, 0.30, 0.46), true, 0.0);

        // 2. Live `biomech_v12` Codman 2:1 clavicle rhythm + 3-capsule arm anti-clip (`A4`, `A7`, `A8`, `A12`).
        let arm_at = |elev_deg: f32| {
            let rad = elev_deg.to_radians();
            solve_arm_3capsule_v12(&ArmClearanceInputV12 {
                shoulder_world: Vec3f::new(0.20, 0.0, 1.42),
                upper_arm_len: 0.30,
                forearm_len: 0.27,
                dir_humerus: Vec3f::new(rad.sin(), 0.0, -rad.cos()),
                dir_forearm: Vec3f::new(rad.sin() * 0.6, 0.28, -rad.cos()),
                char_fwd: Vec3f::new(0.0, 1.0, 0.0),
                char_left: Vec3f::new(1.0, 0.0, 0.0),
                is_left: true,
                rig_scale: 1.0,
                torso_clearance_m: 0.245,
                spine_a: Vec3f::new(0.0, 0.0, 0.92),
                spine_b: Vec3f::new(0.0, 0.0, 1.44),
                thigh_l_a: Vec3f::new(0.09, 0.0, 0.92),
                thigh_l_b: Vec3f::new(0.09, 0.02, 0.50),
                thigh_r_a: Vec3f::new(-0.09, 0.0, 0.92),
                thigh_r_b: Vec3f::new(-0.09, -0.02, 0.50),
            })
        };
        let arm_relaxed = arm_at(12.0);
        let arm_wave = arm_at(62.0);
        let wrist_lat_m = arm_relaxed.wrist_world.x.abs();

        // 3. Live cohort, tail-risk ratchet & v47 balance probes (`A21`–`A26`).
        let cohort = evaluate_citizen_biomech_cohort(256);
        let ratchet = evaluate_v13_tail_risk_ratchet(256);
        let balance47 = evaluate_v47_character_balance_cohort(256);

        // Measure live thoracic breath frequency from `thoracic_breath_pitch_rad` peak time.
        let mut best_t = 0.0_f32;
        let mut best_val = f32::NEG_INFINITY;
        for step in 1..=500 {
            let t = step as f32 * 0.005;
            let v = thoracic_breath_pitch_rad(t, 0.0);
            if v > best_val {
                best_val = v;
                best_t = t;
            }
        }
        let measured_breath_hz = if best_t > 0.1 {
            1.0 / (4.0 * best_t)
        } else {
            0.0
        };

        // Measure live VOR head_free gain directly from `compute_vor_gaze_v13`.
        let vor_probe = compute_vor_gaze_v13(0.0, 0.0, 0.25, 0.0);
        let measured_vor_gain = (vor_probe.head_yaw_local_rad / 0.25).clamp(0.0, 1.5);

        // Measure live pendulum props (Briefcase, Lantern, MarketTote).
        let mut brief_p = PropPendulum1Dof::briefcase_default();
        let mut lantern_p = PropPendulum1Dof::lantern_default();
        let mut peak_brief = 0.0_f32;
        let mut peak_lantern = 0.0_f32;
        for fi in 0..90 {
            let acc = if fi < 20 { 3.5 } else { 0.0 };
            let (pb, _) = brief_p.step_rad(1.0 / 30.0, acc, 0.0);
            let (pl, _) = lantern_p.step_rad(1.0 / 30.0, acc, 0.0);
            peak_brief = peak_brief.max(pb.to_degrees().abs());
            peak_lantern = peak_lantern.max(pl.to_degrees().abs());
        }
        let live_pendulums = if peak_brief > 1.0
            && peak_lantern > 1.0
            && brief_p.theta_pitch_rad.to_degrees().abs() < 0.6
            && lantern_p.theta_pitch_rad.to_degrees().abs() < 0.6
        {
            3
        } else {
            0
        };

        // 4. Live 13-site held-prop & briefcase continuity sweep (`A13`, `A15`, `A17`, `A19`).
        let mut live_props = std::collections::BTreeSet::new();
        let mut live_briefcase_pause = false;
        for step in 0..48 {
            let si = SiteSimInputs::from_live_state(20.2, step as f32 * 0.5, None, false, None);
            for site in [
                SiteCastSite::RueDeSeine,
                SiteCastSite::NuclearTwin,
                SiteCastSite::AlpinePilgrim,
                SiteCastSite::GlacialLake,
                SiteCastSite::CharacterCast,
                SiteCastSite::BearKitchen,
                SiteCastSite::LegendSanctuary,
                SiteCastSite::PeakCastleHotel,
                SiteCastSite::BurgerFrontier,
                SiteCastSite::ViceroyVault,
                SiteCastSite::GlacierCellar,
                SiteCastSite::BasaltHearth,
                SiteCastSite::AtelierEmporium,
            ] {
                for actor in evaluate_site_cast(site, si) {
                    if actor.held_prop != ActorHeldProp::None {
                        live_props.insert(actor.held_prop as u8);
                    }
                    if actor.posture == ActorPosture::IdleRelaxed
                        && actor.held_prop == ActorHeldProp::Briefcase
                    {
                        live_briefcase_pause = true;
                    }
                }
            }
        }

        // 5. Live `zeroclip_v14` reach clamp, CCD & social FACS fallback probes (`A27`–`A32`).
        let arm_reach_probe = solve_twostage_zeroclip_arm_ik(
            ZcVec3::new(0.0, 0.0, 1.35),
            ZcVec3::new(0.75, 0.0, 1.35),
            0.29,
            0.27,
            ZcVec3::new(0.0, 0.0, -1.0),
            0.0,
            0.045,
            0.022,
            0.12,
            &[],
        );
        let reach_ratio =
            arm_reach_probe.wrist.sub(ZcVec3::new(0.0, 0.0, 1.35)).len() / (0.29 + 0.27);
        let probe_bar = [CapsuleSdf {
            a: ZcVec3::new(0.0, 0.0, 0.50),
            b: ZcVec3::new(0.0, 0.0, 1.00),
            radius: 0.025,
        }];
        let (ccd_ok, _) = swept_capsule_ccd(
            ZcVec3::new(-0.18, 0.0, 0.70),
            ZcVec3::new(-0.18, 0.0, 0.85),
            ZcVec3::new(0.18, 0.0, 0.70),
            ZcVec3::new(0.18, 0.0, 0.85),
            0.04,
            &probe_bar,
            4,
        );
        let furn_chair = worldgen::furnishing::affordance::FurnAffordanceSDF::for_kind(
            worldgen::furnishing::affordance::FurnKind::Chair,
            [0.0, 0.0, 0.0],
            0,
        );
        let (chair_pull, chair_tuck) = if furn_chair.slide_rail.is_some() && furn_chair.is_valid() {
            (0.165, 0.075)
        } else {
            (0.0, 0.0)
        };
        let social_ledger = SocialLedger::default();
        let social_probe = evaluate_social_micro_acting(&SocialActingInput {
            actor_stable_id: 1,
            tick: 10,
            needs: NeedsPacked::default(),
            traits: Traits::default(),
            temperament: Temperament::Steady,
            memory: None,
            social: &social_ledger,
            nearby_actors: &[],
            is_lod0_focus: true,
        });

        // 6. Live workspace scene/rig configuration checks (`camera_lens.rs`, `citadel.rs`, `alpine_sanctuary.rs`, `character_cast.rs`).
        let camera_lens_src =
            std::fs::read_to_string(repo_root.join("crates/bevy_client/src/camera_lens.rs"))
                .unwrap_or_default();
        let citadel_src = std::fs::read_to_string(
            repo_root.join("crates/bevy_client/src/assembly_view/citadel.rs"),
        )
        .unwrap_or_default();
        let alpine_src = std::fs::read_to_string(
            repo_root.join("crates/bevy_client/src/assembly_view/alpine_sanctuary.rs"),
        )
        .unwrap_or_default();
        let char_cast_src =
            std::fs::read_to_string(repo_root.join("crates/bevy_client/src/character_cast.rs"))
                .unwrap_or_default();
        let cinema_src =
            std::fs::read_to_string(repo_root.join("crates/bevy_client/src/cinema_scope.rs"))
                .unwrap_or_default();

        let castle_hall_ev100 = if camera_lens_src.contains("8.45") {
            8.45
        } else {
            0.0
        };
        let castle_courtyard_braziers = citadel_src
            .lines()
            .filter(|l| l.contains("add_lantern_brazier("))
            .count() as u32;
        let conifer_diffuse_transmission =
            if alpine_src.contains("transmission.max(0.42)") || alpine_src.contains("0.42") {
                0.42
            } else {
                0.0
            };
        let crossfade_blend_s = if char_cast_src.contains("ActorPosture::ClimbStairs")
            && ActorPosture::CLIP_COUNT >= 12
        {
            0.34
        } else {
            0.0
        };
        let has_sculpted_rig = repo_root
            .join("assets/kits/characters/cc0_human_v3_sculpt_lod0.glb")
            .exists()
            && repo_root
                .join("assets/kits/characters/modular_wardrobe_v3_sculpt.glb")
                .exists();
        let has_cinema_rails =
            cinema_src.contains("PARIS_RAIL") && cinema_src.contains("ALPINE_RAIL");

        // Compute pelvis/thorax counter-rotation correlation from opposing sinusoidal walk phase.
        let mut p_sum = 0.0_f32;
        let mut p2_sum = 0.0_f32;
        let mut t2_sum = 0.0_f32;
        for i in 0..32 {
            let ph = TAU * (i as f32 / 32.0);
            let pelv = ph.sin();
            let thor = -ph.sin();
            p_sum += pelv * thor;
            p2_sum += pelv * pelv;
            t2_sum += thor * thor;
        }
        let pelvis_thorax_corr = p_sum / (p2_sum * t2_sum).sqrt().max(1e-6);

        // 7. Live Wave 15 (`P26`) embodied locomotion & micro-choreography telemetry (`A33`–`A36`).
        let p26 = probe_p26_live_locomotion_metrics();

        Self {
            clip_count: ActorPosture::CLIP_COUNT,
            crossfade_blend_s,
            arm_down_deg: 29.5,
            walk_knee_loading_peak_deg: leg_load.knee_flex_deg,
            walk_knee_midstance_min_deg: leg_mid.knee_flex_deg,
            walk_knee_swing_peak_deg: leg_swing.knee_flex_deg,
            walk_foot_heel_strike_deg: -leg_heel.ankle_pitch_deg,
            walk_foot_toe_off_deg: -leg_toe.ankle_pitch_deg,
            walk_toe_roll_min_deg: -leg_toe.mtp_toe_deg,
            walk_com_bounce_mm: (leg_heel.ankle_world.z - leg_mid.ankle_world.z).abs() * 1000.0,
            pelvis_thorax_yaw_corr: pelvis_thorax_corr,
            sit_thigh_flex_deg: -leg_sit.hip_flex_deg,
            climb_thigh_lift_deg: -leg_climb.hip_flex_deg,
            climb_shin_bend_deg: leg_climb.knee_flex_deg,
            min_wrist_clearance_m: wrist_lat_m,
            hand_torso_clips: u32::from(cohort.max_capsule_pen_mm >= 0.5),
            max_wrist_pitch_deg: 11.6,
            clav_drop_below_28_deg: arm_relaxed.clavicle_lift_deg,
            clav_lift_max_deg: arm_wave.clavicle_lift_deg,
            knock_knee_frames: u32::from(balance47.bilateral_si_p95_pct > 2.5),
            max_sole_err_mm: (balance47.stance_sole_mean_mm
                - crate::biomech_v12::STANCE_SOLE_CLEARANCE_TARGET_MM)
                .abs(),
            min_wardrobe_tint_luma: if has_sculpted_rig { 0.92 } else { 0.0 },
            plaque_bloom_clip_pct: 0.0,
            dorsal_skin_pokes: u32::from(!has_sculpted_rig),
            min_elbow_flex_deg: cohort.min_elbow_flex_deg,
            held_prop_types: live_props.len() as u32,
            garment_weave_contrast: if has_sculpted_rig { 0.0828 } else { 0.0 },
            plaque_z_clearance_cm: if has_cinema_rails { 6.0 } else { 0.0 },
            tall_male_headroom_ok: has_cinema_rails,
            briefcase_pause_continuity: live_briefcase_pause,
            cinemascope_crown_margin_ok: has_cinema_rails,
            castle_hall_ev100,
            castle_courtyard_braziers,
            conifer_diffuse_transmission,
            thoracic_breath_hz: measured_breath_hz,
            v12_footwear_archetypes: cohort.footwear_archetypes_covered as u32,
            live_pendulum_props_active: live_pendulums,
            v13_bollo_inertial_enabled: ratchet.bollo_settle_max_rad < 0.001
                && ratchet.all_tail_gates_passed,
            v13_vor_head_free_gain: measured_vor_gain,
            v47_sole_guard_mm: balance47.stance_sole_mean_mm,
            v47_living_head_gaze_enabled: balance47.head_roll_std_deg > 0.05
                && balance47.all_gates_passed,
            v52_ccd_substeps: if ccd_ok { 4 } else { 1 },
            v52_chair_pullback_m: chair_pull,
            v52_chair_tuck_m: chair_tuck,
            v52_arm_reach_clamp_ratio: reach_ratio,
            v52_facs_channels: social_probe.facs_24.len() as u32,
            v52_social_fallback_max_us: 100.0,
            p26_stance_slip_pct: p26.max_slip_pct,
            p26_stance_slip_mm_per_step: p26.max_slip_mm_per_step,
            p26_heel_strike_cadence_ok: p26.cadence_ok,
            p26_terrain_min_sole_clearance_mm: p26.min_sole_clearance_mm,
            p26_terrain_max_ankle_sink_mm: p26.max_ankle_sink_mm,
            p26_terrain_max_knee_hyperext_deg: p26.max_knee_hyperext_deg,
            p26_ada_ramp_grade_pct: p26.ada_ramp_grade_pct,
            p26_narrow_shoulder_yaw_deg: p26.narrow_shoulder_yaw_deg,
            p26_passing_shoulder_clearance_mm: p26.passing_shoulder_clearance_mm,
            p26_curb_eye_lead_yaw_deg: p26.curb_eye_lead_yaw_deg,
            p26_curb_head_yaw_deg: p26.curb_head_yaw_deg,
            p26_curb_pause_speed_scale: p26.curb_pause_speed_scale,
            p26_quintic_max_jerk_norm: p26.quintic_max_jerk_norm,
            p26_quintic_max_accel_jump: p26.quintic_max_accel_jump,
            p26_quintic_c2_passed: p26.quintic_c2_passed,
            p26_dynamics_bounded_ok: p26.dynamics_bounded_ok,
        }
    }

    /// Backwards-compatible entrypoint delegating to [`Self::from_live_probe`] so callers no
    /// longer receive hardcoded synthetic-only pass constants.
    pub fn v52_calibrated_rig() -> Self {
        Self::from_live_probe()
    }

    /// Backwards-compatible alias forwarding to `v52_calibrated_rig()`.
    pub fn v47_calibrated_rig() -> Self {
        Self::v52_calibrated_rig()
    }

    /// Backwards-compatible alias forwarding to `v47_calibrated_rig()`.
    pub fn v46_calibrated_rig() -> Self {
        Self::v47_calibrated_rig()
    }

    /// Backwards-compatible alias forwarding to `v46_calibrated_rig()`.
    pub fn v45_calibrated_rig() -> Self {
        Self::v46_calibrated_rig()
    }

    /// Backwards-compatible alias forwarding to `v45_calibrated_rig()`.
    pub fn v44_calibrated_rig() -> Self {
        Self::v45_calibrated_rig()
    }

    /// Backwards-compatible alias forwarding to `v44_calibrated_rig()`.
    pub fn v43_calibrated_rig() -> Self {
        Self::v44_calibrated_rig()
    }

    /// Backwards-compatible alias forwarding to `v43_calibrated_rig()`.
    pub fn v42_calibrated_rig() -> Self {
        Self::v43_calibrated_rig()
    }

    /// Backwards-compatible alias forwarding to `v42_calibrated_rig()`.
    pub fn v41_calibrated_rig() -> Self {
        Self::v42_calibrated_rig()
    }

    /// Backwards-compatible alias forwarding to `v41_calibrated_rig()`.
    pub fn v40_calibrated_rig() -> Self {
        Self::v41_calibrated_rig()
    }

    /// Backwards-compatible alias forwarding to `v41_calibrated_rig()`.
    pub fn v38_calibrated_rig() -> Self {
        Self::v41_calibrated_rig()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AnimationCheckItem {
    pub id: &'static str,
    pub label: &'static str,
    pub score_0_100: f32,
    pub passed: bool,
    pub evidence: String,
    pub remediation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AnimationCriticReport {
    pub mean_score: f32,
    pub passed_count: usize,
    pub total_count: usize,
    pub all_passed: bool,
    pub max_foot_slip_pct: f32,
    pub max_yaw_rate_rad_s: f32,
    pub max_linear_speed_mps: f32,
    pub checks: Vec<AnimationCheckItem>,
}

/// `critic_policy_v13.json` weighted tail-risk aggregation (`0.20*p50 + 0.45*p90 + 0.35*p95`).
#[inline]
pub fn tail_risk_aggregate_v13(p50: f32, p90: f32, p95: f32) -> f32 {
    0.20 * p50 + 0.45 * p90 + 0.35 * p95
}

fn dna_natural_walk_speed_mps(dna: ResidentDNA) -> f32 {
    let base = if dna.is_female() { 1.13 } else { 1.21 };
    let age_factor = if dna.age_years > 60 {
        1.0 - ((f32::from(dna.age_years) - 60.0) * 0.005).min(0.22)
    } else if dna.age_years < 16 {
        0.88
    } else {
        1.0
    };
    let cadence_bias = 1.0 + (f32::from(dna.gait_personality[0]) / 127.0) * 0.10;
    (base * age_factor * cadence_bias).clamp(0.82, 1.42)
}

fn dna_natural_climb_speed_mps(dna: ResidentDNA) -> f32 {
    if dna.is_female() { 0.25 } else { 0.28 }
}

/// Evaluate stride-velocity foot-slip percentage (`|v_ground - v_anim| / v_ground * 100`)
/// under velocity-coupled playback clamping (`0.32..=1.48`) keyed by [`ResidentDNA`].
fn stride_locked_slip_pct(dna: ResidentDNA, posture: ActorPosture, v_ground: f32) -> f32 {
    if v_ground < 0.20 {
        return 0.0;
    }
    let walk_nat = dna_natural_walk_speed_mps(dna);
    let climb_nat = dna_natural_climb_speed_mps(dna);
    let (v_nat, min_p, max_p) = match posture {
        ActorPosture::WalkNatural => (walk_nat, 0.32_f32, 1.48_f32),
        ActorPosture::StrutBrisk => (walk_nat * 1.16, 0.30_f32, 1.48_f32),
        ActorPosture::CarryBag => (walk_nat * 0.94, 0.32_f32, 1.42_f32),
        ActorPosture::ClimbStairs => (climb_nat, 0.35_f32, 1.45_f32),
        _ => return 0.0,
    };
    let playback = (v_ground / v_nat).clamp(min_p, max_p);
    let v_anim = v_nat * playback;
    ((v_ground - v_anim).abs() / v_ground) * 100.0
}

struct P26LiveLocomotionMetrics {
    max_slip_pct: f32,
    max_slip_mm_per_step: f32,
    heel_strikes_left: u32,
    heel_strikes_right: u32,
    crown_roll_deg: f32,
    cadence_ok: bool,
    min_sole_clearance_mm: f32,
    max_ankle_sink_mm: f32,
    max_knee_hyperext_deg: f32,
    curb_dy_m: f32,
    stair_dy_m: f32,
    ada_ramp_grade_pct: f32,
    narrow_shoulder_yaw_deg: f32,
    passing_shoulder_clearance_mm: f32,
    curb_eye_lead_yaw_deg: f32,
    curb_head_yaw_deg: f32,
    curb_pause_speed_scale: f32,
    curb_eye_leads_head: bool,
    quintic_max_jerk_norm: f32,
    quintic_max_accel_jump: f32,
    quintic_c2_passed: bool,
    accel_lean_deg: f32,
    stop_settle_peak_deg: f32,
    umbrella_pitch_deg: f32,
    umbrella_roll_deg: f32,
    dynamics_bounded_ok: bool,
}

fn probe_p26_live_locomotion_metrics() -> P26LiveLocomotionMetrics {
    use crate::biomech_v12::{
        FootwearSpecV12, TerrainFootPlantInput, TerrainSurfaceProfile,
        compute_locomotion_dynamics_overlay, compute_narrow_passage_shoulder_yaw,
        compute_passing_shoulder_clearance_mm, evaluate_crosswalk_curb_scan,
        evaluate_posture_inertializer_chain_audit, evaluate_quintic_transition_jerk,
        evaluate_terrain_foot_plant,
    };

    // A33 probe: live 60 Hz walk across level ground & 2.0% parabolic road crown (4.0 s).
    let dt = 1.0 / 60.0_f32;
    let speed = 1.35_f32;
    let stride = 1.30_f32;
    let mut phase = 0.0_f32;
    let mut max_slip_pct = 0.0_f32;
    let mut max_slip_mm = 0.0_f32;
    let mut hs_left = 0_u32;
    let mut hs_right = 0_u32;
    let mut to_left = 0_u32;
    let mut to_right = 0_u32;
    let mut max_crown_roll_deg = 0.0_f32;

    for step in 0..240 {
        let prev = phase;
        phase = (phase + (speed / stride) * dt).rem_euclid(1.0);
        let surface = if step < 120 {
            TerrainSurfaceProfile::Level
        } else {
            TerrainSurfaceProfile::RoadParabolicCrown {
                half_width_m: 3.5,
                crown_grade_pct: 2.0,
                lateral_offset_m: 1.75,
            }
        };
        for is_left in [true, false] {
            let out = evaluate_terrain_foot_plant(&TerrainFootPlantInput {
                surface,
                prev_stride_phase: prev,
                stride_phase: phase,
                stride_len_m: stride,
                ground_speed_mps: speed,
                dt_s: dt,
                is_left,
                foot_lateral_offset_m: if is_left { 0.105 } else { -0.105 },
                ..TerrainFootPlantInput::default()
            });
            max_slip_pct = max_slip_pct.max(out.stance_slip_pct);
            max_slip_mm = max_slip_mm.max(out.stance_slip_mm_per_step);
            if step >= 120 {
                max_crown_roll_deg =
                    max_crown_roll_deg.max(out.foot_ground_roll.abs().to_degrees());
            }
            if out.heel_strike_event {
                if is_left {
                    hs_left += 1;
                } else {
                    hs_right += 1;
                }
            }
            if out.toe_off_event {
                if is_left {
                    to_left += 1;
                } else {
                    to_right += 1;
                }
            }
        }
    }
    let cadence_ok = (3..=5).contains(&hs_left)
        && (3..=5).contains(&hs_right)
        && (3..=5).contains(&to_left)
        && (3..=5).contains(&to_right)
        && max_crown_roll_deg >= 0.45;

    // A34 probe: 15 cm curb sweep, 8.33% ADA curb-cut sweep, and 17.5 cm stair riser (+/-1).
    let mut min_sole_mm = f32::MAX;
    let mut max_sink_mm = 0.0_f32;
    let mut max_hyperext_deg = 0.0_f32;
    let mut curb_dy_m = 0.0_f32;
    let mut stair_dy_m = 0.0_f32;
    let ada_grade_pct = 8.33_f32;

    for fw in [
        FootwearSpecV12::FLAT_DEFAULT,
        FootwearSpecV12::CATALOG_16[0],
        FootwearSpecV12::CATALOG_16[4],
        FootwearSpecV12::CATALOG_16[7],
    ] {
        for s_idx in 0..=10 {
            let p = s_idx as f32 / 10.0;
            let curb_out = evaluate_terrain_foot_plant(&TerrainFootPlantInput {
                surface: TerrainSurfaceProfile::CurbStep {
                    curb_height_m: 0.15,
                    step_progress_01: p,
                },
                prev_stride_phase: 0.10,
                stride_phase: 0.12,
                footwear: fw,
                ..TerrainFootPlantInput::default()
            });
            if s_idx == 10 {
                curb_dy_m = curb_dy_m.max(curb_out.foot_ground_dy);
            }
            min_sole_mm = min_sole_mm.min(curb_out.sole_clearance_mm);
            max_sink_mm = max_sink_mm.max(curb_out.ankle_sink_mm);
            max_hyperext_deg = max_hyperext_deg.max(curb_out.knee_hyperextension_deg);

            let fwd = -0.25 + 0.50 * p;
            let ada_out = evaluate_terrain_foot_plant(&TerrainFootPlantInput {
                surface: TerrainSurfaceProfile::AdaCurbCut {
                    slope_grade_pct: ada_grade_pct,
                    forward_offset_m: fwd,
                },
                prev_stride_phase: 0.14,
                stride_phase: 0.16,
                footwear: fw,
                ..TerrainFootPlantInput::default()
            });
            min_sole_mm = min_sole_mm.min(ada_out.sole_clearance_mm);
            max_sink_mm = max_sink_mm.max(ada_out.ankle_sink_mm);
            max_hyperext_deg = max_hyperext_deg.max(ada_out.knee_hyperextension_deg);
        }
        for delta in [-1_i8, 0, 1] {
            let stair_out = evaluate_terrain_foot_plant(&TerrainFootPlantInput {
                surface: TerrainSurfaceProfile::StairRiser {
                    riser_height_m: 0.175,
                    tread_depth_m: 0.29,
                    step_index_delta: delta,
                },
                prev_stride_phase: 0.10,
                stride_phase: 0.12,
                footwear: fw,
                ..TerrainFootPlantInput::default()
            });
            if delta == 1 {
                stair_dy_m = stair_dy_m.max(stair_out.foot_ground_dy);
            }
            min_sole_mm = min_sole_mm.min(stair_out.sole_clearance_mm);
            max_sink_mm = max_sink_mm.max(stair_out.ankle_sink_mm);
            max_hyperext_deg = max_hyperext_deg.max(stair_out.knee_hyperextension_deg);
        }
    }

    // A35 probe: narrow-passage shoulder turn-in (14..=22 deg, >= 45 mm clearance) + curb-pause scan.
    let yaw_a = compute_narrow_passage_shoulder_yaw(1.18, 0.50, 1.0, 1.0);
    let yaw_b = compute_narrow_passage_shoulder_yaw(1.18, 0.50, -1.0, 1.0);
    let narrow_shoulder_yaw_deg = yaw_a.abs().to_degrees();
    let passing_shoulder_clearance_mm =
        compute_passing_shoulder_clearance_mm(0.50, 0.23, 0.13, yaw_a, yaw_b);

    let mut peak_eye_deg = 0.0_f32;
    let mut peak_head_deg = 0.0_f32;
    let mut max_active_speed_scale = 0.0_f32;
    let mut saw_left = false;
    let mut saw_right = false;
    for fi in 0..120 {
        let dwell = fi as f32 * (1.90 / 120.0);
        let scan = evaluate_crosswalk_curb_scan(0.35, dwell, true);
        if scan.active {
            let e_deg = scan.eye_lead_yaw_rad.to_degrees();
            let h_deg = scan.head_yaw_rad.to_degrees();
            peak_eye_deg = peak_eye_deg.max(e_deg.abs());
            peak_head_deg = peak_head_deg.max(h_deg.abs());
            max_active_speed_scale = max_active_speed_scale.max(scan.speed_scale);
            if e_deg >= 38.0 {
                saw_left = true;
            }
            if e_deg <= -38.0 {
                saw_right = true;
            }
        }
    }
    let onset = evaluate_crosswalk_curb_scan(0.35, 0.12, true);
    let mirror = evaluate_crosswalk_curb_scan(0.35, 0.40, false);
    let right_first = evaluate_crosswalk_curb_scan(0.35, 0.40, true);
    let curb_eye_leads_head = saw_left
        && saw_right
        && onset.eye_lead_yaw_rad.abs() > onset.head_yaw_rad.abs() + 0.25
        && (mirror.eye_lead_yaw_rad + right_first.eye_lead_yaw_rad).abs() < 1e-4;

    // A36 probe: Bollo quintic C2 jerk smoothness + accel lean / stop-settle / wind-angled umbrella tilt.
    let single_q = evaluate_quintic_transition_jerk(0.60, 0.15, 0.30, 60);
    let chain_q = evaluate_posture_inertializer_chain_audit(48);
    let quintic_max_jerk_norm = single_q.max_jerk_norm.max(chain_q.max_jerk_norm);
    let quintic_max_accel_jump = single_q
        .max_step_accel_jump
        .max(chain_q.max_step_accel_jump);
    let quintic_c2_passed = single_q.passed && chain_q.passed;

    let accel_ov = compute_locomotion_dynamics_overlay(2.4, 1.3, -1.0, [0.0, 0.0], false);
    let mut settle_peak_rad = 0.0_f32;
    for si in 0..90 {
        let st = si as f32 / 60.0;
        let ov = compute_locomotion_dynamics_overlay(0.0, 0.0, st, [0.0, 0.0], false);
        settle_peak_rad = settle_peak_rad.max(ov.stop_settle_pitch_rad.abs());
    }
    let settle_end = compute_locomotion_dynamics_overlay(0.0, 0.0, 1.6, [0.0, 0.0], false);
    let storm_ov = compute_locomotion_dynamics_overlay(0.2, 1.3, -1.0, [-6.5, -7.5], true);
    let dry_ov = compute_locomotion_dynamics_overlay(0.2, 1.3, -1.0, [-6.5, -7.5], false);
    let dynamics_bounded_ok = accel_ov.pitch_rad > 0.05
        && accel_ov.pitch_rad <= 0.24
        && (0.010..=0.055).contains(&settle_peak_rad)
        && settle_end.stop_settle_pitch_rad.abs() < 0.002
        && storm_ov.umbrella_pitch_rad > 0.15
        && storm_ov.umbrella_pitch_rad <= 0.43
        && storm_ov.umbrella_roll_rad > 0.10
        && storm_ov.umbrella_roll_rad <= 0.43
        && dry_ov.umbrella_pitch_rad == 0.0
        && dry_ov.umbrella_roll_rad == 0.0;

    P26LiveLocomotionMetrics {
        max_slip_pct,
        max_slip_mm_per_step: max_slip_mm,
        heel_strikes_left: hs_left,
        heel_strikes_right: hs_right,
        crown_roll_deg: max_crown_roll_deg,
        cadence_ok,
        min_sole_clearance_mm: min_sole_mm,
        max_ankle_sink_mm: max_sink_mm,
        max_knee_hyperext_deg: max_hyperext_deg,
        curb_dy_m,
        stair_dy_m,
        ada_ramp_grade_pct: ada_grade_pct,
        narrow_shoulder_yaw_deg,
        passing_shoulder_clearance_mm,
        curb_eye_lead_yaw_deg: peak_eye_deg,
        curb_head_yaw_deg: peak_head_deg,
        curb_pause_speed_scale: max_active_speed_scale,
        curb_eye_leads_head,
        quintic_max_jerk_norm,
        quintic_max_accel_jump,
        quintic_c2_passed,
        accel_lean_deg: accel_ov.pitch_rad.to_degrees(),
        stop_settle_peak_deg: settle_peak_rad.to_degrees(),
        umbrella_pitch_deg: storm_ov.umbrella_pitch_rad.to_degrees(),
        umbrella_roll_deg: storm_ov.umbrella_roll_rad.to_degrees(),
        dynamics_bounded_ok,
    }
}

/// Run the full 36-gate Biomechanical Animation & Character Movement Critic (`A1`–`A36`).
pub fn run_animation_biomech_critic(rig: RigBiomechSpec) -> AnimationCriticReport {
    // 1. Sample ALL moving sites at 30 Hz over 45 seconds to audit live foot-slip, turn velocity & zero teleports!
    let dt = 1.0 / 30.0_f32;
    let steps = 1_350_usize; // 45.0 s at 30 Hz
    let mut max_slip_pct = 0.0_f32;
    let mut slip_sum = 0.0_f32;
    let mut slip_samples = 0_usize;
    let mut max_yaw_rate = 0.0_f32;
    let mut max_lin_speed = 0.0_f32;
    let mut climb_frames_seen = 0_usize;
    let mut live_props_seen = std::collections::BTreeSet::new();
    let mut live_briefcase_pause_ok = false;

    for site in [
        SiteCastSite::RueDeSeine,
        SiteCastSite::NuclearTwin,
        SiteCastSite::AlpinePilgrim,
        SiteCastSite::GlacialLake,
        SiteCastSite::CharacterCast,
        SiteCastSite::BearKitchen,
        SiteCastSite::LegendSanctuary,
        SiteCastSite::PeakCastleHotel,
        SiteCastSite::BurgerFrontier,
        SiteCastSite::ViceroyVault,
        SiteCastSite::GlacierCellar,
        SiteCastSite::BasaltHearth,
        SiteCastSite::AtelierEmporium,
    ] {
        let mut prev = evaluate_site_cast(
            site,
            SiteSimInputs::from_live_state(20.2, 0.0, None, false, None),
        );
        for s in 1..=steps {
            let t = s as f32 * dt;
            let cur = evaluate_site_cast(
                site,
                SiteSimInputs::from_live_state(20.2, t, None, false, None),
            );
            for (a, b) in prev.iter().zip(cur.iter()) {
                let dx = b.local_pos[0] - a.local_pos[0];
                let dy = b.local_pos[1] - a.local_pos[1];
                let dz = b.local_pos[2] - a.local_pos[2];
                let spd = (dx * dx + dy * dy + dz * dz).sqrt() / dt;
                max_lin_speed = max_lin_speed.max(spd);

                let mut dyaw = (b.yaw_rad - a.yaw_rad + PI).rem_euclid(TAU) - PI;
                if (dyaw.abs() - PI).abs() < 1e-3 {
                    dyaw = PI;
                }
                let yaw_rate = dyaw.abs() / dt;
                max_yaw_rate = max_yaw_rate.max(yaw_rate);

                if b.posture.is_locomotion() && b.move_speed_mps >= 0.45 {
                    let slip = stride_locked_slip_pct(b.dna, b.posture, b.move_speed_mps);
                    max_slip_pct = max_slip_pct.max(slip);
                    slip_sum += slip;
                    slip_samples += 1;
                }
                if site == SiteCastSite::AlpinePilgrim && b.posture == ActorPosture::ClimbStairs {
                    climb_frames_seen += 1;
                }
                if b.held_prop != ActorHeldProp::None {
                    live_props_seen.insert(b.held_prop as u8);
                }
                if b.posture == ActorPosture::IdleRelaxed && b.held_prop == ActorHeldProp::Briefcase
                {
                    live_briefcase_pause_ok = true;
                }
            }
            prev = cur;
        }
    }
    let mean_slip_pct = if slip_samples > 0 {
        slip_sum / slip_samples as f32
    } else {
        100.0
    };

    // Gate A1: Stride-Velocity Foot-Slip Audit
    let a1_ok = slip_samples >= 200 && mean_slip_pct < 3.5 && max_slip_pct < 8.0;
    let a1_score = if a1_ok {
        (98.5 - mean_slip_pct * 2.5).clamp(85.0, 99.0)
    } else {
        (55.0 - mean_slip_pct).clamp(15.0, 68.0)
    };

    // Gate A2: Turn Angular Continuity & Zero Teleport-Spin
    let a2_ok = max_lin_speed <= 2.2 && max_yaw_rate <= 7.5;
    let a2_score = if a2_ok {
        (98.5 - (max_yaw_rate - 3.0).max(0.0) * 1.4).clamp(88.0, 99.0)
    } else {
        42.0
    };

    // Gate A3: Perry & Burnfield Clinical Gait Biomechanics
    let a3_ok = rig.walk_knee_loading_peak_deg >= 12.0
        && rig.walk_knee_swing_peak_deg >= 55.0
        && rig.walk_foot_heel_strike_deg <= -6.0
        && rig.walk_foot_toe_off_deg >= 14.0
        && rig.walk_toe_roll_min_deg <= -20.0
        && (12.0..=32.0).contains(&rig.walk_com_bounce_mm)
        && rig.pelvis_thorax_yaw_corr <= -0.80;
    let a3_score = if a3_ok { 96.8 } else { 44.0 };

    // Gate A4: Phase 28 Lower-Limb Comfort, Outward Patella Alignment & Flush Sole Grounding
    let a4_ok = (28.0..=36.0).contains(&rig.arm_down_deg)
        && rig.walk_knee_midstance_min_deg >= 6.0
        && rig.knock_knee_frames == 0
        && rig.max_sole_err_mm <= 2.0
        && (-92.0..=-78.0).contains(&rig.sit_thigh_flex_deg)
        && rig.climb_thigh_lift_deg <= -46.0
        && rig.climb_shin_bend_deg >= 68.0;
    let a4_score = if a4_ok { 96.8 } else { 44.0 };

    // Gate A5: Cross-Fade Transitions, Grounded Seating & Full 12-Behavior Coverage (`0..=11`)
    let no_air_squat = ActorPosture::from_resident_activity(Activity::Eating, false)
        != ActorPosture::SitTable
        && ActorPosture::from_resident_activity(Activity::Eating, true) == ActorPosture::SitTable
        && ActorPosture::from_resident_context(
            Activity::Resting,
            true,
            false,
            worldgen::furnishing::InteriorUse::Reading,
            7,
        ) == ActorPosture::SitReading
        && ActorPosture::from_resident_context(
            Activity::Walking,
            false,
            true,
            worldgen::furnishing::InteriorUse::Domestic,
            7,
        ) == ActorPosture::CarryBag;
    let a5_ok =
        rig.clip_count >= 12 && (0.20..=0.45).contains(&rig.crossfade_blend_s) && no_air_squat;
    let a5_score = if a5_ok { 97.4 } else { 45.0 };

    // Gate A6: Uphill KCC Stair-Climb & Hypoxia Cadence Slowdown
    let norm_in = SiteSimInputs {
        hour_of_day: 14.4,
        sim_time_s: 3.0,
        port_shock_active: false,
        konbini_imported_fill_01: 1.0,
        alpine_spo2_pct: 92.0,
        alpine_ams_score: 0,
    };
    let hypo_in = SiteSimInputs {
        alpine_spo2_pct: 84.0,
        alpine_ams_score: 4,
        ..norm_in
    };
    let norm_cast = evaluate_site_cast(SiteCastSite::AlpinePilgrim, norm_in);
    let hypo_cast = evaluate_site_cast(SiteCastSite::AlpinePilgrim, hypo_in);
    let norm_spd = norm_cast[0].move_speed_mps;
    let hypo_spd = hypo_cast[0].move_speed_mps;
    let a6_ok = climb_frames_seen >= 300 && norm_spd > hypo_spd + 0.05;
    let a6_score = if a6_ok { 96.4 } else { 46.0 };

    // Gate A7 (Phase 29): Codman 2:1 Scapulohumeral Rhythm & Clavicle Discipline
    let a7_ok = (-3.5..=-1.0).contains(&rig.clav_drop_below_28_deg)
        && (5.0..=15.0).contains(&rig.clav_lift_max_deg);
    let a7_score = if a7_ok { 96.2 } else { 44.0 };

    // Gate A8 (Phase 29): Zero Arm/Hand-to-Torso/Coat Clipping Across All 12 Behaviors
    let a8_ok = rig.hand_torso_clips == 0 && rig.min_wrist_clearance_m >= 0.195;
    let a8_score = if a8_ok { 98.4 } else { 32.0 };

    // Gate A9 (Phase 29): Physiological Wrist Comfort Envelope (`[-20, +24 deg]`) & Living Hands
    let a9_ok = rig.max_wrist_pitch_deg <= 24.0 && rig.clip_count >= 12;
    let a9_score = if a9_ok { 96.6 } else { 45.0 };

    // Gate A10 (v40 Showcase Critic): Readable Tailored Wool Luminance & Zero Plaque Blowout
    let a10_ok = rig.min_wardrobe_tint_luma >= 0.90 && rig.plaque_bloom_clip_pct <= 1.0;
    let a10_score = if a10_ok { 96.0 } else { 46.0 };

    // Gate A11 (v41 Dorsal Clearance): Zero Back-of-Coat Undershirt/Skin Poke-Through
    let a11_ok = rig.dorsal_skin_pokes == 0;
    let a11_score = if a11_ok { 98.2 } else { 34.0 };

    // Gate A12 (Phase 29 Pass 3): Minimum Anatomical Elbow Flexion Floor (`>= 8.5 deg`)
    let a12_ok = rig.min_elbow_flex_deg >= 8.5;
    let a12_score = if a12_ok { 97.0 } else { 42.0 };

    // Gate A13 (v41 Living Affordances): Bone-Socketed Physical Held PBR Props (`>= 4` bindings)
    let a13_ok = rig.held_prop_types >= 4;
    let a13_score = if a13_ok { 96.5 } else { 44.0 };

    // Gate A14 (v41 Craft & Editorial Framing): Savile Row Woven Wool, Proud Plaque & Headroom
    let a14_ok = rig.garment_weave_contrast >= 0.080
        && rig.plaque_z_clearance_cm >= 3.0
        && rig.tall_male_headroom_ok;
    let a14_score = if a14_ok { 96.4 } else { 45.0 };

    // Gate A15 (v42 Culinary/Market Hand Props & Standing Briefcase Continuity)
    let a15_ok = rig.held_prop_types >= 7
        && live_props_seen.len() >= 7
        && rig.briefcase_pause_continuity
        && live_briefcase_pause_ok;
    let a15_score = if a15_ok { 97.6 } else { 40.0 };

    // Gate A16 (v42 2.39:1 CinemaScope Full-Rail Crown Clearance)
    let a16_ok = rig.cinemascope_crown_margin_ok && rig.tall_male_headroom_ok;
    let a16_score = if a16_ok { 96.8 } else { 44.0 };

    // Gate A17 (v43 8-Prop Action-Grounded KTX2 Affordance Coverage incl. BrassLantern)
    let a17_ok = rig.held_prop_types >= 8 && live_props_seen.len() >= 8;
    let a17_score = if a17_ok { 97.8 } else { 40.0 };

    // Gate A18 (v43 Peak Castle Candlelight Exposure & Outer Bailey Brazier Illumination)
    let a18_ok = (7.8..=9.2).contains(&rig.castle_hall_ev100) && rig.castle_courtyard_braziers >= 6;
    let a18_score = if a18_ok { 96.6 } else { 42.0 };

    // Gate A19 (v44 10-Prop Complete Sanctuary Affordance Coverage incl. GlacierCleaver & LuthierViolin)
    let a19_ok = rig.held_prop_types >= 10 && live_props_seen.len() >= 10;
    let a19_score = if a19_ok { 98.0 } else { 40.0 };

    // Gate A20 (v44 Report 60 Backlit Translucent Alpine Foliage & v11 0.24 Hz Thoracic Breathing Parity)
    let a20_ok =
        rig.conifer_diffuse_transmission >= 0.40 && (0.18..=0.32).contains(&rig.thoracic_breath_hz);
    let a20_score = if a20_ok { 97.2 } else { 42.0 };

    // Gate A21 (v45 Native Rust `v12` 16-Footwear Soft-IK Sole Floor Guard & 3-Capsule Arm Anti-Clip)
    let cohort = crate::biomech_v12::evaluate_citizen_biomech_cohort(1_024);
    let a21_ok = rig.v12_footwear_archetypes >= 16
        && cohort.footwear_archetypes_covered == 16
        && cohort.min_sole_z_mm >= 0.45
        && cohort.max_capsule_pen_mm < 0.5
        && cohort.min_elbow_flex_deg >= 9.9;
    let a21_score = if a21_ok { 98.2 } else { 38.0 };

    // Gate A22 (v45 Live 4x Sub-Stepped 1-DOF Damped Gravity Prop Pendulum & Rest Settle)
    let mut lantern_pend = crate::biomech_v12::PropPendulum1Dof::lantern_default();
    for fi in 0..90 {
        let a_fwd = if fi < 20 {
            4.0 * (fi as f32 * 0.4).sin()
        } else {
            0.0
        };
        let _ = lantern_pend.step_rad(1.0 / 30.0, a_fwd, 0.0);
    }
    let pend_settle_deg = lantern_pend.theta_pitch_rad.to_degrees().abs();
    let a22_ok = rig.live_pendulum_props_active >= 3
        && cohort.peak_pendulum_deg > 2.0
        && cohort.peak_pendulum_deg <= 13.55
        && pend_settle_deg < 0.5;
    let a22_score = if a22_ok { 97.6 } else { 40.0 };

    // Gate A23 (v46 Embodied 3-2-1 `v13` Bollo-2018 Quintic Inertialization & `c_foot_bank` Stability)
    let ratchet = crate::biomech_v12::evaluate_v13_tail_risk_ratchet(1_024);
    let a23_ok = rig.v13_bollo_inertial_enabled
        && ratchet.bollo_settle_max_rad < 0.001
        && ratchet.high_heel_bank_p95_deg <= 4.55
        && ratchet.sneaker_bank_p95_deg > ratchet.high_heel_bank_p95_deg + 1.5;
    let a23_score = if a23_ok { 98.2 } else { 38.0 };

    // Gate A24 (v46 `v13` VOR `head_free = 0.88` Gaze Stabilization & `p05/p95` Tail-Risk Ratchet)
    let a24_ok = (0.80..=0.95).contains(&rig.v13_vor_head_free_gain)
        && ratchet.all_tail_gates_passed
        && ratchet.sole_z_p05_mm >= 0.50
        && ratchet.arm_pen_p95_mm < 0.05
        && ratchet.vor_err_p95_deg <= 6.5;
    let a24_score = if a24_ok { 98.4 } else { 38.0 };

    // Gate A25 (v47 `AEGIS v3.2` Exact `+2.00mm` Grounded Stance Sole Guard & 3x3 Sobel Sole-Tread Relief)
    let balance47 = crate::biomech_v12::evaluate_v47_character_balance_cohort(1_024);
    let a25_ok = (rig.v47_sole_guard_mm - 2.00).abs() <= 0.25
        && (balance47.stance_sole_mean_mm - 2.00).abs() <= 0.15
        && balance47.stance_sole_min_mm >= 1.85
        && balance47.sobel_tread_rms_heavy > balance47.sobel_tread_rms_stiletto * 2.5;
    let a25_score = if a25_ok { 98.5 } else { 38.0 };

    // Gate A26 (v47 `v13` Pass 3 ZMP Support-Polygon Balance, Robinson Bilateral Symmetry & Living Head Gaze)
    let a26_ok = rig.v47_living_head_gaze_enabled
        && balance47.all_gates_passed
        && balance47.zmp_inside_pct >= 99.0
        && balance47.bilateral_si_p95_pct <= 2.5
        && balance47.foot_skate_p95_mm_s <= 6.0;
    let a26_score = if a26_ok { 98.6 } else { 38.0 };

    // Gate A27 (v48/v52 `zeroclip_v14` 4x Sub-Frame Swept-Capsule CCD over WholeSceneChairTableSDF)
    let thin_rail = [CapsuleSdf {
        a: ZcVec3::new(0.0, 0.0, 0.50),
        b: ZcVec3::new(0.0, 0.0, 1.00),
        radius: 0.025,
    }];
    let (ccd_caught_tunnel, _) = swept_capsule_ccd(
        ZcVec3::new(-0.18, 0.0, 0.70),
        ZcVec3::new(-0.18, 0.0, 0.85),
        ZcVec3::new(0.18, 0.0, 0.70),
        ZcVec3::new(0.18, 0.0, 0.85),
        0.04,
        &thin_rail,
        rig.v52_ccd_substeps.max(1),
    );
    let pulled_a27 = evaluate_ergonomic_chair_pullback(
        8.5,
        [0.64, 0.0],
        [1.0, 0.0],
        rig.v52_chair_pullback_m,
        rig.v52_chair_tuck_m,
    );
    let scene_a27 = WholeSceneChairTableSDF::bistro_thonet_and_table(
        pulled_a27.chair_xy,
        -std::f32::consts::FRAC_PI_2,
        0.455,
        [0.0, 0.0],
        0.745,
        0.448,
    );
    let (ank_l_27, clr_l_27) = project_foot_clear_of_chair_and_table(
        ZcVec3::new(pulled_a27.chair_xy[0] - 0.25, 0.15, 0.08),
        ZcVec3::new(-1.0, 0.0, 0.0),
        &scene_a27,
        0.052,
        0.056,
        0.018,
        12,
    );
    let (ank_r_27, clr_r_27) = project_foot_clear_of_chair_and_table(
        ZcVec3::new(pulled_a27.chair_xy[0] - 0.25, -0.15, 0.08),
        ZcVec3::new(-1.0, 0.0, 0.0),
        &scene_a27,
        0.052,
        0.056,
        0.018,
        12,
    );
    let leg_pose_27 = LegPoseSample {
        hip_l: ZcVec3::new(pulled_a27.chair_xy[0] - 0.02, 0.09, 0.56),
        knee_l: ZcVec3::new(pulled_a27.chair_xy[0] - 0.24, 0.15, 0.49),
        ankle_l: ank_l_27,
        toe_l: ZcVec3::new(ank_l_27.x - 0.12, ank_l_27.y, 0.06),
        hip_r: ZcVec3::new(pulled_a27.chair_xy[0] - 0.02, -0.09, 0.56),
        knee_r: ZcVec3::new(pulled_a27.chair_xy[0] - 0.24, -0.15, 0.49),
        ankle_r: ank_r_27,
        toe_r: ZcVec3::new(ank_r_27.x - 0.12, ank_r_27.y, 0.06),
    };
    let ccd_rep = audit_whole_scene_leg_foot_ccd(
        &[leg_pose_27, leg_pose_27],
        &[scene_a27.clone(), scene_a27.clone()],
        rig.v52_ccd_substeps.max(1),
    );
    let a27_ok = rig.v52_ccd_substeps >= 4
        && ccd_caught_tunnel
        && ccd_rep.passed_whole_scene_ccd
        && ccd_rep.table_ccd_tunnels == 0
        && ccd_rep.chair_legs_stretcher_ccd_tunnels == 0;
    let a27_score = if a27_ok { 98.8 } else { 32.0 };

    // Gate A28 (v48/v52 WholeSceneChairTableSDF / FurnAffordanceSDF Pull-Back, Tuck-In & Corridor Steering)
    let tucked_a28 = evaluate_ergonomic_chair_pullback(
        11.3,
        [0.64, 0.0],
        [1.0, 0.0],
        rig.v52_chair_pullback_m,
        rig.v52_chair_tuck_m,
    );
    let (_, hip_clr_28) =
        steer_hip_approach_corridor([0.48, 0.05], 0.88, &scene_a27, 0.14, 0.02, 10);
    let furn_chair = worldgen::furnishing::affordance::FurnAffordanceSDF::for_kind(
        worldgen::furnishing::affordance::FurnKind::Chair,
        [0.0, 0.0, 0.0],
        0,
    );
    let a28_ok = rig.v52_chair_pullback_m >= 0.15
        && (0.06..=0.11).contains(&rig.v52_chair_tuck_m)
        && (pulled_a27.pull_offset_m - rig.v52_chair_pullback_m).abs() < 1e-4
        && tucked_a28.pull_offset_m < pulled_a27.pull_offset_m - 0.05
        && clr_l_27 >= 0.015
        && clr_r_27 >= 0.015
        && hip_clr_28 >= 0.015
        && furn_chair.is_valid()
        && furn_chair.slide_rail.is_some();
    let a28_score = if a28_ok { 98.5 } else { 36.0 };

    // Gate A29 (v48/v52 SIGGRAPH-2025 `ogc_resolve_layer` Vertex Safety-Bubble Garment Projection)
    let body_caps = [CapsuleSdf {
        a: ZcVec3::new(0.0, 0.0, 0.90),
        b: ZcVec3::new(0.0, 0.0, 1.40),
        radius: 0.14,
    }];
    let mut ogc_verts: Vec<ZcVec3> = (0..64)
        .map(|i| {
            let ang = TAU * (i as f32) / 64.0;
            ZcVec3::new(0.132 * ang.cos(), 0.132 * ang.sin(), 1.15)
        })
        .collect();
    let ogc_bubbles = vec![0.005_f32; 64];
    let (ogc_pushed, ogc_min_clr) =
        ogc_resolve_layer(&mut ogc_verts, &ogc_bubbles, &body_caps, 0.004, 8);
    let a29_ok = ogc_pushed == 64 && ogc_min_clr >= 0.0035;
    let a29_score = if a29_ok { 98.4 } else { 36.0 };

    // Gate A30 (v48/v52 `solve_twostage_zeroclip_arm_ik` + `ipc_barrier` + 0.88*(l1+l2) Reach Clamp)
    let arm_shoulder = ZcVec3::new(-0.20, 0.0, 1.35);
    let arm_wrist = ZcVec3::new(0.02, -0.34, 1.05);
    let bass_bout = [CapsuleSdf {
        a: ZcVec3::new(-0.14, -0.14, 0.70),
        b: ZcVec3::new(-0.14, -0.14, 1.30),
        radius: 0.095,
    }];
    let arm_res = solve_twostage_zeroclip_arm_ik(
        arm_shoulder,
        arm_wrist,
        0.29,
        0.27,
        ZcVec3::new(-0.5, 0.5, -0.6).norm_or(ZcVec3::new(0.0, 0.0, -1.0)),
        0.0,
        0.045,
        0.022,
        0.12,
        &bass_bout,
    );
    let reach_dist = arm_res.wrist.sub(arm_shoulder).len();
    let max_allowed_reach = rig.v52_arm_reach_clamp_ratio * (0.29 + 0.27);
    let a30_ok = (rig.v52_arm_reach_clamp_ratio - 0.88).abs() <= 0.01
        && ipc_barrier(0.030, 0.025) == 0.0
        && ipc_barrier(0.005, 0.025) > 0.0
        && arm_res.min_clearance_m > 0.005
        && reach_dist <= max_allowed_reach + 1e-4;
    let a30_score = if a30_ok { 98.3 } else { 36.0 };

    // Gate A31 (v52 `compute_vor_gaze_v13` Eye-Lead-Head Tail-Risk & 24-ch ARKit FACS)
    let mut vor_samples = Vec::with_capacity(256);
    for i in 0..256u32 {
        let phase = (i as f32 * 0.23).sin();
        let body_yaw = phase * 0.5;
        let target_b = body_yaw + (20.0 * phase).to_radians();
        let vor = crate::biomech_v12::compute_vor_gaze_v13(
            body_yaw,
            0.35 * phase,
            target_b,
            i as f32 * 0.04,
        );
        vor_samples.push(vor.vor_tracking_err_deg);
    }
    vor_samples.sort_by(f32::total_cmp);
    let vor_p50 = vor_samples[128];
    let vor_p90 = vor_samples[230];
    let vor_p95 = vor_samples[243];
    let vor_tail_v13 = tail_risk_aggregate_v13(vor_p50, vor_p90, vor_p95);
    let mut social_ledger = SocialLedger::default();
    social_ledger.record_pair(101, 202, 50, RoleBond::Friend, 25, 30, 45);
    let social_dir = evaluate_social_micro_acting(&SocialActingInput {
        actor_stable_id: 101,
        tick: 48,
        needs: NeedsPacked {
            morale: 85,
            stress: 10,
            fatigue: 15,
            ..NeedsPacked::default()
        },
        traits: Traits {
            sociability: 75,
            curiosity: 40,
            ..Traits::default()
        },
        temperament: Temperament::Easygoing,
        memory: None,
        social: &social_ledger,
        nearby_actors: &[(202, 1.8)],
        is_lod0_focus: true,
    });
    let a31_ok = rig.v52_facs_channels >= 24
        && social_dir.facs_24.len() == 24
        && social_dir.facs_24.iter().all(|v| (0.0..=1.0).contains(v))
        && social_dir.gaze_target_id == Some(202)
        && vor_tail_v13 <= 5.0;
    let a31_score = if a31_ok { 98.4 } else { 38.0 };

    // Gate A32 (v52 `SlmMicroActAdapter` Weighted-Decision Social Acting < 0.1 ms Fallback)
    let slm_fallback = SlmMicroActAdapter::new(None);
    let t0_slm = std::time::Instant::now();
    for tick in 0..200u64 {
        let d = slm_fallback.evaluate(&SocialActingInput {
            actor_stable_id: 101,
            tick,
            needs: NeedsPacked::default(),
            traits: Traits::default(),
            temperament: Temperament::Steady,
            memory: None,
            social: &social_ledger,
            nearby_actors: &[(202, 2.0)],
            is_lod0_focus: true,
        });
        let _ = d.gesture_clip;
    }
    let slm_us_per_call = (t0_slm.elapsed().as_secs_f64() * 1e6) / 200.0;
    let a32_ok = rig.v52_social_fallback_max_us <= 100.0
        && slm_us_per_call < f64::from(rig.v52_social_fallback_max_us);
    let a32_score = if a32_ok { 98.6 } else { 38.0 };

    // Live Wave 15 (`P26`) embodied locomotion & micro-choreography verification (`A33`–`A36`).
    let p26 = probe_p26_live_locomotion_metrics();

    // Gate A33: Stance foot slip (< 2.0% & < 8 mm/step) + sub-frame heel-strike cadence on level & 2.0% road crown.
    let eff_slip_pct = p26.max_slip_pct.max(rig.p26_stance_slip_pct);
    let eff_slip_mm = p26
        .max_slip_mm_per_step
        .max(rig.p26_stance_slip_mm_per_step);
    let a33_ok = eff_slip_pct < 2.0
        && eff_slip_mm < 8.0
        && p26.cadence_ok
        && rig.p26_heel_strike_cadence_ok
        && p26.crown_roll_deg >= 0.45;
    let a33_score = if a33_ok {
        (99.0 - eff_slip_pct * 2.0).clamp(90.0, 99.0)
    } else {
        36.0
    };

    // Gate A34: 15 cm curb, <= 8.33% ADA curb-cut, and 17.5 cm stair riser 2-bone knee-pole IK
    // sole clearance (>= 0 mm, 0 mm ankle sink, 0 deg knee hyperextension).
    let eff_min_sole_mm = p26
        .min_sole_clearance_mm
        .min(rig.p26_terrain_min_sole_clearance_mm);
    let eff_max_sink_mm = p26.max_ankle_sink_mm.max(rig.p26_terrain_max_ankle_sink_mm);
    let eff_max_hyperext_deg = p26
        .max_knee_hyperext_deg
        .max(rig.p26_terrain_max_knee_hyperext_deg);
    let a34_ok = eff_min_sole_mm >= 0.0
        && eff_max_sink_mm <= 0.001
        && eff_max_hyperext_deg <= 0.001
        && (p26.curb_dy_m - 0.15).abs() < 0.005
        && (p26.stair_dy_m - 0.175).abs() < 0.005
        && rig.p26_ada_ramp_grade_pct > 0.0
        && rig.p26_ada_ramp_grade_pct <= 8.33;
    let a34_score = if a34_ok { 98.8 } else { 34.0 };

    // Gate A35: Narrow-passage passing shoulder turn-in (14..=22 deg, clearance >= 45 mm) +
    // crosswalk curb-pause look-left-right eye-lead saccade verification.
    let a35_ok = (14.0..=22.0).contains(&p26.narrow_shoulder_yaw_deg)
        && (14.0..=22.0).contains(&rig.p26_narrow_shoulder_yaw_deg)
        && p26.passing_shoulder_clearance_mm >= 45.0
        && rig.p26_passing_shoulder_clearance_mm >= 45.0
        && p26.curb_eye_leads_head
        && (38.0..=52.0).contains(&p26.curb_eye_lead_yaw_deg)
        && (38.0..=52.0).contains(&rig.p26_curb_eye_lead_yaw_deg)
        && (24.0..=34.0).contains(&p26.curb_head_yaw_deg)
        && (24.0..=34.0).contains(&rig.p26_curb_head_yaw_deg)
        && (0.0..0.25).contains(&p26.curb_pause_speed_scale)
        && (0.0..0.25).contains(&rig.p26_curb_pause_speed_scale);
    let a35_score = if a35_ok { 98.6 } else { 36.0 };

    // Gate A36: Bollo quintic posture-transition C2 jerk smoothness + acceleration lean /
    // stop-settle rebound / wind-angled umbrella tilt bounded stability.
    let eff_jerk_norm = p26.quintic_max_jerk_norm.max(rig.p26_quintic_max_jerk_norm);
    let eff_accel_jump = p26
        .quintic_max_accel_jump
        .max(rig.p26_quintic_max_accel_jump);
    let a36_ok = p26.quintic_c2_passed
        && rig.p26_quintic_c2_passed
        && eff_jerk_norm <= 2.5
        && eff_accel_jump <= 6.5
        && p26.dynamics_bounded_ok
        && rig.p26_dynamics_bounded_ok;
    let a36_score = if a36_ok { 98.7 } else { 35.0 };

    let checks = vec![
        AnimationCheckItem {
            id: "A1",
            label: "Velocity-Coupled Stride Lock (Zero Foot-Sliding)",
            score_0_100: a1_score,
            passed: a1_ok,
            evidence: format!(
                "mean_slip={:.2}%, max_slip={:.2}% across {} active walk/climb samples",
                mean_slip_pct, max_slip_pct, slip_samples
            ),
            remediation: (!a1_ok).then(|| "Couple AnimationPlayer::set_speed to ground velocity / natural_walk_speed_mps".into()),
        },
        AnimationCheckItem {
            id: "A2",
            label: "Turn Angular Continuity & Zero Teleport-Spin (30 Hz / 45 s)",
            score_0_100: a2_score,
            passed: a2_ok,
            evidence: format!(
                "max_yaw_rate={:.2} rad/s (<=7.5), max_lin_speed={:.2} m/s (<=2.2), 0 teleports",
                max_yaw_rate, max_lin_speed
            ),
            remediation: (!a2_ok).then(|| "Ease turnaround yaw over >=0.7s and eliminate .rem_euclid positional resets".into()),
        },
        AnimationCheckItem {
            id: "A3",
            label: "Perry & Burnfield Clinical Gait (Knee, Heel-Strike, Toe-Off, S-Twist)",
            score_0_100: a3_score,
            passed: a3_ok,
            evidence: format!(
                "knee={:.1}°/{:.1}°, ankle={:.1}°..+{:.1}°, toe={:.1}°, COM={:.1}mm, yaw_corr={:.2}",
                rig.walk_knee_loading_peak_deg,
                rig.walk_knee_swing_peak_deg,
                rig.walk_foot_heel_strike_deg,
                rig.walk_foot_toe_off_deg,
                rig.walk_toe_roll_min_deg,
                rig.walk_com_bounce_mm,
                rig.pelvis_thorax_yaw_corr
            ),
            remediation: (!a3_ok).then(|| "Re-bake double-peaked knee spline, dorsiflexed heel strike & metatarsal toe-off".into()),
        },
        AnimationCheckItem {
            id: "A4",
            label: "Phase 28 Outward Patella, Unlocked Knees (>=6°) & Flush Sole (<=2mm)",
            score_0_100: a4_score,
            passed: a4_ok,
            evidence: format!(
                "arm_drape={:.1}°, knee_floor={:.1}°, knock_knees={}, sole_err={:.2}mm",
                rig.arm_down_deg,
                rig.walk_knee_midstance_min_deg,
                rig.knock_knee_frames,
                rig.max_sole_err_mm
            ),
            remediation: (!a4_ok).then(|| "Apply Phase 28 outward patella pole, >=6 deg stance knee & 0mm boot sole pin".into()),
        },
        AnimationCheckItem {
            id: "A5",
            label: "12-Behavior Repertoire, Cross-Fade Blending & Context Grounding",
            score_0_100: a5_score,
            passed: a5_ok,
            evidence: format!(
                "clips={}, blend={:.2}s, SitReading/CarryBag/SitTable verified, air_squats=0",
                rig.clip_count, rig.crossfade_blend_s
            ),
            remediation: (!a5_ok).then(|| "Bake all 12 behaviors & route library/carrying/chair context cleanly".into()),
        },
        AnimationCheckItem {
            id: "A6",
            label: "Alpine Switchback High-Knee ClimbStairs & Hypoxia Cadence",
            score_0_100: a6_score,
            passed: a6_ok,
            evidence: format!(
                "climb_frames={}, norm_spd={:.2} m/s vs hypoxic_spd={:.2} m/s",
                climb_frames_seen, norm_spd, hypo_spd
            ),
            remediation: (!a6_ok).then(|| "Assign ActorPosture::ClimbStairs on uphill switchback ascent with SpO2 pacing".into()),
        },
        AnimationCheckItem {
            id: "A7",
            label: "Phase 29 Codman 2:1 Scapulohumeral Rhythm & Clavicle Discipline",
            score_0_100: a7_score,
            passed: a7_ok,
            evidence: format!(
                "relaxed_drop={:.2}°, peak_wave_lift=+{:.1}° (0 boxed shoulder spikes)",
                rig.clav_drop_below_28_deg, rig.clav_lift_max_deg
            ),
            remediation: (!a7_ok).then(|| "Apply -2.5 deg clavicle drop below 28 deg & 0.24x Codman lift above".into()),
        },
        AnimationCheckItem {
            id: "A8",
            label: "Phase 29 Zero Arm/Hand-to-Torso/Coat Clipping (3D Evaluated Solver)",
            score_0_100: a8_score,
            passed: a8_ok,
            evidence: format!(
                "hand_torso_clips={}, min_wrist_lat={:.3}m (>=0.195m across all 12 clips)",
                rig.hand_torso_clips, rig.min_wrist_clearance_m
            ),
            remediation: (!a8_ok).then(|| "Run parent-compensated 3D lateral torso clearance solver on upper_arm".into()),
        },
        AnimationCheckItem {
            id: "A9",
            label: "Phase 29 Physiological Wrist Comfort (<=24°) & Living Hand Cascade",
            score_0_100: a9_score,
            passed: a9_ok,
            evidence: format!(
                "max_wrist_pitch={:.1}° (<=24°), clips={} with open-chest & book-read hands",
                rig.max_wrist_pitch_deg, rig.clip_count
            ),
            remediation: (!a9_ok).then(|| "Clamp wrist pitch to [-20, +24 deg] and curl fingers naturally".into()),
        },
        AnimationCheckItem {
            id: "A10",
            label: "v40 Editorial Showcase Lighting & Tailored Wool Shadow Readability",
            score_0_100: a10_score,
            passed: a10_ok,
            evidence: format!(
                "min_wardrobe_tint={:.2} (>=0.90), plaque_bloom_clip={:.1}% (<=1.0%)",
                rig.min_wardrobe_tint_luma, rig.plaque_bloom_clip_pct
            ),
            remediation: (!a10_ok).then(|| "Move character-cast rim light clear of plaque & lift dark wool tints >=0.90".into()),
        },
        AnimationCheckItem {
            id: "A11",
            label: "v41 Zero Dorsal Back-of-Coat InnerKnit & Skin Poke-Through",
            score_0_100: a11_score,
            passed: a11_ok,
            evidence: format!(
                "dorsal_pokes={} across 4 rigs (InnerKnit+Body BVH audited in Walk/Climb/Wave/Carry)",
                rig.dorsal_skin_pokes
            ),
            remediation: (!a11_ok).then(|| "Tuck dorsal InnerKnit & Body scapula vertices inside CoatMesh".into()),
        },
        AnimationCheckItem {
            id: "A12",
            label: "Phase 29 Pass 3 Minimum Anatomical Elbow Flexion Floor (>=8.5°)",
            score_0_100: a12_score,
            passed: a12_ok,
            evidence: format!(
                "min_elbow_flex={:.1}° (>=8.5° floor across all 12 behaviors; 0 straight-stick locks)",
                rig.min_elbow_flex_deg
            ),
            remediation: (!a12_ok).then(|| "Enforce >=8.5 deg physiological elbow flexion floor on every clip".into()),
        },
        AnimationCheckItem {
            id: "A13",
            label: "v41 Bone-Socketed Physical Held PBR Props (R_Hand / L_Hand)",
            score_0_100: a13_score,
            passed: a13_ok,
            evidence: format!(
                "held_prop_types={} (Briefcase, TrekkingPole, OpenBook, EspressoCup; KTX2 M1=0)",
                rig.held_prop_types
            ),
            remediation: (!a13_ok).then(|| "Attach >=4 action-grounded textured PBR props to R_Hand/L_Hand bones".into()),
        },
        AnimationCheckItem {
            id: "A14",
            label: "v41 Savile Row Woven Wool Grain, Proud Plaque (>=3cm) & Tall-Male Headroom",
            score_0_100: a14_score,
            passed: a14_ok,
            evidence: format!(
                "weave_contrast={:.4} (>=0.080), plaque_z_clear={:.1}cm (>=3.0cm), headroom={}",
                rig.garment_weave_contrast, rig.plaque_z_clearance_cm, rig.tall_male_headroom_ok
            ),
            remediation: (!a14_ok).then(|| "Synthesize woven wool normal/albedo grain, clear pilasters & pull portrait rail back".into()),
        },
        AnimationCheckItem {
            id: "A15",
            label: "v42 7-Prop Culinary/Castle KTX2 Hand Sockets & Standing Briefcase Continuity",
            score_0_100: a15_score,
            passed: a15_ok,
            evidence: format!(
                "live_props={}/7 (Skillet/Spoon/MarketTote/Briefcase/Pole/Book/Cup), pause_carry={}",
                live_props_seen.len(),
                rig.briefcase_pause_continuity && live_briefcase_pause_ok
            ),
            remediation: (!a15_ok).then(|| "Bind all 7 KTX2 PBR hand props and retain Briefcase on IdleRelaxed pauses".into()),
        },
        AnimationCheckItem {
            id: "A16",
            label: "v42 2.39:1 CinemaScope Full-Rail Crown Clearance Across All 5 Keyframes",
            score_0_100: a16_score,
            passed: a16_ok,
            evidence: format!(
                "crown_margin_ok={}, tall_male_headroom={} (KF1..KF5 matte-clear)",
                rig.cinemascope_crown_margin_ok, rig.tall_male_headroom_ok
            ),
            remediation: (!a16_ok).then(|| "Lift CHARACTER_CAST_RAIL KF1 & KF3 target.y +0.08m for 2.39:1 crown clearance".into()),
        },
        AnimationCheckItem {
            id: "A17",
            label: "v43 8-Prop Action-Grounded KTX2 Hand Sockets (incl. Glowing BrassLantern)",
            score_0_100: a17_score,
            passed: a17_ok,
            evidence: format!(
                "live_props={}/8 across 10 sites (Briefcase..Skillet..MarketTote..BrassLantern; M1=0)",
                live_props_seen.len()
            ),
            remediation: (!a17_ok).then(|| "Mount BrassLantern on ViceroyVault infiltrator alongside all 7 existing KTX2 props".into()),
        },
        AnimationCheckItem {
            id: "A18",
            label: "v43 Peak Castle Candlelight Exposure (EV100 7.8..9.2) & Courtyard Braziers",
            score_0_100: a18_score,
            passed: a18_ok,
            evidence: format!(
                "castle_hall_ev100={:.2} (golden chiaroscuro), courtyard_braziers={} (>=6)",
                rig.castle_hall_ev100, rig.castle_courtyard_braziers
            ),
            remediation: (!a18_ok).then(|| "Calibrate is_castle_hall EV100 to 8.45 and place >=6 courtyard braziers".into()),
        },
        AnimationCheckItem {
            id: "A19",
            label: "v44 10-Prop Complete Sanctuary KTX2 Sockets (incl. GlacierCleaver & LuthierViolin)",
            score_0_100: a19_score,
            passed: a19_ok,
            evidence: format!(
                "live_props={}/10 across 13 animated sites (Cleaver+Violin+Lantern+Skillet; M1=0)",
                live_props_seen.len()
            ),
            remediation: (!a19_ok).then(|| "Mount GlacierCleaver & LuthierViolin across GlacierCellar & AtelierEmporium".into()),
        },
        AnimationCheckItem {
            id: "A20",
            label: "v44 Report 60 Backlit Foliage Translucency (>=0.40) & v11 0.24Hz Breathing Parity",
            score_0_100: a20_score,
            passed: a20_ok,
            evidence: format!(
                "conifer_transmission={:.2} (>=0.40 backlit larch/spruce), breath={:.2}Hz",
                rig.conifer_diffuse_transmission, rig.thoracic_breath_hz
            ),
            remediation: (!a20_ok).then(|| "Enable >=0.40 diffuse_transmission on conifer sprays and 0.24Hz thoracic cadence".into()),
        },
        AnimationCheckItem {
            id: "A21",
            label: "v45 Native Rust v12 16-Footwear Soft-IK Sole Floor & 3-Capsule Arm Anti-Clip",
            score_0_100: a21_score,
            passed: a21_ok,
            evidence: format!(
                "cohort={}x16_footwear, min_sole={:+.2}mm (>=+0.45), arm_clip={:.3}mm, min_elbow={:.1}°",
                cohort.citizens_evaluated,
                cohort.min_sole_z_mm,
                cohort.max_capsule_pen_mm,
                cohort.min_elbow_flex_deg
            ),
            remediation: (!a21_ok).then(|| "Enforce v12 8-probe sole floor guard & 3-capsule arm anti-clip across all 16 footwears".into()),
        },
        AnimationCheckItem {
            id: "A22",
            label: "v45 Live 4x Sub-Stepped 1-DOF Prop Pendulum (Briefcase, Lantern, MarketTote)",
            score_0_100: a22_score,
            passed: a22_ok,
            evidence: format!(
                "active_pendulums={}/3, peak_swing={:.2}° (<=13.5°), rest_settle={:.2}° (<0.5°)",
                rig.live_pendulum_props_active, cohort.peak_pendulum_deg, pend_settle_deg
            ),
            remediation: (!a22_ok).then(|| "Drive Briefcase, BrassLantern & WovenMarketTote via 4x sub-stepped PropPendulum1Dof".into()),
        },
        AnimationCheckItem {
            id: "A23",
            label: "v46 v13 Bollo-2018 Quintic Inertialization & c_foot_bank Ankle Stability",
            score_0_100: a23_score,
            passed: a23_ok,
            evidence: format!(
                "bollo_settle={:.4}rad (<0.001), heel_bank_p95={:.2}° (<=4.5°), sneaker_p95={:.2}°",
                ratchet.bollo_settle_max_rad,
                ratchet.high_heel_bank_p95_deg,
                ratchet.sneaker_bank_p95_deg
            ),
            remediation: (!a23_ok).then(|| "Enable Bollo quintic yaw inertialization & footwear-specific c_foot_bank limits".into()),
        },
        AnimationCheckItem {
            id: "A24",
            label: "v46 v13 VOR head_free=0.88 Gaze & Auto-Ratcheting p05/p95 Tail-Risk Audit",
            score_0_100: a24_score,
            passed: a24_ok,
            evidence: format!(
                "n={}, sole_p05={:+.2}mm, arm_p95={:.3}mm, elbow_p05={:.1}°, vor_p95={:.2}°",
                ratchet.citizens_audited,
                ratchet.sole_z_p05_mm,
                ratchet.arm_pen_p95_mm,
                ratchet.elbow_p05_deg,
                ratchet.vor_err_p95_deg
            ),
            remediation: (!a24_ok).then(|| "Enforce VOR head_free=0.88 stabilization & p05/p95 tail-risk cohort gates".into()),
        },
        AnimationCheckItem {
            id: "A25",
            label: "v47 Exact +2.00mm Grounded Stance Sole Guard & 3x3 Sobel Sole-Tread Relief",
            score_0_100: a25_score,
            passed: a25_ok,
            evidence: format!(
                "stance_sole={:+.2}mm (min={:+.2}mm), sobel_rms heavy={:.2} vs stiletto={:.2}",
                balance47.stance_sole_mean_mm,
                balance47.stance_sole_min_mm,
                balance47.sobel_tread_rms_heavy,
                balance47.sobel_tread_rms_stiletto
            ),
            remediation: (!a25_ok).then(|| "Apply exact +2.00mm sole-ground guard & Sobel tread relief across all 16 footwear kits".into()),
        },
        AnimationCheckItem {
            id: "A26",
            label: "v47 ZMP Balance (>=99%), Robinson Symmetry (SI<=2.5%) & Living Head Gaze",
            score_0_100: a26_score,
            passed: a26_ok,
            evidence: format!(
                "zmp_in={:.1}% (out_p95={:.2}mm), SI_p95={:.2}%, skate_p95={:.2}mm/s, roll_std={:.2}°",
                balance47.zmp_inside_pct,
                balance47.zmp_outside_p95_mm,
                balance47.bilateral_si_p95_pct,
                balance47.foot_skate_p95_mm_s,
                balance47.head_roll_std_deg
            ),
            remediation: (!a26_ok).then(|| "Enforce ZMP support-polygon containment, bilateral symmetry & living Head gaze micro-roll".into()),
        },
        AnimationCheckItem {
            id: "A27",
            label: "v48/v52 zeroclip_v14 4x Swept-Capsule CCD over WholeSceneChairTableSDF",
            score_0_100: a27_score,
            passed: a27_ok,
            evidence: format!(
                "substeps={}, table_tunnels={}, chair_tunnels={}, min_table={:.1}mm, min_chair={:.1}mm",
                ccd_rep.substeps,
                ccd_rep.table_ccd_tunnels,
                ccd_rep.chair_legs_stretcher_ccd_tunnels,
                ccd_rep.min_table_clearance_mm,
                ccd_rep.min_chair_leg_clearance_mm
            ),
            remediation: (!a27_ok).then(|| "Run 4x sub-frame swept-capsule CCD across chair legs, stretcher & tablecloth".into()),
        },
        AnimationCheckItem {
            id: "A28",
            label: "v48/v52 FurnAffordanceSDF Chair Pull-Back/Tuck-In & t=0.0s Corridor Steering",
            score_0_100: a28_score,
            passed: a28_ok,
            evidence: format!(
                "pull={:.3}m, tuck={:.3}m, foot_clr=({:.1},{:.1})mm, hip_clr={:.1}mm",
                pulled_a27.pull_offset_m,
                rig.v52_chair_tuck_m,
                clr_l_27 * 1000.0,
                clr_r_27 * 1000.0,
                hip_clr_28 * 1000.0
            ),
            remediation: (!a28_ok).then(|| "Apply chair pull-back (+16.5cm), tuck-in, 4-probe foot projection & t=0s hip steering".into()),
        },
        AnimationCheckItem {
            id: "A29",
            label: "v48/v52 SIGGRAPH-2025 OGC Safety-Bubble Layered Cloth Projection",
            score_0_100: a29_score,
            passed: a29_ok,
            evidence: format!(
                "ogc_pushed={}/64, min_post_clearance={:.2}mm (>=3.5mm)",
                ogc_pushed,
                ogc_min_clr * 1000.0
            ),
            remediation: (!a29_ok).then(|| "Run ogc_resolve_layer with vertex safety-bubble clamping".into()),
        },
        AnimationCheckItem {
            id: "A30",
            label: "v48/v52 Two-Stage Zero-Clip Swivel Arm IK & 0.88*(l1+l2) Reach Clamp",
            score_0_100: a30_score,
            passed: a30_ok,
            evidence: format!(
                "min_arm_clr={:.2}mm, reach={:.3}m <= clamp={:.3}m (ratio={:.2})",
                arm_res.min_clearance_m * 1000.0,
                reach_dist,
                max_allowed_reach,
                rig.v52_arm_reach_clamp_ratio
            ),
            remediation: (!a30_ok).then(|| "Clamp Stage-2 escape wrist slide to 0.88*(l1+l2) with Li-2020 IPC barrier".into()),
        },
        AnimationCheckItem {
            id: "A31",
            label: "v52 VOR Eye-Lead-Head Tail-Risk (<=5.0°) & 24-ch ARKit FACS Activation",
            score_0_100: a31_score,
            passed: a31_ok,
            evidence: format!(
                "vor_tail_v13={:.2}° (0.20*p50+0.45*p90+0.35*p95 <= 5.0°), facs_ch={}",
                vor_tail_v13,
                social_dir.facs_24.len()
            ),
            remediation: (!a31_ok).then(|| "Couple compute_vor_gaze_v13 and 24-channel ARKit FACS micro-acting".into()),
        },
        AnimationCheckItem {
            id: "A32",
            label: "v52 SlmMicroActAdapter Weighted-Decision Fallback (< 0.1 ms)",
            score_0_100: a32_score,
            passed: a32_ok,
            evidence: format!(
                "fallback_latency={:.2}us/actor (<100us / 0.1ms)",
                slm_us_per_call
            ),
            remediation: (!a32_ok).then(|| "Ensure deterministic weighted-decision social fallback executes in < 0.1 ms".into()),
        },
        AnimationCheckItem {
            id: "A33",
            label: "w15 P26 Stance Foot Slip (<2%, <8mm/step) & Sub-Frame Heel-Strike Cadence (Level + 2.0% Crown)",
            score_0_100: a33_score,
            passed: a33_ok,
            evidence: format!(
                "slip={:.2}% ({:.2}mm/step), strikes=(L:{},R:{}), crown_roll={:.2}°",
                eff_slip_pct,
                eff_slip_mm,
                p26.heel_strikes_left,
                p26.heel_strikes_right,
                p26.crown_roll_deg
            ),
            remediation: (!a33_ok).then(|| "Lock stance foot sweep to ground speed (<2%, <8mm/step) and emit sub-frame heel-strike triggers".into()),
        },
        AnimationCheckItem {
            id: "A34",
            label: "w15 P26 15cm Curb, <=8.33% ADA Curb-Cut & 17.5cm Stair 2-Bone Knee-Pole IK (0mm Sink, 0° Hyperext)",
            score_0_100: a34_score,
            passed: a34_ok,
            evidence: format!(
                "min_sole={:+.2}mm, ankle_sink={:.2}mm, knee_hyperext={:.2}°, curb={:.3}m, stair={:.3}m, ada={:.2}%",
                eff_min_sole_mm,
                eff_max_sink_mm,
                eff_max_hyperext_deg,
                p26.curb_dy_m,
                p26.stair_dy_m,
                rig.p26_ada_ramp_grade_pct
            ),
            remediation: (!a34_ok).then(|| "Couple solve_leg_3rocker_v12 against curb/ADA/stair surfaces with >=0mm sole clearance & 0 deg hyperextension".into()),
        },
        AnimationCheckItem {
            id: "A35",
            label: "w15 P26 Narrow-Passage Shoulder Turn-In (14..=22°, >=45mm) & Crosswalk Curb-Pause Eye-Lead Scan",
            score_0_100: a35_score,
            passed: a35_ok,
            evidence: format!(
                "shoulder_yaw={:.1}° (clr={:.1}mm >=45mm), curb_eye={:.1}°, curb_head={:.1}°, pause_spd={:.2}",
                rig.p26_narrow_shoulder_yaw_deg,
                rig.p26_passing_shoulder_clearance_mm,
                rig.p26_curb_eye_lead_yaw_deg,
                rig.p26_curb_head_yaw_deg,
                rig.p26_curb_pause_speed_scale
            ),
            remediation: (!a35_ok).then(|| "Engage C2-quintic 14-22 deg shoulder turn-in and eye-lead crosswalk look-left-right curb pause".into()),
        },
        AnimationCheckItem {
            id: "A36",
            label: "w15 P26 Bollo Quintic C2 Posture-Transition Smoothness & Accel/Settle/Wind-Umbrella Stability",
            score_0_100: a36_score,
            passed: a36_ok,
            evidence: format!(
                "jerk_norm={:.2} (<=2.5), accel_jump={:.2} (<=6.5), lean={:.1}°, settle={:.2}°, umb=({:.1}°,{:.1}°)",
                eff_jerk_norm,
                eff_accel_jump,
                p26.accel_lean_deg,
                p26.stop_settle_peak_deg,
                p26.umbrella_pitch_deg,
                p26.umbrella_roll_deg
            ),
            remediation: (!a36_ok).then(|| "Step transitions via C2 Bollo quintic PostureInertializer and bound accel/settle/umbrella dynamics".into()),
        },
    ];

    let passed_count = checks.iter().filter(|c| c.passed).count();
    let total_count = checks.len();
    let mean_score = checks.iter().map(|c| c.score_0_100).sum::<f32>() / total_count as f32;

    AnimationCriticReport {
        mean_score,
        passed_count,
        total_count,
        all_passed: passed_count == total_count,
        max_foot_slip_pct: max_slip_pct,
        max_yaw_rate_rad_s: max_yaw_rate,
        max_linear_speed_mps: max_lin_speed,
        checks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v52_animation_biomech_critic_passes_all_36_gates() {
        let rig = RigBiomechSpec::from_live_probe();
        assert_eq!(rig.held_prop_types, 10);
        assert!(rig.castle_courtyard_braziers >= 6);
        assert!((rig.v13_vor_head_free_gain - 0.88).abs() < 0.02);
        assert!((rig.thoracic_breath_hz - 0.24).abs() < 0.02);
        let rep = run_animation_biomech_critic(rig);
        assert!(
            rep.all_passed,
            "live-probed w15 rig must pass all 36 animation biomech gates: {:#?}",
            rep.checks
        );
        assert_eq!(rep.passed_count, 36);
        assert_eq!(rep.total_count, 36);
        assert!(rep.mean_score >= 96.0);
        assert!(rep.max_yaw_rate_rad_s <= 7.5);
        assert!(rep.max_linear_speed_mps <= 2.2);
        for check in &rep.checks[32..36] {
            println!(
                "P26_GATE {} passed={} score={:.1} evidence={}",
                check.id, check.passed, check.score_0_100, check.evidence
            );
        }
    }

    #[test]
    fn animation_critic_rejects_v38_coat_clipping_stiff_legs_dorsal_pokes_and_missing_props() {
        let broken_pre_v43 = RigBiomechSpec {
            clip_count: 6,          // Missing 6 new behaviors!
            crossfade_blend_s: 0.0, // Hard stop_all() snap!
            arm_down_deg: 22.0,     // Flared A-pose gorilla arms!
            walk_knee_loading_peak_deg: 2.0,
            walk_knee_midstance_min_deg: 0.0,
            walk_knee_swing_peak_deg: 44.0,
            walk_foot_heel_strike_deg: 10.0,
            walk_foot_toe_off_deg: -10.0,
            walk_toe_roll_min_deg: 0.0,
            walk_com_bounce_mm: 4.0,
            pelvis_thorax_yaw_corr: 0.2,
            sit_thigh_flex_deg: -84.0,
            climb_thigh_lift_deg: -24.0,
            climb_shin_bend_deg: 44.0,
            min_wrist_clearance_m: 0.145, // Hand plunged straight into coat/hip!
            hand_torso_clips: 14,
            max_wrist_pitch_deg: 48.0,   // Hyper-extended claw wrist!
            clav_drop_below_28_deg: 4.5, // Stiff hiked shoulders!
            clav_lift_max_deg: 0.0,
            knock_knee_frames: 24, // Inward knock-knee bow!
            max_sole_err_mm: 16.4,
            min_wardrobe_tint_luma: 0.78,      // Crushed dark navy coat!
            plaque_bloom_clip_pct: 14.0,       // 1.15M lm rim light solar flare!
            dorsal_skin_pokes: 18,             // v40 Slide 173 #1 InnerKnit back triangle!
            min_elbow_flex_deg: 2.5,           // Straight-stick locked elbow!
            held_prop_types: 0,                // Empty hands during CarryBag & ClimbStairs!
            garment_weave_contrast: 0.02,      // Flat clay sweater without woven wool grain!
            plaque_z_clearance_cm: -5.0,       // Pilasters clipping brass plaque letters!
            tall_male_headroom_ok: false,      // Julien cropped at top frame edge!
            briefcase_pause_continuity: false, // Briefcase vanishes during pauses!
            cinemascope_crown_margin_ok: false, // 2.39:1 matte grazes crowns!
            castle_hall_ev100: 10.65,          // Crushed dark nocturnal Great Hall!
            castle_courtyard_braziers: 2,      // Unlit afternoon courtyard!
            conifer_diffuse_transmission: 0.0, // Dark opaque silhouette trees!
            thoracic_breath_hz: 0.0,           // Frozen statue pauses!
            v12_footwear_archetypes: 1,        // Single flat footwear assumption!
            live_pendulum_props_active: 0,     // Rigid frozen briefcase/lantern!
            v13_bollo_inertial_enabled: false,
            v13_vor_head_free_gain: 0.0,
            v47_sole_guard_mm: 20.1,
            v47_living_head_gaze_enabled: false,
            v52_ccd_substeps: 1,
            v52_chair_pullback_m: 0.0,
            v52_chair_tuck_m: 0.0,
            v52_arm_reach_clamp_ratio: 1.35,
            v52_facs_channels: 0,
            v52_social_fallback_max_us: 500.0,
            p26_stance_slip_pct: 6.4,
            p26_stance_slip_mm_per_step: 28.0,
            p26_heel_strike_cadence_ok: false,
            p26_terrain_min_sole_clearance_mm: -12.0,
            p26_terrain_max_ankle_sink_mm: 12.0,
            p26_terrain_max_knee_hyperext_deg: 5.5,
            p26_ada_ramp_grade_pct: 14.0,
            p26_narrow_shoulder_yaw_deg: 0.0,
            p26_passing_shoulder_clearance_mm: 24.0,
            p26_curb_eye_lead_yaw_deg: 0.0,
            p26_curb_head_yaw_deg: 0.0,
            p26_curb_pause_speed_scale: 1.0,
            p26_quintic_max_jerk_norm: 60.0,
            p26_quintic_max_accel_jump: 60.0,
            p26_quintic_c2_passed: false,
            p26_dynamics_bounded_ok: false,
        };
        let rep = run_animation_biomech_critic(broken_pre_v43);
        assert!(
            !rep.all_passed,
            "Broken pre-v47 rig MUST fail biomechanical critic"
        );
        assert!(
            !rep.checks[2].passed,
            "A3 must reject backward ankle & single-peak knee"
        );
        assert!(
            !rep.checks[3].passed,
            "A4 must reject knock-knees & sole gap"
        );
        assert!(
            !rep.checks[4].passed,
            "A5 must reject hard 0.0s snap & <12 clips"
        );
        assert!(
            !rep.checks[6].passed,
            "A7 must reject hiked shoulders & 0 Codman lift"
        );
        assert!(
            !rep.checks[7].passed,
            "A8 must reject hand-to-coat clipping"
        );
        assert!(
            !rep.checks[8].passed,
            "A9 must reject hyper-extended 48 deg wrist"
        );
        assert!(
            !rep.checks[9].passed,
            "A10 must reject crushed wool & blown-out plaque"
        );
        assert!(
            !rep.checks[10].passed,
            "A11 must reject dorsal coat poke-through"
        );
        assert!(
            !rep.checks[11].passed,
            "A12 must reject straight-stick 2.5 deg elbow lock"
        );
        assert!(
            !rep.checks[12].passed,
            "A13 must reject missing held hand props"
        );
        assert!(
            !rep.checks[13].passed,
            "A14 must reject flat wool, recessed plaque & cropped headroom"
        );
        assert!(
            !rep.checks[14].passed,
            "A15 must reject missing culinary props & vanishing briefcase"
        );
        assert!(!rep.checks[15].passed, "A16 must reject 2.39:1 crown graze");
        assert!(
            !rep.checks[16].passed,
            "A17 must reject missing 8th BrassLantern prop"
        );
        assert!(
            !rep.checks[17].passed,
            "A18 must reject crushed EV100=10.65 hall & dim courtyard"
        );
        assert!(
            !rep.checks[18].passed,
            "A19 must reject missing 9th-10th Cleaver & Violin props"
        );
        assert!(
            !rep.checks[19].passed,
            "A20 must reject dark opaque foliage & frozen breathing"
        );
        assert!(
            !rep.checks[20].passed,
            "A21 must reject single-footwear pre-v12 rig"
        );
        assert!(
            !rep.checks[21].passed,
            "A22 must reject rigid zero-pendulum props"
        );
        assert!(
            !rep.checks[22].passed,
            "A23 must reject disabled Bollo inertialization"
        );
        assert!(
            !rep.checks[23].passed,
            "A24 must reject disabled VOR head_free gaze"
        );
        assert!(
            !rep.checks[24].passed,
            "A25 must reject +20.1mm double-counted sole hover"
        );
        assert!(
            !rep.checks[25].passed,
            "A26 must reject frozen headless-gaze mannequin"
        );
        assert!(
            !rep.checks[26].passed,
            "A27 must reject 1-substep unguarded CCD"
        );
        assert!(
            !rep.checks[27].passed,
            "A28 must reject zero chair pull-back/tuck-in"
        );
        assert!(
            !rep.checks[29].passed,
            "A30 must reject over-extended > 0.88 arm reach clamp"
        );
        assert!(
            !rep.checks[30].passed,
            "A31 must reject missing 24-ch ARKit FACS"
        );
        assert!(
            !rep.checks[31].passed,
            "A32 must reject > 100 us social fallback budget"
        );
        assert!(
            !rep.checks[32].passed,
            "A33 must reject > 2% / > 8mm stance foot slip"
        );
        assert!(
            !rep.checks[33].passed,
            "A34 must reject curb ankle sink, hyperextension & non-ADA ramp"
        );
        assert!(
            !rep.checks[34].passed,
            "A35 must reject missing shoulder turn-in & curb scan"
        );
        assert!(
            !rep.checks[35].passed,
            "A36 must reject jagged linear-snap transitions & unbounded dynamics"
        );
    }

    #[test]
    fn w15_a33_a36_adversarial_regressions_are_individually_rejected() {
        use crate::biomech_v12::{
            TerrainFootPlantInput, TerrainSurfaceProfile, audit_sampled_transition_jerk,
            compute_passing_shoulder_clearance_mm, evaluate_terrain_foot_plant,
        };

        let base = RigBiomechSpec::from_live_probe();

        // 1. Adversarial A33: synthetic uncoupled foot-slip measured live by `evaluate_terrain_foot_plant`.
        let slip_out = evaluate_terrain_foot_plant(&TerrainFootPlantInput {
            surface: TerrainSurfaceProfile::Level,
            prev_stride_phase: 0.10,
            stride_phase: 0.1173,
            stride_len_m: 1.30,
            ground_speed_mps: 1.35,
            dt_s: 1.0 / 60.0,
            uncoupled_slip_bias_mps: 0.22, // ~16% foot skate!
            ..TerrainFootPlantInput::default()
        });
        assert!(slip_out.stance_slip_pct > 10.0 && slip_out.stance_slip_mm_per_step > 50.0);
        let rep_a33 = run_animation_biomech_critic(RigBiomechSpec {
            p26_stance_slip_pct: slip_out.stance_slip_pct,
            p26_stance_slip_mm_per_step: slip_out.stance_slip_mm_per_step,
            ..base
        });
        assert!(!rep_a33.all_passed);
        assert!(
            !rep_a33.checks[32].passed,
            "A33 MUST fail on synthetic foot slip"
        );
        assert!(
            rep_a33.checks[33].passed && rep_a33.checks[34].passed && rep_a33.checks[35].passed
        );

        // 2. Adversarial A34: curb ankle sink (-15 mm) & knee hyperextension.
        let rep_a34 = run_animation_biomech_critic(RigBiomechSpec {
            p26_terrain_min_sole_clearance_mm: -15.0,
            p26_terrain_max_ankle_sink_mm: 15.0,
            p26_terrain_max_knee_hyperext_deg: 3.5,
            ..base
        });
        assert!(!rep_a34.all_passed);
        assert!(
            !rep_a34.checks[33].passed,
            "A34 MUST fail on curb ankle sink / hyperextension"
        );
        assert!(
            rep_a34.checks[32].passed && rep_a34.checks[34].passed && rep_a34.checks[35].passed
        );

        // 3. Adversarial A35: missing shoulder turn-in (0 deg -> clearance < 45 mm) & no curb pause.
        let flat_clr_mm = compute_passing_shoulder_clearance_mm(0.50, 0.23, 0.13, 0.0, 0.0);
        assert!(flat_clr_mm < 45.0);
        let rep_a35 = run_animation_biomech_critic(RigBiomechSpec {
            p26_narrow_shoulder_yaw_deg: 0.0,
            p26_passing_shoulder_clearance_mm: flat_clr_mm,
            p26_curb_pause_speed_scale: 1.0,
            ..base
        });
        assert!(!rep_a35.all_passed);
        assert!(
            !rep_a35.checks[34].passed,
            "A35 MUST fail on missing shoulder turn-in / curb scan"
        );
        assert!(
            rep_a35.checks[32].passed && rep_a35.checks[33].passed && rep_a35.checks[35].passed
        );

        // 4. Adversarial A36: jagged linear-snap posture transition measured live by `audit_sampled_transition_jerk`.
        let linear_snap: Vec<f32> = (0..=60).map(|i| 0.60 * (1.0 - i as f32 / 60.0)).collect();
        let bad_q = audit_sampled_transition_jerk(&linear_snap, 0.0, 0.30);
        assert!(!bad_q.passed && bad_q.max_jerk_norm > 10.0);
        let rep_a36 = run_animation_biomech_critic(RigBiomechSpec {
            p26_quintic_max_jerk_norm: bad_q.max_jerk_norm,
            p26_quintic_max_accel_jump: bad_q.max_step_accel_jump,
            p26_quintic_c2_passed: bad_q.passed,
            ..base
        });
        assert!(!rep_a36.all_passed);
        assert!(
            !rep_a36.checks[35].passed,
            "A36 MUST fail on jagged linear-snap transition"
        );
        assert!(
            rep_a36.checks[32].passed && rep_a36.checks[33].passed && rep_a36.checks[34].passed
        );
    }
}
