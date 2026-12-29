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
        | ac::CIVIC_ERRAND
        | ac::REPAIR_UTILITY
        | ac::RESTOCK_SHELF
        | ac::DISPATCH_FREIGHT => Some(AtomicKind::WorkShift),
        ac::RECREATION_BREAK => Some(AtomicKind::RecreationBreak),
        ac::LUNCH_BREAK => Some(AtomicKind::LunchBreak),
        ac::CLOCK_OUT => Some(AtomicKind::ClockOut),
        ac::LEISURE_GAMING => Some(AtomicKind::LeisureActivity(LeisureActivity::Gaming)),
        ac::WATCH_SHOW => Some(AtomicKind::WatchShow),
        ac::SIT_QUIETLY => Some(AtomicKind::SitQuietly),
        ac::LEISURE_PARTYING | ac::ENTERTAINMENT | ac::SOCIALIZE | ac::RELIEVE_STRESS => {
            Some(AtomicKind::LeisureActivity(LeisureActivity::Partying))
        }
        ac::LEISURE_READING | ac::ATTEND_SCHOOL | ac::VISIT_LIBRARY => {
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
        ac::BRUSH_TEETH | ac::CLEAN_RESTROOM => Some(AtomicKind::BrushTeeth),
        ac::SET_ALARM => Some(AtomicKind::SetAlarm),
        ac::SLEEP => Some(AtomicKind::Sleep),
        ac::WARM_UP | ac::SEEK_WARMTH => Some(AtomicKind::WarmUp),
        ac::TREAT_INJURY | ac::SEEK_MEDICAL | ac::TREAT_PATIENT => Some(AtomicKind::TreatInjury),
        _ => None,
    }
}

/// Map a live `PlayerFixtureActionKind` onto its canonical `AtomicKind`.
pub const fn player_fixture_kind_to_atomic(kind: PlayerFixtureActionKind) -> AtomicKind {
    match kind {
        PlayerFixtureActionKind::Toilet => AtomicKind::UseToilet,
        PlayerFixtureActionKind::Shower => AtomicKind::TakeShower,
        PlayerFixtureActionKind::Vanity => AtomicKind::WashHands,
        PlayerFixtureActionKind::Bed => AtomicKind::Sleep,
        PlayerFixtureActionKind::Stove | PlayerFixtureActionKind::Toaster => {
            AtomicKind::PrepareBreakfast
        }
        PlayerFixtureActionKind::Fridge => AtomicKind::LeisureActivity(LeisureActivity::Shopping),
        PlayerFixtureActionKind::DiningChair => AtomicKind::EatMeal,
        PlayerFixtureActionKind::CoffeeMachine => AtomicKind::MakeCoffeeElectric,
        PlayerFixtureActionKind::Heater => AtomicKind::WarmUp,
        PlayerFixtureActionKind::DinerSeat => AtomicKind::EatMeal,
        PlayerFixtureActionKind::EntertainmentSeat => {
            AtomicKind::LeisureActivity(LeisureActivity::Partying)
        }
        PlayerFixtureActionKind::ShopShelf => {
            AtomicKind::LeisureActivity(LeisureActivity::Shopping)
        }
        PlayerFixtureActionKind::Workstation => AtomicKind::WorkShift,
        PlayerFixtureActionKind::ClinicTreatment => AtomicKind::TreatInjury,
        PlayerFixtureActionKind::LaundryWash => AtomicKind::WashGarment,
        PlayerFixtureActionKind::BankPostal => AtomicKind::WorkShift,
        PlayerFixtureActionKind::HotelReception | PlayerFixtureActionKind::LibraryStudy => {
            AtomicKind::LeisureActivity(LeisureActivity::Reading)
        }
        PlayerFixtureActionKind::WardrobeChange => AtomicKind::ChangeClothes,
        PlayerFixtureActionKind::CleanRestroom => AtomicKind::BrushTeeth,
        PlayerFixtureActionKind::RepairUtility => AtomicKind::WorkShift,
    }
}

