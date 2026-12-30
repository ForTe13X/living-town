//! Distant canopy is indexed into the same terrain meshes as the hills.
//! The active forest ledger follows those meshes until they leave the world.
//! Estimated stems for a dense stand describe coverage, not live instances.
#![warn(clippy::unwrap_used)]

use bevy::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use sandbox_world::Season;
use worldgen::region::LandUse;
use worldgen::regional::RegionalWorld;
use worldgen::{ChunkCoord, Point, Terrain};

use super::grove;
use super::{Batch, Tint, color, visual_sample};
mod crown;
mod silhouette;
pub(super) use crown::CoverMap;
pub(super) const SHARED_SILHOUETTE_BYTES: usize = silhouette::BYTES;

pub(super) fn crown_atlas() -> Image {
    use bevy::{
        asset::RenderAssetUsages,
        image::{ImageSampler, ImageSamplerDescriptor},
        render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    };
    let mut image = Image::new_uninit(
        Extent3d {
            width: silhouette::SIZE,
            height: silhouette::SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = silhouette::LEVELS;
    image.data = Some(silhouette::bake());
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        lod_max_clamp: (silhouette::LEVELS - 1) as f32,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

/// Base mip level grid dimension (`16×16 = 256` voxels per tile).
pub const FOREST_TILE_GRID_L0: usize = 16;
/// Mid mip level grid dimension (`8×8 = 64` merged aggregate nodes per tile).
pub const FOREST_TILE_GRID_L1: usize = 8;
/// Coarse mip level grid dimension (`4×4 = 16` macro aggregate nodes per tile).
pub const FOREST_TILE_GRID_L2: usize = 4;
/// Number of levels in the hierarchical voxel canopy mip chain (`L0`, `L1`, `L2`).
pub const FOREST_MIP_LEVELS: usize = 3;

/// Default screen-space diameter threshold (pixels) at/below which individual tree instances
/// are evicted from GPU memory into hierarchical voxel-aggregate proxy tiles.
pub const DEFAULT_INSTANCE_EVICT_PX_THRESHOLD: f32 = 12.0;
/// Outer radius (metres) of Ring-1 full instanced trees (`5×5` `24 m` chunks ≈ `60 m` radius).
pub const RING1_INSTANCE_MAX_DISTANCE_M: f32 = 60.0;

/// Default maximum resident forest proxy tiles in [`ForestAggregateArena`].
pub const DEFAULT_MAX_RESIDENT_FOREST_TILES: usize = 256;
/// Default VRAM budget ceiling (bytes) for resident forest proxy tiles (`64 MiB`).
pub const DEFAULT_FOREST_VRAM_BUDGET_BYTES: usize = 64 * 1024 * 1024;

/// Packed terrain uses f32 positions, octahedral normals, half UVs and unorm colours.
pub const FOREST_VERTEX_STRIDE_BYTES: usize = 12 + 4 + 4 + 4;
/// Reserve the wider index format until the mixed tile has been built.
pub const FOREST_INDEX_STRIDE_BYTES: usize = 4;
/// Conservative per-tile allowance in addition to the emitted vertex and
/// index bytes. The temporary CPU hierarchy is dropped after meshing.
pub const FOREST_HIERARCHY_TILE_BYTES: usize = (FOREST_TILE_GRID_L0 * FOREST_TILE_GRID_L0
    + FOREST_TILE_GRID_L1 * FOREST_TILE_GRID_L1
    + FOREST_TILE_GRID_L2 * FOREST_TILE_GRID_L2)
    * 16;

pub(super) const fn max_terrain_forest_triangles(dimension: usize) -> usize {
    dimension * dimension * crown::MAX_INDICES / 3
}

/// Worst case per terrain tile, including a conservative hierarchy allowance.
pub(super) const fn max_terrain_forest_bytes(dimension: usize) -> usize {
    let n = dimension * dimension;
    estimate_forest_tile_vram_bytes(
        (n * crown::MAX_VERTICES) as u32,
        (n * crown::MAX_INDICES) as u32,
        n as u32,
    )
}

/// Minimum vertical skirt penetration below ground on slopes, in metres.
pub const CANOPY_SKIRT_DEPTH_M: f32 = 0.65;

/// Adaptive hardware quality tier for distant forest voxel-aggregate proxy tiles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ForestProxyQualityTier {
    /// Rooted branch profiles with a pitched overhead canopy.
    #[default]
    VoxelCluster3D,
    /// Lightweight lower-end 2.5D draped canopy relief blanket (`4×` fewer triangles).
    CanopyRelief2D,
}

/// Projects a single tree crown of world diameter `crown_diameter_m` at camera distance
/// `distance_m` into vertical screen-space pixels for perspective vertical FOV `fov_y_rad`
/// and viewport height `viewport_h_px`.
#[inline]
pub fn projected_tree_footprint_px(
    distance_m: f32,
    crown_diameter_m: f32,
    fov_y_rad: f32,
    viewport_h_px: f32,
) -> f32 {
    if !distance_m.is_finite()
        || !crown_diameter_m.is_finite()
        || !fov_y_rad.is_finite()
        || !viewport_h_px.is_finite()
        || crown_diameter_m <= 0.0
        || viewport_h_px <= 0.0
    {
        return 0.0;
    }
    let d = distance_m.max(0.25);
    let half_fov = fov_y_rad.clamp(0.05, std::f32::consts::PI - 0.05) * 0.5;
    let frustum_h = 2.0 * d * half_fov.tan();
    if frustum_h <= 1e-6 || !frustum_h.is_finite() {
        return viewport_h_px;
    }
    (crown_diameter_m / frustum_h) * viewport_h_px
}

/// Returns `true` once individual tree instances should be evicted out of GPU memory and
/// replaced by hierarchical voxel-aggregate forest proxy tiles — triggered when projected
/// tree screen diameter falls at/below `px_threshold` (e.g. `12.0 px`) or outside Ring-1
/// (`distance_m >= 60.0 m`).
#[inline]
pub fn should_evict_instances_to_aggregate(
    distance_m: f32,
    crown_diameter_m: f32,
    fov_y_rad: f32,
    viewport_h_px: f32,
    px_threshold: f32,
) -> bool {
    if !distance_m.is_finite() {
        return true;
    }
    if distance_m >= RING1_INSTANCE_MAX_DISTANCE_M {
        return true;
    }
    let px = projected_tree_footprint_px(distance_m, crown_diameter_m, fov_y_rad, viewport_h_px);
    px <= px_threshold.max(0.0)
}

/// Selects the canonical hierarchy mip level for a distant LOD macro-cell span:
/// - Ring 2 (`96 m` cells): level `0` (`16×16` -> `6 m` crown clusters)
/// - Ring 3 (`384 m` cells): level `1` (`8×8` -> `48 m` merged canopy stands)
/// - Ring 4 (`1,536 m` cells): level `2` (`4×4` -> `384 m` macro forest blankets)
#[inline]
pub const fn mip_level_for_cell_span_m(cell_span_m: i32) -> u8 {
    if cell_span_m <= 160 {
        0
    } else if cell_span_m <= 768 {
        1
    } else {
        2
    }
}

/// Grid dimension (`16`, `8`, or `4`) for mip level `0`, `1`, or `2`.
#[inline]
pub const fn grid_dim_for_mip(mip_level: u8) -> usize {
    match mip_level {
        0 => FOREST_TILE_GRID_L0,
        1 => FOREST_TILE_GRID_L1,
        _ => FOREST_TILE_GRID_L2,
    }
}

/// One node in the 3-level hierarchical voxel canopy tree (`16×16 -> 8×8 -> 4×4`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ForestVoxelNode {
    /// Column index in `0..grid_dim`.
    pub gx: u8,
    /// Row index in `0..grid_dim`.
    pub gz: u8,
    /// Mip level (`0` = 16×16, `1` = 8×8, `2` = 4×4).
    pub mip_level: u8,
    /// Offset from the cell centre, in fractions of this cell's span.
    pub offset: Vec2,
    /// Whether this aggregate node carries live forest canopy.
    pub occupied: bool,
    /// Total individual tree stems represented by this aggregate cell (conserved across mips).
    pub represented_trees: u32,
    /// Ground elevation (metres) at the selected root, shared by all levels that use it.
    pub ground_y_m: f32,
    /// Additional downhill drop (metres) across the voxel footprint so skirts never float.
    pub slope_drop_m: f32,
    /// Normalized local terrain slope (`0.0` flat .. `1.0` steep cliff).
    pub slope_01: f32,
    /// Tree-weighted mean canopy crown height above ground (metres).
    pub mean_canopy_height_m: f32,
    /// Tree-weighted fraction of conifer species (`0.0` broadleaf .. `1.0` conifer).
    pub conifer_share_01: f32,
    /// Area-averaged foliage crown closure (`0.0..=1.0`).
    pub crown_density_01: f32,
    /// Tree-weighted ecological moisture (`0.0..=1.0`).
    pub moisture_01: f32,
    /// Deterministic spatial hash for yaw rotation, silhouette jitter, and seasonal drifts.
    pub variation_hash: u32,
}

/// Input sample for a single `16×16` base canopy voxel cell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ForestBaseVoxelInput {
    pub occupied: bool,
    /// An isolated tree has one known root. Larger stands are sampled as coverage.
    pub stem_offset_m: Option<Vec2>,
    pub ground_y_m: f32,
    pub slope_drop_m: f32,
    pub slope_01: f32,
    pub mean_canopy_height_m: f32,
    pub conifer_share_01: f32,
    pub crown_density_01: f32,
    pub moisture_01: f32,
    pub variation_hash: u32,
}

/// Procedural 3-level hierarchical voxel-aggregate forest proxy tile (`16×16 -> 8×8 -> 4×4`).
#[derive(Clone, Debug)]
pub struct ForestVoxelAggregateTile {
    pub world_origin: Point,
    pub cell_span_m: i32,
    pub season: Season,
    pub total_represented_trees: u32,
    pub occupied_l0_voxels: u32,
    level0: Vec<ForestVoxelNode>,
    level1: Vec<ForestVoxelNode>,
    level2: Vec<ForestVoxelNode>,
}

