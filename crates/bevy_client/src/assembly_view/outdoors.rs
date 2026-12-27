//! Project the habitat of streamed ground chunks. Plants attach to the chunk
//! entity, while a moving animal keeps its identity when it crosses a seam.
use super::{
    Batch, ViewAssets, canopy, color, corner_commons, ground, ground_rel, terrain_y, tract,
    visual_sample, wildlife_models,
};
use crate::{
    Expedition,
    assembly_view::{Lod, WorldSource},
    site_observation::Observation,
};
use bevy::{
    ecs::system::SystemParam,
    gltf::GltfAssetLabel,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
    tasks::{AsyncComputeTaskPool, Task, block_on, futures_lite::future},
    world_serialization::WorldAsset,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;
use std::time::Duration;

/// Strict per-frame cap on outdoor chunk commits on the main thread (eliminates multi-chunk
/// traversal p99 spikes from 15 ms -> <= 1.5 ms).
pub const MAX_OUTDOOR_COMMITS_PER_FRAME: usize = 2;
/// Hard main-thread time budget for committing prebuilt outdoor chunks each frame.
pub const OUTDOOR_COMMIT_BUDGET: Duration = Duration::from_micros(1_500);
/// Maximum concurrent `AsyncComputeTaskPool` outdoor meshing/filtering tasks.
pub const MAX_INFLIGHT_OUTDOOR_PREP_TASKS: usize = 8;

/// Returns `true` when `outdoors::sync` is still within its strict per-frame commit cap
/// (`<= 2` chunks and `<= 1.5 ms` budget after the first chunk).
#[inline]
pub fn outdoor_commit_budget_allows(committed_this_frame: usize, elapsed: Duration) -> bool {
    committed_this_frame < MAX_OUTDOOR_COMMITS_PER_FRAME
        && (committed_this_frame == 0 || elapsed < OUTDOOR_COMMIT_BUDGET)
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct GrassWindExt {
    #[uniform(100)]
    pub wind_params: Vec4,
}

impl MaterialExtension for GrassWindExt {
    fn vertex_shader() -> ShaderRef {
        "embedded://bevy_client/assembly_view/outdoors/grass_wind.wesl".into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        "embedded://bevy_client/assembly_view/outdoors/grass_wind.wesl".into()
    }

    fn enable_prepass() -> bool {
        // Matching wind-displaced depth, normal, and motion-vector prepass preserves
        // natural ambient occlusion and crisp TAA without swaying mismatch blotches.
        true
    }

    fn enable_shadows() -> bool {
        false
    }
}

pub(crate) type GrassWindMaterial = ExtendedMaterial<StandardMaterial, GrassWindExt>;
use std::{
    collections::{BTreeMap, BTreeSet},
    f32::consts::{FRAC_PI_2, PI, TAU},
    time::Instant,
};
use worldgen::{
    ChunkCoord, Point,
    ecology::{AnimalPose, EcologyChunk, PlantKind, Species},
    regional::{
        CIVIC_PLANTING_FIT_REGION_GENERATOR_VERSION, CIVIC_PLANTING_REGION_GENERATOR_VERSION,
        DISTRICT_CANOPY_REGION_GENERATOR_VERSION, HABITAT_COVER_REGION_GENERATOR_VERSION,
        MANAGED_PARK_REGION_GENERATOR_VERSION, PARK_PLANTING_FIT_REGION_GENERATOR_VERSION,
        ParkPlant, ParkPlantKind,
    },
};

#[path = "outdoors/batched_cards.rs"]
mod batched_cards;
#[path = "outdoors/habitat_cover.rs"]
mod habitat_cover;
#[path = "outdoors/highstreet_cover.rs"]
mod highstreet_cover;

pub(crate) fn tile_is_paved_hardscape(
    region: &worldgen::regional::RegionalWorld,
    pt: Point,
) -> bool {
    region.residential_drive_at(pt).is_some()
        || region.parking_pavement_at(pt)
        || region.residential_front_walk_at(pt).is_some()
        || region.residential_front_garden_at(pt).is_some()
}

pub(crate) use habitat_cover::mesh as habitat_cover_mesh;
pub(crate) use highstreet_cover::mesh as highstreet_cover_mesh;

#[derive(Component)]
pub(crate) struct OutdoorAnimal;

pub(crate) fn install(app: &mut App) {
    bevy::asset::embedded_asset!(app, "outdoors/grass_wind.wesl");
    if !app.is_plugin_added::<MaterialPlugin<GrassWindMaterial>>() {
        app.add_plugins(MaterialPlugin::<GrassWindMaterial>::default());
    }
    canopy::install(app);
    app.add_systems(Startup, load)
        .init_resource::<OutdoorScene>()
        .add_systems(
            PostUpdate,
            (sync, sway)
                .chain()
                .before(bevy::transform::TransformSystems::Propagate)
                .run_if(resource_exists::<Expedition>),
        );
}

#[derive(Resource)]
struct FieldAssets {
    trees: canopy::TreeAssets,
    plants: [Handle<Mesh>; 4],
    botanical: Handle<GrassWindMaterial>,
    civic_flowers: Handle<WorldAsset>,
    highstreet_cover: Handle<GrassWindMaterial>,
    fauna: BTreeMap<Species, Handle<Mesh>>,
    coat: Handle<StandardMaterial>,
    ripple: Handle<Mesh>,
    water: Handle<StandardMaterial>,
}

fn load(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut wind_materials: ResMut<Assets<GrassWindMaterial>>,
) {
    let plants = std::array::from_fn(|i| meshes.add(batched_cards::prototype(i)));
    let fauna = [Species::Hare, Species::Grouse, Species::Mallard]
        .into_iter()
        .map(|species| (species, meshes.add(wildlife_models::animal_mesh(species))))
        .collect();
    let load_understory = |channel: &str, is_srgb: bool| {
        let path = format!("kits/vegetation/prairie-understory-{channel}.ktx2");
        server
            .load_builder()
            .with_settings(move |s: &mut ImageLoaderSettings| {
                s.is_srgb = is_srgb;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::ClampToEdge,
                    address_mode_v: ImageAddressMode::ClampToEdge,
                    anisotropy_clamp: 8,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(path)
    };
    let has_understory_arm = super::weathering::asset_file_exists(
        std::path::Path::new("assets"),
        "kits/vegetation/prairie-understory-arm.ktx2",
    );
    let understory_arm = has_understory_arm.then(|| load_understory("arm", false));

    commands.insert_resource(FieldAssets {
        trees: canopy::TreeAssets::load(&server, &mut meshes, &mut materials),
        plants,
        fauna,
        civic_flowers: server
            .load(GltfAssetLabel::Scene(0).from_asset("kits/models/civic82-flowering-clump.glb")),
        botanical: wind_materials.add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: seasonal_foliage_base_color(sandbox_world::Season::Summer),
                base_color_texture: Some(load_understory("Diffuse", true)),
                // Crossed vertical cards carry skyward (+Y) root normals without ATTRIBUTE_TANGENT;
                // tangent-frame screen derivatives collapse when N || dP/dv, so omit normal maps here.
                normal_map_texture: None,
                metallic_roughness_texture: understory_arm,
                alpha_mode: AlphaMode::Mask(0.45),
                opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
                cull_mode: None,
                // Keep skyward (+Y) normals unflipped on backfaces so opposite blade sides stay sunlit.
                double_sided: false,
                perceptual_roughness: if has_understory_arm { 0.92 } else { 0.84 },
                metallic: 0.0,
                reflectance: 0.24,
                diffuse_transmission: 0.0,
                ..default()
            },
            extension: GrassWindExt {
                wind_params: Vec4::new(0.0, 0.052, 2.15, 0.0),
            },
        }),
        highstreet_cover: wind_materials.add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: seasonal_foliage_base_color(sandbox_world::Season::Summer),
                opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
                cull_mode: None,
                // Keep skyward (+Y) normals unflipped on backfaces so opposite grass blades stay sunlit.
                double_sided: false,
                perceptual_roughness: 0.84,
                reflectance: 0.20,
                diffuse_transmission: 0.0,
                ..default()
            },
            extension: GrassWindExt {
                wind_params: Vec4::new(0.0, 0.056, 2.20, 0.0),
            },
        }),
        coat: materials.add(StandardMaterial {
            perceptual_roughness: 0.93,
            ..default()
        }),
        ripple: meshes.add(wildlife_models::wake_mesh()),
        water: materials.add(StandardMaterial {
            base_color: Color::srgba(0.73, 0.89, 0.87, 0.49),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            cull_mode: None,
            ..default()
        }),
    });
}

#[derive(Component)]
struct Stem {
    yaw: f32,
    phase: f32,
    bend: f32,
}

impl Stem {
    fn rotation(&self, time: f32) -> Quat {
        let gust =
            (time * 1.41 + self.phase).sin() + 0.38 * (time * 2.27 + self.phase * 0.37).sin();
        Quat::from_rotation_z(self.bend * gust) * Quat::from_rotation_y(self.yaw)
    }
}

fn plant_index(kind: PlantKind) -> usize {
    match kind {
        PlantKind::MeadowGrass => 0,
        PlantKind::Wildflower => 1,
        PlantKind::Reed => 2,
        PlantKind::Fern => 3,
    }
}

/// Exclusion bitflags stored per `0.5 m` cell inside [`FoliageExclusionGrid`].
pub const EXCLUSION_NONE: u8 = 0;
/// Paved road & sidewalk splines plus shoulder buffer.
pub const EXCLUSION_ROAD: u8 = 1 << 0;
/// Building footprints, slabs, porches & doorway thresholds.
pub const EXCLUSION_BUILDING: u8 = 1 << 1;
/// Water basins & submerged stream beds.
pub const EXCLUSION_WATER: u8 = 1 << 2;
/// Tall-tree trunk / root collar exclusion disc.
pub const EXCLUSION_TREE_TRUNK: u8 = 1 << 3;
/// Combined hardscape & water exclusion mask (blocks both canopy trees and understory foliage).
pub const EXCLUSION_HARDSCAPE_MASK: u8 = EXCLUSION_ROAD | EXCLUSION_BUILDING | EXCLUSION_WATER;
/// Combined hard exclusion mask blocking any understory foliage root.
pub const EXCLUSION_ANY_HARD: u8 = EXCLUSION_HARDSCAPE_MASK | EXCLUSION_TREE_TRUNK;

const EXCLUSION_GRID_CELL_M: f32 = 0.5;
const EXCLUSION_GRID_INV_CELL: f32 = 2.0;
const EXCLUSION_GRID_HALF_CELL: f32 = 0.25;
const EXCLUSION_GRID_PAD_M: i32 = 4;
const EXCLUSION_GRID_SIDE: usize = 64;
const EXCLUSION_GRID_CELLS: usize = EXCLUSION_GRID_SIDE * EXCLUSION_GRID_SIDE;
const _: () = assert!(
    ((worldgen::CHUNK_SIZE + 2 * EXCLUSION_GRID_PAD_M) as usize) * 2 == EXCLUSION_GRID_SIDE
);

/// ForestTools-inspired smart ecological habitat cluster group classifying finished-habitat
/// micro-sites to drive organic species balance, density, and understory structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HabitatClusterKind {
    /// Dappled shade beneath tall tree crowns: shade-loving ferns, mossy wood-grass, moderated
    /// turf density, and zero shrubs placed inside trunk cores.
    MotherTreeUnderstory,
    /// Moist streamside / shoreline banks: lush sedge skirts, tall reeds, cattails, and bank
    /// wildflowers strictly outside submerged water basins.
    RiparianSedgeCluster,
    /// Sunlit well-drained meadows on gentle slopes: grass spires and seasonal wildflower/clover
    /// drifts.
    MeadowWildflowerDrift,
    /// Woodland-to-meadow ecotone margins and sloped woodland shoulders: layered tall sedge,
    /// fern, and herbaceous woodland-edge clusters.
    WoodlandEdgeShrubs,
}

/// Finished-habitat micro-site reading sampled at a candidate foliage root.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HabitatSample {
    /// Local soil/riparian moisture in `[0.0, 1.0]`.
    pub moisture: f32,
    /// Local terrain gradient magnitude (`rise / run`, clamped `[0.0, 1.5]`).
    pub slope: f32,
    /// Overhead tall-tree canopy shade in `[0.0, 1.0]` queried in `O(1)` from [`FoliageExclusionGrid`].
    pub canopy_shade: f32,
    /// Ground elevation above local datum (`m`).
    pub altitude: f32,
}

/// Deterministic density & species weights derived from a [`HabitatClusterKind`] and [`HabitatSample`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HabitatClusterProfile {
    pub kind: HabitatClusterKind,
    pub grass_density_mul: f32,
    pub fern_weight: f32,
    pub wildflower_weight: f32,
    pub sedge_weight: f32,
    pub edge_shrub_weight: f32,
    pub height_scale: f32,
    pub shade_coolness: f32,
}

impl HabitatClusterKind {
    /// Deterministically classify the active habitat cluster group from finished-habitat factors
    /// (`moisture`, `slope`, `canopy_shade`, `altitude`) and continuous world-space drift noise.
    #[inline]
    pub fn classify(sample: HabitatSample, drift_n: f32) -> Self {
        let moisture = sample.moisture.clamp(0.0, 1.0);
        let shade = sample.canopy_shade.clamp(0.0, 1.0);
        let slope = sample.slope.clamp(0.0, 1.5);
        if moisture >= 0.68 && shade < 0.78 {
            Self::RiparianSedgeCluster
        } else if shade >= 0.52 {
            Self::MotherTreeUnderstory
        } else if shade >= 0.22 || slope >= 0.34 || (moisture >= 0.52 && drift_n > 0.58) {
            Self::WoodlandEdgeShrubs
        } else {
            Self::MeadowWildflowerDrift
        }
    }

    /// Evaluate deterministic density, height, shade-tint, and species weights for this cluster.
    #[inline]
    pub fn profile(self, sample: HabitatSample) -> HabitatClusterProfile {
        let moisture = sample.moisture.clamp(0.0, 1.0);
        let shade = sample.canopy_shade.clamp(0.0, 1.0);
        let slope = sample.slope.clamp(0.0, 1.5);
        let alt_vigor = (1.0 - ((sample.altitude - 45.0).max(0.0) / 90.0)).clamp(0.55, 1.05);
        let slope_damp = (1.0 - slope * 0.52).clamp(0.45, 1.0);
        match self {
            Self::MotherTreeUnderstory => HabitatClusterProfile {
                kind: self,
                grass_density_mul: (0.64 + 0.22 * (1.0 - shade)) * slope_damp,
                fern_weight: (0.72 + 0.26 * shade).clamp(0.0, 1.0),
                wildflower_weight: (0.14 * (1.0 - 0.65 * shade)).clamp(0.0, 1.0),
                sedge_weight: (0.18 * moisture).clamp(0.0, 1.0),
                edge_shrub_weight: 0.36,
                height_scale: (0.84 + 0.22 * moisture) * alt_vigor,
                shade_coolness: (0.55 + 0.40 * shade).clamp(0.0, 1.0),
            },
            Self::RiparianSedgeCluster => HabitatClusterProfile {
                kind: self,
                grass_density_mul: (1.06 + 0.28 * moisture) * slope_damp,
                fern_weight: 0.34,
                wildflower_weight: (0.38 * (1.0 - 0.40 * shade)).clamp(0.0, 1.0),
                sedge_weight: (0.78 + 0.22 * moisture).clamp(0.0, 1.0),
                edge_shrub_weight: 0.42,
                height_scale: (1.12 + 0.28 * moisture) * alt_vigor,
                shade_coolness: (0.20 + 0.30 * shade).clamp(0.0, 1.0),
            },
            Self::MeadowWildflowerDrift => HabitatClusterProfile {
                kind: self,
                grass_density_mul: (0.96 + 0.24 * (1.0 - shade)) * slope_damp,
                fern_weight: 0.08,
                wildflower_weight: ((0.76 + 0.22 * (1.0 - shade)) * alt_vigor.min(1.0))
                    .clamp(0.0, 1.0),
                sedge_weight: (0.12 * moisture).clamp(0.0, 1.0),
                edge_shrub_weight: 0.22,
                height_scale: (0.96 + 0.18 * moisture) * alt_vigor,
                shade_coolness: (0.06 + 0.20 * shade).clamp(0.0, 1.0),
            },
            Self::WoodlandEdgeShrubs => HabitatClusterProfile {
                kind: self,
                grass_density_mul: (0.88 + 0.20 * moisture) * slope_damp,
                fern_weight: (0.48 + 0.24 * shade).clamp(0.0, 1.0),
                wildflower_weight: (0.42 * (1.0 - 0.45 * shade)).clamp(0.0, 1.0),
                sedge_weight: (0.32 * moisture).clamp(0.0, 1.0),
                edge_shrub_weight: 0.84,
                height_scale: (1.06 + 0.20 * moisture) * alt_vigor,
                shade_coolness: (0.26 + 0.35 * shade).clamp(0.0, 1.0),
            },
        }
    }
}

