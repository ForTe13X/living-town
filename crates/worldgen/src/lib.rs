//! Original, seed-addressable terrain for the Survival Lab sandbox.
//!
//! Generation is independent of chunk load order. The supported play area spans
//! `-WORLD_LIMIT..=WORLD_LIMIT` on each axis, with no special seam at the origin.

// Unit and integration tests use one read-only generator per seed and
// version within each test binary. Production has no fixture cache.
#[cfg(test)]
extern crate self as worldgen;
#[cfg(test)]
#[path = "../tests/support/surveys.rs"]
mod surveys;

pub mod biopic_legend;
pub mod building_genome;
mod cellar;
pub mod citadel;
pub mod config;
pub mod design;
pub mod digital_twin_compiler;
mod district;
pub mod ecology;
pub mod furnishing;
pub mod gastronomy;
pub mod geom;
pub mod hall_hotel;
pub mod heuristic_engine;
pub mod hotel;
pub mod interior_program;
mod landscape;
pub mod literary_archetypes;
pub mod metro_districts;
pub mod motel;
pub mod physics_oracle;
pub mod region;
pub mod regional;
mod settlement;
pub mod site_oracle;
pub mod sku_catalog;
pub mod storeys;
pub mod studio;
pub mod windows;

use serde::{Deserialize, Serialize};
use settlement::{Plot, RoadPosition};

