//! Streaming, exploration, and sparse state for a procedurally generated world.
#![allow(deprecated)]

pub mod acoustics_3d;
pub mod acoustics_simd;
pub use acoustics_3d::{
    AcousticAudioFrame, ApertureLink, CoupledApertureReverbBus, CoupledReverbRender,
    CoupledRoomSpec, HRTF_PINNA_ELEVATION_RANGE_DEG, HRTF_PINNA_NOTCH_RANGE_HZ,
    HrtfPinnaElevationFilter, HrtfPinnaRender, MAX_COUPLED_ROOMS, MultiRoomApertureGraph,
    MultiRoomCoupledReverbBus, MultiRoomCoupledSolution, RoomCouplingContribution,
    SpscAcousticFrameQueue, apply_hrtf_elevation_pinna_notch_48k,
    elevation_deg_from_vertical_offset, measure_pinna_notch_hz_by_band_energy,
    pinna_notch_center_hz,
};
pub use acoustics_3d::{
    COCKTAIL_MAX_GAIN_STEP_CEILING, COCKTAIL_PARTY_DUCKING_DB, CocktailPartyMixClip,
    CocktailPartyVoiceMixer, CocktailSpeakerInput, DOPPLER_MIN_APPROACH_RECEDE_RATIO,
    DopplerPassbyParams, DopplerVehicleKind, DopplerVehiclePassbyClip,
    synthesize_doppler_vehicle_passby_48k,
};
pub mod dining_v53;
pub use dining_v53::{
    DINING_MIN_THIGH_TO_APRON_CLEARANCE_M, DINING_MIN_UTENSIL_TO_CHIN_CLEARANCE_M,
    DINING_MIN_WRIST_TO_TABLE_CLEARANCE_M, DinerSeatInput, DiningChoreographyFrame,
    DiningCourseStage, DiningServiceLedger, DiningServicePhase, DiningVenueKind, SeatedDinerPose,
    SeatedDiningServiceReport, SeatedMultiCourseDiningSession, UtensilGripKind,
    evaluate_savoring_facs_24,
};
pub mod hidpi_layout_v53;
pub use hidpi_layout_v53::{
    HiDpiPanelLayout, evaluate_multi_aspect_hidpi_layout, multi_aspect_hidpi_layout_matrix,
};
pub mod intertown_v53;
pub use intertown_v53::{
    EmbargoCause, EmbargoSettlementOutcome, EmbargoStatus, InterTownDiplomacyUtterance,
    InterTownEconomy28DayTelemetry, InterTownTradeTreaty, InterTownTradeTreatyKind,
    RivalGuildEmbargoState, compose_intertown_diplomacy_utterance,
    simulate_28day_intertown_treaties_and_embargoes,
};
pub mod pso_soak_v53;
pub use pso_soak_v53::{
    LONG_HAUL_MIN_TICKS, LongHaulSessionSoakReport, PsoDriverCacheKey, PsoDriverManifest,
    PsoInvalidationOutcome, PsoManifestValidation,
    simulate_driver_update_pso_invalidation_sequence, simulate_long_haul_session_soak,
    validate_or_invalidate_driver_pso_manifest,
};
pub mod actions;
pub use actions::{
    ActorAction, ActorCustody, DriveStepResult, DrivenVehicleState, PhysicalImplementSwingOutcome,
    PhysicalImplementSwingRequest, PhysicalSwingOpponentInput, VehicleBoardAction,
    item_to_physical_implement, physical_implement_to_assemblage_item,
};
pub mod interaction_fx;
pub use interaction_fx::{
    INTERACTION_FX_RING_CAPACITY, InteractionFxRing, InteractionVerb, SkuInteractionEvent,
};
pub use site_cast_sim::{NON_GRID_ROAD_SURFACE_OFFSET_M, NON_GRID_SIDEWALK_SURFACE_OFFSET_M};
pub mod agents;
pub mod ai;
pub use ai::social_acting::{
    MicroActingDirective, SlmMicroActAdapter, SocialActingInput, blend_lipsync_into_directive,
    blend_viseme_timeline, compose_civic_crisis_or_freight_utterance,
    compose_coop_guild_or_election_utterance, evaluate_dialogue_lipsync_facs_24,
    evaluate_facs_micro_wrinkle_zones_4, evaluate_social_micro_acting,
};
mod airport;
mod airport_coach_service;
mod airport_link;
pub mod alpine_pilgrimage;
pub mod animation_critic;
pub mod anthropological_critic;
pub mod autonomous_life;
pub mod axiomatic_ontology;
pub mod farcamp_wave;
pub use farcamp_wave::{
    BorderMigrationFlux, DEFAULT_FAUNA_GROWTH_RATE_PER_SEC, DEFAULT_FLOW_RELAX_RATE_PER_SEC,
    DEFAULT_FORAGE_GROWTH_RATE_PER_SEC, DEFAULT_SCAR_DECAY_RATE_PER_SEC, FARCAMP_DEFAULT_GRID_DIM,
    FARCAMP_NON_CITIZEN_ONLY, FARCAMP_SPECIES_SLOTS, FARCAMP_WAVE_MAGIC,
    FARCAMP_WAVE_SCHEMA_VERSION, FarcampWaveField, MAX_POISSON_EVENTS_PER_STEP,
    UnfoldedWildernessChunk, WaveAccountingDelta, WaveAccountingTotals, WaveCellSummary,
    WaveEcologicalEventKind, WaveScheduledEvent, WildernessChunkSnapshot,
    closed_form_exponential_decay, closed_form_flow_relaxation, closed_form_verhulst,
    next_poisson_event_dt, species_biomass_kg, species_slot_index,
};
pub mod tensor_network;
pub mod ttn_simd;
pub use tensor_network::{
    CHRISTALLER_DEFAULT_NODES, CHRISTALLER_DEFAULT_REGIONAL_HUBS,
    CHRISTALLER_LOG_COUPLING_TEMPLATE, ChristallerTtn, ECOLOGICAL_ARRIVAL_RATE_MULTIPLIERS,
    ECOLOGICAL_REGIME_COUNT, EcologicalRegime, HybridRingTtn, RING_TRADE_LOG_COUPLING_TEMPLATE,
    TTN_MAGIC, TTN_MAX_MEMORY_BUDGET_BYTES, TTN_SCHEMA_VERSION, TtnCollapseStats, TtnEdgeCoupling,
    TtnNodeId, TtnObservationEvidence, TtnPosteriorSummary,
};
pub mod pseudo_survey;
pub use pseudo_survey::{
    CentralPlaceNode, ClimateBiome, CoicopSpendSlice, CommuteMode, CommuteOdFlow,
    DemographicsSummary, FacilityFamily, FacilityQuotaSpec, FacilityRealizationComparison,
    HistoricSchool, IcatusDivisionSlice, IcatusTimeBudget, IsicWorkforceSlice,
    LeontiefSupplyBalance, OntologicalSampleAudit, OntologicalSurveySynthesizer,
    PSEUDO_SURVEY_MAGIC, PSEUDO_SURVEY_SCHEMA_VERSION, ParameterTuningRecommendation,
    PseudoSurveyDataset, PseudoSurveyParams, RealizationBalanceStatus, RealizedDemographicCounts,
    RegionalDemographicQuotaVerification, SURVEY_GRID_DIM, SURVEY_ISIC_SECTIONS,
    SettlementSurveyPriors, SocioEconomicProfile, SurveyGridField, SurveyMacroCell,
    SurveyRealizationReport, SurveyTransect, WcoHsCommodityFlow, evaluate_survey_vs_realized_pcg,
    settlement_survey_priors, settlement_survey_priors_with_dataset,
    verify_regional_demographic_quotas,
};
pub mod policy_simd;
pub use policy_simd::{
    PolicySimdTier, detected_policy_simd_tier, eval_bilinear_policy_one_scalar,
    eval_bilinear_policy_scalar, eval_bilinear_policy_soa, eval_bilinear_policy_with_tier,
    policy_simd_isa,
};
pub mod survival_lisp;
pub use axiomatic_ontology::{
    BuildingProgramGraph, CausalFailureCode, CausalPlanFailureReceipt, DomainKnowledgeAuditReport,
    MIN_CORRIDOR_CLEAR_WIDTH_M, MIN_DOORWAY_CLEAR_WIDTH_M, RoomNodeSpec, RoomPassageEdge,
    audit_commonsense_decision, audit_program_adjacencies,
};
pub use survival_lisp::{
    ALLOWED_BUILDING_FAMILIES, ALLOWED_COMMONSENSE_TRIGGERS, ALLOWED_TOP_FORMS,
    CANONICAL_LINDEN_DISTRICT_SLISP, COMMONSENSE_UTILITY_BIAS_RANGE, CommonSenseActionBias,
    CommonSenseContext, CommonSenseEvaluation, CommonSenseRule, CommonSenseTriggerKind,
    CompiledPolicy, CompiledSlispBundle, CompiledWorldBundle, ConservationTransferSpec,
    CourtyardBayWing, DistrictSpec, MAX_COMMONSENSE_ACTION_BIASES, MAX_COMMONSENSE_ACTIVE_RULES,
    MAX_SLISP_INLINE_TAG_BYTES, MAX_SLISP_MACRO_DEPTH, MAX_SLISP_MACRO_EXPANSIONS,
    MAX_SLISP_NESTING_DEPTH, MAX_SLISP_SOURCE_BYTES, POLICY_VM_MAX_REGS,
    PROGRAM_ADJACENCY_DIST_RANGE_M, PbrMaterialSpec, PolicyExecPath, PolicyExpr, PolicyOp,
    PolicyVar, ProgramAdjacencyRule, SExpr, SLISP_MAGIC, SLISP_SCHEMA_VERSION, SlispError,
    SlispInlineTag, SurveyQuotaOverride, TransferLeg, TtnCouplingSpec, TtnCouplingTopology,
    TtnRegimePriorSpec, compile_canonical_linden_bundle, compile_survival_lisp,
    extract_bilinear_poly, parse_slisp_sexprs,
};
pub mod xar_contracts;
pub use xar_contracts::{
    ContractAuditReport, ContractKind, ContractViolation, XAR_BASE_CAP, XAR_BASE_SHIFT,
    XAR_SLAB_SLOTS, Xar, XarIter, XarIterMut, checked_budget_sum_u64, checked_conservation_balance,
    checked_partition_sum, verify_ensures, verify_finite_range, verify_requires,
    wrapping_hash_combine64, wrapping_hash_mix64, wrapping_mod_add_u8,
};
pub mod biomech_v12;
pub use biomech_v12::{
    PhysicalImplementKind, PhysicalImplementSpec, ToolSwingKinematics, ToolSwingStepReport,
    clamp_pd_joint_torque, step_inertia_bounded_tool_swing,
};
pub mod city_planner_critic;
pub mod frontier_critic_engine;
pub use airport::{AirportAction, AirportContactKind, AirportTrip, AirportTripPhase};
pub use airport_coach_service::AirportCoachRide;
pub use airport_link::{AirportLinkRide, AirportLinkTraveler, AirportLinkTravelerActivity};
mod ferry;
pub use ferry::{FerryAction, FerryPose, FerryRide};
mod surface_rail;
pub use surface_rail::{SurfaceRailAction, SurfaceRailPose, SurfaceRailRide};
mod clinical_sound;
pub mod clock;
pub mod commonsense;
pub mod community;
pub mod compat_math;
pub mod completion_metrics;
mod habitat_cover;
mod hall_discovery;
pub mod home_activity;
pub mod hospital_lift;
mod hotel_escalator;
pub use hotel_escalator::EscalatorRide;
pub mod hotel_reception;
mod hotel_sound;
mod mill_sound;
pub mod needs;
pub mod needs_simd;
pub use needs_simd::NeedsSoaBatch;
mod outdoor_visit;
pub use outdoor_visit::OutdoorSite;
mod player_bed;
pub use player_bed::BedRest;
pub mod radio;
pub mod routines;
pub use routines::{
    InspectedAgentLiveSnapshot, PlayerFixtureActionKind, PlayerFixtureActionOutcome,
    PlayerUsableFixture, work_role_code,
};
mod shop_sound;
pub use shop_sound::ShopSoundFields;
pub mod bank;
pub mod biopic_odyssey;
pub mod character_depth;
pub mod cinema;
pub mod city_block_slice;
pub mod construction;
pub mod corrugated;
pub mod county_shards;
pub use county_shards::{
    CompactShardResidentProfile, CountyAgentShard, CountyParallelTickStats, CountyShardId,
    CountyShardedAgentStore, CountyShardsSnapshot, CountyStepAndSaveMetrics,
    DEFAULT_COUNTY_SHARD_COUNT, DEFAULT_SOAK_RESIDENTS, MAX_COHORT_BYTES_PER_RESIDENT,
    ResidentMigrationReceipt, SHARDED_MANIFEST_MAGIC, ShardManifestEntry,
    ShardedMerkleIntegrityReport, ShardedSlsave01Bundle, ShardedSlsave01Manifest,
    verify_sharded_merkle_integrity,
};
pub mod coupled_life_cohort;
pub mod crowd_evac_3d;
pub mod desiring_machine;
pub mod dialogue;
pub mod economy;
pub use economy::WorldSupplySnapshot;
pub mod empirical_calibration;
pub mod fauna;
pub mod gameplay_loop;
pub mod gastronomy;
pub mod households;
pub mod houseplants;
pub mod inhabitants;
pub mod laundry;
pub mod library_print;
pub mod lifetime_track;
pub mod memory;
pub mod names;
pub mod nav;
pub mod oilseed;
pub mod ontology;
pub mod ownership;
pub mod perception;
pub mod physics_kinetics;
pub use physics_kinetics::{
    ContinuumCell, ContinuumTileClass, GranularContactStamp, GranularMedium, GranularStampReport,
    RING1_CONTINUUM_GRID_N, RING1_CONTINUUM_PITCH_M, RING1_HIGH_RES_GRID_N, RING1_HIGH_RES_PITCH_M,
    RING1_WINDOW_SPAN_M, ToroidalContinuumField, VRCS_TILE_SIZE, VrcsStepStats,
    continuum_healing_alpha,
};
pub mod postal;
pub mod pottery;
pub mod preserves_market;
pub mod relations;
pub mod resident_dna;
pub use resident_dna::{
    CompiledFullGarmentPattern, CompiledHairLockGuides, FitTriptychPose, FitTriptychView,
    GarmentSewingPatternSpec, HairLockGuideSpec, SomatotypeFitTriptychReport,
    compile_full_garment_pattern, compile_hair_lock_guides,
    evaluate_somatotype_fit_triptych_critic,
};
mod save;
mod save_binary;
mod town_actions;
pub use save_binary::{BINARY_SAVE_MAGIC, LazyChunkBlock, MAX_BINARY_SAVE_BYTES};
pub mod site_cast_sim;
pub use site_cast_sim::{
    GROUP_CIRCLE_MIN_TORSO_CLEARANCE_M, GroupActorInput, GroupActorPoseState, GroupCircleKind,
    GroupSocialCircle, GroupSocialCircleFrame, evaluate_sandbox_seasonal_crops,
    query_sandbox_barn_vertical_traversal, resolve_sandbox_barn_floor_y,
};
mod site_visit;
pub mod stock;
mod storey;
mod stretcher;
pub use stretcher::{StretcherMove, StretcherPose};
pub mod sku_custody_v52;
pub mod subway_lift;
pub mod subway_transfer;
pub use sku_custody_v52::{
    CustodyAxiomError, CustodyConsumptionReceipt, CustodyCycleAuditReport, CustodyNodeKey,
    CustodyTransferReceipt, FourTierSkuCustodyLedger, SkuCustodySnapshot,
};
pub mod supply_network;
pub mod television;
pub mod tiers;
pub use tiers::Crowd4000FastPath;
pub mod trajectory_observatory;
mod transit;
pub use transit::{BusAction, BusCommuter, BusCommuterActivity, BusPose, BusRide};
mod rail;
pub mod urban_demographics;
pub mod utilities_sim;
pub use rail::{TrainAction, TrainPose, TrainRide};
mod walkability;
mod works_sound;
pub use walkability::MAX_WALKABLE_GRADE_CM;
mod weather;
pub use weather::{
    DAYS_PER_YEAR, PrecipitationState, Season, TICKS_PER_WEATHER_DAY, WeatherKind, WeatherState,
};
mod world_time;
pub use world_time::{MAX_INTERACTIVE_TICKS, WORLD_TICK};
#[cfg(test)]
mod m3_tests;
#[cfg(test)]
mod p0_tests;
#[cfg(test)]
mod tests;
pub mod zeroclip_v14;
pub use zeroclip_v14::{
    HeldPropClothCapsule, HeldPropContactKind, ImplementContactKind, ImplementContactResolution,
    ImplementSwingCommand, OGC_HELD_PROP_MAX_SOLVE_MS, OGC_HELD_PROP_MIN_CLEARANCE_M,
    OgcHeldPropContactReport, PhysicalImplementRigState, PhysicalToolAndMeleeSolver,
    SweptImplementMotion, SymmetricMeleeExchangeReport, resolve_swept_implement_contact,
    solve_ogc_cloth_held_prop_contact,
};

pub use save::{SAVE_SCHEMA_VERSION, SaveError};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use worldgen::{
    BuildingKind, BuildingPlan, CHUNK_SIZE, Chunk, ChunkCoord, CivicSite, Feature, FringeSite,
    GENERATOR_VERSION, IndustrialSite, Point, PublicCourt, Terrain, Tile, WorldGen,
    region::{REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, RegionAtlas},
    regional::{
        AttachedBay, COMPACT_ATTACHED_REGION_GENERATOR_VERSION, EmploymentEstate, EstateTile,
        PCG_V2_REGION_GENERATOR_VERSION, REGION_GENERATOR_VERSION, RegionalJourney, RegionalWorld,
        SettlementTract, ShopAccess, SurveyRoute, TractTile, UrbanDistrict,
    },
    storeys::{BuildingStoreys, FloorEdge, FloorEdgeKind, StoreyPosition},
};
pub use worldgen::{
    LandmarkId, LandmarkKind, RegionalLandmark, RegionalLandmarkCatalog, WORLD_LIMIT,
};

pub const STREAM_RADIUS: i32 = 2;
/// Hysteresis retention radius: already-loaded chunks stay resident until they exit
/// `UNLOAD_RADIUS`, while new chunks only load inside `STREAM_RADIUS` (+ forward lead).
pub const UNLOAD_RADIUS: i32 = STREAM_RADIUS + 1;
pub const MAX_RESIDENT_CHUNKS: usize = ((2 * STREAM_RADIUS + 1) * (2 * STREAM_RADIUS + 1)) as usize;
pub const MAX_RETAINED_CHUNKS: usize = ((2 * UNLOAD_RADIUS + 1) * (2 * UNLOAD_RADIUS + 1)) as usize;
pub const MAX_DRIVE_CHUNKS: usize = MAX_RESIDENT_CHUNKS + 6;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct StreamDelta {
    /// Newly generated chunks, in load priority order.
    pub loaded: Vec<ChunkCoord>,
    /// Evicted chunks, in coordinate order.
    pub removals: Vec<ChunkCoord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionResult {
    DoorOpened,
    DoorClosed,
    DoorOccupied,
    DoorLocked,
    HotelCheckIn(hotel_reception::CheckIn),
    SupplyCollected,
    EmptyCache,
    RelayActivated,
    NeedsSupply,
    AlreadyActive,
    NoFeature,
    OutOfReach,
}

/// Errors returned by [`Sandbox::set_active_protagonist`] when switching live control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtagonistSwitchError {
    TargetNotAlive,
    AlreadyActive,
}

pub type StretcherId = Point;
pub type LiftRider = Point;
pub type BusRider = BusRide;
pub type AirportLinkRider = AirportLinkRide;
pub type AirportCoachRider = AirportCoachRide;
pub type VehicleId = u32;

/// Canonical 7-vehicle cutaway targets for `R3` interior visibility and `--visit <vehicle>-cutaway`.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum VehicleCutawayKind {
    Bus,
    SurfaceRail,
    Subway,
    Airplane,
    Car,
    Rv,
    Ferry,
}

impl VehicleCutawayKind {
    pub const ALL: [Self; 7] = [
        Self::Bus,
        Self::SurfaceRail,
        Self::Subway,
        Self::Airplane,
        Self::Car,
        Self::Rv,
        Self::Ferry,
    ];

