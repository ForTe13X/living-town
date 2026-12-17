//! Report 40 & Report 41 (`v28`): Reusable Zero-Heap Coupled Multi-Agent Simulation Engine.
//!
//! Unifies all five `v26`–`v28` subsystems into one deterministic, cache-friendly, Rayon-parallel
//! closed-loop macro-cohort engine suitable for scaling from `1,000` to `20,000,000` residents:
//! 1. **Report 37 (`empirical_calibration`):** 5D IPF + 7D Cholesky Copula + bounded `24.000 h` ATUS simplex.
//! 2. **Report 35 (`supply_network`):** Live Base-Stock `RegionalSupplyEngine` with mass-conserving BoM
//!    and endogenous consumer food-spending feedback.
//! 3. **Report 36 (`character_depth`):** Personalized NHANES sleep homeostasis, caffeine adenosine
//!    tolerance, immunity, burnout, skill mastery, and household cashflow.
//! 4. **Report 39 (`desiring_machine`):** Closed-loop 13-thinker **Drive-Dominant Psychic Fusion**,
//!    Leibniz apperception discharge, exponential Derridean trace decay, Lacanian `objet a` rotation,
//!    live economic/physiological/weather commonsense grounding, and Spinozan allostatic `Conatus` drag.
//! 5. **Report 38 (`biopic_legend`):** Deduplicated 8-slot POD Bergsonian `MemoryCone` and
//!    un-railroaded emergent biopic archetype classification (`AmorFatiCraftSage`,
//!    `RessentimentRival`, `SontagAesthete`, `FoucaultCareBalancer`).

use crate::character_depth::DeepCharacterState;
use crate::desiring_machine::{ASSEMBLAGE_COUNT, MemoryConeSlot};
use crate::empirical_calibration::{CalibratedResidentProfile, EmpiricalSurveyPriors};
use crate::supply_network::{
    DailyMarketSnapshot, RegionalSupplyEngine, SupplyNetworkReport, SupplyShockConfig,
};
use rayon::prelude::*;
use serde::Serialize;

#[derive(Clone, Copy)]
struct CompactCandidate {
    kind: usize,
    sensory: f32,
    camp: f32,
    matter: f32,
    prestige: f32,
    spinoza_joy: f32,
    cost_usd: f32,
    needs_healthy: bool,
    alcohol_tenths: u16,
}

const COMPACT_CANDIDATES: [CompactCandidate; ASSEMBLAGE_COUNT] = [
    CompactCandidate {
        kind: 0,
        sensory: 0.70,
        camp: 0.15,
        matter: 0.95,
        prestige: 0.25,
        spinoza_joy: 0.82,
        cost_usd: 14.0,
        needs_healthy: false,
        alcohol_tenths: 0,
    },
    CompactCandidate {
        kind: 1,
        sensory: 0.72,
        camp: 0.10,
        matter: 0.15,
        prestige: 0.10,
        spinoza_joy: 0.65,
        cost_usd: 22.0,
        needs_healthy: false,
        alcohol_tenths: 0,
    },
    CompactCandidate {
        kind: 2,
        sensory: 0.35,
        camp: 0.20,
        matter: 0.10,
        prestige: 0.95,
        spinoza_joy: -0.05,
        cost_usd: 75.0,
        needs_healthy: true,
        alcohol_tenths: 22,
    },
    CompactCandidate {
        kind: 3,
        sensory: 0.55,
        camp: 0.20,
        matter: 0.85,
        prestige: 0.10,
        spinoza_joy: 0.78,
        cost_usd: 8.0,
        needs_healthy: true,
        alcohol_tenths: 0,
    },
    CompactCandidate {
        kind: 4,
        sensory: 0.10,
        camp: 0.10,
        matter: 0.05,
        prestige: 0.45,
        spinoza_joy: -0.45,
        cost_usd: 18.0,
        needs_healthy: false,
        alcohol_tenths: 16,
    },
    CompactCandidate {
        kind: 5,
        sensory: 0.94,
        camp: 0.96,
        matter: 0.45,
        prestige: 0.30,
        spinoza_joy: 0.70,
        cost_usd: 42.0,
        needs_healthy: true,
        alcohol_tenths: 14,
    },
    CompactCandidate {
        kind: 6,
        sensory: 0.78,
        camp: 0.22,
        matter: 0.38,
        prestige: 0.20,
        spinoza_joy: 0.86,
        cost_usd: 32.0,
        needs_healthy: false,
        alcohol_tenths: 10,
    },
];

