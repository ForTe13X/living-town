//! Read the local bus timetable at the town interchange's physical display.
use super::{Position, Value, json, player};
use sandbox_world::{Sandbox, WorldSource};
use serde::Deserialize;
use worldgen::{Point, regional::CoachBay};

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    bus: Point,
}

impl Watch {
    fn bay(self, world: &Sandbox) -> Option<&CoachBay> {
        let WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        region.airport_coach_bay(self.bus)
    }

    pub(super) fn valid_at(self, world: &Sandbox, at: Position) -> bool {
        at.level == 0
            && self
                .bay(world)
                .is_some_and(|bay| bay.marker_stand == at.point)
    }

    pub(super) fn observe(self, world: &Sandbox) -> Result<Value, String> {
        let bay = self.bay(world).ok_or("no fitted town interchange")?;
        let here = player(world);
        if !self.valid_at(world, here) {
            return Err(format!(
                "read the town interchange board at {:?}",
                bay.marker_stand
            ));
        }
        let departure = world
            .airport_coach_bus_departure(self.bus)
            .ok_or("no live clock for the local bus")?;
        let save = world.to_json().map_err(|error| error.to_string())?;
        let restored = world
            .restore_json(&save)
            .map_err(|error| error.to_string())?;
        if restored.to_json().map_err(|error| error.to_string())? != save
            || restored.airport_coach_bus_departure(self.bus) != Some(departure)
            || player(&restored) != here
        {
            return Err(format!(
                "town interchange timetable replay differed at {here:?}"
            ));
        }
        Ok(json!({
            "marker": bay.marker, "at": here, "departure": departure,
            "tick": world.inhabitant_tick(), "round_trip_exact": true,
        }))
    }
}
