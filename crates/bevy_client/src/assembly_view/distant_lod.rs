//! P3.7 Distant terrain clipmap / LOD rings beyond the 120 m (`5x5`) full streaming window.
//!
//! - **Ring 2:** `96 m` simplified terrain + road ribbons + building massing out to `>= 500 m`.
//! - **Ring 3:** `384 m` DEM (`height_cm`) + water + forest canopy massing out to `>= 1.5 km`.
//!
//! All macro-cell vertices are evaluated on world-signed `i32` coordinates with `i32` origin
//! subtraction before `f32` conversion, snapped along Ring 2 ↔ Ring 3 shared borders, and built
//! asynchronously on `AsyncComputeTaskPool` within strict R3 in-flight and commit budgets.
#![warn(clippy::unwrap_used)]

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bevy::camera::primitives::Aabb;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, futures_lite::future};
use rustc_hash::{FxHashMap, FxHashSet};
use sandbox_world::{Sandbox, WorldSource};
use worldgen::geom::bounds;
use worldgen::region::LandUse;
use worldgen::regional::RegionalWorld;
use worldgen::{BuildingKind, CHUNK_SIZE, ChunkCoord, Point, Terrain};

use super::{Batch, Tint, color, ground, subway, visual_sample};
use crate::{Expedition, SimSet, streaming::StreamingState};

pub const RING2_CELL_M: i32 = CHUNK_SIZE * 4; // 96 m
pub const RING3_CELL_M: i32 = RING2_CELL_M * 4; // 384 m
pub const RING2_OUTER_RADIUS_M: i32 = 500;
/// `v39` Seamless Open-World Horizon: Ring 3 extends `>= 2.6 km` radius (`> 6.1 km` diameter!)
/// around the viewer so wide panoramas never expose a small square map-box cutoff!
pub const RING3_OUTER_RADIUS_M: i32 = 2_600;
pub const MAX_INFLIGHT_LOD_TASKS: usize = 12;
pub const MAX_LOD_COMMITS_PER_FRAME: usize = 10;
pub const LOD_COMMIT_BUDGET: Duration = Duration::from_micros(600);
/// Hysteresis deadband (metres) beyond `RING3_CELL_M / 2` (`192 m`) before shifting the
/// Ring 2 / Ring 3 macro-grid anchor (`240 m` switch threshold; preserves `>= 528 m` Ring 2
/// reach and `>= 2,832 m` Ring 3 reach while eliminating boundary oscillation flicker).
pub const DISTANT_LOD_HYSTERESIS_M: i32 = CHUNK_SIZE * 2;
/// Extra Ring-3 outer retention band (in Ring-3 macro-cells) kept resident before despawning.
pub const DISTANT_LOD_UNLOAD_MARGIN_CELLS: i32 = 1;

const RING2_SUBDIV: usize = 8; // 12 m step inside 96 m cell
const RING3_SUBDIV: usize = 8; // 48 m step inside 384 m cell
const TERRAIN_Y_BIAS: f32 = -0.16;
const ROAD_Y_BIAS: f32 = -0.09;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LodRing {
    Ring2,
    Ring3,
}

impl LodRing {
    pub const fn cell_size_m(self) -> i32 {
        match self {
            Self::Ring2 => RING2_CELL_M,
            Self::Ring3 => RING3_CELL_M,
        }
    }

    pub const fn step_m(self) -> i32 {
        match self {
            Self::Ring2 => RING2_CELL_M / RING2_SUBDIV as i32,
            Self::Ring3 => RING3_CELL_M / RING3_SUBDIV as i32,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DistantCellKey {
    pub ring: LodRing,
    pub cell: Point,
    /// Bitmask of Ring 2 outer edges touching Ring 3 (`N=1, E=2, S=4, W=8`).
    pub border_mask: u8,
    pub request_epoch: u64,
}

impl DistantCellKey {
    pub const fn world_origin(self) -> Point {
        let size = self.ring.cell_size_m();
        Point::new(
            self.cell.x.saturating_mul(size),
            self.cell.y.saturating_mul(size),
        )
    }
}

/// Returns `(min, max)` world-metre bounds of the given Ring 2 or Ring 3 macro-cell.
pub const fn cell_world_bounds(ring: LodRing, cell: Point) -> (Point, Point) {
    let size = ring.cell_size_m();
    let min = Point::new(cell.x.saturating_mul(size), cell.y.saturating_mul(size));
    let max = Point::new(min.x.saturating_add(size), min.y.saturating_add(size));
    (min, max)
}

#[derive(Clone, Debug)]
pub struct BuiltDistantCell {
    pub key: DistantCellKey,
    pub world_origin: Point,
    pub mesh: Option<Mesh>,
    pub building_mesh: Option<Mesh>,
    pub bounds: Option<Aabb>,
    pub vertex_count: usize,
    pub triangle_count: usize,
}

#[derive(Resource, Default)]
pub struct DistantLodState {
    request_epoch: u64,
    last_restore_epoch: u64,
    fast_travel_resets: u64,
    active_town_index: Option<u8>,
    active_ring3_draw_calls: usize,
    anchor_c3: Option<Point>,
    last_player_cell: Option<Point>,
    last_render_origin: Option<Point>,
    last_resident_sig: u64,
    desired: FxHashMap<(LodRing, Point), u8>,
    spawned: FxHashMap<(LodRing, Point), (DistantCellKey, Entity)>,
    inflight: FxHashMap<DistantCellKey, Task<BuiltDistantCell>>,
    ready: VecDeque<BuiltDistantCell>,
    root: Option<Entity>,
    material: Option<Handle<StandardMaterial>>,
    #[allow(dead_code)]
    fallback_world_key: Option<(u64, u32)>,
    #[allow(dead_code)]
    fallback_world_task: Option<Task<Option<Arc<Sandbox>>>>,
    #[allow(dead_code)]
    fallback_world: Option<Arc<Sandbox>>,
    dropped_stale_tasks: u64,
    total_committed_cells: u64,
    evictions: u64,
}

impl DistantLodState {
    pub fn set_async_world(&mut self, world: Arc<Sandbox>) {
        self.fallback_world_key = Some((world.seed(), world.generation_version()));
        self.fallback_world = Some(world);
        self.fallback_world_task = None;
    }

    pub fn inflight_len(&self) -> usize {
        self.inflight.len()
    }

    pub fn spawned_len(&self) -> usize {
        self.spawned.len()
    }

    pub fn ready_len(&self) -> usize {
        self.ready.len()
    }

    pub fn dropped_stale_tasks(&self) -> u64 {
        self.dropped_stale_tasks
    }

    pub fn total_committed_cells(&self) -> u64 {
        self.total_committed_cells
    }

    pub fn evictions(&self) -> u64 {
        self.evictions
    }

    pub fn anchor_c3(&self) -> Option<Point> {
        self.anchor_c3
    }

    pub fn fast_travel_resets(&self) -> u64 {
        self.fast_travel_resets
    }

    pub fn active_town_index(&self) -> Option<u8> {
        self.active_town_index
    }

    pub fn active_ring3_draw_calls(&self) -> usize {
        self.active_ring3_draw_calls
    }

    pub fn spawned_keys(&self) -> impl Iterator<Item = DistantCellKey> + '_ {
        self.spawned.values().map(|(k, _)| *k)
    }

    pub fn advance_epoch(&mut self, commands: &mut Commands, epoch: u64) {
        self.request_epoch = epoch;
        self.anchor_c3 = None;
        self.last_player_cell = None;
        self.desired.clear();
        self.inflight.clear();
        self.ready.clear();
        for (_, (_, entity)) in self.spawned.drain() {
            commands.entity(entity).try_despawn();
        }
    }

    /// Returns `true` when an already-spawned distant-LOD cell should remain resident
    /// (either actively desired or inside the outer Ring-3 unload hysteresis margin,
    /// never overlapping Ring 2).
    pub fn should_retain_spawned_cell(&self, ring: LodRing, cell: Point) -> bool {
        if self.desired.contains_key(&(ring, cell)) {
            return true;
        }
        if ring != LodRing::Ring3 {
            return false;
        }
        let Some(anchor) = self.anchor_c3 else {
            return false;
        };
        let r2_min_x = anchor.x - 2;
        let r2_max_x = anchor.x + 2;
        let r2_min_z = anchor.y - 2;
        let r2_max_z = anchor.y + 2;
        if (r2_min_x..r2_max_x).contains(&cell.x) && (r2_min_z..r2_max_z).contains(&cell.y) {
            return false;
        }
        let r3_min_x = anchor.x - 8 - DISTANT_LOD_UNLOAD_MARGIN_CELLS;
        let r3_max_x = anchor.x + 8 + DISTANT_LOD_UNLOAD_MARGIN_CELLS;
        let r3_min_z = anchor.y - 8 - DISTANT_LOD_UNLOAD_MARGIN_CELLS;
        let r3_max_z = anchor.y + 8 + DISTANT_LOD_UNLOAD_MARGIN_CELLS;
        (r3_min_x..r3_max_x).contains(&cell.x) && (r3_min_z..r3_max_z).contains(&cell.y)
    }

    /// Update the Ring 2 / Ring 3 macro-grid anchor and `desired` table using hysteresis around
    /// `self.anchor_c3`. Returns spawned cell IDs that exited the retention band (empty whenever
    /// the player remains inside the anchor hysteresis deadband).
    pub fn update_desired_with_hysteresis(&mut self, player: Point) -> Vec<(LodRing, Point)> {
        let next_anchor = distant_lod_anchor(player, self.anchor_c3);
        if self.anchor_c3 == Some(next_anchor) && !self.desired.is_empty() {
            return Vec::new();
        }
        self.anchor_c3 = Some(next_anchor);
        let next_cells = desired_ring_cells_for_anchor(next_anchor);
        self.desired.clear();
        for &(ring, cell, border_mask) in &next_cells {
            self.desired.insert((ring, cell), border_mask);
        }
        self.spawned
            .keys()
            .copied()
            .filter(|&(ring, cell)| !self.should_retain_spawned_cell(ring, cell))
            .collect()
    }

    /// Bounded async task launcher (capped at `MAX_INFLIGHT_LOD_TASKS`), exposed for unit/integration tests.
    pub fn try_spawn_cell_future(
        &mut self,
        key: DistantCellKey,
        task: Task<BuiltDistantCell>,
    ) -> bool {
        if self.inflight.len() >= crate::streaming::worker_queue_limit(MAX_INFLIGHT_LOD_TASKS)
            || self.inflight.contains_key(&key)
        {
            return false;
        }
        self.desired.insert((key.ring, key.cell), key.border_mask);
        self.inflight.insert(key, task);
        true
    }

    /// Poll completed `AsyncComputeTaskPool` Ring 2/3 tasks and drain up to `MAX_LOD_COMMITS_PER_FRAME`
    /// within `LOD_COMMIT_BUDGET`, discarding stale/epoch-mismatched results.
    pub fn poll_completed(&mut self, started: Instant) -> Vec<BuiltDistantCell> {
        let mut completed = Vec::new();
        let mut stale = Vec::new();
        for (&key, task) in &mut self.inflight {
            if let Some(built) = block_on(future::poll_once(task)) {
                let is_desired = self
                    .desired
                    .get(&(key.ring, key.cell))
                    .is_some_and(|&mask| mask == key.border_mask);
                if key.request_epoch == self.request_epoch && is_desired {
                    completed.push((key, built));
                } else {
                    stale.push(key);
                    self.dropped_stale_tasks = self.dropped_stale_tasks.saturating_add(1);
                }
            }
        }
        for key in stale {
            self.inflight.remove(&key);
        }
        for (key, built) in completed {
            self.inflight.remove(&key);
            self.ready.push_back(built);
        }

        let mut committed = Vec::new();
        while committed.len() < MAX_LOD_COMMITS_PER_FRAME {
            if !committed.is_empty() && started.elapsed() >= LOD_COMMIT_BUDGET {
                break;
            }
            let Some(next) = self.ready.pop_front() else {
                break;
            };
            let is_desired = self
                .desired
                .get(&(next.key.ring, next.key.cell))
                .is_some_and(|&mask| mask == next.key.border_mask);
            if next.key.request_epoch != self.request_epoch || !is_desired {
                self.dropped_stale_tasks = self.dropped_stale_tasks.saturating_add(1);
                continue;
            }
            self.total_committed_cells = self.total_committed_cells.saturating_add(1);
            committed.push(next);
        }
        committed
    }
}

pub(crate) struct DistantLodPlugin;

impl Plugin for DistantLodPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DistantLodState>().add_systems(
            Update,
            sync_distant_lod
                .in_set(SimSet::Stream)
                .after(crate::streaming::stream_view)
                .run_if(resource_exists::<Expedition>)
                .run_if(crate::native_movie::fixed::gameplay_step),
        );
    }
}

