//! Gate 2 Challenger Shard 2 empirical probes (`CharGen-ECS v2.0`, WGPU OGC cloth, SLM fallback).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use bevy::app::ScheduleRunnerPlugin;
use bevy::prelude::*;
use bevy::shader::{Shader, ShaderCache, ShaderCacheSource};
use bevy_client::{
    ClientPlugins, Expedition,
    assembly_view::{
        LegacyClerkBody,
        crowd::{
            CrowdAgentInput, CrowdBatch, CrowdClip, CrowdFeed, CrowdState, MAX_LOD0_HERO_ENTITIES,
            MAX_LOD1_MID_ENTITIES, MAX_SKELETAL_RIG_SPAWNS_PER_FRAME, MAX_VISIBLE_CROWD_INSTANCES,
        },
    },
    character_cast::ResidentMeshAssembler,
    ensure_headless_primitives,
};
use sandbox_world::{
    PrecipitationState, Sandbox,
    ai::{
        social_acting::{SlmMicroActAdapter, SocialActingInput, evaluate_social_micro_acting},
        traits::Traits,
    },
    inhabitants::Temperament,
    needs::NeedsPacked,
    relations::SocialLedger,
    resident_dna::ResidentDNA,
};
use worldgen::furnishing::InteriorUse;

#[test]
fn probe_ogc_shaders_hygiene_and_wesl_compilation() {
    let xpbd_src = include_str!("../../../assets/shaders/ogc_cloth_xpbd.wesl");
    let garment_src = include_str!("../src/assembly_view/inhabited/ogc_garment.wesl");
    let vat_src = include_str!("../../../assets/shaders/crowd_vat.wesl");

    for (name, src) in [
        ("ogc_cloth_xpbd.wesl", xpbd_src),
        ("ogc_garment.wesl", garment_src),
        ("crowd_vat.wesl", vat_src),
    ] {
        assert!(
            !src.contains("fract(sin(") && !src.contains("fract (sin"),
            "{name} must contain 0 fract(sin()) calls"
        );
        assert_eq!(
            src.matches('{').count(),
            src.matches('}').count(),
            "{name} brace mismatch"
        );
        assert_eq!(
            src.matches('(').count(),
            src.matches(')').count(),
            "{name} paren mismatch"
        );
    }

    // Compile ogc_cloth_xpbd.wesl directly through Bevy's WESL -> WGSL ShaderCache
    let mut cache: ShaderCache<String, ()> = ShaderCache::new((), |_, source, _| match source {
        ShaderCacheSource::Wgsl(wgsl) => Ok(wgsl),
        _ => Err(bevy::shader::ShaderCacheError::CreateShaderModule(
            "expected wgsl output".into(),
        )),
    });
    let id = AssetId::Uuid {
        uuid: bevy::asset::uuid::Uuid::from_u128(0xC4A1_1E00_0052),
    };
    cache.set_shader(
        id,
        Shader::from_wesl(xpbd_src, "shaders/ogc_cloth_xpbd.wesl"),
    );
    let wgsl = cache
        .get(0, id, &[])
        .expect("ogc_cloth_xpbd.wesl must compile cleanly");
    assert!(wgsl.contains("verlet_predict"));
    assert!(wgsl.contains("xpbd_solve_edges"));
    assert!(wgsl.contains("ogc_capsule_project"));

    // Verify ogc_garment.wesl declares valid OgcGarmentMaterial bindings & prepass/forward paths
    assert!(garment_src.contains("@binding(100)"));
    assert!(garment_src.contains("@binding(101)"));
    assert!(garment_src.contains("PREPASS_PIPELINE"));
    assert!(garment_src.contains("SKINNED"));
}

#[test]
fn probe_resident_dna_and_modular_wardrobe_assembler_bounds() {
    assert_eq!(std::mem::size_of::<ResidentDNA>(), 64);
    for i in 0..128u64 {
        let dna = ResidentDNA::from_resident(
            1000 + i,
            1960 + (i % 45) as u16,
            (i % 12) as u8,
            "Clerk",
            InteriorUse::Retail,
            Temperament::Steady,
            i,
        );
        let spec = ResidentMeshAssembler::resolve_wardrobe_spec(
            dna,
            14.0,
            PrecipitationState::None,
            12.0,
            i % 2 == 0,
        );
        assert!(spec.inner_top_mesh_idx < 36);
        assert!(spec.bottom_mesh_idx < 36);
        if let Some(outer) = spec.outer_layer_mesh_idx {
            assert!(outer < 36);
        }
        assert!((36..84).contains(&spec.hair_mesh_idx));
        assert!((84..100).contains(&spec.footwear_mesh_idx));
    }
}

