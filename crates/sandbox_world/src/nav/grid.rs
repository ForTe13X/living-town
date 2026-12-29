//! Compact 576 B/chunk bitset `NavGrid`, `CachedPath`, and time-sliced local A*.

#![warn(clippy::unwrap_used)]

use super::lru::BoundedLru;
use smallvec::SmallVec;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use worldgen::{CHUNK_SIZE, ChunkCoord, Point, storeys::StoreyPosition};

pub const NAV_CHUNK_LRU_CAP: usize = 512;
pub const MAX_ASTAR_PER_TICK: usize = 64;
pub const CHUNK_TILES: usize = (CHUNK_SIZE as usize) * (CHUNK_SIZE as usize); // 24 * 24 = 576
pub const SIDEWALK_BASE_STEP_COST: u32 = 2;
pub const ROADWAY_PENALTY_STEP_COST: u32 = 5;

pub const EDGE_NORTH: u8 = 1 << 0;
pub const EDGE_EAST: u8 = 1 << 1;
pub const EDGE_SOUTH: u8 = 1 << 2;
pub const EDGE_WEST: u8 = 1 << 3;
pub const EDGE_MASK: u8 = EDGE_NORTH | EDGE_EAST | EDGE_SOUTH | EDGE_WEST;
pub const TILE_WALKABLE: u8 = 1 << 4;
pub const TILE_DOORWAY: u8 = 1 << 5;
pub const TILE_ROAD: u8 = 1 << 6;
pub const TILE_INDOOR: u8 = 1 << 7;

pub const DIRS: [(i32, i32, u8); 4] = [
    (0, -1, EDGE_NORTH),
    (1, 0, EDGE_EAST),
    (0, 1, EDGE_SOUTH),
    (-1, 0, EDGE_WEST),
];

/// Compact `u8` per-tile navigation bitset: exactly `576 bytes` per `24x24` chunk.
#[repr(transparent)]
#[derive(Clone, Debug)]
pub struct NavGridChunk {
    pub tiles: [u8; CHUNK_TILES],
}

const _: () = assert!(std::mem::size_of::<NavGridChunk>() <= 576);

impl Default for NavGridChunk {
    fn default() -> Self {
        Self {
            tiles: [0u8; CHUNK_TILES],
        }
    }
}

impl NavGridChunk {
    #[inline]
    pub fn local_index(lx: usize, ly: usize) -> usize {
        ly * (CHUNK_SIZE as usize) + lx
    }

    #[inline]
    pub fn get_bits(&self, lx: usize, ly: usize) -> u8 {
        self.tiles[Self::local_index(lx, ly)]
    }

    #[inline]
    pub fn set_bits(&mut self, lx: usize, ly: usize, bits: u8) {
        self.tiles[Self::local_index(lx, ly)] = bits;
    }

    #[inline]
    pub fn is_walkable(&self, lx: usize, ly: usize) -> bool {
        self.get_bits(lx, ly) & TILE_WALKABLE != 0
    }

    #[inline]
    pub fn is_doorway(&self, lx: usize, ly: usize) -> bool {
        self.get_bits(lx, ly) & TILE_DOORWAY != 0
    }

    #[inline]
    pub fn is_road(&self, lx: usize, ly: usize) -> bool {
        self.get_bits(lx, ly) & TILE_ROAD != 0
    }

    #[inline]
    pub fn can_step_dir(&self, lx: usize, ly: usize, dir_idx: usize) -> bool {
        let mask = 1u8 << (dir_idx & 3);
        self.get_bits(lx, ly) & mask != 0
    }
}

#[derive(Clone, Debug)]
struct CachedNavChunk {
    nav_epoch: u64,
    grid: NavGridChunk,
}

/// Bounded O(1) LRU cache (`cap 512`) of `NavGridChunk` bitsets with epoch invalidation.
#[derive(Clone, Debug)]
pub struct NavGrid {
    nav_epoch: u64,
    chunks: BoundedLru<(ChunkCoord, i8), CachedNavChunk>,
    parking: super::ParkingIndex,
    pinned: Option<Point>,
}

impl Default for NavGrid {
    fn default() -> Self {
        Self::new()
    }
}

impl NavGrid {
    pub fn new() -> Self {
        Self {
            nav_epoch: 1,
            chunks: BoundedLru::new(NAV_CHUNK_LRU_CAP),
            parking: Default::default(),
            pinned: None,
        }
    }

