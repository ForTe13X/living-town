//! Short approaches between the retained county grid and settlement streets.

use std::{cmp::Reverse, collections::BinaryHeap};

use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::{
    Point,
    district::{BuildingLot, District, Ground},
    region::{CountyRoadSegment, RegionAtlas, Settlement},
};

use super::{
    distance, distance_squared,
    roads::{Leg, StitchedRoads, append_route, bin_at},
};

const MAX_APPROACH: u32 = 240;
const MAX_VISITS: usize = 6_000;
const COUNTY_SETBACKS: [usize; 7] = [0, 4, 10, 20, 36, 56, 80];
const CARDINAL: [(i32, i32); 4] = [(0, -1), (-1, 0), (1, 0), (0, 1)];

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum CountyJoinStatus {
    /// The joined route uses both sides of the original centerline crossing.
    Direct,
    /// The joined route leaves the county alignment at a nearby dry approach.
    Shifted,
    /// The bounded search found no approach that protects parcels and water.
    Unserved,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CountyConnection {
    pub settlement: u32,
    pub outside: Point,
    pub entry: Point,
    pub status: CountyJoinStatus,
    waypoints: Vec<Point>,
}

impl CountyConnection {
    /// Exact cardinal route, starting on the existing county road and ending
    /// at an existing district street junction.
    pub fn route(&self) -> Option<Vec<Point>> {
        if self.waypoints.is_empty() {
            return None;
        }
        let mut route = Vec::new();
        append_route(
            self.waypoints.windows(2).map(|pair| (pair[0], pair[1])),
            &mut route,
            usize::MAX,
        );
        Some(route)
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct CountyJoins {
    pub(super) entries: Vec<CountyConnection>,
    bins: FxHashMap<Point, Vec<Leg>>,
}

impl CountyJoins {
    pub(super) fn new(atlas: &RegionAtlas, stitched: &StitchedRoads, version: u32) -> Self {
        let index = settlement_bins(atlas.settlements());
        let segments: Vec<_> = atlas.county_segments().collect();
        let per_segment: Vec<Vec<CountyConnection>> = segments
            .into_par_iter()
            .map(|segment| {
                let sites = adjacent_settlements(segment, &index);
                if sites.is_empty() {
                    return Vec::new();
                }
                let mut planner = Planner {
                    atlas,
                    stitched,
                    version,
                    lots: FxHashMap::default(),
                };
                let mut track = Vec::new();
                append_route(
                    std::iter::once((segment.from, segment.to)),
                    &mut track,
                    usize::MAX,
                );
                let mut joined = Vec::new();
                let mut previous = owner(&sites, track[0]);
                for (idx, &point) in track.iter().enumerate().skip(1) {
                    let next = owner(&sites, point);
                    match (previous, next) {
                        (None, Some(site)) => joined.push(planner.join(site, &track, idx - 1, idx)),
                        (Some(site), None) => joined.push(planner.join(site, &track, idx, idx - 1)),
                        _ => {}
                    }
                    previous = next;
                }
                joined
            })
            .collect();
        let entries: Vec<CountyConnection> = per_segment.into_iter().flatten().collect();
        let mut bins: FxHashMap<Point, Vec<Leg>> = FxHashMap::default();
        for connection in &entries {
            for pair in connection.waypoints.windows(2) {
                let leg = Leg {
                    from: pair[0],
                    to: pair[1],
                    half_width: 1,
                };
                for bin in leg.bins() {
                    bins.entry(bin).or_default().push(leg);
                }
            }
        }
        Self { entries, bins }
    }

    pub(super) fn legs_in_bin(&self, bin: Point) -> impl Iterator<Item = Leg> + '_ {
        self.bins.get(&bin).into_iter().flatten().copied()
    }

    pub(super) fn covers(&self, point: Point) -> bool {
        self.legs_in_bin(bin_at(point)).any(|leg| leg.covers(point))
    }
}

fn settlement_bins(settlements: &[Settlement]) -> FxHashMap<Point, Vec<Settlement>> {
    let mut index = FxHashMap::<_, Vec<_>>::default();
    for &site in settlements {
        let min = bin_at(Point::new(
            site.center.x - site.radius,
            site.center.y - site.radius,
        ));
        let max = bin_at(Point::new(
            site.center.x + site.radius,
            site.center.y + site.radius,
        ));
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                index.entry(Point::new(x, y)).or_default().push(site);
            }
        }
    }
    index
}

