//! `P19` UN-Guided Ontological Pseudo-Survey Generator & Pre-PCG Macro-Equilibrium Engine.
//!
//! Synthesizes a complete, deterministic, machine-verified socio-economic and spatial census prior
//! (`PseudoSurveyDataset`) directly grounded in `crate::axiomatic_ontology` (`BFO/DOLCE`
//! `UpperCategory`, `COICOP 2018`, `UnClassificationQuad`, axioms `A01`–`A08`),
//! `crate::ontology` (`ISIC Rev.4`, `ICATUS 2016`), `crate::xar_contracts` (`Xar<T>` zero-realloc
//! slab array + Rattle-style `requires`/`ensures`/conservation contract gates), and
//! `worldgen::regional` (`RegionalWorld`, `TransectZone`, `bid_rent_value`).
//!
//! Also provides [`evaluate_survey_vs_realized_pcg`], a closed-loop evaluator comparing
//! pseudo-survey quotas and spatial priors against live generated `RegionalWorld` instances.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use worldgen::config::{CivicArchetypeKind, R2VenueKind};
use worldgen::design::DesignSchool;
use worldgen::region::{
    LandUse, REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, SettlementKind,
};
use worldgen::regional::{
    CivicVenue, EconomicBase, NonGridBuildingRole, ParcelUse, RegionalWorld,
    RotatedInteriorArchetype, SettlementSurveyPriorHint, SurveyFacilityKind, ThirdPlaceKind,
    TransectZone, VenueCategory, bid_rent_value,
};
use worldgen::{CHUNK_SIZE, ChunkCoord, CourtKind, Point};

use crate::axiomatic_ontology::{
    CoicopDivision, OntologicalEventSnapshot, UnClassificationQuad, UpperCategory,
    verify_ontological_event,
};
use crate::commonsense::{ActionClass, GarmentTraits, ObjectTraits, SpaceTraits};
use crate::ontology::{IcatusDivision, IsicSection};
use crate::xar_contracts::{
    ContractAuditReport, ContractKind, ContractViolation, Xar, checked_conservation_balance,
    checked_partition_sum, verify_ensures, verify_finite_range, verify_requires,
    wrapping_hash_combine64, wrapping_hash_mix64, wrapping_mod_add_u8,
};

/// Canonical 8-byte file/signature magic for serialized pseudo-survey datasets.
pub const PSEUDO_SURVEY_MAGIC: [u8; 8] = *b"SLSURV01";
/// Current schema version of [`PseudoSurveyDataset`].
pub const PSEUDO_SURVEY_SCHEMA_VERSION: u32 = 1;
/// Grid width and height (`16 x 16 = 256` macro-survey cells stored in `Xar<SurveyMacroCell>`).
pub const SURVEY_GRID_DIM: usize = 16;

/// The 12 active core UN ISIC Rev.4 workforce sections modeled by the macro-equilibrium solver.
pub const SURVEY_ISIC_SECTIONS: [IsicSection; 12] = [
    IsicSection::A,
    IsicSection::C,
    IsicSection::F,
    IsicSection::G,
    IsicSection::H,
    IsicSection::I,
    IsicSection::K,
    IsicSection::O,
    IsicSection::P,
    IsicSection::Q,
    IsicSection::R,
    IsicSection::S,
];

/// Regional climate biome class shaping agrarian yield, utility load, and building typology.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClimateBiome {
    TemperateRiverValley,
    AlpineHighland,
    CoastalMaritime,
    ContinentalSteppe,
    MediterraneanBasin,
    BorealTimberland,
}

/// Regional historic design school guiding architectural massing and storey distributions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoricSchool {
    ArtsAndCrafts,
    ArtDeco,
    Bauhaus,
    VernacularTimber,
    IndustrialBrick,
    CivicBeauxArts,
}

impl HistoricSchool {
    pub const fn to_worldgen_design_school(self) -> DesignSchool {
        match self {
            Self::ArtsAndCrafts | Self::VernacularTimber => DesignSchool::ArtsAndCrafts,
            Self::ArtDeco | Self::CivicBeauxArts => DesignSchool::ArtDeco,
            Self::Bauhaus | Self::IndustrialBrick => DesignSchool::Bauhaus,
        }
    }

    pub const fn from_worldgen_design_school(school: DesignSchool) -> Self {
        match school {
            DesignSchool::ArtsAndCrafts => Self::ArtsAndCrafts,
            DesignSchool::ArtDeco => Self::ArtDeco,
            DesignSchool::Bauhaus => Self::Bauhaus,
        }
    }
}

/// Macro socio-economic specialization archetype governing ISIC, COICOP, and household shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SocioEconomicProfile {
    BalancedRegional,
    AgrarianMarket,
    IndustrialManufacturing,
    MaritimeLogistics,
    CivicUniversity,
    MetropolitanFinance,
}

/// Serializable mirror of [`worldgen::regional::TransectZone`] (`T1`–`T6`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurveyTransect {
    T1Natural,
    T2Rural,
    T3SubUrban,
    T4GeneralUrban,
    T5UrbanCenter,
    T6UrbanCore,
}

impl SurveyTransect {
    pub const fn from_worldgen(zone: TransectZone) -> Self {
        match zone {
            TransectZone::T1Natural => Self::T1Natural,
            TransectZone::T2Rural => Self::T2Rural,
            TransectZone::T3SubUrban => Self::T3SubUrban,
            TransectZone::T4GeneralUrban => Self::T4GeneralUrban,
            TransectZone::T5UrbanCenter => Self::T5UrbanCenter,
            TransectZone::T6UrbanCore => Self::T6UrbanCore,
        }
    }

    pub const fn to_worldgen(self) -> TransectZone {
        match self {
            Self::T1Natural => TransectZone::T1Natural,
            Self::T2Rural => TransectZone::T2Rural,
            Self::T3SubUrban => TransectZone::T3SubUrban,
            Self::T4GeneralUrban => TransectZone::T4GeneralUrban,
            Self::T5UrbanCenter => TransectZone::T5UrbanCenter,
            Self::T6UrbanCore => TransectZone::T6UrbanCore,
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::T1Natural => "T1",
            Self::T2Rural => "T2",
            Self::T3SubUrban => "T3",
            Self::T4GeneralUrban => "T4",
            Self::T5UrbanCenter => "T5",
            Self::T6UrbanCore => "T6",
        }
    }
}

impl From<TransectZone> for SurveyTransect {
    fn from(value: TransectZone) -> Self {
        Self::from_worldgen(value)
    }
}

/// Input specification for synthesizing a pre-PCG macro-equilibrium pseudo-survey.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PseudoSurveyParams {
    pub seed: u64,
    pub region_span_km: f32,
    pub target_population: u32,
    pub climate_biome: ClimateBiome,
    pub coastal_port_access_01: f32,
    pub rail_corridor_access_01: f32,
    pub arable_share_01: f32,
    pub ruggedness_01: f32,
    pub historic_school: HistoricSchool,
    pub socio_profile: SocioEconomicProfile,
}

impl PseudoSurveyParams {
    /// Deterministic regional baseline derived solely from `seed`.
    pub fn for_seed(seed: u64) -> Self {
        let h0 = wrapping_hash_mix64(seed ^ 0x51a7_0001);
        let h1 = wrapping_hash_mix64(seed ^ 0x51a7_0002);
        let u = |v: u64, shift: u32| -> f32 { (((v >> shift) & 0xffff) as f32) / 65_535.0 };
        let biome = match h0 % 6 {
            0 => ClimateBiome::TemperateRiverValley,
            1 => ClimateBiome::AlpineHighland,
            2 => ClimateBiome::CoastalMaritime,
            3 => ClimateBiome::ContinentalSteppe,
            4 => ClimateBiome::MediterraneanBasin,
            _ => ClimateBiome::BorealTimberland,
        };
        let school = match (h0 >> 8) % 6 {
            0 => HistoricSchool::ArtsAndCrafts,
            1 => HistoricSchool::ArtDeco,
            2 => HistoricSchool::Bauhaus,
            3 => HistoricSchool::VernacularTimber,
            4 => HistoricSchool::IndustrialBrick,
            _ => HistoricSchool::CivicBeauxArts,
        };
        let profile = match (h0 >> 16) % 6 {
            0 => SocioEconomicProfile::BalancedRegional,
            1 => SocioEconomicProfile::AgrarianMarket,
            2 => SocioEconomicProfile::IndustrialManufacturing,
            3 => SocioEconomicProfile::MaritimeLogistics,
            4 => SocioEconomicProfile::CivicUniversity,
            _ => SocioEconomicProfile::MetropolitanFinance,
        };
        let target_population = 32_000 + ((h1 % 48_000) as u32);
        Self {
            seed,
            region_span_km: 120.0 + u(h1, 16) * 260.0,
            target_population,
            climate_biome: biome,
            coastal_port_access_01: (0.15 + u(h0, 24) * 0.75).clamp(0.0, 1.0),
            rail_corridor_access_01: (0.35 + u(h0, 40) * 0.60).clamp(0.0, 1.0),
            arable_share_01: (0.20 + u(h1, 32) * 0.65).clamp(0.0, 1.0),
            ruggedness_01: (0.10 + u(h1, 48) * 0.65).clamp(0.0, 1.0),
            historic_school: school,
            socio_profile: profile,
        }
    }

    /// Infer grounded survey parameters directly from a live generated [`RegionalWorld`].
    pub fn inferred_from_regional_world(world: &RegionalWorld) -> Self {
        let atlas = world.atlas();
        let summary = atlas.summary();
        let settlements = atlas.settlements();

        let mut arable_samples = 0_u32;
        let mut water_samples = 0_u32;
        let mut slope_sum = 0_u64;
        let mut valid_samples = 0_u32;

        for gy in 0..SURVEY_GRID_DIM {
            for gx in 0..SURVEY_GRID_DIM {
                let wx = REGION_MIN_X
                    + (((gx as f64 + 0.5) / SURVEY_GRID_DIM as f64) * REGION_WIDTH as f64) as i32;
                let wy = REGION_MIN_Y
                    + (((gy as f64 + 0.5) / SURVEY_GRID_DIM as f64) * REGION_HEIGHT as f64) as i32;
                let pt = Point::new(wx, wy);
                if let Some(sample) = atlas.sample(pt) {
                    valid_samples += 1;
                    if matches!(sample.land_use, LandUse::Cropland | LandUse::Pasture) {
                        arable_samples += 1;
                    }
                    if sample.water || matches!(sample.land_use, LandUse::Water | LandUse::Wetland)
                    {
                        water_samples += 1;
                    }
                    slope_sum += u64::from(atlas.terrain_slope_permille(pt));
                }
            }
        }
        let denom = valid_samples.max(1) as f32;
        let arable_share_01 = (arable_samples as f32 / denom).clamp(0.08, 0.92);
        let water_ratio = water_samples as f32 / denom;
        let ferry_bonus = if world.ferry_routes().is_empty() {
            0.0
        } else {
            0.22
        };
        let river_bonus = ((summary.river_segments as f32) / 140.0).clamp(0.0, 0.38);
        let coastal_port_access_01 =
            (water_ratio * 1.4 + ferry_bonus + river_bonus).clamp(0.10, 0.96);

        let rail_nodes = world.rail_stations().len() + world.surface_rail_stops().len();
        let road_bonus = ((summary.road_links as f32) / 160.0).clamp(0.0, 0.45);
        let rail_corridor_access_01 =
            ((rail_nodes as f32 / 14.0).clamp(0.0, 0.55) + road_bonus).clamp(0.20, 0.98);

        let mean_slope_permille = (slope_sum as f32) / denom;
        let ruggedness_01 = (mean_slope_permille / 260.0).clamp(0.06, 0.92);

        let anchor = settlements
            .iter()
            .find(|s| s.kind == SettlementKind::Metro)
            .map_or(Point::new(0, 0), |s| s.center);
        let historic_school =
            HistoricSchool::from_worldgen_design_school(world.design_school_at(anchor));

        let climate_biome = if ruggedness_01 > 0.52 {
            ClimateBiome::AlpineHighland
        } else if coastal_port_access_01 > 0.62 {
            ClimateBiome::CoastalMaritime
        } else if arable_share_01 > 0.48 {
            ClimateBiome::TemperateRiverValley
        } else {
            ClimateBiome::ContinentalSteppe
        };

        let farm_count = world.farmsteads().len() + world.livestock_farms().len();
        let industry_count = world.industrial_sites().len() + world.works_districts().len();
        let socio_profile =
            if farm_count > industry_count.saturating_mul(2) && arable_share_01 > 0.42 {
                SocioEconomicProfile::AgrarianMarket
            } else if coastal_port_access_01 > 0.65 && rail_corridor_access_01 > 0.65 {
                SocioEconomicProfile::MaritimeLogistics
            } else if industry_count >= 12 {
                SocioEconomicProfile::IndustrialManufacturing
            } else {
                SocioEconomicProfile::BalancedRegional
            };

        // Scale playable macro headcount directly from the generated regional settlement hierarchy.
        let mut pop_est = 0_u32;
        for s in settlements {
            let add = match s.kind {
                SettlementKind::Metro => 16_500,
                SettlementKind::Regional => 4_400,
                SettlementKind::Town => 1_150,
                SettlementKind::Village => 260,
            };
            pop_est = pop_est.saturating_add(add);
        }
        let target_population = pop_est.max(8_000);
        let region_span_km = (f64::from(summary.area_km2).sqrt() as f32).clamp(24.0, 600.0);

        Self {
            seed: world.seed(),
            region_span_km,
            target_population,
            climate_biome,
            coastal_port_access_01,
            rail_corridor_access_01,
            arable_share_01,
            ruggedness_01,
            historic_school,
            socio_profile,
        }
    }
}

/// Demographic cohorts, household histogram, and macro labor/income totals.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DemographicsSummary {
    pub total_population: u32,
    pub youth_count: u32,
    pub working_age_count: u32,
    pub senior_count: u32,
    pub youth_share: f64,
    pub working_age_share: f64,
    pub senior_share: f64,
    pub mean_household_size: f32,
    pub total_households: u32,
    /// Counts of `[1-person, 2-person, 3-person, 4-person, 5+-person]` households.
    pub household_size_histogram: [u32; 5],
    pub labor_participation_rate: f32,
    pub employed_workforce: u32,
    pub unemployed_seeking: u32,
    pub student_population: u32,
    pub annual_gdp_per_capita_usd: f64,
    pub total_household_income_usd: f64,
    pub household_savings_usd: f64,
}

/// Single UN ISIC Rev.4 economic section allocation inside the macro-equilibrium.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IsicWorkforceSlice {
    pub section: IsicSection,
    pub share_01: f64,
    pub workers: u32,
    pub annual_output_usd: f64,
    pub upper_category: UpperCategory,
}

/// Per-division ICATUS 2016 daily time-use entry (`hours/day` per capita & regional total).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IcatusDivisionSlice {
    pub division: IcatusDivision,
    pub per_capita_hours: f64,
    pub aggregate_person_hours_per_day: f64,
}

/// Exact `24.000 h` conserved UN ICATUS 2016 time-use budget (`A04` compliant).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IcatusTimeBudget {
    pub divisions: Vec<IcatusDivisionSlice>,
    pub total_per_capita_hours: f64,
    pub total_aggregate_person_hours_per_day: f64,
    /// Axiomatic 6-bucket projection `[sleep, work, food, chores, leisure, care]` summing to `24.000 h`.
    pub six_bucket_hours: [f64; 6],
}

/// UN COICOP 2018 household individual consumption division (`01`–`13`) spend slice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoicopSpendSlice {
    pub division: CoicopDivision,
    pub share_01: f64,
    pub annual_spend_usd: f64,
    pub un_quad: UnClassificationQuad,
}

/// WCO Harmonized System 2-digit commodity supply-chain tonnage flow (`Leontief` tier balance).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WcoHsCommodityFlow {
    pub hs_chapter: u8,
    pub label: String,
    pub isic: IsicSection,
    pub coicop: CoicopDivision,
    pub producer_tonnes_yr: f64,
    pub processed_tonnes_yr: f64,
    pub warehoused_tonnes_yr: f64,
    pub retail_tonnes_yr: f64,
    pub processing_loss_tonnes_yr: f64,
    /// Positive = net regional import; negative = net regional export.
    pub net_import_export_tonnes_yr: f64,
}

/// Aggregate Leontief producer-to-retail supply-chain balance across 5 industrial tiers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LeontiefSupplyBalance {
    pub commodities: Vec<WcoHsCommodityFlow>,
    pub total_agriculture_tonnes_yr: f64,
    pub total_mill_factory_tonnes_yr: f64,
    pub total_warehouse_throughput_tonnes_yr: f64,
    pub total_retail_tonnes_yr: f64,
    pub total_net_trade_tonnes_yr: f64,
}

/// Canonical 12-family building and facility taxonomy derived from UN/WHO service ratios.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FacilityFamily {
    ResidentialDwelling,
    ApartmentTower,
    GroceryMarket,
    RetailShop,
    ClinicHospital,
    SchoolLibrary,
    TavernCafe,
    WorkshopFactory,
    GrainMillFarm,
    FreightTransitHub,
    CivicPlazaPark,
    UtilitySubstation,
}

impl FacilityFamily {
    pub const ALL: [Self; 12] = [
        Self::ResidentialDwelling,
        Self::ApartmentTower,
        Self::GroceryMarket,
        Self::RetailShop,
        Self::ClinicHospital,
        Self::SchoolLibrary,
        Self::TavernCafe,
        Self::WorkshopFactory,
        Self::GrainMillFarm,
        Self::FreightTransitHub,
        Self::CivicPlazaPark,
        Self::UtilitySubstation,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::ResidentialDwelling => "residential_dwelling",
            Self::ApartmentTower => "apartment_tower",
            Self::GroceryMarket => "grocery_market",
            Self::RetailShop => "retail_shop",
            Self::ClinicHospital => "clinic_hospital",
            Self::SchoolLibrary => "school_library",
            Self::TavernCafe => "tavern_cafe",
            Self::WorkshopFactory => "workshop_factory",
            Self::GrainMillFarm => "grain_mill_farm",
            Self::FreightTransitHub => "freight_transit_hub",
            Self::CivicPlazaPark => "civic_plaza_park",
            Self::UtilitySubstation => "utility_substation",
        }
    }

    pub const fn un_quad(self) -> UnClassificationQuad {
        match self {
            Self::ResidentialDwelling | Self::ApartmentTower => UnClassificationQuad {
                isic: IsicSection::F,
                icatus: IcatusDivision::SelfCareMaintenance,
                coicop: CoicopDivision::HousingWaterElectricityGas,
                wco_hs_chapter: 68,
            },
            Self::GroceryMarket => UnClassificationQuad {
                isic: IsicSection::G,
                icatus: IcatusDivision::UnpaidDomestic,
                coicop: CoicopDivision::FoodAndNonAlcoholicBeverages,
                wco_hs_chapter: 19,
            },
            Self::RetailShop => UnClassificationQuad {
                isic: IsicSection::G,
                icatus: IcatusDivision::UnpaidDomestic,
                coicop: CoicopDivision::ClothingAndFootwear,
                wco_hs_chapter: 61,
            },
            Self::ClinicHospital => UnClassificationQuad {
                isic: IsicSection::Q,
                icatus: IcatusDivision::SelfCareMaintenance,
                coicop: CoicopDivision::Health,
                wco_hs_chapter: 30,
            },
            Self::SchoolLibrary => UnClassificationQuad {
                isic: IsicSection::P,
                icatus: IcatusDivision::Learning,
                coicop: CoicopDivision::EducationServices,
                wco_hs_chapter: 49,
            },
            Self::TavernCafe => UnClassificationQuad {
                isic: IsicSection::I,
                icatus: IcatusDivision::SocializingCommunity,
                coicop: CoicopDivision::RestaurantsAndAccommodation,
                wco_hs_chapter: 22,
            },
            Self::WorkshopFactory => UnClassificationQuad {
                isic: IsicSection::C,
                icatus: IcatusDivision::Employment,
                coicop: CoicopDivision::FurnishingsHouseholdEquipment,
                wco_hs_chapter: 84,
            },
            Self::GrainMillFarm => UnClassificationQuad {
                isic: IsicSection::A,
                icatus: IcatusDivision::OwnUseProduction,
                coicop: CoicopDivision::FoodAndNonAlcoholicBeverages,
                wco_hs_chapter: 10,
            },
            Self::FreightTransitHub => UnClassificationQuad {
                isic: IsicSection::H,
                icatus: IcatusDivision::Employment,
                coicop: CoicopDivision::Transport,
                wco_hs_chapter: 86,
            },
            Self::CivicPlazaPark => UnClassificationQuad {
                isic: IsicSection::R,
                icatus: IcatusDivision::CultureLeisureMediaSports,
                coicop: CoicopDivision::RecreationSportAndCulture,
                wco_hs_chapter: 6,
            },
            Self::UtilitySubstation => UnClassificationQuad {
                isic: IsicSection::O,
                icatus: IcatusDivision::SelfCareMaintenance,
                coicop: CoicopDivision::HousingWaterElectricityGas,
                wco_hs_chapter: 85,
            },
        }
    }
}

