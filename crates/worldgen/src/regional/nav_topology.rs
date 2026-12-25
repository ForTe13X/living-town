//! Shared deterministic non-grid street topology & static 2D obstacle queries.
//!
//! Single source of truth consumed identically by `sandbox_world::nav` (clearance, routing,
//! continuous ORCA/HRVO obstacle pushout, and crosswalk yield) and `bevy_client::assembly_view`
//! (curb vehicles, street trees, lamps, park benches, litter bins, and crosswalk markings).

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::f64::consts::{FRAC_PI_2, PI};

use rustc_hash::FxHashSet;

use crate::{
    BuildingPlan, CHUNK_SIZE, ChunkCoord, Point, geom::CARDINAL, sample, storeys::FloorCellKind,
};

use super::{
    NonGridBuilding, NonGridRoadEdge, OrientedBox, ParcelUse, RegionalWorld, RigidInteriorFrame,
    RoadTier, RotatedInteriorPortal,
};

const CURB_CAR_SALT: u64 = 0x5041_524b_4e47_3031;

/// Unified non-grid carriageway datum offset above `TerrainSurface` (`+0.02 m`), shared 1:1
/// between chunk road rendering (`bevy_client`) and `CrowdGroundingScratch` (`sandbox_world`).
pub const NON_GRID_ROAD_SURFACE_OFFSET_M: f32 = 0.02;
/// Unified non-grid sidewalk & plaza datum offset above `TerrainSurface` (`+0.10 m`), shared 1:1
/// between chunk sidewalk/plaza rendering (`bevy_client`) and `CrowdGroundingScratch` (`sandbox_world`).
pub const NON_GRID_SIDEWALK_SURFACE_OFFSET_M: f32 = 0.10;

/// Semantic category of a deterministic 2D static navigation obstacle.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum StaticObstacleKind {
    BuildingObb,
    CurbCarObb,
    StreetTreePit,
    StreetLamp,
    ParkBench,
    LitterBin,
    CellarStairwellObb,
}

/// Analytic 2D obstacle primitive in world `(x, z)` metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StaticObstacleShape2D {
    /// Oriented bounding box in world `(x, z)` metres (`angle_rad` aligns local `+X` with `(cos, sin)`).
    Obb {
        center: [f64; 2],
        half_extents: [f64; 2],
        angle_rad: f64,
    },
    /// Circular obstacle in world `(x, z)` metres.
    Circle { center: [f64; 2], radius_m: f64 },
}

/// Deterministic 2D static obstacle shared by navigation clearance and continuous avoidance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StaticObstacle2D {
    pub id: u64,
    pub kind: StaticObstacleKind,
    pub shape: StaticObstacleShape2D,
    /// Building threshold tile when `kind == StaticObstacleKind::BuildingObb`, allowing doorway cutouts.
    pub door_world: Option<Point>,
    /// Building exterior approach tile when `kind == StaticObstacleKind::BuildingObb`.
    pub approach_world: Option<Point>,
}

impl StaticObstacle2D {
    /// Exact 2D signed distance (`< 0` inside, `0` on boundary, `> 0` outside) in metres.
    #[inline]
    pub fn signed_distance(self, wx: f64, wz: f64) -> f64 {
        match self.shape {
            StaticObstacleShape2D::Obb {
                center,
                half_extents,
                angle_rad,
            } => {
                let dx = wx - center[0];
                let dz = wz - center[1];
                let (s, c) = angle_rad.sin_cos();
                let lx = dx * c + dz * s;
                let lz = -dx * s + dz * c;
                let qx = lx.abs() - half_extents[0];
                let qz = lz.abs() - half_extents[1];
                let outside = qx.max(0.0).hypot(qz.max(0.0));
                let inside = qx.max(qz).min(0.0);
                outside + inside
            }
            StaticObstacleShape2D::Circle { center, radius_m } => {
                (wx - center[0]).hypot(wz - center[1]) - radius_m
            }
        }
    }

    /// True if `(wx, wz)` lies inside or within `pad_m` of this static obstacle.
    #[inline]
    pub fn contains_padded(self, wx: f64, wz: f64, pad_m: f64) -> bool {
        self.signed_distance(wx, wz) <= pad_m
    }

    /// Analytic minimum-displacement pushout placing an agent of `agent_radius_m` cleanly outside
    /// this obstacle (`+0.02 m` margin), or `None` if already clear.
    pub fn pushout_2d(self, wx: f64, wz: f64, agent_radius_m: f64) -> Option<[f64; 2]> {
        let target = agent_radius_m.max(0.0) + 0.02;
        match self.shape {
            StaticObstacleShape2D::Obb {
                center,
                half_extents,
                angle_rad,
            } => {
                let dx = wx - center[0];
                let dz = wz - center[1];
                let (s, c) = angle_rad.sin_cos();
                let lx = dx * c + dz * s;
                let lz = -dx * s + dz * c;
                let hx = half_extents[0];
                let hz = half_extents[1];
                let qx = lx.abs() - hx;
                let qz = lz.abs() - hz;
                let outside = qx.max(0.0).hypot(qz.max(0.0));
                let sdf = outside + qx.max(qz).min(0.0);
                if sdf >= target {
                    return None;
                }
                let (nlx, nlz) = if outside > 1e-6 {
                    let clx = lx.clamp(-hx, hx);
                    let clz = lz.clamp(-hz, hz);
                    let vx = (lx - clx) / outside;
                    let vz = (lz - clz) / outside;
                    (clx + vx * target, clz + vz * target)
                } else if qx >= qz {
                    let sign = if lx >= 0.0 { 1.0 } else { -1.0 };
                    (sign * (hx + target), lz)
                } else {
                    let sign = if lz >= 0.0 { 1.0 } else { -1.0 };
                    (lx, sign * (hz + target))
                };
                Some([center[0] + nlx * c - nlz * s, center[1] + nlx * s + nlz * c])
            }
            StaticObstacleShape2D::Circle { center, radius_m } => {
                let dx = wx - center[0];
                let dz = wz - center[1];
                let d = dx.hypot(dz);
                let min_d = radius_m + target;
                if d >= min_d {
                    return None;
                }
                if d > 1e-6 {
                    Some([center[0] + dx / d * min_d, center[1] + dz / d * min_d])
                } else {
                    Some([center[0] + min_d, center[1]])
                }
            }
        }
    }

    #[inline]
    fn overlaps_aabb(self, min_x: f64, min_z: f64, max_x: f64, max_z: f64) -> bool {
        match self.shape {
            StaticObstacleShape2D::Obb {
                center,
                half_extents,
                ..
            } => {
                let r = half_extents[0].hypot(half_extents[1]);
                center[0] + r >= min_x
                    && center[0] - r <= max_x
                    && center[1] + r >= min_z
                    && center[1] - r <= max_z
            }
            StaticObstacleShape2D::Circle { center, radius_m } => {
                center[0] + radius_m >= min_x
                    && center[0] - radius_m <= max_x
                    && center[1] + radius_m >= min_z
                    && center[1] - radius_m <= max_z
            }
        }
    }
}

/// Deterministic zebra crosswalk zone anchored to `ConjunctionHub2D` intersection mouths and
/// long arterial/collector road segments.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrosswalkZone2D {
    pub id: u64,
    pub edge_id: usize,
    pub center: [f64; 2],
    /// Unit vector across the roadway (pedestrian crossing direction).
    pub across_dir: [f64; 2],
    /// Unit vector along the roadway centerline (vehicle traffic direction).
    pub along_dir: [f64; 2],
    /// Half-width across the carriageway (`~hw`).
    pub half_width_across_m: f64,
    /// Half-depth along the carriageway (`~1.25 m` zebra band).
    pub half_depth_along_m: f64,
    pub road_tier: RoadTier,
}

impl CrosswalkZone2D {
    /// True if world coordinate `(wx, wz)` falls inside the crosswalk zone (expanded by `pad_m`).
    #[inline]
    pub fn contains(self, wx: f64, wz: f64, pad_m: f64) -> bool {
        let dx = wx - self.center[0];
        let dz = wz - self.center[1];
        let u = dx * self.across_dir[0] + dz * self.across_dir[1];
        let v = dx * self.along_dir[0] + dz * self.along_dir[1];
        u.abs() <= self.half_width_across_m + pad_m && v.abs() <= self.half_depth_along_m + pad_m
    }

    #[inline]
    fn overlaps_aabb(self, min_x: f64, min_z: f64, max_x: f64, max_z: f64) -> bool {
        let r = self.half_width_across_m.hypot(self.half_depth_along_m);
        self.center[0] + r >= min_x
            && self.center[0] - r <= max_x
            && self.center[1] + r >= min_z
            && self.center[1] - r <= max_z
    }
}

