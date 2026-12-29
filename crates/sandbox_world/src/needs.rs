//! Shared 8-byte `NeedsPacked`, `NeedDeltas`, and `ConditionFlags` across all NPCs and the player (`AgentId(0)`).

#![warn(clippy::unwrap_used)]

use crate::weather::WeatherKind;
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

/// Deterministic input snapshot for live status condition evaluation (`WET`/`COLD`/`SPRAIN`/`CUT`/`FEVER`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConditionTriggerContext {
    pub tick: u64,
    pub stable_id: u64,
    pub weather_kind: WeatherKind,
    pub effective_temp_c_tenths: i16,
    pub sheltered: bool,
    pub has_rain_gear: bool,
    pub has_winter_coat: bool,
    pub heavy_labor: bool,
    pub dirty_restroom_exposure: bool,
    pub medical_treatment: bool,
}

/// Summary of condition bits acquired/cleared and health restored during a condition trigger check.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConditionTriggerOutcome {
    pub acquired_flags: u16,
    pub cleared_flags: u16,
    pub healed_health: u8,
}

#[inline]
fn condition_roll_bp(stable_id: u64, tick: u64, salt: u64) -> u16 {
    let mut x = stable_id.wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ tick.wrapping_mul(0xbf58_476d_1ce4_e5b9)
        ^ salt;
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((x ^ (x >> 31)) % 10_000) as u16
}

/// Free-function wrapper for [`NeedsPacked::evaluate_condition_triggers`].
pub fn evaluate_condition_triggers(
    needs: &mut NeedsPacked,
    flags: &mut ConditionFlags,
    ctx: ConditionTriggerContext,
) -> ConditionTriggerOutcome {
    needs.evaluate_condition_triggers(flags, ctx)
}

impl NeedsPacked {
    // Both baseline integrators and projected trip deadlines use the
    // same awake rates. Sleep doubles the interval between increases.
    pub(crate) const HUNGER_TICKS: u64 = 15;
    const THIRST_TICKS: u64 = 12;
    const HARMFUL: u8 = 95;

    pub(crate) fn hunger_deadline(self) -> u64 {
        u64::from(Self::HARMFUL.saturating_sub(self.hunger)) * Self::HUNGER_TICKS
    }