/// Target building count, floor area, capacity, storey distribution, and 15-minute walkshed for a
/// facility family.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FacilityQuotaSpec {
    pub family: FacilityFamily,
    pub upper_category: UpperCategory,
    pub un_quad: UnClassificationQuad,
    pub target_building_count: u32,
    pub total_floor_area_m2: f64,
    pub capacity_units: u32,
    pub capacity_unit_label: String,
    /// Storey counts for `[1F, 2F, 3F, 4F, 5F, 6F+]` summing to `target_building_count`.
    pub storey_histogram: [u32; 6],
    pub walkshed_15min_radius_m: u32,
    pub un_who_ratio_basis: String,
}

/// Christaller `K=4` central place anchor projected onto the `16 x 16` survey field.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CentralPlaceNode {
    pub rank: u8,
    pub cell_x: u8,
    pub cell_y: u8,
    pub center_km: [f32; 2],
    pub tier_label: u8,
    pub weight_01: f32,
}

/// One cell of the `16 x 16` macro-survey spatial prior field (stored inside `Xar<SurveyMacroCell>`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurveyMacroCell {
    pub cell_x: u8,
    pub cell_y: u8,
    pub center_km: [f32; 2],
    pub elevation_norm_01: f32,
    pub slope_01: f32,
    pub arable_suitability_01: f32,
    pub bid_rent_01: f32,
    pub dominant_transect: SurveyTransect,
    pub dominant_isic_section: IsicSection,
    /// Residents per `km^2` at night.
    pub nighttime_resident_density: f32,
    /// Employed jobs/workers per `km^2` during daytime work hours.
    pub daytime_workforce_density: f32,
    /// 15-Minute City service accessibility index in `[0.0, 1.0]`.
    pub service_accessibility_01: f32,
}

/// Continuous spatial prior field over an `N x N` (`16 x 16`) regional survey grid backed by
/// `P20`'s zero-realloc [`Xar<SurveyMacroCell>`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurveyGridField {
    pub width: usize,
    pub height: usize,
    pub cell_span_km: f32,
    pub cell_area_km2: f32,
    pub central_places: Vec<CentralPlaceNode>,
    pub cells: Xar<SurveyMacroCell>,
}

impl SurveyGridField {
    #[inline]
    pub fn cell_index(&self, x: usize, y: usize) -> Option<usize> {
        (x < self.width && y < self.height).then_some(y * self.width + x)
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> Option<&SurveyMacroCell> {
        let idx = self.cell_index(x, y)?;
        self.cells.get(idx)
    }
}

/// Primary transport mode for a macro Origin–Destination commute corridor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommuteMode {
    WalkCycle,
    BusTransit,
    SurfaceRail,
    PrivateVehicle,
}

/// Single directed Origin–Destination commute flow in the macro-survey OD matrix.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommuteOdFlow {
    pub origin_cell: u16,
    pub destination_cell: u16,
    pub distance_km: f32,
    pub daily_commuters: f64,
    pub dominant_mode: CommuteMode,
    pub destination_isic: IsicSection,
}

/// Representative ontological axiom check executed against `axiomatic_ontology` (`A01`–`A08`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OntologicalSampleAudit {
    pub scenario_label: String,
    pub axioms_checked: u8,
    pub passed: bool,
    pub violation_count: usize,
}

/// Complete deterministic, signed pre-PCG pseudo-survey census dataset (`SLSURV01`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PseudoSurveyDataset {
    pub magic: [u8; 8],
    pub schema_version: u32,
    pub params: PseudoSurveyParams,
    pub demographics: DemographicsSummary,
    pub isic_workforce: Vec<IsicWorkforceSlice>,
    pub icatus_budget: IcatusTimeBudget,
    pub coicop_spend: Vec<CoicopSpendSlice>,
    pub supply_balance: LeontiefSupplyBalance,
    pub facility_quotas: Vec<FacilityQuotaSpec>,
    pub spatial_field: SurveyGridField,
    pub commute_od_flows: Vec<CommuteOdFlow>,
    pub axiom_audits: Vec<OntologicalSampleAudit>,
    pub contract_audit: ContractAuditReport,
    pub signature_blake3_64: u64,
}

impl PseudoSurveyDataset {
    /// Compute the deterministic 64-bit `BLAKE3` signature anchored with `SLSURV01`.
    pub fn compute_signature_blake3_64(&self) -> u64 {
        let mut h = blake3::Hasher::new();
        h.update(&PSEUDO_SURVEY_MAGIC);
        h.update(&self.schema_version.to_le_bytes());

        let q64 = |v: f64| -> [u8; 8] { (v * 1_000_000.0).round().to_bits().to_le_bytes() };
        let q32 = |v: f32| -> [u8; 8] { (f64::from(v) * 10_000.0).round().to_bits().to_le_bytes() };

        // Params
        h.update(&self.params.seed.to_le_bytes());
        h.update(&q32(self.params.region_span_km));
        h.update(&self.params.target_population.to_le_bytes());
        h.update(&[self.params.climate_biome as u8]);
        h.update(&q32(self.params.coastal_port_access_01));
        h.update(&q32(self.params.rail_corridor_access_01));
        h.update(&q32(self.params.arable_share_01));
        h.update(&q32(self.params.ruggedness_01));
        h.update(&[self.params.historic_school as u8]);
        h.update(&[self.params.socio_profile as u8]);

        // Demographics
        h.update(&self.demographics.total_population.to_le_bytes());
        h.update(&self.demographics.youth_count.to_le_bytes());
        h.update(&self.demographics.working_age_count.to_le_bytes());
        h.update(&self.demographics.senior_count.to_le_bytes());
        h.update(&self.demographics.total_households.to_le_bytes());
        h.update(&self.demographics.employed_workforce.to_le_bytes());
        h.update(&q64(self.demographics.total_household_income_usd));
        h.update(&q64(self.demographics.household_savings_usd));

        // ISIC
        for s in &self.isic_workforce {
            h.update(&[s.section.code() as u8]);
            h.update(&s.workers.to_le_bytes());
            h.update(&q64(s.share_01));
            h.update(&q64(s.annual_output_usd));
        }

        // ICATUS
        for d in &self.icatus_budget.divisions {
            h.update(&[d.division.number()]);
            h.update(&q64(d.per_capita_hours));
        }
        h.update(&q64(self.icatus_budget.total_per_capita_hours));

        // COICOP
        for c in &self.coicop_spend {
            h.update(&[c.division.code()]);
            h.update(&q64(c.annual_spend_usd));
        }

        // Supply balance
        for flow in &self.supply_balance.commodities {
            h.update(&[flow.hs_chapter]);
            h.update(&q64(flow.producer_tonnes_yr));
            h.update(&q64(flow.retail_tonnes_yr));
            h.update(&q64(flow.net_import_export_tonnes_yr));
        }

        // Facility quotas
        for q in &self.facility_quotas {
            h.update(q.family.slug().as_bytes());
            h.update(&q.target_building_count.to_le_bytes());
            h.update(&q64(q.total_floor_area_m2));
            h.update(&q.capacity_units.to_le_bytes());
            for count in q.storey_histogram {
                h.update(&count.to_le_bytes());
            }
            h.update(&q.walkshed_15min_radius_m.to_le_bytes());
        }

        // Spatial Xar field
        h.update(&(self.spatial_field.cells.len() as u32).to_le_bytes());
        for cell in self.spatial_field.cells.iter() {
            h.update(&[
                cell.cell_x,
                cell.cell_y,
                cell.dominant_transect as u8,
                cell.dominant_isic_section.code() as u8,
            ]);
            h.update(&q32(cell.bid_rent_01));
            h.update(&q32(cell.nighttime_resident_density));
            h.update(&q32(cell.daytime_workforce_density));
            h.update(&q32(cell.service_accessibility_01));
        }

        // Commute OD flows
        h.update(&(self.commute_od_flows.len() as u32).to_le_bytes());
        for od in &self.commute_od_flows {
            h.update(&od.origin_cell.to_le_bytes());
            h.update(&od.destination_cell.to_le_bytes());
            h.update(&q64(od.daily_commuters));
            h.update(&[od.dominant_mode as u8]);
        }

        let digest = h.finalize();
        let bytes = digest.as_bytes();
        u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ])
    }

    /// Verify `SLSURV01` magic and 64-bit `BLAKE3` signature integrity.
    pub fn verify_signature(&self) -> bool {
        self.magic == PSEUDO_SURVEY_MAGIC
            && self.schema_version == PSEUDO_SURVEY_SCHEMA_VERSION
            && self.signature_blake3_64 == self.compute_signature_blake3_64()
    }

    /// Serialize to canonical pretty JSON.
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Deserialize from JSON and verify `SLSURV01` magic + `BLAKE3` signature.
    pub fn from_json_verified(json: &str) -> Result<Self, String> {
        let dataset: Self = serde_json::from_str(json).map_err(|e| format!("json decode: {e}"))?;
        if dataset.magic != PSEUDO_SURVEY_MAGIC {
            return Err("invalid pseudo-survey magic (expected SLSURV01)".to_string());
        }
        if !dataset.verify_signature() {
            return Err("pseudo-survey BLAKE3 signature verification failed".to_string());
        }
        Ok(dataset)
    }

    /// Look up the derived quota specification for a specific facility family.
    pub fn quota_for(&self, family: FacilityFamily) -> Option<&FacilityQuotaSpec> {
        self.facility_quotas.iter().find(|q| q.family == family)
    }

    /// Read-only `P23` bridge optimizing `P7` county shard boundaries from this survey's
    /// `16×16` spatial field (`self.spatial_field`) and commute OD flows (`self.commute_od_flows`)
    /// via the empirically proven Euclidean Wire-Cost (`Compact-KL`) partitioner.
    pub fn optimize_p7_commute_shards(
        &self,
        num_shards: usize,
    ) -> crate::county_shards::WireCostShardPlan {
        let grid_dim = self.spatial_field.width.min(self.spatial_field.height);
        let n_cells = grid_dim.saturating_mul(grid_dim);
        let mut cell_coords = Vec::with_capacity(n_cells);
        for cell in self.spatial_field.cells.iter().take(n_cells) {
            cell_coords.push((f64::from(cell.cell_x), f64::from(cell.cell_y)));
        }
        let od_edges: Vec<(usize, usize, f64)> = self
            .commute_od_flows
            .iter()
            .map(|flow| {
                (
                    usize::from(flow.origin_cell),
                    usize::from(flow.destination_cell),
                    flow.daily_commuters,
                )
            })
            .collect();
        crate::county_shards::optimize_commute_wire_cost_shards(
            grid_dim,
            num_shards,
            &od_edges,
            &cell_coords,
        )
    }
}

/// Macro-equilibrium UN-guided pseudo-survey synthesizer.
pub struct OntologicalSurveySynthesizer;

impl OntologicalSurveySynthesizer {
    /// Synthesize a deterministic, contract-audited [`PseudoSurveyDataset`] from `params`.
    ///
    /// Clamps any slightly out-of-range inputs only if `try_synthesize` is bypassed; for valid
    /// inputs this executes the exact same solver as [`Self::try_synthesize`] in `< 2 ms`.
    pub fn synthesize(params: &PseudoSurveyParams) -> PseudoSurveyDataset {
        let safe = PseudoSurveyParams {
            seed: params.seed,
            region_span_km: if params.region_span_km.is_finite() {
                params.region_span_km.clamp(4.0, 2_000.0)
            } else {
                120.0
            },
            target_population: params.target_population.clamp(100, 50_000_000),
            climate_biome: params.climate_biome,
            coastal_port_access_01: if params.coastal_port_access_01.is_finite() {
                params.coastal_port_access_01.clamp(0.0, 1.0)
            } else {
                0.35
            },
            rail_corridor_access_01: if params.rail_corridor_access_01.is_finite() {
                params.rail_corridor_access_01.clamp(0.0, 1.0)
            } else {
                0.50
            },
            arable_share_01: if params.arable_share_01.is_finite() {
                params.arable_share_01.clamp(0.0, 1.0)
            } else {
                0.45
            },
            ruggedness_01: if params.ruggedness_01.is_finite() {
                params.ruggedness_01.clamp(0.0, 1.0)
            } else {
                0.25
            },
            historic_school: params.historic_school,
            socio_profile: params.socio_profile,
        };
        match Self::try_synthesize(&safe) {
            Ok(dataset) => dataset,
            Err(err) => panic!("clamped PseudoSurveyParams failed synthesis invariant: {err}"),
        }
    }

    /// Strict Rattle-style fallible synthesis rejecting invalid preconditions (`requires`) before
    /// executing the coupled macro-equilibrium solver.
    pub fn try_synthesize(
        params: &PseudoSurveyParams,
    ) -> Result<PseudoSurveyDataset, ContractViolation> {
        let mut audit = ContractAuditReport::new("P19_pseudo_survey_macro_equilibrium");

        // Precondition (`requires`) gates.
        let req_span = verify_finite_range(
            "req_region_span_km",
            ContractKind::Requires,
            f64::from(params.region_span_km),
            4.0,
            2_000.0,
        );
        req_span.clone()?;
        audit.record(req_span);

        let req_pop = verify_requires(
            "req_target_population",
            (100..=50_000_000).contains(&params.target_population),
            "target_population must lie within [100, 50_000_000]",
        );
        req_pop.clone()?;
        audit.record(req_pop);

        for (gate, val) in [
            (
                "req_coastal_port_01",
                f64::from(params.coastal_port_access_01),
            ),
            (
                "req_rail_corridor_01",
                f64::from(params.rail_corridor_access_01),
            ),
            ("req_arable_share_01", f64::from(params.arable_share_01)),
            ("req_ruggedness_01", f64::from(params.ruggedness_01)),
        ] {
            let r = verify_finite_range(gate, ContractKind::Requires, val, 0.0, 1.0);
            r.clone()?;
            audit.record(r);
        }

        // 1. Demographics & Household Structure
        let demographics = solve_demographics(params);
        audit.record(verify_ensures(
            "ens_age_cohort_conservation",
            demographics
                .youth_count
                .saturating_add(demographics.working_age_count)
                .saturating_add(demographics.senior_count)
                == demographics.total_population,
            "age cohorts must partition total_population exactly",
        ));
        let hh_hist_sum: u32 = demographics.household_size_histogram.iter().sum();
        audit.record(verify_ensures(
            "ens_household_histogram_sum",
            hh_hist_sum == demographics.total_households && demographics.total_households >= 1,
            "household size histogram must sum to total_households",
        ));

        // 2. ISIC Rev.4 Workforce Partition
        let isic_workforce = solve_isic_workforce(params, &demographics);
        let isic_shares: Vec<f64> = isic_workforce.iter().map(|s| s.share_01).collect();
        audit.record_value(checked_partition_sum(
            "cons_isic_workforce_shares",
            &isic_shares,
            1.0,
            1e-6,
        ));
        let isic_worker_sum: u32 = isic_workforce.iter().map(|s| s.workers).sum();
        audit.record(verify_ensures(
            "ens_isic_worker_headcount_exact",
            isic_worker_sum == demographics.employed_workforce,
            "ISIC worker headcount must sum exactly to employed_workforce",
        ));

        // 3. ICATUS 2016 Exact 24.000 h Conservation (`A04`)
        let icatus_budget = solve_icatus_budget(params, &demographics);
        let icatus_hours: Vec<f64> = icatus_budget
            .divisions
            .iter()
            .map(|d| d.per_capita_hours)
            .collect();
        audit.record_value(checked_partition_sum(
            "cons_icatus_24h_divisions_a04",
            &icatus_hours,
            24.0,
            1e-6,
        ));
        audit.record_value(checked_partition_sum(
            "cons_icatus_24h_six_buckets_a04",
            &icatus_budget.six_bucket_hours,
            24.0,
            1e-6,
        ));

        // 4. COICOP 01..13 Regional Spend & Budget Conservation (`A01`)
        let coicop_spend = solve_coicop_spend(params, &demographics);
        let mut coicop_outflows: Vec<f64> =
            coicop_spend.iter().map(|c| c.annual_spend_usd).collect();
        coicop_outflows.push(demographics.household_savings_usd);
        audit.record_value(checked_conservation_balance(
            "cons_coicop_income_budget_a01",
            &[demographics.total_household_income_usd],
            &coicop_outflows,
            1e-2,
        ));

        // 5. WCO HS Supply-Chain Tonnage & Leontief Conservation (`A01`)
        let supply_balance =
            solve_leontief_supply(params, &demographics, &isic_workforce, &coicop_spend);
        for flow in &supply_balance.commodities {
            let imports = flow.net_import_export_tonnes_yr.max(0.0);
            let exports = (-flow.net_import_export_tonnes_yr).max(0.0);
            let gate = format!("cons_leontief_hs{:02}_a01", flow.hs_chapter);
            audit.record_value(checked_conservation_balance(
                &gate,
                &[flow.producer_tonnes_yr, imports],
                &[
                    flow.retail_tonnes_yr,
                    flow.processing_loss_tonnes_yr,
                    exports,
                ],
                1e-3,
            ));
        }

        // 6. Derived 12-Family Building & Facility Quotas
        let facility_quotas = solve_facility_quotas(
            params,
            &demographics,
            &isic_workforce,
            &coicop_spend,
            &supply_balance,
        );
        audit.record(verify_ensures(
            "ens_facility_family_coverage",
            facility_quotas.len() == FacilityFamily::ALL.len(),
            "all 12 FacilityFamily quotas must be populated",
        ));
        let all_quotas_valid = facility_quotas.iter().all(|q| {
            let hist_sum: u32 = q.storey_histogram.iter().sum();
            q.target_building_count >= 1
                && q.total_floor_area_m2.is_finite()
                && q.total_floor_area_m2 > 0.0
                && q.capacity_units >= 1
                && q.walkshed_15min_radius_m >= 200
                && hist_sum == q.target_building_count
        });
        audit.record(verify_ensures(
            "ens_facility_quotas_positive_and_storey_exact",
            all_quotas_valid,
            "all facility quotas must have positive floor area, capacity, walkshed, and exact storey sums",
        ));

        // 7. Continuous 16x16 Spatial Field in `Xar<SurveyMacroCell>` + OD Commute Matrix
        let spatial_field = solve_spatial_field(params, &demographics, &isic_workforce);
        audit.record(verify_ensures(
            "ens_spatial_xar_grid_dims",
            spatial_field.cells.len() == SURVEY_GRID_DIM * SURVEY_GRID_DIM,
            "spatial grid must contain exactly 16x16=256 Xar macro cells",
        ));
        let cell_pops: Vec<f64> = spatial_field
            .cells
            .iter()
            .map(|c| {
                f64::from(c.nighttime_resident_density) * f64::from(spatial_field.cell_area_km2)
            })
            .collect();
        audit.record_value(checked_conservation_balance(
            "cons_spatial_nighttime_population",
            &[f64::from(demographics.total_population)],
            &cell_pops,
            1.5,
        ));
        let cell_jobs: Vec<f64> = spatial_field
            .cells
            .iter()
            .map(|c| {
                f64::from(c.daytime_workforce_density) * f64::from(spatial_field.cell_area_km2)
            })
            .collect();
        audit.record_value(checked_conservation_balance(
            "cons_spatial_daytime_workforce",
            &[f64::from(demographics.employed_workforce)],
            &cell_jobs,
            1.5,
        ));

        let commute_od_flows = solve_commute_od_matrix(params, &demographics, &spatial_field);
        let od_totals: Vec<f64> = commute_od_flows.iter().map(|f| f.daily_commuters).collect();
        audit.record_value(checked_conservation_balance(
            "cons_commute_od_workforce",
            &[f64::from(demographics.employed_workforce)],
            &od_totals,
            1.5,
        ));

        // 8. Grounded Axiomatic Ontology Verification (`A01`–`A08` via `axiomatic_ontology`)
        let axiom_audits = run_ontological_sample_audits(&demographics, &icatus_budget);
        let all_axioms_clean = axiom_audits
            .iter()
            .all(|a| a.passed && a.axioms_checked == 8);
        audit.record(verify_ensures(
            "ens_ontological_axioms_a01_a08_clean",
            all_axioms_clean,
            "representative pseudo-survey events must satisfy all 8 formal axioms A01-A08",
        ));

        let mut dataset = PseudoSurveyDataset {
            magic: PSEUDO_SURVEY_MAGIC,
            schema_version: PSEUDO_SURVEY_SCHEMA_VERSION,
            params: params.clone(),
            demographics,
            isic_workforce,
            icatus_budget,
            coicop_spend,
            supply_balance,
            facility_quotas,
            spatial_field,
            commute_od_flows,
            axiom_audits,
            contract_audit: audit,
            signature_blake3_64: 0,
        };
        dataset.signature_blake3_64 = dataset.compute_signature_blake3_64();
        dataset.contract_audit.record(verify_ensures(
            "ens_blake3_slsurv01_signature",
            dataset.verify_signature(),
            "BLAKE3 SLSURV01 signature must verify deterministically",
        ));

        Ok(dataset)
    }
}

