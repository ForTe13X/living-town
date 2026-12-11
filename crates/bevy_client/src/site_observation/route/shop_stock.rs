//! Observe a reachable fixture through the same inventory transfers as the player.
use super::{Expedition, Position, Value, json, manhattan};
use crate::gameplay::StockTransfer;
use sandbox_world::stock::{ItemKind, ItemStack};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    at: Position,
    item: ItemKind,
    action: Option<StockTransfer>,
    #[serde(default)]
    shared_pantry: bool,
    item_units: u16,
    carried: u16,
    total: u16,
    browser: Option<bool>,
    overlay: Option<u8>,
    weight_hundredths: Option<u32>,
    customer_carrying: Option<ItemKind>,
    customer_deliveries: Option<u32>,
}

#[derive(Clone, Copy, serde::Serialize)]
pub(super) struct PantryTransfer {
    fixture_before: u16,
    fixture_after: u16,
    total_before: u32,
    total_after: u32,
    carried_before: u16,
    carried_after: u16,
}

fn units(stacks: &[ItemStack], item: ItemKind) -> u16 {
    stacks
        .iter()
        .find(|s| s.item == item)
        .map_or(0, |s| s.quantity)
}

fn total_units(stacks: &[ItemStack]) -> u32 {
    stacks.iter().map(|s| u32::from(s.quantity)).sum()
}

impl Watch {
    pub(super) fn valid_at(self, stand: Position) -> bool {
        self.at.point.in_bounds()
            && self.at.level == stand.level
            && (self.action.is_none() || manhattan(self.at.point, stand.point) <= 1)
            && self.item_units <= self.total
    }

    pub(super) fn sample(
        self,
        expedition: &mut Expedition,
        sent: &mut bool,
        transfer: &mut Option<PantryTransfer>,
    ) -> Option<(bool, Value)> {
        if !*sent && let Some(action) = self.action {
            let fixture = expedition
                .world
                .stock_within_reach()
                .into_iter()
                .find(|b| b.at == self.at)?;
            let carried_before = units(&expedition.world.inventory(), self.item);
            *sent = action.apply(expedition, &fixture, self.item);
            if self.shared_pantry && *sent {
                let bin = expedition
                    .world
                    .stock_within_reach()
                    .into_iter()
                    .find(|b| b.at == self.at)?;
                *transfer = Some(PantryTransfer {
                    fixture_before: units(&fixture.stacks, self.item),
                    fixture_after: units(&bin.stacks, self.item),
                    total_before: total_units(&fixture.stacks),
                    total_after: total_units(&bin.stacks),
                    carried_before,
                    carried_after: units(&expedition.world.inventory(), self.item),
                });
            }
        }
        let world = &expedition.world;
        let bin = world
            .stock_on_floor(self.at.level)
            .into_iter()
            .find(|b| b.at == self.at)
            .or_else(|| {
                (self.at.level == 0)
                    .then(|| world.outdoor_stock(self.at.point))
                    .flatten()
            })?;
        let inventory = world.inventory();
        let item_units = units(&bin.stacks, self.item);
        let carried = units(&inventory, self.item);
        let total = total_units(&bin.stacks);
        let amounts_match = if self.shared_pantry {
            match self.action {
                Some(StockTransfer::Take) => transfer.is_some_and(|v| {
                    v.fixture_before.checked_sub(1) == Some(v.fixture_after)
                        && v.total_before.checked_sub(1) == Some(v.total_after)
                        && v.carried_before.checked_add(1) == Some(v.carried_after)
                        && carried == v.carried_after
                }),
                Some(StockTransfer::Return) => transfer.is_some_and(|v| {
                    v.fixture_before.checked_add(1) == Some(v.fixture_after)
                        && v.total_before.checked_add(1) == Some(v.total_after)
                        && v.carried_before.checked_sub(1) == Some(v.carried_after)
                        && carried == v.carried_after
                }),
                None => item_units == self.item_units,
            }
        } else {
            item_units == self.item_units && total == u32::from(self.total)
        };
        let people = world.inhabitants();
        let customer = people.iter().find(|r| r.occupation == "Pottery customer");
        let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(bin.facing)];
        let browser = people.iter().find(|p| {
            bin.wall_mounted
                && p.activity == sandbox_world::inhabitants::Activity::Browsing
                && p.at.level == bin.at.level
                && p.at.point.x == bin.at.point.x + dx
                && p.at.point.y == bin.at.point.y + dy
                && p.facing == (bin.facing + 2) % 4
        });
        let matched = self
            .customer_carrying
            .is_none_or(|item| customer.is_some_and(|r| r.carrying == Some(item)))
            && self
                .customer_deliveries
                .is_none_or(|count| customer.is_some_and(|r| r.deliveries == count))
            && self
                .browser
                .is_none_or(|expected| browser.is_some() == expected)
            && self
                .overlay
                .is_none_or(|v| bin.wall_shelf_overlay() == Some(v))
            && self
                .weight_hundredths
                .is_none_or(|v| bin.contents_weight_hundredths() == v)
            && (self.action.is_none() || *sent)
            && amounts_match
            && carried == self.carried;
        let mut state = json!({"at":self.at,"item":self.item,"input":*sent,
            "item_units":item_units,"carried":carried,"total":total,
            "stacks":bin.stacks,"inventory":inventory,
            "customer":customer.map(|r| json!({"id":r.id,"at":r.at,"carrying":r.carrying,"deliveries":r.deliveries}))});
        if self.shared_pantry {
            state["transfer"] = json!(transfer);
        }
        if bin.wall_mounted {
            state["browser"] = json!(
                browser.map(|p| json!({"id":p.id,"name":p.name,"at":p.at,"facing":p.facing}))
            );
            state["overlay"] = json!(bin.wall_shelf_overlay());
            state["weight_hundredths"] = json!(bin.contents_weight_hundredths());
            state["weight_capacity"] = json!(bin.weight_capacity());
            state["fixture_copies"] = json!(world.fixture_item_copies(self.at, self.item));
            state["carried_copies"] = json!(world.carried_item_copies(self.item));
        }
        Some((matched, state))
    }
}