    /// Only ground grids intersect parked vehicles. A changed session pin
    /// can instead change ownership on every storey.
    pub(crate) fn sync_street(&mut self, parking: &super::ParkingIndex, pinned: Option<Point>) {
        if self.pinned != pinned {
            self.chunks.clear();
            self.pinned = pinned;
        }
        if !self.parking.same_snapshot(parking) {
            self.chunks.retain(|&(coord, level), _| {
                level != 0 || self.parking.same_neighborhood(parking, coord)
            });
            self.parking = parking.clone();
        }
    }

    pub fn nav_epoch(&self) -> u64 {
        self.nav_epoch
    }

    pub fn bump_epoch(&mut self) -> u64 {
        self.nav_epoch = self.nav_epoch.saturating_add(1);
        self.nav_epoch
    }

    pub fn cached_chunk_count(&self) -> usize {
        self.chunks.len()
    }

    pub fn peek_chunk(&self, coord: ChunkCoord, level: i8) -> Option<&NavGridChunk> {
        let epoch = self.nav_epoch;
        let entry = self.chunks.peek(&(coord, level))?;
        if entry.nav_epoch == epoch {
            Some(&entry.grid)
        } else {
            None
        }
    }

    pub fn get_chunk(&mut self, coord: ChunkCoord, level: i8) -> Option<&NavGridChunk> {
        let epoch = self.nav_epoch;
        let entry = self.chunks.get(&(coord, level))?;
        if entry.nav_epoch == epoch {
            Some(&entry.grid)
        } else {
            None
        }
    }

    pub fn insert_chunk(&mut self, coord: ChunkCoord, level: i8, grid: NavGridChunk) {
        let epoch = self.nav_epoch;
        self.chunks.insert(
            (coord, level),
            CachedNavChunk {
                nav_epoch: epoch,
                grid,
            },
        );
    }

    pub fn can_step_cached(&mut self, from: Point, level: i8, dir_idx: usize) -> Option<bool> {
        let coord = from.chunk();
        let lx = from.x.rem_euclid(CHUNK_SIZE) as usize;
        let ly = from.y.rem_euclid(CHUNK_SIZE) as usize;
        let chunk = self.get_chunk(coord, level)?;
        Some(chunk.can_step_dir(lx, ly, dir_idx))
    }
}

/// Per-agent cached path invalidated ONLY on `nav_epoch` change or `blocked_ticks > 3`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CachedPath {
    pub waypoints: SmallVec<[Point; 16]>,
    pub cursor: u16,
    pub level: i8,
    pub blocked_ticks: u8,
    pub nav_epoch: u64,
    pub goal: StoreyPosition,
}

impl Default for CachedPath {
    fn default() -> Self {
        Self {
            waypoints: SmallVec::new(),
            cursor: 0,
            level: 0,
            blocked_ticks: 0,
            nav_epoch: 0,
            goal: StoreyPosition {
                point: Point::new(0, 0),
                level: 0,
            },
        }
    }
}

impl CachedPath {
    pub fn new(goal: StoreyPosition, nav_epoch: u64, waypoints: SmallVec<[Point; 16]>) -> Self {
        Self {
            waypoints,
            cursor: 0,
            level: goal.level,
            blocked_ticks: 0,
            nav_epoch,
            goal,
        }
    }

    #[inline]
    pub fn needs_repath(&self, current_epoch: u64, target: StoreyPosition) -> bool {
        self.goal != target
            || self.nav_epoch != current_epoch
            || self.blocked_ticks > 3
            || usize::from(self.cursor) >= self.waypoints.len()
    }

    #[inline]
    pub fn current_step(&self) -> Option<Point> {
        self.waypoints.get(usize::from(self.cursor)).copied()
    }

    #[inline]
    pub fn advance_step(&mut self) {
        self.cursor = self.cursor.saturating_add(1);
        self.blocked_ticks = 0;
    }

    /// Sync cursor forward if the agent has already stepped onto the current waypoint
    /// (or the following waypoint via lateral crowd steering).
    #[inline]
    pub fn sync_to_position(&mut self, pos: Point) {
        let cur = usize::from(self.cursor);
        if self.waypoints.get(cur) == Some(&pos) {
            self.advance_step();
        } else if self.waypoints.get(cur.saturating_add(1)) == Some(&pos) {
            self.cursor = self.cursor.saturating_add(2);
            self.blocked_ticks = 0;
        }
    }

