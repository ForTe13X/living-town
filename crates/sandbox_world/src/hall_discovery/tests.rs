use super::*;
use crate::ActionResult;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use worldgen::hall_hotel::{HallHotelProgram, HallHotelSite};

fn at(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}

fn regional_world() -> (Sandbox, HallHotelSite, HallHotelSite) {
    let game = Sandbox::new_region_version(42, HALL_HOTEL_REGION_GENERATOR_VERSION).unwrap();
    let WorldSource::Region(region) = game.worldgen() else {
        unreachable!()
    };
    let compact = region
        .first_hall_hotel(HallHotelProgram::Compact32)
        .unwrap()
        .site;
    let dining = region
        .first_hall_hotel(HallHotelProgram::Dining34)
        .unwrap()
        .site;
    (game, compact, dining)
}

fn walk_to(world: &mut Sandbox, target: Point) {
    let start = world.player();
    let mut queue = VecDeque::from([start]);
    let mut previous = BTreeMap::from([(start, start)]);
    while let Some(p) = queue.pop_front() {
        if p == target {
            break;
        }
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let to = Point::new(p.x + dx, p.y + dy);
            if !previous.contains_key(&to) && world.can_step_between(p, to) {
                previous.insert(to, p);
                queue.push_back(to);
            }
        }
    }
    let mut reverse = Vec::new();
    let mut p = target;
    while p != start {
        let before = previous[&p];
        reverse.push((p.x - before.x, p.y - before.y));
        p = before;
    }
    for (dx, dy) in reverse.into_iter().rev() {
        assert!(world.step(dx, dy));
    }
}

#[test]
fn visited_bath_and_guest_remain_known_outside_a_shut_suite_in_only_this_slot() {
    let (mut game, site, other) = regional_world();
    let z = 2;
    let guest = site
        .guest_rooms(game.seed(), z)
        .into_iter()
        .find(|g| {
            !game.door_locked_at(at(g.bath_door, z)) && !game.door_locked_at(at(g.entrance, z))
        })
        .unwrap();
    let room = 1u32 << (2 * u32::from(guest.index));
    let bath = room << 1;
    assert!(game.restore_position(at(guest.outside, z)));
    // Two adjacent headless inputs, with no sight sampling or draw in between.
    assert_eq!(game.interact(guest.entrance), ActionResult::DoorOpened);
    assert_eq!(game.interact(guest.entrance), ActionResult::DoorClosed);
    let shut = game.to_json().unwrap();
    drop(game);
    let mut game = Sandbox::from_json(&shut).unwrap();
    assert_eq!(game.hall_room_sight(site.entrance, z), (0, room));
    assert_eq!(game.interact(guest.entrance), ActionResult::DoorOpened);
    walk_to(&mut game, guest.entrance);
    assert_eq!(game.interact(guest.outside), ActionResult::DoorClosed);
    walk_to(&mut game, guest.bath_approach);
    assert_eq!(game.interact(guest.bath_door), ActionResult::DoorOpened);
    walk_to(&mut game, guest.bath_door);
    assert_eq!(game.interact(guest.bath_approach), ActionResult::DoorClosed);
    assert_eq!(game.hall_room_sight(site.entrance, z), (bath, room | bath));
    assert_eq!(game.interact(guest.bath_approach), ActionResult::DoorOpened);
    walk_to(&mut game, guest.bath_approach);
    assert_eq!(game.interact(guest.bath_door), ActionResult::DoorClosed);
    assert_eq!(game.hall_room_sight(site.entrance, z), (room, room | bath));
    walk_to(&mut game, guest.entrance);
    assert_eq!(game.interact(guest.outside), ActionResult::DoorOpened);
    walk_to(&mut game, guest.outside);
    assert_eq!(game.interact(guest.entrance), ActionResult::DoorClosed);
    assert_eq!(game.hall_room_sight(site.entrance, z), (0, room | bath));

    let bytes = game.to_json().unwrap();
    drop(game);
    let loaded = Sandbox::from_json(&bytes).unwrap();
    assert_eq!(loaded.player(), guest.outside);
    assert_eq!(loaded.player_level(), z);
    assert_eq!(loaded.known_hall_rooms(site.entrance, z), room | bath);
    assert_eq!(loaded.known_hall_rooms(site.entrance, z - 1), 0);
    assert_eq!(loaded.known_hall_rooms(other.entrance, z), 0);
    assert!(!loaded.door_open_at(at(guest.entrance, z)));
    assert!(!loaded.door_open_at(at(guest.bath_door, z)));
    assert!(!loaded.can_step_between(guest.outside, guest.entrance));
    assert_eq!(loaded.to_json().unwrap(), bytes);

    // A second slot can have the identical seed, pose and door states, but
    // never have observed this room. Such pre-extension saves also load.
    let mut separate: Value = serde_json::from_str(&bytes).unwrap();
    let edits = separate
        .as_object_mut()
        .unwrap()
        .remove("seen_hall_rooms")
        .unwrap();
    assert_eq!(
        edits,
        json!([{"entrance":site.entrance,"level":z,"mask":room|bath}])
    );
    let fresh = Sandbox::from_json(&separate.to_string()).unwrap();
    assert_eq!(fresh.hall_room_sight(site.entrance, z), (0, 0));
    assert!(!fresh.to_json().unwrap().contains("seen_hall_rooms"));
}

