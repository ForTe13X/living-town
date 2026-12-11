use super::*;
use crate::{ActionResult, SaveError, WORLD_TICK};
use std::time::Duration;
use worldgen::regional::SUBWAY_REGION_GENERATOR_VERSION;

fn ticks(count: u64) -> Duration {
    WORLD_TICK * u32::try_from(count).unwrap()
}

#[test]
fn offscreen_shuttle_continues_through_a_reversal_and_has_stationary_doors() {
    let (mut world, _) = Sandbox::new_road_survey(42).expect("an ordinary regional road");
    let WorldSource::Region(region) = world.worldgen() else {
        panic!("road survey must have a regional world");
    };
    let line = region
        .subway_rail_lines()
        .next()
        .expect("a fitted rail line");
    let id = line.id;
    let anchors = line.stops.each_ref().map(|stop| line.lane[stop.lane_index]);
    let origin = world.train_pose(id).unwrap();
    let end = world.train_arrival_ticks(id, 1).unwrap();
    assert!(end > DWELL_TICKS);
    assert_eq!(world.nearby_train(), None);
    assert_eq!(world.board_train(id), TrainAction::NotAtStop);
    assert_eq!(world.alight_train(), TrainAction::NotRiding);
    assert_eq!(origin.anchor, anchors[0]);
    assert_eq!(origin.berth, Some(0));
    assert_eq!(origin.passengers, 0);
    assert_eq!(origin.ticks_until_stop, end);

    world.advance_time(ticks(DWELL_TICKS - 2) + WORLD_TICK / 2);
    let closing = world.train_pose(id).unwrap();
    assert_eq!(closing.position, origin.position);
    assert_eq!(closing.door_stop, Some(0));
    assert_eq!(closing.berth, None);
    assert_eq!(closing.motion_sign, 0);
    assert_eq!(closing.door_fraction, 0.5);

    world.advance_time(ticks(end - DWELL_TICKS + 1));
    let opening = world.train_pose(id).unwrap();
    assert_eq!(opening.anchor, anchors[1]);
    assert_eq!(opening.door_stop, Some(1));
    assert_eq!(opening.berth, None);
    assert_eq!(opening.motion_sign, 0);
    assert_eq!(opening.door_fraction, 0.5);
    world.advance_time(WORLD_TICK / 2);
    let arrival = world.train_pose(id).unwrap();
    assert_eq!(world.inhabitant_tick(), end);
    assert_eq!(arrival.position, opening.position);
    assert_eq!(arrival.berth, Some(1));
    assert_eq!(arrival.door_fraction, 1.0);
    assert_eq!(arrival.forward, origin.forward);

    let return_at = world.train_arrival_ticks(id, 0).unwrap();
    assert_eq!(return_at, end);
    let midpoint = (return_at + DWELL_TICKS) / 2;
    world.advance_time(ticks(midpoint));
    let returning = world.train_pose(id).unwrap();
    assert!(!anchors.contains(&returning.anchor));
    assert_eq!(returning.forward, origin.forward);
    assert_eq!(returning.motion_sign, -1);
    assert_eq!(returning.door_fraction, 0.0);
    world.advance_time(ticks(return_at - midpoint));
    let returned = world.train_pose(id).unwrap();
    assert_eq!(returned, origin);
    assert_eq!(world.nearby_train(), None);
    assert!(!world.to_json().unwrap().contains("\"train_ride\""));
}

