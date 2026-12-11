use super::{Expedition, Itinerary, Position, Value, json};
use sandbox_world::WorldSource;
use serde::Deserialize;
use worldgen::Point;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    hotel: Point,
    #[serde(default)]
    board: bool,
    minimum_distance: Option<f32>,
    arrive_at: Option<Position>,
}

impl Watch {
    pub(super) fn valid_at(self, at: Position) -> bool {
        self.hotel.in_bounds()
            && at.level == 0
            && match (self.minimum_distance, self.arrive_at) {
                (Some(distance), None) => (0.0..9.5).contains(&distance),
                (None, Some(upper)) => !self.board && upper.level == 1 && upper.point.in_bounds(),
                _ => false,
            }
    }

    pub(super) fn follows(self, here: Position) -> bool {
        self.arrive_at == Some(here)
    }

    pub(super) fn observe(
        self,
        visit: &mut Itinerary,
        exp: &mut Expedition,
        here: Position,
        since: f32,
    ) -> Result<Option<Value>, String> {
        let WorldSource::Region(region) = exp.world.worldgen() else {
            return Err("escalators require a generated region".into());
        };
        let layout = region
            .hotel_building_at(self.hotel)
            .and_then(|hotel| hotel.escalator())
            .filter(|layout| layout.hotel == self.hotel)
            .ok_or_else(|| format!("no escalator at {:?}", self.hotel))?;
        if self.arrive_at.is_some_and(|upper| upper != layout.upper) {
            return Err("incorrect upper escalator address".into());
        }
        if visit.elapsed - since > 60. {
            return Err(format!("escalator timed out at {here:?}: {self:?}"));
        }
        let tick = exp.world.inhabitant_tick();
        if self.board && !visit.action_sent {
            if exp.step_cooldown > 0. {
                return Ok(None);
            }
            if !crate::board_hotel_escalator(exp) {
                return Err(format!("boarding was rejected at {here:?}"));
            }
            visit.action_sent = true;
            visit.events.push(json!({
                "event": "escalator_board", "time": visit.elapsed, "tick": tick,
                "at": here, "hotel": self.hotel, "destination": layout.upper,
            }));
            return Ok(None);
        }
        if let Some(minimum) = self.minimum_distance {
            let ride = exp
                .world
                .hotel_escalator_motion()
                .filter(|motion| motion.layout == layout)
                .ok_or_else(|| format!("no rider in the signed machine at {here:?}"))?;
            return Ok((ride.distance >= minimum).then(|| {
                json!({
                    "hotel": self.hotel, "at": here, "phase": "moving",
                    "distance": ride.distance, "destination": layout.upper,
                    "tread_phase": exp.world.hotel_escalator_phase(),
                })
            }));
        }
        Ok(
            (self.arrive_at == Some(here) && !exp.world.riding_hotel_escalator())
                .then(|| json!({"hotel": self.hotel, "at": here, "phase": "arrived"})),
        )
    }
}
