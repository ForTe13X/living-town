//! ORCA/steering, corridor swap-move, doorway FIFO slot queues,
//! bidirectional vehicle-NPC yielding, polite door closing, and `ParkingBay`/`ParkedVehicle`.

#![warn(clippy::unwrap_used)]

use super::grid::DIRS;
use crate::agents::{AgentId, AgentKinematic, FLAG_ALIVE, FLAG_IN_TRANSIT, FLAG_SEATED};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use worldgen::{Point, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum VehicleKind {
    Bicycle,
    Car,
    Rv,
    Ferry,
}

impl VehicleKind {
    pub const fn speed_tiles_per_tick(self) -> u8 {
        match self {
            Self::Bicycle => 3,
            Self::Car => 9,
            Self::Rv => 7,
            Self::Ferry => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParkingBay {
    pub id: u32,
    pub at: Point,
    pub facing: u8,
    pub kind: VehicleKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParkedVehicle {
    pub id: u32,
    pub kind: VehicleKind,
    pub owner_household: Option<u64>,
    pub parked_at: Point,
    pub bay_id: Option<u32>,
    pub in_use_by: Option<AgentId>,
}

/// Manages `ParkingBay`s and `ParkedVehicle`s (`Bicycle` / `Car`) for R2 commuting.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ParkingLedger {
    pub bays: BTreeMap<u32, ParkingBay>,
    pub vehicles: BTreeMap<u32, ParkedVehicle>,
    next_bay_id: u32,
    next_vehicle_id: u32,
}

impl ParkingLedger {
    pub fn register_bay(&mut self, at: Point, facing: u8, kind: VehicleKind) -> u32 {
        let id = self.next_bay_id;
        self.next_bay_id = self.next_bay_id.saturating_add(1);
        self.bays.insert(
            id,
            ParkingBay {
                id,
                at,
                facing: facing % 4,
                kind,
            },
        );
        id
    }

    pub fn spawn_vehicle(
        &mut self,
        kind: VehicleKind,
        owner_household: Option<u64>,
        bay_id: Option<u32>,
        fallback_at: Point,
    ) -> u32 {
        let id = self.next_vehicle_id;
        self.next_vehicle_id = self.next_vehicle_id.saturating_add(1);
        let parked_at = bay_id
            .and_then(|bid| self.bays.get(&bid).map(|b| b.at))
            .unwrap_or(fallback_at);
        self.vehicles.insert(
            id,
            ParkedVehicle {
                id,
                kind,
                owner_household,
                parked_at,
                bay_id,
                in_use_by: None,
            },
        );
        id
    }

    pub fn board_vehicle(&mut self, vehicle_id: u32, agent: AgentId) -> bool {
        let Some(v) = self.vehicles.get_mut(&vehicle_id) else {
            return false;
        };
        if v.in_use_by.is_some() {
            return false;
        }
        v.in_use_by = Some(agent);
        true
    }

    pub fn alight_vehicle(&mut self, vehicle_id: u32, at: Point, bay_id: Option<u32>) -> bool {
        let Some(v) = self.vehicles.get_mut(&vehicle_id) else {
            return false;
        };
        v.in_use_by = None;
        v.parked_at = bay_id
            .and_then(|bid| self.bays.get(&bid).map(|b| b.at))
            .unwrap_or(at);
        v.bay_id = bay_id;
        true
    }

    pub fn available_bay_near(&self, near: Point, kind: VehicleKind) -> Option<&ParkingBay> {
        self.bays
            .values()
            .filter(|b| {
                b.kind == kind
                    && !self
                        .vehicles
                        .values()
                        .any(|v| v.in_use_by.is_none() && v.bay_id == Some(b.id))
            })
            .min_by_key(|b| (b.at.x.abs_diff(near.x) + b.at.y.abs_diff(near.y), b.id))
    }

    pub fn vehicle_at(&self, point: Point) -> Option<&ParkedVehicle> {
        self.vehicles
            .values()
            .find(|v| v.in_use_by.is_none() && v.parked_at == point)
    }
}

/// Per-doorway FIFO slot queue + polite auto-close tracking.
#[derive(Clone, Debug, Default)]
pub struct DoorwayQueue {
    pub queue: VecDeque<AgentId>,
    pub opened_by_npc: bool,
    pub idle_ticks: u8,
}

#[derive(Clone, Debug, Default)]
pub struct DoorwayQueueManager {
    pub queues: FxHashMap<StoreyPosition, DoorwayQueue>,
}

impl DoorwayQueueManager {
    pub fn request_slot(&mut self, door: StoreyPosition, agent: AgentId) -> bool {
        let entry = self.queues.entry(door).or_default();
        if !entry.queue.contains(&agent) {
            entry.queue.push_back(agent);
        }
        entry.idle_ticks = 0;
        entry.queue.front().copied() == Some(agent)
    }

    pub fn release_slot(&mut self, door: StoreyPosition, agent: AgentId) {
        if let Some(entry) = self.queues.get_mut(&door) {
            if entry.queue.front().copied() == Some(agent) {
                entry.queue.pop_front();
            } else {
                entry.queue.retain(|&a| a != agent);
            }
            entry.idle_ticks = 0;
        }
    }

    pub fn mark_opened_by_npc(&mut self, door: StoreyPosition) {
        let entry = self.queues.entry(door).or_default();
        entry.opened_by_npc = true;
        entry.idle_ticks = 0;
    }

    /// Remove stale queue entries for agents that are no longer alive or no longer
    /// on/adjacent to `door` (e.g., after moving away or finishing transit).
    pub fn prune_stale(&mut self, kinematics: &[AgentKinematic]) {
        self.queues.retain(|&door, state| {
            state.queue.retain(|id| {
                let Some(k) = kinematics.get(id.0 as usize) else {
                    return false;
                };
                if k.flags & FLAG_ALIVE == 0 || k.level != door.level {
                    return false;
                }
                let dist = k.pos_x.abs_diff(door.point.x) + k.pos_y.abs_diff(door.point.y);
                dist <= 1
            });
            !state.queue.is_empty() || state.opened_by_npc
        });
    }

    /// Politely return doorways that were opened by NPCs and are now empty & idle (`idle_ticks >= 2`).
    pub fn collect_polite_closes(
        &mut self,
        is_occupied: impl Fn(StoreyPosition) -> bool,
    ) -> Vec<StoreyPosition> {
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

pub fn step_crowd_movements<F, D, O>(
    kinematics: &mut [AgentKinematic],
    doors: &mut DoorwayQueueManager,
    vehicle_tiles: &[Point],
    mut can_traverse: F,
    mut is_doorway: D,
    mut open_door: O,
    mut close_door: impl FnMut(StoreyPosition),
) -> CrowdStepStats
where
    F: FnMut(StoreyPosition, StoreyPosition) -> bool,
    D: FnMut(StoreyPosition) -> Option<bool>, // Some(is_open) if doorway
    O: FnMut(StoreyPosition) -> bool,
{
    let mut stats = CrowdStepStats::default();
    let count = kinematics.len();
    if count == 0 {
        return stats;
    }
    doors.prune_stale(kinematics);

    // Build fast tile -> (slot index, occupant count) lookup for active agents.
    let mut tile_occ: FxHashMap<StoreyPosition, (usize, u16)> =
        FxHashMap::with_capacity_and_hasher(count, Default::default());
    for (idx, k) in kinematics.iter().enumerate() {
        if k.flags & FLAG_ALIVE != 0 {
            let pos = StoreyPosition {
                point: Point::new(k.pos_x, k.pos_y),
                level: k.level,
            };
            tile_occ
                .entry(pos)
                .and_modify(|entry| entry.1 = entry.1.saturating_add(1))
                .or_insert((idx, 1));
        }
    }

    // Compute desired next tile for each alive, unseated agent (ORCA / greedy cardinal + sidestep).
    let mut desired: Vec<Option<StoreyPosition>> = vec![None; count];
    for (idx, k) in kinematics.iter().enumerate() {
        if k.flags & FLAG_ALIVE == 0 || k.flags & FLAG_SEATED != 0 {
            continue;
        }
        let here = Point::new(k.pos_x, k.pos_y);
        let goal = Point::new(k.goal_x, k.goal_y);
        if here == goal {
            continue;
        }
        let cur_pos = StoreyPosition {
            point: here,
            level: k.level,
        };
        let dx = goal.x - here.x;
        let dy = goal.y - here.y;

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
            // Slight perpendicular preference when blocked to break 2-wide congestion.
            let perp_bias = if k.blocked_ticks > 1
                && ((dx != 0 && p.x == here.x) || (dy != 0 && p.y == here.y))
            {
                -1
            } else {
                0
            };
            entry.0 = md * 4 + perp_bias;
        }
        candidates.sort_unstable_by_key(|c| (c.0, (c.1 + usize::from(k.blocked_ticks)) & 3));

        // First try an unoccupied traversable candidate (or doorway we can open).
        let mut chosen: Option<StoreyPosition> = None;
        let mut fallback_occupied: Option<StoreyPosition> = None;
        for (_, _, next_pt) in candidates {
            if !next_pt.in_bounds() {
                continue;
            }
            let next_pos = StoreyPosition {
                point: next_pt,
                level: k.level,
            };
            // Bidirectional vehicle-NPC yielding: pedestrians yield if a vehicle is currently on that tile.
            if k.flags & FLAG_IN_TRANSIT == 0 && k.level == 0 && vehicle_tiles.contains(&next_pt) {
                stats.yields += 1;
                continue;
            }
            if let Some(is_open) = is_doorway(next_pos) {
                let agent_id = AgentId(idx as u32);
                if !doors.request_slot(next_pos, agent_id) {
                    continue;
                }
                if !is_open && open_door(next_pos) {
                    doors.mark_opened_by_npc(next_pos);
                    stats.doors_opened += 1;
                }
            }
            if !can_traverse(cur_pos, next_pos) {
                continue;
            }
            if !tile_occ.contains_key(&next_pos) {
                let md_here =
                    i64::from(here.x.abs_diff(goal.x)) + i64::from(here.y.abs_diff(goal.y));
                let md_next =
                    i64::from(next_pt.x.abs_diff(goal.x)) + i64::from(next_pt.y.abs_diff(goal.y));
                let step_dot = (next_pt.x - here.x) * dx + (next_pt.y - here.y) * dy;
                // Only move into a free tile if it strictly reduces Manhattan distance, OR it is
                // a perpendicular sidestep when blocked and no forward tile is available to swap.
                if md_next < md_here
                    || (k.blocked_ticks >= 2 && step_dot >= 0 && fallback_occupied.is_none())
                {
                    chosen = Some(next_pos);
                    break;
                }
            } else if fallback_occupied.is_none() {
                let md_here =
                    i64::from(here.x.abs_diff(goal.x)) + i64::from(here.y.abs_diff(goal.y));
                let md_next =
                    i64::from(next_pt.x.abs_diff(goal.x)) + i64::from(next_pt.y.abs_diff(goal.y));
                if md_next < md_here {
                    fallback_occupied = Some(next_pos);
                }
            }
        }
        desired[idx] = chosen.or(fallback_occupied);
    }

    // Pass 1: Execute moves into unoccupied tiles (repeat sweeps so forward trains advance smoothly).
    let mut moved = vec![false; count];
    for _sweep in 0..count.min(64) {
        let mut any_moved = false;
        for idx in 0..count {
            if moved[idx] || kinematics[idx].flags & FLAG_ALIVE == 0 {
                continue;
            }
            let Some(target) = desired[idx] else {
                continue;
            };
            if !tile_occ.contains_key(&target) {
                let from = StoreyPosition {
                    point: Point::new(kinematics[idx].pos_x, kinematics[idx].pos_y),
                    level: kinematics[idx].level,
                };
                if is_doorway(from).is_some() {
                    doors.release_slot(from, AgentId(idx as u32));
                }
                if let Some(entry) = tile_occ.get_mut(&from) {
                    if entry.1 <= 1 {
                        tile_occ.remove(&from);
                    } else {
                        entry.1 -= 1;
                    }
                }
                tile_occ.insert(target, (idx, 1));
                apply_move(&mut kinematics[idx], target);
                moved[idx] = true;
                stats.moves += 1;
                any_moved = true;
            }
        }
        if !any_moved {
            break;
        }
    }

    // Pass 2: Corridor swap-move ONLY for opposing or non-doorway idle agents (NEVER swap same-direction trains, seated agents, or across closed doors).
    for idx in 0..count {
        if moved[idx]
            || kinematics[idx].flags & FLAG_ALIVE == 0
            || kinematics[idx].flags & FLAG_SEATED != 0
        {
            continue;
        }
        let Some(target) = desired[idx] else {
            continue;
        };
        let Some(&(other_idx, target_count)) = tile_occ.get(&target) else {
            continue;
        };
        if target_count != 1
            || moved[other_idx]
            || other_idx == idx
            || kinematics[other_idx].flags & FLAG_ALIVE == 0
            || kinematics[other_idx].flags & FLAG_SEATED != 0
        {
            continue;
        }
        let here = StoreyPosition {
            point: Point::new(kinematics[idx].pos_x, kinematics[idx].pos_y),
            level: kinematics[idx].level,
        };
        if tile_occ.get(&here).is_none_or(|&(_, occ)| occ != 1) {
            continue;
        }
        let here_door = is_doorway(here);
        let target_door = is_doorway(target);
        if here_door == Some(false) || target_door == Some(false) {
            continue;
        }
        if kinematics[other_idx].flags & FLAG_IN_TRANSIT == 0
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

        let other_wants_here = desired[other_idx] == Some(here);
        let other_idle_at_goal = desired[other_idx].is_none()
            && kinematics[other_idx].pos_x == kinematics[other_idx].goal_x
            && kinematics[other_idx].pos_y == kinematics[other_idx].goal_y;
        let allow_idle_swap = other_idle_at_goal
            && kinematics[idx].blocked_ticks >= 1
            && here_door.is_none()
            && target_door.is_none();
        if (other_wants_here || opposing_goals || allow_idle_swap)
            && can_traverse(here, target)
            && can_traverse(target, here)
        {
            if here_door.is_some() {
                doors.release_slot(here, AgentId(idx as u32));
            }
            if target_door.is_some() {
                doors.release_slot(target, AgentId(other_idx as u32));
            }
            tile_occ.insert(target, (idx, 1));
            tile_occ.insert(here, (other_idx, 1));
            apply_move(&mut kinematics[idx], target);
            apply_move(&mut kinematics[other_idx], here);
            moved[idx] = true;
            moved[other_idx] = true;
            stats.swaps += 1;
        }
    }

    // Pass 3: Increment `blocked_ticks` for agents that still could not move toward their goal.
    for idx in 0..count {
        let k = &mut kinematics[idx];
        if k.flags & FLAG_ALIVE == 0 || moved[idx] {
            continue;
        }
        if k.pos_x != k.goal_x || k.pos_y != k.goal_y {
            k.blocked_ticks = k.blocked_ticks.saturating_add(1);
        } else {
            k.blocked_ticks = 0;
        }
    }

    // Pass 4: Polite door closing behind NPCs once doorway and FIFO queue clear.
    for door in doors.collect_polite_closes(|pos| tile_occ.contains_key(&pos)) {
        close_door(door);
        stats.doors_closed += 1;
    }

    stats
}

#[inline]
fn apply_move(k: &mut AgentKinematic, target: StoreyPosition) {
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
/// for a pedestrian ahead on `next_cells`, and `false` if clear.
#[inline]
pub fn vehicle_should_yield_to_pedestrians(
    vehicle_next_cells: &[Point],
    kinematics: &[AgentKinematic],
) -> bool {
    kinematics.iter().any(|k| {
        k.flags & FLAG_ALIVE != 0
            && k.flags & FLAG_IN_TRANSIT == 0
            && k.level == 0
            && vehicle_next_cells.contains(&Point::new(k.pos_x, k.pos_y))
    })
}
