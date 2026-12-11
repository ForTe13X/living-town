use sandbox_world::{ActionResult, Sandbox, SaveError};
use std::collections::{HashMap, VecDeque};
use worldgen::{
    Point,
    hall_hotel::HallHotelProgram,
    regional::{HALL_HOTEL_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::{FloorPlan, StoreyPosition},
};

/// Follow only legal edges and supported cells on this floor through normal player steps.
fn walk(world: &mut Sandbox, floor: &FloorPlan, goal: Point) {
    let start = world.player();
    let mut parents = HashMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        if p == goal {
            break;
        }
        for q in [
            Point::new(p.x - 1, p.y),
            Point::new(p.x + 1, p.y),
            Point::new(p.x, p.y - 1),
            Point::new(p.x, p.y + 1),
        ] {
            if floor.cell(q).is_some() && !parents.contains_key(&q) && world.can_step_between(p, q)
            {
                parents.insert(q, p);
                queue.push_back(q);
            }
        }
    }
    assert!(
        parents.contains_key(&goal),
        "no walk from {start:?} to {goal:?} on level {}",
        floor.level
    );
    let mut p = goal;
    let mut steps = vec![];
    while p != start {
        steps.push(p);
        p = parents[&p];
    }
    for next in steps.into_iter().rev() {
        assert!(world.step(next.x - world.player().x, next.y - world.player().y));
    }
}

fn visit(seed: u64, door: Point, expected: HallHotelProgram) {
    let region = RegionalWorld::with_version(seed, HALL_HOTEL_REGION_GENERATOR_VERSION).unwrap();
    let b = region.hall_hotel_building_on(door, 0).unwrap();
    let site = b.site;
    assert_eq!(site.program, expected);
    let route: Vec<_> = b.street_to_lobby().collect();
    let stack = b.plan().resolved_storeys.clone().unwrap();
    let mut world = Sandbox::from_region_at(region, route[0]).unwrap();
    for &q in &route[1..route.len() - 1] {
        assert!(world.step(q.x - world.player().x, q.y - world.player().y));
    }
    assert_eq!(world.hotel_inside_fraction(), None);
    assert_eq!(world.interact(door), ActionResult::DoorOpened);
    assert!(world.step(site.inward.x, site.inward.y));
    let exterior = route[route.len() - 2];
    let arrived = world.hotel_inside_fraction().unwrap();
    assert_eq!(world.interact(exterior), ActionResult::DoorClosed);
    assert!(world.hotel_inside_fraction().unwrap() > arrived);
    for z in 0..=2 {
        let floor = stack.floor(z).unwrap();
        let guest = site
            .guest_rooms(seed, z)
            .into_iter()
            .find(|g| {
                !world.door_locked_at(StoreyPosition {
                    point: g.entrance,
                    level: z,
                }) && (z != 0
                    || !world.door_locked_at(StoreyPosition {
                        point: g.bath_door,
                        level: z,
                    }))
            })
            .unwrap();
        walk(&mut world, floor, guest.outside);
        assert_eq!(world.interact(guest.entrance), ActionResult::DoorOpened);
        assert!(world.step(
            guest.entrance.x - guest.outside.x,
            guest.entrance.y - guest.outside.y
        ));
        assert_eq!(world.interact(guest.outside), ActionResult::DoorClosed);
        assert_eq!(world.toggle_door_lock(guest.outside), Some(true));
        let at = StoreyPosition {
            point: guest.entrance,
            level: z,
        };
        let saved = world.to_json().unwrap();
        let mut restored = Sandbox::from_json(&saved).unwrap();
        assert_eq!(restored.to_json().unwrap(), saved);
        assert_eq!(restored.player_level(), z);
        assert_eq!(restored.active_building_plan().unwrap().id, door);
        assert!(restored.door_locked_at(at));
        assert_eq!(restored.interact(guest.outside), ActionResult::DoorLocked);
        assert_eq!(restored.toggle_door_lock(guest.outside), Some(false));
        assert_eq!(restored.interact(guest.outside), ActionResult::DoorOpened);
        if z == 0 {
            walk(&mut restored, floor, guest.bath_approach);
            assert_eq!(restored.interact(guest.bath_door), ActionResult::DoorOpened);
            assert!(restored.step(
                guest.bath_door.x - guest.bath_approach.x,
                guest.bath_door.y - guest.bath_approach.y
            ));
            assert_eq!(
                restored.interact(guest.bath_approach),
                ActionResult::DoorClosed
            );
            assert_eq!(restored.toggle_door_lock(guest.bath_approach), Some(true));
            let bath_saved = restored.to_json().unwrap();
            restored = Sandbox::from_json(&bath_saved).unwrap();
            assert_eq!(restored.to_json().unwrap(), bath_saved);
            assert_eq!(
                restored.interact(guest.bath_approach),
                ActionResult::DoorLocked
            );
            assert_eq!(restored.toggle_door_lock(guest.bath_approach), Some(false));
            assert_eq!(
                restored.interact(guest.bath_approach),
                ActionResult::DoorOpened
            );
            assert!(restored.step(
                guest.bath_approach.x - guest.bath_door.x,
                guest.bath_approach.y - guest.bath_door.y
            ));
            walk(&mut restored, floor, guest.entrance);
        }
        assert!(restored.step(
            guest.outside.x - guest.entrance.x,
            guest.outside.y - guest.entrance.y
        ));
        world = restored;
        assert_eq!(world.interact(guest.entrance), ActionResult::DoorClosed);
        assert_eq!(world.toggle_door_lock(guest.entrance), None);
        if z == 2 {
            let mut bad: serde_json::Value = serde_json::from_str(&saved).unwrap();
            bad["opened_storey_doors"] = serde_json::json!([at]);
            assert!(matches!(
                Sandbox::from_json(&bad.to_string()),
                Err(SaveError::OpenLockedDoor(_))
            ));
        } else {
            let stair = stack.stairs.iter().find(|s| s.lower.level == z).unwrap();
            walk(&mut world, floor, stair.lower.point);
            assert_eq!(world.stair_destination(true), Some(stair.upper));
            assert!(world.use_stairs(true));
        }
    }
    for z in [2, 1] {
        let stair = stack
            .stairs
            .iter()
            .rev()
            .find(|s| s.upper.level == z)
            .unwrap();
        walk(&mut world, stack.floor(z).unwrap(), stair.upper.point);
        assert!(world.use_stairs(false));
    }
    walk(&mut world, stack.floor(0).unwrap(), door);
    assert_eq!(world.interact(exterior), ActionResult::DoorOpened);
    assert!(world.step(-site.inward.x, -site.inward.y));
    assert_eq!(world.hotel_inside_fraction(), None);
}

#[test]
fn compact_hotel_visitors_take_two_flights_and_restore_private_latches_on_each_level() {
    visit(42, Point::new(-5824, -296229), HallHotelProgram::Compact32);
}

#[test]
fn held_out_dining_hotel_visitors_take_two_flights_and_restore_private_latches_on_each_level() {
    visit(
        31122026,
        Point::new(21932, -63367),
        HallHotelProgram::Dining34,
    );
}
