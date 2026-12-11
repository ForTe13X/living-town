//! Bounded depth-2 declarative repair resolver for the Layer 1 assemblage gate (Report 12 §8).
#![warn(clippy::unwrap_used)]

use super::pack::{CompiledDiagram, DecisionTrace};
use super::traits::{ActionClass, ObjectTraits, SpaceTraits};
use super::vm::{EvalInput, GateMode};
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

/// Hard cap on sequential Layer 1 repair hops per gate request (guarantees bounded latency).
pub const MAX_REPAIR_DEPTH: u8 = 2;

/// Typed repair directive lowered from `hard_axioms[*].repairs` in `commonsense_v1.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepairAction {
    SeekNearbySpace { required: SpaceTraits, radius: u16 },
    SeekNearbySpaceWithout { forbidden: SpaceTraits, radius: u16 },
    SubstituteMedia { required: ObjectTraits },
    StowMedia,
    DegradeAction(String),
    DegradeItem { required: ObjectTraits },
    WaitOutsideDoor { max_ticks: u16 },
    DepositCarryBagAtHome,
    ClearStationaryActionUntilArrival,
    SetAction(String),
    ExitRestrictedZone,
    RelocateToMatchingVenue,
    LogGapAndSkip(String),
    Unknown(String),
}

/// Result of calling `CompiledDiagram::evaluate_with_repairs` / `Sandbox::request_assemblage`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateOutcome {
    pub allowed: bool,
    pub mode: GateMode,
    pub initial_trace: DecisionTrace,
    pub trace: DecisionTrace,
    pub repairs: Vec<RepairAction>,
    pub hint: Option<String>,
    pub depth_used: u8,
    pub deadlock: bool,
}

fn parse_space_mask(spec: &str) -> SpaceTraits {
    let mut bits = 0u64;
    for part in spec.split('+') {
        if let Some(bit) = SpaceTraits::from_name(part.trim()) {
            bits |= bit;
        }
    }
    SpaceTraits(bits)
}

fn parse_object_mask(spec: &str) -> ObjectTraits {
    let mut bits = 0u64;
    for part in spec.split('+') {
        if let Some(bit) = ObjectTraits::from_name(part.trim()) {
            bits |= bit;
        }
    }
    ObjectTraits(bits)
}

/// Parse a compact repair token (e.g. `"seek_nearby_space:SEAT_SUPPORT+TABLE_SUPPORT:18"`).
pub fn parse_repair(raw: &str) -> RepairAction {
    let mut parts = raw.splitn(3, ':');
    let head = parts.next().unwrap_or_default();
    let arg1 = parts.next();
    let arg2 = parts.next();
    match (head, arg1, arg2) {
        ("seek_nearby_space", Some(mask), radius) => RepairAction::SeekNearbySpace {
            required: parse_space_mask(mask),
            radius: radius.and_then(|r| r.parse().ok()).unwrap_or(12),
        },
        ("seek_nearby_space_without", Some(mask), radius) => RepairAction::SeekNearbySpaceWithout {
            forbidden: parse_space_mask(mask),
            radius: radius.and_then(|r| r.parse().ok()).unwrap_or(12),
        },
        ("substitute_media", Some(mask), _) => RepairAction::SubstituteMedia {
            required: parse_object_mask(mask),
        },
        ("stow_media", _, _) => RepairAction::StowMedia,
        ("degrade_action", Some(name), _) => RepairAction::DegradeAction(name.to_owned()),
        ("degrade_item", Some(mask), _) => RepairAction::DegradeItem {
            required: parse_object_mask(mask),
        },
        ("wait_outside_door", ticks, _) => RepairAction::WaitOutsideDoor {
            max_ticks: ticks.and_then(|t| t.parse().ok()).unwrap_or(8),
        },
        ("deposit_carry_bag_at_home", _, _) => RepairAction::DepositCarryBagAtHome,
        ("clear_stationary_action_until_arrival", _, _) => {
            RepairAction::ClearStationaryActionUntilArrival
        }
        ("set_action", Some(name), _) => RepairAction::SetAction(name.to_owned()),
        ("exit_restricted_zone", _, _) => RepairAction::ExitRestrictedZone,
        ("relocate_to_matching_venue", _, _) => RepairAction::RelocateToMatchingVenue,
        ("log_gap_and_skip", Some(reason), _) => RepairAction::LogGapAndSkip(reason.to_owned()),
        _ => RepairAction::Unknown(raw.to_owned()),
    }
}