#[test]
fn two_ordinary_routes_preserve_midride_custody_through_warm_and_cold_saves() {
    for seed in [42, 731] {
        let mut world = Sandbox::new_region_at(seed, |region| {
            let first = &region.subway_rail_lines().next()?.stops[0];
            let station = region.subway_station(first.station)?;
            Some(station.lift.stop(0)?.landing.point)
        })
        .expect("a generated station entrance");
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("station must have a regional world");
        };
        let line = region
            .subway_rail_lines()
            .next()
            .expect("a fitted rail line");
        let id = line.id;
        let stations = line.stops.each_ref().map(|stop| stop.station);
        let boarding = line.stops.each_ref().map(|stop| stop.boarding);
        let side = line.stops[0].side;
        let [origin, arrival] = boarding;
        assert_ne!(stations[0], stations[1]);
        assert!(world.restore_position(origin));
        assert_eq!(world.active_subway_station().unwrap().id, stations[0]);
        let towards_track = [-side[0], -side[1]];
        let boundary = Point::new(
            origin.point.x + towards_track[0],
            origin.point.y + towards_track[1],
        );
        assert!(!world.is_walkable(boundary));
        assert!(!world.step(towards_track[0], towards_track[1]));
        assert_eq!(world.nearby_train(), Some((id, 0)));
        assert_eq!(world.board_train(id), TrainAction::Boarded);
        assert_eq!(world.board_train(id), TrainAction::AlreadyRiding);
        assert_eq!(world.train_boarded_stop(), Some(0));
        assert_eq!(world.train_exit_stop(), None);
        assert_eq!(world.alight_train(), TrainAction::DoorsClosed);
        assert!(!world.step(1, 0));
        assert!(!world.use_stairs(true));
        assert_eq!(world.interact(origin.point), ActionResult::OutOfReach);

        let total = world.train_arrival_ticks(id, 1).unwrap();
        let halfway = (total + DWELL_TICKS) / 2;
        world.advance_time(ticks(halfway) + WORLD_TICK / 3);
        let travelling = world.train_pose(id).unwrap();
        assert_eq!(travelling.berth, None);
        assert_eq!(travelling.motion_sign, 1);
        assert_eq!(travelling.passengers, 1);
        assert_eq!(world.player(), travelling.anchor);
        assert_eq!(world.player_level(), origin.level);
        assert!(world.active_interior().is_none());
        assert!(!world.is_walkable(world.player()));
        let save = world.to_json().unwrap();
        let mut resumed = world.restore_json(&save).unwrap();
        assert_eq!(resumed.to_json().unwrap(), save);
        assert_eq!(resumed.riding_train(), Some(id));
        assert_eq!(resumed.train_pose(id), Some(travelling));
        if seed == 42 {
            let cold = Sandbox::from_json(&save).unwrap();
            assert_eq!(cold.to_json().unwrap(), save);
            assert_eq!(cold.train_pose(id), Some(travelling));
            assert_eq!(cold.riding_train(), Some(id));
            resumed = cold;
        }

        let mut forged: serde_json::Value = serde_json::from_str(&save).unwrap();
        forged["player"] = serde_json::to_value(origin.point).unwrap();
        assert!(matches!(
            world.restore_json(&forged.to_string()),
            Err(SaveError::InvalidTrainService(line)) if line == id
        ));
        let mut abandoned: serde_json::Value = serde_json::from_str(&save).unwrap();
        abandoned.as_object_mut().unwrap().remove("train_ride");
        assert!(matches!(
            world.restore_json(&abandoned.to_string()),
            Err(SaveError::UnwalkableStorey(_))
        ));
        if seed == 42 {
            let mut missed = world.restore_json(&save).unwrap();
            missed.advance_time(ticks(2 * total - halfway));
            assert_eq!(missed.train_exit_stop(), Some(0));
            assert_eq!(missed.alight_train(), TrainAction::Alighted);
            assert_eq!(missed.player(), origin.point);
            assert_eq!(missed.active_subway_station().unwrap().id, stations[0]);
            forged["player"] = serde_json::to_value(travelling.anchor).unwrap();
            forged["train_ride"]["boarded_tick"] = serde_json::to_value(total + 1).unwrap();
            assert!(matches!(
                world.restore_json(&forged.to_string()),
                Err(SaveError::InvalidTrainService(line)) if line == id
            ));
        }

        world.advance_time(ticks(total - halfway));
        for _ in halfway..total {
            resumed.advance_time(WORLD_TICK);
        }
        assert_eq!(resumed.to_json().unwrap(), world.to_json().unwrap());
        assert_eq!(resumed.train_pose(id).unwrap().berth, Some(1));
        assert_eq!(resumed.train_exit_stop(), Some(1));
        assert!(resumed.can_alight_train());
        resumed.set_resident_presence(arrival, true);
        assert!(!resumed.can_alight_train());
        assert_eq!(resumed.alight_train(), TrainAction::PlatformOccupied);
        resumed.set_resident_presence(arrival, false);
        for traveller in [&mut resumed, &mut world] {
            assert_eq!(traveller.alight_train(), TrainAction::Alighted);
            assert_eq!(traveller.riding_train(), None);
            assert_eq!(traveller.player(), arrival.point);
            assert_eq!(traveller.player_level(), arrival.level);
            assert_eq!(traveller.active_subway_station().unwrap().id, stations[1]);
            assert_eq!(traveller.nearby_train(), Some((id, 1)));
        }
        assert_eq!(resumed.to_json().unwrap(), world.to_json().unwrap());

        assert_eq!(resumed.board_train(id), TrainAction::Boarded);
        assert_eq!(resumed.train_boarded_stop(), Some(1));
        assert_eq!(resumed.alight_train(), TrainAction::DoorsClosed);
        resumed.advance_time(ticks(resumed.train_arrival_ticks(id, 0).unwrap()));
        assert_eq!(resumed.alight_train(), TrainAction::Alighted);
        assert_eq!(resumed.player(), origin.point);
        assert_eq!(resumed.active_subway_station().unwrap().id, stations[0]);
    }
}

#[test]
fn archived_subway_platform_saves_keep_their_signed_floor_without_a_train() {
    let mut world = Sandbox::new_region_version(42, SUBWAY_REGION_GENERATOR_VERSION).unwrap();
    let region = world.rail_region().unwrap();
    assert!(region.subway_rail_lines().next().is_none());
    let station = region.subway_stations().next().unwrap();
    let station_id = station.id;
    let platform = station.lift.stop(-2).unwrap().landing;
    assert!(world.restore_position(platform));
    let archived = world.to_json().unwrap();
    assert!(!archived.contains("\"train_ride\""));
    let restored = Sandbox::from_json(&archived).unwrap();
    assert_eq!(restored.to_json().unwrap(), archived);
    assert_eq!(restored.active_subway_station().unwrap().id, station_id);
    assert_eq!(restored.player_level(), platform.level);
    assert_eq!(restored.player(), platform.point);
    assert_eq!(restored.nearby_train(), None);
}
