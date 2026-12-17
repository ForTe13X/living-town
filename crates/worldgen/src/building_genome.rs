//! Vertical Slice 1 (Reports 43–46): Zero-Storage `BuildingGenomeId(u64)` Combinatorial
//! Architecture Engine, 38-Program Domain-Hardened Civil Registry & NERC N-1 / Physical Code Gates.
//!
//! Incorporates EVERY engineering correction surfaced by Reports 44 & 45:
//! - **Exact WCO HS-2022 BoM Linkage** into `crate::sku_catalog::HS_FAMILIES` (`381800` silicon
//!   wafers, `370790` photoresists, `848620` EUV litho tools, `840130` nuclear `UO2` fuel,
//!   `880240` widebody aircraft, `841112` turbofans, `681511` carbon fiber, `810890` titanium,
//!   `271019` Jet-A1 aviation fuel).
//! - **38 Canonical Building Programs** (`28` core society programs + `10` vital civil organs:
//!   Trauma Hospital, Fire Station, Police/Courthouse, Potable Water/Desal, Wastewater/Sewage,
//!   Waste/Recycling, K–12 School, Research University, Hyperscale AI Data Center, Seaport/Refinery).
//! - **Separated Enclosed Floorplate (`m²`) vs Campus Site Area (`m²`)** (e.g., `24.0 km²`
//!   International Airport site vs `115,000 m²` terminal floorplate).
//! - **NERC `TPL-001` N-1 Single-Contingency Power Gate** (`reserve >= largest_single_unit_mw`).
//! - **Carnot Nuclear Cooling Evaporation**, **USBR Hydro Head/Flow & V-Canyon `L/H < 5`**,
//!   **ICAO Annex 14 `1:50` Approach Obstacle Clearance**, **ISO 3382 `RT60`/`NC` + Metro
//!   Box-in-Box Isolation**, **NFPA 130 / SGSA Egress Math**, **Christaller Minimum Population
//!   Hinterland**, and **Regional Architectural Code Profiles** (`1859` Haussmann `étage noble`
//!   vertical floor taper, Japanese `Shasen Seigen`, Illinois `1.2 m` frost line, high-rise
//!   `<= 14 m` core-to-glass daylight depth & `< 15 milli-g` TMD wind acceleration cap).

use serde::{Deserialize, Serialize};

/// Macro civilizational building sector.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum BuildingSector {
    Residential,
    RetailHospitality,
    CultureSport,
    HeavyIndustry,
    PowerGrid,
    TransitMega,
    CivicHealthSafety,
    WaterSanitationCompute,
}

/// Cultural architectural code family — structural & climatic codes, NOT mere paint themes.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[repr(u8)]
pub enum CulturalStyle {
    HaussmannParisian = 0,
    EastAsianMachiya = 1,
    IllinoisPrairie = 2,
    NordicTimberGlass = 3,
    BrutalistCivic = 4,
    ArtDecoPalace = 5,
    HighTechCleanroom = 6,
    HeavyIndustrialSteel = 7,
}

impl CulturalStyle {
    pub const fn from_u8(v: u8) -> Self {
        match v & 0x07 {
            0 => Self::HaussmannParisian,
            1 => Self::EastAsianMachiya,
            2 => Self::IllinoisPrairie,
            3 => Self::NordicTimberGlass,
            4 => Self::BrutalistCivic,
            5 => Self::ArtDecoPalace,
            6 => Self::HighTechCleanroom,
            _ => Self::HeavyIndustrialSteel,
        }
    }

    /// Returns verified floor-to-floor vertical ceiling heights (meters) from ground (`[0]`)
    /// upwards, enforcing real regional architectural decrees (e.g. `1859` Haussmann `étage noble`
    /// vertical taper: `4.2 m` retail -> `2.5 m` entresol -> `3.6 m` 2nd-floor noble -> `3.2 -> 2.9 -> 2.4 m` Mansard).
    pub const fn storey_heights_m(self) -> &'static [f32] {
        match self {
            Self::HaussmannParisian => &[4.2, 2.5, 3.6, 3.2, 2.9, 2.4],
            Self::EastAsianMachiya => &[3.1, 2.75, 2.70, 2.65],
            Self::IllinoisPrairie => &[3.3, 3.0, 2.8],
            Self::NordicTimberGlass => &[3.6, 3.2, 3.2, 3.2, 3.4],
            Self::BrutalistCivic => &[5.2, 4.0, 4.0, 4.0],
            Self::ArtDecoPalace => &[5.8, 4.2, 3.6, 3.4, 3.4],
            Self::HighTechCleanroom => &[8.0, 6.5, 3.5], // Sub-Fab -> VC-E Cleanroom -> ULPA FFU Plenum
            Self::HeavyIndustrialSteel => &[14.0],
        }
    }

    /// Regional code envelope requirements (frost depth, daylight core depth, seismic drift, wind sway).
    pub const fn code_profile(self) -> RegionalCodeProfile {
        match self {
            Self::HaussmannParisian => RegionalCodeProfile {
                frost_foundation_m: 0.80,
                max_core_to_glass_m: 12.5,
                max_seismic_drift_ratio: 0.010,
                max_tmd_wind_milli_g: 15.0,
                sun_slant_plane_deg: 45.0, // 45-deg zinc Mansard gabarit
                requires_mansard_or_eave_m: 0.45,
            },
            Self::EastAsianMachiya => RegionalCodeProfile {
                frost_foundation_m: 0.60,
                max_core_to_glass_m: 11.5,
                max_seismic_drift_ratio: 0.005, // Strict J-BSL < 1/200 seismic drift
                max_tmd_wind_milli_g: 12.0,
                sun_slant_plane_deg: 56.3, // Japanese Shasen Seigen (1:1.5)
                requires_mansard_or_eave_m: 0.65,
            },
            Self::IllinoisPrairie => RegionalCodeProfile {
                frost_foundation_m: 1.22, // 48-inch Midwest frost line
                max_core_to_glass_m: 12.0,
                max_seismic_drift_ratio: 0.012,
                max_tmd_wind_milli_g: 15.0,
                sun_slant_plane_deg: 90.0,
                requires_mansard_or_eave_m: 0.90, // Deep Prairie solar-shading eaves
            },
            Self::NordicTimberGlass => RegionalCodeProfile {
                frost_foundation_m: 1.40,
                max_core_to_glass_m: 13.5, // Tall-building daylight limit <= 14 m
                max_seismic_drift_ratio: 0.008,
                max_tmd_wind_milli_g: 14.0, // < 15 milli-g TMD wind-sway threshold
                sun_slant_plane_deg: 60.0,
                requires_mansard_or_eave_m: 0.50,
            },
            _ => RegionalCodeProfile {
                frost_foundation_m: 1.20,
                max_core_to_glass_m: 14.0,
                max_seismic_drift_ratio: 0.007,
                max_tmd_wind_milli_g: 15.0,
                sun_slant_plane_deg: 70.0,
                requires_mansard_or_eave_m: 0.30,
            },
        }
    }
}

