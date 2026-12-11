//! Observe cardinal doorway and party-wall behavior using the playable sandbox.
use sandbox_world::{ActionResult, Sandbox, WorldSource};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use worldgen::{
    BuildingPlan, Feature, Point, RoomKind,
    regional::{COMPACT_ATTACHED_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};

fn move_to(world: &mut Sandbox, to: Point) -> bool {
    let from = world.player();
    world.step(to.x - from.x, to.y - from.y)
}

// Follow a furnished floor, operating the intervening doors as the player reaches them.
fn walk(world: &mut Sandbox, floor: &FloorPlan, to: Point) {
    let start = world.player();
    let mut prev = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        if p == to {
            break;
        }
        for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
            let q = Point::new(p.x + dx, p.y + dy);
            if prev.contains_key(&q) || floor.cell(q).is_none() || !world.is_walkable(q) {
                continue;
            }
            if world.can_step_between(p, q)
                || world.interaction_feature_between(p, q) == Some(Feature::Door)
            {
                prev.insert(q, p);
                queue.push_back(q);
            }
        }
    }
    let mut route = vec![];
    let mut at = to;
    while at != start {
        route.push(at);
        at = *prev.get(&at).expect("reachable furnished room");
    }
    for q in route.into_iter().rev() {
        if !world.can_step_between(world.player(), q) {
            assert_eq!(world.interact(q), ActionResult::DoorOpened);
        }
        assert!(move_to(world, q));
    }
}

fn line(world: &mut Sandbox, to: Point) {
    while world.player() != to {
        let p = world.player();
        assert!(p.x == to.x || p.y == to.y);
        assert!(move_to(
            world,
            Point::new(p.x + (to.x - p.x).signum(), p.y + (to.y - p.y).signum())
        ));
    }
}

// Report each endpoint relative to the currently active home and actually attempt
// the crossing. A wall's two owners are visited separately on the private stairs.
fn observe(world: &mut Sandbox, target: Point, site: &str, phase: &str, rows: &mut Vec<Value>) {
    let from = world.player();
    let z = world.player_level();
    let WorldSource::Region(region) = world.worldgen() else {
        unreachable!()
    };
    let edge = region
        .compact_edge_between(from, target, z)
        .expect("physical boundary");
    let kind = edge.kind;
    let door = world.interaction_feature_between(from, target) == Some(Feature::Door);
    let reverse_door = world.interaction_feature_between(target, from) == Some(Feature::Door);
    let open = world.edge_door_open(from, target, z);
    let can = world.can_step_between(from, target);
    let reverse_can = world.can_step_between(target, from);
    let stand = [world.is_walkable(from), world.is_walkable(target)];
    let owners = [
        world.compact_owner_at(from, z),
        world.compact_owner_at(target, z),
    ];
    let moved = move_to(world, target);
    assert_eq!(can, moved);
    assert_eq!(door, reverse_door);
    assert_eq!(can, reverse_can);
    assert!(stand[0]);
    let bits = [
        kind == FloorEdgeKind::Wall,
        kind == FloorEdgeKind::Window,
        door,
        door && !open,
        !can,
        !moved,
    ]
    .map(|yes| if yes { "1" } else { "0" })
    .concat();
    rows.push(json!({
        "site": site,
        "phase": phase,
        "from": from,
        "to": target,
        "level": z,
        "owners": owners,
        "walkable_in_active_view": stand,
        "door_forward_reverse": [door, reverse_door],
        "door_open": open,
        "can_step_forward_reverse": [can, reverse_can],
        "moved": moved,
        "position_after": world.player(),
        "comparison_bits": bits,
    }));
}

fn door(world: &mut Sandbox, to: Point, name: &str, rows: &mut Vec<Value>) {
    let from = world.player();
    observe(world, to, name, "initial_closed", rows);
    assert_eq!(world.player(), from);
    assert_eq!(world.interact(to), ActionResult::DoorOpened);
    observe(world, to, name, "opened_from_first_side", rows);
    assert_eq!(world.player(), to);
    assert_eq!(world.interact(from), ActionResult::DoorClosed);
    observe(world, from, name, "closed_from_second_side", rows);
    assert_eq!(world.player(), to);
    assert_eq!(world.interact(from), ActionResult::DoorOpened);
    observe(world, from, name, "reopened_from_second_side", rows);
    assert_eq!(world.player(), from);
}

