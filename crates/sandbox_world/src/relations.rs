//! Cross-address `RichRelationMap` (`familiarity`, `trust`, `affection`, `role_bond`,
//! capped at `<= 32` edges/agent) and `PlayerReputation` per NPC & district.

#![warn(clippy::unwrap_used)]

pub use crate::agents::relations::MAX_RELATIONS_PER_AGENT;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use worldgen::Point;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum RoleBond {
    #[default]
    Acquaintance,
    Household,
    Coworker,
    Neighbor,
    Friend,
    MerchantCustomer,
    ClinicianPatient,
    Rival,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichRelationEdge {
    pub other_id: u64,
    pub familiarity: u8,
    pub trust: i8,
    pub affection: i8,
    pub role_bond: RoleBond,
    pub last_tick: u64,
    pub interactions: u32,
}

impl RichRelationEdge {
    pub fn relationship_score(self) -> i16 {
        i16::from(self.familiarity) / 2 + i16::from(self.trust) + i16::from(self.affection)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichRelationMap {
    edges: Vec<RichRelationEdge>,
}

impl RichRelationMap {
    pub fn len(&self) -> usize {
        self.edges.len()
    }

    pub fn is_empty(&self) -> bool {
        self.edges.is_empty()
    }

    pub fn edges(&self) -> &[RichRelationEdge] {
        &self.edges
    }

    pub fn get(&self, other_id: u64) -> Option<&RichRelationEdge> {
        self.edges.iter().find(|e| e.other_id == other_id)
    }

    pub fn record_interaction(
        &mut self,
        other_id: u64,
        tick: u64,
        role_bond: RoleBond,
        familiarity_delta: u8,
        trust_delta: i8,
        affection_delta: i8,
    ) -> &RichRelationEdge {
        if let Some(pos) = self.edges.iter().position(|e| e.other_id == other_id) {
            let edge = &mut self.edges[pos];
            edge.interactions = edge.interactions.saturating_add(1);
            edge.last_tick = tick;
            edge.familiarity = edge.familiarity.saturating_add(familiarity_delta).min(100);
            edge.trust = edge.trust.saturating_add(trust_delta).clamp(-100, 100);
            edge.affection = edge
                .affection
                .saturating_add(affection_delta)
                .clamp(-100, 100);
            // Buying something or chatting cannot erase a household or
            // clinical tie and turn a protected relationship into a date.
            let replace = match (edge.role_bond, role_bond) {
                (RoleBond::Household, _) => false,
                (_, RoleBond::Household) => true,
                (RoleBond::ClinicianPatient, _) | (_, RoleBond::Acquaintance) => false,
                _ => true,
            };
            if replace {
                edge.role_bond = role_bond;
            }
            return &self.edges[pos];
        }

        let initial_fam: u8 = match role_bond {
            RoleBond::Household => 45,
            RoleBond::Coworker | RoleBond::Neighbor => 20,
            _ => 5,
        };
        let initial_fam = initial_fam.saturating_add(familiarity_delta).min(100);
        let initial_aff: i8 = match role_bond {
            RoleBond::Household => 35,
            RoleBond::Friend => 40,
            RoleBond::Rival => -25,
            _ => 5,
        };
        let initial_aff = initial_aff.saturating_add(affection_delta).clamp(-100, 100);
        let initial_trust: i8 = match role_bond {
            RoleBond::Household => 40,
            RoleBond::Coworker => 20,
            RoleBond::Rival => -30,
            _ => 5,
        };
        let initial_trust = initial_trust.saturating_add(trust_delta).clamp(-100, 100);

        let edge = RichRelationEdge {
            other_id,
            familiarity: initial_fam,
            trust: initial_trust,
            affection: initial_aff,
            role_bond,
            last_tick: tick,
            interactions: 1,
        };
        if self.edges.len() < MAX_RELATIONS_PER_AGENT {
            self.edges.push(edge);
            return &self.edges[self.edges.len() - 1];
        }
        let evict_idx = self
            .edges
            .iter()
            .enumerate()
            .min_by_key(|(_, e)| {
                (
                    e.role_bond == RoleBond::Household,
                    e.familiarity,
                    e.interactions,
                    e.last_tick,
                    e.other_id,
                )
            })
            .map_or(0, |(idx, _)| idx);
        self.edges[evict_idx] = edge;
        &self.edges[evict_idx]
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerReputation {
    pub global_score: i16,
    pub per_district: FxHashMap<Point, i16>,
    pub per_npc: FxHashMap<u64, i16>,
}

impl PlayerReputation {
    pub fn adjust_npc(&mut self, npc_stable_id: u64, district: Point, delta: i16) {
        let npc_entry = self.per_npc.entry(npc_stable_id).or_default();
        *npc_entry = npc_entry.saturating_add(delta).clamp(-1000, 1000);
        let dist_entry = self.per_district.entry(district).or_default();
        *dist_entry = dist_entry.saturating_add(delta).clamp(-1000, 1000);
        self.global_score = self
            .global_score
            .saturating_add(delta / 2)
            .clamp(-1000, 1000);
    }

    pub fn adjust_district(&mut self, district: Point, delta: i16) {
        let dist_entry = self.per_district.entry(district).or_default();
        *dist_entry = dist_entry.saturating_add(delta).clamp(-1000, 1000);
        self.global_score = self
            .global_score
            .saturating_add(delta / 2)
            .clamp(-1000, 1000);
    }

    pub fn score_for_district(&self, district: Option<Point>) -> i16 {
        match district {
            Some(d) => self
                .per_district
                .get(&d)
                .copied()
                .unwrap_or(self.global_score),
            None => self.global_score,
        }
    }

    pub fn score_for_npc(&self, npc_stable_id: u64, district: Option<Point>) -> i16 {
        self.per_npc
            .get(&npc_stable_id)
            .copied()
            .unwrap_or_else(|| self.score_for_district(district))
    }
}

#[derive(Clone, Debug, Default)]
pub struct SocialLedger {
    pub relations: FxHashMap<u64, RichRelationMap>,
    pub player_reputation: PlayerReputation,
}

impl SocialLedger {
    #[allow(clippy::too_many_arguments)]
    pub fn record_pair(
        &mut self,
        a_stable: u64,
        b_stable: u64,
        tick: u64,
        bond: RoleBond,
        fam_delta: u8,
        trust_delta: i8,
        aff_delta: i8,
    ) {
        if a_stable == b_stable {
            return;
        }
        self.relations
            .entry(a_stable)
            .or_default()
            .record_interaction(b_stable, tick, bond, fam_delta, trust_delta, aff_delta);
        self.relations
            .entry(b_stable)
            .or_default()
            .record_interaction(a_stable, tick, bond, fam_delta, trust_delta, aff_delta);
    }
}
