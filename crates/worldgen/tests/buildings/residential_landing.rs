use worldgen::{
    Point, RoomKind,
    furnishing::upper_home::UpperProgram,
    regional::{RESIDENTIAL_LANDING_REGION_GENERATOR_VERSION as SINCE, RegionalWorld},
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge, StoreyPosition},
};

#[test]
fn ordinary_compact_and_attached_landings_fit_existing_upper_circulation() {
    for (seed, door, attached) in [
        (731, Point::new(8750, 127227), false),
        (42, Point::new(52101, -213107), true),
    ] {
        let world = RegionalWorld::with_version(seed, SINCE).unwrap();
        assert_eq!(world.attached_bay_at(door).is_some(), attached);
        let building = world
            .buildings_in_chunk(door.chunk())
            .into_iter()
            .find(|b| b.id == door)
            .unwrap();
        let storeys = building.resolved_storeys.as_ref().unwrap();
        let floor = storeys.floor(1).unwrap();
        let top = storeys.stairs.iter().find(|f| f.upper.level == 1).unwrap();
        let signed_landing = storeys
            .upper_home
            .get(&1)
            .into_iter()
            .flatten()
            .find(|room| room.program == UpperProgram::StairLanding);
        let display = world.domestic_landing_display(&building, floor).unwrap();
        eprintln!("{seed} {door:?}: {display:?}");
        assert_eq!(
            display,
            world.domestic_landing_display(&building, floor).unwrap()
        );
        assert_eq!(display.school, world.design_school_at(door));
        assert_eq!(signed_landing.is_some(), attached);
        assert!(
            floor.cell(display.inside) == Some(Cell::Room(RoomKind::Circulation))
                || signed_landing.is_some_and(|room| room.cells.contains(&display.inside))
        );
        assert!(
            floor
                .edge_between(display.inside, display.wall)
                .is_some_and(|e| e.kind == Edge::Wall)
                || floor.cell(display.wall) == Some(Cell::Wall)
        );
        assert!(
            storeys
                .reachable_cells(top.upper, |_| true)
                .contains(&StoreyPosition {
                    point: display.inside,
                    level: floor.level,
                })
        );
        assert!(floor.props.iter().all(|prop| prop.point != display.inside));
        assert!(
            top.treads
                .iter()
                .chain([&top.upper.point, &top.lower.point])
                .all(|p| { p.x.abs_diff(display.inside.x) + p.y.abs_diff(display.inside.y) > 1 })
        );
        assert!(
            signed_landing
                .into_iter()
                .flat_map(|r| &r.shelves)
                .all(|s| s.anchor != display.inside && s.approach != display.inside)
        );
        assert!(
            world
                .domestic_landing_display(&building, storeys.floor(0).unwrap())
                .is_none()
        );
    }
}