fn empty(floor: &FloorPlan, p: Point) -> bool {
    floor.cell(p).is_some_and(FloorCellKind::walkable) && !floor.props.iter().any(|f| f.point == p)
}

fn party(first: &BuildingPlan, second: &BuildingPlan, level: i8) -> [Point; 2] {
    let a = first
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(level)
        .unwrap();
    let b = second
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(level)
        .unwrap();
    a.edges
        .iter()
        .filter(|edge| edge.kind == FloorEdgeKind::Wall)
        .flat_map(|edge| [[edge.a, edge.b], [edge.b, edge.a]])
        .find(|[p, q]| {
            empty(a, *p)
                && empty(b, *q)
                && b.edge_between(*p, *q)
                    .is_some_and(|e| e.kind == FloorEdgeKind::Wall)
        })
        .expect("empty opposite sides of the party wall")
}

fn main() {
    let region =
        RegionalWorld::with_version(42, COMPACT_ATTACHED_REGION_GENERATOR_VERSION).unwrap();
    let addresses = [Point::new(52396, -212472), Point::new(52403, -212472)];
    let bays = addresses.map(|p| region.attached_bay_at(p).unwrap());
    let plans = addresses.map(|p| {
        region
            .buildings_in_chunk(p.chunk())
            .into_iter()
            .find(|b| b.id == p)
            .unwrap()
    });
    let walls = [
        party(&plans[0], &plans[1], 0),
        party(&plans[0], &plans[1], 1),
    ];
    let mut world = Sandbox::from_region_at(region, bays[0].sidewalk).unwrap();
    let mut rows = vec![];
    for (index, bay) in bays.iter().enumerate() {
        let porch = Point::new(
            bay.door.x,
            bay.door.y + (bay.sidewalk.y - bay.door.y).signum(),
        );
        line(&mut world, bay.sidewalk);
        line(&mut world, porch);
        if index == 0 {
            door(&mut world, bay.door, "street_door", &mut rows);
        } else {
            assert_eq!(world.interact(bay.door), ActionResult::DoorOpened);
        }
        assert!(move_to(&mut world, bay.door));
        let stack = plans[index].resolved_storeys.as_ref().unwrap();
        let ground = stack.floor(0).unwrap();
        let upper = stack.floor(1).unwrap();
        let flight = stack.stairs[0];
        walk(&mut world, ground, walls[0][index]);
        observe(
            &mut world,
            walls[0][1 - index],
            "party_wall",
            "fixed",
            &mut rows,
        );
        walk(&mut world, ground, flight.lower.point);
        assert!(world.use_stairs(true));
        if index == 0 {
            let (hall, bed) = upper
                .edges
                .iter()
                .filter(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }))
                .flat_map(|edge| [(edge.a, edge.b), (edge.b, edge.a)])
                .find(|(a, b)| {
                    upper.cell(*a) == Some(FloorCellKind::Room(RoomKind::Circulation))
                        && upper.cell(*b) == Some(FloorCellKind::Room(RoomKind::Rest))
                        && empty(upper, *a)
                        && empty(upper, *b)
                })
                .unwrap();
            walk(&mut world, upper, hall);
            door(&mut world, bed, "bedroom_door", &mut rows);
        }
        walk(&mut world, upper, walls[1][index]);
        observe(
            &mut world,
            walls[1][1 - index],
            "party_wall",
            "fixed",
            &mut rows,
        );
        walk(&mut world, upper, flight.upper.point);
        assert!(world.use_stairs(false));
        walk(&mut world, ground, bay.door);
        assert!(move_to(&mut world, porch));
        line(&mut world, bay.sidewalk);
    }
    let report = json!({
        "seed": 42,
        "generator": world.generation_version(),
        "addresses": addresses,
        "finished": world.player(),
        "observations": rows,
        "comparison_bits": [
            "typed_wall",
            "typed_window",
            "interaction_feature_is_door",
            "door_is_closed",
            "cannot_step",
            "attempted_step_failed",
        ],
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
