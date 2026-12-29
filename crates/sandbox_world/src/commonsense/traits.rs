//! Layer 0 compact trait bitmasks mapped onto `sandbox_world` items, spaces, and garments.
#![warn(clippy::unwrap_used)]

use crate::routines::atomic::{AtomicKind, ClothingState, MediaChannel};
use crate::stock::ItemKind;
use serde::{Deserialize, Serialize};

/// Signed fixed-point milli-logits (`1000 = 1.0 nat`) for bit-exact deterministic scoring.
pub type MLogit = i32;

/// Physical and functional properties of held items and active media props.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ObjectTraits(pub u64);

impl ObjectTraits {
    pub const MOISTURE_SENSITIVE: u64 = 1 << 0;
    pub const WEATHERPROOF_AUDIO: u64 = 1 << 1;
    pub const PLATED_MEAL: u64 = 1 << 2;
    pub const HANDHELD_EDIBLE: u64 = 1 << 3;
    pub const HOT_BEVERAGE: u64 = 1 << 4;
    pub const COLD_BEVERAGE: u64 = 1 << 5;
    pub const REQUIRES_TWO_HANDS: u64 = 1 << 6;
    pub const CONCEALABLE_POCKET: u64 = 1 << 7;
    pub const CARRY_BAG: u64 = 1 << 8;
    pub const RETAIL_UNPAID: u64 = 1 << 9;
    pub const HEAT_HAZARD: u64 = 1 << 10;
    pub const NOISE_EMITTING: u64 = 1 << 11;
    pub const RAIN_SHIELD: u64 = 1 << 12;
    pub const WORK_TOOL: u64 = 1 << 13;
    pub const PERSONAL_HYGIENE: u64 = 1 << 14;
    pub const LIGHT_SOURCE: u64 = 1 << 15;

    pub const TABLE: &[(&str, u64)] = &[
        ("MOISTURE_SENSITIVE", Self::MOISTURE_SENSITIVE),
        ("WEATHERPROOF_AUDIO", Self::WEATHERPROOF_AUDIO),
        ("PLATED_MEAL", Self::PLATED_MEAL),
        ("HANDHELD_EDIBLE", Self::HANDHELD_EDIBLE),
        ("HOT_BEVERAGE", Self::HOT_BEVERAGE),
        ("COLD_BEVERAGE", Self::COLD_BEVERAGE),
        ("REQUIRES_TWO_HANDS", Self::REQUIRES_TWO_HANDS),
        ("CONCEALABLE_POCKET", Self::CONCEALABLE_POCKET),
        ("CARRY_BAG", Self::CARRY_BAG),
        ("RETAIL_UNPAID", Self::RETAIL_UNPAID),
        ("HEAT_HAZARD", Self::HEAT_HAZARD),
        ("NOISE_EMITTING", Self::NOISE_EMITTING),
        ("RAIN_SHIELD", Self::RAIN_SHIELD),
        ("WORK_TOOL", Self::WORK_TOOL),
        ("PERSONAL_HYGIENE", Self::PERSONAL_HYGIENE),
        ("LIGHT_SOURCE", Self::LIGHT_SOURCE),
    ];

    pub fn from_name(name: &str) -> Option<u64> {
        Self::TABLE
            .iter()
            .find_map(|&(k, bit)| (k == name).then_some(bit))
    }

    #[inline]
    pub const fn has(self, bits: u64) -> bool {
        (self.0 & bits) == bits
    }

    pub fn names(self) -> Vec<&'static str> {
        Self::TABLE
            .iter()
            .filter_map(|&(k, bit)| ((self.0 & bit) != 0).then_some(k))
            .collect()
    }
}

/// Spatial, architectural, utility, and fixture properties available at/adjacent to the actor.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SpaceTraits(pub u64);