    #[inline]
    pub fn record_blocked(&mut self) -> bool {
        self.blocked_ticks = self.blocked_ticks.saturating_add(1);
        self.blocked_ticks > 3
    }
}

/// Time-sliced A* budget enforced per simulation tick (`MAX_ASTAR_PER_TICK = 64`).
#[derive(Clone, Copy, Debug)]
pub struct AStarBudget {
    pub remaining: usize,
    pub executed_this_tick: usize,
    pub deferred_this_tick: usize,
}

impl Default for AStarBudget {
    fn default() -> Self {
        Self::new(MAX_ASTAR_PER_TICK)
    }
}

impl AStarBudget {
    pub fn new(limit: usize) -> Self {
        Self {
            remaining: limit,
            executed_this_tick: 0,
            deferred_this_tick: 0,
        }
    }

    pub fn reset(&mut self) {
        self.remaining = MAX_ASTAR_PER_TICK;
        self.executed_this_tick = 0;
        self.deferred_this_tick = 0;
    }

    pub fn try_consume(&mut self) -> bool {
        if self.remaining == 0 {
            self.deferred_this_tick += 1;
            return false;
        }
        self.remaining -= 1;
        self.executed_this_tick += 1;
        true
    }
}

#[inline]
fn within_corridor_bounds(pt: Point, bounds: Option<[i32; 4]>) -> bool {
    match bounds {
        Some([min_x, max_x, min_y, max_y]) => {
            pt.x >= min_x && pt.x <= max_x && pt.y >= min_y && pt.y <= max_y
        }
        None => true,
    }
}

#[inline(always)]
fn pack_astar_pt_key(pt: Point) -> u64 {
    let kx = ((i64::from(pt.x) + (1_i64 << 24)) as u64) & 0x01FF_FFFF;
    let ky = ((i64::from(pt.y) + (1_i64 << 24)) as u64) & 0x01FF_FFFF;
    (1_u64 << 63) | kx | (ky << 25)
}

#[inline(always)]
fn astar_fib_slot(key: u64, shift: u32) -> usize {
    let mixed = key ^ (key >> 25);
    (mixed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> shift) as usize
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
struct OpenNode {
    f: u32,
    g: u32,
    pt: Point,
}

impl Ord for OpenNode {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.f
            .cmp(&other.f)
            .then_with(|| self.g.cmp(&other.g))
            .then_with(|| self.pt.x.cmp(&other.pt.x))
            .then_with(|| self.pt.y.cmp(&other.pt.y))
    }
}

impl PartialOrd for OpenNode {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct AStarSlot {
    key: u64,
    generation: u32,
    g: u32,
    parent_x: i32,
    parent_y: i32,
}

/// Zero-allocation generation-stamped flat open-addressed scratch buffer for weighted local A*.
#[derive(Clone, Debug)]
pub struct WeightedAStarScratch {
    slots: Vec<AStarSlot>,
    generation: u32,
    used: usize,
    open: BinaryHeap<Reverse<OpenNode>>,
}

impl Default for WeightedAStarScratch {
    fn default() -> Self {
        Self::with_capacity(4_096)
    }
}

impl WeightedAStarScratch {
    pub fn with_capacity(slot_cap: usize) -> Self {
        let cap = slot_cap.max(256).next_power_of_two();
        Self {
            slots: vec![AStarSlot::default(); cap],
            generation: 0,
            used: 0,
            open: BinaryHeap::with_capacity(512),
        }
    }

    #[inline]
    pub fn prepare(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.slots.fill(AStarSlot::default());
            self.generation = 1;
        }
        self.used = 0;
        self.open.clear();
    }

    /// Total heap capacity in bytes held by this scratch (zero growth after warmup).
    pub fn heap_capacity_bytes(&self) -> usize {
        self.slots.capacity() * std::mem::size_of::<AStarSlot>()
            + self.open.capacity() * std::mem::size_of::<Reverse<OpenNode>>()
    }