#[test]
fn probe_five_tier_crowd_4000_plus_and_zero_legacy_clerk_capsules() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_once()));
    ensure_headless_primitives(&mut app);
    app.insert_resource(Expedition::test_instance(Sandbox::new(42)))
        .add_plugins(ClientPlugins {
            open_inventory: false,
            hide_hud: false,
            enable_sound_bank: false,
        });
    app.finish();
    app.cleanup();

    // Populate 6,000 agents spanning all 5 LOD tiers (including > 4,000 VAT citizens)
    // Feed positions share the player's rebased render frame. The chunk
    // origin can be tens of metres from the centre of the distance bands.
    let focus = bevy_client::assembly_view::crowd::focus_for(app.world().resource::<Expedition>());
    let mut agents = Vec::with_capacity(6_000);
    for i in 0..6_000usize {
        let radius = if i < 40 {
            2.0 + (i as f32) * 0.35 // LOD0Hero (0..18m)
        } else if i < 600 {
            20.0 + ((i - 40) as f32) * 0.08 // LOD1Mid (18..65m)
        } else if i < 5_000 {
            70.0 + ((i - 600) as f32) * 0.04 // LOD2Vat (65..250m) -> >4,000 VAT!
        } else if i < 5_700 {
            270.0 + ((i - 5_000) as f32) * 0.9 // LOD3Impostor (250..1000m)
        } else {
            1_200.0 + ((i - 5_700) as f32) * 5.0 // LOD4Macro (>1000m)
        };
        let ang = (i as f32) * 0.271_828;
        agents.push(CrowdAgentInput {
            id: 50_000 + i as u64,
            world_pos: focus + Vec3::new(ang.cos() * radius, 0.0, ang.sin() * radius),
            yaw: ang,
            clip: CrowdClip::ALL[i % CrowdClip::ALL.len()],
            clip_time: (i as f32) * 0.015,
            prev_clip: None,
            clip_blend: 0.0,
            height_scale: 1.0,
            palette_packed: [0xffe0_c4a8, 0xff3b_7675, 0xff36_444b, 0xff41_332a],
            flags: 0,
            ..Default::default()
        });
    }
    app.world_mut().resource_mut::<CrowdFeed>().agents = agents;
    // Runtime streams a bounded number of skeletal rigs per frame. Every
    // citizen awaiting a rig must still be visible in an instanced batch.
    let capacity = MAX_LOD0_HERO_ENTITIES + MAX_LOD1_MID_ENTITIES;
    let mut previous = 0;
    for frame in 1..=capacity.div_ceil(MAX_SKELETAL_RIG_SPAWNS_PER_FRAME) {
        app.update();
        let t = &app.world().resource::<CrowdState>().telemetry;
        let rigs = t.lod0_hero_count + t.lod1_mid_count;
        assert_eq!(
            rigs,
            (previous + MAX_SKELETAL_RIG_SPAWNS_PER_FRAME).min(capacity),
            "rig budget at frame {frame}"
        );
        assert_eq!(
            rigs + t.lod1_vat_count + t.lod2_impostor_count,
            t.total_visible,
            "visible population at frame {frame}"
        );
        previous = rigs;
    }

    let world = app.world_mut();
    let telemetry = world.resource::<CrowdState>().telemetry.clone();
    assert!(telemetry.total_visible <= MAX_VISIBLE_CROWD_INSTANCES);
    assert_eq!(telemetry.lod0_hero_count, MAX_LOD0_HERO_ENTITIES);
    assert_eq!(telemetry.lod1_mid_count, MAX_LOD1_MID_ENTITIES);
    assert!(
        telemetry.lod1_vat_count >= 4_000,
        "expected >= 4,000 VAT instances, got {}",
        telemetry.lod1_vat_count
    );
    assert_eq!(telemetry.lod4_macro_count, 300);
    let draw_batches = telemetry.lod1_draw_batches + telemetry.lod2_draw_batches;
    assert!(
        draw_batches <= 12,
        "expected <= 12 GPU crowd draw batches, got {draw_batches}"
    );

    let mut q_batch = world.query::<&CrowdBatch>();
    let gpu_instance_sum: u32 = q_batch.iter(world).map(|b| b.instance_count).sum();
    assert_eq!(
        gpu_instance_sum as usize,
        telemetry.lod1_vat_count + telemetry.lod2_impostor_count
    );

    // Verify 0 LegacyClerkBody entities or their children carry Mesh3d capsule meshes!
    let mut q_legacy =
        world.query::<(Entity, &LegacyClerkBody, Option<&Mesh3d>, Option<&Children>)>();
    let mut legacy_with_mesh = 0usize;
    let mut q_mesh = world.query::<&Mesh3d>();
    for (_ent, _tag, mesh_opt, children_opt) in q_legacy.iter(world) {
        if mesh_opt.is_some() {
            legacy_with_mesh += 1;
        }
        if let Some(children) = children_opt {
            for child in children.iter() {
                if q_mesh.get(world, child).is_ok() {
                    legacy_with_mesh += 1;
                }
            }
        }
    }
    assert_eq!(
        legacy_with_mesh, 0,
        "0 LegacyClerkBody capsule meshes may be spawned/rendered"
    );
}

