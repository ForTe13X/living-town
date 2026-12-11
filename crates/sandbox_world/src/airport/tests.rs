use super::*;
use crate::{ActionResult, SaveError, WORLD_TICK};
use std::collections::{BTreeMap, VecDeque};

fn ground(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn walk_inside(world: &mut Sandbox, destination: Point, airport: Point) {
    let origin = world.player();
    let mut parents = BTreeMap::from([(origin, origin)]);
    let mut queue = VecDeque::from([origin]);
    while let Some(point) = queue.pop_front() {
        if point == destination {
            break;
        }
        for (x, y) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let next = Point::new(point.x + x, point.y + y);
            if !parents.contains_key(&next)
                && world
                    .airport_region()
                    .and_then(|region| region.airport_at(next))
                    .is_some_and(|(site, _)| site.id == airport)
                && world.can_step_between(point, next)
            {
                parents.insert(next, point);
                queue.push_back(next);
            }
        }
    }
    assert!(
        parents.contains_key(&destination),
        "cannot walk within airport {airport:?} from {origin:?} to {destination:?}"
    );
    let mut route = Vec::new();
    let mut point = destination;
    while point != origin {
        route.push(point);
        point = parents[&point];
    }
    for point in route.into_iter().rev() {
        assert!(world.step(point.x - world.player.x, point.y - world.player.y));
    }
}

fn travel_ticks(ticks: u64) -> std::time::Duration {
    WORLD_TICK * u32::try_from(ticks).unwrap()
}

