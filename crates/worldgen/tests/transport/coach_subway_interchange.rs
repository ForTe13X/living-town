use worldgen::{
    Point, Terrain,
    regional::{
        AIRPORT_COACH_CIRCUIT_REGION_GENERATOR_VERSION, CoachSubwayAccess, RegionalWorld,
        SubwaySurface,
    },
};

#[test]
fn seed_42_connects_the_actual_coach_door_to_an_operating_rail_pair() {
    let world = RegionalWorld::new(42).unwrap();
    let interchange = world
        .coach_subway_interchanges()
        .next()
        .expect("the coach district fits a rail pair and a full public transfer");
    let coach = world.airport_coach_circuit(interchange.airport).unwrap();
    let bay = world.airport_coach_bay(interchange.bus).unwrap();
    let bus = world.bus_loop(interchange.bus).unwrap();
    let station = world.subway_station(interchange.station).unwrap();
    let rail = world.subway_rail_line(interchange.rail).unwrap();
    let board = rail.stops[interchange.rail_stop];
    let destination = rail.stops[1 - interchange.rail_stop];
    assert_eq!(coach.bus, bus.id);
    assert_eq!(coach.stops[1].boarding, bay.boarding);
    assert_eq!(station.line, bus.id);
    assert_eq!(station.id, board.station);
    assert_eq!(
        station.surface(board.boarding),
        Some(SubwaySurface::Tactile)
    );
    assert_ne!(station.id, destination.station);
    assert_eq!(
        world
            .subway_station(destination.station)
            .unwrap()
            .surface(destination.boarding),
        Some(SubwaySurface::Tactile)
    );
    match &interchange.access {
        CoachSubwayAccess::Walk { route } => {
            assert_walk(&world, route, bay.boarding, station.id);
        }
        CoachSubwayAccess::Bus {
            from_stop,
            to_stop,
            to_boarding,
            from_alighting,
        } => {
            assert_eq!(*from_stop, bay.stop);
            assert_eq!(*to_stop, station.stop);
            assert_ne!(from_stop, to_stop);
            assert_walk(
                &world,
                to_boarding,
                bay.boarding,
                bus.stops[*from_stop].boarding,
            );
            assert_walk(
                &world,
                from_alighting,
                bus.stops[*to_stop].boarding,
                station.id,
            );
        }
    }
    assert_eq!(
        world.coach_subway_interchange(coach.airport),
        Some(interchange)
    );
}

#[test]
fn the_v182_archive_retains_its_standalone_coach_and_rail_services() {
    let archive =
        RegionalWorld::with_version(42, AIRPORT_COACH_CIRCUIT_REGION_GENERATOR_VERSION).unwrap();
    assert!(archive.airport_coach_circuits().next().is_some());
    assert!(archive.subway_rail_lines().next().is_some());
    assert!(archive.coach_subway_interchanges().next().is_none());
}

#[test]
fn seed_731_keeps_its_rail_service_without_an_unfitted_coach_transfer() {
    let world = RegionalWorld::new(731).unwrap();
    assert!(world.airport_coach_bays().next().is_some());
    assert!(world.subway_rail_lines().next().is_some());
    assert!(world.airport_coach_circuits().next().is_none());
    assert!(world.coach_subway_interchanges().next().is_none());
}

fn assert_walk(world: &RegionalWorld, path: &[Point], from: Point, to: Point) {
    assert_eq!(path.first(), Some(&from));
    assert_eq!(path.last(), Some(&to));
    for &point in path {
        let tile = world.tile(point);
        assert!(matches!(tile.terrain, Terrain::Pavement | Terrain::Road));
        assert!(tile.feature.is_none());
        assert!(!world.ground_detail_blocks_at(point));
    }
    assert!(
        path.windows(2)
            .all(|pair| { pair[0].x.abs_diff(pair[1].x) + pair[0].y.abs_diff(pair[1].y) == 1 })
    );
}
