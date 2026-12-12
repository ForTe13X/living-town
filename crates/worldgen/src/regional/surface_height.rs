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
            FoundationKind::RetainingWall => None,
            FoundationKind::Slab | FoundationKind::SteppedSkirt => {
                let t = f64::from(dist) / f64::from(trans);
                let smooth = t * t * (3.0 - 2.0 * t);
                Some(
                    (f64::from(self.pad_cm) + f64::from(natural_cm - self.pad_cm) * smooth).round()
                        as i32,
                )
            }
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
    pub fn sample_cm(&self, point: Point, natural_cm: i32) -> Option<i32> {
        let hw = i32::from(self.half_width_m);
        let shoulder = hw + 3;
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
        if dist > f64::from(shoulder) {
            return None;
        }
        let road_cm =
            (f64::from(self.start_cm) + f64::from(self.end_cm - self.start_cm) * t).round() as i32;
        if dist <= f64::from(hw) {
            Some(road_cm)
        } else {
            let blend = ((dist - f64::from(hw)) / 3.0).clamp(0.0, 1.0);
            let smooth = blend * blend * (3.0 - 2.0 * blend);
            Some((f64::from(road_cm) + f64::from(natural_cm - road_cm) * smooth).round() as i32)
        }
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

struct TerrainCacheState {
    completed: LruCache<ChunkCoord, Option<Arc<TerrainSurface>>>,
    inflight_completed: FxHashMap<ChunkCoord, Arc<OnceLock<Option<Arc<TerrainSurface>>>>>,
    inputs: LruCache<ChunkCoord, Option<Arc<GradeInput>>>,
    inflight_inputs: FxHashMap<ChunkCoord, Arc<OnceLock<Option<Arc<GradeInput>>>>>,
    pads: LruCache<ChunkCoord, Arc<Vec<ParcelPad>>>,
    inflight_pads: FxHashMap<ChunkCoord, Arc<OnceLock<Arc<Vec<ParcelPad>>>>>,
}

impl Default for TerrainCacheState {
    fn default() -> Self {
        Self {
            completed: LruCache::new(RETAIN_CHUNKS),
            inflight_completed: FxHashMap::default(),
            inputs: LruCache::new(RETAIN_INPUTS),
            inflight_inputs: FxHashMap::default(),
            pads: LruCache::new(RETAIN_CHUNKS),
            inflight_pads: FxHashMap::default(),
        }
    }
}

#[derive(Default)]
pub(super) struct TerrainCache {
    state: Mutex<TerrainCacheState>,
    county: Mutex<county::Profiles>,
}

impl TerrainCache {
    fn parcel_pads(&self, world: &RegionalWorld, coord: ChunkCoord) -> Arc<Vec<ParcelPad>> {
        let slot = {
            let mut state = self.state.lock();
            if let Some(hit) = state.pads.get(&coord) {
                return Arc::clone(hit);
            }
            Arc::clone(state.inflight_pads.entry(coord).or_default())
        };
        let computed = Arc::clone(slot.get_or_init(|| Arc::new(world.parcel_pads_in_chunk(coord))));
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
        const MAX_PAD_TRANSITION_M: i32 = 5;
        let origin = coord.origin();
        // Collect all ParcelPads whose footprint or transition skirt can overlap `[-1..=TILE_SIDE]`.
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
        let mut chunk_pads: Vec<ParcelPad> = Vec::new();
        for cy in min_c.y..=max_c.y {
            for cx in min_c.x..=max_c.x {
                for pad in world
                    .terrain_surfaces
                    .parcel_pads(world, ChunkCoord::new(cx, cy))
                    .iter()
                {
                    if !chunk_pads
                        .iter()
                        .any(|existing| existing.building_id == pad.building_id)
                    {
                        chunk_pads.push(pad.clone());
                    }
                }
            }
        }
        let road_grades = world.road_corridor_grades_in_chunk(coord);

        // Sample absolute DEM heights on a `(TILE_SIDE + 2) x (TILE_SIDE + 2)` cell grid
        // spanning `[-1 ..= TILE_SIDE]`, then average the 4 bracketing cells at each half-metre
        // node `0..NODES` so adjacent chunks compute the exact same boundary values!
        const GRID: usize = TILE_SIDE + 2;
        let mut cell_cm = [[0i32; GRID]; GRID];
        let mut min_cm = i32::MAX;
        for (gz, row) in cell_cm.iter_mut().enumerate() {
            let wy = origin.y + gz as i32 - 1;
            for (gx, cell) in row.iter_mut().enumerate() {
                let wx = origin.x + gx as i32 - 1;
                let p = Point::new(wx, wy);
                let natural_cm = world.atlas.base_height_cm(p);
                let h =
                    Self::grade_point_v2(world, coord, p, natural_cm, &chunk_pads, &road_grades);
                *cell = h;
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
                let avg = (cell_cm[top as usize][left as usize]
                    + cell_cm[top as usize][right as usize]
                    + cell_cm[bot as usize][left as usize]
                    + cell_cm[bot as usize][right as usize])
                    / 4;
                (avg - base_cm).clamp(0, i32::from(u16::MAX)) as u16
            })
        });
        Self {
            heights_cm,
            county_grade: !road_grades.is_empty(),
            base_cm,
        }
    }

    fn grade_point_v2(
        world: &RegionalWorld,
        coord: ChunkCoord,
        point: Point,
        natural_cm: i32,
        pads: &[ParcelPad],
        local_grades: &[RoadCorridorGrade],
    ) -> i32 {
        let max_cm = world.atlas.dem_max_cm();
        if let Some(pad) = select_parcel_pad(pads.iter(), point)
            && let Some(graded) = pad.grade_height_cm(point, natural_cm)
        {
            return graded.clamp(0, max_cm);
        }
        if world.atlas.county_road(point)
            || world
                .stitched
                .as_ref()
                .is_some_and(|s| s.near_axis(point, 12))
        {
            let point_chunk = point.chunk();
            if point_chunk == coord {
                for g in local_grades {
                    if let Some(road_cm) = g.sample_cm(point, natural_cm) {
                        return road_cm.clamp(0, max_cm);
                    }
                }
            } else {
                for g in world.road_corridor_grades_in_chunk(point_chunk) {
                    if let Some(road_cm) = g.sample_cm(point, natural_cm) {
                        return road_cm.clamp(0, max_cm);
                    }
                }
            }
        }
        natural_cm.clamp(0, max_cm)
    }

    pub const fn has_county_grade(&self) -> bool {
        self.county_grade
    }

    pub const fn base_cm(&self) -> i32 {
        self.base_cm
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
        if let Some(pad) = self.parcel_pad_at(point)
            && let Some(graded) = pad.grade_height_cm(point, natural_cm)
        {
            return graded.clamp(0, max_cm);
        }
        // Only grade along road corridors when a county or trunk road passes near `point`.
        if self.atlas.county_road(point)
            || self
                .stitched
                .as_ref()
                .is_some_and(|s| s.near_axis(point, 12))
        {
            let coord = point.chunk();
            for g in self.road_corridor_grades_in_chunk(coord) {
                if let Some(road_cm) = g.sample_cm(point, natural_cm) {
                    return road_cm.clamp(0, max_cm);
                }
            }
        }
        natural_cm.clamp(0, max_cm)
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
                let pads = self
                    .terrain_surfaces
                    .parcel_pads(self, ChunkCoord::new(cx, cy));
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

    pub fn parcel_pads_in_chunk(&self, coord: ChunkCoord) -> Vec<ParcelPad> {
        if !self.features.pcg_v2 {
            return Vec::new();
        }
        self.buildings_in_chunk(coord)
            .into_iter()
            .map(|plan| self.build_parcel_pad(&plan))
            .collect()
    }

    fn build_parcel_pad(&self, plan: &crate::BuildingPlan) -> ParcelPad {
        let (min, max) = bounds(plan.tiles.iter().copied()).unwrap_or((plan.id, plan.id));
        let polygon = vec![min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)];
        let mut min_h = i32::MAX;
        let mut max_h = i32::MIN;
        let mut sum_h = 0i64;
        for corner in &polygon {
            let h = self.atlas.base_height_cm(*corner);
            min_h = min_h.min(h);
            max_h = max_h.max(h);
            sum_h += i64::from(h);
        }
        let door_h = self.atlas.base_height_cm(plan.door);
        let relief_cm = (max_h - min_h).max(0);
        let pad_cm = ((sum_h / 4) as i32 + door_h) / 2;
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

    /// Graded road corridors intersecting `coord` (trunk + county segments in `v300`).
    pub fn road_corridor_grades_in_chunk(&self, coord: ChunkCoord) -> Vec<RoadCorridorGrade> {
        if !self.features.pcg_v2 {
            return Vec::new();
        }
        let mut grades = Vec::new();
        for span in self.stitched_edge_spans_in_chunk(coord) {
            let start_cm = self.atlas.base_height_cm(span.start);
            let end_cm = self.atlas.base_height_cm(span.end);
            grades.push(RoadCorridorGrade {
                from: span.start,
                to: span.end,
                half_width_m: span.half_width.clamp(1, 16) as u8,
                start_cm,
                end_cm,
                max_grade_permille: 80,
            });
        }
        for seg in self.atlas.county_segments_in_chunk(coord) {
            let start_cm = self.atlas.base_height_cm(seg.from);
            let end_cm = self.atlas.base_height_cm(seg.to);
            grades.push(RoadCorridorGrade {
                from: seg.from,
                to: seg.to,
                half_width_m: crate::region::RoadClass::Local.half_width_metres() as u8,
                start_cm,
                end_cm,
                max_grade_permille: 90,
            });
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
