//! Shared bucketed Dial's weighted Dijkstra Flow Fields for high-fan-in hotspots
//! (markets, stations, doorways), respecting `SIDEWALK_BASE_STEP_COST = 2`,
//! `ROADWAY_PENALTY_STEP_COST = 5`, and `CrosswalkZone2D` step cost `2`.

#![warn(clippy::unwrap_used)]

use super::grid::{DIRS, SIDEWALK_BASE_STEP_COST};
use super::lru::BoundedLru;
use std::cell::RefCell;
use worldgen::{Point, storeys::StoreyPosition};

pub const FLOW_FIELD_CACHE_CAP: usize = 64;
pub const FLOW_GOAL: u8 = 254;
pub const FLOW_UNREACHABLE: u8 = 255;

/// Maximum per-edge step cost supported directly by Dial's circular buckets.
pub const MAX_DIAL_STEP_COST: u32 = 16;
const DIAL_BUCKET_COUNT: usize = 32;
const DIAL_BUCKET_MASK: usize = DIAL_BUCKET_COUNT - 1;

#[derive(Debug)]
struct DialScratch {
    buckets: [Vec<usize>; DIAL_BUCKET_COUNT],
}

impl Default for DialScratch {
    fn default() -> Self {
        Self {
            buckets: std::array::from_fn(|_| Vec::new()),
        }
    }
}

impl DialScratch {
    fn clear(&mut self) {
        for b in &mut self.buckets {
            b.clear();
        }
    }
}

thread_local! {
    static DIAL_SCRATCH: RefCell<DialScratch> = RefCell::new(DialScratch::default());
}

