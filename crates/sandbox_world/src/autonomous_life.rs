//! Report 40 (`v28b`): Unified Closed-Loop Autonomous Character Life-Sim Cohort Engine.
//!
//! Couples four previously separate engines into one deterministic, microsecond-speed daily
//! autonomous life loop for stratified Illinois resident cohorts:
//! 1. [`crate::empirical_calibration::EmpiricalSurveyPriors`] — 5D IPF demographics, 7D Cholesky
//!    Gaussian Copula (`OCEAN` + sleep need + caffeine), and exact bounded `24.000 h` ATUS budgets.
//! 2. [`crate::character_depth::DeepCharacterState`] — 4-layer circadian sleep debt, caffeine/BAC
//!    clearance, chronic burnout, deliberate skill flow, household finances, and dyadic bonds.
//! 3. [`crate::desiring_machine`] — 13-thinker **Desiring-Function** (`Deleuze/Guattari`, `Freud`,
//!    `Lacan/Žižek`, `Spinoza`, `Leibniz`, `Bergson`, `Locke`, `Nietzsche`, `Hegel`, `Foucault`,
//!    `Derrida`, `Sontag`) with dynamic `petites_perceptions` intake, Lockean cue learning,
//!    Derridean repetition saturation, and Lacanian post-attainment `objet a` displacement.
//! 4. [`crate::commonsense`] — 100% hard-axiom grounding against frozen `commonsense_v1.json`.

#![warn(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::character_depth::{DailyLifeSchedule, DeepCharacterState, SkillDomain};
use crate::desiring_machine::{
    AssemblageKind, DesiringCandidate, DesiringPsyche, evaluate_desiring_function,
};
use crate::empirical_calibration::{
    CalibratedResidentProfile, EmpiricalSurveyPriors, EmploymentArchetype,
};

#[derive(Clone, Copy, Debug)]
struct CohortSeedSpec {
    seed: u64,
    name: &'static str,
    vocation: &'static str,
    primary_skill: SkillDomain,
    initial_burnout_bias: f32,
    initial_defeat_shock: f32,
    amor_fati_bias: f32,
    ressentiment_bias: f32,
    camp_playfulness_bias: f32,
    sublimation_bias: f32,
    panoptic_exposure_bias: f32,
    memory_resonance_tag: &'static str,
}

