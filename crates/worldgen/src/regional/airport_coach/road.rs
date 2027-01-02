use rustc_hash::{FxHashMap, FxHashSet};
use std::{
    cmp::Reverse,
    collections::{BTreeSet, BinaryHeap, VecDeque},
};

use crate::{Point, Terrain};

use super::super::{
    AIRPORT_COACH_STREET_REGION_GENERATOR_VERSION, AIRPORT_ROAD_HANDOFF_REGION_GENERATOR_VERSION,
    AirportLinkLine, CoachBaySurface, RegionalWorld, UrbanDistrict, roads::append_route,
};

const SEARCH_MARGIN: i32 = 7_000;
const MAX_ROUTE_METRES: u32 = 35_000;
const MAX_GRAPH_POINTS: usize = 1_000_000;
const MIN_TURN_RADIUS: f64 = 5.5;
const SWEEP_INTERVAL: f64 = 0.25;
// The first tolerance removes a raster line's one-metre staircase. The
// later candidates let the measured carriageway absorb a short raster spur.
const ALIGNMENT_TOLERANCES: [f64; 5] = [0.8, 1.2, 1.6, 2.0, 2.4];
// Legacy v215 minibus measured 6.10 m by 2.18 m (0.22 m motion margin).
pub(super) const HALF_LENGTH: f64 = 3.27;
pub(super) const HALF_WIDTH: f64 = 1.31;
// v216+ 45-ft tri-axle MCI J4500 intercity coach (13.72 x 2.59 m + margin, R = 13.5 m).
// Retained for widened highway-corridor routing while frozen v215 street turns stay at R = 5.5 m.
#[allow(dead_code)]
pub const J4500_MIN_TURN_RADIUS: f64 = 13.5;
#[allow(dead_code)]
pub const J4500_HALF_LENGTH: f64 = 7.08;
#[allow(dead_code)]
pub const J4500_HALF_WIDTH: f64 = 1.40;

#[allow(dead_code)]
#[inline]
pub const fn coach_envelope(real_scale_transit: bool) -> (f64, f64, f64) {
    if real_scale_transit {
        (J4500_MIN_TURN_RADIUS, J4500_HALF_LENGTH, J4500_HALF_WIDTH)
    } else {
        (MIN_TURN_RADIUS, HALF_LENGTH, HALF_WIDTH)
    }
}
const GRADE_WINDOW_METRES: f64 = 20.0;
const MAX_GRADE: f64 = 0.10;
const STEPS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
const HANDOFF_METRES: [i32; 3] = [4, 7, 10];
const ALIGNMENT_WINDOW: i32 = 18;
const SEAM_LEAD_METRES: usize = 28;

type Position = [f64; 2];

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RoadFit {
    /// Submetre centerline poses in world millimetres, ordered from the gateway.
    pub positions_mm: Vec<[i32; 2]>,
    /// Rounded centerline length, including the measured arcs.
    pub metres: u32,
    /// Unit forward vectors scaled by one million, one per sampled position.
    pub headings: Vec<[i32; 2]>,
}

impl RoadFit {
    pub fn footprint_cells(&self) -> BTreeSet<Point> {
        self.poses().flat_map(footprint).collect()
    }