/// Compute the Ring-3 macro-grid anchor `(c3x, c3z)` with an explicit
/// `DISTANT_LOD_HYSTERESIS_M` deadband around `prev_anchor` so oscillating across chunk,
/// Ring-2, or Ring-3 boundaries never thrashes distant-LOD cells.
pub fn distant_lod_anchor(player: Point, prev_anchor: Option<Point>) -> Point {
    let half3 = i64::from(RING3_CELL_M / 2);
    let cell3 = i64::from(RING3_CELL_M);
    let limit = half3 + i64::from(DISTANT_LOD_HYSTERESIS_M);
    let snap = |coord: i32| (i64::from(coord) + half3).div_euclid(cell3) as i32;
    match prev_anchor {
        None => Point::new(snap(player.x), snap(player.y)),
        Some(prev) => {
            let ax = i64::from(prev.x) * cell3;
            let az = i64::from(prev.y) * cell3;
            let cx = if (i64::from(player.x) - ax).abs() <= limit {
                prev.x
            } else {
                snap(player.x)
            };
            let cz = if (i64::from(player.y) - az).abs() <= limit {
                prev.y
            } else {
                snap(player.y)
            };
            Point::new(cx, cz)
        }
    }
}

/// Compute the deterministic Ring 2 (`96 m`, `>= 500 m` radius) and Ring 3 (`384 m`, `>= 1.5 km`
/// radius) macro-cell grid for an explicit Ring-3 anchor `anchor` so Ring 2 ↔ Ring 3 edges share
/// exact corner coordinates with zero T-junction gaps.
pub fn desired_ring_cells_for_anchor(anchor: Point) -> Vec<(LodRing, Point, u8)> {
    let c3x = anchor.x;
    let c3z = anchor.y;

    let r2_min_x3 = c3x - 2;
    let r2_max_x3 = c3x + 2; // exclusive, spans >= 576 m from anchor in all directions
    let r2_min_z3 = c3z - 2;
    let r2_max_z3 = c3z + 2;

    let r3_min_x3 = c3x - 8;
    let r3_max_x3 = c3x + 8; // exclusive, spans >= 2,880 m (> 6.14 km full horizon diameter!)
    let r3_min_z3 = c3z - 8;
    let r3_max_z3 = c3z + 8;

    let r2_min_x = r2_min_x3 * 4;
    let r2_max_x = r2_max_x3 * 4;
    let r2_min_z = r2_min_z3 * 4;
    let r2_max_z = r2_max_z3 * 4;

    let mut out = Vec::with_capacity(256 + 240);
    for mz in r2_min_z..r2_max_z {
        for mx in r2_min_x..r2_max_x {
            let mut border_mask = 0u8;
            if mz == r2_min_z {
                border_mask |= 1 << 0; // North
            }
            if mx == r2_max_x - 1 {
                border_mask |= 1 << 1; // East
            }
            if mz == r2_max_z - 1 {
                border_mask |= 1 << 2; // South
            }
            if mx == r2_min_x {
                border_mask |= 1 << 3; // West
            }
            out.push((LodRing::Ring2, Point::new(mx, mz), border_mask));
        }
    }

    for nz in r3_min_z3..r3_max_z3 {
        for nx in r3_min_x3..r3_max_x3 {
            if (r2_min_x3..r2_max_x3).contains(&nx) && (r2_min_z3..r2_max_z3).contains(&nz) {
                continue;
            }
            out.push((LodRing::Ring3, Point::new(nx, nz), 0));
        }
    }
    out
}

/// Compute the deterministic Ring 2 (`96 m`, `>= 500 m` radius) and Ring 3 (`384 m`, `>= 1.5 km`
/// radius) macro-cell grid around `player` aligned to `RING3_CELL_M` boundaries so Ring 2 ↔ Ring 3
/// edges share exact corner coordinates with zero T-junction gaps.
pub fn desired_ring_cells(player: Point) -> Vec<(LodRing, Point, u8)> {
    desired_ring_cells_for_anchor(distant_lod_anchor(player, None))
}

/// Compute desired Ring 2 / Ring 3 macro-cells with explicit anchor hysteresis relative to
/// `prev_anchor`, returning `(next_anchor, cells)`.
pub fn desired_ring_cells_with_hysteresis(
    player: Point,
    prev_anchor: Option<Point>,
) -> (Point, Vec<(LodRing, Point, u8)>) {
    let anchor = distant_lod_anchor(player, prev_anchor);
    (anchor, desired_ring_cells_for_anchor(anchor))
}

