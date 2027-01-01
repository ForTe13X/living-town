//! ORCA/steering, corridor swap-move, doorway FIFO slot queues,
//! bidirectional vehicle-NPC yielding and polite door closing.

#![warn(clippy::unwrap_used)]

use super::grid::DIRS;
use super::orca::kinematic_world_pos_2d;
use crate::agents::{AgentId, AgentKinematic, FLAG_ALIVE, FLAG_SEATED, FLAG_SLEEPING};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use std::cell::RefCell;
use std::collections::VecDeque;
use worldgen::{Point, regional::nav_topology::CrosswalkZone2D, storeys::StoreyPosition};

mod open_ground;
pub(crate) use open_ground::step_open_ground;

// Keep historical import paths working for downstream callers.
pub use super::parking::{CarAppearance, ParkedVehicle, ParkingBay, ParkingLedger, VehicleKind};

/// Per-doorway FIFO slot queue + exiting-before-entering priority + polite auto-close tracking.
#[derive(Clone, Debug, Default)]
pub struct DoorwayQueue {
    pub queue: VecDeque<AgentId>,
    exiting_agents: SmallVec<[AgentId; 4]>,
    pub opened_by_npc: bool,
    pub idle_ticks: u8,
}

#[derive(Clone, Debug, Default)]
pub struct DoorwayQueueManager {
    pub queues: FxHashMap<StoreyPosition, DoorwayQueue>,
}

impl DoorwayQueueManager {
    /// Minimum exterior standoff distance (`1.2 m`) where waiting entering NPCs queue outside a doorway.
    pub const EXTERIOR_STANDOFF_M: f32 = 1.2;

    /// Request doorway traversal priority with exiting-before-entering arbitration.
    ///
    /// Exiting agents preempt waiting entering agents so rooms never deadlock with doorway ping-pong.
    pub fn request_slot_prioritized(
        &mut self,
        door: StoreyPosition,
        agent: AgentId,
        is_exiting: bool,
    ) -> bool {
        let entry = self.queues.entry(door).or_default();
        if let Some(pos) = entry.queue.iter().position(|&a| a == agent) {
            if is_exiting && !entry.exiting_agents.contains(&agent) {
                entry.exiting_agents.push(agent);
                let target_idx = entry
                    .queue
                    .iter()
                    .take_while(|id| entry.exiting_agents.contains(id))
                    .count();
                if pos > target_idx {
                    entry.queue.remove(pos);
                    entry.queue.insert(target_idx, agent);
                }
            }
        } else if is_exiting {
            let insert_idx = entry
                .queue
                .iter()
                .take_while(|id| entry.exiting_agents.contains(id))
                .count();
            entry.queue.insert(insert_idx, agent);
            entry.exiting_agents.push(agent);
        } else {
            entry.queue.push_back(agent);
        }
        entry.idle_ticks = 0;
        entry.queue.front().copied() == Some(agent)
    }

    pub fn request_slot(&mut self, door: StoreyPosition, agent: AgentId) -> bool {
        self.request_slot_prioritized(door, agent, false)
    }

    /// Return `Some(rank)` (`0` = active holder, `>= 1` = queued waiting outside) for `agent` at `door`.
    #[inline]
    pub fn queue_position(&self, door: StoreyPosition, agent: AgentId) -> Option<usize> {
        self.queues
            .get(&door)
            .and_then(|entry| entry.queue.iter().position(|&a| a == agent))
    }

    /// Compute continuous exterior standoff wait point (`1.2 m` + `0.75 m * (rank - 1)`) outside `door`.
    #[inline]
    pub fn exterior_standoff_point(
        door: Point,
        outward_dir: [f32; 2],
        queue_rank: usize,
    ) -> [f32; 2] {
        let len = outward_dir[0].hypot(outward_dir[1]);
        let (ox, oz) = if len > 1e-4 {
            (outward_dir[0] / len, outward_dir[1] / len)
        } else {
            (0.0, 1.0)
        };
        let dist = Self::EXTERIOR_STANDOFF_M + 0.75 * queue_rank.saturating_sub(1) as f32;
        [door.x as f32 + ox * dist, door.y as f32 + oz * dist]
    }

    pub fn release_slot(&mut self, door: StoreyPosition, agent: AgentId) {
        if let Some(entry) = self.queues.get_mut(&door) {
            if entry.queue.front().copied() == Some(agent) {
                entry.queue.pop_front();
            } else {
                entry.queue.retain(|&a| a != agent);
            }
            entry.exiting_agents.retain(|a| *a != agent);
            entry.idle_ticks = 0;
        }
    }

    pub fn mark_opened_by_npc(&mut self, door: StoreyPosition) {
        let entry = self.queues.entry(door).or_default();
        entry.opened_by_npc = true;
        entry.idle_ticks = 0;
    }

    /// Remove stale queue entries for agents that are no longer alive or no longer
    /// within doorway approach range (`<= 2` tiles to accommodate `1.2 m` exterior standoff).
    pub fn prune_stale(&mut self, kinematics: &[AgentKinematic]) {
        self.prune_subset(kinematics, None, |_, _, _, _| true);
    }

    fn prune_subset(
        &mut self,
        kinematics: &[AgentKinematic],
        slots: Option<&[usize]>,
        mut keep: impl FnMut(usize, AgentId, &AgentKinematic, StoreyPosition) -> bool,
    ) {
        if self.queues.is_empty() {
            return;
        }
        self.queues.retain(|&door, state| {
            state.queue.retain(|id| {
                let agent = id.0 as usize;
                let local = slots.map_or(Some(agent), |indices| indices.binary_search(&agent).ok());
                let Some(index) = local else {
                    return false;
                };
                let Some(k) = kinematics.get(index) else {
                    return false;
                };
                if k.flags & FLAG_ALIVE == 0
                    || k.level != door.level
                    || k.flags & (FLAG_SEATED | FLAG_SLEEPING) != 0
                    || (k.pos_x == k.goal_x && k.pos_y == k.goal_y)
                {
                    return false;
                }
                let dist = k.pos_x.abs_diff(door.point.x) + k.pos_y.abs_diff(door.point.y);
                dist <= 2 && keep(index, *id, k, door)
            });
            state
                .exiting_agents
                .retain(|id| state.queue.iter().any(|q| *q == *id));
            !state.queue.is_empty() || state.opened_by_npc
        });
    }

    fn release_crossing(
        &mut self,
        agent: AgentId,
        from: StoreyPosition,
        to: StoreyPosition,
        mut doorway: impl FnMut(StoreyPosition, StoreyPosition) -> Option<DoorState>,
    ) {
        if let Some(door) = doorway(from, from) {
            self.release_slot(door.anchor, agent);
        }
        // An edge latch is clear as soon as the walker crosses it.
        // A tile threshold stays occupied until the walker steps off.
        if let Some(door) = doorway(from, to)
            && door.anchor != to
        {
            self.release_slot(door.anchor, agent);
        }
    }

    /// Politely return doorways that were opened by NPCs and are now empty & idle (`idle_ticks >= 2`).
    pub fn collect_polite_closes(
        &mut self,
        is_occupied: impl Fn(StoreyPosition) -> bool,
    ) -> Vec<StoreyPosition> {
        if self.queues.is_empty() {
            return Vec::new();
        }
        let mut to_close = Vec::new();
        self.queues.retain(|&door, state| {
            if state.queue.is_empty() && !is_occupied(door) {
                state.idle_ticks = state.idle_ticks.saturating_add(1);
                if state.opened_by_npc && state.idle_ticks >= 2 {
                    to_close.push(door);
                    return false;
                }
                state.idle_ticks < 8
            } else {
                state.idle_ticks = 0;
                true
            }
        });
        to_close
    }
}

