//! Unified `SiteLayer` trait registry and `StageSpec` dependency DAG for regional siting & projection.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;

use crate::{BuildingPlan, ChunkCoord, Point, Terrain, Tile};

use super::{
    PARK_FIELDHOUSE_REGION_GENERATOR_VERSION, RegionalWorld, airport::AirportSurface,
    construction::ConstructionTile, feed_mills::FeedTile, fringe::FringeTile,
    grain_elevators::GrainTile, livestock_farms::LivestockTile, oilseed_presses::OilseedTile,
};
use crate::storeys::StoreyPosition;

/// Unified spatial layer contract replacing manual per-module `if let` dispatch ladders.
pub trait SiteLayer: Send + Sync {
    fn id(&self) -> &'static str;
    fn halo_tiles(&self) -> i32;
    fn tile_at(&self, world: &RegionalWorld, point: Point, elevation_m: u16) -> Option<Tile>;
    fn building_at(&self, world: &RegionalWorld, point: Point) -> Option<Point>;
    fn buildings_in_chunk(
        &self,
        world: &RegionalWorld,
        coord: ChunkCoord,
        out: &mut Vec<BuildingPlan>,
    );
    fn blocks_ground(&self, world: &RegionalWorld, point: Point) -> bool;
    fn reserves_habitat(&self, _world: &RegionalWorld, _point: Point) -> bool {
        false
    }
}

/// Declarative build stage dependency specification for the regional siting DAG.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StageSpec {
    pub name: &'static str,
    pub depends_on: &'static [&'static str],
    pub input_halo_m: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StageDagError {
    DuplicateStage(&'static str),
    UnknownDependency {
        stage: &'static str,
        dependency: &'static str,
    },
    CycleDetected,
}

impl fmt::Display for StageDagError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateStage(name) => write!(f, "duplicate stage '{name}'"),
            Self::UnknownDependency { stage, dependency } => {
                write!(f, "stage '{stage}' depends on unknown stage '{dependency}'")
            }
            Self::CycleDetected => write!(f, "cycle detected in regional stage DAG"),
        }
    }
}

impl std::error::Error for StageDagError {}

/// Validated topological execution schedule over `StageSpec` nodes.
#[derive(Clone, Debug)]
pub struct StageDag {
    ordered: Vec<StageSpec>,
}

impl StageDag {
    pub fn build(specs: &[StageSpec]) -> Result<Self, StageDagError> {
        let mut by_name: BTreeMap<&'static str, usize> = BTreeMap::new();
        for (idx, spec) in specs.iter().enumerate() {
            if by_name.insert(spec.name, idx).is_some() {
                return Err(StageDagError::DuplicateStage(spec.name));
            }
        }
        let mut indegree = vec![0usize; specs.len()];
        let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); specs.len()];
        for (idx, spec) in specs.iter().enumerate() {
            for &dep in spec.depends_on {
                let Some(&dep_idx) = by_name.get(dep) else {
                    return Err(StageDagError::UnknownDependency {
                        stage: spec.name,
                        dependency: dep,
                    });
                };
                indegree[idx] += 1;
                dependents[dep_idx].push(idx);
            }
        }
        let mut queue: VecDeque<usize> = indegree
            .iter()
            .enumerate()
            .filter_map(|(idx, &deg)| (deg == 0).then_some(idx))
            .collect();
        let mut ordered = Vec::with_capacity(specs.len());
        while let Some(idx) = queue.pop_front() {
            ordered.push(specs[idx]);
            for &next in &dependents[idx] {
                indegree[next] -= 1;
                if indegree[next] == 0 {
                    queue.push_back(next);
                }
            }
        }
        if ordered.len() != specs.len() {
            return Err(StageDagError::CycleDetected);
        }
        Ok(Self { ordered })
    }

    pub fn ordered(&self) -> &[StageSpec] {
        &self.ordered
    }

    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.ordered.iter().map(|s| s.name)
    }

    pub fn max_input_halo_m(&self) -> i32 {
        self.ordered
            .iter()
            .map(|s| s.input_halo_m)
            .max()
            .unwrap_or(0)
    }

    /// Canonical regional siting DAG encoding every dependency edge from roads & base districts
    /// through venues, transit, rail, rural parcels, street utilities, and canopy.
    pub fn regional_siting() -> Result<Self, StageDagError> {
        Self::build(REGIONAL_STAGE_SPECS)
    }
}

