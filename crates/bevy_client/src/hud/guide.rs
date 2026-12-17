//! Button legends share a single focus. A prompt can ask for attention
//! before the conversation exists. Only the open menu promises a selection.
use super::print::{self, DARK, IVORY, Print, SEA, SUN};
use crate::{
    Expedition,
    gameplay::{BagAccess, InventoryPanel},
    shop_encounter, shop_menu,
};
use bevy::prelude::*;
use worldgen::storeys::StoreyPosition;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Legend {
    Walk,
    Card,
    Bag,
}

#[derive(Component, Clone, Copy)]
struct Slot(Legend, usize);
#[derive(Component)]
pub(super) struct Key(Slot);
#[derive(Component)]
pub(super) struct Word(Slot);
#[derive(Component)]
pub(super) struct Hint(Slot, bool);

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Line {
    pad: bool,
    items: [(&'static str, &'static str); 7],
}

impl Line {
    fn new(pad: bool) -> Self {
        Self { pad, ..default() }
    }
    fn add(&mut self, key: &'static str, words: &'static str) {
        if let Some(slot) = self.items.iter_mut().find(|s| s.0.is_empty()) {
            *slot = (key, words)
        }
    }
    fn menu(pad: bool, enabled: bool, ideas: bool) -> Self {
        let mut line = Self::new(pad);
        line.add(if pad { "D-pad" } else { "↑↓" }, "Move");
        if ideas {
            line.add("Y", "Ideas");
        }
        if enabled {
            line.add(if pad { "A" } else { "Enter" }, "Select")
        }
        line.add(if pad { "B" } else { "Esc" }, "Back");
        line
    }
    fn inventory(pad: bool, bag: BagAccess) -> (Self, Self) {
        let mut navigate = Self::new(pad);
        if bag.fixtures > 1 {
            navigate.add(if pad { "RS" } else { "Tab" }, "Fixture")
        }
        if bag.stock > 1 {
            navigate.add(if pad { "← →" } else { "[  ]" }, "Shelf")
        }
        if bag.stacks > 1 {
            navigate.add(if pad { "↑ ↓" } else { ",  ." }, "Bag")
        }
        if bag.can_cycle {
            navigate.add(if pad { "LB / RB" } else { "Shift + G" }, "Switch person")
        }
        navigate.add(if pad { "B" } else { "I" }, "Close");
        let mut actions = Self::new(pad);
        if bag.take.is_some() {
            actions.add(
                if pad { "X" } else { "T" },
                if bag.buy { "Buy" } else { "Take" },
            )
        }
        if bag.put {
            actions.add(if pad { "LS" } else { "R" }, "Put back")
        }
        if bag.food() {
            actions.add(if pad { "Y" } else { "C" }, "Eat");
            if bag.recipient.is_some() {
                actions.add(if pad { "A" } else { "G" }, "Offer")
            }
        }
        (navigate, actions)
    }
    fn floor(exp: &Expedition, stock: bool, carried: bool) -> Self {
        let v = &exp.visit;
        let pad = v.on_pad();
        let mut line = Self::new(pad);
        let has_person = v.target().is_some();
        if v.rebuffed() {
            if v.can_cycle() {
                line.add(if pad { "LB / RB" } else { "← →" }, "Switch")
            }
            line.add(if pad { "B" } else { "Esc" }, "Back");
        } else if v.details {
            line.add("N", "Person");
            line.add("O", "Action");
            line.add("K", "Confirm");
            line.add("Esc", "Back");
        } else {
            if pad || !has_person {
                line.add(if pad { "L" } else { "WASD" }, "Move")
            }
            if stock {
                line.add(if pad { "X" } else { "F11" }, "Buy bread")
            }
            if v.can_cycle() {
                line.add(if pad { "LB / RB" } else { "← →" }, "Switch")
            }
            if !pad {
                if carried && has_person {
                    line.add("U", "Offer bread")
                }
                line.add("I", "Bag");
                line.add("N", "More");
            } else {
                line.add("Select", "Bag");
            }
            line.add(if pad { "Y" } else { "V" }, "View");
        }
        line
    }
}

pub(crate) fn legend(parent: &mut ChildSpawnerCommands, print: &Print, which: Legend) {
    let small = which != Legend::Walk;
    parent
        .spawn((
            which,
            Node {
                display: Display::None,
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                column_gap: px(if which == Legend::Card {
                    7.
                } else if small {
                    14.
                } else {
                    22.
                }),
                row_gap: px(5),
                max_width: percent(100),
                ..default()
            },
        ))
        .with_children(|p| {
            for i in 0..match which {
                Legend::Walk => 7,
                Legend::Bag => 4,
                Legend::Card => 4,
            } {
                let slot = Slot(which, i);
                p.spawn((
                    Word(slot),
                    Node {
                        align_items: AlignItems::Center,
                        column_gap: px(if small { 5. } else { 7. }),
                        ..default()
                    },
                ))
                .with_children(|p| {
                    let size = if small { 21. } else { 24. };
                    p.spawn((
                        Key(slot),
                        Node {
                            min_width: px(size),
                            height: px(size),
                            padding: UiRect::horizontal(px(if which == Legend::Card {
                                4.
                            } else {
                                5.
                            })),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            border_radius: BorderRadius::all(px(4)),
                            ..default()
                        },
                        BackgroundColor(IVORY),
                    ))
                    .with_child((
                        Hint(slot, true),
                        print.label("", if small { 11.5 } else { 12.5 }, DARK),
                    ));
                    p.spawn((
                        Hint(slot, false),
                        print.label("", if small { 12.5 } else { 14. }, IVORY),
                        print::shadow(),
                    ));
                });
            }
        });
}