/// Deterministic structural & climatic building-code invariants for a cultural architecture family.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct RegionalCodeProfile {
    pub frost_foundation_m: f32,
    pub max_core_to_glass_m: f32,
    pub max_seismic_drift_ratio: f32,
    pub max_tmd_wind_milli_g: f32,
    pub sun_slant_plane_deg: f32,
    pub requires_mansard_or_eave_m: f32,
}

/// Packed 32-bit canonical architectural genome inside `u64` (32 upper bits reserved for
/// parcel/district instance ID, outage/damage mask, and live tenant occupancy).
///
/// Full 32-bit address space: `64 × 8 × 16 × 8 × 16 × 8 × 32 × 16 = 4,294,967,296`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct BuildingGenomeId(pub u64);

impl BuildingGenomeId {
    pub const PACKED_CORE_BITS: u32 = 32;
    pub const RESERVED_INSTANCE_BITS: u32 = 32;
    pub const FULL_ADDRESS_SPACE: u64 = 1_u64 << 32;

    /// Pack 8 orthogonal architectural & utilitarian axes into the low 32 bits of `u64`.
    #[allow(clippy::too_many_arguments)]
    pub const fn pack(
        program_id: u8,
        tier_rarity: u8,
        cultural_style: u8,
        wealth_tier: u8,
        lot_morphology: u8,
        age_adaptive_reuse: u8,
        facade_bay_seed: u8,
        sku_tenant_profile: u8,
    ) -> Self {
        let p = (program_id as u64) & 0x3F;
        let t = (tier_rarity as u64) & 0x07;
        let s = (cultural_style as u64) & 0x0F;
        let w = (wealth_tier as u64) & 0x07;
        let m = (lot_morphology as u64) & 0x0F;
        let a = (age_adaptive_reuse as u64) & 0x07;
        let b = (facade_bay_seed as u64) & 0x1F;
        let k = (sku_tenant_profile as u64) & 0x0F;
        Self(p | (t << 6) | (s << 9) | (w << 13) | (m << 16) | (a << 20) | (b << 23) | (k << 28))
    }

    /// Non-aliasing checked constructor validating `program_id < BUILDING_PROGRAMS.len()`
    /// and valid tier bounds (`min_tier..=max_tier`).
    #[allow(clippy::too_many_arguments)]
    pub const fn try_pack(
        program_id: u8,
        tier_rarity: u8,
        cultural_style: u8,
        wealth_tier: u8,
        lot_morphology: u8,
        age_adaptive_reuse: u8,
        facade_bay_seed: u8,
        sku_tenant_profile: u8,
    ) -> Option<Self> {
        if (program_id as usize) >= BUILDING_PROGRAMS.len()
            || tier_rarity >= 8
            || cultural_style >= 16
            || wealth_tier >= 8
            || lot_morphology >= 16
            || age_adaptive_reuse >= 8
            || facade_bay_seed >= 32
            || sku_tenant_profile >= 16
        {
            return None;
        }
        let spec = &BUILDING_PROGRAMS[program_id as usize];
        if tier_rarity < spec.min_tier || tier_rarity > spec.max_tier {
            return None;
        }
        Some(Self::pack(
            program_id,
            tier_rarity,
            cultural_style,
            wealth_tier,
            lot_morphology,
            age_adaptive_reuse,
            facade_bay_seed,
            sku_tenant_profile,
        ))
    }

    /// Attach a 32-bit parcel/instance ID into the high half while preserving the architectural core.
    pub const fn with_instance_id(self, instance_id: u32) -> Self {
        Self((self.0 & 0xFFFF_FFFF) | ((instance_id as u64) << 32))
    }

    pub const fn core_bits(self) -> u32 {
        (self.0 & 0xFFFF_FFFF) as u32
    }

    pub const fn instance_id(self) -> u32 {
        (self.0 >> 32) as u32
    }

    pub const fn program_id(self) -> u8 {
        (self.0 & 0x3F) as u8
    }

    pub const fn tier_rarity(self) -> u8 {
        ((self.0 >> 6) & 0x07) as u8
    }

    pub const fn cultural_style_raw(self) -> u8 {
        ((self.0 >> 9) & 0x0F) as u8
    }

    pub const fn cultural_style(self) -> CulturalStyle {
        CulturalStyle::from_u8(self.cultural_style_raw())
    }

    pub const fn wealth_tier(self) -> u8 {
        ((self.0 >> 13) & 0x07) as u8
    }

    pub const fn lot_morphology(self) -> u8 {
        ((self.0 >> 16) & 0x0F) as u8
    }

    pub const fn age_adaptive_reuse(self) -> u8 {
        ((self.0 >> 20) & 0x07) as u8
    }

    pub const fn facade_bay_seed(self) -> u8 {
        ((self.0 >> 23) & 0x1F) as u8
    }

    pub const fn sku_tenant_profile(self) -> u8 {
        ((self.0 >> 28) & 0x0F) as u8
    }

    pub const fn spec(self) -> Option<&'static BuildingProgramSpec> {
        let idx = self.program_id() as usize;
        if idx < BUILDING_PROGRAMS.len() {
            Some(&BUILDING_PROGRAMS[idx])
        } else {
            None
        }
    }

    /// Deterministic matched room palette & mullion signature shared by BOTH the `L1` Parallax
    /// Interior Cubemap shader AND the `L3` Verifiable Double-Pincer Room Generator so ZERO visual
    /// room-color/mullion popping occurs across `L1 -> L2 -> L3` LOD transitions!
    pub const fn matched_interior_signature(self) -> u32 {
        let p = self.program_id() as u32;
        let s = (self.cultural_style_raw() & 0x07) as u32;
        let w = self.wealth_tier() as u32;
        let b = (self.facade_bay_seed() & 0x07) as u32;
        (p << 12) | (s << 8) | (w << 4) | b
    }
}

/// Domain-hardened physical, civil, acoustic, and WCO HS-2022 specification for a building program.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct BuildingProgramSpec {
    pub idx: u8,
    pub code: &'static str,
    pub sector: BuildingSector,
    pub name: &'static str,
    pub min_tier: u8,
    pub max_tier: u8,
    /// Structural clear interior height (m).
    pub clear_height_m: f32,
    /// Enclosed building floorplate (`m²`).
    pub floorplate_m2: f32,
    /// Full campus / site parcel area (`m²`, e.g., `24,000,000 m²` = `24 km²` for International Airport).
    pub campus_site_m2: f32,
    /// Electrical net power (`> 0` generates MWe; `< 0` consumes MWe).
    pub power_mw: f32,
    /// Gross daily water withdrawal (`m³/day`).
    pub gross_water_m3_day: f32,
    /// Water reclamation fraction (`0.0..=0.85`, e.g., `0.70` for EUV GigaFab UPW loop).
    pub water_reclaim_ratio: f32,
    /// Minimum Christaller/Zipf regional population required to economically support this program.
    pub min_region_population: u32,
    /// Target ISO 3382 reverberation time (`RT60`, seconds; `0.0` if non-acoustic program).
    pub target_rt60_s: f32,
    /// Maximum allowable background noise criterion (`NC` curve; `0` if industrial/non-sensitive).
    pub max_nc_rating: u8,
    /// True if site must enforce North-South (`±15°`) solar axis alignment (stadiums, tennis courts).
    pub requires_ns_solar_axis: bool,
    /// True if facility mandates strict clean/dirty or sterile Airside/Landside separation.
    pub requires_hygiene_or_sterile_split: bool,
    /// WCO HS-2022 `HS_FAMILIES` indices consumed by this building.
    pub hs_inputs: &'static [u8],
    /// WCO HS-2022 `HS_FAMILIES` indices produced or retailed by this building.
    pub hs_outputs: &'static [u8],
    pub diegetic_signage: &'static str,
}