    fn poses(&self) -> impl DoubleEndedIterator<Item = Pose> + '_ {
        self.positions_mm
            .iter()
            .zip(&self.headings)
            .map(|(&center, &forward)| Pose::from_quantized(center, forward))
    }

    pub(super) fn portion(&self, samples: std::ops::RangeInclusive<usize>) -> Option<Self> {
        let positions = self.positions_mm.get(samples.clone())?;
        let headings = self.headings.get(samples)?;
        (positions.len() >= 2).then(|| {
            let metres = positions
                .windows(2)
                .map(|pair| {
                    let a = pair[0].map(f64::from);
                    let b = pair[1].map(f64::from);
                    length(subtract(b, a)) / 1000.
                })
                .sum::<f64>();
            Self {
                positions_mm: positions.to_vec(),
                headings: headings.to_vec(),
                metres: metres.round() as u32,
            }
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoadEndpoint {
    pub point: Point,
    /// Exact vehicle centre at the road contact.
    pub position_mm: [i32; 2],
    /// The travel direction at this contact, including at a destination.
    pub forward_mm: [i32; 2],
}

impl RoadEndpoint {
    fn position(self) -> Position {
        self.position_mm.map(|axis| f64::from(axis) / 1000.0)
    }

    fn lead(self, metres: i32) -> Position {
        add(
            self.position(),
            multiply(normal(self.forward_mm.map(f64::from)), f64::from(metres)),
        )
    }

    fn valid(self) -> bool {
        self.forward_mm != [0, 0] && tile_at(self.position()) == self.point
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RoadFailure {
    OutsideSurveyBounds,
    NoSignedRoute,
    TurnRadius,
    OffCarriageway,
    Obstruction,
    UnevenFootprint,
    Grade,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoadRejection {
    /// First failed fit contact, or the requested end of a missing route.
    pub at: Point,
    pub reason: RoadFailure,
    /// Cardinal path distance before centerline fitting, when a path was found.
    pub candidate_metres: Option<u32>,
}

/// Find and measure an open section of existing public road between two signed contacts.
/// It does not reserve a berth, widen a road, or authorize service in either direction.
pub(super) fn survey(
    pavement: &mut Pavement<'_>,
    district: &UrbanDistrict,
    gateway: &AirportLinkLine,
    start: Point,
    finish: Point,
) -> Result<RoadFit, RoadRejection> {
    let disconnected = RoadRejection {
        at: finish,
        reason: RoadFailure::NoSignedRoute,
        candidate_metres: None,
    };
    if start == finish {
        return Err(disconnected);
    }
    let outside_bounds = RoadRejection {
        reason: RoadFailure::OutsideSurveyBounds,
        ..disconnected
    };
    if manhattan(start, finish) > MAX_ROUTE_METRES {
        return Err(outside_bounds);
    }
    let network = Network::build(pavement.world, district, gateway, start, finish, false)
        .ok_or(outside_bounds)?;
    for at in [start, finish] {
        pavement.read(at).map_err(|reason| RoadRejection {
            at,
            reason,
            ..disconnected
        })?;
    }
    let route = network
        .search(&mut |point| pavement.read(point))
        .shortest(start, finish)
        .ok_or(disconnected)?;
    signed_route(&route, |point| pavement.read(point))
}

/// Survey paved approaches and fit over an optional measured district seam.
/// Each seam is signed from the county approach toward the district, whether the trip enters or leaves it.
pub(super) fn survey_directed_via(
    pavement: &mut Pavement<'_>,
    district: &UrbanDistrict,
    gateway: &AirportLinkLine,
    start: RoadEndpoint,
    finish: RoadEndpoint,
    assisted: [Option<&RoadFit>; 2],
) -> Result<RoadFit, RoadRejection> {
    let disconnected = RoadRejection {
        at: finish.point,
        reason: RoadFailure::NoSignedRoute,
        candidate_metres: None,
    };
    let outside_bounds = RoadRejection {
        reason: RoadFailure::OutsideSurveyBounds,
        ..disconnected
    };
    if start.point == finish.point || !start.valid() || !finish.valid() {
        return Err(disconnected);
    }
    if manhattan(start.point, finish.point) > MAX_ROUTE_METRES {
        return Err(outside_bounds);
    }
    let mut network = Network::build(
        pavement.world,
        district,
        gateway,
        start.point,
        finish.point,
        true,
    )
    .ok_or(outside_bounds)?;
    for at in [start.point, finish.point] {
        pavement.read(at).map_err(|reason| RoadRejection {
            at,
            reason,
            ..disconnected
        })?;
    }
    let allow_street = pavement.world.version >= AIRPORT_COACH_STREET_REGION_GENERATOR_VERSION;
    let mut read = |point| pavement.read(point);
    let seams = [0, 1].map(|index| {
        let approach = district.road_approach(index)?;
        let connection = district.road_connection(index)?;
        Some([
            *approach.get(approach.len().saturating_sub(SEAM_LEAD_METRES))?,
            *connection.last()?,
        ])
    });
    let mut rejection = match survey_network(&network, start, finish, seams, &mut read) {
        Some(Ok(fit)) => return Ok(fit),
        Some(Err(failure)) => failure,
        None => disconnected,
    };
    if allow_street
        && matches!(
            rejection.reason,
            RoadFailure::TurnRadius | RoadFailure::OffCarriageway
        )
        && let Some(fit) =
            retry_paved_alignment(&mut network, start, finish, rejection.at, &mut read)
    {
        return Ok(fit);
    }
    for fit in assisted.into_iter().flatten() {
        let [Some(outside), Some(inside)] = [
            fit.contact(0, false),
            fit.contact(fit.positions_mm.len().saturating_sub(1), false),
        ] else {
            continue;
        };
        if network
            .add_mouth(outside.point, 11)
            .and_then(|_| network.add_mouth(inside.point, 11))
            .is_none()
        {
            break;
        }
        match via_fit(&network, [start, finish], fit, [outside, inside], &mut read) {
            Some(Ok(fit)) => return Ok(fit),
            Some(Err(failure)) => rejection = failure,
            None => {}
        }
    }
    Err(rejection)
}

/// Revisit a raster bend through the actual pavement surrounding the failed pose.
fn retry_paved_alignment(
    network: &mut Network,
    start: RoadEndpoint,
    finish: RoadEndpoint,
    failed: Point,
    surface: &mut impl FnMut(Point) -> Result<u16, RoadFailure>,
) -> Option<RoadFit> {
    let [low, high] = bounds(failed, failed, ALIGNMENT_WINDOW);
    let mut clearance_cost = FxHashMap::default();
    for x in low.x..=high.x {
        for y in low.y..=high.y {
            let point = Point::new(x, y);
            if surface(point).is_err() {
                continue;
            }
            let mut edge = 0;
            for dx in -2..=2 {
                for dy in -2..=2 {
                    if surface(Point::new(x + dx, y + dy)).is_err() {
                        edge += 1;
                    }
                }
            }
            clearance_cost.insert(point, edge);
        }
    }
    let extra_points = clearance_cost
        .keys()
        .filter(|point| !network.points.contains(**point))
        .count();
    if network.points.count + extra_points > MAX_GRAPH_POINTS {
        return None;
    }
    network.add(clearance_cost.keys().copied())?;
    let mut search = network.search(surface);
    for metres in HANDOFF_METRES {
        let ends = [start.lead(metres), finish.lead(-metres)];
        let [from, to] = ends.map(tile_at);
        if from == to
            || !straight_contact(start.point, from, search.surface)
            || !straight_contact(to, finish.point, search.surface)
        {
            continue;
        }
        let Some(route) = search.weighted(from, to, |point| {
            clearance_cost.get(&point).copied().unwrap_or_default()
        }) else {
            continue;
        };
        if let Ok(fit) = directed_route(
            &route,
            [start.position(), finish.position()],
            ends,
            search.surface,
        ) && fit.metres <= MAX_ROUTE_METRES
        {
            return Some(fit);
        }
    }
    None
}

impl RoadFit {
    pub(super) fn contact(&self, index: usize, reverse: bool) -> Option<RoadEndpoint> {
        let position_mm = *self.positions_mm.get(index)?;
        let mut forward_mm = *self.headings.get(index)?;
        if reverse {
            forward_mm = forward_mm.map(|axis| -axis);
        }
        let point = tile_at(position_mm.map(|axis| f64::from(axis) / 1000.0));
        Some(RoadEndpoint {
            point,
            position_mm,
            forward_mm,
        })
    }
}

/// Re-sweep a joined street lead and road route so the grade window crosses the join.
fn join_fits_with(
    first: &RoadFit,
    second: &RoadFit,
    surface: impl FnMut(Point) -> Result<u16, RoadFailure>,
) -> Result<RoadFit, RoadRejection> {
    let distance = first.metres + second.metres;
    let mut a = first.poses();
    let mut b = second.poses();
    let Some(join) = a.next_back().zip(b.next()) else {
        return Err(RoadRejection {
            at: Point::new(0, 0),
            reason: RoadFailure::OutsideSurveyBounds,
            candidate_metres: Some(distance),
        });
    };
    let reject = |reason| RoadRejection {
        at: tile_at(join.0.center),
        reason,
        candidate_metres: Some(distance),
    };
    if distance > MAX_ROUTE_METRES {
        return Err(reject(RoadFailure::OutsideSurveyBounds));
    }
    if join.0.center != join.1.center || dot(join.0.forward, join.1.forward) < 0.999_999 {
        return Err(reject(RoadFailure::TurnRadius));
    }
    let samples = a.chain([join.0]).chain(b).collect();
    measure_poses(samples, distance, surface)
}

fn via_fit(
    network: &Network,
    [start, finish]: [RoadEndpoint; 2],
    seam: &RoadFit,
    [outside, inside]: [RoadEndpoint; 2],
    surface: &mut impl FnMut(Point) -> Result<u16, RoadFailure>,
) -> Option<Result<RoadFit, RoadRejection>> {
    let reverse = manhattan(start.point, inside.point) < manhattan(finish.point, inside.point);
    let [entrance, exit] = if reverse {
        [
            seam.contact(seam.positions_mm.len() - 1, true)?,
            seam.contact(0, true)?,
        ]
    } else {
        [outside, inside]
    };
    let first = match survey_network(network, start, entrance, [None, None], surface)? {
        Ok(fit) => fit,
        Err(failure) => return Some(Err(failure)),
    };
    let last = match survey_network(network, exit, finish, [None, None], surface)? {
        Ok(fit) => fit,
        Err(failure) => return Some(Err(failure)),
    };
    let mut samples = first.poses().collect::<Vec<_>>();
    if reverse {
        samples.extend(seam.poses().rev().skip(1).map(|pose| Pose {
            center: pose.center,
            forward: multiply(pose.forward, -1.0),
        }));
    } else {
        samples.extend(seam.poses().skip(1));
    }
    samples.extend(last.poses().skip(1));
    let distance = first.metres + seam.metres + last.metres;
    if distance > MAX_ROUTE_METRES {
        return Some(Err(RoadRejection {
            at: finish.point,
            reason: RoadFailure::OutsideSurveyBounds,
            candidate_metres: Some(distance),
        }));
    }
    Some(measure_poses(samples, distance, surface))
}

fn survey_network(
    network: &Network,
    start: RoadEndpoint,
    finish: RoadEndpoint,
    seams: [Option<[Point; 2]>; 2],
    surface: &mut impl FnMut(Point) -> Result<u16, RoadFailure>,
) -> Option<Result<RoadFit, RoadRejection>> {
    let mut best = None;
    let mut failed_at = None;
    // Only the middle section of a seam is independent of the terminal
    // leads. Keep both successes and failures until the network can grow.
    let mut search = network.search(surface);
    let mut sections = FxHashMap::default();
    for run in HANDOFF_METRES {
        let leads = [start.lead(run), finish.lead(-run)];
        let [from, to] = leads.map(tile_at);
        if from == to
            || !straight_contact(start.point, from, search.surface)
            || !straight_contact(to, finish.point, search.surface)
        {
            continue;
        }
        for choice in [
            RouteChoice::Direct,
            RouteChoice::Seam(seams[0]),
            RouteChoice::Seam(seams[1]),
            RouteChoice::Ease,
        ] {
            let choice = match choice {
                RouteChoice::Ease => RouteChoice::Avoid(failed_at),
                other => other,
            };
            let Some(route) = search.candidate(from, to, choice, &mut sections) else {
                continue;
            };
            if route.len().saturating_sub(1) + 2 * run as usize > MAX_ROUTE_METRES as usize {
                continue;
            }
            match directed_route(
                &route,
                [start.position(), finish.position()],
                leads,
                search.surface,
            ) {
                Ok(fit) => return Some(Ok(fit)),
                Err(failure) => {
                    failed_at = Some(failure.at);
                    let progress = route
                        .iter()
                        .position(|&point| point == failure.at)
                        .unwrap_or_else(|| {
                            route
                                .iter()
                                .enumerate()
                                .min_by_key(|&(_, &point)| manhattan(point, failure.at))
                                .map_or(0, |(index, _)| index)
                        });
                    let quality = (failure.reason != RoadFailure::TurnRadius, progress);
                    if best.is_none_or(|(previous, _)| quality > previous) {
                        best = Some((quality, failure));
                    }
                }
            }
        }
    }
    best.map(|(_, failure)| Err(failure))
}

fn straight_contact(
    start: Point,
    end: Point,
    surface: &mut impl FnMut(Point) -> Result<u16, RoadFailure>,
) -> bool {
    let mut raster = Vec::new();
    append_route(std::iter::once((start, end)), &mut raster, usize::MAX);
    raster.iter().copied().all(|point| surface(point).is_ok())
}

#[derive(Clone, Copy)]
enum RouteChoice {
    Direct,
    Seam(Option<[Point; 2]>),
    Ease,
    Avoid(Option<Point>),
}

/// Most of the route rectangle is countryside. Store just the occupied
/// blocks of the metre raster, keeping a separate count for the survey cap.
#[derive(Default)]
struct RoadCells {
    blocks: FxHashMap<Point, u64>,
    count: usize,
}

impl RoadCells {
    fn address(p: Point) -> (Point, u64) {
        let block = Point::new(p.x.div_euclid(8), p.y.div_euclid(8));
        let bit = p.x.rem_euclid(8) + p.y.rem_euclid(8) * 8;
        (block, 1_u64 << bit)
    }

    fn insert(&mut self, p: Point) {
        let (block, bit) = Self::address(p);
        let cells = self.blocks.entry(block).or_default();
        self.count += usize::from(*cells & bit == 0);
        *cells |= bit;
    }

    fn contains(&self, p: Point) -> bool {
        let (block, bit) = Self::address(p);
        self.blocks
            .get(&block)
            .is_some_and(|cells| cells & bit != 0)
    }
}

struct Network {
    bounds: [Point; 2],
    points: RoadCells,
}

impl Network {
    fn build(
        world: &RegionalWorld,
        district: &UrbanDistrict,
        gateway: &AirportLinkLine,
        start: Point,
        finish: Point,
        directed: bool,
    ) -> Option<Self> {
        let bounds = bounds(start, finish, SEARCH_MARGIN);
        let mut network = Self {
            bounds,
            points: RoadCells::default(),
        };
        let mut raster = Vec::new();
        const ROAD_BIN: i32 = 2_048;
        let lo_x = bounds[0].x.min(bounds[1].x).div_euclid(ROAD_BIN);
        let hi_x = bounds[0].x.max(bounds[1].x).div_euclid(ROAD_BIN);
        let lo_y = bounds[0].y.min(bounds[1].y).div_euclid(ROAD_BIN);
        let hi_y = bounds[0].y.max(bounds[1].y).div_euclid(ROAD_BIN);
        for bx in lo_x..=hi_x {
            for by in lo_y..=hi_y {
                for segment in world
                    .atlas()
                    .county_segments_in_road_bin(Point::new(bx, by))
                    .filter(|segment| intersects(bounds, self::bounds(segment.from, segment.to, 0)))
                {
                    raster.clear();
                    append_route(
                        std::iter::once((segment.from, segment.to)),
                        &mut raster,
                        usize::MAX,
                    );
                    network.add(raster.iter().copied())?;
                }
            }
        }
        for join in world
            .county_connections()
            .iter()
            .filter(|join| intersects(bounds, self::bounds(join.outside, join.entry, 0)))
        {
            if let Some(route) = join.route() {
                network.add(route)?;
            }
        }
        for link in world.atlas().roads().iter().filter(|link| {
            link.points
                .windows(2)
                .any(|pair| intersects(bounds, self::bounds(pair[0], pair[1], 600)))
        }) {
            if let Some(route) = world.road_link_route(link.from, link.to) {
                network.add(route)?;
            }
        }
        for index in 0..2 {
            if let Some(approach) = district.road_approach(index) {
                network.add(approach.iter().copied())?;
            }
            if let Some(connection) = district.road_connection(index) {
                network.add(connection)?;
            }
        }
        network.add(district.street_centerline())?;
        if let Some(bus) = world.bus_loops().find(|bus| bus.id == district.id) {
            network.add(bus.lane.iter().copied())?;
        }
        network.add(gateway.lane.iter().copied())?;
        if !directed {
            network.add(gateway.stops[0].walk.iter().copied())?;
        }
        // A signed berth mouth can join a parallel center axis across the
        // carriageway. The terrain and sweep checks must still admit this join.
        let mouth_margin = if directed { 11 } else { 5 };
        for terminal in [start, finish] {
            network.add_mouth(terminal, mouth_margin)?;
        }
        Some(network)
    }

    fn add_mouth(&mut self, terminal: Point, margin: i32) -> Option<()> {
        let [low, high] = bounds(terminal, terminal, margin);
        self.add((low.x..=high.x).flat_map(|x| (low.y..=high.y).map(move |y| Point::new(x, y))))
    }

    fn add(&mut self, points: impl IntoIterator<Item = Point>) -> Option<()> {
        let [low, high] = self.bounds;
        for point in points {
            if point.x >= low.x && point.x <= high.x && point.y >= low.y && point.y <= high.y {
                self.points.insert(point);
            }
        }
        (self.points.count <= MAX_GRAPH_POINTS).then_some(())
    }

    fn search<'a, F>(&'a self, surface: &'a mut F) -> RoadSearch<'a, F> {
        RoadSearch {
            points: &self.points,
            surface,
            ids: FxHashMap::default(),
            nodes: Vec::new(),
            pass: 0,
        }
    }
}

// Terminal leads, seams and clearance penalties change between searches.
// Their road cells and passability do not. Index only the reachable part
// of the raster, for the lifetime of one unmodified survey network.
struct RoadSearch<'a, F> {
    surface: &'a mut F,
    points: &'a RoadCells,
    ids: FxHashMap<Point, u32>,
    nodes: Vec<Junction>,
    pass: u32,
}

struct Junction {
    point: Point,
    neighbours: Option<[u32; 4]>,
    pass: u32,
    cost: u32,
    previous: u32,
}

const NO_ROAD: u32 = u32::MAX;

impl<F: FnMut(Point) -> Result<u16, RoadFailure>> RoadSearch<'_, F> {
    fn index(&mut self, point: Point) -> u32 {
        *self.ids.entry(point).or_insert_with(|| {
            // MAX_GRAPH_POINTS plus one start for each terminal lead.
            let id = self.nodes.len() as u32;
            self.nodes.push(Junction {
                point,
                neighbours: None,
                pass: 0,
                cost: 0,
                previous: id,
            });
            id
        })
    }

    fn neighbours(&mut self, id: u32) -> [u32; 4] {
        if let Some(links) = self.nodes[id as usize].neighbours {
            return links;
        }
        let point = self.nodes[id as usize].point;
        let links = STEPS.map(|(x, y)| {
            let next = Point::new(point.x + x, point.y + y);
            if self.points.contains(next) && (self.surface)(next).is_ok() {
                self.index(next)
            } else {
                NO_ROAD
            }
        });
        self.nodes[id as usize].neighbours = Some(links);
        links
    }

    fn shortest(&mut self, start: Point, finish: Point) -> Option<Vec<Point>> {
        self.weighted(start, finish, |_| 0)
    }

    fn candidate(
        &mut self,
        start: Point,
        finish: Point,
        choice: RouteChoice,
        sections: &mut FxHashMap<[Point; 2], Option<Vec<Point>>>,
    ) -> Option<Vec<Point>> {
        match choice {
            RouteChoice::Direct => self.shortest(start, finish),
            RouteChoice::Avoid(Some(corner)) => self.weighted(start, finish, |point| {
                13_u32.saturating_sub(manhattan(point, corner)) * 3
            }),
            RouteChoice::Seam(Some([outside, inside])) => {
                let [first, second] = if manhattan(start, inside) < manhattan(finish, inside) {
                    [inside, outside]
                } else {
                    [outside, inside]
                };
                let mut result = self.shortest(start, first)?;
                let middle = sections
                    .entry([first, second])
                    .or_insert_with(|| self.shortest(first, second))
                    .as_ref()?;
                let tail = self.shortest(second, finish)?;
                result.extend(
                    middle
                        .iter()
                        .copied()
                        .skip(1)
                        .chain(tail.into_iter().skip(1)),
                );
                let mut visited = FxHashSet::default();
                let no_backtracking = result.iter().all(|&point| visited.insert(point));
                no_backtracking.then_some(result)
            }
            _ => None,
        }
    }

    fn weighted(
        &mut self,
        start: Point,
        finish: Point,
        penalty: impl Fn(Point) -> u32,
    ) -> Option<Vec<Point>> {
        if (self.surface)(start).is_err() || (self.surface)(finish).is_err() {
            return None;
        }
        // Each pass visits a subset of the same graph. Preserve point order
        // in the frontier, including equal-cost ties, independent of indexing.
        self.pass += 1;
        let start_id = self.index(start);
        let first = &mut self.nodes[start_id as usize];
        first.pass = self.pass;
        first.cost = 0;
        let mut pending =
            BinaryHeap::from([Reverse((manhattan(start, finish), 0, start, 0, start_id))]);
        while let Some(Reverse((_, cost, point, metres, id))) = pending.pop() {
            if point == finish {
                let mut route = vec![point];
                let mut here = id;
                while here != start_id {
                    here = self.nodes[here as usize].previous;
                    route.push(self.nodes[here as usize].point);
                }
                route.reverse();
                return Some(route);
            }
            if self.nodes[id as usize].cost != cost {
                continue;
            }
            for link in self.neighbours(id) {
                if link == NO_ROAD {
                    continue;
                }
                let next = &mut self.nodes[link as usize];
                let remaining = manhattan(next.point, finish);
                let next_cost = cost + 1 + penalty(next.point);
                if metres + 1 + remaining > MAX_ROUTE_METRES
                    || (next.pass == self.pass && next.cost <= next_cost)
                {
                    continue;
                }
                next.pass = self.pass;
                next.cost = next_cost;
                next.previous = id;
                pending.push(Reverse((
                    next_cost + remaining,
                    next_cost,
                    next.point,
                    metres + 1,
                    link,
                )));
            }
        }
        None
    }
}

/// One immutable road survey, shared by all candidate paths, their joins
/// and the reciprocal return. Drop it before another airport is measured.
pub(super) struct Pavement<'a> {
    pub(super) world: &'a RegionalWorld,
    cells: FxHashMap<Point, Result<u16, RoadFailure>>,
}

impl<'a> Pavement<'a> {
    pub(super) fn new(world: &'a RegionalWorld) -> Self {
        Self {
            world,
            cells: FxHashMap::default(),
        }
    }

    pub(super) fn join(
        &mut self,
        first: &RoadFit,
        second: &RoadFit,
    ) -> Result<RoadFit, RoadRejection> {
        join_fits_with(first, second, |point| self.read(point))
    }

    pub(super) fn read(&mut self, point: Point) -> Result<u16, RoadFailure> {
        let world = self.world;
        *self.cells.entry(point).or_insert_with(|| {
            let tile = world.tile(point);
            if tile.feature.is_some() || world.ground_detail_blocks_at(point) {
                return Err(RoadFailure::Obstruction);
            }
            let signed_slipway = world.version >= AIRPORT_ROAD_HANDOFF_REGION_GENERATOR_VERSION
                && tile.terrain == Terrain::Pavement
                && world.airport_coach_surface_at(point) == Some(CoachBaySurface::Crossing);
            if !signed_slipway && !matches!(tile.terrain, Terrain::Road | Terrain::Bridge) {
                return Err(RoadFailure::OffCarriageway);
            }
            // Consult the atlas for unclamped elevations when the composed tile
            // reaches the top of its eight-bit height field.
            if tile.elevation == u8::MAX {
                return world
                    .atlas()
                    .sample(point)
                    .map(|s| s.elevation_m)
                    .ok_or(RoadFailure::OffCarriageway);
            }
            Ok(u16::from(tile.elevation))
        })
    }
}

fn signed_route(
    route: &[Point],
    mut surface: impl FnMut(Point) -> Result<u16, RoadFailure>,
) -> Result<RoadFit, RoadRejection> {
    let mut rejection = None;
    for tolerance in ALIGNMENT_TOLERANCES {
        match measure(route, tolerance, &mut surface) {
            Ok(fit) => return Ok(fit),
            // Prefer an actual blocked contact over a tight bend in the
            // raster reconstruction when a gentler alignment reached it.
            Err(failure)
                if rejection.is_none_or(|r: RoadRejection| r.reason == RoadFailure::TurnRadius) =>
            {
                rejection = Some(failure);
            }
            Err(_) => {}
        }
    }
    Err(rejection.unwrap_or(RoadRejection {
        at: route.first().copied().unwrap_or(Point::new(0, 0)),
        reason: RoadFailure::OutsideSurveyBounds,
        candidate_metres: Some(route.len().saturating_sub(1) as u32),
    }))
}

fn measure(
    route: &[Point],
    tolerance: f64,
    surface: impl FnMut(Point) -> Result<u16, RoadFailure>,
) -> Result<RoadFit, RoadRejection> {
    measure_spine(
        &simplify(route, tolerance),
        (route.len() - 1) as u32,
        surface,
    )
}

fn directed_route(
    route: &[Point],
    [start, finish]: [Position; 2],
    [lead, exit]: [Position; 2],
    surface: &mut impl FnMut(Point) -> Result<u16, RoadFailure>,
) -> Result<RoadFit, RoadRejection> {
    let metres = (route.len() - 1) as u32
        + length(subtract(lead, start)).round() as u32
        + length(subtract(finish, exit)).round() as u32;
    let mut rejection = None;
    for tolerance in ALIGNMENT_TOLERANCES {
        let mut spine = simplify(route, tolerance);
        if let Some(first) = spine.first_mut() {
            *first = lead;
        }
        if let Some(last) = spine.last_mut() {
            *last = exit;
        }
        spine.insert(0, start);
        spine.push(finish);
        match measure_spine(&spine, metres, &mut *surface) {
            Ok(fit) => return Ok(fit),
            Err(failure)
                if rejection.is_none_or(|r: RoadRejection| r.reason == RoadFailure::TurnRadius) =>
            {
                rejection = Some(failure);
            }
            Err(_) => {}
        }
    }
    Err(rejection.unwrap_or(RoadRejection {
        at: route.first().copied().unwrap_or(Point::new(0, 0)),
        reason: RoadFailure::OutsideSurveyBounds,
        candidate_metres: Some(metres),
    }))
}

/// Check a proposed centreline against the same curve, body and grade limits as a public road.
/// The caller supplies surfaces only for cells its reservation may legally occupy.
pub(super) fn fit_turn(
    spine: &[[f64; 2]],
    surface: impl FnMut(Point) -> Result<u16, RoadFailure>,
) -> Result<RoadFit, RoadRejection> {
    let metres = spine
        .windows(2)
        .map(|ends| length(subtract(ends[1], ends[0])))
        .sum::<f64>();
    measure_spine(spine, metres.round() as u32, surface)
}

/// Check poses from a continuous fitted curve at the same spacing as the road survey.
pub(super) fn fit_sampled_turn(
    positions: &[[f64; 2]],
    forwards: &[[f64; 2]],
    surface: impl FnMut(Point) -> Result<u16, RoadFailure>,
) -> Result<RoadFit, RoadRejection> {
    let reject = |point, reason| RoadRejection {
        at: tile_at(point),
        reason,
        candidate_metres: None,
    };
    if positions.len() < 2 || positions.len() != forwards.len() {
        return Err(reject(
            positions.first().copied().unwrap_or_default(),
            RoadFailure::NoSignedRoute,
        ));
    }
    let mut poses: Vec<Pose> = Vec::with_capacity(positions.len());
    let mut metres = 0.;
    for (&center, &forward) in positions.iter().zip(forwards) {
        let speed = length(forward);
        if center.iter().any(|value| !value.is_finite()) || !speed.is_finite() || speed < 1e-8 {
            return Err(reject(center, RoadFailure::TurnRadius));
        }
        let forward = normal(forward);
        if let Some(previous) = poses.last().copied() {
            let distance = length(subtract(center, previous.center));
            let deflection = cross(previous.forward, forward)
                .atan2(dot(previous.forward, forward))
                .abs();
            let maximum_deflection = 2. * (distance / (2. * MIN_TURN_RADIUS)).asin();
            if !(1e-6..=SWEEP_INTERVAL + 0.001).contains(&distance)
                || deflection > maximum_deflection + 1e-5
            {
                return Err(reject(center, RoadFailure::TurnRadius));
            }
            metres += distance;
        }
        poses.push(Pose { center, forward });
    }
    measure_poses(poses, f64::round(metres) as u32, surface)
}

fn measure_spine(
    spine: &[Position],
    candidate_metres: u32,
    surface: impl FnMut(Point) -> Result<u16, RoadFailure>,
) -> Result<RoadFit, RoadRejection> {
    let reject = |at, reason| RoadRejection {
        at,
        reason,
        candidate_metres: Some(candidate_metres),
    };
    if spine.len() < 2
        || spine
            .iter()
            .flatten()
            .any(|component| !component.is_finite())
    {
        return Err(reject(Point::new(0, 0), RoadFailure::NoSignedRoute));
    }
    if let Some(duplicate) = spine
        .windows(2)
        .find(|ends| length(subtract(ends[1], ends[0])) < 1e-8)
    {
        return Err(reject(tile_at(duplicate[0]), RoadFailure::TurnRadius));
    }
    let poses = round(spine).map_err(|corner| reject(corner, RoadFailure::TurnRadius))?;
    measure_poses(poses, candidate_metres, surface)
}

fn measure_poses(
    poses: Vec<Pose>,
    candidate_metres: u32,
    mut surface: impl FnMut(Point) -> Result<u16, RoadFailure>,
) -> Result<RoadFit, RoadRejection> {
    let reject = |at, reason| RoadRejection {
        at,
        reason,
        candidate_metres: Some(candidate_metres),
    };
    let mut previous = poses[0].center;
    let mut metres = 0.0;
    let mut grades = VecDeque::<(f64, u16)>::new();
    for &pose in &poses {
        metres += length(subtract(pose.center, previous));
        previous = pose.center;
        let point = tile_at(pose.center);
        let center_grade = surface(point).map_err(|reason| reject(point, reason))?;
        for contact in footprint(pose) {
            let contact_grade = surface(contact).map_err(|reason| reject(contact, reason))?;
            if center_grade.abs_diff(contact_grade) > 1 {
                return Err(reject(contact, RoadFailure::UnevenFootprint));
            }
        }
        while grades.len() >= 2 && metres - grades[1].0 >= GRADE_WINDOW_METRES {
            grades.pop_front();
        }
        if let Some(&(earlier, elevation)) = grades.front() {
            let advance = metres - earlier;
            // Atlas heights are whole metres. Allow one metre for elevation
            // quantization over a complete 20 m grade observation.
            if advance >= GRADE_WINDOW_METRES
                && f64::from(center_grade.abs_diff(elevation)) > 1.0 + advance * MAX_GRADE
            {
                return Err(reject(point, RoadFailure::Grade));
            }
        }
        grades.push_back((metres, center_grade));
    }
    let mut positions_mm = Vec::with_capacity(poses.len());
    let mut headings = Vec::with_capacity(poses.len());
    for pose in poses {
        let center = pose.center.map(|axis| (axis * 1000.0).round() as i32);
        if positions_mm.last() != Some(&center) {
            positions_mm.push(center);
            headings.push(pose.forward.map(|axis| (axis * 1_000_000.0).round() as i32));
        }
    }
    Ok(RoadFit {
        positions_mm,
        metres: metres.round() as u32,
        headings,
    })
}

/// Remove the one-metre raster staircase while retaining larger real bends.
fn simplify(route: &[Point], tolerance: f64) -> Vec<Position> {
    let mut stack = vec![(0, route.len() - 1)];
    let mut spine = vec![position(route[0])];
    while let Some((from, to)) = stack.pop() {
        let a = position(route[from]);
        let b = position(route[to]);
        let axis = subtract(b, a);
        let squared = dot(axis, axis);
        let mut peak = (tolerance * tolerance, from);
        for (offset, &point) in route[from + 1..to].iter().enumerate() {
            let delta = subtract(position(point), a);
            let fraction = (dot(delta, axis) / squared).clamp(0.0, 1.0);
            let separation = subtract(delta, multiply(axis, fraction));
            let distance = dot(separation, separation);
            if distance > peak.0 {
                peak = (distance, from + 1 + offset);
            }
        }
        if peak.1 == from {
            spine.push(b);
        } else {
            stack.push((peak.1, to));
            stack.push((from, peak.1));
        }
    }
    spine
}

#[derive(Clone, Copy)]
struct Pose {
    center: Position,
    forward: Position,
}

impl Pose {
    fn from_quantized(center: [i32; 2], forward: [i32; 2]) -> Self {
        Self {
            center: center.map(|axis| f64::from(axis) / 1000.0),
            forward: normal(forward.map(f64::from)),
        }
    }
}

struct Bend {
    center: Position,
    tangent_in: Position,
    tangent_out: Position,
    angle: f64,
}

fn round(spine: &[Position]) -> Result<Vec<Pose>, Point> {
    let mut bends = vec![None];
    for corner in spine.windows(3) {
        let [a, b, c] = [corner[0], corner[1], corner[2]];
        let incoming = normal(subtract(b, a));
        let outgoing = normal(subtract(c, b));
        let angle = cross(incoming, outgoing).atan2(dot(incoming, outgoing));
        if angle.abs() < 1e-8 {
            bends.push(None);
            continue;
        }
        let retreat = MIN_TURN_RADIUS * (angle.abs() * 0.5).tan();
        if retreat >= length(subtract(b, a)).min(length(subtract(c, b))) {
            return Err(tile_at(b));
        }
        let tangent_in = subtract(b, multiply(incoming, retreat));
        bends.push(Some(Bend {
            center: add(
                tangent_in,
                multiply(
                    [-incoming[1], incoming[0]],
                    MIN_TURN_RADIUS * angle.signum(),
                ),
            ),
            tangent_in,
            tangent_out: add(b, multiply(outgoing, retreat)),
            angle,
        }));
    }
    bends.push(None);
    let mut poses = Vec::new();
    for (index, pair) in spine.windows(2).enumerate() {
        let start = bends[index]
            .as_ref()
            .map_or(pair[0], |bend| bend.tangent_out);
        let end = bends[index + 1]
            .as_ref()
            .map_or(pair[1], |bend| bend.tangent_in);
        let forward = normal(subtract(pair[1], pair[0]));
        let straight = dot(subtract(end, start), forward);
        if straight < 0.0 {
            return Err(tile_at(pair[1]));
        }
        if poses.is_empty() {
            poses.push(Pose {
                center: start,
                forward,
            });
        }
        extend_poses(&mut poses, straight, |fraction| Pose {
            center: add(start, multiply(forward, fraction * straight)),
            forward,
        });
        if let Some(bend) = &bends[index + 1] {
            let radial = subtract(bend.tangent_in, bend.center);
            extend_poses(&mut poses, bend.angle.abs() * MIN_TURN_RADIUS, |fraction| {
                let (sin, cos) = (fraction * bend.angle).sin_cos();
                let rotate = |[x, y]: Position| [x * cos - y * sin, x * sin + y * cos];
                Pose {
                    center: add(bend.center, rotate(radial)),
                    forward: rotate(forward),
                }
            });
        }
    }
    Ok(poses)
}

fn extend_poses(poses: &mut Vec<Pose>, length: f64, mut at: impl FnMut(f64) -> Pose) {
    let steps = (length / SWEEP_INTERVAL).ceil() as u32;
    poses.extend((1..=steps).map(|i| at(f64::from(i) / f64::from(steps))));
}

fn footprint(pose: Pose) -> impl Iterator<Item = Point> {
    let [x, y] = pose.center;
    let [fx, fy] = pose.forward;
    let extent_x = HALF_LENGTH * fx.abs() + HALF_WIDTH * fy.abs() + 0.5;
    let extent_y = HALF_LENGTH * fy.abs() + HALF_WIDTH * fx.abs() + 0.5;
    let half_tile = 0.5 * (fx.abs() + fy.abs());
    ((x - extent_x).ceil() as i32..=(x + extent_x).floor() as i32).flat_map(move |column| {
        ((y - extent_y).ceil() as i32..=(y + extent_y).floor() as i32).filter_map(move |row| {
            let delta = subtract([f64::from(column), f64::from(row)], pose.center);
            (dot(delta, pose.forward).abs() < HALF_LENGTH + half_tile
                && cross(delta, pose.forward).abs() < HALF_WIDTH + half_tile)
                .then_some(Point::new(column, row))
        })
    })
}

fn bounds(a: Point, b: Point, margin: i32) -> [Point; 2] {
    [
        Point::new(a.x.min(b.x) - margin, a.y.min(b.y) - margin),
        Point::new(a.x.max(b.x) + margin, a.y.max(b.y) + margin),
    ]
}

fn intersects([a, b]: [Point; 2], [c, d]: [Point; 2]) -> bool {
    a.x <= d.x && a.y <= d.y && b.x >= c.x && b.y >= c.y
}

fn manhattan(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn position(point: Point) -> Position {
    [f64::from(point.x), f64::from(point.y)]
}

fn tile_at(point: Position) -> Point {
    Point::new(point[0].round() as i32, point[1].round() as i32)
}

fn add([x, y]: Position, [u, v]: Position) -> Position {
    [x + u, y + v]
}

fn subtract([x, y]: Position, [u, v]: Position) -> Position {
    [x - u, y - v]
}

fn multiply([x, y]: Position, scale: f64) -> Position {
    [x * scale, y * scale]
}

fn dot([x, y]: Position, [u, v]: Position) -> f64 {
    x * u + y * v
}

fn cross([x, y]: Position, [u, v]: Position) -> f64 {
    x * v - y * u
}

fn length([x, y]: Position) -> f64 {
    x.hypot(y)
}

fn normal(vector: Position) -> Position {
    multiply(vector, 1.0 / length(vector))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corner(before: i32, after: i32) -> Vec<Point> {
        (-before..=0)
            .map(|x| Point::new(x, 0))
            .chain((1..=after).map(|y| Point::new(0, y)))
            .collect()
    }

    #[test]
    fn measured_body_crosses_a_wide_corner_and_rejects_a_tight_one() {
        let shape = corner(35, 35);
        let fit = signed_route(&shape, |_| Ok(200)).unwrap();
        assert_eq!(fit.positions_mm[0], [-35_000, 0]);
        assert_eq!(*fit.positions_mm.last().unwrap(), [0, 35_000]);
        assert_eq!(fit.metres, 68);
        assert_eq!(
            signed_route(&corner(5, 10), |_| Ok(200))
                .unwrap_err()
                .reason,
            RoadFailure::TurnRadius
        );
        let blocked = signed_route(&shape, |p| {
            if p.x == -20 && p.y == -1 {
                Err(RoadFailure::Obstruction)
            } else {
                Ok(200)
            }
        })
        .unwrap_err();
        assert_eq!(blocked.at, Point::new(-20, -1));
        assert_eq!(blocked.reason, RoadFailure::Obstruction);
    }

    #[test]
    fn raster_diagonal_retains_its_heading_and_rejects_narrow_surface() {
        let mut route = Vec::new();
        append_route(
            std::iter::once((Point::new(0, 0), Point::new(30, 30))),
            &mut route,
            usize::MAX,
        );
        let wide = signed_route(&route, |p| {
            if (p.x - p.y).abs() <= 2 {
                Ok(130)
            } else {
                Err(RoadFailure::OffCarriageway)
            }
        })
        .unwrap();
        assert_eq!(wide.metres, 42);
        let narrow = signed_route(&route, |p| {
            if (p.x - p.y).abs() <= 1 {
                Ok(130)
            } else {
                Err(RoadFailure::OffCarriageway)
            }
        })
        .unwrap_err();
        assert_eq!(narrow.reason, RoadFailure::OffCarriageway);
        assert_eq!(narrow.candidate_metres, Some(60));
    }

    #[test]
    fn steep_grade_rejects_a_wide_straight_road() {
        let route = (0..70).map(|x| Point::new(x, 0)).collect::<Vec<_>>();
        let rejected = signed_route(&route, |p| Ok((100 + p.x.div_euclid(5)) as u16)).unwrap_err();
        assert_eq!(rejected.reason, RoadFailure::Grade);
    }

    #[test]
    fn overlapping_roads_count_once_across_signed_block_boundaries() {
        let mut roads = RoadCells::default();
        let mut reference = BTreeSet::new();
        for i in -27..=28 {
            for point in [Point::new(i, -i), Point::new(i, -8), Point::new(8, i)] {
                roads.insert(point);
                reference.insert(point);
            }
        }
        assert_eq!(roads.count, reference.len());
        for y in -30..=30 {
            for x in -30..=30 {
                let p = Point::new(x, y);
                assert_eq!(roads.contains(p), reference.contains(&p), "{p:?}");
            }
        }
    }

    #[test]
    fn leads_and_corner_costs_share_road_cells_without_changing_ties() {
        let from = Point::new(-3, 0);
        let to = Point::new(3, 0);
        let mut network = Network {
            bounds: bounds(from, to, 1),
            points: RoadCells::default(),
        };
        // Two equal detours past a closed centre. Discover the positive
        // side first, so using discovery order to break ties would fail.
        for y in [1, -1, 0] {
            network.add((-3..=3).map(|x| Point::new(x, y))).unwrap();
        }
        let mut pavement = |p| {
            if p == Point::new(0, 0) {
                Err(RoadFailure::Obstruction)
            } else {
                Ok(12)
            }
        };
        let lower = Point::new(0, -1);
        let upper = Point::new(0, 1);
        let mut search = network.search(&mut pavement);
        assert!(search.shortest(upper, to).is_some());
        assert!(search.shortest(from, Point::new(0, 0)).is_none());
        let direct = search.shortest(from, to).unwrap();
        assert_eq!(direct.len(), 9);
        assert!(direct.contains(&lower));
        let eased = search
            .weighted(from, to, |p| u32::from(p == lower))
            .unwrap();
        assert!(eased.contains(&upper));
        assert_eq!(search.shortest(from, to).unwrap(), direct);
        assert!(search.shortest(to, from).unwrap().contains(&lower));
        // A different carriageway survey sees the newly opened centre.
        assert_eq!(
            network
                .search(&mut |_| Ok(12))
                .shortest(from, to)
                .unwrap()
                .len(),
            7
        );
    }

    #[test]
    fn signed_handoff_preserves_fractional_centres_and_tangents() {
        let start = RoadEndpoint {
            point: Point::new(0, 0),
            position_mm: [220, 220],
            forward_mm: [707, 707],
        };
        let end = RoadEndpoint {
            point: Point::new(45, 45),
            position_mm: [45_350, 45_350],
            ..start
        };
        let mut network = Network {
            bounds: bounds(start.point, end.point, 10),
            points: RoadCells::default(),
        };
        let mut diagonal = Vec::new();
        append_route(
            std::iter::once((start.point, end.point)),
            &mut diagonal,
            usize::MAX,
        );
        network.add(diagonal).unwrap();
        network.add_mouth(start.point, 11).unwrap();
        network.add_mouth(end.point, 11).unwrap();
        let mut surface = |point: Point| {
            if (point.x - point.y).abs() <= 3 {
                Ok(70)
            } else {
                Err(RoadFailure::OffCarriageway)
            }
        };
        let fit = survey_network(&network, start, end, [None, None], &mut surface)
            .unwrap()
            .unwrap();
        assert_eq!(fit.positions_mm[0], start.position_mm);
        assert_eq!(fit.positions_mm.last(), Some(&end.position_mm));
        assert_eq!(fit.headings[0], [707_107; 2]);
        assert_eq!(fit.headings.last(), Some(&[707_107; 2]));
    }

    #[test]
    fn signed_second_approach_avoids_a_body_obstruction_on_the_shortest_route() {
        let endpoint = |x| RoadEndpoint {
            point: Point::new(x, 0),
            position_mm: [x * 1000, 0],
            forward_mm: [1000, 0],
        };
        let blocked = Point::new(32, 1);
        let mut network = Network {
            bounds: bounds(Point::new(0, 0), Point::new(80, 0), 20),
            points: RoadCells::default(),
        };
        let mut routes = Vec::new();
        let alternate = [(0, 0), (15, 0), (15, 16), (65, 16), (65, 0), (80, 0)];
        append_route(
            alternate.windows(2).map(|pair| {
                (
                    Point::new(pair[0].0, pair[0].1),
                    Point::new(pair[1].0, pair[1].1),
                )
            }),
            &mut routes,
            usize::MAX,
        );
        network.add(routes).unwrap();
        network.add((0..=80).map(|x| Point::new(x, 0))).unwrap();
        let mut surface = |point| {
            if point == blocked {
                Err(RoadFailure::Obstruction)
            } else {
                Ok(70)
            }
        };
        let direct = network
            .search(&mut |_| Ok(70))
            .shortest(Point::new(4, 0), Point::new(76, 0))
            .unwrap();
        let failed = directed_route(
            &direct,
            [[0., 0.], [80., 0.]],
            [[4., 0.], [76., 0.]],
            &mut surface,
        )
        .err()
        .unwrap();
        assert_eq!(failed.at, blocked);
        let fit = survey_network(
            &network,
            endpoint(0),
            endpoint(80),
            [None, Some([Point::new(15, 12), Point::new(65, 12)])],
            &mut surface,
        )
        .unwrap()
        .unwrap();
        assert!(!fit.footprint_cells().contains(&blocked));
        assert!(fit.footprint_cells().contains(&Point::new(36, 16)));
    }

    #[test]
    fn reserved_turn_uses_the_same_obstacle_and_radius_limits() {
        let spine = [[0.0, 0.0], [10.0, 0.0], [10.0, 15.0]];
        let fit = fit_turn(&spine, |_| Ok(140)).unwrap();
        assert_eq!(fit.headings[0], [1_000_000, 0]);
        assert_eq!(fit.headings.last(), Some(&[0, 1_000_000]));
        let blocked = Point::new(3, 1);
        assert!(fit.footprint_cells().contains(&blocked));
        assert_eq!(
            fit_turn(&spine, |point| if point == blocked {
                Err(RoadFailure::Obstruction)
            } else {
                Ok(140)
            })
            .unwrap_err()
            .at,
            blocked
        );
    }

    #[test]
    fn assembled_seam_checks_grades_across_either_direction_of_a_handoff() {
        let mut network = Network {
            bounds: bounds(Point::new(0, 0), Point::new(100, 0), 20),
            points: RoadCells::default(),
        };
        network.add((0..=100).map(|x| Point::new(x, 0))).unwrap();
        let grade = |point: Point| Ok(100 + ((point.x - 20).div_euclid(5)).clamp(0, 4) as u16);
        let seam = fit_turn(&[[33., 0.], [67., 0.]], grade).unwrap();
        let seams = [
            seam.contact(0, false).unwrap(),
            seam.contact(seam.positions_mm.len() - 1, false).unwrap(),
        ];
        let endpoint = |x, heading| RoadEndpoint {
            point: Point::new(x, 0),
            position_mm: [x * 1000, 0],
            forward_mm: [heading, 0],
        };
        for (from, to, heading) in [(0, 100, 1000), (100, 0, -1000)] {
            let endpoints = [endpoint(from, heading), endpoint(to, heading)];
            let fit = via_fit(&network, endpoints, &seam, seams, &mut |_| Ok(100))
                .unwrap()
                .unwrap();
            assert_eq!(fit.positions_mm[0], endpoints[0].position_mm);
            assert_eq!(fit.positions_mm.last(), Some(&endpoints[1].position_mm));
            assert!(
                fit.headings
                    .iter()
                    .all(|&forward| forward == [heading * 1000, 0])
            );
            let failed = via_fit(&network, endpoints, &seam, seams, &mut { grade })
                .unwrap()
                .unwrap_err();
            assert_eq!(failed.reason, RoadFailure::Grade);
        }
    }

    #[test]
    fn paved_alignment_window_retries_toward_clearance_and_rejects_a_pinch() {
        let endpoint = |x| RoadEndpoint {
            point: Point::new(x, 3),
            position_mm: [x * 1000, 3000],
            forward_mm: [1000, 0],
        };
        let start = endpoint(-35);
        let finish = endpoint(35);
        let mut skeleton = Vec::new();
        let points = [
            start.point,
            Point::new(-12, 3),
            Point::new(-12, 0),
            Point::new(12, 0),
            Point::new(12, 3),
            finish.point,
        ];
        append_route(
            points.windows(2).map(|ends| (ends[0], ends[1])),
            &mut skeleton,
            usize::MAX,
        );
        let mut network = Network {
            bounds: bounds(start.point, finish.point, 18),
            points: RoadCells::default(),
        };
        network.add(skeleton).unwrap();
        let mut ground = |point: Point| {
            if (0..=6).contains(&point.y) {
                Ok(70)
            } else {
                Err(RoadFailure::OffCarriageway)
            }
        };
        let failed = survey_network(&network, start, finish, [None, None], &mut ground)
            .unwrap()
            .unwrap_err();
        assert!(matches!(
            failed.reason,
            RoadFailure::TurnRadius | RoadFailure::OffCarriageway
        ));
        let fit = retry_paved_alignment(&mut network, start, finish, Point::new(0, 0), &mut ground)
            .expect("paved middle of the approach remains open");
        assert!(fit.positions_mm.iter().all(|&p| p[1] == 3000));
        assert!(fit.footprint_cells().into_iter().all(|p| ground(p).is_ok()));
        let mut narrow = |point: Point| {
            if (-1..=1).contains(&point.x) && point.y != 3 {
                Err(RoadFailure::OffCarriageway)
            } else {
                ground(point)
            }
        };
        assert!(
            retry_paved_alignment(&mut network, start, finish, Point::new(0, 0), &mut narrow)
                .is_none()
        );
    }

    #[test]
    fn street_lead_join_keeps_the_measured_position_and_heading() {
        let flat = |_| Ok(70);
        let before = fit_turn(&[[0., 2.], [18., 2.]], flat).unwrap();
        let after = fit_turn(&[[18., 2.], [35., 2.]], flat).unwrap();
        let wrong_tangent = fit_turn(&[[18., 2.], [18., 18.]], flat).unwrap();
        let assembled = join_fits_with(&before, &after, flat).unwrap();
        assert_eq!(assembled.positions_mm.first(), Some(&[0, 2000]));
        assert_eq!(assembled.positions_mm.last(), Some(&[35_000, 2000]));
        assert_eq!(assembled.metres, 35);
        assert_eq!(
            join_fits_with(&before, &wrong_tangent, flat)
                .unwrap_err()
                .reason,
            RoadFailure::TurnRadius
        );
    }

    #[test]
    fn sampled_road_turn_checks_curvature_before_applying_the_body_sweep() {
        let arc = |radius: f64| {
            (0..40)
                .map(|step| {
                    let (sin, cos) = (f64::from(step) * 0.03).sin_cos();
                    ([radius * sin, radius * (1. - cos)], [cos, sin])
                })
                .unzip::<_, _, Vec<_>, Vec<_>>()
        };
        let (positions, forwards) = arc(5.6);
        let fit = fit_sampled_turn(&positions, &forwards, |_| Ok(70)).unwrap();
        assert!(fit.footprint_cells().len() >= 25);
        let (tight, tight_forwards) = arc(5.4);
        assert_eq!(
            fit_sampled_turn(&tight, &tight_forwards, |_| Ok(70))
                .unwrap_err()
                .reason,
            RoadFailure::TurnRadius
        );
    }
}
