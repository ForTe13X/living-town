//! Entrance, pavement and crosswalk geometry shared by planning and display.
//! World positions stay double precision until a client chooses a render origin.
use super::{RegionalWorld, SharedPlanCache, StreetPlan};
use crate::{CHUNK_SIZE, ChunkCoord, Point, Terrain};
use rustc_hash::{FxHashMap, FxHashSet as HashSet};
use std::{
    collections::VecDeque,
    sync::{Arc, OnceLock},
};

const MAX_ROAD_SEARCH_M: i32 = 84;
const MAX_DETOUR_M: i32 = 10;
const CLEARANCE_MARGIN: i32 = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Entrance {
    pub site: Point,
    pub min: Point,
    pub max: Point,
    pub door: Point,
    pub facing: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrontageBlocker {
    BlockedThreshold,
    NoStreetWithinReach,
    Disconnected(Point),
}

#[derive(Debug, PartialEq)]
pub struct FrontagePlan {
    pub entrance: Entrance,
    pub road: Result<Point, FrontageBlocker>,
    pub path: Vec<[f64; 2]>,
    pub clearance: Vec<[f64; 2]>,
}

struct IndexedEntrance {
    spec: Entrance,
    plan: OnceLock<Arc<FrontagePlan>>,
}

pub(super) struct FrontageIndex {
    entries: Vec<IndexedEntrance>,
    by_chunk: FxHashMap<ChunkCoord, Vec<usize>>,
    pinned_plans: SharedPlanCache<(usize, Point), FrontagePlan>,
}

impl RegionalWorld {
    /// Active plaza, modular and compact sites intersecting a chunk or its
    /// 40 m planting and road margin. This does not materialise paths.
    pub fn nearby_site_entrances(
        &self,
        coord: ChunkCoord,
        pinned: Option<Point>,
    ) -> impl Iterator<Item = Entrance> + '_ {
        let origin = coord.origin();
        let index = self
            .street_cache
            .entrances
            .get_or_init(|| FrontageIndex::build(self));
        index
            .by_chunk
            .get(&coord)
            .into_iter()
            .flatten()
            .map(|&i| index.entries[i].spec)
            .filter(move |s| {
                s.max.x >= origin.x - 40
                    && s.min.x <= origin.x + CHUNK_SIZE + 40
                    && s.max.y >= origin.y - 40
                    && s.min.y <= origin.y + CHUNK_SIZE + 40
                    && !self.is_legacy_building_suppressed(s.site, pinned)
            })
    }
}