/// Steering & collision resolver for dense corridors, twin doorways, and vehicle-NPC yielding.
/// Guarantees zero deadlocks via:
/// 1. Doorway FIFO slot queues + polite door closing;
/// 2. Pairwise opposing corridor swap-move (`A <-> B`);
/// 3. Sidestep / priority pass when blocked (`blocked_ticks >= 2`);
/// 4. Bidirectional vehicle-NPC yielding.
#[derive(Clone, Debug, Default)]
pub struct CrowdStepStats {
    pub moves: usize,
    pub swaps: usize,
    pub yields: usize,
    pub doors_opened: usize,
    pub doors_closed: usize,
}

#[inline(always)]
fn pack_storey_occ_key(pos: StoreyPosition) -> u64 {
    let kx = ((i64::from(pos.point.x) + (1_i64 << 24)) as u64) & 0x01FF_FFFF;
    let ky = ((i64::from(pos.point.y) + (1_i64 << 24)) as u64) & 0x01FF_FFFF;
    let kl = (pos.level as u8) as u64;
    (1_u64 << 63) | kx | (ky << 25) | (kl << 50)
}

#[inline(always)]
fn unpack_storey_occ_key(key: u64) -> StoreyPosition {
    let x = (((key & 0x01FF_FFFF) as i64) - (1_i64 << 24)) as i32;
    let y = ((((key >> 25) & 0x01FF_FFFF) as i64) - (1_i64 << 24)) as i32;
    let level = ((key >> 50) & 0xFF) as u8 as i8;
    StoreyPosition {
        point: Point::new(x, y),
        level,
    }
}

#[inline(always)]
fn first_probe(key: u64, shift: u32) -> usize {
    // The fields start 25 bits apart. Pack the fractional strides
    // 1/p, 1/p² (p³ = p + 1) and 1/φ into 25, 25 and 14 bits so one
    // multiply disperses a lattice without folding X into Y on diagonals.
    (key.wrapping_mul(0xc13f_a9c8_f086_e78d) >> shift) as usize
}

/// The lookup key, occupancy and line leader fit together in 16 bytes.
/// A zero key is never a packed position. A zero priority means unclaimed.
#[derive(Clone, Copy, Debug, Default)]
struct OccSlot {
    key: u64,
    first: u16,
    occupant_xor: u16,
    // A shard has up to 65,536 slots. A slot index fits in u16 but
    // counting everyone at one location needs a seventeenth bit.
    state: u32,
}

impl OccSlot {
    const PRIORITY: u32 = 1 << 17;

    fn count(self) -> u32 {
        self.state & (Self::PRIORITY - 1)
    }

    fn has_claim(self) -> bool {
        self.state >= Self::PRIORITY
    }
}

#[derive(Clone, Debug, Default)]
struct FlatTileOccTable {
    slots: Vec<OccSlot>,
}

impl FlatTileOccTable {
    fn prepare(&mut self, agent_count: usize) {
        let needed = (agent_count.saturating_mul(4)).max(256).next_power_of_two();
        // Each actor contributes at most one origin and one chosen
        // destination. Even with collisions, at least half the table is free.
        self.slots.clear();
        self.slots.resize(needed, OccSlot::default());
    }

    #[inline(always)]
    fn add_occupant(&mut self, pos: StoreyPosition, slot_idx: usize) -> u32 {
        let key = pack_storey_occ_key(pos);
        let slot = self.lookup(key);
        let entry = &mut self.slots[slot];
        // XOR identifies the last occupant regardless of departure order.
        entry.key = key;
        entry.occupant_xor ^= slot_idx as u16;
        entry.state += 1;
        slot as u32
    }

    #[inline(always)]
    fn lookup(&self, key: u64) -> usize {
        let mask = self.slots.len() - 1;
        let mut slot = first_probe(key, 64 - self.slots.len().trailing_zeros()) & mask;
        loop {
            let tag = self.slots[slot].key;
            if tag == 0 || tag == key {
                return slot;
            }
            slot = (slot + 1) & mask;
        }
    }

    #[inline(always)]
    fn decrement_at_slot(&mut self, slot: usize, slot_idx: usize) {
        let entry = &mut self.slots[slot];
        entry.occupant_xor ^= slot_idx as u16;
        entry.state -= 1;
    }

    #[inline(always)]
    fn get_key_slot(&self, key: u64) -> Option<(u32, usize, u32)> {
        let slot = self.lookup(key);
        let entry = self.slots[slot];
        (entry.count() != 0).then_some((slot as u32, entry.occupant_xor as usize, entry.count()))
    }

    #[inline(always)]
    fn slot_count(&self, slot: u32) -> u32 {
        self.slots[slot as usize].count()
    }

    #[inline(always)]
    fn set_slot_single(&mut self, slot: u32, slot_idx: usize) {
        let entry = &mut self.slots[slot as usize];
        entry.occupant_xor = slot_idx as u16;
        entry.state = 1;
    }

    #[inline(always)]
    fn contains_key(&self, key: u64) -> bool {
        self.get_key_slot(key).is_some()
    }

    #[inline(always)]
    fn contains(&self, pos: StoreyPosition) -> bool {
        self.contains_key(pack_storey_occ_key(pos))
    }
}

/// Reusable zero-heap-churn scratch buffers for [`step_crowd_movements_with_scratch`] (`v51` Crowd-4000 fast-path).
#[derive(Clone, Debug, Default)]
pub struct CrowdSteerScratch {
    tile_occ: FlatTileOccTable,
    home_occ_slot: Vec<u32>,
    desired_keys: Vec<u64>,
    may_hold_slot: Vec<bool>,
    moved_epoch: Vec<u32>,
    epoch: u32,
    active_movers: Vec<u32>,
    next_movers: Vec<u32>,
}

impl CrowdSteerScratch {
    pub fn with_capacity(agent_cap: usize) -> Self {
        let mut s = Self::default();
        s.tile_occ.prepare(agent_cap);
        s.home_occ_slot = vec![0; agent_cap];
        s.desired_keys = vec![0; agent_cap];
        s.may_hold_slot = Vec::with_capacity(agent_cap);
        s.moved_epoch = vec![0; agent_cap];
        s.active_movers = Vec::with_capacity(agent_cap);
        s.next_movers = Vec::with_capacity(agent_cap);
        s
    }

    /// A legal proposal lost the destination to another occupant.
    /// A denied latch or a failed clearance check never made a proposal.
    pub(crate) fn waiting_for_space(&self, index: usize) -> bool {
        self.desired_keys[index] != 0 && self.moved_epoch[index] != self.epoch
    }