pub const REGIONAL_STAGE_SPECS: &[StageSpec] = &[
    StageSpec {
        name: "stitched_roads",
        depends_on: &[],
        input_halo_m: 48,
    },
    StageSpec {
        name: "county_joins",
        depends_on: &["stitched_roads"],
        input_halo_m: 240,
    },
    StageSpec {
        name: "farmsteads",
        depends_on: &["stitched_roads", "county_joins"],
        input_halo_m: 64,
    },
    StageSpec {
        name: "downtown_landmarks",
        depends_on: &["stitched_roads"],
        input_halo_m: 64,
    },
    StageSpec {
        name: "public_courts",
        depends_on: &["stitched_roads", "downtown_landmarks"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "industry",
        depends_on: &["stitched_roads", "public_courts"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "civic",
        depends_on: &["stitched_roads", "industry"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "fringe",
        depends_on: &["civic"],
        input_halo_m: 32,
    },
    StageSpec {
        name: "estates",
        depends_on: &["fringe"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "medical_district",
        depends_on: &["estates"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "tracts",
        depends_on: &["medical_district"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "urban_link",
        depends_on: &["tracts"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "lodging",
        depends_on: &["urban_link"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "zoning_and_parking",
        depends_on: &["lodging"],
        input_halo_m: 32,
    },
    StageSpec {
        name: "works_district",
        depends_on: &["zoning_and_parking"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "highstreet",
        depends_on: &["works_district"],
        input_halo_m: 32,
    },
    StageSpec {
        name: "rural_industry",
        depends_on: &["farmsteads", "highstreet"],
        input_halo_m: 64,
    },
    StageSpec {
        name: "transit_and_airports",
        depends_on: &["rural_industry"],
        input_halo_m: 96,
    },
    StageSpec {
        name: "surface_rail",
        depends_on: &["rural_industry", "transit_and_airports"],
        input_halo_m: 64,
    },
    StageSpec {
        name: "venues_v2",
        depends_on: &["highstreet", "transit_and_airports"],
        input_halo_m: 32,
    },
    StageSpec {
        name: "rural_parcels",
        depends_on: &["farmsteads", "surface_rail"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "utilities",
        depends_on: &["zoning_and_parking", "surface_rail", "venues_v2"],
        input_halo_m: 16,
    },
    StageSpec {
        name: "district_canopy",
        depends_on: &["utilities", "rural_parcels"],
        input_halo_m: 16,
    },
];

/// Ordered registry of `SiteLayer` implementations evaluated uniformly by `resolve_tile`,
/// `building_id_at`, `buildings_in_chunk`, and `ground_detail_blocks_at`.
pub struct LayerRegistry {
    layers: Vec<Box<dyn SiteLayer>>,
}

impl Default for LayerRegistry {
    fn default() -> Self {
        Self::standard()
    }
}

impl LayerRegistry {
    pub fn standard() -> Self {
        Self {
            layers: vec![
                Box::new(PreservesMarketLayer),
                Box::new(AirportLinkLayer),
                Box::new(AirportLayer),
                Box::new(SubwayLayer),
                Box::new(SubwayTransferLayer),
                Box::new(AirportCoachLayer),
                Box::new(BusLayer),
                Box::new(CivicCrossingMarkerLayer),
                Box::new(PostalLayer),
                Box::new(LivestockFarmLayer),
                Box::new(FeedMillLayer),
                Box::new(OilseedPressLayer),
                Box::new(ConstructionLayer),
                Box::new(GrainElevatorLayer),
                Box::new(WorksDistrictLayer),
                Box::new(ParkingLayer),
                Box::new(HighStreetLayer),
                Box::new(HallHotelLayer),
                Box::new(HotelLayer),
                Box::new(MotelLayer),
                Box::new(MedicalCampusLayer),
                Box::new(MarketReceivingLayer),
                Box::new(PublicCourtsLayer),
                Box::new(IndustryLayer),
                Box::new(CivicLayer),
                Box::new(FringeLayer),
                Box::new(EstateLayer),
                Box::new(TractLayer),
                Box::new(UrbanLayer),
                Box::new(VenuesV2Layer),
                Box::new(NtsMicroLayer),
                Box::new(UrbanThirdPlacesLayer),
                Box::new(ModularVariantsLayer),
                Box::new(SurfaceRailLayer),
                Box::new(RuralParcelsLayer),
                Box::new(UtilitiesLayer),
            ],
        }
    }

    pub fn layers(&self) -> &[Box<dyn SiteLayer>] {
        &self.layers
    }

    pub fn tile_at(&self, world: &RegionalWorld, point: Point, elevation_m: u16) -> Option<Tile> {
        macro_rules! try_tile {
            ($($layer:ident),* $(,)?) => {
                $(
                    if let Some(tile) = $layer.tile_at(world, point, elevation_m) {
                        return Some(tile);
                    }
                )*
            };
        }
        try_tile!(
            PreservesMarketLayer,
            AirportLinkLayer,
            AirportLayer,
            SubwayLayer,
            SubwayTransferLayer,
            AirportCoachLayer,
            BusLayer,
            CivicCrossingMarkerLayer,
            PostalLayer,
            LivestockFarmLayer,
            FeedMillLayer,
            OilseedPressLayer,
            ConstructionLayer,
            GrainElevatorLayer,
            WorksDistrictLayer,
            ParkingLayer,
            HighStreetLayer,
            HallHotelLayer,
            HotelLayer,
            MotelLayer,
            MedicalCampusLayer,
            MarketReceivingLayer,
            PublicCourtsLayer,
            IndustryLayer,
            CivicLayer,
            FringeLayer,
            EstateLayer,
            TractLayer,
            UrbanLayer,
            VenuesV2Layer,
            NtsMicroLayer,
            UrbanThirdPlacesLayer,
            ModularVariantsLayer,
            SurfaceRailLayer,
            RuralParcelsLayer,
            UtilitiesLayer,
        );
        None
    }

    pub fn building_at(&self, world: &RegionalWorld, point: Point) -> Option<Point> {
        macro_rules! try_bldg {
            ($($layer:ident),* $(,)?) => {
                $(
                    if let Some(id) = $layer.building_at(world, point) {
                        return Some(id);
                    }
                )*
            };
        }
        try_bldg!(
            PreservesMarketLayer,
            AirportLinkLayer,
            AirportLayer,
            SubwayLayer,
            SubwayTransferLayer,
            AirportCoachLayer,
            BusLayer,
            CivicCrossingMarkerLayer,
            PostalLayer,
            LivestockFarmLayer,
            FeedMillLayer,
            OilseedPressLayer,
            ConstructionLayer,
            GrainElevatorLayer,
            WorksDistrictLayer,
            ParkingLayer,
            HighStreetLayer,
            HallHotelLayer,
            HotelLayer,
            MotelLayer,
            MedicalCampusLayer,
            MarketReceivingLayer,
            PublicCourtsLayer,
            IndustryLayer,
            CivicLayer,
            FringeLayer,
            EstateLayer,
            TractLayer,
            UrbanLayer,
            VenuesV2Layer,
            NtsMicroLayer,
            UrbanThirdPlacesLayer,
            ModularVariantsLayer,
            SurfaceRailLayer,
            RuralParcelsLayer,
            UtilitiesLayer,
        );
        None
    }

    pub fn blocks_ground(&self, world: &RegionalWorld, point: Point) -> bool {
        macro_rules! try_block {
            ($($layer:ident),* $(,)?) => {
                $(
                    if $layer.blocks_ground(world, point) {
                        return true;
                    }
                )*
            };
        }
        try_block!(
            PreservesMarketLayer,
            AirportLinkLayer,
            AirportLayer,
            SubwayLayer,
            SubwayTransferLayer,
            AirportCoachLayer,
            BusLayer,
            CivicCrossingMarkerLayer,
            PostalLayer,
            LivestockFarmLayer,
            FeedMillLayer,
            OilseedPressLayer,
            ConstructionLayer,
            GrainElevatorLayer,
            WorksDistrictLayer,
            ParkingLayer,
            HighStreetLayer,
            HallHotelLayer,
            HotelLayer,
            MotelLayer,
            MedicalCampusLayer,
            MarketReceivingLayer,
            PublicCourtsLayer,
            IndustryLayer,
            CivicLayer,
            FringeLayer,
            EstateLayer,
            TractLayer,
            UrbanLayer,
            VenuesV2Layer,
            NtsMicroLayer,
            UrbanThirdPlacesLayer,
            ModularVariantsLayer,
            SurfaceRailLayer,
            RuralParcelsLayer,
            UtilitiesLayer,
        );
        false
    }

    pub fn append_buildings(
        &self,
        world: &RegionalWorld,
        coord: ChunkCoord,
        out: &mut Vec<BuildingPlan>,
    ) {
        for layer in &self.layers {
            layer.buildings_in_chunk(world, coord, out);
        }
    }

    pub fn reserves_habitat(&self, world: &RegionalWorld, point: Point) -> bool {
        self.layers.iter().any(|l| l.reserves_habitat(world, point))
    }
}

struct PreservesMarketLayer;
impl SiteLayer for PreservesMarketLayer {
    fn id(&self) -> &'static str {
        "preserves_market"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, _w: &RegionalWorld, _p: Point, _e: u16) -> Option<Tile> {
        None
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.preserves_markets.blocks(p)
    }
}

struct AirportLinkLayer;
impl SiteLayer for AirportLinkLayer {
    fn id(&self) -> &'static str {
        "airport_link"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.airport_links.tile(p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.airport_links.blocks(p)
    }
}

struct AirportLayer;
impl SiteLayer for AirportLayer {
    fn id(&self) -> &'static str {
        "airport"
    }
    fn halo_tiles(&self) -> i32 {
        16
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.airports.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        match w.airport_at(p) {
            Some((site, AirportSurface::Terminal(_))) => Some(site.id),
            _ => None,
        }
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        w.airports.append_buildings(c, out);
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.airports.blocks(p) || w.airport_passenger_halls.blocks(p)
    }
}

struct SubwayLayer;
impl SiteLayer for SubwayLayer {
    fn id(&self) -> &'static str {
        "subway"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.subway.ground_tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.subway_station_on(StoreyPosition { point: p, level: 0 })
            .map(|s| s.id)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        w.subway.append_buildings(c, out);
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.subway.ground_blocks(p)
    }
}

struct SubwayTransferLayer;
impl SiteLayer for SubwayTransferLayer {
    fn id(&self) -> &'static str {
        "subway_transfer"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.subway_transfers.tile(p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.subway_transfers.blocks(p)
    }
}

struct AirportCoachLayer;
impl SiteLayer for AirportCoachLayer {
    fn id(&self) -> &'static str {
        "airport_coach"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.airport_coaches.tile(p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.airport_coaches.blocks(p)
    }
}

struct BusLayer;
impl SiteLayer for BusLayer {
    fn id(&self) -> &'static str {
        "bus"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.bus.pads.contains(&p).then_some(Tile {
            terrain: Terrain::Pavement,
            feature: None,
            elevation: e.min(255) as u8,
        })
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.bus.blockers.contains(&p)
    }
}

struct CivicCrossingMarkerLayer;
impl SiteLayer for CivicCrossingMarkerLayer {
    fn id(&self) -> &'static str {
        "civic_crossing_marker"
    }
    fn halo_tiles(&self) -> i32 {
        2
    }
    fn tile_at(&self, _w: &RegionalWorld, _p: Point, _e: u16) -> Option<Tile> {
        None
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.civic_crossing_marker_at(p).is_some()
    }
}

struct PostalLayer;
impl SiteLayer for PostalLayer {
    fn id(&self) -> &'static str {
        "postal"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, _w: &RegionalWorld, _p: Point, _e: u16) -> Option<Tile> {
        None
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.postal_branches.blocks_collection_cart(p)
    }
}

struct LivestockFarmLayer;
impl SiteLayer for LivestockFarmLayer {
    fn id(&self) -> &'static str {
        "livestock_farm"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        let (_, role) = w.livestock_farm_at(p)?;
        let (terrain, feature) = match role {
            LivestockTile::Vehicle => (Terrain::Road, None),
            LivestockTile::Staff | LivestockTile::Ground => (Terrain::Pavement, None),
            LivestockTile::Wall | LivestockTile::Fence => {
                (Terrain::Floor, Some(crate::Feature::Wall))
            }
            LivestockTile::Door | LivestockTile::Gate => {
                (Terrain::Floor, Some(crate::Feature::Door))
            }
            LivestockTile::Room(_) | LivestockTile::Fixture(_) => (Terrain::Floor, None),
        };
        Some(Tile {
            terrain,
            feature,
            elevation: e.min(255) as u8,
        })
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.livestock_farm_at(p)
            .and_then(|(farm, role)| role.is_building().then_some(farm.id))
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(
            w.livestock_farms_in_chunk(c)
                .filter(|farm| farm.building.tiles.iter().any(|p| p.chunk() == c))
                .map(|farm| farm.building.clone()),
        );
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.livestock_farm_at(p)
            .is_some_and(|(_, role)| role.blocks())
    }
}

struct FeedMillLayer;
impl SiteLayer for FeedMillLayer {
    fn id(&self) -> &'static str {
        "feed_mill"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        let (_, role) = w.feed_mill_at(p)?;
        let (terrain, feature) = match role {
            FeedTile::Vehicle => (Terrain::Road, None),
            FeedTile::Ground | FeedTile::Staff => (Terrain::Pavement, None),
            FeedTile::Wall => (Terrain::Floor, Some(crate::Feature::Wall)),
            FeedTile::Door => (Terrain::Floor, Some(crate::Feature::Door)),
            FeedTile::Room(_) | FeedTile::Fixture(_) => (Terrain::Floor, None),
        };
        Some(Tile {
            terrain,
            feature,
            elevation: e.min(255) as u8,
        })
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.feed_mill_at(p)
            .and_then(|(mill, role)| role.is_building().then_some(mill.id))
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(
            w.feed_mills_in_chunk(c)
                .filter(|site| site.building.tiles.iter().any(|p| p.chunk() == c))
                .map(|site| site.building.clone()),
        );
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.feed_mill_at(p).is_some_and(|(_, role)| role.blocks())
    }
}

struct OilseedPressLayer;
impl SiteLayer for OilseedPressLayer {
    fn id(&self) -> &'static str {
        "oilseed_press"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        let (_, role) = w.oilseed_at(p)?;
        let (terrain, feature) = match role {
            OilseedTile::Vehicle => (Terrain::Road, None),
            OilseedTile::Ground | OilseedTile::Staff => (Terrain::Pavement, None),
            OilseedTile::Crop => (Terrain::Field, None),
            OilseedTile::Wall => (Terrain::Floor, Some(crate::Feature::Wall)),
            OilseedTile::Door => (Terrain::Floor, Some(crate::Feature::Door)),
            OilseedTile::Room(_) | OilseedTile::Fixture(_) => (Terrain::Floor, None),
        };
        Some(Tile {
            terrain,
            feature,
            elevation: e.min(255) as u8,
        })
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.oilseed_at(p)
            .and_then(|(press, role)| role.is_building().then_some(press.id))
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(
            w.oilseed_in_chunk(c)
                .filter(|site| site.building.tiles.iter().any(|p| p.chunk() == c))
                .map(|site| site.building.clone()),
        );
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.oilseed_at(p).is_some_and(|(_, role)| role.blocks())
    }
}

struct ConstructionLayer;
impl SiteLayer for ConstructionLayer {
    fn id(&self) -> &'static str {
        "construction"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        let (_, _, role) = w.construction_at(p)?;
        let (terrain, feature) = match role {
            ConstructionTile::Vehicle => (Terrain::Road, None),
            ConstructionTile::Ground
            | ConstructionTile::Staff
            | ConstructionTile::OutdoorFixture => (Terrain::Pavement, None),
            ConstructionTile::Wall => (Terrain::Floor, Some(crate::Feature::Wall)),
            ConstructionTile::Door => (Terrain::Floor, Some(crate::Feature::Door)),
            ConstructionTile::Room(_) | ConstructionTile::Fixture(_) => (Terrain::Floor, None),
        };
        Some(Tile {
            terrain,
            feature,
            elevation: e.min(255) as u8,
        })
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.construction_at(p)
            .and_then(|(_, yard, role)| role.is_building().then_some(yard.id))
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(
            w.construction_in_chunk(c)
                .filter_map(|(_, yard)| yard.building.as_ref())
                .filter(|plan| plan.tiles.iter().any(|p| p.chunk() == c))
                .cloned(),
        );
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.construction_at(p)
            .is_some_and(|(_, _, role)| role.blocks())
    }
}

