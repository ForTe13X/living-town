//! A parked vehicle needs both a road connection and a door onto the
//! pedestrian network. A local parking manoeuvre alone proves neither.
//! Keep component labels inside one search. Occupancy and locks can change
//! between searches, and neither belongs to the generated road atlas.
use super::*;
use crate::nav::{DIRS, local_astar_weighted};
use rustc_hash::FxHashSet;
use std::collections::BinaryHeap;
use worldgen::CHUNK_SIZE;

fn radius(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x).max(a.y.abs_diff(b.y))
}

/// Certify a path out of a local window. A failed search exhausts the
/// component and can reject every other curb in it without re-searching.
fn reaches_boundary(
    start: Point,
    center: Point,
    limit: u32,
    rejected: &mut FxHashSet<Point>,
    mut link: impl FnMut(Point, Point) -> bool,
) -> bool {
    if rejected.contains(&start) {
        return false;
    }
    let mut seen = FxHashSet::default();
    seen.insert(start);
    let mut open = BinaryHeap::from([(radius(center, start), start)]);
    while let Some((distance, current)) = open.pop() {
        if distance >= limit {
            return true;
        }
        for (dx, dy, _) in DIRS {
            let next = Point::new(current.x + dx, current.y + dy);
            if !next.in_bounds() || seen.contains(&next) || rejected.contains(&next) {
                continue;
            }
            if link(current, next) {
                seen.insert(next);
                open.push((radius(center, next), next));
            }
        }
    }
    rejected.extend(seen);
    false
}

impl Sandbox {
    /// Necessary local test before issuing a rolling long-distance route.
    /// The last window is searched backwards: a departure edge need not
    /// be a legitimate entry at a narrow turn beside parked vehicles.
    pub(crate) fn road_endpoints_open(&self, from: Point, to: Point, kind: VehicleKind) -> bool {
        let limit = (2 * CHUNK_SIZE) as u32;
        if radius(from, to) <= limit {
            return true;
        }
        [false, true].into_iter().all(|incoming| {
            let p = if incoming { to } else { from };
            reaches_boundary(p, p, limit, &mut FxHashSet::default(), |a, b| {
                let (a, b) = if incoming { (b, a) } else { (a, b) };
                self.drive_step_cost_at_ground(a, b, kind).is_ok()
            })
        })
    }

    /// A continuous sequence of actual drive steps proves the same radius
    /// as the flood search in road_endpoints_open. Check both ends in travel
    /// direction. Return the proved departure so it need not be routed again.
    pub(crate) fn open_road_approaches(&self, tiles: &[Point], kind: VehicleKind) -> Option<usize> {
        let limit = (2 * CHUNK_SIZE) as u32;
        let start = *tiles.first()?;
        let end = *tiles.last()?;
        let last = tiles.len() - 1;
        let outward = tiles
            .iter()
            .take(1 + crate::nav::CORRIDOR_WINDOW_METRES as usize)
            .position(|&p| radius(start, p) >= limit)?;
        let inward = tiles
            .iter()
            .rev()
            .take(1 + crate::nav::CORRIDOR_WINDOW_METRES as usize)
            .position(|&p| radius(end, p) >= limit)?;
        tiles[..=outward]
            .windows(2)
            .chain(tiles[last - inward..].windows(2))
            .all(|pair| {
                self.drive_step_cost_at_ground(pair[0], pair[1], kind)
                    .is_ok()
            })
            .then_some(outward)
    }

    /// Search for a through-road stop. A local driveway may still be
    /// used for parking or short trips with `curb_access`.
    pub fn nearest_curb(
        &self,
        center: Point,
        radius: i32,
        kind: VehicleKind,
    ) -> Option<(Point, CurbAccess)> {
        self.trip_curb(center, radius, kind, None, |_, _| Some((0, ())))
    }