    fn begin_proposals(&mut self, count: usize) {
        if self.home_occ_slot.len() < count {
            self.home_occ_slot.resize(count, 0);
        }
        if self.desired_keys.len() < count {
            self.desired_keys.resize(count, 0);
        }
        if self.moved_epoch.len() < count {
            self.moved_epoch.resize(count, 0);
        }
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.moved_epoch.fill(0);
            self.epoch = 1;
        }
        self.active_movers.clear();
        self.next_movers.clear();
    }

    /// Claim only after validating a move. A claim is not an occupant, so
    /// the remaining walkers see the unchanged start-of-minute positions.
    #[inline(always)]
    fn propose(&mut self, idx: usize, wait: u8, key: u64) {
        let slot = self.tile_occ.lookup(key);
        self.propose_at(idx, wait, key, slot);
    }

    #[inline(always)]
    fn propose_at(&mut self, idx: usize, wait: u8, key: u64, slot: usize) {
        self.desired_keys[idx] = key;
        self.active_movers.push(idx as u32);
        self.claim(idx, wait, key, slot);
    }

    #[inline(always)]
    fn claim(&mut self, idx: usize, wait: u8, key: u64, slot: usize) {
        let cell = &mut self.tile_occ.slots[slot];
        if cell.state == 0 {
            self.next_movers.push(slot as u32);
        }
        // Actor order breaks ties. Include zero-tick waits but reserve
        // zero priority for a place that no one requested.
        let priority = (u32::from(wait) + 1) * OccSlot::PRIORITY;
        if cell.state < priority {
            cell.key = key;
            cell.first = idx as u16;
            cell.state = cell.count() | priority;
        }
    }

    fn advance_free(&mut self, agents: &mut [AgentKinematic]) {
        if self.active_movers.len() == agents.len() {
            for (k, &key) in agents.iter_mut().zip(&self.desired_keys) {
                apply_move(k, unpack_storey_occ_key(key));
            }
            self.moved_epoch[..agents.len()].fill(self.epoch);
        } else {
            for &slot in &self.active_movers {
                let i = slot as usize;
                apply_move(&mut agents[i], unpack_storey_occ_key(self.desired_keys[i]));
                self.moved_epoch[i] = self.epoch;
            }
        }
    }

    /// Each admitted step competes for exactly one place, including
    /// vertical moves. A newly vacated place releases its own follower.
    /// Each person can move once, independent of crowd size or ID order.
    fn advance_lines(
        &mut self,
        kinematics: &mut [AgentKinematic],
        mut release: impl FnMut(usize, StoreyPosition, StoreyPosition),
    ) -> usize {
        let occ = &mut self.tile_occ;
        let mut n = 0;
        while let Some(target) = self.next_movers.pop() {
            let idx = occ.slots[target as usize].first as usize;
            debug_assert_ne!(self.moved_epoch[idx], self.epoch);
            debug_assert_eq!(occ.slot_count(target), 0);
            let from = self.home_occ_slot[idx];
            let k = &mut kinematics[idx];
            let to = unpack_storey_occ_key(self.desired_keys[idx]);
            if self.may_hold_slot[idx] {
                release(
                    idx,
                    StoreyPosition {
                        point: Point::new(k.pos_x, k.pos_y),
                        level: k.level,
                    },
                    to,
                );
            }
            occ.set_slot_single(target, idx);
            self.home_occ_slot[idx] = target;
            self.moved_epoch[idx] = self.epoch;
            apply_move(k, to);
            n += 1;

            occ.decrement_at_slot(from as usize, idx);
            if occ.slot_count(from) == 0 && occ.slots[from as usize].has_claim() {
                self.next_movers.push(from);
            }
        }
        if n == self.active_movers.len() {
            self.active_movers.clear();
        } else {
            self.active_movers
                .retain(|&id| self.moved_epoch[id as usize] != self.epoch);
        }
        n
    }

    /// After empty tiles and head-on pairs have cleared, a whole file
    /// can still be waiting on itself around a corner. In a component of
    /// single-occupant tiles each mover has at most one successor. Commit
    /// just the closed chain, keeping any queue feeding it in place.
    fn rotate_waiting_routes(
        &mut self,
        kinematics: &mut [AgentKinematic],
        mut release: impl FnMut(usize, StoreyPosition, StoreyPosition),
    ) -> usize {
        let epoch = self.epoch;
        let mut moves = 0;
        if self.active_movers.len() < 3 {
            return 0;
        }
        // Reuse the vacancy sweep's spare buffer for visitation marks.
        self.next_movers.clear();
        self.next_movers.resize(kinematics.len(), u32::MAX);
        for &start in &self.active_movers {
            let mut index = start as usize;
            while self.moved_epoch[index] != epoch
                && self.desired_keys[index] != 0
                && self.tile_occ.slot_count(self.home_occ_slot[index]) == 1
            {
                let mark = self.next_movers[index];
                if mark == start {
                    let first = index;
                    loop {
                        // Every edge was accepted individually above. Each
                        // destination still holds its original occupant up
                        // to the instant that occupant is visited here.
                        let key = self.desired_keys[index];
                        let (slot, next, _) = self
                            .tile_occ
                            .get_key_slot(key)
                            .expect("closed chain retains a destination");
                        let who = &mut kinematics[index];
                        let to = unpack_storey_occ_key(key);
                        if self.may_hold_slot[index] {
                            let from = StoreyPosition {
                                point: Point::new(who.pos_x, who.pos_y),
                                level: who.level,
                            };
                            release(index, from, to);
                        }
                        self.tile_occ.set_slot_single(slot, index);
                        self.home_occ_slot[index] = slot;
                        self.moved_epoch[index] = epoch;
                        apply_move(who, to);
                        moves += 1;
                        if next == first {
                            break;
                        }
                        index = next;
                    }
                    break;
                }
                if mark != u32::MAX {
                    break;
                }
                self.next_movers[index] = start;
                let Some((_, next, 1)) = self.tile_occ.get_key_slot(self.desired_keys[index])
                else {
                    break;
                };
                index = next;
            }
        }
        moves
    }

    /// Current heap capacity in bytes held by this scratch instance (`0` reallocation growth check).
    pub fn heap_capacity_bytes(&self) -> usize {
        self.tile_occ.slots.capacity() * std::mem::size_of::<OccSlot>()
            + self.home_occ_slot.capacity() * 4
            + self.may_hold_slot.capacity() * size_of::<bool>()
            + self.desired_keys.capacity() * 8
            + self.moved_epoch.capacity() * 4
            + self.active_movers.capacity() * 4
            + self.next_movers.capacity() * 4
    }
}

thread_local! {
    static DEFAULT_CROWD_SCRATCH: RefCell<CrowdSteerScratch> = RefCell::new(CrowdSteerScratch::default());
}

#[inline(always)]
fn sort4_candidates(c: &mut [(i64, usize, Point); 4], rot: usize) {
    let key = |e: &(i64, usize, Point)| (e.0, (e.1 + rot) & 3);
    if key(&c[0]) > key(&c[1]) {
        c.swap(0, 1);
    }
    if key(&c[2]) > key(&c[3]) {
        c.swap(2, 3);
    }
    if key(&c[0]) > key(&c[2]) {
        c.swap(0, 2);
    }
    if key(&c[1]) > key(&c[3]) {
        c.swap(1, 3);
    }
    if key(&c[1]) > key(&c[2]) {
        c.swap(1, 2);
    }
}

pub fn step_crowd_movements<F, D, O>(
    kinematics: &mut [AgentKinematic],
    doors: &mut DoorwayQueueManager,
    vehicle_tiles: &[Point],
    can_traverse: F,
    is_doorway: D,
    open_door: O,
    close_door: impl FnMut(StoreyPosition),
) -> CrowdStepStats
where
    F: FnMut(StoreyPosition, StoreyPosition) -> bool,
    D: FnMut(StoreyPosition) -> Option<bool>,
    O: FnMut(StoreyPosition) -> bool,
{
    DEFAULT_CROWD_SCRATCH.with(|cell| {
        if let Ok(mut scratch) = cell.try_borrow_mut() {
            step_crowd_movements_with_scratch(
                kinematics,
                doors,
                vehicle_tiles,
                &mut scratch,
                can_traverse,
                is_doorway,
                open_door,
                close_door,
            )
        } else {
            let mut fallback = CrowdSteerScratch::default();
            step_crowd_movements_with_scratch(
                kinematics,
                doors,
                vehicle_tiles,
                &mut fallback,
                can_traverse,
                is_doorway,
                open_door,
                close_door,
            )
        }
    })
}

