//! Structure-of-Arrays `AgentStore` supporting up to 65,536 simulated characters
//! with 32 B hot kinematics, 24 B warm needs/identity, and sparse cold maps.

#![warn(clippy::unwrap_used)]

pub mod relations;
pub mod spatial;

use crate::needs::{CharacterDrivesPacked, ConditionFlags, DesireTag, NeedsPacked};
use crate::resident_dna::ResidentDNA;
use crate::stock::{ItemKind, ItemStack};
use relations::RelationMap;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use spatial::SpatialHash2m;
use std::collections::BTreeMap;
use worldgen::storeys::StoreyPosition;

pub const MAX_SIM_AGENTS: usize = 65_536;
pub const TRAJECTORY_RING_CAPACITY: usize = 64;

/// Canonical 1-byte routine atomic action codes shared across `AgentStore::current_atomic`,
/// `TrajectorySample::atomic`, routine execution, and CC0 client posture rendering.
pub mod atomic_code {
    use crate::site_cast_sim::ActorPosture;

    pub const NONE: u8 = 0;
    pub const WAKE_UP: u8 = 1;
    pub const USE_TOILET: u8 = 2;
    pub const TAKE_SHOWER: u8 = 3;
    pub const MAKE_COFFEE: u8 = 4;
    pub const DRINK_TEA: u8 = 5;
    pub const DRINK_WATER: u8 = 6;
    pub const PREPARE_MEAL: u8 = 7;
    pub const EAT_MEAL: u8 = 8;
    pub const CHANGE_CLOTHES: u8 = 9;
    pub const COMMUTE: u8 = 10;
    pub const CLOCK_IN: u8 = 11;
    pub const WORK_SHIFT: u8 = 12;
    pub const RECREATION_BREAK: u8 = 13;
    pub const LUNCH_BREAK: u8 = 14;
    pub const CLOCK_OUT: u8 = 15;
    pub const LEISURE_GAMING: u8 = 16;
    pub const LEISURE_PARTYING: u8 = 17;
    pub const LEISURE_READING: u8 = 18;
    pub const LEISURE_SPORTS: u8 = 19;
    pub const LEISURE_GYM: u8 = 20;
    pub const LEISURE_SHOPPING: u8 = 21;
    pub const LEISURE_KARAOKE: u8 = 22;
    pub const LEISURE_RESTAURANT: u8 = 23;
    pub const BRUSH_TEETH: u8 = 24;
    pub const SET_ALARM: u8 = 25;
    pub const SLEEP: u8 = 26;
    pub const WARM_UP: u8 = 27;
    pub const TREAT_INJURY: u8 = 28;
    pub const WASH_HANDS: u8 = 29;
    pub const SHOP_GROCERIES: u8 = 30;
    pub const SHOP_TOILETRIES: u8 = 31;
    pub const DINE_OUT: u8 = 32;
    pub const SOCIALIZE: u8 = 33;
    pub const ENTERTAINMENT: u8 = 34;
    pub const OPERATE_MACHINE: u8 = 35;
    pub const SEEK_MEDICAL: u8 = 36;
    pub const SEEK_WARMTH: u8 = 37;
    pub const RELIEVE_STRESS: u8 = 38;
    pub const DO_LAUNDRY: u8 = 39;
    pub const BUY_APPAREL: u8 = 40;
    pub const ATTEND_SCHOOL: u8 = 41;
    pub const VISIT_LIBRARY: u8 = 42;
    pub const CIVIC_ERRAND: u8 = 43;
    pub const CLEAN_RESTROOM: u8 = 44;
    pub const REPAIR_UTILITY: u8 = 45;
    pub const RESTOCK_SHELF: u8 = 46;
    pub const TREAT_PATIENT: u8 = 47;
    pub const DISPATCH_FREIGHT: u8 = 48;
    pub const COOK_STOVE: u8 = 49;
    pub const WATCH_SHOW: u8 = 50;
    pub const SIT_QUIETLY: u8 = 51;
    pub const COLLECT_INGREDIENT: u8 = 52;

    #[allow(unreachable_patterns)]
    pub fn from_atomic_kind(kind: crate::routines::atomic::AtomicKind) -> u8 {
        use crate::ai::utility::LeisureActivity;
        use crate::routines::atomic::AtomicKind;
        match kind {
            AtomicKind::WakeUp => WAKE_UP,
            AtomicKind::UseToilet => USE_TOILET,
            AtomicKind::TakeShower => TAKE_SHOWER,
            AtomicKind::MakeCoffeeElectric | AtomicKind::MakeCoffeeMokaPot => MAKE_COFFEE,
            AtomicKind::DrinkTea => DRINK_TEA,
            AtomicKind::DrinkWater => DRINK_WATER,
            AtomicKind::PrepareBreakfast | AtomicKind::PrepareBreakfastVariant(_) => PREPARE_MEAL,
            AtomicKind::Kitchen(task) => task.code(),
            AtomicKind::EatMeal => EAT_MEAL,
            AtomicKind::ChangeClothes => CHANGE_CLOTHES,
            AtomicKind::CommuteTravel => COMMUTE,
            AtomicKind::ClockIn => CLOCK_IN,
            AtomicKind::WorkShift => WORK_SHIFT,
            AtomicKind::RecreationBreak => RECREATION_BREAK,
            AtomicKind::LunchBreak => LUNCH_BREAK,
            AtomicKind::ClockOut => CLOCK_OUT,
            AtomicKind::LeisureActivity(LeisureActivity::Gaming) => LEISURE_GAMING,
            AtomicKind::LeisureActivity(LeisureActivity::Partying) => LEISURE_PARTYING,
            AtomicKind::LeisureActivity(LeisureActivity::Reading) => LEISURE_READING,
            AtomicKind::LeisureActivity(LeisureActivity::Sports) => LEISURE_SPORTS,
            AtomicKind::LeisureActivity(LeisureActivity::Gyms) => LEISURE_GYM,
            AtomicKind::LeisureActivity(LeisureActivity::Shopping) => LEISURE_SHOPPING,
            AtomicKind::LeisureActivity(LeisureActivity::Karaoke) => LEISURE_KARAOKE,
            AtomicKind::LeisureActivity(LeisureActivity::Restaurants) => LEISURE_RESTAURANT,
            AtomicKind::WashHands => WASH_HANDS,
            AtomicKind::WashGarment => DO_LAUNDRY,
            AtomicKind::BrushTeeth => BRUSH_TEETH,
            AtomicKind::SetAlarm => SET_ALARM,
            AtomicKind::Sleep => SLEEP,
            AtomicKind::WarmUp => WARM_UP,
            AtomicKind::TreatInjury => TREAT_INJURY,
            AtomicKind::WatchShow => WATCH_SHOW,
            AtomicKind::SitQuietly => SIT_QUIETLY,
            _ => NONE,
        }
    }

    pub const fn label(code: u8) -> &'static str {
        match code {
            NONE => "Idle",
            WAKE_UP => "Waking Up",
            USE_TOILET => "Using Restroom",
            TAKE_SHOWER => "Taking Shower",
            MAKE_COFFEE => "Making Coffee",
            DRINK_TEA => "Drinking Tea",
            DRINK_WATER => "Drinking Water",
            PREPARE_MEAL => "Preparing Meal",
            COLLECT_INGREDIENT => "Taking food from fridge",
            EAT_MEAL => "Eating Meal",
            CHANGE_CLOTHES => "Changing Clothes",
            COMMUTE => "Commuting",
            CLOCK_IN => "Clocking In",
            WORK_SHIFT => "Working Shift",
            RECREATION_BREAK => "Taking Break",
            LUNCH_BREAK => "Lunch Break",
            CLOCK_OUT => "Clocking Out",
            LEISURE_GAMING => "Playing Arcade",
            LEISURE_PARTYING => "Partying",
            LEISURE_READING => "Reading",
            LEISURE_SPORTS => "Playing Sports",
            LEISURE_GYM => "Working Out",
            LEISURE_SHOPPING => "Shopping",
            LEISURE_KARAOKE => "Karaoke",
            LEISURE_RESTAURANT => "Dining Out",
            BRUSH_TEETH => "Brushing Teeth",
            SET_ALARM => "Setting Alarm",
            SLEEP => "Sleeping",
            WARM_UP => "Warming Up",
            TREAT_INJURY => "Resting Injury",
            WASH_HANDS => "Washing Hands",
            SHOP_GROCERIES => "Buying Groceries",
            SHOP_TOILETRIES => "Buying Toiletries",
            DINE_OUT => "Dining Out",
            SOCIALIZE => "Socializing",
            ENTERTAINMENT => "Enjoying Venue",
            OPERATE_MACHINE => "Operating Machine",
            SEEK_MEDICAL => "Seeking Medical Care",
            SEEK_WARMTH => "Warming Up",
            RELIEVE_STRESS => "Unwinding",
            DO_LAUNDRY => "Doing Laundry",
            BUY_APPAREL => "Buying Apparel",
            ATTEND_SCHOOL => "Attending School",
            VISIT_LIBRARY => "Visiting Library",
            CIVIC_ERRAND => "Running Civic Errand",
            CLEAN_RESTROOM => "Cleaning Restroom",
            REPAIR_UTILITY => "Repairing Utility",
            RESTOCK_SHELF => "Restocking Shelves",
            TREAT_PATIENT => "Treating Patient",
            DISPATCH_FREIGHT => "Dispatching Freight",
            COOK_STOVE => "Cooking at Stove",
            WATCH_SHOW => "Watching a show",
            SIT_QUIETLY => "Seated",
            _ => "Idle",
        }
    }

    pub const fn to_posture(code: u8) -> ActorPosture {
        match code {
            USE_TOILET => ActorPosture::UseToilet,
            TAKE_SHOWER => ActorPosture::TakeShower,
            WASH_HANDS | BRUSH_TEETH => ActorPosture::WashHands,
            SLEEP | TREAT_INJURY | SEEK_MEDICAL => ActorPosture::SupineBed,
            OPERATE_MACHINE => ActorPosture::OperateMachine,
            CLEAN_RESTROOM => ActorPosture::CleanSweep,
            TREAT_PATIENT => ActorPosture::TreatPatient,
            COOK_STOVE => ActorPosture::CookStove,
            REPAIR_UTILITY => ActorPosture::RepairUtility,
            WORK_SHIFT | CLOCK_IN | CLOCK_OUT | MAKE_COFFEE | PREPARE_MEAL | DO_LAUNDRY => {
                ActorPosture::WorkTending
            }
            COLLECT_INGREDIENT | SHOP_GROCERIES | SHOP_TOILETRIES | LEISURE_SHOPPING
            | BUY_APPAREL => ActorPosture::ShopBrowse,
            RESTOCK_SHELF | DISPATCH_FREIGHT => ActorPosture::CarryBag,
            ENTERTAINMENT | LEISURE_GAMING | LEISURE_KARAOKE | LEISURE_PARTYING => {
                ActorPosture::EntertainCheer
            }
            WATCH_SHOW | SIT_QUIETLY | EAT_MEAL | DINE_OUT | LEISURE_RESTAURANT | LUNCH_BREAK
            | DRINK_TEA => ActorPosture::SitTable,
            LEISURE_READING | ATTEND_SCHOOL | VISIT_LIBRARY => ActorPosture::SitReading,
            SOCIALIZE | RECREATION_BREAK | CIVIC_ERRAND => ActorPosture::ConverseNatural,
            COMMUTE => ActorPosture::WalkNatural,
            LEISURE_SPORTS | LEISURE_GYM => ActorPosture::StrutBrisk,
            WAKE_UP | CHANGE_CLOTHES | SET_ALARM | WARM_UP | SEEK_WARMTH | DRINK_WATER => {
                ActorPosture::RestStretch
            }
            RELIEVE_STRESS => ActorPosture::IdleRelaxed,
            _ => ActorPosture::IdleRelaxed,
        }
    }
}

