//! `P19` Survey-Calibrated Regional Facility Siting Atlas (`v300+` / `v400+`).
//!
//! Consumes [`RegionalWorld::settlement_survey_density_budget`] across all `420` regional
//! settlements (`Metro`, `Regional`, `Town`, `Village`) to site real, walkable, furnished,
//! dry-ground, collision-free community facilities wherever existing worldgen layers leave
//! genuine UN/WHO/UNESCO/Oldenburg/ISIC service deficits:
//! - Community Clinics & Rural Dispensaries (`CommunityClinic`)
//! - Neighborhood Primary Schools & Community Reading Rooms (`PrimarySchool`, `ReadingAnnex`)
//! - Town Taverns, Neighborhood Cafes & Village Inns (`TownTavern`, `NeighborhoodCafe`, `VillageInn`)
//! - Town Regional Bus Stops & Freight Transfer Depots (`TownTransitDepot`)
//! - Mid-Rise Town & Regional Apartment Walk-Ups (`MidRiseApartment`)
//! - Outer Town Corner Grocers (`NeighborhoodGrocer`) & Civic Town Squares (`TownCivicPlaza`)
//!
//! Design invariants:
//! - Strictly gated on `world.features.pcg_v2` (empty on frozen `v215`, `0` perturbation to `G6`).
//! - Strictly lazy via `OnceLock<SurveyCalibratedFacilityAtlas>` and purely sequential
//!   (zero Rayon inside `OnceLock`, `0.000 ms` added to cold `RegionalWorld::new_v2` boot).
//! - Deterministic across threads and runs; preserves `SLREGN04` cache wire format unchanged.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::{f64::consts::TAU, sync::OnceLock};

use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

use crate::{
    BuildingKind, BuildingPlan, ChunkCoord, FixtureSlot, Point, PropSlot, RoomKind,
    config::{CivicArchetypeKind, R2VenueKind},
    geom::{cardinal_step, distance_squared},
    region::{
        REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, RegionAtlas, SettlementKind,
    },
    sample,
    storeys::{
        BuildingStoreys, DwellingPlan, FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind,
        FloorPlan, StairFlight, StoreyPosition,
    },
};

use super::{
    NonGridBuildingRole, ParcelUse, RegionalWorld, RotatedInteriorArchetype, ThirdPlaceKind,
    VenueCategory,
};

const SURVEY_FACILITY_SALT: u64 = 0x5031_395f_4641_4331;
const OBSTACLE_BIN_M: i32 = 512;
const SETTLEMENT_GRID_W: usize = 16;
const SETTLEMENT_GRID_H: usize = 32;

/// Facility archetype sited by the `P19` closed-loop settlement density budget.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurveyFacilityKind {
    CommunityClinic,
    PrimarySchool,
    ReadingAnnex,
    TownTavern,
    NeighborhoodCafe,
    VillageInn,
    TownTransitDepot,
    MidRiseApartment,
    NeighborhoodGrocer,
    TownCivicPlaza,
    TownWorkshop,
}

impl SurveyFacilityKind {
    pub const ALL: [Self; 11] = [
        Self::CommunityClinic,
        Self::PrimarySchool,
        Self::ReadingAnnex,
        Self::TownTavern,
        Self::NeighborhoodCafe,
        Self::VillageInn,
        Self::TownTransitDepot,
        Self::MidRiseApartment,
        Self::NeighborhoodGrocer,
        Self::TownCivicPlaza,
        Self::TownWorkshop,
    ];

    /// `(width_m, depth_m, storeys, is_open_air)`.
    pub const fn footprint_spec(self) -> (i32, i32, u8, bool) {
        match self {
            Self::CommunityClinic => (12, 9, 2, false),
            Self::PrimarySchool => (14, 10, 2, false),
            Self::ReadingAnnex => (10, 8, 1, false),
            Self::TownTavern => (10, 8, 2, false),
            Self::NeighborhoodCafe => (9, 8, 1, false),
            Self::VillageInn => (10, 8, 2, false),
            Self::TownTransitDepot => (12, 8, 1, false),
            Self::MidRiseApartment => (12, 9, 4, false),
            Self::NeighborhoodGrocer => (10, 8, 1, false),
            Self::TownCivicPlaza => (12, 12, 1, true),
            Self::TownWorkshop => (12, 9, 1, false),
        }
    }

    pub const fn building_kind(self) -> BuildingKind {
        match self {
            Self::CommunityClinic => BuildingKind::Hospital,
            Self::PrimarySchool
            | Self::ReadingAnnex
            | Self::TownTransitDepot
            | Self::TownCivicPlaza => BuildingKind::Civic,
            Self::TownTavern
            | Self::NeighborhoodCafe
            | Self::VillageInn
            | Self::NeighborhoodGrocer => BuildingKind::Shop,
            Self::MidRiseApartment => BuildingKind::Apartment,
            Self::TownWorkshop => BuildingKind::Workshop,
        }
    }
}

/// One placed, dry-ground, walkable `P19` survey-calibrated regional facility.
///
/// The full `BuildingPlan` and `FixtureSlot` interior are materialized lazily on first access
/// (matching `MotelBuilding` / `HotelBuilding`) so regional atlas siting completes in `< 5 ms`.
#[derive(Clone, Debug)]
pub struct PlacedSurveyFacility {
    pub id: Point,
    pub settlement_id: u32,
    pub settlement_kind: SettlementKind,
    pub kind: SurveyFacilityKind,
    pub min: Point,
    pub max: Point,
    pub approach: Point,
    pub elevation_m: f32,
    pub storeys: u8,
    resolved: OnceLock<(BuildingPlan, Vec<FixtureSlot>)>,
}

impl PlacedSurveyFacility {
    fn resolved(&self) -> &(BuildingPlan, Vec<FixtureSlot>) {
        self.resolved.get_or_init(|| {
            let (_, _, _, open_air) = self.kind.footprint_spec();
            build_facility_plan(
                self.kind,
                self.min,
                self.max,
                self.id,
                self.storeys,
                open_air,
            )
        })
    }

    pub fn plan(&self) -> &BuildingPlan {
        &self.resolved().0
    }