    pub const fn to_vehicle_mode(self) -> actions::VehicleMode {
        match self {
            Self::Bus => actions::VehicleMode::Bus,
            Self::SurfaceRail => actions::VehicleMode::SurfaceRail,
            Self::Subway => actions::VehicleMode::Subway,
            Self::Airplane => actions::VehicleMode::Airplane,
            Self::Car => actions::VehicleMode::Car,
            Self::Rv => actions::VehicleMode::Rv,
            Self::Ferry => actions::VehicleMode::Ferry,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PlayerActivity {
    #[default]
    Free,
    BedRest(BedRest),
    HomeActivity(home_activity::HomeActivityUse),
    CarryingStretcher(StretcherId),
    HospitalLift(LiftRider),
    SubwayLift(LiftRider),
    Escalator(EscalatorRide),
    Bus(BusRider),
    Train(TrainRide),
    SurfaceRail(SurfaceRailRide),
    Ferry(FerryRide),
    AirportLink(AirportLinkRider),
    AirportCoach(AirportCoachRider),
    Flying,
    DrivingVehicle(VehicleId),
}

impl PlayerActivity {
    pub fn is_free(self) -> bool {
        matches!(self, Self::Free)
    }

    pub fn can_step(self) -> bool {
        matches!(
            self,
            Self::Free | Self::BedRest(_) | Self::HomeActivity(_) | Self::CarryingStretcher(_)
        )
    }

    pub fn can_interact_with_world(self) -> bool {
        matches!(self, Self::Free | Self::CarryingStretcher(_))
    }

    pub const fn driving_vehicle(self) -> Option<VehicleId> {
        match self {
            Self::DrivingVehicle(id) => Some(id),
            _ => None,
        }
    }
}

/// Lock-free, `Send + Sync` O(1) strictly monotonic scenery revision tracker.
#[derive(Debug)]
struct SceneryRevTracker {
    last_fp: AtomicU64,
    rev: AtomicU64,
}

impl Default for SceneryRevTracker {
    fn default() -> Self {
        Self {
            last_fp: AtomicU64::new(0),
            rev: AtomicU64::new(1),
        }
    }
}

impl Clone for SceneryRevTracker {
    fn clone(&self) -> Self {
        Self {
            last_fp: AtomicU64::new(self.last_fp.load(Ordering::Relaxed)),
            rev: AtomicU64::new(self.rev.load(Ordering::Relaxed)),
        }
    }
}

#[inline]
const fn mix_rev_word(mut acc: u64, word: u64) -> u64 {
    acc ^= word.wrapping_add(0x9e37_79b9_7f4a_7c15);
    acc = (acc ^ (acc >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    acc = (acc ^ (acc >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    acc ^ (acc >> 31)
}

type NonGridNavChunkData = (
    Vec<worldgen::regional::nav_topology::CrosswalkZone2D>,
    Vec<worldgen::regional::nav_topology::StaticObstacle2D>,
);

pub struct Sandbox {
    generator: std::sync::Arc<WorldSource>,
    pub(crate) active_protagonist_id: agents::AgentId,
    player: Point,
    player_level: i8,
    activity: PlayerActivity,
    stretchers: stretcher::Stretchers,
    hospital_lifts: BTreeMap<Point, hospital_lift::LiftState>,
    subway_lifts: BTreeMap<Point, hospital_lift::LiftState>,
    transit: transit::Transit,
    airport_trip: Option<AirportTrip>,
    airport_link: airport_link::AirportLinkService,
    airport_coach_service: airport_coach_service::AirportCoachService,
    postal: postal::PostalState,
    laundry: laundry::LaundryState,
    library_print: library_print::LibraryPrintState,
    desk_documents: BTreeMap<StoreyPosition, home_activity::DeskDocument>,
    interior: Option<storey::Interior>,
    active_non_grid: Option<(
        worldgen::regional::NonGridBuilding,
        worldgen::regional::NonGridInteriorFixtures,
    )>,
    resident: BTreeMap<ChunkCoord, Chunk>,
    opened_doors: BTreeSet<Point>,
    opened_storey_doors: BTreeSet<StoreyPosition>,
    changed_door_locks: BTreeSet<StoreyPosition>,
    hotel_stays: BTreeMap<Point, StoreyPosition>,
    closed_curtains: BTreeSet<StoreyPosition>,
    televisions: BTreeMap<StoreyPosition, television::TelevisionState>,
    radios: BTreeMap<StoreyPosition, radio::RadioState>,
    clock_start_minute: u16,
    clock_time_scale: clock::TimeScale,
    seen_hall_rooms: BTreeMap<StoreyPosition, u32>,
    current_hall_sight: Option<(StoreyPosition, u32)>,
    emptied_caches: BTreeSet<Point>,
    relay_active: bool,
    stock: stock::Stock,
    plants: houseplants::PlantLedger,
    life: inhabitants::LifeState,
    weather: weather::WeatherTracker,
    tick_phase: world_time::TickPhase,
    pub agents: agents::AgentStore,
    pub nav_grid: nav::NavGrid,
    pub parking: nav::ParkingLedger,
    pub tiers: tiers::TierSim,
    pub(crate) npc_custody: actions::NpcSubsystemCustody,
    pub(crate) actor_custody: actions::ActorCustody,
    pub(crate) interaction_fx: interaction_fx::InteractionFxRing,
    pub(crate) protagonist_manual_vel: Option<[f32; 2]>,
    pub(crate) ai_state: ai::AiWorldState,
    pub(crate) routines: routines::RoutineWorldState,
    pub(crate) perception: perception::PerceptionState,
    pub(crate) households: households::HouseholdLedger,
    pub(crate) social: relations::SocialLedger,
    pub community: community::CommunityLedger,
    pub(crate) economy: economy::EconomyState,
    pub(crate) utilities_sim: utilities_sim::UtilitiesSimState,
    pub(crate) ownership: ownership::OwnershipState,
    pub(crate) fauna: fauna::FaunaState,
    pub(crate) pasture_yields: BTreeMap<Point, stock::PastureYieldTotals>,
    pub(crate) interior_lru: nav::BoundedLru<Point, storey::Interior>,
    non_grid_nav_cache:
        parking_lot::Mutex<nav::BoundedLru<ChunkCoord, std::sync::Arc<NonGridNavChunkData>>>,
    pub(crate) lazy_chunks: rustc_hash::FxHashMap<(i32, i32), save_binary::LazyChunkBlock>,
    // Transient restore diagnostics. Cold blocks can only be removed from a running world.
    pub(crate) rejected_lazy_chunks: BTreeSet<(i32, i32)>,
    last_lazy_focus: Option<Point>,
    pub(crate) inspect_vehicle_cutaway: Option<VehicleCutawayKind>,
    /// Legacy grid building ID pinned for the life of a `--non-grid-towns` session when the player
    /// enters indoors (`from_region_at` / `enter_generated_site`). Always `None` on versions with
    /// `non_grid_towns == false`.
    pub(crate) pinned_legacy_building: Option<Point>,
    pub(crate) ontology: ontology::OntologyState,
    pub(crate) gameplay_loop: gameplay_loop::GameplayLoopState,
    pub(crate) sku_custody: Option<sku_custody_v52::FourTierSkuCustodyLedger>,
    pub(crate) dining_ledger: dining_v53::DiningServiceLedger,
    pub(crate) county_shards: Option<county_shards::CountyShardedAgentStore>,
    pub(crate) farcamp_wave: Option<farcamp_wave::FarcampWaveField>,
    pub(crate) last_farcamp_pulse_tick: u64,
    pub(crate) survey_priors: Option<pseudo_survey::SettlementSurveyPriors>,
    pub(crate) survey_quota_verification:
        Option<pseudo_survey::RegionalDemographicQuotaVerification>,
    scenery_edit_seq: u64,
    scenery_rev: SceneryRevTracker,
    stepping_living_world: bool,
    living_budget_accum: u64,
}

pub enum WorldSource {
    Expedition(WorldGen),
    Region(Box<RegionalWorld>),
}

impl WorldSource {
    pub fn seed(&self) -> u64 {
        match self {
            Self::Expedition(world) => world.seed(),
            Self::Region(world) => world.seed(),
        }
    }

    pub fn spawn(&self) -> Point {
        match self {
            Self::Expedition(world) => world.spawn(),
            Self::Region(world) => world.spawn(),
        }
    }

    pub fn first_outpost(&self) -> Point {
        match self {
            Self::Expedition(world) => world.first_outpost(),
            Self::Region(world) => world.first_outpost(),
        }
    }

    pub fn supply(&self) -> Point {
        match self {
            Self::Expedition(world) => world.supply(),
            Self::Region(world) => world.supply(),
        }
    }

    pub fn relay(&self) -> Point {
        match self {
            Self::Expedition(world) => world.relay(),
            Self::Region(world) => world.relay(),
        }
    }

    pub fn tile(&self, point: Point) -> Tile {
        match self {
            Self::Expedition(world) => world.tile(point),
            Self::Region(world) => world.tile(point),
        }
    }

    pub fn chunk(&self, coord: ChunkCoord) -> Chunk {
        match self {
            Self::Expedition(world) => world.chunk(coord),
            Self::Region(world) => world.chunk(coord),
        }
    }

    pub fn building_id_at(&self, point: Point) -> Option<Point> {
        match self {
            Self::Expedition(world) => world.building_id_at(point),
            Self::Region(world) => world.building_id_at(point),
        }
    }

    pub fn buildings_in_chunk(&self, coord: ChunkCoord) -> Vec<BuildingPlan> {
        match self {
            Self::Expedition(world) => world.buildings_in_chunk(coord),
            Self::Region(world) => world.buildings_in_chunk(coord),
        }
    }

    fn contains_chunk(&self, origin: Point) -> bool {
        match self {
            Self::Expedition(_) => intersects_world(origin),
            Self::Region(_) => {
                origin.x < REGION_MIN_X + REGION_WIDTH
                    && origin.y < REGION_MIN_Y + REGION_HEIGHT
                    && origin.x + CHUNK_SIZE > REGION_MIN_X
                    && origin.y + CHUNK_SIZE > REGION_MIN_Y
            }
        }
    }
}

fn forward_to_facing(forward: [i32; 2]) -> u8 {
    match forward {
        [0, -1] => 0,
        [1, 0] => 1,
        [0, 1] => 2,
        [-1, 0] => 3,
        _ => 0,
    }
}

impl Sandbox {
    pub fn new(seed: u64) -> Self {
        Self::from_source(WorldSource::Expedition(WorldGen::new(seed)))
    }

    pub fn new_region(seed: u64) -> Option<Self> {
        Some(Self::from_source(WorldSource::Region(Box::new(
            RegionalWorld::load_or_build_cached(seed, REGION_GENERATOR_VERSION)?,
        ))))
    }

    /// Start a PCG v2 (`v300`) regional world with continuous DEM, county bridges, and climate.
    pub fn new_region_v2(seed: u64) -> Option<Self> {
        Some(Self::from_source(WorldSource::Region(Box::new(
            RegionalWorld::load_or_build_cached(seed, PCG_V2_REGION_GENERATOR_VERSION)?,
        ))))
    }

    pub(crate) fn new_region_version(seed: u64, version: u32) -> Option<Self> {
        Some(Self::from_source(WorldSource::Region(Box::new(
            RegionalWorld::load_or_build_cached(seed, version)?,
        ))))
    }

    pub fn new_region_with_features(
        seed: u64,
        version: u32,
        features: worldgen::regional::WorldFeatures,
    ) -> Option<Self> {
        Some(Self::from_source(WorldSource::Region(Box::new(
            RegionalWorld::load_or_build_cached_features(seed, version, features)?,
        ))))
    }

    /// Cheap shared handle to the immutable regional/expedition world source for background & LOD builders.
    pub fn shared_worldgen(&self) -> std::sync::Arc<WorldSource> {
        std::sync::Arc::clone(&self.generator)
    }

    #[inline]
    pub(crate) fn bump_scenery_revision(&mut self) {
        self.scenery_edit_seq = self.scenery_edit_seq.saturating_add(1);
    }

    fn compute_scenery_fingerprint(&self) -> u64 {
        let mut h = 0x5343_454e_4552_5901u64;
        h = mix_rev_word(h, self.scenery_edit_seq);
        // Dynamic door swing state (`opened_doors`, `opened_storey_doors`) is intentionally
        // decoupled from chunk-geometry `scenery_revision` so NPC/player door toggles update
        // `nav_grid` epoch & live door animation without invalidating full-chunk `scenery_snapshot()`.
        h = mix_rev_word(h, self.changed_door_locks.len() as u64);
        h = mix_rev_word(h, self.closed_curtains.len() as u64);
        h = mix_rev_word(h, self.emptied_caches.len() as u64);
        h = mix_rev_word(h, u64::from(self.relay_active));
        h = mix_rev_word(h, self.stock.revision);
        h = mix_rev_word(h, self.stock.changes.len() as u64);
        h = mix_rev_word(h, self.stock.recipe as u64);
        let sku_word = self.sku_custody.as_ref().map_or(0u64, |s| {
            1u64 ^ s.total_seeded_units().wrapping_mul(3)
                ^ s.axiom_events_verified.wrapping_mul(7)
                ^ s.total_consumed_units().wrapping_mul(13)
        });
        h = mix_rev_word(h, sku_word);
        h = mix_rev_word(h, u64::from(self.weather.season_day));
        h = mix_rev_word(
            h,
            self.weather.override_kind.map_or(0u64, |k| (k as u64) + 1),
        );
        h = mix_rev_word(h, u64::from(self.world_clock().day_of_year));
        h = mix_rev_word(h, self.inhabitant_tick() / weather::TICKS_PER_WEATHER_STEP);
        h = mix_rev_word(
            h,
            self.pinned_legacy_building.map_or(0u64, |p| {
                ((u64::from(p.x as u32) << 32) | u64::from(p.y as u32)) ^ 1
            }),
        );
        h | 1
    }

    /// Monotonic O(1) scenery revision incremented on structural/static geometry edits
    /// (locks, curtains, caches, relay, geometry-visible display stock, SKU custody, pinned
    /// legacy building, or weather/seasonal regime change), decoupled from dynamic door swings.
    pub fn scenery_revision(&self) -> u64 {
        let fp = self.compute_scenery_fingerprint();
        let prev = self.scenery_rev.last_fp.load(Ordering::Relaxed);
        if fp == prev {
            return self.scenery_rev.rev.load(Ordering::Relaxed);
        }
        if prev == 0 {
            let _ = self.scenery_rev.last_fp.compare_exchange(
                0,
                fp,
                Ordering::AcqRel,
                Ordering::Relaxed,
            );
            return self.scenery_rev.rev.load(Ordering::Relaxed);
        }
        if self
            .scenery_rev
            .last_fp
            .compare_exchange(prev, fp, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            self.scenery_rev.rev.fetch_add(1, Ordering::AcqRel) + 1
        } else {
            self.scenery_rev.rev.load(Ordering::Relaxed)
        }
    }

    /// View for background terrain and building geometry. Reuse the immutable
    /// generator, including its atlas, caches and world options. Copy only the
    /// edits visible to the geometry builders (including live weather, seasonal clock,
    /// and shelf/fixture display stock), never agents, accounts or tasks.
    /// Edits after this snapshot must be drawn from the authoritative world.
    pub fn scenery_snapshot(&self) -> std::sync::Arc<Self> {
        let cur_rev = self.scenery_revision();
        let cur_fp = self.compute_scenery_fingerprint();
        let mut view = Self::from_shared_source(self.shared_worldgen());
        view.active_protagonist_id = self.active_protagonist_id;
        view.player = self.player;
        view.player_level = self.player_level;
        view.pinned_legacy_building = self.pinned_legacy_building;
        view.opened_doors.clone_from(&self.opened_doors);
        view.opened_storey_doors
            .clone_from(&self.opened_storey_doors);
        view.changed_door_locks.clone_from(&self.changed_door_locks);
        view.closed_curtains.clone_from(&self.closed_curtains);
        view.emptied_caches.clone_from(&self.emptied_caches);
        view.relay_active = self.relay_active;
        view.weather = self.weather;
        view.clock_start_minute = self.clock_start_minute;
        view.clock_time_scale = self.clock_time_scale;
        view.tick_phase = self.tick_phase;
        view.life.elapse_outdoors(self.inhabitant_tick());
        view.stock.recipe = self.stock.recipe;
        view.stock.revision = self.stock.revision;
        view.stock.changes.clone_from(&self.stock.changes);
        view.stock.pottery.clone_from(&self.stock.pottery);
        view.stock.oilseed.clone_from(&self.stock.oilseed);
        view.stock.construction.clone_from(&self.stock.construction);
        view.stock.corrugated.clone_from(&self.stock.corrugated);
        view.stock.groceries.clone_from(&self.stock.groceries);
        view.sku_custody.clone_from(&self.sku_custody);
        view.scenery_edit_seq = self.scenery_edit_seq;
        view.scenery_rev.last_fp.store(cur_fp, Ordering::Relaxed);
        view.scenery_rev.rev.store(cur_rev, Ordering::Relaxed);
        std::sync::Arc::new(view)
    }

    /// O(1) check: true if an existing background `scenery_snapshot()` still matches this world's
    /// chunk-geometry inputs (worldgen, player chunk/level, pinned legacy building, and monotonic
    /// `scenery_revision`) so async workers can reuse it without per-frame map equality scans.
    pub fn scenery_snapshot_matches(&self, snapshot: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.generator, &snapshot.generator)
            && self.player.chunk() == snapshot.player.chunk()
            && self.player_level == snapshot.player_level
            && self.pinned_legacy_building == snapshot.pinned_legacy_building
            && self.scenery_revision() == snapshot.scenery_revision()
    }

    /// Move loaded base chunks across a matching quick restore without rebuilding them.
    /// Callers retaining any rendered geometry must also match the viewer origin,
    /// active building and presentation mode. Keep the edit comparisons in sync
    /// with `scenery_snapshot`. Live entities and dynamic stock belong to the
    /// new save and are never copied from the branch the player just left.
    pub fn adopt_matching_scenery(&mut self, previous: &mut Self) -> bool {
        if !std::sync::Arc::ptr_eq(&self.generator, &previous.generator)
            || self.player.chunk() != previous.player.chunk()
            || self.player_level != previous.player_level
            || self.pinned_legacy_building != previous.pinned_legacy_building
            || self.weather != previous.weather
            || self.opened_doors != previous.opened_doors
            || self.opened_storey_doors != previous.opened_storey_doors
            || self.changed_door_locks != previous.changed_door_locks
            || self.closed_curtains != previous.closed_curtains
            || self.emptied_caches != previous.emptied_caches
            || self.relay_active != previous.relay_active
            || self.sku_custody != previous.sku_custody
            || !previous.has_resident_chunk(self.player.chunk())
        {
            return false;
        }
        self.resident = std::mem::take(&mut previous.resident);
        true
    }

    pub(crate) fn saved_world_features(&self) -> Option<crate::save::SavedWorldFeatures> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let actual = region.features();
        let default = worldgen::regional::WorldFeatures::for_version(self.generation_version());
        (actual != default).then_some(crate::save::SavedWorldFeatures {
            pcg_v2: actual.pcg_v2,
            venues_v2: actual.venues_v2,
            non_grid_towns: actual.non_grid_towns,
            megaprojects: actual.megaprojects,
            nts_micro: actual.nts_micro,
            urban_planning_v1: actual.urban_planning_v1,
            modular_variants_v1: actual.modular_variants_v1,
            macro_atlas_v2: actual.macro_atlas_v2,
            geology_v3: actual.geology_v3,
        })
    }

    /// Start a regional expedition at a selected walkable ground tile.
    pub fn new_region_at(
        seed: u64,
        select: impl FnOnce(&RegionalWorld) -> Option<Point>,
    ) -> Option<Self> {
        let region = RegionalWorld::load_or_build_cached(seed, REGION_GENERATOR_VERSION)?;
        let point = select(&region)?;
        Self::from_region_at(region, point)
    }

    /// Start on a selected ground tile under a recorded region generator version.
    pub fn new_region_at_version(seed: u64, version: u32, start: Point) -> Option<Self> {
        Self::from_region_at(RegionalWorld::load_or_build_cached(seed, version)?, start)
    }

    /// Start on a walkable tile discovered while inspecting this exact region.
    pub fn from_region_at(region: RegionalWorld, point: Point) -> Option<Self> {
        let pinned = region
            .features()
            .non_grid_towns
            .then(|| region.building_id_at(point))
            .flatten();
        let mut world = Self::from_source(WorldSource::Region(Box::new(region)));
        world.pinned_legacy_building = pinned;
        if !world.restore_position(StoreyPosition { point, level: 0 }) {
            return None;
        }
        world.update_hall_sight(true);
        Some(world)
    }

    /// Session-pinned legacy grid building kept intact under `--non-grid-towns` (always `None`
    /// when `non_grid_towns` is disabled or started outdoors). Shared with rendering so visual
    /// suppression stays locked to simulation collision/navigation across the session.
    #[inline]
    pub fn pinned_legacy_building(&self) -> Option<Point> {
        self.pinned_legacy_building
    }

    #[inline]
    pub(crate) fn is_suppressed_legacy_building_id(&self, id: Point) -> bool {
        matches!(self.worldgen(), WorldSource::Region(region)
            if region.is_legacy_building_suppressed(id, self.pinned_legacy_building))
    }

    /// Building ID at `point` after filtering out legacy grid buildings suppressed by an active
    /// `--non-grid-towns` layout.
    #[inline]
    pub fn effective_building_id_at(&self, point: Point) -> Option<Point> {
        self.generator
            .building_id_at(point)
            .filter(|&id| !self.is_suppressed_legacy_building_id(id))
    }

    /// True if `point` lies on a non-grid building's door threshold or walkable interior
    /// (bin-backed O(1), zero chunk-seam misses, never matches exterior `approach_world`).
    #[inline]
    pub(crate) fn is_non_grid_door_or_interior(&self, point: Point) -> bool {
        matches!(self.worldgen(), WorldSource::Region(region)
            if region.features().non_grid_towns
                && region.non_grid_building_at_door_or_interior(point).is_some())
    }

    /// True if `point` lies on an interior building floor tile or active building threshold.
    #[inline]
    pub fn is_indoor_or_building_tile(&self, point: Point) -> bool {
        if self.effective_building_id_at(point).is_some()
            || self.tile(point).terrain == Terrain::Floor
        {
            return true;
        }
        self.is_non_grid_door_or_interior(point)
    }

    /// Seed-derived major horizon & regional landmark catalog (`None` for non-regional worlds).
    pub fn landmarks(&self) -> Option<&worldgen::RegionalLandmarkCatalog> {
        match self.worldgen() {
            WorldSource::Expedition(_) => None,
            WorldSource::Region(region) => Some(region.landmarks()),
        }
    }

    /// Active Alpine Peak Castle `CitadelPlan` (`Some` under `--geology-v3`).
    pub fn citadel(&self) -> Option<&worldgen::citadel::CitadelPlan> {
        match self.worldgen() {
            WorldSource::Expedition(_) => None,
            WorldSource::Region(region) => region.citadel(),
        }
    }

    /// Graded alpine switchback approach road connecting `CitadelPlan::motor_court_center`
    /// to the nearest regional highway when `--geology-v3` is active.
    pub fn citadel_approach_road(&self) -> &[Point] {
        match self.worldgen() {
            WorldSource::Expedition(_) => &[],
            WorldSource::Region(region) => region.citadel_approach_road(),
        }
    }

    #[inline]
    pub(crate) fn is_blocked_by_non_grid_building(&self, point: Point) -> bool {
        matches!(self.worldgen(), WorldSource::Region(region)
            if region.point_blocked_by_non_grid_building(point, self.pinned_legacy_building))
    }

    #[inline]
    pub(crate) fn in_non_grid_cleared_area(&self, point: Point) -> bool {
        let WorldSource::Region(region) = self.worldgen() else {
            return false;
        };
        if !region.features().non_grid_towns {
            return false;
        }
        match region.building_id_at(point) {
            Some(id) => self.is_suppressed_legacy_building_id(id),
            None => region.point_inside_non_grid_town_core(point),
        }
    }

    /// Start on the nearest walkable outdoor ground tile within `max_radius` tiles of `target`.
    pub fn from_region_near_outdoor(
        region: RegionalWorld,
        target: Point,
        max_radius: i32,
    ) -> Option<Self> {
        let mut world = Self::from_source(WorldSource::Region(Box::new(region)));
        world.move_near_outdoor(target, max_radius).then_some(world)
    }

    /// Relocate the player to the nearest walkable outdoor ground tile within `max_radius` of `target`.
    pub fn move_near_outdoor(&mut self, target: Point, max_radius: i32) -> bool {
        for r in 0..=max_radius.max(0) {
            for dx in -r..=r {
                for dy in -r..=r {
                    if dx.abs().max(dy.abs()) != r {
                        continue;
                    }
                    let point = Point::new(target.x + dx, target.y + dy);
                    if self.generator.building_id_at(point).is_none()
                        && !self.is_non_grid_door_or_interior(point)
                        && self.restore_position(StoreyPosition { point, level: 0 })
                    {
                        self.update_hall_sight(true);
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Start at the gateway survey's first road tile. All movement afterward
    /// uses the same generated terrain, collision and streaming as play.
    pub fn new_road_survey(seed: u64) -> Option<(Self, SurveyRoute)> {
        Self::new_survey(seed, RegionalWorld::survey_route)
    }

    pub fn new_metro_survey(seed: u64) -> Option<(Self, SurveyRoute)> {
        Self::new_survey(seed, RegionalWorld::metro_survey_route)
    }

    pub fn new_downtown_survey(seed: u64) -> Option<(Self, SurveyRoute)> {
        Self::new_survey(seed, RegionalWorld::downtown_survey_route)
    }

    pub fn new_regional_journey(seed: u64) -> Option<(Self, RegionalJourney)> {
        let region = RegionalWorld::load_or_build_cached(seed, REGION_GENERATOR_VERSION)?;
        let journey = region.regional_journey()?;
        let world = Self::at_regional_start(region, journey.route.start);
        Some((world, journey))
    }

    fn new_survey(
        seed: u64,
        select: impl FnOnce(&RegionalWorld) -> Option<SurveyRoute>,
    ) -> Option<(Self, SurveyRoute)> {
        let region = RegionalWorld::load_or_build_cached(seed, REGION_GENERATOR_VERSION)?;
        let route = select(&region)?;
        let world = Self::at_regional_start(region, route.start);
        Some((world, route))
    }

    fn at_regional_start(region: RegionalWorld, start: Point) -> Self {
        let mut world = Self::from_source(WorldSource::Region(Box::new(region)));
        world.player = start;
        world
    }

    fn from_source(generator: WorldSource) -> Self {
        let mut world = Self::from_shared_source(std::sync::Arc::new(generator));
        if matches!(world.worldgen(), WorldSource::Region(_)) {
            world.ensure_farcamp_wave();
        }
        world
    }

    pub(crate) fn from_shared_source(generator: std::sync::Arc<WorldSource>) -> Self {
        let stock = stock::Stock::for_generator(&generator);
        let world = Self {
            active_protagonist_id: agents::AgentId(0),
            player: generator.spawn(),
            player_level: 0,
            activity: PlayerActivity::Free,
            stretchers: Default::default(),
            hospital_lifts: Default::default(),
            subway_lifts: Default::default(),
            transit: transit::Transit::default(),
            airport_trip: None,
            airport_link: Default::default(),
            airport_coach_service: Default::default(),
            postal: Default::default(),
            laundry: Default::default(),
            library_print: Default::default(),
            desk_documents: BTreeMap::new(),
            interior: None,
            active_non_grid: None,
            generator,
            resident: BTreeMap::new(),
            opened_doors: BTreeSet::new(),
            opened_storey_doors: BTreeSet::new(),
            changed_door_locks: BTreeSet::new(),
            hotel_stays: BTreeMap::new(),
            closed_curtains: BTreeSet::new(),
            televisions: BTreeMap::new(),
            radios: BTreeMap::new(),
            clock_start_minute: clock::DEFAULT_WAKE_MINUTE,
            clock_time_scale: clock::TimeScale::X1,
            seen_hall_rooms: BTreeMap::new(),
            current_hall_sight: None,
            emptied_caches: BTreeSet::new(),
            relay_active: false,
            stock,
            life: Default::default(),
            plants: Default::default(),
            weather: Default::default(),
            tick_phase: Default::default(),
            agents: agents::AgentStore::new(),
            nav_grid: nav::NavGrid::new(),
            parking: nav::ParkingLedger::default(),
            tiers: tiers::TierSim::new(),
            npc_custody: actions::NpcSubsystemCustody::default(),
            actor_custody: actions::ActorCustody::default(),
            interaction_fx: interaction_fx::InteractionFxRing::default(),
            protagonist_manual_vel: None,
            ai_state: ai::AiWorldState::default(),
            routines: routines::RoutineWorldState::default(),
            perception: perception::PerceptionState::default(),
            households: households::HouseholdLedger::default(),
            social: relations::SocialLedger::default(),
            community: community::CommunityLedger::default(),
            economy: economy::EconomyState::default(),
            utilities_sim: utilities_sim::UtilitiesSimState::default(),
            ownership: ownership::OwnershipState::default(),
            fauna: fauna::FaunaState::default(),
            pasture_yields: BTreeMap::new(),
            interior_lru: nav::BoundedLru::new(tiers::INTERIOR_LRU_CAP),
            non_grid_nav_cache: parking_lot::Mutex::new(nav::BoundedLru::new(512)),
            lazy_chunks: Default::default(),
            rejected_lazy_chunks: BTreeSet::new(),
            last_lazy_focus: None,
            inspect_vehicle_cutaway: None,
            pinned_legacy_building: None,
            ontology: ontology::OntologyState::default(),
            gameplay_loop: gameplay_loop::GameplayLoopState::default(),
            sku_custody: None,
            dining_ledger: dining_v53::DiningServiceLedger::default(),
            county_shards: None,
            farcamp_wave: None,
            last_farcamp_pulse_tick: 0,
            survey_priors: None,
            survey_quota_verification: None,
            scenery_edit_seq: 0,
            scenery_rev: SceneryRevTracker::default(),
            stepping_living_world: false,
            living_budget_accum: 0,
        };
        let init_fp = world.compute_scenery_fingerprint();
        world.scenery_rev.last_fp.store(init_fp, Ordering::Relaxed);
        world
    }

    /// Opt this world into `RecipeVersion::DailyLife` (R2 kitchen/bathroom/media stock)
    /// while keeping default `v215` / `ClinicalStores` baseline worlds unchanged.
    pub fn enable_daily_life_recipe(&mut self) {
        self.stock.recipe = stock::RecipeVersion::DailyLife;
        self.bump_scenery_revision();
        if let Some(interior) = self.interior.as_mut() {
            interior.stock_floors.take();
        }
        self.interior_lru.clear();
    }

    pub fn agent_store(&self) -> &agents::AgentStore {
        &self.agents
    }

    /// Currently controlled protagonist [`agents::AgentId`] (defaults to `AgentId(0)`).
    #[inline]
    pub fn active_protagonist_id(&self) -> agents::AgentId {
        self.active_protagonist_id
    }

    /// True if `agent` is the currently controlled protagonist.
    #[inline]
    pub fn is_active_protagonist(&self, agent: agents::AgentId) -> bool {
        agent == self.active_protagonist_id
    }

    /// Restore `active_protagonist_id` during `SLSAVE01` / JSON deserialization
    /// without clobbering `stock.pocket` prior to fixture-pocket restoration.
    pub(crate) fn set_active_protagonist_id_for_restore(&mut self, id: agents::AgentId) {
        self.active_protagonist_id = id;
        if self.agents.is_alive(id) {
            let _ = self.agents.set_input_controller(id);
        }
    }

    /// Provide the active protagonist's manual WASD velocity vector (m/s) to ORCA avoidance
    /// so nearby NPCs reciprocally yield (`0.0/1.0` responsibility on manual WASD).
    #[inline]
    pub fn set_protagonist_manual_vel(&mut self, vel: Option<[f32; 2]>) {
        self.protagonist_manual_vel = vel;
    }

    /// Push a lightweight per-SKU interaction FX event into the transient zero-alloc ring buffer,
    /// auto-populating its WCO HS family (`0..=57`) from `ev.item` when not explicitly set.
    #[inline]
    pub fn push_interaction_fx(&mut self, mut ev: interaction_fx::SkuInteractionEvent) {
        if ev.hs_family.is_none()
            && let Some(item) = ev.item
        {
            ev.hs_family = Some(economy::SupplySkuFamily::from_item_kind(item).hs_family_id());
        }
        self.interaction_fx.push(ev);
    }

    /// Drain all pending per-SKU interaction FX events since the last client frame.
    #[inline]
    pub fn drain_interaction_fx(
        &mut self,
    ) -> impl Iterator<Item = interaction_fx::SkuInteractionEvent> + '_ {
        self.interaction_fx.drain()
    }

    /// Live-possess any living resident (`target_id`) as the active protagonist:
    /// 1. Flushes the previous protagonist's pose, pocket, and custody into unified `ActorCustody`,
    ///    bootstraps `DailyActionChain` + `ResidentDNA` + nearest dwelling for the former
    ///    protagonist so it immediately walks off on autonomous routines beside you;
    /// 2. Aborts any in-flight foot movement on `target_id` (preserving `WorkBuffer` items and
    ///    keeping active vehicle/bed/transit custody intact);
    /// 3. Transfers `WARM_FLAG_INPUT_CONTROLLER`, re-projects `player`/`player_level`/`activity`
    ///    and bag/pocket mirror, refreshes interior & sight, and calls `tiers.sync_tiers`.
    pub fn set_active_protagonist(
        &mut self,
        target_id: agents::AgentId,
    ) -> Result<(), ProtagonistSwitchError> {
        let old_id = self.active_protagonist_id;
        if old_id == agents::AgentId(0) && !self.agents.is_alive(old_id) {
            self.ensure_player_agent();
        }
        if target_id == old_id {
            return Err(ProtagonistSwitchError::AlreadyActive);
        }
        if !self.agents.is_alive(target_id) {
            return Err(ProtagonistSwitchError::TargetNotAlive);
        }

        // 1. Flush outgoing protagonist pose, bag/pocket, and custody into unified maps.
        self.sync_player_to_agent();
        self.flush_pocket_to_agent_bag(old_id);
        self.store_protagonist_activity_into_custody(old_id);

        // 2. Transfer input controller bit cleanly.
        let _ = self.agents.set_input_controller(target_id);

        // 3. Bootstrap former protagonist for immediate autonomous life right beside you.
        if self.agents.dna_of(old_id).is_none() {
            let dna_seed = self.seed() ^ 0x504C_4159 ^ u64::from(old_id.0);
            let dna = resident_dna::ResidentDNA::from_stable_id(
                dna_seed.max(1),
                30,
                inhabitants::Temperament::Steady,
            );
            self.agents.set_dna(old_id, dna);
        }
        let old_pos = self.agent_position(old_id);
        let needs_chain = self
            .routines
            .agents
            .get(&old_id)
            .and_then(|r| r.chain.as_ref())
            .is_none();
        if needs_chain {
            let home_pt = self
                .household_of(old_id)
                .map(|h| h.home.point)
                .or_else(|| {
                    self.routines
                        .available_dwellings
                        .iter()
                        .min_by_key(|d| {
                            d.building
                                .x
                                .abs_diff(old_pos.point.x)
                                .saturating_add(d.building.y.abs_diff(old_pos.point.y))
                        })
                        .map(|d| d.building)
                })
                .or_else(|| {
                    self.households
                        .households
                        .iter()
                        .min_by_key(|h| {
                            h.home
                                .point
                                .x
                                .abs_diff(old_pos.point.x)
                                .saturating_add(h.home.point.y.abs_diff(old_pos.point.y))
                        })
                        .map(|h| h.home.point)
                })
                .unwrap_or(old_pos.point);
            let workplace_opt = self
                .routines
                .facility_roles
                .keys()
                .copied()
                .filter(|&p| p != home_pt)
                .min_by_key(|&p| {
                    p.x.abs_diff(home_pt.x)
                        .saturating_add(p.y.abs_diff(home_pt.y))
                })
                .or_else(|| self.economy.grocery_sites.first().copied());
            if self.agents.bag_of(old_id).is_empty() {
                for &(item, qty) in &households::STARTER_DOMESTIC_BAG_ITEMS {
                    self.agents.add_bag_item(old_id, item, qty);
                }
            }
            let econ_sid = self.economy_agent_id(old_id);
            if econ_sid == 0 {
                self.economy.ensure_player_account(6_000);
            } else {
                self.ensure_agent_wallet(econ_sid, 6_000);
            }
            self.init_seeded_daily_chain(old_id, home_pt, workplace_opt);
        }
        if let Some(st) = self.routines.agents.get_mut(&old_id) {
            st.active_player_fixture = None;
        }
        self.tiers.invalidate_agent_path(old_id);
        if let Some(km) = self.agents.get_kinematic_mut(old_id) {
            km.tier = 0;
            km.blocked_ticks = 0;
        }

        // 4. Cleanly abort in-flight foot movement on `target_id` while preserving
        //    WorkBuffer items and active vehicle/bed/transit custody.
        let target_custody = self.actor_activity_of(target_id);
        if target_custody.is_free() {
            let _ = self.abort_agent_atomic(target_id, true);
            if let Some(st) = self.routines.agents.get_mut(&target_id) {
                st.active_procedure = None;
                st.active_player_fixture = None;
            }
            self.routines.detour_paths.remove(&target_id);
            self.tiers.invalidate_agent_path(target_id);
            if let Some(km) = self.agents.get_kinematic_mut(target_id) {
                km.goal_x = km.pos_x;
                km.goal_y = km.pos_y;
                km.flags &= !agents::FLAG_IN_TRANSIT;
                km.blocked_ticks = 0;
            }
        }

        // 5. Switch active protagonist & re-project live pose, custody, inventory, interior & tiers.
        self.active_protagonist_id = target_id;
        self.end_conversation();
        self.inspect_vehicle_cutaway = None;
        self.protagonist_manual_vel = None;
        self.load_protagonist_activity_from_custody(target_id);

        if let Some(km) = self.agents.get_kinematic(target_id) {
            self.player = Point::new(km.pos_x, km.pos_y);
            self.player_level = km.level;
        }
        self.sync_pocket_from_protagonist_bag();
        if self.player_level == 0 {
            self.refresh_ground_interior();
        } else {
            let pos = StoreyPosition {
                point: self.player,
                level: self.player_level,
            };
            if let Some(interior) = self.take_or_build_interior(pos) {
                self.set_active_interior(Some(interior));
                self.active_non_grid = None;
            } else {
                self.set_active_interior(None);
                self.active_non_grid = self.resolve_non_grid_at(self.player);
            }
        }
        self.update_hall_sight(true);
        self.sync_player_to_agent();

        let now = self.inhabitant_tick();
        let focus = self.player;
        let mut tiers = std::mem::take(&mut self.tiers);
        let mut agents = std::mem::take(&mut self.agents);
        tiers.sync_tiers(&mut agents, focus, now);
        self.agents = agents;
        self.tiers = tiers;
        Ok(())
    }

    pub fn agent_needs(&self, agent: agents::AgentId) -> needs::NeedsPacked {
        self.agents.needs_of(agent)
    }

    pub fn agent_conditions(&self, agent: agents::AgentId) -> needs::ConditionFlags {
        self.agents.conditions_of(agent)
    }

    pub fn worldgen(&self) -> &WorldSource {
        &self.generator
    }

    pub fn generation_version(&self) -> u32 {
        match self.worldgen() {
            WorldSource::Expedition(_) => GENERATOR_VERSION,
            WorldSource::Region(world) => world.version(),
        }
    }

    pub fn atlas(&self) -> Option<&RegionAtlas> {
        match self.worldgen() {
            WorldSource::Expedition(_) => None,
            WorldSource::Region(world) => Some(world.atlas()),
        }
    }

    pub fn buildings_in_chunk(&self, coord: ChunkCoord) -> Vec<BuildingPlan> {
        self.generator.buildings_in_chunk(coord)
    }

    pub fn courts_in_chunk(&self, coord: ChunkCoord) -> Vec<PublicCourt> {
        match self.worldgen() {
            WorldSource::Expedition(_) => Vec::new(),
            WorldSource::Region(world) => world.courts_in_chunk(coord),
        }
    }

    /// Lock-free O(1) elevated plaza masonry-slab, terrace, step, and planter-apron grounding query
    /// (`v51` Option 1). Returns `PlazaSurfaceSample::flat_terrain(0.0)` on raw flat `y = 0` ground.
    #[inline]
    pub fn sample_plaza_or_terrace_surface(
        &self,
        world_xz: [f32; 2],
    ) -> worldgen::PlazaSurfaceSample {
        match self.worldgen() {
            WorldSource::Expedition(_) => worldgen::PlazaSurfaceSample::flat_terrain(0.0),
            WorldSource::Region(region) => region.sample_plaza_or_terrace_surface(world_xz),
        }
    }

    /// Fast O(1) top-of-slab world `Y` (`m`) query for citizens standing or walking on raised
    /// Civic Plaza masonry slabs, steps, terraces, or planter aprons (`0.0` on flat `y = 0` ground).
    #[inline]
    pub fn sample_plaza_or_terrace_surface_y(&self, world_xz: [f32; 2]) -> f32 {
        self.sample_plaza_or_terrace_surface(world_xz).surface_y
    }

    /// Returns `true` when `world_xz` lies on a non-walkable raised plaza obstacle (fountain basin,
    /// granite parapet, or raised brick/stone tree planter bed).
    #[inline]
    pub fn is_raised_plaza_obstacle(&self, world_xz: [f32; 2]) -> bool {
        !self.sample_plaza_or_terrace_surface(world_xz).walkable
    }

    /// `Q-011` (`v51` Option 3a): aggregate verification summary of outer rural village & farmland
    /// multi-room interiors across all `24` default `v300` towns (empty on `Expedition` / frozen `v215`).
    pub fn q011_rural_interior_summary(&self) -> worldgen::Q011RuralTownSummary {
        match self.worldgen() {
            WorldSource::Expedition(_) => worldgen::Q011RuralTownSummary::default(),
            WorldSource::Region(region) => region.q011_rural_interior_summary(),
        }
    }

    /// `Q-011` (`v51` Option 3a): clean `24`-town streaming batch descriptors uniting spline road
    /// ribbons, junction fillets, rotated urban interiors, and outer rural homestead/barn/granary/store
    /// multi-room compounds for `bevy_client`.
    pub fn town_streaming_batch_descriptors_24(&self) -> &[worldgen::TownStreamingBatchDescriptor] {
        match self.worldgen() {
            WorldSource::Expedition(_) => &[],
            WorldSource::Region(region) => region.town_streaming_batch_descriptors_24(),
        }
    }

    /// `Q-011` (`v51` Option 3a): outer rural multi-room interiors intersecting `coord`.
    pub fn outer_rural_interiors_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> Vec<&worldgen::OuterRuralInteriorPlan> {
        match self.worldgen() {
            WorldSource::Expedition(_) => Vec::new(),
            WorldSource::Region(region) => region.outer_rural_interiors_in_chunk(coord),
        }
    }

    /// `Q-011` (`v51` Option 3a): unified per-chunk streaming batch view combining urban & outer-rural
    /// spline ribbons and multi-room interiors for `bevy_client`.
    pub fn chunk_streaming_batch_view(
        &self,
        coord: ChunkCoord,
    ) -> Option<worldgen::ChunkStreamingBatchView<'_>> {
        match self.worldgen() {
            WorldSource::Expedition(_) => None,
            WorldSource::Region(region) => Some(region.chunk_streaming_batch_view(coord)),
        }
    }

    /// Canonical single source of truth deciding whether wild terrestrial fauna (`Hare`, `Deer`,
    /// `Fox`, `Grouse`, `Turkey`) may spawn or step onto `pt`.
    ///
    /// Rejects water/road/pavement/floor/bridge/rock tiles, occupied features, legacy buildings
    /// (`effective_building_id_at`), `NonGridBuilding` OBBs, `non_grid_town_core` urban zones,
    /// raised civic plazas/terraces, third-place/variant/NTS/Q-010/Q-011 footprints, and a `2 m`
    /// safety buffer around all active building pads and exterior cellar stairwells.
    pub fn is_wild_fauna_tile_allowed(&self, pt: Point) -> bool {
        if !pt.in_bounds() {
            return false;
        }
        let tile = self.tile(pt);
        if tile.feature.is_some()
            || matches!(
                tile.terrain,
                Terrain::Water
                    | Terrain::Road
                    | Terrain::Pavement
                    | Terrain::Floor
                    | Terrain::Bridge
                    | Terrain::Rock
            )
        {
            return false;
        }
        if self.effective_building_id_at(pt).is_some()
            || self.is_indoor_or_building_tile(pt)
            || self.is_blocked_by_non_grid_building(pt)
        {
            return false;
        }
        // Reject a 2 m buffer around any kept legacy building, cellar, or non-grid building shell.
        for dy in -2..=2 {
            for dx in -2..=2 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let nb = Point::new(pt.x + dx, pt.y + dy);
                if nb.in_bounds()
                    && (self.effective_building_id_at(nb).is_some()
                        || self.is_non_grid_door_or_interior(nb)
                        || self.is_blocked_by_non_grid_building(nb))
                {
                    return false;
                }
            }
        }
        if self
            .sample_plaza_or_terrace_surface([pt.x as f32, pt.y as f32])
            .kind
            != worldgen::PlazaSurfaceKind::FlatTerrain
        {
            return false;
        }

        if let WorldSource::Region(region) = self.worldgen() {
            let rf = region.features();
            if rf.non_grid_towns
                && (region.point_inside_non_grid_town_core(pt)
                    || region.point_inside_non_grid_vehicle_lane(pt))
            {
                return false;
            }
            let coord = pt.chunk();
            if region
                .corner_commons_in_chunk(coord)
                .iter()
                .any(|site| site.tile(pt).is_some())
            {
                return false;
            }
            if rf.urban_planning_v1
                && region.third_places().iter().any(|s| {
                    pt.x >= s.min.x - 2
                        && pt.x < s.max.x + 2
                        && pt.y >= s.min.y - 2
                        && pt.y < s.max.y + 2
                })
            {
                return false;
            }
            if rf.modular_variants_v1
                && region.modular_variants().iter().any(|s| {
                    pt.x >= s.min.x - 2
                        && pt.x < s.max.x + 2
                        && pt.y >= s.min.y - 2
                        && pt.y < s.max.y + 2
                })
            {
                return false;
            }
            if rf.nts_micro
                && region.nts_micro_units().iter().any(|u| {
                    pt.x >= u.min.x - 2
                        && pt.x < u.max.x + 2
                        && pt.y >= u.min.y - 2
                        && pt.y < u.max.y + 2
                })
            {
                return false;
            }
            if rf.pcg_v2 {
                if let Some(pad) = region.parcel_pad_at(pt)
                    && !self.is_suppressed_legacy_building_id(pad.building_id)
                {
                    if pad.contains_pad(pt) {
                        return false;
                    }
                    let mut min_x = i32::MAX;
                    let mut max_x = i32::MIN;
                    let mut min_y = i32::MAX;
                    let mut max_y = i32::MIN;
                    for &v in &pad.polygon {
                        min_x = min_x.min(v.x);
                        max_x = max_x.max(v.x);
                        min_y = min_y.min(v.y);
                        max_y = max_y.max(v.y);
                    }
                    if min_x <= max_x
                        && (min_x - 2..=max_x + 2).contains(&pt.x)
                        && (min_y - 2..=max_y + 2).contains(&pt.y)
                    {
                        return false;
                    }
                    if let Some(access) = pad.access {
                        let ax0 = access.base.x.min(access.top.x) - 2;
                        let ax1 = access.base.x.max(access.top.x) + 2;
                        let ay0 = access.base.y.min(access.top.y) - 2;
                        let ay1 = access.base.y.max(access.top.y) + 2;
                        if (ax0..=ax1).contains(&pt.x) && (ay0..=ay1).contains(&pt.y) {
                            return false;
                        }
                    }
                }
                let wx = f64::from(pt.x);
                let wz = f64::from(pt.y);
                let obb_hits = |obb: worldgen::OrientedBox| {
                    let dx = wx - obb.center[0];
                    let dz = wz - obb.center[1];
                    let (s, c) = obb.angle_rad.sin_cos();
                    let lx = dx * c + dz * s;
                    let lz = -dx * s + dz * c;
                    lx.abs() <= obb.half_extents[0] + 2.0 && lz.abs() <= obb.half_extents[1] + 2.0
                };
                let origin = coord.origin();
                let lx = pt.x - origin.x;
                let ly = pt.y - origin.y;
                let dx_lo = if lx <= 2 { -1 } else { 0 };
                let dx_hi = if lx >= CHUNK_SIZE - 3 { 1 } else { 0 };
                let dy_lo = if ly <= 2 { -1 } else { 0 };
                let dy_hi = if ly >= CHUNK_SIZE - 3 { 1 } else { 0 };
                for cdy in dy_lo..=dy_hi {
                    for cdx in dx_lo..=dx_hi {
                        let nb = ChunkCoord::new(coord.x + cdx, coord.y + cdy);
                        for urb in region.rotated_interiors_in_chunk(nb) {
                            if obb_hits(urb.frame.obb) || urb.patio_obb.is_some_and(obb_hits) {
                                return false;
                            }
                        }
                        for rur in region.outer_rural_interiors_in_chunk(nb) {
                            if obb_hits(rur.frame.obb)
                                || rur.porch_obb.is_some_and(obb_hits)
                                || rur.root_cellar.as_ref().is_some_and(|rc| {
                                    obb_hits(rc.cellar_obb) || obb_hits(rc.stairwell_obb)
                                })
                            {
                                return false;
                            }
                        }
                    }
                }
            }
        }
        true
    }

    fn wild_fauna_habitat_tile(&self, p: Point) -> Option<Tile> {
        let tile = self.habitat_tile(p)?;
        if tile.terrain == Terrain::Water && tile.feature.is_none() {
            return Some(tile);
        }
        self.is_wild_fauna_tile_allowed(p).then_some(tile)
    }

    /// A cacheable ground-level projection for the current generator. Animate its
    /// wildlife with the persisted world tick returned by `inhabitant_tick`.
    pub fn ecology_chunk(&self, coord: ChunkCoord) -> worldgen::ecology::EcologyChunk {
        let mut habitat = worldgen::ecology::EcologyChunk::generate_with_fringe(
            self.seed(),
            coord,
            |p| self.habitat_tile(p),
            |p| self.accepts_woodland_fringe(p),
        );
        // Enforce `is_wild_fauna_tile_allowed` across every land wildlife route tile while
        // preserving park/fringe vegetation, canopy, flora_v2, and open-water Mallard routes.
        let has_disallowed_land_fauna = (0..16u64).any(|tick| {
            habitat.animals(tick).any(|pose| {
                !matches!(pose.species, worldgen::ecology::Species::Mallard)
                    && !self.is_wild_fauna_tile_allowed(pose.at)
            })
        });
        if has_disallowed_land_fauna {
            let mut filtered = worldgen::ecology::EcologyChunk::generate_with_fringe(
                self.seed(),
                coord,
                |p| self.wild_fauna_habitat_tile(p),
                |p| self.accepts_woodland_fringe(p),
            );
            filtered.vegetation = habitat.vegetation;
            filtered.canopy = habitat.canopy;
            filtered.flora_v2 = habitat.flora_v2;
            habitat = filtered;
        }
        self.clear_log_yards(coord, &mut habitat.canopy);
        if let WorldSource::Region(region) = self.worldgen() {
            let commons = region.corner_commons_in_chunk(coord);
            let outside = |point| commons.iter().all(|site| site.tile(point).is_none());
            habitat.vegetation.retain(|plant| outside(plant.at));
            habitat.canopy.retain(|stem| outside(stem.at));
        }
        habitat
    }

    pub fn canopy_in_chunk(&self, coord: ChunkCoord) -> Vec<worldgen::ecology::CanopyStem> {
        let origin = coord.origin();
        let last = Point::new(
            origin.x.saturating_add(CHUNK_SIZE - 1),
            origin.y.saturating_add(CHUNK_SIZE - 1),
        );
        self.canopy_in_rect(coord, origin, last)
    }

    fn canopy_in_rect(
        &self,
        coord: ChunkCoord,
        min: Point,
        max: Point,
    ) -> Vec<worldgen::ecology::CanopyStem> {
        let stems = worldgen::ecology::canopy_with_fringe_in_chunk_rect(
            self.seed(),
            coord,
            min,
            max,
            |p| self.habitat_tile(p),
            |p| self.accepts_woodland_fringe(p),
        );
        self.retain_available_canopy(coord, stems)
    }

    fn accepts_woodland_fringe(&self, at: Point) -> bool {
        matches!(self.worldgen(), WorldSource::Region(region) if region.accepts_woodland_fringe(at))
    }

    fn retain_available_canopy(
        &self,
        coord: ChunkCoord,
        mut stems: Vec<worldgen::ecology::CanopyStem>,
    ) -> Vec<worldgen::ecology::CanopyStem> {
        self.clear_log_yards(coord, &mut stems);
        if !stems.is_empty()
            && let WorldSource::Region(region) = self.worldgen()
        {
            let commons = region.corner_commons_in_chunk(coord);
            stems.retain(|stem| commons.iter().all(|site| site.tile(stem.at).is_none()));
        }
        stems
    }

    fn clear_log_yards(&self, coord: ChunkCoord, stems: &mut Vec<worldgen::ecology::CanopyStem>) {
        if stems.is_empty() || !self.harvest_backed() {
            return;
        }
        for plot in self
            .nearby_plots(coord.origin(), (CHUNK_SIZE + 7) as u16)
            .into_iter()
            .filter(|p| p.crop == worldgen::regional::PrimaryCrop::Woodlot)
        {
            // A working log landing needs a clear apron for cutting and loading.
            stems.retain(|s| !habitat_cover::on_log_landing(plot.anchor, s.at));
        }
    }

    fn habitat_tile(&self, p: Point) -> Option<Tile> {
        if matches!(self.worldgen(), WorldSource::Region(_))
            && !((REGION_MIN_X..REGION_MIN_X + REGION_WIDTH).contains(&p.x)
                && (REGION_MIN_Y..REGION_MIN_Y + REGION_HEIGHT).contains(&p.y))
        {
            return None;
        }
        Some(self.raw_base_tile(p))
    }

    pub fn civic_sites(&self) -> &[CivicSite] {
        match self.worldgen() {
            WorldSource::Expedition(_) => &[],
            WorldSource::Region(world) => world.civic_sites(),
        }
    }

    pub fn fringe_sites(&self) -> &[FringeSite] {
        match self.worldgen() {
            WorldSource::Expedition(_) => &[],
            WorldSource::Region(world) => world.fringe_sites(),
        }
    }

    pub fn fringe_sites_in_chunk(&self, coord: ChunkCoord) -> Vec<FringeSite> {
        match self.worldgen() {
            WorldSource::Expedition(_) => Vec::new(),
            WorldSource::Region(world) => world.fringe_sites_in_chunk(coord),
        }
    }

    /// The attached dwelling identified by this street door, in the loaded generator version.
    pub fn attached_bay_at(&self, door: Point) -> Option<AttachedBay> {
        match self.worldgen() {
            WorldSource::Region(world) => world.attached_bay_at(door),
            WorldSource::Expedition(_) => None,
        }
    }

    /// Stable street address owning a compact house cell on the specified storey.
    pub fn compact_owner_at(&self, point: Point, level: i8) -> Option<Point> {
        match self.worldgen() {
            WorldSource::Region(region) => region.compact_owner_at(point, level),
            WorldSource::Expedition(_) => None,
        }
    }

    pub fn fringe_site_at(&self, point: Point) -> Option<FringeSite> {
        match self.worldgen() {
            WorldSource::Expedition(_) => None,
            WorldSource::Region(world) => world.fringe_site_at(point),
        }
    }

    pub fn shop_access_at(&self, building_door: Point) -> Option<ShopAccess> {
        match self.worldgen() {
            WorldSource::Region(world) => world.shop_access_at(building_door),
            WorldSource::Expedition(_) => None,
        }
    }

    pub fn employment_estates(&self) -> &[EmploymentEstate] {
        match self.worldgen() {
            WorldSource::Region(world) => world.employment_estates(),
            WorldSource::Expedition(_) => &[],
        }
    }

    pub fn employment_estates_in_chunk(&self, coord: ChunkCoord) -> Vec<EmploymentEstate> {
        match self.worldgen() {
            WorldSource::Region(world) => world.employment_estates_in_chunk(coord),
            WorldSource::Expedition(_) => Vec::new(),
        }
    }

    pub fn employment_estate_at(&self, point: Point) -> Option<EmploymentEstate> {
        match self.worldgen() {
            WorldSource::Region(world) => world.employment_estate_at(point),
            WorldSource::Expedition(_) => None,
        }
    }

    pub fn employment_estate_tile_at(&self, point: Point) -> Option<EstateTile> {
        match self.worldgen() {
            WorldSource::Region(world) => world.employment_estate_tile_at(point),
            WorldSource::Expedition(_) => None,
        }
    }

    pub fn settlement_tracts(&self) -> &[SettlementTract] {
        match self.worldgen() {
            WorldSource::Region(world) => world.settlement_tracts(),
            WorldSource::Expedition(_) => &[],
        }
    }

    pub fn settlement_tract_at(&self, point: Point) -> Option<&SettlementTract> {
        match self.worldgen() {
            WorldSource::Region(world) => world.settlement_tract_at(point),
            WorldSource::Expedition(_) => None,
        }
    }

    pub fn settlement_tract_tile_at(&self, point: Point) -> Option<TractTile> {
        match self.worldgen() {
            WorldSource::Region(world) => world.settlement_tract_tile_at(point),
            WorldSource::Expedition(_) => None,
        }
    }

    pub fn settlement_tracts_in_chunk(&self, coord: ChunkCoord) -> Vec<&SettlementTract> {
        match self.worldgen() {
            WorldSource::Region(world) => world.settlement_tracts_in_chunk(coord),
            WorldSource::Expedition(_) => Vec::new(),
        }
    }

    pub fn tract_donor_at(&self, point: Point) -> Option<Point> {
        match self.worldgen() {
            WorldSource::Region(world) => world.tract_donor_at(point),
            WorldSource::Expedition(_) => None,
        }
    }

    pub fn urban_districts(&self) -> &[UrbanDistrict] {
        match self.worldgen() {
            WorldSource::Region(world) => world.urban_districts(),
            WorldSource::Expedition(_) => &[],
        }
    }

    pub fn urban_district_at(&self, point: Point) -> Option<&UrbanDistrict> {
        match self.worldgen() {
            WorldSource::Region(world) => world.urban_district_at(point),
            WorldSource::Expedition(_) => None,
        }
    }

    pub fn urban_district_tile_at(&self, point: Point) -> Option<TractTile> {
        match self.worldgen() {
            WorldSource::Region(world) => world.urban_district_tile_at(point),
            WorldSource::Expedition(_) => None,
        }
    }

    pub fn urban_districts_in_chunk(&self, coord: ChunkCoord) -> Vec<&UrbanDistrict> {
        match self.worldgen() {
            WorldSource::Region(world) => world.urban_districts_in_chunk(coord),
            WorldSource::Expedition(_) => Vec::new(),
        }
    }

    pub fn urban_donor_at(&self, point: Point) -> Option<Point> {
        match self.worldgen() {
            WorldSource::Region(world) => world.urban_donor_at(point),
            WorldSource::Expedition(_) => None,
        }
    }

    pub fn civic_sites_in_chunk(&self, coord: ChunkCoord) -> Vec<CivicSite> {
        match self.worldgen() {
            WorldSource::Expedition(_) => Vec::new(),
            WorldSource::Region(world) => world.civic_sites_in_chunk(coord),
        }
    }

    pub fn civic_site_at(&self, point: Point) -> Option<CivicSite> {
        match self.worldgen() {
            WorldSource::Expedition(_) => None,
            WorldSource::Region(world) => world.civic_site_at(point),
        }
    }

    pub fn industrial_sites_in_chunk(&self, coord: ChunkCoord) -> Vec<IndustrialSite> {
        match self.worldgen() {
            WorldSource::Expedition(_) => Vec::new(),
            WorldSource::Region(world) => world.industrial_sites_in_chunk(coord),
        }
    }

    pub fn industrial_site_at(&self, point: Point) -> Option<IndustrialSite> {
        match self.worldgen() {
            WorldSource::Expedition(_) => None,
            WorldSource::Region(world) => world.industrial_site_at(point),
        }
    }

    pub fn seed(&self) -> u64 {
        self.generator.seed()
    }

    pub fn activity(&self) -> PlayerActivity {
        if self.activity.is_free()
            && let Some(vid) = self.npc_custody.player_vehicle
            && self.parking.vehicles.contains_key(&vid)
        {
            return PlayerActivity::DrivingVehicle(vid);
        }
        self.activity
    }

    pub fn active_rv(&self) -> Option<VehicleId> {
        let vid = self.driving_vehicle()?;
        let v = self.parking.vehicles.get(&vid)?;
        (v.kind == nav::VehicleKind::Rv).then_some(vid)
    }

    pub fn active_car(&self) -> Option<VehicleId> {
        let vid = self.driving_vehicle()?;
        let v = self.parking.vehicles.get(&vid)?;
        (v.kind == nav::VehicleKind::Car).then_some(vid)
    }

    pub fn active_bicycle(&self) -> Option<VehicleId> {
        let vid = self.driving_vehicle()?;
        let v = self.parking.vehicles.get(&vid)?;
        (v.kind == nav::VehicleKind::Bicycle).then_some(vid)
    }

    pub fn active_vehicle_kind(&self) -> Option<nav::VehicleKind> {
        let vid = self.driving_vehicle()?;
        self.parking.vehicles.get(&vid).map(|v| v.kind)
    }

    pub fn set_inspect_vehicle_cutaway(&mut self, target: Option<VehicleCutawayKind>) {
        self.inspect_vehicle_cutaway = target;
    }

    pub fn inspect_vehicle_cutaway(&self) -> Option<VehicleCutawayKind> {
        self.inspect_vehicle_cutaway
    }

    pub fn vehicle_cutaway_target(&self) -> Option<VehicleCutawayKind> {
        if let Some(vid) = self.driving_vehicle()
            && let Some(v) = self.parking.vehicles.get(&vid)
        {
            match v.kind {
                nav::VehicleKind::Car => return Some(VehicleCutawayKind::Car),
                nav::VehicleKind::Rv => return Some(VehicleCutawayKind::Rv),
                nav::VehicleKind::Ferry => return Some(VehicleCutawayKind::Ferry),
                nav::VehicleKind::Bicycle => {}
            }
        }
        match self.activity() {
            PlayerActivity::Bus(_)
            | PlayerActivity::AirportLink(_)
            | PlayerActivity::AirportCoach(_) => Some(VehicleCutawayKind::Bus),
            PlayerActivity::SurfaceRail(_) => Some(VehicleCutawayKind::SurfaceRail),
            PlayerActivity::Train(_) => Some(VehicleCutawayKind::Subway),
            PlayerActivity::Flying => Some(VehicleCutawayKind::Airplane),
            PlayerActivity::Ferry(_) => Some(VehicleCutawayKind::Ferry),
            _ => self.inspect_vehicle_cutaway,
        }
    }

    /// Deterministically locate or register a showcase vehicle bay/anchor for `kind` near `self.player`.
    pub fn ensure_showcase_vehicle(&mut self, kind: VehicleCutawayKind) -> Point {
        match kind {
            VehicleCutawayKind::Bus => {
                if let WorldSource::Region(region) = self.worldgen()
                    && let Some(bus) = region.bus_loops().next()
                {
                    return bus.id;
                }
                self.player
            }
            VehicleCutawayKind::Subway => {
                if let WorldSource::Region(region) = self.worldgen()
                    && let Some(line) = region.subway_rail_lines().next()
                {
                    return line.id;
                }
                self.player
            }
            VehicleCutawayKind::SurfaceRail => {
                surface_rail::default_surface_rail_anchor(self.worldgen(), self.player)
            }
            VehicleCutawayKind::Airplane => {
                if let WorldSource::Region(region) = self.worldgen()
                    && let Some(ap) = region.airports().first()
                {
                    return ap.id;
                }
                self.player
            }
            VehicleCutawayKind::Car => {
                if let Some(v) = self
                    .parking
                    .vehicles
                    .values()
                    .find(|v| v.kind == nav::VehicleKind::Car && v.in_use_by.is_none())
                {
                    let pt = v.parked_at;
                    self.player_level = 0;
                    self.player = pt;
                    self.refresh_ground_interior();
                    self.sync_player_to_agent();
                    return pt;
                }
                let (car_pt, car_facing) = self.find_clear_car_showcase_spot();
                self.player_level = 0;
                self.player = car_pt;
                self.refresh_ground_interior();
                self.sync_player_to_agent();
                let bay = self
                    .parking
                    .register_bay(car_pt, car_facing, nav::VehicleKind::Car);
                self.parking
                    .spawn_vehicle(nav::VehicleKind::Car, None, Some(bay), car_pt);
                car_pt
            }
            VehicleCutawayKind::Rv => {
                if let Some(v) = self
                    .parking
                    .vehicles
                    .values()
                    .find(|v| v.kind == nav::VehicleKind::Rv && v.in_use_by.is_none())
                {
                    return v.parked_at;
                }
                let (rv_pt, rv_facing) = if let WorldSource::Region(region) = self.worldgen()
                    && let Some(site) = region.rv_sites().first()
                {
                    (site.center, forward_to_facing(site.forward))
                } else {
                    (self.player, 0)
                };
                let bay = self
                    .parking
                    .register_bay(rv_pt, rv_facing, nav::VehicleKind::Rv);
                self.parking
                    .spawn_vehicle(nav::VehicleKind::Rv, None, Some(bay), rv_pt);
                rv_pt
            }
            VehicleCutawayKind::Ferry => {
                if let WorldSource::Region(region) = self.worldgen()
                    && let Some(route) = region.ferry_routes().first()
                {
                    return route.id;
                }
                self.player
            }
        }
    }

    /// Deterministically start/board or inspect a vehicle cutaway for any of the 7 vehicle types.
    pub fn board_showcase_vehicle(&mut self, kind: VehicleCutawayKind) -> bool {
        let active = self.ensure_player_agent();
        if self.driving_vehicle().is_some() {
            let _ = self.alight_vehicle_for(active, None);
        }
        if !self.activity.is_free() {
            self.activity = PlayerActivity::Free;
        }
        self.inspect_vehicle_cutaway = Some(kind);
        match kind {
            VehicleCutawayKind::SurfaceRail => {
                let line = self.ensure_showcase_vehicle(kind);
                self.board_surface_rail_at(line, 0, true) == SurfaceRailAction::Boarded
            }
            VehicleCutawayKind::Ferry => {
                let route = self.ensure_showcase_vehicle(kind);
                self.board_ferry_at(route, 0, true) == FerryAction::Boarded
            }
            VehicleCutawayKind::Car => {
                let anchor = self.ensure_showcase_vehicle(kind);
                self.player_level = 0;
                self.player = anchor;
                if let Some(vid) = self
                    .parking
                    .vehicles
                    .values()
                    .find(|v| v.kind == nav::VehicleKind::Car && v.in_use_by.is_none())
                    .map(|v| v.id)
                {
                    self.board_vehicle_for(active, vid)
                } else {
                    false
                }
            }
            VehicleCutawayKind::Rv => {
                let anchor = self.ensure_showcase_vehicle(kind);
                self.player_level = 0;
                self.player = anchor;
                if let Some(vid) = self
                    .parking
                    .vehicles
                    .values()
                    .find(|v| v.kind == nav::VehicleKind::Rv && v.in_use_by.is_none())
                    .map(|v| v.id)
                {
                    self.board_vehicle_for(active, vid)
                } else {
                    false
                }
            }
            VehicleCutawayKind::Airplane => {
                let stand = if let WorldSource::Region(region) = self.worldgen() {
                    region
                        .airports()
                        .first()
                        .map(|ap| ap.stands.first().copied().unwrap_or(ap.id))
                } else {
                    None
                };
                if let Some(stand) = stand
                    && let Some(open_pt) = (0..=48_i32)
                        .flat_map(|r| {
                            (-r..=r).flat_map(move |dy| {
                                (-r..=r).filter_map(move |dx| {
                                    (dx.abs() == r || dy.abs() == r)
                                        .then_some(Point::new(stand.x + dx, stand.y + dy))
                                })
                            })
                        })
                        .find(|&p| {
                            self.player_level = 0;
                            self.is_walkable(p) && self.worldgen().building_id_at(p).is_none()
                        })
                {
                    self.player = open_pt;
                }
                self.activity = PlayerActivity::Flying;
                self.sync_player_to_agent();
                true
            }
            VehicleCutawayKind::Bus => {
                let line_info = match self.worldgen() {
                    WorldSource::Region(region) => region
                        .bus_loops()
                        .find(|bus| bus.stops.iter().any(|s| s.boarding == self.player))
                        .or_else(|| region.bus_loops().next())
                        .map(|bus| (bus.id, [bus.stops[0].boarding, bus.stops[1].boarding])),
                    WorldSource::Expedition(_) => None,
                };
                if let Some((line, stops)) = line_info {
                    let target_stop = self
                        .bus_pose(line)
                        .and_then(|pose| pose.berth)
                        .filter(|&s| s < stops.len())
                        .unwrap_or(0);
                    self.interior = None;
                    self.active_non_grid = None;
                    self.player_level = 0;
                    self.player = stops[target_stop];
                    self.sync_player_to_agent();
                    if self.board_bus(line) != BusAction::Boarded
                        && let Some(wait_ticks) = self.bus_arrival_ticks(line, target_stop)
                        && wait_ticks > 0
                    {
                        self.advance_time(WORLD_TICK.saturating_mul(wait_ticks.min(4_096) as u32));
                        self.interior = None;
                        self.active_non_grid = None;
                        self.player_level = 0;
                        self.player = stops[target_stop];
                        self.sync_player_to_agent();
                        let _ = self.board_bus(line);
                    }
                    if self.riding_bus().is_some() {
                        self.inspect_vehicle_cutaway = None;
                    }
                }
                self.vehicle_cutaway_target() == Some(kind)
            }
            VehicleCutawayKind::Subway => {
                if let Some((line, _)) = self.nearby_train()
                    && self.board_train(line) == TrainAction::Boarded
                {
                    self.inspect_vehicle_cutaway = None;
                }
                self.vehicle_cutaway_target() == Some(kind)
            }
        }
    }

    pub fn exit_showcase_vehicle(&mut self) {
        self.inspect_vehicle_cutaway = None;
        if self.driving_vehicle().is_some() {
            let active = self.active_protagonist_id;
            let _ = self.alight_vehicle_for(active, None);
        }
        match self.activity {
            PlayerActivity::SurfaceRail(_) => {
                let _ = self.alight_surface_rail();
            }
            PlayerActivity::Ferry(_) => {
                let _ = self.alight_ferry();
            }
            PlayerActivity::Bus(ride) => {
                if self.alight_bus() != BusAction::Alighted {
                    let landing = match self.worldgen() {
                        WorldSource::Region(region) => {
                            region.bus_loop(ride.line).map(|bus| bus.stops[0].boarding)
                        }
                        WorldSource::Expedition(_) => None,
                    };
                    self.activity = PlayerActivity::Free;
                    if let Some(pt) = landing {
                        let _ = self.restore_position(StoreyPosition {
                            point: pt,
                            level: 0,
                        });
                    }
                }
            }
            PlayerActivity::Train(_) => {
                if self.alight_train() != TrainAction::Alighted {
                    self.activity = PlayerActivity::Free;
                }
            }
            PlayerActivity::AirportLink(_) => {
                let _ = self.alight_airport_link();
            }
            PlayerActivity::AirportCoach(_) => {
                let _ = self.alight_airport_coach();
            }
            PlayerActivity::Flying | PlayerActivity::DrivingVehicle(_) => {
                self.activity = PlayerActivity::Free;
            }
            _ => {}
        }
        self.sync_player_to_agent();
    }

    fn is_clear_car_footprint(&self, center: Point, facing: u8) -> bool {
        let center_tile = self.base_tile(center);
        if !matches!(center_tile.terrain, Terrain::Road | Terrain::Pavement)
            || !self.ground_is_walkable_without_stretcher(center)
        {
            return false;
        }
        let fwd = match facing % 4 {
            0 => [0, -1],
            1 => [1, 0],
            2 => [0, 1],
            _ => [-1, 0],
        };
        let side = [-fwd[1], fwd[0]];
        let door_tile_inner = Point::new(center.x + side[0], center.y + side[1]);
        let door_tile_outer = Point::new(center.x + side[0] * 2, center.y + side[1] * 2);
        if !self.ground_is_walkable_without_stretcher(door_tile_inner)
            && !self.ground_is_walkable_without_stretcher(door_tile_outer)
        {
            return false;
        }
        for dy in -2..=2 {
            for dx in -2..=2 {
                let p = Point::new(center.x + dx, center.y + dy);
                if !p.in_bounds() {
                    return false;
                }
                let tile = self.base_tile(p);
                if matches!(
                    tile.terrain,
                    Terrain::Floor | Terrain::Water | Terrain::Rock | Terrain::Forest
                ) {
                    return false;
                }
                if matches!(
                    tile.feature,
                    Some(
                        Feature::Wall
                            | Feature::Door
                            | Feature::ParkedVehicle
                            | Feature::Supply
                            | Feature::Relay
                    )
                ) {
                    return false;
                }
                if !self.ground_is_walkable_without_stretcher(p) {
                    return false;
                }
                if let WorldSource::Region(region) = self.worldgen()
                    && (region.building_id_at(p).is_some()
                        || region.utility_at(p).is_some_and(|u| u.kind.blocks_ground()))
                {
                    return false;
                }
            }
        }
        true
    }

    fn road_facing_at(&self, center: Point) -> u8 {
        let ew = self.base_tile(Point::new(center.x + 1, center.y)).terrain == Terrain::Road
            || self.base_tile(Point::new(center.x - 1, center.y)).terrain == Terrain::Road;
        if ew { 1 } else { 0 }
    }

    fn find_clear_car_showcase_spot(&self) -> (Point, u8) {
        let origin = self.player;
        if let WorldSource::Region(region) = self.worldgen() {
            let center_chunk = origin.chunk();
            let mut bays: Vec<(u32, Point, u8)> = (-2..=2)
                .flat_map(|dy| {
                    (-2..=2)
                        .map(move |dx| ChunkCoord::new(center_chunk.x + dx, center_chunk.y + dy))
                })
                .flat_map(|coord| region.parking_bays_in_chunk(coord))
                .filter(|bay| bay.vehicle.is_none())
                .map(|bay| {
                    let dist = bay.center.x.abs_diff(origin.x) + bay.center.y.abs_diff(origin.y);
                    (dist, bay.center, forward_to_facing(bay.forward))
                })
                .collect();
            bays.sort_unstable_by_key(|&(dist, pt, _)| (dist, pt));
            for (_, center, facing) in bays {
                if self.is_clear_car_footprint(center, facing) {
                    return (center, facing);
                }
            }
        }

        for want_road in [true, false] {
            for r in 0..=64i32 {
                for dy in -r..=r {
                    for dx in -r..=r {
                        if dx.abs().max(dy.abs()) != r {
                            continue;
                        }
                        let p = Point::new(origin.x + dx, origin.y + dy);
                        if !p.in_bounds() {
                            continue;
                        }
                        let terrain = self.base_tile(p).terrain;
                        let matches_surface = if want_road {
                            terrain == Terrain::Road
                        } else {
                            terrain == Terrain::Pavement
                        };
                        if !matches_surface {
                            continue;
                        }
                        let facing = if terrain == Terrain::Road {
                            self.road_facing_at(p)
                        } else {
                            0
                        };
                        if self.is_clear_car_footprint(p, facing) {
                            return (p, facing);
                        }
                    }
                }
            }
        }

        (origin, 0)
    }

    fn at_service_fixture(&self) -> bool {
        self.activity().is_free()
    }

    pub fn player(&self) -> Point {
        self.player
    }

    pub fn first_outpost(&self) -> Point {
        self.generator.first_outpost()
    }

    pub fn supply(&self) -> Point {
        self.generator.supply()
    }

    pub fn relay(&self) -> Point {
        self.generator.relay()
    }

    pub fn supplies(&self) -> u32 {
        // Each looted cache contributes one supply. Activating the relay spends one.
        let available = self
            .emptied_caches
            .len()
            .saturating_sub(usize::from(self.relay_active));
        u32::try_from(available).unwrap_or(u32::MAX)
    }

    pub fn relay_active(&self) -> bool {
        self.relay_active
    }

    fn loading_bay_at(&self, point: Point) -> Option<&worldgen::regional::WorksLoadingBay> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        region.works_loading_bay_at(point)
    }

    fn reachable_loading_control(
        &self,
        point: Point,
    ) -> Option<&worldgen::regional::WorksLoadingBay> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let bay = region.works_loading_control_at(point)?;
        let [dx, dy] = bay.inward;
        (self.player_level == 0 && self.player == Point::new(point.x - dx, point.y - dy))
            .then_some(bay)
    }

    pub fn works_loading_control_in_reach(&self) -> Option<Point> {
        if self.player_level != 0 {
            return None;
        }
        [(0, -1), (1, 0), (0, 1), (-1, 0)]
            .into_iter()
            .map(|(dx, dy)| Point::new(self.player.x + dx, self.player.y + dy))
            .find(|&point| self.reachable_loading_control(point).is_some())
    }

    pub fn is_works_loading_action(&self, point: Point) -> bool {
        self.player_level == 0
            && (self.loading_bay_at(point).is_some()
                || self.reachable_loading_control(point).is_some())
    }

    fn ground_door_anchor(&self, point: Point) -> Point {
        self.loading_bay_at(point).map_or(point, |bay| bay.anchor)
    }

    pub fn door_open(&self, point: Point) -> bool {
        self.opened_doors.contains(&self.ground_door_anchor(point))
    }

    pub fn door_open_at(&self, position: StoreyPosition) -> bool {
        if position.level == 0 {
            self.door_open(position.point)
        } else {
            self.opened_storey_doors.contains(&position)
        }
    }

    pub fn open_storey_doors(&self) -> &BTreeSet<StoreyPosition> {
        &self.opened_storey_doors
    }

    pub(crate) fn floor_edge(&self, from: Point, to: Point, level: i8) -> Option<FloorEdge> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if region.version() < COMPACT_ATTACHED_REGION_GENERATOR_VERSION
            || !cardinal_neighbors(from, to)
        {
            return None;
        }
        // An occupied building supplies both its interior partitions and its exterior boundaries.
        if let Some(floor) = self.active_interior().and_then(|p| p.floor(level))
            && !floor.edges.is_empty()
            && (floor.cell(from).is_some() || floor.cell(to).is_some())
        {
            return floor.edge_between(from, to).copied();
        }
        let station = region
            .subway_station_on(StoreyPosition { point: from, level })
            .or_else(|| region.subway_station_on(StoreyPosition { point: to, level }));
        if let Some(station) = station {
            return station
                .building
                .resolved_storeys
                .as_deref()?
                .floor(level)?
                .edge_between(from, to)
                .copied();
        }
        if level == 0
            && self.base_tile(to).terrain != Terrain::Floor
            && self.base_tile(from).terrain != Terrain::Floor
        {
            return None;
        }
        region
            .hall_hotel_edge_between(from, to, level)
            .or_else(|| region.hotel_edge_between(from, to, level))
            .or_else(|| region.motel_edge_between(from, to, level))
            .or_else(|| region.studio_edge_between(from, to, level))
            .or_else(|| region.compact_edge_between(from, to, level))
    }

    fn generated_private_lock(&self, at: StoreyPosition) -> Option<(Point, bool)> {
        if !at.point.in_bounds() {
            return None;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if let Some(b) = region.hall_hotel_building_on(at.point, at.level) {
            return b.site.private_latch(self.seed(), at);
        }
        if let Some(b) = region.motel_building_on(at.point, at.level) {
            return Some((b.private_side_for_lock(at)?, b.initially_locked(at)));
        }
        if at.level == 1
            && region.version() >= worldgen::regional::SHARED_SHOP_GALLERY_REGION_GENERATOR_VERSION
        {
            if let Some(side) = self
                .active_shop_access()
                .and_then(|s| s.gallery_latch_side(at))
            {
                return Some((side, false));
            }
            // Loading a slot validates remote door edits before restoring the player's interior.
            if let Some(side) = region
                .building_id_at(at.point)
                .and_then(|id| region.shop_access_at(id))
                .and_then(|access| access.gallery_latch_side(at))
            {
                return Some((side, false));
            }
        }
        if at.level > 0
            && region.version() >= worldgen::regional::UPPER_FRONTAGE_REGION_GENERATOR_VERSION
        {
            use worldgen::furnishing::upper_home::private_latch;
            let inside = if let Some(b) = self.active_building_plan().filter(|b| {
                b.resolved_storeys
                    .as_ref()
                    .and_then(|s| s.floor(at.level))
                    .is_some_and(|f| f.cell(at.point).is_some())
            }) {
                private_latch(b, at)
            } else {
                region
                    .buildings_in_chunk(at.point.chunk())
                    .iter()
                    .find_map(|building| private_latch(building, at))
            };
            if let Some(inside) = inside {
                return Some((inside, false));
            }
        }
        if at.level != 0 {
            return region
                .hotel_building_on(at.point, at.level)?
                .site
                .private_latch(self.seed(), at);
        }
        None
    }

    /// Current state of a private latch, including edits restored from a save.
    pub fn door_locked_at(&self, at: StoreyPosition) -> bool {
        self.generated_private_lock(at)
            .is_some_and(|(_, locked)| locked ^ self.changed_door_locks.contains(&at))
    }

    /// Operate a closed private latch from the square on its interior side.
    pub fn toggle_door_lock(&mut self, target: Point) -> Option<bool> {
        if !self.activity().is_free() || !cardinal_neighbors(self.player, target) {
            return None;
        }
        let anchor = match self
            .floor_edge(self.player, target, self.player_level)
            .map(|edge| edge.kind)
        {
            Some(FloorEdgeKind::Door { anchor }) => anchor,
            None if (self.player_level == 1
                && self
                    .active_shop_access()
                    .is_some_and(|s| s.has_shared_gallery()))
                || self.active_building_plan().is_some_and(|b| {
                    worldgen::furnishing::upper_home::private_latch(
                        b,
                        StoreyPosition {
                            point: target,
                            level: self.player_level,
                        },
                    )
                    .is_some()
                }) =>
            {
                target
            }
            _ => return None,
        };
        let at = StoreyPosition {
            point: anchor,
            level: self.player_level,
        };
        let (inside, initial) = self.generated_private_lock(at)?;
        if self.player != inside || self.door_open_at(at) {
            return None;
        }
        let changed = self.changed_door_locks.insert(at);
        if !changed {
            self.changed_door_locks.remove(&at);
        }
        self.bump_scenery_revision();
        Some(initial ^ changed)
    }

    /// Unified private-latch lock/unlock for both active protagonist and autonomous NPCs
    /// standing on the interior side of a closed private latch.
    pub fn toggle_door_lock_for(&mut self, agent: agents::AgentId, target: Point) -> Option<bool> {
        if self.is_active_protagonist(agent) {
            return self.toggle_door_lock(target);
        }
        if !self.agents.is_alive(agent) || !self.actor_activity_of(agent).is_free() {
            return None;
        }
        let pos = self.agent_position(agent);
        if !cardinal_neighbors(pos.point, target) {
            return None;
        }
        let anchor = match self
            .floor_edge(pos.point, target, pos.level)
            .map(|edge| edge.kind)
        {
            Some(FloorEdgeKind::Door { anchor }) => anchor,
            _ => target,
        };
        let at = StoreyPosition {
            point: anchor,
            level: pos.level,
        };
        let (inside, initial) = self.generated_private_lock(at)?;
        if pos.point != inside || self.door_open_at(at) {
            return None;
        }
        let changed = self.changed_door_locks.insert(at);
        if !changed {
            self.changed_door_locks.remove(&at);
        }
        self.nav_grid.bump_epoch();
        self.bump_scenery_revision();
        Some(initial ^ changed)
    }

    pub fn edge_door_open(&self, from: Point, to: Point, level: i8) -> bool {
        matches!(self.floor_edge(from, to, level).map(|e| e.kind),
            Some(FloorEdgeKind::Door {anchor}) if self.door_open_at(StoreyPosition {point: anchor, level}))
    }

    /// Feature on a cardinal boundary, or the legacy tile feature at its destination.
    pub fn interaction_feature_between(&self, from: Point, to: Point) -> Option<Feature> {
        if !cardinal_neighbors(from, to) {
            return None;
        }
        match self
            .floor_edge(from, to, self.player_level)
            .map(|edge| edge.kind)
        {
            Some(FloorEdgeKind::Door { .. }) => Some(Feature::Door),
            Some(FloorEdgeKind::Wall | FloorEdgeKind::Window) => Some(Feature::Wall),
            None => self.tile_interaction_feature(to),
        }
    }

    /// For an adjacent target, include the boundary the player is facing.
    pub fn interaction_feature(&self, point: Point) -> Option<Feature> {
        if cardinal_neighbors(self.player, point) {
            self.interaction_feature_between(self.player, point)
        } else {
            self.tile_interaction_feature(point)
        }
    }

    fn tile_interaction_feature(&self, point: Point) -> Option<Feature> {
        if self.player_level == 0 {
            return self.tile(point).feature;
        }
        self.storey_door(
            self.active_storeys()?,
            StoreyPosition {
                point,
                level: self.player_level,
            },
        )
        .then_some(Feature::Door)
    }

    pub fn cache_empty(&self, point: Point) -> bool {
        self.emptied_caches.contains(&point)
    }

    /// The generated chunks currently kept in memory. Runtime edits live in the
    /// sandbox and can be queried with `tile`, `door_open` and `cache_empty`.
    pub fn resident(&self) -> &BTreeMap<ChunkCoord, Chunk> {
        &self.resident
    }

    fn raw_base_tile(&self, point: Point) -> Tile {
        self.resident
            .get(&point.chunk())
            .and_then(|chunk| chunk.tile(point))
            .unwrap_or_else(|| self.generator.tile(point))
    }

    fn base_tile(&self, point: Point) -> Tile {
        let tile = self.raw_base_tile(point);
        if let WorldSource::Region(region) = self.worldgen()
            && region.features().non_grid_towns
            && region
                .building_id_at(point)
                .is_some_and(|id| self.is_suppressed_legacy_building_id(id))
        {
            return Tile {
                terrain: Terrain::Grass,
                feature: None,
                elevation: tile.elevation,
            };
        }
        tile
    }

    /// Read the ground tile at any world coordinate, even when its chunk is unloaded.
    /// Legacy doors retain their tile feature for rendering. Use `can_step_between`
    /// to include physical boundaries on the player's current floor.
    pub fn tile(&self, point: Point) -> Tile {
        let mut tile = self.base_tile(point);
        if tile.feature == Some(Feature::Supply) && self.cache_empty(point) {
            tile.feature = None;
        }
        tile
    }

    /// Whether the player can occupy this tile. A door or wall may block a particular approach.
    pub fn is_walkable(&self, point: Point) -> bool {
        if self.player_level != 0 {
            if let Some((b, fx)) = &self.active_non_grid {
                return Self::non_grid_level_walkable(
                    b,
                    fx,
                    StoreyPosition {
                        point,
                        level: self.player_level,
                    },
                );
            }
            return self.active_storeys().is_some_and(|plan| {
                self.storey_is_walkable(
                    plan,
                    StoreyPosition {
                        point,
                        level: self.player_level,
                    },
                )
            });
        }
        self.ground_is_walkable(point)
    }

    fn ground_is_walkable(&self, point: Point) -> bool {
        self.ground_is_walkable_without_stretcher(point)
            && !self.stretcher_blocks_ground(point)
            && !self.market_cart_blocks_ground(point)
            && !self.grocery_handler_blocks_ground(point)
            && !self.preserves_market_blocks_ground(point)
    }

    fn ground_is_walkable_without_stretcher(&self, point: Point) -> bool {
        if !point.in_bounds()
            || self.airport_blocks_ground(point)
            || self.subway_blocks_walk(StoreyPosition { point, level: 0 })
            || self.is_blocked_by_non_grid_building(point)
        {
            return false;
        }
        if self.is_non_grid_door_or_interior(point) {
            return true;
        }
        let tile = self.tile(point);
        if tile.terrain != Terrain::Floor
            && self.is_raised_plaza_obstacle([point.x as f32, point.y as f32])
        {
            return false;
        }
        if tile.feature == Some(Feature::Door) && self.door_open(point) {
            return Tile {
                feature: None,
                ..tile
            }
            .walkable();
        }
        let bridged = self.is_bridge_tile(point);
        if matches!(self.worldgen(), WorldSource::Region(region)
            if region.features().pcg_v2 && !bridged && region.water_table_depth_cm(point) <= 0)
        {
            return false;
        }
        let ng_cleared = self.in_non_grid_cleared_area(point);
        let base_walkable = if bridged && tile.terrain == Terrain::Water {
            !matches!(
                tile.feature,
                Some(Feature::Wall | Feature::Door | Feature::ParkedVehicle)
            )
        } else if ng_cleared && tile.feature == Some(Feature::ParkedVehicle) {
            Tile {
                feature: None,
                ..tile
            }
            .walkable()
        } else {
            tile.walkable()
        };
        base_walkable
            && match tile.terrain {
                Terrain::Floor => !self.ground_detail_blocks(point),
                Terrain::Grass => {
                    !self.outdoor_fixture_blocks(point)
                        && (ng_cleared
                            || !matches!(self.worldgen(), WorldSource::Region(region)
                                if region.public_tree_at(point).is_some()))
                }
                _ => !self.outdoor_fixture_blocks(point),
            }
    }

    /// Passage across the specified boundary and occupancy of the destination on the current floor.
    pub fn can_step_between(&self, from: Point, to: Point) -> bool {
        self.activity().can_step()
            && (self.player_level != 0
                || (!self.bus_blocks_ground(to)
                    && !self.airport_link_blocks_ground(to)
                    && !self.airport_coach_blocks_ground(to)))
            && self.terrain_step_between(from, to)
            && !self.resident_at(StoreyPosition {
                point: to,
                level: self.player_level,
            })
    }

    pub(crate) fn terrain_step_between(&self, from: Point, to: Point) -> bool {
        (self.player_level != 0
            || (!self.stretcher_blocks_ground(to)
                && !self.market_cart_blocks_ground(to)
                && !self.grocery_handler_blocks_ground(to)
                && !self.preserves_market_blocks_ground(to)))
            && self.terrain_step_without_stretcher(from, to)
    }

    fn terrain_step_without_stretcher(&self, from: Point, to: Point) -> bool {
        if !cardinal_neighbors(from, to)
            || self.mill_guard_between(from, to)
            || self.bank_queue_blocks(from, to)
            || self.stair_side_blocks(from, to)
        {
            return false;
        }
        let seat_passage = if self.player_level == 0 {
            self.chair_passage(from, to)
        } else {
            None
        };
        if !seat_passage.unwrap_or_else(|| {
            if self.player_level == 0 {
                self.ground_is_walkable_without_stretcher(to)
            } else {
                self.is_walkable(to)
            }
        }) {
            return false;
        }
        if self.player_level == 0
            && self.base_tile(from).terrain != Terrain::Floor
            && self.base_tile(to).terrain != Terrain::Floor
            && self.is_raised_plaza_obstacle([
                (from.x + to.x) as f32 * 0.5,
                (from.y + to.y) as f32 * 0.5,
            ])
        {
            return false;
        }
        if self.player_level == 0 && !self.terrain_grade_allows_step(from, to) {
            return false;
        }
        match self
            .floor_edge(from, to, self.player_level)
            .map(|edge| edge.kind)
        {
            None => true,
            Some(FloorEdgeKind::Door { anchor }) => self.door_open_at(StoreyPosition {
                point: anchor,
                level: self.player_level,
            }),
            Some(FloorEdgeKind::Wall | FloorEdgeKind::Window) => false,
        }
    }

    /// Move by one cardinal step. Failed or noncardinal input leaves the player in place.
    pub fn step(&mut self, dx: i32, dy: i32) -> bool {
        if !matches!((dx, dy), (1, 0) | (-1, 0) | (0, 1) | (0, -1)) {
            return false;
        }
        let target = Point::new(self.player.x + dx, self.player.y + dy);
        if !self.can_step_between(self.player, target) {
            return false;
        }
        self.release_stretcher();
        self.move_player_to(target);
        true
    }

    fn move_player_to(&mut self, target: Point) {
        self.end_conversation();
        self.player = target;
        if matches!(
            self.activity,
            PlayerActivity::BedRest(_) | PlayerActivity::HomeActivity(_)
        ) {
            self.activity = PlayerActivity::Free;
        }
        if self.player_level == 0 {
            self.refresh_ground_interior();
        }
        self.update_hall_sight(true);
        self.sync_player_to_agent();
    }

    pub fn drive_step(&mut self, target: Point) -> bool {
        if self.driving_vehicle().is_some() {
            return self
                .drive_vehicle_step(target.x - self.player.x, target.y - self.player.y)
                .moved();
        }
        self.player_level == 0
            && self
                .player
                .x
                .abs_diff(target.x)
                .saturating_add(self.player.y.abs_diff(target.y))
                == 1
            && (matches!(
                self.base_tile(target).terrain,
                Terrain::Road | Terrain::Bridge
            ) || self.is_bridge_tile(target))
            && self.step(target.x - self.player.x, target.y - self.player.y)
    }

    /// Operate a feature under the player or on an orthogonally adjacent tile.
    /// Invalid or repeated actions leave existing state intact.
    pub fn interact(&mut self, target: Point) -> ActionResult {
        if !self.activity().can_interact_with_world()
            || !target.in_bounds()
            || u64::from(self.player.x.abs_diff(target.x))
                + u64::from(self.player.y.abs_diff(target.y))
                > 1
        {
            return ActionResult::OutOfReach;
        }

        if let Some(anchor) = self.reachable_loading_control(target).map(|bay| bay.anchor) {
            return self.toggle_door(anchor, true);
        }
        if let Some(result) = self.check_in_at(target) {
            return ActionResult::HotelCheckIn(result);
        }

        if target != self.player
            && let Some(edge) = self.floor_edge(self.player, target, self.player_level)
        {
            return match edge.kind {
                FloorEdgeKind::Door { anchor } => self.toggle_door(anchor, false),
                FloorEdgeKind::Wall | FloorEdgeKind::Window => ActionResult::NoFeature,
            };
        }
        let feature = if self.player_level == 0 {
            self.base_tile(target).feature
        } else {
            self.tile_interaction_feature(target)
        };
        if self.player_level != 0 && feature != Some(Feature::Door) {
            return ActionResult::OutOfReach;
        }
        match feature {
            Some(Feature::Door) => self.toggle_door(target, true),
            Some(Feature::Supply) => {
                if self.emptied_caches.insert(target) {
                    self.bump_scenery_revision();
                    ActionResult::SupplyCollected
                } else {
                    ActionResult::EmptyCache
                }
            }
            Some(Feature::Relay) => {
                if self.relay_active {
                    ActionResult::AlreadyActive
                } else if self.supplies() == 0 {
                    ActionResult::NeedsSupply
                } else {
                    self.relay_active = true;
                    self.bump_scenery_revision();
                    ActionResult::RelayActivated
                }
            }
            Some(Feature::Wall | Feature::ParkedVehicle) | None => ActionResult::NoFeature,
        }
    }

    fn toggle_door(&mut self, target: Point, occupies_tile: bool) -> ActionResult {
        self.toggle_door_at(
            StoreyPosition {
                point: target,
                level: self.player_level,
            },
            occupies_tile,
        )
    }

    fn door_tile_obstructed(&self, position: StoreyPosition, include_actors: bool) -> bool {
        let ground_blocker = position.level == 0
            && (self.stretcher_blocks_ground(position.point)
                || self.grocery_handler_blocks_ground(position.point)
                || self.preserves_market_blocks_ground(position.point)
                || self.market_cart_blocks_ground(position.point));
        let actor_blocker = include_actors
            && ((self.player_level == position.level && position.point == self.player)
                || self.resident_at(position));
        ground_blocker || actor_blocker
    }

    fn toggle_door_at(&mut self, position: StoreyPosition, occupies_tile: bool) -> ActionResult {
        let target = position.point;
        let open = self.door_open_at(position);
        if !open && self.door_locked_at(position) && !self.unlock_hotel_suite(position) {
            return ActionResult::DoorLocked;
        }
        let bay = (position.level == 0)
            .then(|| self.loading_bay_at(target))
            .flatten();
        if open {
            let blocked = bay.map_or_else(
                || self.door_tile_obstructed(position, occupies_tile),
                |bay| {
                    bay.leaves.into_iter().any(|point| {
                        self.door_tile_obstructed(
                            StoreyPosition {
                                point,
                                level: position.level,
                            },
                            occupies_tile,
                        )
                    }) || self.loading_bay_freight_busy(bay.anchor)
                },
            );
            if blocked {
                return ActionResult::DoorOccupied;
            }
        }
        let ground = bay.map_or(target, |bay| bay.anchor);
        match (position.level, open) {
            (0, false) => self.opened_doors.insert(ground),
            (0, true) => self.opened_doors.remove(&ground),
            (_, false) => self.opened_storey_doors.insert(position),
            (_, true) => self.opened_storey_doors.remove(&position),
        };
        self.update_hall_sight(true);
        self.nav_grid.bump_epoch();
        if open {
            ActionResult::DoorClosed
        } else {
            ActionResult::DoorOpened
        }
    }

    /// Unified per-door open/close verb for BOTH protagonist and autonomous NPCs (`dist <= 1`),
    /// honoring private locks (unlocking only when `unlock_if_owner` is set and the actor owns
    /// the dwelling or is exiting from inside) and registering NPC-opened doors with
    /// `DoorwayQueueManager` for polite auto-close.
    pub fn operate_door_for(
        &mut self,
        agent: agents::AgentId,
        target: Point,
        unlock_if_owner: bool,
    ) -> ActionResult {
        if self.is_active_protagonist(agent) && !unlock_if_owner {
            return self.interact(target);
        }
        let pos = self.agent_position(agent);
        if !target.in_bounds()
            || pos
                .point
                .x
                .abs_diff(target.x)
                .saturating_add(pos.point.y.abs_diff(target.y))
                > 1
        {
            return ActionResult::OutOfReach;
        }
        let (door_pos, occupies_tile) = if target != pos.point
            && let Some(FloorEdgeKind::Door { anchor }) = self
                .floor_edge(pos.point, target, pos.level)
                .map(|e| e.kind)
        {
            (
                StoreyPosition {
                    point: anchor,
                    level: pos.level,
                },
                false,
            )
        } else if pos.level == 0 && self.base_tile(target).feature == Some(Feature::Door) {
            (
                StoreyPosition {
                    point: target,
                    level: 0,
                },
                true,
            )
        } else if pos.level != 0 {
            (
                StoreyPosition {
                    point: target,
                    level: pos.level,
                },
                false,
            )
        } else {
            return ActionResult::NoFeature;
        };

        let is_open = self.door_open_at(door_pos);
        if !is_open && self.door_locked_at(door_pos) {
            let cur_bldg = self.effective_building_id_at(pos.point);
            let door_bldg = self.effective_building_id_at(door_pos.point);
            let owns_home = self.household_of(agent).is_some_and(|h| {
                door_bldg == Some(h.building)
                    || h.building == door_pos.point
                    || door_pos
                        .point
                        .x
                        .abs_diff(h.building.x)
                        .saturating_add(door_pos.point.y.abs_diff(h.building.y))
                        <= 10
            });
            let exiting_inside = cur_bldg.is_some() && cur_bldg == door_bldg;
            if unlock_if_owner && (owns_home || exiting_inside) {
                if !self.changed_door_locks.insert(door_pos) {
                    self.changed_door_locks.remove(&door_pos);
                }
            } else if !self.unlock_hotel_suite(door_pos) {
                return ActionResult::DoorLocked;
            }
        }
        let res = self.toggle_door_at(door_pos, occupies_tile);
        if res == ActionResult::DoorOpened && !self.is_active_protagonist(agent) {
            self.tiers.doors.mark_opened_by_npc(door_pos);
        }
        res
    }

    fn try_open_door_point_inner(&mut self, pt: Point, allow_home_unlock: bool) -> bool {
        if !pt.in_bounds() {
            return false;
        }
        let anchor = self.ground_door_anchor(pt);
        let at = StoreyPosition {
            point: anchor,
            level: 0,
        };
        if self.door_locked_at(at) {
            if !allow_home_unlock {
                return false;
            }
            if !self.changed_door_locks.insert(at) {
                self.changed_door_locks.remove(&at);
            }
        }
        if self.opened_doors.contains(&anchor) {
            return false;
        }
        self.opened_doors.insert(anchor);
        true
    }

    fn try_open_door_pos_inner(&mut self, at: StoreyPosition, allow_home_unlock: bool) -> bool {
        if at.level == 0 {
            return self.try_open_door_point_inner(at.point, allow_home_unlock);
        }
        if !at.point.in_bounds() {
            return false;
        }
        if self.door_locked_at(at) {
            if !allow_home_unlock {
                return false;
            }
            if !self.changed_door_locks.insert(at) {
                self.changed_door_locks.remove(&at);
            }
        }
        if self.opened_storey_doors.contains(&at) {
            return false;
        }
        self.opened_storey_doors.insert(at);
        true
    }

    /// Per-door opening for an adjacent (`dist <= 1`) Tier 0/1 actor navigating through a door
    /// threshold (retires the legacy floor-wide `opened_home_floors`/`opened_interior_floors`
    /// batch opener!). Opens only doors immediately adjacent to `pos`, unlocking ONLY the actor's
    /// own home door (`home_building`) or when exiting from inside, and marks opened doors with
    /// `DoorwayQueueManager` for polite auto-close once clear.
    pub(crate) fn open_unlocked_doors_for_agent(
        &mut self,
        pos: StoreyPosition,
        nav_target: StoreyPosition,
        home_building: Point,
    ) -> bool {
        let mut opened_any = false;
        let cur_bldg = self.effective_building_id_at(pos.point);
        let near_home = cur_bldg == Some(home_building)
            || self.effective_building_id_at(nav_target.point) == Some(home_building)
            || pos
                .point
                .x
                .abs_diff(home_building.x)
                .saturating_add(pos.point.y.abs_diff(home_building.y))
                <= 6;

        if pos.level == 0 && self.tile(pos.point).feature == Some(Feature::Door) {
            let anchor = self.ground_door_anchor(pos.point);
            let door_at = StoreyPosition {
                point: anchor,
                level: 0,
            };
            let is_home_or_exit =
                near_home || cur_bldg == Some(home_building) || cur_bldg.is_some();
            if self.try_open_door_point_inner(pos.point, is_home_or_exit) {
                self.tiers.doors.mark_opened_by_npc(door_at);
                opened_any = true;
            }
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let nb = Point::new(pos.point.x + dx, pos.point.y + dy);
            let nb_bldg = self.effective_building_id_at(nb);
            let is_home_or_exit = near_home
                || nb_bldg == Some(home_building)
                || cur_bldg == Some(home_building)
                || (cur_bldg.is_some() && cur_bldg == nb_bldg);
            if pos.level == 0 && self.tile(nb).feature == Some(Feature::Door) {
                let anchor = self.ground_door_anchor(nb);
                let door_at = StoreyPosition {
                    point: anchor,
                    level: 0,
                };
                if self.try_open_door_point_inner(nb, is_home_or_exit) {
                    self.tiers.doors.mark_opened_by_npc(door_at);
                    opened_any = true;
                }
            }
            if let Some(FloorEdgeKind::Door { anchor }) =
                self.floor_edge(pos.point, nb, pos.level).map(|e| e.kind)
            {
                let door_at = StoreyPosition {
                    point: anchor,
                    level: pos.level,
                };
                if self.try_open_door_pos_inner(door_at, is_home_or_exit) {
                    self.tiers.doors.mark_opened_by_npc(door_at);
                    opened_any = true;
                }
            }
        }

        if opened_any {
            self.nav_grid.bump_epoch();
        }
        opened_any
    }

    /// Keep chunks inside a square around the player's chunk. Eviction is immediate,
    /// and generation is limited to the supplied number of chunks in this call.
    pub fn update_stream(&mut self, budget: usize) -> StreamDelta {
        self.update_stream_ahead(budget, None, None)
    }

    /// Retain the normal visual window plus a 2D forward prefetch cone (`+6` chunks along
    /// cardinal OR diagonal 8-way headings) so diagonal highways never invert prefetch direction.
    pub fn update_stream_ahead(
        &mut self,
        budget: usize,
        ahead: Option<Point>,
        deadline: Option<Instant>,
    ) -> StreamDelta {
        let center = self.player.chunk();
        let lead = ahead.map_or((0, 0), |point| {
            let dx = i64::from(point.x) - i64::from(self.player.x);
            let dy = i64::from(point.y) - i64::from(self.player.y);
            let ax = dx.abs();
            let ay = dy.abs();
            if ax == 0 && ay == 0 {
                (0, 0)
            } else if ax * 5 >= ay * 2 && ay * 5 >= ax * 2 {
                (dx.signum() as i32, dy.signum() as i32)
            } else if ax >= ay {
                (dx.signum() as i32, 0)
            } else {
                (0, dy.signum() as i32)
            }
        });
        let mut delta = StreamDelta::default();
        let mut evicted_chunks: Vec<(ChunkCoord, Chunk)> = Vec::new();
        let mut to_remove: Vec<ChunkCoord> = Vec::new();
        for &coord in self.resident.keys() {
            if !chunk_retained_for_stream(coord, center, lead) {
                to_remove.push(coord);
            }
        }
        for coord in to_remove {
            if let Some(chunk) = self.resident.remove(&coord) {
                delta.removals.push(coord);
                evicted_chunks.push((coord, chunk));
            }
        }
        if self.farcamp_wave.is_some() && !evicted_chunks.is_empty() {
            for (coord, chunk) in evicted_chunks {
                let (scar_energy, forage_kg, flow_units) =
                    self.sample_chunk_wilderness_fold_inputs(coord, Some(&chunk));
                if let Err(err) =
                    self.fold_wilderness_chunk(coord, scar_energy, forage_kg, flow_units)
                {
                    debug_assert!(
                        false,
                        "P21 fold_wilderness_chunk contract violation at {coord:?}: {err}"
                    );
                }
            }
        }

        if budget == 0 {
            return delta;
        }
        let mut pending = Vec::with_capacity(MAX_DRIVE_CHUNKS);
        let min_x = -STREAM_RADIUS + lead.0.min(0) * 2;
        let max_x = STREAM_RADIUS + lead.0.max(0) * 2;
        let min_y = -STREAM_RADIUS + lead.1.min(0) * 2;
        let max_y = STREAM_RADIUS + lead.1.max(0) * 2;
        for dy in min_y..=max_y {
            for dx in min_x..=max_x {
                let Some(range) = stream_range(dx, dy, lead) else {
                    continue;
                };
                let coord = ChunkCoord::new(center.x + dx, center.y + dy);
                let origin = coord.origin();
                if !self.generator.contains_chunk(origin) || self.resident.contains_key(&coord) {
                    continue;
                }
                pending.push((range, dx.abs() + dy.abs(), coord));
            }
        }
        pending.sort_unstable();
        const SYNC_CHUNK_GUARD: Duration = Duration::from_micros(500);
        for (_, _, coord) in pending.into_iter().take(budget) {
            if deadline.is_some_and(|limit| {
                limit.saturating_duration_since(Instant::now()) < SYNC_CHUNK_GUARD
            }) {
                break;
            }
            self.resident.insert(coord, self.generator.chunk(coord));
            delta.loaded.push(coord);
        }
        if self.farcamp_wave.is_some() && !delta.loaded.is_empty() {
            let now_secs = self.inhabitant_tick() as f64 * WORLD_TICK.as_secs_f64();
            let loaded = delta.loaded.clone();
            for coord in loaded {
                if let Err(err) = self.unfold_wilderness_chunk(coord, now_secs) {
                    debug_assert!(
                        false,
                        "P21 unfold_wilderness_chunk contract violation at {coord:?}: {err}"
                    );
                }
            }
        }
        delta
    }

    /// True if the chunk at `coord` is already cached in `self.resident`.
    pub fn has_resident_chunk(&self, coord: ChunkCoord) -> bool {
        self.resident.contains_key(&coord)
    }

    /// Return missing in-bounds chunk coordinates within `radius` of `center`,
    /// ordered nearest-first so off-thread workers can generate them without
    /// blocking the main frame.
    pub fn missing_resident_chunks_around(
        &self,
        center: ChunkCoord,
        radius: i32,
    ) -> Vec<ChunkCoord> {
        if radius < 0 {
            return Vec::new();
        }
        let mut missing = Vec::new();
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let coord = ChunkCoord::new(center.x + dx, center.y + dy);
                if self.generator.contains_chunk(coord.origin())
                    && !self.resident.contains_key(&coord)
                {
                    let ring = dx.abs().max(dy.abs());
                    let manhattan = dx.abs() + dy.abs();
                    missing.push((ring, manhattan, coord));
                }
            }
        }
        missing.sort_unstable_by_key(|&(ring, manhattan, coord)| (ring, manhattan, coord));
        missing.into_iter().map(|(_, _, coord)| coord).collect()
    }

    /// Commit an asynchronously generated `Chunk` into `self.resident` if in-bounds.
    pub fn insert_resident_chunk(&mut self, coord: ChunkCoord, chunk: Chunk) {
        if self.generator.contains_chunk(coord.origin()) {
            self.resident.entry(coord).or_insert(chunk);
        }
    }

    pub fn cached_interior_count(&self) -> usize {
        self.interior_lru.len() + usize::from(self.interior.is_some())
    }

    pub fn cached_nav_chunk_count(&self) -> usize {
        self.nav_grid.cached_chunk_count()
    }

    /// Build or fetch a 576 B/chunk bitset `NavGridChunk` at `(coord, level)` and store it in the 512-cap LRU.
    pub fn build_nav_chunk(&mut self, coord: ChunkCoord, level: i8) -> nav::NavGridChunk {
        if let Some(cached) = self.nav_grid.get_chunk(coord, level) {
            return cached.clone();
        }
        let mut chunk = nav::NavGridChunk::default();
        let origin = coord.origin();
        let saved_level = self.player_level;
        self.player_level = level;
        for ly in 0..CHUNK_SIZE as usize {
            for lx in 0..CHUNK_SIZE as usize {
                let pt = Point::new(origin.x + lx as i32, origin.y + ly as i32);
                if !pt.in_bounds() {
                    continue;
                }
                let mut bits = 0u8;
                let tile = self.tile(pt);
                if level == 0 {
                    if matches!(tile.terrain, Terrain::Road | Terrain::Bridge) {
                        bits |= nav::TILE_ROAD;
                    }
                    if tile.terrain == Terrain::Floor {
                        bits |= nav::TILE_INDOOR;
                    }
                    if tile.feature == Some(Feature::Door) {
                        bits |= nav::TILE_DOORWAY;
                    }
                } else {
                    bits |= nav::TILE_INDOOR;
                }
                if self.is_walkable(pt) {
                    bits |= nav::TILE_WALKABLE;
                }
                for (dx, dy, edge_bit) in nav::DIRS {
                    let nb = Point::new(pt.x + dx, pt.y + dy);
                    if self.terrain_step_between(pt, nb) {
                        bits |= edge_bit;
                    }
                }
                chunk.set_bits(lx, ly, bits);
            }
        }
        self.player_level = saved_level;
        self.nav_grid.insert_chunk(coord, level, chunk.clone());
        chunk
    }

    /// Non-grid building entry rule:
    /// - `None` when `to` is not a `NonGridBuilding` door/interior (or `non_grid_towns` is off).
    /// - `Some(true)` when `from` is already inside the SAME building OR `goal` targets that building.
    /// - `Some(false)` when an outdoor passer-by (or neighbor building occupant) would barge into
    ///   a non-target `NonGridBuilding` (prevents 12鑴?2 U-shaped cul-de-sac traps!).
    #[inline]
    fn non_grid_entry_allowed(&self, from: Point, to: Point, goal: Point) -> Option<bool> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if !region.features().non_grid_towns {
            return None;
        }
        let to_ng = region.non_grid_building_at_door_or_interior(to)?;
        if self.is_blocked_by_non_grid_building(to) {
            return Some(false);
        }
        let from_same = region
            .non_grid_building_at_door_or_interior(from)
            .is_some_and(|b| b.id == to_ng.id);
        if from_same {
            return Some(true);
        }
        let goal_ng_id = region
            .non_grid_building_at_door_or_interior(goal)
            .map(|b| b.id);
        if goal_ng_id == Some(to_ng.id) {
            return Some(true);
        }
        // Escape guard for tight 1-tile outdoor alley pockets surrounded on 3 sides by solid
        // OBB walls and on the 4th by a non-target building door: if `from` has 0 passable
        // non-building cardinal exits, allow stepping through `to` so no citizen gets trapped!
        let has_non_building_exit = nav::grid::DIRS.iter().any(|&(ox, oy, _)| {
            let nb = Point::new(from.x + ox, from.y + oy);
            if nb == to || !nb.in_bounds() || self.is_blocked_by_non_grid_building(nb) {
                return false;
            }
            if matches!(self.base_tile(nb).terrain, Terrain::Water | Terrain::Rock) {
                return false;
            }
            region
                .non_grid_building_at_door_or_interior(nb)
                .is_none_or(|b| goal_ng_id == Some(b.id))
        });
        Some(!has_non_building_exit)
    }

    /// Shared ground-floor pedestrian step cost used consistently by BOTH `step_crowd_tiers`
    /// and routine routing (guarantees 1:1 agreement across building thresholds).
    pub(crate) fn agent_ground_step_cost(&self, from: Point, to: Point) -> Option<u32> {
        self.agent_ground_step_cost_for_goal(from, to, to)
    }

    /// Cached per-chunk `(crosswalks, curb_car_obbs)` for `v400` non-grid towns (static immutable
    /// geometry in a 512-chunk `Sync`-safe LRU so A*, door-connectivity BFS, and `step_crowd_tiers`
    /// never recompute `nav_topology` per tile or per tick).
    fn cached_non_grid_nav_chunk(
        &self,
        region: &worldgen::regional::RegionalWorld,
        coord: ChunkCoord,
    ) -> std::sync::Arc<NonGridNavChunkData> {
        {
            let mut cache = self.non_grid_nav_cache.lock();
            if let Some(hit) = cache.get(&coord) {
                return std::sync::Arc::clone(hit);
            }
        }
        let cws = worldgen::regional::nav_topology::non_grid_crosswalks_in_chunk(region, coord);
        let cars: Vec<_> =
            worldgen::regional::nav_topology::non_grid_static_obstacles_in_chunk(region, coord)
                .into_iter()
                .filter(|o| {
                    o.kind == worldgen::regional::nav_topology::StaticObstacleKind::CurbCarObb
                })
                .collect();
        let entry = std::sync::Arc::new((cws, cars));
        let mut cache = self.non_grid_nav_cache.lock();
        cache.insert(coord, std::sync::Arc::clone(&entry));
        entry
    }

    /// True if `pt` lies inside a deterministic `v400` zebra crosswalk zone.
    fn is_crosswalk_point_uncached(&self, pt: Point) -> bool {
        let WorldSource::Region(region) = self.worldgen() else {
            return false;
        };
        if !region.features().non_grid_towns {
            return false;
        }
        let entry = self.cached_non_grid_nav_chunk(region, pt.chunk());
        if entry.0.is_empty() {
            return false;
        }
        let wx = f64::from(pt.x) + 0.5;
        let wz = f64::from(pt.y) + 0.5;
        entry.0.iter().any(|cw| cw.contains(wx, wz, 0.5))
    }

    /// True if `pt` falls inside a deterministic `v400` curb-car OBB.
    fn is_curb_car_point_uncached(&self, pt: Point) -> bool {
        let WorldSource::Region(region) = self.worldgen() else {
            return false;
        };
        if !region.features().non_grid_towns {
            return false;
        }
        let entry = self.cached_non_grid_nav_chunk(region, pt.chunk());
        if entry.1.is_empty() {
            return false;
        }
        let wx = f64::from(pt.x) + 0.5;
        let wz = f64::from(pt.y) + 0.5;
        entry.1.iter().any(|obs| obs.contains_padded(wx, wz, 0.20))
    }

    /// Core ground-floor step cost shared by `actor_step_cost`, `agent_ground_step_cost_for_goal`,
    /// and `step_crowd_tiers` (enforcing rotated OBBs, walkable grades, raised plazas, unlocked or
    /// owner-accessible doors, parked/curb vehicles, moving transit, and crosswalk cost bonuses).
    #[allow(clippy::too_many_arguments)]
    fn ground_step_cost_core(
        &self,
        agent: Option<agents::AgentId>,
        from: Point,
        to: Point,
        goal: Point,
        crosswalk_hint: Option<bool>,
        curb_car_hint: Option<bool>,
        door_open_override: Option<bool>,
    ) -> Option<u32> {
        if !cardinal_neighbors(from, to) || self.is_blocked_by_non_grid_building(to) {
            return None;
        }
        if let Some(allowed) = self.non_grid_entry_allowed(from, to, goal) {
            return allowed.then_some(nav::SIDEWALK_BASE_STEP_COST);
        }
        if matches!(self.worldgen(), WorldSource::Region(region)
            if region.features().non_grid_towns
                && region
                    .non_grid_building_at_door_or_interior(from)
                    .is_some_and(|b| b.approach_world == to))
            && !matches!(self.base_tile(to).terrain, Terrain::Water | Terrain::Rock)
        {
            return Some(nav::SIDEWALK_BASE_STEP_COST);
        }

        let from_bldg = self.effective_building_id_at(from);
        let to_bldg = self.effective_building_id_at(to);
        let outdoors_both = from_bldg.is_none()
            && to_bldg.is_none()
            && !self.is_non_grid_door_or_interior(from)
            && !self.is_non_grid_door_or_interior(to);

        // Enforce walkable terrain grade and raised-plaza obstacles on outdoor steps.
        if outdoors_both {
            let ng_cleared = self.in_non_grid_cleared_area(to);
            if ng_cleared {
                // Fast zero-`self.tile()` path inside `v400` non-grid cleared areas (where streets
                // are already `<= 8%` grade-clamped by `surface_height.rs` and no legacy grid
                // buildings/doors exist).
                let terrain = self.base_tile(to).terrain;
                let bridged = terrain == Terrain::Bridge || self.is_bridge_tile(to);
                if !bridged {
                    if matches!(terrain, Terrain::Water | Terrain::Rock) {
                        return None;
                    }
                    if matches!(
                        self.worldgen(),
                        WorldSource::Region(region)
                            if region.features().pcg_v2 && region.water_table_depth_cm(to) <= 0
                    ) {
                        return None;
                    }
                }
                if self.outdoor_fixture_blocks(to)
                    || self.is_raised_plaza_obstacle([to.x as f32, to.y as f32])
                    || self.is_raised_plaza_obstacle([
                        (from.x + to.x) as f32 * 0.5,
                        (from.y + to.y) as f32 * 0.5,
                    ])
                    || self.bus_blocks_ground(to)
                    || self.airport_link_blocks_ground(to)
                    || self.airport_coach_blocks_ground(to)
                {
                    return None;
                }
                let mut escaping_vehicle = false;
                if to != goal {
                    if self.parking.vehicle_at(to).is_some() {
                        self.parking.vehicle_at(from)?;
                        escaping_vehicle = true;
                    }
                    let to_in_curb =
                        curb_car_hint.unwrap_or_else(|| self.is_curb_car_point_uncached(to));
                    if to_in_curb {
                        if !self.is_curb_car_point_uncached(from) {
                            return None;
                        }
                        escaping_vehicle = true;
                    }
                }
                if escaping_vehicle {
                    return Some(nav::ROADWAY_PENALTY_STEP_COST);
                }
                let in_ng_vehicle_lane = matches!(
                    self.worldgen(),
                    WorldSource::Region(region) if region.point_inside_non_grid_vehicle_lane(to)
                );
                if (terrain == Terrain::Road || in_ng_vehicle_lane) && !bridged {
                    let on_crosswalk =
                        crosswalk_hint.unwrap_or_else(|| self.is_crosswalk_point_uncached(to));
                    return Some(if on_crosswalk {
                        nav::SIDEWALK_BASE_STEP_COST
                    } else {
                        nav::ROADWAY_PENALTY_STEP_COST
                    });
                }
                if matches!(
                    terrain,
                    Terrain::Pavement | Terrain::Floor | Terrain::Bridge
                ) || bridged
                {
                    return Some(nav::SIDEWALK_BASE_STEP_COST);
                }
                return Some(nav::SIDEWALK_BASE_STEP_COST + 1);
            }
            if !self.terrain_grade_allows_step(from, to) {
                return None;
            }
            if self.is_raised_plaza_obstacle([to.x as f32, to.y as f32])
                || self.is_raised_plaza_obstacle([
                    (from.x + to.x) as f32 * 0.5,
                    (from.y + to.y) as f32 * 0.5,
                ])
            {
                return None;
            }
            // Enforce moving buses / airport links / coaches on ALL outdoor steps!
            if self.bus_blocks_ground(to)
                || self.airport_link_blocks_ground(to)
                || self.airport_coach_blocks_ground(to)
            {
                return None;
            }
            // Enforce parked vehicles & deterministic curb-car OBBs unless targeting the car
            // itself or already standing inside one (never imprison actors with 0 exits!).
            let mut escaping_vehicle = false;
            if to != goal {
                if self.parking.vehicle_at(to).is_some() {
                    self.parking.vehicle_at(from)?;
                    escaping_vehicle = true;
                }
                let to_in_curb =
                    curb_car_hint.unwrap_or_else(|| self.is_curb_car_point_uncached(to));
                if to_in_curb {
                    if !self.is_curb_car_point_uncached(from) {
                        return None;
                    }
                    escaping_vehicle = true;
                }
            }
            if escaping_vehicle {
                return Some(nav::ROADWAY_PENALTY_STEP_COST);
            }
        }

        // Check per-door cost: open door = base cost, closed unlocked (or owner/exit) door = +1,
        // stranger's locked door = impassable.
        let mut closed_door_penalty = 0u32;
        let to_tile = self.tile(to);
        let is_ground_door = to_tile.feature == Some(Feature::Door);
        let edge_kind = self.floor_edge(from, to, 0).map(|e| e.kind);
        if matches!(edge_kind, Some(FloorEdgeKind::Wall | FloorEdgeKind::Window)) {
            return None;
        }
        if is_ground_door || matches!(edge_kind, Some(FloorEdgeKind::Door { .. })) {
            let door_anchor = match edge_kind {
                Some(FloorEdgeKind::Door { anchor }) => anchor,
                _ => self.ground_door_anchor(to),
            };
            let door_sp = StoreyPosition {
                point: door_anchor,
                level: 0,
            };
            let is_open = door_open_override.unwrap_or_else(|| self.door_open_at(door_sp));
            if !is_open {
                let locked = self.door_locked_at(door_sp);
                if locked {
                    let exiting_same = from_bldg.is_some() && from_bldg == to_bldg;
                    let goal_inside = to_bldg.is_some()
                        && (self.effective_building_id_at(goal) == to_bldg || goal == to);
                    let owner_ok = agent.is_none_or(|aid| {
                        self.household_of(aid).is_some_and(|h| {
                            to_bldg == Some(h.building)
                                || door_anchor
                                    .x
                                    .abs_diff(h.building.x)
                                    .saturating_add(door_anchor.y.abs_diff(h.building.y))
                                    <= 10
                        })
                    });
                    if !(exiting_same || (goal_inside && owner_ok)) {
                        return None;
                    }
                }
                closed_door_penalty = 1;
            }
        }

        let passable =
            if self.in_non_grid_cleared_area(to) && from_bldg.is_none() && to_bldg.is_none() {
                !matches!(
                    self.base_tile(to).terrain,
                    worldgen::Terrain::Water | worldgen::Terrain::Rock
                ) && !self.outdoor_fixture_blocks(to)
            } else if from_bldg.is_none() && to_bldg.is_none() {
                let feat_ok = to_tile.feature.is_none()
                    || (is_ground_door && closed_door_penalty <= 1)
                    || (to_tile.feature == Some(Feature::ParkedVehicle)
                        && self.in_non_grid_cleared_area(to));
                !matches!(
                    to_tile.terrain,
                    worldgen::Terrain::Water | worldgen::Terrain::Floor
                ) && feat_ok
                    && !self.outdoor_fixture_blocks(to)
            } else if is_ground_door || matches!(edge_kind, Some(FloorEdgeKind::Door { .. })) {
                !self.bus_blocks_ground(to)
                    && !self.airport_link_blocks_ground(to)
                    && !self.airport_coach_blocks_ground(to)
                    && !self.mill_guard_between(from, to)
                    && !self.bank_queue_blocks(from, to)
                    && !self.stair_side_blocks(from, to)
                    && !matches!(
                        self.base_tile(to).terrain,
                        worldgen::Terrain::Water | worldgen::Terrain::Rock
                    )
            } else if self.player_level == 0 {
                !self.bus_blocks_ground(to)
                    && !self.airport_link_blocks_ground(to)
                    && !self.airport_coach_blocks_ground(to)
                    && self.terrain_step_between(from, to)
            } else {
                !matches!(to_tile.terrain, worldgen::Terrain::Water)
            };
        if !passable {
            return None;
        }
        let terrain = self.base_tile(to).terrain;
        let in_ng_vehicle_lane = matches!(
            self.worldgen(),
            WorldSource::Region(region) if region.point_inside_non_grid_vehicle_lane(to)
        );
        if (terrain == Terrain::Road || in_ng_vehicle_lane) && !self.is_bridge_tile(to) {
            let on_crosswalk =
                crosswalk_hint.unwrap_or_else(|| self.is_crosswalk_point_uncached(to));
            let base = if on_crosswalk {
                nav::SIDEWALK_BASE_STEP_COST
            } else {
                nav::ROADWAY_PENALTY_STEP_COST
            };
            return Some(base + closed_door_penalty);
        }
        if matches!(
            terrain,
            Terrain::Pavement | Terrain::Floor | Terrain::Bridge
        ) {
            return Some(nav::SIDEWALK_BASE_STEP_COST + closed_door_penalty);
        }
        Some(nav::SIDEWALK_BASE_STEP_COST + 1 + closed_door_penalty)
    }

    /// Canonical actor step cost shared identically by BOTH protagonist & NPCs, enforcing
    /// OBBs, walkable grades, raised plazas, doors, parked/curb cars, moving transit, and crosswalks.
    pub fn actor_step_cost(
        &self,
        agent: agents::AgentId,
        from: Point,
        to: Point,
        goal: Point,
    ) -> Option<u32> {
        let level = self.agent_position(agent).level;
        if level == 0 {
            return self.ground_step_cost_core(Some(agent), from, to, goal, None, None, None);
        }
        if !cardinal_neighbors(from, to) {
            return None;
        }
        if level > 0
            && let WorldSource::Region(region) = self.worldgen()
            && region.features().non_grid_towns
            && let Some(from_b) = region.non_grid_building_at_door_or_interior(from)
        {
            let same_walkable = region
                .non_grid_building_at_door_or_interior(to)
                .is_some_and(|to_b| to_b.id == from_b.id)
                && !self.is_blocked_by_non_grid_building(to);
            return same_walkable.then_some(nav::SIDEWALK_BASE_STEP_COST);
        }
        let edge_kind = self.floor_edge(from, to, level).map(|e| e.kind);
        if matches!(edge_kind, Some(FloorEdgeKind::Wall | FloorEdgeKind::Window)) {
            return None;
        }
        if let Some(FloorEdgeKind::Door { anchor }) = edge_kind {
            let door_sp = StoreyPosition {
                point: anchor,
                level,
            };
            if !self.door_open_at(door_sp) && self.door_locked_at(door_sp) {
                let owns_home = self
                    .household_of(agent)
                    .is_some_and(|h| self.effective_building_id_at(anchor) == Some(h.building));
                if !owns_home {
                    return None;
                }
            }
            return Some(nav::SIDEWALK_BASE_STEP_COST + u32::from(!self.door_open_at(door_sp)));
        }
        let passable = if level == self.player_level {
            self.terrain_step_between(from, to)
        } else {
            !matches!(self.tile(to).terrain, worldgen::Terrain::Water)
        };
        passable.then_some(nav::SIDEWALK_BASE_STEP_COST)
    }

    /// Unified smooth 2D hierarchical path planner (`nav::router::UnifiedPathRouter`) shared
    /// identically by BOTH protagonist click-to-move/auto-walk and autonomous NPCs.
    pub fn route_actor_smooth_2d(
        &mut self,
        agent: agents::AgentId,
        goal: Point,
    ) -> nav::router::SmoothPath2D {
        let pos = self.agent_position(agent);
        let start_2d = self
            .agents
            .get_kinematic(agent)
            .map(nav::orca::kinematic_world_pos_2d)
            .unwrap_or([pos.point.x as f32 + 0.5, pos.point.y as f32 + 0.5]);
        let goal_sp = StoreyPosition {
            point: goal,
            level: pos.level,
        };
        let nav_epoch = self.nav_grid.nav_epoch();
        let mut tiers = std::mem::take(&mut self.tiers);
        if tiers.hpa_graph.is_none()
            && pos
                .point
                .x
                .abs_diff(goal.x)
                .saturating_add(pos.point.y.abs_diff(goal.y))
                > tiers::LOCAL_ASTAR_DIRECT_RANGE
            && let WorldSource::Region(region) = self.worldgen()
        {
            tiers.set_hpa_graph(nav::HpaGraph::build_from_region(region));
        }
        let region_opt = match self.worldgen() {
            WorldSource::Region(r) => Some(r.as_ref()),
            WorldSource::Expedition(_) => None,
        };
        let path = tiers.router.plan_smooth_2d(
            start_2d,
            goal_sp,
            nav_epoch,
            tiers.hpa_graph.as_ref(),
            Some((&mut tiers.clearance, region_opt)),
            None,
            |a, b| self.actor_step_cost(agent, a, b, goal),
        );
        self.tiers = tiers;
        path
    }

    /// Goal-aware ground-floor pedestrian step cost that forbids outdoor passers-by from
    /// entering non-target `v400` `NonGridBuilding` interiors while allowing target entry & exit.
    pub(crate) fn agent_ground_step_cost_for_goal(
        &self,
        from: Point,
        to: Point,
        goal: Point,
    ) -> Option<u32> {
        self.ground_step_cost_core(None, from, to, goal, None, None, None)
    }

    /// Collect live moving vehicle velocity obstacles near `focus` for continuous 2D ORCA avoidance.
    fn collect_dynamic_vehicle_vos(&self, focus: Point) -> Vec<nav::DynamicVehicleVo> {
        let mut vos = Vec::new();
        let near_focus = |p: [f32; 2]| -> bool {
            (p[0] - focus.x as f32).abs() <= 128.0 && (p[1] - focus.y as f32).abs() <= 128.0
        };
        if let WorldSource::Region(region) = self.worldgen() {
            for line in region.bus_loops() {
                if let Some(pose) = self.bus_pose(line.id)
                    && near_focus(pose.position)
                {
                    let speed = if pose.yielding || pose.berth.is_some() {
                        0.0
                    } else {
                        4.0
                    };
                    vos.push(nav::DynamicVehicleVo {
                        pos: pose.position,
                        vel: [pose.forward[0] * speed, pose.forward[1] * speed],
                        forward: pose.forward,
                        half_length: 4.2,
                        half_width: 1.4,
                        speed_mps: speed,
                    });
                }
            }
            for line in region.airport_links() {
                if let Some(pose) = self.airport_link_pose(line.id)
                    && near_focus(pose.position)
                {
                    let speed = if pose.yielding || pose.berth.is_some() {
                        0.0
                    } else {
                        6.0
                    };
                    vos.push(nav::DynamicVehicleVo {
                        pos: pose.position,
                        vel: [pose.forward[0] * speed, pose.forward[1] * speed],
                        forward: pose.forward,
                        half_length: 4.6,
                        half_width: 1.4,
                        speed_mps: speed,
                    });
                }
            }
            for coach in region.airport_coach_circuits() {
                if let Some(pose) = self.airport_coach_pose(coach.airport)
                    && near_focus(pose.position)
                {
                    let speed = if pose.yielding || pose.berth.is_some() {
                        0.0
                    } else {
                        7.0
                    };
                    vos.push(nav::DynamicVehicleVo {
                        pos: pose.position,
                        vel: [pose.forward[0] * speed, pose.forward[1] * speed],
                        forward: pose.forward,
                        half_length: 5.5,
                        half_width: 1.5,
                        speed_mps: speed,
                    });
                }
            }
        }
        for v in self.parking.vehicles.values() {
            if v.in_use_by.is_none() {
                continue;
            }
            let pos = [v.parked_at.x as f32 + 0.5, v.parked_at.y as f32 + 0.5];
            if !near_focus(pos) {
                continue;
            }
            let fwd = match v.facing % 4 {
                0 => [0.0, -1.0],
                1 => [1.0, 0.0],
                2 => [0.0, 1.0],
                _ => [-1.0, 0.0],
            };
            let speed = f32::from(v.kind.speed_tiles_per_tick());
            let (hl, hw) = match v.kind {
                nav::VehicleKind::Bicycle => (0.9, 0.4),
                nav::VehicleKind::Rv => (3.5, 1.2),
                _ => (2.3, 1.0),
            };
            vos.push(nav::DynamicVehicleVo {
                pos,
                vel: [fwd[0] * speed, fwd[1] * speed],
                forward: fwd,
                half_length: hl,
                half_width: hw,
                speed_mps: speed,
            });
        }
        vos
    }

    fn doorway_anchor_at(&self, pos: StoreyPosition) -> Option<StoreyPosition> {
        if !pos.point.in_bounds() {
            return None;
        }
        if pos.level == 0 {
            if self.base_tile(pos.point).feature == Some(Feature::Door) {
                return Some(StoreyPosition {
                    point: self.ground_door_anchor(pos.point),
                    level: 0,
                });
            }
            return None;
        }
        if let Some(storeys) = self.active_storeys()
            && self.storey_door(storeys, pos)
        {
            return Some(pos);
        }
        None
    }

    /// Step all 3 simulation tiers (`Tier0` / `Tier1` / `Tier2`) for `self.agents` around
    /// the active protagonist (`self.player`), wiring unified `nav::router`, continuous 2D
    /// `nav::orca` avoidance, `ChunkClearanceCache`, dynamic vehicle VOs, and real doorway
    /// open/polite-close callbacks.
    pub fn step_crowd_tiers(&mut self, parallel_tier1: bool) -> tiers::TierTickSummary {
        let focus = self.player;
        if !self.lazy_chunks.is_empty() && self.last_lazy_focus != Some(focus) {
            self.last_lazy_focus = Some(focus);
            if let Err(err) = self.promote_lazy_chunks_near(focus, tiers::TIER1_DEMOTE_M + 32) {
                eprintln!("Resident restore failed. Saving is disabled for this world. {err}");
            }
        }
        let tick = self.inhabitant_tick();
        let vehicle_tiles: Vec<Point> = self
            .parking
            .vehicles
            .values()
            .filter(|v| v.in_use_by.is_none())
            .map(|v| v.parked_at)
            .collect();
        let vehicle_vos = self.collect_dynamic_vehicle_vos(focus);
        let protagonist_manual_vel = self
            .protagonist_manual_vel
            .map(|v| (self.active_protagonist_id, v));

        // Snapshot cached non-grid crosswalks & curb-car OBBs for the local 5x5 chunks around
        // `focus` (25 O(1) `Arc` clones) so Tier 0 and parallel (`Sync`) Tier 1 stay lock-free.
        let mut local_nav: rustc_hash::FxHashMap<ChunkCoord, std::sync::Arc<NonGridNavChunkData>> =
            rustc_hash::FxHashMap::default();
        if let WorldSource::Region(region) = self.worldgen()
            && region.features().non_grid_towns
        {
            let fc = focus.chunk();
            for cy in -2..=2i32 {
                for cx in -2..=2i32 {
                    let cc = ChunkCoord::new(fc.x + cx, fc.y + cy);
                    let entry = self.cached_non_grid_nav_chunk(region, cc);
                    if !entry.0.is_empty() || !entry.1.is_empty() {
                        local_nav.insert(cc, entry);
                    }
                }
            }
        }

        #[derive(Default)]
        struct DoorDeltaBuffer {
            opened: smallvec::SmallVec<[StoreyPosition; 16]>,
            closed: smallvec::SmallVec<[StoreyPosition; 16]>,
        }
        impl DoorDeltaBuffer {
            fn open_override(&self, pos: StoreyPosition) -> Option<bool> {
                if self.opened.contains(&pos) {
                    Some(true)
                } else if self.closed.contains(&pos) {
                    Some(false)
                } else {
                    None
                }
            }
            fn mark_open(&mut self, pos: StoreyPosition) {
                self.closed.retain(|p| *p != pos);
                if !self.opened.contains(&pos) {
                    self.opened.push(pos);
                }
            }
            fn mark_closed(&mut self, pos: StoreyPosition) {
                self.opened.retain(|p| *p != pos);
                if !self.closed.contains(&pos) {
                    self.closed.push(pos);
                }
            }
        }
        let door_deltas = std::cell::RefCell::new(DoorDeltaBuffer::default());

        let mut tiers = std::mem::take(&mut self.tiers);
        let mut agents = std::mem::take(&mut self.agents);
        tiers.set_nav_epoch(self.nav_grid.nav_epoch());
        if tiers.hpa_graph.is_none()
            && agents.kinematics().iter().any(|k| {
                (k.flags & agents::FLAG_ALIVE) != 0
                    && k.pos_x
                        .abs_diff(k.goal_x)
                        .saturating_add(k.pos_y.abs_diff(k.goal_y))
                        > tiers::LOCAL_ASTAR_DIRECT_RANGE
            })
            && let WorldSource::Region(region) = self.worldgen()
        {
            tiers.set_hpa_graph(nav::HpaGraph::build_from_region(region));
        }
        let region_opt = match self.worldgen() {
            WorldSource::Region(r) => Some(r.as_ref()),
            WorldSource::Expedition(_) => None,
        };

        let is_crosswalk_fast = |pt: Point| -> bool {
            let Some(entry) = local_nav.get(&pt.chunk()) else {
                return false;
            };
            if entry.0.is_empty() {
                return false;
            }
            let wx = f64::from(pt.x) + 0.5;
            let wz = f64::from(pt.y) + 0.5;
            entry.0.iter().any(|cw| cw.contains(wx, wz, 0.5))
        };
        let is_curb_car_fast = |pt: Point| -> bool {
            let Some(entry) = local_nav.get(&pt.chunk()) else {
                return false;
            };
            if entry.1.is_empty() {
                return false;
            }
            let wx = f64::from(pt.x) + 0.5;
            let wz = f64::from(pt.y) + 0.5;
            entry.1.iter().any(|car| car.contains_padded(wx, wz, 0.20))
        };

        let alive_positions: Vec<StoreyPosition> = agents
            .kinematics()
            .iter()
            .filter(|k| (k.flags & agents::FLAG_ALIVE) != 0)
            .map(|k| StoreyPosition {
                point: Point::new(k.pos_x, k.pos_y),
                level: k.level,
            })
            .collect();

        let step_cost_t1 = |from: Point, level: i8, dir_idx: usize, goal: Point| -> Option<u32> {
            let &(ox, oy, _) = nav::grid::DIRS.get(dir_idx)?;
            let to = Point::new(from.x + ox, from.y + oy);
            if level > 0
                && let WorldSource::Region(region) = self.worldgen()
                && region.features().non_grid_towns
                && let Some(from_b) = region.non_grid_building_at_door_or_interior(from)
            {
                let same_walkable = region
                    .non_grid_building_at_door_or_interior(to)
                    .is_some_and(|to_b| to_b.id == from_b.id)
                    && !self.is_blocked_by_non_grid_building(to);
                return same_walkable.then_some(nav::SIDEWALK_BASE_STEP_COST);
            }
            if level == 0
                && let Some(allowed) = self.non_grid_entry_allowed(from, to, goal)
            {
                return allowed.then_some(nav::SIDEWALK_BASE_STEP_COST);
            }
            if level == 0
                && !self.is_blocked_by_non_grid_building(to)
                && matches!(self.worldgen(), WorldSource::Region(region)
                    if region.features().non_grid_towns
                        && region
                            .non_grid_building_at_door_or_interior(from)
                            .is_some_and(|b| b.approach_world == to))
                && !matches!(self.base_tile(to).terrain, Terrain::Water | Terrain::Rock)
            {
                return Some(nav::SIDEWALK_BASE_STEP_COST);
            }
            if level == 0
                && self.in_non_grid_cleared_area(to)
                && self.effective_building_id_at(to).is_none()
            {
                if self.is_blocked_by_non_grid_building(to) || self.outdoor_fixture_blocks(to) {
                    return None;
                }
                let t = self.base_tile(to).terrain;
                if matches!(t, Terrain::Water | Terrain::Rock) {
                    return None;
                }
                let mut escaping_vehicle = false;
                if to != goal {
                    if self.parking.vehicle_at(to).is_some() {
                        self.parking.vehicle_at(from)?;
                        escaping_vehicle = true;
                    }
                    if is_curb_car_fast(to) {
                        if !is_curb_car_fast(from) {
                            return None;
                        }
                        escaping_vehicle = true;
                    }
                }
                if escaping_vehicle {
                    return Some(nav::ROADWAY_PENALTY_STEP_COST);
                }
                let in_ng_vehicle_lane = matches!(
                    self.worldgen(),
                    WorldSource::Region(region) if region.point_inside_non_grid_vehicle_lane(to)
                );
                if (t == Terrain::Road || in_ng_vehicle_lane) && !self.is_bridge_tile(to) {
                    return Some(if is_crosswalk_fast(to) {
                        nav::SIDEWALK_BASE_STEP_COST
                    } else {
                        nav::ROADWAY_PENALTY_STEP_COST
                    });
                }
                return Some(nav::SIDEWALK_BASE_STEP_COST);
            }
            let Some(chunk) = self.nav_grid.peek_chunk(from.chunk(), level) else {
                if level == 0 {
                    if self.is_blocked_by_non_grid_building(to) {
                        return None;
                    }
                    let mut escaping_vehicle = false;
                    if to != goal {
                        if self.parking.vehicle_at(to).is_some() {
                            self.parking.vehicle_at(from)?;
                            escaping_vehicle = true;
                        }
                        if is_curb_car_fast(to) {
                            if !is_curb_car_fast(from) {
                                return None;
                            }
                            escaping_vehicle = true;
                        }
                    }
                    if escaping_vehicle {
                        return Some(nav::ROADWAY_PENALTY_STEP_COST);
                    }
                    let t = self.base_tile(to).terrain;
                    let in_ng_vehicle_lane = matches!(
                        self.worldgen(),
                        WorldSource::Region(region) if region.point_inside_non_grid_vehicle_lane(to)
                    );
                    if (t == Terrain::Road || in_ng_vehicle_lane) && !self.is_bridge_tile(to) {
                        return Some(if is_crosswalk_fast(to) {
                            nav::SIDEWALK_BASE_STEP_COST
                        } else {
                            nav::ROADWAY_PENALTY_STEP_COST
                        });
                    }
                    return Some(nav::SIDEWALK_BASE_STEP_COST);
                }
                return Some(nav::SIDEWALK_BASE_STEP_COST);
            };
            let lx = from.x.rem_euclid(worldgen::CHUNK_SIZE) as usize;
            let ly = from.y.rem_euclid(worldgen::CHUNK_SIZE) as usize;
            if !chunk.can_step_dir(lx, ly, dir_idx) {
                let to_sp = StoreyPosition { point: to, level };
                let door_anchor = self.doorway_anchor_at(to_sp).or_else(|| {
                    match self.floor_edge(from, to, level).map(|e| e.kind) {
                        Some(FloorEdgeKind::Door { anchor }) => Some(StoreyPosition {
                            point: anchor,
                            level,
                        }),
                        _ => None,
                    }
                });
                if let Some(anchor) = door_anchor {
                    let passable_door = if !self.door_locked_at(anchor) {
                        true
                    } else if level == 0 {
                        let from_bldg = self.effective_building_id_at(from);
                        let to_bldg = self.effective_building_id_at(to);
                        let exiting_same = from_bldg.is_some() && from_bldg == to_bldg;
                        let goal_inside = to_bldg.is_some()
                            && (self.effective_building_id_at(goal) == to_bldg || goal == to);
                        exiting_same || goal_inside
                    } else {
                        false
                    };
                    if passable_door {
                        return Some(nav::SIDEWALK_BASE_STEP_COST);
                    }
                }
                return None;
            }
            if level == 0
                && let Some(dest_chunk) = self.nav_grid.peek_chunk(to.chunk(), level)
            {
                let dlx = to.x.rem_euclid(worldgen::CHUNK_SIZE) as usize;
                let dly = to.y.rem_euclid(worldgen::CHUNK_SIZE) as usize;
                let in_ng_vehicle_lane = matches!(
                    self.worldgen(),
                    WorldSource::Region(region) if region.point_inside_non_grid_vehicle_lane(to)
                );
                if (dest_chunk.is_road(dlx, dly) || in_ng_vehicle_lane) && !is_crosswalk_fast(to) {
                    return Some(nav::ROADWAY_PENALTY_STEP_COST);
                }
            }
            Some(nav::SIDEWALK_BASE_STEP_COST)
        };

        let summary = tiers.step_tick_with_doors_and_avoidance(
            &mut agents,
            focus,
            tick,
            parallel_tier1,
            &vehicle_tiles,
            &vehicle_vos,
            region_opt,
            protagonist_manual_vel,
            |from, to, goal| {
                if from.level != to.level || !cardinal_neighbors(from.point, to.point) {
                    return None;
                }
                if from.level == 0 {
                    let door_override = self
                        .doorway_anchor_at(to)
                        .and_then(|d| door_deltas.borrow().open_override(d));
                    return self.ground_step_cost_core(
                        None,
                        from.point,
                        to.point,
                        goal.point,
                        Some(is_crosswalk_fast(to.point)),
                        Some(is_curb_car_fast(to.point)),
                        door_override,
                    );
                }
                if from.level > 0
                    && let WorldSource::Region(region) = self.worldgen()
                    && region.features().non_grid_towns
                    && let Some(from_b) = region.non_grid_building_at_door_or_interior(from.point)
                {
                    let same_walkable = region
                        .non_grid_building_at_door_or_interior(to.point)
                        .is_some_and(|to_b| to_b.id == from_b.id)
                        && !self.is_blocked_by_non_grid_building(to.point);
                    return same_walkable.then_some(nav::SIDEWALK_BASE_STEP_COST);
                }
                let passable = if from.level == self.player_level {
                    self.terrain_step_between(from.point, to.point)
                } else {
                    !matches!(self.tile(to.point).terrain, worldgen::Terrain::Water)
                };
                passable.then_some(nav::SIDEWALK_BASE_STEP_COST)
            },
            &step_cost_t1,
            |pos| {
                let anchor = self.doorway_anchor_at(pos)?;
                let is_open = door_deltas
                    .borrow()
                    .open_override(anchor)
                    .unwrap_or_else(|| self.door_open_at(anchor));
                Some(is_open)
            },
            |pos| {
                let Some(anchor) = self.doorway_anchor_at(pos) else {
                    return false;
                };
                if self.door_locked_at(anchor) {
                    return false;
                }
                door_deltas.borrow_mut().mark_open(anchor);
                true
            },
            |pos| {
                let Some(anchor) = self.doorway_anchor_at(pos) else {
                    return;
                };
                let near_any_agent = (self.player_level == anchor.level
                    && self
                        .player
                        .x
                        .abs_diff(anchor.point.x)
                        .saturating_add(self.player.y.abs_diff(anchor.point.y))
                        <= 3)
                    || alive_positions.iter().any(|ap| {
                        ap.level == anchor.level
                            && ap
                                .point
                                .x
                                .abs_diff(anchor.point.x)
                                .saturating_add(ap.point.y.abs_diff(anchor.point.y))
                                <= 3
                    });
                if !near_any_agent && !self.door_tile_obstructed(anchor, false) {
                    door_deltas.borrow_mut().mark_closed(anchor);
                }
            },
        );
        self.agents = agents;
        self.tiers = tiers;

        let deltas = door_deltas.into_inner();
        let mut doors_changed = false;
        for pos in deltas.opened {
            let changed = if pos.level == 0 {
                self.opened_doors.insert(pos.point)
            } else {
                self.opened_storey_doors.insert(pos)
            };
            doors_changed |= changed;
        }
        for pos in deltas.closed {
            let near_any_agent = (self.player_level == pos.level
                && self
                    .player
                    .x
                    .abs_diff(pos.point.x)
                    .saturating_add(self.player.y.abs_diff(pos.point.y))
                    <= 3)
                || self.agents.kinematics().iter().any(|k| {
                    (k.flags & agents::FLAG_ALIVE) != 0
                        && k.level == pos.level
                        && k.pos_x
                            .abs_diff(pos.point.x)
                            .saturating_add(k.pos_y.abs_diff(pos.point.y))
                            <= 3
                });
            if !near_any_agent && !self.door_tile_obstructed(pos, true) {
                let changed = if pos.level == 0 {
                    self.opened_doors.remove(&pos.point)
                } else {
                    self.opened_storey_doors.remove(&pos)
                };
                doors_changed |= changed;
            }
        }
        if doors_changed {
            self.update_hall_sight(true);
            self.nav_grid.bump_epoch();
        }
        summary
    }

    pub fn households(&self) -> &[households::Household] {
        &self.households.households
    }

    pub fn household_ledger(&self) -> &households::HouseholdLedger {
        &self.households
    }

    pub fn household_of(&self, agent: agents::AgentId) -> Option<&households::Household> {
        let idx = *self.households.agent_to_household.get(&agent)?;
        self.households.households.get(idx)
    }

    pub fn social_ledger(&self) -> &relations::SocialLedger {
        &self.social
    }

    /// Populate a regional living world with multi-person households (`>= target_agents`)
    /// placed strictly inside real residential buildings (scanning all district, tract,
    /// settlement, and non-grid chunks with distinct interior room/bed/chair member slots and
    /// zero phantom grassland fabrication), off-site factories, grocery retailers, `LitterBin`s,
    /// closed-loop `i64` accounts, seeded daily routine chains, and wildlife.
    pub fn populate_regional_living_world(&mut self, target_agents: usize) {
        self.ensure_player_agent();
        let seed = self.seed();
        struct DwellingLot {
            building: Point,
            home: StoreyPosition,
            slots: Vec<StoreyPosition>,
            district: Point,
            beds: u8,
        }
        let mut dwellings: Vec<DwellingLot> = Vec::new();
        let mut seen_units: rustc_hash::FxHashSet<(Point, i8)> = rustc_hash::FxHashSet::default();
        let mut workplaces: Vec<Point> = Vec::new();
        let mut groceries: Vec<Point> = Vec::new();
        let mut schools: Vec<Point> = Vec::new();
        let mut clinics: Vec<Point> = Vec::new();
        let mut third_places: Vec<Point> = Vec::new();
        let mut parks: Vec<Point> = Vec::new();
        let mut diners: Vec<Point> = Vec::new();
        let mut entertainment_venues: Vec<Point> = Vec::new();
        let mut public_restrooms: Vec<Point> = Vec::new();
        let mut warehouses: Vec<Point> = Vec::new();
        let mut typed_facilities: Vec<(Point, economy::FacilityRole)> = Vec::new();
        let mut non_grid_bldg_records: Vec<(Point, u64, Point)> = Vec::new();
        let mut legacy_buildings_to_index: Vec<Point> = Vec::new();
        let mut settlements_meta: Vec<(
            Point,
            i32,
            worldgen::region::SettlementKind,
            worldgen::regional::EconomicBase,
        )> = Vec::new();
        let mut urban_planning = false;
        let mut upstream_survey_priors: Option<pseudo_survey::SettlementSurveyPriors> = None;
        let mut survey_density_budget: Option<worldgen::regional::SettlementSurveyDensityBudget> =
            None;
        let mut desired_dwellings = (target_agents.saturating_mul(2) / 3 + 96).max(320);

        if let WorldSource::Region(region) = self.worldgen() {
            let focus = self.player;
            if let Some((anchor_idx, _)) = region
                .atlas()
                .settlements()
                .iter()
                .enumerate()
                .min_by_key(|(_, s)| {
                    let dx = i64::from(s.center.x) - i64::from(focus.x);
                    let dy = i64::from(s.center.y) - i64::from(focus.y);
                    dx * dx + dy * dy
                })
            {
                survey_density_budget =
                    region.settlement_survey_density_budget(anchor_idx, target_agents);
                upstream_survey_priors =
                    pseudo_survey::settlement_survey_priors(region, anchor_idx);
            }
        }
        if let Some(budget) = survey_density_budget {
            let mut steered = budget.desired_dwellings;
            if let Some(priors) = upstream_survey_priors.as_ref() {
                let hh_from_survey = ((target_agents as f64
                    / f64::from(priors.survey_mean_household_size.clamp(1.85, 3.40)))
                .ceil() as usize)
                    .saturating_add(96);
                steered = ((steered + hh_from_survey) / 2)
                    .clamp(
                        desired_dwellings.saturating_sub(48).max(256),
                        desired_dwellings.saturating_add(128),
                    )
                    .max(320);
            }
            desired_dwellings = steered;
        }
        let target_grocery_budget =
            survey_density_budget.map_or(3usize, |b| b.target_grocery_sites);
        let grocery_store_share_pct = survey_density_budget
            .map_or(60u32, |b| (b.grocery_store_share_01 * 100.0).round() as u32)
            .clamp(40, 75);
        let retail_stock_scale = {
            let base = survey_density_budget.map_or(1.0_f32, |b| b.retail_stock_scale);
            let prior_adj = upstream_survey_priors.as_ref().map_or(1.0_f32, |p| {
                (0.90 + (p.retail_demand_share_01 as f32) * 0.35).clamp(0.90, 1.15)
            });
            ((base + prior_adj) * 0.5).clamp(0.85, 1.25)
        };

        let push_plan_units =
            |b: &BuildingPlan,
             district: Point,
             allow_non_res: bool,
             dwellings: &mut Vec<DwellingLot>,
             seen_units: &mut rustc_hash::FxHashSet<(Point, i8)>,
             workplaces: &mut Vec<Point>,
             groceries: &mut Vec<Point>,
             clinics: &mut Vec<Point>,
             entertainment_venues: &mut Vec<Point>,
             public_restrooms: &mut Vec<Point>,
             typed_facilities: &mut Vec<(Point, economy::FacilityRole)>,
             legacy_buildings_to_index: &mut Vec<Point>| {
                if legacy_buildings_to_index.len() < 256 {
                    legacy_buildings_to_index.push(b.id);
                }
                if households::is_residential_kind(b.kind) || allow_non_res {
                    let beds = households::estimate_bedrooms_in_plan(b);
                    let max_levels = if b.kind == BuildingKind::Apartment {
                        b.storeys.clamp(1, 5) as i8
                    } else {
                        1i8
                    };
                    for level in 0..max_levels {
                        if !seen_units.insert((b.id, level)) {
                            continue;
                        }
                        let anchor = StoreyPosition {
                            point: b.door,
                            level,
                        };
                        let slots = households::extract_household_member_slots(b, anchor, 5);
                        let home = slots.first().copied().unwrap_or(anchor);
                        dwellings.push(DwellingLot {
                            building: b.id,
                            home,
                            slots,
                            district,
                            beds,
                        });
                    }
                }
                match b.kind {
                    BuildingKind::Workshop => {
                        workplaces.push(b.id);
                        public_restrooms.push(b.id);
                        let h = (b.id.x.wrapping_mul(31) ^ b.id.y).unsigned_abs() % 8;
                        let role = match h {
                            0 => economy::FacilityRole::Mill,
                            1 => economy::FacilityRole::Bakery,
                            2 => economy::FacilityRole::Dairy,
                            3 => economy::FacilityRole::SoapPaperWorks,
                            4 => economy::FacilityRole::TextileApparelWorks,
                            5 => economy::FacilityRole::UtilityPlant,
                            6 => economy::FacilityRole::SanitationDepot,
                            _ => economy::FacilityRole::Factory,
                        };
                        typed_facilities.push((b.id, role));
                    }
                    BuildingKind::Civic => {
                        workplaces.push(b.id);
                        public_restrooms.push(b.id);
                        entertainment_venues.push(b.id);
                        let h = (b.id.x.wrapping_mul(17) ^ b.id.y).unsigned_abs() % 4;
                        let role = match h {
                            0 => economy::FacilityRole::Library,
                            1 => economy::FacilityRole::CivicBankPost,
                            2 => economy::FacilityRole::School,
                            _ => economy::FacilityRole::PublicRestroom,
                        };
                        typed_facilities.push((b.id, role));
                    }
                    BuildingKind::Hospital => {
                        workplaces.push(b.id);
                        clinics.push(b.id);
                        public_restrooms.push(b.id);
                        typed_facilities.push((b.id, economy::FacilityRole::Clinic));
                    }
                    BuildingKind::Hotel => {
                        workplaces.push(b.id);
                        public_restrooms.push(b.id);
                        entertainment_venues.push(b.id);
                        typed_facilities.push((b.id, economy::FacilityRole::PublicRestroom));
                    }
                    BuildingKind::Shop => {
                        workplaces.push(b.id);
                        public_restrooms.push(b.id);
                        let h = (b.id.x.wrapping_mul(29) ^ b.id.y).unsigned_abs() % 100;
                        let role = if groceries.len() < target_grocery_budget
                            || h < grocery_store_share_pct
                        {
                            groceries.push(b.id);
                            economy::FacilityRole::Grocery
                        } else if h < grocery_store_share_pct.saturating_add(20).min(90) {
                            economy::FacilityRole::ClothingShop
                        } else {
                            economy::FacilityRole::Laundromat
                        };
                        typed_facilities.push((b.id, role));
                    }
                    _ => {}
                }
            };

        let mut scanned_chunks: rustc_hash::FxHashSet<ChunkCoord> =
            rustc_hash::FxHashSet::default();

        if let WorldSource::Region(region) = self.worldgen() {
            urban_planning = region.features().urban_planning_v1;
            let non_grid = region.features().non_grid_towns;
            let pinned = self.pinned_legacy_building;
            let focus = self.player;
            let dist_sq_to_focus = |p: Point| -> i64 {
                let dx = i64::from(p.x) - i64::from(focus.x);
                let dy = i64::from(p.y) - i64::from(focus.y);
                dx * dx + dy * dy
            };
            let max_chunk_scans = desired_dwellings.saturating_mul(2).clamp(256, 2_048);
            let mut chunk_scans = 0usize;

            // 1. Collect precomputed regional metadata (settlements, farms, estates, third-places,
            //    venues_v2, parks, schools) with zero chunk generation so every supply-chain role
            //    and demographic venue target is live from tick 0.
            for farm in region.livestock_farms() {
                workplaces.push(farm.id);
                let role = if (farm.id.x.wrapping_add(farm.id.y)).rem_euclid(2) == 0 {
                    economy::FacilityRole::Farm
                } else {
                    economy::FacilityRole::Dairy
                };
                typed_facilities.push((farm.id, role));
            }
            for estate in region.employment_estates() {
                workplaces.push(estate.id);
                warehouses.push(estate.id);
                typed_facilities.push((estate.id, economy::FacilityRole::Warehouse));
            }
            for tp in region.third_places() {
                third_places.push(tp.id);
                public_restrooms.push(tp.id);
                match tp.kind {
                    worldgen::regional::ThirdPlaceKind::Cafe => {
                        diners.push(tp.id);
                        workplaces.push(tp.id);
                        typed_facilities.push((tp.id, economy::FacilityRole::Cafe));
                    }
                    worldgen::regional::ThirdPlaceKind::TavernPub => {
                        entertainment_venues.push(tp.id);
                        diners.push(tp.id);
                        workplaces.push(tp.id);
                        typed_facilities.push((tp.id, economy::FacilityRole::Entertainment));
                    }
                    worldgen::regional::ThirdPlaceKind::CivicPlaza => {
                        parks.push(tp.id);
                        entertainment_venues.push(tp.id);
                        typed_facilities.push((tp.id, economy::FacilityRole::PublicRestroom));
                    }
                }
            }
            for v in region.venues_v2() {
                public_restrooms.push(v.id);
                match v.category {
                    worldgen::regional::VenueCategory::Civic(
                        worldgen::config::CivicArchetypeKind::School,
                    ) => {
                        schools.push(v.id);
                        workplaces.push(v.id);
                        typed_facilities.push((v.id, economy::FacilityRole::School));
                    }
                    worldgen::regional::VenueCategory::Civic(
                        worldgen::config::CivicArchetypeKind::Substation,
                    ) => {
                        workplaces.push(v.id);
                        typed_facilities.push((v.id, economy::FacilityRole::UtilityPlant));
                    }
                    worldgen::regional::VenueCategory::Civic(
                        worldgen::config::CivicArchetypeKind::FireStation,
                    ) => {
                        workplaces.push(v.id);
                        typed_facilities.push((v.id, economy::FacilityRole::SanitationDepot));
                    }
                    worldgen::regional::VenueCategory::Civic(
                        worldgen::config::CivicArchetypeKind::Church,
                    ) => {
                        workplaces.push(v.id);
                        typed_facilities.push((v.id, economy::FacilityRole::CivicBankPost));
                    }
                    worldgen::regional::VenueCategory::Civic(
                        worldgen::config::CivicArchetypeKind::Supermarket,
                    ) => {
                        groceries.push(v.id);
                        workplaces.push(v.id);
                        typed_facilities.push((v.id, economy::FacilityRole::Grocery));
                    }
                    worldgen::regional::VenueCategory::R2(
                        worldgen::config::R2VenueKind::Restaurant,
                    ) => {
                        diners.push(v.id);
                        third_places.push(v.id);
                        workplaces.push(v.id);
                        typed_facilities.push((v.id, economy::FacilityRole::Diner));
                    }
                    worldgen::regional::VenueCategory::R2(
                        worldgen::config::R2VenueKind::Gym
                        | worldgen::config::R2VenueKind::SportsCourt
                        | worldgen::config::R2VenueKind::KaraokeLounge
                        | worldgen::config::R2VenueKind::PartyHall,
                    ) => {
                        entertainment_venues.push(v.id);
                        third_places.push(v.id);
                        workplaces.push(v.id);
                        typed_facilities.push((v.id, economy::FacilityRole::Entertainment));
                    }
                    _ => {
                        workplaces.push(v.id);
                        typed_facilities.push((v.id, economy::FacilityRole::PublicRestroom));
                    }
                }
            }
            for sf in region.survey_facilities() {
                public_restrooms.push(sf.id);
                match sf.kind {
                    worldgen::regional::SurveyFacilityKind::CommunityClinic => {
                        clinics.push(sf.id);
                        workplaces.push(sf.id);
                        typed_facilities.push((sf.id, economy::FacilityRole::Clinic));
                    }
                    worldgen::regional::SurveyFacilityKind::PrimarySchool => {
                        schools.push(sf.id);
                        workplaces.push(sf.id);
                        typed_facilities.push((sf.id, economy::FacilityRole::School));
                    }
                    worldgen::regional::SurveyFacilityKind::ReadingAnnex => {
                        schools.push(sf.id);
                        workplaces.push(sf.id);
                        typed_facilities.push((sf.id, economy::FacilityRole::Library));
                    }
                    worldgen::regional::SurveyFacilityKind::TownTavern
                    | worldgen::regional::SurveyFacilityKind::VillageInn => {
                        diners.push(sf.id);
                        third_places.push(sf.id);
                        entertainment_venues.push(sf.id);
                        workplaces.push(sf.id);
                        typed_facilities.push((sf.id, economy::FacilityRole::Diner));
                    }
                    worldgen::regional::SurveyFacilityKind::NeighborhoodCafe => {
                        diners.push(sf.id);
                        third_places.push(sf.id);
                        workplaces.push(sf.id);
                        typed_facilities.push((sf.id, economy::FacilityRole::Cafe));
                    }
                    worldgen::regional::SurveyFacilityKind::TownTransitDepot => {
                        warehouses.push(sf.id);
                        workplaces.push(sf.id);
                        typed_facilities.push((sf.id, economy::FacilityRole::Warehouse));
                    }
                    worldgen::regional::SurveyFacilityKind::NeighborhoodGrocer => {
                        groceries.push(sf.id);
                        workplaces.push(sf.id);
                        typed_facilities.push((sf.id, economy::FacilityRole::Grocery));
                    }
                    worldgen::regional::SurveyFacilityKind::TownCivicPlaza => {
                        parks.push(sf.id);
                        third_places.push(sf.id);
                        typed_facilities.push((sf.id, economy::FacilityRole::PublicRestroom));
                    }
                    worldgen::regional::SurveyFacilityKind::TownWorkshop => {
                        workplaces.push(sf.id);
                        typed_facilities.push((sf.id, economy::FacilityRole::Factory));
                    }
                    worldgen::regional::SurveyFacilityKind::MidRiseApartment => {
                        let anchor = StoreyPosition {
                            point: sf.id,
                            level: 0,
                        };
                        let slots =
                            households::extract_household_member_slots(sf.plan(), anchor, 4);
                        let home = slots.first().copied().unwrap_or(anchor);
                        dwellings.push(DwellingLot {
                            building: sf.id,
                            home,
                            slots,
                            district: sf.id,
                            beds: 2,
                        });
                    }
                }
            }
            if urban_planning {
                for s in region.atlas().settlements() {
                    let base = region
                        .settlement_profile(s.id)
                        .map_or(worldgen::regional::EconomicBase::AgriculturalMarket, |p| {
                            p.economic_base
                        });
                    settlements_meta.push((s.center, s.radius.max(120), s.kind, base));
                }
            }

            // 2. When `--non-grid-towns` is active, harvest precomputed `NonGridTownPlan` buildings
            //    FIRST (nearest town to `focus` first!) using real `NonGridInteriorFixtures`
            //    (100% indoor bed/toilet/shower/kitchen/workstation/shelf/seat slots; ZERO `approach_world`!).
            if non_grid {
                let mut towns: Vec<_> = region.non_grid_towns().iter().collect();
                towns.sort_by_key(|t| dist_sq_to_focus(t.center));
                for town in towns {
                    for b in &town.buildings {
                        let fixtures_opt = region.non_grid_interior_fixtures(b.id);
                        let stair_tile =
                            fixtures_opt.as_ref().map_or(b.door_world, |f| f.stair_tile);
                        if non_grid_bldg_records.len() < 512 {
                            non_grid_bldg_records.push((b.door_world, b.id, stair_tile));
                        }
                        if b.use_kind == worldgen::regional::ParcelUse::PocketPark {
                            parks.push(b.door_world);
                            entertainment_venues.push(b.door_world);
                            public_restrooms.push(b.door_world);
                            typed_facilities
                                .push((b.door_world, economy::FacilityRole::PublicRestroom));
                            continue;
                        }
                        match b.role() {
                            worldgen::regional::NonGridBuildingRole::ResidentialHouse
                            | worldgen::regional::NonGridBuildingRole::ApartmentBlock => {
                                if dwellings.len() < desired_dwellings
                                    && seen_units.insert((b.door_world, 0))
                                {
                                    let mut slots: Vec<StoreyPosition> = Vec::with_capacity(5);
                                    let beds = if let Some(fx) = fixtures_opt.as_ref() {
                                        for anchor in &fx.beds {
                                            let sp = StoreyPosition {
                                                point: anchor.point,
                                                level: anchor.level,
                                            };
                                            if !slots.contains(&sp) && slots.len() < 5 {
                                                slots.push(sp);
                                            }
                                        }
                                        for anchor in
                                            fx.dining_seats.iter().chain(fx.kitchens.iter())
                                        {
                                            let sp = StoreyPosition {
                                                point: anchor.point,
                                                level: anchor.level,
                                            };
                                            if !slots.contains(&sp) && slots.len() < 5 {
                                                slots.push(sp);
                                            }
                                        }
                                        let storeys = fx.storey_count.clamp(1, 5) as i8;
                                        for lvl in 0..storeys {
                                            for &pt in &fx.interior_tiles {
                                                let sp = StoreyPosition {
                                                    point: pt,
                                                    level: lvl,
                                                };
                                                if !slots.contains(&sp) && slots.len() < 5 {
                                                    slots.push(sp);
                                                }
                                            }
                                        }
                                        let entry_sp = StoreyPosition {
                                            point: fx.entry,
                                            level: 0,
                                        };
                                        if !slots.contains(&entry_sp) && slots.len() < 5 {
                                            slots.push(entry_sp);
                                        }
                                        fx.beds.len().clamp(1, 4) as u8
                                    } else {
                                        let area =
                                            b.obb.half_extents[0] * b.obb.half_extents[1] * 4.0;
                                        ((area / 36.0).round() as i32).clamp(1, 4) as u8
                                    };
                                    if slots.is_empty() {
                                        let slot_levels = b.storeys.clamp(1, 5) as i8;
                                        for lvl in 0..slot_levels {
                                            slots.push(StoreyPosition {
                                                point: b.door_world,
                                                level: lvl,
                                            });
                                        }
                                    }
                                    let home = slots[0];
                                    dwellings.push(DwellingLot {
                                        building: b.door_world,
                                        home,
                                        slots,
                                        district: town.center,
                                        beds,
                                    });
                                }
                            }
                            worldgen::regional::NonGridBuildingRole::GroceryShop => {
                                workplaces.push(b.door_world);
                                public_restrooms.push(b.door_world);
                                let bucket = (b.id % 100) as u32;
                                let role = if groceries.len() < target_grocery_budget
                                    || bucket < grocery_store_share_pct
                                {
                                    groceries.push(b.door_world);
                                    economy::FacilityRole::Grocery
                                } else if bucket
                                    < grocery_store_share_pct.saturating_add(20).min(90)
                                {
                                    economy::FacilityRole::ClothingShop
                                } else {
                                    economy::FacilityRole::Laundromat
                                };
                                typed_facilities.push((b.door_world, role));
                            }
                            worldgen::regional::NonGridBuildingRole::DinerCafe => {
                                let role = if (b.id & 1) == 0 {
                                    economy::FacilityRole::Diner
                                } else {
                                    economy::FacilityRole::Cafe
                                };
                                diners.push(b.door_world);
                                third_places.push(b.door_world);
                                workplaces.push(b.door_world);
                                public_restrooms.push(b.door_world);
                                typed_facilities.push((b.door_world, role));
                            }
                            worldgen::regional::NonGridBuildingRole::BarLounge
                            | worldgen::regional::NonGridBuildingRole::CinemaEntertainment => {
                                entertainment_venues.push(b.door_world);
                                third_places.push(b.door_world);
                                workplaces.push(b.door_world);
                                public_restrooms.push(b.door_world);
                                typed_facilities
                                    .push((b.door_world, economy::FacilityRole::Entertainment));
                            }
                            worldgen::regional::NonGridBuildingRole::WorkshopIndustrial => {
                                let role = match b.id % 8 {
                                    0 => economy::FacilityRole::Mill,
                                    1 => economy::FacilityRole::Bakery,
                                    2 => economy::FacilityRole::Dairy,
                                    3 => economy::FacilityRole::SoapPaperWorks,
                                    4 => economy::FacilityRole::TextileApparelWorks,
                                    5 => economy::FacilityRole::UtilityPlant,
                                    6 => economy::FacilityRole::SanitationDepot,
                                    _ => economy::FacilityRole::Factory,
                                };
                                workplaces.push(b.door_world);
                                public_restrooms.push(b.door_world);
                                typed_facilities.push((b.door_world, role));
                            }
                            worldgen::regional::NonGridBuildingRole::WarehouseDepot => {
                                warehouses.push(b.door_world);
                                workplaces.push(b.door_world);
                                typed_facilities
                                    .push((b.door_world, economy::FacilityRole::Warehouse));
                            }
                            worldgen::regional::NonGridBuildingRole::CivicHall => {
                                let role = match b.id % 4 {
                                    0 => {
                                        schools.push(b.door_world);
                                        economy::FacilityRole::School
                                    }
                                    1 => economy::FacilityRole::Library,
                                    2 => economy::FacilityRole::CivicBankPost,
                                    _ => economy::FacilityRole::PublicRestroom,
                                };
                                workplaces.push(b.door_world);
                                public_restrooms.push(b.door_world);
                                third_places.push(b.door_world);
                                entertainment_venues.push(b.door_world);
                                typed_facilities.push((b.door_world, role));
                            }
                            worldgen::regional::NonGridBuildingRole::HotelLodging => {
                                workplaces.push(b.door_world);
                                public_restrooms.push(b.door_world);
                                third_places.push(b.door_world);
                                entertainment_venues.push(b.door_world);
                                typed_facilities
                                    .push((b.door_world, economy::FacilityRole::PublicRestroom));
                            }
                            worldgen::regional::NonGridBuildingRole::ClinicApothecary => {
                                clinics.push(b.door_world);
                                workplaces.push(b.door_world);
                                public_restrooms.push(b.door_world);
                                typed_facilities
                                    .push((b.door_world, economy::FacilityRole::Clinic));
                            }
                        }
                    }
                    if dwellings.len() >= desired_dwellings
                        && !workplaces.is_empty()
                        && !groceries.is_empty()
                    {
                        break;
                    }
                }
            }

            // 3. Collect `UrbanDistrict` workplaces/groceries and residential lots (nearest first,
            //    stopping chunk generation immediately once `desired_dwellings` is reached).
            let mut districts: Vec<_> = region.urban_districts().iter().collect();
            districts.sort_by_key(|d| dist_sq_to_focus(d.id));
            for d in districts {
                workplaces.push(d.id);
                groceries.push(d.id);
                if dwellings.len() >= desired_dwellings {
                    continue;
                }
                for parcel in &d.parcels {
                    if dwellings.len() >= desired_dwellings {
                        break;
                    }
                    if let Some(plan) = parcel.plan()
                        && (!non_grid || !region.is_legacy_building_suppressed(plan.id, pinned))
                    {
                        push_plan_units(
                            &plan,
                            d.id,
                            false,
                            &mut dwellings,
                            &mut seen_units,
                            &mut workplaces,
                            &mut groceries,
                            &mut clinics,
                            &mut entertainment_venues,
                            &mut public_restrooms,
                            &mut typed_facilities,
                            &mut legacy_buildings_to_index,
                        );
                    }
                }
                if dwellings.len() >= desired_dwellings || chunk_scans >= max_chunk_scans {
                    continue;
                }
                let cmin = d.min.chunk();
                let cmax = Point::new(d.max.x - 1, d.max.y - 1).chunk();
                'district_chunks: for cy in cmin.y..=cmax.y {
                    for cx in cmin.x..=cmax.x {
                        if dwellings.len() >= desired_dwellings || chunk_scans >= max_chunk_scans {
                            break 'district_chunks;
                        }
                        let coord = ChunkCoord::new(cx, cy);
                        if !scanned_chunks.insert(coord) {
                            continue;
                        }
                        chunk_scans += 1;
                        for b in region.buildings_in_chunk(coord) {
                            if non_grid && region.is_legacy_building_suppressed(b.id, pinned) {
                                continue;
                            }
                            push_plan_units(
                                &b,
                                d.id,
                                false,
                                &mut dwellings,
                                &mut seen_units,
                                &mut workplaces,
                                &mut groceries,
                                &mut clinics,
                                &mut entertainment_venues,
                                &mut public_restrooms,
                                &mut typed_facilities,
                                &mut legacy_buildings_to_index,
                            );
                        }
                    }
                }
            }

            // 4. Collect `SettlementTract` lots (nearest first, bounded & early-exiting).
            let mut tracts: Vec<_> = region.settlement_tracts().iter().collect();
            tracts.sort_by_key(|t| dist_sq_to_focus(t.id));
            for t in tracts {
                workplaces.push(t.id);
                if groceries.is_empty() {
                    groceries.push(t.id);
                }
                if dwellings.len() >= desired_dwellings {
                    continue;
                }
                for parcel in &t.parcels {
                    if dwellings.len() >= desired_dwellings {
                        break;
                    }
                    if let Some(plan) = parcel.plan()
                        && (!non_grid || !region.is_legacy_building_suppressed(plan.id, pinned))
                    {
                        push_plan_units(
                            &plan,
                            t.id,
                            false,
                            &mut dwellings,
                            &mut seen_units,
                            &mut workplaces,
                            &mut groceries,
                            &mut clinics,
                            &mut entertainment_venues,
                            &mut public_restrooms,
                            &mut typed_facilities,
                            &mut legacy_buildings_to_index,
                        );
                    }
                }
                if dwellings.len() >= desired_dwellings || chunk_scans >= max_chunk_scans {
                    continue;
                }
                let cmin = t.min.chunk();
                let cmax = Point::new(t.max.x - 1, t.max.y - 1).chunk();
                'tract_chunks: for cy in cmin.y..=cmax.y {
                    for cx in cmin.x..=cmax.x {
                        if dwellings.len() >= desired_dwellings || chunk_scans >= max_chunk_scans {
                            break 'tract_chunks;
                        }
                        let coord = ChunkCoord::new(cx, cy);
                        if !scanned_chunks.insert(coord) {
                            continue;
                        }
                        chunk_scans += 1;
                        for b in region.buildings_in_chunk(coord) {
                            if non_grid && region.is_legacy_building_suppressed(b.id, pinned) {
                                continue;
                            }
                            push_plan_units(
                                &b,
                                t.id,
                                false,
                                &mut dwellings,
                                &mut seen_units,
                                &mut workplaces,
                                &mut groceries,
                                &mut clinics,
                                &mut entertainment_venues,
                                &mut public_restrooms,
                                &mut typed_facilities,
                                &mut legacy_buildings_to_index,
                            );
                        }
                    }
                }
            }

            // 5. If more dwellings are still needed, scan settlements closest to `focus` outward
            //    ring-by-ring within the bounded chunk budget so startup stays fast (`< 500 ms`).
            if dwellings.len() < desired_dwellings && chunk_scans < max_chunk_scans {
                let mut settlements: Vec<_> = region.atlas().settlements().iter().collect();
                settlements.sort_by_key(|s| dist_sq_to_focus(s.center));
                'settle_rings: for ring in 0..=6i32 {
                    for s in &settlements {
                        if dwellings.len() >= desired_dwellings || chunk_scans >= max_chunk_scans {
                            break 'settle_rings;
                        }
                        let max_r = (s.radius / CHUNK_SIZE).clamp(1, 6);
                        if ring > max_r {
                            continue;
                        }
                        let cc = s.center.chunk();
                        for dy in -ring..=ring {
                            for dx in -ring..=ring {
                                if dx.abs().max(dy.abs()) != ring {
                                    continue;
                                }
                                if dwellings.len() >= desired_dwellings
                                    || chunk_scans >= max_chunk_scans
                                {
                                    break 'settle_rings;
                                }
                                let coord = ChunkCoord::new(cc.x + dx, cc.y + dy);
                                if !scanned_chunks.insert(coord) {
                                    continue;
                                }
                                chunk_scans += 1;
                                for b in region.buildings_in_chunk(coord) {
                                    if non_grid
                                        && region.is_legacy_building_suppressed(b.id, pinned)
                                    {
                                        continue;
                                    }
                                    push_plan_units(
                                        &b,
                                        s.center,
                                        false,
                                        &mut dwellings,
                                        &mut seen_units,
                                        &mut workplaces,
                                        &mut groceries,
                                        &mut clinics,
                                        &mut entertainment_venues,
                                        &mut public_restrooms,
                                        &mut typed_facilities,
                                        &mut legacy_buildings_to_index,
                                    );
                                }
                            }
                        }
                    }
                }
            }

            if schools.is_empty() && !workplaces.is_empty() {
                schools.extend(workplaces.iter().copied().step_by(7).take(16));
            }
        } else {
            // `WorldSource::Expedition` (compact test worlds): scan real outpost/shelter buildings
            // around the player chunk without ever fabricating phantom grassland lots.
            let center_c = self.player.chunk();
            for ring in 0..=28i32 {
                if dwellings.len() >= desired_dwellings {
                    break;
                }
                for dy in -ring..=ring {
                    for dx in -ring..=ring {
                        if dx.abs().max(dy.abs()) != ring {
                            continue;
                        }
                        let coord = ChunkCoord::new(center_c.x + dx, center_c.y + dy);
                        if !self.generator.contains_chunk(coord.origin())
                            || !scanned_chunks.insert(coord)
                        {
                            continue;
                        }
                        for b in self.generator.buildings_in_chunk(coord) {
                            push_plan_units(
                                &b,
                                self.player,
                                true,
                                &mut dwellings,
                                &mut seen_units,
                                &mut workplaces,
                                &mut groceries,
                                &mut clinics,
                                &mut entertainment_venues,
                                &mut public_restrooms,
                                &mut typed_facilities,
                                &mut legacy_buildings_to_index,
                            );
                        }
                    }
                }
            }
            // If an Expedition test requests more agents than ground-floor shelters exist,
            // assign upper residential storey units inside real discovered buildings.
            let base_count = dwellings.len();
            if base_count > 0 && dwellings.len() < desired_dwellings {
                let mut lvl = 1i8;
                while dwellings.len() < desired_dwellings && lvl <= 16 {
                    for i in 0..base_count {
                        if dwellings.len() >= desired_dwellings {
                            break;
                        }
                        let b_pt = dwellings[i].building;
                        if !seen_units.insert((b_pt, lvl)) {
                            continue;
                        }
                        let slots: Vec<StoreyPosition> = dwellings[i]
                            .slots
                            .iter()
                            .map(|s| StoreyPosition {
                                point: s.point,
                                level: lvl,
                            })
                            .collect();
                        let home = slots.first().copied().unwrap_or(StoreyPosition {
                            point: b_pt,
                            level: lvl,
                        });
                        dwellings.push(DwellingLot {
                            building: b_pt,
                            home,
                            slots,
                            district: dwellings[i].district,
                            beds: dwellings[i].beds,
                        });
                    }
                    lvl += 1;
                }
            }
        }