fn solve_demographics(params: &PseudoSurveyParams) -> DemographicsSummary {
    let pop = params.target_population;
    let jitter = |salt: u64| -> f64 {
        let h = wrapping_hash_combine64(params.seed, salt);
        (((h & 0xffff) as f64) / 65_535.0) - 0.5
    };

    let (base_youth, base_senior, base_hh_size, base_lfp, base_gdp_pc) = match params.socio_profile
    {
        SocioEconomicProfile::BalancedRegional => (0.215, 0.165, 2.48, 0.77, 46_500.0),
        SocioEconomicProfile::AgrarianMarket => (0.235, 0.185, 2.78, 0.75, 36_800.0),
        SocioEconomicProfile::IndustrialManufacturing => (0.210, 0.160, 2.55, 0.79, 49_200.0),
        SocioEconomicProfile::MaritimeLogistics => (0.205, 0.155, 2.42, 0.80, 51_400.0),
        SocioEconomicProfile::CivicUniversity => (0.225, 0.145, 2.32, 0.74, 48_600.0),
        SocioEconomicProfile::MetropolitanFinance => (0.185, 0.150, 2.15, 0.82, 62_800.0),
    };

    let youth_share = (base_youth + jitter(0x101) * 0.025).clamp(0.14, 0.30);
    let senior_share = (base_senior + jitter(0x102) * 0.025).clamp(0.10, 0.28);

    let youth_count = (f64::from(pop) * youth_share).round() as u32;
    let senior_count = (f64::from(pop) * senior_share).round() as u32;
    let working_age_count = pop.saturating_sub(youth_count.saturating_add(senior_count));

    let exact_youth_share = f64::from(youth_count) / f64::from(pop);
    let exact_working_share = f64::from(working_age_count) / f64::from(pop);
    let exact_senior_share = f64::from(senior_count) / f64::from(pop);

    let mean_hh = (base_hh_size + (jitter(0x103) * 0.14) as f32).clamp(1.85, 3.40);
    let total_households = ((f64::from(pop) / f64::from(mean_hh)).round() as u32).max(1);

    // Build a 5-bin household size histogram `[1, 2, 3, 4, 5+]` centered around `mean_hh`.
    let urban_pull = ((2.65 - mean_hh) * 0.18).clamp(-0.10, 0.14) as f64;
    let raw_hh_weights = [
        (0.28 + urban_pull).clamp(0.12, 0.48),
        (0.33 + urban_pull * 0.15).clamp(0.20, 0.42),
        (0.17 - urban_pull * 0.35).clamp(0.08, 0.28),
        (0.14 - urban_pull * 0.45).clamp(0.05, 0.24),
        (0.08 - urban_pull * 0.35).clamp(0.03, 0.18),
    ];
    let hh_hist = allocate_integer_buckets(total_households, &raw_hh_weights);

    let lfp = (base_lfp + (jitter(0x104) * 0.03) as f32).clamp(0.62, 0.88);
    let active_labor = ((f64::from(working_age_count) * f64::from(lfp)).round() as u32).max(12);
    let unemployment_rate = (0.046 + jitter(0x105) * 0.016).clamp(0.025, 0.085);
    let unemployed_seeking = ((f64::from(active_labor) * unemployment_rate).round() as u32)
        .min(active_labor.saturating_sub(12));
    let employed_workforce = active_labor.saturating_sub(unemployed_seeking).max(12);

    let student_population = ((f64::from(youth_count) * 0.78)
        + if params.socio_profile == SocioEconomicProfile::CivicUniversity {
            f64::from(working_age_count) * 0.09
        } else {
            f64::from(working_age_count) * 0.035
        })
    .round() as u32;

    let infra_mult = 0.88
        + 0.12 * f64::from(params.rail_corridor_access_01)
        + 0.10 * f64::from(params.coastal_port_access_01)
        - 0.07 * f64::from(params.ruggedness_01);
    let annual_gdp_per_capita_usd = (base_gdp_pc * infra_mult).max(18_000.0);
    // Household disposable income ~64% of regional GDP.
    let total_household_income_usd = annual_gdp_per_capita_usd * f64::from(pop) * 0.64;
    let savings_rate = (0.115 + jitter(0x106) * 0.025).clamp(0.07, 0.18);
    let household_savings_usd = total_household_income_usd * savings_rate;

    DemographicsSummary {
        total_population: pop,
        youth_count,
        working_age_count,
        senior_count,
        youth_share: exact_youth_share,
        working_age_share: exact_working_share,
        senior_share: exact_senior_share,
        mean_household_size: mean_hh,
        total_households,
        household_size_histogram: [hh_hist[0], hh_hist[1], hh_hist[2], hh_hist[3], hh_hist[4]],
        labor_participation_rate: lfp,
        employed_workforce,
        unemployed_seeking,
        student_population,
        annual_gdp_per_capita_usd,
        total_household_income_usd,
        household_savings_usd,
    }
}

fn solve_isic_workforce(
    params: &PseudoSurveyParams,
    demo: &DemographicsSummary,
) -> Vec<IsicWorkforceSlice> {
    // Baseline weights across `[A, C, F, G, H, I, K, O, P, Q, R, S]`.
    let mut w: [f64; 12] = match params.socio_profile {
        SocioEconomicProfile::BalancedRegional => [
            0.065, 0.145, 0.075, 0.155, 0.070, 0.065, 0.045, 0.070, 0.085, 0.105, 0.045, 0.075,
        ],
        SocioEconomicProfile::AgrarianMarket => [
            0.215, 0.105, 0.070, 0.145, 0.065, 0.055, 0.030, 0.060, 0.075, 0.085, 0.035, 0.060,
        ],
        SocioEconomicProfile::IndustrialManufacturing => [
            0.045, 0.255, 0.085, 0.130, 0.085, 0.055, 0.035, 0.060, 0.070, 0.085, 0.035, 0.060,
        ],
        SocioEconomicProfile::MaritimeLogistics => [
            0.055, 0.135, 0.075, 0.155, 0.165, 0.075, 0.045, 0.060, 0.065, 0.080, 0.035, 0.055,
        ],
        SocioEconomicProfile::CivicUniversity => [
            0.040, 0.095, 0.065, 0.135, 0.055, 0.075, 0.045, 0.095, 0.165, 0.115, 0.055, 0.060,
        ],
        SocioEconomicProfile::MetropolitanFinance => [
            0.020, 0.090, 0.075, 0.150, 0.075, 0.085, 0.135, 0.075, 0.080, 0.100, 0.055, 0.060,
        ],
    };

    // Modulate by physical geography.
    w[0] *= 0.45 + 1.25 * f64::from(params.arable_share_01); // A: Agriculture
    w[1] *= 0.80 + 0.35 * f64::from(params.rail_corridor_access_01); // C: Manufacturing
    w[2] *= 0.90 + 0.25 * f64::from(params.ruggedness_01); // F: Construction
    w[4] *= 0.65
        + 0.45 * f64::from(params.coastal_port_access_01)
        + 0.45 * f64::from(params.rail_corridor_access_01); // H: Transport & Storage
    if matches!(
        params.climate_biome,
        ClimateBiome::MediterraneanBasin
            | ClimateBiome::CoastalMaritime
            | ClimateBiome::AlpineHighland
    ) {
        w[5] *= 1.15; // I: Hospitality
        w[10] *= 1.15; // R: Arts/Recreation
    }

    // Seed-deterministic mild perturbation (`+/- 4%`).
    for (idx, weight) in w.iter_mut().enumerate() {
        let h = wrapping_hash_combine64(params.seed, 0x200 + idx as u64);
        let delta = (((h & 0xffff) as f64) / 65_535.0 - 0.5) * 0.08;
        *weight = (*weight * (1.0 + delta)).max(0.01);
    }

    let sum_w: f64 = w.iter().sum();
    for weight in &mut w {
        *weight /= sum_w;
    }

    let worker_counts = allocate_integer_buckets(demo.employed_workforce, &w);
    let total_gdp = demo.annual_gdp_per_capita_usd * f64::from(demo.total_population);

    // Productivity multipliers by ISIC section (capital intensity).
    let prod_mult: [f64; 12] = [
        0.78, 1.24, 1.02, 0.92, 1.12, 0.72, 1.68, 0.96, 0.88, 1.04, 0.80, 0.82,
    ];
    let weighted_prod: f64 = w
        .iter()
        .zip(prod_mult.iter())
        .map(|(share, mult)| share * mult)
        .sum();

    SURVEY_ISIC_SECTIONS
        .iter()
        .enumerate()
        .map(|(i, &section)| {
            let output_share = (w[i] * prod_mult[i]) / weighted_prod;
            IsicWorkforceSlice {
                section,
                share_01: w[i],
                workers: worker_counts[i],
                annual_output_usd: total_gdp * output_share,
                upper_category: UpperCategory::OccurrentProcess,
            }
        })
        .collect()
}

fn solve_icatus_budget(
    params: &PseudoSurveyParams,
    demo: &DemographicsSummary,
) -> IcatusTimeBudget {
    // Cohort daily ICATUS 9-division profiles (each sums to 24.000 h):
    // [1:Employment, 2:OwnUseProd, 3:UnpaidDomestic, 4:UnpaidCare, 5:Volunteer,
    //  6:Learning, 7:Socializing, 8:CultureLeisure, 9:SelfCare(Sleep+Meals+Hygiene)]
    let youth: [f64; 9] = [0.20, 0.15, 0.65, 0.15, 0.25, 5.85, 2.05, 3.60, 11.10];
    let working: [f64; 9] = [6.35, 0.30, 1.85, 0.70, 0.25, 0.40, 1.50, 2.55, 10.10];
    let senior: [f64; 9] = [0.65, 0.45, 2.35, 0.65, 0.55, 0.35, 2.15, 4.75, 12.10];

    let mut per_cap = [0.0_f64; 9];
    for i in 0..9 {
        per_cap[i] = demo.youth_share * youth[i]
            + demo.working_age_share * working[i]
            + demo.senior_share * senior[i];
    }

    // Mild agrarian / university modulation before exact 24.000 h renormalization.
    per_cap[1] *= 0.75 + 0.85 * f64::from(params.arable_share_01);
    if params.socio_profile == SocioEconomicProfile::CivicUniversity {
        per_cap[5] *= 1.18;
    }

    let raw_sum: f64 = per_cap.iter().sum();
    for v in &mut per_cap {
        *v = (*v / raw_sum) * 24.0;
    }
    // Absorb floating-point ULP drift cleanly into SelfCareMaintenance (slot 8) for exact 24.000000 h.
    let partial_sum: f64 = per_cap[..8].iter().sum();
    per_cap[8] = 24.0 - partial_sum;

    let pop_f = f64::from(demo.total_population);
    let divisions: Vec<IcatusDivisionSlice> = IcatusDivision::ALL
        .iter()
        .enumerate()
        .map(|(i, &division)| IcatusDivisionSlice {
            division,
            per_capita_hours: per_cap[i],
            aggregate_person_hours_per_day: per_cap[i] * pop_f,
        })
        .collect();

    // Project onto `axiomatic_ontology` 6-bucket `[sleep, work, food, chores, leisure, care]`:
    // SelfCareMaintenance (slot 8) splits into ~78% sleep+hygiene and ~22% meals/food.
    let food_h = per_cap[8] * 0.22;
    let sleep_h = per_cap[8] - food_h;
    let work_h = per_cap[0] + per_cap[5]; // Employment + Learning
    let chores_h = per_cap[1] + per_cap[2]; // OwnUse + UnpaidDomestic
    let leisure_h = per_cap[6] + per_cap[7]; // Socializing + Culture/Leisure
    let care_h = 24.0 - (sleep_h + work_h + food_h + chores_h + leisure_h);

    let total_per_capita_hours: f64 = divisions.iter().map(|d| d.per_capita_hours).sum();
    IcatusTimeBudget {
        divisions,
        total_per_capita_hours,
        total_aggregate_person_hours_per_day: total_per_capita_hours * pop_f,
        six_bucket_hours: [sleep_h, work_h, food_h, chores_h, leisure_h, care_h],
    }
}

fn solve_coicop_spend(
    params: &PseudoSurveyParams,
    demo: &DemographicsSummary,
) -> Vec<CoicopSpendSlice> {
    // Baseline UN COICOP 01..13 household consumption weights.
    let mut weights: [f64; 13] = [
        0.145, // 01 Food & non-alcoholic beverages
        0.025, // 02 Alcoholic beverages & tobacco
        0.045, // 03 Clothing & footwear
        0.235, // 04 Housing, water, electricity, gas
        0.055, // 05 Furnishings & household equipment
        0.065, // 06 Health
        0.115, // 07 Transport
        0.042, // 08 Information & communication
        0.075, // 09 Recreation, sport & culture
        0.038, // 10 Education services
        0.072, // 11 Restaurants & accommodation
        0.048, // 12 Insurance & financial services
        0.040, // 13 Personal care & social protection
    ];

    // Modulate by climate & socio-economic profile.
    match params.climate_biome {
        ClimateBiome::AlpineHighland | ClimateBiome::BorealTimberland => {
            weights[3] *= 1.12; // Higher winter heating/housing
        }
        ClimateBiome::MediterraneanBasin | ClimateBiome::CoastalMaritime => {
            weights[10] *= 1.12; // Higher dining/hospitality
        }
        _ => {}
    }
    match params.socio_profile {
        SocioEconomicProfile::AgrarianMarket => {
            weights[0] *= 1.14;
            weights[6] *= 1.10;
        }
        SocioEconomicProfile::MetropolitanFinance => {
            weights[3] *= 1.14;
            weights[10] *= 1.15;
            weights[11] *= 1.25;
        }
        SocioEconomicProfile::CivicUniversity => {
            weights[9] *= 1.45;
            weights[8] *= 1.15;
        }
        _ => {}
    }

    let sum_w: f64 = weights.iter().sum();
    for w in &mut weights {
        *w /= sum_w;
    }

    let total_consumption_usd =
        (demo.total_household_income_usd - demo.household_savings_usd).max(0.0);

    let quads: [(IsicSection, IcatusDivision, u8); 13] = [
        (IsicSection::G, IcatusDivision::UnpaidDomestic, 10),
        (IsicSection::I, IcatusDivision::SocializingCommunity, 22),
        (IsicSection::G, IcatusDivision::SelfCareMaintenance, 61),
        (IsicSection::F, IcatusDivision::SelfCareMaintenance, 27),
        (IsicSection::C, IcatusDivision::UnpaidDomestic, 94),
        (IsicSection::Q, IcatusDivision::SelfCareMaintenance, 30),
        (IsicSection::H, IcatusDivision::Employment, 87),
        (
            IsicSection::S,
            IcatusDivision::CultureLeisureMediaSports,
            85,
        ),
        (
            IsicSection::R,
            IcatusDivision::CultureLeisureMediaSports,
            95,
        ),
        (IsicSection::P, IcatusDivision::Learning, 49),
        (IsicSection::I, IcatusDivision::SocializingCommunity, 21),
        (IsicSection::K, IcatusDivision::UnpaidDomestic, 49),
        (IsicSection::S, IcatusDivision::SelfCareMaintenance, 33),
    ];

    let mut slices = Vec::with_capacity(13);
    let mut running_spend = 0.0_f64;
    for (idx, &division) in CoicopDivision::ALL.iter().enumerate() {
        let spend = if idx == 12 {
            (total_consumption_usd - running_spend).max(0.0)
        } else {
            let s = total_consumption_usd * weights[idx];
            running_spend += s;
            s
        };
        let (isic, icatus, hs) = quads[idx];
        slices.push(CoicopSpendSlice {
            division,
            share_01: if total_consumption_usd > 0.0 {
                spend / total_consumption_usd
            } else {
                weights[idx]
            },
            annual_spend_usd: spend,
            un_quad: UnClassificationQuad {
                isic,
                icatus,
                coicop: division,
                wco_hs_chapter: hs,
            },
        });
    }
    slices
}

