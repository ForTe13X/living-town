use sandbox_world::{ActionResult, Sandbox, inhabitants::Activity, stock::ItemKind};
use worldgen::{
    Point, PropRole, RoomKind,
    regional::{NEIGHBORHOOD_RECORDS_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::StoreyPosition,
};

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn stationery_units(world: &Sandbox) -> usize {
    let stationery = |item| matches!(item, ItemKind::Notebook | ItemKind::Pencil);
    world
        .stock_on_floor(0)
        .into_iter()
        .flat_map(|bin| bin.stacks)
        .chain(world.inventory().iter().copied())
        .filter(|stack| stationery(stack.item))
        .map(|stack| usize::from(stack.quantity))
        .sum::<usize>()
        + world
            .inhabitants()
            .iter()
            .filter(|person| person.carrying.is_some_and(stationery))
            .count()
}

#[test]
fn archivists_use_signed_records_fittings_and_keep_stationery_conserved() {
    for (seed, entrance) in [
        (731, Point::new(47974, 218758)),
        (20261117, Point::new(102708, 292802)),
    ] {
        let region =
            RegionalWorld::with_version(seed, NEIGHBORHOOD_RECORDS_REGION_GENERATOR_VERSION)
                .unwrap();
        let hall = *region.neighborhood_hall(entrance).unwrap();
        let mut world = Sandbox::from_region_at(region, hall.approach).unwrap();
        assert!(matches!(world.interact(entrance), ActionResult::DoorOpened));
        assert!(world.step(hall.forward[0], hall.forward[1]));
        assert!(world.step(hall.forward[0], hall.forward[1]));
        let initial = world.stock_on_floor(0);
        for (at, role, books) in [
            (grade(hall.records_counter), PropRole::Table, 3),
            (grade(hall.records_shelf), PropRole::Shelf, 4),
        ] {
            let bin = initial.iter().find(|bin| bin.at == at).unwrap();
            assert_eq!(bin.room, RoomKind::Reading);
            assert_eq!(bin.role, role);
            assert!(
                bin.stacks.iter().any(|stack| {
                    stack.item == ItemKind::ReferenceBook && stack.quantity == books
                })
            );
        }
        let initial_units = stationery_units(&world);
        let mut worked = false;
        for _ in 0..48 {
            world.advance_inhabitants();
            let residents = world.inhabitants();
            assert!(residents.iter().all(|person| person.occupation != "Cook"));
            worked |= residents.iter().any(|person| {
                person.occupation == "Archivist"
                    && person.activity == Activity::Working
                    && [
                        grade(hall.records_approach),
                        grade(hall.records_shelf_approach),
                    ]
                    .contains(&person.at)
            });
        }
        assert!(worked);
        assert_eq!(stationery_units(&world), initial_units);
        let checkpoint = world.to_json().unwrap();
        let restored = world.restore_json(&checkpoint).unwrap();
        assert_eq!(restored.to_json().unwrap(), checkpoint);
        assert_eq!(stationery_units(&restored), initial_units);
    }
}
