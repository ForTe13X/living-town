//! P6 Organic non-grid town morphology (`Tensor2`, RK4 hyper-streamlines, planar cycle
//! block extraction, OBB recursive parcel subdivision, and Boeing `φ` / `H_o` metrics).
//!
//! Strictly gated behind `WorldFeatures.non_grid_towns` (default `true` for
//! `PCG_V3_REGION_GENERATOR_VERSION = 400`, `false` for `v215` and `v300`).

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    f64::consts::{PI, TAU},
    sync::{Arc, OnceLock},
};

use parking_lot::Mutex;
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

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

impl TownArchetype {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MetroHybrid => "MetroHybrid",
            Self::RiverBendPort => "RiverBendPort",
            Self::RailJunctionTown => "RailJunctionTown",
            Self::HistoricMarketTown => "HistoricMarketTown",
            Self::HillsideVillage => "HillsideVillage",
            Self::SuburbanPod => "SuburbanPod",
        }
    }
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
    /// Velora Axiom `P5`: false on inner residential terraces, civic squares, parks, and alleys.
    pub allow_heavy_freight: bool,
    /// Velora Axiom `P5`: true along arterial active-mobility loops and core triad collectors.
    pub has_bike_lane: bool,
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
    Industrial,
}

/// Functional interior program assigned deterministically to each [`NonGridBuilding`].
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum NonGridBuildingRole {
    ResidentialHouse,
    ApartmentBlock,
    GroceryShop,
    DinerCafe,
    BarLounge,
    CinemaEntertainment,
    WorkshopIndustrial,
    WarehouseDepot,
    CivicHall,
    ClinicApothecary,
    HotelLodging,
}

/// Interactive interior fixture anchor class inside a [`NonGridBuilding`].
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum NonGridFixtureKind {
    Bed,
    Toilet,
    Shower,
    Vanity,
    Stove,
    Fridge,
    DiningSeat,
    Workstation,
    RetailShelf,
    EntertainmentSeat,
    ArcadeCabinet,
    BookshopShelf,
    StageSeat,
}

/// Walkable multi-storey interior fixture anchor inside a [`NonGridBuilding`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct NonGridFixtureAnchor {
    pub point: Point,
    pub level: i8,
    pub kind: NonGridFixtureKind,
    pub facing: u8,
}

/// Deterministic walkable interior floor & role-appropriate fixture layout for a [`NonGridBuilding`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NonGridInteriorFixtures {
    pub building_id: u64,
    pub settlement_id: u32,
    pub role: NonGridBuildingRole,
    pub door: Point,
    pub approach: Point,
    pub entry: Point,
    pub interior_tiles: Vec<Point>,
    pub storey_count: u8,
    pub stair_tile: Point,
    pub anchors: Vec<NonGridFixtureAnchor>,
    pub beds: Vec<NonGridFixtureAnchor>,
    pub toilets: Vec<NonGridFixtureAnchor>,
    pub showers: Vec<NonGridFixtureAnchor>,
    pub vanities: Vec<NonGridFixtureAnchor>,
    pub kitchens: Vec<NonGridFixtureAnchor>,
    pub dining_seats: Vec<NonGridFixtureAnchor>,
    pub workstations: Vec<NonGridFixtureAnchor>,
    pub retail_shelves: Vec<NonGridFixtureAnchor>,
    pub entertainment_seats: Vec<NonGridFixtureAnchor>,
}

impl NonGridInteriorFixtures {
    /// Iterator over cooking stove anchors within `kitchens`.
    pub fn stoves(&self) -> impl Iterator<Item = NonGridFixtureAnchor> + '_ {
        self.kitchens
            .iter()
            .copied()
            .filter(|a| a.kind == NonGridFixtureKind::Stove)
    }
}

/// Architectural massing & frontage typology assigned by the `v11a` perimeter-block grammar.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum NonGridTypology {
    /// Full-frontage `2F` glazed retail podium topped by a recessed mid/high-rise shaft (`6-10F`).
    SteppedPodiumTower,
    /// Dual-face corner streetwall anchor (`3-7F`) with wrapped awnings & proud corner crown.
    CornerAnchor,
    /// Street-facing bar + perpendicular rear return wing wrapping a sheltered corner patio.
    PerimeterL,
    /// Street-facing bar + twin flanking rear return wings framing a private inner courtyard.
    PerimeterU,
    /// Attached mixed-use main-street storefront (`2-4F`) with tall glazed ground floor.
    StreetwallShop,
    /// Party-wall terraced townhouse bay (`2-3F`) with front stoop stagger & rear kitchen ell.
    RowhouseBay,
    /// Colonnaded civic/cultural hall (`3-5F`) facing an open plaza or arterial spine.
    CivicHall,
    /// Outer-ring detached cross-gable `L`-cottage (`1-2F`) with covered front porch & garden yard.
    DetachedLCottage,
}

impl NonGridTypology {
    /// True when the typology sits flush to the urban streetwall with minimal party-wall gap.
    pub const fn is_streetwall(self) -> bool {
        !matches!(self, Self::RowhouseBay | Self::DetachedLCottage)
    }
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
    pub typology: NonGridTypology,
    /// Hidden party-wall bitmask for O(1) facade culling (`bit 0 = +X`, `bit 1 = -X`).
    pub party_sides: u8,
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

    /// Deterministic functional interior role for this non-grid building, balancing housing,
    /// daily-life retail/dining/entertainment, workshops/warehouses, clinics, hotels, and civic halls.
    pub fn role(self) -> NonGridBuildingRole {
        match self.use_kind {
            ParcelUse::Residential => {
                if self.storeys >= 3
                    || matches!(
                        self.typology,
                        NonGridTypology::SteppedPodiumTower
                            | NonGridTypology::CornerAnchor
                            | NonGridTypology::PerimeterL
                            | NonGridTypology::PerimeterU
                    )
                {
                    NonGridBuildingRole::ApartmentBlock
                } else {
                    NonGridBuildingRole::ResidentialHouse
                }
            }
            ParcelUse::Commercial => match (self.style_hash >> 4) % 16 {
                0..=4 => NonGridBuildingRole::GroceryShop,
                5..=8 => NonGridBuildingRole::DinerCafe,
                9..=10 => NonGridBuildingRole::BarLounge,
                11 => NonGridBuildingRole::CinemaEntertainment,
                12..=13 => NonGridBuildingRole::ClinicApothecary,
                14 => {
                    if self.storeys >= 3 {
                        NonGridBuildingRole::HotelLodging
                    } else {
                        NonGridBuildingRole::ApartmentBlock
                    }
                }
                _ => NonGridBuildingRole::ApartmentBlock,
            },
            ParcelUse::Civic => match (self.style_hash >> 4) % 4 {
                0..=1 => NonGridBuildingRole::CivicHall,
                2 => NonGridBuildingRole::ClinicApothecary,
                _ => NonGridBuildingRole::CinemaEntertainment,
            },
            ParcelUse::PocketPark => NonGridBuildingRole::CivicHall,
            ParcelUse::Industrial => match (self.style_hash >> 4) % 3 {
                0 | 1 => NonGridBuildingRole::WorkshopIndustrial,
                _ => NonGridBuildingRole::WarehouseDepot,
            },
        }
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

/// Report 16 `v8b` quantitative urban-planning acceptance metrics (Jacobs, Space Syntax, walkshed).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UrbanPlanningMetrics {
    pub epoch_entropy_bits: f64,
    pub median_core_block_perimeter_m: f64,
    pub alley_length_share: f64,
    pub residential_core_share: f64,
    pub park_access_400m_ratio: f64,
    pub choice_retail_corr: f64,
    pub polycentric_nodes: usize,
}

/// Reserved in-block perimeter/plaza slot (`P2` anchor-first triad) usable by interactive
/// `SiteLayer` third-places and modular venue variants so they sit embedded in the city fabric.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VenueSlot {
    pub center: Point,
    pub angle_rad: f64,
    pub width_m: f32,
    pub depth_m: f32,
    pub is_plaza: bool,
}

/// Automated multi-seed "City Checkup" telemetry & verdict (`P7`, Report 19 §4).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CityCheckupReport {
    pub buildings: usize,
    pub gsi_gross: f64,
    pub storey_min: u8,
    pub storey_max: u8,
    pub storey_mean: f64,
    pub storey_std: f64,
    pub attached_share: f64,
    pub detached_count: usize,
    pub central_parks: usize,
    pub civic_squares: usize,
    pub reclaimed_brownfields: usize,
    pub adaptive_reuse_buildings: usize,
    pub waterfront_capped_buildings: usize,
    pub party_faces_culled: usize,
    pub bike_lane_share: f64,
    pub freight_filtered_share: f64,
    pub venue_slots: usize,
    pub passed: bool,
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
    pub central_parks: usize,
    pub civic_squares: usize,
    pub reclaimed_brownfields: usize,
    pub adaptive_reuse_buildings: usize,
    pub waterfront_capped_buildings: usize,
    pub venue_slots: Vec<VenueSlot>,
    pub metrics: UrbanMorphologyMetrics,
    pub urban_metrics: Option<UrbanPlanningMetrics>,
    pub polycentric_centers: Vec<Point>,
    actual_graph_r: f64,
    edge_bins: BTreeMap<Point, Vec<usize>>,
    parcel_bins: BTreeMap<Point, Vec<usize>>,
    building_bins: BTreeMap<Point, Vec<usize>>,
    owner_chunk_buildings: BTreeMap<ChunkCoord, Vec<usize>>,
    walkable_door_and_approach: FxHashSet<Point>,
    door_or_interior_owner: FxHashMap<Point, usize>,
    chunk_edges: OnceLock<FxHashMap<ChunkCoord, Box<[u32]>>>,
}

impl NonGridTownPlan {
    pub fn build(seed: u64, atlas: &RegionAtlas, settlement: Settlement) -> Self {
        Self::build_planned(seed, atlas, settlement, &[], false)
    }

    #[allow(dead_code)]
    pub(crate) fn build_with_reserved(
        seed: u64,
        atlas: &RegionAtlas,
        settlement: Settlement,
        reserved_obbs: &[OrientedBox],
    ) -> Self {
        Self::build_planned(seed, atlas, settlement, reserved_obbs, false)
    }

