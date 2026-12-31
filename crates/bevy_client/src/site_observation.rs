//! Record ordinary gameplay at any generated site or saved position.
use super::*;
use bevy::{
    diagnostic::DiagnosticsStore,
    render::{
        Render, RenderApp, RenderSystems,
        diagnostic::RenderDiagnosticsPlugin,
        render_resource::{CachedPipelineState, PipelineCache, TextureFormat},
        renderer::RenderAdapterInfo,
    },
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
};
use worldgen::storeys::StoreyPosition;
#[path = "site_observation/controls.rs"]
mod controls;
#[path = "site_observation/daily_showcase.rs"]
pub(crate) mod daily_showcase;
#[path = "site_observation/lifetime_track.rs"]
pub(crate) mod lifetime_track;
#[path = "site_observation/patient_poses.rs"]
mod patient_poses;
#[path = "site_observation/route.rs"]
mod route;
pub(super) use route::install as install_route;
#[path = "site_observation/telemetry.rs"]
pub(crate) mod telemetry;
#[path = "site_observation/walk.rs"]
mod walk;
use serde_json::{Value, json};
use std::time::{Instant, SystemTime};

const ARRIVAL: &str = "01-arrival.png";
const LATER: &str = "02-later.png";
const PROFILE_WARMUP: Duration = Duration::from_secs(2);
/// Consecutive post-chunk render frames with zero `Queued`/`Creating` pipelines required before
/// declaring GPU shader compilation settled.
const PIPELINE_SETTLE_STREAK_FRAMES: u32 = 4;
/// Minimum post-chunk render frames before probing `01-arrival.png` so initial GLTFs & extended
/// materials have queued their specialized pipelines.
const POST_CHUNK_WARMUP_FRAMES: u32 = 6;
/// Consecutive valid 3D center-viewport readback probes that must converge before `render_ready`.
const REQUIRED_CONVERGED_PROBES: u32 = 2;
/// Maximum valid 3D center-viewport probes before accepting a highly dynamic scene (e.g. moving
/// traffic/rain) so convergence never deadlocks live captures.
const MAX_DYNAMIC_VALID_PROBES: u32 = 6;

/// A readback can disappear with the target that requested it. Count
/// rendered frames, since a busy main thread can run ahead of the GPU.
const PROBE_LEASE_FRAMES: u64 = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Probe {
    generation: u64,
    frame: u64,
}
#[derive(Default)]
struct PipelineReadinessCounters {
    render_app_installed: AtomicBool,
    total_pipelines: AtomicUsize,
    pending_pipelines: AtomicUsize,
    ready_pipelines: AtomicUsize,
    render_frames: AtomicU64,
}

/// Shared `RenderApp` -> main-world snapshot of Bevy's [`PipelineCache`] compilation state.
#[derive(Resource, Clone, Default)]
pub(crate) struct ObservationPipelineStatus(Arc<PipelineReadinessCounters>);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PipelineReadinessSnapshot {
    pub render_app_installed: bool,
    pub total_pipelines: usize,
    pub pending_pipelines: usize,
    pub ready_pipelines: usize,
    pub render_frames: u64,
}

impl ObservationPipelineStatus {
    pub(crate) fn snapshot(&self) -> PipelineReadinessSnapshot {
        PipelineReadinessSnapshot {
            render_app_installed: self.0.render_app_installed.load(Ordering::Acquire),
            total_pipelines: self.0.total_pipelines.load(Ordering::Relaxed),
            pending_pipelines: self.0.pending_pipelines.load(Ordering::Relaxed),
            ready_pipelines: self.0.ready_pipelines.load(Ordering::Relaxed),
            render_frames: self.0.render_frames.load(Ordering::Acquire),
        }
    }
}

fn sample_pipeline_cache_readiness(
    cache: Option<Res<PipelineCache>>,
    status: Res<ObservationPipelineStatus>,
) {
    if let Some(cache) = cache.as_deref() {
        let mut total = 0usize;
        let mut pending = 0usize;
        let mut ready = 0usize;
        for pipeline in cache.pipelines() {
            total += 1;
            match pipeline.state {
                CachedPipelineState::Queued | CachedPipelineState::Creating(_) => {
                    pending += 1;
                }
                CachedPipelineState::Ok(_) => {
                    ready += 1;
                }
                CachedPipelineState::Err(_) => {}
            }
        }
        let waiting = cache.waiting_pipelines().count();
        status.0.total_pipelines.store(total, Ordering::Relaxed);
        status
            .0
            .pending_pipelines
            .store(pending.max(waiting), Ordering::Relaxed);
        status.0.ready_pipelines.store(ready, Ordering::Relaxed);
    }
    status.0.render_frames.fetch_add(1, Ordering::Release);
}

/// Summary statistics over the non-HUD 3D scene center viewport (`x in 20%..80%, y in 22%..78%`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SceneCenterMetrics {
    pub sample_count: usize,
    pub mean_luma: f32,
    pub luma_std: f32,
    pub horiz_edge_mean: f32,
    pub vert_edge_mean: f32,
    pub unique_color_buckets: usize,
}

impl SceneCenterMetrics {
    /// Rejects solid clear buffers, blank skyboxes, smooth vertical skybox gradients, and
    /// HUD-only frames (which leave the 3D scene center uniform or horizontally featureless).
    pub(crate) fn has_rendered_3d_scene(&self) -> bool {
        self.sample_count >= 16
            && self.luma_std >= 3.5
            && self.horiz_edge_mean >= 1.5
            && self.unique_color_buckets >= 6
    }

    /// True when two consecutive center-viewport readbacks agree within tolerance, rejecting
    /// mid-compilation shader pop-in jumps (missing road/avatar/sky-hole silhouettes).
    pub(crate) fn converged_with(&self, prev: &Self) -> bool {
        let max_b = self.unique_color_buckets.max(prev.unique_color_buckets);
        let min_b = self.unique_color_buckets.min(prev.unique_color_buckets);
        let bucket_stable = max_b <= 12 || (max_b - min_b) * 10 <= max_b * 4;
        (self.mean_luma - prev.mean_luma).abs() <= 6.0
            && (self.luma_std - prev.luma_std).abs() <= 5.0
            && (self.horiz_edge_mean - prev.horiz_edge_mean).abs() <= 4.0
            && bucket_stable
    }
}

/// Evaluate Rec.709 luminance variance, horizontal/vertical edge energy, and quantized chroma
/// richness strictly inside the non-HUD 3D scene center viewport (`x in 20%..80%, y in 22%..78%`).
pub(crate) fn evaluate_scene_center_frame(
    width: u32,
    height: u32,
    bytes: &[u8],
    bgra: bool,
) -> Option<SceneCenterMetrics> {
    if width < 16 || height < 16 {
        return None;
    }
    let row_bytes = (width as usize).checked_mul(4)?;
    let expected = row_bytes.checked_mul(height as usize)?;
    if bytes.len() < expected {
        return None;
    }
    let x0 = ((width as usize) * 20) / 100;
    let x1 = ((width as usize) * 80) / 100;
    let y0 = ((height as usize) * 22) / 100;
    let y1 = ((height as usize) * 78) / 100;
    if x1 <= x0 + 2 || y1 <= y0 + 2 {
        return None;
    }
    let sx = ((x1 - x0) / 48).max(1);
    let sy = ((y1 - y0) / 32).max(1);

    let sample_rgb = |x: usize, y: usize| -> (u8, u8, u8) {
        let off = y * row_bytes + x * 4;
        if bgra {
            (bytes[off + 2], bytes[off + 1], bytes[off])
        } else {
            (bytes[off], bytes[off + 1], bytes[off + 2])
        }
    };
    let rgb_luma = |r: u8, g: u8, b: u8| -> f32 {
        0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)
    };

    let mut count = 0usize;
    let mut sum_l = 0.0_f64;
    let mut sum_l2 = 0.0_f64;
    let mut horiz_sum = 0.0_f64;
    let mut horiz_n = 0usize;
    let mut vert_sum = 0.0_f64;
    let mut vert_n = 0usize;
    let mut buckets: FxHashSet<u16> = FxHashSet::default();
    let mut prev_row: Vec<f32> = Vec::new();
    let mut curr_row: Vec<f32> = Vec::new();

    let mut y = y0;
    while y < y1 {
        curr_row.clear();
        let mut prev_l: Option<f32> = None;
        let mut col = 0usize;
        let mut x = x0;
        while x < x1 {
            let (r, g, b) = sample_rgb(x, y);
            let l = rgb_luma(r, g, b);
            sum_l += f64::from(l);
            sum_l2 += f64::from(l) * f64::from(l);
            count += 1;
            let bucket = (u16::from(r >> 4) << 8) | (u16::from(g >> 4) << 4) | u16::from(b >> 4);
            buckets.insert(bucket);
            if let Some(pl) = prev_l {
                horiz_sum += f64::from((l - pl).abs());
                horiz_n += 1;
            }
            if let Some(&up_l) = prev_row.get(col) {
                vert_sum += f64::from((l - up_l).abs());
                vert_n += 1;
            }
            prev_l = Some(l);
            curr_row.push(l);
            col += 1;
            x += sx;
        }
        std::mem::swap(&mut prev_row, &mut curr_row);
        y += sy;
    }

    if count == 0 {
        return None;
    }
    let inv = 1.0 / count as f64;
    let mean = sum_l * inv;
    let var = (sum_l2 * inv - mean * mean).max(0.0);
    Some(SceneCenterMetrics {
        sample_count: count,
        mean_luma: mean as f32,
        luma_std: var.sqrt() as f32,
        horiz_edge_mean: if horiz_n > 0 {
            (horiz_sum / horiz_n as f64) as f32
        } else {
            0.0
        },
        vert_edge_mean: if vert_n > 0 {
            (vert_sum / vert_n as f64) as f32
        } else {
            0.0
        },
        unique_color_buckets: buckets.len(),
    })
}

/// Deterministic two-stage readiness tracker for `--observe` `01-arrival.png`:
/// 1. Waits for `PipelineCache` to report zero `Queued`/`Creating` pipelines with stable ready
///    count across consecutive post-chunk frames (skipped cleanly in headless/no-`RenderApp` mode).
/// 2. Requires consecutive non-HUD 3D scene center readbacks to both contain genuine 3D geometry
///    contrast and converge frame-to-frame (rejecting skyboxes, HUD-only frames, and mid-compile
///    missing-pipeline silhouettes).
#[derive(Clone, Debug, Default)]
pub(crate) struct SceneReadinessTracker {
    // Failure timing is separate from evidence of a ready scene.
    progress: [usize; 5],
    last_progress: Duration,
    post_chunk_frames: u32,
    probe_generation: u64,
    pending: Option<Probe>,
    retries: u32,
    last_render_frame: Option<u64>,
    last_ready_pipelines: usize,
    pipeline_stable_streak: u32,
    pipelines_settled: bool,
    last_valid_metrics: Option<SceneCenterMetrics>,
    converged_probe_streak: u32,
    valid_probe_count: u32,
}