/// Canonical 1-byte venue classification tags for `TrajectorySample::venue_tag`.
pub mod venue_tag {
    pub const OUTDOOR: u8 = 0;
    pub const HOME: u8 = 1;
    pub const WORKPLACE: u8 = 2;
    pub const SHOP: u8 = 3;
    pub const DINER: u8 = 4;
    pub const ENTERTAINMENT: u8 = 5;
    pub const RESTROOM: u8 = 6;
    pub const TRANSIT: u8 = 7;
    pub const CIVIC_PARK: u8 = 8;
    pub const CLINIC: u8 = 9;
    pub const HOTEL: u8 = 10;

    pub const fn label(tag: u8) -> &'static str {
        match tag {
            OUTDOOR => "Outdoor",
            HOME => "Home",
            WORKPLACE => "Workplace",
            SHOP => "Shop",
            DINER => "Diner",
            ENTERTAINMENT => "Entertainment",
            RESTROOM => "Restroom",
            TRANSIT => "Transit",
            CIVIC_PARK => "Park / Plaza",
            CLINIC => "Clinic",
            HOTEL => "Hotel",
            _ => "Outdoor",
        }
    }
}

/// One compact 24-hour trajectory checkpoint recorded on routine phase, venue, or fixture changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrajectorySample {
    pub tick: u64,
    pub x: i32,
    pub y: i32,
    pub level: i8,
    pub atomic: u8,
    pub desire: u8,
    pub venue_tag: u8,
}

/// Fixed-capacity 64-entry ring buffer of `TrajectorySample`s (`O(1)` push, zero per-tick heap
/// churn). Allocates its single fixed `[TrajectorySample; 64]` backing slot lazily on first push
/// so large unpopulated crowd stores (`10k..65k`) stay well within tight memory budgets.
#[derive(Clone, Debug, Default)]
pub struct TrajectoryRing24h {
    entries: Option<Box<[TrajectorySample; TRAJECTORY_RING_CAPACITY]>>,
    head: u8,
    len: u8,
}

impl PartialEq for TrajectoryRing24h {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.iter_chronological().eq(other.iter_chronological())
    }
}

impl Eq for TrajectoryRing24h {}

impl Serialize for TrajectoryRing24h {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        let mut seq = serializer.serialize_seq(Some(self.len()))?;
        for sample in self.iter_chronological() {
            seq.serialize_element(sample)?;
        }
        seq.end()
    }
}

impl<'de> Deserialize<'de> for TrajectoryRing24h {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let samples = Vec::<TrajectorySample>::deserialize(deserializer)?;
        let mut ring = Self::new();
        let skip = samples.len().saturating_sub(Self::CAPACITY);
        for sample in samples.into_iter().skip(skip) {
            ring.push(sample);
        }
        Ok(ring)
    }
}

impl TrajectoryRing24h {
    pub const CAPACITY: usize = TRAJECTORY_RING_CAPACITY;

    #[inline]
    pub const fn new() -> Self {
        Self {
            entries: None,
            head: 0,
            len: 0,
        }
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.len as usize
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
    }

    /// `O(1)` fixed-capacity ring push with zero per-tick heap allocation after initialization.
    pub fn push(&mut self, sample: TrajectorySample) {
        let buf = self
            .entries
            .get_or_insert_with(|| Box::new([TrajectorySample::default(); Self::CAPACITY]));
        let idx = usize::from(self.head) % Self::CAPACITY;
        buf[idx] = sample;
        self.head = ((idx + 1) % Self::CAPACITY) as u8;
        if usize::from(self.len) < Self::CAPACITY {
            self.len += 1;
        }
    }

    /// Push only when position, level, atomic, desire, or venue tag differs from the latest entry.
    pub fn push_if_changed(&mut self, sample: TrajectorySample) -> bool {
        if let Some(prev) = self.latest()
            && prev.x == sample.x
            && prev.y == sample.y
            && prev.level == sample.level
            && prev.atomic == sample.atomic
            && prev.desire == sample.desire
            && prev.venue_tag == sample.venue_tag
        {
            return false;
        }
        self.push(sample);
        true
    }

    pub fn latest(&self) -> Option<&TrajectorySample> {
        if self.len == 0 {
            return None;
        }
        let arr = self.entries.as_deref()?;
        let idx = (usize::from(self.head) + Self::CAPACITY - 1) % Self::CAPACITY;
        Some(&arr[idx])
    }

    pub fn iter_chronological(&self) -> impl Iterator<Item = &TrajectorySample> {
        let len = usize::from(self.len);
        let start = (usize::from(self.head) + Self::CAPACITY - len) % Self::CAPACITY;
        let arr = self.entries.as_deref();
        (0..len).filter_map(move |offset| {
            let idx = (start + offset) % Self::CAPACITY;
            arr.map(|entries| &entries[idx])
        })
    }

    pub fn iter_since(&self, min_tick: u64) -> impl Iterator<Item = &TrajectorySample> {
        self.iter_chronological()
            .filter(move |s| s.tick >= min_tick)
    }

    pub fn to_chronological_vec(&self) -> Vec<TrajectorySample> {
        self.iter_chronological().copied().collect()
    }

    pub fn memory_bytes(&self) -> usize {
        if self.entries.is_some() {
            std::mem::size_of::<[TrajectorySample; Self::CAPACITY]>()
        } else {
            0
        }
    }
}

pub const FLAG_ALIVE: u16 = 1 << 0;
pub const FLAG_SEATED: u16 = 1 << 1;
pub const FLAG_HOUSEHOLD: u16 = 1 << 2;
pub const FLAG_IN_TRANSIT: u16 = 1 << 3;
pub const FLAG_HAS_WORK_BUFFER: u16 = 1 << 4;
pub const FLAG_SLEEPING: u16 = 1 << 5;

pub const WARM_FLAG_INPUT_CONTROLLER: u16 = 1 << 0;
pub const WARM_FLAG_VEHICLE_BICYCLE: u16 = 1 << 1;
pub const WARM_FLAG_VEHICLE_CAR: u16 = 1 << 2;
pub const WARM_FLAG_VEHICLE_RV: u16 = 1 << 3;
pub const WARM_FLAG_VEHICLE_FERRY: u16 = 1 << 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentController {
    InputController,
    Autonomous,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct AgentId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentSpawnError {
    CapacityExceeded,
    InvalidPosition,
}

impl std::fmt::Display for AgentSpawnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CapacityExceeded => write!(f, "agent capacity ({MAX_SIM_AGENTS}) exceeded"),
            Self::InvalidPosition => write!(f, "agent spawn position out of bounds"),
        }
    }
}

impl std::error::Error for AgentSpawnError {}

/// Hot 32-byte kinematic state iterated tightly in Tier 0 / Tier 1 loops.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentKinematic {
    pub pos_x: i32,
    pub pos_y: i32,
    pub sub_x: i16,
    pub sub_y: i16,
    pub vel_x: i16,
    pub vel_y: i16,
    pub goal_x: i32,
    pub goal_y: i32,
    pub level: i8,
    pub facing: u8,
    pub tier: u8,
    pub activity: u8,
    pub blocked_ticks: u8,
    pub hold: u8,
    pub flags: u16,
}

const _: () = assert!(std::mem::size_of::<AgentKinematic>() == 32);

impl AgentKinematic {
    /// Input controls the whole pose. An old destination must not make a
    /// second version of this character walk away during a crowd tick.
    pub(crate) fn anchor_controller(&mut self, at: worldgen::Point, level: i8) {
        self.pos_x = at.x;
        self.pos_y = at.y;
        self.level = level;
        self.goal_x = at.x;
        self.goal_y = at.y;
        self.sub_x = 0;
        self.sub_y = 0;
        self.vel_x = 0;
        self.vel_y = 0;
        self.blocked_ticks = 0;
    }
}

impl Default for AgentKinematic {
    fn default() -> Self {
        Self {
            pos_x: 0,
            pos_y: 0,
            sub_x: 0,
            sub_y: 0,
            vel_x: 0,
            vel_y: 0,
            goal_x: 0,
            goal_y: 0,
            level: 0,
            facing: 0,
            tier: 0,
            activity: 0,
            blocked_ticks: 0,
            hold: 0,
            flags: FLAG_ALIVE,
        }
    }
}