    pub fn build_planned(
        seed: u64,
        atlas: &RegionAtlas,
        settlement: Settlement,
        reserved_obbs: &[OrientedBox],
        urban_planning: bool,
    ) -> Self {
        let archetype = classify_archetype(seed, atlas, settlement);
        let field = TownTensorField::new(seed, atlas, settlement, archetype);

        // 1. Hierarchical hyper-streamline graph generation (Arterial -> Collector -> Local),
        // plus Report 16 `v8b` polycentric satellite neighborhood hearts when enabled.
        let (mut nodes, mut edges, polycentric_centers) =
            build_street_graph_ext(seed, atlas, settlement, archetype, &field, urban_planning);

        // 2. Planar half-edge cycle extraction -> blocks.
        let raw_blocks = extract_blocks(&nodes, &edges, settlement);
        let mut blocks = Vec::with_capacity(raw_blocks.len());
        let mut parcels = Vec::new();
        let mut block_perims = Vec::new();

        for (b_idx, outer) in raw_blocks.into_iter().enumerate() {
            let area = polygon_area(&outer);
            let perim = polygon_perimeter(&outer);
            block_perims.push(perim);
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
            if !is_sliver && (perim > 200.0 || has_long_edge(&outer, 72.0)) {
                emit_midblock_alley(&outer, &mut nodes, &mut edges);
            }
        }

        // 3. Space Syntax Choice/Integration & Jacobs/walkshed parcel assignment (`v8b`).
        let syntax = if urban_planning {
            let s = compute_space_syntax(&nodes, &edges);
            apply_space_syntax_zoning(settlement, &polycentric_centers, &edges, &s, &mut parcels);
            Some(s)
        } else {
            None
        };

        let metrics = compute_metrics(&nodes, &edges);
        let actual_graph_r = compute_actual_graph_radius_m(settlement.center, &nodes, &edges);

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

        let doctrine =
            crate::config::DistrictDoctrineConfig::embedded().for_archetype(archetype.as_str());
        let fit = fit_town_buildings(
            seed,
            atlas,
            settlement.id,
            settlement.center,
            settlement.radius,
            actual_graph_r,
            &blocks,
            &mut parcels,
            &mut edges,
            &edge_bins,
            reserved_obbs,
            syntax.as_ref(),
            &polycentric_centers,
            urban_planning,
            doctrine,
        );
        let buildings = fit.buildings;
        let urban_metrics = syntax.as_ref().map(|s| {
            compute_urban_planning_metrics(
                settlement,
                &polycentric_centers,
                &edges,
                &block_perims,
                &parcels,
                &buildings,
                s,
            )
        });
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
            central_parks: fit.central_parks,
            civic_squares: fit.civic_squares,
            reclaimed_brownfields: fit.reclaimed_brownfields,
            adaptive_reuse_buildings: fit.adaptive_reuse_buildings,
            waterfront_capped_buildings: fit.waterfront_capped_buildings,
            venue_slots: fit.venue_slots,
            metrics,
            urban_metrics,
            polycentric_centers,
            actual_graph_r,
            edge_bins,
            parcel_bins,
            building_bins: BTreeMap::new(),
            owner_chunk_buildings: BTreeMap::new(),
            walkable_door_and_approach: FxHashSet::default(),
            door_or_interior_owner: FxHashMap::default(),
            chunk_edges: OnceLock::new(),
        };
        plan.rebuild_building_indices();
        plan
    }

    /// Actual built street-graph max radius in metres around `self.center`.
    #[inline]
    pub fn actual_graph_radius_m(&self) -> f64 {
        self.actual_graph_r
    }

    /// Evaluate the automated Report 19 §4 Axiom `P7` "City Checkup" against `district_doctrine.ron`.
    pub fn city_checkup(&self) -> CityCheckupReport {
        let doctrine = crate::config::DistrictDoctrineConfig::embedded()
            .for_archetype(self.archetype.as_str());
        let built_m2: f64 = self
            .buildings
            .iter()
            .map(|b| 4.0 * b.obb.half_extents[0] * b.obb.half_extents[1])
            .sum();
        let block_m2: f64 = self
            .blocks
            .iter()
            .filter(|b| !b.is_sliver && b.area_m2 >= 420.0)
            .map(|b| b.area_m2)
            .sum();
        let gsi_gross = built_m2 / block_m2.max(1.0);
        let n = self.buildings.len();
        let nf = n.max(1) as f64;
        let storey_min = self.buildings.iter().map(|b| b.storeys).min().unwrap_or(0);
        let storey_max = self.buildings.iter().map(|b| b.storeys).max().unwrap_or(0);
        let storey_mean = self
            .buildings
            .iter()
            .map(|b| f64::from(b.storeys))
            .sum::<f64>()
            / nf;
        let storey_var = self
            .buildings
            .iter()
            .map(|b| (f64::from(b.storeys) - storey_mean).powi(2))
            .sum::<f64>()
            / nf;
        let storey_std = storey_var.sqrt();
        let attached = self
            .buildings
            .iter()
            .filter(|b| b.typology != NonGridTypology::DetachedLCottage)
            .count();
        let detached_count = n.saturating_sub(attached);
        let party_faces_culled: usize = self
            .buildings
            .iter()
            .map(|b| b.party_sides.count_ones() as usize)
            .sum();
        let ef = self.edges.len().max(1) as f64;
        let bike_edges = self.edges.iter().filter(|e| e.has_bike_lane).count();
        let filtered_edges = self.edges.iter().filter(|e| !e.allow_heavy_freight).count();
        let bike_lane_share = bike_edges as f64 / ef;
        let freight_filtered_share = filtered_edges as f64 / ef;
        let passed = n > 0
            && (doctrine.target_core_gsi_min..=doctrine.target_core_gsi_max).contains(&gsi_gross)
            && storey_std >= doctrine.min_core_storey_std
            && (!doctrine.heavy_freight_inner_ban || freight_filtered_share >= 0.45)
            && (doctrine.green_seam_friction_weight < 0.7
                || self.blocks.len() < 12
                || self.central_parks >= 1)
            && bike_lane_share > 0.0
            && party_faces_culled > 0;
        CityCheckupReport {
            buildings: n,
            gsi_gross,
            storey_min,
            storey_max,
            storey_mean,
            storey_std,
            attached_share: attached as f64 / nf,
            detached_count,
            central_parks: self.central_parks,
            civic_squares: self.civic_squares,
            reclaimed_brownfields: self.reclaimed_brownfields,
            adaptive_reuse_buildings: self.adaptive_reuse_buildings,
            waterfront_capped_buildings: self.waterfront_capped_buildings,
            party_faces_culled,
            bike_lane_share,
            freight_filtered_share,
            venue_slots: self.venue_slots.len(),
            passed,
        }
    }

    /// True if an axis-aligned rectangle `[min_x, min_x + w] x [min_y, min_y + d]` clears every
    /// non-grid roadway asphalt strip by at least `pad_m`.
    pub fn aabb_clears_roads(&self, min: Point, w: i32, d: i32, pad_m: f64) -> bool {
        let cx = f64::from(min.x) + f64::from(w) * 0.5;
        let cz = f64::from(min.y) + f64::from(d) * 0.5;
        let obb = OrientedBox {
            center: [cx, cz],
            half_extents: [f64::from(w) * 0.5, f64::from(d) * 0.5],
            angle_rad: 0.0,
        };
        let samples = obb_perimeter_samples(obb);
        let rad = obb.half_extents[0].hypot(obb.half_extents[1]).ceil() as i32 + 12;
        let b0 = bin_point(cx as i32 - rad, cz as i32 - rad);
        let b1 = bin_point(cx as i32 + rad, cz as i32 + rad);
        for by in b0.y..=b1.y {
            for bx in b0.x..=b1.x {
                let Some(list) = self.edge_bins.get(&Point::new(bx, by)) else {
                    continue;
                };
                for &eid in list {
                    let e = &self.edges[eid];
                    let lim = f64::from(e.tier.half_width_m()) + pad_m;
                    let lim2 = lim * lim;
                    for seg in e.points.windows(2) {
                        if samples.iter().any(|&[sx, sz]| {
                            pt_seg_dist_sq_2d(sx, sz, seg[0][0], seg[0][1], seg[1][0], seg[1][1])
                                < lim2
                        }) {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    fn rebuild_building_indices(&mut self) {
        self.actual_graph_r = compute_actual_graph_radius_m(self.center, &self.nodes, &self.edges);
        self.building_bins.clear();
        self.owner_chunk_buildings.clear();
        self.walkable_door_and_approach.clear();
        self.door_or_interior_owner.clear();

        let mut all_approaches = FxHashSet::default();
        let mut all_doors = FxHashSet::default();
        for b in &self.buildings {
            self.walkable_door_and_approach.insert(b.door_world);
            self.walkable_door_and_approach.insert(b.approach_world);
            all_doors.insert(b.door_world);
            all_approaches.insert(b.approach_world);
        }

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
            for extra in [b.door_world, b.approach_world] {
                let eb = bin_point(extra.x, extra.y);
                let list = self.building_bins.entry(eb).or_default();
                if !list.contains(&idx) {
                    list.push(idx);
                }
            }
            self.owner_chunk_buildings
                .entry(b.owner_chunk())
                .or_default()
                .push(idx);

            self.door_or_interior_owner.insert(b.door_world, idx);
            let (_, interior_tiles) = compute_walkable_interior_tiles(*b);
            for pt in interior_tiles {
                if !all_approaches.contains(&pt) || all_doors.contains(&pt) {
                    self.door_or_interior_owner.entry(pt).or_insert(idx);
                }
            }
        }
        // Guarantee exterior `approach_world` tiles are never classified as indoor unless they
        // explicitly coincide with a building's own `door_world`.
        for ap in all_approaches {
            if !all_doors.contains(&ap) {
                self.door_or_interior_owner.remove(&ap);
            }
        }
    }

    pub fn buildings_owned_in_chunk(&self, coord: ChunkCoord) -> Vec<NonGridBuilding> {
        self.owner_chunk_buildings
            .get(&coord)
            .map(|list| list.iter().map(|&i| self.buildings[i]).collect())
            .unwrap_or_default()
    }

    /// O(1) lookup returning the [`NonGridBuilding`] owning `point` as its `door_world` or
    /// walkable interior floor tile (never matches an exterior `approach_world`).
    #[inline]
    pub fn building_at_door_or_interior(&self, point: Point) -> Option<NonGridBuilding> {
        self.door_or_interior_owner
            .get(&point)
            .and_then(|&idx| self.buildings.get(idx).copied())
    }

    pub fn point_blocked_by_building(
        &self,
        point: Point,
        exclude: &mut impl FnMut(&NonGridBuilding) -> bool,
    ) -> bool {
        if self.walkable_door_and_approach.contains(&point)
            || self.door_or_interior_owner.contains_key(&point)
        {
            return false;
        }
        let bin = bin_point(point.x, point.y);
        let Some(indices) = self.building_bins.get(&bin) else {
            return false;
        };
        let wx = f64::from(point.x);
        let wz = f64::from(point.y);
        for &idx in indices {
            let b = &self.buildings[idx];
            if point == b.door_world || point == b.approach_world {
                continue;
            }
            if !b.contains_padded(wx, wz, 0.15) {
                continue;
            }
            if exclude(b) {
                continue;
            }
            return true;
        }
        false
    }

    fn build_chunk_edges_index(&self) -> FxHashMap<ChunkCoord, Box<[u32]>> {
        let mut map: FxHashMap<ChunkCoord, Vec<u32>> = FxHashMap::default();
        for (idx, edge) in self.edges.iter().enumerate() {
            if edge.points.len() < 2 {
                continue;
            }
            let (mut min_x, mut min_y) = (f64::INFINITY, f64::INFINITY);
            let (mut max_x, mut max_y) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
            for &[x, y] in &edge.points {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
            let margin = f64::from(edge.tier.half_width_m()) + 4.0;
            let eb0 = bin_point((min_x - margin) as i32, (min_y - margin) as i32);
            let eb1 = bin_point((max_x + margin) as i32, (max_y + margin) as i32);

            let c0 =
                Point::new((min_x - 21.0).floor() as i32, (min_y - 21.0).floor() as i32).chunk();
            let c1 = Point::new((max_x + 21.0).ceil() as i32, (max_y + 21.0).ceil() as i32).chunk();
            for cy in c0.y..=c1.y {
                for cx in c0.x..=c1.x {
                    let coord = ChunkCoord::new(cx, cy);
                    let o = coord.origin();
                    let cb0 = bin_point(o.x - 8, o.y - 8);
                    let cb1 = bin_point(o.x + CHUNK_SIZE + 8, o.y + CHUNK_SIZE + 8);
                    if eb0.x > cb1.x || eb1.x < cb0.x || eb0.y > cb1.y || eb1.y < cb0.y {
                        continue;
                    }
                    let pad_min_x = f64::from(o.x) - 20.0;
                    let pad_min_y = f64::from(o.y) - 20.0;
                    let pad_max_x = f64::from(o.x + CHUNK_SIZE) + 20.0;
                    let pad_max_y = f64::from(o.y + CHUNK_SIZE) + 20.0;
                    let hits = edge.points.windows(2).any(|seg| {
                        let sx0 = seg[0][0].min(seg[1][0]);
                        let sx1 = seg[0][0].max(seg[1][0]);
                        let sy0 = seg[0][1].min(seg[1][1]);
                        let sy1 = seg[0][1].max(seg[1][1]);
                        sx1 >= pad_min_x && sx0 <= pad_max_x && sy1 >= pad_min_y && sy0 <= pad_max_y
                    });
                    if hits {
                        map.entry(coord).or_default().push(idx as u32);
                    }
                }
            }
        }
        map.into_iter()
            .map(|(k, v)| (k, v.into_boxed_slice()))
            .collect()
    }

    #[inline]
    pub fn edge_ids_in_chunk(&self, coord: ChunkCoord) -> &[u32] {
        self.chunk_edges
            .get_or_init(|| self.build_chunk_edges_index())
            .get(&coord)
            .map_or(&[], Box::as_ref)
    }

    #[inline]
    pub fn edges_iter_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = &NonGridRoadEdge> + '_ {
        self.edge_ids_in_chunk(coord)
            .iter()
            .map(|&id| &self.edges[id as usize])
    }

    pub fn edges_in_chunk(&self, coord: ChunkCoord) -> Vec<NonGridRoadEdge> {
        let ids = self.edge_ids_in_chunk(coord);
        if ids.is_empty() {
            return Vec::new();
        }
        ids.iter()
            .map(|&id| self.edges[id as usize].clone())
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

const EDGE_ARC_CACHE_SHARDS: usize = 32;

struct NearbyTownList {
    inline: [usize; 8],
    len: usize,
    overflow: Option<Vec<usize>>,
}

impl NearbyTownList {
    #[inline]
    fn new() -> Self {
        Self {
            inline: [0; 8],
            len: 0,
            overflow: None,
        }
    }

    #[inline]
    fn insert_sorted(&mut self, id: usize) {
        if let Some(vec) = &mut self.overflow {
            if let Err(pos) = vec.binary_search(&id) {
                vec.insert(pos, id);
            }
            return;
        }
        let slice = &self.inline[..self.len];
        let Err(pos) = slice.binary_search(&id) else {
            return;
        };
        if self.len < self.inline.len() {
            self.inline.copy_within(pos..self.len, pos + 1);
            self.inline[pos] = id;
            self.len += 1;
        } else {
            let mut vec = Vec::with_capacity(16);
            vec.extend_from_slice(&self.inline[..pos]);
            vec.push(id);
            vec.extend_from_slice(&self.inline[pos..self.len]);
            self.overflow = Some(vec);
        }
    }

    #[inline]
    fn as_slice(&self) -> &[usize] {
        match &self.overflow {
            Some(vec) => vec.as_slice(),
            None => &self.inline[..self.len],
        }
    }
}

type ArcEdgeShard = Mutex<FxHashMap<ChunkCoord, Arc<[NonGridRoadEdge]>>>;

pub struct NonGridTownAtlas {
    towns: Vec<NonGridTownPlan>,
    by_settlement: BTreeMap<u32, usize>,
    chunk_towns: BTreeMap<Point, Vec<usize>>,
    building_by_id: FxHashMap<u64, (usize, usize)>,
    empty_edges_arc: Arc<[NonGridRoadEdge]>,
    arc_edge_shards: Box<[ArcEdgeShard]>,
}

impl Default for NonGridTownAtlas {
    fn default() -> Self {
        Self {
            towns: Vec::new(),
            by_settlement: BTreeMap::new(),
            chunk_towns: BTreeMap::new(),
            building_by_id: FxHashMap::default(),
            empty_edges_arc: Arc::<[NonGridRoadEdge]>::from([]),
            arc_edge_shards: (0..EDGE_ARC_CACHE_SHARDS)
                .map(|_| Mutex::new(FxHashMap::default()))
                .collect(),
        }
    }
}

impl NonGridTownAtlas {
    #[allow(dead_code)]
    pub(crate) fn build(seed: u64, atlas: &RegionAtlas) -> Self {
        Self::build_with_reserved(seed, atlas, &[])
    }

    #[allow(dead_code)]
    pub(crate) fn build_with_reserved(
        seed: u64,
        atlas: &RegionAtlas,
        reserved_obbs: &[OrientedBox],
    ) -> Self {
        Self::build_planned(seed, atlas, reserved_obbs, false)
    }

    fn from_towns(towns: Vec<NonGridTownPlan>) -> Self {
        let mut by_settlement = BTreeMap::new();
        let mut chunk_towns: BTreeMap<Point, Vec<usize>> = BTreeMap::new();
        let mut building_by_id: FxHashMap<u64, (usize, usize)> = FxHashMap::default();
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
            for (b_idx, b) in town.buildings.iter().enumerate() {
                building_by_id.insert(b.id, (idx, b_idx));
                for pt in [b.door_world, b.approach_world] {
                    let pb = bin_point(pt.x, pt.y);
                    let list = chunk_towns.entry(pb).or_default();
                    if !list.contains(&idx) {
                        list.push(idx);
                    }
                }
            }
        }
        Self {
            towns,
            by_settlement,
            chunk_towns,
            building_by_id,
            ..Self::default()
        }
    }

    pub(crate) fn build_planned(
        seed: u64,
        atlas: &RegionAtlas,
        reserved_obbs: &[OrientedBox],
        urban_planning: bool,
    ) -> Self {
        let mut settlements: Vec<Settlement> = atlas.settlements().to_vec();
        settlements.sort_unstable_by_key(|s| s.id);
        let towns: Vec<NonGridTownPlan> = settlements
            .par_iter()
            .map(|&s| NonGridTownPlan::build_planned(seed, atlas, s, reserved_obbs, urban_planning))
            .collect();
        Self::from_towns(towns)
    }

    pub fn towns(&self) -> &[NonGridTownPlan] {
        &self.towns
    }

    pub fn town_for_settlement(&self, settlement_id: u32) -> Option<&NonGridTownPlan> {
        self.by_settlement
            .get(&settlement_id)
            .map(|&idx| &self.towns[idx])
    }

    #[inline]
    fn town_indices_near_chunk(&self, coord: ChunkCoord) -> NearbyTownList {
        let origin = coord.origin();
        let b0 = bin_point(origin.x - 40, origin.y - 40);
        let b1 = bin_point(origin.x + CHUNK_SIZE + 40, origin.y + CHUNK_SIZE + 40);
        let mut town_ids = NearbyTownList::new();
        for by in b0.y..=b1.y {
            for bx in b0.x..=b1.x {
                if let Some(indices) = self.chunk_towns.get(&Point::new(bx, by)) {
                    for &id in indices {
                        town_ids.insert_sorted(id);
                    }
                }
            }
        }
        town_ids
    }

    /// Zero-allocation, lock-free iterator over all [`NonGridRoadEdge`]s overlapping `coord`.
    pub fn road_edges_iter_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = &NonGridRoadEdge> + '_ {
        let nearby = self.town_indices_near_chunk(coord);
        let mut idx_buf = [usize::MAX; 8];
        let overflow = nearby.overflow;
        let inline_len = if overflow.is_some() { 0 } else { nearby.len };
        idx_buf[..inline_len].copy_from_slice(&nearby.inline[..inline_len]);
        let inline_iter = idx_buf
            .into_iter()
            .take(inline_len)
            .flat_map(move |t_idx| self.towns[t_idx].edges_iter_in_chunk(coord));
        let overflow_iter = overflow
            .into_iter()
            .flatten()
            .flat_map(move |t_idx| self.towns[t_idx].edges_iter_in_chunk(coord));
        inline_iter.chain(overflow_iter)
    }

    /// Cached zero-copy [`Arc`] slice of [`NonGridRoadEdge`]s overlapping `coord`.
    pub fn road_edges_arc_in_chunk(&self, coord: ChunkCoord) -> Arc<[NonGridRoadEdge]> {
        let nearby = self.town_indices_near_chunk(coord);
        if nearby.as_slice().is_empty() {
            return Arc::clone(&self.empty_edges_arc);
        }
        let shard_idx = ((coord.x.wrapping_mul(73_856_093)) ^ (coord.y.wrapping_mul(19_349_663)))
            as usize
            & (EDGE_ARC_CACHE_SHARDS - 1);
        if let Some(hit) = self.arc_edge_shards[shard_idx].lock().get(&coord) {
            return Arc::clone(hit);
        }
        let mut edges = Vec::new();
        for &idx in nearby.as_slice() {
            edges.extend(self.towns[idx].edges_iter_in_chunk(coord).cloned());
        }
        let arc: Arc<[NonGridRoadEdge]> = if edges.is_empty() {
            Arc::clone(&self.empty_edges_arc)
        } else {
            Arc::from(edges.into_boxed_slice())
        };
        let mut guard = self.arc_edge_shards[shard_idx].lock();
        if guard.len() >= 256 {
            guard.clear();
        }
        guard.insert(coord, Arc::clone(&arc));
        arc
    }

    /// Zero-allocation O(1) check whether `point` lies inside a motorized non-grid roadway lane
    /// (excluding pedestrian `RoadTier::Alley`).
    #[inline]
    pub fn point_inside_vehicle_lane(&self, point: Point) -> bool {
        let coord = point.chunk();
        let nearby = self.town_indices_near_chunk(coord);
        if nearby.as_slice().is_empty() {
            return false;
        }
        let px = f64::from(point.x);
        let pz = f64::from(point.y);
        for &t_idx in nearby.as_slice() {
            for edge in self.towns[t_idx].edges_iter_in_chunk(coord) {
                if edge.tier == RoadTier::Alley {
                    continue;
                }
                let hw = f64::from(edge.tier.half_width_m());
                let lim2 = hw * hw;
                if edge.points.windows(2).any(|seg| {
                    pt_seg_dist_sq_2d(px, pz, seg[0][0], seg[0][1], seg[1][0], seg[1][1]) < lim2
                }) {
                    return true;
                }
            }
        }
        false
    }

    pub fn road_edges_in_chunk(&self, coord: ChunkCoord) -> Vec<NonGridRoadEdge> {
        let nearby = self.town_indices_near_chunk(coord);
        let mut out = Vec::new();
        for &idx in nearby.as_slice() {
            out.extend(self.towns[idx].edges_iter_in_chunk(coord).cloned());
        }
        out
    }

    pub fn parcels_in_chunk(&self, coord: ChunkCoord) -> Vec<NonGridParcel> {
        let nearby = self.town_indices_near_chunk(coord);
        let mut out = Vec::new();
        for &idx in nearby.as_slice() {
            out.extend(self.towns[idx].parcels_in_chunk(coord));
        }
        out
    }

    pub(crate) fn prune_buildings(&mut self, mut reject: impl FnMut(&NonGridBuilding) -> bool) {
        let mut any_changed = false;
        for town in &mut self.towns {
            let before = town.buildings.len();
            town.buildings.retain(|b| !reject(b));
            if town.buildings.len() != before {
                town.rebuild_building_indices();
                any_changed = true;
            }
        }
        if any_changed {
            self.building_by_id.clear();
            for (t_idx, town) in self.towns.iter().enumerate() {
                for (b_idx, b) in town.buildings.iter().enumerate() {
                    self.building_by_id.insert(b.id, (t_idx, b_idx));
                }
            }
        }
    }

    /// Bin-backed O(1) lookup returning the [`NonGridBuilding`] whose `door_world` or walkable
    /// interior floor occupies `point` (zero chunk-seam misses; never matches exterior `approach_world`).
    pub fn building_at_door_or_interior(&self, point: Point) -> Option<NonGridBuilding> {
        let bin = bin_point(point.x, point.y);
        let indices = self.chunk_towns.get(&bin)?;
        for &t_idx in indices {
            if let Some(b) = self.towns[t_idx].building_at_door_or_interior(point) {
                return Some(b);
            }
        }
        None
    }

    /// O(1) lookup of a [`NonGridBuilding`] by stable `building_id`.
    pub fn building_by_id(&self, building_id: u64) -> Option<NonGridBuilding> {
        let &(t_idx, b_idx) = self.building_by_id.get(&building_id)?;
        self.towns.get(t_idx)?.buildings.get(b_idx).copied()
    }

    /// Deterministic walkable interior floor tiles & typed multi-storey fixture anchors for `building_id`.
    pub fn interior_fixtures(&self, building_id: u64) -> Option<NonGridInteriorFixtures> {
        let b = self.building_by_id(building_id)?;
        Some(build_non_grid_interior_fixtures(b))
    }

    pub fn buildings_in_chunk(&self, coord: ChunkCoord) -> Vec<NonGridBuilding> {
        let nearby = self.town_indices_near_chunk(coord);
        let mut out = Vec::new();
        for &idx in nearby.as_slice() {
            out.extend(self.towns[idx].buildings_owned_in_chunk(coord));
        }
        out
    }

    /// Iterate every [`NonGridBuilding`] in spatial bins within `±radius_m` of `center` (O(1) local window).
    pub(crate) fn for_each_building_near(
        &self,
        center: Point,
        radius_m: i32,
        mut f: impl FnMut(&NonGridBuilding),
    ) {
        let b0 = bin_point(center.x - radius_m, center.y - radius_m);
        let b1 = bin_point(center.x + radius_m, center.y + radius_m);
        let mut town_ids = NearbyTownList::new();
        for by in b0.y..=b1.y {
            for bx in b0.x..=b1.x {
                if let Some(indices) = self.chunk_towns.get(&Point::new(bx, by)) {
                    for &id in indices {
                        town_ids.insert_sorted(id);
                    }
                }
            }
        }
        let mut seen = rustc_hash::FxHashSet::default();
        for &t_idx in town_ids.as_slice() {
            let town = &self.towns[t_idx];
            for by in b0.y..=b1.y {
                for bx in b0.x..=b1.x {
                    if let Some(b_indices) = town.building_bins.get(&Point::new(bx, by)) {
                        for &b_idx in b_indices {
                            let b = &town.buildings[b_idx];
                            if seen.insert(b.id) {
                                f(b);
                            }
                        }
                    }
                }
            }
        }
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
            // Cap non-grid town core radius to `actual_graph_r + 32 m` so `is_legacy_building_suppressed`
            // (called with `margin_m = 4.0`) caps cleanly at `actual_graph_r + 36 m` instead of erasing
            // outer `settlement_tracts` / `housing_mix` belts out to `2.5 km` (`#597` Phase B).
            let r = (town.actual_graph_r + 32.0).min(f64::from(town.radius_m)) + margin_m;
            let dx = px - f64::from(town.center.x);
            let dz = pz - f64::from(town.center.y);
            if dx * dx + dz * dz <= r * r {
                return true;
            }
        }
        false
    }

    pub(crate) fn encode_binary(&self, out: &mut Vec<u8>) {
        use crate::design::{ArchitecturalGenre, BuiltEpoch, CultureEnclave};
        let put_u32 = |o: &mut Vec<u8>, v: u32| o.extend_from_slice(&v.to_le_bytes());
        let put_i32 = |o: &mut Vec<u8>, v: i32| o.extend_from_slice(&v.to_le_bytes());
        let put_u64 = |o: &mut Vec<u8>, v: u64| o.extend_from_slice(&v.to_le_bytes());
        let put_f32 = |o: &mut Vec<u8>, v: f32| o.extend_from_slice(&v.to_bits().to_le_bytes());
        let put_f64 = |o: &mut Vec<u8>, v: f64| o.extend_from_slice(&v.to_bits().to_le_bytes());
        let put_pt = |o: &mut Vec<u8>, p: Point| {
            put_i32(o, p.x);
            put_i32(o, p.y);
        };
        let put_obb = |o: &mut Vec<u8>, b: OrientedBox| {
            put_f64(o, b.center[0]);
            put_f64(o, b.center[1]);
            put_f64(o, b.half_extents[0]);
            put_f64(o, b.half_extents[1]);
            put_f64(o, b.angle_rad);
        };

        put_u32(out, self.towns.len() as u32);
        for t in &self.towns {
            put_u32(out, t.settlement_id);
            put_pt(out, t.center);
            put_i32(out, t.radius_m);
            out.push(match t.archetype {
                TownArchetype::MetroHybrid => 0,
                TownArchetype::RiverBendPort => 1,
                TownArchetype::RailJunctionTown => 2,
                TownArchetype::HistoricMarketTown => 3,
                TownArchetype::HillsideVillage => 4,
                TownArchetype::SuburbanPod => 5,
            });
            put_u32(out, t.nodes.len() as u32);
            for n in &t.nodes {
                put_u32(out, n.id as u32);
                put_f64(out, n.pos[0]);
                put_f64(out, n.pos[1]);
                put_u32(out, n.degree as u32);
            }
            put_u32(out, t.edges.len() as u32);
            for e in &t.edges {
                put_u32(out, e.id as u32);
                put_u32(out, e.from as u32);
                put_u32(out, e.to as u32);
                out.push(match e.tier {
                    RoadTier::Arterial => 0,
                    RoadTier::Collector => 1,
                    RoadTier::Local => 2,
                    RoadTier::Alley => 3,
                });
                out.push(u8::from(e.allow_heavy_freight) | (u8::from(e.has_bike_lane) << 1));
                put_u32(out, e.points.len() as u32);
                for &[x, y] in &e.points {
                    put_f64(out, x);
                    put_f64(out, y);
                }
            }
            put_u32(out, t.blocks.len() as u32);
            for b in &t.blocks {
                put_u32(out, b.id as u32);
                put_u32(out, b.vertices.len() as u32);
                for &[x, y] in &b.vertices {
                    put_f64(out, x);
                    put_f64(out, y);
                }
                put_f64(out, b.area_m2);
                put_f64(out, b.compactness);
                out.push(u8::from(b.is_sliver));
            }
            put_u32(out, t.parcels.len() as u32);
            for p in &t.parcels {
                put_u32(out, p.id as u32);
                put_u32(out, p.block_id as u32);
                put_u32(out, p.vertices.len() as u32);
                for &[x, y] in &p.vertices {
                    put_f64(out, x);
                    put_f64(out, y);
                }
                put_obb(out, p.obb);
                put_f64(out, p.area_m2);
                put_f64(out, p.frontage_m);
                put_f64(out, p.frontage_edge.0[0]);
                put_f64(out, p.frontage_edge.0[1]);
                put_f64(out, p.frontage_edge.1[0]);
                put_f64(out, p.frontage_edge.1[1]);
                out.push(match p.use_kind {
                    ParcelUse::Residential => 0,
                    ParcelUse::Commercial => 1,
                    ParcelUse::Civic => 2,
                    ParcelUse::PocketPark => 3,
                    ParcelUse::Industrial => 4,
                });
            }
            put_u32(out, t.buildings.len() as u32);
            for b in &t.buildings {
                put_u64(out, b.id);
                put_u32(out, b.settlement_id);
                put_u32(out, b.block_id as u32);
                put_u32(out, b.parcel_id as u32);
                out.push(match b.use_kind {
                    ParcelUse::Residential => 0,
                    ParcelUse::Commercial => 1,
                    ParcelUse::Civic => 2,
                    ParcelUse::PocketPark => 3,
                    ParcelUse::Industrial => 4,
                });
                put_obb(out, b.obb);
                out.push(b.front_side);
                out.push(b.storeys);
                out.push(match b.typology {
                    NonGridTypology::SteppedPodiumTower => 0,
                    NonGridTypology::CornerAnchor => 1,
                    NonGridTypology::PerimeterL => 2,
                    NonGridTypology::PerimeterU => 3,
                    NonGridTypology::StreetwallShop => 4,
                    NonGridTypology::RowhouseBay => 5,
                    NonGridTypology::CivicHall => 6,
                    NonGridTypology::DetachedLCottage => 7,
                });
                out.push(b.party_sides);
                put_u64(out, b.style_hash);
                put_pt(out, b.door_world);
                put_pt(out, b.approach_world);
                out.push(match b.identity.genre {
                    ArchitecturalGenre::ArtsAndCrafts => 0,
                    ArchitecturalGenre::ArtDeco => 1,
                    ArchitecturalGenre::BauhausModern => 2,
                    ArchitecturalGenre::PrairieChicago => 3,
                    ArchitecturalGenre::IndustrialHeritage => 4,
                    ArchitecturalGenre::BeauxArtsHaussmann => 5,
                    ArchitecturalGenre::NordicTimberBrick => 6,
                    ArchitecturalGenre::MachiyaTimber => 7,
                    ArchitecturalGenre::JapaneseMinimalConcrete => 8,
                    ArchitecturalGenre::MassTimberContemporary => 9,
                });
                out.push(match b.identity.epoch {
                    BuiltEpoch::Pre1900 => 0,
                    BuiltEpoch::Interwar1920 => 1,
                    BuiltEpoch::MidCentury1960 => 2,
                    BuiltEpoch::LateModern1995 => 3,
                    BuiltEpoch::Contemporary2020 => 4,
                });
                out.push(match b.identity.enclave {
                    CultureEnclave::None => 0,
                    CultureEnclave::EastAsianQuarter => 1,
                    CultureEnclave::ContinentalBoulevard => 2,
                    CultureEnclave::NordicHarbor => 3,
                    CultureEnclave::IndustrialArts => 4,
                });
                out.push(u8::from(b.identity.adaptive_reuse));
                out.push(b.identity.palette_idx);
                out.push(b.identity.patina);
                out.extend_from_slice(&b.identity.block_datum_cm.to_le_bytes());
            }
            put_u32(out, t.central_parks as u32);
            put_u32(out, t.civic_squares as u32);
            put_u32(out, t.reclaimed_brownfields as u32);
            put_u32(out, t.adaptive_reuse_buildings as u32);
            put_u32(out, t.waterfront_capped_buildings as u32);
            put_u32(out, t.venue_slots.len() as u32);
            for v in &t.venue_slots {
                put_pt(out, v.center);
                put_f64(out, v.angle_rad);
                put_f32(out, v.width_m);
                put_f32(out, v.depth_m);
                out.push(u8::from(v.is_plaza));
            }
            put_f64(out, t.metrics.boeing_phi);
            put_f64(out, t.metrics.entropy_unweighted);
            put_f64(out, t.metrics.entropy_weighted);
            put_f64(out, t.metrics.three_way_ratio);
            put_f64(out, t.metrics.four_way_ratio);
            put_f64(out, t.metrics.dead_end_ratio);
            put_f64(out, t.metrics.avg_node_degree);
            put_f64(out, t.metrics.avg_circuity);
            if let Some(um) = t.urban_metrics {
                out.push(1);
                put_f64(out, um.epoch_entropy_bits);
                put_f64(out, um.median_core_block_perimeter_m);
                put_f64(out, um.alley_length_share);
                put_f64(out, um.residential_core_share);
                put_f64(out, um.park_access_400m_ratio);
                put_f64(out, um.choice_retail_corr);
                put_u32(out, um.polycentric_nodes as u32);
            } else {
                out.push(0);
            }
            put_u32(out, t.polycentric_centers.len() as u32);
            for &pc in &t.polycentric_centers {
                put_pt(out, pc);
            }
        }
    }

    pub(crate) fn decode_binary(cur: &mut &[u8]) -> Result<Self, String> {
        use crate::design::{ArchitecturalGenre, BuildingIdentity, BuiltEpoch, CultureEnclave};
        let get_u8 = |c: &mut &[u8]| -> Result<u8, String> {
            let (&b, rest) = c
                .split_first()
                .ok_or_else(|| "EOF decoding NonGridTownAtlas u8".to_string())?;
            *c = rest;
            Ok(b)
        };
        let get_u16 = |c: &mut &[u8]| -> Result<u16, String> {
            let (b, rest) = c
                .split_first_chunk::<2>()
                .ok_or_else(|| "EOF decoding NonGridTownAtlas u16".to_string())?;
            *c = rest;
            Ok(u16::from_le_bytes(*b))
        };
        let get_u32 = |c: &mut &[u8]| -> Result<u32, String> {
            let (b, rest) = c
                .split_first_chunk::<4>()
                .ok_or_else(|| "EOF decoding NonGridTownAtlas u32".to_string())?;
            *c = rest;
            Ok(u32::from_le_bytes(*b))
        };
        let get_i32 = |c: &mut &[u8]| -> Result<i32, String> {
            let (b, rest) = c
                .split_first_chunk::<4>()
                .ok_or_else(|| "EOF decoding NonGridTownAtlas i32".to_string())?;
            *c = rest;
            Ok(i32::from_le_bytes(*b))
        };
        let get_u64 = |c: &mut &[u8]| -> Result<u64, String> {
            let (b, rest) = c
                .split_first_chunk::<8>()
                .ok_or_else(|| "EOF decoding NonGridTownAtlas u64".to_string())?;
            *c = rest;
            Ok(u64::from_le_bytes(*b))
        };
        let get_f32 = |c: &mut &[u8]| -> Result<f32, String> { Ok(f32::from_bits(get_u32(c)?)) };
        let get_f64 = |c: &mut &[u8]| -> Result<f64, String> { Ok(f64::from_bits(get_u64(c)?)) };
        let get_pt =
            |c: &mut &[u8]| -> Result<Point, String> { Ok(Point::new(get_i32(c)?, get_i32(c)?)) };
        let get_obb = |c: &mut &[u8]| -> Result<OrientedBox, String> {
            Ok(OrientedBox {
                center: [get_f64(c)?, get_f64(c)?],
                half_extents: [get_f64(c)?, get_f64(c)?],
                angle_rad: get_f64(c)?,
            })
        };
        let decode_use = |b: u8| -> Result<ParcelUse, String> {
            match b {
                0 => Ok(ParcelUse::Residential),
                1 => Ok(ParcelUse::Commercial),
                2 => Ok(ParcelUse::Civic),
                3 => Ok(ParcelUse::PocketPark),
                4 => Ok(ParcelUse::Industrial),
                other => Err(format!("unknown ParcelUse {other}")),
            }
        };

        let town_count = get_u32(cur)? as usize;
        if town_count > 4_096 {
            return Err("NonGridTownAtlas town count exceeds cap".into());
        }
        let mut towns = Vec::with_capacity(town_count);
        for _ in 0..town_count {
            let settlement_id = get_u32(cur)?;
            let center = get_pt(cur)?;
            let radius_m = get_i32(cur)?;
            let archetype = match get_u8(cur)? {
                0 => TownArchetype::MetroHybrid,
                1 => TownArchetype::RiverBendPort,
                2 => TownArchetype::RailJunctionTown,
                3 => TownArchetype::HistoricMarketTown,
                4 => TownArchetype::HillsideVillage,
                5 => TownArchetype::SuburbanPod,
                other => return Err(format!("unknown TownArchetype {other}")),
            };
            let n_nodes = get_u32(cur)? as usize;
            if n_nodes > 500_000 {
                return Err("NonGridTownPlan nodes cap exceeded".into());
            }
            let mut nodes = Vec::with_capacity(n_nodes);
            for _ in 0..n_nodes {
                nodes.push(NonGridNode {
                    id: get_u32(cur)? as usize,
                    pos: [get_f64(cur)?, get_f64(cur)?],
                    degree: get_u32(cur)? as usize,
                });
            }
            let n_edges = get_u32(cur)? as usize;
            if n_edges > 500_000 {
                return Err("NonGridTownPlan edges cap exceeded".into());
            }
            let mut edges = Vec::with_capacity(n_edges);
            for _ in 0..n_edges {
                let id = get_u32(cur)? as usize;
                let from = get_u32(cur)? as usize;
                let to = get_u32(cur)? as usize;
                let tier = match get_u8(cur)? {
                    0 => RoadTier::Arterial,
                    1 => RoadTier::Collector,
                    2 => RoadTier::Local,
                    3 => RoadTier::Alley,
                    other => return Err(format!("unknown RoadTier {other}")),
                };
                let flags = get_u8(cur)?;
                let n_pts = get_u32(cur)? as usize;
                if n_pts > 100_000 {
                    return Err("NonGridRoadEdge points cap exceeded".into());
                }
                let mut points = Vec::with_capacity(n_pts);
                for _ in 0..n_pts {
                    points.push([get_f64(cur)?, get_f64(cur)?]);
                }
                edges.push(NonGridRoadEdge {
                    id,
                    from,
                    to,
                    tier,
                    points,
                    allow_heavy_freight: (flags & 1) != 0,
                    has_bike_lane: (flags & 2) != 0,
                });
            }
            let n_blocks = get_u32(cur)? as usize;
            if n_blocks > 500_000 {
                return Err("NonGridTownPlan blocks cap exceeded".into());
            }
            let mut blocks = Vec::with_capacity(n_blocks);
            for _ in 0..n_blocks {
                let id = get_u32(cur)? as usize;
                let n_v = get_u32(cur)? as usize;
                if n_v > 65_536 {
                    return Err("NonGridBlock vertices cap exceeded".into());
                }
                let mut vertices = Vec::with_capacity(n_v);
                for _ in 0..n_v {
                    vertices.push([get_f64(cur)?, get_f64(cur)?]);
                }
                let area_m2 = get_f64(cur)?;
                let compactness = get_f64(cur)?;
                let is_sliver = get_u8(cur)? != 0;
                blocks.push(NonGridBlock {
                    id,
                    vertices,
                    area_m2,
                    compactness,
                    is_sliver,
                });
            }
            let n_parcels = get_u32(cur)? as usize;
            if n_parcels > 1_000_000 {
                return Err("NonGridTownPlan parcels cap exceeded".into());
            }
            let mut parcels = Vec::with_capacity(n_parcels);
            for _ in 0..n_parcels {
                let id = get_u32(cur)? as usize;
                let block_id = get_u32(cur)? as usize;
                let n_v = get_u32(cur)? as usize;
                if n_v > 4_096 {
                    return Err("NonGridParcel vertices cap exceeded".into());
                }
                let mut vertices = Vec::with_capacity(n_v);
                for _ in 0..n_v {
                    vertices.push([get_f64(cur)?, get_f64(cur)?]);
                }
                let obb = get_obb(cur)?;
                let area_m2 = get_f64(cur)?;
                let frontage_m = get_f64(cur)?;
                let frontage_edge = (
                    [get_f64(cur)?, get_f64(cur)?],
                    [get_f64(cur)?, get_f64(cur)?],
                );
                let use_kind = decode_use(get_u8(cur)?)?;
                parcels.push(NonGridParcel {
                    id,
                    block_id,
                    vertices,
                    obb,
                    area_m2,
                    frontage_m,
                    frontage_edge,
                    use_kind,
                });
            }
            let n_buildings = get_u32(cur)? as usize;
            if n_buildings > 1_000_000 {
                return Err("NonGridTownPlan buildings cap exceeded".into());
            }
            let mut buildings = Vec::with_capacity(n_buildings);
            for _ in 0..n_buildings {
                let id = get_u64(cur)?;
                let b_sid = get_u32(cur)?;
                let block_id = get_u32(cur)? as usize;
                let parcel_id = get_u32(cur)? as usize;
                let use_kind = decode_use(get_u8(cur)?)?;
                let obb = get_obb(cur)?;
                let front_side = get_u8(cur)?;
                let storeys = get_u8(cur)?;
                let typology = match get_u8(cur)? {
                    0 => NonGridTypology::SteppedPodiumTower,
                    1 => NonGridTypology::CornerAnchor,
                    2 => NonGridTypology::PerimeterL,
                    3 => NonGridTypology::PerimeterU,
                    4 => NonGridTypology::StreetwallShop,
                    5 => NonGridTypology::RowhouseBay,
                    6 => NonGridTypology::CivicHall,
                    7 => NonGridTypology::DetachedLCottage,
                    other => return Err(format!("unknown NonGridTypology {other}")),
                };
                let party_sides = get_u8(cur)?;
                let style_hash = get_u64(cur)?;
                let door_world = get_pt(cur)?;
                let approach_world = get_pt(cur)?;
                let genre = match get_u8(cur)? {
                    0 => ArchitecturalGenre::ArtsAndCrafts,
                    1 => ArchitecturalGenre::ArtDeco,
                    2 => ArchitecturalGenre::BauhausModern,
                    3 => ArchitecturalGenre::PrairieChicago,
                    4 => ArchitecturalGenre::IndustrialHeritage,
                    5 => ArchitecturalGenre::BeauxArtsHaussmann,
                    6 => ArchitecturalGenre::NordicTimberBrick,
                    7 => ArchitecturalGenre::MachiyaTimber,
                    8 => ArchitecturalGenre::JapaneseMinimalConcrete,
                    9 => ArchitecturalGenre::MassTimberContemporary,
                    other => return Err(format!("unknown ArchitecturalGenre {other}")),
                };
                let epoch = match get_u8(cur)? {
                    0 => BuiltEpoch::Pre1900,
                    1 => BuiltEpoch::Interwar1920,
                    2 => BuiltEpoch::MidCentury1960,
                    3 => BuiltEpoch::LateModern1995,
                    4 => BuiltEpoch::Contemporary2020,
                    other => return Err(format!("unknown BuiltEpoch {other}")),
                };
                let enclave = match get_u8(cur)? {
                    0 => CultureEnclave::None,
                    1 => CultureEnclave::EastAsianQuarter,
                    2 => CultureEnclave::ContinentalBoulevard,
                    3 => CultureEnclave::NordicHarbor,
                    4 => CultureEnclave::IndustrialArts,
                    other => return Err(format!("unknown CultureEnclave {other}")),
                };
                let adaptive_reuse = get_u8(cur)? != 0;
                let palette_idx = get_u8(cur)?;
                let patina = get_u8(cur)?;
                let block_datum_cm = get_u16(cur)?;
                buildings.push(NonGridBuilding {
                    id,
                    settlement_id: b_sid,
                    block_id,
                    parcel_id,
                    use_kind,
                    obb,
                    front_side,
                    storeys,
                    typology,
                    party_sides,
                    style_hash,
                    door_world,
                    approach_world,
                    identity: BuildingIdentity {
                        genre,
                        epoch,
                        enclave,
                        adaptive_reuse,
                        palette_idx,
                        patina,
                        block_datum_cm,
                    },
                });
            }
            let central_parks = get_u32(cur)? as usize;
            let civic_squares = get_u32(cur)? as usize;
            let reclaimed_brownfields = get_u32(cur)? as usize;
            let adaptive_reuse_buildings = get_u32(cur)? as usize;
            let waterfront_capped_buildings = get_u32(cur)? as usize;
            let n_slots = get_u32(cur)? as usize;
            if n_slots > 65_536 {
                return Err("venue_slots cap exceeded".into());
            }
            let mut venue_slots = Vec::with_capacity(n_slots);
            for _ in 0..n_slots {
                venue_slots.push(VenueSlot {
                    center: get_pt(cur)?,
                    angle_rad: get_f64(cur)?,
                    width_m: get_f32(cur)?,
                    depth_m: get_f32(cur)?,
                    is_plaza: get_u8(cur)? != 0,
                });
            }
            let metrics = UrbanMorphologyMetrics {
                boeing_phi: get_f64(cur)?,
                entropy_unweighted: get_f64(cur)?,
                entropy_weighted: get_f64(cur)?,
                three_way_ratio: get_f64(cur)?,
                four_way_ratio: get_f64(cur)?,
                dead_end_ratio: get_f64(cur)?,
                avg_node_degree: get_f64(cur)?,
                avg_circuity: get_f64(cur)?,
            };
            let urban_metrics = if get_u8(cur)? != 0 {
                Some(UrbanPlanningMetrics {
                    epoch_entropy_bits: get_f64(cur)?,
                    median_core_block_perimeter_m: get_f64(cur)?,
                    alley_length_share: get_f64(cur)?,
                    residential_core_share: get_f64(cur)?,
                    park_access_400m_ratio: get_f64(cur)?,
                    choice_retail_corr: get_f64(cur)?,
                    polycentric_nodes: get_u32(cur)? as usize,
                })
            } else {
                None
            };
            let n_poly = get_u32(cur)? as usize;
            if n_poly > 4_096 {
                return Err("polycentric_centers cap exceeded".into());
            }
            let mut polycentric_centers = Vec::with_capacity(n_poly);
            for _ in 0..n_poly {
                polycentric_centers.push(get_pt(cur)?);
            }
            towns.push(NonGridTownPlan {
                settlement_id,
                center,
                radius_m,
                archetype,
                nodes,
                edges,
                blocks,
                parcels,
                buildings,
                central_parks,
                civic_squares,
                reclaimed_brownfields,
                adaptive_reuse_buildings,
                waterfront_capped_buildings,
                venue_slots,
                metrics,
                urban_metrics,
                polycentric_centers,
                actual_graph_r: f64::from(radius_m.max(120)),
                edge_bins: BTreeMap::new(),
                parcel_bins: BTreeMap::new(),
                building_bins: BTreeMap::new(),
                owner_chunk_buildings: BTreeMap::new(),
                walkable_door_and_approach: FxHashSet::default(),
                door_or_interior_owner: FxHashMap::default(),
                chunk_edges: OnceLock::new(),
            });
        }
        towns.par_iter_mut().for_each(|t| {
            for (idx, edge) in t.edges.iter().enumerate() {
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
                        t.edge_bins.entry(Point::new(bx, by)).or_default().push(idx);
                    }
                }
            }
            for (idx, parcel) in t.parcels.iter().enumerate() {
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
                        t.parcel_bins
                            .entry(Point::new(bx, by))
                            .or_default()
                            .push(idx);
                    }
                }
            }
            t.rebuild_building_indices();
        });
        Ok(Self::from_towns(towns))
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

fn front_outward_normal(obb: OrientedBox, front_side: u8) -> [f64; 2] {
    let c = obb.angle_rad.cos();
    let s = obb.angle_rad.sin();
    match front_side % 4 {
        0 => [c, s],
        1 => [-c, -s],
        2 => [-s, c],
        _ => [s, -c],
    }
}

fn dominant_cardinal_step(dir: [f64; 2]) -> (i32, i32) {
    if dir[0].abs() >= dir[1].abs() {
        if dir[0] >= 0.0 { (1, 0) } else { (-1, 0) }
    } else if dir[1] >= 0.0 {
        (0, 1)
    } else {
        (0, -1)
    }
}

fn contains_padded_obb(obb: OrientedBox, wx: f64, wz: f64, pad_m: f64) -> bool {
    let dx = wx - obb.center[0];
    let dz = wz - obb.center[1];
    let c = obb.angle_rad.cos();
    let s = obb.angle_rad.sin();
    let lx = dx * c + dz * s;
    let lz = -dx * s + dz * c;
    lx.abs() <= obb.half_extents[0] + pad_m && lz.abs() <= obb.half_extents[1] + pad_m
}

/// Compute a guaranteed cardinally linked `(door_world, approach_world)` pair on `front_side`
/// such that:
/// - `manhattan(approach_world, door_world) == 1`
/// - `manhattan(door_world, interior_entry) == 1` where `interior_entry` lies strictly inside `obb`
/// - `approach_world` lies strictly outside `obb.contains_padded(..., 0.15)` and prefers clearing
///   all neighboring OBBs via lateral facade offsets `[0, -1, 1, -2, 2]`.
fn compute_cardinal_door_and_approach(
    obb: OrientedBox,
    front_side: u8,
    neighbor_blocks: &impl Fn(Point) -> bool,
) -> (Point, Point) {
    let out = front_outward_normal(obb, front_side);
    let (dx, dy) = dominant_cardinal_step(out);
    let lat = [-out[1], out[0]];
    let lat_half = if front_side % 4 < 2 {
        obb.half_extents[1]
    } else {
        obb.half_extents[0]
    };
    let max_steps = (obb.half_extents[0].hypot(obb.half_extents[1]).ceil() as i32) + 4;
    let mut fallback: Option<(Point, Point)> = None;

    for &off in &[0.0_f64, -1.0, 1.0, -2.0, 2.0] {
        if off.abs() > (lat_half - 1.1).max(0.0) && off != 0.0 {
            continue;
        }
        let sx = (obb.center[0] + lat[0] * off).round() as i32;
        let sy = (obb.center[1] + lat[1] * off).round() as i32;
        if !contains_padded_obb(obb, f64::from(sx), f64::from(sy), 0.15) {
            continue;
        }
        let mut last_k = 0_i32;
        for k in 1..=max_steps {
            let px = sx + dx * k;
            let py = sy + dy * k;
            if contains_padded_obb(obb, f64::from(px), f64::from(py), 0.15) {
                last_k = k;
            } else {
                break;
            }
        }
        let door = Point::new(sx + dx * last_k, sy + dy * last_k);
        let approach = Point::new(door.x + dx, door.y + dy);
        if fallback.is_none() {
            fallback = Some((door, approach));
        }
        if !neighbor_blocks(door) && !neighbor_blocks(approach) {
            return (door, approach);
        }
    }

    fallback.unwrap_or_else(|| {
        let cx = obb.center[0].round() as i32;
        let cy = obb.center[1].round() as i32;
        let door = Point::new(cx, cy);
        (door, Point::new(cx + dx, cy + dy))
    })
}

fn interior_entry_tile(b: NonGridBuilding) -> Point {
    let dx = b.approach_world.x - b.door_world.x;
    let dy = b.approach_world.y - b.door_world.y;
    if dx.abs() + dy.abs() == 1 {
        Point::new(b.door_world.x - dx, b.door_world.y - dy)
    } else {
        let out = front_outward_normal(b.obb, b.front_side);
        let (sx, sy) = dominant_cardinal_step(out);
        Point::new(b.door_world.x - sx, b.door_world.y - sy)
    }
}

/// Deterministically derive the connected ground-floor walkable interior tiles inside `b`
/// reachable cardinally from `entry` (keeping outer perimeter walls solid except `door_world`).
fn compute_walkable_interior_tiles(b: NonGridBuilding) -> (Point, Vec<Point>) {
    let entry = interior_entry_tile(b);
    let r = b.obb.half_extents[0].hypot(b.obb.half_extents[1]).ceil() as i32 + 1;
    let cx = b.obb.center[0].round() as i32;
    let cz = b.obb.center[1].round() as i32;

    let collect_with_inset = |inset: f64| -> Vec<Point> {
        let mut allowed = FxHashSet::default();
        for z in (cz - r)..=(cz + r) {
            for x in (cx - r)..=(cx + r) {
                let p = Point::new(x, z);
                if p == b.door_world || p == b.approach_world {
                    continue;
                }
                if b.contains_padded(f64::from(x), f64::from(z), -inset) {
                    allowed.insert(p);
                }
            }
        }
        allowed.insert(entry);
        let mut visited = FxHashSet::default();
        let mut queue = VecDeque::new();
        visited.insert(entry);
        queue.push_back(entry);
        while let Some(cur) = queue.pop_front() {
            for (nx, ny) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let next = Point::new(cur.x + nx, cur.y + ny);
                if allowed.contains(&next) && visited.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        let mut out: Vec<Point> = visited.into_iter().collect();
        out.sort_unstable_by_key(|p| (p.y, p.x));
        out
    };

    let tiles = collect_with_inset(0.85);
    if tiles.len() >= 4 {
        (entry, tiles)
    } else {
        (entry, collect_with_inset(0.45))
    }
}

/// Build deterministic walkable interior fixture anchors for `b` across `0..b.storeys.max(1)`.
pub fn build_non_grid_interior_fixtures(b: NonGridBuilding) -> NonGridInteriorFixtures {
    let role = b.role();
    let (entry, interior_tiles) = compute_walkable_interior_tiles(b);
    let storey_count = b.storeys.max(1);
    let max_sim_storeys = storey_count.min(10);
    let hx = (b.obb.half_extents[0] - 1.0).max(0.8);
    let hz = (b.obb.half_extents[1] - 1.0).max(0.8);
    let out = front_outward_normal(b.obb, b.front_side);
    let base_facing = crate::geom::facing_from_delta(
        dominant_cardinal_step(out).0,
        dominant_cardinal_step(out).1,
    )
    .unwrap_or(0);

    let pick_nearest = |target_world: [f64; 2],
                        used: &FxHashSet<(Point, i8)>,
                        level: i8,
                        avoid_a: Point,
                        avoid_b: Option<Point>|
     -> Point {
        let score = |p: Point| {
            let dx = f64::from(p.x) - target_world[0];
            let dy = f64::from(p.y) - target_world[1];
            (dx * dx + dy * dy).to_bits()
        };
        interior_tiles
            .iter()
            .copied()
            .filter(|&p| {
                !used.contains(&(p, level)) && p != avoid_a && avoid_b.is_none_or(|ab| p != ab)
            })
            .min_by_key(|&p| (score(p), p.y, p.x))
            .or_else(|| {
                interior_tiles
                    .iter()
                    .copied()
                    .filter(|&p| !used.contains(&(p, level)))
                    .min_by_key(|&p| (score(p), p.y, p.x))
            })
            .unwrap_or(entry)
    };

    let stair_target = obb_to_world(b.obb, hx * 0.55, -hz * 0.35);
    let empty_used = FxHashSet::default();
    let stair_tile = pick_nearest(stair_target, &empty_used, 0, entry, None);

    let mut used: FxHashSet<(Point, i8)> = FxHashSet::default();
    let mut anchors: Vec<NonGridFixtureAnchor> = Vec::new();
    let mut beds = Vec::new();
    let mut toilets = Vec::new();
    let mut showers = Vec::new();
    let mut vanities = Vec::new();
    let mut kitchens = Vec::new();
    let mut dining_seats = Vec::new();
    let mut workstations = Vec::new();
    let mut retail_shelves = Vec::new();
    let mut entertainment_seats = Vec::new();

    let mut push_anchor = |lx_frac: f64, lz_frac: f64, level: i8, kind: NonGridFixtureKind| {
        let target = obb_to_world(b.obb, hx * lx_frac, hz * lz_frac);
        let pt = pick_nearest(
            target,
            &used,
            level,
            entry,
            (storey_count > 1).then_some(stair_tile),
        );
        used.insert((pt, level));
        let anchor = NonGridFixtureAnchor {
            point: pt,
            level,
            kind,
            facing: base_facing,
        };
        anchors.push(anchor);
        match kind {
            NonGridFixtureKind::Bed => beds.push(anchor),
            NonGridFixtureKind::Toilet => toilets.push(anchor),
            NonGridFixtureKind::Shower => showers.push(anchor),
            NonGridFixtureKind::Vanity => vanities.push(anchor),
            NonGridFixtureKind::Stove | NonGridFixtureKind::Fridge => kitchens.push(anchor),
            NonGridFixtureKind::DiningSeat => dining_seats.push(anchor),
            NonGridFixtureKind::Workstation => workstations.push(anchor),
            NonGridFixtureKind::RetailShelf => retail_shelves.push(anchor),
            NonGridFixtureKind::EntertainmentSeat
            | NonGridFixtureKind::ArcadeCabinet
            | NonGridFixtureKind::BookshopShelf
            | NonGridFixtureKind::StageSeat => entertainment_seats.push(anchor),
        }
    };

    fn push_residential_unit(
        push_anchor: &mut impl FnMut(f64, f64, i8, NonGridFixtureKind),
        level: i8,
        bed_count: usize,
    ) {
        push_anchor(0.75, 0.72, level, NonGridFixtureKind::Toilet);
        push_anchor(0.45, 0.75, level, NonGridFixtureKind::Vanity);
        push_anchor(0.78, 0.42, level, NonGridFixtureKind::Shower);
        push_anchor(-0.72, 0.68, level, NonGridFixtureKind::Stove);
        push_anchor(-0.42, 0.72, level, NonGridFixtureKind::Fridge);
        push_anchor(-0.35, -0.10, level, NonGridFixtureKind::DiningSeat);
        push_anchor(0.15, -0.10, level, NonGridFixtureKind::DiningSeat);
        for bi in 0..bed_count {
            let bx = -0.68 + (bi as f64) * 0.52;
            let bz = 0.25 - (bi as f64) * 0.20;
            push_anchor(
                bx.clamp(-0.8, 0.8),
                bz.clamp(-0.6, 0.7),
                level,
                NonGridFixtureKind::Bed,
            );
        }
        push_anchor(-0.72, -0.45, level, NonGridFixtureKind::BookshopShelf);
    }

    match role {
        NonGridBuildingRole::ResidentialHouse => {
            let ground_beds = if max_sim_storeys == 1 { 2 } else { 1 };
            push_residential_unit(&mut push_anchor, 0, ground_beds);
            for lvl in 1..max_sim_storeys {
                push_residential_unit(&mut push_anchor, lvl as i8, 2);
            }
        }
        NonGridBuildingRole::ApartmentBlock => {
            push_residential_unit(&mut push_anchor, 0, 2);
            for lvl in 1..max_sim_storeys {
                let l = lvl as i8;
                push_residential_unit(&mut push_anchor, l, 3);
                push_anchor(0.30, 0.65, l, NonGridFixtureKind::Toilet);
                push_anchor(0.10, 0.65, l, NonGridFixtureKind::Vanity);
            }
        }
        NonGridBuildingRole::GroceryShop => {
            for sx in [-0.70, -0.30, 0.10, 0.50, -0.50] {
                push_anchor(sx, -0.20, 0, NonGridFixtureKind::RetailShelf);
            }
            push_anchor(-0.60, 0.45, 0, NonGridFixtureKind::Fridge);
            push_anchor(-0.15, -0.65, 0, NonGridFixtureKind::Workstation);
            push_anchor(0.25, -0.65, 0, NonGridFixtureKind::Workstation);
            push_anchor(0.75, 0.75, 0, NonGridFixtureKind::Toilet);
            push_anchor(0.50, 0.75, 0, NonGridFixtureKind::Vanity);
            for lvl in 1..max_sim_storeys {
                push_residential_unit(&mut push_anchor, lvl as i8, 2);
            }
        }
        NonGridBuildingRole::DinerCafe => {
            for (dx, dz) in [
                (-0.60, -0.35),
                (-0.20, -0.35),
                (0.25, -0.35),
                (-0.55, 0.15),
                (0.15, 0.15),
            ] {
                push_anchor(dx, dz, 0, NonGridFixtureKind::DiningSeat);
            }
            push_anchor(-0.70, 0.70, 0, NonGridFixtureKind::Stove);
            push_anchor(-0.40, 0.70, 0, NonGridFixtureKind::Fridge);
            push_anchor(-0.10, 0.65, 0, NonGridFixtureKind::Workstation);
            push_anchor(0.20, 0.65, 0, NonGridFixtureKind::Workstation);
            push_anchor(0.65, -0.25, 0, NonGridFixtureKind::EntertainmentSeat);
            push_anchor(0.75, 0.75, 0, NonGridFixtureKind::Toilet);
            push_anchor(0.50, 0.75, 0, NonGridFixtureKind::Vanity);
            for lvl in 1..max_sim_storeys {
                push_residential_unit(&mut push_anchor, lvl as i8, 2);
            }
        }
        NonGridBuildingRole::BarLounge => {
            for (dx, dz) in [(-0.55, -0.30), (-0.15, -0.30), (0.30, -0.30), (-0.50, 0.15)] {
                push_anchor(dx, dz, 0, NonGridFixtureKind::DiningSeat);
            }
            push_anchor(-0.70, 0.65, 0, NonGridFixtureKind::Workstation);
            push_anchor(-0.40, 0.65, 0, NonGridFixtureKind::Workstation);
            push_anchor(-0.15, 0.70, 0, NonGridFixtureKind::Fridge);
            push_anchor(0.10, 0.25, 0, NonGridFixtureKind::StageSeat);
            push_anchor(0.45, 0.25, 0, NonGridFixtureKind::StageSeat);
            push_anchor(0.65, -0.05, 0, NonGridFixtureKind::ArcadeCabinet);
            push_anchor(0.65, -0.45, 0, NonGridFixtureKind::ArcadeCabinet);
            push_anchor(-0.75, -0.60, 0, NonGridFixtureKind::EntertainmentSeat);
            push_anchor(0.75, 0.75, 0, NonGridFixtureKind::Toilet);
            push_anchor(0.50, 0.75, 0, NonGridFixtureKind::Vanity);
            for lvl in 1..max_sim_storeys {
                push_residential_unit(&mut push_anchor, lvl as i8, 2);
            }
        }
        NonGridBuildingRole::CinemaEntertainment => {
            for (sx, sz) in [
                (-0.55, 0.10),
                (-0.15, 0.10),
                (0.25, 0.10),
                (-0.55, 0.45),
                (-0.15, 0.45),
                (0.25, 0.45),
            ] {
                push_anchor(sx, sz, 0, NonGridFixtureKind::StageSeat);
            }
            push_anchor(-0.65, -0.40, 0, NonGridFixtureKind::ArcadeCabinet);
            push_anchor(0.65, -0.40, 0, NonGridFixtureKind::ArcadeCabinet);
            push_anchor(-0.30, -0.55, 0, NonGridFixtureKind::EntertainmentSeat);
            push_anchor(0.30, -0.55, 0, NonGridFixtureKind::EntertainmentSeat);
            push_anchor(-0.75, -0.10, 0, NonGridFixtureKind::RetailShelf);
            push_anchor(-0.10, -0.75, 0, NonGridFixtureKind::Workstation);
            push_anchor(0.75, 0.75, 0, NonGridFixtureKind::Toilet);
            push_anchor(0.75, 0.45, 0, NonGridFixtureKind::Toilet);
            push_anchor(0.50, 0.75, 0, NonGridFixtureKind::Vanity);
            for lvl in 1..max_sim_storeys {
                let l = lvl as i8;
                for sx in [-0.50, -0.10, 0.30] {
                    push_anchor(sx, 0.25, l, NonGridFixtureKind::StageSeat);
                }
                push_anchor(0.0, -0.35, l, NonGridFixtureKind::EntertainmentSeat);
                push_anchor(0.75, 0.75, l, NonGridFixtureKind::Toilet);
                push_anchor(0.50, 0.75, l, NonGridFixtureKind::Vanity);
            }
        }
        NonGridBuildingRole::WorkshopIndustrial => {
            for (wx, wz) in [
                (-0.65, -0.20),
                (-0.20, -0.20),
                (0.25, -0.20),
                (-0.55, 0.35),
                (0.05, 0.35),
            ] {
                push_anchor(wx, wz, 0, NonGridFixtureKind::Workstation);
            }
            push_anchor(-0.75, 0.72, 0, NonGridFixtureKind::RetailShelf);
            push_anchor(-0.40, 0.72, 0, NonGridFixtureKind::RetailShelf);
            push_anchor(0.75, 0.75, 0, NonGridFixtureKind::Toilet);
            push_anchor(0.50, 0.75, 0, NonGridFixtureKind::Vanity);
            push_anchor(0.75, 0.45, 0, NonGridFixtureKind::Shower);
            for lvl in 1..max_sim_storeys {
                let l = lvl as i8;
                for wx in [-0.55, 0.0, 0.45] {
                    push_anchor(wx, 0.0, l, NonGridFixtureKind::Workstation);
                }
                push_anchor(0.75, 0.75, l, NonGridFixtureKind::Toilet);
                push_anchor(0.50, 0.75, l, NonGridFixtureKind::Vanity);
            }
        }
        NonGridBuildingRole::WarehouseDepot => {
            for (rx, rz) in [
                (-0.70, -0.30),
                (-0.30, -0.30),
                (0.15, -0.30),
                (-0.70, 0.25),
                (-0.30, 0.25),
                (0.15, 0.25),
            ] {
                push_anchor(rx, rz, 0, NonGridFixtureKind::RetailShelf);
            }
            push_anchor(-0.55, 0.72, 0, NonGridFixtureKind::Workstation);
            push_anchor(-0.10, 0.72, 0, NonGridFixtureKind::Workstation);
            push_anchor(0.75, 0.75, 0, NonGridFixtureKind::Toilet);
            push_anchor(0.50, 0.75, 0, NonGridFixtureKind::Vanity);
            for lvl in 1..max_sim_storeys {
                let l = lvl as i8;
                for rx in [-0.55, 0.0, 0.45] {
                    push_anchor(rx, 0.15, l, NonGridFixtureKind::RetailShelf);
                }
                push_anchor(-0.40, -0.45, l, NonGridFixtureKind::Workstation);
            }
        }
        NonGridBuildingRole::CivicHall => {
            for bx in [-0.70, -0.30, 0.15] {
                push_anchor(bx, 0.55, 0, NonGridFixtureKind::BookshopShelf);
            }
            for wx in [-0.55, 0.0, 0.45] {
                push_anchor(wx, -0.45, 0, NonGridFixtureKind::Workstation);
            }
            push_anchor(-0.40, 0.05, 0, NonGridFixtureKind::EntertainmentSeat);
            push_anchor(0.10, 0.05, 0, NonGridFixtureKind::EntertainmentSeat);
            push_anchor(-0.15, 0.25, 0, NonGridFixtureKind::StageSeat);
            push_anchor(0.35, 0.25, 0, NonGridFixtureKind::StageSeat);
            push_anchor(0.75, 0.75, 0, NonGridFixtureKind::Toilet);
            push_anchor(0.75, 0.45, 0, NonGridFixtureKind::Toilet);
            push_anchor(0.50, 0.75, 0, NonGridFixtureKind::Vanity);
            for lvl in 1..max_sim_storeys {
                let l = lvl as i8;
                push_anchor(-0.55, 0.35, l, NonGridFixtureKind::BookshopShelf);
                push_anchor(0.0, 0.35, l, NonGridFixtureKind::BookshopShelf);
                push_anchor(-0.35, -0.30, l, NonGridFixtureKind::Workstation);
                push_anchor(0.25, -0.30, l, NonGridFixtureKind::Workstation);
                push_anchor(0.75, 0.75, l, NonGridFixtureKind::Toilet);
                push_anchor(0.50, 0.75, l, NonGridFixtureKind::Vanity);
            }
        }
        NonGridBuildingRole::ClinicApothecary => {
            push_anchor(-0.70, -0.35, 0, NonGridFixtureKind::RetailShelf);
            push_anchor(-0.35, -0.35, 0, NonGridFixtureKind::RetailShelf);
            push_anchor(-0.70, 0.45, 0, NonGridFixtureKind::Fridge);
            push_anchor(-0.15, -0.55, 0, NonGridFixtureKind::Workstation);
            push_anchor(0.25, -0.35, 0, NonGridFixtureKind::Workstation);
            push_anchor(-0.35, 0.35, 0, NonGridFixtureKind::Bed);
            push_anchor(0.15, 0.35, 0, NonGridFixtureKind::Bed);
            push_anchor(0.75, 0.75, 0, NonGridFixtureKind::Toilet);
            push_anchor(0.50, 0.75, 0, NonGridFixtureKind::Vanity);
            for lvl in 1..max_sim_storeys {
                let l = lvl as i8;
                push_anchor(-0.55, 0.25, l, NonGridFixtureKind::Bed);
                push_anchor(0.0, 0.25, l, NonGridFixtureKind::Bed);
                push_anchor(0.45, 0.25, l, NonGridFixtureKind::Bed);
                push_anchor(-0.35, -0.45, l, NonGridFixtureKind::Workstation);
                push_anchor(0.75, 0.75, l, NonGridFixtureKind::Toilet);
                push_anchor(0.50, 0.75, l, NonGridFixtureKind::Vanity);
            }
        }
        NonGridBuildingRole::HotelLodging => {
            push_anchor(-0.55, -0.55, 0, NonGridFixtureKind::Workstation);
            push_anchor(-0.15, -0.55, 0, NonGridFixtureKind::Workstation);
            push_anchor(-0.55, 0.15, 0, NonGridFixtureKind::DiningSeat);
            push_anchor(-0.10, 0.15, 0, NonGridFixtureKind::DiningSeat);
            push_anchor(0.35, 0.15, 0, NonGridFixtureKind::EntertainmentSeat);
            push_anchor(-0.70, 0.70, 0, NonGridFixtureKind::Stove);
            push_anchor(-0.40, 0.70, 0, NonGridFixtureKind::Fridge);
            push_anchor(0.75, 0.75, 0, NonGridFixtureKind::Toilet);
            push_anchor(0.75, 0.45, 0, NonGridFixtureKind::Toilet);
            push_anchor(0.50, 0.75, 0, NonGridFixtureKind::Vanity);
            if max_sim_storeys == 1 {
                push_anchor(0.25, -0.25, 0, NonGridFixtureKind::Bed);
                push_anchor(0.50, 0.45, 0, NonGridFixtureKind::Shower);
            }
            for lvl in 1..max_sim_storeys {
                let l = lvl as i8;
                push_anchor(-0.65, 0.20, l, NonGridFixtureKind::Bed);
                push_anchor(-0.05, 0.20, l, NonGridFixtureKind::Bed);
                push_anchor(0.50, 0.20, l, NonGridFixtureKind::Bed);
                push_anchor(0.75, 0.75, l, NonGridFixtureKind::Toilet);
                push_anchor(0.15, 0.75, l, NonGridFixtureKind::Toilet);
                push_anchor(0.50, 0.75, l, NonGridFixtureKind::Vanity);
                push_anchor(-0.20, 0.75, l, NonGridFixtureKind::Vanity);
                push_anchor(0.75, 0.45, l, NonGridFixtureKind::Shower);
            }
        }
    }

    NonGridInteriorFixtures {
        building_id: b.id,
        settlement_id: b.settlement_id,
        role,
        door: b.door_world,
        approach: b.approach_world,
        entry,
        interior_tiles,
        storey_count,
        stair_tile,
        anchors,
        beds,
        toilets,
        showers,
        vanities,
        kitchens,
        dining_seats,
        workstations,
        retail_shelves,
        entertainment_seats,
    }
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
    let side = if lx.abs() / hw.max(0.1) >= lz.abs() / hd.max(0.1) {
        if lx >= 0.0 { 0u8 } else { 1u8 }
    } else if lz >= 0.0 {
        2u8
    } else {
        3u8
    };
    let (door, approach) = compute_cardinal_door_and_approach(obb, side, &|_| false);
    (side, door, approach)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BlockDistrict {
    CbdCore,
    MainStreetRow,
    RowhouseTerrace,
    CivicSquare,
    CentralPark,
    DetachedGarden,
    IndustrialWorks,
}

struct FitBuildingsOutput {
    buildings: Vec<NonGridBuilding>,
    central_parks: usize,
    civic_squares: usize,
    reclaimed_brownfields: usize,
    adaptive_reuse_buildings: usize,
    waterfront_capped_buildings: usize,
    venue_slots: Vec<VenueSlot>,
}

#[inline]
pub fn road_tier_walk_width_m(tier: RoadTier) -> f64 {
    match tier {
        RoadTier::Arterial => 2.0,
        RoadTier::Collector => 1.75,
        RoadTier::Local => 1.50,
        RoadTier::Alley => 0.0,
    }
}

fn coalesce_block_edges(raw: &[[f64; 2]]) -> Vec<([f64; 2], [f64; 2])> {
    if raw.len() < 3 {
        return Vec::new();
    }
    let mut ring = raw.to_vec();
    if polygon_signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    let n = ring.len();
    let mut out: Vec<([f64; 2], [f64; 2])> = Vec::with_capacity(n);
    for i in 0..n {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        let len = hypot2(a, b);
        if len < 0.8 {
            continue;
        }
        let dir = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
        if let Some(prev) = out.last_mut() {
            let plen = hypot2(prev.0, prev.1);
            if plen >= 0.8 {
                let pdir = [
                    (prev.1[0] - prev.0[0]) / plen,
                    (prev.1[1] - prev.0[1]) / plen,
                ];
                let dot = pdir[0] * dir[0] + pdir[1] * dir[1];
                // Merge consecutive chords turning < 8 deg (`cos 8° ≈ 0.9903`) and `<= 45 m` so
                // perimeter facades hug curved streetwalls tightly with consistent setbacks (`#597`).
                if dot >= 0.9903 && plen + len <= 45.0 {
                    prev.1 = b;
                    continue;
                }
            }
        }
        out.push((a, b));
    }
    if out.len() >= 2
        && let Some(&last) = out.last()
    {
        let first = out[0];
        let fl = hypot2(first.0, first.1);
        let ll = hypot2(last.0, last.1);
        if fl >= 0.8 && ll >= 0.8 {
            let fd = [
                (first.1[0] - first.0[0]) / fl,
                (first.1[1] - first.0[1]) / fl,
            ];
            let ld = [(last.1[0] - last.0[0]) / ll, (last.1[1] - last.0[1]) / ll];
            if fd[0] * ld[0] + fd[1] * ld[1] >= 0.9903 && fl + ll <= 45.0 {
                out[0].0 = last.0;
                out.pop();
            }
        }
    }
    out
}

fn obb_perimeter_samples(obb: OrientedBox) -> [[f64; 2]; 13] {
    let (hw, hd) = (obb.half_extents[0], obb.half_extents[1]);
    [
        obb.center,
        obb_to_world(obb, -hw, -hd),
        obb_to_world(obb, 0.0, -hd),
        obb_to_world(obb, hw, -hd),
        obb_to_world(obb, hw, 0.0),
        obb_to_world(obb, hw, hd),
        obb_to_world(obb, 0.0, hd),
        obb_to_world(obb, -hw, hd),
        obb_to_world(obb, -hw, 0.0),
        obb_to_world(obb, -hw * 0.5, -hd),
        obb_to_world(obb, hw * 0.5, -hd),
        obb_to_world(obb, -hw * 0.5, hd),
        obb_to_world(obb, hw * 0.5, hd),
    ]
}

fn obb_clears_town_edges_tight(
    obb: OrientedBox,
    edges: &[NonGridRoadEdge],
    edge_bins: &BTreeMap<Point, Vec<usize>>,
    extra_margin: f64,
) -> bool {
    let max_rad = obb.half_extents[0].hypot(obb.half_extents[1]);
    let pad = max_rad.ceil() as i32 + 12;
    let cx = obb.center[0].round() as i32;
    let cz = obb.center[1].round() as i32;
    let b0 = bin_point(cx - pad, cz - pad);
    let b1 = bin_point(cx + pad, cz + pad);
    let samples = obb_perimeter_samples(obb);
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
                let min_clear = f64::from(edge.tier.half_width_m())
                    + road_tier_walk_width_m(edge.tier)
                    + if edge.tier == RoadTier::Alley {
                        0.55
                    } else {
                        extra_margin
                    };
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

fn nearest_edge_in_bins(
    pt: [f64; 2],
    edges: &[NonGridRoadEdge],
    edge_bins: &BTreeMap<Point, Vec<usize>>,
) -> Option<(usize, f64)> {
    let bp = bin_point(pt[0].round() as i32, pt[1].round() as i32);
    let mut best: Option<(usize, f64)> = None;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let Some(list) = edge_bins.get(&Point::new(bp.x + dx, bp.y + dy)) else {
                continue;
            };
            for &eid in list {
                for seg in edges[eid].points.windows(2) {
                    let d2 =
                        pt_seg_dist_sq_2d(pt[0], pt[1], seg[0][0], seg[0][1], seg[1][0], seg[1][1]);
                    if best.is_none_or(|(_, bd)| d2 < bd) {
                        best = Some((eid, d2));
                    }
                }
            }
        }
    }
    best.map(|(i, d2)| (i, d2.sqrt()))
}

#[allow(clippy::too_many_arguments)]
fn fit_town_buildings(
    seed: u64,
    atlas: &RegionAtlas,
    settlement_id: u32,
    town_center: Point,
    town_radius_m: i32,
    actual_graph_r: f64,
    blocks: &[NonGridBlock],
    parcels: &mut [NonGridParcel],
    edges: &mut [NonGridRoadEdge],
    edge_bins: &BTreeMap<Point, Vec<usize>>,
    reserved_obbs: &[OrientedBox],
    syntax: Option<&SpaceSyntax>,
    polycentric_centers: &[Point],
    urban_planning: bool,
    doctrine: &crate::config::ArchetypeDoctrine,
) -> FitBuildingsOutput {
    let mut block_parcels: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (pi, p) in parcels.iter().enumerate() {
        block_parcels.entry(p.block_id).or_default().push(pi);
    }

    let mut out: Vec<NonGridBuilding> = Vec::new();
    let mut spatial: BTreeMap<Point, Vec<usize>> = BTreeMap::new();
    // Normalize density rings against actual built street-graph radius (`#597` Phase B) instead of
    // a fixed 540 m clamp so every town transitions smoothly from CBD -> mid-rise -> rowhouse -> detached.
    let core_scale = actual_graph_r.max(120.0);
    let town_h = sample(seed, NON_GRID_SALT ^ 0x22, town_center.x, town_center.y);
    let town_phase = ((town_h % 360) as f64) * (PI / 180.0);
    // Coherent peripheral downwind industrial/works sector angle per town.
    let ind_sector_angle = town_phase + PI * 0.65;

    let collides_existing = |cand: OrientedBox,
                             pad_m: f64,
                             out: &[NonGridBuilding],
                             spatial: &BTreeMap<Point, Vec<usize>>|
     -> bool {
        let r = cand.half_extents[0].hypot(cand.half_extents[1]).ceil() as i32 + 3;
        let cx = cand.center[0].round() as i32;
        let cz = cand.center[1].round() as i32;
        let b0 = bin_point(cx - r, cz - r);
        let b1 = bin_point(cx + r, cz + r);
        for by in b0.y..=b1.y {
            for bx in b0.x..=b1.x {
                if let Some(list) = spatial.get(&Point::new(bx, by))
                    && list
                        .iter()
                        .any(|&oi| obb_overlaps(cand, out[oi].obb, pad_m))
                {
                    return true;
                }
            }
        }
        false
    };

    let insert_spatial =
        |idx: usize, obb: OrientedBox, spatial: &mut BTreeMap<Point, Vec<usize>>| {
            let r = obb.half_extents[0].hypot(obb.half_extents[1]).ceil() as i32 + 2;
            let cx = obb.center[0].round() as i32;
            let cz = obb.center[1].round() as i32;
            let b0 = bin_point(cx - r, cz - r);
            let b1 = bin_point(cx + r, cz + r);
            for by in b0.y..=b1.y {
                for bx in b0.x..=b1.x {
                    spatial.entry(Point::new(bx, by)).or_default().push(idx);
                }
            }
        };

    // Deterministic nearest parcel id inside a block for identity/domain linkage.
    let nearest_parcel_id = |block_id: usize, pt: [f64; 2]| -> usize {
        block_parcels
            .get(&block_id)
            .and_then(|list| {
                list.iter().copied().min_by(|&a, &b| {
                    hypot2(parcels[a].obb.center, pt).total_cmp(&hypot2(parcels[b].obb.center, pt))
                })
            })
            .unwrap_or(0)
    };

    let make_identity = |block_id: usize,
                         block_center: Point,
                         slot_uid: usize,
                         pt: [f64; 2],
                         use_kind: ParcelUse,
                         district: BlockDistrict| {
        let pc = Point::new(pt[0].round() as i32, pt[1].round() as i32);
        let is_res = use_kind == ParcelUse::Residential;
        let is_civ = use_kind == ParcelUse::Civic;
        let mut id = if urban_planning {
            crate::design::resolve_non_grid_identity_warped(
                seed,
                town_center,
                town_radius_m,
                settlement_id,
                block_id,
                block_center,
                slot_uid,
                pc,
                is_res,
                is_civ,
            )
        } else {
            crate::design::resolve_non_grid_identity(
                seed,
                town_center,
                town_radius_m,
                settlement_id,
                block_id,
                block_center,
                slot_uid,
                pc,
                is_res,
                is_civ,
            )
        };
        // Mix curated district-appropriate epochs/genres per lot so attached streetwalls display
        // authentic North American / European grain while preserving high Jacobs epoch entropy.
        let h = sample(
            seed,
            NON_GRID_SALT ^ 0x91e1,
            block_id as i32,
            slot_uid as i32,
        );
        use crate::design::{ArchitecturalGenre as G, BuiltEpoch as E};
        let pool: &[G] = match district {
            BlockDistrict::CbdCore => &[
                G::PrairieChicago,
                G::ArtDeco,
                G::BeauxArtsHaussmann,
                G::IndustrialHeritage,
                G::BauhausModern,
                G::MassTimberContemporary,
            ],
            BlockDistrict::MainStreetRow => &[
                G::PrairieChicago,
                G::BeauxArtsHaussmann,
                G::IndustrialHeritage,
                G::ArtDeco,
                G::NordicTimberBrick,
            ],
            BlockDistrict::RowhouseTerrace => &[
                G::PrairieChicago,
                G::BeauxArtsHaussmann,
                G::NordicTimberBrick,
                G::ArtsAndCrafts,
                G::IndustrialHeritage,
            ],
            BlockDistrict::CivicSquare => &[
                G::BeauxArtsHaussmann,
                G::ArtDeco,
                G::PrairieChicago,
                G::NordicTimberBrick,
            ],
            BlockDistrict::DetachedGarden | BlockDistrict::CentralPark => &[
                G::ArtsAndCrafts,
                G::NordicTimberBrick,
                G::PrairieChicago,
                G::MachiyaTimber,
            ],
            BlockDistrict::IndustrialWorks => {
                &[G::IndustrialHeritage, G::BauhausModern, G::PrairieChicago]
            }
        };
        if (h & 3) != 0 {
            id.genre = pool[((h >> 2) as usize) % pool.len()];
        }
        id.epoch = match (h >> 8) % 5 {
            0 => E::Pre1900,
            1 => E::Interwar1920,
            2 => E::MidCentury1960,
            3 => E::LateModern1995,
            _ => E::Contemporary2020,
        };
        id.palette_idx = ((h >> 13) % 3) as u8;
        id
    };

    // Sort blocks by distance from core so landmark CBD perimeter anchors win tight shared corners.
    let mut block_order: Vec<(usize, Point, f64)> = blocks
        .iter()
        .filter(|b| !b.is_sliver && b.area_m2 >= 420.0 && b.vertices.len() >= 3)
        .map(|b| {
            let n = b.vertices.len() as f64;
            let sx: f64 = b.vertices.iter().map(|v| v[0]).sum();
            let sz: f64 = b.vertices.iter().map(|v| v[1]).sum();
            let c_arr = [sx / n, sz / n];
            let d = nearest_hub_dist_m(c_arr, town_center, polycentric_centers);
            (
                b.id,
                Point::new(c_arr[0].round() as i32, c_arr[1].round() as i32),
                d,
            )
        })
        .collect();
    block_order.sort_by(|a, b| a.2.total_cmp(&b.2).then_with(|| a.0.cmp(&b.0)));

    let mut slot_counter = 1usize;
    let mut central_parks = 0usize;
    let mut civic_squares = 0usize;
    let mut waterfront_capped_buildings = 0usize;
    let mut venue_slots: Vec<VenueSlot> = Vec::new();
    let mut park_block_ids: BTreeSet<usize> = BTreeSet::new();
    let mut industrial_block_ids: BTreeSet<usize> = BTreeSet::new();
    let tc_f = [f64::from(town_center.x), f64::from(town_center.y)];
    let mut inner_filtered_centers: Vec<([f64; 2], f64)> = Vec::new();
    let angle_diff = |a: f64, b: f64| -> f64 {
        let mut d = (a - b) % TAU;
        if d > PI {
            d -= TAU;
        } else if d < -PI {
            d += TAU;
        }
        d.abs()
    };
    let effective_r_frac = |bc_f: [f64; 2], hub_d: f64| -> (f64, f64, f64) {
        let primary_d = hypot2(bc_f, tc_f);
        let primary_frac = (primary_d / core_scale).clamp(0.0, 1.35);
        // Attenuate satellite-hub pull as `primary_frac` nears the rural frontier so outer
        // polycentric hearts never roll `CbdCore` skyscrapers (`#597` Phase B).
        let sat_pull = (1.0 - ((primary_frac - 0.35) / 0.50).clamp(0.0, 1.0)) * 0.45;
        let effective_d = primary_d * (1.0 - sat_pull) + hub_d * sat_pull;
        let mut r_frac = (effective_d / core_scale).clamp(0.0, 1.35);
        if primary_frac > 0.55 {
            r_frac = r_frac.max(doctrine.cbd_radius_frac + 0.08);
        }
        (r_frac, effective_d, primary_frac)
    };
    let seam_dist = |r_frac: f64| {
        (r_frac - doctrine.main_street_radius_frac)
            .abs()
            .min((r_frac - doctrine.rowhouse_radius_frac).abs())
    };
    let block_borders_freight_corridor = |block: &NonGridBlock| -> bool {
        let n = block.vertices.len();
        (0..n).any(|i| {
            let a = block.vertices[i];
            let b = block.vertices[(i + 1) % n];
            let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
            nearest_edge_in_bins(mid, edges, edge_bins).is_some_and(|(ei, d)| {
                d <= 14.0 && matches!(edges[ei].tier, RoadTier::Arterial | RoadTier::Collector)
            })
        })
    };

    // Pre-select dedicated peripheral downwind `IndustrialWorks` blocks along freight corridors
    // so residential terraces stay cleanly buffered from workshops and depots (`#597` Phase B).
    let mut industrial_centers: Vec<[f64; 2]> = Vec::new();
    for &(block_id, block_center, hub_d) in &block_order {
        let block = &blocks[block_id];
        let bc_f = [f64::from(block_center.x), f64::from(block_center.y)];
        let (r_frac, _, primary_frac) = effective_r_frac(bc_f, hub_d);
        let bearing = (bc_f[1] - tc_f[1]).atan2(bc_f[0] - tc_f[0]);
        let in_ind_sector = angle_diff(bearing, ind_sector_angle) <= 0.58;
        if block.id > 0
            && in_ind_sector
            && primary_frac >= 0.46
            && (doctrine.main_street_radius_frac * 0.88..=0.90).contains(&r_frac)
            && block.area_m2 >= 900.0
            && block_borders_freight_corridor(block)
        {
            industrial_block_ids.insert(block_id);
            industrial_centers.push(bc_f);
        }
    }
    if industrial_block_ids.is_empty()
        && block_order.len() >= 10
        && let Some(&(block_id, block_center, _)) = block_order
            .iter()
            .filter(|&&(bid, bc, hd)| {
                let b = &blocks[bid];
                let bc_f = [f64::from(bc.x), f64::from(bc.y)];
                let (rf, _, pf) = effective_r_frac(bc_f, hd);
                bid > 0 && pf >= 0.42 && (0.42..=0.92).contains(&rf) && b.area_m2 >= 750.0
            })
            .min_by(|&&(_, ca, _), &&(_, cb, _)| {
                let ba = (f64::from(ca.y) - tc_f[1]).atan2(f64::from(ca.x) - tc_f[0]);
                let bb = (f64::from(cb.y) - tc_f[1]).atan2(f64::from(cb.x) - tc_f[0]);
                angle_diff(ba, ind_sector_angle).total_cmp(&angle_diff(bb, ind_sector_angle))
            })
    {
        industrial_block_ids.insert(block_id);
        industrial_centers.push([f64::from(block_center.x), f64::from(block_center.y)]);
    }

    // Green-seam buffer block separating the industrial works sector from residential/core blocks.
    let mut industrial_buffer_block: Option<usize> = None;
    if !industrial_centers.is_empty() && block_order.len() >= 12 {
        industrial_buffer_block = block_order
            .iter()
            .filter(|&&(bid, bc, _)| {
                if bid == 0 || industrial_block_ids.contains(&bid) {
                    return false;
                }
                let b = &blocks[bid];
                if !(900.0..=10_500.0).contains(&b.area_m2) {
                    return false;
                }
                let bc_f = [f64::from(bc.x), f64::from(bc.y)];
                industrial_centers
                    .iter()
                    .any(|&ic| hypot2(bc_f, ic) <= 105.0)
            })
            .min_by(|&&(id_a, ca, _), &&(id_b, cb, _)| {
                let da = hypot2([f64::from(ca.x), f64::from(ca.y)], tc_f);
                let db = hypot2([f64::from(cb.x), f64::from(cb.y)], tc_f);
                da.total_cmp(&db).then(id_a.cmp(&id_b))
            })
            .map(|&(bid, _, _)| bid);
    }

    let has_natural_park = industrial_buffer_block.is_some()
        || (doctrine.green_seam_friction_weight >= 0.7
            && block_order.iter().any(|&(block_id, block_center, hub_d)| {
                let block = &blocks[block_id];
                let bc_f = [f64::from(block_center.x), f64::from(block_center.y)];
                let (r_frac, _, _) = effective_r_frac(bc_f, hub_d);
                block.id > 0
                    && !industrial_block_ids.contains(&block_id)
                    && seam_dist(r_frac) < 0.11
                    && block_id.is_multiple_of(doctrine.central_park_mod.max(2))
                    && (1_200.0..=9_500.0).contains(&block.area_m2)
            }));
    // `P1` fallback (`v11c`): when modulo selection misses on a seed (e.g. seed 573114), reserve
    // the single zone-seam block closest to the ideal transition ring so every town has >= 1 park.
    let forced_park_block: Option<usize> =
        if !has_natural_park && doctrine.green_seam_friction_weight >= 0.7 && blocks.len() >= 12 {
            block_order
                .iter()
                .filter(|&&(block_id, _, _)| {
                    let b = &blocks[block_id];
                    b.id > 0
                        && !industrial_block_ids.contains(&block_id)
                        && (1_200.0..=11_500.0).contains(&b.area_m2)
                })
                .min_by(|&&(id_a, ca, ha), &&(id_b, cb, hb)| {
                    let (ra, _, _) = effective_r_frac([f64::from(ca.x), f64::from(ca.y)], ha);
                    let (rb, _, _) = effective_r_frac([f64::from(cb.x), f64::from(cb.y)], hb);
                    seam_dist(ra)
                        .total_cmp(&seam_dist(rb))
                        .then(id_a.cmp(&id_b))
                })
                .map(|&(block_id, _, _)| block_id)
        } else {
            None
        };

    for (block_id, block_center, hub_d) in block_order {
        let block = &blocks[block_id];
        let mut ccw_poly = block.vertices.clone();
        if polygon_signed_area(&ccw_poly) < 0.0 {
            ccw_poly.reverse();
        }
        let faces = coalesce_block_edges(&ccw_poly);
        if faces.is_empty() {
            continue;
        }
        let bc_f = [f64::from(block_center.x), f64::from(block_center.y)];
        let (r_frac, effective_d, _primary_frac) = effective_r_frac(bc_f, hub_d);
        let industrial_dist_m = industrial_centers
            .iter()
            .map(|&ic| hypot2(bc_f, ic))
            .fold(f64::INFINITY, f64::min)
            .min(900.0);
        let bh = sample(
            seed,
            NON_GRID_SALT ^ 0x3b4d,
            settlement_id as i32,
            block_id as i32,
        );

        // Declarative Velora `P1`/`P2`/`P6` district classification from `district_doctrine.ron`.
        let is_industrial_block = industrial_block_ids.contains(&block_id);
        let on_zone_seam = (r_frac - doctrine.main_street_radius_frac).abs() < 0.11
            || (r_frac - doctrine.rowhouse_radius_frac).abs() < 0.11;
        let is_central_park = !is_industrial_block
            && (forced_park_block == Some(block_id)
                || industrial_buffer_block == Some(block_id)
                || (block.id > 0
                    && (on_zone_seam && doctrine.green_seam_friction_weight >= 0.7)
                    && block_id.is_multiple_of(doctrine.central_park_mod.max(2))
                    && (1_200.0..=9_500.0).contains(&block.area_m2)));
        let is_civic_anchor = !is_central_park
            && !is_industrial_block
            && r_frac < doctrine.rowhouse_radius_frac + 0.08
            && block.id > 0
            && block_id.is_multiple_of(doctrine.civic_anchor_mod.max(2))
            && (1_400.0..=10_500.0).contains(&block.area_m2);
        let default_district = if is_industrial_block {
            BlockDistrict::IndustrialWorks
        } else if is_central_park {
            central_parks += 1;
            park_block_ids.insert(block_id);
            inner_filtered_centers.push((bc_f, block.area_m2.sqrt() * 0.65));
            BlockDistrict::CentralPark
        } else if is_civic_anchor {
            civic_squares += 1;
            inner_filtered_centers.push((bc_f, block.area_m2.sqrt() * 0.65));
            venue_slots.push(VenueSlot {
                center: block_center,
                angle_rad: 0.0,
                width_m: 18.0,
                depth_m: 18.0,
                is_plaza: true,
            });
            BlockDistrict::CivicSquare
        } else if r_frac < doctrine.cbd_radius_frac {
            BlockDistrict::CbdCore
        } else if r_frac < doctrine.main_street_radius_frac {
            if (bh % 5) < 3 {
                BlockDistrict::MainStreetRow
            } else {
                inner_filtered_centers.push((bc_f, block.area_m2.sqrt() * 0.55));
                BlockDistrict::RowhouseTerrace
            }
        } else if r_frac < doctrine.rowhouse_radius_frac {
            inner_filtered_centers.push((bc_f, block.area_m2.sqrt() * 0.55));
            BlockDistrict::RowhouseTerrace
        } else {
            inner_filtered_centers.push((bc_f, block.area_m2.sqrt() * 0.55));
            BlockDistrict::DetachedGarden
        };
        if default_district == BlockDistrict::CentralPark {
            continue;
        }

        // For CivicSquare anchor blocks, leave the longest face open as a framed public fountain plaza.
        let open_plaza_face = if default_district == BlockDistrict::CivicSquare {
            faces
                .iter()
                .enumerate()
                .max_by(|a, b| hypot2(a.1.0, a.1.1).total_cmp(&hypot2(b.1.0, b.1.1)))
                .map(|(i, _)| i)
        } else {
            None
        };

        let mut block_placed = 0usize;
        for (fi, &(a, b)) in faces.iter().enumerate() {
            if open_plaza_face == Some(fi) {
                continue;
            }
            let edge_len = hypot2(a, b);
            if edge_len < 12.0 {
                continue;
            }
            let t = [(b[0] - a[0]) / edge_len, (b[1] - a[1]) / edge_len];
            // Inward normal for CCW polygon (verified against `obb_to_world` where `lz = -hd` faces outward).
            let n = [-t[1], t[0]];
            let angle_rad = t[1].atan2(t[0]);
            let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
            let near = nearest_edge_in_bins(mid, edges, edge_bins);
            let tier = near.map_or(RoadTier::Local, |(ei, _)| edges[ei].tier);
            if tier == RoadTier::Alley {
                continue;
            }
            let choice = near
                .and_then(|(ei, _)| syntax.map(|s| s.edge_choice[ei]))
                .unwrap_or(0.30);

            // Edge-level modulation: calm side streets inside mid-ring step down into attached rowhouses,
            // while high-choice arterials sustain vibrant mixed-use commercial main-street walls.
            // `P4` Waterfront reclamation gradient: keep public shoreline faces terraced & low-rise
            // so inland districts retain open river/lakefront sightlines.
            let wp = Point::new(
                (mid[0] - n[0] * (f64::from(tier.half_width_m()) + 22.0)).round() as i32,
                (mid[1] - n[1] * (f64::from(tier.half_width_m()) + 22.0)).round() as i32,
            );
            let is_public_waterfront = RegionAtlas::contains(wp)
                && (atlas.is_lake(wp) || atlas.is_inland_water(wp) || !atlas.is_dry_ground(wp))
                && (((bh ^ fi as u64) % 100) as f64) < doctrine.waterfront_public_share * 100.0;

            let district = match default_district {
                BlockDistrict::CentralPark => continue,
                BlockDistrict::CivicSquare => BlockDistrict::CivicSquare,
                BlockDistrict::IndustrialWorks => BlockDistrict::IndustrialWorks,
                BlockDistrict::CbdCore
                    if tier == RoadTier::Local && (bh + fi as u64).is_multiple_of(3) =>
                {
                    BlockDistrict::MainStreetRow
                }
                BlockDistrict::MainStreetRow if tier == RoadTier::Local && choice < 0.24 => {
                    BlockDistrict::RowhouseTerrace
                }
                BlockDistrict::RowhouseTerrace if tier == RoadTier::Arterial && choice > 0.36 => {
                    BlockDistrict::MainStreetRow
                }
                other => other,
            };

            // Wire Alonso-Muth-Mills `bid_rent_value` + `TransectZone` (`urban_planning.rs`) into
            // smooth height caps so skyline steps `8-10F -> 4-6F -> 2-3F -> 1-2F`.
            let bid_rent = super::urban_planning::bid_rent_value(
                effective_d,
                core_scale * 0.42,
                hub_d,
                seam_dist(r_frac) * core_scale,
                choice,
                industrial_dist_m,
            );
            let transect = super::urban_planning::TransectZone::from_bid_rent(bid_rent);
            let transect_max_storeys: u8 = match (district, transect) {
                (
                    BlockDistrict::CbdCore,
                    super::urban_planning::TransectZone::T6UrbanCore
                    | super::urban_planning::TransectZone::T5UrbanCenter,
                ) => 10,
                (BlockDistrict::CbdCore, _) => 8,
                (
                    BlockDistrict::MainStreetRow,
                    super::urban_planning::TransectZone::T6UrbanCore
                    | super::urban_planning::TransectZone::T5UrbanCenter,
                ) => 6,
                (
                    BlockDistrict::MainStreetRow,
                    super::urban_planning::TransectZone::T4GeneralUrban,
                ) => 5,
                (BlockDistrict::MainStreetRow, _) => 4,
                (BlockDistrict::CivicSquare, _) => 5,
                (BlockDistrict::RowhouseTerrace, _) => 3,
                (BlockDistrict::IndustrialWorks, _) => 3,
                (BlockDistrict::DetachedGarden | BlockDistrict::CentralPark, _) => 2,
            };

            let road_hw = f64::from(tier.half_width_m());
            let walk_w = road_tier_walk_width_m(tier);
            let corner_trim = (road_hw * 0.72 + walk_w + 0.55).min(edge_len * 0.22);
            let usable_end = edge_len - corner_trim;
            if usable_end - corner_trim < 7.0 {
                continue;
            }
            // Carve at least one `>= 3.0 m` clear (`3.8 m` span) paved pedestrian breezeway on any
            // perimeter face `> 55 m` so inner courtyards & mews are never sealed off (`#597`).
            let breezeway_span = if edge_len > 55.0
                && !matches!(
                    district,
                    BlockDistrict::DetachedGarden | BlockDistrict::IndustrialWorks
                ) {
                let mid_s = edge_len * 0.5;
                Some((mid_s - 1.9, mid_s + 1.9))
            } else {
                None
            };

            let mut cursor = corner_trim;
            let mut slot_idx = 0usize;
            let mut prev_storeys: u8 = 0;

            while cursor + 6.4 <= usable_end {
                if let Some((bw0, bw1)) = breezeway_span
                    && cursor >= bw0 - 0.5
                    && cursor < bw1
                {
                    cursor = bw1;
                    if cursor + 6.4 > usable_end {
                        break;
                    }
                }
                let remaining = match breezeway_span {
                    Some((bw0, _)) if cursor < bw0 => bw0 - cursor,
                    _ => usable_end - cursor,
                };
                if remaining < 6.0 {
                    if let Some((bw0, bw1)) = breezeway_span
                        && cursor < bw1
                        && bw0 >= cursor
                    {
                        cursor = bw1;
                        continue;
                    }
                    break;
                }
                let sh = sample(
                    seed,
                    NON_GRID_SALT ^ 0x6f2a ^ ((block_id as u64) << 16),
                    fi as i32,
                    slot_idx as i32,
                );
                let u01 = |shift: u32| -> f64 { (((sh >> shift) & 0xff) as f64) / 255.0 };
                let is_first = slot_idx == 0;
                let is_last_hint = remaining <= 17.5;
                let is_corner =
                    (is_first || is_last_hint) && district != BlockDistrict::DetachedGarden;

                let (base_w, base_d, gap, pad, setback, typology, mut storeys) = match district {
                    BlockDistrict::CbdCore => {
                        if is_corner {
                            let w = 13.0 + u01(0) * 5.5;
                            let d = 12.0 + u01(8) * 4.0;
                            let (typ, st) = if (sh >> 16).is_multiple_of(2) {
                                (
                                    NonGridTypology::SteppedPodiumTower,
                                    7 + ((sh >> 20) % 4) as u8,
                                )
                            } else {
                                (NonGridTypology::CornerAnchor, 5 + ((sh >> 20) % 3) as u8)
                            };
                            (w, d, 0.14, 0.04, 0.28, typ, st)
                        } else {
                            let roll = (sh >> 16) % 10;
                            let (w, d, typ, st) = match roll {
                                0..=2 => (
                                    12.5 + u01(0) * 4.5,
                                    11.8 + u01(8) * 3.8,
                                    NonGridTypology::SteppedPodiumTower,
                                    6 + ((sh >> 20) % 4) as u8,
                                ),
                                3..=4 => (
                                    14.5 + u01(0) * 5.0,
                                    12.2 + u01(8) * 3.6,
                                    NonGridTypology::PerimeterU,
                                    4 + ((sh >> 20) % 3) as u8,
                                ),
                                5..=6 => (
                                    11.2 + u01(0) * 4.2,
                                    11.2 + u01(8) * 3.4,
                                    NonGridTypology::PerimeterL,
                                    4 + ((sh >> 20) % 3) as u8,
                                ),
                                _ => (
                                    8.2 + u01(0) * 3.6,
                                    10.0 + u01(8) * 2.8,
                                    NonGridTypology::StreetwallShop,
                                    2 + ((sh >> 20) % 2) as u8,
                                ),
                            };
                            (w, d, 0.14, 0.04, 0.28 + u01(24) * 0.28, typ, st)
                        }
                    }
                    BlockDistrict::MainStreetRow => {
                        if is_corner {
                            let w = 11.5 + u01(0) * 4.0;
                            let d = 11.0 + u01(8) * 3.2;
                            let (typ, st) = if (sh >> 16).is_multiple_of(4) {
                                (
                                    NonGridTypology::SteppedPodiumTower,
                                    5 + ((sh >> 20) % 2) as u8,
                                )
                            } else {
                                (NonGridTypology::CornerAnchor, 4 + ((sh >> 20) % 3) as u8)
                            };
                            (w, d, 0.14, 0.04, 0.30, typ, st)
                        } else {
                            let roll = (sh >> 16) % 10;
                            let (w, d, typ, st) = match roll {
                                0..=1 => (
                                    14.0 + u01(0) * 4.6,
                                    11.6 + u01(8) * 3.0,
                                    NonGridTypology::PerimeterU,
                                    3 + ((sh >> 20) % 3) as u8,
                                ),
                                2..=4 => (
                                    11.0 + u01(0) * 3.8,
                                    10.6 + u01(8) * 2.8,
                                    NonGridTypology::PerimeterL,
                                    3 + ((sh >> 20) % 3) as u8,
                                ),
                                5..=8 => (
                                    8.0 + u01(0) * 3.8,
                                    9.6 + u01(8) * 2.6,
                                    NonGridTypology::StreetwallShop,
                                    2 + ((sh >> 20) % 3) as u8,
                                ),
                                _ => (
                                    7.0 + u01(0) * 1.8,
                                    10.0 + u01(8) * 2.0,
                                    NonGridTypology::RowhouseBay,
                                    2 + ((sh >> 20) % 2) as u8,
                                ),
                            };
                            (w, d, 0.14, 0.04, 0.30 + u01(24) * 0.32, typ, st)
                        }
                    }
                    BlockDistrict::CivicSquare => {
                        let w = 13.5 + u01(0) * 6.0;
                        let d = 11.4 + u01(8) * 3.6;
                        let (typ, st) = if is_corner {
                            (NonGridTypology::CornerAnchor, 4 + ((sh >> 20) % 2) as u8)
                        } else {
                            (NonGridTypology::CivicHall, 3 + ((sh >> 20) % 3) as u8)
                        };
                        (w, d, 0.18, 0.05, 0.45, typ, st)
                    }
                    BlockDistrict::RowhouseTerrace => {
                        if is_corner {
                            let w = 9.0 + u01(0) * 2.8;
                            let d = 10.2 + u01(8) * 2.4;
                            (
                                w,
                                d,
                                0.10,
                                0.02,
                                0.45,
                                NonGridTypology::CornerAnchor,
                                3 + ((sh >> 20) % 2) as u8,
                            )
                        } else {
                            let w = 6.4 + u01(0) * 2.1;
                            let d = 9.6 + u01(8) * 2.8;
                            let st = 2 + ((sh >> 20) % 2) as u8;
                            let jog = (u01(24) - 0.45) * 0.85;
                            (
                                w,
                                d,
                                0.08,
                                0.02,
                                1.15 + jog,
                                NonGridTypology::RowhouseBay,
                                st,
                            )
                        }
                    }
                    BlockDistrict::DetachedGarden | BlockDistrict::CentralPark => {
                        let w = 9.4 + u01(0) * 3.8;
                        let d = 8.0 + u01(8) * 2.8;
                        let st = 1 + ((sh >> 20) % 2) as u8;
                        (
                            w,
                            d,
                            3.8 + u01(28) * 2.0,
                            2.2,
                            3.2 + u01(24) * 1.4,
                            NonGridTypology::DetachedLCottage,
                            st,
                        )
                    }
                    BlockDistrict::IndustrialWorks => {
                        let w = 12.2 + u01(0) * 5.4;
                        let d = 10.8 + u01(8) * 3.8;
                        let st = 1 + ((sh >> 20) % 2) as u8;
                        (
                            w,
                            d,
                            2.4 + u01(28) * 1.4,
                            1.1,
                            1.8 + u01(24) * 0.9,
                            NonGridTypology::StreetwallShop,
                            st,
                        )
                    }
                };

                // Stretch the final bay lightly so attached rows terminate neatly at the corner line.
                let w_fit = if remaining < base_w + 5.6 && remaining <= base_w * 1.38 {
                    remaining
                } else {
                    base_w.min(remaining)
                };
                if w_fit < 6.0 {
                    break;
                }

                // Avoid monotonous flat rooflines when two attached mid-block neighbors touch.
                if storeys == prev_storeys && !is_corner {
                    storeys = match district {
                        BlockDistrict::CbdCore => {
                            if storeys >= 7 {
                                storeys - 2
                            } else {
                                storeys + 2
                            }
                        }
                        BlockDistrict::MainStreetRow => {
                            if storeys >= 4 {
                                storeys - 1
                            } else {
                                storeys + 1
                            }
                        }
                        BlockDistrict::RowhouseTerrace => {
                            if storeys == 2 {
                                3
                            } else {
                                2
                            }
                        }
                        _ => storeys,
                    };
                }

                storeys = storeys.min(transect_max_storeys).max(1);
                if is_public_waterfront && storeys > doctrine.waterfront_max_storeys {
                    storeys = doctrine.waterfront_max_storeys.max(2);
                }

                let mut placed = false;
                let s_mid = cursor + w_fit * 0.5;
                let edge_pt = [a[0] + t[0] * s_mid, a[1] + t[1] * s_mid];
                let build_to = road_hw + walk_w + setback;

                'fit: for &d_scale in &[1.0_f64, 0.84, 0.70, 0.58] {
                    for &w_scale in &[1.0_f64, 0.82] {
                        let tw = w_fit * w_scale;
                        let td = base_d * d_scale;
                        if tw < 5.8 || td < 5.8 {
                            continue;
                        }
                        let center = [
                            edge_pt[0] + n[0] * (build_to + td * 0.5),
                            edge_pt[1] + n[1] * (build_to + td * 0.5),
                        ];
                        let cand = OrientedBox {
                            center,
                            half_extents: [tw * 0.5, td * 0.5],
                            angle_rad,
                        };
                        if !obb_perimeter_samples(cand)
                            .iter()
                            .all(|&pt| point_in_poly_2d(pt, &ccw_poly))
                        {
                            continue;
                        }
                        if !obb_clears_town_edges_tight(cand, edges, edge_bins, 0.14) {
                            continue;
                        }
                        if reserved_obbs
                            .iter()
                            .any(|&res| obb_overlaps(cand, res, 4.0))
                        {
                            continue;
                        }
                        if collides_existing(cand, pad, &out, &spatial) {
                            continue;
                        }
                        let parcel_id = nearest_parcel_id(block_id, center);
                        // Respect `apply_space_syntax_zoning` parcel assignments when enabled while
                        // enforcing dedicated `IndustrialWorks` and `CivicSquare` districts (`#597`).
                        let use_kind = if district == BlockDistrict::IndustrialWorks {
                            ParcelUse::Industrial
                        } else if district == BlockDistrict::CivicSquare {
                            ParcelUse::Civic
                        } else if urban_planning
                            && let Some(su) = parcels
                                .get(parcel_id)
                                .map(|p| p.use_kind)
                                .filter(|&u| u != ParcelUse::PocketPark)
                        {
                            su
                        } else {
                            match typology {
                                NonGridTypology::CivicHall => ParcelUse::Civic,
                                NonGridTypology::SteppedPodiumTower
                                | NonGridTypology::CornerAnchor
                                | NonGridTypology::StreetwallShop => ParcelUse::Commercial,
                                NonGridTypology::PerimeterL | NonGridTypology::PerimeterU => {
                                    if matches!(
                                        district,
                                        BlockDistrict::CbdCore | BlockDistrict::MainStreetRow
                                    ) {
                                        ParcelUse::Commercial
                                    } else {
                                        ParcelUse::Residential
                                    }
                                }
                                NonGridTypology::RowhouseBay
                                | NonGridTypology::DetachedLCottage => ParcelUse::Residential,
                            }
                        };
                        // Downgrade compound L/U when depth shrunk sharply near an acute wedge corner.
                        let eff_typology = if matches!(
                            typology,
                            NonGridTypology::PerimeterL | NonGridTypology::PerimeterU
                        ) && td < 8.8
                        {
                            NonGridTypology::StreetwallShop
                        } else if typology == NonGridTypology::PerimeterU && tw < 12.2 {
                            NonGridTypology::PerimeterL
                        } else {
                            typology
                        };
                        let (door_world, approach_world) =
                            compute_cardinal_door_and_approach(cand, 3, &|pt| {
                                let pb = bin_point(pt.x, pt.y);
                                spatial.get(&pb).is_some_and(|list| {
                                    list.iter().any(|&oi| {
                                        out[oi].contains_padded(
                                            f64::from(pt.x),
                                            f64::from(pt.y),
                                            0.15,
                                        )
                                    })
                                })
                            });
                        let style_hash = sample(
                            seed,
                            NON_GRID_SALT ^ 0xa53c,
                            (block_id * 97 + fi * 13 + slot_idx) as i32,
                            settlement_id as i32,
                        );
                        let identity = make_identity(
                            block_id,
                            block_center,
                            slot_counter,
                            center,
                            use_kind,
                            district,
                        );
                        let idx = out.len();
                        out.push(NonGridBuilding {
                            id: style_hash
                                ^ (slot_counter as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15),
                            settlement_id,
                            block_id,
                            parcel_id,
                            use_kind,
                            obb: cand,
                            front_side: 3, // local -Z points outward along `-n` straight to the sidewalk
                            storeys,
                            typology: eff_typology,
                            party_sides: 0,
                            style_hash,
                            door_world,
                            approach_world,
                            identity,
                        });
                        if is_public_waterfront {
                            waterfront_capped_buildings += 1;
                        }
                        if matches!(
                            eff_typology,
                            NonGridTypology::CornerAnchor
                                | NonGridTypology::StreetwallShop
                                | NonGridTypology::CivicHall
                        ) && tw >= 11.5
                            && td >= 9.5
                            && venue_slots.len() < 48
                            && (is_corner || slot_idx.is_multiple_of(4))
                        {
                            venue_slots.push(VenueSlot {
                                center: Point::new(
                                    center[0].round() as i32,
                                    center[1].round() as i32,
                                ),
                                angle_rad,
                                width_m: tw as f32,
                                depth_m: td as f32,
                                is_plaza: eff_typology == NonGridTypology::CivicHall,
                            });
                        }
                        insert_spatial(idx, cand, &mut spatial);
                        slot_counter += 1;
                        block_placed += 1;
                        prev_storeys = storeys;
                        cursor += tw + gap;
                        placed = true;
                        break 'fit;
                    }
                }
                if !placed {
                    // Advance smoothly past an alley entrance mouth or acute pinched vertex.
                    cursor += 3.8;
                }
                slot_idx += 1;
            }
        }

        // Deep-block interior mews: on large blocks (`>= 4,600 m²`) split by a cobblestone alley,
        // line ONE side of the alley with an intimate 2-3F attached rowhouse terrace while keeping
        // the opposite interior side open as a lush tree-brushed courtyard park grove.
        if block.area_m2 >= 4_600.0
            && !matches!(
                default_district,
                BlockDistrict::CivicSquare | BlockDistrict::IndustrialWorks
            )
        {
            let block_obb = compute_obb(&ccw_poly);
            let min_he = block_obb.half_extents[0].min(block_obb.half_extents[1]);
            let max_he = block_obb.half_extents[0].max(block_obb.half_extents[1]);
            if min_he >= 30.0 && max_he >= 36.0 {
                let axis_angle = if block_obb.half_extents[0] >= block_obb.half_extents[1] {
                    block_obb.angle_rad
                } else {
                    block_obb.angle_rad + PI * 0.5
                };
                let t = [axis_angle.cos(), axis_angle.sin()];
                let side_sign = if bh.is_multiple_of(2) { 1.0_f64 } else { -1.0 };
                let n = [-t[1] * side_sign, t[0] * side_sign];
                let mews_angle = if side_sign > 0.0 {
                    axis_angle
                } else {
                    axis_angle + PI
                };
                let half_run = (max_he - 24.0).max(0.0);
                let mut mc = -half_run;
                let mut mi = 0usize;
                while mc + 6.6 <= half_run {
                    let sh = sample(seed, NON_GRID_SALT ^ 0x4d65, block_id as i32, mi as i32);
                    let w = (6.6 + (((sh & 0xff) as f64) / 255.0) * 1.9).min(half_run - mc);
                    let d = 9.0 + ((((sh >> 8) & 0xff) as f64) / 255.0) * 2.0;
                    let jog = ((((sh >> 16) & 0xff) as f64) / 255.0 - 0.5) * 0.55;
                    let off = f64::from(RoadTier::Alley.half_width_m()) + 1.15 + jog + d * 0.5;
                    let s_mid = mc + w * 0.5;
                    let center = [
                        block_obb.center[0] + t[0] * s_mid + n[0] * off,
                        block_obb.center[1] + t[1] * s_mid + n[1] * off,
                    ];
                    let cand = OrientedBox {
                        center,
                        half_extents: [w * 0.5, d * 0.5],
                        angle_rad: mews_angle,
                    };
                    if obb_perimeter_samples(cand)
                        .iter()
                        .all(|&pt| point_in_poly_2d(pt, &ccw_poly))
                        && obb_clears_town_edges_tight(cand, edges, edge_bins, 0.25)
                        && !reserved_obbs
                            .iter()
                            .any(|&res| obb_overlaps(cand, res, 4.0))
                        && !collides_existing(cand, 0.03, &out, &spatial)
                        && !collides_existing(
                            OrientedBox {
                                center: [center[0] + n[0] * 3.5, center[1] + n[1] * 3.5],
                                ..cand
                            },
                            0.2,
                            &out,
                            &spatial,
                        )
                    {
                        let storeys = 2 + (mi as u8 % 2);
                        let (door_world, approach_world) =
                            compute_cardinal_door_and_approach(cand, 3, &|pt| {
                                let pb = bin_point(pt.x, pt.y);
                                spatial.get(&pb).is_some_and(|list| {
                                    list.iter().any(|&oi| {
                                        out[oi].contains_padded(
                                            f64::from(pt.x),
                                            f64::from(pt.y),
                                            0.15,
                                        )
                                    })
                                })
                            });
                        let style_hash =
                            sample(seed, NON_GRID_SALT ^ 0x77b1, block_id as i32, mi as i32);
                        let identity = make_identity(
                            block_id,
                            block_center,
                            slot_counter,
                            center,
                            ParcelUse::Residential,
                            BlockDistrict::RowhouseTerrace,
                        );
                        let idx = out.len();
                        out.push(NonGridBuilding {
                            id: style_hash
                                ^ (slot_counter as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15),
                            settlement_id,
                            block_id,
                            parcel_id: nearest_parcel_id(block_id, center),
                            use_kind: ParcelUse::Residential,
                            obb: cand,
                            front_side: 3,
                            storeys,
                            typology: NonGridTypology::RowhouseBay,
                            party_sides: 0,
                            style_hash,
                            door_world,
                            approach_world,
                            identity,
                        });
                        insert_spatial(idx, cand, &mut spatial);
                        slot_counter += 1;
                        block_placed += 1;
                        mc += w + 0.08;
                    } else {
                        mc += 3.6;
                    }
                    mi += 1;
                }
            }
        }

        // Fallback single infill for compact irregular blocks where edge trimming rejected all slots.
        if block_placed == 0
            && default_district != BlockDistrict::CivicSquare
            && let Some(plist) = block_parcels.get(&block_id)
        {
            for &pi in plist {
                let parcel = &parcels[pi];
                if parcel.use_kind == ParcelUse::PocketPark {
                    continue;
                }
                let hw = (parcel.obb.half_extents[0] * 0.72).clamp(3.2, 7.6);
                let hd = (parcel.obb.half_extents[1] * 0.72).clamp(3.2, 6.2);
                let cand = OrientedBox {
                    center: parcel.obb.center,
                    half_extents: [hw, hd],
                    angle_rad: parcel.obb.angle_rad,
                };
                if obb_perimeter_samples(cand)
                    .iter()
                    .all(|&pt| point_in_poly_2d(pt, &ccw_poly))
                    && obb_clears_town_edges_tight(cand, edges, edge_bins, 0.25)
                    && !reserved_obbs
                        .iter()
                        .any(|&res| obb_overlaps(cand, res, 4.0))
                    && !collides_existing(cand, 0.35, &out, &spatial)
                {
                    let style_hash = hash_non_grid_parcel(seed, settlement_id, parcel);
                    let (front_side, door_world, approach_world) =
                        front_side_and_door(parcel, cand);
                    let typology = if parcel.use_kind == ParcelUse::Commercial {
                        NonGridTypology::StreetwallShop
                    } else {
                        NonGridTypology::DetachedLCottage
                    };
                    let storeys = if parcel.use_kind == ParcelUse::Commercial {
                        3
                    } else {
                        2
                    };
                    let identity = make_identity(
                        block_id,
                        block_center,
                        slot_counter,
                        cand.center,
                        parcel.use_kind,
                        default_district,
                    );
                    let idx = out.len();
                    out.push(NonGridBuilding {
                        id: style_hash,
                        settlement_id,
                        block_id,
                        parcel_id: parcel.id,
                        use_kind: parcel.use_kind,
                        obb: cand,
                        front_side,
                        storeys,
                        typology,
                        party_sides: 0,
                        style_hash,
                        door_world,
                        approach_world,
                        identity,
                    });
                    insert_spatial(idx, cand, &mut spatial);
                    slot_counter += 1;
                }
            }
        }
    }

    // `P1` Green-seam stitching & dedicated industrial parcel labeling.
    if !park_block_ids.is_empty() || !industrial_block_ids.is_empty() {
        for p in parcels.iter_mut() {
            if park_block_ids.contains(&p.block_id) {
                p.use_kind = ParcelUse::PocketPark;
            } else if industrial_block_ids.contains(&p.block_id) {
                p.use_kind = ParcelUse::Industrial;
            }
        }
    }

    // `P3` Iterative brownfield succession ("re-architecting"): convert a deterministic share of
    // inner-ring `IndustrialHeritage` buildings into eco-courtyard housing while preserving a
    // curated fraction as `adaptive_reuse = true` brick loft anchors.
    let mut reclaimed_blocks: BTreeSet<usize> = BTreeSet::new();
    let mut adaptive_reuse_buildings = 0usize;
    for b in &mut out {
        if b.use_kind == ParcelUse::Industrial
            || b.identity.genre != crate::design::ArchitecturalGenre::IndustrialHeritage
        {
            continue;
        }
        let d = hypot2(b.obb.center, tc_f) / core_scale;
        if d > 0.62 {
            continue;
        }
        let rh = sample(
            seed,
            NON_GRID_SALT ^ 0xb0f1,
            b.block_id as i32,
            (b.id & 0xffff) as i32,
        );
        let pct = (rh % 100) as f64 / 100.0;
        if pct < doctrine.brownfield_reclaim_share {
            reclaimed_blocks.insert(b.block_id);
            let keep = ((rh >> 8) % 100) as f64 / 100.0;
            if keep < doctrine.adaptive_reuse_keep_share {
                b.identity.adaptive_reuse = true;
                adaptive_reuse_buildings += 1;
            } else {
                b.identity.genre = if (rh >> 16).is_multiple_of(2) {
                    crate::design::ArchitecturalGenre::MassTimberContemporary
                } else {
                    crate::design::ArchitecturalGenre::NordicTimberBrick
                };
                if b.typology == NonGridTypology::StreetwallShop {
                    b.use_kind = ParcelUse::Residential;
                }
            }
        }
    }

    // `P5` Modal filtering & active-mobility spine flags on every `NonGridRoadEdge`.
    for e in edges.iter_mut() {
        let mid = e
            .points
            .get(e.points.len() / 2)
            .copied()
            .unwrap_or([0.0, 0.0]);
        let near_inner_calm = inner_filtered_centers
            .iter()
            .any(|&(c, rad)| hypot2(mid, c) <= rad + 8.0);
        match e.tier {
            RoadTier::Arterial => {
                e.allow_heavy_freight = true;
                e.has_bike_lane = true;
            }
            RoadTier::Collector => {
                e.allow_heavy_freight = !(doctrine.heavy_freight_inner_ban && near_inner_calm);
                e.has_bike_lane =
                    doctrine.bike_lane_collectors && hypot2(mid, tc_f) <= core_scale * 0.92;
            }
            RoadTier::Local | RoadTier::Alley => {
                e.allow_heavy_freight = false;
                e.has_bike_lane = false;
            }
        }
    }

    // Generation-time sealed OBB door-pocket prevention (`#597` + `#659`):
    // verify every building's `(door_world, approach_world)` clears neighbor OBBs AND reaches
    // an open `NonGridRoadEdge` sidewalk within a bounded 24-step cardinal BFS; relocate `front_side`
    // or prune genuinely trapped interior pocket buildings once at build time!
    let all_obbs: Vec<OrientedBox> = out.iter().map(|b| b.obb).collect();
    let mut keep_bldg = vec![true; out.len()];
    for (i, b) in out.iter_mut().enumerate() {
        let hits_other = |pt: Point| -> bool {
            let bp = bin_point(pt.x, pt.y);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if let Some(list) = spatial.get(&Point::new(bp.x + dx, bp.y + dy))
                        && list.iter().any(|&j| {
                            j != i
                                && contains_padded_obb(
                                    all_obbs[j],
                                    f64::from(pt.x),
                                    f64::from(pt.y),
                                    0.15,
                                )
                        })
                    {
                        return true;
                    }
                }
            }
            false
        };
        let reaches_street = |approach: Point| -> bool {
            if hits_other(approach)
                || contains_padded_obb(
                    all_obbs[i],
                    f64::from(approach.x),
                    f64::from(approach.y),
                    0.15,
                )
            {
                return false;
            }
            let mut visited: FxHashSet<Point> = FxHashSet::default();
            let mut q: VecDeque<Point> = VecDeque::new();
            visited.insert(approach);
            q.push_back(approach);
            let mut expanded = 0usize;
            while let Some(cur) = q.pop_front() {
                if point_near_non_grid_street(cur, edges, edge_bins) {
                    return true;
                }
                expanded += 1;
                if expanded >= 36 {
                    break;
                }
                for [dx, dy] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
                    let nxt = Point::new(cur.x + dx, cur.y + dy);
                    if (nxt.x - approach.x).abs() + (nxt.y - approach.y).abs() > 24
                        || !visited.insert(nxt)
                    {
                        continue;
                    }
                    if contains_padded_obb(all_obbs[i], f64::from(nxt.x), f64::from(nxt.y), 0.15)
                        || hits_other(nxt)
                    {
                        continue;
                    }
                    q.push_back(nxt);
                }
            }
            false
        };
        if hits_other(b.door_world)
            || hits_other(b.approach_world)
            || !reaches_street(b.approach_world)
        {
            let mut fixed = None;
            for rot_i in 0..4u8 {
                let side = (b.front_side + rot_i) % 4;
                if let Some((dw, aw)) =
                    find_street_connected_door(b.obb, side, &hits_other, &reaches_street)
                {
                    fixed = Some((side, dw, aw));
                    break;
                }
            }
            if let Some((side, dw, aw)) = fixed {
                b.front_side = side;
                b.door_world = dw;
                b.approach_world = aw;
            } else {
                keep_bldg[i] = false;
            }
        }
    }
    if keep_bldg.iter().any(|&k| !k) {
        let mut idx = 0usize;
        out.retain(|_| {
            let k = keep_bldg[idx];
            idx += 1;
            k
        });
        spatial.clear();
        for (i, b) in out.iter().enumerate() {
            insert_spatial(i, b.obb, &mut spatial);
        }
    }

    // O(1) hidden party-wall side culling bitmask (`bit 0 = +X`, `bit 1 = -X`) for abutting facades.
    let snap: Vec<(OrientedBox, u8)> = out.iter().map(|b| (b.obb, b.storeys)).collect();
    for (i, b) in out.iter_mut().enumerate() {
        if b.typology == NonGridTypology::DetachedLCottage {
            continue;
        }
        let hw = b.obb.half_extents[0];
        let mut mask = 0u8;
        let bp = bin_point(
            b.obb.center[0].round() as i32,
            b.obb.center[1].round() as i32,
        );
        for (bit, sign) in [(1u8, 1.0_f64), (2u8, -1.0_f64)] {
            let probe = obb_to_world(b.obb, sign * (hw + 0.36), 0.0);
            let probe_f = obb_to_world(b.obb, sign * (hw + 0.36), -b.obb.half_extents[1] * 0.52);
            let mut blocked_mid = false;
            let mut blocked_front = false;
            'nb: for dy in -1..=1 {
                for dx in -1..=1 {
                    let Some(list) = spatial.get(&Point::new(bp.x + dx, bp.y + dy)) else {
                        continue;
                    };
                    for &j in list {
                        if j == i {
                            continue;
                        }
                        let (nobb, nst) = snap[j];
                        if nst < b.storeys {
                            continue;
                        }
                        let contains = |pt: [f64; 2]| {
                            let ddx = pt[0] - nobb.center[0];
                            let ddz = pt[1] - nobb.center[1];
                            let c = nobb.angle_rad.cos();
                            let s = nobb.angle_rad.sin();
                            (ddx * c + ddz * s).abs() <= nobb.half_extents[0] + 0.28
                                && (-ddx * s + ddz * c).abs() <= nobb.half_extents[1] + 0.28
                        };
                        if contains(probe) {
                            blocked_mid = true;
                        }
                        if contains(probe_f) {
                            blocked_front = true;
                        }
                        if blocked_mid && blocked_front {
                            mask |= bit;
                            break 'nb;
                        }
                    }
                }
            }
        }
        b.party_sides = mask;
    }

    let _ = obb_clears_town_edges;
    FitBuildingsOutput {
        buildings: out,
        central_parks,
        civic_squares,
        reclaimed_brownfields: reclaimed_blocks.len(),
        adaptive_reuse_buildings,
        waterfront_capped_buildings,
        venue_slots,
    }
}