/// Zero-allocation Tier-0 crowd steering, swap-move & doorway queue step using reusable [`CrowdSteerScratch`].
#[allow(clippy::too_many_arguments)]
pub fn step_crowd_movements_with_scratch<F, D, O>(
    kinematics: &mut [AgentKinematic],
    doors: &mut DoorwayQueueManager,
    vehicle_tiles: &[Point],
    scratch: &mut CrowdSteerScratch,
    mut can_traverse: F,
    mut is_doorway: D,
    mut open_door: O,
    close_door: impl FnMut(StoreyPosition),
) -> CrowdStepStats
where
    F: FnMut(StoreyPosition, StoreyPosition) -> bool,
    D: FnMut(StoreyPosition) -> Option<bool>, // Some(is_open) if doorway
    O: FnMut(StoreyPosition) -> bool,
{
    step_resident_movements(
        kinematics,
        None,
        doors,
        vehicle_tiles,
        scratch,
        None,
        |_| None,
        |_, from, to| can_traverse(from, to),
        |_, to| is_doorway(to).map(|open| DoorState { anchor: to, open }),
        |_, _, anchor| open_door(anchor),
        close_door,
    )
}

/// First and second choices among the two progress directions. Equal
/// scores see N,E,S,W on the first try, then W,N,E,S on the next.
#[inline(always)]
fn diagonal_steps(here: Point, dx: i32, dy: i32, wait: u8) -> (Point, Point) {
    let y_first = if wait == 0 {
        dy < 0 || dx < 0
    } else {
        dy < 0 && dx > 0
    };
    let x_step = Point::new(here.x + dx.signum(), here.y);
    let y_step = Point::new(here.x, here.y + dy.signum());
    if y_first {
        (y_step, x_step)
    } else {
        (x_step, y_step)
    }
}

/// A door can be on a partition between two rooms. Its persistent anchor
/// need not be the destination tile, especially on double doors.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DoorState {
    pub anchor: StoreyPosition,
    pub open: bool,
}

/// A route may cross a real stair flight. Its origin and destination
/// are validated together by the owner's movement plan.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RouteEdge {
    pub from: StoreyPosition,
    pub to: StoreyPosition,
    pub may_pass_idle: bool,
}

