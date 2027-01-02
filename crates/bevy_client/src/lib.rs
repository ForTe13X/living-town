//! Survival Lab Bevy client library and composable simulation/view plugins.
#![allow(
    unknown_lints,
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::chunks_exact_to_as_chunks
)]

pub mod adapter;
pub mod alpine_hud;
pub mod assembly_view;
pub mod audio;
pub mod bank_service;
pub mod bc7_codec;
pub mod camera_lens;
pub mod character_cast;
mod character_gaze;
pub mod character_registry;
pub mod cinema_scope;
pub mod city_block_indirect;
pub mod clouds;
pub mod construction;
pub mod corrugated;
pub mod demos;
pub mod expedition_tour;
pub mod explorer_figure;
mod foot_travel;
pub mod footfall_audio;
pub mod gameplay;
pub mod gameplay_panel;
pub mod hero_v2_showcase;
pub mod home_activity;
pub mod hotel_reception;
pub mod household_desk;
pub mod houseplants;
pub mod hud;
pub mod journey_metrics;
pub mod life_sim_hud;
pub mod lighting_cycle;
pub mod lisp_film;
pub mod loading;
#[cfg(feature = "demos")]
pub mod lodging_path;
mod map_observations;
pub mod native_movie;
pub mod oilseed;
pub mod pottery;
pub mod preserves_market;
pub mod rain;
pub mod region_map_ui;
mod room_camera;
mod session_keys;
mod shop_bread;
mod shop_encounter;
mod shop_menu;
mod shop_surface;
mod town_population;
mod town_visit;
pub use town_visit::{HomeVisit, WashVisit};
mod visit_region;
use session_keys::{Shortcut, shortcut};
use visit_region::{VisitMap, VisitRegion};
pub mod room_probes;
pub mod save;
pub mod scene_kit;
pub mod shop_lighting;
pub mod site_observation;
pub mod sku_interaction_fx;
pub mod smooth_gi_tt;
pub(crate) mod smooth_gi_tt_simd;
pub mod streaming;
pub mod stretcher;
pub mod television;
pub mod trajectory_hud;
pub mod unified_motion;

#[cfg(feature = "demos")]
pub mod cellar_demo;
#[cfg(feature = "demos")]
pub mod civic_demo;
#[cfg(feature = "demos")]
pub mod compact_demo;
#[cfg(feature = "demos")]
pub mod court_demo;
#[cfg(feature = "demos")]
pub mod dense_block_demo;
#[cfg(feature = "demos")]
pub mod estate_demo;
#[cfg(feature = "demos")]
pub mod fringe_demo;
#[cfg(feature = "demos")]
pub mod hall_hotel_demo;
#[cfg(feature = "demos")]
pub mod hotel_demo;
#[cfg(feature = "demos")]
pub mod housing_demo;
#[cfg(feature = "demos")]
pub mod housing_district_demo;
#[cfg(feature = "demos")]
pub mod industry_demo;
#[cfg(feature = "demos")]
pub mod loft_demo;
#[cfg(feature = "demos")]
pub mod market_demo;
#[cfg(feature = "demos")]
pub mod motel_demo;
#[cfg(feature = "demos")]
pub mod road_tour;
#[cfg(feature = "demos")]
pub mod rural_demo;
#[cfg(feature = "demos")]
pub mod shop_flat_demo;
#[cfg(feature = "demos")]
pub mod tract_demo;

pub use adapter::{
    AdapterCatalog, AdapterCheckConfig, AdapterCheckPlugin, AdapterDiagnostic, AdapterSummary,
    validate_requested_adapter,
};
pub use assembly_view::quality::QualityTier;
pub use assembly_view::{
    ActiveStoreyView, AssemblyViewPlugin, Cutaway, ImportedProp, Lod, OcclusionCue,
    OcclusionViewer, PartyWall, RegionalOccluder, StoreySceneKey, VehicleCutawayLight,
    VehicleCutawayRoof, ViewAssets, draw_chunk, ground, ground_rel, terrain_active, terrain_y,
};
#[cfg_attr(not(feature = "demos"), allow(unused_imports))]
pub(crate) use assembly_view::{
    ForegroundCutaway, airport, airport_coach, airport_link, airport_passenger_hall, ferry,
    laundry, library_print, on_open_shop_stair, parking, postal, rail, subway, subway_transfer,
    surface_rail, transit,
};
pub use audio::{AudioPlugin, SoundCueMessage, SpatialInteractionCue};
pub use camera_lens::{
    ARCHVIZ_CAMERA_CLEARANCE_RADIUS, ARCHVIZ_CAMERA_MIN_ARM, ARCHVIZ_SMOOTH_SHARPNESS,
    CameraTrauma, IsoCameraFeelState, archviz_smooth_factor, exp_smooth_factor, ortho_near_far,
    resolve_archviz_arm_clearance,
};
#[cfg(feature = "demos")]
pub use demos::enabled::{Demo, DemoStage, DemosPlugin};
pub use demos::{DemoHarness, missing_demos_feature_message, requested_demo_flag};
pub use gameplay::GameplayPlugin;
#[cfg_attr(not(feature = "demos"), allow(unused_imports))]
pub(crate) use hud::label;
pub use hud::{HudField, HudPanel, HudPlugin, HudVisibility, TourHudOverride};
pub use loading::{LoadingOverlay, LoadingPlugin, LoadingState, PendingWorldBuild, world_ready};
pub use save::{
    MAX_SAVE_BYTES, SavePlugin, load_world, read_save, restore, restore_with_streaming,
    save_expedition, save_world,
};
pub use sku_interaction_fx::SkuInteractionFxPlugin;
pub use smooth_gi_tt::{
    SmoothGiLightingModulation, SmoothGiMetrics, SmoothGiTemporalSlice, SmoothGiTensorTrain,
    SmoothGiTensorTrainResource,
};
pub use streaming::{
    ChunkTaskKey, MAIN_COMMIT_BUDGET, MAX_INFLIGHT_CHUNK_TASKS, MAX_INFLIGHT_MESH_TASKS,
    MAX_MAIN_COMMITS_PER_FRAME, MAX_VISITED_CHUNKS, StreamTelemetry, StreamingPlugin,
    StreamingState, VisitedChunks, chunk_distance,
};

use bevy::{
    anti_alias::fxaa::{Fxaa, Sensitivity},
    app::ScheduleRunnerPlugin,
    asset::AssetPlugin,
    camera::{Projection, RenderTarget, ScalingMode},
    ecs::system::SystemParam,
    input::mouse::MouseWheel,
    light::{CascadeShadowConfig, CascadeShadowConfigBuilder},
    prelude::*,
    render::{
        render_resource::TextureFormat,
        view::screenshot::{Screenshot, save_to_disk},
    },
    ui::IsDefaultUiCamera,
    window::{ExitCondition, PresentMode, PrimaryWindow, WindowResolution},
    winit::WinitPlugin,
};
use sandbox_world::{ActionResult, OutdoorSite, STREAM_RADIUS, Sandbox};
use scene_kit::{FixtureTier, Kit};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, VecDeque},
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use worldgen::{CHUNK_SIZE, ChunkCoord, Feature, Point, regional::SiteKind};

#[cfg(feature = "demos")]
use worldgen::{CourtKind, DetachedHouseFamily, IndustryKind};

pub const DEFAULT_SEED: u64 = 573_114;
/// Compute, streaming and async workers.
pub const TASK_POOL_STACK_SIZE_BYTES: usize = 8 * 1024 * 1024;
/// The Windows asset loader can exceed 8 MiB during a cold, dense street
/// load. Keep the larger reservation confined to the small I/O pool.
const IO_STACK_SIZE_BYTES: usize = if cfg!(target_os = "windows") {
    32 * 1024 * 1024
} else {
    TASK_POOL_STACK_SIZE_BYTES
};
/// Seconds per metre on foot. Keep the vehicle rate independent.
pub const STEP_SECONDS: f32 = 0.60;
pub const SPRINT_STEP_SECONDS: f32 = 0.25;
const VEHICLE_STEP_SECONDS: f32 = 0.165;
/// Distance threshold (`m`) below which `[P]` live protagonist possess glides smoothly and at or
/// above which it rebases `render_origin` and snaps cleanly (`#558` Track 5).
pub const POSSESS_CAMERA_SNAP_DISTANCE_M: f32 = 48.0;

/// A brisk walk outside, shorter steps in a room and a separate running gait.
pub const fn explorer_step_seconds(sprinting: bool, indoors: bool) -> f32 {
    if sprinting {
        SPRINT_STEP_SECONDS
    } else if indoors {
        0.70
    } else {
        STEP_SECONDS
    }
}
pub const STAIR_SECONDS: f32 = 0.46;
pub const LOAD_BUDGET: usize = 3;
pub const REBASE_DISTANCE: u32 = (CHUNK_SIZE * 4) as u32;
pub const VIEW_HEIGHT: f32 = 16.0;
pub const CLOSE_ZOOM: f32 = 0.80;
pub const STANDARD_ZOOM: f32 = 1.15;
pub const OVERVIEW_ZOOM: f32 = 2.45;
pub const WIDE_OVERVIEW_ZOOM: f32 = 6.8;
pub const CAMERA_OFFSET: Vec3 = Vec3::new(36.0, 43.0, 40.0);
pub const CELLAR_CAMERA_OFFSET: Vec3 = Vec3::new(18.0, 60.0, 20.0);
pub const CAPTURE_WIDTH: u32 = 1440;
pub const CAPTURE_HEIGHT: u32 = 900;
pub const ACCENT: Color = Color::srgb(0.36, 0.88, 0.69);
pub const ACCENT_WARM: Color = Color::srgb(0.96, 0.77, 0.38);
pub const ACCENT_COOL: Color = Color::srgb(0.42, 0.78, 0.98);
pub const INK: Color = Color::srgb(0.95, 0.97, 0.99);
pub const MUTED: Color = Color::srgb(0.64, 0.71, 0.78);
pub const PANEL: Color = Color::srgba(0.055, 0.072, 0.092, 0.84);
pub const PANEL_ELEVATED: Color = Color::srgba(0.088, 0.114, 0.144, 0.90);
pub const PANEL_BORDER: Color = Color::srgba(0.66, 0.78, 0.86, 0.24);
pub const PANEL_DIVIDER: Color = Color::srgba(0.64, 0.76, 0.84, 0.16);
pub const PANEL_SHADOW: Color = Color::srgba(0.01, 0.015, 0.025, 0.54);
pub const DEMO_SHOTS: [&str; 5] = [
    "01-generated-junction.png",
    "02-generated-outpost.png",
    "03-furnished-cutaway.png",
    "04-cutaway-overview.png",
    "05-relay-restored.png",
];

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum SimSet {
    Input,
    TourOrDemo,
    SimClock,
    Rebase,
    Stream,
    SyncViews,
    Cutaway,
    Hud,
}

/// Wave 18 D-L11: Pre-size Bevy GPU clustered-lighting index capacity so dense regional drives
/// with 64+ streetlamps and vehicle headlights never resize mid-frame.
fn raise_gpu_cluster_index_capacity(
    mut settings: Option<ResMut<bevy::light::cluster::GlobalClusterSettings>>,
) {
    if let Some(ref mut s) = settings
        && let Some(ref mut gpu) = s.gpu_clustering
    {
        gpu.initial_index_list_capacity = gpu.initial_index_list_capacity.max(262_144);
    }
}

#[derive(Resource, Default)]
struct SimSetConfigured;

pub fn configure_sim_sets(app: &mut App) {
    if app.world().contains_resource::<SimSetConfigured>() {
        return;
    }
    app.init_resource::<SimSetConfigured>();
    app.configure_sets(
        Update,
        (
            SimSet::Input,
            SimSet::TourOrDemo,
            SimSet::SimClock,
            SimSet::Rebase,
            SimSet::Stream,
            SimSet::SyncViews,
            SimSet::Cutaway,
            SimSet::Hud,
        )
            .chain()
            .run_if(loading::world_ready),
    );
}

#[derive(Resource, Default)]
pub struct ActiveTourOrIndustry;

#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct ExplorerMotionOverride {
    /// Constant horizontal render speed (m/s) for smooth joystick-style walking.
    pub(crate) smooth_walk_mps: Option<f32>,
    /// Next tile past `world.player()` used for gentle Chaikin corner rounding.
    pub(crate) lookahead_tile: Option<Point>,
    /// Optional seated pose `(heading_rad, world_offset)` on a real chair or sofa.
    pub(crate) seated_pose: Option<(f32, Vec3)>,
    /// Optional standing facing override (e.g. facing a toilet, shower, vanity, counter, or TV).
    pub(crate) standing_facing: Option<f32>,
    /// Optional subtle standing offset (e.g. stepping onto a shower tray or toilet fixture).
    pub(crate) standing_offset: Vec3,
}

#[derive(Resource, Default, Clone, Debug)]
pub struct SlmEndpointConfig {
    pub url: Option<String>,
}

#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct LaunchVisuals {
    pub demo_active: bool,
    pub demo_finished: bool,
    pub studio_sunlight: Option<Vec3>,
    pub is_tour: bool,
    pub is_industry: bool,
    pub tour_rotation: Option<Quat>,
    pub industry_vehicle_facing: Option<Quat>,
}

/// Headless apps in one test process share Bevy's global pools. Size them
/// before the first plugin starts workers, leaving room for Cargo's other tests.
pub fn headless_minimal_plugins() -> bevy::app::PluginGroupBuilder {
    let available = bevy::tasks::available_parallelism();
    let workers = std::env::var_os("SURVIVAL_LAB_WORKERS")
        .map_or(2, |n| development_workers(&n, available))
        .min(4);
    let task_pool_options = fixed_task_pools(workers, 2);
    init_task_pools_with_stack_size(&task_pool_options);
    MinimalPlugins
        .set(bevy::app::TaskPoolPlugin { task_pool_options })
        .set(bevy::app::ScheduleRunnerPlugin::run_once())
}

/// Ensures headless `MinimalPlugins` apps have the non-GPU asset/input primitives needed by
/// `StreamingPlugin`, `GameplayPlugin`, `AssemblyViewPlugin`, `HudPlugin`, `AudioPlugin`, and `SavePlugin`.
pub fn ensure_headless_primitives(app: &mut App) {
    if !app.is_plugin_added::<AssetPlugin>() {
        app.add_plugins(AssetPlugin::default());
    }
    if !app.world().contains_resource::<Assets<Mesh>>() {
        app.init_asset::<Mesh>();
    }
    if !app.world().contains_resource::<Assets<StandardMaterial>>() {
        app.init_asset::<StandardMaterial>();
    }
    if !app.world().contains_resource::<Assets<Image>>() {
        app.init_asset::<Image>();
    }
    if !app.world().contains_resource::<Assets<AudioSource>>() {
        app.init_asset::<AudioSource>();
    }
    if !app
        .world()
        .contains_resource::<Assets<bevy::gltf::GltfMaterial>>()
    {
        app.init_asset::<bevy::gltf::GltfMaterial>();
    }
    if !app.world().contains_resource::<Assets<bevy::gltf::Gltf>>() {
        app.init_asset::<bevy::gltf::Gltf>();
    }
    if !app
        .world()
        .contains_resource::<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>()
    {
        app.init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>();
    }
    if !app
        .world()
        .contains_resource::<Assets<bevy::world_serialization::WorldAsset>>()
    {
        app.init_asset::<bevy::world_serialization::WorldAsset>();
    }
    if !app
        .world()
        .contains_resource::<Assets<bevy::light::atmosphere::ScatteringMedium>>()
    {
        app.init_asset::<bevy::light::atmosphere::ScatteringMedium>();
    }
    if !app
        .world()
        .contains_resource::<Assets<assembly_view::surfaces::WaterMaterial>>()
    {
        app.init_asset::<assembly_view::surfaces::WaterMaterial>();
    }
    if !app
        .world()
        .contains_resource::<Assets<assembly_view::surfaces::PatchyWetnessMaterial>>()
    {
        app.init_asset::<assembly_view::surfaces::PatchyWetnessMaterial>();
    }
    if !app
        .world()
        .contains_resource::<Assets<assembly_view::surfaces::FacadeWeatheringMaterial>>()
    {
        app.init_asset::<assembly_view::surfaces::FacadeWeatheringMaterial>();
    }
    if !app.world().contains_resource::<Assets<AnimationGraph>>() {
        app.init_asset::<AnimationGraph>();
    }
    if !app.world().contains_resource::<Assets<AnimationClip>>() {
        app.init_asset::<AnimationClip>();
    }
    if !app
        .world()
        .contains_resource::<Assets<assembly_view::outdoors::GrassWindMaterial>>()
    {
        app.init_asset::<assembly_view::outdoors::GrassWindMaterial>();
    }
    if !app
        .world()
        .contains_resource::<Assets<bevy::render::storage::ShaderBuffer>>()
    {
        app.init_asset::<bevy::render::storage::ShaderBuffer>();
    }
    if !app
        .world()
        .contains_resource::<Assets<city_block_indirect::GpuIndirectFacadeMaterial>>()
    {
        app.init_asset::<city_block_indirect::GpuIndirectFacadeMaterial>();
    }
    if !app
        .world()
        .contains_resource::<Assets<assembly_view::inhabited::CharacterPaletteMaterial>>()
    {
        app.init_asset::<assembly_view::inhabited::CharacterPaletteMaterial>();
    }
    if !app
        .world()
        .contains_resource::<Assets<assembly_view::crowd::CrowdVatMaterial>>()
    {
        app.init_asset::<assembly_view::crowd::CrowdVatMaterial>();
    }
    if !app
        .world()
        .contains_resource::<Assets<assembly_view::crowd::CrowdImpostorMaterial>>()
    {
        app.init_asset::<assembly_view::crowd::CrowdImpostorMaterial>();
    }
    if !app.world().contains_resource::<ButtonInput<KeyCode>>() {
        app.init_resource::<ButtonInput<KeyCode>>();
    }
    if !app.world().contains_resource::<ButtonInput<MouseButton>>() {
        app.init_resource::<ButtonInput<MouseButton>>();
    }
    if !app.world().contains_resource::<Messages<MouseWheel>>() {
        app.add_message::<MouseWheel>();
    }
    if !app
        .world()
        .contains_resource::<Messages<bevy::input::keyboard::KeyboardInput>>()
    {
        app.add_message::<bevy::input::keyboard::KeyboardInput>();
    }
    if !app.world().contains_resource::<ActiveKit>() {
        app.init_resource::<ActiveKit>();
    }
    if !app.world().contains_resource::<LaunchVisuals>() {
        app.init_resource::<LaunchVisuals>();
    }
    if !app.world().contains_resource::<ViewAssets>() {
        let kit = app.world().resource::<ActiveKit>().0.clone();
        let asset_server = app.world().resource::<AssetServer>().clone();
        app.world_mut()
            .resource_scope(|world, mut materials: Mut<Assets<StandardMaterial>>| {
                let assets = ViewAssets::new(&kit, &mut materials, &asset_server);
                world.insert_resource(assets);
            });
    }
}

/// Composable bundle of all client gameplay/world/view/HUD/audio/save plugins.
pub struct ClientPlugins {
    pub open_inventory: bool,
    pub hide_hud: bool,
    pub enable_sound_bank: bool,
}

impl Default for ClientPlugins {
    fn default() -> Self {
        Self {
            open_inventory: false,
            hide_hud: false,
            enable_sound_bank: true,
        }
    }
}

impl Plugin for ClientPlugins {
    fn build(&self, app: &mut App) {
        configure_sim_sets(app);
        app.init_resource::<ActiveKit>()
            .init_resource::<LaunchVisuals>()
            .init_resource::<HorizonNavState>()
            .add_plugins((
                StreamingPlugin,
                expedition_tour::ExpeditionTourPlugin,
                GameplayPlugin {
                    open_inventory: self.open_inventory,
                },
                AssemblyViewPlugin,
                lighting_cycle::CircadianLightingPlugin,
                rain::RainPlugin,
                clouds::CloudsPlugin,
                hero_v2_showcase::HeroV2ShowcasePlugin,
                assembly_view::proc_interior::ProcInteriorShowcasePlugin,
                assembly_view::signage::DiegeticSignagePlugin,
                assembly_view::ambient_vfx::AmbientVfxPlugin,
                assembly_view::cloth_sim::ClothSimPlugin,
            ))
            .add_plugins((
                city_block_indirect::CityBlockIndirectPlugin::live(),
                HudPlugin {
                    hidden: self.hide_hud,
                },
                trajectory_hud::TrajectoryHudPlugin,
                alpine_hud::AlpineHudPlugin,
                life_sim_hud::LifeSimHudPlugin,
                gameplay_panel::GameplayPanelPlugin,
                cinema_scope::CinemaScopePlugin,
                character_registry::CharacterRegistryPlugin,
                character_cast::CharacterCastPlugin,
                sku_interaction_fx::SkuInteractionFxPlugin,
                region_map_ui::RegionMapPlugin,
                AudioPlugin {
                    enable_sound_bank: self.enable_sound_bank,
                },
                SavePlugin,
            ))
            .add_systems(
                Update,
                (
                    gate_occlusion_cue
                        .in_set(SimSet::Cutaway)
                        .after(assembly_view::update_occlusion_cue)
                        .run_if(resource_exists::<Expedition>)
                        .run_if(native_movie::fixed::gameplay_step),
                    draw_inspected_npc_trajectory_gizmos
                        .in_set(SimSet::Hud)
                        .after(life_sim_hud::LifeSimHudSet)
                        .run_if(resource_exists::<Expedition>)
                        .run_if(native_movie::fixed::gameplay_step),
                    sync_editorial_sunlight_hook
                        .in_set(SimSet::Hud)
                        .after(region_map_ui::RegionMapHudSet)
                        .after(hud::update_hud)
                        .before(hud::sync_editorial_hud)
                        .run_if(resource_exists::<Expedition>)
                        .run_if(native_movie::fixed::gameplay_step),
                ),
            );
    }
}

/// Pure physical sunlight-hours & active interior area root glue (`P22`): feeds
/// [`camera_lens::compute_direct_sunlight_hours_day`] into [`hud::EditorialViewHudHook`] for the
/// compact LINDEN interior readout while keeping outdoors cleanly hidden.
fn sync_editorial_sunlight_hook(
    expedition: Option<Res<Expedition>>,
    mut hook: ResMut<hud::EditorialViewHudHook>,
    mut cache: Local<Option<(Point, i8, u16, bool, bool)>>,
) {
    let Some(expedition) = expedition else {
        return;
    };
    if expedition.is_archviz() && hook.plan_mode_active {
        hook.plan_mode_active = false;
    }
    let player_tile = expedition.world.player();
    let level = expedition.world.player_level();
    let day_of_year = (expedition.world.world_clock().day_of_year % 365).max(1);
    let key = (
        player_tile,
        level,
        day_of_year,
        expedition.force_exterior,
        expedition.world.is_indoors(),
    );
    if *cache == Some(key) {
        return;
    }
    *cache = Some(key);

    if let Some((report, area_m2)) = compute_active_interior_sunlight_report(&expedition) {
        hook.direct_sun_hours = Some(report.hours_day);
        hook.direct_sun_label = Some(report.label);
        hook.unit_area_m2 = Some(area_m2);
    } else {
        hook.direct_sun_hours = None;
        hook.direct_sun_label = None;
        hook.unit_area_m2 = None;
    }
}

/// Evaluate horizon-occluded [`camera_lens::DirectSunReport`] and real interior floor area (`m²`)
/// for the active inspected building or nearby showcase rotated interior (`None` strictly outdoors).
pub(crate) fn compute_active_interior_sunlight_report(
    expedition: &Expedition,
) -> Option<(camera_lens::DirectSunReport, f32)> {
    const SITE_LATITUDE_DEG: f32 = 46.5;
    let level = expedition.world.player_level();
    let day_of_year = (expedition.world.world_clock().day_of_year % 365).max(1);
    let player_tile = expedition.world.player();

    let sample_canyon_obstacle =
        |origin_x: f64, origin_z: f64, sill_h_m: f32, az_deg: f32| -> (f32, f32) {
            let sandbox_world::WorldSource::Region(region) = expedition.world.worldgen() else {
                return (0.0, f32::INFINITY);
            };
            let az = az_deg.to_radians();
            let dx = f64::from(az.sin());
            let dz = f64::from(-az.cos());
            let mut best_angle = 0.0_f32;
            let mut best_h = 0.0_f32;
            let mut best_d = f32::INFINITY;
            let center_chunk = Point::new(origin_x.round() as i32, origin_z.round() as i32).chunk();
            for cdz in -1..=1 {
                for cdx in -1..=1 {
                    for b in region.non_grid_buildings_in_chunk(ChunkCoord::new(
                        center_chunk.x + cdx,
                        center_chunk.y + cdz,
                    )) {
                        let rx = b.obb.center[0] - origin_x;
                        let rz = b.obb.center[1] - origin_z;
                        let along = rx * dx + rz * dz;
                        if along <= 3.0 || along > 48.0 {
                            continue;
                        }
                        let cross = (rx * -dz + rz * dx).abs();
                        let radius = b.obb.half_extents[0].hypot(b.obb.half_extents[1]);
                        if cross > radius + 3.0 {
                            continue;
                        }
                        let gap = (along - radius).max(3.5) as f32;
                        let roof_h = f32::from(b.storeys.max(1)) * 3.15;
                        let rel_h = (roof_h - sill_h_m).max(0.0);
                        let elev = rel_h / gap;
                        if elev > best_angle {
                            best_angle = elev;
                            best_h = rel_h;
                            best_d = gap;
                        }
                    }
                }
            }
            (best_h, best_d)
        };

    if !expedition.force_exterior
        && let Some(plan) = expedition.world.active_building_plan()
        && let Some(storeys) = expedition.world.active_interior()
        && let Some(floor) = storeys.floor(level)
    {
        let room_cells = floor
            .cells
            .iter()
            .filter(|c| {
                matches!(
                    c.kind,
                    worldgen::storeys::FloorCellKind::Room(_)
                        | worldgen::storeys::FloorCellKind::Door
                )
            })
            .count();
        let area_m2 = (room_cells.max(12)) as f32;
        if level < 0 {
            return Some((
                camera_lens::compute_direct_sunlight_hours_day(
                    &[],
                    &[],
                    &[],
                    SITE_LATITUDE_DEG,
                    day_of_year,
                ),
                area_m2,
            ));
        }
        let cx = floor
            .cells
            .iter()
            .map(|c| f64::from(c.point.x))
            .sum::<f64>()
            / floor.cells.len().max(1) as f64;
        let cz = floor
            .cells
            .iter()
            .map(|c| f64::from(c.point.y))
            .sum::<f64>()
            / floor.cells.len().max(1) as f64;
        let sill_h = assembly_view::storey_elevation(plan.kind, level) + 1.1;
        let aspects = [
            camera_lens::ASPECT_SOUTH_DEG,
            camera_lens::ASPECT_EAST_DEG,
            camera_lens::ASPECT_WEST_DEG,
        ];
        let mut nh = [0.0_f32; 3];
        let mut nd = [f32::INFINITY; 3];
        for (i, &az) in aspects.iter().enumerate() {
            let (h, d) = sample_canyon_obstacle(cx, cz, sill_h, az);
            nh[i] = h;
            nd[i] = d;
        }
        let report = camera_lens::compute_direct_sunlight_hours_day(
            &aspects,
            &nh,
            &nd,
            SITE_LATITUDE_DEG,
            day_of_year,
        );
        return Some((report, area_m2));
    }

    if !expedition.force_exterior
        && let Some(ng) = expedition.world.active_non_grid_building()
    {
        let w = (ng.obb.half_extents[0] * 2.0 - 0.36).max(3.0) as f32;
        let d = (ng.obb.half_extents[1] * 2.0 - 0.36).max(3.0) as f32;
        let area_m2 = (w * d).clamp(12.0, 2400.0);
        if level < 0 {
            return Some((
                camera_lens::compute_direct_sunlight_hours_day(
                    &[],
                    &[],
                    &[],
                    SITE_LATITUDE_DEG,
                    day_of_year,
                ),
                area_m2,
            ));
        }
        let ang_deg = (ng.obb.angle_rad as f32).to_degrees();
        let aspects = [
            (180.0 - ang_deg).rem_euclid(360.0),
            (90.0 - ang_deg).rem_euclid(360.0),
        ];
        let sill_h =
            f32::from(level.max(0) as u8) * assembly_view::non_grid_storey_height(&ng) + 1.1;
        let mut nh = [0.0_f32; 2];
        let mut nd = [f32::INFINITY; 2];
        for (i, &az) in aspects.iter().enumerate() {
            let (h, d) = sample_canyon_obstacle(ng.obb.center[0], ng.obb.center[1], sill_h, az);
            nh[i] = h;
            nd[i] = d;
        }
        let report = camera_lens::compute_direct_sunlight_hours_day(
            &aspects,
            &nh,
            &nd,
            SITE_LATITUDE_DEG,
            day_of_year,
        );
        return Some((report, area_m2));
    }

    if !expedition.force_exterior
        && let sandbox_world::WorldSource::Region(region) = expedition.world.worldgen()
        && region.features().pcg_v2
        && let Some(urb) = region
            .urban_ribbon_atlas()
            .interiors()
            .iter()
            .filter_map(|u| {
                let d = (f64::from(player_tile.x) - u.frame.obb.center[0])
                    .hypot(f64::from(player_tile.y) - u.frame.obb.center[1]);
                (d <= 18.0).then_some((d, u))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, u)| u)
    {
        let w = (urb.frame.obb.half_extents[0] * 2.0 - 0.36).max(4.0) as f32;
        let d = (urb.frame.obb.half_extents[1] * 2.0 - 0.36).max(4.0) as f32;
        let area_m2 = (w * d).clamp(16.0, 1200.0);
        let front_pt = urb.frame.local_to_world([0.0, -1.0]);
        let fdx = (front_pt[0] - urb.frame.obb.center[0]) as f32;
        let fdz = (front_pt[1] - urb.frame.obb.center[1]) as f32;
        let front_az = fdx.atan2(-fdz).to_degrees().rem_euclid(360.0);
        let side_az = (front_az + 90.0).rem_euclid(360.0);
        let aspects = [front_az, side_az];
        let mut nh = [0.0_f32; 2];
        let mut nd = [f32::INFINITY; 2];
        for (i, &az) in aspects.iter().enumerate() {
            let (h, dist) =
                sample_canyon_obstacle(urb.frame.obb.center[0], urb.frame.obb.center[1], 1.35, az);
            nh[i] = h;
            nd[i] = dist;
        }
        let report = camera_lens::compute_direct_sunlight_hours_day(
            &aspects,
            &nh,
            &nd,
            SITE_LATITUDE_DEG,
            day_of_year,
        );
        return Some((report, area_m2));
    }

    None
}

/// Compute the active top-down orthographic architectural `Plan` camera pose (`P22`) for
/// `--camera-mode plan`, automatically framing the active interior or nearby showcase footprint
/// horizontally aligned to the building's primary axes.
pub(crate) fn compute_active_plan_camera_pose(
    expedition: &Expedition,
    subject: Vec3,
    viewport_aspect: f32,
) -> camera_lens::PlanCameraPose {
    let render_offset = ground(expedition.render_origin);
    let level = expedition.world.player_level();
    let (plan_focus, footprint_m, yaw_rad) = if !expedition.force_exterior
        && let Some(storeys) = expedition.world.active_interior()
        && let Some(floor) = storeys.floor(level)
        && !floor.cells.is_empty()
    {
        let min_x = floor.cells.iter().map(|c| c.point.x).min().unwrap_or(0) as f32;
        let max_x = floor.cells.iter().map(|c| c.point.x).max().unwrap_or(0) as f32;
        let min_z = floor.cells.iter().map(|c| c.point.y).min().unwrap_or(0) as f32;
        let max_z = floor.cells.iter().map(|c| c.point.y).max().unwrap_or(0) as f32;
        let cx = 0.5 * (min_x + max_x) - render_offset.x;
        let cz = 0.5 * (min_z + max_z) - render_offset.z;
        (
            Vec3::new(cx, subject.y, cz),
            Vec2::new(
                (max_x - min_x + 4.0).max(10.0),
                (max_z - min_z + 4.0).max(10.0),
            ),
            0.0,
        )
    } else if !expedition.force_exterior
        && let Some(ng) = expedition.world.active_non_grid_building()
    {
        let cx = ng.obb.center[0] as f32 - render_offset.x;
        let cz = ng.obb.center[1] as f32 - render_offset.z;
        (
            Vec3::new(cx, subject.y, cz),
            Vec2::new(
                (ng.obb.half_extents[0] * 2.0 + 4.0).max(10.0) as f32,
                (ng.obb.half_extents[1] * 2.0 + 4.0).max(10.0) as f32,
            ),
            -(ng.obb.angle_rad as f32),
        )
    } else if !expedition.force_exterior
        && let sandbox_world::WorldSource::Region(region) = expedition.world.worldgen()
        && region.features().pcg_v2
        && let Some(urb) = {
            let p0 = expedition.world.player();
            region
                .urban_ribbon_atlas()
                .interiors()
                .iter()
                .filter_map(|u| {
                    let d = (f64::from(p0.x) - u.frame.obb.center[0])
                        .hypot(f64::from(p0.y) - u.frame.obb.center[1]);
                    (d <= 18.0).then_some((d, u))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, u)| u)
        }
    {
        let cx = urb.frame.obb.center[0] as f32 - render_offset.x;
        let cz = urb.frame.obb.center[1] as f32 - render_offset.z;
        (
            Vec3::new(cx, subject.y, cz),
            Vec2::new(
                (urb.frame.obb.half_extents[0] * 2.0 + 4.0).max(10.0) as f32,
                (urb.frame.obb.half_extents[1] * 2.0 + 4.0).max(10.0) as f32,
            ),
            -(urb.frame.obb.angle_rad as f32),
        )
    } else {
        (subject, Vec2::new(22.0, 18.0), 0.0)
    };

    let zoom_scale = (expedition.zoom / STANDARD_ZOOM).clamp(0.45, 3.0);
    camera_lens::compute_plan_camera_pose(camera_lens::PlanCameraSpec {
        focus: plan_focus,
        footprint_m,
        viewport_aspect,
        yaw_rad,
        padding_factor: 1.42,
        altitude_m: 64.0,
        zoom_scale,
    })
}

/// Unobstructed architectural courtyard vantage for `--visit civic-group-circle --camera-mode archviz`
/// (`Plate B`): frames the reflecting water basin, twin dark-rimmed tree-island planters, cedar
/// pergola, limestone clock stele, and all 5 shoe-flush `PlazaCouncilHuddle` citizens cleanly
/// clear of foreground torso or corner-planter occlusion.
pub(crate) fn civic_group_circle_archviz_pose(expedition: &Expedition) -> Option<Transform> {
    if expedition.force_exterior {
        return None;
    }
    let sandbox_world::WorldSource::Region(region) = expedition.world.worldgen() else {
        return None;
    };
    let plaza = region.first_third_place(worldgen::regional::ThirdPlaceKind::CivicPlaza)?;
    let base_wx = plaza.min.x as f32 - 0.5;
    let base_wz = plaza.min.y as f32 - 0.5;
    let p0 = expedition.world.player();
    let dist_center = (p0.x as f32 - (base_wx + 8.0)).hypot(p0.y as f32 - (base_wz + 8.0));
    if dist_center > 24.0 {
        return None;
    }

    let render_offset = ground(expedition.render_origin);
    // Open SW promenade apron (`local (5.85, 14.15)`): `>= 1.7 m` east of SW corner planter and
    // `~7.6 m` SW of `PlazaCouncilHuddle` (`local (11.75, 9.35)`), with elevated architectural
    // sightline looking down across the reflecting basin (`local (8.0, 8.0)`).
    let eye_lx = base_wx + 5.85 - render_offset.x;
    let eye_lz = base_wz + 14.15 - render_offset.z;
    let eye_ground_y =
        rendered_walkable_surface_y(&expedition.world, expedition.render_origin, eye_lx, eye_lz);
    let eye = Vec3::new(
        eye_lx,
        eye_ground_y + (expedition.archviz_eye_height_m + 0.42).clamp(1.65, 2.55),
        eye_lz,
    );
    let target = Vec3::new(
        base_wx + 9.35 - render_offset.x,
        eye_ground_y + 0.92,
        base_wz + 8.05 - render_offset.z,
    );
    let delta = target - eye;
    let orbit_rad = if expedition.camera_orbit_deg.abs() > 0.01 {
        let t = (expedition.camera_orbit_elapsed / 12.0).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        smooth * expedition.camera_orbit_deg.to_radians()
    } else {
        0.0
    };
    let auto_yaw = (-delta.x).atan2(-delta.z);
    let auto_pitch = (delta.y / Vec2::new(delta.x, delta.z).length().max(0.25)).atan();
    let yaw = expedition
        .archviz_yaw_deg
        .map_or(auto_yaw, |d| d.to_radians())
        + orbit_rad;
    let pitch = if expedition.archviz_pitch_deg.abs() > 0.01 {
        expedition.archviz_pitch_deg.clamp(-45.0, 45.0).to_radians()
    } else {
        auto_pitch
    };
    let rot = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
    Some(Transform::from_translation(eye).with_rotation(rot))
}

/// Active primary 3D camera projection & framing mode.
///
/// Two-mode operating model:
/// - [`CameraMode::Orthographic`] (**Default**): Original Project Zomboid-style isometric tactical
///   gameplay view with foreground wall cutaways and crisp top-down legibility.
/// - [`CameraMode::ArchVizPerspective`]: Two-point perspective dev, maintenance & showcase view
///   with uncut walls, `F7` live telemetry/completion HUD, `F8` Steadicam follow-cam & `35mm` DoF.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum CameraMode {
    #[default]
    Orthographic,
    ArchVizPerspective,
}

pub(crate) const WALK_CAMERA_DISTANCE_M: f32 = 2.8;

impl CameraMode {
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Orthographic => "ISO (PZ)",
            Self::ArchVizPerspective => "ARCHVIZ (DEV)",
        }
    }

    pub const fn is_isometric_default(self) -> bool {
        matches!(self, Self::Orthographic)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CastleVisitFocus {
    Bridge,
    Arrival,
    Courtyard,
    GreatHall,
    Spa,
    Suite,
}

/// Player-pinned regional landmark or custom waypoint driving the Horizon Bearing Strip,
/// `[M]` Atlas highlight, live route polyline, and diegetic 3D Horizon Beacon.
#[derive(Clone, Debug, PartialEq)]
pub struct PinnedLandmark {
    pub id: Option<worldgen::LandmarkId>,
    pub kind: Option<worldgen::LandmarkKind>,
    pub title: String,
    pub anchor: Point,
    pub arrival_portal: Point,
    pub elevation_m: f32,
    pub silhouette_height_m: f32,
}

impl PinnedLandmark {
    pub fn from_regional(lm: &worldgen::RegionalLandmark) -> Self {
        Self {
            id: Some(lm.id),
            kind: Some(lm.kind),
            title: lm.title.clone(),
            anchor: lm.anchor,
            arrival_portal: lm.arrival_portal,
            elevation_m: lm.elevation_m,
            silhouette_height_m: lm.silhouette_height_m,
        }
    }
}

/// Long-horizon corridor routing, pinned regional landmark, and non-blocking `0.22 s`
/// door-handle reach state. Stored in a dedicated ECS resource so `Expedition`'s field layout
/// stays backwards-compatible for existing save/restore fixtures and tests.
#[derive(Resource, Default, Clone, Debug)]
pub struct HorizonNavState {
    pub long_route: Option<sandbox_world::nav::LongHorizonRoute>,
    pub pinned_landmark: Option<PinnedLandmark>,
    pub door_reach: Option<explorer_figure::DoorReachMotion>,
    pub restore_epoch: u64,
}

impl HorizonNavState {
    /// Drop transient path/reach state whenever an F9/cold world restore advances `epoch`.
    pub fn sync_restore_epoch(&mut self, epoch: u64) {
        if self.restore_epoch != epoch {
            self.restore_epoch = epoch;
            self.long_route = None;
            self.door_reach = None;
        }
    }
}

#[derive(Resource)]
pub struct Expedition {
    // Presentation layers consume this once per successful cold or in-session restore.
    pub view_restore_epoch: u64,
    pub(crate) desk_draft: Option<household_desk::Draft>,
    pub(crate) sounds: Vec<footfall_audio::Sound>,
    pub(crate) plant_motion: Option<houseplants::TransferMotion>,
    pub(crate) shelf_reach: Option<explorer_figure::ShelfReach>,
    pub(crate) getting_up: Option<assembly_view::GettingUp>,
    pub(crate) bread: shop_encounter::Conversation,
    pub(crate) visit: shop_menu::Visit,
    pub(crate) wall_transfer: Option<gameplay::WallTransfer>,
    pub ordinary_play: bool,
    pub hotel_camera: bool,
    pub archived_suite_camera: bool,
    pub survey_label: Option<&'static str>,
    pub world: Sandbox,
    pub views: BTreeMap<ChunkCoord, ChunkView>,
    pub dirty: BTreeSet<ChunkCoord>,
    pub path: VecDeque<Point>,
    pub save_path: PathBuf,
    pub capture_dir: PathBuf,
    pub capture_image: Option<Handle<Image>>,
    pub status: String,
    pub step_cooldown: f32,
    pub zoom: f32,
    pub camera_scale: f32,
    pub camera_focus: Option<Vec3>,
    pub studio_camera_offset: Option<Vec3>,
    pub room_camera_turn: u8,
    pub camera_turn_override: Option<u8>,
    pub camera_orbit_deg: f32,
    pub camera_orbit_elapsed: f32,
    pub camera_mode: CameraMode,
    pub archviz_fov_deg: f32,
    pub archviz_eye_height_m: f32,
    /// Requested outdoor follow distance. Zero places the lens above the player.
    pub archviz_walk_distance_m: f32,
    pub archviz_yaw_deg: Option<f32>,
    pub archviz_pitch_deg: f32,
    pub foreground_cutaways_enabled: bool,
    pub force_exterior: bool,
    pub(crate) stair_motion: Option<StairMotion>,
    pub(crate) door_transfer: Option<transit::DoorTransfer>,
    pub distance_walked: u32,
    pub visited: VisitedChunks,
    pub evictions: usize,
    pub render_origin: Point,
    pub origin_shifts: u32,
    pub camera_snap: bool,
    pub proc_interior: Option<assembly_view::proc_interior::ProcInteriorShowcaseConfig>,
    pub castle_focus: Option<CastleVisitFocus>,
}

impl Expedition {
    pub fn is_archviz(&self) -> bool {
        self.camera_mode == CameraMode::ArchVizPerspective
    }

    pub fn uses_world_fxaa(&self) -> bool {
        false
    }

    pub fn in_furnished_dwelling(&self) -> bool {
        self.studio_camera_offset.is_none()
            && self.world.player_level() > 0
            && self.world.generation_version()
                >= worldgen::regional::HOUSEHOLD_ACTIVITY_REGION_GENERATOR_VERSION
            && self
                .world
                .active_interior()
                .and_then(|s| s.upper_home.get(&self.world.player_level()))
                .is_some_and(|rooms| !rooms.is_empty())
    }

    pub fn in_fitted_kitchen(&self) -> bool {
        let level = self.world.player_level();
        self.world.active_interior().is_some_and(|plan| {
            !plan.kitchen_runs(level).is_empty()
                && plan
                    .floor(level)
                    .and_then(|floor| floor.cell(self.world.player()))
                    == Some(worldgen::storeys::FloorCellKind::Room(
                        worldgen::RoomKind::Kitchen,
                    ))
        })
    }

    pub fn in_fitted_domestic_room(&self) -> bool {
        use worldgen::{RoomKind, storeys::FloorCellKind};

        let level = self.world.player_level();
        let point = self.world.player();
        self.world.active_building_plan().is_some_and(|plan| {
            let rooms = plan.domestic_rooms(level);
            !rooms.is_empty()
                && plan
                    .resolved_storeys
                    .as_deref()
                    .and_then(|s| s.floor(level))
                    .is_some_and(|floor| {
                        if !matches!(
                            floor.cell(point),
                            Some(FloorCellKind::Room(RoomKind::Bath | RoomKind::Rest))
                        ) {
                            return false;
                        }
                        let region = floor.room_region(point, |_| true);
                        rooms.iter().any(|room| {
                            region.contains(&room.anchor)
                                || room
                                    .bedroom
                                    .as_ref()
                                    .and_then(|bedroom| bedroom.subdivision.as_ref())
                                    .is_some_and(|suite| {
                                        suite
                                            .rooms
                                            .iter()
                                            .any(|room| room.cells.binary_search(&point).is_ok())
                                    })
                        })
                    })
        })
    }

    pub fn in_lodging_suite(&self) -> bool {
        use sandbox_world::WorldSource;
        use worldgen::{
            BuildingKind,
            hall_hotel::HallHotelSpace,
            hotel::HotelSpace,
            regional::{
                GUEST_SUITE_REGION_GENERATOR_VERSION, LODGING_PORCELAIN_REGION_GENERATOR_VERSION,
            },
        };

        let version = self.world.generation_version();
        let level = self.world.player_level();
        if level <= 0
            || (version < GUEST_SUITE_REGION_GENERATOR_VERSION
                && !(self.archived_suite_camera
                    && version == LODGING_PORCELAIN_REGION_GENERATOR_VERSION))
            || self.world.active_building_kind() != Some(BuildingKind::Hotel)
        {
            return false;
        }
        let WorldSource::Region(region) = self.world.worldgen() else {
            return false;
        };
        let point = self.world.player();
        let seed = self.world.seed();
        region.hotel_building_on(point, level).is_some_and(|hotel| {
            matches!(
                hotel.site.space_at(seed, point, level),
                Some(HotelSpace::Guest { .. } | HotelSpace::Bath { .. })
            )
        }) || region
            .hall_hotel_building_on(point, level)
            .is_some_and(|hotel| {
                matches!(
                    hotel.site.space_at(seed, point, level),
                    Some(HallHotelSpace::Guest { .. } | HallHotelSpace::Bath { .. })
                )
            })
    }

    pub fn in_fitted_exam(&self) -> bool {
        use sandbox_world::WorldSource;
        use worldgen::{BuildingKind, RoomKind, storeys::FloorCellKind};

        let WorldSource::Region(region) = self.world.worldgen() else {
            return false;
        };
        let Some(plan) = self
            .world
            .active_building_plan()
            .filter(|p| p.kind == BuildingKind::Hospital)
        else {
            return false;
        };
        let level = self.world.player_level();
        let groups = region.medical_exam_workgroups(plan.id);
        !groups.is_empty()
            && self
                .world
                .active_interior()
                .and_then(|s| s.floor(level))
                .is_some_and(|floor| {
                    let eye = self.world.player();
                    if floor.cell(eye) != Some(FloorCellKind::Room(RoomKind::Examination)) {
                        return false;
                    }
                    let room = floor.room_region(eye, |_| true);
                    groups
                        .iter()
                        .any(|group| group.room.level == level && room.contains(&group.room.point))
                })
    }

    pub fn passage_inward(&self) -> Option<[i32; 2]> {
        if self.world.player_level() != 0 || self.studio_camera_offset.is_some() {
            return None;
        }
        let sandbox_world::WorldSource::Region(region) = self.world.worldgen() else {
            return None;
        };
        Some(region.works_passage_at(self.world.player())?.inward)
    }

    pub fn at_neighborhood_cinema(&self) -> bool {
        let sandbox_world::WorldSource::Region(region) = self.world.worldgen() else {
            return false;
        };
        if let Some(plan) = self.world.active_building_plan() {
            return region.urban_cinema_access(plan.id).is_some();
        }
        let player = self.world.player();
        self.world.player_level() == 0
            && region
                .urban_cinema_accesses()
                .any(|site| site.street_to_door.contains(&player))
    }

    pub fn at_dual_bay_warehouse(&self) -> bool {
        use sandbox_world::WorldSource;
        use worldgen::regional::DUAL_BAY_WAREHOUSE_REGION_GENERATOR_VERSION;
        let WorldSource::Region(region) = self.world.worldgen() else {
            return false;
        };
        if self.world.generation_version() < DUAL_BAY_WAREHOUSE_REGION_GENERATOR_VERSION
            || self.world.player_level() != 0
        {
            return false;
        }
        let player = self.world.player();
        if let Some(inside) = region.works_tenant_at(player) {
            return inside.loading_bays().nth(1).is_some();
        }
        region
            .works_districts()
            .iter()
            .flat_map(|district| &district.tenants)
            .any(|address| {
                address.loading_bays().nth(1).is_some()
                    && address.loading_bays().any(|bay| {
                        bay.anchor
                            .x
                            .abs_diff(player.x)
                            .saturating_add(bay.anchor.y.abs_diff(player.y))
                            <= 12
                    })
            })
    }

    pub fn in_hospital_reception(&self) -> bool {
        use worldgen::{BuildingKind, RoomKind, storeys::FloorCellKind};
        if self.world.player_level() != 0 {
            return false;
        }
        let Some(plan) = self.world.active_building_plan() else {
            return false;
        };
        if plan.kind != BuildingKind::Hospital {
            return false;
        }
        let Some(floor) = plan
            .resolved_storeys
            .as_ref()
            .and_then(|plan| plan.floor(0))
        else {
            return false;
        };
        let at = self.world.player();
        let reception = Some(FloorCellKind::Room(RoomKind::Reception));
        floor.cell(at) == reception
            || floor.cell(at) == Some(FloorCellKind::Door)
                && [(1, 0), (0, 1), (-1, 0), (0, -1)]
                    .into_iter()
                    .any(|(dx, dy)| floor.cell(Point::new(at.x + dx, at.y + dy)) == reception)
    }

    pub fn can_turn_camera(&self) -> bool {
        self.world.on_service_roof()
            || self.in_furnished_dwelling()
            || construction::yard(&self.world).is_some()
            || corrugated::site(&self.world).is_some()
            || preserves_market::active(&self.world).is_some()
            || oilseed::yard_inward(&self.world).is_some()
            || postal::active_branch(&self.world).is_some()
            || (self.studio_camera_offset.is_none()
                && postal::collection_inward(&self.world).is_some())
            || laundry::active_plan(&self.world).is_some()
            || library_print::active_room(&self.world).is_some()
            || airport_link::view_offset(&self.world, 0).is_some()
            || airport_passenger_hall::view_offset(&self.world, 0).is_some()
            || airport_coach::view_offset(&self.world, 0).is_some()
            || subway_transfer::view_offset(&self.world, 0).is_some()
            || assembly_view::hospital_lift::near(&self.world)
            || self.passage_inward().is_some()
            || self.approach_forward().is_some()
            || self.hotel_service_inward().is_some()
            || matches!(self.world.worldgen(), sandbox_world::WorldSource::Region(region)
                if self.world.active_building_plan().is_some_and(|plan| region.vocational_site(plan.id).is_some() || region.feed_mill(plan.id).is_some() || region.livestock_farm(plan.id).is_some()))
            || (self.studio_camera_offset.is_none()
                && (self.in_fitted_kitchen()
                    || self.in_fitted_domestic_room()
                    || self.in_lodging_suite()
                    || self.in_fitted_exam()
                    || self.in_hospital_reception()
                    || self.at_neighborhood_cinema()
                    || self.at_dual_bay_warehouse()
                    || room_probes::near_highstreet(&self.world)))
    }

    pub fn hotel_service_inward(&self) -> Option<Vec3> {
        if self.world.generation_version()
            < worldgen::regional::HOTEL_SERVICE_CORRIDOR_REGION_GENERATOR_VERSION
            || self.world.player_level() != 0
        {
            return None;
        }
        let sandbox_world::WorldSource::Region(region) = self.world.worldgen() else {
            return None;
        };
        let plan = self.world.active_building_plan()?;
        let hotel = region.hotel_building_at(plan.id)?;
        let corridor = hotel.service_corridor()?;
        if hotel.site.entrance != plan.id || !corridor.contains(self.world.player()) {
            return None;
        }
        let a = corridor.rows.first()?[0];
        let b = corridor.rows.last()?[0];
        Some(Vec3::new(
            (b.x - a.x).signum() as f32,
            0.,
            (b.y - a.y).signum() as f32,
        ))
    }

    pub fn approach_forward(&self) -> Option<Vec3> {
        use sandbox_world::WorldSource;
        use worldgen::regional::{TractTile, WAREHOUSE_KEEPER_REGION_GENERATOR_VERSION};
        let WorldSource::Region(region) = self.world.worldgen() else {
            return None;
        };
        if self.world.generation_version() < WAREHOUSE_KEEPER_REGION_GENERATOR_VERSION
            || self.world.player_level() != 0
        {
            return None;
        }
        let player = self.world.player();
        let district = region.urban_district_at(player)?;
        let [dx, dy] = district.forward;
        let station = (player.x - district.id.x) * dx + (player.y - district.id.y) * dy;
        (station <= 0 && district.tile(player) == Some(TractTile::Street))
            .then_some(Vec3::new(dx as f32, 0., dy as f32))
    }

    pub fn view_offset(&self) -> Option<Vec3> {
        if self.camera_turn_override.is_some() || self.camera_orbit_deg.abs() > 0.01 {
            let base = self
                .studio_camera_offset
                .unwrap_or(if self.world.player_level() < 0 {
                    CELLAR_CAMERA_OFFSET
                } else {
                    CAMERA_OFFSET
                });
            let base_yaw = std::f32::consts::FRAC_PI_2
                * f32::from(self.camera_turn_override.unwrap_or(self.room_camera_turn) % 4);
            let t = (self.camera_orbit_elapsed / 8.0).clamp(0.0, 1.0);
            let smooth = t * t * (3.0 - 2.0 * t);
            let yaw = base_yaw + smooth * self.camera_orbit_deg.to_radians();
            return Some(Quat::from_rotation_y(yaw) * base);
        }
        if self.studio_camera_offset.is_none()
            && let Some(offset) =
                airport_passenger_hall::view_offset(&self.world, self.room_camera_turn)
        {
            return Some(offset);
        }
        if self.studio_camera_offset.is_none()
            && let Some(offset) = airport_link::view_offset(&self.world, self.room_camera_turn)
        {
            return Some(offset);
        }
        if self.studio_camera_offset.is_none()
            && let Some(offset) = airport_coach::view_offset(&self.world, self.room_camera_turn)
                .or_else(|| subway_transfer::view_offset(&self.world, self.room_camera_turn))
        {
            return Some(offset);
        }
        if self.room_camera_turn == 0 {
            if self.studio_camera_offset.is_none()
                && !self.world.is_indoors()
                && matches!(
                    self.world.worldgen(),
                    sandbox_world::WorldSource::Region(r) if r.features().geology_v3
                )
            {
                return Some(CAMERA_OFFSET * 4.5);
            }
            return self.studio_camera_offset;
        }
        if self.world.on_service_roof() {
            return Some(
                Quat::from_rotation_y(
                    std::f32::consts::FRAC_PI_2 * f32::from(self.room_camera_turn),
                ) * CAMERA_OFFSET,
            );
        }
        if self.studio_camera_offset.is_none()
            && let Some((_, _, [dx, dz])) = corrugated::site(&self.world)
        {
            let inward = Vec3::new(dx as f32, 0., dz as f32);
            let across = Vec3::new(inward.z, 0., -inward.x);
            return Some(match self.room_camera_turn {
                1 => -inward * 34. + across * 24. + Vec3::Y * 48.,
                2 => inward * 22. - across * 31. + Vec3::Y * 52.,
                _ => -inward * 14. + across * 22. + Vec3::Y * 63.,
            });
        }
        if self.studio_camera_offset.is_none()
            && let Some(yard) = construction::yard(&self.world)
        {
            let [dx, dz] = yard.inward;
            let inward = Vec3::new(dx as f32, 0., dz as f32);
            let across = Vec3::new(inward.z, 0., -inward.x);
            return Some(match self.room_camera_turn {
                1 => -inward * 32. - across * 24. + Vec3::Y * 46.,
                2 => inward * 19. + across * 36. + Vec3::Y * 52.,
                _ => -inward * 14. + across * 18. + Vec3::Y * 66.,
            });
        }
        if self.studio_camera_offset.is_none()
            && let Some([dx, dz]) = oilseed::yard_inward(&self.world)
        {
            let forward = Vec3::new(dx as f32, 0., dz as f32);
            let across = Vec3::new(forward.z, 0., -forward.x);
            return Some(match self.room_camera_turn {
                1 => -forward * 38. - across * 16. + Vec3::Y * 48.,
                2 => forward * 22. + across * 32. + Vec3::Y * 50.,
                _ => -forward * 10. + across * 13. + Vec3::Y * 66.,
            });
        }
        if self.studio_camera_offset.is_none()
            && let Some(inward) = postal::collection_inward(&self.world)
        {
            let across = Vec3::new(-inward.z, 0., inward.x);
            return Some(match self.room_camera_turn {
                1 => -inward * 40. + across * 12. + Vec3::Y * 54.,
                2 => -inward * 40. - across * 12. + Vec3::Y * 54.,
                _ => -inward * 16. + Vec3::Y * 68.,
            });
        }
        if let Some([dx, dy]) = self.passage_inward() {
            let inward = Vec3::new(dx as f32, 0., dy as f32);
            return Some(match self.room_camera_turn {
                1 => -inward * 38. + Vec3::Y * 52.,
                2 => inward * 38. + Vec3::Y * 52.,
                _ => inward * 10. + Vec3::Y * 65.,
            });
        }
        if let Some(forward) = self
            .approach_forward()
            .or_else(|| self.hotel_service_inward())
        {
            let across = Vec3::new(-forward.z, 0., forward.x);
            return Some(match self.room_camera_turn {
                1 => -forward * 38. + across * 10. + Vec3::Y * 50.,
                2 => forward * 38. - across * 10. + Vec3::Y * 50.,
                _ => forward * 3. + across * 14. + Vec3::Y * 68.,
            });
        }
        if !self.can_turn_camera() {
            return self.studio_camera_offset;
        }
        if self.world.player_level() == 0
            && !self.world.is_indoors()
            && !room_probes::near_highstreet_receiving(&self.world)
            && let Some(window) = room_probes::highstreet_window(&self.world, self.world.player())
        {
            let [dx, dy] = window.inward;
            let outward = Vec3::new(-dx as f32, 0., -dy as f32);
            let across = Vec3::new(outward.z, 0., -outward.x);
            let offset = (f32::from(self.room_camera_turn) - 2.) * 11.;
            return Some(outward * 62. + Vec3::Y * 17. + across * offset);
        }
        let p = CAMERA_OFFSET;
        Some(match self.room_camera_turn {
            1 => Vec3::new(p.z, p.y, -p.x),
            2 => Vec3::new(-p.x, p.y, -p.z),
            _ => Vec3::new(-p.z, p.y, p.x),
        })
    }

    pub fn set_room_camera(&mut self, turns: u8) -> bool {
        if turns > 3 || !self.can_turn_camera() {
            return false;
        }
        if self.room_camera_turn != turns {
            self.room_camera_turn = turns;
            self.camera_snap = true;
        }
        true
    }

    pub fn test_instance(world: Sandbox) -> Self {
        Self {
            view_restore_epoch: 0,
            desk_draft: None,
            sounds: Vec::new(),
            plant_motion: None,
            shelf_reach: None,
            getting_up: None,
            bread: default(),
            visit: default(),
            wall_transfer: None,
            ordinary_play: true,
            hotel_camera: false,
            archived_suite_camera: false,
            survey_label: None,
            visited: [world.player().chunk()].into(),
            render_origin: world.player().chunk().origin(),
            zoom: STANDARD_ZOOM,
            world,
            views: BTreeMap::new(),
            dirty: BTreeSet::new(),
            path: VecDeque::new(),
            save_path: PathBuf::new(),
            capture_dir: PathBuf::new(),
            capture_image: None,
            status: String::new(),
            step_cooldown: 0.0,
            camera_scale: STANDARD_ZOOM,
            camera_focus: None,
            studio_camera_offset: None,
            room_camera_turn: 0,
            camera_turn_override: None,
            camera_orbit_deg: 0.0,
            camera_orbit_elapsed: 0.0,
            camera_mode: CameraMode::Orthographic,
            archviz_fov_deg: 46.0,
            archviz_eye_height_m: 1.55,
            archviz_walk_distance_m: WALK_CAMERA_DISTANCE_M,
            archviz_yaw_deg: None,
            archviz_pitch_deg: 0.0,
            foreground_cutaways_enabled: true,
            force_exterior: false,
            stair_motion: None,
            door_transfer: None,
            distance_walked: 0,
            evictions: 0,
            origin_shifts: 0,
            camera_snap: true,
            proc_interior: None,
            castle_focus: None,
        }
    }
}

pub fn shadow_cascade_config(zoom: f32) -> CascadeShadowConfig {
    let factor = (zoom / STANDARD_ZOOM).clamp(0.6, 6.0);
    let minimum_distance = (68.88 - 33.88 * factor).clamp(1.5, 48.0);
    let first_cascade_far_bound = (68.88 + 14.0 * factor).clamp(58.0, 138.0);
    let maximum_distance = (68.88 + 52.0 * factor).clamp(first_cascade_far_bound + 40.0, 340.0);
    CascadeShadowConfigBuilder {
        num_cascades: 4,
        minimum_distance,
        first_cascade_far_bound,
        maximum_distance,
        ..default()
    }
    .build()
}

/// Orthographic zoom sets the visible footprint. Translating the eye along its
/// sightline leaves that footprint unchanged, but cascade splits use eye depth.
fn orthographic_shadow_cascades(scale: f32, eye: &Transform, focus: Vec3) -> CascadeShadowConfig {
    let mut shadows = shadow_cascade_config(scale);
    let depth = (eye.translation - focus).dot(*eye.back());
    if depth.is_finite() && depth > 0.0 {
        // Follow changes of lens or terrain clearance without rebuilding on
        // sub-metre camera bob. Keep the transition band in world metres.
        let shift = (depth - CAMERA_OFFSET.length()).round();
        let first = shadows.bounds[0];
        shadows.overlap_proportion *= first / (first + shift.max(0.0));
        shadows.minimum_distance = (shadows.minimum_distance + shift).max(0.1);
        for split in &mut shadows.bounds {
            *split += shift;
        }
    }
    shadows
}

/// Tight perspective shadow cascades for eye-level Real-Estate ArchViz and pedestrian views.
pub fn perspective_shadow_cascade_config() -> CascadeShadowConfig {
    CascadeShadowConfigBuilder {
        num_cascades: 4,
        minimum_distance: 0.10,
        first_cascade_far_bound: 14.0,
        maximum_distance: 220.0,
        ..default()
    }
    .build()
}

/// Computes a real-estate / architectural-digest two-point perspective camera pose (`pitch = 0°`
/// default so wall corners and doorframes stay razor-vertical). Indoors, automatically frames
/// diagonally from the deepest clear corner of the player's room toward its center; outdoors,
/// frames at pedestrian eye height (`1.55 m`) along the street/facade.
pub fn archviz_camera_pose(expedition: &Expedition, cam_anchor: Vec3) -> Transform {
    archviz_camera_pose_with_vehicle_heading(expedition, cam_anchor, None)
}

pub(crate) fn archviz_camera_pose_with_vehicle_heading(
    expedition: &Expedition,
    cam_anchor: Vec3,
    smooth_vehicle_heading: Option<f32>,
) -> Transform {
    if let Some(proc_cfg) = expedition.proc_interior {
        return assembly_view::proc_interior::proc_interior_archviz_pose(proc_cfg, expedition);
    }
    let render_offset = ground(expedition.render_origin);
    let eye_h = expedition.archviz_eye_height_m.clamp(0.6, 3.2);
    let pitch = expedition.archviz_pitch_deg.clamp(-45.0, 45.0).to_radians();
    let orbit_rad = if expedition.camera_orbit_deg.abs() > 0.01 {
        let t = (expedition.camera_orbit_elapsed / 12.0).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        smooth * expedition.camera_orbit_deg.to_radians()
    } else {
        0.0
    };

    let (eye, yaw) = if !expedition.force_exterior
        && let Some(plan) = expedition.world.active_building_plan()
        && let Some(storeys) = expedition.world.active_interior()
        && let Some(floor) = storeys.floor(expedition.world.player_level())
    {
        if let Some(pose) = room_camera::occupied(expedition, cam_anchor, None, None) {
            return pose;
        }
        let player_tile = expedition.world.player();
        let room_kind = floor.cell(player_tile);
        let is_stair_or_prop = |pt: Point| -> bool {
            floor.props.iter().any(|p| p.point == pt)
                || storeys.stairs.iter().any(|s| {
                    (s.lower.level == floor.level
                        && (s.lower.point.x - pt.x)
                            .abs()
                            .max((s.lower.point.y - pt.y).abs())
                            <= 1)
                        || (s.upper.level == floor.level
                            && (s.upper.point.x - pt.x)
                                .abs()
                                .max((s.upper.point.y - pt.y).abs())
                                <= 1)
                        || s.treads
                            .iter()
                            .any(|t| (t.x - pt.x).abs().max((t.y - pt.y).abs()) <= 1)
                })
        };
        // Gather walkable tiles in the player's room (or within 7 m of player on this floor).
        // If the resident stands inside a cramped kitchen/stair alcove (<= 14 tiles) while a
        // spacious primary room (>= 16 tiles) sits nearby on the same floor, prefer the open
        // showcase room so real-estate ArchViz never stares into shelves or clips stair risers.
        let mut cells: Vec<Point> = floor
            .cells
            .iter()
            .filter(|c| {
                let near = (c.point.x - player_tile.x).abs() <= 7
                    && (c.point.y - player_tile.y).abs() <= 7;
                if !near {
                    return false;
                }
                match room_kind {
                    Some(worldgen::storeys::FloorCellKind::Room(k)) => {
                        c.kind == worldgen::storeys::FloorCellKind::Room(k)
                    }
                    _ => matches!(
                        c.kind,
                        worldgen::storeys::FloorCellKind::Room(_)
                            | worldgen::storeys::FloorCellKind::Door
                    ),
                }
            })
            .map(|c| c.point)
            .collect();
        if cells.len() <= 14 {
            let mut by_kind: Vec<(worldgen::RoomKind, Vec<Point>)> = Vec::new();
            for c in &floor.cells {
                if let worldgen::storeys::FloorCellKind::Room(k) = c.kind
                    && (c.point.x - player_tile.x).abs() <= 12
                    && (c.point.y - player_tile.y).abs() <= 12
                {
                    if let Some((_, pts)) = by_kind.iter_mut().find(|(rk, _)| *rk == k) {
                        pts.push(c.point);
                    } else {
                        by_kind.push((k, vec![c.point]));
                    }
                }
            }
            if let Some((_, best_alt)) = by_kind.into_iter().max_by_key(|(_, pts)| pts.len())
                && best_alt.len() >= 16
            {
                cells = best_alt;
            }
        }
        if cells.is_empty() {
            cells.push(player_tile);
        }
        let n = cells.len() as f32;
        let cx = cells.iter().map(|p| p.x as f32).sum::<f32>() / n;
        let cz = cells.iter().map(|p| p.y as f32).sum::<f32>() / n;
        let center_xz = Vec2::new(cx, cz);

        // Pick a clear walkable corner cell whose sightline toward the room centroid does not
        // immediately graze a wall pillar, prop, or stairwell, maximizing wide-angle ArchViz depth.
        let is_clear_cell = |pt: Point| {
            matches!(
                floor.cell(pt),
                Some(
                    worldgen::storeys::FloorCellKind::Room(_)
                        | worldgen::storeys::FloorCellKind::Door
                )
            )
        };
        let sightline_score = |pt: Point| -> f32 {
            let p_xz = Vec2::new(pt.x as f32, pt.y as f32);
            let delta = center_xz - p_xz;
            let dist = delta.length();
            if dist < 0.4 {
                return 0.0;
            }
            let dir = delta / dist;
            // Verify 1 m and 2 m along the view ray stay inside open room cells.
            let mut open = 0.0_f32;
            for step in [0.85_f32, 1.70, 2.55] {
                if step >= dist {
                    open += 1.0;
                    continue;
                }
                let q = p_xz + dir * step;
                let qp = Point::new(q.x.round() as i32, q.y.round() as i32);
                if is_clear_cell(qp) && !is_stair_or_prop(qp) {
                    open += 1.0;
                }
            }
            // Prefer open neighbors around the camera eye so walls never graze the lens edge.
            let adj_open = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .into_iter()
                .filter(|&(dx, dy)| {
                    let np = Point::new(pt.x + dx, pt.y + dy);
                    is_clear_cell(np) && !is_stair_or_prop(np)
                })
                .count() as f32;
            let prop_penalty = if is_stair_or_prop(pt) { -8.0 } else { 0.0 };
            open * 3.0 + adj_open * 0.8 + dist.min(6.0) + prop_penalty
        };
        let chosen = if let Some(yaw_deg) = expedition.archviz_yaw_deg {
            let look_dir = Vec2::new(-(yaw_deg.to_radians()).sin(), -(yaw_deg.to_radians()).cos());
            cells
                .iter()
                .copied()
                .max_by(|a, b| {
                    let da = (center_xz - Vec2::new(a.x as f32, a.y as f32)).dot(look_dir)
                        + sightline_score(*a) * 0.35;
                    let db = (center_xz - Vec2::new(b.x as f32, b.y as f32)).dot(look_dir)
                        + sightline_score(*b) * 0.35;
                    da.total_cmp(&db)
                })
                .unwrap_or(player_tile)
        } else {
            cells
                .iter()
                .copied()
                .max_by(|a, b| sightline_score(*a).total_cmp(&sightline_score(*b)))
                .unwrap_or(player_tile)
        };
        let mut eye_xz = Vec2::new(chosen.x as f32, chosen.y as f32);
        let to_center = center_xz - eye_xz;
        if to_center.length_squared() > 0.36 {
            eye_xz += to_center.normalize() * 0.50;
        }
        let floor_h = (assembly_view::storey_elevation(plan.kind, floor.level + 1)
            - assembly_view::storey_elevation(plan.kind, floor.level))
        .clamp(2.36, 3.85);
        let clamped_eye_h = eye_h.min(floor_h - 0.35);
        let eye_pos = Vec3::new(
            eye_xz.x - render_offset.x,
            cam_anchor.y + clamped_eye_h,
            eye_xz.y - render_offset.z,
        );
        let base_yaw = if let Some(yaw_deg) = expedition.archviz_yaw_deg {
            yaw_deg.to_radians()
        } else if to_center.length_squared() > 0.04 {
            (-to_center.x).atan2(-to_center.y)
        } else {
            std::f32::consts::FRAC_PI_4
        };
        (eye_pos, base_yaw + orbit_rad)
    } else if !expedition.force_exterior
        && let Some(ng) = expedition.world.active_non_grid_building()
    {
        return assembly_view::non_grid::camera::pose(expedition, &ng, eye_h, orbit_rad);
    } else if expedition.force_exterior
        && let Some(ng) = expedition.world.active_non_grid_building()
        && expedition.world.active_interior().is_none()
    {
        let b_cx = ng.obb.center[0] as f32;
        let b_cz = ng.obb.center[1] as f32;
        let out_dx = (f64::from(ng.approach_world.x) - ng.obb.center[0]) as f32;
        let out_dz = (f64::from(ng.approach_world.y) - ng.obb.center[1]) as f32;
        let out_dir = Vec2::new(out_dx, out_dz).normalize_or_zero();
        let dir = if out_dir.length_squared() > 0.01 {
            out_dir
        } else {
            Vec2::new(0.0, 1.0)
        };
        let radius =
            ((ng.obb.half_extents[0].hypot(ng.obb.half_extents[1])) as f32 + 9.0).clamp(11.0, 24.0);
        let eye_world_x = b_cx + dir.x * radius;
        let eye_world_z = b_cz + dir.y * radius;
        let eye_pos = Vec3::new(
            eye_world_x - render_offset.x,
            cam_anchor.y + eye_h,
            eye_world_z - render_offset.z,
        );
        let to_bldg = Vec2::new(b_cx - eye_world_x, b_cz - eye_world_z);
        let yaw = (-to_bldg.x).atan2(-to_bldg.y) + orbit_rad;
        (eye_pos, yaw)
    } else if expedition.force_exterior
        && let Some(storeys) = expedition.world.active_interior()
        && let Some(floor) = storeys.floor(0)
        && !floor.cells.is_empty()
    {
        // Step cleanly outside the exterior building footprint onto the nearest open
        // `Terrain::Road` tile so `--exterior --camera-mode archviz` always captures an
        // unobstructed pedestrian street view of the storefront facade (never facing a neighbor wall).
        let min_x = floor.cells.iter().map(|c| c.point.x).min().unwrap_or(0) as f32;
        let max_x = floor.cells.iter().map(|c| c.point.x).max().unwrap_or(0) as f32;
        let min_z = floor.cells.iter().map(|c| c.point.y).min().unwrap_or(0) as f32;
        let max_z = floor.cells.iter().map(|c| c.point.y).max().unwrap_or(0) as f32;
        let b_cx = (min_x + max_x) * 0.5;
        let b_cz = (min_z + max_z) * 0.5;
        let mut best_road: Option<(f32, Vec2)> = None;
        let pad_min_x = min_x as i32 - 14;
        let pad_max_x = max_x as i32 + 14;
        let pad_min_z = min_z as i32 - 14;
        let pad_max_z = max_z as i32 + 14;
        for rx in (pad_min_x..=pad_max_x).step_by(2) {
            for rz in (pad_min_z..=pad_max_z).step_by(2) {
                let pt = Point::new(rx, rz);
                if expedition.world.tile(pt).terrain != worldgen::Terrain::Road {
                    continue;
                }
                // Require an open multi-tile street lane around the eye so it never grazes a wall.
                let open_road = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                    .into_iter()
                    .all(|(dx, dz)| {
                        expedition.world.tile(Point::new(rx + dx, rz + dz)).terrain
                            == worldgen::Terrain::Road
                    });
                let open_wide = [(-3, 0), (3, 0), (0, -3), (0, 3)]
                    .into_iter()
                    .all(|(dx, dz)| {
                        matches!(
                            expedition.world.tile(Point::new(rx + dx, rz + dz)).terrain,
                            worldgen::Terrain::Road
                                | worldgen::Terrain::Pavement
                                | worldgen::Terrain::Grass
                        )
                    });
                if !open_road || !open_wide {
                    continue;
                }
                let p = Vec2::new(rx as f32, rz as f32);
                let dist = p.distance(Vec2::new(b_cx, b_cz));
                if !(10.0..=22.0).contains(&dist) {
                    continue;
                }
                let frontage_bonus = if p.y > b_cz { -3.5 } else { 0.0 }
                    + if p.x > max_x + 2.0 { -4.5 } else { 0.0 };
                let score = (dist - 14.5).abs() + frontage_bonus;
                if best_road.is_none_or(|(bs, _)| score < bs) {
                    best_road = Some((score, p));
                }
            }
        }
        let (eye_world_x, eye_world_z) = if let Some((_, road_pt)) = best_road {
            (road_pt.x, road_pt.y)
        } else {
            let radius = ((max_x - min_x).hypot(max_z - min_z) * 0.5 + 8.5).clamp(11.0, 26.0);
            let approach_angle =
                expedition.archviz_yaw_deg.unwrap_or(-32.0).to_radians() + orbit_rad;
            (
                b_cx + approach_angle.sin() * radius,
                b_cz + approach_angle.cos() * radius,
            )
        };
        let eye_pos = Vec3::new(
            eye_world_x - render_offset.x,
            cam_anchor.y + eye_h,
            eye_world_z - render_offset.z,
        );
        let to_bldg = Vec2::new(b_cx - eye_world_x, b_cz - eye_world_z);
        let yaw = (-to_bldg.x).atan2(-to_bldg.y) + orbit_rad;
        (eye_pos, yaw)
    } else {
        // v20 Alpine Peak Castle Citadel bespoke ArchViz camera framing (Viaduct Approach,
        // Outer Bailey Courtyard, and Double-Height Ribbed-Vault Great Hall interior!).
        if let sandbox_world::WorldSource::Region(region) = expedition.world.worldgen()
            && let Some(castle) = region.citadel()
        {
            let p0 = expedition.world.player();
            let dist_hall = (p0.x - castle.great_hall_center.x)
                .abs()
                .max((p0.y - castle.great_hall_center.y).abs());
            let dist_court = (p0.x - castle.courtyard_center.x)
                .abs()
                .max((p0.y - castle.courtyard_center.y).abs());
            let dist_bridge = (p0.x - castle.approach_bridge_start.x)
                .abs()
                .max((p0.y - castle.approach_bridge_start.y).abs());
            let dist_motor = (p0.x - castle.motor_court_center.x)
                .abs()
                .max((p0.y - castle.motor_court_center.y).abs());
            let dist_spa = (p0.x - castle.spa_undercroft_center.x)
                .abs()
                .max((p0.y - castle.spa_undercroft_center.y).abs());
            let dist_suite = (p0.x - castle.tower_suite_center.x)
                .abs()
                .max((p0.y - castle.tower_suite_center.y).abs());
            let focus = expedition.castle_focus.or({
                if dist_suite <= 8 && dist_suite < dist_hall && dist_suite < dist_spa {
                    Some(CastleVisitFocus::Suite)
                } else if dist_spa <= 6 && dist_spa < dist_hall && dist_spa < dist_court {
                    Some(CastleVisitFocus::Spa)
                } else if dist_hall <= 18 && dist_hall <= dist_court {
                    Some(CastleVisitFocus::GreatHall)
                } else if dist_court <= 20 && dist_court <= dist_bridge && dist_court <= dist_motor
                {
                    Some(CastleVisitFocus::Courtyard)
                } else if dist_motor <= 14 && dist_motor <= dist_bridge {
                    Some(CastleVisitFocus::Arrival)
                } else if dist_bridge <= 20 {
                    Some(CastleVisitFocus::Bridge)
                } else {
                    None
                }
            });
            if matches!(focus, Some(CastleVisitFocus::Suite)) {
                // Keep Heritage Four-Poster Tower Suite (`L+3`, Stages 6, 9, 12) — clean diagonal
                // real-estate interior lens framing the four-poster bed, wardrobe, fireplace & armchairs!
                let eye = Vec3::new(
                    castle.anchor.x as f32 + 5.6 - render_offset.x,
                    castle.suite_floor_y + eye_h,
                    (castle.anchor.y as f32 - 25.0) - render_offset.z,
                );
                let target = Vec3::new(
                    castle.anchor.x as f32 - 2.8 - render_offset.x,
                    castle.suite_floor_y + 1.35,
                    (castle.anchor.y as f32 - 31.2) - render_offset.z,
                );
                let delta = target - eye;
                let auto_yaw = (-delta.x).atan2(-delta.z);
                let yaw = expedition
                    .archviz_yaw_deg
                    .map_or(auto_yaw, |d| d.to_radians())
                    + orbit_rad;
                let rot = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
                return Transform::from_translation(eye).with_rotation(rot);
            } else if matches!(focus, Some(CastleVisitFocus::Spa)) {
                // Rock-Cut Undercroft Vaulted Alpine Thermal Spa (`L-2`, Stage 8 `POOL_SPA`)!
                let eye = Vec3::new(
                    castle.anchor.x as f32 - 8.4 - render_offset.x,
                    castle.spa_floor_y + eye_h,
                    (castle.anchor.y as f32 - 6.4) - render_offset.z,
                );
                let target = Vec3::new(
                    castle.anchor.x as f32 - 1.2 - render_offset.x,
                    castle.spa_floor_y + 1.35,
                    (castle.anchor.y as f32 - 11.8) - render_offset.z,
                );
                let delta = target - eye;
                let auto_yaw = (-delta.x).atan2(-delta.z);
                let yaw = expedition
                    .archviz_yaw_deg
                    .map_or(auto_yaw, |d| d.to_radians())
                    + orbit_rad;
                let rot = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
                return Transform::from_translation(eye).with_rotation(rot);
            } else if matches!(focus, Some(CastleVisitFocus::GreatHall)) {
                let eye = Vec3::new(
                    castle.anchor.x as f32 - 9.8 - render_offset.x,
                    castle.great_hall_floor_y + eye_h,
                    (castle.anchor.y as f32 - 15.8) - render_offset.z,
                );
                let target = Vec3::new(
                    castle.anchor.x as f32 + 10.5 - render_offset.x,
                    castle.great_hall_floor_y + 4.4,
                    (castle.anchor.y as f32 - 19.6) - render_offset.z,
                );
                let delta = target - eye;
                let auto_yaw = (-delta.x).atan2(-delta.z);
                let yaw = expedition
                    .archviz_yaw_deg
                    .map_or(auto_yaw, |d| d.to_radians())
                    + orbit_rad;
                let rot = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
                return Transform::from_translation(eye).with_rotation(rot);
            } else if matches!(focus, Some(CastleVisitFocus::Courtyard)) {
                // Stand cleanly inside the open Outer Bailey flagstone courtyard looking up the
                // Grand Stair toward the Flying-Buttress Great Hall & Alpine Summit Keep!
                let eye = Vec3::new(
                    castle.anchor.x as f32 + 6.2 - render_offset.x,
                    castle.base_elevation_m + 2.0 + eye_h,
                    (castle.anchor.y as f32 + 5.8) - render_offset.z,
                );
                let target = Vec3::new(
                    castle.anchor.x as f32 - 0.5 - render_offset.x,
                    castle.base_elevation_m + 14.5,
                    (castle.anchor.y as f32 - 20.0) - render_offset.z,
                );
                let delta = target - eye;
                let auto_yaw = (-delta.x).atan2(-delta.z);
                let yaw = expedition
                    .archviz_yaw_deg
                    .map_or(auto_yaw, |d| d.to_radians())
                    + orbit_rad;
                let rot = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
                return Transform::from_translation(eye).with_rotation(rot);
            } else if matches!(focus, Some(CastleVisitFocus::Arrival)) {
                // Porte-Cochere Motor Court & Valet Arrival (`Stage 4`): clear unobstructed view
                // of touring sedan, luggage trolley, arched viaduct, and smooth conical towers!
                let eye = Vec3::new(
                    castle.anchor.x as f32 + 3.2 - render_offset.x,
                    castle.base_elevation_m + 2.0 + eye_h + 0.55,
                    (castle.anchor.y as f32 + 54.4) - render_offset.z,
                );
                let target = Vec3::new(
                    castle.anchor.x as f32 - 0.6 - render_offset.x,
                    castle.base_elevation_m + 12.2,
                    (castle.anchor.y as f32 + 4.0) - render_offset.z,
                );
                let delta = target - eye;
                let auto_yaw = (-delta.x).atan2(-delta.z);
                let yaw = expedition
                    .archviz_yaw_deg
                    .map_or(auto_yaw, |d| d.to_radians())
                    + orbit_rad;
                let rot = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
                return Transform::from_translation(eye).with_rotation(rot);
            } else if matches!(focus, Some(CastleVisitFocus::Bridge)) {
                let eye = Vec3::new(
                    castle.anchor.x as f32 + 2.2 - render_offset.x,
                    castle.base_elevation_m + 2.0 + eye_h,
                    (castle.anchor.y as f32 + 49.0) - render_offset.z,
                );
                let target = Vec3::new(
                    castle.anchor.x as f32 - render_offset.x,
                    castle.base_elevation_m + 15.0,
                    (castle.anchor.y as f32 - 18.0) - render_offset.z,
                );
                let delta = target - eye;
                let auto_yaw = (-delta.x).atan2(-delta.z);
                let yaw = expedition
                    .archviz_yaw_deg
                    .map_or(auto_yaw, |d| d.to_radians())
                    + orbit_rad;
                let rot = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
                return Transform::from_translation(eye).with_rotation(rot);
            }
        }
        if !expedition.force_exterior
            && let sandbox_world::WorldSource::Region(region) = expedition.world.worldgen()
            && region.features().pcg_v2
        {
            let p0 = expedition.world.player();
            if let Some(urb) = region
                .urban_ribbon_atlas()
                .interiors()
                .iter()
                .filter(|u| u.archetype == worldgen::RotatedInteriorArchetype::OakAndBrassTavern)
                .filter_map(|u| {
                    let d = (f64::from(p0.x) - u.frame.obb.center[0])
                        .hypot(f64::from(p0.y) - u.frame.obb.center[1]);
                    (d <= 18.0).then_some((d, u))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, u)| u)
            {
                let cols = urb.grid_cols.max(1);
                let rows = urb.grid_rows.max(1);
                let dining_cell = urb.cells.iter().filter(|c| c.passable).min_by(|a, b| {
                    let da = (a.local_x as f32 - cols as f32 * 0.5).powi(2)
                        + (a.local_z as f32 - rows as f32 * 0.5).powi(2);
                    let db = (b.local_x as f32 - cols as f32 * 0.5).powi(2)
                        + (b.local_z as f32 - rows as f32 * 0.5).powi(2);
                    da.total_cmp(&db)
                });
                let (twx, twz) = dining_cell
                    .map(|c| (c.world_center[0], c.world_center[1]))
                    .unwrap_or((urb.frame.obb.center[0], urb.frame.obb.center[1]));
                let ro_pt = expedition.render_origin;
                let phx = urb.frame.obb.half_extents[0] + 0.5;
                let phz = urb.frame.obb.half_extents[1] + 0.5;
                let mut max_ty = f32::NEG_INFINITY;
                for gz in 0..=4 {
                    let fz = -phz + (gz as f64 / 4.0) * (2.0 * phz);
                    for gx in 0..=4 {
                        let fx = -phx + (gx as f64 / 4.0) * (2.0 * phx);
                        let wpt = urb.frame.local_to_world([fx, fz]);
                        let ty = assembly_view::terrain_y(
                            &expedition.world,
                            ro_pt,
                            (wpt[0] - f64::from(ro_pt.x)) as f32,
                            (wpt[1] - f64::from(ro_pt.y)) as f32,
                        );
                        max_ty = max_ty.max(ty);
                    }
                }
                if !max_ty.is_finite() {
                    max_ty = assembly_view::terrain_y(
                        &expedition.world,
                        ro_pt,
                        (twx - f64::from(ro_pt.x)) as f32,
                        (twz - f64::from(ro_pt.y)) as f32,
                    );
                }
                let floor_y = max_ty + 0.37;
                let tloc = urb.frame.world_to_local([twx, twz]);
                let hx = (urb.frame.obb.half_extents[0] - 0.55).max(1.2);
                let hz = (urb.frame.obb.half_extents[1] - 0.55).max(1.2);
                let eye_w = urb.frame.local_to_world([
                    (tloc[0] + 2.15).clamp(-hx, hx),
                    (tloc[1] - 2.35).clamp(-hz, hz),
                ]);
                let eye = Vec3::new(
                    eye_w[0] as f32 - render_offset.x,
                    floor_y + 1.62,
                    eye_w[1] as f32 - render_offset.z,
                );
                let target = Vec3::new(
                    twx as f32 - render_offset.x,
                    floor_y + 0.84,
                    twz as f32 - render_offset.z,
                );
                let delta = target - eye;
                let auto_yaw = (-delta.x).atan2(-delta.z);
                let auto_pitch = (delta.y / Vec2::new(delta.x, delta.z).length().max(0.25)).atan();
                let yaw = expedition
                    .archviz_yaw_deg
                    .map_or(auto_yaw, |d| d.to_radians())
                    + orbit_rad;
                let rot = Quat::from_euler(EulerRot::YXZ, yaw, auto_pitch, 0.0);
                return Transform::from_translation(eye).with_rotation(rot);
            }
        }
        let vehicle_yaw = smooth_vehicle_heading
            .map(|heading| heading + std::f32::consts::PI)
            .or_else(|| archviz_vehicle_aligned_yaw(&expedition.world));
        // Tier-L0 `CableStayedCrossing` open pedestrian promenade ArchViz framing: stand cleanly
        // on the open approach deck walkway clear of pylon/abutment AABBs and aim along the span
        // toward the A-frame towers, stay-cable fans, and river.
        if vehicle_yaw.is_none()
            && !expedition.world.is_indoors()
            && expedition.world.player_level() == 0
            && let sandbox_world::WorldSource::Region(region) = expedition.world.worldgen()
            && region.features().megaprojects
        {
            let p0 = expedition.world.player();
            for plan in region.megaprojects_in_chunk(p0.chunk()) {
                if plan.kind == worldgen::regional::MegaKind::CableStayedCrossing
                    && let Some(view) =
                        assembly_view::megaprojects::cable_stayed_crossing_open_viewpoint(plan)
                {
                    let p_dist = (f64::from(p0.x) - view.stand_world[0])
                        .hypot(f64::from(p0.y) - view.stand_world[2]);
                    if p_dist <= 12.0 {
                        let yaw = expedition
                            .archviz_yaw_deg
                            .map_or(view.camera_yaw_rad, |d| d.to_radians())
                            + orbit_rad;
                        let eff_pitch = if expedition.archviz_pitch_deg.abs() > 0.01 {
                            pitch
                        } else {
                            view.camera_pitch_rad
                        };
                        let eye = Vec3::new(
                            (view.camera_eye_world[0] - f64::from(expedition.render_origin.x))
                                as f32,
                            view.camera_eye_world[1] as f32 + (eye_h - 1.55),
                            (view.camera_eye_world[2] - f64::from(expedition.render_origin.y))
                                as f32,
                        );
                        let rot = Quat::from_euler(EulerRot::YXZ, yaw, eff_pitch, 0.0);
                        return Transform::from_translation(eye).with_rotation(rot);
                    }
                }
            }
        }
        let winter_homestead_yaw = if vehicle_yaw.is_none()
            && expedition.archviz_yaw_deg.is_none()
            && !expedition.world.is_indoors()
            && expedition.world.player_level() == 0
            && let sandbox_world::WorldSource::Region(region) = expedition.world.worldgen()
            && region.features().pcg_v2
            && assembly_view::non_grid::evaluate_active_winter_snow(
                &expedition.world,
                30.0,
                expedition.world.seed(),
            )
            .active
        {
            let p0 = expedition.world.player();
            region
                .outer_rural_village_atlas()
                .rural_interiors()
                .iter()
                .filter_map(|p| {
                    let dx = (p.frame.obb.center[0] - f64::from(p0.x)) as f32;
                    let dz = (p.frame.obb.center[1] - f64::from(p0.y)) as f32;
                    let d = dx.hypot(dz);
                    (2.5..=26.0).contains(&d).then_some((d, dx, dz))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, dx, dz)| (-dx).atan2(-dz))
        } else {
            None
        };
        let base_yaw = if let Some(yaw_deg) = expedition.archviz_yaw_deg {
            yaw_deg.to_radians() + orbit_rad
        } else if let Some(veh_yaw) = vehicle_yaw {
            veh_yaw + orbit_rad
        } else if let Some(h_yaw) = winter_homestead_yaw {
            h_yaw + orbit_rad
        } else if let sandbox_world::WorldSource::Region(region) = expedition.world.worldgen()
            && region.features().geology_v3
        {
            // Automatically aim across the most open dramatic terrain vista (clear near sightline,
            // rich mid-distance relief) rather than staring into an uphill hillside.
            let p0 = expedition.world.player();
            let h0 = region.height_cm(p0) as f32 * 0.01;
            let mut best_yaw = -32.0_f32.to_radians();
            let mut best_score = f32::NEG_INFINITY;
            for step in 0..12 {
                let yaw = (step as f32 * 30.0).to_radians();
                let fx = -yaw.sin();
                let fz = -yaw.cos();
                let h_near = region.height_cm(Point::new(
                    p0.x + (fx * 28.0).round() as i32,
                    p0.y + (fz * 28.0).round() as i32,
                )) as f32
                    * 0.01;
                let h_mid = region.height_cm(Point::new(
                    p0.x + (fx * 160.0).round() as i32,
                    p0.y + (fz * 160.0).round() as i32,
                )) as f32
                    * 0.01;
                let h_far = region.height_cm(Point::new(
                    p0.x + (fx * 480.0).round() as i32,
                    p0.y + (fz * 480.0).round() as i32,
                )) as f32
                    * 0.01;
                // Penalize close uphill wall right in front of the lens; reward open valley/ridge contrast.
                let near_wall_penalty = (h_near - (h0 + 3.5)).max(0.0) * 8.0;
                let horizon_drama =
                    (h_far - h_mid).abs() * 0.8 + (h0 - h_near).clamp(-5.0, 25.0) * 1.5;
                let score = horizon_drama - near_wall_penalty;
                if score > best_score {
                    best_score = score;
                    best_yaw = yaw;
                }
            }
            best_yaw + orbit_rad
        } else {
            -32.0_f32.to_radians() + orbit_rad
        };
        let forward = Vec3::new(-base_yaw.sin(), 0.0, -base_yaw.cos());
        let sedan = vehicle_yaw.is_some()
            && expedition
                .world
                .driven_vehicle()
                .is_some_and(|d| d.kind == sandbox_world::nav::VehicleKind::Car);
        let chase_dist = if sedan {
            // A narrow lens needs more room behind the rear bumper.
            let half_fov = expedition.archviz_fov_deg.clamp(20.0, 90.0).to_radians() * 0.5;
            2.45 + (1.90 / half_fov.tan()).max(4.4)
        } else if vehicle_yaw.is_some() {
            5.4
        } else {
            expedition.archviz_walk_distance_m
        };
        let chase_eye_h = if sedan {
            eye_h.max(2.72)
        } else if vehicle_yaw.is_some() {
            eye_h.max(2.15)
        } else {
            eye_h
        };
        // The seat offset rotates with the chassis, never with a camera orbit.
        let chase_anchor = if sedan && let Some(yaw) = vehicle_yaw {
            let seat = assembly_view::parking::SmoothedActiveVehicle::local_driver_seat(
                assembly_view::parking::DrivenVisualKind::Car,
            );
            cam_anchor - Quat::from_rotation_y(yaw - std::f32::consts::PI) * seat
        } else {
            cam_anchor
        };
        let mut eye_pos = chase_anchor + Vec3::Y * chase_eye_h - forward * chase_dist;
        if let sandbox_world::WorldSource::Region(region) = expedition.world.worldgen()
            && (region.features().pcg_v2 || region.features().geology_v3)
        {
            if vehicle_yaw.is_some() {
                // Sample across the chase arm behind the driven car so uphill/downhill slopes
                // never clip the rear chase camera into embankments or hillsides.
                let mut max_arm_ground = f32::NEG_INFINITY;
                for t in [0.40_f32, 0.72, 1.0] {
                    let probe = chase_anchor - forward * (chase_dist * t);
                    let gy = rendered_walkable_surface_y(
                        &expedition.world,
                        expedition.render_origin,
                        probe.x,
                        probe.z,
                    );
                    max_arm_ground = max_arm_ground.max(gy);
                }
                if max_arm_ground.is_finite() {
                    eye_pos.y = eye_pos.y.max(max_arm_ground + 1.35);
                }
            } else {
                let eye_ground_y = rendered_walkable_surface_y(
                    &expedition.world,
                    expedition.render_origin,
                    eye_pos.x,
                    eye_pos.z,
                );
                let min_clearance = if region.features().geology_v3 {
                    eye_h
                } else {
                    eye_h.min(1.15)
                };
                eye_pos.y = eye_pos.y.max(eye_ground_y + min_clearance);
            }
        }
        if vehicle_yaw.is_some() && expedition.archviz_pitch_deg.abs() <= 0.01 {
            // Aim slightly down toward the driven sedan roof/cabin so the entire vehicle (tires,
            // bumper, intact rear glass with seated driver) and road ahead stay framed cleanly.
            let target_y = chase_anchor.y + if sedan { 1.48 } else { 1.15 };
            let chase_pitch = ((target_y - eye_pos.y) / chase_dist.max(1.0))
                .atan()
                .clamp(-18.0_f32.to_radians(), -5.0_f32.to_radians());
            let rot = Quat::from_euler(EulerRot::YXZ, base_yaw, chase_pitch, 0.0);
            return Transform::from_translation(eye_pos).with_rotation(rot);
        }
        (eye_pos, base_yaw)
    };

    let rot = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
    Transform::from_translation(eye).with_rotation(rot)
}

/// Camera yaw (radians, Bevy `-Z` forward) aligned with the active vehicle's driving heading
/// (`vehicle_seat_heading` uses `+Z` forward, so adding `PI` points the ArchViz lens downrange).
pub(crate) fn archviz_vehicle_aligned_yaw(world: &Sandbox) -> Option<f32> {
    vehicle_seat_heading(world).map(|heading| heading + std::f32::consts::PI)
}

/// Avatar hide radius in ArchViz mode: `24 m` only for pure architectural interior/castle/fixed
/// studio shots, and `1.15 m` for live outdoor walking and driving ArchViz so the avatar stays visible.
pub(crate) fn archviz_avatar_hide_radius(expedition: &Expedition, fixed_photo: bool) -> f32 {
    if expedition.proc_interior.is_some() || expedition.castle_focus.is_some() || fixed_photo {
        24.0
    } else {
        1.15
    }
}

pub struct StairMotion {
    pub(crate) flight: Option<assembly_view::stairwell::Flight>,
    pub start: Vec3,
    pub end: Vec3,
    pub progress: f32,
    pub profiled_flight: bool,
    pub subway_flight: bool,
    pub frame_at_half: bool,
}

impl Expedition {
    /// Keep the full flight visible until the actor clears the shaft. The
    /// simulation has already moved to the destination storey.
    pub(crate) fn town_floor_view(&self) -> (i8, bool) {
        if let Some(motion) = &self.stair_motion
            && let Some(lower) = motion
                .flight
                .as_ref()
                .and_then(|flight| flight.town_lower())
        {
            (lower, true)
        } else {
            (self.world.player_level(), false)
        }
    }
}

impl StairMotion {
    pub fn position(&self) -> Vec3 {
        self.relative_to(Vec3::ZERO)
    }

    /// Subtract the render origin before interpolating centimetre-scale
    /// foot motion in a distant building.
    fn relative_to(&self, origin: Vec3) -> Vec3 {
        let start = self.start - origin;
        let end = self.end - origin;
        if let Some(flight) = &self.flight {
            return if end.y >= start.y {
                start + flight.sample(self.progress)
            } else {
                end + flight.sample(1. - self.progress)
            };
        }
        let mut point = start.lerp(end, self.progress);
        if self.profiled_flight {
            let up = self.end.y > self.start.y;
            let along = if up {
                self.progress
            } else {
                1. - self.progress
            };
            let rise = if along <= 0.125 {
                0.
            } else if along >= 0.875 {
                1.
            } else {
                sandbox_world::compat_math::flight_rise((along * 4. - 0.5) / 3., true)
            };
            point.y = start.y.min(end.y) + (end.y - start.y).abs() * rise;
        }
        point
    }

    pub fn seconds(&self) -> f32 {
        if let Some(flight) = &self.flight {
            flight.seconds()
        } else if self.subway_flight {
            1.8
        } else if self.profiled_flight {
            0.96
        } else {
            STAIR_SECONDS
        }
    }
}

pub struct ChunkView {
    pub entity: Entity,
    pub lod: Lod,
}

#[derive(Resource, Default)]
pub struct ActiveKit(pub Kit);

#[derive(Component)]
pub struct ExplorerView;

#[derive(Component)]
pub struct ObjectiveBeacon;

#[derive(Component)]
pub struct PinnedHorizonBeacon3d;

#[derive(Component)]
pub enum IndustryActor {
    Worker,
    Vehicle,
}

pub type ExplorerOnly = (
    With<ExplorerView>,
    Without<Camera3d>,
    Without<ObjectiveBeacon>,
    Without<PinnedHorizonBeacon3d>,
    Without<IndustryActor>,
);
pub type CameraOnly = (
    With<Camera3d>,
    Without<ObjectiveBeacon>,
    Without<PinnedHorizonBeacon3d>,
    Without<ExplorerView>,
    Without<IndustryActor>,
);
pub type IndustryParts = (
    Without<ObjectiveBeacon>,
    Without<PinnedHorizonBeacon3d>,
    Without<ExplorerView>,
    Without<Camera3d>,
);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CivicScene {
    Library,
    EveningMeeting,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MarketMode {
    Explore,
    Observe,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartSite {
    Building(SiteKind),
    Outdoors(OutdoorSite),
    WoodlandEdge,
    Works(worldgen::regional::WorksDistrictKind),
    Primary(worldgen::regional::PrimaryCrop),
    R2Venue(worldgen::config::R2VenueKind),
    CivicVenue(worldgen::config::CivicArchetypeKind),
    NtsMicro(worldgen::regional::NtsMicroKind),
    ThirdPlace(worldgen::regional::ThirdPlaceKind),
    ModularVariant(&'static str),
    TownShift,
    TownHome(HomeVisit, Option<u8>),
    GridHome(HomeVisit, Option<u8>),
    TownRoom(worldgen::NonGridBuildingRole, u8),
    TownFitting(
        worldgen::NonGridBuildingRole,
        worldgen::NonGridFixtureKind,
        u8,
    ),
    TownForm(worldgen::NonGridTypology, u8),
    TownIndustry(sandbox_world::economy::FacilityRole, u8),
    CableBridge,
    MegaWonder(worldgen::regional::MegaKind),
    VehicleCutaway(sandbox_world::VehicleCutawayKind),
    GrainElevator,
    FeedMill,
    OilseedWorks,
    ConstructionYard,
    CartonWorks,
    LivestockFarm,
    PublicMarket,
    PublicMarketInside,
    MarketReceiving,
    Airport,
    AirportLink,
    AirportHall,
    AirportCoach,
    SubwayTransfer,
    Postal,
    LibraryPrint,
    Laundry(worldgen::hall_hotel::HallHotelProgram),
    HotelLobby(worldgen::hall_hotel::HallHotelProgram),
    HomeAt(Point),
    ParkedSample(worldgen::regional::ParkedBody, u8, u8),
    AirportApron(worldgen::regional::AirportTier, bool),
    FactoryDockV217,
    FactoryInsideV217,
    SubwayCutawayV217,
    CoachAtVehicle,
    GeologyShowcase(worldgen::region::GeologyShowcaseKind),
    PeakCastle,
    PeakCastleArrival,
    PeakCastleCourtyard,
    PeakCastleHall,
    PeakCastleSpa,
    PeakCastleSuite,
    ProcInterior(assembly_view::proc_interior::ProcInteriorPreset),
    OuterRuralCompound(worldgen::OuterRuralArchetype),
    OuterRuralCrops,
    DefaultTownSkuInterior(worldgen::DefaultTownInteriorClass),
    CivicGroupCircle,
    SeatedDining,
    RootCellar,
    WinterSnow,
    WetPuddles,
}

impl StartSite {
    pub fn parse(name: &str) -> Option<Self> {
        use sandbox_world::VehicleCutawayKind;
        use worldgen::{config::R2VenueKind, regional::WorksDistrictKind};
        match name {
            "gym" => return Some(Self::R2Venue(R2VenueKind::Gym)),
            "karaoke" => return Some(Self::R2Venue(R2VenueKind::KaraokeLounge)),
            "restaurant" => return Some(Self::R2Venue(R2VenueKind::Restaurant)),
            "party-hall" => return Some(Self::R2Venue(R2VenueKind::PartyHall)),
            "supermarket" => {
                return Some(Self::CivicVenue(
                    worldgen::config::CivicArchetypeKind::Supermarket,
                ));
            }
            "nts-studio" => {
                return Some(Self::NtsMicro(
                    worldgen::regional::NtsMicroKind::RailwayStudio,
                ));
            }
            "nts-plinth" => {
                return Some(Self::NtsMicro(
                    worldgen::regional::NtsMicroKind::SplitPlinthFlat,
                ));
            }
            "adaptive-loft" => {
                return Some(Self::NtsMicro(
                    worldgen::regional::NtsMicroKind::AdaptiveLoft,
                ));
            }
            "third-cafe" => {
                return Some(Self::ThirdPlace(worldgen::regional::ThirdPlaceKind::Cafe));
            }
            "third-tavern" => {
                return Some(Self::ThirdPlace(
                    worldgen::regional::ThirdPlaceKind::TavernPub,
                ));
            }
            "civic-plaza" => {
                return Some(Self::ThirdPlace(
                    worldgen::regional::ThirdPlaceKind::CivicPlaza,
                ));
            }
            other if other.starts_with("var-") => {
                let slug = &other[4..];
                if let Some(&(matched, _, _)) = worldgen::regional::SHOWCASE_RECIPES
                    .iter()
                    .find(|&&(s, _, _)| s == slug)
                {
                    return Some(Self::ModularVariant(matched));
                }
            }
            name if name.starts_with("town-") || name.starts_with("grid-") => {
                return town_visit::parse(name);
            }
            "cable-bridge" => return Some(Self::CableBridge),
            "grand-station" => {
                return Some(Self::MegaWonder(
                    worldgen::regional::MegaKind::GrandCentralStation,
                ));
            }
            "cathedral-cistern" => {
                return Some(Self::MegaWonder(
                    worldgen::regional::MegaKind::CathedralCistern,
                ));
            }
            "alpine-peak" => {
                return Some(Self::GeologyShowcase(
                    worldgen::region::GeologyShowcaseKind::AlpinePeak,
                ));
            }
            "desert-badlands" => {
                return Some(Self::GeologyShowcase(
                    worldgen::region::GeologyShowcaseKind::DesertBadlands,
                ));
            }
            "river-canyon" => {
                return Some(Self::GeologyShowcase(
                    worldgen::region::GeologyShowcaseKind::RiverCanyon,
                ));
            }
            "woodland-edge" => return Some(Self::WoodlandEdge),
            "conifer-forest" => {
                return Some(Self::GeologyShowcase(
                    worldgen::region::GeologyShowcaseKind::ConiferForest,
                ));
            }
            "peak-castle" => return Some(Self::PeakCastle),
            "peak-castle-arrival" => return Some(Self::PeakCastleArrival),
            "peak-castle-courtyard" => return Some(Self::PeakCastleCourtyard),
            "peak-castle-hall" => return Some(Self::PeakCastleHall),
            "peak-castle-spa" => return Some(Self::PeakCastleSpa),
            "peak-castle-suite" => return Some(Self::PeakCastleSuite),
            "rural-homestead" => {
                return Some(Self::OuterRuralCompound(
                    worldgen::OuterRuralArchetype::FarmlandHomestead,
                ));
            }
            "rural-barn" => {
                return Some(Self::OuterRuralCompound(
                    worldgen::OuterRuralArchetype::TimberBarn,
                ));
            }
            "rural-granary" => {
                return Some(Self::OuterRuralCompound(
                    worldgen::OuterRuralArchetype::GrainSiloGranary,
                ));
            }
            "rural-store" => {
                return Some(Self::OuterRuralCompound(
                    worldgen::OuterRuralArchetype::RuralGeneralStore,
                ));
            }
            "rural-crops" => {
                return Some(Self::OuterRuralCrops);
            }
            "sku-shop" => {
                return Some(Self::DefaultTownSkuInterior(
                    worldgen::DefaultTownInteriorClass::RetailShop,
                ));
            }
            "sku-home" => {
                return Some(Self::DefaultTownSkuInterior(
                    worldgen::DefaultTownInteriorClass::ResidentialHome,
                ));
            }
            "sku-civic" => {
                return Some(Self::DefaultTownSkuInterior(
                    worldgen::DefaultTownInteriorClass::CivicInterior,
                ));
            }
            "civic-group-circle" => {
                return Some(Self::CivicGroupCircle);
            }
            "seated-dining" => {
                return Some(Self::SeatedDining);
            }
            "root-cellar" => {
                return Some(Self::RootCellar);
            }
            "winter-snow" => {
                return Some(Self::WinterSnow);
            }
            "wet-puddles" => {
                return Some(Self::WetPuddles);
            }
            other
                if assembly_view::proc_interior::ProcInteriorPreset::from_visit_name(other)
                    .is_some() =>
            {
                return assembly_view::proc_interior::ProcInteriorPreset::from_visit_name(other)
                    .map(Self::ProcInterior);
            }
            "bus-cutaway" => return Some(Self::VehicleCutaway(VehicleCutawayKind::Bus)),
            "train-cutaway" => return Some(Self::VehicleCutaway(VehicleCutawayKind::SurfaceRail)),
            "subway-cutaway" => return Some(Self::VehicleCutaway(VehicleCutawayKind::Subway)),
            "airplane-cutaway" => return Some(Self::VehicleCutaway(VehicleCutawayKind::Airplane)),
            "car-cutaway" => return Some(Self::VehicleCutaway(VehicleCutawayKind::Car)),
            "rv-cutaway" => return Some(Self::VehicleCutaway(VehicleCutawayKind::Rv)),
            "ferry-cutaway" => return Some(Self::VehicleCutaway(VehicleCutawayKind::Ferry)),
            "grain-elevator" => return Some(Self::GrainElevator),
            "feed-mill" => return Some(Self::FeedMill),
            "oilseed-works" => return Some(Self::OilseedWorks),
            "construction-yard" => return Some(Self::ConstructionYard),
            "carton-works" => return Some(Self::CartonWorks),
            "livestock-farm" => return Some(Self::LivestockFarm),
            "public-market" => return Some(Self::PublicMarket),
            "public-market-int" => return Some(Self::PublicMarketInside),
            "market-receiving" => return Some(Self::MarketReceiving),
            "airport" => return Some(Self::Airport),
            "airport-link" => return Some(Self::AirportLink),
            "airport-hall" => return Some(Self::AirportHall),
            "airport-coach" => return Some(Self::AirportCoach),
            "subway-transfer" => return Some(Self::SubwayTransfer),
            "postal" => return Some(Self::Postal),
            "library-print" => return Some(Self::LibraryPrint),
            "hotel-laundry" => {
                return Some(Self::Laundry(
                    worldgen::hall_hotel::HallHotelProgram::Compact32,
                ));
            }
            "dining-laundry" => {
                return Some(Self::Laundry(
                    worldgen::hall_hotel::HallHotelProgram::Dining34,
                ));
            }
            "hotel-lobby" => {
                return Some(Self::HotelLobby(
                    worldgen::hall_hotel::HallHotelProgram::Compact32,
                ));
            }
            "dining-lobby" => {
                return Some(Self::HotelLobby(
                    worldgen::hall_hotel::HallHotelProgram::Dining34,
                ));
            }
            "works-block" => return Some(Self::Works(WorksDistrictKind::ArterialBlock)),
            "works-estate" => return Some(Self::Works(WorksDistrictKind::DepotEstate)),
            "parked-van" => {
                return Some(Self::ParkedSample(
                    worldgen::regional::ParkedBody::CargoVan,
                    0,
                    2,
                ));
            }
            "parked-pickup" => {
                return Some(Self::ParkedSample(
                    worldgen::regional::ParkedBody::CargoVan,
                    3,
                    5,
                ));
            }
            "parked-suv" => {
                return Some(Self::ParkedSample(
                    worldgen::regional::ParkedBody::Wagon,
                    0,
                    5,
                ));
            }
            "parked-hatchback" => {
                return Some(Self::ParkedSample(
                    worldgen::regional::ParkedBody::Compact,
                    0,
                    5,
                ));
            }
            "e175-apron" => {
                return Some(Self::AirportApron(
                    worldgen::regional::AirportTier::Municipal,
                    false,
                ));
            }
            "e175-apron-v217" => {
                return Some(Self::AirportApron(
                    worldgen::regional::AirportTier::Municipal,
                    true,
                ));
            }
            "regional-apron" => {
                return Some(Self::AirportApron(
                    worldgen::regional::AirportTier::Regional,
                    false,
                ));
            }
            "regional-apron-v217" => {
                return Some(Self::AirportApron(
                    worldgen::regional::AirportTier::Regional,
                    true,
                ));
            }
            "factory-v217" => return Some(Self::FactoryDockV217),
            "factory-v217-int" => return Some(Self::FactoryInsideV217),
            "subway-cutaway-v217" => return Some(Self::SubwayCutawayV217),
            "j4500-coach" => return Some(Self::CoachAtVehicle),
            _ => {}
        }
        if let Some(coords) = name.strip_prefix("home-at:")
            && let Some((xs, ys)) = coords.split_once(',')
            && let (Ok(x), Ok(y)) = (xs.trim().parse::<i32>(), ys.trim().parse::<i32>())
        {
            return Some(Self::HomeAt(Point::new(x, y)));
        }
        SiteKind::ALL
            .into_iter()
            .find(|site| site.slug() == name)
            .map(Self::Building)
            .or_else(|| {
                OutdoorSite::ALL
                    .into_iter()
                    .find(|site| site.slug() == name)
                    .map(Self::Outdoors)
            })
            .or_else(|| {
                worldgen::regional::PrimaryCrop::ALL
                    .into_iter()
                    .find(|crop| crop.slug() == name)
                    .map(Self::Primary)
            })
    }

    pub fn start(self, seed: u64) -> Option<Sandbox> {
        self.start_with_options(seed, false, false, false)
    }

    pub fn start_with_options(
        self,
        seed: u64,
        pcg_v2: bool,
        venues_v2: bool,
        non_grid_towns: bool,
    ) -> Option<Sandbox> {
        self.start_with_visit_region(VisitRegion::new(seed, pcg_v2, venues_v2, non_grid_towns))
    }

    pub(crate) fn start_with_visit_region(self, trip: VisitRegion) -> Option<Sandbox> {
        let seed = trip.seed();
        match self {
            Self::R2Venue(_) | Self::CivicVenue(_) => {
                let target_cat = match self {
                    Self::R2Venue(k) => worldgen::regional::VenueCategory::R2(k),
                    Self::CivicVenue(k) => worldgen::regional::VenueCategory::Civic(k),
                    _ => unreachable!(),
                };
                trip.enter(VisitMap::Venues, |region| {
                    let spawn = region.spawn();
                    let venue = region
                        .venues_v2()
                        .iter()
                        .filter(|v| {
                            matches!(
                                (&v.category, &target_cat),
                                (
                                    worldgen::regional::VenueCategory::R2(a),
                                    worldgen::regional::VenueCategory::R2(b),
                                ) if a == b
                            ) || matches!(
                                (&v.category, &target_cat),
                                (
                                    worldgen::regional::VenueCategory::Civic(a),
                                    worldgen::regional::VenueCategory::Civic(b),
                                ) if a == b
                            )
                        })
                        .min_by_key(|v| (manhattan(v.id, spawn), v.id))?;
                    let mut entry_pt = venue.plan.door;
                    if let Some(floor) = venue
                        .plan
                        .resolved_storeys
                        .as_deref()
                        .and_then(|s| s.floor(0))
                    {
                        let (min_x, max_x, min_y, max_y) = floor.cells.iter().fold(
                            (i32::MAX, i32::MIN, i32::MAX, i32::MIN),
                            |acc, c| {
                                (
                                    acc.0.min(c.point.x),
                                    acc.1.max(c.point.x),
                                    acc.2.min(c.point.y),
                                    acc.3.max(c.point.y),
                                )
                            },
                        );
                        let target_x = (min_x + max_x) / 2;
                        let target_y = (min_y + max_y) / 2;
                        if let Some(cell) = floor
                            .cells
                            .iter()
                            .filter(|c| {
                                matches!(c.kind, worldgen::storeys::FloorCellKind::Room(_))
                                    && region.tile(c.point).walkable()
                                    && region.tile(c.point).feature.is_none()
                                    && floor.props.iter().all(|p| p.point != c.point)
                            })
                            .min_by_key(|c| {
                                (
                                    c.point.x.abs_diff(target_x) + c.point.y.abs_diff(target_y),
                                    c.point.y,
                                    c.point.x,
                                )
                            })
                        {
                            entry_pt = cell.point;
                        }
                    }
                    Sandbox::from_region_at(region, entry_pt)
                })
            }
            Self::NtsMicro(kind) => trip.enter(VisitMap::NtsMicro, |region| {
                let spawn_pt = region.nts_micro_by_kind(kind)?.spawn_point;
                Sandbox::from_region_at(region, spawn_pt)
            }),
            Self::ThirdPlace(kind) => trip.enter(VisitMap::ThirdPlaces, |region| {
                let site = region.first_third_place(kind)?;
                let spawn_pt = if kind == worldgen::regional::ThirdPlaceKind::TavernPub {
                    let (wi, di) = kind.footprint_m();
                    worldgen::Point::new(site.min.x + wi / 2, site.min.y + di + 6)
                } else {
                    site.spawn_point
                };
                if kind == worldgen::regional::ThirdPlaceKind::TavernPub {
                    Sandbox::from_region_near_outdoor(region, spawn_pt, 12)
                } else {
                    Sandbox::from_region_at(region, spawn_pt)
                }
            }),
            Self::ModularVariant(slug) => trip.enter(VisitMap::Modular, |region| {
                let spawn_pt = region.modular_variant_by_slug(slug)?.spawn_point;
                Sandbox::from_region_at(region, spawn_pt)
            }),
            Self::GridHome(..) => trip.with_required_layers(true,false).enter(VisitMap::Ordinary,|region|{
                let start=region.spawn();
                Sandbox::from_region_at(region,start)
            }),
            Self::TownShift | Self::TownHome(..) => trip.with_required_layers(true,true).enter(VisitMap::Ordinary,|region|{
                let start = region.non_grid_start_point();
                Sandbox::from_region_at(region,start)
            }),
            Self::TownRoom(role, level) => trip.with_required_layers(true, true)
                .enter(VisitMap::Ordinary, |region| town_visit::enter(region, level, |b| b.role() == role)),
            Self::TownFitting(role, fixture, level) => trip.with_required_layers(true, true)
                .enter(VisitMap::Ordinary, |region| town_visit::fitting(region, level, role, fixture)),
            Self::TownIndustry(trade, level) => trip.with_required_layers(true, true)
                .enter(VisitMap::Ordinary, |region| town_visit::workshop(region, level, trade)),
            Self::TownForm(form, level) => trip.with_required_layers(true, true)
                .enter(VisitMap::Ordinary, |region| town_visit::enter(region, level, |b| b.typology == form)),
            Self::CableBridge => trip.enter(VisitMap::Megaprojects, |region| {
                let plan = region
                    .megaproject_of_kind(worldgen::regional::MegaKind::CableStayedCrossing)?;
                let chosen = if let Some(view) =
                    assembly_view::megaprojects::cable_stayed_crossing_open_viewpoint(plan)
                    && region.cable_at(view.spawn_tile).is_some_and(|hit|hit.walkable())
                {
                    view.spawn_tile
                } else {
                    // Fallback: pick nearest walkable covered deck tile clear of pylon AABBs.
                    let anchor = plan.anchor;
                    let mut best = plan.portals[0].point;
                    let mut best_d = i32::MAX;
                    for r in 0_i32..=64 {
                        for dy in -r..=r {
                            for dx in -r..=r {
                                if dx.abs().max(dy.abs()) != r {
                                    continue;
                                }
                                let p = Point::new(anchor.x + dx, anchor.y + dy);
                                let Some(hit) = region.cable_at(p).filter(|h|h.walkable()) else {
                                    continue;
                                };
                                let deck_y = hit.height_m;
                                if assembly_view::megaprojects::cable_stayed_crossing_point_hits_solid(
                                    plan,
                                    f64::from(p.x),
                                    deck_y + 1.55,
                                    f64::from(p.y),
                                    0.55,
                                ) {
                                    continue;
                                }
                                let d = dx.abs() + dy.abs();
                                if d < best_d {
                                    best_d = d;
                                    best = p;
                                }
                            }
                        }
                        if best_d < i32::MAX {
                            break;
                        }
                    }
                    best
                };
                Sandbox::from_region_at(region, chosen)
            }),
            Self::MegaWonder(kind) => trip.enter(VisitMap::Megaprojects, |region| {
                let anchor = region.megaproject_of_kind(kind)?.anchor;
                Sandbox::from_region_near_outdoor(region, anchor, 24)
            }),
            Self::VehicleCutaway(kind) => {
                use sandbox_world::VehicleCutawayKind;

                trip.enter(VisitMap::Ordinary, |region| {
                    let spawn = region.spawn();
                    if kind==VehicleCutawayKind::SurfaceRail
                        && let Some(access)=region.station_accesses().first(){
                        let start=access.boarding;
                        let mut world=Sandbox::from_region_near_outdoor(region,start,0)?;
                        let (line,_)=world.nearby_surface_rail()?;
                        return (world.board_surface_rail(line)==sandbox_world::SurfaceRailAction::Boarded).then_some(world);
                    }
                    if kind == VehicleCutawayKind::Car && region.features().non_grid_towns {
                        let start = region.non_grid_start_point();
                        let mut world = Sandbox::from_region_near_outdoor(region, start, 32)?;
                        return world.board_showcase_vehicle(kind).then_some(world);
                    }
                    let start_pt = match kind {
                        VehicleCutawayKind::Bus => {
                            region.bus_loops().next().map(|b| b.stops[0].boarding)
                        }
                        VehicleCutawayKind::Subway => {
                            region.subway_transfer_courts().next().map(|c| c.station)
                        }
                        VehicleCutawayKind::SurfaceRail => {
                            region.surface_rail_stops().first().map(|s| s.id)
                        }
                        VehicleCutawayKind::Airplane => {
                            region.airports().first().map(|ap| ap.at(0, -4))
                        }
                        VehicleCutawayKind::Rv => region.rv_sites().first().map(|s| s.center),
                        VehicleCutawayKind::Ferry => {
                            region.ferry_routes().first().map(|r| r.pier_a)
                        }
                        VehicleCutawayKind::Car => None,
                    }
                    .unwrap_or(spawn);
                    let mut world = Sandbox::from_region_at(region, start_pt).or_else(|| {
                        let r = trip.load(VisitMap::Ordinary)?;
                        let fallback = r.spawn();
                        Sandbox::from_region_at(r, fallback)
                    })?;
                    world.board_showcase_vehicle(kind).then_some(world)
                })
            }
            Self::Building(kind) => {
                if kind == SiteKind::Outpost {
                    Sandbox::new_site_visit(seed, kind)
                } else {
                    trip.enter(VisitMap::Ordinary, |region| {
                        let spawn = region.spawn();
                        Sandbox::from_region_at(region, spawn)
                    })?
                    .fresh_site_visit(kind)
                }
            }
            Self::Works(kind) => Sandbox::new_region_at(seed, |r| Some(r.works_visit(kind)?.road)),
            Self::WoodlandEdge => trip.enter(VisitMap::Ordinary, visit_region::woodland::enter),
            Self::Outdoors(kind) => trip.enter(VisitMap::Ordinary, |region| {
                Sandbox::from_outdoor_region(region, kind)
            }),
            Self::Primary(crop) => Sandbox::new_region(seed)?.fresh_primary_visit(crop),
            Self::Airport => Sandbox::new_region_at(seed, |region| {
                let start = region.spawn();
                region
                    .airports()
                    .iter()
                    .min_by_key(|site| (manhattan(site.id, start), site.id))
                    .map(|site| site.at(0, -4))
            }),
            Self::AirportLink => Sandbox::new_region_at(seed, |region| {
                let start = region.spawn();
                region
                    .airport_links()
                    .min_by_key(|line| (manhattan(line.stops[0].boarding, start), line.id))
                    .map(|line| line.stops[0].boarding)
            }),
            Self::SubwayTransfer => Sandbox::new_region_at(seed, subway_transfer::start),
            Self::AirportHall => Sandbox::new_region_at(seed, airport_passenger_hall::start),
            Self::AirportCoach => Sandbox::new_region_at(seed, airport_coach::start),
            Self::ParkedSample(body, paint_lo, paint_hi) => {
                Sandbox::new_region_at(seed, |region| {
                    let origin = region.spawn().chunk();
                    let mut best: Option<(i32, Point)> = None;
                    for r in 0..=40i32 {
                        for dx in -r..=r {
                            for dy in -r..=r {
                                if dx.abs().max(dy.abs()) != r {
                                    continue;
                                }
                                let c = worldgen::ChunkCoord {
                                    x: origin.x + dx,
                                    y: origin.y + dy,
                                };
                                for bay in &region.street_plan(c,None).bays {
                                    let Some(car) = bay.vehicle else { continue };
                                    if car.body != body
                                        || car.paint < paint_lo
                                        || car.paint > paint_hi
                                    {
                                        continue;
                                    }
                                    // Prefer open southern/eastern curb tiles so nearby roofs don't mask the body.
                                    let stand = [
                                        (3, 3),
                                        (3, 0),
                                        (0, 3),
                                        (-3, 3),
                                        (3, -3),
                                        (-3, 0),
                                        (0, -3),
                                    ]
                                    .into_iter()
                                    .map(|(ox, oy)| {
                                        Point::new(bay.center.x + ox, bay.center.y + oy)
                                    })
                                    .find(|&pt| region.building_id_at(pt).is_none());
                                    let Some(pt) = stand else { continue };
                                    let clear_sw = (1..=8)
                                        .filter(|&k| {
                                            region
                                                .building_id_at(Point::new(
                                                    bay.center.x + k,
                                                    bay.center.y + k,
                                                ))
                                                .is_none()
                                        })
                                        .count()
                                        as i32;
                                    let score = r * 4 - clear_sw * 5;
                                    if clear_sw >= 7 {
                                        return Some(pt);
                                    }
                                    if best.is_none_or(|(bs, _)| score < bs) {
                                        best = Some((score, pt));
                                    }
                                }
                            }
                        }
                        if r >= 12 && best.is_some() {
                            break;
                        }
                    }
                    best.map(|(_, pt)| pt)
                })
            }
            Self::AirportApron(tier, v217) => {
                let map = if v217 {
                    VisitMap::RealScale
                } else {
                    VisitMap::Ordinary
                };
                trip.enter(map, |region| {
                    let start = region.spawn();
                    let site = region
                        .airports()
                        .iter()
                        .filter(|s| s.tier == tier)
                        .min_by_key(|s| (manhattan(s.id, start), s.id))?;
                    let target = if v217 && tier == worldgen::regional::AirportTier::Regional {
                        // Center on the landside crosswalk (`public_walk`) so both flanks of the 105 m
                        // frontage, both glass jetbridges, and both 737-800 stands fit symmetrically.
                        site.at(0, -2)
                    } else {
                        let stand = site.stands.first().copied()?;
                        site.at(site.local(stand).x, site.local(stand).y - 6)
                    };
                    Sandbox::from_region_near_outdoor(region, target, 48)
                })
            }
            Self::FactoryDockV217 => trip.enter(VisitMap::RealScale, |region| {
                let start = region.spawn();
                let link = region.corrugated_links().min_by_key(|link| {
                    let faces_camera = region
                        .industrial_site_at(link.converter)
                        .is_some_and(|s| s.forward == [0, -1] || s.forward == [-1, 0]);
                    (
                        !faces_camera,
                        manhattan(link.converter, start),
                        link.converter,
                    )
                })?;
                let site = region.industrial_site_at(link.converter)?;
                let [dx, dz] = site.forward;
                let target = Point::new(site.loading_door.x - dx * 4, site.loading_door.y - dz * 4);
                Sandbox::from_region_near_outdoor(region, target, 12)
            }),
            Self::FactoryInsideV217 => trip.enter(VisitMap::RealScale, |region| {
                let start = region.spawn();
                let link = region
                    .corrugated_links()
                    .min_by_key(|link| (manhattan(link.converter, start), link.converter))?;
                let site = region.industrial_site_at(link.converter)?;
                let [dx, dz] = site.forward;
                let inside = Point::new(site.loading_door.x + dx * 4, site.loading_door.y + dz * 4);
                Sandbox::from_region_at(region, inside)
            }),
            Self::SubwayCutawayV217 => trip.enter(VisitMap::RealScale, |region| {
                let spawn = region.spawn();
                let station_id = region
                    .subway_rail_lines()
                    .filter_map(|line| {
                        let st = region.subway_station(line.stops[0].station)?;
                        let len = st.track.len();
                        let open_turn0 = st.inward == [0, -1] || st.inward == [-1, 0];
                        Some((
                            (
                                len < 60,
                                !open_turn0,
                                std::cmp::Reverse(len),
                                manhattan(st.id, spawn),
                                st.id,
                            ),
                            st.id,
                        ))
                    })
                    .min_by_key(|(key, _)| *key)
                    .map(|(_, id)| id)
                    .or_else(|| {
                        region
                            .subway_stations()
                            .max_by_key(|st| {
                                (st.track.len(), std::cmp::Reverse(manhattan(st.id, spawn)))
                            })
                            .map(|st| st.id)
                    })?;
                let mut world = Sandbox::from_region_at(region, station_id)?;
                world.board_showcase_vehicle(sandbox_world::VehicleCutawayKind::Subway);
                Some(world)
            }),
            Self::CoachAtVehicle => trip.enter(VisitMap::Ordinary, |region| {
                let fallback_spawn =
                    airport_coach::start(&region).unwrap_or_else(|| region.spawn());
                let mut world = Sandbox::from_region_near_outdoor(region, fallback_spawn, 24)?;
                let anchor = match world.worldgen() {
                    sandbox_world::WorldSource::Region(r) => r
                        .airport_coach_circuits()
                        .find_map(|c| world.airport_coach_pose(c.airport).map(|p| p.anchor))
                        .or_else(|| {
                            r.airport_coach_circuits()
                                .next()
                                .map(|c| c.stops[0].boarding)
                        }),
                    _ => None,
                };
                if let Some(anchor) = anchor {
                    let _ = world.move_near_outdoor(Point::new(anchor.x, anchor.y + 4), 24);
                }
                Some(world)
            }),
            Self::GeologyShowcase(kind) => trip.enter(VisitMap::Geology, |region| {
                // Offset AlpinePeak onto the natural glaciated ridge shoulder (~190 m SE of the
                // Peak Castle anchor) so `--visit alpine-peak` frames pristine snow peaks and
                // glacial valleys rather than staring into the castle's masonry basement.
                let target = if kind == worldgen::region::GeologyShowcaseKind::AlpinePeak {
                    let peak = region.citadel()?.anchor;
                    Point::new(peak.x + 150, peak.y + 115)
                } else {
                    worldgen::region::geology::find_showcase_site(seed, kind)
                };
                Sandbox::from_region_near_outdoor(region, target, 48)
            }),
            Self::PeakCastle
            | Self::PeakCastleCourtyard
            | Self::PeakCastleHall
            | Self::PeakCastleArrival
            | Self::PeakCastleSpa
            | Self::PeakCastleSuite => trip.enter(VisitMap::Geology, |region| {
                let plan = region.citadel()?;
                let anchor = match self {
                    Self::PeakCastle => plan.approach_bridge_start,
                    Self::PeakCastleCourtyard => plan.courtyard_center,
                    Self::PeakCastleHall => plan.great_hall_center,
                    Self::PeakCastleArrival => plan.motor_court_center,
                    Self::PeakCastleSpa => plan.spa_undercroft_center,
                    Self::PeakCastleSuite => plan.tower_suite_center,
                    _ => unreachable!(),
                };
                Sandbox::from_region_near_outdoor(region, anchor, 48)
            }),
            Self::ProcInterior(_) => Some(Sandbox::new(seed)),
            Self::Postal => Sandbox::new_region_at(seed, |region| {
                let start = region.spawn();
                region
                    .postal_branches()
                    .filter_map(|branch| branch.street_to_entrance.first().copied())
                    .min_by_key(|point| (manhattan(*point, start), *point))
            }),
            Self::LibraryPrint => Sandbox::new_region_at(seed, |region| {
                let start = region.spawn();
                region
                    .library_print_rooms()
                    .min_by_key(|room| (manhattan(room.entrance, start), room.entrance))
                    .and_then(|room| room.approach_from_street.get(1).copied())
            }),
            Self::Laundry(program) => Sandbox::new_region_at(seed, |region| {
                let hotel = region.first_hall_hotel(program)?;
                hotel.laundry()?;
                // Step 3 m clear of the overhanging front marquee (`lowrise.rs:93`) so default
                // arrival reveals the complete 3-storey HallHotel facade without `--exterior`.
                let clear = Point::new(
                    hotel.sidewalk.x - hotel.site.inward.x * 3,
                    hotel.sidewalk.y - hotel.site.inward.y * 3,
                );
                let tile = region.tile(clear);
                if clear.in_bounds()
                    && tile.terrain != worldgen::Terrain::Water
                    && tile.feature.is_none()
                    && region.building_id_at(clear).is_none()
                {
                    Some(clear)
                } else {
                    Some(hotel.sidewalk)
                }
            }),
            Self::HotelLobby(program) => Sandbox::new_region_at(seed, |region| {
                let hotel = region.first_hall_hotel(program)?;
                let inside = Point::new(
                    hotel.site.entrance.x + hotel.site.inward.x * 2,
                    hotel.site.entrance.y + hotel.site.inward.y * 2,
                );
                Some(inside)
            }),
            Self::HomeAt(door) => Sandbox::new_region_at(seed, |region| {
                use worldgen::{
                    furnishing::domestic::DomesticRole,
                    storeys::{FloorCellKind, plan_building},
                };
                let plan = region
                    .buildings_in_chunk(door.chunk())
                    .into_iter()
                    .find(|p| p.door == door || p.id == door)?;
                let generated;
                let storeys = if let Some(s) = plan.resolved_storeys.as_deref() {
                    s
                } else {
                    generated = plan_building(&plan);
                    &generated
                };
                for room in storeys.domestic_rooms(0) {
                    for f in &room.fixtures {
                        if f.role == DomesticRole::Bed
                            && f.footprint == [f.point]
                            && let Some(&work_pt) = f.working.first()
                        {
                            return Some(work_pt);
                        }
                    }
                }
                if let Some(floor) = storeys.floor(0) {
                    for dy in -12..=12 {
                        for dx in -12..=12 {
                            let pt = Point::new(plan.door.x + dx, plan.door.y + dy);
                            if floor.cell(pt).is_some_and(FloorCellKind::walkable)
                                && floor.props.iter().all(|pr| pr.point != pt)
                            {
                                return Some(pt);
                            }
                        }
                    }
                }
                Some(plan.door)
            }),
            Self::PublicMarketInside => Sandbox::new_region_at(seed, |region| {
                let start = region.spawn();
                let pav = region
                    .market_pavilions()
                    .iter()
                    .min_by_key(|site| (manhattan(site.min, start), site.min))?;
                let mid = Point::new((pav.min.x + pav.max.x) / 2, (pav.min.y + pav.max.y) / 2);
                Some(mid)
            }),
            Self::MarketReceiving => Sandbox::new_region_at(seed, |region| {
                let start = region.spawn();
                region
                    .market_receivers()
                    .iter()
                    .min_by_key(|site| {
                        (
                            site.court.x.abs_diff(start.x) + site.court.y.abs_diff(start.y),
                            site.court,
                        )
                    })
                    .map(|site| site.dock_door)
            }),
            Self::PublicMarket => Sandbox::new_region_at(seed, |region| {
                let start = region.spawn();
                region
                    .market_pavilions()
                    .iter()
                    .flat_map(|site| site.court.entrances)
                    .min_by_key(|entry| {
                        (
                            entry.x.abs_diff(start.x) + entry.y.abs_diff(start.y),
                            *entry,
                        )
                    })
            }),
            Self::LivestockFarm => Sandbox::new_region_at(seed, |region| {
                let start = region.spawn();
                let site = region.livestock_farms().iter().min_by_key(|site| {
                    (
                        site.id.x.abs_diff(start.x) + site.id.y.abs_diff(start.y),
                        site.id,
                    )
                })?;
                site.staff_route.first().copied()
            }),
            Self::FeedMill => Sandbox::new_region_at(seed, |region| {
                let start = region.spawn();
                let mill = region.feed_mills().iter().min_by_key(|site| {
                    (
                        site.id.x.abs_diff(start.x) + site.id.y.abs_diff(start.y),
                        site.id,
                    )
                })?;
                mill.staff_route.first().copied()
            }),
            Self::OilseedWorks => Sandbox::new_region_at(seed, |region| {
                let start = region.spawn();
                region
                    .oilseed_presses()
                    .iter()
                    .min_by_key(|site| (manhattan(site.id, start), site.id))
                    .and_then(|site| site.staff_route.first().copied())
            }),
            Self::ConstructionYard => Sandbox::new_region_at(seed, |region| {
                let start = region.spawn();
                region
                    .construction_pairs()
                    .iter()
                    .map(|pair| &pair.reclamation)
                    .min_by_key(|yard| (manhattan(yard.id, start), yard.id))
                    .and_then(|yard| yard.staff_route.first().copied())
            }),
            Self::CartonWorks => Sandbox::new_region_at(seed, |region| {
                let start = region.spawn();
                let link = region
                    .corrugated_links()
                    .min_by_key(|link| (manhattan(link.converter, start), link.converter))?;
                let site = region.industrial_site_at(link.converter)?;
                let [dx, dz] = site.forward;
                Some(Point::new(site.id.x - dx, site.id.y - dz))
            }),
            Self::GrainElevator => Sandbox::new_region_at(seed, |region| {
                let start = region.spawn();
                region
                    .grain_elevators()
                    .iter()
                    .min_by_key(|site| {
                        (
                            site.entrance.x.abs_diff(start.x) + site.entrance.y.abs_diff(start.y),
                            site.id,
                        )
                    })
                    .map(|site| site.entrance)
            }),
            Self::OuterRuralCompound(archetype) => trip
                .with_required_layers(true, false)
                .enter(VisitMap::Ordinary, |region| {
                let start = region.spawn();
                let target = region
                    .outer_rural_village_atlas()
                    .rural_interiors()
                    .iter()
                    .filter(|p| p.archetype == archetype)
                    .min_by_key(|p| {
                        let cx_i = p.frame.obb.center[0].round() as i32;
                        let cz_i = p.frame.obb.center[1].round() as i32;
                        let pc = Point::new(cx_i, cz_i).chunk();
                        let mut nearby_urban = 0_usize;
                        for dz in -1..=1 {
                            for dx in -1..=1 {
                                nearby_urban += region
                                    .non_grid_buildings_in_chunk(ChunkCoord::new(
                                        pc.x + dx,
                                        pc.y + dz,
                                    ))
                                    .len();
                            }
                        }
                        let mut nearby_trunk_road = 0_usize;
                        for sz in (-24..=24).step_by(2) {
                            for sx in (-24..=24).step_by(2) {
                                let sp = Point::new(cx_i + sx, cz_i + sz);
                                if region.building_id_at(sp).is_some() {
                                    nearby_urban += 1;
                                }
                                let t = region.tile(sp).terrain;
                                if matches!(t, worldgen::Terrain::Road | worldgen::Terrain::Bridge)
                                {
                                    nearby_trunk_road += 1;
                                }
                            }
                        }
                        let mut min_h_cm = i32::MAX;
                        let mut max_h_cm = i32::MIN;
                        for c in p.frame.corners_world() {
                            let h = region
                                .height_cm(Point::new(c[0].round() as i32, c[1].round() as i32));
                            min_h_cm = min_h_cm.min(h);
                            max_h_cm = max_h_cm.max(h);
                        }
                        if let Some(p_obb) = p.porch_obb {
                            for c in worldgen::RigidInteriorFrame::new(p_obb).corners_world() {
                                let h = region.height_cm(Point::new(
                                    c[0].round() as i32,
                                    c[1].round() as i32,
                                ));
                                min_h_cm = min_h_cm.min(h);
                                max_h_cm = max_h_cm.max(h);
                            }
                        }
                        let slope_bucket = ((max_h_cm - min_h_cm).max(0) / 80) as usize;
                        (
                            nearby_urban,
                            slope_bucket,
                            nearby_trunk_road,
                            p.portal.approach_tile.x.abs_diff(start.x)
                                + p.portal.approach_tile.y.abs_diff(start.y),
                            p.id,
                        )
                    })
                    .map(|p| {
                        Point::new(
                            p.frame.obb.center[0].round() as i32,
                            p.frame.obb.center[1].round() as i32,
                        )
                    })?;
                Sandbox::from_region_near_outdoor(region, target, 14)
            }),
            Self::OuterRuralCrops => trip.with_required_layers(true, false).enter(
                VisitMap::Ordinary,
                |region| {
                    let start = region.spawn();
                    let target = region
                        .outer_rural_crop_plots()
                        .iter()
                        .min_by_key(|plot| {
                            let cx_i = plot.plot_obb.center[0].round() as i32;
                            let cz_i = plot.plot_obb.center[1].round() as i32;
                            let mut nearby_bldg = 0_usize;
                            let mut min_h = i32::MAX;
                            let mut max_h = i32::MIN;
                            for sz in (-16..=16).step_by(4) {
                                for sx in (-16..=16).step_by(4) {
                                    let sp = Point::new(cx_i + sx, cz_i + sz);
                                    if region.building_id_at(sp).is_some() {
                                        nearby_bldg += 1;
                                    }
                                    let h = region.height_cm(sp);
                                    min_h = min_h.min(h);
                                    max_h = max_h.max(h);
                                }
                            }
                            let slope_bucket = ((max_h - min_h).max(0) / 80) as usize;
                            (
                                nearby_bldg,
                                slope_bucket,
                                cx_i.abs_diff(start.x) + cz_i.abs_diff(start.y),
                                plot.plot_id,
                            )
                        })
                        .map(|plot| {
                            let frame = worldgen::RigidInteriorFrame::new(plot.plot_obb);
                            let apron =
                                frame.local_to_world([0.0, -(plot.plot_obb.half_extents[1] + 2.2)]);
                            Point::new(apron[0].round() as i32, apron[1].round() as i32)
                        })?;
                    Sandbox::from_region_near_outdoor(region, target, 8)
                },
            ),
            Self::DefaultTownSkuInterior(interior_class) => {
                trip.with_required_layers(true, true)
                    .enter(VisitMap::Ordinary, |region| {
                    let start = region.spawn();
                    let target = region
                        .default_town_sku_atlas()
                        .sku_batches()
                        .iter()
                        .filter(|b| {
                            b.interior_class == interior_class && b.total_stocked_units >= 8
                        })
                        .min_by_key(|b| {
                            let p = b.anchor_tile;
                            let mut nearby_grid_bldg = 0_usize;
                            let mut min_h = i32::MAX;
                            let mut max_h = i32::MIN;
                            for dz in (-22..=22).step_by(2) {
                                for dx in (-22..=22).step_by(2) {
                                    let sp = Point::new(p.x + dx, p.y + dz);
                                    if region.building_id_at(sp).is_some() {
                                        nearby_grid_bldg += 1;
                                    }
                                    if dx.abs() <= 6 && dz.abs() <= 6 {
                                        let h = region.height_cm(sp);
                                        min_h = min_h.min(h);
                                        max_h = max_h.max(h);
                                    }
                                }
                            }
                            let is_civic_anchor = usize::from(
                                interior_class == worldgen::DefaultTownInteriorClass::CivicInterior
                                    && (b.building_id & 0xFFFF_FFFF) == 0xC171_C001,
                            );
                            let slope_bucket = ((max_h - min_h).max(0) / 80) as usize;
                            (
                                nearby_grid_bldg,
                                is_civic_anchor,
                                slope_bucket,
                                std::cmp::Reverse(b.distinct_sku_count),
                                p.x.abs_diff(start.x) + p.y.abs_diff(start.y),
                                b.batch_id,
                            )
                        })
                        .map(|b| {
                            let bid_lo = b.building_id as u32;
                            for dz in -1..=1 {
                                for dx in -1..=1 {
                                    let nc = ChunkCoord::new(b.chunk.x + dx, b.chunk.y + dz);
                                    for urb in
                                        region.chunk_streaming_batch_view(nc).rotated_interiors
                                    {
                                        if urb.id as u32 == bid_lo {
                                            let apron = urb.frame.local_to_world([
                                                0.0,
                                                -(urb.frame.obb.half_extents[1] + 2.6),
                                            ]);
                                            return Point::new(
                                                apron[0].round() as i32,
                                                apron[1].round() as i32,
                                            );
                                        }
                                    }
                                }
                            }
                            b.anchor_tile
                        })?;
                    Sandbox::from_region_near_outdoor(region, target, 8)
                })
            }
            Self::CivicGroupCircle => trip.enter(VisitMap::ThirdPlaces, |region| {
                let spawn_pt = region
                    .first_third_place(worldgen::regional::ThirdPlaceKind::CivicPlaza)?
                    .spawn_point;
                Sandbox::from_region_at(region, spawn_pt)
            }),
            Self::SeatedDining => {
                trip.with_required_layers(true, true)
                    .enter(VisitMap::Ordinary, |region| {
                    let start = region.spawn();
                    let target = region
                        .urban_ribbon_atlas()
                        .interiors()
                        .iter()
                        .filter(|u| {
                            u.archetype == worldgen::RotatedInteriorArchetype::OakAndBrassTavern
                        })
                        .min_by_key(|u| {
                            let cx = u.frame.obb.center[0].round() as i32;
                            let cz = u.frame.obb.center[1].round() as i32;
                            let mut grid_bldg = 0_usize;
                            for dz in (-18..=18).step_by(3) {
                                for dx in (-18..=18).step_by(3) {
                                    if region
                                        .building_id_at(Point::new(cx + dx, cz + dz))
                                        .is_some()
                                    {
                                        grid_bldg += 1;
                                    }
                                }
                            }
                            let pc = Point::new(cx, cz).chunk();
                            let mut se_tall = 0_usize;
                            for cdz in -1..=2 {
                                for cdx in -1..=2 {
                                    for b in region.non_grid_buildings_in_chunk(ChunkCoord::new(
                                        pc.x + cdx,
                                        pc.y + cdz,
                                    )) {
                                        let fdx = b.obb.center[0] - u.frame.obb.center[0];
                                        let fdz = b.obb.center[1] - u.frame.obb.center[1];
                                        if b.storeys >= 3
                                            && fdx >= -6.0
                                            && fdz >= -6.0
                                            && fdx.hypot(fdz) <= 38.0
                                        {
                                            se_tall += usize::from(b.storeys);
                                        }
                                    }
                                }
                            }
                            (
                                grid_bldg,
                                se_tall,
                                cx.abs_diff(start.x) + cz.abs_diff(start.y),
                                u.id,
                            )
                        })
                        .map(|u| {
                            let apron = u
                                .frame
                                .local_to_world([0.0, -(u.frame.obb.half_extents[1] + 0.6)]);
                            Point::new(apron[0].round() as i32, apron[1].round() as i32)
                        })?;
                    Sandbox::from_region_near_outdoor(region, target, 8)
                })
            }
            Self::RootCellar => trip.with_required_layers(true, false).enter(
                VisitMap::Ordinary,
                |region| {
                    let start = region.spawn();
                    let target = region
                        .outer_rural_village_atlas()
                        .rural_interiors()
                        .iter()
                        .filter(|p| {
                            p.archetype == worldgen::OuterRuralArchetype::FarmlandHomestead
                                && p.root_cellar.is_some()
                        })
                        .min_by_key(|p| {
                            let cx_i = p.frame.obb.center[0].round() as i32;
                            let cz_i = p.frame.obb.center[1].round() as i32;
                            let mut nearby_bldg = 0_usize;
                            let mut min_h = i32::MAX;
                            let mut max_h = i32::MIN;
                            for sz in (-20..=20).step_by(4) {
                                for sx in (-20..=20).step_by(4) {
                                    let sp = Point::new(cx_i + sx, cz_i + sz);
                                    if region.building_id_at(sp).is_some() {
                                        nearby_bldg += 1;
                                    }
                                    let h = region.height_cm(sp);
                                    min_h = min_h.min(h);
                                    max_h = max_h.max(h);
                                }
                            }
                            let slope_bucket = ((max_h - min_h).max(0) / 70) as usize;
                            (
                                nearby_bldg,
                                slope_bucket,
                                cx_i.abs_diff(start.x) + cz_i.abs_diff(start.y),
                                p.id,
                            )
                        })
                        .and_then(|p| {
                            let rc = p.root_cellar.as_ref()?;
                            Some(Point::new(
                                rc.cellar_obb.center[0].round() as i32,
                                rc.cellar_obb.center[1].round() as i32,
                            ))
                        })?;
                    Sandbox::from_region_near_outdoor(region, target, 12)
                },
            ),
            Self::WinterSnow => {
                // Site at an actual rural winter homestead (or coldest inland winter street) at a
                // genuinely sub-freezing morning ColdSnap (`<= -2.0°C`, `08:30`, mid-January) so
                // pitched snow-capped roofs, eave drifts, and cleared footpaths frame authentically
                // instead of `+1°C` bare coastal urban concrete.
                const WINTER_SNOW_DAY: u16 = 18;
                const COLD_SNAP_DELTA_TENTHS: i32 = -85;
                let mut world = trip.with_required_layers(true, true).enter(
                    VisitMap::Ordinary,
                    |region| {
                        let start = region.spawn();
                        let cold_snap_temp_tenths = |pt: Point| -> i32 {
                            let base = region
                                .climate_at(pt, WINTER_SNOW_DAY)
                                .map(|c| i32::from(c.ambient_temp_c_tenths))
                                .unwrap_or_else(|| {
                                    let base_temp = region
                                        .atlas()
                                        .climate_at(pt)
                                        .map_or(500, |c| c.temperature);
                                    let annual_mean_c = (i32::from(base_temp) - 500) / 25 + 12;
                                    annual_mean_c * 10 - 140
                                });
                            base + COLD_SNAP_DELTA_TENTHS
                        };
                        let rural_best = region
                            .outer_rural_village_atlas()
                            .rural_interiors()
                            .iter()
                            .min_by_key(|p| {
                                let cx_i = p.frame.obb.center[0].round() as i32;
                                let cz_i = p.frame.obb.center[1].round() as i32;
                                let center_pt = Point::new(cx_i, cz_i);
                                let cold_temp = cold_snap_temp_tenths(center_pt);
                                // Strongly prioritize genuinely sub-freezing sites (`<= -2.0°C`).
                                let warm_penalty = if cold_temp <= -20 { 0_usize } else { 1_usize };
                                let not_homestead = usize::from(
                                    p.archetype
                                        != worldgen::OuterRuralArchetype::FarmlandHomestead,
                                );
                                let pc = center_pt.chunk();
                                let mut nearby_urban = 0_usize;
                                for dz in -1..=1 {
                                    for dx in -1..=1 {
                                        nearby_urban += region
                                            .non_grid_buildings_in_chunk(ChunkCoord::new(
                                                pc.x + dx,
                                                pc.y + dz,
                                            ))
                                            .len();
                                    }
                                }
                                for sz in (-20..=20).step_by(4) {
                                    for sx in (-20..=20).step_by(4) {
                                        if region
                                            .building_id_at(Point::new(cx_i + sx, cz_i + sz))
                                            .is_some()
                                        {
                                            nearby_urban += 1;
                                        }
                                    }
                                }
                                let mut min_h_cm = i32::MAX;
                                let mut max_h_cm = i32::MIN;
                                for c in p.frame.corners_world() {
                                    let h = region.height_cm(Point::new(
                                        c[0].round() as i32,
                                        c[1].round() as i32,
                                    ));
                                    min_h_cm = min_h_cm.min(h);
                                    max_h_cm = max_h_cm.max(h);
                                }
                                let slope_bucket = ((max_h_cm - min_h_cm).max(0) / 90) as usize;
                                // If all homesteads are warm, prefer the coldest; among sub-freezing
                                // rural homesteads, prefer zero urban overlap, flat ground, and nearest.
                                let temp_rank = if warm_penalty > 0 {
                                    cold_temp.clamp(-500, 500) + 500
                                } else {
                                    0
                                };
                                (
                                    warm_penalty,
                                    nearby_urban > 0,
                                    not_homestead,
                                    temp_rank,
                                    slope_bucket,
                                    nearby_urban,
                                    cx_i.abs_diff(start.x) + cz_i.abs_diff(start.y),
                                    p.id,
                                )
                            })
                            .map(|p| {
                                let approach = p
                                    .frame
                                    .local_to_world([0.0, -(p.frame.obb.half_extents[1] + 5.0)]);
                                let pt =
                                    Point::new(approach[0].round() as i32, approach[1].round() as i32);
                                (cold_snap_temp_tenths(pt), pt)
                            });
                        // If no rural homestead hits <= -2.0°C (e.g. coastal-heavy seeds), fall
                        // back to the coldest sub-freezing inland settlement street in the atlas.
                        let target = if let Some((temp, pt)) = rural_best
                            && temp <= -20
                        {
                            pt
                        } else if let Some(s) = region
                            .atlas()
                            .settlements()
                            .iter()
                            .min_by_key(|s| {
                                (
                                    cold_snap_temp_tenths(s.center),
                                    s.center.x.abs_diff(start.x) + s.center.y.abs_diff(start.y),
                                )
                            })
                            .filter(|s| {
                                rural_best
                                    .is_none_or(|(rt, _)| cold_snap_temp_tenths(s.center) < rt)
                            })
                        {
                            s.center
                        } else {
                            rural_best.map(|(_, pt)| pt)?
                        };
                        Sandbox::from_region_near_outdoor(region, target, 16)
                    },
                )?;
                world.set_season_day(WINTER_SNOW_DAY);
                world.set_clock_minute_of_day(8 * 60 + 30);
                world.set_weather_override(Some(sandbox_world::WeatherKind::ColdSnap));
                Some(world)
            }
            Self::WetPuddles => {
                let mut world = trip.enter(VisitMap::ThirdPlaces, |region| {
                    let spawn_pt = region
                        .first_third_place(worldgen::regional::ThirdPlaceKind::CivicPlaza)?
                        .spawn_point;
                    Sandbox::from_region_at(region, spawn_pt)
                })?;
                world.set_season_day(196);
                world.set_weather_override(Some(sandbox_world::WeatherKind::Rain));
                world.populate_regional_living_world(24);
                let pid = world.active_protagonist_id();
                if world.agents.is_alive(pid)
                    && world.agent_bag_item_count(pid, sandbox_world::stock::ItemKind::Umbrella)
                        == 0
                {
                    world
                        .agents
                        .add_bag_item(pid, sandbox_world::stock::ItemKind::Umbrella, 1);
                }
                Some(world)
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    pub seed: u64,
    pub save: PathBuf,
    /// Optional workshop export for this process. Never part of a save.
    pub fittings_draft: Option<PathBuf>,
    /// Rebuild visible fittings after validated workshop exports.
    pub watch_fittings: bool,
    pub capture: PathBuf,
    pub record: Option<PathBuf>,
    pub(crate) record_rate: Option<native_movie::FrameRate>,
    pub capture_fixed: bool,
    pub hide_hud: bool,
    pub trajectory_hud: bool,
    pub trajectory_spotlight: usize,
    pub pilgrimage_hud: bool,
    pub pilgrimage_stage: usize,
    pub life_hud: bool,
    pub life_hud_tab: usize,
    pub life_hud_resident_idx: usize,
    pub gameplay_panel: bool,
    pub gameplay_panel_section: usize,
    pub gameplay_panel_diplomacy: bool,
    pub follow_resident: bool,
    pub port_shock: bool,
    pub cinema_scope: bool,
    pub cinema_rail_secs: Option<f32>,
    pub cinema_35mm: bool,
    pub film_spec: Option<PathBuf>,
    pub dx12: bool,
    pub adapter: Option<String>,
    pub slm_url: Option<String>,
    pub hero_v2_clip: Option<usize>,
    pub overview: bool,
    pub exterior: bool,
    pub resume: bool,
    pub market: Option<MarketMode>,
    pub visit: Option<StartSite>,
    pub observe: bool,
    pub expedition_tour: Option<f32>,
    pub odyssey: Option<f32>,
    pub walkthrough: Option<u32>,
    pub routine_act: Option<site_observation::daily_showcase::RoutineAct>,
    pub lifetime_track: Option<usize>,
    pub observe_route: Option<PathBuf>,
    pub dump_commonsense_trace: Option<PathBuf>,
    pub profile_route: bool,
    pub region: bool,
    pub pcg_v2: bool,
    pub venues_v2: bool,
    pub non_grid_towns: bool,
    pub megaprojects: bool,
    pub nts_micro: bool,
    pub urban_planning: bool,
    pub modular_variants: bool,
    pub macro_atlas_v2: bool,
    pub geology_v3: bool,
    pub classic_atlas: bool,
    pub world_version: Option<u32>,
    pub region_map: bool,
    pub map_zoom: u8,
    pub extension_dirs: Vec<PathBuf>,
    pub start_hour: Option<f32>,
    pub start_day_of_year: Option<u16>,
    pub weather_override: Option<sandbox_world::WeatherKind>,
    pub camera_turn: Option<u8>,
    pub camera_zoom: Option<f32>,
    pub camera_orbit: f32,
    pub camera_mode: CameraMode,
    pub plan_mode: bool,
    pub archviz_fov: f32,
    pub archviz_eye_height: f32,
    pub archviz_walk_distance_m: f32,
    pub archviz_yaw: Option<f32>,
    pub archviz_pitch: f32,
    pub crowd: Option<usize>,
    pub residents: Option<usize>,
    pub kit: String,
    pub(crate) fixture_tier: FixtureTier,
    pub allow_adapter_fallback: bool,
    pub present_mode: Option<PresentMode>,
    pub quality: QualityTier,

    #[cfg(feature = "demos")]
    pub demo: bool,
    #[cfg(feature = "demos")]
    pub(crate) tour: Option<road_tour::TourKind>,
    #[cfg(feature = "demos")]
    pub journey_rate: Option<f32>,
    #[cfg(feature = "demos")]
    pub stairs_demo: bool,
    #[cfg(feature = "demos")]
    pub workshop_demo: bool,
    #[cfg(feature = "demos")]
    pub cellar_demo: bool,
    #[cfg(feature = "demos")]
    pub civic_scene: Option<CivicScene>,
    #[cfg(feature = "demos")]
    pub fringe_demo: bool,
    #[cfg(feature = "demos")]
    pub compact_demo: bool,
    #[cfg(feature = "demos")]
    pub court_scene: Option<CourtKind>,
    #[cfg(feature = "demos")]
    pub hotel_demo: bool,
    #[cfg(feature = "demos")]
    pub hall_hotel: Option<worldgen::hall_hotel::HallHotelProgram>,
    #[cfg(feature = "demos")]
    pub hall_at: Option<Point>,
    #[cfg(feature = "demos")]
    pub(crate) shop_flat: Option<shop_flat_demo::Program>,
    #[cfg(feature = "demos")]
    pub shop_at: Option<Point>,
    #[cfg(feature = "demos")]
    pub motel_demo: bool,
    #[cfg(feature = "demos")]
    pub industry_scene: Option<IndustryKind>,
    #[cfg(feature = "demos")]
    pub estate_demo: bool,
    #[cfg(feature = "demos")]
    pub(crate) tract_demo: Option<tract_demo::VisitKind>,
    #[cfg(feature = "demos")]
    pub tract_at: Option<Point>,
    #[cfg(feature = "demos")]
    pub dense_block_demo: bool,
    #[cfg(feature = "demos")]
    pub housing_mix_demo: bool,
    #[cfg(feature = "demos")]
    pub compact_row_demo: Option<bool>,
    #[cfg(feature = "demos")]
    pub row_at: Option<Point>,
    #[cfg(feature = "demos")]
    pub hotel_at: Option<Point>,
    #[cfg(feature = "demos")]
    pub motel_at: Option<Point>,
    #[cfg(feature = "demos")]
    pub attached_homes_demo: bool,
    #[cfg(feature = "demos")]
    pub attached_jog_demo: bool,
    #[cfg(feature = "demos")]
    pub housing_district_demo: bool,
    #[cfg(feature = "demos")]
    pub(crate) rural_scene: Option<rural_demo::RuralScene>,
    #[cfg(feature = "demos")]
    pub(crate) housing_scene: Option<housing_demo::HousingScene>,
}

#[derive(Resource, Default, Clone)]
pub(crate) struct CommonsenseTracePath(pub(crate) Option<PathBuf>);

pub const USAGE: &str = "Usage: sandbox [--region | --expedition] [--world-version N | --classic-atlas] [--pcg-v2] [--geology-v3] [--venues-v2] [--non-grid-towns] [--residents N] [--crowd [N]] [--visit home|apartment|shop|grocery|workshop|town-ROLE[-FIXTURE][-LEVEL]|town-TRADE[-LEVEL]|town-shift|town-{breakfast,household,bed,bedroll,toilet,basin,shower,laundry}[-LEVEL]|grid-{breakfast,tray,household,bed,bedroll,wardrobe,laundry,toilet,basin,suite,shower,bath}[-LEVEL]|grid-public-basin|gym|karaoke|restaurant|party-hall|bus-cutaway|train-cutaway|subway-cutaway|airplane-cutaway|car-cutaway|rv-cutaway|ferry-cutaway|grain-elevator|feed-mill|oilseed-works|construction-yard|carton-works|livestock-farm|public-market|market-receiving|factory|textile-mill|wood-products|food-processing|metalworking|civic|hotel|motel|hospital|airport|airport-link|airport-hall|airport-coach|subway-transfer|postal|library-print|hotel-laundry|dining-laundry|outpost|park|meadow|woodland|woodland-edge|wetland|conifer-forest] [--camera-mode archviz|iso|plan] [--camera-distance METRES] [--eye-height METRES] [--fov DEGREES] [--day-of-year N] [--expedition-tour [SECONDS] | --odyssey [SECONDS] | --observe | --walkthrough SECONDS [--profile-route] | --observe-route ITINERARY.json [--profile-route]] [--seed N] [--save PATH] [--resume | --market [--resume]] [--hide-hud] [--overview] [--capture DIR] [--record FILE.mp4 [--record-fps 15|30] [--capture-fixed]] [--cinema-35mm] [--film-spec PATH.lisp] [--dx12] [--adapter SUBSTR] [--slm-url URL] [--kit coastal|survey|PATH] [--fittings-draft PATH [--watch-fittings]] [--fixture-tier base|detailed] [--present-mode fifo|mailbox|immediate] [--quality balanced|high|path-traced] [--allow-adapter-fallback]";

impl Options {
    pub fn parse() -> Result<Self, String> {
        Self::parse_args(std::env::args().skip(1))
    }

    pub fn parse_args(args: impl Iterator<Item = String>) -> Result<Self, String> {
        let collected: Vec<String> = args.collect();
        #[cfg(not(feature = "demos"))]
        if let Some(flag) = requested_demo_flag(&collected) {
            return Err(missing_demos_feature_message(flag));
        }

        let mut options = Self {
            seed: DEFAULT_SEED,
            save: PathBuf::new(),
            capture: "local/evidence/sandbox".into(),
            fittings_draft: None,
            watch_fittings: false,
            record: None,
            record_rate: None,
            capture_fixed: false,
            hide_hud: false,
            trajectory_hud: false,
            trajectory_spotlight: 0,
            pilgrimage_hud: false,
            pilgrimage_stage: 4,
            life_hud: false,
            life_hud_tab: 0,
            life_hud_resident_idx: 0,
            gameplay_panel: false,
            gameplay_panel_section: 0,
            gameplay_panel_diplomacy: false,
            follow_resident: false,
            port_shock: false,
            cinema_scope: false,
            cinema_rail_secs: None,
            cinema_35mm: false,
            film_spec: None,
            dx12: false,
            adapter: None,
            slm_url: None,
            hero_v2_clip: None,
            overview: false,
            exterior: false,
            resume: false,
            market: None,
            visit: None,
            observe: false,
            expedition_tour: None,
            odyssey: None,
            walkthrough: None,
            routine_act: None,
            lifetime_track: None,
            observe_route: None,
            dump_commonsense_trace: None,
            profile_route: false,
            region: false,
            pcg_v2: false,
            venues_v2: false,
            non_grid_towns: false,
            megaprojects: false,
            nts_micro: false,
            urban_planning: false,
            modular_variants: false,
            macro_atlas_v2: false,
            geology_v3: false,
            classic_atlas: false,
            world_version: None,
            region_map: false,
            map_zoom: 0,
            extension_dirs: Vec::new(),
            start_hour: None,
            start_day_of_year: None,
            weather_override: None,
            camera_turn: None,
            camera_zoom: None,
            camera_orbit: 0.0,
            camera_mode: CameraMode::Orthographic,
            plan_mode: false,
            archviz_fov: 46.0,
            archviz_eye_height: 1.55,
            archviz_walk_distance_m: WALK_CAMERA_DISTANCE_M,
            archviz_yaw: None,
            archviz_pitch: 0.0,
            crowd: None,
            residents: None,
            kit: "coastal".into(),
            fixture_tier: FixtureTier::default(),
            allow_adapter_fallback: false,
            present_mode: None,
            quality: QualityTier::default(),

            #[cfg(feature = "demos")]
            demo: false,
            #[cfg(feature = "demos")]
            tour: None,
            #[cfg(feature = "demos")]
            journey_rate: None,
            #[cfg(feature = "demos")]
            stairs_demo: false,
            #[cfg(feature = "demos")]
            workshop_demo: false,
            #[cfg(feature = "demos")]
            cellar_demo: false,
            #[cfg(feature = "demos")]
            civic_scene: None,
            #[cfg(feature = "demos")]
            fringe_demo: false,
            #[cfg(feature = "demos")]
            compact_demo: false,
            #[cfg(feature = "demos")]
            court_scene: None,
            #[cfg(feature = "demos")]
            hotel_demo: false,
            #[cfg(feature = "demos")]
            hall_hotel: None,
            #[cfg(feature = "demos")]
            hall_at: None,
            #[cfg(feature = "demos")]
            shop_flat: None,
            #[cfg(feature = "demos")]
            shop_at: None,
            #[cfg(feature = "demos")]
            motel_demo: false,
            #[cfg(feature = "demos")]
            industry_scene: None,
            #[cfg(feature = "demos")]
            estate_demo: false,
            #[cfg(feature = "demos")]
            tract_demo: None,
            #[cfg(feature = "demos")]
            tract_at: None,
            #[cfg(feature = "demos")]
            dense_block_demo: false,
            #[cfg(feature = "demos")]
            housing_mix_demo: false,
            #[cfg(feature = "demos")]
            compact_row_demo: None,
            #[cfg(feature = "demos")]
            row_at: None,
            #[cfg(feature = "demos")]
            hotel_at: None,
            #[cfg(feature = "demos")]
            motel_at: None,
            #[cfg(feature = "demos")]
            attached_homes_demo: false,
            #[cfg(feature = "demos")]
            attached_jog_demo: false,
            #[cfg(feature = "demos")]
            housing_district_demo: false,
            #[cfg(feature = "demos")]
            rural_scene: None,
            #[cfg(feature = "demos")]
            housing_scene: None,
        };
        let mut supplied_seed = false;
        let mut selected_region = None;
        let mut iter = collected.into_iter().peekable();
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--seed" => {
                    let value = iter.next().ok_or("--seed requires an unsigned integer")?;
                    options.seed = value.parse().map_err(|_| format!("Invalid seed {value}"))?;
                    supplied_seed = true;
                }
                "--save" => options.save = iter.next().ok_or("--save requires a path")?.into(),
                "--fittings-draft" => {
                    let path = iter
                        .next()
                        .filter(|s| !s.is_empty() && !s.starts_with("--"))
                        .ok_or("--fittings-draft requires a path")?;
                    options.fittings_draft = Some(path.into());
                }
                "--watch-fittings" => options.watch_fittings = true,
                "--capture" => {
                    options.capture = iter.next().ok_or("--capture requires a path")?.into()
                }
                "--hide-hud" => options.hide_hud = true,
                "--trajectory-hud" => {
                    options.trajectory_hud = true;
                    if let Some(next) = iter.peek()
                        && !next.starts_with('-')
                        && let Ok(idx) = next.parse::<usize>()
                    {
                        let _ = iter.next();
                        options.trajectory_spotlight = idx % 12;
                    }
                }
                "--pilgrimage-hud" => {
                    options.pilgrimage_hud = true;
                    if let Some(next) = iter.peek()
                        && !next.starts_with('-')
                        && let Ok(idx) = next.parse::<usize>()
                    {
                        let _ = iter.next();
                        options.pilgrimage_stage = idx.min(4);
                    }
                }
                "--life-hud" => {
                    options.life_hud = true;
                    if let Some(next) = iter.peek()
                        && !next.starts_with('-')
                        && let Ok(idx) = next.parse::<usize>()
                    {
                        let _ = iter.next();
                        options.life_hud_tab = idx % life_sim_hud::TAB_COUNT;
                    }
                }
                "--gameplay-panel" => {
                    options.gameplay_panel = true;
                    if let Some(next) = iter.peek()
                        && !next.starts_with('-')
                    {
                        if next.eq_ignore_ascii_case("treaties")
                            || next.eq_ignore_ascii_case("diplomacy")
                        {
                            let _ = iter.next();
                            options.gameplay_panel_section = 4;
                            options.gameplay_panel_diplomacy = true;
                        } else if let Ok(idx) = next.parse::<usize>() {
                            let _ = iter.next();
                            options.gameplay_panel_section = idx % gameplay_panel::SECTION_COUNT;
                        }
                    }
                }
                "--gameplay-panel-treaties" => {
                    options.gameplay_panel = true;
                    options.gameplay_panel_section = 4;
                    options.gameplay_panel_diplomacy = true;
                    options.life_hud = true;
                    options.life_hud_tab = 4;
                }
                "--inspect-resident" => {
                    options.life_hud = true;
                    if let Some(next) = iter.peek()
                        && !next.starts_with('-')
                        && let Ok(idx) = next.parse::<usize>()
                    {
                        let _ = iter.next();
                        options.life_hud_resident_idx = idx;
                    }
                }
                "--follow-resident" => {
                    options.follow_resident = true;
                    if let Some(next) = iter.peek()
                        && !next.starts_with('-')
                        && let Ok(idx) = next.parse::<usize>()
                    {
                        let _ = iter.next();
                        options.life_hud_resident_idx = idx;
                    }
                }
                "--port-shock" => options.port_shock = true,
                "--cinema-scope" => options.cinema_scope = true,
                "--cinema-rail" => {
                    options.cinema_scope = true;
                    let secs = if let Some(next) = iter.peek()
                        && !next.starts_with('-')
                        && let Ok(parsed) = next.parse::<f32>()
                    {
                        let _ = iter.next();
                        parsed.clamp(3.0, 60.0)
                    } else {
                        10.0
                    };
                    options.cinema_rail_secs = Some(secs);
                }
                "--hero-v2" => {
                    let clip = if let Some(next) = iter.peek()
                        && !next.starts_with('-')
                        && let Ok(parsed) = next.parse::<usize>()
                    {
                        let _ = iter.next();
                        parsed.min(7)
                    } else {
                        0
                    };
                    options.hero_v2_clip = Some(clip);
                }
                "--overview" => options.overview = true,
                "--exterior" => options.exterior = true,
                "--camera-turn" => {
                    let raw = iter.next().ok_or("--camera-turn expects 0, 1, 2, or 3")?;
                    let turns: u8 = raw
                        .parse()
                        .map_err(|_| format!("Invalid --camera-turn {raw}; expected 0..=3"))?;
                    if turns > 3 {
                        return Err(format!("Invalid --camera-turn {turns}; expected 0..=3"));
                    }
                    options.camera_turn = Some(turns);
                }
                "--camera-zoom" => {
                    let raw = iter
                        .next()
                        .ok_or("--camera-zoom expects a scale in 0.35..=8.0")?;
                    let scale: f32 = raw
                        .parse()
                        .map_err(|_| format!("Invalid --camera-zoom {raw}"))?;
                    if !scale.is_finite() || !(0.35..=8.0).contains(&scale) {
                        return Err(format!(
                            "Invalid --camera-zoom {scale}; expected 0.35..=8.0"
                        ));
                    }
                    options.camera_zoom = Some(scale);
                }
                "--day-of-year" => {
                    let raw = iter
                        .next()
                        .ok_or("--day-of-year expects an integer day in 0..=364")?;
                    let day: u16 = raw
                        .parse()
                        .map_err(|_| format!("Invalid --day-of-year {raw}; expected 0..=364"))?;
                    options.start_day_of_year = Some(day % 365);
                }
                "--camera-orbit" => {
                    let raw = iter
                        .next()
                        .ok_or("--camera-orbit expects degrees in -360..=360")?;
                    let deg: f32 = raw
                        .parse()
                        .map_err(|_| format!("Invalid --camera-orbit {raw}"))?;
                    if !deg.is_finite() || !(-360.0..=360.0).contains(&deg) {
                        return Err(format!("Invalid --camera-orbit {deg}; expected -360..=360"));
                    }
                    options.camera_orbit = deg;
                }
                "--camera-mode" | "--view-mode" => {
                    let raw = iter.next().ok_or(
                        "--view-mode/--camera-mode expects iso|ortho, plan|topdown, or archviz|dev|showcase",
                    )?;
                    match raw.to_ascii_lowercase().as_str() {
                        "iso" | "isometric" | "zomboid" | "pz" | "ortho" | "orthographic" => {
                            options.camera_mode = CameraMode::Orthographic;
                            options.plan_mode = false;
                        }
                        "plan" | "topdown" | "top-down" | "floorplan" => {
                            options.camera_mode = CameraMode::Orthographic;
                            options.plan_mode = true;
                        }
                        "archviz" | "dev" | "showcase" | "perspective" | "realestate" => {
                            options.camera_mode = CameraMode::ArchVizPerspective;
                            options.plan_mode = false;
                        }
                        _ => {
                            return Err(format!(
                                "Invalid --view-mode/--camera-mode {raw}; expected iso, plan, or archviz"
                            ));
                        }
                    }
                }
                "--fov" => {
                    let raw = iter.next().ok_or("--fov expects degrees in 20..=90")?;
                    let deg: f32 = raw.parse().map_err(|_| format!("Invalid --fov {raw}"))?;
                    if !deg.is_finite() || !(20.0..=90.0).contains(&deg) {
                        return Err(format!("Invalid --fov {deg}; expected 20..=90"));
                    }
                    options.archviz_fov = deg;
                }
                "--eye-height" => {
                    let raw = iter
                        .next()
                        .ok_or("--eye-height expects metres in 0.6..=3.2")?;
                    let h: f32 = raw
                        .parse()
                        .map_err(|_| format!("Invalid --eye-height {raw}"))?;
                    if !h.is_finite() || !(0.6..=3.2).contains(&h) {
                        return Err(format!("Invalid --eye-height {h}; expected 0.6..=3.2"));
                    }
                    options.archviz_eye_height = h;
                }
                "--camera-distance" => {
                    let expected = "--camera-distance expects metres in 0..=8";
                    let distance = iter
                        .next()
                        .ok_or(expected)?
                        .parse::<f32>()
                        .map_err(|_| expected)?;
                    if !(0.0..=8.0).contains(&distance) {
                        return Err(expected.into());
                    }
                    options.archviz_walk_distance_m = distance;
                }
                "--camera-yaw" => {
                    let raw = iter
                        .next()
                        .ok_or("--camera-yaw expects degrees in -360..=360")?;
                    let deg: f32 = raw
                        .parse()
                        .map_err(|_| format!("Invalid --camera-yaw {raw}"))?;
                    if !deg.is_finite() || !(-360.0..=360.0).contains(&deg) {
                        return Err(format!("Invalid --camera-yaw {deg}; expected -360..=360"));
                    }
                    options.archviz_yaw = Some(deg);
                }
                "--camera-pitch" => {
                    let raw = iter
                        .next()
                        .ok_or("--camera-pitch expects degrees in -45..=45")?;
                    let deg: f32 = raw
                        .parse()
                        .map_err(|_| format!("Invalid --camera-pitch {raw}"))?;
                    if !deg.is_finite() || !(-45.0..=45.0).contains(&deg) {
                        return Err(format!("Invalid --camera-pitch {deg}; expected -45..=45"));
                    }
                    options.archviz_pitch = deg;
                }
                "--capture-fixed" => options.capture_fixed = true,
                "--allow-adapter-fallback" => options.allow_adapter_fallback = true,
                "--record-fps" => {
                    options.record_rate = Some(
                        iter.next()
                            .ok_or("--record-fps expects 15 or 30")?
                            .parse()?,
                    );
                }
                "--record" => {
                    options.record =
                        Some(iter.next().ok_or("--record requires an MP4 path")?.into());
                }
                "--resume" => options.resume = true,
                "--market" => {
                    if options.market.replace(MarketMode::Explore).is_some() {
                        return Err("Choose one market mode".into());
                    }
                }
                "--visit" => {
                    let site = iter.next().ok_or("--visit expects a site kind")?;
                    if options
                        .visit
                        .replace(
                            StartSite::parse(&site)
                                .ok_or_else(|| format!("Unknown site kind {site}"))?,
                        )
                        .is_some()
                    {
                        return Err("Choose one starting site".into());
                    }
                }
                "--observe" => options.observe = true,
                "--expedition-tour" => {
                    let secs = if let Some(next) = iter.peek()
                        && !next.starts_with('-')
                    {
                        let raw = iter.next().ok_or("--expedition-tour expects seconds")?;
                        let parsed: f32 = raw.parse().map_err(|_| {
                            format!("Invalid --expedition-tour duration {raw}; expected 12..=600")
                        })?;
                        if !parsed.is_finite()
                            || !(expedition_tour::MIN_EXPEDITION_TOUR_SECS
                                ..=expedition_tour::MAX_EXPEDITION_TOUR_SECS)
                                .contains(&parsed)
                        {
                            return Err(format!(
                                "--expedition-tour duration {parsed} must be between {} and {} seconds",
                                expedition_tour::MIN_EXPEDITION_TOUR_SECS,
                                expedition_tour::MAX_EXPEDITION_TOUR_SECS,
                            ));
                        }
                        parsed
                    } else {
                        expedition_tour::DEFAULT_EXPEDITION_TOUR_SECS
                    };
                    options.expedition_tour = Some(secs);
                }
                "--odyssey" => {
                    let secs = if let Some(next) = iter.peek()
                        && !next.starts_with('-')
                    {
                        let raw = iter.next().ok_or("--odyssey expects seconds")?;
                        let parsed: f32 = raw.parse().map_err(|_| {
                            format!("Invalid --odyssey duration {raw}; expected 20..=600")
                        })?;
                        if !parsed.is_finite()
                            || !(expedition_tour::MIN_ODYSSEY_SECS
                                ..=expedition_tour::MAX_ODYSSEY_SECS)
                                .contains(&parsed)
                        {
                            return Err(format!(
                                "--odyssey duration {parsed} must be between {} and {} seconds",
                                expedition_tour::MIN_ODYSSEY_SECS,
                                expedition_tour::MAX_ODYSSEY_SECS,
                            ));
                        }
                        parsed
                    } else {
                        expedition_tour::DEFAULT_ODYSSEY_SECS
                    };
                    options.odyssey = Some(secs);
                }
                "--lifetime-track" => {
                    let count = if let Some(next) = iter.peek()
                        && !next.starts_with('-')
                        && let Ok(parsed) = next.parse::<usize>()
                    {
                        let _ = iter.next();
                        parsed.clamp(1, 16)
                    } else {
                        8
                    };
                    options.lifetime_track = Some(count);
                    options.observe = true;
                    options.region = true;
                }
                "--observe-route" => {
                    let path = iter
                        .next()
                        .ok_or("--observe-route requires an itinerary file")?;
                    if options.observe_route.replace(PathBuf::from(path)).is_some() {
                        return Err("Choose one observation itinerary".into());
                    }
                    options.observe = true;
                }
                "--profile-route" => options.profile_route = true,
                "--walkthrough" => {
                    let seconds = iter
                        .next()
                        .and_then(|v| v.parse::<u32>().ok())
                        .filter(|s| (8..=600).contains(s))
                        .ok_or("--walkthrough requires 8 to 600 seconds")?;
                    options.walkthrough = Some(seconds);
                    options.observe = true;
                }
                "--routine-act" => {
                    let raw = iter
                        .next()
                        .ok_or("--routine-act requires morning|breakfast|commute|work|lunch|leisure|bedtime")?;
                    options.routine_act = Some(raw.parse()?);
                    options.observe = true;
                }
                "--region" | "--expedition" => {
                    let region = arg == "--region";
                    if selected_region
                        .replace(region)
                        .is_some_and(|prev| prev != region)
                    {
                        return Err("Choose one world source".into());
                    }
                }
                "--pcg-v2" => options.pcg_v2 = true,
                "--venues-v2" => options.venues_v2 = true,
                "--non-grid-towns" => options.non_grid_towns = true,
                "--megaprojects" => options.megaprojects = true,
                "--nts-micro" => options.nts_micro = true,
                "--urban-planning" => options.urban_planning = true,
                "--modular-variants" => options.modular_variants = true,
                "--macro-atlas-v2" => {
                    options.macro_atlas_v2 = true;
                    options.pcg_v2 = true;
                }
                "--geology-v3" => {
                    options.geology_v3 = true;
                    options.pcg_v2 = true;
                }
                "--classic-atlas" => options.classic_atlas = true,
                "--world-version" => {
                    let raw = iter.next().ok_or(
                        "--world-version requires a generator version (e.g. 215, 300, 400)",
                    )?;
                    let trimmed = raw
                        .strip_prefix('v')
                        .or_else(|| raw.strip_prefix('V'))
                        .unwrap_or(&raw);
                    let ver: u32 = trimmed
                        .parse()
                        .map_err(|_| format!("Invalid --world-version {raw}"))?;
                    if !(worldgen::regional::LEGACY_REGION_GENERATOR_VERSION
                        ..=worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION)
                        .contains(&ver)
                    {
                        return Err(format!(
                            "Invalid --world-version {ver}; expected {}..={}",
                            worldgen::regional::LEGACY_REGION_GENERATOR_VERSION,
                            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION
                        ));
                    }
                    options.world_version = Some(ver);
                }
                "--weather" => {
                    let raw = iter
                        .next()
                        .ok_or("--weather expects clear|overcast|rain|storm|fog|cold-snap|snow")?;
                    options.weather_override = Some(match raw.to_ascii_lowercase().as_str() {
                        "clear" | "sunny" => sandbox_world::WeatherKind::Clear,
                        "overcast" | "cloudy" => sandbox_world::WeatherKind::Overcast,
                        "rain" | "rainy" | "wet" => sandbox_world::WeatherKind::Rain,
                        "storm" | "stormy" => sandbox_world::WeatherKind::Storm,
                        "fog" | "foggy" => sandbox_world::WeatherKind::Fog,
                        "cold-snap" | "cold_snap" | "coldsnap" | "snow" | "winter" => {
                            sandbox_world::WeatherKind::ColdSnap
                        }
                        _ => {
                            return Err(format!(
                                "Invalid --weather {raw}; expected clear, overcast, rain, storm, fog, or cold-snap"
                            ));
                        }
                    });
                }
                "--region-map" => options.region_map = true,
                "--map-zoom" => {
                    let raw = iter.next().ok_or("--map-zoom requires 1, 2, 3, or 4")?;
                    let parsed = raw
                        .parse::<u8>()
                        .map_err(|_| format!("Invalid --map-zoom value: {raw}"))?;
                    if !(1..=4).contains(&parsed) {
                        return Err("--map-zoom must be in 1..=4".into());
                    }
                    options.map_zoom = parsed - 1;
                }
                "--extension-dir" => {
                    let raw = iter
                        .next()
                        .ok_or("--extension-dir requires a directory path")?;
                    options.extension_dirs.push(PathBuf::from(raw));
                }
                "--hour" => {
                    let raw = iter.next().ok_or("--hour requires a value in 0..24")?;
                    let parsed = raw
                        .parse::<f32>()
                        .map_err(|_| format!("Invalid --hour value: {raw}"))?;
                    if !parsed.is_finite() {
                        return Err("--hour must be finite".into());
                    }
                    options.start_hour = Some(parsed.rem_euclid(24.0));
                }
                "--dump-commonsense-trace" => {
                    let path = iter
                        .next()
                        .ok_or("--dump-commonsense-trace requires a file path")?;
                    options.dump_commonsense_trace = Some(PathBuf::from(path));
                }
                "--residents" => {
                    if options.residents.is_some() {
                        return Err("Choose a single district population".into());
                    }
                    options.residents = Some(town_population::target(iter.next())?);
                }
                "--crowd" => {
                    let count = if let Some(next) = iter.peek()
                        && !next.starts_with('-')
                        && let Ok(parsed) = next.parse::<usize>()
                    {
                        let _ = iter.next();
                        parsed.max(1)
                    } else {
                        1_000
                    };
                    options.crowd = Some(count);
                }
                "--kit" => options.kit = iter.next().ok_or("--kit requires a name or path")?,
                "--fixture-tier" => {
                    options.fixture_tier = iter
                        .next()
                        .ok_or("--fixture-tier expects base or detailed")?
                        .parse()?;
                }
                "--present-mode" => {
                    let value = iter
                        .next()
                        .ok_or("--present-mode expects fifo, mailbox, or immediate")?;
                    options.present_mode = Some(parse_present_mode(&value)?);
                }
                "--quality" => {
                    let value = iter
                        .next()
                        .ok_or("--quality expects balanced, high, or path-traced")?;
                    options.quality = value.parse()?;
                }
                "--dx12" => options.dx12 = true,
                "--adapter" => {
                    let sub = iter.next().ok_or("--adapter requires a GPU substring")?;
                    options.adapter = Some(sub);
                }
                "--cinema-35mm" => options.cinema_35mm = true,
                "--film-spec" => {
                    let path = iter
                        .next()
                        .ok_or("--film-spec requires a .lisp file path")?;
                    options.film_spec = Some(PathBuf::from(path));
                }
                "--slm-url" => {
                    let url = iter.next().ok_or("--slm-url requires a URL")?;
                    options.slm_url = Some(url);
                }
                #[cfg(feature = "demos")]
                _ => Self::parse_demo_arg(arg.as_str(), &mut iter, &mut options)?,
                #[cfg(not(feature = "demos"))]
                _ => return Err(format!("Unknown option {arg}")),
            }
        }
        if options.watch_fittings && options.fittings_draft.is_none() {
            return Err("--watch-fittings requires --fittings-draft PATH".into());
        }
        Self::finalize_options(&mut options, supplied_seed, selected_region)?;
        options.check_population()?;
        Ok(options)
    }

    #[cfg(feature = "demos")]
    fn parse_demo_arg(
        arg: &str,
        args: &mut impl Iterator<Item = String>,
        options: &mut Self,
    ) -> Result<(), String> {
        use housing_demo::HousingScene;
        use road_tour::TourKind;
        use rural_demo::RuralScene;
        match arg {
            "--demo" => options.demo = true,
            "--fringe-demo" => options.fringe_demo = true,
            "--compact-demo" => options.compact_demo = true,
            "--estate-demo" => options.estate_demo = true,
            "--tract-demo" => options.tract_demo = Some(tract_demo::VisitKind::Street),
            "--urban-block-demo" => options.tract_demo = Some(tract_demo::VisitKind::UrbanLoop),
            "--dense-block-demo" => options.dense_block_demo = true,
            "--tract-at" | "--row-at" | "--motel-at" | "--hotel-at" | "--hall-hotel-at"
            | "--shop-flat-at" => {
                let address = match arg {
                    "--tract-at" => &mut options.tract_at,
                    "--row-at" => &mut options.row_at,
                    "--hotel-at" => &mut options.hotel_at,
                    "--shop-flat-at" => &mut options.shop_at,
                    "--hall-hotel-at" => &mut options.hall_at,
                    _ => &mut options.motel_at,
                };
                if address.is_some() {
                    return Err(format!("Specify one {arg} X Y address."));
                }
                let mut coordinate = || {
                    args.next()
                        .and_then(|v| v.parse::<i32>().ok())
                        .ok_or("expected two signed integer coordinates")
                };
                *address = Some(Point::new(coordinate()?, coordinate()?));
            }
            "--compact-row-demo" | "--compact-row-jog-demo" => {
                if options
                    .compact_row_demo
                    .replace(arg == "--compact-row-jog-demo")
                    .is_some()
                {
                    return Err("Choose one compact-row walk.".into());
                }
            }
            "--attached-jog-demo" => options.attached_jog_demo = true,
            "--attached-homes-demo" => options.attached_homes_demo = true,
            "--housing-mix-demo" => options.housing_mix_demo = true,
            "--housing-district-demo" => options.housing_district_demo = true,
            "--tract-pair-demo" => options.tract_demo = Some(tract_demo::VisitKind::NeighborPair),
            "--civic-demo" | "--civic-evening" => {
                if options.civic_scene.is_some() {
                    return Err("Choose one civic walkthrough".into());
                }
                options.civic_scene = Some(if arg == "--civic-evening" {
                    CivicScene::EveningMeeting
                } else {
                    CivicScene::Library
                });
            }
            "--tour" => options.select_tour(TourKind::Town)?,
            "--metro-tour" => options.select_tour(TourKind::Metro)?,
            "--downtown-tour" => options.select_tour(TourKind::Downtown)?,
            "--approach-tour" => {
                options.select_tour(TourKind::Approach(road_tour::Approach::parse(args)?))?
            }
            "--journey" => options.select_tour(TourKind::Journey)?,
            "--journey-rate" => {
                let value = args.next().ok_or("--journey-rate requires a number")?;
                let rate = value
                    .parse::<f32>()
                    .map_err(|_| format!("Invalid journey rate {value}"))?;
                if !(1.0..=6.0).contains(&rate) {
                    return Err("--journey-rate must be between 1 and 6".into());
                }
                options.journey_rate = Some(rate);
            }
            "--stairs-demo" => options.stairs_demo = true,
            "--workshop-demo" => options.workshop_demo = true,
            "--cellar-demo" => options.cellar_demo = true,
            "--hotel-demo" => options.hotel_demo = true,
            "--shop-flat-demo" => {
                use shop_flat_demo::Program;
                options.shop_flat = Some(match args.next().as_deref() {
                    Some("exterior") => Program::Exterior,
                    Some("business") => Program::Business,
                    Some("rear") => Program::Rear,
                    Some("transverse") => Program::Transverse,
                    Some("gallery") => Program::Gallery,
                    Some("gallery-other") => Program::GalleryOther,
                    Some("gallery-three") => Program::GalleryThree,
                    Some("gallery-hall") => Program::GalleryHall,
                    Some("gallery-living") => Program::GalleryLiving,
                    _ => {
                        return Err(
                            "--shop-flat-demo requires exterior, business, rear, transverse, gallery, gallery-other, gallery-three, gallery-hall or gallery-living"
                                .into(),
                        );
                    }
                });
            }
            "--hall-hotel-demo" => {
                options.hall_hotel = Some(match args.next().as_deref() {
                    Some("compact") => worldgen::hall_hotel::HallHotelProgram::Compact32,
                    Some("dining") => worldgen::hall_hotel::HallHotelProgram::Dining34,
                    _ => return Err("--hall-hotel-demo requires compact or dining".into()),
                })
            }
            "--motel-demo" => options.motel_demo = true,
            "--court-demo" => {
                options.court_scene = Some(match args.next().as_deref() {
                    Some("garden") => CourtKind::Garden,
                    Some("market") => CourtKind::Market,
                    _ => return Err("--court-demo expects garden or market".into()),
                });
            }
            "--industry-demo" => {
                options.industry_scene = Some(match args.next().as_deref() {
                    Some("warehouse") => IndustryKind::Warehouse,
                    Some("fabrication") => IndustryKind::Fabrication,
                    _ => return Err("--industry-demo expects warehouse or fabrication".into()),
                });
            }
            "--studio-demo" | "--studio-hall-demo" | "--studio-transfer-demo" => {
                if options.housing_scene.is_some() {
                    return Err("Choose one housing visit".into());
                }
                let layout = match arg {
                    "--studio-hall-demo" => housing_demo::StudioLayout::Branched,
                    "--studio-transfer-demo" => housing_demo::StudioLayout::Transfer,
                    _ => housing_demo::StudioLayout::Straight,
                };
                options.housing_scene = Some(HousingScene::Studio(layout));
            }
            "--housing-demo" => {
                if options.housing_scene.is_some() {
                    return Err("Choose one housing visit".into());
                }
                options.housing_scene = Some(match args.next().as_deref() {
                    Some("apartment") => HousingScene::Apartment,
                    Some("shop") => HousingScene::Shop,
                    Some("shop-front") => {
                        HousingScene::ShopAccess(worldgen::regional::ShopAccessKind::FrontLobby)
                    }
                    Some("shop-side") => {
                        HousingScene::ShopAccess(worldgen::regional::ShopAccessKind::SidePassage)
                    }
                    Some("retail-stack") => HousingScene::RetailStack,
                    Some("setback") => HousingScene::Setback,
                    Some("tower") => HousingScene::Tower,
                    Some("infill") => HousingScene::Infill,
                    Some("walkup-hall") => HousingScene::WalkupHall,
                    Some("walkup-vestibule") => HousingScene::WalkupVestibule,
                    Some("center-hall") => HousingScene::Detached(DetachedHouseFamily::CenterHall),
                    Some("side-hall-wing") => {
                        HousingScene::Detached(DetachedHouseFamily::SideHallWing)
                    }
                    Some("rear-stair") => HousingScene::Detached(DetachedHouseFamily::RearStair),
                    _ => {
                        return Err(
                            "--housing-demo expects apartment, shop, shop-front, shop-side, retail-stack, setback, tower, infill, walkup-hall, walkup-vestibule, center-hall, side-hall-wing or rear-stair"
                                .into(),
                        );
                    }
                });
            }
            "--rural-demo" => {
                options.rural_scene = Some(match args.next().as_deref() {
                    Some("farm") => RuralScene::Farm,
                    Some("shore") => RuralScene::Shore,
                    _ => return Err("--rural-demo requires farm or shore".into()),
                });
            }
            "--market-demo" => {
                if options.market.replace(MarketMode::Observe).is_some() {
                    return Err("Choose one market mode".into());
                }
            }
            _ => return Err(format!("Unknown option {arg}")),
        }
        Ok(())
    }

    fn finalize_options(
        options: &mut Self,
        supplied_seed: bool,
        selected_region: Option<bool>,
    ) -> Result<(), String> {
        if options.market.is_some() && options.visit.is_some() {
            return Err("Choose either a market visit or --visit".into());
        }
        if options.walkthrough.is_some() && options.observe_route.is_some() {
            return Err("Choose one walkthrough or observation itinerary".into());
        }
        if options.expedition_tour.is_some() && options.odyssey.is_some() {
            return Err("--odyssey cannot be combined with --expedition-tour".into());
        }
        if options.expedition_tour.is_some() || options.odyssey.is_some() {
            let flag = if options.odyssey.is_some() {
                "--odyssey"
            } else {
                "--expedition-tour"
            };
            if selected_region == Some(false) {
                return Err(format!("{flag} requires a regional world"));
            }
            if options.observe || options.market.is_some() || options.historical_capture() {
                return Err(format!(
                    "{flag} cannot be combined with --observe, --market, or demo flags"
                ));
            }
            if options.profile_route {
                return Err(format!("--profile-route cannot be combined with {flag}"));
            }
        }
        if options.profile_route {
            if options.observe_route.is_none() && options.walkthrough.is_none() {
                return Err("--profile-route requires --observe-route or --walkthrough".into());
            }
            if options.record.is_some() || options.record_rate.is_some() || options.capture_fixed {
                return Err("--profile-route requires a live window without recording".into());
            }
        }
        if (options.visit.is_some() || options.observe) && options.historical_capture()
            || options.observe && options.market == Some(MarketMode::Observe)
        {
            return Err("Use --visit and --observe with an ordinary world".into());
        }

        #[cfg(feature = "demos")]
        let approach = matches!(options.tour, Some(road_tour::TourKind::Approach(_)));
        #[cfg(not(feature = "demos"))]
        let approach = false;

        if approach
            && (selected_region == Some(false)
                || (options.resume && options.save.as_os_str().is_empty()))
        {
            return Err(
                "Use a regional world and specify --save when resuming an approach tour".into(),
            );
        }
        let starting_site = options.starting_site();
        if let (Some(region), Some(kind)) = (selected_region, starting_site)
            && region == (kind == StartSite::Building(SiteKind::Outpost))
        {
            return Err("Starting site belongs to another world source".into());
        }
        options.region = selected_region.unwrap_or_else(|| {
            starting_site.map_or(!options.historical_capture() || approach, |k| {
                k != StartSite::Building(SiteKind::Outpost)
            })
        });
        if options.expedition_tour.is_some() || options.odyssey.is_some() {
            options.region = true;
            if !options.classic_atlas {
                options.pcg_v2 = true;
                options.venues_v2 = true;
                options.megaprojects = true;
                options.non_grid_towns = true;
            }
        }
        // Promote unified modern `v400` atlas (`pcg_v2 + venues_v2 + megaprojects + non_grid_towns`)
        // across BOTH ordinary regional launches AND `--visit` presets unless the caller explicitly
        // pinned `--classic-atlas` or `--world-version`, or requested a historical v217 real-scale
        // fixture or non-regional preview.
        let is_historical_real_scale_visit = matches!(
            starting_site,
            Some(
                StartSite::AirportApron(_, true)
                    | StartSite::FactoryDockV217
                    | StartSite::FactoryInsideV217
                    | StartSite::SubwayCutawayV217
            )
        );
        let is_non_regional_visit = matches!(
            starting_site,
            Some(StartSite::Building(SiteKind::Outpost) | StartSite::ProcInterior(_))
        );
        if let Some(ver) = options.world_version {
            if ver >= worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION {
                options.pcg_v2 = true;
                options.non_grid_towns = true;
            } else if ver >= worldgen::regional::PCG_V2_REGION_GENERATOR_VERSION {
                options.pcg_v2 = true;
            }
        } else if matches!(starting_site, Some(StartSite::GridHome(..))) && !options.classic_atlas {
            // The grid visit needs a district populated from grid leases.
            // Explicit layers and version pins still take precedence.
            options.pcg_v2 = true;
        } else if options.region
            && !options.classic_atlas
            && !is_historical_real_scale_visit
            && !is_non_regional_visit
            && options.market.is_none()
            && !options.resume
            && !options.historical_capture()
        {
            options.pcg_v2 = true;
            options.venues_v2 = true;
            options.megaprojects = true;
            options.non_grid_towns = true;
        }
        // Rainy Civic Commons Plaza showcase (`--visit wet-puddles`) spawns active plaza
        // pedestrians with rain umbrellas & raincoats unless the caller specified `--crowd`.
        if options.crowd.is_none() && starting_site == Some(StartSite::WetPuddles) {
            options.crowd = Some(64);
        }
        if options.market.is_some() && !supplied_seed {
            options.seed = 42;
        }
        #[cfg(feature = "demos")]
        if options.housing_district_demo && !supplied_seed {
            options.seed = housing_district_demo::STUDY_SEED;
        }

        #[cfg(feature = "demos")]
        {
            use road_tour::TourKind;
            if [
                options.demo,
                options.market.is_some(),
                options.tour.is_some(),
                options.stairs_demo,
                options.workshop_demo,
                options.cellar_demo,
                options.civic_scene.is_some(),
                options.fringe_demo,
                options.compact_demo,
                options.court_scene.is_some(),
                options.hotel_demo,
                options.hall_hotel.is_some(),
                options.shop_flat.is_some(),
                options.motel_demo,
                options.industry_scene.is_some(),
                options.estate_demo,
                options.tract_demo.is_some(),
                options.dense_block_demo,
                options.housing_mix_demo,
                options.compact_row_demo.is_some(),
                options.attached_homes_demo,
                options.attached_jog_demo,
                options.housing_district_demo,
                options.rural_scene.is_some(),
                options.housing_scene.is_some(),
                options.resume
                    && !approach
                    && options.market != Some(MarketMode::Explore)
                    && !options.hotel_demo
                    && options.hall_hotel.is_none()
                    && options.shop_flat.is_none(),
            ]
            .into_iter()
            .filter(|&mode| mode)
            .count()
                > 1
            {
                return Err("Choose a single demo or --resume".into());
            }
            if options.journey_rate.is_some() && options.tour != Some(TourKind::Journey) {
                return Err("--journey-rate requires --journey".into());
            }
            if options.shop_at.is_some() && (options.shop_flat.is_none() || options.resume) {
                return Err("--shop-flat-at requires a fresh shop-flat visit".into());
            }
            if options.hall_at.is_some() && options.hall_hotel.is_none() {
                return Err("--hall-hotel-at requires --hall-hotel-demo".into());
            }
            if options.capture_fixed
                && ((options.hall_hotel.is_none()
                    && options.shop_flat.is_none()
                    && options.market != Some(MarketMode::Observe)
                    && !approach
                    && !options.observe
                    && options.expedition_tour.is_none()
                    && options.odyssey.is_none())
                    || options.record.is_none()
                    || (options.resume && !options.observe && !approach))
            {
                return Err(
                    "--capture-fixed requires a recorded hall hotel, shop-flat, market, approach, --expedition-tour, --odyssey, or --observe"
                        .into(),
                );
            }
            if options.hotel_at.is_some() && !options.hotel_demo {
                return Err("--hotel-at requires --hotel-demo".into());
            }
            if options.hotel_at.is_some() && options.resume {
                return Err("A resumed hotel tour uses the building in its checkpoint".into());
            }
            if options.motel_at.is_some() && !options.motel_demo {
                return Err("--motel-at requires --motel-demo".into());
            }
            if options.tract_at.is_some()
                && options.tract_demo != Some(tract_demo::VisitKind::Street)
            {
                return Err("--tract-at requires --tract-demo".into());
            }
            if options.row_at.is_some() && options.compact_row_demo.is_none() {
                return Err(
                    "--row-at requires --compact-row-demo or --compact-row-jog-demo".into(),
                );
            }
        }
        #[cfg(not(feature = "demos"))]
        {
            if options.market.is_some() && options.resume {
                // Allowed only for MarketMode::Explore.
            }
            if options.capture_fixed
                && ((!options.observe
                    && options.expedition_tour.is_none()
                    && options.odyssey.is_none())
                    || options.record.is_none())
            {
                return Err(
                    "--capture-fixed requires --observe --record, --expedition-tour --record, or --odyssey --record"
                        .into(),
                );
            }
        }

        if options.record_rate.is_some() && options.record.is_none() {
            return Err("--record-fps requires --record".into());
        }
        if options.record.is_some() && !options.offscreen_capture() {
            return Err("--record requires a demo or driving tour".into());
        }
        if options.save.as_os_str().is_empty() {
            options.save = Self::default_save_path(options, selected_region, starting_site);
        } else if !options.historical_capture() && options.market != Some(MarketMode::Observe) {
            options.save = save::play_path(&options.save);
        }
        Ok(())
    }

    pub fn effective_present_mode(&self) -> PresentMode {
        self.present_mode.unwrap_or(if self.profile_route {
            PresentMode::AutoNoVsync
        } else {
            PresentMode::Fifo
        })
    }

    fn default_save_path(
        options: &Self,
        selected_region: Option<bool>,
        starting_site: Option<StartSite>,
    ) -> PathBuf {
        if let Some(StartSite::ProcInterior(preset)) = starting_site {
            return PathBuf::from(format!(
                "local/sandbox/previews/{}-{}.slsave",
                preset.slug(),
                options.seed
            ));
        }
        if options.market == Some(MarketMode::Explore) {
            return PathBuf::from(format!("local/sandbox/market-{}.slsave", options.seed));
        }
        if options.market == Some(MarketMode::Observe) {
            return options.capture.join("market-checkpoint.json");
        }
        #[cfg(feature = "demos")]
        if let Some(p) = Self::default_demo_save_path(options) {
            return p;
        }
        let path = |region| {
            PathBuf::from(format!(
                "local/sandbox/{}-{}.slsave",
                if region { "region" } else { "expedition" },
                options.seed
            ))
        };
        let preferred = path(options.region);
        if options.resume
            && selected_region.is_none()
            && starting_site.is_none()
            && !save::slot_exists(&preferred)
            && save::slot_exists(&path(false))
        {
            path(false)
        } else {
            preferred
        }
    }

    #[cfg(feature = "demos")]
    fn default_demo_save_path(options: &Self) -> Option<PathBuf> {
        use housing_demo::HousingScene;
        if options.drive_capture() {
            Some(options.capture.join("tour-end.json"))
        } else if options.cellar_demo {
            Some(options.capture.join("cellar.json"))
        } else if options.fringe_demo {
            Some(options.capture.join("fringe-house.json"))
        } else if options.compact_demo {
            Some(options.capture.join("compact-house.json"))
        } else if let Some(scene) = options.civic_scene {
            Some(options.capture.join(match scene {
                CivicScene::Library => "civic-library.json",
                CivicScene::EveningMeeting => "civic-evening.json",
            }))
        } else if options.shop_flat.is_some() {
            Some(options.capture.join("shop-flat-checkpoint.json"))
        } else if options.hall_hotel.is_some() {
            Some(options.capture.join("hall-hotel-checkpoint.json"))
        } else if options.hotel_demo {
            Some(options.capture.join("hotel-checkpoint.json"))
        } else if options.motel_demo {
            Some(options.capture.join("motel-checkpoint.json"))
        } else if options.court_scene.is_some() {
            Some(options.capture.join("court.json"))
        } else if options.industry_scene.is_some() {
            Some(options.capture.join("industry.json"))
        } else if options.estate_demo {
            Some(options.capture.join("estate-checkpoint.json"))
        } else if options.tract_demo == Some(tract_demo::VisitKind::UrbanLoop) {
            Some(options.capture.join("urban-block-checkpoint.json"))
        } else if options.dense_block_demo {
            Some(options.capture.join("dense-block-checkpoint.json"))
        } else if options.attached_homes_demo
            || options.attached_jog_demo
            || options.compact_row_demo.is_some()
        {
            Some(options.capture.join("attached-checkpoint.json"))
        } else if options.housing_mix_demo {
            Some(options.capture.join("housing-mix-checkpoint.json"))
        } else if options.tract_demo.is_some() {
            Some(options.capture.join("tract-checkpoint.json"))
        } else if options.storey_capture() {
            Some(options.capture.join("upstairs.json"))
        } else if options.rural_scene.is_some() {
            Some(options.capture.join("farm-expedition.json"))
        } else if matches!(options.housing_scene, Some(HousingScene::Studio(_))) {
            Some(options.capture.join("studio-checkpoint.json"))
        } else if options.housing_scene.is_some() {
            Some(options.capture.join("upstairs.json"))
        } else if options.demo {
            Some(options.capture.join("demo-expedition.json"))
        } else {
            None
        }
    }

    pub fn storey_capture(&self) -> bool {
        #[cfg(feature = "demos")]
        {
            self.stairs_demo || self.workshop_demo || self.cellar_demo
        }
        #[cfg(not(feature = "demos"))]
        {
            false
        }
    }

    pub fn drive_capture(&self) -> bool {
        #[cfg(feature = "demos")]
        {
            self.tour.is_some()
        }
        #[cfg(not(feature = "demos"))]
        {
            false
        }
    }

    pub fn starting_site(&self) -> Option<StartSite> {
        self.visit
            .or(self.market.map(|_| StartSite::Building(SiteKind::Grocery)))
    }

    pub fn offscreen_capture(&self) -> bool {
        !self.profile_route
            && (self.observe
                || self.expedition_tour.is_some()
                || self.odyssey.is_some()
                || self.market == Some(MarketMode::Observe)
                || self.historical_capture())
    }

    pub fn historical_capture(&self) -> bool {
        #[cfg(feature = "demos")]
        {
            self.demo
                || self.drive_capture()
                || self.storey_capture()
                || self.rural_scene.is_some()
                || self.housing_scene.is_some()
                || self.hotel_demo
                || self.hall_hotel.is_some()
                || self.shop_flat.is_some()
                || self.motel_demo
                || self.court_scene.is_some()
                || self.civic_scene.is_some()
                || self.fringe_demo
                || self.compact_demo
                || self.industry_scene.is_some()
                || self.estate_demo
                || self.tract_demo.is_some()
                || self.dense_block_demo
                || self.housing_mix_demo
                || self.compact_row_demo.is_some()
                || self.attached_homes_demo
                || self.attached_jog_demo
                || self.housing_district_demo
        }
        #[cfg(not(feature = "demos"))]
        {
            false
        }
    }

    #[cfg(feature = "demos")]
    fn select_tour(&mut self, tour: road_tour::TourKind) -> Result<(), String> {
        if self.tour.is_some_and(|earlier| earlier != tour) {
            return Err("Choose a single road survey".into());
        }
        self.tour = Some(tour);
        Ok(())
    }
}

fn ordinary_status(options: &Options) -> &'static str {
    if matches!(options.visit, Some(StartSite::Outdoors(OutdoorSite::Park))) && !options.resume {
        "Follow a park path to the sidewalk and a neighboring building."
    } else if matches!(options.visit, Some(StartSite::Works(_))) && !options.resume {
        "Follow the public path to the workplace entrance or the service lane to receiving."
    } else if matches!(
        options.visit,
        Some(StartSite::Outdoors(_) | StartSite::WoodlandEdge)
    ) && !options.resume
    {
        "Walk the habitat. Use the wheel to look more closely."
    } else if options.visit == Some(StartSite::Airport) && !options.resume {
        "Follow the covered curb to the public entrance."
    } else if options.visit == Some(StartSite::AirportLink) && !options.resume {
        "Board at the tactile pad for the airport terminal."
    } else if options.visit == Some(StartSite::AirportHall) && !options.resume {
        "Read the shuttle board or follow the floor inlay to check-in."
    } else if options.visit == Some(StartSite::AirportCoach) && !options.resume {
        "Read the local bus board and follow the public walk to its curb."
    } else if options.visit == Some(StartSite::SubwayTransfer) && !options.resume {
        "Check live departures here. Follow the inlaid walk to the subway entrance."
    } else if options.visit == Some(StartSite::Postal) && !options.resume {
        "Follow the paved walk to Prairie Post. The service counter has parcels for sorting."
    } else if options.visit == Some(StartSite::LibraryPrint) && !options.resume {
        "Follow the walk to Print & Copy. Request a reading guide at the front desk."
    } else if matches!(options.visit, Some(StartSite::Laundry(_))) && !options.resume {
        "Follow the hotel hall to the linen workroom. The dining hotel has its laundry upstairs."
    } else if options.visit.is_some() && !options.resume {
        "Explore the building. Open your inventory beside a fixture to use its contents."
    } else if options.market.is_some() {
        "Inspect the counter, take supplies or share food with a neighbor."
    } else if options.resume {
        "Saved expedition restored."
    } else {
        "Follow the road to the marked outpost."
    }
}

fn preferred_visit_camera_turn(world: &Sandbox, visit: Option<StartSite>) -> Option<u8> {
    let Some(StartSite::Laundry(program) | StartSite::HotelLobby(program)) = visit else {
        return None;
    };
    let sandbox_world::WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let hotel = region.first_hall_hotel(program)?;
    let outward = Vec2::new(-hotel.site.inward.x as f32, -hotel.site.inward.y as f32);
    (0u8..4).max_by(|&a, &b| {
        let da = (Quat::from_rotation_y(std::f32::consts::FRAC_PI_2 * f32::from(a))
            * CAMERA_OFFSET)
            .xz()
            .dot(outward);
        let db = (Quat::from_rotation_y(std::f32::consts::FRAC_PI_2 * f32::from(b))
            * CAMERA_OFFSET)
            .xz()
            .dot(outward);
        da.total_cmp(&db)
    })
}

pub(crate) fn build_ordinary_expedition(options: &Options) -> Result<Expedition, String> {
    let mut world = if let Some(kind) = options.starting_site()
        && !options.resume
    {
        kind.start_with_visit_region(VisitRegion::from_options(options))
            .ok_or_else(|| format!("No accessible {kind:?} was found for seed {}", options.seed))?
    } else if options.resume {
        load_world(&options.save)
            .map_err(|error| format!("Cannot resume {}: {error}", options.save.display()))?
    } else if options.region {
        VisitRegion::expedition(options).ok_or_else(|| {
            format!(
                "No expedition site is available for regional seed {}",
                options.seed
            )
        })?
    } else {
        Sandbox::new(options.seed)
    };
    if matches!(options.starting_site(), Some(StartSite::ProcInterior(_)))
        && world.atlas().is_some()
    {
        return Err("A scene preview cannot load a regional save.".into());
    }
    if !options.historical_capture() && options.market != Some(MarketMode::Observe) {
        // Seed a missing wallet once. An empty wallet is still an existing account.
        world.economy_mut().ensure_player_account(12_000);
    }
    if options.odyssey.is_some() && options.start_hour.is_none() && !options.resume {
        world.set_clock_minute_of_day(8 * 60 + 30);
    }
    if let Some(hour) = options.start_hour {
        let minute = (hour.rem_euclid(24.0) * 60.0).round() as u16 % 1_440;
        world.set_clock_minute_of_day(minute);
    }
    if let Some(day) = options.start_day_of_year {
        world.set_season_day(day);
    }
    if let Some(weather) = options.weather_override {
        world.set_weather_override(Some(weather));
    }
    town_population::settle(options, &mut world)?;
    let status = ordinary_status(options);
    let zoom = options.camera_zoom.unwrap_or_else(|| {
        if options.overview {
            WIDE_OVERVIEW_ZOOM
        } else if options.starting_site().is_some() || options.observe {
            0.72
        } else if world.atlas().is_some() {
            OVERVIEW_ZOOM
        } else {
            STANDARD_ZOOM
        }
    });
    let render_origin = world.player().chunk().origin();
    let camera_focus = if !options.resume && options.visit == Some(StartSite::TownShift) {
        town_visit::shift_subject(&world).map(|s| {
            // Orthographic cameras use the full point. The bench lives on
            // the same surveyed storey as the observer, often far above sea level.
            ground_rel(s.post.point, render_origin) + Vec3::Y * (explorer_position(&world).y + 1.)
        })
    } else {
        None
    };
    let visited = [world.player().chunk()].into();
    let initial_turn = preferred_visit_camera_turn(&world, options.visit);
    let initial_yaw = options.archviz_yaw.or_else(|| {
        if !options.resume && options.visit == Some(StartSite::WoodlandEdge) {
            visit_region::woodland::yaw(&world)
        } else {
            None
        }
    });
    Ok(Expedition {
        view_restore_epoch: u64::from(options.resume),
        desk_draft: None,
        sounds: Vec::new(),
        plant_motion: None,
        shelf_reach: None,
        getting_up: None,
        bread: default(),
        visit: default(),
        wall_transfer: None,
        ordinary_play: !options.historical_capture(),
        hotel_camera: false,
        archived_suite_camera: options.capture_fixed && options.observe_route.is_some(),
        survey_label: None,
        visited,
        render_origin,
        zoom,
        world,
        views: BTreeMap::new(),
        dirty: BTreeSet::new(),
        path: VecDeque::new(),
        save_path: options.save.clone(),
        capture_dir: options.capture.clone(),
        capture_image: None,
        status: status.into(),
        step_cooldown: 0.0,
        camera_scale: zoom,
        camera_focus,
        studio_camera_offset: None,
        room_camera_turn: initial_turn.unwrap_or(0),
        camera_turn_override: options.camera_turn.or(initial_turn),
        camera_orbit_deg: options.camera_orbit,
        camera_orbit_elapsed: 0.0,
        camera_mode: options.camera_mode,
        archviz_fov_deg: options.archviz_fov,
        archviz_eye_height_m: options.archviz_eye_height,
        archviz_walk_distance_m: options.archviz_walk_distance_m,
        archviz_yaw_deg: initial_yaw,
        archviz_pitch_deg: options.archviz_pitch,
        foreground_cutaways_enabled: !options.exterior
            && options.camera_mode != CameraMode::ArchVizPerspective,
        force_exterior: options.exterior,
        stair_motion: None,
        door_transfer: None,
        distance_walked: 0,
        evictions: 0,
        origin_shifts: 0,
        camera_snap: true,
        proc_interior: match options.starting_site() {
            Some(StartSite::ProcInterior(preset)) => {
                Some(assembly_view::proc_interior::ProcInteriorShowcaseConfig {
                    preset,
                    anchor: Point::new(0, 0),
                    base_y: 0.45,
                })
            }
            _ => None,
        },
        castle_focus: match options.starting_site() {
            Some(StartSite::PeakCastle) => Some(CastleVisitFocus::Bridge),
            Some(StartSite::PeakCastleArrival) => Some(CastleVisitFocus::Arrival),
            Some(StartSite::PeakCastleCourtyard) => Some(CastleVisitFocus::Courtyard),
            Some(StartSite::PeakCastleHall) => Some(CastleVisitFocus::GreatHall),
            Some(StartSite::PeakCastleSpa) => Some(CastleVisitFocus::Spa),
            Some(StartSite::PeakCastleSuite) => Some(CastleVisitFocus::Suite),
            _ => None,
        },
    })
}

fn development_workers(requested: &std::ffi::OsStr, available: usize) -> usize {
    // sl_pipeline budgets 16 workers on a 32-thread host. A larger request
    // should saturate at the host limit, never silently collapse to one.
    requested
        .to_str()
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, available.clamp(1, 32))
}

fn fixed_task_pools(compute: usize, background: usize) -> bevy::app::TaskPoolOptions {
    let mut pools = bevy::app::TaskPoolOptions::with_num_threads(compute + background + 1);
    pools.io.max_threads = 1;
    pools.async_compute.min_threads = background;
    pools.async_compute.max_threads = background;
    pools.compute.max_threads = compute;
    pools
}

fn development_task_pools(workers: usize) -> bevy::app::TaskPoolOptions {
    // On the measured eight-worker walks a second background worker
    // shortened the terrain backlog. Pay for it from the existing budget.
    let extra = usize::from(workers >= 8);
    fixed_task_pools(workers - extra, 1 + extra)
}

fn assign_pool_threads(
    policy: &bevy::app::TaskPoolThreadAssignmentPolicy,
    remaining: usize,
    total: usize,
) -> usize {
    let proportion = total as f32 * policy.percent.max(0.0);
    let mut desired = proportion as usize;
    if proportion - desired as f32 >= 0.5 {
        desired += 1;
    }
    desired
        .min(remaining)
        .clamp(policy.min_threads, policy.max_threads)
}

/// Pre-initialize Bevy's global `IoTaskPool`, `AsyncComputeTaskPool`, and `ComputeTaskPool`
/// with explicit thread stacks before `TaskPoolPlugin::build` runs.
///
/// Bevy 0.20's `TaskPoolOptions` does not pass `TaskPoolBuilder::stack_size`, leaving Windows
/// worker threads on the small OS default stack that overflows (`0xC00000FD`) when loading
/// deep glTF/KTX2 asset graphs (e.g. `--visit train-cutaway --pcg-v2 --non-grid-towns`).
/// Because `TaskPoolOptions::create_default_pools` calls `get_or_init`, pre-initializing here
/// preserves the thread-count policy.
pub(crate) fn init_task_pools_with_stack_size(options: &bevy::app::TaskPoolOptions) {
    use bevy::tasks::{
        AsyncComputeTaskPool, ComputeTaskPool, IoTaskPool, TaskPoolBuilder, available_parallelism,
    };

    let total = available_parallelism().clamp(options.min_total_threads, options.max_total_threads);
    let mut remaining = total;

    let io_threads = assign_pool_threads(&options.io, remaining, total);
    remaining = remaining.saturating_sub(io_threads);
    IoTaskPool::get_or_init(|| {
        TaskPoolBuilder::default()
            .num_threads(io_threads)
            .stack_size(IO_STACK_SIZE_BYTES)
            .thread_name("IO Task Pool".to_string())
            .build()
    });

    let async_threads = assign_pool_threads(&options.async_compute, remaining, total);
    remaining = remaining.saturating_sub(async_threads);
    AsyncComputeTaskPool::get_or_init(|| {
        TaskPoolBuilder::default()
            .num_threads(async_threads)
            .stack_size(TASK_POOL_STACK_SIZE_BYTES)
            .thread_name("Async Compute Task Pool".to_string())
            .build()
    });

    let compute_threads = assign_pool_threads(&options.compute, remaining, total);
    ComputeTaskPool::get_or_init(|| {
        TaskPoolBuilder::default()
            .num_threads(compute_threads)
            .stack_size(TASK_POOL_STACK_SIZE_BYTES)
            .thread_name("Compute Task Pool".to_string())
            .build()
    });
}

/// Project directory containing the active assets, shared by Bevy and
/// direct readers of asset metadata.
fn project_asset_root() -> PathBuf {
    std::env::var_os("BEVY_ASSET_ROOT")
        .map(PathBuf::from)
        .unwrap_or_default()
}

pub fn run_sandbox(options: Options) -> AppExit {
    let mut app = App::new();
    if let Some(path) = options.fittings_draft.as_deref()
        && let Err(error) = assembly_view::preview_fittings(&mut app, path, options.watch_fittings)
    {
        eprintln!("Cannot preview fittings {}: {error}", path.display());
        return AppExit::error();
    }
    let mut kit = match options.kit.as_str() {
        "coastal" | "survey" => Kit::builtin(&options.kit),
        path => Kit::load(path),
    }
    .unwrap_or_else(|error| {
        eprintln!("Cannot load kit {}: {error}", options.kit);
        std::process::exit(2);
    });
    kit.fixture_tier = options.fixture_tier;
    if let Err(error) = fs::create_dir_all(&options.capture) {
        eprintln!("Cannot create {}: {error}", options.capture.display());
        std::process::exit(2);
    }

    let asset_root = project_asset_root().join("assets");
    let asset_root = std::path::absolute(&asset_root).unwrap_or(asset_root);
    let requested_adapter = options
        .adapter
        .clone()
        .or_else(|| std::env::var("WGPU_ADAPTER_NAME").ok());
    let dx12_forward = adapter::should_prefer_dx12(requested_adapter.as_deref(), options.dx12);
    let wgpu_settings =
        adapter::configure_wgpu_settings(requested_adapter.as_deref(), options.dx12);
    let plugins = DefaultPlugins.set(AssetPlugin {
        file_path: asset_root.to_string_lossy().into_owned(),
        ..default()
    });
    // Only the development launcher supplies a worker budget.
    let task_pool_options = if let Some(requested) = std::env::var_os("SURVIVAL_LAB_WORKERS") {
        let workers = development_workers(&requested, bevy::tasks::available_parallelism());
        let pools = development_task_pools(workers);
        eprintln!(
            "Development workers: compute <= {}, async = {}, IO = 1",
            pools.compute.max_threads, pools.async_compute.max_threads
        );
        pools
    } else {
        bevy::app::TaskPoolOptions::default()
    };
    init_task_pools_with_stack_size(&task_pool_options);
    let plugins = plugins.set(bevy::app::TaskPoolPlugin { task_pool_options });
    let plugins = if options.capture_fixed {
        plugins
            .set(bevy::render::RenderPlugin {
                render_creation: bevy::render::settings::RenderCreation::Automatic(Box::new(
                    wgpu_settings,
                )),
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>()
    } else {
        plugins.set(bevy::render::RenderPlugin {
            render_creation: bevy::render::settings::RenderCreation::Automatic(Box::new(
                wgpu_settings,
            )),
            ..default()
        })
    };
    #[cfg(feature = "demos")]
    let runner_hz = if options.drive_capture() {
        demos::enabled::SURVEY_RUNNER_HZ
    } else {
        60.0
    };
    #[cfg(not(feature = "demos"))]
    let runner_hz = 60.0;

    if options.offscreen_capture() {
        app.add_plugins(
            plugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>(),
        )
        .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
            1.0 / runner_hz,
        )))
        .add_systems(PreStartup, setup_demo_target);
        if let Some(render_app) = app.get_sub_app_mut(bevy::render::RenderApp) {
            render_app.add_systems(
                bevy::render::Render,
                poll_offscreen_render_device.in_set(bevy::render::RenderSystems::Cleanup),
            );
        }
    } else {
        app.add_plugins(
            plugins.set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Survival Lab · Field Expedition".into(),
                    resolution: WindowResolution::new(CAPTURE_WIDTH, CAPTURE_HEIGHT)
                        .with_scale_factor_override(1.0),
                    present_mode: options.effective_present_mode(),
                    focused: true,
                    ..default()
                }),
                ..default()
            }),
        );
        if options.profile_route {
            app.insert_resource(bevy::winit::WinitSettings {
                focused_mode: bevy::winit::UpdateMode::Continuous,
                unfocused_mode: bevy::winit::UpdateMode::Continuous,
            });
        }
    }

    app.add_plugins(AdapterCheckPlugin {
        allow_fallback: options.allow_adapter_fallback,
        requested_adapter,
    });

    app.insert_resource(ClearColor(Color::srgb(0.035, 0.075, 0.075)))
        .insert_resource(options.quality)
        .insert_resource(assembly_view::quality::Dx12ForwardCompat(dx12_forward))
        .insert_resource(ActiveKit(kit))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.76, 0.86, 1.0),
            brightness: 120.0,
            ..default()
        });

    let use_async_loading = !options.offscreen_capture()
        && !options.profile_route
        && !options.historical_capture()
        && options.observe_route.is_none();

    #[cfg_attr(not(feature = "demos"), allow(unused_mut))]
    let mut action_clock = options
        .record
        .as_ref()
        .filter(|_| {
            options.observe || options.expedition_tour.is_some() || options.odyssey.is_some()
        })
        .map(|_| options.capture.join("observe-audio-clock.json"));
    #[cfg(feature = "demos")]
    if action_clock.is_none() {
        action_clock = options
            .motel_demo
            .then(|| options.capture.join("motel-audio-clock.json"))
            .or_else(|| {
                options
                    .shop_flat
                    .map(|_| options.capture.join("shop-flat-audio-clock.json"))
            })
            .or_else(|| {
                options
                    .hotel_demo
                    .then(|| options.capture.join("hotel-audio-clock.json"))
            })
            .or_else(|| {
                options
                    .hall_hotel
                    .map(|_| options.capture.join("hall-hotel-audio-clock.json"))
            });
    }

    app.insert_resource(CommonsenseTracePath(options.dump_commonsense_trace.clone()));
    #[cfg_attr(not(feature = "demos"), allow(unused_assignments))]
    let mut open_inventory = false;
    if let Some(odyssey_secs) = options.odyssey {
        let (expedition, tour_state, horizon_nav) =
            expedition_tour::build_odyssey_tour(&options, odyssey_secs).unwrap_or_else(|e| {
                eprintln!("Cannot start --odyssey: {e}");
                std::process::exit(2);
            });
        app.insert_resource(expedition)
            .insert_resource(tour_state)
            .insert_resource(horizon_nav);
    } else if let Some(tour_secs) = options.expedition_tour {
        let (expedition, tour_state, horizon_nav) =
            expedition_tour::build_expedition_tour(&options, tour_secs).unwrap_or_else(|e| {
                eprintln!("Cannot start --expedition-tour: {e}");
                std::process::exit(2);
            });
        app.insert_resource(expedition)
            .insert_resource(tour_state)
            .insert_resource(horizon_nav);
    } else if use_async_loading {
        // Loading in a task changes scheduling only. Capture and play must resolve the same site.
        let opts_clone = options.clone();
        open_inventory = options.starting_site().is_some() || options.observe;
        app.insert_resource(PendingWorldBuild::spawn(move || {
            build_ordinary_expedition(&opts_clone)
        }))
        .add_plugins(LoadingPlugin);
        if options.observe {
            site_observation::install(
                &mut app,
                options.walkthrough,
                options.profile_route,
                options.routine_act,
                options.lifetime_track,
            );
        }
    } else {
        #[cfg(feature = "demos")]
        if options.historical_capture() {
            if let Some(exit) = setup_demo_world(&mut app, &options) {
                return exit;
            }
        } else {
            let expedition = build_ordinary_expedition(&options).unwrap_or_else(|e| {
                eprintln!("{e}");
                std::process::exit(2);
            });
            open_inventory = expedition.world.active_building_plan().is_some()
                && (options.starting_site().is_some() || options.observe);
            if options.observe {
                if let Some(path) = &options.observe_route
                    && let Err(error) =
                        site_observation::install_route(&mut app, path, &expedition.world)
                {
                    eprintln!("Cannot observe route from {}: {error}", path.display());
                    return AppExit::error();
                }
                site_observation::install(
                    &mut app,
                    options.walkthrough,
                    options.profile_route,
                    options.routine_act,
                    options.lifetime_track,
                );
            }
            app.insert_resource(expedition);
        }

        #[cfg(not(feature = "demos"))]
        {
            let expedition = build_ordinary_expedition(&options).unwrap_or_else(|e| {
                eprintln!("{e}");
                std::process::exit(2);
            });
            open_inventory = expedition.world.active_building_plan().is_some()
                && (options.starting_site().is_some() || options.observe);
            if options.observe {
                if let Some(path) = &options.observe_route
                    && let Err(error) =
                        site_observation::install_route(&mut app, path, &expedition.world)
                {
                    eprintln!("Cannot observe route from {}: {error}", path.display());
                    return AppExit::error();
                }
                site_observation::install(
                    &mut app,
                    options.walkthrough,
                    options.profile_route,
                    options.routine_act,
                    options.lifetime_track,
                );
            }
            app.insert_resource(expedition);
        }
    }

    if !options.extension_dirs.is_empty() {
        let refs: Vec<&Path> = options
            .extension_dirs
            .iter()
            .map(PathBuf::as_path)
            .collect();
        match worldgen::regional::VariantRegistry::load_with_extension_dirs(&refs) {
            Ok(reg) => {
                eprintln!(
                    "[worldgen] loaded {} extension packs ({} tiers, {} themes, {} modules)",
                    reg.packs().len(),
                    reg.tiers().len(),
                    reg.themes().len(),
                    reg.modules().len(),
                );
                worldgen::regional::install_active_variant_registry(reg);
            }
            Err(err) => {
                eprintln!("Invalid --extension-dir pack: {err}");
                return AppExit::error();
            }
        }
    }
    // Start native movie staging only after world/extension setup succeeds so early startup
    // errors never spawn FFmpeg or leave behind orphan `.partial.mp4` files.
    let movie = options
        .record
        .as_ref()
        .map(|path| {
            native_movie::MovieCapture::start_with_capture_dir(
                path,
                Some(&options.capture),
                CAPTURE_WIDTH,
                CAPTURE_HEIGHT,
                options.capture_fixed,
                options.record_rate.unwrap_or_default(),
            )
        })
        .transpose()
        .unwrap_or_else(|error| {
            eprintln!("Cannot start in-game recording: {error}");
            std::process::exit(2);
        });
    let movie_output = if let Some((capture, output)) = movie {
        app.insert_resource(capture);
        if options.capture_fixed {
            app.add_plugins(native_movie::CaptureTracePlugin)
                .add_systems(
                    First,
                    native_movie::fixed::advance.before(bevy::time::TimeSystems),
                );
        }
        app.add_systems(Last, native_movie::capture_frame);
        Some(output)
    } else {
        None
    };

    configure_sim_sets(&mut app);
    // Wave 18 D-L11: Pre-size Bevy GPU clustered-lighting index list (`65,536 -> 262,144`) so
    // long cross-world regional drives with 64+ streetlamps + vehicle headlights never trigger
    // mid-frame GPU clustering buffer resizes or transient lighting corruption.
    app.add_systems(Startup, raise_gpu_cluster_index_capacity);
    app.insert_resource(region_map_ui::RegionMapLaunch {
        open_on_start: options.region_map,
        zoom_tier: options.map_zoom,
    });
    app.insert_resource(character_cast::CivicGroupCircleLaunch(
        options.starting_site() == Some(StartSite::CivicGroupCircle),
    ));
    app.insert_resource(character_cast::SeatedDiningShowcaseLaunch(
        options.starting_site() == Some(StartSite::SeatedDining),
    ));
    app.insert_resource(trajectory_hud::TrajectoryHudLaunch {
        open_on_start: options.trajectory_hud,
        initial_spotlight: options.trajectory_spotlight,
    });
    app.insert_resource(alpine_hud::AlpineHudLaunch {
        open_on_start: options.pilgrimage_hud,
        initial_stage: options.pilgrimage_stage,
    });
    app.insert_resource(life_sim_hud::LifeSimHudLaunch {
        open_on_start: options.life_hud,
        initial_tab: options.life_hud_tab,
        initial_resident_idx: options.life_hud_resident_idx,
        follow_on_start: options.follow_resident,
    });
    app.insert_resource(gameplay_panel::GameplayPanelLaunch {
        open_on_start: options.gameplay_panel,
        initial_section: options.gameplay_panel_section,
        seed_showcase_state: options.gameplay_panel && !options.resume,
        open_diplomacy_subpage: options.gameplay_panel_diplomacy,
    });
    app.insert_resource(city_block_indirect::PortShockLaunch {
        active_on_start: options.port_shock,
    });
    app.insert_resource(cinema_scope::CinemaScopeLaunch {
        enabled: options.cinema_scope,
        rail_duration_s: options.cinema_rail_secs,
        cinema_35mm: options.cinema_35mm,
        film_spec: options.film_spec.clone(),
    });
    app.insert_resource(SlmEndpointConfig {
        url: options
            .slm_url
            .clone()
            .or_else(|| std::env::var("SURVIVAL_LAB_SLM_URL").ok())
            .or_else(|| std::env::var("LLAMA_SERVER_URL").ok()),
    });
    app.add_plugins(ClientPlugins {
        open_inventory,
        hide_hud: options.hide_hud,
        enable_sound_bank: !options.offscreen_capture(),
    });
    if options.plan_mode {
        app.insert_resource(hud::EditorialViewHudHook {
            plan_mode_active: true,
            ..default()
        });
    }
    if options.visit == Some(StartSite::TownShift) && !options.resume {
        app.init_resource::<town_visit::ShiftWatch>();
    }
    if !options.resume
        && let Some(StartSite::TownHome(plan, _) | StartSite::GridHome(plan, _)) = options.visit
    {
        app.insert_resource(plan);
    }
    if let Some(target) = options.crowd {
        app.insert_resource(assembly_view::crowd::CrowdTargetCount(target));
    }
    if let Some(clip_index) = options.hero_v2_clip {
        app.insert_resource(hero_v2_showcase::HeroV2ShowcaseConfig { clip_index });
    }
    #[cfg(feature = "demos")]
    app.add_plugins(DemosPlugin);

    app.add_systems(Startup, setup.run_if(resource_exists::<Expedition>));

    let exit = app.run();
    if let Some(output) = movie_output
        && let Err(error) = output.finish(exit.is_success(), action_clock.as_deref())
    {
        eprintln!("Cannot finish in-game recording: {error}");
        return AppExit::error();
    }
    exit
}

#[cfg(feature = "demos")]
fn setup_demo_world(app: &mut App, options: &Options) -> Option<AppExit> {
    use housing_demo::{HousingDemo, HousingScene};
    use road_tour::{RoadTour, TourKind};
    use rural_demo::{RuralDemo, RuralScene};

    let mut cellar = None;
    let mut civic = None;
    let mut fringe = None;
    let mut compact = None;
    let mut court = None;
    let mut motel = None;
    let mut hotel = None;
    let mut hall_hotel = None;
    let mut shop_flat = None;
    let mut industry = None;
    let mut estate = None;
    let mut tract = None;
    let mut dense_block = None;
    let mut housing_district = None;
    let (world, tour, rural, housing) = if let Some(scene) = options.civic_scene {
        let visit = match scene {
            CivicScene::Library => civic_demo::CivicDemo::build(options.seed),
            CivicScene::EveningMeeting => civic_demo::CivicDemo::build_evening(options.seed),
        };
        let (world, demo) = visit.unwrap_or_else(|| {
            eprintln!(
                "No civic library walkthrough is available for seed {}",
                options.seed
            );
            std::process::exit(2);
        });
        civic = Some(demo);
        (world, None, None, None)
    } else if options.compact_demo {
        let (world, demo) = compact_demo::CompactDemo::build(options.seed).unwrap_or_else(|| {
            eprintln!(
                "No connected compact-house walkthrough is available for seed {}",
                options.seed
            );
            std::process::exit(2);
        });
        compact = Some(demo);
        (world, None, None, None)
    } else if options.fringe_demo {
        let (world, demo) = fringe_demo::FringeDemo::build(options.seed).unwrap_or_else(|| {
            eprintln!(
                "No roadside housing walkthrough is available for seed {}",
                options.seed
            );
            std::process::exit(2);
        });
        fringe = Some(demo);
        (world, None, None, None)
    } else if options.housing_district_demo {
        let (world, demo) = housing_district_demo::DistrictWalk::build(options.seed)
            .unwrap_or_else(|error| {
                eprintln!("Housing district walk: {error}");
                std::process::exit(2);
            });
        housing_district = Some(demo);
        (world, None, None, None)
    } else if options.attached_homes_demo
        || options.attached_jog_demo
        || options.compact_row_demo.is_some()
    {
        let (world, demo) = dense_block_demo::DenseBlockDemo::build_attached(
            options.seed,
            options
                .compact_row_demo
                .unwrap_or(options.attached_jog_demo),
            options.compact_row_demo.is_some(),
            options.row_at,
        )
        .unwrap_or_else(|| {
            eprintln!("No connected attached-home route for seed {}", options.seed);
            std::process::exit(2);
        });
        dense_block = Some(demo);
        (world, None, None, None)
    } else if options.housing_mix_demo {
        let (world, demo) = dense_block_demo::DenseBlockDemo::build_mix(options.seed)
            .unwrap_or_else(|| {
                eprintln!(
                    "No connected duplex and apartment route is available for seed {}",
                    options.seed
                );
                std::process::exit(2);
            });
        dense_block = Some(demo);
        (world, None, None, None)
    } else if options.dense_block_demo {
        let (world, demo) =
            dense_block_demo::DenseBlockDemo::build(options.seed).unwrap_or_else(|| {
                eprintln!(
                    "No fitted dense-block route is available for seed {}",
                    options.seed
                );
                std::process::exit(2);
            });
        dense_block = Some(demo);
        (world, None, None, None)
    } else if let Some(kind) = options.tract_demo {
        let (world, demo) = tract_demo::TractDemo::build(options.seed, kind, options.tract_at)
            .unwrap_or_else(|| {
                eprintln!(
                    "No connected tract route is available for seed {}",
                    options.seed
                );
                std::process::exit(2);
            });
        tract = Some(demo);
        (world, None, None, None)
    } else if options.estate_demo {
        let (world, demo) = estate_demo::EstateDemo::build(options.seed).unwrap_or_else(|| {
            eprintln!(
                "No employment estate route is available for seed {}",
                options.seed
            );
            std::process::exit(2);
        });
        estate = Some(demo);
        (world, None, None, None)
    } else if let Some(kind) = options.industry_scene {
        let (world, demo) =
            industry_demo::IndustryDemo::build(options.seed, kind).unwrap_or_else(|| {
                eprintln!(
                    "No {kind:?} industrial route is available for seed {}",
                    options.seed
                );
                std::process::exit(2);
            });
        industry = Some(demo);
        (world, None, None, None)
    } else if let Some(kind) = options.shop_flat {
        let visit = if options.resume {
            shop_flat_demo::ShopTour::resume(kind, &options.save)
        } else {
            shop_flat_demo::ShopTour::build(options.seed, kind, options.shop_at)
        };
        let Some((world, tour)) = visit else {
            eprintln!(
                "No reachable {kind:?} shop-flat visit at {:?}",
                options.shop_at
            );
            return Some(AppExit::error());
        };
        shop_flat = Some(tour);
        (world, None, None, None)
    } else if let Some(program) = options.hall_hotel {
        let visit = if options.resume {
            hall_hotel_demo::HallTour::from_checkpoint(program, &options.save)
        } else {
            hall_hotel_demo::HallTour::build(options.seed, program, options.hall_at)
        };
        let Some((world, tour)) = visit else {
            eprintln!("No reachable {program:?} hotel at {:?}", options.hall_at);
            return Some(AppExit::error());
        };
        hall_hotel = Some(tour);
        (world, None, None, None)
    } else if options.hotel_demo {
        let visit = if options.resume {
            hotel_demo::HotelDemo::from_checkpoint(&options.save)
        } else {
            hotel_demo::HotelDemo::build(options.seed, options.hotel_at).ok_or_else(|| {
                format!(
                    "No visitable hotel for seed {} at {:?}",
                    options.seed, options.hotel_at
                )
            })
        };
        let (world, demo) = match visit {
            Ok(v) => v,
            Err(message) => {
                eprintln!("{message}");
                return Some(AppExit::error());
            }
        };
        hotel = Some(demo);
        (world, None, None, None)
    } else if options.motel_demo {
        let Some((world, demo)) = motel_demo::MotelDemo::build(options.seed, options.motel_at)
        else {
            eprintln!("No playable two-front motel on seed {}", options.seed);
            return Some(AppExit::error());
        };
        motel = Some(demo);
        (world, None, None, None)
    } else if let Some(kind) = options.court_scene {
        let (world, demo) = court_demo::CourtDemo::build(options.seed, kind).unwrap_or_else(|| {
            eprintln!(
                "No {kind:?} court walk is available for seed {}",
                options.seed
            );
            std::process::exit(2);
        });
        court = Some(demo);
        (world, None, None, None)
    } else if options.cellar_demo {
        let (world, demo) = cellar_demo::CellarDemo::build(options.seed).unwrap_or_else(|| {
            eprintln!("No cellar route is available for seed {}", options.seed);
            std::process::exit(2);
        });
        cellar = Some(demo);
        (world, None, None, None)
    } else if let Some(scene) = options.housing_scene {
        let (world, demo) = HousingDemo::build(options.seed, scene).unwrap_or_else(|| {
            eprintln!("No {scene:?} route is available for seed {}", options.seed);
            std::process::exit(2);
        });
        (world, None, None, Some(demo))
    } else if let Some(scene) = options.rural_scene {
        let (world, demo) = RuralDemo::build(options.seed, scene).unwrap_or_else(|| {
            eprintln!("No {scene:?} route is available for seed {}", options.seed);
            std::process::exit(2);
        });
        (world, None, Some(demo), None)
    } else if let Some(TourKind::Approach(site)) = options.tour {
        let (world, tour) = RoadTour::build_approach(
            options.seed,
            site,
            options.resume.then_some(options.save.as_path()),
        )
        .unwrap_or_else(|error| {
            eprintln!("Cannot start the approach tour: {error}");
            std::process::exit(2);
        });
        (world, Some(tour), None, None)
    } else if let Some(kind) = options.tour {
        let survey = match kind {
            TourKind::Town => Sandbox::new_road_survey(options.seed),
            TourKind::Metro => Sandbox::new_metro_survey(options.seed),
            TourKind::Downtown => Sandbox::new_downtown_survey(options.seed),
            TourKind::Journey | TourKind::Approach(_) => None,
        };
        let (world, tour) = if kind == TourKind::Journey {
            let (world, journey) =
                Sandbox::new_regional_journey(options.seed).unwrap_or_else(|| {
                    eprintln!(
                        "No continuous regional journey is available for seed {}",
                        options.seed
                    );
                    std::process::exit(2);
                });
            let tour = RoadTour::journey(&world, journey, options.journey_rate.unwrap_or(1.0));
            (world, tour)
        } else {
            let (world, route) = survey.unwrap_or_else(|| {
                eprintln!(
                    "No road survey route is available for seed {}",
                    options.seed
                );
                std::process::exit(2);
            });
            let tour = RoadTour::new(&world, route, kind);
            (world, tour)
        };
        (world, Some(tour), None, None)
    } else if options.workshop_demo {
        let world =
            Sandbox::new_region_at(options.seed, loft_demo::workshop_start).unwrap_or_else(|| {
                eprintln!(
                    "No seam-spanning workshop route is available for seed {}",
                    options.seed
                );
                std::process::exit(2);
            });
        (world, None, None, None)
    } else if options.stairs_demo {
        let world = Sandbox::new_region(options.seed).unwrap_or_else(|| {
            eprintln!(
                "No expedition site is available for regional seed {}",
                options.seed
            );
            std::process::exit(2);
        });
        (world, None, None, None)
    } else {
        (Sandbox::new(options.seed), None, None, None)
    };

    let survey_label = match (options.rural_scene, options.housing_scene) {
        (Some(RuralScene::Farm), _) => Some("County farmstead"),
        (Some(RuralScene::Shore), _) => Some("Eastern lake shore"),
        (_, Some(HousingScene::Studio(_))) => Some("Studio apartments"),
        (_, Some(HousingScene::Apartment)) => Some("Apartment and shared stair"),
        (_, Some(HousingScene::Shop)) => Some("Shop and upstairs dwelling"),
        (_, Some(HousingScene::ShopAccess(worldgen::regional::ShopAccessKind::FrontLobby))) => {
            Some("Shop with a front stair entrance")
        }
        (_, Some(HousingScene::ShopAccess(worldgen::regional::ShopAccessKind::SidePassage))) => {
            Some("Shop with a side stair entrance")
        }
        (_, Some(HousingScene::RetailStack)) => Some("Retail and apartments"),
        (_, Some(HousingScene::Setback)) => Some("Apartment roof setbacks"),
        (_, Some(HousingScene::Tower)) => Some("Downtown tower"),
        (_, Some(HousingScene::Infill)) => Some("Suburban infill apartments"),
        (_, Some(HousingScene::WalkupHall)) => Some("Walk-up common hall"),
        (_, Some(HousingScene::WalkupVestibule)) => Some("Walk-up paired vestibules"),
        _ if options.cellar_demo => Some("Cellar and street survey"),
        _ if options.fringe_demo => Some("Houses at the edge of town"),
        _ if options.compact_demo => Some("Three homes on a country road"),
        _ if options.estate_demo => Some("Roadside employment estate"),
        _ if options.tract_demo == Some(tract_demo::VisitKind::NeighborPair) => {
            Some("Two neighboring homes")
        }
        _ if options.tract_demo == Some(tract_demo::VisitKind::UrbanLoop) => {
            Some("Two occupied blocks on a street loop")
        }
        _ if options.tract_demo.is_some() => Some("Homes and service on a small street"),
        _ if options.dense_block_demo => Some("Two apartment entrances on a dense block"),
        _ if options.attached_homes_demo
            || options.attached_jog_demo
            || options.compact_row_demo.is_some() =>
        {
            Some("Two homes on the terrace")
        }
        _ if options.housing_mix_demo => Some("A duplex and its apartment-building neighbor"),
        _ if options.housing_district_demo => Some("Between two duplexes"),
        _ if options.civic_scene == Some(CivicScene::Library) => Some("Public branch library"),
        _ if options.civic_scene == Some(CivicScene::EveningMeeting) => {
            Some("Library meeting wing")
        }
        _ if options.shop_flat.is_some() => Some("Shop and flat"),
        _ if options.hall_hotel.is_some() => Some("Hall hotel"),
        _ if options.hotel_demo => Some("City hotel"),
        _ if options.motel_demo => Some("Roadside motel"),
        _ if options.court_scene == Some(CourtKind::Garden) => Some("Public garden"),
        _ if options.court_scene == Some(CourtKind::Market) => Some("Market court"),
        _ if options.industry_scene == Some(IndustryKind::Warehouse) => Some("Warehouse"),
        _ if options.industry_scene == Some(IndustryKind::Fabrication) => Some("Fabrication hall"),
        (_, Some(HousingScene::Detached(family))) => Some(match family {
            DetachedHouseFamily::CenterHall => "Center-hall house",
            DetachedHouseFamily::SideHallWing => "Side-hall house with a wing",
            DetachedHouseFamily::RearStair => "Rear-stair house",
        }),
        _ => options.workshop_demo.then_some("Workshop and mezzanine"),
    };

    let studio_camera = housing
        .as_ref()
        .and_then(HousingDemo::initial_studio_camera)
        .or_else(|| motel.as_ref().map(motel_demo::MotelDemo::initial_camera))
        .or_else(|| hotel.as_ref().map(hotel_demo::HotelDemo::initial_camera))
        .or_else(|| {
            shop_flat
                .as_ref()
                .map(shop_flat_demo::ShopTour::initial_camera)
        })
        .or_else(|| {
            hall_hotel
                .as_ref()
                .map(hall_hotel_demo::HallTour::initial_camera)
        });
    if options.market == Some(MarketMode::Observe) {
        market_demo::install(app);
    }
    if world.generation_version() >= worldgen::regional::LODGING_FURNITURE_REGION_GENERATOR_VERSION
        && (options.motel_demo || options.hotel_demo || options.hall_hotel.is_some())
    {
        gameplay::install_room_view(app);
    }

    let status = if options.drive_capture() {
        "Preparing the regional road survey."
    } else if options.civic_scene.is_some() {
        "Walk from the street to the library entrance."
    } else if options.fringe_demo {
        "Follow the roadside drive to the house."
    } else if matches!(options.housing_scene, Some(HousingScene::Studio(_))) {
        "From the sidewalk to the shared stair."
    } else if options.compact_demo {
        "Follow the lane to the first house."
    } else if options.estate_demo {
        "Follow the driveway from the public junction into the working yard."
    } else if options.tract_demo.is_some() {
        "Follow the public road onto the new small street."
    } else if options.dense_block_demo {
        "Follow the public path across the apartment block."
    } else if options.attached_homes_demo
        || options.attached_jog_demo
        || options.compact_row_demo.is_some()
    {
        "Visit neighboring homes along the terrace."
    } else if options.housing_mix_demo {
        "Walk from the duplex to the apartments on this street."
    } else if options.housing_district_demo {
        "Walk through the district to the second duplex."
    } else {
        ordinary_status(options)
    };

    let render_origin = world.player().chunk().origin();
    let visited = [world.player().chunk()].into();
    let expedition = Expedition {
        view_restore_epoch: u64::from(options.resume),
        desk_draft: None,
        sounds: Vec::new(),
        plant_motion: None,
        shelf_reach: None,
        getting_up: None,
        bread: default(),
        visit: default(),
        wall_transfer: None,
        ordinary_play: false,
        hotel_camera: options.hotel_demo || options.hall_hotel.is_some(),
        archived_suite_camera: options.capture_fixed && options.observe_route.is_some(),
        survey_label,
        visited,
        render_origin,
        zoom: if let Some((_, _, zoom)) = studio_camera {
            zoom
        } else if options.overview {
            WIDE_OVERVIEW_ZOOM
        } else if world.atlas().is_some() {
            OVERVIEW_ZOOM
        } else {
            STANDARD_ZOOM
        },
        world,
        views: BTreeMap::new(),
        dirty: BTreeSet::new(),
        path: VecDeque::new(),
        save_path: options.save.clone(),
        capture_dir: options.capture.clone(),
        capture_image: None,
        status: status.into(),
        step_cooldown: 0.0,
        camera_scale: if let Some((_, _, zoom)) = studio_camera {
            zoom
        } else if options.overview {
            WIDE_OVERVIEW_ZOOM
        } else {
            STANDARD_ZOOM
        },
        camera_focus: studio_camera.map(|(_, focus, _)| focus),
        studio_camera_offset: studio_camera
            .map(|(offset, _, _)| offset)
            .or_else(|| tour.as_ref().and_then(RoadTour::approach_camera)),
        room_camera_turn: 0,
        camera_turn_override: None,
        camera_orbit_deg: 0.0,
        camera_orbit_elapsed: 0.0,
        camera_mode: options.camera_mode,
        archviz_fov_deg: options.archviz_fov,
        archviz_eye_height_m: options.archviz_eye_height,
        archviz_walk_distance_m: options.archviz_walk_distance_m,
        archviz_yaw_deg: options.archviz_yaw,
        archviz_pitch_deg: options.archviz_pitch,
        foreground_cutaways_enabled: options.camera_mode != CameraMode::ArchVizPerspective,
        force_exterior: false,
        stair_motion: None,
        door_transfer: None,
        distance_walked: 0,
        evictions: 0,
        origin_shifts: 0,
        camera_snap: true,
        proc_interior: None,
        castle_focus: None,
    };

    let visuals = LaunchVisuals {
        demo_active: options.demo,
        demo_finished: false,
        studio_sunlight: hotel
            .as_ref()
            .map(|h| h.sunlight())
            .or_else(|| hall_hotel.as_ref().map(|h| h.sunlight()))
            .or_else(|| shop_flat.as_ref().map(|s| s.sunlight())),
        is_tour: tour.is_some(),
        is_industry: industry.is_some(),
        tour_rotation: tour.as_ref().map(|t| t.rotation()),
        industry_vehicle_facing: industry.as_ref().and_then(|i| i.vehicle_facing()),
    };
    if tour.is_some() || industry.is_some() {
        app.init_resource::<ActiveTourOrIndustry>();
    }
    app.insert_resource(expedition).insert_resource(visuals);

    if options.demo {
        app.insert_resource(Demo {
            stage: DemoStage::Junction,
            delay: 2.5,
            done: false,
            exit_wait: 0.0,
            started: SystemTime::now(),
            views: Vec::new(),
            chunk_work_us: Vec::new(),
        });
    }
    if let Some(tour) = tour {
        app.insert_resource(tour);
    }
    if options.stairs_demo || options.workshop_demo {
        app.insert_resource(loft_demo::LoftDemo::new(options.workshop_demo));
    }
    if let Some(rural) = rural {
        app.insert_resource(rural);
    }
    if let Some(housing) = housing {
        app.insert_resource(housing);
    }
    if let Some(cellar) = cellar {
        app.insert_resource(cellar);
    }
    if let Some(tour) = shop_flat {
        app.insert_resource(tour);
    }
    if let Some(tour) = hall_hotel {
        app.insert_resource(tour);
    }
    if let Some(hotel) = hotel {
        app.insert_resource(hotel);
    }
    if let Some(motel) = motel {
        app.insert_resource(motel);
    }
    if let Some(court) = court {
        app.insert_resource(court);
    }
    if let Some(civic) = civic {
        app.insert_resource(civic);
    }
    if let Some(fringe) = fringe {
        app.insert_resource(fringe);
    }
    if let Some(compact) = compact {
        app.insert_resource(compact);
    }
    if let Some(industry) = industry {
        app.insert_resource(industry);
    }
    if let Some(estate) = estate {
        app.insert_resource(estate);
    }
    if let Some(tract) = tract {
        app.insert_resource(tract);
    }
    if let Some(dense_block) = dense_block {
        app.insert_resource(dense_block);
    }
    if let Some(district) = housing_district {
        app.insert_resource(district);
    }
    None
}

fn setup_demo_target(
    mut images: ResMut<Assets<Image>>,
    mut expedition: ResMut<Expedition>,
    movie: Option<ResMut<native_movie::MovieCapture>>,
) {
    let target = images.add(Image::new_target_texture(
        CAPTURE_WIDTH,
        CAPTURE_HEIGHT,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    if let Some(mut movie) = movie {
        movie.attach(target.clone(), &mut images);
    }
    expedition.capture_image = Some(target);
}

fn poll_offscreen_render_device(device: Res<bevy::render::renderer::RenderDevice>) {
    let _ = device.poll(bevy::render::render_resource::PollType::Poll);
}

pub fn world_fxaa() -> Fxaa {
    Fxaa {
        edge_threshold: Sensitivity::Medium,
        edge_threshold_min: Sensitivity::Medium,
        ..default()
    }
}

fn parse_present_mode(value: &str) -> Result<PresentMode, String> {
    match value.to_ascii_lowercase().as_str() {
        "fifo" => Ok(PresentMode::Fifo),
        "mailbox" => Ok(PresentMode::Mailbox),
        "immediate" => Ok(PresentMode::Immediate),
        _ => Err(format!(
            "Invalid present mode '{value}' (expected fifo, mailbox, or immediate)"
        )),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut scattering_mediums: ResMut<Assets<bevy::light::atmosphere::ScatteringMedium>>,
    asset_server: Res<AssetServer>,
    kit: Res<ActiveKit>,
    expedition: Res<Expedition>,
    visuals: Option<Res<LaunchVisuals>>,
    quality: Option<Res<QualityTier>>,
    dx12_compat: Option<Res<assembly_view::quality::Dx12ForwardCompat>>,
    editorial_hook: Option<Res<hud::EditorialViewHudHook>>,
    civic_circle: Option<Res<character_cast::CivicGroupCircleLaunch>>,
) {
    let quality = quality.as_deref().copied().unwrap_or_default();
    let dx12_forward = dx12_compat.is_some_and(|c| c.0);
    let visuals = visuals.as_deref().copied().unwrap_or_default();
    let studio_camera = expedition.studio_camera_offset.is_some();
    let plan_active = !expedition.is_archviz()
        && editorial_hook
            .as_deref()
            .is_some_and(|h| h.plan_mode_active);
    let civic_circle_active = civic_circle.as_deref().is_some_and(|c| c.0);
    let render_offset = ground(expedition.render_origin);
    let player = vehicle_rider_position(&expedition.world, expedition.render_origin)
        .unwrap_or_else(|| explorer_position(&expedition.world) - render_offset);
    commands.insert_resource(ViewAssets::new(&kit.0, &mut materials, &asset_server));
    let (init_pose, init_projection) = if expedition.is_archviz() {
        let pose = if civic_circle_active {
            civic_group_circle_archviz_pose(&expedition)
                .unwrap_or_else(|| archviz_camera_pose(&expedition, player))
        } else {
            archviz_camera_pose(&expedition, player)
        };
        let proj = Projection::Perspective(PerspectiveProjection {
            fov: expedition.archviz_fov_deg.clamp(20.0, 90.0).to_radians(),
            near: 0.10,
            far: 16_000.0,
            ..default()
        });
        (pose, proj)
    } else if plan_active {
        let plan_pose = compute_active_plan_camera_pose(
            &expedition,
            camera_subject(&expedition, player),
            16.0 / 10.0,
        );
        let proj = Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: VIEW_HEIGHT,
            },
            scale: plan_pose.ortho_scale,
            near: plan_pose.near,
            far: plan_pose.far,
            ..OrthographicProjection::default_3d()
        });
        (plan_pose.transform, proj)
    } else {
        let pose = camera_pose(
            camera_subject(&expedition, player),
            expedition.world.player_level(),
            expedition.view_offset(),
        );
        let geo_ortho = matches!(
            expedition.world.worldgen(),
            sandbox_world::WorldSource::Region(r) if r.features().geology_v3
        );
        let init_scale = if studio_camera || expedition.zoom > 3.0 {
            expedition.zoom
        } else {
            STANDARD_ZOOM
        };
        let init_dist = (pose.translation - camera_subject(&expedition, player)).length();
        let (near, far) = ortho_near_far(geo_ortho, init_dist, init_scale);
        let proj = Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: VIEW_HEIGHT,
            },
            scale: init_scale,
            near,
            far,
            ..OrthographicProjection::default_3d()
        });
        (pose, proj)
    };
    let sun_shadows = match &init_projection {
        Projection::Orthographic(ortho) => orthographic_shadow_cascades(
            ortho.scale,
            &init_pose,
            camera_subject(&expedition, player),
        ),
        _ => perspective_shadow_cascade_config(),
    };
    let camera = commands
        .spawn((
            Camera3d::default(),
            bevy::camera::ShadowLodOrigin,
            IsDefaultUiCamera,
            expedition
                .capture_image
                .as_ref()
                .map_or_else(RenderTarget::default, |image| {
                    RenderTarget::Image(image.clone().into())
                }),
            init_projection,
            init_pose,
        ))
        .id();
    assembly_view::quality::configure_camera(
        &mut commands,
        camera,
        quality,
        &mut scattering_mediums,
        studio_camera,
        dx12_forward,
    );
    let sun = commands
        .spawn((
            subway::StreetSun,
            assembly_view::interior_light::light_layers(),
            DirectionalLight::default(),
            sun_shadows,
            Transform::from_translation(
                visuals
                    .studio_sunlight
                    .unwrap_or(Vec3::new(-24.0, 40.0, 19.0)),
            )
            .looking_at(Vec3::ZERO, Vec3::Y),
        ))
        .id();
    assembly_view::quality::configure_sun(&mut commands, sun, quality, studio_camera);

    #[cfg(feature = "demos")]
    if visuals.is_tour {
        demos::enabled::spawn_tour_vehicle(&mut commands, &asset_server, player);
        return;
    }

    if expedition.world.atlas().is_some() {
        assembly_view::spawn_occlusion_cue(&mut commands, &mut meshes, &mut materials);
    }
    let explorer = commands
        .spawn((
            ExplorerView,
            assembly_view::OcclusionViewer,
            Transform::from_translation(player),
            Visibility::Inherited,
        ))
        .id();
    explorer_figure::spawn(
        &mut commands,
        &mut meshes,
        &mut materials,
        explorer,
        visuals.is_industry,
        expedition.world.generation_version()
            >= worldgen::regional::HOUSEPLANT_REGION_GENERATOR_VERSION,
        (expedition.world.atlas().is_some()
            && expedition.world.generation_version()
                >= worldgen::regional::SKINNED_EXPLORER_REGION_GENERATOR_VERSION)
            .then_some(&*asset_server),
    );
    #[cfg(feature = "demos")]
    if visuals.is_industry {
        let vehicle = demos::enabled::spawn_industry_vehicle(&mut commands, &asset_server);
        commands
            .entity(vehicle)
            .remove::<ExplorerView>()
            .insert((ChildOf(explorer), IndustryActor::Vehicle));
    }
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::from_size(Vec3::splat(0.25)))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.79, 0.35),
            emissive: LinearRgba::new(1.0, 0.58, 0.13, 1.0),
            unlit: true,
            ..default()
        })),
        Transform::from_translation(
            ground_rel(target(&expedition.world), expedition.render_origin) + Vec3::Y * 1.2,
        )
        .with_rotation(Quat::from_euler(EulerRot::XYZ, 0.35, 0.4, 0.6)),
        ObjectiveBeacon,
    ));

    // Diegetic 3D Horizon Beacon for pinned distant landmarks (textured diamond crown +
    // vertical fade-out luminous shaft so G6 textured-material discipline stays 100% green).
    let (beacon_crown_tex, beacon_shaft_tex) = if let Some(images) = images.as_deref_mut() {
        use bevy::asset::RenderAssetUsages;
        use bevy::render::render_resource::{Extent3d, TextureDimension};

        let mut crown_rgba = Vec::with_capacity(16 * 16 * 4);
        for y in 0..16_usize {
            let fy = (y as f32 + 0.5) / 8.0 - 1.0;
            for x in 0..16_usize {
                let fx = (x as f32 + 0.5) / 8.0 - 1.0;
                let glow = (1.0 - (fx.abs() + fy.abs()) * 0.45).clamp(0.42, 1.0);
                crown_rgba.extend_from_slice(&[
                    255,
                    (226.0 * glow).round() as u8,
                    (124.0 * glow).round() as u8,
                    (238.0 * glow).round() as u8,
                ]);
            }
        }
        let crown_handle = images.add(Image::new(
            Extent3d {
                width: 16,
                height: 16,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            crown_rgba,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        ));

        let mut shaft_rgba = Vec::with_capacity(4 * 64 * 4);
        for y in 0..64_usize {
            let v = y as f32 / 63.0;
            let fade = (1.0 - v).powf(1.6).clamp(0.0, 1.0);
            let a = (fade * 170.0).round() as u8;
            for _ in 0..4_usize {
                shaft_rgba.extend_from_slice(&[118, 226, 255, a]);
            }
        }
        let shaft_handle = images.add(Image::new(
            Extent3d {
                width: 4,
                height: 64,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            shaft_rgba,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        ));
        (Some(crown_handle), Some(shaft_handle))
    } else {
        (None, None)
    };
    let beacon_gold = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.88, 0.44, 0.94),
        base_color_texture: beacon_crown_tex.clone(),
        emissive: LinearRgba::new(2.2, 1.45, 0.35, 1.0),
        emissive_texture: beacon_crown_tex,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let beacon_shaft = materials.add(StandardMaterial {
        base_color: Color::srgba(0.46, 0.90, 1.0, 0.45),
        base_color_texture: beacon_shaft_tex.clone(),
        emissive: LinearRgba::new(0.45, 1.25, 1.65, 1.0),
        emissive_texture: beacon_shaft_tex,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    commands
        .spawn((
            PinnedHorizonBeacon3d,
            Transform::IDENTITY,
            Visibility::Hidden,
        ))
        .with_children(|b| {
            b.spawn((
                Mesh3d(meshes.add(Cuboid::from_size(Vec3::splat(1.0)))),
                MeshMaterial3d(beacon_gold),
                Transform::from_xyz(0.0, 1.4, 0.0).with_rotation(Quat::from_euler(
                    EulerRot::XYZ,
                    0.785,
                    0.785,
                    0.0,
                )),
                bevy::light::NotShadowCaster,
            ));
            b.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.14, 14.0))),
                MeshMaterial3d(beacon_shaft),
                Transform::from_xyz(0.0, -5.6, 0.0),
                bevy::light::NotShadowCaster,
            ));
        });
}

pub fn target(world: &Sandbox) -> Point {
    if world.supplies() > 0 {
        world.relay()
    } else {
        world.supply()
    }
}

/// Duration (seconds) that buffered interact, stair, or transfer presses remain valid.
pub const INPUT_BUFFER_WINDOW_SECS: f64 = 0.12;

/// World and inventory actions eligible for 0.12 s input buffering across brief step or
/// animation locks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BufferedAction {
    Interact,
    StairUp,
    StairDown,
    BagTake,
    BagStore,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BufferedInputEntry {
    pub action: BufferedAction,
    pub pressed_at_secs: f64,
}

/// Timestamped 0.12 s input buffer so interact (`E`), stair traversal (`PgUp`/`PgDn`), and
/// transfer/door presses right before a step or pickup finishes execute crisply instead of dropping.
#[derive(Resource, Clone, Debug)]
pub struct InputBuffer {
    window_secs: f64,
    entries: Vec<BufferedInputEntry>,
}

impl Default for InputBuffer {
    fn default() -> Self {
        Self::new(INPUT_BUFFER_WINDOW_SECS)
    }
}

impl InputBuffer {
    pub fn new(window_secs: f64) -> Self {
        Self {
            window_secs: if window_secs.is_finite() {
                window_secs.max(0.0)
            } else {
                INPUT_BUFFER_WINDOW_SECS
            },
            entries: Vec::with_capacity(8),
        }
    }

    pub const fn window_secs(&self) -> f64 {
        self.window_secs
    }

    /// Record or refresh `action` at `now_secs`.
    pub fn push(&mut self, action: BufferedAction, now_secs: f64) {
        self.prune(now_secs);
        if let Some(existing) = self.entries.iter_mut().find(|e| e.action == action) {
            existing.pressed_at_secs = now_secs;
        } else {
            self.entries.push(BufferedInputEntry {
                action,
                pressed_at_secs: now_secs,
            });
        }
    }

    /// Drop entries older than `window_secs` (or from a future timestamp after a clock reset).
    pub fn prune(&mut self, now_secs: f64) {
        let window = self.window_secs;
        self.entries.retain(|e| {
            let age = now_secs - e.pressed_at_secs;
            (0.0..=window).contains(&age)
        });
    }

    /// Consume `action` if present and unexpired at `now_secs`.
    pub fn consume(&mut self, action: BufferedAction, now_secs: f64) -> bool {
        self.prune(now_secs);
        if let Some(idx) = self.entries.iter().position(|e| e.action == action) {
            self.entries.remove(idx);
            true
        } else {
            false
        }
    }

    /// Peek whether `action` is currently buffered and unexpired at `now_secs`.
    pub fn has_pending(&self, action: BufferedAction, now_secs: f64) -> bool {
        let window = self.window_secs;
        self.entries.iter().any(|e| {
            if e.action != action {
                return false;
            }
            let age = now_secs - e.pressed_at_secs;
            (0.0..=window).contains(&age)
        })
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Active conveyance/transit control mode when the explorer is riding a vehicle or lift.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransitControlMode {
    Flight,
    AirportLinkOrCoach,
    Bus,
    Train,
    SurfaceRail,
    Ferry,
    HotelEscalator,
    SubwayLift,
    HospitalLift,
}

/// Unified client input & locomotion control FSM replacing duplicated modal/vehicle/lock guard
/// piles across `input()`, `move_explorer()`, and `gameplay::controls()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClientControlState {
    DemoPlayback,
    DeskEditor,
    RegionMapModal,
    ShopDialogue,
    DoorTransfer,
    StairTraversal,
    ActionLock,
    InTransit(TransitControlMode),
    DrivingVehicle,
    StretcherDrive,
    FreeRoam,
}

impl ClientControlState {
    /// Evaluate the authoritative client control state from current world and modal state.
    pub fn evaluate(expedition: &Expedition, demo_active: bool, region_map_open: bool) -> Self {
        if demo_active {
            return Self::DemoPlayback;
        }
        if expedition.desk_draft.is_some() {
            return Self::DeskEditor;
        }
        if region_map_open {
            return Self::RegionMapModal;
        }
        if expedition.visit.open() {
            return Self::ShopDialogue;
        }
        if expedition.door_transfer.is_some() {
            return Self::DoorTransfer;
        }
        if expedition.world.flying() {
            return Self::InTransit(TransitControlMode::Flight);
        }
        if expedition.world.riding_airport_link().is_some()
            || expedition.world.riding_airport_coach().is_some()
        {
            return Self::InTransit(TransitControlMode::AirportLinkOrCoach);
        }
        if expedition.world.riding_bus().is_some() {
            return Self::InTransit(TransitControlMode::Bus);
        }
        if expedition.world.riding_train().is_some() {
            return Self::InTransit(TransitControlMode::Train);
        }
        if expedition.world.active_surface_rail().is_some() {
            return Self::InTransit(TransitControlMode::SurfaceRail);
        }
        if expedition.world.active_ferry().is_some() {
            return Self::InTransit(TransitControlMode::Ferry);
        }
        if expedition.world.riding_hotel_escalator() {
            return Self::InTransit(TransitControlMode::HotelEscalator);
        }
        if expedition.world.subway_lift_rider().is_some() {
            return Self::InTransit(TransitControlMode::SubwayLift);
        }
        if expedition.world.hospital_lift_rider().is_some() {
            return Self::InTransit(TransitControlMode::HospitalLift);
        }
        if expedition.world.driving_vehicle().is_some() {
            return Self::DrivingVehicle;
        }
        if expedition.stair_motion.is_some() {
            return Self::StairTraversal;
        }
        if expedition.bread.beat.is_some()
            || expedition.wall_transfer.is_some()
            || expedition
                .shelf_reach
                .as_ref()
                .is_some_and(|r| r.pickup(&expedition.world).is_some())
        {
            return Self::ActionLock;
        }
        if expedition.world.held_stretcher().is_some() {
            return Self::StretcherDrive;
        }
        Self::FreeRoam
    }

    pub const fn allows_manual_movement(self) -> bool {
        matches!(
            self,
            Self::FreeRoam | Self::ActionLock | Self::StairTraversal | Self::DrivingVehicle
        )
    }

    pub const fn allows_path_movement(self) -> bool {
        matches!(
            self,
            Self::DemoPlayback | Self::FreeRoam | Self::ActionLock | Self::StairTraversal
        )
    }

    pub const fn allows_inventory_toggle(self) -> bool {
        matches!(
            self,
            Self::FreeRoam
                | Self::DrivingVehicle
                | Self::StretcherDrive
                | Self::StairTraversal
                | Self::ActionLock
        )
    }

    pub const fn allows_inventory_transfer(self) -> bool {
        matches!(
            self,
            Self::FreeRoam | Self::StretcherDrive | Self::StairTraversal
        )
    }

    pub const fn allows_world_interact(self) -> bool {
        matches!(self, Self::FreeRoam | Self::StretcherDrive)
    }

    pub const fn should_buffer_world_action(self) -> bool {
        matches!(
            self,
            Self::DoorTransfer | Self::StairTraversal | Self::ActionLock
        )
    }
}

/// Smooth exponential directional acceleration/deceleration and remainder-preserving tile cadence.
#[derive(Resource, Clone, Copy, Debug)]
pub struct ExplorerLocomotion {
    passage: Option<foot_travel::Passage>,
    pub velocity: Vec2,
    pub distance_accum: f32,
    pub total_distance: f32,
    pub diagonal_prefer_x: bool,
    pub accel_sharpness: f32,
    pub decel_sharpness: f32,
    pub moving: bool,
    /// True when the player is holding `Shift` to sprint on foot.
    pub sprint_active: bool,
    /// Smoothly blended `[0.0, 1.0]` walk/jog -> sprint gait factor consumed by `explorer_figure`.
    pub sprint_blend: f32,
    /// Smoothly blended steering wheel / handlebar angle (radians) while driving a vehicle.
    pub vehicle_steer_rad: f32,
}

impl Default for ExplorerLocomotion {
    fn default() -> Self {
        Self {
            passage: None,
            velocity: Vec2::ZERO,
            distance_accum: 0.0,
            total_distance: 0.0,
            diagonal_prefer_x: true,
            accel_sharpness: 18.0,
            decel_sharpness: 22.0,
            moving: false,
            sprint_active: false,
            sprint_blend: 0.0,
            vehicle_steer_rad: 0.0,
        }
    }
}

impl ExplorerLocomotion {
    pub fn reset(&mut self) {
        self.passage = None;
        self.velocity = Vec2::ZERO;
        self.distance_accum = 0.0;
        self.moving = false;
        self.sprint_active = false;
        self.sprint_blend = 0.0;
        self.vehicle_steer_rad = 0.0;
    }

    /// Advance exponential directional acceleration/deceleration and trapezoidal tile-step
    /// distance accumulator by `dt` seconds. Returns incremental tile distance accumulated.
    pub fn advance(&mut self, intent: IVec2, dt: f32, step_seconds: f32) -> f32 {
        if !dt.is_finite() || dt <= 0.0 || !step_seconds.is_finite() || step_seconds <= 0.0 {
            return 0.0;
        }
        let dt = dt.min(0.25);
        let target = if intent == IVec2::ZERO {
            Vec2::ZERO
        } else {
            Vec2::new(intent.x as f32, intent.y as f32).normalize()
        };
        let prev_speed = self.velocity.length();
        let sharpness = if target != Vec2::ZERO {
            self.accel_sharpness
        } else {
            self.decel_sharpness
        };
        let alpha = exp_smooth_factor(sharpness, dt);
        self.velocity = self.velocity.lerp(target, alpha);
        if target == Vec2::ZERO && self.velocity.length_squared() < 1e-4 {
            self.velocity = Vec2::ZERO;
        }
        let next_speed = self.velocity.length();
        let delta_tiles = if target != Vec2::ZERO {
            0.5 * (prev_speed + next_speed) * (dt / step_seconds)
        } else {
            0.0
        };
        if target != Vec2::ZERO {
            self.total_distance += delta_tiles;
            self.distance_accum = (self.distance_accum + delta_tiles).min(3.0);
        } else {
            self.distance_accum = 0.0;
        }
        self.moving = target != Vec2::ZERO;
        delta_tiles
    }

    /// A diagonal alternates two cardinal moves over √2 metres. A
    /// blocked corner slides along one axis and pays the full metre.
    pub const fn step_cost(diagonal_substep: bool) -> f32 {
        if diagonal_substep {
            std::f32::consts::FRAC_1_SQRT_2
        } else {
            1.
        }
    }

    /// Consume one tile step of `step_cost`, preserving the exact fractional remainder.
    pub fn consume_step(&mut self, step_cost: f32) -> bool {
        if step_cost.is_finite() && step_cost > 0.0 && self.distance_accum >= step_cost {
            self.distance_accum -= step_cost;
            true
        } else {
            false
        }
    }
}

/// Convert simultaneous WASD holds into a signed cardinal/diagonal intent vector (`-Y = North`).
pub fn wasd_intent(w: bool, s: bool, a: bool, d: bool) -> IVec2 {
    IVec2::new(i32::from(d) - i32::from(a), i32::from(s) - i32::from(w))
}

/// Resolve a cardinal or diagonal WASD intent into a legal 4-connected cardinal tile step while
/// preserving corner sliding around obstacles and balanced diagonal alternation on open floors.
///
/// Returns `Some(((dx, dy), is_diagonal_substep, next_prefer_x))`.
pub fn resolve_diagonal_step(
    player: Point,
    intent: IVec2,
    prefer_x: bool,
    can_step: impl Fn(Point, Point) -> bool,
) -> Option<((i32, i32), bool, bool)> {
    if intent == IVec2::ZERO {
        return None;
    }
    if intent.x == 0 {
        return Some(((0, intent.y.signum()), false, prefer_x));
    }
    if intent.y == 0 {
        return Some(((intent.x.signum(), 0), false, prefer_x));
    }
    let sx = intent.x.signum();
    let sy = intent.y.signum();
    let nx = offset(player, sx, 0);
    let ny = offset(player, 0, sy);
    let diag = offset(player, sx, sy);
    let x_open = can_step(player, nx);
    let y_open = can_step(player, ny);
    match (x_open, y_open) {
        (true, false) => Some(((sx, 0), false, false)),
        (false, true) => Some(((0, sy), false, true)),
        (false, false) => None,
        (true, true) => {
            let x_leads_diag = can_step(nx, diag);
            let y_leads_diag = can_step(ny, diag);
            let choose_x = match (x_leads_diag, y_leads_diag) {
                (true, false) => true,
                (false, true) => false,
                _ => prefer_x,
            };
            if choose_x {
                Some(((sx, 0), true, false))
            } else {
                Some(((0, sy), true, true))
            }
        }
    }
}

/// Tuned per-tile driving cadence in seconds for personal vehicles (`Car` normal cruise
/// `~17.2 m/s`, `Shift` highway boost `~23.8 m/s`; `Rv` `~13.9 / 18.5 m/s`; `Bicycle`
/// `~7.4 / 10.2 m/s`).
pub fn drive_step_seconds(
    kind: Option<sandbox_world::nav::VehicleKind>,
    speed_tiles: u8,
    boost: bool,
) -> f32 {
    use sandbox_world::nav::VehicleKind;
    match kind {
        Some(VehicleKind::Car) => {
            if boost {
                0.042
            } else {
                0.058
            }
        }
        Some(VehicleKind::Rv) => {
            if boost {
                0.054
            } else {
                0.072
            }
        }
        Some(VehicleKind::Bicycle) => {
            if boost {
                0.098
            } else {
                0.135
            }
        }
        Some(VehicleKind::Ferry) | None => {
            let base = (VEHICLE_STEP_SECONDS * 1.45 / f32::from(speed_tiles.max(1)))
                .clamp(0.032, VEHICLE_STEP_SECONDS);
            if boost {
                (base * 0.72).max(0.032)
            } else {
                base
            }
        }
    }
}

fn resolve_archviz_arm_with_lateral_slide(
    subject: Vec3,
    desired_eye: Vec3,
    render_origin: Point,
    is_tile_open: impl Fn(Point) -> bool,
    can_step_cells: impl Fn(Point, Point) -> bool,
) -> Vec3 {
    let straight = resolve_archviz_arm_clearance(
        subject,
        desired_eye,
        ARCHVIZ_CAMERA_CLEARANCE_RADIUS,
        ARCHVIZ_CAMERA_MIN_ARM,
        render_origin,
        &is_tile_open,
        &can_step_cells,
    );
    let arm = desired_eye - subject;
    let desired_dist = arm.length();
    let straight_dist = (straight - subject).length();
    if desired_dist <= ARCHVIZ_CAMERA_MIN_ARM + 0.25 || straight_dist >= desired_dist * 0.88 {
        return straight;
    }
    let mut best = straight;
    let mut best_dist = straight_dist;
    for yaw_deg in [-6.0_f32, 6.0, -12.0, 12.0] {
        let rotated_eye = subject + Quat::from_rotation_y(yaw_deg.to_radians()) * arm;
        let cleared = resolve_archviz_arm_clearance(
            subject,
            rotated_eye,
            ARCHVIZ_CAMERA_CLEARANCE_RADIUS,
            ARCHVIZ_CAMERA_MIN_ARM,
            render_origin,
            &is_tile_open,
            &can_step_cells,
        );
        let dist = (cleared - subject).length();
        if dist > best_dist + 0.12 {
            best = cleared;
            best_dist = dist;
            if best_dist >= desired_dist * 0.96 {
                break;
            }
        }
    }
    best
}

/// Sweeps a horizontal clearance sphere along the ArchViz camera arm from the player's eye
/// toward `desired_eye`, avoiding walls, partitions, planters, street fixtures, and public
/// street trees with a `±12°` lateral yaw slide before pulling the lens forward.
pub(crate) fn archviz_camera_occlusion_clear(
    expedition: &Expedition,
    cam_anchor: Vec3,
    desired_eye: Vec3,
) -> Vec3 {
    let eye_h = expedition.archviz_eye_height_m.clamp(0.6, 3.2);
    let subject = Vec3::new(cam_anchor.x, cam_anchor.y + eye_h, cam_anchor.z);
    let level = expedition.world.player_level();
    if let Some(storeys) = expedition.world.active_interior()
        && let Some(floor) = storeys.floor(level)
    {
        use worldgen::storeys::{FloorCellKind, FloorEdgeKind, StoreyPosition};
        return resolve_archviz_arm_with_lateral_slide(
            subject,
            desired_eye,
            expedition.render_origin,
            |pt| match floor.cell(pt) {
                Some(FloorCellKind::Room(_) | FloorCellKind::Opening) => true,
                Some(FloorCellKind::Door) => {
                    pt == expedition.world.player()
                        || expedition
                            .world
                            .door_open_at(StoreyPosition { point: pt, level })
                }
                _ => false,
            },
            |a, b| match floor.edge_between(a, b).map(|e| e.kind) {
                Some(FloorEdgeKind::Wall | FloorEdgeKind::Window) => false,
                Some(FloorEdgeKind::Door { anchor }) => {
                    expedition.world.door_open_at(StoreyPosition {
                        point: anchor,
                        level,
                    })
                }
                None => true,
            },
        );
    }
    if !expedition.force_exterior
        && let Some(ng) = expedition.world.active_non_grid_building()
    {
        return assembly_view::non_grid::camera::clear(expedition, &ng, desired_eye);
    }
    // Zero-heap 64-slot direct-mapped tile memo cuts up to ~7,200 repeated sphere-probe tile
    // evaluations across the 5 lateral-slide rays down to <= 20 unique world lookups per frame.
    let tile_cache = std::cell::RefCell::new([None::<(Point, bool)>; 64]);
    let player_pt = expedition.world.player();
    let pinned_legacy = expedition.world.pinned_legacy_building();
    let is_outdoor_open = |pt: Point| -> bool {
        if pt == player_pt {
            return true;
        }
        let slot = ((pt.x.wrapping_mul(73_856_093) ^ pt.y.wrapping_mul(19_349_663)) as usize) & 63;
        let cached = tile_cache.borrow()[slot];
        if let Some((cached_pt, open)) = cached
            && cached_pt == pt
        {
            return open;
        }
        let tile = expedition.world.tile(pt);
        let open = if tile.feature == Some(Feature::Wall)
            || tile.terrain == worldgen::Terrain::Rock
            || (tile.feature == Some(Feature::Door) && !expedition.world.door_open(pt))
            || expedition.world.effective_building_id_at(pt).is_some()
            || expedition
                .world
                .is_raised_plaza_obstacle([pt.x as f32, pt.y as f32])
            || expedition.world.outdoor_fixture_blocks(pt)
        {
            false
        } else if let sandbox_world::WorldSource::Region(region) = expedition.world.worldgen() {
            let blocked_bridge_pylon = region.features().megaprojects
                && region
                    .megaprojects_in_chunk(pt.chunk())
                    .into_iter()
                    .any(|plan| {
                        plan.kind == worldgen::regional::MegaKind::CableStayedCrossing
                            && assembly_view::megaprojects::cable_stayed_crossing_point_hits_solid(
                                plan,
                                f64::from(pt.x),
                                desired_eye.y,
                                f64::from(pt.y),
                                0.45,
                            )
                    });
            !(region.street_reserved_by_megaproject(f64::from(pt.x), f64::from(pt.y))
                || blocked_bridge_pylon
                || region.point_blocked_by_non_grid_building(pt, pinned_legacy)
                || region.public_tree_at(pt).is_some())
        } else {
            true
        };
        tile_cache.borrow_mut()[slot] = Some((pt, open));
        open
    };
    resolve_archviz_arm_with_lateral_slide(
        subject,
        desired_eye,
        expedition.render_origin,
        is_outdoor_open,
        |a, b| is_outdoor_open(a) && is_outdoor_open(b),
    )
}

#[derive(SystemParam)]
pub struct CameraFeelParams<'w> {
    locomotion: Option<Res<'w, ExplorerLocomotion>>,
    room_aim: Option<ResMut<'w, room_camera::RoomAim>>,
    accessibility: Option<Res<'w, crate::hud::AccessibilitySettings>>,
    hud_vis: Option<Res<'w, HudVisibility>>,
    horizon_nav: Option<ResMut<'w, HorizonNavState>>,
    trauma: Option<ResMut<'w, CameraTrauma>>,
    iso_feel: Option<ResMut<'w, IsoCameraFeelState>>,
    active_vehicle: Option<ResMut<'w, assembly_view::parking::ActiveVehicleSmoothPose>>,
    editorial_hook: Option<Res<'w, hud::EditorialViewHudHook>>,
    civic_circle: Option<Res<'w, character_cast::CivicGroupCircleLaunch>>,
}

#[derive(SystemParam)]
pub struct InputContext<'w, 's> {
    locomotion: Option<ResMut<'w, ExplorerLocomotion>>,
    hud: Option<Res<'w, HudVisibility>>,
    pads: Query<'w, 's, (Entity, &'static Gamepad)>,
    shelves: Query<
        'w,
        's,
        (
            &'static assembly_view::inhabited::DisplayedLoaf,
            &'static Visibility,
        ),
    >,
    inventory: Option<Res<'w, gameplay::InventoryPanel>>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    text: MessageReader<'w, 's, bevy::input::keyboard::KeyboardInput>,
    buttons: Res<'w, ButtonInput<MouseButton>>,
    wheel: MessageReader<'w, 's, MouseWheel>,
    window: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    camera: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera3d>>,
}

fn switch_view(expedition: &mut Expedition) {
    shop_menu::cancel(expedition);
    expedition.camera_mode = match expedition.camera_mode {
        CameraMode::Orthographic => CameraMode::ArchVizPerspective,
        CameraMode::ArchVizPerspective => CameraMode::Orthographic,
    };
    expedition.foreground_cutaways_enabled = !expedition.force_exterior && !expedition.is_archviz();
    expedition.camera_snap = true;
    // Leaving the perspective view releases the transient performance.
    // The committed meal and the chosen person stay intact.
    if !expedition.is_archviz() {
        expedition.bread.beat = None;
    }
    expedition.status = if expedition.is_archviz() {
        "Mode: ARCHVIZ (DEV/SHOWCASE) perspective active ([Q] orbit, [F7] HUD, [F8] follow, [V] return to ISO PZ)."
                .into()
    } else {
        "Mode: ISO (Project Zomboid) default tactical camera active ([V] switch to ArchViz Dev/Showcase).".into()
    };
}

fn record_buffered_world_actions(
    keys: &ButtonInput<KeyCode>,
    buffer: Option<&mut InputBuffer>,
    now_secs: f64,
) {
    let Some(buffer) = buffer else {
        return;
    };
    if keys.just_pressed(KeyCode::KeyE) {
        buffer.push(BufferedAction::Interact, now_secs);
    }
    if keys.just_pressed(KeyCode::PageUp) {
        buffer.push(BufferedAction::StairUp, now_secs);
    }
    if keys.just_pressed(KeyCode::PageDown) {
        buffer.push(BufferedAction::StairDown, now_secs);
    }
}

/// Returns `true` only when the player is actively throwing clay on a pottery wheel
/// so `KeyCode::KeyX` cancels pottery ONLY during forming and cycles time scale everywhere else.
pub(crate) fn is_actively_forming_pottery(world: &Sandbox) -> bool {
    world
        .pottery_station_in_reach()
        .and_then(|at| world.pottery_machine(at))
        .is_some_and(|m| {
            m.stage == sandbox_world::pottery::PotteryStage::Forming
                && m.operator == Some(sandbox_world::pottery::PotteryOperator::Player)
        })
}

/// Returns `true` only when the orthographic occlusion silhouette is permitted: player is
/// outdoors in ISO mode (never inside an open building cutaway, aboard a cutaway vehicle,
/// or in ArchViz perspective).
pub(crate) fn should_allow_occlusion_cue(expedition: &Expedition) -> bool {
    if expedition.is_archviz() {
        return false;
    }
    if expedition.world.vehicle_cutaway_target().is_some() {
        return false;
    }
    if expedition.force_exterior && expedition.world.is_indoors() {
        return false;
    }
    if streaming::active_building(&expedition.world).is_some() || expedition.world.is_indoors() {
        return false;
    }
    true
}

fn mesh_blocks_orthographic_ray(
    mesh: &Mesh,
    world_from_mesh: &bevy::math::Affine3A,
    ray: Ray3d,
    distance: f32,
) -> bool {
    let Ok(bevy::mesh::Indices::U32(indices)) = mesh.try_indices() else {
        return false;
    };
    let Some(positions) = mesh
        .try_attribute(Mesh::ATTRIBUTE_POSITION)
        .ok()
        .and_then(|v| v.as_float3())
    else {
        return false;
    };
    bevy::picking::mesh_picking::ray_cast::ray_mesh_intersection(
        ray,
        world_from_mesh,
        positions,
        None,
        Some(indices),
        None,
        bevy::picking::mesh_picking::ray_cast::Backfaces::Cull,
    )
    .is_some_and(|hit| hit.distance < distance - 0.025)
}

/// Gate `OcclusionCue` visibility right after `assembly_view::update_occlusion_cue` so the blocky
/// 2D silhouette NEVER appears over an unoccluded player inside an open cutaway room (`#167`
/// `rec1_walk_t08s.png`) or standing visibly beside a low exterior wall (`rec1_walk_t34s.png`).
/// It stays visible ONLY when both the player's torso and head (`y = 1.42 m`) are genuinely
/// occluded behind a solid non-cutaway exterior wall/roof.
#[allow(clippy::type_complexity)]
pub(crate) fn gate_occlusion_cue(
    expedition: Res<Expedition>,
    viewer: Query<
        &Transform,
        (
            With<OcclusionViewer>,
            Without<OcclusionCue>,
            Without<Camera3d>,
        ),
    >,
    camera: Query<
        &Transform,
        (
            With<Camera3d>,
            Without<OcclusionCue>,
            Without<OcclusionViewer>,
        ),
    >,
    chunks: Query<
        &Transform,
        (
            Without<OcclusionCue>,
            Without<OcclusionViewer>,
            Without<Camera3d>,
        ),
    >,
    exteriors: Query<
        (
            &Visibility,
            Option<&InheritedVisibility>,
            Option<&Cutaway>,
            &ChildOf,
            &bevy::camera::primitives::Aabb,
            &Mesh3d,
        ),
        (With<RegionalOccluder>, Without<OcclusionCue>),
    >,
    meshes: Res<Assets<Mesh>>,
    mut cue: Query<&mut Visibility, With<OcclusionCue>>,
) {
    let Ok(mut cue_vis) = cue.single_mut() else {
        return;
    };
    if *cue_vis == Visibility::Hidden {
        return;
    }
    if !should_allow_occlusion_cue(&expedition) {
        cue_vis.set_if_neq(Visibility::Hidden);
        return;
    }
    let (Ok(viewer), Ok(camera)) = (viewer.single(), camera.single()) else {
        return;
    };
    let viewer_pos = vehicle_rider_position(&expedition.world, expedition.render_origin)
        .unwrap_or(viewer.translation);
    let subject = viewer_pos + Vec3::Y * 1.42;
    let back = camera.back();
    let distance = (camera.translation - subject).dot(*back);
    if distance <= 2.0 {
        cue_vis.set_if_neq(Visibility::Hidden);
        return;
    }
    let ray = Ray3d::new(subject + distance * *back, -back);
    let head_occluded = exteriors
        .iter()
        .any(|(vis, inherited, cutaway, root, bounds, mesh)| {
            if *vis == Visibility::Hidden || inherited.is_some_and(|iv| !iv.get()) {
                return false;
            }
            if cutaway.is_some_and(|c| c.inside) {
                return false;
            }
            let Ok(chunk) = chunks.get(root.parent()) else {
                return false;
            };
            let world_from_mesh = chunk.compute_affine();
            bevy::picking::mesh_picking::ray_cast::ray_aabb_intersection_3d(
                ray,
                &(*bounds).into(),
                &world_from_mesh,
            )
            .is_some_and(|entry| entry < distance)
                && meshes.get(&mesh.0).is_some_and(|m| {
                    mesh_blocks_orthographic_ray(m, &world_from_mesh, ray, distance)
                })
        });
    if !head_occluded {
        cue_vis.set_if_neq(Visibility::Hidden);
    }
}

pub(crate) fn trigger_door_reach(
    expedition: &Expedition,
    nav: Option<&mut HorizonNavState>,
    door_pt: Point,
) {
    if let Some(nav) = nav {
        let base_y = explorer_position(&expedition.world).y;
        nav.door_reach = Some(explorer_figure::DoorReachMotion::new(
            ground(door_pt) + Vec3::Y * (base_y + 1.02),
        ));
    }
}

pub(crate) fn try_board_personal_vehicle(
    expedition: &mut Expedition,
    nav: Option<&mut HorizonNavState>,
) -> bool {
    if expedition.stair_motion.is_some()
        || expedition.door_transfer.is_some()
        || expedition.world.player_level() != 0
    {
        return false;
    }
    match expedition.world.board_nearest_vehicle(2) {
        sandbox_world::VehicleBoardAction::Boarded { kind, .. } => {
            expedition.path.clear();
            expedition.camera_focus = None;
            if let Some(nav) = nav
                && let Some(goal) = nav.long_route.as_ref().map(|r| r.goal)
            {
                nav.long_route = expedition.world.plan_long_horizon_to(goal, false);
            }
            expedition.status = format!(
                "Seated in {}. WASD to drive (Shift boost), Right-Click or [M]/[T] to route, E to park.",
                kind.label()
            );
            sound(expedition, footfall_audio::Cue::Open);
            true
        }
        sandbox_world::VehicleBoardAction::AlreadyInVehicle => true,
        sandbox_world::VehicleBoardAction::NoVehicleNearby
        | sandbox_world::VehicleBoardAction::NotDriving
        | sandbox_world::VehicleBoardAction::BlockedExit
        | sandbox_world::VehicleBoardAction::Unavailable
        | sandbox_world::VehicleBoardAction::Alighted { .. } => false,
    }
}

pub(crate) fn alight_personal_vehicle(
    expedition: &mut Expedition,
    nav: Option<&mut HorizonNavState>,
    camera_trauma: Option<&mut CameraTrauma>,
) -> bool {
    match expedition.world.alight_current_vehicle() {
        sandbox_world::VehicleBoardAction::Alighted { kind, .. } => {
            expedition.path.clear();
            if let Some(nav) = nav {
                nav.long_route = None;
            }
            expedition.camera_focus = None;
            expedition.status = format!("Parked the {} and stepped onto the curb.", kind.label());
            sound(expedition, footfall_audio::Cue::Close);
            if let Some(trauma) = camera_trauma {
                trauma.add_interaction_recoil(Vec3::new(0.0, -0.014, 0.0), 0.12);
            }
            true
        }
        sandbox_world::VehicleBoardAction::BlockedExit => {
            expedition.status =
                "No clear curb space to exit here. Pull forward onto an open street to park."
                    .into();
            if let Some(trauma) = camera_trauma {
                trauma.add_interaction_recoil(Vec3::new(0.02, 0.0, 0.0), 0.16);
            }
            true
        }
        _ => false,
    }
}

fn start_fixture(
    expedition: &mut Expedition,
    fixture: sandbox_world::PlayerUsableFixture,
    camera_trauma: Option<&mut CameraTrauma>,
) -> sandbox_world::PlayerFixtureActionOutcome {
    let outcome = expedition.world.start_player_fixture_action(fixture);
    expedition.status.clone_from(&outcome.summary);
    if outcome.accepted {
        expedition.path.clear();
        if let Some(cue) = home_activity::PlayerAction::live(&expedition.world).cue(true) {
            sound(expedition, cue);
        }
        if let Some(trauma) = camera_trauma {
            trauma.add_interaction_recoil(Vec3::new(0.0, -0.012, 0.0), 0.12);
        }
    }
    outcome
}

fn trajectory_venue_gizmo_color(tag: u8) -> Color {
    let [r, g, b] = map_observations::trajectory_venue_rgb(tag);
    Color::srgb(
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
    )
}

/// Zero-allocation 3D `Gizmos` trajectory ribbon (`<= 64` segments, `< 0.02 ms`) rendered when
/// inspecting a live NPC via `[F7]` or `[F8]`, tracing their live 24h `TrajectoryRing24h` path
/// across home, workplace, shop, diner, restroom, and entertainment venues.
fn draw_inspected_npc_trajectory_gizmos(
    expedition: Res<Expedition>,
    life_hud: Option<Res<life_sim_hud::LifeSimHudState>>,
    follow: Option<Res<life_sim_hud::ResidentFollowCamState>>,
    map: Option<Res<region_map_ui::RegionMapState>>,
    hud_vis: Option<Res<HudVisibility>>,
    gizmos: Option<Gizmos>,
) {
    let Some(mut gizmos) = gizmos else {
        return;
    };
    if hud_vis
        .as_deref()
        .is_some_and(|v| v.0 == Visibility::Hidden)
        || region_map_ui::is_open(map.as_deref())
    {
        return;
    }
    let inspecting = life_hud.as_deref().is_some_and(|s| s.visible)
        || follow.as_deref().is_some_and(|f| f.active);
    if !inspecting {
        return;
    }
    let agent_id = life_hud
        .as_deref()
        .and_then(|s| s.inspected_agent_id)
        .or_else(|| {
            follow
                .as_deref()
                .and_then(|f| f.locked_stable_id)
                .or_else(|| life_hud.as_deref().and_then(|s| s.inspected_stable_id))
                .and_then(|sid| expedition.world.agent_store().slot_for_stable_id(sid))
        });
    let Some(agent_id) = agent_id else {
        return;
    };
    let Some(ring) = expedition.world.agent_store().trajectory_of(agent_id) else {
        return;
    };
    if ring.is_empty() {
        return;
    }
    let sample_pos = |x: i32, y: i32, level: i8| -> Vec3 {
        let pt = Point::new(x, y);
        let mut p = assembly_view::ground_rel(pt, expedition.render_origin);
        let base_y = rendered_walkable_surface_y(&expedition.world, pt, 0.0, 0.0);
        let storey_y = if level == 0 {
            0.0
        } else {
            assembly_view::storey_elevation(worldgen::BuildingKind::Apartment, level)
        };
        p.y = base_y + storey_y + 0.38;
        p
    };

    let mut prev: Option<(Vec3, Color, u8)> = None;
    for sample in ring
        .iter_chronological()
        .take(sandbox_world::agents::TRAJECTORY_RING_CAPACITY)
    {
        let cur_pos = sample_pos(sample.x, sample.y, sample.level);
        let cur_col = trajectory_venue_gizmo_color(sample.venue_tag);
        if let Some((prev_pos, prev_col, prev_tag)) = prev {
            if prev_pos.distance_squared(cur_pos) > 1e-4 {
                gizmos.line_gradient(prev_pos, cur_pos, prev_col, cur_col);
            }
            if sample.venue_tag != prev_tag
                && sample.venue_tag != sandbox_world::agents::venue_tag::OUTDOOR
            {
                gizmos.line(cur_pos, cur_pos + Vec3::Y * 0.55, cur_col);
            }
        } else {
            gizmos.line(cur_pos, cur_pos + Vec3::Y * 0.55, cur_col);
        }
        prev = Some((cur_pos, cur_col, sample.venue_tag));
    }
    if let Some((last_pos, last_col, _)) = prev {
        gizmos.line(last_pos, last_pos + Vec3::Y * 0.72, Color::WHITE);
        if let Some(kin) = expedition.world.agent_store().get_kinematic(agent_id) {
            let goal_dx = (kin.goal_x - kin.pos_x).abs();
            let goal_dy = (kin.goal_y - kin.pos_y).abs();
            if (goal_dx + goal_dy) > 1 && goal_dx.max(goal_dy) <= 500 {
                let goal_pos = sample_pos(kin.goal_x, kin.goal_y, kin.level);
                let dest_col = Color::srgb(0.98, 0.90, 0.48);
                gizmos.line_gradient(last_pos, goal_pos, last_col, dest_col);
                gizmos.line(goal_pos, goal_pos + Vec3::Y * 0.65, dest_col);
            }
        }
    }
}

/// Observers and buffered input use the same priority order as the
/// interact key. A door or boarding action can consume the interaction
/// even when there is a usable service nearby.
#[derive(Debug)]
enum Interaction {
    Fixture(sandbox_world::PlayerFixtureActionOutcome),
    Other,
}

/// Keep the fitted surface until the player has both feet on the floor.
fn leave_rest(exp: &mut Expedition) -> bool {
    let exit = assembly_view::GettingUp::capture(exp);
    if !exp.world.leave_bed() {
        return false;
    }
    exp.getting_up = exit;
    true
}

/// The household offers either the surveyed spread here or a fixed
/// bed nearby. Inspection and use both run at the current storey.
fn toggle_rest(expedition: &mut Expedition) -> bool {
    expedition.path.clear();
    let w = &mut expedition.world;
    let (accepted, text) = if w.player_bed_rest().is_some()
        || w.player_active_fixture_action() == Some(sandbox_world::PlayerFixtureActionKind::Bed)
    {
        if leave_rest(expedition) {
            (true, "Stood up.")
        } else {
            (false, "The aisle is occupied.")
        }
    } else if let Some(span) = w.player_bedroll_offer() {
        if w.rest_on_bedroll(span) {
            expedition.getting_up = None;
            (true, "Resting on the bedroll.")
        } else {
            (false, "The floor is occupied.")
        }
    } else if w.rest_on_adjacent_bed() {
        expedition.getting_up = None;
        (true, "Resting on the bed.")
    } else {
        (false, "Stand by a free bed or at a bedroll space at home.")
    };
    expedition.status = text.into();
    accepted
}

fn try_world_interact(
    expedition: &mut Expedition,
    nav: Option<&mut HorizonNavState>,
    camera_trauma: Option<&mut CameraTrauma>,
) -> Option<Interaction> {
    interact_on_foot(expedition, nav, camera_trauma, None)
}

fn interact_on_foot(
    expedition: &mut Expedition,
    nav: Option<&mut HorizonNavState>,
    camera_trauma: Option<&mut CameraTrauma>,
    approach: Option<&mut foot_travel::Passage>,
) -> Option<Interaction> {
    if airport_link::interact(expedition).is_some()
        || airport::interact(expedition).is_some()
        || transit::interact(expedition).is_some()
        || rail::interact(expedition).is_some()
        || surface_rail::interact(expedition).is_some()
        || ferry::interact(expedition).is_some()
        || subway::interact(expedition)
        || interact_hospital_lift(expedition)
        || board_hotel_escalator(expedition)
        || hotel_reception::interact(expedition).is_some()
        || bank_service::interact(expedition).is_some()
        || pottery::interact(expedition).is_some()
        || postal::interact(expedition).is_some()
        || oilseed::interact(expedition).is_some()
        || construction::interact(expedition).is_some()
        || preserves_market::interact(expedition).is_some()
        || corrugated::interact(expedition).is_some()
        || laundry::interact(expedition).is_some()
        || library_print::interact(expedition).is_some()
    {
        if let Some(trauma) = camera_trauma {
            trauma.add_interaction_recoil(Vec3::new(0.0, -0.014, 0.0), 0.12);
        }
        return Some(Interaction::Other);
    }
    let player = expedition.world.player();
    let level = expedition.world.player_level();
    let objective = target(&expedition.world);
    let neighbors = [
        player,
        offset(player, 1, 0),
        offset(player, -1, 0),
        offset(player, 0, 1),
        offset(player, 0, -1),
    ];
    let priority_target_pt = if level == 0 && manhattan(player, objective) <= 1 {
        Some(objective)
    } else {
        expedition
            .world
            .works_loading_control_in_reach()
            .or_else(|| hotel_reception::locked_suite(&expedition.world).map(|at| at.point))
            .or_else(|| {
                neighbors.into_iter().find(|point| {
                    match expedition.world.interaction_feature(*point) {
                        Some(Feature::Supply | Feature::Relay) => true,
                        Some(Feature::Door) => {
                            !expedition
                                .world
                                .door_open_at(worldgen::storeys::StoreyPosition {
                                    point: *point,
                                    level,
                                })
                        }
                        _ => false,
                    }
                })
            })
    };
    let open_door_pt = if priority_target_pt.is_none() {
        neighbors
            .into_iter()
            .find(|point| expedition.world.interaction_feature(*point) == Some(Feature::Door))
    } else {
        None
    };

    let target_pt = if let Some(point) = priority_target_pt {
        Some(point)
    } else if let Some(offer) = expedition.world.player_usable_fixture_at(player) {
        if let Some(step) = approach {
            if let Some(nav) = nav {
                nav.long_route = None;
            }
            step.queue(expedition, foot_travel::Action::Fixture(offer));
            return Some(Interaction::Other);
        }
        return Some(Interaction::Fixture(start_fixture(
            expedition,
            offer,
            camera_trauma,
        )));
    } else {
        open_door_pt
    };

    if let Some(point) = target_pt {
        let loading = expedition.world.is_works_loading_action(point);
        let result = interact(expedition, point);
        if !loading
            && matches!(
                result,
                ActionResult::DoorOpened | ActionResult::DoorClosed | ActionResult::DoorLocked
            )
        {
            trigger_door_reach(expedition, nav, point);
        }
        if let Some(trauma) = camera_trauma {
            match result {
                ActionResult::DoorOpened | ActionResult::DoorClosed => {
                    trauma.add_interaction_recoil(Vec3::new(0.0, 0.0, -0.018), 0.14);
                }
                ActionResult::SupplyCollected | ActionResult::RelayActivated => {
                    trauma.add_interaction_recoil(Vec3::new(0.0, -0.024, 0.0), 0.24);
                }
                ActionResult::DoorLocked | ActionResult::DoorOccupied => {
                    trauma.add_interaction_recoil(Vec3::new(0.022, 0.0, 0.0), 0.20);
                }
                _ => {}
            }
        }
        Some(Interaction::Other)
    } else if try_board_personal_vehicle(expedition, nav) {
        if let Some(trauma) = camera_trauma {
            trauma.add_interaction_recoil(Vec3::new(0.0, -0.014, 0.0), 0.12);
        }
        Some(Interaction::Other)
    } else {
        None
    }
}

fn try_flush_buffered_world_actions(
    expedition: &mut Expedition,
    nav: Option<&mut HorizonNavState>,
    input_buffer: Option<&mut InputBuffer>,
    mut camera_trauma: Option<&mut CameraTrauma>,
    approach: Option<&mut foot_travel::Passage>,
    now_secs: f64,
) {
    let Some(buffer) = input_buffer else {
        return;
    };
    buffer.prune(now_secs);
    if expedition.world.atlas().is_some() && expedition.stair_motion.is_none() {
        if buffer.has_pending(BufferedAction::StairUp, now_secs) && begin_stair(expedition, true) {
            buffer.consume(BufferedAction::StairUp, now_secs);
            if let Some(trauma) = camera_trauma.as_deref_mut() {
                trauma.add_interaction_recoil(Vec3::new(0.0, 0.018, 0.0), 0.12);
            }
            return;
        }
        if buffer.has_pending(BufferedAction::StairDown, now_secs) && begin_stair(expedition, false)
        {
            buffer.consume(BufferedAction::StairDown, now_secs);
            if let Some(trauma) = camera_trauma.as_deref_mut() {
                trauma.add_interaction_recoil(Vec3::new(0.0, -0.018, 0.0), 0.12);
            }
            return;
        }
    }
    if buffer.has_pending(BufferedAction::Interact, now_secs)
        && interact_on_foot(expedition, nav, camera_trauma, approach).is_some()
    {
        buffer.consume(BufferedAction::Interact, now_secs);
    }
}

pub(crate) fn input(
    mut commands: Commands,
    mut context: InputContext,
    time: Option<Res<Time>>,
    visuals: Option<Res<LaunchVisuals>>,
    observer: Option<Res<site_observation::Observation>>,
    life_hud: Option<Res<life_sim_hud::LifeSimHudState>>,
    mut streaming: Option<ResMut<StreamingState>>,
    mut region_map: Option<ResMut<region_map_ui::RegionMapState>>,
    mut horizon_nav: Option<ResMut<HorizonNavState>>,
    mut input_buffer: Option<ResMut<InputBuffer>>,
    mut camera_trauma: Option<ResMut<CameraTrauma>>,
    mut expedition: ResMut<Expedition>,
) {
    expedition.visit.step = None;
    expedition.visit.consumed = false;
    expedition.visit.bag = None;
    let now_secs = time.as_deref().map_or(0.0, Time::elapsed_secs_f64);
    let demo_active = visuals.is_some_and(|v| v.demo_active);
    if demo_active {
        return;
    }
    if household_desk::handle(&mut expedition, &context.keys, &mut context.text) {
        if let Some(buf) = input_buffer.as_deref_mut() {
            buf.clear();
        }
        return;
    }
    let keys = &context.keys;
    if keys.just_pressed(KeyCode::KeyM) {
        shop_menu::cancel(&mut expedition);
        if let Some(buf) = input_buffer.as_deref_mut() {
            buf.clear();
        }
        region_map_ui::handle_m_key(keys, &mut expedition, region_map.as_deref_mut());
        return;
    }
    let map_open = region_map_ui::is_open(region_map.as_deref());
    if map_open {
        return;
    }
    // Capture the visible card without advancing it. The panel and HUD
    // systems use the same chord resolver after world input has returned.
    if keys.just_pressed(KeyCode::F12) && !keys.any_just_pressed([KeyCode::F5, KeyCode::F9]) {
        expedition.visit.consumed = true;
        if session_keys::panel_command(keys) == Some(session_keys::PanelCommand::Capture)
            && observer.as_ref().is_none_or(|obs| !obs.profiling())
        {
            let stamp = SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();
            capture_frame(&mut commands, &expedition, &format!("field-{stamp}.png"));
            expedition.status = "Screenshot requested.".into();
        }
        return;
    }
    if !keys.any_just_pressed([KeyCode::F5, KeyCode::F9])
        && shop_menu::input(&mut expedition, &context)
    {
        return;
    }
    for event in context.wheel.read() {
        expedition.zoom = (expedition.zoom * (-event.y * 0.12).exp())
            .clamp(0.68, OVERVIEW_ZOOM.max(expedition.zoom));
    }
    match shortcut(keys) {
        Some(Shortcut::Save) => {
            save_expedition(&mut expedition);
            return;
        }
        Some(Shortcut::Load) => {
            if let Some(buf) = input_buffer.as_deref_mut() {
                buf.clear();
            }
            restore_with_streaming(&mut commands, &mut expedition, streaming.as_deref_mut());
            return;
        }
        Some(action @ (Shortcut::BuyBread | Shortcut::ShareBread | Shortcut::Relief)) => {
            if !keys.any_just_pressed([KeyCode::Escape, KeyCode::Enter]) {
                gameplay::counter_action(
                    &mut expedition,
                    action,
                    &context.shelves,
                    keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]),
                );
            }
            return;
        }
        _ => {}
    }
    if keys.just_pressed(KeyCode::KeyQ) {
        if expedition.is_archviz() {
            let cur = expedition.archviz_yaw_deg.unwrap_or(0.0);
            expedition.archviz_yaw_deg = Some((cur + 30.0) % 360.0);
        } else if let Some(turns) = expedition.camera_turn_override {
            expedition.camera_turn_override = Some((turns + 1) % 4);
        } else {
            let turns = (expedition.room_camera_turn + 1) % 4;
            expedition.set_room_camera(turns);
        }
    }
    if keys.just_pressed(KeyCode::KeyV) {
        switch_view(&mut expedition);
    }
    let control_state = ClientControlState::evaluate(&expedition, demo_active, map_open);
    match control_state {
        ClientControlState::DemoPlayback
        | ClientControlState::DeskEditor
        | ClientControlState::RegionMapModal
        | ClientControlState::ShopDialogue => return,
        ClientControlState::DoorTransfer
        | ClientControlState::StairTraversal
        | ClientControlState::ActionLock => {
            record_buffered_world_actions(keys, input_buffer.as_deref_mut(), now_secs);
            return;
        }
        ClientControlState::InTransit(mode) => {
            match mode {
                TransitControlMode::Flight => {
                    if keys.just_pressed(KeyCode::KeyE) {
                        airport::interact(&mut expedition);
                    }
                }
                TransitControlMode::AirportLinkOrCoach => {
                    if keys.just_pressed(KeyCode::KeyE) {
                        airport_link::interact(&mut expedition);
                    }
                }
                TransitControlMode::Bus => {
                    if keys.just_pressed(KeyCode::KeyE) {
                        transit::interact(&mut expedition);
                    }
                }
                TransitControlMode::Train => {
                    if keys.just_pressed(KeyCode::KeyE) {
                        rail::interact(&mut expedition);
                    }
                }
                TransitControlMode::SurfaceRail => {
                    if keys.just_pressed(KeyCode::KeyE) {
                        surface_rail::interact(&mut expedition);
                    }
                }
                TransitControlMode::Ferry => {
                    if keys.just_pressed(KeyCode::KeyE) {
                        ferry::interact(&mut expedition);
                    }
                }
                TransitControlMode::HotelEscalator => {}
                TransitControlMode::SubwayLift => {
                    use sandbox_world::subway_lift::LiftAction;
                    let level = expedition.world.player_level();
                    if let Some(floor) = [
                        (KeyCode::Digit0, 0),
                        (KeyCode::Digit1, -1),
                        (KeyCode::Digit2, -2),
                    ]
                    .into_iter()
                    .find_map(|(key, floor)| keys.just_pressed(key).then_some(floor))
                    {
                        subway::operate(&mut expedition, LiftAction::Select(floor));
                    } else if keys.just_pressed(KeyCode::PageUp) {
                        subway::operate(
                            &mut expedition,
                            LiftAction::Select(level.saturating_add(1)),
                        );
                    } else if keys.just_pressed(KeyCode::PageDown) {
                        subway::operate(
                            &mut expedition,
                            LiftAction::Select(level.saturating_sub(1)),
                        );
                    } else if keys.just_pressed(KeyCode::KeyE) {
                        subway::operate(&mut expedition, LiftAction::Exit);
                    }
                }
                TransitControlMode::HospitalLift => {
                    use sandbox_world::hospital_lift::LiftAction;
                    let level = expedition.world.player_level();
                    let selected = [
                        KeyCode::Digit0,
                        KeyCode::Digit1,
                        KeyCode::Digit2,
                        KeyCode::Digit3,
                        KeyCode::Digit4,
                        KeyCode::Digit5,
                        KeyCode::Digit6,
                        KeyCode::Digit7,
                        KeyCode::Digit8,
                        KeyCode::Digit9,
                    ]
                    .into_iter()
                    .position(|digit| keys.just_pressed(digit))
                    .map(|digit| digit as i8);
                    if let Some(floor) = selected {
                        operate_hospital_lift(&mut expedition, LiftAction::Select(floor));
                    } else if keys.just_pressed(KeyCode::PageUp) {
                        operate_hospital_lift(
                            &mut expedition,
                            LiftAction::Select(level.saturating_add(1)),
                        );
                    } else if keys.just_pressed(KeyCode::PageDown) {
                        operate_hospital_lift(
                            &mut expedition,
                            LiftAction::Select(level.saturating_sub(1)),
                        );
                    } else if keys.just_pressed(KeyCode::KeyE) {
                        operate_hospital_lift(&mut expedition, LiftAction::Exit);
                    }
                }
            }
            return;
        }
        ClientControlState::DrivingVehicle => {
            if keys.just_pressed(KeyCode::KeyE) {
                alight_personal_vehicle(
                    &mut expedition,
                    horizon_nav.as_deref_mut(),
                    camera_trauma.as_deref_mut(),
                );
                return;
            }
            if keys.just_pressed(KeyCode::KeyT)
                && !keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight])
                && let Some(nav) = horizon_nav.as_deref_mut()
            {
                if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
                    clear_pinned_landmark(&mut expedition, nav);
                } else {
                    let fwd = context
                        .camera
                        .single()
                        .ok()
                        .map(|(_, tf)| tf.forward().xz())
                        .filter(|v| v.length_squared() > 1e-4)
                        .or_else(|| {
                            vehicle_seat_heading(&expedition.world)
                                .map(|h| Vec2::new(h.sin(), h.cos()))
                        })
                        .unwrap_or(Vec2::new(0.0, -1.0));
                    let _ = sight_horizon_landmark(&mut expedition, nav, fwd);
                }
                return;
            }
            if context.buttons.just_pressed(MouseButton::Right)
                && let (Ok(window), Ok((camera, transform))) =
                    (context.window.single(), context.camera.single())
                && let Some(cursor) = window.cursor_position()
                && let Ok(ray) = camera.viewport_to_world(transform, cursor)
                && let Some(point) = cursor_ground(&expedition, ray)
            {
                set_long_or_local_route(&mut expedition, horizon_nav.as_deref_mut(), point, false);
            }
            return;
        }
        ClientControlState::FreeRoam | ClientControlState::StretcherDrive => {}
    }

    let mut step = context
        .locomotion
        .as_deref_mut()
        .and_then(|l| l.passage.as_mut());
    if let Some(p) = step.as_deref_mut()
        && p.finish(&mut expedition, now_secs, camera_trauma.as_deref_mut())
            .is_some()
    {
        return;
    }
    let mut approach = step.filter(|p| p.approaching(expedition.world.player(), now_secs));
    try_flush_buffered_world_actions(
        &mut expedition,
        horizon_nav.as_deref_mut(),
        input_buffer.as_deref_mut(),
        camera_trauma.as_deref_mut(),
        approach.as_deref_mut(),
        now_secs,
    );

    if expedition.world.atlas().is_some()
        && (keys.just_pressed(KeyCode::PageUp) || keys.just_pressed(KeyCode::PageDown))
    {
        let ascending = keys.just_pressed(KeyCode::PageUp);
        if begin_stair(&mut expedition, ascending) {
            if let Some(trauma) = camera_trauma.as_deref_mut() {
                let dy = if ascending { 0.018 } else { -0.018 };
                trauma.add_interaction_recoil(Vec3::new(0.0, dy, 0.0), 0.12);
            }
        } else if (expedition.step_cooldown > 0.0 || !expedition.path.is_empty())
            && let Some(buf) = input_buffer.as_deref_mut()
        {
            buf.push(
                if ascending {
                    BufferedAction::StairUp
                } else {
                    BufferedAction::StairDown
                },
                now_secs,
            );
        } else {
            expedition.status = "Stand on a stair landing to change floors.".into();
        }
    }
    if keys.just_pressed(KeyCode::KeyT)
        && !keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight])
        && let Some(nav) = horizon_nav.as_deref_mut()
    {
        if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
            clear_pinned_landmark(&mut expedition, nav);
        } else {
            let fwd = context
                .camera
                .single()
                .ok()
                .map(|(_, tf)| tf.forward().xz())
                .filter(|v| v.length_squared() > 1e-4)
                .unwrap_or(Vec2::new(0.0, -1.0));
            let _ = sight_horizon_landmark(&mut expedition, nav, fwd);
        }
    }
    if keys.just_pressed(KeyCode::KeyL) {
        let p = expedition.world.player();
        let result = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .find_map(|(dx, dy)| {
                let door_pt = offset(p, dx, dy);
                expedition
                    .world
                    .toggle_door_lock(door_pt)
                    .map(|locked| (door_pt, locked))
            });
        if let Some((door_pt, _)) = result {
            trigger_door_reach(&expedition, horizon_nav.as_deref_mut(), door_pt);
        }
        expedition.status = match result {
            Some((_, true)) => "Locked the door.",
            Some((_, false)) => "Unlocked the door.",
            None => "Stand on the private side of a closed guest or bathroom door.",
        }
        .into();
    }
    if keys.just_pressed(KeyCode::KeyF) {
        home_activity::keyboard(&mut expedition, approach.as_deref_mut());
    }
    if keys.just_pressed(KeyCode::KeyB) {
        operate_curtain(&mut expedition, None);
    }
    television::keyboard(keys, &mut expedition);
    // When inspecting an NPC in `[F7]` Life-Sim HUD, `[P]` triggers live NPC possession in
    // `LifeSimInputSet` rather than houseplant interaction (and `Alt+P` stays diplomacy).
    if keys.just_pressed(KeyCode::KeyP)
        && !keys.any_pressed([
            KeyCode::AltLeft,
            KeyCode::AltRight,
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
        ])
        && life_hud
            .as_deref()
            .is_none_or(|lh| lh.inspected_agent_id.is_none())
    {
        houseplants::interact(&mut expedition, None);
    }
    if keys.just_pressed(KeyCode::KeyX) && is_actively_forming_pottery(&expedition.world) {
        pottery::cancel(&mut expedition);
    }
    if keys.just_pressed(KeyCode::Slash)
        && !context.inventory.as_deref().is_some_and(|panel| panel.open)
        && let Some(quote) = expedition.world.cycle_player_fixture()
    {
        expedition.status = hud::interact::format_player_fixture_prompt(quote);
        return;
    }
    if keys.just_pressed(KeyCode::KeyJ) {
        if let Some(p) = approach.as_deref_mut() {
            p.queue(&mut expedition, foot_travel::Action::Rest);
        } else {
            toggle_rest(&mut expedition);
        }
    }
    if keys.just_pressed(KeyCode::KeyG)
        && !context.inventory.as_deref().is_some_and(|panel| panel.open)
        && expedition.world.generation_version()
            >= worldgen::regional::MEDICAL_STRETCHER_REGION_GENERATOR_VERSION
    {
        stretcher::toggle_grip(&mut expedition);
    }
    if keys.just_pressed(KeyCode::KeyE)
        && interact_on_foot(
            &mut expedition,
            horizon_nav.as_deref_mut(),
            camera_trauma.as_deref_mut(),
            approach.as_deref_mut(),
        )
        .is_none()
    {
        if (expedition.step_cooldown > 0.0 || !expedition.path.is_empty())
            && let Some(buf) = input_buffer.as_deref_mut()
        {
            buf.push(BufferedAction::Interact, now_secs);
        } else {
            expedition.status = "Move beside a door, fixture, cache, or relay to interact.".into();
        }
    }
    if context.buttons.just_pressed(MouseButton::Right)
        && let (Ok(window), Ok((camera, transform))) =
            (context.window.single(), context.camera.single())
        && let Some(cursor) = window.cursor_position()
        && let Ok(ray) = camera.viewport_to_world(transform, cursor)
        && let Some(point) = cursor_ground(&expedition, ray)
    {
        if keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight])
            && expedition.world.generation_version()
                >= worldgen::regional::HOUSEHOLD_ACTIVITY_REGION_GENERATOR_VERSION
        {
            let at = worldgen::storeys::StoreyPosition {
                point,
                level: expedition.world.player_level(),
            };
            if let Some(p) = approach {
                p.queue(&mut expedition, foot_travel::Action::Furniture(at));
            } else {
                home_activity::use_at(&mut expedition, at, None);
            }
            return;
        }
        if expedition.world.player_level() > 0
            && expedition.world.generation_version()
                >= worldgen::regional::UPPER_FRONTAGE_REGION_GENERATOR_VERSION
            && (keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight))
        {
            operate_curtain(&mut expedition, Some(point));
            return;
        }
        if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
            houseplants::interact(&mut expedition, Some(point));
            return;
        }
        if expedition.world.rest_on_bed(point) {
            expedition.path.clear();
            expedition.status = "Resting on the selected bed.".into();
            return;
        }
        let approach = expedition.world.interaction_feature(point) == Some(Feature::Door)
            && if manhattan(expedition.world.player(), point) == 1 {
                !expedition
                    .world
                    .can_step_between(expedition.world.player(), point)
            } else {
                !expedition
                    .world
                    .door_open_at(worldgen::storeys::StoreyPosition {
                        point,
                        level: expedition.world.player_level(),
                    })
            };
        set_long_or_local_route(&mut expedition, horizon_nav.as_deref_mut(), point, approach);
    }
}

/// When rendered position and logical player tile sit diagonally across a 90° bend whose
/// inner corner is blocked, return the shared passable cardinal corner tile center so smooth
/// interpolation never slices diagonally through wall corners, door jambs, or furniture.
pub(crate) fn blocked_corner_pivot(world: &Sandbox, prev: Point, cur: Point) -> Option<Point> {
    let dx = cur.x - prev.x;
    let dy = cur.y - prev.y;
    if dx.abs() != 1 || dy.abs() != 1 {
        return None;
    }
    let a = Point::new(cur.x, prev.y);
    let b = Point::new(prev.x, cur.y);
    let a_ok = world.can_step_between(prev, a) && world.can_step_between(a, cur);
    let b_ok = world.can_step_between(prev, b) && world.can_step_between(b, cur);
    match (a_ok, b_ok) {
        (true, false) => Some(a),
        (false, true) => Some(b),
        _ => None,
    }
}

/// Clamp a continuous XZ walker coordinate (relative to `render_origin`) so a circular shoulder
/// capsule of `radius` metres clears blocked cardinal tile edges and solid diagonal corner posts.
pub(crate) fn clamp_walk_xz(world: &Sandbox, render_origin: Point, xz: Vec2, radius: f32) -> Vec2 {
    let cell = render_cell(render_origin, Vec3::new(xz.x, 0.0, xz.y));
    let center = (ground(cell) - ground(render_origin)).xz();
    let max_off = (0.5 - radius).clamp(0.05, 0.48);
    let mut lx = xz.x - center.x;
    let mut lz = xz.y - center.y;
    if lx > max_off && !world.can_step_between(cell, Point::new(cell.x + 1, cell.y)) {
        lx = max_off;
    } else if lx < -max_off && !world.can_step_between(cell, Point::new(cell.x - 1, cell.y)) {
        lx = -max_off;
    }
    if lz > max_off && !world.can_step_between(cell, Point::new(cell.x, cell.y + 1)) {
        lz = max_off;
    } else if lz < -max_off && !world.can_step_between(cell, Point::new(cell.x, cell.y - 1)) {
        lz = -max_off;
    }
    for sx in [-1_i32, 1] {
        for sz in [-1_i32, 1] {
            let sxf = sx as f32;
            let szf = sz as f32;
            let dx = lx - sxf * 0.5;
            let dz = lz - szf * 0.5;
            let dist_sq = dx * dx + dz * dz;
            if dist_sq < radius * radius {
                let nx = Point::new(cell.x + sx, cell.y);
                let nz = Point::new(cell.x, cell.y + sz);
                let diag = Point::new(cell.x + sx, cell.y + sz);
                let open_corner = world.is_walkable(diag)
                    && world.can_step_between(cell, nx)
                    && world.can_step_between(cell, nz)
                    && world.can_step_between(nx, diag)
                    && world.can_step_between(nz, diag);
                if !open_corner {
                    let dist = dist_sq.sqrt();
                    if dist > 1e-4 {
                        lx = sxf * 0.5 + (dx / dist) * radius;
                        lz = szf * 0.5 + (dz / dist) * radius;
                    } else {
                        lx = sxf * max_off;
                        lz = szf * max_off;
                    }
                }
            }
        }
    }
    center + Vec2::new(lx.clamp(-0.49, 0.49), lz.clamp(-0.49, 0.49))
}

pub(crate) fn can_round_corner(
    world: &Sandbox,
    prev_tile: Point,
    cur_tile: Point,
    next_tile: Point,
) -> bool {
    if prev_tile == cur_tile || manhattan(cur_tile, next_tile) != 1 {
        return false;
    }
    if !world.can_step_between(cur_tile, next_tile) {
        return false;
    }
    let diag = Point::new(
        prev_tile.x + (next_tile.x - cur_tile.x),
        prev_tile.y + (next_tile.y - cur_tile.y),
    );
    if diag == cur_tile || diag == prev_tile || diag == next_tile {
        return false;
    }
    world.is_walkable(diag)
        && world.can_step_between(prev_tile, cur_tile)
        && world.can_step_between(prev_tile, diag)
        && world.can_step_between(diag, next_tile)
}

pub fn cursor_ground(expedition: &Expedition, ray: Ray3d) -> Option<Point> {
    let world = &expedition.world;
    let origin = expedition.render_origin;
    let elevation = explorer_elevation(world);
    let plane = ray.intersect_plane(Vec3::Y * elevation, InfinitePlane3d::new(Vec3::Y))?;
    let distance = if world.player_level() == 0 {
        terrain_hit_distance(ray, plane, |point| {
            terrain_y(world, origin, point.x, point.z)
        })
    } else {
        plane
    };
    let hit = ray.get_point(distance);
    hit.is_finite().then(|| render_cell(origin, hit))
}

pub fn render_cell(origin: Point, at: Vec3) -> Point {
    Point::new(
        origin.x + at.x.round() as i32,
        origin.y + at.z.round() as i32,
    )
}

pub fn terrain_hit_distance(ray: Ray3d, flat: f32, height: impl Fn(Vec3) -> f32) -> f32 {
    if ray.direction.y >= -1e-4 {
        return flat;
    }
    let min = ((flat - assembly_view::MAX_COASTAL_RELIEF / -ray.direction.y) - 0.5).max(0.0);
    let max = flat.max(min);
    let clearance = |t| {
        let point = ray.get_point(t);
        point.y - height(point)
    };
    let steps = (((max - min) * 2.0).ceil() as usize).clamp(4, 32);
    let mut prev_t = min;
    if clearance(prev_t) <= 0.0 {
        return prev_t;
    }
    for i in 1..=steps {
        let next_t = min + (max - min) * i as f32 / steps as f32;
        if clearance(next_t) <= 0.0 {
            let mut lo = prev_t;
            let mut hi = next_t;
            for _ in 0..8 {
                let mid = (lo + hi) * 0.5;
                if clearance(mid) > 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            return (lo + hi) * 0.5;
        }
        prev_t = next_t;
    }
    flat
}

fn operate_curtain(expedition: &mut Expedition, target: Option<Point>) -> Option<bool> {
    let closed = match target {
        Some(point) => expedition.world.toggle_upper_curtain_at(point),
        None => expedition.world.toggle_nearby_curtain(),
    };
    expedition.status = match closed {
        Some(true) => "Drew the curtains.",
        Some(false) => "Opened the curtains.",
        None => "Stand beside a curtained window on the room side.",
    }
    .into();
    if let Some(closed) = closed
        && expedition.world.player_level() > 0
    {
        sound(expedition, footfall_audio::Cue::Curtain { closing: closed });
    }
    closed
}

fn interact_hospital_lift(expedition: &mut Expedition) -> bool {
    use sandbox_world::hospital_lift::{LiftAction, LiftPhase};
    let Some(hospital) = expedition.world.nearby_hospital_lift() else {
        return false;
    };
    let ready = expedition
        .world
        .hospital_lift_status(hospital)
        .is_some_and(|status| {
            status.floor == expedition.world.player_level() && status.phase == LiftPhase::Open
        });
    operate_hospital_lift(
        expedition,
        if ready {
            LiftAction::Board
        } else {
            LiftAction::Call
        },
    );
    true
}

pub fn operate_hospital_lift(
    expedition: &mut Expedition,
    action: sandbox_world::hospital_lift::LiftAction,
) -> bool {
    use sandbox_world::hospital_lift::LiftAction;
    if !expedition.world.operate_hospital_lift(action) {
        expedition.status = match action {
            LiftAction::Exit => "Wait for the car to dock and the landing to clear.",
            LiftAction::Select(_) => "Select a served floor while the car is docked.",
            LiftAction::Board => "Wait for the doors. Park the stretcher before boarding.",
            LiftAction::Call => "Stand at the service-lift call point.",
        }
        .into();
        return false;
    }
    expedition.path.clear();
    expedition.stair_motion = None;
    expedition.status = match action {
        LiftAction::Call => "Lift called. Press E at the open doors to board.".into(),
        LiftAction::Board => "Service lift. Number keys select a served floor. E exits.".into(),
        LiftAction::Select(level) => format!("Service lift travelling to level {level}."),
        LiftAction::Exit => "Left the service lift.".into(),
    };
    true
}

pub fn explorer_elevation(world: &Sandbox) -> f32 {
    if let Some(y) = subway::elevation(world) {
        return y;
    }
    if let Some(status) = world
        .hospital_lift_rider()
        .and_then(|id| world.hospital_lift_status(id))
    {
        return assembly_view::hospital_lift::car_elevation(&status) + assembly_view::FLOOR;
    }
    world.active_building_kind().map_or(0.0, |kind| {
        assembly_view::storey_elevation(kind, world.player_level())
    })
}

pub fn board_hotel_escalator(expedition: &mut Expedition) -> bool {
    if expedition.stair_motion.is_some() || !expedition.world.board_hotel_escalator() {
        return false;
    }
    expedition.path.clear();
    expedition.camera_focus = None;
    expedition.status = "Riding to the transfer concourse.".into();
    true
}

pub fn vehicle_rider_position(world: &Sandbox, origin: Point) -> Option<Vec3> {
    vehicle_rider_position_with_smooth(None, world, origin)
}

pub(crate) fn vehicle_rider_position_with_smooth(
    smooth: Option<&assembly_view::parking::ActiveVehicleSmoothPose>,
    world: &Sandbox,
    origin: Point,
) -> Option<Vec3> {
    airport_link::rider_position(world, origin)
        .or_else(|| transit::rider_position(world, origin))
        .or_else(|| rail::rider_position(world, origin))
        .or_else(|| surface_rail::rider_position(world, origin))
        .or_else(|| parking::car_or_rv_rider_position_from_smooth(smooth, world, origin))
        .or_else(|| airport::airplane_rider_position(world, origin))
        .or_else(|| ferry::rider_position(world, origin))
        .or_else(|| assembly_view::hotel_escalator::rider_position(world, origin))
}

pub fn vehicle_seat_heading(world: &Sandbox) -> Option<f32> {
    let fwd = airport_link::rider_forward(world)
        .or_else(|| transit::rider_forward(world))
        .or_else(|| rail::rider_forward(world))
        .or_else(|| surface_rail::rider_forward(world))
        .or_else(|| parking::car_or_rv_rider_forward(world))
        .or_else(|| airport::airplane_rider_forward(world))
        .or_else(|| ferry::rider_forward(world))
        .or_else(|| {
            world
                .driven_vehicle()
                .map(|v| [v.forward[0] as f32, v.forward[1] as f32])
        })?;
    Some(fwd[0].atan2(fwd[1]))
}

pub use worldgen::regional::nav_topology::{
    NON_GRID_ROAD_SURFACE_OFFSET_M, NON_GRID_SIDEWALK_SURFACE_OFFSET_M,
};
/// Structural contact for the camera, explorer, cast and wheel samples.
/// Rebase in f64 so the same fractional point owns the same chunk at any
/// camera origin, including on the negative half-tile boundary.
pub(crate) fn rendered_walkable_surface_y(
    world: &Sandbox,
    origin: Point,
    local_x: f32,
    local_z: f32,
) -> f32 {
    let sandbox_world::WorldSource::Region(region) = world.worldgen() else {
        return 0.0;
    };
    let x = f64::from(origin.x) + f64::from(local_x);
    let z = f64::from(origin.y) + f64::from(local_z);
    if !region.features().pcg_v2 {
        return region.terrain_y_at(x, z);
    }
    region
        .ground_patch(
            worldgen::regional::contact_chunk(x, z),
            world.pinned_legacy_building(),
        )
        .surface_y(x, z, 0.)
}
pub fn explorer_position(world: &Sandbox) -> Vec3 {
    if let Some(position) = vehicle_rider_position(world, Point::new(0, 0)) {
        return position;
    }
    let mut at = ground(world.player()) + Vec3::Y * explorer_elevation(world);
    if world.active_building_plan().is_none()
        && let Some(ng) = world.active_non_grid_building()
    {
        at.y = assembly_view::non_grid_floor_y(world, &ng, world.player_level());
    } else if let Some(plan) = world.active_building_plan()
        && let sandbox_world::WorldSource::Region(region) = world.worldgen()
        && region.features().pcg_v2
    {
        at.y += assembly_view::parcel_pad_y(world, plan.id);
    } else if world.player_level() == 0 {
        let raw_ty = terrain_y(world, world.player(), 0., 0.);
        let surf_y = rendered_walkable_surface_y(world, world.player(), 0., 0.);
        if surf_y > raw_ty + 1e-4 && assembly_view::subway::elevation(world).is_none() {
            at.y = (at.y + raw_ty).max(surf_y);
        } else {
            at.y += raw_ty;
        }
        if !world.is_indoors() && assembly_view::subway::elevation(world).is_none() {
            let (grounded_y, walkable) =
                sandbox_world::site_cast_sim::resolve_grounded_citizen_surface_y(
                    world,
                    [at.x, at.z],
                    at.y,
                    0.0,
                );
            if walkable {
                at.y = grounded_y;
            } else {
                at.y =
                    at.y.max(sandbox_world::site_cast_sim::CIVIC_PLAZA_MASONRY_SLAB_Y);
            }
        }
    }
    // Storey elevation describes the slab. Keep the controlled actor, other
    // residents and mounted services on the same finished surface. Town
    // interiors, railway platforms and lifts supply their own heights.
    if world.active_building_plan().is_some()
        && world.hospital_lift_rider().is_none()
        && assembly_view::subway::elevation(world).is_none()
    {
        at.y += assembly_view::FINISHED_FLOOR;
    }
    if let Some(work) = world.player_home_activity() {
        use worldgen::furnishing::activity::ActivityKind;
        let offset = match work.kind {
            ActivityKind::Study => 0.17,
            ActivityKind::Music => 0.21,
            ActivityKind::Dining => 0.14,
        };
        let [dx, dz] = match work.facing % 4 {
            0 => [0.0f32, -1.0],
            1 => [1.0, 0.0],
            2 => [0.0, 1.0],
            _ => [-1.0, 0.0],
        };
        at += Vec3::new(dx * offset, 0.0, dz * offset);
    }
    if world.player_bed_rest().is_some() && world.active_non_grid_fixtures().is_none() {
        at += Vec3::Y * 0.18;
    }
    at
}

pub fn begin_stair(expedition: &mut Expedition, ascending: bool) -> bool {
    let start_level = expedition.world.player_level();
    let from = worldgen::storeys::StoreyPosition {
        point: expedition.world.player(),
        level: start_level,
    };
    let start = explorer_position(&expedition.world);
    let was_subway = expedition.world.active_subway_station().is_some();
    if !expedition.world.use_stairs(ascending) {
        return false;
    }
    let end = explorer_position(&expedition.world);
    expedition.path.clear();
    let next_level = expedition.world.player_level();
    let profiled_flight = expedition.world.generation_version()
        >= worldgen::regional::RESIDENTIAL_FRONT_WALK_REGION_GENERATOR_VERSION
        && (start.x != end.x || start.z != end.z);
    let subway_flight = was_subway || expedition.world.active_subway_station().is_some();
    expedition.stair_motion = Some(StairMotion {
        flight: if subway_flight {
            None
        } else {
            assembly_view::stairwell::installed(&expedition.world, from, (end.y - start.y).abs())
        },
        start,
        end,
        progress: 0.0,
        profiled_flight,
        subway_flight,
        frame_at_half: false,
    });
    expedition.status = if subway_flight {
        subway::level_name(next_level).into()
    } else if next_level == -1 {
        "Descended into the cellar.".into()
    } else if start_level < 0 && next_level == 0 {
        "Returned to ground floor.".into()
    } else {
        format!("Floor {}.", next_level + 1)
    };
    true
}

pub fn offset(point: Point, dx: i32, dy: i32) -> Point {
    Point::new(point.x.saturating_add(dx), point.y.saturating_add(dy))
}

pub fn camera_pose(focus: Vec3, level: i8, viewing_offset: Option<Vec3>) -> Transform {
    let offset = viewing_offset.unwrap_or(if level < 0 {
        CELLAR_CAMERA_OFFSET
    } else {
        CAMERA_OFFSET
    });
    Transform::from_translation(focus + offset).looking_at(focus, Vec3::Y)
}

pub fn manhattan(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x).saturating_add(a.y.abs_diff(b.y))
}

const MAX_ASTAR_EXPANSIONS: usize = 16_384;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct AStarNode {
    f: u32,
    h: u32,
    turns: u32,
    g: u32,
    dir: u8,
    point: Point,
}

impl Ord for AStarNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f
            .cmp(&self.f)
            .then_with(|| other.h.cmp(&self.h))
            .then_with(|| other.turns.cmp(&self.turns))
            .then_with(|| other.point.y.cmp(&self.point.y))
            .then_with(|| other.point.x.cmp(&self.point.x))
            .then_with(|| other.dir.cmp(&self.dir))
    }
}

impl PartialOrd for AStarNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn try_l_segment(
    a: Point,
    b: Point,
    horiz_first: bool,
    passable: &mut impl FnMut(Point, Point) -> bool,
) -> Option<Vec<Point>> {
    let dist = manhattan(a, b) as usize;
    let mut seg = Vec::with_capacity(dist);
    let mut cur = a;
    let step_x = (b.x - a.x).signum();
    let step_y = (b.y - a.y).signum();
    if horiz_first {
        while cur.x != b.x {
            let next = Point::new(cur.x + step_x, cur.y);
            if !passable(cur, next) {
                return None;
            }
            seg.push(next);
            cur = next;
        }
        while cur.y != b.y {
            let next = Point::new(cur.x, cur.y + step_y);
            if !passable(cur, next) {
                return None;
            }
            seg.push(next);
            cur = next;
        }
    } else {
        while cur.y != b.y {
            let next = Point::new(cur.x, cur.y + step_y);
            if !passable(cur, next) {
                return None;
            }
            seg.push(next);
            cur = next;
        }
        while cur.x != b.x {
            let next = Point::new(cur.x + step_x, cur.y);
            if !passable(cur, next) {
                return None;
            }
            seg.push(next);
            cur = next;
        }
    }
    Some(seg)
}

fn count_grid_turns(slice: &[Point]) -> usize {
    if slice.len() < 3 {
        return 0;
    }
    let mut turns = 0;
    let mut prev_dir = (slice[1].x - slice[0].x, slice[1].y - slice[0].y);
    for w in slice.windows(2).skip(1) {
        let dir = (w[1].x - w[0].x, w[1].y - w[0].y);
        if dir != prev_dir {
            turns += 1;
            prev_dir = dir;
        }
    }
    turns
}

/// Smooths a 4-connected grid route by collapsing redundant U-bends and staircase zig-zags into
/// axis-aligned or single-turn L-segments whenever every intermediate edge satisfies `passable`,
/// preserving 4-connectivity (`manhattan == 1`) and exact optimality.
fn smooth_grid_route(
    from: Point,
    path: VecDeque<Point>,
    passable: &mut impl FnMut(Point, Point) -> bool,
) -> VecDeque<Point> {
    if path.len() <= 2 {
        return path;
    }
    let mut pts = Vec::with_capacity(path.len() + 1);
    pts.push(from);
    pts.extend(path);

    let mut out = Vec::with_capacity(pts.len());
    let mut i = 0;
    while i + 1 < pts.len() {
        let max_j = (i + 16).min(pts.len() - 1);
        let mut best: Option<(usize, Vec<Point>)> = None;
        for j in ((i + 2)..=max_j).rev() {
            let orig = &pts[i..=j];
            let orig_len = j - i;
            let orig_turns = count_grid_turns(orig);
            let dist = manhattan(pts[i], pts[j]) as usize;
            if dist > orig_len {
                continue;
            }
            let candidate_turns = usize::from(pts[i].x != pts[j].x && pts[i].y != pts[j].y);
            if dist == orig_len && candidate_turns >= orig_turns {
                continue;
            }
            if let Some(seg) = try_l_segment(pts[i], pts[j], true, passable)
                .or_else(|| try_l_segment(pts[i], pts[j], false, passable))
            {
                best = Some((j, seg));
                break;
            }
        }
        if let Some((j, seg)) = best {
            out.extend(seg);
            i = j;
        } else {
            out.push(pts[i + 1]);
            i += 1;
        }
    }
    VecDeque::from(out)
}

/// Tests supercover grid line-of-sight from `a` to `b` by verifying all 4-connected transitions
/// along the line segment are passable.
fn grid_line_of_sight(a: Point, b: Point, passable: &mut impl FnMut(Point, Point) -> bool) -> bool {
    if a == b {
        return true;
    }
    let dx = (b.x - a.x).abs();
    let dy = (b.y - a.y).abs();
    let sx = (b.x - a.x).signum();
    let sy = (b.y - a.y).signum();
    let mut cur = a;
    let mut err = dx - dy;
    while cur != b {
        let e2 = err * 2;
        let step_x = e2 > -dy;
        let step_y = e2 < dx;
        if step_x && step_y {
            let nx = Point::new(cur.x + sx, cur.y);
            let ny = Point::new(cur.x, cur.y + sy);
            let diag = Point::new(cur.x + sx, cur.y + sy);
            let ok =
                passable(cur, nx) && passable(cur, ny) && passable(nx, diag) && passable(ny, diag);
            if !ok {
                return false;
            }
            cur = diag;
            err -= dy;
            err += dx;
        } else if step_x {
            let next = Point::new(cur.x + sx, cur.y);
            if !passable(cur, next) {
                return false;
            }
            cur = next;
            err -= dy;
        } else {
            let next = Point::new(cur.x, cur.y + sy);
            if !passable(cur, next) {
                return false;
            }
            cur = next;
            err += dx;
        }
    }
    true
}

/// String-pulls a 4-connected route into minimal unobstructed line-of-sight waypoints.
pub fn simplify_route_waypoints(
    from: Point,
    path: &VecDeque<Point>,
    mut passable: impl FnMut(Point, Point) -> bool,
) -> Vec<Point> {
    if path.is_empty() {
        return Vec::new();
    }
    let pts: Vec<Point> = path.iter().copied().collect();
    let mut out = Vec::new();
    let mut anchor = from;
    let mut i = 0;
    while i < pts.len() {
        let mut furthest = i;
        for j in (i + 1..pts.len()).rev() {
            if grid_line_of_sight(anchor, pts[j], &mut passable) {
                furthest = j;
                break;
            }
        }
        anchor = pts[furthest];
        out.push(anchor);
        i = furthest + 1;
    }
    out
}

/// Deterministic A* grid router (`BinaryHeap` + admissible Manhattan heuristic + turn-minimizing
/// tie-breaking + redundant-turn L-smoothing).
fn astar_grid_route(
    from: Point,
    to: Point,
    adjacent: bool,
    require_goal_edge: bool,
    bounds: Option<[i32; 4]>,
    max_expansions: usize,
    mut edge_passable: impl FnMut(Point, Point) -> bool,
) -> Option<VecDeque<Point>> {
    let heuristic = |p: Point| -> u32 {
        let d = manhattan(p, to);
        if adjacent { d.saturating_sub(1) } else { d }
    };
    let is_goal = |p: Point, pass: &mut dyn FnMut(Point, Point) -> bool| -> bool {
        if adjacent {
            manhattan(p, to) == 1 && (!require_goal_edge || pass(p, to))
        } else {
            p == to
        }
    };
    if is_goal(from, &mut edge_passable) {
        return Some(VecDeque::new());
    }
    let h0 = heuristic(from);
    let mut heap = BinaryHeap::new();
    heap.push(AStarNode {
        f: h0,
        h: h0,
        turns: 0,
        g: 0,
        dir: 4,
        point: from,
    });
    let mut best_cost: HashMap<Point, (u32, u32)> = HashMap::from([(from, (0, 0))]);
    let mut came_from: HashMap<Point, Point> = HashMap::from([(from, from)]);
    let mut expanded = 0usize;
    let dirs = [(0, -1), (0, 1), (-1, 0), (1, 0)];

    while let Some(current) = heap.pop() {
        if best_cost
            .get(&current.point)
            .is_some_and(|&best| (current.g, current.turns) > best)
        {
            continue;
        }
        if is_goal(current.point, &mut edge_passable) {
            let mut path = VecDeque::new();
            let mut step = current.point;
            while step != from {
                path.push_front(step);
                step = came_from[&step];
            }
            return Some(smooth_grid_route(from, path, &mut edge_passable));
        }
        expanded += 1;
        if expanded > max_expansions {
            break;
        }
        for (dir_idx, &(dx, dy)) in dirs.iter().enumerate() {
            let next = offset(current.point, dx, dy);
            if let Some([min_x, max_x, min_y, max_y]) = bounds
                && (next.x < min_x || next.x > max_x || next.y < min_y || next.y > max_y)
            {
                continue;
            }
            let next_g = current.g.saturating_add(1);
            let dir_u8 = dir_idx as u8;
            let next_turns = if current.dir == 4 || current.dir == dir_u8 {
                current.turns
            } else {
                current.turns.saturating_add(1)
            };
            if best_cost
                .get(&next)
                .is_some_and(|&prev| (next_g, next_turns) >= prev)
            {
                continue;
            }
            if !edge_passable(current.point, next) {
                continue;
            }
            best_cost.insert(next, (next_g, next_turns));
            came_from.insert(next, current.point);
            let h = heuristic(next);
            heap.push(AStarNode {
                f: next_g.saturating_add(h),
                h,
                turns: next_turns,
                g: next_g,
                dir: dir_u8,
                point: next,
            });
        }
    }
    None
}

pub fn route(world: &Sandbox, to: Point, adjacent: bool) -> Option<VecDeque<Point>> {
    if let Some(path) = civic_walk(world, to, adjacent) {
        return Some(path);
    }
    route_crossings(world.player(), to, adjacent, |a, b| {
        world.can_step_between(a, b)
    })
}

pub fn civic_walk(world: &Sandbox, to: Point, adjacent: bool) -> Option<VecDeque<Point>> {
    use worldgen::regional::CIVIC_CROSSING_REGION_GENERATOR_VERSION;
    let worldgen = world.worldgen();
    let sandbox_world::WorldSource::Region(region) = worldgen else {
        return None;
    };
    if region.version() < CIVIC_CROSSING_REGION_GENERATOR_VERSION
        || world.player_level() != 0
        || adjacent
    {
        return None;
    }
    let from = world.player();
    for district in region.urban_districts() {
        let Some(fit) = district.civic_crossing() else {
            continue;
        };
        if [
            fit.postal_sidewalk,
            fit.fieldhouse_sidewalk,
            fit.bus_boarding,
        ]
        .contains(&from)
            && [
                fit.postal_sidewalk,
                fit.fieldhouse_sidewalk,
                fit.bus_boarding,
            ]
            .contains(&to)
            && let Some(path) = route_civic_crossing(world, from, to, &fit.crossing)
        {
            return Some(path);
        }
    }
    None
}

fn civic_route_between(world: &Sandbox, from: Point, to: Point) -> Option<VecDeque<Point>> {
    let mut best: Option<VecDeque<Point>> = None;
    for padding in [8, 24] {
        let Some(candidate) = civic_route_in_rectangle(world, from, to, padding) else {
            continue;
        };
        let keep = best
            .as_ref()
            .is_none_or(|current| candidate.len() < current.len());
        if keep {
            best = Some(candidate);
        }
    }
    best
}

pub fn route_between(
    from: Point,
    to: Point,
    adjacent: bool,
    mut passable: impl FnMut(Point) -> bool,
) -> Option<VecDeque<Point>> {
    astar_grid_route(
        from,
        to,
        adjacent,
        false,
        None,
        MAX_ASTAR_EXPANSIONS,
        |_, next| passable(next),
    )
}

pub fn route_crossings(
    from: Point,
    to: Point,
    adjacent: bool,
    passable: impl FnMut(Point, Point) -> bool,
) -> Option<VecDeque<Point>> {
    astar_grid_route(
        from,
        to,
        adjacent,
        true,
        None,
        MAX_ASTAR_EXPANSIONS,
        passable,
    )
}

fn route_civic_crossing(
    world: &Sandbox,
    from: Point,
    to: Point,
    crossing: &worldgen::regional::UrbanCrossing,
) -> Option<VecDeque<Point>> {
    let mut best: Option<VecDeque<Point>> = None;
    for end in crossing.road_cells() {
        let Some(mut first) = civic_route_between(world, from, end) else {
            continue;
        };
        let Some(rest) = civic_route_between(world, end, to) else {
            continue;
        };
        first.extend(rest);
        let keep = best
            .as_ref()
            .is_none_or(|current| first.len() < current.len());
        if keep {
            best = Some(first);
        }
    }
    best
}

fn civic_route_in_rectangle(
    world: &Sandbox,
    from: Point,
    to: Point,
    padding: i32,
) -> Option<VecDeque<Point>> {
    let bounds = [
        from.x.min(to.x) - padding,
        from.x.max(to.x) + padding,
        from.y.min(to.y) - padding,
        from.y.max(to.y) + padding,
    ];
    astar_grid_route(from, to, false, false, Some(bounds), usize::MAX, |a, b| {
        world.can_step_between(a, b)
    })
}

pub fn route_in_rectangle(
    from: Point,
    to: Point,
    adjacent: bool,
    bounds: [i32; 4],
    passable: impl FnMut(Point, Point) -> bool,
) -> Option<VecDeque<Point>> {
    astar_grid_route(
        from,
        to,
        adjacent,
        false,
        Some(bounds),
        usize::MAX,
        passable,
    )
}

/// Convert a funnel-smoothed `sandbox_world::nav::router::SmoothPath2D` into a legal 4-connected
/// step queue for the protagonist (`#659` protagonist <-> NPC nav parity).
fn smooth_path_to_step_queue(
    world: &Sandbox,
    start: Point,
    smooth: &sandbox_world::nav::router::SmoothPath2D,
) -> Option<VecDeque<Point>> {
    let tiles = smooth.to_tile_points();
    if tiles.is_empty() {
        return None;
    }
    let mut out = VecDeque::new();
    let mut cur = start;
    for target in tiles {
        if target == cur {
            continue;
        }
        if manhattan(cur, target) == 1 && world.can_step_between(cur, target) {
            out.push_back(target);
            cur = target;
            continue;
        }
        // Bridge smoothed diagonal / multi-tile funnel segments along valid cardinal steps.
        let pad = 6;
        let bounds = [
            cur.x.min(target.x) - pad,
            cur.x.max(target.x) + pad,
            cur.y.min(target.y) - pad,
            cur.y.max(target.y) + pad,
        ];
        let seg = astar_grid_route(cur, target, false, true, Some(bounds), 512, |a, b| {
            world.can_step_between(a, b)
        })?;
        for step in seg {
            out.push_back(step);
            cur = step;
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Execute live `[P]` / Inspector `[Possess]` protagonist transfer onto `target_id` (`#558` Track 5):
/// - Calls `world.set_active_protagonist(target_id)` (former protagonist resumes autonomous routines).
/// - Clears transient `Expedition` buffers, bumps `view_restore_epoch`, disables follow cam.
/// - Glides camera smoothly when `< 48 m`, or rebases `render_origin` + `camera_snap = true` when `>= 48 m`.
/// - Rebinds `ExplorerCc0Player.agent_id` & `ActorSimLink` directly onto `target_id`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn possess_npc_in_client(
    commands: &mut Commands,
    expedition: &mut Expedition,
    target_id: sandbox_world::agents::AgentId,
    horizon_nav: Option<&mut HorizonNavState>,
    locomotion: Option<&mut ExplorerLocomotion>,
    follow: Option<&mut life_sim_hud::ResidentFollowCamState>,
    inventory: Option<&mut gameplay::InventoryPanel>,
    gameplay_panel: Option<&mut gameplay_panel::GameplayPanelState>,
    explorer_players: Option<
        &mut Query<(
            &mut explorer_figure::ExplorerCc0Player,
            Option<&mut unified_motion::ActorSimLink>,
        )>,
    >,
) -> Result<f32, sandbox_world::ProtagonistSwitchError> {
    let old_pt = expedition.world.player();
    // A direct switch can load a distant saved character. Use the
    // validated destination for both the camera cut and the name.
    expedition.world.set_active_protagonist(target_id)?;
    let target_pt = expedition.world.player();
    let dist_m = ((target_pt.x - old_pt.x) as f32).hypot((target_pt.y - old_pt.y) as f32);
    let target_name = expedition
        .world
        .inspected_agent_live_snapshot(target_id)
        .map(|snap| snap.display_name)
        .unwrap_or_else(|| format!("Resident #{}", target_id.0));

    // Clear all transient protagonist action/motion buffers and advance restore epoch.
    expedition.path.clear();
    expedition.stair_motion = None;
    expedition.door_transfer = None;
    expedition.shelf_reach = None;
    expedition.getting_up = None;
    expedition.plant_motion = None;
    expedition.wall_transfer = None;
    expedition.desk_draft = None;
    expedition.bread.beat = None;
    expedition.step_cooldown = 0.0;
    expedition.camera_focus = None;
    expedition.view_restore_epoch = expedition.view_restore_epoch.wrapping_add(1);

    if let Some(nav) = horizon_nav {
        nav.long_route = None;
        nav.door_reach = None;
        nav.restore_epoch = expedition.view_restore_epoch;
    }
    if let Some(loco) = locomotion {
        loco.reset();
    }
    if let Some(follow) = follow {
        follow.active = false;
        follow.initialized = false;
        follow.frame = None;
    }

    if dist_m >= POSSESS_CAMERA_SNAP_DISTANCE_M {
        let new_origin = expedition.world.player().chunk().origin();
        if expedition.render_origin != new_origin {
            expedition.render_origin = new_origin;
            expedition.origin_shifts = expedition.origin_shifts.saturating_add(1);
            for (&coord, view) in &expedition.views {
                commands
                    .entity(view.entity)
                    .insert(Transform::from_translation(ground_rel(
                        coord.origin(),
                        new_origin,
                    )));
            }
        }
        expedition.camera_snap = true;
    } else {
        expedition.camera_snap = false;
    }

    if let Some(players) = explorer_players {
        for (mut player_rig, sim_link) in players.iter_mut() {
            player_rig.agent_id = target_id;
            if let Some(mut link) = sim_link {
                link.0 = target_id;
            }
        }
    }
    if let Some(inv) = inventory {
        inv.invalidate_view();
    }
    if let Some(gp) = gameplay_panel {
        gp.active_dialogue = None;
        gp.dirty = true;
    }

    expedition.status =
        format!("Now controlling {target_name} (former protagonist is autonomous).");
    Ok(dist_m)
}

pub fn set_route(expedition: &mut Expedition, to: Point, adjacent: bool) -> bool {
    set_long_or_local_route(expedition, None, to, adjacent)
}

/// Plot a local A* path OR a continuous `2–20+ km` `Sandbox::plan_long_horizon_to` corridor
/// route (on foot OR while driving `Car`/`Rv`/`Bicycle`) with no 16k-tile cap.
pub fn set_long_or_local_route(
    expedition: &mut Expedition,
    mut nav: Option<&mut HorizonNavState>,
    to: Point,
    adjacent: bool,
) -> bool {
    let player = expedition.world.player();
    let dist = manhattan(player, to);
    if expedition.world.driving_vehicle().is_some() {
        if dist <= 96
            && !adjacent
            && let Some(local) = astar_grid_route(
                player,
                to,
                false,
                false,
                None,
                MAX_ASTAR_EXPANSIONS,
                |a, b| expedition.world.can_drive_vehicle_between(a, b),
            )
        {
            if let Some(nav) = nav {
                nav.long_route = None;
            }
            expedition.path = local;
            expedition.status = "Driving to selected destination.".into();
            return true;
        }
        if let Some(nav) = nav
            && let Some(long_route) = expedition.world.plan_long_horizon_to(to, adjacent)
        {
            let rem_m = long_route.remaining_distance_m(player);
            expedition.path.clear();
            nav.long_route = Some(long_route);
            expedition.status = format!(
                "Long-horizon driving route plotted ({}).",
                region_map_ui::format_horizon_distance(f64::from(rem_m))
            );
            return true;
        }
        expedition.status = "No drivable road route to that location.".into();
        return false;
    }
    if dist <= 140 && !adjacent && expedition.world.player_level() == 0 {
        let protagonist_id = expedition.world.active_protagonist_id();
        let smooth = expedition.world.route_actor_smooth_2d(protagonist_id, to);
        if let Some(path) = smooth_path_to_step_queue(&expedition.world, player, &smooth)
            && path.back().copied().unwrap_or(player) == to
        {
            if let Some(nav) = nav {
                nav.long_route = None;
            }
            expedition.path = path;
            expedition.status = "Moving to selected point.".into();
            return true;
        }
    }
    if dist <= 140
        && let Some(path) = route(&expedition.world, to, adjacent)
    {
        if let Some(nav) = nav {
            nav.long_route = None;
        }
        expedition.path = path;
        expedition.status = "Moving to selected point.".into();
        return true;
    }
    if let Some(nav) = nav.as_deref_mut()
        && expedition.world.player_level() == 0
        && matches!(
            expedition.world.worldgen(),
            sandbox_world::WorldSource::Region(_)
        )
        && let Some(long_route) = expedition.world.plan_long_horizon_to(to, adjacent)
    {
        let rem_m = long_route.remaining_distance_m(player);
        expedition.path.clear();
        nav.long_route = Some(long_route);
        expedition.status = format!(
            "Long-horizon route plotted ({}).",
            region_map_ui::format_horizon_distance(f64::from(rem_m))
        );
        return true;
    }
    let Some(path) = route(&expedition.world, to, adjacent) else {
        expedition.status = "No clear path to that location.".into();
        return false;
    };
    if let Some(nav) = nav {
        nav.long_route = None;
    }
    expedition.path = path;
    expedition.status = "Moving to selected point.".into();
    true
}

/// Pin a distant regional landmark (or custom waypoint) onto the Horizon Bearing Strip, `[M]`
/// Atlas overlay, and 3D Horizon Beacon, optionally plotting a continuous long-horizon route.
pub fn pin_landmark_and_route(
    expedition: &mut Expedition,
    nav: &mut HorizonNavState,
    pin: PinnedLandmark,
    plan_route: bool,
) -> bool {
    let dest = pin.arrival_portal;
    let title = pin.title.clone();
    nav.pinned_landmark = Some(pin);
    if !plan_route {
        expedition.status = format!("Pinned {title} on horizon.");
        return true;
    }
    let routed = set_long_or_local_route(expedition, Some(nav), dest, false);
    let player = expedition.world.player();
    let dist_m = nav.long_route.as_ref().map_or_else(
        || {
            if !expedition.path.is_empty() {
                expedition.path.len() as f64
            } else {
                f64::from(dest.x - player.x).hypot(f64::from(dest.y - player.y))
            }
        },
        |lr| f64::from(lr.remaining_distance_m(player)),
    );
    if routed {
        expedition.status = format!(
            "Pinned & routed to {title} ({}).",
            region_map_ui::format_horizon_distance(dist_m)
        );
    } else {
        expedition.status = format!(
            "Pinned {title} on horizon ({}; no direct route from here).",
            region_map_ui::format_horizon_distance(dist_m)
        );
    }
    routed
}

/// Clear any active pinned landmark and long-horizon corridor route.
pub fn clear_pinned_landmark(expedition: &mut Expedition, nav: &mut HorizonNavState) {
    nav.pinned_landmark = None;
    nav.long_route = None;
    expedition.status = "Cleared pinned horizon landmark.".into();
}

/// Sight along the camera's forward XZ direction (`[T]` Horizon Reticle Sighting) to lock onto,
/// pin, and route toward a distant regional landmark visible on the horizon.
pub fn sight_horizon_landmark(
    expedition: &mut Expedition,
    nav: &mut HorizonNavState,
    view_fwd_xz: Vec2,
) -> bool {
    let dir = view_fwd_xz.normalize_or_zero();
    if dir.length_squared() < 1e-4 {
        return false;
    }
    let origin = streaming::live_stream_point(&expedition.world, expedition.render_origin);
    let pin = {
        let sandbox_world::WorldSource::Region(region) = expedition.world.worldgen() else {
            return false;
        };
        region
            .sight_landmark(origin, [dir.x, dir.y], 35_000.0, 0.82)
            .or_else(|| region.sight_landmark(origin, [dir.x, dir.y], 35_000.0, 0.55))
            .map(PinnedLandmark::from_regional)
    };
    let Some(pin) = pin else {
        expedition.status = "No distant landmark in view along horizon reticle.".into();
        return false;
    };
    let _ = pin_landmark_and_route(expedition, nav, pin, true);
    true
}

fn sound_enclosure(expedition: &Expedition) -> Option<f32> {
    expedition
        .world
        .on_service_roof()
        .then_some(0.)
        .or_else(|| {
            expedition
                .world
                .shop_sound_fields()
                .map(|s| s.inside_fraction)
        })
        .or_else(|| expedition.world.clinical_inside_fraction())
        .or_else(|| expedition.world.cinema_inside_fraction())
        .or_else(|| expedition.world.works_inside_fraction())
        .or_else(|| expedition.world.mill_inside_fraction())
        .or_else(|| expedition.world.hotel_inside_fraction())
        .or_else(|| expedition.world.is_indoors().then_some(1.))
}

pub(crate) fn sound(expedition: &mut Expedition, cue: footfall_audio::Cue) {
    let inside = sound_enclosure(expedition);
    expedition
        .sounds
        .push(footfall_audio::Sound::new(cue, inside));
}

pub fn interact(expedition: &mut Expedition, point: Point) -> ActionResult {
    let loading = expedition.world.is_works_loading_action(point);
    let result = expedition.world.interact(point);
    match result {
        ActionResult::DoorOpened if !loading => sound(expedition, footfall_audio::Cue::Open),
        ActionResult::DoorClosed if !loading => sound(expedition, footfall_audio::Cue::Close),
        ActionResult::HotelCheckIn(sandbox_world::hotel_reception::CheckIn::Assigned(_)) => {
            sound(expedition, footfall_audio::Cue::BankPaper)
        }
        _ => {}
    }
    expedition.status = match result {
        ActionResult::DoorOpened if loading => "Loading shutter opened.",
        ActionResult::DoorClosed if loading => "Loading shutter closed.",
        ActionResult::DoorOccupied if loading => "Keep the loading bay clear of people and carts.",
        ActionResult::DoorOpened => "Door opened.",
        ActionResult::DoorClosed => "Door closed.",
        ActionResult::SupplyCollected => "Relay battery recovered. Follow the road to the relay.",
        ActionResult::RelayActivated => "Relay online. You can keep exploring this world.",
        ActionResult::NeedsSupply => "The relay needs a battery from the outpost.",
        ActionResult::AlreadyActive => "The relay is already online.",
        ActionResult::EmptyCache => "This cache has already been searched.",
        ActionResult::NoFeature => "There is nothing to interact with here.",
        ActionResult::OutOfReach => "Move closer to interact.",
        ActionResult::DoorLocked => "The door is locked.",
        ActionResult::DoorOccupied => "Step clear before closing the door.",
        ActionResult::HotelCheckIn(outcome) => hotel_reception::status(outcome),
    }
    .into();
    let exterior_flat_door = expedition.world.player_level() == 1
        && matches!(result, ActionResult::DoorOpened | ActionResult::DoorClosed)
        && expedition.world.active_shop_access().is_some_and(|a| {
            a.kind == worldgen::regional::ShopAccessKind::ExteriorStair
                && a.dwelling_doors()
                    .chain(a.gallery_hall_door)
                    .any(|d| d.point == point)
        });
    if !loading
        && (expedition.world.player_level() == 0 || exterior_flat_door)
        && matches!(
            result,
            ActionResult::DoorOpened
                | ActionResult::DoorClosed
                | ActionResult::SupplyCollected
                | ActionResult::RelayActivated
        )
    {
        expedition.dirty.extend([
            point.chunk(),
            offset(point, 1, 0).chunk(),
            offset(point, -1, 0).chunk(),
            offset(point, 0, 1).chunk(),
            offset(point, 0, -1).chunk(),
        ]);
    }
    result
}

fn perform_explorer_step(
    expedition: &mut Expedition,
    movement: IVec2,
    demo_active: bool,
    locomotion: Option<&mut ExplorerLocomotion>,
    diagonal: IVec2,
    seconds: f32,
    now: f64,
) -> bool {
    let IVec2 { x: dx, y: dy } = movement;
    let from = expedition.world.player();
    let exit = locomotion
        .as_ref()
        .and_then(|_| assembly_view::GettingUp::capture(expedition));
    if expedition.world.step(dx, dy) {
        let point = expedition.world.player();
        if let Some(loco) = locomotion {
            let previous = loco.passage;
            loco.passage = foot_travel::Passage::begin(
                previous,
                from,
                point,
                diagonal,
                seconds,
                expedition.step_cooldown,
                now,
            );
            if let Some(step) = loco.passage.as_mut() {
                let delay = if let Some(exit) =
                    exit.filter(|e| e.motion.contact.current_floor(&expedition.world))
                {
                    let delay = exit.follow_step(expedition);
                    step.wait_for_support(delay);
                    Some(delay)
                } else if expedition.world.generation_version()
                    >= worldgen::regional::GROUNDED_NATURE_REGION_GENERATOR_VERSION
                    && expedition.stair_motion.is_none()
                    && expedition.door_transfer.is_none()
                    && expedition.world.held_stretcher().is_none()
                    && !loco.sprint_active
                {
                    step.join_turn(previous, from)
                } else {
                    None
                };
                if let Some(delay) = delay {
                    expedition.step_cooldown = seconds + delay;
                    loco.distance_accum = 0.;
                    loco.velocity = Vec2::ZERO;
                }
                step.track(expedition);
            }
            let velocity = loco.passage.and_then(|p| p.velocity(point, now));
            expedition.world.set_protagonist_manual_vel(velocity);
        }
        // The articulated figure emits contacts on its own support clock.
        if expedition.world.generation_version()
            < worldgen::regional::GROUNDED_NATURE_REGION_GENERATOR_VERSION
        {
            let cue =
                footfall_audio::Cue::explorer_step(&expedition.world, (point.x ^ point.y) & 1 != 0);
            sound(expedition, cue);
        }
        expedition.visited.insert(point.chunk());
        if demo_active {
            expedition.distance_walked += 1;
        }
        true
    } else {
        false
    }
}

pub(crate) fn move_explorer(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    visuals: Option<Res<LaunchVisuals>>,
    region_map: Option<Res<region_map_ui::RegionMapState>>,
    mut telemetry: Option<ResMut<StreamTelemetry>>,
    mut horizon_nav: Option<ResMut<HorizonNavState>>,
    mut locomotion: Option<ResMut<ExplorerLocomotion>>,
    mut input_buffer: Option<ResMut<InputBuffer>>,
    mut camera_trauma: Option<ResMut<CameraTrauma>>,
    mut expedition: ResMut<Expedition>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.25);
    let now_secs = time.elapsed_secs_f64();
    if expedition.getting_up.is_some() {
        assembly_view::GettingUp::advance(&mut expedition, time.delta_secs());
    }
    if let Some(nav) = horizon_nav.as_deref_mut() {
        nav.sync_restore_epoch(expedition.view_restore_epoch);
    }
    let demo_active = visuals.is_some_and(|v| v.demo_active);
    let tour_active = telemetry.as_deref().is_some_and(|t| t.tour_active);
    let shift_held = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let map_open = region_map_ui::is_open(region_map.as_deref());
    let control_state = ClientControlState::evaluate(&expedition, demo_active, map_open);
    // Only an accepted passage signals motion. The saved controller
    // remains at its reserved destination, even in a mid-stride save.
    let cell = expedition.world.player();
    if let Some(step) = locomotion.as_deref_mut().and_then(|l| l.passage.as_mut()) {
        step.observe(&expedition, now_secs);
    }
    let velocity = if control_state.allows_path_movement() {
        locomotion
            .as_deref()
            .and_then(|l| l.passage)
            .and_then(|p| p.velocity(cell, now_secs))
    } else {
        None
    };
    expedition.world.set_protagonist_manual_vel(velocity);
    if !control_state.allows_path_movement()
        && !matches!(
            control_state,
            ClientControlState::StretcherDrive | ClientControlState::DrivingVehicle
        )
    {
        if let Some(loco) = locomotion.as_deref_mut() {
            loco.reset();
        }
        if !tour_active && let Some(t) = telemetry.as_deref_mut() {
            t.travel_speed_mps = 0.0;
        }
        return;
    }

    expedition.step_cooldown -= dt;
    // The destination is reserved. A rise or a planted turn has
    // to finish before the next stride can accumulate distance.
    if locomotion
        .as_ref()
        .and_then(|l| l.passage)
        .is_some_and(|p| p.preparing(cell, now_secs))
    {
        return;
    }
    if control_state == ClientControlState::DrivingVehicle {
        let intent = wasd_intent(
            keys.pressed(KeyCode::KeyW),
            keys.pressed(KeyCode::KeyS),
            keys.pressed(KeyCode::KeyA),
            keys.pressed(KeyCode::KeyD),
        );
        let driven = expedition.world.driven_vehicle();
        let drive_step_secs = drive_step_seconds(
            driven.map(|d| d.kind),
            driven.map_or(2, |d| d.speed_tiles_per_tick),
            shift_held,
        );
        let (was_moving, prev_speed) = locomotion
            .as_deref()
            .map_or((false, 0.0), |l| (l.moving, l.velocity.length()));
        if let Some(loco) = locomotion.as_deref_mut() {
            loco.advance(intent, dt, drive_step_secs);
            loco.sprint_active = false;
            loco.sprint_blend = 0.0;
            let steer_target = (f32::from(keys.pressed(KeyCode::KeyD))
                - f32::from(keys.pressed(KeyCode::KeyA)))
                * 0.65;
            let steer_alpha = 1.0 - (-dt * 12.0).exp();
            loco.vehicle_steer_rad += (steer_target - loco.vehicle_steer_rad) * steer_alpha;
        }
        let has_long_route = horizon_nav
            .as_deref()
            .is_some_and(|n| n.long_route.is_some());
        if intent == IVec2::ZERO {
            if !tour_active && (!expedition.path.is_empty() || has_long_route) {
                if let Some(t) = telemetry.as_deref_mut() {
                    t.travel_speed_mps = 1.0 / drive_step_secs;
                }
                if expedition.step_cooldown <= 0.0 {
                    let player = expedition.world.player();
                    let (next_step, used_long_route) =
                        if let Some(next) = expedition.path.pop_front() {
                            (Some(next), None)
                        } else if let Some(mut lr) =
                            horizon_nav.as_deref_mut().and_then(|n| n.long_route.take())
                        {
                            let mut next = None;
                            while let Some(cand) = expedition.world.next_corridor_step(&mut lr) {
                                if cand != player {
                                    next = Some(cand);
                                    break;
                                }
                            }
                            if next.is_none() || lr.is_finished(player) {
                                expedition.status = "Arrived at driving destination.".into();
                                (None, None)
                            } else {
                                (next, Some(lr))
                            }
                        } else {
                            (None, None)
                        };
                    if let Some(next) = next_step {
                        let dx = (next.x - player.x).clamp(-1, 1);
                        let dy = (next.y - player.y).clamp(-1, 1);
                        let remainder = expedition.step_cooldown.max(-drive_step_secs * 0.5);
                        expedition.step_cooldown = (remainder + drive_step_secs).max(0.0);
                        match expedition.world.drive_vehicle_step(dx, dy) {
                            sandbox_world::DriveStepResult::Moved { to, .. } => {
                                expedition.visited.insert(to.chunk());
                                expedition.camera_focus = None;
                                if let Some(lr) = used_long_route {
                                    if lr.is_finished(to) {
                                        expedition.status =
                                            "Arrived at driving destination.".into();
                                    } else if let Some(nav) = horizon_nav.as_deref_mut() {
                                        nav.long_route = Some(lr);
                                    }
                                }
                            }
                            sandbox_world::DriveStepResult::BlockedSurface
                            | sandbox_world::DriveStepResult::BlockedObstacle => {
                                if let Some(mut lr) = used_long_route {
                                    let cur = expedition.world.player();
                                    if expedition.world.refill_corridor_window(&mut lr, cur) {
                                        if let Some(nav) = horizon_nav.as_deref_mut() {
                                            nav.long_route = Some(lr);
                                        }
                                    } else {
                                        expedition.status = "Driving route blocked ahead.".into();
                                    }
                                } else {
                                    expedition.path.clear();
                                    expedition.status = "Driving route blocked ahead.".into();
                                }
                            }
                            sandbox_world::DriveStepResult::NotDriving
                            | sandbox_world::DriveStepResult::InvalidDirection => {}
                        }
                    } else {
                        expedition.step_cooldown = 0.0;
                    }
                }
            } else {
                expedition.step_cooldown = expedition.step_cooldown.max(0.0);
                if !tour_active && let Some(t) = telemetry.as_deref_mut() {
                    let decay = 1.0 - (-dt * 8.0).exp();
                    t.travel_speed_mps += (0.0 - t.travel_speed_mps) * decay;
                }
            }
            return;
        }
        expedition.path.clear();
        if let Some(nav) = horizon_nav.as_deref_mut() {
            nav.long_route = None;
        }
        let player = expedition.world.player();
        let prefer_x = locomotion.as_deref().is_none_or(|l| l.diagonal_prefer_x);
        let resolved = resolve_diagonal_step(player, intent, prefer_x, |a, b| {
            expedition.world.can_drive_vehicle_between(a, b)
        });
        let Some(((dx, dy), is_diag, next_prefer_x)) = resolved else {
            if let Some(loco) = locomotion.as_deref_mut() {
                loco.distance_accum = loco.distance_accum.min(0.95);
            }
            expedition.step_cooldown = expedition.step_cooldown.max(0.0);
            if !tour_active && let Some(t) = telemetry.as_deref_mut() {
                t.travel_speed_mps = 0.0;
            }
            return;
        };
        if !tour_active && let Some(t) = telemetry.as_deref_mut() {
            let speed_frac = locomotion
                .as_deref()
                .map_or(1.0, |l| l.velocity.length().clamp(0.25, 1.0));
            t.travel_speed_mps = speed_frac / drive_step_secs;
        }
        let step_cost = ExplorerLocomotion::step_cost(is_diag);
        let should_step = if let Some(loco) = locomotion.as_deref_mut() {
            if !was_moving && prev_speed < 0.05 && expedition.step_cooldown <= 0.0 {
                loco.distance_accum += step_cost;
            }
            if loco.consume_step(step_cost) {
                loco.diagonal_prefer_x = next_prefer_x;
                expedition.step_cooldown = ((step_cost - loco.distance_accum).max(0.0)
                    * drive_step_secs)
                    .clamp(0.001, drive_step_secs);
                true
            } else {
                expedition.step_cooldown = expedition.step_cooldown.max(0.0);
                false
            }
        } else if expedition.step_cooldown <= 0.0 {
            let step_dur = drive_step_secs * step_cost;
            let remainder = expedition.step_cooldown.max(-step_dur * 0.5);
            expedition.step_cooldown = (remainder + step_dur).max(0.0);
            true
        } else {
            false
        };
        if should_step {
            match expedition.world.drive_vehicle_step(dx, dy) {
                sandbox_world::DriveStepResult::Moved { to, .. } => {
                    expedition.visited.insert(to.chunk());
                    expedition.camera_focus = None;
                }
                sandbox_world::DriveStepResult::BlockedSurface => {
                    expedition.status =
                        "Stay on roads, bridges, or parking aprons while driving.".into();
                }
                sandbox_world::DriveStepResult::BlockedObstacle => {
                    expedition.status = "The street ahead is blocked.".into();
                }
                sandbox_world::DriveStepResult::NotDriving
                | sandbox_world::DriveStepResult::InvalidDirection => {}
            }
        }
        return;
    }
    if control_state == ClientControlState::StretcherDrive {
        if let Some(loco) = locomotion.as_deref_mut() {
            loco.reset();
        }
        if !tour_active && let Some(t) = telemetry.as_deref_mut() {
            t.travel_speed_mps = 0.0;
        }
        if expedition.step_cooldown > 0.0 {
            return;
        }
        expedition.step_cooldown = 0.0;
        if keys.pressed(KeyCode::KeyW) {
            stretcher::drive(&mut expedition, true);
        } else if keys.pressed(KeyCode::KeyS) {
            stretcher::drive(&mut expedition, false);
        }
        return;
    }

    let intent = if control_state.allows_manual_movement() {
        wasd_intent(
            keys.pressed(KeyCode::KeyW),
            keys.pressed(KeyCode::KeyS),
            keys.pressed(KeyCode::KeyA),
            keys.pressed(KeyCode::KeyD),
        )
    } else {
        IVec2::ZERO
    };

    let has_long_route = horizon_nav
        .as_deref()
        .is_some_and(|n| n.long_route.is_some());
    let auto_walking = intent == IVec2::ZERO && (!expedition.path.is_empty() || has_long_route);
    let can_sprint = shift_held
        && (intent != IVec2::ZERO || auto_walking)
        && expedition.world.player_bed_rest().is_none()
        && expedition.world.player_home_activity().is_none();
    let base_step_secs = explorer_step_seconds(can_sprint, expedition.world.is_indoors());
    let step_secs = if tour_active && auto_walking {
        base_step_secs.max(1.0 / expedition_tour::FOOT_MAX_SPEED_MPS)
    } else {
        base_step_secs
    };

    let starting = locomotion.as_deref().is_some_and(|l| !l.moving);
    if let Some(loco) = locomotion.as_deref_mut() {
        loco.advance(intent, dt, step_secs);
        loco.sprint_active = can_sprint;
        let sprint_target = if can_sprint { 1.0 } else { 0.0 };
        let sprint_alpha = 1.0 - (-dt * 10.0).exp();
        loco.sprint_blend += (sprint_target - loco.sprint_blend) * sprint_alpha;
        loco.vehicle_steer_rad *= 1.0 - (-dt * 12.0).exp();
    }

    // Honor longer external cooldowns (stretcher push, demo pause).
    if expedition.step_cooldown > step_secs + 0.02 {
        if let Some(loco) = locomotion.as_deref_mut() {
            loco.distance_accum = loco.distance_accum.min(0.95);
        }
        return;
    }

    let protagonist_id = expedition.world.active_protagonist_id();
    let player = expedition.world.player();
    if intent != IVec2::ZERO {
        expedition.path.clear();
        if let Some(nav) = horizon_nav.as_deref_mut() {
            nav.long_route = None;
        }
        let prefer_x = locomotion.as_deref().is_none_or(|l| l.diagonal_prefer_x);
        let outdoor_ground = expedition.world.player_level() == 0 && !expedition.world.is_indoors();
        let resolved = resolve_diagonal_step(player, intent, prefer_x, |a, b| {
            expedition.world.can_step_between(a, b)
                && (!outdoor_ground
                    || expedition
                        .world
                        .actor_step_cost(protagonist_id, a, b, b)
                        .is_some())
        });
        let Some(((dx, dy), is_diag, next_prefer_x)) = resolved else {
            if let Some(loco) = locomotion.as_deref_mut() {
                loco.distance_accum = loco.distance_accum.min(0.95);
            }
            expedition.step_cooldown = expedition.step_cooldown.max(0.0);
            if !tour_active && let Some(t) = telemetry.as_deref_mut() {
                t.travel_speed_mps = 0.0;
            }
            return;
        };
        if !tour_active && let Some(t) = telemetry.as_deref_mut() {
            t.travel_speed_mps = 1.0 / step_secs;
        }
        let step_cost = ExplorerLocomotion::step_cost(is_diag);
        let should_step = if let Some(loco) = locomotion.as_deref_mut() {
            // A tap takes one legal step immediately. Subsequent steps
            // consume integrated travel, even when holding a diagonal.
            if starting && expedition.step_cooldown <= 0. {
                loco.distance_accum += step_cost;
            }
            if loco.consume_step(step_cost) {
                loco.diagonal_prefer_x = next_prefer_x;
                expedition.step_cooldown = ((step_cost - loco.distance_accum).max(0.0) * step_secs)
                    .clamp(0.001, step_secs);
                true
            } else {
                expedition.step_cooldown = expedition.step_cooldown.max(0.0);
                false
            }
        } else if expedition.step_cooldown <= 0.0 {
            let step_dur = step_secs * step_cost;
            let remainder = expedition.step_cooldown.max(-step_dur * 0.5);
            expedition.step_cooldown = (remainder + step_dur).max(0.0);
            true
        } else {
            false
        };
        let diagonal = if should_step
            && is_diag
            && can_round_corner(
                &expedition.world,
                player,
                offset(player, dx, dy),
                offset(player, intent.x, intent.y),
            ) {
            intent
        } else {
            IVec2::ZERO
        };
        if should_step
            && perform_explorer_step(
                &mut expedition,
                IVec2::new(dx, dy),
                demo_active,
                locomotion.as_deref_mut(),
                diagonal,
                step_secs * step_cost,
                now_secs,
            )
            && control_state.allows_world_interact()
        {
            try_flush_buffered_world_actions(
                &mut expedition,
                horizon_nav.as_deref_mut(),
                input_buffer.as_deref_mut(),
                camera_trauma.as_deref_mut(),
                locomotion.as_mut().and_then(|l| l.passage.as_mut()),
                now_secs,
            );
        }
        return;
    }

    if expedition.step_cooldown > 0.0 {
        return;
    }
    let (movement, used_long_route) = if let Some(step) = expedition.visit.step.take() {
        expedition.path.clear();
        if let Some(nav) = horizon_nav.as_deref_mut() {
            nav.long_route = None;
        }
        (Some(step), None)
    } else if let Some(next) = expedition.path.pop_front() {
        (Some((next.x - player.x, next.y - player.y)), None)
    } else if let Some(mut lr) = horizon_nav.as_deref_mut().and_then(|n| n.long_route.take()) {
        let mut next = None;
        while let Some(cand) = expedition.world.next_corridor_step(&mut lr) {
            if cand != player {
                next = Some(cand);
                break;
            }
        }
        if let Some(step_pt) = next {
            (
                Some((
                    (step_pt.x - player.x).clamp(-1, 1),
                    (step_pt.y - player.y).clamp(-1, 1),
                )),
                Some(lr),
            )
        } else {
            expedition.status = "Arrived at destination.".into();
            (None, None)
        }
    } else {
        (None, None)
    };
    if let Some((dx, dy)) = movement {
        if !tour_active && let Some(t) = telemetry.as_deref_mut() {
            t.travel_speed_mps = 1.0 / step_secs;
        }
        let remainder = expedition.step_cooldown.max(-dt.min(step_secs * 0.5));
        expedition.step_cooldown = (remainder + step_secs).max(0.0);
        if perform_explorer_step(
            &mut expedition,
            IVec2::new(dx, dy),
            demo_active,
            locomotion.as_deref_mut(),
            IVec2::ZERO,
            step_secs,
            now_secs,
        ) {
            if let Some(lr) = used_long_route {
                if lr.is_finished(expedition.world.player()) {
                    expedition.status = "Arrived at destination.".into();
                } else if let Some(nav) = horizon_nav.as_deref_mut() {
                    nav.long_route = Some(lr);
                }
            }
            if control_state.allows_world_interact() {
                try_flush_buffered_world_actions(
                    &mut expedition,
                    horizon_nav.as_deref_mut(),
                    input_buffer.as_deref_mut(),
                    camera_trauma.as_deref_mut(),
                    locomotion.as_mut().and_then(|l| l.passage.as_mut()),
                    now_secs,
                );
            }
        } else if let Some(mut lr) = used_long_route {
            let cur = expedition.world.player();
            if expedition.world.refill_corridor_window(&mut lr, cur) {
                if let Some(nav) = horizon_nav.as_deref_mut() {
                    nav.long_route = Some(lr);
                }
            } else {
                expedition.status = "The long-horizon route is blocked.".into();
            }
        } else if !expedition.path.is_empty() {
            expedition.path.clear();
            expedition.status = "The route is blocked.".into();
        }
    } else {
        expedition.step_cooldown = 0.0;
        if !tour_active && let Some(t) = telemetry.as_deref_mut() {
            t.travel_speed_mps = 0.0;
        }
    }
}

pub fn regional_exploration(expedition: &Expedition, objective_distance: u32) -> bool {
    expedition.ordinary_play && expedition.world.atlas().is_some() && objective_distance > 192
}

pub fn resident_zoom(player: Point, focus: Vec3, requested: f32) -> f32 {
    let at = ground(player);
    let away = (focus - at).xz().length();
    if away > 18.0 {
        requested.max(STANDARD_ZOOM)
    } else {
        requested
    }
}

pub fn camera_subject(expedition: &Expedition, player: Vec3) -> Vec3 {
    let focus = expedition.camera_focus.unwrap_or(player);
    if expedition.studio_camera_offset.is_some() {
        focus
    } else {
        focus.clamp(player - Vec3::splat(8.0), player + Vec3::splat(8.0))
    }
}

pub fn follow_explorer(
    mut expedition: ResMut<Expedition>,
    time: Res<Time>,
    window: Query<&Window, With<PrimaryWindow>>,
    visuals: Option<Res<LaunchVisuals>>,
    motion_override: Option<Res<ExplorerMotionOverride>>,
    mut feel: CameraFeelParams,
    mut player: Query<
        (
            &mut Transform,
            Option<&mut Visibility>,
            Option<&explorer_figure::PlayerCc0Pose>,
        ),
        ExplorerOnly,
    >,
    mut camera: Query<(&mut Transform, &mut Projection), CameraOnly>,
    mut shadow_cascades: Query<&mut CascadeShadowConfig, With<DirectionalLight>>,
    mut beacon: Query<
        (&mut Transform, &mut Visibility),
        (
            With<ObjectiveBeacon>,
            Without<PinnedHorizonBeacon3d>,
            Without<ExplorerView>,
            Without<Camera3d>,
            Without<IndustryActor>,
        ),
    >,
    mut horizon_beacon: Query<
        (&mut Transform, &mut Visibility),
        (
            With<PinnedHorizonBeacon3d>,
            Without<ObjectiveBeacon>,
            Without<ExplorerView>,
            Without<Camera3d>,
            Without<IndustryActor>,
        ),
    >,
    mut parts: Query<(&IndustryActor, &mut Visibility), IndustryParts>,
    mut prev_origin: Local<Option<Point>>,
    mut shop_view: Local<shop_encounter::walk::Cache>,
    mut prev_shake: Local<(Vec3, f32)>,
    mut contact_cache: Local<sandbox_world::site_cast_sim::CrowdGroundingScratch>,
) {
    let visuals = visuals.as_deref().copied().unwrap_or_default();
    let offset = ground(expedition.render_origin);
    let origin_shift = prev_origin
        .replace(expedition.render_origin)
        .filter(|&prev| prev != expedition.render_origin)
        .map_or(Vec3::ZERO, |prev| {
            ground_rel(prev, expedition.render_origin)
        });
    let origin_rebased = origin_shift != Vec3::ZERO;
    if let Some(nav) = feel.horizon_nav.as_deref_mut() {
        nav.sync_restore_epoch(expedition.view_restore_epoch);
        if let Some(dr) = nav.door_reach.as_mut()
            && dr.advance(time.delta_secs())
        {
            nav.door_reach = None;
        }
    }
    let smooth_vehicle = if let Some(av) = feel.active_vehicle.as_deref_mut() {
        av.step_for_frame(
            &expedition,
            feel.horizon_nav.as_deref(),
            time.delta_secs(),
            time.elapsed_secs_f64(),
        )
    } else {
        None
    };
    let ride = vehicle_rider_position_with_smooth(
        feel.active_vehicle.as_deref(),
        &expedition.world,
        expedition.render_origin,
    );
    let door = expedition.door_transfer.as_mut().map(|transfer| {
        let done = transfer.advance(time.delta_secs());
        (transfer.position() - offset, done)
    });
    let on_foot = door.is_none() && ride.is_none();
    let stairs = if on_foot && expedition.stair_motion.is_some() {
        let approach = player.single().ok().and_then(|(tf, ..)| {
            let pace = motion_override.as_deref().and_then(|m| m.smooth_walk_mps);
            (!expedition.camera_snap || (origin_rebased && pace.is_some()))
                .then_some((tf.translation + origin_shift, pace.unwrap_or(1.68)))
        });
        assembly_view::stairwell::advance(&mut expedition, time.delta_secs(), approach)
    } else {
        None
    };
    let crossing = assembly_view::stairwell::crossing(&expedition);
    let walking = on_foot && stairs.is_none();
    let landed = stairs.is_some() && expedition.stair_motion.is_none();
    let desired = door
        .map(|(position, _)| position)
        .or(ride)
        .or(stairs)
        .unwrap_or_else(|| explorer_position(&expedition.world) - offset);
    let fixed_photo =
        expedition.studio_camera_offset.is_some() && expedition.camera_focus.is_some();
    let smooth_walk_rebase = origin_rebased
        && walking
        && motion_override
            .as_deref()
            .is_some_and(|m| m.smooth_walk_mps.is_some());
    let amount = if expedition.camera_snap && !smooth_walk_rebase {
        1.0
    } else {
        1.0 - (-time.delta_secs() * 14.5).exp()
    };
    let discrete_walk = walking
        && motion_override
            .as_deref()
            .is_none_or(|m| m.smooth_walk_mps.is_none());
    let cam_amount = if expedition.camera_snap && !smooth_walk_rebase {
        1.0
    } else if discrete_walk {
        1.0 - (-time.delta_secs() * 3.6).exp()
    } else {
        1.0 - (-time.delta_secs() * 6.8).exp()
    };
    if let Ok((mut transform, visibility, _)) = player.single_mut() {
        if let Some(mut visibility) = visibility {
            visibility.set_if_neq(Visibility::Inherited);
        }
        let previous = transform.translation + origin_shift;
        let seat_delta = motion_override
            .as_deref()
            .map(|m| m.seated_pose.map_or(m.standing_offset, |(_, off)| off))
            .unwrap_or(Vec3::ZERO);
        let mut smooth_target = desired + seat_delta;
        if walking
            && let Some(mo) = motion_override.as_deref()
            && let Some(next_tile) = mo.lookahead_tile
        {
            let cur_tile = expedition.world.player();
            if manhattan(cur_tile, next_tile) == 1
                && expedition.world.can_step_between(cur_tile, next_tile)
            {
                let next_local = ground(next_tile) - offset;
                let prev_to_cur = (desired - previous).xz();
                let cur_to_next = (next_local - desired).xz();
                let turning = prev_to_cur.length_squared() > 0.01
                    && cur_to_next.length_squared() > 0.01
                    && prev_to_cur
                        .normalize_or_zero()
                        .dot(cur_to_next.normalize_or_zero())
                        < 0.5;
                if turning {
                    let prev_tile = render_cell(expedition.render_origin, previous);
                    if can_round_corner(&expedition.world, prev_tile, cur_tile, next_tile) {
                        smooth_target.x += (next_local.x - desired.x) * 0.28;
                        smooth_target.z += (next_local.z - desired.z) * 0.28;
                    }
                }
            }
        }
        let mut next_xz_target = smooth_target.xz();
        let free_walk = walking
            && seat_delta == Vec3::ZERO
            && motion_override
                .as_deref()
                .is_none_or(|m| m.seated_pose.is_none());
        if free_walk {
            let prev_tile = render_cell(expedition.render_origin, previous);
            let cur_tile = expedition.world.player();
            if let Some(pivot) = blocked_corner_pivot(&expedition.world, prev_tile, cur_tile) {
                let pivot_local = (ground(pivot) - offset).xz();
                if previous.xz().distance(pivot_local) > 0.14 {
                    next_xz_target = pivot_local;
                }
            }
        }
        let target_v3 = Vec3::new(next_xz_target.x, smooth_target.y, next_xz_target.y);
        let mut moved = if fixed_photo || !walking {
            desired
        } else if expedition.camera_snap && !smooth_walk_rebase {
            smooth_target
        } else if walking
            && let Some(mps) = motion_override.as_deref().and_then(|m| m.smooth_walk_mps)
        {
            let diff = target_v3 - previous;
            let horiz = diff.xz().length();
            if horiz > 3.5 || diff.y.abs() > 1.8 {
                smooth_target
            } else {
                let step = (mps.max(0.35) * time.delta_secs()).min(horiz);
                let xz = if horiz > 1e-4 {
                    previous.xz() + diff.xz() * (step / horiz)
                } else {
                    target_v3.xz()
                };
                let ny = previous.y + (smooth_target.y - previous.y) * amount;
                Vec3::new(xz.x, ny, xz.y)
            }
        } else if free_walk
            && next_xz_target == desired.xz()
            && let Some(travel) = feel
                .locomotion
                .as_deref()
                .and_then(|l| l.passage)
                .and_then(|p| p.visual_offset(expedition.world.player(), time.elapsed_secs_f64()))
        {
            let at = next_xz_target + travel;
            Vec3::new(
                at.x,
                previous.y + (smooth_target.y - previous.y) * amount,
                at.y,
            )
        } else {
            previous.lerp(target_v3, amount)
        };
        if free_walk && !(expedition.camera_snap && !smooth_walk_rebase) {
            let clamped = clamp_walk_xz(
                &expedition.world,
                expedition.render_origin,
                moved.xz(),
                0.24,
            );
            moved.x = clamped.x;
            moved.z = clamped.y;
        }
        transform.translation = moved;
        if walking
            && expedition.world.player_level() == 0
            && !expedition.world.is_indoors()
            && [previous, transform.translation].into_iter().any(|at| {
                terrain_active(&expedition.world, render_cell(expedition.render_origin, at))
            })
            && subway::elevation(&expedition.world).is_none()
        {
            // The camera and the stride need the same datum under the
            // root, including bare ground, finished decks and raised tiles.
            transform.translation.y = crate::character_cast::contact::surface(
                &expedition,
                &mut contact_cache,
                transform.translation.xz(),
            )
            .0;
        }
        if let Some(rot) = visuals.tour_rotation {
            transform.rotation = transform.rotation.slerp(rot, amount);
        } else if visuals.is_industry {
            let facing = visuals.industry_vehicle_facing;
            transform.rotation = facing.unwrap_or(Quat::IDENTITY);
            for (role, mut visibility) in &mut parts {
                let visible = matches!(role, IndustryActor::Vehicle) == facing.is_some();
                visibility.set_if_neq(if visible {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        }
    }
    if let Some(pending) = feel.room_aim.as_deref_mut() {
        pending.roll = None;
    }
    let mut cam_pos_world = desired;
    if let Ok((mut transform, mut projection)) = camera.single_mut() {
        // Always anchor the orthographic camera onto the smoothly interpolated explorer
        // translation while walking (not only under `smooth_walk_mps`), eliminating the
        // 10-14 px per-tile sawtooth recoil whenever the logical tile snaps forward.
        let cam_anchor = if walking && let Ok((ptf, ..)) = player.single() {
            ptf.translation
        } else {
            desired
        };
        let orbiting = expedition.camera_orbit_deg.abs() > 0.01;
        if orbiting
            && expedition
                .views
                .contains_key(&expedition.world.player().chunk())
        {
            expedition.camera_orbit_elapsed += time.delta_secs();
        }
        let reduce_motion = feel
            .accessibility
            .as_deref()
            .is_some_and(|a| a.reduce_motion);
        let (shake_local_offset, shake_roll) = if let Some(trauma) = feel.trauma.as_deref_mut() {
            trauma.step(time.delta_secs());
            if fixed_photo || orbiting {
                (Vec3::ZERO, 0.0)
            } else {
                trauma.sample_with_accessibility(feel.accessibility.as_deref())
            }
        } else {
            (Vec3::ZERO, 0.0)
        };
        let base_translation = transform.translation - prev_shake.0 + origin_shift;
        let base_rotation = if prev_shake.1.abs() > 1e-6 {
            transform.rotation * Quat::from_rotation_z(-prev_shake.1)
        } else {
            transform.rotation
        };
        if !expedition.is_archviz() || !walking {
            *shop_view = None;
        }
        if expedition.is_archviz() {
            let aisle = if walking {
                shop_encounter::walk::pose(&expedition, cam_anchor, &mut shop_view)
            } else {
                None
            };
            let civic_pose = if aisle.is_none() && feel.civic_circle.as_deref().is_some_and(|c| c.0)
            {
                civic_group_circle_archviz_pose(&expedition)
            } else {
                None
            };
            let street = if walking
                && !fixed_photo
                && aisle.is_none()
                && civic_pose.is_none()
                && expedition.proc_interior.is_none()
                && expedition.castle_focus.is_none()
            {
                assembly_view::non_grid::camera::passage::street(&expedition)
            } else {
                None
            };
            let room = if (walking || crossing.is_some() || landed)
                && !fixed_photo
                && aisle.is_none()
                && civic_pose.is_none()
                && street.is_none()
                && ride.is_none()
            {
                let previous = (!expedition.camera_snap && !reduce_motion)
                    .then(|| (base_translation, archviz_smooth_factor(time.delta_secs())));
                let actor = player.single().ok().and_then(|(_, _, pose)| pose);
                if let Some(flight) = crossing {
                    room_camera::crossing(&expedition, flight, cam_anchor)
                } else {
                    room_camera::occupied(&expedition, cam_anchor, previous, actor)
                }
            } else {
                None
            };
            let frame_town = on_foot
                && !fixed_photo
                && aisle.is_none()
                && civic_pose.is_none()
                && street.is_none()
                && room_camera::follows_town_user(&expedition);
            if (room.is_some() || frame_town)
                && let Some(pending) = feel.room_aim.as_deref_mut()
            {
                pending.roll = Some(shake_roll);
            }
            let mut pose = aisle.or(civic_pose).or(street).or(room).unwrap_or_else(|| {
                archviz_camera_pose_with_vehicle_heading(
                    &expedition,
                    cam_anchor,
                    smooth_vehicle.map(|v| v.heading_rad),
                )
            });
            // Chassis motion has already been damped in ActiveVehicleSmoothPose.
            // A second world-space lerp trails by metres at speed and cuts through
            // corners even when both endpoints passed the obstruction sweep.
            let sedan_center = smooth_vehicle
                .filter(|v| {
                    v.kind == assembly_view::parking::DrivenVisualKind::Car
                        && expedition.world.driven_vehicle().is_some()
                })
                .map(|v| v.smooth_pose.translation);
            // Pull ArchViz lens forward or slide laterally (±12°) around walls, trees & planters.
            if !fixed_photo
                && aisle.is_none()
                && civic_pose.is_none()
                && street.is_none()
                && room.is_none()
                && (!expedition.force_exterior || sedan_center.is_some())
                && expedition.proc_interior.is_none()
                && expedition.castle_focus.is_none()
            {
                let subject = sedan_center.unwrap_or(cam_anchor);
                let cleared_eye =
                    archviz_camera_occlusion_clear(&expedition, subject, pose.translation);
                let old_arm_xz = (pose.translation - subject).xz();
                let new_arm_xz = (cleared_eye - subject).xz();
                if old_arm_xz.length_squared() > 0.04 && new_arm_xz.length_squared() > 0.04 {
                    let old_yaw = old_arm_xz.x.atan2(old_arm_xz.y);
                    let new_yaw = new_arm_xz.x.atan2(new_arm_xz.y);
                    let delta_yaw = (new_yaw - old_yaw + std::f32::consts::PI)
                        .rem_euclid(std::f32::consts::TAU)
                        - std::f32::consts::PI;
                    if delta_yaw.abs() > 0.01 {
                        pose.rotation = Quat::from_rotation_y(delta_yaw) * pose.rotation;
                    }
                }
                pose.translation = cleared_eye;
                if let Some(center) = sedan_center {
                    // A pedestrian-height compressed arm would enter the rear
                    // glass. Rise above the roof and keep the road in sight.
                    let compression =
                        (1.0 - new_arm_xz.length() / old_arm_xz.length().max(0.1)).clamp(0.0, 1.0);
                    pose.translation.y =
                        pose.translation.y.max(center.y + 2.72 + 0.95 * compression);
                    if compression > 0.001 && expedition.archviz_pitch_deg.abs() <= 0.01 {
                        let direction = pose.forward().xz().normalize_or_zero();
                        let focus = center
                            + Vec3::new(direction.x * compression, 1.48, direction.y * compression);
                        pose.look_at(focus, Vec3::Y);
                    }
                }
                if !expedition.world.is_indoors()
                    && expedition.world.player_level() == 0
                    && let sandbox_world::WorldSource::Region(region) = expedition.world.worldgen()
                    && (region.features().pcg_v2 || region.features().geology_v3)
                {
                    let eye_ground_y = rendered_walkable_surface_y(
                        &expedition.world,
                        expedition.render_origin,
                        pose.translation.x,
                        pose.translation.z,
                    );
                    pose.translation.y = pose.translation.y.max(eye_ground_y + 1.05);
                }
            }
            let archviz_smooth = if reduce_motion {
                1.0
            } else {
                archviz_smooth_factor(time.delta_secs())
            };
            // Under deterministic `--capture-fixed`, smooth orbit, aisle view, or `reduce_motion`,
            // apply the exact pose directly so orbit motion has zero lag jitter and reduce-motion cuts cleanly.
            let eased_eye = base_translation.lerp(pose.translation, archviz_smooth);
            let direct_pose = fixed_photo
                || sedan_center.is_some()
                || expedition.camera_snap
                || orbiting
                || aisle.is_some()
                || street.is_some()
                || room.is_some()
                || reduce_motion
                || !assembly_view::non_grid::camera::passage::permits_blend(&expedition, eased_eye);
            let next_pos = if direct_pose {
                pose.translation
            } else {
                eased_eye
            };
            let next_rot = if direct_pose || base_rotation.dot(pose.rotation).abs() >= 0.999999 {
                pose.rotation
            } else {
                base_rotation.slerp(pose.rotation, archviz_smooth)
            };
            let shake_world = next_rot * shake_local_offset;
            transform.translation = next_pos + shake_world;
            transform.rotation = if shake_roll.abs() > 1e-6 {
                next_rot * Quat::from_rotation_z(shake_roll)
            } else {
                next_rot
            };
            *prev_shake = (shake_world, shake_roll);
            if let Some(iso) = feel.iso_feel.as_deref_mut() {
                iso.snap(cam_anchor.xz());
            }
            let desired_fov = expedition.archviz_fov_deg.clamp(20.0, 90.0).to_radians();
            match &mut *projection {
                Projection::Perspective(persp) => {
                    if (persp.fov - desired_fov).abs() > 1e-4 {
                        persp.fov = desired_fov;
                    }
                    persp.near = 0.20;
                    persp.far = 16_000.0;
                }
                other => {
                    *other = Projection::Perspective(PerspectiveProjection {
                        fov: desired_fov,
                        near: 0.20,
                        far: 16_000.0,
                        ..default()
                    });
                }
            }
            let next_cascades = perspective_shadow_cascade_config();
            for mut cascades in &mut shadow_cascades {
                if cascades.bounds != next_cascades.bounds
                    || (cascades.minimum_distance - next_cascades.minimum_distance).abs() > 1e-4
                {
                    *cascades = next_cascades.clone();
                }
            }
            let hide_radius = archviz_avatar_hide_radius(&expedition, fixed_photo);
            if let Ok((ptf, Some(mut pvis), actor)) = player.single_mut() {
                let mut position = ptf.translation;
                let mut hide_radius = hide_radius;
                if room.is_some() {
                    position += actor.map_or(Vec3::ZERO, |p| p.root_offset);
                    hide_radius = hide_radius.min(0.62);
                }
                let d_xz = (position.xz() - transform.translation.xz()).length();
                if d_xz < hide_radius {
                    pvis.set_if_neq(Visibility::Hidden);
                }
            }
        } else if feel
            .editorial_hook
            .as_deref()
            .is_some_and(|h| h.plan_mode_active)
        {
            if expedition.proc_interior.is_some()
                && let Ok((_, Some(mut pvis), _)) = player.single_mut()
            {
                pvis.set_if_neq(Visibility::Hidden);
            }
            let subject = camera_subject(&expedition, cam_anchor);
            let aspect = window
                .single()
                .map_or(1.6, |window| window.width() / window.height().max(1.0));
            let plan_pose = compute_active_plan_camera_pose(&expedition, subject, aspect);
            if let Some(iso) = feel.iso_feel.as_deref_mut() {
                iso.snap(subject.xz());
            }
            let shake_world = plan_pose.transform.rotation * shake_local_offset;
            transform.translation = plan_pose.transform.translation + shake_world;
            transform.rotation = if shake_roll.abs() > 1e-6 {
                plan_pose.transform.rotation * Quat::from_rotation_z(shake_roll)
            } else {
                plan_pose.transform.rotation
            };
            *prev_shake = (shake_world, shake_roll);
            expedition.camera_scale = plan_pose.ortho_scale;
            match &mut *projection {
                Projection::Orthographic(ortho) => {
                    ortho.scale = plan_pose.ortho_scale;
                    ortho.near = plan_pose.near;
                    ortho.far = plan_pose.far;
                }
                other => {
                    *other = Projection::Orthographic(OrthographicProjection {
                        scaling_mode: ScalingMode::FixedVertical {
                            viewport_height: VIEW_HEIGHT,
                        },
                        scale: plan_pose.ortho_scale,
                        near: plan_pose.near,
                        far: plan_pose.far,
                        ..OrthographicProjection::default_3d()
                    });
                }
            }
            let next_cascades =
                orthographic_shadow_cascades(plan_pose.ortho_scale, &plan_pose.transform, subject);
            for mut cascades in &mut shadow_cascades {
                if cascades.bounds != next_cascades.bounds
                    || (cascades.minimum_distance - next_cascades.minimum_distance).abs() > 1e-4
                {
                    *cascades = next_cascades.clone();
                }
            }
        } else {
            if expedition.proc_interior.is_some()
                && let Ok((_, Some(mut pvis), _)) = player.single_mut()
            {
                pvis.set_if_neq(Visibility::Hidden);
            }
            let geo_ortho = matches!(
                expedition.world.worldgen(),
                sandbox_world::WorldSource::Region(r) if r.features().geology_v3
            );
            let subject = camera_subject(&expedition, cam_anchor);
            let view_offset = expedition.view_offset();
            let base_pose = camera_pose(subject, expedition.world.player_level(), view_offset);
            if !matches!(*projection, Projection::Orthographic(_)) {
                let cam_dist = (base_pose.translation - subject).length();
                let (near, far) = ortho_near_far(geo_ortho, cam_dist, expedition.zoom);
                *projection = Projection::Orthographic(OrthographicProjection {
                    scaling_mode: ScalingMode::FixedVertical {
                        viewport_height: VIEW_HEIGHT,
                    },
                    scale: expedition.zoom,
                    near,
                    far,
                    ..OrthographicProjection::default_3d()
                });
            }
            let focus = if let Some(iso) = feel.iso_feel.as_deref_mut() {
                iso.rebase(origin_shift.xz());
                let live_iso_follow = (walking || ride.is_some())
                    && !fixed_photo
                    && !orbiting
                    && !expedition.camera_snap
                    && expedition.camera_focus.is_none()
                    && expedition.studio_camera_offset.is_none();
                if live_iso_follow {
                    iso.step(
                        subject,
                        base_pose.right().xz(),
                        base_pose.up().xz(),
                        expedition.camera_scale,
                        time.delta_secs(),
                        reduce_motion,
                    )
                } else {
                    iso.snap(subject.xz());
                    subject
                }
            } else {
                subject
            };
            let pose = camera_pose(focus, expedition.world.player_level(), view_offset);
            let direct_iso = fixed_photo || orbiting || reduce_motion;
            let next_pos = if direct_iso {
                pose.translation
            } else {
                base_translation.lerp(pose.translation, cam_amount)
            };
            let next_rot = if direct_iso
                || expedition.camera_snap
                || base_rotation.dot(pose.rotation).abs() >= 0.999999
            {
                pose.rotation
            } else {
                base_rotation.slerp(pose.rotation, cam_amount)
            };
            let shake_world = next_rot * shake_local_offset;
            transform.translation = next_pos + shake_world;
            transform.rotation = if shake_roll.abs() > 1e-6 {
                next_rot * Quat::from_rotation_z(shake_roll)
            } else {
                next_rot
            };
            *prev_shake = (shake_world, shake_roll);
            if let Projection::Orthographic(ortho) = &mut *projection {
                let aspect = window
                    .single()
                    .map_or(1.6, |window| window.width() / window.height().max(1.0));
                let pitch = transform.back().y;
                let half_diagonal =
                    VIEW_HEIGHT * 0.5 * (aspect * aspect + 1.0 / (pitch * pitch)).sqrt();
                let radius = if expedition.zoom > 3.0 {
                    if fixed_photo && expedition.hotel_camera {
                        66.
                    } else {
                        220.
                    }
                } else {
                    (STREAM_RADIUS * CHUNK_SIZE - 7) as f32
                };
                let desired_scale = expedition.zoom.min(radius / half_diagonal);
                if fixed_photo || reduce_motion {
                    expedition.camera_scale = desired_scale;
                } else {
                    expedition.camera_scale +=
                        (desired_scale - expedition.camera_scale) * cam_amount;
                }
                ortho.scale = expedition.camera_scale.min(radius / half_diagonal);
                let cam_distance = (pose.translation - focus).length();
                let (near, far) = ortho_near_far(geo_ortho, cam_distance, ortho.scale);
                ortho.near = near;
                ortho.far = far;
                let next_cascades = orthographic_shadow_cascades(ortho.scale, &transform, focus);
                for mut cascades in &mut shadow_cascades {
                    if cascades.bounds != next_cascades.bounds
                        || (cascades.minimum_distance - next_cascades.minimum_distance).abs() > 1e-4
                    {
                        *cascades = next_cascades.clone();
                    }
                }
            }
        }
        cam_pos_world = transform.translation;
    }
    if let Ok((mut transform, mut visibility)) = beacon.single_mut() {
        let objective = target(&expedition.world);
        *visibility = if expedition.world.player_level() == 0
            && expedition.survey_label.is_none()
            && !regional_exploration(&expedition, manhattan(expedition.world.player(), objective))
        {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        let pulse = (time.elapsed_secs() * 3.0).sin();
        let elevation = terrain_y(&expedition.world, objective, 0., 0.);
        transform.translation = ground_rel(objective, expedition.render_origin)
            + Vec3::Y * (1.9 + pulse * 0.13 + elevation);
        transform.scale = Vec3::splat(1.0 + pulse * 0.13);
    }
    if let Ok((mut transform, mut visibility)) = horizon_beacon.single_mut() {
        let hud_visible = feel
            .hud_vis
            .as_deref()
            .is_none_or(|h| h.0 != Visibility::Hidden);
        if hud_visible
            && expedition.world.player_level() == 0
            && let Some(pin) = feel
                .horizon_nav
                .as_deref()
                .and_then(|n| n.pinned_landmark.as_ref())
        {
            let rel_xz = ground_rel(pin.anchor, expedition.render_origin);
            let crown_y = pin.elevation_m + pin.silhouette_height_m.max(12.0) + 12.0;
            let raw_pos = Vec3::new(rel_xz.x, crown_y, rel_xz.z);
            let delta = raw_pos - cam_pos_world;
            let dist = delta.length().max(1.0);
            let max_beacon_dist = 13_500.0_f32;
            let pos = if dist > max_beacon_dist {
                cam_pos_world + delta * (max_beacon_dist / dist)
            } else {
                raw_pos
            };
            let placed_dist = (pos - cam_pos_world).length().max(20.0);
            let scale = (placed_dist * 0.0085).clamp(1.2, 48.0);
            let pulse = (time.elapsed_secs() * 2.2).sin();
            transform.translation = pos + Vec3::Y * (pulse * scale * 0.18);
            transform.rotation = Quat::from_rotation_y(time.elapsed_secs() * 0.9);
            transform.scale = Vec3::splat(scale);
            visibility.set_if_neq(Visibility::Inherited);
        } else {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
    if door.is_some_and(|(_, done)| done) {
        expedition.door_transfer = None;
    }
    expedition.camera_snap = false;
}

pub fn screenshot(commands: &mut Commands, dir: &Path, name: &str) {
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(dir.join(name)));
}

pub fn capture_frame(commands: &mut Commands, expedition: &Expedition, name: &str) {
    let capture = expedition
        .capture_image
        .as_ref()
        .map_or_else(Screenshot::primary_window, |image| {
            Screenshot::image(image.clone())
        });
    commands
        .spawn(capture)
        .observe(save_to_disk(expedition.capture_dir.join(name)));
}

pub fn finished_demo_capture(path: &Path, started: SystemTime) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let fresh = file
        .metadata()
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|modified| modified >= started);
    let mut header = [0; 24];
    fresh
        && file.read_exact(&mut header).is_ok()
        && &header[..8] == b"\x89PNG\r\n\x1a\n"
        && header[16..20] == CAPTURE_WIDTH.to_be_bytes()
        && header[20..24] == CAPTURE_HEIGHT.to_be_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn development_workers_honor_pipeline_and_host_limits() {
        use std::ffi::OsStr;
        for (input, host, expected) in [
            ("16", 32, 16),
            ("9", 12, 9),
            ("16", 4, 4),
            ("9999", 64, 32),
            ("0", 32, 1),
            ("invalid", 32, 1),
            ("2", 0, 1),
        ] {
            assert_eq!(development_workers(OsStr::new(input), host), expected);
        }
        for (budget, expected_compute, expected_async) in
            [(1, 1, 1), (7, 7, 1), (8, 7, 2), (16, 15, 2), (32, 31, 2)]
        {
            let pools = development_task_pools(budget);
            let total = pools.max_total_threads;
            let io = assign_pool_threads(&pools.io, total, total);
            let background = assign_pool_threads(&pools.async_compute, total - io, total);
            let compute = assign_pool_threads(&pools.compute, total - io - background, total);
            assert_eq!(
                (compute, background, io),
                (expected_compute, expected_async, 1)
            );
            assert_eq!(total, budget + 2);
        }
    }

    #[test]
    fn terrain_click_selects_the_first_surface_at_signed_coordinates() {
        let ray = Ray3d::new(
            Vec3::new(0., 8., 0.),
            Dir3::new(Vec3::new(1., -1., 0.)).unwrap(),
        );
        let flat = ray
            .intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y))
            .unwrap();
        let origin = Point::new(-120_000, -300_000);
        assert_eq!(terrain_hit_distance(ray, flat, |_| 0.), flat);

        let distance = terrain_hit_distance(ray, flat, |p| (p.x * 0.5 - 1.).clamp(0., 6.));
        let contact = ray.get_point(distance);
        assert!((contact - Vec3::new(6., 2., 0.)).length() < 0.001);
        assert_eq!(render_cell(origin, contact), Point::new(-119_994, -300_000));
    }

    #[test]
    fn civic_click_routes_prefer_the_fitted_public_crossing() {
        let region = worldgen::regional::RegionalWorld::with_version(
            731,
            worldgen::regional::CIVIC_CROSSING_REGION_GENERATOR_VERSION,
        )
        .unwrap();
        let fit = *region
            .urban_districts()
            .iter()
            .find_map(|district| district.civic_crossing())
            .unwrap();
        let world = Sandbox::from_region_at(region, fit.postal_sidewalk).unwrap();
        for (target, expected) in [
            (fit.fieldhouse_sidewalk, fit.fieldhouse_walk.after_metres),
            (fit.bus_boarding, fit.bus_walk.after_metres),
        ] {
            let path = civic_walk(&world, target, false).unwrap();
            assert_eq!(path.len(), expected);
            assert_eq!(path.back().copied(), Some(target));
            assert!(fit.crossing.road_cells().any(|point| path.contains(&point)));
            assert_eq!(route(&world, target, false), Some(path));
        }
    }

    #[test]
    fn play_and_observe_keep_the_same_preview_hour_and_isolated_slot() {
        use assembly_view::proc_interior::ProcInteriorPreset;
        let parse = |args: &str| {
            Options::parse_args(args.split_whitespace().map(String::from)).expect("valid launch")
        };
        let normal = parse("--seed 42 --visit glacial-lake --hour 18.5 --view-mode archviz");
        let observed =
            parse("--seed 42 --visit glacial-lake --hour 18.5 --view-mode archviz --observe");
        assert_eq!(normal.save, observed.save);
        let draft = parse(
            "--seed 42 --visit glacial-lake --hour 18.5 --view-mode archviz --fittings-draft draft.bin",
        );
        assert_eq!(normal.save, draft.save);
        assert!(normal.fittings_draft.is_none());
        assert_eq!(draft.fittings_draft, Some(PathBuf::from("draft.bin")));
        assert!(!draft.watch_fittings);
        let live = parse("--watch-fittings --fittings-draft draft.bin");
        assert!(live.watch_fittings);
        assert_eq!(live.fittings_draft, draft.fittings_draft);
        assert!(Options::parse_args(std::iter::once("--watch-fittings".into())).is_err());
        assert!(
            Options::parse_args(
                ["--fittings-draft", "--resume"]
                    .into_iter()
                    .map(String::from)
            )
            .is_err()
        );
        assert!(normal.save.starts_with("local/sandbox/previews"));
        assert_ne!(normal.save, parse("--seed 42 --region").save);
        assert_ne!(normal.save, parse("--seed 42 --expedition").save);
        assert!(
            parse("--resume --save manual.json")
                .save
                .ends_with("manual.slsave")
        );
        for options in [normal, observed] {
            let expedition = build_ordinary_expedition(&options).expect("preview");
            assert_eq!(expedition.world.seed(), 42);
            assert_eq!(expedition.world.world_clock().minute_of_day, 1110);
            assert_eq!(expedition.camera_mode, CameraMode::ArchVizPerspective);
            assert_eq!(
                expedition.proc_interior.expect("showcase").preset,
                ProcInteriorPreset::GlacialLake
            );
        }
    }

    #[test]
    fn ordinary_launches_share_gameplay_and_preserve_historical_sources() {
        let parse = |args: &str| Options::parse_args(args.split_whitespace().map(String::from));
        let default = parse("--seed 998877").unwrap();
        assert!(default.region && !default.historical_capture() && !default.overview);
        assert!(
            default.pcg_v2 && default.venues_v2 && default.megaprojects,
            "v47 EPIC-Z1-ATLAS must promote unified v300 regional atlas (PCG v2 + Venues v2 + Megaprojects) by default"
        );
        let classic = parse("--seed 998877 --classic-atlas").unwrap();
        assert!(
            classic.region && classic.classic_atlas && !classic.pcg_v2 && !classic.megaprojects
        );
        assert!(parse("--resume --observe --overview").unwrap().overview);
        let observed = parse("--resume --observe-route walk.json").unwrap();
        assert!(observed.observe && observed.offscreen_capture());
        assert_eq!(
            observed.observe_route.as_deref(),
            Some(Path::new("walk.json"))
        );
        assert!(default.save.ends_with("region-998877.slsave"));
        let legacy = parse("--expedition --seed 998877").unwrap();
        assert!(!legacy.region && !legacy.historical_capture());
        assert!(legacy.save.ends_with("expedition-998877.slsave"));
        for kind in SiteKind::ALL {
            let v = parse(&format!("--visit {} --observe", kind.slug())).unwrap();
            assert!(v.offscreen_capture() && !v.historical_capture());
            assert_eq!(v.starting_site(), Some(StartSite::Building(kind)));
            assert_eq!(v.region, kind != SiteKind::Outpost);
        }
        assert_eq!(
            parse("--market").unwrap().starting_site(),
            Some(StartSite::Building(SiteKind::Grocery))
        );
        for args in [
            "--region --visit outpost",
            "--visit home --market",
            "--walkthrough 12 --observe-route walk.json",
            "--observe-route first.json --observe-route second.json",
        ] {
            assert!(parse(args).is_err(), "{args}");
        }

        #[cfg(not(feature = "demos"))]
        {
            let err = parse("--demo").unwrap_err();
            assert!(err.contains("--features demos"));
            let tour_err = parse("--tour").unwrap_err();
            assert!(tour_err.contains("--features demos"));
        }

        #[cfg(feature = "demos")]
        {
            assert!(parse("--demo").unwrap().historical_capture());
            assert!(!parse("--demo").unwrap().region);
            let bend = parse("--approach-tour 76473 -232379 0 out --resume --save gate.json --record road.mp4 --capture-fixed").unwrap();
            assert!(bend.region && bend.drive_capture() && bend.capture_fixed);
            for args in [
                "--visit civic --demo",
                "--observe --shop-flat-demo gallery",
                "--approach-tour 76473 -232379 2 in",
                "--approach-tour 76473 -232379 0 side",
                "--approach-tour 76473 -232379 0 in --resume",
                "--approach-tour 76473 -232379 0 in --expedition",
            ] {
                assert!(parse(args).is_err(), "{args}");
            }
        }
    }

    #[test]
    fn profile_routes_use_the_live_window_without_capture() {
        let parse = |args: &str| Options::parse_args(args.split_whitespace().map(String::from));
        let walk = parse("--visit woodland-edge --profile-route --walkthrough 12").unwrap();
        assert!(walk.profile_route && walk.observe && !walk.offscreen_capture());
        assert_eq!(walk.effective_present_mode(), PresentMode::AutoNoVsync);
        assert_eq!(walk.walkthrough, Some(12));
        assert!(walk.observe_route.is_none());
        assert!(parse("--walkthrough 12 --profile-route --capture-fixed").is_err());
        let profile = parse("--resume --observe-route walk.json --profile-route").unwrap();
        assert!(profile.profile_route && profile.observe && !profile.offscreen_capture());
        assert_eq!(profile.effective_present_mode(), PresentMode::AutoNoVsync);
        assert_eq!(
            parse("--resume --observe-route walk.json --profile-route --present-mode fifo")
                .unwrap()
                .effective_present_mode(),
            PresentMode::Fifo
        );
        assert_eq!(
            parse("--present-mode mailbox")
                .unwrap()
                .effective_present_mode(),
            PresentMode::Mailbox
        );
        assert_eq!(
            parse("--present-mode immediate")
                .unwrap()
                .effective_present_mode(),
            PresentMode::Immediate
        );
        assert_eq!(parse("--quality high").unwrap().quality, QualityTier::High);
        assert_eq!(
            parse("--quality path-traced").unwrap().quality,
            QualityTier::PathTraced
        );
        assert!(parse("--present-mode invalid").is_err());
        assert!(parse("--quality invalid").is_err());
        assert_eq!(
            profile.observe_route.as_deref(),
            Some(Path::new("walk.json"))
        );
        for args in [
            "--profile-route",
            "--observe --profile-route",
            "--observe-route walk.json --profile-route --record footage.mp4",
            "--observe-route walk.json --profile-route --record-fps 30",
            "--observe-route walk.json --profile-route --capture-fixed",
        ] {
            assert!(parse(args).is_err(), "{args}");
        }
    }

    #[test]
    fn shadow_cascade_bounds_cover_player_across_zoom_range() {
        let std = shadow_cascade_config(STANDARD_ZOOM);
        assert_eq!(std.bounds.len(), 4);
        assert!((std.minimum_distance - 35.0).abs() < 1e-4);
        assert!((std.bounds[0] - 82.88).abs() < 1e-3);
        assert!((std.bounds[3] - 122.88).abs() < 1e-3);

        let player_distance = CAMERA_OFFSET.length();
        let cellar_distance = CELLAR_CAMERA_OFFSET.length();
        for zoom in [0.72, CLOSE_ZOOM, STANDARD_ZOOM, 1.75, OVERVIEW_ZOOM] {
            let cfg = shadow_cascade_config(zoom);
            assert_eq!(cfg.bounds.len(), 4);
            assert!(
                cfg.minimum_distance < cellar_distance && cellar_distance < cfg.bounds[0],
                "zoom {zoom}: cellar ({cellar_distance}) outside cascade 0 [{}, {}]",
                cfg.minimum_distance,
                cfg.bounds[0]
            );
            assert!(
                cfg.minimum_distance < player_distance && player_distance < cfg.bounds[0],
                "zoom {zoom}: player ({player_distance}) outside cascade 0 [{}, {}]",
                cfg.minimum_distance,
                cfg.bounds[0]
            );
            assert!(
                cfg.bounds[0] < cfg.bounds[1]
                    && cfg.bounds[1] < cfg.bounds[2]
                    && cfg.bounds[2] < cfg.bounds[3]
            );
            assert!(cfg.bounds[3] <= 340.0);
        }

        let focus = Vec3::new(120., -45., 37.);
        for zoom in [CLOSE_ZOOM, STANDARD_ZOOM, OVERVIEW_ZOOM, 4., 8.] {
            let reference = shadow_cascade_config(zoom);
            for offset in [
                CELLAR_CAMERA_OFFSET,
                CAMERA_OFFSET,
                CAMERA_OFFSET * 4.5,
                Vec3::Y * 24.,
            ] {
                let eye =
                    Transform::from_translation(focus + offset).looking_at(focus, Vec3::NEG_Z);
                let depth = offset.length();
                let cfg = orthographic_shadow_cascades(zoom, &eye, focus);
                assert!(cfg.minimum_distance >= 0. && cfg.minimum_distance < depth);
                assert!(depth < cfg.bounds[0] && cfg.bounds.is_sorted());
                // A displaced plan subject still shares the same view-space depth.
                let off_axis = focus + *eye.right() * 60.0;
                let shifted = orthographic_shadow_cascades(zoom, &eye, off_axis);
                assert_eq!(shifted.bounds, cfg.bounds);
                for (split, expected) in cfg.bounds.iter().zip(&reference.bounds) {
                    assert!((split - depth - (expected - player_distance)).abs() <= 0.51);
                }
            }
        }

        let now = std::time::Instant::now();
        assert_eq!(
            streaming::stream_deadline(now, false).duration_since(now),
            Duration::from_millis(4)
        );
        assert_eq!(
            streaming::stream_deadline(now, true).duration_since(now),
            Duration::from_millis(5)
        );
    }

    #[test]
    fn corner_rounding_blocks_diagonal_wall_and_door_clipping() {
        let world = Sandbox::new(17);
        let p = world.player();
        // Scan around spawn & buildings for both open 2x2 quads and wall/door-blocked L-turns.
        let mut tested_blocked = false;
        let mut tested_open = false;
        for dy in -24..=24 {
            for dx in -24..=24 {
                let cur = Point::new(p.x + dx, p.y + dy);
                let prev = Point::new(cur.x - 1, cur.y);
                let next = Point::new(cur.x, cur.y + 1);
                let diag = Point::new(prev.x, next.y);
                if world.can_step_between(prev, cur)
                    && world.can_step_between(cur, next)
                    && (!world.is_walkable(diag)
                        || !world.can_step_between(prev, diag)
                        || !world.can_step_between(diag, next))
                {
                    assert!(
                        !can_round_corner(&world, prev, cur, next),
                        "corner rounding must block diagonal cut across wall/door edge"
                    );
                    tested_blocked = true;
                }
                if world.is_walkable(prev)
                    && world.is_walkable(cur)
                    && world.is_walkable(next)
                    && world.is_walkable(diag)
                    && world.can_step_between(prev, cur)
                    && world.can_step_between(cur, next)
                    && world.can_step_between(prev, diag)
                    && world.can_step_between(diag, next)
                {
                    assert!(can_round_corner(&world, prev, cur, next));
                    tested_open = true;
                }
            }
        }
        assert!(tested_open, "expected at least one open 2x2 corner quad");
        assert!(
            tested_blocked,
            "expected at least one blocked wall/door corner"
        );
        // Same-tile prev must never trigger corner rounding.
        assert!(!can_round_corner(&world, p, p, Point::new(p.x + 1, p.y)));
    }

    #[test]
    fn clamp_walk_xz_keeps_capsule_clear_of_walls_and_corners() {
        let world = Sandbox::new(17);
        let p = world.player();
        let origin = p;
        let radius = 0.24_f32;
        let mut checked_wall = false;
        let mut checked_corner = false;
        for dy in -24..=24 {
            for dx in -24..=24 {
                let cell = Point::new(p.x + dx, p.y + dy);
                if !world.is_walkable(cell) {
                    continue;
                }
                let center = (ground(cell) - ground(origin)).xz();
                if !world.can_step_between(cell, Point::new(cell.x + 1, cell.y)) {
                    let pushed =
                        clamp_walk_xz(&world, origin, center + Vec2::new(0.46, 0.0), radius);
                    assert!(pushed.x - center.x <= 0.5 - radius + 1e-4);
                    checked_wall = true;
                }
                let nx = Point::new(cell.x + 1, cell.y);
                let nz = Point::new(cell.x, cell.y + 1);
                let diag = Point::new(cell.x + 1, cell.y + 1);
                if world.can_step_between(cell, nx)
                    && world.can_step_between(cell, nz)
                    && !world.is_walkable(diag)
                {
                    let pushed =
                        clamp_walk_xz(&world, origin, center + Vec2::new(0.44, 0.44), radius);
                    let corner = center + Vec2::new(0.5, 0.5);
                    assert!(pushed.distance(corner) >= radius - 1e-3);
                    checked_corner = true;
                }
            }
        }
        assert!(checked_wall && checked_corner);
    }

    #[test]
    fn venues_v2_r2_visits_spawn_inside_unblocked_interior() {
        for kind in [
            worldgen::config::R2VenueKind::Restaurant,
            worldgen::config::R2VenueKind::Gym,
            worldgen::config::R2VenueKind::KaraokeLounge,
            worldgen::config::R2VenueKind::PartyHall,
        ] {
            let site = StartSite::R2Venue(kind);
            let world = site
                .start_with_options(DEFAULT_SEED, true, true, false)
                .unwrap_or_else(|| panic!("{kind:?} failed to build with --venues-v2"));
            assert!(
                world.is_walkable(world.player()),
                "{kind:?} player {:?} must land on walkable tile",
                world.player()
            );
        }
    }

    #[test]
    fn cli_parses_m4_dx12_adapter_cinema35mm_filmspec_slm_url() {
        let opts = Options::parse_args(
            [
                "--dx12",
                "--adapter",
                "AMD Radeon(TM) 8060S Graphics",
                "--cinema-35mm",
                "--film-spec",
                "local/bench/demo.lisp",
                "--slm-url",
                "http://127.0.0.1:8080/v1/chat/completions",
                "--crowd",
                "1200",
            ]
            .into_iter()
            .map(String::from),
        )
        .expect("parse M4 CLI options");
        assert!(opts.dx12);
        assert_eq!(
            opts.adapter.as_deref(),
            Some("AMD Radeon(TM) 8060S Graphics")
        );
        assert!(opts.cinema_35mm);
        assert_eq!(
            opts.film_spec.as_deref(),
            Some(std::path::Path::new("local/bench/demo.lisp"))
        );
        assert_eq!(
            opts.slm_url.as_deref(),
            Some("http://127.0.0.1:8080/v1/chat/completions")
        );
        assert_eq!(opts.crowd, Some(1200));
    }

    #[test]
    fn input_buffer_honors_120ms_window_expiry_and_consumption() {
        let mut buf = InputBuffer::default();
        assert!((buf.window_secs() - 0.12).abs() < 1e-9);
        assert!(buf.is_empty());

        buf.push(BufferedAction::Interact, 1.00);
        buf.push(BufferedAction::StairUp, 1.02);
        assert_eq!(buf.len(), 2);
        assert!(buf.has_pending(BufferedAction::Interact, 1.11));
        assert!(buf.consume(BufferedAction::Interact, 1.11));
        assert!(!buf.consume(BufferedAction::Interact, 1.11));

        // StairUp pressed at 1.02 expires cleanly past 1.14.
        assert!(buf.has_pending(BufferedAction::StairUp, 1.139));
        assert!(!buf.has_pending(BufferedAction::StairUp, 1.15));
        assert!(!buf.consume(BufferedAction::StairUp, 1.15));
        assert!(buf.is_empty());

        // Clock reset / backward jump drops stale future timestamps safely.
        buf.push(BufferedAction::BagTake, 5.00);
        buf.prune(0.05);
        assert!(buf.is_empty());
    }

    #[test]
    fn client_control_state_fsm_unifies_modal_demo_and_stair_locks() {
        let world = Sandbox::new(42);
        let mut exp = Expedition::test_instance(world);

        assert_eq!(
            ClientControlState::evaluate(&exp, false, false),
            ClientControlState::FreeRoam
        );
        assert!(ClientControlState::FreeRoam.allows_manual_movement());
        assert!(ClientControlState::FreeRoam.allows_world_interact());
        assert!(ClientControlState::FreeRoam.allows_inventory_transfer());

        let demo = ClientControlState::evaluate(&exp, true, false);
        assert_eq!(demo, ClientControlState::DemoPlayback);
        assert!(!demo.allows_manual_movement());
        assert!(demo.allows_path_movement());
        assert!(!demo.allows_inventory_toggle());

        let map = ClientControlState::evaluate(&exp, false, true);
        assert_eq!(map, ClientControlState::RegionMapModal);
        assert!(!map.allows_manual_movement());
        assert!(!map.allows_path_movement());
        assert!(!map.allows_inventory_toggle());

        exp.stair_motion = Some(StairMotion {
            flight: None,
            start: Vec3::ZERO,
            end: Vec3::Y * 3.0,
            progress: 0.25,
            profiled_flight: false,
            subway_flight: false,
            frame_at_half: false,
        });
        let stair = ClientControlState::evaluate(&exp, false, false);
        assert_eq!(stair, ClientControlState::StairTraversal);
        assert!(stair.should_buffer_world_action());
        assert!(!stair.allows_world_interact());
    }

    #[test]
    fn client_control_state_covers_driving_vehicle_surface_rail_and_ferry() {
        // 1. Driving personal car (`Car` cutaway / vehicle custody).
        let mut car_world = Sandbox::new_region(DEFAULT_SEED).expect("regional world");
        assert!(car_world.board_showcase_vehicle(sandbox_world::VehicleCutawayKind::Car));
        let car_exp = Expedition::test_instance(car_world);
        assert_eq!(
            ClientControlState::evaluate(&car_exp, false, false),
            ClientControlState::DrivingVehicle
        );
        assert!(ClientControlState::DrivingVehicle.allows_manual_movement());
        assert!(!ClientControlState::DrivingVehicle.allows_path_movement());
        assert!(!ClientControlState::DrivingVehicle.allows_world_interact());

        // 2. Riding SurfaceRail (`--visit train-cutaway`).
        let mut rail_world = Sandbox::new_region(DEFAULT_SEED).expect("regional world");
        assert!(rail_world.board_showcase_vehicle(sandbox_world::VehicleCutawayKind::SurfaceRail));
        let rail_exp = Expedition::test_instance(rail_world);
        assert_eq!(
            ClientControlState::evaluate(&rail_exp, false, false),
            ClientControlState::InTransit(TransitControlMode::SurfaceRail)
        );
        assert!(
            !ClientControlState::InTransit(TransitControlMode::SurfaceRail)
                .allows_manual_movement()
        );

        // 3. Riding Ferry (`--visit ferry-cutaway`).
        let mut ferry_world = Sandbox::new_region(DEFAULT_SEED).expect("regional world");
        assert!(ferry_world.board_showcase_vehicle(sandbox_world::VehicleCutawayKind::Ferry));
        let ferry_exp = Expedition::test_instance(ferry_world);
        assert_eq!(
            ClientControlState::evaluate(&ferry_exp, false, false),
            ClientControlState::InTransit(TransitControlMode::Ferry)
        );
        assert!(!ClientControlState::InTransit(TransitControlMode::Ferry).allows_manual_movement());
    }

    #[test]
    fn archviz_camera_occlusion_clear_uses_effective_and_non_grid_buildings() {
        let world = VisitRegion::new(DEFAULT_SEED, true, true, true)
            .enter(VisitMap::Ordinary, |region| {
                let start = region.spawn();
                Sandbox::from_region_near_outdoor(region, start, 32)
            })
            .expect("non-grid regional world");
        let mut exp = Expedition::test_instance(world);
        let player = exp.world.player();
        let cam_anchor = ground(player) - ground(exp.render_origin);
        let desired = cam_anchor + Vec3::new(0.0, 1.65, 2.8);
        let cleared = archviz_camera_occlusion_clear(&exp, cam_anchor, desired);
        assert!(
            cleared.is_finite(),
            "cleared ArchViz camera eye must remain finite"
        );
        // Outdoor ArchViz walking/driving uses `1.15 m` hide radius, never `24.0 m`.
        assert!((archviz_avatar_hide_radius(&exp, false) - 1.15).abs() < 1e-6);
        assert!((archviz_avatar_hide_radius(&exp, true) - 24.0).abs() < 1e-6);

        let parse = |raw: &str| {
            Options::parse_args(
                ["--camera-mode", "archviz", "--camera-distance", raw]
                    .into_iter()
                    .map(String::from),
            )
        };
        for invalid in ["-1", "NaN", "8.1"] {
            assert!(parse(invalid).is_err());
        }
        exp.force_exterior = true;
        exp.archviz_yaw_deg = Some(0.);
        for (arg, expected) in [("0", 0.), ("4.5", 4.5)] {
            exp.archviz_walk_distance_m =
                parse(arg).expect("walk distance").archviz_walk_distance_m;
            let pose = archviz_camera_pose(&exp, cam_anchor);
            assert!(pose.translation.is_finite());
            assert!(((pose.translation - cam_anchor).xz().length() - expected).abs() < 0.001);
            assert_eq!(
                expected == 0.,
                expected < archviz_avatar_hide_radius(&exp, false)
            );
        }

        // ArchViz driving yaw aligns with vehicle_seat_heading (+PI for Bevy -Z forward).
        let mut car_world = Sandbox::new_region(DEFAULT_SEED).expect("regional world");
        assert!(car_world.board_showcase_vehicle(sandbox_world::VehicleCutawayKind::Car));
        let seat_heading = vehicle_seat_heading(&car_world).expect("car seat heading");
        let cam_yaw = archviz_vehicle_aligned_yaw(&car_world).expect("aligned ArchViz yaw");
        assert!(
            (cam_yaw - (seat_heading + std::f32::consts::PI)).abs() < 1e-5,
            "ArchViz yaw {cam_yaw} must equal seat_heading + PI ({})",
            seat_heading + std::f32::consts::PI
        );
        // KeyX pottery guard stays false during free roam / driving so X cycles time scale cleanly.
        assert!(!is_actively_forming_pottery(&car_world));
    }

    #[test]
    fn occlusion_cue_gating_hides_inside_open_cutaway_and_aboard_vehicles() {
        // 1. Inside an open shop cutaway -> occlusion silhouette MUST be hidden.
        let shop_world = StartSite::Building(SiteKind::Shop)
            .start_with_options(DEFAULT_SEED, true, true, true)
            .expect("shop visit");
        let mut shop_exp = Expedition::test_instance(shop_world);
        shop_exp.camera_mode = CameraMode::Orthographic;
        shop_exp.force_exterior = false;
        assert!(
            !should_allow_occlusion_cue(&shop_exp),
            "occlusion cue must stay hidden inside an open cutaway building"
        );

        // 2. Aboard a cutaway vehicle -> occlusion silhouette MUST be hidden.
        let mut bus_world = Sandbox::new_region(DEFAULT_SEED).expect("regional world");
        bus_world.board_showcase_vehicle(sandbox_world::VehicleCutawayKind::Bus);
        let bus_exp = Expedition::test_instance(bus_world);
        assert!(
            !should_allow_occlusion_cue(&bus_exp),
            "occlusion cue must stay hidden while aboard a cutaway vehicle"
        );

        // 3. Outdoors in ISO mode -> allowed (subject to dual torso+head ray occlusion).
        let outdoor_world = Sandbox::new_region(DEFAULT_SEED).expect("regional world");
        let mut outdoor_exp = Expedition::test_instance(outdoor_world);
        let p = outdoor_exp.world.player();
        assert!(outdoor_exp.world.move_near_outdoor(p, 24));
        outdoor_exp.camera_mode = CameraMode::Orthographic;
        assert!(should_allow_occlusion_cue(&outdoor_exp));
        outdoor_exp.camera_mode = CameraMode::ArchVizPerspective;
        assert!(
            !should_allow_occlusion_cue(&outdoor_exp),
            "occlusion cue must stay hidden in ArchViz mode"
        );

        // 4. ECS dual-height ray gating: low 0.8m wall (clear head) hides cue; tall 3.0m solid
        // exterior wall (occluded head) keeps cue visible.
        use bevy::asset::RenderAssetUsages;
        use bevy::camera::primitives::Aabb;
        use bevy::ecs::system::RunSystemOnce;
        use bevy::mesh::{Indices, PrimitiveTopology};

        let make_wall_mesh = |max_y: f32| {
            let positions = vec![
                [-1.5, 0.0, 0.0],
                [1.5, 0.0, 0.0],
                [1.5, max_y, 0.0],
                [-1.5, max_y, 0.0],
            ];
            let aabb = Aabb::enclosing(positions.iter().copied().map(Vec3::from_array)).unwrap();
            let mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
            (mesh, aabb)
        };

        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>();
        outdoor_exp.camera_mode = CameraMode::Orthographic;
        app.insert_resource(outdoor_exp);
        app.world_mut()
            .spawn((OcclusionViewer, Transform::IDENTITY));
        app.world_mut()
            .spawn((Camera3d::default(), Transform::from_xyz(0.0, 1.42, 12.0)));
        let cue = app
            .world_mut()
            .spawn((OcclusionCue, Visibility::Visible))
            .id();
        let chunk = app
            .world_mut()
            .spawn(Transform::from_xyz(0.0, 0.0, 3.0))
            .id();

        let (low_mesh, low_aabb) = make_wall_mesh(0.8);
        let low_handle = app.world_mut().resource_mut::<Assets<Mesh>>().add(low_mesh);
        let wall = app
            .world_mut()
            .spawn((
                RegionalOccluder {
                    level: 0,
                    storeys: 1,
                },
                low_aabb,
                Mesh3d(low_handle),
                ChildOf(chunk),
                Visibility::Inherited,
                InheritedVisibility::VISIBLE,
            ))
            .id();

        app.world_mut()
            .run_system_once(gate_occlusion_cue)
            .expect("gate_occlusion_cue low wall");
        assert_eq!(
            *app.world().get::<Visibility>(cue).unwrap(),
            Visibility::Hidden,
            "low 0.8m wall must not trigger occlusion silhouette when player head is visible"
        );

        let (tall_mesh, tall_aabb) = make_wall_mesh(3.0);
        let tall_handle = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(tall_mesh);
        app.world_mut()
            .entity_mut(wall)
            .insert((Mesh3d(tall_handle), tall_aabb));
        app.world_mut().entity_mut(cue).insert(Visibility::Visible);
        app.world_mut()
            .run_system_once(gate_occlusion_cue)
            .expect("gate_occlusion_cue tall wall");
        assert_eq!(
            *app.world().get::<Visibility>(cue).unwrap(),
            Visibility::Visible,
            "solid 3.0m non-cutaway wall occluding head must preserve occlusion silhouette"
        );
    }

    #[test]
    fn explorer_locomotion_is_frame_rate_invariant_and_supports_diagonal_corner_sliding() {
        let run_cardinal = |hz: usize| -> (usize, f32) {
            let dt = 1.0 / hz as f32;
            let mut loco = ExplorerLocomotion::default();
            let mut steps = 0usize;
            for _ in 0..(hz * 2) {
                loco.advance(IVec2::new(1, 0), dt, STEP_SECONDS);
                while loco.consume_step(1.0) {
                    steps += 1;
                }
            }
            (steps, loco.total_distance)
        };
        let (s30, d30) = run_cardinal(30);
        let (s60, d60) = run_cardinal(60);
        let (s144, d144) = run_cardinal(144);
        assert_eq!(s30, s60);
        assert_eq!(s60, s144);
        assert!(
            (d30 - d144).abs() / d144 < 0.015,
            "30Hz vs 144Hz distance diverged: d30={d30}, d144={d144}"
        );
        assert!(
            (d60 - d144).abs() / d144 < 0.015,
            "60Hz vs 144Hz distance diverged: d60={d60}, d144={d144}"
        );

        // Deceleration decays velocity smoothly back to zero when keys are released.
        let mut decel = ExplorerLocomotion::default();
        for _ in 0..30 {
            decel.advance(IVec2::new(1, 0), 1.0 / 60.0, STEP_SECONDS);
        }
        assert!(decel.velocity.x > 0.95);
        for _ in 0..60 {
            decel.advance(IVec2::ZERO, 1.0 / 60.0, STEP_SECONDS);
        }
        assert_eq!(decel.velocity, Vec2::ZERO);

        // Diagonal intent + corner sliding on 4-connected grid.
        let diag = wasd_intent(true, false, false, true);
        assert_eq!(diag, IVec2::new(1, -1));
        assert_eq!(wasd_intent(true, true, true, true), IVec2::ZERO);

        // Open floor alternates X and Y cleanly across consecutive diagonal substeps.
        let origin = Point::new(0, 0);
        let ((dx1, dy1), is_diag1, pref1) =
            resolve_diagonal_step(origin, diag, true, |_, _| true).unwrap();
        assert_eq!((dx1, dy1), (1, 0));
        assert!(is_diag1);
        let ((dx2, dy2), is_diag2, _) =
            resolve_diagonal_step(Point::new(1, 0), diag, pref1, |_, _| true).unwrap();
        assert_eq!((dx2, dy2), (0, -1));
        assert!(is_diag2);

        // North blocked -> diagonal W+D slides cleanly East along wall.
        let ((sx, sy), slide_diag, _) =
            resolve_diagonal_step(origin, diag, false, |_, to| to.y >= 0).unwrap();
        assert_eq!((sx, sy), (1, 0));
        assert!(!slide_diag);

        // Pillar blocking (0, -1) -> (1, -1) while (1, 0) -> (1, -1) is open chooses East first.
        let ((cx, cy), _, _) = resolve_diagonal_step(origin, diag, false, |from, to| {
            !(from == Point::new(0, -1) && to == Point::new(1, -1))
        })
        .unwrap();
        assert_eq!((cx, cy), (1, 0));
    }

    #[test]
    fn astar_routing_finds_optimal_low_turn_paths_with_fewer_expansions_and_los_waypoints() {
        let from = Point::new(0, 0);
        let to = Point::new(20, 12);

        // 1. Open plaza: A* finds exact Manhattan length (32), stays 4-connected, and avoids staircases (<= 1 turn).
        let mut open_evals = 0usize;
        let open_path = route_between(from, to, false, |_| {
            open_evals += 1;
            true
        })
        .expect("open A* route");
        assert_eq!(open_path.len(), 32);
        assert_eq!(open_path.back().copied(), Some(to));
        let mut prev = from;
        for &pt in &open_path {
            assert_eq!(manhattan(prev, pt), 1, "A* path must stay 4-connected");
            prev = pt;
        }
        let mut full = vec![from];
        full.extend(open_path.iter().copied());
        assert!(
            count_grid_turns(&full) <= 1,
            "expected <= 1 turn across open grid, got {}",
            count_grid_turns(&full)
        );
        assert!(
            open_evals < 400,
            "A* should focus expansions toward goal (not BFS wave), got {open_evals} evals"
        );
        // Line-of-sight waypoint simplification collapses open diagonal to 1 waypoint (`to`).
        let waypoints = simplify_route_waypoints(from, &open_path, |_, _| true);
        assert_eq!(waypoints, vec![to]);

        // 2. Concave U-wall barrier at x = 5, y in -4..=4 blocking straight path from (0,0) to (10,0).
        let is_clear = |p: Point| {
            let wall = (p.x == 5 && (-4..=4).contains(&p.y))
                || (p.y == 4 && (2..=5).contains(&p.x))
                || (p.y == -4 && (2..=5).contains(&p.x));
            !wall
        };
        let detour_a = route_between(Point::new(0, 0), Point::new(10, 0), false, is_clear)
            .expect("detour around concave wall");
        let detour_b = route_between(Point::new(0, 0), Point::new(10, 0), false, is_clear)
            .expect("deterministic repeat");
        assert_eq!(detour_a, detour_b, "A* tie-breaking must be deterministic");
        // Optimal detour: go up/down 5 tiles to y=+-5, across 10 tiles, back 5 tiles = 20 steps.
        assert_eq!(detour_a.len(), 20);
        assert!(detour_a.iter().all(|&p| is_clear(p)));

        // 3. Adjacent targeting on impassable door/fixture cell.
        let door = Point::new(4, 0);
        let adj = route_between(Point::new(0, 0), door, true, |p| p != door)
            .expect("adjacent route to closed door");
        assert_eq!(adj.len(), 3);
        assert_eq!(adj.back().copied(), Some(Point::new(3, 0)));

        // 4. route_crossings respects directed/edge barriers when adjacent = true.
        let crossing = route_crossings(Point::new(0, 0), Point::new(2, 0), true, |a, b| {
            !(a == Point::new(1, 0) && b == Point::new(2, 0))
        })
        .expect("route around blocked front edge to open side of target");
        assert_eq!(manhattan(*crossing.back().unwrap(), Point::new(2, 0)), 1);
        assert_ne!(crossing.back().copied(), Some(Point::new(1, 0)));
    }

    #[test]
    fn follow_explorer_preserves_geo_ortho_near_plane_across_frames() {
        use bevy::app::ScheduleRunnerPlugin;
        use bevy::ecs::system::RunSystemOnce;

        let world = VisitRegion::new(42, true, false, false)
            .enter(VisitMap::Geology, |region| {
                let start = region.spawn();
                Sandbox::from_region_at(region, start)
            })
            .expect("regional world with geology_v3");
        let mut exp = Expedition::test_instance(world);
        exp.camera_snap = false;
        let origin = exp.render_origin;
        let local_player = explorer_position(&exp.world) - ground(origin);

        let mut app = App::new();
        app.add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_once()));
        ensure_headless_primitives(&mut app);
        app.insert_resource(exp);
        let player = app
            .world_mut()
            .spawn((
                ExplorerView,
                Transform::from_translation(local_player),
                Visibility::Inherited,
            ))
            .id();
        let sun = app
            .world_mut()
            .spawn((
                DirectionalLight::default(),
                shadow_cascade_config(STANDARD_ZOOM),
            ))
            .id();
        let cam = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Transform::from_translation(local_player + CAMERA_OFFSET * 4.5)
                    .looking_at(local_player, Vec3::Y),
                Projection::Orthographic(OrthographicProjection {
                    scaling_mode: ScalingMode::FixedVertical {
                        viewport_height: VIEW_HEIGHT,
                    },
                    scale: STANDARD_ZOOM,
                    near: 0.10,
                    far: 12_000.0,
                    ..OrthographicProjection::default_3d()
                }),
            ))
            .id();

        app.world_mut()
            .run_system_once(follow_explorer)
            .expect("follow_explorer runs");

        let cascades = app.world().get::<CascadeShadowConfig>(sun).unwrap();
        let eye = app.world().get::<Transform>(cam).unwrap();
        // The follower grounds the player on the actual terrain, which can
        // be far above or below the y=0 map tile on a regional world.
        let grounded = app.world().get::<Transform>(player).unwrap().translation;
        let player_depth = (eye.translation - grounded).dot(*eye.back());
        assert!(
            cascades.minimum_distance < player_depth && player_depth < cascades.bounds[0],
            "player depth {player_depth} outside first cascade [{}, {}]",
            cascades.minimum_distance,
            cascades.bounds[0]
        );
        let proj = app.world().get::<Projection>(cam).unwrap();
        match proj {
            Projection::Orthographic(ortho) => {
                assert!(
                    (ortho.near - 0.10).abs() < 1e-4,
                    "geo_ortho near plane must stay 0.10, got {}",
                    ortho.near
                );
                assert!(
                    ortho.far >= 12_000.0,
                    "geo_ortho far plane must cover >= 12 km horizon, got {}",
                    ortho.far
                );
            }
            other => panic!("expected Orthographic projection, got {other:?}"),
        }
    }

    #[test]
    fn drive_step_seconds_matches_smooth_car_cruise_and_boost_cadence() {
        use sandbox_world::nav::VehicleKind;
        let car_cruise_mps = 1.0 / drive_step_seconds(Some(VehicleKind::Car), 2, false);
        let car_boost_mps = 1.0 / drive_step_seconds(Some(VehicleKind::Car), 2, true);
        assert!(
            (16.0..=18.0).contains(&car_cruise_mps),
            "Car normal cruise must sit in 16..=18 m/s, got {car_cruise_mps:.2} m/s"
        );
        assert!(
            (22.5..=25.5).contains(&car_boost_mps),
            "Car Shift boost must sit around ~24 m/s, got {car_boost_mps:.2} m/s"
        );
        assert!(
            drive_step_seconds(Some(VehicleKind::Car), 2, false)
                < drive_step_seconds(Some(VehicleKind::Rv), 2, false)
        );
        assert!(
            drive_step_seconds(Some(VehicleKind::Rv), 2, false)
                < drive_step_seconds(Some(VehicleKind::Bicycle), 1, false)
        );
    }

    #[test]
    fn pin_landmark_sight_horizon_and_long_horizon_set_route_work_on_foot_and_in_car() {
        let world = Sandbox::new_region_v2(DEFAULT_SEED).expect("v300 regional sandbox");
        let mut exp = Expedition::test_instance(world);
        let mut nav = HorizonNavState::default();
        let target_lm = {
            let sandbox_world::WorldSource::Region(region) = exp.world.worldgen() else {
                panic!("expected regional world");
            };
            region
                .landmarks()
                .horizon_majors()
                .max_by(|a, b| a.silhouette_height_m.total_cmp(&b.silhouette_height_m))
                .expect("at least one major regional landmark")
                .clone()
        };
        let p = exp.world.player();
        let dir = Vec2::new(
            (target_lm.anchor.x - p.x) as f32,
            (target_lm.anchor.y - p.y) as f32,
        )
        .normalize_or_zero();
        assert!(
            sight_horizon_landmark(&mut exp, &mut nav, dir),
            "[T] horizon reticle sighting must lock onto distant landmark in view"
        );
        assert!(nav.pinned_landmark.is_some());

        // Direct pin & long-horizon route on foot (> 140 m bypasses 16k tile cap).
        let pin = PinnedLandmark::from_regional(&target_lm);
        let _ = pin_landmark_and_route(&mut exp, &mut nav, pin, true);
        assert!(nav.pinned_landmark.is_some());
        if manhattan(exp.world.player(), target_lm.arrival_portal) > 140 {
            assert!(
                nav.long_route.is_some() || !exp.path.is_empty(),
                "long-horizon pin should populate continuous route or local path"
            );
        }

        // Clear pin resets both pinned landmark and active long-horizon route.
        clear_pinned_landmark(&mut exp, &mut nav);
        assert!(nav.pinned_landmark.is_none());
        assert!(nav.long_route.is_none());
    }

    #[test]
    fn archviz_camera_occlusion_clear_slides_laterally_around_narrow_obstacle() {
        let origin = Point::new(0, 0);
        let subject = Vec3::new(0.25, 1.6, 0.0);
        let desired_eye = Vec3::new(0.25, 1.6, 4.8);
        // Single narrow tree/planter tile blocking the straight camera arm at (0, 4).
        let pillar = Point::new(0, 4);
        let open = |pt: Point| pt != pillar;
        let straight = resolve_archviz_arm_clearance(
            subject,
            desired_eye,
            ARCHVIZ_CAMERA_CLEARANCE_RADIUS,
            ARCHVIZ_CAMERA_MIN_ARM,
            origin,
            open,
            |a, b| open(a) && open(b),
        );
        let slid =
            resolve_archviz_arm_with_lateral_slide(subject, desired_eye, origin, open, |a, b| {
                open(a) && open(b)
            });
        assert!(
            (slid - subject).length() > (straight - subject).length() + 0.5,
            "±12° lateral slide ({:.2} m) should preserve significantly more arm clearance than straight pullback ({:.2} m)",
            (slid - subject).length(),
            (straight - subject).length()
        );
        assert!(
            (slid.x - subject.x).abs() > 0.25,
            "lateral yaw slide should offset X around obstacle, got {slid:?}"
        );
    }

    #[test]
    fn rendered_walkable_surface_y_stays_at_or_above_dem_and_matches_bridge_decks() {
        let world = Sandbox::new_region_v2(42).expect("v300 regional sandbox");
        let p = world.player();
        let raw_y = terrain_y(&world, p, 0.0, 0.0);
        let surf_y = rendered_walkable_surface_y(&world, p, 0.0, 0.0);
        assert!(
            surf_y.is_finite() && surf_y >= raw_y - 1e-4,
            "rendered_walkable_surface_y ({surf_y}) must never sink below DEM terrain_y ({raw_y})"
        );

        // An unpaved tile carries no pavement thickness. Both shoes and
        // the camera root must stay on that same plane after rebasing.
        let mut exp = Expedition::test_instance(world);
        let mut cache = sandbox_world::site_cast_sim::CrowdGroundingScratch::default();
        let bare = (-16..=16)
            .flat_map(|dz| (-16..=16).map(move |dx| Point::new(p.x + dx, p.y + dz)))
            .find(|&at| {
                matches!(
                    exp.world.tile(at).terrain,
                    worldgen::Terrain::Grass | worldgen::Terrain::Forest
                ) && exp
                    .world
                    .sample_plaza_or_terrace_surface([at.x as f32, at.y as f32])
                    .kind
                    == worldgen::PlazaSurfaceKind::FlatTerrain
            })
            .expect("natural terrain around arrival");
        let ground = rendered_walkable_surface_y(&exp.world, bare, 0., 0.);
        for origin in [
            bare,
            bare.chunk().origin(),
            Point::new(bare.x + 47, bare.y - 73),
        ] {
            exp.render_origin = origin;
            let actor = Vec3::new(
                (bare.x - origin.x) as f32,
                ground,
                (bare.y - origin.y) as f32,
            );
            let (y, clear) = crate::character_cast::contact::surface(&exp, &mut cache, actor.xz());
            assert!(
                clear && (y - ground).abs() < 0.0001,
                "{y} vs {ground} at {origin:?}"
            );
            let (a, b, _, _) = crate::character_cast::contact::boots(
                &exp,
                &mut cache,
                actor,
                0.,
                [Vec2::new(0.08, 0.24), Vec2::new(-0.08, -0.28)],
            );
            for (dy, x, z) in [(a, 0.08, 0.24), (b, -0.08, -0.28)] {
                let expected = rendered_walkable_surface_y(&exp.world, bare, x, z);
                assert!((ground + dy - expected).abs() < 0.0001, "{dy} at {bare:?}");
            }
        }
    }

    #[test]
    fn headless_trajectory_gizmos_are_safe() {
        // Distinct color tags across home, workplace, shop, restroom, and entertainment venues.
        assert_ne!(
            trajectory_venue_gizmo_color(sandbox_world::agents::venue_tag::HOME),
            trajectory_venue_gizmo_color(sandbox_world::agents::venue_tag::WORKPLACE)
        );
        assert_ne!(
            trajectory_venue_gizmo_color(sandbox_world::agents::venue_tag::SHOP),
            trajectory_venue_gizmo_color(sandbox_world::agents::venue_tag::RESTROOM)
        );

        // Running the 3D Gizmos trajectory system under MinimalPlugins (no GizmoPlugin) must never panic.
        let mut app = App::new();
        app.insert_resource(Expedition::test_instance(Sandbox::new(42)))
            .insert_resource(life_sim_hud::LifeSimHudState::new(true, 3))
            .init_resource::<life_sim_hud::ResidentFollowCamState>()
            .add_systems(Update, draw_inspected_npc_trajectory_gizmos);
        app.update();
    }

    #[test]
    fn wave6_v400_non_grid_archviz_camera_stays_strictly_inside_building_obb() {
        let mut world = Sandbox::new_region_with_features(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            worldgen::regional::WorldFeatures::for_version(
                worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            ),
        )
        .expect("v400 regional sandbox");
        let target = match world.worldgen() {
            sandbox_world::WorldSource::Region(region) => region
                .non_grid_towns()
                .iter()
                .flat_map(|t| t.buildings.iter().copied())
                .find_map(|b| {
                    let fix = region.non_grid_interior_fixtures(b.id)?;
                    Some((b, fix.entry))
                }),
            _ => None,
        };
        let (ng, entry_pt) = target.expect("v400 non-grid building");
        assert!(world.teleport_to_storey(worldgen::storeys::StoreyPosition {
            point: entry_pt,
            level: 0,
        }));
        assert!(world.active_non_grid_building().is_some());
        assert!(world.is_indoors());

        let mut exp = Expedition::test_instance(world);
        exp.camera_mode = CameraMode::ArchVizPerspective;
        exp.force_exterior = false;
        assert!(
            !should_allow_occlusion_cue(&exp),
            "occlusion cue must stay hidden inside open v400 non-grid interior"
        );

        let ro = ground(exp.render_origin);
        let cam_anchor = explorer_position(&exp.world) - ro;
        let pose = archviz_camera_pose(&exp, cam_anchor);
        let c = ng.obb.angle_rad.cos();
        let s = ng.obb.angle_rad.sin();
        let check_inside = |eye: Vec3, margin: f64| {
            let wx = f64::from(eye.x + ro.x);
            let wz = f64::from(eye.z + ro.z);
            let dx = wx - ng.obb.center[0];
            let dz = wz - ng.obb.center[1];
            let lx = (dx * c + dz * s).abs();
            let lz = (-dx * s + dz * c).abs();
            assert!(
                lx <= ng.obb.half_extents[0] - margin + 1e-3
                    && lz <= ng.obb.half_extents[1] - margin + 1e-3,
                "ArchViz indoor eye local ({lx:.2}, {lz:.2}) must stay inside OBB half_extents ({:.2}, {:.2}) - {margin:.2}",
                ng.obb.half_extents[0],
                ng.obb.half_extents[1]
            );
        };
        check_inside(pose.translation, 0.30);

        // Even an extreme exterior desired eye must be clamped strictly back inside `ng.obb`.
        let far_outside = pose.translation + Vec3::new(25.0, 4.0, -25.0);
        let cleared = archviz_camera_occlusion_clear(&exp, cam_anchor, far_outside);
        check_inside(cleared, 0.25);
    }

    #[test]
    fn wave7_possess_npc_clears_buffers_glides_near_and_rebases_far() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = Sandbox::new_region_with_features(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            worldgen::regional::WorldFeatures::for_version(
                worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            ),
        )
        .expect("v400 regional sandbox");
        world.populate_regional_living_world(32);
        let start_pt = world.player();
        let near_id = (1..world.agents.len())
            .map(|i| sandbox_world::agents::AgentId(i as u32))
            .find(|&id| world.agents.is_alive(id))
            .expect("live NPC for near possess");
        let far_id = (1..world.agents.len())
            .map(|i| sandbox_world::agents::AgentId(i as u32))
            .find(|&id| id != near_id && world.agents.is_alive(id))
            .expect("second live NPC for far possess");
        // Place near_id within 12 m (< 48 m glide) and far_id at +96 m (>= 48 m rebase).
        if let Some(k) = world.agents.get_kinematic_mut(near_id) {
            k.pos_x = start_pt.x + 10;
            k.pos_y = start_pt.y + 4;
            k.level = 0;
        }
        if let Some(k) = world.agents.get_kinematic_mut(far_id) {
            k.pos_x = start_pt.x + 96;
            k.pos_y = start_pt.y + 12;
            k.level = 0;
        }

        let mut app = App::new();
        let mut exp = Expedition::test_instance(world);
        exp.path.push_back(Point::new(start_pt.x + 1, start_pt.y));
        exp.camera_focus = Some(Vec3::new(1.0, 0.0, 1.0));
        exp.step_cooldown = 0.12;
        let epoch0 = exp.view_restore_epoch;
        app.insert_resource(exp);
        app.init_resource::<HorizonNavState>();
        app.init_resource::<ExplorerLocomotion>();
        app.init_resource::<life_sim_hud::ResidentFollowCamState>();
        app.init_resource::<gameplay::InventoryPanel>();
        app.insert_resource(gameplay_panel::GameplayPanelState::new(false, 0));
        let player_ent = app
            .world_mut()
            .spawn((
                explorer_figure::ExplorerCc0Player {
                    agent_id: sandbox_world::agents::AgentId(0),
                    world_seed: 42,
                    clothing_state: sandbox_world::routines::atomic::ClothingState::Everyday,
                    outdoors: true,
                    precip: sandbox_world::PrecipitationState::None,
                    l_hand_ent: None,
                    r_hand_ent: None,
                    head_ent: None,
                    spine1_ent: None,
                },
                unified_motion::ActorSimLink::new(sandbox_world::agents::AgentId(0)),
            ))
            .id();

        // 1. Near possess (< 48 m): smooth glide (camera_snap == false), buffers cleared, rig rebound.
        let near_dist = app
            .world_mut()
            .run_system_once(
                move |mut commands: Commands,
                      mut exp: ResMut<Expedition>,
                      mut nav: ResMut<HorizonNavState>,
                      mut loco: ResMut<ExplorerLocomotion>,
                      mut follow: ResMut<life_sim_hud::ResidentFollowCamState>,
                      mut inv: ResMut<gameplay::InventoryPanel>,
                      mut gp: ResMut<gameplay_panel::GameplayPanelState>,
                      mut pq: Query<(
                    &mut explorer_figure::ExplorerCc0Player,
                    Option<&mut unified_motion::ActorSimLink>,
                )>| {
                    possess_npc_in_client(
                        &mut commands,
                        &mut exp,
                        near_id,
                        Some(&mut nav),
                        Some(&mut loco),
                        Some(&mut follow),
                        Some(&mut inv),
                        Some(&mut gp),
                        Some(&mut pq),
                    )
                },
            )
            .expect("near possess system")
            .expect("near possess ok");
        assert!(near_dist < POSSESS_CAMERA_SNAP_DISTANCE_M);
        {
            let exp = app.world().resource::<Expedition>();
            assert_eq!(exp.world.active_protagonist_id(), near_id);
            assert!(exp.path.is_empty());
            assert!(exp.camera_focus.is_none());
            assert_eq!(exp.view_restore_epoch, epoch0 + 1);
            assert!(
                !exp.camera_snap,
                "near possess (< 48 m) must smoothly glide camera"
            );
        }
        assert_eq!(
            app.world()
                .get::<explorer_figure::ExplorerCc0Player>(player_ent)
                .expect("player rig")
                .agent_id,
            near_id
        );
        assert_eq!(
            app.world()
                .get::<unified_motion::ActorSimLink>(player_ent)
                .expect("ActorSimLink")
                .agent_id(),
            near_id
        );

        // 2. Far possess (>= 48 m): render_origin rebased + camera_snap == true.
        let far_dist = app
            .world_mut()
            .run_system_once(
                move |mut commands: Commands,
                      mut exp: ResMut<Expedition>,
                      mut nav: ResMut<HorizonNavState>,
                      mut loco: ResMut<ExplorerLocomotion>,
                      mut follow: ResMut<life_sim_hud::ResidentFollowCamState>,
                      mut inv: ResMut<gameplay::InventoryPanel>,
                      mut gp: ResMut<gameplay_panel::GameplayPanelState>,
                      mut pq: Query<(
                    &mut explorer_figure::ExplorerCc0Player,
                    Option<&mut unified_motion::ActorSimLink>,
                )>| {
                    possess_npc_in_client(
                        &mut commands,
                        &mut exp,
                        far_id,
                        Some(&mut nav),
                        Some(&mut loco),
                        Some(&mut follow),
                        Some(&mut inv),
                        Some(&mut gp),
                        Some(&mut pq),
                    )
                },
            )
            .expect("far possess system")
            .expect("far possess ok");
        assert!(far_dist >= POSSESS_CAMERA_SNAP_DISTANCE_M);
        let exp = app.world().resource::<Expedition>();
        assert_eq!(exp.world.active_protagonist_id(), far_id);
        assert!(
            exp.camera_snap,
            "far possess (>= 48 m) must snap & rebase origin"
        );
        assert_eq!(exp.render_origin, exp.world.player().chunk().origin());
        assert!(exp.origin_shifts >= 1);
    }

    #[test]
    fn wave7_natural_cadence_curve_and_pavement_grounding_match_specs() {
        assert!((assembly_view::PAVEMENT_HEIGHT - 0.065).abs() < 1e-6);
        assert!(explorer_step_seconds(true, false) < explorer_step_seconds(false, false));
        assert!(explorer_step_seconds(false, false) < explorer_step_seconds(false, true));
    }

    #[test]
    fn rendered_walkable_surface_y_grounds_cable_stayed_crossing_deck_and_non_grid_datum() {
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
        );
        features.megaprojects = true;
        let world = Sandbox::new_region_with_features(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            features,
        )
        .expect("v400 regional sandbox with megaprojects");
        let sandbox_world::WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };

        // 1. CableStayedCrossing deck & portal grounding: protagonist stands flush on the deck,
        //    never thigh-deep on raw riverbed/bank terrain underneath.
        let crossing = region
            .megaproject_of_kind(worldgen::regional::MegaKind::CableStayedCrossing)
            .expect("v400 region must contain a CableStayedCrossing");
        let anchor_origin = crossing.anchor.chunk().origin();
        let anchor_local = ground_rel(crossing.anchor, anchor_origin);
        let anchor_surface =
            rendered_walkable_surface_y(&world, anchor_origin, anchor_local.x, anchor_local.z);
        let expected_mid = crossing.water_level_m + crossing.deck_clearance_m + 0.03;
        assert!(
            anchor_surface >= expected_mid - 0.10,
            "CableStayedCrossing mid-span rendered_walkable_surface_y ({anchor_surface}) must ground onto deck ({expected_mid})"
        );

        let portal = crossing.portals[0].point;
        let portal_origin = portal.chunk().origin();
        let portal_local = ground_rel(portal, portal_origin);
        let portal_surface =
            rendered_walkable_surface_y(&world, portal_origin, portal_local.x, portal_local.z);
        let expected_portal_min = crossing.water_level_m + 0.55;
        assert!(
            portal_surface >= expected_portal_min - 0.05,
            "CableStayedCrossing portal surface ({portal_surface}) must sit flush on portal deck (>= {expected_portal_min})"
        );

        // 2. Non-grid road & sidewalk datum: aligned to continuous `TerrainSurface` (+0.02 / +0.10 m)
        //    without phantom endpoint-only linear chord cliffs.
        if let Some(edge) = region
            .non_grid_towns()
            .iter()
            .flat_map(|t| t.edges.iter())
            .find(|e| {
                e.points.len() >= 2 && worldgen::regional::road_tier_walk_width_m(e.tier) > 0.0
            })
        {
            let a = edge.points[0];
            let b = edge.points[1];
            let mx = 0.5 * (a[0] + b[0]);
            let mz = 0.5 * (a[1] + b[1]);
            let vx = b[0] - a[0];
            let vz = b[1] - a[1];
            let len = vx.hypot(vz).max(1e-4);
            let nx = -vz / len;
            let nz = vx / len;
            let hw = f64::from(edge.tier.half_width_m());
            let walk_w = worldgen::regional::road_tier_walk_width_m(edge.tier);

            let origin = Point::new(mx.round() as i32, mz.round() as i32)
                .chunk()
                .origin();
            let road_lx = (mx - f64::from(origin.x)) as f32;
            let road_lz = (mz - f64::from(origin.y)) as f32;
            let road_base = terrain_y(&world, origin, road_lx, road_lz);
            let road_surf = rendered_walkable_surface_y(&world, origin, road_lx, road_lz);
            assert!(
                road_surf >= road_base + NON_GRID_ROAD_SURFACE_OFFSET_M - 1e-4,
                "non-grid road surface ({road_surf}) must sit at least +0.02 m above TerrainSurface ({road_base})"
            );

            let sw_off = hw + walk_w * 0.5;
            let sw_lx = (mx + nx * sw_off - f64::from(origin.x)) as f32;
            let sw_lz = (mz + nz * sw_off - f64::from(origin.y)) as f32;
            let sw_base = terrain_y(&world, origin, sw_lx, sw_lz);
            let sw_surf = rendered_walkable_surface_y(&world, origin, sw_lx, sw_lz);
            assert!(
                sw_surf >= sw_base + NON_GRID_ROAD_SURFACE_OFFSET_M - 1e-4,
                "non-grid sidewalk surface ({sw_surf}) must align to TerrainSurface datum ({sw_base})"
            );
        }
    }

    #[test]
    fn cable_bridge_visit_spawn_and_archviz_camera_clear_all_pylon_aabbs() {
        for seed in [42_u64, DEFAULT_SEED] {
            let opts = Options::parse_args(
                [
                    "--seed",
                    &seed.to_string(),
                    "--visit",
                    "cable-bridge",
                    "--camera-mode",
                    "archviz",
                ]
                .into_iter()
                .map(String::from),
            )
            .expect("parse cable-bridge archviz options");
            let exp = build_ordinary_expedition(&opts).expect("build cable-bridge expedition");
            assert_eq!(
                exp.world.generation_version(),
                worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
                "seed {seed}: --visit cable-bridge must promote to modern v400"
            );
            let sandbox_world::WorldSource::Region(region) = exp.world.worldgen() else {
                panic!("expected regional world");
            };
            let plan = region
                .megaproject_of_kind(worldgen::regional::MegaKind::CableStayedCrossing)
                .expect("CableStayedCrossing plan");
            let ro = exp.render_origin;
            let cam_anchor = explorer_position(&exp.world) - ground(ro);
            let pose = archviz_camera_pose(&exp, cam_anchor);
            let cleared = archviz_camera_occlusion_clear(&exp, cam_anchor, pose.translation);

            let player_pt = exp.world.player();
            let player_y = rendered_walkable_surface_y(&exp.world, ro, cam_anchor.x, cam_anchor.z);
            assert!(
                plan.covers_bridge_deck(player_pt),
                "seed {seed}: bridge spawn {player_pt:?} must lie on walkable bridge deck"
            );
            assert!(
                !assembly_view::megaprojects::cable_stayed_crossing_point_hits_solid(
                    plan,
                    f64::from(player_pt.x),
                    player_y + 1.55,
                    f64::from(player_pt.y),
                    0.45,
                ),
                "seed {seed}: bridge spawn point must not intersect any pylon/abutment AABB"
            );
            for (label, eye) in [("archviz_pose", pose.translation), ("cleared_eye", cleared)] {
                let wx = f64::from(ro.x) + f64::from(eye.x);
                let wz = f64::from(ro.y) + f64::from(eye.z);
                assert!(
                    !assembly_view::megaprojects::cable_stayed_crossing_point_hits_solid(
                        plan, wx, eye.y, wz, 0.40,
                    ),
                    "seed {seed}: {label} ({wx:.1}, {:.1}, {wz:.1}) must not intersect any bridge pylon AABB",
                    eye.y
                );
            }
            // Camera must look along the cable-stayed span toward mid-span & towers.
            let cam_fwd = (pose.rotation * Vec3::NEG_Z).xz().normalize_or_zero();
            let eye_wx = f64::from(ro.x) + f64::from(pose.translation.x);
            let eye_wz = f64::from(ro.y) + f64::from(pose.translation.z);
            let to_anchor = Vec2::new(
                (f64::from(plan.anchor.x) - eye_wx) as f32,
                (f64::from(plan.anchor.y) - eye_wz) as f32,
            )
            .normalize_or_zero();
            assert!(
                cam_fwd.dot(to_anchor) > 0.85,
                "seed {seed}: bridge ArchViz camera must aim down the span toward towers/river (dot={:.3})",
                cam_fwd.dot(to_anchor)
            );
        }
    }

    #[test]
    fn driven_sedan_archviz_visit_and_chase_camera_clear_road_and_terrain() {
        let opts = Options::parse_args(
            [
                "--seed",
                "42",
                "--visit",
                "car-cutaway",
                "--camera-mode",
                "archviz",
            ]
            .into_iter()
            .map(String::from),
        )
        .expect("parse car-cutaway archviz options");
        let mut exp = build_ordinary_expedition(&opts).expect("build car-cutaway expedition");
        assert_eq!(
            exp.world.generation_version(),
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION
        );
        let driven = exp
            .world
            .driven_vehicle()
            .expect("car-cutaway must board driven sedan");
        assert_eq!(driven.kind, sandbox_world::nav::VehicleKind::Car);
        let ro = exp.render_origin;
        let heading = vehicle_seat_heading(&exp.world).expect("sedan seat heading");
        let rel = ground_rel(driven.position, ro);
        let veh_pose = assembly_view::parking::vehicle_grounded_pose_for_world(
            &exp.world,
            ro,
            assembly_view::parking::DrivenVisualKind::Car,
            rel.x,
            rel.z,
            heading,
            true,
        );
        // Every wheel contact point must sit above the local walkable surface.
        for (lx, lz) in [
            (0.80_f32, 1.44_f32),
            (-0.80, 1.44),
            (0.80, -1.44),
            (-0.80, -1.44),
        ] {
            let wp = veh_pose.transform_point(Vec3::new(lx, 0.0, lz));
            let surf = rendered_walkable_surface_y(&exp.world, ro, wp.x, wp.z);
            assert!(
                wp.y >= surf - 0.01,
                "driven sedan wheel ({lx}, {lz}) y={:.3} sank below surface {surf:.3}",
                wp.y
            );
        }
        // Chase camera behind driven sedan must clear terrain along the arm.
        let rider = vehicle_rider_position(&exp.world, ro).expect("sedan driver seat");
        let cam_pose = archviz_camera_pose_with_vehicle_heading(&exp, rider, Some(heading));
        let cam_ground = rendered_walkable_surface_y(
            &exp.world,
            ro,
            cam_pose.translation.x,
            cam_pose.translation.z,
        );
        assert!(
            cam_pose.translation.y >= cam_ground + 1.30,
            "ArchViz chase camera y={:.2} must clear terrain behind car ({cam_ground:.2})",
            cam_pose.translation.y
        );
        // Orbit around the car, including a narrow lens and both rear quarters.
        // A camera-relative seat correction used to pull the subject off axis.
        exp.archviz_pitch_deg = 0.0;
        exp.archviz_yaw_deg = None;
        exp.camera_orbit_elapsed = 12.0;
        for fov in [20.0_f32, 46.0, 70.0] {
            exp.archviz_fov_deg = fov;
            let tan = (fov.to_radians() * 0.5).tan();
            for orbit in [0.0, 35.0, -35.0, 90.0, 180.0] {
                exp.camera_orbit_deg = orbit;
                let cam = archviz_camera_pose_with_vehicle_heading(&exp, rider, Some(heading));
                let local = |p| cam.rotation.inverse() * (p - cam.translation);
                let center = local(veh_pose.translation);
                assert!(
                    center.x.abs() < 0.025,
                    "off axis by {} m on {orbit} deg orbit",
                    center.x
                );
                for x in [-0.86, 0.86] {
                    for z in [-2.46, 2.46] {
                        let bumper = local(veh_pose.transform_point(Vec3::new(x, 0.20, z)));
                        let half_height = -bumper.z * tan;
                        assert!(
                            bumper.y.abs() < half_height && bumper.x.abs() < half_height * 1.6,
                            "cropped bumper {bumper:?} at fov {fov} and orbit {orbit}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn visit_presets_promote_to_v400_respect_cli_flags_and_satisfy_rain_and_winter_criteria() {
        let parse = |args: &str| {
            Options::parse_args(args.split_whitespace().map(String::from))
                .unwrap_or_else(|e| panic!("failed to parse `{args}`: {e}"))
        };

        // 1. WetPuddles: modern v400, active plaza rain crowd default, raining, protagonist umbrella.
        let rain_opts = parse("--seed 42 --visit wet-puddles --camera-mode archviz");
        assert_eq!(rain_opts.crowd, Some(64));
        let rain_exp = build_ordinary_expedition(&rain_opts).expect("wet-puddles expedition");
        assert_eq!(
            rain_exp.world.generation_version(),
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            "wet-puddles must resolve to modern v400 instead of stale v215"
        );
        assert!(
            rain_exp.world.weather().is_raining(),
            "wet-puddles must produce active liquid rain"
        );
        assert!(
            rain_exp
                .world
                .protagonist_item_count(sandbox_world::stock::ItemKind::Umbrella)
                >= 1,
            "wet-puddles protagonist should carry an umbrella"
        );

        // 2. WinterSnow: rural winter homestead/street, sub-freezing <= -2.0°C at 08:30 ColdSnap.
        let snow_opts = parse("--seed 42 --visit winter-snow --camera-mode archviz");
        let snow_exp = build_ordinary_expedition(&snow_opts).expect("winter-snow expedition");
        assert_eq!(
            snow_exp.world.generation_version(),
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION
        );
        let snow_weather = snow_exp.world.weather();
        assert_eq!(snow_weather.kind, sandbox_world::WeatherKind::ColdSnap);
        assert_eq!(snow_exp.world.world_clock().minute_of_day, 8 * 60 + 30);
        assert!(
            snow_weather.ambient_temp_c() <= -2.0,
            "winter-snow must site at a genuinely sub-freezing location (<= -2.0°C), got {:.1}°C",
            snow_weather.ambient_temp_c()
        );
        let snow_profile = assembly_view::non_grid::evaluate_active_winter_snow(
            &snow_exp.world,
            30.0,
            snow_exp.world.seed(),
        );
        assert!(
            snow_profile.active && snow_profile.ground_snow_depth_m >= 0.10,
            "winter-snow must activate roof/ground snowpack, got {snow_profile:?}"
        );

        // 3. Explicit CLI flags (--world-version, --hour, --weather, --crowd, --camera-mode)
        //    must ALWAYS override preset defaults.
        let custom_opts = parse(
            "--seed 42 --visit winter-snow --world-version 300 --camera-mode iso --hour 19.5 --weather clear --crowd 12",
        );
        assert_eq!(custom_opts.world_version, Some(300));
        assert_eq!(custom_opts.camera_mode, CameraMode::Orthographic);
        assert_eq!(custom_opts.crowd, Some(12));
        let custom_exp = build_ordinary_expedition(&custom_opts).expect("custom override build");
        assert_eq!(
            custom_exp.world.generation_version(),
            worldgen::regional::PCG_V2_REGION_GENERATOR_VERSION
        );
        assert_eq!(custom_exp.world.world_clock().minute_of_day, 19 * 60 + 30);
        assert_eq!(
            custom_exp.world.weather().kind,
            sandbox_world::WeatherKind::Clear
        );

        let legacy_opts = parse("--seed 42 --visit wet-puddles --world-version 215");
        let legacy_exp = build_ordinary_expedition(&legacy_opts).expect("explicit v215 build");
        assert_eq!(
            legacy_exp.world.generation_version(),
            worldgen::regional::REGION_GENERATOR_VERSION
        );
    }

    #[test]
    fn wave12_root_glue_plan_camera_civic_framing_and_sunlight_hud_hook() {
        let parse = |s: &str| {
            Options::parse_args(s.split_whitespace().map(String::from)).expect("valid CLI")
        };

        // 1. `--camera-mode plan` sets `plan_mode` on `Orthographic` and computes nadir `PlanCameraPose`.
        let plan_opts = parse("--seed 42 --visit seated-dining --camera-mode plan");
        assert_eq!(plan_opts.camera_mode, CameraMode::Orthographic);
        assert!(plan_opts.plan_mode);
        let mut plan_exp = build_ordinary_expedition(&plan_opts).expect("seated-dining plan exp");
        let player = explorer_position(&plan_exp.world) - ground(plan_exp.render_origin);
        let plan_pose = compute_active_plan_camera_pose(&plan_exp, player, 1440.0 / 900.0);
        assert!(
            plan_pose.transform.forward().y < -0.999,
            "plan camera must look strictly nadir (-Y), got {:?}",
            plan_pose.transform.forward()
        );
        assert!(
            plan_pose.ortho_scale >= 0.45 && plan_pose.ortho_scale <= 3.0,
            "plan ortho scale must frame tavern footprint cleanly, got {}",
            plan_pose.ortho_scale
        );

        // 2. Physical `compute_direct_sunlight_hours_day` populates interior sunlight & area readout.
        let (sun_report, area_m2) = compute_active_interior_sunlight_report(&plan_exp)
            .expect("seated-dining must produce physical direct-sunlight report");
        assert!(
            sun_report.hours_day > 0.5 && sun_report.hours_day <= 16.0,
            "expected realistic direct sunlight hours, got {sun_report:?}"
        );
        assert!(
            area_m2 >= 16.0,
            "expected realistic tavern area m², got {area_m2}"
        );
        plan_exp.force_exterior = true;
        assert!(
            compute_active_interior_sunlight_report(&plan_exp).is_none(),
            "forced exterior must clear interior sunlight hook"
        );

        // 3. `CivicGroupCircle` ArchViz pose frames the reflecting basin & huddle clear of foreground occlusion.
        let civic_opts =
            parse("--seed 42 --visit civic-group-circle --camera-mode archviz --hour 16.5");
        let civic_exp = build_ordinary_expedition(&civic_opts).expect("civic-group-circle exp");
        let civic_pose =
            civic_group_circle_archviz_pose(&civic_exp).expect("civic-group-circle archviz pose");
        if let sandbox_world::WorldSource::Region(region) = civic_exp.world.worldgen()
            && let Some(plaza) =
                region.first_third_place(worldgen::regional::ThirdPlaceKind::CivicPlaza)
        {
            let ro = ground(civic_exp.render_origin);
            let huddle_local = Vec2::new(
                plaza.spawn_point.x as f32 + 3.25 - ro.x,
                plaza.spawn_point.y as f32 - 3.15 - ro.z,
            );
            let eye_xz = civic_pose.translation.xz();
            let dist_huddle = eye_xz.distance(huddle_local);
            assert!(
                dist_huddle >= 5.5,
                "civic-group-circle lens must stay >= 5.5 m from huddle to avoid foreground torso occlusion, got {dist_huddle:.2} m"
            );
            let fwd_xz = civic_pose.forward().xz().normalize_or_zero();
            let to_huddle = (huddle_local - eye_xz).normalize_or_zero();
            assert!(
                fwd_xz.dot(to_huddle) >= 0.85,
                "civic-group-circle lens must keep PlazaCouncilHuddle well inside horizontal FOV, dot={:.3}",
                fwd_xz.dot(to_huddle)
            );
        }
    }
}
