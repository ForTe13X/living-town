//! Record a regional coach through the normal curb and vehicle controls.
use super::{Expedition, Itinerary, Position, Value, json, player};
use sandbox_world::{BusAction, Sandbox, WORLD_TICK, WorldSource};
use serde::{Deserialize, Serialize};
use worldgen::{Point, regional::AirportCoachCircuit};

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
    fn circuit(self, world: &Sandbox) -> Option<&AirportCoachCircuit> {
        let WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        region.airport_coach_circuit(self.line)
    }

    pub(super) fn valid_at(self, world: &Sandbox, at: Position) -> bool {
        at.level == 0
            && self
                .circuit(world)
                .and_then(|circuit| circuit.stops.get(self.index))
                .is_some_and(|stop| {
                    at.point == stop.boarding
                        || (matches!(self.stage, Stage::Moving)
                            && at == player(world)
                            && world.riding_airport_coach() == Some(self.line))
                })
    }

    pub(super) fn follows(self, world: &Sandbox, sent: bool) -> bool {
        sent || (!matches!(self.stage, Stage::Board)
            && world.riding_airport_coach() == Some(self.line))
    }

    pub(super) fn observe(
        self,
        visit: &mut Itinerary,
        expedition: &mut Expedition,
    ) -> Result<Option<Value>, String> {
        let world = &expedition.world;
        let circuit = self
            .circuit(world)
            .ok_or("the regional coach has no fitted circuit")?;
        let stop = circuit
            .stops
            .get(self.index)
            .ok_or("the coach stop does not exist")?;
        let pose = world
            .airport_coach_pose(self.line)
            .ok_or("the coach has no clocked pose")?;
        let deadline = *visit.watch_tick.get_or_insert_with(|| {
            let tolerance = (150.0 / WORLD_TICK.as_secs_f32()).ceil() as u64;
            let eta = world
                .airport_coach_arrival_ticks(self.line, self.index)
                .unwrap_or_default();
            world
                .inhabitant_tick()
                .saturating_add(eta)
                .saturating_add(tolerance)
        });
        if world.inhabitant_tick() > deadline {
            return Err(format!(
                "coach checkpoint timed out for {self:?}, pose {pose:?}"
            ));
        }
        let aboard = world.riding_airport_coach() == Some(self.line);
        let here = player(world);
        let action = match self.stage {
            Stage::Board if !visit.action_sent => {
                if world.nearby_airport_coach() != Some((self.line, self.index)) {
                    return Err(format!(
                        "player did not reach coach boarding at {:?}",
                        stop.boarding
                    ));
                }
                if pose.berth != Some(self.index) || expedition.step_cooldown > 0.0 {
                    return Ok(None);
                }
                Some(BusAction::Boarded)
            }
            Stage::Board => {
                if !aboard || world.airport_coach_boarded_stop() != Some(self.index) {
                    return Err("coach did not retain the player at the boarding stop".into());
                }
                None
            }
            Stage::Moving => {
                if !aboard {
                    return Err("player left the coach before the moving checkpoint".into());
                }
                if pose.door_stop.is_some() || pose.next_stop != self.index || pose.yielding {
                    return Ok(None);
                }
                None
            }
            Stage::Alight if !visit.action_sent => {
                if !aboard {
                    return Err("player left the coach before the arrival checkpoint".into());
                }
                if world.airport_coach_exit_stop() != Some(self.index)
                    || !world.can_alight_airport_coach()
                    || expedition.step_cooldown > 0.0
                {
                    return Ok(None);
                }
                Some(BusAction::Alighted)
            }
            Stage::Alight => {
                if aboard || here.point != stop.boarding || here.level != 0 {
                    return Err(format!(
                        "coach did not release the player at {:?}",
                        stop.boarding
                    ));
                }
                None
            }
        };
        if let Some(expected) = action {
            let received = crate::airport_link::interact(expedition);
            if received != Some(expected) {
                return Err(format!(
                    "coach input {received:?} did not match {expected:?}"
                ));
            }
            visit.action_sent = true;
            return Ok(None);
        }
        if aboard && (here.point != pose.anchor || here.level != 0) {
            return Err("the player's saved position left the coach anchor".into());
        }
        let state = world.to_json().map_err(|error| error.to_string())?;
        let restored = world
            .restore_json(&state)
            .map_err(|error| error.to_string())?;
        if restored.to_json().map_err(|error| error.to_string())? != state
            || restored.riding_airport_coach() != world.riding_airport_coach()
            || restored.airport_coach_pose(self.line) != Some(pose)
            || player(&restored) != here
        {
            return Err(format!(
                "coach checkpoint failed exact restore for {self:?}"
            ));
        }
        Ok(Some(json!({
            "line":self.line,"stop":self.index,"stage":self.stage,"boarding":stop.boarding,
            "aboard":aboard,"anchor":pose.anchor,"position":pose.position,"forward":pose.forward,
            "berth":pose.berth,"next_stop":pose.next_stop,"ticks_until_stop":pose.ticks_until_stop,
            "passengers":pose.passengers,"capacity":pose.capacity,"round_trip_exact":true,
        })))
    }
}