fn solve_leontief_supply(
    params: &PseudoSurveyParams,
    demo: &DemographicsSummary,
    isic: &[IsicWorkforceSlice],
    coicop: &[CoicopSpendSlice],
) -> LeontiefSupplyBalance {
    let pop = f64::from(demo.total_population);
    let agr_share = isic
        .iter()
        .find(|s| s.section == IsicSection::A)
        .map_or(0.06, |s| s.share_01);
    let mfg_share = isic
        .iter()
        .find(|s| s.section == IsicSection::C)
        .map_or(0.14, |s| s.share_01);

    let food_spend = coicop
        .iter()
        .find(|c| c.division == CoicopDivision::FoodAndNonAlcoholicBeverages)
        .map_or(pop * 3_200.0, |c| c.annual_spend_usd);
    let clothing_spend = coicop
        .iter()
        .find(|c| c.division == CoicopDivision::ClothingAndFootwear)
        .map_or(pop * 900.0, |c| c.annual_spend_usd);
    let furnishings_spend = coicop
        .iter()
        .find(|c| c.division == CoicopDivision::FurnishingsHouseholdEquipment)
        .map_or(pop * 1_100.0, |c| c.annual_spend_usd);
    let health_spend = coicop
        .iter()
        .find(|c| c.division == CoicopDivision::Health)
        .map_or(pop * 1_200.0, |c| c.annual_spend_usd);

    // `(hs_chapter, label, isic, coicop, retail_tonnes, loss_ratio, local_supply_ratio)`
    let specs: [(u8, &str, IsicSection, CoicopDivision, f64, f64, f64); 6] = [
        (
            10,
            "Cereals, grain & milled flour",
            IsicSection::A,
            CoicopDivision::FoodAndNonAlcoholicBeverages,
            (food_spend / 4_800.0).max(pop * 0.16),
            0.09,
            (0.45 + 1.35 * f64::from(params.arable_share_01) + agr_share * 2.5).clamp(0.25, 1.95),
        ),
        (
            15,
            "Oilseeds, dairy & preserves",
            IsicSection::A,
            CoicopDivision::FoodAndNonAlcoholicBeverages,
            (food_spend / 6_200.0).max(pop * 0.11),
            0.07,
            (0.40 + 1.10 * f64::from(params.arable_share_01) + agr_share * 2.0).clamp(0.25, 1.65),
        ),
        (
            22,
            "Beverages, brewed & bottled goods",
            IsicSection::I,
            CoicopDivision::AlcoholicBeveragesAndTobacco,
            pop * 0.085,
            0.05,
            (0.65 + 0.55 * mfg_share * 4.0).clamp(0.35, 1.40),
        ),
        (
            61,
            "Apparel, textiles & footwear",
            IsicSection::C,
            CoicopDivision::ClothingAndFootwear,
            (clothing_spend / 18_500.0).max(pop * 0.018),
            0.04,
            (0.35 + mfg_share * 3.8).clamp(0.20, 1.60),
        ),
        (
            84,
            "Household goods, timber & light machinery",
            IsicSection::C,
            CoicopDivision::FurnishingsHouseholdEquipment,
            (furnishings_spend / 9_200.0).max(pop * 0.045),
            0.06,
            (0.42 + mfg_share * 4.2 + 0.25 * f64::from(params.rail_corridor_access_01))
                .clamp(0.25, 1.85),
        ),
        (
            30,
            "Pharmaceutical & clinical supplies",
            IsicSection::Q,
            CoicopDivision::Health,
            (health_spend / 62_000.0).max(pop * 0.005),
            0.02,
            (0.30 + mfg_share * 2.6 + 0.20 * f64::from(params.coastal_port_access_01))
                .clamp(0.18, 1.35),
        ),
    ];

    let mut commodities = Vec::with_capacity(specs.len());
    let mut total_agr = 0.0_f64;
    let mut total_mill_factory = 0.0_f64;
    let mut total_warehouse = 0.0_f64;
    let mut total_retail = 0.0_f64;
    let mut total_net_trade = 0.0_f64;

    for (hs, label, section, coicop_div, retail_t, loss_ratio, local_ratio) in specs {
        let processing_loss = retail_t * loss_ratio;
        let required_input = retail_t + processing_loss;
        let producer_t = required_input * local_ratio;
        // Exact mass conservation: `producer + imports == retail + processing_loss + exports`
        // => `net_import_export = required_input - producer_t`.
        let net_import_export = required_input - producer_t;
        let processed_t = (producer_t * (1.0 - loss_ratio * 0.5)).max(retail_t * 0.5);
        let warehoused_t = retail_t + net_import_export.abs() * 0.65;

        if section == IsicSection::A {
            total_agr += producer_t;
        }
        total_mill_factory += processed_t;
        total_warehouse += warehoused_t;
        total_retail += retail_t;
        total_net_trade += net_import_export;

        commodities.push(WcoHsCommodityFlow {
            hs_chapter: hs,
            label: label.to_string(),
            isic: section,
            coicop: coicop_div,
            producer_tonnes_yr: producer_t,
            processed_tonnes_yr: processed_t,
            warehoused_tonnes_yr: warehoused_t,
            retail_tonnes_yr: retail_t,
            processing_loss_tonnes_yr: processing_loss,
            net_import_export_tonnes_yr: net_import_export,
        });
    }

    LeontiefSupplyBalance {
        commodities,
        total_agriculture_tonnes_yr: total_agr,
        total_mill_factory_tonnes_yr: total_mill_factory,
        total_warehouse_throughput_tonnes_yr: total_warehouse,
        total_retail_tonnes_yr: total_retail,
        total_net_trade_tonnes_yr: total_net_trade,
    }
}

fn solve_facility_quotas(
    params: &PseudoSurveyParams,
    demo: &DemographicsSummary,
    isic: &[IsicWorkforceSlice],
    coicop: &[CoicopSpendSlice],
    supply: &LeontiefSupplyBalance,
) -> Vec<FacilityQuotaSpec> {
    let pop = f64::from(demo.total_population);
    let households = f64::from(demo.total_households);
    let workers_of = |sec: IsicSection| -> f64 {
        isic.iter()
            .find(|s| s.section == sec)
            .map_or(10.0, |s| f64::from(s.workers))
    };
    let spend_of = |div: CoicopDivision| -> f64 {
        coicop
            .iter()
            .find(|c| c.division == div)
            .map_or(100_000.0, |c| c.annual_spend_usd)
    };

    // Urbanization ratio splits dwellings between detached/row houses and apartment towers.
    let urban_apt_share: f64 = match params.socio_profile {
        SocioEconomicProfile::MetropolitanFinance => 0.56,
        SocioEconomicProfile::CivicUniversity => 0.44,
        SocioEconomicProfile::MaritimeLogistics => 0.42,
        SocioEconomicProfile::IndustrialManufacturing => 0.36,
        SocioEconomicProfile::BalancedRegional => 0.32,
        SocioEconomicProfile::AgrarianMarket => 0.16,
    } + match params.historic_school {
        HistoricSchool::Bauhaus | HistoricSchool::ArtDeco | HistoricSchool::CivicBeauxArts => 0.05,
        HistoricSchool::VernacularTimber | HistoricSchool::ArtsAndCrafts => -0.04,
        HistoricSchool::IndustrialBrick => 0.02,
    };
    let apt_hh_share = urban_apt_share.clamp(0.10, 0.72);
    let apt_households = (households * apt_hh_share).round() as u32;
    let house_households = demo.total_households.saturating_sub(apt_households).max(1);

    let res_houses = house_households.max(1);
    let apt_units_per_building =
        if params.socio_profile == SocioEconomicProfile::MetropolitanFinance {
            28.0
        } else {
            18.0
        };
    let apt_buildings = ((f64::from(apt_households) / apt_units_per_building).ceil() as u32).max(1);

    let grocery_count = ((pop / 2_800.0).ceil() as u32).max(1);
    let retail_count = (((workers_of(IsicSection::G) / 14.0)
        + (spend_of(CoicopDivision::ClothingAndFootwear) / 2_800_000.0))
        * 0.5)
        .ceil()
        .max(2.0) as u32;

    // WHO benchmark: ~3.2 hospital/clinic beds per 1,000 residents; 1 facility per ~48 beds.
    let clinic_beds = ((pop * 3.2 / 1_000.0).ceil() as u32).max(4);
    let clinic_count = ((f64::from(clinic_beds) / 48.0).ceil() as u32).max(1);

    // UNESCO benchmark: 1 classroom per 24 students, ~18 classrooms per school/library campus.
    let classrooms = ((f64::from(demo.student_population) / 24.0).ceil() as u32).max(2);
    let school_count = ((f64::from(classrooms) / 18.0).ceil() as u32).max(1);

    // Oldenburg third places: cafes & taverns scaled from hospitality workers & dining spend.
    let tavern_cafe_count = ((workers_of(IsicSection::I) / 16.0).ceil() as u32).max(2);
    let tavern_seats = tavern_cafe_count.saturating_mul(42);

    // Manufacturing workshops/factories from ISIC C + F workers (~34 workers/facility).
    let workshop_count = (((workers_of(IsicSection::C) + workers_of(IsicSection::F) * 0.25) / 34.0)
        .ceil() as u32)
        .max(1);
    let workbenches = workshop_count.saturating_mul(16);

    // Grain mills & farmsteads from agricultural workers + primary tonnage.
    let farm_mill_count = (((workers_of(IsicSection::A) / 18.0)
        + (supply.total_agriculture_tonnes_yr / 2_400.0))
        * 0.5)
        .ceil()
        .max(1.0) as u32;
    let silo_tonnes = (supply.total_agriculture_tonnes_yr * 0.28).ceil().max(50.0) as u32;

    // Freight & transit hubs from ISIC H workforce + rail/port access.
    let transit_hub_count = ((workers_of(IsicSection::H) / 75.0
        + f64::from(params.rail_corridor_access_01) * 4.0
        + f64::from(params.coastal_port_access_01) * 2.0)
        .ceil() as u32)
        .max(1);
    let transit_docks = transit_hub_count.saturating_mul(6);

    // UN-Habitat benchmark: >= 9 m^2 public green/civic plaza space per capita (~2,400 m^2 per site).
    let civic_park_m2 = (pop * 9.5).max(2_400.0);
    let civic_park_count = ((civic_park_m2 / 14_500.0).ceil() as u32).max(2);
    let park_hectares_tenths = ((civic_park_m2 / 1_000.0).ceil() as u32).max(1);

    // Utility substations: ~1 substation per 3,500 residents + climate heating/cooling factor.
    let climate_load = match params.climate_biome {
        ClimateBiome::AlpineHighland | ClimateBiome::BorealTimberland => 1.18,
        ClimateBiome::MediterraneanBasin => 1.10,
        _ => 1.0,
    };
    let utility_count = ((pop * climate_load / 3_500.0).ceil() as u32).max(1);
    let mva_feeders = utility_count.saturating_mul(12);

    let mut quotas = Vec::with_capacity(12);
    let push_quota = |out: &mut Vec<FacilityQuotaSpec>,
                      family: FacilityFamily,
                      count: u32,
                      avg_area_m2: f64,
                      cap_units: u32,
                      cap_label: &str,
                      storey_weights: [f64; 6],
                      walkshed_m: u32,
                      basis: &str| {
        let hist_vec = allocate_integer_buckets(count, &storey_weights);
        out.push(FacilityQuotaSpec {
            family,
            upper_category: UpperCategory::IndependentContinuant,
            un_quad: family.un_quad(),
            target_building_count: count,
            total_floor_area_m2: f64::from(count) * avg_area_m2,
            capacity_units: cap_units.max(1),
            capacity_unit_label: cap_label.to_string(),
            storey_histogram: [
                hist_vec[0],
                hist_vec[1],
                hist_vec[2],
                hist_vec[3],
                hist_vec[4],
                hist_vec[5],
            ],
            walkshed_15min_radius_m: walkshed_m,
            un_who_ratio_basis: basis.to_string(),
        });
    };

    push_quota(
        &mut quotas,
        FacilityFamily::ResidentialDwelling,
        res_houses,
        132.0,
        res_houses,
        "households",
        [0.44, 0.46, 0.10, 0.0, 0.0, 0.0],
        400,
        "UN-Habitat household dwelling parity (detached/row 1-3F)",
    );
    push_quota(
        &mut quotas,
        FacilityFamily::ApartmentTower,
        apt_buildings,
        apt_units_per_building * 74.0,
        apt_households.max(1),
        "households",
        [0.0, 0.0, 0.14, 0.34, 0.30, 0.22],
        450,
        "UN-Habitat multi-family core housing (3-6F+ transect T4-T6)",
    );
    push_quota(
        &mut quotas,
        FacilityFamily::GroceryMarket,
        grocery_count,
        620.0,
        grocery_count.saturating_mul(84),
        "shelves",
        [0.65, 0.30, 0.05, 0.0, 0.0, 0.0],
        450,
        "Moreno 15-Minute City daily food market (1 per 2,800 residents)",
    );
    push_quota(
        &mut quotas,
        FacilityFamily::RetailShop,
        retail_count,
        245.0,
        retail_count.saturating_mul(36),
        "shelves",
        [0.35, 0.45, 0.15, 0.05, 0.0, 0.0],
        550,
        "ISIC G retail workforce & COICOP 03/05 commercial frontage",
    );
    push_quota(
        &mut quotas,
        FacilityFamily::ClinicHospital,
        clinic_count,
        2_850.0,
        clinic_beds,
        "beds",
        [0.18, 0.32, 0.26, 0.14, 0.06, 0.04],
        1_200,
        "WHO 3.2 inpatient/outpatient beds per 1,000 residents",
    );
    push_quota(
        &mut quotas,
        FacilityFamily::SchoolLibrary,
        school_count,
        1_920.0,
        classrooms,
        "classrooms",
        [0.20, 0.50, 0.25, 0.05, 0.0, 0.0],
        700,
        "UNESCO 1 classroom per 24 students + civic print library",
    );
    push_quota(
        &mut quotas,
        FacilityFamily::TavernCafe,
        tavern_cafe_count,
        210.0,
        tavern_seats,
        "seats",
        [0.52, 0.38, 0.10, 0.0, 0.0, 0.0],
        400,
        "Oldenburg third-place ratio scaled from ISIC I hospitality demand",
    );
    push_quota(
        &mut quotas,
        FacilityFamily::WorkshopFactory,
        workshop_count,
        1_480.0,
        workbenches,
        "workbenches",
        [0.68, 0.26, 0.06, 0.0, 0.0, 0.0],
        1_100,
        "ISIC C/F industrial floorplate (34 workers per workshop/factory)",
    );
    push_quota(
        &mut quotas,
        FacilityFamily::GrainMillFarm,
        farm_mill_count,
        890.0,
        silo_tonnes,
        "silo_tonnes",
        [0.72, 0.22, 0.06, 0.0, 0.0, 0.0],
        1_600,
        "ISIC A & WCO HS 10/15 agrarian production & grain silo storage",
    );
    push_quota(
        &mut quotas,
        FacilityFamily::FreightTransitHub,
        transit_hub_count,
        1_640.0,
        transit_docks,
        "docks",
        [0.58, 0.32, 0.10, 0.0, 0.0, 0.0],
        800,
        "ISIC H intermodal logistics, rail stations, bus loops & freight docks",
    );
    push_quota(
        &mut quotas,
        FacilityFamily::CivicPlazaPark,
        civic_park_count,
        civic_park_m2 / f64::from(civic_park_count),
        park_hectares_tenths,
        "tenth_ha_civic",
        [0.85, 0.15, 0.0, 0.0, 0.0, 0.0],
        400,
        "UN-Habitat >= 9.5 m^2 public green/plaza space per capita",
    );
    push_quota(
        &mut quotas,
        FacilityFamily::UtilitySubstation,
        utility_count,
        360.0,
        mva_feeders,
        "mva_feeders",
        [0.90, 0.10, 0.0, 0.0, 0.0, 0.0],
        1_000,
        "Grid distribution & water/power resilience (1 per 3,500 residents)",
    );

    quotas
}

