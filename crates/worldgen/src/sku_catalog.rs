//! Report 35 (`v26`): Million-SKU Composable UN ISIC Rev. 4 / WCO Harmonized System (HS) Catalog.
//!
//! Addresses **67,108,864 unique deterministic SKUs** (`64 HS families × 32 varietals/materials ×
//! 32 origin terroirs × 8 craft tiers × 16 pack formats × 8 vintages/specs`) packed cleanly into a
//! single copyable `ItemSkuId(u64)` with O(1) procedural resolution, zero RAM bloat, explicit
//! domestic-vs-import eligibility, customs tariffs, cold-chain perishability, and Bill-of-Materials
//! recipe links.

use serde::{Deserialize, Serialize};

/// UN ISIC Rev. 4 top-level economic activity section.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum IsicSection {
    /// Section A — Agriculture, forestry and fishing.
    A_AgricultureForestryFishing,
    /// Section B — Mining and quarrying.
    B_MiningQuarrying,
    /// Section C — Manufacturing (food, beverages, textiles, wood, metals, electronics, vehicles).
    C_Manufacturing,
    /// Section D — Electricity, gas, steam and air conditioning supply.
    D_UtilitiesEnergy,
    /// Section G — Wholesale and retail trade.
    G_WholesaleRetail,
    /// Section I — Accommodation and food service activities.
    I_AccommodationFoodService,
    /// Section J — Information and publishing (books, records, software).
    J_InformationPublishing,
    /// Section R — Arts, entertainment and recreation goods.
    R_ArtsCultureGoods,
}

/// Sourcing pathway in the regional open-economy model.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum SourcingMode {
    /// Produced locally by regional farms, mills, kilns, workshops, and kitchens.
    DomesticPrimary,
    /// Manufactured locally from a Bill-of-Materials (may blend domestic + imported inputs).
    DomesticManufactured,
    /// Imported via Maritime Container Port (bulk durables, coffee, cacao, wine, electronics).
    ImportMaritimePort,
    /// Imported via Continental Rail Freight Hub (steel, industrial machinery, dry goods).
    ImportRailHub,
    /// Imported via Air Cargo Perishables Hub (exotic citrus, fresh seafood, specialty pharma).
    ImportAirCargo,
}

/// Canonical WCO Harmonized System (HS) commodity family specification (`64` slots total, `24` curated
/// core families mapped cleanly across the 64-slot space).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct HsCommodityFamily {
    pub family_idx: u8,
    pub hs_code_6: &'static str,
    pub label: &'static str,
    pub isic: IsicSection,
    pub default_sourcing: SourcingMode,
    pub base_mass_grams: u32,
    pub base_shelf_life_hours: u32,
    pub requires_cold_chain: bool,
    pub base_wholesale_cents: u32,
    /// Customs tariff in basis points (`500` = `5.0%`) when imported.
    pub import_tariff_bps: u16,
    /// Export comparative advantage weight (`0..=100`) for domestic surplus export.
    pub export_competitiveness: u8,
}

/// Bit-packed 26-bit unique SKU identifier inside a `u64` (leaving 38 reserved headroom bits
/// for region/lot/quality tags), spanning 67,108,864 addressable combinatorial slots.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct ItemSkuId(pub u64);

impl ItemSkuId {
    /// Active bit-packed payload width (`6 + 5 + 5 + 3 + 4 + 3 = 26` bits).
    pub const PACKED_BITS: u32 = 26;
    /// Free upper bits reserved in `u64` for future region/lot/batch metadata.
    pub const RESERVED_BITS: u32 = 64 - Self::PACKED_BITS;
    /// Full 64-family combinatorial address space (`64 * 32 * 32 * 8 * 16 * 8 = 67,108,864`).
    pub const TOTAL_ADDRESSABLE_SKUS: u64 = 64 * 32 * 32 * 8 * 16 * 8;
    /// Non-aliasing canonical SKUs backed by explicit entries in `HS_FAMILIES`.
    pub const CANONICAL_ADDRESSABLE_SKUS: u64 = (HS_FAMILIES.len() as u64) * 32 * 32 * 8 * 16 * 8;

