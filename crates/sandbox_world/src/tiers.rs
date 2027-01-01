//! 3-Tier Simulation LOD with hysteresis rings, deterministic `rayon` Tier 1
//! staggered stepping, and O(1) hashed timing wheel (`SimEventWheel`) Tier 2
//! analytical catch-up with exact `ItemKind` conservation.

#![warn(clippy::unwrap_used)]

mod walking;
pub(crate) use walking::RouteMinute;

use crate::agents::{
    AgentId, AgentKinematic, AgentStore, FLAG_ALIVE, FLAG_IN_TRANSIT, FLAG_SEATED, FLAG_SLEEPING,
};
use crate::nav::crowd_steer::{DoorState, RouteEdge, step_resident_movements};
use crate::nav::{
    AStarBudget, BoundedLru, CachedPath, ChunkClearanceCache, CrowdSteerScratch, CrowdStepStats,
    DoorwayQueueManager, DynamicVehicleVo, FUNNEL_MIN_CLEARANCE_M, FlowFieldCache, HpaGraph,
    ORCA_PED_RADIUS_M, OrcaAgentInput, OrcaAvoidanceStep, PortalStep, ROADWAY_PENALTY_STEP_COST,
    SIDEWALK_BASE_STEP_COST, SmoothPath2D, TravelMode, UnifiedPathRouter, kinematic_world_pos_2d,
    step_crowd_movements_with_scratch, step_orca_avoidance, write_kinematic_world_pos_vel,
};
use crate::needs::NeedDeltas;
use crate::needs_simd::NeedsSoaBatch;
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::cmp::Reverse;
use worldgen::ChunkCoord;
use worldgen::Point;
use worldgen::regional::RegionalWorld;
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
pub const LOCAL_ASTAR_MAX_EXPANSIONS: usize = 1_024;
pub const LOCAL_ASTAR_PARTIAL_EXPANSIONS: usize = 512;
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

/// Number of hashed timing-wheel buckets (power of two for bitmask indexing).
pub const WHEEL_SLOTS: usize = 4_096;
/// Bitmask for `ev.tick as usize & WHEEL_MASK`.
pub const WHEEL_MASK: usize = WHEEL_SLOTS - 1;
const WHEEL_WORDS: usize = WHEEL_SLOTS / 64;

/// Deterministic O(1) 4,096-slot Hashed Timing Wheel for Tier-2 discrete events.
///
/// Drop-in API and `serde` replacement for `BinaryHeap<Reverse<SimEvent>>`:
/// - `push`: O(1) bucket append with 512-byte occupancy bitset update
/// - `drain_due_sorted`: O(1) per-tick drain returning due events strictly sorted by
///   `(ev.tick, ev.seq, ev.agent, ev.kind)` (100% bit-identical to `BinaryHeap`)
/// - Long-horizon events (`>= 4,096` ticks ahead) stay in their masked slot and are filtered
///   by full `ev.tick` on drain, preserving exact ordering across arbitrary epochs.
#[derive(Clone, Debug)]
pub struct SimEventWheel {
    slots: Vec<Vec<SimEvent>>,
    occupied: [u64; WHEEL_WORDS],
    len: usize,
    /// Guaranteed lower bound on `ev.tick` for every event currently in the wheel (`u64::MAX` when empty).
    min_tick_lb: u64,
}

impl Default for SimEventWheel {
    fn default() -> Self {
        Self::new()
    }
}

impl SimEventWheel {
    #[inline]
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            occupied: [0u64; WHEEL_WORDS],
            len: 0,
            min_tick_lb: u64::MAX,
        }
    }

    #[inline]
    fn ensure_slots(&mut self) {
        if self.slots.is_empty() {
            self.slots = vec![Vec::new(); WHEEL_SLOTS];
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Push a wrapped event in O(1) time.
    #[inline]
    pub fn push(&mut self, Reverse(ev): Reverse<SimEvent>) {
        self.ensure_slots();
        let slot = (ev.tick as usize) & WHEEL_MASK;
        self.slots[slot].push(ev);
        self.occupied[slot >> 6] |= 1u64 << (slot & 63);
        if self.len == 0 || ev.tick < self.min_tick_lb {
            self.min_tick_lb = ev.tick;
        }
        self.len += 1;
    }

    fn find_min_slot_and_tick(&self) -> Option<(usize, u64)> {
        if self.len == 0 || self.slots.is_empty() {
            return None;
        }
        let base = self.min_tick_lb;
        let base_slot = (base as usize) & WHEEL_MASK;
        let base_word = base_slot >> 6;
        let base_bit = base_slot & 63;

        let mut best: Option<(usize, u64)> = None;

        for step in 0..=WHEEL_WORDS {
            let (w, mut mask) = if step == 0 {
                (base_word, self.occupied[base_word] & (!0u64 << base_bit))
            } else if step < WHEEL_WORDS {
                let w = (base_word + step) & (WHEEL_WORDS - 1);
                (w, self.occupied[w])
            } else {
                if base_bit == 0 {
                    break;
                }
                (
                    base_word,
                    self.occupied[base_word] & ((1u64 << base_bit) - 1),
                )
            };

            while mask != 0 {
                let bit = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let slot = (w << 6) | bit;
                let d = slot.wrapping_sub(base_slot) & WHEEL_MASK;
                let target_tick = base.checked_add(d as u64);

                let mut slot_min = u64::MAX;
                for ev in &self.slots[slot] {
                    if ev.tick < slot_min {
                        slot_min = ev.tick;
                    }
                }
                if Some(slot_min) == target_tick {
                    return Some((slot, slot_min));
                }
                if best.is_none_or(|(_, bt)| slot_min < bt) {
                    best = Some((slot, slot_min));
                }
            }
        }
        best
    }

    /// Peek at the globally smallest `(tick, seq, agent, kind)` event without removing it.
    #[inline]
    pub fn peek(&self) -> Option<Reverse<SimEvent>> {
        let (slot, _) = self.find_min_slot_and_tick()?;
        self.slots[slot].iter().copied().min().map(Reverse)
    }

    /// Pop the globally smallest `(tick, seq, agent, kind)` event identically to
    /// `BinaryHeap<Reverse<SimEvent>>`.
    #[inline]
    pub fn pop(&mut self) -> Option<Reverse<SimEvent>> {
        let (slot, min_tick) = self.find_min_slot_and_tick()?;
        let bucket = &mut self.slots[slot];
        let mut best_idx = 0usize;
        let mut best_ev = bucket[0];
        for (i, &ev) in bucket.iter().enumerate().skip(1) {
            if ev < best_ev {
                best_ev = ev;
                best_idx = i;
            }
        }
        bucket.swap_remove(best_idx);
        self.len -= 1;
        if bucket.is_empty() {
            self.occupied[slot >> 6] &= !(1u64 << (slot & 63));
        }
        self.min_tick_lb = if self.len == 0 { u64::MAX } else { min_tick };
        Some(Reverse(best_ev))
    }

    #[inline]
    fn drain_slot_due(&mut self, slot: usize, current_tick: u64, out: &mut Vec<SimEvent>) {
        let bucket = &mut self.slots[slot];
        let mut i = 0usize;
        let mut removed = 0usize;
        while i < bucket.len() {
            if bucket[i].tick <= current_tick {
                out.push(bucket.swap_remove(i));
                removed += 1;
            } else {
                i += 1;
            }
        }
        self.len -= removed;
        if bucket.is_empty() {
            self.occupied[slot >> 6] &= !(1u64 << (slot & 63));
        }
    }

    fn drain_slot_range(
        &mut self,
        lo: usize,
        hi: usize,
        current_tick: u64,
        out: &mut Vec<SimEvent>,
    ) {
        let first_word = lo >> 6;
        let last_word = hi >> 6;
        for w in first_word..=last_word {
            let mut mask = self.occupied[w];
            if mask == 0 {
                continue;
            }
            if w == first_word {
                mask &= !0u64 << (lo & 63);
            }
            if w == last_word {
                let hi_bit = hi & 63;
                mask &= if hi_bit == 63 {
                    !0u64
                } else {
                    (1u64 << (hi_bit + 1)) - 1
                };
            }
            while mask != 0 {
                let bit = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let slot = (w << 6) | bit;
                self.drain_slot_due(slot, current_tick, out);
            }
        }
    }

    /// Fast O(1) per-tick drain popping ONLY events with `ev.tick <= current_tick` into `out`,
    /// sorted strictly by `(ev.tick, ev.seq, ev.agent, ev.kind)` so firing order is 100%
    /// bit-identical to `BinaryHeap<Reverse<SimEvent>>`.
    #[inline]
    pub fn drain_due_sorted(&mut self, current_tick: u64, out: &mut Vec<SimEvent>) {
        out.clear();
        if self.len == 0 || current_tick < self.min_tick_lb || self.slots.is_empty() {
            return;
        }
        let span = current_tick - self.min_tick_lb;
        if span == 0 {
            let slot = (current_tick as usize) & WHEEL_MASK;
            if (self.occupied[slot >> 6] & (1u64 << (slot & 63))) != 0 {
                self.drain_slot_due(slot, current_tick, out);
            }
        } else if span < WHEEL_SLOTS as u64 {
            let start_slot = (self.min_tick_lb as usize) & WHEEL_MASK;
            let end_unwrapped = start_slot + span as usize;
            if end_unwrapped < WHEEL_SLOTS {
                self.drain_slot_range(start_slot, end_unwrapped, current_tick, out);
            } else {
                self.drain_slot_range(start_slot, WHEEL_MASK, current_tick, out);
                self.drain_slot_range(0, end_unwrapped & WHEEL_MASK, current_tick, out);
            }
        } else {
            self.drain_slot_range(0, WHEEL_MASK, current_tick, out);
        }

        if self.len == 0 {
            self.min_tick_lb = u64::MAX;
        } else {
            self.min_tick_lb = current_tick.saturating_add(1);
        }
        if out.len() > 1 {
            out.sort_unstable();
        }
    }

    /// Iterate over all scheduled events wrapped in `Reverse<SimEvent>` (drop-in compatible with
    /// `BinaryHeap<Reverse<SimEvent>>::iter`).
    pub fn iter(&self) -> impl Iterator<Item = Reverse<SimEvent>> + '_ {
        self.slots
            .iter()
            .flat_map(|bucket| bucket.iter().copied().map(Reverse))
    }
}