fn adjacent_settlements(
    segment: CountyRoadSegment,
    index: &FxHashMap<Point, Vec<Settlement>>,
) -> Vec<Settlement> {
    let lo = Point::new(
        segment.from.x.min(segment.to.x),
        segment.from.y.min(segment.to.y),
    );
    let hi = Point::new(
        segment.from.x.max(segment.to.x),
        segment.from.y.max(segment.to.y),
    );
    let min = bin_at(lo);
    let max = bin_at(hi);
    let mut sites = Vec::new();
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            for &site in index.get(&Point::new(x, y)).into_iter().flatten() {
                let nearest = Point::new(
                    site.center.x.clamp(lo.x, hi.x),
                    site.center.y.clamp(lo.y, hi.y),
                );
                if distance_squared(nearest, site.center) <= i64::from(site.radius).pow(2) {
                    sites.push(site);
                }
            }
        }
    }
    sites.sort_unstable_by_key(|site| site.id);
    sites.dedup_by_key(|site| site.id);
    sites
}

fn owner(sites: &[Settlement], point: Point) -> Option<Settlement> {
    sites
        .iter()
        .filter_map(|&site| {
            let distance = distance_squared(site.center, point);
            (distance <= i64::from(site.radius).pow(2)).then_some((distance, site))
        })
        .min_by_key(|&(distance, site)| (distance, site.id))
        .map(|(_, site)| site)
}

struct Planner<'a> {
    atlas: &'a RegionAtlas,
    stitched: &'a StitchedRoads,
    version: u32,
    lots: FxHashMap<(u32, Point), Vec<BuildingLot>>,
}

impl Planner<'_> {
    fn join(
        &mut self,
        site: Settlement,
        track: &[Point],
        outside: usize,
        entry: usize,
    ) -> CountyConnection {
        let mut result = CountyConnection {
            settlement: site.id,
            outside: track[outside],
            entry: track[entry],
            status: CountyJoinStatus::Unserved,
            waypoints: Vec::new(),
        };
        let district = District::for_version(self.atlas.seed(), site, self.version);
        let key = district.block_at(result.entry).key;
        let mut goals = (-2..=2)
            .flat_map(|y| {
                (-2..=2).map(move |x| district.block(Point::new(key.x + x, key.y + y)).rect.min)
            })
            .filter(|&point| {
                distance(point, result.entry) <= MAX_APPROACH
                    && self
                        .atlas
                        .sample(point)
                        .is_some_and(|s| !s.water && s.settlement == Some(site))
            })
            .collect::<Vec<_>>();
        goals.sort_unstable_by_key(|&point| (distance(point, result.entry), point));
        goals.truncate(8);

        let starts = COUNTY_SETBACKS
            .into_iter()
            .filter_map(|setback| {
                let index = if outside < entry {
                    outside.checked_sub(setback)?
                } else {
                    outside.checked_add(setback)?
                };
                let &point = track.get(index)?;
                self.atlas
                    .sample(point)
                    .is_some_and(|s| s.settlement.is_none() && !s.water)
                    .then_some(point)
            })
            .collect::<Vec<_>>();
        if starts.is_empty() || goals.is_empty() {
            return result;
        }
        let mut search = Search {
            planner: self,
            site,
            center: result.entry,
            clear: FxHashMap::default(),
        };
        let route = search
            .straight(&starts, &goals)
            .or_else(|| search.route(&starts, &goals));
        if let Some(route) = route {
            result.status = if route
                .windows(2)
                .any(|pair| pair == [result.outside, result.entry])
            {
                CountyJoinStatus::Direct
            } else {
                CountyJoinStatus::Shifted
            };
            result.waypoints = simplify(&route);
        }
        result
    }

    fn ground_clear(&mut self, point: Point, site: Settlement) -> bool {
        let Some(sample) = self.atlas.sample(point) else {
            return false;
        };
        if sample.water {
            // Existing bridge surfaces can be reused. A short county approach
            // never creates an unplanned crossing or widens an existing deck.
            return self.stitched.covers(point)
                || (sample.settlement.is_none() && self.atlas.county_road(point));
        }
        let Some(anchor) = sample.settlement else {
            return true;
        };
        if anchor != site {
            return false;
        }
        let district = District::for_version(self.atlas.seed(), site, self.version);
        let block = district.block_at(point);
        district.ground(block, point) != Ground::Yard
            || !self
                .lots
                .entry((site.id, block.key))
                .or_insert_with(|| district.lots(block))
                .iter()
                .any(|lot| lot.contains(point))
    }
}