fn solve_spatial_field(
    params: &PseudoSurveyParams,
    demo: &DemographicsSummary,
    isic: &[IsicWorkforceSlice],
) -> SurveyGridField {
    let n = SURVEY_GRID_DIM;
    let cell_span_km = params.region_span_km / (n as f32);
    let cell_area_km2 = cell_span_km * cell_span_km;

    // Christaller K=4 hierarchy: 1 Primate Metro + 3 Regional Centers + 6 Market Towns.
    let mut central_places = Vec::with_capacity(10);
    let cbd_x = wrapping_mod_add_u8(6, (wrapping_hash_mix64(params.seed ^ 0x301) % 4) as u8, 12);
    let cbd_y = wrapping_mod_add_u8(6, (wrapping_hash_mix64(params.seed ^ 0x302) % 4) as u8, 12);
    let to_center_km = |cx: u8, cy: u8| -> [f32; 2] {
        [
            (f32::from(cx) + 0.5) * cell_span_km,
            (f32::from(cy) + 0.5) * cell_span_km,
        ]
    };

    central_places.push(CentralPlaceNode {
        rank: 1,
        cell_x: cbd_x,
        cell_y: cbd_y,
        center_km: to_center_km(cbd_x, cbd_y),
        tier_label: 3, // Metro
        weight_01: 1.0,
    });

    // 3 Regional centers arranged on a K=4 transport ring around the primate metro.
    let ring_offsets: [(i8, i8); 3] = [(-4, -3), (4, -2), (-1, 4)];
    for (idx, &(dx, dy)) in ring_offsets.iter().enumerate() {
        let jitter_x = ((wrapping_hash_combine64(params.seed, 0x310 + idx as u64) % 3) as i8) - 1;
        let jitter_y = ((wrapping_hash_combine64(params.seed, 0x320 + idx as u64) % 3) as i8) - 1;
        let cx =
            (i16::from(cbd_x) + i16::from(dx) + i16::from(jitter_x)).clamp(1, (n - 2) as i16) as u8;
        let cy =
            (i16::from(cbd_y) + i16::from(dy) + i16::from(jitter_y)).clamp(1, (n - 2) as i16) as u8;
        central_places.push(CentralPlaceNode {
            rank: (idx + 2) as u8,
            cell_x: cx,
            cell_y: cy,
            center_km: to_center_km(cx, cy),
            tier_label: 2, // Regional
            weight_01: 0.62 - (idx as f32) * 0.05,
        });
    }

    // 6 Market towns filling the K=4 interstitial lattice.
    let town_offsets: [(i8, i8); 6] = [(-6, 1), (6, 2), (2, -5), (-3, 6), (5, 5), (-5, -5)];
    for (idx, &(dx, dy)) in town_offsets.iter().enumerate() {
        let cx = (i16::from(cbd_x) + i16::from(dx)).clamp(0, (n - 1) as i16) as u8;
        let cy = (i16::from(cbd_y) + i16::from(dy)).clamp(0, (n - 1) as i16) as u8;
        central_places.push(CentralPlaceNode {
            rank: (idx + 5) as u8,
            cell_x: cx,
            cell_y: cy,
            center_km: to_center_km(cx, cy),
            tier_label: 1, // Town
            weight_01: 0.36 - (idx as f32) * 0.02,
        });
    }

    let agr_strong = isic
        .iter()
        .find(|s| s.section == IsicSection::A)
        .map_or(0.06, |s| s.share_01)
        > 0.11;
    let fin_strong = isic
        .iter()
        .find(|s| s.section == IsicSection::K)
        .map_or(0.04, |s| s.share_01)
        > 0.09;

    // First pass: evaluate terrain, bid-rent, and unnormalized resident/workforce attraction.
    let mut raw_cells = Vec::with_capacity(n * n);
    let mut pop_weights = Vec::with_capacity(n * n);
    let mut job_weights = Vec::with_capacity(n * n);

    for gy in 0..n {
        for gx in 0..n {
            let center_km = to_center_km(gx as u8, gy as u8);
            let h = wrapping_hash_combine64(params.seed, ((gy as u64) << 8) | (gx as u64));
            let noise_a = ((h & 0xffff) as f32) / 65_535.0;
            let noise_b = (((h >> 16) & 0xffff) as f32) / 65_535.0;

            // Smooth topographic ridge + ruggedness modulation.
            let nx = (gx as f32) / (n as f32);
            let ny = (gy as f32) / (n as f32);
            let ridge =
                ((nx * std::f32::consts::PI).sin() * (ny * std::f32::consts::PI).cos()).abs();
            let elevation_norm_01 =
                (0.18 + ridge * 0.55 * params.ruggedness_01 + noise_a * 0.25).clamp(0.0, 1.0);
            let slope_01 =
                (params.ruggedness_01 * (0.35 + 0.65 * ridge) + noise_b * 0.12).clamp(0.0, 1.0);
            let arable_suitability_01 = (params.arable_share_01 * (1.0 - slope_01 * 0.72)
                + (1.0 - elevation_norm_01) * 0.22)
                .clamp(0.0, 1.0);

            // Distance to primary CBD & nearest secondary central place (in metres for bid_rent_value).
            let cbd = central_places[0];
            let dist_cbd_km = hypot_km(center_km, cbd.center_km);
            let mut nearest_station_km = dist_cbd_km;
            let mut central_influence = 0.0_f64;
            for node in &central_places {
                let d_km = hypot_km(center_km, node.center_km);
                if d_km < nearest_station_km {
                    nearest_station_km = d_km;
                }
                let scale = match node.tier_label {
                    3 => f64::from(params.region_span_km) * 0.22,
                    2 => f64::from(params.region_span_km) * 0.14,
                    _ => f64::from(params.region_span_km) * 0.09,
                };
                central_influence = central_influence
                    .max(f64::from(node.weight_01) * (-f64::from(d_km) / scale).exp());
            }

            // Corridor proximity (rail diagonal + coastal west/south edge).
            let rail_dist_km = ((center_km[0] - center_km[1]).abs()
                * std::f32::consts::FRAC_1_SQRT_2)
                .min(params.region_span_km);
            let rail_bonus = f64::from(params.rail_corridor_access_01)
                * (-f64::from(rail_dist_km) / (f64::from(params.region_span_km) * 0.18)).exp();
            let coast_bonus =
                f64::from(params.coastal_port_access_01) * (-(f64::from(nx.min(ny))) / 0.22).exp();

            // Convert macro region distances into Alonso-Muth-Mills bid-rent scale.
            let dist_cbd_m = f64::from(dist_cbd_km) * 1_000.0;
            let cbd_scale_m = f64::from(params.region_span_km) * 210.0;
            let dist_station_m = f64::from(nearest_station_km) * 35.0;
            let dist_amenity_m = f64::from(nearest_station_km) * 22.0;
            let syntax_norm = (central_influence * 0.65 + rail_bonus * 0.35).clamp(0.0, 1.0);
            let dist_nuisance_m = if slope_01 > 0.65 { 90.0 } else { 1_200.0 };

            let base_bid = bid_rent_value(
                dist_cbd_m,
                cbd_scale_m,
                dist_station_m,
                dist_amenity_m,
                syntax_norm,
                dist_nuisance_m,
            );
            let bid_rent_01 = ((base_bid * 0.72 + central_influence * 0.28 + coast_bonus * 0.10)
                * (1.0 - f64::from(slope_01) * 0.35))
                .clamp(0.0, 1.0) as f32;

            let dominant_transect =
                SurveyTransect::from_worldgen(TransectZone::from_bid_rent(f64::from(bid_rent_01)));

            let dominant_isic_section = match dominant_transect {
                SurveyTransect::T6UrbanCore => {
                    if fin_strong {
                        IsicSection::K
                    } else {
                        IsicSection::G
                    }
                }
                SurveyTransect::T5UrbanCenter => {
                    if params.socio_profile == SocioEconomicProfile::CivicUniversity {
                        IsicSection::P
                    } else {
                        IsicSection::I
                    }
                }
                SurveyTransect::T4GeneralUrban => {
                    if rail_bonus > 0.48 {
                        IsicSection::H
                    } else if params.socio_profile == SocioEconomicProfile::IndustrialManufacturing
                    {
                        IsicSection::C
                    } else {
                        IsicSection::Q
                    }
                }
                SurveyTransect::T3SubUrban => {
                    if rail_bonus > 0.35 {
                        IsicSection::C
                    } else {
                        IsicSection::F
                    }
                }
                SurveyTransect::T2Rural => {
                    if agr_strong || arable_suitability_01 >= 0.35 {
                        IsicSection::A
                    } else {
                        IsicSection::H
                    }
                }
                SurveyTransect::T1Natural => {
                    if arable_suitability_01 >= 0.45 {
                        IsicSection::A
                    } else {
                        IsicSection::R
                    }
                }
            };

            let service_accessibility_01 =
                (bid_rent_01 * 0.70 + (syntax_norm as f32) * 0.25 + (coast_bonus as f32) * 0.05)
                    .clamp(0.04, 1.0);

            // Nighttime residents prefer T3-T5 living rings + gentle slope; daytime jobs peak
            // sharper at T5-T6 cores & rail/port corridors.
            let buildability = (1.0 - f64::from(slope_01) * 0.65).max(0.12);
            let res_w = (0.04 + f64::from(bid_rent_01).powf(1.55) * 4.5 + central_influence * 1.4)
                * buildability;
            let job_w = (0.02
                + f64::from(bid_rent_01).powf(2.35) * 7.2
                + rail_bonus * 1.6
                + coast_bonus * 1.1)
                * buildability;

            pop_weights.push(res_w);
            job_weights.push(job_w);
            raw_cells.push(SurveyMacroCell {
                cell_x: gx as u8,
                cell_y: gy as u8,
                center_km,
                elevation_norm_01,
                slope_01,
                arable_suitability_01,
                bid_rent_01,
                dominant_transect,
                dominant_isic_section,
                nighttime_resident_density: 0.0,
                daytime_workforce_density: 0.0,
                service_accessibility_01,
            });
        }
    }

    let pop_w_sum: f64 = pop_weights.iter().sum::<f64>().max(1e-9);
    let job_w_sum: f64 = job_weights.iter().sum::<f64>().max(1e-9);
    let total_pop = f64::from(demo.total_population);
    let total_jobs = f64::from(demo.employed_workforce);
    let area_f64 = f64::from(cell_area_km2).max(1e-6);

    let mut cells: Xar<SurveyMacroCell> = Xar::with_preallocated_slabs(n * n);
    for (idx, mut cell) in raw_cells.into_iter().enumerate() {
        cell.nighttime_resident_density =
            ((total_pop * (pop_weights[idx] / pop_w_sum)) / area_f64) as f32;
        cell.daytime_workforce_density =
            ((total_jobs * (job_weights[idx] / job_w_sum)) / area_f64) as f32;
        cells.push(cell);
    }

    SurveyGridField {
        width: n,
        height: n,
        cell_span_km,
        cell_area_km2,
        central_places,
        cells,
    }
}

fn solve_commute_od_matrix(
    params: &PseudoSurveyParams,
    demo: &DemographicsSummary,
    field: &SurveyGridField,
) -> Vec<CommuteOdFlow> {
    // Select top 12 residential origin cells & top 12 employment destination cells, then apply
    // doubly-constrained gravity balancing scaled exactly to `employed_workforce`.
    let n_zones = 12_usize.min(field.cells.len());
    let mut origins: Vec<(usize, f64)> = field
        .cells
        .iter()
        .enumerate()
        .map(|(idx, c)| (idx, f64::from(c.nighttime_resident_density)))
        .collect();
    origins.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    origins.truncate(n_zones);

    let mut dests: Vec<(usize, f64)> = field
        .cells
        .iter()
        .enumerate()
        .map(|(idx, c)| (idx, f64::from(c.daytime_workforce_density)))
        .collect();
    dests.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    dests.truncate(n_zones);

    let total_workers = f64::from(demo.employed_workforce);
    let o_sum: f64 = origins.iter().map(|(_, v)| *v).sum::<f64>().max(1e-9);
    let d_sum: f64 = dests.iter().map(|(_, v)| *v).sum::<f64>().max(1e-9);
    let row_targets: Vec<f64> = origins
        .iter()
        .map(|(_, v)| total_workers * (*v / o_sum))
        .collect();
    let col_targets: Vec<f64> = dests
        .iter()
        .map(|(_, v)| total_workers * (*v / d_sum))
        .collect();

    let impedance_scale = (f64::from(params.region_span_km) * 0.24).max(6.0);
    let mut matrix = vec![0.0_f64; n_zones * n_zones];
    for (r, &(oi, _)) in origins.iter().enumerate() {
        let oc = &field.cells[oi];
        for (c, &(di, _)) in dests.iter().enumerate() {
            let dc = &field.cells[di];
            let dist_km = f64::from(hypot_km(oc.center_km, dc.center_km));
            let friction = (-dist_km / impedance_scale).exp().max(1e-4);
            matrix[r * n_zones + c] = row_targets[r] * col_targets[c] * friction;
        }
    }

    // 8 Furness / IPF iterations for doubly-constrained OD balance.
    for _ in 0..8 {
        for r in 0..n_zones {
            let s: f64 = (0..n_zones).map(|c| matrix[r * n_zones + c]).sum();
            if s > 1e-12 {
                let scale = row_targets[r] / s;
                for c in 0..n_zones {
                    matrix[r * n_zones + c] *= scale;
                }
            }
        }
        for c in 0..n_zones {
            let s: f64 = (0..n_zones).map(|r| matrix[r * n_zones + c]).sum();
            if s > 1e-12 {
                let scale = col_targets[c] / s;
                for r in 0..n_zones {
                    matrix[r * n_zones + c] *= scale;
                }
            }
        }
    }

    let mat_sum: f64 = matrix.iter().sum::<f64>().max(1e-12);
    let renorm = total_workers / mat_sum;
    let mut flows = Vec::with_capacity(n_zones * n_zones);
    for (r, &(oi, _)) in origins.iter().enumerate() {
        let oc = &field.cells[oi];
        for (c, &(di, _)) in dests.iter().enumerate() {
            let dc = &field.cells[di];
            let commuters = matrix[r * n_zones + c] * renorm;
            let dist_km = hypot_km(oc.center_km, dc.center_km);
            let dominant_mode = if dist_km <= field.cell_span_km * 0.35 {
                CommuteMode::WalkCycle
            } else if params.rail_corridor_access_01 >= 0.50 && dist_km >= field.cell_span_km * 2.2
            {
                CommuteMode::SurfaceRail
            } else if oc.service_accessibility_01 >= 0.45 && dc.service_accessibility_01 >= 0.55 {
                CommuteMode::BusTransit
            } else {
                CommuteMode::PrivateVehicle
            };
            flows.push(CommuteOdFlow {
                origin_cell: oi as u16,
                destination_cell: di as u16,
                distance_km: dist_km,
                daily_commuters: commuters,
                dominant_mode,
                destination_isic: dc.dominant_isic_section,
            });
        }
    }
    flows.sort_by(|a, b| {
        b.daily_commuters
            .total_cmp(&a.daily_commuters)
            .then_with(|| a.origin_cell.cmp(&b.origin_cell))
            .then_with(|| a.destination_cell.cmp(&b.destination_cell))
    });
    flows
}

fn run_ontological_sample_audits(
    demo: &DemographicsSummary,
    icatus: &IcatusTimeBudget,
) -> Vec<OntologicalSampleAudit> {
    let hours_f32 = [
        icatus.six_bucket_hours[0] as f32,
        icatus.six_bucket_hours[1] as f32,
        icatus.six_bucket_hours[2] as f32,
        icatus.six_bucket_hours[3] as f32,
        icatus.six_bucket_hours[4] as f32,
        icatus.six_bucket_hours[5] as f32,
    ];
    let monthly_liquidity =
        (demo.total_household_income_usd / f64::from(demo.total_households.max(1)) / 12.0)
            .clamp(600.0, 25_000.0) as f32;

    let samples: [(&str, OntologicalEventSnapshot); 2] = [
        (
            "neighborhood_bistro_dining_a01_a08",
            OntologicalEventSnapshot {
                day: 12,
                actor_id: 1,
                space_tag: "neighborhood_cafe_dining_room".to_string(),
                expression_tag: "PseudoSurvey:TavernCafe:SocialMeal".to_string(),
                upper_category: UpperCategory::OccurrentProcess,
                un_quad: FacilityFamily::TavernCafe.un_quad(),
                spend_usd: 24.0,
                available_liquidity_usd: monthly_liquidity,
                supply_units_consumed: 1.0,
                supply_units_available: 16.0,
                actor_colocated_with_target: true,
                venue_open_now: true,
                actor_incapacitated: false,
                action_requires_healthy: false,
                icatus_day_hours: hours_f32,
                action_name: "EatAtTable".to_string(),
                action_class: ActionClass::ConsumeMeal,
                space_traits: SpaceTraits::ENCLOSED_INDOOR
                    | SpaceTraits::PUBLIC_ZONE
                    | SpaceTraits::TABLE_SUPPORT
                    | SpaceTraits::SEAT_SUPPORT,
                object_traits: ObjectTraits::PLATED_MEAL,
                garment_traits: GarmentTraits::OUTDOOR_ACCEPTABLE,
                actor_seated: true,
                minute_of_day: 19 * 60,
                temp_c_tenths: 210,
                max_memory_day: 12,
                sleep_debt_h: 1.2,
                burnout_01: 0.22,
                immune_01: 0.90,
                conatus_01: 0.78,
                bac_hp: 0,
            },
        ),
        (
            "domestic_kitchen_meal_a01_a08",
            OntologicalEventSnapshot {
                day: 12,
                actor_id: 2,
                space_tag: "residential_dwelling_dining".to_string(),
                expression_tag: "PseudoSurvey:ResidentialDwelling:DomesticMeal".to_string(),
                upper_category: UpperCategory::OccurrentProcess,
                un_quad: FacilityFamily::GroceryMarket.un_quad(),
                spend_usd: 11.5,
                available_liquidity_usd: monthly_liquidity,
                supply_units_consumed: 1.0,
                supply_units_available: 8.0,
                actor_colocated_with_target: true,
                venue_open_now: true,
                actor_incapacitated: false,
                action_requires_healthy: false,
                icatus_day_hours: hours_f32,
                action_name: "EatAtTable".to_string(),
                action_class: ActionClass::ConsumeMeal,
                space_traits: SpaceTraits::ENCLOSED_INDOOR
                    | SpaceTraits::HOME_DWELLING
                    | SpaceTraits::TABLE_SUPPORT
                    | SpaceTraits::SEAT_SUPPORT,
                object_traits: ObjectTraits::PLATED_MEAL,
                garment_traits: GarmentTraits::OUTDOOR_ACCEPTABLE,
                actor_seated: true,
                minute_of_day: 8 * 60,
                temp_c_tenths: 205,
                max_memory_day: 11,
                sleep_debt_h: 0.8,
                burnout_01: 0.16,
                immune_01: 0.92,
                conatus_01: 0.82,
                bac_hp: 0,
            },
        ),
    ];

    samples
        .iter()
        .map(|(label, ev)| {
            let verdict = verify_ontological_event(ev);
            OntologicalSampleAudit {
                scenario_label: (*label).to_string(),
                axioms_checked: verdict.axioms_checked,
                passed: verdict.is_valid(),
                violation_count: verdict.violations.len(),
            }
        })
        .collect()
}

/// Realization balance classification for a facility category compared against the survey quota.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RealizationBalanceStatus {
    Balanced,
    Surplus,
    Deficit,
}

/// Per-facility-family comparison between pseudo-survey target quota and realized `RegionalWorld`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FacilityRealizationComparison {
    pub family: FacilityFamily,
    pub survey_target_count: u32,
    pub realized_count: u32,
    /// `realized_count / survey_target_count` (`1.0` = exact equilibrium).
    pub surplus_deficit_ratio: f32,
    /// Smooth log-ratio fit score in `[0.0, 1.0]`.
    pub fit_score_01: f32,
    pub status: RealizationBalanceStatus,
}

/// Concrete PCG parameter tuning recommendation emitted when realized PCG diverges from survey.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParameterTuningRecommendation {
    pub parameter_key: String,
    pub family: FacilityFamily,
    pub direction: String,
    pub magnitude_hint: f32,
    pub rationale: String,
}

/// Closed-loop evaluation report comparing a [`PseudoSurveyDataset`] against a live
/// [`RegionalWorld`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurveyRealizationReport {
    pub survey_seed: u64,
    pub world_seed: u64,
    pub realized_settlements_total: usize,
    pub realized_metros: usize,
    pub realized_regional_centers: usize,
    pub realized_towns: usize,
    pub realized_villages: usize,
    pub overall_fit_score_01: f32,
    pub spatial_density_fit_01: f32,
    pub settlement_hierarchy_fit_01: f32,
    pub category_comparisons: Vec<FacilityRealizationComparison>,
    pub tuning_recommendations: Vec<ParameterTuningRecommendation>,
}