/// Zero-heap fixed-size POD resident state (`<= 320 B` per resident -> `~5.96 GB` at `20M` scale!)
/// coupling Report 36 biology/finance, Report 38 bounded Bergson `MemoryCone`, and Report 39
/// closed-loop 13-thinker desiring psyche without a single per-agent heap allocation.
#[derive(Clone, Copy, Debug)]
pub struct CompactLifeAgent {
    pub id: u32,
    pub inc_q: u8,
    pub emp_idx: u8,
    pub sick_days: u8,
    pub had_crisis: bool,
    // OCEAN + calibrated physiological & schedule anchors
    pub o: f32,
    pub c: f32,
    pub e: f32,
    pub a: f32,
    pub n: f32,
    pub sleep_need_h: f32,
    pub caffeine_base_mg: f32,
    pub wd_sleep_h: f32,
    pub wd_work_h: f32,
    pub we_sleep_h: f32,
    pub we_work_h: f32,
    pub daily_wage_usd: f32,
    pub weekly_rent_usd: f32,
    // Layer 1-4 Deep Character state
    pub sleep_debt_h: f32,
    pub immune_01: f32,
    pub burnout_01: f32,
    pub mood_valence: f32,
    pub skill_mastery: f32,
    pub savings_usd: f32,
    pub financial_stress_01: f32,
    pub trust_01: f32,
    pub friction_01: f32,
    // 13-Thinker Desiring Psyche
    pub id_frustration_01: f32,
    pub sublimation_01: f32,
    pub big_other_01: f32,
    pub objet_a_restless_01: f32,
    pub conatus_01: f32,
    pub recognition_hunger_01: f32,
    pub amor_fati_01: f32,
    pub ressentiment_01: f32,
    pub defeat_shock_01: f32,
    pub panoptic_fatigue_01: f32,
    pub care_of_self_01: f32,
    pub petites_acc: f32,
    pub differance_drive_01: f32,
    pub sensory_erotics_01: f32,
    pub camp_play_01: f32,
    // Zero-heap Derrida trace, Locke associations & bounded Bergson MemoryCone
    pub derrida_trace: [f32; ASSEMBLAGE_COUNT],
    pub locke_assoc: [f32; ASSEMBLAGE_COUNT],
    pub mem_cone: [MemoryConeSlot; 8],
    pub objet_a_attained_mask: u8,
    pub last_kind: u8,
    pub prev_kind: u8,
    pub mem_count: u8,
    // Emergent telemetry counters
    pub amor_fati_count: u16,
    pub ressentiment_count: u16,
    pub camp_count: u16,
    pub care_count: u16,
    pub ping_pong_events: u16,
    pub veto_redirects: u16,
    pub bac_hp: u16,
    rng_state: u64,
}

#[inline(always)]
fn fast_rand_01(state: &mut u64) -> f32 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 40) as f32) * (1.0 / 16_777_216.0)
}