struct Search<'p, 'a> {
    planner: &'p mut Planner<'a>,
    site: Settlement,
    center: Point,
    clear: FxHashMap<Point, bool>,
}

impl Search<'_, '_> {
    fn clear(&mut self, point: Point) -> bool {
        *self.clear.entry(point).or_insert_with(|| {
            std::iter::once((0, 0)).chain(CARDINAL).all(|(dx, dy)| {
                self.planner
                    .ground_clear(Point::new(point.x + dx, point.y + dy), self.site)
            })
        })
    }

    fn straight(&mut self, starts: &[Point], goals: &[Point]) -> Option<Vec<Point>> {
        let mut path = Vec::new();
        for &start in starts {
            for &goal in goals {
                if distance(start, goal) > MAX_APPROACH {
                    continue;
                }
                for bend in [Point::new(start.x, goal.y), Point::new(goal.x, start.y)] {
                    path.clear();
                    append_route(
                        [(start, bend), (bend, goal)].into_iter(),
                        &mut path,
                        usize::MAX,
                    );
                    if path.iter().all(|&point| {
                        distance(point, self.center) <= MAX_APPROACH && self.clear(point)
                    }) {
                        return Some(path);
                    }
                }
            }
        }
        None
    }

    fn route(&mut self, starts: &[Point], goals: &[Point]) -> Option<Vec<Point>> {
        let estimate = |point| {
            goals
                .iter()
                .map(|&goal| distance(point, goal))
                .min()
                .unwrap_or(0)
        };
        let mut pending = BinaryHeap::new();
        let mut scores = FxHashMap::default();
        for &start in starts {
            if self.clear(start) {
                pending.push(Reverse((estimate(start), 0, start)));
                scores.insert(start, (0, start));
            }
        }

        let mut visits = 0;
        while let Some(Reverse((_, travelled, point))) = pending.pop() {
            if scores[&point].0 != travelled {
                continue;
            }
            if goals.contains(&point) {
                let mut path = vec![point];
                let mut cursor = point;
                while scores[&cursor].1 != cursor {
                    cursor = scores[&cursor].1;
                    path.push(cursor);
                }
                path.reverse();
                return Some(path);
            }
            visits += 1;
            if visits >= MAX_VISITS {
                break;
            }
            for (dx, dy) in CARDINAL {
                let next = Point::new(point.x + dx, point.y + dy);
                let score = travelled + 1;
                let lower_bound = score + estimate(next);
                if lower_bound <= MAX_APPROACH
                    && distance(next, self.center) <= MAX_APPROACH / 2
                    && scores
                        .get(&next)
                        .is_none_or(|(distance, _)| score < *distance)
                    && self.clear(next)
                {
                    scores.insert(next, (score, point));
                    pending.push(Reverse((lower_bound, score, next)));
                }
            }
        }
        None
    }
}

fn simplify(path: &[Point]) -> Vec<Point> {
    let mut waypoints = vec![path[0]];
    for cells in path.windows(3) {
        if distance(cells[0], cells[2]) != 2
            || (cells[0].x != cells[2].x && cells[0].y != cells[2].y)
        {
            waypoints.push(cells[1]);
        }
    }
    waypoints.push(path[path.len() - 1]);
    waypoints
}
