//! Observe sheet conversion and packing with cartons and jars from real stock.

use super::{Expedition, Position, Value, json, player};
use sandbox_world::{
    Sandbox, WORLD_TICK, WorldSource,
    corrugated::{CorrugatedAction, CorrugatedStatus},
    stock::ItemKind,
};
use serde::{Deserialize, Serialize};
use worldgen::{
    Point,
    regional::{CorrugatedLink, GrainStation},
};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Start,
    Converted,
    InTransit,
    Received,
    PickUp,
    Packed,
}

#[derive(Clone, Copy, PartialEq)]
struct Checkpoint {
    status: CorrugatedStatus,
    carried: Option<Point>,
    preserves: Option<u16>,
    at: Position,
    tick: u64,
}

impl Checkpoint {
    fn read(world: &Sandbox, link: &CorrugatedLink) -> Option<Self> {
        let status = world.corrugated_status(link.converter)?;
        let preserves = (world.active_building_plan().map(|plan| plan.id) == Some(link.factory))
            .then(|| {
                world
                    .stock_on_floor(0)
                    .into_iter()
                    .find(|bin| bin.at.point == link.preserves)
            })
            .flatten()
            .map(|bin| {
                bin.stacks
                    .into_iter()
                    .find(|stack| stack.item == ItemKind::Preserves)
                    .map_or(0, |stack| stack.quantity)
            });
        Some(Self {
            status,
            carried: world.carried_corrugated_case(),
            preserves,
            at: player(world),
            tick: world.inhabitant_tick(),
        })
    }

    fn conserves(self, link: &CorrugatedLink) -> bool {
        let stock = self.status;
        let batches = u32::from(stock.converted_batches);
        let transit = stock.shipment.map_or(0, |load| u32::from(load.quantity));
        u32::from(stock.sheets) + 4 * (batches + u32::from(stock.cycle.is_some()))
            == u32::from(link.intake.capacity)
            && u32::from(stock.trim) == batches
            && u32::from(stock.flat_cases) + u32::from(stock.received_cases) + transit
                == 3 * batches
            && u32::from(stock.available_cases)
                + u32::from(stock.hand_case)
                + u32::from(stock.packed_cases)
                == u32::from(stock.received_cases)
            && stock.consumed_preserves == 2 * u32::from(stock.packed_cases)
            && stock.hand_case == (self.carried == Some(link.converter))
            && stock
                .truck
                .is_none_or(|truck| link.truck_route.contains(&truck))
    }
}

impl Action {
    fn station(self, link: &CorrugatedLink) -> GrainStation {
        match self {
            Self::Start => link.line,
            Self::Converted => link.dispatch,
            Self::InTransit | Self::Received | Self::PickUp => link.receiver,
            Self::Packed => link.packing,
        }
    }

    fn input(self) -> Option<CorrugatedAction> {
        match self {
            Self::Start => Some(CorrugatedAction::Started),
            Self::PickUp => Some(CorrugatedAction::PickedUp),
            Self::Packed => Some(CorrugatedAction::Packed),
            _ => None,
        }
    }

    fn ready(self, before: Checkpoint) -> bool {
        let status = before.status;
        match self {
            Self::Start => true,
            Self::Converted => status.converted_batches > 0 && status.cycle.is_none(),
            Self::InTransit => status.shipment.is_some() && status.truck.is_some(),
            Self::Received | Self::PickUp => status.available_cases > 0,
            Self::Packed => before.preserves.is_some_and(|jars| jars >= 2),
        }
    }