impl SceneReadinessTracker {
    /// Large loads can finish their last chunk just as the initial
    /// budget expires. Renew only on new work completed. Repeating a
    /// frame, invalid readback or compile cycle cannot keep us alive.
    fn failure_deadline(
        &mut self,
        elapsed: Duration,
        budget: Duration,
        chunks: usize,
        ready: usize,
    ) -> Duration {
        let reached = [
            chunks,
            ready,
            self.post_chunk_frames.min(POST_CHUNK_WARMUP_FRAMES) as usize,
            self.pipeline_stable_streak
                .min(PIPELINE_SETTLE_STREAK_FRAMES) as usize,
            self.valid_probe_count.min(MAX_DYNAMIC_VALID_PROBES) as usize,
        ];
        for (high, value) in self.progress.iter_mut().zip(reached) {
            if value > *high {
                *high = value;
                self.last_progress = elapsed;
            }
        }
        (self.last_progress + budget).min(budget * 3)
    }

    fn request_probe(&mut self) -> Option<Probe> {
        if !self.pipelines_settled || self.converged() {
            return None;
        }
        let frame = self.last_render_frame.unwrap_or_default();
        if let Some(active) = self.pending {
            if frame.saturating_sub(active.frame) < PROBE_LEASE_FRAMES {
                return None;
            }
            self.retries = self.retries.saturating_add(1);
        }
        self.pending = Some(Probe {
            generation: self.probe_generation,
            frame,
        });
        self.pending
    }

    fn receive_probe(&mut self, probe: Probe) -> bool {
        if self.pending != Some(probe) {
            return false;
        }
        self.pending = None;
        true
    }

    /// A late readback cannot qualify a newer scene. Invalidate the entire
    /// streak together if either the visible ring or the material set changes.
    fn invalidate_probes(&mut self) {
        if self.pipelines_settled {
            self.probe_generation = self.probe_generation.wrapping_add(1);
        }
        self.pipelines_settled = false;
        self.pending = None;
        self.last_valid_metrics = None;
        self.converged_probe_streak = 0;
        self.valid_probe_count = 0;
    }

    pub(crate) fn update_pipeline_gate(
        &mut self,
        snap: PipelineReadinessSnapshot,
        chunks_ready: bool,
    ) -> bool {
        if !chunks_ready {
            self.invalidate_probes();
            self.last_render_frame = Some(snap.render_frames);
            self.post_chunk_frames = 0;
            self.pipeline_stable_streak = 0;
            return false;
        }
        if !snap.render_app_installed {
            self.pipelines_settled = true;
            return true;
        }
        let advanced = self
            .last_render_frame
            .is_none_or(|prev| snap.render_frames > prev);
        if advanced {
            self.last_render_frame = Some(snap.render_frames);
            self.post_chunk_frames = self.post_chunk_frames.saturating_add(1);
        }
        let ready =
            snap.total_pipelines > 0 && snap.ready_pipelines > 0 && snap.pending_pipelines == 0;
        if !ready || snap.ready_pipelines != self.last_ready_pipelines {
            self.invalidate_probes();
            self.last_ready_pipelines = snap.ready_pipelines;
            self.pipeline_stable_streak = 0;
        }
        if ready && advanced && self.post_chunk_frames >= POST_CHUNK_WARMUP_FRAMES {
            self.pipeline_stable_streak = self.pipeline_stable_streak.saturating_add(1);
            self.pipelines_settled = self.pipeline_stable_streak >= PIPELINE_SETTLE_STREAK_FRAMES;
        }
        self.pipelines_settled
    }

    fn converged(&self) -> bool {
        self.pipelines_settled
            && (self.converged_probe_streak >= REQUIRED_CONVERGED_PROBES
                || self.valid_probe_count >= MAX_DYNAMIC_VALID_PROBES)
    }

    pub(crate) fn observe_probe_metrics(&mut self, metrics: Option<SceneCenterMetrics>) -> bool {
        let Some(curr) = metrics else {
            self.last_valid_metrics = None;
            self.converged_probe_streak = 0;
            return false;
        };
        if !curr.has_rendered_3d_scene() {
            self.last_valid_metrics = None;
            self.converged_probe_streak = 0;
            return false;
        }
        self.valid_probe_count = self.valid_probe_count.saturating_add(1);
        if let Some(prev) = self.last_valid_metrics {
            if curr.converged_with(&prev) {
                self.converged_probe_streak = self.converged_probe_streak.saturating_add(1);
            } else {
                // Significant jump (e.g., new chunk/material pipeline finished rendering) ->
                // treat current frame as the new convergence baseline.
                self.converged_probe_streak = 1;
            }
        } else {
            self.converged_probe_streak = 1;
        }
        self.last_valid_metrics = Some(curr);
        self.converged()
    }
}

/// P6 (*Truth Tracks*) observer-only interest-field grid spacing (`4.0 m` cells).
pub const INTEREST_FIELD_CELL_PITCH_M: f32 = 4.0;
/// Horizontal ray count for the observer frustum interest scorer (`20 x 11 = 220` rays).
pub const INTEREST_FRUSTUM_RAYS_X: usize = 20;
/// Vertical ray count for the observer frustum interest scorer (`20 x 11 = 220` rays).
pub const INTEREST_FRUSTUM_RAYS_Y: usize = 11;
/// Total rays cast across the camera frustum grid (`220`).
pub const INTEREST_FRUSTUM_TOTAL_RAYS: usize = INTEREST_FRUSTUM_RAYS_X * INTEREST_FRUSTUM_RAYS_Y;
/// Radius (`150.0 m`) within which nocturnal street luminaires are audited.
pub const INTEREST_NOCTURNAL_LUMINAIRE_RADIUS_M: f32 = 150.0;
/// Minimum nocturnal street luminaire count within `150.0 m` for a legible night framing.
pub const INTEREST_NOCTURNAL_LUMINAIRE_MIN_COUNT: usize = 4;

/// Semantic category recorded inside the observer-only `4 m` interest field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InterestFeatureKind {
    ArchitectureFacade,
    LandmarkMonument,
    WaterfrontShore,
    CivicPlazaOrPark,
    StreetLuminaire,
    MovingTrafficOrPedestrian,
    VegetationCanopy,
}

impl InterestFeatureKind {
    const fn vertical_half_extent_m(self) -> f32 {
        match self {
            Self::LandmarkMonument | Self::ArchitectureFacade => 8.5,
            Self::StreetLuminaire | Self::VegetationCanopy => 5.0,
            Self::WaterfrontShore | Self::CivicPlazaOrPark | Self::MovingTrafficOrPedestrian => 3.0,
        }
    }
}

/// Camera frustum description passed to [`InterestFieldFrustumScorer::score_frustum`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObserverFrustumSpec {
    pub eye_pos: Vec3,
    pub forward: Vec3,
    pub up: Vec3,
    pub vertical_fov_deg: f32,
    pub aspect_ratio: f32,
    pub near_m: f32,
    pub far_m: f32,
    pub is_nocturnal: bool,
}

impl Default for ObserverFrustumSpec {
    fn default() -> Self {
        Self {
            eye_pos: Vec3::new(0.0, 2.2, 0.0),
            forward: Vec3::NEG_Z,
            up: Vec3::Y,
            vertical_fov_deg: 45.0,
            aspect_ratio: 1440.0 / 900.0,
            near_m: 2.0,
            far_m: INTEREST_NOCTURNAL_LUMINAIRE_RADIUS_M,
            is_nocturnal: false,
        }
    }
}

/// Quantitative framing & nocturnal luminaire readout produced by [`InterestFieldFrustumScorer`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrustumInterestReport {
    pub rays_cast: usize,
    pub rays_hit_interest: usize,
    pub frustum_coverage_01: f32,
    pub weighted_interest_score: f32,
    pub unique_cells_hit: usize,
    pub nocturnal_luminaires_within_150m: usize,
    pub nocturnal_luminaires_in_frustum: usize,
    pub meets_nocturnal_luminaire_threshold: bool,
    pub cell_pitch_m: f32,
}

#[derive(Clone, Copy, Debug)]
struct InterestCellAccumulator {
    total_weight: f32,
    weighted_y_sum: f32,
    max_half_extent_m: f32,
    luminaire_count: usize,
}

/// P6 (*Truth Tracks*) observer-only `4 m` interest-field frustum scorer (`20 x 11` frustum rays
/// and `>= 4` nocturnal luminaire threshold within `150 m`). Strictly read-only: zero worldgen
/// or simulation state mutation.
#[derive(Clone, Debug)]
pub struct InterestFieldFrustumScorer {
    cell_pitch_m: f32,
    rays_x: usize,
    rays_y: usize,
    nocturnal_luminaire_radius_m: f32,
    nocturnal_luminaire_min_count: usize,
    cells: BTreeMap<[i32; 2], InterestCellAccumulator>,
    luminaire_positions: Vec<Vec3>,
}

impl Default for InterestFieldFrustumScorer {
    fn default() -> Self {
        Self::new()
    }
}

impl InterestFieldFrustumScorer {
    pub fn new() -> Self {
        Self {
            cell_pitch_m: INTEREST_FIELD_CELL_PITCH_M,
            rays_x: INTEREST_FRUSTUM_RAYS_X,
            rays_y: INTEREST_FRUSTUM_RAYS_Y,
            nocturnal_luminaire_radius_m: INTEREST_NOCTURNAL_LUMINAIRE_RADIUS_M,
            nocturnal_luminaire_min_count: INTEREST_NOCTURNAL_LUMINAIRE_MIN_COUNT,
            cells: BTreeMap::new(),
            luminaire_positions: Vec::new(),
        }
    }

    pub fn cell_pitch_m(&self) -> f32 {
        self.cell_pitch_m
    }

    pub fn ray_grid_dims(&self) -> (usize, usize) {
        (self.rays_x, self.rays_y)
    }

    pub fn populated_cell_count(&self) -> usize {
        self.cells.len()
    }

    #[inline]
    pub fn world_to_cell(&self, world_xz: Vec2) -> [i32; 2] {
        [
            (world_xz.x / self.cell_pitch_m).floor() as i32,
            (world_xz.y / self.cell_pitch_m).floor() as i32,
        ]
    }

    #[inline]
    pub fn cell_center_xz(&self, cell_xz: [i32; 2]) -> Vec2 {
        Vec2::new(
            (cell_xz[0] as f32 + 0.5) * self.cell_pitch_m,
            (cell_xz[1] as f32 + 0.5) * self.cell_pitch_m,
        )
    }

    /// Record a read-only spatial observation into the `4 m` interest cell grid.
    pub fn add_observation(&mut self, world_pos: Vec3, kind: InterestFeatureKind, weight: f32) {
        let w = weight.max(0.0);
        if !w.is_finite() || w <= 0.0 {
            return;
        }
        let cell = self.world_to_cell(Vec2::new(world_pos.x, world_pos.z));
        let half_ext = kind.vertical_half_extent_m();
        let is_lum = kind == InterestFeatureKind::StreetLuminaire;
        if is_lum {
            self.luminaire_positions.push(world_pos);
        }
        self.cells
            .entry(cell)
            .and_modify(|acc| {
                acc.total_weight += w;
                acc.weighted_y_sum += world_pos.y * w;
                acc.max_half_extent_m = acc.max_half_extent_m.max(half_ext);
                if is_lum {
                    acc.luminaire_count += 1;
                }
            })
            .or_insert(InterestCellAccumulator {
                total_weight: w,
                weighted_y_sum: world_pos.y * w,
                max_half_extent_m: half_ext,
                luminaire_count: usize::from(is_lum),
            });
    }