impl SpaceTraits {
    pub const OVERHEAD_SHELTER: u64 = 1 << 0;
    pub const ENCLOSED_INDOOR: u64 = 1 << 1;
    pub const SEAT_SUPPORT: u64 = 1 << 2;
    pub const TABLE_SUPPORT: u64 = 1 << 3;
    pub const SUPINE_SUPPORT: u64 = 1 << 4;
    pub const PRIVATE_ENCLOSURE: u64 = 1 << 5;
    pub const EXCLUSIVE_SLOT: u64 = 1 << 6;
    pub const GARMENT_STORAGE: u64 = 1 << 7;
    pub const PLUMBING_HYGIENE: u64 = 1 << 8;
    pub const PLUMBING_BASIN: u64 = 1 << 9;
    pub const PLUMBING_TOILET: u64 = 1 << 10;
    pub const COOKING_HEAT: u64 = 1 << 11;
    pub const COLD_STORAGE: u64 = 1 << 12;
    pub const HOME_DWELLING: u64 = 1 << 13;
    pub const WORKPLACE_ZONE: u64 = 1 << 14;
    pub const PUBLIC_ZONE: u64 = 1 << 15;
    pub const RESTRICTED_STAFF: u64 = 1 << 16;
    pub const QUIET_NORM: u64 = 1 << 17;
    pub const VEHICLE_CABIN: u64 = 1 << 18;
    pub const POWERED: u64 = 1 << 19;
    pub const WATER_ACTIVE: u64 = 1 << 20;
    pub const FORMAL_VENUE: u64 = 1 << 21;
    pub const ATHLETIC_VENUE: u64 = 1 << 22;
    pub const SANITARY_HAZARD: u64 = 1 << 23;
    pub const THIRD_PLACE: u64 = 1 << 24;
    pub const CIVIC_COMMONS: u64 = 1 << 25;
    pub const TRANSIT_WAIT: u64 = 1 << 26;
    pub const SCHOOL_ZONE: u64 = 1 << 27;
    pub const CO_DINING: u64 = 1 << 28;
    pub const QUIET_RESIDENTIAL: u64 = 1 << 29;
    pub const LIVE_MUSIC: u64 = 1 << 30;
    pub const STAGE_VIEW: u64 = 1 << 31;
    pub const DANCE_FLOOR: u64 = 1 << 32;
    pub const DRIVE_THRU: u64 = 1 << 33;
    pub const MOBILE_VENDOR: u64 = 1 << 34;
    pub const OUTDOOR_PATIO: u64 = 1 << 35;
    pub const POOL_SPA: u64 = 1 << 36;
    pub const VALET_ARRIVAL: u64 = 1 << 37;
    pub const LATE_NIGHT: u64 = 1 << 38;
    pub const DRESS_SMART: u64 = 1 << 39;

    pub const TABLE: &[(&str, u64)] = &[
        ("OVERHEAD_SHELTER", Self::OVERHEAD_SHELTER),
        ("ENCLOSED_INDOOR", Self::ENCLOSED_INDOOR),
        ("SEAT_SUPPORT", Self::SEAT_SUPPORT),
        ("TABLE_SUPPORT", Self::TABLE_SUPPORT),
        ("SUPINE_SUPPORT", Self::SUPINE_SUPPORT),
        ("PRIVATE_ENCLOSURE", Self::PRIVATE_ENCLOSURE),
        ("EXCLUSIVE_SLOT", Self::EXCLUSIVE_SLOT),
        ("GARMENT_STORAGE", Self::GARMENT_STORAGE),
        ("PLUMBING_HYGIENE", Self::PLUMBING_HYGIENE),
        ("PLUMBING_BASIN", Self::PLUMBING_BASIN),
        ("PLUMBING_TOILET", Self::PLUMBING_TOILET),
        ("COOKING_HEAT", Self::COOKING_HEAT),
        ("COLD_STORAGE", Self::COLD_STORAGE),
        ("HOME_DWELLING", Self::HOME_DWELLING),
        ("WORKPLACE_ZONE", Self::WORKPLACE_ZONE),
        ("PUBLIC_ZONE", Self::PUBLIC_ZONE),
        ("RESTRICTED_STAFF", Self::RESTRICTED_STAFF),
        ("QUIET_NORM", Self::QUIET_NORM),
        ("VEHICLE_CABIN", Self::VEHICLE_CABIN),
        ("POWERED", Self::POWERED),
        ("WATER_ACTIVE", Self::WATER_ACTIVE),
        ("FORMAL_VENUE", Self::FORMAL_VENUE),
        ("ATHLETIC_VENUE", Self::ATHLETIC_VENUE),
        ("SANITARY_HAZARD", Self::SANITARY_HAZARD),
        ("THIRD_PLACE", Self::THIRD_PLACE),
        ("CIVIC_COMMONS", Self::CIVIC_COMMONS),
        ("TRANSIT_WAIT", Self::TRANSIT_WAIT),
        ("SCHOOL_ZONE", Self::SCHOOL_ZONE),
        ("CO_DINING", Self::CO_DINING),
        ("QUIET_RESIDENTIAL", Self::QUIET_RESIDENTIAL),
        ("LIVE_MUSIC", Self::LIVE_MUSIC),
        ("STAGE_VIEW", Self::STAGE_VIEW),
        ("DANCE_FLOOR", Self::DANCE_FLOOR),
        ("DRIVE_THRU", Self::DRIVE_THRU),
        ("MOBILE_VENDOR", Self::MOBILE_VENDOR),
        ("OUTDOOR_PATIO", Self::OUTDOOR_PATIO),
        ("POOL_SPA", Self::POOL_SPA),
        ("VALET_ARRIVAL", Self::VALET_ARRIVAL),
        ("LATE_NIGHT", Self::LATE_NIGHT),
        ("DRESS_SMART", Self::DRESS_SMART),
    ];

