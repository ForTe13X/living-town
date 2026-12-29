//! Integer world time shared by interactive play, recordings and headless consumers.
use super::Sandbox;
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const WORLD_TICK: Duration = Duration::from_millis(650);
pub const MAX_INTERACTIVE_TICKS: u64 = 4;
const MAX_BATCH_TICKS: u64 = 4_096;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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

    pub(super) fn duration(self) -> Duration {
        Duration::from_nanos(u64::from(self.0))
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
        self.step_living_world_budgeted(ticks);
        ticks
    }

    /// The whole tick budget has already been charged to the frame.
    /// Advance the physical world once for the same interval residents
    /// are about to experience. Never feed the duration back into TickPhase.
    pub(super) fn step_environment(&mut self, ticks: u64) {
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
            // A populated district drains these events inside the living
            // step, with its travel, work and needs owners already selected.
            if !self.agents.is_empty() && self.households.households.is_empty() {
                let tick = self.inhabitant_tick();
                self.tiers.fast_forward_tier2(&mut self.agents, tick);
            }
        } else {
            for _ in 0..ticks {
                self.advance_inhabitants();
            }
        }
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

    #[test]
    fn occupied_mornings_interleave_the_same_trips_and_claims_across_frame_sizes() {
        use worldgen::regional::RegionalWorld;
        for (seed, version) in [(42, 400), (573114, 400), (99173, 300), (42, 215)] {
            let mut start = if version == 400 {
                let region = RegionalWorld::load_or_build_cached(seed, version).expect("region");
                let where_to = region.non_grid_start_point();
                Sandbox::from_region_at(region, where_to).expect("town")
            } else {
                Sandbox::new_region_version(seed, version).expect("legacy town")
            };
            start.set_clock_minute_of_day(6 * 60 + 15);
            start.populate_regional_living_world(32);
            let saved = start.to_json().unwrap();
            let mut regular = start.restore_matching_json(&saved).unwrap();
            let mut batched = start.restore_matching_json(&saved).unwrap();
            // Put both clocks between ticks. Compare the actual save and
            // event stream, including freight, stock, claims and positions.
            for w in [&mut regular, &mut batched] {
                w.advance_time(WORLD_TICK / 4);
                assert_eq!(w.tick_fraction(), 0.25);
            }
            let mut minutes = 0;
            let mut interactions = 0;
            for (index, n) in [1, 4, 15, 8, 37, 60, 15, 23, 31, 21]
                .into_iter()
                .enumerate()
            {
                for _ in 0..n {
                    regular.advance_time(WORLD_TICK);
                }
                match index % 3 {
                    0 => {
                        assert_eq!(
                            batched.advance_time_budgeted(WORLD_TICK * n, u64::from(n)),
                            u64::from(n)
                        );
                    }
                    1 => batched.advance_time(WORLD_TICK * n),
                    _ => batched.step_living_world(u64::from(n)),
                }
                minutes += n;
                assert_eq!(regular.inhabitant_tick(), batched.inhabitant_tick());
                assert_eq!(batched.tick_fraction(), 0.25);
                let events = |w: &mut Sandbox| {
                    w.drain_interaction_fx()
                        .map(|e| (e.tick, e.actor, e.pos, e.verb, e.item))
                        .collect::<Vec<_>>()
                };
                let actions = events(&mut regular);
                interactions += actions.len();
                assert_eq!(
                    actions,
                    events(&mut batched),
                    "v{version} {seed} after {minutes}m"
                );
                let normal = regular.to_json().unwrap();
                let skipped = batched.to_json().unwrap();
                assert!(
                    normal == skipped,
                    "v{version} {seed} after {minutes}m, first different byte {:?}",
                    normal
                        .bytes()
                        .zip(skipped.bytes())
                        .position(|(a, b)| a != b)
                );
            }
            assert!(interactions > 0);
            eprintln!(
                "v{version} {seed} {minutes} shared minutes, {interactions} fixture and inventory events"
            );
        }
    }
}
