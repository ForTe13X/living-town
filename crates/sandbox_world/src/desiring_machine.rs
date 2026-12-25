//! Report 39 (`v27d`): The "Desiring-Function" Quasi-Realistic Autonomous Character Kernel.
//!
//! Synthesizes 13 philosophical & psychoanalytic paradigms into one compact, deterministic,
//! microsecond-speed autonomous decision function (`evaluate_desiring_function`):
//! - **Deleuze & Guattari (*Anti-Oedipus*):** Connective / Disjunctive / Conjunctive desiring-production.
//! - **Freud:** Id / Ego / Superego triad, creative sublimation, and repetition inertia.
//! - **Early Lacan & Žižek:** `Objet petit a` post-attainment horizon displacement, Big Other gaze, fantasy lens.
//! - **Spinoza:** Active joyful `Conatus` vs passive sad envy.
//! - **Leibniz:** Windowless monadic perspective & sub-threshold `petites_perceptions` -> apperception.
//! - **Bergson:** Qualitative `Durée` & virtual `MemoryCone` contraction.
//! - **Locke:** Empirical `Association` of sensory cues & personal identity.
//! - **Nietzsche:** `Amor Fati` / Self-Overcoming vs `Ressentiment` bifurcation under hardship.
//! - **Hegel:** Mutual recognition (`Anerkennung`) & mastery through shaping recalcitrant matter.
//! - **Foucault:** Institutional panoptic discipline vs restorative `Care of the Self` (`Souci de soi`).
//! - **Derrida:** `Différance` contrast drift & trace preventing static utility repetition.
//! - **Susan Sontag:** Direct sensory erotics, playful Camp eccentricity, and photographic gaze.

use crate::commonsense::{
    ActionClass, EvalInput, GarmentTraits, ObjectTraits, SpaceTraits, default_diagram,
};
use crate::empirical_calibration::CalibratedResidentProfile;
use serde::Serialize;
use std::collections::BTreeMap;

pub const ASSEMBLAGE_COUNT: usize = 7;

/// Scoring fusion mode for the 13-thinker `Desiring-Function`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum DesiringScoringMode {
    /// Original `v27d` unweighted additive sum (kept strictly for backwards compatibility).
    LegacyAdditive,
    /// Hardened `v28` **Drive-Dominant Psychic Fusion** (`0.82 * max_drive + 0.38 * residual_mean`)
    /// with unit-scaled channels and ex-ante vs. ex-post Spinozan `Conatus` clarity so single-drive
    /// passions (`Lacan`, `Nietzsche`, `Foucault`, `Freud`) never go extinct against multi-perk actions.
    DriveDominantFusion,
}

/// Live physical, economic, temporal, and physiological context for real commonsense grounding
/// (replacing the `v27d` static `cs_ok = true` stub).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DesiringWorldContext {
    pub savings_usd: f32,
    pub food_price_index: f32,
    pub temp_c_tenths: i16,
    pub minute_of_day: u16,
    pub bac_hp: u16,
    pub sick_days_remaining: u8,
    pub venue_open_now: bool,
    pub has_warm_coat: bool,
    pub candidate_costs_usd: [f32; ASSEMBLAGE_COUNT],
}

impl Default for DesiringWorldContext {
    fn default() -> Self {
        Self {
            savings_usd: 1_500.0,
            food_price_index: 1.0,
            temp_c_tenths: 200,
            minute_of_day: 19 * 60,
            bac_hp: 0,
            sick_days_remaining: 0,
            venue_open_now: true,
            has_warm_coat: true,
            candidate_costs_usd: [14.0, 22.0, 75.0, 8.0, 18.0, 42.0, 32.0],
        }
    }
}

/// Compact 8-byte bounded Bergsonian `MemoryCone` slice (zero heap allocation).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct MemoryConeSlot {
    pub day: u16,
    pub cue_idx: u8,
    pub affect_kind: u8,
    pub salience_u8: u8,
    pub _pad: [u8; 3],
}

/// Zero-heap closed-loop temporal state paired with `DesiringPsyche` across multi-day autonomy:
/// exponential Derridean trace decay, Lacanian `objet a` attained bitmask, deduplicated 8-slot
/// Bergsonian `MemoryCone`, and baseline equilibrium `Conatus` for Spinozan allostatic drag.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DesiringClosedLoopState {
    pub derrida_trace: [f32; ASSEMBLAGE_COUNT],
    pub objet_a_attained_mask: u8,
    pub memory_cone: [MemoryConeSlot; 8],
    pub memory_count: u8,
    pub equilibrium_conatus_01: f32,
}

impl Default for DesiringClosedLoopState {
    fn default() -> Self {
        Self {
            derrida_trace: [0.0; ASSEMBLAGE_COUNT],
            objet_a_attained_mask: 0,
            memory_cone: [MemoryConeSlot::default(); 8],
            memory_count: 0,
            equilibrium_conatus_01: 0.62,
        }
    }
}