        if workplaces.is_empty() {
            workplaces.push(self.player);
        }
        if groceries.is_empty() {
            groceries.push(self.player);
        }

        if urban_planning {
            let spec = urban_demographics::demographics_spec();
            let mut pool = dwellings;
            let mut district_cultures: rustc_hash::FxHashMap<Point, [u32; 5]> =
                rustc_hash::FxHashMap::default();
            let mut draw_idx = 0u64;
            while self.agents.len() < target_agents && !pool.is_empty() && draw_idx < 50_000 {
                let mut h = seed ^ draw_idx.wrapping_mul(0x9e37_79b9_7f4a_7c15);
                h ^= h >> 30;
                h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
                h ^= h >> 27;
                draw_idx += 1;

                let sample_pt = pool[(h as usize) % pool.len()].building;
                let (s_center, s_rad, s_kind, s_base) = settlements_meta
                    .iter()
                    .copied()
                    .min_by_key(|(c, _, _, _)| {
                        let dx = i64::from(c.x - sample_pt.x);
                        let dy = i64::from(c.y - sample_pt.y);
                        dx * dx + dy * dy
                    })
                    .unwrap_or((
                        sample_pt,
                        400,
                        worldgen::region::SettlementKind::Town,
                        worldgen::regional::EconomicBase::AgriculturalMarket,
                    ));
                let (sub_kind, quintile) =
                    urban_demographics::sample_ipf_household(h, s_kind, s_base);
                let monthly_income = spec.quintile_income_usd[(quintile.clamp(1, 5) - 1) as usize];
                let ages = sub_kind.sample_member_ages(h.rotate_left(19));
                let desired_beds = sub_kind.desired_bedrooms(ages.len());
                let has_kids = sub_kind.has_youth();
                let hh_culture = ((h >> 40) % 5) as u8;
                let provisional_dist =
                    f64::from(sample_pt.x - s_center.x).hypot(f64::from(sample_pt.y - s_center.y));
                let provisional_val = worldgen::regional::bid_rent_value(
                    provisional_dist,
                    f64::from(s_rad),
                    provisional_dist,
                    provisional_dist,
                    0.5,
                    900.0,
                );
                let provisional_t =
                    worldgen::regional::TransectZone::from_bid_rent(provisional_val);
                let (owns_home, has_car) = urban_demographics::sample_tenure_and_car(
                    h.rotate_left(33),
                    sub_kind,
                    quintile,
                    provisional_t,
                );

                let window = pool.len().min(12);
                let mut best_pos = 0usize;
                let mut best_score = f64::NEG_INFINITY;
                for (wi, lot) in pool.iter().enumerate().take(window) {
                    let b_pt = lot.building;
                    let d_pt = lot.district;
                    let beds = lot.beds;
                    let dist_cbd =
                        f64::from(b_pt.x - s_center.x).hypot(f64::from(b_pt.y - s_center.y));
                    let val = worldgen::regional::bid_rent_value(
                        dist_cbd,
                        f64::from(s_rad),
                        dist_cbd,
                        urban_demographics::nearest_school(b_pt, &parks).map_or(500.0, |p| {
                            f64::from(p.x - b_pt.x).hypot(f64::from(p.y - b_pt.y))
                        }),
                        0.45,
                        900.0,
                    );
                    let transect = worldgen::regional::TransectZone::from_bid_rent(val);
                    let dist_school = urban_demographics::nearest_school(b_pt, &schools)
                        .map_or(900.0, |s| {
                            f64::from(s.x - b_pt.x).hypot(f64::from(s.y - b_pt.y))
                        });
                    let dist_park = urban_demographics::nearest_school(b_pt, &parks)
                        .map_or(420.0, |p| {
                            f64::from(p.x - b_pt.x).hypot(f64::from(p.y - b_pt.y))
                        });
                    let monthly_rent_usd = 520.0 + val * 1_650.0 + f64::from(beds) * 290.0;
                    let counts = district_cultures.get(&d_pt).copied().unwrap_or([0; 5]);
                    let total: u32 = counts.iter().sum();
                    let same_share = if total > 0 {
                        f64::from(counts[hh_culture as usize]) / f64::from(total)
                    } else {
                        0.50
                    };
                    let offer = urban_demographics::DwellingOffer {
                        building: b_pt,
                        bedrooms: beds,
                        monthly_rent_usd,
                        transect,
                        dist_transit_m: dist_cbd,
                        dist_school_m: dist_school,
                        dist_park_m: dist_park,
                        culture_tag: ((b_pt.x.wrapping_mul(31) ^ b_pt.y) as u64 % 5) as u8,
                    };
                    let jitter = (((h.wrapping_add(wi as u64 * 17) & 0xff) as f64) / 255.0) - 0.5;
                    let score = urban_demographics::score_dwelling_bid_rent(
                        monthly_income,
                        desired_beds,
                        has_kids,
                        has_car,
                        hh_culture,
                        same_share,
                        &offer,
                        jitter,
                    );
                    if score > best_score {
                        best_score = score;
                        best_pos = wi;
                    }
                }
                let lot = pool.swap_remove(best_pos);
                let school = if has_kids {
                    urban_demographics::nearest_school(lot.building, &schools)
                } else {
                    None
                };
                let fav_third: Vec<Point> = third_places
                    .iter()
                    .copied()
                    .skip((draw_idx as usize) % third_places.len().max(1))
                    .take(3)
                    .collect();
                if self
                    .households
                    .generate_ipf_household_with_slots(
                        seed,
                        lot.building,
                        lot.home,
                        &lot.slots,
                        lot.district,
                        lot.beds,
                        sub_kind,
                        quintile,
                        monthly_income,
                        &ages,
                        owns_home,
                        has_car,
                        hh_culture,
                        school,
                        &workplaces,
                        fav_third,
                        &mut self.agents,
                        &mut self.social,
                    )
                    .is_some()
                {
                    let entry = district_cultures.entry(lot.district).or_insert([0; 5]);
                    entry[hh_culture as usize] += 1;
                }
            }
            self.community.seed_community_ties(
                seed,
                &self.households,
                &self.agents,
                &mut self.social,
                &third_places,
                &clinics,
            );
            for lot in pool.into_iter().take(64) {
                let offer = urban_demographics::DwellingOffer {
                    building: lot.building,
                    bedrooms: lot.beds,
                    monthly_rent_usd: 520.0 + f64::from(lot.beds) * 290.0,
                    transect: worldgen::regional::TransectZone::T4GeneralUrban,
                    dist_transit_m: 260.0,
                    dist_school_m: 340.0,
                    dist_park_m: 240.0,
                    culture_tag: ((lot.building.x.wrapping_mul(31) ^ lot.building.y) as u64 % 5)
                        as u8,
                };
                self.economy.labor_market.register_vacant_dwelling(offer);
                self.routines.available_dwellings.push(offer);
            }
        } else {
            let mut leftover_dwellings = Vec::new();
            for lot in dwellings {
                if self.agents.len() >= target_agents {
                    if leftover_dwellings.len() < 64 {
                        leftover_dwellings.push(lot);
                    }
                    continue;
                }
                self.households.generate_household_with_slots(
                    seed,
                    lot.building,
                    lot.home,
                    &lot.slots,
                    lot.district,
                    lot.beds,
                    &workplaces,
                    &mut self.agents,
                    &mut self.social,
                );
            }
            for lot in leftover_dwellings {
                let offer = urban_demographics::DwellingOffer {
                    building: lot.building,
                    bedrooms: lot.beds,
                    monthly_rent_usd: 520.0 + f64::from(lot.beds) * 290.0,
                    transect: worldgen::regional::TransectZone::T3SubUrban,
                    dist_transit_m: 280.0,
                    dist_school_m: 360.0,
                    dist_park_m: 260.0,
                    culture_tag: ((lot.building.x.wrapping_mul(31) ^ lot.building.y) as u64 % 5)
                        as u8,
                };
                self.economy.labor_market.register_vacant_dwelling(offer);
                self.routines.available_dwellings.push(offer);
            }
        }

