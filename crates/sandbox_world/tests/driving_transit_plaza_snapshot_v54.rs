//! Wave 3 (`v54`) integration tests for first-class player driving (`Car`/`Rv`/`Bicycle`),
//! live moving `bus-cutaway` / `SurfaceRail` / `Ferry` transit custody, live `scenery_snapshot()`
//! weather/season/stock parity, and raised plaza obstacle collision parity.

use sandbox_world::{
    ActionResult, DriveStepResult, PlayerActivity, Sandbox, VehicleBoardAction, VehicleCutawayKind,
    WORLD_TICK, WeatherKind, WorldSource,
    agents::{AgentId, FLAG_IN_TRANSIT, FLAG_SEATED},
    clock::TimeScale,
    nav::VehicleKind,
};
use std::collections::BTreeSet;
use worldgen::{
    Point, Terrain,
    regional::{REGION_GENERATOR_VERSION, RegionalWorld, ThirdPlaceKind, WorldFeatures},
};

fn find_straight_road_corridor(
    world: &Sandbox,
    origin: Point,
    min_len: i32,
) -> Option<(Point, (i32, i32), Point)> {
    let dirs = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    for r in 0..=48i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs().max(dy.abs()) != r {
                    continue;
                }
                let start = Point::new(origin.x + dx, origin.y + dy);
                if !start.in_bounds()
                    || world.tile(start).terrain != Terrain::Road
                    || !world.is_walkable(start)
                {
                    continue;
                }
                let curb = dirs
                    .into_iter()
                    .map(|(cx, cy)| Point::new(start.x + cx, start.y + cy))
                    .find(|&p| {
                        p.in_bounds()
                            && world.is_walkable(p)
                            && world.effective_building_id_at(p).is_none()
                            && world.can_step_between(p, start)
                            && world.can_step_between(start, p)
                    });
                let Some(curb_pt) = curb else {
                    continue;
                };
                for (sdx, sdy) in dirs {
                    let ok = (1..=min_len).all(|k| {
                        let prev = Point::new(start.x + sdx * (k - 1), start.y + sdy * (k - 1));
                        let p = Point::new(start.x + sdx * k, start.y + sdy * k);
                        p.in_bounds()
                            && world.tile(p).terrain == Terrain::Road
                            && world.is_walkable(p)
                            && world.effective_building_id_at(p).is_none()
                            && world.can_step_between(prev, p)
                    });
                    if ok {
                        return Some((start, (sdx, sdy), curb_pt));
                    }
                }
            }
        }
    }
    None
}

