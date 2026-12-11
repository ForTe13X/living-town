use sandbox_world::{ActionResult, Sandbox, SaveError};
use serde_json::{Value, json};
use worldgen::{
    Point,
    regional::{RegionalWorld, SHARED_SHOP_GALLERY_REGION_GENERATOR_VERSION},
    storeys::StoreyPosition,
};

fn step(world: &mut Sandbox, goal: Point) {
    assert!(world.step(goal.x - world.player().x, goal.y - world.player().y));
}

#[test]
fn both_flat_latches_are_independent_and_cold_restore_validates_the_generated_anchors() {
    let region =
        RegionalWorld::with_version(42, SHARED_SHOP_GALLERY_REGION_GENERATOR_VERSION).unwrap();
    let access = region.shop_access_at(Point::new(73491, -187595)).unwrap();
    let primary = access.dwelling_door;
    let neighbor = access.second_dwelling_door.unwrap();
    let mut game = Sandbox::from_region_at(region, access.resident_entrance).unwrap();
    assert!(game.use_stairs(true));
    for door in [neighbor, primary] {
        let side = access.gallery_latch_side(door).unwrap();
        let outer = Point::new(door.point.x, 2 * door.point.y - side.y);
        while game.player().x != outer.x {
            let p = game.player();
            step(&mut game, Point::new(p.x + (outer.x - p.x).signum(), p.y));
        }
        assert_eq!(game.player(), outer);
        assert_eq!(game.toggle_door_lock(door.point), None);
        assert_eq!(game.interact(door.point), ActionResult::DoorOpened);
        step(&mut game, door.point);
        step(&mut game, side);
        assert_eq!(game.toggle_door_lock(door.point), None);
        assert_eq!(game.interact(door.point), ActionResult::DoorClosed);
        assert_eq!(game.toggle_door_lock(door.point), Some(true));
        assert_eq!(game.interact(door.point), ActionResult::DoorLocked);
        assert!(!game.can_step_between(side, door.point));
        let archived = game.to_json().unwrap();
        game = Sandbox::from_json(&archived).unwrap();
        assert_eq!(game.to_json().unwrap(), archived);
        assert_eq!(game.player(), side);
        let other = if door == primary { neighbor } else { primary };
        assert!(game.door_locked_at(door));
        assert!(!game.door_locked_at(other));
        assert!(!game.door_open_at(other));
        assert_eq!(game.toggle_door_lock(other.point), None);
        if door == primary {
            assert_invalid_archives(&archived, door, side);
        }
        assert_eq!(game.toggle_door_lock(door.point), Some(false));
        assert_eq!(game.interact(door.point), ActionResult::DoorOpened);
        step(&mut game, door.point);
        step(&mut game, outer);
        assert_eq!(game.interact(door.point), ActionResult::DoorClosed);
    }
}

fn assert_invalid_archives(archived: &str, door: StoreyPosition, side: Point) {
    let snapshot = serde_json::from_str::<Value>(archived).unwrap();
    let mut bad = snapshot.clone();
    bad["changed_door_locks"] = json!([door, door]);
    assert!(matches!(
        Sandbox::from_json(&bad.to_string()),
        Err(SaveError::DuplicateDoorLock(_))
    ));
    for invalid in [
        StoreyPosition {
            point: door.point,
            level: 0,
        },
        StoreyPosition {
            point: side,
            level: 1,
        },
    ] {
        bad["changed_door_locks"] = json!([invalid]);
        assert!(matches!(
            Sandbox::from_json(&bad.to_string()),
            Err(SaveError::InvalidDoorLock(_))
        ));
    }
    bad = snapshot.clone();
    bad["opened_storey_doors"] = json!([door]);
    assert!(matches!(
        Sandbox::from_json(&bad.to_string()),
        Err(SaveError::OpenLockedDoor(_))
    ));
    bad = snapshot;
    bad["generator_version"] = json!(35);
    assert!(matches!(
        Sandbox::from_json(&bad.to_string()),
        Err(SaveError::InvalidDoorLock(_))
    ));
}

#[test]
fn archived_shop_at_the_same_address_restores_its_single_flat() {
    let id = Point::new(73491, -187595);
    let old = RegionalWorld::with_version(
        42,
        worldgen::regional::TRANSVERSE_SHOP_STAIR_REGION_GENERATOR_VERSION,
    )
    .unwrap();
    let access = old.shop_access_at(id).unwrap();
    let mut game = Sandbox::from_region_at(old, access.resident_entrance).unwrap();
    assert!(game.use_stairs(true));
    assert_eq!(
        game.interact(access.dwelling_door.point),
        ActionResult::DoorOpened
    );
    let upper = game.active_interior().unwrap().floor(1).unwrap().clone();
    let slot = game.to_json().unwrap();
    let fresh = Sandbox::from_json(&slot).unwrap();
    assert_eq!(fresh.to_json().unwrap(), slot);
    assert_eq!(fresh.generation_version(), 35);
    assert_eq!(fresh.active_interior().unwrap().floor(1), Some(&upper));
    assert_eq!(fresh.shop_access_at(id).unwrap().second_dwelling_door, None);
    assert!(fresh.door_open_at(access.dwelling_door));
}
