//! Unified Functional-Constraint & Teleological Assemblage Context (`Report 31 §5`, `Report 32`).
//!
//! One compact, deterministic [`LocalAssemblageContext`] (reconstructible lazily from a 32-byte
//! [`HouseholdProgramSeed`]) derives coherent cross-domain expressions across:
//! 1. **Interior architecture** (`crate::interior_program`)
//! 2. **Culinary & pantry culture** ([`derive_culinary_profile`])
//! 3. **Entertainment & third-place leisure** ([`derive_leisure_profile`])
//! 4. **Material & textile grammar** ([`derive_material_palette`])
//! 5. **Street-level commerce driven by household interior deficits** ([`derive_street_deficit_commerce`])

use serde::{Deserialize, Serialize};

use crate::region::{GeologySample, LithologyKind, WhittakerBiome};
use crate::regional::EconomicBase;

/// Coarse climatic-urban biome classification driving functional constraints.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[repr(u8)]
pub enum BiomeClimateKind {
    Alpine = 0,
    Desert = 1,
    TemperateWet = 2,
    MetroUrban = 3,
    Suburban = 4,
    Coastal = 5,
}

impl BiomeClimateKind {
    pub const fn from_id(id: u8) -> Self {
        match id {
            0 => Self::Alpine,
            1 => Self::Desert,
            2 => Self::TemperateWet,
            3 => Self::MetroUrban,
            4 => Self::Suburban,
            _ => Self::Coastal,
        }
    }

    pub const fn id(self) -> u8 {
        self as u8
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Alpine => "Alpine",
            Self::Desert => "Desert",
            Self::TemperateWet => "TemperateWet",
            Self::MetroUrban => "MetroUrban",
            Self::Suburban => "Suburban",
            Self::Coastal => "Coastal",
        }
    }

    pub const fn from_whittaker(biome: WhittakerBiome, transect_zone: u8) -> Self {
        if transect_zone >= 5 {
            return Self::MetroUrban;
        }
        match biome {
            WhittakerBiome::AlpineGlacier | WhittakerBiome::SubalpineConifer => Self::Alpine,
            WhittakerBiome::SandDesert
            | WhittakerBiome::RedrockBadlands
            | WhittakerBiome::AridSteppe => Self::Desert,
            WhittakerBiome::CoastalHeath => Self::Coastal,
            WhittakerBiome::MontanePine
            | WhittakerBiome::TemperateBroadleaf
            | WhittakerBiome::RiparianBottomland => Self::TemperateWet,
            WhittakerBiome::PrairieSavanna => Self::Suburban,
        }
    }
}

/// Cultural spatial-norm axis shaping hospitality, modesty hops, and furnishings.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[repr(u8)]
pub enum CultureAxis {
    Nordic = 0,
    Mediterranean = 1,
    EastAsian = 2,
    WestAfrican = 3,
    AlpineFolk = 4,
    PostIndustrial = 5,
}

impl CultureAxis {
    pub const fn from_id(id: u8) -> Self {
        match id % 6 {
            0 => Self::Nordic,
            1 => Self::Mediterranean,
            2 => Self::EastAsian,
            3 => Self::WestAfrican,
            4 => Self::AlpineFolk,
            _ => Self::PostIndustrial,
        }
    }

    pub const fn id(self) -> u8 {
        self as u8
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Nordic => "Nordic",
            Self::Mediterranean => "Mediterranean",
            Self::EastAsian => "EastAsian",
            Self::WestAfrican => "WestAfrican",
            Self::AlpineFolk => "AlpineFolk",
            Self::PostIndustrial => "PostIndustrial",
        }
    }
}

/// Household value / ethics axis shaping social-core share, hospitality, and frugality.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[repr(u8)]
pub enum IdeologyAxis {
    CivicCommunitarian = 0,
    AvantGarde = 1,
    FrugalSteward = 2,
    Traditionalist = 3,
    Cosmopolitan = 4,
}

impl IdeologyAxis {
    pub const fn from_id(id: u8) -> Self {
        match id % 5 {
            0 => Self::CivicCommunitarian,
            1 => Self::AvantGarde,
            2 => Self::FrugalSteward,
            3 => Self::Traditionalist,
            _ => Self::Cosmopolitan,
        }
    }

    pub const fn id(self) -> u8 {
        self as u8
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::CivicCommunitarian => "CivicCommunitarian",
            Self::AvantGarde => "AvantGarde",
            Self::FrugalSteward => "FrugalSteward",
            Self::Traditionalist => "Traditionalist",
            Self::Cosmopolitan => "Cosmopolitan",
        }
    }
}

/// Household composition class driving bed sharing, wet-core contention, and dining scale.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[repr(u8)]
pub enum HouseholdGroupKind {
    Solo = 0,
    Couple = 1,
    Family = 2,
    Roommates = 3,
}