/// Map a live player `AtomicKind` onto its grounded `footfall_audio::Cue`.
pub(crate) fn atomic_to_cue(kind: AtomicKind, changed: bool) -> Option<Cue> {
    match kind {
        AtomicKind::WakeUp if changed => Some(Cue::AlarmChime),
        AtomicKind::UseToilet if changed => Some(Cue::ToiletFlush),
        AtomicKind::TakeShower => Some(Cue::ShowerSpray),
        AtomicKind::WashHands | AtomicKind::WashGarment => Some(Cue::ShowerSpray),
        AtomicKind::BrushTeeth => Some(Cue::BrushTeeth),
        AtomicKind::MakeCoffeeElectric => Some(Cue::CoffeeBrew),
        AtomicKind::MakeCoffeeMokaPot => Some(Cue::MokaPour),
        AtomicKind::Kitchen(MealTask::Cook(_)) => Some(Cue::PanSizzle),
        AtomicKind::Kitchen(MealTask::Toast) if changed => Some(Cue::WoodShelf),
        AtomicKind::Kitchen(MealTask::Brew) => Some(Cue::CoffeeBrew),
        AtomicKind::Kitchen(MealTask::Collect(_)) if changed => Some(Cue::BagRustle),
        AtomicKind::PrepareBreakfast | AtomicKind::PrepareBreakfastVariant(_) => {
            Some(Cue::PanSizzle)
        }
        AtomicKind::EatMeal
        | AtomicKind::Kitchen(MealTask::Eat(_))
        | AtomicKind::LunchBreak
        | AtomicKind::LeisureActivity(LeisureActivity::Restaurants) => Some(Cue::CutleryClink),
        AtomicKind::DrinkTea | AtomicKind::DrinkWater => Some(Cue::MugSip),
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

/// Map a compact `atomic_code` onto its grounded `footfall_audio::Cue`, distinguishing
/// sink `WASH_HANDS` / `DO_LAUNDRY` water spray and industrial / freight / repair foley.
pub(crate) fn atomic_code_to_cue(code: u8, changed: bool) -> Option<Cue> {
    match code {
        ac::WASH_HANDS | ac::DO_LAUNDRY => Some(Cue::ShowerSpray),
        ac::OPERATE_MACHINE | ac::REPAIR_UTILITY | ac::RESTOCK_SHELF | ac::DISPATCH_FREIGHT => {
            Some(Cue::WoodShelf)
        }
        ac::SHOP_GROCERIES | ac::SHOP_TOILETRIES | ac::BUY_APPAREL if changed => {
            Some(Cue::BagRustle)
        }
        ac::ENTERTAINMENT | ac::SOCIALIZE | ac::RELIEVE_STRESS if changed => {
            Some(Cue::DialogueMurmur)
        }
        _ => atomic_code_to_kind(code).and_then(|k| atomic_to_cue(k, changed)),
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

pub(super) fn keyboard(exp: &mut Expedition) {
    if exp.world.player_home_activity().is_some() {
        leave(exp);
    } else if let Some(fixture) = exp.world.home_activity_in_reach() {
        use_at(exp, fixture, None);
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
    fn wave6_player_fixture_and_atomic_code_mappings_are_complete() {
        assert_eq!(
            player_fixture_kind_to_atomic(PlayerFixtureActionKind::ClinicTreatment),
            AtomicKind::TreatInjury
        );
        assert_eq!(
            player_fixture_kind_to_atomic(PlayerFixtureActionKind::LaundryWash),
            AtomicKind::WashGarment
        );
        assert_eq!(
            player_fixture_kind_to_atomic(PlayerFixtureActionKind::BankPostal),
            AtomicKind::WorkShift
        );
        assert_eq!(
            player_fixture_kind_to_atomic(PlayerFixtureActionKind::LibraryStudy),
            AtomicKind::LeisureActivity(LeisureActivity::Reading)
        );
        assert_eq!(
            player_fixture_kind_to_atomic(PlayerFixtureActionKind::WardrobeChange),
            AtomicKind::ChangeClothes
        );
        assert_eq!(
            player_fixture_kind_to_atomic(PlayerFixtureActionKind::CleanRestroom),
            AtomicKind::BrushTeeth
        );
        assert_eq!(
            player_fixture_kind_to_atomic(PlayerFixtureActionKind::RepairUtility),
            AtomicKind::WorkShift
        );

        for kind in PlayerFixtureActionKind::ALL {
            let _ = player_fixture_kind_to_atomic(kind);
        }

        for code in ac::SEEK_MEDICAL..=ac::COOK_STOVE {
            assert!(
                atomic_code_to_kind(code).is_some(),
                "Wave 6 atomic_code {code} must map to an AtomicKind"
            );
        }
        assert_eq!(
            atomic_code_to_cue(ac::DO_LAUNDRY, true),
            Some(Cue::ShowerSpray)
        );
        assert_eq!(
            atomic_code_to_cue(ac::REPAIR_UTILITY, true),
            Some(Cue::WoodShelf)
        );
        assert_eq!(
            atomic_code_to_cue(ac::COOK_STOVE, true),
            Some(Cue::PanSizzle)
        );
        assert_eq!(
            atomic_code_to_cue(ac::VISIT_LIBRARY, true),
            Some(Cue::PageTurn)
        );
    }
}