struct GrainElevatorLayer;
impl SiteLayer for GrainElevatorLayer {
    fn id(&self) -> &'static str {
        "grain_elevator"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        let (_, role) = w.grain_elevator_at(p)?;
        Some(Tile {
            terrain: match role {
                GrainTile::Vehicle | GrainTile::Scale => Terrain::Road,
                GrainTile::Crop => Terrain::Field,
                _ => Terrain::Pavement,
            },
            elevation: e.min(255) as u8,
            feature: None,
        })
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.grain_elevator_at(p)
            .is_some_and(|(_, role)| role.blocks())
    }
}

struct WorksDistrictLayer;
impl SiteLayer for WorksDistrictLayer {
    fn id(&self) -> &'static str {
        "works_district"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.works.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.works_tenant_at(p).map(|addr| addr.tenant.door)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.works.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.works_tenant_at(p)
            .is_some_and(|addr| addr.plan().props.iter().any(|pr| pr.point == p))
    }
}

struct ParkingLayer;
impl SiteLayer for ParkingLayer {
    fn id(&self) -> &'static str {
        "parking"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.parking.tile(p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, _w: &RegionalWorld, _p: Point) -> bool {
        false
    }
}

struct HighStreetLayer;
impl SiteLayer for HighStreetLayer {
    fn id(&self) -> &'static str {
        "highstreet"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.highstreet.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.highstreet
            .contains(p)
            .then(|| w.highstreet.owner_on(p, 0))
            .flatten()
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        w.highstreet.append_buildings(c, out);
    }
    fn blocks_ground(&self, _w: &RegionalWorld, _p: Point) -> bool {
        false
    }
}

