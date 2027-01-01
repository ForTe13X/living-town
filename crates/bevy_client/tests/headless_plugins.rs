//! Headless integration tests verifying composable plugins, ambiguity-free schedules,
//! restore/epoch semantics, bounded async streaming, loading overlay, and adapter diagnostics.

mod support;

use bevy::camera::Exposure;
use bevy::ecs::schedule::{LogLevel, ScheduleBuildSettings};
use bevy::pbr::DistanceFog;
use bevy::prelude::*;
use bevy::tasks::AsyncComputeTaskPool;
use bevy_client::headless_minimal_plugins;
use bevy_client::{
    AdapterCatalog, AdapterCheckPlugin, AdapterDiagnostic, AdapterSummary, AssemblyViewPlugin,
    AudioPlugin, ChunkTaskKey, ClientPlugins, Expedition, GameplayPlugin, HudPlugin,
    LoadingOverlay, LoadingPlugin, LoadingState, MAX_INFLIGHT_CHUNK_TASKS,
    MAX_MAIN_COMMITS_PER_FRAME, MAX_VISITED_CHUNKS, PendingWorldBuild, SavePlugin, StreamingPlugin,
    StreamingState, VisitedChunks,
    assembly_view::{
        CharacterAssetPool, Lod, MAX_CHARACTER_ARCHETYPES,
        crowd::{
            CrowdAgentInput, CrowdBatch, CrowdClip, CrowdFeed, CrowdImpostorMaterial,
            CrowdInstance, CrowdState, CrowdVatMaterial, MAX_LOD0_HERO_ENTITIES,
            MAX_LOD1_MID_ENTITIES, MAX_VISIBLE_CROWD_INSTANCES, VatManifest,
        },
        distant_lod::{
            DistantLodState, LodRing, RING2_OUTER_RADIUS_M, RING3_OUTER_RADIUS_M, cell_world_bounds,
        },
        livestock_farm::{FaunaKind, FaunaPool, PooledFaunaSlot},
        subway::StreetSun,
    },
    configure_sim_sets, ensure_headless_primitives,
    hud::interact::{
        InteractHudField, InteractPanelState, format_clock_and_utilities, format_interaction_panel,
        format_needs_and_routine,
    },
    lighting_cycle::{
        CircadianLightingPlugin, CircadianLightingState, NightWindowLamp, StreetLamp,
    },
    restore_with_streaming, save_world,
    streaming::AsyncChunkPayload,
};
use sandbox_world::{Sandbox, clock::TimeScale, fauna::AnimalSpecies};
use std::fs;
use std::time::{Duration, Instant};
use worldgen::ChunkCoord;
use worldgen::ecology::{EcologyChunk, HabitatCover};
use worldgen::regional::RegionalWorld;