/// Warm 24-byte physiological needs & stable identity slice.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentWarm {
    pub stable_id: u64,
    pub hunger: u8,
    pub fatigue: u8,
    pub temperament: u8,
    pub age_years: u8,
    pub carrying: u16,
    pub flags: u16,
    pub meals: u32,
    pub jobs: u32,
}

const _: () = assert!(std::mem::size_of::<AgentWarm>() == 24);

impl Default for AgentWarm {
    fn default() -> Self {
        Self {
            stable_id: 0,
            hunger: 0,
            fatigue: 0,
            temperament: 0,
            age_years: 25,
            carrying: u16::MAX,
            flags: 0,
            meals: 0,
            jobs: 0,
        }
    }
}

impl AgentWarm {
    pub const CARRY_NONE: u16 = u16::MAX;

    pub fn carrying_item(self) -> Option<ItemKind> {
        item_from_u16(self.carrying)
    }

    pub fn set_carrying(&mut self, item: Option<ItemKind>) {
        self.carrying = item.map_or(Self::CARRY_NONE, item_to_u16);
    }
}

/// Cold work order / buffered task state for conservation across Tier 2 demotion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkOrder {
    pub target: StoreyPosition,
    pub started_tick: u64,
    pub due_tick: u64,
    pub work_buffer: SmallVec<[ItemStack; 2]>,
}

/// Cold episodic memory entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentMemory {
    pub tick: u64,
    pub place_x: i32,
    pub place_y: i32,
    pub subject_id: u64,
    pub kind: u8,
    pub salience: u8,
}

/// Cold cached path reference stored per agent only when navigating.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentColdPath {
    pub waypoints: SmallVec<[StoreyPosition; 8]>,
    pub cursor: u16,
    pub blocked_ticks: u8,
    pub nav_epoch: u64,
    pub goal: StoreyPosition,
}

impl Default for AgentColdPath {
    fn default() -> Self {
        Self {
            waypoints: SmallVec::new(),
            cursor: 0,
            blocked_ticks: 0,
            nav_epoch: 0,
            goal: StoreyPosition {
                point: worldgen::Point::new(0, 0),
                level: 0,
            },
        }
    }
}

/// Cold per-agent apparel wear, soiling, and weather-gear ownership stored outside
/// hot 8-byte `NeedsPacked` / `CharacterDrivesPacked` slices (`#[serde(default)]` save-safe).
#[derive(Default, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ApparelWearState {
    #[serde(default)]
    pub wear_01: f32,
    #[serde(default)]
    pub soil_01: f32,
    #[serde(default)]
    pub has_winter_coat: bool,
    #[serde(default)]
    pub has_rain_gear: bool,
    #[serde(default)]
    pub last_wash_tick: u64,
}

impl ApparelWearState {
    pub const LAUNDRY_SOIL_THRESHOLD: f32 = 0.65;
    pub const REPLACEMENT_WEAR_THRESHOLD: f32 = 0.72;

    /// Advance by one world minute. Dirt accumulates over a few days of
    /// ordinary use or a shift of exposed manual work. Fabric abrasion and
    /// washing are cumulative over many changes of clothes.
    pub fn tick_wear(
        &mut self,
        working: bool,
        heavy_labor: bool,
        raining_outdoors: bool,
        sleeping: bool,
    ) {
        let (mut wear_delta, mut soil_delta) = if sleeping {
            (0.000_001_f32, 0.000_035_f32)
        } else {
            (0.000_004_f32, 0.000_215_f32)
        };
        if !sleeping {
            if working {
                wear_delta += 0.000_003_5;
                soil_delta += 0.000_375;
            }
            if heavy_labor {
                wear_delta += 0.000_010;
                soil_delta += 0.001_30;
            }
            if raining_outdoors {
                let rain_mult = if self.has_rain_gear { 0.35 } else { 1.0 };
                wear_delta += 0.000_003 * rain_mult;
                soil_delta += 0.001_50 * rain_mult;
            }
        }
        self.wear_01 = (self.wear_01 + wear_delta).clamp(0.0, 1.0);
        self.soil_01 = (self.soil_01 + soil_delta).clamp(0.0, 1.0);
    }

    /// Wash garments clean at a home washer or laundromat, resetting soiling and recording tick.
    pub fn wash_clean(&mut self, tick: u64) {
        self.soil_01 = 0.0;
        self.wear_01 = (self.wear_01 + 0.0015).clamp(0.0, 1.0);
        self.last_wash_tick = tick;
    }

    /// Replace worn garments and optionally outfit winter coat / rain gear at a clothing shop.
    pub fn buy_replacement(&mut self, winter_coat: bool, rain_gear: bool) {
        self.wear_01 = 0.0;
        self.soil_01 = 0.0;
        if winter_coat {
            self.has_winter_coat = true;
        }
        if rain_gear {
            self.has_rain_gear = true;
        }
    }

    /// Select live weather- and activity-adapted `ClothingState` based on ambient temperature,
    /// precipitation, work shift, sleep state, and owned outerwear.
    pub const fn select_weather_clothing_state(
        self,
        temp_tenths: i16,
        raining: bool,
        working: bool,
        sleeping: bool,
    ) -> crate::routines::atomic::ClothingState {
        use crate::routines::atomic::ClothingState;
        if sleeping {
            return ClothingState::Sleepwear;
        }
        if (temp_tenths <= 80 && self.has_winter_coat)
            || temp_tenths <= 40
            || (raining && temp_tenths <= 140 && self.has_rain_gear)
        {
            return ClothingState::ColdWeather;
        }
        if working {
            ClothingState::WorkUniform
        } else {
            ClothingState::Everyday
        }
    }

    #[inline]
    pub fn needs_laundry(self) -> bool {
        self.soil_01 >= Self::LAUNDRY_SOIL_THRESHOLD
    }

    #[inline]
    pub fn needs_replacement(self) -> bool {
        self.wear_01 >= Self::REPLACEMENT_WEAR_THRESHOLD
    }
}

#[derive(Clone, Debug, Default)]
pub struct AgentStore {
    pub(crate) kinematics: Vec<AgentKinematic>,
    pub(crate) warm: Vec<AgentWarm>,
    pub(crate) needs: Vec<NeedsPacked>,
    pub(crate) conditions: Vec<ConditionFlags>,
    pub drives: Vec<CharacterDrivesPacked>,
    pub current_atomic: Vec<u8>,
    pub current_desire: Vec<u8>,
    pub trajectories: Vec<TrajectoryRing24h>,
    free_slots: Vec<u32>,
    active_count: usize,
    stable_to_slot: FxHashMap<u64, AgentId>,
    pub(crate) spatial: SpatialHash2m,
    pub(crate) paths: FxHashMap<AgentId, AgentColdPath>,
    pub(crate) bags: FxHashMap<AgentId, SmallVec<[ItemStack; 4]>>,
    pub(crate) work_orders: FxHashMap<AgentId, WorkOrder>,
    pub(crate) memories: FxHashMap<AgentId, SmallVec<[AgentMemory; 4]>>,
    pub(crate) relations: FxHashMap<AgentId, RelationMap>,
    pub(crate) dnas: FxHashMap<AgentId, ResidentDNA>,
    pub(crate) restored_stable_dnas: BTreeMap<u64, ResidentDNA>,
    pub(crate) apparel_wear: FxHashMap<AgentId, ApparelWearState>,
    pub(crate) restored_stable_apparel: BTreeMap<u64, ApparelWearState>,
}

impl AgentStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(cap: usize) -> Self {
        let clamped = cap.min(MAX_SIM_AGENTS);
        Self {
            kinematics: Vec::with_capacity(clamped),
            warm: Vec::with_capacity(clamped),
            needs: Vec::with_capacity(clamped),
            conditions: Vec::with_capacity(clamped),
            drives: Vec::with_capacity(clamped),
            current_atomic: Vec::with_capacity(clamped),
            current_desire: Vec::with_capacity(clamped),
            trajectories: Vec::with_capacity(clamped),
            free_slots: Vec::new(),
            active_count: 0,
            stable_to_slot: FxHashMap::with_capacity_and_hasher(clamped, Default::default()),
            spatial: SpatialHash2m::with_capacity(clamped * 2),
            paths: FxHashMap::default(),
            bags: FxHashMap::default(),
            work_orders: FxHashMap::default(),
            memories: FxHashMap::default(),
            relations: FxHashMap::default(),
            dnas: FxHashMap::default(),
            restored_stable_dnas: BTreeMap::new(),
            apparel_wear: FxHashMap::default(),
            restored_stable_apparel: BTreeMap::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.active_count
    }

    pub fn is_empty(&self) -> bool {
        self.active_count == 0
    }

    pub fn slot_len(&self) -> usize {
        self.kinematics.len()
    }

    pub fn spawn(
        &mut self,
        mut kinematic: AgentKinematic,
        warm: AgentWarm,
    ) -> Result<AgentId, AgentSpawnError> {
        if self.active_count >= MAX_SIM_AGENTS {
            return Err(AgentSpawnError::CapacityExceeded);
        }
        if !worldgen::Point::new(kinematic.pos_x, kinematic.pos_y).in_bounds() {
            return Err(AgentSpawnError::InvalidPosition);
        }
        kinematic.flags |= FLAG_ALIVE;
        let id = if let Some(slot) = self.free_slots.pop() {
            let idx = slot as usize;
            self.kinematics[idx] = kinematic;
            self.warm[idx] = warm;
            let n = NeedsPacked {
                hunger: warm.hunger,
                fatigue: warm.fatigue,
                ..NeedsPacked::default()
            };
            let len = self.kinematics.len();
            self.sync_parallel_slot_vecs(len);
            self.needs[idx] = n;
            self.conditions[idx] = ConditionFlags::NONE;
            self.drives[idx] = CharacterDrivesPacked::default();
            self.current_atomic[idx] = atomic_code::NONE;
            self.current_desire[idx] = DesireTag::Rest.as_u8();
            self.trajectories[idx].clear();
            AgentId(slot)
        } else {
            let idx = self.kinematics.len();
            if idx >= MAX_SIM_AGENTS {
                return Err(AgentSpawnError::CapacityExceeded);
            }
            let n = NeedsPacked {
                hunger: warm.hunger,
                fatigue: warm.fatigue,
                ..NeedsPacked::default()
            };
            self.kinematics.push(kinematic);
            self.warm.push(warm);
            self.needs.push(n);
            self.conditions.push(ConditionFlags::NONE);
            self.drives.push(CharacterDrivesPacked::default());
            self.current_atomic.push(atomic_code::NONE);
            self.current_desire.push(DesireTag::Rest.as_u8());
            self.trajectories.push(TrajectoryRing24h::new());
            AgentId(idx as u32)
        };
        self.active_count += 1;
        if warm.stable_id != 0 {
            self.stable_to_slot.insert(warm.stable_id, id);
            if let Some(dna) = self.restored_stable_dnas.get(&warm.stable_id).copied() {
                self.dnas.insert(id, dna);
            }
            if let Some(apparel) = self.restored_stable_apparel.get(&warm.stable_id).copied() {
                self.apparel_wear.insert(id, apparel);
            }
        }
        Ok(id)
    }

