use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    BuildingPlan, Point, RoomKind,
    furnishing::{
        activity::{ActivityDetailKind, ActivityKind, ActivityRole, activity_groups},
        upper_home::UpperProgram,
    },
    regional::{
        HIGHSTREET_FACADE_REGION_GENERATOR_VERSION,
        HIGHSTREET_UPPER_STUDY_REGION_GENERATOR_VERSION, HighStreetFacadeOpening,
        HighStreetFacadeSide, HighStreetStudy, RegionalWorld,
    },
    storeys::{FloorCellKind as Cell, FloorPlan},
};

#[test]
fn ordinary_upper_studies_fit_opposing_frontages_and_keep_their_household_route() {
    let mut directions = BTreeSet::new();
    for seed in [42, 731, 99173] {
        let world =
            RegionalWorld::with_version(seed, HIGHSTREET_UPPER_STUDY_REGION_GENERATOR_VERSION)
                .unwrap();
        assert_eq!(
            world.version(),
            HIGHSTREET_UPPER_STUDY_REGION_GENERATOR_VERSION
        );
        let (host, expected) = match seed {
            42 => (Point::new(63109, -212306), true),
            731 => (Point::new(54080, -206321), true),
            _ => (Point::new(118236, 92358), false),
        };
        let site = world.compound_for_building(host).unwrap();
        assert_eq!(world.highstreet_study(site.lobby).is_some(), expected);
        if let Some(study) = world.highstreet_study(site.lobby) {
            assert_study(&world, study, site.forward);
        }

        for case in world
            .highstreet_compounds()
            .filter_map(|c| world.highstreet_study(c.lobby).map(|s| (c, s)))
            .take(6)
        {
            directions.insert(case.0.forward);
            assert_study(&world, case.1, case.0.forward);
        }
    }
    assert_eq!(directions, BTreeSet::from([[0, -1], [0, 1]]));
}

#[test]
fn the_study_only_changes_a_dead_end_and_the_archived_flat_stays_intact() {
    let new =
        RegionalWorld::with_version(42, HIGHSTREET_UPPER_STUDY_REGION_GENERATOR_VERSION).unwrap();
    let old = RegionalWorld::with_version(42, HIGHSTREET_FACADE_REGION_GENERATOR_VERSION).unwrap();
    assert!(new.highstreet_compounds().eq(old.highstreet_compounds()));
    let mut accepted = 0;
    let mut rejected = 0;
    for case in new.highstreet_compounds() {
        assert!(old.highstreet_study(case.lobby).is_none());
        let before = plan(&old, case.lobby);
        let after = plan(&new, case.lobby);
        let Some(study) = new.highstreet_study(case.lobby) else {
            assert_eq!(before, after);
            rejected += 1;
            continue;
        };
        accepted += 1;
        let prior = before.resolved_storeys.as_ref().unwrap();
        let live = after.resolved_storeys.as_ref().unwrap();
        assert_eq!(prior.stairs, live.stairs);
        assert_eq!(prior.floor(0), live.floor(0));
        assert_eq!(prior.floor(1), live.floor(1));
        assert_eq!(before.domestic_rooms(2), after.domestic_rooms(2));
        assert_eq!(before.kitchen_runs(2), after.kitchen_runs(2));
        assert_eq!(before.dwellings[0], after.dwellings[0]);
        assert_eq!(before.dwellings[1].entrance, after.dwellings[1].entrance);
        assert!(
            before.dwellings[1]
                .cells
                .iter()
                .all(|p| after.dwellings[1].cells.binary_search(p).is_ok())
        );
        assert_eq!(
            prior.upper_home[&2],
            live.upper_home[&2][..prior.upper_home[&2].len()]
        );
        let previous = prior.floor(2).unwrap();
        let current = live.floor(2).unwrap();
        assert_eq!(previous.edges, current.edges);
        assert_eq!(previous.props, current.props[..previous.props.len()]);
        let changes: Vec<_> = previous
            .cells
            .iter()
            .zip(&current.cells)
            .filter(|(a, b)| a != b)
            .collect();
        assert_eq!(changes.iter().filter(|(a,b)|a.kind == Cell::Room(RoomKind::Circulation) && b.kind == Cell::Wall).count(),2);
        assert_eq!(
            changes
                .iter()
                .filter(|(a, b)| a.kind == Cell::Wall
                    && b.kind == Cell::Door
                    && b.point == study.door.point)
                .count(),
            1
        );
        assert!(changes.iter().all(|(a, b)| a.point == b.point
            && matches!(
                (a.kind, b.kind),
                (Cell::Wall, Cell::Door)
                    | (
                        Cell::Room(RoomKind::Circulation),
                        Cell::Room(RoomKind::Reading) | Cell::Wall
                    )
            )));
        let old_facade = old.highstreet_facade(case.lobby).unwrap();
        for c in study.windows {
            let outward = [c.outward.0, c.outward.1];
            assert_eq!(
                old_facade.bay(c.wall, outward).unwrap().opening,
                HighStreetFacadeOpening::Blank
            );
        }
    }
    assert!(accepted > 0 && rejected > 0);
}

