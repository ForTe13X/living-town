use sandbox_world::{ActionResult, Sandbox, SaveError, WORLD_TICK, hotel_reception::CheckIn};
use serde_json::{Value, json};
use worldgen::{
    Point,
    furnishing::lodging::{guest_rooms, reception},
    regional::{HOTEL_CHECK_IN_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::StoreyPosition,
};

const SEED: u64 = 42;

fn stand(world: &Sandbox, text: &str, at: StoreyPosition) -> Sandbox {
    let mut save: Value = serde_json::from_str(text).unwrap();
    save["player"] = json!(at.point);
    save["player_level"] = json!(at.level);
    world.restore_json(&save.to_string()).unwrap()
}

fn visit(hotel: Point) {
    let region =
        RegionalWorld::with_version(SEED, HOTEL_CHECK_IN_REGION_GENERATOR_VERSION).unwrap();
    let plan = region
        .hall_hotel_building_on(hotel, 0)
        .filter(|site| site.site.entrance == hotel)
        .map(|site| site.plan())
        .or_else(|| region.hotel_building_at(hotel).map(|site| site.plan()))
        .unwrap();
    let desk = reception(&region, plan).unwrap();
    let stairs = plan.resolved_storeys.as_ref().unwrap().stairs.clone();
    let mut world = Sandbox::from_region_at(region, desk.visitor).unwrap();
    let fresh = world.to_json().unwrap();
    let mut staff_side = stand(
        &world,
        &fresh,
        StoreyPosition {
            point: desk.staff,
            level: 0,
        },
    );
    assert_eq!(
        staff_side.interact(desk.counter.point),
        ActionResult::NoFeature
    );
    assert_eq!(
        world.interact(desk.counter.point),
        ActionResult::HotelCheckIn(CheckIn::ClerkAway)
    );

    let mut ticks = 0;
    let stay = loop {
        world.advance_time(WORLD_TICK);
        ticks += 1;
        match world.interact(desk.counter.point) {
            ActionResult::HotelCheckIn(CheckIn::Assigned(stay)) => break stay,
            ActionResult::HotelCheckIn(CheckIn::ClerkAway) if ticks < 16 => {}
            other => panic!(
                "no working receptionist at {:?} after {ticks} ticks: {other:?}",
                desk.staff
            ),
        }
    };
    assert_eq!(stay.hotel, hotel);
    assert_eq!(world.hotel_stay(hotel), Some(stay));
    assert!(world.door_locked_at(stay.suite));
    assert_eq!(
        world.interact(desk.counter.point),
        ActionResult::HotelCheckIn(CheckIn::Existing(stay))
    );
    assert_eq!(
        world
            .inhabitants()
            .iter()
            .filter(|p| p.at.point == desk.staff)
            .count(),
        1
    );
    let saved = world.to_json().unwrap();
    let restored = world.restore_json(&saved).unwrap();
    assert_eq!(restored.to_json().unwrap(), saved);
    assert_eq!(restored.hotel_stay(hotel), Some(stay));
    let plan = restored.active_building_plan().unwrap();
    let rooms = guest_rooms(plan, stay.suite.level);
    let room = rooms
        .iter()
        .find(|room| room.entrance == stay.suite.point)
        .unwrap();
    let other = rooms
        .iter()
        .find(|other| {
            other.entrance != stay.suite.point
                && restored.door_locked_at(StoreyPosition {
                    point: other.entrance,
                    level: stay.suite.level,
                })
        })
        .unwrap();
    let at = |point| StoreyPosition {
        point,
        level: stay.suite.level,
    };
    assert!(!restored.hotel_key_opens(stay.suite, room.entrance));
    assert!(!restored.hotel_key_opens(at(other.entrance), other.outside));
    assert!(!restored.hotel_key_opens(at(room.bath_door), room.bath_approach));

    let mut rejected = stand(&restored, &saved, at(other.outside));
    assert_eq!(rejected.interact(other.entrance), ActionResult::DoorLocked);

    let mut guest = stand(&restored, &saved, at(room.outside));
    assert!(!guest.can_step_between(room.outside, room.entrance));
    assert_eq!(guest.interact(room.entrance), ActionResult::DoorOpened);
    assert!(guest.step(
        room.entrance.x - room.outside.x,
        room.entrance.y - room.outside.y
    ));
    let entered = guest.to_json().unwrap();
    assert_eq!(
        guest.restore_json(&entered).unwrap().to_json().unwrap(),
        entered
    );
    assert!(guest.door_locked_at(at(other.entrance)));

    let mut duplicate: Value = serde_json::from_str(&saved).unwrap();
    duplicate["hotel_stays"] = json!([stay, stay]);
    assert!(matches!(
        restored.restore_json(&duplicate.to_string()),
        Err(SaveError::InvalidHotelStay(_))
    ));
    duplicate["hotel_stays"] = json!([{"hotel": hotel, "suite": at(room.bath_door)}]);
    assert!(matches!(
        restored.restore_json(&duplicate.to_string()),
        Err(SaveError::InvalidHotelStay(_))
    ));

    println!(
        "property {hotel:?}, clerk after {ticks} ticks, assigned {stay:?}, guest hall {:?}, other {:?}, stairs {:?}",
        room.outside,
        other.entrance,
        stairs
            .iter()
            .map(|flight| (flight.lower, flight.upper))
            .collect::<Vec<_>>()
    );
}

#[test]
fn working_reception_assigns_one_saved_key_to_a_real_guest_suite() {
    visit(Point::new(63_728, -214_184));
    visit(Point::new(-3_614, -261_056));
}
