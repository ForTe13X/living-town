use super::*;
use crate::{VehicleBoardAction, nav::ChunkClearanceCache};
use worldgen::{
    Feature, PCG_V3_REGION_GENERATOR_VERSION as V3,
    regional::{RegionalWorld, nav_topology::StaticObstacleKind, streets::PlannedCar},
    storeys::StoreyPosition,
};

fn region(world: &Sandbox) -> &RegionalWorld {
    let WorldSource::Region(r) = world.worldgen() else {
        panic!("regional test")
    };
    r
}

fn grid_walkable(world: &mut Sandbox, at: Point) -> bool {
    let origin = at.chunk().origin();
    world
        .build_nav_chunk(at.chunk(), 0)
        .is_walkable((at.x - origin.x) as usize, (at.y - origin.y) as usize)
}

fn check_field(world: &Sandbox, cache: &mut ChunkClearanceCache, at: Point, occupied: bool) {
    let data = world.street_obstacles(at.chunk());
    let (x, z) = (f64::from(at.x), f64::from(at.y));
    assert_eq!(
        data.car_contains(x, z, 0.0),
        occupied,
        "parked position {at:?}"
    );
    cache.set_parking(world.parking.index(), world.pinned_legacy_building());
    let field = cache.get_or_build(region(world), at.chunk());
    let cars: Vec<_> = field
        .obstacles
        .iter()
        .filter(|o| o.kind == StaticObstacleKind::CurbCarObb)
        .copied()
        .collect();
    assert_eq!(
        data.cars, cars,
        "A* and SDF must see identical parked footprints"
    );
    assert_eq!(
        field.sample_clearance_local(x as f32, z as f32) == 0.0,
        occupied,
        "distance field at {at:?}"
    );
}

/// Discover real stock with a free egress. No coordinates are baked into
/// generation or movement and no test-only vehicle is spawned.
fn approach_car(world: &mut Sandbox, cars: &[PlannedCar]) -> (PlannedCar, Point, Point) {
    for &car in cars {
        let at = car.cell;
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let path = (1..=5).map(|d| Point::new(at.x + dx * d, at.y + dy * d));
            if !path.clone().all(|pt| {
                pt.in_bounds()
                    && world.is_walkable(pt)
                    && world.effective_building_id_at(pt).is_none()
                    && !world.is_blocked_by_non_grid_building(pt)
                    && world.is_motor_drivable_surface_for_route(pt, VehicleKind::Car)
                    && !world.street_obstacles(pt.chunk()).car_contains(
                        f64::from(pt.x),
                        f64::from(pt.y),
                        0.25,
                    )
            }) {
                continue;
            }
            let start = Point::new(at.x + dx * 2, at.y + dy * 2);
            if !world.restore_position(StoreyPosition {
                point: start,
                level: 0,
            }) {
                continue;
            }
            world.discover_street_parking();
            let Some(driver) = world
                .nearby_drivable_vehicle(2)
                .filter(|v| v.parked_at == at)
            else {
                continue;
            };
            // Preflight in the same occupancy state the driver will see.
            // A full-length car otherwise collides with its own parked body.
            let parked = world.parking.clone();
            assert!(
                world
                    .parking
                    .board_vehicle(driver.id, crate::agents::AgentId(0))
            );
            let clear = path.clone().all(|q| {
                world.can_drive_vehicle_kind_between(
                    Point::new(q.x - dx, q.y - dy),
                    q,
                    VehicleKind::Car,
                )
            });
            world.parking = parked;
            if !clear {
                continue;
            }
            return (car, start, Point::new(dx, dy));
        }
    }
    panic!(
        "seed {} has no accessible street car among {} candidates",
        world.seed(),
        cars.len()
    );
}

