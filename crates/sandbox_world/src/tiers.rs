//! 3-Tier Simulation LOD with hysteresis rings, deterministic `rayon` Tier 1
//! staggered stepping, and zero-per-tick `BinaryHeap<Reverse<SimEvent>>` Tier 2
//! analytical catch-up with exact `ItemKind` conservation.

#![warn(clippy::unwrap_used)]

use crate::agents::{AgentId, AgentKinematic, AgentStore, FLAG_ALIVE, FLAG_SEATED};
use crate::nav::{DoorwayQueueManager, step_crowd_movements};
use crate::needs::NeedDeltas;
use crate::needs_simd::NeedsSoaBatch;
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use worldgen::ChunkCoord;
use worldgen::Point;

pub const TIER0_PROMOTE_M: i64 = 110;
pub const TIER0_DEMOTE_M: i64 = 135;
pub const TIER1_PROMOTE_M: i64 = 600;
pub const TIER1_DEMOTE_M: i64 = 650;

pub const INTERIOR_LRU_CAP: usize = 512;

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SimTier {
    Tier0 = 0,
    Tier1 = 1,
    Tier2 = 2,
}

impl SimTier {
    #[inline]
    pub const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Tier0,
            1 => Self::Tier1,
            _ => Self::Tier2,
        }
    }
}

