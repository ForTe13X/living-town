//! Compact 576 B/chunk bitset `NavGrid`, `CachedPath`, and time-sliced local A*.

#![warn(clippy::unwrap_used)]

use super::lru::BoundedLru;
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use worldgen::{CHUNK_SIZE, ChunkCoord, Point, storeys::StoreyPosition};

pub const NAV_CHUNK_LRU_CAP: usize = 512;
pub const MAX_ASTAR_PER_TICK: usize = 64;
pub const CHUNK_TILES: usize = (CHUNK_SIZE as usize) * (CHUNK_SIZE as usize); // 24 * 24 = 576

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

/// Bounded local A* pathfinder (with reusable scratch or lightweight FxHashMap).
pub fn local_astar(
    start: Point,
    goal: Point,
    max_expansions: usize,
    budget: Option<&mut AStarBudget>,
    mut passable: impl FnMut(Point, Point) -> bool,
) -> Option<SmallVec<[Point; 16]>> {
    if start == goal {
        return Some(SmallVec::new());
    }
    if let Some(b) = budget
        && !b.try_consume()
    {
        return None;
    }

    #[derive(Copy, Clone, Eq, PartialEq)]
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

    let manhattan =
        |a: Point, b: Point| -> u32 { a.x.abs_diff(b.x).saturating_add(a.y.abs_diff(b.y)) };

    let mut open = BinaryHeap::new();
    let mut came_from: FxHashMap<Point, Point> = FxHashMap::default();
    let mut g_score: FxHashMap<Point, u32> = FxHashMap::default();

    g_score.insert(start, 0);
    open.push(Reverse(OpenNode {
        f: manhattan(start, goal),
        g: 0,
        pt: start,
    }));

    let mut expansions = 0usize;
    while let Some(Reverse(OpenNode { g, pt, .. })) = open.pop() {
        if pt == goal {
            let mut path = SmallVec::<[Point; 16]>::new();
            let mut cur = goal;
            while cur != start {
                path.push(cur);
                cur = *came_from.get(&cur)?;
            }
            path.reverse();
            return Some(path);
        }
        if g > g_score.get(&pt).copied().unwrap_or(u32::MAX) {
            continue;
        }
        expansions += 1;
        if expansions > max_expansions {
            return None;
        }
        for (dx, dy, _) in DIRS {
            let next = Point::new(pt.x + dx, pt.y + dy);
            if !next.in_bounds() || !passable(pt, next) {
                continue;
            }
            let tent_g = g.saturating_add(1);
            if tent_g < g_score.get(&next).copied().unwrap_or(u32::MAX) {
                g_score.insert(next, tent_g);
                came_from.insert(next, pt);
                open.push(Reverse(OpenNode {
                    f: tent_g.saturating_add(manhattan(next, goal)),
                    g: tent_g,
                    pt: next,
                }));
            }
        }
    }
    None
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
    if start == goal {
        return Some(SmallVec::new());
    }
    if let Some(b) = budget
        && !b.try_consume()
    {
        return None;
    }

    #[derive(Copy, Clone, Eq, PartialEq)]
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

    let manhattan =
        |a: Point, b: Point| -> u32 { a.x.abs_diff(b.x).saturating_add(a.y.abs_diff(b.y)) };

    let start_h = manhattan(start, goal);
    let mut open = BinaryHeap::new();
    let mut came_from: FxHashMap<Point, Point> = FxHashMap::default();
    let mut g_score: FxHashMap<Point, u32> = FxHashMap::default();

    g_score.insert(start, 0);
    open.push(Reverse(OpenNode {
        f: start_h,
        g: 0,
        pt: start,
    }));

    let mut best_node = start;
    let mut best_h = start_h;
    let mut best_g = 0u32;
    let mut expansions = 0usize;

    let reconstruct =
        |target: Point, came_from: &FxHashMap<Point, Point>| -> Option<SmallVec<[Point; 16]>> {
            let mut path = SmallVec::<[Point; 16]>::new();
            let mut cur = target;
            while cur != start {
                path.push(cur);
                cur = *came_from.get(&cur)?;
            }
            path.reverse();
            Some(path)
        };

    while let Some(Reverse(OpenNode { g, pt, .. })) = open.pop() {
        if pt == goal {
            return reconstruct(goal, &came_from);
        }
        if g > g_score.get(&pt).copied().unwrap_or(u32::MAX) {
            continue;
        }
        if pt != start {
            let h = manhattan(pt, goal);
            if (h, g, pt.x, pt.y) < (best_h, best_g, best_node.x, best_node.y) {
                best_node = pt;
                best_h = h;
                best_g = g;
            }
        }
        expansions += 1;
        if expansions > max_expansions {
            return (best_node != start && best_h < start_h)
                .then(|| reconstruct(best_node, &came_from))
                .flatten();
        }
        for (dx, dy, _) in DIRS {
            let next = Point::new(pt.x + dx, pt.y + dy);
            if !next.in_bounds() || !passable(pt, next) {
                continue;
            }
            let tent_g = g.saturating_add(1);
            if tent_g < g_score.get(&next).copied().unwrap_or(u32::MAX) {
                g_score.insert(next, tent_g);
                came_from.insert(next, pt);
                open.push(Reverse(OpenNode {
                    f: tent_g.saturating_add(manhattan(next, goal)),
                    g: tent_g,
                    pt: next,
                }));
            }
        }
    }
    None
}