        // Index real building & non-grid interior affordances (beds, toilets, showers, vanities,
        // kitchens, workstations, retail shelves, entertainment seats) + stair portals.
        for &(door_pt, ng_id, stair_pt) in &non_grid_bldg_records {
            self.routines.non_grid_building_ids.insert(door_pt, ng_id);
            self.routines.stair_portals.insert(door_pt, stair_pt);
            let _ = self.index_non_grid_interior_affordances(ng_id);
        }
        for &bid in &legacy_buildings_to_index {
            self.index_building_affordances(bid);
        }

        // Deduplicate venue registries & register real typed worldgen facilities (replacing the
        // old universal Bread factory loop with full Farms -> Mills/Bakeries/Dairies/SoapPaperWorks
        // -> Warehouses -> Groceries/Diners/Cafes/Entertainment/Clinics/PublicRestrooms supply chain).
        let primary_grocery = groceries.first().copied();
        let primary_warehouse = warehouses.first().copied().or(primary_grocery);

        let scale_stock = |base: u16| -> u16 {
            ((f64::from(base) * f64::from(retail_stock_scale)).round() as u32)
                .clamp(1, u32::from(u16::MAX)) as u16
        };
        let grocery_seed_cents =
            ((500_000.0 * f64::from(retail_stock_scale)).round() as i64).clamp(400_000, 650_000);
        for &shop in &groceries {
            if !self.economy.grocery_sites.contains(&shop) {
                self.economy.grocery_sites.push(shop);
                self.economy.accounts.seed_account(
                    economy::accounts::AccountId::Business(shop),
                    grocery_seed_cents,
                );
                self.economy.spoilage.seed_site_item(
                    shop,
                    stock::ItemKind::Bread,
                    scale_stock(400),
                    false,
                );
                self.economy.spoilage.seed_site_item(
                    shop,
                    stock::ItemKind::Milk,
                    scale_stock(300),
                    true,
                );
                self.economy.spoilage.seed_site_item(
                    shop,
                    stock::ItemKind::Apple,
                    scale_stock(300),
                    false,
                );
                self.economy.spoilage.seed_site_item(
                    shop,
                    stock::ItemKind::Egg,
                    scale_stock(160),
                    true,
                );
                self.economy.spoilage.seed_site_item(
                    shop,
                    stock::ItemKind::SaladGreens,
                    scale_stock(160),
                    true,
                );
                self.economy.spoilage.seed_site_item(
                    shop,
                    stock::ItemKind::Soap,
                    scale_stock(100),
                    false,
                );
                self.economy.spoilage.seed_site_item(
                    shop,
                    stock::ItemKind::BlankPaper,
                    scale_stock(120),
                    false,
                );
                self.economy.spoilage.seed_site_item(
                    shop,
                    stock::ItemKind::Bandage,
                    scale_stock(40),
                    false,
                );
                self.economy.spoilage.seed_site_item(
                    shop,
                    stock::ItemKind::Tea,
                    scale_stock(40),
                    false,
                );
            }
            self.routines
                .facility_roles
                .entry(shop)
                .or_insert(economy::FacilityRole::Grocery);
            self.register_economy_facility(shop, economy::FacilityRole::Grocery, None);
        }

