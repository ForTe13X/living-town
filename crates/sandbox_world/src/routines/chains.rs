//! Tier 3: Full 24h `DailyActionChain` covering all 6 life-cycle stages,
//! variants, venues, shift templates, and transit modes.

#![warn(clippy::unwrap_used)]

use super::atomic::{AtomicKind, BreakfastVariant, ClothingState};
use super::procedures::TransitMediaPreference;
use crate::actions::VehicleMode;
use crate::ai::traits::Traits;
use crate::ai::utility::{LeisureActivity, UtilityScorer};
use crate::clock::ShiftTemplate;
use crate::needs::NeedsPacked;
use crate::stock::ItemKind;
use serde::{Deserialize, Serialize};
use worldgen::Point;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifeCycleStage {
    MorningWakeUpHygiene,
    BreakfastAndMedia,
    DressingAndCommute,
    WorkdayAndReturn,
    EveningLeisure,
    BedtimeAndSleep,
}

impl LifeCycleStage {
    pub const ALL: [Self; 6] = [
        Self::MorningWakeUpHygiene,
        Self::BreakfastAndMedia,
        Self::DressingAndCommute,
        Self::WorkdayAndReturn,
        Self::EveningLeisure,
        Self::BedtimeAndSleep,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoffeeMethod {
    CoffeeMachine,
    MokaPot,
    TeaFallback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MealtimeMediaChoice {
    Television,
    Radio,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LunchChoice {
    PackedSandwich,
    WorkplaceCanteen,
    Restaurant,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyActionChain {
    pub home: Point,
    pub workplace: Option<Point>,
    pub shift: ShiftTemplate,
    pub coffee_method: CoffeeMethod,
    pub breakfast_variant: BreakfastVariant,
    pub mealtime_media: MealtimeMediaChoice,
    pub work_clothing: ClothingState,
    pub vehicle_mode: VehicleMode,
    pub transit_media: TransitMediaPreference,
    pub lunch_choice: LunchChoice,
    pub evening_leisure: LeisureActivity,
    pub alarm_minute: u16,
    pub bedtime_minute: u16,
}

impl DailyActionChain {
    pub fn seeded(
        stable_id: u64,
        home: Point,
        workplace: Option<Point>,
        needs: NeedsPacked,
        traits: Traits,
        cold_or_wet: bool,
    ) -> Self {
        let shift = match stable_id % 4 {
            0 => ShiftTemplate::Day,
            1 => ShiftTemplate::Early,
            2 => ShiftTemplate::Second,
            _ => ShiftTemplate::Night,
        };
        let coffee_method = if traits.frugality > 20 || (stable_id & 1) == 1 {
            CoffeeMethod::MokaPot
        } else {
            CoffeeMethod::CoffeeMachine
        };
        let breakfast_variant = BreakfastVariant::ALL[(stable_id as usize) % 8];
        let mealtime_media = if (stable_id >> 3) & 1 == 0 {
            MealtimeMediaChoice::Television
        } else {
            MealtimeMediaChoice::Radio
        };
        let work_clothing = if cold_or_wet {
            ClothingState::ColdWeather
        } else if workplace.is_some() {
            ClothingState::WorkUniform
        } else {
            ClothingState::Everyday
        };
        let vehicle_mode = VehicleMode::CORE_COMMUTE_ALL
            [((stable_id >> 4) as usize) % VehicleMode::CORE_COMMUTE_ALL.len()];
        let transit_media = match (stable_id >> 7) % 3 {
            0 => TransitMediaPreference::Reading(match (stable_id >> 9) % 4 {
                0 => ItemKind::DailyNewspaper,
                1 => ItemKind::LocalNewspaper,
                2 => ItemKind::Magazine,
                _ => ItemKind::Paperback,
            }),
            1 => TransitMediaPreference::Headphones,
            _ => TransitMediaPreference::HandheldGame,
        };
        let lunch_choice = if traits.frugality > 30 {
            LunchChoice::PackedSandwich
        } else if traits.sociability > 25 {
            LunchChoice::Restaurant
        } else {
            LunchChoice::WorkplaceCanteen
        };
        let evening_leisure = LeisureActivity::ALL
            .into_iter()
            .max_by_key(|&act| (UtilityScorer::score_leisure(act, needs, traits, false), act))
            .unwrap_or(LeisureActivity::Reading);

        Self {
            home,
            workplace,
            shift,
            coffee_method,
            breakfast_variant,
            mealtime_media,
            work_clothing,
            vehicle_mode,
            transit_media,
            lunch_choice,
            evening_leisure,
            alarm_minute: shift.wake_minute(),
            bedtime_minute: shift.bedtime_minute(),
        }
    }

    pub fn stage_for_minute(&self, minute_of_day: u16, is_weekend: bool) -> LifeCycleStage {
        let wake = self.shift.wake_minute();
        let rel = (u32::from(minute_of_day) + 1440 - u32::from(wake)) % 1440;
        if rel < 35 {
            LifeCycleStage::MorningWakeUpHygiene
        } else if rel < 65 {
            LifeCycleStage::BreakfastAndMedia
        } else if rel < 95 && !is_weekend {
            LifeCycleStage::DressingAndCommute
        } else if rel < 630 && !is_weekend && self.workplace.is_some() {
            LifeCycleStage::WorkdayAndReturn
        } else if rel < 960 {
            LifeCycleStage::EveningLeisure
        } else {
            LifeCycleStage::BedtimeAndSleep
        }
    }

    /// Return ordered atomic sequence for any stage (usable by headless simulation & verification).
    pub fn stage_atomics(&self, stage: LifeCycleStage) -> Vec<AtomicKind> {
        match stage {
            LifeCycleStage::MorningWakeUpHygiene => vec![
                AtomicKind::WakeUp,
                AtomicKind::UseToilet,
                AtomicKind::TakeShower,
                match self.coffee_method {
                    CoffeeMethod::CoffeeMachine => AtomicKind::MakeCoffeeElectric,
                    CoffeeMethod::MokaPot => AtomicKind::MakeCoffeeMokaPot,
                    CoffeeMethod::TeaFallback => AtomicKind::DrinkTea,
                },
            ],
            LifeCycleStage::BreakfastAndMedia => vec![
                AtomicKind::PrepareBreakfastVariant(self.breakfast_variant),
                AtomicKind::EatMeal,
            ],
            LifeCycleStage::DressingAndCommute => {
                vec![AtomicKind::ChangeClothes, AtomicKind::CommuteTravel]
            }
            LifeCycleStage::WorkdayAndReturn => vec![
                AtomicKind::ClockIn,
                AtomicKind::WorkShift,
                AtomicKind::RecreationBreak,
                AtomicKind::WorkShift,
                AtomicKind::LunchBreak,
                AtomicKind::WorkShift,
                AtomicKind::ClockOut,
                AtomicKind::CommuteTravel,
            ],
            LifeCycleStage::EveningLeisure => {
                vec![AtomicKind::LeisureActivity(self.evening_leisure)]
            }
            LifeCycleStage::BedtimeAndSleep => vec![
                AtomicKind::UseToilet,
                AtomicKind::BrushTeeth,
                AtomicKind::ChangeClothes,
                AtomicKind::SetAlarm,
                AtomicKind::Sleep,
            ],
        }
    }
}