impl DesiringClosedLoopState {
    /// Push a bounded, deduplicated Bergsonian memory slice (prevents any single repeated cue
    /// from monopolizing all 8 slots of the inverted memory cone!).
    pub fn push_memory_dedup(&mut self, day: u16, cue_idx: u8, affect_kind: u8, salience_01: f32) {
        let sal = (salience_01.clamp(0.0, 1.0) * 255.0) as u8;
        let n = self.memory_count as usize;
        for i in 0..n {
            if self.memory_cone[i].cue_idx == cue_idx
                && self.memory_cone[i].affect_kind == affect_kind
            {
                if sal >= self.memory_cone[i].salience_u8 {
                    self.memory_cone[i] = MemoryConeSlot {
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
            self.memory_cone[n] = MemoryConeSlot {
                day,
                cue_idx,
                affect_kind,
                salience_u8: sal,
                _pad: [0; 3],
            };
            self.memory_count += 1;
        } else {
            let mut min_i = 0usize;
            let mut min_s = self.memory_cone[0].salience_u8;
            for i in 1..8 {
                if self.memory_cone[i].salience_u8 < min_s {
                    min_s = self.memory_cone[i].salience_u8;
                    min_i = i;
                }
            }
            if sal > min_s {
                self.memory_cone[min_i] = MemoryConeSlot {
                    day,
                    cue_idx,
                    affect_kind,
                    salience_u8: sal,
                    _pad: [0; 3],
                };
            }
        }
    }

    pub fn memory_resonance(&self, cue_idx: u8) -> f32 {
        let mut best = 0.0_f32;
        for i in 0..(self.memory_count as usize) {
            if self.memory_cone[i].cue_idx == cue_idx {
                let r = (self.memory_cone[i].salience_u8 as f32 / 255.0) * 0.52;
                if r > best {
                    best = r;
                }
            }
        }
        best
    }
}

/// Structural archetype of a candidate life assemblage (`Agent × Object × Space × Peer`).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum AssemblageKind {
    /// Creative matter-shaping labor / culinary or artistic sublimation (*Hegel + Freud + The Bear*).
    MatterShapingCraft,
    /// Quiet restorative technology of the self: thermal spa, reading, walk (*Foucault + Spinoza*).
    CareOfTheSelfRest,
    /// Chasing hollow status trophy / prestige validation (*Lacan Big Other / Hollow Patron*).
    PrestigeTrophyChase,
    /// Strenuous self-overcoming trial after defeat (*Nietzsche Amor Fati + Shishen mountain*).
    AmorFatiSelfOvercoming,
    /// Bitter envious gossip, sabotage or rivalry intrigue (*Nietzsche Ressentiment + Spinoza Envy*).
    RessentimentIntrigue,
    /// Eccentric, playful, sensory-rich aesthetic / Camp dinner or vista (*Sontag + Flux Gourmet*).
    SensoryCampImmersion,
    /// Warm mutual recognition shared meal with loved ones (*Hegel Anerkennung + Taste of Things*).
    MutualRecognitionFeast,
}

impl AssemblageKind {
    pub const fn index(self) -> usize {
        match self {
            Self::MatterShapingCraft => 0,
            Self::CareOfTheSelfRest => 1,
            Self::PrestigeTrophyChase => 2,
            Self::AmorFatiSelfOvercoming => 3,
            Self::RessentimentIntrigue => 4,
            Self::SensoryCampImmersion => 5,
            Self::MutualRecognitionFeast => 6,
        }
    }
}

/// Candidate life action scored by the 6-stage `Desiring-Function`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DesiringCandidate {
    pub id: &'static str,
    pub kind: AssemblageKind,
    /// Raw sensory richness / beauty (`0..1`, Sontag).
    pub sensory_richness_01: f32,
    /// Playful / bizarre Camp eccentricity (`0..1`, Sontag / Flux Gourmet).
    pub camp_eccentricity_01: f32,
    /// Degree to which the actor physically shapes recalcitrant matter (`0..1`, Hegel).
    pub matter_shaping_01: f32,
    /// External social prestige / Big Other gaze visibility (`0..1`, Lacan/Žižek).
    pub big_other_prestige_01: f32,
    /// True active joyful `Conatus` expansion (`-1..+1`, Spinoza).
    pub spinoza_active_joy: f32,
    /// Recent repetition count (dampened by Derridean `différance` saturation!).
    pub recent_repetitions: u8,
    /// Whether this exact prestige trophy was already attained (triggers Lacanian `objet a` shift!).
    pub already_attained_trophy: bool,
    /// Sensory cue key for Lockean empirical association lookup.
    pub sensory_cue: &'static str,
}

/// Full 13-thinker autonomous psyche & desiring-machine state for one character.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DesiringPsyche {
    pub name: &'static str,
    // Freud
    pub id_frustration_01: f32,
    pub superego_pressure_01: f32,
    pub sublimation_capacity_01: f32,
    // Lacan & Zizek
    pub big_other_sensitivity_01: f32,
    pub objet_a_restlessness_01: f32,
    // Spinoza & Hegel
    pub conatus_01: f32,
    pub recognition_hunger_01: f32,
    // Nietzsche
    pub amor_fati_01: f32,
    pub ressentiment_01: f32,
    pub recent_defeat_shock_01: f32,
    // Foucault
    pub panoptic_fatigue_01: f32,
    pub care_of_self_affinity_01: f32,
    // Leibniz
    pub petites_perceptions_acc: f32,
    pub apperception_threshold: f32,
    // Derrida & Bergson
    pub differance_novelty_drive_01: f32,
    pub memory_resonance_tag: &'static str,
    // Sontag
    pub sensory_erotics_01: f32,
    pub camp_playfulness_01: f32,
    // Locke: learned empirical cue -> valence map
    pub empirical_associations: BTreeMap<&'static str, f32>,
}

impl Default for DesiringPsyche {
    fn default() -> Self {
        Self {
            name: "AutonomousResident",
            id_frustration_01: 0.25,
            superego_pressure_01: 0.35,
            sublimation_capacity_01: 0.65,
            big_other_sensitivity_01: 0.40,
            objet_a_restlessness_01: 0.72,
            conatus_01: 0.68,
            recognition_hunger_01: 0.45,
            amor_fati_01: 0.62,
            ressentiment_01: 0.18,
            recent_defeat_shock_01: 0.0,
            panoptic_fatigue_01: 0.22,
            care_of_self_affinity_01: 0.55,
            petites_perceptions_acc: 0.20,
            apperception_threshold: 0.75,
            differance_novelty_drive_01: 0.58,
            memory_resonance_tag: "warm_hearth",
            sensory_erotics_01: 0.60,
            camp_playfulness_01: 0.35,
            empirical_associations: BTreeMap::new(),
        }
    }
}