#[test]
fn ordinary_boarding_driving_exit_and_both_save_formats_update_street_navigation() {
    for seed in [42, 573114, 99173] {
        let mut world = Sandbox::new_region_version(seed, V3).expect("regional sandbox");
        let center = region(&world).non_grid_start_point().chunk();
        let mut cars = Vec::new();
        for y in -3..=3 {
            for x in -3..=3 {
                let cc = ChunkCoord::new(center.x + x, center.y + y);
                cars.extend_from_slice(&region(&world).street_plan(cc, None).cars);
            }
        }
        cars.sort_by_key(|c| c.cell.x.rem_euclid(24).min(c.cell.y.rem_euclid(24)));
        let (car, start, step) = approach_car(&mut world, &cars);
        let original = car.cell;
        let mut fields = ChunkClearanceCache::new();
        check_field(&world, &mut fields, original, true);
        assert!(!grid_walkable(&mut world, original));
        let before = world.street_obstacles(original.chunk());
        let VehicleBoardAction::Boarded { vehicle_id, .. } = world.board_nearest_vehicle(2) else {
            panic!("unavailable street car")
        };
        assert_eq!(world.player(), original);
        assert_eq!(
            world.parking.vehicles[&vehicle_id].car_appearance(),
            car.into()
        );
        check_field(&world, &mut fields, original, false);
        assert!(
            before.car_contains(car.center[0], car.center[1], 0.0),
            "stable prior snapshot"
        );
        let driving = world.parking.index().clone();
        for _ in 0..5 {
            assert!(world.drive_vehicle_step(step.x, step.y).moved());
            assert!(driving.same_snapshot(world.parking.index()));
        }
        let VehicleBoardAction::Alighted { parked_at, .. } = world.alight_current_vehicle() else {
            panic!("no safe exit from {:?}", world.player())
        };
        assert_ne!(world.player(), parked_at);
        assert!(world.is_walkable(world.player()));
        assert!(world.is_walkable(original));
        assert!(grid_walkable(&mut world, original));
        assert!(!grid_walkable(&mut world, parked_at));
        check_field(&world, &mut fields, original, false);
        check_field(&world, &mut fields, parked_at, true);
        let json = world.to_json().expect("save");
        let binary = world.to_binary().expect("save");
        for mut loaded in [
            world.restore_matching_json(&json).expect("restore JSON"),
            world
                .restore_matching_binary(&binary)
                .expect("restore binary"),
        ] {
            assert!(!loaded.street_parking_current());
            loaded.discover_street_parking();
            check_field(&loaded, &mut fields, original, false);
            check_field(&loaded, &mut fields, parked_at, true);
            let same = loaded.parking.vehicle_at(parked_at).expect("same vehicle");
            assert_eq!((same.id, same.car_appearance()), (vehicle_id, car.into()));
            assert!(
                matches!(loaded.board_nearest_vehicle(2),VehicleBoardAction::Boarded{vehicle_id:id,..} if id==vehicle_id)
            );
            check_field(&loaded, &mut fields, parked_at, false);
        }
        eprintln!(
            "seed {seed}, approach {start:?}, boarded {original:?}, drove to {parked_at:?}, alighted {:?}, JSON + binary reboarded",
            world.player()
        );
    }
}

#[test]
fn a_vacated_painted_bay_is_walkable_and_loadable_across_its_whole_footprint() {
    let mut world = Sandbox::new_region(42).expect("legacy painted lots");
    let r = region(&world);
    let bay = r
        .catalogued_parking_bays()
        .find(|b| {
            b.vehicle.is_some()
                && r.tile(b.center).feature == Some(Feature::ParkedVehicle)
                && r.street_plan(b.center.chunk(), None)
                    .cars
                    .iter()
                    .any(|c| c.cell == b.center)
                && (-2..=2).any(|k| {
                    Point::new(b.center.x + k * b.forward[0], b.center.y + k * b.forward[1]).chunk()
                        != b.center.chunk()
                })
        })
        .expect("generated cross-boundary lot");
    let at = bay.center;
    world
        .parking
        .discover_plan(&region(&world).street_plan(at.chunk(), None));
    let id = world.parking.vehicle_at(at).expect("occupied").id;
    assert!(!world.is_walkable(at));
    assert!(world.parking.board_vehicle(id, crate::agents::AgentId(0)));
    let dest = Point::new(at.x + 40, at.y + 40);
    assert!(world.parking.alight_vehicle(id, dest, None));
    for k in -2..=2 {
        let pt = Point::new(at.x + k * bay.forward[0], at.y + k * bay.forward[1]);
        assert_ne!(world.tile(pt).feature, Some(Feature::ParkedVehicle));
        assert!(world.is_walkable(pt), "stale footprint {pt:?}");
    }
    assert!(world.restore_position(StoreyPosition {
        point: at,
        level: 0
    }));
    let bytes = world.to_json().expect("save inside vacated lot");
    let binary = world.to_binary().expect("binary inside vacated lot");
    for restored in [
        world.restore_matching_json(&bytes),
        world.restore_matching_binary(&binary),
    ] {
        let restored = restored.expect("load empty bay before validating the player");
        assert_eq!(restored.player(), at);
        assert!(restored.is_walkable(at));
    }
}

#[test]
fn survey_cars_use_a_generated_stall_and_a_reversible_side_door() {
    for seed in [42, 573114, 99173] {
        let mut world = Sandbox::new_region_version(seed, V3).unwrap();
        let start = region(&world).non_grid_start_point();
        assert!(world.move_near_outdoor(start, 32));
        let center = world
            .approach_street_car()
            .expect("accessible street parking");
        let door = world.player();
        let parked = *world.parking.vehicle_at(center).unwrap();
        let plan = region(&world).street_plan(center.chunk(), None);
        let car = plan.cars.iter().find(|c| c.cell == center).unwrap();
        assert_eq!(parked.car_appearance(), (*car).into());
        assert_eq!(world.vehicle_entrance(parked), Some(door));
        assert!(world.is_walkable(door));
        assert!(!world.is_walkable(center));
        assert!(world.board_vehicle_for(world.active_protagonist_id, parked.id));
        assert_eq!(world.player(), center);
        assert!(matches!(world.alight_current_vehicle(),
            VehicleBoardAction::Alighted { player_at, .. } if player_at == door));
        let mut restored = world
            .restore_matching_binary(&world.to_binary().unwrap())
            .unwrap();
        assert!(matches!(restored.board_nearest_vehicle(2),
            VehicleBoardAction::Boarded { vehicle_id, .. } if vehicle_id == parked.id));
        eprintln!(
            "seed {seed} {:?} at {center:?}, on foot at {door:?}",
            car.body
        );
    }
}