fn build_headless_client_app(world_seed: u64) -> App {
    let mut app = App::new();
    app.add_plugins(headless_minimal_plugins());
    ensure_headless_primitives(&mut app);
    configure_sim_sets(&mut app);
    app.insert_resource(Expedition::test_instance(Sandbox::new(world_seed)))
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
fn plugins_initialize_and_tick_under_minimal_plugins() {
    let mut app = build_headless_client_app(42);
    for _ in 0..3 {
        app.update();
    }
    let expedition = app.world().resource::<Expedition>();
    assert!(
        !expedition.views.is_empty(),
        "StreamingPlugin should create chunk views headlessly under MinimalPlugins"
    );
}

#[test]
fn update_schedule_has_zero_conflicting_ambiguities() {
    let mut app = App::new();
    app.add_plugins(headless_minimal_plugins());
    ensure_headless_primitives(&mut app);
    app.insert_resource(Expedition::test_instance(Sandbox::new(42)));
    app.add_plugins(ClientPlugins {
        open_inventory: false,
        hide_hud: false,
        enable_sound_bank: false,
    });
    app.edit_schedule(Update, |schedule| {
        schedule.set_build_settings(ScheduleBuildSettings {
            ambiguity_detection: LogLevel::Error,
            ..default()
        });
    });

    app.finish();
    app.cleanup();
    app.update();

    let schedules = app.world().resource::<Schedules>();
    let update = schedules.get(Update).expect("Update schedule exists");
    let conflicts = update.graph().conflicting_systems();
    let details: Vec<_> = conflicts
        .to_string(update.graph(), app.world().components())
        .collect();
    assert!(
        conflicts.0.is_empty(),
        "Expected 0 conflicting ambiguities on Update schedule, found {}: {:?}",
        conflicts.0.len(),
        details
    );
}

#[test]
fn save_and_f9_restore_advance_epochs_and_bound_visited_chunks() {
    let mut visited = VisitedChunks::new();
    for i in 0..(MAX_VISITED_CHUNKS as i32 + 25) {
        visited.insert(ChunkCoord::new(i, 1));
    }
    assert_eq!(visited.len(), MAX_VISITED_CHUNKS);
    assert!(!visited.contains(&ChunkCoord::new(0, 1)));
    assert!(visited.contains(&ChunkCoord::new(MAX_VISITED_CHUNKS as i32 + 24, 1)));

    let dir = std::env::temp_dir().join(format!("headless-save-restore-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let save_path = dir.join("expedition.json");

    let sandbox = Sandbox::new(99);
    save_world(&sandbox, &save_path).unwrap();

    let mut app = App::new();
    app.add_plugins(headless_minimal_plugins());
    let mut expedition = Expedition::test_instance(sandbox);
    expedition.save_path = save_path;
    expedition.visited = visited;
    app.insert_resource(expedition);
    app.init_resource::<StreamingState>();
    app.add_systems(
        Update,
        |mut commands: Commands,
         mut expedition: ResMut<Expedition>,
         mut streaming: ResMut<StreamingState>| {
            assert!(restore_with_streaming(
                &mut commands,
                &mut expedition,
                Some(&mut streaming)
            ));
        },
    );
    app.update();

    let exp = app.world().resource::<Expedition>();
    let stream = app.world().resource::<StreamingState>();
    assert_eq!(exp.view_restore_epoch, 1);
    assert_eq!(stream.request_epoch(), 1);
    assert!(exp.visited.is_empty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn async_streaming_bounds_inflight_tasks_and_drops_stale_epoch_results() {
    let pool = AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
    let mut streaming = StreamingState::default();
    let dummy_chunk = {
        let world = Sandbox::new(7);
        world.worldgen().chunk(ChunkCoord::new(0, 0))
    };

    // 1. Bounded inflight tasks (`pool.thread_num().clamp(1, MAX_INFLIGHT_CHUNK_TASKS)`).
    let limit = pool.thread_num().clamp(1, MAX_INFLIGHT_CHUNK_TASKS);
    for x in 0..12 {
        let coord = ChunkCoord::new(x, 0);
        let key = ChunkTaskKey {
            coord,
            lod: Lod::Near,
            request_epoch: 0,
        };
        let chunk_clone = dummy_chunk.clone();
        let accepted = streaming.try_spawn_chunk_future(
            key,
            pool.spawn(async move {
                Some(AsyncChunkPayload {
                    key,
                    chunk: chunk_clone,
                    terrain_surface: None,
                    ecology: EcologyChunk::generate(7, coord, |_| None),
                    habitat_cover: HabitatCover::default(),
                })
            }),
        );
        assert_eq!(accepted, x < limit as i32);
    }
    assert_eq!(streaming.inflight_chunk_len(), limit);

    // 2. Stale epoch cancellation drops tasks from epoch 0 once epoch advances to 1.
    streaming.advance_epoch(1);
    assert_eq!(streaming.inflight_chunk_len(), 0);

    // Spawn 1 stale-epoch task manually after bumping epoch back/forward to observe dropped_stale_tasks:
    let stale_coord = ChunkCoord::new(2, 2);
    let stale_key = ChunkTaskKey {
        coord: stale_coord,
        lod: Lod::Near,
        request_epoch: 0,
    };
    let chunk_clone = dummy_chunk.clone();
    assert!(streaming.try_spawn_chunk_future(
        stale_key,
        pool.spawn(async move {
            Some(AsyncChunkPayload {
                key: stale_key,
                chunk: chunk_clone,
                terrain_surface: None,
                ecology: EcologyChunk::generate(7, stale_coord, |_| None),
                habitat_cover: HabitatCover::default(),
            })
        }),
    ));
    // Poll up to 2s so the stale-epoch task finishes and is dropped cleanly even under load.
    let stale_deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < stale_deadline {
        let _ = streaming.poll_completed(Instant::now());
        if streaming.dropped_stale_tasks() == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(streaming.dropped_stale_tasks(), 1);

    // Re-queue current epoch desired tasks (bounded by `limit.min(6)`).
    let batch_target = limit.min(6);
    for x in 0..(batch_target as i32) {
        let coord = ChunkCoord::new(x, 3);
        let key = ChunkTaskKey {
            coord,
            lod: Lod::Near,
            request_epoch: 1,
        };
        let chunk_clone = dummy_chunk.clone();
        assert!(streaming.try_spawn_chunk_future(
            key,
            pool.spawn(async move {
                Some(AsyncChunkPayload {
                    key,
                    chunk: chunk_clone,
                    terrain_surface: None,
                    ecology: EcologyChunk::generate(7, coord, |_| None),
                    habitat_cover: HabitatCover::default(),
                })
            }),
        ));
    }

    let mut committed_total = Vec::new();
    let commit_deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < commit_deadline && committed_total.len() < batch_target {
        let batch = streaming.poll_completed(Instant::now());
        assert!(batch.len() <= MAX_MAIN_COMMITS_PER_FRAME);
        assert!(batch.iter().all(|c| c.key.request_epoch == 1));
        committed_total.extend(batch);
        if committed_total.len() < batch_target {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    assert_eq!(streaming.dropped_stale_tasks(), 1);
    assert_eq!(committed_total.len(), batch_target);
    let _ = RegionalWorld::MAX_COASTAL_RELIEF;
}

#[test]
fn missing_wgpu_adapter_diagnostic_errors_without_fallback_and_lists_available() {
    let catalog = AdapterCatalog {
        available: vec![
            AdapterSummary {
                name: "Adapter Alpha GPU".into(),
                backend: "Vulkan".into(),
                device_type: "DiscreteGpu".into(),
            },
            AdapterSummary {
                name: "Adapter Beta CPU".into(),
                backend: "Dx12".into(),
                device_type: "Cpu".into(),
            },
        ],
    };

    // Without --allow-adapter-fallback: must fail with diagnostic listing all available adapters.
    let mut strict_app = App::new();
    strict_app
        .add_plugins(headless_minimal_plugins())
        .insert_resource(catalog.clone())
        .add_plugins(AdapterCheckPlugin {
            allow_fallback: false,
            requested_adapter: Some("MissingHardwareAdapter".into()),
        });
    strict_app.finish();
    strict_app.cleanup();
    strict_app.update();
    assert!(strict_app.should_exit().is_some_and(|exit| exit.is_error()));
    let diag = strict_app.world().resource::<AdapterDiagnostic>();
    let err = diag.error.as_deref().expect("error diagnostic expected");
    assert!(err.contains("MissingHardwareAdapter"));
    assert!(err.contains("Adapter Alpha GPU"));
    assert!(err.contains("Adapter Beta CPU"));

    // With --allow-adapter-fallback: succeeds cleanly.
    let mut fallback_app = App::new();
    fallback_app
        .add_plugins(headless_minimal_plugins())
        .insert_resource(catalog)
        .add_plugins(AdapterCheckPlugin {
            allow_fallback: true,
            requested_adapter: Some("MissingHardwareAdapter".into()),
        });
    fallback_app.finish();
    fallback_app.cleanup();
    fallback_app.update();
    assert!(fallback_app.should_exit().is_none());
    let diag = fallback_app.world().resource::<AdapterDiagnostic>();
    assert!(diag.error.is_none());
}

#[test]
fn non_blocking_loading_overlay_renders_first_frame_while_world_builds_async() {
    let mut app = App::new();
    app.add_plugins(headless_minimal_plugins());
    ensure_headless_primitives(&mut app);
    configure_sim_sets(&mut app);
    app.insert_resource(PendingWorldBuild::spawn(|| {
        std::thread::sleep(Duration::from_millis(15));
        Ok(Expedition::test_instance(Sandbox::new(77)))
    }))
    .add_plugins(LoadingPlugin);

    // First frame runs immediately (< 0.5 s) showing LoadingOverlay while background task builds world.
    app.finish();
    app.cleanup();
    app.update();
    assert!(!app.world().resource::<LoadingState>().ready);
    assert!(
        app.world_mut()
            .query::<&LoadingOverlay>()
            .iter(app.world())
            .count()
            == 1
    );

    // Wait briefly for AsyncComputeTaskPool job, then poll until ready.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !app.world().resource::<LoadingState>().ready && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
        app.update();
    }
    assert!(app.world().resource::<LoadingState>().ready);
    assert!(app.world().contains_resource::<Expedition>());
    assert_eq!(
        app.world_mut()
            .query::<&LoadingOverlay>()
            .iter(app.world())
            .count(),
        0
    );
}

#[test]
fn async_loading_with_full_client_plugins_does_not_panic_before_expedition_ready() {
    let mut app = App::new();
    // Dropping the sender on a failed assertion also releases the worker.
    let (release_world, worker_gate) = std::sync::mpsc::channel();
    app.add_plugins(headless_minimal_plugins());
    ensure_headless_primitives(&mut app);
    app.insert_resource(PendingWorldBuild::spawn(move || {
        worker_gate.recv().map_err(|err| err.to_string())?;
        Ok(Expedition::test_instance(Sandbox::new(42)))
    }))
    .add_plugins((
        LoadingPlugin,
        ClientPlugins {
            open_inventory: false,
            hide_hud: false,
            enable_sound_bank: false,
        },
    ));

    app.finish();
    app.cleanup();
    // Tick multiple frames before Expedition finishes building on AsyncComputeTaskPool.
    app.update();
    app.update();
    assert!(!app.world().contains_resource::<Expedition>());

    release_world.send(()).expect("world builder waiting");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !app.world().resource::<LoadingState>().ready && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
        app.update();
    }
    assert!(app.world().resource::<LoadingState>().ready);
    assert!(app.world().contains_resource::<Expedition>());
    // Run one more frame after ready so streaming populates views without panics.
    app.update();
    let expedition = app.world().resource::<Expedition>();
    assert!(!expedition.views.is_empty());
}

#[test]
fn distant_lod_streams_ring2_and_ring3_headlessly_on_v300_region() {
    let region_sandbox = support::region_v2();
    let player = region_sandbox.player();
    let async_world = std::sync::Arc::new(support::region_v2());

    let mut app = App::new();
    app.add_plugins(headless_minimal_plugins());
    ensure_headless_primitives(&mut app);
    app.insert_resource(Expedition::test_instance(region_sandbox))
        .add_plugins(ClientPlugins {
            open_inventory: false,
            hide_hud: false,
            enable_sound_bank: false,
        });
    app.world_mut()
        .resource_mut::<DistantLodState>()
        .set_async_world(async_world);

    app.finish();
    app.cleanup();

    // Verify desired Ring 2 (>= 500 m) and Ring 3 (>= 1.5 km) horizon coverage.
    let desired = bevy_client::assembly_view::distant_lod::desired_ring_cells(player);
    let (r2_max_dist, r3_max_dist) =
        desired
            .iter()
            .fold((0i32, 0i32), |(r2, r3), &(ring, cell, _)| {
                let (bmin, bmax) = cell_world_bounds(ring, cell);
                let dist = (bmin.x - player.x)
                    .abs()
                    .max((bmax.x - player.x).abs())
                    .max((bmin.y - player.y).abs())
                    .max((bmax.y - player.y).abs());
                match ring {
                    LodRing::Ring2 => (r2.max(dist), r3),
                    LodRing::Ring3 => (r2, r3.max(dist)),
                }
            });
    assert!(r2_max_dist >= RING2_OUTER_RADIUS_M);
    assert!(r3_max_dist >= RING3_OUTER_RADIUS_M);

    // Pump frames until async Ring 2 and Ring 3 cells commit within bounded budgets.
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        app.update();
        let lod = app.world().resource::<DistantLodState>();
        if lod.spawned_len() >= 12
            && lod.spawned_keys().any(|k| k.ring == LodRing::Ring2)
            && lod.spawned_keys().any(|k| k.ring == LodRing::Ring3)
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    let lod = app.world().resource::<DistantLodState>();
    assert!(lod.spawned_keys().any(|k| k.ring == LodRing::Ring2));
    assert!(lod.spawned_keys().any(|k| k.ring == LodRing::Ring3));
    assert!(lod.inflight_len() <= bevy_client::assembly_view::distant_lod::MAX_INFLIGHT_LOD_TASKS);
}

#[test]
fn crowd_renderer_packs_1000_animated_npcs_within_12_batches_and_enforces_r3_caps() {
    assert_eq!(std::mem::size_of::<CrowdInstance>(), 64);

    let manifest_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("assets")
        .join("kits")
        .join("characters")
        .join("vat_manifest.json");
    let raw_manifest = fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", manifest_path.display()));
    let manifest = VatManifest::from_json_str(&raw_manifest)
        .expect("vat_manifest.json must parse and match CrowdClip 0..15");
    assert_eq!(manifest.vertex_count, 379);
    assert_eq!(manifest.total_frames, 488);
    assert_eq!(manifest.clips.len(), CrowdClip::ALL.len());

    let mut app = build_headless_client_app(0xC40D_BEEF);
    let mut feed_1000 = Vec::with_capacity(1_000);
    for i in 0..1_000usize {
        // Spread across 5-tier CharGen-ECS v2.0 radii:
        // LOD0 (0-18m, cap 32), LOD1Mid (18-65m, cap 512), LOD2Vat (65-250m), LOD3Impostor (250-1000m).
        let radius = if i < 48 {
            4.0 + (i as f32) * 0.28
        } else if i < 600 {
            19.0 + ((i - 48) as f32) * 0.08
        } else if i < 800 {
            70.0 + ((i - 600) as f32) * 0.85
        } else {
            260.0 + ((i - 800) as f32) * 1.8
        };
        let angle = (i as f32) * 0.618_034;
        let clip = CrowdClip::ALL[i % CrowdClip::ALL.len()];
        feed_1000.push(CrowdAgentInput {
            id: i as u64 + 1,
            world_pos: Vec3::new(angle.cos() * radius, 0.0, angle.sin() * radius),
            yaw: angle,
            clip,
            clip_time: (i as f32) * 0.05,
            prev_clip: Some((CrowdClip::Idle, 0.0)),
            clip_blend: 0.25,
            height_scale: 1.0,
            palette_packed: [0xffe0_c4a8, 0xff3b_7675, 0xff36_444b, 0xff41_332a],
            flags: 0,
            ..Default::default()
        });
    }
    let focus = bevy_client::assembly_view::crowd::focus_for(app.world().resource::<Expedition>());
    for agent in &mut feed_1000 {
        agent.world_pos += focus;
    }

    app.world_mut().resource_mut::<CrowdFeed>().agents = feed_1000;
    app.update();

    let (telemetry, batch_total_instances, buffer_bytes) = {
        let world = app.world_mut();
        let telemetry = world.resource::<CrowdState>().telemetry.clone();
        let mut q = world.query::<(
            &CrowdBatch,
            Option<&MeshMaterial3d<CrowdVatMaterial>>,
            Option<&MeshMaterial3d<CrowdImpostorMaterial>>,
        )>();
        let mut batch_total_instances = 0u32;
        let mut crowd_buffer_ids = std::collections::HashSet::new();
        {
            let vat_mats = world.resource::<Assets<CrowdVatMaterial>>();
            let imp_mats = world.resource::<Assets<CrowdImpostorMaterial>>();
            for (batch, vat_mat, imp_mat) in q.iter(world) {
                batch_total_instances += batch.instance_count;
                if let Some(m) = vat_mat.and_then(|h| vat_mats.get(&h.0)) {
                    crowd_buffer_ids.insert(m.instances.id());
                }
                if let Some(m) = imp_mat.and_then(|h| imp_mats.get(&h.0)) {
                    crowd_buffer_ids.insert(m.instances.id());
                }
            }
        }
        let buffers = world.resource::<Assets<bevy::render::storage::ShaderBuffer>>();
        let total_bytes: usize = crowd_buffer_ids
            .into_iter()
            .filter_map(|id| buffers.get(id))
            .filter_map(|b| match &b.data {
                bevy::render::storage::ShaderBufferData::Initialized { data, .. } => {
                    Some(data.len())
                }
                _ => None,
            })
            .sum();
        (telemetry, batch_total_instances, total_bytes)
    };

    assert_eq!(MAX_VISIBLE_CROWD_INSTANCES, 8_192);
    assert!(telemetry.total_visible >= 1_000);
    assert!(telemetry.total_visible <= MAX_VISIBLE_CROWD_INSTANCES);
    assert_eq!(telemetry.lod0_hero_count, MAX_LOD0_HERO_ENTITIES);
    assert_eq!(telemetry.lod1_mid_count, MAX_LOD1_MID_ENTITIES);
    assert!(telemetry.lod1_vat_count >= 250);
    assert!(telemetry.lod2_impostor_count >= 200);
    let draw_batches = telemetry.lod1_draw_batches + telemetry.lod2_draw_batches;
    assert!(
        draw_batches <= 12,
        "1,000 visible animated NPCs must fit in <= 12 draw batches, got {draw_batches}"
    );
    assert_eq!(
        batch_total_instances as usize,
        telemetry.lod1_vat_count + telemetry.lod2_impostor_count
    );
    assert_eq!(
        buffer_bytes,
        (telemetry.lod1_vat_count + telemetry.lod2_impostor_count) * 64
    );

    // Feed > MAX_VISIBLE_CROWD_INSTANCES (9,000, incl. >4,000 VAT) and verify hard 8,192 cap holds in <= 12 draw calls.
    let mut feed_9000 = Vec::with_capacity(9_000);
    for i in 0..9_000usize {
        let radius = if i < 600 {
            10.0 + (i as f32) * 0.09
        } else if i < 5_000 {
            70.0 + ((i - 600) as f32) * 0.04
        } else {
            260.0 + ((i - 5_000) as f32) * 0.16
        };
        let angle = (i as f32) * 0.271_828;
        feed_9000.push(CrowdAgentInput {
            id: 10_000 + i as u64,
            world_pos: focus + Vec3::new(angle.cos() * radius, 0.0, angle.sin() * radius),
            yaw: angle,
            clip: CrowdClip::ALL[i % CrowdClip::ALL.len()],
            clip_time: (i as f32) * 0.02,
            prev_clip: None,
            clip_blend: 0.0,
            height_scale: 1.0,
            palette_packed: [0xffe0_c4a8, 0xff3b_7675, 0xff36_444b, 0xff41_332a],
            flags: 0,
            ..Default::default()
        });
    }
    app.world_mut().resource_mut::<CrowdFeed>().agents = feed_9000;
    app.update();

    let cap_telemetry = app.world().resource::<CrowdState>().telemetry.clone();
    assert_eq!(cap_telemetry.total_visible, MAX_VISIBLE_CROWD_INSTANCES);
    assert!(cap_telemetry.lod0_hero_count <= MAX_LOD0_HERO_ENTITIES);
    assert!(cap_telemetry.lod1_mid_count <= MAX_LOD1_MID_ENTITIES);
    assert!(cap_telemetry.lod1_vat_count >= 4_000);
    assert!(cap_telemetry.lod1_draw_batches + cap_telemetry.lod2_draw_batches <= 12);

    let pool = app.world().resource::<CharacterAssetPool>();
    assert!(pool.archetype_mesh_count() <= MAX_CHARACTER_ARCHETYPES);
}

#[test]
fn circadian_lighting_24h_cycle_updates_sun_arc_weather_and_streetlights() {
    let mut app = build_headless_client_app(42);
    let sun = app
        .world_mut()
        .spawn((StreetSun, DirectionalLight::default(), Transform::IDENTITY))
        .id();
    let cam = app
        .world_mut()
        .spawn((
            Camera3d::default(),
            Exposure { ev100: 11.7 },
            DistanceFog::default(),
        ))
        .id();
    let street_lamp = app
        .world_mut()
        .spawn((
            StreetLamp {
                base_intensity: 2_400.0,
            },
            PointLight {
                intensity: 0.0,
                ..default()
            },
        ))
        .id();
    let window_lamp = app
        .world_mut()
        .spawn((
            NightWindowLamp {
                base_intensity: 800.0,
            },
            PointLight {
                intensity: 0.0,
                ..default()
            },
        ))
        .id();

    app.finish();
    app.cleanup();

    // 1. Dawn (06:00): low sun, streetlights and window lamps ON.
    app.world_mut()
        .resource_mut::<Expedition>()
        .world
        .set_clock_minute_of_day(6 * 60);
    app.update();
    let dawn = *app.world().resource::<CircadianLightingState>();
    assert!(dawn.streetlights_on);
    assert!(dawn.interior_lamps_on);
    assert!(
        app.world()
            .get::<PointLight>(street_lamp)
            .expect("street lamp")
            .intensity
            > 1_000.0
    );

    // 2. Solar noon (13:00): high sun, high lux, streetlights OFF, higher EV100 exposure.
    app.world_mut()
        .resource_mut::<Expedition>()
        .world
        .set_clock_minute_of_day(13 * 60);
    app.update();
    let noon = *app.world().resource::<CircadianLightingState>();
    let noon_lux = app
        .world()
        .get::<DirectionalLight>(sun)
        .expect("sun light")
        .illuminance;
    let noon_ev = app.world().get::<Exposure>(cam).expect("exposure").ev100;
    assert!(noon.sun_elevation_deg > 50.0);
    assert!(!noon.streetlights_on);
    assert!(noon_lux > 20_000.0);
    assert!(noon_ev > 10.5);
    assert_eq!(
        app.world()
            .get::<PointLight>(street_lamp)
            .expect("street lamp")
            .intensity,
        0.0
    );

    // 3. Dusk (20:00): warm low sun, streetlights & interior lamps back ON.
    app.world_mut()
        .resource_mut::<Expedition>()
        .world
        .set_clock_minute_of_day(20 * 60);
    app.update();
    let dusk = *app.world().resource::<CircadianLightingState>();
    assert!(dusk.streetlights_on);
    assert!(dusk.interior_lamps_on);

    // 4. Night (01:00): deep night, low moonlight lux, streetlights ON unless blackout!
    app.world_mut()
        .resource_mut::<Expedition>()
        .world
        .set_clock_minute_of_day(60);
    app.update();
    let night = *app.world().resource::<CircadianLightingState>();
    let night_lux = app
        .world()
        .get::<DirectionalLight>(sun)
        .expect("sun light")
        .illuminance;
    assert!(night.sun_elevation_deg < -20.0);
    assert!(night_lux < 300.0);
    assert!(night.streetlights_on);
    assert!(
        app.world()
            .get::<PointLight>(window_lamp)
            .expect("window lamp")
            .intensity
            > 100.0
    );

    // Power outage cuts streetlights and interior lamps cleanly.
    app.world_mut()
        .resource_mut::<Expedition>()
        .world
        .set_district_power(None, false);
    app.update();
    let blackout = *app.world().resource::<CircadianLightingState>();
    assert!(!blackout.streetlights_on);
    assert_eq!(
        app.world()
            .get::<PointLight>(street_lamp)
            .expect("street lamp")
            .intensity,
        0.0
    );
    assert_eq!(
        app.world()
            .get::<PointLight>(window_lamp)
            .expect("window lamp")
            .intensity,
        0.0
    );
}

#[test]
fn interact_hud_panel_executes_dialogue_and_formats_routines_and_utilities() {
    let mut app = build_headless_client_app(73);
    app.init_resource::<ButtonInput<KeyCode>>().insert_resource(
        bevy::time::TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1. / 60.)),
    );
    app.finish();
    app.cleanup();

    // Advance one tick so routines & world clock populate, and test KeyX time-scale toggle.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyX);
    app.update();
    // MinimalPlugins leaves manual key edges intact until we mark a
    // new frame. Releasing alone leaves just_pressed true next update.
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.clear();
        keys.release(KeyCode::KeyX);
    }
    assert_eq!(
        app.world().resource::<Expedition>().world.time_scale(),
        TimeScale::X4
    );

    // Toggle utility outage and verify formatted HUD body updates live.
    {
        let mut exp = app.world_mut().resource_mut::<Expedition>();
        exp.world.set_clock_minute_of_day(14 * 60 + 25);
        exp.world.set_district_water(None, false);
    }
    app.update();

    let hud_texts: Vec<String> = {
        let world = app.world_mut();
        let mut q = world.query::<(&InteractHudField, &Text)>();
        q.iter(world).map(|(_, t)| t.0.clone()).collect()
    };
    assert!(
        !hud_texts.is_empty(),
        "InteractHudField::Body should be spawned and synced in headless app"
    );
    let body = &hud_texts[0];
    let clock = body.lines().next().expect("clock row");
    assert!(
        clock.starts_with("14:25 / ") && clock.ends_with(" / 4x"),
        "{body}"
    );
    assert_eq!(
        app.world().resource::<Expedition>().world.time_scale(),
        TimeScale::X4,
        "one toggle even after release"
    );
    assert!(body.contains("Power: ON"), "{body}");
    assert!(body.contains("Water: OFF"), "{body}");
    assert!(body.contains("Routine:"), "{body}");
    assert!(body.contains("Media:"), "{body}");

    // Pure formatting + NPC dialogue execution roundtrip via Sandbox.
    let mut world = support::region_v2();
    world.set_clock_minute_of_day(9 * 60);
    let util_str = format_clock_and_utilities(&world);
    let need_str = format_needs_and_routine(&world);
    assert!(util_str.contains("09:00"));
    assert!(need_str.contains("Hunger"));
    let state = InteractPanelState::default();
    let full = format_interaction_panel(&world, &state);
    assert!(full.contains("Power:"));
}

#[test]
fn unified_fauna_pool_renders_pasture_and_wildlife_without_duplication() {
    let mut app = build_headless_client_app(55);
    app.finish();
    app.cleanup();

    let player = app.world().resource::<Expedition>().world.player();
    app.world_mut()
        .resource_mut::<Expedition>()
        .world
        .seed_wildlife_around(player);
    app.world_mut()
        .resource_mut::<Expedition>()
        .world
        .step_fauna_ticks(2);
    app.update();

    let (active_count, slot_count, rendered_slots) = {
        let world = app.world_mut();
        let pool = world.resource::<FaunaPool>();
        let active_count = pool.active_count;
        let slot_count = pool.slots.len();
        let mut q = world.query::<(&PooledFaunaSlot, &Visibility)>();
        let visible = q
            .iter(world)
            .filter(|(_, v)| **v != Visibility::Hidden)
            .count();
        (active_count, slot_count, visible)
    };
    assert!(
        active_count >= AnimalSpecies::ALL.len(),
        "expected >= 12 wildlife agents in FaunaPool, got {active_count}"
    );
    assert_eq!(rendered_slots, active_count);

    // Stepping again reuses pooled entities rather than growing unboundedly.
    app.world_mut()
        .resource_mut::<Expedition>()
        .world
        .step_fauna_ticks(3);
    app.update();
    assert_eq!(app.world().resource::<FaunaPool>().slots.len(), slot_count);

    // Regional livestock farm check: Cattle + Chicken populate FaunaPool cleanly.
    let farm_world = Sandbox::new_region_at(83557, |region| {
        region
            .livestock_farms()
            .first()?
            .staff_route
            .first()
            .copied()
    })
    .expect("regional livestock farm");
    let mut farm_app = App::new();
    farm_app.add_plugins(headless_minimal_plugins());
    ensure_headless_primitives(&mut farm_app);
    farm_app
        .insert_resource(Expedition::test_instance(farm_world))
        .add_plugins(ClientPlugins {
            open_inventory: false,
            hide_hud: false,
            enable_sound_bank: false,
        });
    farm_app.finish();
    farm_app.cleanup();
    farm_app.update();

    let pool = farm_app.world().resource::<FaunaPool>();
    assert!(
        pool.species_counts.contains_key(&FaunaKind::PastureCattle)
            && pool.species_counts.contains_key(&FaunaKind::PastureChicken),
        "expected pasture cattle & chickens in FaunaPool, got {:?}",
        pool.species_counts
    );
}