struct HallHotelLayer;
impl SiteLayer for HallHotelLayer {
    fn id(&self) -> &'static str {
        "hall_hotel"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.hall_hotels.tile(w, p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.hall_hotel_building_on(p, 0).map(|b| b.site.entrance)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.hall_hotels.buildings_in_chunk(w, c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.hall_hotels.blocks_ground(w, p).unwrap_or(false)
    }
}

struct HotelLayer;
impl SiteLayer for HotelLayer {
    fn id(&self) -> &'static str {
        "hotel"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.hotels.tile(w, p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.hotel_building_at(p).map(|b| b.site.entrance)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.hotels.buildings_in_chunk(w, c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.hotels.blocks_ground(w, p).unwrap_or(false)
    }
}

struct MotelLayer;
impl SiteLayer for MotelLayer {
    fn id(&self) -> &'static str {
        "motel"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.motels.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.motel_building_at(p).map(|b| b.site.entrance)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.motels.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.motel_building_at(p)
            .is_some_and(|b| w.motels.cached_plan(b).props.iter().any(|pr| pr.point == p))
    }
}

struct MedicalCampusLayer;
impl SiteLayer for MedicalCampusLayer {
    fn id(&self) -> &'static str {
        "medical_campus"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.medical_campus_at(p).map(|c| c.tile(p, e))
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.medical_campus_at(p)
            .and_then(|s| s.grade_cell(p).map(|_| s.entrance))
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(
            w.medical_campuses
                .iter()
                .filter(|site| site.has_storey_in(c))
                .map(|site| site.building().clone()),
        );
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.medical_campus_at(p).is_some_and(|s| s.blocks_ground(p))
    }
}