impl HouseholdGroupKind {
    pub const fn from_id(id: u8) -> Self {
        match id & 0x03 {
            0 => Self::Solo,
            1 => Self::Couple,
            2 => Self::Family,
            _ => Self::Roommates,
        }
    }

    pub const fn id(self) -> u8 {
        self as u8
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Solo => "Solo",
            Self::Couple => "Couple",
            Self::Family => "Family",
            Self::Roommates => "Roommates",
        }
    }
}

/// Coarse age bracket governing mobility and acoustic/routine needs.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[repr(u8)]
pub enum AgeBracket {
    Youth = 0,
    Adult = 1,
    Retiree = 2,
}

/// Primary craft, profession, or home-production vocation shaping dedicated interior facilities.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[repr(u8)]
pub enum VocationKind {
    Baker = 0,
    Botanist = 1,
    Cellist = 2,
    Tinkerer = 3,
    Scholar = 4,
    Chef = 5,
    Clerk = 6,
    Medic = 7,
    Weaver = 8,
}

impl VocationKind {
    pub const fn from_id(id: u8) -> Self {
        match id % 9 {
            0 => Self::Baker,
            1 => Self::Botanist,
            2 => Self::Cellist,
            3 => Self::Tinkerer,
            4 => Self::Scholar,
            5 => Self::Chef,
            6 => Self::Clerk,
            7 => Self::Medic,
            _ => Self::Weaver,
        }
    }

    pub const fn id(self) -> u8 {
        self as u8
    }

    pub const fn is_noisy(self) -> bool {
        matches!(self, Self::Cellist | Self::Tinkerer)
    }

    pub const fn is_dedicated_craft(self) -> bool {
        matches!(
            self,
            Self::Cellist
                | Self::Tinkerer
                | Self::Baker
                | Self::Botanist
                | Self::Scholar
                | Self::Weaver
                | Self::Chef
        )
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Baker => "Baker",
            Self::Botanist => "Botanist",
            Self::Cellist => "Cellist",
            Self::Tinkerer => "Tinkerer",
            Self::Scholar => "Scholar",
            Self::Chef => "Chef",
            Self::Clerk => "Clerk",
            Self::Medic => "Medic",
            Self::Weaver => "Weaver",
        }
    }
}

pub const fn lithology_to_id(l: LithologyKind) -> u8 {
    match l {
        LithologyKind::Granite => 0,
        LithologyKind::Basalt => 1,
        LithologyKind::Limestone => 2,
        LithologyKind::Sandstone => 3,
        LithologyKind::Shale => 4,
        LithologyKind::Alluvium => 5,
    }
}

pub const fn lithology_from_id(id: u8) -> LithologyKind {
    match id % 6 {
        0 => LithologyKind::Granite,
        1 => LithologyKind::Basalt,
        2 => LithologyKind::Limestone,
        3 => LithologyKind::Sandstone,
        4 => LithologyKind::Shale,
        _ => LithologyKind::Alluvium,
    }
}

