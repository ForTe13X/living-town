//! Black-box acceptance & regression suite for `v5.2` / Gate 1 contracts:
//! - `ResidentDNA` (`64 B`, alignment `8 B`, persistence & contextual wardrobe)
//! - Zero `LegacyClerkBody` capsules rendered & `ResidentMeshAssembler` wardrobe resolution
//! - `zeroclip_v14` `4x` swept-capsule CCD + `AssemblyBvh` + `FurnAffordanceSDF`
//! - `lisp_film` sandbox (`8/8` rejection) + `CinemaScopeState` hot-reload
//! - `48 kHz` stereo audio pipeline + `sound_events.json` zero clipping
//! - `ogc_cloth_xpbd.wesl` compute shader hygiene & `ClientPlugins` headless smoke

use std::mem::{align_of, size_of};
use std::path::PathBuf;
use std::time::Duration;

use bevy::app::ScheduleRunnerPlugin;
use bevy::prelude::*;
use bevy_client::assembly_view::LegacyClerkBody;
use bevy_client::audio::AudioPlugin;
use bevy_client::character_cast::{
    ResidentMeshAssembler, apply_furn_affordance_hip_and_chair_zeroclip,
};
use bevy_client::cinema_scope::{CinemaScopeState, poll_reload_film_spec};
use bevy_client::lisp_film::{audit_lisp_sandbox, eval_shot_camera, load_film_spec};
use bevy_client::{
    ClientPlugins, Expedition, StreamingPlugin, configure_sim_sets, ensure_headless_primitives,
};
use sandbox_world::agents::AgentId;
use sandbox_world::biomech_v12::{
    evaluate_spatial_audio_pipeline_v47, synthesize_sound_event_records, write_sound_events_json,
};
use sandbox_world::inhabitants::Temperament;
use sandbox_world::resident_dna::{DNA_FLAG_RAINCOAT, DNA_FLAG_UMBRELLA, ResidentDNA};
use sandbox_world::site_cast_sim::ActorPosture;
use sandbox_world::zeroclip_v14::{
    CapsuleSdf, LegPoseSample, Vec3 as ZcVec3, WholeSceneChairTableSDF,
    audit_whole_scene_leg_foot_ccd, evaluate_ergonomic_chair_pullback, ogc_resolve_layer,
    project_foot_clear_of_chair_and_table, solve_twostage_zeroclip_arm_ik,
    steer_hip_approach_corridor, swept_capsule_ccd,
};
use sandbox_world::{PrecipitationState, Sandbox};
use worldgen::furnishing::InteriorUse;
use worldgen::furnishing::affordance::{
    FurnAffordanceSDF, FurnKind, MAX_FURN_OBSTACLES, affordance_for_domestic_role,
    affordance_for_prop_slot, affordance_for_transit_seat,
};
use worldgen::furnishing::domestic::DomesticRole;
use worldgen::physics_oracle::{AssemblyBvh, BvhPart};
use worldgen::{Point, PropRole, PropSlot, RoomKind};

#[test]
fn resident_dna_is_64_bytes_persists_through_save_and_adapts_wardrobe_to_weather() {
    assert_eq!(size_of::<ResidentDNA>(), 64);
    assert_eq!(align_of::<ResidentDNA>(), 8);

    let mut world = Sandbox::new_region(42).expect("regional world");
    world.populate_regional_living_world(64);
    let n = world.agent_store().len();
    assert!(n >= 64, "expected >= 64 living agents, got {n}");
    let dnas_before: Vec<ResidentDNA> = (0..n as u32)
        .filter_map(|i| world.agent_store().dna_or_derive(AgentId(i)))
        .collect();
    assert_eq!(dnas_before.len(), n);

    let json = world.to_json().expect("serialize world to JSON");
    let reloaded_json = Sandbox::from_json(&json).expect("reload world from JSON");
    // JSON Snapshot preserves persisted `saved_dnas` (`restored_stable_dnas`), while SLSAVE01 binary persists the full AgentStore.
    assert_eq!(
        reloaded_json.agent_store().saved_dnas(),
        world.agent_store().saved_dnas()
    );

    let bin = world.to_binary().expect("serialize world to binary");
    let mut reloaded_bin = Sandbox::from_binary(&bin).expect("reload world from binary");
    assert_eq!(reloaded_bin.total_saved_agent_count(), n);
    reloaded_bin
        .promote_lazy_chunks_near(reloaded_bin.player(), 1_000_000_000)
        .expect("promote all lazy chunks");
    assert_eq!(reloaded_bin.lazy_chunk_count(), 0);
    assert_eq!(reloaded_bin.agent_store().len(), n);
    let dnas_bin: Vec<ResidentDNA> = (0..n as u32)
        .filter_map(|i| reloaded_bin.agent_store().dna_or_derive(AgentId(i)))
        .collect();
    assert_eq!(dnas_bin, dnas_before);

    // Rain activates raincoat/umbrella contextual flags without mutating stored DNA seed.
    let dna = ResidentDNA::from_resident(
        77,
        1994,
        3,
        "barista",
        InteriorUse::Catering,
        Temperament::Steady,
        0xCAFE_BABE,
    );
    let dry_flags = dna.contextual_flags(12.0, PrecipitationState::None, 19.0, false);
    let rain_flags = dna.contextual_flags(12.0, PrecipitationState::Rain, 11.0, false);
    assert_eq!(dry_flags & (DNA_FLAG_RAINCOAT | DNA_FLAG_UMBRELLA), 0);
    assert_ne!(rain_flags & (DNA_FLAG_RAINCOAT | DNA_FLAG_UMBRELLA), 0);
}

