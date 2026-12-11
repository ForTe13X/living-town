use std::collections::HashMap;

use worldgen::{
    Point, Terrain,
    regional::{
        AIRPORT_REGION_GENERATOR_VERSION, AirportLinkSurface, AirportSurface, RegionalWorld,
    },
};

#[test]
fn ordinary_airports_fit_two_connected_and_drivable_stops() {
    for seed in [42, 731] {
        let world = RegionalWorld::new(seed).unwrap();
        assert_eq!(
            world.airport_links().count(),
            world.airports().len(),
            "seed {seed}"
        );
        for airport in world.airports() {
            let line = world
                .airport_link(airport.id)
                .expect("fitted airport service");
            assert_eq!(line.municipality, airport.municipality);
            assert!(line.lane.len() > 1_000);
            let [gateway, terminal] = &line.stops;
            assert_eq!(gateway.lane_index, 0);
            assert!(terminal.lane_index > 500);
            assert!(line.lane.len() - terminal.lane_index > 500);
            assert_eq!(terminal.destination, airport.at(0, -1));
            assert!(world.county_connections().iter().any(|connection| {
                connection.settlement == airport.municipality
                    && connection.route().and_then(|road| road.last().copied())
                        == Some(gateway.destination)
            }));
            let shelter = gateway.shelter.expect("public transfer shelter");
            assert_eq!(
                world.airport_link_surface_at(shelter.anchor),
                Some(AirportLinkSurface::Shelter)
            );
            for stop in &line.stops {
                let pose = line.pose(stop.lane_index, 0.);
                assert_eq!(pose.forward, stop.forward.map(|axis| axis as f32));
                let offset = [
                    stop.boarding.x as f32 - pose.position[0],
                    stop.boarding.y as f32 - pose.position[1],
                ];
                let [x, y] = pose.forward;
                assert!((0.95..=1.45).contains(&(x * offset[0] + y * offset[1])));
                assert!((1.55..=2.04).contains(&(x * offset[1] - y * offset[0])));
                assert_eq!(
                    world.airport_link_surface_at(stop.boarding),
                    Some(AirportLinkSurface::Boarding)
                );
                assert_eq!(stop.walk.first(), Some(&stop.boarding));
                assert_eq!(stop.walk.last(), Some(&stop.destination));
                assert!(
                    stop.walk
                        .windows(2)
                        .all(
                            |pair| pair[0].x.abs_diff(pair[1].x) + pair[0].y.abs_diff(pair[1].y)
                                == 1
                        )
                );
                assert!(
                    stop.walk
                        .iter()
                        .all(|&tile| !world.ground_detail_blocks_at(tile))
                );
            }

            let mut drivable = HashMap::new();
            for index in 0..line.lane.len() {
                let current = line.pose(index, 0.);
                let next = line.pose(index + 1, 0.);
                let end = line.pose(index, 1.);
                assert_eq!(end.position, next.position);
                assert!(
                    (0..2).all(|axis| (end.forward[axis] - next.forward[axis]).abs() < 0.00001)
                );
                let [dx, dy] = [
                    next.position[0] - current.position[0],
                    next.position[1] - current.position[1],
                ];
                assert!(
                    (0.1..=1.05).contains(&dx.hypot(dy)),
                    "seed {seed} at {:?}, index {index}",
                    airport.id
                );
                assert!(
                    current.forward[0] * next.forward[0] + current.forward[1] * next.forward[1]
                        > 0.5,
                    "seed {seed} at {:?}, index {index} has a sharp steering jump",
                    airport.id
                );
                for fraction in [0., 0.25, 0.5, 0.75] {
                    let pose = line.pose(index, fraction);
                    let [x, y] = pose.position.map(f64::from);
                    let [fx, fy] = pose.forward.map(f64::from);
                    // Sample just within the body. A tangent edge precisely on a
                    // tile boundary leaves the neighbouring tile unoccupied.
                    for along in [-3.049_999, 0., 3.049_999] {
                        for across in [-1.089_999, 0., 1.089_999] {
                            let point = Point::new(
                                (x + fx * along - fy * across).round() as i32,
                                (y + fy * along + fx * across).round() as i32,
                            );
                            assert!(
                                *drivable.entry(point).or_insert_with(|| {
                                    (matches!(
                                        world.tile(point).terrain,
                                        Terrain::Road | Terrain::Bridge
                                    ) || airport.surface(point) == Some(AirportSurface::Curb))
                                        && !world.ground_detail_blocks_at(point)
                                }),
                                "seed {seed} at {:?}, index {index}, fractional position {fraction}: {point:?}",
                                airport.id
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn legacy_airport_worlds_keep_their_original_transit_layout() {
    let world = RegionalWorld::with_version(42, AIRPORT_REGION_GENERATOR_VERSION).unwrap();
    assert!(!world.airports().is_empty());
    assert_eq!(world.airport_links().count(), 0);
}
