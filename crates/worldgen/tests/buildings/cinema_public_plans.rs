use std::collections::BTreeSet;

use worldgen::{
    Point, PropRole, RoomKind,
    regional::{
        BANK_PUBLIC_HALL_REGION_GENERATOR_VERSION, CINEMA_PUBLIC_PLAN_REGION_GENERATOR_VERSION,
        CivicVenue, RegionalWorld,
        venue::{CinemaPublicZone, auditoriums},
    },
    storeys::{FloorCellKind, FloorPlan},
};

const STEPS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

fn step(point: Point, [dx, dy]: [i32; 2]) -> Point {
    Point::new(point.x + dx, point.y + dy)
}

fn assert_route(floor: &FloorPlan, points: &[Point], treads: &BTreeSet<Point>) {
    assert!(!points.is_empty());
    for &p in points {
        assert!(floor.cell(p).is_some_and(FloorCellKind::walkable));
        assert!(!treads.contains(&p));
        assert!(floor.props.iter().all(|slot| slot.point != p));
    }
    for pair in points.windows(2) {
        assert!(STEPS.into_iter().any(|side| step(pair[0], side) == pair[1]));
        assert!(floor.edge_between(pair[0], pair[1]).is_none());
    }
}

#[test]
fn public_routes_reach_the_real_seats_without_changing_cinema_plans() {
    let mut families = BTreeSet::new();
    let mut headings = BTreeSet::new();
    let mut cross_chunk = false;
    for seed in [42, 97, 13781, 731, 21013] {
        let old =
            RegionalWorld::with_version(seed, BANK_PUBLIC_HALL_REGION_GENERATOR_VERSION).unwrap();
        let current =
            RegionalWorld::with_version(seed, CINEMA_PUBLIC_PLAN_REGION_GENERATOR_VERSION).unwrap();
        assert!(old.public_venues().eq(current.public_venues()));
        assert_eq!(old.twin_cinema_access(), current.twin_cinema_access());
        assert!(
            old.urban_cinema_accesses()
                .eq(current.urban_cinema_accesses())
        );
        let mut admitted = 0;
        for building in current.public_venues() {
            assert!(old.cinema_public(building.id).is_none());
            if building.civic_venue() != Some(CivicVenue::Cinema) {
                assert!(current.cinema_public(building.id).is_none());
                continue;
            }
            let Some(plan) = current.cinema_public(building.id) else {
                assert_eq!(
                    building.storeys, 1,
                    "seed {seed}, building {:?}",
                    building.id
                );
                continue;
            };
            admitted += 1;
            headings.insert(plan.inward);
            families.insert((building.storeys, plan.screens.len()));
            let storeys = building.resolved_storeys.as_ref().unwrap();
            let grade = storeys.floor(0).unwrap();
            let stair: BTreeSet<_> = storeys
                .stairs
                .iter()
                .flat_map(|flight| flight.treads.into_iter().chain([flight.lower.point]))
                .collect();
            let [dx, dy] = plan.inward;
            assert_eq!(plan.zone(building.door), Some(CinemaPublicZone::Entry));
            assert!(plan.contains_foyer(step(building.door, plan.inward)));
            for cell in &grade.cells {
                if plan.contains_foyer(cell.point) {
                    assert_eq!(cell.kind, FloorCellKind::Room(RoomKind::Reading));
                    assert!(!stair.contains(&cell.point));
                }
                let private = |p| {
                    matches!(
                        grade.cell(p),
                        Some(FloorCellKind::Room(
                            RoomKind::Bath | RoomKind::Staff | RoomKind::Kitchen
                        ))
                    )
                };
                if private(cell.point) {
                    assert!(plan.zone(cell.point).is_none());
                }
                if cell.kind == FloorCellKind::Door
                    && STEPS
                        .into_iter()
                        .any(|side| private(step(cell.point, side)))
                {
                    assert!(plan.zone(cell.point).is_none());
                    for public in STEPS.map(|side| step(cell.point, side)) {
                        assert!(!plan.contains_foyer(public) || plan.zone(public).is_none());
                    }
                }
            }
            let concession = plan.concession.as_ref().unwrap();
            assert_eq!(concession.fixture.role, PropRole::Table);
            assert!(grade.props.contains(&concession.fixture));
            assert!(plan.contains_foyer(concession.fixture.point));
            assert!(
                STEPS
                    .into_iter()
                    .any(|side| step(concession.fixture.point, side) == concession.stand)
            );
            assert_eq!(concession.route.first(), Some(&building.door));
            assert_eq!(concession.route.last(), Some(&concession.stand));
            assert_eq!(
                plan.zone(concession.stand),
                Some(CinemaPublicZone::Concession)
            );
            assert_route(grade, &concession.route, &stair);

            let projected = auditoriums(building);
            if let Some(projected) = &projected {
                assert_eq!(projected.len(), plan.screens.len());
            }
            for (index, screen) in plan.screens.iter().enumerate() {
                assert_eq!(screen.number as usize, index + 1);
                assert_eq!(screen.foyer_stand, step(screen.door, [-dx, -dy]));
                assert!(plan.contains_foyer(screen.foyer_stand));
                assert_eq!(screen.foyer_route.first(), Some(&building.door));
                assert_eq!(screen.foyer_route.last(), Some(&screen.foyer_stand));
                assert_eq!(screen.aisle_route.first(), Some(&screen.door));
                assert_eq!(
                    screen.aisle_route.get(1),
                    Some(&step(screen.door, plan.inward))
                );
                assert_eq!(plan.zone(screen.door), Some(CinemaPublicZone::Landing));
                assert_eq!(grade.cell(screen.door), Some(FloorCellKind::Door));
                assert_route(grade, &screen.foyer_route, &stair);
                assert_route(grade, &screen.aisle_route, &stair);
                assert!(
                    screen.foyer_route[1..]
                        .iter()
                        .all(|&p| plan.contains_foyer(p))
                );
                assert!(
                    screen.aisle_route[1..].iter().all(|&p| {
                        grade.cell(p) == Some(FloorCellKind::Room(RoomKind::Meeting))
                    })
                );
                for &point in screen.foyer_route.iter().chain(&screen.aisle_route) {
                    assert_eq!(old.tile(point), current.tile(point));
                }
                assert!(
                    screen.rows[0]
                        .landings
                        .contains(screen.aisle_route.last().unwrap())
                );
                let wall = screen.program_wall.unwrap();
                assert_eq!(grade.cell(wall.wall), Some(FloorCellKind::Wall));
                assert_eq!(wall.facing, [-dx, -dy]);
                assert!(plan.contains_foyer(step(wall.wall, wall.facing)));
                let hall = projected.as_ref().map(|halls| &halls[index]);
                if let Some(hall) = hall {
                    assert_eq!(screen.door, hall.door);
                    assert_eq!(screen.screen, hall.screen.point);
                    assert_eq!(
                        screen.rows.len(),
                        if plan.screens.len() == 2 { 10 } else { 4 }
                    );
                }
                for (row_i, row) in screen.rows.iter().enumerate() {
                    assert_eq!(usize::from(row.number), row_i + 1);
                    assert_route(grade, &row.landings[..1], &stair);
                    for &landing in &row.landings {
                        assert_eq!(plan.zone(landing), Some(CinemaPublicZone::RowAccess));
                        if let Some(hall) = hall {
                            assert!(hall.seats.iter().any(|&seat| {
                                hall.row_access(seat)
                                    .is_some_and(|route| route.first() == Some(&landing))
                            }));
                        }
                    }
                }
                cross_chunk |= screen
                    .aisle_route
                    .iter()
                    .any(|p| p.chunk() != building.door.chunk());
                eprintln!(
                    "seed={seed} building={:?} inward={:?} floor={} screen={} door={:?} foyer={:?} wall={:?} concession={:?}/{:?} rows={} landings={} path={}/{}",
                    building.id,
                    plan.inward,
                    building.storeys,
                    screen.number,
                    screen.door,
                    screen.foyer_stand,
                    wall.wall,
                    concession.fixture.point,
                    concession.stand,
                    screen.rows.len(),
                    screen
                        .rows
                        .iter()
                        .map(|row| row.landings.len())
                        .sum::<usize>(),
                    screen.foyer_route.len(),
                    screen.aisle_route.len()
                );
            }
        }
        assert!(admitted > 0, "seed {seed}");
    }
    assert_eq!(families, BTreeSet::from([(1, 1), (2, 1), (2, 2)]));
    assert!(headings.len() >= 3);
    assert!(cross_chunk);
}