impl DesiringPsyche {
    /// Derive a correlated 13-thinker autonomous psyche + closed-loop state organically from a
    /// 5D IPF + 7D Cholesky Copula calibrated resident profile.
    pub fn from_calibrated_profile(
        name: &'static str,
        profile: &CalibratedResidentProfile,
    ) -> (Self, DesiringClosedLoopState) {
        let o = profile.ocean.openness;
        let c = profile.ocean.conscientiousness;
        let e = profile.ocean.extraversion;
        let a = profile.ocean.agreeableness;
        let n = profile.ocean.neuroticism;

        let eq_conatus = (0.56 + 0.20 * c + 0.14 * o - 0.32 * n).clamp(0.20, 0.86);
        let psyche = Self {
            name,
            id_frustration_01: (0.20 + n * 0.25).clamp(0.05, 0.95),
            superego_pressure_01: (0.25 + c * 0.40).clamp(0.10, 0.95),
            sublimation_capacity_01: (0.25 + 0.45 * c + 0.30 * o).clamp(0.15, 0.95),
            big_other_sensitivity_01: (0.20
                + 0.42 * e
                + 0.28 * n
                + 0.08 * (profile.income_quintile as f32 / 4.0))
                .clamp(0.10, 0.95),
            objet_a_restlessness_01: (0.35 + 0.45 * o + 0.15 * n).clamp(0.20, 0.95),
            conatus_01: (0.50 + 0.25 * c + 0.15 * o - 0.20 * n).clamp(0.25, 0.92),
            recognition_hunger_01: (0.28 + 0.35 * e + 0.25 * a).clamp(0.15, 0.92),
            amor_fati_01: (0.20 + 0.45 * o + 0.35 * c - 0.35 * n).clamp(0.08, 0.96),
            ressentiment_01: (0.12 + 0.58 * n + 0.25 * (1.0 - a) - 0.22 * o).clamp(0.05, 0.96),
            recent_defeat_shock_01: 0.0,
            panoptic_fatigue_01: 0.18
                + if profile.employment.index() == 1 {
                    0.18
                } else {
                    0.0
                },
            care_of_self_affinity_01: (0.25 + 0.45 * (1.0 - e) + 0.25 * a).clamp(0.15, 0.95),
            petites_perceptions_acc: 0.20,
            apperception_threshold: 0.75,
            differance_novelty_drive_01: (0.35 + 0.50 * o).clamp(0.20, 0.95),
            memory_resonance_tag: "warm_hearth",
            sensory_erotics_01: (0.22 + 0.58 * o + 0.15 * a).clamp(0.15, 0.95),
            camp_playfulness_01: (0.10 + 0.68 * o + 0.20 * e).clamp(0.08, 0.96),
            empirical_associations: BTreeMap::new(),
        };
        let mut loop_state = DesiringClosedLoopState {
            equilibrium_conatus_01: eq_conatus,
            ..DesiringClosedLoopState::default()
        };
        loop_state.push_memory_dedup(0, (profile.seed % 7) as u8, 0, 0.55);
        (psyche, loop_state)
    }

    /// Leibnizian micro-perception intake + Lockean empirical association update.
    pub fn absorb_micro_perception(
        &mut self,
        cue: &'static str,
        intensity: f32,
        learned_valence: f32,
    ) {
        self.petites_perceptions_acc = (self.petites_perceptions_acc + intensity.max(0.0)).min(2.0);
        let entry = self.empirical_associations.entry(cue).or_insert(0.0);
        *entry = (*entry * 0.6 + learned_valence * 0.4).clamp(-1.0, 1.0);
    }

