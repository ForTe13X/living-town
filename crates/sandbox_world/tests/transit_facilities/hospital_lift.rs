use sandbox_world::{
    Sandbox, WORLD_TICK,
    hospital_lift::{LiftAction, LiftPhase},
};
use std::time::Duration;
use worldgen::{Point, regional::HOSPITAL_LIFT_REGION_GENERATOR_VERSION as VERSION};

fn ride(seed: u64, hospital: Point, hall: Point, mouth: Point, cabin: Point, top: i8) {
    let mut world = Sandbox::new_region_at_version(seed, VERSION, hall).unwrap();
    let status = |world: &Sandbox| world.hospital_lift_status(hospital).unwrap();
    assert_eq!(world.nearby_hospital_lift(), Some(hospital));
    assert_eq!(status(&world).phase, LiftPhase::Closed);
    assert!(!world.is_walkable(mouth));
    assert!(!world.step(mouth.x - hall.x, mouth.y - hall.y));
    assert!(!world.operate_hospital_lift(LiftAction::Board));
    assert!(world.operate_hospital_lift(LiftAction::Call));
    assert_eq!(status(&world).phase, LiftPhase::Open);
    // The ordinary pathfinder still treats the shaft as blocked after the doors open.
    assert!(!world.can_step_between(hall, mouth));
    assert!(world.operate_hospital_lift(LiftAction::Board));
    assert_eq!(world.player(), cabin);
    assert!(status(&world).riding);
    assert!(!world.operate_hospital_lift(LiftAction::Select(top + 1)));
    assert!(world.operate_hospital_lift(LiftAction::Select(top)));
    assert_eq!(status(&world).phase, LiftPhase::Moving);
    assert!(!world.can_step_between(cabin, mouth));
    assert!(!world.use_stairs(true));
    assert!(!world.operate_hospital_lift(LiftAction::Exit));
    world.advance_time(WORLD_TICK + Duration::from_millis(213));
    let saved = world.to_json().unwrap();
    let mut restored = Sandbox::from_json(&saved).unwrap();
    assert_eq!(restored.to_json().unwrap(), saved);
    assert_eq!(status(&restored), status(&world));
    let mut corrupt: serde_json::Value = serde_json::from_str(&saved).unwrap();
    corrupt["hospital_lifts"][0]["state"]["open"] = true.into();
    assert!(world.restore_json(&corrupt.to_string()).is_err());
    corrupt = serde_json::from_str(&saved).unwrap();
    corrupt["player"] = serde_json::to_value(hall).unwrap();
    assert!(world.restore_json(&corrupt.to_string()).is_err());
    for _ in 0..10 {
        world.advance_time(WORLD_TICK);
        restored.advance_time(WORLD_TICK);
        assert_eq!(world.to_json().unwrap(), restored.to_json().unwrap());
    }
    assert_eq!(status(&world).phase, LiftPhase::Open);
    assert_eq!(world.player_level(), top);
    assert_eq!(world.player(), cabin);
    assert!(world.operate_hospital_lift(LiftAction::Exit));
    assert_eq!(world.player(), hall);
    assert!(world.hospital_lift_rider().is_none());
    assert!(world.operate_hospital_lift(LiftAction::Board));
    assert!(world.operate_hospital_lift(LiftAction::Select(0)));
    world.advance_time(WORLD_TICK * 10);
    assert_eq!(world.player_level(), 0);
    assert!(world.operate_hospital_lift(LiftAction::Exit));
    assert_eq!(world.player(), hall);
}

#[test]
fn ordinary_rotated_hospital_lifts_restore_a_passenger_in_motion() {
    ride(
        42,
        Point::new(55635, -192124),
        Point::new(55634, -192168),
        Point::new(55634, -192169),
        Point::new(55634, -192170),
        3,
    );
    ride(
        13781,
        Point::new(38188, -220443),
        Point::new(38232, -220444),
        Point::new(38233, -220444),
        Point::new(38234, -220444),
        3,
    );
}