    pub fn from_name(name: &str) -> Option<u64> {
        Self::TABLE
            .iter()
            .find_map(|&(k, bit)| (k == name).then_some(bit))
    }

    #[inline]
    pub const fn has(self, bits: u64) -> bool {
        (self.0 & bits) == bits
    }

    pub fn names(self) -> Vec<&'static str> {
        Self::TABLE
            .iter()
            .filter_map(|&(k, bit)| ((self.0 & bit) != 0).then_some(k))
            .collect()
    }
}

/// Garment capability flags indexed from `ClothingState`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GarmentTraits(pub u32);

impl GarmentTraits {
    pub const SLEEPWEAR: u32 = 1 << 0;
    pub const OUTDOOR_ACCEPTABLE: u32 = 1 << 1;
    pub const INSULATED: u32 = 1 << 2;
    pub const WATER_RESISTANT: u32 = 1 << 3;
    pub const WORK_APPROPRIATE: u32 = 1 << 4;
    pub const ATHLETIC_FLEX: u32 = 1 << 5;
    pub const FORMAL_GRADE: u32 = 1 << 6;
    pub const INDOOR_SOCKS_ONLY: u32 = 1 << 7;
    pub const DISROBED_WASHING: u32 = 1 << 8;

    pub const TABLE: &[(&str, u32)] = &[
        ("SLEEPWEAR", Self::SLEEPWEAR),
        ("OUTDOOR_ACCEPTABLE", Self::OUTDOOR_ACCEPTABLE),
        ("INSULATED", Self::INSULATED),
        ("WATER_RESISTANT", Self::WATER_RESISTANT),
        ("WORK_APPROPRIATE", Self::WORK_APPROPRIATE),
        ("ATHLETIC_FLEX", Self::ATHLETIC_FLEX),
        ("FORMAL_GRADE", Self::FORMAL_GRADE),
        ("INDOOR_SOCKS_ONLY", Self::INDOOR_SOCKS_ONLY),
        ("DISROBED_WASHING", Self::DISROBED_WASHING),
    ];

    pub fn from_name(name: &str) -> Option<u32> {
        Self::TABLE
            .iter()
            .find_map(|&(k, bit)| (k == name).then_some(bit))
    }

    #[inline]
    pub const fn has(self, bits: u32) -> bool {
        (self.0 & bits) == bits
    }

    pub fn names(self) -> Vec<&'static str> {
        Self::TABLE
            .iter()
            .filter_map(|&(k, bit)| ((self.0 & bit) != 0).then_some(k))
            .collect()
    }
}

/// Coarse functional family for declarative axioms (avoids branching on individual variants).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActionClass {
    #[default]
    Other,
    ConsumeMeal,
    CookMeal,
    ChangeClothing,
    Hygiene,
    Rest,
    Commute,
    Work,
    Leisure,
    EmergencyAid,
}

