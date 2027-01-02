//! Player controls for the fitted furniture in an upstairs dwelling and universal fixture
//! animation / SFX bridge across interactive world fixtures.
use super::{
    Expedition,
    footfall_audio::{Cue, Sound},
    sound,
};
use bevy::prelude::Message;
use sandbox_world::{
    PlayerFixtureActionKind, Sandbox,
    agents::atomic_code as ac,
    ai::utility::LeisureActivity,
    home_activity::HomeActivityResult,
    routines::{MealTask, atomic::AtomicKind},
    stock::ItemKind,
};
use worldgen::{furnishing::activity::ActivityKind, storeys::StoreyPosition};

/// Bridge message emitted when the player interacts with a world fixture (`Toilet`, `Shower`,
/// `Vanity`, `Bed`, `Stove`, `DinerSeat`, `EntertainmentSeat`, `ShopShelf`, `Workstation`,
/// `ClinicTreatment`, `LaundryWash`, `BankPostal`, `LibraryStudy`, `WardrobeChange`,
/// `CleanRestroom`, `RepairUtility`) so `explorer_figure.rs` and `footfall_audio.rs` immediately
/// align, animate, spawn VFX (such as `ShowerMist`), and play matching SFX even before the next
/// simulation tick.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct PlayerFixtureAnimEvent {
    pub atomic: AtomicKind,
    pub facing_yaw: Option<f32>,
    pub duration_secs: f32,
}

/// Convert a compact `sandbox_world::agents::atomic_code` into an `AtomicKind` for player rig
/// animation, VFX, and soundscape parity.
pub const fn atomic_code_to_kind(code: u8) -> Option<AtomicKind> {
    match code {
        ac::WAKE_UP => Some(AtomicKind::WakeUp),
        ac::USE_TOILET => Some(AtomicKind::UseToilet),
        ac::TAKE_SHOWER => Some(AtomicKind::TakeShower),
        ac::DO_LAUNDRY => Some(AtomicKind::WashGarment),
        ac::MAKE_COFFEE => Some(AtomicKind::MakeCoffeeElectric),
        ac::DRINK_TEA => Some(AtomicKind::DrinkTea),
        ac::DRINK_WATER => Some(AtomicKind::DrinkWater),
        ac::PREPARE_MEAL | ac::COOK_STOVE => Some(AtomicKind::PrepareBreakfast),
        ac::COLLECT_INGREDIENT => Some(AtomicKind::LeisureActivity(LeisureActivity::Shopping)),
        ac::EAT_MEAL | ac::DINE_OUT => Some(AtomicKind::EatMeal),
        ac::CHANGE_CLOTHES => Some(AtomicKind::ChangeClothes),
        ac::COMMUTE => Some(AtomicKind::CommuteTravel),
        ac::CLOCK_IN => Some(AtomicKind::ClockIn),
        ac::WORK_SHIFT
        | ac::OPERATE_MACHINE
        | ac::CLEAN_RESTROOM
        | ac::REPAIR_UTILITY
        | ac::RESTOCK_SHELF
        | ac::DISPATCH_FREIGHT => Some(AtomicKind::WorkShift),
        ac::RECREATION_BREAK | ac::RELIEVE_STRESS => Some(AtomicKind::RecreationBreak),
        ac::LUNCH_BREAK => Some(AtomicKind::LunchBreak),
        ac::CLOCK_OUT => Some(AtomicKind::ClockOut),
        ac::LEISURE_GAMING => Some(AtomicKind::LeisureActivity(LeisureActivity::Gaming)),
        ac::WATCH_SHOW => Some(AtomicKind::WatchShow),
        ac::SIT_QUIETLY => Some(AtomicKind::SitQuietly),
        ac::LEISURE_PARTYING | ac::ENTERTAINMENT | ac::SOCIALIZE => {
            Some(AtomicKind::LeisureActivity(LeisureActivity::Partying))
        }
        ac::LEISURE_READING | ac::ATTEND_SCHOOL | ac::VISIT_LIBRARY | ac::CIVIC_ERRAND => {
            Some(AtomicKind::LeisureActivity(LeisureActivity::Reading))
        }
        ac::LEISURE_SPORTS => Some(AtomicKind::LeisureActivity(LeisureActivity::Sports)),
        ac::LEISURE_GYM => Some(AtomicKind::LeisureActivity(LeisureActivity::Gyms)),
        ac::LEISURE_SHOPPING | ac::SHOP_GROCERIES | ac::SHOP_TOILETRIES | ac::BUY_APPAREL => {
            Some(AtomicKind::LeisureActivity(LeisureActivity::Shopping))
        }
        ac::LEISURE_KARAOKE => Some(AtomicKind::LeisureActivity(LeisureActivity::Karaoke)),
        ac::LEISURE_RESTAURANT => Some(AtomicKind::LeisureActivity(LeisureActivity::Restaurants)),
        ac::WASH_HANDS => Some(AtomicKind::WashHands),
        ac::BRUSH_TEETH => Some(AtomicKind::BrushTeeth),
        ac::SET_ALARM => Some(AtomicKind::SetAlarm),
        ac::SLEEP => Some(AtomicKind::Sleep),
        ac::WARM_UP | ac::SEEK_WARMTH => Some(AtomicKind::WarmUp),
        ac::TREAT_INJURY | ac::SEEK_MEDICAL | ac::TREAT_PATIENT => Some(AtomicKind::TreatInjury),
        _ => None,
    }
}