/// Apply crosswalk override (`SIDEWALK_BASE_STEP_COST = 2`) over roadway penalties.
#[inline]
pub const fn step_cost_with_crosswalk(base_cost: u32, is_crosswalk: bool) -> u32 {
    if is_crosswalk {
        SIDEWALK_BASE_STEP_COST
    } else {
        base_cost
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Metric {
    Steps,
    Weighted,
}

#[derive(Clone, Debug)]
pub struct FlowField {
    pub goal: StoreyPosition,
    pub min: Point,
    pub width: usize,
    pub height: usize,
    pub nav_epoch: u64,
    metric: Metric,
    distances: Vec<u16>,
    dirs: Vec<u8>,
}

impl FlowField {
    /// Build a weighted flow field centered around `goal` spanning `radius` tiles using
    /// bucketed Dial's Dijkstra (`O(V + E)` without heap overhead), respecting sidewalk (`2`),
    /// crosswalk (`2`), and roadway penalty (`5`) traversal costs.
    pub fn build_weighted(
        goal: StoreyPosition,
        radius: i32,
        nav_epoch: u64,
        mut step_cost: impl FnMut(Point, Point) -> Option<u32>,
    ) -> Self {
        let r = radius.clamp(4, 128);
        let min = Point::new(goal.point.x - r, goal.point.y - r);
        let side = (2 * r + 1) as usize;
        let area = side * side;
        let mut distances = vec![u16::MAX; area];
        let mut dirs = vec![FLOW_UNREACHABLE; area];

        let run_dial =
            |scratch: &mut DialScratch,
             distances: &mut [u16],
             dirs: &mut [u8],
             step_cost: &mut dyn FnMut(Point, Point) -> Option<u32>| {
                scratch.clear();
                let idx_of = |p: Point| -> Option<usize> {
                    let dx = usize::try_from(p.x.checked_sub(min.x)?).ok()?;
                    let dy = usize::try_from(p.y.checked_sub(min.y)?).ok()?;
                    (dx < side && dy < side).then_some(dy * side + dx)
                };
                let Some(goal_idx) = idx_of(goal.point) else {
                    return;
                };
                distances[goal_idx] = 0;
                dirs[goal_idx] = FLOW_GOAL;
                scratch.buckets[0].push(goal_idx);
                let mut remaining = 1usize;
                let mut cur_dist = 0usize;

                while remaining > 0 {
                    while scratch.buckets[cur_dist & DIAL_BUCKET_MASK].is_empty() {
                        cur_dist += 1;
                    }
                    let Some(cur_idx) = scratch.buckets[cur_dist & DIAL_BUCKET_MASK].pop() else {
                        continue;
                    };
                    remaining -= 1;
                    if cur_dist > usize::from(u16::MAX) || (cur_dist as u16) > distances[cur_idx] {
                        continue;
                    }
                    let cur_x = min.x + (cur_idx % side) as i32;
                    let cur_y = min.y + (cur_idx / side) as i32;
                    let cur = Point::new(cur_x, cur_y);

                    for (dir_idx, (dx, dy, _)) in DIRS.into_iter().enumerate() {
                        let nb = Point::new(cur.x + dx, cur.y + dy);
                        let Some(nb_idx) = idx_of(nb) else { continue };
                        if !nb.in_bounds() {
                            continue;
                        }
                        // Neighbor steps INTO `cur` via the opposite cardinal direction.
                        let Some(raw_cost) = step_cost(nb, cur) else {
                            continue;
                        };
                        let weight = raw_cost.clamp(1, MAX_DIAL_STEP_COST) as u16;
                        let Some(cand_dist) = (cur_dist as u16).checked_add(weight) else {
                            continue;
                        };
                        if cand_dist < distances[nb_idx] {
                            distances[nb_idx] = cand_dist;
                            dirs[nb_idx] = ((dir_idx + 2) & 3) as u8;
                            scratch.buckets[usize::from(cand_dist) & DIAL_BUCKET_MASK].push(nb_idx);
                            remaining += 1;
                        }
                    }
                }
            };

        DIAL_SCRATCH.with(|cell| {
            if let Ok(mut scratch) = cell.try_borrow_mut() {
                run_dial(&mut scratch, &mut distances, &mut dirs, &mut step_cost);
            } else {
                let mut fallback = DialScratch::default();
                run_dial(&mut fallback, &mut distances, &mut dirs, &mut step_cost);
            }
        });

        Self {
            goal,
            min,
            width: side,
            height: side,
            nav_epoch,
            metric: Metric::Weighted,
            distances,
            dirs,
        }
    }

    /// Unit steps are independent of the cost used for sidewalks in
    /// weighted pedestrian routing.
    pub fn build(
        goal: StoreyPosition,
        radius: i32,
        nav_epoch: u64,
        mut can_enter: impl FnMut(Point, Point) -> bool,
    ) -> Self {
        let mut field = Self::build_weighted(goal, radius, nav_epoch, |from, to| {
            can_enter(from, to).then_some(1)
        });
        field.metric = Metric::Steps;
        field
    }

    fn supports(&self, metric: Metric, radius: i32, epoch: u64) -> bool {
        self.nav_epoch == epoch
            && self.metric == metric
            && self.width / 2 >= radius.clamp(4, 128) as usize
    }

    pub(crate) fn covers(&self, p: Point) -> bool {
        self.index(p).is_some()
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

    /// Shortest step count for a uniform field, or total edge cost for
    /// a weighted field. The goal has distance zero in either metric.
    #[inline]
    pub fn distance(&self, from: Point) -> Option<u16> {
        let d = self.distances[self.index(from)?];
        (d != u16::MAX).then_some(d)
    }
}

/// Bounded O(1) LRU cache of shared weighted Dijkstra Flow Fields.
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

    /// Fetch or build a weighted Dial's Dijkstra flow field respecting sidewalk/crosswalk/road costs.
    pub(crate) fn peek_weighted(&self, goal: StoreyPosition, epoch: u64) -> Option<&FlowField> {
        self.peek(goal, epoch)
            .filter(|f| f.metric == Metric::Weighted)
    }

    pub(crate) fn get_weighted(&mut self, goal: StoreyPosition, epoch: u64) -> Option<&FlowField> {
        self.get(goal, epoch)
            .filter(|f| f.metric == Metric::Weighted)
    }

    /// A wider field remains usable as actors converge on a goal.
    /// Advance the epoch whenever the supplied edge costs change.
    pub fn get_or_build_weighted(
        &mut self,
        goal: StoreyPosition,
        radius: i32,
        nav_epoch: u64,
        step_cost: impl FnMut(Point, Point) -> Option<u32>,
    ) -> &FlowField {
        self.fields.get_or_replace_with(
            goal,
            |f| f.supports(Metric::Weighted, radius, nav_epoch),
            || FlowField::build_weighted(goal, radius, nav_epoch, step_cost),
        )
    }

    pub fn get_or_build(
        &mut self,
        goal: StoreyPosition,
        radius: i32,
        nav_epoch: u64,
        can_enter: impl FnMut(Point, Point) -> bool,
    ) -> &FlowField {
        self.fields.get_or_replace_with(
            goal,
            |f| f.supports(Metric::Steps, radius, nav_epoch),
            || FlowField::build(goal, radius, nav_epoch, can_enter),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::grid::ROADWAY_PENALTY_STEP_COST;

    #[test]
    fn shared_goal_never_reuses_a_short_field_or_the_wrong_distance_metric() {
        let goal = StoreyPosition {
            point: Point::new(-20, 7),
            level: 1,
        };
        let near = Point::new(-23, 7);
        let far = Point::new(-36, 7);
        let mut cache = FlowFieldCache::new();
        let narrow = cache.get_or_build(goal, 4, 7, |_, _| true);
        assert_eq!(narrow.distance(near), Some(3));
        assert!(!narrow.covers(far));
        assert!(cache.peek_weighted(goal, 7).is_none());
        let wider = cache.get_or_build(goal, 18, 7, |_, _| true);
        assert_eq!(wider.distance(far), Some(16));
        let road = cache.get_or_build_weighted(goal, 18, 7, |_, _| Some(ROADWAY_PENALTY_STEP_COST));
        assert_eq!(road.distance(near), Some(15));
        assert_eq!(road.distance(far), Some(80));
        let reused =
            cache.get_or_build_weighted(goal, 5, 7, |_, _| panic!("cold despite coverage"));
        assert!(reused.covers(far));
        let changed = cache.get_or_build_weighted(goal, 18, 8, |_, _| None);
        assert!(changed.covers(far));
        assert!(changed.next_step(near).is_none());
        assert_eq!(
            cache.get_or_build(goal, 18, 8, |_, _| true).distance(far),
            Some(16)
        );
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn dial_weighted_flow_field_prefers_sidewalk_and_crosswalk_over_jaywalking_roadway() {
        // Horizontal roadway strip along y = 1..=2 (`ROADWAY_PENALTY_STEP_COST = 5`),
        // except a zebra crosswalk column at x = 6 (`SIDEWALK_BASE_STEP_COST = 2`),
        // with sidewalks along y = 0 and y = 3 (`SIDEWALK_BASE_STEP_COST = 2`).
        let goal = StoreyPosition {
            point: Point::new(8, 3),
            level: 0,
        };
        let field = FlowField::build_weighted(goal, 12, 1, |_from, to| {
            let is_road = to.y == 1 || to.y == 2;
            let is_crosswalk = is_road && to.x == 6;
            let base = if is_road {
                ROADWAY_PENALTY_STEP_COST
            } else {
                SIDEWALK_BASE_STEP_COST
            };
            Some(step_cost_with_crosswalk(base, is_crosswalk))
        });

        // Walk from (5, 0) to (8, 3): optimal path walks east along sidewalk to crosswalk x=6,
        // crosses at x=6 (cost 2/step instead of 5/step), then continues east to (8, 3).
        let mut cur = Point::new(5, 0);
        let mut crossed_at_x = None;
        for _ in 0..20 {
            if cur == goal.point {
                break;
            }
            let Some(next) = field.next_step(cur) else {
                break;
            };
            if next.y == 1 || next.y == 2 {
                crossed_at_x = Some(next.x);
            }
            cur = next;
        }
        assert_eq!(cur, goal.point);
        assert_eq!(
            crossed_at_x,
            Some(6),
            "Dial's weighted flow field must route pedestrians through crosswalk x=6 instead of jaywalking"
        );
    }
}
