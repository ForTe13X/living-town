use sandbox_world::{BusAction, Sandbox, WORLD_TICK};
use worldgen::{Point, regional::RegionalWorld};

#[test]
fn a_scheduled_coach_completes_both_legs_without_crossing_local_vehicles() {
    let region = RegionalWorld::new(42).unwrap();
    let line = region.airport_coach_circuits().next().unwrap();
    let airport = line.airport;
    let bus = line.bus;
    let [gateway, town] = line.stops.map(|stop| stop.boarding);
    let mut world = Sandbox::from_region_at(region, town).unwrap();
    assert_eq!(world.board_airport_coach(airport), BusAction::Boarded);
    ride_to(&mut world, airport, bus, 0);
    assert_eq!(world.alight_airport_coach(), BusAction::Alighted);
    assert_eq!(world.player(), gateway);

    assert_eq!(world.board_airport_coach(airport), BusAction::Boarded);
    ride_to(&mut world, airport, bus, 1);
    assert_eq!(world.alight_airport_coach(), BusAction::Alighted);
    assert_eq!(world.player(), town);
}

fn ride_to(world: &mut Sandbox, airport: Point, bus: Point, stop: usize) {
    for elapsed in 0..3_000 {
        let coach = world.airport_coach_pose(airport).unwrap();
        for other in [
            world.bus_pose(bus).unwrap(),
            world.airport_link_pose(airport).unwrap(),
        ] {
            let distance = (coach.position[0] - other.position[0])
                .hypot(coach.position[1] - other.position[1]);
            // Eight metres bounds the sum of either pair's enclosing body radii.
            assert!(
                distance >= 8.,
                "vehicles closed to {distance} m at tick {}",
                world.inhabitant_tick()
            );
        }
        if elapsed == 800 {
            let snapshot = world.to_json().unwrap();
            let restored = world.restore_json(&snapshot).unwrap();
            assert_eq!(restored.to_json().unwrap(), snapshot);
            assert_eq!(restored.airport_coach_pose(airport), Some(coach));
            *world = restored;
        }
        if world.airport_coach_exit_stop() == Some(stop) && world.can_alight_airport_coach() {
            return;
        }
        world.advance_time(WORLD_TICK);
    }
    panic!("the coach could not reach signed stop {stop}");
}