    fn sync_parallel_slot_vecs(&mut self, len: usize) {
        if self.needs.len() < len {
            self.needs.resize(len, NeedsPacked::default());
        }
        if self.conditions.len() < len {
            self.conditions.resize(len, ConditionFlags::NONE);
        }
        if self.drives.len() < len {
            self.drives.resize(len, CharacterDrivesPacked::default());
        }
        if self.current_atomic.len() < len {
            self.current_atomic.resize(len, atomic_code::NONE);
        }
        if self.current_desire.len() < len {
            self.current_desire.resize(len, DesireTag::Rest.as_u8());
        }
        if self.trajectories.len() < len {
            self.trajectories.resize_with(len, TrajectoryRing24h::new);
        }
    }

    pub(crate) fn reserve_dead_slots(&mut self, total_slots: usize) {
        let clamped = total_slots.min(MAX_SIM_AGENTS);
        if self.kinematics.len() < clamped {
            let dead = AgentKinematic {
                flags: 0,
                ..Default::default()
            };
            self.kinematics.resize(clamped, dead);
            self.warm.resize(clamped, AgentWarm::default());
        }
        self.sync_parallel_slot_vecs(self.kinematics.len());
    }

    pub(crate) fn spawn_at_slot(
        &mut self,
        slot: u32,
        mut kinematic: AgentKinematic,
        warm: AgentWarm,
        needs: NeedsPacked,
        conditions: ConditionFlags,
    ) -> Result<AgentId, AgentSpawnError> {
        let idx = slot as usize;
        if idx >= MAX_SIM_AGENTS {
            return Err(AgentSpawnError::CapacityExceeded);
        }
        if !worldgen::Point::new(kinematic.pos_x, kinematic.pos_y).in_bounds() {
            return Err(AgentSpawnError::InvalidPosition);
        }
        if idx >= self.kinematics.len() {
            self.reserve_dead_slots(idx + 1);
        } else {
            self.sync_parallel_slot_vecs(self.kinematics.len());
        }
        if (self.kinematics[idx].flags & FLAG_ALIVE) != 0 {
            return Err(AgentSpawnError::CapacityExceeded);
        }
        kinematic.flags |= FLAG_ALIVE;
        self.kinematics[idx] = kinematic;
        self.warm[idx] = warm;
        self.needs[idx] = needs;
        self.conditions[idx] = conditions;
        self.active_count += 1;
        let id = AgentId(slot);
        if warm.stable_id != 0 {
            self.stable_to_slot.insert(warm.stable_id, id);
            if let Some(dna) = self.restored_stable_dnas.get(&warm.stable_id).copied() {
                self.dnas.insert(id, dna);
            }
            if let Some(apparel) = self.restored_stable_apparel.get(&warm.stable_id).copied() {
                self.apparel_wear.insert(id, apparel);
            }
        }
        Ok(id)
    }

    /// Return the currently alive agent holding `WARM_FLAG_INPUT_CONTROLLER`, if any.
    pub fn input_controller(&self) -> Option<AgentId> {
        let count = self.kinematics.len().min(self.warm.len());
        for idx in 0..count {
            if (self.kinematics[idx].flags & FLAG_ALIVE) != 0
                && (self.warm[idx].flags & WARM_FLAG_INPUT_CONTROLLER) != 0
            {
                return Some(AgentId(idx as u32));
            }
        }
        None
    }

    /// Transfer `WARM_FLAG_INPUT_CONTROLLER` cleanly to `target`, clearing the flag on any prior
    /// controller so the former protagonist can immediately resume autonomous routines.
    /// Returns the previous controller slot if one existed.
    pub fn set_input_controller(&mut self, target: AgentId) -> Option<AgentId> {
        if !self.is_alive(target) {
            return None;
        }
        let prev = self.input_controller();
        let count = self.warm.len();
        for idx in 0..count {
            self.warm[idx].flags &= !WARM_FLAG_INPUT_CONTROLLER;
        }
        if let Some(w) = self.warm.get_mut(target.0 as usize) {
            w.flags |= WARM_FLAG_INPUT_CONTROLLER;
        }
        prev
    }

    /// Guarantee a unified player (`InputController`) is initialized. If another alive agent
    /// already owns `WARM_FLAG_INPUT_CONTROLLER` (e.g. after `set_active_protagonist`), keep that
    /// protagonist intact without clobbering slot `0`; otherwise initialize `AgentId(0)`.
    pub fn ensure_player_slot_zero(&mut self, pos_x: i32, pos_y: i32, level: i8) -> AgentId {
        if self.kinematics.is_empty() {
            let _ = self.spawn(
                AgentKinematic {
                    pos_x,
                    pos_y,
                    goal_x: pos_x,
                    goal_y: pos_y,
                    level,
                    flags: FLAG_ALIVE,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: 0,
                    flags: WARM_FLAG_INPUT_CONTROLLER,
                    ..Default::default()
                },
            );
            return AgentId(0);
        }
        if let Some(active) = self.input_controller() {
            let idx = active.0 as usize;
            self.kinematics[idx].pos_x = pos_x;
            self.kinematics[idx].pos_y = pos_y;
            self.kinematics[idx].level = level;
            self.sync_parallel_slot_vecs(self.kinematics.len());
            return active;
        }
        if (self.warm[0].flags & WARM_FLAG_INPUT_CONTROLLER) != 0 {
            if (self.kinematics[0].flags & FLAG_ALIVE) == 0 {
                self.free_slots.retain(|&s| s != 0);
                self.active_count += 1;
                self.kinematics[0].flags |= FLAG_ALIVE;
            }
            self.kinematics[0].pos_x = pos_x;
            self.kinematics[0].pos_y = pos_y;
            self.kinematics[0].level = level;
            self.sync_parallel_slot_vecs(self.kinematics.len());
            return AgentId(0);
        }
        // Relocate slot 0 NPC cleanly to a free or appended slot if needed.
        self.sync_parallel_slot_vecs(self.kinematics.len());
        if (self.kinematics[0].flags & FLAG_ALIVE) != 0 {
            let old_k = self.kinematics[0];
            let old_w = self.warm[0];
            let old_n = self.needs.first().copied().unwrap_or_default();
            let old_c = self.conditions.first().copied().unwrap_or_default();
            let old_d = self.drives.first().copied().unwrap_or_default();
            let old_atomic = self
                .current_atomic
                .first()
                .copied()
                .unwrap_or(atomic_code::NONE);
            let old_desire = self
                .current_desire
                .first()
                .copied()
                .unwrap_or(DesireTag::Rest.as_u8());
            let old_traj = self
                .trajectories
                .first_mut()
                .map(std::mem::take)
                .unwrap_or_default();
            if let Ok(new_id) = self.spawn(old_k, old_w) {
                let n_idx = new_id.0 as usize;
                self.needs[n_idx] = old_n;
                self.conditions[n_idx] = old_c;
                self.drives[n_idx] = old_d;
                self.current_atomic[n_idx] = old_atomic;
                self.current_desire[n_idx] = old_desire;
                self.trajectories[n_idx] = old_traj;
                if let Some(p) = self.paths.remove(&AgentId(0)) {
                    self.paths.insert(new_id, p);
                }
                if let Some(b) = self.bags.remove(&AgentId(0)) {
                    self.bags.insert(new_id, b);
                }
                if let Some(wo) = self.work_orders.remove(&AgentId(0)) {
                    self.work_orders.insert(new_id, wo);
                }
                if let Some(m) = self.memories.remove(&AgentId(0)) {
                    self.memories.insert(new_id, m);
                }
                if let Some(r) = self.relations.remove(&AgentId(0)) {
                    self.relations.insert(new_id, r);
                }
                if let Some(dna) = self.dnas.remove(&AgentId(0)) {
                    self.dnas.insert(new_id, dna);
                }
                if let Some(apparel) = self.apparel_wear.remove(&AgentId(0)) {
                    self.apparel_wear.insert(new_id, apparel);
                }
            }
        } else {
            self.free_slots.retain(|&s| s != 0);
            self.active_count += 1;
        }
        self.kinematics[0] = AgentKinematic {
            pos_x,
            pos_y,
            goal_x: pos_x,
            goal_y: pos_y,
            level,
            flags: FLAG_ALIVE,
            ..Default::default()
        };
        self.warm[0] = AgentWarm {
            stable_id: 0,
            flags: WARM_FLAG_INPUT_CONTROLLER,
            ..Default::default()
        };
        self.sync_parallel_slot_vecs(self.kinematics.len());
        self.needs[0] = NeedsPacked::default();
        self.conditions[0] = ConditionFlags::NONE;
        self.drives[0] = CharacterDrivesPacked::default();
        self.current_atomic[0] = atomic_code::NONE;
        self.current_desire[0] = DesireTag::Rest.as_u8();
        self.trajectories[0] = TrajectoryRing24h::new();
        AgentId(0)
    }

    pub fn controller(&self, id: AgentId) -> Option<AgentController> {
        let w = self.get_warm(id)?;
        Some(if (w.flags & WARM_FLAG_INPUT_CONTROLLER) != 0 {
            AgentController::InputController
        } else {
            AgentController::Autonomous
        })
    }