/// Closed-loop real-PCG evaluator comparing a pre-PCG [`PseudoSurveyDataset`] against an actual
/// generated [`RegionalWorld`] (e.g. `v300`/`v400` Seed `42` or Seed `573114`).
pub fn evaluate_survey_vs_realized_pcg(
    dataset: &PseudoSurveyDataset,
    world: &RegionalWorld,
) -> SurveyRealizationReport {
    let atlas = world.atlas();
    let summary = atlas.summary();
    let settlements = atlas.settlements();

    // Exact count of v400 `non_grid_towns` buildings (fast O(N) in-memory scan, zero chunk gen).
    let mut ng_settlement_ids = BTreeSet::new();
    let mut ng_houses = 0_u32;
    let mut ng_apartments = 0_u32;
    let mut ng_groceries = 0_u32;
    let mut ng_shops = 0_u32;
    let mut ng_taverns_cafes = 0_u32;
    let mut ng_workshops = 0_u32;
    let mut ng_clinics = 0_u32;
    let mut ng_civic = 0_u32;
    if world.features().non_grid_towns {
        for town in world.non_grid_towns() {
            ng_settlement_ids.insert(town.settlement_id);
            for b in &town.buildings {
                if b.use_kind == ParcelUse::PocketPark {
                    ng_civic = ng_civic.saturating_add(1);
                    continue;
                }
                match b.role() {
                    NonGridBuildingRole::ResidentialHouse => {
                        ng_houses = ng_houses.saturating_add(1);
                    }
                    NonGridBuildingRole::ApartmentBlock | NonGridBuildingRole::HotelLodging => {
                        ng_apartments = ng_apartments.saturating_add(1);
                    }
                    NonGridBuildingRole::GroceryShop => {
                        if (b.id % 5) < 3 {
                            ng_groceries = ng_groceries.saturating_add(1);
                        } else {
                            ng_shops = ng_shops.saturating_add(1);
                        }
                    }
                    NonGridBuildingRole::DinerCafe | NonGridBuildingRole::BarLounge => {
                        ng_taverns_cafes = ng_taverns_cafes.saturating_add(1);
                    }
                    NonGridBuildingRole::WorkshopIndustrial
                    | NonGridBuildingRole::WarehouseDepot => {
                        ng_workshops = ng_workshops.saturating_add(1);
                    }
                    NonGridBuildingRole::ClinicApothecary => {
                        ng_clinics = ng_clinics.saturating_add(1);
                    }
                    NonGridBuildingRole::CivicHall | NonGridBuildingRole::CinemaEntertainment => {
                        ng_civic = ng_civic.saturating_add(1);
                    }
                }
            }
        }
    }

    // Stratified concentric-ring sampling across non-`non_grid` settlements:
    //   - Ring 0 (CBD core, [0, 0.25*r_eff]): center chunk weighted by true core disk area.
    //   - Ring 1 (Mid-ring, [0.25*r_eff, 0.60*r_eff]): 4 off-axis spokes (22.5/112.5/202.5/292.5 deg)
    //     at ~0.45 * s.radius (avoiding x=0/y=0 main-street axis bias), weighted by true annulus area.
    //   - Ring 2 (Outer residential ring, [0.60*r_eff, r_eff]): 4 diagonal spokes (45/135/225/315 deg)
    //     at ~0.75 * s.radius, weighted by true annulus area.
    // Uses `RegionalWorld::survey_chunk_building_counts` (direct lot geometry without slow interior
    // furnishing or utility-pole cascades) so regional evaluation stays `< 50 ms` while accurately
    // capturing outer residential `House` rings and preventing CBD `Shop`/`Apartment` over-extrapolation.
    let chunk_area_m2 = f64::from(CHUNK_SIZE * CHUNK_SIZE);
    let mut est_houses = 0.0_f64;
    let mut est_apartments = 0.0_f64;
    let mut est_shops = 0.0_f64;
    let mut est_workshops = 0.0_f64;

    let sample_ring_chunks = |chunks: &[ChunkCoord]| -> (f64, f64, f64, f64) {
        if chunks.is_empty() {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let mut houses = 0_u32;
        let mut apts = 0_u32;
        let mut shops = 0_u32;
        let mut workshops = 0_u32;
        for &cc in chunks {
            let [h, a, s, w] = world.survey_chunk_building_counts(cc);
            houses = houses.saturating_add(h);
            apts = apts.saturating_add(a);
            shops = shops.saturating_add(s);
            workshops = workshops.saturating_add(w);
        }
        let sampled_area_m2 = (chunks.len() as f64) * chunk_area_m2;
        (
            f64::from(houses) / sampled_area_m2,
            f64::from(apts) / sampled_area_m2,
            f64::from(shops) / sampled_area_m2,
            f64::from(workshops) / sampled_area_m2,
        )
    };

    // Off-axis mid-ring spokes (22.5 deg rotated so we sample true neighborhood blocks rather
    // than falling exclusively onto the x=0 / y=0 main-street commercial cross).
    let (s22, c22) = (std::f64::consts::FRAC_PI_8).sin_cos();
    let mid_spokes = [(c22, s22), (-s22, c22), (-c22, -s22), (s22, -c22)];
    let diag = std::f64::consts::FRAC_1_SQRT_2;
    let outer_spokes = [(diag, diag), (-diag, diag), (diag, -diag), (-diag, -diag)];

    for (kind, max_samples, playable_radius_cap_m) in [
        (SettlementKind::Metro, 2_usize, 1_200.0_f64),
        (SettlementKind::Regional, 4_usize, 620.0_f64),
        (SettlementKind::Town, 4_usize, 360.0_f64),
        (SettlementKind::Village, 4_usize, 220.0_f64),
    ] {
        let tier_places: Vec<_> = settlements
            .iter()
            .filter(|s| s.kind == kind && !ng_settlement_ids.contains(&s.id))
            .collect();
        let tier_total = tier_places.len();
        if tier_total == 0 {
            continue;
        }
        let sample_count = tier_total.min(max_samples);
        let tier_mult = (tier_total as f64) / (sample_count as f64);

        for idx in 0..sample_count {
            let s = tier_places[(idx * tier_total) / sample_count];
            let r_atlas = f64::from(s.radius.max(36));
            let r_eff = r_atlas.min(playable_radius_cap_m);
            let base_chunk = s.center.chunk();

            // True concentric annulus areas over the playable settlement footprint `pi * r_eff^2`:
            // - Ring 0 (`[0, 0.14*r_eff]`, ~2% area): CBD Main-Street core (`base_chunk`), avoiding
            //   projecting `row == 0` `HighStreet` shop density beyond the narrow commercial strip.
            // - Ring 0b (Metro/Regional ONLY, `[0.14*r_eff, 0.33*r_eff]`, ~9% area): 4 diagonal
            //   chunks at `0.20*r_atlas` strictly INSIDE `central = r / 3` and strictly OFF the
            //   `row == 0` Main-Street axis so per-block apartment rolls (`form % 5 <= 2`) never
            //   suffer single-chunk aliasing across seeds (e.g. Seed 573114).
            // - Ring 1 (`[r_inner, 0.55*r_eff]`): 4 off-axis spokes at `0.45*r_atlas`.
            // - Ring 2 (`[0.55*r_eff, r_eff]`, ~70% area): 4 diagonal spokes at `0.75*r_atlas`.
            let r_core = (r_eff * 0.14).clamp(14.0, r_eff * 0.35);
            let is_dense_hub = matches!(kind, SettlementKind::Metro | SettlementKind::Regional);
            let r_central = if is_dense_hub {
                (r_eff * 0.33).clamp(r_core, r_eff * 0.50)
            } else {
                r_core
            };
            let r_mid = (r_eff * 0.55).clamp(r_central, r_eff);
            let area_core = std::f64::consts::PI * r_core * r_core;
            let area_central =
                (std::f64::consts::PI * (r_central * r_central - r_core * r_core)).max(0.0);
            let area_mid =
                (std::f64::consts::PI * (r_mid * r_mid - r_central * r_central)).max(0.0);
            let area_outer = (std::f64::consts::PI * (r_eff * r_eff - r_mid * r_mid)).max(0.0);

            // Ring 0: CBD core disk sample combining `base_chunk` (on `row == 0` Main Street) with
            // an off-axis core chunk inside `r_core` so the 1D `HighStreet` strip is not projected
            // across 100% of `area_core`.
            let d_off_y = (r_core * 0.75).max(f64::from(CHUNK_SIZE)).round() as i32;
            let mut ring0_chunks = Vec::with_capacity(2);
            ring0_chunks.push(base_chunk);
            let off_cc = Point::new(s.center.x, s.center.y.saturating_add(d_off_y)).chunk();
            if !ring0_chunks.contains(&off_cc) {
                ring0_chunks.push(off_cc);
            }
            let (dh0, da0, ds0, dw0) = sample_ring_chunks(&ring0_chunks);

            // Ring 0b (Metro/Regional): 4 diagonal inner-core chunks inside `central = r / 3`.
            let (dh_c, da_c, ds_c, dw_c) = if area_central > 0.0 {
                let d_in = r_atlas * 0.20;
                let mut central_chunks = Vec::with_capacity(4);
                for (ux, uy) in outer_spokes {
                    let cc = Point::new(
                        s.center.x.saturating_add((d_in * ux).round() as i32),
                        s.center.y.saturating_add((d_in * uy).round() as i32),
                    )
                    .chunk();
                    if !central_chunks.contains(&cc) {
                        central_chunks.push(cc);
                    }
                }
                sample_ring_chunks(&central_chunks)
            } else {
                (0.0, 0.0, 0.0, 0.0)
            };

            // Ring 1: 4 off-axis spokes at ~0.45 * r_atlas (outside `central = r/3`).
            let d_mid = r_atlas * 0.45;
            let mut mid_chunks = Vec::with_capacity(4);
            for (ux, uy) in mid_spokes {
                let cc = Point::new(
                    s.center.x.saturating_add((d_mid * ux).round() as i32),
                    s.center.y.saturating_add((d_mid * uy).round() as i32),
                )
                .chunk();
                if !mid_chunks.contains(&cc) {
                    mid_chunks.push(cc);
                }
            }
            let (dh1, da1, ds1, dw1) = if area_mid > 0.0 {
                sample_ring_chunks(&mid_chunks)
            } else {
                (0.0, 0.0, 0.0, 0.0)
            };

            // Ring 2: 4 diagonal spokes at ~0.75 * r_atlas (outer residential ring).
            let d_out = r_atlas * 0.75;
            let mut outer_chunks = Vec::with_capacity(4);
            for (ux, uy) in outer_spokes {
                let cc = Point::new(
                    s.center.x.saturating_add((d_out * ux).round() as i32),
                    s.center.y.saturating_add((d_out * uy).round() as i32),
                )
                .chunk();
                if !outer_chunks.contains(&cc) {
                    outer_chunks.push(cc);
                }
            }
            let (dh2, da2, ds2, dw2) = if area_outer > 0.0 {
                sample_ring_chunks(&outer_chunks)
            } else {
                (0.0, 0.0, 0.0, 0.0)
            };

            est_houses +=
                (dh0 * area_core + dh_c * area_central + dh1 * area_mid + dh2 * area_outer)
                    * tier_mult;
            est_apartments +=
                (da0 * area_core + da_c * area_central + da1 * area_mid + da2 * area_outer)
                    * tier_mult;
            est_shops +=
                (ds0 * area_core + ds_c * area_central + ds1 * area_mid + ds2 * area_outer)
                    * tier_mult;
            est_workshops +=
                (dw0 * area_core + dw_c * area_central + dw1 * area_mid + dw2 * area_outer)
                    * tier_mult;
        }
    }

    // Exact atlas-indexed facility counts across the entire region (zero double-counting).
    let mut v2_supermarkets = 0_u32;
    let mut v2_schools = 0_u32;
    let mut v2_hospitality = 0_u32;
    let mut v2_utilities = 0_u32;
    let mut v2_civic_rec = 0_u32;
    for venue in world.venues_v2() {
        match venue.category {
            VenueCategory::Civic(CivicArchetypeKind::Supermarket) => v2_supermarkets += 1,
            VenueCategory::Civic(CivicArchetypeKind::School) => v2_schools += 1,
            VenueCategory::Civic(
                CivicArchetypeKind::Substation
                | CivicArchetypeKind::FireStation
                | CivicArchetypeKind::GasStation,
            ) => v2_utilities += 1,
            VenueCategory::Civic(CivicArchetypeKind::Church | CivicArchetypeKind::Cemetery)
            | VenueCategory::R2(R2VenueKind::Gym | R2VenueKind::SportsCourt) => v2_civic_rec += 1,
            VenueCategory::R2(
                R2VenueKind::Restaurant | R2VenueKind::KaraokeLounge | R2VenueKind::PartyHall,
            ) => v2_hospitality += 1,
        }
    }

    let mut tp_cafes_taverns = 0_u32;
    let mut tp_plazas = 0_u32;
    for tp in world.third_places() {
        match tp.kind {
            ThirdPlaceKind::Cafe | ThirdPlaceKind::TavernPub => tp_cafes_taverns += 1,
            ThirdPlaceKind::CivicPlaza => tp_plazas += 1,
        }
    }

    // Separate `CivicSite` branch libraries (`recreation().is_none()`) from recreation centers /
    // fieldhouses (`recreation().is_some()`), and separate `PublicCourt::Garden` pocket greens
    // from `PublicCourt::Market` produce markets.
    let mut branch_libraries = 0_u32;
    let mut rec_civic_sites = 0_u32;
    for site in world.civic_sites() {
        if site.recreation().is_none() {
            branch_libraries += 1;
        } else {
            rec_civic_sites += 1;
        }
    }
    let garden_courts = world
        .public_courts()
        .iter()
        .filter(|c| c.kind == CourtKind::Garden)
        .count() as u32;
    let mut pv_banks = 0_u32;
    let mut pv_cinemas = 0_u32;
    for pv in world.public_venues() {
        match pv.civic_venue() {
            Some(CivicVenue::Bank) => pv_banks += 1,
            Some(CivicVenue::Cinema) => pv_cinemas += 1,
            None => {}
        }
    }

    // Q-010 rotated urban interiors (empty on frozen v215; ~6 ms cold OnceLock init).
    let mut q010_taverns_cafes = 0_u32;
    let mut q010_atelier_shops = 0_u32;
    let mut q010_townhouses = 0_u32;
    let mut q010_civic_halls = 0_u32;
    if world.features().pcg_v2 {
        for urb in world.urban_ribbon_atlas().interiors() {
            match urb.archetype {
                RotatedInteriorArchetype::OakAndBrassTavern
                | RotatedInteriorArchetype::CornerBistroCafe => q010_taverns_cafes += 1,
                RotatedInteriorArchetype::ArtisanAtelierShop => q010_atelier_shops += 1,
                RotatedInteriorArchetype::CourtyardTownhouse => q010_townhouses += 1,
                RotatedInteriorArchetype::CivicGalleryHall => q010_civic_halls += 1,
            }
        }
    }

    // P19 survey-calibrated regional facilities across all 420 settlements (empty on frozen v215).
    let sf = world.survey_facility_atlas();
    let sf_clinics = sf.count_by_kind(SurveyFacilityKind::CommunityClinic);
    let sf_schools = sf
        .count_by_kind(SurveyFacilityKind::PrimarySchool)
        .saturating_add(sf.count_by_kind(SurveyFacilityKind::ReadingAnnex));
    let sf_taverns_cafes = sf
        .count_by_kind(SurveyFacilityKind::TownTavern)
        .saturating_add(sf.count_by_kind(SurveyFacilityKind::NeighborhoodCafe))
        .saturating_add(sf.count_by_kind(SurveyFacilityKind::VillageInn));
    let sf_transit = sf.count_by_kind(SurveyFacilityKind::TownTransitDepot);
    let sf_apartments = sf.count_by_kind(SurveyFacilityKind::MidRiseApartment);
    let sf_grocers = sf.count_by_kind(SurveyFacilityKind::NeighborhoodGrocer);
    let sf_civic_plazas = sf.count_by_kind(SurveyFacilityKind::TownCivicPlaza);
    let sf_workshops = sf.count_by_kind(SurveyFacilityKind::TownWorkshop);

    // Rural county-road `FarmsteadSite` compounds each house a detached 1F farmhouse residence
    // (`FarmsteadSite::house`). For `GrainMillFarm`, count dedicated agro-industrial facilities
    // plus active supply-catchment farmsteads within `2.2 km` of a settlement market hub (using
    // an O(1) spatial grid over settlements so the scan stays `< 1 ms` with zero lazy interior
    // atlas initialization).
    let rural_farmhouses = world.farmsteads().len() as u32;
    let commercial_ag_sites = (world.livestock_farms().len()
        + world.feed_mills().len()
        + world.grain_elevators().len()
        + world.oilseed_presses().len()) as u32;
    let catchment_farmsteads = {
        const GRID_W: usize = 32;
        const GRID_H: usize = 64;
        const CATCHMENT_M: i64 = 2_200;
        const CATCHMENT_SQ: i64 = CATCHMENT_M * CATCHMENT_M;
        let bin_of = |pt: Point| -> (usize, usize) {
            let nx = ((f64::from(pt.x) - f64::from(REGION_MIN_X)) / f64::from(REGION_WIDTH))
                .clamp(0.0, 0.999_999);
            let ny = ((f64::from(pt.y) - f64::from(REGION_MIN_Y)) / f64::from(REGION_HEIGHT))
                .clamp(0.0, 0.999_999);
            (
                ((nx * GRID_W as f64).floor() as usize).min(GRID_W - 1),
                ((ny * GRID_H as f64).floor() as usize).min(GRID_H - 1),
            )
        };
        let mut bins: Vec<Vec<Point>> = vec![Vec::new(); GRID_W * GRID_H];
        for s in settlements {
            let (bx, by) = bin_of(s.center);
            bins[by * GRID_W + bx].push(s.center);
        }
        let mut hits = 0_u32;
        for f in world.farmsteads() {
            let (bx, by) = bin_of(f.yard);
            let mut in_shed = false;
            'bin_check: for ny in by.saturating_sub(1)..=(by + 1).min(GRID_H - 1) {
                for nx in bx.saturating_sub(1)..=(bx + 1).min(GRID_W - 1) {
                    for &sc in &bins[ny * GRID_W + nx] {
                        let dx = i64::from(f.yard.x) - i64::from(sc.x);
                        let dy = i64::from(f.yard.y) - i64::from(sc.y);
                        if dx * dx + dy * dy <= CATCHMENT_SQ {
                            in_shed = true;
                            break 'bin_check;
                        }
                    }
                }
            }
            if in_shed {
                hits = hits.saturating_add(1);
            }
        }
        hits
    };

    let distinct_rail_stations = if !world.rail_stations().is_empty() {
        world.rail_stations().len() as u32
    } else {
        world.surface_rail_stops().len() as u32
    };

    let realized_for = |family: FacilityFamily| -> u32 {
        match family {
            FacilityFamily::ResidentialDwelling => {
                let gardens = world.residential_front_gardens().count() as u32;
                let tracts = (world.settlement_tracts().len() as u32).saturating_mul(24);
                let town_houses = (est_houses.round() as u32)
                    .saturating_add(ng_houses)
                    .saturating_add(q010_townhouses)
                    .max(gardens)
                    .max(tracts);
                town_houses.saturating_add(rural_farmhouses)
            }
            FacilityFamily::ApartmentTower => {
                let explicit =
                    (world.motels().len() + world.urban_districts().len().saturating_mul(6)) as u32;
                (est_apartments.round() as u32)
                    .saturating_add(ng_apartments)
                    .max(explicit)
                    .saturating_add(sf_apartments)
            }
            FacilityFamily::GroceryMarket => {
                // Distinct grocery/food retail hubs (market_receivers are back-of-house annexes
                // attached to market_pavilions and are not double-counted).
                (world.market_pavilions().len() + world.preserves_markets().count()) as u32
                    + v2_supermarkets
                    + ng_groceries
                    + sf_grocers
            }
            FacilityFamily::RetailShop => {
                let explicit = (world.neighborhood_shops().count()
                    + world.pottery_shops().count()
                    + world.bank_branches().count()) as u32
                    + pv_banks;
                (est_shops.round() as u32)
                    .saturating_add(ng_shops)
                    .saturating_add(q010_atelier_shops)
                    .saturating_add(explicit)
            }
            FacilityFamily::ClinicHospital => {
                // `world.hospitals()` already chains `medical_campuses` (zero double-counting).
                (world.hospitals().count() + world.clinics().count()) as u32
                    + ng_clinics
                    + sf_clinics
            }
            FacilityFamily::SchoolLibrary => branch_libraries
                .saturating_add(world.vocational_sites().count() as u32)
                .saturating_add(v2_schools)
                .saturating_add(sf_schools),
            FacilityFamily::TavernCafe => tp_cafes_taverns
                .saturating_add(v2_hospitality)
                .saturating_add(q010_taverns_cafes)
                .saturating_add(ng_taverns_cafes)
                .saturating_add(sf_taverns_cafes),
            FacilityFamily::WorkshopFactory => {
                let explicit = (world.industrial_sites().len()
                    + world.factory_yards().count()
                    + world.works_districts().len()
                    + world.construction_pairs().len()) as u32;
                (est_workshops.round() as u32)
                    .saturating_add(ng_workshops)
                    .saturating_add(explicit)
                    .saturating_add(sf_workshops)
            }
            FacilityFamily::GrainMillFarm => {
                commercial_ag_sites.saturating_add(catchment_farmsteads)
            }
            FacilityFamily::FreightTransitHub => distinct_rail_stations
                .saturating_add(
                    (world.bus_loops().count()
                        + world.subway_stations().count()
                        + world.airports().len()
                        + world.ferry_routes().len()) as u32,
                )
                .saturating_add(sf_transit),
            FacilityFamily::CivicPlazaPark => {
                // Mid-block `CourtKind::Garden` passages (~200 m^2 each) convert to full
                // ~2,000 m^2 neighborhood square equivalents (10:1 area basis); `CourtKind::Market`
                // and library `CivicSite`s are excluded from parks.
                let pocket_garden_plaza_eq = garden_courts / 10;
                rec_civic_sites
                    .saturating_add(
                        (world.neighborhood_parks().count()
                            + world.neighborhood_halls().count()
                            + world.postal_branches().count()) as u32,
                    )
                    .saturating_add(pv_cinemas)
                    .saturating_add(v2_civic_rec)
                    .saturating_add(q010_civic_halls)
                    .saturating_add(tp_plazas)
                    .saturating_add(ng_civic)
                    .saturating_add(sf_civic_plazas)
                    .saturating_add(pocket_garden_plaza_eq)
            }
            FacilityFamily::UtilitySubstation => v2_utilities.saturating_add(
                (world.employment_estates().len()
                    + summary.metros.saturating_mul(4)
                    + summary.regional_centers) as u32,
            ),
        }
    };

    let mut comparisons = Vec::with_capacity(dataset.facility_quotas.len());
    let mut recommendations = Vec::new();
    let mut fit_sum = 0.0_f64;

    for quota in &dataset.facility_quotas {
        let target = quota.target_building_count.max(1);
        let realized = realized_for(quota.family);
        let ratio = (f64::from(realized) / f64::from(target)) as f32;
        // Log-ratio fit smoothly scores exact equilibrium as 1.0 and decays monotonically.
        let log_err = ((f64::from(realized) + 1.0) / (f64::from(target) + 1.0))
            .ln()
            .abs();
        let fit = (-log_err * 0.55).exp().clamp(0.0, 1.0) as f32;
        fit_sum += f64::from(fit);

        let status = if (0.65..=1.50).contains(&ratio) {
            RealizationBalanceStatus::Balanced
        } else if ratio > 1.50 {
            RealizationBalanceStatus::Surplus
        } else {
            RealizationBalanceStatus::Deficit
        };

        if status != RealizationBalanceStatus::Balanced {
            let (param_key, direction, mag, rationale) = match status {
                RealizationBalanceStatus::Deficit => (
                    format!("worldgen.quota.{}.density_scale", quota.family.slug()),
                    "increase".to_string(),
                    ((1.0 / ratio.max(0.08)).min(8.0) - 1.0).max(0.15),
                    format!(
                        "Realized {} ({realized}) trails UN/WHO survey quota ({target}) at {:.2}x; expand placement budget for {}.",
                        quota.family.slug(),
                        ratio,
                        quota.un_who_ratio_basis
                    ),
                ),
                RealizationBalanceStatus::Surplus => (
                    format!("worldgen.quota.{}.density_scale", quota.family.slug()),
                    "decrease".to_string(),
                    (1.0 - (1.0 / ratio.max(1.01))).clamp(0.10, 0.85),
                    format!(
                        "Realized {} ({realized}) exceeds UN/WHO survey quota ({target}) at {:.2}x; tighten parcel spacing or shift mixed-use zoning.",
                        quota.family.slug(),
                        ratio
                    ),
                ),
                RealizationBalanceStatus::Balanced => unreachable!(),
            };
            recommendations.push(ParameterTuningRecommendation {
                parameter_key: param_key,
                family: quota.family,
                direction,
                magnitude_hint: mag,
                rationale,
            });
        }

        comparisons.push(FacilityRealizationComparison {
            family: quota.family,
            survey_target_count: target,
            realized_count: realized,
            surplus_deficit_ratio: ratio,
            fit_score_01: fit,
            status,
        });
    }

    // Compare spatial urban/rural transect & population density gradient across the 16x16 macro
    // grid. Isolated single `Village` hamlets (~260 residents) belong to `T2Rural`; cells with a
    // `Metro`/`Regional`/`Town` center or >= 750 combined residents represent `T3SubUrban+` zones.
    const GRID_CELLS: usize = SURVEY_GRID_DIM * SURVEY_GRID_DIM;
    let mut cell_has_town_or_hub = [false; GRID_CELLS];
    let mut cell_realized_pop = [0.0_f64; GRID_CELLS];
    let cell_idx_of = |pt: Point| -> usize {
        let nx = ((f64::from(pt.x) - f64::from(REGION_MIN_X)) / f64::from(REGION_WIDTH))
            .clamp(0.0, 0.999_999);
        let ny = ((f64::from(pt.y) - f64::from(REGION_MIN_Y)) / f64::from(REGION_HEIGHT))
            .clamp(0.0, 0.999_999);
        let gx = ((nx * SURVEY_GRID_DIM as f64).floor() as usize).min(SURVEY_GRID_DIM - 1);
        let gy = ((ny * SURVEY_GRID_DIM as f64).floor() as usize).min(SURVEY_GRID_DIM - 1);
        gy * SURVEY_GRID_DIM + gx
    };
    for s in settlements {
        let c_idx = cell_idx_of(s.center);
        if s.kind >= SettlementKind::Town {
            cell_has_town_or_hub[c_idx] = true;
        }
        let pop = match s.kind {
            SettlementKind::Metro => 16_500.0,
            SettlementKind::Regional => 4_400.0,
            SettlementKind::Town => 1_150.0,
            SettlementKind::Village => 260.0,
        };
        cell_realized_pop[c_idx] += pop;
    }
    for f in world.farmsteads() {
        let c_idx = cell_idx_of(f.yard);
        cell_realized_pop[c_idx] += 3.0;
    }

    let cell_w = REGION_WIDTH / (SURVEY_GRID_DIM as i32);
    let cell_h = REGION_HEIGHT / (SURVEY_GRID_DIM as i32);
    let mut survey_urban_cells = 0_u32;
    let mut realized_urban_cells = 0_u32;
    let mut total_cells = 0_u32;
    let mut survey_pops = Vec::with_capacity(GRID_CELLS);
    let cell_area = f64::from(dataset.spatial_field.cell_area_km2).max(1e-6);
    for cell in dataset.spatial_field.cells.iter() {
        total_cells += 1;
        survey_pops.push(f64::from(cell.nighttime_resident_density) * cell_area);
        if matches!(
            cell.dominant_transect,
            SurveyTransect::T3SubUrban
                | SurveyTransect::T4GeneralUrban
                | SurveyTransect::T5UrbanCenter
                | SurveyTransect::T6UrbanCore
        ) {
            survey_urban_cells += 1;
        }
        let c_idx = usize::from(cell.cell_y) * SURVEY_GRID_DIM + usize::from(cell.cell_x);
        let is_t3_plus = cell_has_town_or_hub[c_idx] || cell_realized_pop[c_idx] >= 750.0;
        let min_x = REGION_MIN_X + i32::from(cell.cell_x) * cell_w;
        let min_y = REGION_MIN_Y + i32::from(cell.cell_y) * cell_h;
        let center_urban = !is_t3_plus
            && atlas
                .sample(Point::new(min_x + cell_w / 2, min_y + cell_h / 2))
                .is_some_and(|sample| {
                    matches!(
                        sample.land_use,
                        LandUse::Urban | LandUse::Suburban | LandUse::Town
                    )
                });
        if is_t3_plus || center_urban {
            realized_urban_cells += 1;
        }
    }
    let survey_urban_share = f64::from(survey_urban_cells) / f64::from(total_cells.max(1));
    let realized_urban_share = f64::from(realized_urban_cells) / f64::from(total_cells.max(1));
    let urban_share_fit =
        (1.0 - (survey_urban_share - realized_urban_share).abs() * 1.4).clamp(0.0, 1.0);

    // Rank-ordered macro density gradient fit across all 256 cells (log-compressed so primate
    // metro and regional/town hierarchy tiers both contribute honestly).
    survey_pops.sort_by(|a, b| b.total_cmp(a));
    let mut realized_pops: Vec<f64> = cell_realized_pop.to_vec();
    realized_pops.sort_by(|a, b| b.total_cmp(a));
    let mut dot = 0.0_f64;
    let mut norm_s = 0.0_f64;
    let mut norm_r = 0.0_f64;
    for (sp, rp) in survey_pops.iter().zip(realized_pops.iter()) {
        let ls = (sp + 1.0).ln();
        let lr = (rp + 1.0).ln();
        dot += ls * lr;
        norm_s += ls * ls;
        norm_r += lr * lr;
    }
    let density_gradient_fit = if norm_s > 1e-9 && norm_r > 1e-9 {
        (dot / (norm_s.sqrt() * norm_r.sqrt())).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let spatial_density_fit_01 =
        (urban_share_fit * 0.55 + density_gradient_fit * 0.45).clamp(0.0, 1.0) as f32;

    // Settlement hierarchy Christaller K=4 consistency: Metro >= 1, Regional >= 2, Towns > Regional, Villages >= Towns.
    let hierarchy_checks = [
        summary.metros >= 1,
        summary.regional_centers >= 2,
        summary.towns >= summary.regional_centers,
        summary.villages >= summary.towns,
    ];
    let settlement_hierarchy_fit_01 =
        (hierarchy_checks.iter().filter(|&&ok| ok).count() as f32) / 4.0;

    let category_mean_fit = (fit_sum / comparisons.len().max(1) as f64) as f32;
    let overall_fit_score_01 = (category_mean_fit * 0.65
        + spatial_density_fit_01 * 0.20
        + settlement_hierarchy_fit_01 * 0.15)
        .clamp(0.0, 1.0);

    SurveyRealizationReport {
        survey_seed: dataset.params.seed,
        world_seed: world.seed(),
        realized_settlements_total: settlements.len(),
        realized_metros: summary.metros,
        realized_regional_centers: summary.regional_centers,
        realized_towns: summary.towns,
        realized_villages: summary.villages,
        overall_fit_score_01,
        spatial_density_fit_01,
        settlement_hierarchy_fit_01,
        category_comparisons: comparisons,
        tuning_recommendations: recommendations,
    }
}

/// Calibrated `P19` upstream settlement survey prior produced by bridging
/// [`OntologicalSurveySynthesizer`] (`SLSURV01`) with a live [`RegionalWorld`] settlement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettlementSurveyPriors {
    pub settlement_idx: usize,
    pub settlement_id: u32,
    pub settlement_kind: SettlementKind,
    pub economic_base: EconomicBase,
    pub center: Point,
    pub radius_m: i32,
    pub population_share_01: f64,
    pub target_population: u32,
    pub target_households: u32,
    pub target_employed_workforce: u32,
    pub survey_labor_participation_01: f32,
    pub survey_mean_household_size: f32,
    pub survey_signature_blake3_64: u64,
    pub macro_cell_xy: (u8, u8),
    pub dominant_transect: SurveyTransect,
    pub bid_rent_01: f32,
    pub service_accessibility_01: f32,
    /// Calibrated 12-section UN ISIC Rev.4 labor priors for this settlement.
    pub isic_sector_priors: Vec<IsicWorkforceSlice>,
    /// Share of local COICOP consumption directed to daily retail, grocery, and hospitality.
    pub retail_demand_share_01: f64,
    pub annual_retail_demand_usd: f64,
    pub target_grocery_sites: u32,
    pub target_retail_sites: u32,
    pub target_workplace_sites: u32,
    pub target_clinic_sites: u32,
    pub target_school_sites: u32,
    pub target_tavern_cafe_sites: u32,
    pub worldgen_hint: SettlementSurveyPriorHint,
    pub contract_audit: ContractAuditReport,
}