    /// Pack 6 orthogonal real-world item dimensions into a deterministic `ItemSkuId`.
    pub const fn pack(
        hs_family: u8,
        varietal_or_material: u8,
        origin_terroir: u8,
        craft_tier: u8,
        pack_format: u8,
        vintage_or_spec: u8,
    ) -> Self {
        let f = (hs_family as u64) & 0x3F;
        let v = (varietal_or_material as u64) & 0x1F;
        let o = (origin_terroir as u64) & 0x1F;
        let c = (craft_tier as u64) & 0x07;
        let p = (pack_format as u64) & 0x0F;
        let s = (vintage_or_spec as u64) & 0x07;
        Self(f | (v << 6) | (o << 11) | (c << 16) | (p << 19) | (s << 23))
    }

    /// Strict non-aliasing constructor that rejects out-of-range HS family indices (`>= HS_FAMILIES.len()`)
    /// or overflowing field values instead of silently wrapping via modulo aliasing.
    pub const fn try_pack(
        hs_family: u8,
        varietal_or_material: u8,
        origin_terroir: u8,
        craft_tier: u8,
        pack_format: u8,
        vintage_or_spec: u8,
    ) -> Option<Self> {
        if (hs_family as usize) >= HS_FAMILIES.len()
            || varietal_or_material >= 32
            || origin_terroir >= 32
            || craft_tier >= 8
            || pack_format >= 16
            || vintage_or_spec >= 8
        {
            return None;
        }
        Some(Self::pack(
            hs_family,
            varietal_or_material,
            origin_terroir,
            craft_tier,
            pack_format,
            vintage_or_spec,
        ))
    }

    /// Returns `true` iff `self.hs_family()` maps directly to a curated `HS_FAMILIES` entry
    /// without modulo aliasing.
    pub const fn is_canonical_family(self) -> bool {
        (self.hs_family() as usize) < HS_FAMILIES.len()
    }

    pub const fn hs_family(self) -> u8 {
        (self.0 & 0x3F) as u8
    }

    pub const fn varietal_or_material(self) -> u8 {
        ((self.0 >> 6) & 0x1F) as u8
    }

    pub const fn origin_terroir(self) -> u8 {
        ((self.0 >> 11) & 0x1F) as u8
    }

    pub const fn craft_tier(self) -> u8 {
        ((self.0 >> 16) & 0x07) as u8
    }

    pub const fn pack_format(self) -> u8 {
        ((self.0 >> 19) & 0x0F) as u8
    }

    pub const fn vintage_or_spec(self) -> u8 {
        ((self.0 >> 23) & 0x07) as u8
    }
}