/// Pure CPU builder for one Ring 2 or Ring 3 macro-cell using world-signed `i32` coordinates
/// relative to `key.world_origin()`. Safe to run on `AsyncComputeTaskPool`.
pub fn build_distant_cell_cpu(
    region: &RegionalWorld,
    key: DistantCellKey,
    excluded_chunks: &[ChunkCoord],
) -> BuiltDistantCell {
    let cell_origin = key.world_origin();
    let size = key.ring.cell_size_m();
    let step = key.ring.step_m();
    let n = (size / step) as usize; // 8
    let stride = n + 1; // 9

    let mut heights_m = vec![0.0_f32; stride * stride];
    let mut is_water_node = vec![false; stride * stride];
    let atlas = region.atlas();

    let geology_v3 = region.features().geology_v3;
    let use_relief = region.features().pcg_v2 || geology_v3;
    for gz in 0..stride {
        let wz = cell_origin.y + gz as i32 * step;
        for gx in 0..stride {
            let wx = cell_origin.x + gx as i32 * step;
            let p = Point::new(wx, wz);
            let h_cm = if use_relief { region.height_cm(p) } else { 0 };
            heights_m[gz * stride + gx] = h_cm as f32 * 0.01;
            is_water_node[gz * stride + gx] = atlas.sample(p).is_some_and(|s| s.water);
        }
    }

    // Snap intermediate 12 m vertices on Ring 2 outer borders to Ring 3's 48 m endpoints
    // so Ring 2 <-> Ring 3 boundaries are 100% watertight with zero T-junction cracks.
    if key.ring == LodRing::Ring2 && key.border_mask != 0 {
        let snap_line = |heights: &mut [f32], indices: &[usize]| {
            // Endpoints at 0, 4, 8 match Ring 3's 48 m vertices; interpolate 1..=3 and 5..=7.
            for seg_start in [0usize, 4usize] {
                let h0 = heights[indices[seg_start]];
                let h1 = heights[indices[seg_start + 4]];
                for k in 1..4 {
                    let t = k as f32 * 0.25;
                    heights[indices[seg_start + k]] = h0 + (h1 - h0) * t;
                }
            }
        };
        if key.border_mask & (1 << 0) != 0 {
            let row: Vec<usize> = (0..stride).collect();
            snap_line(&mut heights_m, &row);
        }
        if key.border_mask & (1 << 1) != 0 {
            let col: Vec<usize> = (0..stride).map(|gz| gz * stride + (stride - 1)).collect();
            snap_line(&mut heights_m, &col);
        }
        if key.border_mask & (1 << 2) != 0 {
            let row: Vec<usize> = (0..stride).map(|gx| (stride - 1) * stride + gx).collect();
            snap_line(&mut heights_m, &row);
        }
        if key.border_mask & (1 << 3) != 0 {
            let col: Vec<usize> = (0..stride).map(|gz| gz * stride).collect();
            snap_line(&mut heights_m, &col);
        }
    }

    let mut batch = Batch::default();
    let mut bldg_batch = Batch::default();
    let seed = region.seed();
    let sample_terrain_tint = |p: Point, h_m: f32, nrm_y: f32| -> Tint {
        let Some(s) = atlas.sample(p) else {
            return color([0.22, 0.29, 0.18], 1.0);
        };
        if s.water || s.land_use == LandUse::Water {
            return if geology_v3 {
                color([0.16, 0.44, 0.48], 1.0)
            } else {
                color([0.29, 0.43, 0.41], 1.0)
            };
        }
        if geology_v3 && s.settlement.is_none() && s.road.is_none() {
            use worldgen::region::geology::{WhittakerBiome, sample_geology};
            let g = sample_geology(seed, p);
            let strata = 0.88 + 0.16 * g.strata_band;
            // Steep alpine/canyon headwalls expose bare crystalline granite or sandstone strata.
            if h_m >= 1_440.0 {
                let snow_w = ((h_m - 1_420.0) / 280.0).clamp(0.0, 1.0)
                    * ((nrm_y - 0.54) / 0.24).clamp(0.0, 1.0);
                let rock = [0.36 * strata, 0.38 * strata, 0.42 * strata];
                let snow = [0.90, 0.93, 0.97];
                return color(
                    [
                        rock[0] + (snow[0] - rock[0]) * snow_w,
                        rock[1] + (snow[1] - rock[1]) * snow_w,
                        rock[2] + (snow[2] - rock[2]) * snow_w,
                    ],
                    1.0,
                );
            }
            if nrm_y < 0.72 {
                return match g.biome {
                    WhittakerBiome::RedrockBadlands | WhittakerBiome::SandDesert => {
                        let s2 =
                            0.84 + 0.24 * ((h_m * 0.19 + g.strata_band * 3.1).sin() * 0.5 + 0.5);
                        color([0.66 * s2, 0.49 * s2, 0.35 * s2], 1.0)
                    }
                    _ => color([0.44 * strata, 0.43 * strata, 0.41 * strata], 1.0),
                };
            }
            return match g.biome {
                WhittakerBiome::AlpineGlacier => color([0.84, 0.88, 0.94], 1.0),
                WhittakerBiome::SubalpineConifer => color([0.13, 0.25, 0.18], 1.0),
                WhittakerBiome::MontanePine => color([0.17, 0.30, 0.19], 1.0),
                WhittakerBiome::TemperateBroadleaf => color([0.22, 0.35, 0.18], 1.0),
                WhittakerBiome::RiparianBottomland => color([0.25, 0.40, 0.22], 1.0),
                WhittakerBiome::PrairieSavanna => color([0.48, 0.50, 0.27], 1.0),
                WhittakerBiome::AridSteppe => color([0.56, 0.50, 0.33], 1.0),
                WhittakerBiome::SandDesert => color([0.74, 0.65, 0.48], 1.0),
                WhittakerBiome::RedrockBadlands => {
                    let s2 = 0.86 + 0.22 * ((h_m * 0.19 + g.strata_band * 3.1).sin() * 0.5 + 0.5);
                    color([0.69 * s2, 0.54 * s2, 0.39 * s2], 1.0)
                }
                WhittakerBiome::CoastalHeath => color([0.34, 0.41, 0.29], 1.0),
            };
        }
        match s.terrain {
            Terrain::Rock => color([0.44, 0.43, 0.41], 1.0),
            Terrain::Sand => color([0.46, 0.42, 0.31], 1.0),
            Terrain::Forest => color([0.19, 0.30, 0.17], 1.0),
            Terrain::Road | Terrain::Bridge => color([0.28, 0.29, 0.30], 1.0),
            _ => match s.land_use {
                LandUse::Woodland => color([0.23, 0.34, 0.19], 1.0),
                LandUse::Cropland => color([0.45, 0.51, 0.29], 1.0),
                LandUse::Wetland => color([0.36, 0.43, 0.27], 1.0),
                LandUse::Urban | LandUse::Suburban => color([0.46, 0.54, 0.31], 1.0),
                LandUse::Town | LandUse::Village => color([0.46, 0.54, 0.31], 1.0),
                LandUse::Pasture => color([0.48, 0.55, 0.30], 1.0),
                LandUse::Water => color([0.29, 0.43, 0.41], 1.0),
            },
        }
    };

    // Emit shared-corner terrain grid (computing slope normal first so distant peaks & cliffs tint physically).
    let base_idx = batch.positions.len() as u32;
    for gz in 0..stride {
        let lz = (gz as i32 * step) as f32 - 0.5;
        let wz = cell_origin.y + gz as i32 * step;
        for gx in 0..stride {
            let lx = (gx as i32 * step) as f32 - 0.5;
            let wx = cell_origin.x + gx as i32 * step;
            let idx = gz * stride + gx;
            batch
                .positions
                .push([lx, heights_m[idx] + TERRAIN_Y_BIAS, lz]);
            let hx0 = if gx > 0 {
                heights_m[idx - 1]
            } else {
                heights_m[idx]
            };
            let hx1 = if gx + 1 < stride {
                heights_m[idx + 1]
            } else {
                heights_m[idx]
            };
            let hz0 = if gz > 0 {
                heights_m[idx - stride]
            } else {
                heights_m[idx]
            };
            let hz1 = if gz + 1 < stride {
                heights_m[idx + stride]
            } else {
                heights_m[idx]
            };
            let dx = if gx > 0 && gx + 1 < stride { 2.0 } else { 1.0 } * step as f32;
            let dz = if gz > 0 && gz + 1 < stride { 2.0 } else { 1.0 } * step as f32;
            let nrm = Vec3::new(-(hx1 - hx0) / dx, 1.0, -(hz1 - hz0) / dz).normalize_or_zero();
            batch.normals.push(nrm.to_array());
            batch.colors.push(sample_terrain_tint(
                Point::new(wx, wz),
                heights_m[idx],
                nrm.y,
            ));
        }
    }
    let excluded_set: FxHashSet<ChunkCoord> = if key.ring == LodRing::Ring2 {
        excluded_chunks.iter().copied().collect()
    } else {
        FxHashSet::default()
    };
    for gz in 0..n {
        let qz = cell_origin.y + gz as i32 * step + step / 2;
        for gx in 0..n {
            let qx = cell_origin.x + gx as i32 * step + step / 2;
            if !excluded_set.is_empty() && excluded_set.contains(&Point::new(qx, qz).chunk()) {
                continue;
            }
            let i00 = base_idx + (gz * stride + gx) as u32;
            let i10 = i00 + 1;
            let i01 = i00 + stride as u32;
            let i11 = i01 + 1;
            batch.indices.extend([i00, i01, i11, i00, i11, i10]);
        }
    }
    // v20 Ring-2 steep-cliff seam skirt: drop a clean -14 m vertical bedrock lip along any edge
    // bordering an excluded Ring-1 chunk in geology_v3 so 45 deg+ alpine/canyon seams stay sealed.
    if geology_v3 && key.ring == LodRing::Ring2 && !excluded_set.is_empty() {
        let is_excluded = |gx: i32, gz: i32| -> bool {
            let qx = cell_origin.x + gx * step + step / 2;
            let qz = cell_origin.y + gz * step + step / 2;
            excluded_set.contains(&Point::new(qx, qz).chunk())
        };
        let mut emit_skirt_edge = |a_idx: usize, b_idx: usize| {
            let pa = batch.positions[base_idx as usize + a_idx];
            let pb = batch.positions[base_idx as usize + b_idx];
            let ca = batch.colors[base_idx as usize + a_idx];
            let cb = batch.colors[base_idx as usize + b_idx];
            let na = batch.normals[base_idx as usize + a_idx];
            let nb = batch.normals[base_idx as usize + b_idx];
            let v0 = batch.positions.len() as u32;
            batch.positions.extend([
                pa,
                pb,
                [pb[0], pb[1] - 14.0, pb[2]],
                [pa[0], pa[1] - 14.0, pa[2]],
            ]);
            batch.normals.extend([na, nb, nb, na]);
            batch.colors.extend([ca, cb, cb, ca]);
            batch.indices.extend([
                v0,
                v0 + 1,
                v0 + 2,
                v0,
                v0 + 2,
                v0 + 3,
                v0,
                v0 + 2,
                v0 + 1,
                v0,
                v0 + 3,
                v0 + 2,
            ]);
        };
        for gz in 0..n {
            for gx in 0..n {
                if is_excluded(gx as i32, gz as i32) {
                    continue;
                }
                let i00 = gz * stride + gx;
                let i10 = i00 + 1;
                let i01 = i00 + stride;
                let i11 = i01 + 1;
                if is_excluded(gx as i32, gz as i32 - 1) {
                    emit_skirt_edge(i00, i10);
                }
                if is_excluded(gx as i32, gz as i32 + 1) {
                    emit_skirt_edge(i01, i11);
                }
                if is_excluded(gx as i32 - 1, gz as i32) {
                    emit_skirt_edge(i00, i01);
                }
                if is_excluded(gx as i32 + 1, gz as i32) {
                    emit_skirt_edge(i10, i11);
                }
            }
        }
    }

    let sample_grid_y = |lx: f32, lz: f32| -> f32 {
        let fx = ((lx + 0.5) / step as f32).clamp(0.0, n as f32);
        let fz = ((lz + 0.5) / step as f32).clamp(0.0, n as f32);
        let x0 = (fx.floor() as usize).min(n - 1);
        let z0 = (fz.floor() as usize).min(n - 1);
        let u = fx - x0 as f32;
        let v = fz - z0 as f32;
        let h00 = heights_m[z0 * stride + x0];
        let h10 = heights_m[z0 * stride + x0 + 1];
        let h01 = heights_m[(z0 + 1) * stride + x0];
        let h11 = heights_m[(z0 + 1) * stride + x0 + 1];
        let h0 = h00 + (h10 - h00) * u;
        let h1 = h01 + (h11 - h01) * u;
        h0 + (h1 - h0) * v
    };

    let cell_end = Point::new(cell_origin.x + size, cell_origin.y + size);
    match key.ring {
        LodRing::Ring2 => {
            emit_ring2_airports(&mut batch, region, cell_origin, cell_end, &sample_grid_y);
            emit_ring2_urban_paving(
                &mut batch,
                region,
                cell_origin,
                cell_end,
                &excluded_set,
                &sample_grid_y,
            );
            emit_ring2_roads(&mut batch, region, cell_origin, size, &sample_grid_y);
            if region.features().non_grid_towns {
                emit_ring2_non_grid_roads(
                    &mut batch,
                    region,
                    cell_origin,
                    cell_end,
                    &excluded_set,
                    &sample_grid_y,
                );
            }
            let mut ring2_buildings = Batch::default();
            emit_ring2_buildings(
                &mut ring2_buildings,
                region,
                cell_origin,
                cell_end,
                excluded_chunks,
                &sample_grid_y,
            );
            // Distant silhouette of the Alpine Peak Castle Citadel when visible outside Ring-0/1.
            if geology_v3 {
                let citadel = worldgen::citadel::peak_castle_for_seed(seed);
                if citadel.anchor.x >= cell_origin.x
                    && citadel.anchor.x < cell_end.x
                    && citadel.anchor.y >= cell_origin.y
                    && citadel.anchor.y < cell_end.y
                    && !excluded_set.contains(&citadel.owner_chunk)
                {
                    let lx = (citadel.anchor.x - cell_origin.x) as f32;
                    let lz = (citadel.anchor.y - cell_origin.y) as f32;
                    let by = citadel.base_elevation_m;
                    let stone = color([0.56, 0.57, 0.59], 1.0);
                    let spire = color([0.24, 0.28, 0.34], 1.0);
                    ring2_buildings.box_at(
                        Vec3::new(lx, by + 6.0, lz),
                        Vec3::new(30.0, 16.0, 44.0),
                        stone,
                    );
                    ring2_buildings.box_at(
                        Vec3::new(lx, by + 18.0, lz - 26.0),
                        Vec3::new(18.0, 28.0, 14.0),
                        stone,
                    );
                    ring2_buildings.box_at(
                        Vec3::new(lx, by + 35.0, lz - 26.0),
                        Vec3::new(7.5, 16.0, 7.5),
                        spire,
                    );
                }
            }
            bldg_batch = ring2_buildings;
            super::megaprojects::emit_distant_megaprojects(
                &mut batch,
                region,
                cell_origin,
                cell_end,
                excluded_chunks,
            );
        }
        LodRing::Ring3 => {
            emit_ring3_water_and_canopy(
                &mut batch,
                region,
                cell_origin,
                step,
                n,
                &heights_m,
                stride,
            );
            super::megaprojects::emit_distant_megaprojects(
                &mut batch,
                region,
                cell_origin,
                cell_end,
                excluded_chunks,
            );
        }
    }

    let vertex_count = batch.positions.len() + bldg_batch.positions.len();
    let triangle_count = (batch.indices.len() + bldg_batch.indices.len()) / 3;
    let bounds = batch.bounds().or_else(|| bldg_batch.bounds());
    let mesh = (!batch.indices.is_empty()).then(|| batch.into_mesh());
    let building_mesh = (!bldg_batch.indices.is_empty()).then(|| bldg_batch.into_mesh());
    BuiltDistantCell {
        key,
        world_origin: cell_origin,
        mesh,
        building_mesh,
        bounds,
        vertex_count,
        triangle_count,
    }
}

fn emit_ring2_airports(
    batch: &mut Batch,
    region: &RegionalWorld,
    cell_origin: Point,
    cell_end: Point,
    sample_grid_y: &impl Fn(f32, f32) -> f32,
) {
    let ox = cell_origin.x as f32;
    let oz = cell_origin.y as f32;
    let apron_tint = color([0.62, 0.61, 0.58], 1.0);
    let taxi_tint = color([0.39, 0.40, 0.41], 1.0);
    let runway_tint = color([0.24, 0.25, 0.27], 1.0);
    let stripe_tint = color([0.90, 0.91, 0.89], 1.0);
    let mut emit_clipped = |min: Point, max: Point, lift: f32, tint: Tint| {
        let x0 = min.x.max(cell_origin.x);
        let z0 = min.y.max(cell_origin.y);
        let x1 = max.x.min(cell_end.x);
        let z1 = max.y.min(cell_end.y);
        if x1 <= x0 || z1 <= z0 {
            return;
        }
        let lx0 = x0 as f32 - ox - 0.5;
        let lz0 = z0 as f32 - oz - 0.5;
        let lx1 = x1 as f32 - ox - 0.5;
        let lz1 = z1 as f32 - oz - 0.5;
        let y = sample_grid_y(0.5 * (lx0 + lx1), 0.5 * (lz0 + lz1)) + TERRAIN_Y_BIAS + lift;
        batch.face(
            [
                Vec3::new(lx0, y, lz0),
                Vec3::new(lx0, y, lz1),
                Vec3::new(lx1, y, lz1),
                Vec3::new(lx1, y, lz0),
            ],
            tint,
        );
    };
    for airport in region.airports() {
        let rw = airport.runway.bounds;
        let ap = airport.apron;
        let tx = airport.taxiway_bounds();
        let pad = 8;
        let overlaps = |b_min: Point, b_max: Point| {
            b_max.x + pad >= cell_origin.x
                && b_min.x - pad <= cell_end.x
                && b_max.y + pad >= cell_origin.y
                && b_min.y - pad <= cell_end.y
        };
        if overlaps(ap.min, ap.max) {
            emit_clipped(ap.min, ap.max, 0.030, apron_tint);
        }
        if overlaps(tx.min, tx.max) {
            emit_clipped(tx.min, tx.max, 0.042, taxi_tint);
        }
        if overlaps(rw.min, rw.max) {
            emit_clipped(rw.min, rw.max, 0.056, runway_tint);
            let along_x = (rw.max.x - rw.min.x) >= (rw.max.y - rw.min.y);
            if along_x {
                let my = (rw.min.y + rw.max.y) / 2;
                let mut sx = rw.min.x + 10;
                while sx + 12 < rw.max.x {
                    emit_clipped(
                        Point::new(sx, my),
                        Point::new(sx + 10, my + 1),
                        0.068,
                        stripe_tint,
                    );
                    sx += 22;
                }
            } else {
                let mx = (rw.min.x + rw.max.x) / 2;
                let mut sz = rw.min.y + 10;
                while sz + 12 < rw.max.y {
                    emit_clipped(
                        Point::new(mx, sz),
                        Point::new(mx + 1, sz + 10),
                        0.068,
                        stripe_tint,
                    );
                    sz += 22;
                }
            }
        }
    }
}

