//! Report 36 (`v26`): Deep 4-Layer Realistic Character Life Simulation Engine.
//!
//! Models interlocking biological, psychological, cognitive, financial, and dyadic social dynamics:
//! 1. **Physiological & Circadian:** 24h alertness phase, cumulative sleep debt, 5h caffeine half-life
//!    with late-day REM disruption, alcohol BAC clearance, glycemic nutrition stability, immunity.
//! 2. **Psychological & OCEAN Personality:** Big-Five traits (`OCEAN`), emotional valence/arousal
//!    inertia, and chronic allostatic work burnout that requires genuine multi-day rest to heal.
//! 3. **Deliberate Skill Mastery, Flow State, Habits & Episodic Memory:** Skill curves (`0..100`)
//!    with challenge-matched flow bonuses, habit willpower reduction, and salient memory traces.
//! 4. **Household Economics & Dyadic Relationships:** Shift wages, weekly rent, savings cushion,
//!    financial stress, and peer/family bonds deepened by shared meals & repaired after stress.

use crate::empirical_calibration::CalibratedResidentProfile;
use serde::Serialize;
use std::collections::BTreeMap;

/// Default bounded capacity for salience-compacted Bergsonian episodic memories per character.
pub const DEFAULT_EPISODIC_MEMORY_CAP: usize = 16;

/// Immutable Big-Five personality profile (`0.0..=1.0` per axis).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct OceanTraits {
    pub openness: f32,
    pub conscientiousness: f32,
    pub extraversion: f32,
    pub agreeableness: f32,
    pub neuroticism: f32,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum SkillDomain {
    CulinaryCraft,
    Hospitality,
    ArchitectureDesign,
    HomeCooking,
    FinancialLiteracy,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EpisodicMemory {
    pub day: u16,
    pub tag: &'static str,
    pub valence: f32, // -1.0..+1.0
    pub salience: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RelationshipBond {
    pub peer_name: &'static str,
    pub trust_01: f32,
    pub warmth_01: f32,
    pub friction_01: f32,
    pub shared_meals: u16,
}

/// Complete 4-layer deep character life state.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DeepCharacterState {
    pub name: &'static str,
    pub vocation: &'static str,
    pub ocean: OceanTraits,
    // Layer 1: Physiology & Circadian Homeostasis
    pub sleep_debt_hours: f32,
    pub caffeine_mg: f32,
    pub bac_hp: u16,
    pub glycemic_stability_01: f32,
    pub immune_reserve_01: f32,
    pub sick_days_remaining: u8,
    // Layer 2: Affect & Chronic Allostatic Burnout
    pub mood_valence: f32, // -1.0..+1.0
    pub burnout_01: f32,
    // Layer 3: Mastery, Habits & Episodic Memory
    pub skills: BTreeMap<SkillDomain, f32>,
    pub weekday_habit_strength_01: f32,
    pub flow_sessions_logged: u16,
    pub memories: Vec<EpisodicMemory>,
    // Layer 4: Household Economics & Relationships
    pub savings_cents: i64,
    pub weekly_rent_cents: i64,
    pub financial_stress_01: f32,
    pub relationships: Vec<RelationshipBond>,
}

/// Single day's structured lived experience fed into the 4-layer character integrator.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DailyLifeSchedule {
    pub work_hours: f32,
    pub work_stress_01: f32,
    pub task_difficulty_0_100: f32,
    pub primary_skill: SkillDomain,
    pub hourly_wage_cents: i64,
    pub sleep_hours: f32,
    pub morning_caffeine_mg: f32,
    pub evening_caffeine_mg: f32,
    pub alcoholic_drinks_tenths: u16,
    pub whole_food_quality_01: f32,
    pub dining_and_grocery_spend_cents: i64,
    pub shared_meal_with_peer_idx: Option<usize>,
    pub restorative_leisure_hours: f32,
    pub is_thermal_spa_or_holiday: bool,
    pub cold_exposure_01: f32,
}