    pub fn needs_of(&self, id: AgentId) -> NeedsPacked {
        let idx = id.0 as usize;
        if let Some(mut n) = self.needs.get(idx).copied() {
            if let Some(w) = self.warm.get(idx) {
                n.hunger = w.hunger.max(n.hunger).min(100);
                n.fatigue = w.fatigue.max(n.fatigue).min(100);
            }
            n
        } else {
            NeedsPacked::default()
        }
    }

    pub fn set_needs(&mut self, id: AgentId, needs: NeedsPacked) {
        let idx = id.0 as usize;
        if idx >= self.kinematics.len() {
            return;
        }
        if self.needs.len() < self.kinematics.len() {
            self.needs
                .resize(self.kinematics.len(), NeedsPacked::default());
        }
        self.needs[idx] = needs;
        if let Some(w) = self.warm.get_mut(idx) {
            w.hunger = needs.hunger;
            w.fatigue = needs.fatigue;
        }
    }

    pub fn conditions_of(&self, id: AgentId) -> ConditionFlags {
        self.conditions
            .get(id.0 as usize)
            .copied()
            .unwrap_or(ConditionFlags::NONE)
    }

    pub fn set_conditions(&mut self, id: AgentId, flags: ConditionFlags) {
        let idx = id.0 as usize;
        if idx >= self.kinematics.len() {
            return;
        }
        if self.conditions.len() < self.kinematics.len() {
            self.conditions
                .resize(self.kinematics.len(), ConditionFlags::NONE);
        }
        self.conditions[idx] = flags;
    }

    pub fn drives(&self) -> &[CharacterDrivesPacked] {
        &self.drives
    }

    pub fn drives_mut(&mut self) -> &mut [CharacterDrivesPacked] {
        &mut self.drives
    }

    pub fn drives_of(&self, id: AgentId) -> CharacterDrivesPacked {
        self.drives.get(id.0 as usize).copied().unwrap_or_default()
    }

    pub fn set_drives(&mut self, id: AgentId, drives: CharacterDrivesPacked) {
        let idx = id.0 as usize;
        if idx >= self.kinematics.len() {
            return;
        }
        self.sync_parallel_slot_vecs(self.kinematics.len());
        self.drives[idx] = drives;
        self.current_desire[idx] = drives.desire_tag;
    }

    pub fn drives_mut_of(&mut self, id: AgentId) -> Option<&mut CharacterDrivesPacked> {
        if !self.is_alive(id) {
            return None;
        }
        let len = self.kinematics.len();
        self.sync_parallel_slot_vecs(len);
        self.drives.get_mut(id.0 as usize)
    }

    pub fn current_atomic_of(&self, id: AgentId) -> u8 {
        self.current_atomic
            .get(id.0 as usize)
            .copied()
            .unwrap_or(atomic_code::NONE)
    }

    pub fn set_current_atomic(&mut self, id: AgentId, atomic: u8) {
        let idx = id.0 as usize;
        if idx >= self.kinematics.len() {
            return;
        }
        self.sync_parallel_slot_vecs(self.kinematics.len());
        self.current_atomic[idx] = atomic;
    }

    pub fn current_desire_of(&self, id: AgentId) -> DesireTag {
        let raw = self
            .current_desire
            .get(id.0 as usize)
            .copied()
            .unwrap_or(DesireTag::Rest.as_u8());
        DesireTag::from_u8(raw)
    }

    pub fn set_current_desire(&mut self, id: AgentId, desire: DesireTag) {
        let idx = id.0 as usize;
        if idx >= self.kinematics.len() {
            return;
        }
        self.sync_parallel_slot_vecs(self.kinematics.len());
        self.current_desire[idx] = desire.as_u8();
        self.drives[idx].set_desire(desire);
    }

    pub fn trajectory_of(&self, id: AgentId) -> Option<&TrajectoryRing24h> {
        if !self.is_alive(id) {
            return None;
        }
        self.trajectories.get(id.0 as usize)
    }

    pub fn trajectory_mut_of(&mut self, id: AgentId) -> Option<&mut TrajectoryRing24h> {
        if !self.is_alive(id) {
            return None;
        }
        let len = self.kinematics.len();
        self.sync_parallel_slot_vecs(len);
        self.trajectories.get_mut(id.0 as usize)
    }

    pub fn record_trajectory_point(&mut self, id: AgentId, sample: TrajectorySample) {
        if let Some(ring) = self.trajectory_mut_of(id) {
            ring.push(sample);
        }
    }

    pub(crate) fn restore_slot_drives(&mut self, id: AgentId, drives: CharacterDrivesPacked) {
        let idx = id.0 as usize;
        if idx >= self.kinematics.len() {
            return;
        }
        self.sync_parallel_slot_vecs(self.kinematics.len());
        self.drives[idx] = drives;
    }

    pub(crate) fn restore_slot_atomic(&mut self, id: AgentId, atomic: u8) {
        let idx = id.0 as usize;
        if idx >= self.kinematics.len() {
            return;
        }
        self.sync_parallel_slot_vecs(self.kinematics.len());
        self.current_atomic[idx] = atomic;
    }

    pub(crate) fn restore_slot_desire(&mut self, id: AgentId, desire: u8) {
        let idx = id.0 as usize;
        if idx >= self.kinematics.len() {
            return;
        }
        self.sync_parallel_slot_vecs(self.kinematics.len());
        self.current_desire[idx] = desire;
        self.drives[idx].desire_tag = desire;
    }

    pub(crate) fn restore_slot_trajectory(&mut self, id: AgentId, ring: TrajectoryRing24h) {
        let idx = id.0 as usize;
        if idx >= self.kinematics.len() {
            return;
        }
        self.sync_parallel_slot_vecs(self.kinematics.len());
        self.trajectories[idx] = ring;
    }

    pub fn despawn(&mut self, id: AgentId) -> bool {
        let idx = id.0 as usize;
        let Some(k) = self.kinematics.get_mut(idx) else {
            return false;
        };
        if k.flags & FLAG_ALIVE == 0 {
            return false;
        }
        k.flags &= !FLAG_ALIVE;
        if let Some(d) = self.drives.get_mut(idx) {
            *d = CharacterDrivesPacked::default();
        }
        if let Some(a) = self.current_atomic.get_mut(idx) {
            *a = atomic_code::NONE;
        }
        if let Some(des) = self.current_desire.get_mut(idx) {
            *des = DesireTag::Rest.as_u8();
        }
        if let Some(traj) = self.trajectories.get_mut(idx) {
            traj.clear();
        }
        let stable_id = self.warm[idx].stable_id;
        if stable_id != 0 {
            self.stable_to_slot.remove(&stable_id);
        }
        self.paths.remove(&id);
        self.bags.remove(&id);
        self.work_orders.remove(&id);
        self.memories.remove(&id);
        self.relations.remove(&id);
        self.dnas.remove(&id);
        self.apparel_wear.remove(&id);
        self.free_slots.push(id.0);
        self.active_count = self.active_count.saturating_sub(1);
        true
    }

    pub fn slot_for_stable_id(&self, stable_id: u64) -> Option<AgentId> {
        self.stable_to_slot.get(&stable_id).copied()
    }

    pub fn kinematics(&self) -> &[AgentKinematic] {
        &self.kinematics
    }

    pub fn kinematics_mut(&mut self) -> &mut [AgentKinematic] {
        &mut self.kinematics
    }

    pub fn warm(&self) -> &[AgentWarm] {
        &self.warm
    }

    pub fn warm_mut(&mut self) -> &mut [AgentWarm] {
        &mut self.warm
    }

    pub fn is_alive(&self, id: AgentId) -> bool {
        self.kinematics
            .get(id.0 as usize)
            .is_some_and(|k| k.flags & FLAG_ALIVE != 0)
    }

    pub fn get_kinematic(&self, id: AgentId) -> Option<&AgentKinematic> {
        self.kinematics
            .get(id.0 as usize)
            .filter(|k| k.flags & FLAG_ALIVE != 0)
    }

    pub fn get_kinematic_mut(&mut self, id: AgentId) -> Option<&mut AgentKinematic> {
        self.kinematics
            .get_mut(id.0 as usize)
            .filter(|k| k.flags & FLAG_ALIVE != 0)
    }

    pub fn get_warm(&self, id: AgentId) -> Option<&AgentWarm> {
        if !self.is_alive(id) {
            return None;
        }
        self.warm.get(id.0 as usize)
    }

    pub fn get_warm_mut(&mut self, id: AgentId) -> Option<&mut AgentWarm> {
        if !self.is_alive(id) {
            return None;
        }
        self.warm.get_mut(id.0 as usize)
    }

    pub fn rebuild_spatial(&mut self) {
        self.spatial.rebuild(&self.kinematics);
    }

    pub fn rebuild_spatial_active(&mut self) {
        self.spatial.rebuild_active_tiers(&self.kinematics);
    }

    pub fn rebuild_spatial_for_slots(&mut self, active_slots: &[usize]) {
        self.spatial
            .rebuild_active_slots(&self.kinematics, active_slots);
    }

    pub fn query_neighbors(
        &self,
        x: i32,
        y: i32,
        level: i8,
        radius_m: i32,
        out: &mut Vec<AgentId>,
    ) {
        self.spatial
            .query_radius(&self.kinematics, x, y, level, radius_m, out);
    }

    pub fn for_each_neighbor(
        &self,
        x: i32,
        y: i32,
        level: i8,
        radius_m: i32,
        f: impl FnMut(AgentId, &AgentKinematic),
    ) {
        self.spatial
            .for_each_neighbor(&self.kinematics, x, y, level, radius_m, f);
    }

    pub fn record_relation(
        &mut self,
        a: AgentId,
        other_stable_id: u64,
        tick: u64,
        same_household: bool,
    ) {
        if !self.is_alive(a) {
            return;
        }
        self.relations.entry(a).or_default().record_interaction(
            other_stable_id,
            tick,
            same_household,
        );
    }

    pub fn relations_of(&self, id: AgentId) -> Option<&RelationMap> {
        self.relations.get(&id)
    }