fn emit_ring2_urban_paving(
    batch: &mut Batch,
    region: &RegionalWorld,
    cell_origin: Point,
    cell_end: Point,
    excluded_set: &FxHashSet<ChunkCoord>,
    sample_grid_y: &impl Fn(f32, f32) -> f32,
) {
    let pad = 128;
    let overlaps_urban = region.atlas().settlements().iter().any(|s| {
        let r = s.radius + pad;
        s.center.x + r >= cell_origin.x
            && s.center.x - r <= cell_end.x
            && s.center.y + r >= cell_origin.y
            && s.center.y - r <= cell_end.y
    }) || region.airports().iter().any(|a| {
        let rw = a.runway.bounds;
        let ap = a.apron;
        let min_x = rw.min.x.min(ap.min.x) - 160;
        let min_y = rw.min.y.min(ap.min.y) - 160;
        let max_x = rw.max.x.max(ap.max.x) + 160;
        let max_y = rw.max.y.max(ap.max.y) + 160;
        max_x >= cell_origin.x
            && min_x <= cell_end.x
            && max_y >= cell_origin.y
            && min_y <= cell_end.y
    });
    if !overlaps_urban {
        return;
    }
    const STRIDE: i32 = 2;
    let ox = cell_origin.x as f32;
    let oz = cell_origin.y as f32;
    let road_tint = color([0.34, 0.35, 0.37], 1.0);
    let pave_tint = color([0.62, 0.61, 0.58], 1.0);
    let non_grid = region.features().non_grid_towns;
    let size_x = cell_end.x - cell_origin.x;
    let size_z = cell_end.y - cell_origin.y;

    let mut emit_run = |x0: i32, x1: i32, lz: i32, kind: u8| {
        let (lift, tint) = if kind == 1 {
            (0.050_f32, road_tint)
        } else {
            (0.036_f32, pave_tint)
        };
        let lx0 = x0 as f32 - 0.5;
        let lx1 = x1 as f32 - 0.5;
        let lz0 = lz as f32 - 0.5;
        let lz1 = (lz + STRIDE) as f32 - 0.5;
        let y = sample_grid_y(0.5 * (lx0 + lx1), 0.5 * (lz0 + lz1)) + TERRAIN_Y_BIAS + lift;
        batch.face(
            [
                Vec3::new(lx0, y, lz0),
                Vec3::new(lx0, y, lz1),
                Vec3::new(lx1, y, lz1),
                Vec3::new(lx1, y, lz0),
            ],
            tint,
        );
    };

    let mut dz = 0;
    while dz < size_z {
        let wz = cell_origin.y + dz;
        let mut run_kind = 0u8;
        let mut run_start = 0i32;
        let mut dx = 0;
        while dx < size_x {
            let wx = cell_origin.x + dx;
            let p = Point::new(wx, wz);
            let kind = if (!excluded_set.is_empty() && excluded_set.contains(&p.chunk()))
                || (non_grid && region.point_inside_non_grid_town_core(p))
            {
                0
            } else {
                match region.tile(p).terrain {
                    Terrain::Road | Terrain::Bridge => 1,
                    Terrain::Pavement => 2,
                    _ => 0,
                }
            };
            if kind != run_kind {
                if run_kind != 0 {
                    emit_run(run_start, dx, dz, run_kind);
                }
                run_kind = kind;
                run_start = dx;
            }
            dx += STRIDE;
        }
        if run_kind != 0 {
            emit_run(run_start, size_x, dz, run_kind);
        }
        dz += STRIDE;
    }
    let _ = (ox, oz);
}

fn emit_ring2_non_grid_roads(
    batch: &mut Batch,
    region: &RegionalWorld,
    cell_origin: Point,
    cell_end: Point,
    excluded_set: &FxHashSet<ChunkCoord>,
    sample_grid_y: &impl Fn(f32, f32) -> f32,
) {
    let mut seen = FxHashSet::default();
    let ox = cell_origin.x as f64;
    let oz = cell_origin.y as f64;
    let walk_tint = color([0.64, 0.63, 0.59], 1.0);
    let tint = color([0.35, 0.36, 0.38], 1.0);
    let stripe_tint = color([0.78, 0.72, 0.44], 1.0);
    let size = (cell_end.x - cell_origin.x) as f32;
    let c0 = cell_origin.chunk();
    let c1 = Point::new(cell_end.x - 1, cell_end.y - 1).chunk();
    for cy in c0.y..=c1.y {
        for cx in c0.x..=c1.x {
            let cc = ChunkCoord::new(cx, cy);
            if !excluded_set.is_empty() && excluded_set.contains(&cc) {
                continue;
            }
            for edge in region.non_grid_road_edges_in_chunk(cc) {
                if !seen.insert(edge.id) {
                    continue;
                }
                let is_alley = edge.tier == worldgen::regional::RoadTier::Alley;
                let hw = edge.tier.half_width_m();
                let walk_w = if is_alley {
                    hw * 2.15
                } else {
                    (hw + 1.45) * 2.0
                };
                let surface_tint = if is_alley {
                    color([0.55, 0.53, 0.49], 1.0)
                } else {
                    tint
                };
                for seg in edge.points.windows(2) {
                    let ax = (seg[0][0] - ox) as f32;
                    let az = (seg[0][1] - oz) as f32;
                    let bx = (seg[1][0] - ox) as f32;
                    let bz = (seg[1][1] - oz) as f32;
                    if ax.max(bx) < -16.0
                        || ax.min(bx) > size + 16.0
                        || az.max(bz) < -16.0
                        || az.min(bz) > size + 16.0
                    {
                        continue;
                    }
                    let mx = 0.5 * (ax + bx);
                    let mz = 0.5 * (az + bz);
                    let dx = bx - ax;
                    let dz = bz - az;
                    let len = dx.hypot(dz);
                    if len < 0.4 {
                        continue;
                    }
                    let base_y = sample_grid_y(mx, mz) + TERRAIN_Y_BIAS;
                    let rot = Quat::from_rotation_y(dx.atan2(dz));
                    batch.oriented_box(
                        Vec3::new(mx, base_y + 0.036, mz),
                        Vec3::new(walk_w, 0.018, len + hw * 0.9),
                        rot,
                        walk_tint,
                    );
                    batch.oriented_box(
                        Vec3::new(mx, base_y + 0.052, mz),
                        Vec3::new(hw * 2.0, 0.022, len + hw * 0.72),
                        rot,
                        surface_tint,
                    );
                    if hw >= 4.0 {
                        batch.oriented_box(
                            Vec3::new(mx, base_y + 0.066, mz),
                            Vec3::new(0.24, 0.010, len),
                            rot,
                            stripe_tint,
                        );
                    }
                }
            }
        }
    }
}

fn emit_ring2_roads(
    batch: &mut Batch,
    region: &RegionalWorld,
    cell_origin: Point,
    size: i32,
    sample_grid_y: &impl Fn(f32, f32) -> f32,
) {
    let road_tint = color([0.27, 0.28, 0.29], 1.0);
    let ox = cell_origin.x as f32;
    let oz = cell_origin.y as f32;
    let lo = -0.5_f32;
    let hi = size as f32 - 0.5;
    let margin = 10.0_f32;

    let mut emit_segment = |a: Point, b: Point, hw: f32, tint: Tint| {
        let ax = a.x as f32 - ox;
        let az = a.y as f32 - oz;
        let bx = b.x as f32 - ox;
        let bz = b.y as f32 - oz;
        if ax.max(bx) < lo - margin
            || ax.min(bx) > hi + margin
            || az.max(bz) < lo - margin
            || az.min(bz) > hi + margin
        {
            return;
        }
        let dx = bx - ax;
        let dz = bz - az;
        let len = dx.hypot(dz);
        if len < 0.5 {
            return;
        }
        let dir_x = dx / len;
        let dir_z = dz / len;
        let mut t0 = 0.0_f32;
        let mut t1 = len;
        for (o, d) in [(ax, dir_x), (az, dir_z)] {
            if d.abs() < 1e-6 {
                if o < lo || o > hi {
                    return;
                }
            } else {
                let s0 = (lo - o) / d;
                let s1 = (hi - o) / d;
                t0 = t0.max(s0.min(s1));
                t1 = t1.min(s0.max(s1));
            }
        }
        if t1 <= t0 + 0.5 {
            return;
        }
        let perp = Vec2::new(-dir_z, dir_x) * hw;
        let pieces = (((t1 - t0) / 24.0).ceil() as usize).clamp(1, 8);
        for i in 0..pieces {
            let s0 = t0 + (t1 - t0) * (i as f32 / pieces as f32);
            let s1 = t0 + (t1 - t0) * ((i + 1) as f32 / pieces as f32);
            let p0 = Vec2::new(ax + dir_x * s0, az + dir_z * s0);
            let p1 = Vec2::new(ax + dir_x * s1, az + dir_z * s1);
            let y0 = sample_grid_y(p0.x, p0.y) + ROAD_Y_BIAS;
            let y1 = sample_grid_y(p1.x, p1.y) + ROAD_Y_BIAS;
            let c0 = p0 - perp;
            let c1 = p0 + perp;
            let c2 = p1 + perp;
            let c3 = p1 - perp;
            batch.face(
                [
                    Vec3::new(c0.x, y0, c0.y),
                    Vec3::new(c1.x, y0, c1.y),
                    Vec3::new(c2.x, y1, c2.y),
                    Vec3::new(c3.x, y1, c3.y),
                ],
                tint,
            );
        }
    };

    for link in region.atlas().roads() {
        let hw = link.class.half_width_metres().max(3) as f32;
        for seg in link.points.windows(2) {
            emit_segment(seg[0], seg[1], hw, road_tint);
        }
    }
    if region.features().urban_planning_v1 {
        let chord_tint = color([0.32, 0.33, 0.34], 1.0);
        for chord in region.gravity_road_links() {
            let hw = chord.class.half_width_metres().max(3) as f32;
            for seg in chord.polyline().windows(2) {
                emit_segment(seg[0], seg[1], hw, chord_tint);
            }
        }
    }
}