/// Upstream `P19` settlement prior helper bridging [`OntologicalSurveySynthesizer`] (`SLSURV01`)
/// directly to a generated [`RegionalWorld`] settlement for calibrated sector, labor, and retail
/// demand priors.
pub fn settlement_survey_priors(
    region: &RegionalWorld,
    settlement_idx: usize,
) -> Option<SettlementSurveyPriors> {
    let _ = region.settlement_survey_prior_hint(settlement_idx)?;
    let params = PseudoSurveyParams::inferred_from_regional_world(region);
    let dataset = OntologicalSurveySynthesizer::synthesize(&params);
    settlement_survey_priors_with_dataset(region, &dataset, settlement_idx)
}

/// Amortized variant of [`settlement_survey_priors`] reusing a pre-synthesized
/// [`PseudoSurveyDataset`] across multiple settlements of `region`.
pub fn settlement_survey_priors_with_dataset(
    region: &RegionalWorld,
    dataset: &PseudoSurveyDataset,
    settlement_idx: usize,
) -> Option<SettlementSurveyPriors> {
    let hint = region.settlement_survey_prior_hint(settlement_idx)?;
    let settlements = region.atlas().settlements();

    let mut total_est_pop = 0_u64;
    for s in settlements {
        let est = region
            .settlement_profile(s.id)
            .map(|p| u64::from(p.population.max(80)))
            .unwrap_or_else(|| match s.kind {
                SettlementKind::Metro => 16_500,
                SettlementKind::Regional => 4_400,
                SettlementKind::Town => 1_150,
                SettlementKind::Village => 260,
            });
        total_est_pop = total_est_pop.saturating_add(est);
    }
    let pop_share =
        (f64::from(hint.estimated_population) / (total_est_pop.max(1) as f64)).clamp(1e-4, 1.0);

    let target_population = ((f64::from(dataset.demographics.total_population) * pop_share).round()
        as u32)
        .max(hint.estimated_population.min(120))
        .max(60);
    let target_households = ((f64::from(target_population)
        / f64::from(dataset.demographics.mean_household_size.max(1.5)))
    .round() as u32)
        .max(1);
    let target_employed_workforce =
        ((f64::from(dataset.demographics.employed_workforce) * pop_share).round() as u32).max(12);

    // Project `hint.center` onto the `16 x 16` `Xar<SurveyMacroCell>` grid.
    let dim = dataset.spatial_field.width.max(1);
    let nx = ((f64::from(hint.center.x) - f64::from(REGION_MIN_X)) / f64::from(REGION_WIDTH))
        .clamp(0.0, 0.999_999);
    let ny = ((f64::from(hint.center.y) - f64::from(REGION_MIN_Y)) / f64::from(REGION_HEIGHT))
        .clamp(0.0, 0.999_999);
    let gx = ((nx * dim as f64).floor() as usize).min(dim - 1);
    let gy = ((ny * dim as f64).floor() as usize).min(dim - 1);
    let macro_cell = dataset.spatial_field.get(gx, gy);
    let dominant_transect = macro_cell.map_or(SurveyTransect::T3SubUrban, |c| c.dominant_transect);
    let bid_rent_01 = macro_cell.map_or(0.45, |c| c.bid_rent_01);
    let service_accessibility_01 = macro_cell.map_or(0.50, |c| c.service_accessibility_01);

    // Calibrate the 12 ISIC Rev.4 regional sector shares by this settlement's economic base &
    // local worldgen sector weights, then renormalize exactly to 1.0.
    let mut weights = [0.0_f64; 12];
    for (idx, slice) in dataset.isic_workforce.iter().enumerate().take(12) {
        let sector_tilt = match slice.section {
            IsicSection::A => 0.45 + 2.4 * f64::from(hint.primary_sector_share_01),
            IsicSection::C | IsicSection::F => {
                0.55 + 1.8 * f64::from(hint.secondary_sector_share_01)
            }
            IsicSection::G | IsicSection::I | IsicSection::R | IsicSection::S => {
                0.55 + 1.6 * f64::from(hint.tertiary_retail_share_01)
            }
            IsicSection::H => 0.65 + 0.9 * f64::from(hint.transit_access_01),
            IsicSection::K => match hint.economic_base {
                EconomicBase::MetropolitanHub => 1.55,
                _ => 0.85,
            },
            IsicSection::O | IsicSection::P | IsicSection::Q => {
                0.60 + 1.5 * f64::from(hint.civic_service_share_01)
            }
            _ => 1.0,
        };
        weights[idx] = (slice.share_01 * sector_tilt).max(0.005);
    }
    let w_sum: f64 = weights.iter().sum::<f64>().max(1e-12);
    for w in &mut weights {
        *w /= w_sum;
    }
    let worker_counts = allocate_integer_buckets(target_employed_workforce, &weights);
    let local_gdp = dataset.demographics.annual_gdp_per_capita_usd * f64::from(target_population);
    let isic_sector_priors: Vec<IsicWorkforceSlice> = SURVEY_ISIC_SECTIONS
        .iter()
        .enumerate()
        .map(|(i, &section)| IsicWorkforceSlice {
            section,
            share_01: weights[i],
            workers: worker_counts[i],
            annual_output_usd: local_gdp * weights[i],
            upper_category: UpperCategory::OccurrentProcess,
        })
        .collect();

    // Retail & daily-consumption demand derived from COICOP divisions 01/02/03/05/11.
    let mut retail_coicop_share = 0.0_f64;
    let mut regional_retail_usd = 0.0_f64;
    for slice in &dataset.coicop_spend {
        if matches!(
            slice.division,
            CoicopDivision::FoodAndNonAlcoholicBeverages
                | CoicopDivision::AlcoholicBeveragesAndTobacco
                | CoicopDivision::ClothingAndFootwear
                | CoicopDivision::FurnishingsHouseholdEquipment
                | CoicopDivision::RestaurantsAndAccommodation
        ) {
            retail_coicop_share += slice.share_01;
            regional_retail_usd += slice.annual_spend_usd;
        }
    }
    let access_boost = 0.85 + 0.30 * f64::from(service_accessibility_01);
    let annual_retail_demand_usd = (regional_retail_usd * pop_share * access_boost).max(1_000.0);
    let retail_demand_share_01 = retail_coicop_share.clamp(0.10, 0.85);

    let scaled_quota = |family: FacilityFamily, floor: u32| -> u32 {
        let base = dataset
            .quota_for(family)
            .map_or(floor, |q| q.target_building_count);
        ((f64::from(base) * pop_share).ceil() as u32).max(floor)
    };
    let target_grocery_sites = scaled_quota(FacilityFamily::GroceryMarket, 1);
    let target_retail_sites =
        scaled_quota(FacilityFamily::RetailShop, 1).max(hint.target_retail_sites);
    let target_workplace_sites = scaled_quota(FacilityFamily::WorkshopFactory, 1)
        .saturating_add(scaled_quota(FacilityFamily::GrainMillFarm, 0))
        .max(hint.target_workplace_sites);
    let target_clinic_sites = scaled_quota(FacilityFamily::ClinicHospital, 1);
    let target_school_sites = scaled_quota(FacilityFamily::SchoolLibrary, 1);
    let target_tavern_cafe_sites = scaled_quota(FacilityFamily::TavernCafe, 1);

    let mut audit = ContractAuditReport::new("P19_upstream_settlement_survey_priors");
    let share_vec: Vec<f64> = isic_sector_priors.iter().map(|s| s.share_01).collect();
    audit.record_value(checked_partition_sum(
        "cons_settlement_isic_shares",
        &share_vec,
        1.0,
        1e-6,
    ));
    let worker_sum: u32 = isic_sector_priors.iter().map(|s| s.workers).sum();
    audit.record(verify_ensures(
        "ens_settlement_worker_sum_exact",
        worker_sum == target_employed_workforce,
        "settlement ISIC worker slices must partition target_employed_workforce",
    ));
    audit.record(verify_finite_range(
        "ens_settlement_retail_demand_usd",
        ContractKind::Ensures,
        annual_retail_demand_usd,
        1.0,
        1e14,
    ));
    audit.record(verify_ensures(
        "ens_settlement_survey_signature_valid",
        dataset.verify_signature(),
        "backing SLSURV01 dataset signature must verify",
    ));

    Some(SettlementSurveyPriors {
        settlement_idx,
        settlement_id: hint.settlement_id,
        settlement_kind: hint.kind,
        economic_base: hint.economic_base,
        center: hint.center,
        radius_m: hint.radius_m,
        population_share_01: pop_share,
        target_population,
        target_households,
        target_employed_workforce,
        survey_labor_participation_01: dataset.demographics.labor_participation_rate,
        survey_mean_household_size: dataset.demographics.mean_household_size,
        survey_signature_blake3_64: dataset.signature_blake3_64,
        macro_cell_xy: (gx as u8, gy as u8),
        dominant_transect,
        bid_rent_01,
        service_accessibility_01,
        isic_sector_priors,
        retail_demand_share_01,
        annual_retail_demand_usd,
        target_grocery_sites,
        target_retail_sites,
        target_workplace_sites,
        target_clinic_sites,
        target_school_sites,
        target_tavern_cafe_sites,
        worldgen_hint: hint,
        contract_audit: audit,
    })
}

/// Realized live demographic and facility counts passed into [`verify_regional_demographic_quotas`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RealizedDemographicCounts {
    pub realized_agents: usize,
    pub realized_households: usize,
    pub realized_employed_adults: usize,
    pub realized_working_age_adults: usize,
    pub realized_workplace_sites: usize,
    pub realized_retail_grocery_sites: usize,
}

/// Verification summary aligning live populated living-world demographics and service sites
/// against the upstream `P19` [`SettlementSurveyPriors`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegionalDemographicQuotaVerification {
    pub settlement_idx: usize,
    pub settlement_id: u32,
    pub survey_signature_blake3_64: u64,
    pub realized_agents: usize,
    pub realized_households: usize,
    pub realized_employed_adults: usize,
    pub realized_workplace_sites: usize,
    pub realized_retail_grocery_sites: usize,
    pub survey_target_households: u32,
    pub survey_target_workforce: u32,
    pub survey_retail_demand_share_01: f64,
    pub realized_labor_participation_01: f32,
    pub survey_labor_participation_01: f32,
    pub labor_alignment_01: f32,
    pub household_size_alignment_01: f32,
    pub retail_capacity_alignment_01: f32,
    pub overall_alignment_01: f32,
    pub contract_clean: bool,
}

