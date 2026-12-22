//! Fit serviced curb space and measure the swept envelope of the resulting loop.
use std::{
    collections::{BTreeMap, HashMap},
    f64::consts::PI,
};

use crate::{Point, Terrain};

use super::{
    AirportLinkGatewayHandoff, AirportLinkGatewayHandoffs, AirportLinkGeometryPose,
    AirportLinkLine, AirportLinkShelter, AirportLinkStop, AirportLinkSurface as Surface,
    AirportTerminal, RegionalWorld, route,
};
use crate::regional::{AirportSurface, roads::append_route};

type Position = [f64; 2];
type Surfaces = BTreeMap<Point, Surface>;

const HALF_LENGTH: f64 = 3.05;
const HALF_WIDTH: f64 = 1.09;
const DOOR_LEAD: f64 = 1.4;
const CURB_CENTER: f64 = -4.6;

#[derive(Clone, Copy)]
struct Frame {
    origin: Point,
    east: [i32; 2],
    south: [i32; 2],
}

impl Frame {
    fn position(self, [x, z]: Position) -> Position {
        let origin = coordinates(self.origin);
        [0, 1].map(|axis| {
            origin[axis] + x * f64::from(self.east[axis]) + z * f64::from(self.south[axis])
        })
    }

    fn point(self, x: i32, z: i32) -> Point {
        point(self.position([f64::from(x), f64::from(z)]))
    }
}

struct End {
    before: Vec<Position>,
    after: Vec<Position>,
    stop: AirportLinkStop,
    surfaces: Surfaces,
}

#[derive(Clone, Copy)]
struct GatewayLayout {
    lead: i32,
    entry_radius: i32,
    bay_radius: i32,
    turnaround: i32,
}

struct GatewayApproach {
    origin: Point,
    heading: [i32; 2],
    outbound: Vec<Position>,
    inbound: Vec<Position>,
    walk: Vec<Point>,
}

const GATEWAYS: [GatewayLayout; 4] = [
    GatewayLayout {
        lead: 1,
        entry_radius: 6,
        bay_radius: 7,
        turnaround: 21,
    },
    GatewayLayout {
        lead: 1,
        entry_radius: 5,
        bay_radius: 5,
        turnaround: 16,
    },
    GatewayLayout {
        lead: 9,
        entry_radius: 5,
        bay_radius: 5,
        turnaround: 16,
    },
    GatewayLayout {
        lead: 17,
        entry_radius: 5,
        bay_radius: 5,
        turnaround: 16,
    },
];

pub(super) fn fit(
    world: &RegionalWorld,
    airport: &AirportTerminal,
) -> Option<(AirportLinkLine, Surfaces)> {
    let mouth = |x| {
        (-89..=-63)
            .rev()
            .map(|z| airport.at(x, z))
            .find(|&p| world.atlas().county_road(p) && world.tile(p).terrain == Terrain::Road)
    };
    let mouths = [mouth(-10)?, mouth(10)?];
    let terminal = terminal_end(airport, mouths);
    let connections = route::plan(world, airport, mouths);
    for layout in GATEWAYS {
        if let Some(line) = fit_gateway(world, airport, &terminal, &connections, layout, 0) {
            return Some(line);
        }
    }
    // The signed connector can border a building or an established sidewalk.
    // In that case reserve a turnout on the same road before the junction, and
    // sign the walk through the existing connector instead of relocating it.
    for setback in [12, 24, 40, 64, 96] {
        if let Some(line) = fit_gateway(
            world,
            airport,
            &terminal,
            &connections,
            GATEWAYS[1],
            setback,
        ) {
            return Some(line);
        }
    }
    None
}

