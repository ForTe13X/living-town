//! A municipal road journey with a physical industrial side trip.

use rustc_hash::FxHashMap;

use crate::{Point, Terrain, region::RoadClass};

use super::{IndustryTile, RegionalWorld, SurveyRoute, distance};

const MAX_ROUTE_POINTS: usize = 24_001;
const STOP_SPACING: usize = 120;
const MIN_BRIDGE_LENGTH: usize = 8;
const FIELD_PROBE_STEP: usize = 24;
const MAX_JUNCTION_REACH: i32 = 24;
const FIELD_OFFSETS: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JourneyStop {
    Departure,
    Gateway,
    Apron,
    Fields,
    Bridge,
    Arrival,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JourneyWaypoint {
    pub kind: JourneyStop,
    pub index: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RegionalJourney {
    pub route: SurveyRoute,
    pub waypoints: Vec<JourneyWaypoint>,
    pub settlements: [u32; 2],
}

#[derive(Clone, Copy)]
struct Spur {
    forward: [i32; 2],
    steps: i32,
}

struct Stops {
    gateway: usize,
    spur: Spur,
    fields: usize,
    bridge: usize,
    reverse: bool,
    ordered: bool,
}

pub(super) fn plan(world: &RegionalWorld) -> Option<RegionalJourney> {
    let roads = world.stitched.as_ref()?;
    let junctions = industrial_junctions(world);
    if junctions.is_empty() {
        return None;
    }
    let mut links = world
        .atlas()
        .roads()
        .iter()
        .filter(|link| link.class >= RoadClass::Collector)
        .map(|link| {
            let length: u32 = link
                .points
                .windows(2)
                .map(|pair| distance(pair[0], pair[1]))
                .sum();
            (length, link.from, link.to)
        })
        .collect::<Vec<_>>();
    links.sort_unstable();

    let mut fallback = None;
    for (_, from, to) in links {
        let Some(points) = roads.route(from, to, MAX_ROUTE_POINTS + 1) else {
            continue;
        };
        if points.len() > MAX_ROUTE_POINTS {
            continue;
        }
        let Some(stops) = find_stops(world, &points, &junctions) else {
            continue;
        };
        if points.len() + 2 * stops.spur.steps as usize > MAX_ROUTE_POINTS
            || !points.iter().all(|&point| drivable(world, point))
        {
            continue;
        }
        if stops.ordered {
            return Some(compose(points, [from, to], stops));
        }
        if fallback.is_none() {
            fallback = Some(compose(points, [from, to], stops));
        }
    }
    fallback
}

fn industrial_junctions(world: &RegionalWorld) -> FxHashMap<Point, Spur> {
    let mut junctions = FxHashMap::<Point, Spur>::default();
    for &site in world.industrial_sites() {
        let apron_steps = distance(site.apron, site.access) as i32;
        if !drivable(world, site.access)
            || !(1..=apron_steps).all(|step| {
                let point = advance(site.access, site.forward, step);
                site.tile(point) == Some(IndustryTile::Drive) && drivable(world, point)
            })
        {
            continue;
        }
        // Replay the straight connection by which the industrial atlas put
        // this parcel on a road. Only a junction on the itinerary is used.
        for back in 0..=MAX_JUNCTION_REACH {
            let point = advance(site.access, site.forward, -back);
            if !drivable(world, point) {
                break;
            }
            let spur = Spur {
                forward: site.forward,
                steps: apron_steps + back,
            };
            let entry = junctions.entry(point).or_insert(spur);
            if spur.steps < entry.steps {
                *entry = spur;
            }
        }
    }
    junctions
}

fn find_stops(
    world: &RegionalWorld,
    points: &[Point],
    junctions: &FxHashMap<Point, Spur>,
) -> Option<Stops> {
    let last = points.len().checked_sub(1)?;
    let interior = STOP_SPACING..last.saturating_sub(STOP_SPACING);
    let gateways = interior
        .clone()
        .filter_map(|index| junctions.get(&points[index]).map(|&spur| (index, spur)))
        .collect::<Vec<_>>();
    if gateways.is_empty() {
        return None;
    }
    let bridges = bridge_centres(world, points, interior.clone());
    if bridges.is_empty() {
        return None;
    }
    let fields = interior
        .step_by(FIELD_PROBE_STEP)
        .filter(|&index| has_field_view(world, points[index]))
        .collect::<Vec<_>>();
    let mut fallback = None;
    for (gateway, spur) in gateways {
        for &bridge in &bridges {
            if gateway.abs_diff(bridge) < 2 * STOP_SPACING {
                continue;
            }
            let separated = |&&field: &&usize| {
                field.abs_diff(gateway) >= STOP_SPACING && field.abs_diff(bridge) >= STOP_SPACING
            };
            for &field in fields.iter().filter(separated) {
                let ordered = (gateway.min(bridge)..=gateway.max(bridge)).contains(&field);
                let stops = Stops {
                    gateway,
                    spur,
                    fields: field,
                    bridge,
                    reverse: gateway > bridge,
                    ordered,
                };
                if ordered {
                    return Some(stops);
                }
                if fallback.is_none() {
                    fallback = Some(stops);
                }
            }
        }
    }
    fallback
}

fn bridge_centres(
    world: &RegionalWorld,
    points: &[Point],
    interior: std::ops::Range<usize>,
) -> Vec<usize> {
    let over_water = |index| {
        let point = points[index];
        !world.atlas().is_dry_ground(point) && world.tile(point).terrain == Terrain::Bridge
    };
    let mut centres = Vec::new();
    let mut index = interior.start;
    while index < interior.end {
        if !over_water(index) {
            index += 1;
            continue;
        }
        let first = index;
        index += 1;
        while index < interior.end && over_water(index) {
            index += 1;
        }
        if index - first >= MIN_BRIDGE_LENGTH {
            centres.push(first + (index - first) / 2);
        }
    }
    centres
}

fn has_field_view(world: &RegionalWorld, point: Point) -> bool {
    let atlas = world.atlas();
    atlas.is_dry_ground(point)
        && atlas
            .sample(point)
            .is_some_and(|sample| sample.settlement.is_none())
        && FIELD_OFFSETS.into_iter().any(|side| {
            [12, 20]
                .into_iter()
                .all(|metres| world.tile(advance(point, side, metres)).terrain == Terrain::Field)
        })
}

fn compose(mut points: Vec<Point>, mut settlements: [u32; 2], mut stops: Stops) -> RegionalJourney {
    if stops.reverse {
        let last = points.len() - 1;
        points.reverse();
        settlements.reverse();
        stops.gateway = last - stops.gateway;
        stops.fields = last - stops.fields;
        stops.bridge = last - stops.bridge;
    }
    let gateway = points[stops.gateway];
    let steps = stops.spur.steps;
    let side_trip = (1..=steps)
        .chain((0..steps).rev())
        .map(|step| advance(gateway, stops.spur.forward, step));
    points.splice(stops.gateway + 1..stops.gateway + 1, side_trip);
    let reindex = |index| index + usize::from(index > stops.gateway) * steps as usize * 2;
    let mut waypoints = vec![
        JourneyWaypoint {
            kind: JourneyStop::Departure,
            index: 0,
        },
        JourneyWaypoint {
            kind: JourneyStop::Gateway,
            index: stops.gateway,
        },
        JourneyWaypoint {
            kind: JourneyStop::Apron,
            index: stops.gateway + steps as usize,
        },
        JourneyWaypoint {
            kind: JourneyStop::Fields,
            index: reindex(stops.fields),
        },
        JourneyWaypoint {
            kind: JourneyStop::Bridge,
            index: reindex(stops.bridge),
        },
        JourneyWaypoint {
            kind: JourneyStop::Arrival,
            index: points.len() - 1,
        },
    ];
    waypoints.sort_unstable_by_key(|stop| stop.index);
    let [from, to] = settlements;
    let bridge = points[reindex(stops.bridge)];
    RegionalJourney {
        route: SurveyRoute {
            start: points[0],
            end: points[points.len() - 1],
            points,
            label: format!("Municipal journey {from} to {to}"),
            settlement: from,
            edge: gateway,
            bridge: Some(bridge),
        },
        waypoints,
        settlements,
    }
}

fn advance(point: Point, [dx, dy]: [i32; 2], steps: i32) -> Point {
    Point::new(point.x + dx * steps, point.y + dy * steps)
}

fn drivable(world: &RegionalWorld, point: Point) -> bool {
    let tile = world.tile(point);
    matches!(tile.terrain, Terrain::Road | Terrain::Bridge) && tile.walkable()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regional_journeys_follow_streamed_roads_into_a_real_industrial_apron() {
        for seed in [42, 731, 20_261_117] {
            let world = RegionalWorld::new(seed).unwrap();
            let journey = plan(&world).expect("a connected municipal journey");
            let route = &journey.route;
            let point_at = |kind| {
                let index = journey
                    .waypoints
                    .iter()
                    .find(|stop| stop.kind == kind)
                    .unwrap()
                    .index;
                (index, route.points[index])
            };
            let [from, to] = journey.settlements.map(|id| {
                world
                    .atlas()
                    .settlements()
                    .iter()
                    .find(|place| place.id == id)
                    .unwrap()
                    .center
            });
            assert_eq!((route.start, route.end), (from, to));
            assert_eq!(
                journey.waypoints.first().unwrap().kind,
                JourneyStop::Departure
            );
            assert_eq!(journey.waypoints.last().unwrap().kind, JourneyStop::Arrival);
            assert_eq!(journey.waypoints.len(), 6);
            assert!(
                journey
                    .waypoints
                    .windows(2)
                    .all(|pair| pair[0].index < pair[1].index)
            );
            assert!(
                route
                    .points
                    .windows(2)
                    .all(|pair| distance(pair[0], pair[1]) == 1)
            );
            assert!(route.points.iter().all(|&point| drivable(&world, point)));
            assert!((4_000..=24_000).contains(&(route.points.len() - 1)));
            let (gateway_index, gateway) = point_at(JourneyStop::Gateway);
            let (apron_index, apron) = point_at(JourneyStop::Apron);
            let (_, fields) = point_at(JourneyStop::Fields);
            let (_, bridge) = point_at(JourneyStop::Bridge);
            let site = world.industrial_site_at(apron).unwrap();
            assert_eq!(site.apron, apron);
            assert_eq!(route.edge, gateway);
            assert!(world.stitched.as_ref().unwrap().covers(gateway));
            assert_eq!(route.bridge, Some(bridge));
            assert_eq!(world.tile(bridge).terrain, Terrain::Bridge);
            assert!(world.atlas().sample(bridge).unwrap().water);
            assert!(has_field_view(&world, fields));
            assert!(route.points[gateway_index..apron_index].contains(&site.access));
            let return_index = apron_index + (apron_index - gateway_index);
            assert!(
                route.points[gateway_index..apron_index]
                    .iter()
                    .copied()
                    .eq(route.points[apron_index + 1..=return_index]
                        .iter()
                        .rev()
                        .copied())
            );
            eprintln!(
                "seed {seed}, {:?}, {}m, stops {:?}",
                journey.settlements,
                route.points.len() - 1,
                journey.waypoints,
            );
        }
    }
}