impl ActionClass {
    pub const fn from_atomic(kind: AtomicKind) -> Self {
        match kind {
            AtomicKind::Kitchen(crate::routines::MealTask::Eat(_)) => Self::ConsumeMeal,
            AtomicKind::Kitchen(crate::routines::MealTask::Collect(_)) => Self::Other,
            AtomicKind::Kitchen(_) => Self::CookMeal,
            AtomicKind::EatMeal | AtomicKind::LunchBreak => Self::ConsumeMeal,
            AtomicKind::PrepareBreakfast => Self::CookMeal,
            AtomicKind::PrepareBreakfastVariant(v) => {
                if v.requires_stove_or_toaster() {
                    Self::CookMeal
                } else {
                    Self::Other
                }
            }
            AtomicKind::MakeCoffeeElectric => Self::CookMeal,
            AtomicKind::ChangeClothes => Self::ChangeClothing,
            AtomicKind::UseToilet
            | AtomicKind::TakeShower
            | AtomicKind::WashHands
            | AtomicKind::WashGarment
            | AtomicKind::BrushTeeth => Self::Hygiene,
            AtomicKind::WakeUp | AtomicKind::Sleep | AtomicKind::SetAlarm => Self::Rest,
            AtomicKind::CommuteTravel => Self::Commute,
            AtomicKind::ClockIn
            | AtomicKind::WorkShift
            | AtomicKind::ClockOut
            | AtomicKind::RecreationBreak => Self::Work,
            AtomicKind::LeisureActivity(_) | AtomicKind::WatchShow | AtomicKind::SitQuietly => {
                Self::Leisure
            }
            AtomicKind::TreatInjury | AtomicKind::WarmUp => Self::EmergencyAid,
            AtomicKind::MakeCoffeeMokaPot | AtomicKind::DrinkTea | AtomicKind::DrinkWater => {
                Self::Other
            }
        }
    }
}

/// Canonical string tag for `AtomicKind` used by rule expressions and trace tuples.
pub const fn atomic_tag(kind: AtomicKind) -> &'static str {
    match kind {
        AtomicKind::WakeUp => "WakeUp",
        AtomicKind::UseToilet => "UseToilet",
        AtomicKind::TakeShower => "TakeShower",
        AtomicKind::MakeCoffeeElectric => "MakeCoffeeElectric",
        AtomicKind::MakeCoffeeMokaPot => "MakeCoffeeMokaPot",
        AtomicKind::DrinkTea => "DrinkTea",
        AtomicKind::DrinkWater => "DrinkWater",
        AtomicKind::PrepareBreakfast => "PrepareBreakfast",
        AtomicKind::Kitchen(_) => "Kitchen",
        AtomicKind::PrepareBreakfastVariant(_) => "PrepareBreakfastVariant",
        AtomicKind::EatMeal => "EatMeal",
        AtomicKind::ChangeClothes => "ChangeClothes",
        AtomicKind::CommuteTravel => "CommuteTravel",
        AtomicKind::ClockIn => "ClockIn",
        AtomicKind::WorkShift => "WorkShift",
        AtomicKind::RecreationBreak => "RecreationBreak",
        AtomicKind::LunchBreak => "LunchBreak",
        AtomicKind::ClockOut => "ClockOut",
        AtomicKind::LeisureActivity(_) => "LeisureActivity",
        AtomicKind::WatchShow => "WatchShow",
        AtomicKind::SitQuietly => "SitQuietly",
        AtomicKind::WashHands => "WashHands",
        AtomicKind::WashGarment => "WashGarment",
        AtomicKind::BrushTeeth => "BrushTeeth",
        AtomicKind::SetAlarm => "SetAlarm",
        AtomicKind::Sleep => "Sleep",
        AtomicKind::WarmUp => "WarmUp",
        AtomicKind::TreatInjury => "TreatInjury",
    }
}

/// True for atomic activities that require remaining stationary at a fixture rather than walking.
pub const fn is_stationary_atomic(kind: AtomicKind) -> bool {
    matches!(
        kind,
        AtomicKind::UseToilet
            | AtomicKind::TakeShower
            | AtomicKind::MakeCoffeeElectric
            | AtomicKind::MakeCoffeeMokaPot
            | AtomicKind::PrepareBreakfast
            | AtomicKind::Kitchen(_)
            | AtomicKind::PrepareBreakfastVariant(_)
            | AtomicKind::EatMeal
            | AtomicKind::ChangeClothes
            | AtomicKind::WorkShift
            | AtomicKind::LunchBreak
            | AtomicKind::WashHands
            | AtomicKind::BrushTeeth
            | AtomicKind::SetAlarm
            | AtomicKind::Sleep
    )
}

/// Exact number of fieldless variants in `ItemKind` (kept compile-checked by `item_index`).
pub const ITEM_KIND_COUNT: usize = 87;

