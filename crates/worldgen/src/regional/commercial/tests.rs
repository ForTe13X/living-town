use super::super::{
    COMMERCIAL_BLOCK_REGION_GENERATOR_VERSION, SIDE_STREET_REGION_GENERATOR_VERSION,
};
use super::*;
use crate::{Feature, RoomKind, storeys::FloorCellKind};
use std::collections::{BTreeSet, VecDeque};

#[test]
fn court_search_resolves_equal_distances_before_opening_farther_blocks() {
    use std::cell::Cell;
    let visits = Cell::new(0);
    let home = Point::new(-20, -20);
    let east = Point::new(0, -20);
    let west = Point::new(-40, -20);
    let far = Point::new(57, -20);
    let blocks = [(-5, east, 34), (-54, west, 34), (52, far, 65)].map(|(x, door, reach)| {
        let min = Point::new(x, -24);
        let rect = Rect {
            min,
            max: Point::new(x + 10, -16),
        };
        let block = Block { key: min, rect };
        let count = &visits;
        (
            block,
            LazyCell::new(move || {
                count.set(count.get() + 1);
                vec![(door, reach, min)]
            }),
        )
    });
    // East's block is nearer. West's door is on the padded boundary,
    // ties east exactly and wins by address. If its route is blocked
    // we still need the runner-up, then the far shop's own reach test.
    let mut search = by_distance(home, &blocks);
    assert_eq!(search.next(), Some((west, blocks[1].0.rect.min)));
    assert_eq!(visits.get(), 2);
    assert_eq!(search.next(), Some((east, blocks[0].0.rect.min)));
    assert_eq!(visits.get(), 2);
    assert_eq!(search.next(), None);
    assert_eq!(visits.get(), 3);
}

fn axis(a: Point, b: Point) -> impl Iterator<Item = Point> {
    assert!(a.x == b.x || a.y == b.y);
    (0..=a.x.abs_diff(b.x) + a.y.abs_diff(b.y)).map(move |i| {
        Point::new(
            a.x + (b.x - a.x).signum() * i as i32,
            a.y + (b.y - a.y).signum() * i as i32,
        )
    })
}

#[test]
fn commercial_block_has_two_working_entrances_rooms_and_courts() {
    let seed = 97147;
    let world =
        RegionalWorld::with_version(seed, COMMERCIAL_BLOCK_REGION_GENERATOR_VERSION).unwrap();
    let prior = RegionalWorld::with_version(seed, SIDE_STREET_REGION_GENERATOR_VERSION).unwrap();
    for (door, purpose, rooms) in [
        (
            Point::new(68229, -284215),
            CommercialUse::ReceivingDepot,
            [RoomKind::Service, RoomKind::Storage],
        ),
        (
            Point::new(68251, -284215),
            CommercialUse::ServiceOffice,
            [RoomKind::Reception, RoomKind::Staff],
        ),
    ] {
        let detail = world.commercial_service_at(door).unwrap();
        assert_eq!(detail.purpose, purpose);
        assert!(prior.commercial_service_at(door).is_none());
        let lot = world
            .buildings_in_chunk(door.chunk())
            .into_iter()
            .find(|b| b.id == door)
            .unwrap();
        let old = prior
            .buildings_in_chunk(door.chunk())
            .into_iter()
            .find(|b| b.id == door)
            .unwrap();
        assert_eq!(old.kind, BuildingKind::House);
        assert!(lot.tiles.len() < old.tiles.len());
        assert!(lot.dwellings.is_empty());
        assert_eq!(lot.storeys, 1);
        assert_eq!(world.tile(detail.shop).feature, Some(Feature::Door));
        assert!(world.building_id_at(detail.shop).is_some());
        let route = detail.road_route;
        for pair in route.windows(2) {
            for p in axis(pair[0], pair[1]) {
                assert_eq!(world.tile(p).terrain, Terrain::Road);
                assert!(world.tile(p).walkable());
            }
        }
        for (entrance, street) in [(door, route[0]), (detail.shop, route[3])] {
            for p in axis(entrance, street).skip(1) {
                assert!(
                    world.tile(p).walkable() && !world.ground_detail_blocks_at(p),
                    "{p:?}"
                );
            }
        }
        let center_x = (detail.court_min.x + detail.court_max.x - 1) / 2;
        let outside = Point::new(door.x, door.y + (route[0].y - door.y).signum());
        let court_front = Point::new(center_x, outside.y);
        for p in axis(outside, court_front).chain(axis(court_front, Point::new(center_x, door.y))) {
            assert_eq!(world.tile(p).terrain, Terrain::Pavement);
            assert!(world.tile(p).walkable() && !world.ground_detail_blocks_at(p));
            assert_eq!(world.chunk(p.chunk()).tile(p), Some(world.tile(p)));
        }
        for y in detail.court_min.y..detail.court_max.y {
            let p = Point::new(center_x, y);
            assert_eq!(prior.building_id_at(p), Some(door));
            assert_eq!(world.building_id_at(p), None);
            assert_eq!(world.tile(p).terrain, Terrain::Pavement);
            assert!(world.tile(p).walkable());
        }
        assert_eq!(world.tile(door).feature, Some(Feature::Door));
        let floor = lot.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
        let mut seen = BTreeSet::from([door]);
        let mut frontier = VecDeque::from([door]);
        while let Some(p) = frontier.pop_front() {
            for (dx, dy) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
                let next = Point::new(p.x + dx, p.y + dy);
                if floor.cell(next).is_some_and(FloorCellKind::walkable)
                    && !lot.props.iter().any(|s| s.point == next)
                    && seen.insert(next)
                {
                    frontier.push_back(next);
                }
            }
        }
        assert!(seen.contains(&lot.supply));
        for room in rooms {
            assert!(
                seen.iter()
                    .any(|&p| floor.cell(p) == Some(FloorCellKind::Room(room)))
            );
            assert!(
                lot.props
                    .iter()
                    .any(|s| floor.cell(s.point) == Some(FloorCellKind::Room(room)))
            );
        }
        for seat in &lot.props {
            assert!(world.ground_detail_blocks_at(seat.point));
        }
    }
    let corner = world
        .commercial_service_at(Point::new(68998, -285037))
        .unwrap();
    assert_eq!(corner.shop, Point::new(69040, -285126));
    assert_ne!(corner.road_route[0].y, corner.road_route[3].y);
    assert_eq!(corner.road_route[1].x, corner.road_route[2].x);
    for turns in corner.road_route.windows(2) {
        for p in axis(turns[0], turns[1]) {
            assert_eq!(world.tile(p).terrain, Terrain::Road);
            assert!(world.tile(p).walkable());
        }
    }
}

