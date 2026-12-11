use sandbox_world::{ActionResult, Sandbox, WorldSource};
use worldgen::{
    Feature, Point,
    regional::RESIDENTIAL_SUITE_SUBDIVISION_REGION_GENERATOR_VERSION as VERSION,
    storeys::{FloorCellKind, FloorEdgeKind, StoreyPosition},
};

fn relocate(world: &Sandbox, point: Point, level: i8) -> Sandbox {
    let mut save: serde_json::Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    save["player"] = serde_json::to_value(point).unwrap();
    save["player_level"] = level.into();
    world.restore_json(&save.to_string()).unwrap()
}

fn traverse(seed: u64, host: Point, frontage: Point, level: i8) {
    let start = Sandbox::new_region_at_version(seed, VERSION, frontage).unwrap();
    let WorldSource::Region(region) = start.worldgen() else {
        unreachable!()
    };
    let building = region
        .buildings_in_chunk(host.chunk())
        .into_iter()
        .find(|building| building.id == host)
        .unwrap();
    let fit = building
        .domestic_rooms(level)
        .iter()
        .find_map(|room| room.bedroom.as_ref()?.subdivision.as_ref())
        .unwrap();
    let door = fit.doors[0];
    let at = StoreyPosition {
        point: door.anchor,
        level,
    };

    let mut world = relocate(&start, door.from, level);
    assert_eq!(world.active_building_plan().unwrap().id, host);
    assert_eq!(
        world.interaction_feature_between(door.from, door.to),
        Some(Feature::Door)
    );
    assert!(!world.door_open_at(at));
    assert!(!world.can_step_between(door.from, door.to));
    assert_eq!(world.interact(door.to), ActionResult::DoorOpened);
    assert!(world.door_open_at(at));

    let opened = world.to_json().unwrap();
    let mut world = Sandbox::from_json(&opened).unwrap();
    assert_eq!(world.to_json().unwrap(), opened);
    assert!(world.edge_door_open(door.from, door.to, level));
    let dx = door.to.x - door.from.x;
    let dy = door.to.y - door.from.y;
    assert!(world.step(dx, dy));
    assert_eq!(world.interact(door.from), ActionResult::DoorClosed);
    assert!(!world.can_step_between(door.to, door.from));
    assert_eq!(world.interact(door.from), ActionResult::DoorOpened);
    assert!(world.step(-dx, -dy));

    let floor = building
        .resolved_storeys
        .as_deref()
        .unwrap()
        .floor(level)
        .unwrap();
    let wall = fit
        .partitions
        .iter()
        .find(|edge| {
            edge.kind == FloorEdgeKind::Wall
                && [edge.a, edge.b].into_iter().all(|point| {
                    floor.cell(point).is_some_and(FloorCellKind::walkable)
                        && !floor.props.iter().any(|slot| slot.point == point)
                        && !building.domestic_blocks_at(level, point)
                })
        })
        .unwrap();
    let mut world = relocate(&world, wall.a, level);
    assert!(world.is_walkable(wall.b));
    assert_eq!(
        world.interaction_feature_between(wall.a, wall.b),
        Some(Feature::Wall)
    );
    assert!(!world.can_step_between(wall.a, wall.b));
    assert_eq!(world.interact(wall.b), ActionResult::NoFeature);

    let mut forged: serde_json::Value = serde_json::from_str(&opened).unwrap();
    let unrelated = Point::new(0, 0);
    if level == 0 {
        forged["opened_doors"][0] = serde_json::to_value(unrelated).unwrap();
    } else {
        forged["opened_storey_doors"][0]["point"] = serde_json::to_value(unrelated).unwrap();
    }
    assert!(world.restore_json(&forged.to_string()).is_err());
}

#[test]
fn ground_and_upper_partitions_have_durable_signed_doors() {
    traverse(731, Point::new(87318, 116363), Point::new(87318, 116362), 0);
    traverse(
        20261117,
        Point::new(-41510, -66975),
        Point::new(-41510, -66974),
        1,
    );
}