/// Exhaustive table of every `ItemKind` variant for zero-allocation LUT construction.
pub const ALL_ITEMS: [ItemKind; ITEM_KIND_COUNT] = [
    ItemKind::Bread,
    ItemKind::Apple,
    ItemKind::Beans,
    ItemKind::Tea,
    ItemKind::Soap,
    ItemKind::Cloth,
    ItemKind::Notebook,
    ItemKind::Pencil,
    ItemKind::Spool,
    ItemKind::Nails,
    ItemKind::Wrench,
    ItemKind::Timber,
    ItemKind::Bandage,
    ItemKind::Antiseptic,
    ItemKind::Fiber,
    ItemKind::RoughBoard,
    ItemKind::Board,
    ItemKind::FruitMash,
    ItemKind::Preserves,
    ItemKind::DepositSlip,
    ItemKind::CoinRoll,
    ItemKind::AdmissionTicket,
    ItemKind::Popcorn,
    ItemKind::FilmCan,
    ItemKind::ReferenceBook,
    ItemKind::StonewareMug,
    ItemKind::Clay,
    ItemKind::WaterMeasure,
    ItemKind::UnfiredMug,
    ItemKind::Igniter,
    ItemKind::GlazedBowl,
    ItemKind::EarthenwareJug,
    ItemKind::CeramicPlate,
    ItemKind::LocalNewspaper,
    ItemKind::DailyNewspaper,
    ItemKind::VideoCassette,
    ItemKind::SnowGlobe,
    ItemKind::PictureBook,
    ItemKind::Magazine,
    ItemKind::Paperback,
    ItemKind::PortableCdPlayer,
    ItemKind::PhotoBook,
    ItemKind::MusicDisc,
    ItemKind::CornGrain,
    ItemKind::SoybeanMeal,
    ItemKind::PelletedFeed,
    ItemKind::SteelStock,
    ItemKind::SteelBlank,
    ItemKind::TurnedSleeve,
    ItemKind::BearingSleeve,
    ItemKind::Basketball,
    ItemKind::BlankPaper,
    ItemKind::ReadingGuide,
    ItemKind::CrudeSoyOil,
    ItemKind::Ham,
    ItemKind::Bacon,
    ItemKind::Egg,
    ItemKind::Orange,
    ItemKind::SaladGreens,
    ItemKind::Mushrooms,
    ItemKind::CoffeeGrounds,
    ItemKind::BrewedCoffee,
    ItemKind::OrangeJuice,
    ItemKind::PreparedBreakfast,
    ItemKind::ConvenienceSandwich,
    ItemKind::GamingHandheld,
    ItemKind::Toothbrush,
    ItemKind::MokaPot,
    ItemKind::Milk,
    ItemKind::Meat,
    ItemKind::Manure,
    ItemKind::FishFillet,
    ItemKind::PastaPack,
    ItemKind::CraftSoda,
    ItemKind::PastryBox,
    ItemKind::OliveOil,
    ItemKind::ColdMedicine,
    ItemKind::Shampoo,
    ItemKind::Detergent,
    ItemKind::WinterCoat,
    ItemKind::RainBoots,
    ItemKind::Umbrella,
    ItemKind::BedLinens,
    ItemKind::LightBulb,
    ItemKind::BatteryPack,
    ItemKind::CastIronPan,
    ItemKind::CutFlowers,
];