struct MarketReceivingLayer;
impl SiteLayer for MarketReceivingLayer {
    fn id(&self) -> &'static str {
        "market_receiving"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.market_receivers.tile(p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, _w: &RegionalWorld, _p: Point) -> bool {
        false
    }
}

struct PublicCourtsLayer;
impl SiteLayer for PublicCourtsLayer {
    fn id(&self) -> &'static str {
        "public_courts"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.public_courts.tile(p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, _w: &RegionalWorld, _p: Point) -> bool {
        false
    }
}

struct IndustryLayer;
impl SiteLayer for IndustryLayer {
    fn id(&self) -> &'static str {
        "industry"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.industry.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.industry.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.industry.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.industrial_site_at(p).is_some_and(|s| s.blocks_ground(p))
    }
}

struct CivicLayer;
impl SiteLayer for CivicLayer {
    fn id(&self) -> &'static str {
        "civic"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.civic.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        if w.version >= PARK_FIELDHOUSE_REGION_GENERATOR_VERSION
            && let Some(id) = w.civic.park_building_at(p)
        {
            return Some(id);
        }
        w.civic.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.civic.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        if w.version >= PARK_FIELDHOUSE_REGION_GENERATOR_VERSION
            && let Some(site) = w.civic.park_site_at(p)
        {
            return site.blocks_ground(p);
        }
        w.civic_site_at(p).is_some_and(|site| {
            site.blocks_ground(p)
                || w.civic_plant_at(p)
                    .is_some_and(|plant| plant.kind.is_tree())
        })
    }
}

