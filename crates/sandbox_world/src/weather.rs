//! Seasonal climate, aspect, and dynamic weather state coupled to `worldgen` climate fields.

use crate::{Sandbox, SaveError, WorldSource};
use serde::{Deserialize, Serialize};
use worldgen::Point;

/// Number of calendar days in a simulation year (`0..365`, day `0` = Jan 1).
pub const DAYS_PER_YEAR: u16 = 365;

/// Simulation ticks per calendar day (`1440` ticks = ~15.6 real-time minutes at 650 ms/tick).
pub const TICKS_PER_WEATHER_DAY: u64 = 1_440;

/// Simulation ticks per synoptic weather evaluation step.
pub const TICKS_PER_WEATHER_STEP: u64 = 60;

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Season {
    #[default]
    Winter,
    Spring,
    Summer,
    Autumn,
}

impl Season {
    /// Northern-hemisphere calendar season for `season_day` in `0..365` (day `0` = Jan 1).
    pub const fn from_day(season_day: u16) -> Self {
        let day = season_day % DAYS_PER_YEAR;
        match day {
            60..=151 => Self::Spring,
            152..=243 => Self::Summer,
            244..=334 => Self::Autumn,
            _ => Self::Winter,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Spring => "Spring",
            Self::Summer => "Summer",
            Self::Autumn => "Autumn",
            Self::Winter => "Winter",
        }
    }
}

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum WeatherKind {
    #[default]
    Clear,
    Overcast,
    Rain,
    Storm,
    Fog,
    ColdSnap,
}

