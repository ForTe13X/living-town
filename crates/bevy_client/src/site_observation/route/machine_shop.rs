//! Verify custody at the linked warehouse and machine shop from native play.
use super::{Position, Value, json};
use sandbox_world::{Sandbox, stock::ItemKind};
use serde::Deserialize;
use worldgen::Point;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    shop: Point,
    warehouse_steel: Option<u16>,
    shop_steel: Option<u16>,
    shop_sleeves: Option<u16>,
    warehouse_sleeves: Option<u16>,
    freight_item: Option<ItemKind>,
}

impl Watch {
    pub(super) fn valid_at(self, viewer: Position) -> bool {
        self.shop.in_bounds()
            && viewer.level == 0
            && [
                self.warehouse_steel.is_some(),
                self.shop_steel.is_some(),
                self.shop_sleeves.is_some(),
                self.warehouse_sleeves.is_some(),
                self.freight_item.is_some(),
            ]
            .into_iter()
            .any(|check| check)
    }

    pub(super) fn sample(self, world: &Sandbox) -> Option<(bool, Value)> {
        let stock = world.machine_shop_stock(self.shop)?;
        let observing = world
            .active_building_plan()
            .is_some_and(|plan| plan.id == stock.shop || plan.id == stock.warehouse);
        let matched = observing
            && self
                .warehouse_steel
                .is_none_or(|qty| qty == stock.warehouse_steel)
            && self.shop_steel.is_none_or(|qty| qty == stock.shop_steel)
            && self
                .shop_sleeves
                .is_none_or(|qty| qty == stock.shop_sleeves)
            && self
                .warehouse_sleeves
                .is_none_or(|qty| qty == stock.warehouse_sleeves)
            && self.freight_item.is_none_or(|item| {
                stock
                    .in_transit
                    .as_ref()
                    .is_some_and(|shipment| shipment.item == item)
            });
        Some((matched, json!(stock)))
    }
}
