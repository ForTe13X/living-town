//! Observe oilseed stock at the fitted press and the meal intake it supplies.

use super::{Expedition, Position, Value, json, player};
use sandbox_world::{
    Sandbox, WORLD_TICK, WorldSource,
    oilseed::{OilseedAction, OilseedStatus},
    stock::{FeedMillStock, ItemKind},
};
use serde::{Deserialize, Serialize};
use worldgen::{Point, regional::OilseedPress};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Start,
    Outputs,
    CollectOil,
    MealReceipt,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    site: Point,
    fixture: Point,
    action: Action,
}

#[derive(Clone, Copy, PartialEq)]
struct Checkpoint {
    status: OilseedStatus,
    mill: FeedMillStock,
    inventory_oil: u16,
    at: Position,
    tick: u64,
}

impl Checkpoint {
    fn read(world: &Sandbox, site: Point) -> Option<Self> {
        let status = world.oilseed_status(site)?;
        Some(Self {
            status,
            mill: world.feed_mill_stock(status.mill)?,
            inventory_oil: world
                .inventory()
                .into_iter()
                .find(|stack| stack.item == ItemKind::CrudeSoyOil)
                .map_or(0, |stack| stack.quantity),
            at: player(world),
            tick: world.inhabitant_tick(),
        })
    }

    fn meal_received(self) -> Option<u16> {
        let in_transit = self.status.delivery.map_or(0, |load| load.quantity);
        self.status.meal_dispatched.checked_sub(in_transit)
    }
}

impl Action {
    fn expected_input(self) -> Option<OilseedAction> {
        match self {
            Self::Start => Some(OilseedAction::Started),
            Self::CollectOil => Some(OilseedAction::OilCollected),
            Self::Outputs | Self::MealReceipt => None,
        }
    }

    fn ready(self, before: Checkpoint) -> bool {
        match self {
            Self::Start => true,
            Self::Outputs => before.status.batch.is_none() && before.status.batches_completed > 0,
            Self::CollectOil => before.status.oil > 0 || before.status.batch.is_none(),
            Self::MealReceipt => before.meal_received().is_some_and(|units| units > 0),
        }
    }

    fn confirms(self, before: Checkpoint, after: Checkpoint) -> bool {
        let status = after.status;
        if after.mill.external_meal_remaining != 0
            || 3 * u32::from(status.batches_completed)
                != u32::from(status.meal) + u32::from(status.meal_dispatched)
            || status.batches_completed.checked_sub(status.oil_collected) != Some(status.oil)
        {
            return false;
        }
        match self {
            Self::Start => {
                before.status.batch.is_none()
                    && before.status.raw.checked_sub(4) == Some(status.raw)
                    && status
                        .batch
                        .is_some_and(|batch| batch.started == after.tick && batch.due > after.tick)
                    && after
                        == (Checkpoint {
                            status: OilseedStatus {
                                raw: status.raw,
                                batch: status.batch,
                                ..before.status
                            },
                            ..before
                        })
            }
            Self::Outputs => status.oil > 0,
            Self::CollectOil => {
                before.status.oil.checked_sub(1) == Some(status.oil)
                    && before.status.oil_collected.checked_add(1) == Some(status.oil_collected)
                    && before.inventory_oil.checked_add(1) == Some(after.inventory_oil)
                    && after
                        == (Checkpoint {
                            status: OilseedStatus {
                                oil: status.oil,
                                oil_collected: status.oil_collected,
                                ..before.status
                            },
                            inventory_oil: after.inventory_oil,
                            ..before
                        })
            }
            Self::MealReceipt => {
                after.mill.meal > 0 || after.mill.batch.is_some() || after.mill.finished_total > 0
            }
        }
    }
}

impl Watch {
    fn contact(self, world: &Sandbox, at: Position) -> Option<&OilseedPress> {
        if at.level != 0 {
            return None;
        }
        let WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        let fit = region.oilseed_press(self.site)?;
        let station = match self.action {
            Action::Start | Action::Outputs => fit.press,
            Action::CollectOil => fit.oil,
            Action::MealReceipt => region.feed_mill(fit.mill)?.meal,
        };
        (station.stand == at.point && station.point == self.fixture).then_some(fit)
    }

    pub(super) fn valid_at(self, world: &Sandbox, at: Position) -> bool {
        self.contact(world, at).is_some()
    }

    pub(super) fn observe(
        self,
        expedition: &mut Expedition,
        elapsed: f32,
    ) -> Result<Option<Value>, String> {
        let world = &expedition.world;
        let before = Checkpoint::read(world, self.site).ok_or("missing oilseed or mill stock")?;
        let fit = self.contact(world, before.at).ok_or_else(|| {
            format!(
                "player is outside the signed oilseed contact {:?}",
                before.at
            )
        })?;
        let timeout = match self.action {
            Action::MealReceipt => {
                let route_cells = fit.delivery_route.len() + fit.truck_route.len();
                60.0 + route_cells as f32 * WORLD_TICK.as_secs_f32()
            }
            _ => 18.0,
        };
        if elapsed > timeout {
            return Err(format!("oilseed checkpoint timed out for {self:?}"));
        }
        if expedition.step_cooldown > 0.0 || !self.action.ready(before) {
            return Ok(None);
        }

        let input = match self.action.expected_input() {
            Some(expected) => {
                let actual = crate::oilseed::interact(expedition);
                if actual != Some(expected) {
                    return Err(format!(
                        "oilseed input {actual:?} did not match {expected:?}"
                    ));
                }
                actual
            }
            None => None,
        };
        let world = &expedition.world;
        let after = Checkpoint::read(world, self.site).ok_or("oilseed stock disappeared")?;
        if !self.action.confirms(before, after) {
            return Err(format!(
                "stock custody did not match oilseed checkpoint {self:?}"
            ));
        }
        let meal_received = after.meal_received().ok_or("unaccounted meal delivery")?;
        let bytes = world.to_json().map_err(|err| err.to_string())?;
        let restored = world.restore_json(&bytes).map_err(|err| err.to_string())?;
        if restored.to_json().map_err(|err| err.to_string())? != bytes
            || Checkpoint::read(&restored, self.site) != Some(after)
        {
            return Err(format!(
                "oilseed checkpoint changed on exact restore for {self:?}"
            ));
        }
        Ok(Some(json!({
            "site": self.site, "fixture": self.fixture, "action": self.action,
            "input": input, "before": before.status, "status": after.status,
            "inventory_oil": after.inventory_oil, "mill_status": after.mill,
            "meal_received": meal_received, "tick": after.tick, "round_trip_exact": true,
        })))
    }
}