#[test]
fn corrupt_room_discoveries_are_rejected_without_partial_insertion() {
    let (mut world, site, _) = regional_world();
    let q = site.entrance;
    // Grade IDs 1, 4, 9 and 10 are occupied by other uses in the compact program.
    let good = 1;
    let absent_grade_guest = 3 << 2;

    for (site, level, mask) in [
        (q, 0, good | absent_grade_guest),
        (q, 2, 1 << 31),
        (q, -1, 1),
        (q, 3, 1),
        (Point::new(q.x + site.inward.x, q.y + site.inward.y), 0, 1),
        (Point::new(i32::MAX, i32::MIN), 0, 1),
    ] {
        assert!(matches!(
            world.restore_hall_rooms(SeenHallRooms {
                entrance: site,
                level,
                mask
            }),
            Err(SaveError::InvalidHallRoomDiscovery { .. })
        ));
    }
    assert_eq!(world.known_hall_rooms(q, 0), 0);
    assert!(matches!(
        world.restore_hall_rooms(SeenHallRooms {
            entrance: q,
            level: 1,
            mask: 0
        }),
        Err(SaveError::InvalidHallRoomDiscovery { .. })
    ));
    let mut snapshot: Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    snapshot["seen_hall_rooms"] =
        json!([{"entrance":q,"level":0,"mask":good},{"entrance":q,"level":0,"mask":good}]);
    assert!(matches!(
        Sandbox::from_json(&snapshot.to_string()),
        Err(SaveError::DuplicateHallRoomDiscovery(_))
    ));
    snapshot["seen_hall_rooms"] = json!([{"entrance":q,"level":0,"mask":absent_grade_guest}]);
    assert!(matches!(
        Sandbox::from_json(&snapshot.to_string()),
        Err(SaveError::InvalidHallRoomDiscovery { .. })
    ));
}

#[test]
fn unvisited_saves_preserve_the_previous_json_bytes() {
    for mut world in [
        Sandbox::new(42),
        Sandbox::new_region_version(42, 31).unwrap(),
        Sandbox::new_region_version(42, 32).unwrap(),
    ] {
        let p = world.player();
        let old = format!(
            "{{\n  \"schema_version\": 1,\n  \"generator_version\": {},\n  \"seed\": 42,\n  \"player\": {{\n    \"x\": {},\n    \"y\": {}\n  }},\n  \"opened_doors\": [],\n  \"emptied_caches\": [],\n  \"relay_active\": false\n}}",
            world.generation_version(),
            p.x,
            p.y
        );
        assert_eq!(world.to_json().unwrap(), old);
        if world.generation_version() < HALL_HOTEL_REGION_GENERATOR_VERSION {
            assert!(matches!(
                world.restore_hall_rooms(SeenHallRooms {
                    entrance: p,
                    level: 0,
                    mask: 1
                }),
                Err(SaveError::InvalidHallRoomDiscovery { .. })
            ));
            assert_eq!(world.to_json().unwrap(), old);
        }
    }
}

#[test]
fn grade_doors_and_public_stairs_refresh_sight_without_a_draw() {
    let seed = 42;
    let region =
        worldgen::regional::RegionalWorld::with_version(seed, HALL_HOTEL_REGION_GENERATOR_VERSION)
            .unwrap();
    let site = region
        .first_hall_hotel(HallHotelProgram::Dining34)
        .unwrap()
        .site;
    let unlocked = |level| {
        site.guest_rooms(seed, level).into_iter().filter(move |g| {
            site.private_latch(seed, at(g.entrance, level)) == Some((g.entrance, false))
        })
    };
    let grade = unlocked(0).next().unwrap();
    let mut game = Sandbox::from_region_at(region, grade.outside).unwrap();
    let grade_bit = 1 << (2 * u32::from(grade.index));
    assert_eq!(game.hall_room_sight(site.entrance, 0), (0, 0));
    assert_eq!(game.interact(grade.entrance), ActionResult::DoorOpened);
    assert_eq!(
        game.hall_room_sight(site.entrance, 0),
        (grade_bit, grade_bit)
    );
    assert!(game.open_storey_doors().is_empty());
    assert_eq!(game.interact(grade.entrance), ActionResult::DoorClosed);
    assert_eq!(game.hall_room_sight(site.entrance, 0), (0, grade_bit));

    // The long uninterrupted hall contains both the upper landing and the
    // guest's approach. Locate an unlocked door within the eight-square ray.
    let (flight, upper) = game
        .active_storeys()
        .unwrap()
        .stairs
        .iter()
        .filter(|s| s.lower.level == 0)
        .find_map(|s| {
            unlocked(1)
                .find(|g| {
                    let dx = g.outside.x - s.upper.point.x;
                    let dy = g.outside.y - s.upper.point.y;
                    dx * dx + dy * dy <= 64
                })
                .map(|g| (*s, g))
        })
        .unwrap();
    walk_to(&mut game, flight.lower.point);
    assert!(game.use_stairs(true));
    assert_eq!(game.hall_room_sight(site.entrance, 1), (0, 0));
    walk_to(&mut game, upper.outside);
    assert_eq!(game.interact(upper.entrance), ActionResult::DoorOpened);
    walk_to(&mut game, flight.upper.point);
    let upper_bit = 1 << (2 * u32::from(upper.index));
    assert_eq!(
        game.hall_room_sight(site.entrance, 1),
        (upper_bit, upper_bit)
    );
    assert!(game.use_stairs(false));
    assert_eq!(game.hall_room_sight(site.entrance, 1), (0, upper_bit));
    assert_eq!(game.hall_room_sight(site.entrance, 0), (0, grade_bit));
    assert!(game.use_stairs(true));
    assert_eq!(
        game.hall_room_sight(site.entrance, 1),
        (upper_bit, upper_bit)
    );
}