/// Output metrics from meshing one [`ForestVoxelAggregateTile`] into a `Batch`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ForestAggregateEmitStats {
    pub mip_level: u8,
    pub quality_tier: ForestProxyQualityTier,
    pub occupied_nodes: u32,
    pub represented_trees: u32,
    pub vertices_emitted: u32,
    pub indices_emitted: u32,
    pub estimated_vram_bytes: usize,
}

/// Compact resident tile summary tracked by [`ForestAggregateArena`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ForestAggregateTileSummary {
    pub world_origin: Point,
    pub cell_span_m: i32,
    pub mip_level: u8,
    pub quality_tier: ForestProxyQualityTier,
    pub occupied_nodes: u32,
    pub represented_trees: u32,
    pub vertex_count: u32,
    pub index_count: u32,
    pub vram_bytes: usize,
}

impl Default for ForestAggregateTileSummary {
    fn default() -> Self {
        Self {
            world_origin: Point::new(0, 0),
            cell_span_m: 0,
            mip_level: 0,
            quality_tier: ForestProxyQualityTier::VoxelCluster3D,
            occupied_nodes: 0,
            represented_trees: 0,
            vertex_count: 0,
            index_count: 0,
            vram_bytes: 0,
        }
    }
}

impl ForestAggregateTileSummary {
    pub(super) fn account_mesh(&mut self, mesh: &Mesh) {
        self.vram_bytes = packed_forest_bytes(mesh, self.vertex_count, self.index_count);
    }

    pub(super) fn payload_bytes(self) -> usize {
        self.vram_bytes.saturating_sub(FOREST_HIERARCHY_TILE_BYTES)
    }

    /// Area covered by this tile in square kilometres.
    #[inline]
    pub fn area_km2(self) -> f64 {
        let s = f64::from(self.cell_span_m.max(0));
        (s * s) * 1e-6
    }
}

/// Stable identifier for a forest proxy tile across Ring 2, Ring 3, and Ring 4.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ForestAggregateTileId {
    pub ring: u8,
    pub cell: Point,
}

/// Resident entry stored inside [`ForestAggregateArena`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ForestArenaEntry {
    pub tile_id: ForestAggregateTileId,
    pub summary: ForestAggregateTileSummary,
    pub last_used_tick: u64,
}

/// Live telemetry snapshot for the bounded hierarchical forest proxy tile arena.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ForestAggregateTelemetry {
    pub resident_tiles: usize,
    /// Density model in stem equivalents. Instances and draw submissions are separate.
    pub represented_trees_total: u64,
    pub vram_bytes: usize,
    pub evicted_tiles_total: u64,
    pub occupied_nodes: u64,
    pub area_km2_covered: f64,
    pub max_resident_tiles: usize,
    pub vram_budget_bytes: usize,
    pub active_quality_tier: ForestProxyQualityTier,
    pub ring2_resident_tiles: usize,
    pub ring3_resident_tiles: usize,
    pub ring4_resident_tiles: usize,
}

impl Default for ForestAggregateTelemetry {
    fn default() -> Self {
        Self {
            resident_tiles: 0,
            represented_trees_total: 0,
            vram_bytes: 0,
            evicted_tiles_total: 0,
            occupied_nodes: 0,
            area_km2_covered: 0.0,
            max_resident_tiles: DEFAULT_MAX_RESIDENT_FOREST_TILES,
            vram_budget_bytes: DEFAULT_FOREST_VRAM_BUDGET_BYTES,
            active_quality_tier: ForestProxyQualityTier::VoxelCluster3D,
            ring2_resident_tiles: 0,
            ring3_resident_tiles: 0,
            ring4_resident_tiles: 0,
        }
    }
}

/// Bounded LRU VRAM streaming arena managing resident hierarchical forest proxy tiles.
///
/// Guarantees both `resident_tiles <= max_resident_tiles` and `vram_bytes <= vram_budget_bytes`
/// via deterministic least-recently-used eviction.
#[derive(Resource, Clone, Debug)]
pub struct ForestAggregateArena {
    max_resident_tiles: usize,
    vram_budget_bytes: usize,
    active_quality_tier: ForestProxyQualityTier,
    tick_counter: u64,
    entries: FxHashMap<ForestAggregateTileId, ForestArenaEntry>,
    represented_trees_total: u64,
    occupied_nodes: u64,
    vram_bytes: usize,
    evicted_tiles_total: u64,
    area_m2_total: u64,
    ring2_resident_tiles: usize,
    ring3_resident_tiles: usize,
    ring4_resident_tiles: usize,
}

impl Default for ForestAggregateArena {
    fn default() -> Self {
        Self::new(
            DEFAULT_MAX_RESIDENT_FOREST_TILES,
            DEFAULT_FOREST_VRAM_BUDGET_BYTES,
        )
    }
}

impl ForestAggregateArena {
    /// Creates a bounded LRU forest proxy tile arena with strict tile count and VRAM ceilings.
    pub fn new(max_resident_tiles: usize, vram_budget_bytes: usize) -> Self {
        let max_resident_tiles = max_resident_tiles.max(1);
        Self {
            max_resident_tiles,
            vram_budget_bytes,
            active_quality_tier: ForestProxyQualityTier::VoxelCluster3D,
            tick_counter: 0,
            entries: FxHashMap::with_capacity_and_hasher(
                max_resident_tiles.saturating_mul(2),
                Default::default(),
            ),
            represented_trees_total: 0,
            occupied_nodes: 0,
            vram_bytes: 0,
            evicted_tiles_total: 0,
            area_m2_total: 0,
            ring2_resident_tiles: 0,
            ring3_resident_tiles: 0,
            ring4_resident_tiles: 0,
        }
    }

    pub const fn max_resident_tiles(&self) -> usize {
        self.max_resident_tiles
    }

    pub const fn vram_budget_bytes(&self) -> usize {
        self.vram_budget_bytes
    }

    pub fn set_quality_tier(&mut self, tier: ForestProxyQualityTier) {
        self.active_quality_tier = tier;
    }

    pub fn contains(&self, tile_id: ForestAggregateTileId) -> bool {
        self.entries.contains_key(&tile_id)
    }

    pub fn get(&self, tile_id: ForestAggregateTileId) -> Option<&ForestArenaEntry> {
        self.entries.get(&tile_id)
    }

    /// Inserts or refreshes `tile_id` in the bounded LRU arena, immediately enforcing
    /// `max_resident_tiles` and `vram_budget_bytes` via deterministic LRU eviction.
    /// Returns the evicted tile IDs in eviction order.
    pub fn insert_or_touch(
        &mut self,
        tile_id: ForestAggregateTileId,
        summary: ForestAggregateTileSummary,
    ) -> Vec<ForestAggregateTileId> {
        self.tick_counter = self.tick_counter.saturating_add(1);
        let tick = self.tick_counter;
        self.active_quality_tier = summary.quality_tier;

        let replaced_old = if let Some(prev) = self.entries.get_mut(&tile_id) {
            let old = prev.summary;
            prev.summary = summary;
            prev.last_used_tick = tick;
            Some(old)
        } else {
            self.entries.insert(
                tile_id,
                ForestArenaEntry {
                    tile_id,
                    summary,
                    last_used_tick: tick,
                },
            );
            None
        };
        if let Some(old) = replaced_old {
            self.subtract_summary(tile_id.ring, old);
        }
        self.add_summary(tile_id.ring, summary);

        self.evict_to_budget()
    }

    /// Refreshes `tile_id`'s LRU timestamp if resident. Returns `true` on cache hit.
    pub fn touch(&mut self, tile_id: ForestAggregateTileId) -> bool {
        self.tick_counter = self.tick_counter.saturating_add(1);
        let tick = self.tick_counter;
        if let Some(entry) = self.entries.get_mut(&tile_id) {
            entry.last_used_tick = tick;
            true
        } else {
            false
        }
    }

    /// Removes `tile_id` from the arena if resident (without counting as an eviction).
    pub fn remove(&mut self, tile_id: ForestAggregateTileId) -> Option<ForestArenaEntry> {
        let entry = self.entries.remove(&tile_id)?;
        self.subtract_summary(tile_id.ring, entry.summary);
        Some(entry)
    }

    /// Explicitly evicts `tile_id` when a distant LOD cell leaves the active retention ring.
    pub fn evict_tile(&mut self, tile_id: ForestAggregateTileId) -> bool {
        if self.remove(tile_id).is_some() {
            self.evicted_tiles_total = self.evicted_tiles_total.saturating_add(1);
            true
        } else {
            false
        }
    }

    /// Clears all resident tiles (e.g., on teleport / restore epoch reset), counting cleared
    /// entries as evicted.
    pub fn clear(&mut self) {
        let cleared = self.entries.len() as u64;
        self.entries.clear();
        self.represented_trees_total = 0;
        self.occupied_nodes = 0;
        self.vram_bytes = 0;
        self.area_m2_total = 0;
        self.ring2_resident_tiles = 0;
        self.ring3_resident_tiles = 0;
        self.ring4_resident_tiles = 0;
        self.evicted_tiles_total = self.evicted_tiles_total.saturating_add(cleared);
    }

    /// Enforces `resident_tiles <= max_resident_tiles` and `vram_bytes <= vram_budget_bytes`
    /// by deterministically evicting least-recently-used tiles.
    pub fn evict_to_budget(&mut self) -> Vec<ForestAggregateTileId> {
        let mut evicted = Vec::new();
        while self.entries.len() > self.max_resident_tiles
            || self.vram_bytes > self.vram_budget_bytes
        {
            let Some(victim_id) = self
                .entries
                .values()
                .min_by_key(|e| {
                    (
                        e.last_used_tick,
                        e.tile_id.ring,
                        e.tile_id.cell.x,
                        e.tile_id.cell.y,
                    )
                })
                .map(|e| e.tile_id)
            else {
                break;
            };
            if let Some(entry) = self.entries.remove(&victim_id) {
                self.subtract_summary(victim_id.ring, entry.summary);
                self.evicted_tiles_total = self.evicted_tiles_total.saturating_add(1);
                evicted.push(victim_id);
            } else {
                break;
            }
        }
        evicted
    }

