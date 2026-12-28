//! Integer world time shared by interactive play, recordings and headless consumers.
use super::Sandbox;
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const WORLD_TICK: Duration = Duration::from_millis(650);
pub const MAX_INTERACTIVE_TICKS: u64 = 4;
const MAX_BATCH_TICKS: u64 = 4_096;

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(try_from = "u32")]
pub(super) struct TickPhase(u32);

impl TryFrom<u32> for TickPhase {
    type Error = &'static str;
    fn try_from(nanos: u32) -> Result<Self, Self::Error> {
        if u128::from(nanos) >= WORLD_TICK.as_nanos() {
            return Err("world clock phase must be smaller than one tick");
        }
        Ok(Self(nanos))
    }
}

impl TickPhase {
    pub(super) fn is_zero(&self) -> bool {
        self.0 == 0
    }

    fn advance(&mut self, elapsed: Duration) -> u64 {
        let nanos = elapsed.as_nanos() + u128::from(self.0);
        self.0 = (nanos % WORLD_TICK.as_nanos()) as u32;
        u64::try_from(nanos / WORLD_TICK.as_nanos()).unwrap_or(u64::MAX)
    }
}

impl Sandbox {
    /// Interior steps and outdoor time skips settle every passenger
    /// against the same clock. Regional trains have their own traction.
    /// A local building outage must not strand a rider on a stale anchor.
    pub(super) fn advance_transport_since(&mut self, previous: u64) {
        if self.utility_power_available() {
            self.advance_hospital_lifts();
            self.advance_subway_lifts();
            self.advance_hotel_escalator();
            self.advance_train_service();
        }
        self.advance_surface_rail_service();
        self.advance_ferry_service();
        self.advance_airport_ground_services(previous);
    }

    /// Fraction of the current simulation tick, used to interpolate visible motion.
    pub fn tick_fraction(&self) -> f32 {
        self.tick_phase.0 as f32 / WORLD_TICK.as_nanos() as f32
    }

    /// Advance game time without a renderer or a wall clock. Fractions survive save/load.
    pub fn advance_time(&mut self, elapsed: Duration) {
        self.advance_time_budgeted(elapsed, MAX_BATCH_TICKS);
    }

    /// Advance game time while capping the number of simulation ticks executed in one call.
    pub fn advance_time_budgeted(&mut self, elapsed: Duration, max_ticks: u64) -> u64 {
        let ticks = self.tick_phase.advance(elapsed).min(max_ticks);
        if ticks == 0 {
            return 0;
        }
        if self.active_building_plan().is_none() && self.lodging_court_address().is_none() {
            let previous = self.inhabitant_tick();
            let first = previous.saturating_add(1);
            self.advance_pottery_clock(ticks);
            self.life.elapse_outdoors(ticks);
            self.sync_weather_clock(previous, self.inhabitant_tick());
            self.receive_freight_since(first, self.inhabitant_tick());
            if previous < self.inhabitant_tick() {
                self.advance_agriculture_since(first, self.inhabitant_tick());
            }
            self.advance_transport_since(previous);
            if !self.agents.is_empty() {
                let tick = self.inhabitant_tick();
                self.tiers.fast_forward_tier2(&mut self.agents, tick);
            }
        } else {
            for _ in 0..ticks {
                self.advance_inhabitants();
            }
        }
        self.step_living_world_budgeted(ticks);
        ticks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_warm_restore_shares_only_matching_geography() {
        let mut initial = Sandbox::new(91203);
        let fresh = initial.to_json().unwrap();
        initial.advance_time(WORLD_TICK * 10);
        let restored = initial.restore_json(&fresh).unwrap();
        assert!(std::ptr::eq(initial.worldgen(), restored.worldgen()));
        assert_ne!(initial.inhabitant_tick(), restored.inhabitant_tick());
        let another = Sandbox::new(97);
        let decoded = initial.restore_json(&another.to_json().unwrap()).unwrap();
        assert_eq!(decoded.seed(), another.seed());
        assert!(!std::ptr::eq(initial.worldgen(), decoded.worldgen()));
        assert!(initial.restore_json("{}").is_err());
        assert_eq!(initial.inhabitant_tick(), 10);
    }

    #[test]
    fn split_frames_and_a_cold_save_preserve_tick_boundaries() {
        let mut world = Sandbox::new(91203);
        assert!(world.active_building_plan().is_none());
        let original = world.to_json().unwrap();
        assert!(!original.contains("tick_phase"));
        world.advance_time(Duration::from_millis(49));
        let mut resumed = Sandbox::from_json(&world.to_json().unwrap()).unwrap();
        resumed.advance_time(Duration::from_millis(600));
        assert_eq!(resumed.inhabitant_tick(), 0);
        resumed.advance_time(Duration::from_millis(1));
        let mut single = Sandbox::from_json(&original).unwrap();
        single.advance_time(WORLD_TICK);
        assert_eq!(single.inhabitant_tick(), 1);
        assert_eq!(single.to_json().unwrap(), resumed.to_json().unwrap());
        assert!(serde_json::from_str::<TickPhase>("650000000").is_err());
    }
}