struct FringeLayer;
impl SiteLayer for FringeLayer {
    fn id(&self) -> &'static str {
        "fringe"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.fringe.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.fringe.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.fringe.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.fringe_tile_at(p)
            .is_some_and(|role| role == FringeTile::Planting || w.fringe.fixture_at(p))
    }
}

struct EstateLayer;
impl SiteLayer for EstateLayer {
    fn id(&self) -> &'static str {
        "estate"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.estates.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.estates.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.estates.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.employment_estate_at(p)
            .is_some_and(|s| s.blocks_ground(p))
    }
}

struct TractLayer;
impl SiteLayer for TractLayer {
    fn id(&self) -> &'static str {
        "tract"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.tracts.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.tracts.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.tracts.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.settlement_tract_at(p).is_some() && w.tracts.blocks_ground(p)
    }
}

struct UrbanLayer;
impl SiteLayer for UrbanLayer {
    fn id(&self) -> &'static str {
        "urban"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.urban.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.urban.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.urban.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.urban_district_at(p).is_some() && w.urban.blocks_ground(p)
    }
}

struct VenuesV2Layer;
impl SiteLayer for VenuesV2Layer {
    fn id(&self) -> &'static str {
        "venues_v2"
    }
    fn halo_tiles(&self) -> i32 {
        12
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.venues_v2.tile_at(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.venues_v2.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        w.venues_v2.append_buildings_in_chunk(c, out);
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.venues_v2.blocks_ground(p)
    }
}