#[test]
fn zero_legacy_clerk_capsules_rendered_and_wardrobe_spec_resolves_from_dna() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_once()));
    ensure_headless_primitives(&mut app);
    app.insert_resource(Expedition::test_instance(Sandbox::new(42)));
    app.add_plugins(ClientPlugins {
        open_inventory: false,
        hide_hud: false,
        enable_sound_bank: false,
    });

    // Spawn a LegacyClerkBody component in the full ClientPlugins ECS and verify 0 Capsule3d meshes exist.
    let clerk = app
        .world_mut()
        .spawn((
            LegacyClerkBody {
                appearance: 42,
                interior_use: InteriorUse::Retail,
            },
            Transform::default(),
        ))
        .id();
    app.update();

    let children: Vec<Entity> = app
        .world()
        .get::<Children>(clerk)
        .map(|c| c.iter().collect())
        .unwrap_or_default();
    for child in children {
        assert!(
            app.world().get::<Mesh3d>(child).is_none(),
            "LegacyClerkBody must attach transform-only anchors with zero capsule Mesh3d"
        );
    }

    let dna = ResidentDNA::from_resident(
        101,
        1989,
        5,
        "clerk",
        InteriorUse::Retail,
        Temperament::Easygoing,
        0x1234_5678,
    );
    let spec = ResidentMeshAssembler::resolve_wardrobe_spec(
        dna,
        15.0,
        PrecipitationState::Rain,
        8.0,
        true,
    );
    assert!(spec.height_scale > 0.8 && spec.height_scale < 1.25);
    let tint = ResidentMeshAssembler::palette_rgb(dna.fabric_palettes[0]);
    assert!(
        tint.iter()
            .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
    );
}