/// A fallback for a fixture that has been selected before a routine has started.
pub const fn player_fixture_kind_to_atomic(kind: PlayerFixtureActionKind) -> AtomicKind {
    atomic_code_to_kind(kind.atomic_code()).expect("fixture action must have a presentation")
}

/// One reading of the action that drives both the rig and the player's foley.
/// A compact code describes the service (e.g. repair rather than generic work).
/// A matching live routine can add detail such as which appliance is in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlayerAction {
    pub code: u8,
    pub kind: Option<AtomicKind>,
}

impl PlayerAction {
    pub fn live(world: &Sandbox) -> Self {
        let player = world.active_protagonist_id();
        let stored = world.agent_store().current_atomic_of(player);
        let routine = world.agent_routine(player);
        let active = routine.and_then(|r| r.active_atomic.as_ref());
        if let Some(a) = active {
            let code = a.effective_atomic_code();
            if stored == ac::NONE || stored == code {
                // Some scheduled services borrow a generic routine (clinic
                // treatment uses a break). Present the service in that case.
                if ac::from_atomic_kind(a.kind) != code {
                    return Self::from_code(code);
                }
                return Self {
                    code,
                    kind: Some(a.kind),
                };
            }
        }
        // A restored or freshly switched player may only have the compact code.
        let code = if stored != ac::NONE {
            stored
        } else {
            routine
                .and_then(|r| r.active_player_fixture)
                .map_or(ac::NONE, PlayerFixtureActionKind::atomic_code)
        };
        Self::from_code(code)
    }

    fn from_code(code: u8) -> Self {
        Self {
            code,
            kind: atomic_code_to_kind(code),
        }
    }

    pub fn pose(self) -> Option<AtomicKind> {
        match self.kind? {
            // Project concrete tasks onto existing prop and gesture sets.
            AtomicKind::Kitchen(MealTask::Toast) => Some(AtomicKind::PrepareBreakfastVariant(
                sandbox_world::routines::atomic::BreakfastVariant::GrilledToast,
            )),
            AtomicKind::Kitchen(_) => atomic_code_to_kind(self.code),
            other => Some(other),
        }
    }

    pub fn cue(self, changed: bool) -> Option<Cue> {
        match self.code {
            ac::CLEAN_RESTROOM => Some(Cue::ClothRustle),
            ac::OPERATE_MACHINE | ac::REPAIR_UTILITY | ac::RESTOCK_SHELF | ac::DISPATCH_FREIGHT => {
                Some(Cue::WoodShelf)
            }
            ac::SHOP_GROCERIES | ac::SHOP_TOILETRIES | ac::BUY_APPAREL if changed => {
                Some(Cue::BagRustle)
            }
            ac::ENTERTAINMENT | ac::SOCIALIZE | ac::RELIEVE_STRESS if changed => {
                Some(Cue::DialogueMurmur)
            }
            _ => self.kind.and_then(|k| atomic_to_cue(k, changed)),
        }
    }
}