impl FromIterator<Reverse<SimEvent>> for SimEventWheel {
    fn from_iter<T: IntoIterator<Item = Reverse<SimEvent>>>(iter: T) -> Self {
        let mut wheel = Self::new();
        for ev in iter {
            wheel.push(ev);
        }
        wheel
    }
}

impl Serialize for SimEventWheel {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut events: Vec<SimEvent> = self.iter().map(|r| r.0).collect();
        events.sort_unstable();
        let wrapped: Vec<Reverse<SimEvent>> = events.into_iter().map(Reverse).collect();
        wrapped.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SimEventWheel {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wrapped = Vec::<Reverse<SimEvent>>::deserialize(deserializer)?;
        Ok(wrapped.into_iter().collect())
    }
}

/// Deterministic delta emitted by Tier 1 parallel graph evaluation and sorted by
/// `(ChunkCoord, Point, AgentId)` before sequential application.
/// Planning can include an interaction. Parallel workers return the action
/// to the serial commit phase and never move through a closed door.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StepPlan {
    pub cost: u32,
    pub closed_door: Option<StoreyPosition>,
}

impl StepPlan {
    pub fn walk(cost: u32) -> Self {
        Self {
            cost,
            closed_door: None,
        }
    }

    pub fn open(at: StoreyPosition, base_cost: u32) -> Self {
        Self {
            cost: base_cost + 1,
            closed_door: Some(at),
        }
    }
}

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
    pending_door: Option<StoreyPosition>,
    blocked: bool,
}

fn default_cached_paths() -> BoundedLru<AgentId, CachedPath> {
    BoundedLru::new(CACHED_PATH_LRU_CAP)
}

