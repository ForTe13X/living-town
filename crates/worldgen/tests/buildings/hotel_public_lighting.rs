use std::collections::BTreeSet;

use worldgen::{
    BuildingPlan, Point, PropRole, RoomKind,
    furnishing::lodging::{HotelLight, HotelLightKind, public_lights, public_waiting},
    hall_hotel::{HallHotelProgram, HallHotelSpace},
    hotel::{HotelServiceCorridor, HotelSpace},
    regional::{HOTEL_LIGHTING_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::{FloorCellKind, FloorEdgeKind},
};

fn step(point: Point, facing: u8) -> Point {
    let (x, y) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(facing % 4)];
    Point::new(point.x + x, point.y + y)
}

fn room_and_openings(plan: &BuildingPlan, lights: &[HotelLight]) {
    let storeys = plan.resolved_storeys.as_deref().unwrap();
    let grade = storeys.floor(0).unwrap();
    let mut occupied = BTreeSet::new();
    for &light in lights {
        assert!(light.facing < 4);
        assert!(occupied.insert(light.tile));
        assert!(matches!(
            grade.cell(light.tile),
            Some(FloorCellKind::Room(_))
        ));
        assert!(grade.edges.iter().all(|edge| {
            !matches!(edge.kind, FloorEdgeKind::Door { .. })
                || ![edge.a, edge.b].contains(&light.tile)
        }));
        for flight in storeys
            .stairs
            .iter()
            .filter(|s| s.lower.level == 0 || s.upper.level == 0)
        {
            assert!(!flight.treads.contains(&light.tile));
            assert_ne!(flight.lower.point, light.tile);
            assert_ne!(flight.upper.point, light.tile);
        }
    }
}

fn lobby(plan: &BuildingPlan, counter: impl Fn(Point) -> bool) {
    let lights = public_lights(plan, None);
    assert_eq!(lights, public_lights(&plan.clone(), None));
    room_and_openings(plan, &lights);
    let storeys = plan.resolved_storeys.as_deref().unwrap();
    let grade = storeys.floor(0).unwrap();
    let upper = storeys.floor(1).unwrap();
    let group = public_waiting(plan).unwrap();
    let table = group.coffee_table.unwrap();
    let room = grade.room_region(table.point, |_| true);
    let reception: Vec<_> = lights
        .iter()
        .filter(|l| l.kind == HotelLightKind::Reception)
        .collect();
    let waiting: Vec<_> = lights
        .iter()
        .filter(|l| l.kind == HotelLightKind::Waiting)
        .collect();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].facing, group.facing);
    let rug = group.rug.as_ref().unwrap();
    assert!(
        [table.point]
            .into_iter()
            .chain(rug.cells.iter().copied())
            .any(|p| { waiting[0].tile.x.abs_diff(p.x) + waiting[0].tile.y.abs_diff(p.y) <= 1 })
    );
    assert!((1..=2).contains(&reception.len()));
    assert_eq!(lights.len(), reception.len() + 1);
    for light in &lights {
        assert!(room.contains(&light.tile));
        assert!(upper.cell(light.tile).is_some_and(FloorCellKind::walkable));
    }
    for light in reception {
        assert!(counter(light.tile));
        assert!(grade.props.iter().any(|p| {
            p.point == light.tile && p.role == PropRole::Counter && p.facing == light.facing
        }));
        for facing in [light.facing, light.facing + 2] {
            let contact = step(light.tile, facing);
            assert!(room.contains(&contact) && grade.edge_between(light.tile, contact).is_none());
            assert!(grade.props.iter().all(|p| p.point != contact));
        }
    }
    println!("hotel {:?} public lights {lights:?}", plan.id);

    let mut unsupported = plan.clone();
    let model = unsupported.resolved_storeys.as_deref_mut().unwrap();
    let overhead = model
        .floors
        .iter_mut()
        .find(|floor| floor.level == 1)
        .unwrap();
    for cell in &mut overhead.cells {
        cell.kind = FloorCellKind::Opening;
    }
    assert!(public_lights(&unsupported, None).is_empty());
}

fn service(plan: &BuildingPlan, corridor: &HotelServiceCorridor) {
    let lights = public_lights(plan, Some(corridor));
    let public = public_lights(plan, None);
    assert!(lights.starts_with(&public));
    room_and_openings(plan, &lights);
    let grade = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
    assert_eq!(corridor.rows.len(), 15);
    let staff = &lights[public.len()..];
    assert_eq!(staff.len(), 4);
    for (i, (row, light)) in [1, 5, 9, 13].into_iter().zip(staff).enumerate() {
        assert_eq!(light.kind, HotelLightKind::Service);
        let tile = corridor.rows[row][i % 2];
        let aisle = corridor.rows[row][1 - i % 2];
        assert_eq!(light.tile, tile);
        assert_eq!(step(tile, light.facing + 2), aisle);
        assert_eq!(
            grade.cell(tile),
            Some(FloorCellKind::Room(RoomKind::Circulation))
        );
        assert_eq!(
            grade
                .edge_between(tile, step(tile, light.facing))
                .unwrap()
                .kind,
            FloorEdgeKind::Wall
        );
        assert_ne!(tile, corridor.rear_door);
        assert_ne!(tile, corridor.kitchen_door);
    }
    println!("hotel {:?} staff lights {staff:?}", plan.id);
}

#[test]
fn ordinary_hotels_mount_lights_on_their_signed_floors_and_corridor_walls() {
    // Lighting is a pure query of the final architecture produced by v116.
    for (seed, id) in [
        (42, Point::new(63728, -214184)),
        (731, Point::new(-114442, 292065)),
    ] {
        let world =
            RegionalWorld::with_version(seed, HOTEL_LIGHTING_REGION_GENERATOR_VERSION).unwrap();
        let city = world.hotel_building_at(id).unwrap();
        lobby(city.plan(), |p| {
            city.site.space_at(seed, p, 0) == Some(HotelSpace::Lobby)
        });
        let dining = world.first_hall_hotel(HallHotelProgram::Dining34).unwrap();
        lobby(dining.plan(), |p| {
            dining.site.space_at(seed, p, 0) == Some(HallHotelSpace::Hall)
        });
        let compact = world.first_hall_hotel(HallHotelProgram::Compact32).unwrap();
        assert!(public_lights(compact.plan(), None).is_empty());
        if seed == 42 {
            let staff = world
                .hotel_building_at(Point::new(-86880, -171076))
                .unwrap();
            service(staff.plan(), staff.service_corridor().unwrap());
        }
    }
    let world =
        RegionalWorld::with_version(13781, HOTEL_LIGHTING_REGION_GENERATOR_VERSION).unwrap();
    let rotated = world
        .hotel_building_at(Point::new(-114467, -14883))
        .unwrap();
    service(rotated.plan(), rotated.service_corridor().unwrap());
}