impl BuildingProgramSpec {
    pub fn net_consumptive_water_m3_day(&self) -> f32 {
        self.gross_water_m3_day * (1.0 - self.water_reclaim_ratio.clamp(0.0, 0.90))
    }
}

/// 38 Canonical Domain-Hardened Building Programs (`28` Report 43 programs + `10` Report 44 vital civil organs).
pub const BUILDING_PROGRAMS: &[BuildingProgramSpec] = &[
    // --- 1. Residential (0..=4) ---
    BuildingProgramSpec {
        idx: 0,
        code: "RES_ROW",
        sector: BuildingSector::Residential,
        name: "Working-Class Rowhouse / Terrace",
        min_tier: 1,
        max_tier: 3,
        clear_height_m: 2.8,
        floorplate_m2: 95.0,
        campus_site_m2: 140.0,
        power_mw: -0.012,
        gross_water_m3_day: 0.8,
        water_reclaim_ratio: 0.0,
        min_region_population: 500,
        target_rt60_s: 0.45,
        max_nc_rating: 35,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[6, 3],
        hs_outputs: &[],
        diegetic_signage: "APT 4B",
    },
    BuildingProgramSpec {
        idx: 1,
        code: "RES_HAUSS",
        sector: BuildingSector::Residential,
        name: "Haussmann / Art-Cinema Courtyard Apt",
        min_tier: 2,
        max_tier: 5,
        clear_height_m: 3.6,
        floorplate_m2: 620.0,
        campus_site_m2: 780.0,
        power_mw: -0.14,
        gross_water_m3_day: 9.5,
        water_reclaim_ratio: 0.0,
        min_region_population: 25_000,
        target_rt60_s: 0.50,
        max_nc_rating: 30,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[8, 9, 19],
        hs_outputs: &[],
        diegetic_signage: "14 RUE DE SEINE",
    },
    BuildingProgramSpec {
        idx: 2,
        code: "RES_MACHIYA",
        sector: BuildingSector::Residential,
        name: "East-Asian Machiya / Micro-Tower",
        min_tier: 1,
        max_tier: 5,
        clear_height_m: 2.75,
        floorplate_m2: 140.0,
        campus_site_m2: 180.0,
        power_mw: -0.06,
        gross_water_m3_day: 3.2,
        water_reclaim_ratio: 0.0,
        min_region_population: 10_000,
        target_rt60_s: 0.45,
        max_nc_rating: 32,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[5, 13],
        hs_outputs: &[],
        diegetic_signage: "MINATO BLDG 3F",
    },
    BuildingProgramSpec {
        idx: 3,
        code: "RES_PRAIRIE",
        sector: BuildingSector::Residential,
        name: "Illinois Prairie Craftsman / Villa",
        min_tier: 2,
        max_tier: 6,
        clear_height_m: 3.2,
        floorplate_m2: 310.0,
        campus_site_m2: 950.0,
        power_mw: -0.025,
        gross_water_m3_day: 1.6,
        water_reclaim_ratio: 0.0,
        min_region_population: 2_000,
        target_rt60_s: 0.45,
        max_nc_rating: 30,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[11, 18],
        hs_outputs: &[],
        diegetic_signage: "712 OAK PRAIRIE",
    },
    BuildingProgramSpec {
        idx: 4,
        code: "RES_PENT",
        sector: BuildingSector::Residential,
        name: "Luxury Glass Tower / Penthouse",
        min_tier: 4,
        max_tier: 7,
        clear_height_m: 3.8,
        floorplate_m2: 1800.0,
        campus_site_m2: 3200.0,
        power_mw: -1.80,
        gross_water_m3_day: 55.0,
        water_reclaim_ratio: 0.20,
        min_region_population: 500_000,
        target_rt60_s: 0.48,
        max_nc_rating: 28,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[9, 12, 18],
        hs_outputs: &[],
        diegetic_signage: "THE AURELIA RESIDENCES",
    },
    // --- 2. Retail, Markets, Malls & Hospitality (5..=10) ---
    BuildingProgramSpec {
        idx: 5,
        code: "RET_VENDOR",
        sector: BuildingSector::RetailHospitality,
        name: "Street Vendor Kiosk / Food Cart",
        min_tier: 0,
        max_tier: 1,
        clear_height_m: 2.4,
        floorplate_m2: 12.0,
        campus_site_m2: 20.0,
        power_mw: -0.004,
        gross_water_m3_day: 0.2,
        water_reclaim_ratio: 0.0,
        min_region_population: 500,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        hs_inputs: &[0, 8],
        hs_outputs: &[8, 3],
        diegetic_signage: "HOT BEEF & CIDER",
    },
    BuildingProgramSpec {
        idx: 6,
        code: "RET_KONBINI",
        sector: BuildingSector::RetailHospitality,
        name: "24h Convenience Store (Konbini 72/28)",
        min_tier: 1,
        max_tier: 2,
        clear_height_m: 3.2,
        floorplate_m2: 165.0,
        campus_site_m2: 220.0,
        power_mw: -0.038,
        gross_water_m3_day: 1.4,
        water_reclaim_ratio: 0.0,
        min_region_population: 1_500,
        target_rt60_s: 0.60,
        max_nc_rating: 42,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        hs_inputs: &[5, 8, 3, 9, 10],
        hs_outputs: &[5, 8, 3, 9],
        diegetic_signage: "KONBINI 24H MARCHE",
    },
    BuildingProgramSpec {
        idx: 7,
        code: "RET_MARKET",
        sector: BuildingSector::RetailHospitality,
        name: "Covered Regional Farmers Market",
        min_tier: 2,
        max_tier: 4,
        clear_height_m: 7.5,
        floorplate_m2: 2400.0,
        campus_site_m2: 4800.0,
        power_mw: -0.28,
        gross_water_m3_day: 18.0,
        water_reclaim_ratio: 0.0,
        min_region_population: 20_000,
        target_rt60_s: 1.10,
        max_nc_rating: 48,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        hs_inputs: &[0, 1, 2, 3, 4],
        hs_outputs: &[0, 2, 3],
        diegetic_signage: "GRAND HALL MARKET",
    },
    BuildingProgramSpec {
        idx: 8,
        code: "RET_MALL",
        sector: BuildingSector::RetailHospitality,
        name: "Multi-Atrium Regional Shopping Mall",
        min_tier: 4,
        max_tier: 6,
        clear_height_m: 9.5,
        floorplate_m2: 42_000.0,
        campus_site_m2: 140_000.0,
        power_mw: -6.50,
        gross_water_m3_day: 220.0,
        water_reclaim_ratio: 0.15,
        min_region_population: 250_000,
        target_rt60_s: 1.35,
        max_nc_rating: 45,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        hs_inputs: &[12, 13, 16, 19, 7],
        hs_outputs: &[12, 16, 19],
        diegetic_signage: "GALLERIA NORTH ATRIUM",
    },
    BuildingProgramSpec {
        idx: 9,
        code: "HOS_HOTEL",
        sector: BuildingSector::RetailHospitality,
        name: "Tiered Hotel (Motel -> Castle Grand)",
        min_tier: 2,
        max_tier: 7,
        clear_height_m: 4.2,
        floorplate_m2: 5800.0,
        campus_site_m2: 12_000.0,
        power_mw: -1.45,
        gross_water_m3_day: 95.0,
        water_reclaim_ratio: 0.15,
        min_region_population: 35_000,
        target_rt60_s: 0.55,
        max_nc_rating: 28,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        hs_inputs: &[0, 9, 10, 18],
        hs_outputs: &[9, 8],
        diegetic_signage: "GRAND HERITAGE HOTEL",
    },
    BuildingProgramSpec {
        idx: 10,
        code: "HOS_BISTRO",
        sector: BuildingSector::RetailHospitality,
        name: "HACCP Brigade Bistro & Culinary Pass",
        min_tier: 1,
        max_tier: 4,
        clear_height_m: 3.8,
        floorplate_m2: 320.0,
        campus_site_m2: 400.0,
        power_mw: -0.095,
        gross_water_m3_day: 6.5,
        water_reclaim_ratio: 0.0,
        min_region_population: 8_000,
        target_rt60_s: 0.70,
        max_nc_rating: 40,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        hs_inputs: &[0, 1, 2, 9],
        hs_outputs: &[0, 8],
        diegetic_signage: "THE BEAR PASS & CELLAR",
    },
    // --- 3. Culture, Performance & Sports (11..=16) ---
    BuildingProgramSpec {
        idx: 11,
        code: "CUL_CINEMA_A",
        sector: BuildingSector::CultureSport,
        name: "Arthouse 35mm Repertory Cinema",
        min_tier: 2,
        max_tier: 4,
        clear_height_m: 6.2,
        floorplate_m2: 540.0,
        campus_site_m2: 680.0,
        power_mw: -0.11,
        gross_water_m3_day: 3.5,
        water_reclaim_ratio: 0.0,
        min_region_population: 40_000,
        target_rt60_s: 0.50,
        max_nc_rating: 25,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[19, 5],
        hs_outputs: &[],
        diegetic_signage: "SALLE LUMIERE 35MM",
    },
    BuildingProgramSpec {
        idx: 12,
        code: "CUL_CINEMA_P",
        sector: BuildingSector::CultureSport,
        name: "Grand Art-Deco Palace / IMAX Multiplex",
        min_tier: 4,
        max_tier: 7,
        clear_height_m: 15.0,
        floorplate_m2: 6200.0,
        campus_site_m2: 11_000.0,
        power_mw: -1.20,
        gross_water_m3_day: 34.0,
        water_reclaim_ratio: 0.0,
        min_region_population: 300_000,
        target_rt60_s: 0.45,
        max_nc_rating: 25,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[7, 5],
        hs_outputs: &[],
        diegetic_signage: "PALACE IMAX HALL 1",
    },
    BuildingProgramSpec {
        idx: 13,
        code: "CUL_MUSIC",
        sector: BuildingSector::CultureSport,
        name: "Acoustic Vineyard Symphony Music Hall",
        min_tier: 5,
        max_tier: 7,
        clear_height_m: 21.0,
        floorplate_m2: 7400.0,
        campus_site_m2: 18_000.0,
        power_mw: -1.60,
        gross_water_m3_day: 28.0,
        water_reclaim_ratio: 0.0,
        min_region_population: 1_000_000,
        target_rt60_s: 2.05,
        max_nc_rating: 15,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[11, 9],
        hs_outputs: &[],
        diegetic_signage: "PHILHARMONIE HALL",
    },
    BuildingProgramSpec {
        idx: 14,
        code: "CUL_THEATER",
        sector: BuildingSector::CultureSport,
        name: "Proscenium Drama Theater & Fly Tower",
        min_tier: 3,
        max_tier: 6,
        clear_height_m: 18.0,
        floorplate_m2: 3200.0,
        campus_site_m2: 5200.0,
        power_mw: -0.78,
        gross_water_m3_day: 16.0,
        water_reclaim_ratio: 0.0,
        min_region_population: 150_000,
        target_rt60_s: 1.05,
        max_nc_rating: 20,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[12, 11],
        hs_outputs: &[],
        diegetic_signage: "THEATRE DE LA VILLE",
    },
    BuildingProgramSpec {
        idx: 15,
        code: "SPT_TENNIS",
        sector: BuildingSector::CultureSport,
        name: "ITF Clay/Hard Tennis Courts & Clubhouse",
        min_tier: 2,
        max_tier: 5,
        clear_height_m: 11.0,
        floorplate_m2: 670.0,
        campus_site_m2: 3_400.0,
        power_mw: -0.18,
        gross_water_m3_day: 14.0,
        water_reclaim_ratio: 0.0,
        min_region_population: 25_000,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: true,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[12, 3],
        hs_outputs: &[],
        diegetic_signage: "COURT CENTRAL",
    },
    BuildingProgramSpec {
        idx: 16,
        code: "SPT_STADIUM",
        sector: BuildingSector::CultureSport,
        name: "60,000-Seat Bowl Arena / Stadium",
        min_tier: 6,
        max_tier: 7,
        clear_height_m: 36.0,
        floorplate_m2: 58_000.0,
        campus_site_m2: 240_000.0,
        power_mw: -12.50,
        gross_water_m3_day: 480.0,
        water_reclaim_ratio: 0.25,
        min_region_population: 1_500_000,
        target_rt60_s: 2.60,
        max_nc_rating: 45,
        requires_ns_solar_axis: true,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[0, 8, 10],
        hs_outputs: &[],
        diegetic_signage: "METROPOLITAN STADIUM",
    },
    // --- 4. Heavy Industry, EUV Wafer Fab & Aerospace FAL (17..=22) ---
    BuildingProgramSpec {
        idx: 17,
        code: "IND_FACTORY",
        sector: BuildingSector::HeavyIndustry,
        name: "Discrete Precision Manufacturing Plant",
        min_tier: 3,
        max_tier: 5,
        clear_height_m: 11.0,
        floorplate_m2: 12_000.0,
        campus_site_m2: 38_000.0,
        power_mw: -8.50,
        gross_water_m3_day: 110.0,
        water_reclaim_ratio: 0.40,
        min_region_population: 100_000,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[14, 16],
        hs_outputs: &[15, 17],
        diegetic_signage: "PLANT 04 ASSEMBLY",
    },
    BuildingProgramSpec {
        idx: 18,
        code: "IND_MEGAPARK",
        sector: BuildingSector::HeavyIndustry,
        name: "Integrated Mega-Industrial Park (16 km2)",
        min_tier: 5,
        max_tier: 7,
        clear_height_m: 14.0,
        floorplate_m2: 180_000.0,
        campus_site_m2: 16_000_000.0,
        power_mw: -62.00,
        gross_water_m3_day: 4_500.0,
        water_reclaim_ratio: 0.45,
        min_region_population: 2_500_000,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[14, 11, 16],
        hs_outputs: &[15, 17, 18],
        diegetic_signage: "ILLINOIS MEGA-PARK",
    },
    BuildingProgramSpec {
        idx: 19,
        code: "IND_WAFERFAB",
        sector: BuildingSector::HeavyIndustry,
        name: "3-Level EUV 2nm GigaFab (FFU/VC-E/Sub-Fab)",
        min_tier: 6,
        max_tier: 7,
        clear_height_m: 6.5,
        floorplate_m2: 48_000.0,
        campus_site_m2: 650_000.0,
        power_mw: -210.00,
        gross_water_m3_day: 85_000.0,
        water_reclaim_ratio: 0.72,
        min_region_population: 10_000_000,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        // Exact WCO HS-2022: 381800 Si-wafers (20), 370790 Photoresists (21), 848620 EUV Tools (22) -> 854231 2nm ICs (16)
        hs_inputs: &[20, 21, 22],
        hs_outputs: &[16],
        diegetic_signage: "FAB 18 | ISO-1 EUV",
    },
    BuildingProgramSpec {
        idx: 20,
        code: "IND_AEROMFG",
        sector: BuildingSector::HeavyIndustry,
        name: "Widebody Aerospace Pulsed FAL (Stn 40->20)",
        min_tier: 6,
        max_tier: 7,
        clear_height_m: 28.0,
        floorplate_m2: 64_000.0,
        campus_site_m2: 3_200_000.0,
        power_mw: -40.00,
        gross_water_m3_day: 320.0,
        water_reclaim_ratio: 0.35,
        min_region_population: 12_000_000,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        // Exact WCO HS-2022: 681511 Carbon (26), 810890 Titanium (27), 841112 Turbofans (25), 854231 ICs (16) -> 880240 Airliners (24)
        hs_inputs: &[26, 27, 25, 16],
        hs_outputs: &[24],
        diegetic_signage: "AERO FINAL LINE 07",
    },
    BuildingProgramSpec {
        idx: 21,
        code: "IND_MEGAMACH",
        sector: BuildingSector::HeavyIndustry,
        name: "Heavy Forging & Mega-Machinery Works",
        min_tier: 4,
        max_tier: 6,
        clear_height_m: 18.0,
        floorplate_m2: 22_000.0,
        campus_site_m2: 140_000.0,
        power_mw: -28.00,
        gross_water_m3_day: 420.0,
        water_reclaim_ratio: 0.40,
        min_region_population: 1_500_000,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[14, 27],
        hs_outputs: &[15, 22],
        diegetic_signage: "HEAVY PRESS BAY B",
    },
    BuildingProgramSpec {
        idx: 22,
        code: "IND_LOGISTICS",
        sector: BuildingSector::HeavyIndustry,
        name: "Automated Cold-Chain Fulfillment Hub",
        min_tier: 3,
        max_tier: 5,
        clear_height_m: 13.5,
        floorplate_m2: 28_000.0,
        campus_site_m2: 110_000.0,
        power_mw: -4.20,
        gross_water_m3_day: 35.0,
        water_reclaim_ratio: 0.10,
        min_region_population: 200_000,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        hs_inputs: &[0, 1, 5, 9],
        hs_outputs: &[0, 5, 9],
        diegetic_signage: "COLD-CHAIN HUB 09",
    },
    // --- 5. Grid Power Plants & Substations (23..=25) ---
    BuildingProgramSpec {
        idx: 23,
        code: "PWR_NUCLEAR",
        sector: BuildingSector::PowerGrid,
        name: "Gen-III+ Twin Nuclear Plant (Tangential + EDGs)",
        min_tier: 7,
        max_tier: 7,
        clear_height_m: 46.0,
        floorplate_m2: 95_000.0,
        campus_site_m2: 3_500_000.0,
        power_mw: 2200.0,
        gross_water_m3_day: 128_071.0,
        water_reclaim_ratio: 0.0,
        min_region_population: 3_000_000,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        // Exact WCO HS-2022: 840130 UO2 Nuclear Fuel Assemblies (23) + 14 Steel + 16 Control ICs
        hs_inputs: &[23, 14, 16],
        hs_outputs: &[],
        diegetic_signage: "UNIT 1-2 | 2200 MWe",
    },
    BuildingProgramSpec {
        idx: 24,
        code: "PWR_HYDRO",
        sector: BuildingSector::PowerGrid,
        name: "Hydroelectric Arch Dam (V-Canyon L/H < 5)",
        min_tier: 6,
        max_tier: 7,
        clear_height_m: 24.0,
        floorplate_m2: 42_000.0,
        campus_site_m2: 1_800_000.0,
        power_mw: 480.0,
        gross_water_m3_day: 0.0,
        water_reclaim_ratio: 0.0,
        min_region_population: 500_000,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[14, 15],
        hs_outputs: &[],
        diegetic_signage: "CORDILLERA HYDRO 480MW",
    },
    BuildingProgramSpec {
        idx: 25,
        code: "PWR_SUBSTAT",
        sector: BuildingSector::PowerGrid,
        name: "345kV Regional HVDC / GIS Grid Substation",
        min_tier: 3,
        max_tier: 4,
        clear_height_m: 9.0,
        floorplate_m2: 4_200.0,
        campus_site_m2: 18_000.0,
        power_mw: -1.50,
        gross_water_m3_day: 0.5,
        water_reclaim_ratio: 0.0,
        min_region_population: 50_000,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[14, 16],
        hs_outputs: &[],
        diegetic_signage: "GRID SUBSTATION 345KV",
    },
    // --- 6. Mega Transit (26..=27) ---
    BuildingProgramSpec {
        idx: 26,
        code: "TRN_METRO",
        sector: BuildingSector::TransitMega,
        name: "Deep-Bore Metro Station (3-Tier + Twin TVS)",
        min_tier: 4,
        max_tier: 6,
        clear_height_m: 7.2,
        floorplate_m2: 4_800.0,
        campus_site_m2: 7_500.0,
        power_mw: -1.85,
        gross_water_m3_day: 22.0,
        water_reclaim_ratio: 0.0,
        min_region_population: 500_000,
        target_rt60_s: 1.40,
        max_nc_rating: 55,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[19, 5],
        hs_outputs: &[],
        diegetic_signage: "METRO LINE 2 EXPRESS",
    },
    BuildingProgramSpec {
        idx: 27,
        code: "TRN_AIRPORT",
        sector: BuildingSector::TransitMega,
        name: "International Airport (ICAO Code E, 24 km2)",
        min_tier: 6,
        max_tier: 7,
        clear_height_m: 16.5,
        floorplate_m2: 115_000.0,
        campus_site_m2: 24_000_000.0,
        power_mw: -34.00,
        gross_water_m3_day: 1_900.0,
        water_reclaim_ratio: 0.30,
        min_region_population: 2_000_000,
        target_rt60_s: 1.50,
        max_nc_rating: 48,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        // Exact WCO HS-2022: 271019 Jet-A1 Fuel (28), 880240 Aircraft (24), 5 Coffee, 9 Wine
        hs_inputs: &[28, 24, 5, 9],
        hs_outputs: &[],
        diegetic_signage: "TERMINAL 1 | GATE B14",
    },
    // --- 7. Report 44 Missing Vital Civil Organs: Health, Safety & Education (28..=32) ---
    BuildingProgramSpec {
        idx: 28,
        code: "CIV_HOSPITAL",
        sector: BuildingSector::CivicHealthSafety,
        name: "Level-1 Trauma Hospital, ICU & Helipad",
        min_tier: 4,
        max_tier: 7,
        clear_height_m: 4.0,
        floorplate_m2: 28_000.0,
        campus_site_m2: 65_000.0,
        power_mw: -4.80,
        gross_water_m3_day: 420.0,
        water_reclaim_ratio: 0.10,
        min_region_population: 120_000,
        target_rt60_s: 0.50,
        max_nc_rating: 28,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        hs_inputs: &[16, 15, 0],
        hs_outputs: &[],
        diegetic_signage: "TRAUMA CENTER | ER",
    },
    BuildingProgramSpec {
        idx: 29,
        code: "CIV_FIRE",
        sector: BuildingSector::CivicHealthSafety,
        name: "Municipal Fire & ARFF Rescue Station",
        min_tier: 2,
        max_tier: 5,
        clear_height_m: 5.5,
        floorplate_m2: 1_200.0,
        campus_site_m2: 2_800.0,
        power_mw: -0.14,
        gross_water_m3_day: 18.0,
        water_reclaim_ratio: 0.0,
        min_region_population: 15_000,
        target_rt60_s: 0.65,
        max_nc_rating: 38,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        hs_inputs: &[17, 14],
        hs_outputs: &[],
        diegetic_signage: "ENGINE CO. 12",
    },
    BuildingProgramSpec {
        idx: 30,
        code: "CIV_POLICE",
        sector: BuildingSector::CivicHealthSafety,
        name: "Civic Police Precinct & District Courthouse",
        min_tier: 3,
        max_tier: 6,
        clear_height_m: 4.5,
        floorplate_m2: 3_600.0,
        campus_site_m2: 6_500.0,
        power_mw: -0.45,
        gross_water_m3_day: 24.0,
        water_reclaim_ratio: 0.0,
        min_region_population: 40_000,
        target_rt60_s: 0.60,
        max_nc_rating: 30,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        hs_inputs: &[17, 19, 16],
        hs_outputs: &[],
        diegetic_signage: "DISTRICT COURT 04",
    },
    BuildingProgramSpec {
        idx: 31,
        code: "EDU_SCHOOL",
        sector: BuildingSector::CivicHealthSafety,
        name: "K-12 Public School & Gymnasium",
        min_tier: 2,
        max_tier: 4,
        clear_height_m: 3.4,
        floorplate_m2: 4_500.0,
        campus_site_m2: 14_000.0,
        power_mw: -0.32,
        gross_water_m3_day: 28.0,
        water_reclaim_ratio: 0.0,
        min_region_population: 8_000,
        target_rt60_s: 0.55,
        max_nc_rating: 32,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[19, 3, 8],
        hs_outputs: &[],
        diegetic_signage: "LYCEE NORD",
    },
    BuildingProgramSpec {
        idx: 32,
        code: "EDU_UNIV",
        sector: BuildingSector::CivicHealthSafety,
        name: "Research University & Cleanroom Labs",
        min_tier: 5,
        max_tier: 7,
        clear_height_m: 4.2,
        floorplate_m2: 65_000.0,
        campus_site_m2: 850_000.0,
        power_mw: -14.00,
        gross_water_m3_day: 1_200.0,
        water_reclaim_ratio: 0.25,
        min_region_population: 500_000,
        target_rt60_s: 0.65,
        max_nc_rating: 28,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[19, 16, 20],
        hs_outputs: &[19],
        diegetic_signage: "POLYTECHNIQUE LABS",
    },
    // --- 8. Report 44 Vital Water, Sanitation, Compute, Port & Spinning Peaker Organs (33..=37) ---
    BuildingProgramSpec {
        idx: 33,
        code: "UTL_WATER",
        sector: BuildingSector::WaterSanitationCompute,
        name: "Potable Water Treatment / Desalination Plant",
        min_tier: 4,
        max_tier: 7,
        clear_height_m: 8.5,
        floorplate_m2: 14_000.0,
        campus_site_m2: 180_000.0,
        power_mw: -12.00,
        gross_water_m3_day: 0.0,
        water_reclaim_ratio: 0.0,
        min_region_population: 80_000,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        hs_inputs: &[14, 15],
        hs_outputs: &[],
        diegetic_signage: "WATER WORKS 01",
    },
    BuildingProgramSpec {
        idx: 34,
        code: "UTL_SEWAGE",
        sector: BuildingSector::WaterSanitationCompute,
        name: "Wastewater Treatment & Biogas Reclaim Plant",
        min_tier: 4,
        max_tier: 7,
        clear_height_m: 7.0,
        floorplate_m2: 18_000.0,
        campus_site_m2: 320_000.0,
        power_mw: -6.50,
        gross_water_m3_day: 0.0,
        water_reclaim_ratio: 0.0,
        min_region_population: 80_000,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        hs_inputs: &[14, 15],
        hs_outputs: &[],
        diegetic_signage: "WRRF RECLAIM PLANT",
    },
    BuildingProgramSpec {
        idx: 35,
        code: "UTL_DATACTR",
        sector: BuildingSector::WaterSanitationCompute,
        name: "Hyperscale AI & Cloud Data Center (100 MWe)",
        min_tier: 6,
        max_tier: 7,
        clear_height_m: 6.0,
        floorplate_m2: 34_000.0,
        campus_site_m2: 220_000.0,
        power_mw: -100.00,
        gross_water_m3_day: 4_200.0,
        water_reclaim_ratio: 0.55,
        min_region_population: 2_000_000,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[16, 14],
        hs_outputs: &[],
        diegetic_signage: "DC-04 | 100 MWe AI",
    },
    BuildingProgramSpec {
        idx: 36,
        code: "TRN_SEAPORT",
        sector: BuildingSector::TransitMega,
        name: "Deep-Water Container Seaport & Refinery Terminal",
        min_tier: 5,
        max_tier: 7,
        clear_height_m: 42.0,
        floorplate_m2: 45_000.0,
        campus_site_m2: 8_500_000.0,
        power_mw: -22.00,
        gross_water_m3_day: 650.0,
        water_reclaim_ratio: 0.20,
        min_region_population: 1_000_000,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: true,
        hs_inputs: &[14, 15],
        hs_outputs: &[28, 26, 5, 9],
        diegetic_signage: "PORT BERTH 08 | STS",
    },
    BuildingProgramSpec {
        idx: 37,
        code: "PWR_PEAKER",
        sector: BuildingSector::PowerGrid,
        name: "Fast-Start Pumped-Storage / CCGT N-1 Peaker",
        min_tier: 5,
        max_tier: 7,
        clear_height_m: 18.0,
        floorplate_m2: 14_000.0,
        campus_site_m2: 180_000.0,
        power_mw: 420.0,
        gross_water_m3_day: 6_500.0,
        water_reclaim_ratio: 0.35,
        min_region_population: 500_000,
        target_rt60_s: 0.0,
        max_nc_rating: 0,
        requires_ns_solar_axis: false,
        requires_hygiene_or_sterile_split: false,
        hs_inputs: &[14, 15, 28],
        hs_outputs: &[],
        diegetic_signage: "PEAKER 420MW N-1",
    },
];

