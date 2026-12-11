//! Tier 2: `RoutineProcedure` branching state machine with item/utility pre-flight,
//! deterministic fallback branches, and bounded `max_wait_ticks` (zero indefinite deadlocks).

#![warn(clippy::unwrap_used)]

use super::atomic::{AtomicKind, BreakfastVariant, MediaChannel};
use crate::actions::VehicleMode;
use crate::ai::affordances::AffordanceKind;
use crate::radio::RadioStation;
use crate::stock::ItemKind;
use crate::television::TelevisionChannel;
use serde::{Deserialize, Serialize};

pub const DEFAULT_MAX_WAIT_TICKS: u16 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcedureCondition {
    HasPower,
    HasWater,
    HasItem(ItemKind),
    HasAffordance(AffordanceKind),
    HasTelevision,
    HasRadio,
    HasAnyFood,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcedureStep {
    RunAtomic(AtomicKind),
    MoveToAffordance {
        kind: AffordanceKind,
        max_wait_ticks: u16,
    },
    AcquireItem {
        item: ItemKind,
        max_wait_ticks: u16,
    },
    StartMedia(MediaChannel),
    StopMedia,
    Branch {
        cond: ProcedureCondition,
        then_steps: Vec<ProcedureStep>,
        else_steps: Vec<ProcedureStep>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineProcedure {
    pub name: String,
    pub steps: Vec<ProcedureStep>,
    pub cursor: usize,
    pub waited_ticks: u16,
    pub timed_out: bool,
    pub completed: bool,
}

impl RoutineProcedure {
    pub fn new(name: &str, steps: Vec<ProcedureStep>) -> Self {
        Self {
            name: name.to_owned(),
            steps,
            cursor: 0,
            waited_ticks: 0,
            timed_out: false,
            completed: false,
        }
    }

    pub fn current_step(&self) -> Option<&ProcedureStep> {
        self.steps.get(self.cursor)
    }

    pub fn expand_branch(&mut self, take_then: bool) {
        if let Some(ProcedureStep::Branch {
            then_steps,
            else_steps,
            ..
        }) = self.steps.get(self.cursor).cloned()
        {
            let replacement = if take_then { then_steps } else { else_steps };
            self.steps.splice(self.cursor..=self.cursor, replacement);
            self.waited_ticks = 0;
            if self.cursor >= self.steps.len() {
                self.completed = true;
            }
        }
    }

    pub fn advance_step(&mut self) {
        self.cursor = self.cursor.saturating_add(1);
        self.waited_ticks = 0;
        if self.cursor >= self.steps.len() {
            self.completed = true;
        }
    }

    pub fn record_wait_tick(&mut self, max_wait_ticks: u16) -> bool {
        self.waited_ticks = self.waited_ticks.saturating_add(1);
        if self.waited_ticks > max_wait_ticks {
            self.timed_out = true;
            self.completed = true;
            true
        } else {
            false
        }
    }
}

/// Build `MakeCoffee` procedure:
/// `(power && water && CoffeeMachine && CoffeeGrounds && Mug)` -> electric brew
/// **else** `(water && Stove && MokaPot && CoffeeGrounds && Mug)` -> stovetop moka pot brew
/// **else** fallback to `DrinkTea` if available, else skip cleanly.
pub fn make_coffee_procedure() -> RoutineProcedure {
    RoutineProcedure::new(
        "make_coffee",
        vec![ProcedureStep::Branch {
            cond: ProcedureCondition::HasPower,
            then_steps: vec![ProcedureStep::Branch {
                cond: ProcedureCondition::HasAffordance(AffordanceKind::CoffeeMachine),
                then_steps: vec![ProcedureStep::Branch {
                    cond: ProcedureCondition::HasItem(ItemKind::CoffeeGrounds),
                    then_steps: vec![ProcedureStep::Branch {
                        cond: ProcedureCondition::HasItem(ItemKind::StonewareMug),
                        then_steps: vec![ProcedureStep::Branch {
                            cond: ProcedureCondition::HasWater,
                            then_steps: vec![
                                ProcedureStep::MoveToAffordance {
                                    kind: AffordanceKind::CoffeeMachine,
                                    max_wait_ticks: DEFAULT_MAX_WAIT_TICKS,
                                },
                                ProcedureStep::RunAtomic(AtomicKind::MakeCoffeeElectric),
                            ],
                            else_steps: moka_or_tea_fallback(),
                        }],
                        else_steps: moka_or_tea_fallback(),
                    }],
                    else_steps: moka_or_tea_fallback(),
                }],
                else_steps: moka_or_tea_fallback(),
            }],
            else_steps: moka_or_tea_fallback(),
        }],
    )
}

fn moka_or_tea_fallback() -> Vec<ProcedureStep> {
    vec![ProcedureStep::Branch {
        cond: ProcedureCondition::HasAffordance(AffordanceKind::Stove),
        then_steps: vec![ProcedureStep::Branch {
            cond: ProcedureCondition::HasItem(ItemKind::MokaPot),
            then_steps: vec![ProcedureStep::Branch {
                cond: ProcedureCondition::HasItem(ItemKind::CoffeeGrounds),
                then_steps: vec![ProcedureStep::Branch {
                    cond: ProcedureCondition::HasItem(ItemKind::StonewareMug),
                    then_steps: vec![ProcedureStep::Branch {
                        cond: ProcedureCondition::HasWater,
                        then_steps: vec![
                            ProcedureStep::MoveToAffordance {
                                kind: AffordanceKind::Stove,
                                max_wait_ticks: DEFAULT_MAX_WAIT_TICKS,
                            },
                            ProcedureStep::RunAtomic(AtomicKind::MakeCoffeeMokaPot),
                        ],
                        else_steps: tea_fallback(),
                    }],
                    else_steps: tea_fallback(),
                }],
                else_steps: tea_fallback(),
            }],
            else_steps: tea_fallback(),
        }],
        else_steps: tea_fallback(),
    }]
}

fn tea_fallback() -> Vec<ProcedureStep> {
    vec![ProcedureStep::Branch {
        cond: ProcedureCondition::HasItem(ItemKind::Tea),
        then_steps: vec![ProcedureStep::RunAtomic(AtomicKind::DrinkTea)],
        else_steps: vec![],
    }]
}

/// Build `PrepareBreakfast` supporting all 8 variants with fallback to `ConvenienceSandwich`.
pub fn prepare_breakfast_procedure(variant: BreakfastVariant) -> RoutineProcedure {
    let input = variant.required_input();
    let needs_power = matches!(variant, BreakfastVariant::GrilledToast);
    let prep_steps = if needs_power {
        vec![ProcedureStep::Branch {
            cond: ProcedureCondition::HasPower,
            then_steps: vec![ProcedureStep::RunAtomic(
                AtomicKind::PrepareBreakfastVariant(variant),
            )],
            else_steps: vec![ProcedureStep::Branch {
                cond: ProcedureCondition::HasItem(ItemKind::ConvenienceSandwich),
                then_steps: vec![ProcedureStep::RunAtomic(
                    AtomicKind::PrepareBreakfastVariant(BreakfastVariant::ConvenienceSandwich),
                )],
                else_steps: vec![],
            }],
        }]
    } else {
        vec![ProcedureStep::RunAtomic(
            AtomicKind::PrepareBreakfastVariant(variant),
        )]
    };
    RoutineProcedure::new(
        "prepare_breakfast",
        vec![ProcedureStep::Branch {
            cond: ProcedureCondition::HasItem(input),
            then_steps: prep_steps,
            else_steps: vec![ProcedureStep::Branch {
                cond: ProcedureCondition::HasItem(ItemKind::ConvenienceSandwich),
                then_steps: vec![ProcedureStep::RunAtomic(
                    AtomicKind::PrepareBreakfastVariant(BreakfastVariant::ConvenienceSandwich),
                )],
                else_steps: vec![],
            }],
        }],
    )
}

/// Build `EatMeal` with concurrent TV or Radio fallback.
pub fn eat_meal_with_media_procedure(
    prefer_tv: bool,
    tv_channel: TelevisionChannel,
    radio_station: RadioStation,
) -> RoutineProcedure {
    let media_branch = if prefer_tv {
        ProcedureStep::Branch {
            cond: ProcedureCondition::HasTelevision,
            then_steps: vec![ProcedureStep::StartMedia(MediaChannel::Television(
                tv_channel,
            ))],
            else_steps: vec![ProcedureStep::Branch {
                cond: ProcedureCondition::HasRadio,
                then_steps: vec![ProcedureStep::StartMedia(MediaChannel::Radio(
                    radio_station,
                ))],
                else_steps: vec![],
            }],
        }
    } else {
        ProcedureStep::Branch {
            cond: ProcedureCondition::HasRadio,
            then_steps: vec![ProcedureStep::StartMedia(MediaChannel::Radio(
                radio_station,
            ))],
            else_steps: vec![],
        }
    };
    RoutineProcedure::new(
        "eat_meal_with_media",
        vec![
            ProcedureStep::MoveToAffordance {
                kind: AffordanceKind::DiningChair,
                max_wait_ticks: DEFAULT_MAX_WAIT_TICKS,
            },
            media_branch,
            ProcedureStep::RunAtomic(AtomicKind::EatMeal),
            ProcedureStep::StopMedia,
        ],
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitMediaPreference {
    Reading(ItemKind),
    Headphones,
    HandheldGame,
}

/// Build `Commute` procedure with concurrent `TransitMedia` while waiting/in-transit.
pub fn commute_with_media_procedure(
    mode: VehicleMode,
    media: TransitMediaPreference,
) -> RoutineProcedure {
    let mut steps = Vec::new();
    if mode.allows_transit_media() {
        let media_step = match media {
            TransitMediaPreference::Reading(item) => ProcedureStep::Branch {
                cond: ProcedureCondition::HasItem(item),
                then_steps: vec![ProcedureStep::StartMedia(MediaChannel::Reading(item))],
                else_steps: vec![],
            },
            TransitMediaPreference::Headphones => ProcedureStep::Branch {
                cond: ProcedureCondition::HasItem(ItemKind::PortableCdPlayer),
                then_steps: vec![ProcedureStep::Branch {
                    cond: ProcedureCondition::HasItem(ItemKind::MusicDisc),
                    then_steps: vec![ProcedureStep::StartMedia(MediaChannel::Headphones(
                        ItemKind::PortableCdPlayer,
                    ))],
                    else_steps: vec![],
                }],
                else_steps: vec![],
            },
            TransitMediaPreference::HandheldGame => ProcedureStep::Branch {
                cond: ProcedureCondition::HasItem(ItemKind::GamingHandheld),
                then_steps: vec![ProcedureStep::StartMedia(MediaChannel::HandheldGame(
                    ItemKind::GamingHandheld,
                ))],
                else_steps: vec![],
            },
        };
        steps.push(media_step);
    }
    steps.push(ProcedureStep::RunAtomic(AtomicKind::CommuteTravel));
    steps.push(ProcedureStep::StopMedia);
    RoutineProcedure::new("commute_with_media", steps)
}

/// Build `BedtimePrep` procedure: `UseToilet` -> `BrushTeeth` -> `ChangeClothes` -> `SetAlarm` -> `Sleep`.
pub fn bedtime_prep_procedure() -> RoutineProcedure {
    RoutineProcedure::new(
        "bedtime_prep",
        vec![
            ProcedureStep::MoveToAffordance {
                kind: AffordanceKind::Toilet,
                max_wait_ticks: DEFAULT_MAX_WAIT_TICKS,
            },
            ProcedureStep::RunAtomic(AtomicKind::UseToilet),
            ProcedureStep::Branch {
                cond: ProcedureCondition::HasWater,
                then_steps: vec![
                    ProcedureStep::MoveToAffordance {
                        kind: AffordanceKind::Vanity,
                        max_wait_ticks: DEFAULT_MAX_WAIT_TICKS,
                    },
                    ProcedureStep::RunAtomic(AtomicKind::BrushTeeth),
                ],
                else_steps: vec![],
            },
            ProcedureStep::RunAtomic(AtomicKind::ChangeClothes),
            ProcedureStep::RunAtomic(AtomicKind::SetAlarm),
            ProcedureStep::MoveToAffordance {
                kind: AffordanceKind::Bed,
                max_wait_ticks: DEFAULT_MAX_WAIT_TICKS,
            },
            ProcedureStep::RunAtomic(AtomicKind::Sleep),
        ],
    )
}