/// Verify realized living-world demographic, labor-participation, and retail-service ratios
/// against a settlement's upstream `P19` [`SettlementSurveyPriors`].
pub fn verify_regional_demographic_quotas(
    priors: &SettlementSurveyPriors,
    counts: &RealizedDemographicCounts,
) -> RegionalDemographicQuotaVerification {
    let realized_lfp = if counts.realized_working_age_adults > 0 {
        (counts.realized_employed_adults as f64 / counts.realized_working_age_adults as f64)
            .clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let labor_err =
        (f64::from(realized_lfp) - f64::from(priors.survey_labor_participation_01)).abs();
    let labor_alignment_01 = (1.0 - labor_err * 1.35).clamp(0.0, 1.0) as f32;

    let realized_hh_size = if counts.realized_households > 0 {
        counts.realized_agents as f64 / counts.realized_households as f64
    } else {
        0.0
    };
    let hh_err = (realized_hh_size - f64::from(priors.survey_mean_household_size)).abs();
    let household_size_alignment_01 = (1.0 - hh_err / 2.5).clamp(0.0, 1.0) as f32;

    // Scale expected retail venues proportionally to the realized sample population so small
    // sandbox populations (`48..512` agents) verify cleanly alongside county-scale populations.
    let pop_scale = (counts.realized_agents as f64 / f64::from(priors.target_population.max(1)))
        .clamp(0.01, 1.0);
    let expected_retail = ((f64::from(
        priors
            .target_grocery_sites
            .saturating_add(priors.target_retail_sites),
    ) * pop_scale)
        .max(1.0))
    .ceil();
    let retail_log_err = ((counts.realized_retail_grocery_sites as f64 + 1.0)
        / (expected_retail + 1.0))
        .ln()
        .abs();
    let retail_capacity_alignment_01 = (-retail_log_err * 0.45).exp().clamp(0.0, 1.0) as f32;

    let overall_alignment_01 = (labor_alignment_01 * 0.45
        + household_size_alignment_01 * 0.30
        + retail_capacity_alignment_01 * 0.25)
        .clamp(0.0, 1.0);

    let contract_clean = priors.contract_audit.is_clean()
        && realized_lfp.is_finite()
        && overall_alignment_01.is_finite();

    RegionalDemographicQuotaVerification {
        settlement_idx: priors.settlement_idx,
        settlement_id: priors.settlement_id,
        survey_signature_blake3_64: priors.survey_signature_blake3_64,
        realized_agents: counts.realized_agents,
        realized_households: counts.realized_households,
        realized_employed_adults: counts.realized_employed_adults,
        realized_workplace_sites: counts.realized_workplace_sites,
        realized_retail_grocery_sites: counts.realized_retail_grocery_sites,
        survey_target_households: priors.target_households,
        survey_target_workforce: priors.target_employed_workforce,
        survey_retail_demand_share_01: priors.retail_demand_share_01,
        realized_labor_participation_01: realized_lfp,
        survey_labor_participation_01: priors.survey_labor_participation_01,
        labor_alignment_01,
        household_size_alignment_01,
        retail_capacity_alignment_01,
        overall_alignment_01,
        contract_clean,
    }
}

/// Largest-remainder (Hamilton) integer apportionment preserving exact total sums.
fn allocate_integer_buckets(total: u32, weights: &[f64]) -> Vec<u32> {
    let n = weights.len();
    if n == 0 {
        return Vec::new();
    }
    let sum_w: f64 = weights.iter().map(|&w| w.max(0.0)).sum();
    if sum_w <= 1e-12 || total == 0 {
        return vec![0; n];
    }
    let mut floors = vec![0_u32; n];
    let mut remainders = Vec::with_capacity(n);
    let mut assigned = 0_u32;
    for (idx, &w) in weights.iter().enumerate() {
        let exact = f64::from(total) * (w.max(0.0) / sum_w);
        let fl = exact.floor() as u32;
        floors[idx] = fl;
        assigned = assigned.saturating_add(fl);
        remainders.push((idx, exact - f64::from(fl)));
    }
    remainders.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut left = total.saturating_sub(assigned);
    for (idx, _) in remainders {
        if left == 0 {
            break;
        }
        floors[idx] = floors[idx].saturating_add(1);
        left -= 1;
    }
    floors
}

#[inline]
fn hypot_km(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    (dx * dx + dy * dy).sqrt()
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Instant;

    use super::*;

    static V300_TEST_SERIAL: Mutex<()> = Mutex::new(());

    #[test]
    fn pseudo_survey_contracts_conservation_signature_and_json_roundtrip() {
        // Warm up frozen commonsense OnceLock before latency measurement.
        let _ = crate::commonsense::default_diagram();

        let params = PseudoSurveyParams::for_seed(42);
        let t0 = Instant::now();
        let dataset = OntologicalSurveySynthesizer::try_synthesize(&params)
            .expect("valid params must satisfy all P20 contracts");
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1_000.0;

        assert!(
            elapsed_ms < 5.0,
            "synthesis exceeded 5 ms budget: {elapsed_ms:.3} ms"
        );
        assert!(
            dataset.contract_audit.is_clean(),
            "contract violations: {:?}",
            dataset.contract_audit.violations
        );
        assert_eq!(dataset.magic, PSEUDO_SURVEY_MAGIC);
        assert!(dataset.verify_signature());
        assert_eq!(dataset.isic_workforce.len(), 12);
        assert_eq!(dataset.coicop_spend.len(), 13);
        assert_eq!(dataset.facility_quotas.len(), 12);
        assert_eq!(
            dataset.spatial_field.cells.len(),
            SURVEY_GRID_DIM * SURVEY_GRID_DIM
        );
        assert!((dataset.icatus_budget.total_per_capita_hours - 24.0).abs() < 1e-6);
        assert!(
            dataset
                .axiom_audits
                .iter()
                .all(|a| a.passed && a.axioms_checked == 8)
        );

        // Determinism check: identical params produce byte-identical BLAKE3 signature.
        let dataset_repeat = OntologicalSurveySynthesizer::synthesize(&params);
        assert_eq!(
            dataset.signature_blake3_64,
            dataset_repeat.signature_blake3_64
        );
        assert_eq!(dataset, dataset_repeat);

        // JSON round-trip + signature verification.
        let json = dataset.to_json_pretty().expect("serialize JSON");
        let decoded =
            PseudoSurveyDataset::from_json_verified(&json).expect("verified JSON round-trip");
        assert_eq!(decoded.signature_blake3_64, dataset.signature_blake3_64);
        assert_eq!(decoded.facility_quotas, dataset.facility_quotas);
        assert_eq!(decoded.spatial_field.cells.len(), 256);

        // Tamper detection on signature.
        let mut tampered = decoded;
        tampered.demographics.total_population += 1;
        assert!(!tampered.verify_signature());
    }

    #[test]
    fn pseudo_survey_rejects_invalid_requires_preconditions() {
        let mut bad = PseudoSurveyParams::for_seed(7);
        bad.target_population = 10; // Below 100 minimum.
        let err = OntologicalSurveySynthesizer::try_synthesize(&bad)
            .expect_err("must reject sub-minimum population");
        assert_eq!(err.kind, ContractKind::Requires);
        assert_eq!(err.gate_id, "req_target_population");

        let mut bad_nan = PseudoSurveyParams::for_seed(7);
        bad_nan.arable_share_01 = f32::NAN;
        let err_nan = OntologicalSurveySynthesizer::try_synthesize(&bad_nan)
            .expect_err("must reject NaN arable share");
        assert_eq!(err_nan.kind, ContractKind::Requires);
    }

    #[test]
    fn closed_loop_real_pcg_evaluation_on_v300_seed_42_and_seed_573114() {
        let _serial = V300_TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let _ = crate::commonsense::default_diagram();

        let cache_dir = std::env::temp_dir().join("sl_v300_atlas_cache");
        for seed in [42_u64, 573_114_u64] {
            let world = RegionalWorld::load_or_build_cached_in(
                seed,
                worldgen::PCG_V2_REGION_GENERATOR_VERSION,
                &cache_dir,
            )
            .expect("v300 RegionalWorld");
            let params = PseudoSurveyParams::inferred_from_regional_world(&world);
            let t0 = Instant::now();
            let dataset = OntologicalSurveySynthesizer::synthesize(&params);
            let synth_ms = t0.elapsed().as_secs_f64() * 1_000.0;

            assert!(dataset.contract_audit.is_clean());
            assert!(dataset.verify_signature());
            assert!(
                synth_ms < 5.0,
                "seed {seed} synthesis took {synth_ms:.3} ms"
            );

            let t_eval = Instant::now();
            let report = evaluate_survey_vs_realized_pcg(&dataset, &world);
            let eval_ms = t_eval.elapsed().as_secs_f64() * 1_000.0;
            assert_eq!(report.world_seed, seed);
            assert_eq!(report.survey_seed, seed);
            assert_eq!(report.category_comparisons.len(), 12);
            assert!(report.realized_settlements_total >= 10);
            assert!(report.overall_fit_score_01.is_finite());
            assert!((0.0..=1.0).contains(&report.overall_fit_score_01));
            assert!(
                report.settlement_hierarchy_fit_01 >= 0.75,
                "seed {seed} hierarchy fit too low: {}",
                report.settlement_hierarchy_fit_01
            );
            // Emit concise measured summary for verification evidence (`cargo test -- --nocapture`).
            let total_buildings: u32 = dataset
                .facility_quotas
                .iter()
                .map(|q| q.target_building_count)
                .sum();
            let total_realized: u32 = report
                .category_comparisons
                .iter()
                .map(|c| c.realized_count)
                .sum();
            println!(
                "[P19-SURVEY seed={seed}] synth={synth_ms:.3}ms eval={eval_ms:.2}ms sig=0x{:016x} pop={} hh={} workers={} \
                 icatus={:.4}h quotas_bldgs={} realized_bldgs={} settlements={} (M={} R={} T={} V={}) \
                 fit={:.3} (spatial={:.3} hier={:.3}) recs={}",
                dataset.signature_blake3_64,
                dataset.demographics.total_population,
                dataset.demographics.total_households,
                dataset.demographics.employed_workforce,
                dataset.icatus_budget.total_per_capita_hours,
                total_buildings,
                total_realized,
                report.realized_settlements_total,
                report.realized_metros,
                report.realized_regional_centers,
                report.realized_towns,
                report.realized_villages,
                report.overall_fit_score_01,
                report.spatial_density_fit_01,
                report.settlement_hierarchy_fit_01,
                report.tuning_recommendations.len(),
            );
            for c in &report.category_comparisons {
                println!(
                    "  [P19-FAM seed={seed}] {:<20} realized={:<7} target={:<7} ratio={:.3}x fit={:.3} status={:?}",
                    c.family.slug(),
                    c.realized_count,
                    c.survey_target_count,
                    c.surplus_deficit_ratio,
                    c.fit_score_01,
                    c.status,
                );
            }

            #[cfg(not(debug_assertions))]
            assert!(
                eval_ms < 40.0,
                "seed {seed} evaluate_survey_vs_realized_pcg exceeded 40 ms budget: {eval_ms:.2} ms"
            );
            let balanced_count = report
                .category_comparisons
                .iter()
                .filter(|c| c.status == RealizationBalanceStatus::Balanced)
                .count();
            assert!(
                report.overall_fit_score_01 >= 0.82,
                "seed {seed} overall_fit_score_01 {:.3} < 0.82",
                report.overall_fit_score_01
            );
            assert!(
                report.spatial_density_fit_01 >= 0.58,
                "seed {seed} spatial_density_fit_01 {:.3} < 0.58",
                report.spatial_density_fit_01
            );
            assert!(
                (report.settlement_hierarchy_fit_01 - 1.0).abs() < 1e-6,
                "seed {seed} settlement_hierarchy_fit_01 {:.3} != 1.000",
                report.settlement_hierarchy_fit_01
            );
            assert!(
                balanced_count >= 9,
                "seed {seed} balanced families {balanced_count}/12 < 9"
            );
            assert!(
                report.tuning_recommendations.len() <= 3,
                "seed {seed} recs {} > 3",
                report.tuning_recommendations.len()
            );
            let res_cmp = report
                .category_comparisons
                .iter()
                .find(|c| c.family == FacilityFamily::ResidentialDwelling)
                .expect("ResidentialDwelling comparison");
            assert!(
                (0.50..=2.0).contains(&res_cmp.surplus_deficit_ratio),
                "seed {seed} ResidentialDwelling ratio should be truthful (~1x), got {:.3}x",
                res_cmp.surplus_deficit_ratio
            );
            let farm_cmp = report
                .category_comparisons
                .iter()
                .find(|c| c.family == FacilityFamily::GrainMillFarm)
                .expect("GrainMillFarm comparison");
            assert!(
                (0.45..=2.5).contains(&farm_cmp.surplus_deficit_ratio),
                "seed {seed} GrainMillFarm ratio should be truthful (~1x), got {:.3}x",
                farm_cmp.surplus_deficit_ratio
            );
        }
    }

    #[test]
    fn upstream_settlement_survey_priors_and_demographic_quota_verification() {
        let _serial = V300_TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let _ = crate::commonsense::default_diagram();
        let cache_dir = std::env::temp_dir().join("sl_v300_atlas_cache");
        let world = RegionalWorld::load_or_build_cached_in(
            42,
            worldgen::PCG_V2_REGION_GENERATOR_VERSION,
            &cache_dir,
        )
        .expect("v300 RegionalWorld");

        let priors = settlement_survey_priors(&world, 0).expect("settlement 0 priors");
        assert!(
            priors.contract_audit.is_clean(),
            "settlement prior contract violations: {:?}",
            priors.contract_audit.violations
        );
        assert_eq!(priors.isic_sector_priors.len(), 12);
        let share_sum: f64 = priors.isic_sector_priors.iter().map(|s| s.share_01).sum();
        assert!((share_sum - 1.0).abs() < 1e-6);
        let workers: u32 = priors.isic_sector_priors.iter().map(|s| s.workers).sum();
        assert_eq!(workers, priors.target_employed_workforce);
        assert!(
            priors.annual_retail_demand_usd.is_finite() && priors.annual_retail_demand_usd > 0.0
        );
        assert!(settlement_survey_priors(&world, usize::MAX).is_none());

        let counts = RealizedDemographicCounts {
            realized_agents: 96,
            realized_households: 38,
            realized_employed_adults: 46,
            realized_working_age_adults: 60,
            realized_workplace_sites: 18,
            realized_retail_grocery_sites: 8,
        };
        let verification = verify_regional_demographic_quotas(&priors, &counts);
        assert!(verification.contract_clean);
        assert!(
            verification.overall_alignment_01 > 0.5,
            "expected healthy demographic quota alignment, got {}",
            verification.overall_alignment_01
        );

        // Verify worldgen active density steering budget consumes settlement_survey_prior_hint.
        let budget = world
            .settlement_survey_density_budget(0, 96)
            .expect("density steering budget for settlement 0");
        assert!(budget.desired_dwellings >= 256);
        assert!(budget.target_grocery_sites >= 1);
        assert!((0.70..=0.86).contains(&budget.target_labor_participation_01));
        assert!((0.85..=1.25).contains(&budget.retail_stock_scale));
        assert!(
            world
                .settlement_survey_prior_hint_for_point(world.spawn())
                .is_some()
        );
    }

    #[test]
    fn p23_wire_cost_commute_shards_seed_42_and_573114_preserve_signatures_and_beat_morton() {
        let _serial = V300_TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let _ = crate::commonsense::default_diagram();
        let cache_dir = std::env::temp_dir().join("sl_v300_atlas_cache");

        let expected_seeds: [(u64, u64, f64); 2] = [
            (42_u64, 0xf67a_477a_8b0b_a43b_u64, 3.0),
            (573_114_u64, 0x96bf_0b74_6f31_49b9_u64, 1.5),
        ];

        for (seed, expected_sig, min_reduction_vs_morton) in expected_seeds {
            let world = RegionalWorld::load_or_build_cached_in(
                seed,
                worldgen::PCG_V2_REGION_GENERATOR_VERSION,
                &cache_dir,
            )
            .expect("v300 RegionalWorld");
            let params = PseudoSurveyParams::inferred_from_regional_world(&world);
            let dataset = OntologicalSurveySynthesizer::synthesize(&params);

            // Preserve bit-identical UN/WHO quota signatures & 12/12 Balanced calibration!
            assert_eq!(
                dataset.signature_blake3_64, expected_sig,
                "seed {seed} SLSURV01 signature drifted: got 0x{:016x}, expected 0x{:016x}",
                dataset.signature_blake3_64, expected_sig
            );
            let report = evaluate_survey_vs_realized_pcg(&dataset, &world);
            let balanced = report
                .category_comparisons
                .iter()
                .filter(|c| c.status == RealizationBalanceStatus::Balanced)
                .count();
            assert_eq!(
                balanced, 12,
                "seed {seed} closed-loop calibration must remain 12/12 Balanced"
            );

            let t0 = Instant::now();
            let plan = dataset.optimize_p7_commute_shards(16);
            let opt_ms = t0.elapsed().as_secs_f64() * 1_000.0;
            let plan_repeat = dataset.optimize_p7_commute_shards(16);

            assert!(plan.verify_integrity());
            assert_eq!(
                plan.plan_blake3, plan_repeat.plan_blake3,
                "seed {seed} plan_blake3 must be bit-identical across repeated runs"
            );
            assert_eq!(plan.cell_to_shard, plan_repeat.cell_to_shard);
            assert_eq!(plan.grid_dim, SURVEY_GRID_DIM);
            assert_eq!(plan.num_shards, 16);
            assert_eq!(plan.cells_per_shard, 16);

            // Verify read-only bridge did not mutate dataset signature.
            assert_eq!(dataset.compute_signature_blake3_64(), expected_sig);

            println!(
                "[P23-WIRECOST seed={seed}] opt={opt_ms:.3}ms row_cut={:.2}% morton_cut={:.2}% wire_cut={:.2}% \
                 reduction_vs_morton={:.2}x row_mw={:.2} morton_mw={:.2} wire_mw={:.2} floor={:.2} \
                 swaps={} passes={} blake3={:02x}{:02x}{:02x}{:02x}",
                plan.row_major_cut_pct * 100.0,
                plan.morton_cut_pct * 100.0,
                plan.wire_cost_cut_pct * 100.0,
                plan.cut_reduction_vs_morton,
                plan.row_major_mean_width_total,
                plan.morton_mean_width_total,
                plan.cauchy_mean_width_total,
                plan.isoperimetric_floor,
                plan.kl_swaps_accepted,
                plan.kl_passes,
                plan.plan_blake3[0],
                plan.plan_blake3[1],
                plan.plan_blake3[2],
                plan.plan_blake3[3],
            );

            assert!(
                plan.wire_cost_cut_pct <= 0.25,
                "seed {seed} wire_cost_cut_pct {:.4} > 0.25",
                plan.wire_cost_cut_pct
            );
            assert!(
                plan.cut_reduction_vs_morton >= min_reduction_vs_morton,
                "seed {seed} cut_reduction_vs_morton {:.2}x < {:.1}x (morton={:.4}, wire={:.4})",
                plan.cut_reduction_vs_morton,
                min_reduction_vs_morton,
                plan.morton_cut_pct,
                plan.wire_cost_cut_pct
            );
            assert!(
                plan.cauchy_mean_width_total <= plan.isoperimetric_floor * 1.12,
                "seed {seed} cauchy_mean_width_total {:.3} > 1.12x floor {:.3}",
                plan.cauchy_mean_width_total,
                plan.isoperimetric_floor * 1.12
            );
        }
    }
}
