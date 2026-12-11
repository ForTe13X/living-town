use sandbox_world::{ActionResult, Sandbox, stock::ItemKind};
use std::collections::{BTreeMap, VecDeque};
use worldgen::{
    Feature, Point, PropRole, RoomKind,
    regional::{NEIGHBORHOOD_UPPER_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::{FloorCellKind, FloorPlan, StoreyPosition},
};

const CARDINAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

fn walk(world: &mut Sandbox, floor: &FloorPlan, target: Point) {
    let start = world.player();
    let mut path = BTreeMap::from([(start, start)]);
    let mut pending = VecDeque::from([start]);
    while let Some(at) = pending.pop_front() {
        if at == target {
            break;
        }
        for [dx, dy] in CARDINAL {
            let next = Point::new(at.x + dx, at.y + dy);
            if path.contains_key(&next) || !floor.cell(next).is_some_and(FloorCellKind::walkable) {
                continue;
            }
            if world.can_step_between(at, next)
                || world.interaction_feature_between(at, next) == Some(Feature::Door)
            {
                path.insert(next, at);
                pending.push_back(next);
            }
        }
    }
    let mut steps = Vec::new();
    let mut at = target;
    while at != start {
        steps.push(at);
        at = *path.get(&at).expect("a reachable signed hall route");
    }
    for next in steps.into_iter().rev() {
        let from = world.player();
        if !world.can_step_between(from, next) {
            assert_eq!(world.interact(next), ActionResult::DoorOpened);
        }
        assert!(world.step(next.x - from.x, next.y - from.y));
    }
}

#[test]
fn public_hall_stairs_keep_paired_shifts_and_a_live_upper_book_save() {
    for (seed, entrance) in [
        (42, Point::new(-18088, -296639)),
        (20261117, Point::new(102708, 292802)),
    ] {
        let region =
            RegionalWorld::with_version(seed, NEIGHBORHOOD_UPPER_REGION_GENERATOR_VERSION).unwrap();
        let hall = *region.neighborhood_hall(entrance).unwrap();
        let mut world = Sandbox::from_region_at(region, hall.approach).unwrap();
        assert_eq!(world.interact(entrance), ActionResult::DoorOpened);
        assert!(world.step(hall.forward[0], hall.forward[1]));
        let structure = world.active_storeys().unwrap().clone();
        let flight = structure.stairs[0];
        assert!(flight.treads.iter().all(|&p| !world.is_walkable(p)));
        let grade = structure.floor(0).unwrap();
        let upper = structure.floor(1).unwrap();
        walk(&mut world, grade, flight.lower.point);
        assert!(world.use_stairs(true));
        assert_eq!(world.player(), flight.upper.point);
        assert_eq!(world.player_level(), 1);

        let shelf = upper
            .props
            .iter()
            .find(|s| {
                s.role == PropRole::Shelf
                    && upper.cell(s.point) == Some(FloorCellKind::Room(RoomKind::Reading))
            })
            .unwrap();
        let [dx, dy] = CARDINAL[usize::from(shelf.facing)];
        let stand = Point::new(shelf.point.x + dx, shelf.point.y + dy);
        let at = StoreyPosition {
            point: shelf.point,
            level: 1,
        };
        walk(&mut world, upper, stand);
        let count = |world: &Sandbox| {
            world
                .stock_on_floor(1)
                .into_iter()
                .find(|bin| bin.at == at)
                .unwrap()
                .stacks
                .iter()
                .find(|s| s.item == ItemKind::ReferenceBook)
                .unwrap()
                .quantity
        };
        let before = count(&world);
        assert!((5..=8).contains(&before));
        assert!(world.take_item(at, ItemKind::ReferenceBook));
        let saved = world.to_json().unwrap();
        let mut cold = world.restore_json(&saved).unwrap();
        assert_eq!(cold.to_json().unwrap(), saved);
        assert_eq!(cold.player_level(), 1);
        assert_eq!(count(&cold), before - 1);
        assert!(cold.put_item(at, ItemKind::ReferenceBook));
        assert_eq!(count(&cold), before);
        walk(&mut cold, upper, flight.upper.point);
        cold.advance_inhabitants();
        let saved: serde_json::Value = serde_json::from_str(&cold.to_json().unwrap()).unwrap();
        for level in [0, 1] {
            let site = saved["life"]["sites"]
                .as_array()
                .unwrap()
                .iter()
                .find(|site| site["address"]["level"] == level)
                .unwrap();
            assert_eq!(site["last_tick"], saved["life"]["clock"]);
        }
        assert!(cold.use_stairs(false));
        assert_eq!(cold.player(), flight.lower.point);
        assert_eq!(cold.player_level(), 0);
    }
}