struct NtsMicroLayer;
impl SiteLayer for NtsMicroLayer {
    fn id(&self) -> &'static str {
        "nts_micro"
    }
    fn halo_tiles(&self) -> i32 {
        10
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.nts_micro.tile_at(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.nts_micro.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        w.nts_micro.append_buildings_in_chunk(c, out);
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.nts_micro.blocks_ground(p)
    }
}

struct UrbanThirdPlacesLayer;
impl SiteLayer for UrbanThirdPlacesLayer {
    fn id(&self) -> &'static str {
        "urban_third_places"
    }
    fn halo_tiles(&self) -> i32 {
        12
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.urban_plan.tile_at(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.urban_plan.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        w.urban_plan.append_buildings_in_chunk(c, out);
    }
    fn blocks_ground(&self, _w: &RegionalWorld, _p: Point) -> bool {
        false
    }
}

struct ModularVariantsLayer;
impl SiteLayer for ModularVariantsLayer {
    fn id(&self) -> &'static str {
        "modular_variants"
    }
    fn halo_tiles(&self) -> i32 {
        16
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.modular_variants.tile_at(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.modular_variants.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        w.modular_variants.append_buildings_in_chunk(c, out);
    }
    fn blocks_ground(&self, _w: &RegionalWorld, _p: Point) -> bool {
        false
    }
}

