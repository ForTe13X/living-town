//! Shared Dijkstra Flow Fields for high-fan-in hotspots (markets, stations, doorways).

#![warn(clippy::unwrap_used)]

use super::grid::DIRS;
use super::lru::BoundedLru;
use std::collections::VecDeque;
use worldgen::{Point, storeys::StoreyPosition};

pub const FLOW_FIELD_CACHE_CAP: usize = 64;
pub const FLOW_GOAL: u8 = 254;
pub const FLOW_UNREACHABLE: u8 = 255;

#[derive(Clone, Debug)]
pub struct FlowField {
    pub goal: StoreyPosition,
    pub min: Point,
    pub width: usize,
    pub height: usize,
    pub nav_epoch: u64,
    distances: Vec<u16>,
    dirs: Vec<u8>,
}

impl FlowField {
    /// Build a shared Dijkstra/BFS flow field centered around `goal` spanning `radius` tiles.
    pub fn build(
        goal: StoreyPosition,
        radius: i32,
        nav_epoch: u64,
        mut can_enter: impl FnMut(Point, Point) -> bool,
    ) -> Self {
        let r = radius.clamp(4, 128);
        let min = Point::new(goal.point.x - r, goal.point.y - r);
        let side = (2 * r + 1) as usize;
        let area = side * side;
        let mut distances = vec![u16::MAX; area];
        let mut dirs = vec![FLOW_UNREACHABLE; area];

        let idx = |p: Point| -> Option<usize> {
            let dx = usize::try_from(p.x - min.x).ok()?;
            let dy = usize::try_from(p.y - min.y).ok()?;
            (dx < side && dy < side).then_some(dy * side + dx)
        };

        if let Some(goal_idx) = idx(goal.point) {
            distances[goal_idx] = 0;
            dirs[goal_idx] = FLOW_GOAL;
            let mut queue = VecDeque::with_capacity(side * 4);
            queue.push_back(goal.point);
            while let Some(cur) = queue.pop_front() {
                let Some(cur_idx) = idx(cur) else { continue };
                let next_dist = distances[cur_idx].saturating_add(1);
                for (dir_idx, (dx, dy, _)) in DIRS.into_iter().enumerate() {
                    let nb = Point::new(cur.x + dx, cur.y + dy);
                    let Some(nb_idx) = idx(nb) else { continue };
                    if distances[nb_idx] != u16::MAX {
                        continue;
                    }
                    // Neighbor steps INTO `cur` via the opposite cardinal direction.
                    if !nb.in_bounds() || !can_enter(nb, cur) {
                        continue;
                    }
                    distances[nb_idx] = next_dist;
                    dirs[nb_idx] = ((dir_idx + 2) & 3) as u8;
                    queue.push_back(nb);
                }
            }
        }

        Self {
            goal,
            min,
            width: side,
            height: side,
            nav_epoch,
            distances,
            dirs,
        }
    }

    #[inline]
    fn index(&self, p: Point) -> Option<usize> {
        let dx = usize::try_from(p.x.checked_sub(self.min.x)?).ok()?;
        let dy = usize::try_from(p.y.checked_sub(self.min.y)?).ok()?;
        (dx < self.width && dy < self.height).then_some(dy * self.width + dx)
    }

    #[inline]
    pub fn next_step(&self, from: Point) -> Option<Point> {
        let idx = self.index(from)?;
        let dir = self.dirs[idx];
        if dir >= 4 {
            return None;
        }
        let (dx, dy, _) = DIRS[dir as usize];
        Some(Point::new(from.x + dx, from.y + dy))
    }

    #[inline]
    pub fn distance(&self, from: Point) -> Option<u16> {
        let d = self.distances[self.index(from)?];
        (d != u16::MAX).then_some(d)
    }
}

/// Bounded O(1) LRU cache of shared Dijkstra Flow Fields.
#[derive(Clone, Debug)]
pub struct FlowFieldCache {
    fields: BoundedLru<StoreyPosition, FlowField>,
}

impl Default for FlowFieldCache {
    fn default() -> Self {
        Self::new()
    }
}

impl FlowFieldCache {
    pub fn new() -> Self {
        Self {
            fields: BoundedLru::new(FLOW_FIELD_CACHE_CAP),
        }
    }

    pub fn len(&self) -> usize {
        self.fields.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    pub fn clear(&mut self) {
        self.fields.clear();
    }

    /// Read-only cache lookup for `goal` matching `nav_epoch` (safe for parallel Tier-1 workers).
    #[inline]
    pub fn peek(&self, goal: StoreyPosition, nav_epoch: u64) -> Option<&FlowField> {
        self.fields
            .peek(&goal)
            .filter(|field| field.nav_epoch == nav_epoch)
    }

    /// Touch-and-fetch a valid flow field for `goal` matching `nav_epoch` without rebuilding.
    #[inline]
    pub fn get(&mut self, goal: StoreyPosition, nav_epoch: u64) -> Option<&FlowField> {
        let valid = self
            .fields
            .peek(&goal)
            .is_some_and(|field| field.nav_epoch == nav_epoch);
        if !valid {
            return None;
        }
        self.fields.get(&goal)
    }

    pub fn get_or_build(
        &mut self,
        goal: StoreyPosition,
        radius: i32,
        nav_epoch: u64,
        can_enter: impl FnMut(Point, Point) -> bool,
    ) -> &FlowField {
        let stale = self
            .fields
            .peek(&goal)
            .is_none_or(|f| f.nav_epoch != nav_epoch);
        if stale {
            let field = FlowField::build(goal, radius, nav_epoch, can_enter);
            self.fields.insert(goal, field);
        }
        // Key was just inserted or already present.
        self.fields
            .get(&goal)
            .expect("flow field inserted immediately above")
    }
}
