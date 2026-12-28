//! `P5.6` / Wave 5 Closed-Loop Typed Multi-Tier Facility Production (`WorkShift` worker-hours +
//! BoM input deduction), Real `FreightReplenishmentOrder` Logistics, Toiletry Stock, and Clinic Loop.

#![warn(clippy::unwrap_used)]

use crate::agents::{AgentId, AgentStore, FLAG_ALIVE};
use crate::economy::accounts::{AccountLedger, base_price_cents};
use crate::economy::spoilage::SpoilageLedger;
use crate::needs::ConditionFlags;
use crate::stock::ItemKind;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use worldgen::{Point, storeys::StoreyPosition};

/// Economic role of a physical world building in the closed-loop supply chain.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum FacilityRole {
    Farm,
    Mill,
    Bakery,
    Dairy,
    SoapPaperWorks,
    #[default]
    Factory,
    Warehouse,
    Grocery,
    Diner,
    Cafe,
    Entertainment,
    Clinic,
    PublicRestroom,
    TextileApparelWorks,
    ClothingShop,
    Laundromat,
    School,
    Library,
    CivicBankPost,
    UtilityPlant,
    SanitationDepot,
    Hotel,
    Bookshop,
    HardwareStore,
}

/// High-level daily-life & supply-chain SKU family bridging `ItemKind` and `worldgen::sku_catalog`
/// WCO HS families (`0..=57`). New variants are strictly appended after `GeneralGoods` for
/// `SLSAVE01` backward compatibility.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum SupplySkuFamily {
    Flour,
    #[default]
    Bread,
    Milk,
    FreshProduce,
    CookedMeal,
    Soap,
    ToiletPaper,
    Medicine,
    Beverage,
    GeneralGoods,
    ButcherSeafood,
    BakeryPastry,
    DryPantry,
    PersonalCare,
    CleaningSupplies,
    ApparelFootwear,
    HardwareElectrical,
    HomewareLinens,
    MediaLeisure,
    FloristGarden,
    Bedding,
}

impl SupplySkuFamily {
    pub const ALL: [Self; 21] = [
        Self::Flour,
        Self::Bread,
        Self::Milk,
        Self::FreshProduce,
        Self::CookedMeal,
        Self::Soap,
        Self::ToiletPaper,
        Self::Medicine,
        Self::Beverage,
        Self::GeneralGoods,
        Self::ButcherSeafood,
        Self::BakeryPastry,
        Self::DryPantry,
        Self::PersonalCare,
        Self::CleaningSupplies,
        Self::ApparelFootwear,
        Self::HardwareElectrical,
        Self::HomewareLinens,
        Self::MediaLeisure,
        Self::FloristGarden,
        Self::Bedding,
    ];

    /// Canonical `stock::ItemKind` backing this supply family.
    pub const fn to_item_kind(self) -> ItemKind {
        match self {
            Self::Flour => ItemKind::CornGrain,
            Self::Bread => ItemKind::Bread,
            Self::Milk => ItemKind::Milk,
            Self::FreshProduce => ItemKind::SaladGreens,
            Self::CookedMeal => ItemKind::PreparedBreakfast,
            Self::Soap => ItemKind::Soap,
            Self::ToiletPaper => ItemKind::BlankPaper,
            Self::Medicine => ItemKind::Bandage,
            Self::Beverage => ItemKind::Tea,
            Self::GeneralGoods => ItemKind::Cloth,
            Self::ButcherSeafood => ItemKind::FishFillet,
            Self::BakeryPastry => ItemKind::PastryBox,
            Self::DryPantry => ItemKind::PastaPack,
            Self::PersonalCare => ItemKind::Shampoo,
            Self::CleaningSupplies => ItemKind::Detergent,
            Self::ApparelFootwear => ItemKind::WinterCoat,
            Self::HardwareElectrical => ItemKind::LightBulb,
            Self::HomewareLinens => ItemKind::CastIronPan,
            Self::MediaLeisure => ItemKind::Paperback,
            Self::FloristGarden => ItemKind::CutFlowers,
            Self::Bedding => ItemKind::BedLinens,
        }
    }

    pub const fn from_item_kind(item: ItemKind) -> Self {
        use ItemKind::*;
        match item {
            CornGrain | SoybeanMeal | PelletedFeed => Self::Flour,
            Bread => Self::Bread,
            Milk | Egg => Self::Milk,
            Apple | Orange | SaladGreens | Mushrooms | Preserves | FruitMash => Self::FreshProduce,
            PreparedBreakfast | ConvenienceSandwich | Popcorn => Self::CookedMeal,
            Ham | Bacon | Meat | FishFillet => Self::ButcherSeafood,
            PastryBox => Self::BakeryPastry,
            Beans | PastaPack | OliveOil | CrudeSoyOil => Self::DryPantry,
            Soap => Self::Soap,
            Toothbrush | Shampoo => Self::PersonalCare,
            Detergent => Self::CleaningSupplies,
            BlankPaper => Self::ToiletPaper,
            Bandage | Antiseptic | ColdMedicine => Self::Medicine,
            Tea | CoffeeGrounds | BrewedCoffee | OrangeJuice | CraftSoda | WaterMeasure => {
                Self::Beverage
            }
            WinterCoat | RainBoots | Umbrella => Self::ApparelFootwear,
            Wrench | Nails | Timber | RoughBoard | Board | SteelStock | SteelBlank
            | TurnedSleeve | BearingSleeve | LightBulb | BatteryPack | Igniter => {
                Self::HardwareElectrical
            }
            BedLinens => Self::Bedding,
            CastIronPan | MokaPot | StonewareMug | GlazedBowl | EarthenwareJug | CeramicPlate
            | Clay | UnfiredMug => Self::HomewareLinens,
            Notebook | Pencil | ReferenceBook | LocalNewspaper | DailyNewspaper | VideoCassette
            | SnowGlobe | PictureBook | Magazine | Paperback | PortableCdPlayer | PhotoBook
            | MusicDisc | Basketball | ReadingGuide | GamingHandheld | AdmissionTicket
            | FilmCan => Self::MediaLeisure,
            CutFlowers | Manure => Self::FloristGarden,
            Cloth | Fiber | Spool | DepositSlip | CoinRoll => Self::GeneralGoods,
        }
    }