    pub fn dna_of(&self, id: AgentId) -> Option<ResidentDNA> {
        if !self.is_alive(id) {
            return None;
        }
        self.dnas.get(&id).copied()
    }

    pub fn set_dna(&mut self, id: AgentId, dna: ResidentDNA) {
        if !self.is_alive(id) {
            return;
        }
        if let Some(warm) = self.get_warm(id)
            && warm.stable_id != 0
        {
            self.restored_stable_dnas.insert(warm.stable_id, dna);
        }
        self.dnas.insert(id, dna);
    }

    pub fn dna_for_stable_id(&self, stable_id: u64) -> Option<ResidentDNA> {
        if let Some(id) = self.slot_for_stable_id(stable_id)
            && let Some(dna) = self.dnas.get(&id).copied()
        {
            return Some(dna);
        }
        self.restored_stable_dnas.get(&stable_id).copied()
    }

    pub fn dna_or_derive(&self, id: AgentId) -> Option<ResidentDNA> {
        let warm = self.get_warm(id)?;
        if let Some(dna) = self.dnas.get(&id).copied() {
            return Some(dna);
        }
        if warm.stable_id != 0
            && let Some(dna) = self.restored_stable_dnas.get(&warm.stable_id).copied()
        {
            return Some(dna);
        }
        let temp = match warm.temperament {
            1 => crate::inhabitants::Temperament::Industrious,
            2 => crate::inhabitants::Temperament::Easygoing,
            _ => crate::inhabitants::Temperament::Steady,
        };
        Some(ResidentDNA::from_stable_id(
            warm.stable_id.max(u64::from(id.0) + 1),
            warm.age_years,
            temp,
        ))
    }

    pub fn saved_dnas(&self) -> Vec<(u64, ResidentDNA)> {
        let mut merged: BTreeMap<u64, ResidentDNA> = self.restored_stable_dnas.clone();
        for (&id, &dna) in &self.dnas {
            if let Some(w) = self.get_warm(id)
                && w.stable_id != 0
            {
                merged.insert(w.stable_id, dna);
            }
        }
        merged.into_iter().collect()
    }

    pub(crate) fn restore_stable_dnas(&mut self, entries: Vec<(u64, ResidentDNA)>) {
        self.restored_stable_dnas.clear();
        for (stable_id, dna) in entries {
            if stable_id != 0 {
                self.restored_stable_dnas.insert(stable_id, dna);
                if let Some(id) = self.slot_for_stable_id(stable_id) {
                    self.dnas.insert(id, dna);
                }
            }
        }
    }

    /// New residents arrive with clothes of different ages. Seed once. A
    /// restored state (even a brand-new outfit) always takes precedence.
    pub(crate) fn seed_apparel(&mut self, id: AgentId, draw: u64) {
        let Some(warm) = self.get_warm(id) else {
            return;
        };
        if self.apparel_wear.contains_key(&id)
            || self.restored_stable_apparel.contains_key(&warm.stable_id)
        {
            return;
        }
        let fraction = |bits: u64| (bits & 0xffff) as f32 / 65536.;
        self.set_apparel(
            id,
            ApparelWearState {
                wear_01: fraction(draw) * ApparelWearState::REPLACEMENT_WEAR_THRESHOLD,
                soil_01: fraction(draw >> 32) * 0.8 * ApparelWearState::LAUNDRY_SOIL_THRESHOLD,
                ..Default::default()
            },
        );
    }

    /// Cold apparel wear & weather-gear state for `id` (defaults to clean everyday wear if absent).
    pub fn apparel_of(&self, id: AgentId) -> ApparelWearState {
        if !self.is_alive(id) {
            return ApparelWearState::default();
        }
        if let Some(state) = self.apparel_wear.get(&id).copied() {
            return state;
        }
        if let Some(warm) = self.get_warm(id)
            && warm.stable_id != 0
            && let Some(state) = self.restored_stable_apparel.get(&warm.stable_id).copied()
        {
            return state;
        }
        ApparelWearState::default()
    }

    /// Set cold apparel wear state for `id` and sync compact `CharacterDrivesPacked` laundry/apparel bits.
    pub fn set_apparel(&mut self, id: AgentId, state: ApparelWearState) {
        if !self.is_alive(id) {
            return;
        }
        if let Some(warm) = self.get_warm(id)
            && warm.stable_id != 0
        {
            self.restored_stable_apparel.insert(warm.stable_id, state);
        }
        self.apparel_wear.insert(id, state);
        if let Some(drives) = self.drives.get_mut(id.0 as usize) {
            drives.set_flag(
                CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED,
                state.needs_laundry(),
            );
            drives.set_flag(
                CharacterDrivesPacked::DRIVE_FLAG_APPAREL_NEEDED,
                state.needs_replacement(),
            );
        }
    }

    /// Mutable cold apparel wear entry for `id` (lazily initialized on first write).
    pub fn apparel_mut_of(&mut self, id: AgentId) -> Option<&mut ApparelWearState> {
        if !self.is_alive(id) {
            return None;
        }
        let fallback = self
            .get_warm(id)
            .filter(|w| w.stable_id != 0)
            .and_then(|w| self.restored_stable_apparel.get(&w.stable_id).copied())
            .unwrap_or_default();
        Some(self.apparel_wear.entry(id).or_insert(fallback))
    }

    pub fn saved_apparel(&self) -> Vec<(u64, ApparelWearState)> {
        let mut merged: BTreeMap<u64, ApparelWearState> = self.restored_stable_apparel.clone();
        for (&id, &state) in &self.apparel_wear {
            if let Some(w) = self.get_warm(id)
                && w.stable_id != 0
            {
                merged.insert(w.stable_id, state);
            }
        }
        merged.into_iter().collect()
    }

    pub fn restore_stable_apparel(&mut self, entries: Vec<(u64, ApparelWearState)>) {
        self.restored_stable_apparel.clear();
        for (stable_id, state) in entries {
            if stable_id != 0 {
                self.restored_stable_apparel.insert(stable_id, state);
                if let Some(id) = self.slot_for_stable_id(stable_id) {
                    self.apparel_wear.insert(id, state);
                    if let Some(drives) = self.drives.get_mut(id.0 as usize) {
                        drives.set_flag(
                            CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED,
                            state.needs_laundry(),
                        );
                        drives.set_flag(
                            CharacterDrivesPacked::DRIVE_FLAG_APPAREL_NEEDED,
                            state.needs_replacement(),
                        );
                    }
                }
            }
        }
    }

    pub fn bag_of(&self, id: AgentId) -> &[ItemStack] {
        self.bags.get(&id).map_or(&[], SmallVec::as_slice)
    }

    pub fn add_bag_item(&mut self, id: AgentId, item: ItemKind, qty: u16) {
        if qty == 0 || !self.is_alive(id) {
            return;
        }
        let bag = self.bags.entry(id).or_default();
        if let Some(stack) = bag.iter_mut().find(|s| s.item == item) {
            stack.quantity = stack.quantity.saturating_add(qty);
        } else {
            bag.push(ItemStack {
                item,
                quantity: qty,
            });
        }
    }

    pub fn remove_bag_item(&mut self, id: AgentId, item: ItemKind, qty: u16) -> u16 {
        let Some(bag) = self.bags.get_mut(&id) else {
            return 0;
        };
        let Some(pos) = bag.iter().position(|s| s.item == item) else {
            return 0;
        };
        let taken = bag[pos].quantity.min(qty);
        bag[pos].quantity -= taken;
        if bag[pos].quantity == 0 {
            bag.swap_remove(pos);
        }
        if bag.is_empty() {
            self.bags.remove(&id);
        }
        taken
    }

    pub fn set_work_order(&mut self, id: AgentId, order: Option<WorkOrder>) {
        if let Some(order) = order {
            if let Some(k) = self.get_kinematic_mut(id) {
                k.flags |= FLAG_HAS_WORK_BUFFER;
            }
            self.work_orders.insert(id, order);
        } else {
            if let Some(k) = self.get_kinematic_mut(id) {
                k.flags &= !FLAG_HAS_WORK_BUFFER;
            }
            self.work_orders.remove(&id);
        }
    }

    pub fn work_order(&self, id: AgentId) -> Option<&WorkOrder> {
        self.work_orders.get(&id)
    }

    /// Zero-allocation UI name lookup returning static `(given, family)` slices (`>= 100,000` combinations).
    pub fn name_parts(stable_id: u64) -> (&'static str, &'static str) {
        crate::names::name_parts(stable_id)
    }

    /// Lazy UI name formatting by `AgentId` (only allocates when a UI element actually displays it).
    pub fn ui_name(&self, id: AgentId) -> Option<String> {
        let warm = self.get_warm(id)?;
        Some(Self::name_for_stable_id(warm.stable_id))
    }

    pub fn name_for_stable_id(stable_id: u64) -> String {
        let (g, f) = Self::name_parts(stable_id);
        let mut s = String::with_capacity(g.len() + 1 + f.len());
        s.push_str(g);
        s.push(' ');
        s.push_str(f);
        s
    }

    /// Exact conserved item tally across all alive agents (`carrying` + `bags` + `work_buffer`).
    pub fn conserved_item_totals(&self) -> BTreeMap<ItemKind, u64> {
        let mut totals = BTreeMap::new();
        for (idx, k) in self.kinematics.iter().enumerate() {
            if k.flags & FLAG_ALIVE == 0 {
                continue;
            }
            let id = AgentId(idx as u32);
            if let Some(item) = self.warm[idx].carrying_item() {
                *totals.entry(item).or_default() += 1;
            }
            if let Some(bag) = self.bags.get(&id) {
                for stack in bag {
                    *totals.entry(stack.item).or_default() += u64::from(stack.quantity);
                }
            }
            if let Some(order) = self.work_orders.get(&id) {
                for stack in &order.work_buffer {
                    *totals.entry(stack.item).or_default() += u64::from(stack.quantity);
                }
            }
        }
        totals
    }

    pub(crate) fn path_of(&self, id: AgentId) -> Option<&AgentColdPath> {
        self.paths.get(&id)
    }

    pub(crate) fn restore_path(&mut self, id: AgentId, path: AgentColdPath) {
        self.paths.insert(id, path);
    }