impl WeatherKind {
    pub const ALL: [Self; 6] = [
        Self::Clear,
        Self::Overcast,
        Self::Rain,
        Self::Storm,
        Self::Fog,
        Self::ColdSnap,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Overcast => "Overcast",
            Self::Rain => "Rain",
            Self::Storm => "Storm",
            Self::Fog => "Fog",
            Self::ColdSnap => "Cold snap",
        }
    }

    #[inline]
    pub const fn is_wet_precipitation(self) -> bool {
        matches!(self, Self::Rain | Self::Storm)
    }

    #[inline]
    pub const fn is_storm(self) -> bool {
        matches!(self, Self::Storm)
    }

    #[inline]
    pub const fn is_cold_snap(self) -> bool {
        matches!(self, Self::ColdSnap)
    }
}

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum PrecipitationState {
    #[default]
    None,
    LightRain,
    Rain,
    HeavyStorm,
    Snow,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct WeatherState {
    pub kind: WeatherKind,
    pub season: Season,
    /// Calendar day index in `0..365` (`0` = Jan 1).
    pub season_day: u16,
    /// Ambient temperature in tenths of °C (e.g. `185` = `18.5 °C`, `-60` = `-6.0 °C`).
    pub ambient_temp_c_tenths: i16,
    /// Wind exposure index in `0..=1000`.
    pub wind_exposure: u16,
    /// Precipitation intensity in `0..=1000`.
    pub precipitation: u16,
    pub precipitation_state: PrecipitationState,
    /// Terrain solar aspect azimuth in degrees (`0..360`).
    pub solar_aspect_deg: u16,
    /// Effective insolation in `0..=1000` (attenuated by cloud/fog/storm cover).
    pub insolation: u16,
    /// Lake-effect temperature moderation offset (positive cools summer / warms winter).
    pub lake_moderation: i16,
    /// Hydrology runoff factor in permille (`200..=900`).
    pub runoff_factor: u16,
    /// Long-run moisture index in `0..=1000`.
    pub moisture: u16,
}

impl WeatherState {
    pub fn ambient_temp_c(self) -> f32 {
        f32::from(self.ambient_temp_c_tenths) * 0.1
    }

    #[inline]
    pub const fn is_raining(self) -> bool {
        matches!(
            self.precipitation_state,
            PrecipitationState::LightRain
                | PrecipitationState::Rain
                | PrecipitationState::HeavyStorm
        )
    }

    #[inline]
    pub const fn is_freezing(self) -> bool {
        self.ambient_temp_c_tenths <= 20
    }

    /// Normalized severity (`0.0..=1.0`) for localized weather-driven power/water grid faults.
    pub fn storm_fault_severity_01(self) -> f32 {
        match self.kind {
            WeatherKind::Storm => (0.45
                + f32::from(self.wind_exposure) / 2_000.0
                + f32::from(self.precipitation) / 3_000.0)
                .clamp(0.45, 1.0),
            WeatherKind::ColdSnap if self.wind_exposure >= 500 || self.precipitation >= 250 => {
                ((f32::from(self.wind_exposure) + f32::from(self.precipitation)) / 3_000.0)
                    .clamp(0.10, 0.45)
            }
            WeatherKind::Rain if self.wind_exposure >= 650 && self.precipitation >= 550 => 0.15,
            _ => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WeatherSnapshot {
    #[serde(default)]
    pub(crate) season_day: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) override_kind: Option<WeatherKind>,
}

impl WeatherSnapshot {
    pub(crate) fn is_default(&self) -> bool {
        self.season_day == 0 && self.override_kind.is_none()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct WeatherTracker {
    pub(crate) season_day: u16,
    pub(crate) override_kind: Option<WeatherKind>,
}

impl WeatherTracker {
    pub(crate) fn snapshot(self) -> WeatherSnapshot {
        WeatherSnapshot {
            season_day: self.season_day,
            override_kind: self.override_kind,
        }
    }

    pub(crate) fn from_snapshot(snapshot: WeatherSnapshot) -> Result<Self, SaveError> {
        if snapshot.season_day >= DAYS_PER_YEAR {
            return Err(SaveError::InvalidWeather);
        }
        Ok(Self {
            season_day: snapshot.season_day,
            override_kind: snapshot.override_kind,
        })
    }

    pub(crate) fn sync_clock(&mut self, previous_tick: u64, new_tick: u64) {
        if new_tick <= previous_tick {
            return;
        }
        let prev_day = previous_tick / TICKS_PER_WEATHER_DAY;
        let new_day = new_tick / TICKS_PER_WEATHER_DAY;
        if new_day > prev_day {
            let delta = ((new_day - prev_day) % u64::from(DAYS_PER_YEAR)) as u16;
            self.season_day = (self.season_day + delta) % DAYS_PER_YEAR;
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct LocalClimateInputs {
    pub(crate) moisture: u16,
    pub(crate) solar_aspect_deg: u16,
    pub(crate) insolation: u16,
    pub(crate) wind_exposure: u16,
    pub(crate) lake_moderation: i16,
    pub(crate) precipitation_bias: u16,
    pub(crate) runoff_factor: u16,
    pub(crate) ambient_temp_c_tenths: i16,
    pub(crate) near_water: bool,
}

pub(crate) fn baseline_ambient_temp_c_tenths(
    base_temperature: u16,
    lake_moderation: i16,
    insolation: u16,
    season_day: u16,
) -> i16 {
    let annual_mean_c = (i32::from(base_temperature) - 500) / 25 + 12;
    let swing_tenths = (140 - i32::from(lake_moderation) * 4).max(60) as f64;
    let phase = 2.0 * std::f64::consts::PI * (f64::from(season_day % DAYS_PER_YEAR) - 196.0)
        / f64::from(DAYS_PER_YEAR);
    let seasonal_tenths = (swing_tenths * phase.cos()).round() as i32;
    let insolation_tenths = (i32::from(insolation) - 500) / 30;
    (annual_mean_c * 10 + seasonal_tenths + insolation_tenths).clamp(-450, 500) as i16
}

fn mix_weather(seed: u64, epoch: u64, day: u16) -> u64 {
    let mut x = seed
        ^ epoch.wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ u64::from(day).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

pub(crate) fn synthesize_weather(
    seed: u64,
    tick: u64,
    season_day: u16,
    override_kind: Option<WeatherKind>,
    climate: LocalClimateInputs,
) -> WeatherState {
    let season_day = season_day % DAYS_PER_YEAR;
    let season = Season::from_day(season_day);
    let epoch = tick / TICKS_PER_WEATHER_STEP;
    let roll = mix_weather(seed, epoch, season_day);
    let synoptic_humidity = (roll & 1023) as i32;
    let synoptic_pressure = ((roll >> 12) & 1023) as i32;
    let cold_front = ((roll >> 24) & 1023) as i32;

    let seasonal_wet_bias = match season {
        Season::Spring => 60,
        Season::Summer => -20,
        Season::Autumn => 45,
        Season::Winter => 30,
    };
    let humidity_score = (i32::from(climate.moisture) * 6 / 10
        + i32::from(climate.precipitation_bias) * 3 / 10
        + synoptic_humidity * 4 / 10
        + seasonal_wet_bias)
        .clamp(0, 1200);

    let base_temp = i32::from(climate.ambient_temp_c_tenths);
    let kind = override_kind.unwrap_or_else(|| {
        if (base_temp <= 25 && cold_front > 720) || base_temp <= -40 {
            WeatherKind::ColdSnap
        } else if humidity_score >= 760
            && synoptic_pressure < 340
            && i32::from(climate.wind_exposure) + (1023 - synoptic_pressure) / 2 >= 620
        {
            WeatherKind::Storm
        } else if humidity_score >= 660 && synoptic_pressure < 560 {
            WeatherKind::Rain
        } else if (climate.near_water || climate.lake_moderation > 5 || climate.moisture >= 520)
            && climate.wind_exposure < 500
            && synoptic_humidity >= 480
            && base_temp < 190
            && synoptic_pressure >= 420
        {
            WeatherKind::Fog
        } else if humidity_score >= 500 || synoptic_pressure < 480 {
            WeatherKind::Overcast
        } else {
            WeatherKind::Clear
        }
    });

    let temp_delta = match kind {
        WeatherKind::Clear => 10,
        WeatherKind::Overcast => -10,
        WeatherKind::Rain => -18,
        WeatherKind::Storm => -26,
        WeatherKind::Fog => -12,
        WeatherKind::ColdSnap => -85,
    };
    let ambient_temp_c_tenths = (base_temp + temp_delta).clamp(-500, 500) as i16;

    let wind_exposure = match kind {
        WeatherKind::Clear => climate.wind_exposure,
        WeatherKind::Overcast => climate.wind_exposure.saturating_add(50).min(1000),
        WeatherKind::Rain => climate.wind_exposure.saturating_add(140).min(1000),
        WeatherKind::Storm => climate.wind_exposure.saturating_add(360).clamp(650, 1000),
        WeatherKind::Fog => (climate.wind_exposure / 2).min(300),
        WeatherKind::ColdSnap => climate.wind_exposure.saturating_add(200).min(1000),
    };

    let (precipitation, precipitation_state) = match kind {
        WeatherKind::Clear | WeatherKind::Overcast | WeatherKind::Fog => {
            (0, PrecipitationState::None)
        }
        WeatherKind::Rain => {
            let intensity = ((humidity_score - 450).clamp(180, 750) as u16).min(1000);
            let state = if ambient_temp_c_tenths <= 10 {
                PrecipitationState::Snow
            } else if intensity < 400 {
                PrecipitationState::LightRain
            } else {
                PrecipitationState::Rain
            };
            (intensity, state)
        }
        WeatherKind::Storm => {
            let intensity = ((humidity_score - 200).clamp(620, 1000) as u16).min(1000);
            let state = if ambient_temp_c_tenths <= 5 {
                PrecipitationState::Snow
            } else {
                PrecipitationState::HeavyStorm
            };
            (intensity, state)
        }
        WeatherKind::ColdSnap => {
            if humidity_score >= 580 {
                let intensity = ((humidity_score - 420).clamp(120, 550) as u16).min(1000);
                (intensity, PrecipitationState::Snow)
            } else {
                (0, PrecipitationState::None)
            }
        }
    };

    let insolation_scale = match kind {
        WeatherKind::Clear => 100,
        WeatherKind::ColdSnap => 85,
        WeatherKind::Overcast => 50,
        WeatherKind::Fog => 35,
        WeatherKind::Rain => 30,
        WeatherKind::Storm => 15,
    };
    let insolation = ((u32::from(climate.insolation) * insolation_scale) / 100) as u16;

    WeatherState {
        kind,
        season,
        season_day,
        ambient_temp_c_tenths,
        wind_exposure,
        precipitation,
        precipitation_state,
        solar_aspect_deg: climate.solar_aspect_deg % 360,
        insolation,
        lake_moderation: climate.lake_moderation,
        runoff_factor: climate.runoff_factor,
        moisture: climate.moisture,
    }
}

impl Sandbox {
    /// Current calendar day of year (`0..365`, day `0` = Jan 1).
    pub fn season_day(&self) -> u16 {
        self.weather.season_day
    }

    /// Current calendar season derived from `season_day()`.
    pub fn season(&self) -> Season {
        Season::from_day(self.weather.season_day)
    }

    /// Set the current calendar day of year (`day % 365`).
    pub fn set_season_day(&mut self, day: u16) {
        self.weather.season_day = day % DAYS_PER_YEAR;
    }

    /// Advance the seasonal calendar by `days` days (wrapping mod `365`).
    pub fn advance_weather_days(&mut self, days: u16) {
        self.weather.season_day = ((u32::from(self.weather.season_day) + u32::from(days))
            % u32::from(DAYS_PER_YEAR)) as u16;
    }

    /// Override or clear the synoptic weather condition (`None` restores climate-driven weather).
    pub fn set_weather_override(&mut self, kind: Option<WeatherKind>) {
        self.weather.override_kind = kind;
    }

    /// Current local weather and climate state at the player's location.
    pub fn weather(&self) -> WeatherState {
        self.weather_at(self.player)
    }

    /// Evaluate the weather and climate state at an arbitrary world coordinate `point`.
    pub fn weather_at(&self, point: Point) -> WeatherState {
        let climate = self.local_climate_inputs(point);
        synthesize_weather(
            self.seed(),
            self.inhabitant_tick(),
            self.weather.season_day,
            self.weather.override_kind,
            climate,
        )
    }

    pub(crate) fn sync_weather_clock(&mut self, previous_tick: u64, new_tick: u64) {
        self.weather.sync_clock(previous_tick, new_tick);
    }

    pub(crate) fn restore_weather(&mut self, snapshot: WeatherSnapshot) -> Result<(), SaveError> {
        self.weather = WeatherTracker::from_snapshot(snapshot)?;
        Ok(())
    }

    fn local_climate_inputs(&self, point: Point) -> LocalClimateInputs {
        let season_day = self.weather.season_day;
        match self.worldgen() {
            WorldSource::Expedition(_) => {
                let insolation = 500;
                LocalClimateInputs {
                    moisture: 500,
                    solar_aspect_deg: 180,
                    insolation,
                    wind_exposure: 350,
                    lake_moderation: 0,
                    precipitation_bias: 450,
                    runoff_factor: 450,
                    ambient_temp_c_tenths: baseline_ambient_temp_c_tenths(
                        500, 0, insolation, season_day,
                    ),
                    near_water: self.tile(point).terrain == worldgen::Terrain::Water,
                }
            }
            WorldSource::Region(region) => {
                let near_water = self.tile(point).terrain == worldgen::Terrain::Water
                    || region.atlas().sample(point).is_some_and(|s| s.water)
                    || (region.features().pcg_v2 && region.water_table_depth_cm(point) <= 0);
                if let Some(detail) = region.climate_at(point, season_day) {
                    LocalClimateInputs {
                        moisture: detail.base.moisture,
                        solar_aspect_deg: detail.solar_aspect_deg,
                        insolation: detail.insolation,
                        wind_exposure: detail.wind_exposure,
                        lake_moderation: detail.lake_moderation,
                        precipitation_bias: detail.precipitation,
                        runoff_factor: detail.runoff_factor,
                        ambient_temp_c_tenths: detail.ambient_temp_c_tenths,
                        near_water,
                    }
                } else {
                    let sample = region.atlas().climate_at(point);
                    let (base_temp, moisture) =
                        sample.map_or((500, 500), |c| (c.temperature, c.moisture));
                    let lake_moderation = if near_water { 8 } else { 0 };
                    let insolation = 500;
                    LocalClimateInputs {
                        moisture,
                        solar_aspect_deg: 180,
                        insolation,
                        wind_exposure: 350,
                        lake_moderation,
                        precipitation_bias: moisture,
                        runoff_factor: 450,
                        ambient_temp_c_tenths: baseline_ambient_temp_c_tenths(
                            base_temp,
                            lake_moderation,
                            insolation,
                            season_day,
                        ),
                        near_water,
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_progression_covers_seasons_and_cold_snap_transitions() {
        let mut world = Sandbox::new(42);
        assert_eq!(world.season_day(), 0);
        assert_eq!(world.season(), Season::Winter);

        world.set_season_day(196);
        assert_eq!(world.season(), Season::Summer);
        let summer = world.weather();

        world.set_season_day(15);
        assert_eq!(world.season(), Season::Winter);
        world.set_weather_override(Some(WeatherKind::Clear));
        let winter_clear = world.weather();

        assert!(
            summer.ambient_temp_c_tenths > winter_clear.ambient_temp_c_tenths + 150,
            "July ({}) should be substantially warmer than January ({})",
            summer.ambient_temp_c_tenths,
            winter_clear.ambient_temp_c_tenths
        );

        world.set_weather_override(Some(WeatherKind::ColdSnap));
        let cold = world.weather();
        assert_eq!(cold.kind, WeatherKind::ColdSnap);
        assert!(cold.ambient_temp_c_tenths < winter_clear.ambient_temp_c_tenths);
    }

    #[test]
    fn weather_helpers_classify_wet_freezing_and_storm_fault_severity() {
        let mut world = Sandbox::new(42);
        world.set_season_day(196);
        world.set_weather_override(Some(WeatherKind::Clear));
        let clear = world.weather();
        assert!(!clear.kind.is_wet_precipitation());
        assert!(!clear.is_raining());
        assert_eq!(clear.storm_fault_severity_01(), 0.0);

        world.set_weather_override(Some(WeatherKind::Rain));
        let rain = world.weather();
        assert!(rain.kind.is_wet_precipitation());
        assert!(rain.is_raining());

        world.set_weather_override(Some(WeatherKind::Storm));
        let storm = world.weather();
        assert!(storm.kind.is_storm());
        assert!(storm.kind.is_wet_precipitation());
        assert!(storm.storm_fault_severity_01() >= 0.45);

        world.set_season_day(15);
        world.set_weather_override(Some(WeatherKind::ColdSnap));
        let cold = world.weather();
        assert!(cold.kind.is_cold_snap());
        assert!(cold.is_freezing());
    }
}