    pub(crate) fn thirst_deadline(self) -> u64 {
        u64::from(Self::HARMFUL.saturating_sub(self.thirst)) * Self::THIRST_TICKS
    }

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
            if tick.is_multiple_of(2 * Self::HUNGER_TICKS) {
                self.hunger = self.hunger.saturating_add(1).min(100);
            }
            if tick.is_multiple_of(2 * Self::THIRST_TICKS) {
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
            if tick.is_multiple_of(Self::HUNGER_TICKS) {
                self.hunger = self.hunger.saturating_add(1).min(100);
            }
            if tick.is_multiple_of(Self::THIRST_TICKS) {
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
        if tick.is_multiple_of(20)
            && (self.hunger >= Self::HARMFUL || self.thirst >= Self::HARMFUL || self.warmth <= 5)
        {
            self.health = self.health.saturating_sub(1);
            self.morale = self.morale.saturating_sub(1);
        }
    }

    /// Advance one simulation tick using the building's true `effective_indoor_temp_tenths`
    /// (from `Sandbox::effective_indoor_temp_tenths`) so unheated indoor rooms during a power/heat
    /// outage genuinely chill residents instead of clamping sheltered ambient to `18.0°C`.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_baseline_with_indoor_temp(
        &mut self,
        flags: &mut ConditionFlags,
        tick: u64,
        ambient_temp_c_tenths: i16,
        effective_indoor_temp_tenths: i16,
        sheltered: bool,
        sleeping: bool,
        insulated_clothing: bool,
    ) {
        if sleeping {
            if tick.is_multiple_of(2 * Self::HUNGER_TICKS) {
                self.hunger = self.hunger.saturating_add(1).min(100);
            }
            if tick.is_multiple_of(2 * Self::THIRST_TICKS) {
                self.thirst = self.thirst.saturating_add(1).min(100);
            }
            if tick.is_multiple_of(5) {
                self.fatigue = self.fatigue.saturating_sub(2);
            }
            if tick.is_multiple_of(12) {
                self.stress = self.stress.saturating_sub(1);
                if self.hunger < 80 && self.thirst < 80 && !flags.has(ConditionFlags::FEVER) {
                    self.health = self.health.saturating_add(1).min(100);
                }
            }
        } else {
            if tick.is_multiple_of(Self::HUNGER_TICKS) {
                self.hunger = self.hunger.saturating_add(1).min(100);
            }
            if tick.is_multiple_of(Self::THIRST_TICKS) {
                self.thirst = self.thirst.saturating_add(1).min(100);
            }
            if tick.is_multiple_of(14) {
                self.fatigue = self.fatigue.saturating_add(1).min(100);
            }
            if tick.is_multiple_of(30) {
                self.hygiene = self.hygiene.saturating_sub(1);
            }
        }

        // Thermal regulation coupled to real building heating / power state.
        let effective_temp = if sheltered {
            if insulated_clothing && effective_indoor_temp_tenths < 150 {
                effective_indoor_temp_tenths.saturating_add(40)
            } else {
                effective_indoor_temp_tenths
            }
        } else if insulated_clothing {
            ambient_temp_c_tenths.saturating_add(80)
        } else {
            ambient_temp_c_tenths
        };

        if tick.is_multiple_of(6) {
            if effective_temp < 50 {
                let drop = if flags.has(ConditionFlags::WET) { 2 } else { 1 };
                self.warmth = self.warmth.saturating_sub(drop);
            } else if sheltered && effective_temp < 110 {
                if tick.is_multiple_of(12) {
                    let drop = if flags.has(ConditionFlags::WET) { 2 } else { 1 };
                    self.warmth = self.warmth.saturating_sub(drop);
                }
            } else if effective_temp > 300 {
                self.warmth = self.warmth.saturating_add(1).min(100);
            } else if self.warmth < 50 {
                if effective_temp >= 150 || tick.is_multiple_of(12) {
                    self.warmth = self.warmth.saturating_add(1).min(50);
                }
            } else if self.warmth > 50 {
                self.warmth = self.warmth.saturating_sub(1).max(50);
            }
        }

        // Update thermal condition flags.
        if self.warmth <= 15 {
            flags.set(ConditionFlags::COLD, true);
        } else if self.warmth >= 35 {
            flags.set(ConditionFlags::COLD, false);
        }

        // Wet clothes dry only when indoors in a genuinely heated/warm space (>= 15.0°C).
        if flags.has(ConditionFlags::WET)
            && sheltered
            && effective_temp >= 150
            && tick.is_multiple_of(10)
        {
            flags.set(ConditionFlags::WET, false);
        }

        // Critical physiological states & untreated fever drain health and morale.
        if tick.is_multiple_of(20)
            && (self.hunger >= Self::HARMFUL
                || self.thirst >= Self::HARMFUL
                || self.warmth <= 5
                || flags.has(ConditionFlags::FEVER))
        {
            self.health = self.health.saturating_sub(1);
            self.morale = self.morale.saturating_sub(1);
        }
        if tick.is_multiple_of(30)
            && (flags.has(ConditionFlags::CUT) || flags.has(ConditionFlags::SPRAIN))
        {
            self.stress = self.stress.saturating_add(1).min(100);
            self.morale = self.morale.saturating_sub(1);
            if flags.has(ConditionFlags::CUT) && self.hygiene < 40 {
                self.health = self.health.saturating_sub(1);
            }
        }
    }

    /// Apply clinical/medical treatment: cures `FEVER`, `CUT`, and `SPRAIN`, restores health,
    /// lowers stress, and boosts morale. Returns net health points restored.
    pub fn apply_medical_treatment(&mut self, flags: &mut ConditionFlags) -> u8 {
        flags.set(ConditionFlags::FEVER, false);
        flags.set(ConditionFlags::CUT, false);
        flags.set(ConditionFlags::SPRAIN, false);
        let before = self.health;
        self.health = before.saturating_add(35).clamp(75, 100);
        self.stress = self.stress.saturating_sub(12);
        self.morale = self.morale.saturating_add(10).min(100);
        self.health.saturating_sub(before)
    }

