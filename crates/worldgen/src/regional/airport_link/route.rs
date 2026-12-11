//! County road routing between an airport's two driveway mouths and its municipality.
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap},
};

use crate::{Point, Terrain, region::CountyRoadSegment};

use super::super::{AirportTerminal, RegionalWorld, roads::append_route};

const SEARCH_MARGIN: i32 = 3_000;
const MAX_MOUTH_JOIN: u32 = 5;
const MAX_ROUTE_METRES: u32 = 18_000;
const MAX_GATEWAYS: usize = 12;
const COUNTY_TURN_RADIUS: f64 = 3.15;
const SAMPLE_SPACING: f64 = 0.80;

pub(super) struct Connection {
    pub(super) municipality: u32,
    pub(super) city: Point,
    /// Signed approach from the county gateway to an actual municipal street.
    pub(super) city_access: Vec<Point>,
    outbound_spine: Vec<[f64; 2]>,
    inbound_spine: Vec<[f64; 2]>,
}

impl Connection {
    pub(super) fn outbound_drive(&self) -> Vec<[f64; 2]> {
        drive(&self.outbound_spine)
    }

    pub(super) fn inbound_drive(&self) -> Vec<[f64; 2]> {
        drive(&self.inbound_spine)
    }
}

struct RoadGraph {
    edges: Vec<Edge>,
    junctions: BTreeMap<Point, Vec<usize>>,
}

struct Edge {
    lane: Vec<Point>,
    clear: Option<bool>,
    county: Option<CountyRoadSegment>,
}

pub(super) fn plan(
    world: &RegionalWorld,
    airport: &AirportTerminal,
    [arrival, departure]: [Point; 2],
) -> Vec<Connection> {
    let Some(city) = world
        .atlas()
        .settlements()
        .iter()
        .find(|site| site.id == airport.municipality)
    else {
        return Vec::new();
    };
    let mut access: Vec<_> = world
        .county_connections()
        .iter()
        .filter(|connection| connection.settlement == city.id)
        .filter_map(|connection| connection.route())
        .filter(|lane| lane.len() > 1 && lane.iter().all(|&point| drivable(world, point)))
        .collect();
    access.sort_unstable_by_key(|lane| (distance(lane[0], airport.road_join), lane.len(), lane[0]));
    let mut seen = BTreeSet::new();
    access.retain(|lane| seen.insert(lane[0]));
    if access.is_empty() {
        return Vec::new();
    }

    let marks: BTreeSet<_> = access
        .iter()
        .map(|lane| lane[0])
        .chain([arrival, departure])
        .collect();
    let (min, max) = bounds(airport.road_join, city.center, SEARCH_MARGIN);
    let mut graph = RoadGraph {
        edges: Vec::new(),
        junctions: BTreeMap::new(),
    };
    for segment in world.atlas().county_segments().filter(|segment| {
        let (low, high) = bounds(segment.from, segment.to, 0);
        low.x <= max.x && low.y <= max.y && high.x >= min.x && high.y >= min.y
    }) {
        graph.split(world, segment, &marks);
    }
    let outward = graph.paths(world, departure);
    let returning = graph.paths(world, arrival);
    let mut candidates: Vec<_> = access
        .into_iter()
        .filter_map(|city_access| {
            let gateway = city_access[0];
            let outbound = *outward.costs.get(&gateway)?;
            let inbound = *returning.costs.get(&gateway)?;
            Some((outbound + inbound, city_access.len(), gateway, city_access))
        })
        .collect();
    candidates.sort_unstable_by_key(|(metres, walk, gateway, _)| (*metres, *walk, *gateway));
    candidates
        .into_iter()
        .take(MAX_GATEWAYS)
        .map(|(_, _, gateway, city_access)| {
            let outbound_spine = outward.spine(&graph, gateway);
            let mut inbound_spine = returning.spine(&graph, gateway);
            inbound_spine.reverse();
            Connection {
                municipality: city.id,
                city: gateway,
                city_access,
                outbound_spine,
                inbound_spine,
            }
        })
        .collect()
}