    fn confirms(self, before: Checkpoint, after: Checkpoint) -> bool {
        let status = after.status;
        match self {
            Self::Start => {
                before.status.cycle.is_none()
                    && before.status.sheets.checked_sub(4) == Some(status.sheets)
                    && status
                        .cycle
                        .is_some_and(|cycle| cycle.started == after.tick && cycle.due > after.tick)
                    && after
                        == Checkpoint {
                            status: CorrugatedStatus {
                                sheets: status.sheets,
                                cycle: status.cycle,
                                ..before.status
                            },
                            ..before
                        }
            }
            Self::PickUp => {
                before.carried.is_none()
                    && before.status.available_cases.checked_sub(1) == Some(status.available_cases)
                    && after
                        == Checkpoint {
                            status: CorrugatedStatus {
                                available_cases: status.available_cases,
                                hand_case: true,
                                ..before.status
                            },
                            carried: Some(status.converter),
                            ..before
                        }
            }
            Self::Packed => {
                before.carried == Some(status.converter)
                    && before.preserves.and_then(|jars| jars.checked_sub(2)) == after.preserves
                    && before.status.packed_cases.checked_add(1) == Some(status.packed_cases)
                    && before.status.consumed_preserves.checked_add(2)
                        == Some(status.consumed_preserves)
                    && after
                        == Checkpoint {
                            status: CorrugatedStatus {
                                hand_case: false,
                                packed_cases: status.packed_cases,
                                consumed_preserves: status.consumed_preserves,
                                ..before.status
                            },
                            carried: None,
                            preserves: after.preserves,
                            ..before
                        }
            }
            _ => before == after,
        }
    }

    fn timeout(self, world: &Sandbox, link: &CorrugatedLink) -> f32 {
        let tick = WORLD_TICK.as_secs_f32();
        match self {
            Self::InTransit | Self::Received | Self::PickUp => {
                30.0 + link.truck_route.len() as f32 * tick
            }
            Self::Packed => {
                let fruit_lead = world
                    .produce_in_transit()
                    .iter()
                    .chain(world.produce_received())
                    .filter(|load| load.factory == link.factory)
                    .map(|load| load.due.saturating_sub(load.departed))
                    .max()
                    .unwrap_or(0);
                120.0 + fruit_lead as f32 * tick
            }
            Self::Start | Self::Converted => 24.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    site: Point,
    fixture: Point,
    action: Action,
}

impl Watch {
    fn contact(self, world: &Sandbox, at: Position) -> Option<&CorrugatedLink> {
        if at.level != 0 {
            return None;
        }
        let WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        let link = region.corrugated_link(self.site)?;
        let station = self.action.station(link);
        (link.converter == self.site && station.point == self.fixture && station.stand == at.point)
            .then_some(link)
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
        let here = player(world);
        let link = self
            .contact(world, here)
            .ok_or_else(|| format!("player is outside the signed corrugated contact {here:?}"))?;
        let before = Checkpoint::read(world, link).ok_or("missing linked carton stock")?;
        if elapsed > self.action.timeout(world, link) {
            return Err(format!("corrugated checkpoint timed out for {self:?}"));
        }
        if expedition.step_cooldown > 0.0 || !self.action.ready(before) {
            return Ok(None);
        }
        let input = if let Some(expected) = self.action.input() {
            let actual = crate::corrugated::interact(expedition);
            if actual != Some(expected) {
                return Err(format!(
                    "corrugated input {actual:?} did not match {expected:?}"
                ));
            }
            actual
        } else {
            None
        };

        let world = &expedition.world;
        let link = self
            .contact(world, here)
            .ok_or("signed corrugated contact disappeared")?;
        let after = Checkpoint::read(world, link).ok_or("linked carton stock disappeared")?;
        if !after.conserves(link) || !self.action.confirms(before, after) {
            return Err(format!(
                "carton or preserves custody did not match {self:?}"
            ));
        }
        let bytes = world.to_json().map_err(|err| err.to_string())?;
        let restored = world.restore_json(&bytes).map_err(|err| err.to_string())?;
        if restored.to_json().map_err(|err| err.to_string())? != bytes
            || Checkpoint::read(&restored, link) != Some(after)
        {
            return Err(format!(
                "corrugated checkpoint changed on exact restore for {self:?}"
            ));
        }
        Ok(Some(json!({
            "site": self.site, "fixture": self.fixture, "action": self.action, "input": input,
            "before": before.status, "status": after.status, "carried": after.carried,
            "preserves_before": before.preserves, "preserves_on_rack": after.preserves,
            "tick": after.tick, "round_trip_exact": true,
        })))
    }
}
