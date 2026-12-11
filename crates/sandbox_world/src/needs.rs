//! Shared 8-byte `NeedsPacked`, `NeedDeltas`, and `ConditionFlags` across all NPCs and the player (`AgentId(0)`).

#![warn(clippy::unwrap_used)]

use serde::{Deserialize, Serialize};

/// 8-byte packed physiological and psychological needs shared by every `Agent` (player + NPCs).
///
/// Scale conventions (`0..=100`):
/// - `hunger`, `thirst`, `fatigue`, `stress`: `0` = satisfied/rested/calm, `100` = critical need.
/// - `warmth`: `50` = comfortable thermal neutral, `0` = freezing/hypothermic, `100` = overheated.
/// - `hygiene`, `health`, `morale`: `100` = clean/healthy/happy, `0` = filthy/critical/despairing.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeedsPacked {
    pub hunger: u8,
    pub thirst: u8,
    pub fatigue: u8,
    pub warmth: u8,
    pub hygiene: u8,
    pub health: u8,
    pub stress: u8,
    pub morale: u8,
}

const _: () = assert!(std::mem::size_of::<NeedsPacked>() == 8);

impl Default for NeedsPacked {
    fn default() -> Self {
        Self {
            hunger: 15,
            thirst: 15,
            fatigue: 10,
            warmth: 50,
            hygiene: 90,
            health: 100,
            stress: 10,
            morale: 75,
        }
    }
}

/// Per-tick signed deltas applied to `NeedsPacked` during atomic actions, sleep, or weather exposure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeedDeltas {
    pub hunger: i8,
    pub thirst: i8,
    pub fatigue: i8,
    pub warmth: i8,
    pub hygiene: i8,
    pub health: i8,
    pub stress: i8,
    pub morale: i8,
}

impl NeedDeltas {
    pub const ZERO: Self = Self {
        hunger: 0,
        thirst: 0,
        fatigue: 0,
        warmth: 0,
        hygiene: 0,
        health: 0,
        stress: 0,
        morale: 0,
    };
}

/// Bitflag status conditions affecting movement, utility scoring, and medical/self-care interrupts.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ConditionFlags(pub u16);

impl ConditionFlags {
    pub const NONE: Self = Self(0);
    pub const COLD: u16 = 1 << 0;
    pub const SPRAIN: u16 = 1 << 1;
    pub const CUT: u16 = 1 << 2;
    pub const FEVER: u16 = 1 << 3;
    pub const WET: u16 = 1 << 4;

    #[inline]
    pub const fn has(self, flag: u16) -> bool {
        (self.0 & flag) != 0
    }

    #[inline]
    pub fn set(&mut self, flag: u16, active: bool) {
        if active {
            self.0 |= flag;
        } else {
            self.0 &= !flag;
        }
    }

    #[inline]
    pub fn clear(&mut self) {
        self.0 = 0;
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn any_medical(self) -> bool {
        (self.0 & (Self::SPRAIN | Self::CUT | Self::FEVER)) != 0
    }

    pub const fn movement_penalty_pct(self) -> u8 {
        let mut p = 0u8;
        if self.has(Self::SPRAIN) {
            p += 30;
        }
        if self.has(Self::FEVER) {
            p += 20;
        }
        if self.has(Self::COLD) {
            p += 15;
        }
        if self.has(Self::WET) {
            p += 5;
        }
        p
    }
}

impl NeedsPacked {
    #[inline]
    fn apply_sat(val: u8, delta: i8) -> u8 {
        if delta >= 0 {
            val.saturating_add(delta as u8).min(100)
        } else {
            val.saturating_sub(delta.unsigned_abs())
        }
    }

    pub fn apply(&mut self, d: NeedDeltas) {
        self.hunger = Self::apply_sat(self.hunger, d.hunger);
        self.thirst = Self::apply_sat(self.thirst, d.thirst);
        self.fatigue = Self::apply_sat(self.fatigue, d.fatigue);
        self.warmth = Self::apply_sat(self.warmth, d.warmth);
        self.hygiene = Self::apply_sat(self.hygiene, d.hygiene);
        self.health = Self::apply_sat(self.health, d.health);
        self.stress = Self::apply_sat(self.stress, d.stress);
        self.morale = Self::apply_sat(self.morale, d.morale);
    }