        for &(site, role) in &typed_facilities {
            self.routines.facility_roles.entry(site).or_insert(role);
            let dest = match role {
                economy::FacilityRole::Farm => primary_warehouse,
                economy::FacilityRole::Mill
                | economy::FacilityRole::Bakery
                | economy::FacilityRole::Dairy
                | economy::FacilityRole::SoapPaperWorks
                | economy::FacilityRole::TextileApparelWorks
                | economy::FacilityRole::Factory => primary_warehouse,
                economy::FacilityRole::Warehouse => primary_grocery,
                economy::FacilityRole::Grocery
                | economy::FacilityRole::ClothingShop
                | economy::FacilityRole::Laundromat
                | economy::FacilityRole::Diner
                | economy::FacilityRole::Cafe
                | economy::FacilityRole::Entertainment
                | economy::FacilityRole::Clinic
                | economy::FacilityRole::PublicRestroom
                | economy::FacilityRole::School
                | economy::FacilityRole::Library
                | economy::FacilityRole::CivicBankPost
                | economy::FacilityRole::UtilityPlant
                | economy::FacilityRole::SanitationDepot => None,
            };
            if !self
                .economy
                .accounts
                .balances
                .contains_key(&economy::accounts::AccountId::Business(site))
            {
                let seed_bal = match role {
                    economy::FacilityRole::Farm
                    | economy::FacilityRole::Mill
                    | economy::FacilityRole::Bakery
                    | economy::FacilityRole::Dairy
                    | economy::FacilityRole::SoapPaperWorks
                    | economy::FacilityRole::TextileApparelWorks
                    | economy::FacilityRole::Factory
                    | economy::FacilityRole::Warehouse => 1_000_000,
                    economy::FacilityRole::Grocery | economy::FacilityRole::ClothingShop => 500_000,
                    _ => 250_000,
                };
                self.economy
                    .accounts
                    .seed_account(economy::accounts::AccountId::Business(site), seed_bal);
            }
            self.register_economy_facility(site, role, dest);
        }

