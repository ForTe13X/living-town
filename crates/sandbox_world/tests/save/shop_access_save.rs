use std::collections::{BTreeMap, VecDeque};

use sandbox_world::{ActionResult, Sandbox};
use worldgen::{
    BuildingKind, ChunkCoord, Point, RoomKind,
    regional::{
        COMPACT_REGION_GENERATOR_VERSION, RegionalWorld, SHOP_ACCESS_REGION_GENERATOR_VERSION,
        ShopAccessKind,
    },
    storeys::{FloorCellKind, FloorPlan, StoreyPosition, plan_building},
};

#[test]
fn save_restores_v19_side_passage_and_v18_front_lobby_at_the_same_shop() {
    let v18 = RegionalWorld::with_version(731, COMPACT_REGION_GENERATOR_VERSION).unwrap();
    let v19 = RegionalWorld::with_version(731, SHOP_ACCESS_REGION_GENERATOR_VERSION).unwrap();
    let center = v19.spawn().chunk();
    let (building, old, side) = (-12..=12)
        .flat_map(|dy| (-12..=12).map(move |dx| ChunkCoord::new(center.x + dx, center.y + dy)))
        .flat_map(|coord| v19.buildings_in_chunk(coord))
        .filter(|plan| plan.kind == BuildingKind::Shop)
        .find_map(|plan| {
            let side = v19.shop_access_at(plan.id)?;
            let old = v18.shop_access_at(plan.id)?;
            (side.kind == ShopAccessKind::SidePassage).then_some((plan, old, side))
        })
        .expect("a side-passage shop with a traversable archived front lobby");
    assert_eq!(old.kind, ShopAccessKind::FrontLobby);
    assert_eq!(old.shop_entrance, side.shop_entrance);

    let mut archived = Sandbox::from_region_at(v18, old.resident_approach[0]).unwrap();
    assert_eq!(
        archived.interact(old.resident_entrance),
        ActionResult::DoorOpened
    );
    step(&mut archived, old.resident_entrance);
    assert!(archived.is_walkable(archived.active_building_plan().unwrap().props[0].point));
    let old_bytes = archived.to_json().unwrap();
    let restored_v18 = Sandbox::from_json(&old_bytes).unwrap();
    assert_eq!(
        restored_v18.generation_version(),
        COMPACT_REGION_GENERATOR_VERSION
    );
    assert_eq!(restored_v18.to_json().unwrap(), old_bytes);
    assert_eq!(restored_v18.shop_access_at(building.id), Some(old));

    let structure = plan_building(&building);
    let grade = structure.floor(0).unwrap();
    let upper = structure.floor(1).unwrap();
    let stairs = structure.stairs[0];
    let mut world = Sandbox::from_region_at(v19, side.resident_approach[0]).unwrap();
    assert!(!world.is_walkable(grade.props[0].point));
    for &p in &side.resident_approach[1..] {
        step(&mut world, p);
    }
    assert!(!world.is_walkable(side.resident_entrance));
    assert_eq!(
        world.interact(side.resident_entrance),
        ActionResult::DoorOpened
    );
    step(&mut world, side.resident_entrance);
    assert_eq!(world.active_building_plan().unwrap().id, building.id);
    assert!(!world.is_walkable(grade.props[0].point));
    walk_to(&mut world, grade, stairs.lower.point);
    assert!(world.use_stairs(true));
    assert_eq!(world.player_level(), 1);
    assert_eq!(world.player(), stairs.upper.point);
    assert_eq!(
        world.interact(side.dwelling_door.point),
        ActionResult::DoorOpened
    );
    step(&mut world, side.dwelling_door.point);
    let kitchen = upper
        .cells
        .iter()
        .filter(|cell| {
            cell.kind == FloorCellKind::Door
                && adjacent(cell.point)
                    .into_iter()
                    .any(|p| upper.cell(p) == Some(FloorCellKind::Room(RoomKind::Kitchen)))
        })
        .map(|cell| cell.point)
        .next()
        .unwrap();
    let lobby = adjacent(kitchen)
        .into_iter()
        .find(|&p| upper.cell(p) == Some(FloorCellKind::Room(RoomKind::Circulation)))
        .unwrap();
    walk_to(&mut world, upper, lobby);
    assert_eq!(world.interact(kitchen), ActionResult::DoorOpened);
    step(&mut world, kitchen);
    let room = adjacent(kitchen)
        .into_iter()
        .find(|&p| {
            upper.cell(p) == Some(FloorCellKind::Room(RoomKind::Kitchen)) && world.is_walkable(p)
        })
        .unwrap();
    step(&mut world, room);
    let bytes = world.to_json().unwrap();
    let mut restored = Sandbox::from_json(&bytes).unwrap();
    assert_eq!(restored.to_json().unwrap(), bytes);
    assert_eq!(
        restored.generation_version(),
        SHOP_ACCESS_REGION_GENERATOR_VERSION
    );
    assert_eq!(restored.shop_access_at(building.id), Some(side.clone()));
    assert_eq!(restored.player_level(), 1);
    assert_eq!(restored.player(), room);
    assert!(restored.door_open(side.resident_entrance));
    assert!(restored.door_open_at(side.dwelling_door));
    assert!(restored.door_open_at(StoreyPosition {
        point: kitchen,
        level: 1
    }));
    assert!(!restored.door_open(side.shop_entrance));
    assert!(!restored.door_open(side.stockroom_door));
    walk_to(&mut restored, upper, stairs.upper.point);
    assert!(restored.use_stairs(false));
    walk_to(&mut restored, grade, side.resident_entrance);
    step(&mut restored, *side.resident_approach.last().unwrap());
    assert!(restored.active_interior().is_none());
}

fn adjacent(point: Point) -> [Point; 4] {
    [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(dx, dy)| Point::new(point.x + dx, point.y + dy))
}

fn step(world: &mut Sandbox, at: Point) {
    let start = world.player();
    assert!(
        world.step(at.x - start.x, at.y - start.y),
        "from {start:?} to {at:?}"
    );
}

fn walk_to(world: &mut Sandbox, floor: &FloorPlan, dest: Point) {
    let first = world.player();
    let mut reached = BTreeMap::from([(first, first)]);
    let mut queue = VecDeque::from([first]);
    while let Some(at) = queue.pop_front() {
        if at == dest {
            break;
        }
        for next in adjacent(at) {
            if floor.cell(next).is_some()
                && world.is_walkable(next)
                && let std::collections::btree_map::Entry::Vacant(edge) = reached.entry(next)
            {
                edge.insert(at);
                queue.push_back(next);
            }
        }
    }
    let mut path = Vec::new();
    let mut point = dest;
    assert!(
        reached.contains_key(&dest),
        "no in-building route from {first:?} to {dest:?}"
    );
    while point != first {
        path.push(point);
        point = reached[&point];
    }
    for point in path.into_iter().rev() {
        step(world, point);
    }
}