/// The local slice is dense. The optional ordered slot map keeps household
/// access and queue reservations tied to the original actor through LOD changes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_resident_movements(
    kinematics: &mut [AgentKinematic],
    slots: Option<&[usize]>,
    doors: &mut DoorwayQueueManager,
    vehicle_tiles: &[Point],
    scratch: &mut CrowdSteerScratch,
    controlled: Option<AgentId>,
    route: impl Fn(AgentId) -> Option<RouteEdge>,
    mut can_traverse: impl FnMut(AgentId, StoreyPosition, StoreyPosition) -> bool,
    mut doorway: impl FnMut(StoreyPosition, StoreyPosition) -> Option<DoorState>,
    mut open_door: impl FnMut(AgentId, StoreyPosition, StoreyPosition) -> bool,
    close_door: impl FnMut(StoreyPosition),
) -> CrowdStepStats {
    debug_assert!(
        slots
            .is_none_or(|ids| ids.len() == kinematics.len() && ids.windows(2).all(|p| p[0] < p[1]))
    );
    let actor = |idx: usize| AgentId(slots.map_or(idx, |ids| ids[idx]) as u32);
    let mut stats = CrowdStepStats::default();
    let count = kinematics.len();
    if count == 0 {
        return stats;
    }
    // Slots are local to this pass. A retained queue member or a
    // new applicant may need a release after moving. Other residents
    // need no additional door survey even in a busy building.
    scratch.may_hold_slot.clear();
    scratch.may_hold_slot.resize(count, false);
    doors.prune_subset(kinematics, slots, |index, id, k, door| {
        if Some(id) == controlled {
            return false;
        }
        let from = StoreyPosition {
            point: Point::new(k.pos_x, k.pos_y),
            level: k.level,
        };
        // A tile threshold remains occupied until the move succeeds. Its
        // previous entrant no longer needs priority for entering it. The
        // vacancy pass below can let the next person follow on that tick.
        if from == door && doorway(from, from).is_some_and(|d| d.anchor == door) {
            return false;
        }
        // A reserved leg can change while the walker is still within two
        // tiles. Do not let an abandoned request keep a live queue waiting.
        let goal = StoreyPosition {
            point: Point::new(k.goal_x, k.goal_y),
            level: k.level,
        };
        let next = route(id).map_or(goal, |edge| edge.to);
        if next.level != from.level {
            return false;
        }
        let keep = !crate::cardinal_neighbors(from.point, next.point)
            || doorway(from, next).is_some_and(|d| d.anchor == door);
        scratch.may_hold_slot[index] |= keep;
        keep
    });

    scratch.tile_occ.prepare(count);
    scratch.begin_proposals(count);

    for (idx, k) in kinematics.iter().enumerate() {
        if k.flags & FLAG_ALIVE != 0 {
            let pos = StoreyPosition {
                point: Point::new(k.pos_x, k.pos_y),
                level: k.level,
            };
            scratch.home_occ_slot[idx] = scratch.tile_occ.add_occupant(pos, idx);
        }
    }

    let has_vehicles = !vehicle_tiles.is_empty();

    // Compute desired next tile for each alive, unseated agent (ORCA / greedy cardinal + sidestep).
    for (idx, k) in kinematics.iter_mut().enumerate() {
        if k.flags & FLAG_ALIVE == 0 || Some(actor(idx)) == controlled {
            scratch.desired_keys[idx] = 0;
            continue;
        }
        if k.flags & (FLAG_SEATED | FLAG_SLEEPING) != 0 {
            scratch.desired_keys[idx] = 0;
            if k.pos_x != k.goal_x || k.pos_y != k.goal_y {
                k.blocked_ticks = k.blocked_ticks.saturating_add(1);
            } else {
                k.blocked_ticks = 0;
            }
            continue;
        }
        let here = Point::new(k.pos_x, k.pos_y);
        let goal = Point::new(k.goal_x, k.goal_y);
        if let Some(edge) = route(actor(idx))
            && edge.from.level != edge.to.level
        {
            // A stair can end at the same (x,y) on another floor, or
            // at the far end of a flight. Reserve its signed landing.
            if edge.from.point == here && edge.from.level == k.level && edge.to.point == goal {
                scratch.propose(idx, k.blocked_ticks, pack_storey_occ_key(edge.to));
            } else {
                scratch.desired_keys[idx] = 0;
            }
            continue;
        }
        if here == goal {
            scratch.desired_keys[idx] = 0;
            k.blocked_ticks = 0;
            continue;
        }
        let cur_pos = StoreyPosition {
            point: here,
            level: k.level,
        };
        let dx = goal.x - here.x;
        let dy = goal.y - here.y;

        // Exact zero-sort / minimal-probe fast-path for `k.blocked_ticks < 2` without vehicles:
        // when `k.blocked_ticks < 2`, `perp_bias == 0` and only strictly progress-making cardinal
        // neighbors (`md_next < md_here`) can ever be chosen or recorded as `fallback_key`.
        if k.blocked_ticks < 2 && !has_vehicles {
            if dx == 0 || dy == 0 {
                // Only one direction makes progress. Record the claim
                // directly, even when that place is currently occupied.
                let first_pt = if dy < 0 {
                    Point::new(here.x, here.y - 1)
                } else if dx > 0 {
                    Point::new(here.x + 1, here.y)
                } else if dy > 0 {
                    Point::new(here.x, here.y + 1)
                } else {
                    Point::new(here.x - 1, here.y)
                };
                if first_pt.in_bounds() {
                    let first_pos = StoreyPosition {
                        point: first_pt,
                        level: k.level,
                    };
                    if doorway(cur_pos, first_pos).is_none()
                        && can_traverse(actor(idx), cur_pos, first_pos)
                    {
                        let first_key = pack_storey_occ_key(first_pos);
                        scratch.propose(idx, k.blocked_ticks, first_key);
                        continue;
                    }
                }
            } else {
                let (p1, p2) = diagonal_steps(here, dx, dy, k.blocked_ticks);
                let pos1 = StoreyPosition {
                    point: p1,
                    level: k.level,
                };
                let pos2 = StoreyPosition {
                    point: p2,
                    level: k.level,
                };
                if p1.in_bounds()
                    && p2.in_bounds()
                    && doorway(cur_pos, pos1).is_none()
                    && doorway(cur_pos, pos2).is_none()
                    && can_traverse(actor(idx), cur_pos, pos1)
                    && can_traverse(actor(idx), cur_pos, pos2)
                {
                    let k1 = pack_storey_occ_key(pos1);
                    let first = scratch.tile_occ.lookup(k1);
                    let (pick, slot) = if scratch.tile_occ.slots[first].count() == 0 {
                        (k1, first)
                    } else {
                        let k2 = pack_storey_occ_key(pos2);
                        let second = scratch.tile_occ.lookup(k2);
                        if scratch.tile_occ.slots[second].count() == 0 {
                            (k2, second)
                        } else {
                            (k1, first)
                        }
                    };
                    scratch.propose_at(idx, k.blocked_ticks, pick, slot);
                    continue;
                }
            }
        }

        let md_here = i64::from(here.x.abs_diff(goal.x)) + i64::from(here.y.abs_diff(goal.y));

        // Rank cardinal neighbors by goal progress, rotating tie-break on blocked_ticks for ORCA sidestep.
        let mut candidates: [(i64, usize, Point); 4] = [
            (0, 0, Point::new(here.x + DIRS[0].0, here.y + DIRS[0].1)),
            (0, 1, Point::new(here.x + DIRS[1].0, here.y + DIRS[1].1)),
            (0, 2, Point::new(here.x + DIRS[2].0, here.y + DIRS[2].1)),
            (0, 3, Point::new(here.x + DIRS[3].0, here.y + DIRS[3].1)),
        ];
        for entry in &mut candidates {
            let p = entry.2;
            let md = i64::from(p.x.abs_diff(goal.x)) + i64::from(p.y.abs_diff(goal.y));
            let perp_bias = if k.blocked_ticks > 1
                && ((dx != 0 && p.x == here.x) || (dy != 0 && p.y == here.y))
            {
                -1
            } else {
                0
            };
            entry.0 = md * 4 + perp_bias;
        }
        sort4_candidates(&mut candidates, usize::from(k.blocked_ticks));

        let mut chosen_key: u64 = 0;
        let mut fallback_key: u64 = 0;
        for (_, _, next_pt) in candidates {
            if !next_pt.in_bounds() {
                continue;
            }
            let next_pos = StoreyPosition {
                point: next_pt,
                level: k.level,
            };
            if has_vehicles
                && k.flags & (FLAG_SEATED | FLAG_SLEEPING) == 0
                && k.level == 0
                && vehicle_tiles.contains(&next_pt)
            {
                stats.yields += 1;
                continue;
            }
            let md_next =
                i64::from(next_pt.x.abs_diff(goal.x)) + i64::from(next_pt.y.abs_diff(goal.y));
            let step_x = next_pt.x - here.x;
            let step_y = next_pt.y - here.y;
            let step_dot = step_x * dx + step_y * dy;
            if md_next >= md_here {
                // Prevent 1-tile dead-end ORCA ping-pong (especially when already adjacent `md_here == 1`
                // to an occupied goal): only sidestep perpendicular if it doesn't reverse previous velocity
                // and actually opens a forward tile toward `goal`.
                let reverses_vel = step_x * i32::from(k.vel_x) + step_y * i32::from(k.vel_y) < 0;
                let fwd_pt = if dx != 0 && dy == 0 {
                    Point::new(next_pt.x + dx.signum(), next_pt.y)
                } else {
                    Point::new(next_pt.x, next_pt.y + dy.signum())
                };
                let can_advance_past = md_here > 1
                    && fwd_pt.in_bounds()
                    && can_traverse(
                        actor(idx),
                        next_pos,
                        StoreyPosition {
                            point: fwd_pt,
                            level: k.level,
                        },
                    );
                if !(k.blocked_ticks >= 2
                    && step_dot >= 0
                    && fallback_key == 0
                    && !reverses_vel
                    && can_advance_past)
                {
                    continue;
                }
            }
            // A closed gate may itself be the only reason the edge is
            // impassable. Acquire its queue slot and ask the actor-aware latch
            // first, then revalidate the complete step against all obstacles.
            let agent_id = actor(idx);
            let gate = doorway(cur_pos, next_pos);
            if let Some(door) = gate {
                scratch.may_hold_slot[idx] = true;
                if !doors.request_slot(door.anchor, agent_id) {
                    continue;
                }
                if !door.open {
                    if !open_door(agent_id, cur_pos, door.anchor) {
                        doors.release_slot(door.anchor, agent_id);
                        continue;
                    }
                    doors.mark_opened_by_npc(door.anchor);
                    stats.doors_opened += 1;
                }
            }
            if !can_traverse(agent_id, cur_pos, next_pos) {
                if let Some(door) = gate {
                    doors.release_slot(door.anchor, agent_id);
                }
                continue;
            }
            let next_key = pack_storey_occ_key(next_pos);
            if !scratch.tile_occ.contains_key(next_key) {
                chosen_key = next_key;
                break;
            } else if fallback_key == 0 && md_next < md_here {
                fallback_key = next_key;
            }
        }
        let pick_key = if chosen_key != 0 {
            chosen_key
        } else {
            fallback_key
        };
        if pick_key != 0 {
            scratch.propose(idx, k.blocked_ticks, pick_key);
        } else {
            scratch.desired_keys[idx] = 0;
            k.blocked_ticks = k.blocked_ticks.saturating_add(1);
        }
    }
    resolve_claims(
        kinematics,
        doors,
        vehicle_tiles,
        scratch,
        controlled,
        actor,
        route,
        can_traverse,
        doorway,
        close_door,
        stats,
    )
}