fn compute_actual_graph_radius_m(
    center: Point,
    nodes: &[NonGridNode],
    edges: &[NonGridRoadEdge],
) -> f64 {
    let c = [f64::from(center.x), f64::from(center.y)];
    let mut max_r = 0.0_f64;
    for n in nodes {
        max_r = max_r.max(hypot2(n.pos, c));
    }
    for e in edges {
        for &pt in &e.points {
            max_r = max_r.max(hypot2(pt, c));
        }
    }
    max_r.max(120.0)
}

fn point_near_non_grid_street(
    pt: Point,
    edges: &[NonGridRoadEdge],
    edge_bins: &BTreeMap<Point, Vec<usize>>,
) -> bool {
    let bp = bin_point(pt.x, pt.y);
    let px = f64::from(pt.x);
    let pz = f64::from(pt.y);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let Some(list) = edge_bins.get(&Point::new(bp.x + dx, bp.y + dy)) else {
                continue;
            };
            for &eid in list {
                let edge = &edges[eid];
                let reach =
                    f64::from(edge.tier.half_width_m()) + road_tier_walk_width_m(edge.tier) + 1.65;
                let reach2 = reach * reach;
                if edge.points.windows(2).any(|seg| {
                    pt_seg_dist_sq_2d(px, pz, seg[0][0], seg[0][1], seg[1][0], seg[1][1]) <= reach2
                }) {
                    return true;
                }
            }
        }
    }
    false
}

