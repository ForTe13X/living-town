//! Observe actual case custody and the signed grocery receiving sequence.
use super::{Expedition, Position, Value, json, manhattan, player};
use sandbox_world::{
    Sandbox, WorldSource,
    preserves_market::{
        PreservesMarketAction as Input, PreservesMarketHeld as Held, PreservesMarketPhase as Phase,
        PreservesMarketStatus as Status,
    },
};
use serde::{Deserialize, Serialize};
use worldgen::{Point, regional::PreservesMarket};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Dispatch,
    Reversing,
    Unloading,
    Received,
    PickUp,
    Unpack,
    Stock,
}

impl Action {
    fn input(self) -> Option<Input> {
        match self {
            Self::Dispatch => Some(Input::Dispatched),
            Self::PickUp => Some(Input::PickedUp),
            Self::Unpack => Some(Input::Unpacked),
            Self::Stock => Some(Input::Stocked),
            Self::Reversing | Self::Unloading | Self::Received => None,
        }
    }

    fn ready(self, stock: Status, eye: Point) -> bool {
        match self {
            Self::Dispatch => stock.on_pallet > 0 && stock.carrier.is_none(),
            Self::Reversing => stock.carrier.is_some_and(|carrier| {
                carrier.phase == Phase::Reversing && manhattan(eye, carrier.at.point) <= 12
            }),
            Self::Unloading => stock.carrier.is_some_and(|carrier| {
                carrier.phase == Phase::Unloading
                    && carrier.unloader.is_some_and(|worker| worker.cargo == 1)
            }),
            Self::Received => stock.sealed_receiver > 0 && stock.outbound_cases == 0,
            Self::PickUp => stock.sealed_receiver > 0 && stock.held.is_none(),
            Self::Unpack => stock.held == Some(Held::SealedCase),
            Self::Stock => stock.held == Some(Held::JarTray),
        }
    }

    fn confirms(self, before: Status, after: Status) -> bool {
        match self {
            Self::Dispatch => {
                before.on_pallet.checked_sub(1) == Some(after.on_pallet)
                    && after.outbound_cases == 1
                    && after
                        .carrier
                        .is_some_and(|carrier| carrier.phase == Phase::Outbound)
                    && after
                        == Status {
                            carrier: after.carrier,
                            on_pallet: after.on_pallet,
                            outbound_cases: 1,
                            ..before
                        }
            }
            Self::PickUp => {
                before.sealed_receiver.checked_sub(1) == Some(after.sealed_receiver)
                    && after
                        == Status {
                            sealed_receiver: after.sealed_receiver,
                            held: Some(Held::SealedCase),
                            ..before
                        }
            }
            Self::Unpack => {
                before.opened_cases.checked_add(1) == Some(after.opened_cases)
                    && after
                        == Status {
                            opened_cases: after.opened_cases,
                            held: Some(Held::JarTray),
                            ..before
                        }
            }
            Self::Stock => {
                before.stocked_cases.checked_add(1) == Some(after.stocked_cases)
                    && before.shelf_jars.checked_add(2) == Some(after.shelf_jars)
                    && after
                        == Status {
                            stocked_cases: after.stocked_cases,
                            shelf_jars: after.shelf_jars,
                            held: None,
                            ..before
                        }
            }
            Self::Reversing | Self::Unloading | Self::Received => before == after,
        }
    }
}

fn conserves(stock: Status) -> bool {
    u32::from(stock.packed_cases)
        == u32::from(stock.on_pallet)
            + u32::from(stock.outbound_cases)
            + u32::from(stock.received_cases)
        && u32::from(stock.received_cases)
            == u32::from(stock.sealed_receiver)
                + u32::from(stock.stocked_cases)
                + u32::from(stock.held.is_some())
        && u32::from(stock.opened_cases)
            == u32::from(stock.stocked_cases) + u32::from(stock.held == Some(Held::JarTray))
        && stock.shelf_jars <= PreservesMarket::SHELF_CAPACITY
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    site: Point,
    action: Action,
}

impl Watch {
    fn contact(self, world: &Sandbox, at: Position) -> Option<&PreservesMarket> {
        if at.level != 0 {
            return None;
        }
        let WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        let site = region.preserves_market(self.site)?;
        let point = at.point;
        let fits = match self.action {
            Action::Dispatch => point == site.dispatch,
            Action::PickUp | Action::Unpack => point == site.receiver.stand,
            Action::Stock => point == site.sales.stand,
            Action::Reversing | Action::Unloading | Action::Received => {
                manhattan(point, site.delivery.unload_stand) <= 14
                    && region.building_id_at(point).is_none()
                    && !site.delivery.bay_cells.contains(&point)
                    && !site.delivery.crossing.contains(&point)
                    && !site.receiving.contains(&point)
            }
        };
        (site.converter == self.site && fits).then_some(site)
    }

    pub(super) fn valid_at(self, world: &Sandbox, at: Position) -> bool {
        self.contact(world, at).is_some()
    }

    pub(super) fn observe(
        self,
        exp: &mut Expedition,
        elapsed: f32,
    ) -> Result<Option<Value>, String> {
        let here = player(&exp.world);
        let site = self
            .contact(&exp.world, here)
            .ok_or_else(|| format!("player is outside the preserves contact {here:?}"))?;
        let before = exp
            .world
            .preserves_market_status(self.site)
            .ok_or("missing preserves stock")?;
        if elapsed > 110. {
            return Err(format!(
                "preserves checkpoint timed out for {self:?}: {before:?}"
            ));
        }
        if exp.step_cooldown > 0. || !self.action.ready(before, here.point) {
            return Ok(None);
        }
        let fixture = match self.action {
            Action::Dispatch => site.dispatch,
            Action::PickUp | Action::Unpack => site.receiver.point,
            Action::Stock => site.sales.point,
            _ => site.delivery.unload_stand,
        };
        let input = if let Some(expected) = self.action.input() {
            let actual = crate::preserves_market::interact(exp);
            if actual != Some(expected) {
                return Err(format!(
                    "preserves input was {actual:?}, expected {expected:?}"
                ));
            }
            actual
        } else {
            None
        };
        let world = &exp.world;
        let after = world
            .preserves_market_status(self.site)
            .ok_or("preserves stock disappeared")?;
        if !conserves(after) || !self.action.confirms(before, after) {
            return Err(format!(
                "preserves custody failed for {self:?}: {before:?} -> {after:?}"
            ));
        }
        let bytes = world.to_json().map_err(|err| err.to_string())?;
        let restored = world.restore_json(&bytes).map_err(|err| err.to_string())?;
        if restored.to_json().map_err(|err| err.to_string())? != bytes
            || restored.preserves_market_status(self.site) != Some(after)
        {
            return Err(format!(
                "preserves checkpoint changed on exact restore for {self:?}"
            ));
        }
        Ok(Some(json!({
            "site": self.site, "fixture": fixture, "action": self.action, "input": input,
            "before": before, "status": after, "held": world.carried_preserves_market(),
            "tick": world.inhabitant_tick(), "round_trip_exact": true,
        })))
    }
}
