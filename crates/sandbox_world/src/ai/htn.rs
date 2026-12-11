//! Layer 3 `HtnPlanner` decomposing `AiGoal` into executable task steps with preconditions.

#![warn(clippy::unwrap_used)]

use super::affordances::AffordanceKind;
use super::utility::{AiGoal, LeisureActivity};
use crate::routines::atomic::{AtomicKind, BreakfastVariant};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HtnPrimitive {
    MoveTo(AffordanceKind),
    RunAtomic(AtomicKind),
    ClaimBlackboardJob(u64),
    CompleteBlackboardJob(u64),
    BoardTransitOrVehicle,
    AlightTransitOrVehicle,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HtnPlan {
    pub goal: Option<AiGoal>,
    pub steps: Vec<HtnPrimitive>,
    pub cursor: usize,
}

impl HtnPlan {
    pub fn current(&self) -> Option<HtnPrimitive> {
        self.steps.get(self.cursor).copied()
    }

    pub fn advance(&mut self) -> bool {
        if self.cursor < self.steps.len() {
            self.cursor += 1;
        }
        self.cursor >= self.steps.len()
    }

    pub fn is_complete(&self) -> bool {
        self.cursor >= self.steps.len()
    }
}

pub struct HtnPlanner;

impl HtnPlanner {
    pub fn decompose(goal: AiGoal, needs_commute: bool) -> HtnPlan {
        Self::decompose_for_agent(
            goal,
            needs_commute,
            BreakfastVariant::GrilledToast,
            true,
            false,
        )
    }

    pub fn decompose_for_agent(
        goal: AiGoal,
        needs_commute: bool,
        breakfast_variant: BreakfastVariant,
        power_available: bool,
        has_moka_pot: bool,
    ) -> HtnPlan {
        let mut steps = Vec::new();
        match goal {
            AiGoal::Idle => {}
            AiGoal::MorningRoutine => {
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::WakeUp));
                steps.push(HtnPrimitive::MoveTo(AffordanceKind::Toilet));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::UseToilet));
                steps.push(HtnPrimitive::MoveTo(AffordanceKind::Shower));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::TakeShower));
                if power_available {
                    steps.push(HtnPrimitive::MoveTo(AffordanceKind::CoffeeMachine));
                    steps.push(HtnPrimitive::RunAtomic(AtomicKind::MakeCoffeeElectric));
                } else if has_moka_pot {
                    steps.push(HtnPrimitive::MoveTo(AffordanceKind::Stove));
                    steps.push(HtnPrimitive::RunAtomic(AtomicKind::MakeCoffeeMokaPot));
                } else {
                    steps.push(HtnPrimitive::RunAtomic(AtomicKind::DrinkTea));
                }
            }
            AiGoal::PrepareBreakfast => {
                let effective_variant =
                    if breakfast_variant == BreakfastVariant::GrilledToast && !power_available {
                        BreakfastVariant::ConvenienceSandwich
                    } else {
                        breakfast_variant
                    };
                match effective_variant {
                    BreakfastVariant::GrilledToast => {
                        steps.push(HtnPrimitive::MoveTo(AffordanceKind::Toaster));
                    }
                    BreakfastVariant::Ham
                    | BreakfastVariant::Bacon
                    | BreakfastVariant::FriedEgg
                    | BreakfastVariant::FriedMushrooms => {
                        steps.push(HtnPrimitive::MoveTo(AffordanceKind::Stove));
                    }
                    BreakfastVariant::FreshOrangeJuice
                    | BreakfastVariant::SimpleSalad
                    | BreakfastVariant::ConvenienceSandwich => {}
                }
                steps.push(HtnPrimitive::RunAtomic(
                    AtomicKind::PrepareBreakfastVariant(effective_variant),
                ));
            }
            AiGoal::EatMeal => {
                steps.push(HtnPrimitive::MoveTo(AffordanceKind::DiningChair));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::EatMeal));
            }
            AiGoal::DrinkWater => {
                steps.push(HtnPrimitive::MoveTo(AffordanceKind::Vanity));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::DrinkWater));
            }
            AiGoal::CommuteToWork => {
                if needs_commute {
                    steps.push(HtnPrimitive::BoardTransitOrVehicle);
                    steps.push(HtnPrimitive::AlightTransitOrVehicle);
                }
                steps.push(HtnPrimitive::MoveTo(AffordanceKind::Workstation));
            }
            AiGoal::WorkShift => {
                if needs_commute {
                    steps.push(HtnPrimitive::BoardTransitOrVehicle);
                    steps.push(HtnPrimitive::AlightTransitOrVehicle);
                }
                steps.push(HtnPrimitive::MoveTo(AffordanceKind::Workstation));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::ClockIn));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::WorkShift));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::RecreationBreak));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::LunchBreak));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::ClockOut));
            }
            AiGoal::BlackboardJob(ticket_id) => {
                steps.push(HtnPrimitive::ClaimBlackboardJob(ticket_id));
                steps.push(HtnPrimitive::MoveTo(AffordanceKind::Workstation));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::WorkShift));
                steps.push(HtnPrimitive::CompleteBlackboardJob(ticket_id));
            }
            AiGoal::EveningLeisure(act) => {
                let aff = match act {
                    LeisureActivity::Gaming => AffordanceKind::ArcadeCabinet,
                    LeisureActivity::Partying => AffordanceKind::PartyFloor,
                    LeisureActivity::Reading => AffordanceKind::Bookcase,
                    LeisureActivity::Sports => AffordanceKind::SportsCourt,
                    LeisureActivity::Gyms => AffordanceKind::GymEquipment,
                    LeisureActivity::Shopping => AffordanceKind::RetailShelf,
                    LeisureActivity::Karaoke => AffordanceKind::KaraokeStage,
                    LeisureActivity::Restaurants => AffordanceKind::RestaurantTable,
                };
                if needs_commute {
                    steps.push(HtnPrimitive::BoardTransitOrVehicle);
                    steps.push(HtnPrimitive::AlightTransitOrVehicle);
                }
                steps.push(HtnPrimitive::MoveTo(aff));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::LeisureActivity(act)));
            }
            AiGoal::BedtimeRoutine => {
                steps.push(HtnPrimitive::MoveTo(AffordanceKind::Toilet));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::UseToilet));
                steps.push(HtnPrimitive::MoveTo(AffordanceKind::Vanity));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::BrushTeeth));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::ChangeClothes));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::SetAlarm));
                steps.push(HtnPrimitive::MoveTo(AffordanceKind::Bed));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::Sleep));
            }
            AiGoal::Sleep => {
                steps.push(HtnPrimitive::MoveTo(AffordanceKind::Bed));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::Sleep));
            }
            AiGoal::SeekWarmth => {
                steps.push(HtnPrimitive::MoveTo(AffordanceKind::Stove));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::WarmUp));
            }
            AiGoal::SeekMedical => {
                steps.push(HtnPrimitive::MoveTo(AffordanceKind::Bed));
                steps.push(HtnPrimitive::RunAtomic(AtomicKind::TreatInjury));
            }
        }
        HtnPlan {
            goal: Some(goal),
            steps,
            cursor: 0,
        }
    }
}
