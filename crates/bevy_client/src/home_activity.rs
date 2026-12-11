//! Player controls for the fitted furniture in an upstairs dwelling.
use super::{
    Expedition,
    footfall_audio::{Cue, Sound},
    sound,
};
use sandbox_world::{Sandbox, home_activity::HomeActivityResult, stock::ItemKind};
use worldgen::{furnishing::activity::ActivityKind, storeys::StoreyPosition};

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