fn fit_gateway(
    world: &RegionalWorld,
    airport: &AirportTerminal,
    terminal: &End,
    connections: &[route::Connection],
    layout: GatewayLayout,
    setback: usize,
) -> Option<(AirportLinkLine, Surfaces)> {
    for connection in connections {
        let Some(approach) = gateway_approach(world, connection, setback) else {
            continue;
        };
        for side in [1, -1] {
            let south = [-approach.heading[1] * side, approach.heading[0] * side];
            let frame = Frame {
                origin: approach.origin,
                east: approach.heading,
                south,
            };
            let Some(gateway) = gateway_end(world, frame, &approach.walk, side, layout) else {
                continue;
            };
            let to_airport = join(
                join(gateway.after.clone(), &approach.inbound),
                &terminal.before,
            );
            let to_city = join(
                join(terminal.after.clone(), &approach.outbound),
                &gateway.before,
            );
            let mut positions = regular(&to_airport);
            let airport_index = positions.len() - 1;
            let city_leg = regular(&to_city);
            positions.extend_from_slice(&city_leg[1..city_leg.len() - 1]);
            let mut surfaces = terminal.surfaces.clone();
            surfaces.extend(gateway.surfaces);
            let mut airport_stop = terminal.stop.clone();
            airport_stop.lane_index = airport_index;
            let mut line = AirportLinkLine {
                id: airport.id,
                airport: airport.id,
                municipality: connection.municipality,
                stops: [gateway.stop, airport_stop],
                lane: positions.iter().copied().map(point).collect(),
                positions_mm: positions
                    .into_iter()
                    .map(|p| p.map(|value| (value * 1000.).round() as i32))
                    .collect(),
                gateway_handoffs: AirportLinkGatewayHandoffs::default(),
            };
            if survey(world, airport, &line, &mut surfaces) {
                line.gateway_handoffs = gateway_handoffs(world, &line);
                return Some((line, surfaces));
            }
        }
    }
    None
}

fn gateway_handoffs(world: &RegionalWorld, line: &AirportLinkLine) -> AirportLinkGatewayHandoffs {
    // Use a full vehicle-length lead on both sides of a road handoff and
    // retain a few spaced alternatives for a signed intersection farther out.
    const STRAIGHT_LEAD: usize = 6;
    const SEARCH_METRES: usize = 150;
    const MIN_SPACING_METRES: usize = 12;
    const MAX_CONTACTS: usize = 5;
    let len = line.lane.len();
    let gateway = line.stops[0].lane_index;
    let terminal = line.stops[1].lane_index;
    let airportward = (terminal + len - gateway) % len;

    let contacts = |from_gateway: bool, leg_length: usize| {
        let mut result = Vec::new();
        let last = (SEARCH_METRES + 1).min(leg_length.saturating_sub(STRAIGHT_LEAD));
        let lane_index =
            |metres: usize| (gateway + if from_gateway { metres } else { len - metres }) % len;
        let mut next_contact = STRAIGHT_LEAD;
        for metres in STRAIGHT_LEAD..last {
            if metres < next_contact {
                continue;
            }
            let index = lane_index(metres);
            let pose = line.pose(index, 0.);
            let center = line.lane_position_mm(index);
            let straight = (metres - STRAIGHT_LEAD..=metres + STRAIGHT_LEAD).all(|offset| {
                let nearby = lane_index(offset);
                let point = line.lane[nearby];
                let [x, y] = line.lane_position_mm(nearby);
                let dx = (x - center[0]) as f32;
                let dy = (y - center[1]) as f32;
                let cross = dx * pose.forward[1] - dy * pose.forward[0];
                cross.abs() <= 90.
                    && world.atlas().county_road(point)
                    && route::drivable(world, point)
            });
            if !straight {
                continue;
            }
            result.push(AirportLinkGatewayHandoff {
                lane_index: index,
                point: line.lane[index],
                position_mm: center,
                forward_mm: pose.forward.map(|axis| (axis * 1_000.).round() as i32),
            });
            next_contact = metres + MIN_SPACING_METRES;
            if result.len() == MAX_CONTACTS {
                break;
            }
        }
        result
    };
    AirportLinkGatewayHandoffs {
        departure: contacts(true, airportward),
        arrival: contacts(false, len - airportward),
    }
}

fn gateway_approach(
    world: &RegionalWorld,
    connection: &route::Connection,
    setback: usize,
) -> Option<GatewayApproach> {
    let mut outbound = connection.outbound_drive();
    let mut inbound = connection.inbound_drive();
    let origin = if setback == 0 {
        connection.city
    } else {
        point(*outbound.get(outbound.len().checked_sub(setback + 1)?)?)
    };
    let target = coordinates(origin);
    let mut walk = Vec::new();
    let channel = outbound.len() - setback - 1;
    if setback > 0 {
        let opposite = (0..inbound.len().min(2 * setback + 12)).min_by(|&a, &b| {
            distance(target, inbound[a]).total_cmp(&distance(target, inbound[b]))
        })?;
        if distance(target, inbound[opposite]) > 0.9 {
            return None;
        }
        let landmarks: Vec<_> = std::iter::once(origin)
            .chain(outbound[channel + 1..].iter().copied().map(point))
            .collect();
        append_route(
            landmarks.windows(2).map(|pair| (pair[0], pair[1])),
            &mut walk,
            usize::MAX,
        );
        if !walk.iter().copied().all(|p| route::drivable(world, p)) {
            return None;
        }
        outbound.truncate(channel);
        outbound.push(target);
        inbound.drain(..opposite);
        inbound[0] = target;
    }
    walk.extend(
        connection
            .city_access
            .iter()
            .copied()
            .skip(usize::from(setback > 0)),
    );
    let lookback = outbound[outbound.len().saturating_sub(18)];
    let heading = cardinal(difference(target, lookback));
    Some(GatewayApproach {
        origin,
        heading,
        outbound,
        inbound,
        walk,
    })
}

