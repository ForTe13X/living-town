//! Feature-gated demo harnesses (`--features demos`) behind a shared `DemoHarness` trait.
#![warn(clippy::unwrap_used)]

use bevy::prelude::*;

pub trait DemoHarness: Resource + Send + Sync + 'static {
    fn label(&self) -> &str;
    fn initial_camera(&self) -> Option<(Vec3, Vec3, f32)> {
        None
    }
}

pub const DEMO_CLI_FLAGS: &[&str] = &[
    "--demo",
    "--tour",
    "--metro-tour",
    "--downtown-tour",
    "--approach-tour",
    "--journey",
    "--journey-rate",
    "--loft-demo",
    "--stairs-demo",
    "--workshop-demo",
    "--rural-demo",
    "--housing-demo",
    "--studio-demo",
    "--studio-hall-demo",
    "--studio-transfer-demo",
    "--cellar-demo",
    "--court-demo",
    "--motel-demo",
    "--motel-at",
    "--hotel-demo",
    "--hotel-at",
    "--hall-hotel-demo",
    "--hall-hotel-at",
    "--shop-flat-demo",
    "--shop-flat-at",
    "--civic-demo",
    "--civic-evening",
    "--fringe-demo",
    "--compact-demo",
    "--estate-demo",
    "--tract-demo",
    "--tract-at",
    "--tract-pair-demo",
    "--urban-block-demo",
    "--dense-block-demo",
    "--attached-homes-demo",
    "--attached-jog-demo",
    "--compact-row-demo",
    "--compact-row-jog-demo",
    "--row-at",
    "--housing-mix-demo",
    "--housing-district-demo",
    "--industry-demo",
    "--market-demo",
];

/// Returns the first demo CLI flag found in `args`, if any.
pub fn requested_demo_flag(args: &[String]) -> Option<&str> {
    for arg in args {
        let flag = arg.split('=').next().unwrap_or(arg.as_str());
        if DEMO_CLI_FLAGS.contains(&flag) {
            return Some(flag);
        }
    }
    None
}

pub fn missing_demos_feature_message(flag: &str) -> String {
    format!(
        "Demo flag `{flag}` is only compiled when the `demos` feature is enabled. Rebuild with `cargo run -p bevy_client --features demos --bin sandbox -- {flag} ...`."
    )
}

#[cfg(feature = "demos")]
pub mod enabled {
    use super::*;
    use crate::{
        ActiveKit, ActiveTourOrIndustry, CLOSE_ZOOM, DEMO_SHOTS, Expedition, LaunchVisuals,
        OVERVIEW_ZOOM, STANDARD_ZOOM, SimSet,
        assembly_view::{self, ImportedProp, Lod, ground},
        cellar_demo, civic_demo, compact_demo, court_demo, dense_block_demo, estate_demo,
        fringe_demo, hall_hotel_demo, hotel_demo, housing_demo, housing_district_demo,
        hud::TourHudOverride,
        industry_demo, loft_demo, market_demo, motel_demo, native_movie, road_tour, rural_demo,
        shop_flat_demo,
        streaming::StreamTelemetry,
        tract_demo,
    };
    use sandbox_world::ActionResult;
    use std::fs;
    use std::time::SystemTime;

    #[derive(Resource)]
    pub struct Demo {
        pub stage: DemoStage,
        pub delay: f32,
        pub done: bool,
        pub exit_wait: f32,
        pub started: SystemTime,
        pub views: Vec<serde_json::Value>,
        pub chunk_work_us: Vec<u64>,
    }

    #[derive(Clone, Copy, Debug)]
    pub enum DemoStage {
        Junction,
        Approach,
        FrameOutpost,
        Exterior,
        Enter,
        Interior,
        PullBack,
        Overview,
        Collect,
        Power,
        Restored,
    }

    impl DemoHarness for Demo {
        fn label(&self) -> &str {
            "Expedition demo"
        }
    }

    impl DemoHarness for road_tour::RoadTour {
        fn label(&self) -> &str {
            road_tour::RoadTour::label(self)
        }
    }

    impl DemoHarness for motel_demo::MotelDemo {
        fn label(&self) -> &str {
            "Motel demo"
        }
        fn initial_camera(&self) -> Option<(Vec3, Vec3, f32)> {
            Some(motel_demo::MotelDemo::initial_camera(self))
        }
    }

    impl DemoHarness for hotel_demo::HotelDemo {
        fn label(&self) -> &str {
            "Hotel demo"
        }
        fn initial_camera(&self) -> Option<(Vec3, Vec3, f32)> {
            Some(hotel_demo::HotelDemo::initial_camera(self))
        }
    }