#[test]
fn player_car_rv_bicycle_board_drive_alight_and_save_reload_roundtrip() {
    let base_world = Sandbox::new_region(573_114).expect("regional world 573114");
    let anchor = match base_world.worldgen() {
        WorldSource::Region(region) => region
            .bus_loops()
            .next()
            .map_or_else(|| base_world.player(), |bus| bus.stops[0].boarding),
        WorldSource::Expedition(_) => base_world.player(),
    };
    let (road_start, (dx, dy), curb_pt) =
        find_straight_road_corridor(&base_world, anchor, 4).expect("straight 4-tile road corridor");
    let expected_facing = match (dx, dy) {
        (0, -1) => 0,
        (1, 0) => 1,
        (0, 1) => 2,
        _ => 3,
    };

    for kind in [VehicleKind::Car, VehicleKind::Rv, VehicleKind::Bicycle] {
        let mut world = Sandbox::new_region(573_114).expect("regional world 573114");
        assert!(world.move_near_outdoor(curb_pt, 0));
        world.ensure_player_agent();

        // Idempotent curb vehicle registration preserves single VehicleId.
        let vid = world.parking.ensure_curb_vehicle(road_start, 0, kind);
        assert_eq!(world.parking.ensure_curb_vehicle(road_start, 0, kind), vid);
        assert!(kind.is_player_drivable());

        // Nearby query and interactive boarding.
        let nearby = world
            .nearby_drivable_vehicle(2)
            .expect("nearby drivable vehicle");
        assert_eq!(nearby.id, vid);
        assert_eq!(nearby.kind, kind);

        let board_res = world.board_nearest_vehicle(2);
        assert_eq!(
            board_res,
            VehicleBoardAction::Boarded {
                vehicle_id: vid,
                kind,
                at: road_start,
            }
        );
        assert_eq!(world.activity(), PlayerActivity::DrivingVehicle(vid));
        assert_eq!(world.driving_vehicle(), Some(vid));
        assert_eq!(
            world.drive_speed_tiles_per_tick(),
            Some(kind.speed_tiles_per_tick())
        );

        // `sync_player_to_agent()` must preserve FLAG_IN_TRANSIT and FLAG_SEATED while driving.
        world.sync_player_to_agent();
        let km = world
            .agent_store()
            .get_kinematic(AgentId(0))
            .expect("player kinematic");
        assert_ne!(
            km.flags & FLAG_IN_TRANSIT,
            0,
            "{kind:?} lost FLAG_IN_TRANSIT"
        );
        assert_ne!(km.flags & FLAG_SEATED, 0, "{kind:?} lost FLAG_SEATED");

        // On-foot stepping and world door/cache interaction are blocked while seated in a vehicle.
        assert!(!world.can_step_between(world.player(), curb_pt));
        assert!(!world.step(dx, dy));
        assert_eq!(world.interact(curb_pt), ActionResult::OutOfReach);

        // Drive 1 tile along the road corridor and verify live ParkedVehicle pose & heading sync.
        let step1 = world.drive_vehicle_step(dx, dy);
        let p1 = Point::new(road_start.x + dx, road_start.y + dy);
        assert_eq!(
            step1,
            DriveStepResult::Moved {
                to: p1,
                facing: expected_facing,
                steps_taken: 1,
            }
        );
        assert_eq!(world.player(), p1);
        let driven = world.driven_vehicle().expect("driven state");
        assert_eq!(driven.vehicle_id, vid);
        assert_eq!(driven.kind, kind);
        assert_eq!(driven.position, p1);
        assert_eq!(driven.facing, expected_facing);
        assert_eq!(driven.speed_tiles_per_tick, kind.speed_tiles_per_tick());
        let parked_rec = world.parking.vehicles.get(&vid).expect("vehicle record");
        assert_eq!(parked_rec.parked_at, p1);
        assert_eq!(parked_rec.facing, expected_facing);
        assert_eq!(parked_rec.in_use_by, Some(AgentId(0)));

        // Verify FLAG_IN_TRANSIT survives driving motion.
        let km_after = world
            .agent_store()
            .get_kinematic(AgentId(0))
            .expect("player kinematic after drive");
        assert_ne!(km_after.flags & FLAG_IN_TRANSIT, 0);
        assert_eq!(km_after.facing, expected_facing);

        // Cruise 2 more tiles along the road corridor.
        let cruise = world.drive_vehicle_cruise(dx, dy, 2);
        let p3 = Point::new(road_start.x + dx * 3, road_start.y + dy * 3);
        assert_eq!(
            cruise,
            DriveStepResult::Moved {
                to: p3,
                facing: expected_facing,
                steps_taken: 2,
            }
        );
        assert_eq!(world.player(), p3);

        // Save/reload round-trip via BOTH SLSAVE01 binary and JSON while driving.
        let bin = world
            .to_binary_serial()
            .expect("SLSAVE01 save while driving");
        let from_bin = Sandbox::from_binary(&bin).expect("SLSAVE01 reload while driving");
        assert_eq!(from_bin.activity(), PlayerActivity::DrivingVehicle(vid));
        assert_eq!(from_bin.driving_vehicle(), Some(vid));
        assert_eq!(from_bin.driven_vehicle(), world.driven_vehicle());
        assert_eq!(
            from_bin
                .parking
                .vehicles
                .get(&vid)
                .expect("bin vehicle")
                .facing,
            expected_facing
        );
        assert!(!from_bin.can_step_between(p3, Point::new(p3.x + dx, p3.y + dy)));

        let json = world.to_json().expect("JSON save while driving");
        let mut from_json = Sandbox::from_json(&json).expect("JSON reload while driving");
        assert_eq!(from_json.activity(), PlayerActivity::DrivingVehicle(vid));
        assert_eq!(from_json.driving_vehicle(), Some(vid));
        assert_eq!(from_json.driven_vehicle(), world.driven_vehicle());

        // Alighting on reloaded world places player on a safe walkable adjacent curb tile
        // and parks the vehicle blocking its parked tile.
        match from_json.alight_current_vehicle() {
            VehicleBoardAction::Alighted {
                vehicle_id,
                kind: alighted_kind,
                parked_at,
                player_at,
            } => {
                assert_eq!(vehicle_id, vid);
                assert_eq!(alighted_kind, kind);
                assert_eq!(parked_at, p3);
                assert_ne!(player_at, parked_at);
                assert_eq!(from_json.player(), player_at);
                assert!(from_json.is_walkable(player_at));
                assert!(!from_json.is_walkable(parked_at));
            }
            other => panic!("expected Alighted for {kind:?}, got {other:?}"),
        }
        assert_eq!(from_json.activity(), PlayerActivity::Free);
        assert!(from_json.driving_vehicle().is_none());
        let km_alighted = from_json
            .agent_store()
            .get_kinematic(AgentId(0))
            .expect("alighted kinematic");
        assert_eq!(km_alighted.flags & FLAG_IN_TRANSIT, 0);
        assert_eq!(km_alighted.flags & FLAG_SEATED, 0);
    }
}

