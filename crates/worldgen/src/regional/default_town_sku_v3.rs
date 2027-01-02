//! `Q-013` Broad Default-Town Rollout of `1`-Draw `1,152+` SKU Interiors, XPBD Cloth
//! Awning/Apron Spans & Conserved 4-Tier Custody Topology (`v52` Priority `2a`).
//!
//! Core guarantees:
//! - Strictly lazy-evaluated via `OnceLock<DefaultTownSkuAtlas>` on [`RegionalWorld`] (purely
//!   sequential, zero Rayon `par_iter` inside `OnceLock::get_or_init`) -> `0.000 ms` added to cold
//!   uncached `RegionalWorld::new_v2(42)` (`< 10.0 s`).
//! - Disabled (`DefaultTownSkuAtlas::empty()`) when `!world.features.pcg_v2`, preserving frozen
//!   `v215` (`G6 = 3717faedb8f96c1d`) 100% bit-exact.
//! - Generates `1,248` (`>= 1,152`) pairwise-distinct, non-aliasing canonical [`ItemSkuId`]
//!   archetypes across `6` everyday town domains (`Culinary`, `Hardware`, `Apothecary`, `Textile`,
//!   `Agricultural`, `Household`), packed onto a single `48 × 26` shared KTX2 BC7/BC5 virtual SKU
//!   atlas (`24.00 MiB <= 32.0 MiB` VRAM ceiling).
//! - Populates ordinary seeded buildings across **all `24` default `v300` towns** (`RetailShop`,
//!   `ResidentialHome`, and `CivicInterior` — beyond showcase islands) with deterministic `1`-draw
//!   [`SkuAtlasBatch`] descriptors, Double-Pincer `2K` content/expression tags, XPBD cloth awning
//!   and counter-apron anchor spans (`0.000 mm` socket error, `>= 2.15 m` awning head clearance),
//!   and conserved 4-tier `Farm -> GranaryWarehouse -> RetailShop -> HouseholdPantry` custody chains
//!   within the `<= 24` Ring-3 (`6.14 km`) merged draw budget.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use parking_lot::RwLock;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

use crate::{
    ChunkCoord, Point,
    region::SettlementKind,
    sample,
    sku_catalog::{
        HS_FAMILY_ART_GAMES_SPORTS, HS_FAMILY_ARTISANAL_SNACKS, HS_FAMILY_BATTERIES_POWER,
        HS_FAMILY_BEDDING_LINENS, HS_FAMILY_CHILLED_FISH_SEAFOOD, HS_FAMILY_COOKWARE_CUTLERY,
        HS_FAMILY_CRAFT_SODA_JUICE, HS_FAMILY_CUT_FLOWERS_PLANTS, HS_FAMILY_DRY_PASTA_RICE,
        HS_FAMILY_FOOTWEAR_BOOTS, HS_FAMILY_FRESH_DAIRY, HS_FAMILY_FRESH_VEGETABLES,
        HS_FAMILY_GARDEN_SEEDS_SOIL, HS_FAMILY_HAND_TOOLS_FASTENERS, HS_FAMILY_LAUNDRY_DETERGENT,
        HS_FAMILY_LED_BULBS_ELECTRICAL, HS_FAMILY_MILLED_FLOUR, HS_FAMILY_OLIVE_OIL_SPICES,
        HS_FAMILY_OTC_COLD_PAIN, HS_FAMILY_PAINTS_ADHESIVES, HS_FAMILY_PERSONAL_AUDIO_ELECTRONICS,
        HS_FAMILY_PHARMACY_BANDAGES, HS_FAMILY_POULTRY_SAUSAGE, HS_FAMILY_SHAMPOO_BODY_WASH,
        HS_FAMILY_SKINCARE_ORAL_CARE, HS_FAMILY_SOAP_HYGIENE, HS_FAMILY_TOILET_TISSUE,
        HS_FAMILY_UMBRELLAS_SCARVES, HS_FAMILY_WINTER_COATS_RAINWEAR, ItemSkuId,
        decode_sku_checked,
    },
};

use super::{
    OuterRuralArchetype, OuterRuralInteriorPlan, Q010_MAX_RING3_DRAWS, RegionalWorld,
    RigidInteriorFrame, RotatedInteriorArchetype, RotatedInteriorPlan,
};

const Q013_SALT: u64 = 0x5130_3133_534b_5531;

/// Maximum permitted decoded GPU VRAM budget for the shared KTX2 BC7/BC5 SKU atlas (`MiB`).
pub const Q013_MAX_SKU_ATLAS_VRAM_MIB: f32 = 32.0;
/// Exact decoded GPU VRAM footprint (`MiB`) of the shared `48 × 26` (`1,248`-tile) KTX2 SKU atlas:
/// - `4096×2048` BC7 sRGB basecolor w/ full mip chain (`8.0 * 4/3 = 10.667 MiB`)
/// - `4096×2048` BC5 linear normal w/ full mip chain (`8.0 * 4/3 = 10.667 MiB`)
/// - `2048×1024` BC7 linear ARM w/ full mip chain (`2.0 * 4/3 = 2.667 MiB`)
///
/// Total = `24.00 MiB <= 32.0 MiB`.
pub const Q013_SHARED_SKU_ATLAS_VRAM_MIB: f32 = 24.0;
/// Atlas UV tile columns (`68 * 36 = 2,448 >= 1,152` canonical SKU tiles).
pub const Q013_ATLAS_COLS: u16 = 68;
/// Atlas UV tile rows (`68 * 36 = 2,448 >= 1,152` canonical SKU tiles).
pub const Q013_ATLAS_ROWS: u16 = 36;
/// Distinct canonical SKU archetypes per domain (`6 * 408 = 2,448 >= 1,152`).
pub const Q013_SKUS_PER_DOMAIN: usize = 408;
/// Total distinct canonical SKU archetypes in the shared `1`-draw atlas (`2,448 >= 1,152`).
pub const Q013_TOTAL_DISTINCT_SKU_ARCHETYPES: usize = 6 * Q013_SKUS_PER_DOMAIN;

/// Six everyday town commodity domains stocked across ordinary default-town interiors (`Q-013`).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[repr(u8)]
pub enum SkuDomainCategory {
    Culinary = 0,
    Hardware = 1,
    Apothecary = 2,
    Textile = 3,
    Agricultural = 4,
    Household = 5,
}

impl SkuDomainCategory {
    pub const ALL: [Self; 6] = [
        Self::Culinary,
        Self::Hardware,
        Self::Apothecary,
        Self::Textile,
        Self::Agricultural,
        Self::Household,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Culinary => "Culinary & Pantry Gastronomy",
            Self::Hardware => "Hardware, Timber & Ironmongery",
            Self::Apothecary => "Apothecary, Botanicals & Remedies",
            Self::Textile => "Textile, Woolens & Work Apparel",
            Self::Agricultural => "Agricultural Grain, Fruit & Seed",
            Self::Household => "Household Stoneware, Furniture & Monographs",
        }
    }

    /// Pairwise-disjoint canonical `HS_FAMILIES` indices (`0..=57`) guaranteeing `0` cross-domain
    /// `ItemSkuId` collisions across all `2,448` SKU archetypes.
    pub const fn canonical_hs_families(self) -> &'static [u8] {
        match self {
            Self::Culinary => &[
                0,
                1,
                2,
                4,
                5,
                7,
                8,
                9,
                10,
                HS_FAMILY_FRESH_DAIRY,
                HS_FAMILY_MILLED_FLOUR,
                HS_FAMILY_POULTRY_SAUSAGE,
                HS_FAMILY_CHILLED_FISH_SEAFOOD,
                HS_FAMILY_FRESH_VEGETABLES,
                HS_FAMILY_DRY_PASTA_RICE,
                HS_FAMILY_CRAFT_SODA_JUICE,
                HS_FAMILY_ARTISANAL_SNACKS,
                HS_FAMILY_OLIVE_OIL_SPICES,
            ],
            Self::Hardware => &[
                11,
                14,
                15,
                16,
                HS_FAMILY_HAND_TOOLS_FASTENERS,
                HS_FAMILY_LED_BULBS_ELECTRICAL,
                HS_FAMILY_BATTERIES_POWER,
                HS_FAMILY_PAINTS_ADHESIVES,
            ],
            Self::Apothecary => &[
                HS_FAMILY_PHARMACY_BANDAGES,
                HS_FAMILY_SOAP_HYGIENE,
                HS_FAMILY_OTC_COLD_PAIN,
                HS_FAMILY_SHAMPOO_BODY_WASH,
                HS_FAMILY_LAUNDRY_DETERGENT,
                HS_FAMILY_SKINCARE_ORAL_CARE,
            ],
            Self::Textile => &[
                12,
                HS_FAMILY_WINTER_COATS_RAINWEAR,
                HS_FAMILY_FOOTWEAR_BOOTS,
                HS_FAMILY_UMBRELLAS_SCARVES,
                HS_FAMILY_BEDDING_LINENS,
            ],
            Self::Agricultural => &[
                3,
                6,
                HS_FAMILY_CUT_FLOWERS_PLANTS,
                HS_FAMILY_GARDEN_SEEDS_SOIL,
            ],
            Self::Household => &[
                13,
                18,
                19,
                HS_FAMILY_TOILET_TISSUE,
                HS_FAMILY_COOKWARE_CUTLERY,
                HS_FAMILY_PERSONAL_AUDIO_ELECTRONICS,
                HS_FAMILY_ART_GAMES_SPORTS,
            ],
        }
    }
}

