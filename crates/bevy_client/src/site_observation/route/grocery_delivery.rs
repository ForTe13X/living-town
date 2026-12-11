//! Observe the active orchard lot from the street or the receiving room.
use super::{Position, Value, json};
use sandbox_world::{
    Sandbox,
    stock::{GroceryDeliveryPhase, GroceryHandlingPhase},
};
use serde::Deserialize;
use worldgen::Point;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    shop: Point,
    phase: GroceryDeliveryPhase,
    vehicle_waiting: Option<bool>,
    van_cargo: u16,
    unloader_phase: Option<GroceryHandlingPhase>,
    unloader_cargo: Option<u16>,
    receiving: u16,
    received: u32,
}

impl Watch {
    pub(super) fn valid_at(self, player: Position) -> bool {
        self.shop.in_bounds() && player.level == 0
    }

    pub(super) fn sample(self, world: &Sandbox) -> Option<(bool, Value)> {
        let stock = world.compound_grocery_stock(self.shop)?;
        let van = world.compound_grocery_van(self.shop)?;
        let matched = van.phase == self.phase
            && self
                .vehicle_waiting
                .is_none_or(|wait| van.vehicle_waiting == wait)
            && van.cargo == self.van_cargo
            && van.unloader.map(|worker| worker.phase) == self.unloader_phase
            && van.unloader.map(|worker| worker.cargo) == self.unloader_cargo
            && stock.receiving == self.receiving
            && stock.received == self.received;
        Some((
            matched,
            json!({"shop": self.shop, "van": van, "stock": stock}),
        ))
    }
}
