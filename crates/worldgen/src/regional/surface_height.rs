//! Continuous ground for natural relief and P3.2 DEM/parcel/road grading primitives.
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use rustc_hash::FxHashMap;

use crate::{
    CHUNK_SIZE, ChunkCoord, Point, Terrain,
    geom::{bounds, distance_squared, in_corridor},
};

use super::{
    COASTAL_HEIGHT_REGION_GENERATOR_VERSION, COUNTY_ROAD_GRADE_REGION_GENERATOR_VERSION,
    INLAND_RELIEF_REGION_GENERATOR_VERSION, RegionalWorld, block_cache::LruCache,
};

#[path = "surface_height/county.rs"]
mod county;
#[path = "surface_height/formation.rs"]
mod formation;
#[path = "surface_height/inland.rs"]
mod inland;

const MAX_METRES: f32 = 6.0;
const GRADE_CM_PER_METRE: u16 = 30;
const STRUCTURE_MARGIN: usize = 3;
const TILE_SIDE: usize = CHUNK_SIZE as usize;
const HALO: usize = TILE_SIDE;
const SIDE: usize = TILE_SIDE + 2 * HALO;
const NODES: usize = TILE_SIDE * 2 + 3;
const RETAIN_CHUNKS: usize = 324;
const RETAIN_INPUTS: usize = 648;
const RETAIN_GRADE_CACHE: usize = 2048;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FoundationKind {
    Slab,
    SteppedSkirt,
    RetainingWall,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExteriorAccessKind {
    Stair,
    Ramp,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExteriorAccess {
    pub kind: ExteriorAccessKind,
    pub base: Point,
    pub top: Point,
    pub steps: u8,
}

impl ExteriorAccess {
    /// True if stepping between adjacent tiles `from` and `to` traverses this stair/ramp run.
    pub fn covers_step(&self, from: Point, to: Point) -> bool {
        let on_run = |p: Point| in_corridor(p, self.base, self.top, 1);
        on_run(from) && on_run(to)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParcelPad {
    pub building_id: Point,
    pub polygon: Vec<Point>,
    pub pad_cm: i32,
    pub transition_m: u8,
    pub foundation_kind: FoundationKind,
    pub access: Option<ExteriorAccess>,
}

impl ParcelPad {
    pub fn contains_pad(&self, point: Point) -> bool {
        let Some((min, max)) = bounds(self.polygon.iter().copied()) else {
            return false;
        };
        point.x >= min.x && point.x <= max.x && point.y >= min.y && point.y <= max.y
    }

    pub fn covers_step(&self, from: Point, to: Point) -> bool {
        if self
            .access
            .as_ref()
            .is_some_and(|a| a.covers_step(from, to))
        {
            return true;
        }
        if self.contains_pad(from) && self.contains_pad(to) {
            return true;
        }
        if self.foundation_kind == FoundationKind::SteppedSkirt {
            let (Some((min, max)), margin) = (
                bounds(self.polygon.iter().copied()),
                i32::from(self.transition_m),
            ) else {
                return false;
            };
            let near = |p: Point| {
                p.x >= min.x - margin
                    && p.x <= max.x + margin
                    && p.y >= min.y - margin
                    && p.y <= max.y + margin
            };
            return near(from) && near(to);
        }
        false
    }

    pub(crate) fn grade_height_cm(&self, point: Point, natural_cm: i32) -> Option<i32> {
        let (min, max) = bounds(self.polygon.iter().copied())?;
        if point.x >= min.x && point.x <= max.x && point.y >= min.y && point.y <= max.y {
            return Some(self.pad_cm);
        }
        let dx = if point.x < min.x {
            min.x - point.x
        } else if point.x > max.x {
            point.x - max.x
        } else {
            0
        };
        let dy = if point.y < min.y {
            min.y - point.y
        } else if point.y > max.y {
            point.y - max.y
        } else {
            0
        };
        let dist = dx.max(dy);
        let trans = i32::from(self.transition_m).max(1);
        if dist > trans {
            return None;
        }
        match self.foundation_kind {
            FoundationKind::RetainingWall => {
                // Clamp the 1m uphill collar so retaining-wall slopes never lift building boundary
                // vertices above `pad_cm` during 4-cell node averaging (`#597` D1.3).
                if dist <= 1 && natural_cm > self.pad_cm {
                    Some(self.pad_cm)
                } else {
                    None
                }
            }
            FoundationKind::Slab | FoundationKind::SteppedSkirt => {
                let t = f64::from(dist) / f64::from(trans);
                let smooth = t * t * (3.0 - 2.0 * t);
                let graded = (f64::from(self.pad_cm) + f64::from(natural_cm - self.pad_cm) * smooth)
                    .round() as i32;
                // Prevent steep uphill 1m borders from pulling floor perimeter nodes upward.
                if dist <= 1 && graded > self.pad_cm {
                    Some(self.pad_cm)
                } else {
                    Some(graded)
                }
            }
        }
    }
}

/// Internal oriented parcel pad for `NonGridBuilding` footprints in `v400` (`features.non_grid_towns`).
#[derive(Clone, Copy, Debug)]
struct OrientedParcelPad {
    obb: super::OrientedBox,
    pad_cm: i32,
    transition_m: f64,
}

impl OrientedParcelPad {
    #[inline]
    fn local_dist(self, point: Point) -> f64 {
        // Road contacts, fitted furniture and walking use integer centres.
        let wx = f64::from(point.x);
        let wz = f64::from(point.y);
        let dx = wx - self.obb.center[0];
        let dz = wz - self.obb.center[1];
        let (s, c) = self.obb.angle_rad.sin_cos();
        let lx = dx * c + dz * s;
        let lz = -dx * s + dz * c;
        let qx = (lx.abs() - (self.obb.half_extents[0] + 0.65)).max(0.0);
        let qz = (lz.abs() - (self.obb.half_extents[1] + 0.65)).max(0.0);
        qx.hypot(qz)
    }

    fn grade_height_cm(self, point: Point, natural_cm: i32) -> Option<(i32, bool)> {
        let dist = self.local_dist(point);
        if dist <= 1e-6 {
            return Some((self.pad_cm, true));
        }
        if dist > self.transition_m {
            return None;
        }
        let u = (dist / self.transition_m).clamp(0.0, 1.0);
        let smooth = u * u * u * (u * (u * 6.0 - 15.0) + 10.0);
        let graded =
            (f64::from(self.pad_cm) + f64::from(natural_cm - self.pad_cm) * smooth).round() as i32;
        if dist <= 1.0 && graded > self.pad_cm {
            Some((self.pad_cm, false))
        } else {
            Some((graded, false))
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoadCorridorGrade {
    pub from: Point,
    pub to: Point,
    pub half_width_m: u8,
    pub start_cm: i32,
    pub end_cm: i32,
    pub max_grade_permille: u16,
}

impl RoadCorridorGrade {
    /// Sample graded height and C1-continuous inverse-distance blend weight for smooth junction
    /// blending (`#597` Phase A2: wider `hw + 8..12 m` shoulders & zero first-match steps).
    pub fn sample_cm_with_weight(&self, point: Point, natural_cm: i32) -> Option<(i32, f64)> {
        let hw = f64::from(self.half_width_m);
        let blend_w = if self.half_width_m <= 2 {
            4.5_f64
        } else {
            (hw + 4.0).clamp(8.0, 12.0)
        };
        let shoulder = hw + blend_w;
        let dx = f64::from(self.to.x - self.from.x);
        let dy = f64::from(self.to.y - self.from.y);
        let len_sq = dx * dx + dy * dy;
        let (t, dist) = if len_sq < 1.0 {
            (0.0, (distance_squared(point, self.from).isqrt()) as f64)
        } else {
            let px = f64::from(point.x - self.from.x);
            let py = f64::from(point.y - self.from.y);
            let t = ((px * dx + py * dy) / len_sq).clamp(0.0, 1.0);
            let cx = f64::from(self.from.x) + dx * t;
            let cy = f64::from(self.from.y) + dy * t;
            let dist = (f64::from(point.x) - cx).hypot(f64::from(point.y) - cy);
            (t, dist)
        };
        if dist > shoulder {
            return None;
        }
        let road_cm =
            (f64::from(self.start_cm) + f64::from(self.end_cm - self.start_cm) * t).round() as i32;
        let base_w = 1.0 / (dist + 0.5).powi(2);
        if dist <= hw {
            Some((road_cm, base_w))
        } else {
            let u = ((dist - hw) / blend_w).clamp(0.0, 1.0);
            let smooth = u * u * u * (u * (u * 6.0 - 15.0) + 10.0);
            let h = (f64::from(road_cm) + f64::from(natural_cm - road_cm) * smooth).round() as i32;
            let w = base_w * (1.0 - smooth);
            (w > 1e-6).then_some((h, w))
        }
    }

    pub fn sample_cm(&self, point: Point, natural_cm: i32) -> Option<i32> {
        self.sample_cm_with_weight(point, natural_cm)
            .map(|(h, _)| h)
    }
}

pub struct TerrainSurface {
    heights_cm: [[u16; NODES]; NODES],
    county_grade: bool,
    base_cm: i32,
}

#[derive(Clone, Copy, Default)]
enum GroundControl {
    #[default]
    Datum,
    Reserved,
    Land(u16),
    County(u16),
}

type GradeInput = [[GroundControl; TILE_SIDE]; TILE_SIDE];

#[derive(Default)]
struct ChunkGradeBundle {
    pads: Vec<ParcelPad>,
    oriented_pads: Vec<OrientedParcelPad>,
    fitted: Option<Arc<formation::Formation>>,
    road_grades: Vec<RoadCorridorGrade>,
}

impl ChunkGradeBundle {
    #[inline]
    fn is_empty(&self) -> bool {
        self.pads.is_empty()
            && self.oriented_pads.is_empty()
            && self.road_grades.is_empty()
            && self.fitted.is_none()
    }
}

struct TerrainCacheState {
    completed: LruCache<ChunkCoord, Option<Arc<TerrainSurface>>>,
    inflight_completed: FxHashMap<ChunkCoord, Arc<OnceLock<Option<Arc<TerrainSurface>>>>>,
    inputs: LruCache<ChunkCoord, Option<Arc<GradeInput>>>,
    inflight_inputs: FxHashMap<ChunkCoord, Arc<OnceLock<Option<Arc<GradeInput>>>>>,
    pads: LruCache<ChunkCoord, Arc<Vec<ParcelPad>>>,
    inflight_pads: FxHashMap<ChunkCoord, Arc<OnceLock<Arc<Vec<ParcelPad>>>>>,
    road_grades: LruCache<ChunkCoord, Arc<Vec<RoadCorridorGrade>>>,
    inflight_road_grades: FxHashMap<ChunkCoord, Arc<OnceLock<Arc<Vec<RoadCorridorGrade>>>>>,
    grade_bundles: LruCache<ChunkCoord, Arc<ChunkGradeBundle>>,
    inflight_grade_bundles: FxHashMap<ChunkCoord, Arc<OnceLock<Arc<ChunkGradeBundle>>>>,
    empty_pads: Arc<Vec<ParcelPad>>,
    empty_road_grades: Arc<Vec<RoadCorridorGrade>>,
    empty_bundle: Arc<ChunkGradeBundle>,
}

impl Default for TerrainCacheState {
    fn default() -> Self {
        Self {
            completed: LruCache::new(RETAIN_CHUNKS),
            inflight_completed: FxHashMap::default(),
            inputs: LruCache::new(RETAIN_INPUTS),
            inflight_inputs: FxHashMap::default(),
            pads: LruCache::new(RETAIN_GRADE_CACHE),
            inflight_pads: FxHashMap::default(),
            road_grades: LruCache::new(RETAIN_GRADE_CACHE),
            inflight_road_grades: FxHashMap::default(),
            grade_bundles: LruCache::new(RETAIN_GRADE_CACHE),
            inflight_grade_bundles: FxHashMap::default(),
            empty_pads: Arc::new(Vec::new()),
            empty_road_grades: Arc::new(Vec::new()),
            empty_bundle: Arc::new(ChunkGradeBundle::default()),
        }
    }
}

#[derive(Default)]
pub(super) struct TerrainCache {
    state: Mutex<TerrainCacheState>,
    county: Mutex<county::Profiles>,
    formation: Option<formation::Cache>,
}

impl TerrainCache {
    pub(super) fn fitted() -> Self {
        Self {
            formation: Some(formation::Cache::default()),
            ..Self::default()
        }
    }

    fn grade_bundle(&self, world: &RegionalWorld, coord: ChunkCoord) -> Arc<ChunkGradeBundle> {
        let (slot, empty_bundle) = {
            let mut state = self.state.lock();
            if let Some(hit) = state.grade_bundles.get(&coord) {
                return Arc::clone(hit);
            }
            (
                Arc::clone(state.inflight_grade_bundles.entry(coord).or_default()),
                Arc::clone(&state.empty_bundle),
            )
        };
        let computed = Arc::clone(slot.get_or_init(|| {
            let pads = collect_parcel_pads_for_chunk(world, coord);
            let oriented_pads = if world.features.non_grid_towns {
                collect_non_grid_oriented_pads(world, coord)
            } else {
                Vec::new()
            };
            let (fitted, road_grades) = if let Some(cache) = &self.formation {
                let plan = cache.plan(world, coord);
                ((!plan.empty()).then_some(plan), Vec::new())
            } else {
                (None, collect_sorted_road_grades_3x3(world, coord))
            };
            let bundle = ChunkGradeBundle {
                pads,
                oriented_pads,
                fitted,
                road_grades,
            };
            if bundle.is_empty() {
                empty_bundle
            } else {
                Arc::new(bundle)
            }
        }));
        let mut state = self.state.lock();
        state.inflight_grade_bundles.remove(&coord);
        state.grade_bundles.insert(coord, Arc::clone(&computed));
        computed
    }

    fn road_grades(&self, world: &RegionalWorld, coord: ChunkCoord) -> Arc<Vec<RoadCorridorGrade>> {
        let (slot, empty) = {
            let mut state = self.state.lock();
            if let Some(hit) = state.road_grades.get(&coord) {
                return Arc::clone(hit);
            }
            (
                Arc::clone(state.inflight_road_grades.entry(coord).or_default()),
                Arc::clone(&state.empty_road_grades),
            )
        };
        let computed = Arc::clone(slot.get_or_init(|| {
            let grades = world.road_corridor_grades_in_chunk(coord);
            if grades.is_empty() {
                empty
            } else {
                Arc::new(grades)
            }
        }));
        let mut state = self.state.lock();
        state.inflight_road_grades.remove(&coord);
        state.road_grades.insert(coord, Arc::clone(&computed));
        computed
    }

    pub(super) fn parcel_pads(
        &self,
        world: &RegionalWorld,
        coord: ChunkCoord,
    ) -> Arc<Vec<ParcelPad>> {
        let (slot, empty) = {
            let mut state = self.state.lock();
            if let Some(hit) = state.pads.get(&coord) {
                return Arc::clone(hit);
            }
            (
                Arc::clone(state.inflight_pads.entry(coord).or_default()),
                Arc::clone(&state.empty_pads),
            )
        };
        let computed = Arc::clone(slot.get_or_init(|| {
            let pads = world.parcel_pads_in_chunk(coord);
            if pads.is_empty() {
                empty
            } else {
                Arc::new(pads)
            }
        }));
        let mut state = self.state.lock();
        state.inflight_pads.remove(&coord);
        state.pads.insert(coord, Arc::clone(&computed));
        computed
    }
    fn input(&self, world: &RegionalWorld, coord: ChunkCoord) -> Option<Arc<GradeInput>> {
        let slot = {
            let mut state = self.state.lock();
            if let Some(hit) = state.inputs.get(&coord) {
                return hit.clone();
            }
            Arc::clone(state.inflight_inputs.entry(coord).or_default())
        };
        let computed = slot
            .get_or_init(|| self.compute_input(world, coord))
            .clone();
        let mut state = self.state.lock();
        state.inflight_inputs.remove(&coord);
        state.inputs.insert(coord, computed.clone());
        computed
    }

    fn compute_input(&self, world: &RegionalWorld, coord: ChunkCoord) -> Option<Arc<GradeInput>> {
        let origin = coord.origin();
        if !world.may_have_coastal_relief(origin, CHUNK_SIZE + 2) {
            let ridge = inland::Ridge::near(world, coord)?;
            let chunk = world.chunk(coord);
            return Some(Arc::new(std::array::from_fn(|z| {
                std::array::from_fn(|x| {
                    let point = Point::new(origin.x + x as i32, origin.y + z as i32);
                    let tile = chunk.tiles[z * TILE_SIDE + x];
                    if tile.feature.is_none()
                        && matches!(tile.terrain, Terrain::Grass | Terrain::Forest)
                        && world.atlas().is_unsettled_dry_ground(point)
                    {
                        GroundControl::Land(ridge.height_cm(point))
                    } else {
                        GroundControl::Reserved
                    }
                })
            })));
        }
        let profiles: Vec<_> = if world.version() >= COUNTY_ROAD_GRADE_REGION_GENERATOR_VERSION {
            let mut county = self.county.lock();
            county.for_chunk(world, coord).cloned().collect()
        } else {
            Vec::new()
        };
        Some(Arc::new(std::array::from_fn(|z| {
            std::array::from_fn(|x| {
                let point = Point::new(origin.x + x as i32, origin.y + z as i32);
                let Some(bank) = world.atlas().coastal_bank_metres(point) else {
                    return GroundControl::Datum;
                };
                if let Some(height) = profiles.iter().filter_map(|axis| axis.grade(point)).max()
                    && let Some((tile, _)) = world.county_edge_tiles(point)
                    && tile.feature.is_none()
                    && matches!(
                        tile.terrain,
                        Terrain::Road | Terrain::Grass | Terrain::Forest | Terrain::Sand
                    )
                {
                    return GroundControl::County(height);
                }
                let tile = world.tile(point);
                if tile.feature.is_none()
                    && matches!(
                        tile.terrain,
                        Terrain::Grass | Terrain::Sand | Terrain::Forest
                    )
                {
                    GroundControl::Land((bank.min(MAX_METRES) * 100.0).round() as u16)
                } else {
                    GroundControl::Reserved
                }
            })
        })))
    }
}

impl TerrainSurface {
    fn build(world: &RegionalWorld, coord: ChunkCoord, cache: &TerrainCache) -> Option<Self> {
        let mut raw = [[0; SIDE]; SIDE];
        let mut distance = [[u8::MAX / 2; SIDE]; SIDE];
        let mut solid = [[false; SIDE]; SIDE];
        let mut county = [[false; SIDE]; SIDE];
        let mut county_grade = false;
        for dz in 0..3 {
            for dx in 0..3 {
                let neighbor = ChunkCoord::new(coord.x + dx as i32 - 1, coord.y + dz as i32 - 1);
                let Some(input) = cache.input(world, neighbor) else {
                    continue;
                };
                for (z, row) in input.iter().enumerate() {
                    let z = z + dz * TILE_SIDE;
                    for (x, &control) in row.iter().enumerate() {
                        let x = x + dx * TILE_SIDE;
                        match control {
                            GroundControl::Datum => {}
                            GroundControl::Reserved => distance[z][x] = 0,
                            GroundControl::Land(height) => {
                                raw[z][x] = height;
                                solid[z][x] = true;
                            }
                            GroundControl::County(height) => {
                                raw[z][x] = height;
                                solid[z][x] = true;
                                county[z][x] = true;
                                county_grade |= height != 0
                                    && (HALO - 2..SIDE - HALO + 2).contains(&x)
                                    && (HALO - 2..SIDE - HALO + 2).contains(&z);
                            }
                        }
                    }
                }
            }
        }
        if !raw.iter().flatten().any(|&height| height != 0) {
            return None;
        }
        for row in &mut distance {
            distance_line(row);
        }
        for z in 1..SIDE {
            let previous = distance[z - 1];
            for (x, value) in distance[z].iter_mut().enumerate() {
                *value = (*value).min(adjacent(&previous, x) + 1);
            }
        }
        for z in (0..SIDE - 1).rev() {
            let next = distance[z + 1];
            for (x, value) in distance[z].iter_mut().enumerate() {
                *value = (*value).min(adjacent(&next, x) + 1);
            }
        }
        if county.iter().flatten().any(|&on| on) {
            fit_county_shoulders(&mut raw, &solid, &county);
        }
        for z in 0..SIDE {
            for x in 0..SIDE {
                if county[z][x] {
                    continue;
                }
                let allowance = u16::from(distance[z][x].saturating_sub(STRUCTURE_MARGIN as u8));
                raw[z][x] = raw[z][x].min(allowance * GRADE_CM_PER_METRE);
            }
        }
        let heights_cm = std::array::from_fn(|z| {
            std::array::from_fn(|x| {
                let x = x + 2 * HALO - 2;
                let z = z + 2 * HALO - 2;
                let (left, right) = (x / 2, x.div_ceil(2));
                let (top, bottom) = (z / 2, z.div_ceil(2));
                if !solid[top][left]
                    || !solid[top][right]
                    || !solid[bottom][left]
                    || !solid[bottom][right]
                {
                    return 0;
                }
                (raw[top][left] + raw[top][right] + raw[bottom][left] + raw[bottom][right]) / 4
            })
        });
        heights_cm
            .iter()
            .flatten()
            .any(|&height| height != 0)
            .then_some(Self {
                heights_cm,
                county_grade,
                base_cm: 0,
            })
    }

    /// Build a continuous `i32` cm terrain surface for a `v300` chunk without any 6m cap or seam tears.
    fn build_v2(world: &RegionalWorld, coord: ChunkCoord) -> Self {
        let origin = coord.origin();
        // Reuse cached per-chunk `ChunkGradeBundle` (pads + oriented pads + sorted 3x3 road grades)
        // for both interior cells and the 1-cell border ring so adjacent chunks compute bit-exact
        // boundary heights with zero redundant 3x3 rebuilds.
        let local_bundle = world.terrain_surfaces.grade_bundle(world, coord);
        let mut border_bundles: FxHashMap<ChunkCoord, Arc<ChunkGradeBundle>> = FxHashMap::default();

        // Sample absolute DEM heights on a `(TILE_SIDE + 2) x (TILE_SIDE + 2)` cell grid
        // spanning `[-1 ..= TILE_SIDE]`, then average the 4 bracketing cells at each half-metre
        // node `0..NODES` so adjacent chunks compute the exact same boundary values!
        const GRID: usize = TILE_SIDE + 2;
        let mut cell_cm = [[0i32; GRID]; GRID];
        let mut pad_cap_cm = [[i32::MAX; GRID]; GRID];
        let mut min_cm = i32::MAX;
        for (gz, row) in cell_cm.iter_mut().enumerate() {
            let wy = origin.y + gz as i32 - 1;
            for (gx, cell) in row.iter_mut().enumerate() {
                let wx = origin.x + gx as i32 - 1;
                let p = Point::new(wx, wy);
                let natural_cm = world.atlas.base_height_cm(p);
                let pc = p.chunk();
                let (h, cap_opt) = if pc == coord {
                    Self::grade_point_v2(&world.atlas, p, natural_cm, &local_bundle)
                } else {
                    let b = border_bundles
                        .entry(pc)
                        .or_insert_with(|| world.terrain_surfaces.grade_bundle(world, pc));
                    Self::grade_point_v2(&world.atlas, p, natural_cm, b)
                };
                *cell = h;
                if let Some(cap) = cap_opt {
                    pad_cap_cm[gz][gx] = pad_cap_cm[gz][gx].min(cap);
                }
                min_cm = min_cm.min(h);
            }
        }
        let base_cm = min_cm.max(0);
        let heights_cm = std::array::from_fn(|z| {
            // Node z=0 -> between -1 and -1 (0); z=1 -> avg(-1, 0) (0, 1); z=49 -> avg(23, 24) (24, 25)
            let top = (z as i32 - 2).div_euclid(2).clamp(-1, TILE_SIDE as i32) + 1;
            let bot = (z as i32 - 1).div_euclid(2).clamp(-1, TILE_SIDE as i32) + 1;
            std::array::from_fn(|x| {
                let left = (x as i32 - 2).div_euclid(2).clamp(-1, TILE_SIDE as i32) + 1;
                let right = (x as i32 - 1).div_euclid(2).clamp(-1, TILE_SIDE as i32) + 1;
                let mut avg = (cell_cm[top as usize][left as usize]
                    + cell_cm[top as usize][right as usize]
                    + cell_cm[bot as usize][left as usize]
                    + cell_cm[bot as usize][right as usize])
                    / 4;
                // Perimeter pad clamp (`#597` D1.3): uphill exterior cells can never pull a
                // terrain node touching a building pad above that pad's floor elevation.
                let cap = pad_cap_cm[top as usize][left as usize]
                    .min(pad_cap_cm[top as usize][right as usize])
                    .min(pad_cap_cm[bot as usize][left as usize])
                    .min(pad_cap_cm[bot as usize][right as usize]);
                if cap < i32::MAX {
                    avg = avg.min(cap);
                }
                (avg - base_cm).clamp(0, i32::from(u16::MAX)) as u16
            })
        });
        Self {
            heights_cm,
            county_grade: !local_bundle.road_grades.is_empty() || local_bundle.fitted.is_some(),
            base_cm,
        }
    }

    #[inline]
    fn grade_road_dem_point_v2(
        atlas: &crate::region::RegionAtlas,
        point: Point,
        natural_cm: i32,
        bundle: &ChunkGradeBundle,
    ) -> formation::Grade {
        if let Some(fit) = &bundle.fitted {
            return fit.sample(atlas, point, natural_cm);
        }
        let max_cm = atlas.dem_max_cm();
        if !bundle.road_grades.is_empty() {
            let mut sum_wh = 0.0_f64;
            let mut sum_w = 0.0_f64;
            for g in &bundle.road_grades {
                if let Some((road_cm, w)) = g.sample_cm_with_weight(point, natural_cm) {
                    sum_wh += f64::from(road_cm) * w;
                    sum_w += w;
                }
            }
            if sum_w > 0.0 {
                return formation::Grade::unprotected(
                    ((sum_wh / sum_w).round() as i32).clamp(0, max_cm),
                );
            }
        }
        formation::Grade::unprotected(natural_cm.clamp(0, max_cm))
    }

    #[inline]
    fn grade_point_v2(
        atlas: &crate::region::RegionAtlas,
        point: Point,
        natural_cm: i32,
        bundle: &ChunkGradeBundle,
    ) -> (i32, Option<i32>) {
        let max_cm = atlas.dem_max_cm();
        if bundle.is_empty() {
            return (natural_cm.clamp(0, max_cm), None);
        }
        // Compute Stage-1 graded road/DEM surface FIRST so building pad and oriented-pad skirts
        // blend C1-continuously into graded road corridors rather than jumping back to raw DEM.
        let grade = Self::grade_road_dem_point_v2(atlas, point, natural_cm, bundle);
        let base_h = grade.height_cm;
        if !bundle.pads.is_empty()
            && let Some(pad) = select_parcel_pad(bundle.pads.iter(), point)
            && let Some(graded) = pad.grade_height_cm(point, base_h)
        {
            let h = graded.clamp(0, max_cm);
            let cap = pad
                .contains_pad(point)
                .then_some(pad.pad_cm.clamp(0, max_cm));
            return grade.place(h, cap);
        }
        if !bundle.oriented_pads.is_empty() {
            let mut skirt_best: Option<(i32, f64)> = None;
            for op in &bundle.oriented_pads {
                if let Some((graded, inside)) = op.grade_height_cm(point, base_h) {
                    if inside {
                        let h = graded.clamp(0, max_cm);
                        return grade.place(h, Some(op.pad_cm.clamp(0, max_cm)));
                    }
                    let d = op.local_dist(point);
                    if skirt_best.is_none_or(|(_, bd)| d < bd) {
                        skirt_best = Some((graded, d));
                    }
                }
            }
            if let Some((graded, _)) = skirt_best {
                return grade.place(graded.clamp(0, max_cm), None);
            }
        }
        (base_h, None)
    }

    pub const fn has_county_grade(&self) -> bool {
        self.county_grade
    }

    pub const fn base_cm(&self) -> i32 {
        self.base_cm
    }

    /// Elevation on the actual pair of triangles in a half-metre terrain
    /// cell, with the local datum restored after interpolation.
    #[inline]
    pub fn elevation_m(&self, x: f32, z: f32) -> f32 {
        let offset = self.height(x, z);
        if self.base_cm == 0 {
            return offset;
        }
        ((f64::from(self.base_cm) + f64::from(offset) * 100.0) * 0.01) as f32
    }

    /// Terrain above the local flat datum, in metres.
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let axis = |p: f32| {
            let scaled = (2.0 * p + 2.0).clamp(0.0, NODES as f32 - 1.0);
            let base = (scaled as usize).min(NODES - 2);
            (base, scaled - base as f32)
        };
        let (x, u) = axis(x);
        let (z, v) = axis(z);
        let nw = f32::from(self.heights_cm[z][x]);
        let se = f32::from(self.heights_cm[z + 1][x + 1]);
        let height = if u >= v {
            let ne = f32::from(self.heights_cm[z][x + 1]);
            nw + (ne - nw) * u + (se - ne) * v
        } else {
            let sw = f32::from(self.heights_cm[z + 1][x]);
            nw + (se - sw) * u + (sw - nw) * v
        };
        height * 0.01
    }

    /// Absolute terrain height in centimetres (`base_cm + interpolated_cm`).
    pub fn height_cm_at(&self, x: f32, z: f32) -> i32 {
        let axis = |p: f32| {
            let scaled = (2.0 * f64::from(p) + 2.0).clamp(0.0, NODES as f64 - 1.0);
            let base = (scaled as usize).min(NODES - 2);
            (base, scaled - base as f64)
        };
        let (x, u) = axis(x);
        let (z, v) = axis(z);
        let nw = f64::from(self.heights_cm[z][x]);
        let se = f64::from(self.heights_cm[z + 1][x + 1]);
        let rel = if u >= v {
            let ne = f64::from(self.heights_cm[z][x + 1]);
            nw + (ne - nw) * u + (se - ne) * v
        } else {
            let sw = f64::from(self.heights_cm[z + 1][x]);
            nw + (se - sw) * u + (sw - nw) * v
        };
        self.base_cm + rel.round() as i32
    }
}

fn fit_county_shoulders(
    raw: &mut [[u16; SIDE]; SIDE],
    solid: &[[bool; SIDE]; SIDE],
    county: &[[bool; SIDE]; SIDE],
) {
    const CEILING: u16 = 600;
    let original = *raw;
    let ceiling = county_bound(county, |x, z| original[z][x]);
    let floor = county_bound(county, |x, z| CEILING - original[z][x]);
    for z in 0..SIDE {
        for x in 0..SIDE {
            if solid[z][x] && !county[z][x] {
                let lower = CEILING.saturating_sub(floor[z][x]);
                raw[z][x] = raw[z][x].max(lower).min(ceiling[z][x]);
            }
        }
    }
}

fn county_bound(
    county: &[[bool; SIDE]; SIDE],
    source: impl Fn(usize, usize) -> u16,
) -> [[u16; SIDE]; SIDE] {
    let step = GRADE_CM_PER_METRE;
    let mut field = std::array::from_fn(|z| {
        std::array::from_fn(|x| {
            if county[z][x] {
                source(x, z)
            } else {
                u16::MAX / 2
            }
        })
    });
    for row in &mut field {
        for x in 1..SIDE {
            row[x] = row[x].min(row[x - 1] + step);
        }
        for x in (0..SIDE - 1).rev() {
            row[x] = row[x].min(row[x + 1] + step);
        }
    }
    let adjacent = |row: &[u16; SIDE], x: usize| {
        row[x.saturating_sub(1)]
            .min(row[x])
            .min(row[(x + 1).min(SIDE - 1)])
    };
    for z in 1..SIDE {
        let previous = field[z - 1];
        for (x, value) in field[z].iter_mut().enumerate() {
            *value = (*value).min(adjacent(&previous, x) + step);
        }
    }
    for z in (0..SIDE - 1).rev() {
        let next = field[z + 1];
        for (x, value) in field[z].iter_mut().enumerate() {
            *value = (*value).min(adjacent(&next, x) + step);
        }
    }
    field
}

fn distance_line(row: &mut [u8; SIDE]) {
    for i in 1..SIDE {
        row[i] = row[i].min(row[i - 1] + 1);
    }
    for i in (0..SIDE - 1).rev() {
        row[i] = row[i].min(row[i + 1] + 1);
    }
}

fn adjacent(row: &[u8; SIDE], x: usize) -> u8 {
    row[x.saturating_sub(1)]
        .min(row[x])
        .min(row[(x + 1).min(SIDE - 1)])
}

impl RegionalWorld {
    pub const MAX_COASTAL_RELIEF: f32 = MAX_METRES;

    pub fn may_have_coastal_relief(&self, point: Point, margin: i32) -> bool {
        self.version() >= COASTAL_HEIGHT_REGION_GENERATOR_VERSION
            && self.atlas().coastal_strip_near(point, margin)
    }

    pub fn may_have_inland_relief(&self, coord: ChunkCoord) -> bool {
        inland::Ridge::near(self, coord).is_some()
    }

    pub fn accepts_woodland_fringe(&self, at: Point) -> bool {
        inland::Ridge::near(self, at.chunk()).is_some_and(|ridge| ridge.height_cm(at) >= 50)
            && self.atlas().is_unsettled_dry_ground(at)
    }

    /// Unified continuous terrain height in centimetres (`0..=12_000` cm = 0–120 m in `v300`).
    pub fn height_cm(&self, point: Point) -> i32 {
        if !crate::region::RegionAtlas::contains(point) {
            return 0;
        }
        if !self.features.pcg_v2 {
            let base_m = self
                .atlas
                .sample(point)
                .map_or(0, |s| i32::from(s.elevation_m));
            let coord = point.chunk();
            let origin = coord.origin();
            let offset_cm = self.terrain_surface(coord).map_or(0, |s| {
                (s.height((point.x - origin.x) as f32, (point.y - origin.y) as f32) * 100.0).round()
                    as i32
            });
            return base_m * 100 + offset_cm;
        }

        let max_cm = self.atlas.dem_max_cm();
        let natural_cm = self.atlas.base_height_cm(point);
        let coord = point.chunk();
        let bundle = self.terrain_surfaces.grade_bundle(self, coord);
        if bundle.is_empty() {
            return natural_cm.clamp(0, max_cm);
        }
        let (h, _) = TerrainSurface::grade_point_v2(&self.atlas, point, natural_cm, &bundle);
        h
    }

    /// Stage-1 pre-parcel road/DEM elevation in centimetres (natural DEM + 3x3 C1-blended road
    /// corridors, explicitly excluding Stage-2 building `ParcelPad`s and `OrientedParcelPad`s).
    pub(super) fn stage1_road_dem_height_cm(&self, point: Point) -> i32 {
        if !crate::region::RegionAtlas::contains(point) {
            return 0;
        }
        if !self.features.pcg_v2 {
            return self.height_cm(point);
        }
        let natural_cm = self.atlas.base_height_cm(point);
        let bundle = self.terrain_surfaces.grade_bundle(self, point.chunk());
        TerrainSurface::grade_road_dem_point_v2(&self.atlas, point, natural_cm, &bundle).height_cm
    }

    /// Road formation before cutting open channels. Keep the triangulation
    /// aligned with the signed metre lattice on both sides of a bank.
    pub(super) fn road_survey_y(&self, x: f64, z: f64) -> Option<f64> {
        let fit = self.terrain_surfaces.formation.as_ref()?;
        let (a, b) = (x.floor() as i32, z.floor() as i32);
        let (u, v) = (x - f64::from(a), z - f64::from(b));
        let at = |dx, dz| f64::from(fit.survey(self, Point::new(a + dx, b + dz))) * 0.01;
        let (nw, se) = (at(0, 0), at(1, 1));
        Some(if u >= v {
            let ne = at(1, 0);
            nw + (ne - nw) * u + (se - ne) * v
        } else {
            let sw = at(0, 1);
            nw + (sw - nw) * v + (se - sw) * u
        })
    }

    /// Absolute step height change in centimetres between two points.
    pub fn step_rise_cm(&self, from: Point, to: Point) -> i32 {
        (self.height_cm(to) - self.height_cm(from)).abs()
    }

    /// Terrain slope magnitude in permille at `point`.
    pub fn terrain_slope_permille(&self, point: Point) -> u16 {
        if !self.features.pcg_v2 {
            let step = 2;
            let hw = self.height_cm(Point::new(point.x - step, point.y));
            let he = self.height_cm(Point::new(point.x + step, point.y));
            let hn = self.height_cm(Point::new(point.x, point.y - step));
            let hs = self.height_cm(Point::new(point.x, point.y + step));
            let dx = f64::from(he - hw) / (2.0 * f64::from(step) * 100.0);
            let dy = f64::from(hs - hn) / (2.0 * f64::from(step) * 100.0);
            return ((dx * dx + dy * dy).sqrt() * 1000.0)
                .round()
                .clamp(0.0, 5000.0) as u16;
        }
        self.atlas.terrain_slope_permille(point)
    }

    /// Parcel grading pad covering or adjoining `point` (including transition skirts in `v300`).
    pub fn parcel_pad_at(&self, point: Point) -> Option<ParcelPad> {
        if !self.features.pcg_v2 {
            return None;
        }
        const MAX_PAD_TRANSITION_M: i32 = 5;
        let min_c = Point::new(
            point.x - MAX_PAD_TRANSITION_M,
            point.y - MAX_PAD_TRANSITION_M,
        )
        .chunk();
        let max_c = Point::new(
            point.x + MAX_PAD_TRANSITION_M,
            point.y + MAX_PAD_TRANSITION_M,
        )
        .chunk();
        let mut best: Option<ParcelPad> = None;
        for cy in min_c.y..=max_c.y {
            for cx in min_c.x..=max_c.x {
                let pads = self.shared_parcel_pads(ChunkCoord::new(cx, cy));
                if let Some(candidate) = select_parcel_pad(pads.iter(), point) {
                    if candidate.contains_pad(point) {
                        return Some(candidate.clone());
                    }
                    if best.is_none() {
                        best = Some(candidate.clone());
                    }
                }
            }
        }
        best
    }

    /// The same immutable pad survey that grades this chunk. Callers still
    /// apply any save-specific building suppression when using the pads.
    pub fn shared_parcel_pads(&self, coord: ChunkCoord) -> Arc<Vec<ParcelPad>> {
        self.terrain_surfaces.parcel_pads(self, coord)
    }

    pub fn parcel_pads_in_chunk(&self, coord: ChunkCoord) -> Vec<ParcelPad> {
        if !self.features.pcg_v2 {
            return Vec::new();
        }
        self.building_envelopes_in_chunk(coord)
            .into_iter()
            .filter(|plan| !self.is_legacy_building_suppressed(plan.id, None))
            .map(|plan| self.build_parcel_pad(&plan))
            .collect()
    }

    pub(super) fn build_parcel_pad(&self, plan: &super::BuildingEnvelope) -> ParcelPad {
        let (min, max) = bounds(plan.tiles.iter().copied()).unwrap_or((plan.id, plan.id));
        let polygon = vec![min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)];
        let mut min_h = i32::MAX;
        let mut max_h = i32::MIN;
        let mut sum_h = 0i64;
        let survey = |p| match &self.terrain_surfaces.formation {
            Some(cache) => cache.pre_pad(self, p),
            None => self.atlas.base_height_cm(p),
        };
        for corner in &polygon {
            let h = survey(*corner);
            min_h = min_h.min(h);
            max_h = max_h.max(h);
            sum_h += i64::from(h);
        }
        let door_h = survey(plan.door);
        let relief_cm = (max_h - min_h).max(0);
        let pad_cm = (((sum_h / 4) as i32 + door_h) / 2).max(door_h - 15);
        let (foundation_kind, transition_m) = if relief_cm <= 80 {
            (FoundationKind::Slab, 3)
        } else if relief_cm <= 220 {
            (FoundationKind::SteppedSkirt, 5)
        } else {
            (FoundationKind::RetainingWall, 4)
        };
        let access = if relief_cm > 45 {
            // Compute outward approach from door by picking first non-floor neighbor.
            let outward = crate::geom::CARDINAL
                .into_iter()
                .map(|[dx, dy]| Point::new(plan.door.x + dx, plan.door.y + dy))
                .find(|p| !plan.tiles.contains(p))
                .unwrap_or_else(|| Point::new(plan.door.x, plan.door.y + 1));
            let dx = outward.x - plan.door.x;
            let dy = outward.y - plan.door.y;
            let base = Point::new(plan.door.x + dx * 2, plan.door.y + dy * 2);
            let steps = ((relief_cm / 30).clamp(2, 8)) as u8;
            let kind = if foundation_kind == FoundationKind::RetainingWall {
                ExteriorAccessKind::Ramp
            } else {
                ExteriorAccessKind::Stair
            };
            Some(ExteriorAccess {
                kind,
                base,
                top: plan.door,
                steps,
            })
        } else {
            None
        };
        ParcelPad {
            building_id: plan.id,
            polygon,
            pad_cm,
            transition_m,
            foundation_kind,
            access,
        }
    }

    /// Graded road corridors intersecting `coord` (trunk, county, and `v400` non-grid street
    /// segments, subdivided into terrain-following clamped-grade `<= 8%` chords).
    pub fn road_corridor_grades_in_chunk(&self, coord: ChunkCoord) -> Vec<RoadCorridorGrade> {
        if !self.features.pcg_v2 {
            return Vec::new();
        }
        let mut grades = Vec::new();
        for span in self.stitched_edge_spans_in_chunk(coord) {
            push_clamped_grade_corridor(
                &self.atlas,
                coord,
                span.start,
                span.end,
                span.half_width.clamp(1, 16) as u8,
                80,
                &mut grades,
            );
        }
        for seg in self.atlas.county_segments_in_chunk(coord) {
            push_clamped_grade_corridor(
                &self.atlas,
                coord,
                seg.from,
                seg.to,
                crate::region::RoadClass::Local.half_width_metres() as u8,
                80,
                &mut grades,
            );
        }
        if self.features.non_grid_towns {
            for edge in self.non_grid_road_edges_iter_in_chunk(coord) {
                let hw = edge.tier.half_width_m().ceil().clamp(2.0, 12.0) as u8;
                for w in edge.points.windows(2) {
                    let from = Point::new(w[0][0].round() as i32, w[0][1].round() as i32);
                    let to = Point::new(w[1][0].round() as i32, w[1][1].round() as i32);
                    if from == to {
                        continue;
                    }
                    push_clamped_grade_corridor(&self.atlas, coord, from, to, hw, 80, &mut grades);
                }
            }
        }
        grades
    }

    /// Lazily fit the natural surface on the same signed coordinates as the chunk.
    pub fn terrain_surface(&self, coord: ChunkCoord) -> Option<Arc<TerrainSurface>> {
        if self.features.pcg_v2 {
            let slot = {
                let mut state = self.terrain_surfaces.state.lock();
                if let Some(surface) = state.completed.get(&coord) {
                    return surface.clone();
                }
                Arc::clone(state.inflight_completed.entry(coord).or_default())
            };
            let surface = slot
                .get_or_init(|| Some(Arc::new(TerrainSurface::build_v2(self, coord))))
                .clone();
            let mut state = self.terrain_surfaces.state.lock();
            state.inflight_completed.remove(&coord);
            state.completed.insert(coord, surface.clone());
            return surface;
        }
        if !self.may_have_coastal_relief(coord.origin(), CHUNK_SIZE + 2)
            && !self.may_have_inland_relief(coord)
        {
            return None;
        }
        let slot = {
            let mut state = self.terrain_surfaces.state.lock();
            if let Some(surface) = state.completed.get(&coord) {
                return surface.clone();
            }
            Arc::clone(state.inflight_completed.entry(coord).or_default())
        };
        let surface = slot
            .get_or_init(|| {
                TerrainSurface::build(self, coord, &self.terrain_surfaces).map(Arc::new)
            })
            .clone();
        let mut state = self.terrain_surfaces.state.lock();
        state.inflight_completed.remove(&coord);
        state.completed.insert(coord, surface.clone());
        surface
    }
}

fn select_parcel_pad<'a>(
    pads: impl Iterator<Item = &'a ParcelPad>,
    point: Point,
) -> Option<&'a ParcelPad> {
    let mut skirt_hit: Option<&'a ParcelPad> = None;
    for pad in pads {
        if pad.contains_pad(point) {
            return Some(pad);
        }
        if skirt_hit.is_none() && pad.grade_height_cm(point, 0).is_some() {
            skirt_hit = Some(pad);
        }
    }
    skirt_hit
}

/// Subdivide a road segment into `<= 16 m` terrain-following chords whose consecutive endpoint
/// grades never exceed `max_grade_permille` (symmetric forward+backward clamp, zero canyon cuts),
/// retaining only sub-segments whose bounding box reaches `coord`'s `28 m` shoulder halo.
fn push_clamped_grade_corridor(
    atlas: &crate::region::RegionAtlas,
    coord: ChunkCoord,
    from: Point,
    to: Point,
    half_width_m: u8,
    max_grade_permille: u16,
    out: &mut Vec<RoadCorridorGrade>,
) {
    let origin = coord.origin();
    let halo_min_x = origin.x - 28;
    let halo_max_x = origin.x + CHUNK_SIZE + 28;
    let halo_min_y = origin.y - 28;
    let halo_max_y = origin.y + CHUNK_SIZE + 28;
    let overlaps_halo = |a: Point, b: Point| {
        a.x.max(b.x) >= halo_min_x
            && a.x.min(b.x) <= halo_max_x
            && a.y.max(b.y) >= halo_min_y
            && a.y.min(b.y) <= halo_max_y
    };
    if !overlaps_halo(from, to) {
        return;
    }

    // Maximum earthworks cut/fill offset (±2.0 m) relative to natural DEM so a distant hillside
    // endpoint can never float a flat town/valley carriageway metres into the air.
    const MAX_ROAD_EARTHWORKS_CM: i32 = 200;

    let dx = f64::from(to.x - from.x);
    let dy = f64::from(to.y - from.y);
    let len = dx.hypot(dy);
    let max_grade = f64::from(max_grade_permille.max(10)) * 0.1; // cm per metre
    if len <= 16.0 {
        let h0 = atlas.base_height_cm(from);
        let h1 = atlas.base_height_cm(to);
        let max_delta = (len.max(1.0) * max_grade).round() as i32;
        let (start_cm, end_cm) = if (h1 - h0).abs() > max_delta {
            let mid = (h0 + h1) / 2;
            let half = max_delta / 2;
            let (s, e) = if h1 > h0 {
                (mid - half, mid + half)
            } else {
                (mid + half, mid - half)
            };
            (
                s.clamp(
                    h0.saturating_sub(MAX_ROAD_EARTHWORKS_CM),
                    h0.saturating_add(MAX_ROAD_EARTHWORKS_CM),
                ),
                e.clamp(
                    h1.saturating_sub(MAX_ROAD_EARTHWORKS_CM),
                    h1.saturating_add(MAX_ROAD_EARTHWORKS_CM),
                ),
            )
        } else {
            (h0, h1)
        };
        out.push(RoadCorridorGrade {
            from,
            to,
            half_width_m,
            start_cm,
            end_cm,
            max_grade_permille,
        });
        return;
    }

    let n = (len / 16.0).ceil().clamp(2.0, 64.0) as usize;
    let seg_len = len / n as f64;
    let max_step = (seg_len * max_grade).round().max(1.0) as i32;

    let mut pts = Vec::with_capacity(n + 1);
    let mut raw_h = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let u = i as f64 / n as f64;
        let p = Point::new(
            (f64::from(from.x) + dx * u).round() as i32,
            (f64::from(from.y) + dy * u).round() as i32,
        );
        pts.push(p);
        raw_h.push(atlas.base_height_cm(p));
    }
    let orig_raw_h = raw_h.clone();

    // Clamp total endpoint span symmetrically if raw endpoint difference exceeds `n * max_step`.
    let total_cap = max_step.saturating_mul(n as i32);
    if (raw_h[n] - raw_h[0]).abs() > total_cap {
        let mid = (raw_h[0] + raw_h[n]) / 2;
        let half = total_cap / 2;
        if raw_h[n] > raw_h[0] {
            raw_h[0] = mid - half;
            raw_h[n] = mid + half;
        } else {
            raw_h[0] = mid + half;
            raw_h[n] = mid - half;
        }
    }

    // Symmetric forward-then-backward and backward-then-forward passes preserve endpoints and
    // guarantee `|h[i+1] - h[i]| <= max_step` regardless of segment direction.
    let mut fwd = raw_h.clone();
    for i in 1..n {
        fwd[i] = fwd[i].clamp(fwd[i - 1] - max_step, fwd[i - 1] + max_step);
    }
    for i in (1..n).rev() {
        fwd[i] = fwd[i].clamp(fwd[i + 1] - max_step, fwd[i + 1] + max_step);
    }

    let mut bwd = raw_h;
    for i in (1..n).rev() {
        bwd[i] = bwd[i].clamp(bwd[i + 1] - max_step, bwd[i + 1] + max_step);
    }
    for i in 1..n {
        bwd[i] = bwd[i].clamp(bwd[i - 1] - max_step, bwd[i - 1] + max_step);
    }

    let mut graded_h = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let avg = (fwd[i] + bwd[i]) / 2;
        graded_h.push(avg.clamp(
            orig_raw_h[i].saturating_sub(MAX_ROAD_EARTHWORKS_CM),
            orig_raw_h[i].saturating_add(MAX_ROAD_EARTHWORKS_CM),
        ));
    }

    for i in 0..n {
        if !overlaps_halo(pts[i], pts[i + 1]) {
            continue;
        }
        out.push(RoadCorridorGrade {
            from: pts[i],
            to: pts[i + 1],
            half_width_m,
            start_cm: graded_h[i],
            end_cm: graded_h[i + 1],
            max_grade_permille,
        });
    }
}

fn collect_parcel_pads_for_chunk(world: &RegionalWorld, coord: ChunkCoord) -> Vec<ParcelPad> {
    const MAX_PAD_TRANSITION_M: i32 = 5;
    let origin = coord.origin();
    let pad_min = Point::new(
        origin.x - 1 - MAX_PAD_TRANSITION_M,
        origin.y - 1 - MAX_PAD_TRANSITION_M,
    );
    let pad_max = Point::new(
        origin.x + TILE_SIDE as i32 + MAX_PAD_TRANSITION_M,
        origin.y + TILE_SIDE as i32 + MAX_PAD_TRANSITION_M,
    );
    let min_c = pad_min.chunk();
    let max_c = pad_max.chunk();
    let mut out: Vec<ParcelPad> = Vec::new();
    for cy in min_c.y..=max_c.y {
        for cx in min_c.x..=max_c.x {
            let chunk_pads = world.shared_parcel_pads(ChunkCoord::new(cx, cy));
            if chunk_pads.is_empty() {
                continue;
            }
            for pad in chunk_pads.iter() {
                if let Some((pmin, pmax)) = bounds(pad.polygon.iter().copied()) {
                    let tr = i32::from(pad.transition_m);
                    if pmax.x + tr < origin.x - 1
                        || pmin.x - tr > origin.x + TILE_SIDE as i32
                        || pmax.y + tr < origin.y - 1
                        || pmin.y - tr > origin.y + TILE_SIDE as i32
                    {
                        continue;
                    }
                }
                if !out
                    .iter()
                    .any(|existing| existing.building_id == pad.building_id)
                {
                    out.push(pad.clone());
                }
            }
        }
    }
    if out.len() > 1 {
        out.sort_unstable_by_key(|p| (p.building_id.x, p.building_id.y));
    }
    out
}

fn collect_sorted_road_grades_3x3(
    world: &RegionalWorld,
    coord: ChunkCoord,
) -> Vec<RoadCorridorGrade> {
    let mut out: Vec<RoadCorridorGrade> = Vec::new();
    for cy in (coord.y - 1)..=(coord.y + 1) {
        for cx in (coord.x - 1)..=(coord.x + 1) {
            let grades = world
                .terrain_surfaces
                .road_grades(world, ChunkCoord::new(cx, cy));
            if !grades.is_empty() {
                out.extend(grades.iter().copied());
            }
        }
    }
    if out.len() > 1 {
        out.sort_unstable_by_key(|g| {
            (
                g.from.x,
                g.from.y,
                g.to.x,
                g.to.y,
                g.half_width_m,
                g.start_cm,
                g.end_cm,
                g.max_grade_permille,
            )
        });
        out.dedup();
    }
    out
}

fn collect_non_grid_oriented_pads(
    world: &RegionalWorld,
    coord: ChunkCoord,
) -> Vec<OrientedParcelPad> {
    let origin = coord.origin();
    let min_x = f64::from(origin.x) - 1.5;
    let min_z = f64::from(origin.y) - 1.5;
    let max_x = f64::from(origin.x + CHUNK_SIZE) + 1.5;
    let max_z = f64::from(origin.y + CHUNK_SIZE) + 1.5;
    let mut seen = rustc_hash::FxHashSet::default();
    let mut raw: Vec<(u64, OrientedParcelPad)> = Vec::new();
    for cy in (coord.y - 1)..=(coord.y + 1) {
        for cx in (coord.x - 1)..=(coord.x + 1) {
            for b in world.non_grid_buildings_in_chunk(ChunkCoord::new(cx, cy)) {
                if b.use_kind == super::ParcelUse::PocketPark {
                    continue;
                }
                let reach = b.obb.half_extents[0].hypot(b.obb.half_extents[1]) + 5.0;
                if b.obb.center[0] + reach < min_x
                    || b.obb.center[0] - reach > max_x
                    || b.obb.center[1] + reach < min_z
                    || b.obb.center[1] - reach > max_z
                {
                    continue;
                }
                if !seen.insert(b.id) {
                    continue;
                }
                // The footing can step down at the rear. Use the finished
                // street-side threshold to keep the entrance connected.
                let pad_cm = if let Some(cache) = &world.terrain_surfaces.formation {
                    cache.pre_pad(world, b.door_world)
                } else {
                    let samples = b.sample_points();
                    let sum: i64 = samples
                        .iter()
                        .map(|&[x, z]| {
                            i64::from(
                                world
                                    .atlas
                                    .base_height_cm(Point::new(x.round() as i32, z.round() as i32)),
                            )
                        })
                        .sum();
                    let avg = (sum / samples.len() as i64) as i32;
                    let door = world.atlas.base_height_cm(b.door_world);
                    ((avg + door) / 2).max(door - 12)
                };
                raw.push((
                    b.id,
                    OrientedParcelPad {
                        obb: b.obb,
                        pad_cm,
                        transition_m: 4.0,
                    },
                ));
            }
        }
    }
    if raw.len() > 1 {
        raw.sort_unstable_by_key(|(id, _)| *id);
    }
    raw.into_iter().map(|(_, pad)| pad).collect()
}

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests {
    use super::*;
    use crate::regional::BROADER_COVER_REGION_GENERATOR_VERSION;

    fn height(world: &RegionalWorld, point: Point, dx: f32, dz: f32) -> f32 {
        let coord = point.chunk();
        let min = coord.origin();
        world.terrain_surface(coord).map_or(0.0, |surface| {
            surface.height((point.x - min.x) as f32 + dx, (point.y - min.y) as f32 + dz)
        })
    }

    #[test]
    fn lake_grade_shares_both_signed_seams_and_respects_wet_and_built_tiles() {
        let world =
            RegionalWorld::with_version(731, COASTAL_HEIGHT_REGION_GENERATOR_VERSION).unwrap();
        let shore = world.atlas().shore_sites()[0];
        let lake = &world.atlas().lakes()[0];
        let opening = lake.shoreline_x(shore.dry.y).unwrap();
        let at = Point::new(opening - 20, shore.dry.y);
        let chunk = at.chunk();
        assert!(chunk.y < 0);
        let surface = world.terrain_surface(chunk).unwrap();
        assert!(Arc::ptr_eq(
            &surface,
            &world.terrain_surface(chunk).unwrap()
        ));
        assert!(height(&world, at, 0.0, 0.0) > 0.25);
        let wide = CHUNK_SIZE as f32 - 0.5;
        let east = world.terrain_surface(ChunkCoord::new(chunk.x + 1, chunk.y));
        let south = world.terrain_surface(ChunkCoord::new(chunk.x, chunk.y + 1));
        for i in 0..=CHUNK_SIZE * 2 {
            let edge = i as f32 * 0.5 - 0.5;
            assert_eq!(
                surface.height(wide, edge),
                east.as_ref().map_or(0.0, |s| s.height(-0.5, edge))
            );
            assert_eq!(
                surface.height(edge, wide),
                south.as_ref().map_or(0.0, |s| s.height(edge, -0.5))
            );
        }
        for dz in -2..=2 {
            let y = shore.dry.y + dz;
            let wet = Point::new(lake.shoreline_x(y).unwrap(), y);
            for x in [-0.5, 0.0, 0.5] {
                assert_eq!(height(&world, wet, x, 0.0), 0.0);
            }
            assert_eq!(height(&world, Point::new(wet.x - 1, y), 0.5, 0.0), 0.0);
            for x in (wet.x - 160)..wet.x {
                let point = Point::new(x, y);
                let tile = world.tile(point);
                if !matches!(
                    tile.terrain,
                    Terrain::Grass | Terrain::Sand | Terrain::Forest
                ) || tile.feature.is_some()
                {
                    for [dx, dz] in [[0.0, 0.0], [-0.5, 0.5], [0.5, -0.5]] {
                        assert_eq!(height(&world, point, dx, dz), 0.0, "{point:?}");
                    }
                }
            }
        }
        assert!(world.terrain_surface(world.spawn().chunk()).is_none());
        let old = RegionalWorld::with_version(731, BROADER_COVER_REGION_GENERATOR_VERSION).unwrap();
        assert!(old.terrain_surface(chunk).is_none());
        for x in opening - 32..opening + 6 {
            let p = Point::new(x, at.y);
            assert_eq!(world.tile(p), old.tile(p));
        }
    }

    #[test]
    fn retained_coastal_county_runs_gain_height_without_creating_wet_roads() {
        let world =
            RegionalWorld::with_version(731, COUNTY_ROAD_GRADE_REGION_GENERATOR_VERSION).unwrap();
        let atlas = world.atlas();
        let lake = &atlas.lakes()[0];
        let (min, max) = lake.bounds();
        let mut best: (f32, Point, Point) = (0.0, Point::new(0, 0), Point::new(0, 0));
        let mut profiles = county::Profiles::default();
        let mut tried = std::collections::BTreeSet::new();
        for segment in atlas.county_segments().filter(|s| {
            s.from.x.max(s.to.x) >= min.x - 256
                && s.from.y.max(s.to.y) >= min.y
                && s.from.y.min(s.to.y) <= max.y
        }) {
            let dx = segment.to.x - segment.from.x;
            let dy = segment.to.y - segment.from.y;
            let steps = dx.abs().max(dy.abs());
            for step in (0..=steps).step_by(22) {
                let point = Point::new(
                    segment.from.x + dx * step / steps,
                    segment.from.y + dy * step / steps,
                );
                let Some(edge) = lake.shoreline_x(point.y) else {
                    continue;
                };
                if !(55..215).contains(&(edge - point.x)) || !tried.insert(point.chunk()) {
                    continue;
                }
                let Some(axis_peak) = profiles
                    .for_chunk(&world, point.chunk())
                    .filter_map(|axis| axis.grade(point))
                    .max()
                else {
                    continue;
                };
                if axis_peak < 60 {
                    continue;
                }
                let surface = world
                    .terrain_surface(point.chunk())
                    .expect("graded road surface");
                assert!(surface.has_county_grade());
                for other_step in [step.saturating_sub(40), (step + 40).min(steps)] {
                    if step.abs_diff(other_step) < 40 {
                        continue;
                    }
                    let other = Point::new(
                        segment.from.x + dx * other_step / steps,
                        segment.from.y + dy * other_step / steps,
                    );
                    if world.tile(point).terrain != Terrain::Road
                        || world.tile(other).terrain != Terrain::Road
                    {
                        continue;
                    }
                    let rise =
                        (height(&world, point, 0.0, 0.0) - height(&world, other, 0.0, 0.0)).abs();
                    if rise > best.0 {
                        best = (rise, point, other);
                    }
                }
                if best.0 >= 0.60 {
                    break;
                }
            }
            if best.0 >= 0.60 {
                break;
            }
        }
        assert!(
            best.0 >= 0.60,
            "no qualifying ordinary county climb: {best:?}"
        );
        for shore in atlas.shore_sites() {
            for east in 0..16 {
                let p = Point::new(shore.water.x + east, shore.water.y);
                assert_eq!(height(&world, p, 0.0, 0.0), 0.0);
            }
        }
    }
}
