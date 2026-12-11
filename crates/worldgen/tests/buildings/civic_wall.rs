use worldgen::{
    Point, PropRole, RoomKind,
    furnishing::civic_wall::fit,
    regional::{NEIGHBORHOOD_UPPER_REGION_GENERATOR_VERSION as VERSION, RegionalWorld},
    storeys::{FloorCell, FloorCellKind as Cell, FloorEdge, FloorEdgeKind, FloorPlan},
};

#[test]
fn rotated_hall_wall_bays_follow_the_signed_rooms() {
    for (seed, entrance) in [
        (42, Point::new(-18088, -296639)),
        (20261117, Point::new(102708, 292802)),
    ] {
        let world = RegionalWorld::with_version(seed, VERSION).unwrap();
        let building = world
            .buildings_in_chunk(entrance.chunk())
            .into_iter()
            .find(|plan| plan.id == entrance)
            .unwrap();
        let floor = building
            .resolved_storeys
            .as_ref()
            .unwrap()
            .floor(1)
            .unwrap();
        let mut reversed_props = floor.clone();
        reversed_props.props.reverse();
        for room in [RoomKind::Meeting, RoomKind::Reading] {
            let table = floor
                .props
                .iter()
                .find(|slot| {
                    slot.role == PropRole::Table && floor.cell(slot.point) == Some(Cell::Room(room))
                })
                .unwrap();
            let bay = fit(floor, room, table.point).unwrap();
            assert_eq!(fit(&reversed_props, room, table.point), Some(bay));
            let dx = bay.wall_cell.x - bay.room_cell.x;
            let dy = bay.wall_cell.y - bay.room_cell.y;
            let parallel = (dy.abs(), dx.abs());
            assert_eq!(dx.abs() + dy.abs(), 1);
            let region = floor.room_region(table.point, |_| true);
            for point in [bay.room_cell, bay.end_room_cell] {
                assert!(region.contains(&point));
                assert!(floor.props.iter().all(|slot| slot.point != point));
                let wall = Point::new(point.x + dx, point.y + dy);
                if floor.cell(wall) == Some(Cell::Wall) {
                    assert!(floor.edge_between(point, wall).is_none());
                    let opposite = Point::new(wall.x + dx, wall.y + dy);
                    assert!(matches!(floor.cell(opposite), Some(Cell::Room(role)) if role != room));
                } else {
                    assert_eq!(
                        floor.edge_between(point, wall).unwrap().kind,
                        FloorEdgeKind::Wall
                    );
                }
            }
            let length = i32::from(bay.span_cells - 1);
            assert_eq!(
                bay.end_room_cell,
                Point::new(
                    bay.room_cell.x + parallel.0 * length,
                    bay.room_cell.y + parallel.1 * length
                )
            );
            assert_eq!(
                bay.span_cells, 2,
                "both rotated rooms admit a broad bay: {room:?} {bay:?}"
            );
        }
    }
}

#[test]
fn perimeter_only_branch_library_leaves_its_wall_unmounted() {
    let id = Point::new(115703, 289030);
    let world = RegionalWorld::with_version(42, VERSION).unwrap();
    let site = world
        .civic_sites()
        .iter()
        .find(|site| site.id == id)
        .unwrap();
    let plan = site.plan();
    let upper = plan.resolved_storeys.unwrap();
    let floor = upper.floor(1).unwrap();
    let focus = floor
        .props
        .iter()
        .find(|slot| slot.role == PropRole::Table)
        .unwrap();
    assert_eq!(floor.cell(focus.point), Some(Cell::Room(RoomKind::Reading)));
    assert!(fit(floor, RoomKind::Reading, focus.point).is_none());
}

#[test]
fn bays_exclude_windows_doors_and_one_cell_passages() {
    let room = RoomKind::Reading;
    let plan = |rows, columns| FloorPlan {
        level: 1,
        cells: (0..=columns)
            .flat_map(|x| {
                (0..rows).map(move |y| FloorCell {
                    point: Point::new(x, y),
                    kind: Cell::Room(if x == columns {
                        RoomKind::Circulation
                    } else {
                        room
                    }),
                })
            })
            .collect(),
        edges: (0..rows)
            .map(|y| FloorEdge {
                a: Point::new(columns - 1, y),
                b: Point::new(columns, y),
                kind: FloorEdgeKind::Wall,
            })
            .collect(),
        props: Vec::new(),
    };
    let mut floor = plan(4, 3);
    floor.edges[1].kind = FloorEdgeKind::Window;
    floor.edges[2].kind = FloorEdgeKind::Door {
        anchor: floor.edges[2].a,
    };
    let focal = Point::new(0, 1);
    let bay = fit(&floor, room, focal).unwrap();
    assert_eq!(bay.room_cell, Point::new(2, 0));
    assert_eq!(bay.span_cells, 1);
    floor.edges[0].kind = FloorEdgeKind::Window;
    floor.edges[3].kind = FloorEdgeKind::Window;
    assert!(fit(&floor, room, focal).is_none());
    assert!(fit(&plan(8, 1), room, focal).is_none());
    assert!(fit(&plan(1, 8), room, Point::new(6, 0)).is_none());
}