fn emit_ring2_buildings(
    batch: &mut Batch,
    region: &RegionalWorld,
    cell_origin: Point,
    cell_end: Point,
    excluded_chunks: &[ChunkCoord],
    sample_grid_y: &impl Fn(f32, f32) -> f32,
) {
    let has_settlement = region.atlas().settlements().iter().any(|s| {
        s.center.x + s.radius >= cell_origin.x
            && s.center.x - s.radius <= cell_end.x
            && s.center.y + s.radius >= cell_origin.y
            && s.center.y - s.radius <= cell_end.y
    });
    if !has_settlement {
        return;
    }
    let min_c = cell_origin.chunk();
    let max_c = Point::new(cell_end.x - 1, cell_end.y - 1).chunk();
    let mut seen_ids = FxHashSet::default();
    let ox = cell_origin.x as f32;
    let oz = cell_origin.y as f32;

    for cy in min_c.y..=max_c.y {
        for cx in min_c.x..=max_c.x {
            let cc = ChunkCoord::new(cx, cy);
            if excluded_chunks.contains(&cc) {
                continue;
            }
            for plan in region.buildings_in_chunk(cc) {
                if !seen_ids.insert(plan.id) || region.is_legacy_building_suppressed(plan.id, None)
                {
                    continue;
                }
                if region.features().megaprojects
                    && plan.tiles.iter().any(|&t| {
                        super::chunk::point_inside_megaproject_or_nts_region(region, t, 5.0, 0)
                    })
                {
                    continue;
                }
                if plan.id.x < cell_origin.x
                    || plan.id.x >= cell_end.x
                    || plan.id.y < cell_origin.y
                    || plan.id.y >= cell_end.y
                {
                    continue;
                }
                let Some((bmin, bmax)) = bounds(plan.tiles.iter().copied()) else {
                    continue;
                };
                let cx_local = ((bmin.x + bmax.x) as f32) * 0.5 - ox;
                let cz_local = ((bmin.y + bmax.y) as f32) * 0.5 - oz;
                let sx = ((bmax.x - bmin.x + 1).max(2)) as f32;
                let sz = ((bmax.y - bmin.y + 1).max(2)) as f32;
                let storeys = plan.storeys.max(1) as f32;
                let h = match plan.kind {
                    BuildingKind::Workshop => storeys * 3.2 + 0.8,
                    BuildingKind::Civic | BuildingKind::Hospital | BuildingKind::Hotel => {
                        storeys * 3.1 + 0.9
                    }
                    _ => storeys * 2.65 + 0.7,
                };
                let base_y = if region.features().pcg_v2 {
                    region.height_cm(plan.id) as f32 * 0.01 - 0.12
                } else {
                    sample_grid_y(cx_local, cz_local) - 0.12
                };
                let key = visual_sample(region.seed(), plan.id);
                let wall_tint = match plan.kind {
                    BuildingKind::Workshop => color([0.52, 0.54, 0.55], 1.0),
                    BuildingKind::Civic | BuildingKind::Hospital => color([0.66, 0.63, 0.57], 1.0),
                    BuildingKind::Shop | BuildingKind::Apartment => {
                        color([0.62, 0.44, 0.36], 0.96 + 0.06 * (key & 1) as f32)
                    }
                    _ => color([0.65, 0.60, 0.50], 0.94 + 0.08 * ((key >> 2) & 1) as f32),
                };
                let roof_tint = color([0.34, 0.30, 0.28], 1.0);
                if plan.storeys >= 4 && sx >= 5.0 && sz >= 5.0 {
                    let bid = ((plan.id.x as u32 as u64) << 32) | (plan.id.y as u32 as u64);
                    let hr = worldgen::HighRiseMassingProfile::for_footprint(
                        bid,
                        plan.storeys,
                        sx,
                        sz,
                        key,
                    );
                    let podium_h = hr.glazed_podium_height_m.min(h * 0.55).max(4.4);
                    let shaft_h = (h - podium_h).max(2.6);
                    let setback = hr.cornice_setback_m.clamp(0.55, 1.8);
                    let podium_tint = color(
                        [
                            (wall_tint[0] * 1.10).min(0.92),
                            (wall_tint[1] * 1.08).min(0.90),
                            (wall_tint[2] * 1.06).min(0.86),
                        ],
                        1.0,
                    );
                    batch.box_at(
                        Vec3::new(cx_local, base_y + podium_h * 0.5, cz_local),
                        Vec3::new(sx, podium_h, sz),
                        podium_tint,
                    );
                    batch.box_at(
                        Vec3::new(cx_local, base_y + podium_h + 0.14, cz_local),
                        Vec3::new(sx + 0.28, hr.cornice_height_m.clamp(0.26, 0.55), sz + 0.28),
                        roof_tint,
                    );
                    let shaft_sx = (sx - 2.0 * setback).clamp(sx * 0.62, sx - 0.8).max(3.6);
                    let shaft_sz = (sz - 2.0 * setback).clamp(sz * 0.62, sz - 0.8).max(3.6);
                    batch.box_at(
                        Vec3::new(cx_local, base_y + podium_h + shaft_h * 0.5, cz_local),
                        Vec3::new(shaft_sx, shaft_h, shaft_sz),
                        wall_tint,
                    );
                    let cornice_h = hr.cornice_height_m.clamp(0.42, 0.90);
                    batch.box_at(
                        Vec3::new(cx_local, base_y + h + cornice_h * 0.5, cz_local),
                        Vec3::new(shaft_sx + 0.34, cornice_h, shaft_sz + 0.34),
                        roof_tint,
                    );
                    let mut top_y = base_y + h + cornice_h;
                    let mut top_sx = shaft_sx;
                    let mut top_sz = shaft_sz;
                    if hr.crown_storeys > 0 && shaft_sx >= 6.0 && shaft_sz >= 5.4 {
                        let crown_sx = (shaft_sx - setback).max(3.2);
                        let crown_sz = (shaft_sz - setback).max(3.0);
                        let crown_h = 2.6_f32;
                        batch.box_at(
                            Vec3::new(cx_local, top_y + crown_h * 0.5, cz_local),
                            Vec3::new(crown_sx, crown_h, crown_sz),
                            podium_tint,
                        );
                        top_y += crown_h;
                        top_sx = crown_sx;
                        top_sz = crown_sz;
                    }
                    let pent_w = hr.penthouse_footprint_m[0].clamp(1.8, (top_sx * 0.65).max(1.8));
                    let pent_d = hr.penthouse_footprint_m[1].clamp(1.8, (top_sz * 0.60).max(1.8));
                    let pent_h = hr.penthouse_height_m.clamp(1.1, 3.2);
                    let max_px = ((top_sx - pent_w) * 0.45).max(0.0);
                    let max_pz = ((top_sz - pent_d) * 0.45).max(0.0);
                    let px = hr.penthouse_anchor_local_xz[0].clamp(-max_px, max_px);
                    let pz = hr.penthouse_anchor_local_xz[1].clamp(-max_pz, max_pz);
                    batch.box_at(
                        Vec3::new(cx_local + px, top_y + pent_h * 0.5, cz_local + pz),
                        Vec3::new(pent_w, pent_h, pent_d),
                        podium_tint,
                    );
                } else {
                    batch.box_at(
                        Vec3::new(cx_local, base_y + h * 0.5, cz_local),
                        Vec3::new(sx, h, sz),
                        wall_tint,
                    );
                    batch.box_at(
                        Vec3::new(cx_local, base_y + h + 0.22, cz_local),
                        Vec3::new(sx + 0.25, 0.44, sz + 0.25),
                        roof_tint,
                    );
                }
            }
            if region.features().non_grid_towns {
                use worldgen::design::RoofGrammar;
                let mul_c = |t: [f32; 4], f: f32| [t[0] * f, t[1] * f, t[2] * f, t[3]];
                let rim_tint = color([0.18, 0.20, 0.19], 1.0);
                let win_tones = [
                    color([0.09, 0.14, 0.20], 1.0),
                    color([0.14, 0.20, 0.26], 1.0),
                    color([0.07, 0.10, 0.14], 1.0),
                    color([0.28, 0.23, 0.15], 1.0),
                ];
                for b in region.non_grid_buildings_in_chunk(cc) {
                    let bx = b.obb.center[0] as f32;
                    let bz = b.obb.center[1] as f32;
                    if bx < ox || bx >= cell_end.x as f32 || bz < oz || bz >= cell_end.y as f32 {
                        continue;
                    }
                    let spec = super::non_grid::building_massing_spec(&b);
                    if spec.eave_h <= 0.1 {
                        continue;
                    }
                    let cx_local = bx - ox;
                    let cz_local = bz - oz;
                    let bp = Point::new(bx.round() as i32, bz.round() as i32);
                    let base_y = if region.features().pcg_v2 {
                        region.height_cm(bp) as f32 * 0.01 - 0.55
                    } else {
                        sample_grid_y(cx_local, cz_local) - 0.12
                    };
                    let hw = b.obb.half_extents[0] as f32;
                    let hd = b.obb.half_extents[1] as f32;
                    let sx = hw * 2.0;
                    let sz = hd * 2.0;
                    let h = spec.eave_h;
                    let rot = Quat::from_rotation_y(-(b.obb.angle_rad as f32));
                    let center = Vec3::new(cx_local, base_y, cz_local);
                    let pt = |x: f32, y: f32, z: f32| center + rot * Vec3::new(x, y, z);

                    // Ground-contact shadow collar + darkened street plinth skirt (`v12a`).
                    batch.oriented_box(
                        center + Vec3::Y * 0.07,
                        Vec3::new(sx + 1.05, 0.06, sz + 1.05),
                        rot,
                        rim_tint,
                    );
                    let storeys = spec.storeys.clamp(1, 10);
                    let sh = h / storeys as f32;
                    let has_setback_tier = spec.highrise.is_some() || storeys >= 5;
                    let lower_storeys = if let Some(hr) = spec.highrise {
                        u32::from(hr.podium_storeys.max(1)).min(storeys.saturating_sub(1).max(1))
                    } else if has_setback_tier {
                        storeys - 2
                    } else {
                        storeys
                    };
                    let lower_h = if let Some(hr) = spec.highrise {
                        hr.glazed_podium_height_m.min(h * 0.55).max(sh)
                    } else {
                        lower_storeys as f32 * sh
                    };
                    let w_bot = mul_c(spec.wall_tint, 0.72);
                    let w_top = mul_c(spec.wall_tint, 0.98);
                    // Tuck wall shaft slightly into adjacent corners & cornice rim (`v12b`) to seal hairline AA seams.
                    let pad = 0.03_f32;
                    for (a, b_pt) in [
                        (pt(-hw - pad, 0.0, hd), pt(hw + pad, 0.0, hd)),
                        (pt(hw + pad, 0.0, -hd), pt(-hw - pad, 0.0, -hd)),
                        (pt(hw, 0.0, hd + pad), pt(hw, 0.0, -hd - pad)),
                        (pt(-hw, 0.0, -hd - pad), pt(-hw, 0.0, hd + pad)),
                    ] {
                        let dy = Vec3::Y * (lower_h + 0.06);
                        batch.face_colors(
                            [a, b_pt, b_pt + dy, a + dy],
                            [w_bot, w_bot, w_top, w_top],
                        );
                    }
                    // Articulated ground-floor commercial/lobby podium (`0..sh`) + projecting stone belt-course on `storeys >= 3`.
                    if storeys >= 3 {
                        batch.oriented_box(
                            center + Vec3::Y * (sh * 0.5),
                            Vec3::new(sx + 0.16, sh, sz + 0.16),
                            rot,
                            mul_c(spec.wall_tint, 0.56),
                        );
                        batch.oriented_box(
                            center + Vec3::Y * sh,
                            Vec3::new(sx + 0.34, 0.22, sz + 0.34),
                            rot,
                            spec.trim_tint,
                        );
                    } else {
                        batch.oriented_box(
                            center + Vec3::Y * 0.44,
                            Vec3::new(sx + 0.12, 0.88, sz + 0.12),
                            rot,
                            mul_c(spec.wall_tint, 0.62),
                        );
                    }
                    // Setback upper tier (`lower_h..h`) driven by `HighRiseMassingProfile` when present (`0` extra draw calls).
                    let setback_ratio = spec.highrise.map_or(0.74_f32, |hr| {
                        let sb = hr.cornice_setback_m.clamp(0.60, 2.10);
                        ((hw - sb) / hw.max(1.0)).clamp(0.62, 0.86)
                    });
                    let up_hw = hw * setback_ratio;
                    let up_hd = hd * setback_ratio;
                    let up_sx = up_hw * 2.0;
                    let up_sz = up_hd * 2.0;
                    if has_setback_tier {
                        let upper_h = (h - lower_h).max(sh);
                        batch.oriented_box(
                            center + Vec3::Y * (lower_h + 0.10),
                            Vec3::new(sx + 0.36, 0.24, sz + 0.36),
                            rot,
                            spec.trim_tint,
                        );
                        batch.oriented_box(
                            center + Vec3::Y * (lower_h + 0.24),
                            Vec3::new((sx - 0.12).max(1.0), 0.10, (sz - 0.12).max(1.0)),
                            rot,
                            color([0.18, 0.20, 0.23], 1.0),
                        );
                        batch.oriented_box(
                            center + Vec3::Y * (lower_h + upper_h * 0.5),
                            Vec3::new(up_sx, upper_h + 0.08, up_sz),
                            rot,
                            mul_c(spec.wall_tint, 0.94),
                        );
                    }
                    // Per-storey divided dark-slate window rhythms & horizontal stringcourse bars.
                    let faces = [
                        (0usize, std::f32::consts::FRAC_PI_2, hw, sz),
                        (1, -std::f32::consts::FRAC_PI_2, hw, sz),
                        (2, 0.0_f32, hd, sx),
                        (3, std::f32::consts::PI, hd, sx),
                    ];
                    let band_trim = mul_c(spec.trim_tint, 0.90);
                    for (side, yaw, depth_off, span) in faces {
                        if (spec.party_sides & (1 << side)) != 0 || span < 2.2 {
                            continue;
                        }
                        let frot = rot * Quat::from_rotation_y(yaw);
                        for st in 0..storeys {
                            let on_upper = has_setback_tier && st >= lower_storeys;
                            let tier_span = if on_upper { span * setback_ratio } else { span };
                            let tier_depth = if on_upper {
                                depth_off * setback_ratio + 0.04
                            } else if st == 0 && storeys >= 3 {
                                depth_off + 0.08
                            } else {
                                depth_off
                            };
                            if tier_span < 1.8 {
                                continue;
                            }
                            let cols = ((tier_span - 0.9) / 2.45).floor().clamp(1.0, 8.0) as usize;
                            let step_x = (tier_span - 0.9) / cols as f32;
                            let win_w = if st == 0 && storeys >= 3 {
                                (step_x * 0.70).clamp(0.95, 1.72)
                            } else {
                                (step_x * 0.56).clamp(0.75, 1.42)
                            };
                            let win_h = if st == 0 && storeys >= 3 {
                                (sh * 0.62).clamp(1.20, 1.90)
                            } else {
                                (sh * 0.48).clamp(0.94, 1.52)
                            };
                            let fp = |lx: f32, ly: f32, lz: f32| {
                                center + frot * Vec3::new(lx, ly, tier_depth + lz)
                            };
                            let wy = st as f32 * sh + sh * 0.54;
                            if st > 1
                                && (storeys >= 3 || st.is_multiple_of(2))
                                && st != lower_storeys
                            {
                                batch.oriented_box(
                                    fp(0.0, st as f32 * sh + 0.04, 0.07),
                                    Vec3::new(tier_span + 0.14, 0.13, 0.14),
                                    frot,
                                    band_trim,
                                );
                            }
                            for c in 0..cols {
                                let lx = -(tier_span - 0.9) * 0.5 + (c as f32 + 0.5) * step_x;
                                let wi = ((b.style_hash as usize)
                                    .wrapping_add(side * 11)
                                    .wrapping_add(st as usize * 19)
                                    .wrapping_add(c * 5))
                                    % win_tones.len();
                                let wt = win_tones[wi];
                                let wb = mul_c(wt, 0.70);
                                let ghw = win_w * 0.5;
                                let ghh = win_h * 0.5;
                                batch.face_colors(
                                    [
                                        fp(lx - ghw, wy - ghh, 0.06),
                                        fp(lx + ghw, wy - ghh, 0.06),
                                        fp(lx + ghw, wy + ghh, 0.06),
                                        fp(lx - ghw, wy + ghh, 0.06),
                                    ],
                                    [wb, wb, wt, wt],
                                );
                            }
                        }
                    }
                    // Projecting cornice rim + dark slate roof slab + penthouse matching Ring-1 silhouettes.
                    let top_sx = if has_setback_tier { up_sx } else { sx };
                    let top_sz = if has_setback_tier { up_sz } else { sz };
                    batch.oriented_box(
                        center + Vec3::Y * (h + 0.14),
                        Vec3::new(top_sx + 0.36, 0.26, top_sz + 0.36),
                        rot,
                        spec.trim_tint,
                    );
                    if storeys >= 3 {
                        batch.oriented_box(
                            center + Vec3::Y * (h + 0.29),
                            Vec3::new((top_sx - 0.10).max(0.8), 0.10, (top_sz - 0.10).max(0.8)),
                            rot,
                            color([0.17, 0.19, 0.22], 1.0),
                        );
                    }
                    if let Some(hr) = spec.highrise {
                        let mut roof_top = h + 0.34;
                        let mut cap_sx = top_sx;
                        let mut cap_sz = top_sz;
                        if hr.crown_storeys > 0 && top_sx >= 5.6 && top_sz >= 5.0 {
                            let crown_sx = (top_sx - hr.cornice_setback_m).max(3.2);
                            let crown_sz = (top_sz - hr.cornice_setback_m).max(3.0);
                            let crown_h = 2.6_f32;
                            batch.oriented_box(
                                center + Vec3::Y * (roof_top + crown_h * 0.5),
                                Vec3::new(crown_sx, crown_h, crown_sz),
                                rot,
                                spec.trim_tint,
                            );
                            roof_top += crown_h;
                            cap_sx = crown_sx;
                            cap_sz = crown_sz;
                        }
                        let pent_w =
                            hr.penthouse_footprint_m[0].clamp(1.8, (cap_sx * 0.62).max(1.8));
                        let pent_d =
                            hr.penthouse_footprint_m[1].clamp(1.8, (cap_sz * 0.58).max(1.8));
                        let pent_h = hr.penthouse_height_m.clamp(1.2, 3.4);
                        let max_px = ((cap_sx - pent_w) * 0.42).max(0.0);
                        let max_pz = ((cap_sz - pent_d) * 0.42).max(0.0);
                        let px = hr.penthouse_anchor_local_xz[0].clamp(-max_px, max_px);
                        let pz = hr.penthouse_anchor_local_xz[1].clamp(-max_pz, max_pz);
                        batch.oriented_box(
                            pt(px, roof_top + pent_h * 0.5, pz),
                            Vec3::new(pent_w, pent_h, pent_d),
                            rot,
                            spec.trim_tint,
                        );
                        batch.oriented_box(
                            pt(px, roof_top + pent_h + 0.09, pz),
                            Vec3::new(pent_w + 0.18, 0.18, pent_d + 0.18),
                            rot,
                            spec.roof_tint,
                        );
                    }
                    let ch = spec.crown_h.max(0.45);
                    match spec.roof_grammar {
                        RoofGrammar::Gable | RoofGrammar::StandingSeamGable => {
                            let (rrot, rw, rd) = if hw >= hd {
                                (rot, hw + 0.22, hd + 0.24)
                            } else {
                                (
                                    rot * Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                                    hd + 0.22,
                                    hw + 0.24,
                                )
                            };
                            let rpt = |x: f32, y: f32, z: f32| center + rrot * Vec3::new(x, y, z);
                            let ey = h + 0.26;
                            let ry = ey + ch;
                            batch.face(
                                [
                                    rpt(-rw, ey, rd),
                                    rpt(rw, ey, rd),
                                    rpt(rw, ry, 0.0),
                                    rpt(-rw, ry, 0.0),
                                ],
                                spec.roof_tint,
                            );
                            batch.face(
                                [
                                    rpt(rw, ey, -rd),
                                    rpt(-rw, ey, -rd),
                                    rpt(-rw, ry, 0.0),
                                    rpt(rw, ry, 0.0),
                                ],
                                spec.roof_tint,
                            );
                            batch.face(
                                [
                                    rpt(rw, ey, rd),
                                    rpt(rw, ey, -rd),
                                    rpt(rw, ry, 0.0),
                                    rpt(rw, ry, 0.0),
                                ],
                                w_top,
                            );
                            batch.face(
                                [
                                    rpt(-rw, ey, -rd),
                                    rpt(-rw, ey, rd),
                                    rpt(-rw, ry, 0.0),
                                    rpt(-rw, ry, 0.0),
                                ],
                                w_top,
                            );
                        }
                        RoofGrammar::LowHip | RoofGrammar::MachiyaEave | RoofGrammar::Mansard => {
                            let ey = h + 0.30;
                            let inset = hw.min(hd)
                                * if spec.roof_grammar == RoofGrammar::Mansard {
                                    0.30
                                } else {
                                    0.56
                                };
                            let rw = (hw - inset).max(0.45);
                            let rd = (hd - inset).max(0.45);
                            batch.prism(
                                [
                                    pt(-hw - 0.14, ey, -hd - 0.14),
                                    pt(-hw - 0.14, ey, hd + 0.14),
                                    pt(hw + 0.14, ey, hd + 0.14),
                                    pt(hw + 0.14, ey, -hd - 0.14),
                                ],
                                [
                                    pt(-rw, ey + ch, -rd),
                                    pt(-rw, ey + ch, rd),
                                    pt(rw, ey + ch, rd),
                                    pt(rw, ey + ch, -rd),
                                ],
                                spec.roof_tint,
                            );
                        }
                        _ => {
                            batch.oriented_box(
                                center + Vec3::Y * (h + 0.34),
                                Vec3::new((sx - 0.42).max(0.8), 0.10, (sz - 0.42).max(0.8)),
                                rot,
                                mul_c(spec.roof_tint, 0.78),
                            );
                            if spec.is_podium
                                || spec.roof_grammar == RoofGrammar::SteppedDeco
                                || storeys >= 4
                            {
                                batch.oriented_box(
                                    center + Vec3::Y * (h + 0.34 + ch * 0.55),
                                    Vec3::new(
                                        (sx * 0.48).clamp(1.6, 5.4),
                                        ch * 1.05,
                                        (sz * 0.46).clamp(1.6, 5.0),
                                    ),
                                    rot,
                                    spec.trim_tint,
                                );
                            }
                        }
                    }
                }
            }
            if region.features().modular_variants_v1 {
                let reg = worldgen::regional::core_variant_registry();
                for site in region.modular_variants() {
                    if site.is_open_air || site.min.chunk() != cc {
                        continue;
                    }
                    let Some(theme) = reg.theme(&site.variant.theme_id) else {
                        continue;
                    };
                    let cx_w = (site.min.x + site.max.x) as f32 * 0.5;
                    let cz_w = (site.min.y + site.max.y) as f32 * 0.5;
                    if cx_w < ox
                        || cx_w >= cell_end.x as f32
                        || cz_w < oz
                        || cz_w >= cell_end.y as f32
                    {
                        continue;
                    }
                    let cx_local = cx_w - ox;
                    let cz_local = cz_w - oz;
                    let sx = (site.max.x - site.min.x) as f32;
                    let sz = (site.max.y - site.min.y) as f32;
                    let h = (f32::from(site.variant.storeys.max(1)) * 3.35).max(3.8);
                    let base_y = if region.features().pcg_v2 {
                        region.height_cm(site.min) as f32 * 0.01 - 0.5
                    } else {
                        sample_grid_y(cx_local, cz_local) - 0.1
                    };
                    let wp = theme.palette.wall_primary;
                    let rp = theme.palette.roof;
                    batch.box_at(
                        Vec3::new(cx_local, base_y + h * 0.5, cz_local),
                        Vec3::new(sx, h, sz),
                        color([wp.0, wp.1, wp.2], 1.0),
                    );
                    batch.box_at(
                        Vec3::new(cx_local, base_y + h + 0.25, cz_local),
                        Vec3::new(sx + 0.3, 0.5, sz + 0.3),
                        color([rp.0, rp.1, rp.2], 1.0),
                    );
                }
            }
            if region.features().pcg_v2 {
                for rplan in region.outer_rural_interiors_in_chunk(cc) {
                    if rplan.owner_chunk() != cc {
                        continue;
                    }
                    let bx = rplan.frame.obb.center[0] as f32;
                    let bz = rplan.frame.obb.center[1] as f32;
                    if bx < ox || bx >= cell_end.x as f32 || bz < oz || bz >= cell_end.y as f32 {
                        continue;
                    }
                    let cx_local = bx - ox;
                    let cz_local = bz - oz;
                    let base_y = rplan.elevation_m - 0.12;
                    let hw = rplan.frame.obb.half_extents[0] as f32;
                    let hd = rplan.frame.obb.half_extents[1] as f32;
                    let h = f32::from(rplan.storeys.max(1)) * 2.95;
                    let rot = Quat::from_rotation_y(-(rplan.frame.obb.angle_rad as f32));
                    let (wall_c, roof_c) = match rplan.archetype {
                        worldgen::OuterRuralArchetype::FarmlandHomestead => (
                            color([0.78, 0.74, 0.64], 1.0),
                            color([0.30, 0.27, 0.25], 1.0),
                        ),
                        worldgen::OuterRuralArchetype::TimberBarn => (
                            color([0.56, 0.20, 0.17], 1.0),
                            color([0.24, 0.22, 0.21], 1.0),
                        ),
                        worldgen::OuterRuralArchetype::GrainSiloGranary => (
                            color([0.64, 0.59, 0.50], 1.0),
                            color([0.38, 0.41, 0.44], 1.0),
                        ),
                        worldgen::OuterRuralArchetype::RuralGeneralStore => (
                            color([0.74, 0.64, 0.46], 1.0),
                            color([0.28, 0.31, 0.27], 1.0),
                        ),
                    };
                    batch.oriented_box(
                        Vec3::new(cx_local, base_y + h * 0.5, cz_local),
                        Vec3::new(hw * 2.0, h, hd * 2.0),
                        rot,
                        wall_c,
                    );
                    batch.oriented_box(
                        Vec3::new(cx_local, base_y + h + 0.55, cz_local),
                        Vec3::new(hw * 2.0 + 0.5, 1.1, hd * 2.0 + 0.5),
                        rot,
                        roof_c,
                    );
                }
            }
        }
    }
}