fn find_street_connected_door(
    obb: OrientedBox,
    front_side: u8,
    neighbor_blocks: &impl Fn(Point) -> bool,
    reaches_street: &impl Fn(Point) -> bool,
) -> Option<(Point, Point)> {
    let out = front_outward_normal(obb, front_side);
    let (dx, dy) = dominant_cardinal_step(out);
    let lat = [-out[1], out[0]];
    let lat_half = if front_side % 4 < 2 {
        obb.half_extents[1]
    } else {
        obb.half_extents[0]
    };
    let max_steps = (obb.half_extents[0].hypot(obb.half_extents[1]).ceil() as i32) + 4;
    for &off in &[0.0_f64, -1.0, 1.0, -2.0, 2.0, -3.0, 3.0] {
        if off.abs() > (lat_half - 0.9).max(0.0) && off != 0.0 {
            continue;
        }
        let sx = (obb.center[0] + lat[0] * off).round() as i32;
        let sy = (obb.center[1] + lat[1] * off).round() as i32;
        if !contains_padded_obb(obb, f64::from(sx), f64::from(sy), 0.15) {
            continue;
        }
        let mut last_k = 0_i32;
        for k in 1..=max_steps {
            let px = sx + dx * k;
            let py = sy + dy * k;
            if contains_padded_obb(obb, f64::from(px), f64::from(py), 0.15) {
                last_k = k;
            } else {
                break;
            }
        }
        let door = Point::new(sx + dx * last_k, sy + dy * last_k);
        let approach = Point::new(door.x + dx, door.y + dy);
        if !neighbor_blocks(door) && !neighbor_blocks(approach) && reaches_street(approach) {
            return Some((door, approach));
        }
    }
    None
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

fn build_street_graph_ext(
    seed: u64,
    atlas: &RegionAtlas,
    settlement: Settlement,
    archetype: TownArchetype,
    field: &TownTensorField<'_>,
    urban_planning: bool,
) -> (Vec<NonGridNode>, Vec<NonGridRoadEdge>, Vec<Point>) {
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

    // Tier 2b (`#597` Phase B): Outer suburban local-loop belt (`ring_r .. 1.45 * ring_r`)
    // creating organic `DetachedGarden` cottage & pocket-park blocks around the town perimeter
    // instead of terminating abruptly at the arterial ring.
    let sub_r = (ring_r * 1.38).min(radius * 0.94);
    if sub_r >= ring_r + 28.0 && !ring_nodes.is_empty() {
        let sub_count = (ring_count + 4).clamp(10, 18);
        let mut sub_nodes: Vec<Option<usize>> = Vec::with_capacity(sub_count);
        for i in 0..sub_count {
            let a = phase + 0.17 + (i as f64) * TAU / (sub_count as f64);
            let wobble =
                1.0 + 0.08 * (2.0 * a + phase * 1.3).sin() + 0.05 * (3.0 * a - phase).cos();
            let p = [cx + sub_r * wobble * a.cos(), cy + sub_r * wobble * a.sin()];
            if dry(p) {
                sub_nodes.push(Some(gb.add_or_snap_node(p, 8.0)));
            } else {
                sub_nodes.push(None);
            }
        }
        for i in 0..sub_count {
            if let (Some(u), Some(v)) = (sub_nodes[i], sub_nodes[(i + 1) % sub_count])
                && u != v
            {
                let pa = gb.nodes[u];
                let pb = gb.nodes[v];
                let mid = [
                    0.5 * (pa[0] + pb[0]) + (pa[1] - pb[1]) * 0.06,
                    0.5 * (pa[1] + pb[1]) + (pb[0] - pa[0]) * 0.06,
                ];
                if dry(mid) {
                    gb.add_edge(u, v, RoadTier::Local, vec![pa, mid, pb]);
                } else {
                    gb.add_edge(u, v, RoadTier::Local, vec![pa, pb]);
                }
            }
        }
        for (i, slot) in sub_nodes.iter().enumerate() {
            if let Some(u) = *slot
                && i.is_multiple_of(2)
                && let Some(&rn) = ring_nodes.iter().min_by(|&&a, &&b| {
                    hypot2(gb.nodes[a], gb.nodes[u]).total_cmp(&hypot2(gb.nodes[b], gb.nodes[u]))
                })
                && rn != u
            {
                let pa = gb.nodes[rn];
                let pb = gb.nodes[u];
                let mid = [0.5 * (pa[0] + pb[0]), 0.5 * (pa[1] + pb[1])];
                if dry(mid) {
                    gb.add_edge(rn, u, RoadTier::Local, vec![pa, mid, pb]);
                }
            }
        }
    }

    // Report 16 `v8b`: polycentric secondary neighborhood hearts (`400–650 m` walkable cells)
    // expanding `Metro` and `Regional` organic street grids beyond the legacy `ring_r <= 320 m` cap.
    let mut polycentric_centers = Vec::new();
    let mut sat_outer_rings: Vec<Vec<usize>> = Vec::new();
    if urban_planning && settlement.radius > 750 {
        let sat_count = match settlement.kind {
            SettlementKind::Metro => 6usize,
            SettlementKind::Regional => 3usize,
            _ => 0usize,
        };
        let sat_dist = (radius * 0.34).clamp(520.0, 820.0);
        for si in 0..sat_count {
            let ang = phase + (si as f64) * TAU / (sat_count as f64) + 0.41;
            let scx = cx + sat_dist * ang.cos();
            let scy = cy + sat_dist * ang.sin();
            if !dry([scx, scy]) {
                continue;
            }
            polycentric_centers.push(Point::new(scx.round() as i32, scy.round() as i32));
            let s_core_r = 46.0_f64;
            let s_ring_r = 148.0_f64;
            let mut sc_nodes = Vec::with_capacity(5);
            let mut sr_nodes = Vec::with_capacity(8);
            for i in 0..5 {
                let a = ang + (i as f64) * TAU / 5.0;
                sc_nodes.push(
                    gb.add_or_snap_node([scx + s_core_r * a.cos(), scy + s_core_r * a.sin()], 4.0),
                );
            }
            for i in 0..5 {
                let a = sc_nodes[i];
                let b = sc_nodes[(i + 1) % 5];
                gb.add_edge(a, b, RoadTier::Collector, vec![gb.nodes[a], gb.nodes[b]]);
            }
            for i in 0..8 {
                let a = ang + (i as f64) * TAU / 8.0 + 0.2;
                sr_nodes.push(
                    gb.add_or_snap_node([scx + s_ring_r * a.cos(), scy + s_ring_r * a.sin()], 5.0),
                );
            }
            for i in 0..8 {
                let a = sr_nodes[i];
                let b = sr_nodes[(i + 1) % 8];
                gb.add_edge(a, b, RoadTier::Local, vec![gb.nodes[a], gb.nodes[b]]);
            }
            for i in 0..4 {
                let a = sc_nodes[(i * 5) / 4];
                let b = sr_nodes[i * 2];
                gb.add_edge(a, b, RoadTier::Collector, vec![gb.nodes[a], gb.nodes[b]]);
            }
            // Stitch satellite orbital heart straight into the nearest primary arterial ring node.
            if let Some(&nearest_main) = ring_nodes.iter().min_by(|&&u, &&v| {
                hypot2(gb.nodes[u], [scx, scy]).total_cmp(&hypot2(gb.nodes[v], [scx, scy]))
            }) && let Some(&nearest_sat) = sr_nodes.iter().min_by(|&&u, &&v| {
                hypot2(gb.nodes[u], gb.nodes[nearest_main])
                    .total_cmp(&hypot2(gb.nodes[v], gb.nodes[nearest_main]))
            }) {
                let pa = gb.nodes[nearest_main];
                let pb = gb.nodes[nearest_sat];
                let mid = [0.5 * (pa[0] + pb[0]), 0.5 * (pa[1] + pb[1])];
                gb.add_edge(
                    nearest_main,
                    nearest_sat,
                    RoadTier::Arterial,
                    vec![pa, mid, pb],
                );
            }
            sat_outer_rings.push(sr_nodes);
        }

        // Report 18 `v8e`: continuous multi-neighborhood annulus fabric linking the primary core
        // to the polycentric satellite beltway across the 300–820 m band (eliminating isolated pods).
        if polycentric_centers.len() >= 3 && !ring_nodes.is_empty() {
            let segs = if settlement.kind == SettlementKind::Metro {
                24usize
            } else {
                12usize
            };
            let bands: &[(f64, RoadTier)] = if settlement.kind == SettlementKind::Metro {
                &[
                    (0.41, RoadTier::Local),
                    (0.58, RoadTier::Collector),
                    (0.76, RoadTier::Local),
                    (0.96, RoadTier::Arterial),
                ]
            } else {
                &[(0.56, RoadTier::Collector), (0.94, RoadTier::Arterial)]
            };
            let mut band_nodes: Vec<Vec<Option<usize>>> = Vec::with_capacity(bands.len());
            for (bi, &(frac, tier)) in bands.iter().enumerate() {
                let base_r = sat_dist * frac;
                let twist = (bi as f64) * 0.13;
                let mut ring = Vec::with_capacity(segs);
                for k in 0..segs {
                    let a = phase + twist + (k as f64) * TAU / (segs as f64);
                    let wobble = 1.0
                        + 0.055 * (a * 3.0 + phase + bi as f64).sin()
                        + 0.032 * (a * 5.0 - phase * 1.4).cos();
                    let pt = [
                        cx + base_r * wobble * a.cos(),
                        cy + base_r * wobble * a.sin(),
                    ];
                    if dry(pt) {
                        ring.push(Some(gb.add_or_snap_node(pt, 18.0)));
                    } else {
                        ring.push(None);
                    }
                }
                for k in 0..segs {
                    if let (Some(u), Some(v)) = (ring[k], ring[(k + 1) % segs])
                        && u != v
                    {
                        let pa = gb.nodes[u];
                        let pb = gb.nodes[v];
                        gb.add_edge(u, v, tier, vec![pa, pb]);
                    }
                }
                band_nodes.push(ring);
            }
            // Radial & neighborhood collector/local connectors knitting inner core across every band.
            if let Some(inner) = band_nodes.first() {
                for (k, slot) in inner.iter().enumerate() {
                    if let Some(u) = *slot
                        && let Some(&main_u) = ring_nodes.iter().min_by(|&&a, &&b| {
                            hypot2(gb.nodes[a], gb.nodes[u])
                                .total_cmp(&hypot2(gb.nodes[b], gb.nodes[u]))
                        })
                        && main_u != u
                    {
                        let tier = if k.is_multiple_of(4) {
                            RoadTier::Collector
                        } else {
                            RoadTier::Local
                        };
                        gb.add_edge(main_u, u, tier, vec![gb.nodes[main_u], gb.nodes[u]]);
                    }
                }
            }
            for bi in 0..band_nodes.len().saturating_sub(1) {
                for k in 0..segs {
                    if let (Some(u), Some(v)) = (band_nodes[bi][k], band_nodes[bi + 1][k])
                        && u != v
                    {
                        let tier = if k.is_multiple_of(4) {
                            RoadTier::Collector
                        } else {
                            RoadTier::Local
                        };
                        gb.add_edge(u, v, tier, vec![gb.nodes[u], gb.nodes[v]]);
                    }
                    // Mid-block oblique cross-street every other sector for natural block sizes.
                    if (k + bi).is_multiple_of(2)
                        && let (Some(u0), Some(u1), Some(v0), Some(v1)) = (
                            band_nodes[bi][k],
                            band_nodes[bi][(k + 1) % segs],
                            band_nodes[bi + 1][k],
                            band_nodes[bi + 1][(k + 1) % segs],
                        )
                    {
                        let m0 = [
                            0.5 * (gb.nodes[u0][0] + gb.nodes[v0][0]),
                            0.5 * (gb.nodes[u0][1] + gb.nodes[v0][1]),
                        ];
                        let m1 = [
                            0.5 * (gb.nodes[u1][0] + gb.nodes[v1][0]),
                            0.5 * (gb.nodes[u1][1] + gb.nodes[v1][1]),
                        ];
                        if dry(m0) && dry(m1) {
                            let nu = gb.add_or_snap_node(m0, 10.0);
                            let nv = gb.add_or_snap_node(m1, 10.0);
                            if nu != nv {
                                gb.add_edge(
                                    nu,
                                    nv,
                                    RoadTier::Local,
                                    vec![gb.nodes[nu], gb.nodes[nv]],
                                );
                            }
                        }
                    }
                }
            }
            // Lateral orbital tie-ins linking consecutive satellite outer rings to the arterial beltway.
            if let Some(outer) = band_nodes.last() {
                let outer_ids: Vec<usize> = outer.iter().flatten().copied().collect();
                for sr in &sat_outer_rings {
                    for &s_node in sr.iter().step_by(2) {
                        if let Some(&b_node) = outer_ids.iter().min_by(|&&a, &&b| {
                            hypot2(gb.nodes[a], gb.nodes[s_node])
                                .total_cmp(&hypot2(gb.nodes[b], gb.nodes[s_node]))
                        }) && b_node != s_node
                            && hypot2(gb.nodes[b_node], gb.nodes[s_node]) <= 210.0
                        {
                            gb.add_edge(
                                s_node,
                                b_node,
                                RoadTier::Collector,
                                vec![gb.nodes[s_node], gb.nodes[b_node]],
                            );
                        }
                    }
                }
            }
        }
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
            allow_heavy_freight: matches!(tier, RoadTier::Arterial | RoadTier::Collector),
            has_bike_lane: tier == RoadTier::Arterial,
        })
        .collect();
    (nodes, edges, polycentric_centers)
}