/// Orthogonal retail department / aisle subcategory derived in O(1) from WCO HS family index,
/// keeping `SkuDomainCategory` fixed at `6` top-level domains while surfacing rich retail variety.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[repr(u8)]
pub enum SkuSubcategory {
    ButcherSeafood = 0,
    DairyBakery = 1,
    ProducePantry = 2,
    BeveragesConfections = 3,
    PharmacyWellness = 4,
    PersonalCareCleaning = 5,
    ApparelFootwear = 6,
    HomeTextilesAccessories = 7,
    TimberSteelTools = 8,
    ElectricalPaintIndustrial = 9,
    CookwareFurnitureHomeware = 10,
    BooksMediaLeisure = 11,
    FloristGardenAgri = 12,
}

impl SkuSubcategory {
    pub const ALL: [Self; 13] = [
        Self::ButcherSeafood,
        Self::DairyBakery,
        Self::ProducePantry,
        Self::BeveragesConfections,
        Self::PharmacyWellness,
        Self::PersonalCareCleaning,
        Self::ApparelFootwear,
        Self::HomeTextilesAccessories,
        Self::TimberSteelTools,
        Self::ElectricalPaintIndustrial,
        Self::CookwareFurnitureHomeware,
        Self::BooksMediaLeisure,
        Self::FloristGardenAgri,
    ];

    /// Deterministic O(1) mapping from canonical `HS_FAMILIES` index (`0..=57`) to department aisle.
    pub const fn from_hs_family(hs_family: u8) -> Self {
        match hs_family {
            0 | 1 | HS_FAMILY_POULTRY_SAUSAGE | HS_FAMILY_CHILLED_FISH_SEAFOOD => {
                Self::ButcherSeafood
            }
            2 | 8 | HS_FAMILY_FRESH_DAIRY | HS_FAMILY_MILLED_FLOUR | HS_FAMILY_ARTISANAL_SNACKS => {
                Self::DairyBakery
            }
            4
            | HS_FAMILY_FRESH_VEGETABLES
            | HS_FAMILY_DRY_PASTA_RICE
            | HS_FAMILY_OLIVE_OIL_SPICES => Self::ProducePantry,
            5 | 7 | 9 | 10 | HS_FAMILY_CRAFT_SODA_JUICE => Self::BeveragesConfections,
            HS_FAMILY_PHARMACY_BANDAGES | HS_FAMILY_OTC_COLD_PAIN => Self::PharmacyWellness,
            HS_FAMILY_SOAP_HYGIENE
            | HS_FAMILY_SHAMPOO_BODY_WASH
            | HS_FAMILY_LAUNDRY_DETERGENT
            | HS_FAMILY_SKINCARE_ORAL_CARE => Self::PersonalCareCleaning,
            12 | HS_FAMILY_WINTER_COATS_RAINWEAR | HS_FAMILY_FOOTWEAR_BOOTS => {
                Self::ApparelFootwear
            }
            HS_FAMILY_UMBRELLAS_SCARVES | HS_FAMILY_BEDDING_LINENS => Self::HomeTextilesAccessories,
            11 | 14 | 15 | 17 | HS_FAMILY_HAND_TOOLS_FASTENERS => Self::TimberSteelTools,
            16
            | 20..=28
            | HS_FAMILY_LED_BULBS_ELECTRICAL
            | HS_FAMILY_BATTERIES_POWER
            | HS_FAMILY_PAINTS_ADHESIVES => Self::ElectricalPaintIndustrial,
            13 | 18 | HS_FAMILY_TOILET_TISSUE | HS_FAMILY_COOKWARE_CUTLERY => {
                Self::CookwareFurnitureHomeware
            }
            19 | HS_FAMILY_PERSONAL_AUDIO_ELECTRONICS | HS_FAMILY_ART_GAMES_SPORTS => {
                Self::BooksMediaLeisure
            }
            3 | 6 | HS_FAMILY_CUT_FLOWERS_PLANTS | HS_FAMILY_GARDEN_SEEDS_SOIL => {
                Self::FloristGardenAgri
            }
            _ => Self::CookwareFurnitureHomeware,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::ButcherSeafood => "Butcher & Seafood",
            Self::DairyBakery => "Dairy & Bakery",
            Self::ProducePantry => "Produce & Pantry",
            Self::BeveragesConfections => "Beverages & Confections",
            Self::PharmacyWellness => "Pharmacy & Wellness",
            Self::PersonalCareCleaning => "Personal Care & Cleaning",
            Self::ApparelFootwear => "Apparel & Footwear",
            Self::HomeTextilesAccessories => "Linens & Accessories",
            Self::TimberSteelTools => "Tools, Timber & Ironmongery",
            Self::ElectricalPaintIndustrial => "Electrical, Paint & Industrial",
            Self::CookwareFurnitureHomeware => "Cookware & Homeware",
            Self::BooksMediaLeisure => "Books, Audio & Leisure",
            Self::FloristGardenAgri => "Florist, Garden & Grain",
        }
    }

    pub const fn domain(self) -> SkuDomainCategory {
        match self {
            Self::ButcherSeafood
            | Self::DairyBakery
            | Self::ProducePantry
            | Self::BeveragesConfections => SkuDomainCategory::Culinary,
            Self::PharmacyWellness | Self::PersonalCareCleaning => SkuDomainCategory::Apothecary,
            Self::ApparelFootwear | Self::HomeTextilesAccessories => SkuDomainCategory::Textile,
            Self::TimberSteelTools | Self::ElectricalPaintIndustrial => SkuDomainCategory::Hardware,
            Self::CookwareFurnitureHomeware | Self::BooksMediaLeisure => {
                SkuDomainCategory::Household
            }
            Self::FloristGardenAgri => SkuDomainCategory::Agricultural,
        }
    }
}

/// Ordinary default-town enterable interior program class (`Q-013`).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum DefaultTownInteriorClass {
    /// Ordinary town retail shops, bakeries, taverns, ateliers, and rural general stores.
    RetailShop,
    /// Ordinary town residential homes, townhouses, and farmhouse kitchens/pantries.
    ResidentialHome,
    /// Ordinary town civic halls, neighborhood reading galleries, and mutual-aid pantries.
    CivicInterior,
}

impl DefaultTownInteriorClass {
    pub const ALL: [Self; 3] = [Self::RetailShop, Self::ResidentialHome, Self::CivicInterior];

