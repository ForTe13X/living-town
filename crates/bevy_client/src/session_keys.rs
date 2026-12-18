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
    // Do not let a mixed panel chord fall through to a trade. Saving
    // and restoring retain their precedence over other shortcuts.
    if keys.just_pressed(KeyCode::F12)
        && !keys.any_just_pressed([KeyCode::F5, KeyCode::F9])
        && BINDINGS
            .iter()
            .any(|&(key, action)| action != GameplayPanel && keys.just_pressed(key))
    {
        return None;
    }
    BINDINGS
        .iter()
        .find_map(|&(key, action)| keys.just_pressed(key).then_some(action))
}

/// F12 has three different consumers. Resolve the chord once so that
/// a diagnostic capture can never advance an example quest or dialogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PanelCommand {
    Toggle,
    Capture,
    Showcase,
}

pub(crate) fn panel_command(keys: &ButtonInput<KeyCode>) -> Option<PanelCommand> {
    if shortcut(keys) != Some(GameplayPanel)
        || keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight])
        || keys.any_just_pressed([KeyCode::Escape, KeyCode::Enter])
        || keys.just_pressed(KeyCode::NumpadEnter)
    {
        return None;
    }
    let control = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    match (control, shift) {
        (false, false) => Some(PanelCommand::Toggle),
        (true, false) => Some(PanelCommand::Capture),
        (false, true) => Some(PanelCommand::Showcase),
        (true, true) => None,
    }
}

#[cfg(test)]
mod chord_tests {
    use super::*;
    #[test]
    fn a_capture_cannot_execute_a_showcase_or_open_an_invisible_panel() {
        for ctrl in [KeyCode::ControlLeft, KeyCode::ControlRight] {
            for shift in [KeyCode::ShiftLeft, KeyCode::ShiftRight] {
                for (others, expected) in [
                    (vec![], Some(PanelCommand::Toggle)),
                    (vec![shift], Some(PanelCommand::Showcase)),
                    (vec![ctrl], Some(PanelCommand::Capture)),
                    (vec![ctrl, shift], None),
                    (vec![KeyCode::AltRight], None),
                    (vec![KeyCode::Enter], None),
                    (vec![KeyCode::Escape], None),
                    (vec![KeyCode::F5], None),
                    (vec![KeyCode::F9], None),
                    (vec![KeyCode::F11], None),
                    (vec![KeyCode::F10], None),
                    (vec![KeyCode::NumpadEnter], None),
                    (vec![KeyCode::KeyM], None),
                    (vec![KeyCode::KeyU], None),
                    (vec![KeyCode::KeyZ], None),
                ] {
                    let mut keys = ButtonInput::default();
                    for key in others {
                        keys.press(key);
                    }
                    keys.press(KeyCode::F12);
                    assert_eq!(panel_command(&keys), expected);
                    assert!(!matches!(
                        shortcut(&keys),
                        Some(BuyBread | ShareBread | Relief | Weather)
                    ));
                    keys.clear();
                    assert_eq!(panel_command(&keys), None);
                }
            }
        }
    }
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