    /// Corresponding WCO HS family index in `worldgen::sku_catalog::HS_FAMILIES` (`0..=57`).
    pub const fn hs_family_id(self) -> u8 {
        match self {
            Self::Soap => 29,
            Self::ToiletPaper => 30,
            Self::Medicine => 31,
            Self::Milk => 32,
            Self::Flour => 33,
            Self::Bread => 8,
            Self::FreshProduce => 3,
            Self::CookedMeal => 0,
            Self::Beverage => 5,
            Self::GeneralGoods => 11,
            Self::ButcherSeafood => 35,
            Self::BakeryPastry => 39,
            Self::DryPantry => 37,
            Self::PersonalCare => 42,
            Self::CleaningSupplies => 43,
            Self::ApparelFootwear => 45,
            Self::HardwareElectrical => 50,
            Self::HomewareLinens => worldgen::sku_catalog::HS_FAMILY_COOKWARE_CUTLERY,
            Self::Bedding => worldgen::sku_catalog::HS_FAMILY_BEDDING_LINENS,
            Self::MediaLeisure => 55,
            Self::FloristGarden => 56,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Flour => "Milled Flour",
            Self::Bread => "Fresh Bread",
            Self::Milk => "Fresh Milk",
            Self::FreshProduce => "Fresh Produce",
            Self::CookedMeal => "Prepared Meals",
            Self::Soap => "Bath Soap",
            Self::ToiletPaper => "Toilet Tissue",
            Self::Medicine => "OTC Medicine",
            Self::Beverage => "Beverages",
            Self::GeneralGoods => "General Goods",
            Self::ButcherSeafood => "Butcher & Seafood",
            Self::BakeryPastry => "Bakery & Pastries",
            Self::DryPantry => "Dry Pantry & Oils",
            Self::PersonalCare => "Personal Care",
            Self::CleaningSupplies => "Cleaning Supplies",
            Self::ApparelFootwear => "Apparel & Rainwear",
            Self::HardwareElectrical => "Hardware & Electrical",
            Self::HomewareLinens => "Housewares",
            Self::Bedding => "Bedding & Linens",
            Self::MediaLeisure => "Books & Media",
            Self::FloristGarden => "Florist & Garden",
        }
    }

    pub const fn is_refrigerated(self) -> bool {
        matches!(
            self,
            Self::Milk | Self::FreshProduce | Self::CookedMeal | Self::ButcherSeafood
        )
    }

    /// Wholesale transfer price in integer cents per unit (`65%` of retail base, min `25` cents).
    pub const fn wholesale_unit_cents(self) -> i64 {
        let raw = (base_price_cents(self.to_item_kind()) * 65) / 100;
        if raw < 25 { 25 } else { raw }
    }
}

