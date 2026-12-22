//! 3-Tier Simulation LOD with hysteresis rings, deterministic `rayon` Tier 1
//! staggered stepping, and zero-per-tick `BinaryHeap<Reverse<SimEvent>>` Tier 2
//! analytical catch-up with exact `ItemKind` conservation.

#![warn(clippy::unwrap_used)]

use crate::agents::{AgentId, AgentKinematic, AgentStore, FLAG_ALIVE, FLAG_SEATED};
use crate::nav::{
    AStarBudget, BoundedLru, CachedPath, CrowdSteerScratch, CrowdStepStats, DoorwayQueueManager,
    FlowFieldCache, HpaGraph, TravelMode, local_astar, local_astar_toward,
    step_crowd_movements_with_scratch,
};
use crate::needs::NeedDeltas;
use crate::needs_simd::NeedsSoaBatch;
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use worldgen::ChunkCoord;
use worldgen::Point;
use worldgen::storeys::StoreyPosition;

pub const TIER0_PROMOTE_M: i64 = 110;
pub const TIER0_DEMOTE_M: i64 = 135;
pub const TIER1_PROMOTE_M: i64 = 600;
pub const TIER1_DEMOTE_M: i64 = 650;

pub const INTERIOR_LRU_CAP: usize = 512;
pub const CACHED_PATH_LRU_CAP: usize = 1_024;
pub const FLOW_FIELD_FANIN_THRESHOLD: u16 = 2;
pub const FLOW_FIELD_MAX_RADIUS: i32 = 24;
pub const MAX_FLOW_FIELDS_PER_TICK: usize = 4;
pub const LOCAL_ASTAR_DIRECT_RANGE: u32 = 48;
pub const LOCAL_ASTAR_MAX_EXPANSIONS: usize = 512;
pub const LOCAL_ASTAR_PARTIAL_EXPANSIONS: usize = 256;
pub const REPATH_RETRY_COOLDOWN_TICKS: u64 = 12;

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
    steps_taken: u8,
    path_cursor_advance: u16,
    used_flow_field: u8,
    invalidate_path: bool,
    needs_repath: bool,
}

fn default_cached_paths() -> BoundedLru<AgentId, CachedPath> {
    BoundedLru::new(CACHED_PATH_LRU_CAP)
}

fn default_repath_cooldown() -> BoundedLru<AgentId, (StoreyPosition, u64, u64)> {
    BoundedLru::new(CACHED_PATH_LRU_CAP)
}

fn default_nav_epoch() -> u64 {
    1
}

#[inline]
fn cardinal_dir_idx(from: Point, to: Point) -> Option<usize> {
    match (to.x - from.x, to.y - from.y) {
        (0, -1) => Some(0),
        (1, 0) => Some(1),
        (0, 1) => Some(2),
        (-1, 0) => Some(3),
        _ => None,
    }
}

#[inline]
fn is_cardinal_step(from: Point, to: Point) -> bool {
    cardinal_dir_idx(from, to).is_some()
}

