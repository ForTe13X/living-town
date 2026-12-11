use super::*;
use crate::{ActionResult, SaveError, WORLD_TICK};
use std::time::Duration;
use worldgen::regional::{
    AIRPORT_LINK_REGION_GENERATOR_VERSION, AIRPORT_PASSENGER_HALL_REGION_GENERATOR_VERSION,
    AIRPORT_REGION_GENERATOR_VERSION, SUBWAY_TRANSFER_REGION_GENERATOR_VERSION,
};

fn ticks(ticks: u64) -> Duration {
    WORLD_TICK * u32::try_from(ticks).unwrap()
}

fn setup(seed: u64, version: u32) -> (Sandbox, Point, [Point; 2]) {
    let fitted = RegionalWorld::with_version(seed, version).unwrap();
    let line = fitted
        .airport_links()
        .next()
        .expect("ordinary region supplies a fitted airport shuttle");
    let id = line.id;
    let contacts = [line.stops[0].boarding, line.stops[1].boarding];
    let world = Sandbox::from_region_at(fitted, contacts[0]).unwrap();
    (world, id, contacts)
}

#[test]
fn travel_stays_slow_at_both_landings_and_stops_at_the_exact_sample() {
    for (first, last) in [
        (GATEWAY_APPROACH, AIRPORT_APPROACH),
        (AIRPORT_APPROACH, GATEWAY_APPROACH),
    ] {
        let length = 1_822;
        let travel = Travel::new(length, first, last);
        let leave = first.div_ceil(APPROACH_METRES_PER_TICK) as u64;
        let approach = travel.ticks() - last.div_ceil(APPROACH_METRES_PER_TICK) as u64;
        assert_eq!(travel.offset(leave), first);
        assert_eq!(travel.offset(leave + 1), first + CRUISE_METRES_PER_TICK);
        assert_eq!(travel.offset(approach), length - last);
        assert_eq!(travel.offset(travel.ticks()), length);
        for elapsed in 0..travel.ticks() {
            let distance = travel.offset(elapsed + 1) - travel.offset(elapsed);
            let limit = if (leave..approach).contains(&elapsed) {
                CRUISE_METRES_PER_TICK
            } else {
                APPROACH_METRES_PER_TICK
            };
            assert!((1..=limit).contains(&distance));
        }
    }
    let short = Travel::new(5, GATEWAY_APPROACH, AIRPORT_APPROACH);
    assert_eq!(
        (short.offset(1), short.offset(2), short.offset(3)),
        (3, 5, 5)
    );
}

