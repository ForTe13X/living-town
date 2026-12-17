//! A button can only use the item, shelf and addressee the player saw.
//! Refresh the card if stock or a carried stack changed before the press.
use super::{ItemKind, StockContainer, StoreyPosition};
use crate::shop_menu::BagCommand;
use bevy::prelude::*;

#[derive(Default, Clone, Copy)]
pub(crate) struct BagAccess {
    pub(crate) fixtures: usize,
    pub(crate) stock: usize,
    pub(crate) stacks: usize,
    pub(crate) buy: bool,
    pub(crate) put: bool,
    pub(crate) can_cycle: bool,
    pub(crate) recipient: Option<u64>,
    pub(crate) shelf: Option<StoreyPosition>,
    pub(crate) take: Option<ItemKind>,
    pub(crate) held: Option<ItemKind>,
}

impl BagAccess {
    pub(crate) fn food(self) -> bool {
        self.held.is_some_and(ItemKind::is_food)
    }

    pub(super) fn matches(
        self,
        action: BagCommand,
        shelf: Option<&StockContainer>,
        item: Option<ItemKind>,
        held: Option<ItemKind>,
    ) -> bool {
        let same = shelf.map(|s| s.at) == self.shelf;
        match action {
            BagCommand::Take => same && self.take.is_some() && self.take == item,
            BagCommand::Store => same && self.put && self.held == held,
            BagCommand::Eat => self.food() && self.held == held,
            BagCommand::Offer => self.food() && self.held == held && self.recipient.is_some(),
            _ => true,
        }
    }
}

pub(super) fn keyboard(keys: &ButtonInput<KeyCode>) -> Option<BagCommand> {
    use BagCommand::*;
    use KeyCode::*;
    let shift = keys.any_pressed([ShiftLeft, ShiftRight]);
    if shift && keys.any_just_pressed([BracketLeft, BracketRight]) {
        return None;
    }
    // A simultaneous selection and transfer moves only the highlight.
    [
        (KeyI, Toggle),
        (Tab, Fixture),
        (BracketLeft, Stock(-1)),
        (BracketRight, Stock(1)),
        (Comma, Pocket(-1)),
        (Period, Pocket(1)),
        (KeyT, Take),
        (KeyR, Store),
        (KeyC, Eat),
        (KeyG, if shift { Person(1) } else { Offer }),
    ]
    .into_iter()
    .find_map(|(key, action)| keys.just_pressed(key).then_some(action))
}

#[test]
fn a_stale_stack_or_missing_addressee_cannot_consume_or_transfer_the_new_selection() {
    use BagCommand::*;
    let bread = Some(ItemKind::Bread);
    let no_shelf = BagAccess {
        held: bread,
        ..default()
    };
    assert!(no_shelf.matches(Eat, None, None, bread));
    assert!(!no_shelf.matches(Eat, None, None, None));
    assert!(!no_shelf.matches(Offer, None, None, bread));
    assert!(!no_shelf.matches(Store, None, None, bread));
    assert!(!no_shelf.matches(Take, None, None, bread));
    let can_offer = BagAccess {
        recipient: Some(3),
        ..no_shelf
    };
    assert!(can_offer.matches(Offer, None, None, bread));
    let mut keys = ButtonInput::default();
    keys.press(KeyCode::KeyG);
    keys.press(KeyCode::Period);
    assert_eq!(keyboard(&keys), Some(Pocket(1)));
}
