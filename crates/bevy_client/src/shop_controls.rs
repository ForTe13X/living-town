//! Shared controller and keyboard intent. A press can walk, activate or
//! choose an action. It never bubbles through both the card and the world.
use bevy::prelude::*;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum BagCommand {
    Toggle,
    Fixture,
    Stock(i8),
    Pocket(i8),
    Person(i8),
    Take,
    Store,
    Eat,
    Offer,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Focus {
    Walk,
    Conversation,
    Bag,
}

#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum Intent {
    #[default]
    None,
    Next(i8),
    Choose(i8),
    Activate,
    Idea,
    Cancel,
    Buy,
    View,
    Bag(BagCommand),
    Step(i32, i32),
    Disconnected,
}

#[derive(Default)]
pub(crate) struct Controls {
    owner: Option<Entity>,
    pub(super) gamepad: bool,
    axis_held: bool,
    wait_for_center: bool,
}

fn direction(p: &Gamepad) -> Vec2 {
    use GamepadButton::*;
    let x = i32::from(p.pressed(DPadRight)) - i32::from(p.pressed(DPadLeft));
    let y = i32::from(p.pressed(DPadUp)) - i32::from(p.pressed(DPadDown));
    if x != 0 || y != 0 {
        Vec2::new(x as f32, y as f32)
    } else {
        p.left_stick()
    }
}