impl DeepCharacterState {
    /// Construct a deep 4-layer character directly from a 5D IPF + 7D Copula calibrated profile.
    pub fn from_calibrated_profile(
        name: &'static str,
        vocation: &'static str,
        profile: &CalibratedResidentProfile,
    ) -> Self {
        let weekly_income_cents = ((profile.annual_income_usd * 100.0) / 52.0).round() as i64;
        let weekly_rent_cents =
            ((weekly_income_cents as f32) * profile.housing_share).round() as i64;
        let init_weeks =
            2.0 + (profile.income_quintile as f32) * 1.5 + profile.ocean.conscientiousness * 2.0;
        let savings_cents = ((weekly_rent_cents as f32) * init_weeks).round() as i64;

        Self {
            name,
            vocation,
            ocean: profile.ocean,
            sleep_debt_hours: 1.0 + profile.ocean.neuroticism * 1.2,
            caffeine_mg: 0.0,
            bac_hp: 0,
            glycemic_stability_01: 0.78,
            immune_reserve_01: 0.86,
            sick_days_remaining: 0,
            mood_valence: (0.30 - profile.ocean.neuroticism * 0.25).clamp(-1.0, 1.0),
            burnout_01: (0.14 + profile.ocean.neuroticism * 0.18).clamp(0.0, 1.0),
            skills: BTreeMap::from([
                (
                    SkillDomain::HomeCooking,
                    35.0 + profile.ocean.conscientiousness * 25.0,
                ),
                (
                    SkillDomain::FinancialLiteracy,
                    35.0 + (profile.income_quintile as f32) * 9.0,
                ),
            ]),
            weekday_habit_strength_01: (0.45 + profile.ocean.conscientiousness * 0.35)
                .clamp(0.1, 0.95),
            flow_sessions_logged: 0,
            memories: Vec::with_capacity(DEFAULT_EPISODIC_MEMORY_CAP),
            savings_cents,
            weekly_rent_cents: weekly_rent_cents.max(15_000),
            financial_stress_01: 0.08,
            relationships: vec![RelationshipBond {
                peer_name: "Household_ClosePeer",
                trust_01: (0.55 + profile.ocean.agreeableness * 0.28).clamp(0.1, 1.0),
                warmth_01: (0.55 + profile.ocean.agreeableness * 0.25).clamp(0.1, 1.0),
                friction_01: (0.10 + profile.ocean.neuroticism * 0.14).clamp(0.0, 1.0),
                shared_meals: 2,
            }],
        }
    }

