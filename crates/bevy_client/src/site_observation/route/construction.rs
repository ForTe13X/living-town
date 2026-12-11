//! Record the paired reclamation and precast yards through their signed contacts.

use super::{Expedition, Position, Value, json, player};
use sandbox_world::{
    Sandbox, WORLD_TICK, WorldSource,
    construction::{ConstructionAction, ConstructionCastPhase, ConstructionStatus},
};
use serde::{Deserialize, Serialize};
use worldgen::{
    Point,
    regional::{ConstructionPair, GrainStation},
};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    StartCrush,
    Crushed,
    InTransit,
    Receive,
    StartCast,
    Curing,
    Cured,
    Demould,
}

impl Action {
    fn contact(self, pair: &ConstructionPair) -> Option<(Point, GrainStation)> {
        let source = &pair.reclamation;
        let works = &pair.precast;
        Some(match self {
            Self::StartCrush => (source.id, source.machine),
            Self::Crushed => (source.id, source.output),
            Self::InTransit | Self::Receive => (works.id, works.intake),
            Self::StartCast => (works.id, works.machine),
            Self::Curing | Self::Cured => (works.id, works.curing?),
            Self::Demould => (works.id, works.output),
        })
    }

    fn input(self) -> Option<ConstructionAction> {
        match self {
            Self::StartCrush => Some(ConstructionAction::CrushStarted),
            Self::StartCast => Some(ConstructionAction::CastStarted),
            Self::Demould => Some(ConstructionAction::Demoulded),
            _ => None,
        }
    }

    fn ready(self, status: ConstructionStatus) -> bool {
        match self {
            Self::StartCrush | Self::StartCast => true,
            Self::Crushed => status.crush_batches > 0 && status.crush.is_none(),
            Self::InTransit => status.shipment.is_some() && status.truck.is_some(),
            Self::Receive => status.aggregate_received >= 3 && status.aggregate >= 3,
            Self::Curing => status.cast_phase == Some(ConstructionCastPhase::Curing),
            Self::Cured | Self::Demould => status.cast_phase == Some(ConstructionCastPhase::Ready),
        }
    }

    fn confirms(self, before: ConstructionStatus, after: ConstructionStatus, tick: u64) -> bool {
        match self {
            Self::StartCrush => {
                before.crush.is_none()
                    && before.rubble.checked_sub(4) == Some(after.rubble)
                    && after
                        .crush
                        .is_some_and(|cycle| cycle.started == tick && cycle.due > tick)
                    && after
                        == ConstructionStatus {
                            rubble: after.rubble,
                            crush: after.crush,
                            ..before
                        }
            }
            Self::StartCast => {
                before.cast.is_none()
                    && before.aggregate.checked_sub(3) == Some(after.aggregate)
                    && before.allotments.checked_sub(1) == Some(after.allotments)
                    && after
                        .cast
                        .is_some_and(|cast| cast.started == tick && cast.mixed > tick)
                    && after
                        == ConstructionStatus {
                            aggregate: after.aggregate,
                            allotments: after.allotments,
                            cast: after.cast,
                            cast_phase: Some(ConstructionCastPhase::Mixing),
                            ..before
                        }
            }
            Self::Demould => {
                before.cast_phase == Some(ConstructionCastPhase::Ready)
                    && before.kerbs.checked_add(2) == Some(after.kerbs)
                    && before.cast_batches.checked_add(1) == Some(after.cast_batches)
                    && after
                        == ConstructionStatus {
                            kerbs: after.kerbs,
                            cast_batches: after.cast_batches,
                            cast: None,
                            cast_phase: None,
                            ..before
                        }
            }
            _ => before == after,
        }
    }

    fn timeout(self, pair: &ConstructionPair) -> f32 {
        if matches!(self, Self::InTransit | Self::Receive) {
            let route_cells = pair.reclamation.truck_route.len()
                + pair.haul_route.len()
                + pair.precast.truck_route.len();
            30.0 + route_cells as f32 * WORLD_TICK.as_secs_f32()
        } else {
            24.0
        }
    }
}

fn conserved(pair: &ConstructionPair, status: ConstructionStatus) -> bool {
    let crushed = u32::from(status.crush_batches);
    let cast = u32::from(status.cast_batches) + u32::from(status.cast.is_some());
    let received = u32::from(status.aggregate_received);
    let hauled = status.shipment.map_or(0, |load| u32::from(load.quantity));
    u32::from(status.rubble) + 4 * (crushed + u32::from(status.crush.is_some()))
        == u32::from(pair.reclamation.intake.capacity)
        && u32::from(status.fines) == crushed
        && u32::from(status.graded_aggregate) + received + hauled == 3 * crushed
        && u32::from(status.aggregate) + 3 * cast == received
        && u32::from(status.allotments) + cast == u32::from(pair.precast.auxiliary.capacity)
        && u32::from(status.kerbs) == 2 * u32::from(status.cast_batches)
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    site: Point,
    fixture: Point,
    action: Action,
}

impl Watch {
    fn contact(self, world: &Sandbox, at: Position) -> Option<&ConstructionPair> {
        if at.level != 0 {
            return None;
        }
        let WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        let pair = region.construction_pair(self.site)?;
        let (yard, station) = self.action.contact(pair)?;
        (yard == self.site && station.stand == at.point && station.point == self.fixture)
            .then_some(pair)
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
        let pair = self
            .contact(world, here)
            .ok_or_else(|| format!("player is outside the signed construction contact {here:?}"))?;
        let before = world
            .construction_status(self.site)
            .ok_or("missing paired yard status")?;
        if elapsed > self.action.timeout(pair) {
            return Err(format!("construction checkpoint timed out for {self:?}"));
        }
        if matches!(self.action, Action::Curing)
            && before.cast_phase == Some(ConstructionCastPhase::Ready)
        {
            return Err("the player reached the curing contact after the cast was ready".into());
        }
        if expedition.step_cooldown > 0.0 || !self.action.ready(before) {
            return Ok(None);
        }

        let inventory = world.inventory();
        let input = if let Some(expected) = self.action.input() {
            let actual = crate::construction::interact(expedition);
            if actual != Some(expected) {
                return Err(format!(
                    "construction input {actual:?} did not match {expected:?}"
                ));
            }
            actual
        } else {
            None
        };
        let world = &expedition.world;
        let pair = self
            .contact(world, here)
            .ok_or("signed contact disappeared")?;
        let after = world
            .construction_status(self.site)
            .ok_or("paired yard status disappeared")?;
        let tick = world.inhabitant_tick();
        if !conserved(pair, after)
            || !self.action.confirms(before, after, tick)
            || player(world) != here
            || world.inventory() != inventory
        {
            return Err(format!(
                "material custody did not match construction checkpoint {self:?}"
            ));
        }
        let bytes = world.to_json().map_err(|err| err.to_string())?;
        let restored = world.restore_json(&bytes).map_err(|err| err.to_string())?;
        if restored.to_json().map_err(|err| err.to_string())? != bytes
            || restored.construction_status(self.site) != Some(after)
            || restored.inhabitant_tick() != tick
            || player(&restored) != here
        {
            return Err(format!(
                "construction checkpoint changed on exact restore for {self:?}"
            ));
        }
        Ok(Some(json!({
            "site": self.site, "fixture": self.fixture, "action": self.action, "input": input,
            "before": before, "status": after, "tick": tick, "round_trip_exact": true,
        })))
    }
}