#[test]
fn motor_vehicles_block_off_road_and_indoor_entry_while_driving() {
    let (mut world, route) = Sandbox::new_road_survey(42).expect("regional road survey 42");
    let mut road_next_to_grass = None;
    'scan: for &anchor in route
        .points
        .iter()
        .chain(std::iter::once(&route.edge))
        .chain(std::iter::once(&route.end))
    {
        for dy in -6..=6i32 {
            for dx in -6..=6i32 {
                let p = Point::new(anchor.x + dx, anchor.y + dy);
                if !p.in_bounds()
                    || world.tile(p).terrain != Terrain::Road
                    || !world.is_walkable(p)
                    || world.effective_building_id_at(p).is_some()
                {
                    continue;
                }
                for (odx, ody) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let nb = Point::new(p.x + odx, p.y + ody);
                    let clear_of_drive = match world.worldgen() {
                        WorldSource::Region(r) => {
                            !r.parking_pavement_at(nb) && r.residential_drive_at(nb).is_none()
                        }
                        WorldSource::Expedition(_) => true,
                    };
                    if nb.in_bounds()
                        && world.tile(nb).terrain == Terrain::Grass
                        && world.is_walkable(nb)
                        && world.effective_building_id_at(nb).is_none()
                        && clear_of_drive
                        && world.can_step_between(p, nb)
                    {
                        road_next_to_grass = Some((p, (odx, ody)));
                        break 'scan;
                    }
                }
            }
        }
    }
    let (road_pt, (off_dx, off_dy)) = road_next_to_grass.expect("road tile adjacent to open grass");
    assert!(world.move_near_outdoor(road_pt, 0));
    let vid = world
        .parking
        .spawn_vehicle_with_facing(VehicleKind::Car, None, None, road_pt, 0);
    assert!(world.board_vehicle_for(AgentId(0), vid));
    assert_eq!(
        world.drive_vehicle_step(off_dx, off_dy),
        DriveStepResult::BlockedSurface,
        "Car must not drive off-road onto open grass"
    );
    assert_eq!(world.player(), road_pt);
    assert_eq!(
        world.drive_vehicle_step(1, 1),
        DriveStepResult::InvalidDirection
    );
}

