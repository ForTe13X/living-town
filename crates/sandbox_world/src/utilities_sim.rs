//! `P5.6` District power & water utility states (`utilities_sim.rs`):
//! outages cleanly halt lifts, subway, lights, heating, fridges, and electric coffee machines
//! (forcing `MokaPot` / non-electric fallback in `routines`).

#![warn(clippy::unwrap_used)]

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
}