    impl DemoHarness for shop_flat_demo::ShopTour {
        fn label(&self) -> &str {
            "Shop-flat tour"
        }
        fn initial_camera(&self) -> Option<(Vec3, Vec3, f32)> {
            Some(shop_flat_demo::ShopTour::initial_camera(self))
        }
    }

    impl DemoHarness for hall_hotel_demo::HallTour {
        fn label(&self) -> &str {
            "Hall-hotel tour"
        }
        fn initial_camera(&self) -> Option<(Vec3, Vec3, f32)> {
            Some(hall_hotel_demo::HallTour::initial_camera(self))
        }
    }

    pub struct DemosPlugin;

    impl Plugin for DemosPlugin {
        fn build(&self, app: &mut App) {
            app.add_systems(
                Update,
                (
                    demo_update,
                    loft_demo::advance,
                    rural_demo::advance,
                    (
                        (
                            court_demo::advance,
                            motel_demo::advance,
                            hotel_demo::advance,
                            hall_hotel_demo::advance,
                            shop_flat_demo::advance,
                        )
                            .chain(),
                        civic_demo::advance,
                        fringe_demo::advance,
                        compact_demo::advance,
                        estate_demo::advance,
                        tract_demo::advance,
                        dense_block_demo::advance,
                        housing_district_demo::advance,
                    )
                        .chain(),
                    housing_demo::advance,
                    cellar_demo::advance,
                    industry_demo::advance,
                    sync_demo_telemetry,
                )
                    .chain()
                    .in_set(SimSet::TourOrDemo)
                    .run_if(native_movie::fixed::gameplay_step),
            )
            .add_systems(
                Update,
                road_tour::advance
                    .in_set(SimSet::TourOrDemo)
                    .before(SimSet::SimClock)
                    .run_if(native_movie::fixed::gameplay_step),
            )
            .add_systems(
                Update,
                (road_tour::measure, record_stream_telemetry)
                    .in_set(SimSet::Cutaway)
                    .after(assembly_view::update_occlusion_cue)
                    .run_if(native_movie::fixed::gameplay_step),
            );
        }
    }

    fn sync_demo_telemetry(
        demo: Option<Res<Demo>>,
        tour: Option<Res<road_tour::RoadTour>>,
        industry: Option<Res<industry_demo::IndustryDemo>>,
        hotel: Option<Res<hotel_demo::HotelDemo>>,
        hall: Option<Res<hall_hotel_demo::HallTour>>,
        shop: Option<Res<shop_flat_demo::ShopTour>>,
        market: Option<Res<market_demo::MarketDemo>>,
        expedition: Option<Res<Expedition>>,
        mut telemetry: Option<ResMut<StreamTelemetry>>,
        mut hud_override: Option<ResMut<TourHudOverride>>,
        mut visuals: ResMut<LaunchVisuals>,
        active_marker: Option<Res<ActiveTourOrIndustry>>,
        mut commands: Commands,
    ) {
        let should_mark = tour.is_some() || industry.is_some();
        if should_mark && active_marker.is_none() {
            commands.insert_resource(ActiveTourOrIndustry);
        }
        visuals.demo_active = demo.is_some();
        visuals.demo_finished = hall.as_ref().is_some_and(|t| t.finished())
            || shop.as_ref().is_some_and(|t| t.finished())
            || market.as_ref().is_some_and(|t| t.finished());
        visuals.studio_sunlight = hotel
            .as_ref()
            .map(|h| h.sunlight())
            .or_else(|| hall.as_ref().map(|h| h.sunlight()))
            .or_else(|| shop.as_ref().map(|s| s.sunlight()));
        visuals.is_tour = tour.is_some();
        visuals.is_industry = industry.is_some();
        visuals.tour_rotation = tour.as_ref().map(|t| t.rotation());
        visuals.industry_vehicle_facing = industry.as_ref().and_then(|i| i.vehicle_facing());

        if let Some(telemetry) = telemetry.as_deref_mut() {
            telemetry.tour_active = tour.is_some();
            telemetry.tour_lookahead = tour.as_ref().and_then(|t| t.lookahead());
        }
        if let Some(hud) = hud_override.as_deref_mut() {
            hud.active = tour.is_some();
            hud.objective = tour.as_ref().map(|t| t.label().to_owned());
            if let Some(expedition) = expedition.as_deref() {
                hud.details = tour.as_ref().map(|t| t.details(expedition.views.len()));
            }
        }
    }

    fn record_stream_telemetry(
        telemetry: Option<Res<StreamTelemetry>>,
        mut demo: Option<ResMut<Demo>>,
        mut tour: Option<ResMut<road_tour::RoadTour>>,
    ) {
        let Some(telemetry) = telemetry else {
            return;
        };
        let Some(elapsed) = telemetry.last_work_elapsed else {
            return;
        };
        if telemetry.last_rebuilt
            && let Some(demo) = demo.as_deref_mut()
        {
            demo.chunk_work_us.push(elapsed.as_micros() as u64);
        }
        if let Some(tour) = tour.as_deref_mut() {
            tour.record_chunk_work(elapsed);
        }
    }