#[test]
fn bus_cutaway_showcase_enters_live_moving_bus_custody_and_tracks_player() {
    let mut world = Sandbox::new_region(573_114).expect("regional world 573114");
    assert!(world.board_showcase_vehicle(VehicleCutawayKind::Bus));

    let line = world
        .riding_bus()
        .expect("bus-cutaway showcase must board live PlayerActivity::Bus");
    assert!(matches!(world.activity(), PlayerActivity::Bus(_)));
    assert_eq!(
        world.vehicle_cutaway_target(),
        Some(VehicleCutawayKind::Bus)
    );

    let mut visited_tiles = BTreeSet::new();
    visited_tiles.insert(world.player());
    for _ in 0..40 {
        world.advance_time(WORLD_TICK);
        let pose = world.bus_pose(line).expect("live bus pose");
        assert_eq!(
            world.player(),
            pose.anchor,
            "world.player() must stay locked to live moving bus anchor so chunk streaming follows"
        );
        visited_tiles.insert(world.player());
    }
    assert!(
        visited_tiles.len() > 5,
        "bus-cutaway must traverse multiple tiles (saw only {})",
        visited_tiles.len()
    );

    world.exit_showcase_vehicle();
    assert!(world.riding_bus().is_none());
    assert_eq!(world.activity(), PlayerActivity::Free);
    assert_eq!(world.vehicle_cutaway_target(), None);
}

#[test]
fn surface_rail_and_ferry_board_and_alight_land_on_walkable_ground() {
    let mut world = Sandbox::new_region_v2(42).expect("regional world v2 seed 42");

    // Ferry showcase ride -> advance -> alight onto dry land pier (never stranded on Water).
    assert!(world.board_showcase_vehicle(VehicleCutawayKind::Ferry));
    assert!(world.riding_ferry().is_some());
    assert_eq!(
        world.vehicle_cutaway_target(),
        Some(VehicleCutawayKind::Ferry)
    );
    world.advance_time(WORLD_TICK * 6);
    assert_eq!(world.alight_ferry(), sandbox_world::FerryAction::Alighted);
    assert_eq!(world.activity(), PlayerActivity::Free);
    assert_eq!(world.vehicle_cutaway_target(), None);
    assert_ne!(
        world.tile(world.player()).terrain,
        Terrain::Water,
        "alighting ferry must land on dry pier ground, not water"
    );
    assert!(
        world.is_walkable(world.player()),
        "alighted ferry player position {:?} must be walkable",
        world.player()
    );

    // Surface rail showcase ride -> advance -> alight cleanly.
    assert!(world.board_showcase_vehicle(VehicleCutawayKind::SurfaceRail));
    assert!(world.riding_surface_rail().is_some());
    world.advance_time(WORLD_TICK * 6);
    assert_eq!(
        world.alight_surface_rail(),
        sandbox_world::SurfaceRailAction::Alighted
    );
    assert_eq!(world.activity(), PlayerActivity::Free);
    assert_eq!(world.vehicle_cutaway_target(), None);
}