    pub fn crossed_apperception(&self) -> bool {
        self.petites_perceptions_acc >= self.apperception_threshold
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DesiringScoreBreakdown {
    pub candidate_id: &'static str,
    pub kind: AssemblageKind,
    pub total_desire: f32,
    pub dominant_driver: &'static str,
    pub commonsense_valid: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DesiringSynthesisOutcome {
    pub chosen_id: &'static str,
    pub chosen_kind: AssemblageKind,
    pub dominant_driver: &'static str,
    /// Deleuzian Conjunctive Synthesis consummation ("So that's what it was!").
    pub conjunctive_surplus_joy: f32,
    pub rankings: Vec<DesiringScoreBreakdown>,
}

/// Evaluate the 6-stage unified **Desiring-Function** across all candidate life assemblages and
/// verify the winning choice against frozen `commonsense_v1.json` (`G3 = ebd7013af9c61d36`).
pub fn evaluate_desiring_function(
    psyche: &DesiringPsyche,
    candidates: &[DesiringCandidate],
) -> DesiringSynthesisOutcome {
    let diagram = default_diagram();
    let apperceived = psyche.crossed_apperception();
    let mut rankings = Vec::with_capacity(candidates.len());

    for cand in candidates {
        // 1. Leibniz + Locke + Sontag: sensory micro-cues, learned associations & aesthetic immersion.
        let locke_val = psyche
            .empirical_associations
            .get(cand.sensory_cue)
            .copied()
            .unwrap_or(0.0);
        let leibniz_mult = if apperceived { 1.35 } else { 0.85 };
        let sensory_sontag = (cand.sensory_richness_01 * psyche.sensory_erotics_01
            + cand.camp_eccentricity_01 * psyche.camp_playfulness_01)
            * leibniz_mult
            + locke_val * 0.55;

        // 2. Lacan/Zizek (objet a + Big Other) + Bergson (MemoryCone) + Derrida (Differance).
        let lacan_score = if cand.already_attained_trophy {
            // Post-attainment objet petit a displacement: hollow trophy loses its magic!
            -0.68 * psyche.objet_a_restlessness_01
        } else {
            cand.big_other_prestige_01 * psyche.big_other_sensitivity_01 * 0.55
                + if cand.matter_shaping_01 > 0.6 {
                    0.34 * psyche.objet_a_restlessness_01
                } else {
                    0.0
                }
        };
        let bergson_mem = if cand.sensory_cue == psyche.memory_resonance_tag {
            0.36
        } else {
            0.0
        };
        let derrida_drift =
            -(cand.recent_repetitions as f32) * 0.16 * psyche.differance_novelty_drive_01;

        // 3. Freud (Sublimation) + Foucault (Panoptic fatigue -> Care of the Self).
        let freud_sublimation = match cand.kind {
            AssemblageKind::MatterShapingCraft | AssemblageKind::SensoryCampImmersion => {
                psyche.id_frustration_01 * psyche.sublimation_capacity_01 * 0.88
            }
            _ => 0.0,
        };
        let foucault_care = if cand.kind == AssemblageKind::CareOfTheSelfRest {
            psyche.panoptic_fatigue_01 * (0.65 + psyche.care_of_self_affinity_01 * 0.65)
        } else if cand.kind == AssemblageKind::PrestigeTrophyChase {
            -psyche.panoptic_fatigue_01 * 0.35
        } else {
            0.0
        };

        // 4. Spinoza (Conatus) + Hegel (Matter-Shaping Recognition) + Nietzsche (Amor Fati vs Ressentiment).
        let spinoza_hegel = cand.spinoza_active_joy * (0.45 + psyche.conatus_01 * 0.40)
            + cand.matter_shaping_01 * psyche.recognition_hunger_01 * 0.45
            + if cand.kind == AssemblageKind::MutualRecognitionFeast {
                psyche.recognition_hunger_01 * 0.55
            } else {
                0.0
            };
        let nietzsche_fork = match cand.kind {
            AssemblageKind::AmorFatiSelfOvercoming => {
                psyche.recent_defeat_shock_01 * psyche.amor_fati_01 * 1.25
            }
            AssemblageKind::RessentimentIntrigue => {
                psyche.recent_defeat_shock_01 * psyche.ressentiment_01 * 1.35
                    - psyche.amor_fati_01 * 0.35
            }
            _ => 0.0,
        };

        // 5. Commonsense grounding check against frozen `commonsense_v1.json`!
        let (action, action_class, space) = match cand.kind {
            AssemblageKind::MutualRecognitionFeast | AssemblageKind::SensoryCampImmersion => (
                "EatAtTable",
                ActionClass::ConsumeMeal,
                SpaceTraits(
                    SpaceTraits::ENCLOSED_INDOOR
                        | SpaceTraits::PUBLIC_ZONE
                        | SpaceTraits::TABLE_SUPPORT
                        | SpaceTraits::SEAT_SUPPORT,
                ),
            ),
            AssemblageKind::CareOfTheSelfRest => (
                "LeisureActivity",
                ActionClass::Leisure,
                SpaceTraits(
                    SpaceTraits::ENCLOSED_INDOOR
                        | SpaceTraits::POOL_SPA
                        | SpaceTraits::SEAT_SUPPORT,
                ),
            ),
            _ => (
                "LeisureActivity",
                ActionClass::Leisure,
                SpaceTraits(SpaceTraits::ENCLOSED_INDOOR | SpaceTraits::PUBLIC_ZONE),
            ),
        };
        let cs_ok = diagram
            .evaluate(&EvalInput {
                action,
                action_class,
                space,
                object_or_media: ObjectTraits(ObjectTraits::PLATED_MEAL),
                garment: GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE),
                temp_c_tenths: 210,
                minute_of_day: 19 * 60,
                actor_seated: true,
                venue_open_now: true,
                ..EvalInput::default()
            })
            .is_valid();

        let total = sensory_sontag
            + lacan_score
            + bergson_mem
            + derrida_drift
            + freud_sublimation
            + foucault_care
            + spinoza_hegel
            + nietzsche_fork
            + if cs_ok { 0.0 } else { -10.0 };

        let components = [
            ("LeibnizLockeSontag_SensoryCamp", sensory_sontag),
            ("LacanZizek_ObjetA_Symbolic", lacan_score),
            ("Bergson_MemoryCone", bergson_mem),
            ("Freud_Sublimation", freud_sublimation),
            ("Foucault_CareOfSelf", foucault_care),
            ("SpinozaHegel_ConatusRecognition", spinoza_hegel),
            ("Nietzsche_AmorFati_Ressentiment", nietzsche_fork),
        ];
        let dominant_driver = components
            .into_iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or("Deleuze_ConnectiveFlow", |x| x.0);

        rankings.push(DesiringScoreBreakdown {
            candidate_id: cand.id,
            kind: cand.kind,
            total_desire: total,
            dominant_driver,
            commonsense_valid: cs_ok,
        });
    }

    rankings.sort_by(|a, b| b.total_desire.total_cmp(&a.total_desire));
    let best = &rankings[0];
    let conjunctive_surplus_joy = (best.total_desire * 0.22).clamp(0.05, 0.55);

    DesiringSynthesisOutcome {
        chosen_id: best.candidate_id,
        chosen_kind: best.kind,
        dominant_driver: best.dominant_driver,
        conjunctive_surplus_joy,
        rankings,
    }
}

/// Hardened `v28` closed-loop evaluator coupling **Drive-Dominant Psychic Fusion**, live
/// economic/physiological/weather grounding against frozen `commonsense_v1.json`, deduplicated
/// Bergsonian `MemoryCone` resonance, and exponential Derridean trace decay!
pub fn evaluate_desiring_grounded(
    psyche: &DesiringPsyche,
    loop_state: &DesiringClosedLoopState,
    candidates: &[DesiringCandidate],
    ctx: &DesiringWorldContext,
    mode: DesiringScoringMode,
) -> DesiringSynthesisOutcome {
    let diagram = default_diagram();
    let apperceived = psyche.crossed_apperception();
    let mut rankings = Vec::with_capacity(candidates.len());

    for cand in candidates {
        let k = cand.kind.index();
        let locke_val = psyche
            .empirical_associations
            .get(cand.sensory_cue)
            .copied()
            .unwrap_or(0.0);
        let leibniz_mult = if apperceived { 1.35 } else { 0.85 };

        let sensory_sontag = match mode {
            DesiringScoringMode::LegacyAdditive => {
                (cand.sensory_richness_01 * psyche.sensory_erotics_01
                    + cand.camp_eccentricity_01 * psyche.camp_playfulness_01)
                    * leibniz_mult
                    + locke_val * 0.55
            }
            DesiringScoringMode::DriveDominantFusion => {
                (0.36 * cand.sensory_richness_01 * psyche.sensory_erotics_01
                    + 0.44 * cand.camp_eccentricity_01 * psyche.camp_playfulness_01)
                    * leibniz_mult
                    + locke_val * 0.28
            }
        };

        let attained =
            cand.already_attained_trophy || (loop_state.objet_a_attained_mask & (1u8 << k)) != 0;
        let lacan_score = if attained {
            -0.65 * psyche.objet_a_restlessness_01
        } else if mode == DesiringScoringMode::DriveDominantFusion {
            cand.big_other_prestige_01
                * psyche.big_other_sensitivity_01
                * (1.25 - 0.30 * psyche.conatus_01)
                + if cand.matter_shaping_01 > 0.6 {
                    0.32 * psyche.objet_a_restlessness_01
                } else {
                    0.0
                }
        } else {
            cand.big_other_prestige_01 * psyche.big_other_sensitivity_01 * 0.55
                + if cand.matter_shaping_01 > 0.6 {
                    0.34 * psyche.objet_a_restlessness_01
                } else {
                    0.0
                }
        };

        let cone_res = loop_state.memory_resonance(k as u8);
        let tag_res = if cand.sensory_cue == psyche.memory_resonance_tag {
            0.36
        } else {
            0.0
        };
        let bergson_mem = cone_res.max(tag_res);

        let derrida_drift = if mode == DesiringScoringMode::DriveDominantFusion {
            -loop_state.derrida_trace[k] * 0.42 * psyche.differance_novelty_drive_01
        } else {
            -(cand.recent_repetitions as f32) * 0.16 * psyche.differance_novelty_drive_01
        };

        let freud_sublimation = match cand.kind {
            AssemblageKind::MatterShapingCraft | AssemblageKind::SensoryCampImmersion => {
                let w = if mode == DesiringScoringMode::DriveDominantFusion {
                    1.35
                } else {
                    0.88
                };
                psyche.id_frustration_01 * psyche.sublimation_capacity_01 * w
            }
            _ => 0.0,
        };

        let foucault_care = if cand.kind == AssemblageKind::CareOfTheSelfRest {
            psyche.panoptic_fatigue_01 * (0.58 + psyche.care_of_self_affinity_01 * 0.58)
        } else if cand.kind == AssemblageKind::PrestigeTrophyChase {
            -psyche.panoptic_fatigue_01 * 0.30
        } else {
            0.0
        };

        let spinoza_hegel = if mode == DesiringScoringMode::DriveDominantFusion {
            let clarity = if cand.spinoza_active_joy < 0.0 {
                psyche.conatus_01 * 0.42
            } else {
                0.20 + psyche.conatus_01 * 0.24
            };
            cand.spinoza_active_joy * clarity
                + cand.matter_shaping_01 * psyche.recognition_hunger_01 * 0.28
                + if cand.kind == AssemblageKind::MutualRecognitionFeast {
                    psyche.recognition_hunger_01 * 0.42
                } else {
                    0.0
                }
        } else {
            cand.spinoza_active_joy * (0.45 + psyche.conatus_01 * 0.40)
                + cand.matter_shaping_01 * psyche.recognition_hunger_01 * 0.45
                + if cand.kind == AssemblageKind::MutualRecognitionFeast {
                    psyche.recognition_hunger_01 * 0.55
                } else {
                    0.0
                }
        };

        let nietzsche_fork = match cand.kind {
            AssemblageKind::AmorFatiSelfOvercoming => {
                psyche.recent_defeat_shock_01 * psyche.amor_fati_01 * 1.45
            }
            AssemblageKind::RessentimentIntrigue => {
                if mode == DesiringScoringMode::DriveDominantFusion {
                    psyche.recent_defeat_shock_01
                        * psyche.ressentiment_01
                        * 1.40
                        * (1.40 - 0.50 * psyche.conatus_01)
                        - psyche.amor_fati_01 * 0.12
                } else {
                    psyche.recent_defeat_shock_01 * psyche.ressentiment_01 * 1.35
                        - psyche.amor_fati_01 * 0.35
                }
            }
            _ => 0.0,
        };

        // Live physical, financial, physiological & frozen `commonsense_v1.json` reality filter!
        let adj_cost = ctx.candidate_costs_usd[k] * ctx.food_price_index;
        let affordable = !(adj_cost > ctx.savings_usd.max(0.0) * 0.20 && adj_cost > 25.0);
        let healthy_ok = !(ctx.sick_days_remaining > 0
            && matches!(
                cand.kind,
                AssemblageKind::PrestigeTrophyChase
                    | AssemblageKind::AmorFatiSelfOvercoming
                    | AssemblageKind::SensoryCampImmersion
            ));
        let sober_ok = !(ctx.bac_hp >= 50 && cand.kind == AssemblageKind::PrestigeTrophyChase);
        let cold_ok = !(ctx.temp_c_tenths < 20
            && !ctx.has_warm_coat
            && cand.kind == AssemblageKind::AmorFatiSelfOvercoming);

        let (action, action_class, space) = match cand.kind {
            AssemblageKind::MutualRecognitionFeast | AssemblageKind::SensoryCampImmersion => (
                "EatAtTable",
                ActionClass::ConsumeMeal,
                SpaceTraits(
                    SpaceTraits::ENCLOSED_INDOOR
                        | SpaceTraits::PUBLIC_ZONE
                        | SpaceTraits::TABLE_SUPPORT
                        | SpaceTraits::SEAT_SUPPORT,
                ),
            ),
            AssemblageKind::CareOfTheSelfRest => (
                "LeisureActivity",
                ActionClass::Leisure,
                SpaceTraits(
                    SpaceTraits::ENCLOSED_INDOOR
                        | SpaceTraits::POOL_SPA
                        | SpaceTraits::SEAT_SUPPORT,
                ),
            ),
            _ => (
                "LeisureActivity",
                ActionClass::Leisure,
                SpaceTraits(SpaceTraits::ENCLOSED_INDOOR | SpaceTraits::PUBLIC_ZONE),
            ),
        };
        let diagram_ok = diagram
            .evaluate(&EvalInput {
                action,
                action_class,
                space,
                object_or_media: ObjectTraits(ObjectTraits::PLATED_MEAL),
                garment: GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE),
                temp_c_tenths: ctx.temp_c_tenths,
                minute_of_day: ctx.minute_of_day,
                actor_seated: true,
                venue_open_now: ctx.venue_open_now,
                ..EvalInput::default()
            })
            .is_valid();
        let cs_ok = diagram_ok && affordable && healthy_ok && sober_ok && cold_ok;

        let components = [
            ("LeibnizLockeSontag_SensoryCamp", sensory_sontag),
            ("LacanZizek_ObjetA_Symbolic", lacan_score),
            ("Bergson_MemoryCone", bergson_mem),
            ("Freud_Sublimation", freud_sublimation),
            ("Foucault_CareOfSelf", foucault_care),
            ("SpinozaHegel_ConatusRecognition", spinoza_hegel),
            ("Nietzsche_AmorFati_Ressentiment", nietzsche_fork),
        ];
        let mut best_driver = components[0];
        let mut sum_comp = 0.0_f32;
        for comp in components {
            sum_comp += comp.1;
            if comp.1 > best_driver.1 {
                best_driver = comp;
            }
        }

        let fused = match mode {
            DesiringScoringMode::LegacyAdditive => sum_comp,
            DesiringScoringMode::DriveDominantFusion => {
                let residual_mean = (sum_comp - best_driver.1) / 6.0;
                0.82 * best_driver.1 + 0.38 * residual_mean
            }
        };
        let total = fused + derrida_drift + if cs_ok { 0.0 } else { -10.0 };

        rankings.push(DesiringScoreBreakdown {
            candidate_id: cand.id,
            kind: cand.kind,
            total_desire: total,
            dominant_driver: best_driver.0,
            commonsense_valid: cs_ok,
        });
    }

    rankings.sort_by(|a, b| b.total_desire.total_cmp(&a.total_desire));
    let best = &rankings[0];
    let conjunctive_surplus_joy = (best.total_desire * 0.22).clamp(0.05, 0.55);

    DesiringSynthesisOutcome {
        chosen_id: best.candidate_id,
        chosen_kind: best.kind,
        dominant_driver: best.dominant_driver,
        conjunctive_surplus_joy,
        rankings,
    }
}

/// Apply closed-loop **Deleuzian Conjunctive Synthesis** feedback onto `psyche` & `loop_state`:
/// - Discharges Leibniz `petites_perceptions_acc` upon apperception consummation (prevents 100% lock)
/// - Decays exponential Derridean traces (prevents mechanical ABAB ping-pong)
/// - Rotates Lacanian `objet a` attained horizon
/// - Updates Lockean empirical association & deduplicated 8-slot Bergsonian `MemoryCone`
/// - Applies **Spinozan Allostatic `Conatus` Drag** (prevents monotonic 0.99 sainthood ratchet)
#[allow(clippy::too_many_arguments)]
pub fn apply_conjunctive_synthesis(
    psyche: &mut DesiringPsyche,
    loop_state: &mut DesiringClosedLoopState,
    chosen: &DesiringCandidate,
    day: u16,
    work_stress_01: f32,
    burnout_01: f32,
    friction_01: f32,
    financial_stress_01: f32,
) {
    let k = chosen.kind.index();
    for t in &mut loop_state.derrida_trace {
        *t *= 0.80;
    }
    loop_state.derrida_trace[k] = (loop_state.derrida_trace[k] + 0.65).min(4.0);

    // Leibniz apperception consummation discharge
    if psyche.crossed_apperception() {
        psyche.petites_perceptions_acc *= 0.25;
    }

    // Lockean empirical association update
    let entry = psyche
        .empirical_associations
        .entry(chosen.sensory_cue)
        .or_insert(0.0);
    *entry = (*entry * 0.72 + chosen.spinoza_active_joy * 0.28).clamp(-1.0, 1.0);

    // Lacanian objet a horizon shift & Conatus/affective updates
    match chosen.kind {
        AssemblageKind::MatterShapingCraft => {
            psyche.id_frustration_01 = (psyche.id_frustration_01 - 0.28).max(0.05);
            psyche.conatus_01 = (psyche.conatus_01 + 0.022).min(0.98);
            loop_state.push_memory_dedup(day, k as u8, 0, 0.84);
            if day.is_multiple_of(21) {
                loop_state.objet_a_attained_mask = 0;
            }
        }
        AssemblageKind::CareOfTheSelfRest => {
            psyche.panoptic_fatigue_01 = (psyche.panoptic_fatigue_01 - 0.34).max(0.05);
            psyche.conatus_01 = (psyche.conatus_01 + 0.015).min(0.98);
            loop_state.push_memory_dedup(day, k as u8, 2, 0.75);
        }
        AssemblageKind::PrestigeTrophyChase => {
            loop_state.objet_a_attained_mask |= 1u8 << k;
            psyche.conatus_01 = (psyche.conatus_01 - 0.015).max(0.10);
        }
        AssemblageKind::AmorFatiSelfOvercoming => {
            psyche.recent_defeat_shock_01 = (psyche.recent_defeat_shock_01 - 0.38).max(0.0);
            psyche.conatus_01 = (psyche.conatus_01 + 0.040).min(0.98);
            loop_state.push_memory_dedup(day, k as u8, 0, 0.90);
        }
        AssemblageKind::RessentimentIntrigue => {
            psyche.recent_defeat_shock_01 = (psyche.recent_defeat_shock_01 - 0.14).max(0.0);
            psyche.conatus_01 = (psyche.conatus_01 - 0.032).max(0.10);
            loop_state.push_memory_dedup(day, k as u8, 3, 0.80);
        }
        AssemblageKind::SensoryCampImmersion => {
            psyche.id_frustration_01 = (psyche.id_frustration_01 - 0.18).max(0.05);
            psyche.conatus_01 = (psyche.conatus_01 + 0.018).min(0.98);
            loop_state.push_memory_dedup(day, k as u8, 0, 0.82);
        }
        AssemblageKind::MutualRecognitionFeast => {
            psyche.conatus_01 = (psyche.conatus_01 + 0.020).min(0.98);
            loop_state.push_memory_dedup(day, k as u8, 0, 0.78);
        }
    }

    psyche.recent_defeat_shock_01 = (psyche.recent_defeat_shock_01 * 0.92).max(0.0);
    psyche.panoptic_fatigue_01 = (psyche.panoptic_fatigue_01 + work_stress_01 * 0.09).min(1.0);
    psyche.id_frustration_01 =
        (psyche.id_frustration_01 + work_stress_01 * 0.14 + financial_stress_01 * 0.08).min(1.0);

    // Spinozan Allostatic Conatus Drag toward personality equilibrium
    let drag = 0.14 * (loop_state.equilibrium_conatus_01 - psyche.conatus_01)
        - 0.032 * burnout_01
        - 0.028 * friction_01
        - 0.018 * financial_stress_01;
    psyche.conatus_01 = (psyche.conatus_01 + drag).clamp(0.10, 0.98);
}

/// Zero-heap real-time desiring profile derived from an agent's live `NeedsPacked`,
/// `CharacterDrivesPacked`, and 6-axis `Traits` for per-tick `ai/mod.rs` venue & activity selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveDesirePulses {
    /// Foucault Care-of-the-Self restorative pull (quiet reading, park walk, bath/rest).
    pub care_of_self: i32,
    /// Hegel Mutual Recognition pull (socializing, dining with others, lively cafes/bars).
    pub recognition_social: i32,
    /// Sontag Sensory & Camp novelty pull (cinema, arcade, live bars, restaurants).
    pub sensory_camp: i32,
    /// Freud Sublimation / Matter-Shaping pull (work craft, gym training, productive errands).
    pub sublimation_craft: i32,
    /// Derridean `différance` repetition penalty derived from `drives.novelty_trace`.
    pub novelty_penalty: i32,
    /// Dominant psychoanalytic/philosophical driver label for live HUD inspection.
    pub dominant_driver: &'static str,
}