        // Ensure every essential Wave 6 service role has at least 1 real discovered building
        // even on compact towns, and populate typed venue registries on `self.routines`.
        let required_roles = [
            economy::FacilityRole::Clinic,
            economy::FacilityRole::ClothingShop,
            economy::FacilityRole::Laundromat,
            economy::FacilityRole::School,
            economy::FacilityRole::Library,
            economy::FacilityRole::CivicBankPost,
            economy::FacilityRole::UtilityPlant,
            economy::FacilityRole::SanitationDepot,
            economy::FacilityRole::TextileApparelWorks,
        ];
        for req_role in required_roles {
            let has_any = self
                .routines
                .facility_roles
                .values()
                .any(|&r| r == req_role);
            if !has_any
                && let Some(&cand) = workplaces.iter().find(|&&p| {
                    matches!(
                        self.routines.facility_roles.get(&p),
                        None | Some(
                            economy::FacilityRole::Factory
                                | economy::FacilityRole::PublicRestroom
                                | economy::FacilityRole::Mill
                        )
                    )
                })
            {
                self.routines.facility_roles.insert(cand, req_role);
                self.economy
                    .accounts
                    .ensure_account(economy::accounts::AccountId::Business(cand), 350_000);
                let dest = if req_role == economy::FacilityRole::TextileApparelWorks {
                    primary_warehouse
                } else {
                    None
                };
                self.register_economy_facility(cand, req_role, dest);
            }
        }

