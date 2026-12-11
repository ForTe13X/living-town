//! Report 12 Phase P2 — Deterministic permutation-invariant micro-clique solver (`|C| <= 6`).
//!
//! Co-located residents competing for mutually exclusive fixtures (`PRIVATE_ENCLOSURE` or
//! `EXCLUSIVE_SLOT`, keyed by `CandidateInput::slot_key`) are ordered strictly by `agent_id ASC`
//! and stepped sequentially so later agents observe slots already claimed earlier in the tick.
#![warn(clippy::unwrap_used)]

use super::pack::CompiledDiagram;
use super::scorer::{CandidateInput, ScoredChoice};
use super::traits::MLogit;
use super::vm::GateMode;
use smallvec::SmallVec;

/// Maximum micro-clique group size coordinated synchronously per sequential pass (Report 12 §6).
pub const MAX_CLIQUE_SIZE: usize = 6;

/// One resident participating in a local mutual-exclusion micro-clique pass.
#[derive(Clone, Copy, Debug)]
pub struct CliqueMember<'a> {
    pub agent_id: u64,
    pub candidates: &'a [CandidateInput<'a>],
}

/// Chosen assemblage and optional claimed exclusive slot emitted per clique member.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliqueAssignment {
    pub agent_id: u64,
    pub choice: ScoredChoice,
    pub claimed_slot: Option<u64>,
}

impl CompiledDiagram {
    /// Coordinate local exclusive-slot choices deterministically independent of `members` ordering.
    /// Returns assignments sorted strictly by `agent_id ASC`.
    pub fn solve_micro_clique(
        &self,
        members: &[CliqueMember<'_>],
        mode: GateMode,
        tick_salt: u64,
        temperature_ml: MLogit,
    ) -> Vec<CliqueAssignment> {
        let mut order: Vec<usize> = (0..members.len()).collect();
        order.sort_by_key(|&i| members[i].agent_id);

        let mut results = Vec::with_capacity(members.len());
        for chunk in order.chunks(MAX_CLIQUE_SIZE) {
            let mut claimed: SmallVec<[u64; MAX_CLIQUE_SIZE]> = SmallVec::new();
            let mut adjusted: SmallVec<[CandidateInput<'_>; 16]> = SmallVec::new();

            for &idx in chunk {
                let member = members[idx];
                adjusted.clear();
                for &cand in member.candidates {
                    let mut c = cand;
                    if let Some(slot) = c.slot_key
                        && claimed.contains(&slot)
                    {
                        c.input.space_occupied_by_other = true;
                    }
                    adjusted.push(c);
                }
                let salt = tick_salt ^ member.agent_id.wrapping_mul(0x9e37_79b9_7f4a_7c15);
                let choice = self.score_candidates(&adjusted, mode, salt, temperature_ml);
                let claimed_slot = choice.chosen_index.and_then(|ci| {
                    let slot = member.candidates[ci].slot_key?;
                    if !claimed.contains(&slot) {
                        claimed.push(slot);
                        Some(slot)
                    } else {
                        None
                    }
                });
                results.push(CliqueAssignment {
                    agent_id: member.agent_id,
                    choice,
                    claimed_slot,
                });
            }
        }
        results
    }
}
