//! Report 12 Phase P2 — Branchless `FastMaskPred` matcher and collapsed fixed-point ego-MLN scorer.
//!
//! Zero floating-point arithmetic is performed during scoring (`MLogit = i32`, Q0.16 `EXP_NEG_LUT`),
//! guaranteeing bit-exact candidate selection across Zen 5, Intel x86-64, and ARM64 CPUs.
#![warn(clippy::unwrap_used)]

use super::pack::{ClauseHit, CompiledDiagram, DecisionTrace};
use super::repair::GateOutcome;
use super::traits::{ActionClass, GarmentTraits, MLogit, ObjectTraits, SpaceTraits};
use super::vm::{AxiomTier, EvalInput, GateMode, RuleExpr, flag_bits};
use smallvec::SmallVec;

/// Number of entries in `EXP_NEG_LUT`.
pub const EXP_LUT_LEN: usize = 256;
/// Step width in scaled milli-logits (`25 mL = 0.025 nat`; table spans `0.0..=6.375 nats`).
pub const EXP_LUT_STEP_ML: i32 = 25;

/// Precomputed integer Q0.16 lookup table of `round(65535 * exp(-i * 0.025))`.
#[rustfmt::skip]
pub const EXP_NEG_LUT: [u16; EXP_LUT_LEN] = [
    65535, 63917, 62339, 60800, 59299, 57834, 56406, 55014, 53656, 52331, 51039, 49779, 48550, 47351, 46182, 45042,
    43929, 42845, 41787, 40755, 39749, 38768, 37810, 36877, 35966, 35078, 34212, 33368, 32544, 31740, 30957, 30192,
    29447, 28720, 28011, 27319, 26645, 25987, 25345, 24719, 24109, 23514, 22933, 22367, 21815, 21276, 20751, 20238,
    19739, 19251, 18776, 18313, 17860, 17419, 16989, 16570, 16161, 15762, 15373, 14993, 14623, 14262, 13910, 13566,
    13231, 12905, 12586, 12275, 11972, 11677, 11388, 11107, 10833, 10565, 10305, 10050,  9802,  9560,  9324,  9094,
     8869,  8650,  8437,  8228,  8025,  7827,  7634,  7445,  7261,  7082,  6907,  6737,  6570,  6408,  6250,  6096,
     5945,  5798,  5655,  5516,  5379,  5247,  5117,  4991,  4868,  4747,  4630,  4516,  4404,  4296,  4190,  4086,
     3985,  3887,  3791,  3697,  3606,  3517,  3430,  3345,  3263,  3182,  3104,  3027,  2952,  2879,  2808,  2739,
     2671,  2605,  2541,  2478,  2417,  2357,  2299,  2242,  2187,  2133,  2080,  2029,  1979,  1930,  1882,  1836,
     1791,  1746,  1703,  1661,  1620,  1580,  1541,  1503,  1466,  1430,  1395,  1360,  1327,  1294,  1262,  1231,
     1200,  1171,  1142,  1114,  1086,  1059,  1033,  1008,   983,   958,   935,   912,   889,   867,   846,   825,
      805,   785,   765,   746,   728,   710,   693,   675,   659,   642,   627,   611,   596,   581,   567,   553,
      539,   526,   513,   500,   488,   476,   464,   453,   442,   431,   420,   410,   400,   390,   380,   371,
      362,   353,   344,   335,   327,   319,   311,   303,   296,   289,   282,   275,   268,   261,   255,   248,
      242,   236,   231,   225,   219,   214,   209,   203,   198,   194,  189,   184,   180,   175,   171,   167,
      162,   158,   155,   151,   147,   143,   140,   136,   133,   130,  127,   123,   120,   117,   114,   112,
];