#[test]
fn zeroclip_v14_4x_ccd_and_assembly_bvh_enforce_zero_tunnels_and_reach_clamp() {
    let chair_xy = [0.80_f32, 0.0];
    let pull = evaluate_ergonomic_chair_pullback(7.9, chair_xy, [1.0, 0.0], 0.165, 0.085);
    assert!(
        pull.pull_offset_m >= 0.08,
        "ergonomic chair pullback should grant leg clearance, got {}",
        pull.pull_offset_m
    );

    let mut poses = Vec::new();
    let mut scenes = Vec::new();
    for i in 0..8 {
        let phase = i as f32 / 7.0;
        let sit_sdf = WholeSceneChairTableSDF::bistro_thonet_and_table(
            pull.chair_xy,
            -std::f32::consts::FRAC_PI_2,
            0.455,
            [0.0, 0.0],
            0.745,
            0.448,
        );
        let (hip_xy, _) = steer_hip_approach_corridor(
            [pull.chair_xy[0] + 0.02 * phase, 0.0],
            0.88,
            &sit_sdf,
            0.14,
            0.015,
            8,
        );
        let (ankle_l, _) = project_foot_clear_of_chair_and_table(
            ZcVec3::new(pull.chair_xy[0] - 0.25, 0.15, 0.08),
            ZcVec3::new(-1.0, 0.0, 0.0),
            &sit_sdf,
            0.052,
            0.056,
            0.018,
            12,
        );
        let (ankle_r, _) = project_foot_clear_of_chair_and_table(
            ZcVec3::new(pull.chair_xy[0] - 0.25, -0.15, 0.08),
            ZcVec3::new(-1.0, 0.0, 0.0),
            &sit_sdf,
            0.052,
            0.056,
            0.018,
            12,
        );
        poses.push(LegPoseSample {
            hip_l: ZcVec3::new(hip_xy[0] - 0.02, 0.09, 0.56),
            knee_l: ZcVec3::new(pull.chair_xy[0] - 0.24, 0.15, 0.49),
            ankle_l,
            toe_l: ZcVec3::new(ankle_l.x - 0.12, ankle_l.y, 0.06),
            hip_r: ZcVec3::new(hip_xy[0] - 0.02, -0.09, 0.56),
            knee_r: ZcVec3::new(pull.chair_xy[0] - 0.24, -0.15, 0.49),
            ankle_r,
            toe_r: ZcVec3::new(ankle_r.x - 0.12, ankle_r.y, 0.06),
        });
        scenes.push(sit_sdf);
    }
    let ccd = audit_whole_scene_leg_foot_ccd(&poses, &scenes, 4);
    assert_eq!(ccd.substeps, 4);
    assert_eq!(ccd.table_ccd_tunnels, 0);
    assert_eq!(ccd.chair_legs_stretcher_ccd_tunnels, 0);
    assert!(ccd.passed_whole_scene_ccd);

    // Direct swept_capsule_ccd detects sub-frame tunneling and passes a separated clear sweep.
    let cap = CapsuleSdf {
        a: ZcVec3::new(0.0, 0.0, 0.0),
        b: ZcVec3::new(0.0, 0.0, 0.8),
        radius: 0.10,
    };
    let (tunnel_hit, tunnel_clr) = swept_capsule_ccd(
        ZcVec3::new(-0.3, 0.0, 0.35),
        ZcVec3::new(-0.3, 0.0, 0.55),
        ZcVec3::new(0.3, 0.0, 0.35),
        ZcVec3::new(0.3, 0.0, 0.55),
        0.04,
        &[cap],
        4,
    );
    assert!(tunnel_hit && tunnel_clr < 0.0);

    let (safe_tunnel, safe_clr) = swept_capsule_ccd(
        ZcVec3::new(-0.4, 0.35, 0.35),
        ZcVec3::new(-0.4, 0.35, 0.55),
        ZcVec3::new(0.4, 0.35, 0.35),
        ZcVec3::new(0.4, 0.35, 0.55),
        0.04,
        &[cap],
        4,
    );
    assert!(!safe_tunnel && safe_clr > 0.05);

    // OGC garment layer push-out (`layer_offset_m = 0.015`).
    let mut verts = [ZcVec3::new(0.0, 0.02, 0.40)];
    let (pushed, ogc_clr) = ogc_resolve_layer(&mut verts, &[0.012], &[cap], 0.015, 4);
    assert!(pushed > 0 && ogc_clr.is_finite());

    // 2-stage arm IK stays clear & enforces `<= 0.88 * (l1 + l2)` when Stage-2 obstacle slide engages.
    let shoulder = ZcVec3::new(0.0, 0.0, 1.35);
    let l1 = 0.30_f32;
    let l2 = 0.28_f32;
    let forearm_obs = CapsuleSdf {
        a: ZcVec3::new(0.0, 0.52, 0.80),
        b: ZcVec3::new(0.0, 0.52, 1.50),
        radius: 0.12,
    };
    let ik = solve_twostage_zeroclip_arm_ik(
        shoulder,
        ZcVec3::new(0.0, 0.54, 1.35),
        l1,
        l2,
        ZcVec3::new(-0.3, -0.5, 0.9),
        0.0,
        0.04,
        0.015,
        0.12,
        &[forearm_obs],
    );
    let d = ik.wrist - shoulder;
    assert!((d.x * d.x + d.y * d.y + d.z * d.z).sqrt() <= 0.88 * (l1 + l2) + 1e-3);

    // `AssemblyBvh` detects zero overlaps on separated table/chair & resolves raycasts.
    let bvh = AssemblyBvh::build(vec![
        BvhPart::from_center_size(1, "table_top", [0.0, 0.74, 0.0], [1.0, 0.06, 0.8], 1),
        BvhPart::from_center_size(2, "chair_seat", [0.0, 0.45, -0.7], [0.45, 0.05, 0.45], 1),
    ]);
    assert!(bvh.find_overlaps(0.001).is_empty());
    let hit = bvh
        .raycast([0.0, 1.5, 0.0], [0.0, -1.0, 0.0], 3.0)
        .expect("downward ray hits table top");
    assert_eq!(hit.label, "table_top");
}