    /// Build a strictly read-only `4 m` interest field around `center` from `&Sandbox` without
    /// mutating any worldgen, chunk, or simulation state.
    pub fn from_sandbox_read_only(world: &Sandbox, center: Point, radius_m: f32) -> Self {
        let mut scorer = Self::new();
        let r = radius_m.clamp(8.0, INTEREST_NOCTURNAL_LUMINAIRE_RADIUS_M) as i32;
        let stride = INTEREST_FIELD_CELL_PITCH_M as i32;

        let mut dy = -r;
        while dy <= r {
            let mut dx = -r;
            while dx <= r {
                if dx * dx + dy * dy <= r * r {
                    let pt = Point::new(center.x + dx, center.y + dy);
                    let tile = world.tile(pt);
                    let pos = Vec3::new(pt.x as f32, f32::from(tile.elevation) * 0.25, pt.y as f32);
                    match tile.feature {
                        Some(Feature::Wall | Feature::Door) => {
                            scorer.add_observation(
                                pos + Vec3::Y * 2.4,
                                InterestFeatureKind::ArchitectureFacade,
                                1.4,
                            );
                        }
                        Some(Feature::Relay | Feature::Supply) => {
                            scorer.add_observation(
                                pos + Vec3::Y * 1.8,
                                InterestFeatureKind::LandmarkMonument,
                                1.8,
                            );
                        }
                        _ => {}
                    }
                    match tile.terrain {
                        worldgen::Terrain::Water | worldgen::Terrain::Bridge => {
                            scorer.add_observation(pos, InterestFeatureKind::WaterfrontShore, 1.25);
                        }
                        worldgen::Terrain::Pavement => {
                            scorer.add_observation(
                                pos,
                                InterestFeatureKind::CivicPlazaOrPark,
                                0.75,
                            );
                        }
                        worldgen::Terrain::Forest => {
                            scorer.add_observation(
                                pos + Vec3::Y * 2.0,
                                InterestFeatureKind::VegetationCanopy,
                                0.60,
                            );
                        }
                        _ => {}
                    }
                }
                dx += stride;
            }
            dy += stride;
        }

        if let sandbox_world::WorldSource::Region(region) = world.worldgen() {
            let min_c = Point::new(center.x - r, center.y - r).chunk();
            let max_c = Point::new(center.x + r, center.y + r).chunk();
            for cy in min_c.y..=max_c.y {
                for cx in min_c.x..=max_c.x {
                    let coord = ChunkCoord::new(cx, cy);
                    for util in region.utilities_in_chunk(coord) {
                        if util.kind == worldgen::regional::UtilityKind::PowerPole {
                            let dx = (util.point.x - center.x) as f32;
                            let dz = (util.point.y - center.y) as f32;
                            if dx * dx + dz * dz <= radius_m * radius_m {
                                scorer.add_observation(
                                    Vec3::new(util.point.x as f32, 3.3, util.point.y as f32),
                                    InterestFeatureKind::StreetLuminaire,
                                    1.6,
                                );
                            }
                        }
                    }
                }
            }
        }

        scorer
    }

    /// Score a camera frustum over the `20 x 11` ray lattice (`220` rays) against the `4 m`
    /// interest grid and verify the `>= 4` nocturnal luminaire threshold within `150 m`.
    pub fn score_frustum(&self, frustum: &ObserverFrustumSpec) -> FrustumInterestReport {
        let fwd = frustum.forward.normalize_or(Vec3::NEG_Z);
        let up_hint = if fwd.dot(frustum.up.normalize_or(Vec3::Y)).abs() > 0.98 {
            Vec3::X
        } else {
            frustum.up.normalize_or(Vec3::Y)
        };
        let right = fwd.cross(up_hint).normalize_or(Vec3::X);
        let up = right.cross(fwd).normalize_or(Vec3::Y);

        let tan_half_y = (frustum.vertical_fov_deg.clamp(10.0, 120.0).to_radians() * 0.5).tan();
        let tan_half_x = tan_half_y * frustum.aspect_ratio.clamp(0.5, 4.0);
        let near_m = frustum.near_m.max(0.5);
        let far_m = frustum
            .far_m
            .max(near_m + self.cell_pitch_m)
            .min(self.nocturnal_luminaire_radius_m);
        let step_m = (self.cell_pitch_m * 0.5).max(1.0);

        let rays_cast = self.rays_x * self.rays_y;
        let mut rays_hit_interest = 0usize;
        let mut weighted_interest_score = 0.0_f32;
        let mut unique_cells = BTreeSet::new();
        let mut luminaire_cells_in_frustum = BTreeSet::new();

        for ry in 0..self.rays_y {
            let v = 1.0 - ((ry as f32 + 0.5) / self.rays_y as f32) * 2.0;
            for rx in 0..self.rays_x {
                let u = ((rx as f32 + 0.5) / self.rays_x as f32) * 2.0 - 1.0;
                let dir = (fwd + right * (u * tan_half_x) + up * (v * tan_half_y)).normalize();
                // Gently favor center / rule-of-thirds composition over extreme corners.
                let radial_weight = (1.0 - 0.35 * (u * u + v * v).min(1.0)).max(0.55);

                let mut best_ray_score = 0.0_f32;
                let mut best_cell: Option<[i32; 2]> = None;
                let mut dist = near_m;
                while dist <= far_m {
                    let p = frustum.eye_pos + dir * dist;
                    let cell = self.world_to_cell(Vec2::new(p.x, p.z));
                    if let Some(acc) = self.cells.get(&cell) {
                        let mean_y = acc.weighted_y_sum / acc.total_weight.max(1e-5);
                        if (p.y - mean_y).abs() <= acc.max_half_extent_m {
                            let dist_atten = 1.0 / (1.0 + dist / 48.0);
                            let nocturnal_bonus = if frustum.is_nocturnal && acc.luminaire_count > 0
                            {
                                1.45
                            } else {
                                1.0
                            };
                            let sample_score =
                                acc.total_weight * dist_atten * radial_weight * nocturnal_bonus;
                            if sample_score > best_ray_score {
                                best_ray_score = sample_score;
                                best_cell = Some(cell);
                            }
                            if acc.luminaire_count > 0 {
                                luminaire_cells_in_frustum.insert(cell);
                            }
                        }
                    }
                    dist += step_m;
                }

                if let Some(hit_cell) = best_cell {
                    rays_hit_interest += 1;
                    weighted_interest_score += best_ray_score;
                    unique_cells.insert(hit_cell);
                }
            }
        }

        let rad_sq = self.nocturnal_luminaire_radius_m * self.nocturnal_luminaire_radius_m;
        let nocturnal_luminaires_within_150m = self
            .luminaire_positions
            .iter()
            .filter(|pos| {
                let dx = pos.x - frustum.eye_pos.x;
                let dz = pos.z - frustum.eye_pos.z;
                dx * dx + dz * dz <= rad_sq
            })
            .count();
        let nocturnal_luminaires_in_frustum: usize = luminaire_cells_in_frustum
            .iter()
            .filter_map(|c| self.cells.get(c).map(|acc| acc.luminaire_count))
            .sum();
        let meets_nocturnal_luminaire_threshold = !frustum.is_nocturnal
            || nocturnal_luminaires_within_150m >= self.nocturnal_luminaire_min_count;

        FrustumInterestReport {
            rays_cast,
            rays_hit_interest,
            frustum_coverage_01: if rays_cast > 0 {
                rays_hit_interest as f32 / rays_cast as f32
            } else {
                0.0
            },
            weighted_interest_score,
            unique_cells_hit: unique_cells.len(),
            nocturnal_luminaires_within_150m,
            nocturnal_luminaires_in_frustum,
            meets_nocturnal_luminaire_threshold,
            cell_pitch_m: self.cell_pitch_m,
        }
    }

    /// Pure observer-only helper selecting the highest-scoring yaw angle (`deg`) among candidates.
    pub fn select_best_yaw_deg(
        &self,
        base_frustum: &ObserverFrustumSpec,
        candidate_yaws_deg: &[f32],
    ) -> Option<(f32, FrustumInterestReport)> {
        let mut best: Option<(f32, FrustumInterestReport)> = None;
        for &yaw_deg in candidate_yaws_deg {
            let (sy, cy) = yaw_deg.to_radians().sin_cos();
            let spec = ObserverFrustumSpec {
                forward: Vec3::new(sy, base_frustum.forward.y, -cy).normalize_or(Vec3::NEG_Z),
                ..*base_frustum
            };
            let report = self.score_frustum(&spec);
            let better = match best {
                None => true,
                Some((_, prev)) => {
                    (
                        report.meets_nocturnal_luminaire_threshold,
                        report.weighted_interest_score,
                    ) > (
                        prev.meets_nocturnal_luminaire_threshold,
                        prev.weighted_interest_score,
                    )
                }
            };
            if better {
                best = Some((yaw_deg, report));
            }
        }
        best
    }
}

const BETWEEN_UPDATES: &str = "between_updates";
type StageSamples = BTreeMap<&'static str, Vec<(u64, u64)>>;

/// These intervals measure wall time between schedule boundaries. Stage
/// times include overlapping work from other systems and are not GPU timers.
#[derive(Resource, Default)]
struct RouteStages {
    previous: Option<Instant>,
    first: Option<Instant>,
    completed: Option<(u64, u64)>,
    cycle: u64,
    intervals: StageSamples,
    after_hud: StageSamples,
}

impl RouteStages {
    // First closes the previous update. Never pair its gap with work that
    // happens later in this update, or shift samples when a marker is absent.
    fn mark(&mut self, label: &'static str, now: Instant) {
        if self.previous.is_none() && label != BETWEEN_UPDATES {
            return;
        }
        if let Some(previous) = self.previous.replace(now) {
            let us = now.duration_since(previous).as_micros() as u64;
            self.intervals
                .entry(label)
                .or_default()
                .push((self.cycle, us));
        }
        if label == BETWEEN_UPDATES {
            // Time<Real> may instead hold the timestamp sent from the
            // render thread. Use the same clock as every schedule marker.
            self.completed = self
                .first
                .replace(now)
                .map(|first| (self.cycle, now.duration_since(first).as_micros() as u64));
            self.cycle += 1;
        }
    }

    fn at(samples: &StageSamples, cycle: u64) -> BTreeMap<&'static str, u64> {
        samples
            .iter()
            .filter_map(|(&label, values)| {
                let index = values.binary_search_by_key(&cycle, |&(id, _)| id).ok()?;
                Some((label, values[index].1))
            })
            .collect()
    }

    fn report(&self, samples: &StageSamples) -> Value {
        let stages: BTreeMap<_, _> = samples
            .iter()
            .map(|(&label, values)| {
                let mut times: Vec<_> = values
                    .iter()
                    .take_while(|(id, _)| *id < self.cycle)
                    .map(|&(_, us)| us)
                    .collect();
                (label, interval_percentiles(&mut times))
            })
            .collect();
        json!(stages)
    }
}