    /// O(1) allocation-free snapshot of live forest proxy streaming telemetry.
    pub fn telemetry(&self) -> ForestAggregateTelemetry {
        let resident_tiles = self.entries.len();
        ForestAggregateTelemetry {
            resident_tiles,
            represented_trees_total: self.represented_trees_total,
            vram_bytes: self.vram_bytes,
            evicted_tiles_total: self.evicted_tiles_total,
            occupied_nodes: self.occupied_nodes,
            area_km2_covered: (self.area_m2_total as f64) * 1e-6,
            max_resident_tiles: self.max_resident_tiles,
            vram_budget_bytes: self.vram_budget_bytes,
            active_quality_tier: self.active_quality_tier,
            ring2_resident_tiles: self.ring2_resident_tiles,
            ring3_resident_tiles: self.ring3_resident_tiles,
            ring4_resident_tiles: self.ring4_resident_tiles,
        }
    }

    fn add_summary(&mut self, ring: u8, s: ForestAggregateTileSummary) {
        self.represented_trees_total = self
            .represented_trees_total
            .saturating_add(u64::from(s.represented_trees));
        self.occupied_nodes += u64::from(s.occupied_nodes);
        self.vram_bytes = self.vram_bytes.saturating_add(s.vram_bytes);
        let span = u64::from(s.cell_span_m.max(0) as u32);
        self.area_m2_total = self.area_m2_total.saturating_add(span.saturating_mul(span));
        match ring {
            2 => self.ring2_resident_tiles = self.ring2_resident_tiles.saturating_add(1),
            3 => self.ring3_resident_tiles = self.ring3_resident_tiles.saturating_add(1),
            _ => self.ring4_resident_tiles = self.ring4_resident_tiles.saturating_add(1),
        }
    }

    fn subtract_summary(&mut self, ring: u8, s: ForestAggregateTileSummary) {
        self.represented_trees_total = self
            .represented_trees_total
            .saturating_sub(u64::from(s.represented_trees));
        self.occupied_nodes -= u64::from(s.occupied_nodes);
        self.vram_bytes = self.vram_bytes.saturating_sub(s.vram_bytes);
        let span = u64::from(s.cell_span_m.max(0) as u32);
        self.area_m2_total = self.area_m2_total.saturating_sub(span.saturating_mul(span));
        match ring {
            2 => self.ring2_resident_tiles = self.ring2_resident_tiles.saturating_sub(1),
            3 => self.ring3_resident_tiles = self.ring3_resident_tiles.saturating_sub(1),
            _ => self.ring4_resident_tiles = self.ring4_resident_tiles.saturating_sub(1),
        }
    }
}

/// Estimates individual tree stems represented by one base L0 voxel of footprint `voxel_span_m²`.
///
/// A saturated stand is modelled in stem equivalents, including regeneration.
/// This is a rendering heuristic. It cannot count simulated trees or GPU draws.
#[inline]
pub fn estimate_voxel_tree_count(
    voxel_span_m: f32,
    crown_density_01: f32,
    conifer_share_01: f32,
) -> u32 {
    if !voxel_span_m.is_finite() || voxel_span_m <= 0.0 {
        return 0;
    }
    let density = crown_density_01.clamp(0.0, 1.0);
    if density <= 0.01 {
        return 0;
    }
    let conifer = conifer_share_01.clamp(0.0, 1.0);
    let area_m2 = voxel_span_m * voxel_span_m;
    let stems_per_m2 = 0.30 + 0.56 * density + 0.08 * conifer;
    (area_m2 * stems_per_m2).round().max(1.0) as u32
}

// Ground and roads share the forest index buffer. Even a small stand
// needs wide indices if its host tile exceeds the primitive restart limit.
fn packed_forest_bytes(mesh: &Mesh, vertices: u32, indices: u32) -> usize {
    use bevy::mesh::Indices;
    let stride = match mesh.indices() {
        Some(Indices::U16(_)) => size_of::<u16>(),
        Some(Indices::U32(_)) => size_of::<u32>(),
        None => 0,
    };
    if vertices == 0 && indices == 0 {
        return 0;
    }
    vertices as usize * mesh.get_vertex_size() as usize
        + indices as usize * stride
        + FOREST_HIERARCHY_TILE_BYTES
}

/// Upper bound for a tile before the final shared index width is known.
#[inline]
pub const fn estimate_forest_tile_vram_bytes(
    vertices_emitted: u32,
    indices_emitted: u32,
    occupied_nodes: u32,
) -> usize {
    if occupied_nodes == 0 && vertices_emitted == 0 {
        return 0;
    }
    (vertices_emitted as usize)
        .saturating_mul(FOREST_VERTEX_STRIDE_BYTES)
        .saturating_add((indices_emitted as usize).saturating_mul(FOREST_INDEX_STRIDE_BYTES))
        .saturating_add(FOREST_HIERARCHY_TILE_BYTES)
}

#[inline]
fn merge_four_nodes(
    children: [ForestVoxelNode; 4],
    gx: u8,
    gz: u8,
    mip_level: u8,
) -> ForestVoxelNode {
    let mut total_trees: u32 = 0;
    let mut occupied_count: u32 = 0;
    let mut sum_offset = Vec2::ZERO;
    let mut max_slope: f32 = 0.0;
    let mut sum_height: f32 = 0.0;
    let mut sum_conifer: f32 = 0.0;
    let mut sum_density: f32 = 0.0;
    let mut sum_moisture: f32 = 0.0;
    let mut skirt_floor = f32::INFINITY;
    let parent_offset = |idx: usize| {
        let quadrant = Vec2::new((idx & 1) as f32, (idx >> 1) as f32) - Vec2::splat(0.5);
        (quadrant + children[idx].offset) * 0.5
    };
    let mut hash_mix: u32 = 0x811c_9dc5;

    for (idx, c) in children.iter().enumerate() {
        hash_mix ^= c
            .variation_hash
            .rotate_left((idx as u32) * 7 + 3)
            .wrapping_mul(0x0100_0193);
        if !c.occupied || c.represented_trees == 0 {
            continue;
        }
        occupied_count += 1;
        total_trees = total_trees.saturating_add(c.represented_trees);
        let w = c.represented_trees as f32;
        sum_offset += parent_offset(idx) * w;
        sum_height += c.mean_canopy_height_m * w;
        sum_conifer += c.conifer_share_01 * w;
        sum_moisture += c.moisture_01 * w;
        sum_density += c.crown_density_01;
        max_slope = max_slope.max(c.slope_01);
        skirt_floor = skirt_floor.min(c.ground_y_m - c.slope_drop_m);
    }

    if occupied_count == 0 || total_trees == 0 {
        return ForestVoxelNode {
            gx,
            gz,
            mip_level,
            occupied: false,
            variation_hash: hash_mix,
            ..Default::default()
        };
    }

    let inv_w = 1.0 / total_trees as f32;
    // A weighted centre can land in a stream, on a road or between hills.
    // Keep the closest real root and its sampled height together. Rotate the
    // search so ties between equally weighted neighbours have no fixed bias.
    let center = sum_offset * inv_w;
    let mut closest = f32::INFINITY;
    let mut root = 0;
    for i in 0..4 {
        let idx = (i + (hash_mix as usize & 3)) & 3;
        if children[idx].occupied && children[idx].represented_trees != 0 {
            let distance = parent_offset(idx).distance_squared(center);
            if distance < closest {
                closest = distance;
                root = idx;
            }
        }
    }
    let ground_y_m = children[root].ground_y_m;
    ForestVoxelNode {
        gx,
        gz,
        mip_level,
        offset: parent_offset(root),
        occupied: true,
        represented_trees: total_trees,
        ground_y_m,
        slope_drop_m: (ground_y_m - skirt_floor).max(0.0),
        slope_01: max_slope.clamp(0.0, 1.0),
        mean_canopy_height_m: (sum_height * inv_w).clamp(3.0, 32.0),
        conifer_share_01: (sum_conifer * inv_w).clamp(0.0, 1.0),
        crown_density_01: (sum_density * 0.25).clamp(0.0, 1.0),
        moisture_01: (sum_moisture * inv_w).clamp(0.0, 1.0),
        variation_hash: hash_mix,
    }
}

#[inline]
fn build_next_mip_level(
    prev: &[ForestVoxelNode],
    prev_dim: usize,
    next_mip: u8,
) -> Vec<ForestVoxelNode> {
    let next_dim = prev_dim / 2;
    let mut out = Vec::with_capacity(next_dim * next_dim);
    for gz in 0..next_dim {
        for gx in 0..next_dim {
            let x0 = gx * 2;
            let z0 = gz * 2;
            let c00 = prev[z0 * prev_dim + x0];
            let c10 = prev[z0 * prev_dim + x0 + 1];
            let c01 = prev[(z0 + 1) * prev_dim + x0];
            let c11 = prev[(z0 + 1) * prev_dim + x0 + 1];
            out.push(merge_four_nodes(
                [c00, c10, c01, c11],
                gx as u8,
                gz as u8,
                next_mip,
            ));
        }
    }
    out
}

