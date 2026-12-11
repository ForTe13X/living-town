//! Observe a scheduled trip through the same transit control used in play.
use super::{Expedition, Position, Value, json};
use sandbox_world::{BusAction, Sandbox, WorldSource};
use serde::Deserialize;
use worldgen::{Point, regional::BusLoop};

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Stage {
    Board,
    Moving,
    Alight,
    Yield,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    line: Point,
    index: usize,
    stage: Stage,
}

impl Watch {
    pub(super) fn valid_at(self, world: &Sandbox, at: Position) -> bool {
        if matches!(self.stage, Stage::Yield) {
            let WorldSource::Region(region) = world.worldgen() else {
                return false;
            };
            return at.level == 0
                && self.index < 2
                && line(world, self.line).is_some_and(|line| {
                    region.civic_crossing_at(at.point).is_some_and(|fit| {
                        line.stops
                            .iter()
                            .any(|stop| stop.boarding == fit.bus_boarding)
                            && fit.crossing.road_cells().any(|cell| cell == at.point)
                    })
                });
        }
        at.level == 0
            && self.line.in_bounds()
            && line(world, self.line).is_some_and(|line| {
                line.stops
                    .get(self.index)
                    .is_some_and(|stop| stop.boarding == at.point)
                    || (matches!(self.stage, Stage::Moving)
                        && at.point == world.player()
                        && world.riding_bus() == Some(self.line)
                        && world
                            .bus_pose(self.line)
                            .is_some_and(|pose| pose.next_stop == self.index))
            })
    }

    pub(super) fn follows(self, world: &Sandbox) -> bool {
        matches!(self.stage, Stage::Moving | Stage::Alight) && world.riding_bus() == Some(self.line)
    }

    pub(super) fn observe(
        self,
        expedition: &mut Expedition,
        seconds: f32,
    ) -> Result<Option<Value>, String> {
        if seconds > 150. {
            return Err(format!("shuttle checkpoint timed out for {self:?}"));
        }
        let Some(pose) = expedition.world.bus_pose(self.line) else {
            return Err(format!("shuttle line {:?} disappeared", self.line));
        };
        let action = match self.stage {
            Stage::Board => {
                if pose.berth != Some(self.index) || expedition.step_cooldown > 0. {
                    return Ok(None);
                }
                Some(BusAction::Boarded)
            }
            Stage::Moving => {
                if expedition.world.riding_bus() != Some(self.line) {
                    return Err("player missed the signed shuttle boarding".into());
                }
                if pose.door_stop.is_some()
                    || pose.next_stop != self.index
                    || pose.yielding
                    || seconds < 1.
                {
                    return Ok(None);
                }
                None
            }
            Stage::Alight => {
                if expedition.world.riding_bus() != Some(self.line) {
                    return Err("player left the signed shuttle before arrival".into());
                }
                if pose.berth != Some(self.index) || !expedition.world.can_alight_bus() {
                    return Ok(None);
                }
                Some(BusAction::Alighted)
            }
            Stage::Yield => {
                if !pose.yielding || pose.next_stop != self.index || expedition.step_cooldown > 0. {
                    return Ok(None);
                }
                None
            }
        };
        if let Some(expected) = action {
            let input = crate::transit::interact(expedition);
            if input != Some(expected) {
                return Err(format!("shuttle input {input:?} rejected for {self:?}"));
            }
        }
        let world = &expedition.world;
        let state = world.to_json().map_err(|error| error.to_string())?;
        let restored = world
            .restore_json(&state)
            .map_err(|error| error.to_string())?;
        if restored.to_json().map_err(|error| error.to_string())? != state
            || restored.riding_bus() != world.riding_bus()
            || restored.bus_pose(self.line) != world.bus_pose(self.line)
        {
            return Err(format!(
                "shuttle checkpoint failed exact restore for {self:?}"
            ));
        }
        let pose = world
            .bus_pose(self.line)
            .ok_or("shuttle disappeared after input")?;
        let commuter = world.bus_commuter(self.line).map(|passenger| {
            json!({
                "id": passenger.id,
                "home": passenger.home,
                "activity": format!("{:?}", passenger.activity),
                "position": passenger.position,
            })
        });
        let mut receipt = json!({
            "line": self.line, "stop": self.index, "stage": format!("{:?}", self.stage),
            "aboard": world.riding_bus().is_some(), "anchor": pose.anchor,
            "position": pose.position, "passengers": pose.passengers, "capacity": pose.capacity,
            "berth": pose.berth, "next_stop": pose.next_stop, "commuter": commuter,
            "round_trip_exact": true,
        });
        if matches!(self.stage, Stage::Yield) {
            receipt["yielding"] = json!(pose.yielding);
        }
        Ok(Some(receipt))
    }
}

fn line(world: &Sandbox, id: Point) -> Option<&BusLoop> {
    match world.worldgen() {
        WorldSource::Region(region) => region.bus_loop(id),
        _ => None,
    }
}