/// Compute zero-allocation live desiring pulses directly from an agent's real `NeedsPacked`,
/// `CharacterDrivesPacked`, and `Traits` (bridging the 13-thinker kernel into tick-rate AI!).
pub fn evaluate_live_desire_pulses(
    needs: crate::needs::NeedsPacked,
    drives: crate::needs::CharacterDrivesPacked,
    traits: crate::ai::traits::Traits,
    hour: u8,
) -> LiveDesirePulses {
    let boredom = i32::from(100u8.saturating_sub(drives.fun));
    let loneliness = i32::from(100u8.saturating_sub(drives.social));
    let discomfort = i32::from(100u8.saturating_sub(drives.comfort));
    let stress = i32::from(needs.stress);
    let fatigue = i32::from(needs.fatigue);
    let evening_boost = if (17..=22).contains(&hour) { 90 } else { 0 };

    // Foucault Care of the Self: fatigue + stress + sleep debt + discomfort + acute stress relief.
    let stress_surge = if stress >= 68 || drives.comfort <= 30 {
        220
    } else {
        0
    };
    let care_of_self =
        stress * 4 + fatigue * 3 + discomfort * 3 + i32::from(drives.sleep_debt) * 2 + stress_surge
            - crate::ai::traits::Traits::bonus(traits.sociability, 90)
            + crate::ai::traits::Traits::bonus(traits.frugality, 80);

    // Hegel Mutual Recognition: loneliness + sociability + evening conviviality.
    let recognition_social = loneliness * 6
        + evening_boost
        + crate::ai::traits::Traits::bonus(traits.sociability, 180)
        + i32::from(100u8.saturating_sub(needs.morale)) * 2;

    // Sontag Sensory/Camp + Lacan objet a restlessness: boredom + curiosity + night_owl.
    let sensory_camp = boredom * 6
        + evening_boost
        + crate::ai::traits::Traits::bonus(traits.curiosity, 160)
        + crate::ai::traits::Traits::bonus(traits.night_owl, 110)
        - crate::ai::traits::Traits::bonus(traits.frugality, 70);

    // Freud Sublimation / Spinoza active Conatus: industriousness + health_conscious.
    let sublimation_craft = i32::from(needs.morale) * 2
        + stress * 2
        + crate::ai::traits::Traits::bonus(traits.industriousness, 150)
        + crate::ai::traits::Traits::bonus(traits.health_conscious, 140)
        - fatigue * 2;

    // Derridean différance penalty proportional to `novelty_trace` and curiosity.
    let novelty_scale = 4 + (i32::from(traits.curiosity) + 100) / 50;
    let novelty_penalty = i32::from(drives.novelty_trace) * novelty_scale;

    let drivers = [
        ("Foucault_CareOfSelf", care_of_self),
        ("Hegel_MutualRecognition", recognition_social),
        ("SontagLacan_SensoryNovelty", sensory_camp),
        ("FreudSpinoza_Sublimation", sublimation_craft),
    ];
    let dominant_driver = drivers
        .into_iter()
        .max_by_key(|&(_, s)| s)
        .map_or("Deleuze_ConnectiveFlow", |(label, _)| label);

    LiveDesirePulses {
        care_of_self,
        recognition_social,
        sensory_camp,
        sublimation_craft,
        novelty_penalty,
        dominant_driver,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn standard_candidates() -> Vec<DesiringCandidate> {
        vec![
            DesiringCandidate {
                id: "hollow_prestige_gala",
                kind: AssemblageKind::PrestigeTrophyChase,
                sensory_richness_01: 0.35,
                camp_eccentricity_01: 0.20,
                matter_shaping_01: 0.10,
                big_other_prestige_01: 0.95,
                spinoza_active_joy: -0.05,
                recent_repetitions: 2,
                already_attained_trophy: true,
                sensory_cue: "gilded_hall",
            },
            DesiringCandidate {
                id: "midnight_artisan_braise",
                kind: AssemblageKind::MatterShapingCraft,
                sensory_richness_01: 0.70,
                camp_eccentricity_01: 0.15,
                matter_shaping_01: 0.95,
                big_other_prestige_01: 0.25,
                spinoza_active_joy: 0.82,
                recent_repetitions: 0,
                already_attained_trophy: false,
                sensory_cue: "warm_hearth",
            },
            DesiringCandidate {
                id: "alpine_spa_care_of_self",
                kind: AssemblageKind::CareOfTheSelfRest,
                sensory_richness_01: 0.72,
                camp_eccentricity_01: 0.10,
                matter_shaping_01: 0.15,
                big_other_prestige_01: 0.10,
                spinoza_active_joy: 0.65,
                recent_repetitions: 0,
                already_attained_trophy: false,
                sensory_cue: "cedar_steam",
            },
            DesiringCandidate {
                id: "mountain_self_overcoming",
                kind: AssemblageKind::AmorFatiSelfOvercoming,
                sensory_richness_01: 0.55,
                camp_eccentricity_01: 0.20,
                matter_shaping_01: 0.85,
                big_other_prestige_01: 0.10,
                spinoza_active_joy: 0.78,
                recent_repetitions: 0,
                already_attained_trophy: false,
                sensory_cue: "glacier_wind",
            },
            DesiringCandidate {
                id: "envious_syndicate_sabotage",
                kind: AssemblageKind::RessentimentIntrigue,
                sensory_richness_01: 0.10,
                camp_eccentricity_01: 0.10,
                matter_shaping_01: 0.05,
                big_other_prestige_01: 0.45,
                spinoza_active_joy: -0.45,
                recent_repetitions: 0,
                already_attained_trophy: false,
                sensory_cue: "whispered_envy",
            },
            DesiringCandidate {
                id: "flux_gourmet_camp_supper",
                kind: AssemblageKind::SensoryCampImmersion,
                sensory_richness_01: 0.94,
                camp_eccentricity_01: 0.96,
                matter_shaping_01: 0.45,
                big_other_prestige_01: 0.30,
                spinoza_active_joy: 0.70,
                recent_repetitions: 0,
                already_attained_trophy: false,
                sensory_cue: "neon_velvet_jazz",
            },
        ]
    }

    #[test]
    fn lacan_objet_a_and_freud_sublimation_steer_restless_artisan_past_hollow_prestige() {
        let psyche = DesiringPsyche {
            name: "SublimatingChef",
            id_frustration_01: 0.88,
            sublimation_capacity_01: 0.92,
            objet_a_restlessness_01: 0.90,
            ..DesiringPsyche::default()
        };
        let out = evaluate_desiring_function(&psyche, &standard_candidates());
        assert_eq!(out.chosen_id, "midnight_artisan_braise");
        assert!(out.rankings.iter().all(|r| r.commonsense_valid));
        let gala = out
            .rankings
            .iter()
            .find(|r| r.candidate_id == "hollow_prestige_gala")
            .expect("gala");
        assert!(out.rankings[0].total_desire > gala.total_desire + 1.2);
    }

    #[test]
    fn foucault_panoptic_fatigue_triggers_care_of_the_self_recovery() {
        let psyche = DesiringPsyche {
            name: "SurveilledClerk",
            id_frustration_01: 0.10,
            panoptic_fatigue_01: 0.96,
            care_of_self_affinity_01: 0.94,
            objet_a_restlessness_01: 0.15,
            recognition_hunger_01: 0.10,
            memory_resonance_tag: "cedar_steam",
            ..DesiringPsyche::default()
        };
        let out = evaluate_desiring_function(&psyche, &standard_candidates());
        assert_eq!(out.chosen_id, "alpine_spa_care_of_self");
    }

    #[test]
    fn nietzschean_defeat_bifurcates_amor_fati_vs_ressentiment_cleanly() {
        let cands = [
            standard_candidates()[3], // mountain_self_overcoming
            standard_candidates()[4], // envious_syndicate_sabotage
        ];
        let noble = DesiringPsyche {
            name: "AmorFatiSage",
            recent_defeat_shock_01: 0.95,
            amor_fati_01: 0.92,
            ressentiment_01: 0.08,
            ..DesiringPsyche::default()
        };
        let bitter = DesiringPsyche {
            name: "EnviousGuildmaster",
            recent_defeat_shock_01: 0.95,
            amor_fati_01: 0.05,
            ressentiment_01: 0.96,
            conatus_01: 0.25,
            recognition_hunger_01: 0.10,
            ..DesiringPsyche::default()
        };
        assert_eq!(
            evaluate_desiring_function(&noble, &cands).chosen_id,
            "mountain_self_overcoming"
        );
        assert_eq!(
            evaluate_desiring_function(&bitter, &cands).chosen_id,
            "envious_syndicate_sabotage"
        );
    }

    #[test]
    fn leibniz_petites_perceptions_locke_association_and_sontag_camp_spark_eccentric_outing() {
        let mut psyche = DesiringPsyche {
            name: "SontagAesthete",
            sensory_erotics_01: 0.92,
            camp_playfulness_01: 0.95,
            id_frustration_01: 0.20,
            recognition_hunger_01: 0.20,
            memory_resonance_tag: "neon_velvet_jazz",
            ..DesiringPsyche::default()
        };
        // Repeated sub-threshold sensory cues cross Leibniz's apperception threshold & train Locke's map!
        psyche.absorb_micro_perception("neon_velvet_jazz", 0.35, 0.90);
        psyche.absorb_micro_perception("neon_velvet_jazz", 0.45, 0.95);
        assert!(psyche.crossed_apperception());

        let out = evaluate_desiring_function(&psyche, &standard_candidates());
        assert_eq!(out.chosen_id, "flux_gourmet_camp_supper");
        assert!(out.conjunctive_surplus_joy > 0.25);
    }

    #[test]
    fn grounded_drive_dominant_mode_vetoes_unaffordable_or_sick_actions_and_discharges_apperception()
     {
        let mut cands = standard_candidates();
        cands[0].already_attained_trophy = false; // Gala unattained -> high Big Other lure!
        cands.push(DesiringCandidate {
            id: "shared_family_table",
            kind: AssemblageKind::MutualRecognitionFeast,
            sensory_richness_01: 0.78,
            camp_eccentricity_01: 0.22,
            matter_shaping_01: 0.38,
            big_other_prestige_01: 0.20,
            spinoza_active_joy: 0.86,
            recent_repetitions: 0,
            already_attained_trophy: false,
            sensory_cue: "warm_hearth",
        });

        let mut psyche = DesiringPsyche {
            name: "BrokeStatusSeeker",
            big_other_sensitivity_01: 0.96,
            conatus_01: 0.35,
            petites_perceptions_acc: 0.90,
            ..DesiringPsyche::default()
        };
        let mut loop_state = DesiringClosedLoopState::default();

        // Low savings ($15) & sick day must veto expensive Gala ($75) & Camp ($42) cleanly!
        let broke_sick_ctx = DesiringWorldContext {
            savings_usd: 15.0,
            sick_days_remaining: 2,
            ..DesiringWorldContext::default()
        };
        let out = evaluate_desiring_grounded(
            &psyche,
            &loop_state,
            &cands,
            &broke_sick_ctx,
            DesiringScoringMode::DriveDominantFusion,
        );
        let gala_rank = out
            .rankings
            .iter()
            .find(|r| r.candidate_id == "hollow_prestige_gala")
            .expect("gala");
        assert!(
            !gala_rank.commonsense_valid,
            "Broke/sick resident must not attend $75 gala"
        );
        assert!(out.rankings[0].commonsense_valid, "Winner must be grounded");

        // Conjunctive synthesis discharges Leibniz apperception below threshold!
        let chosen_cand = cands
            .iter()
            .find(|c| c.id == out.chosen_id)
            .expect("chosen");
        apply_conjunctive_synthesis(
            &mut psyche,
            &mut loop_state,
            chosen_cand,
            1,
            0.35,
            0.20,
            0.10,
            0.30,
        );
        assert!(
            !psyche.crossed_apperception(),
            "Apperception must discharge after consummation"
        );
    }

    #[test]
    fn drive_dominant_fusion_revives_ressentiment_and_prestige_in_full_7_candidate_field() {
        let mut cands = standard_candidates();
        cands[0].already_attained_trophy = false; // Unattained Prestige Gala
        cands.push(DesiringCandidate {
            id: "shared_family_table",
            kind: AssemblageKind::MutualRecognitionFeast,
            sensory_richness_01: 0.78,
            camp_eccentricity_01: 0.22,
            matter_shaping_01: 0.38,
            big_other_prestige_01: 0.20,
            spinoza_active_joy: 0.86,
            recent_repetitions: 0,
            already_attained_trophy: false,
            sensory_cue: "warm_hearth",
        });

        let bitter_rival = DesiringPsyche {
            name: "WoundedGuildmaster",
            recent_defeat_shock_01: 0.95,
            ressentiment_01: 0.96,
            amor_fati_01: 0.08,
            conatus_01: 0.24,
            sensory_erotics_01: 0.30,
            camp_playfulness_01: 0.20,
            recognition_hunger_01: 0.15,
            ..DesiringPsyche::default()
        };
        let status_climber = DesiringPsyche {
            name: "BigOtherClimber",
            big_other_sensitivity_01: 0.96,
            conatus_01: 0.30,
            sensory_erotics_01: 0.35,
            camp_playfulness_01: 0.20,
            recognition_hunger_01: 0.20,
            ..DesiringPsyche::default()
        };
        let loop_st = DesiringClosedLoopState::default();
        let ctx = DesiringWorldContext::default();

        let out_bitter = evaluate_desiring_grounded(
            &bitter_rival,
            &loop_st,
            &cands,
            &ctx,
            DesiringScoringMode::DriveDominantFusion,
        );
        let out_climber = evaluate_desiring_grounded(
            &status_climber,
            &loop_st,
            &cands,
            &ctx,
            DesiringScoringMode::DriveDominantFusion,
        );
        assert_eq!(
            out_bitter.chosen_kind,
            AssemblageKind::RessentimentIntrigue,
            "Wounded bitter rival must be able to pick Ressentiment even in full 7-candidate field!"
        );
        assert_eq!(
            out_climber.chosen_kind,
            AssemblageKind::PrestigeTrophyChase,
            "Status climber must be able to pick unattained Prestige in full 7-candidate field!"
        );
    }
}