impl FrontageIndex {
    pub(super) fn build(region: &RegionalWorld) -> Self {
        let mut index = Self {
            entries: Vec::new(),
            by_chunk: FxHashMap::default(),
            pinned_plans: SharedPlanCache::new(128),
        };
        let mut add = |spec: Entrance| {
            let i = index.entries.len();
            index.entries.push(IndexedEntrance {
                spec,
                plan: OnceLock::new(),
            });
            // Include neighbouring owners even when the street edge crosses
            // a chunk seam or the door is on a long building's far wall.
            let reach = MAX_ROAD_SEARCH_M + MAX_DETOUR_M + CLEARANCE_MARGIN + 6;
            let lo = Point::new(spec.min.x - reach, spec.min.y - reach).chunk();
            let hi = Point::new(spec.max.x + reach, spec.max.y + reach).chunk();
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    index
                        .by_chunk
                        .entry(ChunkCoord::new(x, y))
                        .or_default()
                        .push(i);
                }
            }
        };
        let features = region.features();
        let south = |site, min, max, door| Entrance {
            site,
            min,
            max,
            door,
            facing: 0,
        };
        if features.urban_planning_v1 {
            for site in region.third_places() {
                // The plaza doorway leads to the washroom. Its public frontage stays on the promenade.
                add(south(site.id, site.min, site.max, site.id));
            }
        }
        if features.modular_variants_v1 {
            for site in region.modular_variants() {
                add(Entrance {
                    site: site.id,
                    min: site.min,
                    max: site.max,
                    door: site.plan.door,
                    facing: site.facing,
                });
            }
        }
        if features.nts_micro {
            for unit in region.nts_micro_units() {
                add(south(unit.id, unit.min, unit.max, unit.plan.door));
            }
        }
        index
    }

    pub(super) fn append(
        &self,
        region: &RegionalWorld,
        coord: ChunkCoord,
        pinned: Option<Point>,
        out: &mut StreetPlan,
    ) {
        let Some(ids) = self.by_chunk.get(&coord) else {
            return;
        };
        let origin = coord.origin();
        let near = |x: f64, n: i32| {
            x >= f64::from(n - CLEARANCE_MARGIN)
                && x <= f64::from(n + CHUNK_SIZE + CLEARANCE_MARGIN)
        };
        for &i in ids {
            let entry = &self.entries[i];
            if region.is_legacy_building_suppressed(entry.spec.site, pinned) {
                continue;
            }
            // A session can restore a suppressed footprint. Key the nearby
            // routes by that building without unbounding the global cache.
            let plan = if let Some(id) = pinned.filter(|id| {
                id.x.abs_diff(entry.spec.door.x) <= 256
                    && id.y.abs_diff(entry.spec.door.y) <= 256
                    && region.is_legacy_building_suppressed(*id, None)
            }) {
                self.pinned_plans.get_or_init((i, id), || {
                    Arc::new(FrontagePlan::build(region, entry.spec, Some(id)))
                })
            } else {
                Arc::clone(
                    entry
                        .plan
                        .get_or_init(|| Arc::new(FrontagePlan::build(region, entry.spec, None))),
                )
            };
            if entry.spec.min.chunk() == coord {
                out.frontages.push(Arc::clone(&plan));
            }
            out.clearance.extend(
                plan.clearance
                    .iter()
                    .filter(|p| near(p[0], origin.x) && near(p[1], origin.y)),
            );
        }
    }
}

fn is_road_tile(region: &RegionalWorld, p: Point) -> bool {
    let atlas = region.atlas();
    atlas.has_road_at(p) || atlas.county_road(p) || region.tile(p).terrain == Terrain::Road
}

pub fn facing_dir(facing: u8) -> (i32, i32) {
    match facing % 4 {
        0 => (0, 1),  // South (+Z)
        1 => (-1, 0), // West (-X)
        2 => (0, -1), // North (-Z)
        _ => (1, 0),  // East (+X)
    }
}