fn emit_ring3_water_and_canopy(
    batch: &mut Batch,
    region: &RegionalWorld,
    cell_origin: Point,
    step: i32,
    n: usize,
    heights_m: &[f32],
    stride: usize,
) {
    let atlas = region.atlas();
    let use_relief = region.features().pcg_v2;
    let water_tint = color([0.29, 0.43, 0.41], 1.0);
    let canopy_dark = color([0.16, 0.27, 0.14], 1.0);
    let canopy_mid = color([0.21, 0.32, 0.18], 1.0);

    for gz in 0..n {
        for gx in 0..n {
            let wx = cell_origin.x + gx as i32 * step + step / 2;
            let wz = cell_origin.y + gz as i32 * step + step / 2;
            let p = Point::new(wx, wz);
            let Some(sample) = atlas.sample(p) else {
                continue;
            };
            let lx = (gx as i32 * step) as f32 + step as f32 * 0.5 - 0.5;
            let lz = (gz as i32 * step) as f32 + step as f32 * 0.5 - 0.5;
            let h_avg = (heights_m[gz * stride + gx]
                + heights_m[gz * stride + gx + 1]
                + heights_m[(gz + 1) * stride + gx]
                + heights_m[(gz + 1) * stride + gx + 1])
                * 0.25;

            if sample.water || sample.land_use == LandUse::Water {
                let water_y = if use_relief {
                    f32::from(sample.elevation_m).max(h_avg + 0.08)
                } else {
                    h_avg + 0.08
                };
                batch.horizontal(
                    Vec3::new(lx, water_y, lz),
                    Vec2::splat(step as f32),
                    water_tint,
                );
            } else if sample.land_use == LandUse::Woodland {
                let h_hash = visual_sample(region.seed(), p);
                let clusters = 2 + (h_hash % 2) as usize;
                for c in 0..clusters {
                    let sub = h_hash.rotate_left((c as u32) * 17);
                    let ox = (((sub & 0xff) as f32 / 255.0) - 0.5) * (step as f32 * 0.55);
                    let oz = ((((sub >> 8) & 0xff) as f32 / 255.0) - 0.5) * (step as f32 * 0.55);
                    let w = 13.0 + ((sub >> 16) & 7) as f32 * 1.4;
                    let h = 8.5 + ((sub >> 20) & 7) as f32 * 0.9;
                    let tint = if (sub & 1) == 0 {
                        canopy_dark
                    } else {
                        canopy_mid
                    };
                    batch.tapered(
                        Vec3::new(lx + ox, h_avg - 0.35, lz + oz),
                        Vec3::new(w, h, w),
                        0.55,
                        tint,
                    );
                }
            }
        }
    }
}