impl RoadGraph {
    fn split(
        &mut self,
        world: &RegionalWorld,
        segment: CountyRoadSegment,
        marks: &BTreeSet<Point>,
    ) {
        let lane = raster(segment.from, segment.to);
        let mut split = BTreeSet::from([0, lane.len() - 1]);
        let (min, max) = bounds(segment.from, segment.to, MAX_MOUTH_JOIN as i32);
        for &mark in marks {
            if mark.x < min.x || mark.x > max.x || mark.y < min.y || mark.y > max.y {
                continue;
            }
            let Some((index, separation)) = lane
                .iter()
                .enumerate()
                .map(|(index, &candidate)| (index, distance(mark, candidate)))
                .min_by_key(|&(index, separation)| (separation, index))
            else {
                continue;
            };
            if separation > MAX_MOUTH_JOIN {
                continue;
            }
            let join = raster(mark, lane[index]);
            if join.iter().all(|&point| drivable(world, point)) {
                split.insert(index);
                self.register(join, Some(true), None);
            }
        }
        let split: Vec<_> = split.into_iter().collect();
        for pair in split.windows(2) {
            self.register(lane[pair[0]..=pair[1]].to_vec(), None, Some(segment));
        }
    }

    fn register(
        &mut self,
        lane: Vec<Point>,
        clear: Option<bool>,
        county: Option<CountyRoadSegment>,
    ) {
        if lane.len() <= 1 {
            return;
        }
        for end in [lane[0], lane[lane.len() - 1]] {
            self.junctions
                .entry(end)
                .or_default()
                .push(self.edges.len());
        }
        self.edges.push(Edge {
            lane,
            clear,
            county,
        });
    }

    fn paths(&mut self, world: &RegionalWorld, from: Point) -> Paths {
        let mut result = Paths {
            from,
            costs: HashMap::from([(from, 0)]),
            previous: HashMap::new(),
        };
        let mut pending = BinaryHeap::from([Reverse((0, from))]);
        while let Some(Reverse((cost, point))) = pending.pop() {
            if result.costs.get(&point) != Some(&cost) {
                continue;
            }
            for &index in self.junctions.get(&point).into_iter().flatten() {
                let edge = &mut self.edges[index];
                let next = if point == edge.lane[0] {
                    edge.lane[edge.lane.len() - 1]
                } else {
                    edge.lane[0]
                };
                let metres = cost + edge.lane.len() as u32 - 1;
                if metres > MAX_ROUTE_METRES
                    || result
                        .costs
                        .get(&next)
                        .is_some_and(|&earlier| earlier <= metres)
                {
                    continue;
                }
                let clear = *edge
                    .clear
                    .get_or_insert_with(|| edge.lane.iter().all(|&p| drivable(world, p)));
                if clear {
                    result.costs.insert(next, metres);
                    result.previous.insert(next, (point, index));
                    pending.push(Reverse((metres, next)));
                }
            }
        }
        result
    }
}

struct Paths {
    from: Point,
    costs: HashMap<Point, u32>,
    previous: HashMap<Point, (Point, usize)>,
}

impl Paths {
    fn spine(&self, graph: &RoadGraph, target: Point) -> Vec<[f64; 2]> {
        let mut point = target;
        let mut edges = Vec::new();
        while point != self.from {
            let (before, edge) = self.previous[&point];
            edges.push((before, edge));
            point = before;
        }
        let mut spine = vec![coordinates(self.from)];
        edges.reverse();
        for (step, &(from, index)) in edges.iter().enumerate() {
            let edge = &graph.edges[index];
            let lane = &edge.lane;
            let to = if from == lane[0] {
                lane[lane.len() - 1]
            } else {
                lane[0]
            };
            let Some(&(_, next)) = edges.get(step + 1) else {
                spine.push(coordinates(to));
                continue;
            };
            match (edge.county, graph.edges[next].county) {
                // Intermediate splits on one alignment serve other gateways.
                // Carry the exact original vector through them.
                (Some(a), Some(b)) if a == b => {}
                (Some(segment), None) | (None, Some(segment)) => {
                    spine.push(project(to, segment));
                }
                _ => spine.push(coordinates(to)),
            }
        }
        spine.dedup();
        spine
    }
}

fn coordinates(point: Point) -> [f64; 2] {
    [f64::from(point.x), f64::from(point.y)]
}

fn project(point: Point, segment: CountyRoadSegment) -> [f64; 2] {
    let from = coordinates(segment.from);
    let axis = difference(coordinates(segment.to), from);
    let along = (dot(difference(coordinates(point), from), axis) / dot(axis, axis)).clamp(0.0, 1.0);
    offset(from, scale(axis, along))
}

