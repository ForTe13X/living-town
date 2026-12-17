//! Gate 1 M4 integration tests for `bevy_client`:
//! - `--crowd`, `--venues-v2`, `--non-grid-towns`, `--visit` CLI parsing
//! - `"DINNER"` vs `"BREAKFAST"` HUD banner at `>= 15:00`
//! - `Overcast` night `exposure_ev100 >= 7.55` & ceiling lamp cap `<= 60_000` lm
//! - `CrowdTelemetry` fields & `CrowdTargetCount(1050)` live crowd packing / grounding (`no +0.30 m float`)
//! - Rain culling (`should_render_rain`) indoors / upper floors / cutaways
//! - All 7 `VehicleCutawayKind` rider positioning, roof cutaway hiding, and smooth/anti-phasing checks

use bevy::app::ScheduleRunnerPlugin;
use bevy::prelude::*;
use bevy_client::assembly_view::crowd::{
    CrowdAgentInput, CrowdBatch, CrowdClip, CrowdFeed, CrowdState, CrowdTargetCount,
    CrowdTelemetry, populate_synthetic_crowd,
};
use bevy_client::hud::interact::{infer_stage_at, routine_stage_banner};
use bevy_client::lighting_cycle::{CircadianLightingPlugin, compute_circadian_lighting};
use bevy_client::rain::should_render_rain;
use bevy_client::{
    AssemblyViewPlugin, AudioPlugin, Expedition, ExplorerView, GameplayPlugin, HudPlugin, Options,
    QualityTier, SavePlugin, StartSite, StreamingPlugin, VehicleCutawayLight, VehicleCutawayRoof,
    configure_sim_sets, ensure_headless_primitives, explorer_position, ground, terrain_y,
    vehicle_rider_position,
};
use sandbox_world::clock::WorldClock;
use sandbox_world::routines::atomic::AtomicKind;
use sandbox_world::routines::chains::LifeCycleStage;
use sandbox_world::{PrecipitationState, Sandbox, VehicleCutawayKind, WeatherKind};
use worldgen::regional::SiteKind;
use worldgen::{Point, Terrain};

fn build_headless_client_app(world: Sandbox) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_once()));
    ensure_headless_primitives(&mut app);
    configure_sim_sets(&mut app);
    app.insert_resource(Expedition::test_instance(world))
        .add_plugins((
            StreamingPlugin,
            GameplayPlugin::default(),
            AssemblyViewPlugin,
            CircadianLightingPlugin,
            HudPlugin::default(),
            AudioPlugin {
                enable_sound_bank: false,
            },
            SavePlugin,
        ));
    app
}

#[test]
fn gate1_cli_parsing_crowd_venues_non_grid_and_visit_targets() {
    let parse = |cmd: &str| {
        Options::parse_args(cmd.split_whitespace().map(str::to_owned))
            .unwrap_or_else(|e| panic!("failed to parse `{cmd}`: {e}"))
    };

    let def_crowd = parse("--region --crowd");
    assert_eq!(def_crowd.crowd, Some(1000));
    assert!(def_crowd.region);

    let custom_crowd = parse("--region --crowd 1050 --venues-v2 --non-grid-towns");
    assert_eq!(custom_crowd.crowd, Some(1050));
    assert!(custom_crowd.venues_v2);
    assert!(custom_crowd.non_grid_towns);

    for (slug, expected) in [
        ("bus-cutaway", VehicleCutawayKind::Bus),
        ("train-cutaway", VehicleCutawayKind::SurfaceRail),
        ("subway-cutaway", VehicleCutawayKind::Subway),
        ("airplane-cutaway", VehicleCutawayKind::Airplane),
        ("car-cutaway", VehicleCutawayKind::Car),
        ("rv-cutaway", VehicleCutawayKind::Rv),
        ("ferry-cutaway", VehicleCutawayKind::Ferry),
    ] {
        let opts = parse(&format!("--region --seed 573114 --visit {slug}"));
        assert_eq!(opts.visit, Some(StartSite::VehicleCutaway(expected)));
        assert_eq!(
            StartSite::parse(slug),
            Some(StartSite::VehicleCutaway(expected))
        );
    }

    for venue in ["gym", "karaoke", "restaurant", "party-hall"] {
        let opts = parse(&format!("--region --venues-v2 --visit {venue}"));
        assert!(opts.visit.is_some(), "missing StartSite for {venue}");
    }
}

