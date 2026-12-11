use sandbox_world::{ActionResult, Sandbox, SaveError};
use serde_json::{Value, json};
use worldgen::{
    Point,
    regional::{HOTEL_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::StoreyPosition,
};

#[test]
fn hotel_latch_edits_are_private_to_one_floor_and_restore_from_inside() {
    let seed = 42;
    let version = HOTEL_REGION_GENERATOR_VERSION;
    let region = RegionalWorld::with_version(seed, version).unwrap();
    let site = region
        .hotel_building_at(Point::new(63728, -214184))
        .unwrap()
        .site;
    let room = site
        .guest_rooms(seed, 6)
        .into_iter()
        .find(|g| {
            let at = |level| StoreyPosition {
                point: g.entrance,
                level,
            };
            site.private_latch(seed, at(6)) == Some((g.entrance, false))
                && site
                    .guest_rooms(seed, 5)
                    .iter()
                    .any(|below| below.entrance == g.entrance)
        })
        .expect("two aligned private entrances with the upper latch unlocked");
    let at = |level| StoreyPosition {
        point: room.entrance,
        level,
    };
    let snapshot = json!({
        "schema_version": 1, "generator_version": version, "seed": seed,
        "player": room.entrance, "player_level": 6, "opened_doors": [],
        "emptied_caches": [], "relay_active": false
    });
    let mut world = Sandbox::from_json(&snapshot.to_string()).unwrap();
    let lower_locked = world.door_locked_at(at(5));
    assert_eq!(world.active_storeys().unwrap().id, site.entrance);
    assert_eq!(world.interact(room.outside), ActionResult::DoorOpened);
    assert_eq!(world.toggle_door_lock(room.outside), None);
    assert_eq!(world.interact(room.outside), ActionResult::DoorClosed);
    assert_eq!(world.toggle_door_lock(room.outside), Some(true));
    let bytes = world.to_json().unwrap();
    let mut restored = Sandbox::from_json(&bytes).unwrap();
    assert_eq!(restored.to_json().unwrap(), bytes);
    assert_eq!(restored.player_level(), 6);
    assert_eq!(restored.door_locked_at(at(5)), lower_locked);
    assert_eq!(restored.interact(room.outside), ActionResult::DoorLocked);
    assert!(!restored.can_step_between(room.entrance, room.outside));
    assert_eq!(restored.toggle_door_lock(room.outside), Some(false));
    assert_eq!(restored.interact(room.outside), ActionResult::DoorOpened);
    assert!(restored.can_step_between(room.entrance, room.outside));
    assert!(restored.step(
        room.outside.x - room.entrance.x,
        room.outside.y - room.entrance.y
    ));
    assert_eq!(restored.interact(room.entrance), ActionResult::DoorClosed);
    assert_eq!(restored.toggle_door_lock(room.entrance), None);
    let mut invalid: Value = serde_json::from_str(&bytes).unwrap();
    invalid["opened_storey_doors"] = json!([at(6)]);
    assert!(matches!(
        Sandbox::from_json(&invalid.to_string()),
        Err(SaveError::OpenLockedDoor(_))
    ));
    invalid = snapshot;
    invalid["changed_door_locks"] = json!([at(7)]);
    assert!(matches!(
        Sandbox::from_json(&invalid.to_string()),
        Err(SaveError::InvalidDoorLock(_))
    ));
}
