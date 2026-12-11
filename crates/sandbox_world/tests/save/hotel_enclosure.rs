use sandbox_world::{ActionResult, Sandbox};
use serde_json::json;
use worldgen::{
    Point,
    regional::{HOTEL_INTERIOR_REGION_GENERATOR_VERSION, RegionalWorld},
};

#[test]
fn a_guest_can_hear_the_balcony_door_open_and_restore_that_state() {
    let version = HOTEL_INTERIOR_REGION_GENERATOR_VERSION;
    let region = RegionalWorld::with_version(42, version).unwrap();
    let site = region
        .hotel_building_at(Point::new(63728, -214184))
        .unwrap()
        .site;
    let room = site.terrace_rooms(42, 3)[0];
    let (indoors, balcony) = room.terrace_door.unwrap();
    let save = json!({
        "schema_version":1, "generator_version":version, "seed":42, "player":indoors,
        "player_level":3, "opened_doors": [], "emptied_caches": [], "relay_active":false
    });
    let mut world = Sandbox::from_json(&save.to_string()).unwrap();
    let sealed = world.hotel_inside_fraction().unwrap();
    assert_eq!(sealed, 1.0);
    let mut action = world.interact(balcony);
    if action == ActionResult::DoorLocked {
        assert_eq!(world.toggle_door_lock(balcony), Some(false));
        action = world.interact(balcony);
    }
    assert_eq!(action, ActionResult::DoorOpened);
    let vented = world.hotel_inside_fraction().unwrap();
    assert!(vented < sealed);
    let bytes = world.to_json().unwrap();
    let mut restored = Sandbox::from_json(&bytes).unwrap();
    assert_eq!(restored.hotel_inside_fraction(), Some(vented));
    assert_eq!(restored.to_json().unwrap(), bytes);
    assert!(restored.step(balcony.x - indoors.x, balcony.y - indoors.y));
    assert_eq!(restored.hotel_inside_fraction(), Some(0.0));
}