    /// Evaluate deterministic live condition transitions (`WET`, `COLD`, `SPRAIN`, `CUT`, `FEVER`)
    /// plus indoor shelter drying/warming and clinical treatment healing.
    pub fn evaluate_condition_triggers(
        &mut self,
        flags: &mut ConditionFlags,
        ctx: ConditionTriggerContext,
    ) -> ConditionTriggerOutcome {
        let before = flags.0;
        let mut healed_health = 0u8;

        // 1. Medical treatment immediately cures illness/injury and restores health.
        if ctx.medical_treatment {
            healed_health = self.apply_medical_treatment(flags);
        }

        // 2. Outdoor Rain/Storm without rain gear sets `WET`.
        if !ctx.sheltered && ctx.weather_kind.is_wet_precipitation() && !ctx.has_rain_gear {
            flags.set(ConditionFlags::WET, true);
            if ctx.weather_kind.is_storm() && ctx.tick.is_multiple_of(10) {
                self.stress = self.stress.saturating_add(1).min(100);
            }
        }

        // 3. Cold / unheated exposure sets `COLD`.
        let thermal_temp = if ctx.has_winter_coat {
            ctx.effective_temp_c_tenths.saturating_add(70)
        } else {
            ctx.effective_temp_c_tenths
        };
        if self.warmth <= 15 || (thermal_temp <= 20 && self.warmth <= 28) {
            flags.set(ConditionFlags::COLD, true);
        }

        // 4. Clean warm indoor shelter dries `WET` and warms away `COLD`.
        if ctx.sheltered && ctx.effective_temp_c_tenths >= 150 {
            if flags.has(ConditionFlags::WET) && ctx.tick.is_multiple_of(10) {
                flags.set(ConditionFlags::WET, false);
            }
            if self.warmth < 50 && ctx.tick.is_multiple_of(6) {
                self.warmth = self.warmth.saturating_add(2).min(50);
            }
            if self.warmth >= 35 {
                flags.set(ConditionFlags::COLD, false);
            }
        }

        // 5. Heavy physical labor + high fatigue carries a small calibrated risk of `SPRAIN`/`CUT`.
        if !ctx.medical_treatment
            && ctx.heavy_labor
            && self.fatigue >= 65
            && ctx.tick.is_multiple_of(30)
        {
            let roll = condition_roll_bp(ctx.stable_id, ctx.tick, 0xA1B2_C3D4);
            let threshold = 60u16.saturating_add(u16::from(self.fatigue.saturating_sub(65)) * 4);
            if roll < threshold / 2 && !flags.has(ConditionFlags::SPRAIN) {
                flags.set(ConditionFlags::SPRAIN, true);
                self.health = self.health.saturating_sub(6);
                self.stress = self.stress.saturating_add(8).min(100);
            } else if roll < threshold && !flags.has(ConditionFlags::CUT) {
                flags.set(ConditionFlags::CUT, true);
                self.health = self.health.saturating_sub(5);
                self.stress = self.stress.saturating_add(6).min(100);
            }
        }

        // 6. Prolonged `WET + COLD` exposure or dirty restroom exposure risks `FEVER`.
        if !ctx.medical_treatment && !flags.has(ConditionFlags::FEVER) {
            if flags.has(ConditionFlags::WET)
                && flags.has(ConditionFlags::COLD)
                && ctx.tick.is_multiple_of(15)
            {
                let roll = condition_roll_bp(ctx.stable_id, ctx.tick, 0xF3E4_1122);
                if roll < 900 {
                    flags.set(ConditionFlags::FEVER, true);
                    self.health = self.health.saturating_sub(8);
                    self.morale = self.morale.saturating_sub(8);
                }
            }
            if ctx.dirty_restroom_exposure {
                self.hygiene = self.hygiene.saturating_sub(6);
                self.stress = self.stress.saturating_add(5).min(100);
                self.morale = self.morale.saturating_sub(4);
                if !flags.has(ConditionFlags::FEVER) {
                    let roll = condition_roll_bp(ctx.stable_id, ctx.tick, 0xD177_9901);
                    let fever_chance = if self.hygiene < 50 { 1_800 } else { 850 };
                    if roll < fever_chance {
                        flags.set(ConditionFlags::FEVER, true);
                        self.health = self.health.saturating_sub(6);
                    }
                }
            }
        }

        let after = flags.0;
        ConditionTriggerOutcome {
            acquired_flags: after & !before,
            cleared_flags: before & !after,
            healed_health,
        }
    }