/// Evaluate fixed-point Q0.16 Boltzmann weight `exp(-delta_ml / temperature_ml)` (`delta_ml >= 0`).
#[inline]
pub fn exp_neg_q16(delta_ml: MLogit, temperature_ml: MLogit) -> u32 {
    if delta_ml <= 0 {
        return u32::from(EXP_NEG_LUT[0]);
    }
    if temperature_ml <= 0 {
        return 0;
    }
    let scaled = i64::from(delta_ml).saturating_mul(1_000) / i64::from(temperature_ml);
    let idx = scaled / i64::from(EXP_LUT_STEP_ML);
    if idx >= EXP_LUT_LEN as i64 {
        0
    } else {
        u32::from(EXP_NEG_LUT[idx as usize])
    }
}

/// Flattened conjunctive bitmask predicate compiled from `RuleExpr` to bypass the stack VM.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FastMaskPred {
    pub req_obj: u64,
    pub forbid_obj: u64,
    pub req_space: u64,
    pub forbid_space: u64,
    pub req_garment: u32,
    pub forbid_garment: u32,
    pub req_flags: u16,
    pub forbid_flags: u16,
    pub temp_lt_tenths: i16,
    pub has_temp_lt: bool,
    pub req_action_class: Option<ActionClass>,
    pub req_action: Option<String>,
}

fn flag_bit_for(expr: &RuleExpr) -> Option<u16> {
    match expr {
        RuleExpr::WeatherPrecipitating => Some(flag_bits::WEATHER_PRECIPITATING),
        RuleExpr::SpaceOccupiedByOther => Some(flag_bits::SPACE_OCCUPIED_BY_OTHER),
        RuleExpr::ActionIsStationary => Some(flag_bits::ACTION_IS_STATIONARY),
        RuleExpr::ActorSeated => Some(flag_bits::ACTOR_SEATED),
        RuleExpr::ActorLying => Some(flag_bits::ACTOR_LYING),
        RuleExpr::ActorMoving => Some(flag_bits::ACTOR_MOVING),
        RuleExpr::ActorRiding => Some(flag_bits::ACTOR_RIDING),
        RuleExpr::ActorOnShift => Some(flag_bits::ACTOR_ON_SHIFT),
        RuleExpr::ActorHasMedia => Some(flag_bits::ACTOR_HAS_MEDIA),
        RuleExpr::ActorCarryingVisibleBag => Some(flag_bits::ACTOR_CARRYING_VISIBLE_BAG),
        RuleExpr::ActorWet => Some(flag_bits::ACTOR_WET),
        RuleExpr::NightSleepWindow => Some(flag_bits::NIGHT_SLEEP_WINDOW),
        _ => None,
    }
}

impl FastMaskPred {
    /// Attempt to lower a pure conjunction of trait/flag/action/temp literals into flat masks.
    /// Returns `None` for disjunctive or nested negated clauses (handled by `CompiledPred`).
    pub fn try_compile(expr: &RuleExpr) -> Option<Self> {
        let mut pred = Self::default();
        pred.absorb(expr)?;
        Some(pred)
    }