fn stage(label: &'static str) -> impl FnMut(ResMut<RouteStages>, Res<Observation>) {
    move |mut stages: ResMut<RouteStages>, observation: Res<Observation>| {
        if !observation.render_ready() {
            return;
        }
        stages.mark(label, Instant::now());
    }
}

// PostUpdate can overlap work in several system sets. Record the elapsed
// time to each scheduling boundary without splitting the total or forcing
// any additional ordering among the gameplay systems.
fn after_hud(label: &'static str) -> impl FnMut(ResMut<RouteStages>) {
    move |mut stages: ResMut<RouteStages>| {
        if let Some(t) = stages.previous {
            let us = t.elapsed().as_micros() as u64;
            let cycle = stages.cycle;
            stages.after_hud.entry(label).or_default().push((cycle, us));
        }
    }
}

fn install_route_profile(app: &mut App) {
    use bevy::camera::visibility::VisibilitySystems::{
        CalculateBounds, CheckVisibility, UpdateFrusta, VisibilityPropagate,
    };
    use bevy::transform::TransformSystems::Propagate;
    assembly_view::vegetation_cost::install(app);
    app.init_resource::<RouteStages>()
        .add_systems(First, stage(BETWEEN_UPDATES))
        .add_systems(
            Update,
            (
                stage("before_input").before(SimSet::Input),
                stage("input_and_sim")
                    .after(SimSet::SimClock)
                    .before(SimSet::Rebase),
                stage("rebase_and_stream")
                    .after(SimSet::Stream)
                    .before(SimSet::SyncViews),
                stage("view_and_hud").after(SimSet::Hud),
            ),
        )
        .add_systems(
            PostUpdate,
            (
                after_hud("characters_ready")
                    .after(crate::character_cast::CharacterCastPostSet)
                    .before(Propagate),
                after_hud("transforms_ready")
                    .after(Propagate)
                    .before(CheckVisibility),
                after_hud("bounds_ready")
                    .after(CalculateBounds)
                    .before(CheckVisibility),
                after_hud("frusta_ready")
                    .after(UpdateFrusta)
                    .after(VisibilityPropagate)
                    .before(CheckVisibility),
                after_hud("audio_dispatched").after(crate::footfall_audio::dispatch),
                after_hud("visibility_ready").after(CheckVisibility),
            ),
        )
        .add_systems(
            Last,
            stage("post_update").before(assembly_view::vegetation_cost::Collection),
        );
}

#[derive(Default)]
struct RouteProfile {
    stream_ready_at: Option<Duration>,
    previous_view: Option<(StoreyPosition, bool)>,
    real_delta_us: Vec<u64>,
    frames: Vec<ProfileFrame>,
    stream_us: Vec<u64>,
    outdoor_us: Vec<u64>,
    gpu_last_sample: FxHashMap<String, Instant>,
    gpu_passes_us: BTreeMap<String, Vec<u64>>,
}

struct ProfileFrame {
    cycle: u64,
    terrain_pending: Option<usize>,
    interval_us: u64,
    at: StoreyPosition,
    focused: bool,
}

#[derive(SystemParam)]
struct ObservationView<'w, 's> {
    players: Query<'w, 's, &'static crate::explorer_figure::ExplorerCc0Player>,
    wall_time: Res<'w, Time<Real>>,
    storeys: Res<'w, ActiveStoreyView>,
    interior: Option<Res<'w, crate::assembly_view::ActiveNonGridInterior>>,
    machines: Query<
        'w,
        's,
        (
            &'static crate::assembly_view::TownDrive,
            &'static bevy::prelude::Transform,
        ),
    >,
    screenings: Query<'w, 's, &'static crate::assembly_view::TownProjection>,
    outlets: Query<'w, 's, &'static crate::assembly_view::TownWater>,
    courses: Query<'w, 's, &'static crate::assembly_view::TownCourse>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    adapter: Option<Res<'w, RenderAdapterInfo>>,
    quality: Option<Res<'w, assembly_view::quality::QualityTier>>,
    diagnostics: Option<Res<'w, DiagnosticsStore>>,
    stages: Option<Res<'w, RouteStages>>,
    vegetation: assembly_view::vegetation_cost::RouteView<'w, 's>,
}

impl ObservationView<'_, '_> {
    fn record_fittings(&self, sample: &mut Value) {
        let Some(interior) = &self.interior else {
            return;
        };
        if let Some(key) = interior.key {
            sample["town_interior"] = json!({
                "address":key.building_id, "floor":key.level,
                "fixtures":interior.fixture_count, "displayed_units":interior.displayed_units()
            });
            if !self.outlets.is_empty() {
                sample["town_interior"]["outlets"]=json!(self.outlets.iter().map(|water|
                        json!({"position":water.at,"jets":water.count(),"running":water.running()})).collect::<Vec<_>>());
            }
            if !self.courses.is_empty() {
                sample["town_interior"]["courses"] = json!(
                    self.courses
                        .iter()
                        .filter(|course| course.running())
                        .map(|course| course.at)
                        .collect::<Vec<_>>()
                );
            }
            if !self.machines.is_empty() {
                sample["town_interior"]["machines"]=json!(self.machines.iter().map(|(drive,pose)|
                    json!({"position":drive.at,"rpm":drive.rpm,"angle_rad":drive.rest.angle_between(pose.rotation)})).collect::<Vec<_>>());
            }
            if let Ok(show) = self.screenings.single() {
                sample["town_interior"]["projection"] = json!({
                    "panels":show.panels, "running":show.running, "frame":show.frame
                });
            }
        }
    }
}

impl RouteProfile {
    fn warmup_ready(&mut self, exp: &Expedition, now: Duration) -> bool {
        if !exp.views.contains_key(&exp.world.player().chunk())
            || exp.views.len() != exp.world.resident().len()
        {
            self.stream_ready_at = None;
            return false;
        }
        now.saturating_sub(*self.stream_ready_at.get_or_insert(now)) >= PROFILE_WARMUP
    }

    fn sample_gpu_diagnostics(&mut self, store: &DiagnosticsStore) {
        for diagnostic in store.iter() {
            let path = diagnostic.path().as_str();
            if !path.starts_with("render/") || !path.ends_with("/elapsed_gpu") {
                continue;
            }
            let Some(measurement) = diagnostic.measurement() else {
                continue;
            };
            if self.gpu_last_sample.get(path) == Some(&measurement.time) {
                continue;
            }
            self.gpu_last_sample
                .insert(path.to_owned(), measurement.time);
            let us = (measurement.value * 1000.0).max(0.0).round() as u64;
            self.gpu_passes_us
                .entry(path.to_owned())
                .or_default()
                .push(us);
        }
    }

    fn record_update(
        &mut self,
        stages: &RouteStages,
        at: StoreyPosition,
        focused: bool,
        terrain_pending: Option<usize>,
        real_delta: Duration,
    ) {
        // The player may have crossed a doorway by the time we can report
        // the previous cycle. Keep its own storey and both focus boundaries.
        let previous = self.previous_view.replace((at, focused));
        if let (Some((cycle, interval_us)), Some((at, was_focused))) = (stages.completed, previous)
        {
            self.frames.push(ProfileFrame {
                cycle,
                interval_us,
                at,
                focused: was_focused && focused,
                terrain_pending,
            });
            self.real_delta_us.push(real_delta.as_micros() as u64);
        }
    }

    fn slowest(&self, stages: Option<&RouteStages>) -> Vec<Value> {
        let mut ranked: Vec<_> = self.frames.iter().enumerate().collect();
        ranked
            .sort_unstable_by_key(|&(index, frame)| (std::cmp::Reverse(frame.interval_us), index));
        ranked
            .into_iter()
            .take(5)
            .map(|(index, frame)| {
                json!({
                    "interval_index":index, "interval_us":frame.interval_us,
                    "at":frame.at, "focused":frame.focused,
                    "terrain_pending":frame.terrain_pending,
                    "stage_us":stages.map(|s| RouteStages::at(&s.intervals, frame.cycle)),
                    "after_hud_us":stages.map(|s| RouteStages::at(&s.after_hud, frame.cycle)),
                })
            })
            .collect()
    }

    fn finish(&mut self, exp: &Expedition, view: &ObservationView) -> Result<(), String> {
        let world = &exp.world;
        let first = self.frames.first().map(|frame| frame.at);
        let last = self.frames.last().map(|frame| frame.at);
        let unfocused = self.frames.iter().filter(|frame| !frame.focused).count();
        let mut frame_us: Vec<_> = self.frames.iter().map(|f| f.interval_us).collect();
        let intervals = interval_percentiles(&mut frame_us);
        let stream = interval_percentiles(&mut self.stream_us);
        let outdoors = interval_percentiles(&mut self.outdoor_us);
        let gpu_passes_us: BTreeMap<String, Value> = self
            .gpu_passes_us
            .iter_mut()
            .map(|(path, samples)| (path.clone(), interval_percentiles(samples)))
            .collect();
        use bevy::tasks::{AsyncComputeTaskPool, ComputeTaskPool, IoTaskPool};
        let slowest = self.slowest(view.stages.as_deref());
        let window = view.windows.single().ok().map(|window| {
            json!({
                "width":window.physical_width(),"height":window.physical_height(),
                "requested_present_mode":format!("{:?}", window.present_mode),
            })
        });
        let adapter = view.adapter.as_ref().map(|info| {
            json!({
                "name":info.name,"backend":format!("{:?}", info.backend),
            })
        });
        let save = checked_save(world, None)?;
        fs::write(exp.capture_dir.join("route-save.json"), save).map_err(|e| e.to_string())?;
        let report = json!({
            "seed":world.seed(), "generator":world.generation_version(),
            "warmup_seconds":PROFILE_WARMUP.as_secs(),
            "metric":"wall interval between game updates",
            "interval_clock":"main_first", "time_real_delta_us":interval_percentiles(&mut self.real_delta_us),
            "frame_interval_us":intervals, "unfocused_samples":unfocused,
            // Keep wall intervals paired with focus. A different refresh
            // target can be evaluated without walking the route again.
            "focused_intervals_us": self.frames.iter().filter(|f| f.focused).map(|f| f.interval_us).collect::<Vec<_>>(),
            "focused_terrain_pending": self.frames.iter().filter(|f| f.focused).map(|f| f.terrain_pending).collect::<Vec<_>>(),
            "task_threads": {
                "compute":ComputeTaskPool::try_get().map(|pool| pool.thread_num()),
                "async_compute":AsyncComputeTaskPool::try_get().map(|pool| pool.thread_num()),
                "io":IoTaskPool::try_get().map(|pool| pool.thread_num()),
            },
            "quality": view.quality.as_deref().map(|q| q.as_str()),
            "camera_settings": {
                "mode": format!("{:?}", exp.camera_mode),
                "walk_distance_m": exp.archviz_walk_distance_m,
                "eye_height_m": exp.archviz_eye_height_m,
                "fov_deg": exp.archviz_fov_deg,
                "yaw_deg": exp.archviz_yaw_deg,
                "pitch_deg": exp.archviz_pitch_deg,
                "orbit_deg": exp.camera_orbit_deg,
            },
            "stream_view_cpu_us":stream,
            "outdoor_chunk_cpu_us":outdoors,
            "gpu_passes_us":gpu_passes_us,
            "stage_us":view.stages.as_deref().map(|s| s.report(&s.intervals)),
            "after_hud_us":view.stages.as_deref().map(|s| s.report(&s.after_hud)),
            "vegetation":view.vegetation.report(),
            "first_sample_at":first, "last_sample_at":last, "slowest_frames":slowest,
            "window":window, "render_adapter":adapter, "save_round_trip":true,
        });
        fs::write(
            exp.capture_dir.join("route-profile.json"),
            serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
    }
}

fn interval_percentiles(frames: &mut [u64]) -> Value {
    frames.sort_unstable();
    let percentile = |p: usize| {
        let rank = (frames.len() * p).div_ceil(100);
        frames.get(rank.saturating_sub(1)).copied()
    };
    json!({
        "samples":frames.len(), "p50":percentile(50), "p95":percentile(95),
        "p99":percentile(99),
    })
}

#[derive(Resource)]
pub(crate) struct Observation {
    started: SystemTime,
    first_frame_at: Option<Instant>,
    render_ready: bool,
    timeout_probe: Option<(Option<SceneCenterMetrics>, Image)>,
    readiness: SceneReadinessTracker,
    start_tick: Option<u64>,
    arrival: Option<Value>,
    pending_pose_shot: Option<&'static str>,
    draining: Option<Instant>,
    route_profile: Option<RouteProfile>,
}

impl Observation {
    pub(crate) fn render_ready(&self) -> bool {
        self.render_ready
    }