    /// Analytical catch-up over `elapsed_ticks` (used on Tier 2 -> Tier 1/0 promotion & sleep-skip).
    pub fn advance_analytical(&mut self, elapsed_ticks: u64, sleeping: bool) {
        if elapsed_ticks == 0 {
            return;
        }
        let rate = if sleeping { 2 } else { 1 };
        let hunger_step = Self::HUNGER_TICKS * rate;
        let thirst_step = Self::THIRST_TICKS * rate;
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

/// Compact 1-byte active desire / intent tag shared by player (`AgentId(0)`) and all NPCs.
#[repr(u8)]
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum DesireTag {
    #[default]
    Rest = 0,
    Eat = 1,
    Drink = 2,
    Restroom = 3,
    Wash = 4,
    Work = 5,
    ShopFood = 6,
    ShopToiletry = 7,
    DineOut = 8,
    Entertainment = 9,
    Socialize = 10,
    Commute = 11,
    SeekMedical = 12,
    SeekWarmth = 13,
    RelieveStress = 14,
    DoLaundry = 15,
    BuyApparel = 16,
    AttendSchool = 17,
    VisitLibrary = 18,
    CivicErrand = 19,
    CleanRestroom = 20,
    RepairUtility = 21,
    RestockShelf = 22,
    TreatPatient = 23,
    DispatchFreight = 24,
}

impl DesireTag {
    pub const ALL: [Self; 25] = [
        Self::Rest,
        Self::Eat,
        Self::Drink,
        Self::Restroom,
        Self::Wash,
        Self::Work,
        Self::ShopFood,
        Self::ShopToiletry,
        Self::DineOut,
        Self::Entertainment,
        Self::Socialize,
        Self::Commute,
        Self::SeekMedical,
        Self::SeekWarmth,
        Self::RelieveStress,
        Self::DoLaundry,
        Self::BuyApparel,
        Self::AttendSchool,
        Self::VisitLibrary,
        Self::CivicErrand,
        Self::CleanRestroom,
        Self::RepairUtility,
        Self::RestockShelf,
        Self::TreatPatient,
        Self::DispatchFreight,
    ];

    #[inline]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    #[inline]
    pub const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Rest,
            1 => Self::Eat,
            2 => Self::Drink,
            3 => Self::Restroom,
            4 => Self::Wash,
            5 => Self::Work,
            6 => Self::ShopFood,
            7 => Self::ShopToiletry,
            8 => Self::DineOut,
            9 => Self::Entertainment,
            10 => Self::Socialize,
            11 => Self::Commute,
            12 => Self::SeekMedical,
            13 => Self::SeekWarmth,
            14 => Self::RelieveStress,
            15 => Self::DoLaundry,
            16 => Self::BuyApparel,
            17 => Self::AttendSchool,
            18 => Self::VisitLibrary,
            19 => Self::CivicErrand,
            20 => Self::CleanRestroom,
            21 => Self::RepairUtility,
            22 => Self::RestockShelf,
            23 => Self::TreatPatient,
            24 => Self::DispatchFreight,
            _ => Self::Rest,
        }
    }

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Rest => "Rest",
            Self::Eat => "Eat",
            Self::Drink => "Drink",
            Self::Restroom => "Restroom",
            Self::Wash => "Wash",
            Self::Work => "Work",
            Self::ShopFood => "Shop Food",
            Self::ShopToiletry => "Shop Toiletry",
            Self::DineOut => "Dine Out",
            Self::Entertainment => "Entertainment",
            Self::Socialize => "Socialize",
            Self::Commute => "Commute",
            Self::SeekMedical => "Seek Medical",
            Self::SeekWarmth => "Seek Warmth",
            Self::RelieveStress => "Relieve Stress",
            Self::DoLaundry => "Do Laundry",
            Self::BuyApparel => "Buy Apparel",
            Self::AttendSchool => "Attend School",
            Self::VisitLibrary => "Visit Library",
            Self::CivicErrand => "Civic Errand",
            Self::CleanRestroom => "Clean Restroom",
            Self::RepairUtility => "Repair Utility",
            Self::RestockShelf => "Restock Shelf",
            Self::TreatPatient => "Treat Patient",
            Self::DispatchFreight => "Dispatch Freight",
        }
    }
}

/// Parallel 8-byte packed character drives & desiring state paired 1:1 with `NeedsPacked`
/// in `AgentStore` (keeping `NeedsPacked` strictly 8 bytes for AVX2 SIMD & `SLSAVE01` compat).
///
/// Scale conventions (`0..=100`):
/// - `bladder`: `0` = relieved, `100` = critical urgency (`>= 85` triggers `CriticalBladder`).
/// - `fun`, `social`, `comfort`: `100` = fulfilled/cozy, `0` = bored/lonely/uncomfortable.
/// - `sleep_debt`: `0` = well-rested, `100` = severe cumulative sleep deficit.
/// - `novelty_trace`: `0` = fresh curiosity, `100` = saturated repetition (Derridean drift).
/// - `desire_tag`: `DesireTag` encoded as `u8`.
/// - `drive_flags`: `DRIVE_FLAG_*` bitmask.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterDrivesPacked {
    pub bladder: u8,
    pub fun: u8,
    pub social: u8,
    pub comfort: u8,
    pub sleep_debt: u8,
    pub novelty_trace: u8,
    pub desire_tag: u8,
    pub drive_flags: u8,
}