struct SpaceSyntax {
    edge_choice: Vec<f64>,
    edge_integration: Vec<f64>,
}

fn has_long_edge(poly: &[[f64; 2]], limit_m: f64) -> bool {
    let n = poly.len();
    (0..n).any(|i| hypot2(poly[i], poly[(i + 1) % n]) > limit_m)
}

fn ray_hit_polygon(origin: [f64; 2], dir: [f64; 2], poly: &[[f64; 2]]) -> Option<[f64; 2]> {
    let n = poly.len();
    let mut best_t = f64::INFINITY;
    for i in 0..n {
        let p = poly[i];
        let q = poly[(i + 1) % n];
        let e = [q[0] - p[0], q[1] - p[1]];
        let denom = dir[0] * e[1] - dir[1] * e[0];
        if denom.abs() < 1e-9 {
            continue;
        }
        let po = [p[0] - origin[0], p[1] - origin[1]];
        let t = (po[0] * e[1] - po[1] * e[0]) / denom;
        let u = (po[0] * dir[1] - po[1] * dir[0]) / denom;
        if t > 1.0 && (-1e-4..=1.0 + 1e-4).contains(&u) && t < best_t {
            best_t = t;
        }
    }
    best_t
        .is_finite()
        .then_some([origin[0] + best_t * dir[0], origin[1] + best_t * dir[1]])
}

