//! Per-chunk (`24x24 m`) generation-cached static obstacle & `0.5 m` SDF clearance engine.
//!
//! Consumes `worldgen::regional::nav_topology` (`StaticObstacle2D` building OBBs, curb-car OBBs,
//! street tree/lamp/bench circles, and `CrosswalkZone2D`) as a single shared source of truth
//! between `sandbox_world::nav` and `bevy_client`, with zero per-tick heap allocations once warm.

#![warn(clippy::unwrap_used)]

use super::lru::BoundedLru;
use super::parking::ParkingIndex;
use rustc_hash::FxHashSet;
use smallvec::SmallVec;
use std::sync::OnceLock;
use worldgen::{
    CHUNK_SIZE, ChunkCoord, Point,
    regional::{
        RegionalWorld,
        nav_topology::{
            CrosswalkZone2D, StaticObstacle2D, StaticObstacleKind, chunk_structures_with_pinned,
        },
    },
};

/// Maximum chunks retained in [`ChunkClearanceCache`] (`512` chunks, matching `NavGrid`).
pub const CLEARANCE_CHUNK_LRU_CAP: usize = 512;
/// Spatial resolution of the per-chunk 2D SDF grid (`0.5 m` per cell).
pub const CLEARANCE_CELL_M: f32 = 0.5;
/// Cells along each axis of a `24x24 m` chunk at `0.5 m` resolution (`48`).
pub const CLEARANCE_GRID_SIDE: usize = (CHUNK_SIZE as usize) * 2;
/// Total SDF samples per chunk (`48 * 48 = 2,304` bytes).
pub const CLEARANCE_GRID_LEN: usize = CLEARANCE_GRID_SIDE * CLEARANCE_GRID_SIDE;
/// Quantization scale (`50` units/m => `0.02 m` precision up to `5.10 m`).
pub const CLEARANCE_QUANT_SCALE: f32 = 50.0;
/// Maximum representable clearance (`5.10 m`).
pub const CLEARANCE_MAX_M: f32 = 255.0 / CLEARANCE_QUANT_SCALE;
/// Doorway threshold cutout radius so agents pass cleanly through connected building doors.
const DOORWAY_CUTOUT_RADIUS_M: f32 = 1.15;

/// Connected doorway portal extracted from a chunk's building OBBs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChunkDoorPortal {
    pub building_id: u64,
    pub door: Point,
    pub approach: Point,
    pub interior: Point,
    pub outward_dir: [f32; 2],
    pub connected: bool,
}

/// Cached per-chunk static obstacles, crosswalk zones, connected door portals, road tangents, and `0.5 m` SDF grid.
#[derive(Clone, Debug)]
pub struct ChunkClearanceData {
    pub coord: ChunkCoord,
    pub nav_epoch: u64,
    pinned: Option<Point>,
    pub obstacles: SmallVec<[StaticObstacle2D; 32]>,
    pub crosswalks: SmallVec<[CrosswalkZone2D; 8]>,
    pub door_portals: SmallVec<[ChunkDoorPortal; 12]>,
    road_segments: SmallVec<[[f32; 4]; 16]>,
    clearance: OnceLock<Box<[u8; CLEARANCE_GRID_LEN]>>,
}

impl ChunkClearanceData {
    /// Build a `ChunkClearanceData` entry directly from explicit obstacle/crosswalk/portal sets.
    pub fn build_from_parts(
        coord: ChunkCoord,
        nav_epoch: u64,
        obstacles: SmallVec<[StaticObstacle2D; 32]>,
        crosswalks: SmallVec<[CrosswalkZone2D; 8]>,
        door_portals: SmallVec<[ChunkDoorPortal; 12]>,
    ) -> Self {
        Self {
            coord,
            nav_epoch,
            pinned: None,
            obstacles,
            crosswalks,
            door_portals,
            road_segments: SmallVec::new(),
            clearance: OnceLock::new(),
        }
    }

    /// Materialize static obstacles, crosswalks, connected door portals, road tangents, and `0.5 m` SDF for `coord`.
    pub fn build_for_chunk(region: &RegionalWorld, coord: ChunkCoord, nav_epoch: u64) -> Self {
        Self::build_for_chunk_with_pinned(region, coord, nav_epoch, None)
    }