#[inline]
fn hash_coords_u32(seed: u64, x: i32, z: i32) -> u32 {
    let mut h = seed
        ^ (i64::from(x) as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (i64::from(z) as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^= h >> 31;
    (h ^ (h >> 32)) as u32
}

#[inline]
fn hash_unit_01(h: u32, shift: u32) -> f32 {
    ((h >> shift) & 0xFF) as f32 / 255.0
}

/// Stand jitter and surveyed individual trunks share one placement rule.
fn root_offset(hash: u32, stem: Option<Vec2>, pitch: f32) -> Vec2 {
    if let Some(root) = stem {
        return (root / pitch).clamp(Vec2::splat(-0.49), Vec2::splat(0.49));
    }
    // Do not couple the two axes to the yaw and lean bits in the crown.
    let h = hash.wrapping_mul(0x9e37_79b9);
    (Vec2::new(hash_unit_01(h, 0), hash_unit_01(h, 16)) - Vec2::splat(0.5)) * 0.68
}

fn local_root(gx: usize, gz: usize, pitch: f32, offset: Vec2) -> Vec2 {
    let center = (Vec2::new(gx as f32, gz as f32) + Vec2::splat(0.5)) * pitch;
    center - Vec2::splat(0.5) + offset * pitch
}

fn world_tile(origin: Point, root: Vec2) -> Point {
    Point::new(
        origin.x + (root.x + 0.5).floor() as i32,
        origin.y + (root.y + 0.5).floor() as i32,
    )
}

impl ForestVoxelNode {
    pub(super) fn root(&self, pitch: f32) -> Vec2 {
        local_root(self.gx as usize, self.gz as usize, pitch, self.offset)
    }
}

impl ForestVoxelAggregateTile {
    /// Builds a 3-level hierarchical voxel canopy tile (`16×16 -> 8×8 -> 4×4`) from a
    /// procedural per-voxel sampler `sample_voxel(gx, gz)`.
    pub fn from_base_sampler(
        world_origin: Point,
        cell_span_m: i32,
        season: Season,
        mut sample_voxel: impl FnMut(usize, usize) -> ForestBaseVoxelInput,
    ) -> Self {
        let span = cell_span_m.max(16);
        let voxel_span_m = span as f32 / FOREST_TILE_GRID_L0 as f32;
        let mut level0 = Vec::with_capacity(FOREST_TILE_GRID_L0 * FOREST_TILE_GRID_L0);
        let mut total_trees: u32 = 0;
        let mut occupied_l0: u32 = 0;

        for gz in 0..FOREST_TILE_GRID_L0 {
            for gx in 0..FOREST_TILE_GRID_L0 {
                let inp = sample_voxel(gx, gz);
                let safe_ground = if inp.ground_y_m.is_finite() {
                    inp.ground_y_m
                } else {
                    0.0
                };
                let safe_drop = if inp.slope_drop_m.is_finite() {
                    inp.slope_drop_m.clamp(0.0, voxel_span_m * 1.25)
                } else {
                    0.0
                };
                let safe_slope = if inp.slope_01.is_finite() {
                    inp.slope_01.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let safe_height = if inp.mean_canopy_height_m.is_finite() {
                    inp.mean_canopy_height_m.clamp(3.0, 30.0)
                } else {
                    11.0
                };
                let safe_conifer = if inp.conifer_share_01.is_finite() {
                    inp.conifer_share_01.clamp(0.0, 1.0)
                } else {
                    0.5
                };
                let safe_density = if inp.crown_density_01.is_finite() {
                    inp.crown_density_01.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let safe_moisture = if inp.moisture_01.is_finite() {
                    inp.moisture_01.clamp(0.0, 1.0)
                } else {
                    0.5
                };
                let offset = inp.stem_offset_m.filter(|v| v.is_finite());
                let trees = if inp.occupied && offset.is_some() {
                    1
                } else if inp.occupied {
                    estimate_voxel_tree_count(voxel_span_m, safe_density, safe_conifer)
                } else {
                    0
                };
                let occupied = inp.occupied && trees > 0;
                if occupied {
                    occupied_l0 += 1;
                    total_trees = total_trees.saturating_add(trees);
                }
                level0.push(ForestVoxelNode {
                    gx: gx as u8,
                    gz: gz as u8,
                    mip_level: 0,
                    occupied,
                    offset: root_offset(inp.variation_hash, offset, voxel_span_m),
                    represented_trees: trees,
                    ground_y_m: safe_ground,
                    slope_drop_m: safe_drop,
                    slope_01: safe_slope,
                    mean_canopy_height_m: safe_height,
                    conifer_share_01: safe_conifer,
                    crown_density_01: if occupied { safe_density } else { 0.0 },
                    moisture_01: safe_moisture,
                    variation_hash: inp.variation_hash,
                });
            }
        }

        let level1 = build_next_mip_level(&level0, FOREST_TILE_GRID_L0, 1);
        let level2 = build_next_mip_level(&level1, FOREST_TILE_GRID_L1, 2);

        Self {
            world_origin,
            cell_span_m: span,
            season,
            total_represented_trees: total_trees,
            occupied_l0_voxels: occupied_l0,
            level0,
            level1,
            level2,
        }
    }

    /// Procedurally samples a `16×16` base woodland/forest grid directly on player hardware from
    /// [`RegionalWorld::atlas()`] (`LandUse::Woodland`, `Terrain::Forest`, elevation, slope,
    /// climate moisture, geology biome, and season) and builds the 3-level mip hierarchy.
    pub fn from_region(
        region: &RegionalWorld,
        world_origin: Point,
        cell_span_m: i32,
        season: Season,
        excluded_chunks: &FxHashSet<ChunkCoord>,
        building_exclusions: &[(Point, Point)],
        sample_ground_y: &impl Fn(f32, f32) -> f32,
    ) -> Self {
        let atlas = region.atlas();
        let seed = region.seed();
        let geology_v3 = region.features().geology_v3;
        let non_grid = region.features().non_grid_towns;
        let megaprojects = region.features().megaprojects;
        let span = cell_span_m.max(16);
        let span_f = span as f32;
        let voxel_span_m = span_f / FOREST_TILE_GRID_L0 as f32;
        let chunk_margin = (voxel_span_m * 1.15).ceil() as i32;

        // Sample regional climate once at tile center (climate lattice is 2,000 m).
        let center_pt = Point::new(world_origin.x + span / 2, world_origin.y + span / 2);
        let (base_moisture_01, base_temp_01) =
            atlas
                .climate_at(center_pt)
                .map_or((0.55_f32, 0.50_f32), |c| {
                    (
                        (f32::from(c.moisture) / 1000.0).clamp(0.0, 1.0),
                        (f32::from(c.temperature) / 1000.0).clamp(0.0, 1.0),
                    )
                });

        // Pre-sample geology biome & moisture on a 4×4 coarse grid when `geology_v3` is active
        // (tectonic/biome scale spans kilometres, so 4×4 is exact and 16× faster).
        let mut geo_grid = [(0.5_f32, 0.55_f32, 13.0_f32); 16];
        if geology_v3 {
            use worldgen::region::geology::{WhittakerBiome, sample_geology};
            let q_step = span_f * 0.25;
            for qz in 0..4usize {
                for qx in 0..4usize {
                    let qp = Point::new(
                        world_origin.x + ((qx as f32 + 0.5) * q_step).round() as i32,
                        world_origin.y + ((qz as f32 + 0.5) * q_step).round() as i32,
                    );
                    let g = sample_geology(seed, qp);
                    let (conifer, base_h) = match g.biome {
                        WhittakerBiome::SubalpineConifer => (0.92_f32, 13.5_f32),
                        WhittakerBiome::MontanePine => (0.76_f32, 15.8_f32),
                        WhittakerBiome::TemperateBroadleaf => (0.20_f32, 14.2_f32),
                        WhittakerBiome::RiparianBottomland => (0.14_f32, 13.4_f32),
                        WhittakerBiome::CoastalHeath => (0.48_f32, 10.5_f32),
                        _ => (0.42_f32, 11.5_f32),
                    };
                    geo_grid[qz * 4 + qx] = (conifer, g.moisture_01.clamp(0.0, 1.0), base_h);
                }
            }
        }

        let probe = (voxel_span_m * 0.45).max(1.5);

        Self::from_base_sampler(world_origin, span, season, |gx, gz| {
            let wx = world_origin.x + ((gx as f32 + 0.5) * voxel_span_m).floor() as i32;
            let wz = world_origin.y + ((gz as f32 + 0.5) * voxel_span_m).floor() as i32;
            let center = Point::new(wx, wz);
            let vhash = (visual_sample(seed, center) as u32) ^ hash_coords_u32(seed, wx, wz);
            // Preserve the near renderer's signed pasture cell and actual stem.
            // Woodland is continuous cover sampled where the crown will land.
            let single = span == grove::PITCH * FOREST_TILE_GRID_L0 as i32;
            let open_tree = if single && grove::pasture(region, center) {
                let Some(stem) = grove::candidate(seed, center) else {
                    return ForestBaseVoxelInput::default();
                };
                let Some(species) = grove::Species::select(seed, geology_v3, &stem) else {
                    return ForestBaseVoxelInput::default();
                };
                Some((stem, species))
            } else {
                None
            };
            let stem_offset_m = open_tree.as_ref().map(|(stem, _)| {
                Vec2::new((stem.at.x - wx) as f32 + 0.5, (stem.at.y - wz) as f32 + 0.5)
                    + grove::root_offset(stem.variant)
            });
            let root = local_root(
                gx,
                gz,
                voxel_span_m,
                root_offset(vhash, stem_offset_m, voxel_span_m),
            );
            let p = world_tile(world_origin, root);

            // Check the full reach of the emitted planes against nearby Ring-1 chunks.
            if !excluded_chunks.is_empty() {
                let lo = Point::new(p.x - chunk_margin, p.y - chunk_margin).chunk();
                let hi = Point::new(p.x + chunk_margin, p.y + chunk_margin).chunk();
                if (lo.y..=hi.y).any(|y| {
                    (lo.x..=hi.x).any(|x| excluded_chunks.contains(&ChunkCoord::new(x, y)))
                }) {
                    return ForestBaseVoxelInput::default();
                }
            }
            if building_exclusions
                .iter()
                .any(|&(lo, hi)| (lo.x..=hi.x).contains(&p.x) && (lo.y..=hi.y).contains(&p.y))
            {
                return ForestBaseVoxelInput::default();
            }

            let Some(sample) = atlas.sample(p) else {
                return ForestBaseVoxelInput::default();
            };
            if sample.water
                || sample.land_use == LandUse::Water
                || sample.road.is_some()
                || matches!(
                    sample.terrain,
                    Terrain::Road | Terrain::Bridge | Terrain::Pavement | Terrain::Rock
                )
            {
                return ForestBaseVoxelInput::default();
            }
            let is_woodland =
                sample.land_use == LandUse::Woodland || sample.terrain == Terrain::Forest;
            if let Some((stem, _)) = &open_tree {
                if sample.land_use != LandUse::Pasture || sample.terrain != Terrain::Grass {
                    return ForestBaseVoxelInput::default();
                }
                let tile = region.tile(stem.at);
                if tile.terrain != Terrain::Grass || tile.feature.is_some() {
                    return ForestBaseVoxelInput::default();
                }
            } else if !is_woodland
                && (single
                    || sample.land_use != LandUse::Pasture
                    || sample.terrain != Terrain::Grass
                    || grove::cover(seed, p) < 0.76)
            {
                return ForestBaseVoxelInput::default();
            }
            if non_grid && region.point_inside_non_grid_town_core(p) {
                return ForestBaseVoxelInput::default();
            }
            if megaprojects
                && super::chunk::point_inside_megaproject_or_nts_region(region, p, 6.0, 0)
            {
                return ForestBaseVoxelInput::default();
            }

            // Evaluate terrain height and local slope directly against the rendered terrain mesh.
            let (lx, lz) = (root.x, root.y);
            let h_c = sample_ground_y(lx, lz);
            if geology_v3 && h_c >= 1_420.0 {
                return ForestBaseVoxelInput::default();
            }
            let hx0 = sample_ground_y((lx - probe).clamp(-0.5, span_f - 0.5), lz);
            let hx1 = sample_ground_y((lx + probe).clamp(-0.5, span_f - 0.5), lz);
            let hz0 = sample_ground_y(lx, (lz - probe).clamp(-0.5, span_f - 0.5));
            let hz1 = sample_ground_y(lx, (lz + probe).clamp(-0.5, span_f - 0.5));
            let slope_tan = ((hx1 - hx0) / (2.0 * probe)).hypot((hz1 - hz0) / (2.0 * probe));
            if slope_tan >= 0.92 {
                return ForestBaseVoxelInput::default();
            }
            let slope_01 = (slope_tan / 1.25).clamp(0.0, 1.0);
            let local_min_y = h_c.min(hx0).min(hx1).min(hz0).min(hz1);
            let slope_drop_m = (h_c - local_min_y).max(0.0);

            // Smooth stand-level species clustering (~64 m stand scale) so mixed forests form
            // coherent conifer groves and broadleaf patches instead of noisy salt-and-pepper.
            let stand_hash =
                hash_coords_u32(seed ^ 0x51a7_3d21, wx.div_euclid(64), wz.div_euclid(64));
            let stand_bias = (hash_unit_01(stand_hash, 0) - 0.5) * 0.34;
            let micro_var = hash_unit_01(vhash, 8);

            let (conifer_share, moisture_01, base_height_m) = if geology_v3 {
                let qx = (gx / 4).min(3);
                let qz = (gz / 4).min(3);
                let (g_conifer, g_moist, g_h) = geo_grid[qz * 4 + qx];
                let treeline_taper = if h_c > 1_050.0 {
                    (1.0 - (h_c - 1_050.0) / 420.0).clamp(0.45, 1.0)
                } else {
                    1.0
                };
                (
                    (g_conifer + stand_bias * 0.55).clamp(0.05, 0.98),
                    g_moist,
                    g_h * treeline_taper,
                )
            } else {
                let elev_conifer =
                    ((f32::from(sample.elevation_m) - 85.0) / 180.0).clamp(0.0, 0.55);
                let cool_conifer = ((0.58 - base_temp_01) * 0.75).clamp(-0.15, 0.35);
                // The ordinary regional canopy consists of deciduous oak and birch.
                let conifer = (0.12 + elev_conifer * 0.34 + cool_conifer * 0.23 + stand_bias)
                    .clamp(0.02, 0.46);
                let base_h = 6.7 + base_moisture_01 * 2.0;
                (conifer, base_moisture_01, base_h)
            };

            let mut conifer_share = conifer_share;
            let (mean_canopy_height_m, crown_density_01) = if let Some((stem, species)) = open_tree
            {
                let (radius, height) = species.dimensions();
                let width = grove::stem_scale(stem.maturity);
                conifer_share = f32::from(species.conifer());
                let closure = (radius * width / (0.65 * voxel_span_m)).powi(2);
                (height * width * species.growth(&stem, false), closure)
            } else {
                let deciduous = if geology_v3 && conifer_share < 0.55 {
                    0.64
                } else {
                    1.
                };
                let height =
                    base_height_m * (0.78 + 0.42 * micro_var) * (1.0 - slope_01 * 0.18) * deciduous;
                let density = (0.62 + 0.28 * moisture_01 + 0.14 * hash_unit_01(vhash, 16))
                    * (1.0 - slope_01 * 0.35);
                (
                    height.clamp(5.5, 24.),
                    if is_woodland {
                        density.clamp(0.32, 0.98)
                    } else {
                        0.28
                    },
                )
            };

            ForestBaseVoxelInput {
                stem_offset_m,
                occupied: true,
                ground_y_m: h_c,
                slope_drop_m,
                slope_01,
                mean_canopy_height_m,
                conifer_share_01: conifer_share,
                crown_density_01,
                moisture_01,
                variation_hash: vhash,
            }
        })
    }

    /// Returns the voxel node slice for `mip_level` (`0` = 16×16, `1` = 8×8, `2` = 4×4).
    pub fn level(&self, mip_level: u8) -> &[ForestVoxelNode] {
        match mip_level {
            0 => &self.level0,
            1 => &self.level1,
            _ => &self.level2,
        }
    }

    /// Returns the total represented trees summed at `mip_level` (strictly invariant across 0/1/2).
    pub fn represented_trees_at_mip(&self, mip_level: u8) -> u32 {
        self.level(mip_level)
            .iter()
            .fold(0u32, |acc, n| acc.saturating_add(n.represented_trees))
    }

    /// Builds a [`ForestAggregateTileSummary`] from emission stats for LRU arena tracking.
    pub fn summary_from_emit(&self, stats: ForestAggregateEmitStats) -> ForestAggregateTileSummary {
        ForestAggregateTileSummary {
            world_origin: self.world_origin,
            cell_span_m: self.cell_span_m,
            mip_level: stats.mip_level,
            quality_tier: stats.quality_tier,
            occupied_nodes: stats.occupied_nodes,
            represented_trees: stats.represented_trees,
            vertex_count: stats.vertices_emitted,
            index_count: stats.indices_emitted,
            vram_bytes: stats.estimated_vram_bytes,
        }
    }
}

#[derive(Clone, Copy)]
struct CanopyPalette {
    skirt_base: Tint,
    skirt_top: Tint,
    mid_bottom: Tint,
    mid_top: Tint,
    crown_side: Tint,
    crown_sunlit: Tint,
}

#[inline]
fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let u = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * u,
        a[1] + (b[1] - a[1]) * u,
        a[2] + (b[2] - a[2]) * u,
    ]
}

#[inline]
fn scale_rgb(c: [f32; 3], f: f32) -> [f32; 3] {
    [
        (c[0] * f).clamp(0.0, 1.0),
        (c[1] * f).clamp(0.0, 1.0),
        (c[2] * f).clamp(0.0, 1.0),
    ]
}

/// Computes a richly varied biome + species + seasonal canopy palette (NEVER uniform plastic green).
fn sample_canopy_palette(
    node: &ForestVoxelNode,
    season: Season,
    world_x: i32,
    world_z: i32,
) -> CanopyPalette {
    let is_conifer = node.conifer_share_01 >= 0.55;
    let h0 = hash_unit_01(node.variation_hash, 0);
    let h1 = hash_unit_01(node.variation_hash, 8);
    let moist = node.moisture_01.clamp(0.0, 1.0);

    // Macro seasonal drift wave (~180 m wavelength) so autumn gold/russet & summer birch/oak
    // patches sweep naturally across rolling forested hills.
    let drift = (((world_x as f32) * 0.009 + (world_z as f32) * 0.006).sin() * 0.5 + 0.5) * 0.65
        + h0 * 0.35;

    let (base_rgb, crown_rgb, bark_rgb) = if is_conifer {
        let spruce_deep = [0.24, 0.37, 0.22];
        let pine_emerald = [0.30, 0.45, 0.25];
        let subalpine_blue = [0.25, 0.37, 0.27];
        let mut foliage = lerp_rgb(spruce_deep, pine_emerald, 0.35 + 0.45 * h0);
        foliage = lerp_rgb(foliage, subalpine_blue, (1.0 - moist) * 0.26 + h1 * 0.14);
        let bark = [0.31, 0.26, 0.19];

        match season {
            Season::Spring => {
                let fresh_tip = lerp_rgb(foliage, [0.36, 0.50, 0.25], 0.38);
                (foliage, fresh_tip, bark)
            }
            Season::Summer => {
                let sunlit = lerp_rgb(foliage, [0.36, 0.51, 0.27], 0.34 + 0.18 * h1);
                (foliage, sunlit, bark)
            }
            Season::Autumn => {
                // Occasional golden alpine larch accents mixed into deep spruce stands.
                let larch_w = if drift > 0.78 && node.conifer_share_01 < 0.85 {
                    ((drift - 0.78) / 0.22).clamp(0.0, 0.55)
                } else {
                    0.0
                };
                let body = lerp_rgb(foliage, [0.38, 0.34, 0.18], larch_w * 0.65);
                let top = lerp_rgb(
                    lerp_rgb(foliage, [0.26, 0.38, 0.20], 0.22),
                    [0.56, 0.45, 0.20],
                    larch_w,
                );
                (body, top, bark)
            }
            Season::Winter => {
                // Winter frosted-needle sage + light snow dusting on sunlit crown apex.
                let frosted_sage = lerp_rgb(foliage, [0.30, 0.38, 0.34], 0.48);
                let snow_dusted = lerp_rgb(frosted_sage, [0.68, 0.73, 0.76], 0.42 + 0.24 * h1);
                (frosted_sage, snow_dusted, [0.26, 0.24, 0.22])
            }
        }
    } else {
        let bark = [0.30, 0.24, 0.18];
        match season {
            Season::Spring => {
                let birch_spring = [0.33, 0.46, 0.21];
                let oak_sprout = [0.26, 0.40, 0.19];
                let body = lerp_rgb(oak_sprout, birch_spring, 0.35 + 0.50 * drift);
                let top = lerp_rgb(body, [0.42, 0.54, 0.24], 0.34 + 0.16 * h1);
                (body, top, bark)
            }
            Season::Summer => {
                // Warm summer birch-oak olive + damp riparian emerald matched to Ring-1 woodland.
                let oak_olive = [0.25, 0.39, 0.19];
                let birch_warm = [0.34, 0.47, 0.22];
                let riparian = [0.26, 0.41, 0.22];
                let mut body = lerp_rgb(oak_olive, birch_warm, 0.30 + 0.55 * drift);
                body = lerp_rgb(body, riparian, moist * 0.28);
                let top = lerp_rgb(body, [0.40, 0.52, 0.25], 0.28 + 0.20 * h1);
                (body, top, bark)
            }
            Season::Autumn => {
                // Sweeping golden-birch, copper-amber, russet-maple, and late-olive oak drifts.
                let late_olive = [0.36, 0.38, 0.19];
                let golden_birch = [0.62, 0.48, 0.18];
                let rust_maple = [0.55, 0.28, 0.16];
                let body = if drift < 0.45 {
                    lerp_rgb(late_olive, golden_birch, drift / 0.45)
                } else {
                    lerp_rgb(golden_birch, rust_maple, (drift - 0.45) / 0.55)
                };
                let top = lerp_rgb(body, [0.68, 0.52, 0.21], 0.25 + 0.20 * h1);
                (body, top, bark)
            }
            Season::Winter => {
                // Dormant broadleaf twig-umber & frosted silver-sage crown tips.
                let dormant = lerp_rgb([0.30, 0.27, 0.23], [0.37, 0.35, 0.30], drift);
                let frosted = lerp_rgb(dormant, [0.54, 0.57, 0.59], 0.44 + 0.18 * h1);
                (dormant, frosted, [0.25, 0.23, 0.21])
            }
        }
    };

    // Shaded dappled moss-bark understory skirt blended strongly into sunlit foliage so Ring-2
    // clusters match foreground Ring-1 canopies with zero `#000000` black wall behind trunks.
    let skirt_mix = lerp_rgb(bark_rgb, base_rgb, 0.72);
    let skirt_base = color(scale_rgb(skirt_mix, 0.86), 1.0);
    let skirt_top = color(scale_rgb(lerp_rgb(skirt_mix, base_rgb, 0.65), 0.98), 1.0);
    let mid_bottom = color(scale_rgb(base_rgb, 0.94), 1.0);
    let mid_top = color(scale_rgb(base_rgb, 1.04), 1.0);
    let crown_side = color(scale_rgb(lerp_rgb(base_rgb, crown_rgb, 0.68), 1.06), 1.0);
    let crown_sunlit = color(scale_rgb(crown_rgb, 1.14), 1.0);

    CanopyPalette {
        skirt_base,
        skirt_top,
        mid_bottom,
        mid_top,
        crown_side,
        crown_sunlit,
    }
}

#[inline]
fn shade_tint(t: Tint, factor: f32) -> Tint {
    [
        (t[0] * factor).clamp(0.0, 1.0),
        (t[1] * factor).clamp(0.0, 1.0),
        (t[2] * factor).clamp(0.0, 1.0),
        t[3],
    ]
}

/// Emit the selected mip directly into the parent terrain's masked batch.
pub(in crate::assembly_view) fn emit_forest_voxel_aggregate_into_batch(
    batch: &mut Batch,
    uv: &mut CoverMap,
    tile: &ForestVoxelAggregateTile,
    mip_level: u8,
    quality_tier: ForestProxyQualityTier,
) -> ForestAggregateEmitStats {
    let clamped_mip = mip_level.min(2);
    let dim = grid_dim_for_mip(clamped_mip);
    let nodes = tile.level(clamped_mip);
    let node_span_m = tile.cell_span_m as f32 / dim as f32;
    uv.align(batch);
    let v_before = batch.positions.len();
    let i_before = batch.indices.len();

    let mut occupied_nodes = 0u32;
    let mut represented_trees = 0u32;

    for node in nodes {
        if !node.occupied || node.represented_trees == 0 {
            continue;
        }
        if !node.ground_y_m.is_finite() || !node.mean_canopy_height_m.is_finite() {
            continue;
        }
        occupied_nodes += 1;
        represented_trees = represented_trees.saturating_add(node.represented_trees);

        let root = node.root(node_span_m);
        let owner = world_tile(tile.world_origin, root);
        let palette = sample_canopy_palette(node, tile.season, owner.x, owner.y);

        let dormant_scale = if tile.season == Season::Winter && node.conifer_share_01 < 0.55 {
            0.80
        } else {
            1.0
        };
        let density_scale = if node.represented_trees == 1 {
            1.
        } else {
            0.78 + 0.26 * node.crown_density_01.clamp(0.0, 1.0)
        };
        let crown_h = (node.mean_canopy_height_m * dormant_scale * density_scale).clamp(3.8, 28.0);
        let skirt_penetration =
            CANOPY_SKIRT_DEPTH_M + node.slope_drop_m.clamp(0.0, node_span_m * 0.65);
        let skirt_y = node.ground_y_m - skirt_penetration;

        let radius = node_span_m * (0.65 * node.crown_density_01.sqrt()).clamp(0.15, 0.63);
        let crown = crown::Crown {
            base: Vec3::new(root.x, node.ground_y_m, root.y),
            skirt: skirt_y,
            height: crown_h,
            radius,
            conifer: node.conifer_share_01 >= 0.55,
            colors: palette,
            hash: node.variation_hash,
        };
        crown.emit(
            batch,
            uv,
            quality_tier == ForestProxyQualityTier::CanopyRelief2D,
        );
    }

    let vertices_emitted = batch.positions.len().saturating_sub(v_before) as u32;
    let indices_emitted = batch.indices.len().saturating_sub(i_before) as u32;
    let estimated_vram_bytes =
        estimate_forest_tile_vram_bytes(vertices_emitted, indices_emitted, occupied_nodes);

    ForestAggregateEmitStats {
        mip_level: clamped_mip,
        quality_tier,
        occupied_nodes,
        represented_trees,
        vertices_emitted,
        indices_emitted,
        estimated_vram_bytes,
    }
}

/// Builds a standalone Bevy [`Mesh`] for one [`ForestVoxelAggregateTile`] at `(mip_level, quality_tier)`.
pub fn build_forest_aggregate_mesh(
    tile: &ForestVoxelAggregateTile,
    mip_level: u8,
    quality_tier: ForestProxyQualityTier,
) -> (Option<Mesh>, ForestAggregateEmitStats) {
    let mut batch = Batch::default();
    let mut uv = CoverMap::default();
    let mut stats =
        emit_forest_voxel_aggregate_into_batch(&mut batch, &mut uv, tile, mip_level, quality_tier);
    let mesh = (!batch.indices.is_empty()).then(|| uv.finish(batch));
    if let Some(mesh) = &mesh {
        stats.estimated_vram_bytes =
            packed_forest_bytes(mesh, stats.vertices_emitted, stats.indices_emitted);
    }
    (mesh, stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly_view::distant_lod::{RING2_CELL_M, RING3_CELL_M};
    use bevy::mesh::{Indices, VertexAttributeValues};

    fn make_dense_test_tile(
        world_origin: Point,
        cell_span_m: i32,
        season: Season,
        conifer_share: f32,
    ) -> ForestVoxelAggregateTile {
        ForestVoxelAggregateTile::from_base_sampler(world_origin, cell_span_m, season, |gx, gz| {
            let h = hash_coords_u32(
                0xC410_20F1,
                world_origin.x + gx as i32 * 7,
                world_origin.y + gz as i32 * 11,
            );
            let hill_y = 120.0 + (gx as f32) * 0.9 + (gz as f32) * 0.6;
            ForestBaseVoxelInput {
                occupied: true,
                ground_y_m: hill_y,
                slope_drop_m: 1.25,
                slope_01: 0.24,
                mean_canopy_height_m: 12.0 + hash_unit_01(h, 0) * 6.0,
                conifer_share_01: conifer_share,
                crown_density_01: 0.78 + hash_unit_01(h, 8) * 0.18,
                moisture_01: 0.65,
                variation_hash: h,
                stem_offset_m: None,
            }
        })
    }

    #[test]
    fn isolated_pasture_tree_does_not_slide_to_a_coarser_cell_center() {
        let root = Vec2::new(2.79, -2.79);
        for x in 0..4 {
            for z in 0..4 {
                let tile = ForestVoxelAggregateTile::from_base_sampler(
                    Point::new(-96, 0),
                    96,
                    Season::Spring,
                    |gx, gz| ForestBaseVoxelInput {
                        occupied: gx == x && gz == z,
                        stem_offset_m: Some(root),
                        mean_canopy_height_m: 6.5,
                        crown_density_01: 0.38,
                        ..Default::default()
                    },
                );
                let expected = (Vec2::new(x as f32, z as f32) + Vec2::splat(0.5)) * 6. + root;
                for mip in 0..=2 {
                    let width = 96. / grid_dim_for_mip(mip) as f32;
                    let mut nodes = tile.level(mip).iter().filter(|n| n.occupied);
                    let node = nodes.next().expect("one live canopy");
                    assert_eq!(node.represented_trees, 1);
                    assert!(nodes.next().is_none());
                    let center =
                        Vec2::new(f32::from(node.gx), f32::from(node.gz)) + Vec2::splat(0.5);
                    let actual = (center + node.offset) * width;
                    assert!(
                        actual.distance(expected) < 0.001,
                        "mip {mip} {actual:?} != {expected:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn screen_footprint_eviction_is_monotonic_and_separates_ring1_from_ring2_ring3() {
        let fov_y = 60.0_f32.to_radians();
        let viewport_h = 1080.0_f32;
        let crown_d = 6.0_f32;
        let distances = [10.0_f32, 20.0, 35.0, 50.0, 64.0, 120.0, 384.0, 1_500.0];

        // Strictly decreasing projected pixel diameter as distance increases.
        for pair in distances.windows(2) {
            let px_near = projected_tree_footprint_px(pair[0], crown_d, fov_y, viewport_h);
            let px_far = projected_tree_footprint_px(pair[1], crown_d, fov_y, viewport_h);
            assert!(
                px_near.is_finite() && px_far.is_finite() && px_near > px_far && px_far > 0.0,
                "expected strict monotonic decrease: d={} ({px_near}px) > d={} ({px_far}px)",
                pair[0],
                pair[1]
            );
        }

        // Ring-1 (< 60 m with > 12 px projected crown) stays individually instanced.
        for d in [12.0_f32, 25.0, 48.0, 55.0] {
            assert!(
                !should_evict_instances_to_aggregate(
                    d,
                    crown_d,
                    fov_y,
                    viewport_h,
                    DEFAULT_INSTANCE_EVICT_PX_THRESHOLD,
                ),
                "Ring-1 tree at {d} m should stay instanced"
            );
        }

        // Ring-2/3 (>= 60 m) always evicts individual GPU instances to aggregate proxy tiles.
        for d in [60.0_f32, 64.0, 180.0, 500.0, 2_000.0] {
            assert!(
                should_evict_instances_to_aggregate(
                    d,
                    crown_d,
                    fov_y,
                    viewport_h,
                    DEFAULT_INSTANCE_EVICT_PX_THRESHOLD,
                ),
                "Ring-2/3 tree at {d} m must evict to aggregate proxy"
            );
        }

        // Even inside 60 m, a tiny sapling whose projected screen diameter <= 12 px evicts cleanly.
        assert!(should_evict_instances_to_aggregate(
            50.0,
            0.5,
            fov_y,
            viewport_h,
            DEFAULT_INSTANCE_EVICT_PX_THRESHOLD,
        ));
    }

    #[test]
    fn three_level_mip_hierarchy_conserves_represented_trees_and_weighted_attributes() {
        // Mixed occupancy & mixed species grid (checkerboard clearings + conifer/broadleaf halves).
        let tile = ForestVoxelAggregateTile::from_base_sampler(
            Point::new(384, -384),
            RING3_CELL_M,
            Season::Autumn,
            |gx, gz| {
                let occupied = !((gx + gz) % 5 == 0);
                let conifer = if gx < 8 { 0.85 } else { 0.20 };
                let h = hash_coords_u32(42, gx as i32, gz as i32);
                ForestBaseVoxelInput {
                    occupied,
                    ground_y_m: 40.0 + gx as f32 * 0.5,
                    slope_drop_m: 0.4,
                    slope_01: 0.15,
                    mean_canopy_height_m: 10.0 + (gz as f32) * 0.5,
                    conifer_share_01: conifer,
                    crown_density_01: 0.60 + (gx as f32) * 0.02,
                    moisture_01: 0.55,
                    variation_hash: h,
                    stem_offset_m: None,
                }
            },
        );

        assert_eq!(tile.level(0).len(), 256);
        assert_eq!(tile.level(1).len(), 64);
        assert_eq!(tile.level(2).len(), 16);

        let sum0 = tile.represented_trees_at_mip(0);
        let sum1 = tile.represented_trees_at_mip(1);
        let sum2 = tile.represented_trees_at_mip(2);
        assert!(sum0 > 0);
        assert_eq!(sum0, tile.total_represented_trees);
        assert_eq!(
            sum0, sum1,
            "L0 -> L1 mip merge must conserve represented_trees"
        );
        assert_eq!(
            sum1, sum2,
            "L1 -> L2 mip merge must conserve represented_trees"
        );

        let weighted_mean = |mip: u8, f: fn(&ForestVoxelNode) -> f32| -> f32 {
            let num: f32 = tile
                .level(mip)
                .iter()
                .map(|n| f(n) * n.represented_trees as f32)
                .sum();
            num / sum0 as f32
        };
        let h0 = weighted_mean(0, |n| n.mean_canopy_height_m);
        let h1 = weighted_mean(1, |n| n.mean_canopy_height_m);
        let h2 = weighted_mean(2, |n| n.mean_canopy_height_m);
        assert!((h0 - h1).abs() < 1e-3 && (h1 - h2).abs() < 1e-3);

        let c0 = weighted_mean(0, |n| n.conifer_share_01);
        let c1 = weighted_mean(1, |n| n.conifer_share_01);
        let c2 = weighted_mean(2, |n| n.conifer_share_01);
        assert!((c0 - c1).abs() < 1e-3 && (c1 - c2).abs() < 1e-3);
    }

    #[test]
    fn dense_stand_projection_uses_emitted_geometry_and_respects_tile_eviction() {
        // 102 Ring-3 tiles (384 m × 384 m = 0.147456 km² each) = 15.0405 km² forested region!
        let mut arena = ForestAggregateArena::default();
        assert_eq!(
            arena.max_resident_tiles(),
            DEFAULT_MAX_RESIDENT_FOREST_TILES
        );
        assert_eq!(arena.vram_budget_bytes(), DEFAULT_FOREST_VRAM_BUDGET_BYTES);

        // Measure one dense tile and replicate its summary by area. This estimates
        // population and storage. A draw count requires a renderer trace.
        let template_tile =
            make_dense_test_tile(Point::new(0, 0), RING3_CELL_M, Season::Summer, 0.72);
        let mut scratch_batch = Batch::default();
        let template_stats = emit_forest_voxel_aggregate_into_batch(
            &mut scratch_batch,
            &mut CoverMap::default(),
            &template_tile,
            1,
            ForestProxyQualityTier::VoxelCluster3D,
        );
        let template_summary = template_tile.summary_from_emit(template_stats);
        assert!(template_summary.represented_trees >= 100_000);
        assert!(template_summary.vram_bytes > 0);

        for i in 0..102_i32 {
            let cell = Point::new(i % 16, i / 16);
            let mut summary = template_summary;
            summary.world_origin = Point::new(cell.x * RING3_CELL_M, cell.y * RING3_CELL_M);
            let evicted = arena.insert_or_touch(ForestAggregateTileId { ring: 3, cell }, summary);
            assert!(evicted.is_empty());
        }

        let t15 = arena.telemetry();
        assert!(
            t15.area_km2_covered >= 15.0,
            "102 Ring-3 tiles must cover >= 15.0 km², got {:.3} km²",
            t15.area_km2_covered
        );
        assert!(
            t15.represented_trees_total >= 10_000_000,
            "dense template should model >= 10,000,000 stem equivalents, got {}",
            t15.represented_trees_total
        );
        assert_eq!(t15.resident_tiles, 102);
        assert!(t15.resident_tiles < DEFAULT_MAX_RESIDENT_FOREST_TILES);
        assert_eq!(
            t15.occupied_nodes,
            (102 * FOREST_TILE_GRID_L1.pow(2)) as u64
        );
        assert_eq!(
            scratch_batch.indices.len() / 3,
            max_terrain_forest_triangles(FOREST_TILE_GRID_L1)
        );
        assert_eq!(t15.vram_bytes, 102 * template_summary.vram_bytes);
        assert!(t15.vram_bytes + SHARED_SILHOUETTE_BYTES <= t15.vram_budget_bytes);

        // Now touch tile (0, 0) so it becomes hot, and stream up to 320 tiles total ->
        // strictly bounded at <= 256 resident tiles with 64 clean deterministic LRU evictions!
        let hot_tile = ForestAggregateTileId {
            ring: 3,
            cell: Point::new(0, 0),
        };
        assert!(arena.touch(hot_tile));
        let oldest_untouched = ForestAggregateTileId {
            ring: 3,
            cell: Point::new(1, 0),
        };

        for i in 102..320_i32 {
            let cell = Point::new(i % 16, i / 16);
            let mut summary = template_summary;
            summary.world_origin = Point::new(cell.x * RING3_CELL_M, cell.y * RING3_CELL_M);
            let _ = arena.insert_or_touch(ForestAggregateTileId { ring: 3, cell }, summary);
        }

        let t320 = arena.telemetry();
        assert_eq!(t320.resident_tiles, DEFAULT_MAX_RESIDENT_FOREST_TILES);
        assert_eq!(t320.evicted_tiles_total, 64);
        assert!(t320.represented_trees_total >= 10_000_000);
        assert_eq!(
            t320.occupied_nodes,
            t320.resident_tiles as u64 * u64::from(template_summary.occupied_nodes)
        );
        assert!(t320.vram_bytes <= t320.vram_budget_bytes);
        assert!(
            arena.contains(hot_tile),
            "recently touched tile must survive LRU eviction"
        );
        assert!(
            !arena.contains(oldest_untouched),
            "oldest untouched tile must be evicted first"
        );

        // Verify strict VRAM-budget-driven eviction with a tight 1 MiB ceiling.
        let tight_budget = 1024 * 1024;
        let mut tight_arena = ForestAggregateArena::new(256, tight_budget);
        for i in 0..32_i32 {
            let cell = Point::new(i, 0);
            let _ = tight_arena
                .insert_or_touch(ForestAggregateTileId { ring: 3, cell }, template_summary);
            let tt = tight_arena.telemetry();
            assert!(
                tt.vram_bytes <= tight_budget,
                "tight VRAM ceiling violated: {} > {tight_budget}",
                tt.vram_bytes
            );
        }
        assert!(tight_arena.telemetry().evicted_tiles_total > 0);
    }

    #[test]
    fn a_small_crown_pays_for_the_index_width_of_its_finished_tile() {
        for (vertices, width) in [(65_535, 2), (65_536, 4)] {
            let mut batch = Batch::default();
            batch.positions.resize(vertices, [0., 0., 0.]);
            batch.colors.resize(vertices, [0.5; 4]);
            batch.normals.resize(vertices, [0., 0.6, -0.8]);
            let i = vertices as u32 - 1;
            batch.indices.extend([i - 2, i - 1, i]);
            let mesh = CoverMap::default().finish(batch);
            let mut summary = ForestAggregateTileSummary {
                vertex_count: 3,
                index_count: 3,
                ..default()
            };
            summary.account_mesh(&mesh);
            assert_eq!(
                summary.payload_bytes(),
                3 * (FOREST_VERTEX_STRIDE_BYTES + width)
            );
            assert!(
                mesh.indices()
                    .expect("indices")
                    .iter()
                    .eq(vertices - 3..vertices)
            );
            let Some(VertexAttributeValues::Snorm16x2(n)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
            else {
                panic!("normals")
            };
            assert!(CoverMap::decode_normal(n[0]).distance(Vec3::new(0., 0.6, -0.8)) < 0.0001);
        }
    }

    #[test]
    fn voxel_cluster_3d_vs_canopy_relief_2d_emits_valid_grounded_geometry_and_seasonal_palettes() {
        let validate_mesh = |mesh: &Mesh, relief: bool| -> (usize, f32, [f32; 3]) {
            let Some(VertexAttributeValues::Float32x3(pos)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("missing positions");
            };
            let Some(VertexAttributeValues::Snorm16x2(nrm)) =
                mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
            else {
                panic!("missing normals");
            };
            let Some(VertexAttributeValues::Unorm8x4(col)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("missing colors");
            };
            let Some(Indices::U16(idx)) = mesh.indices() else {
                panic!("missing compact indices");
            };
            assert!(!pos.is_empty());
            assert_eq!(pos.len(), nrm.len());
            assert_eq!(pos.len(), col.len());
            assert_eq!(mesh.get_vertex_size() as usize, FOREST_VERTEX_STRIDE_BYTES);
            assert_eq!(
                mesh.attribute(Mesh::ATTRIBUTE_UV_0)
                    .expect("leaf atlas")
                    .len(),
                pos.len()
            );
            assert!(!idx.is_empty() && idx.len().is_multiple_of(3));
            for &i in idx {
                assert!((i as usize) < pos.len(), "index out of bounds");
            }
            let mut min_y = f32::INFINITY;
            let mut rgb_sum = [0.0_f64; 3];
            for ((p, n), c) in pos.iter().zip(nrm.iter()).zip(col.iter()) {
                assert!(p.iter().all(|v| v.is_finite()), "NaN/inf vertex: {p:?}");
                assert!(
                    CoverMap::decode_normal(*n).is_normalized(),
                    "invalid normal: {n:?}"
                );
                assert!(c[3] < 112, "crown routed through terrain shader");
                assert_eq!(
                    c[3] == 0,
                    relief,
                    "only a stand-alone roof skips edge thinning"
                );
                min_y = min_y.min(p[1]);
                rgb_sum[0] += f64::from(c[0]);
                rgb_sum[1] += f64::from(c[1]);
                rgb_sum[2] += f64::from(c[2]);
            }
            let inv = 1.0 / (255.0 * pos.len() as f64);
            (
                idx.len() / 3,
                min_y,
                [
                    (rgb_sum[0] * inv) as f32,
                    (rgb_sum[1] * inv) as f32,
                    (rgb_sum[2] * inv) as f32,
                ],
            )
        };

        // Compare VoxelCluster3D vs CanopyRelief2D on both conifer and broadleaf tiles.
        for conifer_share in [0.85_f32, 0.20_f32] {
            let tile = make_dense_test_tile(
                Point::new(0, 0),
                RING2_CELL_M,
                Season::Summer,
                conifer_share,
            );
            let (mesh_3d, stats_3d) =
                build_forest_aggregate_mesh(&tile, 0, ForestProxyQualityTier::VoxelCluster3D);
            let (mesh_2d, stats_2d) =
                build_forest_aggregate_mesh(&tile, 0, ForestProxyQualityTier::CanopyRelief2D);

            let full = mesh_3d.as_ref().expect("3D mesh");
            let (tris_3d, min_y_3d, _) = validate_mesh(full, false);
            let Some(VertexAttributeValues::Float32x3(vertices)) =
                full.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                unreachable!()
            };
            for tree in vertices.chunks_exact(crown::MAX_VERTICES) {
                let [root, tip] = [tree[0][1], tree[1][1]];
                for v in &tree[8..] {
                    assert!(
                        v[1] > root && v[1] < tip,
                        "overhead layer obscures branch silhouette"
                    );
                }
            }
            let (tris_2d, min_y_2d, _) = validate_mesh(mesh_2d.as_ref().expect("2D mesh"), true);

            assert!(tris_3d > 0 && tris_2d > 0);
            assert!(
                tris_3d >= tris_2d * 4,
                "CanopyRelief2D ({tris_2d} tris) must be >= 4x lighter than VoxelCluster3D ({tris_3d} tris)"
            );
            assert_eq!(stats_3d.represented_trees, stats_2d.represented_trees);
            assert!(stats_2d.estimated_vram_bytes < stats_3d.estimated_vram_bytes);
            // Grounded understory skirt penetrates >= 0.65 m below lowest ground height (120.0 m).
            assert!(
                min_y_3d <= 120.0 - CANOPY_SKIRT_DEPTH_M + 1e-3,
                "3D skirt min_y {min_y_3d} must ground below terrain"
            );
            assert!(
                min_y_2d <= 120.0 - CANOPY_SKIRT_DEPTH_M + 1e-3,
                "2D skirt min_y {min_y_2d} must ground below terrain"
            );
        }

        let palette = |season, conifer_share| {
            let tile = make_dense_test_tile(Point::new(0, 0), RING3_CELL_M, season, conifer_share);
            let (mesh, _) =
                build_forest_aggregate_mesh(&tile, 1, ForestProxyQualityTier::VoxelCluster3D);
            validate_mesh(&mesh.expect("seasonal canopy"), false).2
        };
        let summer_rgb = palette(Season::Summer, 0.15);
        let autumn_rgb = palette(Season::Autumn, 0.15);
        let summer_c_rgb = palette(Season::Summer, 0.88);
        let winter_c_rgb = palette(Season::Winter, 0.88);

        assert!(
            autumn_rgb[0] > summer_rgb[0] * 1.4,
            "Autumn broadleaf canopy should shift warmer/golden-rust (autumn R={:.3} vs summer R={:.3})",
            autumn_rgb[0],
            summer_rgb[0]
        );
        assert!(
            winter_c_rgb[2] > summer_c_rgb[2] * 1.4,
            "Winter frosted conifer canopy should show cool frosted sage/snow lift (winter B={:.3} vs summer B={:.3})",
            winter_c_rgb[2],
            summer_c_rgb[2]
        );
    }

    #[test]
    fn forest_aggregate_understory_and_canopy_preserve_sunlit_luminance_floor() {
        // Guard against Wave 18 D-L2 regression where dark sRGB understory vertices converted
        // to linear luminance ~0.004 (#000000), painting a pitch-black wall behind Ring-1 trunks.
        for season in [
            Season::Spring,
            Season::Summer,
            Season::Autumn,
            Season::Winter,
        ] {
            for conifer_share in [0.15_f32, 0.55_f32, 0.90_f32] {
                let tile =
                    make_dense_test_tile(Point::new(0, 0), RING2_CELL_M, season, conifer_share);
                for tier in [
                    ForestProxyQualityTier::VoxelCluster3D,
                    ForestProxyQualityTier::CanopyRelief2D,
                ] {
                    let (mesh, _) = build_forest_aggregate_mesh(&tile, 0, tier);
                    let mesh = mesh.expect("dense forest tile mesh");
                    let Some(VertexAttributeValues::Unorm8x4(cols)) =
                        mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                    else {
                        panic!("missing vertex colors");
                    };
                    let Some(VertexAttributeValues::Snorm16x2(nrms)) =
                        mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
                    else {
                        panic!("missing vertex normals");
                    };
                    let min_luma = cols
                        .iter()
                        .map(|c| {
                            (0.2126 * f32::from(c[0])
                                + 0.7152 * f32::from(c[1])
                                + 0.0722 * f32::from(c[2]))
                                / 255.0
                        })
                        .fold(f32::INFINITY, f32::min);
                    let min_ny = nrms
                        .iter()
                        .map(|&n| CoverMap::decode_normal(n).y)
                        .fold(f32::INFINITY, f32::min);
                    assert!(
                        min_luma >= 0.015,
                        "season={season:?} conifer={conifer_share} tier={tier:?} linear vertex luma {min_luma:.4} fell below 0.015 sunlit understory floor"
                    );
                    assert!(
                        min_ny >= 0.35,
                        "season={season:?} conifer={conifer_share} tier={tier:?} bent canopy normal.y {min_ny:.3} must face upward sky hemisphere (>= 0.35) to prevent #000000 black skirt walls"
                    );
                }
            }
        }
    }
}
