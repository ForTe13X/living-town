//! Bounded per-agent social relation graph (`MAX_RELATIONS_PER_AGENT = 32`).

use smallvec::SmallVec;

pub const MAX_RELATIONS_PER_AGENT: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelationEdge {
    pub other_id: u64,
    pub greetings: u32,
    pub last_tick: u64,
    pub same_household: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RelationMap {
    edges: SmallVec<[RelationEdge; 4]>,
}

impl RelationMap {
    pub fn len(&self) -> usize {
        self.edges.len()
    }

    pub fn is_empty(&self) -> bool {
        self.edges.is_empty()
    }

    pub fn edges(&self) -> &[RelationEdge] {
        &self.edges
    }

    pub fn get(&self, other_id: u64) -> Option<&RelationEdge> {
        self.edges.iter().find(|e| e.other_id == other_id)
    }

    /// Record an interaction, enforcing the `MAX_RELATIONS_PER_AGENT = 32` cap by
    /// evicting the stalest/weakest edge when full.
    pub fn record_interaction(
        &mut self,
        other_id: u64,
        tick: u64,
        same_household: bool,
    ) -> &RelationEdge {
        if let Some(pos) = self.edges.iter().position(|e| e.other_id == other_id) {
            let edge = &mut self.edges[pos];
            edge.greetings = edge.greetings.saturating_add(1);
            edge.last_tick = tick;
            edge.same_household |= same_household;
            return &self.edges[pos];
        }
        let new_edge = RelationEdge {
            other_id,
            greetings: 1,
            last_tick: tick,
            same_household,
        };
        if self.edges.len() < MAX_RELATIONS_PER_AGENT {
            self.edges.push(new_edge);
            return &self.edges[self.edges.len() - 1];
        }
        // Evict the stalest/weakest edge (keeping household members slightly stickier).
        let evict_idx = self
            .edges
            .iter()
            .enumerate()
            .min_by_key(|(_, e)| (e.same_household, e.greetings, e.last_tick, e.other_id))
            .map_or(0, |(idx, _)| idx);
        self.edges[evict_idx] = new_edge;
        &self.edges[evict_idx]
    }

    /// Restore an exact relation edge from save storage while still enforcing the 32-edge cap.
    pub fn restore_edge(
        &mut self,
        other_id: u64,
        greetings: u32,
        last_tick: u64,
        same_household: bool,
    ) {
        if let Some(pos) = self.edges.iter().position(|e| e.other_id == other_id) {
            self.edges[pos] = RelationEdge {
                other_id,
                greetings,
                last_tick,
                same_household,
            };
            return;
        }
        let edge = RelationEdge {
            other_id,
            greetings,
            last_tick,
            same_household,
        };
        if self.edges.len() < MAX_RELATIONS_PER_AGENT {
            self.edges.push(edge);
        } else {
            let evict_idx = self
                .edges
                .iter()
                .enumerate()
                .min_by_key(|(_, e)| (e.same_household, e.greetings, e.last_tick, e.other_id))
                .map_or(0, |(idx, _)| idx);
            self.edges[evict_idx] = edge;
        }
    }

    /// Return the strongest / most recent acquaintance in O(<= 32).
    pub fn closest(&self) -> Option<&RelationEdge> {
        self.edges.iter().max_by_key(|e| (e.last_tick, e.greetings))
    }

    pub fn memory_bytes(&self) -> usize {
        if self.edges.spilled() {
            self.edges.capacity() * std::mem::size_of::<RelationEdge>()
        } else {
            0
        }
    }
}