    fn demo_shot(
        commands: &mut Commands,
        demo: &mut Demo,
        expedition: &Expedition,
        shot: usize,
        visible_imports: usize,
    ) {
        let name = DEMO_SHOTS[shot];
        let player = expedition.world.player();
        let mut lod_counts = [0; 3];
        for view in expedition.views.values() {
            lod_counts[match view.lod {
                Lod::Near => 0,
                Lod::Mid => 1,
                Lod::Far => 2,
            }] += 1;
        }
        demo.views.push(serde_json::json!({
            "image": name,
            "player": player,
            "cutaway": expedition.world.worldgen().building_id_at(player),
            "cameraScale": expedition.camera_scale,
            "lodCounts": {"near": lod_counts[0], "mid": lod_counts[1], "far": lod_counts[2]},
            "visibleImportedProps": visible_imports,
        }));
        crate::capture_frame(commands, expedition, name);
    }

    fn demo_update(
        time: Res<Time>,
        mut demo: Option<ResMut<Demo>>,
        mut expedition: ResMut<Expedition>,
        kit: Res<ActiveKit>,
        imported: Query<&InheritedVisibility, With<ImportedProp>>,
        mut commands: Commands,
        mut exit: MessageWriter<AppExit>,
    ) {
        let Some(demo) = demo.as_deref_mut() else {
            return;
        };
        if demo.done {
            demo.exit_wait += time.delta_secs();
            let new_captures = DEMO_SHOTS.into_iter().all(|name| {
                crate::finished_demo_capture(&expedition.capture_dir.join(name), demo.started)
            });
            if new_captures && demo.exit_wait > 0.75 {
                exit.write(AppExit::Success);
            } else if demo.exit_wait > 8.0 {
                eprintln!("One or more in-game screenshots did not arrive for this run");
                exit.write(AppExit::error());
            }
            return;
        }
        if !expedition.path.is_empty() {
            return;
        }
        demo.delay -= time.delta_secs();
        if demo.delay > 0.0 {
            return;
        }
        let point = crate::target(&expedition.world);
        let visible_imports = imported
            .iter()
            .filter(|visibility| visibility.get())
            .count();
        use DemoStage::*;
        let (next, ok, delay) = match demo.stage {
            Junction => {
                demo_shot(&mut commands, demo, &expedition, 0, visible_imports);
                (Approach, true, 0.25)
            }
            Approach => (
                FrameOutpost,
                crate::set_route(&mut expedition, point, true),
                0.25,
            ),
            FrameOutpost => {
                let plan = expedition
                    .world
                    .worldgen()
                    .buildings_in_chunk(point.chunk())
                    .into_iter()
                    .find(|plan| plan.door == point);
                let positioned = if let Some(plan) = plan {
                    let entrance = ground(plan.door);
                    let (min, max) = plan
                        .tiles
                        .into_iter()
                        .map(ground)
                        .fold((entrance, entrance), |(min, max), tile| {
                            (min.min(tile), max.max(tile))
                        });
                    expedition.camera_focus = Some(min.midpoint(max));
                    true
                } else {
                    false
                };
                expedition.zoom = if expedition.world.atlas().is_some() {
                    1.23
                } else {
                    CLOSE_ZOOM
                };
                expedition.status = "Outpost reached. The entrance is beside the road.".into();
                (Exterior, positioned, 1.0)
            }
            Exterior => {
                demo_shot(&mut commands, demo, &expedition, 1, visible_imports);
                (Enter, true, 0.25)
            }
            Enter => {
                let supply = expedition.world.supply();
                let entered = matches!(
                    crate::interact(&mut expedition, point),
                    ActionResult::DoorOpened
                ) && crate::set_route(&mut expedition, supply, true);
                (Interior, entered, 1.0)
            }
            Interior => {
                let player = expedition.world.player();
                let inside = expedition.world.worldgen().building_id_at(player)
                    == Some(expedition.world.first_outpost());
                let near = expedition
                    .views
                    .get(&player.chunk())
                    .is_some_and(|view| view.lod == Lod::Near);
                demo_shot(&mut commands, demo, &expedition, 2, visible_imports);
                (PullBack, inside && near, 0.25)
            }
            PullBack => {
                expedition.zoom = OVERVIEW_ZOOM;
                (Overview, true, 1.0)
            }
            Overview => {
                let player = expedition.world.player();
                let overview = expedition
                    .views
                    .get(&player.chunk())
                    .is_some_and(|view| view.lod == Lod::Mid);
                demo_shot(&mut commands, demo, &expedition, 3, visible_imports);
                (Collect, overview, 0.25)
            }
            Collect => {
                expedition.zoom = STANDARD_ZOOM;
                expedition.camera_focus = None;
                let collected = matches!(
                    crate::interact(&mut expedition, point),
                    ActionResult::SupplyCollected
                );
                let relay = expedition.world.relay();
                (
                    Power,
                    collected && crate::set_route(&mut expedition, relay, true),
                    0.5,
                )
            }
            Power => {
                let demo_visited = expedition.visited.clone();
                let restored = matches!(
                    crate::interact(&mut expedition, point),
                    ActionResult::RelayActivated
                ) && crate::save::save_expedition(&mut expedition)
                    && crate::save::restore(&mut commands, &mut expedition)
                    && expedition.world.relay_active()
                    && expedition.world.cache_empty(expedition.world.supply())
                    && expedition.world.door_open(expedition.world.first_outpost());
                if restored {
                    expedition.visited = demo_visited;
                }
                (Restored, restored, 1.4)
            }
            Restored if expedition.evictions > 0 && expedition.visited.len() >= 4 => {
                demo_shot(&mut commands, demo, &expedition, 4, visible_imports);
                demo.chunk_work_us.sort_unstable();
                let work_frames = demo.chunk_work_us.len();
                let percentile = |percent: usize| {
                    demo.chunk_work_us
                        .get((work_frames * percent).div_ceil(100).saturating_sub(1))
                };
                let result = serde_json::json!({
                    "seed": expedition.world.seed(),
                    "kit": kit.0.name(),
                    "worldGeneratorVersion": expedition.world.generation_version(),
                    "distanceWalked": expedition.distance_walked,
                    "visitedChunks": expedition.visited.len(),
                    "chunkEvictions": expedition.evictions,
                    "renderOriginShifts": expedition.origin_shifts,
                    "chunkWorkCpuMicroseconds": {
                        "sampledFrames": work_frames,
                        "p50": percentile(50),
                        "p95": percentile(95),
                        "maximum": demo.chunk_work_us.last(),
                    },
                    "region": expedition.world.atlas().map(|atlas| {
                        let summary = atlas.summary();
                        serde_json::json!({
                            "areaKm2": summary.area_km2,
                            "settlements": summary.metros + summary.regional_centers + summary.towns + summary.villages,
                            "trunkRoadMetres": summary.road_metres,
                            "riverMetres": summary.river_metres,
                        })
                    }),
                    "residentChunks": expedition.world.resident().len(),
                    "player": expedition.world.player(),
                    "relayOnlineAfterRestore": expedition.world.relay_active(),
                    "cacheEmptyAfterRestore": expedition.world.cache_empty(expedition.world.supply()),
                    "outpostDoorOpenAfterRestore": expedition.world.door_open(expedition.world.first_outpost()),
                    "views": demo.views,
                });
                expedition.status = "Relay online. Saved expedition restored successfully.".into();
                demo.done = true;
                let written = fs::write(
                    expedition.capture_dir.join("playthrough.json"),
                    result.to_string(),
                )
                .is_ok();
                (Restored, written, 0.0)
            }
            Restored => (Restored, false, 0.0),
        };
        if !ok {
            eprintln!(
                "Expedition demo failed in stage {:?} at {:?}: {}",
                demo.stage,
                expedition.world.player(),
                expedition.status
            );
            exit.write(AppExit::error());
        }
        demo.stage = next;
        demo.delay = delay;
    }

    pub fn spawn_industry_vehicle(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Entity {
        road_tour::spawn_vehicle(commands, meshes, materials, Vec3::ZERO)
    }

    pub fn spawn_tour_vehicle(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        at: Vec3,
    ) -> Entity {
        road_tour::spawn_vehicle(commands, meshes, materials, at)
    }

    pub const SURVEY_RUNNER_HZ: f64 = road_tour::SURVEY_RUNNER_HZ;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_demos_feature_message_names_rebuild_flag() {
        let msg = missing_demos_feature_message("--tour");
        assert!(msg.contains("--tour"));
        assert!(msg.contains("--features demos"));
    }

    #[test]
    fn detects_demo_flags_cleanly_while_leaving_ordinary_flags_untouched() {
        let demo_args = ["--tour", "--seed", "1"].map(String::from);
        assert_eq!(requested_demo_flag(&demo_args), Some("--tour"));
        let ordinary_args = ["--observe", "--profile-route", "--capture", "out"].map(String::from);
        assert_eq!(requested_demo_flag(&ordinary_args), None);
    }
}
