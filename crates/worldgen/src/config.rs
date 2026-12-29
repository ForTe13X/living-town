//! Embedded, R3-validated `.ron` specifications for PCG v2 archetypes, biomes, density budgets, and design schools.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::{RoomKind, design::DesignSchool};

pub const ARCHETYPES_RON: &str = include_str!("../../../assets/worldgen/archetypes.ron");
pub const BIOMES_RON: &str = include_str!("../../../assets/worldgen/biomes.ron");
pub const DENSITY_BUDGETS_RON: &str = include_str!("../../../assets/worldgen/density_budgets.ron");
pub const DESIGN_SCHOOLS_RON: &str = include_str!("../../../assets/worldgen/design_schools.ron");
pub const DISTRICT_DOCTRINE_RON: &str =
    include_str!("../../../assets/worldgen/district_doctrine.ron");

/// Declarative per-archetype master-planning priors implementing Report 19 §4 Axioms `P1-P7`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArchetypeDoctrine {
    pub archetype: String,
    pub cbd_radius_frac: f64,
    pub main_street_radius_frac: f64,
    pub rowhouse_radius_frac: f64,
    pub civic_anchor_mod: usize,
    pub central_park_mod: usize,
    pub green_seam_friction_weight: f64,
    pub brownfield_reclaim_share: f64,
    pub adaptive_reuse_keep_share: f64,
    pub waterfront_public_share: f64,
    pub waterfront_max_storeys: u8,
    pub heavy_freight_inner_ban: bool,
    pub bike_lane_collectors: bool,
    pub target_core_gsi_min: f64,
    pub target_core_gsi_max: f64,
    pub min_core_storey_std: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DistrictDoctrineConfig {
    pub schema_version: u32,
    pub archetypes: Vec<ArchetypeDoctrine>,
}

impl DistrictDoctrineConfig {
    pub fn embedded() -> &'static Self {
        static CACHE: OnceLock<DistrictDoctrineConfig> = OnceLock::new();
        CACHE.get_or_init(|| {
            Self::from_ron_str(DISTRICT_DOCTRINE_RON)
                .expect("embedded district_doctrine.ron must parse and validate")
        })
    }

    pub fn from_ron_str(src: &str) -> Result<Self, WorldgenConfigError> {
        let cfg: Self = ron::from_str(src).map_err(|e| WorldgenConfigError::ParseError {
            file: "district_doctrine.ron",
            detail: e.to_string(),
        })?;
        if cfg.schema_version != 1 {
            return Err(WorldgenConfigError::InvalidSchemaVersion {
                file: "district_doctrine.ron",
                found: cfg.schema_version,
                expected: 1,
            });
        }
        if cfg.archetypes.is_empty() {
            return Err(WorldgenConfigError::EmptyList {
                file: "district_doctrine.ron",
                field: "archetypes",
            });
        }
        for a in &cfg.archetypes {
            if !(0.0..=1.0).contains(&a.cbd_radius_frac)
                || !(a.cbd_radius_frac..=1.0).contains(&a.main_street_radius_frac)
                || !(a.main_street_radius_frac..=1.2).contains(&a.rowhouse_radius_frac)
            {
                return Err(WorldgenConfigError::InvalidRange {
                    file: "district_doctrine.ron",
                    id: a.archetype.clone(),
                    field: "radius_frac",
                });
            }
            if a.civic_anchor_mod == 0 || a.central_park_mod == 0 {
                return Err(WorldgenConfigError::NonPositiveDimension {
                    file: "district_doctrine.ron",
                    id: a.archetype.clone(),
                    field: "anchor_mod",
                });
            }
        }
        Ok(cfg)
    }

    pub fn for_archetype(&self, name: &str) -> &ArchetypeDoctrine {
        self.archetypes
            .iter()
            .find(|a| a.archetype == name)
            .unwrap_or(&self.archetypes[0])
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WorldgenConfigError {
    ParseError {
        file: &'static str,
        detail: String,
    },
    InvalidSchemaVersion {
        file: &'static str,
        found: u32,
        expected: u32,
    },
    NonFiniteFloat {
        file: &'static str,
        field: String,
    },
    NonPositiveDimension {
        file: &'static str,
        id: String,
        field: &'static str,
    },
    InvalidRange {
        file: &'static str,
        id: String,
        field: &'static str,
    },
    DuplicateId {
        file: &'static str,
        id: String,
    },
    EmptyList {
        file: &'static str,
        field: &'static str,
    },
    UnknownCrossReference {
        file: &'static str,
        id: String,
        target: String,
    },
}

impl fmt::Display for WorldgenConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ParseError { file, detail } => write!(f, "{file}: RON parse error: {detail}"),
            Self::InvalidSchemaVersion {
                file,
                found,
                expected,
            } => {
                write!(f, "{file}: schema_version {found} != expected {expected}")
            }
            Self::NonFiniteFloat { file, field } => {
                write!(f, "{file}: non-finite float in field '{field}'")
            }
            Self::NonPositiveDimension { file, id, field } => {
                write!(f, "{file} [{id}]: non-positive value in '{field}'")
            }
            Self::InvalidRange { file, id, field } => {
                write!(f, "{file} [{id}]: invalid min/max range in '{field}'")
            }
            Self::DuplicateId { file, id } => write!(f, "{file}: duplicate id '{id}'"),
            Self::EmptyList { file, field } => write!(f, "{file}: empty list '{field}'"),
            Self::UnknownCrossReference { file, id, target } => {
                write!(f, "{file} [{id}]: unknown cross-reference '{target}'")
            }
        }
    }
}