const _: () = assert!(std::mem::size_of::<CharacterDrivesPacked>() == 8);

impl Default for CharacterDrivesPacked {
    fn default() -> Self {
        Self {
            bladder: 15,
            fun: 70,
            social: 70,
            comfort: 75,
            sleep_debt: 10,
            novelty_trace: 0,
            desire_tag: DesireTag::Rest.as_u8(),
            drive_flags: Self::DRIVE_FLAG_NONE,
        }
    }
}

impl CharacterDrivesPacked {
    pub const BLADDER_CRITICAL_THRESHOLD: u8 = 85;
    pub const BLADDER_HIGH_THRESHOLD: u8 = 65;
    pub(crate) const BLADDER_TICKS: u64 = 5;

    pub(crate) fn bladder_deadline(self) -> u64 {
        u64::from(Self::BLADDER_CRITICAL_THRESHOLD.saturating_sub(self.bladder))
            * Self::BLADDER_TICKS
    }

    pub const DRIVE_FLAG_NONE: u8 = 0;
    pub const DRIVE_FLAG_RESTROOM_URGENT: u8 = 1 << 0;
    pub const DRIVE_FLAG_AT_VENUE: u8 = 1 << 1;
    pub const DRIVE_FLAG_SOCIALIZING: u8 = 1 << 2;
    pub const DRIVE_FLAG_WASHED_HANDS: u8 = 1 << 3;
    pub const DRIVE_FLAG_WORK_SHIFT_ACTIVE: u8 = 1 << 4;
    pub const DRIVE_FLAG_SHOPPING_NEEDED: u8 = 1 << 5;
    pub const DRIVE_FLAG_LAUNDRY_NEEDED: u8 = 1 << 6;
    pub const DRIVE_FLAG_APPAREL_NEEDED: u8 = 1 << 7;

    #[inline]
    pub const fn desire(self) -> DesireTag {
        DesireTag::from_u8(self.desire_tag)
    }

    #[inline]
    pub fn set_desire(&mut self, tag: DesireTag) {
        self.desire_tag = tag.as_u8();
    }

    #[inline]
    pub const fn has_flag(self, flag: u8) -> bool {
        (self.drive_flags & flag) != 0
    }

    #[inline]
    pub fn set_flag(&mut self, flag: u8, active: bool) {
        if active {
            self.drive_flags |= flag;
        } else {
            self.drive_flags &= !flag;
        }
    }

    #[inline]
    pub const fn bladder_critical(self) -> bool {
        self.bladder >= Self::BLADDER_CRITICAL_THRESHOLD
    }

    #[inline]
    pub const fn bladder_urgent(self) -> bool {
        self.bladder >= Self::BLADDER_HIGH_THRESHOLD
    }

    /// Advance one simulation minute (`1` tick) of character drives, bladder, fun, social,
    /// comfort, sleep debt, and Derridean novelty trace decay.
    pub fn tick_drives(
        &mut self,
        tick: u64,
        sleeping: bool,
        working: bool,
        socializing: bool,
        sheltered: bool,
    ) {
        if sleeping {
            if tick.is_multiple_of(16) && self.bladder < 95 {
                self.bladder = self.bladder.saturating_add(1).min(95);
            }
            if tick.is_multiple_of(10) {
                self.sleep_debt = self.sleep_debt.saturating_sub(1);
            }
            if tick.is_multiple_of(60) {
                self.social = self.social.saturating_sub(1);
            }
            if sheltered && tick.is_multiple_of(12) && self.comfort < 85 {
                self.comfort = self.comfort.saturating_add(1).min(85);
            }
        } else {
            if tick.is_multiple_of(Self::BLADDER_TICKS) {
                self.bladder = self.bladder.saturating_add(1).min(100);
            }
            let fun_period = if working { 10 } else { 18 };
            if tick.is_multiple_of(fun_period) {
                self.fun = self.fun.saturating_sub(1);
            }
            if socializing {
                if tick.is_multiple_of(6) {
                    self.social = self.social.saturating_add(1).min(100);
                }
            } else if tick.is_multiple_of(20) {
                self.social = self.social.saturating_sub(1);
            }
            let debt_period = if working { 24 } else { 36 };
            if tick.is_multiple_of(debt_period) {
                self.sleep_debt = self.sleep_debt.saturating_add(1).min(100);
            }
            if sheltered {
                if tick.is_multiple_of(15) && self.comfort < 75 {
                    self.comfort = self.comfort.saturating_add(1).min(75);
                }
            } else if tick.is_multiple_of(12) {
                self.comfort = self.comfort.saturating_sub(1);
            }
        }

        if self.bladder >= 80 && tick.is_multiple_of(8) {
            self.comfort = self.comfort.saturating_sub(1);
        }

        // Derridean repetition trace gently dissipates so venues regain novelty over time.
        if tick.is_multiple_of(30) {
            self.novelty_trace = self.novelty_trace.saturating_sub(1);
        }

        self.set_flag(Self::DRIVE_FLAG_RESTROOM_URGENT, self.bladder_critical());
        self.set_flag(Self::DRIVE_FLAG_WORK_SHIFT_ACTIVE, working && !sleeping);
        self.set_flag(Self::DRIVE_FLAG_SOCIALIZING, socializing && !sleeping);
    }