struct SurfaceRailLayer;
impl SiteLayer for SurfaceRailLayer {
    fn id(&self) -> &'static str {
        "surface_rail"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.surface_rail.tile_at(p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.surface_rail.blocks_ground(p)
    }
    fn reserves_habitat(&self, w: &RegionalWorld, p: Point) -> bool {
        w.surface_rail.tile_at(p, 0).is_some()
    }
}

struct RuralParcelsLayer;
impl SiteLayer for RuralParcelsLayer {
    fn id(&self) -> &'static str {
        "rural_parcels"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.rural_parcels.tile_at(w, p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.rural_parcels.blocks_ground(p)
    }
    fn reserves_habitat(&self, w: &RegionalWorld, p: Point) -> bool {
        w.rural_parcels.reserves_habitat(p)
    }
}

struct UtilitiesLayer;
impl SiteLayer for UtilitiesLayer {
    fn id(&self) -> &'static str {
        "utilities"
    }
    fn halo_tiles(&self) -> i32 {
        2
    }
    fn tile_at(&self, _w: &RegionalWorld, _p: Point, _e: u16) -> Option<Tile> {
        None
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.utilities.blocks_ground(w, p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regional_stage_dag_resolves_all_stages_in_valid_topological_order() {
        let dag = StageDag::regional_siting().expect("canonical DAG must be valid");
        let names: Vec<_> = dag.names().collect();
        assert_eq!(names.len(), REGIONAL_STAGE_SPECS.len());
        let pos = |name: &str| names.iter().position(|&n| n == name).unwrap();
        for spec in REGIONAL_STAGE_SPECS {
            for dep in spec.depends_on {
                assert!(
                    pos(dep) < pos(spec.name),
                    "{dep} must precede {}",
                    spec.name
                );
            }
        }
        assert!(dag.max_input_halo_m() >= 240);
    }

    #[test]
    fn stage_dag_rejects_cycles_and_unknown_dependencies() {
        let cycle = [
            StageSpec {
                name: "a",
                depends_on: &["b"],
                input_halo_m: 0,
            },
            StageSpec {
                name: "b",
                depends_on: &["a"],
                input_halo_m: 0,
            },
        ];
        assert_eq!(
            StageDag::build(&cycle).unwrap_err(),
            StageDagError::CycleDetected
        );

        let unknown = [StageSpec {
            name: "a",
            depends_on: &["missing"],
            input_halo_m: 0,
        }];
        assert!(matches!(
            StageDag::build(&unknown),
            Err(StageDagError::UnknownDependency {
                stage: "a",
                dependency: "missing"
            })
        ));
    }
}
