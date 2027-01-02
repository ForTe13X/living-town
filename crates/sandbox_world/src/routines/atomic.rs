//! Tier 1: `AtomicAction`, `AtomicSpec`, `InterruptPolicy`, `MediaChannel`, and `WorkBuffer`
//! with strict tick-by-tick `ItemKind` conservation and overlapping-action rejection.

#![warn(clippy::unwrap_used)]

use crate::agents::{AgentId, WorkOrder};
use crate::ai::affordances::AffordanceKind;
use crate::ai::utility::LeisureActivity;
use crate::needs::NeedDeltas;
use crate::radio::RadioStation;
use crate::stock::{ItemKind, ItemStack};
use crate::television::TelevisionChannel;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use worldgen::{Point, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InterruptPolicy {
    NonInterruptible,
    Yieldable,
    Preemptible,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaChannel {
    #[default]
    None,
    Television(TelevisionChannel),
    Radio(RadioStation),
    Reading(ItemKind),
    Headphones(ItemKind),
    HandheldGame(ItemKind),
}

impl MediaChannel {
    pub const fn need_deltas(self) -> NeedDeltas {
        match self {
            Self::None => NeedDeltas::ZERO,
            Self::Television(_) => NeedDeltas {
                stress: -1,
                morale: 1,
                ..NeedDeltas::ZERO
            },
            Self::Radio(_) => NeedDeltas {
                stress: -1,
                morale: 1,
                ..NeedDeltas::ZERO
            },
            Self::Reading(_) => NeedDeltas {
                stress: -1,
                morale: 1,
                ..NeedDeltas::ZERO
            },
            Self::Headphones(_) => NeedDeltas {
                stress: -2,
                morale: 1,
                ..NeedDeltas::ZERO
            },
            Self::HandheldGame(_) => NeedDeltas {
                stress: -1,
                morale: 2,
                ..NeedDeltas::ZERO
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BreakfastVariant {
    Ham,
    Bacon,
    GrilledToast,
    FriedEgg,
    FreshOrangeJuice,
    SimpleSalad,
    FriedMushrooms,
    ConvenienceSandwich,
}

impl BreakfastVariant {
    pub const ALL: [Self; 8] = [
        Self::Ham,
        Self::Bacon,
        Self::GrilledToast,
        Self::FriedEgg,
        Self::FreshOrangeJuice,
        Self::SimpleSalad,
        Self::FriedMushrooms,
        Self::ConvenienceSandwich,
    ];

    pub const fn required_input(self) -> ItemKind {
        match self {
            Self::Ham => ItemKind::Ham,
            Self::Bacon => ItemKind::Bacon,
            Self::GrilledToast => ItemKind::Bread,
            Self::FriedEgg => ItemKind::Egg,
            Self::FreshOrangeJuice => ItemKind::Orange,
            Self::SimpleSalad => ItemKind::SaladGreens,
            Self::FriedMushrooms => ItemKind::Mushrooms,
            Self::ConvenienceSandwich => ItemKind::ConvenienceSandwich,
        }
    }

    pub const fn output_item(self) -> ItemKind {
        match self {
            Self::FreshOrangeJuice => ItemKind::OrangeJuice,
            Self::ConvenienceSandwich => ItemKind::ConvenienceSandwich,
            _ => ItemKind::PreparedBreakfast,
        }
    }

    pub const fn requires_stove_or_toaster(self) -> bool {
        matches!(
            self,
            Self::Ham | Self::Bacon | Self::GrilledToast | Self::FriedEgg | Self::FriedMushrooms
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClothingState {
    Sleepwear,
    #[default]
    Everyday,
    WorkUniform,
    Athletic,
    Formal,
    ColdWeather,
}

impl ClothingState {
    pub const ALL: [Self; 6] = [
        Self::Sleepwear,
        Self::Everyday,
        Self::WorkUniform,
        Self::Athletic,
        Self::Formal,
        Self::ColdWeather,
    ];

    pub const fn is_insulated(self) -> bool {
        matches!(self, Self::ColdWeather)
    }
}

/// What the user of a working shower has on their body. The selected
/// outfit stays put while it is set aside. Losing the fixture releases
/// this temporary state, including on interruption or after a restore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowerPhase {
    Undressing,
    Entering,
    Rinsing,
    Leaving,
    Dressing,
}

impl ShowerPhase {
    /// Boundaries in the actual interval between claiming the fitting
    /// and the final tick. Read both ends from the same clock.
    pub const CHANGE: f32 = 0.08;
    pub const WATER: f32 = 0.32;

    pub fn at(fraction: f32) -> Self {
        let edge = fraction.min(1. - fraction);
        match (edge, fraction < 0.5) {
            (t, true) if t < Self::CHANGE => Self::Undressing,
            (t, false) if t < Self::CHANGE => Self::Dressing,
            (t, true) if t < Self::WATER => Self::Entering,
            (t, false) if t < Self::WATER => Self::Leaving,
            _ => Self::Rinsing,
        }
    }

    pub fn wearing_wrap(self) -> bool {
        matches!(self, Self::Entering | Self::Rinsing | Self::Leaving)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AtomicKind {
    WakeUp,
    UseToilet,
    TakeShower,
    MakeCoffeeElectric,
    MakeCoffeeMokaPot,
    DrinkTea,
    DrinkWater,
    PrepareBreakfast,
    PrepareBreakfastVariant(BreakfastVariant),
    EatMeal,
    ChangeClothes,
    CommuteTravel,
    ClockIn,
    WorkShift,
    RecreationBreak,
    LunchBreak,
    ClockOut,
    LeisureActivity(LeisureActivity),
    BrushTeeth,
    SetAlarm,
    Sleep,
    WarmUp,
    TreatInjury,
    WatchShow,
    SitQuietly,
    WashHands,
    Kitchen(super::MealTask),
    WashGarment,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtomicSpec {
    pub kind: AtomicKind,
    pub duration_ticks: u16,
    pub required_affordance: Option<AffordanceKind>,
    pub requires_power: bool,
    pub requires_water: bool,
    pub item_inputs: SmallVec<[(ItemKind, u16); 3]>,
    pub item_outputs: SmallVec<[(ItemKind, u16); 3]>,
    pub need_deltas_per_tick: NeedDeltas,
    pub interrupt: InterruptPolicy,
    pub allows_concurrent_media: bool,
}

impl AtomicSpec {
    /// The fitting stays reserved while the actor sits down and stands
    /// up. The two transfers do not provide additional hygiene or relief.
    pub(super) fn fixture_ticks(&self) -> u16 {
        match self.kind {
            AtomicKind::UseToilet => self.duration_ticks + 2,
            _ => self.duration_ticks,
        }
    }

    pub(super) fn working_tick(&self, action: &ActiveAtomic) -> bool {
        // Read the persisted interval. A shorter action in an older save
        // or a household supply stop has no reserved transfer time.
        if action.total_ticks <= self.duration_ticks {
            return true;
        }
        let edge = (self.fixture_ticks().min(action.total_ticks) - self.duration_ticks) / 2;
        action.remaining_ticks > edge && action.remaining_ticks <= action.total_ticks - edge
    }
}

pub fn atomic_spec(kind: AtomicKind) -> AtomicSpec {
    use SmallVec as SV;
    match kind {
        AtomicKind::Kitchen(task) => task.spec(),
        AtomicKind::WakeUp => AtomicSpec {
            kind,
            duration_ticks: 1,
            required_affordance: Some(AffordanceKind::Bed),
            requires_power: false,
            requires_water: false,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas::ZERO,
            interrupt: InterruptPolicy::NonInterruptible,
            allows_concurrent_media: false,
        },
        AtomicKind::UseToilet => AtomicSpec {
            kind,
            duration_ticks: 3,
            required_affordance: Some(AffordanceKind::Toilet),
            requires_power: false,
            requires_water: false,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas {
                hygiene: 1,
                stress: -1,
                ..NeedDeltas::ZERO
            },
            interrupt: InterruptPolicy::Yieldable,
            allows_concurrent_media: true,
        },
        AtomicKind::TakeShower => AtomicSpec {
            kind,
            duration_ticks: 8,
            required_affordance: Some(AffordanceKind::Shower),
            requires_power: false,
            requires_water: true,
            item_inputs: SV::from_slice(&[(ItemKind::Soap, 1)]),
            // Soap is conserved/reusable bar across daily showers.
            item_outputs: SV::from_slice(&[(ItemKind::Soap, 1)]),
            need_deltas_per_tick: NeedDeltas {
                hygiene: 6,
                warmth: 1,
                stress: -1,
                morale: 1,
                ..NeedDeltas::ZERO
            },
            interrupt: InterruptPolicy::Yieldable,
            allows_concurrent_media: false,
        },
        AtomicKind::MakeCoffeeElectric => AtomicSpec {
            kind,
            duration_ticks: 4,
            required_affordance: Some(AffordanceKind::CoffeeMachine),
            requires_power: true,
            requires_water: true,
            item_inputs: SV::from_slice(&[
                (ItemKind::CoffeeGrounds, 1),
                (ItemKind::StonewareMug, 1),
            ]),
            item_outputs: SV::from_slice(&[
                (ItemKind::BrewedCoffee, 1),
                (ItemKind::StonewareMug, 1),
            ]),
            need_deltas_per_tick: NeedDeltas::ZERO,
            interrupt: InterruptPolicy::Yieldable,
            allows_concurrent_media: true,
        },
        AtomicKind::MakeCoffeeMokaPot => AtomicSpec {
            kind,
            duration_ticks: 6,
            required_affordance: Some(AffordanceKind::Stove),
            requires_power: false,
            requires_water: true,
            item_inputs: SV::from_slice(&[
                (ItemKind::MokaPot, 1),
                (ItemKind::CoffeeGrounds, 1),
                (ItemKind::StonewareMug, 1),
            ]),
            item_outputs: SV::from_slice(&[
                (ItemKind::MokaPot, 1),
                (ItemKind::BrewedCoffee, 1),
                (ItemKind::StonewareMug, 1),
            ]),
            need_deltas_per_tick: NeedDeltas::ZERO,
            interrupt: InterruptPolicy::Yieldable,
            allows_concurrent_media: true,
        },
        AtomicKind::DrinkTea => AtomicSpec {
            kind,
            duration_ticks: 3,
            required_affordance: None,
            requires_power: false,
            requires_water: false,
            item_inputs: SV::from_slice(&[(ItemKind::Tea, 1)]),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas {
                thirst: -12,
                fatigue: -2,
                morale: 2,
                ..NeedDeltas::ZERO
            },
            interrupt: InterruptPolicy::Preemptible,
            allows_concurrent_media: true,
        },
        AtomicKind::DrinkWater => AtomicSpec {
            kind,
            duration_ticks: 2,
            required_affordance: Some(AffordanceKind::Vanity),
            requires_power: false,
            requires_water: true,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas {
                thirst: -20,
                ..NeedDeltas::ZERO
            },
            interrupt: InterruptPolicy::Preemptible,
            allows_concurrent_media: false,
        },
        AtomicKind::PrepareBreakfast => atomic_spec(AtomicKind::PrepareBreakfastVariant(
            BreakfastVariant::GrilledToast,
        )),
        AtomicKind::PrepareBreakfastVariant(variant) => {
            let input = variant.required_input();
            let output = variant.output_item();
            let aff = match variant {
                BreakfastVariant::GrilledToast => Some(AffordanceKind::Toaster),
                BreakfastVariant::Ham
                | BreakfastVariant::Bacon
                | BreakfastVariant::FriedEgg
                | BreakfastVariant::FriedMushrooms => Some(AffordanceKind::Stove),
                BreakfastVariant::FreshOrangeJuice
                | BreakfastVariant::SimpleSalad
                | BreakfastVariant::ConvenienceSandwich => None,
            };
            let power = matches!(variant, BreakfastVariant::GrilledToast);
            let inputs = SV::from_slice(&[(input, 1)]);
            let outputs = SV::from_slice(&[(output, 1)]);
            AtomicSpec {
                kind,
                duration_ticks: if variant == BreakfastVariant::ConvenienceSandwich {
                    2
                } else {
                    5
                },
                required_affordance: aff,
                requires_power: power,
                requires_water: false,
                item_inputs: inputs,
                item_outputs: outputs,
                need_deltas_per_tick: NeedDeltas::ZERO,
                interrupt: InterruptPolicy::Yieldable,
                allows_concurrent_media: true,
            }
        }
        AtomicKind::EatMeal => AtomicSpec {
            kind,
            duration_ticks: 8,
            required_affordance: Some(AffordanceKind::DiningChair),
            requires_power: false,
            requires_water: false,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas {
                hunger: -7,
                thirst: -2,
                morale: 2,
                stress: -1,
                ..NeedDeltas::ZERO
            },
            interrupt: InterruptPolicy::Yieldable,
            allows_concurrent_media: true,
        },
        AtomicKind::ChangeClothes => AtomicSpec {
            kind,
            duration_ticks: 2,
            required_affordance: None,
            requires_power: false,
            requires_water: false,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas::ZERO,
            interrupt: InterruptPolicy::Yieldable,
            allows_concurrent_media: false,
        },
        AtomicKind::CommuteTravel => AtomicSpec {
            kind,
            duration_ticks: 6,
            required_affordance: None,
            requires_power: false,
            requires_water: false,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas {
                fatigue: 1,
                ..NeedDeltas::ZERO
            },
            interrupt: InterruptPolicy::Preemptible,
            allows_concurrent_media: true,
        },
        AtomicKind::ClockIn | AtomicKind::ClockOut => AtomicSpec {
            kind,
            duration_ticks: 1,
            required_affordance: Some(AffordanceKind::Workstation),
            requires_power: false,
            requires_water: false,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas::ZERO,
            interrupt: InterruptPolicy::NonInterruptible,
            allows_concurrent_media: false,
        },
        AtomicKind::WorkShift => AtomicSpec {
            kind,
            duration_ticks: 60,
            required_affordance: Some(AffordanceKind::Workstation),
            requires_power: false,
            requires_water: false,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas {
                fatigue: 1,
                stress: 1,
                ..NeedDeltas::ZERO
            },
            interrupt: InterruptPolicy::Yieldable,
            allows_concurrent_media: false,
        },
        AtomicKind::RecreationBreak => AtomicSpec {
            kind,
            duration_ticks: 10,
            required_affordance: None,
            requires_power: false,
            requires_water: false,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas {
                stress: -2,
                morale: 1,
                fatigue: -1,
                ..NeedDeltas::ZERO
            },
            interrupt: InterruptPolicy::Preemptible,
            allows_concurrent_media: true,
        },
        AtomicKind::LunchBreak => AtomicSpec {
            kind,
            duration_ticks: 12,
            required_affordance: None,
            requires_power: false,
            requires_water: false,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas {
                hunger: -5,
                thirst: -3,
                stress: -1,
                morale: 1,
                ..NeedDeltas::ZERO
            },
            interrupt: InterruptPolicy::Yieldable,
            allows_concurrent_media: true,
        },
        AtomicKind::WatchShow | AtomicKind::SitQuietly => AtomicSpec {
            kind,
            duration_ticks: 12,
            required_affordance: Some(if kind == AtomicKind::WatchShow {
                AffordanceKind::CinemaSeat
            } else {
                AffordanceKind::QuietLounge
            }),
            requires_power: kind == AtomicKind::WatchShow,
            requires_water: false,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas::ZERO,
            interrupt: InterruptPolicy::Preemptible,
            allows_concurrent_media: false,
        },
        AtomicKind::LeisureActivity(act) => {
            let (aff, power, deltas) = match act {
                LeisureActivity::Gaming => (
                    AffordanceKind::ArcadeCabinet,
                    true,
                    NeedDeltas {
                        stress: -2,
                        morale: 3,
                        ..NeedDeltas::ZERO
                    },
                ),
                LeisureActivity::Partying => (
                    AffordanceKind::PartyFloor,
                    false,
                    NeedDeltas {
                        stress: -3,
                        morale: 4,
                        fatigue: 1,
                        ..NeedDeltas::ZERO
                    },
                ),
                LeisureActivity::Reading => (
                    AffordanceKind::Bookcase,
                    false,
                    NeedDeltas {
                        stress: -2,
                        morale: 2,
                        ..NeedDeltas::ZERO
                    },
                ),
                LeisureActivity::Sports => (
                    AffordanceKind::SportsCourt,
                    false,
                    NeedDeltas {
                        stress: -3,
                        morale: 3,
                        fatigue: 2,
                        hygiene: -1,
                        ..NeedDeltas::ZERO
                    },
                ),
                LeisureActivity::Gyms => (
                    AffordanceKind::GymEquipment,
                    false,
                    NeedDeltas {
                        stress: -2,
                        morale: 2,
                        health: 1,
                        fatigue: 2,
                        hygiene: -1,
                        ..NeedDeltas::ZERO
                    },
                ),
                LeisureActivity::Shopping => (
                    AffordanceKind::RetailShelf,
                    false,
                    NeedDeltas {
                        morale: 2,
                        ..NeedDeltas::ZERO
                    },
                ),
                LeisureActivity::Karaoke => (
                    AffordanceKind::KaraokeStage,
                    true,
                    NeedDeltas {
                        stress: -3,
                        morale: 4,
                        ..NeedDeltas::ZERO
                    },
                ),
                // Food, drink and comfort are applied once, at paid service.
                LeisureActivity::Restaurants => {
                    (AffordanceKind::RestaurantTable, false, NeedDeltas::ZERO)
                }
            };
            AtomicSpec {
                kind,
                duration_ticks: 12,
                required_affordance: Some(aff),
                requires_power: power,
                requires_water: false,
                item_inputs: SV::new(),
                item_outputs: SV::new(),
                need_deltas_per_tick: deltas,
                interrupt: InterruptPolicy::Preemptible,
                allows_concurrent_media: matches!(
                    act,
                    LeisureActivity::Reading | LeisureActivity::Restaurants
                ),
            }
        }
        AtomicKind::WashGarment => AtomicSpec {
            kind,
            duration_ticks: crate::laundry::LAUNDRY_WASH_TICKS as u16,
            required_affordance: Some(AffordanceKind::Vanity),
            requires_power: false,
            requires_water: true,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas::ZERO,
            interrupt: InterruptPolicy::Yieldable,
            allows_concurrent_media: false,
        },
        AtomicKind::WashHands => AtomicSpec {
            kind,
            duration_ticks: 3,
            required_affordance: Some(AffordanceKind::Vanity),
            requires_power: false,
            requires_water: true,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas {
                hygiene: 4,
                ..NeedDeltas::ZERO
            },
            interrupt: InterruptPolicy::Yieldable,
            allows_concurrent_media: false,
        },
        AtomicKind::BrushTeeth => AtomicSpec {
            kind,
            duration_ticks: 3,
            required_affordance: Some(AffordanceKind::Vanity),
            requires_power: false,
            requires_water: true,
            item_inputs: SV::from_slice(&[(ItemKind::Toothbrush, 1)]),
            item_outputs: SV::from_slice(&[(ItemKind::Toothbrush, 1)]),
            need_deltas_per_tick: NeedDeltas {
                hygiene: 4,
                morale: 1,
                ..NeedDeltas::ZERO
            },
            interrupt: InterruptPolicy::Yieldable,
            allows_concurrent_media: false,
        },
        AtomicKind::SetAlarm => AtomicSpec {
            kind,
            duration_ticks: 1,
            required_affordance: Some(AffordanceKind::Bed),
            requires_power: false,
            requires_water: false,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas::ZERO,
            interrupt: InterruptPolicy::NonInterruptible,
            allows_concurrent_media: false,
        },
        AtomicKind::Sleep => AtomicSpec {
            kind,
            duration_ticks: 60,
            required_affordance: Some(AffordanceKind::Bed),
            requires_power: false,
            requires_water: false,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas {
                fatigue: -2,
                stress: -1,
                health: 1,
                ..NeedDeltas::ZERO
            },
            interrupt: InterruptPolicy::Yieldable,
            allows_concurrent_media: false,
        },
        AtomicKind::WarmUp => AtomicSpec {
            kind,
            duration_ticks: 6,
            required_affordance: Some(AffordanceKind::Stove),
            requires_power: false,
            requires_water: false,
            item_inputs: SV::new(),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas {
                warmth: 5,
                ..NeedDeltas::ZERO
            },
            interrupt: InterruptPolicy::Preemptible,
            allows_concurrent_media: true,
        },
        AtomicKind::TreatInjury => AtomicSpec {
            kind,
            duration_ticks: 6,
            required_affordance: Some(AffordanceKind::Bed),
            requires_power: false,
            requires_water: false,
            item_inputs: SV::from_slice(&[(ItemKind::Bandage, 1)]),
            item_outputs: SV::new(),
            need_deltas_per_tick: NeedDeltas {
                health: 5,
                stress: -2,
                ..NeedDeltas::ZERO
            },
            interrupt: InterruptPolicy::Yieldable,
            allows_concurrent_media: false,
        },
    }
}

/// Active item reservation buffer ensuring `sum(items) == const` at every tick,
/// including mid-action aborts, utility outages, timeouts, and Tier 0 <-> 1 <-> 2 transitions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkBuffer {
    pub reserved: Vec<ItemStack>,
    pub target: StoreyPosition,
}

impl Default for WorkBuffer {
    fn default() -> Self {
        Self {
            reserved: Vec::new(),
            target: default_target(),
        }
    }
}

impl WorkBuffer {
    pub fn is_empty(&self) -> bool {
        self.reserved.is_empty()
    }

    pub fn push_stack(&mut self, item: ItemKind, quantity: u16) {
        if quantity == 0 {
            return;
        }
        if let Some(s) = self.reserved.iter_mut().find(|s| s.item == item) {
            s.quantity = s.quantity.saturating_add(quantity);
        } else {
            self.reserved.push(ItemStack { item, quantity });
        }
    }

    pub fn to_work_order(&self, started_tick: u64, due_tick: u64) -> WorkOrder {
        WorkOrder {
            target: self.target,
            started_tick,
            due_tick,
            work_buffer: self.reserved.iter().copied().collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveAtomic {
    pub kind: AtomicKind,
    pub started_tick: u64,
    #[serde(default, skip_serializing_if = "crate::world_time::TickPhase::is_zero")]
    pub(crate) started_phase: crate::world_time::TickPhase,
    pub remaining_ticks: u16,
    pub total_ticks: u16,
    pub work_buffer: WorkBuffer,
    pub outputs: Vec<(ItemKind, u16)>,
    pub interrupt: InterruptPolicy,
    pub allows_concurrent_media: bool,
    pub requires_power: bool,
    pub requires_water: bool,
    #[serde(default)]
    pub used_water_measure: bool,
    /// Optional specialized `agents::atomic_code::*` override (e.g. `CLEAN_RESTROOM`,
    /// `TREAT_PATIENT`, `REPAIR_UTILITY`, `RESTOCK_SHELF`, `COOK_STOVE`, `DISPATCH_FREIGHT`,
    /// `ATTEND_SCHOOL`, `VISIT_LIBRARY`, `CIVIC_ERRAND`, `DO_LAUNDRY`, `BUY_APPAREL`, `RELIEVE_STRESS`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atomic_code_override: Option<u8>,
}

/// Exact interval between taking a control and completing the last
/// simulation tick. The same fraction drives the actor, prop and HUD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionTime {
    pub elapsed: std::time::Duration,
    pub remaining: std::time::Duration,
}

impl ActionTime {
    pub fn fraction(self) -> f32 {
        let total = self.elapsed + self.remaining;
        if total.is_zero() {
            1.
        } else {
            self.elapsed.div_duration_f64(total) as f32
        }
    }
}

impl ActiveAtomic {
    pub fn timing(&self, world: &crate::Sandbox) -> ActionTime {
        use crate::WORLD_TICK;
        // A routine can earn its first tick in the same slice that starts
        // the job. A direct interaction can start a nanosecond before the
        // next tick. Neither interval is time spent working at the fitting.
        let earned = self.total_ticks.saturating_sub(self.remaining_ticks);
        let age = world.inhabitant_tick().saturating_sub(self.started_tick);
        let whole = age.min(u64::from(earned)) as u32;
        let phase = world.tick_phase.duration();
        ActionTime {
            elapsed: (WORLD_TICK * whole + phase).saturating_sub(self.started_phase.duration()),
            remaining: (WORLD_TICK * u32::from(self.remaining_ticks)).saturating_sub(phase),
        }
    }
}

impl ActiveAtomic {
    #[inline]
    pub fn effective_atomic_code(&self) -> u8 {
        self.atomic_code_override
            .unwrap_or_else(|| crate::agents::atomic_code::from_atomic_kind(self.kind))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentMediaState {
    pub channel: MediaChannel,
    pub ticks_engaged: u32,
}

impl AgentMediaState {
    pub fn start(&mut self, channel: MediaChannel) {
        self.channel = channel;
        self.ticks_engaged = 0;
    }

    pub fn stop(&mut self) {
        self.channel = MediaChannel::None;
    }
}

pub fn default_target() -> StoreyPosition {
    StoreyPosition {
        point: Point::new(0, 0),
        level: 0,
    }
}

/// Reserve `inputs` from `AgentStore` bag into a `WorkBuffer` atomically (all-or-nothing!).
pub fn reserve_inputs_for_agent(
    agents: &mut crate::agents::AgentStore,
    agent: AgentId,
    inputs: &[(ItemKind, u16)],
    target: StoreyPosition,
) -> Option<WorkBuffer> {
    // Pre-check all inputs are available before mutating bag.
    let bag = agents.bag_of(agent);
    for &(item, qty) in inputs {
        let have: u16 = bag
            .iter()
            .filter(|s| s.item == item)
            .map(|s| s.quantity)
            .sum();
        if have < qty {
            return None;
        }
    }
    let mut wb = WorkBuffer {
        reserved: Vec::new(),
        target,
    };
    for &(item, qty) in inputs {
        let taken = agents.remove_bag_item(agent, item, qty);
        debug_assert_eq!(taken, qty);
        wb.push_stack(item, taken);
    }
    Some(wb)
}

/// Refund every item held in `WorkBuffer` back into the agent's bag (zero item loss!).
pub fn refund_work_buffer_to_agent(
    agents: &mut crate::agents::AgentStore,
    agent: AgentId,
    wb: &mut WorkBuffer,
) {
    for stack in wb.reserved.drain(..) {
        agents.add_bag_item(agent, stack.item, stack.quantity);
    }
}
