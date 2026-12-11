use worldgen::{
    Point, PropRole, RoomKind,
    furnishing::{InteriorUse, StockSurface, stock_surface},
    regional::{
        NEIGHBORHOOD_HALL_REGION_GENERATOR_VERSION, NEIGHBORHOOD_RECORDS_REGION_GENERATOR_VERSION,
        NeighborhoodHallProgram, RegionalWorld,
    },
    storeys::{FloorCellKind, StoreyPosition},
};

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

#[test]
fn ordinary_hall_records_keep_the_same_address_fittings_and_door() {
    for (seed, entrance, program) in [
        (
            731,
            Point::new(47974, 218758),
            NeighborhoodHallProgram::Local,
        ),
        (
            20261117,
            Point::new(102708, 292802),
            NeighborhoodHallProgram::District,
        ),
    ] {
        let old =
            RegionalWorld::with_version(seed, NEIGHBORHOOD_HALL_REGION_GENERATOR_VERSION).unwrap();
        let current =
            RegionalWorld::with_version(seed, NEIGHBORHOOD_RECORDS_REGION_GENERATOR_VERSION)
                .unwrap();
        let hall = current.neighborhood_hall(entrance).unwrap();
        assert_eq!(hall.program, program);
        assert_eq!(old.neighborhood_hall(entrance), Some(hall));

        let building = |world: &RegionalWorld| {
            world
                .buildings_in_chunk(entrance.chunk())
                .into_iter()
                .find(|plan| plan.id == entrance)
                .unwrap()
        };
        let former = building(&old);
        let plan = building(&current);
        assert_eq!(former.door, plan.door);
        assert_eq!(former.supply, plan.supply);
        assert_eq!(former.tiles, plan.tiles);

        let mut expected = former.resolved_storeys.unwrap().floor(0).unwrap().clone();
        for cell in &mut expected.cells {
            if cell.kind == FloorCellKind::Room(RoomKind::Staff) {
                cell.kind = FloorCellKind::Room(RoomKind::Reading);
            }
        }
        let workstation = expected
            .props
            .iter_mut()
            .find(|slot| slot.point == hall.records_counter)
            .unwrap();
        assert_eq!(workstation.role, PropRole::Counter);
        workstation.role = PropRole::Table;

        let structure = plan.resolved_storeys.unwrap();
        let floor = structure.floor(0).unwrap();
        assert_eq!(*floor, expected);
        let open = structure.reachable_cells(grade(entrance), |_| true);
        let closed = structure.reachable_cells(grade(entrance), |at| at.point != hall.staff_door);
        assert!(closed.contains(&grade(hall.reception_approach)));

        for (anchor, contact, role, surface) in [
            (
                hall.records_counter,
                hall.records_approach,
                PropRole::Table,
                StockSurface::Worktop,
            ),
            (
                hall.records_shelf,
                hall.records_shelf_approach,
                PropRole::Shelf,
                StockSurface::Reserve,
            ),
        ] {
            let slot = floor
                .props
                .iter()
                .find(|slot| slot.point == anchor)
                .unwrap();
            let [dx, dy] = [[0, -1], [1, 0], [0, 1], [-1, 0]][usize::from(slot.facing)];
            assert_eq!(contact, Point::new(anchor.x + dx, anchor.y + dy));
            assert_eq!(slot.role, role);
            assert_eq!(
                floor.cell(anchor),
                Some(FloorCellKind::Room(RoomKind::Reading))
            );
            assert_eq!(
                floor.cell(contact),
                Some(FloorCellKind::Room(RoomKind::Reading))
            );
            assert_eq!(
                InteriorUse::of_fixture(RoomKind::Reading, role),
                InteriorUse::Reading
            );
            assert_eq!(stock_surface(RoomKind::Reading, role), Some(surface));
            assert!(open.contains(&grade(contact)));
            assert!(!closed.contains(&grade(contact)));
        }
    }
}
