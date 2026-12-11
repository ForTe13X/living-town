//! Ride the directed machine admitted by the hotel's signed floor plans.

use crate::{PlayerActivity, Sandbox, WorldSource};
use serde::{Deserialize, Serialize};
use worldgen::{BuildingKind, Point, hotel::HotelEscalator, storeys::StoreyPosition};

const PITCH_MM: u64 = 400;
const MOTION_MM_PER_TICK: u64 = 300;
const RUN_MM: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EscalatorRide {
    pub hotel: Point,
    started: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EscalatorMotion {
    pub layout: HotelEscalator,
    pub distance: f32,
}

fn phase_mm(clock: u64) -> u64 {
    (clock % PITCH_MM) * MOTION_MM_PER_TICK % PITCH_MM
}

impl EscalatorRide {
    fn distance_mm(self, clock: u64) -> u64 {
        clock
            .saturating_sub(self.started)
            .saturating_mul(MOTION_MM_PER_TICK)
            .saturating_add(phase_mm(self.started))
    }
}

impl Sandbox {
    pub(super) fn hotel_escalator(&self, hotel: Point) -> Option<HotelEscalator> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let layout = region.hotel_building_at(hotel)?.escalator()?;
        (layout.hotel == hotel).then_some(layout)
    }

    pub fn nearby_hotel_escalator(&self) -> Option<HotelEscalator> {
        let building = self.active_building_plan()?;
        if building.kind != BuildingKind::Hotel {
            return None;
        }
        let layout = self.hotel_escalator(building.id)?;
        (layout.lower.point == self.player && layout.lower.level == self.player_level)
            .then_some(layout)
    }

    pub fn board_hotel_escalator(&mut self) -> bool {
        if !self.activity.is_free() {
            return false;
        }
        let Some(layout) = self.nearby_hotel_escalator() else {
            return false;
        };
        self.activity = PlayerActivity::Escalator(EscalatorRide {
            hotel: layout.hotel,
            started: self.inhabitant_tick(),
        });
        true
    }

    pub fn riding_hotel_escalator(&self) -> bool {
        matches!(self.activity, PlayerActivity::Escalator(_))
    }

    /// Horizontal phase in metres shared by all treads and the rider projection.
    pub fn hotel_escalator_phase(&self) -> f32 {
        let phase = phase_mm(self.inhabitant_tick()) as f32
            + self.tick_fraction() * MOTION_MM_PER_TICK as f32;
        phase.rem_euclid(PITCH_MM as f32) / 1000.0
    }

    pub fn hotel_escalator_motion(&self) -> Option<EscalatorMotion> {
        let PlayerActivity::Escalator(ride) = self.activity else {
            return None;
        };
        let layout = self.hotel_escalator(ride.hotel)?;
        let phase = self.tick_fraction() * MOTION_MM_PER_TICK as f32;
        let distance = (ride.distance_mm(self.inhabitant_tick()).min(RUN_MM) as f32 + phase)
            .min(RUN_MM as f32)
            / 1000.0;
        Some(EscalatorMotion { layout, distance })
    }

    pub fn board_hotel_escalator_for(
        &mut self,
        agent: crate::agents::AgentId,
        hotel: Point,
    ) -> bool {
        if agent == crate::agents::AgentId(0) {
            return self
                .nearby_hotel_escalator()
                .is_some_and(|e| e.hotel == hotel)
                && self.board_hotel_escalator();
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return false;
        };
        if self.npc_custody.escalators.contains_key(&agent) {
            return false;
        }
        let Some(layout) = self.hotel_escalator(hotel) else {
            return false;
        };
        if layout.lower.point != Point::new(k.pos_x, k.pos_y) || layout.lower.level != k.level {
            return false;
        }
        let started = self.inhabitant_tick();
        self.npc_custody
            .escalators
            .insert(agent, EscalatorRide { hotel, started });
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.flags |= crate::agents::FLAG_IN_TRANSIT;
        }
        true
    }

    pub(crate) fn advance_hotel_escalator(&mut self) {
        let now = self.inhabitant_tick();
        let mut completed_npcs = Vec::new();
        for (&agent, &ride) in &self.npc_custody.escalators {
            if ride.distance_mm(now) >= RUN_MM
                && let Some(layout) = self.hotel_escalator(ride.hotel)
            {
                completed_npcs.push((agent, layout.upper));
            }
        }
        for (agent, upper) in completed_npcs {
            self.npc_custody.escalators.remove(&agent);
            if let Some(km) = self.agents.get_kinematic_mut(agent) {
                km.pos_x = upper.point.x;
                km.pos_y = upper.point.y;
                km.level = upper.level;
                km.flags &= !crate::agents::FLAG_IN_TRANSIT;
            }
        }
        let PlayerActivity::Escalator(ride) = self.activity else {
            return;
        };
        if ride.distance_mm(now) < RUN_MM {
            return;
        }
        let Some(layout) = self.hotel_escalator(ride.hotel) else {
            return;
        };
        let upper = layout.upper;
        if self
            .active_interior()
            .is_some_and(|plan| self.storey_is_walkable(plan, upper))
            && !self.resident_at(upper)
        {
            self.player = upper.point;
            self.player_level = upper.level;
            self.activity = PlayerActivity::Free;
            self.update_hall_sight(true);
        }
    }

    pub(crate) fn restore_escalator_ride(
        &mut self,
        ride: EscalatorRide,
        position: StoreyPosition,
        clock: u64,
    ) -> bool {
        if !self.activity.is_free()
            || ride.started > clock
            || !self
                .hotel_escalator(ride.hotel)
                .is_some_and(|site| site.lower == position)
        {
            return false;
        }
        self.activity = PlayerActivity::Escalator(ride);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WORLD_TICK;
    use std::time::Duration;
    use worldgen::regional::HOTEL_ESCALATOR_REGION_GENERATOR_VERSION as VERSION;

    #[test]
    fn rotated_hotel_rides_restore_on_the_same_tread_and_hold_at_a_busy_exit() {
        for (seed, lower, upper, inward) in [
            (
                42,
                Point::new(63730, -214181),
                Point::new(63730, -214171),
                Point::new(0, 1),
            ),
            (
                13781,
                Point::new(-114464, -14881),
                Point::new(-114454, -14881),
                Point::new(1, 0),
            ),
        ] {
            let approach = Point::new(lower.x - inward.x, lower.y - inward.y);
            let step = Point::new(lower.x + inward.x, lower.y + inward.y);
            let mut world = Sandbox::new_region_at_version(seed, VERSION, approach).unwrap();
            assert!(!world.board_hotel_escalator());
            assert!(world.step(inward.x, inward.y));
            let layout = world.nearby_hotel_escalator().unwrap();
            assert_eq!(
                layout.upper,
                StoreyPosition {
                    point: upper,
                    level: 1
                }
            );
            assert!(!world.is_walkable(step));
            assert!(world.board_hotel_escalator());
            assert!(!world.board_hotel_escalator());
            assert!(!world.step(-inward.x, -inward.y));
            assert!(!world.use_stairs(true));
            assert_eq!(world.interact(lower), crate::ActionResult::OutOfReach);

            world.advance_time(WORLD_TICK * 13 + Duration::from_millis(213));
            let mid = world.hotel_escalator_motion().unwrap();
            assert!((3.9..4.1).contains(&mid.distance));
            let tread = (mid.distance - world.hotel_escalator_phase()) / 0.4;
            assert!((tread - tread.round()).abs() < 0.0001);
            let checkpoint = world.to_json().unwrap();
            let mut loaded = Sandbox::from_json(&checkpoint).unwrap();
            assert_eq!(loaded.to_json().unwrap(), checkpoint);
            assert_eq!(loaded.hotel_escalator_motion(), Some(mid));
            let mut forged: serde_json::Value = serde_json::from_str(&checkpoint).unwrap();
            forged["escalator_ride"]["started"] = u64::MAX.into();
            assert!(loaded.restore_json(&forged.to_string()).is_err());
            forged = serde_json::from_str(&checkpoint).unwrap();
            forged["player"] = serde_json::to_value(approach).unwrap();
            assert!(loaded.restore_json(&forged.to_string()).is_err());

            world.advance_time(WORLD_TICK * 20);
            loaded.advance_time(WORLD_TICK * 20);
            assert_eq!(world.to_json().unwrap(), loaded.to_json().unwrap());
            world.set_resident_presence(layout.upper, true);
            world.advance_time(WORLD_TICK);
            loaded.advance_time(WORLD_TICK);
            assert_eq!(world.player(), lower);
            assert_eq!(world.hotel_escalator_motion().unwrap().distance, 10.0);
            assert_eq!(loaded.player(), upper);
            world.set_resident_presence(layout.upper, false);
            world.advance_hotel_escalator();
            assert_eq!(world.to_json().unwrap(), loaded.to_json().unwrap());
            assert_eq!(world.player_level(), 1);
            assert!(!world.step(-inward.x, -inward.y));
            assert!(world.step(inward.x, inward.y));
            assert!(!world.board_hotel_escalator());
            assert!(!world.to_json().unwrap().contains("escalator_ride"));

            let mut archived = Sandbox::new_region_at_version(seed, VERSION - 1, lower).unwrap();
            assert!(!archived.board_hotel_escalator());
            assert!(archived.step(inward.x, inward.y));
        }
    }
}