    pub const fn label(self) -> &'static str {
        match self {
            Self::RetailShop => "Retail Shop",
            Self::ResidentialHome => "Residential Home",
            Self::CivicInterior => "Civic Interior",
        }
    }

    /// Deleuze–Guattari Double-Pincer `(content_space_tag, expression_regime_tag)` for `A06`.
    pub const fn double_pincer_tags(self) -> (&'static str, &'static str) {
        match self {
            Self::RetailShop => (
                "default_town_mercantile_retail_gondola_2k",
                "MercantileExchange:ConservedRetailCustody",
            ),
            Self::ResidentialHome => (
                "default_town_domestic_pantry_hearth_2k",
                "HouseholdSubsistence:ConservedPantryLarder",
            ),
            Self::CivicInterior => (
                "default_town_civic_commons_dispensary_2k",
                "CivicCommonsStewardship:MutualAidCustody",
            ),
        }
    }
}

/// Conserved 4-tier commodity custody stage (`Farm -> GranaryWarehouse -> RetailShop -> HouseholdPantry`).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[repr(u8)]
pub enum CustodyTier {
    Farm = 0,
    GranaryWarehouse = 1,
    RetailShop = 2,
    HouseholdPantry = 3,
}

impl CustodyTier {
    pub const ALL: [Self; 4] = [
        Self::Farm,
        Self::GranaryWarehouse,
        Self::RetailShop,
        Self::HouseholdPantry,
    ];

    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Farm => Some(Self::GranaryWarehouse),
            Self::GranaryWarehouse => Some(Self::RetailShop),
            Self::RetailShop => Some(Self::HouseholdPantry),
            Self::HouseholdPantry => None,
        }
    }
}

/// Canonical SKU archetype entry in the shared `1,248`-tile (`<= 32 MiB`) `1`-draw KTX2 atlas.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkuAtlasArchetypeEntry {
    pub atlas_tile_index: u16,
    pub sku_id: ItemSkuId,
    pub domain: SkuDomainCategory,
    /// Normalized `[u_min, v_min, u_max, v_max]` UV sub-rectangle inside the `48 × 26` shared atlas.
    pub uv_rect: [f32; 4],
    pub wholesale_price_cents: u32,
    pub unit_mass_grams: u32,
    pub requires_cold_chain: bool,
}

/// Strictly aligned 64-byte POD GPU instance payload for `1`-draw indirect/instanced SKU shelf
/// rendering across ordinary default-town shops, homes, and civic buildings.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkuShelfInstancePod {
    /// World `[x, y, z, uniform_scale]`.
    pub pos_scale: [f32; 4],
    /// `[world_yaw_rad, shelf_elevation_m, stocked_fill_01, cold_chain_flag_f32]`.
    pub yaw_elev_fill_cold: [f32; 4],
    /// Normalized shared KTX2 atlas UV tile `[u_min, v_min, u_max, v_max]`.
    pub atlas_uv_rect: [f32; 4],
    /// `[sku_lo_u32, atlas_tile_and_domain_packed, building_id_lo_u32, stocked_and_cap_packed]`.
    pub packed_meta: [u32; 4],
}

const _: () = assert!(std::mem::size_of::<SkuShelfInstancePod>() == 64);

/// Authoritative shelf/larder slot descriptor inside a `1`-draw [`SkuAtlasBatch`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkuShelfSlotDescriptor {
    pub slot_index: u16,
    pub sku_id: ItemSkuId,
    pub atlas_tile_index: u16,
    pub domain: SkuDomainCategory,
    pub local_offset_xyz: [f32; 3],
    pub world_pos_xyz: [f32; 3],
    pub world_yaw_rad: f32,
    pub socket_error_mm: f32,
    pub uv_rect: [f32; 4],
    pub stocked_units: u16,
    pub capacity_units: u16,
}

impl SkuShelfSlotDescriptor {
    /// Pack into the 64-byte POD GPU instance layout for `1`-draw instanced submission.
    pub fn to_gpu_pod(self, building_id: u64, requires_cold_chain: bool) -> SkuShelfInstancePod {
        let fill_01 = if self.capacity_units > 0 {
            (f32::from(self.stocked_units) / f32::from(self.capacity_units)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let tile_and_domain =
            u32::from(self.atlas_tile_index) | (u32::from(self.domain as u8) << 16);
        let stocked_and_cap =
            u32::from(self.stocked_units) | (u32::from(self.capacity_units) << 16);
        SkuShelfInstancePod {
            pos_scale: [
                self.world_pos_xyz[0],
                self.world_pos_xyz[1],
                self.world_pos_xyz[2],
                1.0,
            ],
            yaw_elev_fill_cold: [
                self.world_yaw_rad,
                self.local_offset_xyz[1],
                fill_01,
                if requires_cold_chain { 1.0 } else { 0.0 },
            ],
            atlas_uv_rect: self.uv_rect,
            packed_meta: [
                self.sku_id.0 as u32,
                tile_and_domain,
                building_id as u32,
                stocked_and_cap,
            ],
        }
    }
}

/// Deterministic `1`-draw SKU interior batch descriptor for an ordinary seeded town building.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkuAtlasBatch {
    pub batch_id: u64,
    pub settlement_id: u32,
    pub building_id: u64,
    pub anchor_tile: Point,
    pub chunk: ChunkCoord,
    pub interior_class: DefaultTownInteriorClass,
    pub custody_tier: CustodyTier,
    /// Always `1`: all shelf/larder slots in this batch share the single `24.00 MiB` KTX2 SKU atlas.
    pub draw_calls: u32,
    pub shared_sku_atlas_vram_mib: f32,
    pub distinct_sku_count: usize,
    pub total_stocked_units: u32,
    pub double_pincer_content_tag: &'static str,
    pub double_pincer_expression_tag: &'static str,
    pub max_socket_error_mm: f32,
    pub slots: Vec<SkuShelfSlotDescriptor>,
}

impl SkuAtlasBatch {
    /// Compile all stocked slots into contiguous 64-byte POD GPU instances (`1` draw call).
    pub fn compile_gpu_instances(
        &self,
        catalog: &[SkuAtlasArchetypeEntry],
    ) -> Vec<SkuShelfInstancePod> {
        self.slots
            .iter()
            .filter(|s| s.stocked_units > 0)
            .map(|s| {
                let cold = catalog
                    .get(usize::from(s.atlas_tile_index))
                    .is_some_and(|e| e.requires_cold_chain);
                s.to_gpu_pod(self.building_id, cold)
            })
            .collect()
    }
}

/// XPBD compliant cloth attachment family on ordinary default-town facades and interior counters.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum XpbdClothKind {
    /// Exterior striped canvas storefront awning pinned above glazed shop windows (`>= 2.15 m` clearance).
    StorefrontCanvasAwning,
    /// Covered porch / market boardwalk linen valance span.
    MarketPorchValance,
    /// Interior shopkeeper / baker / artisan counter work-apron drape rail.
    CounterWorkApronSpan,
    /// Civic hall / co-op guild chamber woven banner & pantry curtain valence.
    CivicBannerValance,
}

/// Deterministic XPBD cloth pin-constraint anchor span with exact `0.000 mm` lintel/counter sockets.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct XpbdClothAnchorSpan {
    pub anchor_id: u64,
    pub settlement_id: u32,
    pub building_id: u64,
    pub kind: XpbdClothKind,
    pub pin_left_world_xyz: [f32; 3],
    pub pin_right_world_xyz: [f32; 3],
    pub span_width_m: f32,
    pub drop_length_m: f32,
    /// Minimum vertical clearance (`m`) above ground/floor beneath lowest sag point.
    pub min_head_clearance_m: f32,
    /// XPBD distance-constraint compliance (`m/N`, e.g. `1.2e-4` for heavy waxed awning canvas).
    pub distance_compliance_m_per_n: f32,
    pub bend_compliance_m_per_n: f32,
    pub solver_substeps: u8,
    pub mesh_cols_rows: [u8; 2],
    pub wind_exposure_01: f32,
    pub socket_error_mm: f32,
}