/// Deterministic parked curb-car slot along a non-grid street edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurbCarSlot2D {
    pub id: u64,
    pub edge_id: usize,
    pub cell: Point,
    pub center: [f64; 2],
    /// Unit forward vector `[fx, fz]` along the parked lane.
    pub forward: [f64; 2],
    /// Vehicle half-extents `[half_length_m, half_width_m]` (`[2.30, 1.00]`).
    pub half_extents: [f64; 2],
    /// Heading angle in radians (`forward[1].atan2(forward[0]) + yaw_jitter`).
    pub angle_rad: f64,
    pub yaw_jitter: f32,
    /// `0 = sedan`, `1 = cargo van`, `2 = wagon`, `3 = compact`.
    pub model_variant: u8,
    /// Paint palette index in `0..6`.
    pub paint_idx: u8,
}

impl CurbCarSlot2D {
    #[inline]
    pub fn obb(self) -> OrientedBox {
        OrientedBox {
            center: self.center,
            half_extents: self.half_extents,
            angle_rad: self.angle_rad,
        }
    }

    pub const fn label(self) -> &'static str {
        match self.model_variant {
            0 => "Parked street sedan",
            1 => "Parked street cargo van",
            2 => "Parked street wagon",
            _ => "Parked street compact",
        }
    }
}

/// Street-side and courtyard furniture obstacle category.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum StreetFixtureKind2D {
    TreePit,
    StreetLamp,
    ParkBench,
    LitterBin,
}

/// Deterministic street tree-pit, lamp post, park bench, or litter bin obstacle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreetFixture2D {
    pub id: u64,
    pub kind: StreetFixtureKind2D,
    pub center: [f64; 2],
    pub radius_m: f64,
    pub yaw_rad: f32,
    pub variant: u8,
}

/// Deterministic `NonGridRoadEdge` junction hub (`>= 2` incident edges or polyline bend).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConjunctionHub2D {
    pub center: [f64; 2],
    pub max_hw_m: f32,
    pub max_walk_w_m: f32,
    pub is_alley_only: bool,
    pub edge_count: u16,
}

struct HubCluster {
    wx: f64,
    wz: f64,
    max_hw: f32,
    max_walk_w: f32,
    is_alley_only: bool,
    edge_ids: Vec<usize>,
    touches: usize,
}

#[derive(Clone, Copy)]
struct RoadSeg {
    edge_id: usize,
    a: [f64; 2],
    b: [f64; 2],
    hw: f64,
}

struct ChunkNeighborhood {
    edges: Vec<NonGridRoadEdge>,
    segs: Vec<RoadSeg>,
    hubs: Vec<HubCluster>,
    buildings: Vec<NonGridBuilding>,
}

fn collect_neighborhood(
    world: &RegionalWorld,
    coord: ChunkCoord,
    hub_pad_m: f64,
) -> ChunkNeighborhood {
    let origin = coord.origin();
    let ox = f64::from(origin.x);
    let oz = f64::from(origin.y);
    let min_x = ox - hub_pad_m;
    let max_x = ox + f64::from(CHUNK_SIZE) + hub_pad_m;
    let min_z = oz - hub_pad_m;
    let max_z = oz + f64::from(CHUNK_SIZE) + hub_pad_m;

    let mut seen_edge_ids = FxHashSet::default();
    let mut edges: Vec<NonGridRoadEdge> = Vec::new();
    let mut buildings: Vec<NonGridBuilding> = Vec::new();
    let mut seen_bldg_ids = FxHashSet::default();

    for dy in -1..=1 {
        for dx in -1..=1 {
            let nb = ChunkCoord::new(coord.x + dx, coord.y + dy);
            for edge in world.non_grid_road_edges_iter_in_chunk(nb) {
                if seen_edge_ids.insert(edge.id) {
                    edges.push(edge.clone());
                }
            }
            for b in world.non_grid_buildings_in_chunk(nb) {
                if b.use_kind != ParcelUse::PocketPark && seen_bldg_ids.insert(b.id) {
                    buildings.push(b);
                }
            }
        }
    }
    edges.sort_unstable_by_key(|e| e.id);
    buildings.sort_unstable_by_key(|b| b.id);

    let mut segs: Vec<RoadSeg> = Vec::new();
    let mut hubs: Vec<HubCluster> = Vec::new();
    for edge in &edges {
        let hw_f32 = edge.tier.half_width_m();
        let hw = f64::from(hw_f32);
        let is_alley = edge.tier == RoadTier::Alley;
        let walk_w = if is_alley {
            0.0
        } else {
            super::non_grid_town::road_tier_walk_width_m(edge.tier) as f32
        };
        for (pi, pt) in edge.points.iter().enumerate() {
            let touches_extra = if pi > 0 && pi + 1 < edge.points.len() {
                2
            } else {
                1
            };
            for _ in 0..touches_extra {
                let (wx, wz) = (pt[0], pt[1]);
                if wx < min_x || wx > max_x || wz < min_z || wz > max_z {
                    continue;
                }
                if let Some(n) = hubs
                    .iter_mut()
                    .find(|n| (n.wx - wx).hypot(n.wz - wz) <= 2.35)
                {
                    let w = n.touches as f64;
                    n.wx = (n.wx * w + wx) / (w + 1.0);
                    n.wz = (n.wz * w + wz) / (w + 1.0);
                    n.max_hw = n.max_hw.max(hw_f32);
                    n.max_walk_w = n.max_walk_w.max(walk_w);
                    n.is_alley_only &= is_alley;
                    if !n.edge_ids.contains(&edge.id) {
                        n.edge_ids.push(edge.id);
                    }
                    n.touches += 1;
                } else {
                    hubs.push(HubCluster {
                        wx,
                        wz,
                        max_hw: hw_f32,
                        max_walk_w: walk_w,
                        is_alley_only: is_alley,
                        edge_ids: vec![edge.id],
                        touches: 1,
                    });
                }
            }
        }
        for w in edge.points.windows(2) {
            segs.push(RoadSeg {
                edge_id: edge.id,
                a: w[0],
                b: w[1],
                hw,
            });
        }
    }

    ChunkNeighborhood {
        edges,
        segs,
        hubs,
        buildings,
    }
}