    pub(crate) fn profiling(&self) -> bool {
        self.route_profile.is_some()
    }

    pub(crate) fn finished(&self) -> bool {
        self.draining.is_some()
    }

    pub(crate) fn record_stream_work(&mut self, elapsed: Duration) {
        if let Some(profile) = &mut self.route_profile
            && !profile.frames.is_empty()
        {
            profile.stream_us.push(elapsed.as_micros() as u64);
        }
    }

    pub(crate) fn record_outdoor_work(&mut self, started: Instant) {
        if let Some(profile) = &mut self.route_profile
            && !profile.frames.is_empty()
        {
            profile
                .outdoor_us
                .push(started.elapsed().as_micros() as u64);
        }
    }
}

pub(super) fn install(
    app: &mut App,
    seconds: Option<u32>,
    profile_route: bool,
    routine_act: Option<daily_showcase::RoutineAct>,
    lifetime_track_count: Option<usize>,
) {
    if profile_route {
        install_route_profile(app);
    }
    if profile_route
        && app.is_plugin_added::<bevy::render::RenderPlugin>()
        && !app.is_plugin_added::<RenderDiagnosticsPlugin>()
    {
        app.add_plugins(RenderDiagnosticsPlugin);
    }
    if let Some(count) = lifetime_track_count {
        app.insert_resource(lifetime_track::LifetimeTrackDriver::new(count))
            .add_systems(
                Update,
                lifetime_track::drive
                    .in_set(gameplay::ObserveWorld)
                    .before(record)
                    .run_if(|observer: Res<Observation>| observer.render_ready()),
            );
    }
    if let Some(seconds) = seconds {
        app.insert_resource(walk::Walk::new(seconds)).add_systems(
            Update,
            walk::drive
                .in_set(gameplay::ObserveWorld)
                .before(record)
                .run_if(|observer: Res<Observation>| observer.render_ready()),
        );
    }
    if let Some(act) = routine_act {
        let dur = seconds.unwrap_or(14);
        app.insert_resource(daily_showcase::RoutineShowcase::new(act, dur));
        if seconds.is_some() {
            app.add_systems(
                Update,
                daily_showcase::drive
                    .in_set(gameplay::ObserveWorld)
                    .after(walk::drive)
                    .before(record)
                    .run_if(|observer: Res<Observation>| observer.render_ready()),
            );
        } else {
            app.add_systems(
                Update,
                daily_showcase::drive
                    .in_set(gameplay::ObserveWorld)
                    .before(record)
                    .run_if(|observer: Res<Observation>| observer.render_ready()),
            );
        }
    }
    let pipeline_status = ObservationPipelineStatus::default();
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        pipeline_status
            .0
            .render_app_installed
            .store(true, Ordering::Release);
        render_app
            .insert_resource(pipeline_status.clone())
            .add_systems(
                Render,
                sample_pipeline_cache_readiness.in_set(RenderSystems::Cleanup),
            );
    }
    app.init_resource::<telemetry::ShowcaseTelemetry>()
        .init_resource::<ExplorerMotionOverride>()
        .insert_resource(pipeline_status)
        .init_resource::<controls::Controls>()
        .add_systems(
            PostUpdate,
            controls::measure
                .after(bevy::camera::visibility::VisibilitySystems::CheckVisibility)
                .after(bevy::transform::TransformSystems::Propagate)
                .run_if(crate::native_movie::fixed::gameplay_step)
                .run_if(resource_exists::<Expedition>),
        )
        .insert_resource(Observation {
            started: SystemTime::now(),
            first_frame_at: None,
            render_ready: false,
            timeout_probe: None,
            readiness: SceneReadinessTracker::default(),
            start_tick: None,
            arrival: None,
            pending_pose_shot: None,
            draining: None,
            route_profile: profile_route.then(RouteProfile::default),
        })
        .add_systems(Update, record.in_set(gameplay::ObserveWorld))
        .add_systems(
            Update,
            telemetry::sample_system
                .in_set(SimSet::Hud)
                .after(crate::hud::update_hud)
                .run_if(resource_exists::<Expedition>),
        );
    if !profile_route {
        app.add_systems(
            PostUpdate,
            patient_poses::record
                .after(assembly_view::inhabited::sync)
                .after(bevy::transform::TransformSystems::Propagate)
                .run_if(resource_exists::<Expedition>),
        );
    }
}

/// Housemates at home on the observer's floor. Derive the roster from
/// simulation state so a missing or culled mesh remains measurable.
fn housemates(w: &Sandbox) -> impl Iterator<Item = (sandbox_world::agents::AgentId, u64)> + '_ {
    let viewer = w.active_protagonist_id();
    w.household_of(viewer)
        .filter(|_| w.is_indoors() && w.resident_at_home(viewer, w.agent_position(viewer)))
        .into_iter()
        .flat_map(|h| &h.members)
        .filter_map(move |m| {
            let actor = m.agent;
            let actors = w.agent_store();
            if actor == viewer || !actors.is_alive(actor) {
                return None;
            }
            let at = w.agent_position(actor);
            if at.level != w.player_level() || !w.resident_at_home(actor, at) {
                return None;
            }
            Some((actor, actors.warm().get(actor.0 as usize)?.stable_id))
        })
}

fn household_sample(w: &Sandbox) -> Vec<Value> {
    housemates(w).map(|(id,sid)| {
        let at = w.agent_position(id);
        let task = w.agent_fixture_use(id).map(|u| json!({
            "at":u.at, "service":u.service, "activity":u.activity,
            "remaining":u.remaining_ticks, "duration":u.total_ticks
        }));
        json!({"resident":sid.to_string(), "at":at, "atomic":w.agent_store().current_atomic_of(id),
            "using":task})
    }).collect()
}

/// Only walk the tree on failure. A changed byte in the durable save
/// and an omitted transient query need different investigations.
fn discrepancy(before: &Value, after: &Value) -> String {
    match (before, after) {
        (Value::Array(a), Value::Array(b)) if a.len() != b.len() => {
            format!(" length {} -> {}", a.len(), b.len())
        }
        (Value::Array(a), Value::Array(b)) => {
            if let Some(i) = a.iter().zip(b).position(|(x, y)| x != y) {
                return format!("[{i}]{}", discrepancy(&a[i], &b[i]));
            }
            String::new()
        }
        (Value::Object(a), Value::Object(b)) => {
            for key in a.keys().chain(b.keys()) {
                if a.get(key) != b.get(key) {
                    return format!(".{key}{}", discrepancy(&before[key], &after[key]));
                }
            }
            String::new()
        }
        (Value::Number(a), Value::Number(b)) => format!(" {a} -> {b}"),
        _ => String::new(),
    }
}

fn checked_save(
    world: &Sandbox,
    observation: Option<(Option<StoreySceneKey>, &Value)>,
) -> Result<String, String> {
    let save = world.to_json().map_err(|e| e.to_string())?;
    let restored = world.restore_json(&save).map_err(|e| e.to_string())?;
    let round_trip = restored.to_json().map_err(|e| e.to_string())?;
    if save != round_trip {
        let offset = save
            .bytes()
            .zip(round_trip.bytes())
            .position(|(a, b)| a != b)
            .unwrap_or(save.len().min(round_trip.len()));
        let parse = |s: &str| serde_json::from_str::<Value>(s).map_err(|e| e.to_string());
        let field = discrepancy(&parse(&save)?, &parse(&round_trip)?);
        return Err(format!(
            "Save changed on reload at tick {}, byte {offset}, save{field}",
            world.inhabitant_tick()
        ));
    }
    if let Some((section, before)) = observation {
        let after = sample(&restored, section);
        if before != &after {
            let field = discrepancy(before, &after);
            return Err(format!(
                "Observation changed on reload at tick {}, sample{field}",
                world.inhabitant_tick()
            ));
        }
    }
    Ok(save)
}

