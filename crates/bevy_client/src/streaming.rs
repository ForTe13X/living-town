//! Bounded `AsyncComputeTaskPool` streaming, epoch cancellation, origin rebasing, and visited LRU.
#![warn(clippy::unwrap_used)]

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, futures_lite::future};
use rustc_hash::{FxHashMap, FxHashSet};
use sandbox_world::{PrecipitationState, Sandbox, WeatherKind, WorldSource};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};
use worldgen::ecology::{EcologyChunk, HabitatCover, HabitatGround};
use worldgen::regional::{
    HABITAT_COVER_REGION_GENERATOR_VERSION, HIGHSTREET_COVER_REGION_GENERATOR_VERSION,
    HighStreetCover, RegionalWorld, TerrainSurface,
};
use worldgen::{CHUNK_SIZE, Chunk, ChunkCoord, Point, Terrain, Tile};

use crate::{
    ChunkView, Expedition, LOAD_BUDGET, REBASE_DISTANCE, SimSet,
    assembly_view::{
        self, BuiltChunk, ChunkBuildConfig, Lod, ViewAssets, build_chunk_cpu, commit_built_chunk,
        draw_chunk, ground, ground_rel, outdoors, subway,
    },
    native_movie, scene_kit, site_observation,
};

pub const MAX_INFLIGHT_CHUNK_TASKS: usize = 8;
pub const MAX_INFLIGHT_MESH_TASKS: usize = 8;
pub const MAX_MAIN_COMMITS_PER_FRAME: usize = 4;
/// Hard cap on synchronous main-thread `draw_chunk` calls per frame for regional worlds
/// (used ONLY when `player_chunk` is missing; all `is_dirty`/cutaway rebuilds run async).
pub const MAX_SYNC_DRAW_CHUNKS_PER_FRAME: usize = 1;
pub const MAIN_COMMIT_BUDGET: Duration = Duration::from_micros(500);
/// Elevated commit cap & budget (`<= 1.5 ms`) during high-speed driving or multi-km tours.
pub const HIGH_SPEED_MAX_MAIN_COMMITS_PER_FRAME: usize = 8;
pub const HIGH_SPEED_MAIN_COMMIT_BUDGET: Duration = Duration::from_micros(1_500);
/// Velocity-proportional vehicle lookahead bounds (`40–120 m`).
pub const VEHICLE_LOOKAHEAD_MIN_M: f32 = 40.0;
pub const VEHICLE_LOOKAHEAD_MAX_M: f32 = 120.0;
pub const MAX_VISITED_CHUNKS: usize = 4_096;
pub const CLIENT_STREAM_RADIUS: i32 = sandbox_world::STREAM_RADIUS;
/// Hysteresis retention radius for client chunk views (`STREAM_RADIUS + 1`).
pub const CLIENT_UNLOAD_RADIUS: i32 = sandbox_world::UNLOAD_RADIUS;

/// Returns `true` while an already-loaded chunk `coord` stays within the client unload
/// hysteresis radius (`CLIENT_UNLOAD_RADIUS = CLIENT_STREAM_RADIUS + 1`) around `center`.
#[inline]
pub const fn chunk_within_unload_hysteresis(coord: ChunkCoord, center: ChunkCoord) -> bool {
    let dx = coord.x.saturating_sub(center.x);
    let dy = coord.y.saturating_sub(center.y);
    let rx = if dx < 0 { dx.saturating_neg() } else { dx };
    let ry = if dy < 0 { dy.saturating_neg() } else { dy };
    let range = if rx > ry { rx } else { ry };
    range <= CLIENT_UNLOAD_RADIUS
}

/// Used only before the plugin group exists, e.g. in standalone tests.
pub(crate) fn fallback_async_pool() -> bevy::tasks::TaskPool {
    bevy::tasks::TaskPoolBuilder::new()
        .num_threads(1)
        .stack_size(crate::TASK_POOL_STACK_SIZE_BYTES)
        .build()
}

/// Limit outstanding work per stream to one job per available async worker.
/// Each stream keeps a slot, including on single-worker systems.
pub(crate) fn worker_queue_limit(hard_limit: usize) -> usize {
    AsyncComputeTaskPool::try_get().map_or(1, |pool| pool.thread_num().clamp(1, hard_limit))
}

#[derive(Clone, Debug, Default)]
pub struct VisitedChunks {
    order: VecDeque<ChunkCoord>,
    set: FxHashSet<ChunkCoord>,
}

impl VisitedChunks {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, coord: ChunkCoord) -> bool {
        if !self.set.insert(coord) {
            return false;
        }
        if self.order.len() >= MAX_VISITED_CHUNKS {
            while self.order.len() >= MAX_VISITED_CHUNKS {
                if let Some(oldest) = self.order.pop_front() {
                    self.set.remove(&oldest);
                }
            }
        }
        self.order.push_back(coord);
        true
    }

    pub fn contains(&self, coord: &ChunkCoord) -> bool {
        self.set.contains(coord)
    }

    pub fn len(&self) -> usize {
        self.set.len()
    }

    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }

    pub fn clear(&mut self) {
        self.order.clear();
        self.set.clear();
    }
}

impl<const N: usize> From<[ChunkCoord; N]> for VisitedChunks {
    fn from(coords: [ChunkCoord; N]) -> Self {
        coords.into_iter().collect()
    }
}

impl FromIterator<ChunkCoord> for VisitedChunks {
    fn from_iter<T: IntoIterator<Item = ChunkCoord>>(iter: T) -> Self {
        let mut visited = Self::new();
        for coord in iter {
            visited.insert(coord);
        }
        visited
    }
}

#[derive(Resource, Default, Clone, Debug)]
pub struct StreamTelemetry {
    pub tour_active: bool,
    pub tour_lookahead: Option<Point>,
    pub travel_speed_mps: f32,
    pub last_work_elapsed: Option<Duration>,
    pub last_rebuilt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChunkTaskKey {
    pub coord: ChunkCoord,
    pub lod: Lod,
    pub request_epoch: u64,
}

#[derive(Clone)]
pub struct AsyncChunkPayload {
    pub key: ChunkTaskKey,
    pub chunk: Chunk,
    pub terrain_surface: Option<Arc<TerrainSurface>>,
    pub ecology: EcologyChunk,
    pub habitat_cover: HabitatCover,
}

#[derive(Clone, Debug)]
pub struct OutdoorPrebuiltChunk {
    pub key: ChunkTaskKey,
    pub habitat: Option<EcologyChunk>,
    pub lower_cover: Option<HabitatCover>,
    pub lower_cover_mesh: Option<Mesh>,
    pub highstreet_cover: Option<HighStreetCover>,
    pub highstreet_cover_mesh: Option<Mesh>,
    pub front_garden_cells: FxHashSet<Point>,
}

/// Snapshot of read-only tile/fringe state around one chunk for off-thread `AsyncComputeTaskPool` work.
struct OutdoorSnapshot {
    key: ChunkTaskKey,
    seed: u64,
    version: u32,
    fixture_tier: scene_kit::FixtureTier,
    tiles: Vec<Tile>,
    fringe: Vec<bool>,
    lower_cover: Option<HabitatCover>,
    highstreet_cover: Option<HighStreetCover>,
    relief: Option<Arc<TerrainSurface>>,
    front_garden_cells: FxHashSet<Point>,
}

impl OutdoorSnapshot {
    fn tile_at(&self, point: Point) -> Tile {
        let origin = self.key.coord.origin();
        let dx = point.x - (origin.x - 1);
        let dy = point.y - (origin.y - 1);
        let stride = CHUNK_SIZE + 2;
        if (0..stride).contains(&dx) && (0..stride).contains(&dy) {
            self.tiles[(dy * stride + dx) as usize]
        } else {
            Tile {
                terrain: Terrain::Water,
                feature: None,
                elevation: 0,
            }
        }
    }