    /// Analytical catch-up over `elapsed_ticks` (Tier 2 -> Tier 1/0 promotion & sleep-skip).
    pub fn advance_analytical(&mut self, elapsed_ticks: u64, sleeping: bool) {
        if elapsed_ticks == 0 {
            return;
        }
        let novelty_drop = (elapsed_ticks / 30).min(100) as u8;
        self.novelty_trace = self.novelty_trace.saturating_sub(novelty_drop);
        if sleeping {
            let bladder_gain = (elapsed_ticks / 16).min(95) as u8;
            self.bladder = self.bladder.saturating_add(bladder_gain).min(95);
            let debt_rec = (elapsed_ticks / 10).min(100) as u8;
            self.sleep_debt = self.sleep_debt.saturating_sub(debt_rec);
            let soc_loss = (elapsed_ticks / 60).min(100) as u8;
            self.social = self.social.saturating_sub(soc_loss);
        } else {
            let bladder_gain = (elapsed_ticks / Self::BLADDER_TICKS).min(100) as u8;
            self.bladder = self.bladder.saturating_add(bladder_gain).min(100);
            let fun_loss = (elapsed_ticks / 18).min(100) as u8;
            self.fun = self.fun.saturating_sub(fun_loss);
            let soc_loss = (elapsed_ticks / 20).min(100) as u8;
            self.social = self.social.saturating_sub(soc_loss);
            let debt_gain = (elapsed_ticks / 36).min(100) as u8;
            self.sleep_debt = self.sleep_debt.saturating_add(debt_gain).min(100);
        }
        self.set_flag(Self::DRIVE_FLAG_RESTROOM_URGENT, self.bladder_critical());
    }

    pub fn apply_restroom_relief(&mut self) {
        self.bladder = 0;
        self.set_flag(Self::DRIVE_FLAG_RESTROOM_URGENT, false);
        self.set_flag(Self::DRIVE_FLAG_WASHED_HANDS, false);
        self.comfort = self.comfort.saturating_add(12).min(100);
    }

    pub fn apply_wash_hands(&mut self) {
        self.set_flag(Self::DRIVE_FLAG_WASHED_HANDS, true);
        self.comfort = self.comfort.saturating_add(4).min(100);
    }

    pub fn apply_entertainment(&mut self, fun_gain: u8, novelty_bump: u8) {
        self.fun = self.fun.saturating_add(fun_gain).min(100);
        self.novelty_trace = self.novelty_trace.saturating_add(novelty_bump).min(100);
        self.comfort = self.comfort.saturating_add(5).min(100);
    }

    pub fn apply_social(&mut self, social_gain: u8) {
        self.social = self.social.saturating_add(social_gain).min(100);
        self.set_flag(Self::DRIVE_FLAG_SOCIALIZING, true);
    }

    pub fn apply_shower_comfort(&mut self, comfort_gain: u8) {
        self.comfort = self.comfort.saturating_add(comfort_gain).min(100);
    }

    pub fn decay_novelty(&mut self, amount: u8) {
        self.novelty_trace = self.novelty_trace.saturating_sub(amount);
    }

    pub fn record_drink_intake(&mut self, bladder_gain: u8) {
        self.bladder = self.bladder.saturating_add(bladder_gain).min(100);
        if self.bladder_critical() {
            self.set_flag(Self::DRIVE_FLAG_RESTROOM_URGENT, true);
        }
    }