/// Map a live player `AtomicKind` onto its grounded `footfall_audio::Cue`.
pub(crate) fn atomic_to_cue(kind: AtomicKind, changed: bool) -> Option<Cue> {
    match kind {
        AtomicKind::WakeUp if changed => Some(Cue::AlarmChime),
        // Taps and scrub contacts follow the working claim. A toilet
        // flushes and a drink sounds only when the service completes.
        AtomicKind::UseToilet
        | AtomicKind::TakeShower
        | AtomicKind::WashHands
        | AtomicKind::WashGarment
        | AtomicKind::BrushTeeth
        | AtomicKind::DrinkTea
        | AtomicKind::DrinkWater => None,
        AtomicKind::MakeCoffeeElectric => Some(Cue::CoffeeBrew),
        AtomicKind::MakeCoffeeMokaPot => Some(Cue::MokaPour),
        // Follow the hands and vessel only while the actor holds the station.
        AtomicKind::Kitchen(MealTask::Cook(_) | MealTask::Collect(_) | MealTask::Eat(_)) => None,
        AtomicKind::Kitchen(MealTask::Toast) if changed => Some(Cue::WoodShelf),
        AtomicKind::Kitchen(MealTask::Brew) => Some(Cue::CoffeeBrew),
        AtomicKind::PrepareBreakfast | AtomicKind::PrepareBreakfastVariant(_) => {
            Some(Cue::PanSizzle)
        }
        AtomicKind::EatMeal
        | AtomicKind::LunchBreak
        | AtomicKind::LeisureActivity(LeisureActivity::Restaurants) => Some(Cue::CutleryClink),
        AtomicKind::WorkShift | AtomicKind::ClockIn | AtomicKind::ClockOut => Some(Cue::Typing),
        AtomicKind::LeisureActivity(LeisureActivity::Gaming) => Some(Cue::HandheldBlip),
        AtomicKind::LeisureActivity(LeisureActivity::Reading) => Some(Cue::PageTurn),
        AtomicKind::LeisureActivity(LeisureActivity::Shopping) if changed => Some(Cue::BagRustle),
        AtomicKind::LeisureActivity(_) if changed => Some(Cue::DialogueMurmur),
        AtomicKind::WatchShow
        | AtomicKind::SitQuietly
        | AtomicKind::ChangeClothes
        | AtomicKind::Sleep
            if changed =>
        {
            Some(Cue::ClothRustle)
        }
        _ => None,
    }
}

/// Map a live `AtomicKind` onto its unified per-SKU gesture overlay (`Protagonist == NPC`).
pub const fn atomic_to_sku_gesture(
    kind: AtomicKind,
    is_wash_hands: bool,
) -> crate::unified_motion::SkuGestureKind {
    use crate::unified_motion::SkuGestureKind;
    match kind {
        AtomicKind::DrinkTea | AtomicKind::DrinkWater | AtomicKind::MakeCoffeeElectric => {
            SkuGestureKind::SipTilt
        }
        AtomicKind::EatMeal
        | AtomicKind::Kitchen(MealTask::Eat(_))
        | AtomicKind::LunchBreak
        | AtomicKind::LeisureActivity(LeisureActivity::Restaurants) => SkuGestureKind::EatBite,
        AtomicKind::WashHands | AtomicKind::WashGarment => SkuGestureKind::WashScrub,
        AtomicKind::BrushTeeth if is_wash_hands => SkuGestureKind::WashScrub,
        AtomicKind::TakeShower => SkuGestureKind::WashScrub,
        AtomicKind::TreatInjury => SkuGestureKind::ApplyMedicine,
        AtomicKind::LeisureActivity(LeisureActivity::Reading) => SkuGestureKind::PageFlip,
        AtomicKind::WorkShift | AtomicKind::ClockIn | AtomicKind::ClockOut => {
            SkuGestureKind::WorkTool
        }
        _ => SkuGestureKind::None,
    }
}

/// Immediately enqueue the matching foley SFX on `exp.sounds` when the player activates a world
/// fixture during ordinary interactive play (`[E]` / `[F]`).
pub fn play_fixture_sfx(exp: &mut Expedition, atomic: AtomicKind) {
    if let Some(cue) = atomic_to_cue(atomic, true) {
        sound(exp, cue);
    }
}

pub(super) fn use_at(
    exp: &mut Expedition,
    fixture: StoreyPosition,
    food: Option<ItemKind>,
) -> bool {
    let result = exp.world.use_home_activity(fixture, food);
    let success = matches!(
        result,
        HomeActivityResult::Started(_) | HomeActivityResult::Ate(_, _)
    );
    exp.status = match result {
        HomeActivityResult::Started(seat) => match seat.kind {
            ActivityKind::Study => "Seated at the computer. Enter opens the document.".into(),
            ActivityKind::Music => "Playing the upright piano.".into(),
            ActivityKind::Dining => "Seated at the dining table.".into(),
        },
        HomeActivityResult::Ate(_, food) => {
            sound(exp, Cue::Stoneware);
            format!("Ate {} at the dining table.", food.label())
        }
        HomeActivityResult::NeedsFood => "Bring food from the kitchen to this table.".into(),
        HomeActivityResult::Occupied => "Someone is using that place.".into(),
        HomeActivityResult::OutOfReach => "Move to the working side of the furniture.".into(),
        HomeActivityResult::AlreadyUsing => "Stand up before using another place.".into(),
    };
    if success {
        exp.path.clear();
    }
    success
}