    fn grow_rehash(&mut self) {
        let new_len = (self.slots.len() * 2).max(512);
        let mut new_slots = vec![AStarSlot::default(); new_len];
        let mask = new_len - 1;
        let shift = 64 - new_len.trailing_zeros();
        let cur_gen = self.generation;
        for entry in &self.slots {
            if entry.generation != cur_gen {
                continue;
            }
            let mut idx = astar_fib_slot(entry.key, shift) & mask;
            while new_slots[idx].generation == cur_gen {
                idx = (idx + 1) & mask;
            }
            new_slots[idx] = *entry;
        }
        self.slots = new_slots;
    }

    #[inline(always)]
    fn get_g(&self, pt: Point) -> u32 {
        let key = pack_astar_pt_key(pt);
        let len = self.slots.len();
        let mask = len - 1;
        let shift = 64 - len.trailing_zeros();
        let cur_gen = self.generation;
        let mut idx = astar_fib_slot(key, shift) & mask;
        loop {
            let entry = self.slots[idx];
            if entry.generation != cur_gen {
                return u32::MAX;
            }
            if entry.key == key {
                return entry.g;
            }
            idx = (idx + 1) & mask;
        }
    }

    #[inline(always)]
    fn get_parent(&self, pt: Point) -> Option<Point> {
        let key = pack_astar_pt_key(pt);
        let len = self.slots.len();
        let mask = len - 1;
        let shift = 64 - len.trailing_zeros();
        let cur_gen = self.generation;
        let mut idx = astar_fib_slot(key, shift) & mask;
        loop {
            let entry = self.slots[idx];
            if entry.generation != cur_gen {
                return None;
            }
            if entry.key == key {
                return Some(Point::new(entry.parent_x, entry.parent_y));
            }
            idx = (idx + 1) & mask;
        }
    }

    #[inline(always)]
    fn upsert(&mut self, pt: Point, g: u32, parent: Point) {
        if self.used.saturating_mul(2) >= self.slots.len() {
            self.grow_rehash();
        }
        let key = pack_astar_pt_key(pt);
        let len = self.slots.len();
        let mask = len - 1;
        let shift = 64 - len.trailing_zeros();
        let cur_gen = self.generation;
        let mut idx = astar_fib_slot(key, shift) & mask;
        loop {
            let entry = self.slots[idx];
            if entry.generation != cur_gen {
                self.slots[idx] = AStarSlot {
                    key,
                    generation: cur_gen,
                    g,
                    parent_x: parent.x,
                    parent_y: parent.y,
                };
                self.used += 1;
                return;
            }
            if entry.key == key {
                self.slots[idx].g = g;
                self.slots[idx].parent_x = parent.x;
                self.slots[idx].parent_y = parent.y;
                return;
            }
            idx = (idx + 1) & mask;
        }
    }

    fn reconstruct(&self, start: Point, target: Point) -> Option<SmallVec<[Point; 16]>> {
        let mut path = SmallVec::<[Point; 16]>::new();
        let mut cur = target;
        let mut guard = 0usize;
        while cur != start {
            path.push(cur);
            cur = self.get_parent(cur)?;
            guard += 1;
            if guard > self.slots.len() {
                return None;
            }
        }
        path.reverse();
        Some(path)
    }
}

thread_local! {
    static DEFAULT_ASTAR_SCRATCH: RefCell<WeightedAStarScratch> =
        RefCell::new(WeightedAStarScratch::default());
}

fn with_scratch<T>(search: impl FnOnce(&mut WeightedAStarScratch) -> T) -> T {
    DEFAULT_ASTAR_SCRATCH.with(|cell| match cell.try_borrow_mut() {
        Ok(mut scratch) => search(&mut scratch),
        // A terrain callback may itself request a path.
        Err(_) => search(&mut WeightedAStarScratch::default()),
    })
}

#[derive(Clone, Copy)]
struct Horizon {
    ordinary: usize,
    detour: usize,
}

impl Horizon {
    fn fixed(limit: usize) -> Self {
        Self {
            ordinary: limit,
            detour: limit,
        }
    }
}