#[test]
fn office_staff_door_preserves_public_streets_and_opens_opposite_courts() {
    use super::super::{
        KITCHEN_WALL_RUN_REGION_GENERATOR_VERSION as ARCHIVE,
        OFFICE_STAFF_ACCESS_REGION_GENERATOR_VERSION as STAFF,
    };

    let witnesses = [
        (
            20261117,
            Point::new(118799, 87789),
            Point::new(118838, 87785),
            Point::new(118838, 87786),
            50,
            Point::new(118841, 87773),
            Point::new(118840, 87773),
            Point::new(118839, 87772),
            vec![Point::new(118842, 87773)],
        ),
        (
            99173,
            Point::new(55155, -293168),
            Point::new(55196, -293167),
            Point::new(55196, -293168),
            41,
            Point::new(55193, -293158),
            Point::new(55194, -293158),
            Point::new(55195, -293159),
            vec![
                Point::new(55192, -293158),
                Point::new(55191, -293158),
                Point::new(55190, -293158),
                Point::new(55189, -293158),
            ],
        ),
    ];
    for (seed, curb, public, visitor, visitor_steps, door, inside, working, connector) in witnesses
    {
        let world = RegionalWorld::with_version(seed, STAFF).unwrap();
        let archived = RegionalWorld::with_version(seed, ARCHIVE).unwrap();
        let mut service = world.commercial_service_at(public).unwrap();
        let staff = service.staff_access.take().expect("admitted staff door");
        assert_eq!(
            (staff.door, staff.inside, staff.working),
            (door, inside, working)
        );
        assert_eq!(staff.outside, connector[0]);
        assert_eq!(staff.connector(), &connector);
        assert_eq!(
            archived.commercial_service_at(public),
            Some(service.clone())
        );
        assert_eq!(archived.tile(door).feature, Some(Feature::Wall));
        assert_eq!(world.tile(door).feature, Some(Feature::Door));
        assert_eq!(world.tile(public).feature, Some(Feature::Door));
        assert_eq!(world.chunk(door.chunk()).tile(door), Some(world.tile(door)));
        assert_eq!(world.building_id_at(door), Some(public));

        let installed = world
            .buildings_in_chunk(door.chunk())
            .into_iter()
            .find(|plan| plan.id == public)
            .unwrap();
        let unchanged = archived
            .buildings_in_chunk(door.chunk())
            .into_iter()
            .find(|plan| plan.id == public)
            .unwrap();
        assert_eq!(installed.tiles, unchanged.tiles);
        assert_eq!(installed.props, unchanged.props);
        assert_eq!(installed.door, unchanged.door);
        assert_eq!(installed.supply, unchanged.supply);
        let floor = installed
            .resolved_storeys
            .as_ref()
            .unwrap()
            .floor(0)
            .unwrap();
        assert_eq!(floor.cell(door), Some(FloorCellKind::Door));
        assert_eq!(
            floor.cell(inside),
            Some(FloorCellKind::Room(RoomKind::Staff))
        );
        assert!(!world.ground_detail_blocks_at(door));
        assert!(installed.props.iter().any(|p| {
            let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(p.facing)];
            floor.cell(p.point) == Some(FloorCellKind::Room(RoomKind::Staff))
                && Point::new(p.point.x + dx, p.point.y + dy) == working
        }));
        let staff_room = |p| {
            floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Staff))
                && p != installed.supply
                && !world.ground_detail_blocks_at(p)
        };
        assert_eq!(
            walk_distance(inside, working, |_, to| staff_room(to)),
            Some(2)
        );
        for p in [inside, staff.outside] {
            assert_eq!(p.x.abs_diff(door.x) + p.y.abs_diff(door.y), 1);
            assert!(world.tile(p).elevation.abs_diff(world.tile(door).elevation) <= 1);
        }

        let paving = |w: &RegionalWorld, a, b| {
            let tile = w.tile(b);
            tile.terrain == Terrain::Pavement
                && tile.feature.is_none()
                && !w.ground_detail_blocks_at(b)
                && tile.elevation.abs_diff(w.tile(a).elevation) <= 1
        };
        assert_eq!(
            walk_distance(curb, visitor, |a, b| paving(&archived, a, b)),
            Some(visitor_steps)
        );
        assert_eq!(
            walk_distance(curb, visitor, |a, b| paving(&world, a, b)),
            Some(visitor_steps)
        );
        let existing = *connector.last().unwrap();
        assert_eq!(
            walk_distance(visitor, existing, |a, b| paving(&archived, a, b)),
            Some(17)
        );
        for pair in connector.windows(2) {
            assert_eq!(
                pair[0].x.abs_diff(pair[1].x) + pair[0].y.abs_diff(pair[1].y),
                1
            );
            assert!(paving(&world, pair[0], pair[1]));
        }
        let mut original_paving = 0;
        for y in service.court_min.y..service.court_max.y {
            for x in service.court_min.x..service.court_max.x {
                let p = Point::new(x, y);
                let before = archived.tile(p);
                original_paving += usize::from(before.terrain == Terrain::Pavement);
                let after = world.tile(p);
                if connector.contains(&p) {
                    assert_eq!(after.terrain, Terrain::Pavement);
                    assert!(after.walkable());
                    assert_eq!(world.building_id_at(p), None);
                    assert!(!world.ground_detail_blocks_at(p));
                    assert_eq!(after.elevation, before.elevation);
                    assert_eq!(world.chunk(p.chunk()).tile(p), Some(after));
                } else {
                    assert_eq!(after, before);
                }
            }
        }
        assert_eq!(original_paving, 48);
        if seed == 20261117 {
            // This partner's replacement frontage owns its original
            // threshold and leaves the street approach unobstructed.
            assert!(world.highstreet.has_shop_entrance(service.shop));
            assert_eq!(world.building_id_at(service.shop), Some(service.shop));
            assert_eq!(world.tile(service.shop).feature, Some(Feature::Door));
            for p in axis(service.shop, service.road_route[3]).skip(1) {
                assert!(
                    world.tile(p).walkable() && !world.ground_detail_blocks_at(p),
                    "{p:?}"
                );
            }
            assert_office_without_staff_access(&world, &archived);
        }
    }
}

