//! Bounded `MemoryRing<16>` episodic memory with decay, salience eviction,
//! and bounded-hop gossip propagation during `Converse`.

#![warn(clippy::unwrap_used)]

use crate::agents::AgentId;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use worldgen::storeys::StoreyPosition;

pub const DEFAULT_MEMORY_CAP: usize = 16;
pub const MAX_GOSSIP_HOPS: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryKind {
    WitnessedTheft,
    WitnessedTrespass,
    HeardAlarm,
    MissingStockDiscovered,
    HeardRumor,
    MetPerson,
    MedicalEmergency,
    Sighting,
    ContractPosted,
}

impl MemoryKind {
    pub const fn is_shareable_rumor(self) -> bool {
        matches!(
            self,
            Self::WitnessedTheft
                | Self::WitnessedTrespass
                | Self::HeardAlarm
                | Self::MissingStockDiscovered
                | Self::HeardRumor
                | Self::MedicalEmergency
                | Self::ContractPosted
        )
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::WitnessedTheft => "witnessed a theft",
            Self::WitnessedTrespass => "spotted a trespasser",
            Self::HeardAlarm => "heard a loud alarm",
            Self::MissingStockDiscovered => "noticed missing shelf stock",
            Self::HeardRumor => "heard a neighborhood rumor",
            Self::MetPerson => "met someone nearby",
            Self::MedicalEmergency => "saw someone needing medical help",
            Self::Sighting => "spotted someone passing by",
            Self::ContractPosted => "heard about an open contract",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpisodicMemory {
    pub tick: u64,
    pub place: StoreyPosition,
    pub subject_id: u64,
    pub kind: MemoryKind,
    pub salience: u8,
    pub gossip_hops: u8,
}

impl EpisodicMemory {
    pub(crate) fn shareable(&self) -> bool {
        self.kind.is_shareable_rumor() && self.gossip_hops < MAX_GOSSIP_HOPS && self.salience >= 25
    }

    pub(crate) fn retold(mut self, now: u64) -> Self {
        self.gossip_hops = self.gossip_hops.saturating_add(1);
        self.salience = self.salience.saturating_sub(15).max(10);
        self.tick = now;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryRing<const N: usize = DEFAULT_MEMORY_CAP> {
    entries: Vec<EpisodicMemory>,
}

impl<const N: usize> Default for MemoryRing<N> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<const N: usize> MemoryRing<N> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[EpisodicMemory] {
        &self.entries
    }

    // Used only for a new subject. Match record's eviction rule so
    // a full memory cannot keep advertising a story it cannot retain.
    pub(crate) fn can_learn(&self, mem: EpisodicMemory) -> bool {
        !self.has_memory_of(mem.kind, mem.subject_id)
            && (self.entries.len() < N
                || self
                    .entries
                    .iter()
                    .any(|e| (e.salience, e.tick) <= (mem.salience, mem.tick)))
    }

    pub fn record(&mut self, mem: EpisodicMemory) {
        if N == 0 || mem.salience == 0 {
            return;
        }
        if let Some(existing) = self
            .entries
            .iter_mut()
            .find(|e| e.kind == mem.kind && e.subject_id == mem.subject_id && e.place == mem.place)
        {
            if mem.tick >= existing.tick {
                existing.tick = mem.tick;
                existing.salience = existing.salience.max(mem.salience);
                existing.gossip_hops = existing.gossip_hops.min(mem.gossip_hops);
            }
            return;
        }
        if self.entries.len() < N {
            self.entries.push(mem);
            return;
        }
        // Salience eviction: replace the lowest `(salience, tick)` entry if new memory is at least as salient.
        if let Some((idx, lowest)) = self
            .entries
            .iter()
            .enumerate()
            .min_by_key(|(_, e)| (e.salience, e.tick))
            && (mem.salience, mem.tick) >= (lowest.salience, lowest.tick)
        {
            self.entries[idx] = mem;
        }
    }

    /// Decay memory salience over elapsed world ticks and prune forgotten memories.
    pub fn decay(&mut self, now_tick: u64) {
        self.entries.retain_mut(|e| {
            let age = now_tick.saturating_sub(e.tick);
            let penalty = (age / 120).min(100) as u8;
            let remaining = e.salience.saturating_sub(penalty);
            if remaining == 0 {
                return false;
            }
            if penalty > 0 {
                e.salience = remaining;
                e.tick = now_tick;
            }
            true
        });
    }

    pub fn has_memory_of(&self, kind: MemoryKind, subject_id: u64) -> bool {
        self.entries
            .iter()
            .any(|e| e.kind == kind && e.subject_id == subject_id)
    }

    pub fn knows_about_theft_at(&self, place: StoreyPosition) -> bool {
        self.entries.iter().any(|e| {
            e.place == place
                && matches!(
                    e.kind,
                    MemoryKind::WitnessedTheft
                        | MemoryKind::MissingStockDiscovered
                        | MemoryKind::HeardRumor
                )
        })
    }

    /// Propagate up to `2` salient memories during `Converse` (bounded by `MAX_GOSSIP_HOPS`).
    pub fn gossip_to(&self, other: &mut MemoryRing<N>, now_tick: u64) -> usize {
        let mut candidates: Vec<EpisodicMemory> = self
            .entries
            .iter()
            .copied()
            .filter(EpisodicMemory::shareable)
            .collect();
        candidates.sort_by_key(|e| std::cmp::Reverse((e.salience, e.tick)));

        let mut transferred = 0usize;
        for mem in candidates.into_iter().take(2) {
            if other.has_memory_of(mem.kind, mem.subject_id) {
                continue;
            }
            other.record(mem.retold(now_tick));
            transferred += 1;
        }
        transferred
    }
}

#[derive(Clone, Debug, Default)]
pub struct MemoryLedger {
    pub rings: FxHashMap<AgentId, MemoryRing<DEFAULT_MEMORY_CAP>>,
}

impl MemoryLedger {
    pub fn ring_of(&self, agent: AgentId) -> Option<&MemoryRing<DEFAULT_MEMORY_CAP>> {
        self.rings.get(&agent)
    }

    pub fn record_for(&mut self, agent: AgentId, mem: EpisodicMemory) {
        self.rings.entry(agent).or_default().record(mem);
    }

    pub fn gossip_between(&mut self, a: AgentId, b: AgentId, now_tick: u64) -> usize {
        if a == b {
            return 0;
        }
        let a_copy = self.rings.get(&a).cloned().unwrap_or_default();
        let b_copy = self.rings.get(&b).cloned().unwrap_or_default();
        let b_ring = self.rings.entry(b).or_default();
        let mut count = a_copy.gossip_to(b_ring, now_tick);
        let a_ring = self.rings.entry(a).or_default();
        count += b_copy.gossip_to(a_ring, now_tick);
        count
    }

    pub fn decay_all(&mut self, now_tick: u64) {
        for ring in self.rings.values_mut() {
            ring.decay(now_tick);
        }
    }
}