fn raster(from: Point, to: Point) -> Vec<Point> {
    let mut lane = Vec::new();
    append_route(std::iter::once((from, to)), &mut lane, usize::MAX);
    lane
}

fn bounds(one: Point, two: Point, margin: i32) -> (Point, Point) {
    (
        Point::new(one.x.min(two.x) - margin, one.y.min(two.y) - margin),
        Point::new(one.x.max(two.x) + margin, one.y.max(two.y) + margin),
    )
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

pub(super) fn drivable(world: &RegionalWorld, point: Point) -> bool {
    let tile = world.tile(point);
    matches!(tile.terrain, Terrain::Road | Terrain::Bridge)
        && tile.feature.is_none()
        && !world.ground_detail_blocks_at(point)
}

/// Follow the retained county vectors, rounding their junctions. Adjacent
/// turns share short legs, including the endpoints' signed driveway joins.
fn drive(legs: &[[f64; 2]]) -> Vec<[f64; 2]> {
    if legs.len() < 2 {
        return legs.to_vec();
    }
    let mut lane = vec![legs[0]];
    for corner in legs.windows(3) {
        let a = corner[0];
        let bend = corner[1];
        let b = corner[2];
        let delta = [difference(bend, a), difference(b, bend)];
        let lengths = delta.map(length);
        if lengths.contains(&0.0) {
            continue;
        }
        let [before, after] =
            std::array::from_fn(|index| scale(delta[index], 1.0 / lengths[index]));
        let cosine = dot(before, after).clamp(-1.0, 1.0);
        if cosine.abs() >= 0.9999 {
            straight(&mut lane, bend);
            continue;
        }
        let angle = cosine.acos();
        let tangent = (angle / 2.0).tan();
        let retreat = (COUNTY_TURN_RADIUS * tangent)
            .min(lengths[0] * 0.45)
            .min(lengths[1] * 0.45);
        let radius = retreat / tangent;
        let start = difference(bend, scale(before, retreat));
        let end = offset(bend, scale(after, retreat));
        let sign = (before[0] * after[1] - before[1] * after[0]).signum();
        let center = offset(start, scale([-before[1], before[0]], radius * sign));
        let first = difference(start, center);
        let steps = (radius * angle / SAMPLE_SPACING).ceil() as usize;
        straight(&mut lane, start);
        for index in 1..steps {
            let a = angle * sign * index as f64 / steps as f64;
            let (sin, cos) = a.sin_cos();
            lane.push(offset(
                center,
                [
                    first[0] * cos - first[1] * sin,
                    first[0] * sin + first[1] * cos,
                ],
            ));
        }
        lane.push(end);
    }
    straight(&mut lane, legs[legs.len() - 1]);
    lane
}

fn straight(lane: &mut Vec<[f64; 2]>, to: [f64; 2]) {
    let from = lane[lane.len() - 1];
    let advance = difference(to, from);
    let steps = (length(advance) / SAMPLE_SPACING).ceil() as usize;
    if steps == 0 {
        return;
    }
    for i in 1..steps {
        lane.push(offset(from, scale(advance, i as f64 / steps as f64)));
    }
    lane.push(to);
}

fn difference(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn offset(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] + b[0], a[1] + b[1]]
}

fn scale(a: [f64; 2], factor: f64) -> [f64; 2] {
    [a[0] * factor, a[1] * factor]
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn length(a: [f64; 2]) -> f64 {
    a[0].hypot(a[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_follows_the_underlying_diagonal_and_rounds_a_real_turn() {
        let path = drive(&[[-37.0, -20.0], [-17.0, 0.0], [5.0, -22.0]]);
        assert_eq!(path[0], [-37.0, -20.0]);
        assert_eq!(path[path.len() - 1], [5.0, -22.0]);
        assert!(
            path.iter()
                .take(26)
                .all(|[x, z]| (z - x - 17.0).abs() < 1e-10)
        );
        assert!(
            path.iter()
                .any(|[x, z]| (-20.0..-14.0).contains(x) && (-2.0..-0.8).contains(z))
        );
        assert!(path.iter().all(|[_, z]| *z < 0.0));
        assert!(path.windows(2).all(|pair| {
            let step = length(difference(pair[0], pair[1]));
            step > 0.0 && step <= SAMPLE_SPACING + 1e-10
        }));
    }
}