    fn fringe_at(&self, point: Point) -> bool {
        let origin = self.key.coord.origin();
        let dx = point.x - (origin.x - 1);
        let dy = point.y - (origin.y - 1);
        let stride = CHUNK_SIZE + 2;
        (0..stride).contains(&dx)
            && (0..stride).contains(&dy)
            && self.fringe[(dy * stride + dx) as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AsyncWeatherSignature {
    kind: WeatherKind,
    precipitation_state: PrecipitationState,
    ambient_temp_c_tenths: i16,
    season_day: u16,
    snow_active: bool,
    puddle_bucket: u8,
}

impl AsyncWeatherSignature {
    fn capture(world: &Sandbox, hours_since_rain: Option<f32>) -> Self {
        let weather = world.weather();
        let snow_active =
            assembly_view::non_grid::evaluate_active_winter_snow(world, 24.0, 0).active;
        let puddle_bucket = (assembly_view::non_grid::evaluate_active_wet_puddles_with_drying(
            world,
            hours_since_rain,
        )
        .coverage_01
            * 5.0)
            .round() as u8;
        Self {
            kind: weather.kind,
            precipitation_state: weather.precipitation_state,
            ambient_temp_c_tenths: weather.ambient_temp_c_tenths,
            season_day: weather.season_day,
            snow_active,
            puddle_bucket,
        }
    }
}

#[derive(Resource, Default)]
pub struct StreamingState {
    request_epoch: u64,
    desired: FxHashSet<ChunkCoord>,
    inflight_chunks: FxHashMap<ChunkTaskKey, Task<Option<AsyncChunkPayload>>>,
    inflight_meshes: FxHashMap<ChunkTaskKey, Task<Option<Box<OutdoorPrebuiltChunk>>>>,
    inflight_chunk_builds: FxHashMap<ChunkTaskKey, Task<Box<BuiltChunk>>>,
    inflight_resident_chunks: FxHashMap<ChunkCoord, Task<Chunk>>,
    ready_chunks: VecDeque<AsyncChunkPayload>,
    ready_outdoors: FxHashMap<ChunkCoord, OutdoorPrebuiltChunk>,
    ready_chunk_builds: VecDeque<(ChunkTaskKey, Box<BuiltChunk>)>,
    authoritative_only: bool,
    async_world: Option<Arc<Sandbox>>,
    async_weather_sig: Option<AsyncWeatherSignature>,
    async_scenery_rev: Option<u64>,
    rural_cutaway_states: FxHashMap<u64, bool>,
    last_rural_check: Option<(Point, usize, bool)>,
    edited_chunks: FxHashSet<ChunkCoord>,
    dropped_stale_tasks: u64,
    total_committed_chunks: u64,
    total_committed_meshes: u64,
}

impl StreamingState {
    pub fn request_epoch(&self) -> u64 {
        self.request_epoch
    }

    pub fn advance_epoch(&mut self, epoch: u64) {
        self.request_epoch = epoch;
        self.desired.clear();
        self.inflight_chunks.clear();
        self.inflight_meshes.clear();
        self.inflight_chunk_builds.clear();
        self.inflight_resident_chunks.clear();
        self.ready_chunks.clear();
        self.ready_outdoors.clear();
        self.ready_chunk_builds.clear();
        self.edited_chunks.clear();
        self.authoritative_only = false;
        self.async_world = None;
        self.async_weather_sig = None;
        self.async_scenery_rev = None;
        self.rural_cutaway_states.clear();
        self.last_rural_check = None;
    }

    pub fn mark_chunk_edited(&mut self, coord: ChunkCoord) {
        // Never forget which cells need live state just to reclaim bookkeeping.
        if self.authoritative_only || self.edited_chunks.contains(&coord) {
            return;
        }
        if self.edited_chunks.len() >= MAX_VISITED_CHUNKS {
            self.authoritative_only = true;
            self.edited_chunks.clear();
            self.async_world = None;
            self.inflight_chunk_builds.clear();
            self.inflight_meshes.clear();
            self.ready_chunk_builds.clear();
            self.ready_outdoors.clear();
        } else {
            self.edited_chunks.insert(coord);
            // The worker was built from a snapshot predating this edit.
            self.inflight_chunk_builds
                .retain(|key, _| key.coord != coord);
            self.inflight_meshes.retain(|key, _| key.coord != coord);
            self.ready_chunk_builds
                .retain(|(key, _)| key.coord != coord);
            self.ready_outdoors.remove(&coord);
        }
    }

    pub(crate) fn invalidate_chunk_tasks(&mut self, coord: ChunkCoord) {
        self.inflight_chunk_builds
            .retain(|key, _| key.coord != coord);
        self.inflight_meshes.retain(|key, _| key.coord != coord);
        self.ready_chunk_builds
            .retain(|(key, _)| key.coord != coord);
        self.ready_outdoors.remove(&coord);
    }

    pub fn is_chunk_edited(&self, coord: ChunkCoord) -> bool {
        self.authoritative_only || self.edited_chunks.contains(&coord)
    }

    pub fn mark_desired(&mut self, coords: impl IntoIterator<Item = ChunkCoord>) {
        self.desired.clear();
        self.desired.extend(coords);
    }

    pub fn insert_desired(&mut self, coord: ChunkCoord) {
        self.desired.insert(coord);
    }

    pub fn desired_contains(&self, coord: ChunkCoord) -> bool {
        self.desired.contains(&coord)
    }

    pub fn inflight_chunk_len(&self) -> usize {
        self.inflight_chunks.len()
    }

    pub fn inflight_mesh_len(&self) -> usize {
        self.inflight_meshes.len()
    }

    pub fn ready_chunk_len(&self) -> usize {
        self.ready_chunks.len()
    }

    pub fn ready_outdoor_len(&self) -> usize {
        self.ready_outdoors.len()
    }

    pub fn dropped_stale_tasks(&self) -> u64 {
        self.dropped_stale_tasks
    }

    pub fn total_committed_chunks(&self) -> u64 {
        self.total_committed_chunks
    }

    pub fn total_committed_meshes(&self) -> u64 {
        self.total_committed_meshes
    }

    pub(crate) fn async_world(&self) -> Option<&Arc<Sandbox>> {
        self.async_world.as_ref()
    }

    pub fn has_outdoor_in_flight(&self, coord: ChunkCoord, lod: Lod, request_epoch: u64) -> bool {
        self.inflight_meshes.contains_key(&ChunkTaskKey {
            coord,
            lod,
            request_epoch,
        })
    }

    pub fn take_outdoor(
        &mut self,
        coord: ChunkCoord,
        lod: Lod,
        request_epoch: u64,
    ) -> Option<OutdoorPrebuiltChunk> {
        let entry = self.ready_outdoors.remove(&coord)?;
        if entry.key.request_epoch == request_epoch && entry.key.lod == lod {
            Some(entry)
        } else {
            self.dropped_stale_tasks = self.dropped_stale_tasks.saturating_add(1);
            None
        }
    }

    /// Spawn a bounded async task over `Arc<RegionalWorld>` computing chunk data, terrain surface,
    /// ecology, and habitat cover on `AsyncComputeTaskPool`.
    pub fn try_spawn_regional_chunk_task(
        &mut self,
        region: Arc<RegionalWorld>,
        coord: ChunkCoord,
        lod: Lod,
    ) -> bool {
        if self.inflight_chunks.len() >= worker_queue_limit(MAX_INFLIGHT_CHUNK_TASKS) {
            return false;
        }
        let key = ChunkTaskKey {
            coord,
            lod,
            request_epoch: self.request_epoch,
        };
        if self.inflight_chunks.contains_key(&key) {
            return false;
        }
        self.desired.insert(coord);
        let task = AsyncComputeTaskPool::get().spawn(async move {
            let chunk = region.chunk(coord);
            let terrain_surface = region.terrain_surface(coord);
            let seed = region.seed();
            let ecology = EcologyChunk::generate_with_fringe(
                seed,
                coord,
                |p| Some(region.tile(p)),
                |p| region.tile(p).feature.is_none(),
            );
            let atlas = region.atlas();
            let habitat_cover = HabitatCover::generate_for_version(
                seed,
                coord,
                &ecology.canopy,
                region.version(),
                |p| {
                    let climate = atlas.climate_at(p)?;
                    let tile = region.tile(p);
                    matches!(
                        tile.terrain,
                        Terrain::Grass | Terrain::Field | Terrain::Sand
                    )
                    .then_some(HabitatGround {
                        tile,
                        climate,
                        water: matches!(tile.terrain, Terrain::Water | Terrain::Bridge),
                        reserved: false,
                    })
                },
            );
            Some(AsyncChunkPayload {
                key,
                chunk,
                terrain_surface,
                ecology,
                habitat_cover,
            })
        });
        self.inflight_chunks.insert(key, task);
        true
    }

    /// Spawn a bounded async chunk task using any caller-provided future (used by tests and custom workers).
    pub fn try_spawn_chunk_future(
        &mut self,
        key: ChunkTaskKey,
        task: Task<Option<AsyncChunkPayload>>,
    ) -> bool {
        if self.inflight_chunks.len() >= worker_queue_limit(MAX_INFLIGHT_CHUNK_TASKS)
            || self.inflight_chunks.contains_key(&key)
        {
            return false;
        }
        self.desired.insert(key.coord);
        self.inflight_chunks.insert(key, task);
        true
    }

    /// Snapshot an active sandbox chunk and offload outdoor ecology & mesh assembly onto `AsyncComputeTaskPool`.
    pub(crate) fn try_spawn_outdoor_mesh_task(
        &mut self,
        world: &Sandbox,
        async_world: Option<&Arc<Sandbox>>,
        needs_authoritative: bool,
        coord: ChunkCoord,
        lod: Lod,
        fixture_tier: scene_kit::FixtureTier,
    ) -> bool {
        if self.inflight_meshes.len() >= worker_queue_limit(MAX_INFLIGHT_MESH_TASKS)
            || self.ready_outdoors.contains_key(&coord)
        {
            return false;
        }
        let key = ChunkTaskKey {
            coord,
            lod,
            request_epoch: self.request_epoch,
        };
        if self.inflight_meshes.contains_key(&key) {
            return false;
        }
        self.desired.insert(coord);
        let seed = world.seed();
        let version = world.generation_version();
        let worker_world = (!needs_authoritative)
            .then_some(async_world)
            .flatten()
            .cloned();
        let snapshot = if worker_world.is_some() {
            None
        } else {
            Some(capture_outdoor_snapshot(world, key, fixture_tier))
        };
        let task = AsyncComputeTaskPool::get().spawn(async move {
            let snapshot = snapshot.unwrap_or_else(|| {
                let worker = worker_world.expect("worker_world checked when snapshot is None");
                let _ = (seed, version);
                capture_outdoor_snapshot(&worker, key, fixture_tier)
            });
            let lower_cover_mesh = snapshot.lower_cover.as_ref().and_then(|cover| {
                let relief = snapshot.relief.as_ref();
                outdoors::habitat_cover_mesh(
                    cover,
                    snapshot.key.coord,
                    snapshot.key.lod,
                    snapshot.fixture_tier,
                    snapshot.version,
                    |p| snapshot.front_garden_cells.contains(&p),
                    |x, z| {
                        relief
                            .as_ref()
                            .map_or(0.0, |s| assembly_view::terrain_surface_y(s, x, z))
                    },
                )
            });
            let highstreet_cover_mesh = snapshot.highstreet_cover.as_ref().and_then(|cover| {
                outdoors::highstreet_cover_mesh(
                    cover,
                    snapshot.key.coord,
                    snapshot.fixture_tier,
                    |p| snapshot.front_garden_cells.contains(&p),
                )
            });
            let habitat = (snapshot.key.lod != Lod::Far).then(|| {
                EcologyChunk::generate_with_fringe(
                    snapshot.seed,
                    snapshot.key.coord,
                    |p| Some(snapshot.tile_at(p)),
                    |p| snapshot.fringe_at(p),
                )
            });
            Some(Box::new(OutdoorPrebuiltChunk {
                key: snapshot.key,
                habitat,
                lower_cover: snapshot.lower_cover,
                lower_cover_mesh,
                highstreet_cover: snapshot.highstreet_cover,
                highstreet_cover_mesh,
                front_garden_cells: snapshot.front_garden_cells,
            }))
        });
        self.inflight_meshes.insert(key, task);
        true
    }

    pub(crate) fn ensure_async_world(&mut self, world: &Sandbox, hours_since_rain: Option<f32>) {
        if self.authoritative_only || !matches!(world.worldgen(), WorldSource::Region(_)) {
            self.async_world = None;
            self.async_weather_sig = None;
            self.async_scenery_rev = None;
            return;
        }
        let weather_sig = AsyncWeatherSignature::capture(world, hours_since_rain);
        // O(1) monotonic scenery revision replaces the old 8 m `div_euclid(8)` clone trigger
        // and per-frame `BTreeMap` equality checks.
        let scenery_rev = world.scenery_revision();
        let worker_matches = self.async_world.as_deref().is_some_and(|worker| {
            std::ptr::eq(worker.worldgen(), world.worldgen())
                && worker.pinned_legacy_building() == world.pinned_legacy_building()
        }) && self.async_scenery_rev == Some(scenery_rev);
        if !worker_matches || self.async_weather_sig != Some(weather_sig) {
            let weather_changed = self
                .async_weather_sig
                .is_some_and(|prev| prev != weather_sig);
            self.async_world = Some(world.scenery_snapshot());
            self.async_weather_sig = Some(weather_sig);
            self.async_scenery_rev = Some(scenery_rev);
            if weather_changed {
                let dropped = self.inflight_chunk_builds.len() + self.ready_chunk_builds.len();
                self.inflight_chunk_builds.clear();
                self.ready_chunk_builds.clear();
                self.dropped_stale_tasks = self.dropped_stale_tasks.saturating_add(dropped as u64);
            }
        }
    }

    fn has_chunk_build_pending(&self, key: ChunkTaskKey) -> bool {
        self.inflight_chunk_builds.contains_key(&key)
            || self.ready_chunk_builds.iter().any(|(k, _)| *k == key)
    }

    fn try_spawn_chunk_build_task(
        &mut self,
        worker_world: Arc<Sandbox>,
        coord: ChunkCoord,
        lod: Lod,
        cfg: ChunkBuildConfig,
        active: Option<Point>,
    ) -> bool {
        if self.is_chunk_edited(coord)
            || self.inflight_chunk_builds.len() >= worker_queue_limit(MAX_INFLIGHT_CHUNK_TASKS)
        {
            return false;
        }
        let key = ChunkTaskKey {
            coord,
            lod,
            request_epoch: self.request_epoch,
        };
        if self.has_chunk_build_pending(key) {
            return false;
        }
        self.desired.insert(coord);
        let pool = AsyncComputeTaskPool::get_or_init(crate::streaming::fallback_async_pool);
        let task = pool.spawn(async move {
            Box::new(build_chunk_cpu(&worker_world, coord, lod, &cfg, active))
        });
        self.inflight_chunk_builds.insert(key, task);
        true
    }

    fn poll_resident_chunks(&mut self, world: &mut Sandbox, center: ChunkCoord) -> usize {
        let mut ready = Vec::new();
        for (&coord, task) in &mut self.inflight_resident_chunks {
            if let Some(chunk) = block_on(future::poll_once(task)) {
                ready.push((coord, chunk));
            }
        }
        let mut committed = 0usize;
        for (coord, chunk) in ready {
            self.inflight_resident_chunks.remove(&coord);
            if chunk_within_unload_hysteresis(coord, center) {
                world.insert_resident_chunk(coord, chunk);
                committed += 1;
            } else {
                self.dropped_stale_tasks = self.dropped_stale_tasks.saturating_add(1);
            }
        }
        committed
    }

    fn spawn_missing_resident_chunks(&mut self, world: &Sandbox, center: ChunkCoord, radius: i32) {
        let limit = worker_queue_limit(MAX_INFLIGHT_CHUNK_TASKS);
        if self.inflight_resident_chunks.len() >= limit {
            return;
        }
        let missing = world.missing_resident_chunks_around(center, radius);
        if missing.is_empty() {
            return;
        }
        let pool = AsyncComputeTaskPool::get_or_init(crate::streaming::fallback_async_pool);
        let worldgen = world.shared_worldgen();
        for coord in missing {
            if self.inflight_resident_chunks.len() >= limit {
                break;
            }
            if self.inflight_resident_chunks.contains_key(&coord) {
                continue;
            }
            let worker_gen = Arc::clone(&worldgen);
            let task = pool.spawn(async move { worker_gen.chunk(coord) });
            self.inflight_resident_chunks.insert(coord, task);
        }
    }

    fn collect_ready_chunk_builds(&mut self) {
        let mut completed = Vec::new();
        let mut stale = Vec::new();
        for (&key, task) in &mut self.inflight_chunk_builds {
            if let Some(built) = block_on(future::poll_once(task)) {
                if key.request_epoch == self.request_epoch && self.desired.contains(&key.coord) {
                    completed.push((key, built));
                } else {
                    stale.push(key);
                    self.dropped_stale_tasks = self.dropped_stale_tasks.saturating_add(1);
                }
            }
        }
        for key in stale {
            self.inflight_chunk_builds.remove(&key);
        }
        for (key, built) in completed {
            self.inflight_chunk_builds.remove(&key);
            self.ready_chunk_builds.push_back((key, built));
        }
    }

    fn pop_next_ready_chunk_build(
        &mut self,
        priority_center: ChunkCoord,
    ) -> Option<(ChunkTaskKey, BuiltChunk)> {
        if let Some(center_idx) = self.ready_chunk_builds.iter().position(|(key, _)| {
            key.coord == priority_center
                && key.request_epoch == self.request_epoch
                && self.desired.contains(&key.coord)
                && !self.is_chunk_edited(key.coord)
        }) && let Some((key, built)) = self.ready_chunk_builds.remove(center_idx)
        {
            self.total_committed_chunks = self.total_committed_chunks.saturating_add(1);
            return Some((key, *built));
        }
        let initial_len = self.ready_chunk_builds.len();
        let mut deferred = 0usize;
        while let Some((key, built)) = self.ready_chunk_builds.pop_front() {
            if key.request_epoch != self.request_epoch
                || !self.desired.contains(&key.coord)
                || self.is_chunk_edited(key.coord)
            {
                self.dropped_stale_tasks = self.dropped_stale_tasks.saturating_add(1);
                continue;
            }
            let outdoor_pending = self.inflight_meshes.keys().any(|mk| mk.coord == key.coord);
            if outdoor_pending && deferred < initial_len && self.ready_chunk_builds.len() < 8 {
                self.ready_chunk_builds.push_back((key, built));
                deferred += 1;
                continue;
            }
            self.total_committed_chunks = self.total_committed_chunks.saturating_add(1);
            return Some((key, *built));
        }
        None
    }

    /// Poll finished async chunk and outdoor mesh tasks, dropping stale/cancelled results
    /// and enforcing `MAX_MAIN_COMMITS_PER_FRAME` and `MAIN_COMMIT_BUDGET` (`0.5 ms`).
    pub fn poll_completed(&mut self, started: Instant) -> Vec<AsyncChunkPayload> {
        let mut completed_meshes = Vec::new();
        let mut stale_meshes = Vec::new();
        for (&key, task) in &mut self.inflight_meshes {
            if let Some(res) = block_on(future::poll_once(task)) {
                if key.request_epoch == self.request_epoch && self.desired.contains(&key.coord) {
                    completed_meshes.push((key, res));
                } else {
                    stale_meshes.push(key);
                    self.dropped_stale_tasks = self.dropped_stale_tasks.saturating_add(1);
                }
            }
        }
        for key in stale_meshes {
            self.inflight_meshes.remove(&key);
        }
        for (key, maybe_mesh) in completed_meshes {
            self.inflight_meshes.remove(&key);
            if let Some(mesh_chunk) = maybe_mesh {
                self.ready_outdoors.insert(key.coord, *mesh_chunk);
                self.total_committed_meshes = self.total_committed_meshes.saturating_add(1);
            }
        }

        let mut completed_chunks = Vec::new();
        let mut stale_chunks = Vec::new();
        for (&key, task) in &mut self.inflight_chunks {
            if let Some(res) = block_on(future::poll_once(task)) {
                if key.request_epoch == self.request_epoch && self.desired.contains(&key.coord) {
                    completed_chunks.push((key, res));
                } else {
                    stale_chunks.push(key);
                    self.dropped_stale_tasks = self.dropped_stale_tasks.saturating_add(1);
                }
            }
        }
        for key in stale_chunks {
            self.inflight_chunks.remove(&key);
        }
        for (key, maybe_chunk) in completed_chunks {
            self.inflight_chunks.remove(&key);
            if let Some(chunk_payload) = maybe_chunk {
                self.ready_chunks.push_back(chunk_payload);
            }
        }

        self.drain_chunk_commit_batch(started)
    }

    pub fn drain_chunk_commit_batch(&mut self, started: Instant) -> Vec<AsyncChunkPayload> {
        let mut committed = Vec::new();
        while committed.len() < MAX_MAIN_COMMITS_PER_FRAME {
            if !committed.is_empty() && started.elapsed() >= MAIN_COMMIT_BUDGET {
                break;
            }
            let Some(next) = self.ready_chunks.pop_front() else {
                break;
            };
            if next.key.request_epoch != self.request_epoch
                || !self.desired.contains(&next.key.coord)
            {
                self.dropped_stale_tasks = self.dropped_stale_tasks.saturating_add(1);
                continue;
            }
            self.total_committed_chunks = self.total_committed_chunks.saturating_add(1);
            committed.push(next);
        }
        committed
    }
}

fn capture_outdoor_snapshot(
    world: &Sandbox,
    key: ChunkTaskKey,
    fixture_tier: scene_kit::FixtureTier,
) -> OutdoorSnapshot {
    let origin = key.coord.origin();
    let stride = CHUNK_SIZE + 2;
    let total = (stride * stride) as usize;
    let mut tiles = Vec::with_capacity(total);
    let mut fringe = Vec::with_capacity(total);
    for dy in 0..stride {
        for dx in 0..stride {
            let p = Point::new(origin.x - 1 + dx, origin.y - 1 + dy);
            let tile = world.tile(p);
            tiles.push(tile);
            fringe.push(
                matches!(tile.terrain, Terrain::Grass | Terrain::Field) && tile.feature.is_none(),
            );
        }
    }
    let lower_cover = (world.generation_version() >= HABITAT_COVER_REGION_GENERATOR_VERSION)
        .then(|| world.habitat_cover_in_chunk(key.coord));
    let (highstreet_cover, relief, front_garden_cells) = match world.worldgen() {
        WorldSource::Region(region) => {
            let hs = (key.lod != Lod::Far
                && region.version() >= HIGHSTREET_COVER_REGION_GENERATOR_VERSION)
                .then(|| region.highstreet_cover_in_chunk(key.coord));
            let relief = region.terrain_surface(key.coord);
            let mut gardens = FxHashSet::default();
            let ng_mask = region.features().non_grid_towns.then(|| {
                (
                    region.non_grid_road_edges_in_chunk(key.coord),
                    region.non_grid_parcels_in_chunk(key.coord),
                )
            });
            for dy in 0..CHUNK_SIZE {
                for dx in 0..CHUNK_SIZE {
                    let tile = tiles[((dy + 1) * stride + (dx + 1)) as usize];
                    if matches!(tile.terrain, Terrain::Water | Terrain::Road) {
                        continue;
                    }
                    let p = Point::new(origin.x + dx, origin.y + dy);
                    let in_ng = ng_mask
                        .as_ref()
                        .is_some_and(|(r, pa)| assembly_view::point_inside_non_grid(p, r, pa));
                    if assembly_view::outdoors::tile_is_paved_hardscape(region, p)
                        || in_ng
                        || assembly_view::point_inside_rv_pad(region, p)
                        || assembly_view::point_inside_q022_crop_or_civic_sku_footprint(
                            p, region, key.coord,
                        )
                    {
                        gardens.insert(p);
                    }
                }
            }
            (hs, relief, gardens)
        }
        WorldSource::Expedition(_) => (None, None, FxHashSet::default()),
    };
    OutdoorSnapshot {
        key,
        seed: world.seed(),
        version: world.generation_version(),
        fixture_tier,
        tiles,
        fringe,
        lower_cover,
        highstreet_cover,
        relief,
        front_garden_cells,
    }
}

pub struct StreamingPlugin;

impl Plugin for StreamingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StreamingState>()
            .init_resource::<StreamTelemetry>()
            .init_resource::<crate::HorizonNavState>()
            .add_systems(
                Update,
                rebase_origin
                    .in_set(SimSet::Rebase)
                    .run_if(native_movie::fixed::gameplay_step),
            )
            .add_systems(
                Update,
                stream_view
                    .in_set(SimSet::Stream)
                    .run_if(native_movie::fixed::gameplay_step),
            );
    }
}

/// Authoritative streaming tile tracking live moving vehicle position (when riding/driving
/// a cutaway conveyance) or the explorer's ground tile otherwise. Uses exact `i32` addition
/// against `render_origin` to preserve precision across `±300 km` coordinates.
pub(crate) fn live_stream_point(world: &Sandbox, render_origin: Point) -> Point {
    crate::vehicle_rider_position(world, render_origin)
        .map(|local| {
            Point::new(
                render_origin.x.saturating_add(local.x.round() as i32),
                render_origin.y.saturating_add(local.z.round() as i32),
            )
        })
        .unwrap_or_else(|| world.player())
}

/// Velocity-proportional forward streaming lookahead distance in metres (`40–120 m`).
pub fn vehicle_lookahead_distance_m(speed_mps: f32) -> f32 {
    let spd = if speed_mps.is_finite() {
        speed_mps.max(0.0)
    } else {
        0.0
    };
    (32.0 + spd * 3.8).clamp(VEHICLE_LOOKAHEAD_MIN_M, VEHICLE_LOOKAHEAD_MAX_M)
}

/// Forward lookahead point (`40–120 m` proportional to speed along active route corridor or
/// `vehicle_seat_heading`) so streaming continuously prefetches chunks ahead of moving vehicles.
pub(crate) fn vehicle_stream_lookahead(
    world: &Sandbox,
    render_origin: Point,
    speed_mps: f32,
    active_route: Option<&sandbox_world::nav::LongHorizonRoute>,
) -> Option<Point> {
    let heading = crate::vehicle_seat_heading(world)?;
    let base = live_stream_point(world, render_origin);
    let effective_speed = if speed_mps > 0.5 {
        speed_mps
    } else {
        match world.driven_vehicle().map(|v| v.kind) {
            Some(sandbox_world::nav::VehicleKind::Car) => 17.2,
            Some(sandbox_world::nav::VehicleKind::Rv) => 13.9,
            Some(sandbox_world::nav::VehicleKind::Bicycle) => 7.4,
            _ => 12.0,
        }
    };
    let lead_m = vehicle_lookahead_distance_m(effective_speed);
    if let Some(route) = active_route {
        return Some(route.current_corridor_ahead(base, lead_m.round() as i32));
    }
    Some(Point::new(
        base.x
            .saturating_add((heading.sin() * lead_m).round() as i32),
        base.y
            .saturating_add((heading.cos() * lead_m).round() as i32),
    ))
}

/// Returns `true` once the initial `5x5` chunk ring (`-2..=2` around the live player/vehicle chunk)
/// has rendered views in `expedition.views`, preventing recordings or captures from firing over
/// unloaded chunk-island voids (`#167` `rec3 t21s`).
pub(crate) fn initial_chunk_ring_settled(expedition: &Expedition) -> bool {
    let center = live_stream_point(&expedition.world, expedition.render_origin).chunk();
    if !expedition.views.contains_key(&center) {
        return false;
    }
    if expedition.world.atlas().is_some() && expedition.proc_interior.is_none() {
        let radius = CLIENT_STREAM_RADIUS.min(2);
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let coord = ChunkCoord::new(center.x + dx, center.y + dy);
                if coord.origin().in_bounds() && !expedition.views.contains_key(&coord) {
                    return false;
                }
            }
        }
        true
    } else {
        expedition.views.len() >= expedition.world.resident().len().max(1)
    }
}