    /// Advance one world tick (1 simulation minute) of baseline metabolic/thermal drift.
    pub fn tick_baseline(
        &mut self,
        flags: &mut ConditionFlags,
        tick: u64,
        ambient_temp_c_tenths: i16,
        sheltered: bool,
        sleeping: bool,
        insulated_clothing: bool,
    ) {
        // Hunger & thirst rise gently over a 24h cycle (1440 ticks).
        if sleeping {
            if tick.is_multiple_of(30) {
                self.hunger = self.hunger.saturating_add(1).min(100);
            }
            if tick.is_multiple_of(24) {
                self.thirst = self.thirst.saturating_add(1).min(100);
            }
            if tick.is_multiple_of(5) {
                self.fatigue = self.fatigue.saturating_sub(2);
            }
            if tick.is_multiple_of(12) {
                self.stress = self.stress.saturating_sub(1);
                if self.hunger < 80 && self.thirst < 80 {
                    self.health = self.health.saturating_add(1).min(100);
                }
            }
        } else {
            if tick.is_multiple_of(15) {
                self.hunger = self.hunger.saturating_add(1).min(100);
            }
            if tick.is_multiple_of(12) {
                self.thirst = self.thirst.saturating_add(1).min(100);
            }
            if tick.is_multiple_of(14) {
                self.fatigue = self.fatigue.saturating_add(1).min(100);
            }
            if tick.is_multiple_of(30) {
                self.hygiene = self.hygiene.saturating_sub(1);
            }
        }

        // Thermal regulation: indoor shelter buffers cold snaps; cold weather drains warmth unless insulated.
        let effective_temp = if sheltered {
            ambient_temp_c_tenths.max(180)
        } else if insulated_clothing {
            ambient_temp_c_tenths + 80
        } else {
            ambient_temp_c_tenths
        };
        if tick.is_multiple_of(6) {
            if effective_temp < 50 {
                let drop = if flags.has(ConditionFlags::WET) { 2 } else { 1 };
                self.warmth = self.warmth.saturating_sub(drop);
            } else if effective_temp > 300 {
                self.warmth = self.warmth.saturating_add(1).min(100);
            } else if self.warmth < 50 {
                self.warmth = self.warmth.saturating_add(1).min(50);
            } else if self.warmth > 50 {
                self.warmth = self.warmth.saturating_sub(1).max(50);
            }
        }

        // Update condition flags derived from physiological thresholds.
        if self.warmth <= 15 {
            flags.set(ConditionFlags::COLD, true);
        } else if self.warmth >= 35 {
            flags.set(ConditionFlags::COLD, false);
        }

        if flags.has(ConditionFlags::WET) && sheltered && tick.is_multiple_of(10) {
            // Drying off indoors over ~10-20 minutes.
            if effective_temp >= 150 {
                flags.set(ConditionFlags::WET, false);
            }
        }

        // Critical starvation/dehydration/hypothermia damages health.
        if tick.is_multiple_of(20) && (self.hunger >= 95 || self.thirst >= 95 || self.warmth <= 5) {
            self.health = self.health.saturating_sub(1);
            self.morale = self.morale.saturating_sub(1);
        }
    }

    /// Analytical catch-up over `elapsed_ticks` (used on Tier 2 -> Tier 1/0 promotion & sleep-skip).
    pub fn advance_analytical(&mut self, elapsed_ticks: u64, sleeping: bool) {
        if elapsed_ticks == 0 {
            return;
        }
        let hunger_step = if sleeping { 30 } else { 15 };
        let thirst_step = if sleeping { 24 } else { 12 };
        let hunger_gain = (elapsed_ticks / hunger_step).min(100) as u8;
        let thirst_gain = (elapsed_ticks / thirst_step).min(100) as u8;
        self.hunger = self.hunger.saturating_add(hunger_gain).min(100);
        self.thirst = self.thirst.saturating_add(thirst_gain).min(100);
        if sleeping {
            let fatigue_rec = ((elapsed_ticks / 5) * 2).min(100) as u8;
            let stress_rec = (elapsed_ticks / 12).min(100) as u8;
            self.fatigue = self.fatigue.saturating_sub(fatigue_rec);
            self.stress = self.stress.saturating_sub(stress_rec);
            if self.hunger < 80 && self.thirst < 80 {
                let hp_rec = (elapsed_ticks / 12).min(100) as u8;
                self.health = self.health.saturating_add(hp_rec).min(100);
            }
        } else {
            let fatigue_gain = (elapsed_ticks / 14).min(100) as u8;
            let hygiene_loss = (elapsed_ticks / 30).min(100) as u8;
            self.fatigue = self.fatigue.saturating_add(fatigue_gain).min(100);
            self.hygiene = self.hygiene.saturating_sub(hygiene_loss);
        }
    }

    pub const fn has_critical_emergency(self, flags: ConditionFlags) -> bool {
        self.hunger >= 92
            || self.thirst >= 92
            || self.fatigue >= 96
            || self.warmth <= 12
            || self.health <= 20
            || flags.has(ConditionFlags::FEVER)
    }
}