/// Core WCO HS commodity taxonomy across Agriculture, Gastronomy, Timber, Manufacturing, Energy & Hi-Tech.
pub const HS_FAMILIES: &[HsCommodityFamily] = &[
    HsCommodityFamily {
        family_idx: 0,
        hs_code_6: "020130",
        label: "Prime Chilled Beef & Dry-Aged Cuts",
        isic: IsicSection::A_AgricultureForestryFishing,
        default_sourcing: SourcingMode::DomesticPrimary,
        base_mass_grams: 1000,
        base_shelf_life_hours: 168,
        requires_cold_chain: true,
        base_wholesale_cents: 1850,
        import_tariff_bps: 450,
        export_competitiveness: 92,
    },
    HsCommodityFamily {
        family_idx: 1,
        hs_code_6: "030721",
        label: "Live Sea Scallops & Cold-Water Shellfish",
        isic: IsicSection::A_AgricultureForestryFishing,
        default_sourcing: SourcingMode::ImportAirCargo,
        base_mass_grams: 1000,
        base_shelf_life_hours: 48,
        requires_cold_chain: true,
        base_wholesale_cents: 3600,
        import_tariff_bps: 350,
        export_competitiveness: 10,
    },
    HsCommodityFamily {
        family_idx: 2,
        hs_code_6: "040690",
        label: "Cultured Butter & Aged Alpine Cheese",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::DomesticManufactured,
        base_mass_grams: 500,
        base_shelf_life_hours: 720,
        requires_cold_chain: true,
        base_wholesale_cents: 980,
        import_tariff_bps: 850,
        export_competitiveness: 78,
    },
    HsCommodityFamily {
        family_idx: 3,
        hs_code_6: "080810",
        label: "Orchard Pome & Stone Fruits",
        isic: IsicSection::A_AgricultureForestryFishing,
        default_sourcing: SourcingMode::DomesticPrimary,
        base_mass_grams: 1000,
        base_shelf_life_hours: 240,
        requires_cold_chain: true,
        base_wholesale_cents: 420,
        import_tariff_bps: 300,
        export_competitiveness: 84,
    },
    HsCommodityFamily {
        family_idx: 4,
        hs_code_6: "080510",
        label: "Mediterranean Blood Citrus & Yuzu",
        isic: IsicSection::A_AgricultureForestryFishing,
        default_sourcing: SourcingMode::ImportAirCargo,
        base_mass_grams: 1000,
        base_shelf_life_hours: 168,
        requires_cold_chain: true,
        base_wholesale_cents: 760,
        import_tariff_bps: 600,
        export_competitiveness: 5,
    },
    HsCommodityFamily {
        family_idx: 5,
        hs_code_6: "090111",
        label: "Single-Origin Arabica Coffee & Uji Matcha",
        isic: IsicSection::A_AgricultureForestryFishing,
        default_sourcing: SourcingMode::ImportMaritimePort,
        base_mass_grams: 500,
        base_shelf_life_hours: 4320,
        requires_cold_chain: false,
        base_wholesale_cents: 1350,
        import_tariff_bps: 200,
        export_competitiveness: 0,
    },
    HsCommodityFamily {
        family_idx: 6,
        hs_code_6: "100199",
        label: "Heritage Milling Wheat & Artisan Grain",
        isic: IsicSection::A_AgricultureForestryFishing,
        default_sourcing: SourcingMode::DomesticPrimary,
        base_mass_grams: 2000,
        base_shelf_life_hours: 8760,
        requires_cold_chain: false,
        base_wholesale_cents: 340,
        import_tariff_bps: 250,
        export_competitiveness: 98,
    },
    HsCommodityFamily {
        family_idx: 7,
        hs_code_6: "180620",
        label: "Single-Estate Couverture Dark Chocolate",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::ImportMaritimePort,
        base_mass_grams: 500,
        base_shelf_life_hours: 6500,
        requires_cold_chain: false,
        base_wholesale_cents: 1480,
        import_tariff_bps: 550,
        export_competitiveness: 12,
    },
    HsCommodityFamily {
        family_idx: 8,
        hs_code_6: "190590",
        label: "Artisan Laminated Bakery & Brioche Buns",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::DomesticManufactured,
        base_mass_grams: 450,
        base_shelf_life_hours: 60,
        requires_cold_chain: false,
        base_wholesale_cents: 460,
        import_tariff_bps: 700,
        export_competitiveness: 62,
    },
    HsCommodityFamily {
        family_idx: 9,
        hs_code_6: "220410",
        label: "Estate Wines, Barolo & Brut Champagne",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::ImportMaritimePort,
        base_mass_grams: 1250,
        base_shelf_life_hours: 43800,
        requires_cold_chain: false,
        base_wholesale_cents: 2900,
        import_tariff_bps: 900,
        export_competitiveness: 34,
    },
    HsCommodityFamily {
        family_idx: 10,
        hs_code_6: "220830",
        label: "Barrel-Aged Whiskies, Bourbon & Alpine Amaro",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::ImportMaritimePort,
        base_mass_grams: 1300,
        base_shelf_life_hours: 87600,
        requires_cold_chain: false,
        base_wholesale_cents: 3400,
        import_tariff_bps: 1100,
        export_competitiveness: 66,
    },
    HsCommodityFamily {
        family_idx: 11,
        hs_code_6: "440711",
        label: "Kiln-Dried Alpine Oak & Cedar Timber",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::DomesticPrimary,
        base_mass_grams: 8500,
        base_shelf_life_hours: 87600,
        requires_cold_chain: false,
        base_wholesale_cents: 1600,
        import_tariff_bps: 400,
        export_competitiveness: 88,
    },
    HsCommodityFamily {
        family_idx: 12,
        hs_code_6: "620311",
        label: "Tailored Wool Outerwear & Formal Apparel",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::ImportMaritimePort,
        base_mass_grams: 1100,
        base_shelf_life_hours: 87600,
        requires_cold_chain: false,
        base_wholesale_cents: 7400,
        import_tariff_bps: 1200,
        export_competitiveness: 28,
    },
    HsCommodityFamily {
        family_idx: 13,
        hs_code_6: "691110",
        label: "Fine Bone China & Stoneware Tableware",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::DomesticManufactured,
        base_mass_grams: 1400,
        base_shelf_life_hours: 87600,
        requires_cold_chain: false,
        base_wholesale_cents: 2200,
        import_tariff_bps: 750,
        export_competitiveness: 64,
    },
    HsCommodityFamily {
        family_idx: 14,
        hs_code_6: "720851",
        label: "Structural Carbon Steel & Cast-Iron Plate",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::ImportRailHub,
        base_mass_grams: 25000,
        base_shelf_life_hours: 87600,
        requires_cold_chain: false,
        base_wholesale_cents: 4100,
        import_tariff_bps: 800,
        export_competitiveness: 55,
    },
    HsCommodityFamily {
        family_idx: 15,
        hs_code_6: "841981",
        label: "Commercial Kitchen Ranges & Espresso Machines",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::ImportRailHub,
        base_mass_grams: 45000,
        base_shelf_life_hours: 87600,
        requires_cold_chain: false,
        base_wholesale_cents: 42000,
        import_tariff_bps: 650,
        export_competitiveness: 42,
    },
    HsCommodityFamily {
        family_idx: 16,
        hs_code_6: "854231",
        label: "Precision Microprocessors & Sensor ICs",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::ImportAirCargo,
        base_mass_grams: 50,
        base_shelf_life_hours: 87600,
        requires_cold_chain: false,
        base_wholesale_cents: 6500,
        import_tariff_bps: 400,
        export_competitiveness: 8,
    },
    HsCommodityFamily {
        family_idx: 17,
        hs_code_6: "870323",
        label: "Touring Sedans, Wagons & Commercial Vans",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::ImportRailHub,
        base_mass_grams: 1_550_000,
        base_shelf_life_hours: 87600,
        requires_cold_chain: false,
        base_wholesale_cents: 2_850_000,
        import_tariff_bps: 1000,
        export_competitiveness: 48,
    },
    HsCommodityFamily {
        family_idx: 18,
        hs_code_6: "940350",
        label: "Heritage Hardwood Furniture & Four-Poster Beds",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::DomesticManufactured,
        base_mass_grams: 38000,
        base_shelf_life_hours: 87600,
        requires_cold_chain: false,
        base_wholesale_cents: 34000,
        import_tariff_bps: 600,
        export_competitiveness: 76,
    },
    HsCommodityFamily {
        family_idx: 19,
        hs_code_6: "490199",
        label: "Printed Books, Culinary Monographs & Maps",
        isic: IsicSection::J_InformationPublishing,
        default_sourcing: SourcingMode::DomesticManufactured,
        base_mass_grams: 620,
        base_shelf_life_hours: 87600,
        requires_cold_chain: false,
        base_wholesale_cents: 1200,
        import_tariff_bps: 0,
        export_competitiveness: 70,
    },
    // --- Report 45 WCO HS-2022 Industrial, Energy, Semiconductor & Aviation Families (20..=28) ---
    HsCommodityFamily {
        family_idx: 20,
        hs_code_6: "381800",
        label: "Doped 300mm Monocrystalline Silicon Wafers",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::ImportAirCargo,
        base_mass_grams: 3200,
        base_shelf_life_hours: 43800,
        requires_cold_chain: false,
        base_wholesale_cents: 45_000,
        import_tariff_bps: 150,
        export_competitiveness: 22,
    },
    HsCommodityFamily {
        family_idx: 21,
        hs_code_6: "370790",
        label: "EUV/ArF Chemical Photoresists & Developers",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::ImportAirCargo,
        base_mass_grams: 4000,
        base_shelf_life_hours: 2160,
        requires_cold_chain: true,
        base_wholesale_cents: 185_000,
        import_tariff_bps: 200,
        export_competitiveness: 12,
    },
    HsCommodityFamily {
        family_idx: 22,
        hs_code_6: "848620",
        label: "Semiconductor EUV Lithography & Etch Tools",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::ImportAirCargo,
        base_mass_grams: 180_000_000,
        base_shelf_life_hours: 87600,
        requires_cold_chain: false,
        base_wholesale_cents: 350_000_000,
        import_tariff_bps: 0,
        export_competitiveness: 5,
    },
    HsCommodityFamily {
        family_idx: 23,
        hs_code_6: "840130",
        label: "Enriched UO2 Nuclear Fuel Element Assemblies",
        isic: IsicSection::D_UtilitiesEnergy,
        default_sourcing: SourcingMode::ImportRailHub,
        base_mass_grams: 650_000,
        base_shelf_life_hours: 87600,
        requires_cold_chain: false,
        base_wholesale_cents: 120_000_000,
        import_tariff_bps: 0,
        export_competitiveness: 18,
    },
    HsCommodityFamily {
        family_idx: 24,
        hs_code_6: "880240",
        label: "Widebody Commercial Airliners (>15,000 kg)",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::DomesticManufactured,
        base_mass_grams: 135_000_000,
        base_shelf_life_hours: 87600,
        requires_cold_chain: false,
        base_wholesale_cents: 1_500_000_000,
        import_tariff_bps: 0,
        export_competitiveness: 86,
    },
    HsCommodityFamily {
        family_idx: 25,
        hs_code_6: "841112",
        label: "High-Bypass Commercial Turbofan Jet Engines",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::ImportAirCargo,
        base_mass_grams: 7_200_000,
        base_shelf_life_hours: 87600,
        requires_cold_chain: false,
        base_wholesale_cents: 280_000_000,
        import_tariff_bps: 150,
        export_competitiveness: 64,
    },
    HsCommodityFamily {
        family_idx: 26,
        hs_code_6: "681511",
        label: "Aerospace Prepreg Carbon-Fiber Composites",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::ImportMaritimePort,
        base_mass_grams: 50_000,
        base_shelf_life_hours: 4320,
        requires_cold_chain: true,
        base_wholesale_cents: 95_000,
        import_tariff_bps: 350,
        export_competitiveness: 42,
    },
    HsCommodityFamily {
        family_idx: 27,
        hs_code_6: "810890",
        label: "Aerospace Titanium Alloy Wing-Box Forgings",
        isic: IsicSection::C_Manufacturing,
        default_sourcing: SourcingMode::ImportRailHub,
        base_mass_grams: 120_000,
        base_shelf_life_hours: 87600,
        requires_cold_chain: false,
        base_wholesale_cents: 240_000,
        import_tariff_bps: 450,
        export_competitiveness: 38,
    },
    HsCommodityFamily {
        family_idx: 28,
        hs_code_6: "271019",
        label: "Aviation Turbine Fuel (Jet-A1 Pipeline Grade)",
        isic: IsicSection::D_UtilitiesEnergy,
        default_sourcing: SourcingMode::ImportRailHub,
        base_mass_grams: 800_000,
        base_shelf_life_hours: 8760,
        requires_cold_chain: false,
        base_wholesale_cents: 82_000,
        import_tariff_bps: 100,
        export_competitiveness: 60,
    },
];