fn sample(world: &Sandbox, storey: Option<StoreySceneKey>) -> Value {
    let bins:Vec<_> = world.active_stock().into_iter().map(|b| {
        json!({"position":b.at, "room":format!("{:?}",b.room), "fixture":format!("{:?}",b.role), "stacks":b.stacks})
    }).collect();
    let building = world.active_building_plan().map(|b| {
        let works = world.industrial_site_at(b.id).filter(|s| s.factory.is_some());
        json!({
            "id": b.id, "kind": format!("{:?}", b.kind),
            "design": assembly_view::design_school(world, b.id).label(),
            "sector": works.and_then(|s| s.factory).map(|s| s.slug()),
            "department": works.filter(|_| world.player_level() == 0).and_then(|s| s.department_at(world.player())).map(|d| format!("{d:?}")),
            "machinery": works.into_iter().flat_map(|s| s.machines()).map(|m| json!({"type":format!("{:?}",m.kind),"control":m.anchor,"operator":m.operator})).collect::<Vec<_>>(),
        })
    });
    let mut observation = json!({"player":world.player(), "floor":world.player_level(), "tick":world.inhabitant_tick(),
           "outdoors":if world.active_building_plan().is_none() {Some(surroundings(world))} else {None},
           "building":building, "exposed_fixtures":assembly_view::inhabited::exposed_fixtures(world,storey),
           "inventory":world.inventory(), "meals":world.meals_eaten(), "fixtures": bins, "people":world.inhabitants()});
    let home = household_sample(world);
    if !home.is_empty() {
        observation["housemates"] = json!(home);
    }
    if world.player_level() == 0
        && let sandbox_world::WorldSource::Region(region) = world.worldgen()
        && let Some(operation) = region.frontage_operation_at(world.player())
    {
        observation["frontage_operation"] = json!({
            "kind": format!("{:?}", operation.kind),
            "yard": operation.yard.entrance,
            "operator": operation.yard.operator,
            "fixture": operation.fixture,
            "approach": operation.approach,
            "facing": operation.facing,
            "auxiliary": operation.auxiliary,
            "apron": operation.apron,
        });
    }
    if let sandbox_world::WorldSource::Region(region) = world.worldgen()
        && region.version() >= worldgen::regional::DOMESTIC_ACCENT_REGION_GENERATOR_VERSION
        && let Some(plan) = world.active_building_plan()
        && let Some(floor) = world
            .active_interior()
            .and_then(|storeys| storeys.floor(world.player_level()))
    {
        let accents = worldgen::furnishing::domestic::bedroom_accents(region, plan, floor);
        if !accents.is_empty() {
            observation["bedroom_accents"] = json!(
                accents
                    .into_iter()
                    .map(|accent| json!({
                        "position": accent.point,
                        "facing": accent.facing,
                        "role": format!("{:?}", accent.role),
                        "use": format!("{:?}", accent.use_kind),
                        "school": accent.school.label(),
                        "form": accent.form,
                        "tone": accent.tone,
                        "contact": accent.contact,
                        "scene": accent.scene_index(),
                    }))
                    .collect::<Vec<_>>()
            );
        }
        if region.version() >= worldgen::regional::LIVING_COMPOSITION_REGION_GENERATOR_VERSION {
            let compositions = living_compositions(region, plan, floor);
            if !compositions.is_empty() {
                observation["living_compositions"] = json!(compositions);
            }
        }
    }
    if let Some(surface) = world.works_step_surface() {
        let carts: Vec<_>=world.works_freight_carts().into_iter().filter(|c| {
            (c.position[0]-world.player().x as f32).abs()+(c.position[1]-world.player().y as f32).abs()<32.
        }).map(|c| json!({"origin":c.origin,"destination":c.receiver,"porter":c.porter_name,"porter_id":c.porter_id,"position":c.position,"quantity":c.quantity,"walking":c.walking})).collect();
        observation["works"] =
            json!({"surface":surface,"inside":world.works_inside_fraction(),"carts":carts});
    }
    if let Some(site) = world.active_mill_gallery_site() {
        let racks: Vec<_> = world
            .stock_on_floor(0)
            .into_iter()
            .filter(|b| b.role == worldgen::PropRole::Shelf)
            .map(|b| json!({"position":b.at, "stacks":b.stacks}))
            .collect();
        observation["mill_floor"] = json!({"personnel_entry": site.id, "loading_door": site.loading_door,
            "workers":world.mill_floor_workers(), "racks":racks, "production":world.production_totals(),
            "harvest_received":world.produce_received(), "freight":world.freight_in_transit(), "delivered":world.freight_delivered(),
            "surface":world.mill_step_surface(), "inside_fraction":world.mill_inside_fraction()});
    }
    observation
}

fn living_compositions(
    region: &worldgen::regional::RegionalWorld,
    plan: &worldgen::BuildingPlan,
    floor: &worldgen::storeys::FloorPlan,
) -> Vec<Value> {
    use worldgen::furnishing::living::{LivingDecorKind, LivingDecorMount};

    region
        .domestic_living(plan, floor)
        .into_iter()
        .flat_map(|room| {
            room.decorations.into_iter().filter_map(move |decor| {
                let LivingDecorKind::Composition(composition) = decor.kind else {
                    return None;
                };
                let LivingDecorMount::Surface { support, offset_mm } = decor.mount else {
                    return None;
                };
                let contact = room.contacts.iter().find(|c| c.fixture == support)?;
                Some(json!({
                    "room": room.anchor,
                    "layout": format!("{:?}", room.layout),
                    "tier": format!("{:?}", room.tier),
                    "position": support.point,
                    "facing": support.facing,
                    "contact": contact.stand,
                    "offset_mm": offset_mm,
                    "kind": format!("{:?}", composition.kind),
                    "school": composition.school.label(),
                    "tone": composition.tone,
                    "scene": composition.scene_index(),
                }))
            })
        })
        .collect()
}