fn default_smooth_paths() -> BoundedLru<AgentId, SmoothPath2D> {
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

/// Use the same local planner for both detailed simulation tiers.
/// An object (a counter, a parked car, a wall) can be a valid destination
/// without being a place to stand. Check incoming directed edges before
/// committing a search to an impossible final step.
fn plan_resident_leg(
    router: &mut UnifiedPathRouter,
    budget: &mut AStarBudget,
    here: Point,
    target: Point,
    mut step: impl FnMut(Point, Point) -> Option<u32>,
) -> Option<smallvec::SmallVec<[Point; 16]>> {
    let distance = here
        .x
        .abs_diff(target.x)
        .saturating_add(here.y.abs_diff(target.y));
    let local = distance <= LOCAL_ASTAR_DIRECT_RANGE;
    let approach = local
        && !crate::nav::grid::DIRS.iter().any(|&(dx, dy, _)| {
            let prev = Point::new(target.x.saturating_add(dx), target.y.saturating_add(dy));
            prev.in_bounds() && step(prev, target).is_some()
        });
    if approach && distance <= 1 {
        return None;
    }
    // One search covers both exact and partial routes. A short obstruction
    // gets an initial neighborhood search. Long legs use the full budget.
    let expansions = if local {
        ((distance as usize + 8).pow(2)).min(LOCAL_ASTAR_MAX_EXPANSIONS)
    } else {
        LOCAL_ASTAR_PARTIAL_EXPANSIONS
    };
    router.plan_weighted_tiles_toward(
        here,
        target,
        approach,
        None,
        expansions,
        SIDEWALK_BASE_STEP_COST,
        Some(budget),
        step,
    )
}

#[inline]
fn direct_greedy_blocked_or_penalized_tier0<F>(
    here: Point,
    goal: Point,
    level: i8,
    step_cost: &mut F,
) -> (bool, bool)
where
    F: FnMut(StoreyPosition, StoreyPosition) -> Option<u32>,
{
    let dx = goal.x - here.x;
    let dy = goal.y - here.y;
    if dx == 0 && dy == 0 {
        return (false, false);
    }
    let cur = StoreyPosition { point: here, level };
    let mut any_open = false;
    let mut any_low_cost = false;
    if dx != 0 {
        let next = Point::new(here.x + dx.signum(), here.y);
        if next.in_bounds()
            && let Some(c) = step_cost(cur, StoreyPosition { point: next, level })
        {
            any_open = true;
            if c < ROADWAY_PENALTY_STEP_COST {
                any_low_cost = true;
            }
        }
    }
    if dy != 0 {
        let next = Point::new(here.x, here.y + dy.signum());
        if next.in_bounds()
            && let Some(c) = step_cost(cur, StoreyPosition { point: next, level })
        {
            any_open = true;
            if c < ROADWAY_PENALTY_STEP_COST {
                any_low_cost = true;
            }
        }
    }
    (!any_open, any_open && !any_low_cost)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TierSim {
    pub heap: SimEventWheel,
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
    #[serde(skip)]
    pub clearance: ChunkClearanceCache,
    #[serde(skip)]
    pub router: UnifiedPathRouter,
    #[serde(skip)]
    pub orca: OrcaAvoidanceStep,
    #[serde(skip, default = "default_cached_paths")]
    cached_paths: BoundedLru<AgentId, CachedPath>,
    #[serde(skip, default = "default_smooth_paths")]
    smooth_paths: BoundedLru<AgentId, SmoothPath2D>,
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
    /// All residents with a reserved edge join one occupancy pass,
    /// including both ends of a flight and both sides of a tier boundary.
    #[serde(skip)]
    route_edges: FxHashMap<AgentId, RouteEdge>,
    #[serde(skip)]
    continuations: FxHashMap<AgentId, walking::Continuation>,
    #[serde(skip)]
    walking_scratch: Vec<(usize, AgentId)>,
    #[serde(skip)]
    pub(crate) controlled_actor: Option<AgentId>,
    #[serde(skip)]
    saved_goals_scratch: Vec<(usize, i32, i32)>,
    #[serde(skip)]
    tier0_orig_pos_scratch: Vec<(usize, Point, i8)>,
    #[serde(skip)]
    tier0_discrete_new_scratch: Vec<Point>,
    #[serde(skip)]
    tier0_prev_cont_scratch: Vec<(usize, [f32; 2])>,
    #[serde(skip)]
    orca_inputs_scratch: Vec<OrcaAgentInput>,
    #[serde(skip)]
    hpa_steps_scratch: Vec<PortalStep>,
    #[serde(skip)]
    guided_slots_scratch: Vec<(usize, AgentId, Point, bool)>,
    #[serde(skip)]
    tier2_due_scratch: Vec<SimEvent>,
    /// When `true`, `RoutineWorldState::step_circadian_routines` is the single authority for
    /// physiological needs across Tier 0, Tier 1, and Tier 2 so `TierSim` never double-charges them.
    #[serde(skip)]
    routines_manage_needs: bool,
}

impl Default for TierSim {
    fn default() -> Self {
        Self {
            heap: SimEventWheel::new(),
            tier2_since: FxHashMap::default(),
            next_seq: 0,
            doors: DoorwayQueueManager::default(),
            flow_fields: FlowFieldCache::new(),
            hpa_graph: None,
            astar_budget: AStarBudget::default(),
            clearance: ChunkClearanceCache::new(),
            router: UnifiedPathRouter::new(),
            orca: OrcaAvoidanceStep::new(),
            cached_paths: default_cached_paths(),
            smooth_paths: default_smooth_paths(),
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
            route_edges: FxHashMap::default(),
            continuations: FxHashMap::default(),
            walking_scratch: Vec::new(),
            controlled_actor: None,
            saved_goals_scratch: Vec::new(),
            tier0_orig_pos_scratch: Vec::new(),
            tier0_discrete_new_scratch: Vec::new(),
            tier0_prev_cont_scratch: Vec::new(),
            orca_inputs_scratch: Vec::new(),
            hpa_steps_scratch: Vec::new(),
            guided_slots_scratch: Vec::new(),
            tier2_due_scratch: Vec::new(),
            routines_manage_needs: false,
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
        let ep = epoch.max(1);
        self.nav_epoch = ep;
        self.clearance.set_epoch(ep);
    }

    pub fn smooth_path_for_agent(&self, agent: AgentId) -> Option<&SmoothPath2D> {
        self.smooth_paths.peek(&agent)
    }

    pub fn set_routines_manage_needs(&mut self, managed: bool) {
        self.routines_manage_needs = managed;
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

    /// Drop cached path & repath cooldown for `agent` when rerouting around a blockage.
    pub fn invalidate_agent_path(&mut self, agent: AgentId) {
        self.cached_paths.take(&agent);
        self.smooth_paths.take(&agent);
        self.repath_cooldown.take(&agent);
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

    pub(crate) fn reserve_route_edge(
        &mut self,
        agents: &mut AgentStore,
        id: AgentId,
        next: StoreyPosition,
        may_pass_idle: bool,
        tick: u64,
    ) {
        self.continuations.remove(&id);
        self.schedule_agent_goal(agents, id, next, tick, 1);
        if let Some(k) = agents.get_kinematic(id) {
            let from = StoreyPosition {
                point: Point::new(k.pos_x, k.pos_y),
                level: k.level,
            };
            self.route_edges.insert(
                id,
                RouteEdge {
                    from,
                    to: next,
                    may_pass_idle,
                },
            );
        }
    }

    /// An actor using a service owns its working position for this tick.
    /// Treat the stay as an edge so another path cannot swap the reader,
    /// clerk or patient away from the device they are using.
    pub(crate) fn hold_position(&mut self, id: AgentId, at: StoreyPosition) {
        self.continuations.remove(&id);
        self.route_edges.insert(
            id,
            RouteEdge {
                from: at,
                to: at,
                may_pass_idle: false,
            },
        );
    }

    pub(crate) fn cancel_reservation(&mut self, id: AgentId) {
        self.route_edges.remove(&id);
        self.continuations.remove(&id);
    }

    /// An accelerated walk can cross a flight after its first edge
    /// and walk away from the landing in the same update. Each prefix
    /// is monotone until it reaches grade or the destination level.
    pub(crate) fn stair_reservations(&self) -> impl Iterator<Item = (AgentId, i8)> + '_ {
        self.route_edges.iter().filter_map(|(&id, edge)| {
            let end = self
                .continuations
                .get(&id)
                .and_then(|run| run.following.last())
                .map_or(edge.to, |step| step.to);
            (edge.from.level != end.level).then_some((id, edge.from.level))
        })
    }

    /// Assign a new walkable destination `dest` to `id`, invalidating stale cached paths and
    /// scheduling a Tier-2 `ArriveWaypoint` event when the agent is currently in `Tier2`.
    pub fn schedule_agent_goal(
        &mut self,
        agents: &mut AgentStore,
        id: AgentId,
        dest: StoreyPosition,
        now_tick: u64,
        travel_ticks: u64,
    ) {
        let Some(k) = agents.get_kinematic_mut(id) else {
            return;
        };
        let changed = k.goal_x != dest.point.x || k.goal_y != dest.point.y || k.level != dest.level;
        k.goal_x = dest.point.x;
        k.goal_y = dest.point.y;
        if k.pos_x == dest.point.x && k.pos_y == dest.point.y && k.level == dest.level {
            k.flags &= !FLAG_IN_TRANSIT;
            self.cached_paths.take(&id);
            return;
        }
        k.flags |= FLAG_IN_TRANSIT;
        let tier = SimTier::from_u8(k.tier);
        if changed {
            k.blocked_ticks = 0;
            self.cached_paths.take(&id);
            if tier == SimTier::Tier2 && !self.routines_manage_needs {
                self.tier2_since.entry(id).or_insert(now_tick);
                self.schedule_event(
                    now_tick.saturating_add(travel_ticks.max(1)),
                    id,
                    SimEventKind::ArriveWaypoint {
                        dest_x: dest.point.x,
                        dest_y: dest.point.y,
                        level: dest.level,
                    },
                );
            }
        }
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
        // When circadian routines manage movement/needs, Tier-2 travel is stepped continuously
        // via bounded `compute_bounded_tier2_step` — never schedule an unbounded single-tick warp.
        if !self.routines_manage_needs
            && (k.flags & FLAG_SLEEPING) == 0
            && (k.pos_x != k.goal_x || k.pos_y != k.goal_y)
        {
            let dist = u64::from(k.pos_x.abs_diff(k.goal_x))
                .saturating_add(u64::from(k.pos_y.abs_diff(k.goal_y)));
            self.schedule_event(
                tick.saturating_add((dist / 2).clamp(1, 60)),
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
        self.schedule_event(
            tick.saturating_add(30),
            id,
            SimEventKind::PeriodicNeedsUpdate,
        );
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
        let sleeping = (agents.kinematics[idx].flags & FLAG_SLEEPING) != 0;
        if !self.routines_manage_needs {
            let mut needs = agents.needs_of(id);
            needs.advance_analytical(elapsed.min(30), sleeping);
            agents.set_needs(id, needs);

            // Analytical kinematic catch-up toward validated walkable goal (bounded so
            // promotion never causes an unbounded single-tick teleport).
            if !sleeping {
                let k = &mut agents.kinematics[idx];
                let dist = u64::from(k.pos_x.abs_diff(k.goal_x))
                    .saturating_add(u64::from(k.pos_y.abs_diff(k.goal_y)));
                let bounded_elapsed = elapsed.min(30);
                if dist > 0 && bounded_elapsed.saturating_mul(2) >= dist && dist <= 30 {
                    k.pos_x = k.goal_x;
                    k.pos_y = k.goal_y;
                    k.flags &= !FLAG_IN_TRANSIT;
                } else if dist > 0 {
                    let mut rem = bounded_elapsed;
                    let dx = k.goal_x - k.pos_x;
                    let step_x = i64::from(dx.abs()).min(rem as i64) as i32;
                    k.pos_x += dx.signum() * step_x;
                    rem = rem.saturating_sub(step_x as u64);

                    let dy = k.goal_y - k.pos_y;
                    let step_y = i64::from(dy.abs()).min(rem as i64) as i32;
                    k.pos_y += dy.signum() * step_y;
                    if k.pos_x == k.goal_x && k.pos_y == k.goal_y {
                        k.flags &= !FLAG_IN_TRANSIT;
                    }
                }
            }
        }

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
        self.step_tick_with_weighted_nav(
            agents,
            focus,
            tick,
            parallel_tier1,
            vehicle_tiles,
            |from, to| can_traverse(from, to).then_some(SIDEWALK_BASE_STEP_COST),
            &|from, level, dir| can_step_tier1(from, level, dir).then_some(SIDEWALK_BASE_STEP_COST),
        )
    }

    /// Execute one simulation tick with surface-weighted traversal costs (e.g. `Terrain::Road`
    /// cost penalty `ROADWAY_PENALTY_STEP_COST = 5` vs `Pavement` `SIDEWALK_BASE_STEP_COST = 2`
    /// so citizens prefer sidewalks over vehicle lanes).
    #[allow(clippy::too_many_arguments)]
    pub fn step_tick_with_weighted_nav<F, T1>(
        &mut self,
        agents: &mut AgentStore,
        focus: Point,
        tick: u64,
        parallel_tier1: bool,
        vehicle_tiles: &[Point],
        mut step_cost_t0: F,
        step_cost_tier1: &T1,
    ) -> TierTickSummary
    where
        F: FnMut(
            worldgen::storeys::StoreyPosition,
            worldgen::storeys::StoreyPosition,
        ) -> Option<u32>,
        T1: Fn(Point, i8, usize) -> Option<u32> + Sync,
    {
        self.step_tick_with_goal_weighted_nav(
            agents,
            focus,
            tick,
            parallel_tier1,
            vehicle_tiles,
            |from, to, _goal| step_cost_t0(from, to),
            &|from, level, dir, _goal| step_cost_tier1(from, level, dir),
        )
    }

    /// Goal-aware variant of [`Self::step_tick_with_weighted_nav`] that passes each agent's
    /// destination to traversal cost closures so outdoor passers-by never barge into non-target
    /// `NonGridBuilding` interiors while residents whose destination IS inside enter cleanly.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step_tick_with_goal_weighted_nav<F, T1>(
        &mut self,
        agents: &mut AgentStore,
        focus: Point,
        tick: u64,
        parallel_tier1: bool,
        vehicle_tiles: &[Point],
        step_cost_t0: F,
        step_cost_tier1: &T1,
    ) -> TierTickSummary
    where
        F: FnMut(
            worldgen::storeys::StoreyPosition,
            worldgen::storeys::StoreyPosition,
            worldgen::storeys::StoreyPosition,
        ) -> Option<u32>,
        T1: Fn(Point, i8, usize, Point) -> Option<u32> + Sync,
    {
        self.step_tick_with_doors_and_avoidance(
            agents,
            focus,
            tick,
            parallel_tier1,
            vehicle_tiles,
            &[],
            None,
            None,
            step_cost_t0,
            step_cost_tier1,
            |_| None,
            |_| false,
            |_| {},
        )
    }

    /// Full Wave 7 Tier 0/1/2 tick with wired doorway FIFO callbacks, Dial's weighted flow fields,
    /// zero-alloc `w = 1.5` weighted A* + DDA funnel smoothing, and continuous 2D ORCA/HRVO avoidance.
    #[allow(clippy::too_many_arguments)]
    pub fn step_tick_with_doors_and_avoidance<F, T1, D, O, C>(
        &mut self,
        agents: &mut AgentStore,
        focus: Point,
        tick: u64,
        parallel_tier1: bool,
        vehicle_tiles: &[Point],
        vehicle_vos: &[DynamicVehicleVo],
        region: Option<&RegionalWorld>,
        protagonist_manual_vel: Option<(AgentId, [f32; 2])>,
        mut step_cost_t0: F,
        step_cost_tier1: &T1,
        mut is_doorway: D,
        mut open_door: O,
        close_door: C,
    ) -> TierTickSummary
    where
        F: FnMut(
            worldgen::storeys::StoreyPosition,
            worldgen::storeys::StoreyPosition,
            worldgen::storeys::StoreyPosition,
        ) -> Option<u32>,
        T1: Fn(Point, i8, usize, Point) -> Option<u32> + Sync,
        D: FnMut(StoreyPosition) -> Option<bool>,
        O: FnMut(StoreyPosition) -> bool,
        C: FnMut(StoreyPosition),
    {
        self.step_with_access(
            agents,
            focus,
            tick,
            parallel_tier1,
            vehicle_tiles,
            vehicle_vos,
            region,
            protagonist_manual_vel,
            |_, from, to, goal| step_cost_t0(from, to, goal),
            &|_, from, level, dir, goal| {
                step_cost_tier1(from, level, dir, goal).map(StepPlan::walk)
            },
            |_, to| is_doorway(to).map(|open| DoorState { anchor: to, open }),
            |_, _, at| open_door(at),
            close_door,
        )
    }

    /// Actor-aware simulation entry point. The public callbacks above
    /// remain usable by standalone crowd simulations without households.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step_with_access<F, T1, D, O, C>(
        &mut self,
        agents: &mut AgentStore,
        focus: Point,
        tick: u64,
        parallel_tier1: bool,
        vehicle_tiles: &[Point],
        vehicle_vos: &[DynamicVehicleVo],
        region: Option<&RegionalWorld>,
        protagonist_manual_vel: Option<(AgentId, [f32; 2])>,
        mut step_cost_t0: F,
        step_cost_tier1: &T1,
        mut is_doorway: D,
        mut open_door: O,
        mut close_door: C,
    ) -> TierTickSummary
    where
        F: FnMut(
            AgentId,
            worldgen::storeys::StoreyPosition,
            worldgen::storeys::StoreyPosition,
            worldgen::storeys::StoreyPosition,
        ) -> Option<u32>,
        T1: Fn(AgentId, Point, i8, usize, Point) -> Option<StepPlan> + Sync,
        D: FnMut(StoreyPosition, StoreyPosition) -> Option<DoorState>,
        O: FnMut(AgentId, StoreyPosition, StoreyPosition) -> bool,
        C: FnMut(StoreyPosition),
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
        let mut routed_tier1 = 0;
        let mut has_remote_walkers = false;
        if self.routines_manage_needs {
            has_remote_walkers = self.route_edges.iter().any(|(&id, e)| {
                e.from != e.to && agents.get_kinematic(id).is_some_and(|k| k.tier == 2)
            });
        }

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
            let reserved = self
                .route_edges
                .get(&AgentId(idx as u32))
                .is_some_and(|e| e.from != e.to);
            let neighbor = self.routines_manage_needs
                && agents.kinematics[idx].flags & crate::agents::FLAG_HOUSEHOLD != 0;
            match new_tier {
                SimTier::Tier0 => {
                    tier0_count += 1;
                    tier0_indices.push(idx);
                    active_spatial.push(idx);
                }
                SimTier::Tier1 => {
                    tier1_count += 1;
                    active_spatial.push(idx);
                    if reserved || neighbor {
                        tier0_indices.push(idx);
                        routed_tier1 += usize::from(reserved);
                    } else if (idx as u32 & 7) == bucket {
                        tier1_bucket.push(idx);
                    }
                }
                SimTier::Tier2 => {
                    tier2_count += 1;
                    if reserved || (has_remote_walkers && neighbor) {
                        tier0_indices.push(idx);
                    }
                }
            }
        }

        // Tier 0: guided pathfinding (`FlowFieldCache` + `HpaGraph` + time-sliced `local_astar`)
        // for blocked NPCs, feeding local steering + swap-move + doorway queues.
        if !tier0_indices.is_empty() {
            let mut goal_fanin = std::mem::take(&mut self.goal_fanin_scratch);
            let mut saved_goals = std::mem::take(&mut self.saved_goals_scratch);
            let mut tier0_orig_pos = std::mem::take(&mut self.tier0_orig_pos_scratch);
            let mut tier0_discrete_new = std::mem::take(&mut self.tier0_discrete_new_scratch);
            let mut tier0_prev_cont = std::mem::take(&mut self.tier0_prev_cont_scratch);
            let mut orca_inputs = std::mem::take(&mut self.orca_inputs_scratch);
            let mut hpa_steps = std::mem::take(&mut self.hpa_steps_scratch);
            let mut guided_slots = std::mem::take(&mut self.guided_slots_scratch);
            goal_fanin.clear();
            saved_goals.clear();
            tier0_orig_pos.clear();
            tier0_discrete_new.clear();
            tier0_prev_cont.clear();
            orca_inputs.clear();
            hpa_steps.clear();
            guided_slots.clear();

            for &slot in &tier0_indices {
                let k = agents.kinematics[slot];
                if k.flags & (FLAG_SEATED | FLAG_SLEEPING) != 0
                    || (k.pos_x == k.goal_x && k.pos_y == k.goal_y)
                {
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
                if k.flags & (FLAG_SEATED | FLAG_SLEEPING) != 0
                    || (k.pos_x == k.goal_x && k.pos_y == k.goal_y)
                {
                    continue;
                }
                let id = AgentId(slot as u32);
                let here = Point::new(k.pos_x, k.pos_y);
                let goal = Point::new(k.goal_x, k.goal_y);
                let level = k.level;
                let cur_pos = StoreyPosition { point: here, level };
                let goal_pos = StoreyPosition { point: goal, level };

                if let Some(edge) = self.route_edges.get(&id) {
                    if edge.from.level == edge.to.level && k.tier == 0 {
                        if level == 0
                            && !vehicle_vos.is_empty()
                            && crate::nav::orca::wait_at_curb(
                                &k,
                                self.clearance.is_in_crosswalk(
                                    region,
                                    goal.x as f32,
                                    goal.y as f32,
                                ),
                                vehicle_vos,
                            )
                        {
                            saved_goals.push((slot, k.goal_x, k.goal_y));
                            let stopped = &mut agents.kinematics[slot];
                            stopped.goal_x = here.x;
                            stopped.goal_y = here.y;
                            stopped.vel_x = 0;
                            stopped.vel_y = 0;
                            continue;
                        }
                        tier0_orig_pos.push((slot, here, level));
                        tier0_prev_cont.push((slot, kinematic_world_pos_2d(&k)));
                    }
                    continue;
                }
                let mut guided_next: Option<(Point, bool)> = None;
                let mut needs_cached_replan = false;
                if let Some(path) = self.cached_paths.get_mut(&id) {
                    path.sync_to_position(here);
                    if path.needs_repath(nav_epoch, goal_pos) {
                        needs_cached_replan = true;
                    } else if let Some(wp) = path.current_step() {
                        let wp_pos = StoreyPosition { point: wp, level };
                        if is_cardinal_step(here, wp)
                            && step_cost_t0(id, cur_pos, wp_pos, goal_pos).is_some()
                        {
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
                    && let Some(field) = self.flow_fields.get_weighted(goal_pos, nav_epoch)
                    && let Some(step) = field.next_step(here)
                    && step_cost_t0(id, cur_pos, StoreyPosition { point: step, level }, goal_pos)
                        .is_some()
                {
                    self.flow_field_steps_total = self.flow_field_steps_total.saturating_add(1);
                    guided_next = Some((step, false));
                }

                // 3. Plan around obstacles OR prefer sidewalks when direct greedy steps hit `Terrain::Road`.
                if guided_next.is_none() {
                    let (greedy_blocked, road_penalized) =
                        direct_greedy_blocked_or_penalized_tier0(here, goal, level, &mut |f, t| {
                            step_cost_t0(id, f, t, goal_pos)
                        });
                    if greedy_blocked || road_penalized || k.blocked_ticks >= 3 {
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
                                let field = self.flow_fields.get_or_build_weighted(
                                    goal_pos,
                                    radius,
                                    nav_epoch,
                                    |from_pt, to_pt| {
                                        step_cost_t0(
                                            id,
                                            StoreyPosition {
                                                point: from_pt,
                                                level,
                                            },
                                            StoreyPosition {
                                                point: to_pt,
                                                level,
                                            },
                                            goal_pos,
                                        )
                                    },
                                );
                                if let Some(step) = field.next_step(here)
                                    && step_cost_t0(
                                        id,
                                        cur_pos,
                                        StoreyPosition { point: step, level },
                                        goal_pos,
                                    )
                                    .is_some()
                                {
                                    self.flow_field_steps_total =
                                        self.flow_field_steps_total.saturating_add(1);
                                    guided_next = Some((step, false));
                                }
                            }

                            if guided_next.is_none() {
                                let mut plan_target = goal;
                                if manhattan > LOCAL_ASTAR_DIRECT_RANGE
                                    && level == 0
                                    && let Some(graph) = self.hpa_graph.as_ref()
                                    && self.router.plan_macro_polyline(
                                        graph,
                                        cur_pos,
                                        goal_pos,
                                        TravelMode::ALL_PEDESTRIAN,
                                        &mut hpa_steps,
                                    )
                                    && let Some(next_portal) = hpa_steps.iter().find(|s| {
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

                                let deferred_before = self.astar_budget.deferred_this_tick;
                                let mut weighted_step = |from_pt: Point, to_pt: Point| {
                                    step_cost_t0(
                                        id,
                                        StoreyPosition {
                                            point: from_pt,
                                            level,
                                        },
                                        StoreyPosition {
                                            point: to_pt,
                                            level,
                                        },
                                        goal_pos,
                                    )
                                };
                                let planned = plan_resident_leg(
                                    &mut self.router,
                                    &mut self.astar_budget,
                                    here,
                                    plan_target,
                                    &mut weighted_step,
                                );
                                if let Some(waypoints) = planned
                                    && let Some(&first_step) = waypoints.first()
                                {
                                    self.astar_repaths_total =
                                        self.astar_repaths_total.saturating_add(1);
                                    if level == 0 {
                                        let start_2d = kinematic_world_pos_2d(&k);
                                        let clearance_ref = &mut self.clearance;
                                        let smoothed = UnifiedPathRouter::smooth_tile_path_dda(
                                            start_2d,
                                            &waypoints,
                                            FUNNEL_MIN_CLEARANCE_M,
                                            |wx, wz| {
                                                clearance_ref.sample_clearance_m(region, wx, wz)
                                            },
                                        );
                                        self.smooth_paths.insert(
                                            id,
                                            SmoothPath2D {
                                                waypoints: smoothed,
                                                cursor: 0,
                                                level,
                                                nav_epoch,
                                                goal: goal_pos,
                                                raw_tile_steps: waypoints
                                                    .len()
                                                    .min(usize::from(u16::MAX))
                                                    as u16,
                                            },
                                        );
                                    }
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

                // Guard unguided Tier-0 greedy steps when one cardinal direction enters a
                // goal-forbidden tile (e.g. a non-target `NonGridBuilding` door!).
                if guided_next.is_none() {
                    let dx = goal.x - here.x;
                    let dy = goal.y - here.y;
                    let x_cand = (dx != 0).then_some(Point::new(here.x + dx.signum(), here.y));
                    let y_cand = (dy != 0).then_some(Point::new(here.x, here.y + dy.signum()));
                    let x_open = x_cand.is_some_and(|p| {
                        p.in_bounds()
                            && step_cost_t0(
                                id,
                                cur_pos,
                                StoreyPosition { point: p, level },
                                goal_pos,
                            )
                            .is_some()
                    });
                    let y_open = y_cand.is_some_and(|p| {
                        p.in_bounds()
                            && step_cost_t0(
                                id,
                                cur_pos,
                                StoreyPosition { point: p, level },
                                goal_pos,
                            )
                            .is_some()
                    });
                    let x_blocked = x_cand.is_some() && !x_open;
                    let y_blocked = y_cand.is_some() && !y_open;
                    if x_blocked || y_blocked {
                        let pin = match (x_cand.filter(|_| x_open), y_cand.filter(|_| y_open)) {
                            (Some(p), None) | (None, Some(p)) => p,
                            _ => here,
                        };
                        guided_next = Some((pin, false));
                    }
                }

                if let Some((wp, from_cached_path)) = guided_next {
                    saved_goals.push((slot, k.goal_x, k.goal_y));
                    guided_slots.push((slot, id, wp, from_cached_path));
                    agents.kinematics[slot].goal_x = wp.x;
                    agents.kinematics[slot].goal_y = wp.y;
                }
                tier0_orig_pos.push((slot, here, level));
                tier0_prev_cont.push((slot, kinematic_world_pos_2d(&k)));
            }

            if tier0_indices.len() == agents.kinematics.len() {
                step_resident_movements(
                    &mut agents.kinematics,
                    None,
                    &mut self.doors,
                    vehicle_tiles,
                    &mut self.crowd_scratch,
                    self.controlled_actor,
                    |id| self.route_edges.get(&id).copied(),
                    |id, from, to| step_cost_t0(id, from, to, to).is_some(),
                    &mut is_doorway,
                    &mut open_door,
                    &mut close_door,
                );
            } else {
                let mut local_k = std::mem::take(&mut self.local_k_scratch);
                local_k.clear();
                local_k.extend(tier0_indices.iter().map(|&i| agents.kinematics[i]));
                step_resident_movements(
                    &mut local_k,
                    Some(&tier0_indices),
                    &mut self.doors,
                    vehicle_tiles,
                    &mut self.crowd_scratch,
                    self.controlled_actor,
                    |id| self.route_edges.get(&id).copied(),
                    |id, from, to| step_cost_t0(id, from, to, to).is_some(),
                    &mut is_doorway,
                    &mut open_door,
                    &mut close_door,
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

            // Snapshot each Tier-0 agent's validated discrete destination right after
            // `step_crowd_movements_with_scratch` (before ORCA runs).
            for &(slot, orig_pt, orig_lvl) in &tier0_orig_pos {
                let k = agents.kinematics[slot];
                let raw_discrete = Point::new(k.pos_x, k.pos_y);
                let discrete_valid_pt = if raw_discrete != orig_pt && k.level == orig_lvl {
                    let orig_pos = StoreyPosition {
                        point: orig_pt,
                        level: orig_lvl,
                    };
                    let disc_pos = StoreyPosition {
                        point: raw_discrete,
                        level: orig_lvl,
                    };
                    let goal_pos = StoreyPosition {
                        point: Point::new(k.goal_x, k.goal_y),
                        level: k.level,
                    };
                    if is_cardinal_step(orig_pt, raw_discrete)
                        && step_cost_t0(AgentId(slot as u32), orig_pos, disc_pos, goal_pos)
                            .is_some()
                        && is_doorway(orig_pos, disc_pos).is_none_or(|d| d.open)
                    {
                        raw_discrete
                    } else {
                        orig_pt
                    }
                } else {
                    orig_pt
                };
                tier0_discrete_new.push(discrete_valid_pt);
            }

            // Continuous 2D ORCA/HRVO avoidance + right-hand sidewalk lane bias + moving vehicle VOs
            // + doorway exterior standoff + analytic static OBB/curb-car/tree pushout (`0` heap allocs).
            let run_continuous_orca =
                region.is_some() || !vehicle_vos.is_empty() || protagonist_manual_vel.is_some();
            if run_continuous_orca {
                for ((&(slot, orig_pt, orig_lvl), &discrete_new_pt), &(_, prev_cont)) in
                    tier0_orig_pos
                        .iter()
                        .zip(tier0_discrete_new.iter())
                        .zip(tier0_prev_cont.iter())
                {
                    if orig_lvl != 0
                        || protagonist_manual_vel.is_some_and(|(id, _)| id.0 as usize == slot)
                    {
                        continue;
                    }
                    let k = agents.kinematics[slot];
                    if k.flags & FLAG_ALIVE == 0 || k.flags & (FLAG_SEATED | FLAG_SLEEPING) != 0 {
                        continue;
                    }
                    let orig_pos = StoreyPosition {
                        point: orig_pt,
                        level: 0,
                    };
                    let new_pos = StoreyPosition {
                        point: discrete_new_pt,
                        level: 0,
                    };
                    let near_v400_door_or_interior =
                        region.is_some_and(|reg| {
                            reg.features().non_grid_towns
                                && (reg.non_grid_building_at_door_or_interior(orig_pt).is_some()
                                    || reg
                                        .non_grid_building_at_door_or_interior(discrete_new_pt)
                                        .is_some())
                        }) || [orig_pt, discrete_new_pt].into_iter().any(|pt| {
                            self.clearance
                                .nearest_door_portal(region, pt)
                                .is_some_and(|p| {
                                    let d_door = pt.x.abs_diff(p.door.x) + pt.y.abs_diff(p.door.y);
                                    let d_app =
                                        pt.x.abs_diff(p.approach.x) + pt.y.abs_diff(p.approach.y);
                                    d_door <= 1 || d_app <= 1
                                })
                        });
                    // Keep exact discrete tile transitions across legacy and `v400` non-grid
                    // doorway thresholds/approaches/interiors so room entry/exit stays 100% atomic.
                    if is_doorway(orig_pos, orig_pos).is_some()
                        || is_doorway(orig_pos, new_pos).is_some()
                        || near_v400_door_or_interior
                    {
                        agents.kinematics[slot].pos_x = discrete_new_pt.x;
                        agents.kinematics[slot].pos_y = discrete_new_pt.y;
                        agents.kinematics[slot].sub_x = 0;
                        agents.kinematics[slot].sub_y = 0;
                        continue;
                    }
                    let id = AgentId(slot as u32);
                    let goal_pt = Point::new(k.goal_x, k.goal_y);
                    let allow_building_id = region.and_then(|reg| {
                        if !reg.features().non_grid_towns {
                            return None;
                        }
                        reg.non_grid_building_at_door_or_interior(orig_pt)
                            .or_else(|| reg.non_grid_building_at_door_or_interior(goal_pt))
                            .map(|b| b.id)
                    });

                    // Aim directly at validated `discrete_new_pt` (or doorway `1.2 m` exterior standoff
                    // when waiting in queue at rank >= 1 outside a busy doorway).
                    let mut target_2d = [discrete_new_pt.x as f32, discrete_new_pt.y as f32];
                    if let Some(portal) = self.clearance.nearest_door_portal(region, orig_pt) {
                        let door_pos = StoreyPosition {
                            point: portal.door,
                            level: 0,
                        };
                        if let Some(rank) = self.doors.queue_position(door_pos, id)
                            && rank >= 1
                        {
                            target_2d = DoorwayQueueManager::exterior_standoff_point(
                                portal.door,
                                portal.outward_dir,
                                rank,
                            );
                        }
                    }

                    let pref_vel = {
                        let dx = target_2d[0] - prev_cont[0];
                        let dz = target_2d[1] - prev_cont[1];
                        let d = dx.hypot(dz);
                        if d <= 0.05 {
                            [0.0, 0.0]
                        } else {
                            let spd = d.min(0.96);
                            [dx / d * spd, dz / d * spd]
                        }
                    };
                    let road_tangent = self.clearance.nearest_road_tangent(
                        region,
                        prev_cont[0],
                        prev_cont[1],
                        10.0,
                    );
                    let at_curb_edge =
                        self.clearance
                            .is_in_crosswalk(region, target_2d[0], target_2d[1]);

                    // Rewind continuous position to `prev_cont` before ORCA integrates one `dt = 1.0` step.
                    write_kinematic_world_pos_vel(
                        &mut agents.kinematics[slot],
                        prev_cont,
                        [f32::from(k.vel_x) * 0.01, f32::from(k.vel_y) * 0.01],
                    );
                    orca_inputs.push(OrcaAgentInput {
                        slot_idx: slot,
                        pref_vel,
                        max_speed_mps: 0.98,
                        radius_m: ORCA_PED_RADIUS_M,
                        is_protagonist_manual: false,
                        allow_building_id,
                        road_tangent,
                        at_curb_edge,
                    });
                }

                if !orca_inputs.is_empty() {
                    // The controller reserves its destination immediately, so
                    // its current cell and goal coincide. Include it once in
                    // the neighbourhood even though it has no route to solve.
                    if let Some((id, pref_vel)) = protagonist_manual_vel
                        && let Some(k) = agents.get_kinematic(id)
                        && k.level == 0
                        && k.flags & FLAG_ALIVE != 0
                    {
                        orca_inputs.push(OrcaAgentInput {
                            slot_idx: id.0 as usize,
                            pref_vel,
                            max_speed_mps: 5.5,
                            radius_m: ORCA_PED_RADIUS_M,
                            is_protagonist_manual: true,
                            ..Default::default()
                        });
                    }
                    let _ = step_orca_avoidance(
                        &mut agents.kinematics,
                        &orca_inputs,
                        vehicle_vos,
                        1.0,
                        Some((&mut self.clearance, region)),
                        &mut self.orca,
                    );
                }
            }

            // Validate Tier-0 moves: reject goal-forbidden tiles, diagonal drift away from a valid
            // discrete step, or static-pushout vetoes of a verified walkable discrete step.
            for (&(slot, orig_pt, orig_lvl), &discrete_new_pt) in
                tier0_orig_pos.iter().zip(tier0_discrete_new.iter())
            {
                let km = &mut agents.kinematics[slot];
                if km.level != orig_lvl {
                    continue;
                }
                if self.route_edges.contains_key(&AgentId(slot as u32)) {
                    crate::nav::orca::align_reserved_tile(km, discrete_new_pt);
                    continue;
                }
                let new_pt = Point::new(km.pos_x, km.pos_y);
                let orig_pos = StoreyPosition {
                    point: orig_pt,
                    level: orig_lvl,
                };
                let new_pos = StoreyPosition {
                    point: new_pt,
                    level: orig_lvl,
                };
                let goal_pos = StoreyPosition {
                    point: Point::new(km.goal_x, km.goal_y),
                    level: km.level,
                };

                let mut traversable = |from, to| {
                    step_cost_t0(AgentId(slot as u32), from, to, goal_pos).is_some()
                        && is_doorway(from, to).is_none_or(|d| d.open)
                };
                let invalid_tile = if new_pt != orig_pt {
                    let step_ok =
                        is_cardinal_step(orig_pt, new_pt) && traversable(orig_pos, new_pos);
                    let mid_x = StoreyPosition {
                        point: Point::new(new_pt.x, orig_pt.y),
                        level: orig_lvl,
                    };
                    let mid_y = StoreyPosition {
                        point: Point::new(orig_pt.x, new_pt.y),
                        level: orig_lvl,
                    };
                    let diag_ok = !is_cardinal_step(orig_pt, new_pt)
                        && orig_pt.x.abs_diff(new_pt.x) <= 1
                        && orig_pt.y.abs_diff(new_pt.y) <= 1
                        && ((traversable(orig_pos, mid_x) && traversable(mid_x, new_pos))
                            || (traversable(orig_pos, mid_y) && traversable(mid_y, new_pos)));
                    !step_ok && !diag_ok
                } else {
                    false
                };

                let diag_drift = run_continuous_orca
                    && discrete_new_pt != orig_pt
                    && new_pt != discrete_new_pt
                    && !is_cardinal_step(orig_pt, new_pt);
                let held_for_vehicle = !vehicle_vos.is_empty() && km.vel_x == 0 && km.vel_y == 0;
                let pushout_veto = run_continuous_orca
                    && !held_for_vehicle
                    && discrete_new_pt != orig_pt
                    && new_pt == orig_pt;

                if invalid_tile || diag_drift || pushout_veto {
                    if discrete_new_pt != orig_pt {
                        km.pos_x = discrete_new_pt.x;
                        km.pos_y = discrete_new_pt.y;
                        km.sub_x = 0;
                        km.sub_y = 0;
                        km.blocked_ticks = 0;
                    } else {
                        km.pos_x = orig_pt.x;
                        km.pos_y = orig_pt.y;
                        km.sub_x = km.sub_x.clamp(-460, 460);
                        km.sub_y = km.sub_y.clamp(-460, 460);
                        km.blocked_ticks = km.blocked_ticks.saturating_add(1);
                    }
                }
            }
            self.walk_remaining_minutes(
                agents,
                &tier0_indices,
                vehicle_tiles,
                vehicle_vos,
                region,
                &mut step_cost_t0,
                &mut is_doorway,
                &mut open_door,
                &mut close_door,
            );
            for &slot in &tier0_indices {
                let km = &mut agents.kinematics[slot];
                if (km.pos_x == km.goal_x && km.pos_y == km.goal_y) || km.blocked_ticks >= 6 {
                    km.flags &= !FLAG_IN_TRANSIT;
                }
            }
            for &(slot, id, expected_wp, from_cached_path) in &guided_slots {
                let k = agents.kinematics[slot];
                let now = Point::new(k.pos_x, k.pos_y);
                if now.x == k.goal_x && now.y == k.goal_y {
                    if self.cached_paths.contains_key(&id) {
                        self.cached_paths.take(&id);
                    }
                    if self.smooth_paths.contains_key(&id) {
                        self.smooth_paths.take(&id);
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
            self.tier0_orig_pos_scratch = tier0_orig_pos;
            self.tier0_discrete_new_scratch = tier0_discrete_new;
            self.tier0_prev_cont_scratch = tier0_prev_cont;
            self.orca_inputs_scratch = orca_inputs;
            self.hpa_steps_scratch = hpa_steps;
            self.guided_slots_scratch = guided_slots;

            if !self.routines_manage_needs && tick.is_multiple_of(24) {
                for &slot in &tier0_indices {
                    let id = AgentId(slot as u32);
                    let sleeping = (agents.kinematics[slot].flags & FLAG_SLEEPING) != 0;
                    let mut n = agents.needs_of(id);
                    n.hunger = n.hunger.saturating_add(1).min(100);
                    if sleeping {
                        n.fatigue = n.fatigue.saturating_sub(2);
                    } else {
                        n.fatigue = n.fatigue.saturating_add(1).min(100);
                    }
                    agents.set_needs(id, n);
                }
            }
        }

        // Tier 1: staggered 1/8 bucket parallel graph step via rayon with deterministic collect-and-sort,
        // followed by deterministic sequential FlowField / local A* replanning for blocked agents.
        let tier1_stepped = tier1_bucket.len() + routed_tier1;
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
                    let mut pending_door = None;
                    let wants_move = k.flags & (FLAG_SEATED | FLAG_SLEEPING) == 0
                        && (nx != k.goal_x || ny != k.goal_y);
                    if wants_move {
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
                        let flow_field = flow_fields_ref.peek_weighted(goal_pos, nav_epoch);

                        // 8-tick staggered step: follow CachedPath -> FlowField -> greedy Manhattan.
                        for _ in 0..8 {
                            if nx == k.goal_x && ny == k.goal_y {
                                break;
                            }
                            let here = Point::new(nx, ny);
                            let quote =
                                |dir| step_cost_tier1(id, here, k.level, dir, goal_pos.point);
                            let cached_step =
                                cached.filter(|_| !invalidate_path).and_then(|path| {
                                    if path.waypoints.get(path_cursor) == Some(&here) {
                                        path_cursor += 1;
                                        path_cursor_advance += 1;
                                    }
                                    let next = *path.waypoints.get(path_cursor)?;
                                    let step = cardinal_dir_idx(here, next)
                                        .and_then(|dir| quote(dir).map(|plan| (dir, plan)));
                                    invalidate_path = step.is_none();
                                    step
                                });
                            let flow_step = || {
                                let dir = cardinal_dir_idx(here, flow_field?.next_step(here)?)?;
                                let plan = quote(dir)?;
                                (plan.cost < ROADWAY_PENALTY_STEP_COST).then_some((dir, plan))
                            };
                            let mut follow_path = false;
                            let mut follow_flow = false;
                            let (dir, step) = if let Some(step) = cached_step {
                                follow_path = true;
                                step
                            } else if let Some(step) = flow_step() {
                                follow_flow = true;
                                step
                            } else {
                                let dx = k.goal_x - nx;
                                let dy = k.goal_y - ny;
                                let candidates = [
                                    (dx != 0).then_some(if dx > 0 { 1 } else { 3 }),
                                    (dy != 0).then_some(if dy > 0 { 2 } else { 0 }),
                                ];
                                let best = candidates
                                    .into_iter()
                                    .flatten()
                                    .filter_map(|dir| quote(dir).map(|step| (dir, step)))
                                    .min_by_key(|(_, step)| step.cost);
                                let Some((dir, step)) = best else {
                                    needs_repath = true;
                                    break;
                                };
                                if step.cost >= ROADWAY_PENALTY_STEP_COST && steps_taken == 0 {
                                    needs_repath = true;
                                    break;
                                }
                                (dir, step)
                            };
                            if step.closed_door.is_some() {
                                pending_door = step.closed_door;
                                break;
                            }
                            if follow_path {
                                path_cursor += 1;
                                path_cursor_advance += 1;
                            }
                            used_flow_field += u8::from(follow_flow);
                            let (ox, oy, _) = crate::nav::grid::DIRS[dir];
                            nx += ox;
                            ny += oy;
                            facing = dir as u8;
                            steps_taken += 1;
                        }
                        if nx == k.goal_x && ny == k.goal_y {
                            jobs_add = 1;
                        }
                    }
                    let blocked = wants_move && steps_taken == 0 && pending_door.is_none();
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
                        pending_door,
                        blocked,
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
                if let Some(door) = d.pending_door
                    && open_door(
                        d.agent,
                        StoreyPosition {
                            point: d.point,
                            level: k.level,
                        },
                        door,
                    )
                {
                    self.doors.mark_opened_by_npc(door);
                }
                if k.pos_x == k.goal_x && k.pos_y == k.goal_y {
                    k.flags &= !FLAG_IN_TRANSIT;
                    k.blocked_ticks = 0;
                } else if d.steps_taken > 0 {
                    k.blocked_ticks = 0;
                } else if d.blocked {
                    k.blocked_ticks = k.blocked_ticks.saturating_add(1);
                }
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
                if k.flags & (FLAG_SEATED | FLAG_SLEEPING) != 0
                    || (k.pos_x == k.goal_x && k.pos_y == k.goal_y)
                {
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
                    // Prevent infinite Tier-1 FLAG_IN_TRANSIT freezes while waiting on repath cooldown:
                    // try a single walkable cardinal sidestep or clear transit flag once stalled >= 6 pulses.
                    if d.blocked {
                        let km = &mut agents.kinematics[slot];
                        if km.blocked_ticks >= 6 {
                            let mut sidestep: Option<(u32, i32, i32, u8)> = None;
                            for (dir_idx, &(ox, oy, _)) in super::nav::grid::DIRS.iter().enumerate()
                            {
                                if step_cost_tier1(d.agent, here, level, dir_idx, goal)
                                    .is_some_and(|step| step.closed_door.is_none())
                                {
                                    let cx = here.x + ox;
                                    let cy = here.y + oy;
                                    let dist =
                                        cx.abs_diff(goal.x).saturating_add(cy.abs_diff(goal.y));
                                    if sidestep.is_none_or(|(best_d, _, _, _)| dist < best_d) {
                                        sidestep = Some((dist, cx, cy, dir_idx as u8));
                                    }
                                }
                            }
                            if let Some((_, sx, sy, sf)) = sidestep
                                && km.blocked_ticks < 10
                            {
                                km.pos_x = sx;
                                km.pos_y = sy;
                                km.facing = sf;
                                km.blocked_ticks = km.blocked_ticks.saturating_sub(2);
                            } else {
                                km.flags &= !FLAG_IN_TRANSIT;
                            }
                        }
                    }
                    continue;
                }

                let manhattan = here
                    .x
                    .abs_diff(goal.x)
                    .saturating_add(here.y.abs_diff(goal.y));
                let fanin = goal_fanin.get(&goal_pos).copied().unwrap_or(0);
                let mut has_flow = self
                    .flow_fields
                    .peek_weighted(goal_pos, nav_epoch)
                    .is_some_and(|field| field.covers(here));
                if !has_flow
                    && fanin >= FLOW_FIELD_FANIN_THRESHOLD
                    && manhattan <= FLOW_FIELD_MAX_RADIUS as u32
                    && flow_builds_this_tick < MAX_FLOW_FIELDS_PER_TICK
                {
                    let radius = (manhattan as i32 + 8).clamp(12, FLOW_FIELD_MAX_RADIUS);
                    flow_builds_this_tick += 1;
                    self.flow_fields.get_or_build_weighted(
                        goal_pos,
                        radius,
                        nav_epoch,
                        |from_pt, to_pt| {
                            cardinal_dir_idx(from_pt, to_pt)
                                .and_then(|dir| step_cost_tier1(d.agent, from_pt, level, dir, goal))
                                .map(|step| step.cost)
                        },
                    );
                    has_flow = true;
                }

                let remaining_steps = 8u8.saturating_sub(d.steps_taken);
                let mut nx = here.x;
                let mut ny = here.y;
                let mut facing = k.facing;
                let mut flow_steps = 0u64;
                let mut stopped_at_door = false;

                if has_flow && let Some(field) = self.flow_fields.get_weighted(goal_pos, nav_epoch)
                {
                    for _ in 0..remaining_steps {
                        if nx == goal.x && ny == goal.y {
                            break;
                        }
                        let cur = Point::new(nx, ny);
                        if let Some(next_pt) = field.next_step(cur)
                            && let Some(dir_idx) = cardinal_dir_idx(cur, next_pt)
                            && let Some(step) = step_cost_tier1(d.agent, cur, level, dir_idx, goal)
                            && step.cost < ROADWAY_PENALTY_STEP_COST
                        {
                            if let Some(door) = step.closed_door {
                                if open_door(d.agent, StoreyPosition { point: cur, level }, door) {
                                    self.doors.mark_opened_by_npc(door);
                                }
                                // Do not start another search after spending an action on the door.
                                stopped_at_door = true;
                                break;
                            }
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

                if flow_steps == 0 && !stopped_at_door {
                    let mut plan_target = goal;
                    if manhattan > LOCAL_ASTAR_DIRECT_RANGE
                        && level == 0
                        && let Some(graph) = self.hpa_graph.as_ref()
                    {
                        let mut hpa_steps = std::mem::take(&mut self.hpa_steps_scratch);
                        if self.router.plan_macro_polyline(
                            graph,
                            cur_pos,
                            goal_pos,
                            TravelMode::ALL_PEDESTRIAN,
                            &mut hpa_steps,
                        ) && let Some(next_portal) = hpa_steps.iter().find(|s| {
                            s.pos.level == level
                                && s.pos.point != here
                                && s.pos
                                    .point
                                    .x
                                    .abs_diff(goal.x)
                                    .saturating_add(s.pos.point.y.abs_diff(goal.y))
                                    < manhattan
                        }) {
                            plan_target = next_portal.pos.point;
                            self.hpa_routes_total = self.hpa_routes_total.saturating_add(1);
                        }
                        self.hpa_steps_scratch = hpa_steps;
                    }

                    let deferred_before = self.astar_budget.deferred_this_tick;
                    let weighted_step = |from_pt: Point, to_pt: Point| {
                        cardinal_dir_idx(from_pt, to_pt)
                            .and_then(|dir| step_cost_tier1(d.agent, from_pt, level, dir, goal))
                            .map(|step| step.cost)
                    };
                    let planned = plan_resident_leg(
                        &mut self.router,
                        &mut self.astar_budget,
                        here,
                        plan_target,
                        weighted_step,
                    );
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
                                && let Some(step) =
                                    step_cost_tier1(d.agent, cur, level, dir_idx, goal)
                            {
                                if let Some(door) = step.closed_door {
                                    if open_door(
                                        d.agent,
                                        StoreyPosition { point: cur, level },
                                        door,
                                    ) {
                                        self.doors.mark_opened_by_npc(door);
                                    }
                                    break;
                                }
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
                    km.blocked_ticks = 0;
                    if nx == goal.x && ny == goal.y {
                        km.flags &= !FLAG_IN_TRANSIT;
                        agents.warm[slot].jobs = agents.warm[slot].jobs.saturating_add(1);
                    }
                } else if d.blocked {
                    let km = &mut agents.kinematics[slot];
                    if km.blocked_ticks >= 6 {
                        km.flags &= !FLAG_IN_TRANSIT;
                    }
                }
            }
            self.goal_fanin_scratch = goal_fanin;
            if !self.routines_manage_needs {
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
                if (tick / 8).is_multiple_of(2) {
                    for &slot in &tier1_bucket {
                        let id = AgentId(slot as u32);
                        let sleeping = (agents.kinematics[slot].flags & FLAG_SLEEPING) != 0;
                        let mut n = agents.needs_of(id);
                        if sleeping {
                            n.fatigue = n.fatigue.saturating_sub(3);
                        } else {
                            n.fatigue = n.fatigue.saturating_add(1).min(100);
                        }
                        agents.set_needs(id, n);
                    }
                }
            }
            self.deltas_scratch = deltas;
        }

        let tier2_events_fired = self.fast_forward_tier2(agents, tick);

        // Rebuild Tier 0/1 spatial hash only (skipping far Tier 2 agents via O(active) slot list!).
        if !active_spatial.is_empty() && (tier0_count > 0 || tier1_stepped > 0) {
            agents.rebuild_spatial_for_slots(&active_spatial);
        }
        self.tier0_scratch = tier0_indices;
        self.tier1_scratch = tier1_bucket;
        self.active_spatial_scratch = active_spatial;
        self.route_edges.clear();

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

    /// Drain events once in deterministic order, also during fast-forward.
    pub fn fast_forward_tier2(&mut self, agents: &mut AgentStore, target_tick: u64) -> usize {
        let mut fired = 0usize;
        let mut due_events = std::mem::take(&mut self.tier2_due_scratch);
        self.heap.drain_due_sorted(target_tick, &mut due_events);
        for ev in due_events.drain(..) {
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
                    // Old snapshots can contain events from before routines took
                    // over travel. Only the signed journey may advance those actors.
                    if self.routines_manage_needs {
                        continue;
                    }
                    let k = &mut agents.kinematics[slot];
                    k.pos_x = dest_x;
                    k.pos_y = dest_y;
                    k.level = level;
                    if k.pos_x == k.goal_x && k.pos_y == k.goal_y {
                        k.flags &= !FLAG_IN_TRANSIT;
                    }
                    agents.warm[slot].jobs = agents.warm[slot].jobs.saturating_add(1);
                }
                SimEventKind::CompleteWorkOrder => {
                    // The routine owns both settlement and the refund of a
                    // reserved input. A distance event cannot return it to
                    // the bag under a recipe still using the same item.
                    if !self.routines_manage_needs
                        && let Some(order) = agents.work_order(ev.agent).cloned()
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
                    if !self.routines_manage_needs {
                        let sleeping = (agents.kinematics[slot].flags & FLAG_SLEEPING) != 0;
                        let mut n = agents.needs_of(ev.agent);
                        n.advance_analytical(15, sleeping);
                        agents.set_needs(ev.agent, n);
                    }
                }
            }
        }
        self.tier2_due_scratch = due_events;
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
        let limit = agents.kinematics.len().min(max_agents);
        let local = &mut agents.kinematics[..limit];
        let stats = crate::nav::crowd_steer::step_open_ground(
            local,
            &mut self.doors,
            &mut self.crowd_scratch,
        );
        if !local.is_empty() {
            agents.spatial.rebuild(local);
        }
        stats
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
            + self.neighbor_scratch.capacity() * std::mem::size_of::<AgentId>()
    }
}

#[cfg(test)]
mod access_tests;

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
        // The bounds pass may reject dense storage well before the
        // last resident. The lookup must still include the entire slice.
        let tail = &store_a.kinematics()[3999];
        assert!(
            fast_a
                .query_neighbors_near(&store_a, tail.pos_x, tail.pos_y, tail.level, 1)
                .contains(&AgentId(3999))
        );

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

    #[test]
    fn tier1_blocked_ticks_increment_and_clear_transit_stall_without_freeze() {
        let mut store = AgentStore::with_capacity(4);
        let trapped = store
            .spawn(
                AgentKinematic {
                    pos_x: 200,
                    pos_y: 0,
                    goal_x: 210,
                    goal_y: 0,
                    level: 0,
                    tier: SimTier::Tier1 as u8,
                    flags: FLAG_ALIVE | FLAG_IN_TRANSIT,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: 5_001,
                    ..Default::default()
                },
            )
            .expect("spawn trapped tier1 npc");

        let mut sim = TierSim::new();
        for tick in 0..80 {
            sim.step_tick_with_nav(
                &mut store,
                Point::new(0, 0),
                tick,
                false,
                &[],
                |_, _| true,
                // Fully sealed tile at (200, 0): zero passable outgoing edges.
                &|_, _, _| false,
            );
        }
        let k = store.get_kinematic(trapped).expect("alive");
        assert!(
            k.blocked_ticks >= 6,
            "Tier-1 blocked agent must propagate blocked_ticks >= 6, got {}",
            k.blocked_ticks
        );
        assert_eq!(
            k.flags & FLAG_IN_TRANSIT,
            0,
            "stalled Tier-1 agent must clear FLAG_IN_TRANSIT instead of freezing forever"
        );

        // Once unblocked, Tier-1 agent moves cleanly and clears blocked_ticks back to 0.
        if let Some(km) = store.get_kinematic_mut(trapped) {
            km.flags |= FLAG_IN_TRANSIT;
        }
        sim.invalidate_agent_path(trapped);
        for tick in 80..120 {
            sim.step_tick_with_nav(
                &mut store,
                Point::new(0, 0),
                tick,
                false,
                &[],
                |_, _| true,
                &|_, _, _| true,
            );
        }
        let moved = store.get_kinematic(trapped).expect("alive");
        assert_eq!((moved.pos_x, moved.pos_y), (210, 0));
        assert_eq!(moved.blocked_ticks, 0);
    }

    #[test]
    fn tier_sim_doors_and_orca_avoidance_hooks_open_close_doors_and_hold_for_vehicles() {
        let mut store = AgentStore::with_capacity(4);
        let door = StoreyPosition {
            point: Point::new(5, 5),
            level: 0,
        };
        let walker = store
            .spawn(
                AgentKinematic {
                    pos_x: 4,
                    pos_y: 5,
                    goal_x: 7,
                    goal_y: 5,
                    level: 0,
                    tier: 0,
                    flags: FLAG_ALIVE | FLAG_IN_TRANSIT,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: 7_001,
                    ..Default::default()
                },
            )
            .expect("spawn door walker");

        let mut sim = TierSim::new();
        let door_open = std::cell::Cell::new(false);
        let opened_count = std::cell::Cell::new(0usize);
        let closed_count = std::cell::Cell::new(0usize);

        for tick in 1..=10 {
            sim.step_tick_with_doors_and_avoidance(
                &mut store,
                Point::new(5, 5),
                tick,
                false,
                &[],
                &[],
                None,
                None,
                |from, to, _goal| {
                    (from.level == to.level && is_cardinal_step(from.point, to.point))
                        .then_some(SIDEWALK_BASE_STEP_COST)
                },
                &|_, _, _, _| Some(SIDEWALK_BASE_STEP_COST),
                |pos| (pos == door).then_some(door_open.get()),
                |pos| {
                    if pos == door {
                        door_open.set(true);
                        opened_count.set(opened_count.get() + 1);
                        true
                    } else {
                        false
                    }
                },
                |pos| {
                    if pos == door {
                        door_open.set(false);
                        closed_count.set(closed_count.get() + 1);
                    }
                },
            );
        }

        let end = store.get_kinematic(walker).expect("walker alive");
        assert_eq!((end.pos_x, end.pos_y), (7, 5));
        assert_eq!(
            opened_count.get(),
            1,
            "wired doorway callback must open closed door"
        );
        assert_eq!(
            closed_count.get(),
            1,
            "wired doorway callback must politely close door after NPC clears threshold"
        );
    }

    #[test]
    fn p24_4b_sim_event_wheel_matches_binary_heap_across_10000_events_and_epochs() {
        use std::collections::BinaryHeap;

        let mut rng = 0xD1B5_4A32_D192_ED03_u64;
        let mut next_u64 = || -> u64 {
            rng = rng
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            rng
        };

        // 1. Pop & peek exact sequence parity across 10,000 events including >4096-tick delays,
        //    same-tick seq tie-breakers, interleaved pushes/pops, and u64::MAX edge tick.
        let mut wheel = SimEventWheel::new();
        let mut heap: BinaryHeap<Reverse<SimEvent>> = BinaryHeap::new();
        let mut events = Vec::with_capacity(10_000);
        for seq in 0..10_000_u64 {
            let r = next_u64();
            let tick = match seq % 10 {
                0..=5 => r % 3_000,                   // same epoch with heavy collisions
                6..=7 => (r % 5) * 4_096 + (r % 256), // exact slot wrap collisions across epochs!
                8 => (r % 25_000) + 4_096,            // long horizon > 4096
                _ => r % 64,                          // dense same-tick tie-breaking
            };
            let kind = match r % 3 {
                0 => SimEventKind::PeriodicNeedsUpdate,
                1 => SimEventKind::CompleteWorkOrder,
                _ => SimEventKind::ArriveWaypoint {
                    dest_x: (r & 0xFF) as i32,
                    dest_y: ((r >> 8) & 0xFF) as i32,
                    level: 0,
                },
            };
            let ev = SimEvent {
                tick,
                seq,
                agent: AgentId((r % 4_000) as u32),
                kind,
            };
            events.push(ev);
            wheel.push(Reverse(ev));
            heap.push(Reverse(ev));
        }
        // Extreme u64::MAX tick edge test
        let max_ev = SimEvent {
            tick: u64::MAX,
            seq: 99_999,
            agent: AgentId(1),
            kind: SimEventKind::PeriodicNeedsUpdate,
        };
        wheel.push(Reverse(max_ev));
        heap.push(Reverse(max_ev));

        assert_eq!(wheel.len(), heap.len());
        assert_eq!(wheel.peek(), heap.peek().copied());
        let mut popped = 0usize;
        while let Some(expected) = heap.pop() {
            assert_eq!(wheel.peek(), Some(expected));
            let actual = wheel.pop();
            assert_eq!(actual, Some(expected), "pop mismatch at step {popped}");
            popped += 1;
            if popped == 2_500 {
                // Mid-stream re-push into earlier and later ticks!
                for extra in 0..200_u64 {
                    let ev = SimEvent {
                        tick: extra * 37,
                        seq: 20_000 + extra,
                        agent: AgentId(extra as u32),
                        kind: SimEventKind::CompleteWorkOrder,
                    };
                    wheel.push(Reverse(ev));
                    heap.push(Reverse(ev));
                }
            }
        }
        assert!(wheel.is_empty());
        assert_eq!(wheel.pop(), None);
        assert_eq!(wheel.peek(), None);

        // 2. Tick-by-tick + multi-tick jump `drain_due_sorted` exact sequence parity.
        let mut wheel_d = SimEventWheel::new();
        let mut heap_d: BinaryHeap<Reverse<SimEvent>> = BinaryHeap::new();
        for &ev in &events {
            wheel_d.push(Reverse(ev));
            heap_d.push(Reverse(ev));
        }
        let mut wheel_out = Vec::new();
        let mut heap_out = Vec::new();
        let mut tick = 0_u64;
        while !heap_d.is_empty() {
            wheel_d.drain_due_sorted(tick, &mut wheel_out);
            heap_out.clear();
            while let Some(&Reverse(ev)) = heap_d.peek() {
                if ev.tick > tick {
                    break;
                }
                heap_d.pop();
                heap_out.push(ev);
            }
            assert_eq!(
                wheel_out, heap_out,
                "drain_due_sorted mismatch at tick {tick}"
            );
            // Exercise single-tick steps, medium jumps, and >4096 jumps.
            tick = if tick < 1_000 {
                tick + 1
            } else if tick < 5_000 {
                tick + 17
            } else if tick < 15_000 {
                tick + 503
            } else {
                tick + 5_000
            };
        }
        assert!(wheel_d.is_empty());
    }

    #[test]
    fn p24_4b_sim_event_wheel_serde_json_and_save_binary_roundtrip_parity() {
        use std::collections::BinaryHeap;

        let sample = [
            SimEvent {
                tick: 5_100,
                seq: 3,
                agent: AgentId(12),
                kind: SimEventKind::CompleteWorkOrder,
            },
            SimEvent {
                tick: 42,
                seq: 1,
                agent: AgentId(4),
                kind: SimEventKind::PeriodicNeedsUpdate,
            },
            SimEvent {
                tick: 42,
                seq: 0,
                agent: AgentId(9),
                kind: SimEventKind::ArriveWaypoint {
                    dest_x: 11,
                    dest_y: -3,
                    level: 1,
                },
            },
        ];

        // Legacy `BinaryHeap<Reverse<SimEvent>>` JSON deserializes seamlessly into `SimEventWheel`.
        let legacy_heap: BinaryHeap<Reverse<SimEvent>> =
            sample.iter().copied().map(Reverse).collect();
        let legacy_json = serde_json::to_string(&legacy_heap).expect("serialize legacy heap");
        let wheel_from_legacy: SimEventWheel =
            serde_json::from_str(&legacy_json).expect("deserialize legacy heap into wheel");
        assert_eq!(wheel_from_legacy.len(), sample.len());

        // `SimEventWheel` JSON round-trips deterministically and also loads back into `BinaryHeap`.
        let wheel_json = serde_json::to_string(&wheel_from_legacy).expect("serialize wheel");
        let wheel_again: SimEventWheel =
            serde_json::from_str(&wheel_json).expect("deserialize wheel");
        let wheel_json_again = serde_json::to_string(&wheel_again).expect("re-serialize wheel");
        assert_eq!(wheel_json, wheel_json_again);
        let heap_from_wheel: BinaryHeap<Reverse<SimEvent>> =
            serde_json::from_str(&wheel_json).expect("wheel JSON compatible with BinaryHeap");
        assert_eq!(heap_from_wheel.len(), sample.len());

        // `TierSimSnapshot` (`save_binary.rs`) roundtrip parity.
        let mut tiers = TierSim::new();
        for ev in sample {
            tiers.heap.push(Reverse(ev));
        }
        tiers.tier2_since.insert(AgentId(4), 10);
        tiers.next_seq = 4;
        let snap = crate::save_binary::TierSimSnapshot::from_tiers(&tiers)
            .expect("non-empty TierSimSnapshot");
        let mut restored = snap.into_tiers();
        assert_eq!(restored.heap.len(), tiers.heap.len());
        assert_eq!(restored.next_seq, tiers.next_seq);
        assert_eq!(restored.tier2_since, tiers.tier2_since);
        while let Some(ev) = tiers.heap.pop() {
            assert_eq!(restored.heap.pop(), Some(ev));
        }
        assert!(restored.heap.is_empty());
    }

    #[test]
    fn p24_4b_sim_event_wheel_tick_loop_benchmark_vs_binary_heap() {
        use std::collections::BinaryHeap;

        let n_events = 20_000_u64;
        let total_ticks = 4_000_u64;
        let build_events = || -> Vec<SimEvent> {
            let mut rng = 0x517C_C1B7_2722_0A95_u64;
            (0..n_events)
                .map(|seq| {
                    rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                    let tick = rng % total_ticks;
                    SimEvent {
                        tick,
                        seq,
                        agent: AgentId((seq % 4_000) as u32),
                        kind: SimEventKind::PeriodicNeedsUpdate,
                    }
                })
                .collect()
        };
        let events = build_events();

        let t0 = Instant::now();
        let mut wheel = SimEventWheel::new();
        for &ev in &events {
            wheel.push(Reverse(ev));
        }
        let mut due = Vec::with_capacity(64);
        let mut wheel_fired = 0usize;
        for tick in 0..total_ticks {
            wheel.drain_due_sorted(tick, &mut due);
            wheel_fired += due.len();
        }
        let wheel_us = t0.elapsed().as_secs_f64() * 1e6;

        let t1 = Instant::now();
        let mut heap: BinaryHeap<Reverse<SimEvent>> = BinaryHeap::new();
        for &ev in &events {
            heap.push(Reverse(ev));
        }
        let mut heap_fired = 0usize;
        for tick in 0..total_ticks {
            due.clear();
            while let Some(&Reverse(ev)) = heap.peek() {
                if ev.tick > tick {
                    break;
                }
                heap.pop();
                due.push(ev);
            }
            heap_fired += due.len();
        }
        let heap_us = t1.elapsed().as_secs_f64() * 1e6;

        assert_eq!(wheel_fired, n_events as usize);
        assert_eq!(heap_fired, n_events as usize);
        let speedup = heap_us / wheel_us.max(1e-9);
        eprintln!(
            "SIM_EVENT_WHEEL_BENCH n={n_events} wheel_us={wheel_us:.1} heap_us={heap_us:.1} speedup={speedup:.2}x"
        );
    }
}