pub const fn economic_base_from_transect(
    transect_zone: u8,
    biome: BiomeClimateKind,
) -> EconomicBase {
    match (transect_zone, biome) {
        (5..=6, _) => EconomicBase::MetropolitanHub,
        (4, BiomeClimateKind::Coastal) => EconomicBase::RiverPort,
        (4, _) => EconomicBase::IndustrialManufacturing,
        (3, _) => EconomicBase::UniversityCivic,
        (2, _) => EconomicBase::RailLogistics,
        _ => EconomicBase::AgriculturalMarket,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OccupantMember {
    pub member_id: u8,
    pub age: u8,
    pub bracket: AgeBracket,
    pub vocation: VocationKind,
    pub mobility_impaired: bool,
    pub wake_min: u16,
    pub shift_start_min: u16,
    pub shift_end_min: u16,
    pub noise_hobby: bool,
}

impl OccupantMember {
    pub const fn new(member_id: u8, age: u8, bracket: AgeBracket, vocation: VocationKind) -> Self {
        Self {
            member_id,
            age,
            bracket,
            vocation,
            mobility_impaired: matches!(bracket, AgeBracket::Retiree),
            wake_min: 420,
            shift_start_min: 540,
            shift_end_min: 1020,
            noise_hobby: vocation.is_noisy(),
        }
    }

    pub const fn needs_step_free(&self) -> bool {
        self.mobility_impaired || matches!(self.bracket, AgeBracket::Retiree)
    }
}

/// Shared teleological context (`Report 31 §5`) connecting physical geography, urban economics,
/// household demographics, ethics/norms, and aesthetic eccentricity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LocalAssemblageContext {
    pub seed: u64,
    pub biome: BiomeClimateKind,
    pub temperature_c: f32,
    pub aridity_01: f32,
    pub lithology: LithologyKind,
    pub transect_zone: u8,
    pub economic_base: EconomicBase,
    pub wealth_01: f32,
    pub sustainability_01: f32,
    pub eccentricity_01: f32,
    pub culture: CultureAxis,
    pub ideology: IdeologyAxis,
    pub household_kind: HouseholdGroupKind,
    pub members: Vec<OccupantMember>,
    /// When true, municipal power & water are OFF (tests off-grid local utility resilience).
    pub grid_outage_mode: bool,
}

impl LocalAssemblageContext {
    /// Deterministically synthesize a context from a real regional `GeologySample` and settlement metadata.
    pub fn from_region_sample(
        seed: u64,
        sample: GeologySample,
        transect_zone: u8,
        economic_base: EconomicBase,
        wealth_01: f32,
    ) -> Self {
        let tz = transect_zone.clamp(1, 6);
        let biome = BiomeClimateKind::from_whittaker(sample.biome, tz);
        let aridity_01 = (1.0 - sample.moisture_01).clamp(0.0, 1.0);
        let h = splitmix64(seed ^ 0x51A7_C0DE_9113_7E21);
        let sustainability_01 = (if tz <= 2 { 0.65 } else { 0.30 }
            + ((h & 0xFF) as f32 / 255.0) * 0.35)
            .clamp(0.0, 1.0);
        let eccentricity_01 = (((h >> 8) & 0xFF) as f32 / 255.0 * 0.75 + 0.15).clamp(0.0, 1.0);
        let culture = match biome {
            BiomeClimateKind::Alpine => CultureAxis::AlpineFolk,
            BiomeClimateKind::Desert => CultureAxis::Mediterranean,
            BiomeClimateKind::MetroUrban => CultureAxis::from_id(((h >> 16) % 6) as u8),
            BiomeClimateKind::Coastal => CultureAxis::Nordic,
            BiomeClimateKind::TemperateWet => CultureAxis::PostIndustrial,
            BiomeClimateKind::Suburban => CultureAxis::from_id(((h >> 20) % 6) as u8),
        };
        let ideology = IdeologyAxis::from_id(((h >> 24) % 5) as u8);
        let household_kind = HouseholdGroupKind::from_id(((h >> 28) & 0x03) as u8);
        let count = match household_kind {
            HouseholdGroupKind::Solo => 1,
            HouseholdGroupKind::Couple => 2,
            HouseholdGroupKind::Roommates => 2 + (((h >> 32) & 0x01) as u8),
            HouseholdGroupKind::Family => 3 + (((h >> 32) % 3) as u8),
        };
        let base_voc = VocationKind::from_id(((h >> 36) % 9) as u8);
        let mut members = Vec::with_capacity(usize::from(count));
        for i in 0..count {
            let bracket = if household_kind == HouseholdGroupKind::Family && i >= 2 {
                AgeBracket::Youth
            } else if i == 0 && ((h >> 44) & 0x07) == 0 {
                AgeBracket::Retiree
            } else {
                AgeBracket::Adult
            };
            let age = match bracket {
                AgeBracket::Youth => 12 + (i * 3),
                AgeBracket::Adult => 27 + (i * 4),
                AgeBracket::Retiree => 72,
            };
            let voc = if i == 0 {
                base_voc
            } else {
                VocationKind::from_id(base_voc.id().wrapping_add(i))
            };
            members.push(OccupantMember::new(i, age, bracket, voc));
        }
        Self {
            seed,
            biome,
            temperature_c: sample.temperature_c,
            aridity_01,
            lithology: sample.lithology,
            transect_zone: tz,
            economic_base,
            wealth_01: wealth_01.clamp(0.0, 1.0),
            sustainability_01,
            eccentricity_01,
            culture,
            ideology,
            household_kind,
            members,
            grid_outage_mode: false,
        }
    }
}

/// Compact 32-byte deterministic seed (`Report 23` 20M-resident lazy chunk reconstruction contract).
///
/// Binary layout (exact 32 bytes, little-endian):
/// - `0..8`: `world_seed: u64`
/// - `8..12`: `building_x: i32`
/// - `12..16`: `building_y: i32`
/// - `16..26`: `lot_w_m`, `lot_d_m`, `storeys`, `transect_zone`, `biome_id`, `lithology_id`,
///   `temp_c_biased` (`temp_c + 40`), `aridity_u8`, `household_kind`, `member_count` (`10 × u8`)
/// - `26..28`: `flags_u16` (`bit0=has_retiree`, `bit1=has_youth`, `bit2=adaptive_reuse`,
///   `bit3=grid_outage`, `bits4..7=primary_vocation_id`, `bits8..11=retiree_count`)
/// - `28..32`: `wealth_u8`, `sustainability_u8`, `eccentricity_u8`, `culture_ideology`
///   (`high nibble = culture 0..5`, `low nibble = ideology 0..4`)
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct HouseholdProgramSeed {
    pub world_seed: u64,
    pub building_x: i32,
    pub building_y: i32,
    pub lot_w_m: u8,
    pub lot_d_m: u8,
    pub storeys: u8,
    pub transect_zone: u8,
    pub biome_id: u8,
    pub lithology_id: u8,
    pub temp_c_biased: u8,
    pub aridity_u8: u8,
    pub household_kind: u8,
    pub member_count: u8,
    pub flags_u16: u16,
    pub wealth_u8: u8,
    pub sustainability_u8: u8,
    pub eccentricity_u8: u8,
    pub culture_ideology: u8,
}

impl HouseholdProgramSeed {
    pub const FLAG_HAS_RETIREE: u16 = 1 << 0;
    pub const FLAG_HAS_YOUTH: u16 = 1 << 1;
    pub const FLAG_ADAPTIVE_REUSE: u16 = 1 << 2;
    pub const FLAG_GRID_OUTAGE: u16 = 1 << 3;

    pub fn pack_32bytes(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        out[0..8].copy_from_slice(&self.world_seed.to_le_bytes());
        out[8..12].copy_from_slice(&self.building_x.to_le_bytes());
        out[12..16].copy_from_slice(&self.building_y.to_le_bytes());
        out[16] = self.lot_w_m;
        out[17] = self.lot_d_m;
        out[18] = self.storeys;
        out[19] = self.transect_zone;
        out[20] = self.biome_id;
        out[21] = self.lithology_id;
        out[22] = self.temp_c_biased;
        out[23] = self.aridity_u8;
        out[24] = self.household_kind;
        out[25] = self.member_count;
        out[26..28].copy_from_slice(&self.flags_u16.to_le_bytes());
        out[28] = self.wealth_u8;
        out[29] = self.sustainability_u8;
        out[30] = self.eccentricity_u8;
        out[31] = self.culture_ideology;
        out
    }

    pub fn unpack_32bytes(data: &[u8; 32]) -> Self {
        let world_seed = u64::from_le_bytes([
            data[0], data[1], data[2], data[3], data[4], data[5], data[6], data[7],
        ]);
        let building_x = i32::from_le_bytes([data[8], data[9], data[10], data[11]]);
        let building_y = i32::from_le_bytes([data[12], data[13], data[14], data[15]]);
        let flags_u16 = u16::from_le_bytes([data[26], data[27]]);
        Self {
            world_seed,
            building_x,
            building_y,
            lot_w_m: data[16],
            lot_d_m: data[17],
            storeys: data[18],
            transect_zone: data[19],
            biome_id: data[20],
            lithology_id: data[21],
            temp_c_biased: data[22],
            aridity_u8: data[23],
            household_kind: data[24],
            member_count: data[25],
            flags_u16,
            wealth_u8: data[28],
            sustainability_u8: data[29],
            eccentricity_u8: data[30],
            culture_ideology: data[31],
        }
    }

    pub fn to_hex(&self) -> String {
        let bytes = self.pack_32bytes();
        let mut s = String::with_capacity(64);
        for b in bytes {
            use std::fmt::Write as _;
            let _ = write!(&mut s, "{b:02x}");
        }
        s
    }

    pub fn from_context(
        ctx: &LocalAssemblageContext,
        building_x: i32,
        building_y: i32,
        lot_w_m: u8,
        lot_d_m: u8,
        storeys: u8,
        is_adaptive_reuse: bool,
    ) -> Self {
        let retiree_count = ctx
            .members
            .iter()
            .filter(|m| m.needs_step_free())
            .count()
            .min(15) as u16;
        let has_youth = ctx
            .members
            .iter()
            .any(|m| matches!(m.bracket, AgeBracket::Youth));
        let primary_voc = ctx
            .members
            .first()
            .map_or(VocationKind::Clerk.id(), |m| m.vocation.id()) as u16;
        let mut flags = 0u16;
        if retiree_count > 0 {
            flags |= Self::FLAG_HAS_RETIREE;
        }
        if has_youth {
            flags |= Self::FLAG_HAS_YOUTH;
        }
        if is_adaptive_reuse {
            flags |= Self::FLAG_ADAPTIVE_REUSE;
        }
        if ctx.grid_outage_mode {
            flags |= Self::FLAG_GRID_OUTAGE;
        }
        flags |= (primary_voc & 0x0F) << 4;
        flags |= (retiree_count & 0x0F) << 8;

        let culture_ideology = ((ctx.culture.id() & 0x0F) << 4) | (ctx.ideology.id() & 0x0F);
        Self {
            world_seed: ctx.seed,
            building_x,
            building_y,
            lot_w_m,
            lot_d_m,
            storeys,
            transect_zone: ctx.transect_zone.clamp(1, 6),
            biome_id: ctx.biome.id(),
            lithology_id: lithology_to_id(ctx.lithology),
            temp_c_biased: (ctx.temperature_c + 40.0).round().clamp(0.0, 100.0) as u8,
            aridity_u8: (ctx.aridity_01 * 255.0).round().clamp(0.0, 255.0) as u8,
            household_kind: ctx.household_kind.id(),
            member_count: ctx.members.len().clamp(1, 5) as u8,
            flags_u16: flags,
            wealth_u8: (ctx.wealth_01 * 255.0).round().clamp(0.0, 255.0) as u8,
            sustainability_u8: (ctx.sustainability_01 * 255.0).round().clamp(0.0, 255.0) as u8,
            eccentricity_u8: (ctx.eccentricity_01 * 255.0).round().clamp(0.0, 255.0) as u8,
            culture_ideology,
        }
    }

    /// Reconstruct a deterministic [`LocalAssemblageContext`] lazily from the 32-byte seed.
    pub fn reconstruct_context(&self) -> LocalAssemblageContext {
        let biome = BiomeClimateKind::from_id(self.biome_id);
        let lithology = lithology_from_id(self.lithology_id);
        let tz = self.transect_zone.clamp(1, 6);
        let hk = HouseholdGroupKind::from_id(self.household_kind);
        let n = self.member_count.clamp(1, 5);
        let primary_voc = VocationKind::from_id(((self.flags_u16 >> 4) & 0x0F) as u8);
        let mut retirees_left = ((self.flags_u16 >> 8) & 0x0F) as u8;
        if retirees_left == 0 && (self.flags_u16 & Self::FLAG_HAS_RETIREE) != 0 {
            retirees_left = 1;
        }
        let has_youth = (self.flags_u16 & Self::FLAG_HAS_YOUTH) != 0;

        let mut members = Vec::with_capacity(usize::from(n));
        for i in 0..n {
            let bracket = if retirees_left > 0 {
                retirees_left -= 1;
                AgeBracket::Retiree
            } else if has_youth && i + 1 == n && n >= 2 {
                AgeBracket::Youth
            } else {
                AgeBracket::Adult
            };
            let age = match bracket {
                AgeBracket::Retiree => 72u8.saturating_add(i),
                AgeBracket::Youth => 14u8.saturating_add(i),
                AgeBracket::Adult => 28u8.saturating_add(i * 4),
            };
            let voc = if i == 0 {
                primary_voc
            } else {
                VocationKind::from_id(primary_voc.id().wrapping_add(i))
            };
            members.push(OccupantMember::new(i, age, bracket, voc));
        }

        LocalAssemblageContext {
            seed: self.world_seed,
            biome,
            temperature_c: f32::from(self.temp_c_biased) - 40.0,
            aridity_01: f32::from(self.aridity_u8) / 255.0,
            lithology,
            transect_zone: tz,
            economic_base: economic_base_from_transect(tz, biome),
            wealth_01: f32::from(self.wealth_u8) / 255.0,
            sustainability_01: f32::from(self.sustainability_u8) / 255.0,
            eccentricity_01: f32::from(self.eccentricity_u8) / 255.0,
            culture: CultureAxis::from_id((self.culture_ideology >> 4) & 0x0F),
            ideology: IdeologyAxis::from_id(self.culture_ideology & 0x0F),
            household_kind: hk,
            members,
            grid_outage_mode: (self.flags_u16 & Self::FLAG_GRID_OUTAGE) != 0,
        }
    }
}

// ---------------------------------------------------------------------------
// Unified Cross-Domain Derivations (Report 31 §5)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CulinaryProfile {
    pub dishes: Vec<&'static str>,
    pub preferred_dining_themes: Vec<&'static str>,
    pub staple_supply_items: Vec<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LeisureProfile {
    pub activities: Vec<&'static str>,
    pub third_place_tags: Vec<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MaterialGrammar {
    pub wall: &'static str,
    pub roof: &'static str,
    pub joinery: &'static str,
    pub textile: &'static str,
    pub wall_rgb: [u8; 3],
    pub accent_rgb: [u8; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StreetDeficitCommerce {
    pub demanded_venues: Vec<&'static str>,
    /// Multipliers (`> 1.0` = boost) keyed by modular theme/venue family tags.
    pub venue_weight_boosts: Vec<(&'static str, f32)>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CrossDomainAssemblage {
    pub culinary: CulinaryProfile,
    pub leisure: LeisureProfile,
    pub materials: MaterialGrammar,
    pub street_commerce: StreetDeficitCommerce,
    pub supply_days_stocked: u8,
}

/// Derive local culinary culture & preferred dining themes from climate, lot compactness, and culture.
pub fn derive_culinary_profile(
    ctx: &LocalAssemblageContext,
    inner_area_m2: usize,
) -> CulinaryProfile {
    if ctx.temperature_c <= 3.0 {
        CulinaryProfile {
            dishes: vec![
                "slow_simmered_stew",
                "rye_sourdough",
                "root_cellar_ferments",
                "spiced_warm_cider",
            ],
            preferred_dining_themes: vec!["theme.nordic_timber", "theme.classic_diner"],
            staple_supply_items: vec!["rye_flour_sack", "root_vegetables", "preserved_jars"],
        }
    } else if ctx.aridity_01 >= 0.60 {
        CulinaryProfile {
            dishes: vec![
                "spiced_flatbread",
                "preserved_legumes",
                "grilled_skewers",
                "mint_cardamom_tea",
            ],
            preferred_dining_themes: vec!["theme.middle_eastern", "theme.mediterranean"],
            staple_supply_items: vec!["flatbread_flour", "dried_lentils", "mint_tea_tin"],
        }
    } else if ctx.transect_zone >= 5 && inner_area_m2 <= 32 {
        CulinaryProfile {
            dishes: vec![
                "handheld_wraps",
                "quick_ramen",
                "espresso_shot",
                "bakery_pastry",
            ],
            preferred_dining_themes: vec![
                "theme.east_asian",
                "theme.korean_bbq",
                "theme.street_tacos",
            ],
            staple_supply_items: vec!["noodle_pack", "espresso_beans", "wrapped_pastry"],
        }
    } else {
        let themes = match ctx.culture {
            CultureAxis::Mediterranean => vec!["theme.italian_trattoria", "theme.mediterranean"],
            CultureAxis::EastAsian => vec!["theme.east_asian", "theme.korean_bbq"],
            CultureAxis::WestAfrican => vec!["theme.south_asian", "theme.street_tacos"],
            CultureAxis::Nordic | CultureAxis::AlpineFolk => {
                vec!["theme.nordic_timber", "theme.french_bistro"]
            }
            CultureAxis::PostIndustrial => vec!["theme.classic_diner", "theme.french_bistro"],
        };
        CulinaryProfile {
            dishes: vec![
                "seasonal_braise",
                "crusty_loaf",
                "garden_salad",
                "pour_over_coffee",
            ],
            preferred_dining_themes: themes,
            staple_supply_items: vec!["bread_loaf", "fresh_greens", "coffee_grounds"],
        }
    }
}

/// Derive entertainment & third-place preferences from climate, age composition, and density.
pub fn derive_leisure_profile(ctx: &LocalAssemblageContext) -> LeisureProfile {
    let has_retiree = ctx.members.iter().any(|m| m.needs_step_free());
    if ctx.temperature_c <= 5.0 {
        LeisureProfile {
            activities: vec![
                "hearth_boardgames",
                "indoor_sauna_bathhouse",
                "bookshop_salon",
                "chamber_jazz_cellar",
            ],
            third_place_tags: vec!["jazz_bar", "hearth_pub", "reading_salon"],
        }
    } else if ctx.aridity_01 >= 0.55 && ctx.temperature_c >= 22.0 {
        LeisureProfile {
            activities: vec![
                "evening_courtyard_tea",
                "night_plaza_chess",
                "open_air_cinema",
                "sidewalk_tapas",
            ],
            third_place_tags: vec!["courtyard_tea_house", "plaza_cafe", "open_air_lounge"],
        }
    } else if has_retiree {
        LeisureProfile {
            activities: vec![
                "botanical_conservatory",
                "quiet_reading_salon",
                "neighborhood_tea_house",
            ],
            third_place_tags: vec!["conservatory_cafe", "reading_room", "tea_salon"],
        }
    } else {
        LeisureProfile {
            activities: vec![
                "acoustic_live_club",
                "craft_atelier",
                "third_place_roastery",
                "pocket_park",
            ],
            third_place_tags: vec!["live_music_club", "roastery_cafe", "pocket_park"],
        }
    }
}

/// Derive geological lithology-grounded material & textile grammar (`Report 29` convergence).
pub fn derive_material_palette(lithology: LithologyKind) -> MaterialGrammar {
    match lithology {
        LithologyKind::Granite => MaterialGrammar {
            wall: "battered_dressed_granite",
            roof: "slate_shingle",
            joinery: "spruce_joinery",
            textile: "tartan_plaid_wool",
            wall_rgb: [132, 136, 140],
            accent_rgb: [148, 72, 48],
        },
        LithologyKind::Sandstone => MaterialGrammar {
            wall: "thick_earthen_limewash",
            roof: "terracotta_tile",
            joinery: "cedar_mashrabiya_lattice",
            textile: "geometric_kilim_weave",
            wall_rgb: [216, 194, 158],
            accent_rgb: [46, 142, 148],
        },
        LithologyKind::Limestone => MaterialGrammar {
            wall: "ashlar_limestone_plaster",
            roof: "clay_pan_tile",
            joinery: "oiled_oak_beams",
            textile: "striped_linen_weave",
            wall_rgb: [212, 204, 186],
            accent_rgb: [84, 108, 134],
        },
        LithologyKind::Basalt => MaterialGrammar {
            wall: "dark_basalt_masonry",
            roof: "standing_seam_zinc",
            joinery: "charred_cedar",
            textile: "sashiko_indigo",
            wall_rgb: [74, 78, 84],
            accent_rgb: [196, 146, 86],
        },
        LithologyKind::Shale => MaterialGrammar {
            wall: "running_bond_mill_brick",
            roof: "corrugated_steel_truss",
            joinery: "terrazzo_concrete",
            textile: "canvas_duck_indigo",
            wall_rgb: [148, 92, 74],
            accent_rgb: [64, 96, 128],
        },
        LithologyKind::Alluvium => MaterialGrammar {
            wall: "clapboard_timber",
            roof: "asphalt_shingle",
            joinery: "maple_flooring",
            textile: "breton_cotton_weave",
            wall_rgb: [198, 188, 168],
            accent_rgb: [72, 114, 92],
        },
    }
}

/// Derive street-level commercial demand directly from **household interior deficits**!
///
/// Tight micro-kitchens spawn corner bakeries & ramen bistros; missing private yards spawn pocket
/// parks & third-place lounges; high off-grid stewardship spawns tool repair co-ops & bulk larders.
pub fn derive_street_deficit_commerce(
    ctx: &LocalAssemblageContext,
    kitchen_area_m2: usize,
    has_private_outdoor: bool,
    uses_convertible_timeshare: bool,
) -> StreetDeficitCommerce {
    let mut demanded = Vec::new();
    let mut boosts = Vec::new();

    if kitchen_area_m2 <= 3 {
        demanded.extend_from_slice(&[
            "corner_bakery",
            "late_night_ramen_bistro",
            "espresso_counter",
        ]);
        boosts.push(("dining_fast_casual", 1.55));
        boosts.push(("bakery_cafe", 1.45));
    }
    if !has_private_outdoor && ctx.transect_zone >= 5 {
        demanded.extend_from_slice(&["pocket_park", "third_place_lounge"]);
        boosts.push(("third_place_lounge", 1.40));
        boosts.push(("nightlife_bar", 1.25));
    }
    if uses_convertible_timeshare {
        demanded.extend_from_slice(&["neighborhood_laundromat", "coworking_reading_room"]);
        boosts.push(("office_coworking", 1.35));
    }
    if ctx.sustainability_01 >= 0.60 {
        demanded.extend_from_slice(&[
            "tool_repair_co_op",
            "dry_goods_bulk_larder",
            "seed_exchange",
        ]);
        boosts.push(("artisan_workshop", 1.40));
        boosts.push(("bulk_grocer", 1.30));
    }
    if demanded.is_empty() {
        demanded.extend_from_slice(&["neighborhood_grocer", "cafe_bistro"]);
        boosts.push(("neighborhood_grocer", 1.20));
    }
    demanded.sort_unstable();
    demanded.dedup();
    StreetDeficitCommerce {
        demanded_venues: demanded,
        venue_weight_boosts: boosts,
    }
}

/// Compute a regional theme affinity multiplier (`0.75..=1.65`) for modular settlement venue selection.
/// Consumed lazily by `worldgen::regional::modular_variants` without perturbing `v215` geometry.
pub fn regional_venue_affinity(
    ctx: &LocalAssemblageContext,
    theme_id: &str,
    typology_tag: &str,
) -> f32 {
    let mut weight = 1.0_f32;
    let culinary = derive_culinary_profile(ctx, if ctx.transect_zone >= 5 { 25 } else { 52 });
    if culinary.preferred_dining_themes.contains(&theme_id) {
        weight *= 1.35;
    }
    if ctx.temperature_c <= 4.0 && (theme_id.contains("nordic") || theme_id.contains("alpine")) {
        weight *= 1.25;
    }
    if ctx.aridity_01 >= 0.55
        && (theme_id.contains("mediterranean")
            || theme_id.contains("middle_eastern")
            || theme_id.contains("tacos"))
    {
        weight *= 1.30;
    }
    if ctx.transect_zone >= 5 && matches!(typology_tag, "Dining" | "BarNightlife" | "Office") {
        weight *= 1.15;
    }
    if ctx.sustainability_01 >= 0.60 && matches!(typology_tag, "Workshop" | "Retail") {
        weight *= 1.20;
    }
    weight.clamp(0.75, 1.65)
}

#[inline]
pub(crate) fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_32bytes_roundtrip_100_cases() {
        for i in 0u64..100 {
            let h = splitmix64(0xCAFE_BABE_0000_0000 ^ i);
            let s = HouseholdProgramSeed {
                world_seed: h,
                building_x: ((h >> 8) as i32) % 50_000,
                building_y: ((h >> 24) as i32) % 50_000,
                lot_w_m: 4 + (i as u8 % 8),
                lot_d_m: 4 + ((i as u8).wrapping_mul(3) % 8),
                storeys: 1 + (i as u8 % 2),
                transect_zone: 1 + (i as u8 % 6),
                biome_id: (i as u8) % 6,
                lithology_id: (i as u8) % 6,
                temp_c_biased: (i as u8) % 101,
                aridity_u8: (i.wrapping_mul(17) & 0xFF) as u8,
                household_kind: (i as u8) % 4,
                member_count: 1 + (i as u8 % 5),
                flags_u16: ((h >> 40) as u16) & 0x0FFF,
                wealth_u8: (i.wrapping_mul(29) & 0xFF) as u8,
                sustainability_u8: (i.wrapping_mul(43) & 0xFF) as u8,
                eccentricity_u8: (i.wrapping_mul(61) & 0xFF) as u8,
                culture_ideology: (((i as u8 % 6) << 4) | (i as u8 % 5)),
            };
            let raw = s.pack_32bytes();
            assert_eq!(raw.len(), 32);
            let back = HouseholdProgramSeed::unpack_32bytes(&raw);
            assert_eq!(s, back, "32-byte seed roundtrip mismatch at case {i}");
            let ctx = back.reconstruct_context();
            assert_eq!(ctx.members.len(), usize::from(s.member_count));
        }
    }

    #[test]
    fn cross_domain_derivations_diverge_by_climate_and_deficits() {
        let alpine = LocalAssemblageContext {
            seed: 1,
            biome: BiomeClimateKind::Alpine,
            temperature_c: -10.0,
            aridity_01: 0.20,
            lithology: LithologyKind::Granite,
            transect_zone: 1,
            economic_base: EconomicBase::AgriculturalMarket,
            wealth_01: 0.45,
            sustainability_01: 0.90,
            eccentricity_01: 0.80,
            culture: CultureAxis::AlpineFolk,
            ideology: IdeologyAxis::FrugalSteward,
            household_kind: HouseholdGroupKind::Solo,
            members: vec![OccupantMember::new(
                0,
                42,
                AgeBracket::Adult,
                VocationKind::Baker,
            )],
            grid_outage_mode: false,
        };
        let desert = LocalAssemblageContext {
            seed: 2,
            biome: BiomeClimateKind::Desert,
            temperature_c: 37.0,
            aridity_01: 0.88,
            lithology: LithologyKind::Sandstone,
            transect_zone: 2,
            economic_base: EconomicBase::RailLogistics,
            wealth_01: 0.62,
            sustainability_01: 0.88,
            eccentricity_01: 0.78,
            culture: CultureAxis::Mediterranean,
            ideology: IdeologyAxis::CivicCommunitarian,
            household_kind: HouseholdGroupKind::Couple,
            members: vec![OccupantMember::new(
                0,
                36,
                AgeBracket::Adult,
                VocationKind::Botanist,
            )],
            grid_outage_mode: false,
        };
        let micro = LocalAssemblageContext {
            seed: 3,
            biome: BiomeClimateKind::MetroUrban,
            temperature_c: 14.0,
            aridity_01: 0.35,
            lithology: LithologyKind::Basalt,
            transect_zone: 6,
            economic_base: EconomicBase::MetropolitanHub,
            wealth_01: 0.26,
            sustainability_01: 0.40,
            eccentricity_01: 0.88,
            culture: CultureAxis::EastAsian,
            ideology: IdeologyAxis::AvantGarde,
            household_kind: HouseholdGroupKind::Solo,
            members: vec![OccupantMember::new(
                0,
                27,
                AgeBracket::Adult,
                VocationKind::Cellist,
            )],
            grid_outage_mode: false,
        };

        assert_ne!(
            derive_culinary_profile(&alpine, 36).dishes,
            derive_culinary_profile(&desert, 64).dishes
        );
        assert_ne!(
            derive_material_palette(alpine.lithology),
            derive_material_palette(desert.lithology)
        );
        let micro_comm = derive_street_deficit_commerce(&micro, 2, false, true);
        assert!(micro_comm.demanded_venues.contains(&"corner_bakery"));
        assert!(micro_comm.demanded_venues.contains(&"pocket_park"));
        assert!(
            micro_comm
                .demanded_venues
                .contains(&"neighborhood_laundromat")
        );
    }
}