fn assert_office_without_staff_access(world: &RegionalWorld, archived: &RegionalWorld) {
    let entrance = Point::new(112452, 78445);
    let service = world
        .commercial_service_at(entrance)
        .expect("service office");
    assert_eq!(service.purpose, CommercialUse::ServiceOffice);
    assert_eq!(service.staff_access, None);
    assert_eq!(
        archived.commercial_service_at(entrance),
        Some(service.clone())
    );
    let plan = |w: &RegionalWorld| {
        w.buildings_in_chunk(entrance.chunk())
            .into_iter()
            .find(|plan| plan.id == entrance)
            .unwrap()
    };
    assert_eq!(plan(world), plan(archived));
    assert_eq!(world.tile(entrance).feature, Some(Feature::Door));
    for y in service.court_min.y..service.court_max.y {
        for x in service.court_min.x..service.court_max.x {
            let p = Point::new(x, y);
            assert_eq!(world.tile(p), archived.tile(p));
        }
    }
}

fn walk_distance(start: Point, goal: Point, step: impl Fn(Point, Point) -> bool) -> Option<u32> {
    let mut reached = BTreeSet::from([start]);
    let mut frontier = VecDeque::from([(start, 0)]);
    while let Some((current, distance)) = frontier.pop_front() {
        if current == goal {
            return Some(distance);
        }
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let next = Point::new(current.x + dx, current.y + dy);
            if !reached.contains(&next) && step(current, next) {
                reached.insert(next);
                frontier.push_back((next, distance + 1));
            }
        }
    }
    None
}