pub use citadel::{CitadelApproachRoad, CitadelPlan};
pub use config::{
    ArchitecturalEra, CivicArchetypeKind, FixtureKind, FixtureSlot, FloraSpecies, R2VenueKind,
    WorldgenConfigError, WorldgenSpecs,
};
pub use district::{
    CourtKind, CourtTile, DetachedHouseFamily, PublicCourt, StreetPattern, UrbanBlockV2Features,
};
pub use furnishing::affordance::affordance_for_seating_form;
pub use furnishing::{
    FurnAffordanceSDF, FurnKind, FurnPrimitive, MAX_FURN_OBSTACLES, SlideRail,
    affordance_for_activity_role, affordance_for_domestic_role, affordance_for_prop_slot,
    affordance_for_transit_seat,
};
pub use regional::{
    ARCH_EXTERIOR_WALL_RANGE_M, ARCH_EXTERIOR_WALL_THICKNESS_M, ARCH_INTERIOR_PARTITION_RANGE_M,
    ARCH_INTERIOR_PARTITION_THICKNESS_M, ArchitecturalWallAudit, ArchitecturalWallSpec,
    BulkheadCellarStairLink, CellarVerticalTraversalPath, HIGHRISE_ROOFTOP_PENTHOUSE_ASSET,
    HighRiseMassingProfile, PUDDLE_WATER_FRESNEL_F0, PUDDLE_WATER_MICRO_ROUGHNESS,
    ROOT_CELLAR_FLOOR_ELEVATION_M, ROOT_CELLAR_LEVEL, ROOT_CELLAR_STAIR_RISERS,
    ROOT_CELLAR_VAULT_CROWN_HEIGHT_M, RootCellarPlan, RootCellarStorageKind,
    RootCellarStorageSocket, WetWeatherPuddleProfile, WinterSnowDriftProfile,
    is_winter_calendar_day,
};
pub use regional::{
    AgriculturalCustodySocket, AgriculturalSocketRole, BARN_HAYLOFT_MEZZANINE_ELEVATION_M,
    BarnHayloftMezzaninePlan, BarnVerticalTraversalPath, BridgeCrossing, BridgeSpan,
    ChunkStreamingBatchView, CivicSite, CivicTile, ConjunctionHub2D, CropGrowthStage,
    CropStageVisualProfile, CrosswalkZone2D, CurbCarSlot2D, CustodyTier, DefaultTownInteriorClass,
    DefaultTownSkuAtlas, EvaluatedRuralCropPlot, ExteriorAccess, ExteriorAccessKind,
    FerryRouteCandidate, FoundationKind, FringeSite, FringeTile, HayloftBaleStorageSocket,
    HayloftSafetyRailSpan, IndustrialSite, IndustryKind, IndustryTile, JunctionFillet, LandmarkId,
    LandmarkKind, LayerRegistry, MOD90_PAVING_MAX_SEARCH_M, MOD90_PAVING_MIN_SEG_M, NonGridBlock,
    NonGridBuilding, NonGridBuildingRole, NonGridFixtureAnchor, NonGridFixtureKind,
    NonGridInteriorFixtures, NonGridNode, NonGridParcel, NonGridRoadEdge, NonGridTownAtlas,
    NonGridTownPlan, NonGridTypology, OrientedBox, OuterRuralArchetype, OuterRuralCropPlot,
    OuterRuralInteriorPlan, OuterRuralVillageAtlas, PCG_V2_REGION_GENERATOR_VERSION,
    PCG_V3_REGION_GENERATOR_VERSION, ParcelPad, ParcelUse, PavingJointSample, PlacedVenueV2,
    PlazaSurfaceKind, PlazaSurfaceSample, Q010DrawBudgetReport, Q010TownSummary,
    Q011RuralTownSummary, Q013_ATLAS_COLS, Q013_ATLAS_ROWS, Q013_MAX_SKU_ATLAS_VRAM_MIB,
    Q013_SHARED_SKU_ATLAS_VRAM_MIB, Q013_SKUS_PER_DOMAIN, Q013_TOTAL_DISTINCT_SKU_ARCHETYPES,
    Q013DefaultTownSkuSummary, RING3_HORIZON_SPAN_M, RailLineKind, RailSegment, RailStation,
    RailTileKind, RegionalLandmark, RegionalLandmarkCatalog, RigidInteriorFrame, RoadCorridorGrade,
    RoadRibbonCurbSpec, RoadTier, RotatedFixtureAnchor, RotatedInteriorArchetype,
    RotatedInteriorPlan, RotatedInteriorPortal, RotatedRoomCell, RuralFeatureKind, RvSite,
    RvSiteKind, SPLINE_LANE_DRIP_WIDTH_M, SiteLayer, SkuAtlasArchetypeEntry, SkuAtlasBatch,
    SkuDomainCategory, SkuShelfInstancePod, SkuShelfSlotDescriptor, SkuSubcategory,
    SplineRoadRibbon, SplineRoadSample, SplineRoadWearSample, StageDag, StageDagError, StageSpec,
    StaticObstacle2D, StaticObstacleKind, StaticObstacleShape2D, StreetFixture2D,
    StreetFixtureKind2D, StreetUtility, Tensor2, TownArchetype, TownFourTierCustodyChain,
    TownStreamingBatchDescriptor, UrbanMorphologyMetrics, UrbanRibbonAtlas, UtilityKind,
    VenueCategory, VerticalLadderLink, WorldFeatures, XpbdClothAnchorSpan, XpbdClothKind,
    build_canonical_1248_sku_atlas_catalog, build_canonical_sku_atlas_catalog,
    non_grid_conjunction_hubs_in_chunk, non_grid_crosswalks_in_chunk,
    non_grid_curb_car_slots_in_chunk, non_grid_static_obstacles_in_chunk,
    non_grid_street_fixtures_in_chunk, obb_overlaps_sat, quantize_paving_angle_mod90,
    sample_civic_plaza_local_surface,
};
pub use settlement::assembly::{
    BuildingKind, BuildingPlan, PropRole, PropSlot, RoomKind, StorefrontPlan,
};
pub use settlement::{Outpost, OutpostKind};