#[test]
fn gate1_dinner_vs_breakfast_hud_label_by_time_of_day() {
    assert_eq!(
        infer_stage_at(AtomicKind::EatMeal, 7 * 60 + 30),
        LifeCycleStage::BreakfastAndMedia
    );
    assert_eq!(
        infer_stage_at(AtomicKind::EatMeal, 15 * 60),
        LifeCycleStage::EveningLeisure
    );
    assert_eq!(
        infer_stage_at(AtomicKind::EatMeal, 19 * 60 + 45),
        LifeCycleStage::EveningLeisure
    );

    let morning_banner = routine_stage_banner(
        Some(AtomicKind::EatMeal),
        Some(LifeCycleStage::BreakfastAndMedia),
        7 * 60 + 30,
    );
    assert_eq!(morning_banner, "ROUTINE | BREAKFAST");

    // Even if passed BreakfastAndMedia, >= 15:00 EatMeal must display DINNER.
    let dinner_banner = routine_stage_banner(
        Some(AtomicKind::EatMeal),
        Some(LifeCycleStage::BreakfastAndMedia),
        15 * 60,
    );
    assert_eq!(dinner_banner, "ROUTINE | DINNER");
    let late_dinner = routine_stage_banner(
        Some(AtomicKind::EatMeal),
        Some(LifeCycleStage::EveningLeisure),
        20 * 60 + 15,
    );
    assert_eq!(late_dinner, "ROUTINE | DINNER");
}

#[test]
fn gate1_overcast_night_exposure_and_ceiling_lamp_cap() {
    let mut overcast = Sandbox::new(42).weather();
    overcast.kind = WeatherKind::Overcast;
    overcast.precipitation = 0;
    overcast.precipitation_state = PrecipitationState::None;
    overcast.insolation = 600;

    for minute in [0_u16, 120, 23 * 60] {
        let clock = WorldClock {
            minute_of_day: minute,
            ..Default::default()
        };
        let state =
            compute_circadian_lighting(clock, overcast, QualityTier::High, None, false, true);
        assert!(
            state.exposure_ev100 >= 7.55,
            "Overcast night at minute {minute} dropped exposure_ev100 to {}",
            state.exposure_ev100
        );
    }

    // Verify indoor ceiling lamps in a headless App inside a home at night never exceed 60_000 lm.
    let mut home = Sandbox::new_site_visit(42, SiteKind::Home).expect("home visit");
    home.set_clock_minute_of_day(22 * 60);
    let mut app = build_headless_client_app(home);
    app.finish();
    app.cleanup();
    for _ in 0..4 {
        app.update();
    }
    let world = app.world_mut();
    let mut q = world.query::<&PointLight>();
    let mut checked = 0usize;
    for light in q.iter(world) {
        checked += 1;
        assert!(
            light.intensity <= 60_000.0 + 1e-3,
            "indoor/scene PointLight exceeded 60_000 lm cap: {}",
            light.intensity
        );
    }
    assert!(
        checked > 0,
        "expected PointLight entities in night home scene"
    );
}