impl std::error::Error for WorldgenConfigError {}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum ArchitecturalEra {
    Historic1920,
    Postwar1955,
    Modern1995,
    Worn,
}

impl ArchitecturalEra {
    pub const ALL: [Self; 4] = [
        Self::Historic1920,
        Self::Postwar1955,
        Self::Modern1995,
        Self::Worn,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Historic1920 => "historic_1920",
            Self::Postwar1955 => "postwar_1955",
            Self::Modern1995 => "modern_1995",
            Self::Worn => "worn",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum CivicArchetypeKind {
    School,
    Church,
    GasStation,
    FireStation,
    Supermarket,
    Cemetery,
    Substation,
}

impl CivicArchetypeKind {
    pub const ALL: [Self; 7] = [
        Self::School,
        Self::Church,
        Self::GasStation,
        Self::FireStation,
        Self::Supermarket,
        Self::Cemetery,
        Self::Substation,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::School => "school",
            Self::Church => "church",
            Self::GasStation => "gas_station",
            Self::FireStation => "fire_station",
            Self::Supermarket => "supermarket",
            Self::Cemetery => "cemetery",
            Self::Substation => "substation",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum R2VenueKind {
    Gym,
    SportsCourt,
    KaraokeLounge,
    Restaurant,
    PartyHall,
}

impl R2VenueKind {
    pub const ALL: [Self; 5] = [
        Self::Gym,
        Self::SportsCourt,
        Self::KaraokeLounge,
        Self::Restaurant,
        Self::PartyHall,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Gym => "gym",
            Self::SportsCourt => "sports_court",
            Self::KaraokeLounge => "karaoke_lounge",
            Self::Restaurant => "restaurant",
            Self::PartyHall => "party_hall",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum FixtureKind {
    CoffeeMachine,
    Stove,
    Toaster,
    Fridge,
    Radio,
    Vanity,
    Toilet,
    Shower,
    DiningTable,
    Bed,
    GymEquipment,
    SportsGoal,
    KaraokeStage,
    BarCounter,
    SchoolDesk,
    ChurchPew,
    FuelPump,
    FireTruckBay,
    Headstone,
    TransformerBay,
    ArcadeCabinet,
    BookshopShelf,
    StageSeat,
    /// Private lounge seating with space to serve a meal on a lap tray.
    TraySeat,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FixtureSlot {
    pub point: crate::Point,
    pub kind: FixtureKind,
    pub facing: u8,
    pub room: RoomKind,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum FloraSpecies {
    Oak,
    Birch,
    Maple,
    Hickory,
    Pine,
    Cottonwood,
    Spruce,
    AlpineFir,
    Willow,
    Juniper,
    Shrub,
    Deadwood,
    Boulder,
}

impl FloraSpecies {
    pub const TREES: [Self; 10] = [
        Self::Oak,
        Self::Birch,
        Self::Maple,
        Self::Hickory,
        Self::Pine,
        Self::Cottonwood,
        Self::Spruce,
        Self::AlpineFir,
        Self::Willow,
        Self::Juniper,
    ];
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum SpecRoomKind {
    Circulation,
    Storage,
    Workshop,
    Rest,
    Living,
    Kitchen,
    Bath,
    Retail,
    Reading,
    Meeting,
    Staff,
    Service,
    Reception,
    Examination,
    Nursing,
    Ward,
}

impl From<SpecRoomKind> for RoomKind {
    fn from(value: SpecRoomKind) -> Self {
        match value {
            SpecRoomKind::Circulation => Self::Circulation,
            SpecRoomKind::Storage => Self::Storage,
            SpecRoomKind::Workshop => Self::Workshop,
            SpecRoomKind::Rest => Self::Rest,
            SpecRoomKind::Living => Self::Living,
            SpecRoomKind::Kitchen => Self::Kitchen,
            SpecRoomKind::Bath => Self::Bath,
            SpecRoomKind::Retail => Self::Retail,
            SpecRoomKind::Reading => Self::Reading,
            SpecRoomKind::Meeting => Self::Meeting,
            SpecRoomKind::Staff => Self::Staff,
            SpecRoomKind::Service => Self::Service,
            SpecRoomKind::Reception => Self::Reception,
            SpecRoomKind::Examination => Self::Examination,
            SpecRoomKind::Nursing => Self::Nursing,
            SpecRoomKind::Ward => Self::Ward,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum SpecDesignSchool {
    ArtsAndCrafts,
    ArtDeco,
    Bauhaus,
}

impl From<SpecDesignSchool> for DesignSchool {
    fn from(value: SpecDesignSchool) -> Self {
        match value {
            SpecDesignSchool::ArtsAndCrafts => Self::ArtsAndCrafts,
            SpecDesignSchool::ArtDeco => Self::ArtDeco,
            SpecDesignSchool::Bauhaus => Self::Bauhaus,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct CivicArchetypeSpec {
    pub id: String,
    pub kind: CivicArchetypeKind,
    pub width_m: i32,
    pub depth_m: i32,
    pub storeys: u8,
    pub max_grade_cm: i32,
    pub default_era: ArchitecturalEra,
    pub rooms: Vec<SpecRoomKind>,
    pub fixtures: Vec<FixtureKind>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct R2VenueSpec {
    pub id: String,
    pub kind: R2VenueKind,
    pub width_m: i32,
    pub depth_m: i32,
    pub storeys: u8,
    pub max_grade_cm: i32,
    pub default_era: ArchitecturalEra,
    pub rooms: Vec<SpecRoomKind>,
    pub fixtures: Vec<FixtureKind>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ArchetypesConfig {
    pub schema_version: u32,
    pub civic_archetypes: Vec<CivicArchetypeSpec>,
    pub r2_venues: Vec<R2VenueSpec>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct BiomeSpec {
    pub id: String,
    pub min_temp: u16,
    pub max_temp: u16,
    pub min_moisture: u16,
    pub max_moisture: u16,
    pub runoff_factor: f32,
    pub tree_weights: Vec<(FloraSpecies, u16)>,
    pub shrub_density: f32,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct BiomesConfig {
    pub schema_version: u32,
    pub biomes: Vec<BiomeSpec>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Per1000Km2Budget {
    pub villages: f32,
    pub towns: f32,
    pub regional_centers: f32,
    pub schools: f32,
    pub churches: f32,
    pub gas_stations: f32,
    pub fire_stations: f32,
    pub supermarkets: f32,
    pub cemeteries: f32,
    pub substations: f32,
    pub gyms: f32,
    pub sports_courts: f32,
    pub karaoke_lounges: f32,
    pub restaurants: f32,
    pub party_halls: f32,
    pub inland_lakes_min: u32,
    pub rural_quarter_sections_per_settlement: u32,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct UtilitySpacingsConfig {
    pub power_pole_m: i32,
    pub hydrant_m: i32,
    pub storm_grate_m: i32,
    pub manhole_m: i32,
    pub road_sign_m: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct DensityBudgetsConfig {
    pub schema_version: u32,
    pub per_1000_km2: Per1000Km2Budget,
    pub utility_spacings_m: UtilitySpacingsConfig,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct DesignEraSpec {
    pub era: ArchitecturalEra,
    pub label: String,
    pub default_school: SpecDesignSchool,
    pub min_roof_pitch_pct: u8,
    pub max_roof_pitch_pct: u8,
    pub overhang_cm: u8,
    pub porch_probability_pct: u8,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct DesignSchoolsConfig {
    pub schema_version: u32,
    pub eras: Vec<DesignEraSpec>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorldgenSpecs {
    pub archetypes: ArchetypesConfig,
    pub biomes: BiomesConfig,
    pub density: DensityBudgetsConfig,
    pub design_schools: DesignSchoolsConfig,
}

impl WorldgenSpecs {
    pub fn embedded() -> Result<&'static Self, &'static WorldgenConfigError> {
        static EMBEDDED: OnceLock<Result<WorldgenSpecs, WorldgenConfigError>> = OnceLock::new();
        EMBEDDED.get_or_init(Self::load_embedded).as_ref()
    }

    pub fn load_embedded() -> Result<Self, WorldgenConfigError> {
        Self::from_ron_strs(
            ARCHETYPES_RON,
            BIOMES_RON,
            DENSITY_BUDGETS_RON,
            DESIGN_SCHOOLS_RON,
        )
    }

    pub fn from_ron_strs(
        archetypes_ron: &str,
        biomes_ron: &str,
        density_ron: &str,
        schools_ron: &str,
    ) -> Result<Self, WorldgenConfigError> {
        let archetypes: ArchetypesConfig =
            ron::from_str(archetypes_ron).map_err(|e| WorldgenConfigError::ParseError {
                file: "archetypes.ron",
                detail: e.to_string(),
            })?;
        let biomes: BiomesConfig =
            ron::from_str(biomes_ron).map_err(|e| WorldgenConfigError::ParseError {
                file: "biomes.ron",
                detail: e.to_string(),
            })?;
        let density: DensityBudgetsConfig =
            ron::from_str(density_ron).map_err(|e| WorldgenConfigError::ParseError {
                file: "density_budgets.ron",
                detail: e.to_string(),
            })?;
        let design_schools: DesignSchoolsConfig =
            ron::from_str(schools_ron).map_err(|e| WorldgenConfigError::ParseError {
                file: "design_schools.ron",
                detail: e.to_string(),
            })?;

        let specs = Self {
            archetypes,
            biomes,
            density,
            design_schools,
        };
        specs.validate()?;
        Ok(specs)
    }

    pub fn validate(&self) -> Result<(), WorldgenConfigError> {
        const EXPECTED_SCHEMA: u32 = 1;
        if self.archetypes.schema_version != EXPECTED_SCHEMA {
            return Err(WorldgenConfigError::InvalidSchemaVersion {
                file: "archetypes.ron",
                found: self.archetypes.schema_version,
                expected: EXPECTED_SCHEMA,
            });
        }
        if self.biomes.schema_version != EXPECTED_SCHEMA {
            return Err(WorldgenConfigError::InvalidSchemaVersion {
                file: "biomes.ron",
                found: self.biomes.schema_version,
                expected: EXPECTED_SCHEMA,
            });
        }
        if self.density.schema_version != EXPECTED_SCHEMA {
            return Err(WorldgenConfigError::InvalidSchemaVersion {
                file: "density_budgets.ron",
                found: self.density.schema_version,
                expected: EXPECTED_SCHEMA,
            });
        }
        if self.design_schools.schema_version != EXPECTED_SCHEMA {
            return Err(WorldgenConfigError::InvalidSchemaVersion {
                file: "design_schools.ron",
                found: self.design_schools.schema_version,
                expected: EXPECTED_SCHEMA,
            });
        }

        if self.design_schools.eras.is_empty() {
            return Err(WorldgenConfigError::EmptyList {
                file: "design_schools.ron",
                field: "eras",
            });
        }
        let mut defined_eras = BTreeSet::new();
        for era in &self.design_schools.eras {
            if !defined_eras.insert(era.era) {
                return Err(WorldgenConfigError::DuplicateId {
                    file: "design_schools.ron",
                    id: era.era.slug().to_string(),
                });
            }
            if era.min_roof_pitch_pct == 0
                || era.min_roof_pitch_pct > era.max_roof_pitch_pct
                || era.max_roof_pitch_pct > 100
            {
                return Err(WorldgenConfigError::InvalidRange {
                    file: "design_schools.ron",
                    id: era.era.slug().to_string(),
                    field: "roof_pitch_pct",
                });
            }
            if era.overhang_cm == 0 {
                return Err(WorldgenConfigError::NonPositiveDimension {
                    file: "design_schools.ron",
                    id: era.era.slug().to_string(),
                    field: "overhang_cm",
                });
            }
            if era.porch_probability_pct > 100 {
                return Err(WorldgenConfigError::InvalidRange {
                    file: "design_schools.ron",
                    id: era.era.slug().to_string(),
                    field: "porch_probability_pct",
                });
            }
        }

        if self.archetypes.civic_archetypes.is_empty() {
            return Err(WorldgenConfigError::EmptyList {
                file: "archetypes.ron",
                field: "civic_archetypes",
            });
        }
        if self.archetypes.r2_venues.is_empty() {
            return Err(WorldgenConfigError::EmptyList {
                file: "archetypes.ron",
                field: "r2_venues",
            });
        }

        let mut seen_archetype_ids = BTreeSet::new();
        for spec in &self.archetypes.civic_archetypes {
            if spec.id.is_empty() {
                return Err(WorldgenConfigError::NonPositiveDimension {
                    file: "archetypes.ron",
                    id: "<empty>".into(),
                    field: "id",
                });
            }
            if !seen_archetype_ids.insert(spec.id.clone()) {
                return Err(WorldgenConfigError::DuplicateId {
                    file: "archetypes.ron",
                    id: spec.id.clone(),
                });
            }
            if spec.width_m <= 0 {
                return Err(WorldgenConfigError::NonPositiveDimension {
                    file: "archetypes.ron",
                    id: spec.id.clone(),
                    field: "width_m",
                });
            }
            if spec.depth_m <= 0 {
                return Err(WorldgenConfigError::NonPositiveDimension {
                    file: "archetypes.ron",
                    id: spec.id.clone(),
                    field: "depth_m",
                });
            }
            if spec.storeys == 0 {
                return Err(WorldgenConfigError::NonPositiveDimension {
                    file: "archetypes.ron",
                    id: spec.id.clone(),
                    field: "storeys",
                });
            }
            if spec.max_grade_cm <= 0 {
                return Err(WorldgenConfigError::NonPositiveDimension {
                    file: "archetypes.ron",
                    id: spec.id.clone(),
                    field: "max_grade_cm",
                });
            }
            if spec.rooms.is_empty() {
                return Err(WorldgenConfigError::EmptyList {
                    file: "archetypes.ron",
                    field: "rooms",
                });
            }
            if !defined_eras.contains(&spec.default_era) {
                return Err(WorldgenConfigError::UnknownCrossReference {
                    file: "archetypes.ron",
                    id: spec.id.clone(),
                    target: spec.default_era.slug().to_string(),
                });
            }
        }
        for spec in &self.archetypes.r2_venues {
            if spec.id.is_empty() {
                return Err(WorldgenConfigError::NonPositiveDimension {
                    file: "archetypes.ron",
                    id: "<empty>".into(),
                    field: "id",
                });
            }
            if !seen_archetype_ids.insert(spec.id.clone()) {
                return Err(WorldgenConfigError::DuplicateId {
                    file: "archetypes.ron",
                    id: spec.id.clone(),
                });
            }
            if spec.width_m <= 0 {
                return Err(WorldgenConfigError::NonPositiveDimension {
                    file: "archetypes.ron",
                    id: spec.id.clone(),
                    field: "width_m",
                });
            }
            if spec.depth_m <= 0 {
                return Err(WorldgenConfigError::NonPositiveDimension {
                    file: "archetypes.ron",
                    id: spec.id.clone(),
                    field: "depth_m",
                });
            }
            if spec.storeys == 0 {
                return Err(WorldgenConfigError::NonPositiveDimension {
                    file: "archetypes.ron",
                    id: spec.id.clone(),
                    field: "storeys",
                });
            }
            if spec.max_grade_cm <= 0 {
                return Err(WorldgenConfigError::NonPositiveDimension {
                    file: "archetypes.ron",
                    id: spec.id.clone(),
                    field: "max_grade_cm",
                });
            }
            if spec.rooms.is_empty() {
                return Err(WorldgenConfigError::EmptyList {
                    file: "archetypes.ron",
                    field: "rooms",
                });
            }
            if !defined_eras.contains(&spec.default_era) {
                return Err(WorldgenConfigError::UnknownCrossReference {
                    file: "archetypes.ron",
                    id: spec.id.clone(),
                    target: spec.default_era.slug().to_string(),
                });
            }
        }

        if self.biomes.biomes.is_empty() {
            return Err(WorldgenConfigError::EmptyList {
                file: "biomes.ron",
                field: "biomes",
            });
        }
        let mut biome_ids = BTreeSet::new();
        for b in &self.biomes.biomes {
            if b.id.is_empty() {
                return Err(WorldgenConfigError::NonPositiveDimension {
                    file: "biomes.ron",
                    id: "<empty>".into(),
                    field: "id",
                });
            }
            if !biome_ids.insert(b.id.clone()) {
                return Err(WorldgenConfigError::DuplicateId {
                    file: "biomes.ron",
                    id: b.id.clone(),
                });
            }
            if b.min_temp > b.max_temp || b.max_temp > 1000 {
                return Err(WorldgenConfigError::InvalidRange {
                    file: "biomes.ron",
                    id: b.id.clone(),
                    field: "temp",
                });
            }
            if b.min_moisture > b.max_moisture || b.max_moisture > 1000 {
                return Err(WorldgenConfigError::InvalidRange {
                    file: "biomes.ron",
                    id: b.id.clone(),
                    field: "moisture",
                });
            }
            if !b.runoff_factor.is_finite() || b.runoff_factor <= 0.0 || b.runoff_factor > 1.0 {
                return Err(WorldgenConfigError::NonFiniteFloat {
                    file: "biomes.ron",
                    field: format!("{}.runoff_factor", b.id),
                });
            }
            if !b.shrub_density.is_finite() || b.shrub_density < 0.0 || b.shrub_density > 1.0 {
                return Err(WorldgenConfigError::NonFiniteFloat {
                    file: "biomes.ron",
                    field: format!("{}.shrub_density", b.id),
                });
            }
            if b.tree_weights.is_empty() || b.tree_weights.iter().all(|&(_, w)| w == 0) {
                return Err(WorldgenConfigError::EmptyList {
                    file: "biomes.ron",
                    field: "tree_weights",
                });
            }
        }

        let p = &self.density.per_1000_km2;
        for (field, val) in [
            ("villages", p.villages),
            ("towns", p.towns),
            ("regional_centers", p.regional_centers),
            ("schools", p.schools),
            ("churches", p.churches),
            ("gas_stations", p.gas_stations),
            ("fire_stations", p.fire_stations),
            ("supermarkets", p.supermarkets),
            ("cemeteries", p.cemeteries),
            ("substations", p.substations),
            ("gyms", p.gyms),
            ("sports_courts", p.sports_courts),
            ("karaoke_lounges", p.karaoke_lounges),
            ("restaurants", p.restaurants),
            ("party_halls", p.party_halls),
        ] {
            if !val.is_finite() {
                return Err(WorldgenConfigError::NonFiniteFloat {
                    file: "density_budgets.ron",
                    field: field.to_string(),
                });
            }
            if val <= 0.0 {
                return Err(WorldgenConfigError::NonPositiveDimension {
                    file: "density_budgets.ron",
                    id: "per_1000_km2".into(),
                    field,
                });
            }
        }
        if p.inland_lakes_min == 0 {
            return Err(WorldgenConfigError::NonPositiveDimension {
                file: "density_budgets.ron",
                id: "per_1000_km2".into(),
                field: "inland_lakes_min",
            });
        }
        let u = &self.density.utility_spacings_m;
        for (field, val) in [
            ("power_pole_m", u.power_pole_m),
            ("hydrant_m", u.hydrant_m),
            ("storm_grate_m", u.storm_grate_m),
            ("manhole_m", u.manhole_m),
            ("road_sign_m", u.road_sign_m),
        ] {
            if val <= 0 {
                return Err(WorldgenConfigError::NonPositiveDimension {
                    file: "density_budgets.ron",
                    id: "utility_spacings_m".into(),
                    field,
                });
            }
        }

        Ok(())
    }

    pub fn era_spec(&self, era: ArchitecturalEra) -> Option<&DesignEraSpec> {
        self.design_schools.eras.iter().find(|spec| spec.era == era)
    }

    pub fn select_biome(&self, temp: u16, moisture: u16) -> &BiomeSpec {
        self.biomes
            .biomes
            .iter()
            .find(|b| {
                (b.min_temp..=b.max_temp).contains(&temp)
                    && (b.min_moisture..=b.max_moisture).contains(&moisture)
            })
            .unwrap_or(&self.biomes.biomes[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_ron_specs_load_and_validate_cleanly() {
        let specs = WorldgenSpecs::load_embedded().expect("embedded RON specs must be valid");
        assert_eq!(
            specs.archetypes.civic_archetypes.len(),
            CivicArchetypeKind::ALL.len()
        );
        assert_eq!(specs.archetypes.r2_venues.len(), 5);
        assert_eq!(specs.biomes.biomes.len(), 10);
        assert_eq!(specs.design_schools.eras.len(), 4);
    }

    #[test]
    fn malformed_or_invalid_ron_returns_typed_error_without_panicking() {
        assert!(matches!(
            WorldgenSpecs::from_ron_strs(
                "not valid ron {{{",
                BIOMES_RON,
                DENSITY_BUDGETS_RON,
                DESIGN_SCHOOLS_RON
            ),
            Err(WorldgenConfigError::ParseError {
                file: "archetypes.ron",
                ..
            })
        ));
        let bad_float = BIOMES_RON.replace("0.48", "NaN");
        assert!(matches!(
            WorldgenSpecs::from_ron_strs(
                ARCHETYPES_RON,
                &bad_float,
                DENSITY_BUDGETS_RON,
                DESIGN_SCHOOLS_RON
            ),
            Err(WorldgenConfigError::NonFiniteFloat {
                file: "biomes.ron",
                ..
            })
        ));
        let bad_dim = ARCHETYPES_RON.replace("width_m: 22", "width_m: 0");
        assert!(matches!(
            WorldgenSpecs::from_ron_strs(
                &bad_dim,
                BIOMES_RON,
                DENSITY_BUDGETS_RON,
                DESIGN_SCHOOLS_RON
            ),
            Err(WorldgenConfigError::NonPositiveDimension {
                file: "archetypes.ron",
                ..
            })
        ));
        let bad_schema = DESIGN_SCHOOLS_RON.replace("schema_version: 1", "schema_version: 99");
        assert!(matches!(
            WorldgenSpecs::from_ron_strs(
                ARCHETYPES_RON,
                BIOMES_RON,
                DENSITY_BUDGETS_RON,
                &bad_schema
            ),
            Err(WorldgenConfigError::InvalidSchemaVersion {
                file: "design_schools.ron",
                found: 99,
                expected: 1
            })
        ));
        let bad_range =
            DESIGN_SCHOOLS_RON.replace("min_roof_pitch_pct: 36", "min_roof_pitch_pct: 95");
        assert!(matches!(
            WorldgenSpecs::from_ron_strs(
                ARCHETYPES_RON,
                BIOMES_RON,
                DENSITY_BUDGETS_RON,
                &bad_range
            ),
            Err(WorldgenConfigError::InvalidRange {
                file: "design_schools.ron",
                field: "roof_pitch_pct",
                ..
            })
        ));
        let dup_id = ARCHETYPES_RON.replace("id: \"church\"", "id: \"school\"");
        assert!(matches!(
            WorldgenSpecs::from_ron_strs(
                &dup_id,
                BIOMES_RON,
                DENSITY_BUDGETS_RON,
                DESIGN_SCHOOLS_RON
            ),
            Err(WorldgenConfigError::DuplicateId {
                file: "archetypes.ron",
                ..
            })
        ));
        let empty_list = BIOMES_RON
            .replace("biomes: [", "biomes: [ /* empty")
            .replace("]", "");
        // Cleaner empty-list test constructed explicitly with schema_version: 1:
        let _ = empty_list;
        assert!(matches!(
            WorldgenSpecs::from_ron_strs(
                ARCHETYPES_RON,
                "(schema_version: 1, biomes: [])",
                DENSITY_BUDGETS_RON,
                DESIGN_SCHOOLS_RON
            ),
            Err(WorldgenConfigError::EmptyList {
                file: "biomes.ron",
                field: "biomes"
            })
        ));
        let no_worn_era = "(schema_version: 1, eras: [(era: Historic1920, label: \"Historic\", default_school: ArtsAndCrafts, min_roof_pitch_pct: 30, max_roof_pitch_pct: 50, overhang_cm: 45, porch_probability_pct: 60)])";
        assert!(matches!(
            WorldgenSpecs::from_ron_strs(
                ARCHETYPES_RON,
                BIOMES_RON,
                DENSITY_BUDGETS_RON,
                no_worn_era
            ),
            Err(WorldgenConfigError::UnknownCrossReference {
                file: "archetypes.ron",
                ..
            })
        ));
        let empty_biome_ron = BIOMES_RON.replacen("id: \"temperate_broadleaf\"", "id: \"\"", 1);
        assert!(matches!(
            WorldgenSpecs::from_ron_strs(
                ARCHETYPES_RON,
                &empty_biome_ron,
                DENSITY_BUDGETS_RON,
                DESIGN_SCHOOLS_RON
            ),
            Err(WorldgenConfigError::NonPositiveDimension {
                file: "biomes.ron",
                field: "id",
                ..
            })
        ));
    }
}
