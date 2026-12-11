use serde::{Deserialize, Serialize};

/// Inputs at the observed GameTime multiplier boundary. Host code supplies the
/// original decisions/values for sleep, server fast-forward and slow motion.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TimeMultiplier {
    pub asleep_offline: bool,
    pub lock_fps: i32,
    pub fast_forward_scale: f32,
    pub multiplier: f32,
    pub fps_multiplier: f32,
    pub bias: f32,
    pub per_object: f32,
    pub slow_motion: f32,
}

impl Default for TimeMultiplier {
    fn default() -> Self {
        Self {
            asleep_offline: false,
            lock_fps: 60,
            fast_forward_scale: 1.0,
            multiplier: 1.0,
            fps_multiplier: 1.0,
            bias: 1.0,
            per_object: 1.0,
            slow_motion: 1.0,
        }
    }
}

impl TimeMultiplier {
    pub fn get(&self) -> f32 {
        if self.asleep_offline {
            return 200.0f32 * (30.0f32 / self.lock_fps as f32);
        }
        let mut value = self.fast_forward_scale;
        value *= self.multiplier;
        value *= self.fps_multiplier;
        value *= self.bias;
        value *= self.per_object;
        value *= self.slow_motion;
        value *= 0.8f32;
        value
    }

    pub fn time_delta_from_multiplier(&self, multiplier: f32) -> f32 {
        ((multiplier / 0.8f32) / self.bias) / 60.0f32
    }

    pub fn real_world_seconds_since_last_update(&self) -> f32 {
        0.016_666_668f32 * self.fps_multiplier
    }

    pub fn world_hour_increment(&self, minutes_per_day: f32) -> f32 {
        (((1.0f32 / minutes_per_day) / 60.0f32) * self.get()) / 2.0f32
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ReferenceTimeInputs {
    pub server: bool,
    pub client: bool,
    pub player_present: bool,
    pub all_asleep: bool,
    pub lock_fps: i32,
    pub server_fast: bool,
    pub client_fast: bool,
    pub ingame: bool,
    pub fast_forward: f64,
    pub minutes_per_day: f32,
    pub multiplier: f32,
    pub fps_multiplier: f32,
    pub bias: f32,
    pub per_object: f32,
    pub slow_motion: f32,
    pub time_of_day: f32,
    pub nights: i32,
    pub freeze: bool,
}

impl ReferenceTimeInputs {
    pub fn delta_minutes(&self) -> f32 {
        30.0f32 / self.minutes_per_day
    }

    pub fn multiplier_context(&self) -> TimeMultiplier {
        let fast_forward_scale = if (self.server && self.server_fast)
            || (self.client && self.client_fast && self.ingame)
        {
            self.fast_forward as f32 / self.delta_minutes()
        } else {
            1.0f32
        };
        TimeMultiplier {
            asleep_offline: !self.server && !self.client && self.player_present && self.all_asleep,
            lock_fps: self.lock_fps,
            fast_forward_scale,
            multiplier: self.multiplier,
            fps_multiplier: self.fps_multiplier,
            bias: self.bias,
            per_object: self.per_object,
            slow_motion: self.slow_motion,
        }
    }

    pub fn world_age_hours(&self) -> f64 {
        let mut age = self.nights as f32 * 24.0f32;
        if self.time_of_day >= 7.0f32 {
            age += self.time_of_day - 7.0f32;
        } else {
            age += self.time_of_day + 17.0f32;
        }
        age as f64
    }

    /// This is the isolated time-of-day arithmetic fragment, excluding the
    /// rest of GameTime.update (calendar rollover, events, network and actors).
    pub fn advance_fragment(&self) -> (f32, f32) {
        if self.freeze {
            (0.0, self.time_of_day + 0.0f32)
        } else {
            let increment = self
                .multiplier_context()
                .world_hour_increment(self.minutes_per_day);
            (increment, self.time_of_day + increment)
        }
    }
}
