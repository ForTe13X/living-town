//! Opt-in macro urban planning sidecar, Zipf/Christaller settlement profiles, gravity-weighted
//! regional loop connectors, New Urbanist transect & bid-rent helpers, and signature Oldenburg
//! third-place showcase sites (`Cafe`, `TavernPub`, `CivicPlaza`) (Report 16 §2–§4, Phase `v8a`).
//!
//! Strictly inactive when `WorldFeatures::urban_planning_v1 == false` (default on generator
//! versions `<= 400`), leaving frozen `v215` caches and legacy settlement geometry byte-identical.

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::sync::OnceLock;

const DEMOGRAPHICS_RON: &str = include_str!("../../../../assets/worldgen/demographics.ron");

/// Calibrated 6×5 IPF household-subkind × income-quintile seed & marginal specification
/// loaded from `assets/worldgen/demographics.ron` (Report 16 §3.1, Phase `v8c`).
#[derive(Clone, Debug, serde::Deserialize)]
pub struct DemographicsSpec {
    pub schema_version: u32,
    pub seed_joint_6x5: [[f64; 5]; 6],
    pub quintile_income_usd: [u32; 5],
    pub metro_kind_weights: [f64; 6],
    pub university_kind_weights: [f64; 6],
    pub industrial_kind_weights: [f64; 6],
    pub agricultural_kind_weights: [f64; 6],
    pub metro_income_weights: [f64; 5],
    pub regional_income_weights: [f64; 5],
    pub rural_income_weights: [f64; 5],
}

pub fn demographics_spec() -> &'static DemographicsSpec {
    static SPEC: OnceLock<DemographicsSpec> = OnceLock::new();
    SPEC.get_or_init(|| ron::from_str(DEMOGRAPHICS_RON).expect("bundled demographics.ron"))
}

use crate::{
    BuildingKind, BuildingPlan, CHUNK_SIZE, ChunkCoord, Feature, FixtureKind, FixtureSlot, Point,
    PropSlot, RoomKind, Terrain, Tile,
    config::{Per1000Km2Budget, WorldgenSpecs},
    geom::distance_squared,
    region::{REGION_AREA_KM2, RegionAtlas, RoadClass, Settlement, SettlementKind},
    sample,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan},
};

use super::RegionalWorld;

const PLAN_SALT: u64 = 0x51a7_8a01_c3e2_9b4d;
const MAX_GRAVITY_CHORDS: usize = 160;
const MAX_GRAVITY_DIST_M: f64 = 48_000.0;
const MIN_DETOUR_INDEX: f64 = 1.45;

/// Primary economic identity shaping synthetic-population marginals (Report 16 §2.1, §3.1).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum EconomicBase {
    MetropolitanHub,
    RiverPort,
    RailLogistics,
    UniversityCivic,
    IndustrialManufacturing,
    AgriculturalMarket,
}

impl EconomicBase {
    pub const fn label(self) -> &'static str {
        match self {
            Self::MetropolitanHub => "Metropolitan Hub",
            Self::RiverPort => "River Port",
            Self::RailLogistics => "Rail & Logistics",
            Self::UniversityCivic => "University & Civic",
            Self::IndustrialManufacturing => "Industrial & Manufacturing",
            Self::AgriculturalMarket => "Agricultural Market",
        }
    }
}

/// Deterministic population and central-place profile sidecar keyed by `Settlement::id`.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SettlementProfile {
    pub settlement_id: u32,
    pub kind: SettlementKind,
    /// 1-indexed rank across the region (`1` = primate metro).
    pub rank: u32,
    /// Calibrated virtual resident headcount obeying Zipf rank-size scaling `P1 / (r + q)^zeta`.
    pub population: u32,
    pub economic_base: EconomicBase,
    pub founded_year: u16,
    pub catchment_km2: f32,
}

/// Comparison of generated region settlement counts against `assets/worldgen/density_budgets.ron`
/// `Per1000Km2Budget` (which was previously deserialized without being consumed).
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DensityBudgetAudit {
    pub target_regional: usize,
    pub actual_regional: usize,
    pub target_towns: usize,
    pub actual_towns: usize,
    pub target_villages: usize,
    pub actual_villages: usize,
}

impl DensityBudgetAudit {
    pub fn evaluate(settlements: &[Settlement], budget: &Per1000Km2Budget) -> Self {
        let scale = REGION_AREA_KM2 as f32 / 1_000.0;
        let mut actual_regional = 0;
        let mut actual_towns = 0;
        let mut actual_villages = 0;
        for s in settlements {
            match s.kind {
                SettlementKind::Regional => actual_regional += 1,
                SettlementKind::Town => actual_towns += 1,
                SettlementKind::Village => actual_villages += 1,
                SettlementKind::Metro => {}
            }
        }
        Self {
            target_regional: (budget.regional_centers * scale).round() as usize,
            actual_regional,
            target_towns: (budget.towns * scale).round() as usize,
            actual_towns,
            target_villages: (budget.villages * scale).round() as usize,
            actual_villages,
        }
    }
}

/// Gravity-weighted lateral chord link complementing the regional spanning-tree highway graph.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GravityRoadLink {
    pub from_id: u32,
    pub to_id: u32,
    pub from: Point,
    pub to: Point,
    /// Chaikin-smoothed valley/town-following polyline connecting `from` to `to` without lake cuts.
    pub points: Vec<Point>,
    pub class: RoadClass,
    pub gravity_score: f64,
    pub detour_index: f64,
}

impl GravityRoadLink {
    /// Returns the curved routed waypoints (guaranteed non-empty).
    pub fn polyline(&self) -> &[Point] {
        &self.points
    }
}

/// New Urbanist Rural-to-Urban Transect tier derived from composite Alonso-Muth-Mills bid-rent.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum TransectZone {
    T1Natural,
    T2Rural,
    T3SubUrban,
    T4GeneralUrban,
    T5UrbanCenter,
    T6UrbanCore,
}

impl TransectZone {
    pub fn from_bid_rent(value: f64) -> Self {
        if value >= 0.78 {
            Self::T6UrbanCore
        } else if value >= 0.58 {
            Self::T5UrbanCenter
        } else if value >= 0.38 {
            Self::T4GeneralUrban
        } else if value >= 0.18 {
            Self::T3SubUrban
        } else if value >= 0.06 {
            Self::T2Rural
        } else {
            Self::T1Natural
        }
    }