pub const CHUNK_SIZE: i32 = 24;
pub const GENERATOR_VERSION: u32 = 1;
pub const WORLD_LIMIT: i32 = 1_000_000;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub const fn chunk(self) -> ChunkCoord {
        ChunkCoord::new(self.x.div_euclid(CHUNK_SIZE), self.y.div_euclid(CHUNK_SIZE))
    }

    pub const fn in_bounds(self) -> bool {
        self.x >= -WORLD_LIMIT
            && self.x <= WORLD_LIMIT
            && self.y >= -WORLD_LIMIT
            && self.y <= WORLD_LIMIT
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct ChunkCoord {
    pub x: i32,
    pub y: i32,
}

impl ChunkCoord {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub const fn origin(self) -> Point {
        Point::new(
            self.x.saturating_mul(CHUNK_SIZE),
            self.y.saturating_mul(CHUNK_SIZE),
        )
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Terrain {
    Water,
    Sand,
    Grass,
    Forest,
    Rock,
    Road,
    Floor,
    Pavement,
    Field,
    Bridge,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Feature {
    Wall,
    Door,
    Supply,
    Relay,
    ParkedVehicle,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Tile {
    pub terrain: Terrain,
    pub feature: Option<Feature>,
    pub elevation: u8,
}

impl Tile {
    /// Base passability. The sandbox owns any later door-state overrides.
    pub const fn walkable(self) -> bool {
        !matches!(
            self.feature,
            Some(Feature::Wall | Feature::Door | Feature::ParkedVehicle)
        ) && !matches!(self.terrain, Terrain::Water | Terrain::Rock)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Chunk {
    pub coord: ChunkCoord,
    /// Row-major on world y and then world x, starting at `coord.origin()`.
    pub tiles: Vec<Tile>,
}

impl Chunk {
    pub fn tile(&self, point: Point) -> Option<Tile> {
        if point.chunk() != self.coord {
            return None;
        }
        let x = point.x.rem_euclid(CHUNK_SIZE) as usize;
        let y = point.y.rem_euclid(CHUNK_SIZE) as usize;
        self.tiles.get(y * CHUNK_SIZE as usize + x).copied()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorldGen {
    seed: u64,
}

impl WorldGen {
    pub const fn new(seed: u64) -> Self {
        Self { seed }
    }

    pub const fn seed(&self) -> u64 {
        self.seed
    }

    pub const fn spawn(&self) -> Point {
        Point::new(0, 0)
    }

    /// The entrance to the first outpost, on a road spur east of spawn.
    pub fn first_outpost(&self) -> Point {
        Plot::first(self.seed).door()
    }

    pub fn supply(&self) -> Point {
        Plot::first(self.seed).supply()
    }

    pub fn relay(&self) -> Point {
        settlement::relay(self.seed)
    }

    /// Each sector indexes one eastbound road segment. Some have an outpost.
    pub fn outpost(&self, sector_x: i32, sector_y: i32) -> Option<Outpost> {
        Plot::in_sector(self.seed, sector_x, sector_y)
            .map(Plot::outpost)
            .filter(|plot| plot.door.in_bounds() && plot.supply.in_bounds())
    }

    /// Building membership of a world tile, keyed by the entrance coordinate.
    pub fn building_id_at(&self, point: Point) -> Option<Point> {
        settlement::assembly::building_id_at(self.seed, point)
    }

    /// Complete plans for buildings touching this chunk. Build a chunk's
    /// geometry using only the plan tiles and slots owned by that chunk.
    pub fn buildings_in_chunk(&self, coord: ChunkCoord) -> Vec<BuildingPlan> {
        settlement::assembly::plans_in_chunk(self.seed, coord)
    }

    pub fn tile(&self, point: Point) -> Tile {
        if !point.in_bounds() {
            return Tile {
                terrain: Terrain::Water,
                feature: None,
                elevation: 0,
            };
        }

        let road = RoadPosition::at(self.seed, point);
        if road.is_road(point) {
            return Tile {
                terrain: Terrain::Road,
                feature: (point == self.relay()).then_some(Feature::Relay),
                elevation: 128,
            };
        }
        if let Some(plot_tile) =
            Plot::in_sector(self.seed, road.sector_x, road.row).and_then(|plot| plot.tile(point))
        {
            return plot_tile;
        }
        landscape::tile(self.seed, point)
    }

    pub fn chunk(&self, coord: ChunkCoord) -> Chunk {
        let origin = coord.origin();
        let mut tiles = Vec::with_capacity((CHUNK_SIZE * CHUNK_SIZE) as usize);
        for y in 0..CHUNK_SIZE {
            for x in 0..CHUNK_SIZE {
                tiles.push(self.tile(Point::new(
                    origin.x.saturating_add(x),
                    origin.y.saturating_add(y),
                )));
            }
        }
        Chunk { coord, tiles }
    }
}

/// Stable keyed mixing. Layers use different salts to avoid correlating the
/// placement of roads, buildings and terrain samples.
fn sample(seed: u64, salt: u64, x: i32, y: i32) -> u64 {
    let mut value = seed
        ^ salt
        ^ (i64::from(x) as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (i64::from(y) as u64).wrapping_mul(0xd6e8_feb8_6659_fd93);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

/// Cubic smoothstep over `0..=span`, with integer fixed-point rounding. The
/// endpoint samples are exact, including on negative lattice transitions.
fn ease(start: i32, end: i32, step: i32, span: i32) -> i32 {
    let step = i64::from(step);
    let span = i64::from(span);
    let numerator = step * step * (3 * span - 2 * step);
    let denominator = span * span * span;
    let delta = i64::from(end - start) * numerator;
    (i64::from(start) + (delta + denominator / 2).div_euclid(denominator)) as i32
}
