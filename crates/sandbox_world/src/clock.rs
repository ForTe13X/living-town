//! Unified `WorldClock` (`0..1440` minute-of-day, `0..365` day-of-year, `Season`,
//! `1x/4x/16x` time scale, shift templates, and `< 5 ms` sleep-to-wake fast-forward).

#![warn(clippy::unwrap_used)]

use crate::agents::{AgentId, FLAG_ALIVE};
use crate::needs::ConditionFlags;
use crate::weather::{DAYS_PER_YEAR, Season, TICKS_PER_WEATHER_DAY};
use crate::{Sandbox, SaveError};
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const MINUTES_PER_DAY: u16 = 1_440;
pub const MINUTES_PER_HOUR: u16 = 60;
pub const DEFAULT_WAKE_MINUTE: u16 = 7 * 60; // 07:00
pub const DEFAULT_SLEEP_MAX_TICKS: u64 = 12 * 60; // 12 hours bounded cap

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeScale {
    #[default]
    X1 = 1,
    X4 = 4,
    X16 = 16,
}

impl TimeScale {
    pub const fn multiplier(self) -> u16 {
        match self {
            Self::X1 => 1,
            Self::X4 => 4,
            Self::X16 => 16,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::X1 => Self::X4,
            Self::X4 => Self::X16,
            Self::X16 => Self::X1,
        }
    }
}

/// Standard workplace shift templates wired to `WorldClock`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShiftTemplate {
    /// 08:00 - 17:00
    #[default]
    Day,
    /// 05:00 - 13:00
    Early,
    /// 15:00 - 23:00
    Second,
    /// 23:00 - 07:00 (wraps midnight)
    Night,
}

impl ShiftTemplate {
    pub const fn start_minute(self) -> u16 {
        match self {
            Self::Day => 8 * 60,
            Self::Early => 5 * 60,
            Self::Second => 15 * 60,
            Self::Night => 23 * 60,
        }
    }

    pub const fn end_minute(self) -> u16 {
        match self {
            Self::Day => 17 * 60,
            Self::Early => 13 * 60,
            Self::Second => 23 * 60,
            Self::Night => 7 * 60,
        }
    }

    pub const fn wake_minute(self) -> u16 {
        match self {
            Self::Day => 6 * 60 + 30,     // 06:30
            Self::Early => 4 * 60,        // 04:00
            Self::Second => 13 * 60 + 30, // 13:30
            Self::Night => 21 * 60 + 30,  // 21:30
        }
    }

    pub const fn lunch_minute(self) -> u16 {
        match self {
            Self::Day => 12 * 60,
            Self::Early => 9 * 60,
            Self::Second => 19 * 60,
            Self::Night => 3 * 60,
        }
    }

    pub const fn bedtime_minute(self) -> u16 {
        match self {
            Self::Day => 22 * 60 + 30,
            Self::Early => 20 * 60,
            Self::Second => 5 * 60 + 30,
            Self::Night => 13 * 60 + 30,
        }
    }