/// Both the full terrain pass and the open ground pass hand their
/// unresolved proposals to the same queues in the same resident order.
#[allow(clippy::too_many_arguments)]
fn resolve_claims(
    kinematics: &mut [AgentKinematic],
    doors: &mut DoorwayQueueManager,
    vehicle_tiles: &[Point],
    scratch: &mut CrowdSteerScratch,
    controlled: Option<AgentId>,
    actor: impl Fn(usize) -> AgentId,
    route: impl Fn(AgentId) -> Option<RouteEdge>,
    mut can_traverse: impl FnMut(AgentId, StoreyPosition, StoreyPosition) -> bool,
    mut doorway: impl FnMut(StoreyPosition, StoreyPosition) -> Option<DoorState>,
    mut close_door: impl FnMut(StoreyPosition),
    mut stats: CrowdStepStats,
) -> CrowdStepStats {
    let epoch = scratch.epoch;
    let has_vehicles = !vehicle_tiles.is_empty();
    // Each distinct vacancy was pushed once, and every proposer
    // chose exactly one tile. Equal counts rule out ties, followers
    // and swaps. With no door timers awaiting occupancy we can
    // apply these moves directly and discard the old grid.
    if doors.queues.is_empty() && scratch.next_movers.len() == scratch.active_movers.len() {
        scratch.advance_free(kinematics);
        stats.moves += scratch.active_movers.len();
        return stats;
    }
    // Propagate each available space once through its waiting line.
    stats.moves += scratch.advance_lines(kinematics, |i, from, to| {
        doors.release_crossing(actor(i), from, to, &mut doorway);
    });

    // Pass 2: Corridor swap-move ONLY over remaining unmoved candidates in ascending `idx` order.
    for i in 0..scratch.active_movers.len() {
        let idx = scratch.active_movers[i] as usize;
        if scratch.moved_epoch[idx] == epoch
            || kinematics[idx].flags & FLAG_ALIVE == 0
            || kinematics[idx].flags & (FLAG_SEATED | FLAG_SLEEPING) != 0
        {
            continue;
        }
        let target_key = scratch.desired_keys[idx];
        if target_key == 0 {
            continue;
        }
        let Some((target_slot, other_idx, target_count)) =
            scratch.tile_occ.get_key_slot(target_key)
        else {
            continue;
        };
        if target_count != 1
            || scratch.moved_epoch[other_idx] == epoch
            || other_idx == idx
            || Some(actor(other_idx)) == controlled
            || kinematics[other_idx].flags & FLAG_ALIVE == 0
            || kinematics[other_idx].flags & (FLAG_SEATED | FLAG_SLEEPING) != 0
        {
            continue;
        }
        let here = StoreyPosition {
            point: Point::new(kinematics[idx].pos_x, kinematics[idx].pos_y),
            level: kinematics[idx].level,
        };
        let here_slot = scratch.home_occ_slot[idx];
        if scratch.tile_occ.slot_count(here_slot) != 1 {
            continue;
        }
        let here_key = pack_storey_occ_key(here);
        let target = unpack_storey_occ_key(target_key);
        if kinematics[other_idx].pos_x != target.point.x
            || kinematics[other_idx].pos_y != target.point.y
            || kinematics[other_idx].level != target.level
        {
            continue;
        }
        let here_door = doorway(target, here);
        let target_door = doorway(here, target);
        if here_door.is_some_and(|d| !d.open) || target_door.is_some_and(|d| !d.open) {
            continue;
        }
        if has_vehicles
            && kinematics[other_idx].flags & (FLAG_SEATED | FLAG_SLEEPING) == 0
            && kinematics[other_idx].level == 0
            && vehicle_tiles.contains(&here.point)
        {
            continue;
        }
        let step_dx = target.point.x - here.point.x;
        let step_dy = target.point.y - here.point.y;
        let other_goal_dx = kinematics[other_idx].goal_x - kinematics[other_idx].pos_x;
        let other_goal_dy = kinematics[other_idx].goal_y - kinematics[other_idx].pos_y;
        let opposing_goals = step_dx * other_goal_dx + step_dy * other_goal_dy < 0;

        let other_wants_here = scratch.desired_keys[other_idx] == here_key;
        let other_idle_at_goal = scratch.desired_keys[other_idx] == 0
            && kinematics[other_idx].pos_x == kinematics[other_idx].goal_x
            && kinematics[other_idx].pos_y == kinematics[other_idx].goal_y;
        // A reserved route has already waited and tried a detour before
        // asking to pass. Its one-step goal can reset between slices. For
        // unplanned travel, require a prior wait and a goal past this tile.
        let can_pass = route(actor(idx)).map_or_else(
            || {
                kinematics[idx].blocked_ticks > 0
                    && step_dx * (kinematics[idx].goal_x - target.point.x)
                        + step_dy * (kinematics[idx].goal_y - target.point.y)
                        > 0
            },
            |edge| edge.may_pass_idle,
        );
        let allow_idle_swap = other_idle_at_goal
            && route(actor(other_idx)).is_none()
            && can_pass
            && here_door.is_none()
            && target_door.is_none();
        // A queued resident may only take the reverse edge they actually
        // planned. Another resident's request is never authority to move
        // them onto a different floor or through an unrequested door.
        let other_is_walking_back = opposing_goals
            && route(actor(other_idx)).is_none_or(|e| e.from == target && e.to == here);
        let allowed = if target.level != here.level {
            other_wants_here
                && route(actor(other_idx))
                    .is_some_and(|edge| edge.from == target && edge.to == here)
        } else {
            (other_wants_here || other_is_walking_back || allow_idle_swap)
                && can_traverse(actor(idx), here, target)
                && can_traverse(actor(other_idx), target, here)
        };
        if allowed {
            if let Some(door) = here_door {
                doors.release_slot(door.anchor, actor(idx));
            }
            if let Some(door) = target_door {
                doors.release_slot(door.anchor, actor(other_idx));
            }
            scratch.tile_occ.set_slot_single(target_slot, idx);
            scratch.tile_occ.set_slot_single(here_slot, other_idx);
            scratch.home_occ_slot[idx] = target_slot;
            scratch.home_occ_slot[other_idx] = here_slot;
            apply_move(&mut kinematics[idx], target);
            apply_move(&mut kinematics[other_idx], here);
            scratch.moved_epoch[idx] = epoch;
            scratch.moved_epoch[other_idx] = epoch;
            stats.swaps += 1;
        }
    }

    // Pass 3: Increment `blocked_ticks` ONLY for remaining unmoved candidates in `active_movers`
    // (arrived, seated, and zero-candidate agents were already updated in-place during Loop 2!).
    stats.moves += scratch.rotate_waiting_routes(kinematics, |i, from, to| {
        doors.release_crossing(actor(i), from, to, &mut doorway);
    });
    for &raw_idx in &scratch.active_movers {
        let idx = raw_idx as usize;
        if scratch.moved_epoch[idx] != epoch {
            let k = &mut kinematics[idx];
            if (k.flags & FLAG_ALIVE) != 0 && (k.pos_x != k.goal_x || k.pos_y != k.goal_y) {
                k.blocked_ticks = k.blocked_ticks.saturating_add(1);
            }
        }
    }

    // Pass 4: Polite door closing behind NPCs once doorway and FIFO queue clear.
    for door in doors.collect_polite_closes(|pos| scratch.tile_occ.contains(pos)) {
        close_door(door);
        stats.doors_closed += 1;
    }

    stats
}

#[inline]
fn apply_move(k: &mut AgentKinematic, target: StoreyPosition) {
    if target.level != k.level {
        k.pos_x = target.point.x;
        k.pos_y = target.point.y;
        k.level = target.level;
        k.sub_x = 0;
        k.sub_y = 0;
        k.vel_x = 0;
        k.vel_y = 0;
        k.blocked_ticks = 0;
        return;
    }
    let dx = target.point.x - k.pos_x;
    let dy = target.point.y - k.pos_y;
    k.facing = match (dx, dy) {
        (0, -1) => 0,
        (1, 0) => 1,
        (0, 1) => 2,
        (-1, 0) => 3,
        _ => k.facing,
    };
    k.vel_x = (dx as i16) * 100;
    k.vel_y = (dy as i16) * 100;
    k.pos_x = target.point.x;
    k.pos_y = target.point.y;
    k.level = target.level;
    k.blocked_ticks = 0;
}