#[test]
fn ordinary_links_replay_the_midride_save_and_stop_at_the_terminal() {
    for (seed, version) in [
        (42, AIRPORT_LINK_REGION_GENERATOR_VERSION),
        (731, SUBWAY_TRANSFER_REGION_GENERATOR_VERSION),
    ] {
        let (mut world, id, [gateway, airport]) = setup(seed, version);
        assert_eq!(world.airport_link_traveler(id), None);
        let clean = world.to_json().unwrap();
        assert!(!clean.contains("\"airport_link\""));
        assert_eq!(world.player(), gateway);
        assert_eq!(world.nearby_airport_link(), Some((id, 0)));
        let at_gateway = world.airport_link_pose(id).unwrap();
        assert_eq!(at_gateway.berth, Some(0));
        assert_eq!(at_gateway.door_fraction, 1.0);

        let mut closing = world.restore_json(&clean).unwrap();
        closing.advance_time(ticks(DWELL_TICKS - 2) + WORLD_TICK / 2);
        let closed = closing.airport_link_pose(id).unwrap();
        assert_eq!(closed.position, at_gateway.position);
        assert_eq!(closed.berth, None);
        assert_eq!(closed.door_stop, Some(0));
        assert_eq!(closed.door_fraction, 0.5);
        assert_eq!(closing.board_airport_link(id), BusAction::DoorsClosed);

        assert_eq!(world.board_airport_link(id), BusAction::Boarded);
        assert_eq!(world.riding_airport_link(), Some(id));
        assert_eq!(world.airport_link_boarded_stop(), Some(0));
        assert_eq!(world.board_airport_link(id), BusAction::AlreadyRiding);
        assert_eq!(world.board_bus(id), BusAction::AlreadyRiding);
        assert_eq!(world.board_train(id), crate::TrainAction::AlreadyRiding);
        assert_eq!(world.airport_contact(), None);
        assert_eq!(world.alight_airport_link(), BusAction::DoorsClosed);
        assert!(!world.step(1, 0));
        assert!(!world.use_stairs(true));
        assert_eq!(world.interact(world.player()), ActionResult::OutOfReach);

        let arrival = world.airport_link_arrival_ticks(id, 1).unwrap();
        let halfway = (arrival + DWELL_TICKS) / 2;
        world.advance_time(ticks(halfway) + WORLD_TICK / 3);
        let pose = world.airport_link_pose(id).unwrap();
        assert_eq!(pose.berth, None);
        assert_eq!(pose.passengers, 1);
        assert_eq!(world.player(), pose.anchor);
        let save = world.to_json().unwrap();
        let mut loaded = if seed == 42 {
            Sandbox::from_json(&save).unwrap()
        } else {
            world.restore_json(&save).unwrap()
        };
        assert_eq!(loaded.to_json().unwrap(), save);
        assert_eq!(loaded.airport_link_pose(id), Some(pose));
        let mut forged: serde_json::Value = serde_json::from_str(&save).unwrap();
        forged["player"] = serde_json::to_value(gateway).unwrap();
        assert!(matches!(
            loaded.restore_json(&forged.to_string()),
            Err(SaveError::InvalidAirportLink(line)) if line == id
        ));

        for _ in halfway..arrival {
            loaded.advance_time(WORLD_TICK);
        }
        world.advance_time(ticks(arrival - halfway));
        assert_eq!(world.to_json().unwrap(), loaded.to_json().unwrap());
        let docked = loaded.airport_link_pose(id).unwrap();
        assert_eq!(docked.berth, Some(1));
        assert_eq!(docked.door_fraction, 1.0);

        let mut opening = world.restore_json(&clean).unwrap();
        opening.advance_time(ticks(arrival - 1) + WORLD_TICK / 2);
        let open = opening.airport_link_pose(id).unwrap();
        assert_eq!(open.position, docked.position);
        assert_eq!(open.berth, None);
        assert_eq!(open.door_stop, Some(1));
        assert_eq!(open.door_fraction, 0.5);

        let platform = StoreyPosition {
            point: airport,
            level: 0,
        };
        loaded.set_resident_presence(platform, true);
        assert!(!loaded.can_alight_airport_link());
        assert_eq!(loaded.alight_airport_link(), BusAction::PlatformOccupied);
        loaded.set_resident_presence(platform, false);
        assert!(loaded.can_alight_airport_link());
        assert_eq!(loaded.alight_airport_link(), BusAction::Alighted);
        assert_eq!(loaded.player(), airport);
        assert_eq!(loaded.riding_airport_link(), None);
        assert!(!loaded.to_json().unwrap().contains("\"airport_link\""));

        let return_ticks = world.airport_link_arrival_ticks(id, 0).unwrap();
        world.advance_time(ticks(return_ticks));
        assert_eq!(world.airport_link_exit_stop(), Some(0));
        assert_eq!(world.alight_airport_link(), BusAction::Alighted);
        assert_eq!(world.player(), gateway);
    }
}

#[test]
fn a_pedestrian_holds_the_sweep_and_the_hold_survives_save_load() {
    let (mut world, id, [gateway, _]) = setup(42, AIRPORT_PASSENGER_HALL_REGION_GENERATOR_VERSION);
    let source = world.generator.clone();
    let line = region(&source).unwrap().airport_link(id).unwrap();
    let run = Circuit::new(line);
    let (when, crossing) = (0..run.cycle)
        .find_map(|clock| {
            let phase = run.phase(clock);
            ((run.offset(phase) + 1)..=run.offset(phase + 1))
                .map(|sample| line.lane[run.index(sample)])
                .find(|&point| {
                    run.yields_to(phase, point)
                        && !run.covers(phase, 0.0, point)
                        && world.ground_is_walkable(point)
                })
                .map(|point| (clock, point))
        })
        .expect("pedestrian can cross a swept lane cell ahead of the shuttle");
    world.advance_time(ticks(when));
    assert!(world.restore_position(StoreyPosition {
        point: crossing,
        level: 0
    }));
    let holding = world.airport_link_pose(id).unwrap();
    let traveler = world.airport_link_traveler(id).unwrap();
    assert!(holding.yielding);
    assert!(world.airport_link_blocks_ground(holding.anchor));
    let before = world.to_json().unwrap();
    let mut incremental = world.restore_json(&before).unwrap();
    world.advance_time(ticks(7) + WORLD_TICK / 2);
    for _ in 0..7 {
        incremental.advance_time(WORLD_TICK);
    }
    incremental.advance_time(WORLD_TICK / 2);
    assert_eq!(world.airport_link_pose(id), Some(holding));
    assert_eq!(world.airport_link_traveler(id), Some(traveler));
    let held = world.to_json().unwrap();
    assert_eq!(held, incremental.to_json().unwrap());
    let mut loaded = world.restore_json(&held).unwrap();
    assert_eq!(loaded.airport_link_pose(id), Some(holding));
    assert_eq!(loaded.airport_link_traveler(id), Some(traveler));

    for world in [&mut world, &mut loaded] {
        assert!(world.restore_position(StoreyPosition {
            point: gateway,
            level: 0
        }));
        world.advance_time(WORLD_TICK);
        assert_ne!(world.airport_link_pose(id).unwrap().anchor, holding.anchor);
    }
    assert_eq!(world.to_json().unwrap(), loaded.to_json().unwrap());
}