fn rural_cutaway_active_for_plan(
    world: &Sandbox,
    plan: &worldgen::OuterRuralInteriorPlan,
    player: Point,
) -> bool {
    let viewer_dist = (f64::from(player.x) - plan.frame.obb.center[0])
        .hypot(f64::from(player.y) - plan.frame.obb.center[1]);
    if viewer_dist > 36.0 {
        return false;
    }
    if !assembly_view::non_grid::evaluate_active_winter_snow(world, 28.0, plan.id).active {
        return true;
    }
    let px = f64::from(player.x) + 0.5;
    let pz = f64::from(player.y) + 0.5;
    let loc = plan.frame.world_to_local([px, pz]);
    if loc[0].abs() <= plan.frame.obb.half_extents[0] + 1.5
        && loc[1].abs() <= plan.frame.obb.half_extents[1] + 1.5
    {
        return true;
    }
    if let Some(porch) = plan.porch_obb {
        let pl = worldgen::RigidInteriorFrame::new(porch).world_to_local([px, pz]);
        if pl[0].abs() <= porch.half_extents[0] + 1.2 && pl[1].abs() <= porch.half_extents[1] + 1.2
        {
            return true;
        }
    }
    if let Some(cellar) = plan.root_cellar.as_ref() {
        let cl = worldgen::RigidInteriorFrame::new(cellar.cellar_obb).world_to_local([px, pz]);
        if cl[0].abs() <= cellar.cellar_obb.half_extents[0] + 1.5
            && cl[1].abs() <= cellar.cellar_obb.half_extents[1] + 1.5
        {
            return true;
        }
        let sl = worldgen::RigidInteriorFrame::new(cellar.stairwell_obb).world_to_local([px, pz]);
        if sl[0].abs() <= cellar.stairwell_obb.half_extents[0] + 1.5
            && sl[1].abs() <= cellar.stairwell_obb.half_extents[1] + 1.5
        {
            return true;
        }
    }
    false
}