fn connect_alley_endpoint(
    pt: [f64; 2],
    nodes: &mut Vec<NonGridNode>,
    edges: &mut Vec<NonGridRoadEdge>,
) -> Option<usize> {
    if let Some((nid, _)) = nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.degree >= 2)
        .map(|(i, n)| (i, hypot2(n.pos, pt)))
        .filter(|&(_, d)| d <= 5.5)
        .min_by(|a, b| a.1.total_cmp(&b.1))
    {
        return Some(nid);
    }
    let mut best_seg: Option<(usize, usize, [f64; 2], f64)> = None;
    for (ei, edge) in edges.iter().enumerate() {
        if edge.tier == RoadTier::Alley || edge.points.len() < 2 {
            continue;
        }
        for (si, w) in edge.points.windows(2).enumerate() {
            let (_, proj, dist) = project_onto_segment(pt, w[0], w[1]);
            if dist <= 5.0 && best_seg.is_none_or(|(_, _, _, bd)| dist < bd) {
                best_seg = Some((ei, si, proj, dist));
            }
        }
    }
    let (ei, si, proj, _) = best_seg?;
    let u = edges[ei].from;
    let v = edges[ei].to;
    if hypot2(proj, nodes[u].pos) <= 4.0 {
        return Some(u);
    }
    if hypot2(proj, nodes[v].pos) <= 4.0 {
        return Some(v);
    }
    let new_id = nodes.len();
    nodes.push(NonGridNode {
        id: new_id,
        pos: proj,
        degree: 2,
    });
    let orig_pts = edges[ei].points.clone();
    let tier = edges[ei].tier;
    let allow_heavy_freight = edges[ei].allow_heavy_freight;
    let has_bike_lane = edges[ei].has_bike_lane;
    let mut left_pts = Vec::with_capacity(si + 2);
    for &p in &orig_pts[..=si] {
        push_distinct_pt(&mut left_pts, p);
    }
    push_distinct_pt(&mut left_pts, proj);
    let mut right_pts = vec![proj];
    for &p in &orig_pts[si + 1..] {
        push_distinct_pt(&mut right_pts, p);
    }
    if left_pts.len() < 2 || right_pts.len() < 2 {
        nodes.pop();
        return Some(
            if hypot2(proj, nodes[u].pos) <= hypot2(proj, nodes[v].pos) {
                u
            } else {
                v
            },
        );
    }
    edges[ei].to = new_id;
    edges[ei].points = left_pts;
    let new_eid = edges.len();
    edges.push(NonGridRoadEdge {
        id: new_eid,
        from: new_id,
        to: v,
        tier,
        points: right_pts,
        allow_heavy_freight,
        has_bike_lane,
    });
    Some(new_id)
}

