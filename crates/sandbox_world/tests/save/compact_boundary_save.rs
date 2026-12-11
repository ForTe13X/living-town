use sandbox_world::{ActionResult, Sandbox, SaveError};
use std::collections::{BTreeMap, VecDeque};
use worldgen::{
    Feature, Point, RoomKind,
    regional::{AttachedBay, COMPACT_ATTACHED_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};

fn neighbors(p: Point) -> [Point; 4] {
    [
        Point::new(p.x - 1, p.y),
        Point::new(p.x + 1, p.y),
        Point::new(p.x, p.y - 1),
        Point::new(p.x, p.y + 1),
    ]
}

#[test]
fn a_door_on_a_chunk_boundary_is_one_saved_edit_from_either_side() {
    let region =
        RegionalWorld::with_version(42, COMPACT_ATTACHED_REGION_GENERATOR_VERSION).unwrap();
    let bay = region.attached_bay_at(Point::new(51791, -213295)).unwrap();
    let edge = region
        .compact_edge_between(Point::new(51791, -213298), Point::new(51792, -213298), 0)
        .unwrap();
    assert_ne!(edge.a.chunk(), edge.b.chunk());
    let FloorEdgeKind::Door { anchor } = edge.kind else {
        unreachable!()
    };
    let mut world = Sandbox::from_region_at(region, edge.a).unwrap();
    world.update_stream(25);
    assert!(world.is_walkable(edge.b));
    assert_eq!(
        world.interaction_feature_between(edge.a, edge.b),
        Some(Feature::Door)
    );
    assert_eq!(
        world.interaction_feature_between(edge.b, edge.a),
        Some(Feature::Door)
    );
    assert!(!world.can_step_between(edge.a, edge.b));
    assert_eq!(world.interact(edge.b), ActionResult::DoorOpened);
    assert!(world.edge_door_open(edge.b, edge.a, 0));
    move_to(&mut world, edge.b);
    let json = world.to_json().unwrap();
    let raw: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(raw["opened_doors"], serde_json::json!([anchor]));
    let mut invalid = raw.clone();
    invalid["opened_doors"] = serde_json::json!([anchor, anchor]);
    assert!(
        matches!(Sandbox::from_json(&invalid.to_string()),Err(SaveError::DuplicateEdit(p)) if p==anchor)
    );
    let arbitrary = bay.sidewalk;
    invalid["opened_doors"] = serde_json::json!([arbitrary]);
    assert!(
        matches!(Sandbox::from_json(&invalid.to_string()),Err(SaveError::WrongFeature{point,..}) if point==arbitrary)
    );
    let mut loaded = Sandbox::from_json(&json).unwrap();
    assert_eq!(loaded.to_json().unwrap(), json);
    loaded.update_stream(25);
    assert_eq!(loaded.interact(edge.a), ActionResult::DoorClosed);
    assert!(!loaded.edge_door_open(edge.a, edge.b, 0));
    assert!(!loaded.can_step_between(edge.b, edge.a));
    assert!(loaded.is_walkable(edge.a));
    let address = bay.door;
    eprintln!(
        "chunk-boundary door, address {address:?}, from {:?} to {:?}, anchor {anchor:?}",
        edge.a, edge.b
    );
}

fn move_to(world: &mut Sandbox, destination: Point) {
    let from = world.player();
    assert!(
        world.step(destination.x - from.x, destination.y - from.y),
        "{from:?} -> {destination:?}"
    );
}

fn go_inside(world: &mut Sandbox, bay: AttachedBay) {
    assert_eq!(world.player().y, bay.sidewalk.y);
    let mut at = world.player();
    while at.x != bay.sidewalk.x {
        at.x += (bay.sidewalk.x - at.x).signum();
        move_to(world, at);
    }
    while at.y.abs_diff(bay.door.y) > 1 {
        at.y += (bay.door.y - at.y).signum();
        move_to(world, at);
    }
    assert!(world.is_walkable(bay.door));
    assert!(!world.can_step_between(at, bay.door));
    assert_eq!(world.interaction_feature(bay.door), Some(Feature::Door));
    assert_eq!(world.interact(bay.door), ActionResult::DoorOpened);
    move_to(world, bay.door);
    // The player can stand in the room beside a closed edge.
    assert_eq!(world.interact(at), ActionResult::DoorClosed);
    assert!(!world.can_step_between(bay.door, at));
    assert_eq!(world.interact(at), ActionResult::DoorOpened);
    assert_eq!(world.active_building_plan().unwrap().id, bay.door);
}

fn traverse_floor(world: &mut Sandbox, floor: &FloorPlan, end: Point) {
    let mut previous = BTreeMap::from([(world.player(), world.player())]);
    let mut pending = VecDeque::from([world.player()]);
    while let Some(from) = pending.pop_front() {
        if from == end {
            break;
        }
        for to in neighbors(from) {
            if previous.contains_key(&to) || floor.cell(to).is_none() || !world.is_walkable(to) {
                continue;
            }
            if world.can_step_between(from, to)
                || world.interaction_feature_between(from, to) == Some(Feature::Door)
            {
                previous.insert(to, from);
                pending.push_back(to);
            }
        }
    }
    assert!(
        previous.contains_key(&end),
        "building {:?}, level {}, failed from {:?} to {end:?}, source cell {:?}, dest {:?}, reached {} tiles",
        world.active_building_plan().map(|b| b.id),
        world.player_level(),
        world.player(),
        floor.cell(world.player()),
        floor.cell(end),
        previous.len()
    );
    let mut path = vec![];
    let mut at = end;
    while at != world.player() {
        path.push(at);
        at = *previous
            .get(&at)
            .expect("reachable with physical doors open");
    }
    for to in path.into_iter().rev() {
        if !world.can_step_between(world.player(), to) {
            assert_eq!(world.interact(to), ActionResult::DoorOpened);
        }
        move_to(world, to);
    }
}

#[test]
fn a_kitchen_and_the_neighbor_above_it_restore_to_their_separate_addresses() {
    let region =
        RegionalWorld::with_version(42, COMPACT_ATTACHED_REGION_GENERATOR_VERSION).unwrap();
    let xy = Point::new(52013, -213133);
    let first = region
        .attached_bay_at(region.compact_owner_at(xy, 0).unwrap())
        .unwrap();
    let second = region
        .attached_bay_at(region.compact_owner_at(xy, 1).unwrap())
        .unwrap();
    assert_ne!(first.door, second.door);
    let mut world = Sandbox::from_region_at(region, first.sidewalk).unwrap();
    for bay in [first, second] {
        go_inside(&mut world, bay);
        let plan = world.active_building_plan().unwrap().clone();
        let stack = plan.resolved_storeys.as_ref().unwrap();
        let grade = stack.floor(0).unwrap();
        let upper = stack.floor(1).unwrap();
        let stair = stack.stairs[0];
        if bay == first {
            assert_eq!(grade.cell(xy), Some(FloorCellKind::Room(RoomKind::Kitchen)));
            traverse_floor(&mut world, grade, xy);
            // Both sides of the party wall have their own floors, yet the player cannot pass through.
            let party = grade
                .edges
                .iter()
                .find_map(|edge| {
                    if edge.kind != FloorEdgeKind::Wall {
                        return None;
                    }
                    let (inside, outside) = if grade.cell(edge.a).is_some() {
                        (edge.a, edge.b)
                    } else {
                        (edge.b, edge.a)
                    };
                    (grade.cell(outside).is_none()
                        && world.is_walkable(inside)
                        && world.is_walkable(outside)
                        && world.worldgen().building_id_at(outside) == Some(second.door))
                    .then_some((inside, outside))
                })
                .expect("two occupiable cells separated by a shared wall");
            traverse_floor(&mut world, grade, party.0);
            assert!(!world.step(party.1.x - party.0.x, party.1.y - party.0.y));
            assert_eq!(world.interact(party.1), ActionResult::NoFeature);
            traverse_floor(&mut world, grade, bay.rear_door);
            let out = Point::new(
                bay.rear_door.x,
                bay.rear_door.y + (bay.rear_door.y - bay.door.y).signum(),
            );
            assert!(!world.can_step_between(bay.rear_door, out));
            assert_eq!(world.interact(out), ActionResult::DoorOpened);
            move_to(&mut world, out);
            move_to(&mut world, bay.rear_door);
        }
        traverse_floor(&mut world, grade, stair.lower.point);
        assert!(world.use_stairs(true));
        let destination = if bay == second {
            assert_eq!(upper.cell(xy), Some(FloorCellKind::Room(RoomKind::Rest)));
            // The bed now occupies the tip, leaving the route beside it free.
            assert!(!world.is_walkable(Point::new(52013, -213134)));
            xy
        } else {
            upper
                .cells
                .iter()
                .find(|c| {
                    c.kind == FloorCellKind::Room(RoomKind::Rest) && world.is_walkable(c.point)
                })
                .unwrap()
                .point
        };
        traverse_floor(&mut world, upper, destination);
        let bytes = world.to_json().unwrap();
        world = Sandbox::from_json(&bytes).unwrap();
        assert_eq!(world.to_json().unwrap(), bytes);
        assert_eq!((world.player(), world.player_level()), (destination, 1));
        assert_eq!(world.active_building_plan(), Some(&plan));
        if bay == first {
            assert!(!world.door_open(second.door))
        }
        traverse_floor(&mut world, upper, stair.upper.point);
        assert!(world.use_stairs(false));
        traverse_floor(&mut world, grade, bay.door);
        while world.player().y != bay.sidewalk.y {
            let p = world.player();
            move_to(
                &mut world,
                Point::new(p.x, p.y + (bay.sidewalk.y - p.y).signum()),
            );
        }
    }
}