const COHORT_12_SPECS: [CohortSeedSpec; 12] = [
    CohortSeedSpec {
        seed: 42_001,
        name: "Carmen_SublimatingChef",
        vocation: "BrigadeChef",
        primary_skill: SkillDomain::CulinaryCraft,
        initial_burnout_bias: 0.28,
        initial_defeat_shock: 0.30,
        amor_fati_bias: 0.84,
        ressentiment_bias: 0.12,
        camp_playfulness_bias: 0.30,
        sublimation_bias: 0.94,
        panoptic_exposure_bias: 0.35,
        memory_resonance_tag: "warm_hearth",
    },
    CohortSeedSpec {
        seed: 42_002,
        name: "Nadia_NightShiftClerk",
        vocation: "TransitDispatcher",
        primary_skill: SkillDomain::Hospitality,
        initial_burnout_bias: 0.56,
        initial_defeat_shock: 0.10,
        amor_fati_bias: 0.45,
        ressentiment_bias: 0.18,
        camp_playfulness_bias: 0.25,
        sublimation_bias: 0.35,
        panoptic_exposure_bias: 0.92,
        memory_resonance_tag: "cedar_steam",
    },
    CohortSeedSpec {
        seed: 42_003,
        name: "Victor_SyndicateRival",
        vocation: "BrokerInspector",
        primary_skill: SkillDomain::FinancialLiteracy,
        initial_burnout_bias: 0.34,
        initial_defeat_shock: 0.92,
        amor_fati_bias: 0.08,
        ressentiment_bias: 0.96,
        camp_playfulness_bias: 0.15,
        sublimation_bias: 0.12,
        panoptic_exposure_bias: 0.25,
        memory_resonance_tag: "whispered_envy",
    },
    CohortSeedSpec {
        seed: 42_004,
        name: "Sora_CampAesthete",
        vocation: "GalleryCurator",
        primary_skill: SkillDomain::ArchitectureDesign,
        initial_burnout_bias: 0.18,
        initial_defeat_shock: 0.05,
        amor_fati_bias: 0.62,
        ressentiment_bias: 0.08,
        camp_playfulness_bias: 0.96,
        sublimation_bias: 0.65,
        panoptic_exposure_bias: 0.20,
        memory_resonance_tag: "neon_velvet_jazz",
    },
    CohortSeedSpec {
        seed: 42_005,
        name: "Mateo_AlpineForager",
        vocation: "MountainGuide",
        primary_skill: SkillDomain::CulinaryCraft,
        initial_burnout_bias: 0.14,
        initial_defeat_shock: 0.88,
        amor_fati_bias: 0.95,
        ressentiment_bias: 0.05,
        camp_playfulness_bias: 0.30,
        sublimation_bias: 0.55,
        panoptic_exposure_bias: 0.12,
        memory_resonance_tag: "glacier_wind",
    },
    CohortSeedSpec {
        seed: 42_006,
        name: "Elena_HearthHostess",
        vocation: "BistroProprietor",
        primary_skill: SkillDomain::Hospitality,
        initial_burnout_bias: 0.22,
        initial_defeat_shock: 0.08,
        amor_fati_bias: 0.70,
        ressentiment_bias: 0.10,
        camp_playfulness_bias: 0.40,
        sublimation_bias: 0.58,
        panoptic_exposure_bias: 0.25,
        memory_resonance_tag: "shared_table",
    },
    CohortSeedSpec {
        seed: 42_007,
        name: "Arthur_RetiredBotanist",
        vocation: "CivicGardener",
        primary_skill: SkillDomain::HomeCooking,
        initial_burnout_bias: 0.10,
        initial_defeat_shock: 0.0,
        amor_fati_bias: 0.78,
        ressentiment_bias: 0.05,
        camp_playfulness_bias: 0.45,
        sublimation_bias: 0.60,
        panoptic_exposure_bias: 0.15,
        memory_resonance_tag: "cedar_steam",
    },
    CohortSeedSpec {
        seed: 42_008,
        name: "Priya_ClinicNurse",
        vocation: "WardNurse",
        primary_skill: SkillDomain::Hospitality,
        initial_burnout_bias: 0.62,
        initial_defeat_shock: 0.15,
        amor_fati_bias: 0.66,
        ressentiment_bias: 0.10,
        camp_playfulness_bias: 0.32,
        sublimation_bias: 0.50,
        panoptic_exposure_bias: 0.86,
        memory_resonance_tag: "cedar_steam",
    },
    CohortSeedSpec {
        seed: 42_009,
        name: "Darius_RailMachinist",
        vocation: "LocomotiveTech",
        primary_skill: SkillDomain::ArchitectureDesign,
        initial_burnout_bias: 0.30,
        initial_defeat_shock: 0.20,
        amor_fati_bias: 0.72,
        ressentiment_bias: 0.16,
        camp_playfulness_bias: 0.28,
        sublimation_bias: 0.76,
        panoptic_exposure_bias: 0.45,
        memory_resonance_tag: "warm_hearth",
    },
    CohortSeedSpec {
        seed: 42_010,
        name: "Claire_PastryApprentice",
        vocation: "PatisserieCommis",
        primary_skill: SkillDomain::CulinaryCraft,
        initial_burnout_bias: 0.24,
        initial_defeat_shock: 0.35,
        amor_fati_bias: 0.82,
        ressentiment_bias: 0.10,
        camp_playfulness_bias: 0.64,
        sublimation_bias: 0.86,
        panoptic_exposure_bias: 0.30,
        memory_resonance_tag: "warm_hearth",
    },
    CohortSeedSpec {
        seed: 42_011,
        name: "Henrik_HotelConcierge",
        vocation: "HeritageConcierge",
        primary_skill: SkillDomain::Hospitality,
        initial_burnout_bias: 0.26,
        initial_defeat_shock: 0.05,
        amor_fati_bias: 0.68,
        ressentiment_bias: 0.12,
        camp_playfulness_bias: 0.50,
        sublimation_bias: 0.52,
        panoptic_exposure_bias: 0.58,
        memory_resonance_tag: "shared_table",
    },
    CohortSeedSpec {
        seed: 42_012,
        name: "Mei_IndependentRoaster",
        vocation: "MicroRoaster",
        primary_skill: SkillDomain::CulinaryCraft,
        initial_burnout_bias: 0.20,
        initial_defeat_shock: 0.25,
        amor_fati_bias: 0.80,
        ressentiment_bias: 0.08,
        camp_playfulness_bias: 0.74,
        sublimation_bias: 0.84,
        panoptic_exposure_bias: 0.18,
        memory_resonance_tag: "neon_velvet_jazz",
    },
];