    /// Push an episodic memory using bounded salience-compacted Bergsonian retention:
    /// deduplicates matching tags and evicts the lowest-salience slot when at `max_slots`.
    pub fn push_memory_bounded(&mut self, mem: EpisodicMemory, max_slots: usize) {
        let cap = max_slots.max(1);
        if let Some(existing) = self.memories.iter_mut().find(|m| m.tag == mem.tag) {
            if mem.salience >= existing.salience {
                *existing = mem;
            }
            return;
        }
        if self.memories.len() < cap {
            self.memories.push(mem);
            return;
        }
        if let Some((min_idx, min_mem)) = self
            .memories
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.salience.total_cmp(&b.1.salience))
            && mem.salience > min_mem.salience
        {
            self.memories[min_idx] = mem;
        }
    }

    /// Compute realistic bedtime sleep efficiency (`0.52..1.0`) penalized by residual evening
    /// caffeine (5h half-life) and heavy bedtime alcohol!
    pub fn sleep_efficiency_01(evening_caffeine_mg: f32, alcoholic_drinks_tenths: u16) -> f32 {
        Self::sleep_efficiency_with_tolerance(evening_caffeine_mg, 0.0, alcoholic_drinks_tenths)
    }

    /// Pharmacologically realistic bedtime sleep efficiency incorporating habitual adenosine
    /// receptor tolerance (`habitual_tolerance_mg`, e.g. `55.0` mg residual for regular daytime
    /// coffee drinkers) so habitual intake does not cause artificial chronic sleep-debt runaway.
    pub fn sleep_efficiency_with_tolerance(
        evening_caffeine_mg: f32,
        habitual_tolerance_mg: f32,
        alcoholic_drinks_tenths: u16,
    ) -> f32 {
        // 4 hours between 19:00 coffee and 23:00 sleep -> 0.5^(4/5) = 0.574 residual caffeine!
        let residual_caff = evening_caffeine_mg * 0.5_f32.powf(4.0 / 5.0);
        let excess_caff = (residual_caff - habitual_tolerance_mg.max(0.0)).max(0.0);
        let caff_penalty = (excess_caff / 300.0).clamp(0.0, 0.34);
        let alc_penalty = if alcoholic_drinks_tenths >= 25 {
            0.14
        } else if alcoholic_drinks_tenths >= 15 {
            0.06
        } else {
            0.0
        };
        (1.0 - caff_penalty - alc_penalty).clamp(0.52, 1.0)
    }

    /// Advance one full 24-hour lived day across all 4 interlocking character layers!
    pub fn simulate_day(&mut self, day: u16, sched: DailyLifeSchedule) {
        self.simulate_day_personalized(day, sched, 7.8, 0.0);
    }

    /// Advance one full 24-hour lived day with personalized NHANES `personal_sleep_need_h`,
    /// habitual caffeine tolerance (`habitual_caffeine_tolerance_mg`), and bounded episodic memory!
    pub fn simulate_day_personalized(
        &mut self,
        day: u16,
        sched: DailyLifeSchedule,
        personal_sleep_need_h: f32,
        habitual_caffeine_tolerance_mg: f32,
    ) {
        // --- LAYER 1: Physiology, Circadian Sleep Debt, Caffeine, Alcohol & Immunity ---
        // Morning caffeine clears across ~15h (`0.5^3 = 0.125`), evening lingers strongly!
        self.caffeine_mg = self.caffeine_mg * 0.04
            + sched.morning_caffeine_mg * 0.125
            + sched.evening_caffeine_mg * 0.574;
        let sleep_eff = Self::sleep_efficiency_with_tolerance(
            sched.evening_caffeine_mg,
            habitual_caffeine_tolerance_mg,
            sched.alcoholic_drinks_tenths,
        );
        let effective_sleep = sched.sleep_hours * sleep_eff;
        let sleep_delta = personal_sleep_need_h.clamp(5.5, 9.8) - effective_sleep;
        self.sleep_debt_hours = (self.sleep_debt_hours + sleep_delta).clamp(0.0, 22.0);
        // Overnight alcohol clearance (`-15 hp/hr` over sleep hours).
        let peak_bac = (sched.alcoholic_drinks_tenths as u32 * 24) / 10;
        self.bac_hp = peak_bac.saturating_sub((sched.sleep_hours * 15.0) as u32) as u16;
        self.glycemic_stability_01 = (self.glycemic_stability_01 * 0.35
            + sched.whole_food_quality_01 * 0.65)
            .clamp(0.15, 1.0);

        // Immune reserve erodes under compounded sleep debt + stress + cold exposure.
        let immune_drain = (self.sleep_debt_hours / 36.0) * 0.12
            + sched.cold_exposure_01 * 0.08
            + self.burnout_01 * 0.05;
        let immune_gain = if effective_sleep >= personal_sleep_need_h - 0.6
            && sched.whole_food_quality_01 >= 0.72
        {
            0.09
        } else {
            0.02
        };
        self.immune_reserve_01 =
            (self.immune_reserve_01 + immune_gain - immune_drain).clamp(0.10, 1.0);
        if self.sick_days_remaining > 0 {
            self.sick_days_remaining -= 1;
            self.immune_reserve_01 = (self.immune_reserve_01 + 0.10).min(1.0);
        } else if self.immune_reserve_01 < 0.32 {
            self.sick_days_remaining = 2;
            self.push_memory_bounded(
                EpisodicMemory {
                    day,
                    tag: "CaughtFluFromExhaustion",
                    valence: -0.65,
                    salience: 0.75,
                },
                DEFAULT_EPISODIC_MEMORY_CAP,
            );
        }

        // --- LAYER 4a: Household Economics (Wages, Rent & Financial Stress) ---
        let overtime = (sched.work_hours - 8.0).max(0.0);
        let regular = sched.work_hours.min(8.0);
        let day_income =
            ((regular + overtime * 1.5) * sched.hourly_wage_cents as f32).round() as i64;
        let rent_due = if day.is_multiple_of(7) {
            self.weekly_rent_cents
        } else {
            0
        };
        self.savings_cents += day_income - sched.dining_and_grocery_spend_cents - rent_due;
        let rent_buffer =
            (self.savings_cents as f32) / (self.weekly_rent_cents.max(1) as f32 * 2.0);
        self.financial_stress_01 = (1.0 - rent_buffer.clamp(0.0, 1.0)) * 0.85;

        // --- LAYER 2: OCEAN-Modulated Burnout & Affect Inertia ---
        let neuro_amp = 0.75 + self.ocean.neuroticism * 0.55;
        let burnout_push = if sched.work_hours > 8.5 {
            ((sched.work_hours - 8.0) * 0.014 + sched.work_stress_01 * 0.055) * neuro_amp
        } else {
            sched.work_stress_01 * 0.018 * neuro_amp
        } + self.financial_stress_01 * 0.022;

        // Genuine multi-day restorative leisure (especially Alpine Thermal Spa / holiday) heals burnout!
        let introversion_spa_bonus = if sched.is_thermal_spa_or_holiday {
            0.095 + (1.0 - self.ocean.extraversion) * 0.025
        } else {
            0.0
        };
        let burnout_heal = sched.restorative_leisure_hours * 0.015
            + introversion_spa_bonus
            + if effective_sleep >= 7.6 { 0.020 } else { 0.0 };
        self.burnout_01 = (self.burnout_01 + burnout_push - burnout_heal).clamp(0.0, 1.0);

        // --- LAYER 3: Deliberate Skill Mastery, Flow State & Habits ---
        let skill_val = self.skills.entry(sched.primary_skill).or_insert(20.0);
        if sched.work_hours >= 2.0 {
            let gap = (sched.task_difficulty_0_100 - *skill_val).abs();
            let in_flow = gap <= 16.0 && self.burnout_01 < 0.65 && self.sleep_debt_hours < 7.0;
            let diminishing = ((100.0 - *skill_val) / 100.0).max(0.12);
            let gain = sched.work_hours
                * 0.14
                * diminishing
                * (0.85 + self.ocean.conscientiousness * 0.35)
                * if in_flow { 1.45 } else { 1.0 };
            *skill_val = (*skill_val + gain).min(100.0);
            if in_flow {
                self.flow_sessions_logged += 1;
            }
        }
        // Consistent weekday schedules reinforce durable automatic habits.
        if sched.whole_food_quality_01 >= 0.70 && effective_sleep >= 6.8 {
            self.weekday_habit_strength_01 = (self.weekday_habit_strength_01
                + 0.028 * (0.7 + self.ocean.conscientiousness * 0.6))
                .min(1.0);
        } else {
            self.weekday_habit_strength_01 = (self.weekday_habit_strength_01 - 0.018).max(0.10);
        }

        // --- LAYER 4b: Dyadic Relationships & Salient Episodic Memories ---
        if let Some(peer_idx) = sched.shared_meal_with_peer_idx
            && let Some(bond) = self.relationships.get_mut(peer_idx)
        {
            bond.shared_meals += 1;
            bond.warmth_01 = (bond.warmth_01 + 0.045 + self.ocean.agreeableness * 0.02).min(1.0);
            bond.trust_01 = (bond.trust_01 + 0.032).min(1.0);
            bond.friction_01 = (bond.friction_01 - 0.08).max(0.0);
        }
        // High burnout without shared meals leaks workplace friction onto close coworkers.
        if self.burnout_01 >= 0.72
            && sched.shared_meal_with_peer_idx.is_none()
            && let Some(bond) = self.relationships.first_mut()
        {
            bond.friction_01 = (bond.friction_01 + 0.06).min(1.0);
        }

        let social_boost = if sched.shared_meal_with_peer_idx.is_some() {
            0.14 + self.ocean.extraversion * 0.12
        } else {
            0.0
        };
        let target_valence = (0.35
            + social_boost
            + if sched.is_thermal_spa_or_holiday {
                0.36
            } else {
                0.0
            }
            + (self.glycemic_stability_01 - 0.5) * 0.25
            - self.burnout_01 * 0.72
            - (self.sleep_debt_hours / 20.0) * 0.35
            - self.financial_stress_01 * 0.30)
            .clamp(-1.0, 1.0);
        // Emotional inertia: mood shifts smoothly rather than snapping artificially.
        self.mood_valence = (self.mood_valence * 0.62 + target_valence * 0.38).clamp(-1.0, 1.0);

        if sched.is_thermal_spa_or_holiday && day.is_multiple_of(2) {
            self.push_memory_bounded(
                EpisodicMemory {
                    day,
                    tag: "AlpineCastleThermalSpaRenewal",
                    valence: 0.90,
                    salience: 0.92,
                },
                DEFAULT_EPISODIC_MEMORY_CAP,
            );
        } else if sched.shared_meal_with_peer_idx.is_some()
            && sched.whole_food_quality_01 >= 0.88
            && day.is_multiple_of(7)
        {
            self.push_memory_bounded(
                EpisodicMemory {
                    day,
                    tag: "TranscendentSundayFamilySupper",
                    valence: 0.84,
                    salience: 0.85,
                },
                DEFAULT_EPISODIC_MEMORY_CAP,
            );
        }
    }

    /// Encode longitudinal `sleep_debt_hours` (`0..=22h`) into packed `0..=100` `CharacterDrivesPacked::sleep_debt`.
    pub fn sleep_debt_u8(&self) -> u8 {
        ((self.sleep_debt_hours / 16.0).clamp(0.0, 1.0) * 100.0).round() as u8
    }

    /// Synchronize packed `CharacterDrivesPacked` (`sleep_debt`, `comfort`, `fun`, `social`)
    /// from this deep 4-layer longitudinal character snapshot.
    pub fn sync_drives_from_deep_state(&self, drives: &mut crate::needs::CharacterDrivesPacked) {
        drives.sleep_debt = self.sleep_debt_u8();
        let comfort = ((0.85 - self.burnout_01 * 0.45 - self.financial_stress_01 * 0.25)
            .clamp(0.10, 1.0)
            * 100.0)
            .round() as u8;
        drives.comfort = comfort;
        let fun = ((0.55 + self.mood_valence * 0.35 - self.burnout_01 * 0.25).clamp(0.05, 1.0)
            * 100.0)
            .round() as u8;
        drives.fun = fun;
        if let Some(bond) = self.relationships.first() {
            drives.social = ((bond.warmth_01 * 0.75 + (1.0 - bond.friction_01) * 0.25)
                .clamp(0.05, 1.0)
                * 100.0)
                .round() as u8;
        }
    }

    /// Feed live `NeedsPacked` + `CharacterDrivesPacked` back into longitudinal deep state
    /// so everyday lived routine actions shape mood, sleep debt, and allostatic burnout.
    pub fn apply_live_drives_feedback(
        &mut self,
        needs: crate::needs::NeedsPacked,
        drives: crate::needs::CharacterDrivesPacked,
    ) {
        let live_debt_h = (f32::from(drives.sleep_debt) / 100.0) * 16.0;
        self.sleep_debt_hours = (self.sleep_debt_hours * 0.7 + live_debt_h * 0.3).clamp(0.0, 22.0);
        let live_mood =
            ((f32::from(needs.morale) + f32::from(drives.fun) + f32::from(drives.social)) / 150.0
                - 1.0)
                .clamp(-1.0, 1.0);
        self.mood_valence = (self.mood_valence * 0.75 + live_mood * 0.25).clamp(-1.0, 1.0);
        if needs.stress >= 70 && drives.fun <= 30 {
            self.burnout_01 = (self.burnout_01 + 0.02).min(1.0);
        } else if drives.fun >= 75 && drives.comfort >= 75 {
            self.burnout_01 = (self.burnout_01 - 0.02).max(0.0);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LongitudinalCohortReport {
    pub days_simulated: u16,
    pub chef_carmen: DeepCharacterState,
    pub commuter_maya: DeepCharacterState,
    pub architect_julian: DeepCharacterState,
    pub julian_initial_burnout: f32,
    pub julian_final_burnout: f32,
}

/// Simulate 28 days (4 full weeks) across 3 contrasting deep real-life character archetypes!
pub fn simulate_28_day_character_lives() -> LongitudinalCohortReport {
    let mut carmen = DeepCharacterState {
        name: "Carmen_SousChef",
        vocation: "The Bear Brigade Sous Chef",
        ocean: OceanTraits {
            openness: 0.92,
            conscientiousness: 0.94,
            extraversion: 0.42,
            agreeableness: 0.58,
            neuroticism: 0.78,
        },
        sleep_debt_hours: 3.0,
        caffeine_mg: 0.0,
        bac_hp: 0,
        glycemic_stability_01: 0.72,
        immune_reserve_01: 0.84,
        sick_days_remaining: 0,
        mood_valence: 0.15,
        burnout_01: 0.32,
        skills: BTreeMap::from([
            (SkillDomain::CulinaryCraft, 70.0),
            (SkillDomain::Hospitality, 58.0),
        ]),
        weekday_habit_strength_01: 0.65,
        flow_sessions_logged: 0,
        memories: Vec::new(),
        savings_cents: 240_000,
        weekly_rent_cents: 42_000,
        financial_stress_01: 0.0,
        relationships: vec![RelationshipBond {
            peer_name: "Sydney_ChefDeCuisine",
            trust_01: 0.68,
            warmth_01: 0.62,
            friction_01: 0.24,
            shared_meals: 2,
        }],
    };

    let mut maya = DeepCharacterState {
        name: "Maya_BalancedCommuter",
        vocation: "Civic Planner & Home Cook",
        ocean: OceanTraits {
            openness: 0.74,
            conscientiousness: 0.82,
            extraversion: 0.68,
            agreeableness: 0.84,
            neuroticism: 0.28,
        },
        sleep_debt_hours: 0.5,
        caffeine_mg: 0.0,
        bac_hp: 0,
        glycemic_stability_01: 0.85,
        immune_reserve_01: 0.92,
        sick_days_remaining: 0,
        mood_valence: 0.48,
        burnout_01: 0.12,
        skills: BTreeMap::from([
            (SkillDomain::HomeCooking, 52.0),
            (SkillDomain::FinancialLiteracy, 70.0),
        ]),
        weekday_habit_strength_01: 0.70,
        flow_sessions_logged: 0,
        memories: Vec::new(),
        savings_cents: 450_000,
        weekly_rent_cents: 38_000,
        financial_stress_01: 0.0,
        relationships: vec![RelationshipBond {
            peer_name: "Elena_Partner",
            trust_01: 0.82,
            warmth_01: 0.85,
            friction_01: 0.05,
            shared_meals: 10,
        }],
    };

    let julian_initial_burnout = 0.80_f32;
    let mut julian = DeepCharacterState {
        name: "Julian_ArchitectOnHoliday",
        vocation: "Heritage Architect",
        ocean: OceanTraits {
            openness: 0.88,
            conscientiousness: 0.80,
            extraversion: 0.34,
            agreeableness: 0.70,
            neuroticism: 0.58,
        },
        sleep_debt_hours: 9.5,
        caffeine_mg: 120.0,
        bac_hp: 0,
        glycemic_stability_01: 0.55,
        immune_reserve_01: 0.62,
        sick_days_remaining: 0,
        mood_valence: -0.35,
        burnout_01: julian_initial_burnout,
        skills: BTreeMap::from([(SkillDomain::ArchitectureDesign, 76.0)]),
        weekday_habit_strength_01: 0.50,
        flow_sessions_logged: 0,
        memories: Vec::new(),
        savings_cents: 920_000,
        weekly_rent_cents: 52_000,
        financial_stress_01: 0.0,
        relationships: vec![RelationshipBond {
            peer_name: "Claire_Spouse",
            trust_01: 0.78,
            warmth_01: 0.72,
            friction_01: 0.22,
            shared_meals: 4,
        }],
    };

    for day in 1..=28_u16 {
        let dow = (day - 1) % 7; // 0=Mon .. 6=Sun

        // Carmen: intense 10.5h brigade Tue-Sat + Family Meal repair + Sun/Mon recovery.
        let carmen_sched = if dow == 0 || dow == 6 {
            DailyLifeSchedule {
                work_hours: 0.0,
                work_stress_01: 0.05,
                task_difficulty_0_100: 60.0,
                primary_skill: SkillDomain::CulinaryCraft,
                hourly_wage_cents: 3_600,
                sleep_hours: 8.6,
                morning_caffeine_mg: 95.0,
                evening_caffeine_mg: 0.0,
                alcoholic_drinks_tenths: 0,
                whole_food_quality_01: 0.90,
                dining_and_grocery_spend_cents: 2_800,
                shared_meal_with_peer_idx: Some(0),
                restorative_leisure_hours: 4.5,
                is_thermal_spa_or_holiday: false,
                cold_exposure_01: 0.05,
            }
        } else {
            DailyLifeSchedule {
                work_hours: 10.5,
                work_stress_01: if dow >= 4 { 0.80 } else { 0.56 },
                task_difficulty_0_100: 78.0,
                primary_skill: SkillDomain::CulinaryCraft,
                hourly_wage_cents: 3_600,
                sleep_hours: if dow >= 4 { 6.8 } else { 7.5 },
                morning_caffeine_mg: 160.0,
                evening_caffeine_mg: if dow == 4 { 75.0 } else { 0.0 }, // Friday night espresso!
                alcoholic_drinks_tenths: 0,
                whole_food_quality_01: 0.82, // Pre-shift Family Meal bucatini keeps nutrition solid!
                dining_and_grocery_spend_cents: 1_900,
                shared_meal_with_peer_idx: if dow == 2 || dow == 5 { Some(0) } else { None },
                restorative_leisure_hours: 1.0,
                is_thermal_spa_or_holiday: false,
                cold_exposure_01: 0.10,
            }
        };
        carmen.simulate_day(day, carmen_sched);

        // Maya: balanced 8h weekday routine, strong home cooking & Sunday family roast.
        let maya_sched = DailyLifeSchedule {
            work_hours: if dow < 5 { 8.0 } else { 0.0 },
            work_stress_01: if dow < 5 { 0.28 } else { 0.05 },
            task_difficulty_0_100: 56.0,
            primary_skill: SkillDomain::HomeCooking,
            hourly_wage_cents: 3_400,
            sleep_hours: if dow < 5 { 7.8 } else { 8.5 },
            morning_caffeine_mg: 110.0,
            evening_caffeine_mg: 0.0,
            alcoholic_drinks_tenths: if dow == 5 { 11 } else { 0 },
            whole_food_quality_01: 0.90,
            dining_and_grocery_spend_cents: if dow == 5 { 5_400 } else { 2_200 },
            shared_meal_with_peer_idx: if dow >= 4 { Some(0) } else { None },
            restorative_leisure_hours: if dow < 5 { 2.0 } else { 5.0 },
            is_thermal_spa_or_holiday: false,
            cold_exposure_01: 0.05,
        };
        maya.simulate_day(day, maya_sched);

        // Julian: Days 1-7 Alpine Castle Heritage Hotel thermal-spa holiday, then sane 7.5h return!
        let on_castle_holiday = day <= 7;
        let julian_sched = if on_castle_holiday {
            DailyLifeSchedule {
                work_hours: 0.0,
                work_stress_01: 0.0,
                task_difficulty_0_100: 72.0,
                primary_skill: SkillDomain::ArchitectureDesign,
                hourly_wage_cents: 5_500,
                sleep_hours: 9.0,
                morning_caffeine_mg: 80.0,
                evening_caffeine_mg: 0.0,
                alcoholic_drinks_tenths: if day.is_multiple_of(2) { 11 } else { 0 },
                whole_food_quality_01: 0.94,
                dining_and_grocery_spend_cents: 9_500,
                shared_meal_with_peer_idx: Some(0),
                restorative_leisure_hours: 6.5,
                is_thermal_spa_or_holiday: true,
                cold_exposure_01: 0.08,
            }
        } else {
            DailyLifeSchedule {
                work_hours: if dow < 5 { 7.5 } else { 0.0 },
                work_stress_01: if dow < 5 { 0.25 } else { 0.05 },
                task_difficulty_0_100: 78.0,
                primary_skill: SkillDomain::ArchitectureDesign,
                hourly_wage_cents: 5_500,
                sleep_hours: 8.1,
                morning_caffeine_mg: 90.0,
                evening_caffeine_mg: 0.0,
                alcoholic_drinks_tenths: 0,
                whole_food_quality_01: 0.86,
                dining_and_grocery_spend_cents: 2_600,
                shared_meal_with_peer_idx: if dow >= 5 { Some(0) } else { None },
                restorative_leisure_hours: if dow < 5 { 2.5 } else { 5.0 },
                is_thermal_spa_or_holiday: false,
                cold_exposure_01: 0.05,
            }
        };
        julian.simulate_day(day, julian_sched);
    }

    let julian_final_burnout = julian.burnout_01;
    LongitudinalCohortReport {
        days_simulated: 28,
        chef_carmen: carmen,
        commuter_maya: maya,
        architect_julian: julian,
        julian_initial_burnout,
        julian_final_burnout,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evening_caffeine_reduces_sleep_efficiency_via_biological_half_life() {
        let clean = DeepCharacterState::sleep_efficiency_01(0.0, 0);
        let late_espresso = DeepCharacterState::sleep_efficiency_01(180.0, 0);
        let heavy_drink = DeepCharacterState::sleep_efficiency_01(0.0, 30);
        assert!((clean - 1.0).abs() < 1e-4);
        assert!(late_espresso < 0.72, "late caffeine eff={late_espresso}");
        assert!(heavy_drink < 0.90, "heavy drink eff={heavy_drink}");
    }

    #[test]
    fn longitudinal_28_day_lives_demonstrate_mastery_habits_and_castle_holiday_burnout_healing() {
        let rep = simulate_28_day_character_lives();
        assert_eq!(rep.days_simulated, 28);

        // 1. Carmen pushes CulinaryCraft mastery above 75 via flow-state deliberate practice!
        let carmen_skill = *rep
            .chef_carmen
            .skills
            .get(&SkillDomain::CulinaryCraft)
            .expect("culinary skill");
        assert!(
            carmen_skill > 75.0,
            "Expected Carmen culinary mastery > 75, got {carmen_skill:.1}"
        );
        assert!(rep.chef_carmen.flow_sessions_logged >= 6);

        // 2. Maya builds durable weekday habits, low burnout & strong savings + warmth!
        assert!(rep.commuter_maya.weekday_habit_strength_01 >= 0.90);
        assert!(rep.commuter_maya.burnout_01 < 0.25);
        assert!(rep.commuter_maya.savings_cents > 450_000);
        assert!(rep.commuter_maya.relationships[0].warmth_01 >= 0.95);

        // 3. Julian's Alpine Castle Heritage Hotel holiday clears severe burnout & sleep debt!
        assert!(
            rep.julian_final_burnout <= 0.30,
            "Expected Alpine Castle holiday to heal burnout from {:.2} -> <= 0.30, got {:.2}",
            rep.julian_initial_burnout,
            rep.julian_final_burnout
        );
        assert!(rep.architect_julian.sleep_debt_hours <= 1.0);
        assert!(
            rep.architect_julian
                .memories
                .iter()
                .any(|m| m.tag == "AlpineCastleThermalSpaRenewal")
        );
        assert!(rep.architect_julian.mood_valence > 0.30);
    }

    #[test]
    fn calibrated_365_day_personalized_character_avoids_sleep_debt_runaway_and_caps_memory() {
        let priors = crate::empirical_calibration::EmpiricalSurveyPriors::global();
        let prof = priors.sample_calibrated_resident(2_026_007);
        let mut ch = DeepCharacterState::from_calibrated_profile(
            "CalibratedResident",
            "Civic Worker",
            &prof,
        );

        for day in 1..=365_u16 {
            let is_weekend = day % 7 == 6 || day % 7 == 0;
            let b = if is_weekend {
                prof.weekend_budget
            } else {
                prof.weekday_budget
            };
            ch.simulate_day_personalized(
                day,
                DailyLifeSchedule {
                    work_hours: b.paid_work_and_commute,
                    work_stress_01: if is_weekend { 0.08 } else { 0.35 },
                    task_difficulty_0_100: 55.0,
                    primary_skill: SkillDomain::HomeCooking,
                    hourly_wage_cents: 3_200,
                    sleep_hours: b.sleep,
                    morning_caffeine_mg: prof.habitual_caffeine_mg * 0.85,
                    evening_caffeine_mg: prof.habitual_caffeine_mg * 0.15,
                    alcoholic_drinks_tenths: if is_weekend { 10 } else { 0 },
                    whole_food_quality_01: 0.88,
                    dining_and_grocery_spend_cents: 2_200,
                    shared_meal_with_peer_idx: if is_weekend { Some(0) } else { None },
                    restorative_leisure_hours: b.leisure_and_social,
                    is_thermal_spa_or_holiday: false,
                    cold_exposure_01: 0.06,
                },
                prof.sleep_need_hours,
                55.0,
            );
        }
        assert!(
            ch.sleep_debt_hours < 4.5,
            "Personalized NHANES sleep + tolerance should avoid runaway debt (got {:.2}h)",
            ch.sleep_debt_hours
        );
        assert!(ch.memories.len() <= DEFAULT_EPISODIC_MEMORY_CAP);
        assert!(ch.immune_reserve_01 >= 0.45);
    }
}