    pub const fn is_work_window(self, minute_of_day: u16) -> bool {
        let start = self.start_minute();
        let end = self.end_minute();
        if start < end {
            minute_of_day >= start && minute_of_day < end
        } else {
            minute_of_day >= start || minute_of_day < end
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldClock {
    pub total_ticks: u64,
    pub minute_of_day: u16,
    pub day_of_year: u16,
    pub year: u32,
    pub time_scale: TimeScale,
    pub start_minute_of_day: u16,
}

impl Default for WorldClock {
    fn default() -> Self {
        Self {
            total_ticks: 0,
            minute_of_day: DEFAULT_WAKE_MINUTE,
            day_of_year: 0,
            year: 1,
            time_scale: TimeScale::X1,
            start_minute_of_day: DEFAULT_WAKE_MINUTE,
        }
    }
}

impl WorldClock {
    pub fn new(start_minute_of_day: u16, day_of_year: u16) -> Self {
        let m = start_minute_of_day % MINUTES_PER_DAY;
        let d = day_of_year % DAYS_PER_YEAR;
        Self {
            total_ticks: 0,
            minute_of_day: m,
            day_of_year: d,
            year: 1,
            time_scale: TimeScale::X1,
            start_minute_of_day: m,
        }
    }

    pub fn from_tick_and_day(total_ticks: u64, day_of_year: u16, start_minute_of_day: u16) -> Self {
        let start = start_minute_of_day % MINUTES_PER_DAY;
        let abs_minutes = u64::from(start).saturating_add(total_ticks);
        let minute_of_day = (abs_minutes % u64::from(MINUTES_PER_DAY)) as u16;
        let total_days = abs_minutes / u64::from(MINUTES_PER_DAY);
        let day = ((u64::from(day_of_year % DAYS_PER_YEAR) + total_days) % u64::from(DAYS_PER_YEAR))
            as u16;
        let year = 1
            + ((u64::from(day_of_year % DAYS_PER_YEAR) + total_days) / u64::from(DAYS_PER_YEAR))
                as u32;
        Self {
            total_ticks,
            minute_of_day,
            day_of_year: day,
            year,
            time_scale: TimeScale::X1,
            start_minute_of_day: start,
        }
    }

    pub fn advance_ticks(&mut self, ticks: u64) {
        if ticks == 0 {
            return;
        }
        let prev_abs = u64::from(self.start_minute_of_day).saturating_add(self.total_ticks);
        self.total_ticks = self.total_ticks.saturating_add(ticks);
        let new_abs = u64::from(self.start_minute_of_day).saturating_add(self.total_ticks);
        self.minute_of_day = (new_abs % u64::from(MINUTES_PER_DAY)) as u16;
        let days_crossed = (new_abs / u64::from(MINUTES_PER_DAY))
            .saturating_sub(prev_abs / u64::from(MINUTES_PER_DAY));
        if days_crossed > 0 {
            let total_day = u64::from(self.day_of_year).saturating_add(days_crossed);
            self.day_of_year = (total_day % u64::from(DAYS_PER_YEAR)) as u16;
            self.year = self
                .year
                .saturating_add((total_day / u64::from(DAYS_PER_YEAR)) as u32);
        }
    }

    pub fn set_minute_of_day(&mut self, minute: u16) {
        let m = minute % MINUTES_PER_DAY;
        self.minute_of_day = m;
        self.start_minute_of_day = ((u64::from(m) + u64::from(MINUTES_PER_DAY) * 1_000_000)
            - (self.total_ticks % u64::from(MINUTES_PER_DAY)))
        .rem_euclid(u64::from(MINUTES_PER_DAY)) as u16;
    }

    pub const fn season(self) -> Season {
        Season::from_day(self.day_of_year)
    }

    pub const fn hour(self) -> u8 {
        (self.minute_of_day / MINUTES_PER_HOUR) as u8
    }

    pub const fn minute(self) -> u8 {
        (self.minute_of_day % MINUTES_PER_HOUR) as u8
    }

    pub const fn day_of_week(self) -> u8 {
        (self.day_of_year % 7) as u8
    }

    pub const fn is_weekend(self) -> bool {
        self.day_of_week() >= 5
    }

    pub const fn is_night(self) -> bool {
        self.minute_of_day < 6 * 60 || self.minute_of_day >= 21 * 60
    }

    pub fn daylight_factor(self) -> f32 {
        // Smooth cosine curve peaking at 13:00 (minute 780) and lowest at 01:00 (minute 60).
        let angle = 2.0 * std::f32::consts::PI * ((f32::from(self.minute_of_day) - 780.0) / 1440.0);
        (0.5 + 0.5 * angle.cos()).clamp(0.0, 1.0)
    }

    pub const fn ticks_until_minute(self, target_minute: u16) -> u16 {
        let target = target_minute % MINUTES_PER_DAY;
        if target >= self.minute_of_day {
            target - self.minute_of_day
        } else {
            MINUTES_PER_DAY - self.minute_of_day + target
        }
    }

    /// Unified periodic trigger replacing ad-hoc `% N` checks across simulation subsystems.
    #[inline]
    pub const fn is_interval(self, interval_ticks: u64) -> bool {
        interval_ticks > 0 && self.total_ticks.is_multiple_of(interval_ticks)
    }

    pub fn format_hh_mm(self) -> String {
        format!("{:02}:{:02}", self.hour(), self.minute())
    }
}

/// Reason a sleep-to-wake fast-forward terminated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepWakeReason {
    AlarmReached,
    CriticalHunger,
    CriticalThirst,
    CriticalCold,
    CriticalHealth,
    FeverInterrupt,
    ExternalInterrupt,
    MaxCapReached,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SleepFastForwardResult {
    pub ticks_elapsed: u64,
    pub wake_reason: SleepWakeReason,
    pub final_minute_of_day: u16,
}

const fn default_wake_minute() -> u16 {
    DEFAULT_WAKE_MINUTE
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ClockSnapshot {
    #[serde(default = "default_wake_minute")]
    pub(crate) start_minute_of_day: u16,
    #[serde(default)]
    pub(crate) time_scale: TimeScale,
}

impl Default for ClockSnapshot {
    fn default() -> Self {
        Self {
            start_minute_of_day: DEFAULT_WAKE_MINUTE,
            time_scale: TimeScale::X1,
        }
    }
}

impl ClockSnapshot {
    pub(crate) fn is_default(&self) -> bool {
        self.start_minute_of_day == DEFAULT_WAKE_MINUTE && self.time_scale == TimeScale::X1
    }
}

impl Sandbox {
    pub fn world_clock(&self) -> WorldClock {
        let ticks = self.inhabitant_tick();
        // `weather.season_day` already advances once every `MINUTES_PER_DAY` ticks inside
        // `WeatherState::sync_clock`, so subtract those elapsed days before adding the
        // midnight-aligned rollover inside `WorldClock::from_tick_and_day` (no double bump).
        let weather_days_elapsed =
            ((ticks / u64::from(MINUTES_PER_DAY)) % u64::from(DAYS_PER_YEAR)) as u16;
        let base_day =
            (self.weather.season_day + DAYS_PER_YEAR - weather_days_elapsed) % DAYS_PER_YEAR;
        let mut clock = WorldClock::from_tick_and_day(ticks, base_day, self.clock_start_minute);
        clock.time_scale = self.clock_time_scale;
        clock
    }

    pub fn set_time_scale(&mut self, scale: TimeScale) {
        self.clock_time_scale = scale;
    }

    pub fn time_scale(&self) -> TimeScale {
        self.clock_time_scale
    }

    /// Configure the clock's current minute of day (`0..1440`) without breaking monotonic `total_ticks`.
    pub fn set_clock_minute_of_day(&mut self, minute_of_day: u16) {
        let mut clock = self.world_clock();
        clock.set_minute_of_day(minute_of_day);
        self.clock_start_minute = clock.start_minute_of_day;
    }

    pub(crate) fn restore_clock(&mut self, snap: ClockSnapshot) -> Result<(), SaveError> {
        if snap.start_minute_of_day >= MINUTES_PER_DAY {
            return Err(SaveError::InvalidWeather);
        }
        self.clock_start_minute = snap.start_minute_of_day;
        self.clock_time_scale = snap.time_scale;
        Ok(())
    }

    pub(crate) fn clock_snapshot(&self) -> ClockSnapshot {
        ClockSnapshot {
            start_minute_of_day: self.clock_start_minute,
            time_scale: self.clock_time_scale,
        }
    }

    /// Scaled advance of world time (`elapsed * time_scale.multiplier()`).
    pub fn advance_scaled_time(&mut self, elapsed: Duration) {
        let mult = u32::from(self.clock_time_scale.multiplier());
        let scaled = elapsed.saturating_mul(mult);
        self.advance_time(scaled);
    }

    /// Sleep-to-wake fast-forward: advances up to `wake_minute` (bounded by `DEFAULT_SLEEP_MAX_TICKS`)
    /// in `< 5 ms` using analytical `NeedsPacked` recovery + `TierSim::fast_forward_tier2`, waking
    /// immediately if an emergency interrupt (`hunger`, `thirst`, `cold`, `health`, `fever`, or
    /// `external_interrupt`) fires before the alarm.
    pub fn fast_forward_sleep_until(
        &mut self,
        wake_minute: u16,
        external_interrupt_at_tick: Option<u64>,
    ) -> SleepFastForwardResult {
        self.ensure_player_agent();
        let clock_before = self.world_clock();
        let mut target_ticks = u64::from(clock_before.ticks_until_minute(wake_minute));
        if target_ticks == 0 {
            target_ticks = u64::from(MINUTES_PER_DAY);
        }
        let bounded_ticks = target_ticks.min(DEFAULT_SLEEP_MAX_TICKS);
        let mut wake_reason = if target_ticks > DEFAULT_SLEEP_MAX_TICKS {
            SleepWakeReason::MaxCapReached
        } else {
            SleepWakeReason::AlarmReached
        };

        let start_tick = self.inhabitant_tick();
        let mut actual_ticks = bounded_ticks;
        if let Some(ext_tick) = external_interrupt_at_tick
            && ext_tick > start_tick
            && ext_tick - start_tick < actual_ticks
        {
            actual_ticks = ext_tick - start_tick;
            wake_reason = SleepWakeReason::ExternalInterrupt;
        }

        // Simulate player's sleep step-by-step analytically (<= 720 iterations = < 50 us) so
        // emergency need interrupts wake the player at the exact minute they trigger.
        let player_id = AgentId(0);
        let ambient = self.weather().ambient_temp_c_tenths;
        let mut needs = self.agent_needs(player_id);
        let mut flags = self.agent_conditions(player_id);
        let mut executed = 0u64;
        for step in 1..=actual_ticks {
            let t = start_tick.saturating_add(step);
            needs.tick_baseline(&mut flags, t, ambient, true, true, true);
            executed = step;
            if needs.hunger >= 92 {
                wake_reason = SleepWakeReason::CriticalHunger;
                break;
            }
            if needs.thirst >= 92 {
                wake_reason = SleepWakeReason::CriticalThirst;
                break;
            }
            if needs.warmth <= 12 {
                wake_reason = SleepWakeReason::CriticalCold;
                break;
            }
            if needs.health <= 20 {
                wake_reason = SleepWakeReason::CriticalHealth;
                break;
            }
            if flags.has(ConditionFlags::FEVER) {
                wake_reason = SleepWakeReason::FeverInterrupt;
                break;
            }
        }

        // Advance world clocks, agriculture, freight, weather, and Tier 2 heap in bulk.
        if executed > 0 {
            let prev = self.inhabitant_tick();
            let first = prev.saturating_add(1);
            self.advance_pottery_clock(executed);
            self.life.elapse_outdoors(executed);
            self.sync_weather_clock(prev, self.inhabitant_tick());
            self.receive_freight_since(first, self.inhabitant_tick());
            if prev < self.inhabitant_tick() {
                self.advance_agriculture_since(first, self.inhabitant_tick());
            }
            let end_tick = self.inhabitant_tick();
            if !self.agents.is_empty() {
                self.tiers.fast_forward_tier2(&mut self.agents, end_tick);
                // Apply analytical needs drift to NPCs as well.
                for idx in 1..self.agents.kinematics.len() {
                    if self.agents.kinematics[idx].flags & FLAG_ALIVE == 0 {
                        continue;
                    }
                    let id = AgentId(idx as u32);
                    let mut n = self.agents.needs_of(id);
                    n.advance_analytical(executed, false);
                    self.agents.set_needs(id, n);
                }
            }
        }
        self.agents.set_needs(player_id, needs);
        self.agents.set_conditions(player_id, flags);

        let final_minute_of_day = self.world_clock().minute_of_day;
        let _ = TICKS_PER_WEATHER_DAY;
        SleepFastForwardResult {
            ticks_elapsed: executed,
            wake_reason,
            final_minute_of_day,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WORLD_TICK;

    #[test]
    fn world_clock_does_not_double_increment_day_at_start_minute_boundary() {
        let mut world = Sandbox::new(42);
        world.set_clock_minute_of_day(6 * 60);
        assert_eq!(world.world_clock().day_of_year, 0);
        assert_eq!(world.world_clock().minute_of_day, 360);

        // Advance past midnight (1080 ticks = 18 h -> Day 2 00:00).
        for _ in 0..1080 {
            world.advance_time(WORLD_TICK);
        }
        assert_eq!(world.world_clock().day_of_year, 1);
        assert_eq!(world.world_clock().minute_of_day, 0);

        // Advance through total_ticks = 1440 (Day 2 06:00), where weather.season_day rolls 0 -> 1.
        for _ in 0..360 {
            world.advance_time(WORLD_TICK);
        }
        assert_eq!(world.world_clock().minute_of_day, 360);
        assert_eq!(
            world.world_clock().day_of_year,
            1,
            "day_of_year must stay 1 at Day 2 06:00 rather than double-incrementing to 2"
        );
    }
}