#[inline]
fn point_to_segment_dist_sq_2d(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let l2 = ab.length_squared();
    let t = if l2 > 1e-6 {
        ((p - a).dot(ab) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - (a + ab * t)).length_squared()
}

/// Compact deterministic `0.5 m` spatial exclusion & overhead canopy-shade grid (`64 × 64` cells
/// covering a `24 m` chunk plus `4 m` halo = `8 KiB` total) inspired by EvaFrise's *ForestTools*
/// bi-directional exclusion zones.
///
/// Built once off-thread per chunk (`0` per-frame allocations) and queried in `O(1)` across paved
/// road/sidewalk splines (+ shoulder buffer), building footprints/doorways/porches, submerged
/// water basins, and tall-tree trunk/canopy exclusion rings.
#[derive(Clone, Debug)]
pub struct FoliageExclusionGrid {
    origin: Point,
    flags: Box<[u8; EXCLUSION_GRID_CELLS]>,
    canopy_shade: Box<[u8; EXCLUSION_GRID_CELLS]>,
}

impl FoliageExclusionGrid {
    pub fn new(origin: Point) -> Self {
        Self {
            origin,
            flags: vec![EXCLUSION_NONE; EXCLUSION_GRID_CELLS]
                .into_boxed_slice()
                .try_into()
                .expect("exact exclusion flag grid size"),
            canopy_shade: vec![0u8; EXCLUSION_GRID_CELLS]
                .into_boxed_slice()
                .try_into()
                .expect("exact canopy shade grid size"),
        }
    }

    #[inline]
    pub const fn origin(&self) -> Point {
        self.origin
    }

    #[inline]
    fn cell_index_local(lx: f32, lz: f32) -> Option<usize> {
        let gx = ((lx + EXCLUSION_GRID_PAD_M as f32) * EXCLUSION_GRID_INV_CELL).floor() as i32;
        let gz = ((lz + EXCLUSION_GRID_PAD_M as f32) * EXCLUSION_GRID_INV_CELL).floor() as i32;
        if (0..EXCLUSION_GRID_SIDE as i32).contains(&gx)
            && (0..EXCLUSION_GRID_SIDE as i32).contains(&gz)
        {
            Some(((gz as usize) << 6) | (gx as usize))
        } else {
            None
        }
    }

    #[inline]
    fn cell_center_local(gx: usize, gz: usize) -> Vec2 {
        Vec2::new(
            (gx as f32 + 0.5) * EXCLUSION_GRID_CELL_M - EXCLUSION_GRID_PAD_M as f32,
            (gz as f32 + 0.5) * EXCLUSION_GRID_CELL_M - EXCLUSION_GRID_PAD_M as f32,
        )
    }

    #[inline]
    fn cell_bounds_for_aabb(
        min_x: f32,
        max_x: f32,
        min_z: f32,
        max_z: f32,
    ) -> Option<(usize, usize, usize, usize)> {
        let lo = -EXCLUSION_GRID_PAD_M as f32;
        let hi = (worldgen::CHUNK_SIZE + EXCLUSION_GRID_PAD_M) as f32;
        if max_x < lo || min_x > hi || max_z < lo || min_z > hi {
            return None;
        }
        let gx0 = (((min_x - lo) * EXCLUSION_GRID_INV_CELL).floor() as i32)
            .clamp(0, (EXCLUSION_GRID_SIDE - 1) as i32) as usize;
        let gx1 = (((max_x - lo) * EXCLUSION_GRID_INV_CELL).floor() as i32)
            .clamp(0, (EXCLUSION_GRID_SIDE - 1) as i32) as usize;
        let gz0 = (((min_z - lo) * EXCLUSION_GRID_INV_CELL).floor() as i32)
            .clamp(0, (EXCLUSION_GRID_SIDE - 1) as i32) as usize;
        let gz1 = (((max_z - lo) * EXCLUSION_GRID_INV_CELL).floor() as i32)
            .clamp(0, (EXCLUSION_GRID_SIDE - 1) as i32) as usize;
        Some((gx0, gx1, gz0, gz1))
    }

    /// Stamp a `1×1 m` tile centered at `(lx, lz)` expanded by `margin_m` with `flag`.
    pub fn stamp_tile_flags_local(&mut self, lx: i32, lz: i32, flag: u8, margin_m: f32) {
        let half = 0.5 + margin_m.max(0.0);
        let fx = lx as f32;
        let fz = lz as f32;
        self.stamp_aabb_flags_local(
            Vec2::new(fx - half, fz - half),
            Vec2::new(fx + half, fz + half),
            flag,
        );
    }

    fn stamp_aabb_flags_local(&mut self, min_xz: Vec2, max_xz: Vec2, flag: u8) {
        let Some((gx0, gx1, gz0, gz1)) =
            Self::cell_bounds_for_aabb(min_xz.x, max_xz.x, min_xz.y, max_xz.y)
        else {
            return;
        };
        for gz in gz0..=gz1 {
            let row = gz << 6;
            for gx in gx0..=gx1 {
                let c = Self::cell_center_local(gx, gz);
                if c.x + EXCLUSION_GRID_HALF_CELL >= min_xz.x
                    && c.x - EXCLUSION_GRID_HALF_CELL <= max_xz.x
                    && c.y + EXCLUSION_GRID_HALF_CELL >= min_xz.y
                    && c.y - EXCLUSION_GRID_HALF_CELL <= max_xz.y
                {
                    self.flags[row | gx] |= flag;
                }
            }
        }
    }

    fn stamp_disc_flags_local(&mut self, center: Vec2, radius_m: f32, flag: u8) {
        let r = radius_m.max(0.0);
        let Some((gx0, gx1, gz0, gz1)) =
            Self::cell_bounds_for_aabb(center.x - r, center.x + r, center.y - r, center.y + r)
        else {
            return;
        };
        let r_sq = r * r;
        for gz in gz0..=gz1 {
            let row = gz << 6;
            for gx in gx0..=gx1 {
                let c = Self::cell_center_local(gx, gz);
                let dx = ((center.x - c.x).abs() - EXCLUSION_GRID_HALF_CELL).max(0.0);
                let dz = ((center.y - c.y).abs() - EXCLUSION_GRID_HALF_CELL).max(0.0);
                if dx * dx + dz * dz <= r_sq {
                    self.flags[row | gx] |= flag;
                }
            }
        }
    }

    /// Stamp a paved road/sidewalk spline segment plus shoulder buffer (`EXCLUSION_ROAD`).
    pub fn stamp_road_capsule_local(&mut self, a: Vec2, b: Vec2, half_width_plus_shoulder: f32) {
        let r = half_width_plus_shoulder.max(0.0);
        let r_eff = r + EXCLUSION_GRID_HALF_CELL * std::f32::consts::SQRT_2;
        let min_x = a.x.min(b.x) - r_eff;
        let max_x = a.x.max(b.x) + r_eff;
        let min_z = a.y.min(b.y) - r_eff;
        let max_z = a.y.max(b.y) + r_eff;
        let Some((gx0, gx1, gz0, gz1)) = Self::cell_bounds_for_aabb(min_x, max_x, min_z, max_z)
        else {
            return;
        };
        let r_eff_sq = r_eff * r_eff;
        for gz in gz0..=gz1 {
            let row = gz << 6;
            for gx in gx0..=gx1 {
                let c = Self::cell_center_local(gx, gz);
                if point_to_segment_dist_sq_2d(c, a, b) <= r_eff_sq {
                    self.flags[row | gx] |= EXCLUSION_ROAD;
                }
            }
        }
    }

    /// Stamp a multi-segment paved road & sidewalk spline with shoulder buffer (`EXCLUSION_ROAD`).
    pub fn stamp_road_polyline_local(&mut self, points: &[Vec2], half_width_plus_shoulder: f32) {
        for seg in points.windows(2) {
            self.stamp_road_capsule_local(seg[0], seg[1], half_width_plus_shoulder);
        }
    }

    /// Stamp an axis-aligned building footprint slab expanded by `margin_m` (`EXCLUSION_BUILDING`).
    pub fn stamp_building_aabb_local(&mut self, min_xz: Vec2, max_xz: Vec2, margin_m: f32) {
        let m = margin_m.max(0.0);
        self.stamp_aabb_flags_local(
            min_xz - Vec2::splat(m),
            max_xz + Vec2::splat(m),
            EXCLUSION_BUILDING,
        );
    }

    /// Stamp a rotated building OBB footprint expanded by `margin_m` (`EXCLUSION_BUILDING`).
    pub fn stamp_building_obb_local(
        &mut self,
        center: Vec2,
        half_extents: Vec2,
        angle_rad: f32,
        margin_m: f32,
    ) {
        let m = margin_m.max(0.0);
        let hx = half_extents.x + m;
        let hz = half_extents.y + m;
        let (sa, ca) = angle_rad.sin_cos();
        let ex = hx * ca.abs() + hz * sa.abs();
        let ez = hx * sa.abs() + hz * ca.abs();
        let Some((gx0, gx1, gz0, gz1)) =
            Self::cell_bounds_for_aabb(center.x - ex, center.x + ex, center.y - ez, center.y + ez)
        else {
            return;
        };
        let cell_proj = EXCLUSION_GRID_HALF_CELL * (ca.abs() + sa.abs());
        for gz in gz0..=gz1 {
            let row = gz << 6;
            for gx in gx0..=gx1 {
                let d = Self::cell_center_local(gx, gz) - center;
                let ux = d.x * ca + d.y * sa;
                let uz = -d.x * sa + d.y * ca;
                if ux.abs() <= hx + cell_proj && uz.abs() <= hz + cell_proj {
                    self.flags[row | gx] |= EXCLUSION_BUILDING;
                }
            }
        }
    }

    /// Stamp a circular doorway/porch apron clearance buffer (`EXCLUSION_BUILDING`).
    pub fn stamp_doorway_porch_local(&mut self, center: Vec2, radius_m: f32) {
        self.stamp_disc_flags_local(center, radius_m, EXCLUSION_BUILDING);
    }

    /// Stamp a submerged water basin or stream bed disc (`EXCLUSION_WATER`).
    pub fn stamp_water_disc_local(&mut self, center: Vec2, radius_m: f32) {
        self.stamp_disc_flags_local(center, radius_m, EXCLUSION_WATER);
    }

    /// Stamp a tall tree's bi-directional exclusion footprint: hard trunk core (`EXCLUSION_TREE_TRUNK`)
    /// preventing shrubs/blades from spawning inside trunks, plus a smooth radial overhead canopy
    /// shade ring (`canopy_shade`) modulating understory density & species balance across the drip-line.
    pub fn stamp_tree_canopy_local(
        &mut self,
        center: Vec2,
        trunk_radius_m: f32,
        canopy_radius_m: f32,
        shade_strength: f32,
    ) {
        let trunk_r = trunk_radius_m.max(0.25);
        let canopy_r = canopy_radius_m.max(trunk_r);
        let strength = shade_strength.clamp(0.0, 1.0);
        self.stamp_disc_flags_local(center, trunk_r, EXCLUSION_TREE_TRUNK);
        let Some((gx0, gx1, gz0, gz1)) = Self::cell_bounds_for_aabb(
            center.x - canopy_r,
            center.x + canopy_r,
            center.y - canopy_r,
            center.y + canopy_r,
        ) else {
            return;
        };
        let inv_r = 1.0 / canopy_r.max(0.1);
        for gz in gz0..=gz1 {
            let row = gz << 6;
            for gx in gx0..=gx1 {
                let c = Self::cell_center_local(gx, gz);
                let norm_d = (c.distance(center) * inv_r).min(1.0);
                if norm_d < 1.0 {
                    let shade = (strength * (1.0 - norm_d * norm_d) * 255.0).round() as u8;
                    let idx = row | gx;
                    if shade > self.canopy_shade[idx] {
                        self.canopy_shade[idx] = shade;
                    }
                }
            }
        }
    }

    /// Raise baseline canopy shade across a `1×1 m` woodland floor tile without stamping a trunk block.
    pub fn stamp_ambient_canopy_shade_tile(&mut self, lx: i32, lz: i32, shade: f32) {
        let q = (shade.clamp(0.0, 1.0) * 255.0).round() as u8;
        let fx = lx as f32;
        let fz = lz as f32;
        let Some((gx0, gx1, gz0, gz1)) =
            Self::cell_bounds_for_aabb(fx - 0.5, fx + 0.5, fz - 0.5, fz + 0.5)
        else {
            return;
        };
        for gz in gz0..=gz1 {
            let row = gz << 6;
            for gx in gx0..=gx1 {
                let idx = row | gx;
                if q > self.canopy_shade[idx] {
                    self.canopy_shade[idx] = q;
                }
            }
        }
    }

    /// `O(1)` lookup of exclusion bitflags at chunk-local `(lx, lz)`.
    #[inline]
    pub fn flags_at_local(&self, lx: f32, lz: f32) -> u8 {
        Self::cell_index_local(lx, lz).map_or(EXCLUSION_NONE, |idx| self.flags[idx])
    }

    /// `O(1)` check whether any hard exclusion zone (road, building/porch, water, or tree trunk)
    /// blocks foliage at chunk-local `(lx, lz)`.
    #[inline]
    pub fn is_excluded_local(&self, lx: f32, lz: f32) -> bool {
        (self.flags_at_local(lx, lz) & EXCLUSION_ANY_HARD) != 0
    }

    /// `O(1)` check whether road, building/porch, or water excludes placement at `(lx, lz)`.
    #[inline]
    pub fn is_hardscape_or_water_excluded_local(&self, lx: f32, lz: f32) -> bool {
        (self.flags_at_local(lx, lz) & EXCLUSION_HARDSCAPE_MASK) != 0
    }

    /// `O(1)` check whether a discrete world tile center `pt` is hard-excluded.
    #[inline]
    pub fn is_excluded_point(&self, pt: Point) -> bool {
        let lx = pt.x.saturating_sub(self.origin.x) as f32;
        let lz = pt.y.saturating_sub(self.origin.y) as f32;
        self.is_excluded_local(lx, lz)
    }

    /// `O(1)` continuous overhead canopy shade query (`0.0..=1.0`) at chunk-local `(lx, lz)`.
    #[inline]
    pub fn canopy_shade_at_local(&self, lx: f32, lz: f32) -> f32 {
        Self::cell_index_local(lx, lz).map_or(0.0, |idx| f32::from(self.canopy_shade[idx]) / 255.0)
    }

    /// Bi-directional `O(1)` clearance query for placing a tall canopy tree trunk at `(lx, lz)`:
    /// ensures neither the trunk center nor its radial clearance ring touches roads, buildings,
    /// water basins, or another already-stamped tree trunk.
    #[inline]
    pub fn can_place_canopy_stem_local(&self, lx: f32, lz: f32, trunk_clearance_m: f32) -> bool {
        if self.is_excluded_local(lx, lz) {
            return false;
        }
        let r = trunk_clearance_m.max(0.25);
        for (ox, oz) in [(r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r)] {
            if self.is_hardscape_or_water_excluded_local(lx + ox, lz + oz)
                || (self.flags_at_local(lx + ox, lz + oz) & EXCLUSION_TREE_TRUNK) != 0
            {
                return false;
            }
        }
        true
    }

    /// Build the chunk's deterministic exclusion & canopy-shade grid off-thread from live world
    /// terrain tiles, road/sidewalk splines, buildings/doorways/porches, water basins, and public
    /// canopy placements.
    pub(crate) fn build_for_chunk(world: &sandbox_world::Sandbox, coord: ChunkCoord) -> Self {
        use worldgen::{CHUNK_SIZE, Feature, Terrain};
        let origin = coord.origin();
        let mut grid = Self::new(origin);

        for lz in -EXCLUSION_GRID_PAD_M..(CHUNK_SIZE + EXCLUSION_GRID_PAD_M) {
            for lx in -EXCLUSION_GRID_PAD_M..(CHUNK_SIZE + EXCLUSION_GRID_PAD_M) {
                let pt = Point::new(origin.x + lx, origin.y + lz);
                let tile = world.tile(pt);
                match tile.terrain {
                    Terrain::Road | Terrain::Pavement | Terrain::Bridge => {
                        grid.stamp_tile_flags_local(lx, lz, EXCLUSION_ROAD, 0.22);
                    }
                    Terrain::Floor => {
                        grid.stamp_tile_flags_local(lx, lz, EXCLUSION_BUILDING, 0.28);
                    }
                    Terrain::Water => {
                        grid.stamp_tile_flags_local(lx, lz, EXCLUSION_WATER, 0.16);
                    }
                    Terrain::Forest => {
                        grid.stamp_ambient_canopy_shade_tile(lx, lz, 0.44);
                    }
                    _ => {}
                }
                if world.worldgen().building_id_at(pt).is_some() {
                    grid.stamp_tile_flags_local(lx, lz, EXCLUSION_BUILDING, 0.28);
                }
                match tile.feature {
                    Some(Feature::Door) => {
                        grid.stamp_doorway_porch_local(Vec2::new(lx as f32, lz as f32), 0.90);
                    }
                    Some(Feature::Wall) => {
                        grid.stamp_tile_flags_local(lx, lz, EXCLUSION_BUILDING, 0.24);
                    }
                    Some(Feature::ParkedVehicle | Feature::Supply | Feature::Relay) => {
                        grid.stamp_tile_flags_local(lx, lz, EXCLUSION_BUILDING, 0.12);
                    }
                    None => {}
                }
            }
        }

        if let WorldSource::Region(region) = world.worldgen() {
            let f = region.features();
            if f.non_grid_towns {
                let mut road_poly = Vec::new();
                for edge in region.non_grid_road_edges_iter_in_chunk(coord) {
                    let sidewalk_pad = if edge.tier == worldgen::regional::RoadTier::Alley {
                        0.90_f32
                    } else {
                        2.15_f32
                    };
                    let half_w = edge.tier.half_width_m() + sidewalk_pad + 0.45;
                    road_poly.clear();
                    road_poly.extend(edge.points.iter().map(|pt| {
                        Vec2::new(
                            (pt[0] - f64::from(origin.x)) as f32,
                            (pt[1] - f64::from(origin.y)) as f32,
                        )
                    }));
                    grid.stamp_road_polyline_local(&road_poly, half_w);
                }
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let nc = ChunkCoord::new(coord.x + dx, coord.y + dy);
                        for b in region.non_grid_buildings_in_chunk(nc) {
                            let c = Vec2::new(
                                (b.obb.center[0] - f64::from(origin.x)) as f32,
                                (b.obb.center[1] - f64::from(origin.y)) as f32,
                            );
                            let he = Vec2::new(
                                b.obb.half_extents[0] as f32,
                                b.obb.half_extents[1] as f32,
                            );
                            grid.stamp_building_obb_local(c, he, b.obb.angle_rad as f32, 0.55);
                        }
                    }
                }
            }
            let cmin_x = origin.x - EXCLUSION_GRID_PAD_M;
            let cmax_x = origin.x + CHUNK_SIZE + EXCLUSION_GRID_PAD_M;
            let cmin_z = origin.y - EXCLUSION_GRID_PAD_M;
            let cmax_z = origin.y + CHUNK_SIZE + EXCLUSION_GRID_PAD_M;
            let stamp_site = |grid: &mut Self, min: Point, max: Point| {
                if max.x >= cmin_x && min.x <= cmax_x && max.y >= cmin_z && min.y <= cmax_z {
                    grid.stamp_building_aabb_local(
                        Vec2::new(
                            (min.x - origin.x) as f32 - 0.5,
                            (min.y - origin.y) as f32 - 0.5,
                        ),
                        Vec2::new(
                            (max.x - origin.x) as f32 + 0.5,
                            (max.y - origin.y) as f32 + 0.5,
                        ),
                        0.55,
                    );
                }
            };
            if f.urban_planning_v1 {
                for s in region.third_places() {
                    stamp_site(&mut grid, s.min, s.max);
                    if s.kind == worldgen::regional::ThirdPlaceKind::CivicPlaza {
                        let (sw, sd) = s.kind.footprint_m();
                        let basin_c = Vec2::new(
                            (s.min.x - origin.x) as f32 - 0.5 + sw as f32 * 0.5,
                            (s.min.y - origin.y) as f32 - 0.5 + sd as f32 * 0.5,
                        );
                        grid.stamp_water_disc_local(basin_c, 3.05);
                    }
                }
            }
            if f.modular_variants_v1 {
                for s in region.modular_variants() {
                    stamp_site(&mut grid, s.min, s.max);
                }
            }
            if f.nts_micro {
                for u in region.nts_micro_units() {
                    stamp_site(&mut grid, u.min, u.max);
                }
            }
            for lz in 0..CHUNK_SIZE {
                for lx in 0..CHUNK_SIZE {
                    let pt = Point::new(origin.x + lx, origin.y + lz);
                    if tile_is_paved_hardscape(region, pt) {
                        grid.stamp_tile_flags_local(lx, lz, EXCLUSION_ROAD, 0.16);
                    }
                    if super::chunk::point_inside_rv_pad_region(region, pt) {
                        grid.stamp_tile_flags_local(lx, lz, EXCLUSION_BUILDING, 0.20);
                    }
                }
            }
            for plant in region
                .public_canopy_in_chunk(coord)
                .iter()
                .chain(region.civic_plants_in_chunk(coord).iter())
                .filter(|p| p.kind.is_tree())
            {
                let c = Vec2::new(
                    (plant.at.x - origin.x) as f32,
                    (plant.at.y - origin.y) as f32,
                );
                let canopy_r = (0.1 * f32::from(plant.radius_dm)).clamp(1.8, 4.4);
                grid.stamp_tree_canopy_local(c, 0.52, canopy_r, 0.78);
            }
        }

        grid
    }
}

fn plant_chunk(
    (commands, meshes): (&mut Commands, &mut Assets<Mesh>),
    assets: &FieldAssets,
    ecology: &EcologyChunk,
    exclusion: &FoliageExclusionGrid,
    managed: impl Fn(Point) -> bool,
    (coord, parent): (ChunkCoord, Entity),
    (lod, batched): (Lod, bool),
    terrain_height: impl Fn(f32, f32) -> f32,
) {
    const WIND_ACCENTS: usize = 12;
    let origin = ground(exclusion.origin());
    debug_assert_eq!(exclusion.origin(), coord.origin());
    let plants: Vec<_> = ecology
        .vegetation
        .iter()
        .filter(|p| {
            !managed(p.at)
                && !exclusion.is_excluded_point(p.at)
                && (lod != Lod::Mid || p.variant.is_multiple_of(3))
        })
        .collect();
    let mut accents = BTreeSet::new();
    if batched && lod == Lod::Near {
        let mut ranks: Vec<_> = plants
            .iter()
            .map(|p| (visual_sample(u64::from(p.variant), p.at), p.at))
            .collect();
        ranks.sort_unstable();
        accents.extend(ranks.into_iter().take(WIND_ACCENTS).map(|(_, at)| at));
    }
    let mut static_cards = batched_cards::CardBatch::default();
    for p in plants {
        let h = visual_sample(u64::from(p.variant) ^ 0x51A7_9E37, p.at);
        let drift = fbm2(p.at.x as f32 * 0.17, p.at.y as f32 * 0.17, 0x7331_C0DE);
        // Organic fBM drift thinning breaks up regular 1 m polka-dot turf repetition.
        if matches!(p.kind, PlantKind::MeadowGrass | PlantKind::Fern)
            && drift < 0.34
            && !h.is_multiple_of(3)
        {
            continue;
        }
        let jx = (((h >> 19) & 0x7f) as f32 / 127.0 - 0.5) * 0.82;
        let jz = (((h >> 26) & 0x7f) as f32 / 127.0 - 0.5) * 0.82;
        let mut base = ground(p.at) - origin + Vec3::new(jx, 0.009, jz);
        // `O(1)` bi-directional exclusion check on the exact jittered root prevents stems from
        // poking through curbs, sidewalks, porches, water basins, or tree trunks.
        if exclusion.is_excluded_local(base.x, base.z) {
            continue;
        }
        let canopy_shade = exclusion.canopy_shade_at_local(base.x, base.z);
        let altitude = terrain_height(base.x, base.z);
        let slope = ((terrain_height(base.x + 1.0, base.z) - terrain_height(base.x - 1.0, base.z))
            * 0.5)
            .hypot(
                (terrain_height(base.x, base.z + 1.0) - terrain_height(base.x, base.z - 1.0)) * 0.5,
            );
        let moisture = match p.kind {
            PlantKind::Reed => 0.85,
            PlantKind::Fern => 0.58,
            PlantKind::Wildflower | PlantKind::MeadowGrass => 0.44,
        };
        let hab = HabitatSample {
            moisture,
            slope,
            canopy_shade,
            altitude,
        };
        let cluster = HabitatClusterKind::classify(hab, drift);
        let profile = cluster.profile(hab);
        // Sun-loving wildflowers step back naturally in deep MotherTreeUnderstory shade.
        if p.kind == PlantKind::Wildflower
            && profile.wildflower_weight < 0.18
            && !h.is_multiple_of(4)
        {
            continue;
        }
        let variant = f32::from(p.variant) / 255.;
        let index = plant_index(p.kind);
        let size_var = 0.72 + ((h & 0x3f) as f32 / 63.0) * 0.58;
        let aspect_var = 0.84 + (((h >> 6) & 0x1f) as f32 / 31.0) * 0.34;
        let height = [0.44, 0.80, 1.24, 0.58][index]
            * (0.76 + 0.46 * variant)
            * size_var
            * profile.height_scale;
        let width_x = [0.78, 0.78, 0.84, 0.90][index]
            * (0.86 + 0.14 * f32::from(p.density))
            * size_var
            * aspect_var;
        let width_z = width_x / aspect_var.max(0.75);
        let yaw = ((h >> 11) & 0xff) as f32 / 255.0 * TAU;
        base.y += altitude;
        let stem = (lod == Lod::Near).then(|| Stem {
            yaw,
            phase: (p.at.x.rem_euclid(83) as f32 * 0.19 + p.at.y.rem_euclid(79) as f32 * 0.13)
                + variant * 0.7,
            bend: [0.072, 0.046, 0.034, 0.043][index],
        });
        let mut transform = Transform::from_translation(base)
            .with_rotation(Quat::from_rotation_y(yaw))
            .with_scale(Vec3::new(width_x, height, width_z));
        if batched && !accents.contains(&p.at) {
            if let Some(stem) = &stem {
                // Preserve the variety of lean without making the batch
                // depend on when the chunk was streamed.
                transform.rotation = stem.rotation(0.0);
            }
            static_cards.push(index, Some(transform));
            continue;
        }
        let mut e = commands.spawn((
            Mesh3d(assets.plants[index].clone()),
            MeshMaterial3d(assets.botanical.clone()),
            transform,
            ChildOf(parent),
            NotShadowCaster,
        ));
        if let Some(stem) = stem {
            e.insert(stem);
        }
    }
    if !static_cards.is_empty() {
        commands.spawn((
            Mesh3d(meshes.add(static_cards.into_mesh())),
            MeshMaterial3d(assets.botanical.clone()),
            Transform::IDENTITY,
            ChildOf(parent),
            NotShadowCaster,
        ));
    }
}