/// Walk one ground segment. Keep the normal frontier for long trips. At
/// a concave wall the closest point can be the walker, even when there
/// is a street all the way around the block. Only then keep the open
/// set and follow the detour, up to the cost of a 3 by 3 chunk search.
pub(crate) fn street_leg(
    start: Point,
    goal: Point,
    ordinary: usize,
    min_step_cost: u32,
    step_cost: impl FnMut(Point, Point) -> Option<u32>,
) -> Option<SmallVec<[Point; 16]>> {
    with_scratch(|scratch| {
        search_weighted::<true>(
            start,
            goal,
            false,
            None,
            Horizon {
                ordinary,
                detour: ordinary.max(9 * CHUNK_TILES),
            },
            min_step_cost,
            1,
            1,
            None,
            scratch,
            step_cost,
        )
    })
}

/// Zero-allocation generation-stamped weighted local A* with explicit heuristic weight `w = w_num / w_den`.
#[allow(clippy::too_many_arguments)]
pub fn local_astar_weighted_with_scratch(
    start: Point,
    goal: Point,
    adjacent: bool,
    corridor_bounds: Option<[i32; 4]>,
    max_expansions: usize,
    min_step_cost: u32,
    w_num: u32,
    w_den: u32,
    budget: Option<&mut AStarBudget>,
    scratch: &mut WeightedAStarScratch,
    step_cost: impl FnMut(Point, Point) -> Option<u32>,
) -> Option<SmallVec<[Point; 16]>> {
    search_weighted::<false>(
        start,
        goal,
        adjacent,
        corridor_bounds,
        Horizon::fixed(max_expansions),
        min_step_cost,
        w_num,
        w_den,
        budget,
        scratch,
        step_cost,
    )
}

/// Use the best reachable frontier when an exact route exceeds this search.
#[allow(clippy::too_many_arguments)]
pub fn local_astar_toward_weighted_with_scratch(
    start: Point,
    goal: Point,
    adjacent: bool,
    corridor_bounds: Option<[i32; 4]>,
    max_expansions: usize,
    min_step_cost: u32,
    w_num: u32,
    w_den: u32,
    budget: Option<&mut AStarBudget>,
    scratch: &mut WeightedAStarScratch,
    step_cost: impl FnMut(Point, Point) -> Option<u32>,
) -> Option<SmallVec<[Point; 16]>> {
    search_weighted::<true>(
        start,
        goal,
        adjacent,
        corridor_bounds,
        Horizon::fixed(max_expansions),
        min_step_cost,
        w_num,
        w_den,
        budget,
        scratch,
        step_cost,
    )
}

