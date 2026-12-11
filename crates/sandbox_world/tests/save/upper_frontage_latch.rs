#[allow(unused_imports)]
use crate::common::venue_walk;
use sandbox_world::{ActionResult, Sandbox};
use std::collections::BTreeSet;
use worldgen::{
    Point,
    furnishing::upper_home::private_latch,
    regional::{RegionalWorld, UPPER_FRONTAGE_REGION_GENERATOR_VERSION as VERSION},
    storeys::{FloorCellKind as Cell, StoreyPosition},
};

#[test]
fn private_latches_follow_rotated_and_unchanged_dwellings_through_the_common_stair() {
    let id = Point::new(62890, -212368);
    let region = RegionalWorld::with_version(42, VERSION).unwrap();
    // These are apartments above a separate commercial entrance. ShopAccess is
    // for the other family of shops, with a directly registered outdoor approach.
    assert!(region.shop_access_at(id).is_none());
    let b = region
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|b| b.id == id)
        .unwrap();
    let levels = b.resolved_storeys.as_deref().unwrap();
    let start = venue_walk::adjacent(id)
        .into_iter()
        .find(|&point| levels.floor(0).unwrap().cell(point).is_none())
        .unwrap();
    let mut world = Sandbox::from_region_at(region, start).unwrap();
    if !world.door_open(id) {
        assert_eq!(world.interact(id), ActionResult::DoorOpened);
    }
    assert!(world.step(id.x - start.x, id.y - start.y));
    let mut people = BTreeSet::new();
    for z in [1, 2] {
        let stair = levels.stairs.iter().find(|s| s.upper.level == z).unwrap();
        venue_walk::walk(&mut world, levels.floor(z - 1).unwrap(), stair.lower.point);
        assert!(world.use_stairs(true));
        assert_eq!(world.player(), stair.upper.point);
        let floor = levels.floor(z).unwrap();
        let room = &levels.upper_home[&z][0];
        let door = room.entrance;
        let inside = private_latch(&b, door).unwrap();
        let outside = Point::new(door.point.x * 2 - inside.x, door.point.y * 2 - inside.y);
        venue_walk::walk(&mut world, floor, outside);
        assert!(world.occupied_dwelling().is_none());
        assert_eq!(world.toggle_door_lock(door.point), None);
        venue_walk::walk(&mut world, floor, inside);
        assert_eq!(world.occupied_dwelling().unwrap().entrance, door);
        assert_eq!(world.interact(door.point), ActionResult::DoorClosed);
        assert_eq!(world.toggle_door_lock(door.point), Some(true));
        assert_eq!(world.interact(door.point), ActionResult::DoorLocked);
        let sibling = &levels.upper_home[&(3 - z)][0];
        assert!(!world.door_locked_at(sibling.entrance));
        for _ in 0..4 {
            world.advance_inhabitants();
        }
        let roster = world.inhabitants();
        assert!(!roster.is_empty());
        let unit = b.dwellings.iter().find(|u| u.entrance == door).unwrap();
        for person in &roster {
            assert_eq!(person.at.level, z);
            assert!(unit.cells.binary_search(&person.at.point).is_ok() || door == person.at);
            assert!(people.insert(person.id));
        }
        world = world.restore_json(&world.to_json().unwrap()).unwrap();
        assert_eq!(world.occupied_dwelling().unwrap().entrance, door);
        assert_eq!(roster, world.inhabitants());
        assert!(world.door_locked_at(door));
        assert_eq!(world.toggle_door_lock(door.point), Some(false));
        venue_walk::walk(&mut world, floor, outside);
    }
    let old = StoreyPosition {
        point: Point::new(62892, -212363),
        level: 1,
    };
    assert_eq!(levels.floor(1).unwrap().cell(old.point), Some(Cell::Wall));
    let mut invalid: serde_json::Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    invalid["changed_door_locks"] = serde_json::json!([old]);
    assert!(world.restore_json(&invalid.to_string()).is_err());
}
