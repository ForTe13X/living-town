use std::collections::BTreeSet;

use worldgen::{
    Point, RoomKind,
    regional::{
        AirportHallFixtureKind, AirportHallZone, AirportTerminal, AirportTier, RegionalWorld,
        SUBWAY_TRANSFER_REGION_GENERATOR_VERSION,
    },
    storeys::{FloorCellKind, FloorPlan},
};

const CARDINAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

fn shift(point: Point, [x, z]: [i32; 2]) -> Point {
    Point::new(point.x + x, point.y + z)
}

fn adjacent(a: Point, b: Point) -> bool {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y) == 1
}

fn reachable(
    world: &RegionalWorld,
    floor: &FloorPlan,
    start: Point,
    omit_check_in: bool,
) -> BTreeSet<Point> {
    let mut visited = BTreeSet::from([start]);
    let mut pending = vec![start];
    while let Some(point) = pending.pop() {
        for facing in CARDINAL {
            let next = shift(point, facing);
            if floor.cell(next).is_some_and(FloorCellKind::walkable)
                && !world.ground_detail_blocks_at(next)
                && (!omit_check_in
                    || world.airport_hall_zone_at(next) != Some(AirportHallZone::CheckInQueue))
                && visited.insert(next)
            {
                pending.push(next);
            }
        }
    }
    visited
}

fn verify_hall(world: &RegionalWorld, terminal: &AirportTerminal) {
    let hall = world
        .airport_passenger_hall(terminal.id)
        .expect("a fitted ordinary passenger hall");
    let floor = terminal
        .terminal
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(0)
        .unwrap();
    let reached = reachable(world, floor, terminal.terminal.door, false);
    let board = hall.shuttle_board.expect("the signed info contact");
    assert_eq!(
        board.stand,
        shift(board.point, CARDINAL[usize::from(board.facing)])
    );
    assert!(reached.contains(&board.stand));
    let holds = match terminal.tier {
        AirportTier::Municipal => 1,
        AirportTier::Regional => 2,
    };
    assert_eq!(
        hall.fixtures
            .iter()
            .filter(|fixture| fixture.kind == AirportHallFixtureKind::LoungeSeat)
            .count(),
        holds
    );
    assert_eq!(hall.fixtures.len(), holds + 2);
    let mut occupied = BTreeSet::new();
    for fixture in &hall.fixtures {
        let width = if fixture.kind == AirportHallFixtureKind::Information {
            1
        } else {
            2
        };
        assert_eq!(fixture.footprint.len(), width);
        assert!(fixture.footprint.contains(&fixture.anchor));
        assert!(
            fixture
                .footprint
                .windows(2)
                .all(|pair| adjacent(pair[0], pair[1]))
        );
        for &point in &fixture.footprint {
            assert!(occupied.insert(point));
            assert_eq!(hall.zone(point), Some(AirportHallZone::GroundTransfers));
            assert_eq!(world.airport_hall_zone_at(point), hall.zone(point));
            assert!(world.airport_hall_blocks_at(point));
            assert!(world.ground_detail_blocks_at(point));
            assert_eq!(
                floor.cell(point),
                Some(FloorCellKind::Room(RoomKind::Reception))
            );
            assert!(reached.contains(&shift(point, fixture.facing)));
        }
    }
    for &p in terminal.doors.iter().chain(&[
        terminal.check_in.stand,
        terminal.claim.stand,
        terminal.gate.stand,
        terminal.arrival,
    ]) {
        assert!(reached.contains(&p));
    }
    assert!(hall.check_in_queue.len() >= 3);
    assert_eq!(hall.check_in_queue.last(), Some(&terminal.check_in.stand));
    assert!(
        hall.check_in_queue
            .windows(2)
            .all(|pair| adjacent(pair[0], pair[1]))
    );
    assert!(hall.check_in_queue.iter().all(|&p| reached.contains(&p)
        && hall.zone(p) == Some(AirportHallZone::CheckInQueue)
        && floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Reception))));
    let arrivals = reachable(world, floor, terminal.arrival, true);
    assert!(arrivals.contains(&terminal.claim.stand));
    assert!(arrivals.contains(&terminal.at(terminal.tier.half_width() - 4, 0)));
    let curb = &world
        .airport_link(terminal.id)
        .expect("the retained shuttle line")
        .stops[1];
    assert!(curb.walk.iter().all(|&p| !world.ground_detail_blocks_at(p)));
    assert!(adjacent(curb.destination, terminal.terminal.door));
}

#[test]
fn fitted_passenger_halls_keep_all_terminal_approaches_and_queue_bypass() {
    let mut programs = [false; 2];
    let mut headings = BTreeSet::new();
    for seed in [42, 731] {
        let world = RegionalWorld::new(seed).unwrap();
        assert_eq!(
            world.airport_passenger_halls().count(),
            world.airports().len()
        );
        for terminal in world.airports() {
            headings.insert(terminal.inward);
            programs[usize::from(terminal.tier == AirportTier::Regional)] = true;
            verify_hall(&world, terminal);
        }
    }
    assert_eq!(programs, [true, true]);
    assert!(headings.len() >= 2);
}

#[test]
fn archived_v177_has_its_issued_terminals_and_ground_services() {
    let world = RegionalWorld::with_version(42, SUBWAY_TRANSFER_REGION_GENERATOR_VERSION).unwrap();
    assert_eq!(world.airport_passenger_halls().count(), 0);
    assert!(!world.airports().is_empty());
    assert!(world.airport_links().next().is_some());
    assert!(world.subway_transfer_courts().next().is_some());
}