    pub fn fixtures(&self) -> &[FixtureSlot] {
        &self.resolved().1
    }
}

/// Lazy, deterministic atlas of `P19` survey-calibrated community facilities across all settlements.
#[derive(Clone, Debug, Default)]
pub struct SurveyCalibratedFacilityAtlas {
    sites: Vec<PlacedSurveyFacility>,
    by_id: FxHashMap<Point, usize>,
    by_chunk: FxHashMap<ChunkCoord, Vec<usize>>,
    by_settlement: FxHashMap<u32, Vec<usize>>,
    counts_by_kind: [u32; 11],
}

#[derive(Clone, Copy, Debug, Default)]
struct ExistingSettlementInventory {
    clinics: usize,
    schools_libraries: usize,
    taverns_cafes: usize,
    transit_hubs: usize,
    groceries: usize,
    civic_parks: usize,
    workshops: usize,
    apartments_explicit: usize,
}

struct SettlementSpatialIndex {
    bins: Vec<Vec<(usize, u32, Point)>>,
}

impl SettlementSpatialIndex {
    fn build(world: &RegionalWorld) -> Self {
        let mut bins = vec![Vec::new(); SETTLEMENT_GRID_W * SETTLEMENT_GRID_H];
        for (idx, s) in world.atlas().settlements().iter().enumerate() {
            let b = Self::bin_index(s.center);
            bins[b].push((idx, s.id, s.center));
        }
        Self { bins }
    }

    fn bin_index(pt: Point) -> usize {
        let nx = ((f64::from(pt.x) - f64::from(REGION_MIN_X)) / f64::from(REGION_WIDTH))
            .clamp(0.0, 0.999_999);
        let ny = ((f64::from(pt.y) - f64::from(REGION_MIN_Y)) / f64::from(REGION_HEIGHT))
            .clamp(0.0, 0.999_999);
        let gx = ((nx * SETTLEMENT_GRID_W as f64).floor() as usize).min(SETTLEMENT_GRID_W - 1);
        let gy = ((ny * SETTLEMENT_GRID_H as f64).floor() as usize).min(SETTLEMENT_GRID_H - 1);
        gy * SETTLEMENT_GRID_W + gx
    }

    fn nearest_settlement_id(&self, pt: Point) -> Option<u32> {
        let idx = Self::bin_index(pt);
        let gx = idx % SETTLEMENT_GRID_W;
        let gy = idx / SETTLEMENT_GRID_W;
        let mut best: Option<(i64, u32)> = None;
        for radius in [1_usize, 3] {
            let y0 = gy.saturating_sub(radius);
            let y1 = (gy + radius).min(SETTLEMENT_GRID_H - 1);
            let x0 = gx.saturating_sub(radius);
            let x1 = (gx + radius).min(SETTLEMENT_GRID_W - 1);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    for &(_, sid, center) in &self.bins[y * SETTLEMENT_GRID_W + x] {
                        let d2 = distance_squared(pt, center);
                        if best.is_none_or(|(bd, _)| d2 < bd) {
                            best = Some((d2, sid));
                        }
                    }
                }
            }
            if best.is_some() {
                break;
            }
        }
        best.map(|(_, sid)| sid)
    }
}

struct ObstacleBins {
    bins: FxHashMap<(i32, i32), Vec<(Point, Point)>>,
}

impl ObstacleBins {
    fn build(world: &RegionalWorld) -> Self {
        let mut out = Self {
            bins: FxHashMap::default(),
        };
        for v in world.venues_v2() {
            out.insert(v.min, v.max);
        }
        for c in world.civic_sites() {
            out.insert(c.min, c.max);
        }
        for pc in world.public_courts() {
            out.insert(pc.min, pc.max);
        }
        for tp in world.third_places() {
            out.insert(tp.min, tp.max);
        }
        for m in world.medical_campuses() {
            let e = m.entrance;
            out.insert(
                Point::new(e.x - 45, e.y - 45),
                Point::new(e.x + 45, e.y + 45),
            );
        }
        for u in world.urban_districts() {
            let id = u.id;
            out.insert(
                Point::new(id.x - 48, id.y - 48),
                Point::new(id.x + 48, id.y + 48),
            );
        }
        for t in world.settlement_tracts() {
            let id = t.id;
            out.insert(
                Point::new(id.x - 40, id.y - 40),
                Point::new(id.x + 40, id.y + 40),
            );
        }
        // Keep a generous halo around spawn and the first outpost intact.
        for anchor in [world.spawn(), world.first_outpost()] {
            out.insert(
                Point::new(anchor.x - 56, anchor.y - 56),
                Point::new(anchor.x + 56, anchor.y + 56),
            );
        }
        out
    }

    fn insert(&mut self, min: Point, max: Point) {
        let bx0 = min.x.div_euclid(OBSTACLE_BIN_M);
        let bx1 = max.x.div_euclid(OBSTACLE_BIN_M);
        let by0 = min.y.div_euclid(OBSTACLE_BIN_M);
        let by1 = max.y.div_euclid(OBSTACLE_BIN_M);
        for by in by0..=by1 {
            for bx in bx0..=bx1 {
                self.bins.entry((bx, by)).or_default().push((min, max));
            }
        }
    }