    /// Materialize static obstacles (including optional session-pinned legacy building `extra_kept_legacy`,
    /// kept legacy `BuildingPlan` walls, exterior cellar stairwells, and `PlacedVariantSite` shells),
    /// crosswalks, connected door portals, 3x3 road tangents, and `0.5 m` SDF for `coord`.
    pub fn build_for_chunk_with_pinned(
        region: &RegionalWorld,
        coord: ChunkCoord,
        nav_epoch: u64,
        extra_kept_legacy: Option<Point>,
    ) -> Self {
        Self::build_with_parking(
            region,
            coord,
            nav_epoch,
            extra_kept_legacy,
            &ParkingIndex::default(),
        )
    }

    fn build_with_parking(
        region: &RegionalWorld,
        coord: ChunkCoord,
        nav_epoch: u64,
        extra_kept_legacy: Option<Point>,
        parking: &ParkingIndex,
    ) -> Self {
        let mut raw_obs = chunk_structures_with_pinned(region, coord, extra_kept_legacy);
        raw_obs.extend(parking.car_obstacles(region, coord, extra_kept_legacy));
        let street = region.street_plan(coord, extra_kept_legacy);
        let mut obstacles: SmallVec<[StaticObstacle2D; 32]> =
            SmallVec::with_capacity(raw_obs.len());
        let mut door_portals: SmallVec<[ChunkDoorPortal; 12]> = SmallVec::new();

        for obs in raw_obs {
            if obs.kind == StaticObstacleKind::BuildingObb
                && let (Some(door), Some(approach)) = (obs.door_world, obs.approach_world)
            {
                let dx = (approach.x - door.x) as f32;
                let dy = (approach.y - door.y) as f32;
                let len = dx.hypot(dy);
                let outward_dir = if len > 1e-4 {
                    [dx / len, dy / len]
                } else {
                    [0.0, 1.0]
                };
                let interior = Point::new(
                    door.x - (approach.x - door.x),
                    door.y - (approach.y - door.y),
                );
                let connected = approach != door;
                if !door_portals
                    .iter()
                    .any(|p| p.building_id == obs.id || (p.door == door && p.approach == approach))
                {
                    door_portals.push(ChunkDoorPortal {
                        building_id: obs.id,
                        door,
                        approach,
                        interior,
                        outward_dir,
                        connected,
                    });
                }
            }
            obstacles.push(obs);
        }

        let crosswalks = SmallVec::from_slice(&street.crossings);

        let mut data =
            Self::build_from_parts(coord, nav_epoch, obstacles, crosswalks, door_portals);
        data.pinned = extra_kept_legacy;
        if region.features().non_grid_towns {
            let origin = coord.origin();
            let min_x = f64::from(origin.x) - 10.0;
            let max_x = f64::from(origin.x + CHUNK_SIZE) + 10.0;
            let min_z = f64::from(origin.y) - 10.0;
            let max_z = f64::from(origin.y + CHUNK_SIZE) + 10.0;
            let mut seen_edges: FxHashSet<usize> = FxHashSet::default();
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let nb = ChunkCoord::new(coord.x + dx, coord.y + dy);
                    for edge in region.non_grid_road_edges_in_chunk(nb) {
                        if !seen_edges.insert(edge.id) {
                            continue;
                        }
                        for seg in edge.points.windows(2) {
                            let sx0 = seg[0][0].min(seg[1][0]);
                            let sx1 = seg[0][0].max(seg[1][0]);
                            let sz0 = seg[0][1].min(seg[1][1]);
                            let sz1 = seg[0][1].max(seg[1][1]);
                            if sx1 < min_x || sx0 > max_x || sz1 < min_z || sz0 > max_z {
                                continue;
                            }
                            data.road_segments.push([
                                seg[0][0] as f32,
                                seg[0][1] as f32,
                                seg[1][0] as f32,
                                seg[1][1] as f32,
                            ]);
                        }
                    }
                }
            }
        }
        data
    }

    /// Nearest cached road-edge unit tangent within `max_dist_m` of `(wx, wz)` (zero allocations).
    #[inline]
    pub fn nearest_road_tangent(&self, wx: f32, wz: f32, max_dist_m: f32) -> Option<[f32; 2]> {
        let mut best_d2 = max_dist_m * max_dist_m;
        let mut best_tan: Option<[f32; 2]> = None;
        for &[ax, az, bx, bz] in &self.road_segments {
            let vx = bx - ax;
            let vz = bz - az;
            let l2 = vx * vx + vz * vz;
            if l2 < 1e-4 {
                continue;
            }
            let t = (((wx - ax) * vx + (wz - az) * vz) / l2).clamp(0.0, 1.0);
            let px = ax + vx * t;
            let pz = az + vz * t;
            let d2 = (wx - px) * (wx - px) + (wz - pz) * (wz - pz);
            if d2 <= best_d2 {
                best_d2 = d2;
                let inv_l = 1.0 / l2.sqrt();
                best_tan = Some([vx * inv_l, vz * inv_l]);
            }
        }
        best_tan
    }

    /// Build the quantized field once per chunk revision. Door portals, road
    /// directions and analytic collision resolution only need the obstacles.
    /// They never allocate or rasterize a field on a cache miss.
    pub fn clearance_half_m(&self) -> &[u8; CLEARANCE_GRID_LEN] {
        self.clearance.get_or_init(|| self.rasterize())
    }

    fn rasterize(&self) -> Box<[u8; CLEARANCE_GRID_LEN]> {
        let mut clearance_half_m = [255u8; CLEARANCE_GRID_LEN];
        let origin = self.coord.origin();
        let ox = f64::from(origin.x);
        let oz = f64::from(origin.y);

        if !self.obstacles.is_empty() {
            for iy in 0..CLEARANCE_GRID_SIDE {
                let wz = oz + (iy as f64 + 0.5) * f64::from(CLEARANCE_CELL_M);
                let row = iy * CLEARANCE_GRID_SIDE;
                for ix in 0..CLEARANCE_GRID_SIDE {
                    let wx = ox + (ix as f64 + 0.5) * f64::from(CLEARANCE_CELL_M);
                    let mut min_sdf = CLEARANCE_MAX_M;
                    for &obs in &self.obstacles {
                        if obs.kind == StaticObstacleKind::BuildingObb
                            && let Some(dw) = obs.door_world
                        {
                            let ddx = (wx - f64::from(dw.x)) as f32;
                            let ddz = (wz - f64::from(dw.y)) as f32;
                            if ddx * ddx + ddz * ddz
                                <= DOORWAY_CUTOUT_RADIUS_M * DOORWAY_CUTOUT_RADIUS_M
                            {
                                continue;
                            }
                        }
                        let d = obs.signed_distance(wx, wz) as f32;
                        if d < min_sdf {
                            min_sdf = d;
                            if min_sdf <= 0.0 {
                                min_sdf = 0.0;
                                break;
                            }
                        }
                    }
                    let q =
                        (min_sdf.clamp(0.0, CLEARANCE_MAX_M) * CLEARANCE_QUANT_SCALE).round() as u8;
                    clearance_half_m[row + ix] = q;
                }
            }
        }

        Box::new(clearance_half_m)
    }

    /// Sample quantized `0.5 m` SDF clearance in metres at world `(wx, wz)` inside this chunk.
    #[inline]
    pub fn sample_clearance_local(&self, wx: f32, wz: f32) -> f32 {
        let origin = self.coord.origin();
        let lx = ((wx - origin.x as f32) / CLEARANCE_CELL_M).floor() as isize;
        let lz = ((wz - origin.y as f32) / CLEARANCE_CELL_M).floor() as isize;
        let ix = lx.clamp(0, (CLEARANCE_GRID_SIDE - 1) as isize) as usize;
        let iz = lz.clamp(0, (CLEARANCE_GRID_SIDE - 1) as isize) as usize;
        f32::from(self.clearance_half_m()[iz * CLEARANCE_GRID_SIDE + ix]) / CLEARANCE_QUANT_SCALE
    }

    /// True if continuous world `(wx, wz)` falls inside any cached crosswalk zone in this chunk.
    #[inline]
    pub fn is_in_crosswalk(&self, wx: f32, wz: f32, pad_m: f32) -> bool {
        let fx = f64::from(wx);
        let fz = f64::from(wz);
        let fp = f64::from(pad_m);
        self.crosswalks.iter().any(|cw| cw.contains(fx, fz, fp))
    }

    /// Analytic post-ORCA pushout against all cached static OBBs and circular street fixtures.
    ///
    /// When `allow_building_id` matches a `BuildingObb`, that building is skipped so agents
    /// entering/exiting their target doorway are never ejected.
    #[inline]
    pub fn pushout_2d(
        &self,
        pos: [f32; 2],
        radius_m: f32,
        allow_building_id: Option<u64>,
    ) -> ([f32; 2], bool) {
        if self.obstacles.is_empty() {
            return (pos, false);
        }
        let mut cur = pos;
        let mut pushed = false;
        let r64 = f64::from(radius_m.max(0.05));
        for _pass in 0..2 {
            let mut moved_pass = false;
            for &obs in &self.obstacles {
                if obs.kind == StaticObstacleKind::BuildingObb && allow_building_id == Some(obs.id)
                {
                    continue;
                }
                if let Some([nx, nz]) = obs.pushout_2d(f64::from(cur[0]), f64::from(cur[1]), r64) {
                    cur = [nx as f32, nz as f32];
                    pushed = true;
                    moved_pass = true;
                }
            }
            if !moved_pass {
                break;
            }
        }
        (cur, pushed)
    }

    /// Locate a connected door portal matching tile `pt` (door, approach, or adjacent threshold).
    #[inline]
    pub fn nearest_door_portal(&self, pt: Point) -> Option<ChunkDoorPortal> {
        let mut best: Option<(u32, ChunkDoorPortal)> = None;
        for &portal in &self.door_portals {
            let d_door = pt.x.abs_diff(portal.door.x) + pt.y.abs_diff(portal.door.y);
            let d_app = pt.x.abs_diff(portal.approach.x) + pt.y.abs_diff(portal.approach.y);
            let d = d_door.min(d_app);
            if d <= 2 && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, portal));
            }
        }
        best.map(|(_, p)| p)
    }
}