#[allow(clippy::too_many_arguments)]
fn search_weighted<const PARTIAL: bool>(
    start: Point,
    goal: Point,
    adjacent: bool,
    corridor_bounds: Option<[i32; 4]>,
    horizon: Horizon,
    min_step_cost: u32,
    w_num: u32,
    w_den: u32,
    budget: Option<&mut AStarBudget>,
    scratch: &mut WeightedAStarScratch,
    mut step_cost: impl FnMut(Point, Point) -> Option<u32>,
) -> Option<SmallVec<[Point; 16]>> {
    let manhattan =
        |a: Point, b: Point| -> u32 { a.x.abs_diff(b.x).saturating_add(a.y.abs_diff(b.y)) };
    if start == goal || (adjacent && manhattan(start, goal) == 1) {
        return Some(SmallVec::new());
    }
    if let Some(b) = budget
        && !b.try_consume()
    {
        return None;
    }

    let h_scale = min_step_cost.max(1);
    let wn = w_num.max(1);
    let wd = w_den.max(1);
    let heuristic = |a: Point, b: Point| -> u32 {
        let rem = manhattan(a, b);
        let eff = if adjacent { rem.saturating_sub(1) } else { rem };
        eff.saturating_mul(h_scale).saturating_mul(wn) / wd
    };

    let start_h = manhattan(start, goal);
    scratch.prepare();
    scratch.upsert(start, 0, start);
    scratch.open.push(Reverse(OpenNode {
        f: heuristic(start, goal),
        g: 0,
        pt: start,
    }));

    let mut best_node = start;
    let mut best_h = start_h;
    let mut best_g = 0u32;
    let mut expansions = 0usize;
    let mut limit = horizon.ordinary;

    while let Some(Reverse(OpenNode { g, pt, .. })) = scratch.open.pop() {
        if pt == goal || (adjacent && manhattan(pt, goal) == 1) {
            return scratch.reconstruct(start, pt);
        }
        if g > scratch.get_g(pt) {
            continue;
        }
        if PARTIAL && pt != start {
            let h = manhattan(pt, goal);
            if (h, g, pt.x, pt.y) < (best_h, best_g, best_node.x, best_node.y) {
                best_node = pt;
                best_h = h;
                best_g = g;
            }
        }
        expansions += 1;
        if expansions > limit {
            if PARTIAL && best_h < start_h {
                return scratch.reconstruct(start, best_node);
            }
            if expansions > horizon.detour {
                return None;
            }
            limit = horizon.detour;
        }
        for (dx, dy, _) in DIRS {
            let next = Point::new(pt.x + dx, pt.y + dy);
            if !next.in_bounds() || !within_corridor_bounds(next, corridor_bounds) {
                continue;
            }
            // Even the minimum legal edge cannot improve this node.
            // Skip potentially expensive terrain and room resolution.
            let known = scratch.get_g(next);
            if g.saturating_add(h_scale) >= known {
                continue;
            }
            let Some(cost) = step_cost(pt, next) else {
                continue;
            };
            let tent_g = g.saturating_add(cost.max(h_scale));
            if tent_g < known {
                scratch.upsert(next, tent_g, pt);
                scratch.open.push(Reverse(OpenNode {
                    f: tent_g.saturating_add(heuristic(next, goal)),
                    g: tent_g,
                    pt: next,
                }));
            }
        }
    }
    (PARTIAL && best_node != start && best_h < start_h)
        .then(|| scratch.reconstruct(start, best_node))
        .flatten()
}
#[allow(clippy::too_many_arguments)]
pub fn local_astar_weighted(
    start: Point,
    goal: Point,
    adjacent: bool,
    corridor_bounds: Option<[i32; 4]>,
    max_expansions: usize,
    min_step_cost: u32,
    budget: Option<&mut AStarBudget>,
    step_cost: impl FnMut(Point, Point) -> Option<u32>,
) -> Option<SmallVec<[Point; 16]>> {
    with_scratch(|scratch| {
        local_astar_weighted_with_scratch(
            start,
            goal,
            adjacent,
            corridor_bounds,
            max_expansions,
            min_step_cost,
            1,
            1,
            budget,
            scratch,
            step_cost,
        )
    })
}

/// Bounded local A* pathfinder (reuses thread-local generation-stamped scratch).
pub fn local_astar(
    start: Point,
    goal: Point,
    max_expansions: usize,
    budget: Option<&mut AStarBudget>,
    mut passable: impl FnMut(Point, Point) -> bool,
) -> Option<SmallVec<[Point; 16]>> {
    local_astar_weighted(
        start,
        goal,
        false,
        None,
        max_expansions,
        1,
        budget,
        |from, to| passable(from, to).then_some(1),
    )
}

#[cfg(test)]
mod tests;

/// Weighted, optionally corridor-bounded local A* pathfinder that falls back to the best
/// frontier waypoint making progress toward `goal` when `max_expansions` is reached.
#[allow(clippy::too_many_arguments)]
pub fn local_astar_toward_weighted(
    start: Point,
    goal: Point,
    adjacent: bool,
    corridor_bounds: Option<[i32; 4]>,
    max_expansions: usize,
    min_step_cost: u32,
    budget: Option<&mut AStarBudget>,
    step_cost: impl FnMut(Point, Point) -> Option<u32>,
) -> Option<SmallVec<[Point; 16]>> {
    with_scratch(|scratch| {
        local_astar_toward_weighted_with_scratch(
            start,
            goal,
            adjacent,
            corridor_bounds,
            max_expansions,
            min_step_cost,
            1,
            1,
            budget,
            scratch,
            step_cost,
        )
    })
}

/// Bounded local A* pathfinder that falls back to the best frontier waypoint making progress
/// toward `goal` when `max_expansions` is reached (for long-distance goals behind local walls),
/// while still returning `None` when the search space is completely enclosed / unreachable.
pub fn local_astar_toward(
    start: Point,
    goal: Point,
    max_expansions: usize,
    budget: Option<&mut AStarBudget>,
    mut passable: impl FnMut(Point, Point) -> bool,
) -> Option<SmallVec<[Point; 16]>> {
    local_astar_toward_weighted(
        start,
        goal,
        false,
        None,
        max_expansions,
        1,
        budget,
        |from, to| passable(from, to).then_some(1),
    )
}