    pub const fn storey_range(self) -> (u8, u8) {
        match self {
            Self::T6UrbanCore => (4, 6),
            Self::T5UrbanCenter => (3, 4),
            Self::T4GeneralUrban => (2, 3),
            Self::T3SubUrban => (1, 2),
            Self::T2Rural | Self::T1Natural => (1, 1),
        }
    }

    pub const fn max_residential_share(self) -> f64 {
        match self {
            Self::T6UrbanCore => 0.50,
            Self::T5UrbanCenter => 0.62,
            Self::T4GeneralUrban => 0.72,
            Self::T3SubUrban => 0.90,
            Self::T2Rural | Self::T1Natural => 1.0,
        }
    }
}

/// Composite Alonso-Muth-Mills bid-rent land value `V(p) in [0.0, 1.0]` (Report 16 §2.2).
#[inline]
pub fn bid_rent_value(
    dist_cbd_m: f64,
    cbd_scale_m: f64,
    dist_station_m: f64,
    dist_amenity_m: f64,
    space_syntax_norm: f64,
    dist_nuisance_m: f64,
) -> f64 {
    let lc = cbd_scale_m.max(90.0);
    let v = 0.44 * (-dist_cbd_m.max(0.0) / lc).exp()
        + 0.22 * (-dist_station_m.max(0.0) / 450.0).exp()
        + 0.14 * (-dist_amenity_m.max(0.0) / 260.0).exp()
        + 0.28 * space_syntax_norm.clamp(0.0, 1.0)
        - 0.16 * (-dist_nuisance_m.max(0.0) / 180.0).exp();
    v.clamp(0.0, 1.0)
}

/// Signature Oldenburg "third place" showcase archetypes introduced in Report 16 §4.3 (`v8a`).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum ThirdPlaceKind {
    /// 12×9 m neighborhood specialty coffeehouse with sunlit bistro patio & pastry bar.
    Cafe,
    /// 14×10 m warm timber neighborhood tavern/pub with brass-rail counter & corner booths.
    TavernPub,
    /// 16×16 m open-air limestone & herringbone-brick civic town square plaza with fountain.
    CivicPlaza,
}

impl ThirdPlaceKind {
    pub const ALL: [Self; 3] = [Self::Cafe, Self::TavernPub, Self::CivicPlaza];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Cafe => "third-cafe",
            Self::TavernPub => "third-tavern",
            Self::CivicPlaza => "civic-plaza",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Cafe => "Corner Roastery Cafe",
            Self::TavernPub => "Oak & Brass Tavern",
            Self::CivicPlaza => "Civic Commons Plaza",
        }
    }

    pub const fn footprint_m(self) -> (i32, i32) {
        match self {
            Self::Cafe => (12, 9),
            Self::TavernPub => (14, 10),
            Self::CivicPlaza => (16, 16),
        }
    }

    pub const fn is_open_air(self) -> bool {
        matches!(self, Self::CivicPlaza)
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ThirdPlaceSite {
    pub id: Point,
    pub settlement_id: u32,
    pub kind: ThirdPlaceKind,
    pub min: Point,
    pub max: Point,
    pub spawn_point: Point,
    pub plan: BuildingPlan,
    #[serde(default)]
    pub fixtures: Vec<FixtureSlot>,
}

impl ThirdPlaceSite {
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.min.x && p.x < self.max.x && p.y >= self.min.y && p.y < self.max.y
    }

    pub fn center(&self) -> Point {
        Point::new((self.min.x + self.max.x) / 2, (self.min.y + self.max.y) / 2)
    }
}

/// Complete opt-in `v8a` macro urban planning atlas attached to [`RegionalWorld`].
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct UrbanPlanAtlas {
    profiles: Vec<SettlementProfile>,
    by_settlement: BTreeMap<u32, usize>,
    budget_audit: DensityBudgetAudit,
    gravity_links: Vec<GravityRoadLink>,
    third_places: Vec<ThirdPlaceSite>,
    tp_by_id: BTreeMap<Point, usize>,
    tp_by_chunk: BTreeMap<ChunkCoord, Vec<usize>>,
}

impl UrbanPlanAtlas {
    pub fn build_macro(seed: u64, atlas: &RegionAtlas, specs: &WorldgenSpecs) -> Self {
        let settlements = atlas.settlements();
        if settlements.is_empty() {
            return Self::default();
        }
        let mut ordered: Vec<Settlement> = settlements.to_vec();
        ordered.sort_unstable_by_key(|s| (Reverse(s.kind), Reverse(s.radius), s.id));

        let p1_roll = sample(seed, PLAN_SALT ^ 0x11, 1, 0) % 80_000;
        let p1 = 210_000.0 + p1_roll as f64;
        let zeta = 1.02_f64;
        let q = 0.25_f64;

        let rivers = atlas.rivers();
        let mut profiles = Vec::with_capacity(ordered.len());
        let mut by_settlement = BTreeMap::new();
        for (idx, s) in ordered.iter().enumerate() {
            let rank = (idx + 1) as u32;
            let base_zipf = p1 / (f64::from(rank) + q).powf(zeta);
            let jitter_raw = (sample(seed, PLAN_SALT ^ 0x22, s.center.x, s.center.y) & 0xff) as f64;
            let jitter = 0.94 + (jitter_raw / 255.0) * 0.12;
            let pop = (base_zipf * jitter).round().clamp(180.0, 360_000.0) as u32;
            let near_river = rivers.iter().any(|rv| {
                let mx = (rv.from.x + rv.to.x) / 2;
                let my = (rv.from.y + rv.to.y) / 2;
                distance_squared(s.center, Point::new(mx, my)) <= i64::from(s.radius + 1_200).pow(2)
            });
            let roll = sample(seed, PLAN_SALT ^ 0x33, s.id as i32, s.radius);
            let economic_base = match s.kind {
                SettlementKind::Metro => EconomicBase::MetropolitanHub,
                SettlementKind::Regional => {
                    if near_river && roll.is_multiple_of(2) {
                        EconomicBase::RiverPort
                    } else if roll.is_multiple_of(3) {
                        EconomicBase::UniversityCivic
                    } else if roll % 3 == 1 {
                        EconomicBase::RailLogistics
                    } else {
                        EconomicBase::IndustrialManufacturing
                    }
                }
                SettlementKind::Town => {
                    if near_river && roll.is_multiple_of(4) {
                        EconomicBase::RiverPort
                    } else if roll.is_multiple_of(3) {
                        EconomicBase::IndustrialManufacturing
                    } else if roll % 3 == 1 {
                        EconomicBase::RailLogistics
                    } else {
                        EconomicBase::AgriculturalMarket
                    }
                }
                SettlementKind::Village => EconomicBase::AgriculturalMarket,
            };
            let founded_base: u16 = match s.kind {
                SettlementKind::Metro => 1834,
                SettlementKind::Regional => 1848,
                SettlementKind::Town => 1862,
                SettlementKind::Village => 1878,
            };
            let founded_year = founded_base + (roll % 38) as u16;
            let catchment_km2 = match s.kind {
                SettlementKind::Metro => 4_800.0,
                SettlementKind::Regional => 1_950.0,
                SettlementKind::Town => 320.0,
                SettlementKind::Village => 48.0,
            };
            by_settlement.insert(s.id, idx);
            profiles.push(SettlementProfile {
                settlement_id: s.id,
                kind: s.kind,
                rank,
                population: pop,
                economic_base,
                founded_year,
                catchment_km2,
            });
        }

        let budget_audit = DensityBudgetAudit::evaluate(settlements, &specs.density.per_1000_km2);
        let gravity_links = build_gravity_chords(seed, atlas, &profiles, &by_settlement);

        Self {
            profiles,
            by_settlement,
            budget_audit,
            gravity_links,
            third_places: Vec::new(),
            tp_by_id: BTreeMap::new(),
            tp_by_chunk: BTreeMap::new(),
        }
    }