fn terminal_end(airport: &AirportTerminal, mouths: [Point; 2]) -> End {
    let cross = airport.at(1, 0);
    let frame = Frame {
        origin: airport.id,
        east: [cross.x - airport.id.x, cross.y - airport.id.y],
        south: airport.inward,
    };
    let half = airport.half_width();
    let tail = -f64::from(half) - 10.;
    let door_x = -half + 7;
    let stop_center = f64::from(door_x) - DOOR_LEAD;
    let approach = |mouth_z| {
        let mut lane = vec![[-10., f64::from(mouth_z)], [-10., -21.1]];
        arc(&mut lane, [-15.5, -21.1], 5.5, 0., PI / 2.);
        lane.push([tail, -15.6]);
        arc(&mut lane, [tail, -10.1], 5.5, -PI / 2., -3. * PI / 2.);
        lane
    };
    let mut before = approach(airport.local(mouths[0]).y);
    before.push([stop_center, CURB_CENTER]);
    let mut after = vec![[stop_center, CURB_CENTER]];
    after.extend(
        approach(airport.local(mouths[1]).y)
            .into_iter()
            .rev()
            .map(|[x, z]| [-x, z]),
    );

    let boarding = airport.at(door_x, -3);
    let marker = airport.at(door_x - 3, -1);
    let destination = airport.at(0, -1);
    let walk = (door_x..=0)
        .map(|x| airport.at(x, -3))
        .chain([-2, -1].map(|z| airport.at(0, z)))
        .collect();
    let mut surfaces = BTreeMap::from([(boarding, Surface::Boarding), (marker, Surface::Marker)]);
    for x in -1..=1 {
        for z in -6..=-4 {
            surfaces.insert(airport.at(x, z), Surface::Crossing);
        }
    }
    End {
        before: before.into_iter().map(|p| frame.position(p)).collect(),
        after: after.into_iter().map(|p| frame.position(p)).collect(),
        stop: AirportLinkStop {
            boarding,
            destination,
            lane_index: 0,
            forward: frame.east,
            marker,
            shelter: None,
            walk,
        },
        surfaces,
    }
}