#[test]
fn probe_slm_adapter_unreachable_port_fallback_under_100_us() {
    let adapter =
        SlmMicroActAdapter::new(Some("http://127.0.0.1:59998/v1/chat/completions".into()));
    let social = SocialLedger::default();
    let traits = Traits::default();
    let needs = NeedsPacked::default();

    let t0 = Instant::now();
    for tick in 0..200u64 {
        let input = SocialActingInput {
            actor_stable_id: 777 + (tick % 4),
            tick,
            needs,
            traits,
            temperament: Temperament::Easygoing,
            memory: None,
            social: &social,
            nearby_actors: &[(888, 1.5)],
            is_lod0_focus: true,
        };
        let got = adapter.evaluate(&input);
        assert_eq!(got, evaluate_social_micro_acting(&input));
    }
    let avg_us = t0.elapsed().as_secs_f64() * 1e6 / 200.0;
    assert!(
        avg_us < 100.0,
        "unreachable SLM fallback averaged {avg_us:.2} us (>= 100 us)"
    );
}

#[test]
fn probe_slm_adapter_http_roundtrip_parses_fenced_qwen_response_and_updates_directive() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let port = listener.local_addr().expect("local_addr").port();

    // Serve the exact OpenAI HTTP payload emitted by live llama-server.exe + qwen2.5-0.5b-instruct-q4_k_m.gguf
    let server = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut req_buf = [0u8; 4096];
            let _ = stream.read(&mut req_buf);
            let body = r#"{"choices":[{"finish_reason":"stop","index":0,"message":{"role":"assistant","content":"```json\n{\n  \"smile\": \"40\",\n  \"brow_up\": \"0\",\n  \"gesture_clip\": \"0\",\n  \"utterance_tag\": \"40\"\n}\n```"}}],"object":"chat.completion"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    let url = format!("http://127.0.0.1:{port}/v1/chat/completions");
    let adapter = SlmMicroActAdapter::new(Some(url));
    let social = SocialLedger::default();
    let traits = Traits::default();
    let needs = NeedsPacked {
        morale: 40,
        stress: 30,
        fatigue: 20,
        ..NeedsPacked::default()
    };

    let mut input = SocialActingInput {
        actor_stable_id: 101,
        tick: 10,
        needs,
        traits,
        temperament: Temperament::Steady,
        memory: None,
        social: &social,
        nearby_actors: &[],
        is_lod0_focus: true,
    };

    let baseline = evaluate_social_micro_acting(&input);
    let t0 = Instant::now();
    let first = adapter.evaluate(&input);
    assert!(t0.elapsed() < Duration::from_millis(5));
    assert_eq!(first, baseline);

    input.tick = 11;
    let poll_deadline = Instant::now() + Duration::from_secs(2);
    let mut live_updated = None;
    while Instant::now() < poll_deadline {
        let cur = adapter.evaluate(&input);
        if cur != baseline {
            live_updated = Some(cur);
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = server.join();

    let updated = live_updated.expect("SlmMicroActAdapter must parse fenced/stringified HTTP JSON");
    assert!((updated.facs_24[8] - 1.0).abs() < 1e-5);
    assert!((updated.facs_24[9] - 1.0).abs() < 1e-5);
    assert_eq!(updated.utterance_tag, 40);
}

#[test]
fn probe_v52_rural_glbs_group_circle_micro_wrinkles_and_day_of_year_cli() {
    use bevy_client::{
        Options,
        assembly_view::{effective_crop_day_of_year, set_crop_day_of_year_override},
    };
    use sandbox_world::{
        ai::social_acting::evaluate_facs_micro_wrinkle_zones_4,
        site_cast_sim::{GroupActorInput, GroupCircleKind, GroupSocialCircle},
    };

    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rural_glb in [
        "assets/kits/models/rural_hay_bale_rack_weathered.glb",
        "assets/kits/models/rural_galvanized_water_trough.glb",
        "assets/kits/models/rural_timber_hayloft_ladder.glb",
        "assets/kits/models/rural_milk_churn_and_crate.glb",
        "assets/kits/models/rural_grain_auger_hopper.glb",
        "assets/kits/models/rural_crop_row_planter_bed.glb",
    ] {
        assert!(
            repo_root.join(rural_glb).is_file(),
            "missing bespoke weathered rural GLB: {rural_glb}"
        );
    }

    // Verify --day-of-year CLI parsing and thread-safe seasonal crop day override.
    let opts = Options::parse_args(
        ["--visit", "rural-barn", "--day-of-year", "235"]
            .into_iter()
            .map(str::to_string),
    )
    .expect("parse --visit rural-barn --day-of-year 235");
    assert_eq!(opts.start_day_of_year, Some(235));
    let world = Sandbox::new(42);
    set_crop_day_of_year_override(Some(235));
    assert_eq!(effective_crop_day_of_year(&world), 235);
    set_crop_day_of_year_override(None);

    // Verify 5-actor GroupSocialCircle clearance (>= 0.45 m), VOR listener gaze (>= 0.98), and 4-zone micro-wrinkles.
    let members: Vec<GroupActorInput> = (0..5_u64)
        .map(|i| GroupActorInput {
            actor_id: 20_101 + i,
            age_years: 28.0 + (i as f32) * 9.0,
            utterance: "The Farmers Granary Co-Op dividend ballot closes at sundown.".to_string(),
        })
        .collect();
    let circle = GroupSocialCircle::new(
        GroupCircleKind::PlazaCouncilHuddle,
        [0.0, 0.247, 0.0],
        0.18,
        members,
    )
    .expect("5-actor PlazaCouncilHuddle");
    let frame = circle.evaluate_at_time(1.35);
    assert_eq!(frame.actors.len(), 5);
    assert!(frame.min_pairwise_torso_clearance_m >= 0.45);
    assert!(frame.min_listener_gaze_convergence_cos >= 0.98);
    for pose in &frame.actors {
        assert!((pose.world_pos[1] - 0.247).abs() < 1e-5);
        let zones = evaluate_facs_micro_wrinkle_zones_4(&pose.facs_24, 48.0);
        assert!(
            zones
                .iter()
                .all(|z| z.is_finite() && (0.0..=1.0).contains(z))
        );
    }
}

#[test]
fn probe_v53_bespoke_glbs_slim_walls_highrise_dining_cellar_and_ogc_held_prop() {
    use sandbox_world::{
        DinerSeatInput, DiningVenueKind, HeldPropClothCapsule, HeldPropContactKind,
        OGC_HELD_PROP_MIN_CLEARANCE_M, SeatedMultiCourseDiningSession,
        solve_ogc_cloth_held_prop_contact,
        zeroclip_v14::{CapsuleSdf, Vec3 as ZVec3},
    };
    use worldgen::{
        ArchitecturalWallSpec, HIGHRISE_ROOFTOP_PENTHOUSE_ASSET, HighRiseMassingProfile,
        ROOT_CELLAR_FLOOR_ELEVATION_M, WetWeatherPuddleProfile, WinterSnowDriftProfile,
    };

    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for v53_glb in [
        "assets/kits/models/urban_plaza_linden_tree.glb",
        "assets/kits/models/highrise_rooftop_penthouse_hvac.glb",
        "assets/kits/models/dining_porcelain_place_setting.glb",
        "assets/kits/models/dining_copper_soup_tureen.glb",
        "assets/kits/models/dining_artisan_pastry_stand.glb",
        "assets/kits/models/dining_carafe_and_teacups.glb",
        "assets/kits/models/cellar_oak_aging_barrel_rack.glb",
        "assets/kits/models/cellar_preserve_jar_crate.glb",
    ] {
        assert!(
            repo_root.join(v53_glb).is_file(),
            "missing bespoke v53 CC0 GLB: {v53_glb}"
        );
    }

    // 1. Engine-wide slim cutaway wall contract (0.18..0.22 m exterior, 0.10..0.12 m partition).
    assert!(ArchitecturalWallSpec::SLIM_DEFAULT.is_slim_architectural());
    assert!((ROOT_CELLAR_FLOOR_ELEVATION_M - (-2.60)).abs() < 1e-4);

    // 2. High-rise 3-part base/shaft/crown massing + HVAC penthouse across 4..12F towers.
    for storeys in [4_u8, 6, 8, 12] {
        let hr = HighRiseMassingProfile::for_footprint(
            100 + u64::from(storeys),
            storeys,
            18.0,
            14.0,
            42,
        );
        assert!(hr.is_articulated_three_tier());
        assert_eq!(hr.rooftop_asset, HIGHRISE_ROOFTOP_PENTHOUSE_ASSET);
    }

    // 3. Winter snow-drift & wet-weather puddle profiles.
    let snow = WinterSnowDriftProfile::evaluate(15, -3.5, 0.72, 24.0, true, 42);
    assert!(
        snow.active
            && snow.roof_snow_cap_thickness_m > 0.05
            && snow.windward_eave_drift_height_m > 0.05
    );
    let puddle = WetWeatherPuddleProfile::evaluate(0.82, 0.15, 11.5, 0.25);
    assert!(puddle.coverage_01 > 0.15);

    // 4. 4-Course SeatedMultiCourseDiningSession + OGC Held-Prop Cloth Contact (>= +4.0 mm clearance).
    let seats: Vec<DinerSeatInput> = (0..4_u64)
        .map(|i| DinerSeatInput {
            actor_id: 30_201 + i,
            age_years: 30.0 + (i as f32) * 7.0,
            initial_satiety: 35,
            initial_morale: 65,
            wallet_cents: 12_500,
        })
        .collect();
    let dining = SeatedMultiCourseDiningSession::new(
        DiningVenueKind::OakAndBrassTavern,
        30_299,
        [0.0, 0.0, 0.0],
        0.0,
        seats,
    )
    .expect("4-diner tavern session");
    let report = dining.simulate_full_service(30.0);
    assert_eq!(report.courses_completed, 4);
    assert_eq!(report.collisions, 0);
    assert!(report.passed);

    let body = [CapsuleSdf {
        a: ZVec3::new(0.0, 0.0, 0.56),
        b: ZVec3::new(0.0, 0.0, 1.38),
        radius: 0.148,
    }];
    let forearm = [CapsuleSdf {
        a: ZVec3::new(0.20, -0.06, 1.08),
        b: ZVec3::new(0.14, -0.26, 0.96),
        radius: 0.042,
    }];
    let rest = vec![
        ZVec3::new(0.0, -0.155, 0.96),
        ZVec3::new(0.04, -0.155, 0.94),
    ];
    let mut verts = rest.clone();
    let mut vels = vec![ZVec3::ZERO; 2];
    let bubbles = vec![0.035_f32; 2];
    let prop = HeldPropClothCapsule::from_hand_sweep(
        HeldPropContactKind::CopperSoupTureen,
        ZVec3::new(0.0, -0.34, 0.96),
        ZVec3::new(0.0, -0.22, 0.96),
        ZVec3::X,
    );
    let ogc = solve_ogc_cloth_held_prop_contact(
        &mut verts,
        &mut vels,
        &rest,
        &bubbles,
        &body,
        &forearm,
        &[prop],
        1.0 / 60.0,
    );
    assert_eq!(ogc.body_inward_penetrations, 0);
    assert!(ogc.min_cloth_to_prop_clearance_m >= OGC_HELD_PROP_MIN_CLEARANCE_M);
}