/// Check bidirectional vehicle-NPC yielding: returns `true` if the vehicle should hold
/// for any awake ground-level pedestrian (including walkers with `FLAG_IN_TRANSIT` set!)
/// ahead on `vehicle_next_cells`, and `false` if clear.
#[inline]
pub fn vehicle_should_yield_to_pedestrians(
    vehicle_next_cells: &[Point],
    kinematics: &[AgentKinematic],
) -> bool {
    kinematics.iter().any(|k| {
        k.flags & FLAG_ALIVE != 0
            && k.flags & (FLAG_SEATED | FLAG_SLEEPING) == 0
            && k.level == 0
            && vehicle_next_cells.contains(&Point::new(k.pos_x, k.pos_y))
    })
}

/// Check bidirectional vehicle-NPC yielding across both direct vehicle cells AND any
/// `CrosswalkZone2D` overlapping or bordering `vehicle_next_cells`.
#[inline]
pub fn vehicle_should_yield_on_crosswalks(
    vehicle_next_cells: &[Point],
    crosswalks: &[CrosswalkZone2D],
    kinematics: &[AgentKinematic],
) -> bool {
    if vehicle_should_yield_to_pedestrians(vehicle_next_cells, kinematics) {
        return true;
    }
    if crosswalks.is_empty() || vehicle_next_cells.is_empty() {
        return false;
    }
    for &cw in crosswalks {
        let vehicle_approaching_cw = vehicle_next_cells
            .iter()
            .any(|pt| cw.contains(f64::from(pt.x), f64::from(pt.y), 1.5));
        if !vehicle_approaching_cw {
            continue;
        }
        let ped_on_crosswalk = kinematics.iter().any(|k| {
            if k.flags & FLAG_ALIVE == 0
                || k.flags & (FLAG_SEATED | FLAG_SLEEPING) != 0
                || k.level != 0
            {
                return false;
            }
            let pos = kinematic_world_pos_2d(k);
            cw.contains(f64::from(pos[0]), f64::from(pos[1]), 0.35)
        });
        if ped_on_crosswalk {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::FLAG_IN_TRANSIT;
    use worldgen::RoadTier;

    #[test]
    fn a_changed_route_and_a_refused_latch_cede_the_front_without_granting_access() {
        use std::cell::Cell;

        for level in [-1, 0, 4] {
            let at = |x, y| StoreyPosition {
                point: Point::new(x, y),
                level,
            };
            let door = at(0, 0);
            let queue = [AgentId(4), AgentId(24), AgentId(38)];
            let steps = [(at(-1, 0), at(-2, 0)), (at(0, -1), door), (at(1, 0), door)];
            let mut local = steps.map(|(from, to)| AgentKinematic {
                flags: FLAG_ALIVE | FLAG_IN_TRANSIT,
                pos_x: from.point.x,
                pos_y: from.point.y,
                goal_x: to.point.x,
                goal_y: to.point.y,
                level,
                ..Default::default()
            });
            let mut gates = DoorwayQueueManager::default();
            for id in queue {
                gates.request_slot(door, id);
            }
            let index = |id| {
                queue
                    .iter()
                    .position(|&x| x == id)
                    .expect("registered actor")
            };
            let opened = Cell::new(false);
            let mut requests = Vec::new();
            let stats = step_resident_movements(
                &mut local,
                Some(&[4, 24, 38]),
                &mut gates,
                &[],
                &mut CrowdSteerScratch::default(),
                None,
                |id| {
                    let (from, to) = steps[index(id)];
                    Some(RouteEdge {
                        from,
                        to,
                        may_pass_idle: false,
                    })
                },
                |id, from, to| id != queue[1] && steps[index(id)] == (from, to),
                |from, to| {
                    assert_ne!(
                        (from, to),
                        (steps[0].0, steps[0].0),
                        "the former applicant already left the queue"
                    );
                    (to == door).then_some(DoorState {
                        anchor: door,
                        open: opened.get(),
                    })
                },
                |id, _, at| {
                    assert_eq!(at, door);
                    requests.push(id);
                    opened.set(id == queue[2]);
                    opened.get()
                },
                |_| panic!("occupied threshold"),
            );
            assert_eq!(stats.moves, 2);
            assert_eq!(stats.doors_opened, 1);
            assert_eq!(requests, [queue[1], queue[2]]);
            assert_eq!(gates.queue_position(door, queue[0]), None);
            assert_eq!(gates.queue_position(door, queue[1]), None);
            assert_eq!(gates.queue_position(door, queue[2]), Some(0));
            assert_eq!(
                local.map(|k| at(k.pos_x, k.pos_y)),
                [steps[0].1, steps[1].0, door]
            );
        }
    }

    #[test]
    fn vacancy_reaches_the_back_of_a_line_in_one_minute_at_any_crowd_size() {
        let mut scratch = CrowdSteerScratch::with_capacity(4096);
        let bytes = scratch.heap_capacity_bytes();
        for (count, level) in [(9, -1), (256, 0), (257, 7), (4096, 1)] {
            for reverse in [false, true] {
                let mut line: Vec<_> = (0..count)
                    .map(|x| AgentKinematic {
                        flags: FLAG_ALIVE,
                        pos_x: x,
                        pos_y: 4,
                        goal_x: x + 1,
                        goal_y: 4,
                        level,
                        ..Default::default()
                    })
                    .collect();
                if reverse {
                    line.reverse();
                }
                let mut step = |line: &mut [AgentKinematic]| {
                    step_resident_movements(
                        line,
                        None,
                        &mut DoorwayQueueManager::default(),
                        &[],
                        &mut scratch,
                        None,
                        |_| None,
                        |_, _, _| true,
                        |_, _| None,
                        |_, _, _| false,
                        |_| {},
                    )
                };
                let stats = step(&mut line);
                assert_eq!(stats.moves, count as usize, "{count} {level} {reverse}");
                assert!(line.iter().all(|k| k.pos_x == k.goal_x && k.level == level));

                // Fan out into empty cells. Then move only alternating
                // residents, reusing the same buffers after a crowded step.
                for (i, k) in line.iter_mut().enumerate() {
                    k.goal_y += if i % 2 == 0 { 1 } else { -1 };
                }
                assert_eq!(step(&mut line).moves, line.len());
                for k in line.iter_mut().step_by(2) {
                    k.goal_y += 1;
                }
                assert_eq!(step(&mut line).moves, line.len().div_ceil(2));
                for (i, k) in line.iter().enumerate() {
                    assert_eq!((k.pos_y, k.level), (k.goal_y, level));
                    assert!(!scratch.waiting_for_space(i));
                }
                assert_eq!(scratch.heap_capacity_bytes(), bytes);
            }
        }
    }

    #[test]
    fn older_wait_wins_a_merge_and_a_shared_cell_is_vacant_only_after_the_last_exit() {
        let walker = |x, y, dx, dy, wait| AgentKinematic {
            flags: FLAG_ALIVE,
            pos_x: x,
            pos_y: y,
            goal_x: x + dx,
            goal_y: y + dy,
            blocked_ticks: wait,
            ..Default::default()
        };
        for locked in [false, true] {
            let mut line = [
                walker(-1, 0, 1, 0, 0),
                walker(0, -1, 0, 1, u8::MAX),
                walker(0, 0, 1, 0, 1),
                walker(0, 0, 0, 1, 0),
                walker(0, -2, 0, 1, 1),
            ];
            let stats = step_resident_movements(
                &mut line,
                None,
                &mut DoorwayQueueManager::default(),
                &[],
                &mut CrowdSteerScratch::default(),
                None,
                |_| None,
                |id, _, _| !locked || id != AgentId(3),
                |_, _| None,
                |_, _, _| false,
                |_| {},
            );
            assert_eq!(stats.moves, if locked { 1 } else { 4 });
            assert_eq!(line[0].pos_x, -1);
            assert_eq!(line[1].pos_y, if locked { -1 } else { 0 });
            assert_eq!(line[4].pos_y, if locked { -2 } else { -1 });
        }
    }

    #[test]
    fn departures_keep_the_remaining_occupant_identifiable() {
        let mut grid = FlatTileOccTable::default();
        grid.prepare(crate::agents::MAX_SIM_AGENTS);
        let at = StoreyPosition {
            point: Point::new(-333, 944),
            level: -1,
        };
        let slot = grid.add_occupant(at, 0);
        for id in 1..crate::agents::MAX_SIM_AGENTS {
            assert_eq!(grid.add_occupant(at, id), slot);
        }
        assert_eq!(grid.slot_count(slot), 65_536);
        for id in 0..crate::agents::MAX_SIM_AGENTS - 1 {
            grid.decrement_at_slot(slot as usize, id);
        }
        assert_eq!(
            grid.get_key_slot(pack_storey_occ_key(at)),
            Some((slot, 65_535, 1))
        );
    }

    #[test]
    fn a_closed_chain_moves_once_and_a_feeding_queue_waits() {
        let mut queue = DoorwayQueueManager::default();
        let actor = |x, y, u, v| AgentKinematic {
            pos_x: x,
            pos_y: y,
            goal_x: u,
            goal_y: v,
            flags: FLAG_ALIVE,
            ..Default::default()
        };
        let mut walkers = [
            actor(-1, 0, 0, 0),
            actor(0, 0, 1, 0),
            actor(1, 0, 1, 1),
            actor(1, 1, 0, 1),
            actor(0, 1, 0, 0),
        ];
        let result = step_crowd_movements(
            &mut walkers,
            &mut queue,
            &[],
            |_, _| true,
            |_| None,
            |_| false,
            |_| {},
        );
        assert_eq!((result.moves, result.swaps), (4, 0));
        assert_eq!(walkers[0].pos_x, -1);
        for w in &walkers[1..] {
            assert_eq!((w.pos_x, w.pos_y), (w.goal_x, w.goal_y));
        }
    }

    #[test]
    fn walking_npc_with_flag_in_transit_yields_to_vehicle_and_triggers_crosswalk_yield() {
        let walker = AgentKinematic {
            pos_x: 5,
            pos_y: 5,
            goal_x: 7,
            goal_y: 5,
            level: 0,
            flags: FLAG_ALIVE | FLAG_IN_TRANSIT,
            ..Default::default()
        };
        let mut kins = vec![walker];
        let mut doors = DoorwayQueueManager::default();
        let vehicle_tiles = [Point::new(6, 5)];

        // Walking NPC with FLAG_IN_TRANSIT MUST yield instead of stepping into vehicle tile (6, 5).
        let stats = step_crowd_movements(
            &mut kins,
            &mut doors,
            &vehicle_tiles,
            |_, _| true,
            |_| None,
            |_| false,
            |_| {},
        );
        assert!(
            stats.yields >= 1,
            "walking NPC (FLAG_IN_TRANSIT set) must yield to vehicle tiles"
        );
        assert_ne!((kins[0].pos_x, kins[0].pos_y), (6, 5));

        // Vehicle approaching tile (5, 5) MUST yield to walking pedestrian (FLAG_IN_TRANSIT set).
        assert!(vehicle_should_yield_to_pedestrians(
            &[Point::new(5, 5)],
            &[walker]
        ));

        // Vehicle approaching crosswalk at (5, 5) yields to pedestrian standing at (5.0, 6.0) on crosswalk.
        let cw = CrosswalkZone2D {
            id: 1,
            edge_id: 2,
            center: [5.0, 5.5],
            across_dir: [0.0, 1.0],
            along_dir: [1.0, 0.0],
            half_width_across_m: 3.0,
            half_depth_along_m: 1.8,
            road_tier: RoadTier::Collector,
        };
        let crossing_ped = AgentKinematic {
            pos_x: 5,
            pos_y: 6,
            level: 0,
            flags: FLAG_ALIVE | FLAG_IN_TRANSIT,
            ..Default::default()
        };
        assert!(vehicle_should_yield_on_crosswalks(
            &[Point::new(4, 5)],
            &[cw],
            &[crossing_ped]
        ));
    }

    #[test]
    fn a_working_position_is_not_an_idle_swap_until_released() {
        let spot = |x| StoreyPosition {
            point: Point::new(x, 8),
            level: 0,
        };
        let approach = spot(8);
        let seat = spot(9);
        let mut agents = [
            AgentKinematic {
                pos_x: 8,
                pos_y: 8,
                goal_x: 9,
                goal_y: 8,
                flags: FLAG_ALIVE | FLAG_IN_TRANSIT,
                blocked_ticks: 2,
                ..Default::default()
            },
            AgentKinematic {
                pos_x: 9,
                pos_y: 8,
                goal_x: 9,
                goal_y: 8,
                flags: FLAG_ALIVE,
                ..Default::default()
            },
        ];
        let mut doors = DoorwayQueueManager::default();
        let mut scratch = CrowdSteerScratch::default();
        for held in [true, true, false] {
            let stats = step_resident_movements(
                &mut agents,
                None,
                &mut doors,
                &[],
                &mut scratch,
                None,
                |id| {
                    if id.0 == 0 {
                        Some(RouteEdge {
                            from: approach,
                            to: seat,
                            may_pass_idle: true,
                        })
                    } else {
                        held.then_some(RouteEdge {
                            from: seat,
                            to: seat,
                            may_pass_idle: false,
                        })
                    }
                },
                |_, a, b| a.point.y == 8 && b.point.y == 8,
                |_, _| None,
                |_, _, _| false,
                |_| {},
            );
            assert_eq!(agents[1].pos_x, if held { 9 } else { 8 });
            assert_eq!(agents[0].pos_x, if held { 8 } else { 9 });
            assert_eq!(stats.swaps, usize::from(!held));
        }
    }

    #[test]
    fn doorway_queue_prioritizes_exiting_before_entering_with_1_2m_standoff() {
        let mut doors = DoorwayQueueManager::default();
        let door = StoreyPosition {
            point: Point::new(10, 10),
            level: 0,
        };
        let enter_a = AgentId(1);
        let enter_b = AgentId(2);
        let exit_c = AgentId(3);

        assert!(doors.request_slot_prioritized(door, enter_a, false));
        assert!(!doors.request_slot_prioritized(door, enter_b, false));
        // Exiting agent preempts waiting entering agents cleanly!
        assert!(doors.request_slot_prioritized(door, exit_c, true));
        assert_eq!(doors.queue_position(door, exit_c), Some(0));
        assert_eq!(doors.queue_position(door, enter_a), Some(1));
        assert_eq!(doors.queue_position(door, enter_b), Some(2));

        let standoff_1 = DoorwayQueueManager::exterior_standoff_point(door.point, [0.0, -1.0], 1);
        assert!((standoff_1[1] - (10.0 - 1.2)).abs() < 1e-4);
        let standoff_2 = DoorwayQueueManager::exterior_standoff_point(door.point, [0.0, -1.0], 2);
        assert!((standoff_2[1] - (10.0 - 1.95)).abs() < 1e-4);

        doors.release_slot(door, exit_c);
        assert_eq!(doors.queue_position(door, enter_a), Some(0));
    }
}
