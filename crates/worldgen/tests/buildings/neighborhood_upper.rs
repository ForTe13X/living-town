use worldgen::{
    Point, PropRole, RoomKind, Terrain,
    regional::{
        NEIGHBORHOOD_RECORDS_REGION_GENERATOR_VERSION, NEIGHBORHOOD_UPPER_REGION_GENERATOR_VERSION,
        RegionalWorld,
    },
    storeys::{FloorCellKind, FloorEdgeKind, StoreyPosition},
};

fn at(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}

#[test]
fn shallow_district_halls_add_a_public_upper_storey_without_moving_their_desks() {
    for (seed, entrance, lower, upper, shelf) in [
        (
            20261117,
            Point::new(102708, 292802),
            Point::new(102710, 292801),
            Point::new(102714, 292801),
            Point::new(102705, 292797),
        ),
        (
            42,
            Point::new(-18088, -296639),
            Point::new(-18087, -296641),
            Point::new(-18087, -296645),
            Point::new(-18083, -296636),
        ),
    ] {
        let archived =
            RegionalWorld::with_version(seed, NEIGHBORHOOD_RECORDS_REGION_GENERATOR_VERSION)
                .unwrap();
        let current =
            RegionalWorld::with_version(seed, NEIGHBORHOOD_UPPER_REGION_GENERATOR_VERSION).unwrap();
        let hall = current.neighborhood_hall(entrance).unwrap();
        assert_eq!(archived.neighborhood_hall(entrance), Some(hall));

        let building = |world: &RegionalWorld| {
            world
                .buildings_in_chunk(entrance.chunk())
                .into_iter()
                .find(|plan| plan.id == entrance)
                .unwrap()
        };
        let previous = building(&archived);
        let fitted = building(&current);
        assert_eq!(previous.storeys, 1);
        assert_eq!(fitted.storeys, 2);
        assert_eq!(previous.tiles, fitted.tiles);
        assert_eq!(previous.supply, fitted.supply);
        assert_eq!(previous.door, fitted.door);

        let original = previous.resolved_storeys.unwrap();
        let plan = fitted.resolved_storeys.unwrap();
        let grade = plan.floor(0).unwrap();
        let floor = plan.floor(1).unwrap();
        let [flight] = plan.stairs.as_slice() else {
            panic!("expected one stair on each shallow District site");
        };
        assert_eq!(flight.lower, at(lower, 0));
        assert_eq!(flight.upper, at(upper, 1));
        assert_eq!(floor.cells.len(), 96);
        assert_eq!(grade.props, fitted.props);
        let old_grade = original.floor(0).unwrap();
        assert_eq!(original.stairs.len(), 0);
        let removed: Vec<_> = old_grade
            .props
            .iter()
            .filter(|p| !grade.props.contains(p))
            .collect();
        let added: Vec<_> = grade
            .props
            .iter()
            .filter(|p| !old_grade.props.contains(p))
            .collect();
        assert_eq!(removed.len(), 1);
        assert_eq!(added.len(), 1);
        assert_eq!(removed[0].role, PropRole::Chair);
        assert_eq!(
            old_grade.cell(removed[0].point),
            Some(FloorCellKind::Room(RoomKind::Meeting))
        );
        assert_eq!(added[0].role, PropRole::Chair);
        assert_eq!(
            grade.cell(added[0].point),
            Some(FloorCellKind::Room(RoomKind::Meeting))
        );

        for tread in flight.treads {
            assert_eq!(grade.cell(tread), Some(FloorCellKind::Opening));
            assert_eq!(floor.cell(tread), Some(FloorCellKind::Opening));
            assert_eq!(current.building_id_at(tread), Some(entrance));
            let tile = current.tile(tread);
            assert_eq!(tile.terrain, Terrain::Floor);
            assert_eq!(current.chunk(tread.chunk()).tile(tread), Some(tile));
            assert!(current.ground_detail_blocks_at(tread));
        }
        assert_eq!(plan.stair_at(flight.lower, true), Some(flight.upper));
        assert_eq!(plan.stair_at(flight.upper, false), Some(flight.lower));

        let doors: Vec<_> = floor
            .edges
            .iter()
            .filter(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }))
            .collect();
        assert_eq!(doors.len(), 2);
        assert_eq!(
            floor.cell(shelf),
            Some(FloorCellKind::Room(RoomKind::Reading))
        );
        let slot = floor
            .props
            .iter()
            .find(|p| p.point == shelf && p.role == PropRole::Shelf)
            .unwrap();
        let [dx, dy] = [[0, -1], [1, 0], [0, 1], [-1, 0]][usize::from(slot.facing)];
        let contact = at(Point::new(shelf.x + dx, shelf.y + dy), 1);

        let public = plan.reachable_cells(at(entrance, 0), |door| {
            door.level == 1 || door.point != hall.staff_door && door.point != hall.bath_door
        });
        assert!(public.contains(&flight.upper));
        assert!(public.contains(&contact));
        assert!(!public.contains(&at(hall.records_approach, 0)));
        let locked = plan.reachable_cells(at(entrance, 0), |door| {
            door.level == 0
                || !matches!(
                    floor.cell(door.point),
                    Some(FloorCellKind::Room(RoomKind::Reading))
                )
        });
        assert!(locked.contains(&flight.upper));
        assert!(!locked.contains(&contact));
        let lobby = plan.reachable_cells(at(entrance, 0), |door| {
            door.point == entrance && door.level == 0
        });
        assert!(lobby.contains(&at(hall.reception_approach, 0)));
        assert!(!lobby.contains(&flight.lower));
    }
}

#[test]
fn local_halls_keep_their_grade_plan() {
    let seed = 731;
    let entrance = Point::new(47974, 218758);
    let plan = |version| {
        RegionalWorld::with_version(seed, version)
            .unwrap()
            .buildings_in_chunk(entrance.chunk())
            .into_iter()
            .find(|plan| plan.id == entrance)
            .unwrap()
    };
    let archived = plan(NEIGHBORHOOD_RECORDS_REGION_GENERATOR_VERSION);
    let current = plan(NEIGHBORHOOD_UPPER_REGION_GENERATOR_VERSION);
    assert_eq!(current.storeys, 1);
    assert!(archived == current);
}
