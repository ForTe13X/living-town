use std::collections::{BTreeMap, VecDeque};

use sandbox_world::{ActionResult, Sandbox};
use worldgen::{
    Feature, Point, RoomKind,
    regional::{ESTATE_REGION_GENERATOR_VERSION, EstateTile, RegionalWorld},
    storeys::{FloorCellKind, StoreyPosition},
};

#[test]
fn enter_a_warehouse_from_the_junction_and_reload_its_mezzanine() {
    let region = RegionalWorld::with_version(731, ESTATE_REGION_GENERATOR_VERSION).unwrap();
    let (estate, warehouse) = region
        .employment_estates()
        .iter()
        .find_map(|&estate| {
            let warehouse = estate.buildings[0];
            warehouse.has_mezzanine().then_some((estate, warehouse))
        })
        .unwrap();
    let mut world = Sandbox::from_region_at(region, estate.junction).unwrap();
    for point in estate.road_approach().into_iter().skip(1) {
        assert!(world.drive_step(point));
    }
    assert_eq!(world.player(), estate.access);
    let [dx, dy] = estate.forward;
    let outside = Point::new(warehouse.id.x - dx, warehouse.id.y - dy);
    let gate = warehouse.id;
    follow(&mut world, outside, |point| {
        matches!(
            estate.tile(point),
            Some(EstateTile::Drive | EstateTile::Yard | EstateTile::Walk)
        )
    });
    assert!(!world.is_walkable(gate));
    assert_eq!(world.interact(gate), ActionResult::DoorOpened);
    step(&mut world, gate);
    assert_eq!(world.active_building_plan().unwrap().id, gate);

    let plan = warehouse.plan().resolved_storeys.unwrap();
    let stairs = plan.stairs[0];
    let grade = plan.floor(0).unwrap();
    assert!(
        grade
            .props
            .iter()
            .all(|prop| !world.is_walkable(prop.point))
    );
    follow(&mut world, stairs.lower.point, |point| {
        grade.cell(point).is_some_and(FloorCellKind::walkable)
            && grade.props.iter().all(|prop| prop.point != point)
    });
    assert!(world.use_stairs(true));
    assert_eq!(
        (world.player(), world.player_level()),
        (stairs.upper.point, 1)
    );
    let upper = plan.floor(1).unwrap();
    let staff = upper
        .cells
        .iter()
        .find(|cell| {
            cell.kind == FloorCellKind::Room(RoomKind::Staff)
                && upper.props.iter().all(|prop| prop.point != cell.point)
        })
        .unwrap()
        .point;
    let upstairs = |point| {
        upper.cell(point).is_some_and(FloorCellKind::walkable)
            && upper.props.iter().all(|prop| prop.point != point)
    };
    follow(&mut world, staff, upstairs);
    let opened = world.open_storey_doors().clone();
    assert_eq!(opened.len(), 1);
    assert!(world.door_open(gate));
    assert!(!world.door_open(warehouse.loading_door.unwrap()));
    assert!(!world.door_open(warehouse.stockroom_door.unwrap()));

    let saved = world.to_json().unwrap();
    let mut restored = Sandbox::from_json(&saved).unwrap();
    assert_eq!(
        restored.generation_version(),
        ESTATE_REGION_GENERATOR_VERSION
    );
    assert_eq!(restored.to_json().unwrap(), saved);
    assert_eq!(restored.active_storeys(), Some(plan.as_ref()));
    assert_eq!((restored.player(), restored.player_level()), (staff, 1));
    assert_eq!(restored.open_storey_doors(), &opened);
    follow(&mut restored, stairs.upper.point, upstairs);
    assert!(restored.use_stairs(false));
    assert_eq!(
        StoreyPosition {
            point: restored.player(),
            level: restored.player_level()
        },
        stairs.lower,
    );
}

fn step(world: &mut Sandbox, at: Point) {
    let current = world.player();
    assert!(
        world.step(at.x - current.x, at.y - current.y),
        "{current:?} -> {at:?}"
    );
}

fn follow(world: &mut Sandbox, destination: Point, passable: impl Fn(Point) -> bool) {
    let first = world.player();
    let mut previous = BTreeMap::from([(first, first)]);
    let mut queue = VecDeque::from([first]);
    while let Some(point) = queue.pop_front() {
        if point == destination {
            break;
        }
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let next = Point::new(point.x + dx, point.y + dy);
            if let std::collections::btree_map::Entry::Vacant(edge) = previous.entry(next)
                && passable(next)
            {
                edge.insert(point);
                queue.push_back(next);
            }
        }
    }
    assert!(previous.contains_key(&destination));
    let mut path = Vec::new();
    let mut point = destination;
    while point != first {
        path.push(point);
        point = previous[&point];
    }
    for target in path.into_iter().rev() {
        if world.interaction_feature(target) == Some(Feature::Door) && !world.is_walkable(target) {
            assert_eq!(world.interact(target), ActionResult::DoorOpened);
        }
        step(world, target);
    }
}