    pub(crate) fn memories_of_raw(&self, id: AgentId) -> Option<&[AgentMemory]> {
        self.memories.get(&id).map(|v| v.as_slice())
    }

    pub(crate) fn restore_memory_raw(&mut self, id: AgentId, mem: AgentMemory) {
        self.memories.entry(id).or_default().push(mem);
    }

    /// Total memory footprint in bytes (hot + warm + spatial + cold).
    pub fn memory_bytes(&self) -> usize {
        let hot = self.kinematics.capacity() * std::mem::size_of::<AgentKinematic>();
        let warm = self.warm.capacity() * std::mem::size_of::<AgentWarm>();
        let drives = self.drives.capacity() * std::mem::size_of::<CharacterDrivesPacked>();
        let atomic_desire = self.current_atomic.capacity() + self.current_desire.capacity();
        let trajectories = self.trajectories.capacity() * std::mem::size_of::<TrajectoryRing24h>()
            + self
                .trajectories
                .iter()
                .map(TrajectoryRing24h::memory_bytes)
                .sum::<usize>();
        let free = self.free_slots.capacity() * std::mem::size_of::<u32>();
        let stable_map = self.stable_to_slot.capacity()
            * (std::mem::size_of::<u64>() + std::mem::size_of::<AgentId>() + 1);
        let spatial = self.spatial.memory_bytes();
        let cold_paths = self.paths.capacity()
            * (std::mem::size_of::<AgentId>() + std::mem::size_of::<AgentColdPath>() + 1);
        let cold_bags = self.bags.capacity()
            * (std::mem::size_of::<AgentId>()
                + std::mem::size_of::<SmallVec<[ItemStack; 4]>>()
                + 1);
        let cold_orders = self.work_orders.capacity()
            * (std::mem::size_of::<AgentId>() + std::mem::size_of::<WorkOrder>() + 1);
        let cold_memories = self.memories.capacity()
            * (std::mem::size_of::<AgentId>()
                + std::mem::size_of::<SmallVec<[AgentMemory; 4]>>()
                + 1);
        let cold_relations = self.relations.capacity()
            * (std::mem::size_of::<AgentId>() + std::mem::size_of::<RelationMap>() + 1)
            + self
                .relations
                .values()
                .map(RelationMap::memory_bytes)
                .sum::<usize>();
        let cold_dnas = self.dnas.capacity()
            * (std::mem::size_of::<AgentId>() + std::mem::size_of::<ResidentDNA>() + 1)
            + self.restored_stable_dnas.len()
                * (std::mem::size_of::<u64>() + std::mem::size_of::<ResidentDNA>());
        let cold_apparel = self.apparel_wear.capacity()
            * (std::mem::size_of::<AgentId>() + std::mem::size_of::<ApparelWearState>() + 1)
            + self.restored_stable_apparel.len()
                * (std::mem::size_of::<u64>() + std::mem::size_of::<ApparelWearState>());
        hot + warm
            + drives
            + atomic_desire
            + trajectories
            + free
            + stable_map
            + spatial
            + cold_paths
            + cold_bags
            + cold_orders
            + cold_memories
            + cold_relations
            + cold_dnas
            + cold_apparel
    }
}