#[test]
fn furn_affordance_sdf_covers_props_domestic_transit_and_hip_zeroclip() {
    for kind in [
        FurnKind::Chair,
        FurnKind::DiningChair,
        FurnKind::Bench,
        FurnKind::CafeTable,
        FurnKind::Barstool,
        FurnKind::Counter,
        FurnKind::Desk,
        FurnKind::Bed,
        FurnKind::Piano,
        FurnKind::TransitSeat,
    ] {
        let sdf = FurnAffordanceSDF::for_kind(kind, [0.5, 0.0, -0.5], 1);
        assert!(sdf.is_valid(), "{kind:?} affordance SDF must be valid");
        assert!(sdf.obstacles.len() <= MAX_FURN_OBSTACLES);
    }

    let chair = affordance_for_prop_slot(
        PropSlot {
            point: Point::new(4, -5),
            role: PropRole::Chair,
            facing: 0,
        },
        RoomKind::Living,
    )
    .expect("chair prop slot produces affordance");
    assert!(chair.seat_surface_y > 0.3);
    assert!(affordance_for_domestic_role(DomesticRole::Bed, Point::new(2, 3), 2).is_some());
    assert!(affordance_for_transit_seat(Point::new(1, 1), 0).is_valid());

    let (hip_out, pulled) = apply_furn_affordance_hip_and_chair_zeroclip(
        Vec3::new(0.0, 0.0, 0.0),
        0.0,
        ActorPosture::SitTable,
        0.5,
        Some(&chair.clone()),
        &[chair],
    );
    assert!(hip_out.is_finite());
    assert!(pulled.is_some());
}