fn gateway_end(
    world: &RegionalWorld,
    frame: Frame,
    access: &[Point],
    side: i32,
    layout: GatewayLayout,
) -> Option<End> {
    let lead = f64::from(layout.lead);
    let entry_radius = f64::from(layout.entry_radius);
    let bay_radius = f64::from(layout.bay_radius);
    let lane_x = layout.lead + layout.entry_radius;
    let boarding_z = layout.turnaround - 6;
    let turn_x = f64::from(lane_x);
    let turn_z = f64::from(layout.turnaround);
    let stop = [turn_x, f64::from(boarding_z - 1)];
    let mut before = vec![[0., 0.], [lead, 0.]];
    arc(
        &mut before,
        [lead, entry_radius],
        entry_radius,
        -PI / 2.,
        0.,
    );
    before.push(stop);
    let mut after = vec![stop, [turn_x, turn_z]];
    arc(
        &mut after,
        [turn_x + bay_radius, turn_z],
        bay_radius,
        PI,
        0.,
    );
    let return_x = turn_x + 2. * bay_radius;
    after.push([return_x, entry_radius]);
    arc(
        &mut after,
        [return_x - entry_radius, entry_radius],
        entry_radius,
        0.,
        -PI / 2.,
    );
    after.push([0., 0.]);

    // Passenger doors are on the right. A mirrored approach puts the pad inside the loop.
    let apron_x = lane_x - side * 2;
    let shelter_x = lane_x - side * 5;
    let boarding = frame.point(apron_x, boarding_z);
    let marker = frame.point(apron_x - side, boarding_z - 3);
    let shelter = AirportLinkShelter {
        anchor: frame.point(shelter_x, boarding_z),
        facing: frame.east.map(|axis| axis * side),
    };
    let mut surfaces = BTreeMap::new();
    for x in shelter_x.min(apron_x)..=shelter_x.max(apron_x) {
        for z in boarding_z - 3..=boarding_z + 3 {
            let p = frame.point(x, z);
            if !clear_land(world, p) {
                return None;
            }
            surfaces.insert(
                p,
                if x == shelter_x {
                    Surface::Shelter
                } else {
                    Surface::Walk
                },
            );
        }
    }
    surfaces.insert(boarding, Surface::Boarding);
    surfaces.insert(marker, Surface::Marker);
    let mut walk = (0..=boarding_z)
        .rev()
        .map(|z| frame.point(apron_x, z))
        .collect::<Vec<_>>();
    let bridge = (0..apron_x).rev().map(|x| frame.point(x, 0));
    walk.extend(bridge);
    for &p in &walk[1..] {
        if matches!(world.tile(p).terrain, Terrain::Road | Terrain::Bridge)
            && !world.ground_detail_blocks_at(p)
        {
            continue;
        }
        if !clear_land(world, p) {
            return None;
        }
        surfaces.entry(p).or_insert(Surface::Walk);
    }
    walk.extend_from_slice(&access[1..]);
    Some(End {
        before: before.into_iter().map(|p| frame.position(p)).collect(),
        after: after.into_iter().map(|p| frame.position(p)).collect(),
        stop: AirportLinkStop {
            boarding,
            destination: *walk.last()?,
            lane_index: 0,
            forward: frame.south,
            marker,
            shelter: Some(shelter),
            walk,
        },
        surfaces,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Land {
    Road,
    Open,
    Crossing,
    Closed,
}

fn survey(
    world: &RegionalWorld,
    airport: &AirportTerminal,
    line: &AirportLinkLine,
    surfaces: &mut Surfaces,
) -> bool {
    let mut land = HashMap::new();
    for index in 0..line.lane.len() {
        for fraction in [0., 0.25, 0.5, 0.75] {
            let pose = line.pose(index, fraction);
            if !pose.forward.iter().all(|axis| axis.is_finite()) {
                return false;
            }
            for p in footprint(pose) {
                if let Some(surface) = surfaces.get_mut(&p) {
                    match surface {
                        Surface::Turnout | Surface::Crossing => continue,
                        Surface::Walk => {
                            *surface = Surface::Crossing;
                            continue;
                        }
                        Surface::Boarding | Surface::Shelter | Surface::Marker => return false,
                    }
                }
                match *land.entry(p).or_insert_with(|| terrain(world, airport, p)) {
                    Land::Road => {}
                    Land::Open => {
                        surfaces.insert(p, Surface::Turnout);
                    }
                    Land::Crossing => {
                        surfaces.insert(p, Surface::Crossing);
                    }
                    Land::Closed => return false,
                }
            }
        }
    }
    surfaces.len() <= 7_500
}

/// Intersect the rendered oriented body with metre tiles. The four separating
/// axes are the tile axes and the vehicle's length and width axes.
fn footprint(pose: AirportLinkGeometryPose) -> impl Iterator<Item = Point> {
    let [x, y] = pose.position.map(f64::from);
    let [fx, fy] = pose.forward.map(f64::from);
    let extent_x = HALF_LENGTH * fx.abs() + HALF_WIDTH * fy.abs() + 0.5;
    let extent_y = HALF_LENGTH * fy.abs() + HALF_WIDTH * fx.abs() + 0.5;
    let tile_extent = (fx.abs() + fy.abs()) * 0.5;
    ((x - extent_x).ceil() as i32..=(x + extent_x).floor() as i32).flat_map(move |col| {
        ((y - extent_y).ceil() as i32..=(y + extent_y).floor() as i32).filter_map(move |row| {
            let dx = f64::from(col) - x;
            let dy = f64::from(row) - y;
            let length = dx * fx + dy * fy;
            let width = dx * fy - dy * fx;
            (length.abs() < HALF_LENGTH + tile_extent && width.abs() < HALF_WIDTH + tile_extent)
                .then_some(Point::new(col, row))
        })
    })
}

fn terrain(world: &RegionalWorld, airport: &AirportTerminal, p: Point) -> Land {
    if let Some(surface) = airport.surface(p) {
        return match surface {
            AirportSurface::Drive | AirportSurface::Curb => Land::Road,
            AirportSurface::Walk if airport.local(p).y <= -4 => Land::Crossing,
            _ => Land::Closed,
        };
    }
    if world.ground_detail_blocks_at(p) {
        return Land::Closed;
    }
    let tile = world.tile(p);
    if tile.feature.is_some() {
        return Land::Closed;
    }
    match tile.terrain {
        Terrain::Road | Terrain::Bridge => Land::Road,
        Terrain::Grass | Terrain::Sand => Land::Open,
        _ => Land::Closed,
    }
}

fn clear_land(world: &RegionalWorld, p: Point) -> bool {
    let tile = world.tile(p);
    tile.feature.is_none()
        && matches!(tile.terrain, Terrain::Grass | Terrain::Sand)
        && !world.ground_detail_blocks_at(p)
        && world.airport_at(p).is_none()
}

fn arc(lane: &mut Vec<Position>, center: Position, radius: f64, from: f64, to: f64) {
    let steps = ((to - from).abs() * radius / 0.45).ceil() as u32;
    lane.extend((1..=steps).map(|step| {
        let angle = from + (to - from) * f64::from(step) / f64::from(steps);
        [
            center[0] + radius * angle.cos(),
            center[1] + radius * angle.sin(),
        ]
    }));
}

/// Join two paths at their shared control point, clipping both sides before rounding the corner.
fn join(mut first: Vec<Position>, second: &[Position]) -> Vec<Position> {
    let Some(&joint) = first.last() else {
        return second.to_vec();
    };
    let (cut, before) = trim(first.iter().copied().rev(), 4.0);
    let (start, after) = trim(second.iter().copied(), 4.0);
    first.truncate(first.len().saturating_sub(cut + 1));
    first.push(before);
    first.extend((1..=20).map(|step| {
        let t = f64::from(step) / 20.;
        interpolate(
            interpolate(before, joint, t),
            interpolate(joint, after, t),
            t,
        )
    }));
    if let Some(tail) = second.get(start + 1..) {
        first.extend_from_slice(tail);
    }
    first
}

fn trim(mut points: impl Iterator<Item = Position>, mut metres: f64) -> (usize, Position) {
    let Some(mut start) = points.next() else {
        return (0, [0.0, 0.0]);
    };
    let mut last_index = 0;
    for (index, end) in points.enumerate() {
        last_index = index;
        let interval = distance(start, end);
        if interval >= metres && interval > 0.0 {
            return (index, interpolate(start, end, metres / interval));
        }
        metres -= interval;
        start = end;
    }
    (last_index, start)
}

fn regular(path: &[Position]) -> Vec<Position> {
    let (Some(&first), Some(&last)) = (path.first(), path.last()) else {
        return Vec::new();
    };
    let length: f64 = path.windows(2).map(|pair| distance(pair[0], pair[1])).sum();
    let steps = (length.ceil() as usize).max(1);
    let spacing = length / steps as f64;
    let mut result = Vec::with_capacity(steps + 1);
    result.push(first);
    let mut walked = 0.;
    for pair in path.windows(2) {
        let segment = distance(pair[0], pair[1]);
        let end = walked + segment;
        if segment > 0.0 {
            while result.len() < steps && result.len() as f64 * spacing < end {
                result.push(interpolate(
                    pair[0],
                    pair[1],
                    (result.len() as f64 * spacing - walked) / segment,
                ));
            }
        }
        walked = end;
    }
    result.push(last);
    result
}

fn coordinates(p: Point) -> Position {
    [f64::from(p.x), f64::from(p.y)]
}
fn point(p: Position) -> Point {
    Point::new(p[0].round() as i32, p[1].round() as i32)
}
fn difference(a: Position, b: Position) -> Position {
    [a[0] - b[0], a[1] - b[1]]
}
fn distance(a: Position, b: Position) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn interpolate(a: Position, b: Position, t: f64) -> Position {
    [0, 1].map(|axis| a[axis] + (b[axis] - a[axis]) * t)
}

fn cardinal([x, z]: Position) -> [i32; 2] {
    if x.abs() >= z.abs() {
        [x.signum() as i32, 0]
    } else {
        [0, z.signum() as i32]
    }
}