/// Compute canonical unique non-aliasing building count across all 38 valid programs.
pub const fn canonical_unique_building_count() -> u64 {
    let mut total = 0_u64;
    let mut i = 0;
    while i < BUILDING_PROGRAMS.len() {
        let p = &BUILDING_PROGRAMS[i];
        let tiers = (p.max_tier - p.min_tier + 1) as u64;
        // tiers * 16 styles * 8 wealth * 16 morph * 8 age * 32 bay_seed * 16 sku_profile
        total += tiers * 16 * 8 * 16 * 8 * 32 * 16;
        i += 1;
    }
    total
}

// ==============================================================================
// REPORT 44 + 45 HARD DOMAIN PHYSICS & CODE VERIFIERS
// ==============================================================================

/// Carnot cooling-tower evaporative water loss (`m³/day`) for a thermal power plant:
/// `Q_evap = (P_e * (1 - eta) / eta) * f_wet / L_v * 86400 / 1000`.
pub fn nuclear_cooling_evap_m3_day(
    electric_mw: f32,
    thermal_efficiency: f32,
    wet_fraction: f32,
) -> f32 {
    let waste_mwth = electric_mw * (1.0 - thermal_efficiency) / thermal_efficiency.max(0.10);
    let evap_kg_s = (waste_mwth * wet_fraction * 1_000_000.0) / 2_260_000.0;
    evap_kg_s * 86_400.0 / 1000.0
}