/// Carve a true connected through-block pedestrian alley extending all the way to opposite
/// perimeter street edges and splitting/snapping onto the planar street graph (`#597` Phase B).
fn emit_midblock_alley(
    outer: &[[f64; 2]],
    nodes: &mut Vec<NonGridNode>,
    edges: &mut Vec<NonGridRoadEdge>,
) {
    if outer.len() < 3 {
        return;
    }
    let obb = compute_obb(outer);
    let min_he = obb.half_extents[0].min(obb.half_extents[1]);
    let max_he = obb.half_extents[0].max(obb.half_extents[1]);
    if max_he < 16.0 || min_he < 10.0 {
        return;
    }
    // Cut across the shorter block span when deep enough so long blocks gain short direct
    // street-to-street through-passages.
    let cut_angle = if obb.half_extents[0] >= obb.half_extents[1] {
        obb.angle_rad + PI * 0.5
    } else {
        obb.angle_rad
    };
    let dir = [cut_angle.cos(), cut_angle.sin()];
    let Some(hit_a) = ray_hit_polygon(obb.center, dir, outer) else {
        return;
    };
    let Some(hit_b) = ray_hit_polygon(obb.center, [-dir[0], -dir[1]], outer) else {
        return;
    };
    if hypot2(hit_a, hit_b) < 14.0 {
        return;
    }
    let Some(u) = connect_alley_endpoint(hit_a, nodes, edges) else {
        return;
    };
    let Some(v) = connect_alley_endpoint(hit_b, nodes, edges) else {
        return;
    };
    if u == v
        || edges
            .iter()
            .any(|e| (e.from == u && e.to == v) || (e.from == v && e.to == u))
    {
        return;
    }
    let pa = nodes[u].pos;
    let pb = nodes[v].pos;
    if hypot2(pa, pb) < 12.0 {
        return;
    }
    nodes[u].degree += 1;
    nodes[v].degree += 1;
    let eid = edges.len();
    edges.push(NonGridRoadEdge {
        id: eid,
        from: u,
        to: v,
        tier: RoadTier::Alley,
        points: vec![pa, pb],
        allow_heavy_freight: false,
        has_bike_lane: false,
    });
}

/// Brandes unweighted shortest-path edge betweenness (`Choice`) & closeness (`Integration`).
fn compute_space_syntax(nodes: &[NonGridNode], edges: &[NonGridRoadEdge]) -> SpaceSyntax {
    let n = nodes.len();
    let m = edges.len();
    let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for (ei, e) in edges.iter().enumerate() {
        if e.tier == RoadTier::Alley || e.from >= n || e.to >= n || e.from == e.to {
            continue;
        }
        adj[e.from].push((e.to, ei));
        adj[e.to].push((e.from, ei));
    }
    let mut choice = vec![0.0_f64; m];
    let mut node_int = vec![0.0_f64; n];
    let step = (n / 140).max(1);
    let mut stack = Vec::with_capacity(n);
    let mut queue = std::collections::VecDeque::with_capacity(n);
    let mut preds: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    let mut sigma = vec![0.0_f64; n];
    let mut dist = vec![-1i32; n];
    let mut delta = vec![0.0_f64; n];

    for s in (0..n).step_by(step) {
        if adj[s].is_empty() {
            continue;
        }
        stack.clear();
        queue.clear();
        for p in &mut preds {
            p.clear();
        }
        sigma.fill(0.0);
        dist.fill(-1);
        delta.fill(0.0);
        sigma[s] = 1.0;
        dist[s] = 0;
        queue.push_back(s);
        let mut total_d = 0.0_f64;
        let mut reached = 0usize;
        while let Some(v) = queue.pop_front() {
            stack.push(v);
            reached += 1;
            total_d += f64::from(dist[v]);
            for &(w, ei) in &adj[v] {
                if dist[w] < 0 {
                    queue.push_back(w);
                    dist[w] = dist[v] + 1;
                }
                if dist[w] == dist[v] + 1 {
                    sigma[w] += sigma[v];
                    preds[w].push((v, ei));
                }
            }
        }
        if reached > 1 && total_d > 0.0 {
            node_int[s] = (reached - 1) as f64 / total_d;
        }
        while let Some(w) = stack.pop() {
            let sw = sigma[w].max(1.0);
            for &(v, ei) in &preds[w] {
                let c = (sigma[v] / sw) * (1.0 + delta[w]);
                choice[ei] += c;
                delta[v] += c;
            }
        }
    }
    let max_c = choice.iter().copied().fold(0.0_f64, f64::max).max(1e-9);
    for c in &mut choice {
        *c /= max_c;
    }
    let mut edge_int = vec![0.0_f64; m];
    for (ei, e) in edges.iter().enumerate() {
        if e.from < n && e.to < n {
            edge_int[ei] = 0.5 * (node_int[e.from] + node_int[e.to]);
        }
    }
    let max_i = edge_int.iter().copied().fold(0.0_f64, f64::max).max(1e-9);
    for v in &mut edge_int {
        *v /= max_i;
    }
    SpaceSyntax {
        edge_choice: choice,
        edge_integration: edge_int,
    }
}