#[test]
fn scenery_snapshot_copies_live_weather_season_clock_and_display_stock() {
    let mut world = Sandbox::new_region_v2(42).expect("regional world v2 seed 42");
    world.set_season_day(25);
    world.set_weather_override(Some(WeatherKind::ColdSnap));
    world.set_clock_minute_of_day(18 * 60 + 30);
    world.set_time_scale(TimeScale::X4);
    world.advance_time(WORLD_TICK * 90);

    let snap = world.scenery_snapshot();
    assert!(std::ptr::eq(snap.worldgen(), world.worldgen()));
    assert_eq!(snap.weather(), world.weather());
    assert_eq!(snap.season_day(), world.season_day());
    assert_eq!(snap.inhabitant_tick(), world.inhabitant_tick());
    assert_eq!(snap.world_clock(), world.world_clock());
    assert_eq!(snap.time_scale(), TimeScale::X4);
    assert_eq!(
        snap.player_cents(),
        0,
        "background scenery snapshot must never leak player account balances"
    );
    assert!(world.scenery_snapshot_matches(&snap));

    // Weather / season mutations invalidate the cached async snapshot.
    world.set_season_day(196);
    world.set_weather_override(Some(WeatherKind::Rain));
    assert!(!world.scenery_snapshot_matches(&snap));

    let snap_rain = world.scenery_snapshot();
    assert_eq!(snap_rain.weather(), world.weather());
    assert_eq!(snap_rain.season_day(), 196);
    assert!(world.scenery_snapshot_matches(&snap_rain));

    // Moving the player across a chunk seam invalidates the snapshot so rural cutaways track live player.
    let shifted = Point::new(
        world.player().x + worldgen::CHUNK_SIZE * 2,
        world.player().y,
    );
    assert!(world.move_near_outdoor(shifted, 24));
    assert!(!world.scenery_snapshot_matches(&snap_rain));
}

#[test]
fn raised_plaza_obstacles_block_player_walkability_while_preserving_plaza_spawn() {
    for seed in [42_u64, 573_114] {
        let mut features = WorldFeatures::for_version(REGION_GENERATOR_VERSION);
        features.urban_planning_v1 = true;
        let region =
            RegionalWorld::with_features(seed, REGION_GENERATOR_VERSION, features).expect("region");
        let plaza = region
            .first_third_place(ThirdPlaceKind::CivicPlaza)
            .expect("civic plaza")
            .clone();

        let world = Sandbox::from_region_at(region, plaza.spawn_point)
            .expect("CivicPlaza spawn_point must remain walkable");
        assert!(
            world.is_walkable(plaza.spawn_point),
            "seed {seed}: CivicPlaza spawn_point {:?} must stay walkable",
            plaza.spawn_point
        );

        // Central fountain basin must be non-walkable for the player.
        let fountain = Point::new(plaza.min.x + 8, plaza.min.y + 8);
        assert!(world.is_raised_plaza_obstacle([fountain.x as f32, fountain.y as f32]));
        assert!(
            !world.is_walkable(fountain),
            "seed {seed}: raised plaza fountain {fountain:?} must block player walkability"
        );

        // All 4 corner raised brick/stone planter beds must block player walkability.
        for planter in [
            Point::new(plaza.min.x + 2, plaza.min.y + 2),
            Point::new(plaza.min.x + 13, plaza.min.y + 2),
            Point::new(plaza.min.x + 2, plaza.min.y + 13),
            Point::new(plaza.min.x + 13, plaza.min.y + 13),
        ] {
            assert!(world.is_raised_plaza_obstacle([planter.x as f32, planter.y as f32]));
            assert!(
                !world.is_walkable(planter),
                "seed {seed}: raised plaza planter {planter:?} must block player walkability"
            );
        }

        // Stepping across a perimeter granite parapet wall must be blocked, while the wide
        // central entrance gap remains traversable.
        let parapet_out = Point::new(plaza.min.x - 1, plaza.min.y + 2);
        let parapet_in = Point::new(plaza.min.x, plaza.min.y + 2);
        assert!(
            !world.can_step_between(parapet_out, parapet_in),
            "seed {seed}: granite parapet edge must block clipping onto plaza"
        );
        let gap_in = Point::new(plaza.min.x + 8, plaza.min.y + 15);
        let gap_out = Point::new(plaza.min.x + 8, plaza.min.y + 16);
        if world.is_walkable(gap_in) && world.is_walkable(gap_out) {
            assert!(
                world.can_step_between(gap_in, gap_out),
                "seed {seed}: central plaza entrance gap must remain passable"
            );
        }
    }
}