/// USBR hydroelectric discharge (`m³/s`) required for target electrical output (`MW`) at hydraulic
/// head (`m`) and turbine efficiency (`eta`, e.g., `0.90` for Francis turbines).
pub fn hydro_required_flow_m3_s(target_mw: f32, head_m: f32, turbine_eta: f32) -> f32 {
    (target_mw * 1_000_000.0) / (turbine_eta.max(0.5) * 1000.0 * 9.81 * head_m.max(1.0))
}

/// USBR Arch-Dam canyon siting check: arch dams transfer hydrostatic load into rock abutments
/// and require a narrow V-canyon (`crest_length / dam_height < 5.0`) and `head_m >= 45.0`.
pub fn arch_dam_canyon_feasible(crest_length_m: f32, dam_height_m: f32) -> bool {
    dam_height_m >= 45.0 && (crest_length_m / dam_height_m) < 5.0
}

/// ICAO Annex 14 `1:50` Runway Approach Obstacle Limitation Surface clearance (`m`) for a tall structure.
pub fn icao_min_approach_clearance_m(obstacle_height_m: f32) -> f32 {
    60.0 + obstacle_height_m * 50.0
}

/// UK Green Guide / SGSA stadium emergency evacuation clear exit width (`m`) for `8-minute` egress.
pub fn stadium_required_exit_width_m(seat_capacity: u32, max_evac_minutes: f32) -> f32 {
    let stepped_flow_pax_per_m_min = 73.0_f32;
    (seat_capacity as f32) / (max_evac_minutes.max(1.0) * stepped_flow_pax_per_m_min)
}