impl FacilityRole {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Farm => "Farm",
            Self::Mill => "Grain Mill",
            Self::Bakery => "Bakery",
            Self::Dairy => "Dairy",
            Self::SoapPaperWorks => "Soap & Paper Works",
            Self::Factory => "Factory",
            Self::Warehouse => "Warehouse",
            Self::Grocery => "Grocery",
            Self::Diner => "Diner",
            Self::Cafe => "Cafe",
            Self::Entertainment => "Entertainment Venue",
            Self::Clinic => "Clinic & Pharmacy",
            Self::PublicRestroom => "Public Restroom",
            Self::TextileApparelWorks => "Textile & Apparel Works",
            Self::ClothingShop => "Clothing Shop",
            Self::Laundromat => "Laundromat",
            Self::School => "School",
            Self::Library => "Public Library",
            Self::CivicBankPost => "Civic Bank & Post",
            Self::UtilityPlant => "Utility Plant",
            Self::SanitationDepot => "Sanitation Depot",
            Self::Hotel => "Hotel",
            Self::Bookshop => "Bookshop",
            Self::HardwareStore => "Hardware Store",
        }
    }

    /// High-level macroeconomic labor sector owning this facility role.
    pub const fn labor_sector(self) -> crate::economy::labor_market::LaborSector {
        use crate::economy::labor_market::LaborSector;
        match self {
            Self::Farm | Self::Mill | Self::Bakery | Self::Dairy => LaborSector::AgricultureFood,
            Self::SoapPaperWorks | Self::Factory | Self::TextileApparelWorks => {
                LaborSector::ManufacturingApparel
            }
            Self::Warehouse => LaborSector::LogisticsFreight,
            Self::Hotel
            | Self::Grocery
            | Self::Diner
            | Self::Cafe
            | Self::Bookshop
            | Self::HardwareStore
            | Self::ClothingShop
            | Self::Laundromat => LaborSector::RetailHospitality,
            Self::Clinic => LaborSector::HealthcarePharmacy,
            Self::PublicRestroom | Self::SanitationDepot | Self::UtilityPlant => {
                LaborSector::SanitationUtilities
            }
            Self::School | Self::Library | Self::CivicBankPost => LaborSector::EducationCivic,
            Self::Entertainment => LaborSector::EntertainmentLeisure,
        }
    }

    /// Human-readable occupation title for an adult employed at this facility role.
    pub const fn occupation_label(self) -> &'static str {
        match self {
            Self::Farm => "Farmhand",
            Self::Mill => "Grain Miller",
            Self::Bakery => "Baker",
            Self::Dairy => "Dairy Worker",
            Self::SoapPaperWorks => "Soap & Paper Operator",
            Self::Factory => "Factory Machinist",
            Self::Warehouse => "Freight Driver",
            Self::Grocery => "Grocery Clerk",
            Self::Diner => "Diner Cook",
            Self::Cafe => "Barista",
            Self::Entertainment => "Venue Host",
            Self::Clinic => "Clinic Clinician",
            Self::PublicRestroom => "Sanitation Attendant",
            Self::TextileApparelWorks => "Apparel Maker",
            Self::ClothingShop => "Clothing Clerk",
            Self::Laundromat => "Laundromat Attendant",
            Self::School => "School Teacher",
            Self::Library => "Librarian",
            Self::CivicBankPost => "Civic Bank Clerk",
            Self::UtilityPlant => "Utility Technician",
            Self::SanitationDepot => "Sanitation Specialist",
            Self::Hotel => "Hotel Receptionist",
            Self::Bookshop => "Bookseller",
            Self::HardwareStore => "Hardware Clerk",
        }
    }

    /// Canonical 1-byte workwear/role code shared across client character dress & inspector HUDs:
    /// `1=Agr/Farm`, `2=Mfg`, `3=Logistics`, `4=Retail`, `5=Kitchen/Hosp`, `6=Clinic`,
    /// `7=Sanitation/Util`, `8=Civic/Edu`, `9=Entertainment`.
    pub const fn work_role_code(self) -> u8 {
        match self {
            Self::Farm | Self::Mill | Self::Dairy => 1,
            Self::Factory | Self::SoapPaperWorks | Self::TextileApparelWorks => 2,
            Self::Warehouse => 3,
            Self::Grocery
            | Self::Bookshop
            | Self::HardwareStore
            | Self::ClothingShop
            | Self::Laundromat => 4,
            Self::Diner | Self::Cafe | Self::Bakery | Self::Hotel => 5,
            Self::Clinic => 6,
            Self::PublicRestroom | Self::SanitationDepot | Self::UtilityPlant => 7,
            Self::School | Self::Library | Self::CivicBankPost => 8,
            Self::Entertainment => 9,
        }
    }

    /// Default daily staffed worker-shift target used by `VenueDemandState` and `LaborMarketState`.
    pub const fn default_target_staff_shifts_per_day(self) -> u8 {
        match self {
            Self::Cafe | Self::Laundromat | Self::Library | Self::PublicRestroom => 1,
            Self::Grocery
            | Self::Diner
            | Self::Entertainment
            | Self::Clinic
            | Self::Warehouse
            | Self::Bookshop
            | Self::HardwareStore
            | Self::ClothingShop
            | Self::TextileApparelWorks
            | Self::School
            | Self::CivicBankPost
            | Self::UtilityPlant
            | Self::SanitationDepot
            | Self::Hotel
            | Self::Farm
            | Self::Mill
            | Self::Bakery
            | Self::Dairy
            | Self::SoapPaperWorks
            | Self::Factory => 2,
        }
    }

    /// True for municipal public-service employers funded from `AccountId::Municipality`.
    pub const fn is_municipal_employer(self) -> bool {
        matches!(
            self,
            Self::PublicRestroom
                | Self::SanitationDepot
                | Self::UtilityPlant
                | Self::School
                | Self::Library
                | Self::CivicBankPost
        )
    }

    pub const fn default_sku_family(self) -> SupplySkuFamily {
        match self {
            Self::Farm => SupplySkuFamily::FreshProduce,
            Self::Mill => SupplySkuFamily::Flour,
            Self::Bakery => SupplySkuFamily::Bread,
            Self::Dairy => SupplySkuFamily::Milk,
            Self::SoapPaperWorks | Self::Laundromat => SupplySkuFamily::Soap,
            Self::Factory | Self::TextileApparelWorks | Self::ClothingShop | Self::UtilityPlant => {
                SupplySkuFamily::GeneralGoods
            }
            Self::Warehouse => SupplySkuFamily::Bread,
            Self::Grocery => SupplySkuFamily::Bread,
            Self::HardwareStore => SupplySkuFamily::HardwareElectrical,
            Self::Bookshop => SupplySkuFamily::MediaLeisure,
            Self::Diner => SupplySkuFamily::CookedMeal,
            Self::Cafe => SupplySkuFamily::Beverage,
            Self::Entertainment => SupplySkuFamily::Beverage,
            Self::Clinic => SupplySkuFamily::Medicine,
            Self::Hotel => SupplySkuFamily::Bedding,
            Self::PublicRestroom
            | Self::SanitationDepot
            | Self::School
            | Self::Library
            | Self::CivicBankPost => SupplySkuFamily::ToiletPaper,
        }
    }

    pub const fn default_output_item(self) -> ItemKind {
        self.default_sku_family().to_item_kind()
    }

    /// Hourly shift wage in integer cents paid to workers completing `WorkShift` hours.
    pub const fn hourly_wage_cents(self) -> i64 {
        match self {
            Self::Farm => 1_400,
            Self::Mill => 1_550,
            Self::Bakery => 1_500,
            Self::Dairy => 1_500,
            Self::SoapPaperWorks => 1_650,
            Self::Factory => 1_800,
            Self::Warehouse => 1_600,
            Self::Grocery => 1_350,
            Self::Diner => 1_300,
            Self::Cafe => 1_250,
            Self::Entertainment => 1_350,
            Self::Clinic => 2_400,
            Self::PublicRestroom => 1_200,
            Self::TextileApparelWorks => 1_650,
            Self::Bookshop | Self::HardwareStore | Self::ClothingShop => 1_400,
            Self::Laundromat => 1_300,
            Self::School => 1_950,
            Self::Library => 1_650,
            Self::CivicBankPost => 1_850,
            Self::UtilityPlant => 2_150,
            Self::SanitationDepot => 1_550,
            Self::Hotel => 1_500,
        }
    }

    /// Bill-of-Materials inputs consumed per 4 finished output units.
    pub const fn bom_inputs(self) -> &'static [(SupplySkuFamily, u16)] {
        match self {
            Self::Bakery => &[(SupplySkuFamily::Flour, 1)],
            Self::Diner => &[
                (SupplySkuFamily::FreshProduce, 1),
                (SupplySkuFamily::Bread, 1),
            ],
            _ => &[],
        }
    }

    /// Standard operating window `(open_minute, close_minute)` in `[0, 1440]`.
    pub const fn open_hours(self) -> (u16, u16) {
        match self {
            Self::Grocery => (7 * 60, 22 * 60),
            Self::Bookshop | Self::HardwareStore | Self::ClothingShop => (9 * 60, 21 * 60),
            Self::Laundromat => (6 * 60, 23 * 60),
            Self::Diner => (6 * 60, 23 * 60),
            Self::Cafe => (6 * 60, 20 * 60),
            Self::Entertainment => (10 * 60, 24 * 60),
            Self::School => (7 * 60 + 30, 15 * 60 + 30),
            Self::Library => (8 * 60, 21 * 60),
            Self::CivicBankPost => (8 * 60, 18 * 60),
            Self::Hotel
            | Self::Clinic
            | Self::PublicRestroom
            | Self::UtilityPlant
            | Self::SanitationDepot => (0, 24 * 60),
            Self::Farm
            | Self::Mill
            | Self::Bakery
            | Self::Dairy
            | Self::SoapPaperWorks
            | Self::Factory
            | Self::TextileApparelWorks
            | Self::Warehouse => (6 * 60, 20 * 60),
        }
    }

    pub const fn is_open_at_minute(self, minute: u16) -> bool {
        let m = minute % 1_440;
        let (open, close) = self.open_hours();
        if open == 0 && close >= 1_440 {
            return true;
        }
        m >= open && m < close
    }

    pub const fn is_upstream_producer(self) -> bool {
        matches!(
            self,
            Self::Farm
                | Self::Mill
                | Self::Bakery
                | Self::Dairy
                | Self::SoapPaperWorks
                | Self::Factory
                | Self::TextileApparelWorks
        )
    }

    pub const fn is_retail_or_service(self) -> bool {
        matches!(
            self,
            Self::Grocery
                | Self::Diner
                | Self::Cafe
                | Self::Entertainment
                | Self::Clinic
                | Self::PublicRestroom
                | Self::Bookshop
                | Self::HardwareStore
                | Self::ClothingShop
                | Self::Laundromat
                | Self::School
                | Self::Library
                | Self::CivicBankPost
                | Self::UtilityPlant
                | Self::SanitationDepot
                | Self::Hotel
        )
    }

    /// SKU families that this facility stocks and reorders when below threshold.
    pub const fn stocked_families(self) -> &'static [SupplySkuFamily] {
        match self {
            Self::Grocery => &[
                SupplySkuFamily::Bread,
                SupplySkuFamily::Milk,
                SupplySkuFamily::FreshProduce,
                SupplySkuFamily::ButcherSeafood,
                SupplySkuFamily::BakeryPastry,
                SupplySkuFamily::DryPantry,
                SupplySkuFamily::Soap,
                SupplySkuFamily::PersonalCare,
                SupplySkuFamily::CleaningSupplies,
                SupplySkuFamily::ToiletPaper,
                SupplySkuFamily::Medicine,
                SupplySkuFamily::Beverage,
                SupplySkuFamily::HardwareElectrical,
                SupplySkuFamily::HomewareLinens,
                SupplySkuFamily::FloristGarden,
            ],
            Self::Bookshop => &[SupplySkuFamily::MediaLeisure],
            Self::HardwareStore => &[
                SupplySkuFamily::HardwareElectrical,
                SupplySkuFamily::HomewareLinens,
            ],
            Self::ClothingShop => &[
                SupplySkuFamily::GeneralGoods,
                SupplySkuFamily::ApparelFootwear,
                SupplySkuFamily::Bedding,
                SupplySkuFamily::Soap,
                SupplySkuFamily::ToiletPaper,
            ],
            Self::Laundromat => &[
                SupplySkuFamily::Soap,
                SupplySkuFamily::CleaningSupplies,
                SupplySkuFamily::ToiletPaper,
            ],
            Self::Diner => &[
                SupplySkuFamily::CookedMeal,
                SupplySkuFamily::Bread,
                SupplySkuFamily::ButcherSeafood,
                SupplySkuFamily::DryPantry,
                SupplySkuFamily::FreshProduce,
                SupplySkuFamily::Milk,
                SupplySkuFamily::Beverage,
                SupplySkuFamily::Soap,
                SupplySkuFamily::ToiletPaper,
            ],
            Self::Cafe => &[
                SupplySkuFamily::Beverage,
                SupplySkuFamily::Bread,
                SupplySkuFamily::BakeryPastry,
                SupplySkuFamily::Milk,
                SupplySkuFamily::Soap,
                SupplySkuFamily::ToiletPaper,
            ],
            Self::Entertainment => &[
                SupplySkuFamily::Beverage,
                SupplySkuFamily::BakeryPastry,
                SupplySkuFamily::CookedMeal,
                SupplySkuFamily::MediaLeisure,
                SupplySkuFamily::Soap,
                SupplySkuFamily::ToiletPaper,
            ],
            Self::Hotel => &[
                SupplySkuFamily::Bedding,
                SupplySkuFamily::Soap,
                SupplySkuFamily::ToiletPaper,
                SupplySkuFamily::CleaningSupplies,
            ],
            Self::Clinic => &[
                SupplySkuFamily::Medicine,
                SupplySkuFamily::PersonalCare,
                SupplySkuFamily::Soap,
                SupplySkuFamily::ToiletPaper,
            ],
            Self::PublicRestroom
            | Self::SanitationDepot
            | Self::School
            | Self::Library
            | Self::CivicBankPost
            | Self::UtilityPlant => &[SupplySkuFamily::ToiletPaper, SupplySkuFamily::Soap],
            Self::Warehouse => &SupplySkuFamily::ALL,
            Self::Bakery => &[SupplySkuFamily::Flour],
            _ => &[],
        }
    }

    pub const fn reorder_threshold(self, sku: SupplySkuFamily) -> u16 {
        match (self, sku) {
            (
                Self::Grocery,
                SupplySkuFamily::Bread | SupplySkuFamily::Milk | SupplySkuFamily::FreshProduce,
            ) => 10,
            (
                Self::Grocery,
                SupplySkuFamily::ButcherSeafood
                | SupplySkuFamily::DryPantry
                | SupplySkuFamily::BakeryPastry
                | SupplySkuFamily::PersonalCare
                | SupplySkuFamily::CleaningSupplies,
            ) => 6,
            (Self::Grocery, _) => 6,
            (
                Self::ClothingShop,
                SupplySkuFamily::GeneralGoods | SupplySkuFamily::ApparelFootwear,
            ) => 8,
            (Self::Bookshop | Self::HardwareStore | Self::ClothingShop, _) => 4,
            (Self::Laundromat, SupplySkuFamily::Soap | SupplySkuFamily::CleaningSupplies) => 6,
            (Self::Laundromat, _) => 4,
            (
                Self::Diner,
                SupplySkuFamily::CookedMeal
                | SupplySkuFamily::Bread
                | SupplySkuFamily::FreshProduce,
            ) => 8,
            (Self::Diner | Self::Cafe | Self::Entertainment, _) => 4,
            (Self::Clinic, SupplySkuFamily::Medicine) => 8,
            (Self::Clinic, _) => 4,
            (Self::SanitationDepot, _) => 10,
            (
                Self::PublicRestroom
                | Self::School
                | Self::Library
                | Self::CivicBankPost
                | Self::UtilityPlant,
                _,
            ) => 4,
            (Self::Bakery, SupplySkuFamily::Flour) => 6,
            (Self::Warehouse, _) => 12,
            _ => 0,
        }
    }

    pub const fn target_stock(self, sku: SupplySkuFamily) -> u16 {
        let doubled = self.reorder_threshold(sku).saturating_mul(2);
        if doubled > 8 { doubled } else { 8 }
    }

    pub const fn default_base_units_per_day(self) -> u16 {
        match self {
            Self::Farm => 48,
            Self::Mill => 44,
            Self::Bakery => 56,
            Self::Dairy => 40,
            Self::SoapPaperWorks => 44,
            Self::TextileApparelWorks => 40,
            Self::Factory => 36,
            _ => 24,
        }
    }
}

