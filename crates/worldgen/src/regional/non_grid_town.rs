//! P6 Organic non-grid town morphology (`Tensor2`, RK4 hyper-streamlines, planar cycle
//! block extraction, OBB recursive parcel subdivision, and Boeing `φ` / `H_o` metrics).
//!
//! Strictly gated behind `WorldFeatures.non_grid_towns` (default `true` for
//! `PCG_V3_REGION_GENERATOR_VERSION = 400`, `false` for `v215` and `v300`).

use std::{
    collections::{BTreeMap, BTreeSet},
    f64::consts::{PI, TAU},
};

use rayon::prelude::*;

use crate::{
    CHUNK_SIZE, ChunkCoord, Point,
    region::{RegionAtlas, Settlement, SettlementKind},
    sample,
};

const NON_GRID_SALT: u64 = 0x7063_6733_5f76_3430;
const BIN_SIZE_M: i32 = 128;

/// Symmetric 2nd-order traceless tensor `(cos 2θ, sin 2θ)` representing undirected
/// orthogonal street axes `(major, minor)` modulo `180°` without `π`-flip cancellation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tensor2 {
    pub r_cos2: f64,
    pub r_sin2: f64,
}

impl std::ops::Add for Tensor2 {
    type Output = Self;

    #[inline]
    fn add(self, other: Self) -> Self {
        Self {
            r_cos2: self.r_cos2 + other.r_cos2,
            r_sin2: self.r_sin2 + other.r_sin2,
        }
    }
}

impl Tensor2 {
    pub const ZERO: Self = Self {
        r_cos2: 0.0,
        r_sin2: 0.0,
    };

    #[inline]
    pub fn from_angle(theta: f64, weight: f64) -> Self {
        let (sin2, cos2) = (2.0 * theta).sin_cos();
        Self {
            r_cos2: weight * cos2,
            r_sin2: weight * sin2,
        }
    }

    #[inline]
    pub fn scale(self, s: f64) -> Self {
        Self {
            r_cos2: self.r_cos2 * s,
            r_sin2: self.r_sin2 * s,
        }
    }

    #[inline]
    pub fn magnitude(self) -> f64 {
        self.r_cos2.hypot(self.r_sin2)
    }

    /// Major eigenvector angle in `[-π/2, π/2]`.
    #[inline]
    pub fn major_angle(self) -> f64 {
        if self.r_cos2 == 0.0 && self.r_sin2 == 0.0 {
            0.0
        } else {
            0.5 * self.r_sin2.atan2(self.r_cos2)
        }
    }

    #[inline]
    pub fn major_dir(self) -> [f64; 2] {
        let (s, c) = self.major_angle().sin_cos();
        [c, s]
    }

