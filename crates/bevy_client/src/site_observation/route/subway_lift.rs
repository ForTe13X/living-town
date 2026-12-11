//! Drive the station's signed lift controls through the normal client actions.
use super::{Expedition, Position, Value, json, player};
use sandbox_world::{
    Sandbox, WorldSource,
    subway_lift::{LiftAction, LiftPhase},
};
use serde::Deserialize;
use worldgen::Point;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Call,
    Board,
    Select,
    Exit,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    station: Point,
    action: Action,
    destination: Option<i8>,
    after: Position,
    minimum_progress: Option<f32>,
}

impl Watch {
    pub(super) fn valid_at(self, world: &Sandbox, at: Position) -> bool {
        let WorldSource::Region(region) = world.worldgen() else {
            return false;
        };
        let Some(station) = region.subway_station(self.station) else {
            return false;
        };
        let Some(from) = station.lift.stop(at.level) else {
            return false;
        };
        let Some(to) = station.lift.stop(self.after.level) else {
            return false;
        };
        if matches!(self.action, Action::Select) {
            at == from.cab
                && self.after == from.cab
                && self
                    .destination
                    .is_some_and(|level| level != at.level && station.lift.stop(level).is_some())
                && self
                    .minimum_progress
                    .is_some_and(|amount| (0.0..1.0).contains(&amount))
        } else {
            self.destination.is_none()
                && self.minimum_progress.is_none()
                && match self.action {
                    Action::Call => at == from.landing && self.after == at,
                    Action::Board => at == from.landing && self.after == from.cab,
                    Action::Exit => {
                        self.after == to.landing
                            && (at == to.cab
                                || (at == from.cab
                                    && at == player(world)
                                    && world.subway_lift_rider() == Some(self.station)))
                    }
                    Action::Select => false,
                }
        }
    }

    pub(super) fn follows(self, world: &Sandbox, sent: bool) -> bool {
        sent || world.subway_lift_rider() == Some(self.station)
    }

    pub(super) fn observe(
        self,
        expedition: &mut Expedition,
        since: f32,
        sent: &mut bool,
    ) -> Result<Option<Value>, String> {
        let world = &expedition.world;
        let status = world
            .subway_lift_status(self.station)
            .ok_or("no fitted station lift")?;
        if since > 45. {
            return Err(format!(
                "station lift timed out for {self:?}, status {status:?}"
            ));
        }
        if !*sent {
            if expedition.step_cooldown > 0.0
                || matches!(self.action, Action::Board | Action::Exit)
                    && (status.phase != LiftPhase::Open || status.floor != self.after.level)
            {
                return Ok(None);
            }
            let action = match self.action {
                Action::Call => LiftAction::Call,
                Action::Board => LiftAction::Board,
                Action::Select => {
                    LiftAction::Select(self.destination.ok_or("lift destination missing")?)
                }
                Action::Exit => LiftAction::Exit,
            };
            if !crate::subway::operate(expedition, action) {
                return Err(format!(
                    "lift input {action:?} was rejected at {:?}",
                    self.station
                ));
            }
            *sent = true;
            return Ok(None);
        }
        let riding = matches!(self.action, Action::Board | Action::Select);
        let phase = if matches!(self.action, Action::Select) {
            LiftPhase::Moving
        } else {
            LiftPhase::Open
        };
        if status.phase != phase
            || status.riding != riding
            || player(world) != self.after
            || self
                .minimum_progress
                .is_some_and(|minimum| status.progress < minimum)
        {
            return Ok(None);
        }
        let raw = world.to_json().map_err(|error| error.to_string())?;
        let restored = world
            .restore_json(&raw)
            .map_err(|error| error.to_string())?;
        if restored.to_json().map_err(|error| error.to_string())? != raw
            || restored.subway_lift_status(self.station) != Some(status.clone())
            || restored.active_subway_station().map(|station| station.id) != Some(self.station)
        {
            return Err(format!(
                "station lift checkpoint failed exact restore for {self:?}"
            ));
        }
        Ok(Some(json!({
            "station":self.station,"at":self.after,"action":format!("{:?}",self.action),
            "phase":format!("{phase:?}"),"floor":status.floor,"destination":status.destination,
            "riding":status.riding,"progress":status.progress,"elevation_metres":status.elevation_metres,
            "round_trip_exact":true,
        })))
    }
}