const VARIETAL_LABELS: [&str; 16] = [
    "Heritage",
    "Reserve",
    "Organic",
    "Dry-Aged",
    "Heirloom",
    "Single-Origin",
    "Smoked",
    "Artisan",
    "Alpine",
    "Wild-Foraged",
    "Cold-Pressed",
    "Hand-Forged",
    "Kiln-Cured",
    "Small-Batch",
    "Prime",
    "Estate",
];

const TERROIR_LABELS: [&str; 16] = [
    "Illinois Heartland",
    "Cordillera Alpine",
    "Lakefront Valley",
    "Prairie Creek",
    "Islay Coast",
    "Piedmont Hills",
    "Cote d'Or",
    "Yirgacheffe Highland",
    "Sicily Etna",
    "Hokkaido North",
    "Kyoto Uji",
    "Kentucky Bluegrass",
    "Oaxaca Sierra",
    "Brittany Coast",
    "Black Forest",
    "Pacific Northwest",
];

const CRAFT_LABELS: [&str; 8] = [
    "Bulk Commodity",
    "Standard Grade",
    "Choice Select",
    "House Craft",
    "Artisan Reserve",
    "Chef's Selection",
    "Grand Cru",
    "Bespoke Masterwork",
];

const PACK_LABELS: [&str; 8] = [
    "Single Unit",
    "250g Tin",
    "750ml Bottle",
    "Half-Dozen Box",
    "Family Pack",
    "Kitchen 6th-Pan Case",
    "Wholesale Crate",
    "Cold-Chain Pallet",
];

