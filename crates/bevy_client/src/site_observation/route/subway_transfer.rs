//! Capture the service readout from its signed pedestrian contact.
use super::{Position, Value, json, player};
use sandbox_world::{Sandbox, WorldSource};
use serde::Deserialize;
use worldgen::{Point, regional::SubwayTransferFixtureKind};

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    station: Point,
}

impl Watch {
    fn board(self, world: &Sandbox) -> Option<(Point, Position)> {
        let WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        let court = region.subway_transfer_court(self.station)?;
        let board = court
            .fixtures
            .iter()
            .find(|fixture| fixture.kind == SubwayTransferFixtureKind::Information)?;
        let [dx, dy] = board.facing;
        let stand = Position {
            point: Point::new(board.anchor.x + dx, board.anchor.y + dy),
            level: 0,
        };
        Some((board.anchor, stand))
    }

    pub(super) fn valid_at(self, world: &Sandbox, at: Position) -> bool {
        self.board(world).is_some_and(|(_, stand)| stand == at)
    }

    pub(super) fn observe(self, world: &Sandbox) -> Result<Value, String> {
        let (anchor, stand) = self
            .board(world)
            .ok_or("no fitted subway information board")?;
        if player(world) != stand {
            return Err(format!("information board must be read from {stand:?}"));
        }
        let service = world
            .subway_transfer_service(self.station)
            .ok_or("no live service for the fitted information board")?;
        let save = world.to_json().map_err(|error| error.to_string())?;
        let restored = world
            .restore_json(&save)
            .map_err(|error| error.to_string())?;
        if restored.to_json().map_err(|error| error.to_string())? != save
            || restored.subway_transfer_service(self.station) != Some(service)
            || player(&restored) != stand
        {
            return Err(format!("service board replay differed at {stand:?}"));
        }
        Ok(json!({
            "station": self.station,
            "board": anchor,
            "at": stand,
            "tick": world.inhabitant_tick(),
            "bus": service.bus,
            "rail": service.rail,
            "round_trip_exact": true,
        }))
    }
}