        let sector_weights = upstream_survey_priors.as_ref().map(|p| {
            let h = p.worldgen_hint;
            (
                h.primary_sector_share_01,
                h.secondary_sector_share_01,
                h.tertiary_retail_share_01,
                h.civic_service_share_01,
            )
        });
        for &wp in &workplaces {
            if !self
                .economy
                .accounts
                .balances
                .contains_key(&economy::accounts::AccountId::Business(wp))
            {
                self.economy
                    .accounts
                    .seed_account(economy::accounts::AccountId::Business(wp), 1_000_000);
            }
            let new_role = match self.routines.facility_roles.entry(wp) {
                std::collections::hash_map::Entry::Vacant(e) => {
                    let h = (wp.x.wrapping_mul(31) ^ wp.y).unsigned_abs() % 100;
                    let role = if let Some((prim, sec, _tert, civic)) = sector_weights {
                        let p_cut = ((prim * 100.0).round() as u32).clamp(10, 45);
                        let s_cut =
                            p_cut.saturating_add(((sec * 100.0).round() as u32).clamp(20, 55));
                        let c_cut =
                            s_cut.saturating_add(((civic * 100.0).round() as u32).clamp(10, 30));
                        if h < p_cut {
                            if (h & 1) == 0 {
                                economy::FacilityRole::Mill
                            } else {
                                economy::FacilityRole::Dairy
                            }
                        } else if h < s_cut {
                            match h % 4 {
                                0 => economy::FacilityRole::Bakery,
                                1 => economy::FacilityRole::SoapPaperWorks,
                                2 => economy::FacilityRole::TextileApparelWorks,
                                _ => economy::FacilityRole::Factory,
                            }
                        } else if h < c_cut {
                            if (h & 1) == 0 {
                                economy::FacilityRole::UtilityPlant
                            } else {
                                economy::FacilityRole::SanitationDepot
                            }
                        } else {
                            economy::FacilityRole::Factory
                        }
                    } else {
                        match h % 8 {
                            0 => economy::FacilityRole::Mill,
                            1 => economy::FacilityRole::Bakery,
                            2 => economy::FacilityRole::Dairy,
                            3 => economy::FacilityRole::SoapPaperWorks,
                            4 => economy::FacilityRole::TextileApparelWorks,
                            5 => economy::FacilityRole::UtilityPlant,
                            6 => economy::FacilityRole::SanitationDepot,
                            _ => economy::FacilityRole::Factory,
                        }
                    };
                    e.insert(role);
                    Some(role)
                }
                std::collections::hash_map::Entry::Occupied(_) => None,
            };
            if let Some(role) = new_role {
                let dest = if role.is_upstream_producer() {
                    primary_warehouse
                } else {
                    None
                };
                self.register_economy_facility(wp, role, dest);
            }
        }

        // Harvest typed service sites & seed initial role-appropriate stock.
        let facility_entries: Vec<(Point, economy::FacilityRole)> = self
            .routines
            .facility_roles
            .iter()
            .map(|(&p, &r)| (p, r))
            .collect();
        for (site, role) in facility_entries {
            match role {
                economy::FacilityRole::Clinic => {
                    if !clinics.contains(&site) {
                        clinics.push(site);
                    }
                    if !self.routines.clinics.contains(&site) {
                        self.routines.clinics.push(site);
                    }
                }
                economy::FacilityRole::ClothingShop => {
                    if !self.routines.clothing_shops.contains(&site) {
                        self.routines.clothing_shops.push(site);
                    }
                    self.economy
                        .spoilage
                        .seed_site_item(site, stock::ItemKind::Cloth, 60, false);
                    self.economy
                        .spoilage
                        .seed_site_item(site, stock::ItemKind::Soap, 20, false);
                    self.seed_venue_toiletry_stock(site, 12, 24);
                }
                economy::FacilityRole::TextileApparelWorks => {
                    self.economy
                        .spoilage
                        .seed_site_item(site, stock::ItemKind::Cloth, 40, false);
                }
                economy::FacilityRole::Laundromat => {
                    if !self.routines.laundromats.contains(&site) {
                        self.routines.laundromats.push(site);
                    }
                    self.economy
                        .spoilage
                        .seed_site_item(site, stock::ItemKind::Soap, 40, false);
                    self.seed_venue_toiletry_stock(site, 12, 24);
                }
                economy::FacilityRole::School => {
                    if !self.routines.schools.contains(&site) {
                        self.routines.schools.push(site);
                    }
                    self.seed_venue_toiletry_stock(site, 12, 24);
                }
                economy::FacilityRole::Library => {
                    if !self.routines.libraries.contains(&site) {
                        self.routines.libraries.push(site);
                    }
                    self.seed_venue_toiletry_stock(site, 12, 24);
                }
                economy::FacilityRole::CivicBankPost => {
                    if !self.routines.civic_bank_posts.contains(&site) {
                        self.routines.civic_bank_posts.push(site);
                    }
                    self.seed_venue_toiletry_stock(site, 12, 24);
                }
                economy::FacilityRole::UtilityPlant => {
                    if !self.routines.utility_plants.contains(&site) {
                        self.routines.utility_plants.push(site);
                    }
                }
                economy::FacilityRole::SanitationDepot => {
                    if !self.routines.sanitation_depots.contains(&site) {
                        self.routines.sanitation_depots.push(site);
                    }
                    self.economy
                        .spoilage
                        .seed_site_item(site, stock::ItemKind::Soap, 40, false);
                    self.economy.spoilage.seed_site_item(
                        site,
                        stock::ItemKind::BlankPaper,
                        60,
                        false,
                    );
                    self.seed_venue_toiletry_stock(site, 16, 32);
                }
                _ => {}
            }
        }
        for &sch in &schools {
            if !self.routines.schools.contains(&sch) {
                self.routines.schools.push(sch);
            }
        }

        for &diner in &diners {
            if !self.routines.diners.contains(&diner) {
                self.routines.diners.push(diner);
                self.economy
                    .spoilage
                    .seed_site_item(diner, stock::ItemKind::Bread, 60, false);
                self.economy
                    .spoilage
                    .seed_site_item(diner, stock::ItemKind::Egg, 60, true);
                self.economy
                    .spoilage
                    .seed_site_item(diner, stock::ItemKind::Ham, 40, true);
                self.economy
                    .spoilage
                    .seed_site_item(diner, stock::ItemKind::SaladGreens, 50, true);
                self.economy
                    .spoilage
                    .seed_site_item(diner, stock::ItemKind::Milk, 50, true);
                self.economy
                    .spoilage
                    .seed_site_item(diner, stock::ItemKind::Meat, 40, true);
                self.seed_venue_toiletry_stock(diner, 12, 24);
            }
        }
        for &ent in &entertainment_venues {
            if !self.routines.entertainment_venues.contains(&ent) {
                self.routines.entertainment_venues.push(ent);
                self.seed_venue_toiletry_stock(ent, 12, 24);
            }
        }
        for &clinic in &clinics {
            self.economy
                .spoilage
                .seed_site_item(clinic, stock::ItemKind::Bandage, 60, false);
            self.economy
                .spoilage
                .seed_site_item(clinic, stock::ItemKind::Antiseptic, 40, false);
            self.economy
                .spoilage
                .seed_site_item(clinic, stock::ItemKind::Soap, 40, false);
            self.seed_venue_toiletry_stock(clinic, 12, 24);
        }
        for &rr in &public_restrooms {
            if self.is_indoor_or_building_tile(rr) && !self.routines.public_restrooms.contains(&rr)
            {
                self.routines.public_restrooms.push(rr);
                self.seed_venue_toiletry_stock(rr, 12, 24);
            }
        }