/// Active physical freight replenishment order moving real stock from upstream facility/warehouse
/// to a retail shop, diner kitchen, clinic, bakery, or public restroom.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FreightReplenishmentOrder {
    pub id: u64,
    pub origin: Point,
    pub dest: Point,
    pub sku_family: SupplySkuFamily,
    pub qty: u16,
    pub progress_01: f32,
    pub in_transit: bool,
}

/// A retail delivery is payable by one leaseholder on receipt. Saving
/// the signed address prevents a vacated flat from receiving the order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeDelivery {
    pub household: u64,
    pub address: StoreyPosition,
    pub unit_cents: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreightOrderMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<HomeDelivery>,
    pub departed_tick: u64,
    pub duration_ticks: u64,
    pub wholesale_cents: i64,
    /// True when the shipment pulls from the regional trade gateway rather than a local building.
    pub from_regional_gateway: bool,
}

/// Cleanliness threshold below which a restroom triggers hygiene/comfort/stress penalties
/// and sanitation hiring/cleaning demand.
pub const DIRTY_CLEANLINESS_THRESHOLD: f32 = 0.45;

fn default_cleanliness_01() -> f32 {
    1.0
}

/// Consumable toiletry inventory and physical cleanliness state at a residential bath
/// or public restroom.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToiletryStock {
    pub toilet_paper_rolls: u16,
    pub soap_uses: u16,
    #[serde(default = "default_cleanliness_01")]
    pub cleanliness_01: f32,
    #[serde(default)]
    pub last_cleaned_tick: u64,
}

