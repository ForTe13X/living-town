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

/// Optional cooperative outing invite targeting a shared third place or leisure venue (`v8d`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AffinityInvite {
    pub leader_id: u64,
    pub venue_key: u64,
    pub invited_ids: SmallVec<[u64; 5]>,
}

/// Disjoint, deterministically ordered outing cohort emitted by [`solve_affinity_clique`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AffinityOuting {
    pub leader_id: u64,
    pub venue_key: u64,
    pub members: SmallVec<[u64; MAX_CLIQUE_SIZE]>,
}

/// Group willing agents into disjoint social outing cliques independent of input slice order.
/// Processes invites strictly by `(leader_id ASC, venue_key ASC)` and sorts candidate invitees ASC.
pub fn solve_affinity_clique(
    invites: &[AffinityInvite],
    max_group_size: usize,
) -> Vec<AffinityOuting> {
    let cap = max_group_size.clamp(1, MAX_CLIQUE_SIZE);
    let mut order: Vec<usize> = (0..invites.len()).collect();
    order.sort_by_key(|&i| (invites[i].leader_id, invites[i].venue_key));

    let mut claimed: Vec<u64> = Vec::with_capacity(invites.len() * 2);
    let mut outings = Vec::new();
    for idx in order {
        let inv = &invites[idx];
        let Err(pos) = claimed.binary_search(&inv.leader_id) else {
            continue;
        };
        claimed.insert(pos, inv.leader_id);

        let mut members: SmallVec<[u64; MAX_CLIQUE_SIZE]> = SmallVec::new();
        members.push(inv.leader_id);

        let mut sorted_guests: SmallVec<[u64; 5]> = inv.invited_ids.clone();
        sorted_guests.sort_unstable();
        sorted_guests.dedup();
        for guest in sorted_guests {
            if members.len() >= cap {
                break;
            }
            if let Err(insert_at) = claimed.binary_search(&guest) {
                claimed.insert(insert_at, guest);
                members.push(guest);
            }
        }
        members.sort_unstable();
        outings.push(AffinityOuting {
            leader_id: inv.leader_id,
            venue_key: inv.venue_key,
            members,
        });
    }
    outings
}