/// Dirty any currently loaded chunk containing an outer rural compound whose `36 m` cutaway
/// radius (or winter snow footprint cutaway) just transitioned as the player moved.
fn dirty_rural_cutaway_transitions(expedition: &mut Expedition, streaming: &mut StreamingState) {
    let WorldSource::Region(region) = expedition.world.worldgen() else {
        return;
    };
    if !region.features().pcg_v2 {
        return;
    }
    let player = live_stream_point(&expedition.world, expedition.render_origin);
    let snow_active =
        assembly_view::non_grid::evaluate_active_winter_snow(&expedition.world, 28.0, 0).active;
    let check_key = (player, expedition.views.len(), snow_active);
    if streaming.last_rural_check == Some(check_key) {
        return;
    }
    streaming.last_rural_check = Some(check_key);
    let mut seen_ids = FxHashSet::default();
    let mut flipped_ids = FxHashSet::default();
    let loaded_coords: Vec<ChunkCoord> = expedition.views.keys().copied().collect();
    for &coord in &loaded_coords {
        for plan in region.outer_rural_interiors_in_chunk(coord) {
            if !seen_ids.insert(plan.id) {
                continue;
            }
            let active = rural_cutaway_active_for_plan(&expedition.world, plan, player);
            if streaming
                .rural_cutaway_states
                .insert(plan.id, active)
                .is_some_and(|prev| prev != active)
            {
                flipped_ids.insert(plan.id);
            }
        }
    }
    streaming
        .rural_cutaway_states
        .retain(|id, _| seen_ids.contains(id));
    if flipped_ids.is_empty() {
        return;
    }
    for &coord in &loaded_coords {
        if region
            .outer_rural_interiors_in_chunk(coord)
            .iter()
            .any(|plan| flipped_ids.contains(&plan.id))
        {
            expedition.dirty.insert(coord);
        }
    }
}