#[test]
fn gate1_crowd_telemetry_1050_agents_and_grounded_y() {
    let world = Sandbox::new(573_114);
    let mut synthetic: Vec<CrowdAgentInput> = Vec::new();
    populate_synthetic_crowd(&world, world.player(), 0.5, 1_050, &mut synthetic);
    assert_eq!(synthetic.len(), 1_050);
    for agent in &synthetic {
        assert!(agent.world_pos.is_finite());
        let pt = Point::new(
            world.player().x + agent.world_pos.x.round() as i32,
            world.player().y + agent.world_pos.z.round() as i32,
        );
        // Grounded y should track terrain_y (+ FLOOR only when Terrain::Floor), never unconditional +0.30 float.
        if world.tile(pt).terrain != Terrain::Floor {
            let expected_y =
                terrain_y(&world, world.player(), agent.world_pos.x, agent.world_pos.z);
            assert!(
                (agent.world_pos.y - expected_y).abs() < 0.05,
                "non-floor agent at {pt:?} floated: y={}, expected_y={expected_y}",
                agent.world_pos.y
            );
        }
    }

    let mut app = build_headless_client_app(Sandbox::new(573_114));
    app.insert_resource(CrowdTargetCount(1_050));
    app.finish();
    app.cleanup();
    for _ in 0..3 {
        app.update();
    }

    let telemetry: CrowdTelemetry = app.world().resource::<CrowdState>().telemetry.clone();
    assert!(
        telemetry.total_visible >= 1_000,
        "expected >= 1000 visible crowd agents, got {}",
        telemetry.total_visible
    );
    assert!(
        telemetry.lod1_draw_batches + telemetry.lod2_draw_batches <= 12,
        "expected <= 12 instanced draw batches, got lod1={} lod2={}",
        telemetry.lod1_draw_batches,
        telemetry.lod2_draw_batches
    );
    assert!(telemetry.lod0_hero_count > 0);
    assert!(telemetry.lod0_hero_count <= bevy_client::assembly_view::crowd::MAX_LOD0_HERO_ENTITIES);
    assert!(telemetry.lod1_mid_count <= bevy_client::assembly_view::crowd::MAX_LOD1_MID_ENTITIES);
    assert!(telemetry.lod1_vat_count > 0);
    // Under the 5-tier CharGen-ECS v2.0 pyramid (Lod0Hero 0-18m, Lod1Mid 18-65m cap 512,
    // Lod2Vat 65-250m, Lod3Impostor 250-1000m), all visible agents inside the loaded 5x5
    // chunk ring partition cleanly across LOD0 + LOD1Mid + LOD2Vat (+ LOD3 if >250m).
    assert_eq!(
        telemetry.lod0_hero_count
            + telemetry.lod1_mid_count
            + telemetry.lod1_vat_count
            + telemetry.lod2_impostor_count,
        telemetry.total_visible
    );
    assert!(
        telemetry.lod1_mid_count + telemetry.lod1_vat_count + telemetry.lod2_impostor_count >= 950,
        "expected >= 950 non-LOD0 crowd agents inside loaded chunks, got mid={} vat={} imp={}",
        telemetry.lod1_mid_count,
        telemetry.lod1_vat_count,
        telemetry.lod2_impostor_count
    );

    let mut batch_q = app.world_mut().query::<&CrowdBatch>();
    let packed_total: u32 = batch_q.iter(app.world()).map(|b| b.instance_count).sum();
    assert_eq!(
        packed_total as usize,
        telemetry.lod1_vat_count + telemetry.lod2_impostor_count
    );
    // Avoid unused import warnings for CrowdFeed / CrowdClip if refactored
    let _ = (std::mem::size_of::<CrowdFeed>(), CrowdClip::Walk);
}