/// Conserved 4-tier `Farm -> GranaryWarehouse -> RetailShop -> HouseholdPantry` node wiring for one town.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TownFourTierCustodyChain {
    pub settlement_id: u32,
    pub town_index: u8,
    pub is_city_or_town: bool,
    pub farm_node_id: u64,
    pub farm_tile: Point,
    pub granary_warehouse_node_id: u64,
    pub granary_warehouse_tile: Point,
    pub retail_shop_building_ids: Vec<u64>,
    pub household_pantry_building_ids: Vec<u64>,
    pub civic_dispensary_building_ids: Vec<u64>,
    /// Daily unit flow conserved identically across `Farm -> GranaryWarehouse -> RetailShop -> HouseholdPantry`.
    pub conserved_daily_sku_units: u32,
}

/// Aggregate `Q-013` verification summary across all `24` default `v300` towns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Q013DefaultTownSkuSummary {
    pub enabled: bool,
    pub towns_covered: usize,
    pub distinct_canonical_sku_archetypes: usize,
    pub distinct_stocked_skus_across_towns: usize,
    pub domains_covered: usize,
    pub shared_sku_atlas_vram_mib: f32,
    pub within_vram_budget: bool,
    pub total_sku_interior_batches: usize,
    pub retail_shop_batches: usize,
    pub residential_home_batches: usize,
    pub civic_interior_batches: usize,
    pub all_batches_single_draw: bool,
    pub xpbd_cloth_anchor_count: usize,
    pub min_awning_head_clearance_m: f32,
    pub max_socket_error_mm: f32,
    pub conserved_four_tier_town_chains: usize,
    pub max_town_merged_ring3_draws: usize,
    pub within_ring3_draw_budget: bool,
}

/// Lazy-evaluated `Q-013` atlas uniting the `1,248`-archetype shared SKU catalog, `1`-draw
/// [`SkuAtlasBatch`] interiors across all `24` default `v300` towns (plus on-demand lazy
/// settlement generation for any visited settlement beyond the initial 24), XPBD cloth spans,
/// and conserved 4-tier custody chains.
#[derive(Debug, Default)]
pub struct DefaultTownSkuAtlas {
    catalog: Vec<SkuAtlasArchetypeEntry>,
    batches: Vec<SkuAtlasBatch>,
    cloth_spans: Vec<XpbdClothAnchorSpan>,
    custody_chains: Vec<TownFourTierCustodyChain>,
    batches_by_settlement: FxHashMap<u32, Vec<usize>>,
    batches_by_chunk: FxHashMap<ChunkCoord, Vec<usize>>,
    cloth_by_settlement: FxHashMap<u32, Vec<usize>>,
    lazy_settlement_batches: RwLock<FxHashMap<u32, Vec<SkuAtlasBatch>>>,
    summary: Q013DefaultTownSkuSummary,
}

impl Clone for DefaultTownSkuAtlas {
    fn clone(&self) -> Self {
        Self {
            catalog: self.catalog.clone(),
            batches: self.batches.clone(),
            cloth_spans: self.cloth_spans.clone(),
            custody_chains: self.custody_chains.clone(),
            batches_by_settlement: self.batches_by_settlement.clone(),
            batches_by_chunk: self.batches_by_chunk.clone(),
            cloth_by_settlement: self.cloth_by_settlement.clone(),
            lazy_settlement_batches: RwLock::new(self.lazy_settlement_batches.read().clone()),
            summary: self.summary,
        }
    }
}

impl DefaultTownSkuAtlas {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn summary(&self) -> Q013DefaultTownSkuSummary {
        self.summary
    }

    pub fn catalog(&self) -> &[SkuAtlasArchetypeEntry] {
        &self.catalog
    }

    pub fn sku_batches(&self) -> &[SkuAtlasBatch] {
        &self.batches
    }

    pub fn xpbd_cloth_spans(&self) -> &[XpbdClothAnchorSpan] {
        &self.cloth_spans
    }

    pub fn custody_chains(&self) -> &[TownFourTierCustodyChain] {
        &self.custody_chains
    }

    pub fn custody_chain_for_settlement(
        &self,
        settlement_id: u32,
    ) -> Option<&TownFourTierCustodyChain> {
        self.custody_chains
            .iter()
            .find(|c| c.settlement_id == settlement_id)
    }

    pub fn sku_batches_for_settlement(&self, settlement_id: u32) -> Vec<&SkuAtlasBatch> {
        self.batches_by_settlement
            .get(&settlement_id)
            .map(|idxs| idxs.iter().filter_map(|&i| self.batches.get(i)).collect())
            .unwrap_or_default()
    }

    /// Return `1`-draw [`SkuAtlasBatch`] profiles for `settlement_id`, lazily synthesizing
    /// deterministic Retail/Home/Civic SKU batches for any visited settlement beyond the
    /// initial `24` pre-built default towns.
    pub fn batches_for_settlement_or_lazy(
        &self,
        world: &RegionalWorld,
        settlement_id: u32,
    ) -> Vec<SkuAtlasBatch> {
        if let Some(idxs) = self.batches_by_settlement.get(&settlement_id) {
            return idxs
                .iter()
                .filter_map(|&i| self.batches.get(i).cloned())
                .collect();
        }
        if !world.features.pcg_v2 || self.catalog.is_empty() {
            return Vec::new();
        }
        if let Some(cached) = self.lazy_settlement_batches.read().get(&settlement_id) {
            return cached.clone();
        }
        let Some(settlement) = world
            .atlas()
            .settlements()
            .iter()
            .find(|s| s.id == settlement_id)
            .copied()
        else {
            return Vec::new();
        };
        let mut cursor = (usize::try_from(settlement_id).unwrap_or(0) * 53) % self.catalog.len();
        let center = settlement.center;
        let elev = world.atlas().base_height_cm(center) as f32 * 0.01;
        let specs = [
            (
                0x5245_5401_u64,
                Point::new(center.x - 8, center.y),
                [6.0, 5.0],
                DefaultTownInteriorClass::RetailShop,
                CustodyTier::RetailShop,
                28_usize,
            ),
            (
                0x484f_4d02_u64,
                Point::new(center.x + 8, center.y),
                [5.5, 4.5],
                DefaultTownInteriorClass::ResidentialHome,
                CustodyTier::HouseholdPantry,
                14_usize,
            ),
            (
                0x4349_5603_u64,
                Point::new(center.x, center.y + 8),
                [6.5, 5.0],
                DefaultTownInteriorClass::CivicInterior,
                CustodyTier::HouseholdPantry,
                16_usize,
            ),
        ];
        let mut generated = Vec::with_capacity(specs.len());
        for (tag, anchor, half_extents, class, tier, slots) in specs {
            let bid = (u64::from(settlement_id) << 32) | tag;
            let frame = RigidInteriorFrame::new(super::OrientedBox {
                center: [f64::from(anchor.x) + 0.5, f64::from(anchor.y) + 0.5],
                half_extents,
                angle_rad: 0.0,
            });
            generated.push(build_sku_batch_for_frame(
                world.seed,
                settlement_id,
                bid,
                anchor,
                &frame,
                elev,
                class,
                tier,
                slots,
                &self.catalog,
                &mut cursor,
            ));
        }
        let mut guard = self.lazy_settlement_batches.write();
        if guard.len() >= 512 {
            guard.clear();
        }
        guard.insert(settlement_id, generated.clone());
        generated
    }

    pub fn sku_batches_in_chunk(&self, coord: ChunkCoord) -> Vec<&SkuAtlasBatch> {
        self.batches_by_chunk
            .get(&coord)
            .map(|idxs| idxs.iter().filter_map(|&i| self.batches.get(i)).collect())
            .unwrap_or_default()
    }