    /// Place showcase & neighborhood `Cafe`, `TavernPub`, and `CivicPlaza` sites near the spawn
    /// and largest hub settlements on flat clear grass lots (respecting megaproject/NTS setbacks).
    pub(crate) fn populate_third_places(&mut self, world: &RegionalWorld) {
        let mut hubs: Vec<(u32, Point)> = vec![(0, world.spawn())];
        for s in world
            .atlas
            .settlements()
            .iter()
            .filter(|s| s.kind >= SettlementKind::Town)
            .take(12)
        {
            hubs.push((s.id, s.center));
        }
        for (h_idx, &(sid, anchor)) in hubs.iter().enumerate() {
            let kinds: &[ThirdPlaceKind] = if h_idx < 4 {
                &ThirdPlaceKind::ALL
            } else {
                &[ThirdPlaceKind::Cafe, ThirdPlaceKind::TavernPub]
            };
            for (slot, &kind) in kinds.iter().enumerate() {
                let (w, d) = kind.footprint_m();
                let used: Vec<(Point, Point)> =
                    self.third_places.iter().map(|s| (s.min, s.max)).collect();
                let in_block = world.claim_non_grid_venue_lot(
                    anchor,
                    w,
                    d,
                    &used,
                    kind == ThirdPlaceKind::CivicPlaza,
                );
                if let Some(min) = in_block.or_else(|| {
                    find_clear_third_place_lot(
                        world,
                        &self.third_places,
                        anchor,
                        w,
                        d,
                        (slot + 1) as i32,
                    )
                }) {
                    self.insert_third_place(build_third_place_site(sid, kind, min));
                }
            }
        }
    }

    pub fn profiles(&self) -> &[SettlementProfile] {
        &self.profiles
    }

    pub fn profile(&self, settlement_id: u32) -> Option<&SettlementProfile> {
        self.by_settlement
            .get(&settlement_id)
            .map(|&i| &self.profiles[i])
    }

    pub fn budget_audit(&self) -> DensityBudgetAudit {
        self.budget_audit
    }

    pub fn gravity_links(&self) -> &[GravityRoadLink] {
        &self.gravity_links
    }

    pub fn third_places(&self) -> &[ThirdPlaceSite] {
        &self.third_places
    }

    pub fn first_third_place(&self, kind: ThirdPlaceKind) -> Option<&ThirdPlaceSite> {
        self.third_places.iter().find(|t| t.kind == kind)
    }

    pub fn third_place_at_building(&self, id: Point) -> Option<&ThirdPlaceSite> {
        self.tp_by_id.get(&id).map(|&i| &self.third_places[i])
    }

    pub(crate) fn tile_at(&self, point: Point, elevation_m: u16) -> Option<Tile> {
        let list = self.tp_by_chunk.get(&point.chunk())?;
        for &idx in list {
            let site = &self.third_places[idx];
            if !site.contains(point) {
                continue;
            }
            if site.kind.is_open_air() {
                return Some(Tile {
                    terrain: Terrain::Pavement,
                    feature: None,
                    elevation: elevation_m.min(255) as u8,
                });
            }
            let perimeter = point.x == site.min.x
                || point.x + 1 == site.max.x
                || point.y == site.min.y
                || point.y + 1 == site.max.y;
            let feature = if point == site.plan.door {
                Some(Feature::Door)
            } else if perimeter {
                Some(Feature::Wall)
            } else {
                None
            };
            return Some(Tile {
                terrain: Terrain::Floor,
                feature,
                elevation: elevation_m.min(255) as u8,
            });
        }
        None
    }

    pub(crate) fn building_at(&self, point: Point) -> Option<Point> {
        let list = self.tp_by_chunk.get(&point.chunk())?;
        for &idx in list {
            let site = &self.third_places[idx];
            if !site.kind.is_open_air() && site.contains(point) {
                return Some(site.id);
            }
        }
        None
    }

    pub(crate) fn append_buildings_in_chunk(&self, coord: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        if let Some(list) = self.tp_by_chunk.get(&coord) {
            for &idx in list {
                let site = &self.third_places[idx];
                if !site.kind.is_open_air() {
                    out.push(site.plan.clone());
                }
            }
        }
    }

    pub fn third_places_in_chunk(&self, coord: ChunkCoord) -> Vec<&ThirdPlaceSite> {
        self.tp_by_chunk
            .get(&coord)
            .map(|ids| ids.iter().map(|&i| &self.third_places[i]).collect())
            .unwrap_or_default()
    }

    /// Log-log ordinary least-squares Zipf regression `(slope_zeta, r_squared)` over populated ranks.
    pub fn zipf_fit(&self) -> (f64, f64) {
        let n = self.profiles.len();
        if n < 2 {
            return (0.0, 0.0);
        }
        let mut sx = 0.0;
        let mut sy = 0.0;
        for p in &self.profiles {
            sx += f64::from(p.rank).ln();
            sy += f64::from(p.population.max(1)).ln();
        }
        let nf = n as f64;
        let mx = sx / nf;
        let my = sy / nf;
        let mut sxx = 0.0;
        let mut syy = 0.0;
        let mut sxy = 0.0;
        for p in &self.profiles {
            let dx = f64::from(p.rank).ln() - mx;
            let dy = f64::from(p.population.max(1)).ln() - my;
            sxx += dx * dx;
            syy += dy * dy;
            sxy += dx * dy;
        }
        if sxx <= 1e-12 || syy <= 1e-12 {
            return (0.0, 0.0);
        }
        let slope = -sxy / sxx;
        let r2 = (sxy * sxy) / (sxx * syy);
        (slope, r2)
    }