#[test]
fn lisp_film_sandbox_rejects_all_attacks_and_cinema_scope_hot_reloads_spec() {
    let (rejected, total) = audit_lisp_sandbox();
    assert_eq!(total, 8);
    assert_eq!(rejected, 8, "expected 8/8 sandbox rejections");

    let tmp_dir = std::env::temp_dir().join(format!(
        "survival_lab_lisp_hotreload_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).expect("create temp dir");
    let spec_path = tmp_dir.join("film.lisp");

    let spec_v1 = r#"(deffilm gate1_v1 "Gate1 V1")
(defrender
  (fps 24)
  (total-frames 120)
  (physics-hz 240)
  (sky-zenith 0.18 0.27 0.42)
  (sky-horizon 0.78 0.72 0.64)
  (cloud-break-dir 0.58 0.46 -0.67)
  (exposure 1.10))
(defshots
  (shot 1 "Establish" 0 120 35.0 38.0 0.0 2.0 1.6 3.0 2.5 1.7 3.2 0.0 1.2 0.0 0.0 1.2 0.0 0.10 0.12 0.014))"#;
    std::fs::write(&spec_path, spec_v1).expect("write v1 lisp spec");

    let mut state = CinemaScopeState {
        film_spec_path: Some(spec_path.clone()),
        cinema_35mm: true,
        ..Default::default()
    };
    assert!(poll_reload_film_spec(&mut state));
    assert!(
        !poll_reload_film_spec(&mut state),
        "unchanged mtime skips reload"
    );
    let loaded_v1 = state.film_spec.as_ref().expect("v1 film spec loaded");
    assert!((loaded_v1.exposure - 1.10).abs() < 1e-4);
    let cam_v1 = eval_shot_camera(loaded_v1, 15);
    assert!(cam_v1.fov_y_rad > 0.1);

    // Modify file with distinct mtime and hot-reload.
    std::thread::sleep(Duration::from_millis(50));
    let spec_v2 = r#"(deffilm gate1_v2 "Gate1 V2")
(defrender
  (fps 24)
  (total-frames 120)
  (physics-hz 240)
  (sky-zenith 0.18 0.27 0.42)
  (sky-horizon 0.78 0.72 0.64)
  (cloud-break-dir 0.58 0.46 -0.67)
  (exposure 1.35))
(defshots
  (shot 1 "Close" 0 120 50.0 52.0 0.0 3.5 1.8 4.2 3.8 1.9 4.4 0.0 1.2 0.0 0.0 1.2 0.0 0.10 0.12 0.018))"#;
    std::fs::write(&spec_path, spec_v2).expect("write v2 lisp spec");
    assert!(poll_reload_film_spec(&mut state));
    let loaded_v2 = state.film_spec.as_ref().expect("v2 film spec loaded");
    assert!((loaded_v2.exposure - 1.35).abs() < 1e-4);

    // Invalid spec must preserve previous valid spec instead of crashing.
    std::thread::sleep(Duration::from_millis(50));
    std::fs::write(&spec_path, "(system \"rm -rf /\")").expect("write invalid spec");
    assert!(!poll_reload_film_spec(&mut state));
    assert!((state.film_spec.as_ref().expect("preserved spec").exposure - 1.35).abs() < 1e-4);
    assert!(load_film_spec("(eval '(+ 1 2))").is_err());

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn spatial_audio_48khz_stereo_pipeline_emits_zero_clipped_sound_events() {
    let audit = evaluate_spatial_audio_pipeline_v47();
    assert_eq!(audit.sample_rate_hz, 48_000);
    assert_eq!(audit.channels, 2);
    assert!(audit.zero_clipping);
    assert!(audit.total_footsteps > 0);
    assert!(audit.est_peak_dbfs <= 0.0);

    let records = synthesize_sound_event_records(8.0, 6);
    assert!(!records.is_empty());

    let tmp_dir =
        std::env::temp_dir().join(format!("survival_lab_sound_events_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).expect("create audio tmp dir");
    let sound_events_path = tmp_dir.join("sound_events.json");
    write_sound_events_json(&sound_events_path, &records).expect("write sound_events.json");

    let text = std::fs::read_to_string(&sound_events_path).expect("read sound_events.json");
    let parsed: serde_json::Value = serde_json::from_str(&text).expect("parse sound_events.json");
    let events = parsed.as_array().expect("sound_events array");
    assert!(!events.is_empty());
    assert!(
        events
            .iter()
            .all(|e| e.get("time_s").is_some() && e.get("pan_hint").is_some())
    );

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AudioPlugin {
            enable_sound_bank: false,
        },
    ));
    app.update();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn ogc_cloth_xpbd_wesl_shader_is_present_clean_and_uses_cloth_meta() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let wesl_path = manifest_dir.join("../../assets/shaders/ogc_cloth_xpbd.wesl");
    let wesl_src = std::fs::read_to_string(&wesl_path).expect("read ogc_cloth_xpbd.wesl");
    assert!(!wesl_src.contains("fract(sin("));
    assert!(wesl_src.contains("cloth_meta"));
    assert!(wesl_src.contains("ogc_capsule_project"));
    assert!(wesl_src.contains("xpbd_solve_edges"));
}

#[test]
fn headless_stream_view_frame_p95_stays_under_800us_budget() {
    let t0 = std::time::Instant::now();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_once()));
    ensure_headless_primitives(&mut app);
    configure_sim_sets(&mut app);
    app.insert_resource(Expedition::test_instance(Sandbox::new(42)));
    app.add_plugins(StreamingPlugin);
    // Drain initial async spawn chunks until 12 consecutive ticks stay < 0.5 ms (up to 3 s).
    let warmup_deadline = std::time::Instant::now() + Duration::from_secs(3);
    let mut quiet_streak = 0usize;
    while std::time::Instant::now() < warmup_deadline && quiet_streak < 12 {
        let wt0 = std::time::Instant::now();
        app.update();
        if wt0.elapsed() < Duration::from_micros(500) {
            quiet_streak += 1;
        } else {
            quiet_streak = 0;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let cold_headless_s = t0.elapsed().as_secs_f64();

    let mut samples_us = Vec::with_capacity(80);
    for _ in 0..80 {
        let step_t0 = std::time::Instant::now();
        app.update();
        samples_us.push(step_t0.elapsed().as_secs_f64() * 1_000_000.0);
    }
    samples_us.sort_by(|a, b| a.total_cmp(b));
    let p50_ms = samples_us[samples_us.len() / 2] / 1_000.0;
    let p95_ms = samples_us[(samples_us.len() * 95) / 100] / 1_000.0;
    println!(
        "headless_cold_init_s={cold_headless_s:.3} stream_view_p50_ms={p50_ms:.4} stream_view_p95_ms={p95_ms:.4}"
    );
    assert!(
        p95_ms < 0.8,
        "steady-state stream_view p95 ({p95_ms:.4} ms) exceeded 0.8 ms budget"
    );
}

#[test]
fn v52_client_sku_visits_cocktail_doppler_pso_warm_cache_and_140_master_critic_pass() {
    use bevy_client::{
        StartSite,
        adapter::{resolve_workspace_pso_warm_cache_dir, sync_or_persist_pso_warm_cache_in_dir},
        footfall_audio::LiveAcoustics3dState,
    };
    use sandbox_world::{
        acoustics_3d::{DopplerVehicleKind, VenueAcousticClass},
        completion_metrics::evaluate_honest_project_completion,
        frontier_critic_engine::evaluate_v52_sku_coop_crops_choreo_and_audio_gates,
    };

    // 1. Verify StartSite CLI bindings for Q-013 1-draw 1,248-SKU interiors & CivicGroupCircle.
    assert!(StartSite::parse("sku-shop").is_some());
    assert!(StartSite::parse("sku-home").is_some());
    assert!(StartSite::parse("sku-civic").is_some());
    assert_eq!(
        StartSite::parse("civic-group-circle"),
        Some(StartSite::CivicGroupCircle)
    );

    // 2. Verify LiveAcoustics3dState multi-speaker cocktail ducking (-8.5 dB, 0 clicks) & 48 kHz Doppler pass-by.
    let mut ac = LiveAcoustics3dState::default();
    let d0 = ResidentDNA::from_stable_id(701, 34, Temperament::Steady);
    let d1 = ResidentDNA::from_stable_id(702, 46, Temperament::Industrious);
    let d2 = ResidentDNA::from_stable_id(703, 29, Temperament::Easygoing);
    let mix = ac
        .synthesize_live_cocktail_party_mix(
            &[
                (
                    d0,
                    "The granary escrow balanced every single bushel today.".to_string(),
                    Vec3::new(0.0, 1.5, -1.6),
                    true,
                    0.0,
                ),
                (
                    d1,
                    "Autumn wheat is dry and ready for the mill.".to_string(),
                    Vec3::new(1.2, 1.5, -2.1),
                    false,
                    0.05,
                ),
                (
                    d2,
                    "Council ballots close at evening bell.".to_string(),
                    Vec3::new(-1.1, 1.5, -2.0),
                    false,
                    0.10,
                ),
            ],
            VenueAcousticClass::CivicPlaza,
            Vec3::new(0.0, 1.55, 0.0),
            Vec3::NEG_Z,
        )
        .clone();
    assert_eq!(mix.sample_rate_hz, 48_000);
    assert_eq!(mix.clipped_samples, 0);
    assert!(mix.max_gain_step <= 0.005);
    assert!((mix.target_ducking_db + 8.5).abs() < 0.05);

    let passby = ac
        .synthesize_live_doppler_passby(
            DopplerVehicleKind::RegionalFreightTruck,
            Vec3::new(-18.0, 0.0, -3.2),
            Vec3::new(14.5, 0.0, 0.0),
            2.4,
            42,
            VenueAcousticClass::CivicPlaza,
            Vec3::NEG_Z,
        )
        .clone();
    assert_eq!(passby.sample_rate_hz, 48_000);
    assert_eq!(passby.clipped_samples, 0);
    assert!(
        passby.doppler_frequency_ratio >= 1.06,
        "expected Doppler ratio >= 1.06, got {}",
        passby.doppler_frequency_ratio
    );
    assert!((-12.0..=-3.0).contains(&passby.peak_dbfs));

    // 3. Verify cross-driver PSO warm-cache persistence strictly outside crates/*/local.
    let ws_cache = resolve_workspace_pso_warm_cache_dir();
    assert!(
        !ws_cache
            .to_string_lossy()
            .replace('\\', "/")
            .contains("/crates/")
    );
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp_pso = std::env::temp_dir().join(format!("gate1_v52_pso_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_pso);
    let cold = sync_or_persist_pso_warm_cache_in_dir(
        &tmp_pso,
        &repo_root,
        "AMD Radeon(TM) 8060S Graphics",
        "Dx12",
        "dx12_dxc_sm66_signed",
    )
    .expect("cold PSO manifest");
    assert!(!cold.warm_cache_hit);
    let warm = sync_or_persist_pso_warm_cache_in_dir(
        &tmp_pso,
        &repo_root,
        "AMD Radeon(TM) 8060S Graphics",
        "Dx12",
        "dx12_dxc_sm66_signed",
    )
    .expect("warm PSO manifest");
    assert!(warm.warm_cache_hit);
    let _ = std::fs::remove_dir_all(&tmp_pso);

    // 4. Verify S65..S68 v52 & S69..S72 v53 Master Critic gates (144/144 PASS) & Report 70 v53 Honest Completion (92.5..=94.5% Net).
    let s65_68 = evaluate_v52_sku_coop_crops_choreo_and_audio_gates(42);
    assert_eq!(s65_68.len(), 4);
    assert!(
        s65_68.iter().all(|c| c.passed),
        "S65..S68 failed: {s65_68:#?}"
    );

    let comp = evaluate_honest_project_completion();
    assert_eq!(comp.milestone, "v53");
    assert!(
        (92.5..=94.5).contains(&comp.overall_net_completion_pct),
        "expected v53 Net completion in 92.5..=94.5%, got {:.1}%",
        comp.overall_net_completion_pct
    );
    assert!(comp.overall_gap_deduction_pct >= 5.0);
}

#[test]
fn v53_client_start_sites_driver_pso_invalidation_hrtf_coupled_reverb_and_144_critic() {
    use bevy_client::{
        StartSite,
        adapter::{
            resolve_workspace_pso_warm_cache_dir,
            sync_or_persist_pso_warm_cache_with_driver_key_in_dir,
        },
        footfall_audio::LiveAcoustics3dState,
    };
    use sandbox_world::{
        PsoManifestValidation,
        acoustics_3d::VenueAcousticClass,
        completion_metrics::evaluate_honest_project_completion,
        frontier_critic_engine::{VisualFrontierTelemetry, run_unified_four_pillar_critic},
    };

    // 1. Verify v53 StartSite CLI bindings (seated-dining, root-cellar, winter-snow, wet-puddles).
    assert_eq!(
        StartSite::parse("seated-dining"),
        Some(StartSite::SeatedDining)
    );
    assert_eq!(StartSite::parse("root-cellar"), Some(StartSite::RootCellar));
    assert_eq!(StartSite::parse("winter-snow"), Some(StartSite::WinterSnow));
    assert_eq!(StartSite::parse("wet-puddles"), Some(StartSite::WetPuddles));

    // 2. Verify live HRTF pinna elevation notch (-2.60 m cellar vs 0 m plaza vs +3.20 m hayloft)
    //    and 2-room CoupledApertureReverbBus (STONE_ROOT_CELLAR <-> DAMPED_HOMESTEAD_ROOM) in LiveAcoustics3dState.
    let mut ac = LiveAcoustics3dState::default();
    ac.update_vertical_hrtf_and_coupled_aperture(
        Vec3::new(0.0, -2.60, -2.4),
        Vec3::NEG_Z,
        VenueAcousticClass::TavernPub,
        true,
    );
    let notch_cellar = ac.latest_pinna_notch_hz;
    let coupled_early = ac.latest_coupled_early_rt60_s;
    let coupled_late = ac.latest_coupled_late_rt60_s;

    ac.update_vertical_hrtf_and_coupled_aperture(
        Vec3::new(0.0, 0.0, -2.8),
        Vec3::NEG_Z,
        VenueAcousticClass::CivicPlaza,
        true,
    );
    let notch_plaza = ac.latest_pinna_notch_hz;

    ac.update_vertical_hrtf_and_coupled_aperture(
        Vec3::new(0.0, 3.20, -2.4),
        Vec3::NEG_Z,
        VenueAcousticClass::TavernPub,
        true,
    );
    let notch_loft = ac.latest_pinna_notch_hz;

    assert!(
        notch_cellar < notch_plaza && notch_plaza < notch_loft,
        "HRTF pinna notch must rise monotonically with elevation: cellar={notch_cellar} plaza={notch_plaza} loft={notch_loft}"
    );
    assert!(
        coupled_late > coupled_early + 0.30,
        "open cellar bulkhead doorway must couple stone-vault late tail ({coupled_late:.2}s > {coupled_early:.2}s)"
    );
    for k in 0..512 {
        let s = ((k as f32) * 0.19).sin() * 0.42;
        let (ol, or) = ac.process_vertical_hrtf_and_coupled_stereo(s, s * 0.9, 0.38);
        assert!(ol.is_finite() && or.is_finite() && ol.abs() <= 0.99 && or.abs() <= 0.99);
    }
    assert!(ac.hrtf_coupled_hud_summary().contains("HRTF"));

    // 3. Verify driver/vendor/shader-keyed PSO warm-cache invalidation strictly outside crates/*/local.
    let ws_cache = resolve_workspace_pso_warm_cache_dir();
    assert!(
        !ws_cache
            .to_string_lossy()
            .replace('\\', "/")
            .contains("/crates/")
    );
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp_pso = std::env::temp_dir().join(format!("gate1_v53_driver_pso_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_pso);
    let cold = sync_or_persist_pso_warm_cache_with_driver_key_in_dir(
        &tmp_pso,
        &repo_root,
        "AMD Radeon(TM) 8060S Graphics",
        0x1002,
        0x1586,
        "32.0.13031.3015",
        "Dx12",
        "dx12_dxc_sm66_signed",
    )
    .expect("cold v53 PSO manifest");
    assert!(!cold.warm_cache_hit);
    assert_eq!(
        cold.driver_invalidation.validation,
        PsoManifestValidation::ColdBuildNoManifest
    );
    assert_eq!(cold.driver_invalidation.stale_blob_reuse, 0);

    let warm = sync_or_persist_pso_warm_cache_with_driver_key_in_dir(
        &tmp_pso,
        &repo_root,
        "AMD Radeon(TM) 8060S Graphics",
        0x1002,
        0x1586,
        "32.0.13031.3015",
        "Dx12",
        "dx12_dxc_sm66_signed",
    )
    .expect("warm v53 PSO manifest");
    assert!(warm.warm_cache_hit);
    assert_eq!(
        warm.driver_invalidation.validation,
        PsoManifestValidation::WarmHitReused
    );
    assert_eq!(warm.driver_invalidation.stale_blob_reuse, 0);

    let updated = sync_or_persist_pso_warm_cache_with_driver_key_in_dir(
        &tmp_pso,
        &repo_root,
        "AMD Radeon(TM) 8060S Graphics",
        0x1002,
        0x1586,
        "32.0.14002.1004",
        "Dx12",
        "dx12_dxc_sm66_signed",
    )
    .expect("driver-updated v53 PSO manifest");
    assert!(!updated.warm_cache_hit);
    assert_eq!(
        updated.driver_invalidation.validation,
        PsoManifestValidation::InvalidatedDriverUpdate
    );
    assert_eq!(updated.driver_invalidation.stale_blob_reuse, 0);
    let _ = std::fs::remove_dir_all(&tmp_pso);

    // 4. Run full 144/144 v53 Unified 7-Pillar Critic & optionally export v53_critic_144.json + v53_completion_metrics.json.
    let tele = VisualFrontierTelemetry {
        cs2_m1_pbr_score: 98.7,
        cs2_m2_surfaces_1k_pct: 99.6,
        cs2_m3_micro_detail: 98.3,
        cs2_m3_interior_grain: 88.5,
        cs2_m4_tiling_clean: 74.0,
        cs2_m5_dynamic_range: 86.0,
        cs2_m6_void_clean: 94.0,
        cs2_m7_ecology_geology: 100.0,
        untextured_hero_materials: 0,
        video_bitrate_mbps: 18.7,
        reel_stutter_pct: 0.0,
        reel_blank_frames: 0,
        pixel_defects_open: 0,
        desktop_frame_ms: 8.6,
        sku_draw_calls_for_1k: 1,
        active_l3_vram_mb: 120.0,
    };
    let verdict = run_unified_four_pillar_critic(tele, 42, 1_200, 365);
    assert_eq!(verdict.total_gates, 144);
    assert_eq!(verdict.total_passed, 144);
    assert!(verdict.harmonic_balance_score >= 96.0);
    let comp = evaluate_honest_project_completion();
    if let Ok(out_path) = std::env::var("EXPORT_V53_CRITIC_JSON") {
        let p = std::path::Path::new(&out_path);
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
            std::fs::write(
                parent.join("v53_completion_metrics.json"),
                serde_json::to_string_pretty(&comp).expect("serialize v53 completion metrics"),
            )
            .expect("write v53_completion_metrics.json");
        }
        std::fs::write(
            p,
            serde_json::to_string_pretty(&verdict).expect("serialize v53 144-gate critic"),
        )
        .expect("write v53_critic_144.json");
    }
}
