//! Record the fitted landside shuttle through the normal boarding control.
use super::{Expedition, Itinerary, Position, Value, json, player};
use sandbox_world::{AirportLinkTravelerActivity, BusAction, Sandbox, WORLD_TICK, WorldSource};
use serde::{Deserialize, Serialize};
use worldgen::{Point, regional::AirportLinkLine};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Stage {
    Board,
    Depart,
    Moving,
    Alight,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    line: Point,
    index: usize,
    stage: Stage,
    #[serde(default)]
    traveler_aboard: bool,
}

impl Watch {
    fn line(self, world: &Sandbox) -> Option<&AirportLinkLine> {
        let WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        region.airport_link(self.line)
    }

    pub(super) fn valid_at(self, world: &Sandbox, at: Position) -> bool {
        at.level == 0
            && self
                .line(world)
                .and_then(|line| line.stops.get(self.index))
                .is_some_and(|stop| {
                    at.point == stop.boarding
                        || (matches!(self.stage, Stage::Depart | Stage::Moving)
                            && at == player(world)
                            && world.riding_airport_link() == Some(self.line))
                })
    }

    pub(super) fn follows(self, world: &Sandbox, sent: bool) -> bool {
        sent || (!matches!(self.stage, Stage::Board)
            && world.riding_airport_link() == Some(self.line))
    }

    pub(super) fn observe(
        self,
        visit: &mut Itinerary,
        expedition: &mut Expedition,
    ) -> Result<Option<Value>, String> {
        let world = &expedition.world;
        let line = self
            .line(world)
            .ok_or("fitted airport shuttle disappeared")?;
        let stop = line
            .stops
            .get(self.index)
            .ok_or("fitted shuttle stop disappeared")?;
        let pose = world
            .airport_link_pose(self.line)
            .ok_or("fitted airport shuttle has no pose")?;
        let deadline = *visit.watch_tick.get_or_insert_with(|| {
            let allowance = (150.0 / WORLD_TICK.as_secs_f32()).ceil() as u64;
            let eta = world
                .airport_link_arrival_ticks(self.line, self.index)
                .unwrap_or(0);
            world
                .inhabitant_tick()
                .saturating_add(eta)
                .saturating_add(allowance)
        });
        if world.inhabitant_tick() > deadline {
            return Err(format!(
                "airport shuttle checkpoint timed out for {self:?}, pose {pose:?}"
            ));
        }

        let aboard = world.riding_airport_link() == Some(self.line);
        let here = player(world);
        let action = match self.stage {
            Stage::Board if !visit.action_sent => {
                if world.nearby_airport_link() != Some((self.line, self.index)) {
                    return Err(format!(
                        "player missed the marked boarding point {:?}",
                        stop.boarding
                    ));
                }
                if pose.berth != Some(self.index) || expedition.step_cooldown > 0. {
                    return Ok(None);
                }
                Some(BusAction::Boarded)
            }
            Stage::Board => {
                if !aboard
                    || world.airport_link_boarded_stop() != Some(self.index)
                    || pose.door_stop != Some(self.index)
                {
                    return Err(
                        "shuttle did not retain the player at the scheduled boarding stop".into(),
                    );
                }
                None
            }
            Stage::Depart | Stage::Moving => {
                if !aboard {
                    return Err("player missed the airport shuttle boarding".into());
                }
                let start = line.stops[1 - self.index].lane_index;
                if pose.door_stop.is_some()
                    || pose.next_stop != self.index
                    || pose.yielding
                    || pose.anchor == line.lane[start]
                    || (matches!(self.stage, Stage::Moving)
                        && visit.next > 0
                        && !second_half(line, self.index, pose.anchor))
                {
                    return Ok(None);
                }
                None
            }
            Stage::Alight if !visit.action_sent => {
                if !aboard {
                    return Err("player left the airport shuttle before arrival".into());
                }
                if world.airport_link_exit_stop() != Some(self.index)
                    || !world.can_alight_airport_link()
                    || expedition.step_cooldown > 0.
                {
                    return Ok(None);
                }
                Some(BusAction::Alighted)
            }
            Stage::Alight => {
                if world.riding_airport_link().is_some()
                    || here.point != stop.boarding
                    || here.level != 0
                    || pose.door_stop != Some(self.index)
                {
                    return Err(format!(
                        "shuttle did not release the player to {:?}",
                        stop.boarding
                    ));
                }
                None
            }
        };
        if let Some(expected) = action {
            let input = crate::airport_link::interact(expedition);
            if input != Some(expected) {
                return Err(format!(
                    "airport shuttle input {input:?} rejected for {self:?}"
                ));
            }
            visit.action_sent = true;
            return Ok(None);
        }

        if aboard && (here.point != pose.anchor || here.level != 0) {
            return Err("player left the airport shuttle's clocked anchor".into());
        }
        let traveler = world.airport_link_traveler(self.line);
        let traveler_aboard = pose.passengers > u8::from(aboard);
        if self.traveler_aboard
            && (!traveler_aboard
                || traveler.is_none_or(|traveler| {
                    traveler.activity != AirportLinkTravelerActivity::Aboard
                }))
        {
            return Ok(None);
        }
        let state = world.to_json().map_err(|error| error.to_string())?;
        let restored = world
            .restore_json(&state)
            .map_err(|error| error.to_string())?;
        if restored.to_json().map_err(|error| error.to_string())? != state
            || restored.riding_airport_link() != world.riding_airport_link()
            || restored.airport_link_boarded_stop() != world.airport_link_boarded_stop()
            || restored.airport_link_pose(self.line) != Some(pose)
            || restored.airport_link_traveler(self.line) != traveler
            || player(&restored) != here
        {
            return Err(format!(
                "airport shuttle checkpoint failed exact restore for {self:?}"
            ));
        }
        Ok(Some(json!({
            "line": self.line, "stop": self.index, "stage": self.stage,
            "boarding": stop.boarding, "destination": stop.destination,
            "aboard": aboard, "boarded_at": world.airport_link_boarded_stop(),
            "anchor": pose.anchor, "position": pose.position, "forward": pose.forward,
            "passengers": pose.passengers, "capacity": pose.capacity, "berth": pose.berth,
            "door_stop": pose.door_stop, "door_fraction": pose.door_fraction,
            "next_stop": pose.next_stop, "ticks_until_stop": pose.ticks_until_stop,
            "yielding": pose.yielding, "traveler_aboard": traveler_aboard,
            "traveler": traveler, "round_trip_exact": true,
        })))
    }
}

fn second_half(line: &AirportLinkLine, destination: usize, at: Point) -> bool {
    let len = line.lane.len();
    let start = line.stops[1 - destination].lane_index;
    let end = line.stops[destination].lane_index;
    let leg = (end + len - start) % len;
    (leg.div_ceil(2)..leg).any(|sample| line.lane[(start + sample) % len] == at)
}