pub fn rebase_origin(mut commands: Commands, mut expedition: ResMut<Expedition>) {
    let point = live_stream_point(&expedition.world, expedition.render_origin);
    if point
        .x
        .abs_diff(expedition.render_origin.x)
        .max(point.y.abs_diff(expedition.render_origin.y))
        < REBASE_DISTANCE
    {
        return;
    }
    expedition.render_origin = point.chunk().origin();
    for (&coord, view) in &expedition.views {
        commands
            .entity(view.entity)
            .insert(Transform::from_translation(ground_rel(
                coord.origin(),
                expedition.render_origin,
            )));
    }
    // Never set `expedition.camera_snap = true` here: `follow_explorer` shifts the camera,
    // player, and `IsoCameraFeelState` seamlessly by `origin_shift` without popping lookahead.
    expedition.origin_shifts += 1;
}

pub fn stream_deadline(started: Instant, is_tour: bool) -> Instant {
    started + Duration::from_millis(if is_tour { 5 } else { 4 })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stream_view(
    mut commands: Commands,
    mut expedition: ResMut<Expedition>,
    mut streaming: ResMut<StreamingState>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<ViewAssets>,
    surface_weather: Option<Res<crate::rain::SurfaceWeatherState>>,
    horizon_nav: Option<Res<crate::HorizonNavState>>,
    mut telemetry: Option<ResMut<StreamTelemetry>>,
    mut observer: Option<ResMut<site_observation::Observation>>,
) {
    let started = Instant::now();
    if streaming.request_epoch() != expedition.view_restore_epoch {
        streaming.advance_epoch(expedition.view_restore_epoch);
    }
    let hours_since_rain = surface_weather.as_deref().and_then(|s| s.hours_since_rain);
    streaming.ensure_async_world(&expedition.world, hours_since_rain);
    dirty_rural_cutaway_transitions(&mut expedition, &mut streaming);
    let is_tour = telemetry.as_ref().is_some_and(|t| t.tour_active);
    let travel_speed_mps = telemetry.as_ref().map_or(0.0, |t| t.travel_speed_mps);
    let high_speed =
        is_tour || expedition.world.vehicle_cutaway_target().is_some() || travel_speed_mps >= 8.0;
    let profiling_active = observer
        .as_ref()
        .is_some_and(|o| o.profiling() && o.render_ready());
    let stream_point = live_stream_point(&expedition.world, expedition.render_origin);
    let stream_center = stream_point.chunk();
    let ring_settled = initial_chunk_ring_settled(&expedition);
    let resident_committed = streaming.poll_resident_chunks(&mut expedition.world, stream_center);
    let commit_budget = if high_speed && !profiling_active {
        HIGH_SPEED_MAIN_COMMIT_BUDGET
    } else {
        MAIN_COMMIT_BUDGET
    };
    let max_commits = if high_speed && !profiling_active {
        HIGH_SPEED_MAX_MAIN_COMMITS_PER_FRAME
    } else {
        MAX_MAIN_COMMITS_PER_FRAME
    };
    let stream_budget = if profiling_active {
        1
    } else if high_speed {
        LOAD_BUDGET + 2
    } else {
        LOAD_BUDGET
    };
    let stream_limit = if profiling_active {
        Some(started + Duration::from_micros(250))
    } else if ring_settled && !expedition.views.is_empty() {
        Some(started + Duration::from_micros(if high_speed { 650 } else { 250 }))
    } else {
        Some(stream_deadline(started, is_tour || high_speed))
    };
    let deadline = Some(stream_deadline(started, is_tour || high_speed));
    let long_route = horizon_nav.as_deref().and_then(|n| n.long_route.as_ref());
    let ahead = telemetry
        .as_ref()
        .and_then(|t| t.tour_lookahead)
        .or_else(|| {
            vehicle_stream_lookahead(
                &expedition.world,
                expedition.render_origin,
                travel_speed_mps,
                long_route,
            )
        })
        .or_else(|| {
            long_route
                .map(|lr| lr.current_corridor_ahead(stream_point, VEHICLE_LOOKAHEAD_MIN_M as i32))
        })
        .or_else(|| {
            if expedition.hotel_camera && expedition.zoom > 3. {
                expedition
                    .camera_focus
                    .map(|p| Point::new(p.x.round() as i32, p.z.round() as i32))
            } else {
                None
            }
        });
    let delta = expedition
        .world
        .update_stream_ahead(stream_budget, ahead, stream_limit);
    let resident_radius = CLIENT_STREAM_RADIUS;
    streaming.spawn_missing_resident_chunks(&expedition.world, stream_center, resident_radius);
    let loaded = !delta.loaded.is_empty();
    for coord in delta.removals {
        expedition.dirty.remove(&coord);
        if let Some(view) = expedition.views.remove(&coord) {
            commands.entity(view.entity).try_despawn();
            expedition.evictions += 1;
        }
    }
    if loaded
        && started.elapsed() >= commit_budget
        && ring_settled
        && !expedition.views.is_empty()
        && expedition.views.contains_key(&stream_center)
    {
        let elapsed = started.elapsed();
        if let Some(telemetry) = telemetry.as_deref_mut() {
            telemetry.last_work_elapsed = Some(elapsed);
            telemetry.last_rebuilt = false;
        }
        if let Some(observer) = observer.as_deref_mut() {
            observer.record_stream_work(elapsed);
        }
        return;
    }
    let active_building = active_building(&expedition.world);
    let active_ng_owner_chunk = expedition
        .world
        .active_non_grid_building()
        .map(|b| b.owner_chunk());
    let focus = expedition
        .camera_focus
        .unwrap_or_else(|| ground(stream_point));
    streaming.mark_desired(expedition.world.resident().keys().copied());
    if let Some(owner) = active_ng_owner_chunk {
        for dz in -1..=1 {
            for dx in -1..=1 {
                let nc = ChunkCoord::new(owner.x + dx, owner.y + dz);
                if nc.origin().in_bounds() {
                    streaming.insert_desired(nc);
                }
            }
        }
    }
    let is_regional = matches!(expedition.world.worldgen(), WorldSource::Region(_));
    // Capture dirty chunks before polling so a completed stale build never clears a live edit.
    // On regional worlds (when not `authoritative_only`), invalidate stale async tasks and refresh
    // `async_world` once so dirty/cutaway rebuilds run off-thread on `AsyncComputeTaskPool`
    // instead of poisoning `edited_chunks` and forcing multi-chunk synchronous `draw_chunk` stalls.
    if !expedition.dirty.is_empty() {
        if is_regional && !streaming.authoritative_only {
            for &coord in &expedition.dirty {
                streaming.invalidate_chunk_tasks(coord);
            }
            streaming.async_world = Some(expedition.world.scenery_snapshot());
            streaming.async_scenery_rev = Some(expedition.world.scenery_revision());
        } else {
            for &coord in &expedition.dirty {
                streaming.mark_chunk_edited(coord);
            }
        }
    }
    let _ = streaming.poll_completed(started);
    streaming.collect_ready_chunk_builds();

    let mut committed_async_count = 0usize;
    while committed_async_count < max_commits {
        if (committed_async_count > 0 && (profiling_active || started.elapsed() >= commit_budget))
            || (loaded
                && !expedition.views.is_empty()
                && expedition.views.contains_key(&stream_center)
                && (profiling_active || started.elapsed() >= commit_budget))
        {
            break;
        }
        let Some((key, built)) = streaming.pop_next_ready_chunk_build(stream_center) else {
            break;
        };
        if let Some(view) = expedition.views.remove(&key.coord) {
            commands.entity(view.entity).try_despawn();
        }
        let entity = commit_built_chunk(
            &mut commands,
            &mut meshes,
            &assets,
            &expedition.world,
            built,
        );
        commands.entity(entity).insert((
            Transform::from_translation(ground_rel(key.coord.origin(), expedition.render_origin)),
            if subway::below_street(&expedition.world) {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            },
        ));
        expedition.views.insert(
            key.coord,
            ChunkView {
                entity,
                lod: key.lod,
            },
        );
        expedition.dirty.remove(&key.coord);
        committed_async_count += 1;
    }
    let committed_async = committed_async_count > 0;

    let mut build: Vec<_> = expedition
        .world
        .resident()
        .keys()
        .filter_map(|&coord| {
            let previous = expedition.views.get(&coord).map(|view| view.lod);
            let distance = chunk_distance(coord, focus);
            let pinned_near = chunk_pinned_near_for_active_non_grid(&expedition.world, coord);
            let lod = if pinned_near {
                Lod::Near
            } else {
                chunk_lod(distance, expedition.camera_scale, previous)
            };
            let priority = if previous.is_none()
                || expedition.dirty.contains(&coord)
                || (active_ng_owner_chunk == Some(coord) && previous != Some(Lod::Near))
            {
                0
            } else if Some(lod) != previous {
                1
            } else {
                return None;
            };
            Some((priority, distance, coord, lod))
        })
        .collect();
    build.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
    let async_world = streaming.async_world.clone();
    let cfg = async_world.as_ref().map(|_| assets.chunk_config());
    let mut sync_outdoor_spawned = false;
    for &(_, _, coord, lod) in &build {
        if streaming.inflight_mesh_len() >= worker_queue_limit(MAX_INFLIGHT_MESH_TASKS) {
            break;
        }
        let is_dirty = expedition.dirty.contains(&coord);
        let needs_authoritative = if is_regional && async_world.is_some() {
            streaming.is_chunk_edited(coord)
        } else {
            is_dirty || streaming.is_chunk_edited(coord)
        };
        if (needs_authoritative || async_world.is_none()) && sync_outdoor_spawned {
            continue;
        }
        if streaming.try_spawn_outdoor_mesh_task(
            &expedition.world,
            async_world.as_ref(),
            needs_authoritative,
            coord,
            lod,
            assets.kit.fixture_tier,
        ) && (needs_authoritative || async_world.is_none())
        {
            sync_outdoor_spawned = true;
        }
    }

    let mut sync_rebuilt = false;
    let mut sync_count = 0usize;
    let player_chunk = stream_center;
    let sync_chunk_cap = if is_regional {
        MAX_SYNC_DRAW_CHUNKS_PER_FRAME
    } else {
        max_commits.max(LOAD_BUDGET)
    };
    for (_, _, coord, lod) in build {
        let is_dirty = expedition.dirty.contains(&coord);
        let missing_player_chunk = coord == player_chunk && !expedition.views.contains_key(&coord);
        if let (Some(worker_world), Some(cfg)) = (&async_world, &cfg)
            && !missing_player_chunk
        {
            if streaming.try_spawn_chunk_build_task(
                Arc::clone(worker_world),
                coord,
                lod,
                cfg.clone(),
                active_building,
            ) && is_dirty
            {
                // Clear dirty once the fresh-snapshot async rebuild is in flight so subsequent
                // frames do not repeatedly invalidate it before it finishes.
                expedition.dirty.remove(&coord);
            }
            continue;
        }
        // On regional worlds, hard-cap synchronous `draw_chunk` to `1` chunk/frame and ONLY when
        // `player_chunk` is missing (or when `authoritative_only` failover is active).
        if is_regional && !missing_player_chunk && !streaming.authoritative_only {
            continue;
        }
        if committed_async && coord != player_chunk && !is_dirty && ring_settled {
            continue;
        }
        if !expedition.views.is_empty()
            && ring_settled
            && !is_dirty
            && !missing_player_chunk
            && (committed_async || started.elapsed() >= commit_budget)
        {
            continue;
        }
        if sync_count >= sync_chunk_cap
            || ((sync_count > 0 || committed_async)
                && !missing_player_chunk
                && deadline.is_some_and(|limit| Instant::now() >= limit))
        {
            continue;
        }
        if let Some(view) = expedition.views.remove(&coord) {
            commands.entity(view.entity).try_despawn();
        }
        let entity = draw_chunk(
            &mut commands,
            &expedition.world,
            coord,
            lod,
            &assets,
            &mut meshes,
            active_building,
        );
        commands.entity(entity).insert((
            Transform::from_translation(ground_rel(coord.origin(), expedition.render_origin)),
            if subway::below_street(&expedition.world) {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            },
        ));
        expedition.views.insert(coord, ChunkView { entity, lod });
        expedition.dirty.remove(&coord);
        sync_count += 1;
        sync_rebuilt = true;
    }
    let rebuilt = committed_async || sync_rebuilt;
    if loaded || rebuilt || resident_committed > 0 {
        let elapsed = started.elapsed();
        if let Some(telemetry) = telemetry.as_deref_mut() {
            telemetry.last_work_elapsed = Some(elapsed);
            telemetry.last_rebuilt = rebuilt;
        }
        if let Some(observer) = observer.as_deref_mut() {
            observer.record_stream_work(elapsed);
        }
    } else if let Some(telemetry) = telemetry.as_deref_mut() {
        telemetry.last_work_elapsed = None;
        telemetry.last_rebuilt = false;
    }
}

pub fn chunk_distance(coord: ChunkCoord, focus: Vec3) -> f32 {
    let first = ground(coord.origin()) - Vec3::new(0.5, 0.0, 0.5);
    let last = first + Vec3::new(CHUNK_SIZE as f32, 0.0, CHUNK_SIZE as f32);
    (focus - focus.clamp(first, last)).length()
}

pub fn chunk_lod(distance: f32, scale: f32, previous: Option<Lod>) -> Lod {
    let near = previous == Some(Lod::Near);
    let mid = previous == Some(Lod::Mid);
    // Extend `Lod::Mid` across the streamed Ring-1 ring at zoomed-out aerial scales (`v12a`) so
    // boulevard elms, park paths, and road markings stay continuous up to the Ring-2 handoff.
    let zoom_boost = ((scale - 1.5).max(0.0) * 18.0).min(72.0);
    if distance <= if near { 16.0 } else { 12.0 } && scale <= if near { 1.52 } else { 1.35 } {
        Lod::Near
    } else if distance <= if mid { 33.0 } else { 29.0 } + zoom_boost {
        Lod::Mid
    } else {
        Lod::Far
    }
}

pub(crate) fn chunk_pinned_near_for_active_non_grid(world: &Sandbox, coord: ChunkCoord) -> bool {
    world.active_non_grid_building().is_some_and(|b| {
        let owner = b.owner_chunk();
        (coord.x - owner.x).abs() <= 1 && (coord.y - owner.y).abs() <= 1
    })
}

pub fn active_building(world: &Sandbox) -> Option<Point> {
    world
        .active_building_plan()
        .filter(|_| !assembly_view::on_open_shop_stair(world) && !world.on_service_roof())
        .map(|building| building.id)
        .or_else(|| world.active_non_grid_building().map(|b| b.door_world))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visited_chunks_enforces_4096_cap_in_fifo_order() {
        let mut visited = VisitedChunks::new();
        for i in 0..(MAX_VISITED_CHUNKS as i32 + 10) {
            assert!(visited.insert(ChunkCoord::new(i, 0)));
        }
        assert_eq!(visited.len(), MAX_VISITED_CHUNKS);
        assert!(!visited.contains(&ChunkCoord::new(0, 0)));
        assert!(!visited.contains(&ChunkCoord::new(9, 0)));
        assert!(visited.contains(&ChunkCoord::new(10, 0)));
        assert!(visited.contains(&ChunkCoord::new(MAX_VISITED_CHUNKS as i32 + 9, 0)));
    }

    #[test]
    fn async_streaming_respects_inflight_bounds_and_epoch_cancellation() {
        let mut state = StreamingState::default();
        let pool = AsyncComputeTaskPool::get_or_init(crate::streaming::fallback_async_pool);

        let limit = worker_queue_limit(MAX_INFLIGHT_CHUNK_TASKS);
        assert!((1..=MAX_INFLIGHT_CHUNK_TASKS).contains(&limit));
        for i in 0..12 {
            let coord = ChunkCoord::new(i, 0);
            let key = ChunkTaskKey {
                coord,
                lod: Lod::Near,
                request_epoch: 0,
            };
            let task = pool.spawn(async move { None });
            let accepted = state.try_spawn_chunk_future(key, task);
            if i < limit as i32 {
                assert!(accepted);
            } else {
                assert!(!accepted);
            }
        }
        assert_eq!(state.inflight_chunk_len(), limit);

        // Advance epoch (like F9 restore): clears all pending tasks cleanly.
        state.advance_epoch(1);
        assert_eq!(state.request_epoch(), 1);
        assert_eq!(state.inflight_chunk_len(), 0);
    }

    #[test]
    fn wide_views_keep_the_player_chunk_and_reduce_its_detail() {
        let player = ChunkCoord::new(0, 0);
        let focus = ground(Point::new(CHUNK_SIZE / 2, CHUNK_SIZE / 2));
        let distance = chunk_distance(player, focus);
        assert_eq!(distance, 0.0);
        assert_eq!(chunk_lod(distance, 1.0, None), Lod::Near);
        assert_eq!(chunk_lod(distance, 1.4, None), Lod::Mid);
        assert_eq!(chunk_lod(distance, 1.6, Some(Lod::Near)), Lod::Mid);
    }

    #[test]
    fn neighbors_share_a_near_band_across_the_signed_chunk_edge() {
        let player = Point::new(0, 0);
        let west = Point::new(-1, 0);
        let focus = ground(player);
        assert!(chunk_distance(west.chunk(), focus) <= 1.0);
        assert_eq!(
            chunk_lod(chunk_distance(west.chunk(), focus), 1.0, None),
            Lod::Near
        );
    }

    #[test]
    fn reaching_the_edit_limit_fails_over_to_authoritative_geometry() {
        let mut state = StreamingState::default();
        for idx in 0..=MAX_VISITED_CHUNKS {
            state.mark_chunk_edited(ChunkCoord::new(idx as i32, 0));
        }
        assert!(state.authoritative_only);
        assert!(state.is_chunk_edited(ChunkCoord::new(0, 0)));
        assert!(state.is_chunk_edited(ChunkCoord::new(MAX_VISITED_CHUNKS as i32, 0)));
        state.advance_epoch(9);
        assert!(!state.authoritative_only);
        assert!(state.async_world().is_none());
    }

    #[test]
    fn edited_chunks_remain_authoritative_across_eviction_until_epoch_reset() {
        let mut state = StreamingState::default();
        let coord = ChunkCoord::new(-3, 7);
        assert!(!state.is_chunk_edited(coord));
        state.mark_chunk_edited(coord);
        assert!(state.is_chunk_edited(coord));

        // Re-evaluating desired chunks (after eviction and re-entry) keeps edited status.
        state.mark_desired([ChunkCoord::new(0, 0)]);
        assert!(state.is_chunk_edited(coord));

        // Epoch reset (F9 restore) clears session edit markers cleanly.
        state.advance_epoch(1);
        assert!(!state.is_chunk_edited(coord));
    }

    #[test]
    fn chunk_stream_hysteresis_and_lod_zero_thrash_across_seam_oscillation() {
        assert_eq!(CLIENT_UNLOAD_RADIUS, CLIENT_STREAM_RADIUS + 1);
        let c0 = ChunkCoord::new(0, 0);
        let c1 = ChunkCoord::new(1, 0);

        // Every chunk loaded around chunk (0, 0) remains inside unload hysteresis when stepping to (1, 0).
        for dy in -CLIENT_STREAM_RADIUS..=CLIENT_STREAM_RADIUS {
            for dx in -CLIENT_STREAM_RADIUS..=CLIENT_STREAM_RADIUS {
                let coord = ChunkCoord::new(dx, dy);
                assert!(chunk_within_unload_hysteresis(coord, c0));
                assert!(chunk_within_unload_hysteresis(coord, c1));
            }
        }
        // Moving past `CLIENT_UNLOAD_RADIUS` promptly allows eviction.
        assert!(!chunk_within_unload_hysteresis(
            ChunkCoord::new(-CLIENT_STREAM_RADIUS, 0),
            ChunkCoord::new(2, 0),
        ));

        // 10x 1-metre oscillations across `x = 15 <-> 16`, `x = 23 <-> 24`, and the Near/Mid
        // threshold (`11 <-> 12` against chunk (1, 0)) produce 0 LOD flickers.
        for &(probe_x, xa, xb) in &[(2, 15, 16), (2, CHUNK_SIZE - 1, CHUNK_SIZE), (1, 12, 11)] {
            let probe_chunk = ChunkCoord::new(probe_x, 0);
            let mut lod = chunk_lod(
                chunk_distance(probe_chunk, ground(Point::new(xa, 0))),
                1.0,
                None,
            );
            let initial_lod = lod;
            for _ in 0..10 {
                lod = chunk_lod(
                    chunk_distance(probe_chunk, ground(Point::new(xb, 0))),
                    1.0,
                    Some(lod),
                );
                assert_eq!(lod, initial_lod, "LOD flickered on step to x={xb}");
                lod = chunk_lod(
                    chunk_distance(probe_chunk, ground(Point::new(xa, 0))),
                    1.0,
                    Some(lod),
                );
                assert_eq!(lod, initial_lod, "LOD flickered on step to x={xa}");
            }
        }
    }

    #[test]
    fn ensure_async_world_refreshes_on_weather_season_and_player_chunk_changes() {
        let mut world = Sandbox::new_region(42).expect("regional sandbox");
        let mut state = StreamingState::default();
        state.ensure_async_world(&world, None);
        let first = Arc::clone(state.async_world().expect("initial snapshot"));

        // Weather override transition must refresh snapshot immediately.
        world.set_weather_override(Some(WeatherKind::Storm));
        state.ensure_async_world(&world, Some(0.0));
        let second = Arc::clone(state.async_world().expect("storm snapshot"));
        assert!(!Arc::ptr_eq(&first, &second));

        // Season day-of-year transition must refresh snapshot immediately.
        world.set_season_day(196);
        state.ensure_async_world(&world, Some(0.0));
        let third = Arc::clone(state.async_world().expect("summer snapshot"));
        assert!(!Arc::ptr_eq(&second, &third));

        // Unchanged world reuses the same Arc snapshot with zero churn.
        state.ensure_async_world(&world, Some(0.0));
        let still_third = state.async_world().expect("cached snapshot");
        assert!(Arc::ptr_eq(&third, still_third));
    }

    #[test]
    fn initial_chunk_ring_settled_requires_full_5x5_ring_in_regional_worlds() {
        let world = Sandbox::new_region(42).expect("regional sandbox");
        let mut exp = Expedition::test_instance(world);
        let center = exp.world.player().chunk();
        assert!(!initial_chunk_ring_settled(&exp));

        // Only player chunk present -> still unsettled (prevents chunk-island capture voids).
        exp.views.insert(
            center,
            ChunkView {
                entity: Entity::PLACEHOLDER,
                lod: Lod::Near,
            },
        );
        assert!(!initial_chunk_ring_settled(&exp));

        // Fill the entire 5x5 ring around the player chunk -> settled.
        for dy in -2..=2 {
            for dx in -2..=2 {
                let coord = ChunkCoord::new(center.x + dx, center.y + dy);
                if coord.origin().in_bounds() {
                    exp.views.insert(
                        coord,
                        ChunkView {
                            entity: Entity::PLACEHOLDER,
                            lod: Lod::Mid,
                        },
                    );
                }
            }
        }
        assert!(initial_chunk_ring_settled(&exp));
    }

    #[test]
    fn rebase_origin_avoids_camera_snap_pop_and_keeps_exact_chunk_offsets() {
        use bevy::ecs::system::RunSystemOnce;

        let world = Sandbox::new_region(42).expect("regional sandbox");
        let mut exp = Expedition::test_instance(world);
        let start = exp.world.player();
        // Simulate having driven > 96 m (`REBASE_DISTANCE`) away from the previous render origin.
        exp.render_origin = Point::new(start.x - 120, start.y);
        exp.camera_snap = false;

        let mut app = App::new();
        let view_ent = app.world_mut().spawn(Transform::IDENTITY).id();
        let chunk_coord = start.chunk();
        exp.views.insert(
            chunk_coord,
            ChunkView {
                entity: view_ent,
                lod: Lod::Near,
            },
        );
        app.insert_resource(exp);
        app.world_mut()
            .run_system_once(rebase_origin)
            .expect("rebase_origin runs");

        let exp_after = app.world().resource::<Expedition>();
        assert_eq!(exp_after.origin_shifts, 1);
        assert_eq!(exp_after.render_origin, chunk_coord.origin());
        assert!(
            !exp_after.camera_snap,
            "rebase_origin must NOT set camera_snap = true (zero 96m lookahead pop)"
        );
        let tf = app.world().get::<Transform>(view_ent).expect("chunk tf");
        assert_eq!(
            tf.translation,
            ground_rel(chunk_coord.origin(), exp_after.render_origin)
        );
    }

    #[test]
    fn ensure_async_world_uses_o1_scenery_revision_without_8m_movement_clones() {
        let mut world = Sandbox::new_region(42).expect("regional sandbox");
        let mut state = StreamingState::default();
        state.ensure_async_world(&world, None);
        let snap1 = Arc::clone(state.async_world().expect("initial snapshot"));
        let rev1 = world.scenery_revision();

        // Moving 24+ metres without editing doors/stock/weather must NOT clone `scenery_snapshot()`.
        let p = world.player();
        let _ = world.move_near_outdoor(Point::new(p.x + 24, p.y + 16), 32);
        assert_eq!(world.scenery_revision(), rev1);
        state.ensure_async_world(&world, None);
        let snap_after_move = state.async_world().expect("still cached");
        assert!(
            Arc::ptr_eq(&snap1, snap_after_move),
            "8m+ movement must not trigger redundant scenery_snapshot() clones"
        );

        // Velocity-proportional lookahead scales cleanly in [40, 120] m.
        assert!((vehicle_lookahead_distance_m(0.0) - VEHICLE_LOOKAHEAD_MIN_M).abs() < 1e-4);
        assert!(vehicle_lookahead_distance_m(17.2) > 90.0);
        assert!((vehicle_lookahead_distance_m(30.0) - VEHICLE_LOOKAHEAD_MAX_M).abs() < 1e-4);
    }

    #[test]
    fn active_building_and_near_pinning_track_active_v400_non_grid_building() {
        use worldgen::storeys::StoreyPosition;

        let region =
            RegionalWorld::with_version(42, worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION)
                .expect("v400 regional world");
        let (bldg, fixtures) = region
            .non_grid_towns()
            .iter()
            .flat_map(|t| t.buildings.iter())
            .copied()
            .find_map(|b| {
                if b.use_kind == worldgen::regional::ParcelUse::PocketPark {
                    return None;
                }
                if region
                    .non_grid_building_at_door_or_interior(b.approach_world)
                    .is_some()
                {
                    return None;
                }
                let fx = region.non_grid_interior_fixtures(b.id)?;
                let entry_matches = region
                    .non_grid_building_at_door_or_interior(fx.entry)
                    .is_some_and(|hit| hit.id == b.id);
                entry_matches.then_some((b, fx))
            })
            .expect("v400 non-grid building");

        let mut world =
            Sandbox::from_region_at(region, bldg.approach_world).expect("sandbox at approach");
        let owner = bldg.owner_chunk();
        assert!(!chunk_pinned_near_for_active_non_grid(&world, owner));

        assert!(world.teleport_to_storey(StoreyPosition {
            point: fixtures.entry,
            level: 0,
        }));
        assert_eq!(active_building(&world), Some(bldg.door_world));
        assert!(chunk_pinned_near_for_active_non_grid(&world, owner));
        assert!(chunk_pinned_near_for_active_non_grid(
            &world,
            ChunkCoord::new(owner.x + 1, owner.y - 1)
        ));
        assert!(!chunk_pinned_near_for_active_non_grid(
            &world,
            ChunkCoord::new(owner.x + 2, owner.y)
        ));
    }

    #[test]
    fn wave9_regional_sync_draw_cap_is_one_and_dirty_invalidation_preserves_async_mode() {
        assert_eq!(MAX_SYNC_DRAW_CHUNKS_PER_FRAME, 1);
        let mut state = StreamingState::default();
        let coord = ChunkCoord::new(3, -4);
        assert!(!state.is_chunk_edited(coord));
        // Invalidating stale async tasks for a dirty regional chunk must NOT poison `edited_chunks`
        // or trigger `authoritative_only` failover.
        state.invalidate_chunk_tasks(coord);
        assert!(!state.is_chunk_edited(coord));
        assert!(!state.authoritative_only);
    }
}