fn hash2_unit(ix: i32, iz: i32, seed: u64) -> f32 {
    let mut h = seed
        ^ (ix as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (iz as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((h ^ (h >> 31)) & 0x00FF_FFFF) as f32 / 16_777_215.0
}

fn value_noise2(x: f32, z: f32, seed: u64) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fz = z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let a = hash2_unit(ix, iz, seed);
    let b = hash2_unit(ix + 1, iz, seed);
    let c = hash2_unit(ix, iz + 1, seed);
    let d = hash2_unit(ix + 1, iz + 1, seed);
    a + (b - a) * ux + (c - a) * uz + (a - b - c + d) * ux * uz
}

fn fbm2(x: f32, z: f32, seed: u64) -> f32 {
    0.58 * value_noise2(x, z, seed)
        + 0.28 * value_noise2(x * 2.13 + 11.7, z * 2.13 - 5.3, seed ^ 0xA5A5_5A5A)
        + 0.14 * value_noise2(x * 4.41 - 7.1, z * 4.41 + 19.4, seed ^ 0x3C3C_C3C3)
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Shared seasonal turf color palette synced 1:1 with `natural_soil.wesl` (`seasonal_turf_tint`)
/// and `chunk.rs::seasonal_turf_rgb` — warm dormant olive/sage-ochre in Winter (never flat
/// concrete grey), vibrant temperate green in Spring/Summer, and warm golden-olive in Autumn.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SeasonalTurfPalette {
    pub cool_root: [f32; 3],
    pub warm_root: [f32; 3],
    pub cool_tip: [f32; 3],
    pub warm_tip: [f32; 3],
    pub spire_ref: [f32; 3],
    pub forest_root: [f32; 3],
    pub forest_tip: [f32; 3],
}

pub(crate) fn seasonal_turf_palette(season: sandbox_world::Season) -> SeasonalTurfPalette {
    match season {
        sandbox_world::Season::Spring => SeasonalTurfPalette {
            cool_root: [0.31, 0.43, 0.26],
            warm_root: [0.36, 0.46, 0.28],
            cool_tip: [0.43, 0.56, 0.33],
            warm_tip: [0.49, 0.59, 0.35],
            spire_ref: [0.56, 0.63, 0.39],
            forest_root: [0.29, 0.41, 0.25],
            forest_tip: [0.41, 0.53, 0.32],
        },
        sandbox_world::Season::Summer => SeasonalTurfPalette {
            cool_root: [0.34, 0.42, 0.28],
            warm_root: [0.39, 0.45, 0.30],
            cool_tip: [0.44, 0.55, 0.35],
            warm_tip: [0.50, 0.57, 0.38],
            spire_ref: [0.56, 0.61, 0.43],
            forest_root: [0.32, 0.41, 0.27],
            forest_tip: [0.43, 0.53, 0.34],
        },
        sandbox_world::Season::Autumn => SeasonalTurfPalette {
            cool_root: [0.42, 0.39, 0.25],
            warm_root: [0.48, 0.41, 0.25],
            cool_tip: [0.54, 0.49, 0.31],
            warm_tip: [0.60, 0.51, 0.31],
            spire_ref: [0.65, 0.56, 0.35],
            forest_root: [0.39, 0.37, 0.24],
            forest_tip: [0.50, 0.46, 0.29],
        },
        sandbox_world::Season::Winter => SeasonalTurfPalette {
            // Warm dormant olive / sage-ochre winter turf synced to `natural_soil.wesl`
            // (eliminates concrete-grey shard contrast against green soil!).
            cool_root: [0.37, 0.39, 0.28],
            warm_root: [0.43, 0.42, 0.30],
            cool_tip: [0.48, 0.49, 0.35],
            warm_tip: [0.54, 0.52, 0.37],
            spire_ref: [0.59, 0.57, 0.41],
            forest_root: [0.34, 0.37, 0.27],
            forest_tip: [0.45, 0.46, 0.33],
        },
    }
}

fn meadow_carpet_mesh(
    world: &sandbox_world::Sandbox,
    coord: ChunkCoord,
    lod: Lod,
    terrain_height: impl Fn(f32, f32) -> f32,
    exclusion: &FoliageExclusionGrid,
) -> (Option<Mesh>, Option<Mesh>) {
    use worldgen::{CHUNK_SIZE, Terrain};
    if lod == Lod::Far {
        return (None, None);
    }
    const PAD: i32 = 7;
    const SIDE: usize = (CHUNK_SIZE + PAD * 2) as usize;
    let origin = coord.origin();
    let origin_w = ground(origin);
    let seed = world.seed() ^ 0x51A7_9E37;

    // Cache padded neighborhood terrain + feature flags once for fast organic band queries.
    let mut grid_terrain = [Terrain::Grass; SIDE * SIDE];
    let mut grid_feature = [false; SIDE * SIDE];
    let region_ref = match world.worldgen() {
        WorldSource::Region(r) => Some(r),
        _ => None,
    };
    // Sample regional climate moisture bilinearly at the 4 chunk corners (only 4 lookups/chunk,
    // 100% seamless across chunk boundaries).
    let season_day: u16 = match world.season() {
        sandbox_world::Season::Spring => 105,
        sandbox_world::Season::Summer => 195,
        sandbox_world::Season::Autumn => 285,
        sandbox_world::Season::Winter => 15,
    };
    let sample_corner_moisture = |dx: i32, dz: i32| -> f32 {
        region_ref
            .and_then(|r| r.climate_at(Point::new(origin.x + dx, origin.y + dz), season_day))
            .map_or(0.46, |c| {
                (f32::from(c.base.moisture) / 1000.0).clamp(0.10, 0.95)
            })
    };
    let m00 = sample_corner_moisture(0, 0);
    let m10 = sample_corner_moisture(CHUNK_SIZE, 0);
    let m01 = sample_corner_moisture(0, CHUNK_SIZE);
    let m11 = sample_corner_moisture(CHUNK_SIZE, CHUNK_SIZE);
    let regional_moisture = |lx: i32, lz: i32| -> f32 {
        let u = (lx as f32 / CHUNK_SIZE as f32).clamp(0.0, 1.0);
        let v = (lz as f32 / CHUNK_SIZE as f32).clamp(0.0, 1.0);
        let top = m00 + (m10 - m00) * u;
        let bot = m01 + (m11 - m01) * u;
        top + (bot - top) * v
    };
    let ng_mask = region_ref.filter(|r| r.features().non_grid_towns).map(|r| {
        (
            r.non_grid_road_edges_in_chunk(coord),
            r.non_grid_parcels_in_chunk(coord),
        )
    });
    let q011_view = region_ref
        .filter(|r| r.features().pcg_v2)
        .map(|r| r.chunk_streaming_batch_view(coord));
    for gz in 0..SIDE {
        let wz = origin.y + gz as i32 - PAD;
        for gx in 0..SIDE {
            let wx = origin.x + gx as i32 - PAD;
            let pt = Point::new(wx, wz);
            let t = world.tile(pt);
            let idx = gz * SIDE + gx;
            let blocked_overlay = ng_mask
                .as_ref()
                .is_some_and(|(r, p)| super::chunk::tile_inside_non_grid_footprint(pt, r, p))
                || q011_view
                    .as_ref()
                    .is_some_and(|v| super::non_grid::point_inside_q011_rural_footprint(pt, v))
                || region_ref.is_some_and(|r| {
                    super::non_grid::point_inside_q022_crop_or_civic_sku_footprint(pt, r, coord)
                        || tile_is_paved_hardscape(r, pt)
                        || super::chunk::point_inside_rv_pad_region(r, pt)
                        || super::chunk::point_inside_megaproject_or_nts_region(r, pt, 5.0, 2)
                });
            if blocked_overlay {
                grid_terrain[idx] = Terrain::Pavement;
                grid_feature[idx] = true;
            } else {
                grid_terrain[idx] = t.terrain;
                grid_feature[idx] = t.feature.is_some();
            }
        }
    }
    let at_grid = |lx: i32, lz: i32| -> (Terrain, bool) {
        let idx = (lz + PAD) as usize * SIDE + (lx + PAD) as usize;
        (grid_terrain[idx], grid_feature[idx])
    };

    let mut batch = Batch::default();
    let mut uv_b: Vec<[f32; 2]> = Vec::new();
    let mut card_positions: Vec<[f32; 3]> = Vec::new();
    let mut card_normals: Vec<[f32; 3]> = Vec::new();
    let mut card_uvs: Vec<[f32; 2]> = Vec::new();
    let mut card_uv_b: Vec<[f32; 2]> = Vec::new();
    let mut card_colors: Vec<[f32; 4]> = Vec::new();
    let mut card_indices: Vec<u32> = Vec::new();

    let push_meadow_card = |c_pos: &mut Vec<[f32; 3]>,
                            c_nrm: &mut Vec<[f32; 3]>,
                            c_uv: &mut Vec<[f32; 2]>,
                            c_uvb: &mut Vec<[f32; 2]>,
                            c_col: &mut Vec<[f32; 4]>,
                            c_idx: &mut Vec<u32>,
                            base: Vec3,
                            cell: usize,
                            yaw: f32,
                            width: f32,
                            height: f32,
                            root_rgb: [f32; 3],
                            tip_rgb: [f32; 3]| {
        if exclusion.is_excluded_local(base.x, base.z) {
            return;
        }
        let left = (cell % 2) as f32 * 0.5 + 0.0015;
        let top = (cell / 2) as f32 * 0.5 + 0.0015;
        let half_w = width * 0.5;
        let root_c = color(root_rgb, 0.80);
        let tip_c = color(tip_rgb, 1.02);
        let sway_t = (height / 0.45).clamp(0.25, 1.0);
        for ang in [yaw, yaw + FRAC_PI_2] {
            let side = Vec3::new(ang.cos(), 0.0, ang.sin()) * half_w;
            let start = c_pos.len() as u32;
            c_pos.extend([
                (base - side).to_array(),
                (base + side).to_array(),
                (base + side + Vec3::Y * height).to_array(),
                (base - side + Vec3::Y * height).to_array(),
            ]);
            c_nrm.extend([[0.0, 1.0, 0.0]; 4]);
            c_col.extend([root_c, root_c, tip_c, tip_c]);
            c_uv.extend([
                [left, top + 0.497],
                [left + 0.497, top + 0.497],
                [left + 0.497, top],
                [left, top],
            ]);
            c_uvb.extend([[0.0, 0.0], [0.0, 0.0], [sway_t, 0.0], [sway_t, 0.0]]);
            c_idx.extend([start, start + 1, start + 2, start, start + 2, start + 3]);
        }
    };

    // Slender 7-vertex curved parabolic blade (root -> lower arch -> upper arch -> tapered tip)
    // eliminating coarse triangular shard silhouettes while keeping skyward root normals.
    let push_blade = |batch: &mut Batch,
                      uv_b: &mut Vec<[f32; 2]>,
                      base: Vec3,
                      yaw: f32,
                      width: f32,
                      height: f32,
                      lean: f32,
                      sway_scale: f32,
                      root_rgb: [f32; 3],
                      tip_rgb: [f32; 3]| {
        if exclusion.is_excluded_local(base.x, base.z) {
            return;
        }
        let (s, c) = yaw.sin_cos();
        let fwd = Vec3::new(c, 0.0, s);
        let side = Vec3::new(-s, 0.0, c) * (width * 0.5);
        let low = base + fwd * (lean * 0.14) + Vec3::Y * (height * 0.36);
        let hi = base + fwd * (lean * 0.52) + Vec3::Y * (height * 0.72);
        let tip = base + fwd * lean + Vec3::Y * height;
        let bl = base - side;
        let br = base + side;
        let ll = low - side * 0.78;
        let lr = low + side * 0.78;
        let hl = hi - side * 0.42;
        let hr = hi + side * 0.42;
        let low_rgb = lerp3(root_rgb, tip_rgb, 0.36);
        let hi_rgb = lerp3(root_rgb, tip_rgb, 0.76);
        let n_root = Vec3::Y.to_array();
        let n_mid = Vec3::new(fwd.x * 0.09, 0.995, fwd.z * 0.09)
            .normalize_or(Vec3::Y)
            .to_array();
        let n_tip = Vec3::new(fwd.x * 0.16, 0.985, fwd.z * 0.16)
            .normalize_or(Vec3::Y)
            .to_array();
        let i = batch.positions.len() as u32;
        batch.positions.extend([
            bl.to_array(),
            br.to_array(),
            lr.to_array(),
            ll.to_array(),
            hr.to_array(),
            hl.to_array(),
            tip.to_array(),
        ]);
        batch
            .normals
            .extend([n_root, n_root, n_mid, n_mid, n_tip, n_tip, n_tip]);
        batch.colors.extend([
            color(root_rgb, 0.86),
            color(root_rgb, 0.86),
            color(low_rgb, 0.92),
            color(low_rgb, 0.92),
            color(hi_rgb, 0.97),
            color(hi_rgb, 0.97),
            color(tip_rgb, 1.00),
        ]);
        let sw_l = (0.32 * sway_scale).clamp(0.0, 1.4);
        let sw_h = (0.72 * sway_scale).clamp(0.0, 1.4);
        let sw_t = sway_scale.clamp(0.0, 1.4);
        uv_b.extend([
            [0.0, 0.0],
            [0.0, 0.0],
            [sw_l, 0.0],
            [sw_l, 0.0],
            [sw_h, 0.0],
            [sw_h, 0.0],
            [sw_t, 0.0],
        ]);
        batch.indices.extend([
            i,
            i + 1,
            i + 2,
            i,
            i + 2,
            i + 3,
            i + 3,
            i + 2,
            i + 4,
            i + 3,
            i + 4,
            i + 5,
            i + 5,
            i + 4,
            i + 6,
        ]);
    };

    // Velvety dark-brown cattail spike perched near the top of tall wetland reeds.
    let push_cattail = |batch: &mut Batch,
                        uv_b: &mut Vec<[f32; 2]>,
                        base: Vec3,
                        yaw: f32,
                        height: f32,
                        lean: f32| {
        if exclusion.is_excluded_local(base.x, base.z) {
            return;
        }
        let (s, c) = yaw.sin_cos();
        let fwd = Vec3::new(c, 0.0, s);
        let stalk_base = base;
        let head_bot = stalk_base + fwd * (lean * 0.68) + Vec3::Y * (height * 0.68);
        let head_top = stalk_base + fwd * (lean * 0.90) + Vec3::Y * (height * 0.90);
        let dark_cattail = [0.36, 0.24, 0.16];
        let warm_cattail = [0.49, 0.34, 0.22];
        for rot in [0.0_f32, FRAC_PI_2] {
            let (rs, rc) = (yaw + rot).sin_cos();
            let side = Vec3::new(-rs, 0.0, rc) * 0.028;
            let i = batch.positions.len() as u32;
            batch.positions.extend([
                (head_bot - side).to_array(),
                (head_bot + side).to_array(),
                (head_top + side * 0.85).to_array(),
                (head_top - side * 0.85).to_array(),
            ]);
            batch.normals.extend([Vec3::Y.to_array(); 4]);
            batch.colors.extend([
                color(dark_cattail, 0.96),
                color(dark_cattail, 0.96),
                color(warm_cattail, 1.06),
                color(warm_cattail, 1.06),
            ]);
            uv_b.extend([[0.75, 0.0], [0.75, 0.0], [1.0, 0.0], [1.0, 0.0]]);
            batch.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
        }
    };

    let near = lod == Lod::Near;
    let safe_height = |bx: f32, bz: f32| -> f32 {
        let cx = bx.clamp(0.0, (CHUNK_SIZE - 1) as f32);
        let cz = bz.clamp(0.0, (CHUNK_SIZE - 1) as f32);
        terrain_height(cx, cz)
    };
    // Keep every plant root strictly clear of water AND hardscape edges (driveways, sidewalks,
    // roads, building slabs) so no grass roots or leaning tips poke through residential drives.
    let is_hard_edge = |t: Terrain| {
        matches!(
            t,
            Terrain::Water | Terrain::Pavement | Terrain::Road | Terrain::Floor
        )
    };
    let clamp_dry = |tile_c: Vec3, ox: f32, oz: f32| -> Vec3 {
        let mut bx = tile_c.x + ox;
        let mut bz = tile_c.z + oz;
        let gx = (bx.round() as i32).clamp(-PAD, CHUNK_SIZE + PAD - 1);
        let gz = (bz.round() as i32).clamp(-PAD, CHUNK_SIZE + PAD - 1);
        if is_hard_edge(at_grid(gx, gz).0) {
            bx = tile_c.x + ox.clamp(-0.24, 0.24);
            bz = tile_c.z + oz.clamp(-0.24, 0.24);
        }
        // Pull cleanly back from any cardinal Water or hardscape edge (tile extends [-0.5, +0.5]).
        let tx = tile_c.x.round() as i32;
        let tz = tile_c.z.round() as i32;
        if is_hard_edge(at_grid(tx + 1, tz).0) {
            bx = bx.min(tile_c.x + 0.24);
        }
        if is_hard_edge(at_grid(tx - 1, tz).0) {
            bx = bx.max(tile_c.x - 0.24);
        }
        if is_hard_edge(at_grid(tx, tz + 1).0) {
            bz = bz.min(tile_c.z + 0.24);
        }
        if is_hard_edge(at_grid(tx, tz - 1).0) {
            bz = bz.max(tile_c.z - 0.24);
        }
        let tile_y = safe_height(tile_c.x, tile_c.z);
        let h_y = safe_height(bx, bz).max(tile_y - 0.03);
        Vec3::new(bx, h_y, bz)
    };

    for lz in 0..CHUNK_SIZE {
        for lx in 0..CHUNK_SIZE {
            let (terrain, has_feat) = at_grid(lx, lz);
            if has_feat {
                continue;
            }
            let p = Point::new(origin.x + lx, origin.y + lz);
            let wx = p.x as f32;
            let wz = p.y as f32;
            let h = visual_sample(seed, p);
            let tile_center = ground(p) - origin_w;

            // Continuous multi-octave world-space noise (zero seams across signed chunks).
            let drift_n = fbm2(wx * 0.14, wz * 0.14, seed ^ 0x1111_2222);
            let warm_n = fbm2(wx * 0.085 + 31.4, wz * 0.085 - 14.2, seed ^ 0x3333_4444);
            let flower_n = fbm2(wx * 0.24 - 19.0, wz * 0.24 + 42.5, seed ^ 0x5555_6666);

            // Evaluate finished-habitat ecological micro-site (`moisture`, `slope`, `canopy_shade`,
            // `altitude`) to drive ForestTools-inspired `HabitatClusterKind` density & species balance.
            let lx_f = lx as f32;
            let lz_f = lz as f32;
            let altitude = safe_height(lx_f, lz_f);
            let hx = (safe_height(lx_f + 1.0, lz_f) - safe_height(lx_f - 1.0, lz_f)) * 0.5;
            let hz = (safe_height(lx_f, lz_f + 1.0) - safe_height(lx_f, lz_f - 1.0)) * 0.5;
            let slope = hx.hypot(hz).clamp(0.0, 1.5);
            let mut canopy_shade = exclusion.canopy_shade_at_local(lx_f, lz_f);
            if terrain == Terrain::Forest {
                canopy_shade = canopy_shade.max(0.55);
            }
            let near_water_boost = if [
                (-1, 0),
                (1, 0),
                (0, -1),
                (0, 1),
                (-2, 0),
                (2, 0),
                (0, -2),
                (0, 2),
            ]
            .into_iter()
            .any(|(dx, dz)| at_grid(lx + dx, lz + dz).0 == Terrain::Water)
            {
                0.42_f32
            } else {
                0.0_f32
            };
            let base_moisture = (regional_moisture(lx, lz)
                + near_water_boost
                + if terrain == Terrain::Forest {
                    0.08
                } else {
                    0.0
                }
                + (warm_n - 0.5) * 0.14)
                .clamp(0.0, 1.0);
            let hab_sample = HabitatSample {
                moisture: base_moisture,
                slope,
                canopy_shade,
                altitude,
            };
            let cluster_kind = HabitatClusterKind::classify(hab_sample, drift_n);
            let cluster_profile = cluster_kind.profile(hab_sample);

            let season = world.season();
            match terrain {
                Terrain::Grass => {
                    // Check borders next to hardscape/pavers/trees/water for crisp natural edging.
                    let paver_adj =
                        [(-1, 0), (1, 0), (0, -1), (0, 1)]
                            .into_iter()
                            .any(|(dx, dz)| {
                                matches!(
                                    at_grid(lx + dx, lz + dz).0,
                                    Terrain::Pavement | Terrain::Road | Terrain::Floor
                                )
                            });
                    let border_adj = paver_adj
                        || [(-1, 0), (1, 0), (0, -1), (0, 1)]
                            .into_iter()
                            .any(|(dx, dz)| {
                                let (nt, nf) = at_grid(lx + dx, lz + dz);
                                nf || matches!(nt, Terrain::Water | Terrain::Sand)
                            });
                    // Shared seasonal turf palette synced 1:1 with `natural_soil.wesl`
                    // (warm dormant olive/sage-ochre in Winter — zero neutral concrete grey!).
                    let pal = seasonal_turf_palette(season);
                    let cool_root = pal.cool_root;
                    let warm_root = pal.warm_root;
                    let cool_tip = pal.cool_tip;
                    let warm_tip = pal.warm_tip;
                    let spire_ref = pal.spire_ref;
                    let shade_t = (cluster_profile.shade_coolness * 0.55).clamp(0.0, 0.65);
                    let root_rgb = lerp3(
                        lerp3(cool_root, warm_root, warm_n),
                        pal.forest_root,
                        shade_t,
                    );
                    let tip_rgb = lerp3(
                        lerp3(cool_tip, warm_tip, warm_n),
                        pal.forest_tip,
                        shade_t * 0.85,
                    );

                    if near {
                        // Layer 0: Organic clustered botanical meadow cards (fBM-gated & varied in
                        // scale/position so lawns never form a uniform repeating polka-dot grid).
                        if drift_n > 0.44 || (border_adj && !h.is_multiple_of(3)) {
                            let c_ox = ((h & 0xff) as f32 / 255.0 - 0.5) * 0.92;
                            let c_oz = (((h >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.92;
                            let mut c_base = clamp_dry(tile_center, c_ox, c_oz);
                            c_base.y -= 0.008;
                            let c_yaw = (((h >> 16) & 0xff) as f32 / 255.0) * TAU;
                            let c_var = (((h >> 24) & 0x3f) as f32) / 63.0;
                            let card_root = lerp3(root_rgb, tip_rgb, 0.25);
                            let card_cell = match cluster_kind {
                                HabitatClusterKind::MotherTreeUnderstory => 3,
                                HabitatClusterKind::RiparianSedgeCluster => 2,
                                HabitatClusterKind::MeadowWildflowerDrift
                                | HabitatClusterKind::WoodlandEdgeShrubs => 0,
                            };
                            push_meadow_card(
                                &mut card_positions,
                                &mut card_normals,
                                &mut card_uvs,
                                &mut card_uv_b,
                                &mut card_colors,
                                &mut card_indices,
                                c_base,
                                card_cell,
                                c_yaw,
                                0.42 + 0.34 * c_var + 0.14 * drift_n,
                                (0.18 + 0.16 * c_var + 0.10 * drift_n)
                                    * cluster_profile.height_scale,
                                card_root,
                                tip_rgb,
                            );
                        }
                        // Layer 1: Slender curved overlapping blades with staggered roots
                        // (`0.024..0.044 m` wide, density & height modulated by `HabitatClusterKind`).
                        let base_clusters = 6 + ((drift_n * 3.0) as usize).min(3);
                        let clusters = ((base_clusters as f32) * cluster_profile.grass_density_mul)
                            .round()
                            .clamp(2.0, 10.0) as usize;
                        for t in 0..clusters {
                            let th = h.rotate_left((t as u32) * 11 + 3);
                            let ox = ((th & 0x1ff) as f32 / 511.0 - 0.5) * 1.06;
                            let oz = (((th >> 9) & 0x1ff) as f32 / 511.0 - 0.5) * 1.06;
                            let mut base = clamp_dry(tile_center, ox, oz);
                            base.y -= 0.010;
                            let base_yaw = (((th >> 18) & 0xff) as f32 / 255.0) * TAU;
                            let v = (((th >> 26) & 0x3f) as f32) / 63.0;
                            let tall = (0.11 + 0.12 * v + 0.08 * drift_n)
                                * cluster_profile.height_scale
                                * if border_adj && t < 3 { 1.35 } else { 1.0 };
                            let tint_shift = (((th >> 32) & 0x1f) as f32 / 31.0 - 0.5) * 0.28;
                            let c_root =
                                lerp3(root_rgb, warm_root, (0.5 + tint_shift).clamp(0.0, 1.0));
                            let c_tip =
                                lerp3(tip_rgb, warm_tip, (0.5 + tint_shift).clamp(0.0, 1.0));
                            for b in 0..3 {
                                let bh_hash = th.rotate_right((b as u32) * 7 + 13);
                                let jitter_yaw = ((bh_hash & 0x3f) as f32 / 63.0 - 0.5) * 0.92;
                                let byaw = base_yaw + b as f32 * 2.094 + jitter_yaw;
                                let jx = (((bh_hash >> 6) & 0x1f) as f32 / 31.0 - 0.5) * 0.18;
                                let jz = (((bh_hash >> 11) & 0x1f) as f32 / 31.0 - 0.5) * 0.18;
                                let bpos = base + Vec3::new(jx, 0.0, jz);
                                let bw = 0.024 + ((bh_hash >> 16) & 0x1f) as f32 / 31.0 * 0.018;
                                let bh =
                                    tall * (0.72 + ((bh_hash >> 21) & 0x1f) as f32 / 31.0 * 0.44);
                                let blean =
                                    bh * (0.48 + ((bh_hash >> 26) & 0x1f) as f32 / 31.0 * 0.44);
                                push_blade(
                                    &mut batch, &mut uv_b, bpos, byaw, bw, bh, blean, 0.72, c_root,
                                    c_tip,
                                );
                            }
                        }
                        // Layer 2: Taller waving meadow/edge grass spires inside lush fBM drifts.
                        if drift_n > 0.44 || border_adj {
                            let tall_n = if border_adj { 3 } else { 2 };
                            for t in 0..tall_n {
                                let th = h.rotate_right((t as u32) * 13 + 7);
                                let ox = ((th & 0xff) as f32 / 255.0 - 0.5) * 0.96;
                                let oz = (((th >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.96;
                                let mut base = clamp_dry(tile_center, ox, oz);
                                base.y -= 0.008;
                                let yaw = (((th >> 16) & 0xff) as f32 / 255.0) * TAU;
                                let tall = 0.24
                                    + 0.15 * drift_n
                                    + (((th >> 24) & 15) as f32 / 15.0) * 0.08;
                                let spire_tip = lerp3(tip_rgb, spire_ref, 0.38);
                                for b in 0..2 {
                                    push_blade(
                                        &mut batch,
                                        &mut uv_b,
                                        base,
                                        yaw + b as f32 * 2.35,
                                        0.032,
                                        tall * (0.88 + 0.16 * b as f32),
                                        tall * 0.62,
                                        1.15,
                                        root_rgb,
                                        spire_tip,
                                    );
                                }
                            }
                        }
                        // Layer 2b: Crisp natural lawn-to-paver edge tufts & seasonal fallen leaf
                        // accents strictly pulled back on the dry turf side (`clamp_dry`).
                        if paver_adj {
                            let tuft_n = 2 + usize::from(drift_n > 0.45);
                            for t in 0..tuft_n {
                                let th = h.rotate_left((t as u32) * 17 + 29);
                                let ox = ((th & 0x7f) as f32 / 127.0 - 0.5) * 0.62;
                                let oz = (((th >> 7) & 0x7f) as f32 / 127.0 - 0.5) * 0.62;
                                let mut base = clamp_dry(tile_center, ox, oz);
                                base.y -= 0.008;
                                let base_yaw = (((th >> 14) & 0xff) as f32 / 255.0) * TAU;
                                let tuft_h = 0.17 + (((th >> 22) & 15) as f32 / 15.0) * 0.14;
                                for b in 0..4 {
                                    let byaw = base_yaw + b as f32 * (TAU * 0.25) + 0.18;
                                    push_blade(
                                        &mut batch,
                                        &mut uv_b,
                                        base,
                                        byaw,
                                        0.028,
                                        tuft_h * (0.82 + 0.12 * (b & 1) as f32),
                                        tuft_h * 0.72,
                                        0.85,
                                        root_rgb,
                                        lerp3(tip_rgb, spire_ref, 0.28),
                                    );
                                }
                            }
                            if season != sandbox_world::Season::Spring && !h.is_multiple_of(3) {
                                let leaf_colors =
                                    [[0.86, 0.64, 0.24], [0.76, 0.44, 0.18], [0.68, 0.34, 0.16]];
                                for f in 0..2 {
                                    let lh = h.rotate_right((f as u32) * 23 + 11);
                                    let ox = ((lh & 0x7f) as f32 / 127.0 - 0.5) * 0.58;
                                    let oz = (((lh >> 7) & 0x7f) as f32 / 127.0 - 0.5) * 0.58;
                                    let mut base = clamp_dry(tile_center, ox, oz);
                                    base.y += 0.004;
                                    let lyaw = (((lh >> 14) & 0xff) as f32 / 255.0) * TAU;
                                    let lcol =
                                        leaf_colors[((lh >> 22) as usize) % leaf_colors.len()];
                                    push_blade(
                                        &mut batch,
                                        &mut uv_b,
                                        base,
                                        lyaw,
                                        0.052,
                                        0.028,
                                        0.068,
                                        0.10,
                                        lerp3(lcol, root_rgb, 0.22),
                                        lcol,
                                    );
                                }
                            }
                        }
                        // Layer 2c: Habitat-grouped understory ferns (MotherTreeUnderstory) and
                        // woodland-edge / riparian sedge tussocks on shaded or moist lawn margins.
                        if cluster_profile.fern_weight >= 0.46 && drift_n > 0.38 {
                            let fh = h.rotate_right(17);
                            let ox = ((fh & 0xff) as f32 / 255.0 - 0.5) * 0.78;
                            let oz = (((fh >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.78;
                            let mut base = clamp_dry(tile_center, ox, oz);
                            base.y -= 0.008;
                            let fyaw0 = (((fh >> 16) & 0xff) as f32 / 255.0) * TAU;
                            let ftall = (0.20 + 0.16 * cluster_profile.fern_weight)
                                * cluster_profile.height_scale;
                            for b in 0..5 {
                                let fyaw = fyaw0 + b as f32 * (TAU / 5.0);
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    fyaw,
                                    0.125,
                                    ftall * if b & 1 == 0 { 1.0 } else { 0.80 },
                                    ftall * 0.84,
                                    0.80,
                                    pal.forest_root,
                                    pal.forest_tip,
                                );
                            }
                        } else if (cluster_kind == HabitatClusterKind::WoodlandEdgeShrubs
                            && cluster_profile.edge_shrub_weight >= 0.72
                            && drift_n > 0.52)
                            || (cluster_kind == HabitatClusterKind::RiparianSedgeCluster
                                && cluster_profile.sedge_weight >= 0.70
                                && drift_n > 0.34)
                        {
                            let eh = h.rotate_left(23);
                            let ox = ((eh & 0xff) as f32 / 255.0 - 0.5) * 0.74;
                            let oz = (((eh >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.74;
                            let mut base = clamp_dry(tile_center, ox, oz);
                            base.y -= 0.008;
                            let eyaw = (((eh >> 16) & 0xff) as f32 / 255.0) * TAU;
                            let etall = (0.24 + 0.14 * drift_n) * cluster_profile.height_scale;
                            for b in 0..4 {
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    eyaw + b as f32 * (TAU * 0.25) + 0.25,
                                    0.056,
                                    etall * (0.86 + 0.14 * (b & 1) as f32),
                                    etall * 0.68,
                                    0.95,
                                    root_rgb,
                                    lerp3(tip_rgb, spire_ref, 0.32),
                                );
                            }
                        }
                        // Layer 3: Natural clustered wildflower & clover drifts (dormant in Winter,
                        // peaking in sunlit `MeadowWildflowerDrift` and receding under heavy shade).
                        let flower_thresh =
                            (0.76 - 0.21 * cluster_profile.wildflower_weight).clamp(0.54, 0.80);
                        if season != sandbox_world::Season::Winter
                            && flower_n > flower_thresh
                            && !h.is_multiple_of(3)
                        {
                            let species = ((wx * 0.09 + wz * 0.07).sin() * 2.0 + 2.0) as usize % 4;
                            let petal = match species {
                                0 => [0.97, 0.87, 0.40], // buttercup / dandelion
                                1 => [0.96, 0.95, 0.87], // daisy / white clover
                                2 => [0.82, 0.74, 0.94], // wild lavender
                                _ => [0.76, 0.87, 0.96], // meadow forget-me-not
                            };
                            let heads = 1 + usize::from(
                                flower_n > flower_thresh + 0.09
                                    && cluster_profile.wildflower_weight > 0.55,
                            );
                            for f in 0..heads {
                                let fh = h.rotate_left((f as u32) * 19 + 41);
                                let ox = ((fh & 0x7f) as f32 / 127.0 - 0.5) * 0.84;
                                let oz = (((fh >> 7) & 0x7f) as f32 / 127.0 - 0.5) * 0.84;
                                let base = clamp_dry(tile_center, ox, oz);
                                let stem_h = 0.21 + ((fh >> 14) & 15) as f32 * 0.011;
                                let yaw = ((fh >> 20) & 255) as f32 * TAU / 256.0;
                                for b in 0..3 {
                                    push_blade(
                                        &mut batch,
                                        &mut uv_b,
                                        base + Vec3::Y * (stem_h - 0.05),
                                        yaw + b as f32 * (TAU / 3.0),
                                        0.044,
                                        0.076,
                                        0.048,
                                        0.95,
                                        [0.52, 0.68, 0.34],
                                        petal,
                                    );
                                }
                            }
                        }
                    } else if drift_n > 0.42 && !h.is_multiple_of(3) {
                        // Mid LOD: organic clustered botanical meadow cards (breaks up uniform tile dots).
                        let th = h.rotate_left(5);
                        let ox = ((th & 0xff) as f32 / 255.0 - 0.5) * 0.94;
                        let oz = (((th >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.94;
                        let mut base = clamp_dry(tile_center, ox, oz);
                        base.y -= 0.01;
                        let yaw = (((th >> 16) & 0xff) as f32 / 255.0) * TAU;
                        let s_var = (((th >> 24) & 0x3f) as f32) / 63.0;
                        let card_root = lerp3(root_rgb, tip_rgb, 0.28);
                        push_meadow_card(
                            &mut card_positions,
                            &mut card_normals,
                            &mut card_uvs,
                            &mut card_uv_b,
                            &mut card_colors,
                            &mut card_indices,
                            base,
                            0,
                            yaw,
                            0.46 + 0.36 * s_var,
                            0.18 + 0.16 * s_var + 0.08 * drift_n,
                            card_root,
                            tip_rgb,
                        );
                    }
                }
                Terrain::Forest => {
                    let pal = seasonal_turf_palette(season);
                    let moss_root = lerp3(pal.forest_root, pal.warm_root, warm_n * 0.55);
                    let moss_tip = lerp3(pal.forest_tip, pal.warm_tip, warm_n * 0.55);
                    let fern_root = pal.forest_root;
                    let fern_tip = lerp3(pal.forest_tip, pal.cool_tip, warm_n * 0.5);

                    if near {
                        // Layer 1: Soft overlapping mossy wood-grass & sorrel ground carpet
                        // modulated by `MotherTreeUnderstory` / `WoodlandEdgeShrubs` density.
                        let base_tufts = 5 + ((drift_n * 3.0) as usize).min(3);
                        let tufts = ((base_tufts as f32) * cluster_profile.grass_density_mul)
                            .round()
                            .clamp(2.0, 8.0) as usize;
                        for t in 0..tufts {
                            let th = h.rotate_left((t as u32) * 13 + 7);
                            let ox = ((th & 0x1ff) as f32 / 511.0 - 0.5) * 1.06;
                            let oz = (((th >> 9) & 0x1ff) as f32 / 511.0 - 0.5) * 1.06;
                            let mut base = clamp_dry(tile_center, ox, oz);
                            base.y -= 0.010;
                            let yaw = (((th >> 18) & 0xff) as f32 / 255.0) * TAU;
                            let v = ((th >> 26) & 0x3f) as f32 / 63.0;
                            let tall =
                                (0.13 + 0.14 * v + 0.08 * drift_n) * cluster_profile.height_scale;
                            for b in 0..3 {
                                let bh_hash = th.rotate_right((b as u32) * 9 + 5);
                                let j_yaw = ((bh_hash & 0x3f) as f32 / 63.0 - 0.5) * 0.90;
                                let jx = (((bh_hash >> 6) & 0x1f) as f32 / 31.0 - 0.5) * 0.16;
                                let jz = (((bh_hash >> 11) & 0x1f) as f32 / 31.0 - 0.5) * 0.16;
                                let bw = 0.028 + ((bh_hash >> 16) & 0x1f) as f32 / 31.0 * 0.022;
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base + Vec3::new(jx, 0.0, jz),
                                    yaw + b as f32 * 2.094 + j_yaw,
                                    bw,
                                    tall * (0.74 + 0.36 * (b as f32 * 0.5)),
                                    tall * (0.52 + 0.26 * v),
                                    0.65,
                                    moss_root,
                                    moss_tip,
                                );
                            }
                        }
                        // Layer 2: Lush arching radial fern rosettes clustered in damp fBM glades
                        // (enriched under `MotherTreeUnderstory` canopy shade).
                        let fern_thresh =
                            (0.48 - 0.18 * cluster_profile.fern_weight).clamp(0.28, 0.48);
                        if drift_n > fern_thresh {
                            let rosettes = if drift_n > 0.62 || cluster_profile.fern_weight > 0.85 {
                                2
                            } else {
                                1
                            };
                            for r in 0..rosettes {
                                let rh = h.rotate_right((r as u32) * 19 + 11);
                                let ox = ((rh & 0xff) as f32 / 255.0 - 0.5) * 0.90;
                                let oz = (((rh >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.90;
                                let mut base = tile_center + Vec3::new(ox, 0.0, oz);
                                base.y = safe_height(base.x, base.z) - 0.008;
                                let base_yaw = (((rh >> 16) & 0xff) as f32 / 255.0) * TAU;
                                let tall = (0.25
                                    + 0.24 * drift_n
                                    + (((rh >> 24) & 31) as f32 / 31.0) * 0.11)
                                    * cluster_profile.height_scale;
                                for b in 0..6 {
                                    let fyaw =
                                        base_yaw + b as f32 * (TAU / 6.0) + (b & 1) as f32 * 0.14;
                                    let fh = tall * if b & 1 == 0 { 1.0 } else { 0.78 };
                                    push_blade(
                                        &mut batch,
                                        &mut uv_b,
                                        base,
                                        fyaw,
                                        0.165,
                                        fh,
                                        fh * 0.88,
                                        0.85,
                                        fern_root,
                                        fern_tip,
                                    );
                                }
                            }
                        }
                        // Layer 3: Subtle woodland anemone / wild white blossoms (dormant in Winter).
                        if season != sandbox_world::Season::Winter
                            && flower_n > 0.67
                            && h.is_multiple_of(2)
                        {
                            let ox = ((h & 0x7f) as f32 / 127.0 - 0.5) * 0.76;
                            let oz = (((h >> 7) & 0x7f) as f32 / 127.0 - 0.5) * 0.76;
                            let mut base = tile_center + Vec3::new(ox, 0.0, oz);
                            base.y = safe_height(base.x, base.z) + 0.16;
                            let petal = if (h >> 15) & 1 == 0 {
                                [0.95, 0.94, 0.86]
                            } else {
                                [0.94, 0.86, 0.48]
                            };
                            for b in 0..3 {
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    b as f32 * (TAU / 3.0),
                                    0.062,
                                    0.075,
                                    0.048,
                                    0.7,
                                    moss_tip,
                                    petal,
                                );
                            }
                        }
                    } else if (lx + lz) & 1 == 0 {
                        let base_yaw = ((h >> 16) & 0xff) as f32 / 255.0 * TAU;
                        let mut base = clamp_dry(tile_center, 0.0, 0.0);
                        base.y -= 0.01;
                        push_meadow_card(
                            &mut card_positions,
                            &mut card_normals,
                            &mut card_uvs,
                            &mut card_uv_b,
                            &mut card_colors,
                            &mut card_indices,
                            base,
                            3,
                            base_yaw,
                            0.74,
                            0.32 + 0.14 * drift_n,
                            fern_root,
                            fern_tip,
                        );
                    }
                }
                Terrain::Sand => {
                    // Multi-band riparian & dune ecology: scan 5 m radius for water and 4 m for turf.
                    let mut water_d2 = 999_i32;
                    let mut water_dir = Vec2::ZERO;
                    let mut turf_d2 = 999_i32;
                    for dz in -PAD..=PAD {
                        for dx in -PAD..=PAD {
                            if dx == 0 && dz == 0 {
                                continue;
                            }
                            let d2 = dx * dx + dz * dz;
                            if d2 > PAD * PAD {
                                continue;
                            }
                            let (nt, _) = at_grid(lx + dx, lz + dz);
                            if nt == Terrain::Water && d2 < water_d2 {
                                water_d2 = d2;
                                water_dir = Vec2::new(dx as f32, dz as f32);
                            } else if matches!(nt, Terrain::Grass | Terrain::Forest) && d2 < turf_d2
                            {
                                turf_d2 = d2;
                            }
                        }
                    }
                    let water_dist = (water_d2 as f32).sqrt();
                    let turf_dist = (turf_d2 as f32).sqrt();
                    let in_riparian = water_d2 <= PAD * PAD;
                    let in_spillover = turf_d2 <= 25;
                    if !in_riparian && !in_spillover {
                        continue;
                    }
                    // Organic noise-warped distance dissolves straight tile-edge bands.
                    let warped_w = water_dist + (0.5 - drift_n) * 2.8;
                    let warped_t = turf_dist + (0.5 - drift_n) * 2.2;
                    let sand_root = lerp3([0.34, 0.39, 0.22], [0.43, 0.43, 0.26], warm_n);
                    let sedge_root = lerp3([0.22, 0.34, 0.16], [0.31, 0.39, 0.20], warm_n);
                    let sedge_tip = lerp3([0.46, 0.60, 0.28], [0.62, 0.64, 0.33], warm_n);
                    let reed_tip = lerp3([0.42, 0.57, 0.25], [0.61, 0.61, 0.32], warm_n);

                    if !near {
                        if warped_w < 4.5 && drift_n > 0.28 {
                            let mut base = clamp_dry(tile_center, 0.0, 0.0);
                            base.y -= 0.01;
                            push_meadow_card(
                                &mut card_positions,
                                &mut card_normals,
                                &mut card_uvs,
                                &mut card_uv_b,
                                &mut card_colors,
                                &mut card_indices,
                                base,
                                2,
                                warm_n * TAU,
                                0.68,
                                0.42 + 0.24 * drift_n,
                                sedge_root,
                                sedge_tip,
                            );
                        }
                        continue;
                    }

                    // Band 0: Dense dry-bank reed & sedge skirts whose roots stay strictly on
                    // land (never inside Water tiles) while upper tips gracefully arch over the shore.
                    let riparian_scale = (0.85 + 0.35 * cluster_profile.sedge_weight)
                        * cluster_profile.height_scale.clamp(0.75, 1.35);
                    if water_dist <= 1.8 && drift_n > 0.08 {
                        let toward_water = water_dir.normalize_or_zero();
                        let water_yaw = toward_water.y.atan2(toward_water.x);
                        let clusters = ((12.0 + (drift_n * 5.0).min(5.0))
                            * (0.80 + 0.30 * cluster_profile.sedge_weight))
                            .round()
                            .clamp(6.0, 18.0) as usize;
                        for t in 0..clusters {
                            let th = h.rotate_left((t as u32) * 11 + 5);
                            let mut ox = ((th & 0x1ff) as f32 / 511.0 - 0.5) * 0.80;
                            let mut oz = (((th >> 9) & 0x1ff) as f32 / 511.0 - 0.5) * 0.80;
                            if t < 6 {
                                let nudge = 0.16 + 0.16 * (((th >> 18) & 31) as f32 / 31.0);
                                ox += toward_water.x * nudge;
                                oz += toward_water.y * nudge;
                            }
                            let mut base = clamp_dry(tile_center, ox, oz);
                            base.y -= 0.005;
                            let base_yaw = if t < 6 {
                                water_yaw + (((th >> 23) & 31) as f32 / 31.0 - 0.5) * 1.45
                            } else {
                                (((th >> 18) & 0xff) as f32 / 255.0) * TAU
                            };
                            let v = ((th >> 28) & 0x3f) as f32 / 63.0;
                            let tall = (0.34 + 0.32 * v + 0.26 * drift_n) * riparian_scale;
                            for b in 0..3 {
                                let byaw = base_yaw
                                    + (b as f32 - 1.0) * (if t < 6 { 0.56 } else { 1.88 })
                                    + (v - 0.5) * 0.42;
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    byaw,
                                    0.082 + 0.036 * v,
                                    tall * (0.80 + 0.28 * (b as f32 * 0.5)),
                                    tall * (if t < 6 { 0.92 } else { 0.54 }),
                                    1.10,
                                    sedge_root,
                                    sedge_tip,
                                );
                            }
                        }
                        // Tall swaying bullrushes & cattails rooted cleanly on the dry shoreline bank.
                        if drift_n > 0.30 {
                            let stalks = 4 + usize::from(drift_n > 0.55);
                            for s in 0..stalks {
                                let sh = h.rotate_right((s as u32) * 17 + 9);
                                let ox = ((sh & 0xff) as f32 / 255.0 - 0.5) * 0.70
                                    + toward_water.x * 0.12;
                                let oz = (((sh >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.70
                                    + toward_water.y * 0.12;
                                let mut base = clamp_dry(tile_center, ox, oz);
                                base.y -= 0.006;
                                let yaw = (((sh >> 16) & 0xff) as f32 / 255.0) * TAU;
                                let tall = 0.62
                                    + 0.38 * drift_n
                                    + (((sh >> 24) & 15) as f32 / 15.0) * 0.18;
                                let lean = tall * 0.28;
                                push_blade(
                                    &mut batch, &mut uv_b, base, yaw, 0.062, tall, lean, 1.30,
                                    sedge_root, reed_tip,
                                );
                                if s <= 1 && (sh >> 28) & 3 == 0 {
                                    push_cattail(&mut batch, &mut uv_b, base, yaw, tall, lean);
                                }
                            }
                        }
                    }

                    // Band 1: Thick organic riparian meadow bank fading smoothly across 0.4–8.2 m.
                    if in_riparian && warped_w > 0.4 && warped_w < 8.2 {
                        let bank_falloff = ((8.2 - warped_w) / 6.8).clamp(0.0, 1.0);
                        let density = (bank_falloff * (0.85 + 1.15 * drift_n) * 11.0) as usize;
                        for t in 0..density.min(13) {
                            let th = h.rotate_left((t as u32) * 13 + 21);
                            let ox = ((th & 0x1ff) as f32 / 511.0 - 0.5) * 0.96;
                            let oz = (((th >> 9) & 0x1ff) as f32 / 511.0 - 0.5) * 0.96;
                            let mut base = clamp_dry(tile_center, ox, oz);
                            base.y -= 0.008;
                            let yaw = (((th >> 18) & 0xff) as f32 / 255.0) * TAU;
                            let v = ((th >> 26) & 0x3f) as f32 / 63.0;
                            let tall = (0.16 + 0.28 * v) * (0.62 + 0.60 * bank_falloff);
                            let r_col = lerp3(sand_root, sedge_root, bank_falloff);
                            let t_col = lerp3([0.62, 0.61, 0.38], sedge_tip, bank_falloff);
                            for b in 0..3 {
                                let bh_hash = th.rotate_right((b as u32) * 7 + 3);
                                let j_yaw = ((bh_hash & 0x3f) as f32 / 63.0 - 0.5) * 0.85;
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    yaw + b as f32 * 2.094 + j_yaw,
                                    0.064 + 0.036 * v,
                                    tall * (0.76 + 0.28 * (b as f32 * 0.5)),
                                    tall * 0.56,
                                    1.02,
                                    r_col,
                                    t_col,
                                );
                            }
                        }
                        if bank_falloff > 0.25 && flower_n > 0.57 && !h.is_multiple_of(3) {
                            let petal = if (h >> 19) & 1 == 0 {
                                [0.96, 0.95, 0.86]
                            } else {
                                [0.96, 0.86, 0.40]
                            };
                            let ox = ((h & 0x7f) as f32 / 127.0 - 0.5) * 0.80;
                            let oz = (((h >> 7) & 0x7f) as f32 / 127.0 - 0.5) * 0.80;
                            let mut base = clamp_dry(tile_center, ox, oz);
                            base.y += 0.22;
                            for b in 0..3 {
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    b as f32 * (TAU / 3.0),
                                    0.070,
                                    0.088,
                                    0.055,
                                    1.0,
                                    sedge_tip,
                                    petal,
                                );
                            }
                        }
                    }

                    // Band 2: Organic meadow/dune grass creeping from adjacent Grass/Forest onto sand.
                    if in_spillover && warped_t < 4.5 {
                        let spill = ((4.5 - warped_t) / 3.5).clamp(0.0, 1.0);
                        let clusters = (spill * 6.5) as usize;
                        for t in 0..clusters.min(6) {
                            let th = h.rotate_right((t as u32) * 15 + 3);
                            let ox = ((th & 0xff) as f32 / 255.0 - 0.5) * 0.96;
                            let oz = (((th >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.96;
                            let mut base = clamp_dry(tile_center, ox, oz);
                            base.y -= 0.008;
                            let yaw = (((th >> 16) & 0xff) as f32 / 255.0) * TAU;
                            let tall =
                                0.13 + 0.16 * spill + (((th >> 24) & 15) as f32 / 15.0) * 0.08;
                            for b in 0..3 {
                                let j_yaw = (((th >> (b * 5)) & 0x1f) as f32 / 31.0 - 0.5) * 0.82;
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    yaw + b as f32 * 2.094 + j_yaw,
                                    0.068,
                                    tall,
                                    tall * 0.56,
                                    0.85,
                                    lerp3(sand_root, sedge_root, spill),
                                    lerp3([0.62, 0.61, 0.38], sedge_tip, spill),
                                );
                            }
                        }
                    }
                }
                Terrain::Field if near => {
                    let hedgerow =
                        [(-1, 0), (1, 0), (0, -1), (0, 1)]
                            .into_iter()
                            .any(|(dx, dz)| {
                                matches!(
                                    at_grid(lx + dx, lz + dz).0,
                                    Terrain::Grass | Terrain::Forest | Terrain::Road
                                )
                            });
                    if hedgerow {
                        for t in 0..4 {
                            let th = h.rotate_left((t as u32) * 11 + 2);
                            let ox = ((th & 0xff) as f32 / 255.0 - 0.5) * 1.02;
                            let oz = (((th >> 8) & 0xff) as f32 / 255.0 - 0.5) * 1.02;
                            let mut base = tile_center + Vec3::new(ox, 0.0, oz);
                            base.y = safe_height(base.x, base.z) - 0.006;
                            let yaw = (((th >> 16) & 0xff) as f32 / 255.0) * TAU;
                            let tall = 0.18 + 0.14 * drift_n;
                            for b in 0..3 {
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    yaw + b as f32 * (TAU / 3.0),
                                    0.105,
                                    tall,
                                    tall * 0.55,
                                    0.85,
                                    [0.52, 0.52, 0.31],
                                    [0.74, 0.71, 0.41],
                                );
                            }
                        }
                    } else if drift_n > 0.46 && h.is_multiple_of(3) {
                        // Warm golden-olive crop stubble / pasture wisps in organic streaks.
                        let ox = ((h & 0xff) as f32 / 255.0 - 0.5) * 0.88;
                        let oz = (((h >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.88;
                        let mut base = tile_center + Vec3::new(ox, 0.0, oz);
                        base.y = safe_height(base.x, base.z) - 0.005;
                        let base_yaw = ((h >> 16) & 0xff) as f32 / 255.0 * TAU;
                        for b in 0..3 {
                            push_blade(
                                &mut batch,
                                &mut uv_b,
                                base,
                                base_yaw + b as f32 * (TAU / 3.0),
                                0.095,
                                0.19 + 0.07 * warm_n,
                                0.10,
                                0.8,
                                [0.54, 0.49, 0.30],
                                [0.76, 0.69, 0.40],
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let blades_mesh = (!batch.indices.is_empty()).then(|| {
        batch
            .into_mesh()
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv_b.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, uv_b)
    });
    let cards_mesh = (!card_indices.is_empty()).then(|| {
        Mesh::new(
            bevy::mesh::PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, card_positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, card_normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, card_uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, card_uv_b)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, card_colors)
        .with_inserted_indices(bevy::mesh::Indices::U32(card_indices))
    });
    (blades_mesh, cards_mesh)
}

fn tree_collar(batch: &mut Batch, plant: &ParkPlant, origin: Point) {
    const SIDES: u32 = 10;
    let center = ground(plant.at) - ground(origin) + 0.006 * Vec3::Y;
    let base = batch.positions.len() as u32;
    batch.positions.push(center.to_array());
    batch.normals.push(Vec3::Y.to_array());
    batch.colors.push(color([0.25, 0.19, 0.14], 0.88));
    let heading = TAU * f32::from(plant.yaw) / 256.0;
    for i in 0..SIDES {
        let angle = heading + TAU * i as f32 / SIDES as f32;
        let grain = f32::from(plant.variant.rotate_left(i) & 15) / 15.0;
        let offset = (0.44 + 0.14 * grain) * Vec3::new(angle.cos(), 0.0, angle.sin());
        batch.positions.push((center + offset).to_array());
        batch.normals.push(Vec3::Y.to_array());
        batch
            .colors
            .push(color([0.30, 0.234, 0.172], 0.91 + 0.14 * grain));
        batch
            .indices
            .extend([base, base + 1 + (i + 1) % SIDES, base + 1 + i]);
    }
}

fn plant_managed(
    commands: &mut Commands,
    assets: &FieldAssets,
    trees: &canopy::Catalog,
    plant: &ParkPlant,
    coord: ChunkCoord,
    parent: Entity,
    lod: Lod,
) {
    if plant.kind.is_tree() {
        trees.plant_managed(commands, plant, coord, parent, lod);
        return;
    }
    let (kind, count) = match plant.kind {
        ParkPlantKind::Shrub => (PlantKind::Fern, if lod == Lod::Near { 5 } else { 3 }),
        ParkPlantKind::Flowers if lod != Lod::Far => (PlantKind::Wildflower, 3),
        ParkPlantKind::GroundCover if lod == Lod::Near => (PlantKind::Fern, 2),
        _ => return,
    };

    let h = visual_sample(0x5B2E_1147 ^ u64::from(plant.variant), plant.at);
    let jx = ((h & 0xff) as f32 / 255.0 - 0.5) * 0.56;
    let jz = (((h >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.56;
    let center = ground(plant.at) - ground(coord.origin()) + Vec3::new(jx, 0.0, jz);
    let radius = 0.1 * f32::from(plant.radius_dm);
    let height = 0.1 * f32::from(plant.height_dm);
    let yaw = ((h >> 16) & 0xff) as f32 * TAU / 256.0;
    for i in 0..count {
        let ih = h.rotate_left(i * 9 + 5);
        let ang_jitter = ((ih & 0x3f) as f32 / 63.0 - 0.5) * (0.72 * TAU / count as f32);
        let angle = yaw + TAU * i as f32 / count as f32 + ang_jitter;
        let jitter = ((ih >> 6) & 0x3f) as f32 / 63.0;
        let rad_frac = 0.20 + (((ih >> 12) & 0x3f) as f32 / 63.0) * 0.42;
        let sx_var = 0.86 + (((ih >> 18) & 0x1f) as f32 / 31.0) * 0.46;
        let sz_var = 0.86 + (((ih >> 23) & 0x1f) as f32 / 31.0) * 0.46;
        let offset = Vec3::new(angle.cos(), 0.0, angle.sin()) * (rad_frac * radius);
        let scale = Vec3::new(
            1.14 * radius * sx_var,
            height * (0.58 + jitter * 0.54),
            1.14 * radius * sz_var,
        );
        commands.spawn((
            Mesh3d(assets.plants[plant_index(kind)].clone()),
            MeshMaterial3d(assets.botanical.clone()),
            Transform::from_translation(center + offset + 0.003 * Vec3::Y)
                .with_rotation(Quat::from_rotation_y(angle))
                .with_scale(scale),
            ChildOf(parent),
            NotShadowCaster,
        ));
    }
}

/// Deterministic organic placement transform for flowering shrub/clump fixtures, adding XZ jitter,
/// varied yaw, and non-uniform silhouette scaling so plaza/bed plantings never read as uniform dots.
pub(crate) fn organic_clump_transform(
    plant: &ParkPlant,
    coord: ChunkCoord,
    raised_bed: bool,
) -> Transform {
    let h = visual_sample(0xC1F0_5EED ^ u64::from(plant.variant), plant.at);
    let base_scale = (0.2 * f32::from(plant.radius_dm)).min(0.1 * f32::from(plant.height_dm));
    let jitter_span = if raised_bed { 0.30_f32 } else { 0.64_f32 };
    let jx = ((h & 0xff) as f32 / 255.0 - 0.5) * jitter_span;
    let jz = (((h >> 8) & 0xff) as f32 / 255.0 - 0.5) * jitter_span;
    let scale_mul = 0.74 + (((h >> 16) & 0x3f) as f32 / 63.0) * 0.56;
    let aspect_x = 0.88 + (((h >> 22) & 0x1f) as f32 / 31.0) * 0.28;
    let aspect_y = 0.82 + (((h >> 27) & 0x1f) as f32 / 31.0) * 0.38;
    let aspect_z = 0.88 + (((h >> 32) & 0x1f) as f32 / 31.0) * 0.28;
    let yaw = (((h >> 37) & 0xff) as f32 / 255.0) * TAU;
    let base = ground(plant.at) - ground(coord.origin())
        + Vec3::new(jx, if raised_bed { 0.018 } else { 0.003 }, jz);
    Transform::from_translation(base)
        .with_rotation(Quat::from_rotation_y(yaw))
        .with_scale(Vec3::new(
            base_scale * scale_mul * aspect_x,
            base_scale * scale_mul * aspect_y,
            base_scale * scale_mul * aspect_z,
        ))
}

fn flowering_clump(
    commands: &mut Commands,
    assets: &FieldAssets,
    plant: &ParkPlant,
    coord: ChunkCoord,
    parent: Entity,
    raised_bed: bool,
) {
    let transform = organic_clump_transform(plant, coord, raised_bed);
    commands.spawn((
        WorldAssetRoot(assets.civic_flowers.clone()),
        transform,
        ChildOf(parent),
    ));
}

/// Season-aware linear base tint applied to both `botanical` understory and `highstreet_cover`
/// grass blades synced 1:1 with `natural_soil.wesl` (warm dormant olive/sage-ochre in Winter,
/// golden-olive in Autumn, vibrant temperate green in Spring/Summer).
pub(crate) fn seasonal_foliage_base_color(season: sandbox_world::Season) -> Color {
    match season {
        sandbox_world::Season::Spring => Color::linear_rgb(0.90, 0.96, 0.90),
        sandbox_world::Season::Summer => Color::linear_rgb(0.90, 0.94, 0.92),
        sandbox_world::Season::Autumn => Color::linear_rgb(0.98, 0.87, 0.74),
        sandbox_world::Season::Winter => Color::linear_rgb(0.94, 0.88, 0.76),
    }
}

/// Lift crushed dark linear roots (preventing dawn ink-blots), balance blue relative to green/red
/// (preventing Lab `b* > 24` neon yellow-green cast), tilt normals skyward, and apply warm
/// seasonal turf shifts (dormant olive/sage-ochre in Winter, golden-olive in Autumn).
pub(crate) fn polish_grass_cover_mesh(mesh: &mut Mesh, season: sandbox_world::Season) {
    if let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    {
        for rgba in colors.iter_mut() {
            let mut r = rgba[0].max(0.0);
            let mut g = rgba[1].max(0.0);
            let mut b = rgba[2].max(0.0);
            // Lift dark linear grass roots (`0.03..0.05` -> `>= 0.12`) so 07:16 dawn tufts never
            // collapse into pitch-black ink-blots.
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            if luma < 0.125 {
                let lift = if luma > 1e-4 {
                    (0.125 / luma).min(3.0)
                } else {
                    1.0
                };
                r = (r * lift).max(0.09);
                g = (g * lift).max(0.12);
                b = (b * lift).max(0.08);
            }
            // Keep blue channel balanced so warm directional sunlight never pushes CIE Lab `b* > 24`.
            b = b.max(g * 0.56).max(r * 0.62);
            match season {
                sandbox_world::Season::Winter => {
                    let y = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.13, 0.38);
                    // Warm dormant olive/sage-ochre synced to `natural_soil.wesl` (eliminates
                    // neutral concrete-grey desaturation spikes while toning down summer green).
                    r = r * 0.24 + (y * 1.08) * 0.76;
                    g = g * 0.24 + (y * 1.02) * 0.76;
                    b = b * 0.24 + (y * 0.91) * 0.76;
                }
                sandbox_world::Season::Autumn => {
                    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    r = r * 0.65 + (y * 1.15) * 0.35;
                    g = g * 0.65 + (y * 0.96) * 0.35;
                    b = b * 0.65 + (y * 0.66) * 0.35;
                }
                _ => {}
            }
            rgba[0] = r;
            rgba[1] = g;
            rgba[2] = b;
        }
    }
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(normals)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
    {
        for n in normals.iter_mut() {
            let v = Vec3::from_array(*n);
            *n = (v * 0.30 + Vec3::Y * 0.70).normalize_or(Vec3::Y).to_array();
        }
    }
}

fn sway(
    expedition: Res<Expedition>,
    assets: Res<FieldAssets>,
    mut wind_materials: ResMut<Assets<GrassWindMaterial>>,
    mut stems: Query<(&Stem, &mut Transform)>,
) {
    let t = clock(&expedition);
    let seasonal_tint = seasonal_foliage_base_color(expedition.world.season());
    for handle in [&assets.botanical, &assets.highstreet_cover] {
        if let Some(mut mat) = wind_materials.get_mut(handle) {
            let prev = mat.extension.wind_params.x;
            mat.extension.wind_params.w = if prev == 0.0 && t > 1.0 { t } else { prev };
            mat.extension.wind_params.x = t;
            if mat.base.base_color != seasonal_tint {
                mat.base.base_color = seasonal_tint;
            }
        }
    }
    for (stem, mut pose) in &mut stems {
        pose.rotation = stem.rotation(t);
    }
}

fn clock(expedition: &Expedition) -> f32 {
    (expedition.world.inhabitant_tick() % 4096) as f32 * 0.65
        + expedition.world.tick_fraction() * 0.65
}

struct GroundView {
    parent: Entity,
    habitat: Option<EcologyChunk>,
    ng_mask_bits: Option<[u64; 9]>,
}
struct AnimalView {
    body: Entity,
    wake: Option<Entity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct OutdoorPrepKey {
    coord: ChunkCoord,
    lod: Lod,
    epoch: u64,
    season: sandbox_world::Season,
}

#[derive(Default)]
struct NonGridCanopyPlan {
    trees: Vec<(ParkPlant, bool)>,
    flower_poses: Vec<Transform>,
    courtyard_flora: Option<Batch>,
    /// Warm amber recessed diffuser sleeves for CivicPlaza path bollards & globe lamps
    /// rendered on the existing `ViewAssets::lamp_bulb` handle (`0` new `StandardMaterial`s).
    bollard_lamp_bulbs: Option<Batch>,
}

/// Complete CPU-side outdoor chunk payload computed off-thread on `AsyncComputeTaskPool`:
/// includes `meadow_carpet_mesh`, alpha-masked botanical meadow cards (`lower_cover_mesh` +
/// `meadow_cards_mesh`), pre-polished `highstreet_cover` meshes, padded non-grid bitset,
/// pre-filtered canopy + supplemental stems, and non-grid avenue trees.
struct OutdoorAsyncPrep {
    key: OutdoorPrepKey,
    ng_mask_bits: Option<[u64; 9]>,
    exclusion_grid: Arc<FoliageExclusionGrid>,
    front_garden_cells: FxHashSet<Point>,
    lower_cover_mesh: Option<Mesh>,
    highstreet_cover: Option<worldgen::regional::HighStreetCover>,
    highstreet_cover_mesh: Option<Mesh>,
    meadow_carpet_mesh: Option<Mesh>,
    meadow_cards_mesh: Option<Mesh>,
    habitat: Option<EcologyChunk>,
    prepared_natural_stems: Vec<canopy::PreparedNaturalStem>,
    non_grid_canopy: NonGridCanopyPlan,
}

#[derive(Resource, Default)]
struct OutdoorScene {
    source: Option<(u64, u32)>,
    last_epoch: u64,
    ground: BTreeMap<ChunkCoord, GroundView>,
    animals: BTreeMap<u64, AnimalView>,
    inflight_prep: FxHashMap<OutdoorPrepKey, Task<Box<OutdoorAsyncPrep>>>,
    ready_prep: FxHashMap<ChunkCoord, Box<OutdoorAsyncPrep>>,
}

impl OutdoorScene {
    fn clear_async(&mut self) {
        self.inflight_prep.clear();
        self.ready_prep.clear();
    }

    fn poll_async_prep(
        &mut self,
        epoch: u64,
        season: sandbox_world::Season,
        valid_coords: &BTreeMap<ChunkCoord, crate::ChunkView>,
    ) {
        let mut completed = Vec::new();
        let mut stale = Vec::new();
        for (&key, task) in &mut self.inflight_prep {
            if let Some(prep) = block_on(future::poll_once(task)) {
                let keep = key.epoch == epoch
                    && key.season == season
                    && valid_coords
                        .get(&key.coord)
                        .is_some_and(|view| view.lod == key.lod);
                if keep {
                    completed.push((key, prep));
                } else {
                    stale.push(key);
                }
            }
        }
        for key in stale {
            self.inflight_prep.remove(&key);
        }
        for (key, prep) in completed {
            self.inflight_prep.remove(&key);
            self.ready_prep.insert(key.coord, prep);
        }
        self.ready_prep.retain(|coord, prep| {
            prep.key.epoch == epoch
                && prep.key.season == season
                && valid_coords
                    .get(coord)
                    .is_some_and(|view| view.lod == prep.key.lod)
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn try_spawn_outdoor_prep_task(
        &mut self,
        worker_world: Arc<sandbox_world::Sandbox>,
        key: OutdoorPrepKey,
        fixture_tier: crate::scene_kit::FixtureTier,
        canopy_cfg: canopy::PreparedCanopyConfig,
        uses_native_canopy: bool,
        incoming_prebuilt: Option<crate::streaming::OutdoorPrebuiltChunk>,
    ) -> bool {
        let limit = crate::streaming::worker_queue_limit(MAX_INFLIGHT_OUTDOOR_PREP_TASKS);
        if self.inflight_prep.len() >= limit
            || self.inflight_prep.contains_key(&key)
            || self
                .ready_prep
                .get(&key.coord)
                .is_some_and(|p| p.key == key)
        {
            return false;
        }
        let pool = AsyncComputeTaskPool::get_or_init(crate::streaming::fallback_async_pool);
        let task = pool.spawn(async move {
            Box::new(build_outdoor_prep_cpu(
                &worker_world,
                key,
                fixture_tier,
                canopy_cfg,
                uses_native_canopy,
                incoming_prebuilt,
            ))
        });
        self.inflight_prep.insert(key, task);
        true
    }
}

fn hits_kept_building_at(world: &sandbox_world::Sandbox, pt: Point) -> bool {
    for dz in -2..=2 {
        for dx in -2..=2 {
            let q = Point::new(pt.x + dx, pt.y + dz);
            if world.worldgen().building_id_at(q).is_some()
                || world.tile(q).terrain == worldgen::Terrain::Floor
            {
                return true;
            }
        }
    }
    false
}

/// Pure off-thread CPU builder for one chunk's outdoor meshes, grass polish, and canopy filtering.
#[allow(clippy::too_many_arguments)]
fn build_outdoor_prep_cpu(
    world: &sandbox_world::Sandbox,
    key: OutdoorPrepKey,
    fixture_tier: crate::scene_kit::FixtureTier,
    canopy_cfg: canopy::PreparedCanopyConfig,
    uses_native_canopy: bool,
    mut incoming_prebuilt: Option<crate::streaming::OutdoorPrebuiltChunk>,
) -> OutdoorAsyncPrep {
    let coord = key.coord;
    let lod = key.lod;
    let season = key.season;
    let chunk_origin = coord.origin();
    let ng_mask_bits = super::chunk::non_grid_mask_bitset_padded(world, coord, 1.65, 0.85);
    let is_non_grid_blocked = |point: Point| {
        ng_mask_bits
            .as_ref()
            .is_some_and(|bits| super::chunk::chunk_bitset_contains(bits, chunk_origin, point))
    };
    let front_garden_cells = incoming_prebuilt
        .as_mut()
        .map(|p| std::mem::take(&mut p.front_garden_cells))
        .unwrap_or_else(|| {
            let mut cells = FxHashSet::default();
            if let WorldSource::Region(region) = world.worldgen() {
                for dz in 0..worldgen::CHUNK_SIZE {
                    for dx in 0..worldgen::CHUNK_SIZE {
                        let pt = Point::new(chunk_origin.x + dx, chunk_origin.y + dz);
                        if tile_is_paved_hardscape(region, pt) {
                            cells.insert(pt);
                        }
                    }
                }
            }
            cells
        });
    let in_front_garden = |point: Point| {
        is_non_grid_blocked(point)
            || super::chunk::point_inside_rv_pad_world(world, point)
            || front_garden_cells.contains(&point)
    };
    let relief = match world.worldgen() {
        WorldSource::Region(region) => region.terrain_surface(coord),
        WorldSource::Expedition(_) => None,
    };
    let terrain_height = |x: f32, z: f32| {
        relief
            .as_ref()
            .map_or(0.0, |surface| super::terrain_surface_y(surface, x, z))
    };

    // 1. Build the chunk's compact deterministic `0.5 m` bi-directional `FoliageExclusionGrid`
    //    (roads/sidewalk splines + shoulders, buildings/doorways/porches, water basins, public canopy).
    let mut exclusion_grid = FoliageExclusionGrid::build_for_chunk(world, coord);

    let habitat = if lod == Lod::Far {
        None
    } else {
        Some(
            incoming_prebuilt
                .as_mut()
                .and_then(|p| p.habitat.take())
                .unwrap_or_else(|| world.ecology_chunk(coord)),
        )
    };

    let prepared_natural_stems = if uses_native_canopy {
        let blocked = |pt: Point| {
            let lx = pt.x.saturating_sub(chunk_origin.x) as f32;
            let lz = pt.y.saturating_sub(chunk_origin.y) as f32;
            is_non_grid_blocked(pt)
                || hits_kept_building_at(world, pt)
                || super::chunk::point_inside_rv_pad_world(world, pt)
                || !exclusion_grid.can_place_canopy_stem_local(lx, lz, 0.55)
        };
        if let Some(hab) = habitat.as_ref() {
            canopy::prepare_natural_stems(
                world,
                coord,
                &hab.canopy,
                canopy_cfg,
                terrain_height,
                blocked,
            )
        } else {
            let stems = world.canopy_in_chunk(coord);
            canopy::prepare_natural_stems(world, coord, &stems, canopy_cfg, terrain_height, blocked)
        }
    } else {
        Vec::new()
    };

    let non_grid_canopy = if let WorldSource::Region(region) = world.worldgen()
        && region.features().non_grid_towns
        && lod != Lod::Far
    {
        plan_non_grid_urban_canopy(region, coord, relief.as_deref(), lod, season)
    } else {
        NonGridCanopyPlan::default()
    };

    // 2. Bi-directional canopy stamp: project accepted tall-tree trunks & dense overhead crowns
    //    back into `FoliageExclusionGrid` so understory foliage clears trunk collars and shifts
    //    organically into `MotherTreeUnderstory` / `WoodlandEdgeShrubs` across the drip-line.
    for stem in &prepared_natural_stems {
        let center = Vec2::new(stem.pose.translation.x, stem.pose.translation.z);
        let trunk_r = (0.46 * stem.pose.scale.x).clamp(0.42, 0.85);
        let canopy_r = stem.woodland_radius.max(2.2).clamp(2.2, 4.6);
        exclusion_grid.stamp_tree_canopy_local(
            center,
            trunk_r,
            canopy_r,
            if stem.mature { 0.90 } else { 0.72 },
        );
    }
    for (plant, _) in &non_grid_canopy.trees {
        let center = Vec2::new(
            plant.at.x.saturating_sub(chunk_origin.x) as f32,
            plant.at.y.saturating_sub(chunk_origin.y) as f32,
        );
        let canopy_r = (0.1 * f32::from(plant.radius_dm)).clamp(1.8, 4.2);
        exclusion_grid.stamp_tree_canopy_local(center, 0.52, canopy_r, 0.78);
    }
    let exclusion_grid = Arc::new(exclusion_grid);

    let excluded_tile =
        |point: Point| in_front_garden(point) || exclusion_grid.is_excluded_point(point);

    let lower_cover = incoming_prebuilt
        .as_mut()
        .and_then(|p| p.lower_cover.take())
        .or_else(|| {
            (world.generation_version() >= HABITAT_COVER_REGION_GENERATOR_VERSION)
                .then(|| world.habitat_cover_in_chunk(coord))
        });
    // Replace untextured opaque shard tufts (`habitat-cover-v210.bin`) with unified alpha-masked
    // botanical meadow cards (`prairie-understory-Diffuse.ktx2`, `AlphaMode::Mask(0.45)`).
    let lower_cover_mesh = lower_cover.as_ref().and_then(|cover| {
        habitat_cover::botanical_card_mesh(cover, coord, lod, season, excluded_tile, terrain_height)
    });

    let highstreet_cover = incoming_prebuilt
        .as_mut()
        .and_then(|p| p.highstreet_cover.take())
        .or_else(|| {
            if lod != Lod::Far
                && let WorldSource::Region(region) = world.worldgen()
            {
                Some(region.highstreet_cover_in_chunk(coord))
            } else {
                None
            }
        });
    let mut highstreet_cover_mesh = incoming_prebuilt
        .as_mut()
        .and_then(|p| p.highstreet_cover_mesh.take())
        .or_else(|| {
            highstreet_cover
                .as_ref()
                .and_then(|cover| highstreet_cover::mesh(cover, coord, fixture_tier, excluded_tile))
        });
    if let Some(mesh) = highstreet_cover_mesh.as_mut() {
        polish_grass_cover_mesh(mesh, season);
    }

    let (meadow_carpet, meadow_cards) =
        meadow_carpet_mesh(world, coord, lod, terrain_height, &exclusion_grid);

    OutdoorAsyncPrep {
        key,
        ng_mask_bits,
        exclusion_grid,
        front_garden_cells,
        lower_cover_mesh,
        highstreet_cover,
        highstreet_cover_mesh,
        meadow_carpet_mesh: meadow_carpet,
        meadow_cards_mesh: meadow_cards,
        habitat,
        prepared_natural_stems,
        non_grid_canopy,
    }
}

#[derive(SystemParam)]
struct OutdoorCommands<'w, 's> {
    commands: Commands<'w, 's>,
    observer: Option<ResMut<'w, Observation>>,
    streaming: Option<ResMut<'w, crate::streaming::StreamingState>>,
}

fn sync(
    OutdoorCommands {
        mut commands,
        mut observer,
        mut streaming,
    }: OutdoorCommands,
    expedition: Res<Expedition>,
    assets: Res<FieldAssets>,
    view_assets: Res<ViewAssets>,
    mut scene: ResMut<OutdoorScene>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut transforms: Query<&mut Transform, With<OutdoorAnimal>>,
) {
    let frame_started = Instant::now();
    let world = &expedition.world;
    let source = (world.seed(), world.generation_version());
    let epoch = expedition.view_restore_epoch;
    let season = world.season();
    let trees = assets.trees.catalog(world.generation_version());
    let batched_understory = world.generation_version() >= DISTRICT_CANOPY_REGION_GENERATOR_VERSION;
    if scene.source != Some(source) || scene.last_epoch != epoch {
        scene.ground.clear();
        scene.clear_async();
        scene.source = Some(source);
        scene.last_epoch = epoch;
    }
    scene
        .ground
        .retain(|coord, _| expedition.views.contains_key(coord));
    scene.poll_async_prep(epoch, season, &expedition.views);

    let profiling = observer.as_ref().is_some_and(|obs| obs.profiling());
    let player_chunk = world.player().chunk();
    let mut pending: Vec<(i64, ChunkCoord, Entity, Lod)> = expedition
        .views
        .iter()
        .filter(|&(coord, view)| {
            !scene
                .ground
                .get(coord)
                .is_some_and(|entry| entry.parent == view.entity)
        })
        .map(|(&coord, view)| {
            let dx = i64::from(coord.x - player_chunk.x);
            let dy = i64::from(coord.y - player_chunk.y);
            (dx * dx + dy * dy, coord, view.entity, view.lod)
        })
        .collect();
    pending.sort_unstable_by_key(|&(d2, coord, _, _)| (d2, coord.x, coord.y));

    let canopy_cfg = assets.trees.prepared_config();
    let uses_native_canopy = view_assets.uses_native_canopy();
    let mut committed_this_frame = 0usize;

    for (_, coord, parent_entity, lod) in pending {
        let key = OutdoorPrepKey {
            coord,
            lod,
            epoch,
            season,
        };
        let ready = scene
            .ready_prep
            .remove(&coord)
            .filter(|prep| prep.key == key);
        if ready.is_none()
            && let Some(s) = streaming.as_deref_mut()
            && let Some(worker_world) = s.async_world().cloned()
            && !s.is_chunk_edited(coord)
        {
            if !scene.inflight_prep.contains_key(&key) {
                let incoming = s.take_outdoor(coord, lod, epoch);
                let _ = scene.try_spawn_outdoor_prep_task(
                    worker_world,
                    key,
                    view_assets.kit.fixture_tier,
                    canopy_cfg,
                    uses_native_canopy,
                    incoming,
                );
            }
            continue;
        }

        if !outdoor_commit_budget_allows(committed_this_frame, frame_started.elapsed()) {
            if let Some(prep) = ready {
                scene.ready_prep.insert(coord, prep);
            }
            break;
        }

        let started = profiling.then(Instant::now);
        let prep = match ready {
            Some(prep) => prep,
            None => {
                let incoming = streaming
                    .as_deref_mut()
                    .and_then(|s| s.take_outdoor(coord, lod, epoch));
                Box::new(build_outdoor_prep_cpu(
                    world,
                    key,
                    view_assets.kit.fixture_tier,
                    canopy_cfg,
                    uses_native_canopy,
                    incoming,
                ))
            }
        };
        let mut prep = *prep;

        let parks: Vec<_> = if world.generation_version() >= MANAGED_PARK_REGION_GENERATOR_VERSION {
            world
                .settlement_tracts_in_chunk(coord)
                .into_iter()
                .filter_map(|site| site.park.as_ref())
                .chain(
                    world
                        .urban_districts_in_chunk(coord)
                        .into_iter()
                        .flat_map(worldgen::regional::UrbanDistrict::parks),
                )
                .collect()
        } else {
            Vec::new()
        };
        let chunk_origin = coord.origin();
        let ng_mask_bits = prep.ng_mask_bits;
        let is_non_grid_blocked = |point: Point| {
            ng_mask_bits
                .as_ref()
                .is_some_and(|bits| super::chunk::chunk_bitset_contains(bits, chunk_origin, point))
        };
        let fitted_parks = world.generation_version() >= PARK_PLANTING_FIT_REGION_GENERATOR_VERSION;
        for (park, plant) in parks
            .iter()
            .flat_map(|&park| park.plants().map(move |plant| (park, plant)))
            .filter(|(_, plant)| plant.at.chunk() == coord)
        {
            if is_non_grid_blocked(plant.at) {
                continue;
            }
            if park.compact_birch().is_some_and(|tree| tree.at == plant.at) {
                assets
                    .trees
                    .plant_compact_birch(&mut commands, plant, coord, parent_entity, lod);
                continue;
            }
            if fitted_parks && plant.kind == ParkPlantKind::Shrub {
                // The tract's chunk batch draws the same signed placement.
                continue;
            }
            if fitted_parks
                && lod == Lod::Near
                && plant.kind == ParkPlantKind::Flowers
                && plant.height_dm == 4
                && visual_sample(world.seed(), plant.at).is_multiple_of(3)
            {
                flowering_clump(&mut commands, &assets, plant, coord, parent_entity, false);
            } else {
                plant_managed(
                    &mut commands,
                    &assets,
                    trees,
                    plant,
                    coord,
                    parent_entity,
                    lod,
                );
            }
        }
        if let WorldSource::Region(region) = world.worldgen() {
            let corner_commons = corner_commons::ChunkCorners::new(world, coord);
            for plant in corner_commons
                .trees()
                .filter(|plant| plant.at.chunk() == coord)
            {
                if is_non_grid_blocked(plant.at) {
                    continue;
                }
                trees.plant_managed(&mut commands, &plant, coord, parent_entity, lod);
            }
            for plant in region.civic_plants_in_chunk(coord) {
                if is_non_grid_blocked(plant.at) {
                    continue;
                }
                if world.generation_version() >= CIVIC_PLANTING_FIT_REGION_GENERATOR_VERSION
                    && plant.kind == ParkPlantKind::Flowers
                    && lod == Lod::Near
                {
                    let raised_bed = world.civic_site_at(plant.at).is_some_and(|site| {
                        site.tile(plant.at) == Some(worldgen::CivicTile::Planting)
                    });
                    flowering_clump(
                        &mut commands,
                        &assets,
                        plant,
                        coord,
                        parent_entity,
                        raised_bed,
                    );
                } else if plant.kind != ParkPlantKind::Shrub {
                    plant_managed(
                        &mut commands,
                        &assets,
                        trees,
                        plant,
                        coord,
                        parent_entity,
                        lod,
                    );
                }
            }
        }
        let (verges, new_canopy) = match world.worldgen() {
            WorldSource::Region(region) => (
                region.urban_verge_plants_in_chunk(coord),
                if batched_understory {
                    region.public_canopy_in_chunk(coord)
                } else {
                    &[]
                },
            ),
            _ => (&[][..], &[][..]),
        };
        let mut collars = Batch::default();
        for plant in new_canopy {
            if is_non_grid_blocked(plant.at)
                || super::chunk::point_inside_rv_pad_world(world, plant.at)
            {
                continue;
            }
            if lod == Lod::Near {
                tree_collar(&mut collars, plant, coord.origin());
            }
            if plant.kind == ParkPlantKind::Elm {
                assets
                    .trees
                    .plant_street_elm(&mut commands, plant, coord, parent_entity, lod);
            } else {
                trees.plant_managed(&mut commands, plant, coord, parent_entity, lod);
            }
        }
        if !prep.non_grid_canopy.trees.is_empty()
            || !prep.non_grid_canopy.flower_poses.is_empty()
            || prep.non_grid_canopy.courtyard_flora.is_some()
        {
            spawn_non_grid_urban_canopy_plan(
                &mut commands,
                &mut meshes,
                &view_assets,
                &mut prep.non_grid_canopy,
                coord,
                parent_entity,
                lod,
                &assets.trees,
                trees,
                &assets.civic_flowers,
            );
        }
        if !collars.positions.is_empty() {
            commands.spawn((
                Mesh3d(meshes.add(collars.into_mesh())),
                MeshMaterial3d(view_assets.material.clone()),
                Transform::IDENTITY,
                ChildOf(parent_entity),
                NotShadowCaster,
            ));
        }
        let front_gardens = &prep.front_garden_cells;
        let in_front_garden = |point: Point| {
            is_non_grid_blocked(point)
                || super::chunk::point_inside_rv_pad_world(world, point)
                || front_gardens.contains(&point)
        };
        let mut shrubs = Batch::default();
        for plant in verges
            .iter()
            .filter(|plant| !in_front_garden(plant.at) && !is_non_grid_blocked(plant.at))
        {
            match plant.kind {
                ParkPlantKind::Shrub => {
                    let sh = visual_sample(world.seed() ^ 0x4A9C_31F1, plant.at);
                    let foliage = match season {
                        sandbox_world::Season::Winter => {
                            [[0.38, 0.40, 0.29], [0.42, 0.43, 0.31], [0.40, 0.41, 0.30]]
                        }
                        sandbox_world::Season::Autumn => {
                            [[0.44, 0.40, 0.29], [0.48, 0.42, 0.30], [0.46, 0.38, 0.29]]
                        }
                        _ => [[0.32, 0.45, 0.31], [0.35, 0.49, 0.34], [0.36, 0.45, 0.33]],
                    }[((sh >> 3) as usize + usize::from(plant.variant)) % 3];
                    let jx = ((sh & 0xff) as f32 / 255.0 - 0.5) * 0.58;
                    let jz = (((sh >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.58;
                    let mut varied = *plant;
                    let r_mul = 0.78 + (((sh >> 16) & 0x3f) as f32 / 63.0) * 0.46;
                    let h_mul = 0.74 + (((sh >> 22) & 0x3f) as f32 / 63.0) * 0.52;
                    varied.radius_dm =
                        ((f32::from(plant.radius_dm) * r_mul).round() as u8).clamp(3, 18);
                    varied.height_dm =
                        ((f32::from(plant.height_dm) * h_mul).round() as u8).clamp(4, 22);
                    varied.yaw = plant.yaw.wrapping_add(((sh >> 28) & 0xff) as u8);
                    tract::park_shrub(
                        &mut shrubs,
                        ground_rel(plant.at, chunk_origin) + Vec3::new(jx, 0.0, jz),
                        &varied,
                        color(foliage, 1.),
                        lod,
                        sh,
                    );
                }
                ParkPlantKind::Flowers if lod == Lod::Near && plant.variant.is_multiple_of(2) => {
                    flowering_clump(&mut commands, &assets, plant, coord, parent_entity, false);
                }
                _ => plant_managed(
                    &mut commands,
                    &assets,
                    trees,
                    plant,
                    coord,
                    parent_entity,
                    lod,
                ),
            }
        }
        if !shrubs.positions.is_empty() {
            shrubs.prebuild(view_assets.live.is_some(), chunk_origin);
            shrubs.spawn(&mut commands, &mut meshes, &view_assets, parent_entity);
        }
        let relief = match world.worldgen() {
            WorldSource::Region(region) => region.terrain_surface(coord),
            WorldSource::Expedition(_) => None,
        };
        let terrain_height = |x, z| {
            relief
                .as_ref()
                .map_or(0.0, |surface| super::terrain_surface_y(surface, x, z))
        };
        let _ = scene.ground.remove(&coord);
        if let Some(mesh) = prep.lower_cover_mesh.take() {
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(assets.botanical.clone()),
                Transform::IDENTITY,
                ChildOf(parent_entity),
                NotShadowCaster,
            ));
        }
        if let Some(mesh) = prep.meadow_cards_mesh.take() {
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(assets.botanical.clone()),
                Transform::IDENTITY,
                ChildOf(parent_entity),
                NotShadowCaster,
            ));
        }
        if let Some(mesh) = prep.highstreet_cover_mesh.take() {
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(assets.highstreet_cover.clone()),
                Transform::IDENTITY,
                ChildOf(parent_entity),
                NotShadowCaster,
            ));
        }
        if let Some(carpet) = prep.meadow_carpet_mesh.take() {
            commands.spawn((
                Mesh3d(meshes.add(carpet)),
                MeshMaterial3d(assets.highstreet_cover.clone()),
                Transform::IDENTITY,
                ChildOf(parent_entity),
                NotShadowCaster,
            ));
        }
        let cover = prep.highstreet_cover.as_ref();
        if let Some(habitat) = prep.habitat.as_ref() {
            plant_chunk(
                (&mut commands, &mut meshes),
                &assets,
                habitat,
                &prep.exclusion_grid,
                |point| {
                    is_non_grid_blocked(point)
                        || in_front_garden(point)
                        || cover.is_some_and(|cover| cover.manages(point))
                        || verges
                            .binary_search_by_key(&point, |plant| plant.at)
                            .is_ok()
                        || new_canopy.iter().any(|plant| plant.at == point)
                        || parks.iter().any(|park| park.tile(point).is_some())
                        || (world.generation_version() >= CIVIC_PLANTING_REGION_GENERATOR_VERSION
                            && world.civic_site_at(point).is_some())
                },
                (coord, parent_entity),
                (lod, batched_understory),
                terrain_height,
            );
        }
        if uses_native_canopy && !prep.prepared_natural_stems.is_empty() {
            assets.trees.plant_prepared_natural(
                &mut commands,
                world,
                &prep.prepared_natural_stems,
                parent_entity,
                lod,
            );
        }
        scene.ground.insert(
            coord,
            GroundView {
                parent: parent_entity,
                habitat: prep.habitat,
                ng_mask_bits,
            },
        );
        committed_this_frame += 1;
        if let Some(started) = started
            && let Some(observer) = observer.as_deref_mut()
        {
            observer.record_outdoor_work(started);
        }
    }
    let tick = world.inhabitant_tick();
    let phase = world.tick_fraction();
    let time = clock(&expedition);
    let above_station = !super::subway::below_street(world);
    let animals = scene
        .ground
        .iter()
        .filter(|_| above_station)
        .filter_map(|(&coord, entry)| {
            let h = entry.habitat.as_ref()?;
            let origin = coord.origin();
            let bits = entry.ng_mask_bits;
            Some(h.animals(tick).filter(move |animal| {
                let ng_blocked = |pt: Point| {
                    bits.as_ref()
                        .is_some_and(|b| super::chunk::chunk_bitset_contains(b, origin, pt))
                };
                if ng_blocked(animal.at) || ng_blocked(animal.next) {
                    return false;
                }
                if animal.species == Species::Mallard {
                    world.worldgen().building_id_at(animal.at).is_none()
                        && world.worldgen().building_id_at(animal.next).is_none()
                } else {
                    world.is_wild_fauna_tile_allowed(animal.at)
                        && world.is_wild_fauna_tile_allowed(animal.next)
                }
            }))
        })
        .flatten()
        .collect::<Vec<_>>();
    let mut present = BTreeSet::new();
    for animal in animals {
        present.insert(animal.id);
        let origin = expedition.render_origin;
        let (body, wake) = poses(animal, phase, time, origin, |x, z| {
            terrain_y(world, origin, x, z)
        });
        let view = scene
            .animals
            .entry(animal.id)
            .or_insert_with(|| AnimalView {
                body: commands
                    .spawn((
                        OutdoorAnimal,
                        Mesh3d(assets.fauna[&animal.species].clone()),
                        MeshMaterial3d(assets.coat.clone()),
                        body,
                    ))
                    .id(),
                wake: wake.map(|t| {
                    commands
                        .spawn((
                            OutdoorAnimal,
                            Mesh3d(assets.ripple.clone()),
                            MeshMaterial3d(assets.water.clone()),
                            t,
                            NotShadowCaster,
                        ))
                        .id()
                }),
            });
        if let Ok(mut t) = transforms.get_mut(view.body) {
            *t = body;
        }
        if let (Some(id), Some(wake)) = (view.wake, wake)
            && let Ok(mut t) = transforms.get_mut(id)
        {
            *t = wake;
        }
    }
    scene.animals.retain(|id, view| {
        if present.contains(id) {
            return true;
        }
        commands.entity(view.body).try_despawn();
        if let Some(wake) = view.wake {
            commands.entity(wake).try_despawn();
        }
        false
    });
}

fn poses(
    p: AnimalPose,
    fraction: f32,
    time: f32,
    origin: Point,
    terrain_height: impl Fn(f32, f32) -> f32,
) -> (Transform, Option<Transform>) {
    let travel = (f32::from(p.phase) + fraction) / f32::from(p.step_ticks);
    let moving = p.at != p.next;
    let yaw = -FRAC_PI_2 * f32::from(p.facing);
    let mut base = ground_rel(p.at, origin).lerp(ground_rel(p.next, origin), travel);
    if p.species != Species::Mallard {
        base.y = terrain_height(base.x, base.z);
    }
    let wave = (travel * PI).sin();
    let idle = time * 1.9 + (p.id % 97) as f32;
    let (lift, pitch) = match (p.species, moving) {
        (Species::Hare, true) => (wave * 0.21, (travel * TAU).sin() * 0.18),
        (Species::Grouse, true) => (
            (travel * TAU).sin().abs() * 0.039,
            (travel * TAU).cos() * 0.062,
        ),
        (Species::Grouse, false) => (0., 0.14 * idle.sin().max(0.).powi(5)),
        (Species::Mallard, _) => (0.012 + 0.01 * idle.sin(), 0.022 * idle.cos()),
        _ => (0.005 * idle.sin(), 0.023 * idle.cos()),
    };
    let body = Transform::from_translation(base + Vec3::Y * lift)
        .with_rotation(Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch));
    let wake = (p.species == Species::Mallard).then(|| {
        let pulse = 0.88 + 0.12 * idle.sin();
        Transform::from_translation(base + Vec3::Y * 0.018)
            .with_rotation(Quat::from_rotation_y(yaw))
            .with_scale(Vec3::new(pulse, 1., if moving { 1.14 } else { 0.70 }))
    });
    (body, wake)
}

/// Emit lush Green Microdistrict multi-height flowering hydrangea/lavender/cream-blush borders,
/// emerald ornamental sedge tufts, and golden fallen leaf scatter on the 4 corner grass aprons
/// surrounding a `CivicPlaza` courtyard while keeping all 4 wide cardinal entrance corridors
/// (`[5.0..11.0]` around mid-axis) 100% open.
#[allow(clippy::too_many_arguments)]
fn emit_courtyard_verge_flora(
    batch: &mut Batch,
    site_min: Point,
    site_w: i32,
    site_d: i32,
    coord: ChunkCoord,
    lod: Lod,
    season: sandbox_world::Season,
    mut terrain_y: impl FnMut(f32, f32) -> f32,
    mut blocked: impl FnMut(f64, f64) -> bool,
) {
    use super::civic::{
        BloomPalette, emit_fallen_leaf_scatter, emit_hydrangea_cluster, emit_ornamental_grass_tuft,
    };

    let origin = coord.origin();
    let ox = f64::from(site_min.x) - 0.5;
    let oz = f64::from(site_min.y) - 0.5;
    let w = site_w as f64;
    let d = site_d as f64;
    // Calibrated emerald green for `Surface::CutTurf`'s dark-green texture albedo.
    let sedge_tint = color([0.50, 0.76, 0.44], 1.0);

    // 28 staggered multi-height corner-apron perennial border positions (tight lush bands on all 4
    // sides, keeping the entire `[5.0..=11.0]` cardinal entrance corridors 100% clear!).
    let verge_spots: [(f64, f64, f32, f32, BloomPalette); 28] = [
        // North-west & North-east lawn verges (front + taller rear ribbon framing courtyard backdrop)
        (0.9, -1.55, 0.52, 0.58, BloomPalette::HydrangeaBlue),
        (2.1, -1.45, 0.54, 0.68, BloomPalette::HydrangeaViolet),
        (3.3, -1.55, 0.50, 0.60, BloomPalette::BlushBlossom),
        (1.6, -2.30, 0.56, 0.76, BloomPalette::HydrangeaBlue),
        (w - 3.3, -1.55, 0.50, 0.62, BloomPalette::HydrangeaBlue),
        (w - 2.1, -1.45, 0.54, 0.72, BloomPalette::BlushBlossom),
        (w - 0.9, -1.55, 0.52, 0.60, BloomPalette::HydrangeaViolet),
        (w - 1.6, -2.30, 0.56, 0.76, BloomPalette::Lavender),
        // East lawn verge (directly visible behind the bronze clock stele)
        (w + 1.55, 0.9, 0.52, 0.60, BloomPalette::HydrangeaViolet),
        (w + 1.45, 2.2, 0.54, 0.70, BloomPalette::HydrangeaBlue),
        (w + 1.55, 3.4, 0.50, 0.58, BloomPalette::BlushBlossom),
        (w + 2.25, 1.8, 0.56, 0.76, BloomPalette::HydrangeaBlue),
        (w + 1.55, d - 3.4, 0.50, 0.60, BloomPalette::Lavender),
        (w + 1.45, d - 2.2, 0.54, 0.72, BloomPalette::HydrangeaBlue),
        (w + 1.55, d - 0.9, 0.52, 0.62, BloomPalette::HydrangeaViolet),
        // West lawn verge
        (-1.55, 0.9, 0.52, 0.60, BloomPalette::HydrangeaBlue),
        (-1.45, 2.2, 0.54, 0.70, BloomPalette::Lavender),
        (-1.55, 3.4, 0.50, 0.58, BloomPalette::BlushBlossom),
        (-1.55, d - 3.4, 0.50, 0.62, BloomPalette::HydrangeaViolet),
        (-1.45, d - 2.2, 0.54, 0.72, BloomPalette::HydrangeaBlue),
        (-1.55, d - 0.9, 0.52, 0.60, BloomPalette::BlushBlossom),
        // South-west & South-east lawn verges
        (0.9, d + 1.55, 0.52, 0.60, BloomPalette::HydrangeaViolet),
        (2.1, d + 1.45, 0.54, 0.70, BloomPalette::HydrangeaBlue),
        (3.3, d + 1.55, 0.50, 0.58, BloomPalette::BlushBlossom),
        (w - 3.3, d + 1.55, 0.50, 0.60, BloomPalette::Lavender),
        (w - 2.1, d + 1.45, 0.54, 0.72, BloomPalette::HydrangeaBlue),
        (w - 0.9, d + 1.55, 0.52, 0.62, BloomPalette::HydrangeaViolet),
        (w - 1.6, d + 2.25, 0.56, 0.76, BloomPalette::BlushBlossom),
    ];

    for (idx, &(lx, lz, radius, height, pal)) in verge_spots.iter().enumerate() {
        let wx = ox + lx;
        let wz = oz + lz;
        let pt = Point::new(wx.round() as i32, wz.round() as i32);
        if pt.chunk() != coord || blocked(wx, wz) {
            continue;
        }
        let fx = (wx - f64::from(origin.x)) as f32;
        let fz = (wz - f64::from(origin.y)) as f32;
        let fy = terrain_y(fx, fz);
        let key = 0xC1F1_F000_u64
            ^ (site_min.x as u64).wrapping_mul(0x9e37_79b9)
            ^ (idx as u64).wrapping_mul(131);
        emit_hydrangea_cluster(batch, Vec3::new(fx, fy, fz), radius, height, pal, lod, key);
        // Companion ornamental sedge grass tuft softening the lawn-to-plaza edge transition
        // (offset strictly away from the `[5.0..=11.0]` cardinal entrance corridors).
        let gx = fx
            + if lx < 0.0 {
                0.36
            } else if lx > w {
                -0.36
            } else if lx < w * 0.5 {
                -0.28
            } else {
                0.28
            };
        let gz = fz
            + if lz < 0.0 {
                0.36
            } else if lz > d {
                -0.36
            } else if lz < d * 0.5 {
                -0.28
            } else {
                0.28
            };
        emit_ornamental_grass_tuft(
            batch,
            Vec3::new(gx, fy, gz),
            0.34,
            0.40,
            sedge_tint,
            lod,
            key ^ 0x5E6E,
        );
        if season != sandbox_world::Season::Spring && idx % 3 == 0 {
            // Keep leaf scatter radius compact (`0.95 m`) so no leaf drifts into `[5.0..=11.0]`.
            emit_fallen_leaf_scatter(
                batch,
                Vec3::new(fx, fy + 0.014, fz),
                0.95,
                0.95,
                if lod == Lod::Near { 10 } else { 4 },
                false,
                super::Surface::ClinicalPlaster,
                key ^ 0x1EAF,
            );
        }
    }
}

/// Emit recessed 8-sided warm-amber emissive diffuser cylinder sleeves (`ViewAssets::lamp_bulb`)
/// aligned 1:1 with [`super::third_places::civic_plaza_bollard_anchors`] and globe lamps.
fn emit_courtyard_bollard_lamp_sleeves(
    bulbs: &mut Batch,
    site_min: Point,
    site_w: i32,
    site_d: i32,
    coord: ChunkCoord,
    mut terrain_y: impl FnMut(f32, f32) -> f32,
) {
    let origin = coord.origin();
    let ox = f64::from(site_min.x) - 0.5;
    let oz = f64::from(site_min.y) - 0.5;
    let amber = color([1.0, 0.84, 0.42], 1.0);
    let warm_globe = color([1.0, 0.90, 0.60], 1.0);

    let mut push_oct_sleeve = |cx: f32, cz: f32, y0: f32, y1: f32, r: f32, tint: [f32; 4]| {
        const SIDES: usize = 8;
        for k in 0..SIDES {
            let a0 = (k as f32) * TAU / SIDES as f32;
            let a1 = ((k + 1) % SIDES) as f32 * TAU / SIDES as f32;
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            let b0 = Vec3::new(cx + c0 * r, y0, cz + s0 * r);
            let b1 = Vec3::new(cx + c1 * r, y0, cz + s1 * r);
            let t0 = Vec3::new(cx + c0 * r, y1, cz + s0 * r);
            let t1 = Vec3::new(cx + c1 * r, y1, cz + s1 * r);
            bulbs.face([b0, t0, t1, b1], tint);
        }
    };

    for &(bx, bz, by0, bh) in
        &super::third_places::civic_plaza_bollard_anchors(site_w as f32, site_d as f32)
    {
        let wx = ox + f64::from(bx);
        let wz = oz + f64::from(bz);
        let pt = Point::new(wx.floor() as i32, wz.floor() as i32);
        if pt.chunk() != coord {
            continue;
        }
        let fx = (wx - f64::from(origin.x)) as f32;
        let fz = (wz - f64::from(origin.y)) as f32;
        let ground_y = terrain_y(fx, fz) + super::FLOOR;
        let shaft_h = (bh - 0.235).max(0.32);
        let diff_y0 = ground_y + by0 + 0.044 + shaft_h + 0.017;
        let diff_y1 = ground_y + by0 + 0.044 + shaft_h + 0.131;
        // Radius `0.055 m` sits cleanly proud of the `0.052 m` base core and strictly recessed
        // inside the `0.060 m` blackened-steel louver fins.
        push_oct_sleeve(fx, fz, diff_y0, diff_y1, 0.055, amber);
    }

    for &(lx, lz, gy0, gy1) in
        &super::third_places::civic_plaza_globe_lamp_anchors(site_w as f32, site_d as f32)
    {
        let wx = ox + f64::from(lx);
        let wz = oz + f64::from(lz);
        let pt = Point::new(wx.floor() as i32, wz.floor() as i32);
        if pt.chunk() != coord {
            continue;
        }
        let fx = (wx - f64::from(origin.x)) as f32;
        let fz = (wz - f64::from(origin.y)) as f32;
        let ground_y = terrain_y(fx, fz) + super::FLOOR;
        bulbs.box_at(
            Vec3::new(fx, ground_y + 0.5 * (gy0 + gy1), fz),
            Vec3::new(0.392, (gy1 - gy0) - 0.01, 0.392),
            warm_globe,
        );
    }
}

/// Pure off-thread planner for `v11b` non-grid avenue street elms (aligned 1:1 with
/// `worldgen::regional::nav_topology::StreetFixtureKind2D::TreePit`), pocket-park groves,
/// terrain-graded courtyard flowering clumps, massed Green Microdistrict hydrangea borders,
/// and `PerimeterL`/`PerimeterU` compact silver birches.
fn plan_non_grid_urban_canopy(
    region: &worldgen::regional::RegionalWorld,
    coord: ChunkCoord,
    relief: Option<&worldgen::regional::TerrainSurface>,
    lod: Lod,
    season: sandbox_world::Season,
) -> NonGridCanopyPlan {
    use super::civic::{
        BloomPalette, emit_fallen_leaf_scatter, emit_hydrangea_cluster, emit_ornamental_grass_tuft,
    };
    use worldgen::regional::{
        NonGridTypology, ParcelUse, ParkPlant, ParkPlantKind, ThirdPlaceKind,
        nav_topology::{StreetFixtureKind2D, non_grid_street_fixtures_in_chunk},
    };

    let mut nearby_buildings = Vec::new();
    for dy in -1..=1 {
        for dx in -1..=1 {
            nearby_buildings.extend(
                region.non_grid_buildings_in_chunk(ChunkCoord::new(coord.x + dx, coord.y + dy)),
            );
        }
    }
    let origin = coord.origin();
    let cmin_x = origin.x - 40;
    let cmax_x = origin.x + worldgen::CHUNK_SIZE + 40;
    let cmin_z = origin.y - 40;
    let cmax_z = origin.y + worldgen::CHUNK_SIZE + 40;
    let f = region.features();
    let mut nearby_sites: Vec<(f64, f64, f64, f64)> = Vec::new();
    let push_site = |out: &mut Vec<(f64, f64, f64, f64)>, min: Point, max: Point| {
        if max.x >= cmin_x && min.x <= cmax_x && max.y >= cmin_z && min.y <= cmax_z {
            out.push((
                f64::from(min.x),
                f64::from(min.y),
                f64::from(max.x),
                f64::from(max.y),
            ));
        }
    };
    if f.urban_planning_v1 {
        for s in region.third_places() {
            push_site(&mut nearby_sites, s.min, s.max);
        }
    }
    if f.modular_variants_v1 {
        for s in region.modular_variants() {
            push_site(&mut nearby_sites, s.min, s.max);
        }
    }
    if f.nts_micro {
        for u in region.nts_micro_units() {
            push_site(&mut nearby_sites, u.min, u.max);
        }
    }
    let hits_site = |wx: f64, wz: f64, pad: f64| {
        nearby_sites.iter().any(|&(x0, z0, x1, z1)| {
            wx >= x0 - pad && wx <= x1 + pad && wz >= z0 - pad && wz <= z1 + pad
        })
    };
    let hits_bldg = |wx: f64, wz: f64, pad: f64| {
        hits_site(wx, wz, pad)
            || nearby_buildings
                .iter()
                .any(|b| b.contains_padded(wx, wz, pad))
    };
    let mut road_segs: Vec<([f64; 2], [f64; 2], f64)> = Vec::new();
    for edge in region.non_grid_road_edges_iter_in_chunk(coord) {
        let ehw = f64::from(edge.tier.half_width_m());
        for seg in edge.points.windows(2) {
            road_segs.push((seg[0], seg[1], ehw));
        }
    }
    let seg_dist_lt = |a: [f64; 2], b: [f64; 2], wx: f64, wz: f64, lim: f64| {
        let vx = b[0] - a[0];
        let vz = b[1] - a[1];
        let l2 = vx * vx + vz * vz;
        let t = if l2 > 1e-6 {
            (((wx - a[0]) * vx + (wz - a[1]) * vz) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let px = a[0] + vx * t;
        let pz = a[1] + vz * t;
        (wx - px) * (wx - px) + (wz - pz) * (wz - pz) < lim * lim
    };
    let hits_any_road = |wx: f64, wz: f64, pad: f64| {
        road_segs
            .iter()
            .any(|&(a, b, ehw)| seg_dist_lt(a, b, wx, wz, ehw + pad))
    };
    let mut planted_pts: Vec<Point> = Vec::new();
    let mut plan = NonGridCanopyPlan::default();
    let mut flora_batch = Batch::default();
    let mut bollard_bulbs = Batch::default();
    let sedge_tint = color([0.50, 0.76, 0.44], 1.0);
    let sample_fy = |fx_local: f32, fz_local: f32| {
        relief.map_or(0.0, |surface| {
            super::terrain_surface_y(surface, fx_local, fz_local)
        })
    };
    let mut try_plant = |wx: f64, wz: f64, hash: usize, is_elm: bool, compact: bool| {
        let pt = Point::new(wx.round() as i32, wz.round() as i32);
        if pt.chunk() != coord {
            return;
        }
        for dz in -2..=2 {
            for dx in -2..=2 {
                if region
                    .building_id_at(Point::new(pt.x + dx, pt.y + dz))
                    .is_some()
                {
                    return;
                }
            }
        }
        let min_sep = if compact || is_elm { 3 } else { 5 };
        if planted_pts
            .iter()
            .any(|p| (p.x - pt.x).abs() < min_sep && (p.y - pt.y).abs() < min_sep)
        {
            return;
        }
        planted_pts.push(pt);
        let (kind, radius_dm, height_dm) = if is_elm {
            (
                ParkPlantKind::Elm,
                22 + (hash % 9) as u8,
                64 + ((hash >> 3) % 21) as u8,
            )
        } else if compact {
            (
                ParkPlantKind::Birch,
                22 + (hash % 9) as u8,
                56 + ((hash >> 3) % 18) as u8,
            )
        } else {
            let k = match hash % 3 {
                0 => ParkPlantKind::Elm,
                1 => ParkPlantKind::Oak,
                _ => ParkPlantKind::Birch,
            };
            (k, 34 + (hash % 15) as u8, 78 + ((hash >> 3) % 34) as u8)
        };
        plan.trees.push((
            ParkPlant {
                at: pt,
                kind,
                variant: (hash % 8) as u8,
                yaw: ((hash.wrapping_mul(53)) & 0xff) as u8,
                radius_dm,
                height_dm,
            },
            compact,
        ));
    };

    // 1. Rhythmic curbside avenue street elms driven 1:1 by shared `nav_topology` `TreePit`s
    //    so trunks land dead-center inside `chunk.rs` tree-pits across every tier (incl. 9m Collectors).
    for fix in non_grid_street_fixtures_in_chunk(region, coord) {
        if fix.kind != StreetFixtureKind2D::TreePit {
            continue;
        }
        let wx = fix.center[0];
        let wz = fix.center[1];
        if !hits_site(wx, wz, 2.4) {
            let hash = (fix.id as usize).wrapping_mul(31) ^ usize::from(fix.variant);
            try_plant(wx, wz, hash, true, false);
        }
    }

    // 2. Lush broad-leaf elm/oak/birch park groves placed cleanly inside the 4 vegetated quadrants
    // framing each open interior courtyard park's gravel cross-paths (Velora Ep. 9 P1/P2).
    for parcel in region.non_grid_parcels_in_chunk(coord) {
        let hw = parcel.obb.half_extents[0];
        let hd = parcel.obb.half_extents[1];
        if hw < 4.4 || hd < 4.4 {
            continue;
        }
        let ca = parcel.obb.angle_rad.cos();
        let sa = parcel.obb.angle_rad.sin();
        let is_park = parcel.use_kind == ParcelUse::PocketPark;
        let quads: &[(f64, f64)] = if is_park {
            &[
                (-0.56, -0.54),
                (0.56, -0.52),
                (-0.54, 0.56),
                (0.54, 0.54),
                (-0.34, -0.68),
                (0.68, 0.30),
                (-0.68, 0.28),
                (0.32, 0.68),
            ]
        } else {
            &[
                (-0.55, -0.52),
                (0.54, -0.54),
                (-0.52, 0.55),
                (0.56, 0.52),
                (0.0, -0.66),
                (0.0, 0.66),
            ]
        };
        for (qi, &(fx, fz)) in quads.iter().enumerate() {
            let h = parcel.id.wrapping_mul(29) ^ qi.wrapping_mul(17);
            if !is_park && qi >= 4 && !h.is_multiple_of(2) {
                continue;
            }
            let jx = ((h % 11) as f64 / 10.0 - 0.5) * 1.6;
            let jz = (((h >> 4) % 11) as f64 / 10.0 - 0.5) * 1.6;
            let lx = hw * fx + jx;
            let lz = hd * fz + jz;
            // Stay clear of the 1.85 m cruciform gravel cross-paths on open courtyard parks.
            if lx.abs() < 2.2 || lz.abs() < 2.2 {
                continue;
            }
            let wx = parcel.obb.center[0] + lx * ca - lz * sa;
            let wz = parcel.obb.center[1] + lx * sa + lz * ca;
            if !hits_bldg(wx, wz, 2.85) && !hits_any_road(wx, wz, 2.85) {
                try_plant(wx, wz, h, false, false);
            }
        }
        // `v12b`: replace blocky courtyard cuboid shrubs with sculpted GLB flowering botanical clumps.
        for (fi, &(fx, fz)) in [
            (-0.30_f64, -0.28_f64),
            (0.30, 0.28),
            (-0.56, 0.50),
            (0.56, -0.50),
        ]
        .iter()
        .enumerate()
        {
            if !(parcel.id + fi).is_multiple_of(2) {
                continue;
            }
            let h = parcel.id.wrapping_mul(43) ^ fi.wrapping_mul(23);
            let jx = ((h & 0x3f) as f64 / 63.0 - 0.5) * 0.90;
            let jz = (((h >> 6) & 0x3f) as f64 / 63.0 - 0.5) * 0.90;
            let lx = hw * fx + jx;
            let lz = hd * fz + jz;
            if lx.abs() < 1.85 || lz.abs() < 1.85 {
                continue;
            }
            let wx = parcel.obb.center[0] + lx * ca - lz * sa;
            let wz = parcel.obb.center[1] + lx * sa + lz * ca;
            let pt = Point::new(wx.round() as i32, wz.round() as i32);
            if pt.chunk() != coord || hits_bldg(wx, wz, 2.15) || hits_any_road(wx, wz, 2.35) {
                continue;
            }
            let scale = 0.72 + ((h % 16) as f32) * 0.036;
            let sx = scale * (0.88 + (((h >> 12) & 0xf) as f32 / 15.0) * 0.26);
            let sy = scale * (0.82 + (((h >> 16) & 0xf) as f32 / 15.0) * 0.36);
            let sz = scale * (0.88 + (((h >> 20) & 0xf) as f32 / 15.0) * 0.26);
            let yaw = ((h >> 4) & 0xff) as f32 * (std::f32::consts::TAU / 256.0);
            let fx_local = (wx - f64::from(origin.x)) as f32;
            let fz_local = (wz - f64::from(origin.y)) as f32;
            let fy = relief.map_or(0.0, |surface| {
                super::terrain_surface_y(surface, fx_local, fz_local)
            }) + 0.032;
            plan.flower_poses.push(
                Transform::from_translation(Vec3::new(fx_local, fy, fz_local))
                    .with_rotation(Quat::from_rotation_y(yaw))
                    .with_scale(Vec3::new(sx, sy, sz)),
            );
            // Pair courtyard flowering clumps with layered blue-violet, blush & lavender borders!
            let pal = match (parcel.id + fi) % 5 {
                0 | 2 => BloomPalette::HydrangeaBlue,
                1 => BloomPalette::HydrangeaViolet,
                3 => BloomPalette::BlushBlossom,
                _ => BloomPalette::Lavender,
            };
            emit_hydrangea_cluster(
                &mut flora_batch,
                Vec3::new(fx_local, fy - 0.02, fz_local),
                0.50,
                0.62,
                pal,
                lod,
                (h as u64) ^ 0x4859_0000,
            );
            if season != sandbox_world::Season::Spring && lod == Lod::Near {
                emit_fallen_leaf_scatter(
                    &mut flora_batch,
                    Vec3::new(fx_local, fy + 0.008, fz_local),
                    1.15,
                    1.15,
                    10,
                    false,
                    super::Surface::ClinicalPlaster,
                    (h as u64) ^ 0x1EAF_4400,
                );
            }
        }
    }

    // 3. Graceful compact silver birch + sheltered hydrangea garden beds inside `PerimeterL`/`PerimeterU` courts.
    for b in region.non_grid_buildings_in_chunk(coord) {
        let (lx, lz) = match b.typology {
            NonGridTypology::PerimeterU if b.front_side == 3 && b.obb.half_extents[0] >= 5.8 => {
                (0.0, b.obb.half_extents[1] * 0.48)
            }
            NonGridTypology::PerimeterL if b.front_side == 3 && b.obb.half_extents[0] >= 4.8 => {
                let s = if (b.style_hash >> 17).is_multiple_of(2) {
                    1.0
                } else {
                    -1.0
                };
                (
                    s * b.obb.half_extents[0] * 0.46,
                    b.obb.half_extents[1] * 0.54,
                )
            }
            _ => continue,
        };
        let ca = b.obb.angle_rad.cos();
        let sa = b.obb.angle_rad.sin();
        let wx = b.obb.center[0] + lx * ca - lz * sa;
        let wz = b.obb.center[1] + lx * sa + lz * ca;
        if !hits_any_road(wx, wz, 2.0) && !hits_site(wx, wz, 2.2) {
            try_plant(wx, wz, (b.style_hash & 0xffff) as usize, false, true);
            let pt = Point::new(wx.round() as i32, wz.round() as i32);
            if pt.chunk() == coord {
                let fx = (wx - f64::from(origin.x)) as f32;
                let fz = (wz - f64::from(origin.y)) as f32;
                let fy = sample_fy(fx, fz);
                for (ci, &(ox, oz, h_m, pal)) in [
                    (-0.98_f32, 0.55_f32, 0.56_f32, BloomPalette::HydrangeaBlue),
                    (0.98, 0.55, 0.62, BloomPalette::HydrangeaViolet),
                    (0.0, 0.92, 0.48, BloomPalette::BlushBlossom),
                ]
                .iter()
                .enumerate()
                {
                    emit_hydrangea_cluster(
                        &mut flora_batch,
                        Vec3::new(fx + ox, fy, fz + oz),
                        0.46,
                        h_m,
                        pal,
                        lod,
                        b.style_hash ^ (ci as u64 * 97),
                    );
                }
                emit_ornamental_grass_tuft(
                    &mut flora_batch,
                    Vec3::new(fx, fy, fz + 0.72),
                    0.36,
                    0.38,
                    sedge_tint,
                    lod,
                    b.style_hash ^ 0x7711,
                );
                if season != sandbox_world::Season::Spring {
                    emit_fallen_leaf_scatter(
                        &mut flora_batch,
                        Vec3::new(fx, fy + 0.012, fz),
                        1.65,
                        1.65,
                        if lod == Lod::Near { 14 } else { 5 },
                        false,
                        super::Surface::ClinicalPlaster,
                        b.style_hash ^ 0x1EAF_7700,
                    );
                }
            }
        }
    }

    // 4. Outer grass-verge flowering hydrangea & ornamental grass borders framing nearby `CivicPlaza`s.
    if f.urban_planning_v1 {
        for s in region.third_places() {
            if s.kind != ThirdPlaceKind::CivicPlaza {
                continue;
            }
            if s.max.x < origin.x - 4
                || s.min.x > origin.x + worldgen::CHUNK_SIZE + 4
                || s.max.y < origin.y - 4
                || s.min.y > origin.y + worldgen::CHUNK_SIZE + 4
            {
                continue;
            }
            let (sw, sd) = s.kind.footprint_m();
            emit_courtyard_verge_flora(
                &mut flora_batch,
                s.min,
                sw,
                sd,
                coord,
                lod,
                season,
                sample_fy,
                |wx, wz| {
                    nearby_buildings
                        .iter()
                        .any(|b| b.contains_padded(wx, wz, 1.35))
                        || hits_any_road(wx, wz, 1.65)
                },
            );
            if lod != Lod::Far {
                emit_courtyard_bollard_lamp_sleeves(
                    &mut bollard_bulbs,
                    s.min,
                    sw,
                    sd,
                    coord,
                    sample_fy,
                );
            }
        }
    }

    if flora_batch.has_any_content() {
        flora_batch.prebuild(true, origin);
        plan.courtyard_flora = Some(flora_batch);
    }
    if bollard_bulbs.has_geometry() {
        bollard_bulbs.prebuild(false, origin);
        plan.bollard_lamp_bulbs = Some(bollard_bulbs);
    }
    plan
}

#[allow(clippy::too_many_arguments)]
fn spawn_non_grid_urban_canopy_plan(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    view_assets: &ViewAssets,
    plan: &mut NonGridCanopyPlan,
    coord: ChunkCoord,
    parent: Entity,
    lod: Lod,
    tree_assets: &canopy::TreeAssets,
    catalog: &canopy::Catalog,
    civic_flowers: &Handle<WorldAsset>,
) {
    for (plant, compact) in &plan.trees {
        if *compact {
            tree_assets.plant_compact_birch(commands, plant, coord, parent, lod);
        } else if plant.kind == ParkPlantKind::Elm {
            tree_assets.plant_street_elm(commands, plant, coord, parent, lod);
        } else {
            catalog.plant_managed(commands, plant, coord, parent, lod);
        }
    }
    for &pose in &plan.flower_poses {
        commands.spawn((
            WorldAssetRoot(civic_flowers.clone()),
            pose,
            Visibility::Inherited,
            ChildOf(parent),
        ));
    }
    if let Some(flora) = plan.courtyard_flora.take() {
        flora.spawn(commands, meshes, view_assets, parent);
    }
    if let Some(bulbs) = plan.bollard_lamp_bulbs.take()
        && bulbs.has_geometry()
    {
        commands.spawn((
            Mesh3d(meshes.add(bulbs.into_mesh())),
            MeshMaterial3d(view_assets.lamp_bulb.clone()),
            Transform::IDENTITY,
            Visibility::Inherited,
            ChildOf(parent),
            NotShadowCaster,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::{PrimitiveTopology, VertexAttributeValues};

    #[test]
    fn grass_cover_polish_lifts_dawn_roots_bounds_yellow_drift_and_tints_winter() {
        let make_sample = || {
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                bevy::asset::RenderAssetUsages::default(),
            );
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_POSITION,
                vec![[0.0, 0.0, 0.0], [0.1, 0.0, 0.0], [0.05, 0.25, 0.0]],
            );
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_NORMAL,
                vec![[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]],
            );
            // Crushed dark root (dawn ink-blot) + neon yellow-green tip (`b` crushed).
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_COLOR,
                vec![
                    [0.025, 0.050, 0.014, 1.0],
                    [0.030, 0.055, 0.015, 1.0],
                    [0.340, 0.420, 0.070, 1.0],
                ],
            );
            mesh
        };

        let mut summer = make_sample();
        polish_grass_cover_mesh(&mut summer, sandbox_world::Season::Summer);
        let Some(VertexAttributeValues::Float32x4(sc)) = summer.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("expected Float32x4 vertex colors");
        };
        let root_luma = 0.2126 * sc[0][0] + 0.7152 * sc[0][1] + 0.0722 * sc[0][2];
        assert!(
            root_luma >= 0.12,
            "dawn root luma must be lifted >= 0.12, got {root_luma}"
        );
        assert!(
            sc[2][2] >= sc[2][1] * 0.55,
            "summer tip blue channel must stay balanced against yellow Lab b* drift"
        );
        let Some(VertexAttributeValues::Float32x3(sn)) = summer.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("expected Float32x3 normals");
        };
        assert!(
            sn[0][1] > 0.65,
            "grass normals must tilt skyward to prevent grazing silhouettes"
        );

        let mut winter = make_sample();
        polish_grass_cover_mesh(&mut winter, sandbox_world::Season::Winter);
        let Some(VertexAttributeValues::Float32x4(wc)) = winter.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("expected Float32x4 winter vertex colors");
        };
        let summer_chroma = (sc[2][1] - sc[2][2]).abs();
        let winter_chroma = (wc[2][1] - wc[2][2]).abs();
        assert!(
            winter_chroma < summer_chroma * 0.45,
            "winter grass must desaturate into frost-sage rather than bright summer green"
        );
    }

    #[test]
    fn outdoor_commit_budget_enforces_two_chunk_cap_and_1500us_frame_limit() {
        assert_eq!(MAX_OUTDOOR_COMMITS_PER_FRAME, 2);
        assert_eq!(OUTDOOR_COMMIT_BUDGET, Duration::from_micros(1_500));

        // Always allows the first chunk commit, allows the second within 1.5 ms, stops at cap or budget.
        assert!(outdoor_commit_budget_allows(0, Duration::from_micros(0)));
        assert!(outdoor_commit_budget_allows(
            0,
            Duration::from_micros(2_000)
        ));
        assert!(outdoor_commit_budget_allows(1, Duration::from_micros(900)));
        assert!(!outdoor_commit_budget_allows(
            1,
            Duration::from_micros(1_500)
        ));
        assert!(!outdoor_commit_budget_allows(2, Duration::from_micros(100)));

        // Verify off-thread `OutdoorScene::try_spawn_outdoor_prep_task` builds meadow + stems off-thread
        // and respects epoch staleness drops.
        let world = Arc::new(sandbox_world::Sandbox::new(42));
        let coord = world.player().chunk();
        let mut scene = OutdoorScene::default();
        let mut valid_views = BTreeMap::new();
        valid_views.insert(
            coord,
            crate::ChunkView {
                entity: Entity::PLACEHOLDER,
                lod: Lod::Near,
            },
        );
        let key = OutdoorPrepKey {
            coord,
            lod: Lod::Near,
            epoch: 3,
            season: world.season(),
        };
        let cfg = canopy::PreparedCanopyConfig {
            woodland_radii: [[2.4; 3]; 2],
        };
        assert!(scene.try_spawn_outdoor_prep_task(
            Arc::clone(&world),
            key,
            crate::scene_kit::FixtureTier::Detailed,
            cfg,
            true,
            None,
        ));
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && !scene.ready_prep.contains_key(&coord) {
            scene.poll_async_prep(3, world.season(), &valid_views);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(scene.ready_prep.contains_key(&coord));

        // Advancing epoch drops stale prebuilt outdoor chunks cleanly.
        scene.poll_async_prep(4, world.season(), &valid_views);
        assert!(!scene.ready_prep.contains_key(&coord));
    }

    #[test]
    fn winter_turf_palette_is_warm_dormant_sage_ochre_and_botanical_cards_carry_atlas_uvs() {
        let winter = seasonal_turf_palette(sandbox_world::Season::Winter);
        let soil_winter =
            super::super::substrate::seasonal_soil_turf_tint(sandbox_world::Season::Winter);
        // Warm dormant olive/sage-ochre (never neutral concrete grey where R ≈ G ≈ B).
        assert!(
            0.5 * (winter.cool_tip[0] + winter.cool_tip[1]) > winter.cool_tip[2] + 0.08,
            "winter turf tips must be warm dormant olive/sage-ochre, got {:?}",
            winter.cool_tip
        );
        assert!(
            soil_winter.w > 0.25 && soil_winter.x > soil_winter.z,
            "winter soil turf tint must stay synchronized with dormant sage-ochre vegetation"
        );

        let coord = ChunkCoord::new(0, 0);
        let cover = worldgen::ecology::HabitatCover {
            patches: vec![worldgen::ecology::CoverPatch {
                at: Point::new(4, 5),
                offset_mm: [100, -80],
                kind: worldgen::ecology::CoverKind::Bunchgrass,
                variant: 12,
                density: 2,
            }],
        };
        let card_mesh = habitat_cover::botanical_card_mesh(
            &cover,
            coord,
            Lod::Near,
            sandbox_world::Season::Winter,
            |_| false,
            |_, _| 1.5,
        )
        .expect("botanical card mesh must be emitted for non-empty habitat cover");
        assert_eq!(card_mesh.count_vertices(), 8);
        assert!(card_mesh.attribute(Mesh::ATTRIBUTE_UV_0).is_some());
        assert!(card_mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_some());
        assert!(card_mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_some());
    }

    #[test]
    fn plaza_shrub_and_clump_placements_break_uniform_grid_with_deterministic_jitter_and_scale() {
        let coord = ChunkCoord::new(0, 0);
        let mut offsets = Vec::new();
        let mut scales = Vec::new();
        for z in 0..4 {
            for x in 0..4 {
                let plant = ParkPlant {
                    at: Point::new(x, z),
                    kind: ParkPlantKind::Flowers,
                    radius_dm: 5,
                    height_dm: 4,
                    yaw: 0,
                    variant: 0,
                };
                let tf = organic_clump_transform(&plant, coord, false);
                let grid_c = ground(plant.at) - ground(coord.origin());
                let dx = tf.translation.x - grid_c.x;
                let dz = tf.translation.z - grid_c.z;
                offsets.push((dx, dz));
                scales.push(tf.scale);
                assert!(
                    dx.abs() <= 0.35 && dz.abs() <= 0.35,
                    "jitter must stay cleanly bounded inside bed ({dx}, {dz})"
                );
            }
        }
        let jittered = offsets
            .iter()
            .filter(|&&(dx, dz)| dx.hypot(dz) > 0.05)
            .count();
        assert!(
            jittered >= 12,
            "expected organic XZ jitter on plaza clumps, only {jittered}/16 moved"
        );
        let min_s = scales.iter().map(|s| s.y).fold(f32::INFINITY, f32::min);
        let max_s = scales.iter().map(|s| s.y).fold(f32::NEG_INFINITY, f32::max);
        assert!(
            max_s - min_s > 0.12,
            "expected organic silhouette scale diversity across grid clumps ({min_s:.3}..{max_s:.3})"
        );
        let non_uniform = scales
            .iter()
            .filter(|s| (s.x - s.z).abs() > 0.01 || (s.y - s.x).abs() > 0.01)
            .count();
        assert!(
            non_uniform >= 12,
            "expected varied X/Y/Z foliage silhouettes"
        );
    }

    #[test]
    fn courtyard_verge_flora_frames_plaza_corners_and_clears_cardinal_walkways() {
        let site_min = Point::new(4, 4);
        let coord = site_min.chunk();
        let mut batch = Batch::default();
        emit_courtyard_verge_flora(
            &mut batch,
            site_min,
            16,
            16,
            coord,
            Lod::Near,
            sandbox_world::Season::Autumn,
            |_, _| 0.0,
            |_, _| false,
        );
        assert!(
            batch.surface_quads.len() >= 400,
            "expected rich textured courtyard verge flora clusters, got {} quads",
            batch.surface_quads.len()
        );
        assert!(
            batch.surface_quads.iter().all(|&(_, s)| matches!(
                s,
                super::super::Surface::CutTurf | super::super::Surface::ClinicalPlaster
            )),
            "courtyard verge flora must use existing PBR CutTurf/ClinicalPlaster surface handles (0 untextured)"
        );
        assert!(
            batch
                .surface_quads
                .iter()
                .any(|&(_, s)| s == super::super::Surface::CutTurf)
                && batch
                    .surface_quads
                    .iter()
                    .any(|&(_, s)| s == super::super::Surface::ClinicalPlaster),
            "courtyard verge flora must pair emerald CutTurf foliage with luminous ClinicalPlaster flower domes"
        );
        // Verify all 4 wide cardinal entrance corridors (`[5.0..=11.0]` around the plaza mid-axis)
        // stay 100% clear of verge flora vertices.
        let ox = site_min.x as f32 - 0.5;
        let oz = site_min.y as f32 - 0.5;
        let origin = coord.origin();
        for p in &batch.positions {
            let wx = origin.x as f32 + p[0];
            let wz = origin.y as f32 + p[2];
            let lx = wx - ox;
            let lz = wz - oz;
            let in_ns_corridor = (5.0..=11.0).contains(&lx);
            let in_ew_corridor = (5.0..=11.0).contains(&lz);
            assert!(
                !(in_ns_corridor || in_ew_corridor),
                "courtyard verge flora vertex ({lx:.2}, {lz:.2}) intruded into cardinal entrance corridor"
            );
        }

        // Verify live emissive bollard & globe lamp sleeves emit cleanly without allocating materials.
        let mut bulbs = Batch::default();
        emit_courtyard_bollard_lamp_sleeves(&mut bulbs, site_min, 16, 16, coord, |_, _| 0.0);
        assert!(
            bulbs.has_geometry(),
            "CivicPlaza bollard lamp sleeves must emit recessed amber diffuser geometry"
        );
    }

    #[test]
    fn foliage_exclusion_grid_blocks_100_percent_of_road_building_basin_and_trunk_zones_while_preserving_lush_margins()
     {
        let origin = Point::new(240, -120);
        let mut grid = FoliageExclusionGrid::new(origin);

        // 1. Paved road & sidewalk spline with shoulder buffer crossing diagonally across the chunk.
        let road_a = Vec2::new(1.0, 5.0);
        let road_b = Vec2::new(22.0, 9.0);
        let road_r = 2.6_f32;
        grid.stamp_road_polyline_local(&[road_a, road_b], road_r);

        // 2. Rotated building footprint + doorway porch clearance.
        let bldg_c = Vec2::new(7.5, 16.5);
        let bldg_he = Vec2::new(3.0, 2.2);
        let bldg_ang = 0.35_f32;
        let bldg_margin = 0.55_f32;
        grid.stamp_building_obb_local(bldg_c, bldg_he, bldg_ang, bldg_margin);
        let porch_c = Vec2::new(11.1, 17.8);
        let porch_r = 0.95_f32;
        grid.stamp_doorway_porch_local(porch_c, porch_r);

        // 3. Submerged water basin disc.
        let basin_c = Vec2::new(18.5, 18.0);
        let basin_r = 2.4_f32;
        grid.stamp_water_disc_local(basin_c, basin_r);

        // 4. Overhead tall tree trunk core + canopy drip-line shade ring.
        let tree_c = Vec2::new(4.0, 1.5);
        let trunk_r = 0.60_f32;
        let canopy_r = 3.20_f32;
        grid.stamp_tree_canopy_local(tree_c, trunk_r, canopy_r, 0.92);

        // Dense 0.20 m probe sweep proving 100% exclusion inside EVERY road, building, porch,
        // water basin, and tree trunk zone!
        let (sa, ca) = bldg_ang.sin_cos();
        let mut road_hits = 0usize;
        let mut bldg_hits = 0usize;
        let mut porch_hits = 0usize;
        let mut water_hits = 0usize;
        let mut trunk_hits = 0usize;
        let mut drip_line_unblocked = 0usize;
        let mut valid_meadow_unblocked = 0usize;

        for iz in 0..120 {
            let lz = iz as f32 * 0.20;
            for ix in 0..120 {
                let lx = ix as f32 * 0.20;
                let p = Vec2::new(lx, lz);
                let flags = grid.flags_at_local(lx, lz);

                if point_to_segment_dist_sq_2d(p, road_a, road_b) <= road_r * road_r {
                    road_hits += 1;
                    assert!(
                        grid.is_excluded_local(lx, lz) && (flags & EXCLUSION_ROAD) != 0,
                        "road spline point ({lx:.2}, {lz:.2}) leaked past FoliageExclusionGrid"
                    );
                }
                let d_b = p - bldg_c;
                let ux = d_b.x * ca + d_b.y * sa;
                let uz = -d_b.x * sa + d_b.y * ca;
                if ux.abs() <= bldg_he.x + bldg_margin && uz.abs() <= bldg_he.y + bldg_margin {
                    bldg_hits += 1;
                    assert!(
                        grid.is_excluded_local(lx, lz) && (flags & EXCLUSION_BUILDING) != 0,
                        "building footprint point ({lx:.2}, {lz:.2}) leaked past FoliageExclusionGrid"
                    );
                }
                if p.distance(porch_c) <= porch_r {
                    porch_hits += 1;
                    assert!(
                        grid.is_excluded_local(lx, lz) && (flags & EXCLUSION_BUILDING) != 0,
                        "doorway porch point ({lx:.2}, {lz:.2}) leaked past FoliageExclusionGrid"
                    );
                }
                if p.distance(basin_c) <= basin_r {
                    water_hits += 1;
                    assert!(
                        grid.is_excluded_local(lx, lz) && (flags & EXCLUSION_WATER) != 0,
                        "water basin point ({lx:.2}, {lz:.2}) leaked past FoliageExclusionGrid"
                    );
                }
                let tree_d = p.distance(tree_c);
                if tree_d <= trunk_r {
                    trunk_hits += 1;
                    assert!(
                        grid.is_excluded_local(lx, lz) && (flags & EXCLUSION_TREE_TRUNK) != 0,
                        "tree trunk point ({lx:.2}, {lz:.2}) leaked past FoliageExclusionGrid"
                    );
                } else if (trunk_r + 0.55..=canopy_r - 0.65).contains(&tree_d)
                    && point_to_segment_dist_sq_2d(p, road_a, road_b) > (road_r + 1.0).powi(2)
                {
                    // Outer canopy drip-line ring must remain unblocked while projecting overhead shade!
                    assert!(
                        !grid.is_excluded_local(lx, lz),
                        "canopy drip-line understory ({lx:.2}, {lz:.2}) should stay open for shaded ferns"
                    );
                    assert!(
                        grid.canopy_shade_at_local(lx, lz) > 0.25,
                        "canopy drip-line ({lx:.2}, {lz:.2}) must carry overhead shade for MotherTreeUnderstory"
                    );
                    drip_line_unblocked += 1;
                }

                // Clear sunlit meadow margin well away from all exclusion zones stays lush & unblocked.
                if (13.5..=16.5).contains(&lx) && (1.0..=3.5).contains(&lz) {
                    assert!(
                        !grid.is_excluded_local(lx, lz),
                        "valid sunlit meadow margin ({lx:.2}, {lz:.2}) must remain unblocked"
                    );
                    assert_eq!(grid.canopy_shade_at_local(lx, lz), 0.0);
                    valid_meadow_unblocked += 1;
                }
            }
        }
        assert!(
            road_hits > 1000
                && bldg_hits > 500
                && porch_hits > 50
                && water_hits > 350
                && trunk_hits > 20,
            "test sweep must exercise all exclusion zones thoroughly"
        );
        assert!(
            drip_line_unblocked > 100 && valid_meadow_unblocked > 150,
            "valid canopy drip-line understory ({drip_line_unblocked}) and sunlit meadow margins ({valid_meadow_unblocked}) must remain lush"
        );

        // Bi-directional tree placement query: blocked on roads/buildings/water/trunks, allowed in clearings.
        assert!(!grid.can_place_canopy_stem_local(11.0, 7.0, 0.6));
        assert!(!grid.can_place_canopy_stem_local(7.5, 16.5, 0.6));
        assert!(!grid.can_place_canopy_stem_local(18.5, 18.0, 0.6));
        assert!(!grid.can_place_canopy_stem_local(4.0, 1.5, 0.6));
        assert!(grid.can_place_canopy_stem_local(15.0, 2.2, 0.6));

        // Live integration check: meadow_carpet_mesh obeys FoliageExclusionGrid with 0 roots
        // landing inside stamped exclusion zones while emitting lush blades in valid margins.
        let world = sandbox_world::Sandbox::new(42);
        let coord = world.player().chunk();
        let mut live_grid = FoliageExclusionGrid::build_for_chunk(&world, coord);
        // Stamp an explicit exclusion road + building slab across the middle of the live chunk.
        live_grid.stamp_road_capsule_local(Vec2::new(2.0, 12.0), Vec2::new(22.0, 12.0), 2.5);
        live_grid.stamp_building_aabb_local(Vec2::new(8.0, 2.0), Vec2::new(14.0, 7.0), 0.5);
        let (blades_opt, _) = meadow_carpet_mesh(&world, coord, Lod::Near, |_, _| 0.0, &live_grid);
        if let Some(blades) = blades_opt
            && let Some(VertexAttributeValues::Float32x3(pos)) =
                blades.attribute(Mesh::ATTRIBUTE_POSITION)
            && let Some(VertexAttributeValues::Float32x2(uv1)) =
                blades.attribute(Mesh::ATTRIBUTE_UV_1)
        {
            // Every 7-vertex blade starts with its two root vertices `[i]` and `[i + 1]` at
            // `uv1[..][0] == 0.0` centered on `base` (whereas cattail heads sit at `uv1 >= 0.75`).
            let mut checked_roots = 0usize;
            let mut i = 0usize;
            while i + 1 < pos.len() {
                if uv1[i][0] == 0.0 && uv1[i + 1][0] == 0.0 {
                    let root_x = 0.5 * (pos[i][0] + pos[i + 1][0]);
                    let root_z = 0.5 * (pos[i][2] + pos[i + 1][2]);
                    assert!(
                        !live_grid.is_excluded_local(root_x, root_z),
                        "meadow blade root ({root_x:.2}, {root_z:.2}) poked into FoliageExclusionGrid zone"
                    );
                    checked_roots += 1;
                    i += 7;
                } else {
                    i += 1;
                }
            }
            assert!(
                checked_roots > 100,
                "expected lush valid meadow blade roots outside exclusion zones, got {checked_roots}"
            );
        }
    }

    #[test]
    fn habitat_cluster_kind_deterministically_shifts_density_and_species_balance_across_habitats() {
        let riparian = HabitatSample {
            moisture: 0.86,
            slope: 0.08,
            canopy_shade: 0.14,
            altitude: 2.0,
        };
        let understory = HabitatSample {
            moisture: 0.54,
            slope: 0.10,
            canopy_shade: 0.82,
            altitude: 14.0,
        };
        let sunlit_meadow = HabitatSample {
            moisture: 0.42,
            slope: 0.06,
            canopy_shade: 0.04,
            altitude: 18.0,
        };
        let woodland_edge = HabitatSample {
            moisture: 0.50,
            slope: 0.24,
            canopy_shade: 0.34,
            altitude: 20.0,
        };
        let alpine_steep = HabitatSample {
            moisture: 0.35,
            slope: 0.72,
            canopy_shade: 0.05,
            altitude: 110.0,
        };

        let k_rip = HabitatClusterKind::classify(riparian, 0.52);
        let k_und = HabitatClusterKind::classify(understory, 0.52);
        let k_mea = HabitatClusterKind::classify(sunlit_meadow, 0.52);
        let k_edg = HabitatClusterKind::classify(woodland_edge, 0.52);
        assert_eq!(k_rip, HabitatClusterKind::RiparianSedgeCluster);
        assert_eq!(k_und, HabitatClusterKind::MotherTreeUnderstory);
        assert_eq!(k_mea, HabitatClusterKind::MeadowWildflowerDrift);
        assert_eq!(k_edg, HabitatClusterKind::WoodlandEdgeShrubs);

        // Strict determinism across repeated queries.
        assert_eq!(
            HabitatClusterKind::classify(understory, 0.52),
            HabitatClusterKind::MotherTreeUnderstory
        );
        let p_rip = k_rip.profile(riparian);
        let p_und = k_und.profile(understory);
        let p_mea = k_mea.profile(sunlit_meadow);
        let p_edg = k_edg.profile(woodland_edge);
        assert_eq!(p_mea, k_mea.profile(sunlit_meadow));

        // Species dominance matches finished habitat ecology:
        assert!(
            p_rip.sedge_weight > p_mea.sedge_weight * 4.0 && p_rip.sedge_weight > 0.90,
            "riparian banks must strongly favor sedges/reeds ({p_rip:?})"
        );
        assert!(
            p_und.fern_weight > p_mea.fern_weight * 5.0 && p_und.fern_weight > 0.85,
            "under-canopy MotherTreeUnderstory must strongly favor ferns ({p_und:?})"
        );
        assert!(
            p_mea.wildflower_weight > p_und.wildflower_weight * 5.0
                && p_mea.wildflower_weight > 0.85,
            "sunlit meadows must strongly favor wildflowers over deep shade ({p_mea:?} vs {p_und:?})"
        );
        assert!(
            p_edg.edge_shrub_weight > p_mea.edge_shrub_weight
                && p_edg.edge_shrub_weight > p_und.edge_shrub_weight,
            "woodland edge must peak in woodland-edge herbaceous shrubs ({p_edg:?})"
        );

        // Density, shade coolness, and slope/altitude modulation behave ecologically:
        assert!(
            p_rip.grass_density_mul > p_und.grass_density_mul
                && p_mea.grass_density_mul > p_und.grass_density_mul,
            "dense canopy shade must moderate grass density relative to sunlit meadows and wet banks"
        );
        assert!(
            p_und.shade_coolness > p_edg.shade_coolness
                && p_edg.shade_coolness > p_mea.shade_coolness,
            "shade coolness must rise monotonically from sunlit meadow -> woodland edge -> under-canopy"
        );
        let p_alpine = HabitatClusterKind::classify(alpine_steep, 0.45).profile(alpine_steep);
        assert!(
            p_alpine.grass_density_mul < p_mea.grass_density_mul
                && p_alpine.height_scale < p_mea.height_scale,
            "steep high-altitude slopes must damp height and turf density ({p_alpine:?})"
        );
    }
}