fn nearest_hub_dist_m(pt: [f64; 2], primary: Point, satellites: &[Point]) -> f64 {
    let mut best = hypot2(pt, [f64::from(primary.x), f64::from(primary.y)]);
    for s in satellites {
        best = best.min(hypot2(pt, [f64::from(s.x), f64::from(s.y)]));
    }
    best
}

fn edge_midpoint(edge: &NonGridRoadEdge) -> [f64; 2] {
    if edge.points.is_empty() {
        return [0.0, 0.0];
    }
    edge.points[edge.points.len() / 2]
}

fn nearest_edge_idx(pt: [f64; 2], edges: &[NonGridRoadEdge]) -> Option<usize> {
    let mut best = None;
    let mut best_d2 = f64::INFINITY;
    for (i, e) in edges.iter().enumerate() {
        if e.tier == RoadTier::Alley {
            continue;
        }
        let m = edge_midpoint(e);
        let d2 = (pt[0] - m[0]) * (pt[0] - m[0]) + (pt[1] - m[1]) * (pt[1] - m[1]);
        if d2 < best_d2 {
            best_d2 = d2;
            best = Some(i);
        }
    }
    best
}

fn apply_space_syntax_zoning(
    settlement: Settlement,
    satellites: &[Point],
    edges: &[NonGridRoadEdge],
    syntax: &SpaceSyntax,
    parcels: &mut [NonGridParcel],
) {
    let mut scored: Vec<(usize, f64, f64, f64)> = Vec::with_capacity(parcels.len());
    for (idx, p) in parcels.iter().enumerate() {
        if p.area_m2 < 200.0 || p.frontage_m < 6.0 || p.use_kind == ParcelUse::PocketPark {
            continue;
        }
        let ei = nearest_edge_idx(p.obb.center, edges);
        let ch = ei.map_or(0.0, |i| syntax.edge_choice[i]);
        let integ = ei.map_or(0.0, |i| syntax.edge_integration[i]);
        let hub_d = nearest_hub_dist_m(p.obb.center, settlement.center, satellites);
        scored.push((idx, ch, integ, hub_d));
    }
    if scored.is_empty() {
        return;
    }
    scored.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let commercial_quota = ((scored.len() as f64) * 0.30).ceil() as usize;
    let civic_quota = ((scored.len() as f64) * 0.08).max(1.0).ceil() as usize;
    for (rank, &(idx, ch, _, _)) in scored.iter().enumerate() {
        parcels[idx].use_kind = if rank < commercial_quota && ch > 0.12 {
            ParcelUse::Commercial
        } else {
            ParcelUse::Residential
        };
    }
    // Promote highest local integration parcels closest to primary/satellite hearts to Civic.
    scored.sort_by(|a, b| {
        (b.2 - b.3 / 1_200.0)
            .total_cmp(&(a.2 - a.3 / 1_200.0))
            .then_with(|| a.0.cmp(&b.0))
    });
    for &(idx, _, _, _) in scored.iter().take(civic_quota) {
        if parcels[idx].use_kind == ParcelUse::Residential {
            parcels[idx].use_kind = ParcelUse::Civic;
        }
    }
    // Guarantee a PocketPark within 400 m of every residential parcel.
    let mut parks: Vec<[f64; 2]> = parcels
        .iter()
        .filter(|p| p.use_kind == ParcelUse::PocketPark)
        .map(|p| p.obb.center)
        .collect();
    for p in parcels.iter_mut() {
        if p.use_kind != ParcelUse::Residential {
            continue;
        }
        let covered = parks.iter().any(|&pk| hypot2(p.obb.center, pk) <= 360.0);
        if !covered {
            p.use_kind = ParcelUse::PocketPark;
            parks.push(p.obb.center);
        }
    }
}

fn compute_urban_planning_metrics(
    settlement: Settlement,
    satellites: &[Point],
    edges: &[NonGridRoadEdge],
    block_perims: &[f64],
    parcels: &[NonGridParcel],
    buildings: &[NonGridBuilding],
    syntax: &SpaceSyntax,
) -> UrbanPlanningMetrics {
    // 1. Jacobs BuiltEpoch Shannon entropy (bits).
    let mut epoch_counts = [0usize; 5];
    for b in buildings {
        let slot = match b.identity.epoch {
            crate::design::BuiltEpoch::Pre1900 => 0,
            crate::design::BuiltEpoch::Interwar1920 => 1,
            crate::design::BuiltEpoch::MidCentury1960 => 2,
            crate::design::BuiltEpoch::LateModern1995 => 3,
            crate::design::BuiltEpoch::Contemporary2020 => 4,
        };
        epoch_counts[slot] += 1;
    }
    let total_b = buildings.len().max(1) as f64;
    let epoch_entropy_bits: f64 = epoch_counts
        .iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = c as f64 / total_b;
            -p * p.log2()
        })
        .sum();
    // 2. Median block perimeter.
    let mut perims = block_perims.to_vec();
    perims.sort_by(f64::total_cmp);
    let median_core_block_perimeter_m = if perims.is_empty() {
        0.0
    } else {
        perims[perims.len() / 2]
    };
    // 3. Alley length share of total non-arterial edges.
    let mut alley_len = 0.0_f64;
    let mut local_len = 0.0_f64;
    for e in edges {
        let l = e.length_m();
        if e.tier == RoadTier::Alley {
            alley_len += l;
            local_len += l;
        } else if matches!(e.tier, RoadTier::Local | RoadTier::Collector) {
            local_len += l;
        }
    }
    let alley_length_share = if local_len > 1e-6 {
        alley_len / local_len
    } else {
        0.0
    };
    // 4. Core residential ground-floor share & 400 m park access walkshed.
    let parks: Vec<[f64; 2]> = parcels
        .iter()
        .filter(|p| p.use_kind == ParcelUse::PocketPark)
        .map(|p| p.obb.center)
        .collect();
    let mut res_count = 0usize;
    let mut core_total = 0usize;
    let mut res_total = 0usize;
    let mut res_near_park = 0usize;
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for p in parcels {
        if p.use_kind == ParcelUse::PocketPark {
            continue;
        }
        let d = nearest_hub_dist_m(p.obb.center, settlement.center, satellites);
        if d <= 420.0 {
            core_total += 1;
            if p.use_kind == ParcelUse::Residential {
                res_count += 1;
            }
        }
        if p.use_kind == ParcelUse::Residential {
            res_total += 1;
            if parks.iter().any(|&pk| hypot2(p.obb.center, pk) <= 400.0) {
                res_near_park += 1;
            }
        }
        if let Some(ei) = nearest_edge_idx(p.obb.center, edges) {
            xs.push(syntax.edge_choice[ei]);
            ys.push(if p.use_kind == ParcelUse::Commercial {
                1.0
            } else {
                0.0
            });
        }
    }
    let residential_core_share = if core_total > 0 {
        res_count as f64 / core_total as f64
    } else {
        0.0
    };
    let park_access_400m_ratio = if res_total > 0 {
        res_near_park as f64 / res_total as f64
    } else {
        1.0
    };
    let choice_retail_corr = pearson_r(&xs, &ys);
    UrbanPlanningMetrics {
        epoch_entropy_bits,
        median_core_block_perimeter_m,
        alley_length_share,
        residential_core_share,
        park_access_400m_ratio,
        choice_retail_corr,
        polycentric_nodes: satellites.len(),
    }
}

fn pearson_r(xs: &[f64], ys: &[f64]) -> f64 {
    let n = xs.len().min(ys.len());
    if n < 3 {
        return 0.0;
    }
    let nf = n as f64;
    let mx = xs[..n].iter().sum::<f64>() / nf;
    let my = ys[..n].iter().sum::<f64>() / nf;
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for i in 0..n {
        let dx = xs[i] - mx;
        let dy = ys[i] - my;
        sxx += dx * dx;
        syy += dy * dy;
        sxy += dx * dy;
    }
    if sxx <= 1e-12 || syy <= 1e-12 {
        0.0
    } else {
        sxy / (sxx * syy).sqrt()
    }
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
                allow_heavy_freight: false,
                has_bike_lane: false,
            },
            NonGridRoadEdge {
                id: 1,
                from: 1,
                to: 2,
                tier: RoadTier::Local,
                points: vec![[100.0, 0.0], [100.0, 100.0]],
                allow_heavy_freight: false,
                has_bike_lane: false,
            },
            NonGridRoadEdge {
                id: 2,
                from: 2,
                to: 3,
                tier: RoadTier::Local,
                points: vec![[100.0, 100.0], [0.0, 100.0]],
                allow_heavy_freight: false,
                has_bike_lane: false,
            },
            NonGridRoadEdge {
                id: 3,
                from: 3,
                to: 0,
                tier: RoadTier::Local,
                points: vec![[0.0, 100.0], [0.0, 0.0]],
                allow_heavy_freight: false,
                has_bike_lane: false,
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

    #[test]
    fn velora_doctrine_p7_city_checkup() {
        let cfg = crate::config::DistrictDoctrineConfig::embedded();
        assert_eq!(cfg.archetypes.len(), 6);
        for seed in [42_u64, 731, 573_114] {
            let atlas = RegionAtlas::new(seed);
            let metro = *atlas
                .settlements()
                .iter()
                .find(|s| s.kind == SettlementKind::Metro)
                .expect("metro");
            let plan = NonGridTownPlan::build_planned(seed, &atlas, metro, &[], true);
            let rep = plan.city_checkup();
            println!(
                "P7_CHECKUP seed={seed} bldg={} gsi={:.3} st={}..{} std={:.2} det={} parks={} civic={} brown={} reuse={} wf={} culled={} bike={:.2} filt={:.2} slots={} pass={}",
                rep.buildings,
                rep.gsi_gross,
                rep.storey_min,
                rep.storey_max,
                rep.storey_std,
                rep.detached_count,
                rep.central_parks,
                rep.civic_squares,
                rep.reclaimed_brownfields,
                rep.adaptive_reuse_buildings,
                rep.waterfront_capped_buildings,
                rep.party_faces_culled,
                rep.bike_lane_share,
                rep.freight_filtered_share,
                rep.venue_slots,
                rep.passed,
            );
            assert!(rep.passed, "seed {seed} failed P7 city checkup: {rep:?}");
        }
    }

    #[test]
    fn point_blocked_short_circuits_exclude_and_chunk_edge_index_matches_exact() {
        let atlas = RegionAtlas::new(42);
        let metro = *atlas
            .settlements()
            .iter()
            .find(|s| s.kind == SettlementKind::Metro)
            .expect("metro");
        let plan = NonGridTownPlan::build_planned(42, &atlas, metro, &[], false);
        assert!(
            plan.buildings.len() >= 20,
            "expected populated metro non-grid town"
        );

        // Pick a dense building inside the metro core:
        let sample_b = plan.buildings[0];
        let sample_fix = build_non_grid_interior_fixtures(sample_b);
        // Find a solid perimeter wall tile of `sample_b` (inside OBB padding, not door/approach/interior).
        let r = sample_b.obb.half_extents[0]
            .hypot(sample_b.obb.half_extents[1])
            .ceil() as i32
            + 1;
        let cx = sample_b.obb.center[0].round() as i32;
        let cz = sample_b.obb.center[1].round() as i32;
        let mut wall_pt = None;
        'find_wall: for z in (cz - r)..=(cz + r) {
            for x in (cx - r)..=(cx + r) {
                let pt = Point::new(x, z);
                if sample_b.contains_padded(f64::from(x), f64::from(z), 0.15)
                    && !plan.walkable_door_and_approach.contains(&pt)
                    && !plan.door_or_interior_owner.contains_key(&pt)
                {
                    wall_pt = Some(pt);
                    break 'find_wall;
                }
            }
        }
        let wall_pt = wall_pt.expect("non-grid building must have a solid perimeter wall tile");
        // 1. On a perimeter wall: `exclude` must be called at most once (only on the hit OBB!),
        // NOT on all 40-80 buildings in the 128m spatial bin!
        let mut inside_calls = 0usize;
        let blocked = plan.point_blocked_by_building(wall_pt, &mut |_| {
            inside_calls += 1;
            false
        });
        assert!(blocked, "perimeter wall of building must be blocked");
        assert!(
            inside_calls <= 2,
            "expected O(1) short-circuit on exclude (<= 2 calls), got {inside_calls}"
        );
        // Walkable door, approach, and interior entry tiles must NEVER be blocked!
        assert!(!plan.point_blocked_by_building(sample_b.approach_world, &mut |_| false));
        assert!(!plan.point_blocked_by_building(sample_b.door_world, &mut |_| false));
        assert!(!plan.point_blocked_by_building(sample_fix.entry, &mut |_| false));

        // 2. Outside all buildings on `approach_world`: `exclude` must be called 0 times!
        let outside_pt = sample_b.approach_world;
        let mut outside_calls = 0usize;
        let _ = plan.point_blocked_by_building(outside_pt, &mut |_| {
            outside_calls += 1;
            false
        });
        assert!(
            outside_calls <= 1,
            "expected <= 1 exclude call on approach tile, got {outside_calls}"
        );

        // 3. Pre-indexed `edges_iter_in_chunk` & `edges_in_chunk` match exact segment-filter set.
        let cc = sample_b.owner_chunk();
        let o = cc.origin();
        let b0 = bin_point(o.x - 8, o.y - 8);
        let b1 = bin_point(o.x + CHUNK_SIZE + 8, o.y + CHUNK_SIZE + 8);
        let mut brute_ids = BTreeSet::new();
        for by in b0.y..=b1.y {
            for bx in b0.x..=b1.x {
                if let Some(list) = plan.edge_bins.get(&Point::new(bx, by)) {
                    brute_ids.extend(list.iter().copied());
                }
            }
        }
        let pad_min_x = f64::from(o.x) - 20.0;
        let pad_min_y = f64::from(o.y) - 20.0;
        let pad_max_x = f64::from(o.x + CHUNK_SIZE) + 20.0;
        let pad_max_y = f64::from(o.y + CHUNK_SIZE) + 20.0;
        let expected: Vec<NonGridRoadEdge> = brute_ids
            .into_iter()
            .map(|id| &plan.edges[id])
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
            .collect();
        let indexed: Vec<NonGridRoadEdge> = plan.edges_iter_in_chunk(cc).cloned().collect();
        assert_eq!(indexed, expected);
        assert_eq!(plan.edges_in_chunk(cc), expected);

        // 4. Binary encode/decode roundtrip preserves town plan bit-for-bit.
        let ng_atlas = NonGridTownAtlas::from_towns(vec![plan.clone()]);
        let mut buf = Vec::new();
        ng_atlas.encode_binary(&mut buf);
        let mut slice = buf.as_slice();
        let decoded = NonGridTownAtlas::decode_binary(&mut slice).expect("decode NonGridTownAtlas");
        assert!(slice.is_empty());
        assert_eq!(decoded.towns().len(), 1);
        assert_eq!(decoded.towns()[0].buildings, plan.buildings);
        assert_eq!(decoded.towns()[0].edges, plan.edges);
        assert_eq!(
            decoded.road_edges_arc_in_chunk(cc).as_ref(),
            expected.as_slice()
        );
    }

    #[test]
    fn non_grid_doors_walkable_interiors_and_role_fixtures_across_all_roles() {
        let atlas = RegionAtlas::new(42);
        let metro = *atlas
            .settlements()
            .iter()
            .find(|s| s.kind == SettlementKind::Metro)
            .expect("metro");
        let plan = NonGridTownPlan::build_planned(42, &atlas, metro, &[], true);
        let ng_atlas = NonGridTownAtlas::from_towns(vec![plan.clone()]);
        assert!(plan.buildings.len() >= 40);

        let mut roles_seen = BTreeSet::new();
        for b in &plan.buildings {
            roles_seen.insert(b.role());
            let fx = ng_atlas
                .interior_fixtures(b.id)
                .expect("interior fixtures by id");
            assert_eq!(fx.building_id, b.id);
            assert_eq!(fx.door, b.door_world);
            assert_eq!(fx.approach, b.approach_world);
            assert_eq!(fx.storey_count, b.storeys.max(1));
            // Cardinal chain: approach -> door -> entry.
            let ad = b.approach_world.x.abs_diff(b.door_world.x)
                + b.approach_world.y.abs_diff(b.door_world.y);
            let de = b.door_world.x.abs_diff(fx.entry.x) + b.door_world.y.abs_diff(fx.entry.y);
            assert_eq!(ad, 1, "approach->door must be cardinal for {:?}", b.id);
            assert_eq!(de, 1, "door->entry must be cardinal for {:?}", b.id);
            // Zero neighbor-padding blocking on approach, door, entry, and all fixture tiles.
            assert!(!ng_atlas.point_blocked_by_building(b.approach_world, |_| false));
            assert!(!ng_atlas.point_blocked_by_building(b.door_world, |_| false));
            assert!(!ng_atlas.point_blocked_by_building(fx.entry, |_| false));
            // Bin-backed O(1) lookup covers door and interior entry (never chunk-seam misses).
            assert_eq!(
                ng_atlas
                    .building_at_door_or_interior(b.door_world)
                    .map(|x| x.id),
                Some(b.id)
            );
            assert_eq!(
                ng_atlas
                    .building_at_door_or_interior(fx.entry)
                    .map(|x| x.id),
                Some(b.id)
            );
            assert!(
                !fx.toilets.is_empty(),
                "every building needs accessible toilets"
            );
            assert!(
                !fx.vanities.is_empty(),
                "every building needs accessible vanities"
            );
            for a in &fx.anchors {
                assert!(fx.interior_tiles.contains(&a.point));
                assert!(!ng_atlas.point_blocked_by_building(a.point, |_| false));
            }
            match fx.role {
                NonGridBuildingRole::ResidentialHouse | NonGridBuildingRole::ApartmentBlock => {
                    assert!(!fx.beds.is_empty());
                    assert!(!fx.showers.is_empty());
                    assert!(!fx.kitchens.is_empty());
                    assert!(fx.stoves().next().is_some());
                }
                NonGridBuildingRole::GroceryShop => {
                    assert!(!fx.retail_shelves.is_empty());
                    assert!(!fx.workstations.is_empty());
                }
                NonGridBuildingRole::DinerCafe => {
                    assert!(!fx.dining_seats.is_empty());
                    assert!(!fx.kitchens.is_empty());
                }
                NonGridBuildingRole::BarLounge | NonGridBuildingRole::CinemaEntertainment => {
                    assert!(!fx.entertainment_seats.is_empty());
                }
                NonGridBuildingRole::WorkshopIndustrial | NonGridBuildingRole::WarehouseDepot => {
                    assert!(!fx.workstations.is_empty());
                }
                NonGridBuildingRole::CivicHall
                | NonGridBuildingRole::ClinicApothecary
                | NonGridBuildingRole::HotelLodging => {
                    assert!(!fx.workstations.is_empty());
                }
            }
        }
        assert!(
            roles_seen.len() >= 8,
            "expected broad non-grid role diversity, got {roles_seen:?}"
        );
    }

    #[test]
    fn phase_b_gradient_industrial_zoning_connected_alleys_and_zero_sealed_doors() {
        let atlas = RegionAtlas::new(42);
        let metro = *atlas
            .settlements()
            .iter()
            .find(|s| s.kind == SettlementKind::Metro)
            .expect("metro");
        let plan = NonGridTownPlan::build_planned(42, &atlas, metro, &[], false);

        // 1. Actual built graph radius extends past primary ring via suburban outer loop.
        assert!(
            plan.actual_graph_radius_m() > 340.0,
            "expected outer suburban belt beyond 320m ring, got {}",
            plan.actual_graph_radius_m()
        );

        // 2. Smooth downtown -> suburban storey gradient & detached outer cottages present.
        let tc = [f64::from(plan.center.x), f64::from(plan.center.y)];
        let inner_max_storeys = plan
            .buildings
            .iter()
            .filter(|b| hypot2(b.obb.center, tc) <= plan.actual_graph_radius_m() * 0.35)
            .map(|b| b.storeys)
            .max()
            .unwrap_or(0);
        let outer_detached = plan
            .buildings
            .iter()
            .filter(|b| {
                hypot2(b.obb.center, tc) >= plan.actual_graph_radius_m() * 0.72
                    && b.typology == NonGridTypology::DetachedLCottage
            })
            .count();
        assert!(
            inner_max_storeys >= 6,
            "expected downtown core >= 6 storeys, got {inner_max_storeys}"
        );
        assert!(
            outer_detached > 0,
            "expected outer suburban DetachedLCottage belt on default v400"
        );

        // 3. Dedicated Industrial zone separated from downtown Commercial.
        let ind_count = plan
            .buildings
            .iter()
            .filter(|b| b.use_kind == ParcelUse::Industrial)
            .count();
        assert!(
            ind_count > 0,
            "expected dedicated ParcelUse::Industrial buildings"
        );
        for b in &plan.buildings {
            if b.use_kind == ParcelUse::Commercial {
                assert!(
                    !matches!(
                        b.role(),
                        NonGridBuildingRole::WorkshopIndustrial
                            | NonGridBuildingRole::WarehouseDepot
                    ),
                    "downtown Commercial building {:?} must not roll industrial role",
                    b.id
                );
            }
        }

        // 4. Connected through-block alleys enabled on default v400 with degree >= 2 endpoints.
        let alleys: Vec<&NonGridRoadEdge> = plan
            .edges
            .iter()
            .filter(|e| e.tier == RoadTier::Alley)
            .collect();
        assert!(
            !alleys.is_empty(),
            "expected connected through-block alleys on default v400"
        );
        for alley in alleys {
            assert!(
                plan.nodes[alley.from].degree >= 2 && plan.nodes[alley.to].degree >= 2,
                "alley {} has disconnected degree-1 endpoint",
                alley.id
            );
        }

        // 5. Binary codec roundtrip preserves ParcelUse::Industrial cleanly.
        let ng_atlas = NonGridTownAtlas::from_towns(vec![plan.clone()]);
        let mut buf = Vec::new();
        ng_atlas.encode_binary(&mut buf);
        let mut slice = buf.as_slice();
        let decoded = NonGridTownAtlas::decode_binary(&mut slice).expect("decode SLREGN04 atlas");
        assert!(slice.is_empty());
        assert_eq!(decoded.towns()[0].buildings, plan.buildings);
        assert_eq!(decoded.towns()[0].parcels, plan.parcels);
    }
}