/// Bounded O(1) LRU cache (`512` chunks) of generation-stamped per-chunk static obstacles & SDFs.
#[derive(Clone, Debug)]
pub struct ChunkClearanceCache {
    nav_epoch: u64,
    chunks: BoundedLru<ChunkCoord, ChunkClearanceData>,
    parking: ParkingIndex,
    pinned: Option<Point>,
}

impl Default for ChunkClearanceCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ChunkClearanceCache {
    pub fn new() -> Self {
        Self {
            nav_epoch: 1,
            chunks: BoundedLru::new(CLEARANCE_CHUNK_LRU_CAP),
            parking: ParkingIndex::default(),
            pinned: None,
        }
    }

    #[inline]
    pub fn nav_epoch(&self) -> u64 {
        self.nav_epoch
    }

    #[inline]
    pub fn bump_epoch(&mut self) -> u64 {
        self.nav_epoch = self.nav_epoch.saturating_add(1).max(1);
        self.nav_epoch
    }

    #[inline]
    pub fn set_epoch(&mut self, epoch: u64) {
        self.nav_epoch = epoch.max(1);
    }

    #[inline]
    pub fn clear(&mut self) {
        self.chunks.clear();
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.chunks.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    /// Apply one parking snapshot per simulation step. Only fields touched
    /// by changed cars and their neighboring chunks can become stale.
    pub fn set_parking(&mut self, parking: &ParkingIndex, pinned: Option<Point>) {
        self.parking.sync_cache(parking, &mut self.chunks);
        if self.pinned != pinned {
            self.pinned = pinned;
            self.clear();
        }
    }

    /// Insert a synthetic or prebuilt chunk clearance slice (useful for tests & local scenes).
    pub fn insert_custom(&mut self, coord: ChunkCoord, mut data: ChunkClearanceData) {
        data.coord = coord;
        data.nav_epoch = self.nav_epoch;
        self.chunks.insert(coord, data);
    }

    /// Read-only peek without mutating LRU recency.
    #[inline]
    pub fn peek(&self, coord: ChunkCoord) -> Option<&ChunkClearanceData> {
        let epoch = self.nav_epoch;
        self.chunks.peek(&coord).filter(|c| c.nav_epoch == epoch)
    }

    /// Fetch or lazily build the clearance data for `coord` with zero `.unwrap()`.
    pub fn get_or_build(
        &mut self,
        region: &RegionalWorld,
        coord: ChunkCoord,
    ) -> &ChunkClearanceData {
        self.get_or_build_with_pinned(region, coord, self.pinned)
    }

    /// Fetch or lazily build clearance data for `coord`, preserving an optional session-pinned
    /// legacy building `extra_kept_legacy` (such as `sku-shop`) from non-grid suppression.
    pub fn get_or_build_with_pinned(
        &mut self,
        region: &RegionalWorld,
        coord: ChunkCoord,
        extra_kept_legacy: Option<Point>,
    ) -> &ChunkClearanceData {
        let epoch = self.nav_epoch;
        self.chunks.get_or_replace_with(
            coord,
            |c| c.nav_epoch == epoch && c.pinned == extra_kept_legacy,
            || {
                ChunkClearanceData::build_with_parking(
                    region,
                    coord,
                    epoch,
                    extra_kept_legacy,
                    &self.parking,
                )
            },
        )
    }

    #[inline]
    fn chunk_for_world(wx: f32, wz: f32) -> ChunkCoord {
        Point::new(wx.floor() as i32, wz.floor() as i32).chunk()
    }

    /// Sample `0.5 m` SDF clearance in metres at continuous world `(wx, wz)`.
    #[inline]
    pub fn sample_clearance_m(&mut self, region: Option<&RegionalWorld>, wx: f32, wz: f32) -> f32 {
        let coord = Self::chunk_for_world(wx, wz);
        if let Some(reg) = region {
            self.get_or_build(reg, coord).sample_clearance_local(wx, wz)
        } else if let Some(data) = self.peek(coord) {
            data.sample_clearance_local(wx, wz)
        } else {
            CLEARANCE_MAX_M
        }
    }

    /// True if continuous world `(wx, wz)` lies on a `CrosswalkZone2D`.
    #[inline]
    pub fn is_in_crosswalk(&mut self, region: Option<&RegionalWorld>, wx: f32, wz: f32) -> bool {
        let coord = Self::chunk_for_world(wx, wz);
        if let Some(reg) = region {
            self.get_or_build(reg, coord).is_in_crosswalk(wx, wz, 0.25)
        } else if let Some(data) = self.peek(coord) {
            data.is_in_crosswalk(wx, wz, 0.25)
        } else {
            false
        }
    }

    /// True if integer tile `pt` sits on a `CrosswalkZone2D` (for `SIDEWALK_BASE_STEP_COST=2`).
    #[inline]
    pub fn is_crosswalk_tile(&mut self, region: Option<&RegionalWorld>, pt: Point) -> bool {
        self.is_in_crosswalk(region, pt.x as f32, pt.y as f32)
    }

    /// Analytic post-ORCA pushout against static building OBBs, curb-car OBBs, and street fixtures.
    pub fn pushout_static_2d(
        &mut self,
        region: Option<&RegionalWorld>,
        pos: [f32; 2],
        radius_m: f32,
        allow_building_id: Option<u64>,
    ) -> ([f32; 2], bool) {
        let coord = Self::chunk_for_world(pos[0], pos[1]);
        let (mut out, mut pushed) = if let Some(reg) = region {
            self.get_or_build(reg, coord)
                .pushout_2d(pos, radius_m, allow_building_id)
        } else if let Some(data) = self.peek(coord) {
            data.pushout_2d(pos, radius_m, allow_building_id)
        } else {
            (pos, false)
        };

        // Check neighbor chunk if within `2.5 m` of a chunk boundary so border OBBs/curb cars never clip.
        let origin = coord.origin();
        let lx = out[0] - origin.x as f32;
        let lz = out[1] - origin.y as f32;
        let margin = (radius_m + 2.5).min(6.0);
        let dx_nb = if lx < margin {
            -1
        } else if lx > CHUNK_SIZE as f32 - margin {
            1
        } else {
            0
        };
        let dz_nb = if lz < margin {
            -1
        } else if lz > CHUNK_SIZE as f32 - margin {
            1
        } else {
            0
        };
        if dx_nb != 0 || dz_nb != 0 {
            let candidates = [
                (dx_nb != 0).then_some(ChunkCoord::new(coord.x + dx_nb, coord.y)),
                (dz_nb != 0).then_some(ChunkCoord::new(coord.x, coord.y + dz_nb)),
                (dx_nb != 0 && dz_nb != 0)
                    .then_some(ChunkCoord::new(coord.x + dx_nb, coord.y + dz_nb)),
            ];
            for nb in candidates.into_iter().flatten() {
                let (next_pos, nb_pushed) = if let Some(reg) = region {
                    self.get_or_build(reg, nb)
                        .pushout_2d(out, radius_m, allow_building_id)
                } else if let Some(data) = self.peek(nb) {
                    data.pushout_2d(out, radius_m, allow_building_id)
                } else {
                    (out, false)
                };
                if nb_pushed {
                    out = next_pos;
                    pushed = true;
                }
            }
        }
        (out, pushed)
    }

    /// DDA clearance raycast verifying that every point along segment `a -> b` has `clearance >= min_clearance_m`.
    pub fn line_of_sight_clear(
        &mut self,
        region: Option<&RegionalWorld>,
        a: [f32; 2],
        b: [f32; 2],
        min_clearance_m: f32,
    ) -> bool {
        let dx = b[0] - a[0];
        let dz = b[1] - a[1];
        let dist = dx.hypot(dz);
        if dist <= 1e-4 {
            return self.sample_clearance_m(region, b[0], b[1]) >= min_clearance_m;
        }
        let steps = ((dist / 0.35).ceil() as usize).clamp(1, 256);
        let inv = 1.0 / steps as f32;
        for i in 1..=steps {
            let t = i as f32 * inv;
            let x = a[0] + dx * t;
            let z = a[1] + dz * t;
            if self.sample_clearance_m(region, x, z) < min_clearance_m {
                return false;
            }
        }
        true
    }

    /// Lookup nearest cached connected door portal around `pt`.
    pub fn nearest_door_portal(
        &mut self,
        region: Option<&RegionalWorld>,
        pt: Point,
    ) -> Option<ChunkDoorPortal> {
        let coord = pt.chunk();
        if let Some(reg) = region {
            self.get_or_build(reg, coord).nearest_door_portal(pt)
        } else {
            self.peek(coord).and_then(|d| d.nearest_door_portal(pt))
        }
    }

    /// Lookup nearest cached road-edge unit tangent within `max_dist_m` (zero per-tick allocs).
    #[inline]
    pub fn nearest_road_tangent(
        &mut self,
        region: Option<&RegionalWorld>,
        wx: f32,
        wz: f32,
        max_dist_m: f32,
    ) -> Option<[f32; 2]> {
        let coord = Self::chunk_for_world(wx, wz);
        if let Some(reg) = region {
            self.get_or_build(reg, coord)
                .nearest_road_tangent(wx, wz, max_dist_m)
        } else {
            self.peek(coord)
                .and_then(|d| d.nearest_road_tangent(wx, wz, max_dist_m))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::{
        RoadTier,
        regional::nav_topology::{CrosswalkZone2D, StaticObstacle2D, StaticObstacleShape2D},
    };

    fn sample_curb_car_obstacle(id: u64, cx: f64, cz: f64, angle_rad: f64) -> StaticObstacle2D {
        StaticObstacle2D {
            id,
            kind: StaticObstacleKind::CurbCarObb,
            shape: StaticObstacleShape2D::Obb {
                center: [cx, cz],
                half_extents: [2.30, 1.00],
                angle_rad,
            },
            door_world: None,
            approach_world: None,
        }
    }

    #[test]
    fn chunk_clearance_cache_pushes_out_of_rotated_obb_curb_car_and_tree_circle() {
        let coord = ChunkCoord::new(0, 0);
        let mut obstacles = SmallVec::new();
        // Rotated 4.6 x 2.0 m curb car at (10.0, 10.0), rotated 30 deg
        obstacles.push(sample_curb_car_obstacle(
            101,
            10.0,
            10.0,
            std::f64::consts::FRAC_PI_6,
        ));
        // Street tree pit circle at (16.0, 8.0), radius 0.55 m
        obstacles.push(StaticObstacle2D {
            id: 202,
            kind: StaticObstacleKind::StreetTreePit,
            shape: StaticObstacleShape2D::Circle {
                center: [16.0, 8.0],
                radius_m: 0.55,
            },
            door_world: None,
            approach_world: None,
        });
        // Crosswalk zone at (4.0, 12.0)
        let mut crosswalks = SmallVec::new();
        crosswalks.push(CrosswalkZone2D {
            id: 303,
            edge_id: 1,
            center: [4.0, 12.0],
            across_dir: [1.0, 0.0],
            along_dir: [0.0, 1.0],
            half_width_across_m: 3.5,
            half_depth_along_m: 1.8,
            road_tier: RoadTier::Collector,
        });

        let data = ChunkClearanceData::build_from_parts(
            coord,
            1,
            obstacles.clone(),
            crosswalks,
            SmallVec::new(),
        );
        let mut cache = ChunkClearanceCache::new();
        cache.insert_custom(coord, data);

        // Agent overlapping curb car is analytically pushed completely outside with >= 0.32 m radius.
        let (pushed_car, did_push_car) = cache.pushout_static_2d(None, [10.2, 10.1], 0.32, None);
        assert!(did_push_car, "agent inside curb car OBB must be pushed out");
        assert!(
            obstacles[0].signed_distance(f64::from(pushed_car[0]), f64::from(pushed_car[1]))
                >= 0.31,
            "post-pushout distance to curb car must satisfy agent radius"
        );

        // Agent overlapping tree pit circle is pushed outside radius 0.55 + 0.32 = 0.87 m.
        let (pushed_tree, did_push_tree) = cache.pushout_static_2d(None, [16.1, 8.0], 0.32, None);
        assert!(did_push_tree, "agent inside tree circle must be pushed out");
        let d_tree = (pushed_tree[0] - 16.0).hypot(pushed_tree[1] - 8.0);
        assert!(
            d_tree >= 0.86,
            "tree pushout distance expected >= 0.87 m, got {d_tree:.3}"
        );

        // Analytic collision queries leave the distance raster cold.
        assert!(
            cache
                .peek(coord)
                .expect("cached car")
                .clearance
                .get()
                .is_none()
        );
        assert_eq!(cache.sample_clearance_m(None, 10.2, 10.1), 0.0);
        assert!(
            cache
                .peek(coord)
                .expect("cached car")
                .clearance
                .get()
                .is_some()
        );

        // Line of sight straight through the curb car is blocked, while open lane beside it is clear.
        assert!(!cache.line_of_sight_clear(None, [6.0, 10.0], [14.0, 10.0], 0.45));
        assert!(cache.line_of_sight_clear(None, [2.0, 3.0], [20.0, 3.0], 0.45));

        // Crosswalk query detects pedestrian inside crosswalk zone.
        assert!(cache.is_in_crosswalk(None, 4.0, 12.0));
        assert!(!cache.is_in_crosswalk(None, 20.0, 20.0));
    }

    #[test]
    fn building_obb_pushout_respects_allow_building_id_for_target_entry() {
        let coord = ChunkCoord::new(0, 0);
        let bldg = StaticObstacle2D {
            id: 777,
            kind: StaticObstacleKind::BuildingObb,
            shape: StaticObstacleShape2D::Obb {
                center: [12.0, 12.0],
                half_extents: [4.0, 3.0],
                angle_rad: 0.0,
            },
            door_world: Some(Point::new(12, 9)),
            approach_world: Some(Point::new(12, 8)),
        };
        let mut obstacles = SmallVec::new();
        obstacles.push(bldg);
        let data = ChunkClearanceData::build_from_parts(
            coord,
            1,
            obstacles,
            SmallVec::new(),
            SmallVec::new(),
        );
        let mut cache = ChunkClearanceCache::new();
        cache.insert_custom(coord, data);

        // Passer-by (allow_building_id = None) is ejected from building interior.
        let (out_passer, pushed_passer) = cache.pushout_static_2d(None, [12.0, 10.0], 0.32, None);
        assert!(pushed_passer);
        assert!(bldg.signed_distance(f64::from(out_passer[0]), f64::from(out_passer[1])) >= 0.31);

        // Resident targeting building 777 is permitted inside without ejection.
        let (out_res, pushed_res) = cache.pushout_static_2d(None, [12.0, 10.0], 0.32, Some(777));
        assert!(!pushed_res);
        assert_eq!(out_res, [12.0, 10.0]);
    }

    #[test]
    fn cellar_stairwell_obb_pushes_pedestrians_out_while_split_legacy_doorway_stays_clear() {
        let coord = ChunkCoord::new(0, 0);
        let door = Point::new(10, 14);
        let approach = Point::new(10, 15);
        let mut obstacles = SmallVec::new();
        // Split south wall of a kept legacy shop (`x = 6..=9` and `x = 11..=14`, open portal at `x = 10`).
        obstacles.push(StaticObstacle2D {
            id: 5001,
            kind: StaticObstacleKind::BuildingObb,
            shape: StaticObstacleShape2D::Obb {
                center: [7.5, 14.0],
                half_extents: [2.0, 0.5],
                angle_rad: 0.0,
            },
            door_world: Some(door),
            approach_world: Some(approach),
        });
        obstacles.push(StaticObstacle2D {
            id: 5002,
            kind: StaticObstacleKind::BuildingObb,
            shape: StaticObstacleShape2D::Obb {
                center: [12.5, 14.0],
                half_extents: [2.0, 0.5],
                angle_rad: 0.0,
            },
            door_world: Some(door),
            approach_world: Some(approach),
        });
        // Exterior cellar stairwell OBB beside the west wall.
        let stairwell = StaticObstacle2D {
            id: 9001,
            kind: StaticObstacleKind::CellarStairwellObb,
            shape: StaticObstacleShape2D::Obb {
                center: [4.0, 10.0],
                half_extents: [0.5, 2.0],
                angle_rad: 0.0,
            },
            door_world: None,
            approach_world: None,
        };
        obstacles.push(stairwell);

        let data = ChunkClearanceData::build_from_parts(
            coord,
            1,
            obstacles,
            SmallVec::new(),
            SmallVec::new(),
        );
        let mut cache = ChunkClearanceCache::new();
        cache.insert_custom(coord, data);

        // Passerby clipping the cellar stairwell is pushed completely outside.
        let (out_cellar, pushed_cellar) = cache.pushout_static_2d(None, [4.1, 10.0], 0.32, None);
        assert!(
            pushed_cellar,
            "pedestrian overlapping cellar stairwell must be pushed out"
        );
        assert!(
            stairwell.signed_distance(f64::from(out_cellar[0]), f64::from(out_cellar[1])) >= 0.31
        );

        // Passerby clipping the solid legacy wall strip is pushed outside.
        let (_, pushed_wall) = cache.pushout_static_2d(None, [7.5, 14.2], 0.32, None);
        assert!(
            pushed_wall,
            "pedestrian clipping legacy wall must be pushed out"
        );

        // Shopper walking cleanly through the open doorway portal (`x = 10.0`) is NOT ejected.
        let (out_door, pushed_door) = cache.pushout_static_2d(None, [10.0, 14.0], 0.32, None);
        assert!(!pushed_door, "open doorway portal must remain passable");
        assert_eq!(out_door, [10.0, 14.0]);
    }
}
