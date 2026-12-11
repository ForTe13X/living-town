#[allow(unused_imports)]
use crate::common::home_visit;
#[allow(unused_imports)]
use crate::common::indoor_walk;
#[allow(unused_imports)]
use crate::common::pottery_street;
#[allow(unused_imports)]
use crate::common::upper_visit;
#[allow(unused_imports)]
use crate::common::venue_walk;
use sandbox_world::{Sandbox, inhabitants::Activity};
use worldgen::{
    furnishing::upper_home::UpperProgram, regional::RegionalWorld, storeys::StoreyPosition,
};

#[test]
fn cold_loading_a_corner_flat_retains_four_independent_curtains() {
    use worldgen::regional::UPPER_FRONTAGE_REGION_GENERATOR_VERSION;

    let region = RegionalWorld::with_version(42, UPPER_FRONTAGE_REGION_GENERATOR_VERSION).unwrap();
    let (plan, room) = upper_visit::select(&region, UpperProgram::ShopSitting, None).unwrap();
    let bays = room.frontage.clone().expect("signed upper frontage");
    assert_eq!(bays.len(), 4);
    let visit = upper_visit::visit_windows(region, plan, room).unwrap();
    let closed = &visit.saves["room-drawn"];
    let mut world = Sandbox::from_json(closed).unwrap();
    assert_eq!(&world.to_json().unwrap(), closed);
    assert!(
        bays.iter()
            .all(|&bay| world.curtain_closed(bay.wall) && !world.can_see_through_upper_window(bay))
    );
    let chosen = bays[0];
    let floor = world
        .active_interior()
        .unwrap()
        .floor(chosen.wall.level)
        .unwrap()
        .clone();
    let stand: StoreyPosition =
        serde_json::from_value(visit.report["bays"][0]["operated_from"].clone()).unwrap();
    home_visit::walk(&mut world, &floor, stand.point).unwrap();
    assert_eq!(
        world.toggle_upper_curtain_at(chosen.wall.point),
        Some(false)
    );
    assert!(world.can_see_through_upper_window(chosen));
    assert!(bays[1..].iter().all(|b| world.curtain_closed(b.wall)));
    assert_eq!(
        world.toggle_upper_curtain_at(worldgen::Point::new(
            chosen.wall.point.x + 12,
            chosen.wall.point.y
        )),
        None
    );
    let mut invalid: serde_json::Value = serde_json::from_str(closed).unwrap();
    invalid["closed_curtains"][0]["level"] = 6.into();
    assert!(world.restore_json(&invalid.to_string()).is_err());
}

#[test]
fn an_ordinary_shelf_visit_conserves_the_same_copies_across_both_bays_and_a_cold_save() {
    let world = RegionalWorld::with_version(42, upper_visit::CURRENT).unwrap();
    let (plan, room) = upper_visit::select(&world, UpperProgram::StairLanding, None).unwrap();
    let r = upper_visit::visit(world, plan, room.clone()).unwrap();
    assert_eq!(r.report["area"].as_u64().unwrap(), room.cells.len() as u64);
    assert_eq!(r.report["shelves"].as_array().unwrap().len(), 2);
    assert!(
        r.report["shelves"]
            .as_array()
            .unwrap()
            .iter()
            .all(|b| b["anchor_traversable"] == true)
    );
    assert_eq!(r.report["empty_control"]["browsers"], 0);
    assert_eq!(r.report["empty_control"]["ticks"], 72);
    assert!(r.report["inhabitants"]["browsing"].is_object());
    assert_eq!(r.report["loan"]["restored_ids"], true);
    let full = r.report["loan"]["at_seven"].as_array().unwrap();
    assert_eq!(full[0]["total"], 7);
    assert_eq!(full[0]["overlay"], 2);
    let cold = Sandbox::from_json(&r.saves["browsing"]).unwrap();
    let person = cold
        .inhabitants()
        .into_iter()
        .find(|p| p.activity == Activity::Browsing)
        .unwrap();
    assert!(
        room.shelves
            .iter()
            .any(|s| person.at.point == s.approach && person.facing == (s.facing + 2) % 4)
    );
    let away = Sandbox::from_json(&r.saves["street-return"]).unwrap();
    assert_eq!(away.player_level(), 0);
    assert!(away.inventory().is_empty());
    let camera: StoreyPosition = serde_json::from_value(r.report["visitor"].clone()).unwrap();
    let historical = upper_visit::archived(42, room, camera.point).unwrap();
    assert_eq!(historical.report["registered_wall_shelves"], 0);
    assert_eq!(historical.report["cold_exact"], true);
}

#[test]
fn held_out_home_above_a_shop_has_an_accessible_stair_and_a_used_seat() {
    let world = RegionalWorld::with_version(99173, upper_visit::CURRENT).unwrap();
    let (plan, room) = upper_visit::select(&world, UpperProgram::ShopSitting, None).unwrap();
    let v = upper_visit::visit(world, plan, room).unwrap();
    assert!(
        v.report["ground_rooms"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r == "Retail")
    );
    assert!(!v.report["seats"].as_array().unwrap().is_empty());
    assert!(!v.report["greenery"].as_array().unwrap().is_empty());
    assert_eq!(v.report["inhabitants"]["at_least_one_in_room"], true);
    let r = &v.report["inhabitants"]["seated"]["resident"];
    assert_eq!(r["at"]["level"], 1);
    assert_eq!(r["at"], r["seated_at"]);
    assert_eq!(v.report["inhabitants"]["cold_ticks"], 24);
    let stops = v.routes["street-route"]["stops"].as_array().unwrap();
    assert_eq!(stops.first().unwrap()["at"], stops.last().unwrap()["at"]);
}

#[test]
fn a_locked_private_flat_stays_locked_through_the_residents_rounds_and_a_cold_restore() {
    use sandbox_world::{ActionResult, WORLD_TICK};
    use worldgen::Point;
    let region = RegionalWorld::with_version(42, upper_visit::CURRENT).unwrap();
    let access = region.shop_access_at(Point::new(73491, -187595)).unwrap();
    let door = access.dwelling_door;
    let inside = access.gallery_latch_side(door).unwrap();
    let mut game = Sandbox::from_region_at(region, access.resident_entrance).unwrap();
    assert!(game.use_stairs(true));
    let floor = game.active_interior().unwrap().floor(1).unwrap().clone();
    home_visit::walk(&mut game, &floor, inside).unwrap();
    assert_eq!(game.interact(door.point), ActionResult::DoorClosed);
    assert_eq!(game.toggle_door_lock(door.point), Some(true));
    let room = game.occupied_dwelling().unwrap().clone();
    let paths = indoor_walk::paths(&game, &floor);
    let observer = room
        .cells
        .iter()
        .copied()
        .filter(|p| paths.contains_key(p) && *p != inside)
        .max_by_key(|p| home_visit::dist(*p, inside))
        .unwrap();
    home_visit::walk(&mut game, &floor, observer).unwrap();
    let mut cold = Sandbox::from_json(&game.to_json().unwrap()).unwrap();
    let mut positions = std::collections::BTreeSet::new();
    for _ in 0..72 {
        game.advance_time(WORLD_TICK);
        cold.advance_time(WORLD_TICK);
        assert!(game.door_locked_at(door) && !game.door_open_at(door));
        assert_eq!(game.to_json().unwrap(), cold.to_json().unwrap());
        for resident in game.inhabitants() {
            if resident.at.level == 1 && room.cells.contains(&resident.at.point) {
                positions.insert(resident.at);
            }
        }
    }
    assert!(positions.len() > 1);
}