    fn insert_third_place(&mut self, site: ThirdPlaceSite) {
        let idx = self.third_places.len();
        self.tp_by_id.insert(site.id, idx);
        let c0 = site.min.chunk();
        let c1 = Point::new(site.max.x - 1, site.max.y - 1).chunk();
        for cy in c0.y..=c1.y {
            for cx in c0.x..=c1.x {
                self.tp_by_chunk
                    .entry(ChunkCoord::new(cx, cy))
                    .or_default()
                    .push(idx);
            }
        }
        self.third_places.push(site);
    }
}

#[derive(Clone, Copy)]
struct HeapItem(f64, usize);
impl PartialEq for HeapItem {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits() && self.1 == other.1
    }
}
impl Eq for HeapItem {}
impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .0
            .total_cmp(&self.0)
            .then_with(|| self.1.cmp(&other.1))
    }
}

fn build_gravity_chords(
    seed: u64,
    atlas: &RegionAtlas,
    profiles: &[SettlementProfile],
    by_settlement: &BTreeMap<u32, usize>,
) -> Vec<GravityRoadLink> {
    let settlements = atlas.settlements();
    let base_roads = atlas.roads();
    let n = settlements.len();
    if n < 3 {
        return Vec::new();
    }
    let mut id_to_idx = BTreeMap::new();
    for (i, s) in settlements.iter().enumerate() {
        id_to_idx.insert(s.id, i);
    }
    let mut adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
    let mut linked = BTreeSet::new();
    for link in base_roads {
        let Some(&a) = id_to_idx.get(&link.from) else {
            continue;
        };
        let Some(&b) = id_to_idx.get(&link.to) else {
            continue;
        };
        let d = f64::from(settlements[a].center.x - settlements[b].center.x)
            .hypot(f64::from(settlements[a].center.y - settlements[b].center.y))
            .max(1.0);
        adj[a].push((b, d));
        adj[b].push((a, d));
        linked.insert((a.min(b), a.max(b)));
    }
    let shortest = |src: usize, adj: &[Vec<(usize, f64)>]| -> Vec<f64> {
        let mut dist = vec![f64::INFINITY; n];
        dist[src] = 0.0;
        let mut heap = BinaryHeap::new();
        heap.push(HeapItem(0.0, src));
        while let Some(HeapItem(d, u)) = heap.pop() {
            if d > dist[u] {
                continue;
            }
            for &(v, w) in &adj[u] {
                let nd = d + w;
                if nd < dist[v] && nd <= MAX_GRAVITY_DIST_M * 4.0 {
                    dist[v] = nd;
                    heap.push(HeapItem(nd, v));
                }
            }
        }
        dist
    };

    let pop_of = |idx: usize| -> f64 {
        by_settlement
            .get(&settlements[idx].id)
            .map_or(500.0, |&pi| f64::from(profiles[pi].population))
    };

    let mut candidates: Vec<GravityRoadLink> = Vec::new();
    let max_d2 = MAX_GRAVITY_DIST_M * MAX_GRAVITY_DIST_M;
    for i in 0..n {
        let mut near = Vec::new();
        for j in (i + 1)..n {
            if linked.contains(&(i, j)) {
                continue;
            }
            let dx = f64::from(settlements[j].center.x - settlements[i].center.x);
            let dy = f64::from(settlements[j].center.y - settlements[i].center.y);
            let d2 = dx * dx + dy * dy;
            if d2 <= max_d2 && d2 >= 1_600.0 * 1_600.0 {
                near.push((j, d2.sqrt()));
            }
        }
        if near.is_empty() {
            continue;
        }
        let dist = shortest(i, &adj);
        let pi = pop_of(i).powf(0.75);
        for (j, euclid) in near {
            let g_dist = dist[j];
            let detour = if g_dist.is_finite() {
                (g_dist / euclid).clamp(1.0, 6.0)
            } else {
                4.5
            };
            if detour < MIN_DETOUR_INDEX {
                continue;
            }
            let pj = pop_of(j).powf(0.75);
            let score = (pi * pj / (euclid / 1_000.0).powf(1.85)) * detour;
            let class = match settlements[i].kind.min(settlements[j].kind) {
                SettlementKind::Metro | SettlementKind::Regional => RoadClass::Highway,
                SettlementKind::Town => RoadClass::Collector,
                SettlementKind::Village => RoadClass::Local,
            };
            candidates.push(GravityRoadLink {
                from_id: settlements[i].id,
                to_id: settlements[j].id,
                from: settlements[i].center,
                to: settlements[j].center,
                points: Vec::new(),
                class,
                gravity_score: score,
                detour_index: detour,
            });
        }
    }
    candidates.sort_by(|a, b| {
        b.gravity_score
            .total_cmp(&a.gravity_score)
            .then_with(|| a.from_id.cmp(&b.from_id))
            .then_with(|| a.to_id.cmp(&b.to_id))
    });

    let mut extra_deg = vec![0u8; n];
    let mut chosen = Vec::new();
    let mut grid = crate::region::network::CorridorGrid::build(atlas, settlements);
    if atlas.is_macro_v2() {
        for link in atlas.roads() {
            let w = match link.class {
                RoadClass::Highway => 680,
                RoadClass::Collector => 340,
                RoadClass::Local => 120,
            };
            grid.mark_corridor(&link.points, w);
        }
    }
    for mut cand in candidates {
        if chosen.len() >= MAX_GRAVITY_CHORDS {
            break;
        }
        let a = id_to_idx[&cand.from_id];
        let b = id_to_idx[&cand.to_id];
        let cap_a = if settlements[a].kind >= SettlementKind::Regional {
            4
        } else {
            2
        };
        let cap_b = if settlements[b].kind >= SettlementKind::Regional {
            4
        } else {
            2
        };
        if extra_deg[a] >= cap_a || extra_deg[b] >= cap_b {
            continue;
        }
        extra_deg[a] += 1;
        extra_deg[b] += 1;
        cand.points = grid.route(
            seed ^ 0x6772_6176,
            cand.from,
            cand.to,
            cand.from_id.wrapping_mul(17) ^ cand.to_id,
        );
        grid.mark_corridor(&cand.points, 220);
        chosen.push(cand);
    }
    chosen
}