/// Apply the hypothetical post-condition of a `RepairAction` to verify Layer 1 feasibility.
/// Returns `None` for non-reparative leaves (`LogGapAndSkip` / `Unknown`) or strict no-ops.
pub fn simulate_repair<'a>(input: &EvalInput<'a>, action: &RepairAction) -> Option<EvalInput<'a>> {
    let mut next = *input;
    match action {
        RepairAction::SeekNearbySpace { required, .. } => {
            if required.0 == 0 {
                return None;
            }
            next.space.0 |= required.0;
            if required.has(SpaceTraits::SEAT_SUPPORT) {
                next.actor_seated = true;
            }
            if required.has(SpaceTraits::SUPINE_SUPPORT) {
                next.actor_lying = true;
            }
        }
        RepairAction::SeekNearbySpaceWithout { forbidden, .. } => {
            if forbidden.0 == 0 {
                return None;
            }
            next.space.0 &= !forbidden.0;
        }
        RepairAction::SubstituteMedia { required } => {
            if required.0 == 0 {
                return None;
            }
            next.object_or_media.0 &= !ObjectTraits::MOISTURE_SENSITIVE;
            if required.has(ObjectTraits::WEATHERPROOF_AUDIO) {
                next.object_or_media.0 &= !ObjectTraits::NOISE_EMITTING;
            }
            next.object_or_media.0 |= required.0;
        }
        RepairAction::StowMedia => {
            next.object_or_media.0 &= !(ObjectTraits::MOISTURE_SENSITIVE
                | ObjectTraits::WEATHERPROOF_AUDIO
                | ObjectTraits::NOISE_EMITTING);
            next.actor_has_media = false;
        }
        RepairAction::DegradeAction(name) => match name.as_str() {
            "eat_seated_lap" => {
                next.object_or_media.0 &= !ObjectTraits::PLATED_MEAL;
                next.actor_seated = true;
            }
            "wash_at_basin" => {
                next.action = "BrushTeeth";
                next.action_class = ActionClass::Hygiene;
                next.action_is_stationary = true;
            }
            _ => return None,
        },
        RepairAction::DegradeItem { required } => {
            if required.0 == 0 {
                return None;
            }
            if required.has(ObjectTraits::HANDHELD_EDIBLE) {
                next.object_or_media.0 &= !ObjectTraits::PLATED_MEAL;
                if next.action_class == ActionClass::CookMeal {
                    next.action_class = ActionClass::ConsumeMeal;
                }
            }
            next.object_or_media.0 |= required.0;
        }
        RepairAction::WaitOutsideDoor { .. } => {
            next.space_occupied_by_other = false;
        }
        RepairAction::DepositCarryBagAtHome => {
            next.object_or_media.0 &= !ObjectTraits::CARRY_BAG;
            next.actor_carrying_visible_bag = false;
        }
        RepairAction::ClearStationaryActionUntilArrival => {
            next.action = "Idle";
            next.action_class = ActionClass::Other;
            next.action_is_stationary = false;
        }
        RepairAction::SetAction(name) => match name.as_str() {
            "CommuteTravel" => {
                next.action = "CommuteTravel";
                next.action_class = ActionClass::Commute;
                next.action_is_stationary = false;
            }
            "Idle" => {
                next.action = "Idle";
                next.action_class = ActionClass::Other;
                next.action_is_stationary = false;
            }
            _ => return None,
        },
        RepairAction::ExitRestrictedZone => {
            next.space.0 &= !SpaceTraits::RESTRICTED_STAFF;
            next.space.0 |= SpaceTraits::PUBLIC_ZONE;
        }
        RepairAction::RelocateToMatchingVenue => {
            next.space.0 |= SpaceTraits::ATHLETIC_VENUE;
        }
        RepairAction::LogGapAndSkip(_) | RepairAction::Unknown(_) => return None,
    }
    (next != *input).then_some(next)
}