    pub fn record_sleep_recovery(&mut self, debt_relief: u8) {
        self.sleep_debt = self.sleep_debt.saturating_sub(debt_relief);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_drives_and_needs_packed_are_both_strictly_8_bytes() {
        assert_eq!(std::mem::size_of::<NeedsPacked>(), 8);
        assert_eq!(std::mem::size_of::<CharacterDrivesPacked>(), 8);
        let d = CharacterDrivesPacked::default();
        assert_eq!(d.desire(), DesireTag::Rest);
        assert!(!d.bladder_critical());
        assert!(!d.bladder_urgent());
    }

    #[test]
    fn desire_tag_u8_roundtrips_all_variants() {
        for tag in DesireTag::ALL {
            assert_eq!(DesireTag::from_u8(tag.as_u8()), tag);
            assert!(!tag.label().is_empty());
        }
        assert_eq!(DesireTag::from_u8(255), DesireTag::Rest);
    }

    #[test]
    fn drives_tick_restroom_entertainment_social_shower_and_novelty_decay() {
        let mut d = CharacterDrivesPacked::default();
        for tick in 1..=360u64 {
            d.tick_drives(tick, false, true, false, true);
        }
        assert!(
            d.bladder_critical(),
            "6h awake should reach critical bladder"
        );
        assert!(d.has_flag(CharacterDrivesPacked::DRIVE_FLAG_RESTROOM_URGENT));
        assert!(d.fun < 70);
        assert!(d.social < 70);
        assert!(d.sleep_debt > 10);

        d.apply_restroom_relief();
        assert_eq!(d.bladder, 0);
        assert!(!d.bladder_critical());
        assert!(!d.has_flag(CharacterDrivesPacked::DRIVE_FLAG_RESTROOM_URGENT));

        d.apply_wash_hands();
        assert!(d.has_flag(CharacterDrivesPacked::DRIVE_FLAG_WASHED_HANDS));

        let fun_before = d.fun;
        d.apply_entertainment(30, 28);
        assert_eq!(d.fun, fun_before.saturating_add(30).min(100));
        assert_eq!(d.novelty_trace, 28);
        d.decay_novelty(10);
        assert_eq!(d.novelty_trace, 18);

        let soc_before = d.social;
        d.apply_social(25);
        assert_eq!(d.social, soc_before.saturating_add(25).min(100));

        d.comfort = 50;
        d.apply_shower_comfort(20);
        assert_eq!(d.comfort, 70);
    }

    #[test]
    fn indoor_temp_outage_chills_sheltered_residents_while_heated_room_warms_and_dries() {
        let mut outage_needs = NeedsPacked::default();
        let mut outage_flags = ConditionFlags::NONE;
        outage_flags.set(ConditionFlags::WET, true);
        // Unheated building during winter outage (`outdoor = -6.0°C`, `effective_indoor = -4.0°C`).
        for tick in 1..=240u64 {
            outage_needs.tick_baseline_with_indoor_temp(
                &mut outage_flags,
                tick,
                -60,
                -40,
                true,
                false,
                false,
            );
        }
        assert!(
            outage_needs.warmth <= 15,
            "unheated sheltered resident should chill during outage, warmth={}",
            outage_needs.warmth
        );
        assert!(outage_flags.has(ConditionFlags::COLD));
        assert!(
            outage_flags.has(ConditionFlags::WET),
            "wet resident must not dry in a freezing unheated room"
        );

        // Once heating returns (`effective_indoor = 20.0°C`), resident dries and warms cleanly.
        for tick in 241..=480u64 {
            outage_needs.tick_baseline_with_indoor_temp(
                &mut outage_flags,
                tick,
                -60,
                200,
                true,
                false,
                false,
            );
        }
        assert!(!outage_flags.has(ConditionFlags::WET));
        assert!(!outage_flags.has(ConditionFlags::COLD));
        assert!(outage_needs.warmth >= 35);
    }

    #[test]
    fn live_condition_triggers_cover_wet_cold_sprain_cut_fever_and_medical_healing() {
        // 1. Outdoor Rain without rain gear sets WET; with rain gear stays dry.
        let mut dry_needs = NeedsPacked::default();
        let mut dry_flags = ConditionFlags::NONE;
        evaluate_condition_triggers(
            &mut dry_needs,
            &mut dry_flags,
            ConditionTriggerContext {
                tick: 10,
                stable_id: 77,
                weather_kind: WeatherKind::Rain,
                effective_temp_c_tenths: 140,
                sheltered: false,
                has_rain_gear: true,
                ..Default::default()
            },
        );
        assert!(!dry_flags.has(ConditionFlags::WET));

        let mut wet_needs = NeedsPacked::default();
        let mut wet_flags = ConditionFlags::NONE;
        let out_wet = evaluate_condition_triggers(
            &mut wet_needs,
            &mut wet_flags,
            ConditionTriggerContext {
                tick: 10,
                stable_id: 77,
                weather_kind: WeatherKind::Storm,
                effective_temp_c_tenths: 10,
                sheltered: false,
                has_rain_gear: false,
                ..Default::default()
            },
        );
        assert!(wet_flags.has(ConditionFlags::WET));
        assert_ne!(out_wet.acquired_flags & ConditionFlags::WET, 0);

        // 2. Cold exposure sets COLD; prolonged WET+COLD triggers FEVER.
        wet_needs.warmth = 14;
        for step in 1..=120u64 {
            evaluate_condition_triggers(
                &mut wet_needs,
                &mut wet_flags,
                ConditionTriggerContext {
                    tick: step * 15,
                    stable_id: 77,
                    weather_kind: WeatherKind::Storm,
                    effective_temp_c_tenths: -20,
                    sheltered: false,
                    has_rain_gear: false,
                    ..Default::default()
                },
            );
        }
        assert!(wet_flags.has(ConditionFlags::COLD));
        assert!(wet_flags.has(ConditionFlags::FEVER));

        // 3. Heavy physical labor + high fatigue deterministically triggers SPRAIN & CUT across cohort.
        let mut saw_sprain = false;
        let mut saw_cut = false;
        for id in 1..=64u64 {
            let mut n = NeedsPacked {
                fatigue: 85,
                ..NeedsPacked::default()
            };
            let mut f = ConditionFlags::NONE;
            for step in 1..=40u64 {
                n.evaluate_condition_triggers(
                    &mut f,
                    ConditionTriggerContext {
                        tick: step * 30,
                        stable_id: id,
                        weather_kind: WeatherKind::Clear,
                        effective_temp_c_tenths: 200,
                        sheltered: true,
                        heavy_labor: true,
                        ..Default::default()
                    },
                );
            }
            saw_sprain |= f.has(ConditionFlags::SPRAIN);
            saw_cut |= f.has(ConditionFlags::CUT);
        }
        assert!(saw_sprain, "heavy fatigued labor must trigger SPRAIN");
        assert!(saw_cut, "heavy fatigued labor must trigger CUT");

        // 4. Dirty restroom exposure can induce FEVER.
        let mut saw_dirty_fever = false;
        for id in 1..=80u64 {
            let mut n = NeedsPacked {
                hygiene: 35,
                ..NeedsPacked::default()
            };
            let mut f = ConditionFlags::NONE;
            n.evaluate_condition_triggers(
                &mut f,
                ConditionTriggerContext {
                    tick: 120 + id,
                    stable_id: id,
                    weather_kind: WeatherKind::Clear,
                    effective_temp_c_tenths: 200,
                    sheltered: true,
                    dirty_restroom_exposure: true,
                    ..Default::default()
                },
            );
            saw_dirty_fever |= f.has(ConditionFlags::FEVER);
        }
        assert!(saw_dirty_fever, "dirty restroom exposure must risk FEVER");

        // 5. Warm indoor shelter clears WET & COLD, and medical treatment heals FEVER/CUT/SPRAIN.
        let mut sick = NeedsPacked {
            health: 48,
            warmth: 36,
            stress: 60,
            ..NeedsPacked::default()
        };
        let mut sick_flags = ConditionFlags(
            ConditionFlags::WET
                | ConditionFlags::COLD
                | ConditionFlags::FEVER
                | ConditionFlags::CUT
                | ConditionFlags::SPRAIN,
        );
        let heal = sick.evaluate_condition_triggers(
            &mut sick_flags,
            ConditionTriggerContext {
                tick: 600,
                stable_id: 99,
                weather_kind: WeatherKind::Clear,
                effective_temp_c_tenths: 210,
                sheltered: true,
                medical_treatment: true,
                ..Default::default()
            },
        );
        assert!(
            sick_flags.is_empty(),
            "all flags should clear: {sick_flags:?}"
        );
        assert!(heal.healed_health >= 35);
        assert!(sick.health >= 83);
    }
}