#[inline]
fn inside_other_road(segs: &[RoadSeg], self_edge_id: usize, wx: f64, wz: f64, pad: f64) -> bool {
    segs.iter().any(|s| {
        if s.edge_id == self_edge_id {
            return false;
        }
        let vx = s.b[0] - s.a[0];
        let vz = s.b[1] - s.a[1];
        let l2 = vx * vx + vz * vz;
        let t = if l2 > 1e-6 {
            (((wx - s.a[0]) * vx + (wz - s.a[1]) * vz) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dx = wx - (s.a[0] + vx * t);
        let dz = wz - (s.a[1] + vz * t);
        let lim = s.hw + pad;
        dx * dx + dz * dz < lim * lim
    })
}

#[inline]
fn hits_any_road(segs: &[RoadSeg], wx: f64, wz: f64, pad: f64) -> bool {
    inside_other_road(segs, usize::MAX, wx, wz, pad)
}

#[inline]
fn hits_any_building(buildings: &[NonGridBuilding], wx: f64, wz: f64, pad: f64) -> bool {
    buildings.iter().any(|b| b.contains_padded(wx, wz, pad))
}

#[inline]
fn near_building_door_or_approach(
    buildings: &[NonGridBuilding],
    wx: f64,
    wz: f64,
    radius_m: f64,
) -> bool {
    let r2 = radius_m * radius_m;
    buildings.iter().any(|b| {
        let ddx = wx - (f64::from(b.door_world.x) + 0.5);
        let ddz = wz - (f64::from(b.door_world.y) + 0.5);
        if ddx * ddx + ddz * ddz < r2 {
            return true;
        }
        let adx = wx - (f64::from(b.approach_world.x) + 0.5);
        let adz = wz - (f64::from(b.approach_world.y) + 0.5);
        adx * adx + adz * adz < r2
    })
}

fn sample_polyline_at(points: &[[f64; 2]], target: f64) -> Option<(f64, f64, f64, f64)> {
    let mut acc = 0.0_f64;
    for w in points.windows(2) {
        let dx = w[1][0] - w[0][0];
        let dz = w[1][1] - w[0][1];
        let sl = dx.hypot(dz);
        if sl < 1e-4 {
            continue;
        }
        if acc + sl >= target {
            let u = (target - acc) / sl;
            return Some((w[0][0] + dx * u, w[0][1] + dz * u, dx / sl, dz / sl));
        }
        acc += sl;
    }
    None
}

#[inline]
fn polyline_length(points: &[[f64; 2]]) -> f64 {
    points
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum()
}

#[inline]
fn point_chunk_floor(wx: f64, wz: f64) -> ChunkCoord {
    Point::new(wx.floor() as i32, wz.floor() as i32).chunk()
}

/// Deterministic `NonGridRoadEdge` junction hubs owned by `coord`.
pub fn non_grid_conjunction_hubs_in_chunk(
    world: &RegionalWorld,
    coord: ChunkCoord,
) -> Vec<ConjunctionHub2D> {
    if !world.features.non_grid_towns {
        return Vec::new();
    }
    let nb = collect_neighborhood(world, coord, 14.0);
    nb.hubs
        .into_iter()
        .filter(|h| {
            (h.edge_ids.len() >= 2 || h.touches >= 2) && point_chunk_floor(h.wx, h.wz) == coord
        })
        .map(|h| ConjunctionHub2D {
            center: [h.wx, h.wz],
            max_hw_m: h.max_hw,
            max_walk_w_m: h.max_walk_w,
            is_alley_only: h.is_alley_only,
            edge_count: h.edge_ids.len().min(usize::from(u16::MAX)) as u16,
        })
        .collect()
}

/// Deterministic zebra crosswalk zones overlapping `coord` (anchored to junction mouths across
/// `Arterial | Collector | Local` plus long arterial/collector road ends).
pub fn non_grid_crosswalks_in_chunk(
    world: &RegionalWorld,
    coord: ChunkCoord,
) -> Vec<CrosswalkZone2D> {
    if !world.features.non_grid_towns {
        return Vec::new();
    }
    let nb = collect_neighborhood(world, coord, 20.0);
    let origin = coord.origin();
    let min_x = f64::from(origin.x) - 0.5;
    let min_z = f64::from(origin.y) - 0.5;
    let max_x = f64::from(origin.x + CHUNK_SIZE) + 0.5;
    let max_z = f64::from(origin.y + CHUNK_SIZE) + 0.5;

    let mut out: Vec<CrosswalkZone2D> = Vec::new();

    // 1. Junction-mouth crosswalks for every non-alley road edge touching a `>= 2`-edge hub.
    for edge in &nb.edges {
        if edge.tier == RoadTier::Alley || edge.points.len() < 2 {
            continue;
        }
        let total_len = polyline_length(&edge.points);
        if total_len < 9.5 {
            continue;
        }
        let hw = f64::from(edge.tier.half_width_m());
        let Some(&p_start) = edge.points.first() else {
            continue;
        };
        let Some(&p_end) = edge.points.last() else {
            continue;
        };

        for (end_idx, endpoint) in [(0usize, p_start), (1usize, p_end)] {
            let matching_hub = nb.hubs.iter().find(|h| {
                !h.is_alley_only
                    && h.edge_ids.len() >= 2
                    && (h.wx - endpoint[0]).hypot(h.wz - endpoint[1]) <= 3.0
            });
            let Some(hub) = matching_hub else {
                continue;
            };
            let setback = (f64::from(hub.max_hw) + 1.85).min(total_len * 0.42);
            let sample_dist = if end_idx == 0 {
                setback
            } else {
                total_len - setback
            };
            let Some((cx, cz, tx, tz)) = sample_polyline_at(&edge.points, sample_dist) else {
                continue;
            };
            if inside_other_road(&nb.segs, edge.id, cx, cz, 0.55) {
                continue;
            }
            if out
                .iter()
                .any(|existing| (existing.center[0] - cx).hypot(existing.center[1] - cz) < 3.6)
            {
                continue;
            }
            let zone = CrosswalkZone2D {
                id: ((edge.id as u64) << 8) | (end_idx as u64 + 1),
                edge_id: edge.id,
                center: [cx, cz],
                across_dir: [tz, -tx],
                along_dir: [tx, tz],
                half_width_across_m: (hw * 0.94).max(2.0),
                half_depth_along_m: 1.25,
                road_tier: edge.tier,
            };
            if zone.overlaps_aabb(min_x, min_z, max_x, max_z) {
                out.push(zone);
            }
        }

        // 2. Mid-corridor crosswalk on long Arterial/Collector runs (`>= 44 m`).
        if matches!(edge.tier, RoadTier::Arterial | RoadTier::Collector)
            && total_len >= 44.0
            && let Some((cx, cz, tx, tz)) = sample_polyline_at(&edge.points, total_len * 0.5)
            && !inside_other_road(&nb.segs, edge.id, cx, cz, 0.8)
            && !out
                .iter()
                .any(|existing| (existing.center[0] - cx).hypot(existing.center[1] - cz) < 8.0)
        {
            let zone = CrosswalkZone2D {
                id: ((edge.id as u64) << 8) | 3,
                edge_id: edge.id,
                center: [cx, cz],
                across_dir: [tz, -tx],
                along_dir: [tx, tz],
                half_width_across_m: (hw * 0.94).max(2.5),
                half_depth_along_m: 1.25,
                road_tier: edge.tier,
            };
            if zone.overlaps_aabb(min_x, min_z, max_x, max_z) {
                out.push(zone);
            }
        }
    }

    out.sort_unstable_by_key(|cw| cw.id);
    out
}

/// Deterministic parked curb-car slots owned by `coord` (`slot.cell.chunk() == coord`).
///
/// Uses `lane_off = (hw - 1.15).max(1.25)` (or `(hw - 2.30).max(3.55)` on bike-lane arterials),
/// clearing non-grid building doors/approaches (`3.0 m`), conjunction crosswalk mouths
/// (`max_hw + 4.5 m`), cross-roads (`1.35 m`), building OBBs (`1.05 m`), and neighboring cars (`5.8 m`).
pub fn non_grid_curb_car_slots_in_chunk(
    world: &RegionalWorld,
    coord: ChunkCoord,
) -> Vec<CurbCarSlot2D> {
    if !world.features.non_grid_towns {
        return Vec::new();
    }
    let nb = collect_neighborhood(world, coord, 18.0);
    let seed = world.seed();
    let mut placed: Vec<[f64; 2]> = Vec::new();
    let mut slots: Vec<CurbCarSlot2D> = Vec::new();

    for edge in &nb.edges {
        if edge.tier == RoadTier::Alley || edge.points.len() < 2 {
            continue;
        }
        let hw = f64::from(edge.tier.half_width_m());
        if hw < 2.65 || (edge.has_bike_lane && hw < 5.6) {
            continue;
        }
        let lane_off = if edge.has_bike_lane {
            (hw - 2.30).max(3.55)
        } else {
            (hw - 1.15).max(1.25)
        };
        let total_len = polyline_length(&edge.points);
        let end_clear =
            if matches!(edge.tier, RoadTier::Arterial | RoadTier::Collector) && total_len >= 16.0 {
                7.8_f64
            } else {
                6.4_f64
            };
        if total_len < end_clear * 2.0 + 1.5 {
            continue;
        }

        let mut dist = end_clear;
        let mut slot_i = 0usize;
        while dist < total_len - end_clear {
            if let Some((bx, bz, tx, tz)) = sample_polyline_at(&edge.points, dist) {
                let nx = tz;
                let nz = -tx;
                for (si, side) in [-1.0_f64, 1.0].into_iter().enumerate() {
                    let h = sample(
                        seed,
                        CURB_CAR_SALT ^ (edge.id as u64).wrapping_mul(31),
                        slot_i as i32,
                        si as i32,
                    );
                    if (h % 100) >= 66 {
                        continue;
                    }
                    let lat_j = (((h >> 8) & 0xff) as f64 / 255.0 - 0.5) * 0.10;
                    let wx = bx + nx * (side * lane_off + lat_j);
                    let wz = bz + nz * (side * lane_off + lat_j);
                    let cell = Point::new(wx.round() as i32, wz.round() as i32);
                    if cell.chunk() != coord {
                        continue;
                    }

                    let hits_cross_road = [-2.35_f64, 0.0, 2.35].into_iter().any(|s| {
                        inside_other_road(&nb.segs, edge.id, wx + tx * s, wz + tz * s, 1.35)
                    });
                    if hits_cross_road {
                        continue;
                    }

                    let hits_crosswalk_mouth = nb.hubs.iter().any(|hub| {
                        if hub.edge_ids.len() < 2 || hub.is_alley_only {
                            return false;
                        }
                        let clear = f64::from(hub.max_hw) + 4.5;
                        let clear2 = clear * clear;
                        [-2.2_f64, 0.0, 2.2].into_iter().any(|s| {
                            let dx = (wx + tx * s) - hub.wx;
                            let dz = (wz + tz * s) - hub.wz;
                            dx * dx + dz * dz < clear2
                        })
                    });
                    if hits_crosswalk_mouth {
                        continue;
                    }

                    let hits_door = [-2.1_f64, 0.0, 2.1].into_iter().any(|s| {
                        near_building_door_or_approach(&nb.buildings, wx + tx * s, wz + tz * s, 3.0)
                    });
                    if hits_door {
                        continue;
                    }

                    let hits_legacy = [-2.0_f64, 0.0, 2.0].into_iter().any(|s| {
                        let p =
                            Point::new((wx + tx * s).round() as i32, (wz + tz * s).round() as i32);
                        world
                            .building_id_at(p)
                            .is_some_and(|bid| !world.is_legacy_building_suppressed(bid, None))
                    });
                    if hits_legacy
                        || [-2.0_f64, 0.0, 2.0].into_iter().any(|s| {
                            hits_any_building(&nb.buildings, wx + tx * s, wz + tz * s, 1.05)
                        })
                        || placed.iter().any(|p| (p[0] - wx).hypot(p[1] - wz) < 5.8)
                    {
                        continue;
                    }

                    placed.push([wx, wz]);
                    let roll = (h >> 16) % 100;
                    let model_variant = if roll < 38 {
                        0_u8
                    } else if roll < 66 {
                        3_u8
                    } else if roll < 88 {
                        2_u8
                    } else {
                        1_u8
                    };
                    let paint_idx = ((h >> 24) % 6) as u8;
                    let yaw_jitter = (((h >> 32) & 0xff) as f32 / 255.0 - 0.5) * 0.04;
                    let fx = tx * side;
                    let fz = tz * side;
                    let angle_rad = fz.atan2(fx) + f64::from(yaw_jitter);
                    let id = ((edge.id as u64) << 20) | ((slot_i as u64) << 2) | (si as u64);
                    slots.push(CurbCarSlot2D {
                        id,
                        edge_id: edge.id,
                        cell,
                        center: [wx, wz],
                        forward: [fx, fz],
                        half_extents: [2.30, 1.00],
                        angle_rad,
                        yaw_jitter,
                        model_variant,
                        paint_idx,
                    });
                }
            }
            dist += 7.6;
            slot_i += 1;
        }
    }

    slots
}

/// Deterministic roadside tree-pits, cast-iron streetlamps, and open-courtyard `PocketPark`
/// benches & litter bins owned by `coord` (`center.floor().chunk() == coord`).
pub fn non_grid_street_fixtures_in_chunk(
    world: &RegionalWorld,
    coord: ChunkCoord,
) -> Vec<StreetFixture2D> {
    if !world.features.non_grid_towns {
        return Vec::new();
    }
    let nb = collect_neighborhood(world, coord, 18.0);
    let mut out: Vec<StreetFixture2D> = Vec::new();
    let mut tree_centers: Vec<[f64; 2]> = Vec::new();

    // 1. Roadside tree pits (`r = 0.56 m`) & cast-iron streetlamps (`r = 0.22 m`) along non-alley sidewalks.
    for (ei, edge) in nb.edges.iter().enumerate() {
        if edge.tier == RoadTier::Alley || edge.points.len() < 2 {
            continue;
        }
        let hw = f64::from(edge.tier.half_width_m());
        let total_len = polyline_length(&edge.points);
        if total_len < 9.0 {
            continue;
        }

        let tree_stride = if edge.tier == RoadTier::Local {
            18.0_f64
        } else {
            15.0_f64
        };
        let mut ts = 6.5_f64;
        let mut ti = 0usize;
        while ts < total_len - 5.5 {
            if let Some((bx, bz, tx, tz)) = sample_polyline_at(&edge.points, ts) {
                let nx = tz;
                let nz = -tx;
                for (si, side) in [-1.0_f64, 1.0].into_iter().enumerate() {
                    let twx = bx + nx * (side * (hw + 0.68));
                    let twz = bz + nz * (side * (hw + 0.68));
                    let near_hub = nb.hubs.iter().any(|h| {
                        h.edge_ids.len() >= 2
                            && (twx - h.wx).hypot(twz - h.wz) < f64::from(h.max_hw) + 2.5
                    });
                    if point_chunk_floor(twx, twz) == coord
                        && !near_hub
                        && !inside_other_road(&nb.segs, edge.id, twx, twz, 4.2)
                        && !hits_any_building(&nb.buildings, twx, twz, 0.92)
                        && !near_building_door_or_approach(&nb.buildings, twx, twz, 2.4)
                    {
                        tree_centers.push([twx, twz]);
                        out.push(StreetFixture2D {
                            id: (1_u64 << 60)
                                | ((edge.id as u64) << 18)
                                | ((ti as u64) << 2)
                                | (si as u64),
                            kind: StreetFixtureKind2D::TreePit,
                            center: [twx, twz],
                            radius_m: 0.56,
                            yaw_rad: (ts + side * 1.3) as f32,
                            variant: ((edge.id + ti + si) % 4) as u8,
                        });
                    }
                }
            }
            ts += tree_stride;
            ti += 1;
        }

        let mut ls = 4.2_f64;
        let mut lamp_i = 0usize;
        while ls < total_len - 3.8 {
            if let Some((bx, bz, tx, tz)) = sample_polyline_at(&edge.points, ls) {
                let nx = tz;
                let nz = -tx;
                let side = if (lamp_i + ei).is_multiple_of(2) {
                    1.0_f64
                } else {
                    -1.0_f64
                };
                let lwx = bx + nx * (side * (hw + 0.36));
                let lwz = bz + nz * (side * (hw + 0.36));
                let near_hub = nb.hubs.iter().any(|h| {
                    h.edge_ids.len() >= 2
                        && (lwx - h.wx).hypot(lwz - h.wz) < f64::from(h.max_hw) + 1.8
                });
                let near_tree = tree_centers
                    .iter()
                    .any(|t| (t[0] - lwx).hypot(t[1] - lwz) < 1.6);
                if point_chunk_floor(lwx, lwz) == coord
                    && !near_hub
                    && !near_tree
                    && !inside_other_road(&nb.segs, edge.id, lwx, lwz, 2.4)
                    && !hits_any_building(&nb.buildings, lwx, lwz, 0.38)
                    && !near_building_door_or_approach(&nb.buildings, lwx, lwz, 2.8)
                {
                    out.push(StreetFixture2D {
                        id: (2_u64 << 60) | ((edge.id as u64) << 18) | (lamp_i as u64),
                        kind: StreetFixtureKind2D::StreetLamp,
                        center: [lwx, lwz],
                        radius_m: 0.22,
                        yaw_rad: (tx as f32).atan2(tz as f32),
                        variant: (lamp_i % 2) as u8,
                    });
                }
            }
            ls += 17.5;
            lamp_i += 1;
        }
    }

    // 2. Open courtyard / `PocketPark` benches (`r = 0.78 m`) & litter bins (`r = 0.28 m`)
    // matching `assembly_view/chunk.rs` placement geometry identically.
    let mut seen_parcels = FxHashSet::default();
    for dy in -1..=1 {
        for dx in -1..=1 {
            let nb_c = ChunkCoord::new(coord.x + dx, coord.y + dy);
            for parcel in world.non_grid_parcels_in_chunk(nb_c) {
                if !seen_parcels.insert(parcel.id) {
                    continue;
                }
                let hw = parcel.obb.half_extents[0];
                let hd = parcel.obb.half_extents[1];
                let is_civic_plaza = parcel.use_kind == ParcelUse::Civic
                    && !hits_any_building(
                        &nb.buildings,
                        parcel.obb.center[0],
                        parcel.obb.center[1],
                        3.2,
                    )
                    && hw >= 5.2
                    && hd >= 5.2;
                if is_civic_plaza || hw < 5.6 || hd < 5.6 {
                    continue;
                }
                if hits_any_building(
                    &nb.buildings,
                    parcel.obb.center[0],
                    parcel.obb.center[1],
                    4.2,
                ) || hits_any_road(&nb.segs, parcel.obb.center[0], parcel.obb.center[1], 3.8)
                {
                    continue;
                }
                let med_r = 2.65_f64;
                let (s, c) = parcel.obb.angle_rad.sin_cos();
                let to_world = |lx: f64, lz: f64| -> [f64; 2] {
                    [
                        parcel.obb.center[0] + lx * c - lz * s,
                        parcel.obb.center[1] + lx * s + lz * c,
                    ]
                };
                for (bi, &(bx, bz, byaw)) in [
                    (0.0_f64, -med_r - 0.55, 0.0_f64),
                    (0.0, med_r + 0.55, PI),
                    (-med_r - 0.55, 0.0, FRAC_PI_2),
                ]
                .iter()
                .enumerate()
                {
                    let bp = to_world(bx, bz);
                    if !hits_any_building(&nb.buildings, bp[0], bp[1], 1.4)
                        && !hits_any_road(&nb.segs, bp[0], bp[1], 1.4)
                    {
                        let yaw = (-(parcel.obb.angle_rad) + byaw) as f32;
                        if point_chunk_floor(bp[0], bp[1]) == coord {
                            out.push(StreetFixture2D {
                                id: (3_u64 << 60) | ((parcel.id as u64) << 4) | (bi as u64),
                                kind: StreetFixtureKind2D::ParkBench,
                                center: bp,
                                radius_m: 0.78,
                                yaw_rad: yaw,
                                variant: ((parcel.id + bi) % 2) as u8,
                            });
                        }
                        if bi == 0 && parcel.id.is_multiple_of(2) {
                            let (bs, bc) = (-parcel.obb.angle_rad + byaw).sin_cos();
                            let bin_p = [bp[0] + 1.22 * bc, bp[1] - 1.22 * bs];
                            if point_chunk_floor(bin_p[0], bin_p[1]) == coord
                                && !hits_any_building(&nb.buildings, bin_p[0], bin_p[1], 1.0)
                                && !hits_any_road(&nb.segs, bin_p[0], bin_p[1], 1.0)
                            {
                                out.push(StreetFixture2D {
                                    id: (4_u64 << 60) | (parcel.id as u64),
                                    kind: StreetFixtureKind2D::LitterBin,
                                    center: bin_p,
                                    radius_m: 0.28,
                                    yaw_rad: yaw,
                                    variant: 0,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    out
}

#[inline]
fn obb_contains_padded(obb: OrientedBox, wx: f64, wz: f64, pad_m: f64) -> bool {
    let dx = wx - obb.center[0];
    let dz = wz - obb.center[1];
    let (s, c) = obb.angle_rad.sin_cos();
    let lx = dx * c + dz * s;
    let lz = -dx * s + dz * c;
    lx.abs() <= obb.half_extents[0] + pad_m && lz.abs() <= obb.half_extents[1] + pad_m
}

#[inline]
fn obb_overlaps_aabb(obb: OrientedBox, min_x: f64, min_z: f64, max_x: f64, max_z: f64) -> bool {
    let r = obb.half_extents[0].hypot(obb.half_extents[1]);
    obb.center[0] + r >= min_x
        && obb.center[0] - r <= max_x
        && obb.center[1] + r >= min_z
        && obb.center[1] - r <= max_z
}

#[inline]
fn inclusive_tile_bounds_to_obb(min_x: i32, min_z: i32, max_x: i32, max_z: i32) -> OrientedBox {
    let x0 = f64::from(min_x) - 0.5;
    let x1 = f64::from(max_x) + 0.5;
    let z0 = f64::from(min_z) - 0.5;
    let z1 = f64::from(max_z) + 0.5;
    OrientedBox {
        center: [0.5 * (x0 + x1), 0.5 * (z0 + z1)],
        half_extents: [0.5 * (x1 - x0), 0.5 * (z1 - z0)],
        angle_rad: 0.0,
    }
}

#[inline]
fn exclusive_site_bounds_to_obb(min: Point, max: Point) -> Option<OrientedBox> {
    if max.x <= min.x || max.y <= min.y {
        return None;
    }
    Some(inclusive_tile_bounds_to_obb(
        min.x,
        min.y,
        max.x - 1,
        max.y - 1,
    ))
}

#[inline]
fn building_plan_footprint_obb(plan: &BuildingPlan) -> Option<OrientedBox> {
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;
    let mut min_z = i32::MAX;
    let mut max_z = i32::MIN;
    for &t in &plan.tiles {
        min_x = min_x.min(t.x);
        max_x = max_x.max(t.x);
        min_z = min_z.min(t.y);
        max_z = max_z.max(t.y);
    }
    (min_x <= max_x && min_z <= max_z)
        .then(|| inclusive_tile_bounds_to_obb(min_x, min_z, max_x, max_z))
}

#[inline]
fn point_key_48(p: Point) -> u64 {
    ((u64::from(p.x as u32) & 0x00ff_ffff) << 24) | (u64::from(p.y as u32) & 0x00ff_ffff)
}

/// Fast OBB containment predicate testing whether `(wx, wz)` falls inside any exclusion footprint
/// (expanded by `pad_m`), shared by non-grid road/hub/stripe clippers and grounding queries.
#[inline]
pub fn point_in_non_grid_road_exclusion(
    exclusions: &[OrientedBox],
    wx: f64,
    wz: f64,
    pad_m: f64,
) -> bool {
    exclusions
        .iter()
        .any(|&obb| obb_contains_padded(obb, wx, wz, pad_m))
}

/// Authoritative per-chunk exclusion footprints (`3x3` neighborhood) that non-grid road decks,
/// conjunction hubs, curbs, sidewalks, and lane stripes MUST yield around:
/// - `third_places` civic plazas & sites (`urban_planning_v1`)
/// - `modular_variants` (`PlacedVariantSite`s, including open-air plazas)
/// - `nts_micro` compact showcase units
/// - kept legacy `BuildingPlan` footprints (incl. adjacent-chunk `Storehouse` & `sku-shop`) and
///   their `floor(-1)` cellar stairwells
/// - `Q-010` rotated urban interiors (`frame.obb` + `patio_obb`)
/// - `Q-011` outer rural interiors (`frame.obb` + `porch_obb` + `root_cellar.stairwell_obb`)
pub fn non_grid_road_exclusion_obbs_in_chunk(
    world: &RegionalWorld,
    coord: ChunkCoord,
    extra_kept_legacy: Option<Point>,
) -> Vec<OrientedBox> {
    let origin = coord.origin();
    let pad = 16.0_f64;
    let min_x = f64::from(origin.x) - pad;
    let min_z = f64::from(origin.y) - pad;
    let max_x = f64::from(origin.x + CHUNK_SIZE) + pad;
    let max_z = f64::from(origin.y + CHUNK_SIZE) + pad;

    let mut out: Vec<OrientedBox> = Vec::new();
    let mut seen_legacy: FxHashSet<Point> = FxHashSet::default();
    let mut seen_rot: FxHashSet<u64> = FxHashSet::default();
    let mut seen_rur: FxHashSet<u64> = FxHashSet::default();

    let mut push_if_overlaps = |obb: OrientedBox| {
        if obb_overlaps_aabb(obb, min_x, min_z, max_x, max_z) {
            out.push(obb);
        }
    };

    if world.features.urban_planning_v1 {
        for site in world.third_places() {
            if let Some(obb) = exclusive_site_bounds_to_obb(site.min, site.max) {
                push_if_overlaps(obb);
            }
        }
    }
    if world.features.modular_variants_v1 {
        for site in world.modular_variants() {
            if let Some(obb) = exclusive_site_bounds_to_obb(site.min, site.max) {
                push_if_overlaps(obb);
            }
        }
    }
    if world.features.nts_micro {
        for unit in world.nts_micro_units() {
            if let Some(obb) = exclusive_site_bounds_to_obb(unit.min, unit.max) {
                push_if_overlaps(obb);
            }
        }
    }

    for dy in -1..=1 {
        for dx in -1..=1 {
            let nb = ChunkCoord::new(coord.x + dx, coord.y + dy);

            for plan in world.buildings_in_chunk(nb) {
                if !seen_legacy.insert(plan.id) {
                    continue;
                }
                if world.features.non_grid_towns
                    && world.is_legacy_building_suppressed(plan.id, extra_kept_legacy)
                {
                    continue;
                }
                if let Some(obb) = building_plan_footprint_obb(&plan) {
                    push_if_overlaps(obb);
                }
                if let Some(storeys) = plan.resolved_storeys.as_deref() {
                    for flight in &storeys.stairs {
                        if flight.lower.level < 0 {
                            let pts = [
                                flight.lower.point,
                                flight.treads[0],
                                flight.treads[1],
                                flight.treads[2],
                            ];
                            let mut sx0 = i32::MAX;
                            let mut sx1 = i32::MIN;
                            let mut sz0 = i32::MAX;
                            let mut sz1 = i32::MIN;
                            for p in pts {
                                sx0 = sx0.min(p.x);
                                sx1 = sx1.max(p.x);
                                sz0 = sz0.min(p.y);
                                sz1 = sz1.max(p.y);
                            }
                            if sx0 <= sx1 && sz0 <= sz1 {
                                push_if_overlaps(inclusive_tile_bounds_to_obb(sx0, sz0, sx1, sz1));
                            }
                        }
                    }
                }
            }

            if world.features.pcg_v2 {
                for urb in world.rotated_interiors_in_chunk(nb) {
                    if !seen_rot.insert(urb.id) {
                        continue;
                    }
                    push_if_overlaps(urb.frame.obb);
                    if let Some(patio) = urb.patio_obb {
                        push_if_overlaps(patio);
                    }
                }
                for rur in world.outer_rural_interiors_in_chunk(nb) {
                    if !seen_rur.insert(rur.id) {
                        continue;
                    }
                    push_if_overlaps(rur.frame.obb);
                    if let Some(porch) = rur.porch_obb {
                        push_if_overlaps(porch);
                    }
                    if let Some(rc) = &rur.root_cellar {
                        push_if_overlaps(rc.stairwell_obb);
                    }
                }
            }
        }
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn emit_building_plan_wall_and_cellar_obstacles(
    plan: &BuildingPlan,
    id_namespace: u64,
    only_storey_walls: bool,
    min_x: f64,
    min_z: f64,
    max_x: f64,
    max_z: f64,
    seen: &mut FxHashSet<(StaticObstacleKind, u64)>,
    out: &mut Vec<StaticObstacle2D>,
) {
    if plan.tiles.is_empty() {
        return;
    }
    let tile_set: FxHashSet<Point> = plan.tiles.iter().copied().collect();
    let mut door_set: FxHashSet<Point> = FxHashSet::default();
    door_set.insert(plan.door);
    if let Some(sf) = plan.storefront {
        door_set.insert(sf.entrance);
        door_set.insert(sf.stockroom_door);
    }
    if let Some(grade) = plan.resolved_storeys.as_deref().and_then(|s| s.floor(0)) {
        for cell in &grade.cells {
            if cell.kind == FloorCellKind::Door {
                door_set.insert(cell.point);
            }
        }
    }

    let approach = CARDINAL
        .into_iter()
        .map(|[dx, dy]| Point::new(plan.door.x + dx, plan.door.y + dy))
        .find(|p| !tile_set.contains(p))
        .unwrap_or_else(|| Point::new(plan.door.x, plan.door.y + 1));

    let mut wall_tiles: FxHashSet<Point> = FxHashSet::default();
    if let Some(grade) = plan.resolved_storeys.as_deref().and_then(|s| s.floor(0)) {
        for cell in &grade.cells {
            if cell.kind != FloorCellKind::Wall || door_set.contains(&cell.point) {
                continue;
            }
            let touches_exterior = (-1..=1).any(|dy| {
                (-1..=1).any(|dx| {
                    (dx != 0 || dy != 0)
                        && !tile_set.contains(&Point::new(cell.point.x + dx, cell.point.y + dy))
                })
            });
            if touches_exterior {
                wall_tiles.insert(cell.point);
            }
        }
    }
    if wall_tiles.is_empty() && !only_storey_walls {
        for &pt in &plan.tiles {
            if door_set.contains(&pt) {
                continue;
            }
            let touches_exterior = CARDINAL
                .into_iter()
                .any(|[dx, dy]| !tile_set.contains(&Point::new(pt.x + dx, pt.y + dy)));
            if touches_exterior {
                wall_tiles.insert(pt);
            }
        }
    }

    // Coalesce perimeter wall tiles into maximal contiguous horizontal/vertical runs so every
    // doorway remains an open portal and shoppers/residents inside rooms are never ejected.
    let mut wall_boxes: Vec<OrientedBox> = Vec::new();
    let mut used: FxHashSet<Point> = FxHashSet::default();

    let mut by_row: Vec<Point> = wall_tiles.iter().copied().collect();
    by_row.sort_unstable_by_key(|p| (p.y, p.x));
    for p in by_row {
        if used.contains(&p) {
            continue;
        }
        let mut x_end = p.x;
        while wall_tiles.contains(&Point::new(x_end + 1, p.y))
            && !used.contains(&Point::new(x_end + 1, p.y))
        {
            x_end += 1;
        }
        if x_end > p.x {
            for x in p.x..=x_end {
                used.insert(Point::new(x, p.y));
            }
            wall_boxes.push(inclusive_tile_bounds_to_obb(p.x, p.y, x_end, p.y));
        }
    }

    let mut by_col: Vec<Point> = wall_tiles
        .iter()
        .copied()
        .filter(|p| !used.contains(p))
        .collect();
    by_col.sort_unstable_by_key(|p| (p.x, p.y));
    for p in by_col {
        if used.contains(&p) {
            continue;
        }
        let mut y_end = p.y;
        while wall_tiles.contains(&Point::new(p.x, y_end + 1))
            && !used.contains(&Point::new(p.x, y_end + 1))
        {
            y_end += 1;
        }
        for y in p.y..=y_end {
            used.insert(Point::new(p.x, y));
        }
        wall_boxes.push(inclusive_tile_bounds_to_obb(p.x, p.y, p.x, y_end));
    }

    let key = point_key_48(plan.id);
    for (piece_idx, obb) in wall_boxes.into_iter().enumerate() {
        let obs = StaticObstacle2D {
            id: (id_namespace << 58) | (((piece_idx as u64) & 0x3ff) << 48) | key,
            kind: StaticObstacleKind::BuildingObb,
            shape: StaticObstacleShape2D::Obb {
                center: obb.center,
                half_extents: obb.half_extents,
                angle_rad: obb.angle_rad,
            },
            door_world: Some(plan.door),
            approach_world: Some(approach),
        };
        if obs.overlaps_aabb(min_x, min_z, max_x, max_z) && seen.insert((obs.kind, obs.id)) {
            out.push(obs);
        }
    }

    // Emit exterior / below-grade cellar stairwell OBBs (`floor(-1)` flights).
    if let Some(storeys) = plan.resolved_storeys.as_deref() {
        for (fi, flight) in storeys.stairs.iter().enumerate() {
            if flight.lower.level >= 0 {
                continue;
            }
            let pts = [
                flight.lower.point,
                flight.treads[0],
                flight.treads[1],
                flight.treads[2],
            ];
            let mut sx0 = i32::MAX;
            let mut sx1 = i32::MIN;
            let mut sz0 = i32::MAX;
            let mut sz1 = i32::MIN;
            for p in pts {
                sx0 = sx0.min(p.x);
                sx1 = sx1.max(p.x);
                sz0 = sz0.min(p.y);
                sz1 = sz1.max(p.y);
            }
            if sx0 <= sx1 && sz0 <= sz1 {
                let obb = inclusive_tile_bounds_to_obb(sx0, sz0, sx1, sz1);
                let obs = StaticObstacle2D {
                    id: (9_u64 << 58) | (((fi as u64) & 0x3ff) << 48) | key,
                    kind: StaticObstacleKind::CellarStairwellObb,
                    shape: StaticObstacleShape2D::Obb {
                        center: obb.center,
                        half_extents: obb.half_extents,
                        angle_rad: 0.0,
                    },
                    door_world: None,
                    approach_world: None,
                };
                if obs.overlaps_aabb(min_x, min_z, max_x, max_z) && seen.insert((obs.kind, obs.id))
                {
                    out.push(obs);
                }
            }
        }
        if let Some(cellar_floor) = storeys.floor(-1) {
            let mut ox0 = i32::MAX;
            let mut ox1 = i32::MIN;
            let mut oz0 = i32::MAX;
            let mut oz1 = i32::MIN;
            for cell in &cellar_floor.cells {
                if !tile_set.contains(&cell.point) {
                    ox0 = ox0.min(cell.point.x);
                    ox1 = ox1.max(cell.point.x);
                    oz0 = oz0.min(cell.point.y);
                    oz1 = oz1.max(cell.point.y);
                }
            }
            if ox0 <= ox1 && oz0 <= oz1 {
                let obb = inclusive_tile_bounds_to_obb(ox0, oz0, ox1, oz1);
                let obs = StaticObstacle2D {
                    id: (9_u64 << 58) | (0x3ff_u64 << 48) | key,
                    kind: StaticObstacleKind::CellarStairwellObb,
                    shape: StaticObstacleShape2D::Obb {
                        center: obb.center,
                        half_extents: obb.half_extents,
                        angle_rad: 0.0,
                    },
                    door_world: None,
                    approach_world: None,
                };
                if obs.overlaps_aabb(min_x, min_z, max_x, max_z) && seen.insert((obs.kind, obs.id))
                {
                    out.push(obs);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_rotated_shell_wall_obstacles(
    id_namespace: u64,
    shell_id: u64,
    frame: &RigidInteriorFrame,
    portal: RotatedInteriorPortal,
    min_x: f64,
    min_z: f64,
    max_x: f64,
    max_z: f64,
    seen: &mut FxHashSet<(StaticObstacleKind, u64)>,
    out: &mut Vec<StaticObstacle2D>,
) {
    let [hx, hz] = frame.obb.half_extents;
    if hx < 0.8 || hz < 0.8 {
        return;
    }
    let wall_half_t = 0.24_f64;
    let angle = frame.obb.angle_rad;
    let front_sign = if portal.local_socket[1] <= 0.0 {
        -1.0_f64
    } else {
        1.0_f64
    };
    let front_z = front_sign * (hz - wall_half_t);
    let back_z = -front_sign * (hz - wall_half_t);
    let door_x = portal.local_socket[0].clamp(-hx + 0.5, hx - 0.5);
    let gap_half = 0.85_f64;

    let mut strips: Vec<([f64; 2], [f64; 2])> = Vec::with_capacity(5);
    strips.push(([0.0, back_z], [hx, wall_half_t]));
    strips.push(([-hx + wall_half_t, 0.0], [wall_half_t, hz]));
    strips.push(([hx - wall_half_t, 0.0], [wall_half_t, hz]));
    let left_end = door_x - gap_half;
    if left_end > -hx + 0.25 {
        strips.push((
            [0.5 * (-hx + left_end), front_z],
            [0.5 * (left_end - (-hx)), wall_half_t],
        ));
    }
    let right_start = door_x + gap_half;
    if right_start < hx - 0.25 {
        strips.push((
            [0.5 * (right_start + hx), front_z],
            [0.5 * (hx - right_start), wall_half_t],
        ));
    }

    let key = shell_id & 0x0000_ffff_ffff_ffff;
    for (piece_idx, (local_c, he)) in strips.into_iter().enumerate() {
        let wc = frame.local_to_world(local_c);
        let obs = StaticObstacle2D {
            id: (id_namespace << 58) | (((piece_idx as u64) & 0x3ff) << 48) | key,
            kind: StaticObstacleKind::BuildingObb,
            shape: StaticObstacleShape2D::Obb {
                center: wc,
                half_extents: he,
                angle_rad: angle,
            },
            door_world: Some(portal.door_tile),
            approach_world: Some(portal.approach_tile),
        };
        if obs.overlaps_aabb(min_x, min_z, max_x, max_z) && seen.insert((obs.kind, obs.id)) {
            out.push(obs);
        }
    }
}

/// All deterministic 2D static obstacles overlapping `coord` (scanning `3x3` neighbors for
/// seam-free non-grid building OBBs, curb cars, street/park fixtures, kept legacy `BuildingPlan`
/// perimeter walls & `floor(-1)` cellar stairwells, `PlacedVariantSite` / `NtsMicroUnit` shells,
/// and `Q-010`/`Q-011` rotated shells & `root_cellar.stairwell_obb`), with optional session-pinned
/// legacy building `extra_kept_legacy` preserved from suppression.
pub fn chunk_static_obstacles_with_pinned(
    world: &RegionalWorld,
    coord: ChunkCoord,
    extra_kept_legacy: Option<Point>,
) -> Vec<StaticObstacle2D> {
    let origin = coord.origin();
    let min_x = f64::from(origin.x) - 1.0;
    let min_z = f64::from(origin.y) - 1.0;
    let max_x = f64::from(origin.x + CHUNK_SIZE) + 1.0;
    let max_z = f64::from(origin.y + CHUNK_SIZE) + 1.0;

    let mut seen: FxHashSet<(StaticObstacleKind, u64)> = FxHashSet::default();
    let mut seen_legacy: FxHashSet<Point> = FxHashSet::default();
    let mut seen_rot: FxHashSet<u64> = FxHashSet::default();
    let mut seen_rur: FxHashSet<u64> = FxHashSet::default();
    let mut out: Vec<StaticObstacle2D> = Vec::new();

    for dy in -1..=1 {
        for dx in -1..=1 {
            let nb = ChunkCoord::new(coord.x + dx, coord.y + dy);

            if world.features.non_grid_towns {
                for b in world.non_grid_buildings_in_chunk(nb) {
                    if b.use_kind == ParcelUse::PocketPark {
                        continue;
                    }
                    let obs = StaticObstacle2D {
                        id: b.id,
                        kind: StaticObstacleKind::BuildingObb,
                        shape: StaticObstacleShape2D::Obb {
                            center: b.obb.center,
                            half_extents: b.obb.half_extents,
                            angle_rad: b.obb.angle_rad,
                        },
                        door_world: Some(b.door_world),
                        approach_world: Some(b.approach_world),
                    };
                    if obs.overlaps_aabb(min_x, min_z, max_x, max_z)
                        && seen.insert((obs.kind, obs.id))
                    {
                        out.push(obs);
                    }
                }

                for car in non_grid_curb_car_slots_in_chunk(world, nb) {
                    let obs = StaticObstacle2D {
                        id: car.id,
                        kind: StaticObstacleKind::CurbCarObb,
                        shape: StaticObstacleShape2D::Obb {
                            center: car.center,
                            half_extents: car.half_extents,
                            angle_rad: car.angle_rad,
                        },
                        door_world: None,
                        approach_world: None,
                    };
                    if obs.overlaps_aabb(min_x, min_z, max_x, max_z)
                        && seen.insert((obs.kind, obs.id))
                    {
                        out.push(obs);
                    }
                }

                for fx in non_grid_street_fixtures_in_chunk(world, nb) {
                    let kind = match fx.kind {
                        StreetFixtureKind2D::TreePit => StaticObstacleKind::StreetTreePit,
                        StreetFixtureKind2D::StreetLamp => StaticObstacleKind::StreetLamp,
                        StreetFixtureKind2D::ParkBench => StaticObstacleKind::ParkBench,
                        StreetFixtureKind2D::LitterBin => StaticObstacleKind::LitterBin,
                    };
                    let obs = StaticObstacle2D {
                        id: fx.id,
                        kind,
                        shape: StaticObstacleShape2D::Circle {
                            center: fx.center,
                            radius_m: fx.radius_m,
                        },
                        door_world: None,
                        approach_world: None,
                    };
                    if obs.overlaps_aabb(min_x, min_z, max_x, max_z)
                        && seen.insert((obs.kind, obs.id))
                    {
                        out.push(obs);
                    }
                }
            }

            // Kept legacy `BuildingPlan` perimeter walls & `floor(-1)` cellar stairwells (incl. `sku-shop`).
            for plan in world.buildings_in_chunk(nb) {
                if !seen_legacy.insert(plan.id) {
                    continue;
                }
                if world.features.non_grid_towns
                    && world.is_legacy_building_suppressed(plan.id, extra_kept_legacy)
                {
                    continue;
                }
                emit_building_plan_wall_and_cellar_obstacles(
                    &plan, 5, false, min_x, min_z, max_x, max_z, &mut seen, &mut out,
                );
            }

            // `Q-010` rotated urban shells & `Q-011` outer rural shells + `root_cellar.stairwell_obb`.
            if world.features.pcg_v2 {
                for urb in world.rotated_interiors_in_chunk(nb) {
                    if !seen_rot.insert(urb.id) {
                        continue;
                    }
                    emit_rotated_shell_wall_obstacles(
                        7, urb.id, &urb.frame, urb.portal, min_x, min_z, max_x, max_z, &mut seen,
                        &mut out,
                    );
                }
                for rur in world.outer_rural_interiors_in_chunk(nb) {
                    if !seen_rur.insert(rur.id) {
                        continue;
                    }
                    emit_rotated_shell_wall_obstacles(
                        8, rur.id, &rur.frame, rur.portal, min_x, min_z, max_x, max_z, &mut seen,
                        &mut out,
                    );
                    if let Some(rc) = &rur.root_cellar {
                        let obs = StaticObstacle2D {
                            id: (10_u64 << 58) | (rur.id & 0x00ff_ffff_ffff_ffff),
                            kind: StaticObstacleKind::CellarStairwellObb,
                            shape: StaticObstacleShape2D::Obb {
                                center: rc.stairwell_obb.center,
                                half_extents: rc.stairwell_obb.half_extents,
                                angle_rad: rc.stairwell_obb.angle_rad,
                            },
                            door_world: None,
                            approach_world: None,
                        };
                        if obs.overlaps_aabb(min_x, min_z, max_x, max_z)
                            && seen.insert((obs.kind, obs.id))
                        {
                            out.push(obs);
                        }
                    }
                }
            }
        }
    }

    // `PlacedVariantSite` shells (door portals preserved; open-air sites emit only walled cores).
    if world.features.modular_variants_v1 {
        for site in world.modular_variants() {
            if let Some(obb) = exclusive_site_bounds_to_obb(site.min, site.max)
                && obb_overlaps_aabb(obb, min_x, min_z, max_x, max_z)
                && seen_legacy.insert(site.plan.id)
            {
                emit_building_plan_wall_and_cellar_obstacles(
                    &site.plan,
                    6,
                    site.is_open_air,
                    min_x,
                    min_z,
                    max_x,
                    max_z,
                    &mut seen,
                    &mut out,
                );
            }
        }
    }

    // `NtsMicroUnit` compact shells (door portals preserved).
    if world.features.nts_micro {
        for unit in world.nts_micro_units() {
            if let Some(obb) = exclusive_site_bounds_to_obb(unit.min, unit.max)
                && obb_overlaps_aabb(obb, min_x, min_z, max_x, max_z)
                && seen_legacy.insert(unit.plan.id)
            {
                emit_building_plan_wall_and_cellar_obstacles(
                    &unit.plan, 11, false, min_x, min_z, max_x, max_z, &mut seen, &mut out,
                );
            }
        }
    }

    out
}

/// All deterministic 2D static obstacles overlapping `coord` (scanning `3x3` neighbors for
/// seam-free building OBBs with door cutouts, curb cars, street/park fixtures, kept legacy
/// `BuildingPlan` walls, exterior cellar stairwells, and `PlacedVariantSite`s).
pub fn non_grid_static_obstacles_in_chunk(
    world: &RegionalWorld,
    coord: ChunkCoord,
) -> Vec<StaticObstacle2D> {
    chunk_static_obstacles_with_pinned(world, coord, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_obstacle_obb_and_circle_signed_distance_and_pushout_are_analytic() {
        let obb = StaticObstacle2D {
            id: 1,
            kind: StaticObstacleKind::BuildingObb,
            shape: StaticObstacleShape2D::Obb {
                center: [10.0, 20.0],
                half_extents: [4.0, 2.0],
                angle_rad: std::f64::consts::FRAC_PI_4,
            },
            door_world: None,
            approach_world: None,
        };
        assert!(obb.signed_distance(10.0, 20.0) < -1.9);
        assert!(obb.contains_padded(10.0, 20.0, 0.0));
        let pushed = obb
            .pushout_2d(10.2, 20.1, 0.32)
            .expect("interior point must push out");
        assert!(
            obb.signed_distance(pushed[0], pushed[1]) >= 0.32,
            "pushed point must clear agent radius"
        );
        assert!(obb.pushout_2d(30.0, 30.0, 0.32).is_none());

        let circle = StaticObstacle2D {
            id: 2,
            kind: StaticObstacleKind::StreetTreePit,
            shape: StaticObstacleShape2D::Circle {
                center: [5.0, 5.0],
                radius_m: 0.56,
            },
            door_world: None,
            approach_world: None,
        };
        let pushed_c = circle
            .pushout_2d(5.2, 5.0, 0.32)
            .expect("overlapping circle must push out");
        assert!(circle.signed_distance(pushed_c[0], pushed_c[1]) >= 0.32);
    }

    #[test]
    fn crosswalk_zone_contains_respects_oriented_frame() {
        let cw = CrosswalkZone2D {
            id: 7,
            edge_id: 1,
            center: [0.0, 0.0],
            across_dir: [1.0, 0.0],
            along_dir: [0.0, 1.0],
            half_width_across_m: 4.0,
            half_depth_along_m: 1.25,
            road_tier: RoadTier::Collector,
        };
        assert!(cw.contains(3.5, 1.0, 0.0));
        assert!(!cw.contains(3.5, 2.0, 0.0));
        assert!(cw.contains(3.5, 2.0, 0.8));
    }

    #[test]
    fn v400_nav_topology_is_deterministic_and_clears_doors_and_crosswalk_mouths() {
        let world = RegionalWorld::new_v3(42).expect("v400 world");
        let start_chunk = world.non_grid_start_point().chunk();
        let mut total_cars = 0usize;
        let mut total_crosswalks = 0usize;
        let mut total_fixtures = 0usize;
        for dz in -3..=3 {
            for dx in -3..=3 {
                let cc = ChunkCoord::new(start_chunk.x + dx, start_chunk.y + dz);
                let cars = non_grid_curb_car_slots_in_chunk(&world, cc);
                let cars2 = non_grid_curb_car_slots_in_chunk(&world, cc);
                assert_eq!(cars, cars2, "curb cars must be deterministic");
                let bldgs = world.non_grid_buildings_in_chunk(cc);
                for car in &cars {
                    assert_eq!(car.cell.chunk(), cc);
                    for b in &bldgs {
                        let d_door = (car.center[0] - (f64::from(b.door_world.x) + 0.5))
                            .hypot(car.center[1] - (f64::from(b.door_world.y) + 0.5));
                        assert!(d_door >= 2.95, "curb car too close to door: {d_door}");
                    }
                }
                total_cars += cars.len();
                total_crosswalks += non_grid_crosswalks_in_chunk(&world, cc).len();
                total_fixtures += non_grid_street_fixtures_in_chunk(&world, cc).len();
            }
        }
        assert!(total_crosswalks > 0, "expected non-grid crosswalks");
        assert!(total_fixtures > 0, "expected non-grid street fixtures");
        assert!(total_cars > 0, "expected non-grid curb car slots");
    }

    #[test]
    fn road_exclusion_obbs_and_legacy_wall_split_preserve_door_portals() {
        let mut features =
            crate::regional::WorldFeatures::for_version(crate::PCG_V3_REGION_GENERATOR_VERSION);
        features.pcg_v2 = true;
        features.non_grid_towns = true;
        features.urban_planning_v1 = true;
        features.modular_variants_v1 = true;
        let world =
            RegionalWorld::with_features(42, crate::PCG_V3_REGION_GENERATOR_VERSION, features)
                .expect("v400 world with third_places and variants");

        // Every ThirdPlaceSite & PlacedVariantSite center is covered by `non_grid_road_exclusion_obbs_in_chunk`.
        if let Some(tp) = world.third_places().first() {
            let center = tp.center();
            let ex = non_grid_road_exclusion_obbs_in_chunk(&world, center.chunk(), None);
            assert!(
                point_in_non_grid_road_exclusion(
                    &ex,
                    f64::from(center.x),
                    f64::from(center.y),
                    0.0
                ),
                "third-place plaza center must be excluded from non-grid road decks"
            );
        }
        if let Some(site) = world.modular_variants().iter().find(|s| !s.is_open_air) {
            let cc = site.plan.door.chunk();
            let ex = non_grid_road_exclusion_obbs_in_chunk(&world, cc, None);
            let cx = 0.5 * f64::from(site.min.x + site.max.x - 1);
            let cz = 0.5 * f64::from(site.min.y + site.max.y - 1);
            assert!(
                point_in_non_grid_road_exclusion(&ex, cx, cz, 0.0),
                "PlacedVariantSite footprint must be excluded from non-grid roads"
            );
            let obs = chunk_static_obstacles_with_pinned(&world, cc, None);
            let site_obs: Vec<_> = obs
                .iter()
                .filter(|o| o.door_world == Some(site.plan.door))
                .collect();
            assert!(
                !site_obs.is_empty(),
                "PlacedVariantSite must emit static perimeter wall OBBs"
            );
            // Doorway threshold tile must NOT be blocked by the split wall OBBs.
            assert!(
                site_obs.iter().all(|o| {
                    o.signed_distance(f64::from(site.plan.door.x), f64::from(site.plan.door.y))
                        >= -0.05
                }),
                "PlacedVariantSite doorway portal must remain clear"
            );
        }

        // Outer rural Q-011 root cellars must emit CellarStairwellObb obstacles.
        let rural_with_cellar = world
            .outer_rural_village_atlas()
            .rural_interiors()
            .iter()
            .find(|r| r.root_cellar.is_some());
        if let Some(rur) = rural_with_cellar {
            let rc = rur.root_cellar.as_ref().expect("root cellar");
            let cc = Point::new(
                rc.stairwell_obb.center[0].floor() as i32,
                rc.stairwell_obb.center[1].floor() as i32,
            )
            .chunk();
            let obs = chunk_static_obstacles_with_pinned(&world, cc, None);
            assert!(
                obs.iter().any(|o| {
                    o.kind == StaticObstacleKind::CellarStairwellObb
                        && o.contains_padded(
                            rc.stairwell_obb.center[0],
                            rc.stairwell_obb.center[1],
                            0.05,
                        )
                }),
                "Q-011 root_cellar.stairwell_obb must be emitted as CellarStairwellObb"
            );
        }
    }
}