#[derive(PartialEq, Eq, Clone, Copy)]
pub(super) struct StockKey {
    seed: u64,
    generation: u32,
    epoch: u64,
    revision: u64,
    position: StoreyPosition,
}

#[allow(clippy::type_complexity)]
pub(super) fn update(
    exp: Res<Expedition>,
    inventory: Option<Res<InventoryPanel>>,
    mut stock: Local<Option<(StockKey, bool, bool)>>,
    mut wraps: Query<(&Legend, &mut Node), (Without<Key>, Without<Word>)>,
    mut words: Query<(&Word, &mut Node), (Without<Legend>, Without<Key>)>,
    mut keys: Query<(&Key, &mut Node, &mut BackgroundColor), (Without<Legend>, Without<Word>)>,
    mut hints: Query<(&Hint, &mut Text)>,
) {
    let v = &exp.visit;
    let mut inside = None;
    let active = if v.open() {
        Some((
            Legend::Card,
            if v.hold().is_some() {
                let mut line = Line::new(v.on_pad());
                line.add(if v.on_pad() { "B" } else { "Esc" }, "Let go & leave");
                line
            } else {
                Line::menu(v.on_pad(), v.confirmable(), v.has_ideas())
            },
        ))
    } else if shop_encounter::in_shop(&exp) && !shop_encounter::quiet_hud(&exp) {
        if let Some(panel) = inventory.as_deref().filter(|panel| panel.open) {
            let (controls, actions) = Line::inventory(v.on_pad(), panel.access);
            if !actions.items[0].0.is_empty() {
                inside = Some(actions);
            }
            Some((Legend::Walk, controls))
        } else {
            let world = &exp.world;
            let key = StockKey {
                seed: world.seed(),
                generation: world.generation_version(),
                epoch: exp.view_restore_epoch,
                revision: world.stock_revision(),
                position: StoreyPosition {
                    point: world.player(),
                    level: world.player_level(),
                },
            };
            if stock.as_ref().is_none_or(|(k, _, _)| *k != key) {
                *stock = Some((
                    key,
                    world.displayed_bread(None).is_some(),
                    shop_menu::loaves(world) != 0,
                ));
            }
            stock.map(|(_, near, bag)| (Legend::Walk, Line::floor(&exp, near, bag)))
        }
    } else {
        None
    };
    let current = |which: Legend| {
        if which == Legend::Bag {
            inside.as_ref()
        } else {
            active
                .as_ref()
                .and_then(|(w, line)| (which == *w).then_some(line))
        }
    };
    for (which, mut node) in &mut wraps {
        let display = if current(*which).is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display
        }
    }
    if active.is_none() {
        return;
    }
    for (Word(Slot(which, index)), mut node) in &mut words {
        let Some(line) = current(*which) else {
            continue;
        };
        let display = if line.items[*index].0.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != display {
            node.display = display
        }
    }
    for (Key(Slot(which, index)), mut node, mut bg) in &mut keys {
        let Some(line) = current(*which) else {
            continue;
        };
        let key = line.items[*index].0;
        let face = line.pad && matches!(key, "A" | "B" | "X" | "Y" | "L");
        let radius = BorderRadius::all(px(if face { 30. } else { 4. }));
        if node.border_radius != radius {
            node.border_radius = radius
        }
        let color = match key {
            "A" if face => SEA,
            "X" if face => Color::srgb(0.65, 0.83, 1.),
            "Y" if face => SUN,
            "B" if face => Color::srgb(1., 0.725, 0.64),
            _ => IVORY,
        };
        bg.set_if_neq(BackgroundColor(color));
    }
    for (Hint(Slot(which, index), button), mut text) in &mut hints {
        let Some(line) = current(*which) else {
            continue;
        };
        let (key, action) = line.items[*index];
        let next = if *button { key } else { action };
        if text.0 != next {
            text.0 = next.into()
        }
    }
}

#[test]
fn inventory_only_advertises_the_actions_that_can_be_attempted() {
    use sandbox_world::stock::ItemKind;
    for pad in [false, true] {
        let (close, empty) = Line::inventory(pad, BagAccess::default());
        assert_eq!(close.items[0].1, "Close");
        assert!(empty.items[0].0.is_empty());
        let (nav, actions) = Line::inventory(
            pad,
            BagAccess {
                stacks: 1,
                held: Some(ItemKind::Bread),
                recipient: Some(7),
                ..default()
            },
        );
        assert_eq!(nav, close);
        assert_eq!(actions.items[0], (if pad { "Y" } else { "C" }, "Eat"));
        assert_eq!(actions.items[1], (if pad { "A" } else { "G" }, "Offer"));
        assert!(actions.items[2].0.is_empty());
    }
}

#[test]
fn disabled_selection_keeps_a_way_back_without_promising_confirmation() {
    for pad in [false, true] {
        let ideas = Line::menu(pad, true, true);
        assert_eq!(ideas.items[1], ("Y", "Ideas"));
        assert_eq!(ideas.items[3].1, "Back");
        let answer = Line::menu(pad, true, false);
        assert_eq!(answer.items[1], (if pad { "A" } else { "Enter" }, "Select"));
        let spent = Line::menu(pad, false, false);
        assert_eq!(spent.items[1], answer.items[2]);
        assert!(spent.items[2].0.is_empty());
    }
}