#[test]
fn ordinary_airport_trip_preserves_the_bag_and_requires_signed_contacts() {
    for seed in [42, 731] {
        let mut world = Sandbox::new_region_at(seed, |region| {
            region.airports().first().map(|site| site.check_in.stand)
        })
        .expect("ordinary airport and walkable check-in");
        let (origin, gate, wrong_claim, counter, runway) = {
            let site = &world.airport_region().unwrap().airports()[0];
            (
                site.id,
                site.gate.stand,
                site.claim.stand,
                site.check_in.point,
                site.runway.start,
            )
        };
        assert!(world.active_interior().is_some());
        assert!(!world.is_walkable(counter));
        assert!(!world.is_walkable(runway));
        assert_eq!(
            world.airport_contact(),
            Some((origin, AirportContactKind::CheckIn))
        );
        assert_eq!(world.board_airport_flight(), AirportAction::NoBooking);
        assert_eq!(world.airport_check_in(), AirportAction::CheckedIn);
        let booking = world.airport_trip().unwrap();
        assert_eq!(booking.origin, origin);
        assert_ne!(booking.destination, origin);
        assert_eq!(booking.phase, AirportTripPhase::CheckedIn);
        assert_eq!(world.airport_check_in(), AirportAction::AlreadyBooked);
        assert_eq!(world.board_airport_flight(), AirportAction::NotAtContact);
        assert_eq!(world.claim_airport_bag(), AirportAction::NoBooking);
        walk_inside(&mut world, gate, origin);
        let (claim, arrival) = {
            let site = world
                .airport_region()
                .unwrap()
                .airport(booking.destination)
                .unwrap();
            (site.claim.stand, site.arrival)
        };
        assert_eq!(world.board_airport_flight(), AirportAction::Boarded);
        assert_eq!(world.airport_contact(), None);
        assert_eq!(world.interact(gate), ActionResult::OutOfReach);
        assert!(!world.step(1, 0));
        assert!(!world.use_stairs(true));
        assert!(!world.restore_position(ground(arrival)));
        assert_eq!(
            world.arrive_airport_flight(),
            AirportAction::WaitingForArrival
        );
        assert_eq!(world.claim_airport_bag(), AirportAction::InFlight);
        assert!(world.active_interior().is_none());
        let n = booking.travel_ticks();
        assert_eq!(world.airport_ticks_to_arrival(), Some(n));
        world.advance_time(travel_ticks(n / 2) + WORLD_TICK / 3);
        let saved = world.to_json().unwrap();
        let mut resumed = if seed == 42 {
            Sandbox::from_json(&saved).expect("cold restore mid-flight")
        } else {
            world.restore_json(&saved).expect("warm restore mid-flight")
        };
        assert_eq!(resumed.to_json().unwrap(), saved);
        assert_eq!(resumed.airport_trip(), world.airport_trip());
        assert_eq!(resumed.player(), gate);
        assert_eq!(resumed.airport_ticks_to_arrival(), Some(n - n / 2));
        if seed == 42 {
            let mut forged: serde_json::Value = serde_json::from_str(&saved).unwrap();
            forged["airport_trip"]["bag_tag"] = serde_json::json!(booking.bag_tag ^ 1);
            assert!(matches!(
                world.restore_json(&forged.to_string()),
                Err(SaveError::InvalidAirportTrip(found)) if found == origin
            ));
            forged["airport_trip"]["bag_tag"] = serde_json::json!(booking.bag_tag);
            forged["player"] = serde_json::to_value(arrival).unwrap();
            assert!(matches!(
                world.restore_json(&forged.to_string()),
                Err(SaveError::InvalidAirportTrip(found)) if found == origin
            ));
            forged["player"] = serde_json::to_value(gate).unwrap();
            forged["airport_trip"]["phase"]["departed_tick"] =
                serde_json::json!(world.inhabitant_tick() + 1);
            assert!(matches!(
                world.restore_json(&forged.to_string()),
                Err(SaveError::InvalidAirportTrip(found)) if found == origin
            ));
        }
        world.advance_time(travel_ticks(n - n / 2));
        for _ in n / 2..n {
            resumed.advance_time(WORLD_TICK);
        }
        assert_eq!(resumed.to_json().unwrap(), world.to_json().unwrap());
        assert_eq!(resumed.player(), gate);
        assert!(!resumed.step(1, 0));
        resumed.set_resident_presence(ground(arrival), true);
        assert_eq!(
            resumed.arrive_airport_flight(),
            AirportAction::ArrivalOccupied
        );
        resumed.set_resident_presence(ground(arrival), false);
        for traveler in [&mut world, &mut resumed] {
            assert_eq!(traveler.arrive_airport_flight(), AirportAction::Arrived);
            assert_eq!(traveler.player(), arrival);
            assert!(!traveler.flying());
            assert_eq!(traveler.airport_trip().unwrap().bag_tag, booking.bag_tag);
        }
        assert_eq!(resumed.to_json().unwrap(), world.to_json().unwrap());
        assert!(resumed.restore_position(ground(wrong_claim)));
        assert_eq!(resumed.claim_airport_bag(), AirportAction::WrongTerminal);
        for traveler in [&mut world, &mut resumed] {
            assert!(traveler.restore_position(ground(arrival)));
            walk_inside(traveler, claim, booking.destination);
            assert_eq!(traveler.claim_airport_bag(), AirportAction::Claimed);
            assert_eq!(traveler.claim_airport_bag(), AirportAction::NoBooking);
            let claimed = traveler.airport_trip().unwrap();
            assert_eq!(claimed.bag_tag, booking.bag_tag);
            assert!(matches!(claimed.phase, AirportTripPhase::Claimed { .. }));
        }
        let claimed = world.to_json().unwrap();
        assert_eq!(resumed.to_json().unwrap(), claimed);
        let mut restored = world.restore_json(&claimed).unwrap();
        assert_eq!(restored.to_json().unwrap(), claimed);
        assert_eq!(restored.claim_airport_bag(), AirportAction::NoBooking);
    }
}

#[test]
fn absent_airports_leave_previous_save_keys_unchanged() {
    let mut world = Sandbox::new(42);
    let original = world.to_json().unwrap();
    assert!(!original.contains("airport_trip"));
    assert_eq!(world.airport_contact(), None);
    assert_eq!(world.airport_check_in(), AirportAction::NotAtContact);
    assert_eq!(world.airport_trip(), None);
    assert_eq!(
        world.restore_json(&original).unwrap().to_json().unwrap(),
        original,
    );
}