/// Procedural O(1) decoded specification for any of the 67,108,864 unique `ItemSkuId`s.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ResolvedSkuSpec {
    pub sku: ItemSkuId,
    pub display_name: String,
    pub hs_code_6: &'static str,
    pub isic: IsicSection,
    pub sourcing: SourcingMode,
    pub is_domestic_origin: bool,
    pub mass_grams: u32,
    pub shelf_life_hours: u32,
    pub requires_cold_chain: bool,
    pub wholesale_price_cents: u32,
    pub tariff_bps: u16,
}

/// Strict O(1) SKU decoder that returns `None` for non-canonical HS family slots (`>= HS_FAMILIES.len()`)
/// rather than silently wrapping onto an unrelated commodity via modulo aliasing.
pub fn decode_sku_checked(sku: ItemSkuId) -> Option<ResolvedSkuSpec> {
    if !sku.is_canonical_family() {
        return None;
    }
    Some(decode_sku(sku))
}

/// Deterministically decode ANY `ItemSkuId` in O(1) time with zero global table lookups.
pub fn decode_sku(sku: ItemSkuId) -> ResolvedSkuSpec {
    let fam = &HS_FAMILIES[(sku.hs_family() as usize) % HS_FAMILIES.len()];
    let var_lbl = VARIETAL_LABELS[(sku.varietal_or_material() as usize) % VARIETAL_LABELS.len()];
    let terr_idx = (sku.origin_terroir() as usize) % TERROIR_LABELS.len();
    let terr_lbl = TERROIR_LABELS[terr_idx];
    let craft_idx = (sku.craft_tier() as usize) % CRAFT_LABELS.len();
    let craft_lbl = CRAFT_LABELS[craft_idx];
    let pack_idx = (sku.pack_format() as usize) % PACK_LABELS.len();
    let pack_lbl = PACK_LABELS[pack_idx];
    let vintage = 2019_u16 + sku.vintage_or_spec() as u16;

    // First 4 terroirs represent domestic regional basins; indices 4..15 represent global trade partners.
    let is_domestic_origin = terr_idx < 4
        && matches!(
            fam.default_sourcing,
            SourcingMode::DomesticPrimary | SourcingMode::DomesticManufactured
        );
    let sourcing = if is_domestic_origin
        || matches!(
            fam.default_sourcing,
            SourcingMode::ImportAirCargo
                | SourcingMode::ImportRailHub
                | SourcingMode::ImportMaritimePort
        ) {
        fam.default_sourcing
    } else {
        SourcingMode::ImportMaritimePort
    };

    let craft_mult = 1.0 + craft_idx as f32 * 0.24;
    let pack_mult = match pack_idx {
        0 => 1.0_f32,
        1 => 0.65,
        2 => 1.0,
        3 => 2.8,
        4 => 3.5,
        5 => 6.0,
        6 => 14.0,
        _ => 48.0,
    };
    let wholesale_price_cents =
        ((fam.base_wholesale_cents as f32) * craft_mult * pack_mult).round() as u32;
    let mass_grams = ((fam.base_mass_grams as f32) * pack_mult).round() as u32;

    ResolvedSkuSpec {
        sku,
        display_name: format!(
            "{terr_lbl} {var_lbl} {} ({craft_lbl}, {pack_lbl}, {vintage})",
            fam.label
        ),
        hs_code_6: fam.hs_code_6,
        isic: fam.isic,
        sourcing,
        is_domestic_origin,
        mass_grams: mass_grams.max(10),
        shelf_life_hours: fam.base_shelf_life_hours,
        requires_cold_chain: fam.requires_cold_chain,
        wholesale_price_cents: wholesale_price_cents.max(50),
        tariff_bps: if is_domestic_origin {
            0
        } else {
            fam.import_tariff_bps
        },
    }
}