#[test]
fn inhabited_current_links_board_walk_and_restore_on_two_ordinary_seeds() {
    use AirportLinkTravelerActivity::{Aboard, Alighting, Waiting, Walking};

    for seed in [42, 731] {
        let (mut world, id, [gateway, airport]) =
            setup(seed, AIRPORT_PASSENGER_HALL_REGION_GENERATOR_VERSION);
        let source = world.generator.clone();
        let region = region(&source).unwrap();
        for line in region.airport_links() {
            let traveler = world.airport_link_traveler(line.id).unwrap();
            let stop = &line.stops[0];
            let wait = Point::new(traveler.position[0] as i32, traveler.position[1] as i32);
            assert_eq!(traveler.activity, Waiting);
            assert_eq!(traveler.stop, 0);
            assert_ne!(wait, stop.boarding);
            assert!(!covers(line.pose(stop.lane_index, 0.0), wait));
            assert!(stop.walk.contains(&wait));
        }

        let waiting = world.airport_link_traveler(id).unwrap();
        assert_eq!(world.player(), gateway);
        assert_eq!(world.airport_link_pose(id).unwrap().passengers, 0);
        assert_eq!(world.board_airport_link(id), BusAction::Boarded);
        world.advance_time(ticks(14) + WORLD_TICK / 3);
        let pose = world.airport_link_pose(id).unwrap();
        let aboard = world.airport_link_traveler(id).unwrap();
        assert_eq!(aboard.id, waiting.id);
        assert_eq!(aboard.activity, Aboard);
        assert_eq!(aboard.stop, 1);
        assert_eq!(aboard.vehicle_fraction, 1.0);
        assert_eq!(pose.passengers, 2);
        let [fx, fy] = pose.forward;
        let [x, y] = [
            aboard.position[0] - pose.position[0],
            aboard.position[1] - pose.position[1],
        ];
        assert!((x * fx + y * fy + 1.13).abs() < 0.06);
        assert!((-x * fy + y * fx + 0.63).abs() < 0.06);

        let save = world.to_json().unwrap();
        let mut restored = world.restore_json(&save).unwrap();
        assert_eq!(restored.to_json().unwrap(), save);
        assert_eq!(restored.airport_link_traveler(id), Some(aboard));
        assert_eq!(restored.airport_link_pose(id), Some(pose));

        let until_docked = world.airport_link_arrival_ticks(id, 1).unwrap();
        for loaded in [&mut world, &mut restored] {
            loaded.advance_time(ticks(until_docked + 1));
            let alighting = loaded.airport_link_traveler(id).unwrap();
            assert_eq!(alighting.activity, Alighting);
            assert_eq!(loaded.airport_link_pose(id).unwrap().passengers, 1);
            assert_eq!(loaded.alight_airport_link(), BusAction::Alighted);
            assert_eq!(loaded.player(), airport);
            loaded.advance_time(ticks(8));
            let walking = loaded.airport_link_traveler(id).unwrap();
            assert_eq!(walking.id, waiting.id);
            assert_eq!(walking.activity, Walking);
            assert_eq!(walking.stop, 1);
            assert_eq!(walking.vehicle_fraction, 0.0);
            assert_eq!(loaded.airport_link_pose(id).unwrap().passengers, 0);
            let cell = Point::new(
                walking.position[0].round() as i32,
                walking.position[1].round() as i32,
            );
            assert!(
                region.airport_link(id).unwrap().stops[1]
                    .walk
                    .contains(&cell)
            );
        }
        assert_eq!(restored.to_json().unwrap(), world.to_json().unwrap());
        assert_eq!(
            restored.airport_link_traveler(id),
            world.airport_link_traveler(id)
        );
    }
}

#[test]
fn archived_airport_saves_keep_the_original_layout_and_serialization() {
    let world = Sandbox::new_region_version(42, AIRPORT_REGION_GENERATOR_VERSION).unwrap();
    assert!(
        region(world.worldgen())
            .unwrap()
            .airport_links()
            .next()
            .is_none()
    );
    let save = world.to_json().unwrap();
    assert!(!save.contains("\"airport_link\""));
    assert_eq!(world.restore_json(&save).unwrap().to_json().unwrap(), save);
}