pub fn item_to_u16(item: ItemKind) -> u16 {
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

pub fn item_from_u16(code: u16) -> Option<ItemKind> {
    Some(match code {
        0 => ItemKind::Bread,
        1 => ItemKind::Apple,
        2 => ItemKind::Beans,
        3 => ItemKind::Tea,
        4 => ItemKind::Soap,
        5 => ItemKind::Cloth,
        6 => ItemKind::Notebook,
        7 => ItemKind::Pencil,
        8 => ItemKind::Spool,
        9 => ItemKind::Nails,
        10 => ItemKind::Wrench,
        11 => ItemKind::Timber,
        12 => ItemKind::Bandage,
        13 => ItemKind::Antiseptic,
        14 => ItemKind::Fiber,
        15 => ItemKind::RoughBoard,
        16 => ItemKind::Board,
        17 => ItemKind::FruitMash,
        18 => ItemKind::Preserves,
        19 => ItemKind::DepositSlip,
        20 => ItemKind::CoinRoll,
        21 => ItemKind::AdmissionTicket,
        22 => ItemKind::Popcorn,
        23 => ItemKind::FilmCan,
        24 => ItemKind::ReferenceBook,
        25 => ItemKind::StonewareMug,
        26 => ItemKind::Clay,
        27 => ItemKind::WaterMeasure,
        28 => ItemKind::UnfiredMug,
        29 => ItemKind::Igniter,
        30 => ItemKind::GlazedBowl,
        31 => ItemKind::EarthenwareJug,
        32 => ItemKind::CeramicPlate,
        33 => ItemKind::LocalNewspaper,
        34 => ItemKind::DailyNewspaper,
        35 => ItemKind::VideoCassette,
        36 => ItemKind::SnowGlobe,
        37 => ItemKind::PictureBook,
        38 => ItemKind::Magazine,
        39 => ItemKind::Paperback,
        40 => ItemKind::PortableCdPlayer,
        41 => ItemKind::PhotoBook,
        42 => ItemKind::MusicDisc,
        43 => ItemKind::CornGrain,
        44 => ItemKind::SoybeanMeal,
        45 => ItemKind::PelletedFeed,
        46 => ItemKind::SteelStock,
        47 => ItemKind::SteelBlank,
        48 => ItemKind::TurnedSleeve,
        49 => ItemKind::BearingSleeve,
        50 => ItemKind::Basketball,
        51 => ItemKind::BlankPaper,
        52 => ItemKind::ReadingGuide,
        53 => ItemKind::CrudeSoyOil,
        54 => ItemKind::Ham,
        55 => ItemKind::Bacon,
        56 => ItemKind::Egg,
        57 => ItemKind::Orange,
        58 => ItemKind::SaladGreens,
        59 => ItemKind::Mushrooms,
        60 => ItemKind::CoffeeGrounds,
        61 => ItemKind::BrewedCoffee,
        62 => ItemKind::OrangeJuice,
        63 => ItemKind::PreparedBreakfast,
        64 => ItemKind::ConvenienceSandwich,
        65 => ItemKind::GamingHandheld,
        66 => ItemKind::Toothbrush,
        67 => ItemKind::MokaPot,
        68 => ItemKind::Milk,
        69 => ItemKind::Meat,
        70 => ItemKind::Manure,
        71 => ItemKind::FishFillet,
        72 => ItemKind::PastaPack,
        73 => ItemKind::CraftSoda,
        74 => ItemKind::PastryBox,
        75 => ItemKind::OliveOil,
        76 => ItemKind::ColdMedicine,
        77 => ItemKind::Shampoo,
        78 => ItemKind::Detergent,
        79 => ItemKind::WinterCoat,
        80 => ItemKind::RainBoots,
        81 => ItemKind::Umbrella,
        82 => ItemKind::BedLinens,
        83 => ItemKind::LightBulb,
        84 => ItemKind::BatteryPack,
        85 => ItemKind::CastIronPan,
        86 => ItemKind::CutFlowers,
        _ => return None,
    })
}

impl AgentStore {
    /// Apply a uniform `NeedDeltas` across every resident via runtime-dispatched SoA SIMD
    /// (`AVX-512BW` / `AVX2` / scalar), keeping `warm[*].hunger` synchronized with `needs[*].hunger`.
    pub fn apply_needs_delta_soa(
        &mut self,
        delta: crate::needs::NeedDeltas,
        scratch: &mut crate::needs_simd::NeedsSoaBatch,
    ) {
        let count = self.needs.len().min(self.warm.len());
        for i in 0..count {
            self.needs[i].hunger = self.warm[i].hunger;
        }
        scratch.load_from_packed(&self.needs);
        scratch.apply_uniform_delta(delta);
        scratch.store_to_packed(&mut self.needs);
        for i in 0..count {
            self.warm[i].hunger = self.needs[i].hunger;
        }
    }

    /// Gather-apply-scatter a uniform `NeedDeltas` across selected agent slots using a reusable
    /// SoA SIMD scratch buffer (`Tier 1` staggered stepping hot path).
    pub fn apply_needs_delta_indexed_soa(
        &mut self,
        indices: &[usize],
        delta: crate::needs::NeedDeltas,
        scratch: &mut crate::needs_simd::NeedsSoaBatch,
    ) {
        for &slot in indices {
            if let (Some(n), Some(w)) = (self.needs.get_mut(slot), self.warm.get(slot)) {
                n.hunger = w.hunger;
            }
        }
        scratch.load_indexed(&self.needs, indices);
        scratch.apply_uniform_delta(delta);
        scratch.store_indexed(&mut self.needs, indices);
        for &slot in indices {
            if let (Some(n), Some(w)) = (self.needs.get(slot), self.warm.get_mut(slot)) {
                w.hunger = n.hunger;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trajectory_ring_24h_wraparound_preserves_last_64_chronologically_and_serde_roundtrips() {
        let mut ring = TrajectoryRing24h::new();
        assert!(ring.is_empty());
        assert_eq!(ring.memory_bytes(), 0);
        assert!(ring.latest().is_none());

        for i in 0..100u64 {
            ring.push(TrajectorySample {
                tick: i * 10,
                x: i as i32,
                y: -(i as i32),
                level: (i % 3) as i8,
                atomic: atomic_code::WORK_SHIFT,
                desire: DesireTag::Work.as_u8(),
                venue_tag: venue_tag::WORKPLACE,
            });
        }
        assert_eq!(ring.len(), TrajectoryRing24h::CAPACITY);
        let entries = ring.to_chronological_vec();
        assert_eq!(entries.len(), 64);
        assert_eq!(entries[0].tick, 360);
        assert_eq!(entries[63].tick, 990);
        assert_eq!(ring.latest().map(|s| s.tick), Some(990));
        for w in entries.windows(2) {
            assert!(w[0].tick < w[1].tick);
        }

        let recent: Vec<_> = ring.iter_since(900).copied().collect();
        assert_eq!(recent.len(), 10);
        assert_eq!(recent[0].tick, 900);

        // Dedup push ignores identical state and accepts state change.
        assert!(!ring.push_if_changed(entries[63]));
        assert!(ring.push_if_changed(TrajectorySample {
            tick: 1000,
            x: 100,
            y: -100,
            level: 0,
            atomic: atomic_code::USE_TOILET,
            desire: DesireTag::Restroom.as_u8(),
            venue_tag: venue_tag::RESTROOM,
        }));
        assert_eq!(ring.len(), 64);
        assert_eq!(
            ring.latest().map(|s| s.atomic),
            Some(atomic_code::USE_TOILET)
        );

        let json = serde_json::to_string(&ring).expect("serialize ring");
        let decoded: TrajectoryRing24h = serde_json::from_str(&json).expect("deserialize ring");
        assert_eq!(decoded, ring);
    }

    #[test]
    fn agent_store_drives_atomic_desire_trajectory_accessors_and_player_relocation() {
        let mut store = AgentStore::new();
        let npc = store
            .spawn(
                AgentKinematic {
                    pos_x: 12,
                    pos_y: 18,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: 77_001,
                    ..Default::default()
                },
            )
            .expect("spawn npc at slot 0");
        assert_eq!(npc, AgentId(0));

        let drives = CharacterDrivesPacked {
            bladder: 88,
            fun: 42,
            social: 61,
            ..CharacterDrivesPacked::default()
        };
        store.set_drives(npc, drives);
        store.set_current_atomic(npc, atomic_code::USE_TOILET);
        store.set_current_desire(npc, DesireTag::Restroom);
        store.record_trajectory_point(
            npc,
            TrajectorySample {
                tick: 420,
                x: 12,
                y: 18,
                level: 0,
                atomic: atomic_code::USE_TOILET,
                desire: DesireTag::Restroom.as_u8(),
                venue_tag: venue_tag::RESTROOM,
            },
        );

        // Relocating slot 0 NPC when ensuring unified player AgentId(0) must preserve all drives & trajectory!
        let player = store.ensure_player_slot_zero(20, 25, 0);
        assert_eq!(player, AgentId(0));
        let relocated = store.slot_for_stable_id(77_001).expect("relocated npc");
        assert_ne!(relocated, AgentId(0));
        assert_eq!(store.drives_of(relocated).bladder, 88);
        assert_eq!(store.current_atomic_of(relocated), atomic_code::USE_TOILET);
        assert_eq!(store.current_desire_of(relocated), DesireTag::Restroom);
        assert_eq!(
            store.trajectory_of(relocated).map(TrajectoryRing24h::len),
            Some(1)
        );
        assert_eq!(store.drives_of(player), CharacterDrivesPacked::default());
        assert_eq!(store.current_atomic_of(player), atomic_code::NONE);
        assert_eq!(
            store.trajectory_of(player).map(TrajectoryRing24h::len),
            Some(0)
        );
    }

    #[test]
    fn wet_work_soils_clothes_in_a_shift_but_washing_does_not_replace_them() {
        let expose = |work, labor, rain, gear| {
            let mut a = ApparelWearState {
                has_rain_gear: gear,
                ..Default::default()
            };
            for _ in 0..480 {
                a.tick_wear(work, labor, rain, false);
            }
            a
        };
        let leisure = expose(false, false, false, false);
        let desk = expose(true, false, false, false);
        let trade = expose(true, true, false, false);
        let coat = expose(true, false, true, true);
        let wet = expose(true, false, true, false);
        assert!(leisure.soil_01 < desk.soil_01 && !desk.needs_laundry());
        assert!(trade.needs_laundry() && trade.wear_01 > desk.wear_01);
        assert!(coat.soil_01 < wet.soil_01 && coat.wear_01 < wet.wear_01);
        let mut outfit = ApparelWearState::default();
        for day in 1..=14 {
            for minute in 0..1440 {
                outfit.tick_wear(minute < 480, minute < 480, false, minute >= 960);
            }
            assert!(outfit.needs_laundry());
            let before = outfit.wear_01;
            outfit.wash_clean(day * 1440);
            assert!(outfit.wear_01 > before && !outfit.needs_laundry());
        }
        assert!(!outfit.needs_replacement());
        for _ in 0..(90 * 480) {
            outfit.tick_wear(true, true, false, false);
        }
        assert!(outfit.needs_replacement());
    }

    #[test]
    fn apparel_wear_weather_selection_laundry_and_cold_storage_relocation() {
        use crate::routines::atomic::ClothingState;

        let mut wear = ApparelWearState::default();
        assert_eq!(
            wear.select_weather_clothing_state(210, false, false, false),
            ClothingState::Everyday
        );
        assert_eq!(
            wear.select_weather_clothing_state(210, false, true, false),
            ClothingState::WorkUniform
        );
        assert_eq!(
            wear.select_weather_clothing_state(210, false, false, true),
            ClothingState::Sleepwear
        );
        assert_eq!(
            wear.select_weather_clothing_state(20, false, false, false),
            ClothingState::ColdWeather
        );

        // Heavy labor in rain soils & wears apparel rapidly until laundry/replacement thresholds trigger.
        for _ in 0..240 {
            wear.tick_wear(true, true, true, false);
        }
        assert!(wear.needs_laundry(), "soil_01={}", wear.soil_01);
        let wear_before_wash = wear.wear_01;
        wear.wash_clean(480);
        assert_eq!(wear.soil_01, 0.0);
        assert_eq!(wear.last_wash_tick, 480);
        assert!(wear.wear_01 >= wear_before_wash);

        // Replacement zeroes wear/soil and equips winter coat + rain gear.
        wear.wear_01 = 0.85;
        assert!(wear.needs_replacement());
        wear.buy_replacement(true, true);
        assert_eq!(wear.wear_01, 0.0);
        assert_eq!(wear.soil_01, 0.0);
        assert!(wear.has_winter_coat);
        assert!(wear.has_rain_gear);
        assert_eq!(
            wear.select_weather_clothing_state(70, false, true, false),
            ClothingState::ColdWeather
        );
        assert_eq!(
            wear.select_weather_clothing_state(120, true, false, false),
            ClothingState::ColdWeather
        );

        // Cold storage in AgentStore syncs compact drive flags & survives slot-0 relocation + serde!
        let mut store = AgentStore::new();
        let npc = store
            .spawn(
                AgentKinematic {
                    pos_x: 5,
                    pos_y: 5,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: 88_001,
                    ..Default::default()
                },
            )
            .expect("spawn npc");
        let soiled = ApparelWearState {
            wear_01: 0.78,
            soil_01: 0.72,
            has_winter_coat: true,
            has_rain_gear: false,
            last_wash_tick: 100,
        };
        store.set_apparel(npc, soiled);
        assert!(
            store
                .drives_of(npc)
                .has_flag(CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED)
        );
        assert!(
            store
                .drives_of(npc)
                .has_flag(CharacterDrivesPacked::DRIVE_FLAG_APPAREL_NEEDED)
        );

        let _ = store.ensure_player_slot_zero(1, 1, 0);
        let relocated = store.slot_for_stable_id(88_001).expect("relocated");
        assert_eq!(store.apparel_of(relocated), soiled);
        let json = serde_json::to_string(&soiled).expect("serialize apparel");
        let decoded: ApparelWearState = serde_json::from_str(&json).expect("deserialize apparel");
        assert_eq!(decoded, soiled);
        let default_from_empty: ApparelWearState =
            serde_json::from_str("{}").expect("serde default apparel");
        assert_eq!(default_from_empty, ApparelWearState::default());

        // New atomic_code constants 36..=49 map cleanly to postures & non-empty labels.
        for code in atomic_code::SEEK_MEDICAL..=atomic_code::COOK_STOVE {
            assert!(!atomic_code::label(code).is_empty());
            let posture = atomic_code::to_posture(code);
            assert!(posture.clip_index() < crate::site_cast_sim::ActorPosture::CLIP_COUNT);
        }
        assert_eq!(
            atomic_code::to_posture(atomic_code::CLEAN_RESTROOM),
            crate::site_cast_sim::ActorPosture::CleanSweep
        );
        assert_eq!(
            atomic_code::to_posture(atomic_code::TREAT_PATIENT),
            crate::site_cast_sim::ActorPosture::TreatPatient
        );
        assert_eq!(
            atomic_code::to_posture(atomic_code::COOK_STOVE),
            crate::site_cast_sim::ActorPosture::CookStove
        );
        assert_eq!(
            atomic_code::to_posture(atomic_code::REPAIR_UTILITY),
            crate::site_cast_sim::ActorPosture::RepairUtility
        );
    }

    #[test]
    fn wave7_item_u16_roundtrip_all_87_variants_and_input_controller_swap() {
        for (expected_code, &item) in crate::commonsense::traits::ALL_ITEMS.iter().enumerate() {
            let code = item_to_u16(item);
            assert_eq!(usize::from(code), expected_code);
            assert_eq!(item_from_u16(code), Some(item));
        }
        assert_eq!(item_from_u16(87), None);

        let mut store = AgentStore::new();
        let p0 = store.ensure_player_slot_zero(10, 12, 0);
        assert_eq!(p0, AgentId(0));
        let npc = store
            .spawn(
                AgentKinematic {
                    pos_x: 30,
                    pos_y: 40,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: 99_001,
                    ..Default::default()
                },
            )
            .expect("spawn npc");
        assert_eq!(store.input_controller(), Some(AgentId(0)));
        assert_eq!(store.set_input_controller(npc), Some(AgentId(0)));
        assert_eq!(store.input_controller(), Some(npc));
        assert_eq!(
            store.controller(AgentId(0)),
            Some(AgentController::Autonomous)
        );
        assert_eq!(
            store.controller(npc),
            Some(AgentController::InputController)
        );

        // Subsequent ensure_player_slot_zero keeps the active non-zero protagonist intact!
        let kept = store.ensure_player_slot_zero(31, 41, 0);
        assert_eq!(kept, npc);
        assert_eq!(store.input_controller(), Some(npc));
        assert_eq!(
            store.controller(AgentId(0)),
            Some(AgentController::Autonomous)
        );
        assert!(store.is_alive(AgentId(0)));
    }
}