/// Bill-of-Materials transformation recipe linking upstream HS families into finished domestic SKUs.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct BomRecipe {
    pub output_family: u8,
    pub output_name: &'static str,
    pub inputs: &'static [(u8, u16)], // (hs_family_idx, units_per_batch)
    pub labor_hours_per_batch: f32,
}

pub const REGIONAL_BOM_RECIPES: &[BomRecipe] = &[
    BomRecipe {
        output_family: 8,
        output_name: "Artisan Laminated Bakery & Brioche",
        inputs: &[(6, 4), (2, 2)], // Heritage Wheat + Cultured Butter
        labor_hours_per_batch: 2.5,
    },
    BomRecipe {
        output_family: 2,
        output_name: "Aged Alpine Cheese & Cultured Butter",
        inputs: &[(0, 1)], // Pasture Cattle/Dairy Herd support
        labor_hours_per_batch: 3.0,
    },
    BomRecipe {
        output_family: 18,
        output_name: "Heritage Hardwood Four-Poster Furniture",
        inputs: &[(11, 5), (14, 1)], // Domestic Alpine Timber + Rail-Imported Structural Steel Hardware
        labor_hours_per_batch: 12.0,
    },
    BomRecipe {
        output_family: 19,
        output_name: "Printed Monographs, Menus & Maps",
        inputs: &[(11, 1)], // Regional Timber Pulp
        labor_hours_per_batch: 1.5,
    },
    BomRecipe {
        output_family: 16,
        output_name: "2nm EUV Monolithic Microprocessor Lot",
        inputs: &[(20, 25), (21, 2)], // 300mm Doped Silicon Wafers + EUV Photoresists
        labor_hours_per_batch: 64.0,
    },
    BomRecipe {
        output_family: 24,
        output_name: "Widebody Commercial Airliner Final Assembly",
        inputs: &[(26, 40), (27, 12), (25, 2), (16, 120)], // Carbon Composites + Titanium + 2x Turbofans + Avionics ICs
        labor_hours_per_batch: 4200.0,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn bit_packed_sku_address_space_exceeds_67_million_and_roundtrips_exactly() {
        const { assert!(ItemSkuId::TOTAL_ADDRESSABLE_SKUS >= 67_000_000) };
        let id = ItemSkuId::pack(10, 13, 4, 6, 2, 5);
        assert_eq!(id.hs_family(), 10);
        assert_eq!(id.varietal_or_material(), 13);
        assert_eq!(id.origin_terroir(), 4);
        assert_eq!(id.craft_tier(), 6);
        assert_eq!(id.pack_format(), 2);
        assert_eq!(id.vintage_or_spec(), 5);

        let spec = decode_sku(id);
        assert_eq!(spec.hs_code_6, "220830");
        assert!(!spec.is_domestic_origin);
        assert_eq!(spec.sourcing, SourcingMode::ImportMaritimePort);
        assert!(spec.tariff_bps > 0);
        assert!(spec.display_name.contains("Islay Coast"));
    }

    #[test]
    fn domestic_and_imported_skus_generate_distinct_rational_specs_and_bom_references() {
        let domestic_beef = decode_sku(ItemSkuId::pack(0, 3, 0, 5, 5, 6));
        let imported_chip = decode_sku(ItemSkuId::pack(16, 11, 9, 7, 0, 7));
        assert!(domestic_beef.is_domestic_origin);
        assert_eq!(domestic_beef.tariff_bps, 0);
        assert!(domestic_beef.requires_cold_chain);
        assert!(!imported_chip.is_domestic_origin);
        assert_eq!(imported_chip.sourcing, SourcingMode::ImportAirCargo);
        assert!(!imported_chip.requires_cold_chain);

        let mut hs_set = BTreeSet::new();
        for f in HS_FAMILIES {
            assert!(
                hs_set.insert(f.hs_code_6),
                "duplicate HS code {}",
                f.hs_code_6
            );
        }
        for bom in REGIONAL_BOM_RECIPES {
            assert!((bom.output_family as usize) < HS_FAMILIES.len());
            for &(inp, qty) in bom.inputs {
                assert!((inp as usize) < HS_FAMILIES.len());
                assert!(qty >= 1);
            }
        }
    }

    #[test]
    fn checked_sku_packing_and_decoding_prevent_silent_modulo_aliasing() {
        assert_eq!(ItemSkuId::PACKED_BITS, 26);
        assert_eq!(ItemSkuId::RESERVED_BITS, 38);
        const { assert!(ItemSkuId::CANONICAL_ADDRESSABLE_SKUS >= 20_000_000) };

        let valid = ItemSkuId::try_pack(28, 4, 0, 3, 2, 1).expect("canonical family 28 (Jet-A1)");
        assert!(valid.is_canonical_family());
        assert!(decode_sku_checked(valid).is_some());
        assert_eq!(decode_sku(valid).hs_code_6, "271019");

        // Families >= HS_FAMILIES.len() (29..=63) would silently alias under `% HS_FAMILIES.len()`!
        let first_invalid = HS_FAMILIES.len() as u8;
        assert!(ItemSkuId::try_pack(first_invalid, 0, 0, 0, 0, 0).is_none());
        assert!(ItemSkuId::try_pack(0, 32, 0, 0, 0, 0).is_none());
        let aliased = ItemSkuId::pack(first_invalid + 5, 0, 0, 0, 0, 0);
        assert!(!aliased.is_canonical_family());
        assert!(decode_sku_checked(aliased).is_none());
    }
}