fn plan(world: &RegionalWorld, id: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|b| b.id == id)
        .unwrap()
}

fn assert_study(world: &RegionalWorld, study: &HighStreetStudy, inward: [i32; 2]) {
    let b = plan(world, study.building);
    let levels = b.resolved_storeys.as_ref().unwrap();
    let floor = levels.floor(2).unwrap();
    let room = levels.upper_home[&2]
        .iter()
        .find(|r| r.program == UpperProgram::ShopStudy)
        .unwrap();
    assert_eq!(room.entrance, study.entrance);
    assert!(matches!(room.cells.len(), 6 | 8 | 10));
    assert_eq!(
        floor.room_region(study.desk.point, |_| true),
        room.cells.iter().copied().collect::<BTreeSet<_>>(),
    );
    assert!(
        room.cells
            .iter()
            .all(|&p| floor.cell(p) == Some(Cell::Room(RoomKind::Reading)))
    );
    assert_eq!(floor.cell(study.door.point), Some(Cell::Door));
    assert_eq!(study.desk.role, ActivityRole::ComputerDesk);
    assert_eq!(study.chair.role, ActivityRole::DeskChair);
    assert_eq!(study.desk.approach, study.chair.approach);
    let work = activity_groups(&b, 2)
        .find(|g| g.anchor == study.desk.point)
        .unwrap();
    assert_eq!(work.kind, ActivityKind::Study);
    assert_eq!(work.operating_seat(&study.desk), Some(&study.chair));
    assert!(
        work.details
            .iter()
            .any(|d| d.kind == ActivityDetailKind::DeskLamp && d.point == study.desk.point)
    );

    let occupied: BTreeSet<_> = floor
        .props
        .iter()
        .map(|s| s.point)
        .chain(
            b.domestic_rooms(2)
                .iter()
                .flat_map(|r| &r.fixtures)
                .flat_map(|s| s.footprint.iter().copied()),
        )
        .collect();
    let reached = walk(floor, room.landing.point, &occupied, &[]);
    let locked = walk(
        floor,
        room.landing.point,
        &occupied,
        &[study.entrance.point],
    );
    let shut = walk(floor, room.landing.point, &occupied, &[study.door.point]);
    assert!(reached.contains(&study.chair.approach));
    assert!(!locked.contains(&study.chair.approach));
    assert!(!shut.contains(&study.chair.approach));
    assert!(room.cells.iter().all(|p| !locked.contains(p)));

    let facade = world.highstreet_facade(study.building).unwrap();
    for c in study.windows {
        let outward = [c.outward.0, c.outward.1];
        assert_eq!(outward, inward.map(|v| -v));
        assert!(reached.contains(&c.inside));
        assert!(floor.props.iter().all(|s| s.point != c.inside));
        assert_eq!(world.tract_compound_owner_on(c.wall.point, 2), Some(b.id));
        let bay = facade.bay(c.wall, outward).unwrap();
        assert_eq!(bay.side, HighStreetFacadeSide::Public);
        assert_eq!(bay.opening, HighStreetFacadeOpening::Curtain(c));
    }
}

fn walk(
    floor: &FloorPlan,
    start: Point,
    occupied: &BTreeSet<Point>,
    sealed: &[Point],
) -> BTreeSet<Point> {
    let mut found = BTreeSet::from([start]);
    let mut pending = VecDeque::from([start]);
    while let Some(p) = pending.pop_front() {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let q = Point::new(p.x + dx, p.y + dy);
            if !occupied.contains(&q)
                && !sealed.contains(&q)
                && floor.cell(q).is_some_and(Cell::walkable)
                && found.insert(q)
            {
                pending.push_back(q);
            }
        }
    }
    found
}