    #[inline]
    pub fn minor_dir(self) -> [f64; 2] {
        let [mx, my] = self.major_dir();
        [-my, mx]
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum TownArchetype {
    MetroHybrid,
    RiverBendPort,
    RailJunctionTown,
    HistoricMarketTown,
    HillsideVillage,
    SuburbanPod,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RoadTier {
    Arterial,
    Collector,
    Local,
    Alley,
}

impl RoadTier {
    pub const fn half_width_m(self) -> f32 {
        match self {
            Self::Arterial => 6.0,
            Self::Collector => 4.5,
            Self::Local => 3.5,
            Self::Alley => 1.75,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NonGridNode {
    pub id: usize,
    pub pos: [f64; 2],
    pub degree: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NonGridRoadEdge {
    pub id: usize,
    pub from: usize,
    pub to: usize,
    pub tier: RoadTier,
    pub points: Vec<[f64; 2]>,
}

impl NonGridRoadEdge {
    pub fn length_m(&self) -> f64 {
        self.points
            .windows(2)
            .map(|w| hypot2(w[0], w[1]))
            .sum::<f64>()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrientedBox {
    pub center: [f64; 2],
    pub half_extents: [f64; 2],
    pub angle_rad: f64,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ParcelUse {
    Residential,
    Commercial,
    Civic,
    PocketPark,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NonGridParcel {
    pub id: usize,
    pub block_id: usize,
    pub vertices: Vec<[f64; 2]>,
    pub obb: OrientedBox,
    pub area_m2: f64,
    pub frontage_m: f64,
    pub frontage_edge: ([f64; 2], [f64; 2]),
    pub use_kind: ParcelUse,
}

/// Authoritative oriented building footprint derived once inside `NonGridTownPlan::build`,
/// shared by simulation collision/navigation (`sandbox_world`), close-range architectural
/// rendering (`assembly_view/non_grid.rs`), and Ring-2 horizon massing (`distant_lod.rs`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NonGridBuilding {
    pub id: u64,
    pub settlement_id: u32,
    pub block_id: usize,
    pub parcel_id: usize,
    pub use_kind: ParcelUse,
    pub obb: OrientedBox,
    /// Street-facing local face index: `0 = +X`, `1 = -X`, `2 = +Z`, `3 = -Z`.
    pub front_side: u8,
    pub storeys: u8,
    pub style_hash: u64,
    /// Walkable threshold tile on the building's street-facing doorway edge.
    pub door_world: Point,
    /// Walkable tile just outside `door_world` toward the adjoining roadway.
    pub approach_world: Point,
    /// Coherent genre, cohort epoch, enclave overlay, patina, and block storey datum.
    pub identity: crate::design::BuildingIdentity,
}

impl NonGridBuilding {
    #[inline]
    pub fn owner_chunk(self) -> ChunkCoord {
        Point::new(
            self.obb.center[0].floor() as i32,
            self.obb.center[1].floor() as i32,
        )
        .chunk()
    }

    #[inline]
    pub fn sample_points(self) -> [[f64; 2]; 9] {
        obb_samples(self.obb)
    }

    #[inline]
    pub fn contains_padded(self, wx: f64, wz: f64, pad_m: f64) -> bool {
        let dx = wx - self.obb.center[0];
        let dz = wz - self.obb.center[1];
        let c = self.obb.angle_rad.cos();
        let s = self.obb.angle_rad.sin();
        let lx = dx * c + dz * s;
        let lz = -dx * s + dz * c;
        lx.abs() <= self.obb.half_extents[0] + pad_m && lz.abs() <= self.obb.half_extents[1] + pad_m
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NonGridBlock {
    pub id: usize,
    pub vertices: Vec<[f64; 2]>,
    pub area_m2: f64,
    pub compactness: f64,
    pub is_sliver: bool,
}

/// Quantitative street-network morphology metrics following Boeing (2019).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UrbanMorphologyMetrics {
    /// Boeing orientation order `φ = 1 - ((H_o - ln 4) / (ln 36 - ln 4))^2` in `[0, 1]`.
    pub boeing_phi: f64,
    /// Unweighted 36-bin bidirectional orientation Shannon entropy `H_o`.
    pub entropy_unweighted: f64,
    /// Length-weighted 36-bin bidirectional orientation Shannon entropy `H_w`.
    pub entropy_weighted: f64,
    pub three_way_ratio: f64,
    pub four_way_ratio: f64,
    pub dead_end_ratio: f64,
    pub avg_node_degree: f64,
    pub avg_circuity: f64,
}

#[derive(Clone, Debug)]
pub struct NonGridTownPlan {
    pub settlement_id: u32,
    pub center: Point,
    pub radius_m: i32,
    pub archetype: TownArchetype,
    pub nodes: Vec<NonGridNode>,
    pub edges: Vec<NonGridRoadEdge>,
    pub blocks: Vec<NonGridBlock>,
    pub parcels: Vec<NonGridParcel>,
    pub buildings: Vec<NonGridBuilding>,
    pub metrics: UrbanMorphologyMetrics,
    edge_bins: BTreeMap<Point, Vec<usize>>,
    parcel_bins: BTreeMap<Point, Vec<usize>>,
    building_bins: BTreeMap<Point, Vec<usize>>,
    owner_chunk_buildings: BTreeMap<ChunkCoord, Vec<usize>>,
}

impl NonGridTownPlan {
    pub fn build(seed: u64, atlas: &RegionAtlas, settlement: Settlement) -> Self {
        Self::build_with_reserved(seed, atlas, settlement, &[])
    }

    pub(crate) fn build_with_reserved(
        seed: u64,
        atlas: &RegionAtlas,
        settlement: Settlement,
        reserved_obbs: &[OrientedBox],
    ) -> Self {
        let archetype = classify_archetype(seed, atlas, settlement);
        let field = TownTensorField::new(seed, atlas, settlement, archetype);

        // 1. Hierarchical hyper-streamline graph generation (Arterial -> Collector -> Local).
        let (nodes, edges) = build_street_graph(seed, atlas, settlement, archetype, &field);

        // 2. Planar half-edge cycle extraction -> blocks.
        let raw_blocks = extract_blocks(&nodes, &edges, settlement);
        let mut blocks = Vec::with_capacity(raw_blocks.len());
        let mut parcels = Vec::new();

        for (b_idx, outer) in raw_blocks.into_iter().enumerate() {
            let area = polygon_area(&outer);
            let perim = polygon_perimeter(&outer);
            let compactness = if perim > 1e-6 {
                (4.0 * PI * area / (perim * perim)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let is_sliver = area < 240.0 || compactness < 0.22;
            blocks.push(NonGridBlock {
                id: b_idx,
                vertices: outer.clone(),
                area_m2: area,
                compactness,
                is_sliver,
            });
            subdivide_block_into_parcels(
                seed,
                settlement,
                archetype,
                b_idx,
                &outer,
                is_sliver,
                &mut parcels,
            );
        }

        let metrics = compute_metrics(&nodes, &edges);

        let mut edge_bins: BTreeMap<Point, Vec<usize>> = BTreeMap::new();
        for (idx, edge) in edges.iter().enumerate() {
            let (mut min_x, mut min_y) = (f64::INFINITY, f64::INFINITY);
            let (mut max_x, mut max_y) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
            for &[x, y] in &edge.points {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
            let margin = f64::from(edge.tier.half_width_m()) + 4.0;
            let b0 = bin_point((min_x - margin) as i32, (min_y - margin) as i32);
            let b1 = bin_point((max_x + margin) as i32, (max_y + margin) as i32);
            for by in b0.y..=b1.y {
                for bx in b0.x..=b1.x {
                    edge_bins.entry(Point::new(bx, by)).or_default().push(idx);
                }
            }
        }

        let mut parcel_bins: BTreeMap<Point, Vec<usize>> = BTreeMap::new();
        for (idx, parcel) in parcels.iter().enumerate() {
            let (mut min_x, mut min_y) = (f64::INFINITY, f64::INFINITY);
            let (mut max_x, mut max_y) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
            for &[x, y] in &parcel.vertices {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
            let b0 = bin_point(min_x as i32 - 2, min_y as i32 - 2);
            let b1 = bin_point(max_x as i32 + 2, max_y as i32 + 2);
            for by in b0.y..=b1.y {
                for bx in b0.x..=b1.x {
                    parcel_bins.entry(Point::new(bx, by)).or_default().push(idx);
                }
            }
        }

        let buildings = fit_town_buildings(
            seed,
            settlement.id,
            settlement.center,
            settlement.radius,
            &blocks,
            &parcels,
            &edges,
            &edge_bins,
            reserved_obbs,
        );
        let mut plan = Self {
            settlement_id: settlement.id,
            center: settlement.center,
            radius_m: settlement.radius,
            archetype,
            nodes,
            edges,
            blocks,
            parcels,
            buildings,
            metrics,
            edge_bins,
            parcel_bins,
            building_bins: BTreeMap::new(),
            owner_chunk_buildings: BTreeMap::new(),
        };
        plan.rebuild_building_indices();
        plan
    }

    fn rebuild_building_indices(&mut self) {
        self.building_bins.clear();
        self.owner_chunk_buildings.clear();
        for (idx, b) in self.buildings.iter().enumerate() {
            let r = b.obb.half_extents[0].hypot(b.obb.half_extents[1]).ceil() as i32 + 2;
            let cx = b.obb.center[0].round() as i32;
            let cz = b.obb.center[1].round() as i32;
            let b0 = bin_point(cx - r, cz - r);
            let b1 = bin_point(cx + r, cz + r);
            for by in b0.y..=b1.y {
                for bx in b0.x..=b1.x {
                    self.building_bins
                        .entry(Point::new(bx, by))
                        .or_default()
                        .push(idx);
                }
            }
            self.owner_chunk_buildings
                .entry(b.owner_chunk())
                .or_default()
                .push(idx);
        }
    }

    pub fn buildings_owned_in_chunk(&self, coord: ChunkCoord) -> Vec<NonGridBuilding> {
        self.owner_chunk_buildings
            .get(&coord)
            .map(|list| list.iter().map(|&i| self.buildings[i]).collect())
            .unwrap_or_default()
    }

    pub fn point_blocked_by_building(
        &self,
        point: Point,
        exclude: &mut impl FnMut(&NonGridBuilding) -> bool,
    ) -> bool {
        let bin = bin_point(point.x, point.y);
        let Some(indices) = self.building_bins.get(&bin) else {
            return false;
        };
        let wx = f64::from(point.x);
        let wz = f64::from(point.y);
        for &idx in indices {
            let b = &self.buildings[idx];
            if point == b.door_world || point == b.approach_world || exclude(b) {
                continue;
            }
            if b.contains_padded(wx, wz, 0.15) {
                return true;
            }
        }
        false
    }

    pub fn edges_in_chunk(&self, coord: ChunkCoord) -> Vec<NonGridRoadEdge> {
        let o = coord.origin();
        let b0 = bin_point(o.x - 8, o.y - 8);
        let b1 = bin_point(o.x + CHUNK_SIZE + 8, o.y + CHUNK_SIZE + 8);
        let mut ids = BTreeSet::new();
        for by in b0.y..=b1.y {
            for bx in b0.x..=b1.x {
                if let Some(list) = self.edge_bins.get(&Point::new(bx, by)) {
                    ids.extend(list.iter().copied());
                }
            }
        }
        let min_x = f64::from(o.x) - 8.0;
        let min_y = f64::from(o.y) - 8.0;
        let max_x = f64::from(o.x + CHUNK_SIZE) + 8.0;
        let max_y = f64::from(o.y + CHUNK_SIZE) + 8.0;
        let pad_min_x = min_x - 12.0;
        let pad_min_y = min_y - 12.0;
        let pad_max_x = max_x + 12.0;
        let pad_max_y = max_y + 12.0;
        ids.into_iter()
            .map(|id| &self.edges[id])
            .filter(|e| {
                e.points.windows(2).any(|seg| {
                    let sx0 = seg[0][0].min(seg[1][0]);
                    let sx1 = seg[0][0].max(seg[1][0]);
                    let sy0 = seg[0][1].min(seg[1][1]);
                    let sy1 = seg[0][1].max(seg[1][1]);
                    sx1 >= pad_min_x && sx0 <= pad_max_x && sy1 >= pad_min_y && sy0 <= pad_max_y
                })
            })
            .cloned()
            .collect()
    }

    pub fn parcels_in_chunk(&self, coord: ChunkCoord) -> Vec<NonGridParcel> {
        let o = coord.origin();
        let b0 = bin_point(o.x - 4, o.y - 4);
        let b1 = bin_point(o.x + CHUNK_SIZE + 4, o.y + CHUNK_SIZE + 4);
        let mut ids = BTreeSet::new();
        for by in b0.y..=b1.y {
            for bx in b0.x..=b1.x {
                if let Some(list) = self.parcel_bins.get(&Point::new(bx, by)) {
                    ids.extend(list.iter().copied());
                }
            }
        }
        let min_x = f64::from(o.x) - 4.0;
        let min_y = f64::from(o.y) - 4.0;
        let max_x = f64::from(o.x + CHUNK_SIZE) + 4.0;
        let max_y = f64::from(o.y + CHUNK_SIZE) + 4.0;
        ids.into_iter()
            .map(|id| &self.parcels[id])
            .filter(|p| {
                p.obb.center[0] + p.obb.half_extents[0] + p.obb.half_extents[1] >= min_x
                    && p.obb.center[0] - p.obb.half_extents[0] - p.obb.half_extents[1] <= max_x
                    && p.obb.center[1] + p.obb.half_extents[0] + p.obb.half_extents[1] >= min_y
                    && p.obb.center[1] - p.obb.half_extents[0] - p.obb.half_extents[1] <= max_y
            })
            .cloned()
            .collect()
    }
}

#[derive(Default)]
pub struct NonGridTownAtlas {
    towns: Vec<NonGridTownPlan>,
    by_settlement: BTreeMap<u32, usize>,
    chunk_towns: BTreeMap<Point, Vec<usize>>,
}

impl NonGridTownAtlas {
    #[allow(dead_code)]
    pub(crate) fn build(seed: u64, atlas: &RegionAtlas) -> Self {
        Self::build_with_reserved(seed, atlas, &[])
    }

    pub(crate) fn build_with_reserved(
        seed: u64,
        atlas: &RegionAtlas,
        reserved_obbs: &[OrientedBox],
    ) -> Self {
        let mut settlements: Vec<Settlement> = atlas.settlements().to_vec();
        settlements.sort_unstable_by_key(|s| s.id);
        let towns: Vec<NonGridTownPlan> = settlements
            .par_iter()
            .map(|&s| NonGridTownPlan::build_with_reserved(seed, atlas, s, reserved_obbs))
            .collect();
        let mut by_settlement = BTreeMap::new();
        let mut chunk_towns: BTreeMap<Point, Vec<usize>> = BTreeMap::new();
        for (idx, town) in towns.iter().enumerate() {
            by_settlement.insert(town.settlement_id, idx);
            let r = town.radius_m + 32;
            let b0 = bin_point(town.center.x - r, town.center.y - r);
            let b1 = bin_point(town.center.x + r, town.center.y + r);
            for by in b0.y..=b1.y {
                for bx in b0.x..=b1.x {
                    chunk_towns.entry(Point::new(bx, by)).or_default().push(idx);
                }
            }
        }
        Self {
            towns,
            by_settlement,
            chunk_towns,
        }
    }

    pub fn towns(&self) -> &[NonGridTownPlan] {
        &self.towns
    }

    pub fn town_for_settlement(&self, settlement_id: u32) -> Option<&NonGridTownPlan> {
        self.by_settlement
            .get(&settlement_id)
            .map(|&idx| &self.towns[idx])
    }

    fn town_indices_near_chunk(&self, coord: ChunkCoord) -> BTreeSet<usize> {
        let origin = coord.origin();
        let b0 = bin_point(origin.x - 40, origin.y - 40);
        let b1 = bin_point(origin.x + CHUNK_SIZE + 40, origin.y + CHUNK_SIZE + 40);
        let mut town_ids = BTreeSet::new();
        for by in b0.y..=b1.y {
            for bx in b0.x..=b1.x {
                if let Some(indices) = self.chunk_towns.get(&Point::new(bx, by)) {
                    town_ids.extend(indices.iter().copied());
                }
            }
        }
        town_ids
    }

    pub fn road_edges_in_chunk(&self, coord: ChunkCoord) -> Vec<NonGridRoadEdge> {
        let mut out = Vec::new();
        for idx in self.town_indices_near_chunk(coord) {
            out.extend(self.towns[idx].edges_in_chunk(coord));
        }
        out
    }

    pub fn parcels_in_chunk(&self, coord: ChunkCoord) -> Vec<NonGridParcel> {
        let mut out = Vec::new();
        for idx in self.town_indices_near_chunk(coord) {
            out.extend(self.towns[idx].parcels_in_chunk(coord));
        }
        out
    }

    pub(crate) fn prune_buildings(&mut self, mut reject: impl FnMut(&NonGridBuilding) -> bool) {
        for town in &mut self.towns {
            let before = town.buildings.len();
            town.buildings.retain(|b| !reject(b));
            if town.buildings.len() != before {
                town.rebuild_building_indices();
            }
        }
    }

    pub fn buildings_in_chunk(&self, coord: ChunkCoord) -> Vec<NonGridBuilding> {
        let mut out = Vec::new();
        for idx in self.town_indices_near_chunk(coord) {
            out.extend(self.towns[idx].buildings_owned_in_chunk(coord));
        }
        out
    }

    pub fn point_blocked_by_building(
        &self,
        point: Point,
        mut exclude: impl FnMut(&NonGridBuilding) -> bool,
    ) -> bool {
        let bin = bin_point(point.x, point.y);
        let Some(indices) = self.chunk_towns.get(&bin) else {
            return false;
        };
        for &idx in indices {
            if self.towns[idx].point_blocked_by_building(point, &mut exclude) {
                return true;
            }
        }
        false
    }

    pub fn point_inside_town_core(&self, point: Point, margin_m: f64) -> bool {
        let bin = bin_point(point.x, point.y);
        let Some(indices) = self.chunk_towns.get(&bin) else {
            return false;
        };
        let px = f64::from(point.x);
        let pz = f64::from(point.y);
        for &idx in indices {
            let town = &self.towns[idx];
            let r = f64::from(town.radius_m) + margin_m;
            let dx = px - f64::from(town.center.x);
            let dz = pz - f64::from(town.center.y);
            if dx * dx + dz * dz <= r * r {
                return true;
            }
        }
        false
    }
}

fn obb_to_world(obb: OrientedBox, lx: f64, lz: f64) -> [f64; 2] {
    let c = obb.angle_rad.cos();
    let s = obb.angle_rad.sin();
    [
        obb.center[0] + lx * c - lz * s,
        obb.center[1] + lx * s + lz * c,
    ]
}

fn obb_corners(obb: OrientedBox) -> [[f64; 2]; 4] {
    let (hw, hd) = (obb.half_extents[0], obb.half_extents[1]);
    [
        obb_to_world(obb, -hw, -hd),
        obb_to_world(obb, hw, -hd),
        obb_to_world(obb, hw, hd),
        obb_to_world(obb, -hw, hd),
    ]
}

fn obb_samples(obb: OrientedBox) -> [[f64; 2]; 9] {
    let (hw, hd) = (obb.half_extents[0], obb.half_extents[1]);
    [
        obb.center,
        obb_to_world(obb, -hw, -hd),
        obb_to_world(obb, hw, -hd),
        obb_to_world(obb, hw, hd),
        obb_to_world(obb, -hw, hd),
        obb_to_world(obb, 0.0, -hd),
        obb_to_world(obb, 0.0, hd),
        obb_to_world(obb, -hw, 0.0),
        obb_to_world(obb, hw, 0.0),
    ]
}

fn obb_overlaps(a: OrientedBox, b: OrientedBox, pad: f64) -> bool {
    let max_r = a.half_extents[0].hypot(a.half_extents[1])
        + b.half_extents[0].hypot(b.half_extents[1])
        + pad;
    let dx = b.center[0] - a.center[0];
    let dz = b.center[1] - a.center[1];
    if dx * dx + dz * dz > max_r * max_r {
        return false;
    }
    let a_c = obb_corners(a);
    let b_c = obb_corners(b);
    let (ac, as_) = (a.angle_rad.cos(), a.angle_rad.sin());
    let (bc, bs) = (b.angle_rad.cos(), b.angle_rad.sin());
    for [ax, az] in [[ac, as_], [-as_, ac], [bc, bs], [-bs, bc]] {
        let (mut a_min, mut a_max) = (f64::INFINITY, f64::NEG_INFINITY);
        for [px, pz] in a_c {
            let p = px * ax + pz * az;
            a_min = a_min.min(p);
            a_max = a_max.max(p);
        }
        let (mut b_min, mut b_max) = (f64::INFINITY, f64::NEG_INFINITY);
        for [px, pz] in b_c {
            let p = px * ax + pz * az;
            b_min = b_min.min(p);
            b_max = b_max.max(p);
        }
        if a_max + pad <= b_min || b_max + pad <= a_min {
            return false;
        }
    }
    true
}

fn hash_non_grid_parcel(seed: u64, settlement_id: u32, parcel: &NonGridParcel) -> u64 {
    let mut h = seed
        ^ u64::from(settlement_id).wrapping_mul(0xd1b5_4a32_d192_ed03)
        ^ (parcel.block_id as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (parcel.id as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9)
        ^ ((parcel.obb.center[0] * 100.0).round() as i64 as u64)
            .wrapping_mul(0x94d0_49bb_1331_11eb)
        ^ ((parcel.obb.center[1] * 100.0).round() as i64 as u64);
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

fn point_in_poly_2d(pt: [f64; 2], poly: &[[f64; 2]]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let (px, pz) = (pt[0], pt[1]);
    let mut inside = false;
    let mut j = poly.len() - 1;
    for (i, &[xi, zi]) in poly.iter().enumerate() {
        let [xj, zj] = poly[j];
        if ((zi > pz) != (zj > pz)) && px < (xj - xi) * (pz - zi) / (zj - zi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn pt_seg_dist_sq_2d(px: f64, pz: f64, ax: f64, az: f64, bx: f64, bz: f64) -> f64 {
    let abx = bx - ax;
    let abz = bz - az;
    let denom = abx * abx + abz * abz;
    let t = if denom <= 1e-9 {
        0.0
    } else {
        ((px - ax) * abx + (pz - az) * abz) / denom
    }
    .clamp(0.0, 1.0);
    let dx = px - (ax + abx * t);
    let dz = pz - (az + abz * t);
    dx * dx + dz * dz
}

fn obb_clears_town_edges(
    obb: OrientedBox,
    edges: &[NonGridRoadEdge],
    edge_bins: &BTreeMap<Point, Vec<usize>>,
) -> bool {
    let max_rad = obb.half_extents[0].hypot(obb.half_extents[1]);
    let pad = max_rad.ceil() as i32 + 12;
    let cx = obb.center[0].round() as i32;
    let cz = obb.center[1].round() as i32;
    let b0 = bin_point(cx - pad, cz - pad);
    let b1 = bin_point(cx + pad, cz + pad);
    let samples = obb_samples(obb);
    let mut tested = BTreeSet::new();
    for by in b0.y..=b1.y {
        for bx in b0.x..=b1.x {
            let Some(list) = edge_bins.get(&Point::new(bx, by)) else {
                continue;
            };
            for &eid in list {
                if !tested.insert(eid) {
                    continue;
                }
                let edge = &edges[eid];
                let walk_w = if edge.tier == RoadTier::Alley {
                    0.0
                } else {
                    1.45
                };
                let min_clear = f64::from(edge.tier.half_width_m()) + walk_w + 0.85;
                let min_clear_sq = min_clear * min_clear;
                let broad = min_clear + max_rad;
                let broad_sq = broad * broad;
                for seg in edge.points.windows(2) {
                    let (ax, az) = (seg[0][0], seg[0][1]);
                    let (bx, bz) = (seg[1][0], seg[1][1]);
                    if pt_seg_dist_sq_2d(obb.center[0], obb.center[1], ax, az, bx, bz) > broad_sq {
                        continue;
                    }
                    if samples
                        .iter()
                        .any(|&[sx, sz]| pt_seg_dist_sq_2d(sx, sz, ax, az, bx, bz) < min_clear_sq)
                    {
                        return false;
                    }
                }
            }
        }
    }
    true
}

fn front_side_and_door(parcel: &NonGridParcel, obb: OrientedBox) -> (u8, Point, Point) {
    let (a, b) = parcel.frontage_edge;
    let dx = 0.5 * (a[0] + b[0]) - obb.center[0];
    let dz = 0.5 * (a[1] + b[1]) - obb.center[1];
    let c = obb.angle_rad.cos();
    let s = obb.angle_rad.sin();
    let lx = dx * c + dz * s;
    let lz = -dx * s + dz * c;
    let (hw, hd) = (obb.half_extents[0], obb.half_extents[1]);
    let (side, d_loc, a_loc) = if lx.abs() / hw.max(0.1) >= lz.abs() / hd.max(0.1) {
        if lx >= 0.0 {
            (0u8, [hw + 0.1, 0.0], [hw + 1.4, 0.0])
        } else {
            (1u8, [-hw - 0.1, 0.0], [-hw - 1.4, 0.0])
        }
    } else if lz >= 0.0 {
        (2u8, [0.0, hd + 0.1], [0.0, hd + 1.4])
    } else {
        (3u8, [0.0, -hd - 0.1], [0.0, -hd - 1.4])
    };
    let dw = obb_to_world(obb, d_loc[0], d_loc[1]);
    let aw = obb_to_world(obb, a_loc[0], a_loc[1]);
    (
        side,
        Point::new(dw[0].round() as i32, dw[1].round() as i32),
        Point::new(aw[0].round() as i32, aw[1].round() as i32),
    )
}

#[allow(clippy::too_many_arguments)]
fn fit_town_buildings(
    seed: u64,
    settlement_id: u32,
    town_center: Point,
    town_radius_m: i32,
    blocks: &[NonGridBlock],
    parcels: &[NonGridParcel],
    edges: &[NonGridRoadEdge],
    edge_bins: &BTreeMap<Point, Vec<usize>>,
    reserved_obbs: &[OrientedBox],
) -> Vec<NonGridBuilding> {
    let block_centers: BTreeMap<usize, Point> = blocks
        .iter()
        .map(|b| {
            if b.vertices.is_empty() {
                (b.id, town_center)
            } else {
                let n = b.vertices.len() as f64;
                let sx: f64 = b.vertices.iter().map(|v| v[0]).sum();
                let sz: f64 = b.vertices.iter().map(|v| v[1]).sum();
                (
                    b.id,
                    Point::new((sx / n).round() as i32, (sz / n).round() as i32),
                )
            }
        })
        .collect();
    let mut order: Vec<usize> = (0..parcels.len()).collect();
    order.sort_by_key(|&i| {
        let p = &parcels[i];
        (
            (p.obb.center[0] * 100.0).round() as i64,
            (p.obb.center[1] * 100.0).round() as i64,
            p.block_id,
            p.id,
        )
    });
    let mut out: Vec<NonGridBuilding> = Vec::new();
    let mut spatial: BTreeMap<Point, Vec<usize>> = BTreeMap::new();
    for pi in order {
        let parcel = &parcels[pi];
        let (min_span, max_w, max_d) = match parcel.use_kind {
            ParcelUse::Residential => (2.8_f64, 6.6_f64, 4.8_f64),
            ParcelUse::Commercial => (3.2, 8.6, 6.6),
            ParcelUse::Civic => (3.8, 9.8, 7.4),
            ParcelUse::PocketPark => continue,
        };
        let raw_w = parcel.obb.half_extents[0];
        let raw_d = parcel.obb.half_extents[1];
        if raw_w.min(raw_d) < 3.6 {
            continue;
        }
        let mut chosen = None;
        for factor in [0.70_f64, 0.56, 0.44] {
            let (hw, hd) = if raw_w >= raw_d {
                ((raw_w * factor).min(max_w), (raw_d * factor).min(max_d))
            } else {
                ((raw_w * factor).min(max_d), (raw_d * factor).min(max_w))
            };
            if hw < min_span || hd < min_span {
                continue;
            }
            let cand = OrientedBox {
                center: parcel.obb.center,
                half_extents: [hw, hd],
                angle_rad: parcel.obb.angle_rad,
            };
            if !obb_samples(cand)
                .iter()
                .all(|&pt| point_in_poly_2d(pt, &parcel.vertices))
            {
                continue;
            }
            if !obb_clears_town_edges(cand, edges, edge_bins) {
                continue;
            }
            if reserved_obbs
                .iter()
                .any(|&res| obb_overlaps(cand, res, 4.0))
            {
                continue;
            }
            chosen = Some(cand);
            break;
        }
        let Some(obb) = chosen else {
            continue;
        };
        let r = obb.half_extents[0].hypot(obb.half_extents[1]).ceil() as i32 + 2;
        let cx = obb.center[0].round() as i32;
        let cz = obb.center[1].round() as i32;
        let b0 = bin_point(cx - r, cz - r);
        let b1 = bin_point(cx + r, cz + r);
        let mut collides = false;
        'chk: for by in b0.y..=b1.y {
            for bx in b0.x..=b1.x {
                if let Some(list) = spatial.get(&Point::new(bx, by))
                    && list.iter().any(|&oi| obb_overlaps(obb, out[oi].obb, 0.65))
                {
                    collides = true;
                    break 'chk;
                }
            }
        }
        if collides {
            continue;
        }
        let style_hash = hash_non_grid_parcel(seed, settlement_id, parcel);
        let storeys = match parcel.use_kind {
            ParcelUse::Residential => 1 + ((style_hash >> 4) % 2) as u8,
            ParcelUse::Commercial => 2 + ((style_hash >> 6) % 3) as u8,
            ParcelUse::Civic => 2 + ((style_hash >> 8) % 2) as u8,
            ParcelUse::PocketPark => 0,
        };
        let parcel_center = Point::new(cx, cz);
        let block_center = block_centers
            .get(&parcel.block_id)
            .copied()
            .unwrap_or(parcel_center);
        let identity = crate::design::resolve_non_grid_identity(
            seed,
            town_center,
            town_radius_m,
            settlement_id,
            parcel.block_id,
            block_center,
            parcel.id,
            parcel_center,
            parcel.use_kind == ParcelUse::Residential,
            parcel.use_kind == ParcelUse::Civic,
        );
        let (front_side, door_world, approach_world) = front_side_and_door(parcel, obb);
        let idx = out.len();
        out.push(NonGridBuilding {
            id: style_hash,
            settlement_id,
            block_id: parcel.block_id,
            parcel_id: parcel.id,
            use_kind: parcel.use_kind,
            obb,
            front_side,
            storeys,
            style_hash,
            door_world,
            approach_world,
            identity,
        });
        for by in b0.y..=b1.y {
            for bx in b0.x..=b1.x {
                spatial.entry(Point::new(bx, by)).or_default().push(idx);
            }
        }
    }
    out
}

fn bin_point(x: i32, y: i32) -> Point {
    Point::new(x.div_euclid(BIN_SIZE_M), y.div_euclid(BIN_SIZE_M))
}

fn classify_archetype(seed: u64, atlas: &RegionAtlas, settlement: Settlement) -> TownArchetype {
    let h = sample(
        seed,
        NON_GRID_SALT,
        settlement.center.x,
        settlement.center.y,
    );
    let near_river = atlas.rivers().iter().any(|r| {
        point_to_segment_dist(
            [
                f64::from(settlement.center.x),
                f64::from(settlement.center.y),
            ],
            [f64::from(r.from.x), f64::from(r.from.y)],
            [f64::from(r.to.x), f64::from(r.to.y)],
        ) <= f64::from(settlement.radius) + 180.0
    });
    let slope = atlas.terrain_slope_permille(settlement.center);
    match settlement.kind {
        SettlementKind::Metro => TownArchetype::MetroHybrid,
        SettlementKind::Regional => {
            if near_river && (h & 1) == 0 {
                TownArchetype::RiverBendPort
            } else {
                TownArchetype::RailJunctionTown
            }
        }
        SettlementKind::Town => {
            if near_river {
                TownArchetype::RiverBendPort
            } else if h.is_multiple_of(3) {
                TownArchetype::HistoricMarketTown
            } else if h % 3 == 1 {
                TownArchetype::RailJunctionTown
            } else {
                TownArchetype::MetroHybrid
            }
        }
        SettlementKind::Village => {
            if slope >= 75 {
                TownArchetype::HillsideVillage
            } else if h & 1 == 0 {
                TownArchetype::SuburbanPod
            } else {
                TownArchetype::HistoricMarketTown
            }
        }
    }
}

struct GridPatch {
    center: [f64; 2],
    angle: f64,
    sigma: f64,
    weight: f64,
}

struct TownTensorField<'a> {
    seed: u64,
    atlas: &'a RegionAtlas,
    center: [f64; 2],
    radius: f64,
    archetype: TownArchetype,
    patches: Vec<GridPatch>,
    river_segs: Vec<([f64; 2], [f64; 2])>,
}

impl<'a> TownTensorField<'a> {
    fn new(
        seed: u64,
        atlas: &'a RegionAtlas,
        settlement: Settlement,
        archetype: TownArchetype,
    ) -> Self {
        let cx = f64::from(settlement.center.x);
        let cy = f64::from(settlement.center.y);
        let radius = f64::from(settlement.radius.max(120));
        let h = sample(
            seed,
            NON_GRID_SALT ^ 0x11,
            settlement.center.x,
            settlement.center.y,
        );
        let base_rot = ((h % 360) as f64) * (PI / 180.0);
        // Distinct collided rotated survey grids (18..42 deg relative offsets) so φ never snaps to 1.0.
        let offsets = [
            (0.0, 0.0, base_rot + 0.31, 0.45 * radius, 0.9),
            (
                0.42 * radius,
                0.25 * radius,
                base_rot + 0.96,
                0.42 * radius,
                1.05,
            ),
            (
                -0.38 * radius,
                -0.28 * radius,
                base_rot - 0.58,
                0.42 * radius,
                1.0,
            ),
        ];
        let patches = offsets
            .into_iter()
            .map(|(ox, oy, angle, sigma, weight)| GridPatch {
                center: [cx + ox, cy + oy],
                angle,
                sigma: sigma.max(60.0),
                weight,
            })
            .collect();

        let search_r = radius + 280.0;
        let river_segs = atlas
            .rivers()
            .iter()
            .filter_map(|r| {
                let a = [f64::from(r.from.x), f64::from(r.from.y)];
                let b = [f64::from(r.to.x), f64::from(r.to.y)];
                (point_to_segment_dist([cx, cy], a, b) <= search_r).then_some((a, b))
            })
            .collect();

        Self {
            seed,
            atlas,
            center: [cx, cy],
            radius,
            archetype,
            patches,
            river_segs,
        }
    }

    fn eval(&self, p: [f64; 2]) -> Tensor2 {
        let mut total = Tensor2::ZERO;

        // 1. Multi-grid collided survey patches (RBF blend).
        let grid_gain = match self.archetype {
            TownArchetype::MetroHybrid | TownArchetype::RailJunctionTown => 1.0,
            TownArchetype::RiverBendPort => 0.75,
            TownArchetype::HistoricMarketTown | TownArchetype::SuburbanPod => 0.55,
            TownArchetype::HillsideVillage => 0.45,
        };
        for patch in &self.patches {
            let d2 = dist_sq(p, patch.center);
            let w = patch.weight * grid_gain * (-d2 / (2.0 * patch.sigma * patch.sigma)).exp();
            total = total + Tensor2::from_angle(patch.angle, w);
        }

        // 2. Radial / Ring basis around town hub.
        let dx = p[0] - self.center[0];
        let dy = p[1] - self.center[1];
        let r = dx.hypot(dy);
        if r > 4.0 {
            let radial_theta = dy.atan2(dx);
            let ring_weight = match self.archetype {
                TownArchetype::HistoricMarketTown => 1.25 * (-r / (0.65 * self.radius)).exp(),
                TownArchetype::MetroHybrid => 0.95 * (-r / (0.60 * self.radius)).exp(),
                TownArchetype::SuburbanPod => 0.85,
                _ => 0.55 * (-r / (0.70 * self.radius)).exp(),
            };
            total = total + Tensor2::from_angle(radial_theta, ring_weight);
        }

        // 3. River / shoreline tangent basis.
        if !self.river_segs.is_empty() {
            let mut best_d = f64::INFINITY;
            let mut best_tan = [1.0, 0.0];
            for &(a, b) in &self.river_segs {
                let d = point_to_segment_dist(p, a, b);
                if d < best_d {
                    best_d = d;
                    let tx = b[0] - a[0];
                    let ty = b[1] - a[1];
                    let n = tx.hypot(ty).max(1.0);
                    best_tan = [tx / n, ty / n];
                }
            }
            if best_d < 240.0 {
                let w = 1.65 * (-(best_d / 115.0).powi(2)).exp();
                let theta = best_tan[1].atan2(best_tan[0]);
                total = total + Tensor2::from_angle(theta, w);
            }
        }

        // 4. DEM slope contour basis (hug elevation contours on hillsides).
        let pt = Point::new(p[0].round() as i32, p[1].round() as i32);
        let h_w = f64::from(self.atlas.base_height_cm(Point::new(pt.x - 8, pt.y)));
        let h_e = f64::from(self.atlas.base_height_cm(Point::new(pt.x + 8, pt.y)));
        let h_n = f64::from(self.atlas.base_height_cm(Point::new(pt.x, pt.y - 8)));
        let h_s = f64::from(self.atlas.base_height_cm(Point::new(pt.x, pt.y + 8)));
        let gx = (h_e - h_w) / 1600.0;
        let gy = (h_s - h_n) / 1600.0;
        let slope = gx.hypot(gy);
        if slope > 0.045 {
            let contour_theta = gx.atan2(-gy);
            let w = ((slope - 0.045) / 0.12).clamp(0.0, 1.0) * 1.35;
            total = total + Tensor2::from_angle(contour_theta, w);
        }

        // 5. Low-frequency deterministic curl angle warp (±14 deg) for organic deflection.
        let warp = ((p[0] * 0.0085 + (self.seed & 0xff) as f64 * 0.13).sin()
            * (p[1] * 0.0091 + ((self.seed >> 8) & 0xff) as f64 * 0.17).cos())
            * (14.0 * PI / 180.0);
        let theta = total.major_angle() + warp;
        Tensor2::from_angle(theta, total.magnitude().max(0.1))
    }
}

struct GraphBuilder {
    nodes: Vec<[f64; 2]>,
    edges: Vec<(usize, usize, RoadTier, Vec<[f64; 2]>)>,
}

impl GraphBuilder {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            edges: Vec::new(),
        }
    }

    fn add_or_snap_node(&mut self, pos: [f64; 2], snap_r: f64) -> usize {
        let r2 = snap_r * snap_r;
        let mut best: Option<(f64, usize)> = None;
        for (i, &n) in self.nodes.iter().enumerate() {
            let d2 = dist_sq(n, pos);
            if d2 <= r2 && best.is_none_or(|(bd, _)| d2 < bd) {
                best = Some((d2, i));
            }
        }
        if let Some((_, idx)) = best {
            idx
        } else {
            let id = self.nodes.len();
            self.nodes.push(pos);
            id
        }
    }

    fn add_edge(&mut self, from: usize, to: usize, tier: RoadTier, mut points: Vec<[f64; 2]>) {
        if from == to || points.len() < 2 {
            return;
        }
        points[0] = self.nodes[from];
        let last = points.len() - 1;
        points[last] = self.nodes[to];
        if points.windows(2).map(|w| hypot2(w[0], w[1])).sum::<f64>() < 3.0 {
            return;
        }
        self.edges.push((from, to, tier, points));
    }

    /// Find closest point on any existing edge segment; returns `(edge_idx, seg_idx, t, proj_pt, dist)`.
    fn nearest_edge_point(
        &self,
        pos: [f64; 2],
        skip_node: Option<usize>,
    ) -> Option<(usize, usize, f64, [f64; 2], f64)> {
        let mut best: Option<(usize, usize, f64, [f64; 2], f64)> = None;
        for (e_idx, &(u, v, _, ref pts)) in self.edges.iter().enumerate() {
            if let Some(sn) = skip_node
                && (u == sn || v == sn)
                && pts.len() <= 2
            {
                continue;
            }
            for (s_idx, w) in pts.windows(2).enumerate() {
                let (t, proj, dist) = project_onto_segment(pos, w[0], w[1]);
                if best.is_none_or(|(_, _, _, _, bd)| dist < bd) {
                    best = Some((e_idx, s_idx, t, proj, dist));
                }
            }
        }
        best
    }

    fn split_edge_at(&mut self, e_idx: usize, s_idx: usize, proj: [f64; 2], snap_r: f64) -> usize {
        let (u, v, tier, pts) = self.edges[e_idx].clone();
        if hypot2(proj, self.nodes[u]) <= snap_r {
            return u;
        }
        if hypot2(proj, self.nodes[v]) <= snap_r {
            return v;
        }
        let new_node = self.add_or_snap_node(proj, snap_r * 0.6);
        if new_node == u || new_node == v {
            return new_node;
        }
        let mut left_pts = pts[..=s_idx].to_vec();
        left_pts.push(self.nodes[new_node]);
        let mut right_pts = vec![self.nodes[new_node]];
        right_pts.extend_from_slice(&pts[s_idx + 1..]);
        self.edges[e_idx] = (u, new_node, tier, left_pts);
        self.edges.push((new_node, v, tier, right_pts));
        new_node
    }
}

fn build_street_graph(
    seed: u64,
    atlas: &RegionAtlas,
    settlement: Settlement,
    archetype: TownArchetype,
    field: &TownTensorField<'_>,
) -> (Vec<NonGridNode>, Vec<NonGridRoadEdge>) {
    let cx = f64::from(settlement.center.x);
    let cy = f64::from(settlement.center.y);
    let radius = f64::from(settlement.radius.max(110));
    let h = sample(
        seed,
        NON_GRID_SALT ^ 0x22,
        settlement.center.x,
        settlement.center.y,
    );
    let phase = ((h % 360) as f64) * (PI / 180.0);

    let mut gb = GraphBuilder::new();
    let dry = |p: [f64; 2]| {
        let pt = Point::new(p[0].round() as i32, p[1].round() as i32);
        atlas.sample(pt).is_some_and(|s| !s.water)
    };

    // Tier 0: Inner market polygon + orbital arterial ring (multi-angular, never 0°/90° grid).
    let ring_count = match settlement.kind {
        SettlementKind::Metro => 14,
        SettlementKind::Regional => 12,
        SettlementKind::Town => 10,
        SettlementKind::Village => 8,
    };
    let ring_r = (radius * 0.66).clamp(72.0, 320.0);
    let core_r = (radius * 0.22).clamp(24.0, 74.0);
    let core_count = (ring_count / 2).max(5);

    let mut core_nodes = Vec::with_capacity(core_count);
    for i in 0..core_count {
        let a = phase + 0.23 + (i as f64) * TAU / (core_count as f64);
        let jitter = 1.0 + 0.14 * ((i as f64 * 2.1 + phase).sin());
        let p = [
            cx + core_r * jitter * a.cos(),
            cy + core_r * jitter * a.sin(),
        ];
        core_nodes.push(gb.add_or_snap_node(p, 4.0));
    }
    for i in 0..core_count {
        let a = core_nodes[i];
        let b = core_nodes[(i + 1) % core_count];
        gb.add_edge(a, b, RoadTier::Arterial, vec![gb.nodes[a], gb.nodes[b]]);
    }

    let mut ring_nodes = Vec::with_capacity(ring_count);
    for i in 0..ring_count {
        let a = phase + (i as f64) * TAU / (ring_count as f64);
        let mod_r = ring_r * (1.0 + 0.12 * (2.0 * a + phase).sin() + 0.07 * (3.0 * a).cos());
        let p = [cx + mod_r * a.cos(), cy + mod_r * a.sin()];
        ring_nodes.push(gb.add_or_snap_node(p, 5.0));
    }
    for i in 0..ring_count {
        let a = ring_nodes[i];
        let b = ring_nodes[(i + 1) % ring_count];
        let pa = gb.nodes[a];
        let pb = gb.nodes[b];
        let mid = [
            0.5 * (pa[0] + pb[0]) + (pa[1] - pb[1]) * 0.08,
            0.5 * (pa[1] + pb[1]) + (pb[0] - pa[0]) * 0.08,
        ];
        gb.add_edge(a, b, RoadTier::Arterial, vec![pa, mid, pb]);
    }

    // Radial arterial spokes linking inner core -> orbital ring -> outer town edge.
    let spoke_count = match settlement.kind {
        SettlementKind::Metro => 6,
        SettlementKind::Regional => 5,
        SettlementKind::Town => 4,
        SettlementKind::Village => 3,
    };
    for s in 0..spoke_count {
        let c_idx = (s * core_count) / spoke_count;
        let r_idx = (s * ring_count) / spoke_count;
        let cn = core_nodes[c_idx];
        let rn = ring_nodes[r_idx];
        let pc = gb.nodes[cn];
        let pr = gb.nodes[rn];
        let mid = [
            0.5 * (pc[0] + pr[0]) + (pr[1] - pc[1]) * 0.06,
            0.5 * (pc[1] + pr[1]) + (pc[0] - pr[0]) * 0.06,
        ];
        gb.add_edge(cn, rn, RoadTier::Arterial, vec![pc, mid, pr]);
    }

    // Tier 1: RK4 Hyper-streamline Collectors seeded from ring/core/spoke nodes.
    let max_r2 = (radius * 0.94).powi(2);
    let collector_step = 9.0;
    let collector_max_steps = match settlement.kind {
        SettlementKind::Metro => 36,
        SettlementKind::Regional => 28,
        SettlementKind::Town => 22,
        SettlementKind::Village => 14,
    };
    let seed_nodes: Vec<usize> = (0..gb.nodes.len()).collect();
    for (idx, &start_node) in seed_nodes.iter().enumerate() {
        for use_minor in [false, true] {
            if settlement.kind == SettlementKind::Village && use_minor && idx % 2 == 1 {
                continue;
            }
            trace_streamline(
                &mut gb,
                field,
                [cx, cy],
                max_r2,
                start_node,
                use_minor,
                RoadTier::Collector,
                collector_step,
                collector_max_steps,
                14.0,
                false,
                &dry,
            );
        }
    }

    // Tier 2: Local streets & Suburban cul-de-sac spurs seeded at collector midpoints.
    let local_step = 7.5;
    let local_seeds: Vec<(usize, [f64; 2])> = gb
        .edges
        .iter()
        .enumerate()
        .filter(|(i, _)| i % 2 == 0)
        .filter_map(|(_, (_, _, _, pts))| {
            if pts.len() < 2 {
                return None;
            }
            let m = pts[pts.len() / 2];
            Some((0, m))
        })
        .take(match settlement.kind {
            SettlementKind::Metro => 28,
            SettlementKind::Regional => 20,
            SettlementKind::Town => 14,
            SettlementKind::Village => 8,
        })
        .collect();

    for (k, (_, seed_pt)) in local_seeds.into_iter().enumerate() {
        let start_node = if let Some((e_idx, s_idx, _, proj, dist)) =
            gb.nearest_edge_point(seed_pt, None)
            && dist < 12.0
        {
            gb.split_edge_at(e_idx, s_idx, proj, 4.0)
        } else {
            gb.add_or_snap_node(seed_pt, 5.0)
        };
        let is_cul_de_sac = matches!(
            archetype,
            TownArchetype::SuburbanPod
                | TownArchetype::HillsideVillage
                | TownArchetype::MetroHybrid
        ) && (k % 3 == 0);
        let max_steps = if is_cul_de_sac { 8 } else { 18 };
        trace_streamline(
            &mut gb,
            field,
            [cx, cy],
            max_r2,
            start_node,
            k % 2 == 0,
            RoadTier::Local,
            local_step,
            max_steps,
            11.0,
            is_cul_de_sac,
            &dry,
        );
    }

    // Planar graph cleanup: split crossing edges & weld close vertices.
    planar_cleanup(&mut gb);

    // Compute final degrees.
    let mut degrees = vec![0usize; gb.nodes.len()];
    for &(u, v, _, _) in &gb.edges {
        degrees[u] += 1;
        degrees[v] += 1;
    }
    let nodes = gb
        .nodes
        .into_iter()
        .enumerate()
        .map(|(id, pos)| NonGridNode {
            id,
            pos,
            degree: degrees[id],
        })
        .collect();
    let edges = gb
        .edges
        .into_iter()
        .enumerate()
        .map(|(id, (from, to, tier, points))| NonGridRoadEdge {
            id,
            from,
            to,
            tier,
            points,
        })
        .collect();
    (nodes, edges)
}

#[allow(clippy::too_many_arguments)]
fn trace_streamline(
    gb: &mut GraphBuilder,
    field: &TownTensorField<'_>,
    center: [f64; 2],
    max_r2: f64,
    start_node: usize,
    use_minor: bool,
    tier: RoadTier,
    step: f64,
    max_steps: usize,
    snap_dist: f64,
    allow_dead_end: bool,
    dry: &impl Fn([f64; 2]) -> bool,
) {
    let start_pos = gb.nodes[start_node];
    let t0 = field.eval(start_pos);
    let mut dir = if use_minor {
        t0.minor_dir()
    } else {
        t0.major_dir()
    };
    // Point outward or tangent cleanly away from start.
    if dot2(dir, [start_pos[0] - center[0], start_pos[1] - center[1]]) < 0.0 && max_steps > 10 {
        dir = [-dir[0], -dir[1]];
    }

    let mut pts = vec![start_pos];
    let mut cur = start_pos;
    let mut end_node: Option<usize> = None;

    for step_idx in 0..max_steps {
        let next = rk4_step(field, cur, dir, step, use_minor);
        let d2 = dist_sq(next, center);
        if d2 > max_r2 || !dry(next) {
            break;
        }
        let ndir = unit2([next[0] - cur[0], next[1] - cur[1]]);
        dir = ndir;

        if step_idx >= 2
            && let Some((e_idx, s_idx, _, proj, dist)) =
                gb.nearest_edge_point(next, Some(start_node))
            && dist <= snap_dist
        {
            let target = gb.split_edge_at(e_idx, s_idx, proj, 4.5);
            if target != start_node {
                pts.push(gb.nodes[target]);
                end_node = Some(target);
            }
            break;
        }
        pts.push(next);
        cur = next;
    }

    if let Some(target) = end_node {
        gb.add_edge(start_node, target, tier, pts);
    } else if allow_dead_end && pts.len() >= 4 {
        let leaf = gb.add_or_snap_node(cur, 4.0);
        gb.add_edge(start_node, leaf, tier, pts);
    }
}

fn rk4_step(
    field: &TownTensorField<'_>,
    pos: [f64; 2],
    prev_dir: [f64; 2],
    h: f64,
    use_minor: bool,
) -> [f64; 2] {
    let sample_dir = |p: [f64; 2], ref_dir: [f64; 2]| -> [f64; 2] {
        let t = field.eval(p);
        let d = if use_minor {
            t.minor_dir()
        } else {
            t.major_dir()
        };
        if dot2(d, ref_dir) < 0.0 {
            [-d[0], -d[1]]
        } else {
            d
        }
    };
    let k1 = sample_dir(pos, prev_dir);
    let k2 = sample_dir([pos[0] + 0.5 * h * k1[0], pos[1] + 0.5 * h * k1[1]], k1);
    let k3 = sample_dir([pos[0] + 0.5 * h * k2[0], pos[1] + 0.5 * h * k2[1]], k2);
    let k4 = sample_dir([pos[0] + h * k3[0], pos[1] + h * k3[1]], k3);
    let vx = (k1[0] + 2.0 * k2[0] + 2.0 * k3[0] + k4[0]) / 6.0;
    let vy = (k1[1] + 2.0 * k2[1] + 2.0 * k3[1] + k4[1]) / 6.0;
    let u = unit2([vx, vy]);
    [pos[0] + h * u[0], pos[1] + h * u[1]]
}

fn push_distinct_pt(pts: &mut Vec<[f64; 2]>, pt: [f64; 2]) {
    if pts
        .last()
        .is_none_or(|&prev| (prev[0] - pt[0]).hypot(prev[1] - pt[1]) > 0.05)
    {
        pts.push(pt);
    }
}

fn planar_cleanup(gb: &mut GraphBuilder) {
    // Split crossing edges at intersection points (bounded, spin-free, deterministic).
    let mut skipped_pairs: BTreeSet<(usize, usize)> = BTreeSet::new();
    for _pass in 0..48 {
        let n_edges = gb.edges.len();
        let mut split_found: Option<(usize, usize, usize, usize, [f64; 2])> = None;
        'outer: for i in 0..n_edges {
            let (u1, v1, _, ref pts1) = gb.edges[i];
            for (j, (u2, v2, _, pts2)) in gb.edges.iter().enumerate().take(n_edges).skip(i + 1) {
                let (u2, v2) = (*u2, *v2);
                if u1 == u2 || u1 == v2 || v1 == u2 || v1 == v2 || skipped_pairs.contains(&(i, j)) {
                    continue;
                }
                for (s1, w1) in pts1.windows(2).enumerate() {
                    for (s2, w2) in pts2.windows(2).enumerate() {
                        if let Some(ix) = segment_intersection(w1[0], w1[1], w2[0], w2[1]) {
                            split_found = Some((i, s1, j, s2, ix));
                            break 'outer;
                        }
                    }
                }
            }
        }
        let Some((e1, s1, e2, s2, ix)) = split_found else {
            break;
        };
        let node_ix = gb.add_or_snap_node(ix, 3.0);
        let snap_pt = gb.nodes[node_ix];
        let split_one = |gb: &mut GraphBuilder, e_idx: usize, s_idx: usize| -> bool {
            let (u, v, tier, pts) = gb.edges[e_idx].clone();
            if node_ix == u || node_ix == v {
                return false;
            }
            let mut left = Vec::with_capacity(s_idx + 2);
            for &p in &pts[..=s_idx] {
                push_distinct_pt(&mut left, p);
            }
            push_distinct_pt(&mut left, snap_pt);
            let mut right = vec![snap_pt];
            for &p in &pts[s_idx + 1..] {
                push_distinct_pt(&mut right, p);
            }
            if left.len() < 2 || right.len() < 2 {
                return false;
            }
            gb.edges[e_idx] = (u, node_ix, tier, left);
            gb.edges.push((node_ix, v, tier, right));
            true
        };
        let did_split = if e1 < e2 {
            let b = split_one(gb, e2, s2);
            let a = split_one(gb, e1, s1);
            a || b
        } else {
            let a = split_one(gb, e1, s1);
            let b = split_one(gb, e2, s2);
            a || b
        };
        if !did_split {
            skipped_pairs.insert((e1.min(e2), e1.max(e2)));
        }
    }

    // Deduplicate undirected pairs (u, v), stably preferring higher-priority road tiers.
    gb.edges.sort_by_key(|e| e.2);
    let mut seen: BTreeSet<(usize, usize)> = BTreeSet::new();
    gb.edges.retain(|&(u, v, _, ref pts)| {
        if u == v || pts.len() < 2 {
            return false;
        }
        let key = if u < v { (u, v) } else { (v, u) };
        seen.insert(key)
    });
}

fn extract_blocks(
    nodes: &[NonGridNode],
    edges: &[NonGridRoadEdge],
    settlement: Settlement,
) -> Vec<Vec<[f64; 2]>> {
    // Peel degree <= 1 nodes on a working edge list so half-edge cycle tracing only walks closed cycles.
    let mut active: Vec<(usize, usize, Vec<[f64; 2]>)> = edges
        .iter()
        .map(|e| (e.from, e.to, e.points.clone()))
        .collect();
    loop {
        let mut deg = vec![0usize; nodes.len()];
        for &(u, v, _) in &active {
            deg[u] += 1;
            deg[v] += 1;
        }
        let before = active.len();
        active.retain(|&(u, v, _)| deg[u] >= 2 && deg[v] >= 2);
        if active.len() == before {
            break;
        }
    }
    if active.is_empty() {
        return Vec::new();
    }

    // Build directed half-edges: (to, polyline_points, outgoing_angle).
    struct HalfEdge {
        to: usize,
        pts: Vec<[f64; 2]>,
        out_angle: f64,
        twin: usize,
    }
    let mut hes = Vec::with_capacity(active.len() * 2);
    let mut outgoing: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (u, v, pts) in active {
        let mut rev = pts.clone();
        rev.reverse();
        let fwd_ang = (pts[1][1] - pts[0][1]).atan2(pts[1][0] - pts[0][0]);
        let rev_ang = (rev[1][1] - rev[0][1]).atan2(rev[1][0] - rev[0][0]);
        let id0 = hes.len();
        let id1 = id0 + 1;
        hes.push(HalfEdge {
            to: v,
            pts,
            out_angle: fwd_ang,
            twin: id1,
        });
        hes.push(HalfEdge {
            to: u,
            pts: rev,
            out_angle: rev_ang,
            twin: id0,
        });
        outgoing.entry(u).or_default().push(id0);
        outgoing.entry(v).or_default().push(id1);
    }

    for list in outgoing.values_mut() {
        list.sort_by(|&a, &b| {
            hes[a]
                .out_angle
                .partial_cmp(&hes[b].out_angle)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }

    let mut visited = vec![false; hes.len()];
    let mut faces = Vec::new();
    let max_block_area = PI * f64::from(settlement.radius).powi(2) * 0.40;

    for start in 0..hes.len() {
        if visited[start] {
            continue;
        }
        let mut cur = start;
        let mut cycle_pts: Vec<[f64; 2]> = Vec::new();
        let mut ok = true;
        for _step in 0..256 {
            if visited[cur] {
                ok = cur == start;
                break;
            }
            visited[cur] = true;
            let pts = &hes[cur].pts;
            cycle_pts.extend_from_slice(&pts[..pts.len() - 1]);
            let v = hes[cur].to;
            let Some(outs) = outgoing.get(&v) else {
                ok = false;
                break;
            };
            let twin = hes[cur].twin;
            let Some(pos) = outs.iter().position(|&h| h == twin) else {
                ok = false;
                break;
            };
            // Minimal CCW left-turn face: step backwards in CCW sorted outgoing list around `v`.
            let next_idx = if pos == 0 { outs.len() - 1 } else { pos - 1 };
            cur = outs[next_idx];
        }
        if ok && cycle_pts.len() >= 3 {
            let signed = polygon_signed_area(&cycle_pts);
            if signed > 120.0 && signed < max_block_area {
                faces.push(cycle_pts);
            }
        }
    }
    faces
}

fn subdivide_block_into_parcels(
    seed: u64,
    settlement: Settlement,
    archetype: TownArchetype,
    block_id: usize,
    outer: &[[f64; 2]],
    is_sliver: bool,
    out: &mut Vec<NonGridParcel>,
) {
    let inset = inset_polygon(outer, 4.5);
    if inset.len() < 3 {
        return;
    }
    let inset_area = polygon_area(&inset);
    if inset_area < 80.0 {
        return;
    }
    if is_sliver || inset_area < 240.0 {
        let obb = compute_obb(&inset);
        let longest = longest_edge(&inset);
        out.push(NonGridParcel {
            id: out.len(),
            block_id,
            vertices: inset,
            obb,
            area_m2: inset_area,
            frontage_m: hypot2(longest.0, longest.1),
            frontage_edge: longest,
            use_kind: ParcelUse::PocketPark,
        });
        return;
    }

    let target_area = match archetype {
        TownArchetype::MetroHybrid | TownArchetype::HistoricMarketTown => 520.0,
        TownArchetype::RailJunctionTown | TownArchetype::RiverBendPort => 620.0,
        TownArchetype::HillsideVillage | TownArchetype::SuburbanPod => 780.0,
    };

    let street_flags = vec![true; inset.len()];
    let mut leaves: Vec<(Vec<[f64; 2]>, Vec<bool>)> = Vec::new();
    obb_split_recursive(
        seed,
        block_id,
        0,
        inset,
        street_flags,
        target_area,
        &mut leaves,
    );

    let sc = [
        f64::from(settlement.center.x),
        f64::from(settlement.center.y),
    ];
    let sr = f64::from(settlement.radius.max(100));
    for (idx, (poly, flags)) in leaves.into_iter().enumerate() {
        let area = polygon_area(&poly);
        let obb = compute_obb(&poly);
        let (frontage_m, frontage_edge) = street_frontage(&poly, &flags);
        let h = sample(seed, NON_GRID_SALT ^ 0x55, block_id as i32, idx as i32);
        let dist_frac = hypot2(obb.center, sc) / sr;
        let use_kind = if area < 200.0 || frontage_m < 6.0 {
            ParcelUse::PocketPark
        } else if dist_frac < 0.35 && h.is_multiple_of(7) {
            ParcelUse::Civic
        } else if dist_frac < 0.55 && h.is_multiple_of(3) {
            ParcelUse::Commercial
        } else {
            ParcelUse::Residential
        };
        out.push(NonGridParcel {
            id: out.len(),
            block_id,
            vertices: poly,
            obb,
            area_m2: area,
            frontage_m,
            frontage_edge,
            use_kind,
        });
    }
}

fn obb_split_recursive(
    seed: u64,
    block_id: usize,
    depth: u32,
    poly: Vec<[f64; 2]>,
    flags: Vec<bool>,
    target_area: f64,
    out: &mut Vec<(Vec<[f64; 2]>, Vec<bool>)>,
) {
    let area = polygon_area(&poly);
    let obb = compute_obb(&poly);
    let max_span = 2.0 * obb.half_extents[0].max(obb.half_extents[1]);
    if depth >= 6 || (area <= target_area && max_span <= 38.0) {
        out.push((poly, flags));
        return;
    }

    // Split perpendicular to longer OBB axis.
    let split_axis_angle = if obb.half_extents[0] >= obb.half_extents[1] {
        obb.angle_rad
    } else {
        obb.angle_rad + PI * 0.5
    };
    let n = [split_axis_angle.cos(), split_axis_angle.sin()];
    let half_span = if obb.half_extents[0] >= obb.half_extents[1] {
        obb.half_extents[0]
    } else {
        obb.half_extents[1]
    };
    let h = sample(seed, NON_GRID_SALT ^ 0x77, block_id as i32, depth as i32);
    let offset = (((h % 100) as f64) / 100.0 - 0.5) * 0.24 * half_span;
    let split_pt = [obb.center[0] + n[0] * offset, obb.center[1] + n[1] * offset];

    let (left_poly, left_flags) = clip_half_plane(&poly, &flags, split_pt, [-n[0], -n[1]]);
    let (right_poly, right_flags) = clip_half_plane(&poly, &flags, split_pt, n);

    let left_ok = left_poly.len() >= 3
        && polygon_area(&left_poly) >= 180.0
        && street_frontage(&left_poly, &left_flags).0 >= 6.0;
    let right_ok = right_poly.len() >= 3
        && polygon_area(&right_poly) >= 180.0
        && street_frontage(&right_poly, &right_flags).0 >= 6.0;

    if left_ok && right_ok {
        obb_split_recursive(
            seed,
            block_id,
            depth + 1,
            left_poly,
            left_flags,
            target_area,
            out,
        );
        obb_split_recursive(
            seed,
            block_id,
            depth + 1,
            right_poly,
            right_flags,
            target_area,
            out,
        );
    } else {
        out.push((poly, flags));
    }
}

fn clip_half_plane(
    poly: &[[f64; 2]],
    flags: &[bool],
    origin: [f64; 2],
    normal: [f64; 2],
) -> (Vec<[f64; 2]>, Vec<bool>) {
    let mut out_pts = Vec::new();
    let mut out_flags = Vec::new();
    let n = poly.len();
    if n < 3 {
        return (out_pts, out_flags);
    }
    let dist = |p: [f64; 2]| (p[0] - origin[0]) * normal[0] + (p[1] - origin[1]) * normal[1];
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let edge_flag = flags[i];
        let da = dist(a);
        let db = dist(b);
        let in_a = da >= -1e-6;
        let in_b = db >= -1e-6;
        match (in_a, in_b) {
            (true, true) => {
                out_pts.push(b);
                out_flags.push(edge_flag);
            }
            (true, false) => {
                let t = (da / (da - db)).clamp(0.0, 1.0);
                let ix = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                out_pts.push(ix);
                out_flags.push(false); // newly cut interior seam
            }
            (false, true) => {
                let t = (da / (da - db)).clamp(0.0, 1.0);
                let ix = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                out_pts.push(ix);
                out_flags.push(edge_flag);
                out_pts.push(b);
                out_flags.push(edge_flag);
            }
            (false, false) => {}
        }
    }
    // Note: in `out_flags`, entry `k` corresponds to the edge `(out_pts[k-1] -> out_pts[k])`
    // in standard Sutherland-Hodgman; shift left by 1 so `flags[i]` matches `(poly[i] -> poly[(i+1)%n])`.
    if !out_flags.is_empty() {
        out_flags.rotate_left(1);
    }
    (out_pts, out_flags)
}

fn compute_obb(poly: &[[f64; 2]]) -> OrientedBox {
    if poly.is_empty() {
        return OrientedBox {
            center: [0.0, 0.0],
            half_extents: [0.0, 0.0],
            angle_rad: 0.0,
        };
    }
    let mut best_area = f64::INFINITY;
    let mut best = OrientedBox {
        center: poly[0],
        half_extents: [1.0, 1.0],
        angle_rad: 0.0,
    };
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        if dx.hypot(dy) < 1e-6 {
            continue;
        }
        let ang = dy.atan2(dx);
        let (s, c) = ang.sin_cos();
        let (mut min_u, mut max_u) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut min_v, mut max_v) = (f64::INFINITY, f64::NEG_INFINITY);
        for &p in poly {
            let u = p[0] * c + p[1] * s;
            let v = -p[0] * s + p[1] * c;
            min_u = min_u.min(u);
            max_u = max_u.max(u);
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
        let w = (max_u - min_u).max(0.1);
        let h = (max_v - min_v).max(0.1);
        let area = w * h;
        if area < best_area {
            best_area = area;
            let cu = 0.5 * (min_u + max_u);
            let cv = 0.5 * (min_v + max_v);
            best = OrientedBox {
                center: [cu * c - cv * s, cu * s + cv * c],
                half_extents: [0.5 * w, 0.5 * h],
                angle_rad: ang,
            };
        }
    }
    best
}

fn inset_polygon(poly: &[[f64; 2]], amount: f64) -> Vec<[f64; 2]> {
    let n = poly.len();
    if n < 3 {
        return Vec::new();
    }
    let mut centroid = [0.0, 0.0];
    for &p in poly {
        centroid[0] += p[0];
        centroid[1] += p[1];
    }
    centroid[0] /= n as f64;
    centroid[1] /= n as f64;

    let mut min_dist = f64::INFINITY;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        min_dist = min_dist.min(point_to_segment_dist(centroid, a, b));
    }
    if min_dist <= amount * 1.1 {
        let scale = ((min_dist - 1.5) / min_dist.max(1.0)).clamp(0.15, 0.85);
        return poly
            .iter()
            .map(|&p| {
                [
                    centroid[0] + (p[0] - centroid[0]) * scale,
                    centroid[1] + (p[1] - centroid[1]) * scale,
                ]
            })
            .collect();
    }
    let scale = ((min_dist - amount) / min_dist).clamp(0.25, 0.96);
    poly.iter()
        .map(|&p| {
            [
                centroid[0] + (p[0] - centroid[0]) * scale,
                centroid[1] + (p[1] - centroid[1]) * scale,
            ]
        })
        .collect()
}

fn street_frontage(poly: &[[f64; 2]], flags: &[bool]) -> (f64, ([f64; 2], [f64; 2])) {
    let n = poly.len();
    let mut total = 0.0;
    let mut best_len = -1.0;
    let mut best_edge = (poly[0], poly[1 % n]);
    for i in 0..n {
        if *flags.get(i).unwrap_or(&false) {
            let a = poly[i];
            let b = poly[(i + 1) % n];
            let l = hypot2(a, b);
            total += l;
            if l > best_len {
                best_len = l;
                best_edge = (a, b);
            }
        }
    }
    (total, best_edge)
}

fn longest_edge(poly: &[[f64; 2]]) -> ([f64; 2], [f64; 2]) {
    let n = poly.len();
    let mut best = (poly[0], poly[1 % n]);
    let mut best_len = -1.0;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let l = hypot2(a, b);
        if l > best_len {
            best_len = l;
            best = (a, b);
        }
    }
    best
}

pub fn compute_metrics(nodes: &[NonGridNode], edges: &[NonGridRoadEdge]) -> UrbanMorphologyMetrics {
    let mut bins_u = [0.0_f64; 36];
    let mut bins_w = [0.0_f64; 36];
    let mut count_u = 0.0_f64;
    let mut sum_w = 0.0_f64;
    let mut circuity_sum = 0.0_f64;
    let mut circuity_count = 0usize;

    for edge in edges {
        if edge.points.len() >= 2 {
            let euclid = hypot2(edge.points[0], edge.points[edge.points.len() - 1]);
            let len = edge.length_m();
            if euclid > 1.0 {
                circuity_sum += (len / euclid).max(1.0);
                circuity_count += 1;
            }
        }
        for w in edge.points.windows(2) {
            let dx = w[1][0] - w[0][0];
            let dy = w[1][1] - w[0][1];
            let len = dx.hypot(dy);
            if len < 1e-4 {
                continue;
            }
            let deg = dy.atan2(dx).to_degrees().rem_euclid(360.0);
            let opp = (deg + 180.0).rem_euclid(360.0);
            let b0 = ((deg + 5.0).rem_euclid(360.0) / 10.0).floor() as usize % 36;
            let b1 = ((opp + 5.0).rem_euclid(360.0) / 10.0).floor() as usize % 36;
            bins_u[b0] += 1.0;
            bins_u[b1] += 1.0;
            bins_w[b0] += len;
            bins_w[b1] += len;
            count_u += 2.0;
            sum_w += 2.0 * len;
        }
    }

    let shannon = |bins: &[f64; 36], total: f64| -> f64 {
        if total <= 0.0 {
            return 0.0;
        }
        bins.iter()
            .filter(|&&v| v > 0.0)
            .map(|&v| {
                let p = v / total;
                -p * p.ln()
            })
            .sum()
    };

    let h_o = shannon(&bins_u, count_u);
    let h_w = shannon(&bins_w, sum_w);
    let h_grid = 4.0_f64.ln();
    let h_max = 36.0_f64.ln();
    let ratio = ((h_o - h_grid) / (h_max - h_grid)).clamp(0.0, 1.0);
    let boeing_phi = (1.0 - ratio * ratio).clamp(0.0, 1.0);

    let active_nodes: Vec<_> = nodes.iter().filter(|n| n.degree > 0).collect();
    let n_cnt = active_nodes.len().max(1) as f64;
    let three_way = active_nodes.iter().filter(|n| n.degree == 3).count() as f64 / n_cnt;
    let four_way = active_nodes.iter().filter(|n| n.degree >= 4).count() as f64 / n_cnt;
    let dead_end = active_nodes.iter().filter(|n| n.degree == 1).count() as f64 / n_cnt;
    let avg_deg = active_nodes.iter().map(|n| n.degree as f64).sum::<f64>() / n_cnt;
    let avg_circuity = if circuity_count > 0 {
        circuity_sum / circuity_count as f64
    } else {
        1.0
    };

    UrbanMorphologyMetrics {
        boeing_phi,
        entropy_unweighted: h_o,
        entropy_weighted: h_w,
        three_way_ratio: three_way,
        four_way_ratio: four_way,
        dead_end_ratio: dead_end,
        avg_node_degree: avg_deg,
        avg_circuity,
    }
}

#[inline]
fn dist_sq(a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    dx * dx + dy * dy
}

#[inline]
fn hypot2(a: [f64; 2], b: [f64; 2]) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

#[inline]
fn dot2(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

#[inline]
fn unit2(v: [f64; 2]) -> [f64; 2] {
    let n = v[0].hypot(v[1]);
    if n < 1e-12 {
        [1.0, 0.0]
    } else {
        [v[0] / n, v[1] / n]
    }
}

fn project_onto_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> (f64, [f64; 2], f64) {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let l2 = dx * dx + dy * dy;
    if l2 < 1e-9 {
        return (0.0, a, hypot2(p, a));
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
    let proj = [a[0] + t * dx, a[1] + t * dy];
    (t, proj, hypot2(p, proj))
}

fn point_to_segment_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    project_onto_segment(p, a, b).2
}

fn segment_intersection(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> Option<[f64; 2]> {
    let r = [b[0] - a[0], b[1] - a[1]];
    let s = [d[0] - c[0], d[1] - c[1]];
    let denom = r[0] * s[1] - r[1] * s[0];
    if denom.abs() < 1e-9 {
        return None;
    }
    let qp = [c[0] - a[0], c[1] - a[1]];
    let t = (qp[0] * s[1] - qp[1] * s[0]) / denom;
    let u = (qp[0] * r[1] - qp[1] * r[0]) / denom;
    if t > 0.03 && t < 0.97 && u > 0.03 && u < 0.97 {
        Some([a[0] + t * r[0], a[1] + t * r[1]])
    } else {
        None
    }
}

fn polygon_signed_area(pts: &[[f64; 2]]) -> f64 {
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * sum
}

fn polygon_area(pts: &[[f64; 2]]) -> f64 {
    polygon_signed_area(pts).abs()
}

fn polygon_perimeter(pts: &[[f64; 2]]) -> f64 {
    let n = pts.len();
    if n < 2 {
        return 0.0;
    }
    (0..n).map(|i| hypot2(pts[i], pts[(i + 1) % n])).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tensor2_doubled_angle_blends_without_pi_cancellation() {
        let t1 = Tensor2::from_angle(0.0, 1.0);
        let t2 = Tensor2::from_angle(PI, 1.0);
        let sum = t1 + t2;
        assert!((sum.magnitude() - 2.0).abs() < 1e-9);
        assert!(sum.major_angle().abs() < 1e-9);

        // Orthogonal 0° and 90° tensors cancel cleanly in doubled-angle space.
        let t_perp = Tensor2::from_angle(PI * 0.5, 1.0);
        assert!((t1 + t_perp).magnitude() < 1e-9);
    }

    #[test]
    fn orthogonal_grid_yields_boeing_phi_near_one_and_organic_town_below_055() {
        // Synthetic orthogonal grid check.
        let grid_nodes = vec![
            NonGridNode {
                id: 0,
                pos: [0.0, 0.0],
                degree: 2,
            },
            NonGridNode {
                id: 1,
                pos: [100.0, 0.0],
                degree: 2,
            },
            NonGridNode {
                id: 2,
                pos: [100.0, 100.0],
                degree: 2,
            },
            NonGridNode {
                id: 3,
                pos: [0.0, 100.0],
                degree: 2,
            },
        ];
        let grid_edges = vec![
            NonGridRoadEdge {
                id: 0,
                from: 0,
                to: 1,
                tier: RoadTier::Local,
                points: vec![[0.0, 0.0], [100.0, 0.0]],
            },
            NonGridRoadEdge {
                id: 1,
                from: 1,
                to: 2,
                tier: RoadTier::Local,
                points: vec![[100.0, 0.0], [100.0, 100.0]],
            },
            NonGridRoadEdge {
                id: 2,
                from: 2,
                to: 3,
                tier: RoadTier::Local,
                points: vec![[100.0, 100.0], [0.0, 100.0]],
            },
            NonGridRoadEdge {
                id: 3,
                from: 3,
                to: 0,
                tier: RoadTier::Local,
                points: vec![[0.0, 100.0], [0.0, 0.0]],
            },
        ];
        let grid_m = compute_metrics(&grid_nodes, &grid_edges);
        assert!(grid_m.boeing_phi > 0.99, "grid phi={}", grid_m.boeing_phi);

        // Real RegionAtlas towns across Metro, Regional, Town, and Village.
        let atlas = RegionAtlas::new_v2(42);
        let mut checked = 0;
        for kind in [
            SettlementKind::Metro,
            SettlementKind::Regional,
            SettlementKind::Town,
            SettlementKind::Village,
        ] {
            if let Some(&settlement) = atlas.settlements().iter().find(|s| s.kind == kind) {
                let plan = NonGridTownPlan::build(42, &atlas, settlement);
                assert!(!plan.edges.is_empty(), "{kind:?} must produce edges");
                assert!(!plan.blocks.is_empty(), "{kind:?} must extract blocks");
                assert!(!plan.parcels.is_empty(), "{kind:?} must subdivide parcels");
                assert!(
                    plan.metrics.boeing_phi < 0.55,
                    "{kind:?} phi={} H_o={} expected < 0.55",
                    plan.metrics.boeing_phi,
                    plan.metrics.entropy_unweighted
                );
                for parcel in &plan.parcels {
                    assert!(parcel.area_m2 > 0.0 && parcel.area_m2.is_finite());
                    assert!(parcel.obb.half_extents[0] > 0.0 && parcel.obb.half_extents[1] > 0.0);
                    assert!(parcel.obb.angle_rad.is_finite());
                    if parcel.use_kind != ParcelUse::PocketPark {
                        assert!(
                            parcel.frontage_m >= 6.0,
                            "buildable parcel {} frontage {} < 6.0",
                            parcel.id,
                            parcel.frontage_m
                        );
                    }
                }
                checked += 1;
            }
        }
        assert_eq!(checked, 4);
    }
}