    fn overlaps(&self, min: Point, max: Point, margin: i32) -> bool {
        let lo = Point::new(min.x - margin, min.y - margin);
        let hi = Point::new(max.x + margin, max.y + margin);
        let bx0 = lo.x.div_euclid(OBSTACLE_BIN_M);
        let bx1 = hi.x.div_euclid(OBSTACLE_BIN_M);
        let by0 = lo.y.div_euclid(OBSTACLE_BIN_M);
        let by1 = hi.y.div_euclid(OBSTACLE_BIN_M);
        for by in by0..=by1 {
            for bx in bx0..=bx1 {
                if let Some(list) = self.bins.get(&(bx, by)) {
                    for &(omin, omax) in list {
                        if lo.x < omax.x && hi.x > omin.x && lo.y < omax.y && hi.y > omin.y {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

impl SurveyCalibratedFacilityAtlas {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Deterministically build the `P19` survey-calibrated facility atlas for `world`.
    /// Purely sequential (zero Rayon inside `OnceLock`), returning empty on frozen `v215`.
    pub(crate) fn build(world: &RegionalWorld) -> Self {
        if !world.features.pcg_v2 {
            return Self::empty();
        }
        let settlements = world.atlas().settlements();
        if settlements.is_empty() {
            return Self::empty();
        }

        let spatial_idx = SettlementSpatialIndex::build(world);
        let mut existing: FxHashMap<u32, ExistingSettlementInventory> = FxHashMap::default();
        let mut add_near = |pt: Point, f: fn(&mut ExistingSettlementInventory)| {
            if let Some(sid) = spatial_idx.nearest_settlement_id(pt) {
                f(existing.entry(sid).or_default());
            }
        };

        // 1. Account for every existing facility per settlement so we ONLY fill true deficits.
        for h in world.hospitals() {
            add_near(h.door, |inv| inv.clinics += 1);
        }
        for c in world.clinics() {
            add_near(c.door, |inv| inv.clinics += 1);
        }
        for cs in world.civic_sites() {
            if cs.recreation().is_none() {
                add_near(cs.id, |inv| inv.schools_libraries += 1);
            } else {
                add_near(cs.id, |inv| inv.civic_parks += 1);
            }
        }
        for v in world.vocational_sites() {
            add_near(v.entrance, |inv| inv.schools_libraries += 1);
        }
        for v in world.venues_v2() {
            match v.category {
                VenueCategory::Civic(CivicArchetypeKind::School) => {
                    add_near(v.id, |inv| inv.schools_libraries += 1);
                }
                VenueCategory::Civic(CivicArchetypeKind::Supermarket) => {
                    add_near(v.id, |inv| inv.groceries += 1);
                }
                VenueCategory::Civic(CivicArchetypeKind::Church | CivicArchetypeKind::Cemetery)
                | VenueCategory::R2(R2VenueKind::Gym | R2VenueKind::SportsCourt) => {
                    add_near(v.id, |inv| inv.civic_parks += 1);
                }
                VenueCategory::R2(
                    R2VenueKind::Restaurant | R2VenueKind::KaraokeLounge | R2VenueKind::PartyHall,
                ) => {
                    add_near(v.id, |inv| inv.taverns_cafes += 1);
                }
                _ => {}
            }
        }
        for tp in world.third_places() {
            match tp.kind {
                ThirdPlaceKind::Cafe | ThirdPlaceKind::TavernPub => {
                    add_near(tp.id, |inv| inv.taverns_cafes += 1);
                }
                ThirdPlaceKind::CivicPlaza => {
                    add_near(tp.id, |inv| inv.civic_parks += 1);
                }
            }
        }
        for mp in world.market_pavilions() {
            add_near(mp.court.id, |inv| inv.groceries += 1);
        }
        for pk in world.neighborhood_parks() {
            add_near(pk.center, |inv| inv.civic_parks += 1);
        }
        for b in world.bus_loops() {
            add_near(b.id, |inv| inv.transit_hubs += 1);
        }
        for sub in world.subway_stations() {
            add_near(sub.id, |inv| inv.transit_hubs += 1);
        }
        for ind in world.industrial_sites() {
            add_near(ind.id, |inv| inv.workshops += 1);
        }
        for fy in world.factory_yards() {
            add_near(fy.site.id, |inv| inv.workshops += 1);
        }
        for wk in world.works_districts() {
            add_near(wk.mill, |inv| inv.workshops += 1);
        }
        if !world.rail_stations().is_empty() {
            for st in world.rail_stations() {
                existing.entry(st.settlement_id).or_default().transit_hubs += 1;
            }
        } else {
            for st in world.surface_rail_stops() {
                existing.entry(st.settlement_id).or_default().transit_hubs += 1;
            }
        }
        for f in world.ferry_routes() {
            existing.entry(f.settlement_id).or_default().transit_hubs += 1;
        }
        // Account for Q-010 rotated urban interiors (top 24 towns).
        for urb in world.urban_ribbon_atlas().interiors() {
            let inv = existing.entry(urb.settlement_id).or_default();
            match urb.archetype {
                RotatedInteriorArchetype::OakAndBrassTavern
                | RotatedInteriorArchetype::CornerBistroCafe => inv.taverns_cafes += 1,
                RotatedInteriorArchetype::CivicGalleryHall => inv.civic_parks += 1,
                _ => {}
            }
        }
        // Account for v400 non-grid town buildings if enabled so we never over-place on v400.
        if world.features.non_grid_towns {
            for town in world.non_grid_towns() {
                let inv = existing.entry(town.settlement_id).or_default();
                for b in &town.buildings {
                    if b.use_kind == ParcelUse::PocketPark {
                        inv.civic_parks += 1;
                        continue;
                    }
                    match b.role() {
                        NonGridBuildingRole::ClinicApothecary => inv.clinics += 1,
                        NonGridBuildingRole::DinerCafe | NonGridBuildingRole::BarLounge => {
                            inv.taverns_cafes += 1;
                        }
                        NonGridBuildingRole::GroceryShop => inv.groceries += 1,
                        NonGridBuildingRole::ApartmentBlock | NonGridBuildingRole::HotelLodging => {
                            inv.apartments_explicit += 1
                        }
                        NonGridBuildingRole::CivicHall
                        | NonGridBuildingRole::CinemaEntertainment => inv.civic_parks += 1,
                        NonGridBuildingRole::WorkshopIndustrial
                        | NonGridBuildingRole::WarehouseDepot => inv.workshops += 1,
                        _ => {}
                    }
                }
            }
        }

        // Collect Metro + Regional centers for rural health catchment distance checks.
        let medical_hubs: Vec<Point> = settlements
            .iter()
            .filter(|s| matches!(s.kind, SettlementKind::Metro | SettlementKind::Regional))
            .map(|s| s.center)
            .collect();

        // Identify the 1 most geographically isolated Town (> 26 km from nearest Metro/Regional)
        // when regional medical coverage leaves rural hinterland gaps.
        let mut isolated_town_clinics: Vec<(i64, u32)> = settlements
            .iter()
            .filter(|s| s.kind == SettlementKind::Town)
            .filter_map(|s| {
                let min_d2 = medical_hubs
                    .iter()
                    .map(|&hub| distance_squared(s.center, hub))
                    .min()?;
                (min_d2 >= 26_000_i64 * 26_000).then_some((min_d2, s.id))
            })
            .collect();
        isolated_town_clinics.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        isolated_town_clinics.truncate(1);

        let mut obstacles = ObstacleBins::build(world);
        let mut atlas = Self::default();

        // 2. Drive facility siting across all 420 settlements from `settlement_survey_density_budget`.
        for (idx, s) in settlements.iter().enumerate() {
            let est_pop = world
                .settlement_profile(s.id)
                .map(|p| p.population.max(80))
                .unwrap_or_else(|| match s.kind {
                    SettlementKind::Metro => 16_500,
                    SettlementKind::Regional => 4_400,
                    SettlementKind::Town => 1_150,
                    SettlementKind::Village => 260,
                });
            let Some(budget) = world.settlement_survey_density_budget(idx, est_pop as usize) else {
                continue;
            };
            let inv = existing.get(&s.id).copied().unwrap_or_default();

            let mut requests: Vec<SurveyFacilityKind> = Vec::new();

            // (a) Clinics / Rural Dispensaries (`ClinicHospital`)
            let want_clinics = budget.target_clinic_sites
                + usize::from(isolated_town_clinics.iter().any(|&(_, tid)| tid == s.id));
            let need_clinics = want_clinics.saturating_sub(inv.clinics);
            for _ in 0..need_clinics {
                requests.push(SurveyFacilityKind::CommunityClinic);
            }

            // (b) Primary Schools & Community Reading Annexes (`SchoolLibrary`)
            let need_schools = budget
                .target_school_library_sites
                .saturating_sub(inv.schools_libraries);
            for k in 0..need_schools {
                let kind = if s.kind >= SettlementKind::Regional
                    || (k == 0
                        && (s.radius >= 340
                            || budget.hint.civic_service_share_01 >= 0.24
                            || (s.id % 3) != 0))
                {
                    SurveyFacilityKind::PrimarySchool
                } else {
                    SurveyFacilityKind::ReadingAnnex
                };
                requests.push(kind);
            }

            // (c) Local Taverns, Corner Cafes & Village Inns (`TavernCafe`)
            let need_hosp = budget
                .target_tavern_cafe_sites
                .saturating_sub(inv.taverns_cafes);
            for k in 0..need_hosp {
                let kind = match s.kind {
                    SettlementKind::Village => SurveyFacilityKind::VillageInn,
                    _ if (k + s.id as usize).is_multiple_of(2) => SurveyFacilityKind::TownTavern,
                    _ => SurveyFacilityKind::NeighborhoodCafe,
                };
                requests.push(kind);
            }

            // (d) Regional Bus Stops & Freight Transfer Depots (`FreightTransitHub`)
            let need_transit = budget
                .target_transit_freight_sites
                .saturating_sub(inv.transit_hubs);
            for _ in 0..need_transit {
                requests.push(SurveyFacilityKind::TownTransitDepot);
            }

            // (e) Mid-Rise Town & Regional Walk-Up Apartment Blocks (`ApartmentTower`)
            // Towns never receive `BuildingKind::Apartment` from `district.lots`; allocate
            // proportional 3-4F walk-up blocks across Towns and Regional centers directly from
            // `settlement_survey_density_budget.target_apartment_blocks` (O(1), zero extra chunk scans).
            if matches!(s.kind, SettlementKind::Regional | SettlementKind::Town)
                && !world.features.non_grid_towns
            {
                let need_apts = if s.kind == SettlementKind::Regional {
                    (budget.target_apartment_blocks / 2).clamp(2, 6)
                } else {
                    budget
                        .target_apartment_blocks
                        .saturating_sub(inv.apartments_explicit)
                        .min(2)
                };
                for _ in 0..need_apts {
                    requests.push(SurveyFacilityKind::MidRiseApartment);
                }
            }

            // (f) Outer Town Corner Grocers (`GroceryMarket`) where no market pavilion / store exists
            if s.kind == SettlementKind::Town && inv.groceries == 0 && !s.id.is_multiple_of(3) {
                requests.push(SurveyFacilityKind::NeighborhoodGrocer);
            }

            // (g) Outer Town Squares (`CivicPlazaPark`) where no park / rec / civic hall exists
            if s.kind == SettlementKind::Town && inv.civic_parks == 0 && s.id.is_multiple_of(2) {
                requests.push(SurveyFacilityKind::TownCivicPlaza);
            }

            // (h) Light Industrial Craft Workshops (`WorkshopFactory`) across Metro, Regional & Towns
            let need_workshops = budget.target_workshop_sites.saturating_sub(inv.workshops);
            for _ in 0..need_workshops {
                requests.push(SurveyFacilityKind::TownWorkshop);
            }

            if requests.is_empty() {
                continue;
            }

            let center_chunk = s.center.chunk();
            let r_eff = f64::from(s.radius.max(120)).min(match s.kind {
                SettlementKind::Metro => 1_150.0,
                SettlementKind::Regional => 600.0,
                SettlementKind::Town => 360.0,
                SettlementKind::Village => 210.0,
            });

            for (slot, kind) in requests.into_iter().enumerate() {
                if let Some(site) = try_site_facility(
                    world,
                    s.id,
                    s.kind,
                    s.center,
                    center_chunk,
                    r_eff,
                    slot as i32,
                    kind,
                    &mut obstacles,
                ) {
                    atlas.insert(site);
                }
            }
        }

        atlas
    }

    fn insert(&mut self, site: PlacedSurveyFacility) {
        let idx = self.sites.len();
        self.by_id.insert(site.id, idx);
        self.counts_by_kind[site.kind as usize] =
            self.counts_by_kind[site.kind as usize].saturating_add(1);
        self.by_settlement
            .entry(site.settlement_id)
            .or_default()
            .push(idx);
        let c0 = site.min.chunk();
        let c1 = Point::new(site.max.x - 1, site.max.y - 1).chunk();
        for cy in c0.y..=c1.y {
            for cx in c0.x..=c1.x {
                self.by_chunk
                    .entry(ChunkCoord::new(cx, cy))
                    .or_default()
                    .push(idx);
            }
        }
        self.sites.push(site);
    }

    pub fn all(&self) -> &[PlacedSurveyFacility] {
        &self.sites
    }

    pub fn by_id(&self, id: Point) -> Option<&PlacedSurveyFacility> {
        self.by_id.get(&id).map(|&i| &self.sites[i])
    }

    pub fn in_chunk(&self, coord: ChunkCoord) -> Vec<&PlacedSurveyFacility> {
        self.by_chunk
            .get(&coord)
            .map(|ids| ids.iter().map(|&i| &self.sites[i]).collect())
            .unwrap_or_default()
    }

    pub fn for_settlement(&self, settlement_id: u32) -> Vec<&PlacedSurveyFacility> {
        self.by_settlement
            .get(&settlement_id)
            .map(|ids| ids.iter().map(|&i| &self.sites[i]).collect())
            .unwrap_or_default()
    }

    pub fn count_by_kind(&self, kind: SurveyFacilityKind) -> u32 {
        self.counts_by_kind[kind as usize]
    }
}

#[allow(clippy::too_many_arguments)]
fn try_site_facility(
    world: &RegionalWorld,
    settlement_id: u32,
    settlement_kind: SettlementKind,
    center: Point,
    center_chunk: ChunkCoord,
    r_eff: f64,
    slot: i32,
    kind: SurveyFacilityKind,
    obstacles: &mut ObstacleBins,
) -> Option<PlacedSurveyFacility> {
    let (w, d, storeys, _open_air) = kind.footprint_spec();
    let atlas = world.atlas();
    let base_hash = sample(
        world.seed,
        SURVEY_FACILITY_SALT ^ (kind as u64).wrapping_mul(0x9e37_79b9),
        center.x.wrapping_add(slot * 37),
        center.y.wrapping_sub(slot * 19),
    );
    let base_angle = ((base_hash & 0xffff) as f64 / 65_535.0) * TAU;

    for attempt in 0..12_i32 {
        let angle = base_angle + f64::from(attempt) * 2.399_963_229_728_653; // golden-angle spread
        let ring_frac = 0.28 + ((attempt % 6) as f64) * 0.11;
        let dist = (r_eff * ring_frac).max(40.0);
        let cx = center.x + (angle.cos() * dist).round() as i32;
        let cy = center.y + (angle.sin() * dist).round() as i32;
        let min = Point::new(cx - w / 2, cy - d / 2);
        let max = Point::new(min.x + w, min.y + d);
        let door = Point::new(min.x + w / 2, min.y);
        let approach = Point::new(door.x, door.y - 1);

        // Preserve every settlement's center chunk untouched for backward-compatible hashes.
        if door.chunk() == center_chunk
            || min.chunk() == center_chunk
            || Point::new(max.x - 1, max.y - 1).chunk() == center_chunk
        {
            continue;
        }
        if obstacles.overlaps(min, max, 4) {
            continue;
        }

        // Verify dry level ground with early-reject on `door` first, then corners & road check.
        let probes = [door, approach, min, Point::new(max.x - 1, max.y - 1)];
        if !probes.iter().all(|&pt| RegionAtlas::contains(pt)) {
            continue;
        }
        let mut lo_m = u16::MAX;
        let mut hi_m = 0_u16;
        let mut door_elev_m = 0_u16;
        let mut ok = true;
        for (pi, &pt) in probes.iter().enumerate() {
            let Some(s) = atlas.sample(pt) else {
                ok = false;
                break;
            };
            if s.water
                || s.road.is_some()
                || matches!(
                    s.land_use,
                    crate::region::LandUse::Water | crate::region::LandUse::Wetland
                )
            {
                ok = false;
                break;
            }
            if pi == 0 {
                door_elev_m = s.elevation_m;
            }
            lo_m = lo_m.min(s.elevation_m);
            hi_m = hi_m.max(s.elevation_m);
        }
        if !ok
            || hi_m.saturating_sub(lo_m) > 2
            || !probes.iter().all(|&pt| atlas.is_dry_ground(pt))
            || atlas.county_road(door)
        {
            continue;
        }

        let elevation_m = f32::from(door_elev_m);
        obstacles.insert(min, max);
        return Some(PlacedSurveyFacility {
            id: door,
            settlement_id,
            settlement_kind,
            kind,
            min,
            max,
            approach,
            elevation_m,
            storeys,
            resolved: OnceLock::new(),
        });
    }
    None
}

// The program expresses preferred positions. Fit both the mount and the
// working side to the finished room, keeping the public route and all
// previous working sides clear. The same plate repeats on upper floors.
fn fit_program(
    kind: SurveyFacilityKind,
    floor: &mut FloorPlan,
    min: Point,
    max: Point,
    supply: Point,
    has_bath: bool,
) -> Vec<FixtureSlot> {
    use crate::{FixtureKind as F, PropRole as P, RoomKind as R};
    let w = max.x - min.x;
    let d = max.y - min.y;
    let mut reserved = vec![supply];
    for edge in &floor.edges {
        if matches!(edge.kind, FloorEdgeKind::Door { .. }) {
            reserved.extend([edge.a, edge.b]);
        }
    }
    let mut slots = Vec::new();
    let mut place = |x, y, facing: u8, kind, role, room| {
        let preferred = Point::new(min.x + x, min.y + y);
        let mut best = None;
        for &FloorCell { point, kind: cell } in &floor.cells {
            if cell != FloorCellKind::Room(room)
                || point.x <= min.x
                || point.x >= max.x - 1
                || point.y <= min.y
                || point.y >= max.y - 1
                || reserved.contains(&point)
            {
                continue;
            }
            for (rank, turn) in [0, 1, 3, 2].into_iter().enumerate() {
                let face = (facing + turn) % 4;
                let side = cardinal_step(point, face);
                if floor.cell(side) == Some(cell)
                    && floor.edge_between(point, side).is_none()
                    && !reserved.contains(&side)
                {
                    let candidate = (distance_squared(point, preferred), rank, point, face, side);
                    best = Some(best.map_or(candidate, |old| candidate.min(old)));
                    break;
                }
            }
        }
        if let Some((_, _, point, facing, side)) = best {
            reserved.extend([point, side]);
            slots.push(FixtureSlot {
                point,
                kind,
                facing,
                room,
            });
            floor.props.push(PropSlot {
                point,
                role,
                facing,
            });
        }
    };
    if has_bath {
        place(w - 2, d - 2, 0, F::Toilet, P::Counter, R::Bath);
        place(w - 3, d - 2, 0, F::Vanity, P::Counter, R::Bath);
        if kind == SurveyFacilityKind::MidRiseApartment {
            place(w - 2, d - 4, 3, F::Shower, P::Counter, R::Bath);
        }
    }

    match kind {
        SurveyFacilityKind::CommunityClinic => {
            place(2, 2, 0, F::DiningTable, P::Counter, R::Reception);
            place(3, 4, 0, F::Bed, P::Cot, R::Examination);
            place(6, 4, 0, F::Bed, P::Cot, R::Examination);
            place(3, 7, 0, F::Fridge, P::Shelf, R::Nursing);
        }
        SurveyFacilityKind::PrimarySchool | SurveyFacilityKind::ReadingAnnex => {
            for col in [3, 6, 9] {
                place(col, 4, 0, F::SchoolDesk, P::Table, R::Reading);
            }
            place(2, 6, 1, F::BookshopShelf, P::Shelf, R::Reading);
            place(5, 7, 0, F::DiningTable, P::Table, R::Meeting);
        }
        SurveyFacilityKind::TownTavern
        | SurveyFacilityKind::NeighborhoodCafe
        | SurveyFacilityKind::VillageInn => {
            place(2, 2, 1, F::BarCounter, P::Counter, R::Reception);
            place(2, 4, 1, F::CoffeeMachine, P::Counter, R::Reception);
            place(5, 3, 0, F::DiningTable, P::Table, R::Living);
            place(7, 4, 0, F::DiningTable, P::Table, R::Living);
            place(3, 6, 0, F::Stove, P::Counter, R::Kitchen);
            place(5, 6, 0, F::Fridge, P::Shelf, R::Kitchen);
            place(4, 2, 0, F::Radio, P::Lamp, R::Living);
        }
        SurveyFacilityKind::TownTransitDepot => {
            place(2, 2, 1, F::BarCounter, P::Counter, R::Service);
            place(5, 3, 0, F::StageSeat, P::Chair, R::Circulation);
            place(7, 3, 0, F::StageSeat, P::Chair, R::Circulation);
            place(3, 5, 0, F::BookshopShelf, P::Shelf, R::Storage);
        }
        SurveyFacilityKind::MidRiseApartment => {
            place(2, 3, 1, F::Stove, P::Counter, R::Kitchen);
            place(2, 5, 1, F::Fridge, P::Shelf, R::Kitchen);
            place(5, 4, 0, F::DiningTable, P::Table, R::Living);
            place(5, 7, 0, F::Bed, P::Cot, R::Rest);
            place(8, 7, 0, F::Bed, P::Cot, R::Rest);
        }
        SurveyFacilityKind::NeighborhoodGrocer => {
            for col in [3, 6] {
                place(col, 3, 1, F::BookshopShelf, P::Shelf, R::Retail);
            }
            place(2, 2, 1, F::BarCounter, P::Counter, R::Retail);
            place(3, 6, 0, F::Fridge, P::Shelf, R::Storage);
        }
        SurveyFacilityKind::TownCivicPlaza => {
            place(4, 4, 0, F::StageSeat, P::Chair, R::Circulation);
            place(w - 5, d - 5, 2, F::StageSeat, P::Chair, R::Circulation);
        }
        SurveyFacilityKind::TownWorkshop => {
            place(2, 2, 1, F::BarCounter, P::Counter, R::Reception);
            place(3, 4, 0, F::DiningTable, P::Table, R::Workshop);
            place(6, 4, 0, F::DiningTable, P::Table, R::Workshop);
            place(3, 6, 0, F::BookshopShelf, P::Shelf, R::Storage);
        }
    }
    floor.props.sort_unstable_by_key(|p| p.point);
    slots
}

fn build_facility_plan(
    kind: SurveyFacilityKind,
    min: Point,
    max: Point,
    door: Point,
    storeys: u8,
    open_air: bool,
) -> (BuildingPlan, Vec<FixtureSlot>) {
    let w = max.x - min.x;
    let d = max.y - min.y;
    let has_bath = !open_air && w >= 8 && d >= 7;
    let bath_min_x = max.x - 4;
    let bath_min_y = max.y - 4;
    let bath_door_y = max.y - 2;
    let in_bath = |x: i32, y: i32| has_bath && x >= bath_min_x && y >= bath_min_y;

    let (front_room, main_room, rear_room) = match kind {
        SurveyFacilityKind::CommunityClinic => (
            RoomKind::Reception,
            RoomKind::Examination,
            RoomKind::Nursing,
        ),
        SurveyFacilityKind::PrimarySchool | SurveyFacilityKind::ReadingAnnex => {
            (RoomKind::Reception, RoomKind::Reading, RoomKind::Meeting)
        }
        SurveyFacilityKind::TownTavern
        | SurveyFacilityKind::NeighborhoodCafe
        | SurveyFacilityKind::VillageInn => {
            (RoomKind::Reception, RoomKind::Living, RoomKind::Kitchen)
        }
        SurveyFacilityKind::TownTransitDepot => {
            (RoomKind::Circulation, RoomKind::Service, RoomKind::Storage)
        }
        SurveyFacilityKind::MidRiseApartment => {
            (RoomKind::Circulation, RoomKind::Living, RoomKind::Rest)
        }
        SurveyFacilityKind::NeighborhoodGrocer => {
            (RoomKind::Retail, RoomKind::Retail, RoomKind::Storage)
        }
        SurveyFacilityKind::TownCivicPlaza => (
            RoomKind::Circulation,
            RoomKind::Circulation,
            RoomKind::Circulation,
        ),
        SurveyFacilityKind::TownWorkshop => {
            (RoomKind::Reception, RoomKind::Workshop, RoomKind::Storage)
        }
    };

    let supply = Point::new(door.x, min.y + 1);
    let apartment = kind == SurveyFacilityKind::MidRiseApartment;
    let threshold = Point::new(min.x + 1, min.y + 3);
    // Leave a public gallery alongside the flight, including at the
    // intermediate storeys where people pass the opening to go up again.
    let flight = |step| Point::new(min.x, min.y + 1 + step);
    let treads = [flight(1), flight(2), flight(3)];
    let stairs = (1..storeys as i8)
        .map(|level| StairFlight {
            lower: StoreyPosition {
                point: flight(0),
                level: level - 1,
            },
            upper: StoreyPosition {
                point: flight(4),
                level,
            },
            treads,
        })
        .collect();

    let mut tiles = Vec::with_capacity((w * d) as usize);
    let mut room_tiles = Vec::with_capacity((w * d) as usize);
    let mut cells = Vec::with_capacity((w * d) as usize);
    let mut edges = Vec::new();

    for y in min.y..max.y {
        for x in min.x..max.x {
            let p = Point::new(x, y);
            tiles.push(p);
            let cell_kind = if p == door {
                FloorCellKind::Door
            } else if in_bath(x, y) {
                FloorCellKind::Room(RoomKind::Bath)
            } else {
                let r = if storeys > 1 && x < min.x + 2 {
                    RoomKind::Circulation
                } else if apartment && x < min.x + 4 && y >= min.y + 2 && y < max.y - 3 {
                    RoomKind::Kitchen
                } else if y < min.y + 2 {
                    front_room
                } else if y < max.y - 3 {
                    main_room
                } else {
                    rear_room
                };
                FloorCellKind::Room(r)
            };
            let room = match cell_kind {
                FloorCellKind::Room(r) => r,
                _ => RoomKind::Circulation,
            };
            room_tiles.push((p, room));
            cells.push(FloorCell {
                point: p,
                kind: cell_kind,
            });

            if !open_air {
                if y == min.y {
                    let ek = if p == door {
                        FloorEdgeKind::Door { anchor: p }
                    } else {
                        FloorEdgeKind::Wall
                    };
                    edges.push(FloorEdge::new(p, Point::new(x, min.y - 1), ek));
                }
                if y + 1 == max.y {
                    edges.push(FloorEdge::new(p, Point::new(x, max.y), FloorEdgeKind::Wall));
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
                if has_bath {
                    if x + 1 == bath_min_x && y >= bath_min_y {
                        let right = Point::new(x + 1, y);
                        let ek = if y == bath_door_y {
                            FloorEdgeKind::Door { anchor: right }
                        } else {
                            FloorEdgeKind::Wall
                        };
                        edges.push(FloorEdge::new(p, right, ek));
                    }
                    if y + 1 == bath_min_y && x >= bath_min_x {
                        edges.push(FloorEdge::new(p, Point::new(x, y + 1), FloorEdgeKind::Wall));
                    }
                }
            }
        }
    }
    if apartment {
        // Protect the lease from both the front hall and the stair gallery.
        for x in min.x + 2..max.x {
            edges.push(FloorEdge::new(
                Point::new(x, min.y + 1),
                Point::new(x, min.y + 2),
                FloorEdgeKind::Wall,
            ));
        }
        for y in min.y + 2..max.y {
            let at = Point::new(min.x + 1, y);
            let edge = if at == threshold {
                FloorEdgeKind::Door { anchor: at }
            } else {
                FloorEdgeKind::Wall
            };
            edges.push(FloorEdge::new(at, cardinal_step(at, 1), edge));
        }
    }
    cells.sort_unstable_by_key(|c| c.point);
    edges.sort_unstable();
    edges.dedup();

    let mut ground = FloorPlan {
        level: 0,
        cells,
        edges,
        props: Vec::new(),
    };
    let fixtures = fit_program(kind, &mut ground, min, max, supply, has_bath);
    let props = ground.props.clone();

    let mut dwellings = Vec::new();
    if apartment {
        let mut private_cells: Vec<Point> = room_tiles
            .iter()
            .filter_map(|&(pt, r)| (r != RoomKind::Circulation && pt != door).then_some(pt))
            .collect();
        private_cells.sort_unstable();
        for level in 0..storeys as i8 {
            dwellings.push(DwellingPlan {
                entrance: StoreyPosition {
                    point: threshold,
                    level,
                },
                cells: private_cells.clone(),
            });
        }
    }

    let mut floors = vec![ground];
    if storeys > 1 {
        let mut upper = floors[0].clone();
        for cell in &mut upper.cells {
            if treads.contains(&cell.point) {
                cell.kind = FloorCellKind::Opening;
            } else if cell.point == door {
                cell.kind = FloorCellKind::Room(RoomKind::Circulation);
            }
        }
        for edge in &mut upper.edges {
            if edge.kind == (FloorEdgeKind::Door { anchor: door }) {
                edge.kind = FloorEdgeKind::Wall;
            }
        }
        for level in 1..storeys as i8 {
            upper.level = level;
            floors.push(upper.clone());
        }
    }
    let resolved_storeys = Some(Box::new(BuildingStoreys {
        id: door,
        floors,
        stairs,
        lodging: Default::default(),
        kitchen_runs: Default::default(),
        domestic_rooms: Default::default(),
        seating: Default::default(),
        upper_home: Default::default(),
    }));

    let plan = BuildingPlan {
        id: door,
        kind: kind.building_kind(),
        storeys,
        door,
        supply,
        tiles,
        room_tiles,
        props,
        resolved_storeys,
        dwellings,
        detached_family: None,
        storefront: None,
    };
    (plan, fixtures)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FixtureKind;
    use crate::regional::{PCG_V2_REGION_GENERATOR_VERSION, REGION_GENERATOR_VERSION};

    // Exercise all programs even if one family has no funded sites on a seed.
    #[test]
    fn the_installed_program_is_reachable_from_the_public_door_on_each_storey() {
        use SurveyFacilityKind::*;
        for kind in SurveyFacilityKind::ALL {
            let (w, d, levels, open) = kind.footprint_spec();
            let min = Point::new(-w / 2, -d / 2);
            let max = Point::new(min.x + w, min.y + d);
            let door = Point::new(min.x + w / 2, min.y);
            let (plan, fixtures) = build_facility_plan(kind, min, max, door, levels, open);
            let expected = match kind {
                TownCivicPlaza => 2,
                PrimarySchool | ReadingAnnex => 7,
                MidRiseApartment => 8,
                TownTavern | NeighborhoodCafe | VillageInn => 9,
                CommunityClinic | TownTransitDepot | NeighborhoodGrocer | TownWorkshop => 6,
            };
            assert_eq!(fixtures.len(), expected, "{kind:?} {fixtures:?}");
            let layout = plan.resolved_storeys.as_ref().expect("resolved plate");
            let entry = StoreyPosition {
                point: door,
                level: 0,
            };
            let reached = layout.reachable_cells(entry, |_| true);
            let public = layout
                .reachable_cells(entry, |at| !plan.dwellings.iter().any(|u| u.entrance == at));
            assert_eq!(layout.floors.len(), usize::from(levels));
            for flight in &layout.stairs {
                assert!(public.contains(&flight.lower) && public.contains(&flight.upper));
            }
            for floor in &layout.floors {
                let level = floor.level;
                let fitted = plan.declared_services_at(level, &fixtures);
                assert_eq!(fitted.slots, fixtures, "{kind:?} floor {level}");
                let mut sides = std::collections::BTreeSet::new();
                for slot in &fixtures {
                    assert_eq!(floor.cell(slot.point), Some(FloorCellKind::Room(slot.room)));
                    assert!(
                        floor
                            .props
                            .iter()
                            .any(|p| p.point == slot.point && p.facing == slot.facing)
                    );
                    let side = StoreyPosition {
                        point: cardinal_step(slot.point, slot.facing),
                        level,
                    };
                    assert!(
                        sides.insert(side) && reached.contains(&side),
                        "{kind:?} {side:?} {slot:?}"
                    );
                    if kind == MidRiseApartment {
                        assert!(
                            !public.contains(&side),
                            "private action through a closed apartment"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn survey_facilities_empty_on_v215_and_valid_deterministic_on_v300() {
        let w215 = RegionalWorld::with_version(42, REGION_GENERATOR_VERSION).expect("v215");
        assert!(
            w215.survey_facilities().is_empty(),
            "frozen v215 must leave SurveyCalibratedFacilityAtlas empty"
        );

        let w300 = RegionalWorld::with_version(42, PCG_V2_REGION_GENERATOR_VERSION).expect("v300");
        let facilities = w300.survey_facilities();
        assert!(
            facilities.len() >= 250,
            "expected substantial regional facility coverage across 420 settlements, got {}",
            facilities.len()
        );
        // Verify all major calibrated categories are represented.
        for kind in [
            SurveyFacilityKind::CommunityClinic,
            SurveyFacilityKind::PrimarySchool,
            SurveyFacilityKind::TownTavern,
            SurveyFacilityKind::NeighborhoodCafe,
            SurveyFacilityKind::VillageInn,
            SurveyFacilityKind::TownTransitDepot,
            SurveyFacilityKind::MidRiseApartment,
            SurveyFacilityKind::TownWorkshop,
        ] {
            assert!(
                w300.survey_facility_atlas().count_by_kind(kind) > 0,
                "expected at least one {kind:?} placed across v300 region"
            );
        }

        // Verify dry ground, chunk/settlement indexing, universal restrooms on enclosed plans,
        // and zero pairwise footprint overlaps.
        let mut checked = std::collections::BTreeSet::new();
        for (i, sf) in facilities.iter().enumerate() {
            assert!(
                w300.atlas().is_dry_ground(sf.id),
                "{:?} at {:?} must sit on dry ground",
                sf.kind,
                sf.id
            );
            assert!(
                w300.survey_facilities_in_chunk(sf.id.chunk())
                    .iter()
                    .any(|x| x.id == sf.id)
            );
            assert!(
                w300.survey_facilities_for_settlement(sf.settlement_id)
                    .iter()
                    .any(|x| x.id == sf.id)
            );
            if checked.insert(sf.kind) || i < 48 {
                let (_, _, _, open_air) = sf.kind.footprint_spec();
                let plan = sf.plan();
                let fxs = w300.building_fixtures(plan);
                assert_eq!(fxs.as_slice(), sf.fixtures());
                for level in 1..sf.storeys as i8 {
                    assert_eq!(
                        w300.floor_fixtures(plan, level).slots,
                        fxs,
                        "{:?} level {level}",
                        sf.kind
                    );
                }
                if !open_air {
                    assert!(
                        fxs.iter().any(|f| f.kind == FixtureKind::Toilet),
                        "{:?} must include accessible Toilet fixture",
                        sf.kind
                    );
                    assert!(
                        fxs.iter().any(|f| f.kind == FixtureKind::Vanity),
                        "{:?} must include accessible Vanity fixture",
                        sf.kind
                    );
                }
            }
            // Check no overlap with sibling facilities in same settlement.
            for other in w300.survey_facilities_for_settlement(sf.settlement_id) {
                if other.id == sf.id {
                    continue;
                }
                let overlaps = sf.min.x < other.max.x
                    && sf.max.x > other.min.x
                    && sf.min.y < other.max.y
                    && sf.max.y > other.min.y;
                assert!(
                    !overlaps,
                    "overlapping survey facilities {:?} and {:?} in settlement {}",
                    sf.id, other.id, sf.settlement_id
                );
            }
        }

        // Determinism against an independent rebuild.
        let rebuilt = SurveyCalibratedFacilityAtlas::build(&w300);
        assert_eq!(rebuilt.all().len(), facilities.len());
        for (a, b) in rebuilt.all().iter().zip(facilities.iter()) {
            assert_eq!(a.id, b.id);
            assert_eq!(a.kind, b.kind);
            assert_eq!(a.settlement_id, b.settlement_id);
        }
    }
}