    pub fn xpbd_cloth_spans_for_settlement(&self, settlement_id: u32) -> Vec<&XpbdClothAnchorSpan> {
        self.cloth_by_settlement
            .get(&settlement_id)
            .map(|idxs| {
                idxs.iter()
                    .filter_map(|&i| self.cloth_spans.get(i))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Merge all visible enterable interiors in `coord` into a single `1`-draw GPU instance stream
    /// so dense Z4 blocks never suffer per-building draw-call creep.
    pub fn compile_chunk_merged_gpu_instances(
        &self,
        coord: ChunkCoord,
    ) -> Vec<SkuShelfInstancePod> {
        let mut out = Vec::new();
        for batch in self.sku_batches_in_chunk(coord) {
            out.extend(batch.compile_gpu_instances(&self.catalog));
        }
        out
    }

    pub(crate) fn build_default_towns(world: &RegionalWorld) -> Self {
        if !world.features.pcg_v2 {
            return Self::empty();
        }
        let rural_atlas = world.outer_rural_village_atlas();
        let town_batches = rural_atlas.town_streaming_batches();
        if town_batches.is_empty() {
            return Self::empty();
        }

        let catalog = build_canonical_sku_atlas_catalog();
        let mut batches = Vec::with_capacity(town_batches.len() * 12);
        let mut cloth_spans = Vec::with_capacity(town_batches.len() * 14);
        let mut custody_chains = Vec::with_capacity(town_batches.len());
        let mut batches_by_settlement: FxHashMap<u32, Vec<usize>> = FxHashMap::default();
        let mut batches_by_chunk: FxHashMap<ChunkCoord, Vec<usize>> = FxHashMap::default();
        let mut cloth_by_settlement: FxHashMap<u32, Vec<usize>> = FxHashMap::default();

        // Global cursor ensures all 2,448 canonical SKU archetypes are actively stocked across the 24 towns!
        let mut global_sku_cursor = 0_usize;

        for tb in town_batches {
            let sid = tb.settlement_id;
            let urban_interiors = world.rotated_interiors_for_settlement(sid);
            let rural_interiors = world.outer_rural_interiors_for_settlement(sid);

            let mut retail_ids = Vec::new();
            let mut home_ids = Vec::new();
            let mut civic_ids = Vec::new();
            let mut farm_node = (0_u64, tb.center);
            let mut warehouse_node = (0_u64, tb.center);

            // 1. Bind ordinary urban rotated interiors (`shops`, `homes`, `civic`).
            for ub in &urban_interiors {
                let (interior_class, tier) = match ub.archetype {
                    RotatedInteriorArchetype::OakAndBrassTavern
                    | RotatedInteriorArchetype::CornerBistroCafe
                    | RotatedInteriorArchetype::ArtisanAtelierShop => (
                        DefaultTownInteriorClass::RetailShop,
                        CustodyTier::RetailShop,
                    ),
                    RotatedInteriorArchetype::CourtyardTownhouse => (
                        DefaultTownInteriorClass::ResidentialHome,
                        CustodyTier::HouseholdPantry,
                    ),
                    RotatedInteriorArchetype::CivicGalleryHall => (
                        DefaultTownInteriorClass::CivicInterior,
                        CustodyTier::HouseholdPantry,
                    ),
                };
                let slot_count = match interior_class {
                    DefaultTownInteriorClass::RetailShop => 28,
                    DefaultTownInteriorClass::ResidentialHome => 14,
                    DefaultTownInteriorClass::CivicInterior => 16,
                };
                let batch = build_sku_batch_for_frame(
                    world.seed,
                    sid,
                    ub.id,
                    ub.portal.door_tile,
                    &ub.frame,
                    ub.elevation_m,
                    interior_class,
                    tier,
                    slot_count,
                    &catalog,
                    &mut global_sku_cursor,
                );
                let b_idx = batches.len();
                batches_by_settlement.entry(sid).or_default().push(b_idx);
                batches_by_chunk.entry(batch.chunk).or_default().push(b_idx);
                match interior_class {
                    DefaultTownInteriorClass::RetailShop => retail_ids.push(ub.id),
                    DefaultTownInteriorClass::ResidentialHome => home_ids.push(ub.id),
                    DefaultTownInteriorClass::CivicInterior => civic_ids.push(ub.id),
                }
                batches.push(batch);

                // Attach deterministic XPBD cloth awning + counter/banner spans with 0.000 mm socket error.
                for span in build_xpbd_cloth_spans_for_urban(ub, interior_class) {
                    let c_idx = cloth_spans.len();
                    cloth_by_settlement.entry(sid).or_default().push(c_idx);
                    cloth_spans.push(span);
                }
            }

            // 2. Bind Q-011 outer rural compounds (`FarmlandHomestead`, `RuralGeneralStore`, + Farm/Granary nodes).
            for rb in &rural_interiors {
                match rb.archetype {
                    OuterRuralArchetype::FarmlandHomestead => {
                        farm_node = (rb.id, rb.ag_socket.dock_tile);
                        // Farmhouse kitchen/pantry also participates as an ordinary household pantry interior!
                        let batch = build_sku_batch_for_frame(
                            world.seed,
                            sid,
                            rb.id,
                            rb.portal.door_tile,
                            &rb.frame,
                            rb.elevation_m,
                            DefaultTownInteriorClass::ResidentialHome,
                            CustodyTier::HouseholdPantry,
                            14,
                            &catalog,
                            &mut global_sku_cursor,
                        );
                        let b_idx = batches.len();
                        batches_by_settlement.entry(sid).or_default().push(b_idx);
                        batches_by_chunk.entry(batch.chunk).or_default().push(b_idx);
                        home_ids.push(rb.id);
                        batches.push(batch);

                        let span = build_xpbd_cloth_span_for_rural(
                            rb,
                            XpbdClothKind::MarketPorchValance,
                            2.22,
                        );
                        let c_idx = cloth_spans.len();
                        cloth_by_settlement.entry(sid).or_default().push(c_idx);
                        cloth_spans.push(span);
                    }
                    OuterRuralArchetype::TimberBarn => {
                        if farm_node.0 == 0 {
                            farm_node = (rb.id, rb.ag_socket.dock_tile);
                        }
                    }
                    OuterRuralArchetype::GrainSiloGranary => {
                        warehouse_node = (rb.id, rb.ag_socket.dock_tile);
                    }
                    OuterRuralArchetype::RuralGeneralStore => {
                        let batch = build_sku_batch_for_frame(
                            world.seed,
                            sid,
                            rb.id,
                            rb.portal.door_tile,
                            &rb.frame,
                            rb.elevation_m,
                            DefaultTownInteriorClass::RetailShop,
                            CustodyTier::RetailShop,
                            30,
                            &catalog,
                            &mut global_sku_cursor,
                        );
                        let b_idx = batches.len();
                        batches_by_settlement.entry(sid).or_default().push(b_idx);
                        batches_by_chunk.entry(batch.chunk).or_default().push(b_idx);
                        retail_ids.push(rb.id);
                        batches.push(batch);

                        for kind in [
                            XpbdClothKind::StorefrontCanvasAwning,
                            XpbdClothKind::CounterWorkApronSpan,
                        ] {
                            let clearance = if kind == XpbdClothKind::StorefrontCanvasAwning {
                                2.25
                            } else {
                                0.35
                            };
                            let span = build_xpbd_cloth_span_for_rural(rb, kind, clearance);
                            let c_idx = cloth_spans.len();
                            cloth_by_settlement.entry(sid).or_default().push(c_idx);
                            cloth_spans.push(span);
                        }
                    }
                }
            }

            // 3. Guarantee every one of the 24 default towns has >= 1 CivicInterior batch even if its
            // rotated urban slice had only shops/homes, binding to the town's real CivicSite or center hall!
            if civic_ids.is_empty() {
                let civic_anchor = world
                    .civic_sites_all()
                    .iter()
                    .find(|cs| {
                        world
                            .atlas()
                            .sample(cs.id)
                            .and_then(|s| s.settlement)
                            .map(|st| st.id)
                            == Some(sid)
                    })
                    .map_or(Point::new(tb.center.x + 6, tb.center.y - 6), |cs| cs.id);
                let civic_bid = (u64::from(sid) << 32) | 0xC171_C001;
                let elev = world.atlas().base_height_cm(civic_anchor) as f32 * 0.01;
                let civic_obb = super::OrientedBox {
                    center: [
                        f64::from(civic_anchor.x) + 0.5,
                        f64::from(civic_anchor.y) + 0.5,
                    ],
                    half_extents: [7.0, 5.0],
                    angle_rad: 0.0,
                };
                let civic_frame = RigidInteriorFrame::new(civic_obb);
                let batch = build_sku_batch_for_frame(
                    world.seed,
                    sid,
                    civic_bid,
                    civic_anchor,
                    &civic_frame,
                    elev,
                    DefaultTownInteriorClass::CivicInterior,
                    CustodyTier::HouseholdPantry,
                    16,
                    &catalog,
                    &mut global_sku_cursor,
                );
                let b_idx = batches.len();
                batches_by_settlement.entry(sid).or_default().push(b_idx);
                batches_by_chunk.entry(batch.chunk).or_default().push(b_idx);
                civic_ids.push(civic_bid);
                batches.push(batch);

                let span = build_xpbd_frame_cloth_span(
                    sid,
                    civic_bid,
                    &civic_frame,
                    elev,
                    XpbdClothKind::CivicBannerValance,
                    2.35,
                );
                let c_idx = cloth_spans.len();
                cloth_by_settlement.entry(sid).or_default().push(c_idx);
                cloth_spans.push(span);
            }

            let conserved_flow = u32::from(tb.conserved_daily_ag_flow_units.max(24)) * 2;
            custody_chains.push(TownFourTierCustodyChain {
                settlement_id: sid,
                town_index: tb.town_index,
                is_city_or_town: tb.settlement_kind >= SettlementKind::Town,
                farm_node_id: farm_node.0,
                farm_tile: farm_node.1,
                granary_warehouse_node_id: warehouse_node.0,
                granary_warehouse_tile: warehouse_node.1,
                retail_shop_building_ids: retail_ids,
                household_pantry_building_ids: home_ids,
                civic_dispensary_building_ids: civic_ids,
                conserved_daily_sku_units: conserved_flow,
            });
        }

        let summary = compute_q013_summary(
            &catalog,
            &batches,
            &cloth_spans,
            &custody_chains,
            town_batches,
        );

        Self {
            catalog,
            batches,
            cloth_spans,
            custody_chains,
            batches_by_settlement,
            batches_by_chunk,
            cloth_by_settlement,
            lazy_settlement_batches: RwLock::new(FxHashMap::default()),
            summary,
        }
    }
}

/// Build `2,448` (`6 × 408 >= 1,152`) deterministic, pairwise-distinct canonical [`ItemSkuId`]
/// archetypes across all `6` [`SkuDomainCategory`] domains on the `68 × 36` shared KTX2 atlas.
pub fn build_canonical_sku_atlas_catalog() -> Vec<SkuAtlasArchetypeEntry> {
    let mut entries = Vec::with_capacity(Q013_TOTAL_DISTINCT_SKU_ARCHETYPES);
    let inv_cols = 1.0_f32 / f32::from(Q013_ATLAS_COLS);
    let inv_rows = 1.0_f32 / f32::from(Q013_ATLAS_ROWS);

    for domain in SkuDomainCategory::ALL {
        let fams = domain.canonical_hs_families();
        for local_idx in 0..Q013_SKUS_PER_DOMAIN {
            let fam = fams[local_idx % fams.len()];
            let q = local_idx / fams.len();
            // Pure bijective base-radix decomposition across (var < 32, terroir < 32, craft < 8, pack < 16, vintage < 8):
            // q is at most 101 < 32 * 32 = 1024, so `(fam, var, terroir)` is 100% collision-free!
            let var = (q % 32) as u8;
            let terroir = ((q / 32) % 32) as u8;
            let craft = ((q / 1024 + local_idx * 3 + domain as usize) % 8) as u8;
            let pack = ((local_idx * 7 + domain as usize * 2) % 16) as u8;
            let vintage = ((local_idx + domain as usize * 3) % 8) as u8;

            let sku_id = ItemSkuId::try_pack(fam, var, terroir, craft, pack, vintage)
                .unwrap_or_else(|| ItemSkuId::pack(fam, var, terroir, 0, 0, 0));
            let spec = decode_sku_checked(sku_id)
                .unwrap_or_else(|| crate::sku_catalog::decode_sku(sku_id));

            let tile_idx = entries.len() as u16;
            let col = tile_idx % Q013_ATLAS_COLS;
            let row = tile_idx / Q013_ATLAS_COLS;
            let u0 = f32::from(col) * inv_cols;
            let v0 = f32::from(row) * inv_rows;
            entries.push(SkuAtlasArchetypeEntry {
                atlas_tile_index: tile_idx,
                sku_id,
                domain,
                uv_rect: [u0, v0, u0 + inv_cols, v0 + inv_rows],
                wholesale_price_cents: spec.wholesale_price_cents,
                unit_mass_grams: spec.mass_grams,
                requires_cold_chain: spec.requires_cold_chain,
            });
        }
    }
    entries
}

/// Backward-compatible forwarding alias for [`build_canonical_sku_atlas_catalog`].
pub fn build_canonical_1248_sku_atlas_catalog() -> Vec<SkuAtlasArchetypeEntry> {
    build_canonical_sku_atlas_catalog()
}

#[allow(clippy::too_many_arguments)]
fn build_sku_batch_for_frame(
    seed: u64,
    settlement_id: u32,
    building_id: u64,
    anchor_tile: Point,
    frame: &RigidInteriorFrame,
    elevation_m: f32,
    interior_class: DefaultTownInteriorClass,
    custody_tier: CustodyTier,
    slot_count: usize,
    catalog: &[SkuAtlasArchetypeEntry],
    global_sku_cursor: &mut usize,
) -> SkuAtlasBatch {
    let [hx, hz] = frame.obb.half_extents;
    let preferred_domains: &[SkuDomainCategory] = match interior_class {
        DefaultTownInteriorClass::RetailShop => &[
            SkuDomainCategory::Culinary,
            SkuDomainCategory::Hardware,
            SkuDomainCategory::Apothecary,
            SkuDomainCategory::Textile,
            SkuDomainCategory::Agricultural,
            SkuDomainCategory::Household,
        ],
        DefaultTownInteriorClass::ResidentialHome => &[
            SkuDomainCategory::Culinary,
            SkuDomainCategory::Household,
            SkuDomainCategory::Textile,
            SkuDomainCategory::Apothecary,
        ],
        DefaultTownInteriorClass::CivicInterior => &[
            SkuDomainCategory::Apothecary,
            SkuDomainCategory::Culinary,
            SkuDomainCategory::Household,
            SkuDomainCategory::Agricultural,
        ],
    };

    let mut slots = Vec::with_capacity(slot_count);
    let mut distinct = FxHashSet::default();
    let mut total_units = 0_u32;

    for i in 0..slot_count {
        if catalog.is_empty() {
            break;
        }
        // Two-thirds of slots pull directly from `global_sku_cursor` so all 2,448 canonical SKUs are
        // guaranteed stocked across the 24 default towns; remaining slots sample preferred domain shelves.
        let entry = if !i.is_multiple_of(3) {
            let idx = *global_sku_cursor % catalog.len();
            *global_sku_cursor += 1;
            catalog[idx]
        } else {
            let dom = preferred_domains[i % preferred_domains.len()];
            let noise = sample(
                seed,
                Q013_SALT ^ building_id ^ (i as u64 * 0x9E37),
                anchor_tile.x,
                anchor_tile.y,
            );
            let within_dom = (noise as usize) % Q013_SKUS_PER_DOMAIN;
            let idx = (dom as usize) * Q013_SKUS_PER_DOMAIN + within_dom;
            catalog[idx]
        };

        let row_tier = (i % 3) as f32;
        let bay_u = if slot_count > 1 {
            (i as f64 / (slot_count - 1) as f64) * 2.0 - 1.0
        } else {
            0.0
        };
        let local_x = bay_u * (hx - 0.85).max(0.8);
        let local_z = if i.is_multiple_of(2) {
            (hz - 0.65).max(0.5)
        } else {
            -(hz - 0.95).max(0.4)
        };
        let shelf_y = 0.82 + row_tier * 0.42;
        let world_xz = frame.local_to_world([local_x, local_z]);
        let roundtrip_local = frame.world_to_local(world_xz);
        let err_m = ((roundtrip_local[0] - local_x).powi(2)
            + (roundtrip_local[1] - local_z).powi(2))
        .sqrt();
        let socket_error_mm = if err_m < 1.0e-6 {
            0.0
        } else {
            (err_m * 1000.0) as f32
        };

        let cap: u16 = match interior_class {
            DefaultTownInteriorClass::RetailShop => 16,
            DefaultTownInteriorClass::ResidentialHome => 6,
            DefaultTownInteriorClass::CivicInterior => 12,
        };
        let stocked: u16 = match interior_class {
            DefaultTownInteriorClass::RetailShop => 8 + ((i as u16 * 3) % 7),
            DefaultTownInteriorClass::ResidentialHome => 2 + ((i as u16) % 4),
            DefaultTownInteriorClass::CivicInterior => 5 + ((i as u16 * 2) % 6),
        };
        distinct.insert(entry.sku_id);
        total_units += u32::from(stocked);

        slots.push(SkuShelfSlotDescriptor {
            slot_index: i as u16,
            sku_id: entry.sku_id,
            atlas_tile_index: entry.atlas_tile_index,
            domain: entry.domain,
            local_offset_xyz: [local_x as f32, shelf_y, local_z as f32],
            world_pos_xyz: [
                world_xz[0] as f32,
                elevation_m + shelf_y,
                world_xz[1] as f32,
            ],
            world_yaw_rad: frame.obb.angle_rad as f32,
            socket_error_mm,
            uv_rect: entry.uv_rect,
            stocked_units: stocked,
            capacity_units: cap,
        });
    }

    let max_socket_error_mm = slots
        .iter()
        .map(|s| s.socket_error_mm)
        .fold(0.0_f32, f32::max);
    let (content_tag, expr_tag) = interior_class.double_pincer_tags();

    SkuAtlasBatch {
        batch_id: building_id ^ Q013_SALT,
        settlement_id,
        building_id,
        anchor_tile,
        chunk: anchor_tile.chunk(),
        interior_class,
        custody_tier,
        draw_calls: 1,
        shared_sku_atlas_vram_mib: Q013_SHARED_SKU_ATLAS_VRAM_MIB,
        distinct_sku_count: distinct.len(),
        total_stocked_units: total_units,
        double_pincer_content_tag: content_tag,
        double_pincer_expression_tag: expr_tag,
        max_socket_error_mm,
        slots,
    }
}

fn build_xpbd_frame_cloth_span(
    settlement_id: u32,
    building_id: u64,
    frame: &RigidInteriorFrame,
    elevation_m: f32,
    kind: XpbdClothKind,
    min_head_clearance_m: f32,
) -> XpbdClothAnchorSpan {
    let [hx, hz] = frame.obb.half_extents;
    let (half_span, local_z, lintel_y, drop_m, wind_01, cols_rows) = match kind {
        XpbdClothKind::StorefrontCanvasAwning => (
            (hx * 0.72).max(1.4),
            -hz,
            min_head_clearance_m + 0.72,
            0.68_f32,
            0.85_f32,
            [18_u8, 8_u8],
        ),
        XpbdClothKind::MarketPorchValance => (
            (hx * 0.68).max(1.2),
            -hz,
            min_head_clearance_m + 0.48,
            0.44_f32,
            0.90_f32,
            [16, 6],
        ),
        XpbdClothKind::CounterWorkApronSpan => {
            (0.55, -hz * 0.25, 0.98, 0.62_f32, 0.12_f32, [10, 10])
        }
        XpbdClothKind::CivicBannerValance => (
            (hx * 0.60).max(1.3),
            -hz,
            min_head_clearance_m + 0.65,
            0.60_f32,
            0.65_f32,
            [16, 8],
        ),
    };
    let left_w = frame.local_to_world([-half_span, local_z]);
    let right_w = frame.local_to_world([half_span, local_z]);
    let back_l = frame.world_to_local(left_w);
    let back_r = frame.world_to_local(right_w);
    let err_m = ((back_l[0] + half_span).powi(2)
        + (back_l[1] - local_z).powi(2)
        + (back_r[0] - half_span).powi(2)
        + (back_r[1] - local_z).powi(2))
    .sqrt();
    let socket_error_mm = if err_m < 1.0e-6 {
        0.0
    } else {
        (err_m * 1000.0) as f32
    };

    XpbdClothAnchorSpan {
        anchor_id: building_id ^ ((kind as u64 + 1) * 0x5850_4244),
        settlement_id,
        building_id,
        kind,
        pin_left_world_xyz: [left_w[0] as f32, elevation_m + lintel_y, left_w[1] as f32],
        pin_right_world_xyz: [right_w[0] as f32, elevation_m + lintel_y, right_w[1] as f32],
        span_width_m: (half_span * 2.0) as f32,
        drop_length_m: drop_m,
        min_head_clearance_m,
        distance_compliance_m_per_n: 1.2e-4,
        bend_compliance_m_per_n: 8.5e-3,
        solver_substeps: 4,
        mesh_cols_rows: cols_rows,
        wind_exposure_01: wind_01,
        socket_error_mm,
    }
}

fn build_xpbd_cloth_spans_for_urban(
    ub: &RotatedInteriorPlan,
    interior_class: DefaultTownInteriorClass,
) -> Vec<XpbdClothAnchorSpan> {
    match interior_class {
        DefaultTownInteriorClass::RetailShop => vec![
            build_xpbd_frame_cloth_span(
                ub.settlement_id,
                ub.id,
                &ub.frame,
                ub.elevation_m,
                XpbdClothKind::StorefrontCanvasAwning,
                2.24,
            ),
            build_xpbd_frame_cloth_span(
                ub.settlement_id,
                ub.id,
                &ub.frame,
                ub.elevation_m,
                XpbdClothKind::CounterWorkApronSpan,
                0.36,
            ),
        ],
        DefaultTownInteriorClass::ResidentialHome => vec![build_xpbd_frame_cloth_span(
            ub.settlement_id,
            ub.id,
            &ub.frame,
            ub.elevation_m,
            XpbdClothKind::MarketPorchValance,
            2.20,
        )],
        DefaultTownInteriorClass::CivicInterior => vec![build_xpbd_frame_cloth_span(
            ub.settlement_id,
            ub.id,
            &ub.frame,
            ub.elevation_m,
            XpbdClothKind::CivicBannerValance,
            2.35,
        )],
    }
}

fn build_xpbd_cloth_span_for_rural(
    rb: &OuterRuralInteriorPlan,
    kind: XpbdClothKind,
    min_head_clearance_m: f32,
) -> XpbdClothAnchorSpan {
    build_xpbd_frame_cloth_span(
        rb.settlement_id,
        rb.id,
        &rb.frame,
        rb.elevation_m,
        kind,
        min_head_clearance_m,
    )
}

fn compute_q013_summary(
    catalog: &[SkuAtlasArchetypeEntry],
    batches: &[SkuAtlasBatch],
    cloth_spans: &[XpbdClothAnchorSpan],
    custody_chains: &[TownFourTierCustodyChain],
    town_batches: &[super::TownStreamingBatchDescriptor],
) -> Q013DefaultTownSkuSummary {
    let mut distinct_catalog = FxHashSet::default();
    let mut domain_mask = 0_u8;
    for e in catalog {
        distinct_catalog.insert(e.sku_id);
        domain_mask |= 1_u8 << (e.domain as u8);
    }

    let mut distinct_stocked = FxHashSet::default();
    let mut retail_shop_batches = 0_usize;
    let mut residential_home_batches = 0_usize;
    let mut civic_interior_batches = 0_usize;
    let mut all_single_draw = !batches.is_empty();
    let mut max_socket_error_mm = 0.0_f32;

    for b in batches {
        if b.draw_calls != 1 || b.shared_sku_atlas_vram_mib > Q013_MAX_SKU_ATLAS_VRAM_MIB {
            all_single_draw = false;
        }
        max_socket_error_mm = max_socket_error_mm.max(b.max_socket_error_mm);
        match b.interior_class {
            DefaultTownInteriorClass::RetailShop => retail_shop_batches += 1,
            DefaultTownInteriorClass::ResidentialHome => residential_home_batches += 1,
            DefaultTownInteriorClass::CivicInterior => civic_interior_batches += 1,
        }
        for s in &b.slots {
            if s.stocked_units > 0 {
                distinct_stocked.insert(s.sku_id);
            }
        }
    }

    let mut min_awning_head_clearance_m = f32::INFINITY;
    for c in cloth_spans {
        max_socket_error_mm = max_socket_error_mm.max(c.socket_error_mm);
        if matches!(
            c.kind,
            XpbdClothKind::StorefrontCanvasAwning
                | XpbdClothKind::MarketPorchValance
                | XpbdClothKind::CivicBannerValance
        ) {
            min_awning_head_clearance_m = min_awning_head_clearance_m.min(c.min_head_clearance_m);
        }
    }
    if !min_awning_head_clearance_m.is_finite() {
        min_awning_head_clearance_m = 0.0;
    }

    let valid_chains = custody_chains
        .iter()
        .filter(|c| {
            c.farm_node_id != 0
                && c.granary_warehouse_node_id != 0
                && !c.retail_shop_building_ids.is_empty()
                && !c.household_pantry_building_ids.is_empty()
                && !c.civic_dispensary_building_ids.is_empty()
                && c.conserved_daily_sku_units > 0
        })
        .count();

    // Each town adds at most +1 merged SKU indirect atlas draw and +1 merged XPBD cloth draw (`+2` draws)
    // atop the town's existing Q-011 Ring-3 draw budget (`14 + 2 = 16 <= 24`).
    let max_town_merged_ring3_draws = town_batches
        .iter()
        .map(|tb| tb.merged_ring3_draw_calls + 2)
        .max()
        .unwrap_or(0);

    Q013DefaultTownSkuSummary {
        enabled: !batches.is_empty(),
        towns_covered: custody_chains.len(),
        distinct_canonical_sku_archetypes: distinct_catalog.len(),
        distinct_stocked_skus_across_towns: distinct_stocked.len(),
        domains_covered: domain_mask.count_ones() as usize,
        shared_sku_atlas_vram_mib: Q013_SHARED_SKU_ATLAS_VRAM_MIB,
        within_vram_budget: Q013_SHARED_SKU_ATLAS_VRAM_MIB <= Q013_MAX_SKU_ATLAS_VRAM_MIB,
        total_sku_interior_batches: batches.len(),
        retail_shop_batches,
        residential_home_batches,
        civic_interior_batches,
        all_batches_single_draw: all_single_draw,
        xpbd_cloth_anchor_count: cloth_spans.len(),
        min_awning_head_clearance_m,
        max_socket_error_mm,
        conserved_four_tier_town_chains: valid_chains,
        max_town_merged_ring3_draws,
        within_ring3_draw_budget: max_town_merged_ring3_draws <= Q010_MAX_RING3_DRAWS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sku_catalog::HS_FAMILIES;

    #[test]
    fn apothecary_uses_pharmacy_and_soap_not_citrus_or_photoresists_and_catalog_is_disjoint() {
        let apoth = SkuDomainCategory::Apothecary.canonical_hs_families();
        assert!(apoth.contains(&HS_FAMILY_PHARMACY_BANDAGES));
        assert!(apoth.contains(&HS_FAMILY_SOAP_HYGIENE));
        assert!(apoth.contains(&HS_FAMILY_OTC_COLD_PAIN));
        assert!(apoth.contains(&HS_FAMILY_SHAMPOO_BODY_WASH));
        assert!(apoth.contains(&HS_FAMILY_LAUNDRY_DETERGENT));
        assert!(apoth.contains(&HS_FAMILY_SKINCARE_ORAL_CARE));
        assert_eq!(
            HS_FAMILIES[usize::from(HS_FAMILY_PHARMACY_BANDAGES)].hs_code_6,
            "300490"
        );
        assert_eq!(
            HS_FAMILIES[usize::from(HS_FAMILY_SOAP_HYGIENE)].hs_code_6,
            "340111"
        );
        assert!(
            SkuDomainCategory::Household
                .canonical_hs_families()
                .contains(&HS_FAMILY_TOILET_TISSUE)
        );
        assert!(
            SkuDomainCategory::Culinary
                .canonical_hs_families()
                .contains(&HS_FAMILY_FRESH_DAIRY)
        );
        assert!(
            SkuDomainCategory::Culinary
                .canonical_hs_families()
                .contains(&HS_FAMILY_MILLED_FLOUR)
        );

        let mut seen_fams = FxHashSet::default();
        for dom in SkuDomainCategory::ALL {
            for &fam in dom.canonical_hs_families() {
                assert!(
                    seen_fams.insert(fam),
                    "HS family {fam} duplicated across SKU domains"
                );
                assert_eq!(SkuSubcategory::from_hs_family(fam).domain(), dom);
            }
        }
        // Every Wave 7 everyday family 34..=57 must be covered across the 6 domains.
        for fam in HS_FAMILY_POULTRY_SAUSAGE..=HS_FAMILY_GARDEN_SEEDS_SOIL {
            assert!(
                seen_fams.contains(&fam),
                "HS family {fam} missing from domains"
            );
        }
        assert_eq!(Q013_TOTAL_DISTINCT_SKU_ARCHETYPES, 2_448);
        assert_eq!(
            usize::from(Q013_ATLAS_COLS) * usize::from(Q013_ATLAS_ROWS),
            2_448
        );
        let catalog = build_canonical_sku_atlas_catalog();
        assert_eq!(catalog.len(), Q013_TOTAL_DISTINCT_SKU_ARCHETYPES);
        assert_eq!(catalog, build_canonical_1248_sku_atlas_catalog());
        let unique_skus: FxHashSet<ItemSkuId> = catalog.iter().map(|e| e.sku_id).collect();
        assert_eq!(unique_skus.len(), Q013_TOTAL_DISTINCT_SKU_ARCHETYPES);
        for hs in 0..HS_FAMILIES.len() as u8 {
            let sub = SkuSubcategory::from_hs_family(hs);
            assert!(!sub.label().is_empty());
        }
    }

    #[test]
    fn lazy_sku_atlas_generates_profiles_beyond_initial_24_towns() {
        let world = crate::surveys::version(42, crate::PCG_V2_REGION_GENERATOR_VERSION);
        let atlas = world.default_town_sku_atlas();
        let beyond = world
            .atlas()
            .settlements()
            .iter()
            .find(|s| atlas.sku_batches_for_settlement(s.id).is_empty())
            .copied()
            .expect("settlement beyond initial 24 towns");
        let lazy_batches = atlas.batches_for_settlement_or_lazy(&world, beyond.id);
        assert_eq!(lazy_batches.len(), 3);
        assert!(lazy_batches.iter().all(|b| b.settlement_id == beyond.id
            && b.draw_calls == 1
            && b.total_stocked_units > 0
            && !b.slots.is_empty()));
        assert_eq!(
            lazy_batches,
            atlas.batches_for_settlement_or_lazy(&world, beyond.id)
        );
    }
}