fn surroundings(world: &Sandbox) -> Value {
    let p = world.player();
    let min = Point::new(p.x - 12, p.y - 12).chunk();
    let max = Point::new(p.x + 12, p.y + 12).chunk();
    let nearby = |q: Point| q.x.abs_diff(p.x).max(q.y.abs_diff(p.y)) <= 12;
    let mut cover = BTreeMap::new();
    let fitted =
        world.generation_version() >= worldgen::regional::HABITAT_COVER_REGION_GENERATOR_VERSION;
    let mut lower = BTreeMap::new();
    let mut animals = Vec::new();
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            let coord = ChunkCoord::new(x, y);
            let chunk = world.ecology_chunk(coord);
            for plant in chunk.vegetation.iter().filter(|v| nearby(v.at)) {
                *cover.entry(format!("{:?}", plant.kind)).or_insert(0u32) += 1;
            }
            if fitted {
                for patch in world
                    .habitat_cover_in_chunk(coord)
                    .patches
                    .into_iter()
                    .filter(|p| nearby(p.at))
                {
                    *lower.entry(format!("{:?}", patch.kind)).or_insert(0u32) += 1;
                }
            }
            for pose in chunk
                .animals(world.inhabitant_tick())
                .filter(|v| nearby(v.at))
            {
                animals.push(json!({"id":pose.id,"species":format!("{:?}",pose.species),"at":pose.at,"next":pose.next,"facing":pose.facing,"phase":pose.phase}));
            }
        }
    }
    let park=match world.worldgen(){
        sandbox_world::WorldSource::Region(region)=>region.neighborhood_park_at(p).map(|park|json!({"kind":format!("{:?}",park.kind),"center":park.center,"entrances":park.entrances,"frontages":park.frontages})),
        _=>None,
    };
    let fields: Vec<_> = world
        .nearby_plots(p, 12)
        .into_iter()
        .map(|plot| json!({"plot":plot,"remaining":world.plot_remaining(plot)}))
        .collect();
    let (weather, snow) = assembly_view::non_grid::surface_weather(world);
    let mut result = json!({
        "radius_tiles":12, "plant_patches":cover, "animals":animals, "park":park,
        "productive_plots":fields, "weather":weather,
        "settled_snow_m":snow.ground_snow_depth_m,
    });
    if fitted {
        result["low_cover_patches"] = json!(lower);
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn record(
    mut obs: ResMut<Observation>,
    exp: Res<Expedition>,
    dx12_compat: Option<Res<crate::assembly_view::quality::Dx12ForwardCompat>>,
    loading: Option<Res<crate::loading::LoadingState>>,
    pipeline_status: Option<Res<ObservationPipelineStatus>>,
    walk: Option<Res<walk::Walk>>,
    itinerary: Option<Res<route::Itinerary>>,
    routine: Option<Res<daily_showcase::RoutineShowcase>>,
    lifetime: Option<Res<lifetime_track::LifetimeTrackDriver>>,
    telemetry: Option<Res<telemetry::ShowcaseTelemetry>>,
    view: ObservationView,
    controls: Res<controls::Controls>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    if !obs.render_ready {
        // This is a failure deadline only. CPU time spent loading is never
        // counted as successfully rendered frames.
        let first_frame_elapsed = obs
            .first_frame_at
            .get_or_insert_with(Instant::now)
            .elapsed();
        let dx12 = dx12_compat.as_deref().is_some_and(|c| c.0);
        let stall_budget = if dx12 {
            Duration::from_secs(180)
        } else {
            Duration::from_secs(90)
        };
        let snapshot = pipeline_status
            .as_deref()
            .map(ObservationPipelineStatus::snapshot);
        let snap = snapshot.unwrap_or_default();
        let ready_timeout = if obs.route_profile.is_some() {
            stall_budget
        } else {
            obs.readiness.failure_deadline(
                first_frame_elapsed,
                stall_budget,
                exp.views.len(),
                snap.ready_pipelines,
            )
        };
        if first_frame_elapsed > ready_timeout {
            eprintln!(
                "Timed out waiting for a rendered scene before starting the observation. Loaded {}/{} chunks. Unresolved explorer rigs {}. Pipeline {snapshot:?}. Probes {:?}",
                exp.views.len(),
                exp.world.resident().len(),
                view.players.iter().filter(|p| !p.sockets_ready()).count(),
                obs.readiness,
            );
            if let Some((metrics, probe)) = obs.timeout_probe.take() {
                let path = exp.capture_dir.join("readiness-rejected.png");
                eprintln!("Rejected frame {metrics:?} at {}", path.display());
                if let Ok(img) = probe.try_into_dynamic()
                    && let Err(error) = img.into_rgb8().save(&path)
                {
                    eprintln!("Failed to save rejected probe {error}");
                }
            }
            exit.write(AppExit::error());
            return;
        }
        if let Some(profile) = &mut obs.route_profile {
            obs.render_ready = profile.warmup_ready(&exp, view.wall_time.elapsed());
            return;
        }
        // The player renderer keeps a temporary stand-in visible until
        // its skinned rig has resolved. Start the material warmup after
        // the swap. Clients using the rigid model have no such component.
        let player_ready = view.players.iter().all(|player| player.sockets_ready());
        let chunks_ready = player_ready
            && loading.as_deref().is_none_or(|l| l.ready)
            && (exp.proc_interior.is_some() || crate::streaming::initial_chunk_ring_settled(&exp));
        if !obs.readiness.update_pipeline_gate(snap, chunks_ready) {
            return;
        }
        // Re-check the live gate after async readback before unlocking playback.
        if obs.readiness.converged() {
            obs.render_ready = true;
            obs.timeout_probe = None;
            return;
        }
        if let Some(probe) = obs.readiness.request_probe() {
            let target = exp
                .capture_image
                .as_ref()
                .map_or_else(Screenshot::primary_window, |image| {
                    Screenshot::image(image.clone())
                });
            commands.spawn(target).observe(
                move |shot: On<bevy::render::view::screenshot::ScreenshotCaptured>,
                      mut observer: ResMut<Observation>| {
                    if !observer.readiness.receive_probe(probe) {
                        return;
                    }
                    let bgra = matches!(
                        shot.image.texture_descriptor.format,
                        TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb
                    );
                    let metrics = shot.image.data.as_deref().and_then(|bytes| {
                        evaluate_scene_center_frame(
                            shot.image.width(),
                            shot.image.height(),
                            bytes,
                            bgra,
                        )
                    });
                    let converged = observer.readiness.observe_probe_metrics(metrics);
                    // Keep at most one late probe to diagnose a rejected view.
                    if !converged
                        && observer.timeout_probe.is_none()
                        && first_frame_elapsed + Duration::from_secs(10) >= ready_timeout
                    {
                        observer.timeout_probe = Some((metrics, shot.image.clone()));
                    }
                },
            );
        }
        return;
    }
    if let Some(profile) = &mut obs.route_profile {
        if let Some(stages) = view.stages.as_deref() {
            profile.record_update(
                stages,
                StoreyPosition {
                    point: exp.world.player(),
                    level: exp.world.player_level(),
                },
                view.windows.single().is_ok_and(|window| window.focused),
                view.vegetation.terrain_pending(),
                view.wall_time.delta(),
            );
        }
        // Only one driver is installed. Leave all screenshot and video work
        // out of the measured path, including an ordinary timed walkthrough.
        let report = itinerary
            .as_deref()
            .filter(|i| i.finished())
            .map(|i| i.write_report(&exp.capture_dir))
            .or_else(|| {
                walk.as_deref()
                    .filter(|w| w.finished())
                    .map(|w| w.write_report(&exp.capture_dir))
            });
        if let Some(report) = report {
            match report.and_then(|()| profile.finish(&exp, &view)) {
                Ok(()) => exit.write(AppExit::Success),
                Err(err) => {
                    eprintln!("Route profile failed: {err}");
                    exit.write(AppExit::error())
                }
            };
        } else if let Some(store) = view.diagnostics.as_deref() {
            profile.sample_gpu_diagnostics(store);
        }
        return;
    }
    if let Some(started) = obs.draining {
        if itinerary
            .as_ref()
            .is_none_or(|i| i.shots_ready(&exp.capture_dir, obs.started))
            && lifetime
                .as_ref()
                .is_none_or(|lt| lt.shots_ready(&exp.capture_dir, obs.started))
            && [ARRIVAL, LATER]
                .iter()
                .all(|s| finished_demo_capture(&exp.capture_dir.join(s), obs.started))
        {
            exit.write(AppExit::Success);
        } else if started.elapsed() > Duration::from_secs(45) {
            eprintln!("Timed out reading back site observation images");
            exit.write(AppExit::error());
        }
        return;
    }
    let world = &exp.world;
    let section = view.storeys.scene.map(|(key, _)| key);
    let tick = world.inhabitant_tick();
    let first = *obs.start_tick.get_or_insert(tick);
    let elapsed = tick.saturating_sub(first);
    // One readback per render target per update. The stop may need the exact
    // custody tick; the two overview photographs can wait one update.
    if itinerary
        .as_ref()
        .is_some_and(|route| route.shot_this_update)
    {
        return;
    }
    if elapsed >= 2 && obs.arrival.is_none() {
        capture_frame(&mut commands, &exp, ARRIVAL);
        obs.pending_pose_shot = Some(ARRIVAL);
        let mut arrival = sample(world, section);
        view.record_fittings(&mut arrival);
        obs.arrival = Some(arrival);
    } else if obs.arrival.is_some()
        && itinerary.as_ref().map_or_else(
            || {
                lifetime.as_ref().map_or_else(
                    || {
                        routine.as_ref().map_or_else(
                            || walk.as_ref().map_or(elapsed >= 14, |w| w.finished()),
                            |r| r.finished() || walk.as_ref().is_some_and(|w| w.finished()),
                        )
                    },
                    |lt| lt.finished(),
                )
            },
            |i| i.finished(),
        )
    {
        let mut after = sample(world, section);
        let result = (|| -> Result<(), String> {
            let saved = checked_save(world, Some((section, &after)))?;
            view.record_fittings(&mut after);
            let mut report = json!({"seed":world.seed(),"generator":world.generation_version(),"arrival":obs.arrival,"later":after,"save_round_trip":true,"shots":[ARRIVAL,LATER]});
            controls.report(&mut report);
            if let Some(walk) = &walk {
                walk.write_report(&exp.capture_dir)?;
            }
            if let Some(lt) = &lifetime {
                lt.write_report(&exp.capture_dir)?;
            }
            if let Some(telemetry) = &telemetry
                && !telemetry.samples.is_empty()
            {
                telemetry.write_report(&exp.capture_dir)?;
            }
            if let Some(itinerary) = &itinerary {
                itinerary.write_report(&exp.capture_dir)?;
                fs::write(exp.capture_dir.join("route-save.json"), &saved)
                    .map_err(|e| e.to_string())?;
            }
            let report = serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?;
            fs::write(exp.capture_dir.join("world-observation.json"), report)
                .map_err(|e| e.to_string())
        })();
        if let Err(err) = result {
            eprintln!("Site observation failed: {err}");
            exit.write(AppExit::error());
            return;
        }
        capture_frame(&mut commands, &exp, LATER);
        obs.pending_pose_shot = Some(LATER);
        obs.draining = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn household_roster_follows_the_player_and_the_lease() {
        for (seed, visit) in [
            (42, "grid-household"),
            (573114, "town-household"),
            (99173, "grid-household --classic-atlas"),
        ] {
            let args = format!("--region --visit {visit} --seed {seed} --hour 7 --weather clear");
            let options = Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
            let mut exp = crate::build_ordinary_expedition(&options).expect("occupied home");
            let w = &mut exp.world;
            let observer = w.active_protagonist_id();
            let here = w.household_of(observer).unwrap();
            assert!(here.size() >= 2);
            assert_eq!(
                w.active_non_grid_building().is_some(),
                visit.starts_with("town-")
            );
            let roster = housemates(w).collect::<Vec<_>>();
            assert!(!roster.is_empty());
            for &(member, id) in &roster {
                assert_ne!(observer, member);
                assert_eq!(w.household_of(member).unwrap().id, here.id);
                assert_eq!(w.agent_position(member).level, w.player_level());
                assert_eq!(w.agent_store().slot_for_stable_id(id), Some(member));
            }
            assert_eq!(household_sample(w).len(), roster.len());
            let switch = roster[0].0;
            w.set_active_protagonist(switch).unwrap();
            assert!(housemates(w).any(|(id, _)| id == observer));
            assert!(!housemates(w).any(|(id, _)| id == switch));
        }
    }

    #[test]
    fn route_profile_uses_nearest_rank_wall_intervals() {
        let mut frames: Vec<_> = (1..=100).rev().collect();
        let report = interval_percentiles(&mut frames);
        assert_eq!(report, json!({"samples":100,"p50":50,"p95":95,"p99":99}));
        assert_eq!(
            interval_percentiles(&mut []),
            json!({"samples":0,"p50":null,"p95":null,"p99":null})
        );
    }

    #[test]
    fn route_profile_keeps_gaps_with_completed_work_and_preserves_capture_order() {
        let mut stages = RouteStages::default();
        let start = Instant::now();
        let mark = |stages: &mut RouteStages, label, us| {
            stages.mark(label, start + Duration::from_micros(us))
        };
        mark(&mut stages, "post_update", 0); // Partial warmup update.
        mark(&mut stages, BETWEEN_UPDATES, 1);
        let mut profile = RouteProfile::default();
        let at = |level| StoreyPosition {
            point: Point::new(0, 0),
            level,
        };
        let render_delta = Duration::from_micros(22);
        profile.record_update(&stages, at(0), true, None, render_delta);
        assert!(profile.frames.is_empty());
        mark(&mut stages, "post_update", 5);
        mark(&mut stages, BETWEEN_UPDATES, 10);
        profile.record_update(&stages, at(1), true, Some(0), render_delta);
        mark(&mut stages, "view_and_hud", 13);
        mark(&mut stages, "post_update", 15);
        mark(&mut stages, BETWEEN_UPDATES, 27);
        profile.record_update(&stages, at(2), false, Some(4), render_delta);
        mark(&mut stages, "view_and_hud", 100);
        let ranked = profile.slowest(Some(&stages));
        assert_eq!(ranked[0]["interval_index"], 1);
        assert_eq!(ranked[0]["terrain_pending"], 4);
        assert_eq!(
            ranked[0]["stage_us"],
            json!({"post_update":2, "view_and_hud":3, "between_updates":12})
        );
        assert_eq!(
            ranked[1]["stage_us"],
            json!({"post_update":4, "between_updates":5})
        );
        assert_eq!(profile.real_delta_us, [22, 22]);
        assert_eq!(profile.frames[0].interval_us, 9);
        assert_eq!(profile.frames[1].interval_us, 17);
        assert!(profile.frames[0].focused);
        assert!(!profile.frames[1].focused);
        assert_eq!(profile.frames[1].at, at(1));
        assert_eq!(
            stages.report(&stages.intervals)["view_and_hud"]["samples"],
            1
        );
    }

    #[test]
    fn route_profile_collects_gpu_pass_timings_from_diagnostics_store() {
        use bevy::diagnostic::{Diagnostic, DiagnosticPath};

        let mut store = DiagnosticsStore::default();
        let path = DiagnosticPath::const_new("render/main_opaque_pass_3d/elapsed_gpu");
        let mut diag = Diagnostic::new(path.clone());
        diag.add_measurement(bevy::diagnostic::DiagnosticMeasurement {
            time: Instant::now(),
            value: 2.5,
        });
        store.add(diag);

        let mut profile = RouteProfile::default();
        profile.sample_gpu_diagnostics(&store);
        let samples = profile.gpu_passes_us.get(path.as_str()).unwrap();
        assert_eq!(samples.as_slice(), &[2500]);
    }

    #[test]
    fn observation_chunk_settle_timer_starts_on_first_frame_not_install() {
        let mut app = App::new();
        install(&mut app, None, false, None, None);
        let obs = app.world().resource::<Observation>();
        assert!(
            obs.first_frame_at.is_none(),
            "chunk-settle clock must stay unstarted during pre-window setup"
        );
    }

    #[test]
    fn interest_field_frustum_scorer_uses_4m_cells_20x11_rays_and_150m_nocturnal_luminaire_gate() {
        let mut scorer = InterestFieldFrustumScorer::new();
        assert!((scorer.cell_pitch_m() - 4.0).abs() < 1e-6);
        assert_eq!(scorer.ray_grid_dims(), (20, 11));
        assert_eq!(scorer.world_to_cell(Vec2::new(7.9, -0.1)), [1, -1]);

        // Place rich architecture + waterfront landmark directly north (-Z) of the observer.
        for x in [-8.0_f32, -4.0, 0.0, 4.0, 8.0] {
            scorer.add_observation(
                Vec3::new(x, 3.0, -28.0),
                InterestFeatureKind::ArchitectureFacade,
                2.0,
            );
        }
        scorer.add_observation(
            Vec3::new(0.0, 2.0, -20.0),
            InterestFeatureKind::WaterfrontShore,
            1.8,
        );

        // Place 3 luminaires inside 150 m and 1 outside 150 m (168 m) -> nocturnal gate MUST fail (< 4).
        for &(lx, lz) in &[
            (6.0_f32, -24.0_f32),
            (-6.0, -24.0),
            (14.0, -40.0),
            (0.0, -168.0),
        ] {
            scorer.add_observation(
                Vec3::new(lx, 3.3, lz),
                InterestFeatureKind::StreetLuminaire,
                1.5,
            );
        }

        let north_night = ObserverFrustumSpec {
            eye_pos: Vec3::new(0.0, 2.2, 0.0),
            forward: Vec3::NEG_Z,
            is_nocturnal: true,
            ..Default::default()
        };
        let fail_report = scorer.score_frustum(&north_night);
        assert_eq!(fail_report.rays_cast, 220);
        assert!(fail_report.rays_hit_interest > 10);
        assert!(fail_report.weighted_interest_score > 0.0);
        assert_eq!(fail_report.nocturnal_luminaires_within_150m, 3);
        assert!(!fail_report.meets_nocturnal_luminaire_threshold);

        // Add a 4th luminaire within 150 m -> nocturnal threshold (`>= 4`) now passes!
        scorer.add_observation(
            Vec3::new(-18.0, 3.3, -44.0),
            InterestFeatureKind::StreetLuminaire,
            1.5,
        );
        let pass_report = scorer.score_frustum(&north_night);
        assert_eq!(pass_report.nocturnal_luminaires_within_150m, 4);
        assert!(pass_report.meets_nocturnal_luminaire_threshold);
        assert!(pass_report.nocturnal_luminaires_in_frustum >= 3);

        // Observer yaw selector picks north (0 deg) over empty south (180 deg) / east (90 deg).
        let (best_yaw, best_rep) = scorer
            .select_best_yaw_deg(&north_night, &[90.0, 180.0, 0.0, 270.0])
            .expect("best yaw");
        assert!((best_yaw - 0.0).abs() < 1e-4);
        assert!(best_rep.weighted_interest_score >= pass_report.weighted_interest_score - 1e-4);
    }

    #[test]
    fn interest_field_frustum_scorer_is_strictly_observer_only_with_zero_worldgen_mutation() {
        let world = Sandbox::new(42);
        let before_json = world.to_json().expect("serialize world before scoring");
        let player = world.player();

        let scorer = InterestFieldFrustumScorer::from_sandbox_read_only(&world, player, 48.0);
        let frustum = ObserverFrustumSpec {
            eye_pos: Vec3::new(player.x as f32, 2.5, player.y as f32),
            forward: Vec3::NEG_Z,
            far_m: 48.0,
            is_nocturnal: false,
            ..Default::default()
        };
        let report = scorer.score_frustum(&frustum);
        assert_eq!(report.rays_cast, INTEREST_FRUSTUM_TOTAL_RAYS);
        assert!((report.cell_pitch_m - 4.0).abs() < 1e-6);
        assert!(report.meets_nocturnal_luminaire_threshold);

        let after_json = world.to_json().expect("serialize world after scoring");
        assert_eq!(
            before_json, after_json,
            "observer-only InterestFieldFrustumScorer must never mutate worldgen or sandbox state"
        );
    }

    #[test]
    fn abandoned_and_late_readbacks_cannot_block_or_satisfy_a_new_view() {
        let mut t = SceneReadinessTracker {
            pipelines_settled: true,
            last_render_frame: Some(40),
            ..default()
        };
        let first = t.request_probe().expect("settled");
        for _ in 0..100 {
            assert_eq!(t.request_probe(), None);
        }
        t.last_render_frame = Some(40 + PROBE_LEASE_FRAMES);
        let retry = t.request_probe().expect("lost readback retried");
        assert_eq!(t.retries, 1);
        assert!(!t.receive_probe(first));
        assert_eq!(t.request_probe(), None);
        t.invalidate_probes();
        assert_eq!(t.request_probe(), None);
        t.pipelines_settled = true;
        let fresh = t.request_probe().expect("new pipeline generation");
        assert!(!t.receive_probe(retry));
        assert!(t.receive_probe(fresh));
        assert!(!t.receive_probe(fresh));
        assert!(!t.converged());
    }

    #[test]
    fn slow_chunk_arrival_earns_time_but_never_a_valid_frame() {
        let mut t = SceneReadinessTracker::default();
        let seconds = Duration::from_secs;
        let budget = seconds(90);
        assert_eq!(t.failure_deadline(seconds(0), budget, 0, 0), seconds(90));
        assert_eq!(
            t.failure_deadline(seconds(77), budget, 5, 140),
            seconds(167)
        );
        assert_eq!(
            t.failure_deadline(seconds(90), budget, 25, 140),
            seconds(180)
        );
        // Re-loading previously seen chunks or pipelines cannot postpone a stall.
        assert_eq!(
            t.failure_deadline(seconds(145), budget, 4, 116),
            seconds(180)
        );
        assert_eq!(
            t.failure_deadline(seconds(178), budget, 25, 140),
            seconds(180)
        );
        assert!(!t.converged());
        t.post_chunk_frames = POST_CHUNK_WARMUP_FRAMES;
        assert_eq!(
            t.failure_deadline(seconds(179), budget, 25, 140),
            seconds(269)
        );
        t.post_chunk_frames += 1;
        assert_eq!(
            t.failure_deadline(seconds(220), budget, 25, 140),
            seconds(269)
        );
        // A scene with continuously changing materials still has an absolute deadline.
        assert_eq!(
            t.failure_deadline(seconds(261), budget, 25, 150),
            seconds(270)
        );
        assert!(!t.converged());
        assert!(t.request_probe().is_none());
    }

    #[test]
    fn stalled_loading_and_stale_probes_never_satisfy_the_capture_gate() {
        let mut t = SceneReadinessTracker::default();
        let mut s = PipelineReadinessSnapshot {
            render_app_installed: true,
            total_pipelines: 15,
            ready_pipelines: 15,
            ..default()
        };
        for frame in 1..=120 {
            s.render_frames = frame;
            assert!(!t.update_pipeline_gate(s, false));
        }
        // Main-world updates are not render frames.
        for _ in 0..100 {
            assert!(!t.update_pipeline_gate(s, true));
        }
        for _ in 0..POST_CHUNK_WARMUP_FRAMES + PIPELINE_SETTLE_STREAK_FRAMES {
            s.render_frames += 1;
            t.update_pipeline_gate(s, true);
        }
        assert!(t.pipelines_settled);
        let sent = t.probe_generation;
        t.converged_probe_streak = REQUIRED_CONVERGED_PROBES;
        assert!(t.converged());
        s.pending_pipelines = 1;
        for _ in 0..150 {
            s.render_frames += 1;
            assert!(!t.update_pipeline_gate(s, true));
        }
        assert!(!t.converged());
        assert_ne!(sent, t.probe_generation);
        s.pending_pipelines = 0;
        for _ in 0..PIPELINE_SETTLE_STREAK_FRAMES {
            s.render_frames += 1;
            t.update_pipeline_gate(s, true);
        }
        assert!(t.pipelines_settled && !t.converged());
        let fresh = t.probe_generation;
        assert!(!t.update_pipeline_gate(s, false));
        assert_ne!(fresh, t.probe_generation);
        assert_eq!(t.post_chunk_frames, 0);
    }

    #[test]
    fn scene_readiness_rejects_blank_skybox_hud_and_pending_pipelines_until_converged() {
        let w = 160u32;
        let h = 100u32;

        // 1. Blank gray skybox with high-contrast top/bottom HUD bars MUST be rejected.
        let mut sky_plus_hud = vec![145u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let off = ((y * w + x) * 4) as usize;
                sky_plus_hud[off + 3] = 255;
                if !(14..=86).contains(&y) {
                    // Bright HUD text/cards on top and bottom bars only.
                    let v = if (x / 4) % 2 == 0 { 240 } else { 20 };
                    sky_plus_hud[off] = v;
                    sky_plus_hud[off + 1] = v;
                    sky_plus_hud[off + 2] = v;
                }
            }
        }
        let sky_hud_metrics = evaluate_scene_center_frame(w, h, &sky_plus_hud, false).unwrap();
        assert!(
            !sky_hud_metrics.has_rendered_3d_scene(),
            "HUD-only pixels over blank skybox must not satisfy 3D scene readiness: {sky_hud_metrics:?}"
        );

        // 2. Smooth vertical skybox gradient (high vertical variance, zero horizontal contrast) MUST be rejected.
        let mut sky_grad = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            let l = (80 + (y * 120) / h) as u8;
            for x in 0..w {
                let off = ((y * w + x) * 4) as usize;
                sky_grad[off] = l;
                sky_grad[off + 1] = l.saturating_add(6);
                sky_grad[off + 2] = l.saturating_add(14);
                sky_grad[off + 3] = 255;
            }
        }
        let grad_metrics = evaluate_scene_center_frame(w, h, &sky_grad, false).unwrap();
        assert!(
            !grad_metrics.has_rendered_3d_scene(),
            "smooth vertical skybox gradient must be rejected: {grad_metrics:?}"
        );

        // 3. PipelineCache gate MUST block while any pipelines are Queued/Creating, then pass
        //    once zero pending pipelines stabilize across consecutive render frames.
        let mut tracker = SceneReadinessTracker::default();
        for f in 1..=8u64 {
            assert!(!tracker.update_pipeline_gate(
                PipelineReadinessSnapshot {
                    render_app_installed: true,
                    total_pipelines: 42,
                    pending_pipelines: 3,
                    ready_pipelines: 39,
                    render_frames: f,
                },
                true,
            ));
        }
        let mut settled = false;
        for f in 9..=13u64 {
            settled = tracker.update_pipeline_gate(
                PipelineReadinessSnapshot {
                    render_app_installed: true,
                    total_pipelines: 42,
                    pending_pipelines: 0,
                    ready_pipelines: 42,
                    render_frames: f,
                },
                true,
            );
        }
        assert!(
            settled,
            "pipeline gate must settle once pending==0 is stable across consecutive frames"
        );

        // 4. Mid-compile jump (ghost half-rendered scene -> full 3D scene -> converged 3D scene)
        //    must wait until two consecutive full 3D probes converge.
        let make_scene = |dark_bias: u8, stripe_amp: u8| {
            let mut buf = vec![0u8; (w * h * 4) as usize];
            for y in 0..h {
                for x in 0..w {
                    let off = ((y * w + x) * 4) as usize;
                    let block = (((x / 5) ^ (y / 4)) % 7) as u8;
                    buf[off] = dark_bias.saturating_add(block.saturating_mul(stripe_amp));
                    buf[off + 1] = dark_bias.saturating_add(block.saturating_mul(stripe_amp - 2));
                    buf[off + 2] = dark_bias
                        .saturating_add(((x * 3 + y * 5) % 9) as u8 * (stripe_amp / 2).max(1));
                    buf[off + 3] = 255;
                }
            }
            buf
        };
        let ghost_scene = evaluate_scene_center_frame(w, h, &make_scene(150, 8), false);
        let full_scene_a = evaluate_scene_center_frame(w, h, &make_scene(40, 26), false);
        let full_scene_b = evaluate_scene_center_frame(w, h, &make_scene(42, 26), false);
        assert!(!tracker.observe_probe_metrics(Some(sky_hud_metrics)));
        assert!(
            !tracker.observe_probe_metrics(ghost_scene),
            "first non-empty probe must wait for confirmation"
        );
        assert!(
            !tracker.observe_probe_metrics(full_scene_a),
            "large luma/contrast jump when shaders pop in must reset convergence baseline"
        );
        assert!(
            tracker.observe_probe_metrics(full_scene_b),
            "two consecutive converged 3D scene probes must declare render_ready"
        );

        // 5. Headless mode (no RenderApp) never stalls on PipelineCache.
        let mut headless = SceneReadinessTracker::default();
        assert!(headless.update_pipeline_gate(
            PipelineReadinessSnapshot {
                render_app_installed: false,
                ..Default::default()
            },
            true,
        ));
    }
}