fn find_nearest_road_edge(
    region: &RegionalWorld,
    start: Point,
    facing: u8,
    passable: impl Fn(Point) -> bool,
) -> Option<Point> {
    let sc = start.chunk();
    let rad = (MAX_ROAD_SEARCH_M + CHUNK_SIZE - 1) / CHUNK_SIZE;
    let ng_enabled = region.features().non_grid_towns;
    let mut ng_active_chunks = HashSet::default();
    let mut ng_segs: Vec<([f64; 2], [f64; 2], f64)> = Vec::new();
    if ng_enabled {
        let mut seen = HashSet::default();
        for cy in (sc.y - rad)..=(sc.y + rad) {
            for cx in (sc.x - rad)..=(sc.x + rad) {
                let cc = ChunkCoord::new(cx, cy);
                let edges = region.non_grid_road_edges_in_chunk(cc);
                let parcels = region.non_grid_parcels_in_chunk(cc);
                if region.chunk_inside_non_grid_town_core(cc)
                    && (!edges.is_empty() || !parcels.is_empty())
                {
                    ng_active_chunks.insert(cc);
                }
                for edge in edges {
                    if !seen.insert(edge.id) {
                        continue;
                    }
                    let lim = f64::from(edge.tier.half_width_m()) + 1.05;
                    let lim2 = lim * lim;
                    for w in edge.points.windows(2) {
                        ng_segs.push((w[0], w[1], lim2));
                    }
                }
            }
        }
    }
    let hits_road = |p: Point| -> bool {
        if !ng_segs.is_empty() {
            let wx = f64::from(p.x);
            let wz = f64::from(p.y);
            if ng_segs.iter().any(|&(a, b, lim2)| {
                super::point_to_seg_dist_sq_2d(wx, wz, a[0], a[1], b[0], b[1]) <= lim2
            }) {
                return true;
            }
        }
        // Only treat legacy grid/county tiles as rendered roads on chunks where non-grid streets
        // have NOT replaced them (the road layer must own the asphalt).
        !ng_active_chunks.contains(&p.chunk()) && is_road_tile(region, p)
    };
    let mut best: Option<(i32, Point)> = None;
    for dist in 1..=MAX_ROAD_SEARCH_M {
        if let Some((bd, _)) = best
            && dist * 10 > bd
        {
            break;
        }
        // Visit only the perimeter, in a stable tie-break order.
        for dy in -dist..=dist {
            let step = if dy.abs() == dist {
                1
            } else {
                (dist * 2) as usize
            };
            for dx in (-dist..=dist).step_by(step) {
                let p = Point::new(start.x + dx, start.y + dy);
                if !p.in_bounds() || !hits_road(p) {
                    continue;
                }
                // Bias cleanly straight ahead along the building's true `facing` direction.
                let (fx, fz) = facing_dir(facing);
                let forward = dx * fx + dy * fz;
                let lateral = (dx * fz - dy * fx).abs();
                let manhattan = dx.abs() + dy.abs();
                let side_pen = if forward >= 0 {
                    lateral * 2
                } else {
                    lateral * 3 + 120
                };
                let score = manhattan * 10 + side_pen;
                if best.is_none_or(|(bd, _)| score < bd) && passable(p) {
                    best = Some((score, p));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

impl FrontagePlan {
    fn build(region: &RegionalWorld, entrance: Entrance, pinned: Option<Point>) -> Self {
        let Entrance {
            min,
            max,
            door,
            facing,
            ..
        } = entrance;
        let (dx, dz) = facing_dir(facing);
        let mut plan = Self {
            entrance,
            road: Err(FrontageBlocker::BlockedThreshold),
            path: Vec::new(),
            clearance: [2, 5]
                .map(|m| [f64::from(door.x + dx * m), f64::from(door.y + dz * m)])
                .to_vec(),
        };
        let passable = |p: Point| {
            if !p.in_bounds() || (p.x >= min.x && p.x < max.x && p.y >= min.y && p.y < max.y) {
                return false;
            }
            let (tile, building) = region.project_ground(p, region.tile(p), pinned);
            building.is_none()
                && !region.is_restricted_vehicle_zone(p)
                && !region.point_blocked_by_non_grid_building(p, pinned)
                && !matches!(
                    tile.terrain,
                    Terrain::Water | Terrain::Floor | Terrain::Rock
                )
        };
        let Some(landing) = (1..=3)
            .map(|i| Point::new(door.x + dx * i, door.y + dz * i))
            .take_while(|&p| passable(p))
            .last()
        else {
            return plan;
        };
        let Some(road) = find_nearest_road_edge(region, landing, facing, passable) else {
            plan.road = Err(FrontageBlocker::NoStreetWithinReach);
            return plan;
        };
        let Some(walk) = walk_to_road(landing, road, dx != 0, passable) else {
            plan.road = Err(FrontageBlocker::Disconnected(road));
            return plan;
        };
        plan.road = Ok(road);
        let edge = match facing % 4 {
            0 => [f64::from(door.x), f64::from(max.y) + 1.2],
            1 => [f64::from(min.x) - 1.2, f64::from(door.y)],
            2 => [f64::from(door.x), f64::from(min.y) - 1.2],
            _ => [f64::from(max.x) + 1.2, f64::from(door.y)],
        };
        if landing.x.abs_diff(door.x) + landing.y.abs_diff(door.y) == 3 {
            plan.path.push(edge);
        }
        plan.path
            .extend(walk.iter().map(|p| [f64::from(p.x), f64::from(p.y)]));
        plan.path.dedup();
        for seg in plan.path.windows(2) {
            let [a, b] = [seg[0], seg[1]];
            let (ux, uz) = (b[0] - a[0], b[1] - a[1]);
            let steps = (ux.hypot(uz) / 2.5).ceil().max(1.) as i32;
            for s in 0..=steps {
                let t = f64::from(s) / f64::from(steps);
                plan.clearance.push([a[0] + t * ux, a[1] + t * uz]);
            }
        }
        if let [.., a, b] = plan.path.as_slice() {
            let (x, z) = (b[0] - a[0], b[1] - a[1]);
            let len = x.hypot(z).max(1e-6);
            for m in [2.4, 5.2] {
                plan.clearance
                    .push([b[0] + m * x / len, b[1] + m * z / len]);
            }
        }
        plan
    }
}

/// Check both legs of each direct route. A bounded search around obstructions
/// is only needed when both fail. Never join two valid endpoints through a wall.
fn walk_to_road(
    start: Point,
    goal: Point,
    x_first: bool,
    passable: impl Fn(Point) -> bool,
) -> Option<Vec<Point>> {
    let leg = |a: Point, b: Point| {
        let (dx, dz) = ((b.x - a.x).signum(), (b.y - a.y).signum());
        let steps = (a.x - b.x).abs().max((a.y - b.y).abs());
        (0..=steps).all(|i| passable(Point::new(a.x + dx * i, a.y + dz * i)))
    };
    if !passable(start) || !passable(goal) {
        return None;
    }
    let x = Point::new(goal.x, start.y);
    let z = Point::new(start.x, goal.y);
    let order = if x_first { [x, z] } else { [z, x] };
    for via in order {
        if leg(start, via) && leg(via, goal) {
            return Some(vec![start, via, goal]);
        }
    }
    let mut queue = VecDeque::from([start]);
    let mut parent = FxHashMap::default();
    parent.insert(start, start);
    let mut seen = HashSet::default();
    seen.insert(start);
    let inside =
        |v: i32, a: i32, b: i32| (a.min(b) - MAX_DETOUR_M..=a.max(b) + MAX_DETOUR_M).contains(&v);
    while let Some(p) = queue.pop_front() {
        if p == goal {
            let mut path = vec![goal];
            let mut at = goal;
            let mut last = None;
            while at != start {
                let prev = parent[&at];
                let dir = (at.x - prev.x, at.y - prev.y);
                if last.is_some_and(|d| d != dir) {
                    path.push(at);
                }
                last = Some(dir);
                at = prev;
            }
            path.push(start);
            path.reverse();
            return Some(path);
        }
        for (vx, vz) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let q = Point::new(p.x + vx, p.y + vz);
            if inside(q.x, start.x, goal.x)
                && inside(q.y, start.y, goal.y)
                && seen.insert(q)
                && passable(q)
            {
                parent.insert(q, p);
                queue.push_back(q);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_legs_and_detours_respect_access_across_chunk_seams() {
        let start = Point::new(-2, -3);
        let end = Point::new(4, 2);
        let blocked = |p: Point| p == Point::new(4, -1) || p == Point::new(1, 2);
        let path =
            walk_to_road(start, end, true, |p| !blocked(p)).expect("connected around both walls");
        assert_eq!(path.first(), Some(&start));
        assert_eq!(path.last(), Some(&end));
        assert!(path.len() >= 4);
        for pair in path.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            assert!(a.x == b.x || a.y == b.y);
            for x in a.x.min(b.x)..=a.x.max(b.x) {
                for z in a.y.min(b.y)..=a.y.max(b.y) {
                    assert!(!blocked(Point::new(x, z)));
                }
            }
        }
        assert!(walk_to_road(start, end, false, |p| p.x != 0).is_none());
    }
}