/// Classify next simulation tier using strict hysteresis bands:
/// - Tier 0: `0–120 m` (promote `< 110 m`, demote `> 135 m`)
/// - Tier 1: `120–600 m` (promote `<= 600 m`, demote `> 650 m`)
/// - Tier 2: `> 600 m` (demote `> 650 m`)
#[inline]
pub fn next_tier(current: SimTier, dist_sq: i64) -> SimTier {
    match current {
        SimTier::Tier0 => {
            if dist_sq > TIER1_DEMOTE_M * TIER1_DEMOTE_M {
                SimTier::Tier2
            } else if dist_sq > TIER0_DEMOTE_M * TIER0_DEMOTE_M {
                SimTier::Tier1
            } else {
                SimTier::Tier0
            }
        }
        SimTier::Tier1 => {
            if dist_sq < TIER0_PROMOTE_M * TIER0_PROMOTE_M {
                SimTier::Tier0
            } else if dist_sq > TIER1_DEMOTE_M * TIER1_DEMOTE_M {
                SimTier::Tier2
            } else {
                SimTier::Tier1
            }
        }
        SimTier::Tier2 => {
            if dist_sq < TIER0_PROMOTE_M * TIER0_PROMOTE_M {
                SimTier::Tier0
            } else if dist_sq <= TIER1_PROMOTE_M * TIER1_PROMOTE_M {
                SimTier::Tier1
            } else {
                SimTier::Tier2
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SimEventKind {
    ArriveWaypoint { dest_x: i32, dest_y: i32, level: i8 },
    CompleteWorkOrder,
    PeriodicNeedsUpdate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SimEvent {
    pub tick: u64,
    pub seq: u64,
    pub agent: AgentId,
    pub kind: SimEventKind,
}

/// Deterministic delta emitted by Tier 1 parallel graph evaluation and sorted by
/// `(ChunkCoord, Point, AgentId)` before sequential application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tier1Delta {
    chunk: ChunkCoord,
    point: Point,
    agent: AgentId,
    new_x: i32,
    new_y: i32,
    new_facing: u8,
    jobs_add: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TierSim {
    pub heap: BinaryHeap<Reverse<SimEvent>>,
    pub tier2_since: FxHashMap<AgentId, u64>,
    pub next_seq: u64,
    #[serde(skip)]
    pub doors: DoorwayQueueManager,
    #[serde(skip)]
    tier0_scratch: Vec<usize>,
    #[serde(skip)]
    tier1_scratch: Vec<usize>,
    #[serde(skip)]
    local_k_scratch: Vec<AgentKinematic>,
    #[serde(skip)]
    deltas_scratch: Vec<Tier1Delta>,
    #[serde(skip)]
    needs_soa_scratch: NeedsSoaBatch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TierTickSummary {
    pub tier0_count: usize,
    pub tier1_count: usize,
    pub tier2_count: usize,
    pub tier1_stepped: usize,
    pub tier2_events_fired: usize,
    pub promotions: usize,
    pub demotions: usize,
}

impl TierSim {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn schedule_event(&mut self, tick: u64, agent: AgentId, kind: SimEventKind) {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        self.heap.push(Reverse(SimEvent {
            tick,
            seq,
            agent,
            kind,
        }));
    }

    /// Update tier assignments around `focus` using hysteresis rings, running
    /// analytical catch-up on Tier 2 -> Tier 1/0 promotions and scheduling Tier 2 events
    /// on demotion while preserving 100% `ItemKind` conservation.
    pub fn sync_tiers(
        &mut self,
        agents: &mut AgentStore,
        focus: Point,
        tick: u64,
    ) -> (usize, usize) {
        let mut promotions = 0usize;
        let mut demotions = 0usize;

        for idx in 0..agents.kinematics.len() {
            let k = &agents.kinematics[idx];
            if k.flags & FLAG_ALIVE == 0 {
                continue;
            }
            let dx = i64::from(k.pos_x) - i64::from(focus.x);
            let dy = i64::from(k.pos_y) - i64::from(focus.y);
            let dist_sq = dx * dx + dy * dy;
            let old_tier = SimTier::from_u8(k.tier);
            let new_tier = next_tier(old_tier, dist_sq);
            if new_tier == old_tier {
                continue;
            }
            let id = AgentId(idx as u32);
            agents.kinematics[idx].tier = new_tier as u8;

            if new_tier == SimTier::Tier2 && old_tier != SimTier::Tier2 {
                demotions += 1;
                self.on_demote_to_tier2(agents, id, tick);
            } else if old_tier == SimTier::Tier2 && new_tier != SimTier::Tier2 {
                promotions += 1;
                self.on_promote_from_tier2(agents, id, tick);
            } else if new_tier < old_tier {
                promotions += 1;
            } else {
                demotions += 1;
            }
        }
        (promotions, demotions)
    }

    fn on_demote_to_tier2(&mut self, agents: &AgentStore, id: AgentId, tick: u64) {
        self.tier2_since.insert(id, tick);
        let k = &agents.kinematics[id.0 as usize];
        if k.pos_x != k.goal_x || k.pos_y != k.goal_y {
            let dist = u64::from(k.pos_x.abs_diff(k.goal_x))
                .saturating_add(u64::from(k.pos_y.abs_diff(k.goal_y)));
            self.schedule_event(
                tick.saturating_add(dist.max(1)),
                id,
                SimEventKind::ArriveWaypoint {
                    dest_x: k.goal_x,
                    dest_y: k.goal_y,
                    level: k.level,
                },
            );
        }
        if let Some(order) = agents.work_order(id)
            && order.due_tick > tick
        {
            self.schedule_event(order.due_tick, id, SimEventKind::CompleteWorkOrder);
        }
    }

    fn on_promote_from_tier2(&mut self, agents: &mut AgentStore, id: AgentId, tick: u64) {
        let Some(since) = self.tier2_since.remove(&id) else {
            return;
        };
        let elapsed = tick.saturating_sub(since);
        if elapsed == 0 {
            return;
        }
        let idx = id.0 as usize;
        // Analytical hunger catch-up (never alters item inventory).
        let hunger_gain = (elapsed / 24).min(100) as u8;
        agents.warm[idx].hunger = agents.warm[idx].hunger.saturating_add(hunger_gain).min(100);

        // Analytical kinematic catch-up toward goal.
        let k = &mut agents.kinematics[idx];
        let mut rem = elapsed;
        let dx = k.goal_x - k.pos_x;
        let step_x = i64::from(dx.abs()).min(rem as i64) as i32;
        k.pos_x += dx.signum() * step_x;
        rem = rem.saturating_sub(step_x as u64);

        let dy = k.goal_y - k.pos_y;
        let step_y = i64::from(dy.abs()).min(rem as i64) as i32;
        k.pos_y += dy.signum() * step_y;

        // If a work order was due during Tier 2 absence, finalize its work_buffer conservatively.
        if let Some(order) = agents.work_order(id).cloned()
            && order.due_tick <= tick
        {
            for stack in &order.work_buffer {
                agents.add_bag_item(id, stack.item, stack.quantity);
            }
            agents.set_work_order(id, None);
            agents.warm[idx].jobs = agents.warm[idx].jobs.saturating_add(1);
        }
    }

    /// Execute one simulation tick across all 3 tiers (`Tier0`, staggered `1/8` `Tier1`,
    /// and event-driven `Tier2`).
    pub fn step_tick(
        &mut self,
        agents: &mut AgentStore,
        focus: Point,
        tick: u64,
        parallel_tier1: bool,
    ) -> TierTickSummary {
        self.step_tick_with_nav(
            agents,
            focus,
            tick,
            parallel_tier1,
            &[],
            |_, _| true,
            &|_, _, _| true,
        )
    }

    /// Execute one simulation tick with real obstacle traversal, vehicle yielding (Tier 0),
    /// and deterministic read-only edge checks on staggered 8-tile Tier 1 steps.
    #[allow(clippy::too_many_arguments)]
    pub fn step_tick_with_nav<F, T1>(
        &mut self,
        agents: &mut AgentStore,
        focus: Point,
        tick: u64,
        parallel_tier1: bool,
        vehicle_tiles: &[Point],
        mut can_traverse: F,
        can_step_tier1: &T1,
    ) -> TierTickSummary
    where
        F: FnMut(worldgen::storeys::StoreyPosition, worldgen::storeys::StoreyPosition) -> bool,
        T1: Fn(Point, i8, usize) -> bool + Sync,
    {
        let mut tier0_indices = std::mem::take(&mut self.tier0_scratch);
        let mut tier1_bucket = std::mem::take(&mut self.tier1_scratch);
        tier0_indices.clear();
        tier1_bucket.clear();
        let mut tier0_count = 0usize;
        let mut tier1_count = 0usize;
        let mut tier2_count = 0usize;
        let mut promotions = 0usize;
        let mut demotions = 0usize;
        let bucket = (tick & 7) as u32;

        // Single fused scan across `agents.kinematics`: updates hysteresis rings and classifies
        // Tier-0 / staggered 1/8 Tier-1 / Tier-2 buckets in one cache pass (halving tick DRAM read).
        for idx in 0..agents.kinematics.len() {
            let k = &agents.kinematics[idx];
            if k.flags & FLAG_ALIVE == 0 {
                continue;
            }
            let dx = i64::from(k.pos_x) - i64::from(focus.x);
            let dy = i64::from(k.pos_y) - i64::from(focus.y);
            let dist_sq = dx * dx + dy * dy;
            let old_tier = SimTier::from_u8(k.tier);
            let new_tier = next_tier(old_tier, dist_sq);
            if new_tier != old_tier {
                let id = AgentId(idx as u32);
                agents.kinematics[idx].tier = new_tier as u8;
                if new_tier == SimTier::Tier2 && old_tier != SimTier::Tier2 {
                    demotions += 1;
                    self.on_demote_to_tier2(agents, id, tick);
                } else if old_tier == SimTier::Tier2 && new_tier != SimTier::Tier2 {
                    promotions += 1;
                    self.on_promote_from_tier2(agents, id, tick);
                } else if new_tier < old_tier {
                    promotions += 1;
                } else {
                    demotions += 1;
                }
            }
            match new_tier {
                SimTier::Tier0 => {
                    tier0_count += 1;
                    tier0_indices.push(idx);
                }
                SimTier::Tier1 => {
                    tier1_count += 1;
                    if (idx as u32 & 7) == bucket {
                        tier1_bucket.push(idx);
                    }
                }
                SimTier::Tier2 => {
                    tier2_count += 1;
                }
            }
        }

        // Tier 0: full steering + swap-move + doorway queues for the small local window.
        if !tier0_indices.is_empty() {
            if tier0_indices.len() == agents.kinematics.len() {
                step_crowd_movements(
                    &mut agents.kinematics,
                    &mut self.doors,
                    vehicle_tiles,
                    &mut can_traverse,
                    |_| None,
                    |_| false,
                    |_| {},
                );
            } else {
                let mut local_k = std::mem::take(&mut self.local_k_scratch);
                local_k.clear();
                local_k.extend(tier0_indices.iter().map(|&i| agents.kinematics[i]));
                step_crowd_movements(
                    &mut local_k,
                    &mut self.doors,
                    vehicle_tiles,
                    &mut can_traverse,
                    |_| None,
                    |_| false,
                    |_| {},
                );
                for (local_i, &slot) in tier0_indices.iter().enumerate() {
                    agents.kinematics[slot] = local_k[local_i];
                }
                self.local_k_scratch = local_k;
            }
            for &slot in &tier0_indices {
                if tick.is_multiple_of(24) {
                    agents.warm[slot].hunger = agents.warm[slot].hunger.saturating_add(1).min(100);
                }
            }
        }

        // Tier 1: staggered 1/8 bucket parallel graph step via rayon with deterministic collect-and-sort.
        let tier1_stepped = tier1_bucket.len();
        if !tier1_bucket.is_empty() {
            let eval_agent = |slot: usize| -> Tier1Delta {
                let k = agents.kinematics[slot];
                let mut nx = k.pos_x;
                let mut ny = k.pos_y;
                let mut facing = k.facing;
                let mut jobs_add = 0u32;

                if k.flags & FLAG_SEATED == 0 && (nx != k.goal_x || ny != k.goal_y) {
                    // 8-tick staggered step: advance up to 8 single cardinal tiles while honoring
                    // cached obstacle edges (with perpendicular detour try when blocked).
                    for _ in 0..8 {
                        if nx == k.goal_x && ny == k.goal_y {
                            break;
                        }
                        let dx = k.goal_x - nx;
                        let dy = k.goal_y - ny;
                        let mut tries = [255usize; 2];
                        let mut n_tries = 0;
                        if dx != 0 {
                            tries[n_tries] = if dx > 0 { 1 } else { 3 };
                            n_tries += 1;
                        }
                        if dy != 0 {
                            tries[n_tries] = if dy > 0 { 2 } else { 0 };
                            n_tries += 1;
                        }
                        let here = Point::new(nx, ny);
                        let mut stepped = false;
                        for &dir_idx in &tries[..n_tries] {
                            if can_step_tier1(here, k.level, dir_idx) {
                                let (ox, oy, _) = super::nav::grid::DIRS[dir_idx];
                                nx += ox;
                                ny += oy;
                                facing = dir_idx as u8;
                                stepped = true;
                                break;
                            }
                        }
                        if !stepped {
                            break;
                        }
                    }
                    if nx == k.goal_x && ny == k.goal_y {
                        jobs_add = 1;
                    }
                }
                let pt = Point::new(nx, ny);
                Tier1Delta {
                    chunk: pt.chunk(),
                    point: pt,
                    agent: AgentId(slot as u32),
                    new_x: nx,
                    new_y: ny,
                    new_facing: facing,
                    jobs_add,
                }
            };

            let mut deltas = std::mem::take(&mut self.deltas_scratch);
            deltas.clear();
            if parallel_tier1 && tier1_bucket.len() >= 512 {
                deltas.par_extend(
                    tier1_bucket
                        .par_iter()
                        .with_min_len(256)
                        .map(|&slot| eval_agent(slot)),
                );
            } else {
                deltas.extend(tier1_bucket.iter().map(|&slot| eval_agent(slot)));
            }

            // Deterministic total order key: `(ChunkCoord, Point, AgentId)`.
            deltas
                .sort_unstable_by_key(|d| (d.chunk.x, d.chunk.y, d.point.x, d.point.y, d.agent.0));

            for &d in &deltas {
                let slot = d.agent.0 as usize;
                let k = &mut agents.kinematics[slot];
                k.pos_x = d.new_x;
                k.pos_y = d.new_y;
                k.facing = d.new_facing;
                agents.warm[slot].jobs = agents.warm[slot].jobs.saturating_add(d.jobs_add);
            }
            let mut needs_soa = std::mem::take(&mut self.needs_soa_scratch);
            agents.apply_needs_delta_indexed_soa(
                &tier1_bucket,
                NeedDeltas {
                    hunger: 1,
                    ..NeedDeltas::ZERO
                },
                &mut needs_soa,
            );
            self.needs_soa_scratch = needs_soa;
            self.deltas_scratch = deltas;
        }

        // Tier 2: zero-per-tick event-driven min-heap pop.
        let mut tier2_events_fired = 0usize;
        while let Some(Reverse(ev)) = self.heap.peek().copied() {
            if ev.tick > tick {
                break;
            }
            self.heap.pop();
            let slot = ev.agent.0 as usize;
            if !agents.is_alive(ev.agent)
                || SimTier::from_u8(agents.kinematics[slot].tier) != SimTier::Tier2
            {
                continue;
            }
            tier2_events_fired += 1;
            match ev.kind {
                SimEventKind::ArriveWaypoint {
                    dest_x,
                    dest_y,
                    level,
                } => {
                    let k = &mut agents.kinematics[slot];
                    k.pos_x = dest_x;
                    k.pos_y = dest_y;
                    k.level = level;
                    agents.warm[slot].jobs = agents.warm[slot].jobs.saturating_add(1);
                }
                SimEventKind::CompleteWorkOrder => {
                    if let Some(order) = agents.work_order(ev.agent).cloned()
                        && order.due_tick <= tick
                    {
                        for stack in &order.work_buffer {
                            agents.add_bag_item(ev.agent, stack.item, stack.quantity);
                        }
                        agents.set_work_order(ev.agent, None);
                        agents.warm[slot].jobs = agents.warm[slot].jobs.saturating_add(1);
                    }
                }
                SimEventKind::PeriodicNeedsUpdate => {
                    agents.warm[slot].hunger = agents.warm[slot].hunger.saturating_add(1).min(100);
                }
            }
        }

        // Rebuild Tier 0/1 spatial hash only (skipping far Tier 2 agents!).
        if tier0_count + tier1_count > 0 && (tier0_count > 0 || tier1_stepped > 0) {
            agents.rebuild_spatial_active();
        }
        self.tier0_scratch = tier0_indices;
        self.tier1_scratch = tier1_bucket;

        TierTickSummary {
            tier0_count,
            tier1_count,
            tier2_count,
            tier1_stepped,
            tier2_events_fired,
            promotions,
            demotions,
        }
    }

    /// Fast-forward analytical jump across `ticks` for Tier 2 when no Tier 0/1 work runs.
    pub fn fast_forward_tier2(&mut self, agents: &mut AgentStore, target_tick: u64) -> usize {
        let mut fired = 0usize;
        while let Some(Reverse(ev)) = self.heap.peek().copied() {
            if ev.tick > target_tick {
                break;
            }
            self.heap.pop();
            let slot = ev.agent.0 as usize;
            if !agents.is_alive(ev.agent)
                || SimTier::from_u8(agents.kinematics[slot].tier) != SimTier::Tier2
            {
                continue;
            }
            fired += 1;
            match ev.kind {
                SimEventKind::ArriveWaypoint {
                    dest_x,
                    dest_y,
                    level,
                } => {
                    let k = &mut agents.kinematics[slot];
                    k.pos_x = dest_x;
                    k.pos_y = dest_y;
                    k.level = level;
                    agents.warm[slot].jobs = agents.warm[slot].jobs.saturating_add(1);
                }
                SimEventKind::CompleteWorkOrder => {
                    if let Some(order) = agents.work_order(ev.agent).cloned()
                        && order.due_tick <= target_tick
                    {
                        for stack in &order.work_buffer {
                            agents.add_bag_item(ev.agent, stack.item, stack.quantity);
                        }
                        agents.set_work_order(ev.agent, None);
                        agents.warm[slot].jobs = agents.warm[slot].jobs.saturating_add(1);
                    }
                }
                SimEventKind::PeriodicNeedsUpdate => {
                    agents.warm[slot].hunger = agents.warm[slot].hunger.saturating_add(1).min(100);
                }
            }
        }
        fired
    }
}