fn resident_signature(views: &std::collections::BTreeMap<ChunkCoord, crate::ChunkView>) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for coord in views.keys() {
        hash ^= (coord.x as i64 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        hash = hash.rotate_left(13);
        hash ^= (coord.y as i64 as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        hash = hash.rotate_left(17);
    }
    hash ^ views.len() as u64
}

fn ensure_distant_root_and_material(
    commands: &mut Commands,
    lod_state: &mut DistantLodState,
    materials: &mut Assets<StandardMaterial>,
) -> (Entity, Handle<StandardMaterial>) {
    let root = match lod_state.root {
        Some(entity) => entity,
        None => {
            let entity = commands
                .spawn((Transform::IDENTITY, Visibility::Inherited))
                .id();
            lod_state.root = Some(entity);
            entity
        }
    };
    let material = match &lod_state.material {
        Some(handle) => handle.clone(),
        None => {
            let handle = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.92,
                reflectance: 0.18,
                metallic: 0.0,
                ..default()
            });
            lod_state.material = Some(handle.clone());
            handle
        }
    };
    (root, material)
}

pub(crate) fn sync_distant_lod(
    mut commands: Commands,
    expedition: Res<Expedition>,
    mut lod_state: ResMut<DistantLodState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    streaming: Option<Res<StreamingState>>,
) {
    let started = Instant::now();
    if lod_state.last_restore_epoch != expedition.view_restore_epoch {
        lod_state.last_restore_epoch = expedition.view_restore_epoch;
        let next_epoch = lod_state
            .request_epoch
            .wrapping_add(1)
            .max(expedition.view_restore_epoch);
        lod_state.advance_epoch(&mut commands, next_epoch);
    }

    if expedition.world.atlas().is_none() {
        if !lod_state.spawned.is_empty() {
            let epoch = lod_state.request_epoch;
            lod_state.advance_epoch(&mut commands, epoch);
        }
        return;
    }

    let (root, material) =
        ensure_distant_root_and_material(&mut commands, &mut lod_state, &mut materials);
    let visible = if subway::below_street(&expedition.world) || expedition.world.player_level() < 0
    {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    commands.entity(root).insert(visible);

    // Rebase existing macro-cell entities using exact `i32` origin subtraction.
    if lod_state.last_render_origin != Some(expedition.render_origin) {
        let render_offset = ground(expedition.render_origin);
        for (&(ring, cell), &(_, entity)) in &lod_state.spawned {
            let size = ring.cell_size_m();
            let world_origin = Point::new(cell.x * size, cell.y * size);
            commands.entity(entity).insert(Transform::from_translation(
                ground(world_origin) - render_offset,
            ));
        }
        lod_state.last_render_origin = Some(expedition.render_origin);
    }

    let player = expedition.world.player();
    let res_sig = resident_signature(&expedition.views);
    let player_cell = Point::new(
        player.x.div_euclid(RING2_CELL_M),
        player.y.div_euclid(RING2_CELL_M),
    );
    // Clean fast-travel reset: a teleport across towns (> 6 Ring-2 cells = > 576 m) advances
    // DistantLodState's request_epoch so stale macro-cells and inflight worker tasks are purged immediately.
    let fast_traveled = lod_state.last_player_cell.is_some_and(|prev| {
        (prev.x - player_cell.x).abs() > 6 || (prev.y - player_cell.y).abs() > 6
    });
    if fast_traveled {
        lod_state.fast_travel_resets = lod_state.fast_travel_resets.saturating_add(1);
        let next_epoch = lod_state.request_epoch.wrapping_add(1);
        lod_state.advance_epoch(&mut commands, next_epoch);
        lod_state.last_render_origin = Some(expedition.render_origin);
    }
    if let WorldSource::Region(region) = expedition.world.worldgen()
        && region.features().pcg_v2
        && (lod_state.active_town_index.is_none() || fast_traveled)
    {
        let batches = region.town_streaming_batch_descriptors_24();
        if let Some(nearest) = batches.iter().min_by_key(|b| {
            let dx = i64::from(b.center.x - player.x);
            let dy = i64::from(b.center.y - player.y);
            dx * dx + dy * dy
        }) {
            lod_state.active_town_index = Some(nearest.town_index);
            lod_state.active_ring3_draw_calls = nearest.merged_ring3_draw_calls.min(24);
        }
    }
    let resident_changed = lod_state.last_resident_sig != res_sig;
    if lod_state.last_player_cell != Some(player_cell) {
        lod_state.last_player_cell = Some(player_cell);
    }
    if resident_changed {
        lod_state.last_resident_sig = res_sig;
    }
    let stale_spawned = lod_state.update_desired_with_hysteresis(player);
    for id in stale_spawned {
        if let Some((_, entity)) = lod_state.spawned.remove(&id) {
            commands.entity(entity).try_despawn();
            lod_state.evictions = lod_state.evictions.saturating_add(1);
        }
    }

    // Commit completed Ring 2 / Ring 3 meshes within frame budget.
    let render_offset = ground(expedition.render_origin);
    let commit_cell = |commands: &mut Commands,
                       lod_state: &mut DistantLodState,
                       meshes: &mut Assets<Mesh>,
                       built: BuiltDistantCell| {
        let id = (built.key.ring, built.key.cell);
        if let Some((_, prev_entity)) = lod_state.spawned.remove(&id) {
            commands.entity(prev_entity).try_despawn();
        }
        let entity = if let Some(mesh) = built.mesh {
            let mut entity_cmd = commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(ground(built.world_origin) - render_offset),
                Visibility::Inherited,
                NotShadowCaster,
                ChildOf(root),
            ));
            if let Some(bounds) = built.bounds {
                entity_cmd.insert(bounds);
            }
            let parent_id = entity_cmd.id();
            if let Some(bmesh) = built.building_mesh {
                commands.spawn((
                    Mesh3d(meshes.add(bmesh)),
                    MeshMaterial3d(material.clone()),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ChildOf(parent_id),
                ));
            }
            parent_id
        } else if let Some(bmesh) = built.building_mesh {
            commands
                .spawn((
                    Mesh3d(meshes.add(bmesh)),
                    MeshMaterial3d(material.clone()),
                    Transform::from_translation(ground(built.world_origin) - render_offset),
                    Visibility::Inherited,
                    ChildOf(root),
                ))
                .id()
        } else {
            commands
                .spawn((
                    Transform::from_translation(ground(built.world_origin) - render_offset),
                    Visibility::Hidden,
                    ChildOf(root),
                ))
                .id()
        };
        lod_state.spawned.insert(id, (built.key, entity));
    };

    // Commit completed Ring 2 / Ring 3 meshes within frame budget.
    for built in lod_state.poll_completed(started) {
        commit_cell(&mut commands, &mut lod_state, &mut meshes, built);
    }

    // Share the live immutable `Arc<WorldSource>` directly (zero duplicate regional world rebuild,
    // preserving exact `WorldFeatures` including `non_grid_towns`, `venues_v2`, and `megaprojects`).
    let worker_source = expedition.world.shared_worldgen();
    let excluded_chunks: Vec<ChunkCoord> = expedition.views.keys().copied().collect();

    // Synchronously seed nearby Ring-2 cells (and inner Ring-3 when zoomed far out) on frame 1 or
    // during synchronous offscreen capture so zoomed-out views never degrade into a floating 5x5
    // Ring-1 mini-map surrounded by empty black clear void.
    let sync_mode = streaming.is_none();
    let initial_seed = lod_state.spawned.is_empty();
    if (sync_mode || initial_seed || resident_changed)
        && let WorldSource::Region(region) = worker_source.as_ref()
    {
        let only_resident = !sync_mode && !initial_seed;
        let r2_reach = if expedition.zoom >= 2.2 {
            520_i64
        } else {
            320_i64
        };
        let r3_reach = if expedition.zoom >= 5.0 {
            1_150_i64
        } else {
            0_i64
        };
        let mut sync_keys: Vec<DistantCellKey> = Vec::new();
        for (&(ring, cell), &border_mask) in &lod_state.desired {
            let reach = match ring {
                LodRing::Ring2 => r2_reach,
                LodRing::Ring3 => r3_reach,
            };
            if reach == 0 {
                continue;
            }
            let (min, max) = cell_world_bounds(ring, cell);
            let cx = i64::from((min.x + max.x) / 2 - player.x);
            let cz = i64::from((min.y + max.y) / 2 - player.y);
            if cx * cx + cz * cz > reach * reach {
                continue;
            }
            let touches_resident = ring == LodRing::Ring2
                && resident_changed
                && excluded_chunks.iter().any(|cc| {
                    let o = cc.origin();
                    o.x + CHUNK_SIZE > min.x
                        && o.x < max.x
                        && o.y + CHUNK_SIZE > min.y
                        && o.y < max.y
                });
            if only_resident && !touches_resident {
                continue;
            }
            let up_to_date = !touches_resident
                && lod_state.spawned.get(&(ring, cell)).is_some_and(|(k, _)| {
                    k.border_mask == border_mask && k.request_epoch == lod_state.request_epoch
                });
            if !up_to_date {
                sync_keys.push(DistantCellKey {
                    ring,
                    cell,
                    border_mask,
                    request_epoch: lod_state.request_epoch,
                });
            }
        }
        for key in sync_keys {
            let excluded = if key.ring == LodRing::Ring2 {
                excluded_chunks.as_slice()
            } else {
                &[]
            };
            let built = build_distant_cell_cpu(region, key, excluded);
            lod_state.total_committed_cells += 1;
            commit_cell(&mut commands, &mut lod_state, &mut meshes, built);
        }
        if sync_mode {
            return;
        }
    }

    // Enqueue missing or border-updated Ring 2 / Ring 3 cells nearest-first onto `AsyncComputeTaskPool`.
    // Interleave Ring 2 (terrain + roads + building massing) and Ring 3 (distant DEM + water + canopy)
    // so the >= 1.5 km horizon streams in immediately alongside Ring 2.
    let mut missing_r2: Vec<(i64, Point, u8)> = Vec::new();
    let mut missing_r3: Vec<(i64, Point, u8)> = Vec::new();
    for (&(ring, cell), &border_mask) in &lod_state.desired {
        let up_to_date = lod_state.spawned.get(&(ring, cell)).is_some_and(|(k, _)| {
            k.border_mask == border_mask && k.request_epoch == lod_state.request_epoch
        });
        if up_to_date {
            continue;
        }
        let key = DistantCellKey {
            ring,
            cell,
            border_mask,
            request_epoch: lod_state.request_epoch,
        };
        if lod_state.inflight.contains_key(&key) || lod_state.ready.iter().any(|b| b.key == key) {
            continue;
        }
        let (min, max) = cell_world_bounds(ring, cell);
        let cx = (min.x + max.x) / 2;
        let cz = (min.y + max.y) / 2;
        let dx = i64::from(cx - player.x);
        let dz = i64::from(cz - player.y);
        let dist_sq = dx * dx + dz * dz;
        match ring {
            LodRing::Ring2 => missing_r2.push((dist_sq, cell, border_mask)),
            LodRing::Ring3 => missing_r3.push((dist_sq, cell, border_mask)),
        }
    }
    missing_r2.sort_unstable_by_key(|a| (a.0, a.1.x, a.1.y));
    missing_r3.sort_unstable_by_key(|a| (a.0, a.1.x, a.1.y));

    let mut missing: Vec<(LodRing, Point, u8)> =
        Vec::with_capacity(missing_r2.len() + missing_r3.len());
    let mut i2 = 0;
    let mut i3 = 0;
    while i2 < missing_r2.len() || i3 < missing_r3.len() {
        for _ in 0..2 {
            if i2 < missing_r2.len() {
                let (_, cell, mask) = missing_r2[i2];
                missing.push((LodRing::Ring2, cell, mask));
                i2 += 1;
            }
        }
        if i3 < missing_r3.len() {
            let (_, cell, mask) = missing_r3[i3];
            missing.push((LodRing::Ring3, cell, mask));
            i3 += 1;
        }
    }

    let pool = AsyncComputeTaskPool::get_or_init(crate::streaming::fallback_async_pool);
    for (ring, cell, border_mask) in missing {
        if lod_state.inflight.len() >= crate::streaming::worker_queue_limit(MAX_INFLIGHT_LOD_TASKS)
        {
            break;
        }
        let key = DistantCellKey {
            ring,
            cell,
            border_mask,
            request_epoch: lod_state.request_epoch,
        };
        let source_ref = Arc::clone(&worker_source);
        let excluded = if ring == LodRing::Ring2 {
            excluded_chunks.clone()
        } else {
            Vec::new()
        };
        let task = pool.spawn(async move {
            let WorldSource::Region(region) = source_ref.as_ref() else {
                return BuiltDistantCell {
                    key,
                    world_origin: key.world_origin(),
                    mesh: None,
                    building_mesh: None,
                    bounds: None,
                    vertex_count: 0,
                    triangle_count: 0,
                };
            };
            build_distant_cell_cpu(region, key, &excluded)
        });
        let _ = lod_state.try_spawn_cell_future(key, task);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn ring2_and_ring3_cover_500m_to_1500m_with_shared_border_vertices() {
        let region = RegionalWorld::new_v2(42).expect("v300 world");
        let player = region.spawn();
        let cells = desired_ring_cells(player);

        let mut r2_min = Point::new(i32::MAX, i32::MAX);
        let mut r2_max = Point::new(i32::MIN, i32::MIN);
        let mut r3_min = Point::new(i32::MAX, i32::MAX);
        let mut r3_max = Point::new(i32::MIN, i32::MIN);

        let mut r2_map = FxHashMap::default();
        let mut r3_map = FxHashMap::default();
        for &(ring, cell, border_mask) in &cells {
            let (bmin, bmax) = cell_world_bounds(ring, cell);
            match ring {
                LodRing::Ring2 => {
                    r2_min.x = r2_min.x.min(bmin.x);
                    r2_min.y = r2_min.y.min(bmin.y);
                    r2_max.x = r2_max.x.max(bmax.x);
                    r2_max.y = r2_max.y.max(bmax.y);
                    r2_map.insert(cell, border_mask);
                }
                LodRing::Ring3 => {
                    r3_min.x = r3_min.x.min(bmin.x);
                    r3_min.y = r3_min.y.min(bmin.y);
                    r3_max.x = r3_max.x.max(bmax.x);
                    r3_max.y = r3_max.y.max(bmax.y);
                    r3_map.insert(cell, border_mask);
                }
            }
        }

        // Verify >= 500 m coverage for Ring 2 and >= 1.5 km horizon for Ring 3 in all 4 directions.
        assert!(player.x - r2_min.x >= RING2_OUTER_RADIUS_M);
        assert!(r2_max.x - player.x >= RING2_OUTER_RADIUS_M);
        assert!(player.y - r2_min.y >= RING2_OUTER_RADIUS_M);
        assert!(r2_max.y - player.y >= RING2_OUTER_RADIUS_M);

        assert!(player.x - r3_min.x >= RING3_OUTER_RADIUS_M);
        assert!(r3_max.x - player.x >= RING3_OUTER_RADIUS_M);
        assert!(player.y - r3_min.y >= RING3_OUTER_RADIUS_M);
        assert!(r3_max.y - player.y >= RING3_OUTER_RADIUS_M);

        // Pick a Ring 2 east-border cell and its adjoining Ring 3 neighbor and verify shared border vertices.
        let (&r2_east_cell, &border_mask) = r2_map
            .iter()
            .find(|(_, mask)| **mask == (1 << 1))
            .expect("pure east-border Ring 2 cell");
        let r3_neighbor = Point::new(
            (r2_east_cell.x + 1).div_euclid(4),
            r2_east_cell.y.div_euclid(4),
        );
        assert!(r3_map.contains_key(&r3_neighbor));

        let r2_built = build_distant_cell_cpu(
            &region,
            DistantCellKey {
                ring: LodRing::Ring2,
                cell: r2_east_cell,
                border_mask,
                request_epoch: 0,
            },
            &[],
        );
        let r3_built = build_distant_cell_cpu(
            &region,
            DistantCellKey {
                ring: LodRing::Ring3,
                cell: r3_neighbor,
                border_mask: 0,
                request_epoch: 0,
            },
            &[],
        );

        let extract_world_edge =
            |built: &BuiltDistantCell, target_world_x: f32| -> Vec<(i32, i32)> {
                let mesh = built.mesh.as_ref().expect("mesh");
                let Some(VertexAttributeValues::Float32x3(pos)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("missing positions");
                };
                let mut pts: Vec<(i32, i32)> = pos
                    .iter()
                    .filter(|p| (p[0] + built.world_origin.x as f32 - target_world_x).abs() < 1e-3)
                    .map(|p| {
                        (
                            ((p[2] + built.world_origin.y as f32) * 100.0).round() as i32,
                            (p[1] * 100.0).round() as i32,
                        )
                    })
                    .collect();
                pts.sort_unstable();
                pts.dedup();
                pts
            };

        let seam_x = (r2_east_cell.x + 1) as f32 * RING2_CELL_M as f32 - 0.5;
        let r2_edge = extract_world_edge(&r2_built, seam_x);
        let r3_edge = extract_world_edge(&r3_built, seam_x);
        assert!(!r2_edge.is_empty());
        assert!(!r3_edge.is_empty());
        // Every Ring 3 seam corner at 48 m spacing inside this Ring 2 cell's Z span matches Ring 2.
        let r2_z_min = (r2_east_cell.y * RING2_CELL_M) * 100 - 50;
        let r2_z_max = ((r2_east_cell.y + 1) * RING2_CELL_M) * 100 - 50;
        for pt in r3_edge
            .iter()
            .filter(|(z, _)| *z >= r2_z_min && *z <= r2_z_max)
        {
            assert!(
                r2_edge.contains(pt),
                "Ring 3 seam corner {pt:?} missing from Ring 2 east edge {r2_edge:?}"
            );
        }
    }

    #[test]
    fn distant_lod_bounds_inflight_tasks_and_drops_stale_epoch_results() {
        let pool = AsyncComputeTaskPool::get_or_init(crate::streaming::fallback_async_pool);
        let mut state = DistantLodState::default();
        for x in 0..12 {
            let key = DistantCellKey {
                ring: LodRing::Ring2,
                cell: Point::new(x, 0),
                border_mask: 0,
                request_epoch: 0,
            };
            let accepted = state.try_spawn_cell_future(
                key,
                pool.spawn(async move {
                    BuiltDistantCell {
                        key,
                        world_origin: key.world_origin(),
                        mesh: None,
                        building_mesh: None,
                        bounds: None,
                        vertex_count: 0,
                        triangle_count: 0,
                    }
                }),
            );
            assert_eq!(
                accepted,
                x < crate::streaming::worker_queue_limit(MAX_INFLIGHT_LOD_TASKS) as i32
            );
        }
        assert_eq!(
            state.inflight_len(),
            crate::streaming::worker_queue_limit(MAX_INFLIGHT_LOD_TASKS)
        );

        // Stale epoch cancellation
        let mut app = App::new();
        let mut cmds = app.world_mut().commands();
        state.advance_epoch(&mut cmds, 1);
        assert_eq!(state.inflight_len(), 0);
        let stale_key = DistantCellKey {
            ring: LodRing::Ring3,
            cell: Point::new(1, 1),
            border_mask: 0,
            request_epoch: 0,
        };
        assert!(state.try_spawn_cell_future(
            stale_key,
            pool.spawn(async move {
                BuiltDistantCell {
                    key: stale_key,
                    world_origin: stale_key.world_origin(),
                    mesh: None,
                    building_mesh: None,
                    bounds: None,
                    vertex_count: 0,
                    triangle_count: 0,
                }
            }),
        ));
        for _ in 0..300 {
            std::thread::sleep(Duration::from_millis(10));
            let committed = state.poll_completed(Instant::now());
            assert!(committed.is_empty());
            if state.dropped_stale_tasks() == 1 {
                break;
            }
        }
        assert_eq!(state.dropped_stale_tasks(), 1);
    }

    #[test]
    fn distant_lod_hysteresis_zero_flickers_on_10x_boundary_oscillation() {
        // Initial deterministic cell set matches `desired_ring_cells`.
        let start = Point::new(15, 0);
        let (anchor0, init_cells) = desired_ring_cells_with_hysteresis(start, None);
        assert_eq!(init_cells, desired_ring_cells(start));

        let mut state = DistantLodState::default();
        assert!(state.update_desired_with_hysteresis(start).is_empty());
        assert_eq!(state.anchor_c3(), Some(anchor0));

        // Seed synthetic spawned handles for all initial desired cells.
        let mut world = World::new();
        for (&(ring, cell), &border_mask) in &state.desired {
            let entity = world.spawn_empty().id();
            state.spawned.insert(
                (ring, cell),
                (
                    DistantCellKey {
                        ring,
                        cell,
                        border_mask,
                        request_epoch: 0,
                    },
                    entity,
                ),
            );
        }

        // 10x oscillations across chunk seams (`15 <-> 16`, `23 <-> 24`), Ring-2 seam (`95 <-> 96`),
        // and Ring-3 midpoint (`191 <-> 192`) trigger 0 anchor shifts and 0 evictions.
        let seams = [
            (15, 16),
            (CHUNK_SIZE - 1, CHUNK_SIZE),
            (RING2_CELL_M - 1, RING2_CELL_M),
            (RING3_CELL_M / 2 - 1, RING3_CELL_M / 2),
        ];
        for &(xa, xb) in &seams {
            for _ in 0..10 {
                let ev_a = state.update_desired_with_hysteresis(Point::new(xa, 0));
                assert!(ev_a.is_empty(), "evicted at x={xa}");
                assert_eq!(state.anchor_c3(), Some(anchor0));

                let ev_b = state.update_desired_with_hysteresis(Point::new(xb, 0));
                assert!(ev_b.is_empty(), "evicted at x={xb}");
                assert_eq!(state.anchor_c3(), Some(anchor0));
            }
        }

        // Coverage right at the hysteresis edge (`192 + 48 = 240 m`) still exceeds Ring 2 & Ring 3 radii.
        let edge_x = RING3_CELL_M / 2 + DISTANT_LOD_HYSTERESIS_M;
        assert_eq!(
            distant_lod_anchor(Point::new(edge_x, 0), Some(anchor0)),
            anchor0
        );
        let mut r2_max_x = i32::MIN;
        let mut r3_max_x = i32::MIN;
        for &(ring, cell, _) in &init_cells {
            let (_, bmax) = cell_world_bounds(ring, cell);
            match ring {
                LodRing::Ring2 => r2_max_x = r2_max_x.max(bmax.x),
                LodRing::Ring3 => r3_max_x = r3_max_x.max(bmax.x),
            }
        }
        assert!(r2_max_x - edge_x >= RING2_OUTER_RADIUS_M);
        assert!(r3_max_x - edge_x >= RING3_OUTER_RADIUS_M);

        // Stepping past `edge_x` (`241`) shifts anchor once to `(1, 0)`, then 10x oscillation
        // `240 <-> 241` triggers 0 further shifts and 0 evictions, while outer Ring-3 margin
        // retains the 1-cell trailing Ring-3 border without overlapping Ring 2.
        let shifted = state.update_desired_with_hysteresis(Point::new(edge_x + 1, 0));
        assert_eq!(state.anchor_c3(), Some(Point::new(1, 0)));
        assert!(!shifted.is_empty());
        for id in &shifted {
            state.spawned.remove(id);
        }
        assert!(
            state.should_retain_spawned_cell(LodRing::Ring3, Point::new(-8, 0)),
            "trailing Ring-3 cell within 1-cell hysteresis margin should be retained"
        );
        assert!(
            !state.should_retain_spawned_cell(LodRing::Ring3, Point::new(-9, 0)),
            "Ring-3 cell beyond 1-cell hysteresis margin should be evicted"
        );
        assert!(
            !state.should_retain_spawned_cell(LodRing::Ring2, Point::new(-8, 0)),
            "old Ring-2 cells transitioning into Ring-3 must not overlap Ring-3"
        );
        for _ in 0..10 {
            assert!(
                state
                    .update_desired_with_hysteresis(Point::new(edge_x, 0))
                    .is_empty()
            );
            assert_eq!(state.anchor_c3(), Some(Point::new(1, 0)));
            assert!(
                state
                    .update_desired_with_hysteresis(Point::new(edge_x + 1, 0))
                    .is_empty()
            );
            assert_eq!(state.anchor_c3(), Some(Point::new(1, 0)));
        }
    }
}