        // Seed economy pantries, bath toiletries, personal domestic items, per-agent wallets,
        // litter bins, adult-only workplace rosters (strictly ZERO Youth/Retiree factory jobs!),
        // AND live circadian daily routine chains aligned to FacilityRole::open_hours!
        type ChainSeed = (
            agents::AgentId,
            Point,
            Option<Point>,
            Option<Point>,
            Option<economy::FacilityRole>,
        );
        type JobAssignment = (
            agents::AgentId,
            Option<Point>,
            Option<economy::FacilityRole>,
            i64,
        );
        let mut chain_seeds: Vec<ChainSeed> = Vec::new();
        let mut job_assignments: Vec<JobAssignment> = Vec::new();
        let mut home_toiletry_sites: Vec<Point> = Vec::new();
        let mut member_wallets: Vec<(u64, i64)> = Vec::new();
        let mut home_buildings_to_index: Vec<Point> = Vec::new();
        let mut remaining_priority_sites: Vec<(Point, economy::FacilityRole)> = self
            .routines
            .clinics
            .iter()
            .take(2)
            .map(|&p| (p, economy::FacilityRole::Clinic))
            .chain(
                self.routines
                    .sanitation_depots
                    .iter()
                    .take(2)
                    .map(|&p| (p, economy::FacilityRole::SanitationDepot)),
            )
            .chain(
                self.routines
                    .utility_plants
                    .iter()
                    .take(2)
                    .map(|&p| (p, economy::FacilityRole::UtilityPlant)),
            )
            .chain(
                self.routines
                    .clothing_shops
                    .iter()
                    .take(2)
                    .map(|&p| (p, economy::FacilityRole::ClothingShop)),
            )
            .chain(
                self.routines
                    .schools
                    .iter()
                    .take(2)
                    .map(|&p| (p, economy::FacilityRole::School)),
            )
            .chain(
                self.routines
                    .libraries
                    .iter()
                    .take(1)
                    .map(|&p| (p, economy::FacilityRole::Library)),
            )
            .collect();
        let priority_site_total = remaining_priority_sites.len();
        // Steer working-age adult employment ratio directly from the P19 upstream survey prior
        // & worldgen density budget (clamped cleanly so LaborMarketState always retains a live
        // 10%..30% hiring reserve while matching survey labor participation).
        let target_lfp = match (upstream_survey_priors.as_ref(), survey_density_budget) {
            (Some(p), Some(b)) => {
                ((p.survey_labor_participation_01 * 0.70 + b.target_labor_participation_01 * 0.30)
                    .clamp(0.70, 0.88)) as f64
            }
            (Some(p), None) => f64::from(p.survey_labor_participation_01.clamp(0.70, 0.88)),
            (None, Some(b)) => f64::from(b.target_labor_participation_01.clamp(0.70, 0.88)),
            (None, None) => 0.875,
        };
        let mut adult_seen_count = 0usize;
        let mut adult_employed_count = 0usize;
        for h in &self.households.households {
            self.economy.waste.register_bin(h.home, h.building, 24);
            for &(item, qty, refrig) in &households::STARTER_PANTRY_ITEMS {
                self.economy
                    .spoilage
                    .seed_site_item(h.home.point, item, qty, refrig);
            }
            home_toiletry_sites.push(h.home.point);
            if home_buildings_to_index.len() < 128 && !home_buildings_to_index.contains(&h.building)
            {
                home_buildings_to_index.push(h.building);
            }
            households::seed_household_starter_items(&mut self.agents, h);
            let demo = self.households.demographics.get(&h.id);
            let third = demo
                .and_then(|d| d.third_places.first().copied())
                .or_else(|| {
                    entertainment_venues
                        .iter()
                        .chain(diners.iter())
                        .chain(parks.iter())
                        .chain(third_places.iter())
                        .chain(groceries.iter())
                        .copied()
                        .min_by_key(|&p| {
                            p.x.abs_diff(h.home.point.x) + p.y.abs_diff(h.home.point.y)
                        })
                });
            for (m_idx, m) in h.members.iter().enumerate() {
                let start_wallet = match m.bracket {
                    households::AgeBracket::Youth => 2_000,
                    households::AgeBracket::Adult => 6_000,
                    households::AgeBracket::Retiree => 8_000,
                };
                member_wallets.push((m.stable_id.max(1), start_wallet));
                let own_home = h.slot_for_member(m_idx).point;
                match m.bracket {
                    households::AgeBracket::Youth | households::AgeBracket::Retiree => {
                        // Youth (<18) attend school; Retirees (>=65) live on pension 閳?ZERO factory jobs!
                        job_assignments.push((m.agent, None, None, 0));
                        chain_seeds.push((m.agent, own_home, None, third, None));
                    }
                    households::AgeBracket::Adult => {
                        let cur_adult_idx = adult_seen_count;
                        adult_seen_count += 1;
                        let local_priority_pos =
                            remaining_priority_sites.iter().position(|&(p, _)| {
                                p.x.abs_diff(own_home.x)
                                    .saturating_add(p.y.abs_diff(own_home.y))
                                    <= 240
                            });
                        // Steer adult employment ratio toward the P19 survey labor participation
                        // prior while leaving a dynamic hiring reserve for LaborMarketState.
                        let target_employed_so_far =
                            ((adult_seen_count as f64) * target_lfp).round() as usize;
                        let defer_to_hiring_pool = local_priority_pos.is_none()
                            && cur_adult_idx >= priority_site_total
                            && adult_employed_count >= target_employed_so_far;
                        if defer_to_hiring_pool {
                            job_assignments.push((m.agent, None, None, 0));
                            chain_seeds.push((m.agent, own_home, None, third, None));
                        } else {
                            let (assigned_wp, assigned_role) = if let Some(pos) = local_priority_pos
                            {
                                let (p, r) = remaining_priority_sites.remove(pos);
                                (Some(p), Some(r))
                            } else {
                                let wp_opt = m
                                    .workplace
                                    .filter(|&w| {
                                        w.x.abs_diff(own_home.x)
                                            .saturating_add(w.y.abs_diff(own_home.y))
                                            <= 240
                                    })
                                    .or_else(|| {
                                        workplaces
                                            .iter()
                                            .copied()
                                            .filter(|&w| {
                                                w.x.abs_diff(own_home.x)
                                                    .saturating_add(w.y.abs_diff(own_home.y))
                                                    <= 240
                                            })
                                            .min_by_key(|&w| {
                                                w.x.abs_diff(own_home.x)
                                                    .saturating_add(w.y.abs_diff(own_home.y))
                                            })
                                    });
                                let role_opt = wp_opt
                                    .and_then(|wp| self.routines.facility_roles.get(&wp).copied());
                                (wp_opt, role_opt)
                            };
                            if let Some(wp) = assigned_wp {
                                adult_employed_count += 1;
                                self.economy
                                    .production
                                    .assign_worker(wp, m.agent, Some(h.id));
                            }
                            let wage = assigned_role.map_or(0, |r| r.hourly_wage_cents());
                            job_assignments.push((m.agent, assigned_wp, assigned_role, wage));
                            chain_seeds.push((
                                m.agent,
                                own_home,
                                assigned_wp,
                                third,
                                assigned_role,
                            ));
                        }
                    }
                }
            }
        }
        for (agent, wp, role, wage) in job_assignments {
            let _ = self.households.assign_member_job(agent, wp, role, wage);
        }
        for hp in home_toiletry_sites {
            self.seed_venue_toiletry_stock(
                hp,
                households::STARTER_HOME_TOILET_PAPER_ROLLS,
                households::STARTER_HOME_SOAP_USES,
            );
        }
        for (sid, wallet_cents) in member_wallets {
            self.ensure_agent_wallet(sid, wallet_cents);
        }
        for hb in home_buildings_to_index {
            if let Some(&ng_id) = self.routines.non_grid_building_ids.get(&hb) {
                let _ = self.index_non_grid_interior_affordances(ng_id);
            } else {
                self.index_building_affordances(hb);
            }
        }
        for (agent, home_pt, day_dest, third_pt, role_opt) in chain_seeds {
            self.init_seeded_daily_chain(agent, home_pt, day_dest);
            if let Some(st) = self.routines.agents.get_mut(&agent) {
                st.third_place = third_pt;
                // Align shift template with FacilityRole::open_hours so daytime-only venues
                // (schools, shops, libraries, offices, farms, mills) don't run phantom night shifts!
                if let (Some(chain), Some(role)) = (st.chain.as_mut(), role_opt) {
                    let (open_m, close_m) = role.open_hours();
                    if close_m <= 22 * 60 && open_m >= 6 * 60 {
                        chain.shift = if (u64::from(agent.0) & 1) == 0 {
                            clock::ShiftTemplate::Day
                        } else {
                            clock::ShiftTemplate::Early
                        };
                        chain.alarm_minute = chain.shift.wake_minute();
                        chain.bedtime_minute = chain.shift.bedtime_minute();
                        st.alarm_minute = Some(chain.alarm_minute);
                    }
                }
            }
        }
        self.seed_economy_baseline(25_000);
        self.spawn_household_commute_vehicles();
        self.seed_wildlife_around(self.player);
        if matches!(self.worldgen(), WorldSource::Region(_)) {
            self.ensure_farcamp_wave();
        }
        self.survey_priors = upstream_survey_priors;
        self.survey_quota_verification = self.verify_survey_demographic_quotas();
    }

    /// Read-only access to the attached `P21` *Farcamp* reversible wilderness wave-ecology field
    /// (auto-initialized via [`Self::ensure_farcamp_wave`] on live regional worlds; lazy on
    /// compact expeditions).
    ///
    /// Strictly non-citizen (wilderness fauna, flora/forage, forensic continuum scars, and
    /// pre-entry wilderness flows); never serialized into `SLSAVE01` wire format.
    pub fn farcamp_wave(&self) -> Option<&farcamp_wave::FarcampWaveField> {
        self.farcamp_wave.as_ref()
    }

    /// Mutable access to the attached `P21` *Farcamp* reversible wilderness wave-ecology field.
    pub fn farcamp_wave_mut(&mut self) -> Option<&mut farcamp_wave::FarcampWaveField> {
        self.farcamp_wave.as_mut()
    }

    /// Attach or detach a [`farcamp_wave::FarcampWaveField`] on this sandbox.
    pub fn set_farcamp_wave(&mut self, field: Option<farcamp_wave::FarcampWaveField>) {
        self.farcamp_wave = field;
    }

    /// Read-only access to the attached `P23` live regional [`tensor_network::HybridRingTtn`]
    /// governing entangled regional ecological regimes inside `self.farcamp_wave`.
    pub fn regional_ecology_ttn(&self) -> Option<&tensor_network::HybridRingTtn> {
        self.farcamp_wave.as_ref().map(|f| f.ecology_ttn())
    }

    /// Idempotently initialize the `P21` *Farcamp* wave-ecology field anchored to this sandbox's
    /// regional `P19` `Xar<SurveyMacroCell>` prior and `P23` [`tensor_network::HybridRingTtn`]
    /// built directly from `region.atlas().settlements()` (or deterministic seed prior for
    /// expeditions).
    pub fn ensure_farcamp_wave(&mut self) -> &mut farcamp_wave::FarcampWaveField {
        let seed = self.seed();
        if self.farcamp_wave.is_none() {
            let field = match self.worldgen() {
                WorldSource::Region(region) => {
                    let params =
                        pseudo_survey::PseudoSurveyParams::inferred_from_regional_world(region);
                    let dataset = pseudo_survey::OntologicalSurveySynthesizer::synthesize(&params);
                    farcamp_wave::FarcampWaveField::from_regional_world(region, &dataset)
                }
                WorldSource::Expedition(_) => farcamp_wave::FarcampWaveField::new(seed),
            };
            self.farcamp_wave = Some(field);
        }
        self.farcamp_wave
            .get_or_insert_with(|| farcamp_wave::FarcampWaveField::new(seed))
    }

    /// Derive live `(forensic_scar_energy, forage_biomass_kg, pre_entry_flow_units)` inputs for
    /// folding `coord` from actual chunk terrain, seasonal weather, pasture yields, active fauna,
    /// vehicles, and pedestrian traffic rather than synthetic placeholder constants.
    fn sample_chunk_wilderness_fold_inputs(
        &self,
        coord: ChunkCoord,
        chunk: Option<&Chunk>,
    ) -> (f64, f64, f64) {
        let origin = coord.origin();
        let center = Point::new(
            origin.x.saturating_add(CHUNK_SIZE / 2),
            origin.y.saturating_add(CHUNK_SIZE / 2),
        );
        let wx = self.weather_at(center);

        let mut grass_tiles = 0_u32;
        let mut field_tiles = 0_u32;
        let mut forest_tiles = 0_u32;
        let mut road_tiles = 0_u32;
        let mut soft_ground_tiles = 0_u32;
        if let Some(ch) = chunk {
            for ly in 0..CHUNK_SIZE {
                for lx in 0..CHUNK_SIZE {
                    let pt = Point::new(origin.x + lx, origin.y + ly);
                    let Some(tile) = ch.tile(pt) else {
                        continue;
                    };
                    match tile.terrain {
                        Terrain::Grass => {
                            grass_tiles += 1;
                            soft_ground_tiles += 1;
                        }
                        Terrain::Field => {
                            field_tiles += 1;
                            soft_ground_tiles += 1;
                        }
                        Terrain::Forest => {
                            forest_tiles += 1;
                            soft_ground_tiles += 1;
                        }
                        Terrain::Sand => {
                            soft_ground_tiles += 1;
                        }
                        Terrain::Road | Terrain::Bridge | Terrain::Pavement => {
                            road_tiles += 1;
                        }
                        _ => {}
                    }
                }
            }
        } else {
            // Compact 4x4 fallback sample if the chunk was already evicted from `self.resident`.
            for sy in (2..CHUNK_SIZE).step_by(6) {
                for sx in (2..CHUNK_SIZE).step_by(6) {
                    let pt = Point::new(origin.x + sx, origin.y + sy);
                    if !pt.in_bounds() {
                        continue;
                    }
                    match self.tile(pt).terrain {
                        Terrain::Grass => {
                            grass_tiles += 36;
                            soft_ground_tiles += 36;
                        }
                        Terrain::Field => {
                            field_tiles += 36;
                            soft_ground_tiles += 36;
                        }
                        Terrain::Forest => {
                            forest_tiles += 36;
                            soft_ground_tiles += 36;
                        }
                        Terrain::Sand => soft_ground_tiles += 36,
                        Terrain::Road | Terrain::Bridge | Terrain::Pavement => road_tiles += 36,
                        _ => {}
                    }
                }
            }
        }

        let season_forage_mult = match wx.season {
            weather::Season::Spring => 1.15,
            weather::Season::Summer => 1.25,
            weather::Season::Autumn => 0.88,
            weather::Season::Winter => 0.45,
        };
        let moisture_mult = (0.75 + f64::from(wx.moisture) / 1_600.0).clamp(0.65, 1.35);
        let pasture_bonus_kg: f64 = self
            .pasture_yields
            .iter()
            .filter(|(pt, _)| pt.chunk() == coord)
            .map(|(_, totals)| {
                f64::from(
                    totals
                        .milk
                        .saturating_add(totals.eggs)
                        .saturating_add(totals.meat),
                ) * 1.5
            })
            .sum();
        let terrain_forage_kg = (f64::from(grass_tiles) * 0.14
            + f64::from(field_tiles) * 0.24
            + f64::from(forest_tiles) * 0.18)
            * season_forage_mult
            * moisture_mult;
        let forage_biomass_kg = (terrain_forage_kg + pasture_bonus_kg).clamp(0.0, 450.0);

        // Live disturbance & granular continuum scar energy from vehicles, residents, fauna,
        // storm severity, and rain/snow soft-soil deformation susceptibility.
        let fauna_in_cell = self
            .fauna
            .animals
            .iter()
            .filter(|a| a.pos.chunk() == coord)
            .count() as f64;
        let vehicles_in_cell = self
            .parking
            .vehicles
            .values()
            .filter(|v| v.parked_at.chunk() == coord)
            .count() as f64;
        let agents_in_cell = self
            .agents
            .kinematics()
            .iter()
            .filter(|k| {
                (k.flags & agents::FLAG_ALIVE) != 0 && Point::new(k.pos_x, k.pos_y).chunk() == coord
            })
            .count() as f64;
        let wet_or_snow_soil_gain = if wx.is_raining() || wx.is_freezing() {
            1.65
        } else {
            1.0
        };
        let soft_frac =
            (f64::from(soft_ground_tiles) / f64::from(CHUNK_SIZE * CHUNK_SIZE)).clamp(0.0, 1.0);
        let storm_scar =
            f64::from(wx.storm_fault_severity_01()) * 14.0 + f64::from(wx.precipitation) * 0.006;
        let traffic_scar = (vehicles_in_cell * 3.2 + agents_in_cell * 0.75 + fauna_in_cell * 0.55)
            * (0.35 + 0.65 * soft_frac)
            * wet_or_snow_soil_gain;
        let forensic_scar_energy = (storm_scar + traffic_scar).clamp(0.0, 250.0);

        // Pre-entry wilderness / caravan flow pressure driven by road connectivity & local activity.
        let road_frac =
            (f64::from(road_tiles) / f64::from(CHUNK_SIZE * CHUNK_SIZE)).clamp(0.0, 1.0);
        let pre_entry_flow_units = (1.5
            + road_frac * 24.0
            + vehicles_in_cell * 1.8
            + agents_in_cell * 0.4
            + fauna_in_cell * 0.35)
            .clamp(0.5, 64.0);

        (
            forensic_scar_energy,
            forage_biomass_kg,
            pre_entry_flow_units,
        )
    }

    /// Periodic regional cadence hook advancing all folded `P21` *Farcamp* wilderness wave cells
    /// in `O(folded_cells)` closed form and resolving entangled cardinal border migrations.
    pub fn step_farcamp_wave_if_due(&mut self, tick: u64) {
        const FARCAMP_PULSE_INTERVAL_TICKS: u64 = 60;
        if tick
            < self
                .last_farcamp_pulse_tick
                .saturating_add(FARCAMP_PULSE_INTERVAL_TICKS)
        {
            return;
        }
        let dt_ticks = tick.saturating_sub(self.last_farcamp_pulse_tick);
        self.last_farcamp_pulse_tick = tick;
        let dt_secs = dt_ticks as f64 * WORLD_TICK.as_secs_f64();
        if dt_secs <= 0.0 {
            return;
        }
        let Some(field) = self.farcamp_wave.as_mut() else {
            return;
        };
        if field.folded_chunk_count() == 0 {
            return;
        }
        if let Err(err) = field.advance_all_closed_form(dt_secs) {
            debug_assert!(false, "P21 advance_all_closed_form failed: {err}");
        }
        if field.folded_chunk_count() >= 2
            && let Err(err) = field.resolve_entangled_border_migrations(dt_secs)
        {
            debug_assert!(
                false,
                "P21 resolve_entangled_border_migrations failed: {err}"
            );
        }
    }

    /// Fold non-citizen wilderness [`fauna::AnimalAgent`]s inside `coord` (along with wild forage
    /// biomass, residual forensic scar energy, and pre-entry flow units) into `self.farcamp_wave`,
    /// removing only those folded non-citizen animals from active `self.fauna` without ever
    /// touching named citizens in `self.agents` or `self.county_shards`.
    pub fn fold_wilderness_chunk(
        &mut self,
        coord: ChunkCoord,
        forensic_scar_energy: f64,
        forage_biomass_kg: f64,
        pre_entry_flow_units: f64,
    ) -> Result<farcamp_wave::WaveCellSummary, xar_contracts::ContractViolation> {
        let epoch_secs = self.inhabitant_tick() as f64 * WORLD_TICK.as_secs_f64();
        let mut folded_animals = Vec::new();
        let mut remaining_animals = Vec::with_capacity(self.fauna.animals.len());
        for animal in self.fauna.animals.iter().copied() {
            if animal.pos.chunk() == coord {
                folded_animals.push(animal);
            } else {
                remaining_animals.push(animal);
            }
        }
        let snapshot = farcamp_wave::WildernessChunkSnapshot {
            coord,
            animals: folded_animals,
            fauna_biomass_residual_kg: 0.0,
            forage_biomass_kg,
            forensic_scar_energy,
            pre_entry_flow_units,
            epoch_secs,
        };
        let summary = self
            .ensure_farcamp_wave()
            .fold_chunk_to_wave_summary(&snapshot)?;
        let next_id = self.fauna.next_id();
        self.fauna.restore(remaining_animals, next_id);
        Ok(summary)
    }

    /// Advance a folded wilderness chunk in `O(1)` closed form up to `target_epoch_secs`,
    /// remove it from the active folded wave set (preventing double-counting during subsequent
    /// closed-form sweeps and border migrations), validate every materialized non-citizen
    /// [`fauna::AnimalAgent`] position against walkability / water / building footprints, and
    /// restore them into `self.fauna`. Returns `Ok(None)` if `coord` is not currently folded.
    pub fn unfold_wilderness_chunk(
        &mut self,
        coord: ChunkCoord,
        target_epoch_secs: f64,
    ) -> Result<Option<farcamp_wave::UnfoldedWildernessChunk>, xar_contracts::ContractViolation>
    {
        let Some(mut field) = self.farcamp_wave.take() else {
            return Ok(None);
        };
        if field.summary_for(coord).is_none() {
            self.farcamp_wave = Some(field);
            return Ok(None);
        }
        let next_id = self.fauna.next_id();
        let res = field.unfold_wilderness_chunk_with_filter(
            coord,
            target_epoch_secs,
            next_id,
            |species, pt| {
                self.is_fauna_species_tile_allowed(species, pt)
                    && (species.water_loving() || self.is_walkable(pt))
            },
        );
        self.farcamp_wave = Some(field);
        let unfolded = res?;
        let mut animals = std::mem::take(&mut self.fauna.animals);
        animals.retain(|a| a.pos.chunk() != coord);
        let mut max_next_id = next_id;
        for animal in &unfolded.snapshot.animals {
            max_next_id = max_next_id.max(animal.id.saturating_add(1));
            animals.push(*animal);
        }
        self.fauna.restore(animals, max_next_id);
        Ok(Some(unfolded))
    }

    /// Upstream `P19` calibrated settlement survey priors attached during
    /// [`Self::populate_regional_living_world`] (`None` on expedition or unpopulated worlds).
    pub fn settlement_survey_priors(&self) -> Option<&pseudo_survey::SettlementSurveyPriors> {
        self.survey_priors.as_ref()
    }

    /// Compute read-only `P19` upstream settlement survey priors for an arbitrary atlas
    /// `settlement_idx` on regional worlds.
    pub fn settlement_survey_priors_for(
        &self,
        settlement_idx: usize,
    ) -> Option<pseudo_survey::SettlementSurveyPriors> {
        match self.worldgen() {
            WorldSource::Region(region) => {
                pseudo_survey::settlement_survey_priors(region, settlement_idx)
            }
            WorldSource::Expedition(_) => None,
        }
    }

    /// Cached demographic-quota verification report captured after
    /// [`Self::populate_regional_living_world`].
    pub fn survey_quota_verification(
        &self,
    ) -> Option<&pseudo_survey::RegionalDemographicQuotaVerification> {
        self.survey_quota_verification.as_ref()
    }

    /// Evaluate live realized household, workforce, and retail facility counts against the
    /// attached `P19` upstream [`pseudo_survey::SettlementSurveyPriors`].
    pub fn verify_survey_demographic_quotas(
        &self,
    ) -> Option<pseudo_survey::RegionalDemographicQuotaVerification> {
        let priors = self.survey_priors.as_ref()?;
        let mut realized_employed_adults = 0_usize;
        let mut realized_working_age_adults = 0_usize;
        for h in &self.households.households {
            for m in &h.members {
                if m.bracket == households::AgeBracket::Adult {
                    realized_working_age_adults += 1;
                    if m.workplace.is_some() {
                        realized_employed_adults += 1;
                    }
                }
            }
        }
        let realized_retail_grocery_sites = self
            .routines
            .facility_roles
            .values()
            .filter(|&&r| {
                matches!(
                    r,
                    economy::FacilityRole::Grocery
                        | economy::FacilityRole::ClothingShop
                        | economy::FacilityRole::Diner
                        | economy::FacilityRole::Cafe
                )
            })
            .count()
            .max(self.economy.grocery_sites.len());
        let counts = pseudo_survey::RealizedDemographicCounts {
            realized_agents: self.agents.len(),
            realized_households: self.households.households.len(),
            realized_employed_adults,
            realized_working_age_adults,
            realized_workplace_sites: self.routines.facility_roles.len(),
            realized_retail_grocery_sites,
        };
        Some(pseudo_survey::verify_regional_demographic_quotas(
            priors, &counts,
        ))
    }

    /// Spawn physical household-owned `ParkedVehicle`s (`Car` for `has_car` households and
    /// `Bicycle` for selected car-free adult households) at valid residential curb/road/driveway
    /// bays strictly clear of doors so NPC commuters drive real vehicles on the road network.
    fn spawn_household_commute_vehicles(&mut self) {
        let mut spawned_cars = 0usize;
        let mut spawned_bikes = 0usize;
        let mut owned_households: rustc_hash::FxHashSet<u64> = self
            .parking
            .vehicles
            .values()
            .filter_map(|v| v.owner_household)
            .collect();
        let mut occupied_cells: rustc_hash::FxHashSet<Point> = self
            .parking
            .vehicles
            .values()
            .map(|v| v.parked_at)
            .collect();
        let mut curb_slot_cache: rustc_hash::FxHashMap<
            ChunkCoord,
            Vec<worldgen::regional::nav_topology::CurbCarSlot2D>,
        > = rustc_hash::FxHashMap::default();
        let candidates: Vec<(u64, Point, bool)> = self
            .households
            .households
            .iter()
            .filter_map(|h| {
                let has_adult = h
                    .members
                    .iter()
                    .any(|m| m.bracket == households::AgeBracket::Adult);
                if !has_adult {
                    return None;
                }
                let has_car = self
                    .households
                    .demographics
                    .get(&h.id)
                    .is_some_and(|d| d.has_car);
                Some((h.id, h.building, has_car))
            })
            .collect();

        for (hh_id, bldg, has_car) in candidates {
            if owned_households.contains(&hh_id) {
                continue;
            }
            let kind = if has_car && spawned_cars < 48 {
                nav::VehicleKind::Car
            } else if !has_car && spawned_bikes < 32 {
                nav::VehicleKind::Bicycle
            } else {
                continue;
            };

            let mut spot: Option<(Point, u8)> = None;
            if let WorldSource::Region(region) = self.worldgen()
                && region.features().non_grid_towns
            {
                let chunk = bldg.chunk();
                let slots = curb_slot_cache.entry(chunk).or_insert_with(|| {
                    worldgen::regional::nav_topology::non_grid_curb_car_slots_in_chunk(
                        region, chunk,
                    )
                });
                if let Some(slot) = slots
                    .iter()
                    .filter(|s| {
                        s.cell
                            .x
                            .abs_diff(bldg.x)
                            .saturating_add(s.cell.y.abs_diff(bldg.y))
                            <= 20
                            && !occupied_cells.contains(&s.cell)
                    })
                    .min_by_key(|s| {
                        s.cell
                            .x
                            .abs_diff(bldg.x)
                            .saturating_add(s.cell.y.abs_diff(bldg.y))
                    })
                {
                    let facing = if slot.forward[0].abs() >= slot.forward[1].abs() {
                        if slot.forward[0] >= 0.0 { 1 } else { 3 }
                    } else if slot.forward[1] >= 0.0 {
                        2
                    } else {
                        0
                    };
                    spot = Some((slot.cell, facing));
                }
            }

            if spot.is_none() {
                'scan: for r in 2..=6i32 {
                    for dy in -r..=r {
                        for dx in -r..=r {
                            if dx.abs().max(dy.abs()) != r {
                                continue;
                            }
                            let pt = Point::new(bldg.x + dx, bldg.y + dy);
                            if !pt.in_bounds() || occupied_cells.contains(&pt) {
                                continue;
                            }
                            // Fast O(1) `base_tile` + non-grid OBB filter before touching full tile projection.
                            let terrain = self.base_tile(pt).terrain;
                            if !matches!(terrain, Terrain::Road | Terrain::Pavement)
                                || self.is_blocked_by_non_grid_building(pt)
                                || self.is_indoor_or_building_tile(pt)
                                || [(1, 0), (-1, 0), (0, 1), (0, -1)]
                                    .into_iter()
                                    .any(|(ox, oy)| {
                                        let nb = Point::new(pt.x + ox, pt.y + oy);
                                        nb.in_bounds() && self.is_indoor_or_building_tile(nb)
                                    })
                            {
                                continue;
                            }
                            let ok_surface = match kind {
                                nav::VehicleKind::Car => {
                                    self.is_motor_drivable_surface_for_route(pt, kind)
                                }
                                _ => true,
                            };
                            if ok_surface && self.ground_is_walkable_without_stretcher(pt) {
                                spot = Some((pt, ((hh_id % 4) as u8)));
                                break 'scan;
                            }
                        }
                    }
                }
            }

            if let Some((at, facing)) = spot {
                let bay = self.parking.register_bay(at, facing, kind);
                self.parking
                    .spawn_vehicle_with_facing(kind, Some(hh_id), Some(bay), at, facing);
                owned_households.insert(hh_id);
                occupied_cells.insert(at);
                if kind == nav::VehicleKind::Car {
                    spawned_cars += 1;
                } else {
                    spawned_bikes += 1;
                }
            }
        }
    }

    /// Lightweight O(1)-friendly regional supply-chain, freight-delivery, venue-demand, and
    /// housing-pressure snapshot for client HUDs, `[M]` Atlas overlays, and ambient freight vans.
    pub fn world_supply_snapshot(&self) -> economy::WorldSupplySnapshot {
        self.economy_world_supply_snapshot()
    }

    /// Lightweight living-world step invoked by `world_time::advance_time_budgeted` during
    /// ordinary interactive play so walking/driving runs the exact same live ecosystem as 24h
    /// soaks while preserving 80+ FPS frame budgets. Re-entrancy guarded (`never` calls
    /// `advance_time_budgeted`).
    pub fn step_living_world_budgeted(&mut self, elapsed_ticks: u64) {
        if elapsed_ticks == 0 || self.stepping_living_world {
            return;
        }
        let tick = self.world_clock().total_ticks;
        self.step_farcamp_wave_if_due(tick);
        if self.agents.is_empty() || self.households.households.is_empty() {
            return;
        }
        self.stepping_living_world = true;
        self.living_budget_accum = self.living_budget_accum.saturating_add(elapsed_ticks);
        let parallel = self.agents.len() >= 512;
        self.step_living_world_inner(elapsed_ticks, parallel);
        self.stepping_living_world = false;
    }

    fn step_living_world_inner(&mut self, slice: u64, parallel_tier1: bool) {
        let clock = self.world_clock();
        let tick = clock.total_ticks;
        let day = (tick / economy::spoilage::TICKS_PER_DAY) as u32;
        self.households.maybe_rollover_year(clock.year);
        let has_routines = !self.routines.agents.is_empty();
        self.tiers.set_routines_manage_needs(has_routines);
        if !self.agents.is_empty() {
            self.tiers.fast_forward_tier2(&mut self.agents, tick);
        }

        self.step_circadian_routines(slice);
        self.step_crowd_tiers(parallel_tier1);
        self.tiers.set_routines_manage_needs(false);
        self.step_economy_ticks(slice);

        // Weather & peak-load utility faults + Blackboard work-ticket publishing (every 30 ticks).
        if tick >= self.routines.last_utility_fault_tick.saturating_add(30) {
            self.routines.last_utility_fault_tick = tick;
            self.ai_state.blackboard.expire_stale(tick);
            let mut district_loads: rustc_hash::FxHashMap<Point, u32> =
                rustc_hash::FxHashMap::default();
            for h in &self.households.households {
                let anchor = self.district_anchor_at(h.district);
                *district_loads.entry(anchor).or_default() += h.members.len() as u32;
            }
            let load_vec: Vec<(Point, u32)> = district_loads.into_iter().collect();
            let new_faults = self.step_weather_and_load_faults(&load_vec);
            for (dist_pt, _reason) in new_faults {
                self.ai_state.blackboard.post_ticket(
                    dist_pt,
                    dist_pt,
                    ai::blackboard::BlackboardJobKind::RepairRelay,
                    StoreyPosition {
                        point: dist_pt,
                        level: 0,
                    },
                    None,
                    Some(90),
                    tick,
                    180,
                );
            }
            for dirty_rr in self.dirty_restrooms().into_iter().take(8) {
                let dist = self.district_anchor_at(dirty_rr);
                self.ai_state.blackboard.post_ticket(
                    dirty_rr,
                    dist,
                    ai::blackboard::BlackboardJobKind::EmptyLitterBin,
                    StoreyPosition {
                        point: dirty_rr,
                        level: 0,
                    },
                    None,
                    Some(75),
                    tick,
                    120,
                );
            }
        }

        // Self-adjusting LaborMarketState hiring, transfers & daily retiree pensions (every 60 ticks).
        if tick >= self.routines.last_labor_pulse_tick.saturating_add(60) {
            self.routines.last_labor_pulse_tick = tick;
            let adj = self.step_labor_market_adjustment();
            if adj.hires > 0 || adj.transfers > 0 {
                let updated_jobs: Vec<(agents::AgentId, Option<Point>)> = self
                    .households
                    .households
                    .iter()
                    .flat_map(|h| h.members.iter())
                    .map(|m| {
                        let wp = if m.bracket == households::AgeBracket::Adult {
                            m.workplace
                        } else {
                            None
                        };
                        (m.agent, wp)
                    })
                    .collect();
                for (agent, wp) in updated_jobs {
                    if let Some(st) = self.routines.agents.get_mut(&agent)
                        && let Some(chain) = st.chain.as_mut()
                        && chain.workplace != wp
                    {
                        chain.workplace = wp;
                        self.routines.circuits.remove(&agent);
                    }
                }
            }
        }

        // Periodic household relocation toward closer jobs / better bid-rent fit (every 360 ticks).
        if tick >= self.routines.last_relocation_tick.saturating_add(360)
            && !self.routines.available_dwellings.is_empty()
        {
            self.routines.last_relocation_tick = tick;
            let candidates = self.routines.available_dwellings.clone();
            let moved = self.evaluate_household_relocations(&candidates);
            if moved > 0 {
                let mut relocated_agents: Vec<(agents::AgentId, Point)> = Vec::new();
                for h_idx in 0..self.households.households.len() {
                    let bldg = self.households.households[h_idx].building;
                    let home_sp = self.households.households[h_idx].home;
                    let slots_stale = self.households.households[h_idx]
                        .member_slots
                        .first()
                        .is_none_or(|s| {
                            s.point
                                .x
                                .abs_diff(bldg.x)
                                .saturating_add(s.point.y.abs_diff(bldg.y))
                                > 24
                        });
                    if slots_stale {
                        let new_slots = if let Some(&ng_id) =
                            self.routines.non_grid_building_ids.get(&bldg)
                            && let WorldSource::Region(region) = self.worldgen()
                            && let Some(fx) = region.non_grid_interior_fixtures(ng_id)
                        {
                            let mut s: Vec<StoreyPosition> = fx
                                .beds
                                .iter()
                                .chain(fx.dining_seats.iter())
                                .map(|a| StoreyPosition {
                                    point: a.point,
                                    level: a.level,
                                })
                                .take(5)
                                .collect();
                            if s.is_empty() {
                                s.push(StoreyPosition {
                                    point: fx.entry,
                                    level: 0,
                                });
                            }
                            s
                        } else {
                            vec![home_sp]
                        };
                        let h = &mut self.households.households[h_idx];
                        h.home = new_slots[0];
                        h.member_slots = new_slots;
                    }
                    let h = &self.households.households[h_idx];
                    for (i, m) in h.members.iter().enumerate() {
                        relocated_agents.push((m.agent, h.slot_for_member(i).point));
                    }
                }
                for (agent, home_pt) in relocated_agents {
                    if let Some(st) = self.routines.agents.get_mut(&agent)
                        && let Some(chain) = st.chain.as_mut()
                        && chain.home != home_pt
                    {
                        chain.home = home_pt;
                        self.routines.circuits.remove(&agent);
                    }
                }
            }
        }

        self.households.step_family_dinners_with_pantry(
            day,
            clock.minute_of_day,
            tick,
            &mut self.agents,
            &mut self.social,
            &mut self.economy.spoilage,
            &mut self.economy.waste,
        );
        if tick.is_multiple_of(360) || (slice > 1 && tick / 360 > tick.saturating_sub(slice) / 360)
        {
            self.households
                .step_coworker_meetings(tick, &mut self.agents, &mut self.social);
        }
        if !self.community.groups.is_empty() {
            self.community.step_community_meetings(
                day,
                clock.minute_of_day,
                tick,
                &mut self.social,
            );
            if day >= self.community.last_life_course_day.saturating_add(90) {
                self.community.last_life_course_day = day;
                self.community.step_seasonal_life_course(
                    &mut self.households,
                    &mut self.agents,
                    &mut self.social,
                );
            }
        }
        self.step_fauna_ticks(slice.min(4));
        self.step_farcamp_wave_if_due(tick);
        if tick.is_multiple_of(360) || (slice > 1 && tick / 360 > tick.saturating_sub(slice) / 360)
        {
            let farms: Vec<Point> = match self.worldgen() {
                WorldSource::Region(r) => r.livestock_farms().iter().map(|f| f.id).collect(),
                WorldSource::Expedition(_) => Vec::new(),
            };
            for fid in farms {
                self.step_pasture_yields(fid, 1);
            }
        }
        self.step_perception_tick();
        if let Some(store) = self.county_shards.as_mut() {
            store.step_parallel_tick(self.player);
        }
    }

    /// Advance the integrated living world simulation (`WorldClock`, `RoutineWorldState`,
    /// `TierSim`, economy, households, cross-address social, wildlife, livestock pastures,
    /// and perception) without clock-vs-tick drift.
    pub fn step_living_world(&mut self, ticks: u64) {
        if ticks == 0 {
            return;
        }
        let max_slice = if self.agents.len() > 512 && ticks >= 10 {
            5u64
        } else {
            1u64
        };
        let mut remaining = ticks;
        while remaining > 0 {
            let slice = remaining.min(max_slice);
            remaining -= slice;

            // Guard `advance_time_budgeted` so its `step_living_world_budgeted` hook never
            // double-steps inside `step_living_world`.
            self.stepping_living_world = true;
            self.advance_time_budgeted(WORLD_TICK.saturating_mul(slice.min(4_096) as u32), slice);
            self.step_living_world_inner(slice, true);
            self.stepping_living_world = false;
        }
    }
}

fn cardinal_neighbors(a: Point, b: Point) -> bool {
    a.in_bounds() && b.in_bounds() && a.x.abs_diff(b.x).saturating_add(a.y.abs_diff(b.y)) == 1
}

/// Returns `true` when an already-resident chunk at `coord` should remain retained
/// around `center` given cardinal OR diagonal 2D cone prefetch `lead`
/// (`UNLOAD_RADIUS = STREAM_RADIUS + 1` hysteresis).
pub fn chunk_retained_for_stream(
    coord: ChunkCoord,
    center: ChunkCoord,
    (forward_x, forward_y): (i32, i32),
) -> bool {
    let dx = coord.x - center.x;
    let dy = coord.y - center.y;
    let range = dx.abs().max(dy.abs());
    if range <= UNLOAD_RADIUS {
        return true;
    }
    if forward_x == 0 && forward_y == 0 {
        return false;
    }
    if forward_x != 0 && forward_y != 0 {
        let u = dx * forward_x;
        let v = dy * forward_y;
        return u >= 2
            && v >= 2
            && u <= STREAM_RADIUS + 2
            && v <= STREAM_RADIUS + 2
            && (u - v).abs() <= 1
            && u.max(v) > UNLOAD_RADIUS;
    }
    let forward = dx * forward_x + dy * forward_y;
    let lateral = dx * forward_y - dy * forward_x;
    forward > UNLOAD_RADIUS && forward <= STREAM_RADIUS + 2 && lateral.abs() <= 1
}

fn stream_range(dx: i32, dy: i32, (forward_x, forward_y): (i32, i32)) -> Option<i32> {
    let range = dx.abs().max(dy.abs());
    if range <= STREAM_RADIUS {
        return Some(range);
    }
    if forward_x == 0 && forward_y == 0 {
        return None;
    }
    if forward_x != 0 && forward_y != 0 {
        let u = dx * forward_x;
        let v = dy * forward_y;
        let peak = u.max(v);
        return (u >= 2
            && v >= 2
            && peak > STREAM_RADIUS
            && peak <= STREAM_RADIUS + 2
            && (u - v).abs() <= 1)
            .then_some(peak);
    }
    let forward = dx * forward_x + dy * forward_y;
    let lateral = dx * forward_y - dy * forward_x;
    (forward > STREAM_RADIUS && forward <= STREAM_RADIUS + 2 && lateral.abs() <= 1)
        .then_some(forward)
}

fn intersects_world(chunk_origin: Point) -> bool {
    chunk_origin.x <= WORLD_LIMIT
        && chunk_origin.y <= WORLD_LIMIT
        && chunk_origin.x + CHUNK_SIZE > -WORLD_LIMIT
        && chunk_origin.y + CHUNK_SIZE > -WORLD_LIMIT
}

#[cfg(test)]
mod resident_stream_tests {
    use super::*;

    #[test]
    fn async_resident_chunk_helpers_and_tight_deadline_guard() {
        let mut world = Sandbox::new(731);
        let center = world.player().chunk();
        let missing = world.missing_resident_chunks_around(center, 1);
        assert_eq!(missing.len(), 9);
        assert_eq!(missing[0], center);
        assert!(!world.has_resident_chunk(center));

        // A tight (< 500 us) deadline skips synchronous chunk generation so main thread stays < 0.8 ms.
        let tight = Instant::now() + Duration::from_micros(250);
        let skipped = world.update_stream_ahead(1, None, Some(tight));
        assert!(skipped.loaded.is_empty());
        assert!(!world.has_resident_chunk(center));

        // Off-thread chunk build + fast main-thread commit.
        let built = world.generator.chunk(center);
        world.insert_resident_chunk(center, built);
        assert!(world.has_resident_chunk(center));
        let remaining = world.missing_resident_chunks_around(center, 1);
        assert_eq!(remaining.len(), 8);
        assert!(!remaining.contains(&center));

        // Deterministic None deadline still loads synchronously as before.
        let loaded = world.update_stream_ahead(2, None, None);
        assert_eq!(loaded.loaded.len(), 2);
    }

    #[test]
    fn chunk_stream_hysteresis_zero_evictions_or_reloads_on_10x_seam_oscillation() {
        let mut world = Sandbox::new(731);
        assert_eq!(UNLOAD_RADIUS, STREAM_RADIUS + 1);

        // Deterministic initial chunk set equals exactly `MAX_RESIDENT_CHUNKS` around chunk (0, 0).
        world.player = Point::new(CHUNK_SIZE - 1, 0);
        let init = world.update_stream(usize::MAX);
        assert_eq!(init.loaded.len(), MAX_RESIDENT_CHUNKS);
        assert!(init.removals.is_empty());
        assert_eq!(world.resident().len(), MAX_RESIDENT_CHUNKS);

        // First crossing across the actual chunk seam (`x = 23 -> 24`, chunk `0 -> 1`):
        // loads only the new leading column and evicts 0 chunks thanks to `UNLOAD_RADIUS`.
        world.player = Point::new(CHUNK_SIZE, 0);
        let first_cross = world.update_stream(usize::MAX);
        assert!(first_cross.removals.is_empty());
        assert_eq!(first_cross.loaded.len(), (2 * STREAM_RADIUS + 1) as usize);
        assert!(world.resident().len() <= MAX_RETAINED_CHUNKS);

        // 10x back-and-forth oscillation across the chunk boundary (`23 <-> 24`):
        // strictly 0 evictions and 0 reloads.
        for _ in 0..10 {
            world.player = Point::new(CHUNK_SIZE - 1, 0);
            let back = world.update_stream(usize::MAX);
            assert!(back.removals.is_empty(), "evicted on return step");
            assert!(back.loaded.is_empty(), "reloaded on return step");

            world.player = Point::new(CHUNK_SIZE, 0);
            let fwd = world.update_stream(usize::MAX);
            assert!(fwd.removals.is_empty(), "evicted on forward step");
            assert!(fwd.loaded.is_empty(), "reloaded on forward step");
        }

        // 10x oscillation across `x = 15 <-> 16` also causes 0 evictions / 0 reloads.
        for _ in 0..10 {
            world.player = Point::new(15, 0);
            let a = world.update_stream(usize::MAX);
            assert!(a.removals.is_empty());
            assert!(a.loaded.is_empty());

            world.player = Point::new(16, 0);
            let b = world.update_stream(usize::MAX);
            assert!(b.removals.is_empty());
            assert!(b.loaded.is_empty());
        }

        // 10x oscillation across the negative chunk boundary (`-1 <-> 0`):
        world.player = Point::new(-1, 0);
        let _ = world.update_stream(usize::MAX);
        for _ in 0..10 {
            world.player = Point::new(0, 0);
            let a = world.update_stream(usize::MAX);
            assert!(a.removals.is_empty());
            assert!(a.loaded.is_empty());

            world.player = Point::new(-1, 0);
            let b = world.update_stream(usize::MAX);
            assert!(b.removals.is_empty());
            assert!(b.loaded.is_empty());
        }

        // Walking far past `UNLOAD_RADIUS` prompts eviction and preserves memory caps.
        world.player = Point::new(6 * CHUNK_SIZE, 0);
        let far = world.update_stream(usize::MAX);
        assert!(!far.removals.is_empty());
        assert!(world.resident().len() <= MAX_RETAINED_CHUNKS);
    }

    #[test]
    fn wild_fauna_tile_guard_blocks_buildings_urban_core_roads_and_cellars() {
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
        );
        features.pcg_v2 = true;
        features.non_grid_towns = true;
        features.urban_planning_v1 = true;
        let world = Sandbox::new_region_with_features(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            features,
        )
        .expect("v400 region");
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };

        // Urban core start point must be rejected for wild prey.
        let core_pt = region.non_grid_start_point();
        assert!(
            !world.is_wild_fauna_tile_allowed(core_pt),
            "wild prey must not be allowed in non_grid_town_core"
        );

        // Non-grid building interior / doorway must be rejected.
        let start_chunk = core_pt.chunk();
        let ng_bldg = (-2..=2)
            .flat_map(|dz| {
                (-2..=2).map(move |dx| ChunkCoord::new(start_chunk.x + dx, start_chunk.y + dz))
            })
            .flat_map(|cc| region.non_grid_buildings_in_chunk(cc))
            .find(|b| b.use_kind != worldgen::ParcelUse::PocketPark)
            .expect("expected NonGridBuilding near start");
        assert!(!world.is_wild_fauna_tile_allowed(ng_bldg.door_world));
        let bldg_center = Point::new(
            ng_bldg.obb.center[0].round() as i32,
            ng_bldg.obb.center[1].round() as i32,
        );
        assert!(!world.is_wild_fauna_tile_allowed(bldg_center));

        // Q-011 root cellar stairwell must be rejected.
        if let Some(rur) = region
            .outer_rural_village_atlas()
            .rural_interiors()
            .iter()
            .find(|r| r.root_cellar.is_some())
        {
            let rc = rur.root_cellar.as_ref().expect("root cellar");
            let sw = Point::new(
                rc.stairwell_obb.center[0].round() as i32,
                rc.stairwell_obb.center[1].round() as i32,
            );
            assert!(
                !world.is_wild_fauna_tile_allowed(sw),
                "cellar stairwell must be rejected for wild fauna"
            );
        }

        // Open rural grassland outside urban cores must be allowed (scan all 8 compass rays
        // out past the Metro core and away from coastal/lake water).
        let rays: [(i32, i32); 8] = [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (-1, 1),
            (1, -1),
            (-1, -1),
        ];
        let rural_grass = (160..=1_600).step_by(32).find_map(|d| {
            rays.into_iter()
                .map(|(rx, ry)| Point::new(core_pt.x + rx * d, core_pt.y + ry * d))
                .find(|&p| world.is_wild_fauna_tile_allowed(p))
        });
        assert!(
            rural_grass.is_some(),
            "expected open rural grass tile allowed for wild fauna"
        );

        // Ecology chunk inside urban core must emit zero disallowed Hare/Grouse tracks.
        let eco = world.ecology_chunk(start_chunk);
        for tick in 0..12u64 {
            for pose in eco.animals(tick) {
                if !matches!(pose.species, worldgen::ecology::Species::Mallard) {
                    assert!(
                        world.is_wild_fauna_tile_allowed(pose.at),
                        "ecology_chunk emitted disallowed land fauna at {:?}: {:?}",
                        pose.at,
                        pose.species
                    );
                }
            }
        }
    }

    #[test]
    fn non_grid_vehicle_lane_penalized_and_crosswalk_uses_sidewalk_cost() {
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
        );
        features.pcg_v2 = true;
        features.non_grid_towns = true;
        let world = Sandbox::new_region_with_features(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            features,
        )
        .expect("v400 region");
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };
        let start_chunk = region.non_grid_start_point().chunk();
        let mut verified_road = false;
        let mut verified_crosswalk = false;

        for dz in -3..=3 {
            for dx in -3..=3 {
                let cc = ChunkCoord::new(start_chunk.x + dx, start_chunk.y + dz);
                if !verified_crosswalk {
                    for cw in
                        worldgen::regional::nav_topology::non_grid_crosswalks_in_chunk(region, cc)
                    {
                        let to =
                            Point::new(cw.center[0].floor() as i32, cw.center[1].floor() as i32);
                        let from_opt = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                            .into_iter()
                            .map(|(ox, oy)| Point::new(to.x + ox, to.y + oy))
                            .find(|&p| {
                                world.effective_building_id_at(p).is_none()
                                    && !world.is_non_grid_door_or_interior(p)
                                    && !world.is_blocked_by_non_grid_building(p)
                            });
                        if let Some(from) = from_opt
                            && region.point_inside_non_grid_vehicle_lane(to)
                            && world.is_crosswalk_point_uncached(to)
                            && let Some(cost) = world.ground_step_cost_core(
                                None,
                                from,
                                to,
                                to,
                                Some(true),
                                Some(false),
                                None,
                            )
                        {
                            assert_eq!(
                                cost,
                                nav::SIDEWALK_BASE_STEP_COST,
                                "crosswalk step over non-grid lane must keep sidewalk cost"
                            );
                            verified_crosswalk = true;
                            break;
                        }
                    }
                }
                if !verified_road {
                    for edge in region.non_grid_road_edges_in_chunk(cc) {
                        if edge.tier == worldgen::RoadTier::Alley || edge.points.len() < 2 {
                            continue;
                        }
                        let mid_x = (0.5 * (edge.points[0][0] + edge.points[1][0])).floor() as i32;
                        let mid_z = (0.5 * (edge.points[0][1] + edge.points[1][1])).floor() as i32;
                        let to = Point::new(mid_x, mid_z);
                        let from_opt = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                            .into_iter()
                            .map(|(ox, oy)| Point::new(to.x + ox, to.y + oy))
                            .find(|&p| {
                                world.effective_building_id_at(p).is_none()
                                    && !world.is_non_grid_door_or_interior(p)
                                    && !world.is_blocked_by_non_grid_building(p)
                            });
                        if let Some(from) = from_opt
                            && region.point_inside_non_grid_vehicle_lane(to)
                            && !world.is_crosswalk_point_uncached(to)
                            && let Some(cost) = world.ground_step_cost_core(
                                None,
                                from,
                                to,
                                to,
                                Some(false),
                                Some(false),
                                None,
                            )
                        {
                            assert_eq!(
                                cost,
                                nav::ROADWAY_PENALTY_STEP_COST,
                                "non-crosswalk step into non-grid vehicle lane must incur roadway penalty"
                            );
                            verified_road = true;
                            break;
                        }
                    }
                }
            }
        }
        assert!(
            verified_road,
            "expected to verify non-grid vehicle-lane penalty"
        );
        assert!(
            verified_crosswalk,
            "expected to verify non-grid crosswalk bonus"
        );
    }

    #[test]
    fn door_toggles_bump_nav_epoch_without_invalidating_scenery_revision() {
        let mut world = Sandbox::new(731);
        let door = Point::new(4, 0);
        let pos = StoreyPosition {
            point: door,
            level: 0,
        };
        let rev_before = world.scenery_revision();
        let epoch_before = world.nav_grid.nav_epoch();

        let opened = world.toggle_door_at(pos, false);
        assert_eq!(opened, ActionResult::DoorOpened);
        assert_eq!(
            world.scenery_revision(),
            rev_before,
            "opening a dynamic door must NOT bump full-chunk scenery_revision"
        );
        assert!(
            world.nav_grid.nav_epoch() > epoch_before,
            "opening a door must bump nav_grid epoch for pathfinding sync"
        );

        let epoch_mid = world.nav_grid.nav_epoch();
        let closed = world.toggle_door_at(pos, false);
        assert_eq!(closed, ActionResult::DoorClosed);
        assert_eq!(
            world.scenery_revision(),
            rev_before,
            "closing a dynamic door must NOT bump full-chunk scenery_revision"
        );
        assert!(
            world.nav_grid.nav_epoch() > epoch_mid,
            "closing a door must bump nav_grid epoch"
        );
    }
}
