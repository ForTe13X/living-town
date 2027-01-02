//! Materializes local street and parcel detail from a sparse regional atlas.

mod airport;
mod airport_coach;
mod airport_link;
mod airport_passenger_hall;
mod attached;
mod bin_codec;
pub use airport::{
    AirportBounds, AirportContact, AirportFixture, AirportFixtureKind, AirportRunway,
    AirportSurface, AirportTerminal, AirportTier,
};
pub use airport_coach::{
    AirportCoachCircuit, AirportCoachStop, CoachBay, CoachBayShelter, CoachBaySurface,
    CoachRoadFailure, CoachRoadFit, CoachRoadRejection,
};
pub use airport_link::{
    AirportLinkGatewayHandoff, AirportLinkGatewayHandoffs, AirportLinkGeometryPose,
    AirportLinkLine, AirportLinkShelter, AirportLinkStop, AirportLinkSurface,
};
pub use airport_passenger_hall::{
    AirportHallFixture, AirportHallFixtureKind, AirportHallZone, AirportPassengerHall,
};
mod bank;
mod postal;
mod pottery;
pub use bank::{BankBranch, BankHall, BankHallZone, BankOffice, BankProgram, BankWallArt};
pub use postal::{
    PostalAmenity, PostalAmenityKind, PostalBranch, PostalCollection, PostalCollectionSize,
    PostalFixture, PostalFixtureKind, PostalTier,
};
pub use pottery::{CommercialStreet, PotteryProgram, PotteryShop};
pub mod access;
mod block_cache;
mod bus;
pub use bus::{BusLoop, BusPose, BusShelter, BusStop, BusStopKind};
mod subway;
pub use subway::{
    SubwayFixture, SubwayFixtureKind, SubwayLift, SubwayLiftStop, SubwayRailLine, SubwayRailStop,
    SubwayStation, SubwaySurface,
};
mod subway_transfer;
pub use subway_transfer::{
    CoachSubwayAccess, CoachSubwayInterchange, SubwayTransferCourt, SubwayTransferFixture,
    SubwayTransferFixtureKind, SubwayTransferSurface,
};
mod commercial;
pub use commercial::{CommercialService, OfficeStaffAccess};
mod bridges;
mod grounding;
pub use grounding::{
    ApproachSection, ApproachStation, BridgeContact, CableDeck, FrontWalk, GroundPatch, RoadDeck,
    WalkCourse, WalkFinish, contact_chunk,
};
mod civic;
mod envelope;
pub use envelope::BuildingEnvelope;
pub mod landmarks;
mod megaprojects;
mod modular_variants;
mod nts_micro;
mod overview_map;
mod urban_planning;
pub use landmarks::{LandmarkId, LandmarkKind, RegionalLandmark, RegionalLandmarkCatalog};
pub use megaprojects::{
    MegaKind, MegaPortal, MegaPortalKind, MegaProjectAtlas, MegaProjectState, MegaStructurePlan,
};
pub use modular_variants::{
    AwningStyle, BuildingTypology, ExtensionPackManifest, ModuleFixtureBinding, ModulePainterKind,
    ModuleSlotKind, ModuleSpec, PlacedVariantSite, RawExtensionPack, ResolvedVariant,
    SHOWCASE_RECIPES, ShellKind, ThemeSpec, TierSpec, VariantAtlas, VariantPalette,
    VariantRegistry, VariantSurfaceHint, core_variant_registry, install_active_variant_registry,
};
pub use nts_micro::{NtsMicroAtlas, NtsMicroKind, NtsMicroUnit};
pub use overview_map::{
    MapCanvas, MapLayers, MapPin, overlay_town_arterials, render_region_bbox, render_town_z4,
};
pub use urban_planning::{
    DemographicsSpec, DensityBudgetAudit, EconomicBase, GravityRoadLink, SettlementProfile,
    ThirdPlaceKind, ThirdPlaceSite, TransectZone, UrbanPlanAtlas, bid_rent_value,
    demographics_spec,
};
mod county_joins;
pub mod datum_signing;
mod downtown_survey;
mod estate;
mod farmsteads;
mod fringe;
mod hotels;
mod housing_mix;
pub mod layer;
pub use crate::hotel::HotelEscalator;
use hotels::HotelAtlas;
use hotels::hall::HallHotelAtlas;
pub use hotels::hall::{HallHotelBuilding, HallHotelTurn};
pub use hotels::{HotelBuilding, HotelRoadFrontage, HotelSitingStats};
mod industry;
pub use industry::{CorrugatedLink, CorrugatedTier, MachineShopFreight};
mod industry_site;
mod preserves_market;
pub use preserves_market::PreservesMarket;
mod journey;
mod metro_survey;
mod motels;
use motels::MotelAtlas;
pub use motels::{
    MotelBuilding, MotelContext, MotelDistrictFit, MotelDistrictMeasurements, MotelSitingStats,
};
mod neighborhood_park;
pub use neighborhood_park::{ParkPlant, ParkPlantKind};
mod corner_commons;
pub use corner_commons::{CornerCommons, CornerCommonsTile};
mod neighborhood_shop;
pub use neighborhood_park::{
    NeighborhoodPark, ParkKind, ParkPauseCourt, ParkPauseCourtSize, ParkPauseSeat, ParkPavilion,
};
mod parking;
pub mod streets;
pub use parking::{
    DistrictDriveway, ParkedBody, ParkedVehicle, ParkingBay, ParkingUse, ResidentialDrive,
    ResidentialDriveFinish,
};
mod primary_plot;
pub use primary_plot::{PrimaryCrop, PrimaryPlot};
mod public_courts;
pub mod rail_surface;
pub use rail_surface::{
    PassengerService, RailLineKind, RailPosition, RailSegment, RailStation, RailTileKind,
    StationAccess, SurfaceRailNetwork,
};
mod residential_walks;
mod riparian_frontages;
mod river_street_ends;
pub mod road_inventory;
pub use residential_walks::{ResidentialWalkCell, ResidentialWalkFinish};
pub use river_street_ends::{RiverStreetEnd, RiverStreetEndTile};
mod roads;
pub use roads::{CountyJunction, HighwayAlignment};
pub mod rural_parcels;
pub use rural_parcels::{RuralFeatureKind, RuralParcelsPass};
mod sites;
pub use sites::SiteKind;
mod studio_transfers;
mod studios;
use studio_transfers::TransferAtlas;
pub use studio_transfers::{StudioDonor, StudioTransfer, StudioWardBudget};
pub mod non_grid_town;
mod side_street;
pub mod town_interior;
mod tract;
pub use non_grid_town::{
    CityCheckupReport, NonGridBlock, NonGridBuilding, NonGridBuildingRole, NonGridFixtureAnchor,
    NonGridFixtureKind, NonGridInteriorFixtures, NonGridNode, NonGridParcel, NonGridRoadEdge,
    NonGridTownAtlas, NonGridTownPlan, NonGridTypology, OrientedBox, ParcelUse, RoadTier, Tensor2,
    TownArchetype, UrbanMorphologyMetrics, UrbanPlanningMetrics, VenueSlot,
    build_non_grid_interior_fixtures, road_tier_walk_width_m,
};
pub mod transit_hooks;
pub use transit_hooks::{FerryRouteCandidate, RvSite, RvSiteKind};
pub mod plaza_elevation;
pub use plaza_elevation::{
    CAFE_PATIO_SLAB_RAISE_M, CAFE_STONE_PLINTH_RAISE_M, CIVIC_PATH_SURFACE_M,
    CIVIC_PLANTING_COPING_M, CIVIC_PLAZA_FOUNTAIN_COPING_Y, CIVIC_PLAZA_MASONRY_SLAB_Y,
    CIVIC_PLAZA_OCTAGON_APRON_Y, CIVIC_PLAZA_OUTER_STEP_Y, CIVIC_PLAZA_PARAPET_Y,
    CIVIC_PLAZA_PLANTER_RIM_Y, CIVIC_PLAZA_TERRACE_STEP_Y, COURT_PAVER_SURFACE_M,
    FOOD_TRUCK_CURB_Y, FOOD_TRUCK_PLAZA_SLAB_Y, PAVEMENT_SURFACE_M, PLAZA_FLOOR_BASE_M,
    PlazaSurfaceKind, PlazaSurfaceSample, TAVERN_STONE_PLINTH_RAISE_M, TAVERN_TERRACE_SLAB_RAISE_M,
    sample_civic_plaza_local_surface,
};
pub mod passage_audit;
mod urban_link;
pub use passage_audit::{
    AuditedBuildingFamily, PASSAGE_ADA_MAX_CURB_SLOPE_PCT, PASSAGE_ADA_MIN_CURB_WIDTH_M,
    PASSAGE_MAX_ENTRY_ELEV_DELTA_M, PASSAGE_MIN_CORRIDOR_WIDTH_M, PASSAGE_MIN_ENTRY_CLEAR_WIDTH_M,
    PassageAuditCase, PassageTopologyAudit, PassageTopologyReport, PassageViolation,
    PassageViolationKind, VerticalConnector,
};
mod siting;
pub mod urban_v3_ribbons;
pub use urban_v3_ribbons::{
    ADA_MAX_CURB_CUT_SLOPE_PCT, ADA_MIN_CURB_CUT_WIDTH_M, BusBayPullout, CivilFurnitureKind,
    CivilStreetFurnitureItem, CivilStreetFurnitureReport, GUTTER_PAN_CROSS_SLOPE_GRADE,
    JunctionFillet, MOD90_PAVING_MAX_SEARCH_M, MOD90_PAVING_MIN_SEG_M, PavingJointSample,
    Q010_MAX_RING3_DRAWS, Q010_MAX_SOCKET_ERROR_MM, Q010_MAX_SPLINE_GRADE_PCT,
    Q010_MIN_ROAD_CLEARANCE_M, Q010DrawBudgetReport, Q010TownSummary, RING3_HORIZON_SPAN_M,
    RigidInteriorFrame, RoadRibbonCurbSpec, RotatedFixtureAnchor, RotatedInteriorArchetype,
    RotatedInteriorPlan, RotatedInteriorPortal, RotatedRoomCell, SIDEWALK_CROSS_SLOPE_GRADE,
    SPLINE_LANE_DRIP_WIDTH_M, SplineRoadRibbon, SplineRoadSample, SplineRoadWearSample,
    StormDrainGrate, TactileCurbCut, UrbanRibbonAtlas, count_ped_through_zone_intrusions,
    obb_overlaps_sat, quantize_paving_angle_mod90,
};
pub mod rural_village_v3;
pub use rural_village_v3::{
    AgriculturalCustodySocket, AgriculturalSocketRole, BARN_HAYLOFT_MEZZANINE_ELEVATION_M,
    BarnHayloftMezzaninePlan, BarnVerticalTraversalPath, ChunkStreamingBatchView, CropGrowthStage,
    CropStageVisualProfile, EvaluatedRuralCropPlot, HayloftBaleStorageSocket,
    HayloftSafetyRailSpan, OuterRuralArchetype, OuterRuralCropPlot, OuterRuralInteriorPlan,
    OuterRuralVillageAtlas, Q011RuralTownSummary, TownStreamingBatchDescriptor, VerticalLadderLink,
};
pub mod cellar_winter_arch_v53;
pub mod default_town_sku_v3;
pub mod nav_topology;
pub use cellar_winter_arch_v53::{
    ARCH_EXTERIOR_WALL_RANGE_M, ARCH_EXTERIOR_WALL_THICKNESS_M, ARCH_INTERIOR_PARTITION_RANGE_M,
    ARCH_INTERIOR_PARTITION_THICKNESS_M, ArchitecturalWallAudit, ArchitecturalWallSpec,
    BulkheadCellarStairLink, CellarVerticalTraversalPath, HIGHRISE_ROOFTOP_PENTHOUSE_ASSET,
    HighRiseMassingProfile, PUDDLE_WATER_FRESNEL_F0, PUDDLE_WATER_MICRO_ROUGHNESS,
    ROOT_CELLAR_FLOOR_ELEVATION_M, ROOT_CELLAR_LEVEL, ROOT_CELLAR_STAIR_RISERS,
    ROOT_CELLAR_VAULT_CROWN_HEIGHT_M, RootCellarPlan, RootCellarStorageKind,
    RootCellarStorageSocket, WetWeatherPuddleProfile, WinterSnowDriftProfile,
    is_winter_calendar_day,
};
pub use default_town_sku_v3::{
    CustodyTier, DefaultTownInteriorClass, DefaultTownSkuAtlas, Q013_ATLAS_COLS, Q013_ATLAS_ROWS,
    Q013_MAX_SKU_ATLAS_VRAM_MIB, Q013_SHARED_SKU_ATLAS_VRAM_MIB, Q013_SKUS_PER_DOMAIN,
    Q013_TOTAL_DISTINCT_SKU_ARCHETYPES, Q013DefaultTownSkuSummary, SkuAtlasArchetypeEntry,
    SkuAtlasBatch, SkuDomainCategory, SkuShelfInstancePod, SkuShelfSlotDescriptor, SkuSubcategory,
    TownFourTierCustodyChain, XpbdClothAnchorSpan, XpbdClothKind,
    build_canonical_1248_sku_atlas_catalog, build_canonical_sku_atlas_catalog,
};
pub use nav_topology::{
    ConjunctionHub2D, CrosswalkZone2D, CurbCarSlot2D, StaticObstacle2D, StaticObstacleKind,
    StaticObstacleShape2D, StreetFixture2D, StreetFixtureKind2D,
    non_grid_conjunction_hubs_in_chunk, non_grid_crosswalks_in_chunk,
    non_grid_curb_car_slots_in_chunk, non_grid_static_obstacles_in_chunk,
    non_grid_street_fixtures_in_chunk,
};
mod housing;
pub mod survey_facilities;
pub use survey_facilities::{
    PlacedSurveyFacility, SurveyCalibratedFacilityAtlas, SurveyFacilityKind,
};
pub mod utilities;
pub use utilities::{StreetUtility, UtilitiesPass, UtilityKind};
pub mod venues_v2;
pub use venues_v2::{PlacedVenueV2, VenueCategory, VenuesV2Atlas};
mod zoning;
pub use zoning::{
    CivicRoadConnection, CommercialStreetRun, FrontageBuilding, FrontageOperation,
    FrontageOperationKind, FrontageYard, FrontageYardKind, FrontageZone, WorksRoadConnection,
};

use std::{
    cmp::Reverse,
    collections::{BTreeMap, VecDeque},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use parking_lot::RwLock;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::{
    BuildingKind, BuildingPlan, CHUNK_SIZE, Chunk, ChunkCoord, Feature, Point, PublicCourt,
    Terrain, Tile, cellar,
    config::{CivicArchetypeKind, FixtureSlot, R2VenueKind, WorldgenSpecs},
    district::{Block, BuildingLot, District, Ground, LANDMARK_RADIUS_METRES},
    geom::distance_squared,
    region::{
        ClimateDetail, CountyRoadSegment, LandUse, RegionAtlas, RegionSample, Settlement,
        SettlementKind,
    },
    sample,
    storeys::{FloorCellKind, RiserCore, StructuralGrid},
};

const REGION_CACHE_MAGIC: &[u8; 8] = b"SLREGN04";
const REGION_CACHE_FORMAT_VERSION: u32 = 4;
const MAX_REGION_CACHE_BYTES: u64 = 512 * 1024 * 1024;

pub use crate::district::DOWNTOWN_RADIUS_METRES;
pub use crate::district::{CommercialUse, ShopAccess, ShopAccessKind, ShopGoods};
use attached::AttachedCache;
pub use attached::{AttachedBay, AttachedDonor, AttachedHomes};
pub use bridges::{BridgeCrossing, BridgeSpan};
use civic::CivicAtlas;
pub use civic::{
    CivicSite, CivicTile, ParkFieldhouseAccess, ParkFieldhouseSurface, RecreationFacility,
    RecreationFixture, RecreationTier, RecreationZone,
};
use county_joins::CountyJoins;
pub use county_joins::{CountyConnection, CountyJoinStatus};
pub use datum_signing::{
    DATUM_AUDIT_DOMAIN_TAG, DATUM_RECEIPT_DOMAIN_TAG, DatumContactKind, DatumGradeAudit,
    DatumGradeReceipt, ROOT_CELLAR_STAIR_DROP_CM,
};
use estate::EstateAtlas;
pub use estate::{
    EmploymentEstate, EstateBand, EstateBuilding, EstateBuildingKind, EstateCandidateScreen,
    EstateFitStats, EstateRejection, EstateRoadSource, EstateTile,
};
use farmsteads::FarmsteadAtlas;
pub use farmsteads::{
    FarmGardenCell, FarmGardenCrop, FarmWorkCourt, FarmWorkCourtKind, FarmWorkCourtZone,
    FarmsteadSite,
};
use fringe::FringeAtlas;
pub use fringe::{CompactHouseFamily, FringeSite, FringeTile};
use housing_mix::HousingMix;
pub use housing_mix::{
    HOUSING_MIX_ADMISSION_PERCENT, HousingMixBuilding, HousingMixKind, HousingMixPair,
};
use industry::IndustryAtlas;
pub use industry_site::{
    FactoryDepartment, FactoryMachine, FactoryMachineKind, FactorySector, FactorySupport,
    FactorySupportKind, FactoryWorkcell, IndustrialSite, IndustryKind, IndustryTile, MillGallery,
};
pub use industry_site::{StockistEquipment, StockistZone};
pub use journey::{JourneyStop, JourneyWaypoint, RegionalJourney};
pub use layer::{
    LayerRegistry, SETTLEMENT_MACRO_BIN_METRES, SettlementMacroBinOwnership, SiteLayer, StageDag,
    StageDagError, StageSpec, settlement_macro_bin_at, voronoi_macro_bin_settlement_owners,
    voronoi_nearest_settlement_owner,
};
use public_courts::CourtAtlas;
pub use public_courts::{
    MarketPavilion, MarketPavilionKind, MarketPavilionTile, MarketStall, MarketStallKind,
};
use roads::StitchedRoads;
pub use tract::{
    CompoundAddress, HardwareFit, HighStreetCover, HighStreetDoorFrame, HighStreetFacade,
    HighStreetFacadeBay, HighStreetFacadeOpening, HighStreetFacadeSide, HighStreetFrontage,
    HighStreetParcels, HighStreetPlant, HighStreetPlantKind, HighStreetStudy, SettlementTract,
    ShopDisplay, ShopDisplayKind, ShopWindow, SideReceiving, SourceFrontage, TractBlock,
    TractCompound, TractFitStats, TractParcel, TractParcelKind, TractRejection, TractShop,
    TractShopKind, TractTile,
};
use tract::{HighStreetAtlas, TractAtlas};

pub const LEGACY_REGION_GENERATOR_VERSION: u32 = 2;
pub const STITCHED_REGION_GENERATOR_VERSION: u32 = 3;
pub const COUNTY_REGION_GENERATOR_VERSION: u32 = 4;
pub const WORKSHOP_REGION_GENERATOR_VERSION: u32 = 5;
pub const URBAN_REGION_GENERATOR_VERSION: u32 = 6;
pub const INFILL_REGION_GENERATOR_VERSION: u32 = 7;
pub const DETACHED_HOUSE_REGION_GENERATOR_VERSION: u32 = 8;
pub const CELLAR_REGION_GENERATOR_VERSION: u32 = 9;
pub const RETAIL_REGION_GENERATOR_VERSION: u32 = 10;
pub const SETBACK_REGION_GENERATOR_VERSION: u32 = 11;
pub const DOWNTOWN_REGION_GENERATOR_VERSION: u32 = 12;
pub const PUBLIC_COURT_REGION_GENERATOR_VERSION: u32 = 13;
pub const INDUSTRY_REGION_GENERATOR_VERSION: u32 = 14;
pub const WALKUP_REGION_GENERATOR_VERSION: u32 = 15;
pub const CIVIC_REGION_GENERATOR_VERSION: u32 = 16;
pub const FRINGE_REGION_GENERATOR_VERSION: u32 = 17;
pub const COMPACT_REGION_GENERATOR_VERSION: u32 = 18;
pub const SHOP_ACCESS_REGION_GENERATOR_VERSION: u32 = 19;
pub const ESTATE_REGION_GENERATOR_VERSION: u32 = 20;
pub const TRACT_REGION_GENERATOR_VERSION: u32 = 21;
pub const URBAN_LINK_REGION_GENERATOR_VERSION: u32 = 22;
pub const URBAN_DENSITY_REGION_GENERATOR_VERSION: u32 = 23;
pub const HOUSING_MIX_REGION_GENERATOR_VERSION: u32 = 24;
pub const ATTACHED_HOMES_REGION_GENERATOR_VERSION: u32 = 25;
pub const COMPACT_ATTACHED_REGION_GENERATOR_VERSION: u32 = 26;
pub const STUDIO_REGION_GENERATOR_VERSION: u32 = 27;
pub const STUDIO_TRANSFER_REGION_GENERATOR_VERSION: u32 = 28;
pub const MOTEL_REGION_GENERATOR_VERSION: u32 = 29;
pub const HOTEL_REGION_GENERATOR_VERSION: u32 = 30;
pub const HOTEL_INTERIOR_REGION_GENERATOR_VERSION: u32 = 31;
pub const HALL_HOTEL_REGION_GENERATOR_VERSION: u32 = 32;
pub const AFTER_HOURS_SHOP_REGION_GENERATOR_VERSION: u32 = 33;
pub const REAR_SHOP_STAIR_REGION_GENERATOR_VERSION: u32 = 34;
pub const TRANSVERSE_SHOP_STAIR_REGION_GENERATOR_VERSION: u32 = 35;
pub const SHARED_SHOP_GALLERY_REGION_GENERATOR_VERSION: u32 = 36;
pub const FRINGE_ENVELOPE_REGION_GENERATOR_VERSION: u32 = 37;
pub const THREE_FLAT_SHOP_REGION_GENERATOR_VERSION: u32 = 38;
pub const GALLERY_LIVING_ENTRY_REGION_GENERATOR_VERSION: u32 = 39;
pub const UNIFORM_TRACT_REGION_GENERATOR_VERSION: u32 = 40;
pub const NEIGHBORHOOD_PARK_REGION_GENERATOR_VERSION: u32 = 41;
pub const FACILITY_REGION_GENERATOR_VERSION: u32 = 42;
pub const ROOM_FITOUT_REGION_GENERATOR_VERSION: u32 = 43;
pub const PUBLIC_VENUE_REGION_GENERATOR_VERSION: u32 = 44;
pub const FRONTAGE_ZONE_REGION_GENERATOR_VERSION: u32 = 45;
pub const SIDE_STREET_REGION_GENERATOR_VERSION: u32 = 46;
pub const COMMERCIAL_BLOCK_REGION_GENERATOR_VERSION: u32 = 47;
pub const OPEN_WARD_REGION_GENERATOR_VERSION: u32 = 48;
pub const MEDICAL_CAMPUS_REGION_GENERATOR_VERSION: u32 = 49;
pub const TWIN_CINEMA_REGION_GENERATOR_VERSION: u32 = 50;
pub const MILL_GALLERY_REGION_GENERATOR_VERSION: u32 = 51;
pub const WORKS_DISTRICT_REGION_GENERATOR_VERSION: u32 = 52;
pub const FITTED_OFFICE_REGION_GENERATOR_VERSION: u32 = 53;
pub const ROOM_DRESSING_REGION_GENERATOR_VERSION: u32 = 54;
pub const SEATING_GROUP_REGION_GENERATOR_VERSION: u32 = 55;
pub const FOCAL_FURNITURE_REGION_GENERATOR_VERSION: u32 = 56;
pub const LODGING_FURNITURE_REGION_GENERATOR_VERSION: u32 = 57;
pub const GALLERY_MOTEL_REGION_GENERATOR_VERSION: u32 = 58;
pub const TWIN_GUEST_REGION_GENERATOR_VERSION: u32 = 59;
pub const COURT_DISTRICT_REGION_GENERATOR_VERSION: u32 = 60;
pub const CLINICAL_ALCOVE_REGION_GENERATOR_VERSION: u32 = 61;
pub const BANK_BRANCH_REGION_GENERATOR_VERSION: u32 = 62;
pub const POTTERY_BLOCK_REGION_GENERATOR_VERSION: u32 = 63;
pub const POTTERY_SALES_REGION_GENERATOR_VERSION: u32 = 64;
pub const HOUSEPLANT_REGION_GENERATOR_VERSION: u32 = 65;
pub const UPPER_HOME_REGION_GENERATOR_VERSION: u32 = 66;
pub const UPPER_FRONTAGE_REGION_GENERATOR_VERSION: u32 = 67;
pub const HOUSEHOLD_ACTIVITY_REGION_GENERATOR_VERSION: u32 = 68;
pub const TRACT_COMPOUND_REGION_GENERATOR_VERSION: u32 = 69;
pub const HIGHSTREET_COMPOUND_REGION_GENERATOR_VERSION: u32 = 70;
pub const HIGHSTREET_WINDOW_REGION_GENERATOR_VERSION: u32 = 71;
pub const KITCHEN_WALL_RUN_REGION_GENERATOR_VERSION: u32 = 72;
pub const OFFICE_STAFF_ACCESS_REGION_GENERATOR_VERSION: u32 = 73;
pub const MANAGED_PARK_REGION_GENERATOR_VERSION: u32 = 74;
pub const CORNER_RECEIVING_REGION_GENERATOR_VERSION: u32 = 75;
pub const DOMESTIC_ROOM_REGION_GENERATOR_VERSION: u32 = 76;
pub const WAREHOUSE_LOADING_BAY_REGION_GENERATOR_VERSION: u32 = 77;
pub const CIVIC_PLANTING_REGION_GENERATOR_VERSION: u32 = 78;
pub const HIGHSTREET_FACADE_REGION_GENERATOR_VERSION: u32 = 79;
pub const HIGHSTREET_UPPER_STUDY_REGION_GENERATOR_VERSION: u32 = 80;
pub const WORKS_BAY_INTEGRATION_REGION_GENERATOR_VERSION: u32 = 81;
pub const CIVIC_PLANTING_FIT_REGION_GENERATOR_VERSION: u32 = 82;
pub const MEDICAL_PARKING_ISLAND_REGION_GENERATOR_VERSION: u32 = 83;
pub const MEDICAL_EMERGENCY_COURT_REGION_GENERATOR_VERSION: u32 = 84;
pub const MEDICAL_STRETCHER_REGION_GENERATOR_VERSION: u32 = 85;
pub const MEDICAL_EXAM_WORKGROUP_REGION_GENERATOR_VERSION: u32 = 86;
pub const PARK_PLANTING_FIT_REGION_GENERATOR_VERSION: u32 = 87;
pub const RESIDENTIAL_PARCEL_FIT_REGION_GENERATOR_VERSION: u32 = 88;
pub const RESIDENTIAL_DRIVE_REGION_GENERATOR_VERSION: u32 = 89;
pub const COMPACT_TRADE_REGION_GENERATOR_VERSION: u32 = 90;
pub const HIGHSTREET_COVER_REGION_GENERATOR_VERSION: u32 = 91;
pub const HIGHSTREET_ENTRY_REGION_GENERATOR_VERSION: u32 = 92;
pub const WORKS_RECEIVING_SKIDS_REGION_GENERATOR_VERSION: u32 = 93;
pub const MEDICAL_COURT_PLANTING_REGION_GENERATOR_VERSION: u32 = 94;
pub const WORKS_PASSAGE_REGION_GENERATOR_VERSION: u32 = 95;
pub const SOIL_MATERIAL_REGION_GENERATOR_VERSION: u32 = 96;
pub const SKINNED_EXPLORER_REGION_GENERATOR_VERSION: u32 = 97;
pub const SKINNED_RESIDENT_REGION_GENERATOR_VERSION: u32 = 98;
pub const REFINED_GARDEN_REGION_GENERATOR_VERSION: u32 = 99;
pub const HIGHSTREET_HARDWARE_REGION_GENERATOR_VERSION: u32 = 100;
pub const URBAN_CINEMA_REGION_GENERATOR_VERSION: u32 = 101;
pub const GROUNDED_NATURE_REGION_GENERATOR_VERSION: u32 = 102;
pub const TAILORED_RESIDENT_REGION_GENERATOR_VERSION: u32 = 103;
pub const URBAN_CROSSING_REGION_GENERATOR_VERSION: u32 = 104;
pub const DUAL_BAY_WAREHOUSE_REGION_GENERATOR_VERSION: u32 = 105;
pub const URBAN_GREEN_BELT_REGION_GENERATOR_VERSION: u32 = 106;
pub const WAREHOUSE_KEEPER_REGION_GENERATOR_VERSION: u32 = 107;
pub const CURVED_URBAN_APPROACH_REGION_GENERATOR_VERSION: u32 = 108;
pub const MEASURED_WALL_GROUP_REGION_GENERATOR_VERSION: u32 = 109;
pub const POCKET_GREEN_REGION_GENERATOR_VERSION: u32 = 110;
pub const POCKET_BIRCH_REGION_GENERATOR_VERSION: u32 = 111;
pub const ROUNDED_URBAN_APPROACH_REGION_GENERATOR_VERSION: u32 = 112;
pub const SERVICE_LANDING_REGION_GENERATOR_VERSION: u32 = 113;
pub const HOTEL_SERVICE_CORRIDOR_REGION_GENERATOR_VERSION: u32 = 114;
pub const HOTEL_PUBLIC_FIT_REGION_GENERATOR_VERSION: u32 = 115;
pub const HOTEL_LIGHTING_REGION_GENERATOR_VERSION: u32 = 116;
pub const HOTEL_CHECK_IN_REGION_GENERATOR_VERSION: u32 = 117;
pub const LODGING_PORCELAIN_REGION_GENERATOR_VERSION: u32 = 118;
pub const GUEST_SUITE_REGION_GENERATOR_VERSION: u32 = 119;
pub const CLINICAL_PRIVACY_REGION_GENERATOR_VERSION: u32 = 120;
pub const WAREHOUSE_RECEIVING_LAYOUT_REGION_GENERATOR_VERSION: u32 = 121;
pub const FACTORY_WORKCELL_REGION_GENERATOR_VERSION: u32 = 122;
pub const INDUSTRIAL_STOCK_RACK_REGION_GENERATOR_VERSION: u32 = 123;
pub const DOMESTIC_BATH_PROGRAM_REGION_GENERATOR_VERSION: u32 = 124;
pub const RETAIL_RESERVE_REGION_GENERATOR_VERSION: u32 = 125;
pub const PARK_PAUSE_COURT_REGION_GENERATOR_VERSION: u32 = 126;
pub const WARD_OBSERVATION_REGION_GENERATOR_VERSION: u32 = 127;
pub const DOMESTIC_LIVING_PROGRAM_REGION_GENERATOR_VERSION: u32 = 128;
pub const DOMESTIC_KITCHEN_PROGRAM_REGION_GENERATOR_VERSION: u32 = 129;
pub const FARM_WORK_COURT_REGION_GENERATOR_VERSION: u32 = 130;
pub const HOSPITAL_LIFT_REGION_GENERATOR_VERSION: u32 = 131;
pub const DOMESTIC_BEDROOM_PROGRAM_REGION_GENERATOR_VERSION: u32 = 132;
pub const RESIDENTIAL_SUITE_SUBDIVISION_REGION_GENERATOR_VERSION: u32 = 133;
pub const CLIMATE_SURFACES_REGION_GENERATOR_VERSION: u32 = 134;
pub const HABITAT_COVER_REGION_GENERATOR_VERSION: u32 = 135;
pub const DOMESTIC_ACCENT_REGION_GENERATOR_VERSION: u32 = 136;
pub const LIVING_COMPOSITION_REGION_GENERATOR_VERSION: u32 = 137;
pub const LIBRARY_UPPER_REGION_GENERATOR_VERSION: u32 = 138;
pub const FRONTAGE_OPERATIONS_REGION_GENERATOR_VERSION: u32 = 139;
pub const PARLOR_WALNUT_REGION_GENERATOR_VERSION: u32 = 140;
pub const EXPLORER_OUTFIT_REGION_GENERATOR_VERSION: u32 = 141;
pub const NEIGHBORHOOD_HALL_REGION_GENERATOR_VERSION: u32 = 142;
pub const NEIGHBORHOOD_RECORDS_REGION_GENERATOR_VERSION: u32 = 143;
pub const NEIGHBORHOOD_UPPER_REGION_GENERATOR_VERSION: u32 = 144;
pub const CIVIC_INTERIOR_REGION_GENERATOR_VERSION: u32 = 145;
pub const DEEP_CIVIC_PARCEL_REGION_GENERATOR_VERSION: u32 = 146;
pub const CIVIC_FORECOURT_REGION_GENERATOR_VERSION: u32 = 147;
pub const FACTORY_YARD_REGION_GENERATOR_VERSION: u32 = 148;
pub const BANK_PUBLIC_HALL_REGION_GENERATOR_VERSION: u32 = 149;
pub const CINEMA_PUBLIC_PLAN_REGION_GENERATOR_VERSION: u32 = 150;
pub const RESIDENTIAL_FRONT_GARDEN_REGION_GENERATOR_VERSION: u32 = 151;
pub const HOTEL_ESCALATOR_REGION_GENERATOR_VERSION: u32 = 152;
pub const VOCATIONAL_STUDIO_REGION_GENERATOR_VERSION: u32 = 153;
pub const RETAIL_SALES_REGION_GENERATOR_VERSION: u32 = 154;
pub const SUPPORTED_LIGHT_REGION_GENERATOR_VERSION: u32 = 155;
pub const CIVIC_ROAD_ZONING_REGION_GENERATOR_VERSION: u32 = 156;
pub const FITTED_WORKSHOP_EQUIPMENT_REGION_GENERATOR_VERSION: u32 = 157;
pub const GRAIN_ELEVATOR_REGION_GENERATOR_VERSION: u32 = 158;
pub const FEED_MILL_REGION_GENERATOR_VERSION: u32 = 159;
pub const LIVESTOCK_FARM_REGION_GENERATOR_VERSION: u32 = 160;
pub const MARKET_PAVILION_REGION_GENERATOR_VERSION: u32 = 161;
pub const MARKET_RECEIVING_REGION_GENERATOR_VERSION: u32 = 162;
pub const MARKET_PORTER_REGION_GENERATOR_VERSION: u32 = 163;
pub const COMPOUND_GROCERY_REGION_GENERATOR_VERSION: u32 = 164;
pub const GROCERY_HANDLING_REGION_GENERATOR_VERSION: u32 = 165;
pub const GROCERY_DELIVERY_REGION_GENERATOR_VERSION: u32 = 166;
pub const GROCERY_SERVICE_COURT_REGION_GENERATOR_VERSION: u32 = 167;
pub const MACHINE_SHOP_REGION_GENERATOR_VERSION: u32 = 168;
pub const STOCKIST_WAREHOUSE_REGION_GENERATOR_VERSION: u32 = 169;
pub const RECREATION_CENTER_REGION_GENERATOR_VERSION: u32 = 170;
pub const PARK_FIELDHOUSE_REGION_GENERATOR_VERSION: u32 = 171;
pub const BUS_REGION_GENERATOR_VERSION: u32 = 172;
pub const SUBWAY_REGION_GENERATOR_VERSION: u32 = 173;
pub const SUBWAY_RAIL_REGION_GENERATOR_VERSION: u32 = 174;
pub const AIRPORT_REGION_GENERATOR_VERSION: u32 = 175;
pub const AIRPORT_LINK_REGION_GENERATOR_VERSION: u32 = 176;
pub const SUBWAY_TRANSFER_REGION_GENERATOR_VERSION: u32 = 177;
pub const AIRPORT_PASSENGER_HALL_REGION_GENERATOR_VERSION: u32 = 178;
pub const AIRPORT_COACH_REGION_GENERATOR_VERSION: u32 = 179;
pub const AIRPORT_ROAD_HANDOFF_REGION_GENERATOR_VERSION: u32 = 180;
pub const AIRPORT_COACH_STREET_REGION_GENERATOR_VERSION: u32 = 181;
pub const AIRPORT_COACH_CIRCUIT_REGION_GENERATOR_VERSION: u32 = 182;
pub const COACH_SUBWAY_INTERCHANGE_REGION_GENERATOR_VERSION: u32 = 183;
pub const SURFACE_EDGE_REGION_GENERATOR_VERSION: u32 = 184;
pub const POSTAL_BRANCH_REGION_GENERATOR_VERSION: u32 = 185;
pub const POSTAL_DRESSING_REGION_GENERATOR_VERSION: u32 = 186;
pub const HOTEL_LAUNDRY_REGION_GENERATOR_VERSION: u32 = 187;
pub const STITCHED_EDGE_REGION_GENERATOR_VERSION: u32 = 188;
pub const CIVIC_CROSSING_REGION_GENERATOR_VERSION: u32 = 189;
pub const LIBRARY_PRINT_REGION_GENERATOR_VERSION: u32 = 190;
pub const POSTAL_COLLECTION_REGION_GENERATOR_VERSION: u32 = 191;
pub const OILSEED_PRESS_REGION_GENERATOR_VERSION: u32 = 192;
pub const CONSTRUCTION_MATERIALS_REGION_GENERATOR_VERSION: u32 = 193;
pub const CORRUGATED_REGION_GENERATOR_VERSION: u32 = 194;
pub const HOSPITAL_ADMISSIONS_REGION_GENERATOR_VERSION: u32 = 195;
pub const PRESERVES_MARKET_REGION_GENERATOR_VERSION: u32 = 196;
pub const LANDSCAPE_TURF_REGION_GENERATOR_VERSION: u32 = 197;
pub const RESIDENTIAL_FRONT_WALK_REGION_GENERATOR_VERSION: u32 = 198;
pub const CONNECTED_WORKS_REGION_GENERATOR_VERSION: u32 = 199;
pub const CORNER_COMMONS_REGION_GENERATOR_VERSION: u32 = 200;
pub const ROOF_SERVICE_REGION_GENERATOR_VERSION: u32 = 201;
pub const COMMERCIAL_STREET_RUN_REGION_GENERATOR_VERSION: u32 = 202;
pub const STREET_SHOP_SALES_REGION_GENERATOR_VERSION: u32 = 203;
pub const FRONTAGE_BANDS_REGION_GENERATOR_VERSION: u32 = 204;
pub const BROADER_COVER_REGION_GENERATOR_VERSION: u32 = 205;
pub const COASTAL_HEIGHT_REGION_GENERATOR_VERSION: u32 = 206;
pub const DISTRICT_CANOPY_REGION_GENERATOR_VERSION: u32 = 207;
pub const RESIDENTIAL_ENVELOPE_REGION_GENERATOR_VERSION: u32 = 208;
pub const COUNTY_ROAD_GRADE_REGION_GENERATOR_VERSION: u32 = 209;
pub const DENSE_HABITAT_COVER_REGION_GENERATOR_VERSION: u32 = 210;
pub const WOODLAND_FLOOR_REGION_GENERATOR_VERSION: u32 = 211;
pub const INLAND_RELIEF_REGION_GENERATOR_VERSION: u32 = 212;
pub const RESIDENTIAL_LANDING_REGION_GENERATOR_VERSION: u32 = 213;
pub const RIPARIAN_FRONTAGE_REGION_GENERATOR_VERSION: u32 = 214;
pub const RIVER_STREET_END_REGION_GENERATOR_VERSION: u32 = 215;
/// Epoch Policy (`v215` Frozen Baseline):
/// - `REGION_GENERATOR_VERSION = 215` is the frozen v1 baseline epoch. All benchmark seeds
///   (`42`, `731`, `20261117`, `573114`) at `<= 215` must remain bit-identical.
/// - `LEGACY_REGION_GENERATOR_VERSION..REGION_GENERATOR_VERSION` (`v2..=v214`) are historical
///   epochs retained for regression comparisons and differential checks.
/// - Post-v215 changes (`>= SHOP_HARDWARE_REGION_GENERATOR_VERSION` / `v300` PCG v2) must be
///   explicitly gated behind `version >= 216` / `WorldFeatures`.
pub const REGION_GENERATOR_VERSION: u32 = RIVER_STREET_END_REGION_GENERATOR_VERSION;
/// Fitting around the sides of stairs changes both partitions and seating.
/// Keep the archived plates and their original furniture addresses through v215.
pub(crate) const fn fit_stair_guards(version: u32) -> bool {
    version > REGION_GENERATOR_VERSION
}

/// Commercial refits change room areas, props and sometimes the public door graph.
/// Archived plans through v215 predate these washrooms. Use this on both
/// the cold planning path and the reconstruction of cached sites.
pub(crate) const fn fitted_public_washrooms(version: u32) -> bool {
    version > REGION_GENERATOR_VERSION
}

/// Version threshold enabling `ShopGoods::Hardware` and unsigned coordinate hashing in `ShopGoods::at_version`.
pub const SHOP_HARDWARE_REGION_GENERATOR_VERSION: u32 = 216;
/// Version threshold enabling full 1:1 mainstream commercial transit corridors (2200×45 m runways w/ 48 m dual
/// 737-800 stands, AASHTO BUS-40 R=12.5 m bus loops for 12.50 m XD40, 13.72 m MCI J4500 coach constants, and
/// centered `>= 18 m` wide river channels for the 26 m commuter catamaran).
pub const REAL_SCALE_TRANSIT_REGION_GENERATOR_VERSION: u32 = SHOP_HARDWARE_REGION_GENERATOR_VERSION;
/// Version threshold enabling real-scale building footprints (61×31 m Municipal and 105×41 m Regional
/// airport terminals with dual gates, dual carousels, TSA divider baffle, ADG-II/III 11/15 m taxiways,
/// and >= 50 m apron-to-runway taxiway stubs; see Report 13). Keeps frozen `<= 215` bit-identical.
pub const REAL_SCALE_BUILDINGS_REGION_GENERATOR_VERSION: u32 = 217;
/// PCG v2 epoch enabling continuous 0–120 m DEM, priority-flood/D∞ hydrology,
/// aspect/season climate, least-cost A* roads, surface rail, E/W lots, utilities,
/// `FloorEdge`-only topology, MEP risers, `.ron` specs, and civic/R2 venues.
pub const PCG_V2_REGION_GENERATOR_VERSION: u32 = 300;
/// PCG v3 epoch enabling organic non-grid towns (`Tensor2` streamlines, OBB parcels, Boeing metrics).
pub const PCG_V3_REGION_GENERATOR_VERSION: u32 = 400;

/// Feature flags computed once from `version` in `RegionalWorld::with_version`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorldFeatures {
    pub stitched_roads: bool,
    pub county_joins: bool,
    pub farmsteads: bool,
    pub farm_work_courts: bool,
    pub urban_programs: bool,
    pub downtown: bool,
    pub public_courts: bool,
    pub industry: bool,
    pub civic: bool,
    pub fringe: bool,
    pub estates: bool,
    pub medical_campus: bool,
    pub tracts: bool,
    pub urban_link: bool,
    pub housing_mix: bool,
    pub attached_homes: bool,
    pub studios: bool,
    pub studio_transfers: bool,
    pub motels: bool,
    pub hotels: bool,
    pub hall_hotels: bool,
    pub room_fitout: bool,
    pub zoning: bool,
    pub side_streets: bool,
    pub commercial_blocks: bool,
    pub works_district: bool,
    pub highstreet_compounds: bool,
    pub urban_verges: bool,
    pub residential_front_gardens: bool,
    pub grain_elevators: bool,
    pub feed_mills: bool,
    pub livestock_farms: bool,
    pub market_pavilions: bool,
    pub market_receiving: bool,
    pub grocery_service_courts: bool,
    pub bus: bool,
    pub subway: bool,
    pub airports: bool,
    pub airport_links: bool,
    pub subway_transfers: bool,
    pub airport_passenger_halls: bool,
    pub airport_coaches: bool,
    pub postal_branches: bool,
    pub library_print: bool,
    pub oilseed_presses: bool,
    pub construction_materials: bool,
    pub preserves_market: bool,
    pub residential_front_walks: bool,
    pub corner_commons: bool,
    pub district_canopy: bool,
    pub coastal_height: bool,
    pub county_road_grade: bool,
    pub inland_relief: bool,
    pub riparian_frontages: bool,
    pub river_street_ends: bool,
    pub pcg_v2: bool,
    pub venues_v2: bool,
    pub non_grid_towns: bool,
    pub real_scale_transit: bool,
    pub real_scale_buildings: bool,
    /// Opt-in Tier-L0 regional megaprojects reserved upstream of `NonGridTownAtlas`.
    pub megaprojects: bool,
    /// Opt-in *Never Too Small* compact residential interior showcase sites.
    pub nts_micro: bool,
    /// Opt-in Report 16 urban planning layer (Zipf profiles, gravity chords, per-settlement
    /// third-place quotas, polycentric cells, Space Syntax, alleys & warped-Voronoi enclaves).
    pub urban_planning_v1: bool,
    /// Opt-in Report 17 plug-and-play modular typology variations (`Dining`/`Lodging`/`Nightlife`).
    pub modular_variants_v1: bool,
    /// Opt-in Report 18 `v8e` macro atlas overhaul (fBm shoreline, 36 inland lakes, calmer till
    /// plain DEM + uncapped Shawnee ridge uplift, inset/clustered settlements, curved A* trunks).
    pub macro_atlas_v2: bool,
    /// Opt-in Report 21 `v18` real-geology terrain engine (`0–2,400 m` alpine peaks, 3D strata,
    /// rain-shadow deserts, terraced river canyons & 10 live Whittaker biomes).
    pub geology_v3: bool,
}

impl WorldFeatures {
    pub const fn for_version(version: u32) -> Self {
        #[cfg(feature = "legacy-worldgen")]
        {
            Self {
                stitched_roads: version >= STITCHED_REGION_GENERATOR_VERSION,
                county_joins: version >= COUNTY_REGION_GENERATOR_VERSION,
                farmsteads: version >= WORKSHOP_REGION_GENERATOR_VERSION,
                farm_work_courts: version >= FARM_WORK_COURT_REGION_GENERATOR_VERSION,
                urban_programs: version >= URBAN_REGION_GENERATOR_VERSION,
                downtown: version >= DOWNTOWN_REGION_GENERATOR_VERSION,
                public_courts: version >= PUBLIC_COURT_REGION_GENERATOR_VERSION,
                industry: version >= INDUSTRY_REGION_GENERATOR_VERSION,
                civic: version >= CIVIC_REGION_GENERATOR_VERSION,
                fringe: version >= FRINGE_REGION_GENERATOR_VERSION,
                estates: version >= ESTATE_REGION_GENERATOR_VERSION,
                medical_campus: version >= MEDICAL_CAMPUS_REGION_GENERATOR_VERSION,
                tracts: version >= TRACT_REGION_GENERATOR_VERSION,
                urban_link: version >= URBAN_LINK_REGION_GENERATOR_VERSION,
                housing_mix: version >= HOUSING_MIX_REGION_GENERATOR_VERSION,
                attached_homes: version >= ATTACHED_HOMES_REGION_GENERATOR_VERSION,
                studios: version >= STUDIO_REGION_GENERATOR_VERSION,
                studio_transfers: version >= STUDIO_TRANSFER_REGION_GENERATOR_VERSION,
                motels: version >= MOTEL_REGION_GENERATOR_VERSION,
                hotels: version >= HOTEL_REGION_GENERATOR_VERSION,
                hall_hotels: version >= HALL_HOTEL_REGION_GENERATOR_VERSION,
                room_fitout: version >= ROOM_FITOUT_REGION_GENERATOR_VERSION,
                zoning: version >= FRONTAGE_ZONE_REGION_GENERATOR_VERSION,
                side_streets: version >= SIDE_STREET_REGION_GENERATOR_VERSION,
                commercial_blocks: version >= COMMERCIAL_BLOCK_REGION_GENERATOR_VERSION,
                works_district: version >= WORKS_DISTRICT_REGION_GENERATOR_VERSION,
                highstreet_compounds: version >= HIGHSTREET_COMPOUND_REGION_GENERATOR_VERSION,
                urban_verges: version >= URBAN_GREEN_BELT_REGION_GENERATOR_VERSION,
                residential_front_gardens: version
                    >= RESIDENTIAL_FRONT_GARDEN_REGION_GENERATOR_VERSION,
                grain_elevators: version >= GRAIN_ELEVATOR_REGION_GENERATOR_VERSION,
                feed_mills: version >= FEED_MILL_REGION_GENERATOR_VERSION,
                livestock_farms: version >= LIVESTOCK_FARM_REGION_GENERATOR_VERSION,
                market_pavilions: version >= MARKET_PAVILION_REGION_GENERATOR_VERSION,
                market_receiving: version >= MARKET_RECEIVING_REGION_GENERATOR_VERSION,
                grocery_service_courts: version >= GROCERY_SERVICE_COURT_REGION_GENERATOR_VERSION,
                bus: version >= BUS_REGION_GENERATOR_VERSION,
                subway: version >= SUBWAY_REGION_GENERATOR_VERSION,
                airports: version >= AIRPORT_REGION_GENERATOR_VERSION,
                airport_links: version >= AIRPORT_LINK_REGION_GENERATOR_VERSION,
                subway_transfers: version >= SUBWAY_TRANSFER_REGION_GENERATOR_VERSION,
                airport_passenger_halls: version >= AIRPORT_PASSENGER_HALL_REGION_GENERATOR_VERSION,
                airport_coaches: version >= AIRPORT_COACH_REGION_GENERATOR_VERSION,
                postal_branches: version >= POSTAL_BRANCH_REGION_GENERATOR_VERSION,
                library_print: version >= LIBRARY_PRINT_REGION_GENERATOR_VERSION,
                oilseed_presses: version >= OILSEED_PRESS_REGION_GENERATOR_VERSION,
                construction_materials: version >= CONSTRUCTION_MATERIALS_REGION_GENERATOR_VERSION,
                preserves_market: version >= PRESERVES_MARKET_REGION_GENERATOR_VERSION,
                residential_front_walks: version >= RESIDENTIAL_FRONT_WALK_REGION_GENERATOR_VERSION,
                corner_commons: version >= CORNER_COMMONS_REGION_GENERATOR_VERSION,
                district_canopy: version >= DISTRICT_CANOPY_REGION_GENERATOR_VERSION,
                coastal_height: version >= COASTAL_HEIGHT_REGION_GENERATOR_VERSION,
                county_road_grade: version >= COUNTY_ROAD_GRADE_REGION_GENERATOR_VERSION,
                inland_relief: version >= INLAND_RELIEF_REGION_GENERATOR_VERSION,
                riparian_frontages: version >= RIPARIAN_FRONTAGE_REGION_GENERATOR_VERSION,
                river_street_ends: version >= RIVER_STREET_END_REGION_GENERATOR_VERSION,
                pcg_v2: version >= PCG_V2_REGION_GENERATOR_VERSION,
                venues_v2: version >= PCG_V2_REGION_GENERATOR_VERSION,
                non_grid_towns: version >= PCG_V3_REGION_GENERATOR_VERSION,
                real_scale_transit: version >= REAL_SCALE_TRANSIT_REGION_GENERATOR_VERSION,
                real_scale_buildings: version >= REAL_SCALE_BUILDINGS_REGION_GENERATOR_VERSION,
                megaprojects: false,
                nts_micro: false,
                urban_planning_v1: false,
                modular_variants_v1: false,
                macro_atlas_v2: false,
                geology_v3: false,
            }
        }
        #[cfg(not(feature = "legacy-worldgen"))]
        {
            Self {
                stitched_roads: true,
                county_joins: true,
                farmsteads: true,
                farm_work_courts: true,
                urban_programs: true,
                downtown: true,
                public_courts: true,
                industry: true,
                civic: true,
                fringe: true,
                estates: true,
                medical_campus: true,
                tracts: true,
                urban_link: true,
                housing_mix: true,
                attached_homes: true,
                studios: true,
                studio_transfers: true,
                motels: true,
                hotels: true,
                hall_hotels: true,
                room_fitout: true,
                zoning: true,
                side_streets: true,
                commercial_blocks: true,
                works_district: true,
                highstreet_compounds: true,
                urban_verges: true,
                residential_front_gardens: true,
                grain_elevators: true,
                feed_mills: true,
                livestock_farms: true,
                market_pavilions: true,
                market_receiving: true,
                grocery_service_courts: true,
                bus: true,
                subway: true,
                airports: true,
                airport_links: true,
                subway_transfers: true,
                airport_passenger_halls: true,
                airport_coaches: true,
                postal_branches: true,
                library_print: true,
                oilseed_presses: true,
                construction_materials: true,
                preserves_market: true,
                residential_front_walks: true,
                corner_commons: true,
                district_canopy: true,
                coastal_height: true,
                county_road_grade: true,
                inland_relief: true,
                riparian_frontages: true,
                river_street_ends: true,
                pcg_v2: version >= PCG_V2_REGION_GENERATOR_VERSION,
                venues_v2: version >= PCG_V2_REGION_GENERATOR_VERSION,
                non_grid_towns: version >= PCG_V3_REGION_GENERATOR_VERSION,
                real_scale_transit: version >= REAL_SCALE_TRANSIT_REGION_GENERATOR_VERSION,
                real_scale_buildings: version >= REAL_SCALE_BUILDINGS_REGION_GENERATOR_VERSION,
                megaprojects: false,
                nts_micro: false,
                urban_planning_v1: false,
                modular_variants_v1: false,
                macro_atlas_v2: false,
                geology_v3: false,
            }
        }
    }

    /// Deterministic 64-bit hash of all `WorldFeatures` flags for isolated cache keys.
    pub const fn features_tag(&self) -> u64 {
        let flags = [
            self.stitched_roads,
            self.county_joins,
            self.farmsteads,
            self.farm_work_courts,
            self.urban_programs,
            self.downtown,
            self.public_courts,
            self.industry,
            self.civic,
            self.fringe,
            self.estates,
            self.medical_campus,
            self.tracts,
            self.urban_link,
            self.housing_mix,
            self.attached_homes,
            self.studios,
            self.studio_transfers,
            self.motels,
            self.hotels,
            self.hall_hotels,
            self.room_fitout,
            self.zoning,
            self.side_streets,
            self.commercial_blocks,
            self.works_district,
            self.highstreet_compounds,
            self.urban_verges,
            self.residential_front_gardens,
            self.grain_elevators,
            self.feed_mills,
            self.livestock_farms,
            self.market_pavilions,
            self.market_receiving,
            self.grocery_service_courts,
            self.bus,
            self.subway,
            self.airports,
            self.airport_links,
            self.subway_transfers,
            self.airport_passenger_halls,
            self.airport_coaches,
            self.postal_branches,
            self.library_print,
            self.oilseed_presses,
            self.construction_materials,
            self.preserves_market,
            self.residential_front_walks,
            self.corner_commons,
            self.district_canopy,
            self.coastal_height,
            self.county_road_grade,
            self.inland_relief,
            self.riparian_frontages,
            self.river_street_ends,
            self.pcg_v2,
            self.venues_v2,
            self.non_grid_towns,
            self.real_scale_transit,
            self.real_scale_buildings,
            self.megaprojects,
            self.nts_micro,
            self.urban_planning_v1,
            self.modular_variants_v1,
            self.macro_atlas_v2,
            self.geology_v3,
        ];
        let mut bits_lo = 0u64;
        let mut bits_hi = 0u64;
        let mut i = 0;
        while i < flags.len() {
            if flags[i] {
                if i < 64 {
                    bits_lo |= 1u64 << i;
                } else {
                    bits_hi |= 1u64 << (i - 64);
                }
            }
            i += 1;
        }
        let mut z = bits_lo.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        if bits_hi != 0 {
            z ^= bits_hi.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        }
        z ^ (z >> 31)
    }
}

fn corner_paving(role: CornerCommonsTile) -> bool {
    matches!(role, CornerCommonsTile::Paving | CornerCommonsTile::Bench)
}

mod compound_grocery;
pub use compound_grocery::{CompoundGrocery, CompoundGroceryFixture, CompoundGroceryKind};
mod grocery_delivery;
pub use grocery_delivery::{
    CompoundGroceryDelivery, GroceryCourtSurface, GroceryDeliveryKind, GroceryServiceCourt,
    GroceryVanPose,
};
mod market_receiving;
pub use market_receiving::{
    MarketCartRoute, MarketReceiving, MarketReceivingKind, MarketReceivingStation,
    MarketReceivingTile, MarketStaffWash,
};
mod livestock_farms;
pub use livestock_farms::{
    LivestockFarm, LivestockFence, LivestockHandling, LivestockPen, LivestockTier, LivestockTile,
    LivestockVolume,
};
mod feed_mills;
pub use feed_mills::{
    FeedEquipment, FeedEquipmentKind, FeedMill, FeedTier, FeedTile, FeedVolume, FeedZone,
};
mod oilseed_presses;
pub use oilseed_presses::{OilseedPress, OilseedTier, OilseedTile};
mod construction;
pub use construction::{
    ConstructionFinish, ConstructionKind, ConstructionPair, ConstructionTier, ConstructionTile,
    ConstructionYard,
};
mod grain_elevators;
pub use grain_elevators::{GrainElevator, GrainSilo, GrainStation, GrainTier, GrainTile};
mod vocational;
pub use vocational::{
    TeachingBoard, TrainingFixture, VocationalDisplacedUse, VocationalProgram, VocationalRoom,
    VocationalSite,
};
mod residential_envelope;
pub use residential_envelope::{ResidentialEnvelope, ResidentialRoofForm};
mod residential_front_gardens;
pub use residential_front_gardens::{
    FrontGardenCell, FrontGardenPlant, FrontGardenStyle, ResidentialFrontGarden,
};
mod factory_yards;
pub use factory_yards::{FactoryYard, FactoryYardRole};
mod industrial_stock;
pub use industrial_stock::{IndustrialRackKind, IndustrialStockRack};
mod landscape;
mod surface_height;
pub use surface_height::{
    ExteriorAccess, ExteriorAccessKind, FoundationKind, ParcelPad, RoadCorridorGrade,
    TerrainSurface,
};
mod neighborhood_hall;
pub use neighborhood_hall::{NeighborhoodForecourt, NeighborhoodHall, NeighborhoodHallProgram};
struct FittedNeighborhoodHall {
    plan: BuildingPlan,
    hall: NeighborhoodHall,
    bounds: (Point, Point),
}
mod library_print;
pub use library_print::{
    LibraryPrintLayout, LibraryPrintRoom, PrintAmenity, PrintAmenityKind, PrintFixture,
    PrintFixtureKind,
};
mod retail_reserve;
pub use retail_reserve::{
    RetailReserveAccess, RetailReserveKind, RetailReserveLayout, RetailReservePlan,
    RetailReserveRack, RetailReserveZone,
};
mod retail_sales;
pub use retail_sales::RetailSalesShelves;
mod works_district;
mod works_tenant;
pub use works_district::{
    WorksAddress, WorksDistrict, WorksDistrictKind, WorksLoadingBay, WorksPedestrianPassage,
    WorksReceivingRoute, WorksSurface, WorksWarehouseDock, WorksWarehouseLayout,
    WorksWarehouseZone,
};
pub use works_tenant::{OfficeStation, WorksTenant, WorksTenantKind};
pub mod venue;
pub use venue::{CivicVenue, TwinCinemaAccess};
mod hospital;
pub use hospital::alcove::{ClinicalAlcove, ClinicalWaiting};
pub use hospital::campus::{HospitalAdmission, HospitalAdmissionDirectory, HospitalAdmissionTier};
pub use hospital::{
    HospitalLift, HospitalLiftLanding, WardHeadwall, WardObservation, WardObservationLayout,
    WardObservationStation, WardObservationZone, WardObservedBed, WardSupply,
};
mod medical_district;
pub use medical_district::{
    MedicalApproach, MedicalCampus, MedicalEmergencyBay, MedicalEmergencyCourt,
    MedicalEmergencyRect, MedicalEmergencySurface, MedicalExamConsultation, MedicalExamFixture,
    MedicalExamFixtureKind, MedicalExamPrivacy, MedicalExamWallFixture, MedicalExamWallFixtureKind,
    MedicalExamWorkgroup, MedicalParking, MedicalParkingIsland, MedicalParkingIslandKind,
    MedicalStretcherAction, MedicalStretcherStep, MedicalStretcherTransfer,
};
use studios::StudioAtlas;
pub use studios::{StudioBudget, StudioBuilding};
use urban_link::UrbanAtlas;
mod district_canopy;
mod urban_verges;
pub use urban_link::{
    CivicCrossingMarker, CivicPedestrianCrossing, CivicWalkChange, UrbanApproachCurve, UrbanBlock,
    UrbanBlockCoverage, UrbanCrossing, UrbanCrossingTile, UrbanCurveSample, UrbanDensityFitStats,
    UrbanDistrict, UrbanDwellingRelocation, UrbanFitStats, UrbanRejection,
};
const CELLAR_PARCEL: u64 = 0x4dbb_a4ce_7268_10f5;
const SHOP_FRONT_APPROACH_LIMIT: u8 = 8;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct RoadSpan {
    pub start: Point,
    pub end: Point,
    pub half_width: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SurveyRoute {
    pub start: Point,
    pub end: Point,
    pub points: Vec<Point>,
    pub label: String,
    pub settlement: u32,
    /// The first road tile beyond the area surveyed at the starting end.
    pub edge: Point,
    pub bridge: Option<Point>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct SurveyRank {
    bridge: bool,
    fields: bool,
    town: bool,
    field_samples: usize,
    length: Reverse<usize>,
}

/// Read-only `P19` upstream settlement prior hint derived from the regional atlas,
/// `SettlementProfile`, local land-use context, and transit connectivity.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SettlementSurveyPriorHint {
    pub settlement_idx: usize,
    pub settlement_id: u32,
    pub kind: SettlementKind,
    pub economic_base: EconomicBase,
    pub center: Point,
    pub radius_m: i32,
    pub estimated_population: u32,
    pub target_households: u32,
    pub target_workforce: u32,
    pub primary_sector_share_01: f32,
    pub secondary_sector_share_01: f32,
    pub tertiary_retail_share_01: f32,
    pub civic_service_share_01: f32,
    pub target_retail_sites: u32,
    pub target_workplace_sites: u32,
    pub target_civic_clinic_sites: u32,
    pub arable_context_01: f32,
    pub transit_access_01: f32,
}

impl SettlementSurveyPriorHint {
    pub fn retail_stock_scale(&self) -> f32 {
        (0.88 + 0.45 * self.tertiary_retail_share_01 + 0.16 * self.transit_access_01)
            .clamp(0.85, 1.25)
    }

    /// Share of general retail premises trading as food stores. The same
    /// local estimate governs both census targets and permanent tenants.
    pub fn grocery_store_share(&self) -> f32 {
        (0.48 + 0.22 * self.arable_context_01 + 0.14 * self.tertiary_retail_share_01
            - 0.08 * self.civic_service_share_01)
            .clamp(0.40, 0.72)
    }
}

/// Bounded initial household, retail, and workforce density steering budget actively derived from
/// [`SettlementSurveyPriorHint`] for downstream regional living-world population.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SettlementSurveyDensityBudget {
    pub settlement_idx: usize,
    pub settlement_id: u32,
    pub desired_dwellings: usize,
    pub target_grocery_sites: usize,
    pub target_retail_sites: usize,
    pub target_workplace_sites: usize,
    pub target_civic_clinic_sites: usize,
    /// Target community clinics/dispensaries scaled from WHO catchment demand.
    #[serde(default)]
    pub target_clinic_sites: usize,
    /// Target neighborhood primary schools & community reading rooms scaled from UNESCO demand.
    #[serde(default)]
    pub target_school_library_sites: usize,
    /// Target local taverns, cafes & village inns scaled from Oldenburg/ISIC I demand.
    #[serde(default)]
    pub target_tavern_cafe_sites: usize,
    /// Target regional transit stops & freight depots scaled from ISIC H demand.
    #[serde(default)]
    pub target_transit_freight_sites: usize,
    /// Target mid-rise town/regional walk-up apartment blocks scaled from urban household density.
    #[serde(default)]
    pub target_apartment_blocks: usize,
    /// Target light-industrial & artisan craft workshops scaled from ISIC C/F workforce demand.
    #[serde(default)]
    pub target_workshop_sites: usize,
    /// Fraction of retail storefronts allocated to daily food/grocery versus specialty retail.
    pub grocery_store_share_01: f32,
    /// Target working-age adult employment ratio derived from the settlement's survey hint.
    pub target_labor_participation_01: f32,
    /// Bounded retail stock & business working-capital multiplier (`0.85..=1.25`).
    pub retail_stock_scale: f32,
    pub hint: SettlementSurveyPriorHint,
}

const fn default_economic_base_for_settlement(
    kind: SettlementKind,
    settlement_id: u32,
) -> EconomicBase {
    match kind {
        SettlementKind::Metro => EconomicBase::MetropolitanHub,
        SettlementKind::Regional => match settlement_id % 3 {
            0 => EconomicBase::RailLogistics,
            1 => EconomicBase::UniversityCivic,
            _ => EconomicBase::IndustrialManufacturing,
        },
        SettlementKind::Town => match settlement_id % 3 {
            0 => EconomicBase::RiverPort,
            1 => EconomicBase::IndustrialManufacturing,
            _ => EconomicBase::AgriculturalMarket,
        },
        SettlementKind::Village => EconomicBase::AgriculturalMarket,
    }
}

pub struct RegionalWorld {
    seed: u64,
    version: u32,
    features: WorldFeatures,
    atlas: RegionAtlas,
    stitched: Option<StitchedRoads>,
    county_joins: Option<CountyJoins>,
    farmsteads: Option<FarmsteadAtlas>,
    primary_plots: primary_plot::PrimaryPlotCache,
    downtown_landmarks: FxHashMap<(u32, Point), Vec<BuildingLot>>,
    public_courts: CourtAtlas,
    industry: IndustryAtlas,
    factory_yards: factory_yards::FactoryYardAtlas,
    grain_elevators: grain_elevators::GrainAtlas,
    feed_mills: feed_mills::FeedAtlas,
    oilseed_presses: oilseed_presses::OilseedAtlas,
    construction: construction::ConstructionAtlas,
    livestock_farms: livestock_farms::LivestockAtlas,
    market_receivers: market_receiving::MarketReceivingAtlas,
    works: works_district::WorksAtlas,
    civic: CivicAtlas,
    fringe: FringeAtlas,
    estates: EstateAtlas,
    tracts: TractAtlas,
    highstreet: HighStreetAtlas,
    grocery_service_courts: grocery_delivery::GroceryCourtAtlas,
    preserves_markets: preserves_market::PreservesMarketAtlas,
    urban: UrbanAtlas,
    bus: bus::BusAtlas,
    subway: subway::SubwayAtlas,
    subway_transfers: subway_transfer::SubwayTransferAtlas,
    airports: airport::AirportAtlas,
    airport_links: airport_link::AirportLinkAtlas,
    airport_passenger_halls: airport_passenger_hall::AirportPassengerHallAtlas,
    airport_coaches: airport_coach::AirportCoachAtlas,
    postal_branches: postal::PostalAtlas,
    library_print: library_print::LibraryPrintAtlas,
    urban_verges: urban_verges::UrbanVergeAtlas,
    district_canopy: district_canopy::DistrictCanopy,
    housing_mix: Option<HousingMix>,
    attached: Option<AttachedCache>,
    studios: StudioAtlas,
    transfers: TransferAtlas,
    motels: std::sync::Arc<MotelAtlas>,
    hotels: HotelAtlas,
    hall_hotels: HallHotelAtlas,
    zoning: Option<zoning::Zoning>,
    spawn: Point,
    objective: BuildingLot,
    relay: Point,
    parking: parking::ParkingAtlas,
    side_streets: Option<side_street::SideStreets>,
    commercial: Option<commercial::CommercialBlocks>,
    furnished_houses: Option<block_cache::HousePlans>,
    clinical_reserves: BTreeMap<crate::storeys::StoreyPosition, crate::furnishing::SupplyFamily>,
    clinical_alcoves: BTreeMap<Point, Vec<ClinicalAlcove>>,
    ward_observations: BTreeMap<Point, Vec<WardObservation>>,
    bank_branches: BTreeMap<Point, BankBranch>,
    bank_halls: BTreeMap<Point, BankHall>,
    pottery_shops: BTreeMap<Point, PotteryShop>,
    medical_campuses: Vec<MedicalCampus>,
    twin_cinema_access: Option<TwinCinemaAccess>,
    urban_cinema_access: BTreeMap<Point, venue::neighborhood::UrbanCinemaAccess>,
    cinema_public_plans: BTreeMap<Point, venue::CinemaPublicPlan>,
    residential_front_gardens: residential_front_gardens::FrontGardenAtlas,
    residential_front_walks: Option<residential_walks::FrontWalkCache>,
    corner_commons: Option<corner_commons::CornerCommonsCache>,
    neighborhood_halls: BTreeMap<Point, NeighborhoodHall>,
    neighborhood_forecourts: BTreeMap<Point, NeighborhoodForecourt>,
    vocational_sites: BTreeMap<Point, VocationalSite>,
    terrain_surfaces: surface_height::TerrainCache,
    ground_cache: grounding::GroundCache,
    river_street_ends: river_street_ends::RiverStreetEndCache,
    specs: WorldgenSpecs,
    layer_registry: LayerRegistry,
    county_bridges: bridges::BridgeIndex,
    surface_rail: SurfaceRailNetwork,
    venues_v2: VenuesV2Atlas,
    nts_micro: NtsMicroAtlas,
    megaprojects: MegaProjectAtlas,
    urban_plan: UrbanPlanAtlas,
    modular_variants: VariantAtlas,
    non_grid_towns: NonGridTownAtlas,
    non_grid_start: Point,
    non_grid_kept_ids: [Option<Point>; 3],
    rural_parcels: RuralParcelsPass,
    utilities: UtilitiesPass,
    transit_hooks: transit_hooks::TransitHooksCache,
    street_cache: streets::StreetCache,
    access_cache: access::AccessCache,
    default_urban_ribbons: OnceLock<UrbanRibbonAtlas>,
    default_outer_rural_villages: OnceLock<OuterRuralVillageAtlas>,
    default_town_sku_interiors: OnceLock<DefaultTownSkuAtlas>,
    survey_facilities: OnceLock<SurveyCalibratedFacilityAtlas>,
    plaza_elevation_index: OnceLock<plaza_elevation::PlazaElevationIndex>,
    citadel_state: Option<
        Box<(
            crate::citadel::CitadelPlan,
            crate::citadel::CitadelApproachRoad,
        )>,
    >,
    landmark_sites: OnceLock<Vec<landmarks::LandmarkSite>>,
    landmarks_catalog: OnceLock<RegionalLandmarkCatalog>,
    legacy_non_grid_overlaps: RwLock<FxHashMap<Point, Arc<FxHashSet<u64>>>>,
    block_v2_ground: block_cache::BlockCache<crate::district::BlockV2GroundInfo>,
    lots_cache: block_cache::BlockCache<Arc<Vec<BuildingLot>>>,
    live_lots_cache: block_cache::BlockCache<Arc<Vec<BuildingLot>>>,
    retained_lots_cache: block_cache::BlockCache<Arc<Vec<BuildingLot>>>,
    site_oracle: crate::site_oracle::SiteOracleReport,
}

/// Only the final town projection may omit old paving. Site surveys
/// and streamed chunks always see the complete underlying district.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DistrictPaving {
    Keep,
    Replaced,
}

/// Reusable scratch buffer for unified `RegionalWorld::tile(p)` / `chunk(c)` resolution.
#[derive(Default)]
pub(crate) struct TileScratch<'a> {
    studios: Option<Vec<&'a studios::StudioBuilding>>,
    commons: Option<Vec<Arc<CornerCommons>>>,
}

impl<'a> TileScratch<'a> {
    pub(crate) fn for_point() -> Self {
        Self::default()
    }

    pub(crate) fn for_chunk(world: &'a RegionalWorld, coord: ChunkCoord) -> Self {
        let mut studios = world.studios.in_chunk(world, coord);
        studios.extend(world.transfers.in_chunk(world, coord));
        let commons = world.corner_commons_in_chunk(coord);
        Self {
            studios: Some(studios),
            commons: Some(commons),
        }
    }
}

impl RegionalWorld {
    pub fn new(seed: u64) -> Option<Self> {
        Self::with_version(seed, REGION_GENERATOR_VERSION)
    }

    /// Construct a PCG v2 (`v300`) regional world using embedded RON specifications,
    /// unified `SiteLayer` + `StageDag`, 0–120 m DEM, priority-flood/D∞ hydrology,
    /// climate-wired ecology/architecture, surface rail, E/W lots, utilities, and R2 venues.
    pub fn new_v2(seed: u64) -> Option<Self> {
        Self::with_version(seed, PCG_V2_REGION_GENERATOR_VERSION)
    }

    /// Construct a PCG v3 (`v400`) regional world with organic non-grid towns enabled.
    pub fn new_v3(seed: u64) -> Option<Self> {
        Self::with_version(seed, PCG_V3_REGION_GENERATOR_VERSION)
    }

    pub fn load_or_build_cached(seed: u64, version: u32) -> Option<Self> {
        Self::load_or_build_cached_in(seed, version, default_region_cache_dir())
    }

    /// Load or build a `RegionalWorld` with explicit `WorldFeatures` using the workspace `local/cache` directory.
    pub fn load_or_build_cached_features(
        seed: u64,
        version: u32,
        features: WorldFeatures,
    ) -> Option<Self> {
        Self::load_or_build_cached_with_features(
            seed,
            version,
            features,
            default_region_cache_dir(),
        )
    }

    pub fn load_or_build_cached_in(
        seed: u64,
        version: u32,
        cache_dir: impl AsRef<Path>,
    ) -> Option<Self> {
        Self::load_or_build_cached_with_features(
            seed,
            version,
            WorldFeatures::for_version(version),
            cache_dir,
        )
    }

    /// The region payload (unlike the atlas) depends on the legacy build flag.
    /// Keep the usual game path stable when a workspace test enables that feature.
    pub fn region_cache_path_with_features(
        cache_dir: impl AsRef<Path>,
        seed: u64,
        version: u32,
        features: WorldFeatures,
    ) -> PathBuf {
        let mut name = format!("region-{seed}-v{version}");
        // Exclude old snapshots that applied modern fittings to v1 parcels.
        if !fitted_public_washrooms(version) {
            name.push_str("-archive");
        }
        if features != WorldFeatures::for_version(version) {
            name.push_str(&format!("-f{:08x}", features.features_tag()));
        }
        if cfg!(feature = "legacy-worldgen") {
            name.push_str("-legacy");
        }
        cache_dir.as_ref().join(name).with_extension("bin")
    }

    /// Load or build a `RegionalWorld` with explicit `WorldFeatures`.
    /// When `features != WorldFeatures::for_version(version)`, uses an isolated cache file
    /// `atlas-{seed}-v{version}-f{features_tag:08x}.bin` and `region-{seed}-v{version}-f{features_tag:08x}.bin`
    /// so canonical `v215`/`v300` caches are never overwritten.
    pub fn load_or_build_cached_with_features(
        seed: u64,
        version: u32,
        features: WorldFeatures,
        cache_dir: impl AsRef<Path>,
    ) -> Option<Self> {
        if !Self::supports_version(version) {
            return None;
        }
        let default_features = WorldFeatures::for_version(version);
        let features_tag = (features != default_features).then(|| features.features_tag());
        let lakes = version >= WORKSHOP_REGION_GENERATOR_VERSION;
        let connect_lakes = version >= WALKUP_REGION_GENERATOR_VERSION;
        let cache_dir_ref = cache_dir.as_ref();
        let atlas = RegionAtlas::load_or_build_cached_with_mode(
            seed,
            lakes,
            connect_lakes,
            features.pcg_v2,
            features.macro_atlas_v2,
            features.geology_v3,
            version,
            features_tag,
            cache_dir_ref,
        );
        let region_cache_path =
            Self::region_cache_path_with_features(cache_dir_ref, seed, version, features);
        Self::from_atlas_with_features_cached(atlas, version, features, Some(&region_cache_path))
    }

    #[cfg(feature = "legacy-worldgen")]
    pub const LEGACY_EPOCH_RANGE: std::ops::RangeInclusive<u32> =
        LEGACY_REGION_GENERATOR_VERSION..=REGION_GENERATOR_VERSION;

    #[cfg(feature = "legacy-worldgen")]
    pub const fn legacy_feature_matrix(version: u32) -> WorldFeatures {
        WorldFeatures::for_version(version)
    }

    pub fn supports_version(version: u32) -> bool {
        #[cfg(feature = "legacy-worldgen")]
        {
            (LEGACY_REGION_GENERATOR_VERSION..=PCG_V3_REGION_GENERATOR_VERSION).contains(&version)
        }
        #[cfg(not(feature = "legacy-worldgen"))]
        {
            matches!(
                version,
                REGION_GENERATOR_VERSION
                    | REAL_SCALE_TRANSIT_REGION_GENERATOR_VERSION
                    | REAL_SCALE_BUILDINGS_REGION_GENERATOR_VERSION
                    | PCG_V2_REGION_GENERATOR_VERSION
                    | PCG_V3_REGION_GENERATOR_VERSION
            )
        }
    }

    pub fn with_version(seed: u64, version: u32) -> Option<Self> {
        Self::with_features(seed, version, WorldFeatures::for_version(version))
    }

    pub fn with_features(seed: u64, version: u32, features: WorldFeatures) -> Option<Self> {
        if !Self::supports_version(version) {
            return None;
        }
        #[cfg(feature = "legacy-worldgen")]
        let atlas = if features.geology_v3 {
            RegionAtlas::new_geology_v3(seed)
        } else if features.macro_atlas_v2 {
            RegionAtlas::new_macro_v2(seed)
        } else if features.pcg_v2 {
            RegionAtlas::new_v2(seed)
        } else if version >= WALKUP_REGION_GENERATOR_VERSION {
            RegionAtlas::with_connected_lakes(seed)
        } else if version >= WORKSHOP_REGION_GENERATOR_VERSION {
            RegionAtlas::with_lakes(seed)
        } else {
            RegionAtlas::new(seed)
        };
        #[cfg(not(feature = "legacy-worldgen"))]
        let atlas = if features.geology_v3 {
            RegionAtlas::new_geology_v3(seed)
        } else if features.macro_atlas_v2 {
            RegionAtlas::new_macro_v2(seed)
        } else if features.pcg_v2 {
            RegionAtlas::new_v2(seed)
        } else {
            RegionAtlas::with_connected_lakes(seed)
        };
        Self::from_atlas_with_features(atlas, version, features)
    }

    fn from_atlas_with_features(
        atlas: RegionAtlas,
        version: u32,
        features: WorldFeatures,
    ) -> Option<Self> {
        Self::from_atlas_with_features_cached(atlas, version, features, None)
    }

    fn from_atlas_with_features_cached(
        atlas: RegionAtlas,
        version: u32,
        features: WorldFeatures,
        cache_path: Option<&Path>,
    ) -> Option<Self> {
        let seed = atlas.seed();
        let build = if let Some(path) = cache_path {
            match crate::region::cache::load(path, "regional", || {
                try_load_region_cache(path, seed, version, features.features_tag(), atlas.rivers())
            }) {
                Ok(cached) => {
                    let mut world = Self::from_cached_payload(atlas, version, features, cached)?;
                    world.finish_post_siting_layers()?;
                    return Some(world);
                }
                Err(build) => Some(build),
            }
        } else {
            None
        };

        let stitched = features
            .stitched_roads
            .then(|| StitchedRoads::new(&atlas, version));
        let anchor = *atlas
            .settlements()
            .iter()
            .find(|place| place.kind == SettlementKind::Metro)?;
        let spawn = anchor.center;
        let district = District::for_version(seed, anchor, version)
            .with_workshops(since_epoch(version, WORKSHOP_REGION_GENERATOR_VERSION));
        let mut candidates = Vec::new();
        for y in -1..=1 {
            for x in -1..=1 {
                candidates.extend(district.lots(district.block(Point::new(x, y))));
            }
        }
        candidates.sort_unstable_by_key(|lot| (distance(spawn, lot.door), lot.door));
        let objective = candidates.into_iter().find(|lot| {
            distance(spawn, lot.door) <= 75 && usable_lot(&atlas, stitched.as_ref(), anchor, *lot)
        })?;
        let relay = [
            Point::new(spawn.x + 122, spawn.y),
            Point::new(spawn.x - 122, spawn.y),
            Point::new(spawn.x, spawn.y + 122),
            Point::new(spawn.x, spawn.y - 122),
        ]
        .into_iter()
        .filter(|&point| distance(objective.door, point) <= 160)
        .find(|&point| {
            atlas.sample(point).is_some_and(|sample| {
                !sample.water && sample.settlement.is_some_and(|site| site.id == anchor.id)
            })
        })?;
        let (county_joins, (county_bridges, computed_county_crossings)) = rayon::join(
            || {
                stitched
                    .as_ref()
                    .filter(|_| version >= COUNTY_REGION_GENERATOR_VERSION)
                    .map(|roads| CountyJoins::new(&atlas, roads, version))
            },
            || {
                if !features.pcg_v2 {
                    (bridges::BridgeIndex::default(), None)
                } else if cache_path.is_some() {
                    let filtered = filter_river_candidate_county_segments(&atlas);
                    let idx = bridges::BridgeIndex::from_county_segments(
                        atlas.rivers(),
                        filtered.iter().copied(),
                    );
                    (idx, Some(filtered))
                } else {
                    (
                        bridges::BridgeIndex::from_county_segments(
                            atlas.rivers(),
                            atlas.county_segments(),
                        ),
                        None,
                    )
                }
            },
        );
        let farmsteads = (version >= WORKSHOP_REGION_GENERATOR_VERSION).then(|| {
            FarmsteadAtlas::new(
                &atlas,
                version >= FARM_WORK_COURT_REGION_GENERATOR_VERSION,
                stitched.as_ref(),
                county_joins.as_ref(),
            )
        });
        let specs = WorldgenSpecs::load_embedded().ok()?;
        let mut world = Self {
            seed,
            version,
            features,
            atlas,
            stitched,
            county_joins,
            farmsteads,
            primary_plots: Default::default(),
            downtown_landmarks: FxHashMap::default(),
            public_courts: CourtAtlas::default(),
            industry: IndustryAtlas::default(),
            factory_yards: Default::default(),
            grain_elevators: Default::default(),
            feed_mills: Default::default(),
            oilseed_presses: Default::default(),
            construction: Default::default(),
            livestock_farms: Default::default(),
            market_receivers: Default::default(),
            works: Default::default(),
            civic: CivicAtlas::default(),
            fringe: FringeAtlas::default(),
            estates: EstateAtlas::default(),
            tracts: TractAtlas::default(),
            highstreet: HighStreetAtlas::default(),
            grocery_service_courts: Default::default(),
            preserves_markets: Default::default(),
            bus: Default::default(),
            subway: Default::default(),
            subway_transfers: Default::default(),
            airports: Default::default(),
            airport_links: Default::default(),
            airport_passenger_halls: Default::default(),
            airport_coaches: Default::default(),
            postal_branches: Default::default(),
            library_print: Default::default(),
            urban: UrbanAtlas::default(),
            urban_verges: Default::default(),
            district_canopy: Default::default(),
            housing_mix: None,
            attached: None,
            studios: StudioAtlas::default(),
            transfers: TransferAtlas::default(),
            motels: Default::default(),
            hotels: Default::default(),
            hall_hotels: Default::default(),
            zoning: None,
            spawn,
            objective,
            relay,
            parking: parking::ParkingAtlas::default(),
            side_streets: None,
            commercial: None,
            furnished_houses: None,
            clinical_reserves: BTreeMap::new(),
            clinical_alcoves: BTreeMap::new(),
            ward_observations: BTreeMap::new(),
            bank_branches: BTreeMap::new(),
            bank_halls: BTreeMap::new(),
            pottery_shops: BTreeMap::new(),
            medical_campuses: Vec::new(),
            twin_cinema_access: None,
            urban_cinema_access: BTreeMap::new(),
            cinema_public_plans: BTreeMap::new(),
            residential_front_gardens: Default::default(),
            residential_front_walks: None,
            corner_commons: None,
            neighborhood_halls: BTreeMap::new(),
            neighborhood_forecourts: BTreeMap::new(),
            vocational_sites: BTreeMap::new(),
            terrain_surfaces: Default::default(),
            ground_cache: Default::default(),
            river_street_ends: Default::default(),
            specs,
            layer_registry: LayerRegistry::standard(),
            county_bridges,
            surface_rail: SurfaceRailNetwork::default(),
            venues_v2: VenuesV2Atlas::default(),
            nts_micro: NtsMicroAtlas::default(),
            megaprojects: MegaProjectAtlas::default(),
            urban_plan: UrbanPlanAtlas::default(),
            modular_variants: VariantAtlas::default(),
            non_grid_towns: NonGridTownAtlas::default(),
            non_grid_start: spawn,
            non_grid_kept_ids: [None; 3],
            rural_parcels: RuralParcelsPass::new(seed, features.pcg_v2),
            utilities: UtilitiesPass::default(),
            transit_hooks: Default::default(),
            street_cache: streets::StreetCache::default(),
            access_cache: access::AccessCache::default(),
            default_urban_ribbons: OnceLock::new(),
            default_outer_rural_villages: OnceLock::new(),
            default_town_sku_interiors: OnceLock::new(),
            survey_facilities: OnceLock::new(),
            plaza_elevation_index: OnceLock::new(),
            citadel_state: None,
            landmark_sites: OnceLock::new(),
            landmarks_catalog: OnceLock::new(),
            legacy_non_grid_overlaps: RwLock::new(FxHashMap::default()),
            block_v2_ground: Default::default(),
            lots_cache: Default::default(),
            live_lots_cache: Default::default(),
            retained_lots_cache: Default::default(),
            site_oracle: crate::site_oracle::SiteOracleReport::pending(seed, version),
        };
        if since_epoch(version, DOWNTOWN_REGION_GENERATOR_VERSION) {
            world.downtown_landmarks = world.plan_downtown_landmarks(anchor);
            world.clear_lot_caches();
        }
        match (
            since_epoch(version, PUBLIC_COURT_REGION_GENERATOR_VERSION),
            since_epoch(version, INDUSTRY_REGION_GENERATOR_VERSION),
        ) {
            (true, true) => {
                let (courts, ind) =
                    rayon::join(|| CourtAtlas::plan(&world), || IndustryAtlas::plan(&world));
                world.public_courts = courts;
                world.industry = ind;
            }
            (true, false) => {
                world.public_courts = CourtAtlas::plan(&world);
            }
            (false, true) => {
                world.industry = IndustryAtlas::plan(&world);
            }
            (false, false) => {}
        }
        if since_epoch(version, CIVIC_REGION_GENERATOR_VERSION) {
            world.civic = CivicAtlas::plan(&world).for_version(version);
        }
        if since_epoch(version, FRINGE_REGION_GENERATOR_VERSION) {
            world.fringe = FringeAtlas::plan(&world);
            world.invalidate_lot_caches_for_donors(
                world.fringe_sites().iter().map(|site| site.donor),
            );
        }
        if since_epoch(version, ESTATE_REGION_GENERATOR_VERSION) {
            world.estates = EstateAtlas::plan(&world);
        }
        if since_epoch(version, MEDICAL_CAMPUS_REGION_GENERATOR_VERSION) {
            world.reserve_medical_district();
        }
        if since_epoch(version, TRACT_REGION_GENERATOR_VERSION) {
            world.tracts = TractAtlas::plan(&world);
            world.invalidate_lot_caches_for_donors(
                world
                    .settlement_tracts()
                    .iter()
                    .flat_map(|tract| tract.parcels.iter())
                    .filter_map(|parcel| parcel.donor_lot().map(|lot| lot.door)),
            );
        }
        if since_epoch(version, URBAN_LINK_REGION_GENERATOR_VERSION) {
            world.urban = UrbanAtlas::plan(&world);
            if !since_epoch(version, HOUSING_MIX_REGION_GENERATOR_VERSION) {
                world.invalidate_lot_caches_for_donors(world.urban_districts().iter().flat_map(
                    |site| {
                        site.dwelling_relocations()
                            .map(|relocation| relocation.donor)
                    },
                ));
            }
        }
        if since_epoch(version, HOUSING_MIX_REGION_GENERATOR_VERSION) {
            world.housing_mix = Some(HousingMix::default());
        }
        if since_epoch(version, ATTACHED_HOMES_REGION_GENERATOR_VERSION) {
            world.attached = Some(AttachedCache::default());
        }
        if world.housing_mix.is_some() || world.attached.is_some() {
            world.clear_lot_caches();
        }
        if since_epoch(version, STUDIO_REGION_GENERATOR_VERSION) {
            world.studios = StudioAtlas::new(&world);
        }
        if since_epoch(version, STUDIO_TRANSFER_REGION_GENERATOR_VERSION) {
            world.transfers = TransferAtlas::new(&world);
            // `TransferAtlas` only creates wards in `Metro` and `Regional` settlements; preserve
            // `lots_cache` globally and keep all `Town`/`Village` derived lot blocks resident.
            let transfer_settlements: Vec<Settlement> = world
                .atlas
                .settlements()
                .iter()
                .copied()
                .filter(|s| matches!(s.kind, SettlementKind::Metro | SettlementKind::Regional))
                .collect();
            for s in transfer_settlements {
                world.invalidate_derived_lot_caches_for_settlement(s);
            }
        }
        if since_epoch(version, MOTEL_REGION_GENERATOR_VERSION) {
            world.motels = MotelAtlas::for_world(&world);
        }
        if since_epoch(version, HOTEL_REGION_GENERATOR_VERSION) {
            world.hotels = HotelAtlas::new(&world);
        }
        if since_epoch(version, HALL_HOTEL_REGION_GENERATOR_VERSION) {
            world.hall_hotels = HallHotelAtlas::new(&world);
        }
        if since_epoch(version, FRINGE_ENVELOPE_REGION_GENERATOR_VERSION) {
            world.extend_settled_fringe();
        }
        if since_epoch(version, NEIGHBORHOOD_PARK_REGION_GENERATOR_VERSION) {
            world.tracts.fit_parks(seed, version);
            world.urban.fit_parks(seed, version);
        }
        if since_epoch(version, FACILITY_REGION_GENERATOR_VERSION) {
            world.fit_hospitals();
        }
        if since_epoch(version, ROOM_FITOUT_REGION_GENERATOR_VERSION) {
            use rayon::prelude::*;
            world.fit_neighborhood_shops();
            world.furnished_houses = Some(block_cache::HousePlans::default());
            let mut plans: Vec<&mut BuildingPlan> = world
                .tracts
                .fitted_plans_mut()
                .chain(world.urban.fitted_plans_mut())
                .collect();
            plans.par_iter_mut().for_each(|plan| {
                crate::furnishing::room_fit::furnish(seed, version, plan, true, false);
                crate::furnishing::seating::furnish(seed, version, plan);
            });
        }
        if since_epoch(version, PUBLIC_VENUE_REGION_GENERATOR_VERSION) {
            world.fit_public_venues();
        }
        if since_epoch(version, TWIN_CINEMA_REGION_GENERATOR_VERSION) {
            world.fit_twin_cinema();
        }
        if since_epoch(version, BANK_BRANCH_REGION_GENERATOR_VERSION) {
            world.fit_bank_branches();
        }
        if since_epoch(version, URBAN_CINEMA_REGION_GENERATOR_VERSION) {
            world.fit_urban_cinemas();
        }
        if since_epoch(version, TRACT_COMPOUND_REGION_GENERATOR_VERSION) {
            world.tracts.fit_compounds(seed, version);
        }
        if since_epoch(version, FRONTAGE_ZONE_REGION_GENERATOR_VERSION) {
            world.zoning = Some(zoning::Zoning::plan(&world));
            // `Zoning` rezones street frontages across all settlements (`lots_cache` and
            // `retained_lots_cache` remain warm). Neither `ParkingAtlas::fit`, `SideStreets::new`,
            // nor `CommercialBlocks::default` populates `live_lots_cache`, eliminating the two
            // redundant follow-up clears on `SIDE_STREET` and `COMMERCIAL_BLOCK`.
            world.live_lots_cache.clear();
            world.parking = parking::ParkingAtlas::fit(&world);
        }
        if since_epoch(version, SIDE_STREET_REGION_GENERATOR_VERSION) {
            world.side_streets = Some(side_street::SideStreets::new(&world));
        }
        if since_epoch(version, COMMERCIAL_BLOCK_REGION_GENERATOR_VERSION) {
            world.commercial = Some(commercial::CommercialBlocks::default());
        }
        if since_epoch(version, WORKS_DISTRICT_REGION_GENERATOR_VERSION) {
            world.works = works_district::WorksAtlas::fit(&world);
        }
        if since_epoch(version, CLINICAL_ALCOVE_REGION_GENERATOR_VERSION) {
            world.fit_clinical_alcoves();
        }
        if since_epoch(version, MEDICAL_EXAM_WORKGROUP_REGION_GENERATOR_VERSION) {
            world.fit_medical_exam_workgroups();
        }
        if since_epoch(version, WARD_OBSERVATION_REGION_GENERATOR_VERSION) {
            world.fit_ward_observations();
        }
        if since_epoch(version, BANK_BRANCH_REGION_GENERATOR_VERSION) {
            world.fit_bank_frontages();
        }
        if since_epoch(version, POTTERY_BLOCK_REGION_GENERATOR_VERSION) {
            world.fit_pottery_blocks();
        }
        if since_epoch(version, HIGHSTREET_COMPOUND_REGION_GENERATOR_VERSION) {
            world.highstreet = HighStreetAtlas::fit(&world);
            let compound_bounds: Vec<(Point, Point)> = world
                .highstreet
                .compounds()
                .map(|site| {
                    let mut min = Point::new(site.id.x - 24, site.id.y - 24);
                    let mut max = Point::new(site.id.x + 24, site.id.y + 24);
                    if let Some(frontage) = site.highstreet_frontage {
                        min.x = min.x.min(frontage.former_yard.x - 24);
                        min.y = min.y.min(frontage.former_yard.y - 24);
                        max.x = max.x.max(frontage.former_yard.x + 24);
                        max.y = max.y.max(frontage.former_yard.y + 24);
                        if let Some(parcels) = frontage.parcels {
                            for addr in parcels.addresses {
                                min.x = min.x.min(addr.min.x - 8);
                                min.y = min.y.min(addr.min.y - 8);
                                max.x = max.x.max(addr.max.x + 8);
                                max.y = max.y.max(addr.max.y + 8);
                            }
                        }
                    }
                    (min, max)
                })
                .collect();
            for (min, max) in compound_bounds {
                world.invalidate_live_lots_in_world_bounds(min, max);
            }
            for site in world.highstreet.compounds() {
                world.parking.register_compound(seed, site);
            }
        }
        // Staff access uses the final parcels and drives from the existing siting pass;
        // `enable_staff_access` activates lazy `StaffAccesses` across `CommercialBlocks`.
        if since_epoch(version, OFFICE_STAFF_ACCESS_REGION_GENERATOR_VERSION)
            && let Some(commercial) = &mut world.commercial
        {
            commercial.enable_staff_access();
            world.live_lots_cache.clear();
        }
        if since_epoch(version, DOMESTIC_ROOM_REGION_GENERATOR_VERSION) {
            use rayon::prelude::*;
            let mut plans: Vec<&mut BuildingPlan> = world
                .tracts
                .fitted_plans_mut()
                .chain(world.urban.fitted_plans_mut())
                .collect();
            plans.par_iter_mut().for_each(|plan| {
                crate::furnishing::domestic::fit(seed, version, plan);
            });
        }
        if since_epoch(version, CIVIC_PLANTING_REGION_GENERATOR_VERSION) {
            world.civic.fit_grounds(seed, version);
        }
        if since_epoch(version, WORKS_PASSAGE_REGION_GENERATOR_VERSION) {
            let passages = world.works.propose_passages(&world);
            world.works.add_passages(passages);
        }
        if since_epoch(version, URBAN_CROSSING_REGION_GENERATOR_VERSION) {
            world.fit_urban_crossings();
        }
        if since_epoch(version, DUAL_BAY_WAREHOUSE_REGION_GENERATOR_VERSION) {
            world.fit_secondary_loading_bays();
        }
        if since_epoch(version, WAREHOUSE_RECEIVING_LAYOUT_REGION_GENERATOR_VERSION) {
            world.fit_warehouse_layouts();
        }
        if since_epoch(version, ROUNDED_URBAN_APPROACH_REGION_GENERATOR_VERSION) {
            world.fit_rounded_urban_approach_curves();
        } else {
            #[cfg(feature = "legacy-worldgen")]
            if version >= CURVED_URBAN_APPROACH_REGION_GENERATOR_VERSION {
                world.fit_urban_approach_curves();
            }
        }
        if since_epoch(version, URBAN_GREEN_BELT_REGION_GENERATOR_VERSION) {
            world.urban_verges = urban_verges::UrbanVergeAtlas::fit(&world);
        }
        if since_epoch(version, POCKET_GREEN_REGION_GENERATOR_VERSION) {
            world.fit_pocket_greens();
        }
        if since_epoch(version, HOSPITAL_LIFT_REGION_GENERATOR_VERSION) {
            world.fit_hospital_lifts();
        }
        // Final plans include the established frontage annexes and fixture contacts.
        if since_epoch(version, DOMESTIC_BEDROOM_PROGRAM_REGION_GENERATOR_VERSION) {
            use rayon::prelude::*;
            let mut plans: Vec<&mut BuildingPlan> = world
                .tracts
                .fitted_plans_mut()
                .chain(world.urban.fitted_plans_mut())
                .collect();
            plans.par_iter_mut().for_each(|plan| {
                crate::furnishing::domestic::fit_bedrooms(seed, version, plan);
            });
            world.highstreet.fit_bedrooms(seed, version);
            world.fringe.fit_bedrooms(seed, version);
        }
        if since_epoch(version, NEIGHBORHOOD_HALL_REGION_GENERATOR_VERSION) {
            world.fit_neighborhood_halls();
        }
        if since_epoch(version, VOCATIONAL_STUDIO_REGION_GENERATOR_VERSION) {
            world.fit_vocational_sites();
        }
        if since_epoch(version, CIVIC_FORECOURT_REGION_GENERATOR_VERSION) {
            world.fit_neighborhood_forecourts();
        }
        if since_epoch(version, FACTORY_YARD_REGION_GENERATOR_VERSION) {
            world.factory_yards = factory_yards::FactoryYardAtlas::fit(&world);
        }
        if since_epoch(version, FRONTAGE_OPERATIONS_REGION_GENERATOR_VERSION) {
            world.enable_frontage_operations();
        }
        if since_epoch(version, BANK_PUBLIC_HALL_REGION_GENERATOR_VERSION) {
            world.fit_bank_halls();
        }
        if since_epoch(version, CINEMA_PUBLIC_PLAN_REGION_GENERATOR_VERSION) {
            world.fit_cinema_public_plans();
        }
        if since_epoch(version, RESIDENTIAL_FRONT_GARDEN_REGION_GENERATOR_VERSION) {
            world.residential_front_gardens =
                residential_front_gardens::FrontGardenAtlas::fit(&world);
        }
        if since_epoch(version, GRAIN_ELEVATOR_REGION_GENERATOR_VERSION) {
            world.grain_elevators = grain_elevators::GrainAtlas::fit(&world);
        }
        if since_epoch(version, FEED_MILL_REGION_GENERATOR_VERSION) {
            world.feed_mills = feed_mills::FeedAtlas::fit(&world);
        }
        if since_epoch(version, LIVESTOCK_FARM_REGION_GENERATOR_VERSION) {
            world.livestock_farms = livestock_farms::LivestockAtlas::fit(&world);
        }
        if since_epoch(version, MARKET_PAVILION_REGION_GENERATOR_VERSION) {
            world.public_courts = CourtAtlas::with_market_pavilions(&world);
        }
        if since_epoch(version, MARKET_RECEIVING_REGION_GENERATOR_VERSION) {
            world.market_receivers = market_receiving::MarketReceivingAtlas::fit(&world);
        }
        if since_epoch(version, GROCERY_SERVICE_COURT_REGION_GENERATOR_VERSION) {
            world.grocery_service_courts = grocery_delivery::GroceryCourtAtlas::fit(&world);
        }
        if since_epoch(version, PARK_FIELDHOUSE_REGION_GENERATOR_VERSION) {
            world.fit_park_fieldhouses();
        }
        if since_epoch(version, BUS_REGION_GENERATOR_VERSION) {
            world.bus = bus::BusAtlas::fit(&world);
        }
        match (
            since_epoch(version, SUBWAY_REGION_GENERATOR_VERSION),
            since_epoch(version, AIRPORT_REGION_GENERATOR_VERSION),
        ) {
            (true, true) => {
                let (sub, air) = rayon::join(
                    || subway::SubwayAtlas::fit(&world),
                    || airport::AirportAtlas::fit(&world),
                );
                world.subway = sub;
                world.airports = air;
            }
            (true, false) => {
                world.subway = subway::SubwayAtlas::fit(&world);
            }
            (false, true) => {
                world.airports = airport::AirportAtlas::fit(&world);
            }
            (false, false) => {}
        }
        if since_epoch(version, AIRPORT_LINK_REGION_GENERATOR_VERSION) {
            world.airport_links = airport_link::AirportLinkAtlas::fit(&world);
        }
        if since_epoch(version, SUBWAY_TRANSFER_REGION_GENERATOR_VERSION) {
            world.subway_transfers = subway_transfer::SubwayTransferAtlas::fit(&world);
        }
        if since_epoch(version, AIRPORT_PASSENGER_HALL_REGION_GENERATOR_VERSION) {
            world.airport_passenger_halls =
                airport_passenger_hall::AirportPassengerHallAtlas::fit(&world);
        }
        if since_epoch(version, AIRPORT_COACH_REGION_GENERATOR_VERSION) {
            world.airport_coaches = airport_coach::AirportCoachAtlas::fit(&world);
        }
        if since_epoch(version, AIRPORT_COACH_CIRCUIT_REGION_GENERATOR_VERSION) {
            world.fit_airport_coach_circuits();
        }
        if since_epoch(version, COACH_SUBWAY_INTERCHANGE_REGION_GENERATOR_VERSION) {
            world.fit_coach_subway_interchanges();
        }
        if since_epoch(version, POSTAL_BRANCH_REGION_GENERATOR_VERSION) {
            world.postal_branches = postal::PostalAtlas::fit(&mut world);
        }
        if since_epoch(version, CIVIC_CROSSING_REGION_GENERATOR_VERSION) {
            world.fit_civic_crossings();
        }
        if since_epoch(version, LIBRARY_PRINT_REGION_GENERATOR_VERSION) {
            world.library_print = library_print::LibraryPrintAtlas::fit(&world);
            // Surgically evict only blocks overlapping fitted library print storefronts (`<= ~15`
            // buildings region-wide) instead of wiping thousands of warmed late-pipeline blocks.
            let print_entrances: Vec<Point> = world
                .library_print_rooms()
                .map(|room| room.entrance)
                .collect();
            for entrance in print_entrances {
                world.invalidate_lot_caches_in_world_bounds(
                    Point::new(entrance.x - 24, entrance.y - 24),
                    Point::new(entrance.x + 24, entrance.y + 24),
                );
            }
        }
        if since_epoch(version, POSTAL_COLLECTION_REGION_GENERATOR_VERSION) {
            let mut postal = std::mem::take(&mut world.postal_branches);
            postal.fit_collection(&mut world);
            world.postal_branches = postal;
        }
        if since_epoch(version, OILSEED_PRESS_REGION_GENERATOR_VERSION) {
            world.oilseed_presses = oilseed_presses::OilseedAtlas::fit(&world);
        }
        if since_epoch(version, CONSTRUCTION_MATERIALS_REGION_GENERATOR_VERSION) {
            world.construction = construction::ConstructionAtlas::fit(&world);
        }
        if since_epoch(version, PRESERVES_MARKET_REGION_GENERATOR_VERSION) {
            world.preserves_markets = preserves_market::PreservesMarketAtlas::fit(&world);
        }
        if since_epoch(version, RESIDENTIAL_FRONT_WALK_REGION_GENERATOR_VERSION) {
            world.residential_front_walks = Some(Default::default());
        }
        if since_epoch(version, CORNER_COMMONS_REGION_GENERATOR_VERSION) {
            world.corner_commons = Some(Default::default());
        }
        if since_epoch(version, DISTRICT_CANOPY_REGION_GENERATOR_VERSION) {
            world.district_canopy = district_canopy::DistrictCanopy::fit(&world);
        }
        if features.pcg_v2 {
            // Execute PCG v2 stages validated via StageDag::regional_siting().
            let _dag = StageDag::regional_siting().ok()?;
            let grain_pts: Vec<Point> =
                world.grain_elevators.sites().iter().map(|s| s.id).collect();
            let feed_pts: Vec<Point> = world.feed_mills.sites().iter().map(|s| s.id).collect();
            let ind_pts: Vec<Point> = world.industry.sites().iter().map(|s| s.id).collect();
            world.surface_rail =
                SurfaceRailNetwork::build(&world.atlas, &grain_pts, &feed_pts, &ind_pts);
            world.utilities =
                UtilitiesPass::new(true, world.specs.density.utility_spacings_m.clone());
        }
        if features.urban_planning_v1 {
            world.urban_plan = UrbanPlanAtlas::build_macro(seed, &world.atlas, &world.specs);
        }
        if features.venues_v2 {
            world.venues_v2 = VenuesV2Atlas::plan(&world, &world.specs);
        }
        if features.nts_micro {
            world.nts_micro = NtsMicroAtlas::plan(&world);
        }
        if features.megaprojects {
            let atlas_ref = &world.atlas;
            let use_relief = features.pcg_v2;
            let height_of = |p: Point| {
                if use_relief {
                    world.height_cm(p) as f32 * 0.01
                } else {
                    let _ = atlas_ref;
                    0.0
                }
            };
            world.megaprojects = MegaProjectAtlas::build(seed, &world.atlas, height_of);
        }
        if features.non_grid_towns {
            let reserved = world.megaprojects.reserved_obbs();
            let mut ng = NonGridTownAtlas::build_planned(
                seed,
                &world.atlas,
                &reserved,
                features.urban_planning_v1,
            );
            let spawn_pt = world.spawn();
            let outpost_id = world.objective.door;
            let spawn_bldg = world.building_id_at(spawn_pt);
            let base_kept = [Some(outpost_id), spawn_bldg];
            let kept_anchors: Vec<Point> = [Some(spawn_pt), Some(outpost_id), spawn_bldg]
                .into_iter()
                .flatten()
                .collect();
            ng.prune_buildings(|b| {
                let bx = b.obb.center[0];
                let bz = b.obb.center[1];
                // Short-circuit buildings far from the 2-3 session-pinned anchors (`v11c`):
                // avoids tens of millions of cross-layer `building_id_at` lookups across the state.
                if !kept_anchors.iter().any(|&a| {
                    (bx - f64::from(a.x)).abs() <= 200.0 && (bz - f64::from(a.y)).abs() <= 200.0
                }) {
                    return false;
                }
                let rad = b.obb.half_extents[0].hypot(b.obb.half_extents[1]) + 3.5;
                if [spawn_pt, outpost_id].into_iter().any(|a| {
                    let dx = bx - f64::from(a.x);
                    let dz = bz - f64::from(a.y);
                    dx * dx + dz * dz < rad * rad
                }) {
                    return true;
                }
                b.sample_points().into_iter().any(|[sx, sz]| {
                    let cx = sx.round() as i32;
                    let cz = sz.round() as i32;
                    (-1..=1).any(|dz| {
                        (-1..=1).any(|dx| {
                            world
                                .building_id_at(Point::new(cx + dx, cz + dz))
                                .is_some_and(|id| base_kept.contains(&Some(id)))
                        })
                    })
                })
            });
            let mut ng_start = spawn_pt;
            if let Some(town) = ng.towns().first() {
                'search: for r in 0..=32_i32 {
                    for dy in -r..=r {
                        for dx in -r..=r {
                            if dx.abs() != r && dy.abs() != r {
                                continue;
                            }
                            let pt = Point::new(town.center.x + dx, town.center.y + dy);
                            if pt.in_bounds()
                                && world.building_id_at(pt).is_none()
                                && !matches!(world.tile(pt).terrain, Terrain::Water | Terrain::Rock)
                                && !ng.point_blocked_by_building(pt, |_| false)
                                && ng.building_at_door_or_interior(pt).is_none()
                            {
                                ng_start = pt;
                                break 'search;
                            }
                        }
                    }
                }
            }
            let start_bldg = world.building_id_at(ng_start);
            world.non_grid_kept_ids = [Some(outpost_id), spawn_bldg, start_bldg];
            world.non_grid_start = ng_start;
            world.non_grid_towns = ng;
        }
        if features.urban_planning_v1 {
            let mut up = std::mem::take(&mut world.urban_plan);
            up.populate_third_places(&world);
            world.urban_plan = up;
        }
        if features.modular_variants_v1 {
            world.modular_variants = VariantAtlas::populate(seed, &world);
        }
        if features.non_grid_towns {
            let excl: Vec<(Point, Point)> = world
                .urban_plan
                .third_places()
                .iter()
                .map(ThirdPlaceSite::parcel_bounds)
                .chain(
                    world
                        .modular_variants
                        .sites()
                        .iter()
                        .map(|s| (s.min, s.max)),
                )
                .chain(
                    world
                        .nts_micro
                        .units()
                        .iter()
                        .filter(|u| !world.is_legacy_building_suppressed(u.id, None))
                        .map(|u| (u.min, u.max)),
                )
                .collect();
            if !excl.is_empty() {
                world.non_grid_towns.prune_buildings(|b| {
                    let ca = b.obb.angle_rad.cos().abs();
                    let sa = b.obb.angle_rad.sin().abs();
                    let hw = b.obb.half_extents[0];
                    let hd = b.obb.half_extents[1];
                    let hx = hw * ca + hd * sa + 1.8;
                    let hz = hw * sa + hd * ca + 1.8;
                    let bx = b.obb.center[0];
                    let bz = b.obb.center[1];
                    excl.iter().any(|&(mn, mx)| {
                        bx + hx > f64::from(mn.x)
                            && bx - hx < f64::from(mx.x)
                            && bz + hz > f64::from(mn.y)
                            && bz - hz < f64::from(mx.y)
                    })
                });
            }
        }

        // The snapshot contains the permanent sites, before the extra
        // approach roads are appended to the stitched network.
        if let Some(path) = cache_path
            && let Err(err) = save_region_cache(path, &world, computed_county_crossings.as_deref())
        {
            eprintln!(
                "[worldgen] failed to write regional cache {}: {err}",
                path.display()
            );
        }
        drop(build);

        world.discard_siting_plans();
        world.finish_post_siting_layers()?;
        Some(world)
    }

    #[inline(never)]
    fn from_cached_payload(
        atlas: RegionAtlas,
        version: u32,
        features: WorldFeatures,
        cached: CachedRegionPayload,
    ) -> Option<Self> {
        let seed = atlas.seed();
        let specs = WorldgenSpecs::load_embedded().ok()?;
        let snap = *cached.snapshot;
        let (non_grid_towns, non_grid_start, non_grid_kept_ids) =
            cached
                .non_grid
                .unwrap_or((NonGridTownAtlas::default(), snap.spawn, [None; 3]));
        let commercial =
            since_epoch(version, COMMERCIAL_BLOCK_REGION_GENERATOR_VERSION).then(|| {
                let mut c = commercial::CommercialBlocks::default();
                if since_epoch(version, OFFICE_STAFF_ACCESS_REGION_GENERATOR_VERSION) {
                    c.enable_staff_access();
                }
                c
            });
        let utilities = if features.pcg_v2 {
            UtilitiesPass::new(true, specs.density.utility_spacings_m.clone())
        } else {
            UtilitiesPass::default()
        };
        Some(Self {
            seed,
            version,
            features,
            atlas,
            stitched: cached.stitched,
            county_joins: snap.county_joins,
            farmsteads: snap.farmsteads,
            primary_plots: Default::default(),
            downtown_landmarks: snap.downtown_landmarks,
            public_courts: snap.public_courts,
            industry: snap.industry,
            factory_yards: snap.factory_yards,
            grain_elevators: snap.grain_elevators,
            feed_mills: snap.feed_mills,
            oilseed_presses: snap.oilseed_presses,
            construction: snap.construction,
            livestock_farms: snap.livestock_farms,
            market_receivers: snap.market_receivers,
            works: snap.works,
            civic: snap.civic.for_version(version),
            fringe: snap.fringe,
            estates: snap.estates,
            tracts: snap.tracts,
            highstreet: snap.highstreet,
            grocery_service_courts: snap.grocery_service_courts,
            preserves_markets: snap.preserves_markets,
            urban: snap.urban,
            bus: snap.bus,
            subway: snap.subway,
            subway_transfers: snap.subway_transfers,
            airports: snap.airports,
            airport_links: snap.airport_links,
            airport_passenger_halls: snap.airport_passenger_halls,
            airport_coaches: snap.airport_coaches,
            postal_branches: snap.postal_branches,
            library_print: snap.library_print,
            urban_verges: snap.urban_verges,
            district_canopy: snap.district_canopy,
            housing_mix: since_epoch(version, HOUSING_MIX_REGION_GENERATOR_VERSION)
                .then(HousingMix::default),
            attached: since_epoch(version, ATTACHED_HOMES_REGION_GENERATOR_VERSION)
                .then(AttachedCache::default),
            studios: snap.studios,
            transfers: snap.transfers,
            motels: Arc::new(snap.motels),
            hotels: snap.hotels,
            hall_hotels: snap.hall_hotels,
            zoning: snap.zoning,
            spawn: snap.spawn,
            objective: snap.objective,
            relay: snap.relay,
            parking: snap.parking,
            side_streets: snap.side_streets,
            commercial,
            furnished_houses: since_epoch(version, ROOM_FITOUT_REGION_GENERATOR_VERSION)
                .then(block_cache::HousePlans::default),
            clinical_reserves: snap.clinical_reserves,
            clinical_alcoves: snap.clinical_alcoves,
            ward_observations: snap.ward_observations,
            bank_branches: snap.bank_branches,
            bank_halls: snap.bank_halls,
            pottery_shops: snap.pottery_shops,
            medical_campuses: snap.medical_campuses,
            twin_cinema_access: snap.twin_cinema_access,
            urban_cinema_access: snap.urban_cinema_access,
            cinema_public_plans: snap.cinema_public_plans,
            residential_front_gardens: snap.residential_front_gardens,
            residential_front_walks: since_epoch(
                version,
                RESIDENTIAL_FRONT_WALK_REGION_GENERATOR_VERSION,
            )
            .then(Default::default),
            corner_commons: since_epoch(version, CORNER_COMMONS_REGION_GENERATOR_VERSION)
                .then(Default::default),
            neighborhood_halls: snap.neighborhood_halls,
            neighborhood_forecourts: snap.neighborhood_forecourts,
            vocational_sites: snap.vocational_sites,
            terrain_surfaces: Default::default(),
            ground_cache: Default::default(),
            river_street_ends: Default::default(),
            specs,
            layer_registry: LayerRegistry::standard(),
            county_bridges: cached.county_bridges,
            surface_rail: snap.surface_rail,
            venues_v2: snap.venues_v2,
            nts_micro: snap.nts_micro,
            megaprojects: cached.megaprojects.unwrap_or_default(),
            urban_plan: snap.urban_plan,
            modular_variants: snap.modular_variants,
            non_grid_towns,
            non_grid_start,
            non_grid_kept_ids,
            rural_parcels: RuralParcelsPass::new(seed, features.pcg_v2),
            utilities,
            transit_hooks: Default::default(),
            street_cache: streets::StreetCache::default(),
            access_cache: access::AccessCache::default(),
            default_urban_ribbons: OnceLock::new(),
            default_outer_rural_villages: OnceLock::new(),
            default_town_sku_interiors: OnceLock::new(),
            survey_facilities: OnceLock::new(),
            plaza_elevation_index: OnceLock::new(),
            citadel_state: None,
            landmark_sites: OnceLock::new(),
            landmarks_catalog: OnceLock::new(),
            legacy_non_grid_overlaps: RwLock::new(FxHashMap::default()),
            block_v2_ground: Default::default(),
            lots_cache: Default::default(),
            live_lots_cache: Default::default(),
            retained_lots_cache: Default::default(),
            site_oracle: crate::site_oracle::SiteOracleReport::pending(seed, version),
        })
    }

    /// Siting can request a lot before a later reservation removes its
    /// frontage, row, cottage or service walk. Retire all provisional
    /// decisions together, even in worlds without extra connector roads.
    /// A restored snapshot already starts with these plans empty.
    fn discard_siting_plans(&mut self) {
        self.clear_lot_caches();
        if let Some(mix) = &self.housing_mix {
            mix.clear();
        }
        if let Some(rows) = &self.attached {
            rows.clear();
        }
        if let Some(sides) = &self.side_streets {
            sides.clear_plans();
        }
        if let Some(zones) = &self.zoning {
            zones.clear_plans();
        }
        if let Some(blocks) = &mut self.commercial {
            blocks.clear_plans();
        }
        self.primary_plots = Default::default();
        self.furnished_houses = self.furnished_houses.take().map(|_| Default::default());
        self.residential_front_walks = self
            .residential_front_walks
            .take()
            .map(|_| Default::default());
        self.corner_commons = self.corner_commons.take().map(|_| Default::default());
    }

    fn finish_post_siting_layers(&mut self) -> Option<()> {
        let mut extra_legs: Vec<(Point, Point, i32)> = Vec::new();
        if self.features.megaprojects {
            extra_legs.extend(self.megaprojects.connector_legs());
        }
        if self.features.geology_v3 {
            let citadel_plan = crate::citadel::peak_castle_for_seed(self.seed);
            let approach = crate::citadel::plan_citadel_approach_road(&citadel_plan, &self.atlas);
            extra_legs.extend(approach.road_legs());
            self.citadel_state = Some(Box::new((citadel_plan, approach)));
        }
        if !extra_legs.is_empty()
            && let Some(roads) = self.stitched.as_mut()
        {
            roads.extend_extra_legs(self.atlas.rivers(), extra_legs);
        }

        // Base towns and highways retain their serialized identities.
        // Join their live street geometry after both have been restored.
        self.street_cache.gateways = streets::GatewayIndex::build(self);
        // Surveying landmarks can sample the provisional terrain. Cold
        // generation and restoration both start the final grade here,
        // after every connector and building reservation is in place.
        if self.features.non_grid_towns {
            self.fit_railway();
            self.fit_transport_crossings();
            self.terrain_surfaces = surface_height::TerrainCache::fitted();
        }
        self.fit_bridge_approaches();
        self.site_oracle = crate::site_oracle::compile_and_validate_regional(self);
        self.site_oracle.validate().ok()?;
        Some(())
    }

    pub fn postal_branches(&self) -> impl Iterator<Item = &PostalBranch> {
        self.postal_branches.branches()
    }

    pub fn postal_branch(&self, id: Point) -> Option<&PostalBranch> {
        self.postal_branches.get(id)
    }

    fn fit_neighborhood_halls(&mut self) {
        let tracts = self.settlement_tracts().iter().flat_map(|site| {
            site.parcels.iter().filter_map(|parcel| {
                self.neighborhood_hall_candidate(site.tier, parcel, |point| site.tile(point))
            })
        });
        let urban = self.urban_districts().iter().flat_map(|site| {
            site.parcels.iter().filter_map(|parcel| {
                if self.version >= DEEP_CIVIC_PARCEL_REGION_GENERATOR_VERSION
                    && let Some(bounds) = site.deeper_service_bounds(parcel, |point| {
                        site.tile(point) == Some(TractTile::Meadow)
                            && self.urban_verge_plant_at(point).is_none()
                            && !self.parking_pavement_at(point)
                            && self.building_id_at(point).is_none()
                            && {
                                let tile = self.tile(point);
                                tile.terrain == Terrain::Grass && tile.feature.is_none()
                            }
                    })
                {
                    let mut deeper = parcel.clone();
                    (deeper.min, deeper.max) = bounds;
                    if let Some(fit) =
                        self.neighborhood_hall_candidate(site.tier, &deeper, |point| {
                            site.tile(point)
                        })
                        && fit.plan.storeys == 2
                        && fit
                            .plan
                            .tiles
                            .iter()
                            .any(|&point| !tract::site::within(point, parcel.min, parcel.max))
                    {
                        return Some(fit);
                    }
                }
                self.neighborhood_hall_candidate(site.tier, parcel, |point| site.tile(point))
            })
        });
        let mut candidates: BTreeMap<_, _> = tracts
            .chain(urban)
            .map(|fit| (fit.hall.entrance, fit))
            .collect();
        for parcel in self
            .tracts
            .service_parcels_mut()
            .chain(self.urban.service_parcels_mut())
        {
            if let Some(fit) = candidates.remove(&parcel.id) {
                (parcel.min, parcel.max) = fit.bounds;
                parcel.plan = Some(fit.plan);
                self.neighborhood_halls.insert(parcel.id, fit.hall);
            }
        }
    }

    fn neighborhood_hall_candidate(
        &self,
        tier: SettlementKind,
        parcel: &TractParcel,
        surface: impl Fn(Point) -> Option<TractTile>,
    ) -> Option<FittedNeighborhoodHall> {
        use crate::RoomKind::{Bath, Meeting, Staff};
        let former = parcel.plan_ref()?;
        if parcel.kind != TractParcelKind::Service
            || former.kind != BuildingKind::Civic
            || former.storeys != 1
            || former.civic_venue().is_some()
            || ![Bath, Meeting, Staff]
                .into_iter()
                .all(|room| former.room_tiles.iter().any(|&(_, kind)| kind == room))
        {
            return None;
        }
        let clear = |point, occupies_floor: bool| {
            let open_surface = match surface(point) {
                Some(TractTile::Lawn | TractTile::Meadow) => true,
                Some(TractTile::Path | TractTile::Sidewalk) => !occupies_floor,
                _ => false,
            };
            if !open_surface || occupies_floor && self.parking_pavement_at(point) {
                return false;
            }
            let tile = self.tile(point);
            (tile.terrain == Terrain::Grass || !occupies_floor && tile.terrain == Terrain::Pavement)
                && tile.feature.is_none()
                && self.building_id_at(point).is_none()
        };
        neighborhood_hall::fit(self.seed, self.version, tier, parcel, clear).map(|(plan, hall)| {
            FittedNeighborhoodHall {
                plan,
                hall,
                bounds: (parcel.min, parcel.max),
            }
        })
    }

    /// Retained civic service sites with a fitted public hall and separate records space.
    pub fn neighborhood_halls(&self) -> impl Iterator<Item = &NeighborhoodHall> {
        self.neighborhood_halls.values()
    }

    pub fn neighborhood_hall(&self, entrance: Point) -> Option<&NeighborhoodHall> {
        self.neighborhood_halls.get(&entrance)
    }

    fn fit_neighborhood_forecourts(&mut self) {
        let tracts = self.settlement_tracts().iter().flat_map(|site| {
            site.parcels.iter().filter_map(|parcel| {
                self.neighborhood_forecourt_candidate(parcel, |point| site.tile(point))
            })
        });
        let urban = self.urban_districts().iter().flat_map(|site| {
            site.parcels.iter().filter_map(|parcel| {
                self.neighborhood_forecourt_candidate(parcel, |point| site.tile(point))
            })
        });
        let fits: BTreeMap<_, _> = tracts.chain(urban).map(|fit| (fit.hall, fit)).collect();
        for parcel in self
            .tracts
            .service_parcels_mut()
            .chain(self.urban.service_parcels_mut())
        {
            if let Some(fit) = fits.get(&parcel.id) {
                parcel.path = (fit.min, fit.max);
            }
        }
        self.neighborhood_forecourts = fits;
    }

    fn neighborhood_forecourt_candidate(
        &self,
        parcel: &TractParcel,
        surface: impl Fn(Point) -> Option<TractTile>,
    ) -> Option<NeighborhoodForecourt> {
        let hall = self.neighborhood_hall(parcel.id)?;
        let [dx, dy] = hall.forward;
        neighborhood_hall::forecourt::fit(hall, parcel, |point| {
            let distance = (point.x - hall.entrance.x) * dx + (point.y - hall.entrance.y) * dy;
            let center = Point::new(
                hall.entrance.x + distance * dx,
                hall.entrance.y + distance * dy,
            );
            matches!(surface(point), Some(TractTile::Lawn | TractTile::Meadow))
                && self.urban_verge_plant_at(point).is_none()
                && !self.parking_pavement_at(point)
                && self.building_id_at(point).is_none()
                && self
                    .atlas
                    .sample(point)
                    .zip(self.atlas.sample(center))
                    .is_some_and(|(side, axis)| !side.water && side.elevation_m == axis.elevation_m)
                && {
                    let tile = self.tile(point);
                    tile.terrain == Terrain::Grass && tile.feature.is_none()
                }
        })
    }

    pub fn neighborhood_forecourts(&self) -> impl Iterator<Item = &NeighborhoodForecourt> {
        self.neighborhood_forecourts.values()
    }

    pub fn neighborhood_forecourt(&self, hall: Point) -> Option<&NeighborhoodForecourt> {
        self.neighborhood_forecourts.get(&hall)
    }

    pub fn neighborhood_forecourts_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> Vec<&NeighborhoodForecourt> {
        let min = coord.origin();
        let max = Point::new(min.x + CHUNK_SIZE, min.y + CHUNK_SIZE);
        self.neighborhood_forecourts()
            .filter(|fit| {
                fit.min.x < max.x && fit.max.x > min.x && fit.min.y < max.y && fit.max.y > min.y
            })
            .collect()
    }

    /// Public green spaces fitted to the commons of occupied, road-connected blocks.
    pub fn neighborhood_parks(&self) -> impl Iterator<Item = &NeighborhoodPark> {
        self.settlement_tracts()
            .iter()
            .filter_map(|site| site.park.as_ref())
            .chain(self.urban_districts().iter().flat_map(UrbanDistrict::parks))
    }

    pub fn neighborhood_park_at(&self, point: Point) -> Option<&NeighborhoodPark> {
        self.neighborhood_parks()
            .find(|park| park.tile(point).is_some())
    }

    pub const fn seed(&self) -> u64 {
        self.seed
    }
    pub const fn version(&self) -> u32 {
        self.version
    }
    pub const fn features(&self) -> WorldFeatures {
        self.features
    }
    pub const fn spawn(&self) -> Point {
        self.spawn
    }
    pub const fn first_outpost(&self) -> Point {
        self.objective.door
    }
    pub const fn supply(&self) -> Point {
        self.objective.service
    }
    pub const fn relay(&self) -> Point {
        self.relay
    }
    pub fn atlas(&self) -> &RegionAtlas {
        &self.atlas
    }

    pub fn farmsteads(&self) -> &[FarmsteadSite] {
        self.farmsteads.as_ref().map_or(&[], FarmsteadAtlas::sites)
    }

    pub fn livestock_farms(&self) -> &[LivestockFarm] {
        self.livestock_farms.sites()
    }

    pub fn livestock_farm(&self, id: Point) -> Option<&LivestockFarm> {
        self.livestock_farms().iter().find(|site| site.id == id)
    }

    pub fn livestock_farm_at(&self, point: Point) -> Option<(&LivestockFarm, LivestockTile)> {
        self.livestock_farms.at(point)
    }

    pub fn livestock_farms_in_chunk(
        &self,
        chunk: ChunkCoord,
    ) -> impl Iterator<Item = &LivestockFarm> {
        self.livestock_farms.in_chunk(chunk)
    }

    pub fn feed_mills(&self) -> &[FeedMill] {
        self.feed_mills.sites()
    }

    pub fn feed_mill(&self, id: Point) -> Option<&FeedMill> {
        self.feed_mills().iter().find(|site| site.id == id)
    }

    pub fn feed_mill_at(&self, point: Point) -> Option<(&FeedMill, FeedTile)> {
        self.feed_mills.at(point)
    }

    pub fn feed_mills_in_chunk(&self, chunk: ChunkCoord) -> impl Iterator<Item = &FeedMill> {
        self.feed_mills.in_chunk(chunk)
    }

    pub fn oilseed_presses(&self) -> &[OilseedPress] {
        self.oilseed_presses.sites()
    }

    pub fn oilseed_press(&self, id: Point) -> Option<&OilseedPress> {
        self.oilseed_presses().iter().find(|site| site.id == id)
    }

    pub fn oilseed_for_mill(&self, id: Point) -> Option<&OilseedPress> {
        self.oilseed_presses().iter().find(|site| site.mill == id)
    }

    pub fn oilseed_at(&self, point: Point) -> Option<(&OilseedPress, OilseedTile)> {
        self.oilseed_presses.at(point)
    }

    pub fn oilseed_in_chunk(&self, chunk: ChunkCoord) -> impl Iterator<Item = &OilseedPress> {
        self.oilseed_presses.in_chunk(chunk)
    }

    pub fn construction_pairs(&self) -> &[ConstructionPair] {
        self.construction.pairs()
    }

    pub fn construction_pair(&self, id: Point) -> Option<&ConstructionPair> {
        self.construction_pairs()
            .iter()
            .find(|pair| pair.reclamation.id == id || pair.precast.id == id)
    }

    pub fn construction_at(
        &self,
        point: Point,
    ) -> Option<(&ConstructionPair, &ConstructionYard, ConstructionTile)> {
        self.construction.at(point)
    }

    pub fn construction_in_chunk(
        &self,
        chunk: ChunkCoord,
    ) -> impl Iterator<Item = (&ConstructionPair, &ConstructionYard)> {
        self.construction.in_chunk(chunk)
    }

    pub fn grain_elevators(&self) -> &[GrainElevator] {
        self.grain_elevators.sites()
    }

    pub fn grain_elevator(&self, id: Point) -> Option<&GrainElevator> {
        self.grain_elevators().iter().find(|site| site.id == id)
    }

    pub fn grain_elevator_at(&self, point: Point) -> Option<(&GrainElevator, GrainTile)> {
        self.grain_elevators.at(point)
    }

    pub fn grain_elevators_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = &GrainElevator> {
        self.grain_elevators.in_chunk(coord)
    }

    pub fn public_courts(&self) -> &[PublicCourt] {
        self.public_courts.all()
    }

    pub fn courts_in_chunk(&self, coord: ChunkCoord) -> Vec<PublicCourt> {
        self.public_courts.in_chunk(coord).collect()
    }

    pub fn market_pavilions(&self) -> &[MarketPavilion] {
        self.public_courts.market_pavilions()
    }

    pub fn market_pavilion(&self, id: Point) -> Option<&MarketPavilion> {
        self.public_courts.market_pavilion(id)
    }

    pub fn market_pavilion_at(&self, point: Point) -> Option<&MarketPavilion> {
        self.public_courts.market_pavilion_at(point)
    }

    pub fn market_pavilions_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = &MarketPavilion> {
        self.public_courts.market_pavilions_in_chunk(coord)
    }

    pub fn market_receivers(&self) -> &[MarketReceiving] {
        self.market_receivers.all()
    }

    pub fn market_receiving(&self, court: Point) -> Option<&MarketReceiving> {
        self.market_receivers.get(court)
    }

    pub fn market_receiving_at(
        &self,
        point: Point,
    ) -> Option<(&MarketReceiving, MarketReceivingTile)> {
        self.market_receivers.at(point)
    }

    pub fn market_receivers_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = &MarketReceiving> {
        self.market_receivers.in_chunk(coord)
    }

    pub fn industrial_sites(&self) -> &[IndustrialSite] {
        self.industry.sites()
    }

    pub fn industrial_sites_in_chunk(&self, coord: ChunkCoord) -> Vec<IndustrialSite> {
        self.industry.in_chunk(coord).collect()
    }

    pub fn industrial_site_at(&self, point: Point) -> Option<IndustrialSite> {
        self.industry.at(point).map(|(site, _)| site)
    }

    /// County centerline entries and their dry, parcel-safe approaches.
    /// Archived generators do not plan county approaches.
    pub fn county_connections(&self) -> &[CountyConnection] {
        self.county_joins
            .as_ref()
            .map_or(&[], |joins| &joins.entries)
    }

    /// An exact cardinal tile path for a single projected inter-settlement link.
    pub fn road_link_route(&self, from: u32, to: u32) -> Option<Vec<Point>> {
        self.stitched.as_ref()?.route(from, to, usize::MAX)
    }
    /// The physical width of this particular stitched road, including narrowed approaches.
    pub fn road_link_covers(&self, from: u32, to: u32, p: Point) -> bool {
        self.stitched
            .as_ref()
            .is_some_and(|r| r.link_covers(from, to, p))
    }

    /// Select a reproducible low-tier settlement departure for native survey.
    pub fn survey_route(&self) -> Option<SurveyRoute> {
        let roads = self.stitched.as_ref()?;
        let sites: FxHashMap<_, _> = self
            .atlas
            .settlements()
            .iter()
            .map(|site| (site.id, *site))
            .collect();
        let mut best = None;
        for link in self.atlas.roads() {
            for (from, to) in [(link.from, link.to), (link.to, link.from)] {
                let site = sites[&from];
                if !matches!(site.kind, SettlementKind::Town | SettlementKind::Village) {
                    continue;
                }
                let points = roads.route(from, to, 3_201)?;
                let Some((score, candidate)) = self.survey_candidate(site, points) else {
                    continue;
                };
                if best.as_ref().is_none_or(|(previous, _)| score > *previous) {
                    best = Some((score, candidate));
                }
            }
        }
        best.map(|(_, candidate)| candidate)
    }

    pub fn metro_survey_route(&self) -> Option<SurveyRoute> {
        metro_survey::metro_survey(self)
    }

    pub fn downtown_survey_route(&self) -> Option<SurveyRoute> {
        downtown_survey::route(self)
    }

    pub fn regional_journey(&self) -> Option<RegionalJourney> {
        journey::plan(self)
    }

    fn survey_candidate(
        &self,
        site: Settlement,
        mut points: Vec<Point>,
    ) -> Option<(SurveyRank, SurveyRoute)> {
        let radius_squared = i64::from(site.radius).pow(2);
        let edge = points
            .iter()
            .position(|&point| distance_squared(point, site.center) > radius_squared)?;
        let minimum_end = (edge + 420).max(800);
        if points.len() <= minimum_end + 60 {
            return None;
        }
        // Probe on the outbound segment. Prefer a crossing with dry land on
        // both sides; reserve time for the camera to see the landscape beyond it.
        let first_water = (edge + 45..points.len() - 200).find(|&index| {
            self.atlas
                .sample(points[index])
                .is_some_and(|sample| sample.water)
        });
        let last_water = first_water.map(|index| {
            (index..points.len())
                .take_while(|&index| {
                    self.atlas
                        .sample(points[index])
                        .is_some_and(|sample| sample.water)
                })
                .last()
                .unwrap_or(index)
        });
        let crossing = first_water
            .zip(last_water)
            .map(|(first, last)| (first + last) / 2);
        let desired_end = last_water.map_or(minimum_end, |last| minimum_end.max(last + 160));
        let end = (desired_end..points.len()).find(|&index| {
            self.atlas
                .sample(points[index])
                .is_some_and(|sample| !sample.water && sample.settlement.is_none())
        })?;
        let farmland = points[edge..end]
            .iter()
            .step_by(30)
            .filter(|&&point| {
                self.atlas
                    .sample(point)
                    .is_some_and(|sample| sample.land_use == LandUse::Cropland)
            })
            .count();
        let score = SurveyRank {
            bridge: crossing.is_some(),
            fields: farmland > 0,
            town: site.kind == SettlementKind::Town,
            field_samples: farmland.min(24),
            length: Reverse(end),
        };
        points.truncate(end + 1);
        let kind = if site.kind == SettlementKind::Town {
            "Town"
        } else {
            "Village"
        };
        let result = SurveyRoute {
            start: site.center,
            end: points[end],
            label: format!("{kind} {} to the countryside", site.id),
            settlement: site.id,
            edge: points[edge],
            bridge: crossing.map(|index| points[index]),
            points,
        };
        Some((score, result))
    }

    /// Build a chunk's `EcologyChunk` wired to `RegionalWorld`'s climate lattice and RON biome specs.
    pub fn ecology_chunk(&self, coord: ChunkCoord) -> crate::ecology::EcologyChunk {
        let can_fringe =
            self.features.pcg_v2 || self.version >= WOODLAND_FLOOR_REGION_GENERATOR_VERSION;
        crate::ecology::EcologyChunk::generate_with_climate_and_specs(
            self.seed,
            self.version,
            coord,
            |point| point.in_bounds().then(|| self.tile(point)),
            |point| can_fringe && self.atlas.is_unsettled_dry_ground(point),
            Some(&self.specs),
            |point| {
                self.climate_at(point, 180)
                    .map_or((500, 550), |c| (c.base.temperature, c.base.moisture))
            },
        )
    }

    pub fn tile(&self, point: Point) -> Tile {
        let mut scratch = TileScratch::for_point();
        self.resolve_tile(point, &mut scratch)
    }

    /// Unified single-source tile resolution core shared by `RegionalWorld::tile(p)`
    /// and `RegionalWorld::chunk(c)`, eliminating all point-vs-chunk drift.
    pub(crate) fn resolve_tile(&self, point: Point, scratch: &mut TileScratch<'_>) -> Tile {
        let tile = self.resolve_unfitted_corner_tile(point, scratch, DistrictPaving::Keep);
        if tile.terrain != Terrain::Grass || tile.feature.is_some() {
            return tile;
        }
        let corner_paved = if let Some(commons) = &scratch.commons {
            commons
                .iter()
                .any(|site| site.tile(point).is_some_and(corner_paving))
        } else {
            self.corner_commons_at(point)
                .is_some_and(|(_, role)| corner_paving(role))
        };
        if corner_paved {
            Tile {
                terrain: Terrain::Pavement,
                ..tile
            }
        } else {
            tile
        }
    }

    pub(super) fn unfitted_corner_tile(&self, point: Point) -> Tile {
        let mut scratch = TileScratch::for_point();
        self.resolve_unfitted_corner_tile(point, &mut scratch, DistrictPaving::Keep)
    }

    /// Resolve the ground and its fittings after accounting for buildings,
    /// studios and other projected sites. Parcel surveys can rule out lots
    /// across a whole footprint before materializing its detailed surfaces.
    fn base_tile(
        &self,
        point: Point,
        sample: RegionSample,
        lot: Option<BuildingLot>,
        paving: DistrictPaving,
    ) -> Tile {
        let ground = self.compose(point, sample, lot);
        // Away from river ends, district yards, driveways and footpaths
        // can turn bare grass into paving (including a parked bay). Both
        // outcomes expose the same grass under the replacing street.
        // Preserve natural banks and every pre-existing fixture.
        if paving == DistrictPaving::Replaced
            && sample.settlement.is_some()
            && ground.terrain == Terrain::Grass
            && ground.feature.is_none()
            && !self.atlas.is_riparian_reserve(point)
        {
            return ground;
        }
        let tile = self.finished_district_tile(point, sample, ground);
        if self.features.pcg_v2 {
            self.rural_parcels
                .apply_to_natural_tile_with_sample(&self.atlas, point, sample, tile)
        } else {
            tile
        }
    }

    fn resolve_unfitted_corner_tile(
        &self,
        point: Point,
        scratch: &mut TileScratch<'_>,
        paving: DistrictPaving,
    ) -> Tile {
        let Some(sample) = self.atlas.sample(point) else {
            return outside();
        };
        if let Some(ground) = self.venue_ground(point) {
            return ground.tile(point, sample.elevation_m);
        }
        if let Some(studios) = &scratch.studios {
            if let Some(tile) = studios
                .iter()
                .find(|s| s.site.contains(point))
                .and_then(|s| {
                    let plan = self.studios.cached_plan(self.seed, s);
                    s.tile_with_plan(&plan, point, sample.elevation_m)
                })
            {
                return tile;
            }
        } else if let Some(b) = self.studio_at_envelope(point) {
            let plan = self.studios.cached_plan(self.seed, b);
            if let Some(tile) = b.tile_with_plan(&plan, point, sample.elevation_m) {
                return tile;
            }
        }
        if let Some(tile) = self
            .layer_registry
            .remaining_tile(self, point, sample.elevation_m)
        {
            return tile;
        }
        let lot = sample
            .settlement
            .and_then(|anchor| self.resolve_lot_at(point, anchor));
        self.base_tile(point, sample, lot, paving)
    }

    #[inline]
    fn block_v2_ground_info(
        &self,
        district: District,
        anchor: Settlement,
        block: Block,
    ) -> crate::district::BlockV2GroundInfo {
        self.block_v2_ground
            .get_or_insert((anchor.id, block.key), || {
                district.block_v2_ground_info(block, |p| self.atlas.base_height_cm(p))
            })
    }

    #[inline]
    pub(super) fn district_ground_fast(&self, point: Point, anchor: Settlement) -> Ground {
        let district = self.district(anchor);
        let block = district.block_at(point);
        if self.features.pcg_v2 {
            let info = self.block_v2_ground_info(district, anchor, block);
            district.ground_v2_with_info(block, point, info)
        } else {
            district.ground(block, point)
        }
    }

    fn resolve_lot_at(&self, point: Point, anchor: Settlement) -> Option<BuildingLot> {
        let district = self.district(anchor);
        let block = district.block_at(point);
        let ground = if self.features.pcg_v2 {
            let info = self.block_v2_ground_info(district, anchor, block);
            district.ground_v2_with_info(block, point, info)
        } else {
            district.ground(block, point)
        };
        if ground != Ground::Yard {
            return None;
        }
        let lots = self.live_lots_for_block(district, block, anchor);
        lots.iter().copied().find(|lot| lot.contains(point))
    }

    pub fn building_id_at(&self, point: Point) -> Option<Point> {
        if let Some(ground) = self.venue_ground(point) {
            return ground.owner();
        }
        self.unreserved_building_id(point)
    }

    fn unreserved_building_id(&self, point: Point) -> Option<Point> {
        if let Some(id) = self.layer_registry.remaining_building(self, point) {
            return Some(id);
        }
        if let Some(studio) = self.studio_building_at(point) {
            return Some(studio.site.entrance);
        }
        if self.urban.donor_at(point).is_some() || self.tracts.donor_at(point).is_some() {
            return None;
        }
        if !RegionAtlas::contains(point) {
            return None;
        }
        self.district_lot_at(point)
            .map(|lot| lot.door)
            .or_else(|| self.farmsteads.as_ref()?.building_id_at(point))
    }

    /// Access to a fitted two-storey shop and its dwelling, including shared sales entrances.
    /// A front lobby can use an existing street crossing if its sidewalk is across the road.
    pub fn shop_access_at(&self, building_door: Point) -> Option<ShopAccess> {
        let anchor = self.atlas.catchment_at(building_door)?;
        let lot = self.lot_at(building_door, anchor)?;
        (lot.door == building_door).then_some(())?;
        self.accessible_shop(lot, anchor)
            .or_else(|| self.shop_front_crossing(lot, anchor))
    }

    /// District street-centerline block bounds containing a fitted shop (maximum exclusive).
    pub fn shop_block_bounds_at(&self, building_door: Point) -> Option<(Point, Point)> {
        let anchor = self.atlas.catchment_at(building_door)?;
        let lot = self.lot_at(building_door, anchor)?;
        if lot.door != building_door || lot.shop_access().is_none() {
            return None;
        }
        let block = self.district(anchor).block_at(building_door).rect;
        Some((block.min, block.max))
    }

    /// The v19 side-passage seed draw for a fitted shop, including archived plans.
    pub fn shop_side_passage_selected_at(&self, building_door: Point) -> Option<bool> {
        let anchor = self.atlas.catchment_at(building_door)?;
        let lot = self.lot_at(building_door, anchor)?;
        (lot.door == building_door).then_some(())?;
        lot.shop_side_passage_selected(self.seed)
    }

    /// Address-selected v33 candidate before the street fit; other draws keep the v19 selection.
    pub fn shop_after_hours_candidate_at(&self, building_door: Point) -> Option<ShopAccessKind> {
        let anchor = self.atlas.catchment_at(building_door)?;
        let lot = self.lot_at(building_door, anchor)?;
        (lot.door == building_door).then_some(())?;
        if lot.shop_access()?.is_transverse_rear_court() {
            return Some(ShopAccessKind::ExteriorStair);
        }
        Some(lot.fit_after_hours_shop(self.seed)?.shop_access()?.kind)
    }

    /// Floors eligible for the vestibule variant at a selected infill entrance.
    /// A zero mask records a seed-selected parcel whose paired floors do not fit.
    /// Older region versions can be queried to evaluate their original parcels.
    pub fn walkup_candidate_levels(&self, entrance: Point) -> Option<u16> {
        let anchor = self.atlas.catchment_at(entrance)?;
        let lot = self.lot_at(entrance, anchor)?;
        if lot.door != entrance {
            return None;
        }
        lot.walkup_vestibule_levels(self.seed)
    }

    /// Occupied by a fitted house's ground-floor furnishings, even outside the resident window.
    pub fn detached_ground_fixture_at(&self, point: Point) -> bool {
        self.fringe.fixture_at(point)
            || (self.version >= DETACHED_HOUSE_REGION_GENERATOR_VERSION
                && self.district_lot_at(point).is_some_and(|lot| {
                    lot.is_fitted_detached()
                        && lot.plan().props.iter().any(|prop| prop.point == point)
                }))
    }

    /// Fitted fixtures and openings that block ground traversal.
    pub fn ground_detail_blocks_at(&self, point: Point) -> bool {
        self.public_tree_at(point).is_some() || self.non_canopy_ground_detail_blocks_at(point)
    }

    pub(super) fn non_canopy_ground_detail_blocks_at(&self, point: Point) -> bool {
        self.unfitted_corner_ground_blocks_at(point)
            || self
                .corner_commons_at(point)
                .is_some_and(|(_, role)| role.blocks())
    }

    pub(super) fn unfitted_corner_ground_blocks_at(&self, point: Point) -> bool {
        if let Some(ground) = self.venue_ground(point) {
            return ground.blocks(point);
        }
        if self.layer_registry.remaining_blocks(self, point) {
            return true;
        }
        if self.frontage_operation_blocks_at(point) {
            return true;
        }
        if self
            .farm_work_court_at(point)
            .is_some_and(|court| court.bench == point)
        {
            return true;
        }
        if let Some(studio) = self.studio_building_at(point) {
            let plan = self.studios.cached_plan(self.seed, studio);
            return studio.blocks_ground_with_plan(&plan, point);
        }
        if self.version < CELLAR_REGION_GENERATOR_VERSION {
            return self.detached_ground_fixture_at(point);
        }
        let Some(lot) = self.district_lot_at(point) else {
            return false;
        };
        if let Some(cache) = &self.furnished_houses
            && (lot.is_single_house_candidate()
                || self.version >= FOCAL_FURNITURE_REGION_GENERATOR_VERSION
                    && lot.frontage_kind() == crate::BuildingKind::Apartment)
        {
            let plan = cache.get(self, lot, self.select_cellar(lot));
            return plan.props.iter().any(|p| p.point == point)
                || plan.domestic_blocks_at(0, point)
                || plan
                    .resolved_storeys
                    .as_ref()
                    .and_then(|s| s.floor(0))
                    .is_some_and(|f| f.cell(point) == Some(FloorCellKind::Opening));
        }
        if self.version >= FITTED_WORKSHOP_EQUIPMENT_REGION_GENERATOR_VERSION
            && lot.has_fitted_workshop()
            && let Some(cache) = &self.furnished_houses
        {
            return cache
                .get(self, lot, self.select_cellar(lot))
                .resolved_storeys
                .as_ref()
                .and_then(|s| s.floor(0))
                .is_some_and(|floor| {
                    floor.cell(point) == Some(FloorCellKind::Opening)
                        || floor.props.iter().any(|prop| {
                            prop.point == point && prop.role == crate::PropRole::MachineFrame
                        })
                });
        }
        if self.version >= SHOP_ACCESS_REGION_GENERATOR_VERSION
            && let Some(blocks) = lot.shop_fixture_blocks(point, self.version)
        {
            return blocks;
        }
        if let Some(blocks) = lot.attached_fixture(point) {
            return blocks;
        }
        if let Some(blocks) = lot.housing_mix_ground_fixture(point) {
            return blocks;
        }
        let cellar_selected = self.select_cellar(lot);
        let fitted = lot.is_fitted_detached() || lot.storefront().is_some();
        if !cellar_selected && !fitted {
            return false;
        }
        let plan = self.plan_lot(lot, cellar_selected);
        (fitted && plan.props.iter().any(|prop| prop.point == point))
            || plan
                .resolved_storeys
                .as_ref()
                .and_then(|storeys| storeys.floor(0))
                .is_some_and(|floor| floor.cell(point) == Some(FloorCellKind::Opening))
    }

    fn select_cellar(&self, lot: BuildingLot) -> bool {
        self.version >= CELLAR_REGION_GENERATOR_VERSION
            && lot.door != self.objective.door
            && sample(self.seed, CELLAR_PARCEL, lot.door.x, lot.door.y) % 100 < lot.cellar_chance()
    }

    fn plan_lot(&self, lot: BuildingLot, cellar_selected: bool) -> BuildingPlan {
        if let Some(cache) = &self.furnished_houses
            && (lot.is_single_house_candidate()
                || self.version >= FOCAL_FURNITURE_REGION_GENERATOR_VERSION
                    && (lot.frontage_kind() == crate::BuildingKind::Apartment
                        || lot.has_fitted_shop())
                || self.version >= FITTED_WORKSHOP_EQUIPMENT_REGION_GENERATOR_VERSION
                    && lot.has_fitted_workshop())
        {
            return cache.get(self, lot, cellar_selected).as_ref().clone();
        }
        let mut plan = self.base_lot(lot, cellar_selected);
        self.fit_roof_service(&mut plan);
        plan
    }

    fn fit_roof_service(&self, plan: &mut BuildingPlan) {
        if self.version >= ROOF_SERVICE_REGION_GENERATOR_VERSION
            && let Some(roof) = crate::storeys::roof_service::fit(plan)
            && let Some(storeys) = &mut plan.resolved_storeys
        {
            storeys.stairs.push(roof.stair);
            storeys.floors.push(roof.deck);
        }
    }

    /// Ordinary district workshop with a fitted entry, work bay and loft.
    pub fn has_fitted_workshop_at(&self, entrance: Point) -> bool {
        self.version >= FITTED_WORKSHOP_EQUIPMENT_REGION_GENERATOR_VERSION
            && self
                .district_lot_at(entrance)
                .is_some_and(|lot| lot.door == entrance && lot.has_fitted_workshop())
    }

    fn base_lot(&self, lot: BuildingLot, cellar_selected: bool) -> BuildingPlan {
        let mut plan = lot.plan();
        if let Some(slots) = lot.street_washroom(self.version)
            && let Some(floor) = plan
                .resolved_storeys
                .as_deref_mut()
                .and_then(|s| s.floors.iter_mut().find(|f| f.level == 0))
        {
            floor.props.extend(slots);
            plan.props.extend(slots);
        }
        if cellar_selected
            && plan
                .tiles
                .iter()
                .all(|&point| self.atlas.is_dry_ground(point))
        {
            if self.features.pcg_v2 {
                let min_wt = plan
                    .tiles
                    .iter()
                    .map(|&p| self.atlas.water_table_depth_cm(p))
                    .min()
                    .unwrap_or(0);
                cellar::fit_with_water_table(self.seed, &mut plan, min_wt);
            } else {
                cellar::fit(self.seed, &mut plan);
            }
        }
        if self.version >= FITTED_WORKSHOP_EQUIPMENT_REGION_GENERATOR_VERSION {
            lot.fit_workshop_equipment(self.seed, &mut plan);
        }
        if self.features.pcg_v2
            && let Some(storeys) = plan.resolved_storeys.take()
        {
            plan.resolved_storeys = Some(Box::new(storeys.to_thin_edge_topology()));
        }
        plan
    }

    fn district_lot_at(&self, point: Point) -> Option<BuildingLot> {
        self.lot_at(point, self.atlas.catchment_at(point)?)
    }

    fn lot_at(&self, point: Point, anchor: Settlement) -> Option<BuildingLot> {
        let district = self.district(anchor);
        let block = district.block_at(point);
        if district.ground(block, point) != Ground::Yard {
            return None;
        }
        let lots = self.live_lots_for_block(district, block, anchor);
        lots.iter().copied().find(|lot| lot.contains(point))
    }

    fn district(&self, anchor: Settlement) -> District {
        District::for_version(self.seed, anchor, self.version)
            .with_workshops(self.version >= WORKSHOP_REGION_GENERATOR_VERSION)
            .with_urban_programs(
                (self.version >= URBAN_REGION_GENERATOR_VERSION).then_some(self.objective.door),
            )
            .with_real_scale_buildings(self.features.real_scale_buildings)
    }

    fn plan_downtown_landmarks(
        &self,
        metro: Settlement,
    ) -> FxHashMap<(u32, Point), Vec<BuildingLot>> {
        let district = self.district(metro);
        let mut landmarks = FxHashMap::default();
        for block in district.blocks_near_center(LANDMARK_RADIUS_METRES) {
            let arterial = self.near_arterial(block);
            let mut lots = district.lots(block);
            let merged =
                district.consolidate_downtown_landmark(block, &mut lots, arterial, |base| {
                    if !usable_lot(&self.atlas, self.stitched.as_ref(), metro, base) {
                        return None;
                    }
                    let lot = self
                        .fit_accessible_storefront(district, block, base, metro, arterial)
                        .unwrap_or(base);
                    district.fit_downtown_tower(block, lot, arterial)
                });
            if merged {
                landmarks.insert((metro.id, block.key), lots);
            }
        }
        landmarks
    }

    fn near_arterial(&self, block: Block) -> bool {
        self.stitched.as_ref().is_some_and(|roads| {
            let center = Point::new(
                (block.rect.min.x + block.rect.max.x) / 2,
                (block.rect.min.y + block.rect.max.y) / 2,
            );
            roads.near_axis(center, 240)
        })
    }

    fn clear_lot_caches(&self) {
        self.lots_cache.clear();
        self.live_lots_cache.clear();
        self.retained_lots_cache.clear();
    }

    fn invalidate_lot_cache_block(&self, key: (u32, Point)) -> bool {
        let a = self.lots_cache.remove(key);
        let b = self.live_lots_cache.remove(key);
        let c = self.retained_lots_cache.remove(key);
        a || b || c
    }

    fn invalidate_lot_caches_for_donors(&self, donors: impl IntoIterator<Item = Point>) {
        let mut evicted = FxHashSet::default();
        for donor in donors {
            let Some(anchor) = self.atlas.catchment_at(donor) else {
                continue;
            };
            let key = (anchor.id, self.district(anchor).block_at(donor).key);
            if evicted.insert(key) {
                self.invalidate_lot_cache_block(key);
            }
        }
    }

    /// Surgically evicts cached lot blocks (`lots_cache`, `retained_lots_cache`, `live_lots_cache`)
    /// intersecting `[min, max]` (padded by the 8 m block-frontage halo) without wiping unrelated
    /// blocks across the region. Returns the count of resident block keys evicted.
    pub fn invalidate_lot_caches_in_world_bounds(&self, min: Point, max: Point) -> usize {
        const BLOCK_LOT_HALO_M: i32 = 8;
        let lo = Point::new(
            min.x.min(max.x).saturating_sub(BLOCK_LOT_HALO_M),
            min.y.min(max.y).saturating_sub(BLOCK_LOT_HALO_M),
        );
        let hi = Point::new(
            min.x.max(max.x).saturating_add(BLOCK_LOT_HALO_M),
            min.y.max(max.y).saturating_add(BLOCK_LOT_HALO_M),
        );
        let mut visited = FxHashSet::default();
        let mut evicted = 0usize;
        for anchor in self.atlas.settlements_in_rect(lo, hi) {
            let district = self.district(anchor);
            let first = district.block_at(lo).key;
            let last = district.block_at(hi).key;
            for by in first.y..=last.y {
                for bx in first.x..=last.x {
                    let key = (anchor.id, Point::new(bx, by));
                    if visited.insert(key) && self.invalidate_lot_cache_block(key) {
                        evicted += 1;
                    }
                }
            }
        }
        evicted
    }

    fn invalidate_live_lots_in_world_bounds(&self, min: Point, max: Point) -> usize {
        const BLOCK_LOT_HALO_M: i32 = 8;
        let lo = Point::new(
            min.x.min(max.x).saturating_sub(BLOCK_LOT_HALO_M),
            min.y.min(max.y).saturating_sub(BLOCK_LOT_HALO_M),
        );
        let hi = Point::new(
            min.x.max(max.x).saturating_add(BLOCK_LOT_HALO_M),
            min.y.max(max.y).saturating_add(BLOCK_LOT_HALO_M),
        );
        let mut visited = FxHashSet::default();
        let mut evicted = 0usize;
        for anchor in self.atlas.settlements_in_rect(lo, hi) {
            let district = self.district(anchor);
            let first = district.block_at(lo).key;
            let last = district.block_at(hi).key;
            for by in first.y..=last.y {
                for bx in first.x..=last.x {
                    let key = (anchor.id, Point::new(bx, by));
                    if visited.insert(key) && self.live_lots_cache.remove(key) {
                        evicted += 1;
                    }
                }
            }
        }
        evicted
    }

    fn invalidate_derived_lot_caches_for_settlement(&self, anchor: Settlement) {
        const BLOCK_LOT_HALO_M: i32 = 8;
        let pad = anchor.radius.saturating_add(BLOCK_LOT_HALO_M);
        let lo = Point::new(
            anchor.center.x.saturating_sub(pad),
            anchor.center.y.saturating_sub(pad),
        );
        let hi = Point::new(
            anchor.center.x.saturating_add(pad),
            anchor.center.y.saturating_add(pad),
        );
        let district = self.district(anchor);
        let first = district.block_at(lo).key;
        let last = district.block_at(hi).key;
        for by in first.y..=last.y {
            for bx in first.x..=last.x {
                let key = (anchor.id, Point::new(bx, by));
                self.live_lots_cache.remove(key);
                self.retained_lots_cache.remove(key);
            }
        }
    }

    /// Audits cryptographic 64-bit `BLAKE3` elevation datum receipts across water banks, bridges,
    /// and `-2.60 m` `RootCellarPlan` stair thresholds against live post-stage terrain heights.
    pub fn audit_datum_grade_receipts(&self) -> DatumGradeAudit {
        datum_signing::audit_world_datum_grade_receipts_with(self, |p| self.height_cm(p))
    }

    /// Audits stage-signed elevation datum receipts against a custom terrain height sampler (`cm`),
    /// enabling deterministic fault-injection verification (e.g. simulated `1 cm` drift checks).
    pub fn audit_datum_grade_receipts_with(
        &self,
        height_cm_at: impl Fn(Point) -> i32,
    ) -> DatumGradeAudit {
        datum_signing::audit_world_datum_grade_receipts_with(self, height_cm_at)
    }

    /// Returns the Voronoi nearest settlement owner for `point`.
    pub fn voronoi_settlement_owner_at(&self, point: Point) -> Option<Settlement> {
        voronoi_nearest_settlement_owner(self.atlas.settlements(), point)
    }

    /// Returns `6 km` macro-bin Voronoi settlement ownership at `point`, padded by `StageDag`'s
    /// `240 m` maximum input halo.
    pub fn settlement_macro_bin_ownership_at(
        &self,
        point: Point,
    ) -> Option<SettlementMacroBinOwnership> {
        let halo_m = StageDag::regional_siting()
            .map(|dag| dag.max_input_halo_m())
            .unwrap_or(240);
        voronoi_macro_bin_settlement_owners(
            self.atlas.settlements(),
            settlement_macro_bin_at(point),
            halo_m,
        )
    }

    /// Read-only `P19` upstream settlement survey prior hint derived from the regional atlas,
    /// `SettlementProfile` (`urban_planning_v1`), local land-use context, and transit connectivity.
    ///
    /// Pure read-only helper: never mutates worldgen caches, `SLREGN04` binary wire format, or
    /// `v215`/`v300`/`v400` deterministic digests.
    pub fn settlement_survey_prior_hint(
        &self,
        settlement_idx: usize,
    ) -> Option<SettlementSurveyPriorHint> {
        let settlement = *self.atlas.settlements().get(settlement_idx)?;
        let profile = self.settlement_profile(settlement.id);
        let economic_base = profile.map_or_else(
            || default_economic_base_for_settlement(settlement.kind, settlement.id),
            |p| p.economic_base,
        );
        let estimated_population =
            profile
                .map(|p| p.population.max(80))
                .unwrap_or_else(|| match settlement.kind {
                    SettlementKind::Metro => 16_500,
                    SettlementKind::Regional => 4_400,
                    SettlementKind::Town => 1_150,
                    SettlementKind::Village => 260,
                });

        // Sample a fast 5-point compass cross around the settlement without building chunks.
        let step_m = (settlement.radius.max(120) / 2).clamp(60, 480);
        let mut arable_hits = 0_u32;
        let mut road_hits = 0_u32;
        let mut water_hits = 0_u32;
        let mut valid = 0_u32;
        for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            let pt = Point::new(
                settlement.center.x.saturating_add(dx * step_m),
                settlement.center.y.saturating_add(dy * step_m),
            );
            if let Some(s) = self.atlas.sample(pt) {
                valid += 1;
                if matches!(s.land_use, LandUse::Cropland | LandUse::Pasture) {
                    arable_hits += 1;
                }
                if s.road.is_some() {
                    road_hits += 1;
                }
                if s.water || matches!(s.land_use, LandUse::Water | LandUse::Wetland) {
                    water_hits += 1;
                }
            }
        }
        let denom = f32::from(valid.max(1) as u16);
        let arable_context_01 = (arable_hits as f32 / denom).clamp(0.05, 0.95);
        let road_ratio = road_hits as f32 / denom;
        let water_ratio = water_hits as f32 / denom;

        let catchment_sq = i64::from(settlement.radius.max(360)) * 4;
        let catchment_sq = catchment_sq.saturating_mul(catchment_sq);
        let rail_list = if !self.rail_stations().is_empty() {
            self.rail_stations()
        } else {
            self.surface_rail_stops()
        };
        let has_nearby_rail = rail_list.iter().any(|st| {
            let dx = i64::from(st.id.x) - i64::from(settlement.center.x);
            let dy = i64::from(st.id.y) - i64::from(settlement.center.y);
            dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy)) <= catchment_sq
        });
        let ferry_bonus = if water_ratio > 0.08 && !self.ferry_routes().is_empty() {
            0.18_f32
        } else {
            0.0_f32
        };
        let rail_bonus = if has_nearby_rail { 0.42_f32 } else { 0.0_f32 };
        let transit_access_01 =
            (0.18 + road_ratio * 0.45 + rail_bonus + ferry_bonus).clamp(0.10, 1.0);

        let (mut primary, mut secondary, mut tertiary, mut civic) = match economic_base {
            EconomicBase::MetropolitanHub => (0.04_f32, 0.18_f32, 0.46_f32, 0.32_f32),
            EconomicBase::RiverPort => (0.10, 0.24, 0.38, 0.28),
            EconomicBase::RailLogistics => (0.09, 0.28, 0.35, 0.28),
            EconomicBase::UniversityCivic => (0.06, 0.15, 0.34, 0.45),
            EconomicBase::IndustrialManufacturing => (0.07, 0.42, 0.28, 0.23),
            EconomicBase::AgriculturalMarket => (0.34, 0.18, 0.27, 0.21),
        };
        primary = (primary * (0.65 + 0.85 * arable_context_01)).max(0.02);
        secondary = (secondary * (0.85 + 0.30 * transit_access_01)).max(0.05);
        tertiary = (tertiary * (0.88 + 0.24 * transit_access_01)).max(0.08);
        let share_sum = (primary + secondary + tertiary + civic).max(1e-6);
        primary /= share_sum;
        secondary /= share_sum;
        tertiary /= share_sum;
        civic = (1.0 - (primary + secondary + tertiary)).max(0.0);

        let mean_hh = match settlement.kind {
            SettlementKind::Metro => 2.25_f64,
            SettlementKind::Regional => 2.45_f64,
            SettlementKind::Town => 2.60_f64,
            SettlementKind::Village => 2.80_f64,
        };
        let target_households = ((f64::from(estimated_population) / mean_hh).round() as u32).max(1);
        let target_workforce = ((f64::from(estimated_population) * 0.47).round() as u32).max(12);
        let target_retail_sites =
            (((f64::from(target_workforce) * f64::from(tertiary)) / 18.0).ceil() as u32).max(1);
        let target_workplace_sites =
            (((f64::from(target_workforce) * f64::from(primary + secondary)) / 26.0).ceil() as u32)
                .max(1);
        let target_civic_clinic_sites =
            (((f64::from(estimated_population) / 1_400.0).ceil()) as u32).max(1);

        Some(SettlementSurveyPriorHint {
            settlement_idx,
            settlement_id: settlement.id,
            kind: settlement.kind,
            economic_base,
            center: settlement.center,
            radius_m: settlement.radius,
            estimated_population,
            target_households,
            target_workforce,
            primary_sector_share_01: primary,
            secondary_sector_share_01: secondary,
            tertiary_retail_share_01: tertiary,
            civic_service_share_01: civic,
            target_retail_sites,
            target_workplace_sites,
            target_civic_clinic_sites,
            arable_context_01,
            transit_access_01,
        })
    }

    /// Collect read-only `P19` upstream settlement survey prior hints for every settlement in the
    /// regional atlas (in deterministic atlas index order).
    pub fn all_settlement_survey_prior_hints(&self) -> Vec<SettlementSurveyPriorHint> {
        (0..self.atlas.settlements().len())
            .filter_map(|idx| self.settlement_survey_prior_hint(idx))
            .collect()
    }

    /// Resolve the nearest settlement's [`SettlementSurveyPriorHint`] for an arbitrary world
    /// `point` without building any terrain chunks.
    pub fn settlement_survey_prior_hint_for_point(
        &self,
        point: Point,
    ) -> Option<SettlementSurveyPriorHint> {
        let (idx, _) = self
            .atlas
            .settlements()
            .iter()
            .enumerate()
            .min_by_key(|(_, s)| distance_squared(s.center, point))?;
        self.settlement_survey_prior_hint(idx)
    }

    /// Actively consume [`Self::settlement_survey_prior_hint`] to produce a safely bounded
    /// household, retail, and workforce density steering budget scaled to `target_agents`.
    pub fn settlement_survey_density_budget(
        &self,
        settlement_idx: usize,
        target_agents: usize,
    ) -> Option<SettlementSurveyDensityBudget> {
        let hint = self.settlement_survey_prior_hint(settlement_idx)?;
        let mean_hh = (f64::from(hint.estimated_population.max(1))
            / f64::from(hint.target_households.max(1)))
        .clamp(1.85, 3.40);
        let base_desired = (target_agents.saturating_mul(2) / 3 + 96).max(320);
        let survey_hh = ((target_agents as f64 / mean_hh).ceil() as usize)
            .saturating_add(96)
            .max(target_agents.saturating_div(2).saturating_add(64));
        // Keep dwelling scan budget bounded around the deterministic baseline so startup remains
        // fast while reflecting smaller urban households vs. larger rural households.
        let desired_dwellings = survey_hh
            .clamp(
                base_desired.saturating_sub(48).max(256),
                base_desired.saturating_add(128),
            )
            .max(320);

        let pop_scale = (target_agents.max(1) as f64 / f64::from(hint.estimated_population.max(1)))
            .clamp(0.01, 1.0);
        let target_retail_sites =
            ((f64::from(hint.target_retail_sites) * pop_scale).ceil() as usize).clamp(2, 64);
        let grocery_store_share_01 = hint.grocery_store_share();
        let target_grocery_sites =
            ((target_retail_sites as f64 * f64::from(grocery_store_share_01)).ceil() as usize)
                .max(1);
        let target_workplace_sites =
            ((f64::from(hint.target_workplace_sites) * pop_scale).ceil() as usize).clamp(4, 128);
        let target_civic_clinic_sites =
            ((f64::from(hint.target_civic_clinic_sites) * pop_scale).ceil() as usize).clamp(1, 16);

        // UN/WHO/UNESCO/Oldenburg/ISIC full-settlement facility targets for upstream siting.
        let full_clinics = match hint.kind {
            SettlementKind::Metro => 1,
            SettlementKind::Regional => 1,
            SettlementKind::Town | SettlementKind::Village => 0,
        };
        let full_schools = match hint.kind {
            SettlementKind::Metro => {
                ((f64::from(hint.estimated_population) / 2_600.0).ceil() as usize).clamp(5, 8)
            }
            SettlementKind::Regional => 2,
            SettlementKind::Town => 1,
            SettlementKind::Village => 0,
        };
        let full_taverns = match hint.kind {
            SettlementKind::Metro => ((f64::from(hint.estimated_population)
                * (0.80 + 0.35 * f64::from(hint.tertiary_retail_share_01))
                / 820.0)
                .round() as usize)
                .clamp(14, 22),
            SettlementKind::Regional => ((f64::from(hint.estimated_population)
                * (0.80 + 0.35 * f64::from(hint.tertiary_retail_share_01))
                / 820.0)
                .round() as usize)
                .clamp(5, 7),
            SettlementKind::Town => {
                if hint.tertiary_retail_share_01 >= 0.36 && hint.radius_m >= 360 {
                    2
                } else {
                    1
                }
            }
            SettlementKind::Village => {
                if hint.transit_access_01 >= 0.34 || hint.settlement_id.is_multiple_of(5) {
                    1
                } else {
                    0
                }
            }
        };
        let full_transit = match hint.kind {
            SettlementKind::Metro => 6,
            SettlementKind::Regional => 1,
            SettlementKind::Town => {
                if hint.transit_access_01 >= 0.28
                    || matches!(
                        hint.economic_base,
                        EconomicBase::RailLogistics
                            | EconomicBase::RiverPort
                            | EconomicBase::IndustrialManufacturing
                    )
                {
                    1
                } else {
                    0
                }
            }
            SettlementKind::Village => 0,
        };
        let urban_apt_factor = (1.0 - f64::from(hint.arable_context_01)).clamp(0.15, 0.90);
        let full_apartments = match hint.kind {
            SettlementKind::Metro => {
                ((f64::from(hint.target_households) * 0.24 / 18.0).round() as usize).clamp(20, 120)
            }
            SettlementKind::Regional => {
                ((f64::from(hint.target_households) * (0.10 + 0.14 * urban_apt_factor) / 18.0)
                    .round() as usize)
                    .clamp(4, 18)
            }
            SettlementKind::Town => {
                if matches!(
                    hint.economic_base,
                    EconomicBase::IndustrialManufacturing | EconomicBase::RailLogistics
                ) && urban_apt_factor >= 0.45
                {
                    2
                } else {
                    1
                }
            }
            SettlementKind::Village => 0,
        };
        let full_workshops = match hint.kind {
            SettlementKind::Metro => 10,
            SettlementKind::Regional => 4,
            SettlementKind::Town => {
                if matches!(
                    hint.economic_base,
                    EconomicBase::IndustrialManufacturing | EconomicBase::RailLogistics
                ) || hint.secondary_sector_share_01 >= 0.25
                {
                    3
                } else {
                    2
                }
            }
            SettlementKind::Village => 0,
        };
        let scale_target = |full: usize| -> usize {
            if full == 0 {
                0
            } else if pop_scale >= 0.99 {
                full
            } else {
                ((full as f64 * pop_scale).ceil() as usize).max(1)
            }
        };
        let target_clinic_sites = scale_target(full_clinics);
        let target_school_library_sites = scale_target(full_schools);
        let target_tavern_cafe_sites = scale_target(full_taverns);
        let target_transit_freight_sites = scale_target(full_transit);
        let target_apartment_blocks = scale_target(full_apartments);
        let target_workshop_sites = scale_target(full_workshops);

        // Convert total-population workforce fraction (~0.47) to working-age adult participation
        // (~0.74..0.84) modulated by transit connectivity and economic base.
        let raw_work_share =
            f64::from(hint.target_workforce) / f64::from(hint.estimated_population.max(1));
        let target_labor_participation_01 = ((raw_work_share / 0.61) as f32
            + (hint.transit_access_01 - 0.45) * 0.08)
            .clamp(0.70, 0.86);
        let retail_stock_scale = hint.retail_stock_scale();

        Some(SettlementSurveyDensityBudget {
            settlement_idx,
            settlement_id: hint.settlement_id,
            desired_dwellings,
            target_grocery_sites,
            target_retail_sites,
            target_workplace_sites,
            target_civic_clinic_sites,
            target_clinic_sites,
            target_school_library_sites,
            target_tavern_cafe_sites,
            target_transit_freight_sites,
            target_apartment_blocks,
            target_workshop_sites,
            grocery_store_share_01,
            target_labor_participation_01,
            retail_stock_scale,
            hint,
        })
    }

    /// Lightweight, read-only building-kind count `[houses, apartments, shops, workshops]` for
    /// lots whose door belongs to `coord`, honoring live `Zoning::effective_building_kind` and
    /// fast `v2` street-pattern door clearance while avoiding slow interior furnishing or lazy
    /// `OnceLock` cascades so `P19` stratified survey evaluation stays `< 40 ms`.
    pub fn survey_chunk_building_counts(&self, coord: ChunkCoord) -> [u32; 4] {
        let min = coord.origin();
        let max = end_of_chunk(min);
        let mut counts = [0_u32; 4];
        let mut seen = std::collections::BTreeSet::new();
        for anchor in self.atlas.settlements_in_rect(min, max) {
            let district = self.district(anchor);
            for block in district.blocks_in_chunk(coord) {
                let block_v2 = self
                    .features
                    .pcg_v2
                    .then(|| self.block_v2_ground_info(district, anchor, block));
                let lots = self
                    .downtown_landmarks
                    .get(&(anchor.id, block.key))
                    .cloned()
                    .unwrap_or_else(|| district.lots(block));
                for lot in lots {
                    if lot.door.chunk() != coord || !seen.insert(lot.door) {
                        continue;
                    }
                    if let Some(info) = block_v2
                        && district.ground_v2_with_info(block, lot.door, info) != Ground::Yard
                    {
                        continue;
                    }
                    if !lot.is_downtown_landmark() {
                        let rect = lot.rect();
                        let probes = [
                            lot.door,
                            rect.min,
                            Point::new(rect.max.x - 1, rect.max.y - 1),
                        ];
                        let ok = probes
                            .into_iter()
                            .all(|pt| lot_ground(&self.atlas, self.stitched.as_ref(), anchor, pt));
                        if !ok {
                            continue;
                        }
                    }
                    if self.features.non_grid_towns
                        && self.is_legacy_building_suppressed(lot.door, None)
                    {
                        continue;
                    }
                    let base_kind = lot.frontage_kind();
                    let kind = self.zoning.as_ref().map_or(base_kind, |z| {
                        z.effective_building_kind(self, district, anchor, block, lot, base_kind)
                    });
                    match kind {
                        BuildingKind::House => counts[0] += 1,
                        BuildingKind::Apartment | BuildingKind::Hotel | BuildingKind::Motel => {
                            counts[1] += 1
                        }
                        BuildingKind::Shop => counts[2] += 1,
                        BuildingKind::Workshop => counts[3] += 1,
                        _ => {}
                    }
                }
            }
        }
        counts
    }

    fn live_lots_for_block(
        &self,
        district: District,
        block: Block,
        anchor: Settlement,
    ) -> Arc<Vec<BuildingLot>> {
        self.live_lots_cache
            .get_or_insert((anchor.id, block.key), || {
                let (min, max) = envelope::block_lot_bounds(block);
                let lots: Vec<_> = self
                    .live_lots_in_uncached(district, block, anchor, min, max)
                    .collect();
                debug_assert!(lots.iter().all(|lot| {
                    (min.x..=max.x).contains(&lot.door.x) && (min.y..=max.y).contains(&lot.door.y)
                }));
                Arc::new(lots)
            })
    }

    fn live_lots_in(
        &self,
        district: District,
        block: Block,
        anchor: Settlement,
        min: Point,
        max: Point,
    ) -> impl Iterator<Item = BuildingLot> + '_ {
        let lots = self.live_lots_for_block(district, block, anchor);
        (0..lots.len())
            .map(move |i| lots[i])
            .filter(move |lot| lot.intersects(min, max))
    }

    fn live_lots_in_uncached(
        &self,
        district: District,
        block: Block,
        anchor: Settlement,
        min: Point,
        max: Point,
    ) -> impl Iterator<Item = BuildingLot> + '_ {
        let staff = self.office_staff_in_block(district, block, anchor);
        let block_v2 = self
            .features
            .pcg_v2
            .then(|| self.block_v2_ground_info(district, anchor, block));
        self.frontage_lots_and_services(district, block, anchor, min, max)
            .filter(|lot| !self.highstreet.is_host(lot.door))
            .filter(move |lot| {
                block_v2.is_none_or(|info| district.lot_clear_of_v2_streets_info(block, *lot, info))
            })
            .map(move |lot| {
                staff
                    .as_ref()
                    .and_then(|sites| sites.iter().find(|s| s.entrance == lot.door))
                    .map_or(lot, |s| lot.with_office_staff_door(s.access.door))
            })
            .map(|lot| {
                let lot = self.library_print.resolve_lot(lot);
                if self.version >= STREET_SHOP_SALES_REGION_GENERATOR_VERSION {
                    lot.with_street_shop_sales(self.seed, self.version)
                } else {
                    lot
                }
            })
    }

    fn frontage_lots_and_services(
        &self,
        district: District,
        block: Block,
        anchor: Settlement,
        min: Point,
        max: Point,
    ) -> impl Iterator<Item = BuildingLot> + '_ {
        let cottages = self
            .side_streets
            .as_ref()
            .and_then(|s| s.cottages(self, district, block, anchor));
        let services = self
            .commercial
            .as_ref()
            .and_then(|commercial| commercial.block(self, district, block, anchor));
        self.frontage_lots_in(district, block, anchor, min, max)
            .map(move |lot| {
                if let Some(site) = services
                    .as_ref()
                    .and_then(|sites| sites.iter().find(|s| s.lot.door == lot.door))
                {
                    return site.lot;
                }
                if let Some(sites) = &self.side_streets {
                    self.riparian_refit(
                        district,
                        lot,
                        side_street::commercial_floor(sites, self.seed, district, lot),
                    )
                } else {
                    lot
                }
            })
            .chain(
                cottages
                    .into_iter()
                    .flat_map(|lots| (0..lots.len()).map(move |i| lots[i]))
                    .filter(move |lot| lot.intersects(min, max)),
            )
    }

    fn frontage_lots_in(
        &self,
        district: District,
        block: Block,
        anchor: Settlement,
        min: Point,
        max: Point,
    ) -> impl Iterator<Item = BuildingLot> + '_ {
        let yards = self
            .zoning
            .as_ref()
            .and_then(|z| z.yards(self, district, anchor, block));
        self.retained_lots_in(district, block, anchor, min, max)
            .filter(move |lot| {
                !yards
                    .as_ref()
                    .is_some_and(|sites| sites.iter().any(|s| s.entrance == lot.door))
            })
            // Split the inhabited upper floor only after prior wards have selected
            // their housing. Each admitted gallery then contributes one new flat.
            .map(move |lot| {
                let lot = self.zoning.as_ref().map_or(lot, |zoning| {
                    zoning.fit_lot(self, district, anchor, block, lot)
                });
                if self.version >= SHARED_SHOP_GALLERY_REGION_GENERATOR_VERSION {
                    lot.with_shared_shop_gallery(self.seed, self.version)
                } else {
                    lot
                }
            })
    }

    fn retained_lots_for_block(
        &self,
        district: District,
        block: Block,
        anchor: Settlement,
    ) -> Arc<Vec<BuildingLot>> {
        self.retained_lots_cache
            .get_or_insert((anchor.id, block.key), || {
                let base_lots = self.lots_for_block(district, block, anchor);
                // TransferAtlas::Ward donors are strictly `belt_apartment_units().is_some()` lots
                // excluding `first_outpost()`. When a block contains no such lot, skip waking the
                // lazy 64-block Ward OnceLock (100% bit-exact).
                let has_transfer_candidate = base_lots.iter().any(|lot| {
                    lot.belt_apartment_units().is_some() && lot.door != self.objective.door
                });
                if !has_transfer_candidate {
                    return base_lots;
                }
                let ward = self.transfers.by_block(self, anchor, block.key);
                Arc::new(
                    base_lots
                        .iter()
                        .copied()
                        .filter(move |lot| ward.is_none_or(|w| !w.donors.contains(&lot.door)))
                        .collect(),
                )
            })
    }

    fn retained_lots_in(
        &self,
        district: District,
        block: Block,
        anchor: Settlement,
        min: Point,
        max: Point,
    ) -> impl Iterator<Item = BuildingLot> + '_ {
        let lots = self.retained_lots_for_block(district, block, anchor);
        (0..lots.len())
            .map(move |i| lots[i])
            .filter(move |lot| lot.intersects(min, max))
    }

    fn lots_for_block(
        &self,
        district: District,
        block: Block,
        anchor: Settlement,
    ) -> Arc<Vec<BuildingLot>> {
        self.lots_cache.get_or_insert((anchor.id, block.key), || {
            let (min, max) = envelope::block_lot_bounds(block);
            let fit = self.housing_mix_fit(district, block, anchor);
            let row = self.attached_fit(district, block, anchor);
            let replaced = row.clone();
            let lots: Vec<BuildingLot> = self
                .baseline_lots_in(district, block, anchor, min, max)
                .filter(move |lot| !replaced.as_ref().is_some_and(|r| r.removes(lot.door)))
                .map(move |lot| fit.map_or(lot, |pair| pair.apply(lot)))
                .chain(
                    row.into_iter()
                        .flat_map(move |r| (0..r.lots.len()).map(move |i| r.lots[i]))
                        .filter(move |lot| lot.intersects(min, max)),
                )
                .collect();
            Arc::new(lots)
        })
    }

    fn lots_in(
        &self,
        district: District,
        block: Block,
        anchor: Settlement,
        min: Point,
        max: Point,
    ) -> impl Iterator<Item = BuildingLot> + '_ {
        let lots = self.lots_for_block(district, block, anchor);
        (0..lots.len())
            .map(move |i| lots[i])
            .filter(move |lot| lot.intersects(min, max))
    }

    fn baseline_lots_in(
        &self,
        district: District,
        block: Block,
        anchor: Settlement,
        min: Point,
        max: Point,
    ) -> impl Iterator<Item = BuildingLot> + '_ {
        let infill = self.version >= INFILL_REGION_GENERATOR_VERSION && district.infill_belt(block);
        let retail =
            self.version >= RETAIL_REGION_GENERATOR_VERSION && district.mixed_use_core(block);
        let setback = self.version >= SETBACK_REGION_GENERATOR_VERSION;
        let downtown = self.version >= DOWNTOWN_REGION_GENERATOR_VERSION;
        let arterial = (infill || retail) && self.near_arterial(block);
        let lots = self
            .downtown_landmarks
            .get(&(anchor.id, block.key))
            .cloned()
            .unwrap_or_else(|| district.lots(block));
        lots.into_iter()
            .filter_map(move |baseline| {
                if infill
                    && let Some(candidate) = district.infill_lot(block, baseline, arterial)
                    && candidate.intersects(min, max)
                    && self.admit_infill(anchor, candidate)
                    && self.riparian_frontage_fits(district, candidate)
                {
                    return Some(candidate);
                }
                let expand = 2 * i32::from(
                    self.version >= TRANSVERSE_SHOP_STAIR_REGION_GENERATOR_VERSION
                        && baseline.has_fitted_shop(),
                );
                (baseline.intersects(
                    Point::new(min.x - expand, min.y),
                    Point::new(max.x + expand, max.y),
                ) && (baseline.is_downtown_landmark()
                    || usable_lot(&self.atlas, self.stitched.as_ref(), anchor, baseline)))
                .then(|| {
                    if retail
                        && let Some(candidate) = self
                            .fit_accessible_storefront(district, block, baseline, anchor, arterial)
                        && self.riparian_frontage_fits(district, candidate)
                    {
                        return candidate;
                    }
                    if self.version >= DETACHED_HOUSE_REGION_GENERATOR_VERSION {
                        self.riparian_refit(
                            district,
                            baseline,
                            district.fit_detached_house(block, baseline),
                        )
                    } else {
                        baseline
                    }
                })
            })
            .map(move |lot| {
                let before = lot;
                let lot = if downtown
                    && let Some(tower) = district.fit_downtown_tower(block, lot, arterial)
                {
                    tower
                } else {
                    lot
                };
                let lot = if setback {
                    district.fit_apartment_setback(block, lot)
                } else {
                    lot
                };
                let lot = if self.version < SHOP_ACCESS_REGION_GENERATOR_VERSION {
                    lot
                } else {
                    let shop = lot.with_shop_merchandise(self.seed, self.version);
                    (self.version >= AFTER_HOURS_SHOP_REGION_GENERATOR_VERSION)
                        .then(|| shop.fit_after_hours_shop(self.seed))
                        .flatten()
                        .filter(|&candidate| self.accessible_shop(candidate, anchor).is_some())
                        .map(|admitted| {
                            (self.version >= REAR_SHOP_STAIR_REGION_GENERATOR_VERSION)
                                .then(|| admitted.fit_shop_rear_approach(self.seed))
                                .flatten()
                                .filter(|&rear| self.accessible_shop(rear, anchor).is_some())
                                .unwrap_or(admitted)
                        })
                        .or_else(|| {
                            shop.fit_shop_side_passage(self.seed)
                                .filter(|&side| self.accessible_shop(side, anchor).is_some())
                        })
                        .unwrap_or(shop)
                };
                let lot = if infill && self.version >= WALKUP_REGION_GENERATOR_VERSION {
                    lot.with_walkup_vestibules(self.seed)
                } else {
                    lot
                };
                self.riparian_refit(district, before, lot)
            })
            .filter(|lot| {
                !self.fringe.is_donor(lot.door)
                    && !self.tracts.is_donor(lot.door)
                    && !self.urban.is_donor(lot.door)
            })
            .map(move |lot| {
                if self.version < TRANSVERSE_SHOP_STAIR_REGION_GENERATOR_VERSION {
                    return lot;
                }
                if !lot.has_exterior_shop_stair() {
                    return lot;
                }
                let (Some((_, first, _)), Some((_, _, last))) = (
                    district.frontages(block).next(),
                    district.frontages(block).last(),
                ) else {
                    return lot;
                };
                let bounds = lot.rect();
                let corner = if bounds.min.x == first + 1 {
                    Some((1, bounds.min.x - first))
                } else if bounds.max.x == last - 1 {
                    Some((-1, last - (bounds.max.x - 1)))
                } else {
                    None
                };
                let Some(fit) = lot.fit_transverse_court(self.seed, self.version, corner) else {
                    return lot;
                };
                if !self.valid_transverse_frontage(fit, lot, anchor, corner)
                    || self.accessible_shop(fit, anchor).is_none()
                    || !self.riparian_frontage_fits(district, fit)
                {
                    return lot;
                }
                fit
            })
            .filter(move |lot| {
                (self.version < TRANSVERSE_SHOP_STAIR_REGION_GENERATOR_VERSION
                    || lot.intersects(min, max))
                    && self.riparian_frontage_fits(district, *lot)
            })
    }

    fn valid_transverse_frontage(
        &self,
        fit: BuildingLot,
        previous: BuildingLot,
        anchor: Settlement,
        corner: Option<(i32, i32)>,
    ) -> bool {
        let clear = |p: Point| {
            let s = self.atlas.sample(p)?;
            if s.settlement?.id != anchor.id
                || s.water
                || self.site_tile(p, s.elevation_m).is_some()
            {
                return None;
            }
            let tile = self.compose(p, s, None);
            (tile.feature.is_none() && tile.walkable()).then_some(tile.terrain)
        };
        if let Some((side, margin)) = corner {
            let Some(access) = fit.shop_access() else {
                return false;
            };
            let foot = access.resident_entrance;
            let district = self.district(anchor);
            let block = district.block_at(foot);
            // Only the unoccupied end margin of this very block is eligible for a
            // projecting stair. Check the real second road and each wing square.
            let inward = fit.door.y - fit.outward_from_door(1).y;
            if (0..margin).any(|column| {
                (-1..=2).any(|offset| {
                    let p = Point::new(foot.x + side * column, foot.y + inward * offset);
                    district.ground(block, p) != Ground::Yard
                        || !matches!(clear(p), Some(Terrain::Grass | Terrain::Pavement))
                })
            }) {
                return false;
            }
            if !matches!(
                clear(Point::new(foot.x - side, foot.y)),
                Some(Terrain::Pavement)
            ) || !matches!(
                clear(Point::new(foot.x - 2 * side, foot.y)),
                Some(Terrain::Pavement)
            ) || clear(Point::new(foot.x - 3 * side, foot.y)) != Some(Terrain::Road)
            {
                return false;
            }
        }
        let setback = fit.door.y.abs_diff(previous.door.y);
        (1..=setback + 1).all(|n| {
            matches!(
                clear(fit.outward_from_door(n as i32)),
                Some(Terrain::Grass | Terrain::Pavement)
            )
        })
    }

    fn fit_accessible_storefront(
        &self,
        district: District,
        block: Block,
        lot: BuildingLot,
        anchor: Settlement,
        arterial: bool,
    ) -> Option<BuildingLot> {
        let candidate = district.fit_storefront(block, lot, arterial)?;
        self.storefront_access(candidate, anchor)
            .then_some(candidate)
    }

    fn accessible_shop(&self, lot: BuildingLot, anchor: Settlement) -> Option<ShopAccess> {
        let access = lot.shop_access()?;
        let mut height = None::<u16>;
        let new_access = matches!(
            access.kind,
            ShopAccessKind::ExteriorStair | ShopAccessKind::ThroughSales
        );
        for (index, &point) in access.resident_approach.iter().enumerate() {
            let sample = self.atlas.sample(point)?;
            if sample.settlement?.id != anchor.id
                || self.site_tile(point, sample.elevation_m).is_some()
                || height.is_some_and(|previous| previous.abs_diff(sample.elevation_m) > 1)
            {
                return None;
            }
            let paved_stair = access.kind == ShopAccessKind::ExteriorStair && lot.contains(point);
            let tile = self.compose(point, sample, paved_stair.then_some(lot));
            if tile.feature.is_some()
                || (index == 0 && tile.terrain != Terrain::Pavement)
                || (index == 0 && new_access && {
                    let district = self.district(anchor);
                    district.ground(district.block_at(point), point) != Ground::Sidewalk
                })
                || !(matches!(tile.terrain, Terrain::Grass | Terrain::Pavement)
                    || (paved_stair && tile.terrain == Terrain::Floor))
            {
                return None;
            }
            height = Some(sample.elevation_m);
        }
        if (access.kind == ShopAccessKind::SidePassage || new_access)
            && height?.abs_diff(self.atlas.sample(access.resident_entrance)?.elevation_m) > 1
        {
            return None;
        }
        if new_access {
            // Continue outward across the actual width of the pavement to a drivable
            // street. Other regional overlays can cut through a district's nominal grid.
            let first = access.resident_approach[0];
            let outward = lot.outward_from_door(1).y - lot.door.y;
            let mut previous = self.atlas.sample(first)?.elevation_m;
            for step in 1..=SHOP_FRONT_APPROACH_LIMIT {
                let point = Point::new(first.x, first.y + outward * i32::from(step));
                let at = self.atlas.sample(point)?;
                if at.settlement?.id != anchor.id
                    || previous.abs_diff(at.elevation_m) > 1
                    || self.site_tile(point, at.elevation_m).is_some()
                {
                    return None;
                }
                let tile = self.compose(point, at, None);
                if tile.feature.is_some() {
                    return None;
                }
                match tile.terrain {
                    Terrain::Road => return Some(access),
                    Terrain::Pavement => previous = at.elevation_m,
                    _ => return None,
                }
            }
            return None;
        }
        Some(access)
    }

    fn shop_front_crossing(&self, lot: BuildingLot, anchor: Settlement) -> Option<ShopAccess> {
        let mut access = lot.shop_access()?;
        if access.kind != ShopAccessKind::FrontLobby {
            return None;
        }
        let &outside = access.resident_approach.last()?;
        let district = self.district(anchor);
        let outdoor_tile = |point| {
            let sample = self.atlas.sample(point)?;
            if sample.settlement?.id != anchor.id || sample.water {
                return None;
            }
            let tile = if self.version < STUDIO_TRANSFER_REGION_GENERATOR_VERSION {
                self.tile(point)
            } else if let Some(tile) = self.site_tile(point, sample.elevation_m) {
                tile
            } else {
                let block = district.block_at(point);
                let lot = self
                    .lots_in(
                        district,
                        block,
                        anchor,
                        point,
                        Point::new(point.x + 1, point.y + 1),
                    )
                    .find(|lot| lot.contains(point));
                self.compose(point, sample, lot)
            };
            let sidewalk = tile.terrain == Terrain::Pavement
                && district.ground(district.block_at(point), point) == Ground::Sidewalk;
            (tile.feature.is_none()
                && matches!(
                    tile.terrain,
                    Terrain::Grass | Terrain::Pavement | Terrain::Road
                ))
            .then_some((sample.elevation_m, sidewalk))
        };
        let (height, sidewalk) = outdoor_tile(outside)?;
        if height.abs_diff(self.atlas.sample(access.resident_entrance)?.elevation_m) > 1 {
            return None;
        }

        let mut toward_door = BTreeMap::from([(outside, outside)]);
        let mut pending = VecDeque::from([(outside, height, sidewalk, 0)]);
        while let Some((point, height, sidewalk, distance)) = pending.pop_front() {
            if sidewalk {
                access.resident_approach.clear();
                let mut tile = point;
                while tile != outside {
                    access.resident_approach.push(tile);
                    tile = toward_door[&tile];
                }
                access.resident_approach.push(outside);
                return Some(access);
            }
            if distance == SHOP_FRONT_APPROACH_LIMIT {
                continue;
            }
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let next = Point::new(point.x + dx, point.y + dy);
                if let std::collections::btree_map::Entry::Vacant(edge) = toward_door.entry(next)
                    && let Some((next_height, sidewalk)) = outdoor_tile(next)
                    && height.abs_diff(next_height) <= 1
                {
                    edge.insert(point);
                    pending.push_back((next, next_height, sidewalk, distance + 1));
                }
            }
        }
        None
    }

    fn storefront_access(&self, lot: BuildingLot, anchor: Settlement) -> bool {
        let Some(approach) = lot.storefront_approach() else {
            return false;
        };
        let [Some(near), Some(sidewalk)] = approach.map(|point| {
            let at = self.atlas.sample(point)?;
            (at.settlement?.id == anchor.id).then(|| self.compose(point, at, None))
        }) else {
            return false;
        };
        near.walkable()
            && near.feature.is_none()
            && !matches!(near.terrain, Terrain::Road | Terrain::Bridge)
            && sidewalk.terrain == Terrain::Pavement
            && sidewalk.feature.is_none()
    }

    fn admit_infill(&self, anchor: Settlement, lot: BuildingLot) -> bool {
        let rect = lot.rect();
        usable_lot(&self.atlas, self.stitched.as_ref(), anchor, lot)
            && self.county_joins.as_ref().is_none_or(|joins| {
                !roads::near_rect(rect.min, rect.max, |bin| joins.legs_in_bin(bin))
                    || (rect.min.y..rect.max.y)
                        .all(|y| (rect.min.x..rect.max.x).all(|x| !joins.covers(Point::new(x, y))))
            })
    }

    pub fn chunk(&self, coord: ChunkCoord) -> Chunk {
        let min = coord.origin();
        let max = end_of_chunk(min);
        let mut scratch = TileScratch::for_chunk(self, coord);
        let mut tiles = Vec::with_capacity((CHUNK_SIZE * CHUNK_SIZE) as usize);
        for y in min.y..max.y {
            for x in min.x..max.x {
                tiles.push(self.resolve_tile(Point::new(x, y), &mut scratch));
            }
        }
        Chunk { coord, tiles }
    }

    /// Buildings with a service address eligible to receive regional freight.
    /// The stock system checks the requested goods and available fixture capacity.
    pub fn freight_customers(&self) -> impl Iterator<Item = &BuildingPlan> {
        self.settlement_tracts()
            .iter()
            .map(|s| &s.parcels)
            .chain(self.urban_districts().iter().map(|s| &s.parcels))
            .flatten()
            .filter(|p| p.kind != TractParcelKind::Commons)
            .filter_map(TractParcel::plan_ref)
            .chain(self.medical_campuses().iter().map(MedicalCampus::building))
            .chain(self.highstreet.shops())
    }

    pub fn buildings_in_chunk(&self, coord: ChunkCoord) -> Vec<BuildingPlan> {
        self.collect_building_plans(coord, |_| true, |_| true)
    }

    /// Filter replaced lots before constructing storeys, fitting the roof
    /// and resolving furnishings. Preserve the ordinary plan for every lot
    /// that survives, including an explicitly pinned legacy building.
    pub fn active_buildings_in_chunk(
        &self,
        coord: ChunkCoord,
        pinned: Option<Point>,
    ) -> Vec<BuildingPlan> {
        self.collect_building_plans(
            coord,
            |block| !self.block_replaced(block, pinned),
            |id| !self.is_legacy_building_suppressed(id, pinned),
        )
    }

    fn collect_building_plans(
        &self,
        coord: ChunkCoord,
        visit: impl Fn(Block) -> bool,
        keep: impl Fn(Point) -> bool,
    ) -> Vec<BuildingPlan> {
        let mut plans: Vec<_> = self
            .district_lots_in_chunk(coord, visit)
            .into_iter()
            .filter(|lot| keep(lot.door))
            .map(|lot| self.plan_lot(lot, self.select_cellar(lot)))
            .filter(|plan| envelope::touches(plan, coord))
            .collect();
        self.append_site_buildings(coord, &mut plans);
        plans.retain(|p| keep(p.id));
        for plan in &mut plans {
            self.preserves_markets.furnish(plan);
        }
        plans.sort_unstable_by_key(|plan| plan.id);
        plans
    }

    /// Fast room-tile footprint query matching `buildings_in_chunk` ids and `room_tiles`
    /// bit-for-bit, without materializing domestic/focal/workshop/preserves furniture or roof decks.
    pub(super) fn building_room_points_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> Vec<(Point, Vec<Point>)> {
        let mut out: Vec<_> = self
            .district_lots_in_chunk(coord, |_| true)
            .into_iter()
            .filter_map(|lot| {
                let mut plan = lot.plan();
                if self.select_cellar(lot)
                    && plan
                        .tiles
                        .iter()
                        .all(|&point| self.atlas.is_dry_ground(point))
                {
                    if self.features.pcg_v2 {
                        let min_wt = plan
                            .tiles
                            .iter()
                            .map(|&p| self.atlas.water_table_depth_cm(p))
                            .min()
                            .unwrap_or(0);
                        cellar::fit_with_water_table(self.seed, &mut plan, min_wt);
                    } else {
                        cellar::fit(self.seed, &mut plan);
                    }
                }
                let in_chunk = plan.tiles.iter().any(|point| point.chunk() == coord)
                    || plan.resolved_storeys.as_ref().is_some_and(|s| {
                        s.floors.iter().any(|f| {
                            (self.features.pcg_v2 || !f.edges.is_empty())
                                && f.cells.iter().any(|c| c.point.chunk() == coord)
                        })
                    });
                in_chunk.then(|| {
                    let pts = plan
                        .room_tiles
                        .into_iter()
                        .map(|(point, _)| point)
                        .collect();
                    (plan.id, pts)
                })
            })
            .collect();
        let mut site_plans = Vec::new();
        self.append_site_buildings(coord, &mut site_plans);
        out.extend(site_plans.into_iter().map(|p| {
            let pts = p.room_tiles.into_iter().map(|(point, _)| point).collect();
            (p.id, pts)
        }));
        out.sort_unstable_by_key(|(id, _)| *id);
        out
    }

    fn append_site_buildings(&self, coord: ChunkCoord, plans: &mut Vec<BuildingPlan>) {
        self.layer_registry.append_buildings(self, coord, plans);
        if let Some(farms) = &self.farmsteads {
            plans.extend(farms.buildings_in_chunk(coord));
        }
        plans.extend(
            self.studios
                .in_chunk(self, coord)
                .into_iter()
                .chain(self.transfers.in_chunk(self, coord))
                .map(|s| self.studios.cached_plan(self.seed, s))
                .filter(|p| {
                    p.resolved_storeys.as_ref().is_some_and(|s| {
                        s.floors
                            .iter()
                            .any(|f| f.cells.iter().any(|c| c.point.chunk() == coord))
                    })
                })
                .map(|p| (*p).clone()),
        );
    }

    fn projected_site_tile(&self, point: Point, elevation_m: u16) -> Option<Tile> {
        self.layer_registry.tile_at(self, point, elevation_m)
    }

    /// Local to one allocation pass. A negative lookup across all the
    /// original layer indices clears an entire chunk. Occupied chunks
    /// still resolve each point, including donors and off-site access.
    fn vacancy_survey(&self) -> impl Fn(Point) -> bool + '_ {
        use std::cell::Cell;
        let empty = [const { Cell::new(None) }; 4];
        move |point| {
            // The park's off-site paths are keyed by point, outside
            // the civic site's chunk index.
            if self.park_fieldhouse_surface_at(point).is_some() {
                return false;
            }
            let chunk = point.chunk();
            let slot = &empty[((chunk.x & 1) + 2 * (chunk.y & 1)) as usize];
            if slot.get() == Some(chunk) {
                return true;
            }
            let min = chunk.origin();
            let bounds = crate::district::Rect {
                min,
                max: end_of_chunk(min),
            };
            if !self.medical_campuses.iter().any(|m| m.near_chunk(chunk))
                && !self.market_receivers.claims_chunk(chunk)
                && !self.public_courts.claims_chunk(chunk)
                && !self.industry.claims_chunk(chunk)
                && !self.civic.claims_chunk(chunk)
                && !self.fringe.claims_chunk(chunk)
                && !self.estates.claims_chunk(chunk)
                && !self.tracts.claims_chunk(chunk)
                && !self.urban.claims_chunk(chunk)
                && self.farmsteads.as_ref().is_none_or(|f| !f.overlaps(bounds))
            {
                slot.set(Some(chunk));
                return true;
            }
            // Grade only colors the returned tile after the ownership check.
            self.site_tile(point, 0).is_none()
                && self
                    .farmsteads
                    .as_ref()
                    .is_none_or(|f| f.tile(point).is_none())
        }
    }

    // Older allocation layers must see their original inputs even if newer
    // catalogues were already materialized, reused, or evicted.
    fn site_tile(&self, point: Point, elevation_m: u16) -> Option<Tile> {
        if let Some(campus) = self.medical_campus_at(point) {
            return Some(campus.tile(point, elevation_m));
        }
        self.market_receivers
            .tile(point, elevation_m)
            .or_else(|| self.public_courts.tile(point, elevation_m))
            .or_else(|| self.industry.tile(point, elevation_m))
            .or_else(|| self.civic.tile(point, elevation_m))
            .or_else(|| self.fringe.tile(point, elevation_m))
            .or_else(|| self.estates.tile(point, elevation_m))
            .or_else(|| self.tracts.tile(point, elevation_m))
            .or_else(|| self.urban.tile(point, elevation_m))
    }

    /// Trunk, rural county (`v300`), and megaproject `CableStayedCrossing` bridge spans intersecting `coord`.
    pub fn bridge_spans_in_chunk(&self, coord: ChunkCoord) -> Vec<BridgeSpan> {
        let mut spans = self
            .stitched
            .as_ref()
            .map_or_else(Vec::new, |roads| roads.bridge_spans_in_chunk(coord));
        if self.features.pcg_v2 {
            for span in self.county_bridges.in_chunk(coord) {
                if !spans.contains(&span) {
                    spans.push(span);
                }
            }
        }
        if self.features.megaprojects {
            for mp in self.megaprojects.in_chunk(coord) {
                if let Some(span) = mp.deck_bridge_span()
                    && !spans.contains(&span)
                {
                    spans.push(span);
                }
            }
        }
        spans
    }

    /// Rural county river crossings intersecting `coord`.
    pub fn county_bridge_spans_in_chunk(&self, coord: ChunkCoord) -> Vec<BridgeSpan> {
        self.county_bridges.in_chunk(coord)
    }

    /// Any trunk, county, or megaproject `CableStayedCrossing` bridge deck covering `point`.
    pub fn bridge_at(&self, point: Point) -> Option<BridgeSpan> {
        let coord = point.chunk();
        if self.features.megaprojects {
            for mp in self.megaprojects.in_chunk(coord) {
                if let Some(span) = mp.deck_bridge_span()
                    && span.covers_tile(point)
                {
                    return Some(span);
                }
            }
        }
        self.bridge_spans_in_chunk(coord)
            .into_iter()
            .find(|span| span.covers_tile(point))
            .or_else(|| self.county_bridges.at(point))
    }

    /// Horizontal surveys only. The formation fit needs these before
    /// any terrain or bank elevation queries may safely run.
    fn surveyed_spans_in_window(&self, first: Point, last: Point) -> Vec<(BridgeSpan, bool)> {
        let mut spans = Vec::new();
        if let Some(roads) = &self.stitched {
            spans.extend(
                roads
                    .bridge_spans_in_window(first, last)
                    .into_iter()
                    .map(|s| (s, false)),
            );
        }
        for span in self.county_bridges.in_window(first, last) {
            if !spans.iter().any(|(s, _)| *s == span) {
                spans.push((span, true));
            }
        }
        spans
    }

    fn road_crossings_in_chunk(&self, coord: ChunkCoord) -> Vec<BridgeCrossing> {
        let first = coord.origin();
        let last = Point::new(first.x + CHUNK_SIZE, first.y + CHUNK_SIZE);
        self.surveyed_spans_in_window(first, last)
            .into_iter()
            .map(|(span, is_county)| {
                let x = (span.start[0] + span.end[0]) * 0.5;
                let z = (span.start[1] + span.end[1]) * 0.5;
                let deck_cm = if let Some(y) = self.road_survey_y(x, z) {
                    ((y + RoadDeck::SURFACING_M) * 100.).round() as i32
                } else {
                    self.height_cm(Point::new(x.round() as i32, z.round() as i32))
                        + if is_county { 90 } else { 120 }
                };
                BridgeCrossing {
                    span,
                    is_county,
                    deck_cm,
                }
            })
            .collect()
    }

    /// Nominal centre elevation for each crossing. Driving surfaces use the
    /// fitted longitudinal profile and crossfall from `road_decks_in_chunk`.
    pub fn bridge_crossings_in_chunk(&self, coord: ChunkCoord) -> Vec<BridgeCrossing> {
        let mut out = self.road_crossings_in_chunk(coord);
        if self.features.megaprojects {
            for mp in self.megaprojects.in_chunk(coord) {
                if let Some(span) = mp.deck_bridge_span() {
                    let deck_cm = ((mp.water_level_m + mp.deck_clearance_m) * 100.0).round() as i32;
                    out.push(BridgeCrossing {
                        span,
                        is_county: false,
                        deck_cm,
                    });
                }
            }
        }
        out
    }

    /// P3.4 seasonal, aspect, wind, and lake-moderated climate query (`season_day: 0..365`).
    pub fn climate_at(&self, point: Point, season_day: u16) -> Option<ClimateDetail> {
        self.atlas.climate_detail_at(point, season_day)
    }

    /// P3.3 groundwater depth below surface in cm (`<= 0` means flooded / open water).
    pub fn water_table_depth_cm(&self, point: Point) -> i32 {
        self.atlas.water_table_depth_cm(point)
    }

    pub fn is_flooded_or_wetland(&self, point: Point) -> bool {
        self.atlas.is_flooded_or_wetland(point)
    }

    pub fn specs(&self) -> &WorldgenSpecs {
        &self.specs
    }

    pub fn rail_segments_in_chunk(&self, coord: ChunkCoord) -> Vec<RailSegment> {
        self.surface_rail.segments_in_chunk(coord)
    }

    pub fn rail_stations(&self) -> &[RailStation] {
        self.surface_rail.stations()
    }

    pub fn non_grid_towns(&self) -> &[NonGridTownPlan] {
        self.non_grid_towns.towns()
    }

    pub fn non_grid_town_for(&self, settlement_id: u32) -> Option<&NonGridTownPlan> {
        self.non_grid_towns.town_for_settlement(settlement_id)
    }

    pub fn non_grid_road_edges_in_chunk(&self, coord: ChunkCoord) -> Vec<NonGridRoadEdge> {
        self.non_grid_towns.road_edges_in_chunk(coord)
    }

    /// Zero-allocation, lock-free iterator over all non-grid road edges intersecting `coord`.
    pub fn non_grid_road_edges_iter_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = &NonGridRoadEdge> + '_ {
        self.non_grid_towns.road_edges_iter_in_chunk(coord)
    }

    /// Cached zero-copy [`Arc`] slice of non-grid road edges intersecting `coord`.
    pub fn non_grid_road_edges_arc_in_chunk(&self, coord: ChunkCoord) -> Arc<[NonGridRoadEdge]> {
        self.non_grid_towns.road_edges_arc_in_chunk(coord)
    }

    /// Fast geometric lane query for occupancy broad phases. Preview splines
    /// and parallel design studies do not grant motor access.
    #[inline]
    pub fn point_inside_non_grid_vehicle_lane(&self, point: Point) -> bool {
        self.features.non_grid_towns
            && (self.non_grid_towns.point_inside_vehicle_lane(point)
                || self
                    .town_gateways_in_chunk(point.chunk())
                    .any(|g| g.distance_to_lane(f64::from(point.x), f64::from(point.y)) <= 0.0))
    }
    pub fn non_grid_parcels_in_chunk(&self, coord: ChunkCoord) -> Vec<NonGridParcel> {
        self.non_grid_towns.parcels_in_chunk(coord)
    }

    /// `v11b` Axiom `P2`: try to claim a reserved in-block `VenueSlot` inside the nearest
    /// `NonGridTownPlan` so interactive third-places and modular venues integrate directly into
    /// urban streetwalls/squares instead of spawning stranded in open meadow.
    pub fn claim_non_grid_venue_lot(
        &self,
        anchor: Point,
        w: i32,
        d: i32,
        used: &[(Point, Point)],
        prefer_plaza: bool,
    ) -> Option<Point> {
        if !self.features.non_grid_towns || w > 28 || d > 28 {
            return None;
        }
        let mut cands: Vec<(i64, &NonGridTownPlan, VenueSlot)> = Vec::new();
        for plan in self.non_grid_towns.towns() {
            let td = i64::from(plan.center.x - anchor.x).pow(2)
                + i64::from(plan.center.y - anchor.y).pow(2);
            if td > 1_800 * 1_800 {
                continue;
            }
            for &slot in &plan.venue_slots {
                let sd = i64::from(slot.center.x - anchor.x).pow(2)
                    + i64::from(slot.center.y - anchor.y).pow(2);
                let bonus = if prefer_plaza && slot.is_plaza {
                    -250_000
                } else {
                    0
                };
                let rem = slot.angle_rad.rem_euclid(std::f64::consts::FRAC_PI_2);
                let tilt = rem.min(std::f64::consts::FRAC_PI_2 - rem);
                let tilt_pen = (tilt * 900.0).round() as i64;
                cands.push((sd + bonus + tilt_pen * tilt_pen, plan, slot));
            }
        }
        cands.sort_by_key(|c| c.0);
        for (_, plan, slot) in cands {
            let min = Point::new(slot.center.x - w / 2, slot.center.y - d / 2);
            let max = Point::new(min.x + w, min.y + d);
            if used.iter().any(|&(um, ux)| {
                min.x < ux.x + 14 && max.x + 14 > um.x && min.y < ux.y + 14 && max.y + 14 > um.y
            }) {
                continue;
            }
            let spawn = self.spawn();
            if (slot.center.x - spawn.x).abs() < w + 8 && (slot.center.y - spawn.y).abs() < d + 8 {
                continue;
            }
            if !RegionAtlas::contains(min)
                || !RegionAtlas::contains(max)
                || !self.atlas.is_dry_ground(slot.center)
            {
                continue;
            }
            if plan.aabb_clears_roads(min, w, d, 0.8) {
                return Some(min);
            }
        }
        None
    }

    pub fn non_grid_buildings_in_chunk(&self, coord: ChunkCoord) -> Vec<NonGridBuilding> {
        self.non_grid_towns.buildings_in_chunk(coord)
    }

    /// Town shells present in the current session. An open park has no
    /// walls. Restoring a legacy site displaces every overlapping shell.
    pub fn solid_non_grid_buildings_in_chunk(
        &self,
        coord: ChunkCoord,
        pinned: Option<Point>,
    ) -> impl Iterator<Item = NonGridBuilding> + '_ {
        self.non_grid_buildings_in_chunk(coord)
            .into_iter()
            .filter(move |b| {
                b.use_kind != ParcelUse::PocketPark
                    && !pinned.is_some_and(|id| self.non_grid_building_overlaps_legacy(b, id))
            })
    }

    pub fn non_grid_conjunction_hubs_in_chunk(&self, coord: ChunkCoord) -> Vec<ConjunctionHub2D> {
        nav_topology::non_grid_conjunction_hubs_in_chunk(self, coord)
    }

    pub fn non_grid_crosswalks_in_chunk(&self, coord: ChunkCoord) -> Vec<CrosswalkZone2D> {
        nav_topology::non_grid_crosswalks_in_chunk(self, coord)
    }

    pub fn non_grid_curb_car_slots_in_chunk(&self, coord: ChunkCoord) -> Vec<CurbCarSlot2D> {
        nav_topology::non_grid_curb_car_slots_in_chunk(self, coord)
    }

    pub fn non_grid_street_fixtures_in_chunk(&self, coord: ChunkCoord) -> Vec<StreetFixture2D> {
        nav_topology::non_grid_street_fixtures_in_chunk(self, coord)
    }

    pub fn non_grid_static_obstacles_in_chunk(&self, coord: ChunkCoord) -> Vec<StaticObstacle2D> {
        nav_topology::non_grid_static_obstacles_in_chunk(self, coord)
    }

    /// Bin-backed O(1) lookup returning the [`NonGridBuilding`] whose `door_world` or walkable
    /// interior floor occupies `point` (zero chunk-seam misses; never matches exterior `approach_world`).
    /// Original cadastral lookup, including the interior of a subsequently
    /// opened yard. Only for rebinding positions saved under older layouts.
    pub fn town_lot_at(&self, point: Point) -> Option<NonGridBuilding> {
        self.non_grid_towns.survey_owner_at(point)
    }

    pub fn non_grid_building_at_door_or_interior(&self, point: Point) -> Option<NonGridBuilding> {
        if !self.features.non_grid_towns {
            return None;
        }
        self.non_grid_towns.building_at_door_or_interior(point)
    }

    /// O(1) lookup of a [`NonGridBuilding`] by stable `building_id`.
    pub fn non_grid_building_by_id(&self, bldg_id: u64) -> Option<NonGridBuilding> {
        if !self.features.non_grid_towns {
            return None;
        }
        self.non_grid_towns.building_by_id(bldg_id)
    }

    /// Deterministic walkable interior floor & typed fixture anchors for `bldg_id`.
    pub fn non_grid_interior_fixtures(&self, bldg_id: u64) -> Option<NonGridInteriorFixtures> {
        if !self.features.non_grid_towns {
            return None;
        }
        self.shared_town_interior(bldg_id).map(|fx| (*fx).clone())
    }

    pub fn non_grid_start_point(&self) -> Point {
        if self.features.non_grid_towns {
            self.non_grid_start
        } else {
            self.spawn()
        }
    }

    pub fn non_grid_default_kept_ids(&self) -> [Option<Point>; 3] {
        self.non_grid_kept_ids
    }

    #[inline]
    pub fn point_inside_non_grid_town_core(&self, point: Point) -> bool {
        self.features.non_grid_towns && self.non_grid_towns.point_inside_town_core(point, 0.0)
    }

    #[inline]
    pub fn chunk_inside_non_grid_town_core(&self, coord: ChunkCoord) -> bool {
        if !self.features.non_grid_towns {
            return false;
        }
        let o = coord.origin();
        let center = Point::new(o.x + CHUNK_SIZE / 2, o.y + CHUNK_SIZE / 2);
        self.non_grid_towns
            .point_inside_town_core(center, f64::from(CHUNK_SIZE))
    }

    /// Authoritative legacy-grid suppression predicate shared by `sandbox_world`, Ring-1 chunk
    /// assembly, and Ring-2 distant LOD massing so collision and visuals stay in exact lockstep.
    #[inline]
    pub fn is_legacy_building_suppressed(&self, id: Point, extra_kept: Option<Point>) -> bool {
        if (!self.features.non_grid_towns && !self.features.megaprojects)
            || extra_kept == Some(id)
            || self.non_grid_kept_ids.contains(&Some(id))
            || self.third_place_at_building(id).is_some()
            || self.urban_plan.building_at(id) == Some(id)
            || self.modular_variant_at_building(id).is_some()
        {
            return false;
        }
        self.cable_uses_legacy_lot(id)
            || (self.features.non_grid_towns
                && (self
                    .non_grid_towns
                    .point_inside_town_core(id, envelope::REPLACEMENT_MARGIN_M)
                    || self.rail_uses_legacy_lot(id)))
    }

    fn cached_legacy_overlaps(&self, legacy_id: Point) -> Arc<FxHashSet<u64>> {
        if let Some(hit) = self.legacy_non_grid_overlaps.read().get(&legacy_id) {
            return Arc::clone(hit);
        }
        let mut overlapping = FxHashSet::default();
        self.non_grid_towns
            .for_each_building_near(legacy_id, 140, |building| {
                let hits_legacy = building.sample_points().into_iter().any(|[sx, sz]| {
                    let cx = sx.round() as i32;
                    let cz = sz.round() as i32;
                    (-1..=1).any(|dz| {
                        (-1..=1).any(|dx| {
                            self.building_id_at(Point::new(cx + dx, cz + dz)) == Some(legacy_id)
                        })
                    })
                });
                if hits_legacy {
                    overlapping.insert(building.id);
                }
            });
        let arc = Arc::new(overlapping);
        let mut write = self.legacy_non_grid_overlaps.write();
        if write.len() >= 128 {
            write.clear();
        }
        Arc::clone(write.entry(legacy_id).or_insert_with(|| Arc::clone(&arc)))
    }

    /// True if a `NonGridBuilding` footprint overlaps a session-pinned legacy building (O(1) cached).
    pub fn non_grid_building_overlaps_legacy(
        &self,
        building: &NonGridBuilding,
        legacy_id: Point,
    ) -> bool {
        if !self.features.non_grid_towns {
            return false;
        }
        let dx = building.obb.center[0] - f64::from(legacy_id.x);
        let dz = building.obb.center[1] - f64::from(legacy_id.y);
        if dx * dx + dz * dz > 140.0 * 140.0 {
            return false;
        }
        self.cached_legacy_overlaps(legacy_id)
            .contains(&building.id)
    }

    #[inline]
    pub fn point_blocked_by_non_grid_building(
        &self,
        point: Point,
        extra_kept: Option<Point>,
    ) -> bool {
        if !self.features.non_grid_towns {
            return false;
        }
        if let Some(pinned) = extra_kept
            && self.building_id_at(point) == Some(pinned)
        {
            return false;
        }
        let mut cached_set: Option<Arc<FxHashSet<u64>>> = None;
        self.non_grid_towns.point_blocked_by_building(point, |b| {
            let Some(pinned) = extra_kept else {
                return false;
            };
            let set = cached_set.get_or_insert_with(|| self.cached_legacy_overlaps(pinned));
            set.contains(&b.id)
        })
    }

    /// Anchors and silhouettes in catalogue order. Resolving destinations
    /// is a separate operation, independent of the visible terrain.
    pub fn landmark_sites(&self) -> &[landmarks::LandmarkSite] {
        self.landmark_sites
            .get_or_init(|| landmarks::LandmarkSite::plan(self))
    }

    /// Complete destinations with surveyed portals and road connections.
    pub fn landmarks(&self) -> &RegionalLandmarkCatalog {
        self.landmarks_catalog
            .get_or_init(|| RegionalLandmarkCatalog::build(self))
    }

    /// Flagship Alpine Peak Castle Citadel (`Some` when `features.geology_v3` is active).
    pub fn citadel(&self) -> Option<&crate::citadel::CitadelPlan> {
        self.citadel_state.as_deref().map(|(plan, _)| plan)
    }

    /// 4-connected centerline tiles of the graded alpine switchback road connecting
    /// [`crate::citadel::CitadelPlan::motor_court_center`] to the nearest regional highway.
    pub fn citadel_approach_road(&self) -> &[Point] {
        self.citadel_state
            .as_deref()
            .map_or(&[], |(_, road)| road.centerline_tiles.as_slice())
    }

    /// Graded [`RoadCorridorGrade`] legs along the alpine switchback approach road.
    pub fn citadel_approach_grades(&self) -> &[RoadCorridorGrade] {
        self.citadel_state
            .as_deref()
            .map_or(&[], |(_, road)| road.grades.as_slice())
    }

    pub fn megaprojects(&self) -> &[MegaStructurePlan] {
        self.megaprojects.plans()
    }

    /// Shared by routing, vehicle placement and camera obstruction checks.
    /// There are at most four plans, so avoid allocating a chunk query per tile.
    #[inline]
    pub fn street_reserved_by_megaproject(&self, wx: f64, wz: f64) -> bool {
        self.features.megaprojects
            && self
                .megaprojects()
                .iter()
                .any(|p| p.blocks_street_traffic(wx, wz))
    }

    pub fn megaproject_of_kind(&self, kind: MegaKind) -> Option<&MegaStructurePlan> {
        self.megaprojects.first_of_kind(kind)
    }

    pub fn megaprojects_in_chunk(&self, coord: ChunkCoord) -> Vec<&MegaStructurePlan> {
        self.megaprojects.in_chunk(coord)
    }

    pub fn site_oracle(&self) -> &crate::site_oracle::SiteOracleReport {
        &self.site_oracle
    }

    pub fn settled_slope_props_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> Vec<&crate::site_oracle::SettledSlopeSite> {
        self.site_oracle
            .slope_sites
            .iter()
            .filter(|s| s.chunk == coord)
            .collect()
    }

    pub fn settled_crates_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> Vec<&crate::site_oracle::SettledCrateDisplay> {
        self.site_oracle
            .crate_displays
            .iter()
            .filter(|c| c.chunk == coord)
            .collect()
    }

    pub fn nts_micro_units(&self) -> &[NtsMicroUnit] {
        self.nts_micro.units()
    }

    pub fn nts_micro_by_kind(&self, kind: NtsMicroKind) -> Option<&NtsMicroUnit> {
        self.nts_micro.by_kind(kind)
    }

    pub fn nts_micro_at_building(&self, id: Point) -> Option<&NtsMicroUnit> {
        self.nts_micro.by_building_id(id)
    }

    pub fn urban_plan(&self) -> &UrbanPlanAtlas {
        &self.urban_plan
    }

    pub fn settlement_profile(&self, settlement_id: u32) -> Option<&SettlementProfile> {
        self.urban_plan.profile(settlement_id)
    }

    pub fn gravity_road_links(&self) -> &[GravityRoadLink] {
        self.urban_plan.gravity_links()
    }

    pub fn third_places(&self) -> &[ThirdPlaceSite] {
        self.urban_plan.third_places()
    }

    pub fn first_third_place(&self, kind: ThirdPlaceKind) -> Option<&ThirdPlaceSite> {
        self.urban_plan.first_third_place(kind)
    }

    pub fn third_place_at_building(&self, id: Point) -> Option<&ThirdPlaceSite> {
        self.urban_plan.third_place_at_building(id)
    }

    pub fn third_places_in_chunk(&self, coord: ChunkCoord) -> Vec<&ThirdPlaceSite> {
        self.urban_plan.third_places_in_chunk(coord)
    }

    pub fn modular_variants(&self) -> &[PlacedVariantSite] {
        self.modular_variants.sites()
    }

    pub fn modular_variant_at_building(&self, id: Point) -> Option<&PlacedVariantSite> {
        self.modular_variants.by_building_id(id)
    }

    pub fn modular_variant_by_slug(&self, slug: &str) -> Option<&PlacedVariantSite> {
        self.modular_variants.by_showcase_slug(slug)
    }

    /// Lazy-evaluated `Q-010` P6.5 rotated interiors & P6.6 continuous cubic-spline road ribbons
    /// wired into default `v300` / `v400` towns (empty on frozen `v215`).
    pub fn urban_ribbon_atlas(&self) -> &UrbanRibbonAtlas {
        self.default_urban_ribbons
            .get_or_init(|| UrbanRibbonAtlas::build_default_towns(self))
    }

    /// Aggregate `Q-010` P6.5/P6.6 verification metrics & Ring-3 `6.14 km` draw budget.
    pub fn q010_town_morphology_summary(&self) -> Q010TownSummary {
        self.urban_ribbon_atlas().summary()
    }

    pub fn rotated_interiors_for_settlement(
        &self,
        settlement_id: u32,
    ) -> Vec<&RotatedInteriorPlan> {
        self.urban_ribbon_atlas()
            .interiors_for_settlement(settlement_id)
    }

    pub fn rotated_interiors_in_chunk(&self, coord: ChunkCoord) -> Vec<&RotatedInteriorPlan> {
        self.urban_ribbon_atlas().interiors_in_chunk(coord)
    }

    pub(crate) fn civic_sites_all(&self) -> &[CivicSite] {
        self.civic.all_sites()
    }

    /// Lock-free O(1) deterministic elevated plaza masonry-slab, terrace, step, and planter-apron
    /// surface query (`v51` Option 1). Resolves exact top-of-slab `Y` (`m`) on raised Civic Plazas,
    /// bistro/tavern terraces, food-truck courts, rotated patios, and courtyard walks, or `0.0 m`
    /// (`PlazaSurfaceKind::FlatTerrain`) on surrounding flat ground.
    #[inline]
    pub fn sample_plaza_or_terrace_surface(&self, world_xz: [f32; 2]) -> PlazaSurfaceSample {
        self.plaza_elevation_index
            .get_or_init(|| plaza_elevation::PlazaElevationIndex::build(self))
            .sample(self, world_xz, true)
    }

    /// Fast O(1) top-of-slab world `Y` (`m`) query for citizens standing or walking on raised
    /// Civic Plaza masonry slabs, steps, terraces, or planter aprons (`0.0` on flat `y = 0` ground).
    #[inline]
    pub fn sample_plaza_or_terrace_surface_y(&self, world_xz: [f32; 2]) -> f32 {
        self.sample_plaza_or_terrace_surface(world_xz).surface_y
    }

    /// Returns `true` when `world_xz` lies inside a raised non-walkable plaza obstacle (fountain
    /// basin, granite border parapet, or raised brick/stone tree planter bed).
    #[inline]
    pub fn is_raised_plaza_obstacle(&self, world_xz: [f32; 2]) -> bool {
        !self
            .plaza_elevation_index
            .get_or_init(|| plaza_elevation::PlazaElevationIndex::build(self))
            .sample(self, world_xz, false)
            .walkable
    }

    pub fn spline_road_ribbons_for_settlement(&self, settlement_id: u32) -> Vec<&SplineRoadRibbon> {
        self.urban_ribbon_atlas()
            .ribbons_for_settlement(settlement_id)
    }

    pub fn spline_road_ribbons_in_chunk(&self, coord: ChunkCoord) -> Vec<&SplineRoadRibbon> {
        self.urban_ribbon_atlas().ribbons_in_chunk(coord)
    }

    pub fn junction_fillets_for_settlement(&self, settlement_id: u32) -> Vec<&JunctionFillet> {
        self.urban_ribbon_atlas()
            .fillets_for_settlement(settlement_id)
    }

    /// Lazy-evaluated `Q-011` outer rural village & farmland multi-room interior atlas across all
    /// `24` default `v300` towns (empty on frozen `v215`, `0.000 ms` added to cold `new_v2` boot).
    pub fn outer_rural_village_atlas(&self) -> &OuterRuralVillageAtlas {
        self.default_outer_rural_villages
            .get_or_init(|| OuterRuralVillageAtlas::build_default_towns(self))
    }

    /// Aggregate `Q-011` outer rural village & farmland multi-room interior verification summary.
    pub fn q011_rural_interior_summary(&self) -> Q011RuralTownSummary {
        self.outer_rural_village_atlas().summary()
    }

    /// Clean `24`-town streaming batch descriptors uniting spline road ribbons, junction fillets,
    /// rotated urban interiors, and outer rural homestead/barn/granary/store interiors for `bevy_client`.
    pub fn town_streaming_batch_descriptors_24(&self) -> &[TownStreamingBatchDescriptor] {
        self.outer_rural_village_atlas().town_streaming_batches()
    }

    /// Look up a single default town's streaming batch descriptor by `settlement_id`.
    pub fn town_streaming_batch_for_settlement(
        &self,
        settlement_id: u32,
    ) -> Option<&TownStreamingBatchDescriptor> {
        self.outer_rural_village_atlas()
            .town_streaming_batch(settlement_id)
    }

    /// Outer rural multi-room interiors (`FarmlandHomestead`, `TimberBarn`, `GrainSiloGranary`,
    /// `RuralGeneralStore`) intersecting `coord`.
    pub fn outer_rural_interiors_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> Vec<&OuterRuralInteriorPlan> {
        self.outer_rural_village_atlas()
            .rural_interiors_in_chunk(coord)
    }

    /// Outer rural multi-room interiors belonging to `settlement_id`.
    pub fn outer_rural_interiors_for_settlement(
        &self,
        settlement_id: u32,
    ) -> Vec<&OuterRuralInteriorPlan> {
        self.outer_rural_village_atlas()
            .rural_interiors_for_settlement(settlement_id)
    }

    /// Outer rural lane spline ribbons intersecting `coord`.
    pub fn outer_rural_lanes_in_chunk(&self, coord: ChunkCoord) -> Vec<&SplineRoadRibbon> {
        self.outer_rural_village_atlas().rural_lanes_in_chunk(coord)
    }

    /// Multi-season outer rural farmland crop plots across all `24` `v300` towns (`48` plots).
    pub fn outer_rural_crop_plots(&self) -> &[OuterRuralCropPlot] {
        self.outer_rural_village_atlas().crop_plots()
    }

    /// Multi-season outer rural farmland crop plots intersecting `coord`.
    pub fn outer_rural_crop_plots_in_chunk(&self, coord: ChunkCoord) -> Vec<&OuterRuralCropPlot> {
        self.outer_rural_village_atlas().crop_plots_in_chunk(coord)
    }

    /// Evaluate 4-stage seasonal crop growth (`SpringSeedling`, `SummerCanopy`,
    /// `AutumnGoldenHarvest`, `WinterStubbleFallow`) across all `24` `v300` towns on `day_of_year`.
    pub fn evaluate_outer_rural_crops_at_day(
        &self,
        day_of_year: u16,
    ) -> Vec<EvaluatedRuralCropPlot> {
        self.outer_rural_village_atlas()
            .evaluate_all_crop_plots(day_of_year)
    }

    /// Query `level 0 <-> level 1` (`0.00 m <-> +3.20 m`) vertical ladder traversal inside a
    /// town's `Q-011` `TimberBarn` (`0` SAT overlaps, `0.000 mm` socket error).
    pub fn query_barn_hayloft_vertical_traversal(
        &self,
        settlement_id: u32,
        from_level: u8,
        from_world_xz: [f32; 2],
        to_level: u8,
        to_world_xz: [f32; 2],
    ) -> Option<BarnVerticalTraversalPath> {
        self.outer_rural_village_atlas()
            .query_town_barn_vertical_traversal(
                settlement_id,
                from_level,
                from_world_xz,
                to_level,
                to_world_xz,
            )
    }

    /// Unified per-chunk streaming batch view combining urban & rural spline ribbons and interiors
    /// for `bevy_client` Ring-1/2/3 chunk streaming.
    pub fn chunk_streaming_batch_view(&self, coord: ChunkCoord) -> ChunkStreamingBatchView<'_> {
        ChunkStreamingBatchView {
            chunk: coord,
            urban_ribbons: self.urban_ribbon_atlas().ribbons_in_chunk(coord),
            rural_lanes: self.outer_rural_village_atlas().rural_lanes_in_chunk(coord),
            rotated_interiors: self.urban_ribbon_atlas().interiors_in_chunk(coord),
            rural_interiors: self
                .outer_rural_village_atlas()
                .rural_interiors_in_chunk(coord),
        }
    }

    /// Lazy-evaluated `Q-013` default-town `1`-draw `1,248`-archetype SKU interior, XPBD cloth,
    /// and 4-tier custody atlas across all `24` default `v300` towns (`0.000 ms` added to cold
    /// `new_v2` boot; empty on frozen `v215`).
    pub fn default_town_sku_atlas(&self) -> &DefaultTownSkuAtlas {
        self.default_town_sku_interiors
            .get_or_init(|| DefaultTownSkuAtlas::build_default_towns(self))
    }

    /// Aggregate `Q-013` `1`-draw `1,152+` SKU interior, VRAM, XPBD cloth & 4-tier custody summary.
    pub fn q013_default_town_sku_summary(&self) -> Q013DefaultTownSkuSummary {
        self.default_town_sku_atlas().summary()
    }

    /// Ordinary seeded `1`-draw [`SkuAtlasBatch`] descriptors (`shops`, `homes`, `civic`) in `settlement_id`.
    pub fn sku_atlas_batches_for_settlement(&self, settlement_id: u32) -> Vec<&SkuAtlasBatch> {
        self.default_town_sku_atlas()
            .sku_batches_for_settlement(settlement_id)
    }

    /// Owned `1`-draw [`SkuAtlasBatch`] profiles for `settlement_id`, lazily synthesizing
    /// deterministic Retail/Home/Civic SKU batches for any visited settlement beyond the initial 24 towns.
    pub fn default_town_sku_batches_for_settlement(
        &self,
        settlement_id: u32,
    ) -> Vec<SkuAtlasBatch> {
        self.default_town_sku_atlas()
            .batches_for_settlement_or_lazy(self, settlement_id)
    }

    /// Ordinary seeded `1`-draw [`SkuAtlasBatch`] descriptors intersecting `coord`.
    pub fn sku_atlas_batches_in_chunk(&self, coord: ChunkCoord) -> Vec<&SkuAtlasBatch> {
        self.default_town_sku_atlas().sku_batches_in_chunk(coord)
    }

    /// Deterministic XPBD cloth awning/valance/apron anchor spans in `settlement_id`.
    pub fn xpbd_cloth_spans_for_settlement(&self, settlement_id: u32) -> Vec<&XpbdClothAnchorSpan> {
        self.default_town_sku_atlas()
            .xpbd_cloth_spans_for_settlement(settlement_id)
    }

    pub fn ferry_routes_in_chunk(&self, coord: ChunkCoord) -> Vec<FerryRouteCandidate> {
        self.ferry_routes()
            .iter()
            .copied()
            .filter(|route| {
                let min_x = route
                    .pier_a
                    .x
                    .min(route.pier_b.x)
                    .min(route.channel_start.x)
                    .min(route.channel_end.x);
                let min_y = route
                    .pier_a
                    .y
                    .min(route.pier_b.y)
                    .min(route.channel_start.y)
                    .min(route.channel_end.y);
                let max_x = route
                    .pier_a
                    .x
                    .max(route.pier_b.x)
                    .max(route.channel_start.x)
                    .max(route.channel_end.x);
                let max_y = route
                    .pier_a
                    .y
                    .max(route.pier_b.y)
                    .max(route.channel_start.y)
                    .max(route.channel_end.y);
                transit_hooks::rect_overlaps_chunk(
                    Point::new(min_x, min_y),
                    Point::new(max_x, max_y),
                    coord,
                )
            })
            .collect()
    }

    pub fn surface_rail_stops(&self) -> &[RailStation] {
        self.rail_hooks().0
    }

    pub fn surface_rail_stations(&self) -> &[RailStation] {
        self.surface_rail.stations()
    }

    pub fn surface_rail_role_at(&self, point: Point) -> Option<RailTileKind> {
        self.surface_rail.role_at(point)
    }

    pub fn surface_rail_showcase_segments(&self) -> &[RailSegment] {
        self.rail_hooks().1
    }

    pub fn utilities_in_chunk(&self, coord: ChunkCoord) -> Vec<StreetUtility> {
        self.utilities.in_chunk(self, coord)
    }

    pub fn utility_at(&self, point: Point) -> Option<StreetUtility> {
        self.utilities.at(self, point)
    }

    pub fn venues_v2(&self) -> &[PlacedVenueV2] {
        self.venues_v2.all()
    }

    /// Lazy-evaluated `P19` survey-calibrated facility atlas across all regional settlements
    /// (`v300+` / `v400+`; empty on frozen `v215`, `0.000 ms` added to cold `new_v2` boot).
    pub fn survey_facility_atlas(&self) -> &SurveyCalibratedFacilityAtlas {
        self.survey_facilities
            .get_or_init(|| SurveyCalibratedFacilityAtlas::build(self))
    }

    pub fn survey_facilities(&self) -> &[PlacedSurveyFacility] {
        self.survey_facility_atlas().all()
    }

    pub fn survey_facilities_in_chunk(&self, coord: ChunkCoord) -> Vec<&PlacedSurveyFacility> {
        self.survey_facility_atlas().in_chunk(coord)
    }

    pub fn survey_facilities_for_settlement(
        &self,
        settlement_id: u32,
    ) -> Vec<&PlacedSurveyFacility> {
        self.survey_facility_atlas().for_settlement(settlement_id)
    }

    pub fn survey_facility_at_building(&self, id: Point) -> Option<&PlacedSurveyFacility> {
        self.survey_facility_atlas().by_id(id)
    }

    pub fn building_r2_venue(&self, building_id: Point) -> Option<R2VenueKind> {
        match &self.venues_v2.by_id(building_id)?.category {
            VenueCategory::R2(k) => Some(*k),
            VenueCategory::Civic(_) => None,
        }
    }

    pub fn building_civic_archetype(&self, building_id: Point) -> Option<CivicArchetypeKind> {
        match &self.venues_v2.by_id(building_id)?.category {
            VenueCategory::Civic(k) => Some(*k),
            VenueCategory::R2(_) => None,
        }
    }

    pub fn building_fixtures(&self, plan: &BuildingPlan) -> Vec<FixtureSlot> {
        self.floor_fixtures(plan, 0).slots
    }

    pub fn floor_fixtures(
        &self,
        plan: &BuildingPlan,
        level: i8,
    ) -> crate::furnishing::service::FloorFixtures {
        // A survey program is fitted to every occupied plate. Only use
        // it on its own plan, even if a separate lot has the same anchor.
        if let Some(site) = self.survey_facilities.get().and_then(|a| a.by_id(plan.id))
            && (std::ptr::eq(plan, site.plan()) || plan == site.plan())
            && u8::try_from(level).is_ok_and(|level| level < site.storeys)
        {
            return plan.declared_services_at(level, site.fixtures());
        }
        if level == 0
            && let Some(slots) = self.installed_fixtures(plan.id)
        {
            return plan.declared_services(slots);
        }
        let mut equipment = plan.fitted_services(level, self.seed(), self.version());
        if level == 0 {
            let mut slots = venues_v2::derive_fixtures_for_plan(plan);
            slots.append(&mut equipment.slots);
            equipment.slots = slots;
        }
        equipment
    }

    fn installed_fixtures(&self, id: Point) -> Option<&[FixtureSlot]> {
        if let Some(v) = self.venues_v2.by_id(id) {
            return Some(&v.fixtures);
        }
        if let Some(tp) = self.urban_plan.third_place_at_building(id)
            && !tp.fixtures.is_empty()
        {
            return Some(&tp.fixtures);
        }
        if let Some(mv) = self.modular_variants.by_building_id(id)
            && !mv.fixtures.is_empty()
        {
            return Some(&mv.fixtures);
        }
        None
    }

    pub fn building_structural_grid(&self, plan: &BuildingPlan) -> StructuralGrid {
        let storeys = crate::storeys::plan_building(plan);
        storeys.structural_grid()
    }

    pub fn building_riser_cores(&self, plan: &BuildingPlan) -> Vec<RiserCore> {
        let storeys = crate::storeys::plan_building(plan);
        storeys.riser_cores()
    }

    pub fn rural_parcel_role_at(&self, point: Point) -> Option<RuralFeatureKind> {
        self.rural_parcels.role_at(&self.atlas, point)
    }

    pub fn urban_block_v2_features_at(&self, point: Point) -> Option<crate::UrbanBlockV2Features> {
        let anchor = self.atlas.catchment_at(point)?;
        let district = self.district(anchor);
        let block = district.block_at(point);
        Some(district.block_v2_features(block, |p| self.atlas.base_height_cm(p)))
    }

    /// Diagonal stitched axes and nominal half-widths for drawing paved surfaces.
    pub fn road_spans_in_chunk(&self, coord: ChunkCoord) -> Vec<RoadSpan> {
        self.stitched
            .as_ref()
            .map_or_else(Vec::new, |roads| roads.road_spans_in_chunk(coord, true))
    }

    /// The signed stitched axes used by the road finish, including cardinal arrivals.
    pub fn stitched_edge_spans_in_chunk(&self, coord: ChunkCoord) -> Vec<RoadSpan> {
        self.stitched
            .as_ref()
            .map_or_else(Vec::new, |roads| roads.road_spans_in_chunk(coord, false))
    }

    /// Ground available to the stitched road finish. A town's actual grid and
    /// specialist approaches retain their own paving at the point of arrival.
    pub fn stitched_edge_substrate(&self, point: Point) -> Option<Terrain> {
        let sample = self.atlas.sample(point)?;
        if sample.settlement.is_some_and(|anchor| {
            let district = self.district(anchor);
            !matches!(
                district.ground(district.block_at(point), point),
                Ground::Yard
            ) || self.lot_at(point, anchor).is_some()
        }) {
            return None;
        }
        self.road_edge_substrate(point, sample)
    }

    /// The original ground available to the county road finish, away from
    /// authored roads, waterfronts, parcels and fitted service yards.
    pub fn county_edge_substrate(&self, point: Point) -> Option<Terrain> {
        self.county_edge_tiles(point).map(|(_, backing)| backing)
    }

    // Outside a settlement, the shared exclusion and composition pass has
    // already resolved the final tile as well as its road backing surface.
    fn county_edge_tiles(&self, point: Point) -> Option<(Tile, Terrain)> {
        let sample = self.atlas.sample(point)?;
        if sample.settlement.is_some()
            || uses_regional_corridor(self.stitched.as_ref(), point, sample)
        {
            return None;
        }
        self.road_edge_tiles(point, sample)
    }

    fn road_edge_substrate(&self, point: Point, sample: RegionSample) -> Option<Terrain> {
        self.road_edge_tiles(point, sample)
            .map(|(_, backing)| backing)
    }

    fn road_edge_tiles(&self, point: Point, sample: RegionSample) -> Option<(Tile, Terrain)> {
        if sample.water
            || matches!(sample.land_use, LandUse::Water | LandUse::Wetland)
            || point == self.relay
            || self
                .county_joins
                .as_ref()
                .is_some_and(|joins| joins.covers(point))
            || self.studio_at_envelope(point).is_some()
            || self
                .projected_site_tile(point, sample.elevation_m)
                .is_some()
            || self
                .farmsteads
                .as_ref()
                .is_some_and(|farms| farms.tile(point).is_some())
            || self.ground_detail_blocks_at(point)
        {
            return None;
        }
        let tile = self.compose(point, sample, None);
        if self.with_frontage_surface(point, sample, tile) != tile
            || !matches!(
                tile.terrain,
                Terrain::Road | Terrain::Field | Terrain::Grass | Terrain::Forest
            )
        {
            return None;
        }
        let backing = match sample.land_use {
            LandUse::Cropland => Terrain::Field,
            LandUse::Woodland => Terrain::Forest,
            _ => Terrain::Grass,
        };
        Some((tile, backing))
    }

    /// Grid roads can move away from their atlas sketch on the approach
    /// to a town. Terrain and level crossings need the same surveyed lane.
    fn regional_road(&self, point: Point, sample: RegionSample) -> bool {
        uses_regional_corridor(self.stitched.as_ref(), point, sample)
            || (sample.settlement.is_none() && self.atlas.county_road(point))
            || self
                .county_joins
                .as_ref()
                .is_some_and(|joins| joins.covers(point))
    }

    fn bridge_deck_at(&self, point: Point) -> bool {
        self.features.megaprojects
            && self
                .megaprojects
                .in_chunk(point.chunk())
                .into_iter()
                .any(|mp| mp.covers_bridge_deck(point))
    }

    fn compose(&self, point: Point, sample: RegionSample, lot: Option<BuildingLot>) -> Tile {
        let elevation = sample.elevation_m.min(255) as u8;
        if lot.is_none() && self.bridge_deck_at(point) {
            return Tile {
                terrain: Terrain::Bridge,
                elevation,
                feature: (point == self.relay).then_some(Feature::Relay),
            };
        }
        if sample.water && (self.atlas.is_lake(point) || self.atlas.is_inland_water(point)) {
            return Tile {
                terrain: Terrain::Water,
                elevation,
                feature: None,
            };
        }
        if let Some(lot) = lot {
            let feature = if lot == self.objective && point == lot.service {
                Some(Feature::Supply)
            } else {
                lot.feature(point)
            };
            return Tile {
                terrain: Terrain::Floor,
                elevation,
                feature,
            };
        }
        if let Some(tile) = self.farmsteads.as_ref().and_then(|farms| farms.tile(point)) {
            return Tile {
                terrain: tile.terrain,
                elevation,
                feature: tile.feature,
            };
        }
        let regional_road = self.regional_road(point, sample);
        let terrain = if regional_road && sample.water {
            Terrain::Bridge
        } else if regional_road || point == self.relay {
            Terrain::Road
        } else if sample.water {
            Terrain::Water
        } else if let Some(anchor) = sample.settlement {
            let district = self.district(anchor);
            let block = district.block_at(point);
            let ground = if self.features.pcg_v2 {
                let info = self.block_v2_ground_info(district, anchor, block);
                district.ground_v2_with_info(block, point, info)
            } else {
                district.ground(block, point)
            };
            match ground {
                Ground::Street => Terrain::Road,
                Ground::Sidewalk => Terrain::Pavement,
                Ground::Yard => {
                    let natural = if self.version >= RIPARIAN_FRONTAGE_REGION_GENERATOR_VERSION {
                        self.atlas.riparian_ground(point)
                    } else {
                        None
                    };
                    natural.unwrap_or(if sample.road.is_some() {
                        Terrain::Grass
                    } else {
                        sample.terrain
                    })
                }
            }
        } else if sample.land_use == LandUse::Cropland && sample.terrain != Terrain::Rock {
            Terrain::Field
        } else {
            sample.terrain
        };
        Tile {
            terrain,
            elevation,
            feature: (point == self.relay).then_some(Feature::Relay),
        }
    }
}

/// Cache relative to the running game, or to the workspace root when Cargo
/// starts us in a member crate. A fresh checkout has no local directory yet.
pub fn default_region_cache_dir() -> &'static Path {
    relative_region_cache_dir(Path::new("."))
}

fn relative_region_cache_dir(cwd: &Path) -> &'static Path {
    if cwd.join("Cargo.toml").is_file()
        && cwd.join("../worldgen/Cargo.toml").is_file()
        && cwd.join("../../Cargo.toml").is_file()
    {
        Path::new("../../local/cache")
    } else {
        Path::new(crate::region::DEFAULT_ATLAS_CACHE_DIR)
    }
}

pub(crate) fn append_cardinal_polyline(
    legs: impl Iterator<Item = (Point, Point)>,
    route: &mut Vec<Point>,
    limit: usize,
) {
    roads::append_route(legs, route, limit);
}

#[inline]
fn point_to_seg_dist_sq_2d(px: f64, pz: f64, ax: f64, az: f64, bx: f64, bz: f64) -> f64 {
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

/// Exact strict superset of river-crossing `CountyRoadSegment`s (~2,000 segments instead of 112,107).
fn filter_river_candidate_county_segments(atlas: &RegionAtlas) -> Vec<CountyRoadSegment> {
    let rivers = atlas.rivers();
    if rivers.is_empty() {
        return Vec::new();
    }
    let mut river_bins: FxHashMap<Point, Vec<(i32, i32, i32, i32)>> = FxHashMap::default();
    for r in rivers {
        let pad = i32::from(r.width_m.div_ceil(2)) + 8;
        let min_x = r.from.x.min(r.to.x) - pad;
        let max_x = r.from.x.max(r.to.x) + pad;
        let min_y = r.from.y.min(r.to.y) - pad;
        let max_y = r.from.y.max(r.to.y) + pad;
        let b0 = roads::bin_at(Point::new(min_x, min_y));
        let b1 = roads::bin_at(Point::new(max_x, max_y));
        for by in b0.y..=b1.y {
            for bx in b0.x..=b1.x {
                river_bins
                    .entry(Point::new(bx, by))
                    .or_default()
                    .push((min_x, max_x, min_y, max_y));
            }
        }
    }
    let mut out = Vec::new();
    for seg in atlas.county_segments() {
        let sx0 = seg.from.x.min(seg.to.x) - 6;
        let sx1 = seg.from.x.max(seg.to.x) + 6;
        let sy0 = seg.from.y.min(seg.to.y) - 6;
        let sy1 = seg.from.y.max(seg.to.y) + 6;
        let b0 = roads::bin_at(Point::new(sx0, sy0));
        let b1 = roads::bin_at(Point::new(sx1, sy1));
        let mut near_river = false;
        'bins: for by in b0.y..=b1.y {
            for bx in b0.x..=b1.x {
                if let Some(list) = river_bins.get(&Point::new(bx, by)) {
                    for &(rx0, rx1, ry0, ry1) in list {
                        if sx0 <= rx1 && sx1 >= rx0 && sy0 <= ry1 && sy1 >= ry0 {
                            near_river = true;
                            break 'bins;
                        }
                    }
                }
            }
        }
        if near_river {
            out.push(seg);
        }
    }
    out
}

#[derive(serde::Serialize)]
struct RegionalSnapshotRef<'a> {
    county_joins: &'a Option<CountyJoins>,
    farmsteads: &'a Option<FarmsteadAtlas>,
    downtown_landmarks: &'a FxHashMap<(u32, Point), Vec<BuildingLot>>,
    public_courts: &'a CourtAtlas,
    industry: &'a IndustryAtlas,
    factory_yards: &'a factory_yards::FactoryYardAtlas,
    grain_elevators: &'a grain_elevators::GrainAtlas,
    feed_mills: &'a feed_mills::FeedAtlas,
    oilseed_presses: &'a oilseed_presses::OilseedAtlas,
    construction: &'a construction::ConstructionAtlas,
    livestock_farms: &'a livestock_farms::LivestockAtlas,
    market_receivers: &'a market_receiving::MarketReceivingAtlas,
    works: &'a works_district::WorksAtlas,
    civic: &'a CivicAtlas,
    fringe: &'a FringeAtlas,
    estates: &'a EstateAtlas,
    tracts: &'a TractAtlas,
    highstreet: &'a HighStreetAtlas,
    grocery_service_courts: &'a grocery_delivery::GroceryCourtAtlas,
    preserves_markets: &'a preserves_market::PreservesMarketAtlas,
    urban: &'a UrbanAtlas,
    bus: &'a bus::BusAtlas,
    subway: &'a subway::SubwayAtlas,
    subway_transfers: &'a subway_transfer::SubwayTransferAtlas,
    airports: &'a airport::AirportAtlas,
    airport_links: &'a airport_link::AirportLinkAtlas,
    airport_passenger_halls: &'a airport_passenger_hall::AirportPassengerHallAtlas,
    airport_coaches: &'a airport_coach::AirportCoachAtlas,
    postal_branches: &'a postal::PostalAtlas,
    library_print: &'a library_print::LibraryPrintAtlas,
    urban_verges: &'a urban_verges::UrbanVergeAtlas,
    district_canopy: &'a district_canopy::DistrictCanopy,
    studios: &'a StudioAtlas,
    transfers: &'a TransferAtlas,
    motels: &'a MotelAtlas,
    hotels: &'a HotelAtlas,
    hall_hotels: &'a HallHotelAtlas,
    zoning: &'a Option<zoning::Zoning>,
    spawn: Point,
    objective: BuildingLot,
    relay: Point,
    parking: &'a parking::ParkingAtlas,
    side_streets: &'a Option<side_street::SideStreets>,
    clinical_reserves:
        &'a BTreeMap<crate::storeys::StoreyPosition, crate::furnishing::SupplyFamily>,
    clinical_alcoves: &'a BTreeMap<Point, Vec<ClinicalAlcove>>,
    ward_observations: &'a BTreeMap<Point, Vec<WardObservation>>,
    bank_branches: &'a BTreeMap<Point, BankBranch>,
    bank_halls: &'a BTreeMap<Point, BankHall>,
    pottery_shops: &'a BTreeMap<Point, PotteryShop>,
    medical_campuses: &'a Vec<MedicalCampus>,
    twin_cinema_access: &'a Option<TwinCinemaAccess>,
    urban_cinema_access: &'a BTreeMap<Point, venue::neighborhood::UrbanCinemaAccess>,
    cinema_public_plans: &'a BTreeMap<Point, venue::CinemaPublicPlan>,
    residential_front_gardens: &'a residential_front_gardens::FrontGardenAtlas,
    neighborhood_halls: &'a BTreeMap<Point, NeighborhoodHall>,
    neighborhood_forecourts: &'a BTreeMap<Point, NeighborhoodForecourt>,
    vocational_sites: &'a BTreeMap<Point, VocationalSite>,
    surface_rail: &'a SurfaceRailNetwork,
    venues_v2: &'a VenuesV2Atlas,
    nts_micro: &'a NtsMicroAtlas,
    urban_plan: &'a UrbanPlanAtlas,
    modular_variants: &'a VariantAtlas,
}

#[derive(serde::Deserialize)]
struct RegionalSnapshot {
    county_joins: Option<CountyJoins>,
    farmsteads: Option<FarmsteadAtlas>,
    downtown_landmarks: FxHashMap<(u32, Point), Vec<BuildingLot>>,
    public_courts: CourtAtlas,
    industry: IndustryAtlas,
    factory_yards: factory_yards::FactoryYardAtlas,
    grain_elevators: grain_elevators::GrainAtlas,
    feed_mills: feed_mills::FeedAtlas,
    oilseed_presses: oilseed_presses::OilseedAtlas,
    construction: construction::ConstructionAtlas,
    livestock_farms: livestock_farms::LivestockAtlas,
    market_receivers: market_receiving::MarketReceivingAtlas,
    works: works_district::WorksAtlas,
    civic: CivicAtlas,
    fringe: FringeAtlas,
    estates: EstateAtlas,
    tracts: TractAtlas,
    highstreet: HighStreetAtlas,
    grocery_service_courts: grocery_delivery::GroceryCourtAtlas,
    preserves_markets: preserves_market::PreservesMarketAtlas,
    urban: UrbanAtlas,
    bus: bus::BusAtlas,
    subway: subway::SubwayAtlas,
    subway_transfers: subway_transfer::SubwayTransferAtlas,
    airports: airport::AirportAtlas,
    airport_links: airport_link::AirportLinkAtlas,
    airport_passenger_halls: airport_passenger_hall::AirportPassengerHallAtlas,
    airport_coaches: airport_coach::AirportCoachAtlas,
    postal_branches: postal::PostalAtlas,
    library_print: library_print::LibraryPrintAtlas,
    urban_verges: urban_verges::UrbanVergeAtlas,
    district_canopy: district_canopy::DistrictCanopy,
    studios: StudioAtlas,
    transfers: TransferAtlas,
    motels: MotelAtlas,
    hotels: HotelAtlas,
    hall_hotels: HallHotelAtlas,
    zoning: Option<zoning::Zoning>,
    spawn: Point,
    objective: BuildingLot,
    relay: Point,
    parking: parking::ParkingAtlas,
    side_streets: Option<side_street::SideStreets>,
    clinical_reserves: BTreeMap<crate::storeys::StoreyPosition, crate::furnishing::SupplyFamily>,
    clinical_alcoves: BTreeMap<Point, Vec<ClinicalAlcove>>,
    ward_observations: BTreeMap<Point, Vec<WardObservation>>,
    bank_branches: BTreeMap<Point, BankBranch>,
    bank_halls: BTreeMap<Point, BankHall>,
    pottery_shops: BTreeMap<Point, PotteryShop>,
    medical_campuses: Vec<MedicalCampus>,
    twin_cinema_access: Option<TwinCinemaAccess>,
    urban_cinema_access: BTreeMap<Point, venue::neighborhood::UrbanCinemaAccess>,
    cinema_public_plans: BTreeMap<Point, venue::CinemaPublicPlan>,
    residential_front_gardens: residential_front_gardens::FrontGardenAtlas,
    neighborhood_halls: BTreeMap<Point, NeighborhoodHall>,
    neighborhood_forecourts: BTreeMap<Point, NeighborhoodForecourt>,
    vocational_sites: BTreeMap<Point, VocationalSite>,
    surface_rail: SurfaceRailNetwork,
    venues_v2: VenuesV2Atlas,
    nts_micro: NtsMicroAtlas,
    urban_plan: UrbanPlanAtlas,
    modular_variants: VariantAtlas,
}

type DecodedNonGrid = (NonGridTownAtlas, Point, [Option<Point>; 3]);
type DecodedPrefix = (
    Option<StitchedRoads>,
    bridges::BridgeIndex,
    Option<MegaProjectAtlas>,
    Option<DecodedNonGrid>,
);

struct CachedRegionPayload {
    stitched: Option<StitchedRoads>,
    county_bridges: bridges::BridgeIndex,
    megaprojects: Option<MegaProjectAtlas>,
    non_grid: Option<DecodedNonGrid>,
    snapshot: Box<RegionalSnapshot>,
}

fn read_cache_array<const N: usize>(cur: &mut &[u8], ctx: &str) -> Result<[u8; N], String> {
    let (chunk, rest) = cur
        .split_first_chunk::<N>()
        .ok_or_else(|| format!("unexpected EOF in {ctx}"))?;
    *cur = rest;
    Ok(*chunk)
}

fn decode_region_prefix(
    mut cur: &[u8],
    rivers: &[crate::region::RiverSegment],
) -> Result<DecodedPrefix, String> {
    let has_stitched = read_cache_array::<1>(&mut cur, "stitched flag")?[0] != 0;
    let stitched = if has_stitched {
        let links = StitchedRoads::decode_links(&mut cur)?;
        Some(StitchedRoads::from_links(rivers, links))
    } else {
        None
    };
    let has_county = read_cache_array::<1>(&mut cur, "county bridge flag")?[0] != 0;
    let county_bridges = if has_county {
        let count = u32::from_le_bytes(read_cache_array::<4>(&mut cur, "county seg len")?) as usize;
        if count > 500_000 {
            return Err("county bridge segment count exceeds cap".into());
        }
        let mut segs = Vec::with_capacity(count);
        for _ in 0..count {
            let fx = i32::from_le_bytes(read_cache_array::<4>(&mut cur, "county seg")?);
            let fy = i32::from_le_bytes(read_cache_array::<4>(&mut cur, "county seg")?);
            let tx = i32::from_le_bytes(read_cache_array::<4>(&mut cur, "county seg")?);
            let ty = i32::from_le_bytes(read_cache_array::<4>(&mut cur, "county seg")?);
            segs.push(CountyRoadSegment {
                from: Point::new(fx, fy),
                to: Point::new(tx, ty),
            });
        }
        bridges::BridgeIndex::from_county_segments(rivers, segs.into_iter())
    } else {
        bridges::BridgeIndex::default()
    };
    let has_mega = read_cache_array::<1>(&mut cur, "mega flag")?[0] != 0;
    let megaprojects = if has_mega {
        Some(MegaProjectAtlas::decode_binary(&mut cur)?)
    } else {
        None
    };
    let has_ng = read_cache_array::<1>(&mut cur, "non-grid flag")?[0] != 0;
    let non_grid = if has_ng {
        let sx = i32::from_le_bytes(read_cache_array::<4>(&mut cur, "ng start x")?);
        let sy = i32::from_le_bytes(read_cache_array::<4>(&mut cur, "ng start y")?);
        let mut kept = [None; 3];
        for slot in &mut kept {
            if read_cache_array::<1>(&mut cur, "ng kept flag")?[0] != 0 {
                let kx = i32::from_le_bytes(read_cache_array::<4>(&mut cur, "ng kept x")?);
                let ky = i32::from_le_bytes(read_cache_array::<4>(&mut cur, "ng kept y")?);
                *slot = Some(Point::new(kx, ky));
            }
        }
        let atlas = NonGridTownAtlas::decode_binary(&mut cur)?;
        Some((atlas, Point::new(sx, sy), kept))
    } else {
        None
    };
    if !cur.is_empty() {
        return Err("trailing bytes in regional cache prefix".into());
    }
    Ok((stitched, county_bridges, megaprojects, non_grid))
}

#[inline(never)]
fn try_load_region_cache(
    path: &Path,
    expected_seed: u64,
    expected_version: u32,
    expected_features_tag: u64,
    rivers: &[crate::region::RiverSegment],
) -> Result<CachedRegionPayload, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    file.take(MAX_REGION_CACHE_BYTES + 1)
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;
    if raw.len() as u64 > MAX_REGION_CACHE_BYTES {
        return Err("regional cache file exceeds size cap".into());
    }
    const HEADER_LEN: usize = 8 + 4 + 1 + 8 + 4 + 8 + 8 + 32;
    if raw.len() < HEADER_LEN {
        return Err("truncated regional cache header".into());
    }
    let mut hdr = raw.as_slice();
    let magic = read_cache_array::<8>(&mut hdr, "region cache header")?;
    if &magic != REGION_CACHE_MAGIC {
        return Err("bad regional cache magic".into());
    }
    let fmt_ver = u32::from_le_bytes(read_cache_array::<4>(&mut hdr, "region cache header")?);
    if fmt_ver != REGION_CACHE_FORMAT_VERSION {
        return Err(format!("unsupported regional cache format {fmt_ver}"));
    }
    let legacy_flag = read_cache_array::<1>(&mut hdr, "region cache header")?[0];
    let expected_legacy = u8::from(cfg!(feature = "legacy-worldgen"));
    if legacy_flag != expected_legacy {
        return Err("legacy-worldgen build mode mismatch".into());
    }
    let seed = u64::from_le_bytes(read_cache_array::<8>(&mut hdr, "region cache header")?);
    let version = u32::from_le_bytes(read_cache_array::<4>(&mut hdr, "region cache header")?);
    let f_tag = u64::from_le_bytes(read_cache_array::<8>(&mut hdr, "region cache header")?);
    if seed != expected_seed || version != expected_version || f_tag != expected_features_tag {
        return Err("regional cache key mismatch".into());
    }
    let payload_len = u64::from_le_bytes(read_cache_array::<8>(&mut hdr, "region cache header")?);
    let expected_hash = read_cache_array::<32>(&mut hdr, "region cache header")?;
    let payload = hdr;
    if payload.len() as u64 != payload_len {
        return Err("truncated or trailing regional cache payload".into());
    }
    let actual_hash = crate::region::snapshot_digest(payload);
    if actual_hash.as_bytes() != &expected_hash {
        return Err("generator inputs changed or regional payload damaged".into());
    }
    let mut cur = payload;
    let prefix_len = u64::from_le_bytes(read_cache_array::<8>(&mut cur, "prefix len")?) as usize;
    if prefix_len > cur.len() {
        return Err("regional cache prefix_len exceeds payload".into());
    }
    let (prefix_bytes, snapshot_bytes) = cur.split_at(prefix_len);
    let (prefix_res, snapshot_res) = rayon::join(
        || decode_region_prefix(prefix_bytes, rivers),
        || -> Result<Box<RegionalSnapshot>, String> {
            let mut snap_cur = snapshot_bytes;
            let snap: RegionalSnapshot = bin_codec::decode_from_cursor(&mut snap_cur)?;
            if !snap_cur.is_empty() {
                return Err("trailing bytes in regional snapshot".into());
            }
            Ok(Box::new(snap))
        },
    );
    let (stitched, county_bridges, megaprojects, non_grid) = prefix_res?;
    let snapshot = snapshot_res?;
    Ok(CachedRegionPayload {
        stitched,
        county_bridges,
        megaprojects,
        non_grid,
        snapshot,
    })
}

#[inline(never)]
fn save_region_cache(
    path: &Path,
    world: &RegionalWorld,
    county_crossings: Option<&[CountyRoadSegment]>,
) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut prefix = Vec::with_capacity(if world.features.non_grid_towns {
        48 * 1024 * 1024
    } else {
        512 * 1024
    });
    if let Some(roads) = world.stitched.as_ref() {
        prefix.push(1);
        roads.encode_links(&mut prefix);
    } else {
        prefix.push(0);
    }
    if let Some(segs) = county_crossings {
        prefix.push(1);
        prefix.extend_from_slice(&(segs.len() as u32).to_le_bytes());
        for seg in segs {
            prefix.extend_from_slice(&seg.from.x.to_le_bytes());
            prefix.extend_from_slice(&seg.from.y.to_le_bytes());
            prefix.extend_from_slice(&seg.to.x.to_le_bytes());
            prefix.extend_from_slice(&seg.to.y.to_le_bytes());
        }
    } else {
        prefix.push(0);
    }
    if world.features.megaprojects {
        prefix.push(1);
        world.megaprojects.encode_binary(&mut prefix);
    } else {
        prefix.push(0);
    }
    if world.features.non_grid_towns {
        prefix.push(1);
        prefix.extend_from_slice(&world.non_grid_start.x.to_le_bytes());
        prefix.extend_from_slice(&world.non_grid_start.y.to_le_bytes());
        for slot in world.non_grid_kept_ids {
            if let Some(pt) = slot {
                prefix.push(1);
                prefix.extend_from_slice(&pt.x.to_le_bytes());
                prefix.extend_from_slice(&pt.y.to_le_bytes());
            } else {
                prefix.push(0);
            }
        }
        world.non_grid_towns.encode_binary(&mut prefix);
    } else {
        prefix.push(0);
    }

    let snap_ref = RegionalSnapshotRef {
        county_joins: &world.county_joins,
        farmsteads: &world.farmsteads,
        downtown_landmarks: &world.downtown_landmarks,
        public_courts: &world.public_courts,
        industry: &world.industry,
        factory_yards: &world.factory_yards,
        grain_elevators: &world.grain_elevators,
        feed_mills: &world.feed_mills,
        oilseed_presses: &world.oilseed_presses,
        construction: &world.construction,
        livestock_farms: &world.livestock_farms,
        market_receivers: &world.market_receivers,
        works: &world.works,
        civic: &world.civic,
        fringe: &world.fringe,
        estates: &world.estates,
        tracts: &world.tracts,
        highstreet: &world.highstreet,
        grocery_service_courts: &world.grocery_service_courts,
        preserves_markets: &world.preserves_markets,
        urban: &world.urban,
        bus: &world.bus,
        subway: &world.subway,
        subway_transfers: &world.subway_transfers,
        airports: &world.airports,
        airport_links: &world.airport_links,
        airport_passenger_halls: &world.airport_passenger_halls,
        airport_coaches: &world.airport_coaches,
        postal_branches: &world.postal_branches,
        library_print: &world.library_print,
        urban_verges: &world.urban_verges,
        district_canopy: &world.district_canopy,
        studios: &world.studios,
        transfers: &world.transfers,
        motels: &world.motels,
        hotels: &world.hotels,
        hall_hotels: &world.hall_hotels,
        zoning: &world.zoning,
        spawn: world.spawn,
        objective: world.objective,
        relay: world.relay,
        parking: &world.parking,
        side_streets: &world.side_streets,
        clinical_reserves: &world.clinical_reserves,
        clinical_alcoves: &world.clinical_alcoves,
        ward_observations: &world.ward_observations,
        bank_branches: &world.bank_branches,
        bank_halls: &world.bank_halls,
        pottery_shops: &world.pottery_shops,
        medical_campuses: &world.medical_campuses,
        twin_cinema_access: &world.twin_cinema_access,
        urban_cinema_access: &world.urban_cinema_access,
        cinema_public_plans: &world.cinema_public_plans,
        residential_front_gardens: &world.residential_front_gardens,
        neighborhood_halls: &world.neighborhood_halls,
        neighborhood_forecourts: &world.neighborhood_forecourts,
        vocational_sites: &world.vocational_sites,
        surface_rail: &world.surface_rail,
        venues_v2: &world.venues_v2,
        nts_micro: &world.nts_micro,
        urban_plan: &world.urban_plan,
        modular_variants: &world.modular_variants,
    };

    let mut payload = Vec::with_capacity(8 + prefix.len() + 8 * 1024 * 1024);
    payload.extend_from_slice(&(prefix.len() as u64).to_le_bytes());
    payload.extend_from_slice(&prefix);
    bin_codec::encode_into(&snap_ref, &mut payload).map_err(std::io::Error::other)?;

    let hash = crate::region::snapshot_digest(&payload);
    let legacy_flag = u8::from(cfg!(feature = "legacy-worldgen"));
    static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp_path = path.with_extension(format!("bin.tmp.{}.{seq}", std::process::id()));
    crate::region::publish_cache(path, &tmp_path, |file| {
        file.write_all(REGION_CACHE_MAGIC)?;
        file.write_all(&REGION_CACHE_FORMAT_VERSION.to_le_bytes())?;
        file.write_all(&[legacy_flag])?;
        file.write_all(&world.seed.to_le_bytes())?;
        file.write_all(&world.version.to_le_bytes())?;
        file.write_all(&world.features.features_tag().to_le_bytes())?;
        file.write_all(&(payload.len() as u64).to_le_bytes())?;
        file.write_all(hash.as_bytes())?;
        file.write_all(&payload)?;
        file.flush()
    })
}

fn since_epoch(version: u32, epoch: u32) -> bool {
    #[cfg(feature = "legacy-worldgen")]
    {
        version >= epoch
    }
    #[cfg(not(feature = "legacy-worldgen"))]
    {
        let _ = (version, epoch);
        true
    }
}

fn usable_lot(
    atlas: &RegionAtlas,
    stitched: Option<&StitchedRoads>,
    anchor: Settlement,
    lot: BuildingLot,
) -> bool {
    let rect = lot.rect();
    if let Some(roads) = stitched
        && atlas.owns_land_rect(anchor, rect.min, rect.max)
        && !roads::near_rect(rect.min, rect.max, |bin| roads.legs_in_bin(bin))
    {
        return true;
    }
    for y in rect.min.y..rect.max.y {
        for x in rect.min.x..rect.max.x {
            let point = Point::new(x, y);
            if lot.contains(point) && !lot_ground(atlas, stitched, anchor, point) {
                return false;
            }
        }
    }
    true
}

fn lot_ground(
    atlas: &RegionAtlas,
    stitched: Option<&StitchedRoads>,
    anchor: Settlement,
    point: Point,
) -> bool {
    let Some(land) = atlas.land_at(point) else {
        return false;
    };
    land.settlement().is_some_and(|s| s.id == anchor.id)
        && !stitched.map_or_else(
            || outside_hub(point, anchor) && land.road().is_some(),
            |roads| roads.covers(point),
        )
}

// Atlas links terminate at the same anchor. The local street grid
// takes over around that hub so the spokes don't pave the blocks.
fn outside_hub(point: Point, site: Settlement) -> bool {
    let approach = i64::from((site.radius / 4).clamp(60, 320));
    distance_squared(point, site.center) >= approach.pow(2)
}

fn uses_regional_corridor(
    stitched: Option<&StitchedRoads>,
    point: Point,
    sample: RegionSample,
) -> bool {
    if let Some(roads) = stitched {
        return roads.covers(point);
    }
    sample.road.is_some()
        && (sample.water
            || sample
                .settlement
                .is_none_or(|site| outside_hub(point, site)))
}

fn end_of_chunk(min: Point) -> Point {
    Point::new(
        min.x.saturating_add(CHUNK_SIZE),
        min.y.saturating_add(CHUNK_SIZE),
    )
}

const fn outside() -> Tile {
    Tile {
        terrain: Terrain::Water,
        feature: None,
        elevation: 0,
    }
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x).saturating_add(a.y.abs_diff(b.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_world_blake3(world: &RegionalWorld) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&world.seed().to_le_bytes());
        hasher.update(&world.version().to_le_bytes());
        hasher.update(&world.spawn().x.to_le_bytes());
        hasher.update(&world.spawn().y.to_le_bytes());
        hasher.update(&(world.motels().len() as u64).to_le_bytes());
        hasher.update(&(world.airports().len() as u64).to_le_bytes());
        hasher.update(&(world.market_pavilions().len() as u64).to_le_bytes());

        let mut coords: Vec<ChunkCoord> = world
            .atlas()
            .settlements()
            .iter()
            .take(12)
            .map(|s| s.center.chunk())
            .collect();
        coords.push(world.spawn().chunk());
        for airport in world.airports() {
            coords.push(airport.id.chunk());
        }
        coords.sort_unstable_by_key(|c| (c.x, c.y));
        coords.dedup();

        for coord in coords {
            let chunk = world.chunk(coord);
            for tile in &chunk.tiles {
                hasher.update(&[tile.terrain as u8]);
                hasher.update(&[tile.feature.map_or(255, |f| f as u8)]);
                hasher.update(&[tile.elevation]);
            }
            let plans = world.buildings_in_chunk(coord);
            for plan in &plans {
                hasher.update(&plan.id.x.to_le_bytes());
                hasher.update(&plan.id.y.to_le_bytes());
                hasher.update(format!("{:?}", plan.kind).as_bytes());
                hasher.update(&[plan.storeys]);
                hasher.update(&(plan.tiles.len() as u64).to_le_bytes());
            }
            assert_eq!(
                world.building_envelopes_in_chunk(coord),
                plans
                    .into_iter()
                    .map(BuildingEnvelope::from)
                    .collect::<Vec<_>>(),
                "building exterior mismatch at {coord:?}",
            );
        }
        *hasher.finalize().as_bytes()
    }

    #[test]
    fn rayon_single_thread_and_multi_thread_produce_bit_identical_blake3() {
        let pool_1 = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("1-thread rayon pool");
        let w1 = pool_1.install(|| RegionalWorld::new(42).expect("1-thread world"));
        let h1 = sample_world_blake3(&w1);
        let so1 = w1.site_oracle().blake3_digest;
        drop(w1);

        let wn = RegionalWorld::new(42).expect("N-thread world");
        assert_eq!(
            wn.features(),
            WorldFeatures::for_version(REGION_GENERATOR_VERSION)
        );
        let hn = sample_world_blake3(&wn);
        assert_eq!(h1, hn);
        assert_eq!(so1, wn.site_oracle().blake3_digest);
    }

    #[test]
    fn cached_atlas_roundtrip_and_corrupt_cache_recovery_are_bit_identical() {
        let dir =
            std::env::temp_dir().join(format!("worldgen_cache_test_{}_{}", std::process::id(), 42));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        let w1 = RegionalWorld::load_or_build_cached_in(42, REGION_GENERATOR_VERSION, &dir)
            .expect("cold cached build");
        let h1 = sample_world_blake3(&w1);
        let cache_file = dir.join(format!("atlas-42-v{REGION_GENERATOR_VERSION}.bin"));
        assert!(cache_file.exists(), "cache file must be written");

        // Warm cache hit must match cold build bit-for-bit.
        let w2 = RegionalWorld::load_or_build_cached_in(42, REGION_GENERATOR_VERSION, &dir)
            .expect("warm cached load");
        assert_eq!(sample_world_blake3(&w2), h1);

        // R3 Mode 1: Bad magic header (direct RegionAtlas recovery).
        let mut bad_magic = vec![0u8; 128];
        bad_magic[..8].copy_from_slice(b"BADMAGIC");
        std::fs::write(&cache_file, &bad_magic).expect("write bad magic");
        let a1 = RegionAtlas::load_or_build_cached(42, true, true, REGION_GENERATOR_VERSION, &dir);
        assert_eq!(a1.seed(), 42);
        assert!(cache_file.exists());

        // R3 Mode 2: Truncated file (direct RegionAtlas recovery).
        let valid_bytes = std::fs::read(&cache_file).expect("read valid cache");
        assert!(valid_bytes.len() > 64);
        std::fs::write(&cache_file, &valid_bytes[..64]).expect("write truncated cache");
        let a2 = RegionAtlas::load_or_build_cached(42, true, true, REGION_GENERATOR_VERSION, &dir);
        assert_eq!(a2.settlements().len(), a1.settlements().len());

        // R3 Mode 3: Flipped byte inside payload (BLAKE3 mismatch via RegionalWorld).
        let mut flipped = valid_bytes;
        let idx = flipped.len() / 2;
        flipped[idx] ^= 0xff;
        std::fs::write(&cache_file, &flipped).expect("write flipped cache");
        let w5 = RegionalWorld::load_or_build_cached_in(42, REGION_GENERATOR_VERSION, &dir)
            .expect("recover from checksum mismatch");
        assert_eq!(sample_world_blake3(&w5), h1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v300_cached_atlas_roundtrip_preserves_hydrology_and_recovers_from_corruption() {
        let dir = std::env::temp_dir().join(format!(
            "worldgen_v300_cache_test_{}_{}",
            std::process::id(),
            42
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        let w1 = RegionalWorld::load_or_build_cached_in(42, PCG_V2_REGION_GENERATOR_VERSION, &dir)
            .expect("cold v300 cached build");
        let h1 = sample_world_blake3(&w1);
        let bodies_len = w1.atlas().inland_water_bodies().len();
        let reaches_len = w1.atlas().river_reaches_v2().len();
        let runoff = w1.atlas().runoff_totals();
        assert!(bodies_len >= 10 && reaches_len > 0 && runoff.is_some());

        let cache_file = dir.join(format!("atlas-42-v{PCG_V2_REGION_GENERATOR_VERSION}.bin"));
        assert!(cache_file.exists(), "v300 cache file must be written");

        let w2 = RegionalWorld::load_or_build_cached_in(42, PCG_V2_REGION_GENERATOR_VERSION, &dir)
            .expect("warm v300 cache hit");
        assert_eq!(sample_world_blake3(&w2), h1);
        assert_eq!(w2.atlas().inland_water_bodies().len(), bodies_len);
        assert_eq!(w2.atlas().river_reaches_v2().len(), reaches_len);
        assert_eq!(w2.atlas().runoff_totals(), runoff);
        assert_eq!(
            w2.water_table_depth_cm(w2.spawn()),
            w1.water_table_depth_cm(w1.spawn())
        );

        let mut corrupt = std::fs::read(&cache_file).expect("read v300 cache");
        let mid = corrupt.len() / 2;
        corrupt[mid] ^= 0xa5;
        std::fs::write(&cache_file, &corrupt).expect("write corrupt v300 cache");
        let w3 = RegionalWorld::load_or_build_cached_in(42, PCG_V2_REGION_GENERATOR_VERSION, &dir)
            .expect("v300 cache rebuild on corruption");
        assert_eq!(sample_world_blake3(&w3), h1);
        assert_eq!(w3.atlas().inland_water_bodies().len(), bodies_len);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v215_frozen_determinism_and_feature_cache_key_isolation() {
        let f215 = WorldFeatures::for_version(REGION_GENERATOR_VERSION);
        assert!(!f215.pcg_v2);
        assert!(!f215.venues_v2);
        assert!(!f215.non_grid_towns);

        let f300 = WorldFeatures::for_version(PCG_V2_REGION_GENERATOR_VERSION);
        assert!(f300.pcg_v2);
        assert!(f300.venues_v2);
        assert!(!f300.non_grid_towns);

        let f400 = WorldFeatures::for_version(PCG_V3_REGION_GENERATOR_VERSION);
        assert!(f400.pcg_v2);
        assert!(f400.venues_v2);
        assert!(f400.non_grid_towns);

        let dir = std::env::temp_dir().join(format!(
            "worldgen_feature_cache_iso_{}_{}",
            std::process::id(),
            42
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        let base = RegionalWorld::load_or_build_cached_in(42, REGION_GENERATOR_VERSION, &dir)
            .expect("v215 default");
        let base_hash = sample_world_blake3(&base);
        assert!(base.venues_v2().is_empty());
        assert!(base.non_grid_towns().is_empty());

        let canonical_path = dir.join(format!("atlas-42-v{REGION_GENERATOR_VERSION}.bin"));
        assert!(canonical_path.exists());
        let canonical_bytes = std::fs::read(&canonical_path).expect("read v215 cache");

        let custom_features = WorldFeatures {
            venues_v2: true,
            ..f215
        };
        assert_ne!(custom_features, f215);
        let override_world = RegionalWorld::load_or_build_cached_with_features(
            42,
            REGION_GENERATOR_VERSION,
            custom_features,
            &dir,
        )
        .expect("v215 with venues_v2 override");
        assert!(!override_world.venues_v2().is_empty());
        let tag = custom_features.features_tag();
        let isolated_path = dir.join(format!(
            "atlas-42-v{REGION_GENERATOR_VERSION}-f{tag:08x}.bin"
        ));
        assert!(isolated_path.exists(), "isolated cache file must exist");
        assert_eq!(
            std::fs::read(&canonical_path).expect("canonical cache untouched"),
            canonical_bytes
        );

        let base_again = RegionalWorld::load_or_build_cached_in(42, REGION_GENERATOR_VERSION, &dir)
            .expect("v215 default reload");
        assert_eq!(sample_world_blake3(&base_again), base_hash);
        assert!(base_again.venues_v2().is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v400_non_grid_towns_and_transit_hooks_and_bus_clearance() {
        let mut w400 = RegionalWorld::new_v3(42).expect("v400 world");
        assert!(w400.features().non_grid_towns);
        assert!(!w400.non_grid_towns().is_empty());
        for town in w400.non_grid_towns().iter().take(12) {
            assert!(
                town.metrics.boeing_phi < 0.55,
                "settlement {} phi={}",
                town.settlement_id,
                town.metrics.boeing_phi
            );
            assert!(!town.parcels.is_empty());
        }

        // Exercise the fitted network and the legacy rail fallback. Fit
        // local RV pitches in reverse order, including every shared border.
        let mut w215 = RegionalWorld::new(42).expect("v215 world");
        let mut w300 = RegionalWorld::new_v2(42).expect("v300 world");
        for world in [&mut w215, &mut w300, &mut w400] {
            let expected = world.rv_sites().to_vec();
            assert!(!expected.is_empty());
            let mut visits = std::collections::BTreeMap::new();
            for site in &expected {
                for dx in [-4, 4] {
                    for dy in [-4, 4] {
                        let chunk = Point::new(site.center.x + dx, site.center.y + dy).chunk();
                        let local = visits
                            .entry(chunk)
                            .or_insert_with(|| world.rv_sites_in_chunk(chunk));
                        assert!(local.contains(site));
                    }
                }
            }
            let spawn = world.spawn();
            for offset in [0, 18, 100, 179] {
                let chunk = Point::new(spawn.x + offset, spawn.y + 12).chunk();
                visits
                    .entry(chunk)
                    .or_insert_with(|| world.rv_sites_in_chunk(chunk));
            }
            world.transit_hooks = Default::default();
            assert!(!world.ferry_routes().is_empty());
            assert!(!world.surface_rail_stops().is_empty());
            if !world.surface_rail_stations().is_empty() {
                assert_eq!(world.surface_rail_stops(), world.surface_rail_stations());
                assert_eq!(
                    world.surface_rail_showcase_segments(),
                    world.surface_rail.segments()
                );
            }
            for (chunk, pitches) in visits.into_iter().rev() {
                assert_eq!(world.rv_sites_in_chunk(chunk), pitches);
            }
            assert_eq!(world.rv_sites(), expected);
        }

        // Verify post-v215 bus loop stays strictly inside 2.50 m carriageway curb on straight berth legs.
        if let Some(loop300) = w300.bus_loops().next() {
            let mid_idx = loop300.lane.len() / 8;
            let p_mid = loop300.pose(mid_idx);
            let lane_pt = loop300.lane[mid_idx % loop300.lane.len()];
            let lateral_dist = ((p_mid.center[0] - lane_pt.x as f32).powi(2)
                + (p_mid.center[1] - lane_pt.y as f32).powi(2))
            .sqrt();
            assert!(
                lateral_dist + 1.305 <= 2.60,
                "post-v215 bus lateral={lateral_dist}"
            );
        }
    }

    #[test]
    fn surface_rail_showcase_clears_trees_planters_and_buildings_on_seed_573114() {
        let w = RegionalWorld::new(573114).expect("v215 seed 573114");
        let stop = w.surface_rail_stops().first().expect("surface rail stop");
        let seg = w
            .surface_rail_showcase_segments()
            .iter()
            .find(|s| s.from == stop.id || s.to == stop.id)
            .expect("matching showcase rail segment");
        let dx = (seg.to.x - seg.from.x).signum();
        let dy = (seg.to.y - seg.from.y).signum();
        let dir = [dx, dy];
        let right = [-dy, dx];
        let len = (seg.to.x - seg.from.x)
            .abs()
            .max((seg.to.y - seg.from.y).abs());
        for along in -10..=(len + 10) {
            for across in -3..=3 {
                let p = Point::new(
                    seg.from.x + dir[0] * along + right[0] * across,
                    seg.from.y + dir[1] * along + right[1] * across,
                );
                assert!(!w.ground_detail_blocks_at(p), "blocked at {p:?}");
                assert!(w.corner_commons_at(p).is_none(), "corner commons at {p:?}");
                assert!(w.public_tree_at(p).is_none(), "public tree at {p:?}");
                assert!(
                    w.urban_verge_plant_at(p).is_none(),
                    "urban verge plant at {p:?}"
                );
                assert!(w.building_id_at(p).is_none(), "building at {p:?}");
            }
        }
    }

    #[test]
    fn v49_parallel_v300_cold_determinism_matches_bit_exact_baseline() {
        let w = RegionalWorld::new_v2(42).expect("cold v300 world");
        let h = sample_world_blake3(&w);
        let so = w.site_oracle().blake3_digest;
        let county = w.atlas().county_road_summary();
        let hex = |b: &[u8; 32]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        assert_eq!(county.segments, 112_107);
        assert_eq!(county.centerline_metres, 168_160_060);
        assert_eq!(w.venues_v2().len(), 64);
        assert_eq!(&hex(&h)[..16], "cd14cf426b279e96");
        assert_eq!(&hex(&so)[..16], "1007ad17aca863d2");

        // Reuse this cold world. Cross chunk boundaries, revisit slots
        // after collisions, and exercise both occupied and vacant points.
        let clear = w.vacancy_survey();
        let mut seen = [false; 2];
        let anchors = [w.spawn(), Point::new(-1, -1), Point::new(0, 0)]
            .into_iter()
            .chain(w.market_receivers().iter().map(|s| s.dock_door).take(4))
            .chain(w.public_courts().iter().map(|s| s.id).take(4))
            .chain(w.farmsteads().iter().map(|s| s.yard).take(4))
            .chain(w.industrial_sites().iter().map(|s| s.id).take(4))
            .chain(w.civic_sites().iter().map(|s| s.id).take(4))
            .chain(w.fringe_sites().iter().map(|s| s.id).take(4))
            .chain(w.employment_estates().iter().map(|s| s.id).take(4))
            .chain(w.settlement_tracts().iter().map(|s| s.access).take(4))
            .chain(w.urban_districts().iter().map(|s| s.accesses[0]).take(4))
            .chain(w.medical_campuses().iter().map(|s| s.entrance).take(4));
        for p in anchors {
            let a = p.chunk().origin();
            for origin in [a, p] {
                for y in [-1, 0, 1, CHUNK_SIZE, 2 * CHUNK_SIZE, 0] {
                    for x in -2..=2 * CHUNK_SIZE {
                        let q = Point::new(origin.x + x, origin.y + y);
                        let vacant = w.site_tile(q, 310).is_none()
                            && w.farmsteads.as_ref().is_none_or(|f| f.tile(q).is_none());
                        assert_eq!(clear(q), vacant, "vacancy at {q:?}");
                        seen[usize::from(vacant)] = true;
                    }
                }
            }
        }
        assert_eq!(seen, [true, true]);
    }

    #[test]
    fn v50_q010_rotated_interiors_and_spline_ribbons_in_default_v300_towns() {
        let w300 = RegionalWorld::new_v2(42).expect("default v300 world");
        assert!(!w300.features().non_grid_towns);
        let summary = w300.q010_town_morphology_summary();
        assert!(
            summary.enabled,
            "Q-010 must be active on default v300 towns"
        );
        assert!(
            summary.towns_covered >= 8,
            "expected >= 8 default towns covered, got {}",
            summary.towns_covered
        );
        assert!(summary.spline_ribbon_count >= 32);
        assert!(summary.total_spline_length_m > 2_000.0);
        assert!(summary.junction_fillet_count >= 24);
        assert!(
            summary.max_endpoint_gap_mm < 0.01,
            "junction gap {:.4}mm must be 0.00 mm",
            summary.max_endpoint_gap_mm
        );
        assert!(
            summary.min_c1_tangent_dot >= 0.90,
            "spline C1 tangent continuity {:.4} < 0.90",
            summary.min_c1_tangent_dot
        );
        assert!(
            summary.max_spline_grade_pct <= Q010_MAX_SPLINE_GRADE_PCT,
            "spline grade {:.2}% > {:.2}%",
            summary.max_spline_grade_pct,
            Q010_MAX_SPLINE_GRADE_PCT
        );
        assert!(summary.rotated_interior_count >= 24);
        assert_eq!(
            summary.non_axis_aligned_interiors, summary.rotated_interior_count,
            "every P6.5 interior must be non-axis-aligned"
        );
        assert!(
            summary.tavern_patio_interiors >= 4,
            "Oak & Brass Tavern front-patio interiors must be present"
        );
        assert!(
            summary.max_socket_error_mm < Q010_MAX_SOCKET_ERROR_MM,
            "portal socket error {:.4}mm >= 0.01mm",
            summary.max_socket_error_mm
        );
        assert!(
            summary.max_frame_roundtrip_err_m < 1.0e-6,
            "local<->world rigid frame roundtrip error {:.3e}m",
            summary.max_frame_roundtrip_err_m
        );
        assert!(
            summary.min_road_clearance_m >= Q010_MIN_ROAD_CLEARANCE_M,
            "min road clearance {:.2}m < 1.8m",
            summary.min_road_clearance_m
        );
        assert_eq!(summary.pairwise_obb_overlaps, 0);
        assert!(
            summary.all_can_round_corner_ok,
            "every rotated interior must preserve can_round_corner"
        );
        assert!(summary.draw_budget.within_budget);
        assert!((summary.draw_budget.ring3_horizon_span_m - RING3_HORIZON_SPAN_M).abs() < 0.1);

        // Verify chunk-indexed lookups match settlement interiors & spline ribbons.
        let first_interior = w300
            .urban_ribbon_atlas()
            .interiors()
            .first()
            .expect("first rotated interior");
        assert!(
            w300.rotated_interiors_in_chunk(first_interior.owner_chunk())
                .iter()
                .any(|b| b.id == first_interior.id)
        );
        assert!(
            !w300
                .rotated_interiors_for_settlement(first_interior.settlement_id)
                .is_empty()
        );
        let first_ribbon = w300
            .urban_ribbon_atlas()
            .ribbons()
            .first()
            .expect("first spline ribbon");
        let mid = first_ribbon
            .sample_at_u((first_ribbon.total_length_m * 0.5) as f32)
            .expect("mid sample");
        let mid_chunk = Point::new(mid.pos[0].floor() as i32, mid.pos[2].floor() as i32).chunk();
        assert!(
            w300.spline_road_ribbons_in_chunk(mid_chunk)
                .iter()
                .any(|r| r.id == first_ribbon.id)
        );

        // Determinism check against an independent rebuild of the ribbon atlas.
        let atlas_again = UrbanRibbonAtlas::build_default_towns(&w300);
        assert_eq!(atlas_again.summary(), summary);
        assert_eq!(
            atlas_again.interiors().len(),
            w300.urban_ribbon_atlas().interiors().len()
        );
        assert_eq!(
            atlas_again.ribbons().len(),
            w300.urban_ribbon_atlas().ribbons().len()
        );

        // Frozen v215 remains 100% untouched (Q-010 empty on v215).
        let w215 = RegionalWorld::new(42).expect("frozen v215 world");
        let s215 = w215.q010_town_morphology_summary();
        assert!(!s215.enabled);
        assert_eq!(s215.rotated_interior_count, 0);
        assert_eq!(s215.spline_ribbon_count, 0);
    }

    #[test]
    fn surgical_donor_block_invalidation_clears_only_targeted_blocks() {
        let world = RegionalWorld::new(42).expect("v215 world");
        let donor = world
            .fringe_sites()
            .first()
            .expect("fringe donor site")
            .donor;
        let anchor = world.atlas.catchment_at(donor).expect("donor settlement");
        let district = world.district(anchor);
        let donor_block = district.block_at(donor);
        let preserved_block = district.block(Point::new(donor_block.key.x + 1, donor_block.key.y));

        // Warm all three lot caches for both the donor block and an unrelated sibling block.
        let donor_lots_before = world.lots_for_block(district, donor_block, anchor);
        let donor_retained_before = world.retained_lots_for_block(district, donor_block, anchor);
        let donor_live_before = world.live_lots_for_block(district, donor_block, anchor);
        let preserved_lots_before = world.lots_for_block(district, preserved_block, anchor);
        let preserved_retained_before =
            world.retained_lots_for_block(district, preserved_block, anchor);
        let preserved_live_before = world.live_lots_for_block(district, preserved_block, anchor);

        // Donor must already be absent from cached baseline/live lots.
        assert!(donor_lots_before.iter().all(|lot| lot.door != donor));
        assert!(donor_live_before.iter().all(|lot| lot.door != donor));

        world.invalidate_lot_caches_for_donors([donor]);

        // Targeted donor block must miss and recompute across all three caches.
        let donor_lots_after = world.lots_for_block(district, donor_block, anchor);
        let donor_retained_after = world.retained_lots_for_block(district, donor_block, anchor);
        let donor_live_after = world.live_lots_for_block(district, donor_block, anchor);
        assert!(!Arc::ptr_eq(&donor_lots_before, &donor_lots_after));
        assert!(!Arc::ptr_eq(&donor_retained_before, &donor_retained_after));
        assert!(!Arc::ptr_eq(&donor_live_before, &donor_live_after));
        assert_eq!(*donor_lots_before, *donor_lots_after);
        assert_eq!(*donor_retained_before, *donor_retained_after);
        assert_eq!(*donor_live_before, *donor_live_after);

        // Unrelated sibling block must stay resident in all three caches.
        let preserved_lots_after = world.lots_for_block(district, preserved_block, anchor);
        let preserved_retained_after =
            world.retained_lots_for_block(district, preserved_block, anchor);
        let preserved_live_after = world.live_lots_for_block(district, preserved_block, anchor);
        assert!(Arc::ptr_eq(&preserved_lots_before, &preserved_lots_after));
        assert!(Arc::ptr_eq(
            &preserved_retained_before,
            &preserved_retained_after
        ));
        assert!(Arc::ptr_eq(&preserved_live_before, &preserved_live_after));
    }

    #[test]
    fn fresh_workspace_members_share_one_regional_cache() {
        let root = std::env::temp_dir().join(format!("worldgen-layout-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let member = root.join("crates/worldgen");
        let client = root.join("crates/client");
        for dir in [&root, &member, &client] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("Cargo.toml"), b"").unwrap();
        }
        assert_eq!(relative_region_cache_dir(&root), Path::new("local/cache"));
        for dir in [&member, &client] {
            assert_eq!(
                relative_region_cache_dir(dir),
                Path::new("../../local/cache")
            );
        }
        assert!(!root.join("local").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn regional_cache_build_mode_and_failed_writes_are_isolated() {
        let dir = std::env::temp_dir().join(format!("region-staging-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("scratch folder");
        let version = PCG_V3_REGION_GENERATOR_VERSION;
        let mut features = WorldFeatures::for_version(version);
        let base = RegionalWorld::region_cache_path_with_features(&dir, 42, version, features);
        features.megaprojects = !features.megaprojects;
        let custom = RegionalWorld::region_cache_path_with_features(&dir, 42, version, features);
        assert_ne!(base, custom);
        for path in [&base, &custom] {
            assert_eq!(
                path.ends_with("region-42-v400.bin"),
                path == &base && !cfg!(feature = "legacy-worldgen")
            );
            assert_eq!(
                path.to_string_lossy().ends_with("-legacy.bin"),
                cfg!(feature = "legacy-worldgen")
            );
        }
        let tmp = dir.join("write.tmp");
        fs::write(&base, b"original").expect("existing cache");
        let err = crate::region::publish_cache(&base, &tmp, |file| {
            file.write_all(b"partial")?;
            Err(std::io::Error::other("simulated disk failure"))
        });
        assert!(err.is_err() && !tmp.exists());
        assert_eq!(fs::read(&base).expect("old payload"), b"original");
        fs::write(&tmp, b"other writer").expect("other temp");
        assert!(crate::region::publish_cache(&base, &tmp, |_| Ok(())).is_err());
        assert_eq!(fs::read(&tmp).expect("other payload"), b"other writer");
        fs::remove_file(tmp).expect("remove fixture");
        fs::remove_file(base).expect("remove fixture");
        fs::remove_dir(dir).expect("remove scratch folder");
    }

    /// Inspect resolved seating, bed surfaces and working sides. Equal
    /// walls and lot ids do not establish an equal furnished plan.
    fn sampled_interiors(world: &RegionalWorld) -> Vec<(Point, Vec<u8>)> {
        let mut seen = std::collections::BTreeSet::new();
        let mut sample = Vec::new();
        for site in world.atlas().settlements().iter().take(12) {
            for plan in world.buildings_in_chunk(site.center.chunk()) {
                if !seen.insert(plan.id) {
                    continue;
                }
                let floors = crate::storeys::plan_building(&plan);
                let mut bytes = Vec::new();
                bin_codec::encode_into(&floors, &mut bytes).expect("storeys");
                sample.push((plan.id, bytes));
            }
        }
        assert!(!sample.is_empty());
        sample
    }

    // Cross each town in both directions. Central chunks alone miss rows
    // that yielded their lots to sites placed later in generation.
    fn assert_settled_frontages(fresh: &RegionalWorld, restored: &RegionalWorld) {
        for &town in fresh.atlas().settlements().iter().take(12) {
            let district = fresh.district(town);
            let center = district.block_at(town.center).key;
            for d in 1..=4 {
                for (x, y) in [(d, 0), (-d, 0), (0, d), (0, -d)] {
                    let block = district.block(Point::new(center.x + x, center.y + y));
                    assert_eq!(
                        fresh.live_lots_for_block(district, block, town),
                        restored.live_lots_for_block(district, block, town),
                        "frontages changed after reload in settlement {} block {:?}",
                        town.id,
                        block.key
                    );
                }
            }
        }
    }

    #[test]
    fn wave4_regional_world_cache_roundtrip_and_corruption_recovery_parity() {
        let dir = std::env::temp_dir().join(format!(
            "worldgen_w4_region_cache_{}_{}",
            std::process::id(),
            42
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");

        let f400 = WorldFeatures::for_version(PCG_V3_REGION_GENERATOR_VERSION);
        let w_cold = RegionalWorld::load_or_build_cached_with_features(
            42,
            PCG_V3_REGION_GENERATOR_VERSION,
            f400,
            &dir,
        )
        .expect("cold v400 build");
        let h_cold = sample_world_blake3(&w_cold);
        let region_file = RegionalWorld::region_cache_path_with_features(
            &dir,
            42,
            PCG_V3_REGION_GENERATOR_VERSION,
            f400,
        );
        assert!(region_file.exists(), "region-*.bin cache must be created");

        // Warm cache load must match cold build bit-for-bit including non-grid towns & start point.
        let w_warm = RegionalWorld::load_or_build_cached_with_features(
            42,
            PCG_V3_REGION_GENERATOR_VERSION,
            f400,
            &dir,
        )
        .expect("warm v400 cache hit");
        assert_eq!(sample_world_blake3(&w_warm), h_cold);
        assert_eq!(w_warm.non_grid_start_point(), w_cold.non_grid_start_point());
        assert_eq!(sampled_interiors(&w_cold), sampled_interiors(&w_warm));
        assert_eq!(
            w_warm.non_grid_default_kept_ids(),
            w_cold.non_grid_default_kept_ids()
        );
        assert_eq!(w_warm.non_grid_towns().len(), w_cold.non_grid_towns().len());
        assert_eq!(
            w_warm.non_grid_towns()[0].buildings.len(),
            w_cold.non_grid_towns()[0].buildings.len()
        );
        // Verify full-world `SLREGN03` snapshot parity across core atlases & fast warm hit.
        assert_eq!(w_warm.public_courts().len(), w_cold.public_courts().len());
        assert_eq!(
            w_warm.industrial_sites().len(),
            w_cold.industrial_sites().len()
        );
        assert_eq!(
            w_warm.settlement_tracts().len(),
            w_cold.settlement_tracts().len()
        );
        assert_eq!(
            w_warm.urban_districts().len(),
            w_cold.urban_districts().len()
        );
        assert_eq!(w_warm.airports().len(), w_cold.airports().len());
        assert_eq!(w_warm.motels().len(), w_cold.motels().len());
        assert_eq!(w_warm.bus_loops().count(), w_cold.bus_loops().count());
        assert_eq!(
            w_warm.postal_branches().count(),
            w_cold.postal_branches().count()
        );
        assert_eq!(
            w_warm.site_oracle().blake3_digest,
            w_cold.site_oracle().blake3_digest
        );

        // Corrupt a payload byte inside region-*.bin and verify seamless BLAKE3 recovery.
        let mut bytes = std::fs::read(&region_file).expect("read region cache");
        assert_eq!(&bytes[..8], REGION_CACHE_MAGIC);
        let header = 8 + 4 + 1 + 8 + 4 + 8 + 8;
        let original = bytes[header..header + 32].to_vec();
        let old = blake3::hash(&bytes[header + 32..]);
        bytes[header..header + 32].copy_from_slice(old.as_bytes());
        std::fs::write(&region_file, &bytes).expect("intact payload from a prior generator");
        assert!(
            try_load_region_cache(
                &region_file,
                42,
                PCG_V3_REGION_GENERATOR_VERSION,
                f400.features_tag(),
                w_cold.atlas().rivers()
            )
            .is_err()
        );
        bytes[header..header + 32].copy_from_slice(&original);
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0x5a;
        std::fs::write(&region_file, &bytes).expect("write corrupt region cache");
        let w_recovered = RegionalWorld::load_or_build_cached_with_features(
            42,
            PCG_V3_REGION_GENERATOR_VERSION,
            f400,
            &dir,
        )
        .expect("recover from corrupt region cache");
        assert_eq!(sample_world_blake3(&w_recovered), h_cold);
        assert_eq!(
            w_recovered.non_grid_towns()[0].buildings.len(),
            w_cold.non_grid_towns()[0].buildings.len()
        );

        // Also verify bit-exact cold vs warm `SLREGN03` roundtrip on canonical `v215` (with
        // zero modification to `atlas-42-v215.bin`).
        let f215 = WorldFeatures::for_version(REGION_GENERATOR_VERSION);
        let w215_cold = RegionalWorld::load_or_build_cached_with_features(
            42,
            REGION_GENERATOR_VERSION,
            f215,
            &dir,
        )
        .expect("cold v215 build");
        let h215_cold = sample_world_blake3(&w215_cold);
        let w215_warm = RegionalWorld::load_or_build_cached_with_features(
            42,
            REGION_GENERATOR_VERSION,
            f215,
            &dir,
        )
        .expect("warm v215 cache hit");
        assert_settled_frontages(&w215_cold, &w215_warm);
        assert_eq!(sample_world_blake3(&w215_warm), h215_cold);
        assert_eq!(w215_warm.airports().len(), w215_cold.airports().len());
        assert_eq!(sampled_interiors(&w215_cold), sampled_interiors(&w215_warm));

        // Sample the population survey itself, including dependent services
        // well away from each chunk at the centre of town.
        let survey = |region: &RegionalWorld| {
            let mut sites = Vec::new();
            region.visit_neighborhood_buildings(region.spawn(), None, |_, plan| {
                sites.push((plan.id, plan.kind, region.commercial_service_at(plan.id)));
                sites.len() < 512
            });
            assert!(sites.iter().any(|(_, _, service)| service.is_some()));
            sites
        };
        let fresh = survey(&w215_cold);
        let restored = survey(&w215_warm);
        assert_eq!(fresh.len(), restored.len());
        for (before, after) in fresh.iter().zip(&restored) {
            assert_eq!(before, after, "service frontage changed across reload");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wave4_landmarks_catalog_determinism_cable_crossing_bridge_and_citadel_approach() {
        let mut feat = WorldFeatures::for_version(PCG_V2_REGION_GENERATOR_VERSION);
        feat.megaprojects = true;
        feat.geology_v3 = true;
        let w1 = RegionalWorld::with_features(42, PCG_V2_REGION_GENERATOR_VERSION, feat)
            .expect("v300 + megaprojects + geology_v3");
        let w2 = RegionalWorld::with_features(42, PCG_V2_REGION_GENERATOR_VERSION, feat)
            .expect("deterministic rebuild");

        let sites = w1.landmark_sites();
        assert!(w1.landmarks_catalog.get().is_none());
        let target = sites
            .iter()
            .find(|s| s.kind == LandmarkKind::DowntownSkyline)
            .expect("skyline");
        let eye = Point::new(target.anchor.x - 1000, target.anchor.y);
        let sighted = w1
            .sight_landmark(eye, [1.0, 0.0], 5000.0, 0.9)
            .expect("skyline sighting");
        assert!(w1.landmarks_catalog.get().is_none());
        assert_eq!(w1.landmark_destination(sighted.id), Some(sighted));
        let cat1 = w1.landmarks();
        let cat2 = w2.landmarks();
        assert_eq!(sites.len(), cat1.len());
        for (site, dest) in sites.iter().zip(cat1.all()) {
            assert_eq!(site.id, dest.id);
            assert_eq!(site.kind, dest.kind);
            assert_eq!(site.anchor, dest.anchor);
            assert_eq!(site.title, dest.title);
            assert_eq!(site.elevation_m(&w1), dest.elevation_m);
            assert_eq!(site.silhouette_height_m, dest.silhouette_height_m);
        }
        assert_eq!(
            cat1.sight_along_ray(eye, [1.0, 0.0], 5000.0, 0.9),
            Some(sighted)
        );
        assert_eq!(
            cat1, cat2,
            "RegionalLandmarkCatalog must be bit-deterministic"
        );
        assert!(cat1.first_of_kind(LandmarkKind::DowntownSkyline).is_some());
        assert!(cat1.first_of_kind(LandmarkKind::AlpineCitadel).is_some());
        assert!(
            cat1.first_of_kind(LandmarkKind::CableStayedCrossing)
                .is_some()
        );
        assert!(
            cat1.first_of_kind(LandmarkKind::GrandCentralStation)
                .is_some()
        );
        assert!(
            cat1.first_of_kind(LandmarkKind::SurfaceRailStation)
                .is_some()
        );
        assert_eq!(
            cat1.by_kind(LandmarkKind::FerryPier).count(),
            w1.ferry_routes().len()
        );
        assert_eq!(
            cat1.by_kind(LandmarkKind::AirTerminal).count(),
            w1.airports().len()
        );
        assert!(cat1.first_of_kind(LandmarkKind::SettlementCenter).is_some());

        // On flat/standard v215 relief (`seed 42`), regional & municipal airfields are guaranteed
        // present and indexed 1:1 into `LandmarkKind::AirTerminal`.
        let w_flat = RegionalWorld::new(42).expect("v215 world");
        assert!(w_flat.airports().len() >= 2);
        assert_eq!(
            w_flat
                .landmarks()
                .by_kind(LandmarkKind::AirTerminal)
                .count(),
            w_flat.airports().len()
        );
        assert!(
            w_flat
                .landmarks()
                .first_of_kind(LandmarkKind::AirTerminal)
                .is_some()
        );

        // CableStayedCrossing must be wired into `bridge_at` AND resolve to walkable `Terrain::Bridge`.
        let crossing = w1
            .megaproject_of_kind(MegaKind::CableStayedCrossing)
            .expect("cable-stayed crossing");
        assert!(
            w1.bridge_at(crossing.anchor).is_some(),
            "CableStayedCrossing anchor must resolve in RegionalWorld::bridge_at"
        );
        assert_eq!(
            w1.tile(crossing.anchor).terrain,
            Terrain::Bridge,
            "CableStayedCrossing anchor tile must be Terrain::Bridge"
        );
        assert!(
            !crossing.connector_legs.is_empty(),
            "CableStayedCrossing must have portal connector road legs"
        );

        // AlpineCitadel must expose its graded switchback approach road linking motor_court_center.
        let citadel = w1.citadel().expect("geology_v3 citadel");
        assert!(
            !w1.citadel_approach_road().is_empty(),
            "citadel switchback approach road must be populated"
        );
        assert!(
            !w1.citadel_approach_grades().is_empty(),
            "citadel switchback grades must be populated"
        );
        assert!(
            matches!(
                w1.tile(citadel.motor_court_center).terrain,
                Terrain::Road | Terrain::Bridge
            ),
            "citadel motor court must sit on Terrain::Road or Bridge"
        );

        // Horizon sighting along the vector toward the Alpine Citadel locks onto a landmark.
        let citadel_lm = cat1
            .first_of_kind(LandmarkKind::AlpineCitadel)
            .expect("citadel landmark");
        assert!(citadel_lm.road_connected);
        let sight_origin = Point::new(citadel_lm.anchor.x - 1_200, citadel_lm.anchor.y - 900);
        let dx = (citadel_lm.anchor.x - sight_origin.x) as f32;
        let dz = (citadel_lm.anchor.y - sight_origin.y) as f32;
        let sighted = cat1
            .sight_along_ray(sight_origin, [dx, dz], 25_000.0, 0.96)
            .expect("expected sighted landmark");
        assert_eq!(sighted.id, citadel_lm.id);
    }

    #[test]
    fn wave4_non_grid_legacy_overlap_cache_and_zero_alloc_road_edges() {
        let w = RegionalWorld::new_v3(42).expect("v400 world");
        let spawn_chunk = w.spawn().chunk();
        let vec_edges = w.non_grid_road_edges_in_chunk(spawn_chunk);
        let iter_edges: Vec<NonGridRoadEdge> = w
            .non_grid_road_edges_iter_in_chunk(spawn_chunk)
            .cloned()
            .collect();
        let arc_edges = w.non_grid_road_edges_arc_in_chunk(spawn_chunk);
        assert_eq!(iter_edges, vec_edges);
        assert_eq!(arc_edges.as_ref(), vec_edges.as_slice());

        // Second Arc lookup hits the per-chunk cache and shares the exact allocation.
        let arc_edges_2 = w.non_grid_road_edges_arc_in_chunk(spawn_chunk);
        assert!(Arc::ptr_eq(&arc_edges, &arc_edges_2));

        // Verify cached legacy-building overlap predicate matches O(1) lookup cleanly.
        let pinned = w.first_outpost();
        for b in w.non_grid_buildings_in_chunk(spawn_chunk) {
            let expected = b.sample_points().into_iter().any(|[sx, sz]| {
                let cx = sx.round() as i32;
                let cz = sz.round() as i32;
                (-1..=1).any(|dz| {
                    (-1..=1)
                        .any(|dx| w.building_id_at(Point::new(cx + dx, cz + dz)) == Some(pinned))
                })
            });
            assert_eq!(w.non_grid_building_overlaps_legacy(&b, pinned), expected);
        }
    }

    #[test]
    fn wave5_non_grid_interiors_universal_restrooms_entertainment_and_slregn03_roundtrip() {
        assert_eq!(REGION_CACHE_MAGIC, b"SLREGN04");
        assert_eq!(REGION_CACHE_FORMAT_VERSION, 4);

        let mut f400 = WorldFeatures::for_version(PCG_V3_REGION_GENERATOR_VERSION);
        f400.urban_planning_v1 = true;
        f400.modular_variants_v1 = true;
        let dir = std::env::temp_dir().join(format!(
            "survival-lab-wave5-slregn03-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);

        let w = RegionalWorld::load_or_build_cached_with_features(
            42,
            PCG_V3_REGION_GENERATOR_VERSION,
            f400,
            &dir,
        )
        .expect("v400 cold build");
        let w_warm = RegionalWorld::load_or_build_cached_with_features(
            42,
            PCG_V3_REGION_GENERATOR_VERSION,
            f400,
            &dir,
        )
        .expect("v400 warm SLREGN03 hit");
        assert_settled_frontages(&w, &w_warm);

        // 1. Non-grid bin-backed door/interior lookup & deterministic fixtures survive SLREGN03.
        let town = w.non_grid_towns().first().expect("non-grid town");
        assert!(!town.buildings.is_empty());
        for b in town.buildings.iter().take(48) {
            let fx_cold = w
                .non_grid_interior_fixtures(b.id)
                .expect("cold interior fixtures");
            let fx_warm = w_warm
                .non_grid_interior_fixtures(b.id)
                .expect("warm interior fixtures");
            assert_eq!(fx_cold, fx_warm);
            assert_eq!(
                w.non_grid_building_at_door_or_interior(b.door_world)
                    .map(|x| x.id),
                Some(b.id)
            );
            assert_eq!(
                w.non_grid_building_at_door_or_interior(fx_cold.entry)
                    .map(|x| x.id),
                Some(b.id)
            );
            assert!(!w.point_blocked_by_non_grid_building(b.door_world, None));
            assert!(!w.point_blocked_by_non_grid_building(b.approach_world, None));
            assert!(!w.point_blocked_by_non_grid_building(fx_cold.entry, None));
        }

        // 2. Third-places & modular variants expose real sim fixtures & restrooms via RegionalWorld.
        for tp in w.third_places().iter().take(6) {
            let fxs = w.building_fixtures(&tp.plan);
            assert!(!fxs.is_empty());
            assert!(fxs.iter().any(|f| f.kind == crate::FixtureKind::Toilet));
            assert!(fxs.iter().any(|f| f.kind == crate::FixtureKind::Vanity));
        }
        for mv in w
            .modular_variants()
            .iter()
            .filter(|m| !m.is_open_air)
            .take(12)
        {
            let fxs = w.building_fixtures(&mv.plan);
            assert!(!fxs.is_empty());
            assert!(fxs.iter().any(|f| f.kind == crate::FixtureKind::Toilet));
            assert!(fxs.iter().any(|f| f.kind == crate::FixtureKind::Vanity));
        }

        // 3. Universal restrooms across homes, clinics, hotels, banks, factories, transit, parks.
        if let Some(farm) = w.farmsteads().first()
            && let Some(house_plan) = w
                .buildings_in_chunk(farm.house.chunk())
                .into_iter()
                .find(|p| p.id == farm.house)
        {
            let fxs = w.building_fixtures(&house_plan);
            assert!(fxs.iter().any(|f| f.kind == crate::FixtureKind::Toilet));
            assert!(fxs.iter().any(|f| f.kind == crate::FixtureKind::Shower));
            assert!(fxs.iter().any(|f| f.kind == crate::FixtureKind::Bed));
            assert!(fxs.iter().any(|f| f.kind == crate::FixtureKind::Stove));
        }
        for site in w.civic_sites_all().iter().take(4) {
            let plan = site.plan();
            let fxs = w.building_fixtures(&plan);
            assert!(fxs.iter().any(|f| f.kind == crate::FixtureKind::Toilet));
            assert!(fxs.iter().any(|f| f.kind == crate::FixtureKind::Vanity));
        }
        for station in w.rail_stations().iter().take(4) {
            let rf = station.restroom_fixtures();
            assert_eq!(rf[0].kind, crate::FixtureKind::Toilet);
            assert_eq!(rf[1].kind, crate::FixtureKind::Vanity);
            assert_ne!(rf[0].point.y, station.id.y);
        }
        if let Some(sub) = w.subway_stations().next() {
            let rf = sub.restroom_fixtures();
            assert!(rf.iter().any(|(_, f)| f.kind == crate::FixtureKind::Toilet));
            assert!(rf.iter().any(|(_, f)| f.kind == crate::FixtureKind::Vanity));
        }
        if let Some(airport) = w.airports().first() {
            let fxs = w.building_fixtures(&airport.terminal);
            assert!(fxs.iter().any(|f| f.kind == crate::FixtureKind::Toilet));
            assert!(fxs.iter().any(|f| f.kind == crate::FixtureKind::Vanity));
        }
        if let Some(park) = w
            .settlement_tracts()
            .iter()
            .filter_map(|t| t.park.as_ref())
            .next()
        {
            let rf = park.restroom_fixtures();
            assert!(rf.iter().any(|f| f.kind == crate::FixtureKind::Toilet));
            assert!(rf.iter().any(|f| f.kind == crate::FixtureKind::Vanity));
        }
        for ub in w.urban_ribbon_atlas().interiors().iter().take(8) {
            assert!(
                ub.cells
                    .iter()
                    .any(|c| c.passable && c.room == crate::RoomKind::Bath)
            );
        }
        for rb in w
            .outer_rural_village_atlas()
            .rural_interiors()
            .iter()
            .filter(|r| {
                matches!(
                    r.archetype,
                    OuterRuralArchetype::FarmlandHomestead | OuterRuralArchetype::RuralGeneralStore
                )
            })
            .take(8)
        {
            assert!(
                rb.cells
                    .iter()
                    .any(|c| c.passable && c.room == crate::RoomKind::Bath)
            );
        }

        // 4. Lazy SKU batches for settlements beyond the initial 24 towns.
        if let Some(beyond) = w
            .atlas()
            .settlements()
            .iter()
            .find(|s| w.sku_atlas_batches_for_settlement(s.id).is_empty())
        {
            let lazy = w.default_town_sku_batches_for_settlement(beyond.id);
            assert_eq!(lazy.len(), 3);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn canonical_lot_pipeline_digest64(world: &RegionalWorld) -> u64 {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&world.seed().to_le_bytes());
        hasher.update(&world.version().to_le_bytes());
        let spawn = world.spawn();
        hasher.update(&spawn.x.to_le_bytes());
        hasher.update(&spawn.y.to_le_bytes());
        let out = world.first_outpost();
        hasher.update(&out.x.to_le_bytes());
        hasher.update(&out.y.to_le_bytes());

        // Sample chunks across spawn, first town, first village, highstreet compounds, and library print rooms.
        let mut anchors: Vec<Point> = vec![spawn, out];
        for kind in [
            SettlementKind::Regional,
            SettlementKind::Town,
            SettlementKind::Village,
        ] {
            if let Some(s) = world.atlas().settlements().iter().find(|s| s.kind == kind) {
                anchors.push(s.center);
            }
        }
        for site in world.highstreet_compounds().take(4) {
            anchors.push(site.id);
        }
        for room in world.library_print_rooms().take(4) {
            anchors.push(room.entrance);
        }
        for anchor in anchors {
            let base = anchor.chunk();
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let cc = ChunkCoord::new(base.x + dx, base.y + dy);
                    let chunk = world.chunk(cc);
                    for tile in &chunk.tiles {
                        hasher.update(&[
                            tile.terrain as u8,
                            tile.feature.map_or(255, |f| f as u8),
                            tile.elevation,
                        ]);
                    }
                    let mut plans = world.buildings_in_chunk(cc);
                    plans.sort_by_key(|b| (b.id.x, b.id.y, b.door.x, b.door.y));
                    hasher.update(&(plans.len() as u32).to_le_bytes());
                    for b in plans {
                        hasher.update(&b.id.x.to_le_bytes());
                        hasher.update(&b.id.y.to_le_bytes());
                        hasher.update(&b.door.x.to_le_bytes());
                        hasher.update(&b.door.y.to_le_bytes());
                        hasher.update(&(b.tiles.len() as u32).to_le_bytes());
                        hasher.update(&(b.props.len() as u32).to_le_bytes());
                        hasher.update(&(b.dwellings.len() as u32).to_le_bytes());
                    }
                }
            }
        }
        hasher.update(&world.site_oracle().blake3_digest);
        let bytes = *hasher.finalize().as_bytes();
        u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ])
    }

    #[test]
    fn surgical_lot_cache_invalidation_preserves_exact_v215_and_v300_digests_across_seeds() {
        let world = RegionalWorld::new(42).expect("v215 world");
        let room = world
            .library_print_rooms()
            .next()
            .expect("library print room");
        let anchor = world
            .atlas
            .sample(room.entrance)
            .and_then(|s| s.settlement)
            .expect("room settlement");
        let district = world.district(anchor);
        let target_block = district.block_at(room.entrance);
        let far_block = district.block(Point::new(target_block.key.x + 3, target_block.key.y + 3));

        let target_before = world.live_lots_for_block(district, target_block, anchor);
        let far_before = world.live_lots_for_block(district, far_block, anchor);

        let evicted = world.invalidate_lot_caches_in_world_bounds(room.entrance, room.entrance);
        assert!(evicted >= 1);

        let target_after = world.live_lots_for_block(district, target_block, anchor);
        let far_after = world.live_lots_for_block(district, far_block, anchor);
        assert!(!Arc::ptr_eq(&target_before, &target_after));
        assert_eq!(*target_before, *target_after);
        assert!(Arc::ptr_eq(&far_before, &far_after));

        // Bit-exact surgical-vs-full lot-cache parity across seeds 42, 573114, 99173 for both
        // `v215` (`REGION_GENERATOR_VERSION`) and `v300` (`PCG_V2`): every world built with
        // surgical invalidation must match a full `clear_lot_caches()` recomputation bit-for-bit,
        // including all three archived v215 digests from 3507caf5. The Wave 5
        // washroom refit changes the plan counts only in later epochs.
        for (seed, archived) in [
            (42, 0xe84a_0035_57f1_031c),
            (573_114, 0x186d_dbed_5efa_da44),
            (99_173, 0x0fc5_f4f2_ef89_eb41),
        ] {
            let w215 = RegionalWorld::new(seed).expect("v215");
            assert_eq!(w215.version(), REGION_GENERATOR_VERSION);
            let h215_surgical = canonical_lot_pipeline_digest64(&w215);
            w215.clear_lot_caches();
            let h215_cleared = canonical_lot_pipeline_digest64(&w215);
            assert_eq!(
                h215_surgical, h215_cleared,
                "seed {seed} v215 surgical lot-cache parity drifted vs full cache clear: surgical=0x{h215_surgical:016x}, cleared=0x{h215_cleared:016x}"
            );
            assert_eq!(
                h215_surgical, archived,
                "seed {seed} v215 lot-cache digest drifted: got 0x{h215_surgical:016x}, expected 0x{archived:016x}"
            );

            let w300 = RegionalWorld::new_v2(seed).expect("v300");
            assert_eq!(w300.version(), PCG_V2_REGION_GENERATOR_VERSION);
            let h300_surgical = canonical_lot_pipeline_digest64(&w300);
            w300.clear_lot_caches();
            let h300_cleared = canonical_lot_pipeline_digest64(&w300);
            assert_eq!(
                h300_surgical, h300_cleared,
                "seed {seed} v300 surgical lot-cache parity drifted vs full cache clear: surgical=0x{h300_surgical:016x}, cleared=0x{h300_cleared:016x}"
            );
            assert_ne!(
                h215_surgical, h300_surgical,
                "seed {seed}: v215 and v300 digests must remain distinct"
            );
        }
    }
}