fn find_clear_third_place_lot(
    world: &RegionalWorld,
    existing: &[ThirdPlaceSite],
    origin: Point,
    w: i32,
    d: i32,
    start_ring: i32,
) -> Option<Point> {
    let step = CHUNK_SIZE;
    // `v10a` two-pass two-stage lot solver: pass 0 prioritizes street-fronting lots whose south
    // door faces directly onto an existing paved road (`3..=18 m` south of the footprint) while
    // retaining the full SW/S foreground setback (`x - 24..+18`, `y - 12..+30`); pass 1 falls back
    // to any clear dry lot within `ring <= 120`.
    let has_south_road = |min: Point| -> bool {
        let mid_x = min.x + w / 2;
        // Require a true parallel east-west road directly fronting the south entrance (`-4, 0, +4`)
        // rather than a single hit on a perpendicular north-south side-yard street.
        for dy in (3..=18).step_by(2) {
            let row_y = min.y + d + dy;
            let row_hits = [-4, 0, 4]
                .into_iter()
                .filter(|&dx| {
                    let p = Point::new(mid_x + dx, row_y);
                    world.atlas.has_road_at(p) || world.atlas.county_road(p)
                })
                .count();
            if row_hits == 3 {
                return true;
            }
        }
        false
    };
    for (require_road, max_ring) in [(true, 68), (false, 120)] {
        for ring in (start_ring + 2)..=max_ring {
            let span = ring * step;
            for dy in (-span..=span).step_by(step as usize) {
                for dx in (-span..=span).step_by(step as usize) {
                    if dx.abs() != span && dy.abs() != span {
                        continue;
                    }
                    let min = Point::new(origin.x + dx, origin.y + dy);
                    if require_road && !has_south_road(min) {
                        continue;
                    }
                    if existing.iter().any(|u| {
                        min.x < u.max.x + 28
                            && min.x + w + 28 > u.min.x
                            && min.y < u.max.y + 28
                            && min.y + d + 28 > u.min.y
                    }) {
                        continue;
                    }
                    let mut ok = true;
                    'coarse: for py in ((min.y - 12)..(min.y + d + 30)).step_by(4) {
                        for px in ((min.x - 24)..(min.x + w + 18)).step_by(4) {
                            let p = Point::new(px, py);
                            if !RegionAtlas::contains(p) || world.building_id_at(p).is_some() {
                                ok = false;
                                break 'coarse;
                            }
                        }
                    }
                    if !ok {
                        continue;
                    }
                    'inner: for py in (min.y - 4)..(min.y + d + 3) {
                        for px in (min.x - 5)..(min.x + w + 5) {
                            let p = Point::new(px, py);
                            if !RegionAtlas::contains(p)
                                || world.atlas.has_road_at(p)
                                || world.atlas.county_road(p)
                                || world.building_id_at(p).is_some()
                                || !world.atlas.is_dry_ground(p)
                                || world.nts_micro.units().iter().any(|u| {
                                    px >= u.min.x - 6
                                        && px < u.max.x + 6
                                        && py >= u.min.y - 6
                                        && py < u.max.y + 6
                                })
                            {
                                ok = false;
                                break 'inner;
                            }
                            let elev_m = (world.atlas.base_height_cm(p) / 100).max(0) as u16;
                            if world.projected_site_tile(p, elev_m).is_some() {
                                ok = false;
                                break 'inner;
                            }
                            let t = world.unfitted_corner_tile(p);
                            if t.feature.is_some()
                                || !matches!(
                                    t.terrain,
                                    Terrain::Grass | Terrain::Field | Terrain::Forest
                                )
                            {
                                ok = false;
                                break 'inner;
                            }
                        }
                    }
                    if ok {
                        return Some(min);
                    }
                }
            }
        }
    }
    None
}