/// Compile-checked, zero-allocation dense index (`0..ITEM_KIND_COUNT`) for `ItemKind`.
#[inline(always)]
pub const fn item_index(item: ItemKind) -> usize {
    match item {
        ItemKind::Bread => 0,
        ItemKind::Apple => 1,
        ItemKind::Beans => 2,
        ItemKind::Tea => 3,
        ItemKind::Soap => 4,
        ItemKind::Cloth => 5,
        ItemKind::Notebook => 6,
        ItemKind::Pencil => 7,
        ItemKind::Spool => 8,
        ItemKind::Nails => 9,
        ItemKind::Wrench => 10,
        ItemKind::Timber => 11,
        ItemKind::Bandage => 12,
        ItemKind::Antiseptic => 13,
        ItemKind::Fiber => 14,
        ItemKind::RoughBoard => 15,
        ItemKind::Board => 16,
        ItemKind::FruitMash => 17,
        ItemKind::Preserves => 18,
        ItemKind::DepositSlip => 19,
        ItemKind::CoinRoll => 20,
        ItemKind::AdmissionTicket => 21,
        ItemKind::Popcorn => 22,
        ItemKind::FilmCan => 23,
        ItemKind::ReferenceBook => 24,
        ItemKind::StonewareMug => 25,
        ItemKind::Clay => 26,
        ItemKind::WaterMeasure => 27,
        ItemKind::UnfiredMug => 28,
        ItemKind::Igniter => 29,
        ItemKind::GlazedBowl => 30,
        ItemKind::EarthenwareJug => 31,
        ItemKind::CeramicPlate => 32,
        ItemKind::LocalNewspaper => 33,
        ItemKind::DailyNewspaper => 34,
        ItemKind::VideoCassette => 35,
        ItemKind::SnowGlobe => 36,
        ItemKind::PictureBook => 37,
        ItemKind::Magazine => 38,
        ItemKind::Paperback => 39,
        ItemKind::PortableCdPlayer => 40,
        ItemKind::PhotoBook => 41,
        ItemKind::MusicDisc => 42,
        ItemKind::CornGrain => 43,
        ItemKind::SoybeanMeal => 44,
        ItemKind::PelletedFeed => 45,
        ItemKind::SteelStock => 46,
        ItemKind::SteelBlank => 47,
        ItemKind::TurnedSleeve => 48,
        ItemKind::BearingSleeve => 49,
        ItemKind::Basketball => 50,
        ItemKind::BlankPaper => 51,
        ItemKind::ReadingGuide => 52,
        ItemKind::CrudeSoyOil => 53,
        ItemKind::Ham => 54,
        ItemKind::Bacon => 55,
        ItemKind::Egg => 56,
        ItemKind::Orange => 57,
        ItemKind::SaladGreens => 58,
        ItemKind::Mushrooms => 59,
        ItemKind::CoffeeGrounds => 60,
        ItemKind::BrewedCoffee => 61,
        ItemKind::OrangeJuice => 62,
        ItemKind::PreparedBreakfast => 63,
        ItemKind::ConvenienceSandwich => 64,
        ItemKind::GamingHandheld => 65,
        ItemKind::Toothbrush => 66,
        ItemKind::MokaPot => 67,
        ItemKind::Milk => 68,
        ItemKind::Meat => 69,
        ItemKind::Manure => 70,
        ItemKind::FishFillet => 71,
        ItemKind::PastaPack => 72,
        ItemKind::CraftSoda => 73,
        ItemKind::PastryBox => 74,
        ItemKind::OliveOil => 75,
        ItemKind::ColdMedicine => 76,
        ItemKind::Shampoo => 77,
        ItemKind::Detergent => 78,
        ItemKind::WinterCoat => 79,
        ItemKind::RainBoots => 80,
        ItemKind::Umbrella => 81,
        ItemKind::BedLinens => 82,
        ItemKind::LightBulb => 83,
        ItemKind::BatteryPack => 84,
        ItemKind::CastIronPan => 85,
        ItemKind::CutFlowers => 86,
    }
}

/// Canonical lowercase snake_case name matching `ItemKind`'s serde format (used at pack load time).
pub fn item_serde_key(item: ItemKind) -> String {
    serde_json::to_value(item)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| format!("{item:?}").to_ascii_lowercase())
}

/// Canonical lowercase snake_case name matching `ClothingState`'s serde format.
pub const fn garment_key(clothing: ClothingState) -> &'static str {
    match clothing {
        ClothingState::Sleepwear => "sleepwear",
        ClothingState::Everyday => "everyday",
        ClothingState::WorkUniform => "work_uniform",
        ClothingState::Athletic => "athletic",
        ClothingState::Formal => "formal",
        ClothingState::ColdWeather => "cold_weather",
    }
}

/// Derive trait bitmask implied by an active concurrent `MediaChannel`.
pub const fn media_base_traits(media: MediaChannel) -> ObjectTraits {
    match media {
        MediaChannel::None => ObjectTraits(0),
        MediaChannel::Television(_) | MediaChannel::Radio(_) => {
            ObjectTraits(ObjectTraits::NOISE_EMITTING)
        }
        MediaChannel::Reading(_) => {
            ObjectTraits(ObjectTraits::MOISTURE_SENSITIVE | ObjectTraits::CONCEALABLE_POCKET)
        }
        MediaChannel::Headphones(_) => {
            ObjectTraits(ObjectTraits::WEATHERPROOF_AUDIO | ObjectTraits::CONCEALABLE_POCKET)
        }
        MediaChannel::HandheldGame(_) => ObjectTraits(
            ObjectTraits::MOISTURE_SENSITIVE
                | ObjectTraits::CONCEALABLE_POCKET
                | ObjectTraits::NOISE_EMITTING,
        ),
    }
}
