//! One non-movement command owns a key press across Update and PostUpdate.
//! The map, desk and interactive session remain responsible for their own modality.
use bevy::prelude::{ButtonInput, KeyCode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shortcut {
    Save,
    Load,
    Trajectory,
    Hud,
    Focus,
    Cinema,
    Alpine,
    Life,
    Follow,
    Relief,
    BuyBread,
    ShareBread,
    GameplayPanel,
    Weather,
    PortScenario,
    LifeNext,
    LifePrevious,
    ResidentNext,
    ResidentPrevious,
    TrajectoryNext,
    TrajectoryPrevious,
    StageNext,
    StagePrevious,
}

use Shortcut::*;

const BINDINGS: &[(KeyCode, Shortcut)] = &[
    (KeyCode::F5, Save),
    (KeyCode::F9, Load),
    (KeyCode::F1, Trajectory),
    (KeyCode::F2, Hud),
    (KeyCode::F3, Focus),
    (KeyCode::F4, Cinema),
    (KeyCode::F6, Alpine),
    (KeyCode::F7, Life),
    (KeyCode::F8, Follow),
    (KeyCode::F10, Relief),
    (KeyCode::F11, BuyBread),
    (KeyCode::KeyU, ShareBread),
    (KeyCode::F12, GameplayPanel),
    (KeyCode::KeyZ, Weather),
    (KeyCode::Backquote, PortScenario),
    (KeyCode::BracketRight, LifeNext),
    (KeyCode::BracketLeft, LifePrevious),
    (KeyCode::Quote, ResidentNext),
    (KeyCode::Semicolon, ResidentPrevious),
    (KeyCode::Insert, TrajectoryPrevious),
    (KeyCode::Delete, TrajectoryNext),
    (KeyCode::Equal, StageNext),
    (KeyCode::Minus, StagePrevious),
];

pub(crate) fn shortcut(keys: &ButtonInput<KeyCode>) -> Option<Shortcut> {
    if keys.just_pressed(KeyCode::KeyM)
        || keys.just_pressed(KeyCode::F5) && keys.just_pressed(KeyCode::F9)
    {
        return None;
    }
    BINDINGS
        .iter()
        .find_map(|&(key, action)| keys.just_pressed(key).then_some(action))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_session_command_has_its_own_press_and_does_not_repeat_when_held() {
        for &(key, action) in BINDINGS {
            assert_eq!(
                BINDINGS
                    .iter()
                    .filter(|p| p.0 == key || p.1 == action)
                    .count(),
                1
            );
            let mut keys = ButtonInput::default();
            keys.press(key);
            assert_eq!(shortcut(&keys), Some(action));
            keys.clear();
            assert_eq!(shortcut(&keys), None);
        }
    }

    #[test]
    fn save_and_load_exclude_world_actions_and_ambiguous_chords_are_safe() {
        for (key, expected) in [(KeyCode::F5, Save), (KeyCode::F9, Load)] {
            for other in [
                KeyCode::KeyU,
                KeyCode::F10,
                KeyCode::F11,
                KeyCode::Backquote,
            ] {
                let mut keys = ButtonInput::default();
                keys.press(other);
                keys.press(key);
                assert_eq!(shortcut(&keys), Some(expected));
            }
        }
        for other in [KeyCode::F9, KeyCode::KeyM] {
            let mut keys = ButtonInput::default();
            keys.press(KeyCode::F5);
            keys.press(other);
            assert_eq!(shortcut(&keys), None);
        }
    }
}