    fn absorb(&mut self, expr: &RuleExpr) -> Option<()> {
        if let Some(bit) = flag_bit_for(expr) {
            self.req_flags |= bit;
            return Some(());
        }
        match expr {
            RuleExpr::All(list) => {
                for item in list {
                    self.absorb(item)?;
                }
                Some(())
            }
            RuleExpr::ObjectOrMediaHas(name) => {
                self.req_obj |= ObjectTraits::from_name(name)?;
                Some(())
            }
            RuleExpr::SpaceHas(name) => {
                self.req_space |= SpaceTraits::from_name(name)?;
                Some(())
            }
            RuleExpr::GarmentHas(name) => {
                self.req_garment |= GarmentTraits::from_name(name)?;
                Some(())
            }
            RuleExpr::ActionClass(cls) => {
                if self.req_action_class.is_some_and(|prev| prev != *cls) {
                    return None;
                }
                self.req_action_class = Some(*cls);
                Some(())
            }
            RuleExpr::ActionIs(name) => {
                if self.req_action.as_deref().is_some_and(|prev| prev != name) {
                    return None;
                }
                self.req_action = Some(name.clone());
                Some(())
            }
            RuleExpr::TempBelowC(c) => {
                let tenths = c.saturating_mul(10);
                self.temp_lt_tenths = if self.has_temp_lt {
                    self.temp_lt_tenths.min(tenths)
                } else {
                    tenths
                };
                self.has_temp_lt = true;
                Some(())
            }
            RuleExpr::Not(inner) => {
                if let Some(bit) = flag_bit_for(inner) {
                    self.forbid_flags |= bit;
                    return Some(());
                }
                match inner.as_ref() {
                    RuleExpr::ObjectOrMediaHas(name) => {
                        self.forbid_obj |= ObjectTraits::from_name(name)?;
                        Some(())
                    }
                    RuleExpr::SpaceHas(name) => {
                        self.forbid_space |= SpaceTraits::from_name(name)?;
                        Some(())
                    }
                    RuleExpr::GarmentHas(name) => {
                        self.forbid_garment |= GarmentTraits::from_name(name)?;
                        Some(())
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    #[inline(always)]
    pub fn matches(&self, input: &EvalInput<'_>, flags: u16) -> bool {
        let obj = input.object_or_media.0;
        let sp = input.space.0;
        let gm = input.garment.0;
        let masks_ok = ((obj & self.req_obj) == self.req_obj)
            & ((obj & self.forbid_obj) == 0)
            & ((sp & self.req_space) == self.req_space)
            & ((sp & self.forbid_space) == 0)
            & ((gm & self.req_garment) == self.req_garment)
            & ((gm & self.forbid_garment) == 0)
            & ((flags & self.req_flags) == self.req_flags)
            & ((flags & self.forbid_flags) == 0);
        if !masks_ok {
            return false;
        }
        if self.has_temp_lt && input.temp_c_tenths >= self.temp_lt_tenths {
            return false;
        }
        if let Some(cls) = self.req_action_class
            && input.action_class != cls
        {
            return false;
        }
        if let Some(act) = &self.req_action
            && input.action != act
        {
            return false;
        }
        true
    }
}

/// Candidate assemblage submitted to `CompiledDiagram::score_candidates`.
#[derive(Clone, Copy, Debug)]
pub struct CandidateInput<'a> {
    pub id: u16,
    /// Optional fixture/seat reservation key used by `solve_micro_clique` to prevent double-booking.
    pub slot_key: Option<u64>,
    /// True when this candidate continues the agent's currently active action (`commitment_bonus_ml`).
    pub is_current: bool,
    pub input: EvalInput<'a>,
}

/// Result of Layer 1 gating + Layer 2 collapsed fixed-point ego-MLN selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScoredChoice {
    pub chosen_index: Option<usize>,
    pub chosen_id: Option<u16>,
    pub outcome: GateOutcome,
    pub chosen_energy_ml: MLogit,
    pub runner_up_energy_ml: Option<MLogit>,
    pub rejected_count: u8,
    pub deadlock: bool,
}

#[inline]
const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Decision for one explicit player intention. The underlying trace uses
/// the installed rules. A context bonus cannot outweigh a hard violation.
/// None means the intent is available only by choice, or has been vetoed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct IntentScore {
    pub first_failure: Option<u16>,
    pub violations: u8,
    pub soft_ml: MLogit,
    pub total_ml: Option<MLogit>,
}

impl CompiledDiagram {
    /// Score the exact action and an optional consequence for another
    /// participant. A repair or a stochastic choice is inappropriate for a
    /// controller binding. Compare the consequence to that participant's
    /// status quo so the same room and weather don't earn a second bonus.
    pub(crate) fn score_intent(
        &self,
        action: &EvalInput<'_>,
        consequence: Option<&EvalInput<'_>>,
        bonus: Option<MLogit>,
    ) -> IntentScore {
        let trace = self.evaluate_fast(action);
        let mut violations = trace.violated_count;
        let mut first_failure = (!trace.is_valid()).then_some(trace.violated_axioms[0]);
        let mut soft_ml = trace.soft_energy_ml;
        if let Some(next) = consequence {
            let outcome = self.evaluate_fast(next);
            let idle = self.evaluate_fast(&EvalInput {
                action: "Idle",
                action_class: ActionClass::Other,
                ..*next
            });
            soft_ml =
                soft_ml.saturating_add(outcome.soft_energy_ml.saturating_sub(idle.soft_energy_ml));
            violations = violations.saturating_add(outcome.violated_count);
            if first_failure.is_none() && !outcome.is_valid() {
                first_failure = Some(outcome.violated_axioms[0]);
            }
        }
        IntentScore {
            violations,
            first_failure,
            soft_ml,
            total_ml: bonus
                .filter(|_| violations == 0)
                .map(|base| soft_ml.saturating_add(base).clamp(-30_000, 30_000)),
        }
    }
}

impl CompiledDiagram {
    /// Bit-exact fast path matching `CompiledDiagram::evaluate` via flat `FastMaskPred` bitmasks
    /// wherever a rule is purely conjunctive, falling back to `CompiledPred::eval` otherwise.
    pub fn evaluate_fast(&self, input: &EvalInput<'_>) -> DecisionTrace {
        let flags = input.flag_bits();
        let mut trace = DecisionTrace {
            pack_hash_prefix: self.hash_prefix,
            ..DecisionTrace::default()
        };

        for ax in &self.hard_axioms {
            if input.emergency_active && ax.tier == AxiomTier::SocialStrict {
                continue;
            }
            let hit = match &ax.fast_forbid {
                Some(fast) => fast.matches(input, flags),
                None => ax.forbid.eval(input),
            };
            if hit {
                let slot = usize::from(trace.violated_count);
                if slot < trace.violated_axioms.len() {
                    trace.violated_axioms[slot] = ax.index;
                }
                trace.violated_count = trace.violated_count.saturating_add(1);
            }
        }

        let mut energy: i64 = 0;
        let mut top = [ClauseHit::default(); 4];
        let mut count = 0usize;
        for cl in &self.soft_clauses {
            let hit = match &cl.fast_when {
                Some(fast) => fast.matches(input, flags),
                None => cl.when.eval(input),
            };
            if hit {
                energy += i64::from(cl.weight_ml);
                let rec = ClauseHit {
                    clause_idx: cl.index,
                    delta_ml: cl.weight_ml,
                };
                if count < 4 {
                    top[count] = rec;
                    count += 1;
                } else if let Some((min_i, min_h)) = top
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, h)| h.delta_ml.unsigned_abs())
                    && rec.delta_ml.unsigned_abs() > min_h.delta_ml.unsigned_abs()
                {
                    top[min_i] = rec;
                }
            }
        }
        top[..count].sort_by(|a, b| {
            b.delta_ml
                .unsigned_abs()
                .cmp(&a.delta_ml.unsigned_abs())
                .then_with(|| a.clause_idx.cmp(&b.clause_idx))
        });
        trace.soft_energy_ml = energy.clamp(-30_000, 30_000) as MLogit;
        trace.clause_hit_count = count as u8;
        trace.top_clauses = top;
        trace
    }