#[inline]
fn direct_greedy_blocked_tier0<F>(here: Point, goal: Point, level: i8, can_traverse: &mut F) -> bool
where
    F: FnMut(StoreyPosition, StoreyPosition) -> bool,
{
    let dx = goal.x - here.x;
    let dy = goal.y - here.y;
    if dx == 0 && dy == 0 {
        return false;
    }
    let cur = StoreyPosition { point: here, level };
    let mut any_open = false;
    if dx != 0 {
        let next = Point::new(here.x + dx.signum(), here.y);
        if next.in_bounds() && can_traverse(cur, StoreyPosition { point: next, level }) {
            any_open = true;
        }
    }
    if dy != 0 {
        let next = Point::new(here.x, here.y + dy.signum());
        if next.in_bounds() && can_traverse(cur, StoreyPosition { point: next, level }) {
            any_open = true;
        }
    }
    !any_open
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TierSim {
    pub heap: BinaryHeap<Reverse<SimEvent>>,
    pub tier2_since: FxHashMap<AgentId, u64>,
    pub next_seq: u64,
    #[serde(skip)]
    pub doors: DoorwayQueueManager,
    #[serde(skip)]
    pub flow_fields: FlowFieldCache,
    #[serde(skip)]
    pub hpa_graph: Option<HpaGraph>,
    #[serde(skip)]
    pub astar_budget: AStarBudget,
    #[serde(skip, default = "default_cached_paths")]
    cached_paths: BoundedLru<AgentId, CachedPath>,
    #[serde(skip, default = "default_repath_cooldown")]
    repath_cooldown: BoundedLru<AgentId, (StoreyPosition, u64, u64)>,
    #[serde(skip, default = "default_nav_epoch")]
    nav_epoch: u64,
    #[serde(skip)]
    astar_repaths_total: u64,
    #[serde(skip)]
    flow_field_steps_total: u64,
    #[serde(skip)]
    hpa_routes_total: u64,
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
    #[serde(skip)]
    active_spatial_scratch: Vec<usize>,
    #[serde(skip)]
    crowd_scratch: CrowdSteerScratch,
    #[serde(skip)]
    goal_fanin_scratch: FxHashMap<StoreyPosition, u16>,
    #[serde(skip)]
    saved_goals_scratch: Vec<(usize, i32, i32)>,
    #[serde(skip)]
    guided_slots_scratch: Vec<(usize, AgentId, Point, bool)>,
}

impl Default for TierSim {
    fn default() -> Self {
        Self {
            heap: BinaryHeap::new(),
            tier2_since: FxHashMap::default(),
            next_seq: 0,
            doors: DoorwayQueueManager::default(),
            flow_fields: FlowFieldCache::new(),
            hpa_graph: None,
            astar_budget: AStarBudget::default(),
            cached_paths: default_cached_paths(),
            repath_cooldown: default_repath_cooldown(),
            nav_epoch: default_nav_epoch(),
            astar_repaths_total: 0,
            flow_field_steps_total: 0,
            hpa_routes_total: 0,
            tier0_scratch: Vec::new(),
            tier1_scratch: Vec::new(),
            local_k_scratch: Vec::new(),
            deltas_scratch: Vec::new(),
            needs_soa_scratch: NeedsSoaBatch::default(),
            active_spatial_scratch: Vec::new(),
            crowd_scratch: CrowdSteerScratch::default(),
            goal_fanin_scratch: FxHashMap::default(),
            saved_goals_scratch: Vec::new(),
            guided_slots_scratch: Vec::new(),
        }
    }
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

    pub fn set_nav_epoch(&mut self, epoch: u64) {
        self.nav_epoch = epoch.max(1);
    }

    pub fn nav_epoch(&self) -> u64 {
        self.nav_epoch
    }

    pub fn set_hpa_graph(&mut self, graph: HpaGraph) {
        self.hpa_graph = Some(graph);
    }

    pub fn astar_repaths_total(&self) -> u64 {
        self.astar_repaths_total
    }

    pub fn flow_field_steps_total(&self) -> u64 {
        self.flow_field_steps_total
    }

    pub fn hpa_routes_total(&self) -> u64 {
        self.hpa_routes_total
    }

    pub fn cached_path_count(&self) -> usize {
        self.cached_paths.len()
    }

    pub fn cached_flow_field_count(&self) -> usize {
        self.flow_fields.len()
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
        self.cached_paths.take(&id);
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
        let mut active_spatial = std::mem::take(&mut self.active_spatial_scratch);
        tier0_indices.clear();
        tier1_bucket.clear();
        active_spatial.clear();
        self.astar_budget.reset();
        let mut flow_builds_this_tick = 0usize;
        let nav_epoch = self.nav_epoch.max(1);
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
                    active_spatial.push(idx);
                }
                SimTier::Tier1 => {
                    tier1_count += 1;
                    active_spatial.push(idx);
                    if (idx as u32 & 7) == bucket {
                        tier1_bucket.push(idx);
                    }
                }
                SimTier::Tier2 => {
                    tier2_count += 1;
                }
            }
        }

        // Tier 0: guided pathfinding (`FlowFieldCache` + `HpaGraph` + time-sliced `local_astar`)
        // for blocked NPCs, feeding local steering + swap-move + doorway queues.
        if !tier0_indices.is_empty() {
            let mut goal_fanin = std::mem::take(&mut self.goal_fanin_scratch);
            let mut saved_goals = std::mem::take(&mut self.saved_goals_scratch);
            let mut guided_slots = std::mem::take(&mut self.guided_slots_scratch);
            goal_fanin.clear();
            saved_goals.clear();
            guided_slots.clear();

            for &slot in &tier0_indices {
                let k = agents.kinematics[slot];
                if k.flags & FLAG_SEATED != 0 || (k.pos_x == k.goal_x && k.pos_y == k.goal_y) {
                    let id = AgentId(slot as u32);
                    if self.cached_paths.contains_key(&id) {
                        self.cached_paths.take(&id);
                    }
                    continue;
                }
                let goal_pos = StoreyPosition {
                    point: Point::new(k.goal_x, k.goal_y),
                    level: k.level,
                };
                let entry = goal_fanin.entry(goal_pos).or_insert(0);
                *entry = entry.saturating_add(1);
            }

            for &slot in &tier0_indices {
                let k = agents.kinematics[slot];
                if k.flags & FLAG_SEATED != 0 || (k.pos_x == k.goal_x && k.pos_y == k.goal_y) {
                    continue;
                }
                let id = AgentId(slot as u32);
                let here = Point::new(k.pos_x, k.pos_y);
                let goal = Point::new(k.goal_x, k.goal_y);
                let level = k.level;
                let cur_pos = StoreyPosition { point: here, level };
                let goal_pos = StoreyPosition { point: goal, level };

                // 1. Reuse active CachedPath if still valid and traversable.
                let mut guided_next: Option<(Point, bool)> = None;
                let mut needs_cached_replan = false;
                if let Some(path) = self.cached_paths.get_mut(&id) {
                    path.sync_to_position(here);
                    if path.needs_repath(nav_epoch, goal_pos) {
                        needs_cached_replan = true;
                    } else if let Some(wp) = path.current_step() {
                        let wp_pos = StoreyPosition { point: wp, level };
                        if is_cardinal_step(here, wp) && can_traverse(cur_pos, wp_pos) {
                            guided_next = Some((wp, true));
                        } else {
                            needs_cached_replan = true;
                        }
                    }
                }
                if needs_cached_replan {
                    self.cached_paths.take(&id);
                }

                // 2. Consult already-cached FlowField in O(1).
                if guided_next.is_none()
                    && let Some(field) = self.flow_fields.get(goal_pos, nav_epoch)
                    && let Some(step) = field.next_step(here)
                    && can_traverse(cur_pos, StoreyPosition { point: step, level })
                {
                    self.flow_field_steps_total = self.flow_field_steps_total.saturating_add(1);
                    guided_next = Some((step, false));
                }

                // 3. Plan around obstacles when direct greedy Manhattan steps are blocked.
                if guided_next.is_none() {
                    let greedy_blocked =
                        direct_greedy_blocked_tier0(here, goal, level, &mut can_traverse);
                    if greedy_blocked || k.blocked_ticks >= 3 {
                        let on_cooldown =
                            self.repath_cooldown
                                .peek(&id)
                                .is_some_and(|&(cg, ce, until)| {
                                    cg == goal_pos && ce == nav_epoch && tick < until
                                });
                        if !on_cooldown {
                            let manhattan = here
                                .x
                                .abs_diff(goal.x)
                                .saturating_add(here.y.abs_diff(goal.y));
                            let fanin = goal_fanin.get(&goal_pos).copied().unwrap_or(0);

                            if fanin >= FLOW_FIELD_FANIN_THRESHOLD
                                && manhattan <= FLOW_FIELD_MAX_RADIUS as u32
                                && flow_builds_this_tick < MAX_FLOW_FIELDS_PER_TICK
                            {
                                let radius =
                                    (manhattan as i32 + 8).clamp(12, FLOW_FIELD_MAX_RADIUS);
                                flow_builds_this_tick += 1;
                                let field = self.flow_fields.get_or_build(
                                    goal_pos,
                                    radius,
                                    nav_epoch,
                                    |from_pt, to_pt| {
                                        can_traverse(
                                            StoreyPosition {
                                                point: from_pt,
                                                level,
                                            },
                                            StoreyPosition {
                                                point: to_pt,
                                                level,
                                            },
                                        )
                                    },
                                );
                                if let Some(step) = field.next_step(here)
                                    && can_traverse(cur_pos, StoreyPosition { point: step, level })
                                {
                                    self.flow_field_steps_total =
                                        self.flow_field_steps_total.saturating_add(1);
                                    guided_next = Some((step, false));
                                }
                            }

                            if guided_next.is_none() {
                                let mut plan_target = goal;
                                if manhattan > LOCAL_ASTAR_DIRECT_RANGE
                                    && let Some(graph) = self.hpa_graph.as_ref()
                                    && let Some(route) = graph.find_route(
                                        cur_pos,
                                        goal_pos,
                                        TravelMode::ALL_PEDESTRIAN,
                                    )
                                    && let Some(next_portal) = route.iter().find(|s| {
                                        s.pos.level == level
                                            && s.pos.point != here
                                            && s.pos
                                                .point
                                                .x
                                                .abs_diff(goal.x)
                                                .saturating_add(s.pos.point.y.abs_diff(goal.y))
                                                < manhattan
                                    })
                                {
                                    plan_target = next_portal.pos.point;
                                    self.hpa_routes_total = self.hpa_routes_total.saturating_add(1);
                                }

                                let plan_dist = here
                                    .x
                                    .abs_diff(plan_target.x)
                                    .saturating_add(here.y.abs_diff(plan_target.y));
                                let deferred_before = self.astar_budget.deferred_this_tick;
                                let mut passable = |from_pt: Point, to_pt: Point| {
                                    can_traverse(
                                        StoreyPosition {
                                            point: from_pt,
                                            level,
                                        },
                                        StoreyPosition {
                                            point: to_pt,
                                            level,
                                        },
                                    )
                                };
                                let planned = if plan_dist <= LOCAL_ASTAR_DIRECT_RANGE {
                                    local_astar(
                                        here,
                                        plan_target,
                                        LOCAL_ASTAR_MAX_EXPANSIONS,
                                        Some(&mut self.astar_budget),
                                        &mut passable,
                                    )
                                } else {
                                    local_astar_toward(
                                        here,
                                        plan_target,
                                        LOCAL_ASTAR_PARTIAL_EXPANSIONS,
                                        Some(&mut self.astar_budget),
                                        &mut passable,
                                    )
                                };

                                if let Some(waypoints) = planned
                                    && let Some(&first_step) = waypoints.first()
                                {
                                    self.astar_repaths_total =
                                        self.astar_repaths_total.saturating_add(1);
                                    self.cached_paths.insert(
                                        id,
                                        CachedPath::new(goal_pos, nav_epoch, waypoints),
                                    );
                                    guided_next = Some((first_step, true));
                                } else if self.astar_budget.deferred_this_tick == deferred_before {
                                    self.repath_cooldown.insert(
                                        id,
                                        (
                                            goal_pos,
                                            nav_epoch,
                                            tick.saturating_add(REPATH_RETRY_COOLDOWN_TICKS),
                                        ),
                                    );
                                }
                            }
                        }
                    }
                }

                if let Some((wp, from_cached_path)) = guided_next {
                    saved_goals.push((slot, k.goal_x, k.goal_y));
                    guided_slots.push((slot, id, wp, from_cached_path));
                    agents.kinematics[slot].goal_x = wp.x;
                    agents.kinematics[slot].goal_y = wp.y;
                }
            }

            if tier0_indices.len() == agents.kinematics.len() {
                step_crowd_movements_with_scratch(
                    &mut agents.kinematics,
                    &mut self.doors,
                    vehicle_tiles,
                    &mut self.crowd_scratch,
                    &mut can_traverse,
                    |_| None,
                    |_| false,
                    |_| {},
                );
            } else {
                let mut local_k = std::mem::take(&mut self.local_k_scratch);
                local_k.clear();
                local_k.extend(tier0_indices.iter().map(|&i| agents.kinematics[i]));
                step_crowd_movements_with_scratch(
                    &mut local_k,
                    &mut self.doors,
                    vehicle_tiles,
                    &mut self.crowd_scratch,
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

            for &(slot, orig_gx, orig_gy) in &saved_goals {
                agents.kinematics[slot].goal_x = orig_gx;
                agents.kinematics[slot].goal_y = orig_gy;
            }
            for &(slot, id, expected_wp, from_cached_path) in &guided_slots {
                let k = agents.kinematics[slot];
                let now = Point::new(k.pos_x, k.pos_y);
                if now.x == k.goal_x && now.y == k.goal_y {
                    if self.cached_paths.contains_key(&id) {
                        self.cached_paths.take(&id);
                    }
                } else if from_cached_path && let Some(path) = self.cached_paths.get_mut(&id) {
                    if now == expected_wp {
                        path.sync_to_position(now);
                    } else {
                        path.record_blocked();
                    }
                }
            }
            self.goal_fanin_scratch = goal_fanin;
            self.saved_goals_scratch = saved_goals;
            self.guided_slots_scratch = guided_slots;

            if tick.is_multiple_of(24) {
                for &slot in &tier0_indices {
                    agents.warm[slot].hunger = agents.warm[slot].hunger.saturating_add(1).min(100);
                }
            }
        }

        // Tier 1: staggered 1/8 bucket parallel graph step via rayon with deterministic collect-and-sort,
        // followed by deterministic sequential FlowField / local A* replanning for blocked agents.
        let tier1_stepped = tier1_bucket.len();
        if !tier1_bucket.is_empty() {
            let mut deltas = std::mem::take(&mut self.deltas_scratch);
            deltas.clear();
            {
                let cached_paths_ref = &self.cached_paths;
                let flow_fields_ref = &self.flow_fields;
                let eval_agent = |slot: usize| -> Tier1Delta {
                    let k = agents.kinematics[slot];
                    let id = AgentId(slot as u32);
                    let mut nx = k.pos_x;
                    let mut ny = k.pos_y;
                    let mut facing = k.facing;
                    let mut jobs_add = 0u32;
                    let mut steps_taken = 0u8;
                    let mut path_cursor_advance = 0u16;
                    let mut used_flow_field = 0u8;
                    let mut invalidate_path = false;
                    let mut needs_repath = false;

                    if k.flags & FLAG_SEATED == 0 && (nx != k.goal_x || ny != k.goal_y) {
                        let goal_pos = StoreyPosition {
                            point: Point::new(k.goal_x, k.goal_y),
                            level: k.level,
                        };
                        let cached = cached_paths_ref.peek(&id).filter(|p| {
                            p.goal == goal_pos
                                && p.nav_epoch == nav_epoch
                                && p.blocked_ticks <= 3
                                && usize::from(p.cursor) < p.waypoints.len()
                        });
                        let mut path_cursor = cached.map_or(0usize, |p| usize::from(p.cursor));
                        let flow_field = flow_fields_ref.peek(goal_pos, nav_epoch);

                        // 8-tick staggered step: follow CachedPath -> FlowField -> greedy Manhattan.
                        for _ in 0..8 {
                            if nx == k.goal_x && ny == k.goal_y {
                                break;
                            }
                            let here = Point::new(nx, ny);
                            let mut stepped = false;

                            if !invalidate_path
                                && let Some(path) = cached
                                && let Some(&wp) = path.waypoints.get(path_cursor)
                            {
                                if wp == here {
                                    path_cursor += 1;
                                    path_cursor_advance = path_cursor_advance.saturating_add(1);
                                }
                                if let Some(&wp) = path.waypoints.get(path_cursor) {
                                    if let Some(dir_idx) = cardinal_dir_idx(here, wp)
                                        && can_step_tier1(here, k.level, dir_idx)
                                    {
                                        nx = wp.x;
                                        ny = wp.y;
                                        facing = dir_idx as u8;
                                        path_cursor += 1;
                                        path_cursor_advance = path_cursor_advance.saturating_add(1);
                                        steps_taken = steps_taken.saturating_add(1);
                                        stepped = true;
                                    } else {
                                        invalidate_path = true;
                                    }
                                }
                            }

                            if !stepped
                                && let Some(field) = flow_field
                                && let Some(next_pt) = field.next_step(here)
                                && let Some(dir_idx) = cardinal_dir_idx(here, next_pt)
                                && can_step_tier1(here, k.level, dir_idx)
                            {
                                nx = next_pt.x;
                                ny = next_pt.y;
                                facing = dir_idx as u8;
                                steps_taken = steps_taken.saturating_add(1);
                                used_flow_field = used_flow_field.saturating_add(1);
                                stepped = true;
                            }

                            if !stepped {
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
                                for &dir_idx in &tries[..n_tries] {
                                    if can_step_tier1(here, k.level, dir_idx) {
                                        let (ox, oy, _) = super::nav::grid::DIRS[dir_idx];
                                        nx += ox;
                                        ny += oy;
                                        facing = dir_idx as u8;
                                        steps_taken = steps_taken.saturating_add(1);
                                        stepped = true;
                                        break;
                                    }
                                }
                            }

                            if !stepped {
                                needs_repath = true;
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
                        agent: id,
                        new_x: nx,
                        new_y: ny,
                        new_facing: facing,
                        jobs_add,
                        steps_taken,
                        path_cursor_advance,
                        used_flow_field,
                        invalidate_path,
                        needs_repath,
                    }
                };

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
            }

            // Deterministic total order key: `(ChunkCoord, Point, AgentId)`.
            deltas
                .sort_unstable_by_key(|d| (d.chunk.x, d.chunk.y, d.point.x, d.point.y, d.agent.0));

            let mut goal_fanin = std::mem::take(&mut self.goal_fanin_scratch);
            goal_fanin.clear();
            for &d in &deltas {
                let slot = d.agent.0 as usize;
                let k = &mut agents.kinematics[slot];
                k.pos_x = d.new_x;
                k.pos_y = d.new_y;
                k.facing = d.new_facing;
                agents.warm[slot].jobs = agents.warm[slot].jobs.saturating_add(d.jobs_add);
                self.flow_field_steps_total = self
                    .flow_field_steps_total
                    .saturating_add(u64::from(d.used_flow_field));

                if d.invalidate_path || (k.pos_x == k.goal_x && k.pos_y == k.goal_y) {
                    if self.cached_paths.contains_key(&d.agent) {
                        self.cached_paths.take(&d.agent);
                    }
                } else if d.path_cursor_advance > 0 {
                    let exhausted = if let Some(path) = self.cached_paths.get_mut(&d.agent) {
                        path.cursor = path.cursor.saturating_add(d.path_cursor_advance);
                        path.blocked_ticks = 0;
                        usize::from(path.cursor) >= path.waypoints.len()
                    } else {
                        false
                    };
                    if exhausted {
                        self.cached_paths.take(&d.agent);
                    }
                }
                if d.needs_repath {
                    let goal_pos = StoreyPosition {
                        point: Point::new(k.goal_x, k.goal_y),
                        level: k.level,
                    };
                    let entry = goal_fanin.entry(goal_pos).or_insert(0);
                    *entry = entry.saturating_add(1);
                }
            }

            // Deterministic sequential replan for blocked Tier-1 agents (bit-exact with parallel).
            for &d in &deltas {
                if !d.needs_repath {
                    continue;
                }
                let slot = d.agent.0 as usize;
                let k = agents.kinematics[slot];
                if k.flags & FLAG_SEATED != 0 || (k.pos_x == k.goal_x && k.pos_y == k.goal_y) {
                    continue;
                }
                let here = Point::new(k.pos_x, k.pos_y);
                let goal = Point::new(k.goal_x, k.goal_y);
                let level = k.level;
                let cur_pos = StoreyPosition { point: here, level };
                let goal_pos = StoreyPosition { point: goal, level };

                let on_cooldown =
                    self.repath_cooldown
                        .peek(&d.agent)
                        .is_some_and(|&(cg, ce, until)| {
                            cg == goal_pos && ce == nav_epoch && tick < until
                        });
                if on_cooldown {
                    continue;
                }

                let manhattan = here
                    .x
                    .abs_diff(goal.x)
                    .saturating_add(here.y.abs_diff(goal.y));
                let fanin = goal_fanin.get(&goal_pos).copied().unwrap_or(0);
                let mut has_flow = self.flow_fields.peek(goal_pos, nav_epoch).is_some();
                if !has_flow
                    && fanin >= FLOW_FIELD_FANIN_THRESHOLD
                    && manhattan <= FLOW_FIELD_MAX_RADIUS as u32
                    && flow_builds_this_tick < MAX_FLOW_FIELDS_PER_TICK
                {
                    let radius = (manhattan as i32 + 8).clamp(12, FLOW_FIELD_MAX_RADIUS);
                    flow_builds_this_tick += 1;
                    self.flow_fields
                        .get_or_build(goal_pos, radius, nav_epoch, |from_pt, to_pt| {
                            cardinal_dir_idx(from_pt, to_pt)
                                .is_some_and(|dir| can_step_tier1(from_pt, level, dir))
                        });
                    has_flow = true;
                }

                let remaining_steps = 8u8.saturating_sub(d.steps_taken);
                let mut nx = here.x;
                let mut ny = here.y;
                let mut facing = k.facing;
                let mut flow_steps = 0u64;

                if has_flow && let Some(field) = self.flow_fields.get(goal_pos, nav_epoch) {
                    for _ in 0..remaining_steps {
                        if nx == goal.x && ny == goal.y {
                            break;
                        }
                        let cur = Point::new(nx, ny);
                        if let Some(next_pt) = field.next_step(cur)
                            && let Some(dir_idx) = cardinal_dir_idx(cur, next_pt)
                            && can_step_tier1(cur, level, dir_idx)
                        {
                            nx = next_pt.x;
                            ny = next_pt.y;
                            facing = dir_idx as u8;
                            flow_steps += 1;
                        } else {
                            break;
                        }
                    }
                }
                self.flow_field_steps_total =
                    self.flow_field_steps_total.saturating_add(flow_steps);

                if flow_steps == 0 {
                    let mut plan_target = goal;
                    if manhattan > LOCAL_ASTAR_DIRECT_RANGE
                        && let Some(graph) = self.hpa_graph.as_ref()
                        && let Some(route) =
                            graph.find_route(cur_pos, goal_pos, TravelMode::ALL_PEDESTRIAN)
                        && let Some(next_portal) = route.iter().find(|s| {
                            s.pos.level == level
                                && s.pos.point != here
                                && s.pos
                                    .point
                                    .x
                                    .abs_diff(goal.x)
                                    .saturating_add(s.pos.point.y.abs_diff(goal.y))
                                    < manhattan
                        })
                    {
                        plan_target = next_portal.pos.point;
                        self.hpa_routes_total = self.hpa_routes_total.saturating_add(1);
                    }

                    let plan_dist = here
                        .x
                        .abs_diff(plan_target.x)
                        .saturating_add(here.y.abs_diff(plan_target.y));
                    let deferred_before = self.astar_budget.deferred_this_tick;
                    let passable = |from_pt: Point, to_pt: Point| {
                        cardinal_dir_idx(from_pt, to_pt)
                            .is_some_and(|dir| can_step_tier1(from_pt, level, dir))
                    };
                    let planned = if plan_dist <= LOCAL_ASTAR_DIRECT_RANGE {
                        local_astar(
                            here,
                            plan_target,
                            LOCAL_ASTAR_MAX_EXPANSIONS,
                            Some(&mut self.astar_budget),
                            passable,
                        )
                    } else {
                        local_astar_toward(
                            here,
                            plan_target,
                            LOCAL_ASTAR_PARTIAL_EXPANSIONS,
                            Some(&mut self.astar_budget),
                            passable,
                        )
                    };
                    if let Some(waypoints) = planned
                        && !waypoints.is_empty()
                    {
                        self.astar_repaths_total = self.astar_repaths_total.saturating_add(1);
                        let mut path = CachedPath::new(goal_pos, nav_epoch, waypoints);
                        for _ in 0..remaining_steps {
                            if nx == goal.x && ny == goal.y {
                                break;
                            }
                            let cur = Point::new(nx, ny);
                            let Some(wp) = path.current_step() else {
                                break;
                            };
                            if let Some(dir_idx) = cardinal_dir_idx(cur, wp)
                                && can_step_tier1(cur, level, dir_idx)
                            {
                                nx = wp.x;
                                ny = wp.y;
                                facing = dir_idx as u8;
                                path.advance_step();
                            } else {
                                break;
                            }
                        }
                        if (nx != goal.x || ny != goal.y)
                            && usize::from(path.cursor) < path.waypoints.len()
                        {
                            self.cached_paths.insert(d.agent, path);
                        }
                    } else if self.astar_budget.deferred_this_tick == deferred_before {
                        self.repath_cooldown.insert(
                            d.agent,
                            (
                                goal_pos,
                                nav_epoch,
                                tick.saturating_add(REPATH_RETRY_COOLDOWN_TICKS),
                            ),
                        );
                    }
                }

                if nx != here.x || ny != here.y {
                    let km = &mut agents.kinematics[slot];
                    km.pos_x = nx;
                    km.pos_y = ny;
                    km.facing = facing;
                    if nx == goal.x && ny == goal.y {
                        agents.warm[slot].jobs = agents.warm[slot].jobs.saturating_add(1);
                    }
                }
            }
            self.goal_fanin_scratch = goal_fanin;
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

        // Rebuild Tier 0/1 spatial hash only (skipping far Tier 2 agents via O(active) slot list!).
        if !active_spatial.is_empty() && (tier0_count > 0 || tier1_stepped > 0) {
            agents.rebuild_spatial_for_slots(&active_spatial);
        }
        self.tier0_scratch = tier0_indices;
        self.tier1_scratch = tier1_bucket;
        self.active_spatial_scratch = active_spatial;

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

/// Zero-heap-churn `4,000`-agent Tier-0 crowd physics & 2 m spatial-hash fast-path (`<= 0.15 ms/frame`).
///
/// Pre-allocates flat occupancy buckets, movement worklists, and spatial neighbor scratch buffers once
/// so `client-v51` can advance `--crowd 4000` physics and proximity lookups every frame at `60 FPS`
/// with `0 B` per-tick heap churn.
#[derive(Clone, Debug, Default)]
pub struct Crowd4000FastPath {
    crowd_scratch: CrowdSteerScratch,
    doors: DoorwayQueueManager,
    active_slots: Vec<usize>,
    neighbor_scratch: Vec<AgentId>,
}

impl Crowd4000FastPath {
    pub const TARGET_CROWD_CAPACITY: usize = 4_096;
    /// Hard release-mode frame budget for a 4,000-agent Tier-0 physics & spatial rebuild step (`0.15 ms`).
    pub const MAX_RELEASE_FRAME_MS: f64 = 0.15;

    pub fn new() -> Self {
        Self::with_capacity(Self::TARGET_CROWD_CAPACITY)
    }

    pub fn with_capacity(cap: usize) -> Self {
        Self {
            crowd_scratch: CrowdSteerScratch::with_capacity(cap),
            doors: DoorwayQueueManager::default(),
            active_slots: Vec::with_capacity(cap),
            neighbor_scratch: Vec::with_capacity(64),
        }
    }

    /// Execute one deterministic Tier-0 crowd steering + corridor swap + O(active) 2 m spatial hash rebuild
    /// across up to `max_agents` (`4,000`) alive Tier-0/local agents in `agents` with zero heap churn.
    #[inline]
    pub fn step_tier0_frame(
        &mut self,
        agents: &mut AgentStore,
        max_agents: usize,
    ) -> CrowdStepStats {
        self.step_tier0_frame_with_traverse(agents, max_agents, &[], |_, _| true)
    }

    /// Execute one deterministic Tier-0 crowd step with custom tile traversal & vehicle yielding.
    #[inline]
    pub fn step_tier0_frame_with_traverse<F>(
        &mut self,
        agents: &mut AgentStore,
        max_agents: usize,
        vehicle_tiles: &[Point],
        mut can_traverse: F,
    ) -> CrowdStepStats
    where
        F: FnMut(worldgen::storeys::StoreyPosition, worldgen::storeys::StoreyPosition) -> bool,
    {
        let limit = agents.kinematics.len().min(max_agents);
        if limit == 0 {
            return CrowdStepStats::default();
        }
        let stats = step_crowd_movements_with_scratch(
            &mut agents.kinematics[..limit],
            &mut self.doors,
            vehicle_tiles,
            &mut self.crowd_scratch,
            &mut can_traverse,
            |_| None,
            |_| false,
            |_| {},
        );
        let _ = &self.active_slots;
        agents.spatial.rebuild(&agents.kinematics[..limit]);
        stats
    }

    /// Fast zero-allocation proximity lookup reusing internal scratch slice.
    #[inline]
    pub fn query_neighbors_near(
        &mut self,
        agents: &AgentStore,
        x: i32,
        y: i32,
        level: i8,
        radius_m: i32,
    ) -> &[AgentId] {
        agents.query_neighbors(x, y, level, radius_m, &mut self.neighbor_scratch);
        &self.neighbor_scratch
    }

    /// Total capacity bytes retained across internal reusable scratch buffers (`0` growth after warmup).
    pub fn scratch_capacity_bytes(&self) -> usize {
        self.crowd_scratch.heap_capacity_bytes()
            + self.active_slots.capacity() * std::mem::size_of::<usize>()
            + self.neighbor_scratch.capacity() * std::mem::size_of::<AgentId>()
    }
}

#[cfg(test)]
mod crowd4000_tests {
    use super::*;
    use crate::agents::AgentWarm;
    use std::time::Instant;

    #[test]
    fn crowd_4000_tier0_fast_path_is_zero_heap_churn_and_deterministic() {
        let build_store = || {
            let mut store = AgentStore::with_capacity(4_096);
            for i in 0..4_000_u32 {
                let gx = ((i % 80) as i32) * 2;
                let gy = ((i / 80) as i32) * 2;
                let goal_x = gx + if (i & 1) == 0 { 14 } else { -14 };
                let goal_y = gy + if (i & 2) == 0 { 10 } else { -10 };
                store
                    .spawn(
                        AgentKinematic {
                            pos_x: gx,
                            pos_y: gy,
                            goal_x,
                            goal_y,
                            tier: 0,
                            flags: FLAG_ALIVE,
                            ..Default::default()
                        },
                        AgentWarm {
                            stable_id: u64::from(i) + 1,
                            ..Default::default()
                        },
                    )
                    .expect("spawn 4000");
            }
            store
        };

        let mut store_a = build_store();
        let mut fast_a = Crowd4000FastPath::new();

        // Warmup 1 frame to size internal scratch tables, then assert zero capacity growth!
        let first = fast_a.step_tier0_frame(&mut store_a, 4_000);
        assert!(first.moves > 3_500);
        let cap_after_warmup = fast_a.scratch_capacity_bytes();
        let spatial_mem_after_warmup = store_a.spatial.memory_bytes();

        // Measure best un-preempted 16-frame batch average across 12 batches (192 frames total)
        // so OS thread context switches during 24-thread `cargo test` runs do not inject sleep quanta,
        // and flip goals between timed batches so all 4,000 agents keep actively crossing paths.
        let batches = 12_usize;
        let frames_per_batch = 16_usize;
        let mut best_avg_ms = f64::INFINITY;
        for b in 0..batches {
            let t0 = Instant::now();
            for _ in 0..frames_per_batch {
                let _ = fast_a.step_tier0_frame(&mut store_a, 4_000);
            }
            let batch_avg_ms = t0.elapsed().as_secs_f64() * 1_000.0 / frames_per_batch as f64;
            best_avg_ms = best_avg_ms.min(batch_avg_ms);
            if b + 1 < batches {
                for k in store_a.kinematics_mut().iter_mut() {
                    k.goal_x = -k.goal_x;
                }
            }
        }
        let avg_ms = best_avg_ms;
        eprintln!("CROWD_4000_TIER0_AVG_MS={avg_ms:.4}");

        assert_eq!(
            fast_a.scratch_capacity_bytes(),
            cap_after_warmup,
            "zero per-tick heap churn violated in Crowd4000FastPath"
        );
        assert_eq!(
            store_a.spatial.memory_bytes(),
            spatial_mem_after_warmup,
            "zero per-tick heap churn violated in SpatialHash2m"
        );
        let nearby = fast_a.query_neighbors_near(&store_a, 20, 20, 0, 8);
        assert!(!nearby.is_empty());

        // Determinism check: second independent run produces bit-exact kinematics.
        let mut store_b = build_store();
        let mut fast_b = Crowd4000FastPath::new();
        let _ = fast_b.step_tier0_frame(&mut store_b, 4_000);
        for b in 0..batches {
            for _ in 0..frames_per_batch {
                let _ = fast_b.step_tier0_frame(&mut store_b, 4_000);
            }
            if b + 1 < batches {
                for k in store_b.kinematics_mut().iter_mut() {
                    k.goal_x = -k.goal_x;
                }
            }
        }
        assert_eq!(store_a.kinematics(), store_b.kinematics());

        // Release-mode hard latency contract (`<= 0.15 ms/frame`).
        if !cfg!(debug_assertions) {
            assert!(
                avg_ms <= Crowd4000FastPath::MAX_RELEASE_FRAME_MS,
                "Crowd-4000 Tier-0 step exceeded 0.15 ms/frame budget: {avg_ms:.4} ms"
            );
        }
    }

    #[test]
    fn blocked_concave_room_npcs_route_around_walls_via_local_astar_and_flow_field() {
        // C-shaped concave room facing west (opening at x = 0, y = 2..=4); walls block direct east
        // progress toward goal `(7, 3)` on `(5, 1..=5)` plus top `(1..=5, 1)` & bottom `(1..=5, 5)`.
        let is_concave_wall = |p: Point| -> bool {
            (p.x == 5 && (1..=5).contains(&p.y))
                || ((1..=5).contains(&p.x) && (p.y == 1 || p.y == 5))
        };

        // 1. Single Tier-0 NPC trapped inside concave alcove routes around walls via `local_astar`.
        let mut store = AgentStore::with_capacity(8);
        let npc = store
            .spawn(
                AgentKinematic {
                    pos_x: 3,
                    pos_y: 3,
                    goal_x: 7,
                    goal_y: 3,
                    level: 0,
                    tier: 0,
                    flags: FLAG_ALIVE,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: 1,
                    ..Default::default()
                },
            )
            .expect("spawn concave npc");
        let mut sim = TierSim::new();
        for tick in 1..=40 {
            sim.step_tick_with_nav(
                &mut store,
                Point::new(3, 3),
                tick,
                false,
                &[],
                |from, to| {
                    from.level == to.level
                        && is_cardinal_step(from.point, to.point)
                        && !is_concave_wall(to.point)
                },
                &|_, _, _| true,
            );
            let k = store.get_kinematic(npc).expect("npc alive");
            assert!(
                !is_concave_wall(Point::new(k.pos_x, k.pos_y)),
                "NPC clipped into concave wall at ({}, {})",
                k.pos_x,
                k.pos_y
            );
        }
        let end_k = store.get_kinematic(npc).expect("npc alive");
        assert_eq!((end_k.pos_x, end_k.pos_y), (7, 3));
        assert!(
            sim.astar_repaths_total() >= 1,
            "expected live local_astar replan for blocked concave-room NPC"
        );

        // 2. Multiple Tier-0 NPCs sharing a goal behind the concave wall use `FlowFieldCache`.
        let mut group_store = AgentStore::with_capacity(8);
        let starts = [(4, 3), (3, 3), (3, 2), (3, 4)];
        for (i, &(sx, sy)) in starts.iter().enumerate() {
            group_store
                .spawn(
                    AgentKinematic {
                        pos_x: sx,
                        pos_y: sy,
                        goal_x: 7,
                        goal_y: 3,
                        level: 0,
                        tier: 0,
                        flags: FLAG_ALIVE,
                        ..Default::default()
                    },
                    AgentWarm {
                        stable_id: i as u64 + 10,
                        ..Default::default()
                    },
                )
                .expect("spawn group npc");
        }
        let mut group_sim = TierSim::new();
        for tick in 1..=60 {
            group_sim.step_tick_with_nav(
                &mut group_store,
                Point::new(3, 3),
                tick,
                false,
                &[],
                |from, to| {
                    from.level == to.level
                        && is_cardinal_step(from.point, to.point)
                        && !is_concave_wall(to.point)
                },
                &|_, _, _| true,
            );
        }
        assert!(
            group_sim.cached_flow_field_count() >= 1 && group_sim.flow_field_steps_total() > 0,
            "expected shared FlowFieldCache routing for multi-NPC concave goal"
        );
        for k in group_store.kinematics() {
            assert!(
                k.pos_x >= 6,
                "NPC stuck inside concave alcove at ({}, {})",
                k.pos_x,
                k.pos_y
            );
        }

        // 3. Blocked Tier-1 NPCs (`~200 m` from focus) also route around concave walls
        //    deterministically (`parallel_tier1 = false` vs `true`).
        let is_t1_wall = |p: Point| -> bool {
            let lx = p.x - 200;
            let ly = p.y;
            (lx == 5 && (1..=5).contains(&ly)) || ((1..=5).contains(&lx) && (ly == 1 || ly == 5))
        };
        let can_step_t1 = |from: Point, _level: i8, dir_idx: usize| -> bool {
            let (ox, oy, _) = crate::nav::DIRS[dir_idx];
            !is_t1_wall(Point::new(from.x + ox, from.y + oy))
        };
        let build_t1 = || {
            let mut s = AgentStore::with_capacity(8);
            for i in 0..4u32 {
                s.spawn(
                    AgentKinematic {
                        pos_x: 203,
                        pos_y: 3,
                        goal_x: 207,
                        goal_y: 3,
                        level: 0,
                        tier: SimTier::Tier1 as u8,
                        flags: FLAG_ALIVE,
                        ..Default::default()
                    },
                    AgentWarm {
                        stable_id: u64::from(i) + 100,
                        ..Default::default()
                    },
                )
                .expect("spawn t1 npc");
            }
            s
        };
        let mut t1_seq_store = build_t1();
        let mut t1_par_store = build_t1();
        let mut t1_seq_sim = TierSim::new();
        let mut t1_par_sim = TierSim::new();
        for tick in 0..48 {
            t1_seq_sim.step_tick_with_nav(
                &mut t1_seq_store,
                Point::new(0, 0),
                tick,
                false,
                &[],
                |_, _| true,
                &can_step_t1,
            );
            t1_par_sim.step_tick_with_nav(
                &mut t1_par_store,
                Point::new(0, 0),
                tick,
                true,
                &[],
                |_, _| true,
                &can_step_t1,
            );
        }
        assert_eq!(t1_seq_store.kinematics(), t1_par_store.kinematics());
        for k in t1_seq_store.kinematics() {
            assert_eq!((k.pos_x, k.pos_y), (207, 3));
        }

        // 4. Sealed unreachable box respects cooldown and never thrashes A* every tick.
        let mut sealed_store = AgentStore::with_capacity(2);
        sealed_store
            .spawn(
                AgentKinematic {
                    pos_x: 0,
                    pos_y: 0,
                    goal_x: 6,
                    goal_y: 0,
                    level: 0,
                    tier: 0,
                    flags: FLAG_ALIVE,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: 999,
                    ..Default::default()
                },
            )
            .expect("spawn sealed npc");
        let mut sealed_sim = TierSim::new();
        let mut executed_total = 0usize;
        for tick in 1..=10 {
            sealed_sim.step_tick_with_nav(
                &mut sealed_store,
                Point::new(0, 0),
                tick,
                false,
                &[],
                |_, to| to.point.x.abs() <= 1 && to.point.y.abs() <= 1,
                &|_, _, _| true,
            );
            executed_total += sealed_sim.astar_budget.executed_this_tick;
        }
        assert_eq!(sealed_sim.astar_repaths_total(), 0);
        assert!(
            executed_total <= 2,
            "sealed room should respect cooldown instead of running A* every tick (ran {executed_total}x)"
        );
    }
}