fn build_third_place_site(settlement_id: u32, kind: ThirdPlaceKind, min: Point) -> ThirdPlaceSite {
    let (w, d) = kind.footprint_m();
    let max = Point::new(min.x + w, min.y + d);
    let door = Point::new(min.x + w / 2, max.y - 1);
    let spawn_point = if kind.is_open_air() {
        Point::new(min.x + w / 2, min.y + d / 2 + 4)
    } else {
        Point::new(min.x + w / 2, min.y + d / 2 + 1)
    };
    // Carve an accessible walled restroom (`RoomKind::Bath`) corner in every third place.
    let in_bath = |x: i32, y: i32| match kind {
        ThirdPlaceKind::Cafe | ThirdPlaceKind::TavernPub => x >= max.x - 4 && y <= min.y + 3,
        ThirdPlaceKind::CivicPlaza => x <= min.x + 3 && y <= min.y + 3,
    };
    let mut tiles = Vec::with_capacity((w * d) as usize);
    let mut room_tiles = Vec::with_capacity((w * d) as usize);
    let mut cells = Vec::with_capacity((w * d) as usize);
    let mut edges = Vec::new();
    for y in min.y..max.y {
        for x in min.x..max.x {
            let p = Point::new(x, y);
            tiles.push(p);
            let room = if in_bath(x, y) {
                RoomKind::Bath
            } else {
                match kind {
                    ThirdPlaceKind::Cafe | ThirdPlaceKind::TavernPub => {
                        if y <= min.y + 2 {
                            RoomKind::Kitchen
                        } else {
                            RoomKind::Living
                        }
                    }
                    ThirdPlaceKind::CivicPlaza => RoomKind::Circulation,
                }
            };
            room_tiles.push((p, room));
            cells.push(FloorCell {
                point: p,
                kind: if p == door {
                    FloorCellKind::Door
                } else {
                    FloorCellKind::Room(room)
                },
            });
            if y == min.y {
                edges.push(FloorEdge::new(
                    p,
                    Point::new(x, min.y - 1),
                    FloorEdgeKind::Wall,
                ));
            }
            if y + 1 == max.y {
                let ek = if p == door {
                    FloorEdgeKind::Door { anchor: p }
                } else {
                    FloorEdgeKind::Wall
                };
                edges.push(FloorEdge::new(p, Point::new(x, max.y), ek));
            }
            if x == min.x {
                edges.push(FloorEdge::new(
                    p,
                    Point::new(min.x - 1, y),
                    FloorEdgeKind::Wall,
                ));
            }
            if x + 1 == max.x {
                edges.push(FloorEdge::new(p, Point::new(max.x, y), FloorEdgeKind::Wall));
            }
            match kind {
                ThirdPlaceKind::Cafe | ThirdPlaceKind::TavernPub => {
                    if x + 1 == max.x - 4 && y <= min.y + 3 {
                        let right = Point::new(x + 1, y);
                        let ek = if y == min.y + 2 {
                            FloorEdgeKind::Door { anchor: right }
                        } else {
                            FloorEdgeKind::Wall
                        };
                        edges.push(FloorEdge::new(p, right, ek));
                    }
                    if y == min.y + 3 && x >= max.x - 4 {
                        edges.push(FloorEdge::new(p, Point::new(x, y + 1), FloorEdgeKind::Wall));
                    }
                }
                ThirdPlaceKind::CivicPlaza => {
                    if x == min.x + 3 && y <= min.y + 3 {
                        let right = Point::new(x + 1, y);
                        let ek = if y == min.y + 2 {
                            FloorEdgeKind::Door { anchor: p }
                        } else {
                            FloorEdgeKind::Wall
                        };
                        edges.push(FloorEdge::new(p, right, ek));
                    }
                    if y == min.y + 3 && x <= min.x + 3 {
                        edges.push(FloorEdge::new(p, Point::new(x, y + 1), FloorEdgeKind::Wall));
                    }
                }
            }
        }
    }
    cells.sort_unstable_by_key(|c| c.point);
    edges.sort_unstable();
    edges.dedup();

    let mut fixtures = Vec::new();
    let mut props = Vec::new();
    let mut push_fx = |pt: Point, fk: FixtureKind, facing: u8| {
        if pt.x < min.x
            || pt.x >= max.x
            || pt.y < min.y
            || pt.y >= max.y
            || pt == door
            || pt == spawn_point
            || props.iter().any(|p: &PropSlot| p.point == pt)
        {
            return;
        }
        let room = room_tiles
            .iter()
            .find(|&&(p, _)| p == pt)
            .map_or(RoomKind::Living, |&(_, r)| r);
        fixtures.push(FixtureSlot {
            point: pt,
            kind: fk,
            facing,
            room,
        });
        props.push(PropSlot {
            point: pt,
            role: super::venues_v2::prop_role_for_fixture(fk),
            facing,
        });
    };

    match kind {
        ThirdPlaceKind::Cafe => {
            push_fx(Point::new(max.x - 2, min.y + 1), FixtureKind::Toilet, 3);
            push_fx(Point::new(max.x - 3, min.y + 1), FixtureKind::Vanity, 2);
            push_fx(
                Point::new(min.x + 2, min.y + 1),
                FixtureKind::CoffeeMachine,
                2,
            );
            push_fx(Point::new(min.x + 4, min.y + 1), FixtureKind::Stove, 2);
            push_fx(Point::new(min.x + 6, min.y + 1), FixtureKind::Fridge, 2);
            push_fx(Point::new(min.x + 3, min.y + 2), FixtureKind::BarCounter, 2);
            push_fx(Point::new(min.x + 5, min.y + 2), FixtureKind::Toaster, 2);
            push_fx(
                Point::new(min.x + 2, min.y + 5),
                FixtureKind::DiningTable,
                0,
            );
            push_fx(
                Point::new(min.x + 5, min.y + 5),
                FixtureKind::DiningTable,
                0,
            );
            push_fx(
                Point::new(min.x + 9, min.y + 5),
                FixtureKind::DiningTable,
                0,
            );
            push_fx(
                Point::new(min.x + 1, min.y + 4),
                FixtureKind::BookshopShelf,
                1,
            );
            push_fx(Point::new(min.x + 1, min.y + 6), FixtureKind::Radio, 1);
        }
        ThirdPlaceKind::TavernPub => {
            push_fx(Point::new(max.x - 2, min.y + 1), FixtureKind::Toilet, 3);
            push_fx(Point::new(max.x - 3, min.y + 1), FixtureKind::Vanity, 2);
            push_fx(Point::new(min.x + 2, min.y + 1), FixtureKind::Stove, 2);
            push_fx(Point::new(min.x + 4, min.y + 1), FixtureKind::Fridge, 2);
            push_fx(Point::new(min.x + 3, min.y + 2), FixtureKind::BarCounter, 2);
            push_fx(Point::new(min.x + 6, min.y + 2), FixtureKind::BarCounter, 2);
            push_fx(
                Point::new(min.x + 2, min.y + 5),
                FixtureKind::DiningTable,
                0,
            );
            push_fx(
                Point::new(min.x + 5, min.y + 5),
                FixtureKind::DiningTable,
                0,
            );
            push_fx(
                Point::new(min.x + 9, min.y + 5),
                FixtureKind::DiningTable,
                0,
            );
            push_fx(
                Point::new(min.x + 11, min.y + 6),
                FixtureKind::DiningTable,
                0,
            );
            push_fx(Point::new(min.x + 2, min.y + 7), FixtureKind::StageSeat, 1);
            push_fx(Point::new(min.x + 4, min.y + 7), FixtureKind::StageSeat, 1);
            push_fx(
                Point::new(min.x + 12, min.y + 5),
                FixtureKind::ArcadeCabinet,
                3,
            );
            push_fx(Point::new(min.x + 1, min.y + 4), FixtureKind::Radio, 1);
        }
        ThirdPlaceKind::CivicPlaza => {
            push_fx(Point::new(min.x + 1, min.y + 1), FixtureKind::Toilet, 1);
            push_fx(Point::new(min.x + 2, min.y + 1), FixtureKind::Vanity, 2);
            push_fx(Point::new(min.x + 5, min.y + 4), FixtureKind::StageSeat, 2);
            push_fx(Point::new(min.x + 10, min.y + 4), FixtureKind::StageSeat, 2);
            push_fx(Point::new(min.x + 4, min.y + 11), FixtureKind::StageSeat, 0);
            push_fx(
                Point::new(min.x + 11, min.y + 11),
                FixtureKind::StageSeat,
                0,
            );
            push_fx(
                Point::new(min.x + 12, min.y + 3),
                FixtureKind::DiningTable,
                0,
            );
            push_fx(
                Point::new(min.x + 13, min.y + 8),
                FixtureKind::DiningTable,
                0,
            );
            push_fx(
                Point::new(min.x + 2, min.y + 8),
                FixtureKind::BookshopShelf,
                1,
            );
        }
    }
    props.sort_unstable_by_key(|p| p.point);

    let resolved_storeys = Some(Box::new(BuildingStoreys {
        id: door,
        floors: vec![FloorPlan {
            edges,
            level: 0,
            cells,
            props: props.clone(),
        }],
        stairs: Vec::new(),
        lodging: Default::default(),
        kitchen_runs: Default::default(),
        domestic_rooms: Default::default(),
        seating: Default::default(),
        upper_home: Default::default(),
    }));
    let plan = BuildingPlan {
        id: door,
        kind: match kind {
            ThirdPlaceKind::CivicPlaza => BuildingKind::Civic,
            ThirdPlaceKind::Cafe | ThirdPlaceKind::TavernPub => BuildingKind::Shop,
        },
        storeys: 1,
        door,
        supply: Point::new(min.x + w / 2, min.y + 2),
        tiles,
        room_tiles,
        props,
        resolved_storeys,
        dwellings: Vec::new(),
        detached_family: None,
        storefront: None,
    };
    ThirdPlaceSite {
        id: door,
        settlement_id,
        kind,
        min,
        max,
        spawn_point,
        plan,
        fixtures,
    }
}

