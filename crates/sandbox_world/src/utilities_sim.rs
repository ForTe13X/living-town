//! `P5.6` District power & water utility states (`utilities_sim.rs`):
//! outages cleanly halt lifts, subway, lights, heating, fridges, and electric coffee machines
//! (forcing `MokaPot` / non-electric fallback in `routines`).

#![warn(clippy::unwrap_used)]

use crate::weather::WeatherState;
use crate::{Sandbox, WorldSource};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use worldgen::Point;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UtilityOutageReason {
    Maintenance,
    StormDamage,
    Overload,
    ManualOverride,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistrictUtilityOverride {
    pub power_on: bool,
    pub water_on: bool,
    pub outage_reason: Option<UtilityOutageReason>,
}

impl Default for DistrictUtilityOverride {
    fn default() -> Self {
        Self {
            power_on: true,
            water_on: true,
            outage_reason: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistrictUtilityStatus {
    pub district: Point,
    pub power_on: bool,
    pub water_on: bool,
    pub fridge_powered: bool,
    pub heating_on: bool,
    pub lights_on: bool,
    pub lifts_powered: bool,
    pub outage_reason: Option<UtilityOutageReason>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UtilitiesSimState {
    pub districts: FxHashMap<Point, DistrictUtilityOverride>,
    pub global_reason: Option<UtilityOutageReason>,
}

#[inline]
fn utility_fault_roll_bp(district: Point, tick: u64, salt: u64) -> u16 {
    let mut x = (district.x as i64 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (district.y as i64 as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9)
        ^ tick.wrapping_mul(0x94d0_49bb_1331_11eb)
        ^ salt;
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((x ^ (x >> 31)) % 10_000) as u16
}

impl UtilitiesSimState {
    /// Evaluate localized weather (`StormDamage`) and peak-load (`Overload`) utility faults
    /// across active districts. Returns newly faulted `(district, reason)` pairs.
    pub fn step_weather_and_load_faults(
        &mut self,
        weather: WeatherState,
        tick: u64,
        active_district_loads: &[(Point, u32)],
    ) -> Vec<(Point, UtilityOutageReason)> {
        let mut new_faults = Vec::new();
        let storm_severity = weather.storm_fault_severity_01();
        let storm_chance_bp = (storm_severity * 1_200.0).round().clamp(0.0, 1_500.0) as u16;
        let load_threshold = if weather.is_freezing() || weather.ambient_temp_c_tenths >= 320 {
            60u32
        } else {
            80u32
        };

        for &(district, load) in active_district_loads {
            let entry = self.districts.entry(district).or_default();
            if !entry.power_on || !entry.water_on {
                continue;
            }
            if storm_chance_bp > 0
                && utility_fault_roll_bp(district, tick, 0x5708_DA11) < storm_chance_bp
            {
                entry.power_on = false;
                if weather.is_freezing()
                    && utility_fault_roll_bp(district, tick, 0xF802_E11E) < 2_500
                {
                    entry.water_on = false;
                }
                entry.outage_reason = Some(UtilityOutageReason::StormDamage);
                new_faults.push((district, UtilityOutageReason::StormDamage));
                continue;
            }
            if load >= load_threshold {
                let excess = load.saturating_sub(load_threshold).saturating_add(1);
                let overload_bp = (excess.saturating_mul(25)).min(1_500) as u16;
                if utility_fault_roll_bp(district, tick, 0x07E8_10AD) < overload_bp {
                    entry.power_on = false;
                    entry.outage_reason = Some(UtilityOutageReason::Overload);
                    new_faults.push((district, UtilityOutageReason::Overload));
                }
            }
        }
        new_faults
    }

    /// Physically restore power and water for a faulted district (`true` if a fault was cleared).
    pub fn repair_district_utility(&mut self, district: Point) -> bool {
        let Some(entry) = self.districts.get_mut(&district) else {
            return false;
        };
        if entry.power_on && entry.water_on && entry.outage_reason.is_none() {
            return false;
        }
        entry.power_on = true;
        entry.water_on = true;
        entry.outage_reason = None;
        true
    }

    /// Deterministic sorted list of currently faulted districts and their outage reasons.
    pub fn active_fault_districts(&self) -> Vec<(Point, UtilityOutageReason)> {
        let mut out: Vec<(Point, UtilityOutageReason)> = self
            .districts
            .iter()
            .filter(|(_, d)| !d.power_on || !d.water_on)
            .map(|(&pt, d)| {
                (
                    pt,
                    d.outage_reason
                        .or(self.global_reason)
                        .unwrap_or(UtilityOutageReason::ManualOverride),
                )
            })
            .collect();
        out.sort_by_key(|(pt, _)| (pt.x, pt.y));
        out
    }
}

/// Free-function wrapper for [`UtilitiesSimState::step_weather_and_load_faults`].
pub fn step_weather_and_load_faults(
    state: &mut UtilitiesSimState,
    weather: WeatherState,
    tick: u64,
    active_district_loads: &[(Point, u32)],
) -> Vec<(Point, UtilityOutageReason)> {
    state.step_weather_and_load_faults(weather, tick, active_district_loads)
}

/// Free-function wrapper for [`UtilitiesSimState::repair_district_utility`].
pub fn repair_district_utility(state: &mut UtilitiesSimState, district: Point) -> bool {
    state.repair_district_utility(district)
}

pub(crate) fn district_anchor_for(source: &WorldSource, point: Point) -> Point {
    if let WorldSource::Region(region) = source {
        if let Some(d) = region.urban_district_at(point) {
            return d.id;
        }
        if let Some(t) = region.settlement_tract_at(point) {
            return t.id;
        }
    }
    Point::new(point.x.div_euclid(64) * 64, point.y.div_euclid(64) * 64)
}

impl Sandbox {
    pub fn district_anchor_at(&self, point: Point) -> Point {
        district_anchor_for(self.worldgen(), point)
    }

    pub fn district_utilities_at(&self, point: Point) -> DistrictUtilityStatus {
        let district = self.district_anchor_at(point);
        let global_power = self.routines.utilities.power_on;
        let global_water = self.routines.utilities.water_on;
        let ov = self.utilities_sim.districts.get(&district).copied();
        let power_on = global_power && ov.is_none_or(|d| d.power_on);
        let water_on = global_water && ov.is_none_or(|d| d.water_on);
        let outage_reason = if !power_on || !water_on {
            ov.and_then(|d| d.outage_reason)
                .or(self.utilities_sim.global_reason)
                .or(Some(UtilityOutageReason::ManualOverride))
        } else {
            None
        };
        DistrictUtilityStatus {
            district,
            power_on,
            water_on,
            fridge_powered: power_on,
            heating_on: power_on,
            lights_on: power_on,
            lifts_powered: power_on,
            outage_reason,
        }
    }

    pub fn building_has_power(&self, building: Point) -> bool {
        self.district_utilities_at(building).power_on
    }

    pub fn building_has_water(&self, building: Point) -> bool {
        self.district_utilities_at(building).water_on
    }

    pub fn set_district_power(&mut self, district: Option<Point>, on: bool) {
        match district {
            None => {
                self.routines.utilities.power_on = on;
                for entry in self.utilities_sim.districts.values_mut() {
                    entry.power_on = on;
                    if on && entry.water_on {
                        entry.outage_reason = None;
                    }
                }
                if on && self.routines.utilities.water_on {
                    self.utilities_sim.global_reason = None;
                } else if !on {
                    self.utilities_sim.global_reason = Some(UtilityOutageReason::ManualOverride);
                }
            }
            Some(pt) => {
                let anchor = self.district_anchor_at(pt);
                let entry = self.utilities_sim.districts.entry(anchor).or_default();
                entry.power_on = on;
                if !on {
                    entry.outage_reason = Some(UtilityOutageReason::ManualOverride);
                } else if entry.water_on {
                    entry.outage_reason = None;
                }
            }
        }
        if !on {
            self.interrupt_unserved_actions();
        }
    }

    pub fn set_district_water(&mut self, district: Option<Point>, on: bool) {
        match district {
            None => {
                self.routines.utilities.water_on = on;
                for entry in self.utilities_sim.districts.values_mut() {
                    entry.water_on = on;
                    if on && entry.power_on {
                        entry.outage_reason = None;
                    }
                }
                if on && self.routines.utilities.power_on {
                    self.utilities_sim.global_reason = None;
                } else if !on {
                    self.utilities_sim.global_reason = Some(UtilityOutageReason::ManualOverride);
                }
            }
            Some(pt) => {
                let anchor = self.district_anchor_at(pt);
                let entry = self.utilities_sim.districts.entry(anchor).or_default();
                entry.water_on = on;
                if !on {
                    entry.outage_reason = Some(UtilityOutageReason::ManualOverride);
                } else if entry.power_on {
                    entry.outage_reason = None;
                }
            }
        }
        if !on {
            self.interrupt_unserved_actions();
        }
    }

    pub fn set_district_outage_reason(
        &mut self,
        district: Option<Point>,
        reason: Option<UtilityOutageReason>,
    ) {
        match district {
            None => self.utilities_sim.global_reason = reason,
            Some(pt) => {
                let anchor = self.district_anchor_at(pt);
                self.utilities_sim
                    .districts
                    .entry(anchor)
                    .or_default()
                    .outage_reason = reason;
            }
        }
    }

    /// Effective indoor ambient temperature in tenths of °C, dropping toward outdoor ambient
    /// when district heating is offline during a power outage.
    pub fn effective_indoor_temp_tenths(&self, building: Point) -> i16 {
        let outdoor = self.weather().ambient_temp_c_tenths;
        if self.building_has_power(building) {
            outdoor.max(200) // Heated to >= 20.0°C
        } else {
            // Unheated building drifts close to outdoor temperature (+2.0°C passive insulation)
            outdoor.saturating_add(20)
        }
    }

    /// Evaluate localized storm & peak-load faults across active districts using live world weather.
    pub fn step_weather_and_load_faults(
        &mut self,
        active_district_loads: &[(Point, u32)],
    ) -> Vec<(Point, UtilityOutageReason)> {
        let weather = self.weather();
        let tick = self.inhabitant_tick();
        let normalized: Vec<(Point, u32)> = active_district_loads
            .iter()
            .map(|&(pt, load)| (self.district_anchor_at(pt), load))
            .collect();
        let faults = self
            .utilities_sim
            .step_weather_and_load_faults(weather, tick, &normalized);
        if !faults.is_empty() {
            self.interrupt_unserved_actions();
        }
        faults
    }

    /// Utility technician repair hook restoring power & water to a district (returns `true` if repaired).
    pub fn repair_district_utility(&mut self, district: Point) -> bool {
        let anchor = self.district_anchor_at(district);
        let repaired_district = self.utilities_sim.repair_district_utility(anchor);
        if repaired_district {
            return true;
        }
        if !self.routines.utilities.power_on || !self.routines.utilities.water_on {
            self.routines.utilities.power_on = true;
            self.routines.utilities.water_on = true;
            self.utilities_sim.global_reason = None;
            return true;
        }
        false
    }

    /// List currently faulted districts (sorted deterministically by coordinates).
    pub fn active_utility_outage_districts(&self) -> Vec<(Point, UtilityOutageReason)> {
        self.utilities_sim.active_fault_districts()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weather::WeatherKind;

    #[test]
    fn a_load_fault_refunds_the_in_flight_order_before_a_save_or_repair() {
        use crate::{
            WORLD_TICK, ai::affordances::AffordanceKind, routines::atomic::AtomicKind,
            stock::ItemKind,
        };
        for seed in [42, 99173, 573114] {
            let mut w = Sandbox::new(seed);
            let id = w.ensure_player_agent();
            let site = w.player();
            let district = w.district_anchor_at(site);
            let delta = (0..512)
                .find(|offset| {
                    utility_fault_roll_bp(district, w.inhabitant_tick() + offset, 0x07E8_10AD)
                        < 1500
                })
                .expect("overload in this district");
            w.advance_time(WORLD_TICK * (delta as u32));
            let at = w.agent_position(id);
            let control = w.ai_affordances_mut().register(
                AffordanceKind::CoffeeMachine,
                at,
                site,
                true,
                true,
                100,
                1,
            );
            w.agents.add_bag_item(id, ItemKind::CoffeeGrounds, 1);
            w.agents.add_bag_item(id, ItemKind::StonewareMug, 1);
            let baseline = w.agents.conserved_item_totals();
            w.start_agent_atomic(id, AtomicKind::MakeCoffeeElectric)
                .expect("supplied coffee machine");
            assert!(w.agents.work_order(id).is_some());
            assert_eq!(w.agent_fixture_binding(id).expect("in use").1.id, control);
            let faults = w.step_weather_and_load_faults(&[(site, 256)]);
            assert_eq!(faults.len(), 1);
            assert!(!w.building_has_power(site));
            assert!(w.agents.work_order(id).is_none());
            assert!(
                w.agent_routine(id)
                    .expect("operator")
                    .active_atomic
                    .is_none()
            );
            assert_eq!(w.agents.conserved_item_totals(), baseline);
            assert!(
                w.ai_affordances()
                    .get(control)
                    .expect("machine")
                    .claimed_by
                    .is_empty()
            );
            let mut w = w
                .restore_matching_binary(&w.to_binary().expect("save"))
                .expect("recover outage");
            assert!(w.repair_district_utility(site));
            assert!(w.agent_fixture_use(id).is_none());
            assert_eq!(w.agents.conserved_item_totals(), baseline);
        }
    }

    #[test]
    fn storm_and_overload_faults_drop_indoor_temp_until_technician_repairs() {
        let mut world = Sandbox::new(42);
        world.set_season_day(15); // Winter
        world.set_weather_override(Some(WeatherKind::Storm));
        let weather = world.weather();
        let district = world.district_anchor_at(Point::new(0, 0));

        // 1. Storm triggers localized StormDamage outage deterministically.
        let mut faulted_storm = false;
        for step in 1..=200u64 {
            let faults = step_weather_and_load_faults(
                &mut world.utilities_sim,
                weather,
                step * 15,
                &[(district, 20)],
            );
            if faults
                .iter()
                .any(|&(d, r)| d == district && r == UtilityOutageReason::StormDamage)
            {
                faulted_storm = true;
                break;
            }
        }
        assert!(
            faulted_storm,
            "severe storm must trigger localized StormDamage fault"
        );
        assert!(!world.building_has_power(district));
        let status = world.district_utilities_at(district);
        assert_eq!(status.outage_reason, Some(UtilityOutageReason::StormDamage));
        assert!(
            world.effective_indoor_temp_tenths(district) < 150,
            "winter outage indoor temp should chill well below heated 20°C"
        );

        // 2. Technician repair restores power/water and indoor heating.
        assert!(world.repair_district_utility(district));
        assert!(world.building_has_power(district));
        assert!(world.building_has_water(district));
        assert!(world.effective_indoor_temp_tenths(district) >= 200);
        assert!(
            !world.repair_district_utility(district),
            "second repair on healthy district returns false"
        );

        // 3. Peak grid load triggers localized Overload outage even in clear weather.
        world.set_weather_override(Some(WeatherKind::Clear));
        let clear = world.weather();
        let mut faulted_overload = false;
        for step in 1..=200u64 {
            let faults = step_weather_and_load_faults(
                &mut world.utilities_sim,
                clear,
                step * 10,
                &[(district, 140)],
            );
            if faults
                .iter()
                .any(|&(d, r)| d == district && r == UtilityOutageReason::Overload)
            {
                faulted_overload = true;
                break;
            }
        }
        assert!(faulted_overload, "peak load must trigger Overload outage");
        assert!(repair_district_utility(&mut world.utilities_sim, district));
        assert!(world.active_utility_outage_districts().is_empty());
    }
}
