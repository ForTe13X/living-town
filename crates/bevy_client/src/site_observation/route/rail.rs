//! Observe a scheduled rail ride through the ordinary boarding control.
use super::{Expedition, Itinerary, Position, Value, json, player};
use sandbox_world::{Sandbox, TrainAction, WorldSource};
use serde::{Deserialize, Serialize};
use worldgen::{Point, regional::SubwayRailLine};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Stage {
    Board,
    Moving,
    Alight,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    line: Point,
    index: usize,
    stage: Stage,
}

impl Watch {
    fn line(self, world: &Sandbox) -> Option<&SubwayRailLine> {
        let WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        region.subway_rail_line(self.line)
    }

    fn boarding(self, world: &Sandbox) -> Option<Position> {
        self.line(world)?
            .stops
            .get(self.index)
            .map(|stop| stop.boarding)
    }

    pub(super) fn valid_at(self, world: &Sandbox, at: Position) -> bool {
        self.boarding(world).is_some_and(|boarding| {
            at == boarding
                || (matches!(self.stage, Stage::Moving)
                    && at.level == boarding.level
                    && at == player(world)
                    && world.riding_train() == Some(self.line))
        })
    }

    pub(super) fn follows(self, world: &Sandbox, sent: bool) -> bool {
        sent || (!matches!(self.stage, Stage::Board) && world.riding_train() == Some(self.line))
    }

    pub(super) fn observe(
        self,
        visit: &mut Itinerary,
        expedition: &mut Expedition,
        seconds: f32,
    ) -> Result<Option<Value>, String> {
        let world = &expedition.world;
        let pose = world
            .train_pose(self.line)
            .ok_or("fitted train line disappeared")?;
        if seconds > 150. {
            return Err(format!(
                "rail checkpoint timed out for {self:?}, pose {pose:?}"
            ));
        }
        let aboard = world.riding_train() == Some(self.line);
        let line = self.line(world).ok_or("fitted train stop disappeared")?;
        let boarding = line.stops[self.index].boarding;
        let action = match self.stage {
            Stage::Board if !visit.action_sent => {
                if world.nearby_train() != Some((self.line, self.index)) {
                    return Err(format!(
                        "player missed the signed train contact {boarding:?}"
                    ));
                }
                if pose.berth != Some(self.index) || expedition.step_cooldown > 0. {
                    return Ok(None);
                }
                Some(TrainAction::Boarded)
            }
            Stage::Board => {
                if !aboard || world.train_boarded_stop() != Some(self.index) {
                    return Err("boarding did not retain the signed train and origin".into());
                }
                if pose.door_stop != Some(self.index) {
                    return Err("train left the signed berth during the boarding checkpoint".into());
                }
                None
            }
            Stage::Moving => {
                if !aboard {
                    return Err("player missed the signed train boarding".into());
                }
                if pose.door_stop.is_some() || pose.motion_sign == 0 || pose.next_stop != self.index
                {
                    visit.watch_tick = None;
                    return Ok(None);
                }
                if visit.next > 0 {
                    let origin = line.stops[1 - self.index].lane_index;
                    let destination = line.stops[self.index].lane_index;
                    let start = line.lane[origin];
                    let travelled =
                        start.x.abs_diff(pose.anchor.x) + start.y.abs_diff(pose.anchor.y);
                    if (travelled as usize) < origin.abs_diff(destination) / 2 {
                        return Ok(None);
                    }
                }
                None
            }
            Stage::Alight if !visit.action_sent => {
                if !aboard {
                    return Err("player left the signed train before arrival".into());
                }
                if world.train_exit_stop() != Some(self.index)
                    || !world.can_alight_train()
                    || expedition.step_cooldown > 0.
                {
                    return Ok(None);
                }
                Some(TrainAction::Alighted)
            }
            Stage::Alight => {
                if world.riding_train().is_some() || player(world) != boarding {
                    return Err(format!("train did not release the player to {boarding:?}"));
                }
                if pose.door_stop != Some(self.index) {
                    return Err(
                        "train left the signed berth during the alighting checkpoint".into(),
                    );
                }
                None
            }
        };
        if let Some(expected) = action {
            let input = crate::rail::interact(expedition);
            if input != Some(expected) {
                return Err(format!("train input {input:?} rejected for {self:?}"));
            }
            visit.action_sent = true;
            return Ok(None);
        }

        let state = world.to_json().map_err(|error| error.to_string())?;
        let restored = world
            .restore_json(&state)
            .map_err(|error| error.to_string())?;
        if restored.to_json().map_err(|error| error.to_string())? != state
            || restored.riding_train() != world.riding_train()
            || restored.train_boarded_stop() != world.train_boarded_stop()
            || player(&restored) != player(world)
            || restored.train_pose(self.line) != Some(pose)
        {
            return Err(format!("rail checkpoint failed exact restore for {self:?}"));
        }
        Ok(Some(json!({
            "line": self.line, "stop": self.index, "stage": self.stage,
            "aboard": aboard, "boarded_at": world.train_boarded_stop(), "anchor": pose.anchor,
            "position": pose.position, "forward": pose.forward, "elevation_metres": pose.elevation_metres,
            "passengers": pose.passengers, "capacity": pose.capacity, "berth": pose.berth,
            "next_stop": pose.next_stop, "ticks_until_stop": pose.ticks_until_stop,
            "door_stop": pose.door_stop, "door_fraction": pose.door_fraction,
            "motion_sign": pose.motion_sign, "round_trip_exact": true,
        })))
    }
}