impl Controls {
    pub(super) fn read(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        pads: &Query<(Entity, &Gamepad)>,
        focus: Focus,
    ) -> Intent {
        use GamepadButton::*;
        let open = focus != Focus::Walk;
        let bag = focus == Focus::Bag;
        let lost = self.owner.is_some_and(|id| !pads.contains(id));
        if lost {
            *self = Self::default();
            if open {
                return Intent::Disconnected;
            }
        }
        let active = pads
            .iter()
            .filter(|(id, p)| {
                (!open || self.owner.is_none_or(|owner| owner == *id))
                    && (p.get_just_pressed().next().is_some()
                        || direction(p).abs().max_element() >= 0.54)
            })
            .min_by_key(|(id, _)| *id);
        if let Some((id, _)) = active {
            self.owner = Some(id);
            self.gamepad = true;
        }
        let pad = self.owner.and_then(|id| pads.get(id).ok()).map(|(_, p)| p);
        if keys.get_just_pressed().next().is_some() {
            self.gamepad = false;
        }
        let button = |b| pad.is_some_and(|p| p.just_pressed(b));
        let stick = pad.map_or(Vec2::ZERO, direction);
        let pressed = if bag {
            self.bag_axis(stick)
        } else {
            self.axis(stick, open)
        };
        if bag {
            // A held stick cannot move the visitor as the ledger closes.
            // Preserve keyboard shortcuts when changing devices.
            if button(East) || button(Select) || keys.just_pressed(KeyCode::Escape) {
                self.release();
                return Intent::Cancel;
            }
            if keys.get_just_pressed().next().is_some() {
                return Intent::None;
            }
            if button(LeftTrigger) {
                return Intent::Bag(BagCommand::Person(-1));
            }
            if button(RightTrigger) {
                return Intent::Bag(BagCommand::Person(1));
            }
            if pressed != Intent::None {
                return pressed;
            }
            for (key, action) in [
                (South, BagCommand::Offer),
                (West, BagCommand::Take),
                (North, BagCommand::Eat),
                (LeftThumb, BagCommand::Store),
                (RightThumb, BagCommand::Fixture),
            ] {
                if button(key) {
                    return Intent::Bag(action);
                }
            }
            return Intent::None;
        }
        if keys.any_just_pressed([KeyCode::Escape, KeyCode::Backspace]) || button(East) {
            self.wait_for_center = self.axis_held;
            return Intent::Cancel;
        }
        // Changing a selection, even on the same frame as confirming,
        // must disarm a decision. Never ask the question on the old row.
        if open {
            if keys.just_pressed(KeyCode::ArrowUp) {
                return Intent::Choose(-1);
            }
            if keys.just_pressed(KeyCode::ArrowDown) {
                return Intent::Choose(1);
            }
            if pressed != Intent::None {
                return pressed;
            }
        }
        let page = if keys.just_pressed(KeyCode::ArrowLeft) || button(LeftTrigger) {
            Intent::Next(-1)
        } else if keys.just_pressed(KeyCode::ArrowRight) || button(RightTrigger) {
            Intent::Next(1)
        } else {
            Intent::None
        };
        // A shoulder press changes the addressee outside the card, too.
        // Do not call the previous person or spend money on the same edge.
        if page != Intent::None {
            return page;
        }
        if open && (button(North) || keys.just_pressed(KeyCode::KeyY)) {
            self.release();
            return Intent::Idea;
        }
        if keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) || button(South) {
            self.release();
            return Intent::Activate;
        }
        if !open {
            if button(Select) {
                self.release();
                return Intent::Bag(BagCommand::Toggle);
            }
            if button(West) {
                return Intent::Buy;
            }
            if button(North) {
                return Intent::View;
            }
        }
        pressed
    }

    fn bag_axis(&mut self, dir: Vec2) -> Intent {
        let horizontal = dir.x.abs() > dir.y.abs();
        let moved = if horizontal {
            Vec2::new(dir.y, -dir.x)
        } else {
            dir
        };
        match self.axis(moved, true) {
            Intent::Choose(by) if horizontal => Intent::Bag(BagCommand::Stock(by)),
            Intent::Choose(by) => Intent::Bag(BagCommand::Pocket(by)),
            _ => Intent::None,
        }
    }

    fn axis(&mut self, dir: Vec2, open: bool) -> Intent {
        let power = dir.abs().max_element();
        if !dir.is_finite() || power < 0.32 {
            self.axis_held = false;
            self.wait_for_center = false;
            return Intent::None;
        }
        if self.wait_for_center || power < 0.54 || (open && self.axis_held) {
            return Intent::None;
        }
        self.axis_held = true;
        if open {
            if dir.x.abs() > dir.y.abs() {
                return Intent::Next(if dir.x > 0. { 1 } else { -1 });
            }
            return Intent::Choose(if dir.y > 0. { -1 } else { 1 });
        }
        if dir.x.abs() > dir.y.abs() {
            Intent::Step(dir.x.signum() as i32, 0)
        } else {
            Intent::Step(0, -dir.y.signum() as i32)
        }
    }

    pub(super) fn release(&mut self) {
        self.wait_for_center = self.axis_held;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn simultaneous(focus: Focus, buttons: &[GamepadButton], keys: &[KeyCode], y: f32) -> Intent {
        use bevy::ecs::system::SystemState;
        let mut world = World::new();
        let mut pad = Gamepad::default();
        for &button in buttons {
            pad.digital_mut().press(button);
        }
        pad.analog_mut().set(GamepadAxis::LeftStickY, y);
        world.spawn(pad);
        let mut input = ButtonInput::<KeyCode>::default();
        for &key in keys {
            input.press(key);
        }
        let mut state = SystemState::<Query<(Entity, &Gamepad)>>::new(&mut world);
        let pads = state.get(&world).expect("test world contains a gamepad");
        Controls::default().read(&input, &pads, focus)
    }

    #[test]
    fn navigation_cannot_confirm_a_choice_or_offer_an_item_by_accident() {
        use GamepadButton::*;
        let card = Focus::Conversation;
        let enter = KeyCode::Enter;
        assert_eq!(
            simultaneous(Focus::Walk, &[South, RightTrigger], &[], 0.),
            Intent::Next(1)
        );
        assert_eq!(
            simultaneous(Focus::Walk, &[West, LeftTrigger], &[], 0.),
            Intent::Next(-1)
        );
        assert_eq!(
            simultaneous(Focus::Walk, &[], &[KeyCode::ArrowLeft, enter], 0.),
            Intent::Next(-1)
        );
        assert_eq!(
            simultaneous(card, &[South, East, DPadDown], &[], 0.),
            Intent::Cancel
        );
        assert_eq!(
            simultaneous(card, &[South, DPadDown], &[], 0.),
            Intent::Choose(1)
        );
        assert_eq!(
            simultaneous(card, &[South, RightTrigger], &[], 0.),
            Intent::Next(1)
        );
        assert_eq!(simultaneous(card, &[South], &[], 0.96), Intent::Choose(-1));
        assert_eq!(simultaneous(card, &[South, North], &[], 0.), Intent::Idea);
        assert_eq!(
            simultaneous(card, &[], &[KeyCode::ArrowRight, enter], 0.),
            Intent::Next(1)
        );
        assert_eq!(
            simultaneous(card, &[], &[KeyCode::ArrowDown, enter], 0.),
            Intent::Choose(1)
        );
        assert_eq!(simultaneous(card, &[], &[enter], 0.), Intent::Activate);
        assert_eq!(
            simultaneous(Focus::Bag, &[South, RightTrigger], &[], 0.),
            Intent::Bag(BagCommand::Person(1))
        );
        assert_eq!(
            simultaneous(Focus::Bag, &[West, DPadLeft], &[], 0.),
            Intent::Bag(BagCommand::Stock(-1))
        );
        assert_eq!(
            simultaneous(Focus::Walk, &[South, DPadRight], &[], 0.),
            Intent::Activate
        );
    }

    #[test]
    fn either_axis_only_moves_one_list_until_the_stick_centres() {
        let mut c = Controls::default();
        assert_eq!(c.bag_axis(Vec2::X), Intent::Bag(BagCommand::Stock(1)));
        assert_eq!(c.bag_axis(Vec2::Y), Intent::None);
        assert_eq!(c.bag_axis(Vec2::ZERO), Intent::None);
        assert_eq!(c.bag_axis(Vec2::Y), Intent::Bag(BagCommand::Pocket(-1)));
        c.release();
        assert_eq!(c.axis(Vec2::Y, false), Intent::None);
    }
    #[test]
    fn change_page_once_and_release_before_walking() {
        let mut c = Controls::default();
        assert_eq!(c.axis(Vec2::X, true), Intent::Next(1));
        assert_eq!(c.axis(Vec2::NEG_X, true), Intent::None);
        assert_eq!(c.axis(Vec2::ZERO, true), Intent::None);
        assert_eq!(c.axis(Vec2::NEG_X, true), Intent::Next(-1));
        c.release();
        assert_eq!(c.axis(Vec2::NEG_X, false), Intent::None);
        assert_eq!(c.axis(Vec2::ZERO, false), Intent::None);
        assert_eq!(c.axis(Vec2::X, false), Intent::Step(1, 0));
    }

    #[test]
    fn walk_can_repeat_but_one_tilt_selects_once_even_across_a_close() {
        let mut c = Controls::default();
        for _ in 0..3 {
            assert_eq!(c.axis(Vec2::X, false), Intent::Step(1, 0));
        }
        assert_eq!(c.axis(Vec2::NEG_Y, true), Intent::None);
        assert_eq!(c.axis(Vec2::ZERO, true), Intent::None);
        assert_eq!(c.axis(Vec2::NEG_Y, true), Intent::Choose(1));
        assert_eq!(c.axis(Vec2::new(0., -0.41), true), Intent::None);
        assert_eq!(c.axis(Vec2::NEG_Y, true), Intent::None);
        c.release();
        assert_eq!(c.axis(Vec2::NEG_Y, false), Intent::None);
        assert_eq!(c.axis(Vec2::new(0., -0.29), false), Intent::None);
        assert_eq!(c.axis(Vec2::NEG_Y, false), Intent::Step(0, 1));
        assert_eq!(c.axis(Vec2::NAN, false), Intent::None);
    }
}