impl Default for ToiletryStock {
    fn default() -> Self {
        Self {
            toilet_paper_rolls: 0,
            soap_uses: 0,
            cleanliness_01: 1.0,
            last_cleaned_tick: 0,
        }
    }
}

impl ToiletryStock {
    pub const fn new(toilet_paper_rolls: u16, soap_uses: u16) -> Self {
        Self {
            toilet_paper_rolls,
            soap_uses,
            cleanliness_01: 1.0,
            last_cleaned_tick: 0,
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.cleanliness_01 < DIRTY_CLEANLINESS_THRESHOLD
    }
}

/// Outcome returned by `Sandbox::consume_toiletry_supply`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToiletryConsumptionResult {
    pub toilet_paper_used: u16,
    pub soap_used: u16,
    pub remaining_toilet_paper: u16,
    pub remaining_soap: u16,
    pub stocked: bool,
    pub reorder_triggered: bool,
    #[serde(default = "default_cleanliness_01")]
    pub cleanliness_01: f32,
    #[serde(default)]
    pub dirty_penalty_applied: bool,
}

impl Default for ToiletryConsumptionResult {
    fn default() -> Self {
        Self {
            toilet_paper_used: 0,
            soap_used: 0,
            remaining_toilet_paper: 0,
            remaining_soap: 0,
            stocked: false,
            reorder_triggered: false,
            cleanliness_01: 1.0,
            dirty_penalty_applied: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OffsiteFactoryState {
    pub site: Point,
    pub output_item: ItemKind,
    pub base_units_per_day: u16,
    pub wage_per_worker_cents: i64,
    pub assigned_workers: Vec<AgentId>,
    pub assigned_household_ids: Vec<u64>,
    pub supply_destination: Option<Point>,
    pub delivery_blocked_until_tick: u64,
    pub progress_milli_units: u64,
    pub total_produced: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClinicPhase {
    Admitted,
    Treated,
    Discharged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClinicAdmission {
    pub agent: AgentId,
    pub hospital: Point,
    pub bed: StoreyPosition,
    pub admitted_tick: u64,
    pub treated_tick: Option<u64>,
    pub phase: ClinicPhase,
}

#[derive(Clone, Debug, Default)]
pub struct ProductionAndClinicLedger {
    pub factories: FxHashMap<Point, OffsiteFactoryState>,
    pub admissions: FxHashMap<AgentId, ClinicAdmission>,
    pub total_discharged: u64,
    /// Wave 5 typed facility registry (stored outside `OffsiteFactoryState` for `SLSAVE01` compat).
    pub facility_roles: FxHashMap<Point, FacilityRole>,
    /// Completed `WorkShift` worker-hours queued to drive real BoM production.
    pub facility_work_hours: FxHashMap<Point, f32>,
    /// Cumulative worker-hours logged via `pay_work_shift_wage`.
    pub total_shift_hours_logged: f64,
    /// Cumulative shift wages paid via `pay_work_shift_wage`.
    pub total_wages_paid_cents: i64,
    /// Active freight replenishment deliveries in transit across the region.
    pub freight_orders: Vec<FreightReplenishmentOrder>,
    pub freight_meta: FxHashMap<u64, FreightOrderMeta>,
    pub next_freight_order_id: u64,
    pub total_freight_deliveries_completed: u64,
}

impl ProductionAndClinicLedger {
    pub fn register_factory(
        &mut self,
        site: Point,
        output_item: ItemKind,
        base_units_per_day: u16,
        wage_per_worker_cents: i64,
        supply_destination: Option<Point>,
    ) {
        self.factories.entry(site).or_insert(OffsiteFactoryState {
            site,
            output_item,
            base_units_per_day: base_units_per_day.max(1),
            wage_per_worker_cents: wage_per_worker_cents.max(100),
            assigned_workers: Vec::new(),
            assigned_household_ids: Vec::new(),
            supply_destination,
            delivery_blocked_until_tick: 0,
            progress_milli_units: 0,
            total_produced: 0,
        });
    }

    /// Register a typed facility in the multi-tier supply chain (`Farm`, `Mill`, `Bakery`,
    /// `Dairy`, `SoapPaperWorks`, `Factory`, `Warehouse`, `Grocery`, `Diner`, `Cafe`,
    /// `Entertainment`, `Clinic`, `PublicRestroom`).
    pub fn register_typed_facility(
        &mut self,
        site: Point,
        role: FacilityRole,
        output_item: ItemKind,
        base_units_per_day: u16,
        wage_per_hour_cents: i64,
        supply_destination: Option<Point>,
    ) {
        self.facility_roles.insert(site, role);
        if role.is_upstream_producer() || role == FacilityRole::Warehouse {
            let entry = self.factories.entry(site).or_insert(OffsiteFactoryState {
                site,
                output_item,
                base_units_per_day: base_units_per_day.max(1),
                wage_per_worker_cents: wage_per_hour_cents.max(100),
                assigned_workers: Vec::new(),
                assigned_household_ids: Vec::new(),
                supply_destination,
                delivery_blocked_until_tick: 0,
                progress_milli_units: 0,
                total_produced: 0,
            });
            entry.output_item = output_item;
            entry.base_units_per_day = base_units_per_day.max(1);
            entry.wage_per_worker_cents = wage_per_hour_cents.max(100);
            if supply_destination.is_some() {
                entry.supply_destination = supply_destination;
            }
        }
    }

    pub fn role_of(&self, site: Point) -> Option<FacilityRole> {
        self.facility_roles.get(&site).copied()
    }

    pub fn record_completed_shift_hours(&mut self, site: Point, role: FacilityRole, hours: f32) {
        if !hours.is_finite() || hours <= 0.0 {
            return;
        }
        let clamped = hours.clamp(0.0, 24.0);
        self.facility_roles.entry(site).or_insert(role);
        *self.facility_work_hours.entry(site).or_insert(0.0) += clamped;
        self.total_shift_hours_logged += f64::from(clamped);
    }

    pub fn assign_worker(&mut self, site: Point, agent: AgentId, household_id: Option<u64>) {
        if let Some(f) = self.factories.get_mut(&site) {
            if !f.assigned_workers.contains(&agent) {
                f.assigned_workers.push(agent);
            }
            if let Some(hid) = household_id
                && !f.assigned_household_ids.contains(&hid)
            {
                f.assigned_household_ids.push(hid);
            }
        }
    }

    pub fn unassign_worker(&mut self, site: Point, agent: AgentId) {
        if let Some(f) = self.factories.get_mut(&site) {
            f.assigned_workers.retain(|&w| w != agent);
        }
    }

    pub fn healthy_worker_ratio(factory: &OffsiteFactoryState, agents: &AgentStore) -> f32 {
        if factory.assigned_workers.is_empty() {
            return 1.0;
        }
        let mut healthy = 0usize;
        for &w in &factory.assigned_workers {
            if !agents.is_alive(w) {
                continue;
            }
            let conds = agents.conditions_of(w);
            let needs = agents.needs_of(w);
            if !conds.any_medical() && needs.health >= 50 && needs.hunger < 90 {
                healthy += 1;
            }
        }
        healthy as f32 / factory.assigned_workers.len() as f32
    }

    pub fn has_active_order(&self, dest: Point, sku_family: SupplySkuFamily) -> bool {
        self.freight_orders
            .iter()
            .any(|o| o.in_transit && o.dest == dest && o.sku_family == sku_family)
    }

    /// Enqueue a real `FreightReplenishmentOrder` from `origin` to `dest` with distance-scaled
    /// transit duration (`20..=240` ticks).
    #[allow(clippy::too_many_arguments)]
    pub fn enqueue_freight_order(
        &mut self,
        origin: Point,
        dest: Point,
        sku_family: SupplySkuFamily,
        qty: u16,
        now_tick: u64,
        wholesale_cents: i64,
        from_regional_gateway: bool,
    ) -> Option<FreightReplenishmentOrder> {
        if qty == 0 || self.has_active_order(dest, sku_family) {
            return None;
        }
        self.next_freight_order_id = self.next_freight_order_id.saturating_add(1);
        let id = self.next_freight_order_id;
        let dist = u64::from(origin.x.abs_diff(dest.x)) + u64::from(origin.y.abs_diff(dest.y));
        let duration_ticks = (20 + dist / 8).clamp(20, 240);
        let order = FreightReplenishmentOrder {
            id,
            origin,
            dest,
            sku_family,
            qty,
            progress_01: 0.0,
            in_transit: true,
        };
        self.freight_orders.push(order);
        self.freight_meta.insert(
            id,
            FreightOrderMeta {
                home: None,
                departed_tick: now_tick,
                duration_ticks,
                wholesale_cents: wholesale_cents.max(0),
                from_regional_gateway,
            },
        );
        Some(order)
    }

    /// Advance in-transit freight orders by `elapsed_ticks` (pausing any order whose destination
    /// has a blocked delivery truck!). Returns orders that reached `progress_01 >= 1.0`.
    pub fn advance_freight_orders(
        &mut self,
        elapsed_ticks: u64,
        blocked_destinations: &[Point],
    ) -> Vec<(FreightReplenishmentOrder, FreightOrderMeta)> {
        self.advance_freight_orders_with_staffing(elapsed_ticks, blocked_destinations, 1.0)
    }

    /// Advance in-transit freight orders scaled by live logistics/warehouse staffing speed
    /// (`speed_multiplier` clamped to `[0.20, 2.00]`). Shortages slow freight transit and build
    /// backlogs that raise `LogisticsFreight` wages; hiring drivers accelerates deliveries.
    pub fn advance_freight_orders_with_staffing(
        &mut self,
        elapsed_ticks: u64,
        blocked_destinations: &[Point],
        speed_multiplier: f32,
    ) -> Vec<(FreightReplenishmentOrder, FreightOrderMeta)> {
        if elapsed_ticks == 0 || self.freight_orders.is_empty() {
            return Vec::new();
        }
        let speed = if speed_multiplier.is_finite() {
            speed_multiplier.clamp(0.20, 2.00)
        } else {
            1.0
        };
        let mut delivered = Vec::new();
        let mut keep = Vec::with_capacity(self.freight_orders.len());
        for mut order in self.freight_orders.drain(..) {
            if !order.in_transit {
                continue;
            }
            if blocked_destinations.contains(&order.dest) {
                keep.push(order);
                continue;
            }
            let meta = self
                .freight_meta
                .get(&order.id)
                .copied()
                .unwrap_or(FreightOrderMeta {
                    home: None,
                    departed_tick: 0,
                    duration_ticks: 30,
                    wholesale_cents: order.sku_family.wholesale_unit_cents() * i64::from(order.qty),
                    from_regional_gateway: false,
                });
            let step = (elapsed_ticks as f32 * speed) / (meta.duration_ticks.max(1) as f32);
            order.progress_01 = (order.progress_01 + step).clamp(0.0, 1.0);
            if order.progress_01 >= 1.0 - 1e-4 {
                order.progress_01 = 1.0;
                order.in_transit = false;
                self.freight_meta.remove(&order.id);
                self.total_freight_deliveries_completed =
                    self.total_freight_deliveries_completed.saturating_add(1);
                delivered.push((order, meta));
            } else {
                keep.push(order);
            }
        }
        self.freight_orders = keep;
        delivered
    }

    /// Step typed facilities over `elapsed_ticks`:
    /// - Production scales by completed `WorkShift` worker-hours + BoM inputs + power + worker health.
    /// - Passive payroll is REMOVED (real wages flow strictly through `pay_work_shift_wage`).
    /// - Finished goods stage at the facility site (or ship via `FreightReplenishmentOrder`).
    pub fn step_factories(
        &mut self,
        elapsed_ticks: u64,
        _now_tick: u64,
        agents: &AgentStore,
        spoilage: &mut SpoilageLedger,
        _accounts: &mut AccountLedger,
        has_power: impl Fn(Point) -> bool,
    ) -> u64 {
        if elapsed_ticks == 0 {
            return 0;
        }
        let warehouses: Vec<Point> = self
            .facility_roles
            .iter()
            .filter_map(|(&pt, &role)| (role == FacilityRole::Warehouse).then_some(pt))
            .collect();

        let mut produced_total = 0u64;
        let site_keys: Vec<Point> = self.factories.keys().copied().collect();
        for site in site_keys {
            let role = self.facility_roles.get(&site).copied();
            if role == Some(FacilityRole::Warehouse) {
                continue;
            }
            if !has_power(site) {
                continue;
            }
            let Some(factory) = self.factories.get_mut(&site) else {
                continue;
            };
            let ratio = Self::healthy_worker_ratio(factory, agents);
            if ratio <= 0.0 {
                continue;
            }

            let pending_hours = self.facility_work_hours.remove(&site).unwrap_or(0.0);
            if pending_hours > 0.0 {
                let shift_milli = ((u64::from(factory.base_units_per_day) * 1_000) as f64
                    * (f64::from(pending_hours) / 8.0)
                    * f64::from(ratio))
                .round() as u64;
                factory.progress_milli_units = factory
                    .progress_milli_units
                    .saturating_add(shift_milli.max(1));
            } else if role.is_none() || factory.assigned_workers.is_empty() {
                // Legacy untyped factories or unassigned rural farms keep deterministic trickle.
                let rate_milli_per_tick = ((u64::from(factory.base_units_per_day) * 1_000) as f32
                    * ratio
                    / 1_440.0) as u64;
                factory.progress_milli_units = factory
                    .progress_milli_units
                    .saturating_add(rate_milli_per_tick.saturating_mul(elapsed_ticks));
            } else {
                // Typed staffed facilities await real completed WorkShift hours!
                continue;
            }

            let mut whole = (factory.progress_milli_units / 1_000) as u16;
            if whole == 0 {
                continue;
            }

            // Strictly mass-conserving BoM input gating for processors (e.g. Bakery consumes Flour).
            if let Some(r) = role {
                let bom = r.bom_inputs();
                if !bom.is_empty() {
                    for &(in_sku, units_per_4) in bom {
                        let in_item = in_sku.to_item_kind();
                        let mut avail = u32::from(spoilage.site_qty(site, in_item));
                        for &wh in &warehouses {
                            avail = avail.saturating_add(u32::from(spoilage.site_qty(wh, in_item)));
                        }
                        let max_out = (avail.saturating_mul(4)) / u32::from(units_per_4.max(1));
                        whole = whole.min(max_out.min(u32::from(u16::MAX)) as u16);
                    }
                    if whole == 0 {
                        continue;
                    }
                    for &(in_sku, units_per_4) in bom {
                        let in_item = in_sku.to_item_kind();
                        let mut needed =
                            ((u32::from(whole) * u32::from(units_per_4)).div_ceil(4)) as u16;
                        let used_local = spoilage.consume_from_site(site, in_item, needed);
                        needed = needed.saturating_sub(used_local);
                        for &wh in &warehouses {
                            if needed == 0 {
                                break;
                            }
                            let used_wh = spoilage.consume_from_site(wh, in_item, needed);
                            needed = needed.saturating_sub(used_wh);
                        }
                    }
                }
            }

            let consumed_milli = u64::from(whole).saturating_mul(1_000);
            factory.progress_milli_units =
                factory.progress_milli_units.saturating_sub(consumed_milli);
            factory.total_produced = factory.total_produced.saturating_add(u64::from(whole));
            produced_total = produced_total.saturating_add(u64::from(whole));

            let out_item = factory.output_item;
            let refrigerated = SupplySkuFamily::from_item_kind(out_item).is_refrigerated();
            spoilage.record_produced(site, out_item, whole, refrigerated);

            // Co-products for multi-commodity primary facilities so grain/flour, toilet tissue,
            // and Wave 7 everyday SKUs enter the regional supply chain from real staffed shifts.
            match role {
                Some(FacilityRole::Farm) => {
                    spoilage.record_produced(site, ItemKind::CornGrain, whole, false);
                    spoilage.record_produced(site, ItemKind::Apple, whole.div_ceil(2), false);
                    spoilage.record_produced(site, ItemKind::FishFillet, whole.div_ceil(3), true);
                    spoilage.record_produced(site, ItemKind::CutFlowers, whole.div_ceil(3), false);
                }
                Some(FacilityRole::Bakery) => {
                    spoilage.record_produced(site, ItemKind::PastryBox, whole.div_ceil(2), false);
                }
                Some(FacilityRole::SoapPaperWorks) => {
                    spoilage.record_produced(site, ItemKind::BlankPaper, whole, false);
                    spoilage.record_produced(site, ItemKind::Shampoo, whole.div_ceil(2), false);
                    spoilage.record_produced(site, ItemKind::Detergent, whole.div_ceil(2), false);
                }
                Some(FacilityRole::Factory) => {
                    spoilage.record_produced(site, ItemKind::Bandage, whole.div_ceil(2), false);
                    spoilage.record_produced(
                        site,
                        ItemKind::ColdMedicine,
                        whole.div_ceil(2),
                        false,
                    );
                    spoilage.record_produced(site, ItemKind::PastaPack, whole.div_ceil(2), false);
                    spoilage.record_produced(site, ItemKind::CraftSoda, whole.div_ceil(2), false);
                    spoilage.record_produced(site, ItemKind::OliveOil, whole.div_ceil(3), false);
                    spoilage.record_produced(site, ItemKind::LightBulb, whole.div_ceil(2), false);
                    spoilage.record_produced(site, ItemKind::BatteryPack, whole.div_ceil(2), false);
                    spoilage.record_produced(site, ItemKind::CastIronPan, whole.div_ceil(3), false);
                }
                Some(FacilityRole::TextileApparelWorks) => {
                    spoilage.record_produced(site, ItemKind::Spool, whole.div_ceil(2), false);
                    spoilage.record_produced(site, ItemKind::WinterCoat, whole.div_ceil(3), false);
                    spoilage.record_produced(site, ItemKind::RainBoots, whole.div_ceil(4), false);
                    spoilage.record_produced(site, ItemKind::Umbrella, whole.div_ceil(4), false);
                    spoilage.record_produced(site, ItemKind::BedLinens, whole.div_ceil(3), false);
                }
                _ => {}
            }
        }
        produced_total
    }

    pub fn admit_patient(
        &mut self,
        agent: AgentId,
        hospital: Point,
        bed: StoreyPosition,
        now_tick: u64,
        agents: &mut AgentStore,
    ) -> bool {
        if !agents.is_alive(agent) {
            return false;
        }
        if let Some(km) = agents.get_kinematic_mut(agent) {
            let dist = km
                .pos_x
                .abs_diff(bed.point.x)
                .saturating_add(km.pos_y.abs_diff(bed.point.y));
            if dist <= 8 {
                km.pos_x = bed.point.x;
                km.pos_y = bed.point.y;
                km.level = bed.level;
            } else {
                // Continuous walk toward clinic bed rather than cross-town teleportation.
                km.goal_x = bed.point.x;
                km.goal_y = bed.point.y;
                km.flags |= crate::agents::FLAG_IN_TRANSIT;
            }
        }
        self.admissions.insert(
            agent,
            ClinicAdmission {
                agent,
                hospital,
                bed,
                admitted_tick: now_tick,
                treated_tick: None,
                phase: ClinicPhase::Admitted,
            },
        );
        true
    }

    /// Advance clinic admission -> treatment (using clinic Bandage/Antiseptic if stocked) -> discharge.
    pub fn step_clinic(
        &mut self,
        now_tick: u64,
        agents: &mut AgentStore,
        spoilage: &mut SpoilageLedger,
    ) -> usize {
        self.step_clinic_with_staffing(now_tick, agents, spoilage, |_| true)
    }

    /// Staff-gated clinic treatment loop: registered clinics only treat admitted patients when
    /// `is_staffed(admission.hospital)` holds (unregistered synthetic hospitals keep legacy
    /// escort behavior via caller policy).
    pub fn step_clinic_with_staffing(
        &mut self,
        now_tick: u64,
        agents: &mut AgentStore,
        spoilage: &mut SpoilageLedger,
        is_staffed: impl Fn(Point) -> bool,
    ) -> usize {
        let mut discharged = 0usize;
        for admission in self.admissions.values_mut() {
            if (agents
                .kinematics()
                .get(admission.agent.0 as usize)
                .map_or(0, |k| k.flags)
                & FLAG_ALIVE)
                == 0
            {
                continue;
            }
            match admission.phase {
                ClinicPhase::Admitted => {
                    if now_tick.saturating_sub(admission.admitted_tick) >= 4
                        && is_staffed(admission.hospital)
                    {
                        let _ =
                            spoilage.consume_from_site(admission.hospital, ItemKind::Bandage, 1);
                        let mut n = agents.needs_of(admission.agent);
                        n.health = n.health.saturating_add(45).min(100);
                        n.stress = n.stress.saturating_sub(20);
                        agents.set_needs(admission.agent, n);
                        let mut c = agents.conditions_of(admission.agent);
                        c.set(ConditionFlags::SPRAIN, false);
                        c.set(ConditionFlags::CUT, false);
                        c.set(ConditionFlags::FEVER, false);
                        agents.set_conditions(admission.agent, c);
                        admission.treated_tick = Some(now_tick);
                        admission.phase = ClinicPhase::Treated;
                    }
                }
                ClinicPhase::Treated => {
                    if let Some(tt) = admission.treated_tick
                        && now_tick.saturating_sub(tt) >= 4
                    {
                        let mut n = agents.needs_of(admission.agent);
                        n.health = 100;
                        agents.set_needs(admission.agent, n);
                        admission.phase = ClinicPhase::Discharged;
                        self.total_discharged = self.total_discharged.saturating_add(1);
                        discharged += 1;
                    }
                }
                ClinicPhase::Discharged => {}
            }
        }
        self.admissions
            .retain(|_, a| a.phase != ClinicPhase::Discharged);
        discharged
    }
}