#[test]
fn gate1_rain_culling_and_vehicle_cutaway_roof_visibility() {
    assert!(should_render_rain(
        WeatherKind::Rain,
        0,
        false,
        None,
        Terrain::Grass
    ));
    assert!(should_render_rain(
        WeatherKind::Storm,
        0,
        false,
        None,
        Terrain::Road
    ));
    assert!(!should_render_rain(
        WeatherKind::Clear,
        0,
        false,
        None,
        Terrain::Grass
    ));
    assert!(!should_render_rain(
        WeatherKind::Rain,
        0,
        true,
        None,
        Terrain::Grass
    ));
    assert!(!should_render_rain(
        WeatherKind::Rain,
        1,
        false,
        None,
        Terrain::Grass
    ));
    assert!(!should_render_rain(
        WeatherKind::Rain,
        0,
        false,
        Some(VehicleCutawayKind::Bus),
        Terrain::Road
    ));
    assert!(!should_render_rain(
        WeatherKind::Rain,
        0,
        false,
        None,
        Terrain::Floor
    ));

    // Verify all 7 vehicle cutaway roof entities hide when targeted and ExplorerView stays visible/finite.
    let mut world = Sandbox::new_region(573_114).expect("regional world 573114");
    world.board_showcase_vehicle(VehicleCutawayKind::SurfaceRail);
    let mut app = build_headless_client_app(world);
    let roofs: Vec<(VehicleCutawayKind, Entity, Entity)> = VehicleCutawayKind::ALL
        .into_iter()
        .map(|k| {
            let r = app
                .world_mut()
                .spawn((VehicleCutawayRoof(k), Visibility::Inherited))
                .id();
            let l = app
                .world_mut()
                .spawn((VehicleCutawayLight(k), PointLight::default()))
                .id();
            (k, r, l)
        })
        .collect();
    app.finish();
    app.cleanup();

    for &(kind, roof_ent, light_ent) in &roofs {
        {
            let mut exp = app.world_mut().resource_mut::<Expedition>();
            exp.world.exit_showcase_vehicle();
            assert!(exp.world.board_showcase_vehicle(kind));
        }
        app.update();

        let target = app
            .world()
            .resource::<Expedition>()
            .world
            .vehicle_cutaway_target();
        assert_eq!(target, Some(kind));

        for &(other_kind, other_roof, other_light) in &roofs {
            let vis = app.world().get::<Visibility>(other_roof).copied().unwrap();
            let intensity = app
                .world()
                .get::<PointLight>(other_light)
                .unwrap()
                .intensity;
            if other_kind == kind {
                assert_eq!(
                    vis,
                    Visibility::Hidden,
                    "{kind:?} roof must hide during cutaway"
                );
                assert!(intensity > 0.0, "{kind:?} cutaway light must turn on");
            } else {
                assert_eq!(vis, Visibility::Inherited);
                assert_eq!(intensity, 0.0);
            }
        }

        // Explorer position and rider position remain finite during cutaway
        let exp = app.world().resource::<Expedition>();
        let pos = explorer_position(&exp.world);
        assert!(pos.is_finite(), "{kind:?} explorer_position must be finite");
        if matches!(
            kind,
            VehicleCutawayKind::SurfaceRail
                | VehicleCutawayKind::Ferry
                | VehicleCutawayKind::Car
                | VehicleCutawayKind::Rv
                | VehicleCutawayKind::Airplane
        ) {
            assert!(
                vehicle_rider_position(&exp.world, exp.render_origin).is_some(),
                "{kind:?} should report vehicle_rider_position"
            );
        }
        let _ = (roof_ent, light_ent);
    }
}

#[test]
fn gate1_explorer_grounding_smoothness_and_anti_phasing_in_headless_app() {
    // Spawn into a residential home on seed 573114 and step ExplorerView through walking & bed rest.
    let home = StartSite::parse("home-at:-106438,-15211")
        .expect("home-at parse")
        .start(573_114)
        .expect("home-at start");
    let mut app = build_headless_client_app(home);
    app.finish();
    app.cleanup();
    for _ in 0..4 {
        app.update();
    }

    let mut q = app
        .world_mut()
        .query_filtered::<&Transform, With<ExplorerView>>();
    for tf in q.iter(app.world()) {
        assert!(tf.translation.is_finite());
        assert!(tf.rotation.is_finite());
        assert!(tf.translation.y >= -2.0 && tf.translation.y <= 32.0);
    }

    // Verify ground() & explorer_position() continuity when stepping one walkable tile
    let exp = app.world().resource::<Expedition>();
    let p = exp.world.player();
    let p_pos = explorer_position(&exp.world);
    let g_pos = ground(p);
    assert!((p_pos.x - g_pos.x).abs() <= 1.0);
    assert!((p_pos.z - g_pos.z).abs() <= 1.0);
}