/// NFPA 130 deep-bore metro upward stair/escalator clear width (`m`) for `4-minute` platform clear.
pub fn metro_required_up_stair_width_m(platform_crush_pax: u32, max_clear_minutes: f32) -> f32 {
    let up_stair_flow_pax_per_m_min = 50.0_f32;
    (platform_crush_pax as f32) / (max_clear_minutes.max(1.0) * up_stair_flow_pax_per_m_min)
}

/// ISO 3382 background noise audit when a cultural venue sits within `60 m` of a deep-bore metro.
pub fn venue_metro_acoustic_nc(base_metro_nc: u8, has_elastomeric_box_in_box: bool) -> u8 {
    if has_elastomeric_box_in_box {
        base_metro_nc.saturating_sub(28)
    } else {
        base_metro_nc
    }
}

/// Single generating unit descriptor for NERC `TPL-001` N-1 single-contingency grid verification.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct GridGeneratorUnit {
    pub label: &'static str,
    pub capacity_mw: f32,
}

/// Result of a NERC `TPL-001` N-1 Regional Grid Closure Gate.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct RegionalGridN1Report {
    pub total_generation_mw: f32,
    pub total_demand_mw: f32,
    pub static_reserve_margin_pct: f32,
    pub largest_single_unit_mw: f32,
    pub post_n1_available_mw: f32,
    pub post_n1_margin_mw: f32,
    pub passes_static_15pct: bool,
    pub passes_nerc_n1: bool,
}