impl CompactLifeAgent {
    /// Construct a zero-heap `CompactLifeAgent` directly from a 5D-calibrated profile.
    pub fn from_calibrated_profile(id: u32, p: &CalibratedResidentProfile) -> Self {
        let emp_idx = p.employment.index() as u8;
        let weekly_income = p.annual_income_usd / 52.0;
        let work_days_wk = if emp_idx == 2 { 1.0 } else { 5.0 };
        let daily_wage_usd = weekly_income / work_days_wk;
        let weekly_rent_usd = (weekly_income * p.housing_share).max(60.0);
        let init_weeks = 1.5 + (p.income_quintile as f32) * 1.6 + p.ocean.conscientiousness * 2.5;
        let savings_usd = weekly_rent_usd * init_weeks;

        let o = p.ocean.openness;
        let c = p.ocean.conscientiousness;
        let e = p.ocean.extraversion;
        let a = p.ocean.agreeableness;
        let n = p.ocean.neuroticism;

        let mut mem_cone = [MemoryConeSlot::default(); 8];
        mem_cone[0] = MemoryConeSlot {
            day: 0,
            cue_idx: (id % 7) as u8,
            affect_kind: 0,
            salience_u8: 140,
            _pad: [0; 3],
        };

        Self {
            id,
            inc_q: p.income_quintile as u8,
            emp_idx,
            sick_days: 0,
            had_crisis: false,
            o,
            c,
            e,
            a,
            n,
            sleep_need_h: p.sleep_need_hours,
            caffeine_base_mg: p.habitual_caffeine_mg,
            wd_sleep_h: p.weekday_budget.sleep,
            wd_work_h: p.weekday_budget.paid_work_and_commute,
            we_sleep_h: p.weekend_budget.sleep,
            we_work_h: p.weekend_budget.paid_work_and_commute,
            daily_wage_usd,
            weekly_rent_usd,
            sleep_debt_h: 1.0 + n * 1.5,
            immune_01: 0.85,
            burnout_01: 0.15 + n * 0.20,
            mood_valence: 0.30 - n * 0.25,
            skill_mastery: 35.0 + (p.age_band.index() as f32) * 7.5 + c * 10.0,
            savings_usd,
            financial_stress_01: 0.10,
            trust_01: 0.55 + a * 0.25,
            friction_01: 0.12 + n * 0.15,
            id_frustration_01: 0.22 + n * 0.25,
            sublimation_01: (0.25 + 0.45 * c + 0.30 * o).clamp(0.15, 0.95),
            big_other_01: (0.20 + 0.42 * e + 0.28 * n + 0.08 * (p.income_quintile as f32 / 4.0))
                .clamp(0.10, 0.95),
            objet_a_restless_01: (0.35 + 0.45 * o + 0.15 * n).clamp(0.20, 0.95),
            conatus_01: (0.50 + 0.25 * c + 0.15 * o - 0.20 * n).clamp(0.25, 0.92),
            recognition_hunger_01: (0.28 + 0.35 * e + 0.25 * a).clamp(0.15, 0.92),
            amor_fati_01: (0.20 + 0.45 * o + 0.35 * c - 0.35 * n).clamp(0.08, 0.96),
            ressentiment_01: (0.12 + 0.58 * n + 0.25 * (1.0 - a) - 0.22 * o).clamp(0.05, 0.96),
            defeat_shock_01: 0.0,
            panoptic_fatigue_01: 0.18 + if emp_idx == 1 { 0.18 } else { 0.0 },
            care_of_self_01: (0.25 + 0.45 * (1.0 - e) + 0.25 * a).clamp(0.15, 0.95),
            petites_acc: 0.20,
            differance_drive_01: (0.35 + 0.50 * o).clamp(0.20, 0.95),
            sensory_erotics_01: (0.22 + 0.58 * o + 0.15 * a).clamp(0.15, 0.95),
            camp_play_01: (0.10 + 0.68 * o + 0.20 * e).clamp(0.08, 0.96),
            derrida_trace: [0.0; ASSEMBLAGE_COUNT],
            locke_assoc: [0.0; ASSEMBLAGE_COUNT],
            mem_cone,
            objet_a_attained_mask: 0,
            last_kind: 255,
            prev_kind: 255,
            mem_count: 1,
            amor_fati_count: 0,
            ressentiment_count: 0,
            camp_count: 0,
            care_count: 0,
            ping_pong_events: 0,
            veto_redirects: 0,
            bac_hp: 0,
            rng_state: (p.seed)
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407),
        }
    }

    #[inline]
    fn push_memory_dedup(&mut self, day: u16, cue_idx: u8, affect_kind: u8, salience_01: f32) {
        let sal = (salience_01.clamp(0.0, 1.0) * 255.0) as u8;
        let n = self.mem_count as usize;
        for i in 0..n {
            if self.mem_cone[i].cue_idx == cue_idx && self.mem_cone[i].affect_kind == affect_kind {
                if sal >= self.mem_cone[i].salience_u8 {
                    self.mem_cone[i] = MemoryConeSlot {
                        day,
                        cue_idx,
                        affect_kind,
                        salience_u8: sal,
                        _pad: [0; 3],
                    };
                }
                return;
            }
        }
        if n < 8 {
            self.mem_cone[n] = MemoryConeSlot {
                day,
                cue_idx,
                affect_kind,
                salience_u8: sal,
                _pad: [0; 3],
            };
            self.mem_count += 1;
        } else {
            let mut min_i = 0usize;
            let mut min_s = self.mem_cone[0].salience_u8;
            for i in 1..8 {
                if self.mem_cone[i].salience_u8 < min_s {
                    min_s = self.mem_cone[i].salience_u8;
                    min_i = i;
                }
            }
            if sal > min_s {
                self.mem_cone[min_i] = MemoryConeSlot {
                    day,
                    cue_idx,
                    affect_kind,
                    salience_u8: sal,
                    _pad: [0; 3],
                };
            }
        }
    }

    #[inline]
    fn memory_resonance(&self, cue_idx: usize) -> f32 {
        let mut best = 0.0_f32;
        for i in 0..(self.mem_count as usize) {
            if self.mem_cone[i].cue_idx as usize == cue_idx {
                let r = (self.mem_cone[i].salience_u8 as f32 / 255.0) * 0.52;
                if r > best {
                    best = r;
                }
            }
        }
        best
    }

    /// Advance this resident by one full coupled day; returns `(chosen_kind, dominant_driver, food_spend_ratio)`.
    #[inline]
    pub fn step_day(&mut self, day: u16, market: DailyMarketSnapshot) -> (usize, usize, f32) {
        let is_weekend = day % 7 == 6 || day.is_multiple_of(7);
        let is_winter_cold = day <= 65 || day >= 325;
        let r1 = fast_rand_01(&mut self.rng_state);
        let r2 = fast_rand_01(&mut self.rng_state);

        let base_work = if is_weekend {
            self.we_work_h
        } else {
            self.wd_work_h
        };
        let work_h = if self.sick_days > 0 { 0.0 } else { base_work };
        let work_stress = if self.emp_idx == 1 {
            0.55 + if is_weekend { 0.15 } else { 0.0 }
        } else if self.emp_idx == 0 {
            if is_weekend { 0.08 } else { 0.38 }
        } else {
            0.08
        };

        let setback_prob = if market.shock_active { 0.045 } else { 0.018 };
        if r1 < setback_prob {
            self.defeat_shock_01 = (self.defeat_shock_01 + 0.55 + 0.30 * self.n).min(1.0);
            self.id_frustration_01 = (self.id_frustration_01 + 0.35).min(1.0);
            self.push_memory_dedup(day, 3, 1, 0.78);
        }

        // Leibnizian micro-perception intake
        self.petites_acc = (self.petites_acc + 0.14 + 0.22 * r2).min(2.0);
        let apperceived = self.petites_acc >= 0.75;

        let mut scores = [0.0_f32; ASSEMBLAGE_COUNT];
        let mut drivers = [0usize; ASSEMBLAGE_COUNT];
        let mut valid_cs = [true; ASSEMBLAGE_COUNT];

        for k in 0..ASSEMBLAGE_COUNT {
            let c = &COMPACT_CANDIDATES[k];
            let adj_cost = c.cost_usd * market.food_price_index;
            let cs_ok = !(adj_cost > self.savings_usd.max(0.0) * 0.18 && adj_cost > 25.0)
                && !(c.needs_healthy && self.sick_days > 0)
                && !(c.kind == 2 && self.bac_hp >= 50)
                && !(c.kind == 3 && is_winter_cold && self.immune_01 < 0.45);
            valid_cs[k] = cs_ok;

            let leibniz_mult = if apperceived { 1.35 } else { 0.85 };
            let sensory_sontag = (0.36 * c.sensory * self.sensory_erotics_01
                + 0.44 * c.camp * self.camp_play_01)
                * leibniz_mult
                + self.locke_assoc[k] * 0.28;

            let attained = (self.objet_a_attained_mask & (1u8 << k)) != 0;
            let lacan_score = if attained {
                -0.65 * self.objet_a_restless_01
            } else {
                c.prestige * self.big_other_01 * (1.25 - 0.30 * self.conatus_01)
                    + if c.matter > 0.6 {
                        0.32 * self.objet_a_restless_01
                    } else {
                        0.0
                    }
            };

            let bergson_mem = self.memory_resonance(k);
            let derrida_drift = -self.derrida_trace[k] * 0.42 * self.differance_drive_01;
            let freud_sub = if k == 0 || k == 5 {
                self.id_frustration_01 * self.sublimation_01 * 1.35
            } else {
                0.0
            };
            let foucault_care = if k == 1 {
                self.panoptic_fatigue_01 * (0.58 + self.care_of_self_01 * 0.58)
                    + self.burnout_01 * 0.72
            } else if k == 2 {
                -self.panoptic_fatigue_01 * 0.30
            } else {
                0.0
            };
            let clarity = if c.spinoza_joy < 0.0 {
                self.conatus_01 * 0.42
            } else {
                0.20 + self.conatus_01 * 0.24
            };
            let spinoza_hegel = c.spinoza_joy * clarity
                + c.matter * self.recognition_hunger_01 * 0.28
                + if k == 6 {
                    self.recognition_hunger_01 * 0.42 + self.friction_01 * 0.38
                } else {
                    0.0
                };
            let nietzsche_fork = if k == 3 {
                self.defeat_shock_01 * self.amor_fati_01 * 1.45
            } else if k == 4 {
                (self.defeat_shock_01 * 1.20 + self.friction_01 * 0.95)
                    * self.ressentiment_01
                    * (1.40 - 0.50 * self.conatus_01)
                    - self.amor_fati_01 * 0.12
            } else {
                0.0
            };

            let comps = [
                sensory_sontag,
                lacan_score,
                bergson_mem,
                freud_sub,
                foucault_care,
                spinoza_hegel,
                nietzsche_fork,
            ];
            let mut best_d = 0usize;
            let mut best_v = comps[0];
            let mut sum_v = comps[0];
            for (d, &comp_val) in comps.iter().enumerate().skip(1) {
                sum_v += comp_val;
                if comp_val > best_v {
                    best_v = comp_val;
                    best_d = d;
                }
            }
            drivers[k] = best_d;
            let residual_mean = (sum_v - best_v) / 6.0;
            let jitter = (fast_rand_01(&mut self.rng_state) - 0.5) * 0.14;
            scores[k] = 0.82 * best_v
                + 0.38 * residual_mean
                + derrida_drift
                + jitter
                + if cs_ok { 0.0 } else { -10.0 };
        }

        let mut best_k = 0usize;
        let mut raw_best = 0usize;
        let mut raw_val = -1e9_f32;
        for k in 0..ASSEMBLAGE_COUNT {
            if scores[k] > scores[best_k] {
                best_k = k;
            }
            let unpen = scores[k] + if !valid_cs[k] { 10.0 } else { 0.0 };
            if unpen > raw_val {
                raw_val = unpen;
                raw_best = k;
            }
        }
        if raw_best != best_k {
            self.veto_redirects = self.veto_redirects.saturating_add(1);
        }
        if self.prev_kind as usize == best_k
            && self.last_kind as usize != best_k
            && self.prev_kind != 255
        {
            self.ping_pong_events = self.ping_pong_events.saturating_add(1);
        }
        self.prev_kind = self.last_kind;
        self.last_kind = best_k as u8;

        match best_k {
            1 => self.care_count = self.care_count.saturating_add(1),
            3 => self.amor_fati_count = self.amor_fati_count.saturating_add(1),
            4 => self.ressentiment_count = self.ressentiment_count.saturating_add(1),
            5 => self.camp_count = self.camp_count.saturating_add(1),
            _ => {}
        }

        // Conjunctive Synthesis feedback
        for t in &mut self.derrida_trace {
            *t *= 0.80;
        }
        self.derrida_trace[best_k] = (self.derrida_trace[best_k] + 0.65).min(4.0);
        if apperceived {
            self.petites_acc *= 0.25;
        }
        let joy = COMPACT_CANDIDATES[best_k].spinoza_joy;
        self.locke_assoc[best_k] = (self.locke_assoc[best_k] * 0.72 + joy * 0.28).clamp(-1.0, 1.0);

        match best_k {
            0 => {
                self.id_frustration_01 = (self.id_frustration_01 - 0.28).max(0.05);
                self.conatus_01 = (self.conatus_01 + 0.022).min(0.98);
                self.skill_mastery = (self.skill_mastery
                    + 0.22 * ((100.0 - self.skill_mastery) / 100.0).max(0.12))
                .min(100.0);
                if day.is_multiple_of(21) {
                    self.objet_a_attained_mask = 0;
                }
                if self.skill_mastery >= 68.0 && day.is_multiple_of(14) {
                    self.push_memory_dedup(day, 0, 0, 0.86);
                }
            }
            1 => {
                self.panoptic_fatigue_01 = (self.panoptic_fatigue_01 - 0.34).max(0.05);
                self.burnout_01 = (self.burnout_01 - 0.075).max(0.0);
                self.conatus_01 = (self.conatus_01 + 0.015).min(0.98);
                self.push_memory_dedup(day, 1, 2, 0.75);
            }
            2 => {
                self.objet_a_attained_mask |= 1u8 << 2;
                self.conatus_01 = (self.conatus_01 - 0.015).max(0.10);
            }
            3 => {
                self.defeat_shock_01 = (self.defeat_shock_01 - 0.38).max(0.0);
                self.conatus_01 = (self.conatus_01 + 0.040).min(0.98);
                self.skill_mastery = (self.skill_mastery
                    + 0.32 * ((100.0 - self.skill_mastery) / 100.0).max(0.12))
                .min(100.0);
                self.push_memory_dedup(day, 3, 0, 0.90);
            }
            4 => {
                self.defeat_shock_01 = (self.defeat_shock_01 - 0.14).max(0.0);
                self.conatus_01 = (self.conatus_01 - 0.032).max(0.10);
                self.friction_01 = (self.friction_01 + 0.05).min(1.0);
                self.push_memory_dedup(day, 4, 3, 0.80);
            }
            5 => {
                self.id_frustration_01 = (self.id_frustration_01 - 0.18).max(0.05);
                self.conatus_01 = (self.conatus_01 + 0.018).min(0.98);
                self.push_memory_dedup(day, 5, 0, 0.82);
            }
            6 => {
                self.friction_01 = (self.friction_01 - 0.09).max(0.0);
                self.trust_01 = (self.trust_01 + 0.025).min(1.0);
                self.conatus_01 = (self.conatus_01 + 0.020).min(0.98);
            }
            _ => {}
        }

        self.defeat_shock_01 = (self.defeat_shock_01 * 0.92).max(0.0);
        self.panoptic_fatigue_01 = (self.panoptic_fatigue_01 + work_stress * 0.09).min(1.0);
        self.id_frustration_01 =
            (self.id_frustration_01 + work_stress * 0.14 + self.financial_stress_01 * 0.08)
                .min(1.0);

        // Spinozan Allostatic Conatus Drag
        let eq_conatus = (0.56 + 0.20 * self.c + 0.14 * self.o - 0.32 * self.n).clamp(0.20, 0.86);
        let drag = 0.14 * (eq_conatus - self.conatus_01)
            - 0.032 * self.burnout_01
            - 0.028 * self.friction_01
            - 0.018 * self.financial_stress_01;
        self.conatus_01 = (self.conatus_01 + drag).clamp(0.10, 0.98);

        // Layer 1-4 Biology, Tolerance-Adjusted Sleep, Immunity & Finance
        let sleep_h = if is_weekend {
            self.we_sleep_h
        } else {
            self.wd_sleep_h
        } + if best_k == 1 { 0.45 } else { 0.0 };
        let evening_caff = if self.emp_idx == 1 {
            self.caffeine_base_mg * 0.45
        } else {
            self.caffeine_base_mg * 0.15
        };
        let alc_t = COMPACT_CANDIDATES[best_k].alcohol_tenths;
        let sleep_eff =
            DeepCharacterState::sleep_efficiency_with_tolerance(evening_caff, 55.0, alc_t);
        let eff_sleep = sleep_h * sleep_eff;
        self.sleep_debt_h = (self.sleep_debt_h + (self.sleep_need_h - eff_sleep)).clamp(0.0, 22.0);
        let peak_bac = (alc_t as u32 * 24) / 10;
        self.bac_hp = peak_bac.saturating_sub((sleep_h * 15.0) as u32) as u16;

        let food_qual = if best_k == 6 || best_k == 0 {
            0.84
        } else if self.inc_q == 0 {
            0.66
        } else {
            0.76
        };
        let imm_drain = (self.sleep_debt_h / 36.0) * 0.12
            + self.burnout_01 * 0.05
            + if is_winter_cold { 0.025 } else { 0.0 };
        let imm_gain = if eff_sleep >= self.sleep_need_h - 0.5 && food_qual >= 0.70 {
            0.095
        } else {
            0.03
        };
        self.immune_01 = (self.immune_01 + imm_gain - imm_drain).clamp(0.10, 1.0);
        if self.sick_days > 0 {
            self.sick_days -= 1;
            self.immune_01 = (self.immune_01 + 0.12).min(1.0);
        } else if self.immune_01 < 0.32 {
            self.sick_days = 2;
        }

        let day_income = if self.emp_idx == 2 {
            self.daily_wage_usd / 7.0
        } else if !is_weekend && self.sick_days == 0 {
            self.daily_wage_usd
        } else if is_weekend && self.emp_idx == 1 && self.sick_days == 0 {
            self.daily_wage_usd * 0.35
        } else {
            0.0
        };
        let rent_due = if day.is_multiple_of(7) {
            self.weekly_rent_usd
        } else {
            0.0
        };
        let shock_thrift = if market.import_price_index > 1.10 {
            0.78
        } else {
            1.0
        };
        let base_food = (10.0 + (self.inc_q as f32) * 5.0) * market.food_price_index * shock_thrift;
        let leisure_spend =
            COMPACT_CANDIDATES[best_k].cost_usd * 0.32 * market.food_price_index * shock_thrift;
        let non_food = self.weekly_rent_usd * 0.065;
        self.savings_usd += day_income - base_food - leisure_spend - non_food - rent_due;
        let rent_buf = (self.savings_usd / (self.weekly_rent_usd.max(50.0) * 2.0)).clamp(0.0, 1.0);
        self.financial_stress_01 = (1.0 - rent_buf).powf(1.4) * 0.55;

        let neuro_amp = 0.75 + self.n * 0.55;
        let burnout_push = if work_h > 8.5 {
            ((work_h - 8.0) * 0.014 + work_stress * 0.055) * neuro_amp
        } else {
            work_stress * 0.018 * neuro_amp
        } + self.financial_stress_01 * 0.011;
        let leisure_h = if is_weekend { 6.5 } else { 2.8 };
        let burnout_heal = leisure_h * 0.015
            + if best_k == 1 {
                0.055 + (1.0 - self.e) * 0.020
            } else {
                0.0
            }
            + if eff_sleep >= self.sleep_need_h - 0.2 {
                0.022
            } else {
                0.0
            };
        self.burnout_01 = (self.burnout_01 + burnout_push - burnout_heal).clamp(0.0, 1.0);
        if self.burnout_01 >= 0.52 || self.defeat_shock_01 >= 0.55 {
            self.had_crisis = true;
        }

        let target_val = (0.35 + (self.conatus_01 - 0.5) * 0.45
            - self.burnout_01 * 0.65
            - (self.sleep_debt_h / 20.0) * 0.30
            - self.financial_stress_01 * 0.25)
            .clamp(-1.0, 1.0);
        self.mood_valence = (self.mood_valence * 0.62 + target_val * 0.38).clamp(-1.0, 1.0);

        (best_k, drivers[best_k], shock_thrift)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct EmergentBiopicSummary {
    pub amor_fati_craft_sages: usize,
    pub ressentiment_rivals: usize,
    pub sontag_camp_flaneurs: usize,
    pub foucault_care_balancers: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CoupledCohortReport {
    pub resident_count: usize,
    pub days_simulated: u16,
    pub pod_bytes_per_agent: usize,
    pub mean_sleep_debt_h: f32,
    pub active_flu_pct: f32,
    pub mean_burnout_01: f32,
    pub mean_conatus_01: f32,
    pub apperception_lock_pct: f32,
    pub shannon_entropy_bits: f32,
    pub ping_pong_rate_pct: f32,
    pub veto_redirect_pct: f32,
    pub assemblage_pcts: [f32; ASSEMBLAGE_COUNT],
    pub driver_pcts: [f32; 7],
    pub emergent_biopic: EmergentBiopicSummary,
    pub supply_report: SupplyNetworkReport,
}

/// Reusable high-throughput coupled city engine unifying `EmpiricalSurveyPriors`,
/// `RegionalSupplyEngine`, and `Vec<CompactLifeAgent>` with Rayon parallel stepping.
#[derive(Clone, Debug)]
pub struct CoupledCohortEngine {
    pub agents: Vec<CompactLifeAgent>,
    pub supply: RegionalSupplyEngine,
    days_elapsed: u16,
    assemblage_counts: [u64; ASSEMBLAGE_COUNT],
    driver_counts: [u64; 7],
}

impl CoupledCohortEngine {
    /// Spawn `resident_count` 5D-calibrated residents deterministically from `EmpiricalSurveyPriors`.
    pub fn new_calibrated(resident_count: usize, base_seed: u64) -> Self {
        let priors = EmpiricalSurveyPriors::global();
        let agents: Vec<CompactLifeAgent> = (0..resident_count)
            .into_par_iter()
            .map(|i| {
                let prof = priors.sample_calibrated_resident(base_seed.wrapping_add(i as u64));
                CompactLifeAgent::from_calibrated_profile(i as u32, &prof)
            })
            .collect();
        Self {
            agents,
            supply: RegionalSupplyEngine::new_default(),
            days_elapsed: 0,
            assemblage_counts: [0; ASSEMBLAGE_COUNT],
            driver_counts: [0; 7],
        }
    }

    /// Advance the coupled economy + resident cohort by `days` days in parallel via Rayon.
    pub fn step_days(&mut self, days: u16, shock: Option<&SupplyShockConfig>) {
        for _ in 0..days {
            self.days_elapsed = self.days_elapsed.saturating_add(1);
            let day_num = self.days_elapsed;
            let market = self.supply.step_day(shock);

            let (kc, dc, thrift_sum) = self
                .agents
                .par_chunks_mut(256)
                .map(|chunk| {
                    let mut local_k = [0u64; ASSEMBLAGE_COUNT];
                    let mut local_d = [0u64; 7];
                    let mut local_thrift = 0.0_f64;
                    for a in chunk.iter_mut() {
                        let (k, d, thrift) = a.step_day(day_num, market);
                        local_k[k] += 1;
                        local_d[d] += 1;
                        local_thrift += thrift as f64;
                    }
                    (local_k, local_d, local_thrift)
                })
                .reduce(
                    || ([0u64; ASSEMBLAGE_COUNT], [0u64; 7], 0.0_f64),
                    |mut acc, item| {
                        for i in 0..ASSEMBLAGE_COUNT {
                            acc.0[i] += item.0[i];
                        }
                        for i in 0..7 {
                            acc.1[i] += item.1[i];
                        }
                        acc.2 += item.2;
                        acc
                    },
                );

            for (dst, &src) in self.assemblage_counts.iter_mut().zip(kc.iter()) {
                *dst += src;
            }
            for (dst, &src) in self.driver_counts.iter_mut().zip(dc.iter()) {
                *dst += src;
            }
            // Feed aggregate consumer thrift back into next day's regional market demand!
            if !self.agents.is_empty() {
                let mean_thrift = (thrift_sum / self.agents.len() as f64) as f32;
                self.supply
                    .set_external_demand_scale(0.85 + 0.15 * mean_thrift);
            }
        }
    }

    pub fn build_report(&self) -> CoupledCohortReport {
        let n = self.agents.len().max(1);
        let total_steps = (n as f64 * self.days_elapsed.max(1) as f64).max(1.0);

        let mut sd_sum = 0.0_f64;
        let mut bo_sum = 0.0_f64;
        let mut con_sum = 0.0_f64;
        let mut flu_cnt = 0usize;
        let mut app_lock = 0usize;
        let mut ping_tot = 0u64;
        let mut veto_tot = 0u64;
        let mut sages = 0usize;
        let mut rivals = 0usize;
        let mut flaneurs = 0usize;
        let mut balancers = 0usize;

        for a in &self.agents {
            sd_sum += a.sleep_debt_h as f64;
            bo_sum += a.burnout_01 as f64;
            con_sum += a.conatus_01 as f64;
            if a.sick_days > 0 || a.immune_01 < 0.35 {
                flu_cnt += 1;
            }
            if a.petites_acc >= 0.75 {
                app_lock += 1;
            }
            ping_tot += a.ping_pong_events as u64;
            veto_tot += a.veto_redirects as u64;

            if a.had_crisis
                && a.amor_fati_count >= 12
                && a.conatus_01 >= 0.72
                && a.skill_mastery >= 65.0
            {
                sages += 1;
            }
            if a.had_crisis && a.ressentiment_count >= 5 && a.conatus_01 <= 0.45 {
                rivals += 1;
            }
            if a.camp_count >= 95 {
                flaneurs += 1;
            }
            if a.care_count >= 45 && a.burnout_01 <= 0.30 {
                balancers += 1;
            }
        }

        let mut assemblage_pcts = [0.0_f32; ASSEMBLAGE_COUNT];
        let mut driver_pcts = [0.0_f32; 7];
        let mut entropy = 0.0_f64;
        for (pct_slot, &cnt) in assemblage_pcts
            .iter_mut()
            .zip(self.assemblage_counts.iter())
        {
            let p = cnt as f64 / total_steps;
            *pct_slot = (p * 100.0) as f32;
            if p > 1e-12 {
                entropy -= p * p.log2();
            }
        }
        for (pct_slot, &cnt) in driver_pcts.iter_mut().zip(self.driver_counts.iter()) {
            *pct_slot = ((cnt as f64 / total_steps) * 100.0) as f32;
        }

        CoupledCohortReport {
            resident_count: self.agents.len(),
            days_simulated: self.days_elapsed,
            pod_bytes_per_agent: std::mem::size_of::<CompactLifeAgent>(),
            mean_sleep_debt_h: (sd_sum / n as f64) as f32,
            active_flu_pct: (100.0 * flu_cnt as f64 / n as f64) as f32,
            mean_burnout_01: (bo_sum / n as f64) as f32,
            mean_conatus_01: (con_sum / n as f64) as f32,
            apperception_lock_pct: (100.0 * app_lock as f64 / n as f64) as f32,
            shannon_entropy_bits: entropy as f32,
            ping_pong_rate_pct: (100.0 * ping_tot as f64 / total_steps) as f32,
            veto_redirect_pct: (100.0 * veto_tot as f64 / total_steps) as f32,
            assemblage_pcts,
            driver_pcts,
            emergent_biopic: EmergentBiopicSummary {
                amor_fati_craft_sages: sages,
                ressentiment_rivals: rivals,
                sontag_camp_flaneurs: flaneurs,
                foucault_care_balancers: balancers,
            },
            supply_report: self.supply.build_report(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::supply_network::TradeGatewayKind;

    #[test]
    fn compact_life_agent_stays_zero_heap_and_under_320_bytes_for_20m_scale() {
        let bytes = std::mem::size_of::<CompactLifeAgent>();
        assert!(
            bytes <= 320,
            "CompactLifeAgent must stay <= 320 B for 20M-resident scaling (got {bytes} B)"
        );
    }

    #[test]
    fn coupled_2000_resident_365_day_simulation_proves_stability_entropy_and_emergent_biopic() {
        let mut engine = CoupledCohortEngine::new_calibrated(2_000, 2026_1212);
        let shock = SupplyShockConfig {
            start_day: 120,
            end_day: 160,
            affected_gateway: TradeGatewayKind::MaritimeContainerPort,
            extra_tariff_bps: 3000,
            throughput_multiplier: 0.45,
        };
        engine.step_days(365, Some(&shock));
        let rep = engine.build_report();

        // 1. Report 36 x 37: No sleep-debt runaway or chronic flu epidemic!
        assert!(
            rep.mean_sleep_debt_h < 4.5,
            "sleep debt={:.2}h",
            rep.mean_sleep_debt_h
        );
        assert!(rep.active_flu_pct < 8.5, "flu={:.1}%", rep.active_flu_pct);

        // 2. Report 39: Zero apperception lock, rich Shannon entropy, low ping-pong, ZERO extinctions!
        assert!(
            rep.apperception_lock_pct < 1.0,
            "app_lock={:.1}%",
            rep.apperception_lock_pct
        );
        assert!(
            rep.shannon_entropy_bits >= 2.20,
            "entropy={:.3}",
            rep.shannon_entropy_bits
        );
        assert!(
            rep.ping_pong_rate_pct < 15.0,
            "pingpong={:.1}%",
            rep.ping_pong_rate_pct
        );
        for (idx, &pct) in rep.assemblage_pcts.iter().enumerate() {
            assert!(pct > 0.4, "Assemblage {idx} went near-extinct ({pct:.3}%)!");
        }
        for (idx, &pct) in rep.driver_pcts.iter().enumerate() {
            assert!(
                pct > 0.3,
                "Philosophical driver {idx} went near-extinct ({pct:.3}%)!"
            );
        }

        // 3. Report 38 x 39: Authentic Conatus stratification + un-railroaded emergent archetypes!
        assert!(
            (0.55..=0.78).contains(&rep.mean_conatus_01),
            "Conatus must stay stratified, not ratcheted to 0.99 (got {:.3})",
            rep.mean_conatus_01
        );
        assert!(
            rep.emergent_biopic.amor_fati_craft_sages >= 250,
            "Expected emergent Amor Fati sages, got {}",
            rep.emergent_biopic.amor_fati_craft_sages
        );
        assert!(
            rep.emergent_biopic.ressentiment_rivals >= 10,
            "Expected emergent dark-tail Ressentiment rivals, got {}",
            rep.emergent_biopic.ressentiment_rivals
        );

        // 4. Report 35: Coupled regional economy clears cleanly through the 40-day port shock!
        assert!(rep.supply_report.mean_fill_rate_01 >= 0.95);
        assert!(
            rep.supply_report.bom_real_units_consumed > 20_000.0,
            "Expected > 20,000 real BoM units consumed, got {:.1}",
            rep.supply_report.bom_real_units_consumed
        );
        eprintln!(
            "COUPLED_2000x365_LIVE pod={}B sleep_debt={:.2}h flu={:.1}% conatus={:.3} H={:.3}bits pingpong={:.1}% app_lock={:.1}% veto={:.1}% sages={} rivals={} balancers={} fill={:.3} bom_consumed={:.0}",
            rep.pod_bytes_per_agent,
            rep.mean_sleep_debt_h,
            rep.active_flu_pct,
            rep.mean_conatus_01,
            rep.shannon_entropy_bits,
            rep.ping_pong_rate_pct,
            rep.apperception_lock_pct,
            rep.veto_redirect_pct,
            rep.emergent_biopic.amor_fati_craft_sages,
            rep.emergent_biopic.ressentiment_rivals,
            rep.emergent_biopic.foucault_care_balancers,
            rep.supply_report.mean_fill_rate_01,
            rep.supply_report.bom_real_units_consumed,
        );
    }
}
