//! Fit local shuttle circuits and their pedestrian contacts after district frontage is final.
mod geometry;

use rustc_hash::FxHashMap;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{Feature, Point, Terrain};

use super::{
    ParkFieldhouseSurface, RegionalWorld, TractParcelKind, TractTile, UrbanCrossingTile,
    UrbanDistrict,
};
use geometry::Circuit;

const CARDINAL: [[i32; 2]; 4] = [[1, 0], [0, 1], [-1, 0], [0, -1]];
const WALK_METRES: usize = 98;
const BERTH_SEPARATION: usize = 24;
pub(super) const BODY_HALF_LENGTH: f32 = 4.13;
pub(super) const BODY_HALF_WIDTH: f32 = 1.305;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BusPose {
    /// World metres using the same integer tile centres as the lane and its stops.
    pub center: [f32; 2],
    pub forward: [f32; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum BusStopKind {
    Homes,
    Fieldhouse,
    CommunityServices,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BusShelter {
    /// Centre of the front pad row. Set the model 0.5 m back from this cell.
    pub center: Point,
    /// Horizontal direction from the shelter toward the road.
    pub forward: [i32; 2],
    /// Three visitor cells followed by three bench and backing cells.
    pub pad: [Point; 6],
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BusStop {
    pub boarding: Point,
    pub destination: Point,
    pub kind: BusStopKind,
    pub lane_index: usize,
    pub forward: [i32; 2],
    pub pole: Point,
    pub shelter: Option<BusShelter>,
    /// The destination doorway and its signed walk to the curbside contact, including both ends.
    pub walk: Vec<Point>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct BusLoop {
    pub id: Point,
    pub stops: [BusStop; 2],
    /// Stable cardinal street addresses for the loop clock. Use the pose for the measured centre.
    pub lane: Vec<Point>,
    circuit: Circuit,
    sweeps: Vec<Vec<Point>>,
}

impl BusLoop {
    pub fn pose(&self, index: usize) -> BusPose {
        self.sample_pose(index, 0.0)
    }

    pub fn sample_pose(&self, index: usize, fraction: f32) -> BusPose {
        self.circuit
            .pose(index % self.lane.len(), fraction.clamp(0.0, 1.0))
    }

    /// The road cells touched by the vehicle while it proceeds from this index to the next.
    pub fn road_footprint(&self, index: usize) -> &[Point] {
        &self.sweeps[index % self.lane.len()]
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct BusAtlas {
    loops: BTreeMap<Point, BusLoop>,
    pub(super) pads: BTreeSet<Point>,
    pub(super) blockers: BTreeSet<Point>,
}

impl BusAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;
        let routes: Vec<BusLoop> = world
            .urban_districts()
            .par_iter()
            .filter_map(|district| fit_district(world, district))
            .collect();
        let mut fitted = Self::default();
        for route in routes {
            for stop in &route.stops {
                fitted.blockers.insert(stop.pole);
                if let Some(shelter) = stop.shelter {
                    fitted.pads.extend(shelter.pad);
                    fitted.blockers.extend(&shelter.pad[3..]);
                }
            }
            fitted.loops.insert(route.id, route);
        }
        fitted
    }
}

impl RegionalWorld {
    pub fn bus_loop(&self, id: Point) -> Option<&BusLoop> {
        self.bus.loops.get(&id)
    }

    pub fn bus_loops(&self) -> impl Iterator<Item = &BusLoop> {
        self.bus.loops.values()
    }

    pub fn bus_shelter_pad_at(&self, point: Point) -> bool {
        self.bus.pads.contains(&point)
    }
}

#[derive(Clone, Copy)]
struct Entrance {
    target: Point,
    approach: Point,
    kind: BusStopKind,
}

#[derive(Clone, Copy)]
struct Berth {
    boarding: Point,
    lane_index: usize,
    forward: [i32; 2],
    pole: Point,
    shelter: Option<BusShelter>,
}

fn fit_district(world: &RegionalWorld, district: &UrbanDistrict) -> Option<BusLoop> {
    let corners = street_corners(district)?;
    let mut survey = WalkSurvey::new(world, district);
    let mut entrances: Vec<_> = district
        .parcels
        .iter()
        .filter_map(|p| {
            let kind = match p.kind {
                TractParcelKind::Home if !p.plan_ref()?.dwellings.is_empty() => BusStopKind::Homes,
                TractParcelKind::Service => BusStopKind::CommunityServices,
                _ => return None,
            };
            Some(Entrance {
                target: p.id,
                approach: p.approach,
                kind,
            })
        })
        .collect();
    entrances.extend(
        world
            .park_fieldhouses()
            .filter(|access| access.district == district.id)
            .map(|access| Entrance {
                target: access.building,
                approach: access.public_walk[access.public_walk.len() - 2],
                kind: BusStopKind::Fieldhouse,
            }),
    );
    let approaches: Vec<_> = entrances
        .into_iter()
        .filter(|e| {
            adjacent(e.target, e.approach)
                && world.tile(e.target).feature == Some(Feature::Door)
                && world.building_id_at(e.target) == Some(e.target)
        })
        .map(|e| (e, survey.routes(e.approach, WALK_METRES)))
        .collect();

    // Overlapping circuit candidates can traverse the same kerb in
    // the same direction. The lane index belongs to this candidate.
    let mut kerbs = FxHashMap::default();
    let mut frontage = Frontage::default();
    let mut ground_cache = FxHashMap::default();
    let mut ground = |p| {
        *ground_cache.entry(p).or_insert_with(|| {
            let tile = world.tile(p);
            (tile.terrain == Terrain::Road
                && tile.feature.is_none()
                && !world.ground_detail_blocks_at(p))
            .then(|| grade(world, p))
            .flatten()
        })
    };
    corners
        .into_iter()
        .filter_map(|corners| {
            Circuit::candidates_for_version(corners, world.version)
                .into_iter()
                .find_map(|circuit| {
                    let lane = circuit.lane();
                    let berths: Vec<_> = lane
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &p)| {
                            let forward = circuit.straight_berth(i)?;
                            let berth = (*kerbs.entry((p, forward)).or_insert_with(|| {
                                frontage.berth(world, district, p, i, forward)
                            }))?;
                            Some(Berth {
                                lane_index: i,
                                ..berth
                            })
                        })
                        .collect();
                    let stops = stop_pair(&berths, &approaches, lane.len())?;
                    let sweeps: Vec<_> = (0..lane.len())
                        .map(|i| circuit.footprint(i, world, &mut ground))
                        .collect::<Option<_>>()?;
                    let crossing = sweeps.iter().flatten().any(|&p| {
                        matches!(
                            district.crossing_at(p),
                            Some(UrbanCrossingTile::Road { .. })
                        )
                    });
                    let cost = (
                        stops[1].kind != BusStopKind::Fieldhouse,
                        stops.iter().filter(|s| s.shelter.is_none()).count(),
                        !crossing,
                        stops.iter().map(|s| s.walk.len()).sum::<usize>(),
                        lane.len(),
                    );
                    Some((
                        cost,
                        BusLoop {
                            id: district.id,
                            stops,
                            lane,
                            circuit,
                            sweeps,
                        },
                    ))
                })
        })
        .min_by_key(|(cost, _)| *cost)
        .map(|(_, route)| route)
}

fn street_corners(district: &UrbanDistrict) -> Option<[[Point; 4]; 3]> {
    let mut outer = district.street_loop();
    if outer.first() == outer.last() {
        outer.pop();
    }
    let corners: Vec<_> = outer
        .iter()
        .enumerate()
        .filter_map(|(i, &p)| {
            let before = outer[(i + outer.len() - 1) % outer.len()];
            let next = outer[(i + 1) % outer.len()];
            (heading(before, p) != heading(p, next)).then_some(p)
        })
        .collect();
    let [left_front, right_front, right_back, left_back]: [Point; 4] = corners.try_into().ok()?;
    let halfway = |a: Point, b: Point| Point::new(a.x.midpoint(b.x), a.y.midpoint(b.y));
    let left_cross = halfway(left_front, left_back);
    let right_cross = halfway(right_front, right_back);
    Some([
        [left_front, right_front, right_cross, left_cross],
        [left_cross, right_cross, right_back, left_back],
        [left_front, right_front, right_back, left_back],
    ])
}

/// Consecutive candidate stops share sixteen of the eighteen pavement
/// samples. Keep the clear grade (or the obstruction) at this fitting
/// stage, not the verdict relative to any one bus or shelter.
#[derive(Default)]
struct Frontage {
    walk: FxHashMap<Point, Option<u16>>,
    fixture: FxHashMap<Point, Option<u16>>,
}

impl Frontage {
    fn berth(
        &mut self,
        world: &RegionalWorld,
        district: &UrbanDistrict,
        base: Point,
        lane_index: usize,
        forward: [i32; 2],
    ) -> Option<Berth> {
        let side = right(forward);
        let boarding = shift(shift(base, forward, 3), side, 4);
        let mut walk = |p| {
            *self.walk.entry(p).or_insert_with(|| {
                if district.tile(p) != Some(TractTile::Sidewalk) {
                    return None;
                }
                let tile = world.tile(p);
                if tile.terrain != Terrain::Pavement
                    || tile.feature.is_some()
                    || world.urban_crossing_at(p).is_some()
                    || world.ground_detail_blocks_at(p)
                {
                    return None;
                }
                grade(world, p)
            })
        };
        let datum = walk(boarding)?;
        // Keep both existing rows clear through the full boarding and walking frontage.
        for along in -4..=4 {
            for depth in 0..=1 {
                let p = shift(shift(boarding, forward, along), side, depth);
                if walk(p)?.abs_diff(datum) > 1 {
                    return None;
                }
            }
        }
        let mut fixture = |p| {
            *self.fixture.entry(p).or_insert_with(|| {
                fixture_ground(world, district, p)
                    .then(|| grade(world, p))
                    .flatten()
            })
        };
        let pole = [-3, 3, -4, 4, -2, 2].into_iter().find_map(|along| {
            let p = shift(shift(boarding, forward, along), side, 2);
            (fixture(p)?.abs_diff(datum) <= 1
                && world
                    .urban_verges
                    .intersecting(&BTreeSet::from([p]))
                    .is_empty())
            .then_some(p)
        })?;
        let shelter = [0, -2, 2, -4, 4].into_iter().find_map(|along| {
            let center = shift(shift(boarding, forward, along), side, 2);
            let pad = std::array::from_fn(|i| {
                shift(
                    shift(center, forward, (i % 3) as i32 - 1),
                    side,
                    (i / 3) as i32,
                )
            });
            (pad.iter().all(|&p| p != pole && fixture(p) == Some(datum))
                && world
                    .urban_verges
                    .intersecting(&pad.into_iter().collect())
                    .is_empty())
            .then_some(BusShelter {
                center,
                forward: neg(side),
                pad,
            })
        });
        Some(Berth {
            boarding,
            lane_index,
            forward,
            pole,
            shelter,
        })
    }
}

fn fixture_ground(world: &RegionalWorld, district: &UrbanDistrict, p: Point) -> bool {
    if !matches!(district.tile(p), Some(TractTile::Meadow | TractTile::Lawn))
        || district
            .parcels
            .iter()
            .any(|lot| super::tract::site::within(p, lot.min, lot.max))
        || world.neighborhood_park_at(p).is_some()
        || world.park_fieldhouse_surface_at(p).is_some()
        || world.civic_site_at(p).is_some()
        || world.parking_pavement_at(p)
    {
        return false;
    }
    let tile = world.tile(p);
    tile.terrain == Terrain::Grass
        && tile.feature.is_none()
        && world.building_id_at(p).is_none()
        && !world.ground_detail_blocks_at(p)
}

type Walk = BTreeMap<Point, (usize, Point)>;

pub(super) fn walk_graph(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    start: Point,
    limit: usize,
) -> Walk {
    WalkSurvey::new(world, district).routes(start, limit)
}

/// Pedestrian access sees the district exactly as it stood when this
/// transport layer was fitted. Share both open and blocked tiles across
/// entrances, never across a change in paving, services or obstructions.
pub(super) struct WalkSurvey<'a> {
    world: &'a RegionalWorld,
    district: &'a UrbanDistrict,
    access: FxHashMap<Point, Option<u16>>,
}

impl<'a> WalkSurvey<'a> {
    pub(super) fn new(world: &'a RegionalWorld, district: &'a UrbanDistrict) -> Self {
        Self {
            world,
            district,
            access: FxHashMap::default(),
        }
    }

    pub(super) fn routes(&mut self, start: Point, limit: usize) -> Walk {
        // The signed approach is a valid origin even when it is not a
        // pedestrian through tile. Every subsequent tile must be open.
        let mut routes = BTreeMap::from([(start, (0, start))]);
        let Some(h) = grade(self.world, start) else {
            return routes;
        };
        let mut queue = VecDeque::from([(start, 0, h)]);
        while let Some((p, metres, h)) = queue.pop_front() {
            if metres == limit {
                continue;
            }
            for turn in CARDINAL {
                let next = shift(p, turn, 1);
                if routes.contains_key(&next) {
                    continue;
                }
                let level = self.access.entry(next).or_insert_with(|| {
                    if !pedestrian_surface(self.world, self.district, next) {
                        return None;
                    }
                    grade(self.world, next)
                });
                if let Some(z) = *level
                    && h.abs_diff(z) <= 1
                {
                    routes.insert(next, (metres + 1, p));
                    queue.push_back((next, metres + 1, z));
                }
            }
        }
        routes
    }
}

fn pedestrian_surface(world: &RegionalWorld, district: &UrbanDistrict, p: Point) -> bool {
    if !district.pedestrian_surface(p)
        && !matches!(
            world.park_fieldhouse_surface_at(p),
            Some(ParkFieldhouseSurface::Walk | ParkFieldhouseSurface::Terrace)
        )
    {
        return false;
    }
    let tile = world.tile(p);
    tile.feature.is_none()
        && matches!(tile.terrain, Terrain::Pavement | Terrain::Road)
        && !world.ground_detail_blocks_at(p)
}

fn stop_pair(berths: &[Berth], walks: &[(Entrance, Walk)], length: usize) -> Option<[BusStop; 2]> {
    let candidates: Vec<_> = berths
        .iter()
        .filter_map(|berth| {
            let closest = |homes| {
                walks
                    .iter()
                    .filter_map(|(e, walk)| {
                        ((e.kind == BusStopKind::Homes) == homes)
                            .then(|| {
                                let (distance, _) = walk.get(&berth.boarding)?;
                                Some((
                                    (
                                        e.kind == BusStopKind::CommunityServices,
                                        *distance,
                                        e.target,
                                    ),
                                    (*e, walk),
                                ))
                            })
                            .flatten()
                    })
                    .min_by_key(|(cost, _)| *cost)
            };
            let home = closest(true);
            let destination = closest(false);
            (home.is_some() || destination.is_some()).then_some((berth, home, destination))
        })
        .collect();
    let mut best = None;
    for (a, home, _) in &candidates {
        let Some((home_cost, home)) = home else {
            continue;
        };
        for (b, _, destination) in &candidates {
            let Some((destination_cost, destination)) = destination else {
                continue;
            };
            let distance = a.lane_index.abs_diff(b.lane_index);
            if distance.min(length - distance) < BERTH_SEPARATION {
                continue;
            }
            let cost = (
                destination_cost.0,
                usize::from(a.shelter.is_none()) + usize::from(b.shelter.is_none()),
                home_cost.1 + destination_cost.1,
                a.boarding,
                b.boarding,
            );
            if best.as_ref().is_none_or(|(previous, _)| cost < *previous) {
                best = Some((cost, [(*a, *home), (*b, *destination)]));
            }
        }
    }
    best.map(|(_, choice)| {
        choice.map(|(berth, (entrance, graph))| {
            let mut walk = vec![berth.boarding];
            let mut cur = berth.boarding;
            while cur != entrance.approach {
                let Some(&(_, prev)) = graph.get(&cur) else {
                    break;
                };
                walk.push(prev);
                cur = prev;
            }
            walk.push(entrance.target);
            walk.reverse();
            BusStop {
                boarding: berth.boarding,
                destination: entrance.target,
                kind: entrance.kind,
                lane_index: berth.lane_index,
                forward: berth.forward,
                pole: berth.pole,
                shelter: berth.shelter,
                walk,
            }
        })
    })
}

fn grade(world: &RegionalWorld, p: Point) -> Option<u16> {
    world.atlas().elevation_at(p)
}

fn heading(a: Point, b: Point) -> [i32; 2] {
    [(b.x - a.x).signum(), (b.y - a.y).signum()]
}

fn adjacent(a: Point, b: Point) -> bool {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y) == 1
}

fn shift(p: Point, [dx, dy]: [i32; 2], distance: i32) -> Point {
    Point::new(p.x + dx * distance, p.y + dy * distance)
}

fn neg([x, y]: [i32; 2]) -> [i32; 2] {
    [-x, -y]
}

fn right([x, y]: [i32; 2]) -> [i32; 2] {
    [-y, x]
}