/// Population-scaled per-settlement venue quota for `VenuesV2Atlas` when `urban_planning_v1` is on.
pub(crate) fn regional_venue_target_v8a(per_1000_km2: f32, settlement_count: usize) -> usize {
    let scaled = (per_1000_km2 * (REGION_AREA_KM2 as f32 / 1_000.0) * 0.28).round() as usize;
    let cap = (settlement_count / 3).clamp(24, 96);
    scaled.clamp(12, cap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bid_rent_drops_with_distance_and_nuisance() {
        let core = bid_rent_value(20.0, 300.0, 80.0, 60.0, 0.92, 600.0);
        let mid = bid_rent_value(280.0, 300.0, 340.0, 180.0, 0.45, 500.0);
        let fringe = bid_rent_value(1_200.0, 300.0, 1_400.0, 900.0, 0.08, 40.0);
        assert!(core > mid && mid > fringe);
        assert_eq!(TransectZone::from_bid_rent(core), TransectZone::T6UrbanCore);
        assert!(TransectZone::from_bid_rent(fringe) <= TransectZone::T2Rural);
    }

    #[test]
    fn zipf_fit_matches_report16_band_on_seed_42() {
        let specs = WorldgenSpecs::load_embedded().expect("embedded specs");
        let atlas = RegionAtlas::new(42);
        let plan = UrbanPlanAtlas::build_macro(42, &atlas, &specs);
        let (zeta, r2) = plan.zipf_fit();
        assert!(
            (0.85..=1.20).contains(&zeta) && r2 >= 0.90,
            "expected Zipf slope in [0.85, 1.20] and R^2 >= 0.90, got zeta={zeta:.3} r2={r2:.4}"
        );
        assert!(
            !plan.gravity_links().is_empty(),
            "gravity model should add lateral chord connectors"
        );
        assert!(
            plan.gravity_links()
                .iter()
                .all(|l| l.detour_index >= MIN_DETOUR_INDEX)
        );
        let audit = plan.budget_audit();
        assert!(audit.target_villages > 0 && audit.actual_villages > 0);
    }

    #[test]
    fn urban_planning_v8a_v8b_audit() {
        let specs = WorldgenSpecs::load_embedded().expect("embedded specs");
        for seed in [42_u64, 731, 20_261_117, 573_114] {
            let atlas = RegionAtlas::new(seed);
            let plan = UrbanPlanAtlas::build_macro(seed, &atlas, &specs);
            let (zeta, r2) = plan.zipf_fit();
            let audit = plan.budget_audit();
            let chords = plan.gravity_links().len();
            assert!(
                (0.85..=1.20).contains(&zeta) && r2 >= 0.90,
                "seed {seed}: zeta={zeta} r2={r2}"
            );
            assert!(chords > 0, "seed {seed}: expected gravity chords");
            assert!(
                plan.gravity_links()
                    .iter()
                    .all(|l| l.detour_index >= MIN_DETOUR_INDEX)
            );
            let metro = atlas
                .settlements()
                .iter()
                .find(|s| s.kind == SettlementKind::Metro)
                .or_else(|| atlas.settlements().first())
                .expect("settlement");
            let ng = super::super::NonGridTownPlan::build_planned(seed, &atlas, *metro, &[], true);
            let um = ng.urban_metrics.expect("urban_metrics when planned=true");
            println!(
                "V8AB_SEED={seed} zeta={zeta:.3} r2={r2:.4} chords={chords} reg={}/{} town={}/{} vil={}/{} poly={} alley={:.3} H={:.3} res_core={:.3} park400={:.3} corr={:.3} phi={:.3}",
                audit.actual_regional,
                audit.target_regional,
                audit.actual_towns,
                audit.target_towns,
                audit.actual_villages,
                audit.target_villages,
                um.polycentric_nodes,
                um.alley_length_share,
                um.epoch_entropy_bits,
                um.residential_core_share,
                um.park_access_400m_ratio,
                um.choice_retail_corr,
                ng.metrics.boeing_phi,
            );
            assert!(um.polycentric_nodes > 0, "seed {seed}: polycentric_nodes=0");
            assert!(
                um.alley_length_share > 0.0,
                "seed {seed}: alley_length_share=0"
            );
            assert!(
                um.epoch_entropy_bits >= 1.05,
                "seed {seed}: H={:.3}",
                um.epoch_entropy_bits
            );
            assert!(
                um.park_access_400m_ratio >= 0.85,
                "seed {seed}: park400={:.3}",
                um.park_access_400m_ratio
            );
            assert!(
                um.residential_core_share <= 0.72,
                "seed {seed}: res_core={:.3}",
                um.residential_core_share
            );
            assert!(
                um.choice_retail_corr > 0.35,
                "seed {seed}: choice_retail_corr={:.3}",
                um.choice_retail_corr
            );
            assert!(
                ng.metrics.boeing_phi < 0.55,
                "seed {seed}: phi={:.3}",
                ng.metrics.boeing_phi
            );
        }

        // Verify seed 42 regional quotas exceed legacy global 10-per-kind cap & spawn all 3 ThirdPlaces.
        let mut features =
            super::super::WorldFeatures::for_version(super::super::REGION_GENERATOR_VERSION);
        features.venues_v2 = true;
        features.urban_planning_v1 = true;
        let region =
            RegionalWorld::with_features(42, super::super::REGION_GENERATOR_VERSION, features)
                .expect("region seed 42 with urban_planning_v1");
        let mut per_spec: BTreeMap<&str, usize> = BTreeMap::new();
        for v in region.venues_v2() {
            *per_spec.entry(v.spec_id.as_str()).or_insert(0) += 1;
        }
        let max_per_spec = per_spec.values().copied().max().unwrap_or(0);
        println!(
            "V8A_VENUES total={} max_per_spec={} third_places={}",
            region.venues_v2().len(),
            max_per_spec,
            region.third_places().len()
        );
        assert!(
            max_per_spec > 10,
            "expected population-scaled quota > 10, got {max_per_spec}"
        );
        for kind in ThirdPlaceKind::ALL {
            assert!(
                region.first_third_place(kind).is_some(),
                "missing third place {kind:?}"
            );
        }
    }

    #[test]
    fn third_place_sites_populate_restrooms_and_entertainment_fixtures() {
        for kind in ThirdPlaceKind::ALL {
            let site = build_third_place_site(1, kind, Point::new(100, 200));
            assert!(!site.plan.props.is_empty(), "{kind:?} must populate props");
            assert!(!site.fixtures.is_empty(), "{kind:?} must populate fixtures");
            assert!(
                site.plan
                    .room_tiles
                    .iter()
                    .any(|&(_, r)| r == RoomKind::Bath),
                "{kind:?} must carve RoomKind::Bath"
            );
            assert!(
                site.fixtures
                    .iter()
                    .any(|f| f.kind == FixtureKind::Toilet && f.room == RoomKind::Bath),
                "{kind:?} must have accessible Toilet in Bath"
            );
            assert!(
                site.fixtures
                    .iter()
                    .any(|f| f.kind == FixtureKind::Vanity && f.room == RoomKind::Bath),
                "{kind:?} must have accessible Vanity in Bath"
            );
            match kind {
                ThirdPlaceKind::Cafe => {
                    assert!(
                        site.fixtures
                            .iter()
                            .any(|f| f.kind == FixtureKind::CoffeeMachine)
                    );
                    assert!(
                        site.fixtures
                            .iter()
                            .any(|f| f.kind == FixtureKind::BookshopShelf)
                    );
                }
                ThirdPlaceKind::TavernPub => {
                    assert!(
                        site.fixtures
                            .iter()
                            .any(|f| f.kind == FixtureKind::BarCounter)
                    );
                    assert!(
                        site.fixtures
                            .iter()
                            .any(|f| f.kind == FixtureKind::StageSeat)
                    );
                    assert!(
                        site.fixtures
                            .iter()
                            .any(|f| f.kind == FixtureKind::ArcadeCabinet)
                    );
                }
                ThirdPlaceKind::CivicPlaza => {
                    assert!(
                        site.fixtures
                            .iter()
                            .any(|f| f.kind == FixtureKind::StageSeat)
                    );
                    assert!(
                        site.fixtures
                            .iter()
                            .any(|f| f.kind == FixtureKind::BookshopShelf)
                    );
                }
            }
        }
    }

    #[test]
    fn macro_atlas_v8e_audit() {
        use crate::region::{
            LandUse, REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, WaterBodyKind,
        };
        let specs = crate::config::WorldgenSpecs::load_embedded().expect("specs");
        let mut metro_centers = Vec::new();
        for seed in [42_u64, 731, 573_114] {
            let atlas = RegionAtlas::new_macro_v2(seed);
            let plan = UrbanPlanAtlas::build_macro(seed, &atlas, &specs);
            let s = atlas.settlements();
            assert_eq!(s.len(), 420, "seed {seed} expected 420 settlements");
            let metro = s.iter().find(|x| x.kind == SettlementKind::Metro).unwrap();
            metro_centers.push(metro.center);
            let reg_edge = s
                .iter()
                .filter(|x| {
                    x.kind == SettlementKind::Regional
                        && (x.center.x - REGION_MIN_X)
                            .min(REGION_MIN_X + REGION_WIDTH - x.center.x)
                            .min(x.center.y - REGION_MIN_Y)
                            .min(REGION_MIN_Y + REGION_HEIGHT - x.center.y)
                            < 24_000
                })
                .count();
            assert_eq!(reg_edge, 0, "seed {seed}: regional center pinned to border");
            let inland_lakes = atlas
                .inland_water_bodies()
                .iter()
                .filter(|b| b.kind != WaterBodyKind::Wetland)
                .count();
            assert!(
                inland_lakes >= 25,
                "seed {seed}: inland_lakes={inland_lakes}"
            );
            let curved_chords = plan
                .gravity_links()
                .iter()
                .filter(|c| c.polyline().len() > 2)
                .count();
            assert!(
                curved_chords > plan.gravity_links().len() / 2,
                "seed {seed}: expected curved gravity chords, got {curved_chords}/{}",
                plan.gravity_links().len()
            );
            let mut max_e = 0i32;
            let mut wet = 0usize;
            let mut tot = 0usize;
            for gy in 0..75 {
                let wy = REGION_MIN_Y + gy * (REGION_HEIGHT / 75) + 3_000;
                for gx in 0..30 {
                    let wx = REGION_MIN_X + gx * (REGION_WIDTH / 30) + 3_000;
                    let p = Point::new(wx, wy);
                    if let Some(sp) = atlas.sample(p) {
                        max_e = max_e.max(atlas.base_height_cm(p) / 100);
                        if sp.land_use == LandUse::Wetland {
                            wet += 1;
                        }
                        tot += 1;
                    }
                }
            }
            let wet_pct = wet as f64 * 100.0 / tot.max(1) as f64;
            assert!(max_e >= 220, "seed {seed}: max_e={max_e}m < 220m");
            assert!(wet_pct >= 0.8, "seed {seed}: wet_pct={wet_pct:.2}% < 0.8%");
            let ng = super::super::NonGridTownPlan::build_planned(seed, &atlas, *metro, &[], true);
            assert!(
                ng.edges.len() >= 220,
                "seed {seed}: expected continuous Z4 annulus graph, got {} edges",
                ng.edges.len()
            );
        }
        // Genuine cross-seed metro diversity across seeds 42, 731, 573114.
        let spread_01 = f64::from(metro_centers[0].x - metro_centers[1].x)
            .hypot(f64::from(metro_centers[0].y - metro_centers[1].y));
        assert!(
            spread_01 >= 15_000.0,
            "expected varied metro locations across seeds, got {metro_centers:?}"
        );
    }
}