    /// Gate candidate assemblages through Layer 1 and choose among feasible options using
    /// fixed-point Boltzmann weights (`EXP_NEG_LUT`). `temperature_ml == 0` selects deterministically
    /// by `(energy_ml DESC, candidate_index ASC)`.
    pub fn score_candidates(
        &self,
        candidates: &[CandidateInput<'_>],
        mode: GateMode,
        seed_salt: u64,
        temperature_ml: MLogit,
    ) -> ScoredChoice {
        let mut feasible: SmallVec<[(usize, GateOutcome, MLogit); 16]> = SmallVec::new();
        let mut first_rejected: Option<GateOutcome> = None;
        let mut rejected_count = 0u8;

        for (idx, cand) in candidates.iter().enumerate() {
            let outcome = self.evaluate_with_repairs(&cand.input, mode);
            if outcome.allowed {
                let commit = if cand.is_current {
                    self.commitment_bonus_ml
                } else {
                    0
                };
                let energy = outcome
                    .trace
                    .soft_energy_ml
                    .saturating_add(commit)
                    .clamp(-30_000, 30_000);
                feasible.push((idx, outcome, energy));
            } else {
                rejected_count = rejected_count.saturating_add(1);
                if first_rejected.is_none() {
                    first_rejected = Some(outcome);
                }
            }
        }

        if feasible.is_empty() {
            let fallback = first_rejected.unwrap_or(GateOutcome {
                allowed: false,
                mode,
                initial_trace: DecisionTrace {
                    pack_hash_prefix: self.hash_prefix,
                    ..DecisionTrace::default()
                },
                trace: DecisionTrace {
                    pack_hash_prefix: self.hash_prefix,
                    ..DecisionTrace::default()
                },
                repairs: Vec::new(),
                hint: Some("idle_deadlock_fallback".to_owned()),
                depth_used: 0,
                deadlock: true,
            });
            return ScoredChoice {
                chosen_index: None,
                chosen_id: None,
                outcome: fallback,
                chosen_energy_ml: 0,
                runner_up_energy_ml: None,
                rejected_count,
                deadlock: true,
            };
        }

        let mut best_pos = 0usize;
        let mut best_energy = feasible[0].2;
        for (pos, &(_, _, e)) in feasible.iter().enumerate().skip(1) {
            if e > best_energy {
                best_energy = e;
                best_pos = pos;
            }
        }

        let pick_pos = if temperature_ml <= 0 || feasible.len() == 1 {
            best_pos
        } else {
            let mut weights: SmallVec<[u64; 16]> = SmallVec::with_capacity(feasible.len());
            let mut total = 0u64;
            for &(_, _, e) in &feasible {
                let w = u64::from(exp_neg_q16(best_energy.saturating_sub(e), temperature_ml));
                weights.push(w);
                total = total.saturating_add(w);
            }
            if total == 0 {
                best_pos
            } else {
                let mut target = splitmix64(seed_salt ^ self.hash_prefix) % total;
                let mut chosen = best_pos;
                for (pos, &w) in weights.iter().enumerate() {
                    if target < w {
                        chosen = pos;
                        break;
                    }
                    target -= w;
                }
                chosen
            }
        };

        let runner_up_energy_ml = feasible
            .iter()
            .enumerate()
            .filter(|&(pos, _)| pos != pick_pos)
            .map(|(_, &(_, _, e))| e)
            .max();

        let (chosen_index, outcome, chosen_energy_ml) = feasible.swap_remove(pick_pos);
        ScoredChoice {
            chosen_index: Some(chosen_index),
            chosen_id: Some(candidates[chosen_index].id),
            outcome,
            chosen_energy_ml,
            runner_up_energy_ml,
            rejected_count,
            deadlock: false,
        }
    }

    /// Concise single-line attribution suitable for the inspect HUD or telemetry overlays.
    pub fn format_trace_compact(&self, trace: DecisionTrace) -> String {
        let status = if trace.is_valid() {
            "CS: OK".to_owned()
        } else {
            let id = self.axiom_id(trace.violated_axioms[0]);
            let code = id.split('_').next().unwrap_or(id);
            format!("CS: {code}")
        };
        if trace.clause_hit_count == 0 {
            return format!("{status} | {:+} mL", trace.soft_energy_ml);
        }
        let top = trace.top_clauses[0];
        let full = self.clause_id(top.clause_idx);
        let short = full.split('_').take(3).collect::<Vec<_>>().join("_");
        format!("{status} | {:+} {short}", top.delta_ml)
    }
}
