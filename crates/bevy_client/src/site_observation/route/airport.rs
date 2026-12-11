//! Observe airport transfers and baggage custody through the ordinary airport control.
use super::{Expedition, Itinerary, Position, Value, json, player};
use sandbox_world::{AirportAction, AirportContactKind, AirportTripPhase, Sandbox, WorldSource};
use serde::{Deserialize, Serialize};
use worldgen::{Point, regional::AirportTerminal};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Stage {
    CheckIn,
    Board,
    Flying,
    Arrive,
    Claim,
}

impl Stage {
    fn point(self, terminal: &AirportTerminal) -> Point {
        match self {
            Self::CheckIn => terminal.check_in.stand,
            Self::Board | Self::Flying => terminal.gate.stand,
            Self::Arrive => terminal.arrival,
            Self::Claim => terminal.claim.stand,
        }
    }

    fn input(self) -> Option<(AirportAction, Option<AirportContactKind>)> {
        let value = match self {
            Self::CheckIn => (AirportAction::CheckedIn, Some(AirportContactKind::CheckIn)),
            Self::Board => (AirportAction::Boarded, Some(AirportContactKind::Gate)),
            Self::Flying => return None,
            Self::Arrive => (AirportAction::Arrived, None),
            Self::Claim => (AirportAction::Claimed, Some(AirportContactKind::Claim)),
        };
        Some(value)
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    terminal: Point,
    stage: Stage,
}

impl Watch {
    pub(super) fn valid_at(self, world: &Sandbox, at: Position) -> bool {
        at.level == 0
            && terminal(world, self.terminal)
                .is_some_and(|terminal| self.stage.point(terminal) == at.point)
    }

    pub(super) fn follows(self, world: &Sandbox, sent: bool) -> bool {
        sent || (matches!(self.stage, Stage::Flying | Stage::Arrive) && world.flying())
    }

    pub(super) fn observe(
        self,
        visit: &mut Itinerary,
        expedition: &mut Expedition,
        seconds: f32,
    ) -> Result<Option<Value>, String> {
        let world = &expedition.world;
        let trip = world.airport_trip();
        if seconds > 150. {
            return Err(format!(
                "airport checkpoint timed out for {self:?}, trip {trip:?}"
            ));
        }
        let terminal_plan = terminal(world, self.terminal).ok_or("fitted airport disappeared")?;
        let here = player(world);

        if !visit.action_sent
            && let Some((expected, contact)) = self.stage.input()
        {
            if let Some(kind) = contact {
                if world.airport_contact() != Some((self.terminal, kind)) {
                    return Err(format!("airport {kind:?} contact missing for {self:?}"));
                }
            } else {
                let trip = trip
                    .filter(|trip| trip.destination == self.terminal && world.flying())
                    .ok_or("player missed the flight to the signed arrival terminal")?;
                let origin = terminal(world, trip.origin).ok_or("airport origin disappeared")?;
                if here.level != 0 || here.point != origin.gate.stand {
                    return Err("traveling player left the signed gate anchor".into());
                }
                if world
                    .airport_ticks_to_arrival()
                    .ok_or("flight has no arrival clock")?
                    > 0
                {
                    return Ok(None);
                }
            }
            if expedition.step_cooldown > 0. {
                return Ok(None);
            }
            let input = crate::airport::interact(expedition);
            if input == Some(AirportAction::ArrivalOccupied) && expected == AirportAction::Arrived {
                return Ok(None);
            }
            if input != Some(expected) {
                return Err(format!("airport input {input:?} rejected for {self:?}"));
            }
            visit.action_sent = true;
            return Ok(None);
        }

        let trip = trip.ok_or("airport checkpoint has no booked traveler")?;
        let matched_phase = matches!(
            (self.stage, trip.phase),
            (Stage::CheckIn, AirportTripPhase::CheckedIn)
                | (
                    Stage::Board | Stage::Flying,
                    AirportTripPhase::Flying { .. }
                )
                | (Stage::Arrive, AirportTripPhase::Arrived { .. })
                | (Stage::Claim, AirportTripPhase::Claimed { .. })
        );
        let trip_terminal = match self.stage {
            Stage::CheckIn | Stage::Board | Stage::Flying => trip.origin,
            Stage::Arrive | Stage::Claim => trip.destination,
        };
        if !matched_phase
            || trip_terminal != self.terminal
            || here.level != 0
            || here.point != self.stage.point(terminal_plan)
        {
            return Err(format!(
                "airport traveler at {here:?} failed {self:?} with trip {trip:?}"
            ));
        }
        if let (Stage::Flying, AirportTripPhase::Flying { departed_tick }) =
            (self.stage, trip.phase)
            && visit.next != 0
            && world.inhabitant_tick().saturating_sub(departed_tick) < 3
        {
            return Ok(None);
        }

        let eta = world.airport_ticks_to_arrival();
        let state = world.to_json().map_err(|error| error.to_string())?;
        let restored = world
            .restore_json(&state)
            .map_err(|error| error.to_string())?;
        if restored.to_json().map_err(|error| error.to_string())? != state
            || restored.airport_trip() != Some(trip)
            || restored.flying() != world.flying()
            || restored.airport_ticks_to_arrival() != eta
            || player(&restored) != here
        {
            return Err(format!(
                "airport checkpoint failed exact restore for {self:?}"
            ));
        }
        Ok(Some(json!({
            "terminal": self.terminal, "stage": self.stage, "trip": trip,
            "position": here, "flying": world.flying(), "ticks_to_arrival": eta,
            "round_trip_exact": true,
        })))
    }
}

fn terminal(world: &Sandbox, id: Point) -> Option<&AirportTerminal> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    region.airport(id)
}