fn contains_axiom(trace: DecisionTrace, idx: u16) -> bool {
    let n = usize::from(trace.violated_count).min(trace.violated_axioms.len());
    trace.violated_axioms[..n].contains(&idx)
}

impl CompiledDiagram {
    /// Evaluate `input` under `mode`, running cycle-guarded repair search up to `MAX_REPAIR_DEPTH`.
    ///
    /// - `GateMode::AuditOnly`: shadow mode; always returns `allowed = true` with zero repairs run.
    /// - `GateMode::AuditAndRepair` / `GateMode::Enforce`: attempts up to 2 declarative repair hops
    ///   and allows the assemblage only when all active hard invariants clear without deadlock.
    /// - `GateMode::StrictTest`: runs the repair diagnostic for failure context, but returns
    ///   `allowed = true` only when `initial_trace.is_valid()`.
    pub fn evaluate_with_repairs(&self, input: &EvalInput<'_>, mode: GateMode) -> GateOutcome {
        let initial_trace = self.evaluate(input);
        if initial_trace.is_valid() {
            return GateOutcome {
                allowed: true,
                mode,
                initial_trace,
                trace: initial_trace,
                repairs: Vec::new(),
                hint: None,
                depth_used: 0,
                deadlock: false,
            };
        }

        let first_hint = self
            .hard_axioms
            .get(usize::from(initial_trace.violated_axioms[0]))
            .and_then(|ax| ax.repairs.first().cloned());

        if mode == GateMode::AuditOnly {
            return GateOutcome {
                allowed: true,
                mode,
                initial_trace,
                trace: initial_trace,
                repairs: Vec::new(),
                hint: first_hint,
                depth_used: 0,
                deadlock: false,
            };
        }

        let mut current = *input;
        let mut current_trace = initial_trace;
        let mut repairs = Vec::new();
        let mut visited: SmallVec<[u16; 4]> = SmallVec::new();
        let mut deadlock = false;

        for depth in 0..MAX_REPAIR_DEPTH {
            if current_trace.is_valid() {
                break;
            }
            let primary_idx = current_trace.violated_axioms[0];
            if visited.contains(&primary_idx) {
                deadlock = true;
                break;
            }
            visited.push(primary_idx);

            let Some(axiom) = self.hard_axioms.get(usize::from(primary_idx)) else {
                deadlock = true;
                break;
            };

            let mut best: Option<(EvalInput<'_>, DecisionTrace, RepairAction)> = None;
            for raw in &axiom.repairs {
                let parsed = parse_repair(raw);
                let Some(candidate) = simulate_repair(&current, &parsed) else {
                    continue;
                };
                let cand_trace = self.evaluate(&candidate);
                if contains_axiom(cand_trace, primary_idx) {
                    continue;
                }
                if cand_trace.violated_count > current_trace.violated_count {
                    continue;
                }
                let better = best
                    .as_ref()
                    .is_none_or(|(_, bt, _)| cand_trace.violated_count < bt.violated_count);
                if better {
                    let solved = cand_trace.is_valid();
                    best = Some((candidate, cand_trace, parsed));
                    if solved {
                        break;
                    }
                }
            }

            if let Some((next_state, next_trace, chosen)) = best {
                current = next_state;
                current_trace = next_trace;
                repairs.push(chosen);
                if !current_trace.is_valid() && depth + 1 == MAX_REPAIR_DEPTH {
                    deadlock = true;
                }
            } else {
                deadlock = true;
                break;
            }
        }

        if !current_trace.is_valid() {
            deadlock = true;
        }

        let allowed = match mode {
            GateMode::AuditOnly => true,
            GateMode::AuditAndRepair | GateMode::Enforce => current_trace.is_valid() && !deadlock,
            GateMode::StrictTest => initial_trace.is_valid(),
        };

        GateOutcome {
            allowed,
            mode,
            initial_trace,
            trace: current_trace,
            depth_used: repairs.len() as u8,
            repairs,
            hint: first_hint,
            deadlock,
        }
    }
}
