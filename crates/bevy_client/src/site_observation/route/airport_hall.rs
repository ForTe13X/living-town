//! Observe the terminal's service board from its signed standing contact.
use super::{Position, Value, json, player};
use sandbox_world::{Sandbox, WorldSource};
use serde::Deserialize;
use worldgen::{Point, regional::AirportContact};

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    terminal: Point,
}

impl Watch {
    fn contact(self, world: &Sandbox) -> Option<(AirportContact, Point)> {
        let WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        let board = region
            .airport_passenger_hall(self.terminal)?
            .shuttle_board?;
        let line = region.airport_link(self.terminal)?;
        Some((board, line.id))
    }

    pub(super) fn valid_at(self, world: &Sandbox, at: Position) -> bool {
        at.level == 0
            && self
                .contact(world)
                .is_some_and(|(board, _)| board.stand == at.point)
    }

    pub(super) fn observe(self, world: &Sandbox) -> Result<Value, String> {
        let (board, line) = self
            .contact(world)
            .ok_or("no fitted airport hall board and shuttle")?;
        let here = player(world);
        if here.level != 0 || here.point != board.stand {
            return Err(format!("read the airport hall board at {:?}", board.stand));
        }
        let eta = world
            .airport_link_arrival_ticks(line, 1)
            .ok_or("no live clock for the airport curb")?;
        let pose = world
            .airport_link_pose(line)
            .ok_or("no live airport shuttle pose")?;
        let traveler = world.airport_link_traveler(line);
        let save = world.to_json().map_err(|error| error.to_string())?;
        let restored = world
            .restore_json(&save)
            .map_err(|error| error.to_string())?;
        if restored.to_json().map_err(|error| error.to_string())? != save
            || restored.airport_link_arrival_ticks(line, 1) != Some(eta)
            || restored.airport_link_pose(line) != Some(pose)
            || restored.airport_link_traveler(line) != traveler
            || player(&restored) != here
        {
            return Err(format!("airport hall board replay differed at {here:?}"));
        }
        Ok(json!({
            "terminal": self.terminal, "line": line, "board": board.point, "at": here,
            "tick": world.inhabitant_tick(), "ticks_until_boarding": eta,
            "open": pose.berth == Some(1), "traveler": traveler, "round_trip_exact": true,
        }))
    }
}
