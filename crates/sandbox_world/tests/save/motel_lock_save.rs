use sandbox_world::{ActionResult, Sandbox, SaveError};
use serde_json::{Value, json};
use worldgen::{
    Point,
    regional::{MOTEL_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::StoreyPosition,
};

fn at(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

#[test]
fn only_the_inside_guest_can_change_a_closed_latch_and_restore_that_edit() {
    let seed = 42;
    let region = RegionalWorld::with_version(seed, MOTEL_REGION_GENERATOR_VERSION).unwrap();
    let site = region.motels()[0].site;
    let bays = site.guest_rooms(seed);
    let room = bays
        .iter()
        .find(|bay| !site.initially_locked(seed, bay.entrance))
        .unwrap();
    let neighbor = bays
        .iter()
        .find(|bay| site.initially_locked(seed, bay.entrance))
        .unwrap();
    let door = at(room.entrance);
    let mut world = Sandbox::from_region_at(region, room.outside).unwrap();
    assert!(world.door_locked_at(at(neighbor.entrance)));
    assert_eq!(world.toggle_door_lock(room.entrance), None);
    assert_eq!(world.interact(room.entrance), ActionResult::DoorOpened);
    assert!(world.step(
        room.entrance.x - room.outside.x,
        room.entrance.y - room.outside.y
    ));
    assert_eq!(world.toggle_door_lock(room.outside), None);
    assert_eq!(world.interact(room.outside), ActionResult::DoorClosed);
    assert_eq!(world.toggle_door_lock(room.outside), Some(true));
    assert!(world.door_locked_at(door));
    let saved = world.to_json().unwrap();
    let mut restored = Sandbox::from_json(&saved).unwrap();
    assert_eq!(restored.to_json().unwrap(), saved);
    assert_eq!(restored.interact(room.outside), ActionResult::DoorLocked);
    assert!(!restored.can_step_between(room.entrance, room.outside));
    assert_eq!(restored.toggle_door_lock(room.outside), Some(false));
    assert!(restored.door_locked_at(at(neighbor.entrance)));
    assert!(!restored.to_json().unwrap().contains("changed_door_locks"));
    assert_eq!(restored.interact(room.outside), ActionResult::DoorOpened);
    assert!(restored.step(
        room.outside.x - room.entrance.x,
        room.outside.y - room.entrance.y
    ));
    assert!(restored.active_building_plan().is_none());

    let snapshot: Value = serde_json::from_str(&saved).unwrap();
    let mut invalid = snapshot.clone();
    invalid["changed_door_locks"] = json!([at(site.entrance)]);
    assert!(matches!(
        Sandbox::from_json(&invalid.to_string()),
        Err(SaveError::InvalidDoorLock(_))
    ));
    invalid["changed_door_locks"] = json!([door, door]);
    assert!(matches!(
        Sandbox::from_json(&invalid.to_string()),
        Err(SaveError::DuplicateDoorLock(_))
    ));
    invalid = snapshot;
    invalid["opened_doors"] = json!([room.entrance]);
    assert!(matches!(
        Sandbox::from_json(&invalid.to_string()),
        Err(SaveError::OpenLockedDoor(_))
    ));
}