/// Single day's emitted telemetry record for visual & statistical lifetime-track auditing.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AutonomousDayRecord {
    pub day: u16,
    pub is_weekend: bool,
    pub resident_name: &'static str,
    pub vocation: &'static str,
    pub chosen_assemblage_id: &'static str,
    pub chosen_kind: AssemblageKind,
    pub dominant_driver: &'static str,
    pub commonsense_valid: bool,
    pub atus_total_hours: f32,
    pub sleep_debt_hours: f32,
    pub burnout_01: f32,
    pub mood_valence: f32,
    pub primary_skill_level: f32,
    pub close_peer_warmth_01: f32,
    pub savings_cents: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ResidentCohortOutcome {
    pub name: &'static str,
    pub vocation: &'static str,
    pub profile: CalibratedResidentProfile,
    pub days_simulated: u16,
    pub distinct_assemblages: usize,
    pub distinct_drivers: usize,
    pub initial_burnout_01: f32,
    pub final_burnout_01: f32,
    pub final_skill_level: f32,
    pub final_peer_warmth_01: f32,
    pub final_savings_cents: i64,
    pub commonsense_violations: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AutonomousCohortAudit {
    pub cohort_size: usize,
    pub days_per_resident: u16,
    pub total_resident_days: usize,
    pub total_commonsense_violations: usize,
    pub max_atus_24h_error_h: f32,
    pub assemblage_counts: BTreeMap<String, usize>,
    pub driver_counts: BTreeMap<String, usize>,
    pub outcomes: Vec<ResidentCohortOutcome>,
    pub records: Vec<AutonomousDayRecord>,
}

fn daily_candidates(
    rep_counts: &BTreeMap<&'static str, u8>,
    trophy_attained: bool,
) -> [DesiringCandidate; 7] {
    let rep = |id: &'static str| rep_counts.get(id).copied().unwrap_or(0);
    [
        DesiringCandidate {
            id: "hollow_prestige_gala",
            kind: AssemblageKind::PrestigeTrophyChase,
            sensory_richness_01: 0.36,
            camp_eccentricity_01: 0.18,
            matter_shaping_01: 0.12,
            big_other_prestige_01: 0.94,
            spinoza_active_joy: -0.04,
            recent_repetitions: rep("hollow_prestige_gala"),
            already_attained_trophy: trophy_attained,
            sensory_cue: "gilded_hall",
        },
        DesiringCandidate {
            id: "midnight_artisan_braise",
            kind: AssemblageKind::MatterShapingCraft,
            sensory_richness_01: 0.72,
            camp_eccentricity_01: 0.16,
            matter_shaping_01: 0.95,
            big_other_prestige_01: 0.24,
            spinoza_active_joy: 0.80,
            recent_repetitions: rep("midnight_artisan_braise"),
            already_attained_trophy: false,
            sensory_cue: "warm_hearth",
        },
        DesiringCandidate {
            id: "alpine_spa_care_of_self",
            kind: AssemblageKind::CareOfTheSelfRest,
            sensory_richness_01: 0.72,
            camp_eccentricity_01: 0.10,
            matter_shaping_01: 0.14,
            big_other_prestige_01: 0.08,
            spinoza_active_joy: 0.64,
            recent_repetitions: rep("alpine_spa_care_of_self"),
            already_attained_trophy: false,
            sensory_cue: "cedar_steam",
        },
        DesiringCandidate {
            id: "mountain_self_overcoming",
            kind: AssemblageKind::AmorFatiSelfOvercoming,
            sensory_richness_01: 0.56,
            camp_eccentricity_01: 0.22,
            matter_shaping_01: 0.86,
            big_other_prestige_01: 0.10,
            spinoza_active_joy: 0.76,
            recent_repetitions: rep("mountain_self_overcoming"),
            already_attained_trophy: false,
            sensory_cue: "glacier_wind",
        },
        DesiringCandidate {
            id: "envious_syndicate_sabotage",
            kind: AssemblageKind::RessentimentIntrigue,
            sensory_richness_01: 0.10,
            camp_eccentricity_01: 0.10,
            matter_shaping_01: 0.05,
            big_other_prestige_01: 0.44,
            spinoza_active_joy: -0.42,
            recent_repetitions: rep("envious_syndicate_sabotage"),
            already_attained_trophy: false,
            sensory_cue: "whispered_envy",
        },
        DesiringCandidate {
            id: "flux_gourmet_camp_supper",
            kind: AssemblageKind::SensoryCampImmersion,
            sensory_richness_01: 0.92,
            camp_eccentricity_01: 0.95,
            matter_shaping_01: 0.44,
            big_other_prestige_01: 0.28,
            spinoza_active_joy: 0.70,
            recent_repetitions: rep("flux_gourmet_camp_supper"),
            already_attained_trophy: false,
            sensory_cue: "neon_velvet_jazz",
        },
        DesiringCandidate {
            id: "neighborhood_hearth_feast",
            kind: AssemblageKind::MutualRecognitionFeast,
            sensory_richness_01: 0.78,
            camp_eccentricity_01: 0.24,
            matter_shaping_01: 0.52,
            big_other_prestige_01: 0.18,
            spinoza_active_joy: 0.86,
            recent_repetitions: rep("neighborhood_hearth_feast"),
            already_attained_trophy: false,
            sensory_cue: "shared_table",
        },
    ]
}

fn build_psyche(spec: &CohortSeedSpec, profile: &CalibratedResidentProfile) -> DesiringPsyche {
    let mut psyche = DesiringPsyche {
        name: spec.name,
        id_frustration_01: (0.28 + profile.ocean.neuroticism * 0.40).clamp(0.08, 0.92),
        superego_pressure_01: (0.25 + profile.ocean.conscientiousness * 0.50).clamp(0.10, 0.92),
        sublimation_capacity_01: spec.sublimation_bias,
        big_other_sensitivity_01: (0.22 + (1.0 - profile.ocean.agreeableness) * 0.35)
            .clamp(0.08, 0.85),
        objet_a_restlessness_01: (0.40 + profile.ocean.openness * 0.48).clamp(0.15, 0.95),
        conatus_01: (0.45
            + profile.ocean.extraversion * 0.30
            + (1.0 - spec.ressentiment_bias) * 0.20)
            .clamp(0.15, 0.96),
        recognition_hunger_01: (0.30 + profile.ocean.agreeableness * 0.55).clamp(0.10, 0.95),
        amor_fati_01: spec.amor_fati_bias,
        ressentiment_01: spec.ressentiment_bias,
        recent_defeat_shock_01: spec.initial_defeat_shock,
        panoptic_fatigue_01: spec.panoptic_exposure_bias,
        care_of_self_affinity_01: (0.35
            + (1.0 - profile.ocean.extraversion) * 0.35
            + spec.initial_burnout_bias * 0.45)
            .clamp(0.15, 0.96),
        petites_perceptions_acc: 0.25,
        apperception_threshold: 0.72,
        differance_novelty_drive_01: (0.35 + profile.ocean.openness * 0.55).clamp(0.20, 0.95),
        memory_resonance_tag: spec.memory_resonance_tag,
        sensory_erotics_01: (0.40 + profile.ocean.openness * 0.50).clamp(0.20, 0.96),
        camp_playfulness_01: spec.camp_playfulness_bias,
        empirical_associations: BTreeMap::new(),
    };
    // Seed initial Lockean empirical cue affinity from lived vocation background.
    psyche.absorb_micro_perception(spec.memory_resonance_tag, 0.28, 0.72);
    psyche
}

/// Run the full closed-loop autonomous life-simulation across the 12-resident Illinois cohort for
/// `days` days, verifying 100% `commonsense_v1.json` grounding and exact 24h ATUS conservation.
pub fn simulate_autonomous_cohort(days: u16) -> AutonomousCohortAudit {
    let priors = EmpiricalSurveyPriors::global();
    let mut assemblage_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut driver_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut outcomes = Vec::with_capacity(COHORT_12_SPECS.len());
    let mut records = Vec::with_capacity(COHORT_12_SPECS.len() * usize::from(days));
    let mut total_violations = 0usize;
    let mut max_24h_err = 0.0_f32;

    for spec in &COHORT_12_SPECS {
        let profile = priors.sample_calibrated_resident(spec.seed);
        let mut body =
            DeepCharacterState::from_calibrated_profile(spec.name, spec.vocation, &profile);
        body.burnout_01 = spec.initial_burnout_bias.clamp(0.05, 0.95);
        body.skills.entry(spec.primary_skill).or_insert(42.0);
        let initial_burnout = body.burnout_01;

        let mut psyche = build_psyche(spec, &profile);
        let mut rep_counts: BTreeMap<&'static str, u8> = BTreeMap::new();
        let mut trophy_attained = false;
        let mut seen_kinds: BTreeSet<AssemblageKind> = BTreeSet::new();
        let mut seen_drivers: BTreeSet<&'static str> = BTreeSet::new();
        let mut resident_violations = 0usize;

        let base_hourly_cents = ((profile.annual_income_usd * 100.0) / 2000.0).round() as i64;
        let (weekly_home_food, weekly_away_food) =
            priors.weekly_food_budget_cents(profile.income_quintile);
        let daily_food_cents = i64::from(weekly_home_food + weekly_away_food) / 7;

        for day in 1..=days {
            let is_weekend = day.is_multiple_of(7) || (day + 1).is_multiple_of(7);
            let budget = if is_weekend {
                profile.weekend_budget
            } else {
                profile.weekday_budget
            };
            let atus_sum: f32 = budget.to_array().into_iter().sum();
            max_24h_err = max_24h_err.max((atus_sum - 24.0).abs());

            // 1. Live physiological state feeds back into the 13-thinker DesiringPsyche.
            psyche.panoptic_fatigue_01 = (spec.panoptic_exposure_bias * 0.55
                + body.burnout_01 * 0.65
                + (body.sleep_debt_hours / 14.0) * 0.25)
                .clamp(0.05, 1.0);
            psyche.id_frustration_01 = (0.18
                + body.financial_stress_01 * 0.45
                + (1.0 - body.mood_valence.clamp(-1.0, 1.0)) * 0.25)
                .clamp(0.05, 0.98);
            psyche.conatus_01 = (0.35 + (1.0 - body.burnout_01) * 0.45 + body.mood_valence * 0.20)
                .clamp(0.10, 0.98);

            // 2. Evaluate the 13-thinker Desiring-Function against frozen commonsense_v1.json!
            let candidates = daily_candidates(&rep_counts, trophy_attained);
            let decision = evaluate_desiring_function(&psyche, &candidates);
            let chosen_ok = decision
                .rankings
                .first()
                .is_some_and(|r| r.commonsense_valid);
            if !chosen_ok {
                resident_violations += 1;
                total_violations += 1;
            }

            // 3. Update Derridean repetition trace, Lacanian trophy state & Lockean learning!
            for v in rep_counts.values_mut() {
                *v = v.saturating_sub(1);
            }
            let entry = rep_counts.entry(decision.chosen_id).or_insert(0);
            *entry = entry.saturating_add(2).min(6);
            if decision.chosen_kind == AssemblageKind::PrestigeTrophyChase {
                trophy_attained = true;
            }
            if let Some(chosen_cand) = candidates.iter().find(|c| c.id == decision.chosen_id) {
                let learned_val = if chosen_cand.spinoza_active_joy >= 0.0 {
                    decision.conjunctive_surplus_joy
                } else {
                    -0.35
                };
                psyche.absorb_micro_perception(chosen_cand.sensory_cue, 0.24, learned_val);
            }
            // Nietzschean defeat shock decays gradually through self-overcoming or festers slowly.
            psyche.recent_defeat_shock_01 = match decision.chosen_kind {
                AssemblageKind::AmorFatiSelfOvercoming => {
                    (psyche.recent_defeat_shock_01 * 0.72).max(0.05)
                }
                AssemblageKind::RessentimentIntrigue => {
                    (psyche.recent_defeat_shock_01 * 0.94).max(0.20)
                }
                _ => (psyche.recent_defeat_shock_01 * 0.85).max(0.0),
            };

            // 4. Translate chosen assemblage + calibrated 24h ATUS budget into concrete DailyLifeSchedule!
            let work_hours = match profile.employment {
                EmploymentArchetype::RetiredOrUnemployed => {
                    (budget.paid_work_and_commute * 0.25).min(2.0)
                }
                _ => budget.paid_work_and_commute.clamp(0.0, 10.5),
            };
            let is_spa_or_rest = decision.chosen_kind == AssemblageKind::CareOfTheSelfRest;
            let is_craft = matches!(
                decision.chosen_kind,
                AssemblageKind::MatterShapingCraft | AssemblageKind::AmorFatiSelfOvercoming
            );
            let is_social_feast = matches!(
                decision.chosen_kind,
                AssemblageKind::MutualRecognitionFeast | AssemblageKind::SensoryCampImmersion
            );
            let current_skill = body
                .skills
                .get(&spec.primary_skill)
                .copied()
                .unwrap_or(42.0);
            let sched = DailyLifeSchedule {
                work_hours: if is_spa_or_rest && is_weekend {
                    0.0
                } else {
                    work_hours
                },
                work_stress_01: if is_spa_or_rest {
                    0.18
                } else if decision.chosen_kind == AssemblageKind::RessentimentIntrigue {
                    0.78
                } else {
                    (0.32 + spec.panoptic_exposure_bias * 0.30).clamp(0.15, 0.85)
                },
                task_difficulty_0_100: if is_craft {
                    (current_skill + 8.0).clamp(25.0, 96.0)
                } else {
                    (current_skill - 4.0).clamp(20.0, 85.0)
                },
                primary_skill: spec.primary_skill,
                hourly_wage_cents: base_hourly_cents.max(1_600),
                sleep_hours: if is_spa_or_rest {
                    (budget.sleep + 0.65).min(9.5)
                } else {
                    budget.sleep
                },
                morning_caffeine_mg: profile.habitual_caffeine_mg * 0.80,
                evening_caffeine_mg: if is_spa_or_rest {
                    0.0
                } else {
                    profile.habitual_caffeine_mg * 0.15
                },
                alcoholic_drinks_tenths: if is_social_feast { 10 } else { 0 },
                whole_food_quality_01: if is_social_feast || is_craft {
                    0.88
                } else {
                    0.72
                },
                dining_and_grocery_spend_cents: if is_social_feast {
                    daily_food_cents + 1_800
                } else {
                    daily_food_cents
                },
                shared_meal_with_peer_idx: if is_social_feast { Some(0) } else { None },
                restorative_leisure_hours: if is_spa_or_rest {
                    budget.leisure_and_social + 1.8
                } else {
                    budget.leisure_and_social
                },
                is_thermal_spa_or_holiday: is_spa_or_rest,
                cold_exposure_01: if decision.chosen_kind == AssemblageKind::AmorFatiSelfOvercoming
                {
                    0.35
                } else {
                    0.05
                },
            };

            body.simulate_day_personalized(
                day,
                sched,
                profile.sleep_need_hours,
                (profile.habitual_caffeine_mg * 0.32).clamp(0.0, 75.0),
            );

            seen_kinds.insert(decision.chosen_kind);
            seen_drivers.insert(decision.dominant_driver);
            *assemblage_counts
                .entry(format!("{:?}", decision.chosen_kind))
                .or_insert(0) += 1;
            *driver_counts
                .entry(decision.dominant_driver.to_string())
                .or_insert(0) += 1;

            let updated_skill = body
                .skills
                .get(&spec.primary_skill)
                .copied()
                .unwrap_or(42.0);
            let peer_warmth = body.relationships.first().map_or(0.5, |r| r.warmth_01);
            records.push(AutonomousDayRecord {
                day,
                is_weekend,
                resident_name: spec.name,
                vocation: spec.vocation,
                chosen_assemblage_id: decision.chosen_id,
                chosen_kind: decision.chosen_kind,
                dominant_driver: decision.dominant_driver,
                commonsense_valid: chosen_ok,
                atus_total_hours: atus_sum,
                sleep_debt_hours: body.sleep_debt_hours,
                burnout_01: body.burnout_01,
                mood_valence: body.mood_valence,
                primary_skill_level: updated_skill,
                close_peer_warmth_01: peer_warmth,
                savings_cents: body.savings_cents,
            });
        }

        let final_skill = body
            .skills
            .get(&spec.primary_skill)
            .copied()
            .unwrap_or(42.0);
        let final_warmth = body.relationships.first().map_or(0.5, |r| r.warmth_01);
        outcomes.push(ResidentCohortOutcome {
            name: spec.name,
            vocation: spec.vocation,
            profile,
            days_simulated: days,
            distinct_assemblages: seen_kinds.len(),
            distinct_drivers: seen_drivers.len(),
            initial_burnout_01: initial_burnout,
            final_burnout_01: body.burnout_01,
            final_skill_level: final_skill,
            final_peer_warmth_01: final_warmth,
            final_savings_cents: body.savings_cents,
            commonsense_violations: resident_violations,
        });
    }

    AutonomousCohortAudit {
        cohort_size: COHORT_12_SPECS.len(),
        days_per_resident: days,
        total_resident_days: records.len(),
        total_commonsense_violations: total_violations,
        max_atus_24h_error_h: max_24h_err,
        assemblage_counts,
        driver_counts,
        outcomes,
        records,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fourteen_day_autonomous_cohort_preserves_commonsense_atus_and_emergent_diversity() {
        let audit = simulate_autonomous_cohort(14);
        assert_eq!(audit.cohort_size, 12);
        assert_eq!(audit.total_resident_days, 168);
        assert_eq!(
            audit.total_commonsense_violations, 0,
            "every autonomous decision must satisfy frozen commonsense_v1.json"
        );
        assert!(
            audit.max_atus_24h_error_h < 0.002,
            "ATUS 24h budget conservation violated: err={}",
            audit.max_atus_24h_error_h
        );
        assert!(
            audit.assemblage_counts.len() >= 5,
            "expected >=5 distinct emergent life assemblages, got {:?}",
            audit.assemblage_counts
        );
        assert!(
            audit.driver_counts.len() >= 4,
            "expected >=4 distinct philosophical drivers active across cohort, got {:?}",
            audit.driver_counts
        );

        // Verify Foucault Care of the Self genuinely reduces chronic burnout for surveilled clerk!
        let clerk = audit
            .outcomes
            .iter()
            .find(|o| o.name == "Nadia_NightShiftClerk")
            .expect("clerk present");
        assert!(
            clerk.final_burnout_01 < clerk.initial_burnout_01,
            "CareOfTheSelfRest should measurably heal burnout: init={} final={}",
            clerk.initial_burnout_01,
            clerk.final_burnout_01
        );

        // Verify Derridean différance prevents robotic single-action looping across 14 days!
        let multi_mode_residents = audit
            .outcomes
            .iter()
            .filter(|o| o.distinct_assemblages >= 2)
            .count();
        assert!(
            multi_mode_residents >= 8,
            "expected >=8/12 residents to exhibit genuine multi-assemblage life arcs, got {multi_mode_residents}"
        );
    }
}