    /// Find a connected stop near a destination. The preference returns
    /// extra metres and a tie-breaker, or None to exclude a site. When an
    /// approach is supplied, verify an outdoor walk from the actual door
    /// with the proposed vehicle occupying the curb.
    pub fn trip_curb<K: Ord>(
        &self,
        center: Point,
        radius: i32,
        kind: VehicleKind,
        walk_to: Option<Point>,
        mut preference: impl FnMut(Point, CurbAccess) -> Option<(u32, K)>,
    ) -> Option<(Point, CurbAccess)> {
        if !center.in_bounds()
            || radius < 0
            || !kind.is_player_drivable()
            || walk_to.is_some_and(|p| !self.is_walkable_approach(p))
        {
            return None;
        }
        let mut rejected = FxHashSet::default();
        let mut best = None;
        let limit = (radius as u32).saturating_add((2 * CHUNK_SIZE) as u32);
        for r in 0..=radius {
            for dy in -r..=r {
                let stride = if dy.abs() == r { 1 } else { 2 * r };
                for dx in (-r..=r).step_by(stride as usize) {
                    let at = Point::new(center.x.saturating_add(dx), center.y.saturating_add(dy));
                    if !at.in_bounds() || rejected.contains(&at) {
                        continue;
                    }
                    let Some(access) = self.curb_access(at, kind) else {
                        continue;
                    };
                    let Some((extra, tie)) = preference(at, access) else {
                        continue;
                    };
                    let rank = ((r as u32).saturating_add(extra), tie);
                    if best.as_ref().is_some_and(|(old, _, _)| *old <= rank) {
                        continue;
                    }
                    if !reaches_boundary(at, center, limit, &mut rejected, |a, b| {
                        self.road_link_open(a, b, kind)
                    }) {
                        continue;
                    }
                    if let Some(goal) = walk_to
                        && !self.can_walk_from_stop(at, access, kind, goal)
                    {
                        continue;
                    }
                    best = Some((rank, at, access));
                }
            }
            if best
                .as_ref()
                .is_some_and(|((score, _), _, _)| *score <= r as u32)
            {
                break;
            }
        }
        best.map(|(_, at, access)| (at, access))
    }

    /// A curb serves an exterior approach. Walking through the entrance
    /// and opening the door are a separate part of the visit.
    pub fn is_walkable_approach(&self, point: Point) -> bool {
        point.in_bounds()
            && !self.is_indoor_or_building_tile(point)
            && self.ground_is_walkable(point)
    }

    /// Validate the final choice of pedestrian destination against the
    /// same parked body and door geometry as the curb search.
    pub fn curb_serves(&self, at: Point, kind: VehicleKind, goal: Point) -> bool {
        self.is_walkable_approach(goal)
            && self
                .curb_access(at, kind)
                .is_some_and(|access| self.can_walk_from_stop(at, access, kind, goal))
    }

    fn can_walk_from_stop(
        &self,
        at: Point,
        access: CurbAccess,
        kind: VehicleKind,
        goal: Point,
    ) -> bool {
        let exit = access.pedestrian_exit;
        if exit == goal {
            return true;
        }
        let marked = self.parking.index().bay_at(at, kind).is_some();
        let (center, [c, s]) = self.curb_frame(at, kind, access.facing, marked);
        let [half_length, half_width] = kind.road_half_extents();
        let pad = 2 * CHUNK_SIZE;
        let bounds = crate::nav::long_route::corridor_bounds(exit, goal, pad);
        local_astar_weighted(exit, goal, false, Some(bounds), 16_384, 1, None, |a, b| {
            let dx = f64::from(b.x) - center[0];
            let dz = f64::from(b.y) - center[1];
            if ((dx * c + dz * s).abs() <= half_length + 0.12
                && (dz * c - dx * s).abs() <= half_width + 0.12)
                || self.is_indoor_or_building_tile(b)
            {
                return None;
            }
            self.ground_step_between(a, b).then_some(1)
        })
        .is_some()
    }
}
