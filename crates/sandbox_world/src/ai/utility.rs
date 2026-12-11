//! Layer 1 reactive interrupts + Layer 2 `UtilityScorer` with `+25%` commitment hysteresis.

#![warn(clippy::unwrap_used)]

use super::traits::Traits;
use crate::clock::{ShiftTemplate, WorldClock};
use crate::needs::{ConditionFlags, NeedsPacked};
use serde::{Deserialize, Serialize};

/// `+25%` commitment hysteresis (`score * 5 / 4`) preventing AI goal flip-flopping.
pub const COMMITMENT_HYSTERESIS_NUM: i32 = 5;
pub const COMMITMENT_HYSTERESIS_DEN: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmergencyInterrupt {
    CriticalStarvation,
    CriticalDehydration,
    CriticalFatigue,
    Hypothermia,
    MedicalEmergency,
    AlarmTriggered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeisureActivity {
    Gaming,
    Partying,
    Reading,
    Sports,
    Gyms,
    Shopping,
    Karaoke,
    Restaurants,
}

impl LeisureActivity {
    pub const ALL: [Self; 8] = [
        Self::Gaming,
        Self::Partying,
        Self::Reading,
        Self::Sports,
        Self::Gyms,
        Self::Shopping,
        Self::Karaoke,
        Self::Restaurants,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiGoal {
    Idle,
    MorningRoutine,
    PrepareBreakfast,
    EatMeal,
    CommuteToWork,
    WorkShift,
    BlackboardJob(u64),
    EveningLeisure(LeisureActivity),
    BedtimeRoutine,
    Sleep,
    SeekWarmth,
    SeekMedical,
    DrinkWater,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UtilityContext {
    pub clock: WorldClock,
    pub shift: ShiftTemplate,
    pub has_open_blackboard_job: Option<u64>,
    pub pantry_low: bool,
    pub alarm_ringing: bool,
    pub has_workplace: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScoredDecision {
    pub goal: AiGoal,
    pub score: i32,
    pub interrupt: Option<EmergencyInterrupt>,
    pub switched: bool,
}

pub struct UtilityScorer;

impl UtilityScorer {
    /// Layer 1 reactive interrupts check physiological emergencies and alarms before utility scoring.
    pub fn check_layer1_interrupt(
        needs: NeedsPacked,
        conditions: ConditionFlags,
        alarm_ringing: bool,
    ) -> Option<EmergencyInterrupt> {
        if needs.health <= 20 || conditions.has(ConditionFlags::FEVER) {
            Some(EmergencyInterrupt::MedicalEmergency)
        } else if needs.warmth <= 12 {
            Some(EmergencyInterrupt::Hypothermia)
        } else if needs.thirst >= 92 {
            Some(EmergencyInterrupt::CriticalDehydration)
        } else if needs.hunger >= 92 {
            Some(EmergencyInterrupt::CriticalStarvation)
        } else if needs.fatigue >= 96 {
            Some(EmergencyInterrupt::CriticalFatigue)
        } else if alarm_ringing {
            Some(EmergencyInterrupt::AlarmTriggered)
        } else {
            None
        }
    }

    pub fn score_leisure(
        activity: LeisureActivity,
        needs: NeedsPacked,
        traits: Traits,
        pantry_low: bool,
    ) -> i32 {
        let base = 400;
        let morale_need = i32::from(100u8.saturating_sub(needs.morale)) * 2;
        let stress_need = i32::from(needs.stress) * 2;
        match activity {
            LeisureActivity::Gaming => {
                base + morale_need + stress_need + Traits::bonus(traits.curiosity, 120)
                    - Traits::bonus(traits.sociability, 60)
            }
            LeisureActivity::Partying => {
                base + morale_need + Traits::bonus(traits.sociability, 160)
                    - Traits::bonus(traits.frugality, 50)
            }
            LeisureActivity::Reading => {
                base + stress_need
                    + Traits::bonus(traits.curiosity, 140)
                    + Traits::bonus(traits.frugality, 60)
            }
            LeisureActivity::Sports => {
                base + morale_need
                    + Traits::bonus(traits.health_conscious, 130)
                    + Traits::bonus(traits.sociability, 60)
                    - i32::from(needs.fatigue) * 3
            }
            LeisureActivity::Gyms => {
                base + Traits::bonus(traits.health_conscious, 160) + stress_need / 2
                    - i32::from(needs.fatigue) * 3
            }
            LeisureActivity::Shopping => {
                base + if pantry_low { 450 } else { 0 } - Traits::bonus(traits.frugality, 90)
                    + Traits::bonus(traits.sociability, 40)
            }
            LeisureActivity::Karaoke => {
                base + morale_need
                    + Traits::bonus(traits.sociability, 140)
                    + Traits::bonus(traits.night_owl, 80)
            }
            LeisureActivity::Restaurants => {
                base + i32::from(needs.hunger) * 4 + Traits::bonus(traits.sociability, 90)
                    - Traits::bonus(traits.frugality, 130)
            }
        }
    }

    /// Score all candidate goals and apply `+25%` commitment hysteresis to `current_goal`
    /// unless a Layer 1 interrupt forces immediate preemption.
    pub fn select_goal(
        current_goal: AiGoal,
        needs: NeedsPacked,
        conditions: ConditionFlags,
        traits: Traits,
        ctx: UtilityContext,
    ) -> ScoredDecision {
        if let Some(interrupt) = Self::check_layer1_interrupt(needs, conditions, ctx.alarm_ringing)
        {
            let goal = match interrupt {
                EmergencyInterrupt::CriticalStarvation => AiGoal::EatMeal,
                EmergencyInterrupt::CriticalDehydration => AiGoal::DrinkWater,
                EmergencyInterrupt::CriticalFatigue => AiGoal::Sleep,
                EmergencyInterrupt::Hypothermia => AiGoal::SeekWarmth,
                EmergencyInterrupt::MedicalEmergency => AiGoal::SeekMedical,
                EmergencyInterrupt::AlarmTriggered => AiGoal::MorningRoutine,
            };
            return ScoredDecision {
                goal,
                score: 10_000,
                interrupt: Some(interrupt),
                switched: goal != current_goal,
            };
        }

        let m = ctx.clock.minute_of_day;
        let wake_m = ctx.shift.wake_minute();
        let bed_m = ctx.shift.bedtime_minute();
        let is_weekend = ctx.clock.is_weekend();
        let in_work_window = !is_weekend && ctx.has_workplace && ctx.shift.is_work_window(m);
        let in_morning_window = (wake_m..wake_m.saturating_add(90)).contains(&m);
        let in_evening_window = (18 * 60..22 * 60 + 30).contains(&m)
            || (is_weekend && (9 * 60..22 * 60 + 30).contains(&m));
        let near_bedtime = m >= bed_m || m < wake_m;

        let mut candidates: Vec<(AiGoal, i32)> = Vec::with_capacity(14);
        candidates.push((AiGoal::Idle, 100));

        // Hunger / Meal
        let hunger_score = i32::from(needs.hunger) * 11 + if in_morning_window { 220 } else { 0 };
        candidates.push((AiGoal::EatMeal, hunger_score));

        // Thirst
        let thirst_score = i32::from(needs.thirst) * 10;
        candidates.push((AiGoal::DrinkWater, thirst_score));

        // Sleep / Fatigue / Bedtime
        let sleep_score = i32::from(needs.fatigue) * 10
            + if near_bedtime {
                450 - Traits::bonus(traits.night_owl, 80)
            } else {
                0
            };
        candidates.push((AiGoal::Sleep, sleep_score));

        if near_bedtime && needs.fatigue >= 40 {
            candidates.push((
                AiGoal::BedtimeRoutine,
                520 + i32::from(needs.fatigue) * 4 - Traits::bonus(traits.night_owl, 60),
            ));
        }

        // Morning routine
        if in_morning_window {
            let hygiene_need = i32::from(100u8.saturating_sub(needs.hygiene)) * 5;
            candidates.push((
                AiGoal::MorningRoutine,
                600 + hygiene_need + Traits::bonus(traits.health_conscious, 80),
            ));
            candidates.push((AiGoal::PrepareBreakfast, 580 + i32::from(needs.hunger) * 6));
        }

        // Work / Blackboard
        if in_work_window {
            let work_score = 720 + Traits::bonus(traits.industriousness, 120);
            candidates.push((AiGoal::WorkShift, work_score));
            if let Some(ticket_id) = ctx.has_open_blackboard_job {
                candidates.push((AiGoal::BlackboardJob(ticket_id), work_score + 80));
            }
        }

        // Warmth
        if needs.warmth < 30 {
            candidates.push((AiGoal::SeekWarmth, i32::from(50 - needs.warmth) * 18));
        }

        // Medical
        if conditions.any_medical() {
            candidates.push((AiGoal::SeekMedical, 900));
        }

        // Evening & Weekend Leisure across all 8 venues
        if in_evening_window {
            for activity in LeisureActivity::ALL {
                let s = Self::score_leisure(activity, needs, traits, ctx.pantry_low);
                candidates.push((AiGoal::EveningLeisure(activity), s));
            }
        }

        // Apply +25% commitment hysteresis to the active goal!
        let mut best_goal = AiGoal::Idle;
        let mut best_effective = i32::MIN;
        let mut best_raw = 0;

        for (goal, raw_score) in candidates {
            let effective = if goal == current_goal {
                (raw_score * COMMITMENT_HYSTERESIS_NUM) / COMMITMENT_HYSTERESIS_DEN
            } else {
                raw_score
            };
            if effective > best_effective {
                best_effective = effective;
                best_goal = goal;
                best_raw = raw_score;
            }
        }

        ScoredDecision {
            goal: best_goal,
            score: best_raw,
            interrupt: None,
            switched: best_goal != current_goal,
        }
    }
}