pub(super) fn leave(exp: &mut Expedition) -> bool {
    let left = exp.world.leave_home_activity();
    if left {
        exp.desk_draft = None;
        exp.path.clear();
        exp.status = "Stepped away from the furniture.".into();
    } else {
        exp.status = "The way out is occupied.".into();
    }
    left
}

pub(super) fn keyboard(exp: &mut Expedition, approach: Option<&mut crate::foot_travel::Passage>) {
    if exp.world.player_home_activity().is_some() {
        leave(exp);
    } else if let Some(fixture) = exp.world.home_activity_in_reach() {
        if let Some(step) = approach {
            step.queue(exp, crate::foot_travel::Action::Furniture(fixture));
        } else {
            use_at(exp, fixture, None);
        }
    }
}

pub(super) fn hint(world: &Sandbox) -> Option<&'static str> {
    if let Some(seat) = world.player_home_activity() {
        return Some(match seat.kind {
            ActivityKind::Study => "Enter to open the document   /   F to stand",
            ActivityKind::Dining => "At the dining table   /   F to stand",
            ActivityKind::Music => "Playing the upright piano   /   F to stop",
        });
    }
    world
        .home_activity_in_reach()
        .map(|_| "F to use furniture   /   Ctrl + right click to choose a place")
}

#[derive(Default)]
pub(super) struct PianoListener(Option<(StoreyPosition, u64, u64)>);

impl PianoListener {
    pub(super) fn listen(&mut self, exp: &mut Expedition) {
        let Some((piano, note, gain)) = exp.world.audible_home_piano() else {
            self.0 = None;
            return;
        };
        let key = (piano, exp.world.inhabitant_tick(), exp.view_restore_epoch);
        if self.0.replace(key) != Some(key) {
            exp.sounds
                .push(Sound::new(Cue::UprightPiano { note, gain }, None));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_fixture_services_have_their_own_presentation() {
        use AtomicKind as A;
        use PlayerFixtureActionKind as F;
        for fixture in F::ALL {
            let expected = match fixture {
                F::Toilet => A::UseToilet,
                F::Shower => A::TakeShower,
                F::Vanity => A::WashHands,
                F::Bed => A::Sleep,
                F::Stove | F::Toaster => A::PrepareBreakfast,
                F::Fridge | F::ShopShelf => A::LeisureActivity(LeisureActivity::Shopping),
                F::DiningChair | F::DinerSeat => A::EatMeal,
                F::CoffeeMachine => A::MakeCoffeeElectric,
                F::Heater => A::WarmUp,
                F::EntertainmentSeat => A::LeisureActivity(LeisureActivity::Partying),
                F::Workstation | F::CleanRestroom | F::RepairUtility => A::WorkShift,
                F::ClinicTreatment => A::TreatInjury,
                F::LaundryWash => A::WashGarment,
                F::BankPostal | F::HotelReception | F::LibraryStudy => {
                    A::LeisureActivity(LeisureActivity::Reading)
                }
                F::WardrobeChange => A::ChangeClothes,
            };
            assert_eq!(
                player_fixture_kind_to_atomic(fixture),
                expected,
                "{fixture:?}"
            );
        }
        for code in ac::SEEK_MEDICAL..=ac::COOK_STOVE {
            assert!(atomic_code_to_kind(code).is_some(), "missing action {code}");
        }
        for code in [
            ac::USE_TOILET,
            ac::TAKE_SHOWER,
            ac::WASH_HANDS,
            ac::DO_LAUNDRY,
            ac::BRUSH_TEETH,
            ac::DRINK_TEA,
            ac::DRINK_WATER,
        ] {
            assert_eq!(PlayerAction::from_code(code).cue(true), None);
        }
        for (code, cue) in [
            (ac::CLEAN_RESTROOM, Cue::ClothRustle),
            (ac::REPAIR_UTILITY, Cue::WoodShelf),
            (ac::COOK_STOVE, Cue::PanSizzle),
            (ac::VISIT_LIBRARY, Cue::PageTurn),
            (ac::CIVIC_ERRAND, Cue::PageTurn),
        ] {
            assert_eq!(
                PlayerAction::from_code(code).cue(true),
                Some(cue),
                "code {code}"
            );
        }
        let toast = PlayerAction {
            code: ac::PREPARE_MEAL,
            kind: Some(A::Kitchen(MealTask::Toast)),
        };
        assert_eq!(toast.cue(true), Some(Cue::WoodShelf));
        assert_eq!(toast.cue(false), None);
        assert!(matches!(toast.pose(), Some(A::PrepareBreakfastVariant(_))));
    }
}