/// Verify both static (`>= 15%`) AND NERC `TPL-001` N-1 single-contingency survival
/// (`total_gen - max_single_unit >= total_demand`).
pub fn verify_regional_grid_n1(
    units: &[GridGeneratorUnit],
    total_demand_mw: f32,
) -> RegionalGridN1Report {
    let total_generation_mw: f32 = units.iter().map(|u| u.capacity_mw.max(0.0)).sum();
    let largest_single_unit_mw: f32 = units
        .iter()
        .map(|u| u.capacity_mw.max(0.0))
        .fold(0.0_f32, f32::max);
    let static_reserve_margin_pct = if total_demand_mw > 0.0 {
        ((total_generation_mw - total_demand_mw) / total_demand_mw) * 100.0
    } else {
        100.0
    };
    let post_n1_available_mw = (total_generation_mw - largest_single_unit_mw).max(0.0);
    let post_n1_margin_mw = post_n1_available_mw - total_demand_mw;
    RegionalGridN1Report {
        total_generation_mw,
        total_demand_mw,
        static_reserve_margin_pct,
        largest_single_unit_mw,
        post_n1_available_mw,
        post_n1_margin_mw,
        passes_static_15pct: static_reserve_margin_pct >= 15.0,
        passes_nerc_n1: post_n1_margin_mw >= 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sku_catalog::HS_FAMILIES;
    use std::collections::BTreeSet;

    #[test]
    fn building_genome_bit_layout_roundtrips_and_spans_nearly_one_billion_canonical_buildings() {
        let count = canonical_unique_building_count();
        assert!(
            count >= 900_000_000,
            "38 valid programs must span >= 900M unique canonical buildings, got {count}"
        );
        assert_eq!(BUILDING_PROGRAMS.len(), 38);

        let g = BuildingGenomeId::try_pack(
            1, // RES_HAUSS
            3, // tier 3
            CulturalStyle::HaussmannParisian as u8,
            5, // upper-middle wealth
            4, // courtyard O-plan
            2, // heritage shell + modern ground retail
            19,
            6, // Konbini ground tenant
        )
        .expect("valid Haussmann genome")
        .with_instance_id(42_017);

        assert_eq!(g.program_id(), 1);
        assert_eq!(g.tier_rarity(), 3);
        assert_eq!(g.cultural_style(), CulturalStyle::HaussmannParisian);
        assert_eq!(g.wealth_tier(), 5);
        assert_eq!(g.lot_morphology(), 4);
        assert_eq!(g.age_adaptive_reuse(), 2);
        assert_eq!(g.facade_bay_seed(), 19);
        assert_eq!(g.sku_tenant_profile(), 6);
        assert_eq!(g.instance_id(), 42_017);
        assert_eq!(g.spec().expect("spec").code, "RES_HAUSS");

        // Rejects invalid tier (Nuclear is tier 7..=7 only) and out-of-range program IDs!
        assert!(BuildingGenomeId::try_pack(23, 3, 0, 0, 0, 0, 0, 0).is_none());
        assert!(BuildingGenomeId::try_pack(38, 1, 0, 0, 0, 0, 0, 0).is_none());
    }

    #[test]
    fn all_38_programs_have_unique_codes_and_valid_wco_hs_2022_sku_references() {
        let mut codes = BTreeSet::new();
        for (i, p) in BUILDING_PROGRAMS.iter().enumerate() {
            assert_eq!(p.idx as usize, i);
            assert!(codes.insert(p.code), "duplicate program code {}", p.code);
            assert!(p.clear_height_m >= 2.4);
            assert!(p.campus_site_m2 >= p.floorplate_m2);
            for &hs_idx in p.hs_inputs.iter().chain(p.hs_outputs.iter()) {
                assert!(
                    (hs_idx as usize) < HS_FAMILIES.len(),
                    "Program {} references invalid HS family {}",
                    p.code,
                    hs_idx
                );
            }
        }
        // Verify Report 45 HS-2022 fixes explicitly!
        let fab = &BUILDING_PROGRAMS[19];
        assert_eq!(HS_FAMILIES[fab.hs_inputs[0] as usize].hs_code_6, "381800");
        assert_eq!(HS_FAMILIES[fab.hs_inputs[1] as usize].hs_code_6, "370790");
        assert_eq!(HS_FAMILIES[fab.hs_outputs[0] as usize].hs_code_6, "854231");

        let aero = &BUILDING_PROGRAMS[20];
        assert_eq!(HS_FAMILIES[aero.hs_outputs[0] as usize].hs_code_6, "880240");

        let nuc = &BUILDING_PROGRAMS[23];
        assert_eq!(HS_FAMILIES[nuc.hs_inputs[0] as usize].hs_code_6, "840130");

        let air = &BUILDING_PROGRAMS[27];
        assert_eq!(HS_FAMILIES[air.hs_inputs[0] as usize].hs_code_6, "271019");
        assert!(air.campus_site_m2 >= 20_000_000.0); // >= 20 km2 real international airport site
    }

    #[test]
    fn nerc_n1_contingency_catches_report43_blackout_and_passes_with_420mw_peaker() {
        let demand = 2_345.5;
        let poc_units = [
            GridGeneratorUnit {
                label: "Nuclear Unit 1",
                capacity_mw: 1100.0,
            },
            GridGeneratorUnit {
                label: "Nuclear Unit 2",
                capacity_mw: 1100.0,
            },
            GridGeneratorUnit {
                label: "Hydro Dam A",
                capacity_mw: 480.0,
            },
            GridGeneratorUnit {
                label: "Hydro Dam B",
                capacity_mw: 480.0,
            },
        ];
        let poc_rep = verify_regional_grid_n1(&poc_units, demand);
        assert!(poc_rep.passes_static_15pct);
        assert!(
            !poc_rep.passes_nerc_n1 && poc_rep.post_n1_margin_mw < -280.0,
            "Report 43 grid must fail N-1 with ~-285.5 MW blackout, got {:.1}",
            poc_rep.post_n1_margin_mw
        );

        let hardened_units = [
            GridGeneratorUnit {
                label: "Nuclear Unit 1",
                capacity_mw: 1100.0,
            },
            GridGeneratorUnit {
                label: "Nuclear Unit 2",
                capacity_mw: 1100.0,
            },
            GridGeneratorUnit {
                label: "Hydro Dam A",
                capacity_mw: 480.0,
            },
            GridGeneratorUnit {
                label: "Hydro Dam B",
                capacity_mw: 480.0,
            },
            GridGeneratorUnit {
                label: "Fast-Start Peaker",
                capacity_mw: 420.0,
            },
        ];
        let fixed_rep = verify_regional_grid_n1(&hardened_units, demand);
        assert!(fixed_rep.passes_nerc_n1);
        assert!(fixed_rep.post_n1_margin_mw > 130.0);
    }

    #[test]
    fn domain_physics_verifiers_enforce_carnot_usbr_icao_sgas_nfpa_and_acoustics() {
        let evap = nuclear_cooling_evap_m3_day(2200.0, 0.33, 0.75);
        assert!(evap > 125_000.0 && evap < 132_000.0, "got {evap}");

        let q = hydro_required_flow_m3_s(480.0, 120.0, 0.90);
        assert!(q > 450.0 && q < 456.0, "got {q}");
        assert!(arch_dam_canyon_feasible(420.0, 120.0));
        assert!(!arch_dam_canyon_feasible(1200.0, 120.0)); // Wide prairie fails arch-dam L/H < 5!

        let ols_m = icao_min_approach_clearance_m(140.0);
        assert!((ols_m - 7060.0).abs() < 1.0);

        assert!(stadium_required_exit_width_m(60_000, 8.0) > 102.0);
        assert!((metro_required_up_stair_width_m(1_800, 4.0) - 9.0).abs() < 0.01);

        // Symphony hall over metro fails without pads (NC-42 > 15) and passes with box-in-box (NC-14 <= 15)
        let symph = &BUILDING_PROGRAMS[13];
        assert!(venue_metro_acoustic_nc(42, false) > symph.max_nc_rating);
        assert!(venue_metro_acoustic_nc(42, true) <= symph.max_nc_rating);

        // Haussmann 1859 vertical taper: ground(4.2) > etage noble(3.6) > upper(3.2 > 2.9 > 2.4)
        let h = CulturalStyle::HaussmannParisian.storey_heights_m();
        assert_eq!(h, &[4.2, 2.5, 3.6, 3.2, 2.9, 2.4]);
    }
}
